//! Stateless Pipelined Parallel Fan-Out (`Layer 3` of Dotwork's parallel authoring architecture).
//!
//! One single job: turn a raw prompt into parallel verified slices via:
//!   `< 20ms` Zoom-0 `LiveAstMap` -> 1 Smart-Tier NDJSON Architect stream (with co-located
//!   `NdjsonPlanScanner` + monolithic JSON fallback) ⇄ `tokio::select!` + `FuturesUnordered`
//!   Fast-Tier KV-cached workers -> delegates EVERY workspace write to Layer 2 [`super::ui_slices`].
//!
//! Zero polling loops, zero hand-rolled HTML parsers, zero preview overwrite races, zero leaked knobs.

use std::collections::BTreeMap;
use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;
use std::time::Instant;

use dotwork_paperclip::slice::{
    infer_slice_source, sanitize_component_name, strip_code_fences, UiFoundationSpec, UiImportSpec,
    UiSliceSpec,
};
use futures_util::stream::{FuturesUnordered, StreamExt};
use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tokio::sync::{mpsc, Semaphore};

use crate::designer::TokenDeltaCallback;

use super::ui_slices::UpsertUiSlicesRequest;
use super::*;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ShotgunRequest {
    pub prompt: String,
    #[serde(default)]
    pub target: Option<String>,
    #[serde(default)]
    pub file: Option<String>,
    #[serde(default)]
    pub tokens_file: Option<String>,
    /// Optional explicit worker dialect (`"pc"` or `"html"`). Defaults to `"html"` for fast-tier
    /// standard box-layout targets (`html`/`swiftui`/`compose`) and native `"pc"` for everything
    /// else (`dotwork/brushwork`, `dotwork/skin`, `custom/*`).
    #[serde(default)]
    pub dialect: Option<String>,
    #[serde(default)]
    pub max_workers: Option<usize>,
    #[serde(default)]
    pub plan_only: bool,
    #[serde(default)]
    pub base_rev: Option<u64>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ShotgunContract {
    pub name: String,
    #[serde(default)]
    pub fields: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ShotgunSlicePlan {
    pub name: String,
    #[serde(default)]
    pub role: String,
    #[serde(default)]
    pub implements: Option<String>,
    #[serde(default)]
    pub props: BTreeMap<String, String>,
    #[serde(default)]
    pub variants: BTreeMap<String, Vec<String>>,
    #[serde(default)]
    pub frame: Option<[f64; 4]>,
    #[serde(default)]
    pub imports: Vec<UiImportSpec>,
    #[serde(default)]
    pub brief: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ShotgunBlueprint {
    #[serde(default)]
    pub summary: String,
    #[serde(default)]
    pub theme_tokens: BTreeMap<String, String>,
    #[serde(default)]
    pub dark_overrides: BTreeMap<String, String>,
    #[serde(default)]
    pub imports: Vec<UiImportSpec>,
    #[serde(default)]
    pub contracts: Vec<ShotgunContract>,
    #[serde(default)]
    pub slices: Vec<ShotgunSlicePlan>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ShotgunSliceOutcome {
    pub name: String,
    pub status: String,
    pub elapsed_ms: u64,
    pub warning_count: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ShotgunOutcome {
    pub run_id: String,
    pub file: String,
    pub tokens_file: String,
    pub target: String,
    pub dialect: String,
    pub architect_model: String,
    pub worker_model: String,
    pub plan_only: bool,
    pub pipelined: bool,
    pub map_ms: u64,
    pub plan_ms: u64,
    pub fanout_ms: u64,
    pub elapsed_ms: u64,
    pub blueprint: ShotgunBlueprint,
    pub slices: Vec<ShotgunSliceOutcome>,
    pub committed_components: Vec<String>,
    pub rev: u64,
}

// ── Co-Located NDJSON Architect Stream Parser (stays right beside the Architect prompt) ────────

#[derive(Debug, Clone)]
enum PlanLine {
    Tokens {
        summary: String,
        theme_tokens: BTreeMap<String, String>,
        dark_overrides: BTreeMap<String, String>,
        imports: Vec<UiImportSpec>,
        contracts: Vec<ShotgunContract>,
    },
    Slice(ShotgunSlicePlan),
}

#[derive(Debug, Default)]
struct NdjsonPlanScanner {
    line_buf: String,
    full_raw: String,
    emitted_ndjson: bool,
    slice_counter: usize,
}

impl NdjsonPlanScanner {
    fn push_delta(&mut self, delta: &str) -> Vec<PlanLine> {
        self.full_raw.push_str(delta);
        self.line_buf.push_str(delta);
        let mut out = Vec::new();
        while let Some(pos) = self.line_buf.find('\n') {
            let line = self.line_buf[..pos].trim().to_string();
            self.line_buf.drain(..=pos);
            if let Some(ev) = self.try_parse_line(&line) {
                self.emitted_ndjson = true;
                out.push(ev);
            }
        }
        out
    }

    fn finish(&mut self) -> Result<Vec<PlanLine>, String> {
        let mut out = Vec::new();
        let tail = self.line_buf.trim().to_string();
        self.line_buf.clear();
        if !tail.is_empty() {
            if let Some(ev) = self.try_parse_line(&tail) {
                self.emitted_ndjson = true;
                out.push(ev);
            }
        }
        if self.emitted_ndjson {
            return Ok(out);
        }
        let cleaned = strip_code_fences(&self.full_raw);
        let start = cleaned
            .find('{')
            .ok_or_else(|| "Architect stream contained no valid NDJSON or Blueprint JSON.".to_string())?;
        let end = cleaned
            .rfind('}')
            .filter(|&e| e > start)
            .ok_or_else(|| "Architect stream contained incomplete Blueprint JSON.".to_string())?;
        let mut bp: ShotgunBlueprint = serde_json::from_str(&cleaned[start..=end])
            .map_err(|e| format!("Architect returned invalid ShotgunBlueprint JSON: {e}"))?;
        if bp.slices.is_empty() {
            return Err("Architect blueprint returned 0 component slices.".to_string());
        }
        if !bp.summary.is_empty()
            || !bp.theme_tokens.is_empty()
            || !bp.dark_overrides.is_empty()
            || !bp.imports.is_empty()
            || !bp.contracts.is_empty()
        {
            out.push(PlanLine::Tokens {
                summary: bp.summary,
                theme_tokens: bp.theme_tokens,
                dark_overrides: bp.dark_overrides,
                imports: bp.imports,
                contracts: bp.contracts,
            });
        }
        for (i, mut slice) in bp.slices.drain(..).enumerate() {
            normalize_slice_plan(&mut slice, i);
            out.push(PlanLine::Slice(slice));
        }
        Ok(out)
    }

    fn try_parse_line(&mut self, line: &str) -> Option<PlanLine> {
        let t = line.trim();
        if !t.starts_with('{') || !t.ends_with('}') {
            return None;
        }
        let val: Value = serde_json::from_str(t).ok()?;
        match val.get("kind").and_then(Value::as_str)? {
            "tokens" | "foundation" | "plan" => Some(PlanLine::Tokens {
                summary: val.get("summary").and_then(Value::as_str).unwrap_or_default().to_string(),
                theme_tokens: val
                    .get("themeTokens")
                    .and_then(|v| serde_json::from_value(v.clone()).ok())
                    .unwrap_or_default(),
                dark_overrides: val
                    .get("darkOverrides")
                    .and_then(|v| serde_json::from_value(v.clone()).ok())
                    .unwrap_or_default(),
                imports: val
                    .get("imports")
                    .and_then(|v| serde_json::from_value(v.clone()).ok())
                    .unwrap_or_default(),
                contracts: val
                    .get("contracts")
                    .and_then(|v| serde_json::from_value(v.clone()).ok())
                    .unwrap_or_default(),
            }),
            "slice" | "component" => {
                let mut plan: ShotgunSlicePlan = serde_json::from_value(val).ok()?;
                normalize_slice_plan(&mut plan, self.slice_counter);
                self.slice_counter += 1;
                Some(PlanLine::Slice(plan))
            }
            _ => None,
        }
    }
}

fn normalize_slice_plan(plan: &mut ShotgunSlicePlan, idx: usize) {
    plan.name = sanitize_component_name(&plan.name, idx);
    if plan.frame.is_none() {
        let col = (idx % 3) as f64;
        let row = (idx / 3) as f64;
        plan.frame = Some([40.0 + col * 460.0, 40.0 + row * 380.0, 400.0, 300.0]);
    }
}

fn resolve_worker_dialect(target_kw: &str, explicit: Option<&str>) -> String {
    if let Some(d) = explicit.map(str::trim).filter(|s| !s.is_empty()) {
        return d.to_ascii_lowercase();
    }
    match target_kw.trim().to_ascii_lowercase().as_str() {
        "html" | "swiftui" | "compose" => "html".to_string(),
        _ => "pc".to_string(),
    }
}

/// Byte-identical static worker system prompt shared across ALL workers in a wave so Anthropic
/// `cache_control: ephemeral` and Gemini implicit prefix caching hit KV cache automatically.
fn build_shared_worker_prompt(target_kw: &str, dialect: &str, token_summary: &str) -> String {
    if dialect == "pc" {
        format!(
            "You are a Dotwork Paperclip slice author targeting `{target_kw}`.\n\
             Output ONLY a single valid Paperclip `public component <Name> {{ ... }}` block. \
             Zero prose, zero explanations.\n\
             Available workspace tokens: [{token_summary}]."
        )
    } else {
        format!(
            "You are a Dotwork Shotgun slice worker targeting `{target_kw}`.\n\
             Output ONLY clean semantic HTML with Tailwind utility classes (or a single valid \
             Paperclip `public component` block). Zero JavaScript, zero prose.\n\
             Interactive buttons must be >= 44px tall with clear contrast.\n\
             Available workspace tokens: [{token_summary}]."
        )
    }
}

struct WaveDispatchState<'a> {
    session_id: &'a str,
    run_id: &'a str,
    target_file: &'a str,
    tokens_file: &'a str,
    target_kw: &'a str,
    dialect: &'a str,
    plan_only: bool,
    start_rev: u64,
    semaphore: Arc<Semaphore>,
    blueprint: ShotgunBlueprint,
    shared_sys: Option<Arc<String>>,
    wave_rev: Option<u64>,
    fanout_t0: Option<Instant>,
    pipelined: bool,
}

impl SessionStore {
    fn dispatch_plan_line<'a>(
        &'a self,
        ev: PlanLine,
        st: &mut WaveDispatchState<'a>,
        arch_done: bool,
        workers: &mut FuturesUnordered<
            Pin<Box<dyn Future<Output = ShotgunSliceOutcome> + Send + 'a>>,
        >,
    ) {
        match ev {
            PlanLine::Tokens {
                summary,
                theme_tokens,
                dark_overrides,
                imports,
                contracts,
            } => {
                st.blueprint.summary = summary;
                st.blueprint.theme_tokens = theme_tokens;
                st.blueprint.dark_overrides = dark_overrides;
                st.blueprint.imports = imports;
                st.blueprint.contracts = contracts;
                if !st.plan_only {
                    let foundation = UiFoundationSpec {
                        target: None, // defaults new token files to `target any`!
                        theme_tokens: st.blueprint.theme_tokens.clone(),
                        dark_overrides: st.blueprint.dark_overrides.clone(),
                        imports: st.blueprint.imports.clone(),
                    };
                    let _ = self.apply_ui_foundation(
                        st.session_id,
                        st.target_file,
                        st.tokens_file,
                        st.target_kw,
                        Some(&foundation),
                        &[],
                        Actor::new(
                            "agent:shotgun-architect",
                            ParticipantKind::Agent,
                            "Shotgun Architect",
                        ),
                    );
                    if st.wave_rev.is_none() {
                        st.wave_rev = self.sessions.read().get(st.session_id).map(|s| s.rev);
                    }
                    let token_summary = st
                        .blueprint
                        .theme_tokens
                        .iter()
                        .map(|(k, v)| format!("{k}={v}"))
                        .collect::<Vec<_>>()
                        .join(", ");
                    st.shared_sys = Some(Arc::new(build_shared_worker_prompt(
                        st.target_kw,
                        st.dialect,
                        &token_summary,
                    )));
                }
            }
            PlanLine::Slice(slice) => {
                let idx = st.blueprint.slices.len();
                st.blueprint.slices.push(slice.clone());
                if st.plan_only {
                    return;
                }
                if st.fanout_t0.is_none() {
                    st.fanout_t0 = Some(Instant::now());
                    if !arch_done {
                        st.pipelined = true;
                    }
                }
                if st.shared_sys.is_none() {
                    let _ = self.apply_ui_foundation(
                        st.session_id,
                        st.target_file,
                        st.tokens_file,
                        st.target_kw,
                        None,
                        &[],
                        Actor::new(
                            "agent:shotgun-architect",
                            ParticipantKind::Agent,
                            "Shotgun Architect",
                        ),
                    );
                    if st.wave_rev.is_none() {
                        st.wave_rev = self.sessions.read().get(st.session_id).map(|s| s.rev);
                    }
                    st.shared_sys = Some(Arc::new(build_shared_worker_prompt(
                        st.target_kw,
                        st.dialect,
                        "",
                    )));
                }
                let sys = st.shared_sys.as_ref().unwrap().clone();
                let w_rev = st.wave_rev.unwrap_or(st.start_rev);
                let sem = st.semaphore.clone();
                let t_file = st.target_file.to_string();
                let tok_file = st.tokens_file.to_string();
                let t_kw = st.target_kw.to_string();
                let w_dialect = st.dialect.to_string();
                let rid = st.run_id.to_string();
                let sid = st.session_id.to_string();

                workers.push(Box::pin(async move {
                    let _permit = sem.acquire_owned().await.ok();
                    let wt0 = Instant::now();
                    let worker_actor = Actor::new(
                        format!("agent:shotgun-worker-{idx}"),
                        ParticipantKind::Agent,
                        format!("Shotgun: {}", slice.name),
                    );
                    let stream_id = format!("shotgun:{rid}:{t_file}:{}", slice.name);
                    let user_prompt = format!(
                        "Build component `{}` (role: {}).\nProps: {:?}\nVariants: {:?}\nDesign brief: {}",
                        slice.name, slice.role, slice.props, slice.variants, slice.brief
                    );
                    let (delta_tx, mut delta_rx) = tokio::sync::mpsc::unbounded_channel::<String>();
                    let on_delta: TokenDeltaCallback = Arc::new(move |chunk: &str| {
                        let _ = delta_tx.send(chunk.to_string());
                    });
                    let mut stream_fut =
                        self.designer.fast_text_stream(&sys, &user_prompt, on_delta);
                    let mut partial_buf = String::new();
                    let mut last_preview: Option<Instant> = None;
                    let mut streamed_any = false;
                    let mut rx_open = true;

                    let raw_res = loop {
                        tokio::select! {
                            biased;

                            maybe_chunk = delta_rx.recv(), if rx_open => {
                                match maybe_chunk {
                                    Some(chunk) => {
                                        partial_buf.push_str(&chunk);
                                        let due = last_preview.is_none_or(|t| {
                                            t.elapsed() >= std::time::Duration::from_millis(65)
                                        });
                                        if due {
                                            let preview_source = infer_slice_source(
                                                &partial_buf,
                                                if w_dialect == "pc" { Some("pc") } else { None },
                                            );
                                            let preview_spec = UiSliceSpec {
                                                name: slice.name.clone(),
                                                target: t_kw.clone(),
                                                source: preview_source,
                                                frame: slice.frame,
                                                implements: slice.implements.clone(),
                                                props: slice.props.clone(),
                                                variants: slice.variants.clone(),
                                                imports: slice.imports.clone(),
                                            };
                                            if let Ok(true) = self.stream_ui_slice_preview(
                                                &sid,
                                                &t_file,
                                                Some(&tok_file),
                                                &preview_spec,
                                                worker_actor.clone(),
                                                &stream_id,
                                            ) {
                                                streamed_any = true;
                                                last_preview = Some(Instant::now());
                                            }
                                        }
                                    }
                                    None => rx_open = false,
                                }
                            }

                            res = &mut stream_fut => break res,
                        }
                    };

                    let raw = match raw_res {
                        Ok(txt) => txt,
                        Err(e) => {
                            if streamed_any {
                                self.abort_ui_slice_preview(
                                    &sid,
                                    &t_file,
                                    worker_actor.clone(),
                                    &stream_id,
                                );
                            }
                            return ShotgunSliceOutcome {
                                name: slice.name,
                                status: "failed".to_string(),
                                elapsed_ms: wt0.elapsed().as_millis() as u64,
                                warning_count: 0,
                                error: Some(format!("worker LLM error: {e}")),
                            };
                        }
                    };

                    if streamed_any {
                        self.clear_streaming_preview(&sid, &stream_id);
                    }

                    let source = infer_slice_source(
                        &raw,
                        if w_dialect == "pc" { Some("pc") } else { None },
                    );
                    let commit = self.upsert_ui_slices(
                        &sid,
                        UpsertUiSlicesRequest {
                            target: Some(t_kw),
                            file: Some(t_file.clone()),
                            tokens_file: Some(tok_file),
                            foundation: None,
                            slices: vec![UiSliceSpec {
                                name: slice.name.clone(),
                                target: String::new(),
                                source,
                                frame: slice.frame,
                                implements: slice.implements,
                                props: slice.props,
                                variants: slice.variants,
                                imports: slice.imports,
                            }],
                            base_rev: Some(w_rev),
                        },
                        worker_actor.clone(),
                    );

                    let elapsed_ms = wt0.elapsed().as_millis() as u64;
                    match commit {
                        Ok(out) => {
                            if let Some(first) = out.slices.into_iter().next() {
                                if first.status == "committed" {
                                    self.emit(
                                        &sid,
                                        "shotgun_slice_ready",
                                        out.rev,
                                        json!({
                                            "runId": rid,
                                            "name": first.name,
                                            "file": t_file,
                                            "elapsedMs": elapsed_ms,
                                            "warningCount": first.warning_count,
                                        }),
                                    );
                                } else if streamed_any {
                                    self.abort_ui_slice_preview(
                                        &sid,
                                        &t_file,
                                        worker_actor.clone(),
                                        &stream_id,
                                    );
                                }
                                ShotgunSliceOutcome {
                                    name: first.name,
                                    status: first.status,
                                    elapsed_ms,
                                    warning_count: first.warning_count,
                                    error: first.error,
                                }
                            } else {
                                if streamed_any {
                                    self.abort_ui_slice_preview(
                                        &sid,
                                        &t_file,
                                        worker_actor.clone(),
                                        &stream_id,
                                    );
                                }
                                ShotgunSliceOutcome {
                                    name: slice.name,
                                    status: "failed".to_string(),
                                    elapsed_ms,
                                    warning_count: 0,
                                    error: Some("slice committer returned no result".into()),
                                }
                            }
                        }
                        Err(e) => {
                            if streamed_any {
                                self.abort_ui_slice_preview(
                                    &sid,
                                    &t_file,
                                    worker_actor.clone(),
                                    &stream_id,
                                );
                            }
                            ShotgunSliceOutcome {
                                name: slice.name,
                                status: "failed".to_string(),
                                elapsed_ms,
                                warning_count: 0,
                                error: Some(e),
                            }
                        }
                    }
                }));
            }
        }
    }

    /// Run a stateless pipelined Shotgun fan-out directly against a live session.
    pub async fn run_shotgun(
        &self,
        session_id: &str,
        req: ShotgunRequest,
    ) -> Result<ShotgunOutcome, String> {
        let total_t0 = Instant::now();
        let prompt = req.prompt.trim();
        if prompt.is_empty() {
            return Err("Shotgun requires a non-empty `prompt`.".to_string());
        }
        let caps = self.designer.capabilities();
        if !caps.ready {
            return Err(
                "No LLM designer provider is configured (set GEMINI_API_KEY or ANTHROPIC_API_KEY)."
                    .to_string(),
            );
        }
        let architect_model = caps.model.clone();
        let worker_model = self.designer.fast_model();
        let run_id = format!(
            "shotgun-{}-{}",
            now_epoch_ms(),
            self.next_seq.fetch_add(1, Ordering::Relaxed)
        );

        // Stage 0: <20ms Zoom-0 Live AST Map
        let map_t0 = Instant::now();
        let (target_kw, target_file, tokens_file, start_rev, pc_files) = self
            .resolve_ui_slice_targets(
                session_id,
                req.target.as_deref(),
                req.file.as_deref(),
                req.tokens_file.as_deref(),
            )?;
        let dialect = resolve_worker_dialect(&target_kw, req.dialect.as_deref());
        let max_workers = req.max_workers.unwrap_or(8).clamp(1, 16);
        let live_map = dotwork_paperclip::synthesize_live_ast_map(&pc_files);
        let map_json = serde_json::to_string(&live_map).unwrap_or_else(|_| "{}".to_string());
        let map_ms = map_t0.elapsed().as_millis() as u64;

        self.emit(
            session_id,
            "shotgun_started",
            start_rev,
            json!({
                "runId": run_id,
                "prompt": prompt,
                "target": target_kw,
                "dialect": dialect,
                "file": target_file,
                "architectModel": architect_model,
                "workerModel": worker_model,
                "mapMs": map_ms,
                "existingComponents": live_map.components.len(),
            }),
        );

        // Stage 1 ⇄ Stage 2: Pipelined NDJSON Architect stream + zero-wait fast-tier workers
        let plan_t0 = Instant::now();
        let architect_sys = "You are the Dotwork Shotgun UI Architect. Given a user prompt and \
            the workspace Zoom-0 Live AST Map, decompose the UI into clean, independent component \
            slices for parallel workers.\n\
            Emit STRICT NDJSON (one compact JSON object per line, NO markdown fences, NO prose):\n\
            Line 1: {\"kind\":\"tokens\",\"summary\":string,\"themeTokens\":{name:cssValue},\"darkOverrides\":{name:cssValue},\"imports\":[{\"path\":string,\"alias\":string}],\"contracts\":[{\"name\":string,\"fields\":{k:type}}]}\n\
            Lines 2+: {\"kind\":\"slice\",\"name\":\"PascalCase\",\"role\":string,\"implements\":string|null,\"props\":{name:defaultValue},\"variants\":{group:[arm1,arm2]},\"frame\":[x,y,width,height],\"imports\":[{\"path\":string,\"alias\":string}],\"brief\":string}";
        let architect_user = format!(
            "Target: {target_kw}\nDialect: {dialect}\nTarget file: {target_file}\nPrompt: {prompt}\n\n\
             Workspace Live AST Map (Zoom-0):\n{map_json}"
        );

        let scanner = Arc::new(Mutex::new(NdjsonPlanScanner::default()));
        let (line_tx, mut line_rx) = mpsc::unbounded_channel::<PlanLine>();
        let scanner_cb = scanner.clone();
        let tx_cb = line_tx.clone();
        let on_arch_delta: TokenDeltaCallback = Arc::new(move |delta: &str| {
            for ev in scanner_cb.lock().push_delta(delta) {
                let _ = tx_cb.send(ev);
            }
        });

        let mut architect_fut = self
            .designer
            .vision_text_stream(architect_sys, &architect_user, &[], on_arch_delta);
        let mut architect_done = false;
        let mut plan_ms = 0u64;
        let mut active_workers: FuturesUnordered<
            Pin<Box<dyn Future<Output = ShotgunSliceOutcome> + Send + '_>>,
        > = FuturesUnordered::new();
        let mut slice_outcomes = Vec::new();
        let mut st = WaveDispatchState {
            session_id,
            run_id: &run_id,
            target_file: &target_file,
            tokens_file: &tokens_file,
            target_kw: &target_kw,
            dialect: &dialect,
            plan_only: req.plan_only,
            start_rev,
            semaphore: Arc::new(Semaphore::new(max_workers)),
            blueprint: ShotgunBlueprint::default(),
            shared_sys: None,
            wave_rev: req.base_rev,
            fanout_t0: None,
            pipelined: false,
        };

        let mut rx_open = true;
        while !architect_done || rx_open || !active_workers.is_empty() {
            tokio::select! {
                biased;

                maybe_line = line_rx.recv(), if rx_open => {
                    match maybe_line {
                        Some(ev) => self.dispatch_plan_line(ev, &mut st, architect_done, &mut active_workers),
                        None => rx_open = false,
                    }
                }

                arch_res = &mut architect_fut, if !architect_done => {
                    architect_done = true;
                    plan_ms = plan_t0.elapsed().as_millis() as u64;
                    arch_res.map_err(|e| format!("Shotgun Architect failed: {e}"))?;
                    for ev in scanner.lock().finish()? {
                        let _ = line_tx.send(ev);
                    }
                    while let Ok(ev) = line_rx.try_recv() {
                        self.dispatch_plan_line(ev, &mut st, true, &mut active_workers);
                    }
                    rx_open = false;

                    if st.blueprint.slices.is_empty() {
                        return Err("Architect blueprint returned 0 component slices.".to_string());
                    }
                    self.emit(
                        session_id,
                        "shotgun_plan",
                        start_rev,
                        json!({
                            "runId": run_id,
                            "summary": st.blueprint.summary,
                            "planMs": plan_ms,
                            "pipelined": st.pipelined,
                            "sliceCount": st.blueprint.slices.len(),
                            "slices": st.blueprint.slices.iter().map(|s| json!({
                                "name": s.name,
                                "role": s.role,
                                "frame": s.frame,
                            })).collect::<Vec<_>>(),
                        }),
                    );
                }

                Some(outcome) = active_workers.next(), if !active_workers.is_empty() => {
                    slice_outcomes.push(outcome);
                }
            }
        }

        drop(active_workers);
        let blueprint = st.blueprint;
        let pipelined = st.pipelined;
        let fanout_ms = st.fanout_t0.map(|t| t.elapsed().as_millis() as u64).unwrap_or(0);
        let elapsed_ms = total_t0.elapsed().as_millis() as u64;

        if req.plan_only {
            return Ok(ShotgunOutcome {
                run_id,
                file: target_file,
                tokens_file,
                target: target_kw,
                dialect,
                architect_model,
                worker_model,
                plan_only: true,
                pipelined: false,
                map_ms,
                plan_ms,
                fanout_ms: 0,
                elapsed_ms,
                blueprint,
                slices: Vec::new(),
                committed_components: Vec::new(),
                rev: start_rev,
            });
        }

        let committed_components: Vec<String> = slice_outcomes
            .iter()
            .filter(|s| s.status == "committed")
            .map(|s| s.name.clone())
            .collect();
        let final_rev = self
            .sessions
            .read()
            .get(session_id)
            .map(|s| s.rev)
            .unwrap_or(start_rev);

        self.emit(
            session_id,
            "shotgun_completed",
            final_rev,
            json!({
                "runId": run_id,
                "file": target_file,
                "target": target_kw,
                "dialect": dialect,
                "architectModel": architect_model,
                "workerModel": worker_model,
                "pipelined": pipelined,
                "mapMs": map_ms,
                "planMs": plan_ms,
                "fanoutMs": fanout_ms,
                "elapsedMs": elapsed_ms,
                "committedComponents": committed_components,
            }),
        );

        Ok(ShotgunOutcome {
            run_id,
            file: target_file,
            tokens_file,
            target: target_kw,
            dialect,
            architect_model,
            worker_model,
            plan_only: false,
            pipelined,
            map_ms,
            plan_ms,
            fanout_ms,
            elapsed_ms,
            blueprint,
            slices: slice_outcomes,
            committed_components,
            rev: final_rev,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ndjson_scanner_emits_lines_incrementally_and_falls_back_to_monolithic_json() {
        let stream = concat!(
            "{\"kind\":\"tokens\",\"summary\":\"Editorial\",\"themeTokens\":{\"accent\":\"#b83724\"}}\n",
            "{\"kind\":\"slice\",\"name\":\"metric_strip\",\"role\":\"KPI\",\"brief\":\"KPI\"}\n"
        );
        let mut sc = NdjsonPlanScanner::default();
        let mut evs = Vec::new();
        for ch in stream.as_bytes().chunks(7) {
            evs.extend(sc.push_delta(std::str::from_utf8(ch).unwrap()));
        }
        evs.extend(sc.finish().unwrap());
        assert_eq!(evs.len(), 2);
        assert!(matches!(evs[0], PlanLine::Tokens { .. }));
        assert!(matches!(evs[1], PlanLine::Slice(ref s) if s.name == "MetricStrip"));

        let mono = r##"```json
{"summary":"Legacy","themeTokens":{"accent":"#b83724"},"slices":[{"name":"HeroCard","role":"Hero","brief":"Hero"}]}
```"##;
        let mut sc2 = NdjsonPlanScanner::default();
        assert!(sc2.push_delta(mono).is_empty());
        let evs2 = sc2.finish().unwrap();
        assert_eq!(evs2.len(), 2);
        assert!(matches!(evs2[1], PlanLine::Slice(ref s) if s.name == "HeroCard"));
    }
}
