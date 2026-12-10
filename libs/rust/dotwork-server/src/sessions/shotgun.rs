//! First-class Shotgun Parallel UI Synthesis Engine (`Architect → Parallel Fast-Model Fan-Out →
//! In-Process Strict `.pc` Lowering → Live `UpsertComponentSource` Streaming`).
//!
//! Runs directly against any live `SessionStore` session (Day-0 greenfield OR Day-90 brownfield):
//! 1. Synthesizes a `< 20ms` Zoom-0 [`dotwork_paperclip::LiveAstMap`] of the live workspace.
//! 2. Calls `DesignerProvider::vision_json` ONCE to produce a typed [`ShotgunBlueprint`]
//!    (tokens, dark theme overrides, contracts, and non-overlapping `@frame` component slices).
//! 3. Non-destructively merges new tokens/contracts via `paperclip::graft::merge_pc_documents`.
//! 4. Fans out ALL component slices in parallel (`join_all` bounded by `max_workers`), lowers each
//!    HTML+Tailwind (or `.pc`) slice in-process via `paperclip_html::import::import_html_to_pc`,
//!    and streams each finished component live into the session via
//!    [`paperclip::MutationOp::UpsertComponentSource`] — zero lock contention, zero Designer
//!    clobbering, live HMR pop-in, and independent per-slice Undo!

use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Instant;

use futures_util::future::join_all;
use paperclip::MutationOp;
use paperclip_html::import::{
    import_html_to_pc, ContractBinding, ImportOptions, ImportTarget, TokenCatalog,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tokio::sync::Semaphore;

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
pub struct ShotgunSliceSpec {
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
    pub contracts: Vec<ShotgunContract>,
    #[serde(default)]
    pub slices: Vec<ShotgunSliceSpec>,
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
    pub plan_only: bool,
    pub map_ms: u64,
    pub plan_ms: u64,
    pub fanout_ms: u64,
    pub elapsed_ms: u64,
    pub blueprint: ShotgunBlueprint,
    pub slices: Vec<ShotgunSliceOutcome>,
    pub committed_components: Vec<String>,
    pub rev: u64,
}

fn parse_import_target(raw: &str) -> ImportTarget {
    match raw.trim().to_ascii_lowercase().as_str() {
        "swiftui" | "swift" | "ios" | "macos" => ImportTarget::SwiftUi,
        "compose" | "kotlin" | "android" => ImportTarget::Compose,
        _ => ImportTarget::Html,
    }
}

fn target_keyword(t: ImportTarget) -> &'static str {
    match t {
        ImportTarget::Html => "html",
        ImportTarget::SwiftUi => "swiftui",
        ImportTarget::Compose => "compose",
    }
}

fn sanitize_component_name(raw: &str, fallback_idx: usize) -> String {
    let mut out = String::new();
    let mut cap_next = true;
    for ch in raw.chars() {
        if ch.is_ascii_alphanumeric() {
            if cap_next {
                out.push(ch.to_ascii_uppercase());
                cap_next = false;
            } else {
                out.push(ch);
            }
        } else {
            cap_next = true;
        }
    }
    if out.is_empty() || !out.chars().next().is_some_and(|c| c.is_ascii_alphabetic()) {
        format!("Slice{}", fallback_idx + 1)
    } else {
        out
    }
}

fn strip_code_fences(raw: &str) -> String {
    let trimmed = raw.trim();
    if let Some(rest) = trimmed.strip_prefix("```") {
        let after_lang = rest
            .find('\n')
            .map(|i| &rest[i + 1..])
            .unwrap_or(rest);
        if let Some(end) = after_lang.rfind("```") {
            return after_lang[..end].trim().to_string();
        }
        return after_lang.trim().to_string();
    }
    trimmed.to_string()
}

fn extract_component_block_from_pc(pc_src: &str, expected_name: &str) -> Option<String> {
    let doc = paperclip::parse_document(pc_src, "slice.pc").ok()?;
    let comp = doc
        .components
        .iter()
        .find(|c| c.name == expected_name)
        .or_else(|| doc.components.first())?;
    let mut single = doc.clone();
    single.imports.clear();
    single.namespaces.clear();
    single.types.clear();
    single.tokens.clear();
    single.fonts.clear();
    single.variants.clear();
    single.token_variants.clear();
    single.styles.clear();
    single.triggers.clear();
    single.transitions.clear();
    single.frames.clear();
    single.lint_allows.clear();
    single.components = vec![comp.clone()];
    Some(paperclip::serialize_document(&single))
}

fn build_token_catalog_from_pc_files(
    pc_files: &BTreeMap<String, String>,
    tokens_file: &str,
) -> TokenCatalog {
    if let Some(src) = pc_files.get(tokens_file) {
        return TokenCatalog::from_tokens_pc(src);
    }
    for (rel, src) in pc_files {
        if rel.contains("token") || rel.contains("theme") {
            return TokenCatalog::from_tokens_pc(src);
        }
    }
    TokenCatalog::default()
}

fn build_tokens_doc_from_blueprint(
    target_kw: &str,
    blueprint: &ShotgunBlueprint,
) -> Option<String> {
    if blueprint.theme_tokens.is_empty() && blueprint.dark_overrides.is_empty() {
        return None;
    }
    let mut out = format!("target {target_kw}\n\n");
    for (name, val) in &blueprint.theme_tokens {
        let safe_name: String = name
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || *c == '_')
            .collect();
        if !safe_name.is_empty() && !val.trim().is_empty() {
            out.push_str(&format!("public token {safe_name} = {}\n", val.trim()));
        }
    }
    if !blueprint.dark_overrides.is_empty() {
        out.push_str("\npublic variant dark\ntoken variant dark {\n");
        for (name, val) in &blueprint.dark_overrides {
            let safe_name: String = name
                .chars()
                .filter(|c| c.is_ascii_alphanumeric() || *c == '_')
                .collect();
            if !safe_name.is_empty() && !val.trim().is_empty() {
                out.push_str(&format!("  {safe_name}: {}\n", val.trim()));
            }
        }
        out.push_str("}\n");
    }
    Some(out)
}

fn parse_blueprint_json(v: &Value) -> Result<ShotgunBlueprint, String> {
    let mut bp: ShotgunBlueprint = serde_json::from_value(v.clone())
        .map_err(|e| format!("Architect returned invalid ShotgunBlueprint JSON: {e}"))?;
    if bp.slices.is_empty() {
        return Err("Architect blueprint returned 0 component slices.".to_string());
    }
    // Sanitize component names & guarantee non-overlapping Studio canvas @frame bounds.
    for (idx, slice) in bp.slices.iter_mut().enumerate() {
        slice.name = sanitize_component_name(&slice.name, idx);
        if slice.frame.is_none() {
            let col = (idx % 3) as f64;
            let row = (idx / 3) as f64;
            slice.frame = Some([40.0 + col * 460.0, 40.0 + row * 380.0, 400.0, 300.0]);
        }
    }
    Ok(bp)
}

impl SessionStore {
    /// Run a full Shotgun Parallel UI Synthesis wave directly against a live workspace session.
    ///
    /// Streams live events (`shotgun_started`, `shotgun_plan`, `shotgun_slice_ready`,
    /// `shotgun_completed`) and commits every finished component via
    /// `MutationOp::UpsertComponentSource` so concurrent Studio edits survive untouched.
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
        if !self.designer.capabilities().ready {
            return Err(
                "No LLM designer provider is configured (set GEMINI_API_KEY or ANTHROPIC_API_KEY)."
                    .to_string(),
            );
        }

        let run_id = format!(
            "shotgun-{}-{}",
            now_epoch_ms(),
            self.next_seq.fetch_add(1, Ordering::Relaxed)
        );

        // Stage 0: <20ms Zoom-0 Live AST Map of the session workspace
        let map_t0 = Instant::now();
        let (pc_files, default_target, default_file, default_tokens_file, start_rev) = {
            let guard = self.sessions.read();
            let s = guard
                .get(session_id)
                .ok_or_else(|| format!("Session \"{session_id}\" not found."))?;
            let pc_files = s.workspace.text_map_under("pc/");
            let active_entry = s
                .pc_entries
                .iter()
                .find(|e| e.active)
                .or_else(|| s.pc_entries.first());
            let target = active_entry
                .map(|e| e.target.clone())
                .unwrap_or_else(|| "html".to_string());
            let file = active_entry
                .map(|e| e.path.clone())
                .unwrap_or_else(|| "app.pc".to_string());
            let tokens_file = if pc_files.contains_key("tokens.pc") {
                "tokens.pc".to_string()
            } else if pc_files.contains_key("theme.pc") {
                "theme.pc".to_string()
            } else {
                "tokens.pc".to_string()
            };
            (pc_files, target, file, tokens_file, s.rev)
        };

        let target_str = req.target.unwrap_or(default_target);
        let import_target = parse_import_target(&target_str);
        let target_kw = target_keyword(import_target).to_string();
        let target_file = req
            .file
            .unwrap_or(default_file)
            .trim_start_matches('/')
            .trim_start_matches("pc/")
            .to_string();
        let tokens_file = req
            .tokens_file
            .unwrap_or(default_tokens_file)
            .trim_start_matches('/')
            .trim_start_matches("pc/")
            .to_string();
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
                "file": target_file,
                "mapMs": map_ms,
                "existingComponents": live_map.components.len(),
            }),
        );

        // Stage 1: Single Architect call -> typed ShotgunBlueprint JSON
        let plan_t0 = Instant::now();
        let architect_sys = "You are the Dotwork Shotgun UI Architect. Given a user request and the \
            workspace's Zoom-0 Live AST Map, decompose the UI into clean, independent, composable \
            component slices that parallel worker models can build simultaneously. Return STRICT JSON \
            ONLY matching: {\"summary\": string, \"themeTokens\": {name: cssValue}, \
            \"darkOverrides\": {name: cssValue}, \"contracts\": [{\"name\": string, \"fields\": {k: type}}], \
            \"slices\": [{\"name\": \"PascalCase\", \"role\": string, \"implements\": string|null, \
            \"props\": {name: defaultValue}, \"variants\": {group: [arm1, arm2]}, \
            \"frame\": [x, y, width, height], \"brief\": string}]}.";
        let architect_user = format!(
            "Target: {target_kw}\nTarget file: {target_file}\nPrompt: {prompt}\n\n\
             Workspace Live AST Map (Zoom-0):\n{map_json}"
        );
        let plan_val = self
            .designer
            .vision_json(architect_sys, &architect_user, &[])
            .await
            .map_err(|e| format!("Shotgun Architect failed: {e}"))?;
        let blueprint = parse_blueprint_json(&plan_val)?;
        let plan_ms = plan_t0.elapsed().as_millis() as u64;

        self.emit(
            session_id,
            "shotgun_plan",
            start_rev,
            json!({
                "runId": run_id,
                "summary": blueprint.summary,
                "planMs": plan_ms,
                "sliceCount": blueprint.slices.len(),
                "slices": blueprint.slices.iter().map(|s| json!({
                    "name": s.name,
                    "role": s.role,
                    "frame": s.frame,
                })).collect::<Vec<_>>(),
            }),
        );

        if req.plan_only {
            let elapsed_ms = total_t0.elapsed().as_millis() as u64;
            return Ok(ShotgunOutcome {
                run_id,
                file: target_file,
                tokens_file,
                target: target_kw,
                plan_only: true,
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

        // Stage 2: Non-destructively merge blueprint tokens into `tokens_file` and ensure `target_file` exists.
        let mut live_pc_files = pc_files;
        if let Some(new_tokens_src) = build_tokens_doc_from_blueprint(&target_kw, &blueprint) {
            if let Ok(incoming_tok_doc) = paperclip::parse_document(&new_tokens_src, &tokens_file) {
                let merged_tok_src = if let Some(existing_src) = live_pc_files.get(&tokens_file) {
                    if let Ok(existing_doc) = paperclip::parse_document(existing_src, &tokens_file) {
                        // Base = empty doc, Left = existing Designer tokens (wins ties!), Right = blueprint tokens.
                        let empty_base = paperclip::Document {
                            target: Some(target_kw.clone()),
                            ..Default::default()
                        };
                        let mres = paperclip::graft::merge_pc_documents(
                            &empty_base,
                            &existing_doc,
                            &incoming_tok_doc,
                        );
                        paperclip::serialize_document(&mres.merged)
                    } else {
                        new_tokens_src
                    }
                } else {
                    new_tokens_src
                };
                let _ = self.write_pc_file_reconciled(
                    session_id,
                    &tokens_file,
                    &merged_tok_src,
                    Actor::new("agent:shotgun-architect", ParticipantKind::Agent, "Shotgun Architect"),
                    None,
                    ConflictPolicy::LastWriteWins,
                );
                live_pc_files.insert(tokens_file.clone(), merged_tok_src);
            }
        }

        if !live_pc_files.contains_key(&target_file) {
            let import_line = if live_pc_files.contains_key(&tokens_file) && tokens_file != target_file {
                format!("import \"./{tokens_file}\" as t\n")
            } else {
                String::new()
            };
            let seed = format!("target {target_kw}\n{import_line}");
            let _ = self.write_pc_file_reconciled(
                session_id,
                &target_file,
                &seed,
                Actor::new("agent:shotgun-architect", ParticipantKind::Agent, "Shotgun Architect"),
                None,
                ConflictPolicy::LastWriteWins,
            );
            live_pc_files.insert(target_file.clone(), seed);
        }

        let token_catalog = Arc::new(build_token_catalog_from_pc_files(&live_pc_files, &tokens_file));
        let token_names_summary = blueprint
            .theme_tokens
            .iter()
            .map(|(k, v)| format!("{k}={v}"))
            .collect::<Vec<_>>()
            .join(", ");
        let base_rev_for_wave = req.base_rev.unwrap_or_else(|| {
            self.sessions
                .read()
                .get(session_id)
                .map(|s| s.rev)
                .unwrap_or(start_rev)
        });
        let has_tokens_import = live_pc_files.contains_key(&tokens_file) && tokens_file != target_file;

        // Stage 3: True parallel worker fan-out -> in-process strict `.pc` lowering -> live UpsertComponentSource!
        let fanout_t0 = Instant::now();
        let sem = Arc::new(Semaphore::new(max_workers));
        let noop_delta: crate::designer::TokenDeltaCallback = Arc::new(|_| {});

        let futs = blueprint.slices.iter().cloned().enumerate().map(|(idx, slice)| {
            let sem = sem.clone();
            let token_catalog = token_catalog.clone();
            let target_file = target_file.clone();
            let tokens_file = tokens_file.clone();
            let target_kw = target_kw.clone();
            let token_names_summary = token_names_summary.clone();
            let run_id = run_id.clone();
            let noop_delta = noop_delta.clone();
            let session_id = session_id.to_string();

            async move {
                let _permit = sem.acquire_owned().await.ok();
                let wt0 = Instant::now();
                let worker_sys = format!(
                    "You are a Dotwork Shotgun slice worker targeting `{target_kw}`. \
                     Return ONLY clean semantic HTML with Tailwind utility classes (or a single \
                     valid Paperclip `public component {}` block). Use no JavaScript, no prose, \
                     no markdown explanation. Available tokens: [{token_names_summary}].",
                    slice.name
                );
                let slice_prompt = format!(
                    "Build component `{}` (role: {}).\nProps: {:?}\nVariants: {:?}\nDesign brief: {}",
                    slice.name, slice.role, slice.props, slice.variants, slice.brief
                );

                let raw = match self
                    .designer
                    .vision_text_stream(&worker_sys, &slice_prompt, &[], noop_delta)
                    .await
                {
                    Ok(txt) => strip_code_fences(&txt),
                    Err(e) => {
                        return ShotgunSliceOutcome {
                            name: slice.name,
                            status: "failed".to_string(),
                            elapsed_ms: wt0.elapsed().as_millis() as u64,
                            warning_count: 0,
                            error: Some(format!("worker LLM error: {e}")),
                        };
                    }
                };

                // Lower HTML+Tailwind in-process (or accept direct `.pc` component block).
                let (comp_block, warning_count) = if let Some(direct) =
                    extract_component_block_from_pc(&raw, &slice.name)
                {
                    (direct, 0usize)
                } else {
                    let frame_tuple = slice.frame.map(|f| {
                        (
                            f[0].round() as i32,
                            f[1].round() as i32,
                            f[2].max(120.0).round() as u32,
                            f[3].max(80.0).round() as u32,
                        )
                    });
                    let contract = if !slice.props.is_empty() || !slice.variants.is_empty() {
                        Some(ContractBinding {
                            import_path: String::new(),
                            namespace: String::new(),
                            contract_name: slice.implements.clone().unwrap_or_default(),
                            required_props: slice.props.clone(),
                            variants: slice.variants.clone(),
                        })
                    } else {
                        None
                    };
                    let opts = ImportOptions {
                        target: import_target,
                        component_name: Some(slice.name.clone()),
                        token_import: has_tokens_import.then(|| format!("./{tokens_file}")),
                        token_alias: "t".to_string(),
                        tokens: (*token_catalog).clone(),
                        contract,
                        frame: frame_tuple,
                        strict_tokens: false,
                        auto_a11y: true,
                        auto_dedupe: true,
                        ..Default::default()
                    };
                    let imported = import_html_to_pc(&raw, &opts);
                    let warnings = imported.diagnostics.len();
                    match extract_component_block_from_pc(&imported.pc_source, &slice.name) {
                        Some(block) => (block, warnings),
                        None => {
                            return ShotgunSliceOutcome {
                                name: slice.name,
                                status: "failed".to_string(),
                                elapsed_ms: wt0.elapsed().as_millis() as u64,
                                warning_count: warnings,
                                error: Some("imported slice produced no parseable component".into()),
                            };
                        }
                    }
                };

                // Immediately stream this finished component into the live Session via disjoint
                // `MutationOp::UpsertComponentSource` (0 conflicts across parallel workers & Designer!).
                let worker_actor = Actor::new(
                    format!("agent:shotgun-worker-{idx}"),
                    ParticipantKind::Agent,
                    format!("Shotgun: {}", slice.name),
                );
                let commit_res = self.reconcile_batch(
                    &session_id,
                    worker_actor,
                    &format!("Shotgun upsert {}", slice.name),
                    Some(base_rev_for_wave),
                    vec![StateOp::Pc {
                        path: target_file.clone(),
                        op: MutationOp::UpsertComponentSource {
                            name: slice.name.clone(),
                            source: comp_block,
                        },
                    }],
                    ConflictPolicy::RejectOnConflict,
                );

                let elapsed_ms = wt0.elapsed().as_millis() as u64;
                match commit_res {
                    Ok(outcome) => match outcome.status {
                        ReconcileStatus::Committed { .. } => {
                            self.emit(
                                &session_id,
                                "shotgun_slice_ready",
                                outcome.rev,
                                json!({
                                    "runId": run_id,
                                    "name": slice.name,
                                    "file": target_file,
                                    "elapsedMs": elapsed_ms,
                                    "warningCount": warning_count,
                                }),
                            );
                            ShotgunSliceOutcome {
                                name: slice.name,
                                status: "committed".to_string(),
                                elapsed_ms,
                                warning_count,
                                error: None,
                            }
                        }
                        other => ShotgunSliceOutcome {
                            name: slice.name,
                            status: "failed".to_string(),
                            elapsed_ms,
                            warning_count,
                            error: Some(format!("reconciler rejected slice: {other:?}")),
                        },
                    },
                    Err(e) => ShotgunSliceOutcome {
                        name: slice.name,
                        status: "failed".to_string(),
                        elapsed_ms,
                        warning_count,
                        error: Some(e),
                    },
                }
            }
        });

        let slices = join_all(futs).await;
        let fanout_ms = fanout_t0.elapsed().as_millis() as u64;
        let elapsed_ms = total_t0.elapsed().as_millis() as u64;

        let committed_components: Vec<String> = slices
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
            plan_only: false,
            map_ms,
            plan_ms,
            fanout_ms,
            elapsed_ms,
            blueprint,
            slices,
            committed_components,
            rev: final_rev,
        })
    }
}
