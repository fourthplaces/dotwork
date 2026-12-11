//! Stateless Pipelined Parallel Fan-Out (`Layer 3` of Dotwork's parallel authoring architecture).
//!
//! One single job: turn a raw prompt into parallel verified slices via:
//!   `< 20ms` Zoom-0 `LiveAstMap` -> 1 Smart-Tier NDJSON Architect stream (with co-located
//!   `NdjsonPlanScanner` + monolithic JSON fallback) ⇄ `tokio::select!` + `FuturesUnordered`
//!   Fast-Tier KV-cached workers -> delegates EVERY workspace write to Layer 2 [`super::ui_slices`].
//!
//! Zero polling loops, zero hand-rolled HTML parsers, zero preview overwrite races, zero leaked knobs.

use std::collections::{BTreeMap, BTreeSet};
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
use tokio::sync::{mpsc, watch, Semaphore};

use crate::designer::TokenDeltaCallback;

#[cfg(test)]
use super::ui_slices::frames_overlap_with_gutter;
use super::ui_slices::{
    collect_existing_frames, place_non_overlapping_frame, UpsertUiSlicesRequest,
};
use super::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ShotgunMode {
    /// Decompose one prompt into independent component slices built by parallel workers.
    #[default]
    DivideAndConquer,
    /// Run 2..=6 parallel workers on the same prompt (optionally with different models)
    /// onto side-by-side non-overlapping frames for visual comparison.
    SeparateVersions,
    /// Generate an initial design then iterate 1..=5 follow-up variations along an explicit
    /// `VariationAxis` (`layout`, `style`, or `creative`).
    ExploreVariations,
}

impl ShotgunMode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::DivideAndConquer => "divide_and_conquer",
            Self::SeparateVersions => "separate_versions",
            Self::ExploreVariations => "explore_variations",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VariationAxis {
    /// New spatial arrangement and hierarchy using the same visual style.
    #[default]
    Layout,
    /// Different visual direction, palette mood, and surface treatment.
    Style,
    /// Rethink concept, framing, and interaction drawing inspiration from another domain.
    Creative,
}

impl VariationAxis {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Layout => "layout",
            Self::Style => "style",
            Self::Creative => "creative",
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::Layout => "Layout",
            Self::Style => "Style",
            Self::Creative => "Creative",
        }
    }

    fn guidance(self) -> &'static str {
        match self {
            Self::Layout => {
                "Keep the same visual style, palette, and typography, but redesign the spatial layout, grid structure, and information hierarchy."
            }
            Self::Style => {
                "Keep the same content and structure, but explore a distinctly different visual direction, surface treatment, contrast, and mood."
            }
            Self::Creative => {
                "Rethink the concept, visual metaphor, and interactive framing from a fresh domain while still fulfilling every explicit user requirement."
            }
        }
    }
}

/// Optional per-turn swarm execution settings forwarded from Studio Chat's Run Settings popover.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChatRunSettings {
    /// `"auto"` (default router), `"divide_and_conquer"`, `"separate_versions"`, or `"explore_variations"`.
    #[serde(default)]
    pub mode: Option<String>,
    /// Worker or version count (`1..=6`).
    #[serde(default)]
    pub count: Option<usize>,
    /// Axis used by `"explore_variations"` (`layout`, `style`, or `creative`).
    #[serde(default)]
    pub variation_axis: Option<VariationAxis>,
    /// Optional per-worker model overrides (`["gemini:gemini-2.5-flash", "anthropic:claude-haiku-4-5"]`).
    #[serde(default)]
    pub worker_models: Vec<String>,
    /// Encourage bolder creative exploration.
    #[serde(default)]
    pub experiment_bold: bool,
}

impl ChatRunSettings {
    pub fn explicit_shotgun_mode(&self) -> Option<ShotgunMode> {
        match self.mode.as_deref().map(str::trim) {
            Some("divide_and_conquer") => Some(ShotgunMode::DivideAndConquer),
            Some("separate_versions") => Some(ShotgunMode::SeparateVersions),
            Some("explore_variations") => Some(ShotgunMode::ExploreVariations),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ShotgunRequest {
    pub prompt: String,
    #[serde(default)]
    pub mode: ShotgunMode,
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
    /// Optional per-worker model overrides (e.g. `["gemini:gemini-2.5-flash", "anthropic:claude-haiku-4-5"]`).
    /// Indexed by worker slot; empty entries fall back to the default fast model.
    #[serde(default)]
    pub worker_models: Vec<String>,
    /// Axis used by `ShotgunMode::ExploreVariations` (`layout`, `style`, or `creative`).
    #[serde(default)]
    pub variation_axis: VariationAxis,
    /// Encourage bolder creative exploration while still honoring explicit instructions & tokens.
    #[serde(default)]
    pub experiment_bold: bool,
    #[serde(default)]
    pub plan_only: bool,
    #[serde(default)]
    pub base_rev: Option<u64>,
    /// Optional conversational / selection / layout context (e.g. recent Studio Chat turns,
    /// active canvas selection, and `nextFrameOrigin`) forwarded to both the Architect and
    /// the shared KV-cached worker prompt so generated slices match ongoing discussion & code.
    #[serde(default)]
    pub context: Option<String>,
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
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file: Option<String>,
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
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub worker_id: Option<String>,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file: Option<String>,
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
    #[serde(default)]
    pub mode: ShotgunMode,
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
        if self.emitted_ndjson && self.slice_counter > 0 {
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
        let raw_val: Value = serde_json::from_str(&cleaned[start..=end])
            .map_err(|e| format!("Architect returned invalid ShotgunBlueprint JSON: {e}"))?;
        let raw_slices = raw_val
            .get("slices")
            .or_else(|| raw_val.get("components"))
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        let mut parsed_slices = Vec::new();
        for (i, sv) in raw_slices.iter().enumerate() {
            if let Some(mut sl) = parse_slice_plan(sv) {
                normalize_slice_plan(&mut sl, i);
                parsed_slices.push(sl);
            }
        }
        if parsed_slices.is_empty() {
            return Err("Architect blueprint returned 0 component slices.".to_string());
        }
        if !self.emitted_ndjson {
            let summary = raw_val
                .get("summary")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string();
            let theme_tokens = parse_string_map(raw_val.get("themeTokens"));
            let dark_overrides = parse_string_map(raw_val.get("darkOverrides"));
            let imports = parse_import_specs(raw_val.get("imports"));
            let contracts = raw_val
                .get("contracts")
                .and_then(|v| serde_json::from_value(v.clone()).ok())
                .unwrap_or_default();
            if !summary.is_empty()
                || !theme_tokens.is_empty()
                || !dark_overrides.is_empty()
                || !imports.is_empty()
            {
                out.push(PlanLine::Tokens {
                    summary,
                    theme_tokens,
                    dark_overrides,
                    imports,
                    contracts,
                });
            }
        }
        for sl in parsed_slices {
            out.push(PlanLine::Slice(sl));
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
                summary: val
                    .get("summary")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string(),
                theme_tokens: parse_string_map(val.get("themeTokens")),
                dark_overrides: parse_string_map(val.get("darkOverrides")),
                imports: parse_import_specs(val.get("imports")),
                contracts: val
                    .get("contracts")
                    .and_then(|v| serde_json::from_value(v.clone()).ok())
                    .unwrap_or_default(),
            }),
            "slice" | "component" => {
                let mut plan = parse_slice_plan(&val)?;
                normalize_slice_plan(&mut plan, self.slice_counter);
                self.slice_counter += 1;
                Some(PlanLine::Slice(plan))
            }
            _ => None,
        }
    }
}

fn json_scalar_to_string(v: &Value) -> Option<String> {
    match v {
        Value::String(s) => Some(s.clone()),
        Value::Number(n) => Some(n.to_string()),
        Value::Bool(b) => Some(b.to_string()),
        Value::Object(obj) => obj
            .get("default")
            .and_then(json_scalar_to_string)
            .or_else(|| obj.get("value").and_then(json_scalar_to_string))
            .or_else(|| obj.get("type").and_then(json_scalar_to_string)),
        _ => None,
    }
}

fn parse_string_map(val: Option<&Value>) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    let Some(obj) = val.and_then(Value::as_object) else {
        return out;
    };
    for (k, v) in obj {
        if let Some(s) = json_scalar_to_string(v) {
            out.insert(k.clone(), s);
        }
    }
    out
}

fn parse_variants_map(val: Option<&Value>) -> BTreeMap<String, Vec<String>> {
    let mut out = BTreeMap::new();
    let Some(obj) = val.and_then(Value::as_object) else {
        return out;
    };
    for (k, v) in obj {
        let arms: Vec<String> = match v {
            Value::Array(arr) => arr
                .iter()
                .filter_map(json_scalar_to_string)
                .filter(|s| !s.trim().is_empty())
                .collect(),
            Value::String(s) => s
                .split('|')
                .map(|part| part.trim().to_string())
                .filter(|s| !s.is_empty())
                .collect(),
            _ => Vec::new(),
        };
        if !arms.is_empty() {
            out.insert(k.clone(), arms);
        }
    }
    out
}

fn parse_frame_opt(val: Option<&Value>) -> Option<[f64; 4]> {
    match val? {
        Value::Array(arr) if arr.len() >= 4 => Some([
            arr[0].as_f64()?,
            arr[1].as_f64()?,
            arr[2].as_f64()?,
            arr[3].as_f64()?,
        ]),
        Value::Object(obj) => Some([
            obj.get("x").and_then(Value::as_f64).unwrap_or(40.0),
            obj.get("y").and_then(Value::as_f64).unwrap_or(40.0),
            obj.get("width")
                .or_else(|| obj.get("w"))
                .and_then(Value::as_f64)
                .unwrap_or(400.0),
            obj.get("height")
                .or_else(|| obj.get("h"))
                .and_then(Value::as_f64)
                .unwrap_or(300.0),
        ]),
        _ => None,
    }
}

fn parse_import_specs(val: Option<&Value>) -> Vec<UiImportSpec> {
    let Some(arr) = val.and_then(Value::as_array) else {
        return Vec::new();
    };
    arr.iter()
        .filter_map(|item| {
            let obj = item.as_object()?;
            let path = obj.get("path").and_then(Value::as_str)?.trim().to_string();
            let alias = obj
                .get("alias")
                .or_else(|| obj.get("namespace"))
                .and_then(Value::as_str)?
                .trim()
                .to_string();
            if path.is_empty() || alias.is_empty() {
                None
            } else {
                Some(UiImportSpec { path, alias })
            }
        })
        .collect()
}

fn parse_slice_plan(val: &Value) -> Option<ShotgunSlicePlan> {
    let obj = val.as_object()?;
    let name = obj
        .get("name")
        .or_else(|| obj.get("component"))
        .and_then(Value::as_str)?
        .trim()
        .to_string();
    if name.is_empty() {
        return None;
    }
    Some(ShotgunSlicePlan {
        name,
        role: obj
            .get("role")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string(),
        target: obj
            .get("target")
            .and_then(Value::as_str)
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty()),
        file: obj
            .get("file")
            .and_then(Value::as_str)
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty()),
        implements: obj
            .get("implements")
            .and_then(Value::as_str)
            .map(str::to_string)
            .filter(|s| !s.trim().is_empty()),
        props: parse_string_map(obj.get("props")),
        variants: parse_variants_map(obj.get("variants")),
        frame: parse_frame_opt(obj.get("frame")),
        imports: parse_import_specs(obj.get("imports")),
        brief: obj
            .get("brief")
            .or_else(|| obj.get("description"))
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string(),
    })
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

/// Build a compact, deterministic target schema summary from registered built-in + `engines/*/schema.json`
/// targets so fast-tier workers author valid elements & typed args on the first shot.
fn summarize_target_schema(
    target_kw: &str,
    engine_files: &BTreeMap<String, String>,
) -> String {
    let reg = session_engine_registry(engine_files);
    let schemas = reg.schema_registry();
    let Some(schema) = schemas.get(target_kw) else {
        return String::new();
    };
    let mut lines = Vec::new();
    for el in schema.elements.iter().take(20) {
        let mut arg_parts = Vec::new();
        if !el.args.is_empty() {
            for a in el.args.iter().take(12) {
                if !a.enum_values.is_empty() {
                    arg_parts.push(format!("{}: {}", a.name, a.enum_values.join("|")));
                } else {
                    arg_parts.push(format!("{}: {}", a.name, a.arg_type));
                }
            }
        } else {
            for a in el.allowed_args.iter().take(12) {
                arg_parts.push(a.clone());
            }
        }
        if arg_parts.is_empty() {
            lines.push(format!("- `{}`", el.tag));
        } else {
            lines.push(format!("- `{}({})`", el.tag, arg_parts.join(", ")));
        }
    }
    if lines.is_empty() {
        String::new()
    } else {
        format!(
            "Registered `{target_kw}` elements:\n{}",
            lines.join("\n")
        )
    }
}

/// Pure capability predicate: returns `true` when an engine's declared [`EnginePipelineSpec`]
/// requires an interactive or multimodal pipeline (image generation, layer slicing, vision critique,
/// or intake Q&A) rather than fast declarative `.pc` authoring. Zero hardcoded engine names.
pub(crate) fn engine_requires_interactive_pipeline(
    spec: &crate::synthesis::EnginePipelineSpec,
) -> bool {
    spec.supports_layer_slicing
        || spec.stages.iter().any(|st| {
            matches!(
                st.host_capability.as_deref(),
                Some("ai_image" | "vision")
            )
        })
}

/// JSON-level equivalent of [`engine_requires_interactive_pipeline`] for `brief["pipelines"]`
/// and `engines/*/schema.json` (aligned with DW Beyond's `clarifiers` + legacy `intakeQuestions`).
pub(crate) fn pipeline_json_requires_interactive(p: &Value) -> bool {
    if p.get("supportsLayerSlicing").and_then(Value::as_bool) == Some(true) {
        return true;
    }
    if p.get("clarifiers")
        .and_then(Value::as_array)
        .is_some_and(|arr| {
            arr.iter()
                .any(|c| c.get("when").and_then(Value::as_str) != Some("never"))
        })
    {
        return true;
    }
    if p.get("intakeQuestions")
        .and_then(Value::as_array)
        .is_some_and(|a| !a.is_empty())
    {
        return true;
    }
    p.get("stages")
        .and_then(Value::as_array)
        .is_some_and(|stages| {
            stages.iter().any(|st| {
                matches!(
                    st.get("hostCapability").and_then(Value::as_str),
                    Some("ai_image" | "vision")
                )
            })
        })
}

fn target_platform_name(target_kw: &str) -> &'static str {
    match target_kw.trim().to_ascii_lowercase().as_str() {
        "swiftui" | "swift" | "ios" | "macos" => "ios",
        "compose" | "kotlin" | "android" => "android",
        _ => "web",
    }
}

/// Check whether a registered engine supports the parent target's platform (`web`, `ios`, `android`),
/// reading DW Beyond's optional `pipeline.platforms` / `platforms` array from `schema.json` and
/// falling back cleanly to `runtime` (`portable-gpu` -> all platforms, `web-dom` -> `web`).
fn collect_engine_platforms_map(
    engine_files: &BTreeMap<String, String>,
) -> BTreeMap<String, Vec<String>> {
    let mut out = BTreeMap::new();
    // Built-in portable GPU targets run everywhere.
    let all_platforms = vec!["web".to_string(), "ios".to_string(), "android".to_string()];
    out.insert("dotwork/skin".to_string(), all_platforms.clone());
    out.insert("dotwork/brushwork".to_string(), all_platforms.clone());

    for (rel, content) in engine_files {
        if !rel.ends_with("/schema.json") && rel != "schema.json" {
            continue;
        }
        let Ok(val) = serde_json::from_str::<Value>(content) else {
            continue;
        };
        let Some(id) = val
            .get("id")
            .or_else(|| val.get("target"))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
        else {
            continue;
        };
        let explicit = val
            .get("pipeline")
            .and_then(|p| p.get("platforms"))
            .or_else(|| val.get("platforms"))
            .and_then(Value::as_array)
            .map(|arr| {
                arr.iter()
                    .filter_map(Value::as_str)
                    .map(|s| s.trim().to_ascii_lowercase())
                    .filter(|s| !s.is_empty())
                    .collect::<Vec<_>>()
            })
            .filter(|v| !v.is_empty());
        let platforms = explicit.unwrap_or_else(|| {
            match val.get("runtime").and_then(Value::as_str).unwrap_or("web-dom") {
                "portable-gpu" => all_platforms.clone(),
                "platform-adapter" => {
                    let mut inferred = Vec::new();
                    if let Some(pb) = val.get("platformBindings").and_then(Value::as_object) {
                        if pb.contains_key("web") {
                            inferred.push("web".to_string());
                        }
                        if pb.contains_key("swiftui") {
                            inferred.push("ios".to_string());
                            inferred.push("macos".to_string());
                        }
                        if pb.contains_key("compose") {
                            inferred.push("android".to_string());
                        }
                    }
                    if inferred.is_empty() {
                        vec!["web".to_string()]
                    } else {
                        inferred
                    }
                }
                _ => vec!["web".to_string()],
            }
        });
        out.insert(id.to_string(), platforms);
    }
    out
}

fn sanitize_child_pc_file(raw: Option<&str>, comp_name: &str) -> String {
    if let Some(r) = raw.map(str::trim).filter(|s| !s.is_empty()) {
        let cleaned = r
            .trim_start_matches('/')
            .trim_start_matches("./")
            .trim_start_matches("pc/");
        let stem_raw = cleaned.strip_suffix(".pc").unwrap_or(cleaned);
        if !stem_raw.is_empty()
            && !cleaned.contains("..")
            && !cleaned.contains('/')
            && !cleaned.contains('\\')
            && !cleaned.chars().any(|c| c.is_control())
            && stem_raw
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
        {
            return format!("{stem_raw}.pc");
        }
    }
    let mut snake = String::new();
    for (i, ch) in comp_name.chars().enumerate() {
        if ch.is_ascii_uppercase() {
            if i > 0 && !snake.ends_with('_') {
                snake.push('_');
            }
            snake.push(ch.to_ascii_lowercase());
        } else if ch.is_ascii_alphanumeric() {
            snake.push(ch);
        } else if !snake.is_empty() && !snake.ends_with('_') {
            snake.push('_');
        }
    }
    let stem = snake.trim_matches('_');
    if stem.is_empty() {
        "child_slice.pc".to_string()
    } else {
        format!("{stem}.pc")
    }
}

/// Detect whether raw HTML/PC worker output references a `<PascalCase>` tag (e.g. `<HeroLottie />`)
/// that might be a wave-created child slice emitted out-of-order after this parent slice.
fn raw_mentions_pascal_component_tag(raw: &str) -> bool {
    let bytes = raw.as_bytes();
    for i in 0..bytes.len().saturating_sub(2) {
        if bytes[i] == b'<' && bytes[i + 1].is_ascii_uppercase() {
            let mut j = i + 2;
            while j < bytes.len()
                && (bytes[j].is_ascii_alphanumeric() || bytes[j] == b'_' || bytes[j] == b'.')
            {
                j += 1;
            }
            if j > i + 2 && bytes.get(j).is_some_and(|&c| c == b' ' || c == b'/' || c == b'>' || c == b'\n' || c == b'\t') {
                return true;
            }
        }
    }
    false
}

fn collect_existing_mountables(
    pc_files: &BTreeMap<String, String>,
    parent_target: &str,
) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for (rel, src) in pc_files {
        let Ok(doc) = paperclip::parse_document(src, rel) else {
            continue;
        };
        let doc_target = doc.target.as_deref().unwrap_or("html");
        if doc_target == "any" || doc_target == parent_target {
            continue;
        }
        for comp in doc.components.iter().filter(|c| c.is_public) {
            out.push((comp.name.clone(), format!("./{rel}")));
        }
    }
    out
}

/// Summarize installed mixed-media engines for the Shotgun Architect, cleanly separating
/// declarative mountable targets (filtered by parent target `platforms` so web-only engines are
/// never advertised for iOS/Android) from interactive-pipeline engines.
fn summarize_installed_mixed_media_engines(
    engine_files: &BTreeMap<String, String>,
    pipeline_interactive: &BTreeMap<String, bool>,
    parent_target_kw: &str,
    parent_supports_child_mounts: bool,
) -> (String, BTreeSet<String>) {
    let reg = session_engine_registry(engine_files);
    let platforms_map = collect_engine_platforms_map(engine_files);
    let parent_platform = target_platform_name(parent_target_kw);
    let mut declarative_parts = Vec::new();
    let mut interactive_parts = Vec::new();
    let mut declarative_targets = BTreeSet::new();
    for cap in reg.capabilities_list() {
        if !cap.target_id.starts_with("custom/") && !cap.target_id.starts_with("dotwork/") {
            continue;
        }
        let supports_platform = platforms_map
            .get(&cap.target_id)
            .map_or(true, |plats| plats.iter().any(|p| p == parent_platform));
        if !supports_platform {
            continue;
        }
        let is_mountable = cap.composition.as_ref().is_some_and(|c| c.mountable);
        let is_interactive = pipeline_interactive
            .get(&cap.target_id)
            .copied()
            .unwrap_or(false);
        if is_interactive {
            interactive_parts.push(format!("{} ({})", cap.target_id, cap.label));
        } else {
            declarative_parts.push(format!("{} ({})", cap.target_id, cap.label));
            if parent_supports_child_mounts && is_mountable {
                declarative_targets.insert(cap.target_id.clone());
            }
        }
    }
    let mut lines = Vec::new();
    if !declarative_parts.is_empty() {
        lines.push(format!(
            "Installed mixed-media engines: {}",
            declarative_parts.join(", ")
        ));
    }
    if !interactive_parts.is_empty() {
        lines.push(format!(
            "Interactive-pipeline engines (leave a clean placeholder slot; do NOT author raw .pc): {}",
            interactive_parts.join(", ")
        ));
    }
    (lines.join("\n"), declarative_targets)
}

fn format_token_expr(expr: &paperclip::Expr) -> String {
    match expr {
        paperclip::Expr::HexColor(c) => c.clone(),
        paperclip::Expr::Measurement { value, unit } => format!("{value}{unit}"),
        paperclip::Expr::Number(n) => n.to_string(),
        paperclip::Expr::Bool(b) => b.to_string(),
        paperclip::Expr::Str(s) => s.clone(),
        paperclip::Expr::Keyword(k) | paperclip::Expr::Raw(k) => k.clone(),
        other => format!("{other:?}"),
    }
}

fn collect_namespace_token_pairs(
    prefix: &str,
    ns: &paperclip::ast::NamespaceDecl,
    out: &mut BTreeMap<String, String>,
) {
    for tok in &ns.tokens {
        out.insert(format!("{prefix}{}", tok.name), format_token_expr(&tok.value));
    }
    for child in &ns.namespaces {
        let next = format!("{prefix}{}.", child.name);
        collect_namespace_token_pairs(&next, child, out);
    }
}

/// Extract all existing public workspace tokens (including dotted namespace paths like
/// `palette.ink=#141210`) so Shotgun workers NEVER lose the existing palette even when the
/// Architect omits unchanged `themeTokens`.
fn collect_workspace_token_pairs(pc_files: &BTreeMap<String, String>) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    for (rel, src) in pc_files {
        let Ok(doc) = paperclip::parse_document(src, rel) else {
            continue;
        };
        for tok in doc.tokens.iter().filter(|t| t.is_public) {
            out.insert(tok.name.clone(), format_token_expr(&tok.value));
        }
        for ns in doc.namespaces.iter().filter(|n| n.is_public) {
            collect_namespace_token_pairs(&format!("{}.", ns.name), ns, &mut out);
        }
    }
    out
}

fn format_merged_token_summary(
    existing: &BTreeMap<String, String>,
    incoming: &BTreeMap<String, String>,
) -> String {
    let mut merged = existing.clone();
    for (k, v) in incoming {
        merged.entry(k.clone()).or_insert_with(|| v.clone());
    }
    merged
        .iter()
        .take(40)
        .map(|(k, v)| format!("{k}={v}"))
        .collect::<Vec<_>>()
        .join(", ")
}

fn summarize_workspace_components(live_map: &dotwork_paperclip::LiveAstMap) -> String {
    let mut parts = Vec::new();
    if !live_map.components.is_empty() {
        let comps: Vec<String> = live_map
            .components
            .iter()
            .take(16)
            .map(|c| {
                if c.props.is_empty() {
                    c.name.clone()
                } else {
                    format!("{}({})", c.name, c.props.join(", "))
                }
            })
            .collect();
        parts.push(format!("Existing workspace components: [{}].", comps.join(", ")));
    }
    if !live_map.public_styles.is_empty() {
        parts.push(format!(
            "Existing style mixins: [{}].",
            live_map.public_styles.iter().take(12).cloned().collect::<Vec<_>>().join(", ")
        ));
    }
    parts.join("\n")
}

/// Byte-identical static worker system prompt shared across ALL workers in a wave so Anthropic
/// `cache_control: ephemeral` and Gemini implicit prefix caching hit KV cache automatically.
#[allow(clippy::too_many_arguments)]
fn build_shared_worker_prompt(
    target_kw: &str,
    dialect: &str,
    token_summary: &str,
    schema_summary: &str,
    components_summary: &str,
    local_example: &str,
    conversation_context: &str,
) -> String {
    let mut out = if dialect == "pc" {
        format!(
            "You are a Dotwork Paperclip slice author targeting `{target_kw}`.\n\
             Output ONLY a single valid Paperclip `public component <Name> {{ ... }}` block. \
             Zero prose, zero markdown commentary, zero `target` or `import` headers.\n\
             Paperclip `.pc` grammar rules:\n\
             - Inside `public component Name {{ ... }}`, ONLY allowed declarations are `prop`, `variant`, and ONE `render RootTag rootId(arg: val) {{ ... }}`. NEVER put `token`, `style`, `const`, or `import` at component top level.\n\
             - Element args ALWAYS use colons `(key: value)`, NEVER equals `(key=value)`. NO semicolons, NO JSX `<Tag/>`, NO CSS braces inside args; string args use double quotes.\n\
             - Leaf text uses `text \"literal\"` inside an element block.\n\
             Available workspace tokens: [{token_summary}]."
        )
    } else {
        format!(
            "You are a Dotwork Shotgun slice worker targeting `{target_kw}`.\n\
             Output ONLY a single clean semantic HTML root element with standard Tailwind CSS utility classes. \
             NO Paperclip syntax, NO JSX expressions, NO JavaScript, NO `<style>` tags, NO markdown prose.\n\
             Interactive buttons must be >= 44px tall with clear contrast.\n\
             Match the workspace's existing palette, typography, spacing, and visual language.\n\
             Available workspace tokens: [{token_summary}]."
        )
    };
    if dialect == "pc" && !schema_summary.is_empty() {
        out.push_str("\n\n");
        out.push_str(schema_summary);
    }
    if !components_summary.is_empty() {
        out.push_str("\n\n");
        out.push_str(components_summary);
    }
    if !local_example.is_empty() {
        out.push_str("\n\nExisting code & visual style in this file (match this design language):\n");
        out.push_str(local_example);
    }
    if !conversation_context.is_empty() {
        out.push_str("\n\nRecent design discussion & canvas context:\n");
        out.push_str(conversation_context);
    }
    out
}

/// Build an instant themed ghost placeholder for layout targets (`html`, `swiftui`, `compose`)
/// rendered the millisecond `PlanLine::Slice` arrives from the Architect — before the worker's
/// first LLM token arrives — so perceived Time-to-First-Pixel drops below 1s.
fn build_ghost_slice_spec(slice: &ShotgunSlicePlan, target_kw: &str) -> UiSliceSpec {
    let role = if slice.role.trim().is_empty() {
        "Generating slice"
    } else {
        slice.role.trim()
    };
    let esc = |s: &str| {
        s.replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;")
    };
    let html = format!(
        "<section class=\"flex flex-col gap-3 p-6 rounded-xl border border-neutral-200 bg-neutral-50\">\
         <span class=\"text-xs uppercase tracking-wider text-neutral-400\">{}</span>\
         <h3 class=\"text-lg font-medium text-neutral-700\">{}</h3>\
         <div class=\"h-3 w-3/4 rounded bg-neutral-200\"></div>\
         <div class=\"h-3 w-1/2 rounded bg-neutral-200\"></div>\
         </section>",
        esc(role),
        esc(&slice.name),
    );
    UiSliceSpec {
        name: slice.name.clone(),
        target: target_kw.to_string(),
        source: dotwork_paperclip::slice::UiSliceSource::Html(html),
        frame: slice.frame,
        implements: None,
        props: BTreeMap::new(),
        variants: BTreeMap::new(),
        imports: slice.imports.clone(),
    }
}

/// RAII guard that immediately cleans up any lingering ghost/streaming slice previews across ALL
/// files touched by this Shotgun wave if `run_shotgun` is cancelled (e.g. Stop button) or exits
/// early — zero 30s TTL ghost leftovers!
struct ShotgunStreamCleanupGuard<'a> {
    store: &'a SessionStore,
    session_id: String,
    tracked_files: Arc<Mutex<BTreeSet<String>>>,
    stream_prefix: String,
    armed: bool,
}

impl Drop for ShotgunStreamCleanupGuard<'_> {
    fn drop(&mut self) {
        if !self.armed {
            return;
        }
        let stale_ids: Vec<String> = {
            let guard = self.store.sessions.read();
            guard
                .get(&self.session_id)
                .map(|s| {
                    s.streaming_pc_buffers
                        .keys()
                        .filter(|k| k.starts_with(&self.stream_prefix))
                        .cloned()
                        .collect()
                })
                .unwrap_or_default()
        };
        let files: Vec<String> = self.tracked_files.lock().iter().cloned().collect();
        let actor = Actor::new(
            "agent:shotgun-cleanup",
            ParticipantKind::Agent,
            "Shotgun Cleanup",
        );
        for sid in stale_ids {
            // Stream IDs have the format `shotgun:{run_id}:{file}:{comp}` — abort on the matching file
            // (or fallback across tracked files).
            let matched = files
                .iter()
                .find(|f| sid.starts_with(&format!("{}{f}:", self.stream_prefix)));
            if let Some(f) = matched {
                self.store
                    .abort_ui_slice_preview(&self.session_id, f, actor.clone(), &sid);
            } else {
                for f in &files {
                    self.store
                        .abort_ui_slice_preview(&self.session_id, f, actor.clone(), &sid);
                }
            }
        }
    }
}

/// Compute a gentle drafting cursor trajectory inside a slice's `@frame(x, y, w, h)` as
/// streaming `progress` advances from `0.0` to `1.0`.
fn frame_cursor_point(frame: Option<[f64; 4]>, progress: f64) -> Option<[f64; 2]> {
    let [fx, fy, fw, fh] = frame?;
    if !fx.is_finite() || !fy.is_finite() || !fw.is_finite() || !fh.is_finite() {
        return None;
    }
    let p = progress.clamp(0.0, 1.0);
    // Gentle diagonal + subtle wave across the interior of the artboard while tokens stream.
    let u = 0.16 + 0.68 * (0.5 + 0.5 * (p * std::f64::consts::PI * 1.5).sin());
    let v = 0.14 + 0.68 * p;
    Some([fx + fw * u, fy + fh * v])
}

/// Derive a clean PascalCase base component name from a freeform user prompt for
/// `SeparateVersions` / `ExploreVariations` frames (e.g. `"pricing card"` -> `"PricingCard"`).
fn derive_prompt_base_name(prompt: &str) -> String {
    const STOP: &[&str] = &[
        "a", "an", "the", "create", "build", "make", "design", "generate", "add", "new",
        "with", "for", "and", "or", "of", "to", "in", "on", "me", "please", "compare",
        "versions", "variations", "variants",
    ];
    let mut parts: Vec<String> = Vec::new();
    for raw in prompt.split(|c: char| !c.is_ascii_alphanumeric()) {
        let lower = raw.to_ascii_lowercase();
        if lower.len() < 2 || STOP.contains(&lower.as_str()) {
            continue;
        }
        let mut chars = lower.chars();
        if let Some(first) = chars.next() {
            let mut word = first.to_ascii_uppercase().to_string();
            word.push_str(chars.as_str());
            parts.push(word);
        }
        if parts.len() >= 3 {
            break;
        }
    }
    let joined = if parts.is_empty() {
        "Design".to_string()
    } else {
        parts.join("")
    };
    sanitize_component_name(&joined, 1)
}

fn unique_component_name(candidate: &str, used: &mut BTreeSet<String>) -> String {
    let base = sanitize_component_name(candidate, 1);
    if used.insert(base.clone()) {
        return base;
    }
    for n in 2..=99 {
        let next = format!("{base}{n}");
        if used.insert(next.clone()) {
            return next;
        }
    }
    format!("{base}Alt")
}

/// RAII drop guard that removes an individual Shotgun worker's live canvas cursor presence when
/// the worker finishes, fails, or is cancelled — zero lingering ghost cursors.
struct WorkerPresenceGuard<'a> {
    store: &'a SessionStore,
    session_id: String,
    agent_id: String,
    run_id: String,
}

impl Drop for WorkerPresenceGuard<'_> {
    fn drop(&mut self) {
        self.store
            .remove_presence_connection(&self.session_id, &self.agent_id, Some(&self.run_id));
    }
}

/// RAII drop guard that unregisters an active Shotgun run from `SessionStore::active_shotguns`
/// and cleans up any worker presence entries if the run ends or is dropped early.
struct ShotgunRunRegistryGuard<'a> {
    store: &'a SessionStore,
    session_id: String,
    run_id: String,
}

impl Drop for ShotgunRunRegistryGuard<'_> {
    fn drop(&mut self) {
        let worker_ids: Vec<String> = {
            let mut guard = self.store.active_shotguns.lock();
            guard
                .remove(&self.run_id)
                .map(|r| r.workers.keys().cloned().collect())
                .unwrap_or_default()
        };
        for wid in worker_ids {
            let agent_id = format!("agent:shotgun-{wid}");
            self.store
                .remove_presence_connection(&self.session_id, &agent_id, Some(&self.run_id));
        }
    }
}

struct SliceWorkerParams {
    session_id: String,
    run_id: String,
    worker_id: String,
    slice: ShotgunSlicePlan,
    target_kw: String,
    target_file: String,
    tokens_file: String,
    dialect: String,
    sys_prompt: Arc<String>,
    user_prompt: String,
    model_override: Option<String>,
    effective_model_label: String,
    activity_verb: String,
    w_rev: Option<u64>,
    sem: Arc<Semaphore>,
    run_cancel_all_rx: watch::Receiver<bool>,
    worker_cancel_rx: watch::Receiver<bool>,
    child_guard: Option<ChildCommitGuard>,
    shared_child_signals: Option<Arc<Mutex<Vec<watch::Receiver<bool>>>>>,
    arch_done_rx: Option<watch::Receiver<bool>>,
    has_mixed_engines: bool,
}

/// RAII signal fired when a child mixed-media slice finishes (committed OR failed/cancelled) so
/// parallel parent slices waiting before commit never deadlock and never miss a wakeup.
struct ChildCommitGuard(Option<watch::Sender<bool>>);

impl ChildCommitGuard {
    fn signal(&mut self) {
        if let Some(tx) = self.0.take() {
            let _ = tx.send(true);
        }
    }
}

impl Drop for ChildCommitGuard {
    fn drop(&mut self) {
        self.signal();
    }
}

struct WaveDispatchState<'a> {
    session_id: &'a str,
    run_id: &'a str,
    target_file: &'a str,
    tokens_file: &'a str,
    target_kw: &'a str,
    dialect: &'a str,
    engine_files: &'a BTreeMap<String, String>,
    declarative_mountable_targets: &'a BTreeSet<String>,
    existing_tokens: &'a BTreeMap<String, String>,
    schema_summary: &'a str,
    components_summary: &'a str,
    local_example: &'a str,
    conversation_context: &'a str,
    existing_mountables: &'a [(String, String)],
    worker_models: &'a [String],
    default_worker_model: &'a str,
    experiment_bold: bool,
    plan_only: bool,
    start_rev: u64,
    semaphore: Arc<Semaphore>,
    run_cancel_all_rx: watch::Receiver<bool>,
    tracked_files: Arc<Mutex<BTreeSet<String>>>,
    occupied_frames_by_file: BTreeMap<String, Vec<[f64; 4]>>,
    blueprint: ShotgunBlueprint,
    shared_sys_by_target: BTreeMap<(String, String), Arc<String>>,
    child_mount_list: Vec<(String, String)>,
    wave_child_signals: Arc<Mutex<Vec<watch::Receiver<bool>>>>,
    architect_done_rx: watch::Receiver<bool>,
    foundation_applied: bool,
    wave_rev: Option<u64>,
    fanout_t0: Option<Instant>,
    pipelined: bool,
}

impl SessionStore {
    /// Cancel either a single Shotgun worker (`worker_id = Some(...)`) or an entire active
    /// Shotgun wave (`worker_id = None`) on `session_id`.
    pub fn cancel_shotgun(
        &self,
        session_id: &str,
        run_id: Option<&str>,
        worker_id: Option<&str>,
    ) -> Result<Value, String> {
        let mut cancelled_workers: Vec<(String, String, String)> = Vec::new();
        let mut cancelled_runs: Vec<String> = Vec::new();
        {
            let guard = self.active_shotguns.lock();
            for run in guard.values() {
                if run.session_id != session_id {
                    continue;
                }
                if let Some(want_rid) = run_id.filter(|s| !s.trim().is_empty()) {
                    if run.run_id != want_rid {
                        continue;
                    }
                }
                if let Some(want_wid) = worker_id.filter(|s| !s.trim().is_empty()) {
                    if let Some(w) = run.workers.get(want_wid) {
                        let _ = w.cancel_tx.send(true);
                        cancelled_workers.push((
                            run.run_id.clone(),
                            w.worker_id.clone(),
                            w.name.clone(),
                        ));
                    }
                } else {
                    let _ = run.cancel_all_tx.send(true);
                    for w in run.workers.values() {
                        let _ = w.cancel_tx.send(true);
                    }
                    cancelled_runs.push(run.run_id.clone());
                }
            }
        }
        let rev = self
            .sessions
            .read()
            .get(session_id)
            .map(|s| s.rev)
            .unwrap_or(0);
        for (rid, wid, name) in &cancelled_workers {
            self.emit(
                session_id,
                "shotgun_worker_cancelled",
                rev,
                json!({
                    "runId": rid,
                    "workerId": wid,
                    "name": name,
                }),
            );
        }
        let cancelled = !cancelled_workers.is_empty() || !cancelled_runs.is_empty();
        Ok(json!({
            "ok": true,
            "cancelled": cancelled,
            "scope": if worker_id.is_some() { "worker" } else { "run" },
            "runIds": cancelled_runs,
            "workerIds": cancelled_workers.iter().map(|(_, wid, _)| wid.clone()).collect::<Vec<_>>(),
        }))
    }

    fn register_shotgun_worker(
        &self,
        run_id: &str,
        worker_id: &str,
        name: &str,
    ) -> watch::Receiver<bool> {
        let (cancel_tx, cancel_rx) = watch::channel(false);
        let mut guard = self.active_shotguns.lock();
        if let Some(run) = guard.get_mut(run_id) {
            if *run.cancel_all_tx.borrow() {
                let _ = cancel_tx.send(true);
            }
            run.workers.insert(
                worker_id.to_string(),
                ActiveShotgunWorkerHandle {
                    worker_id: worker_id.to_string(),
                    name: name.to_string(),
                    cancel_tx,
                },
            );
        }
        cancel_rx
    }

    /// Execute one Shotgun slice/version worker with:
    /// - Instant Ghost Artboard (for `html` dialect)
    /// - Live gliding `🤖` AI cursor + `cursorChat` presence across its `@frame(x, y, w, h)`
    /// - Cooperative per-worker AND whole-run cancellation (with RAII presence + preview cleanup)
    /// - Per-worker model override via `DesignerProvider::text_stream_with_model`
    /// - 30fps live preview streaming + 1-shot compiler-guided syntax repair + `upsert_ui_slices` commit
    async fn execute_slice_worker(&self, p: SliceWorkerParams) -> ShotgunSliceOutcome {
        let SliceWorkerParams {
            session_id: sid,
            run_id: rid,
            worker_id,
            slice,
            target_kw: t_kw,
            target_file: t_file,
            tokens_file: tok_file,
            dialect: w_dialect,
            sys_prompt: sys,
            user_prompt,
            model_override,
            effective_model_label,
            activity_verb,
            w_rev,
            sem,
            mut run_cancel_all_rx,
            mut worker_cancel_rx,
            mut child_guard,
            shared_child_signals,
            mut arch_done_rx,
            has_mixed_engines,
        } = p;

        let wt0 = Instant::now();
        let agent_id = format!("agent:shotgun-{worker_id}");
        let worker_actor = Actor::new(
            agent_id.clone(),
            ParticipantKind::Agent,
            format!("Shotgun: {}", slice.name),
        );
        let stream_id = format!("shotgun:{rid}:{t_file}:{}", slice.name);
        let _presence_guard = WorkerPresenceGuard {
            store: self,
            session_id: sid.clone(),
            agent_id: agent_id.clone(),
            run_id: rid.clone(),
        };

        if *worker_cancel_rx.borrow() || *run_cancel_all_rx.borrow() {
            return ShotgunSliceOutcome {
                worker_id: Some(worker_id),
                name: slice.name,
                model: Some(effective_model_label),
                target: Some(t_kw),
                file: Some(t_file),
                status: "cancelled".to_string(),
                elapsed_ms: wt0.elapsed().as_millis() as u64,
                warning_count: 0,
                error: Some("cancelled before start".to_string()),
            };
        }

        let start_rev = self.sessions.read().get(&sid).map(|s| s.rev).unwrap_or(0);
        self.emit(
            &sid,
            "shotgun_worker_started",
            start_rev,
            json!({
                "runId": rid,
                "workerId": worker_id,
                "name": slice.name,
                "model": effective_model_label,
                "target": t_kw,
                "file": t_file,
                "frame": slice.frame,
            }),
        );

        // Publish initial gliding AI cursor at the top-left interior of this worker's frame.
        self.set_agent_cursor_connection(
            &sid,
            &agent_id,
            Some(&rid),
            &worker_actor.name,
            Some(t_file.clone()),
            Some(slice.name.clone()),
            Some(slice.name.clone()),
            frame_cursor_point(slice.frame, 0.06),
            ParticipantActivity {
                status: ActivityStatus::Editing,
                label: Some(format!("{activity_verb} {}…", slice.name)),
                target_scope: Some(slice.name.clone()),
            },
            Some(45_000),
        );

        // Instant Ghost Artboard at exact @frame(x, y, w, h) — replaced in-place at 30fps as tokens arrive.
        let ghost_streamed = if w_dialect == "html" {
            let ghost = build_ghost_slice_spec(&slice, &t_kw);
            self.stream_ui_slice_preview(
                &sid,
                &t_file,
                Some(&tok_file),
                &ghost,
                worker_actor.clone(),
                &stream_id,
            )
            .unwrap_or(false)
        } else {
            false
        };

        let (delta_tx, mut delta_rx) = tokio::sync::mpsc::unbounded_channel::<String>();
        let on_delta: TokenDeltaCallback = Arc::new(move |chunk: &str| {
            let _ = delta_tx.send(chunk.to_string());
        });

        // Hold semaphore permit strictly during the LLM stream — drop BEFORE awaiting child
        // commit signals so even `max_workers == 1` can NEVER deadlock!
        let (raw_res, streamed_any, was_cancelled) = {
            let permit = tokio::select! {
                biased;
                _ = worker_cancel_rx.wait_for(|&c| c) => None,
                _ = run_cancel_all_rx.wait_for(|&c| c) => None,
                p = sem.clone().acquire_owned() => p.ok(),
            };
            if permit.is_none() || *worker_cancel_rx.borrow() || *run_cancel_all_rx.borrow() {
                (Err("cancelled".to_string()), ghost_streamed, true)
            } else {
                let _permit = permit;
                let mut stream_fut = self.designer.text_stream_with_model(
                    &sys,
                    &user_prompt,
                    model_override.as_deref(),
                    true,
                    on_delta,
                );
                let mut partial_buf = String::new();
                let mut last_preview: Option<Instant> = None;
                let mut last_cursor_tick = Instant::now();
                let mut streamed_any = ghost_streamed;
                let mut rx_open = true;
                let mut cancelled_mid_stream = false;

                let res = loop {
                    tokio::select! {
                        biased;

                        _ = worker_cancel_rx.wait_for(|&c| c) => {
                            cancelled_mid_stream = true;
                            break Err("cancelled".to_string());
                        }
                        _ = run_cancel_all_rx.wait_for(|&c| c) => {
                            cancelled_mid_stream = true;
                            break Err("cancelled".to_string());
                        }
                        maybe_chunk = delta_rx.recv(), if rx_open => {
                            match maybe_chunk {
                                Some(chunk) => {
                                    partial_buf.push_str(&chunk);
                                    let due = last_preview.is_none_or(|t| {
                                        t.elapsed() >= std::time::Duration::from_millis(33)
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
                                    if last_cursor_tick.elapsed() >= std::time::Duration::from_millis(260) {
                                        last_cursor_tick = Instant::now();
                                        let progress = (partial_buf.len() as f64 / 1200.0).clamp(0.08, 0.92);
                                        self.set_agent_cursor_connection(
                                            &sid,
                                            &agent_id,
                                            Some(&rid),
                                            &worker_actor.name,
                                            Some(t_file.clone()),
                                            Some(slice.name.clone()),
                                            Some(slice.name.clone()),
                                            frame_cursor_point(slice.frame, progress),
                                            ParticipantActivity {
                                                status: ActivityStatus::Editing,
                                                label: Some(format!("{activity_verb} {}…", slice.name)),
                                                target_scope: Some(slice.name.clone()),
                                            },
                                            Some(45_000),
                                        );
                                    }
                                }
                                None => rx_open = false,
                            }
                        }

                        res = &mut stream_fut => break res,
                    }
                };
                let any_cancelled =
                    cancelled_mid_stream || *worker_cancel_rx.borrow() || *run_cancel_all_rx.borrow();
                (res, streamed_any, any_cancelled)
            }
        };

        if was_cancelled {
            if streamed_any {
                self.abort_ui_slice_preview(&sid, &t_file, worker_actor.clone(), &stream_id);
            }
            if let Some(ref mut g) = child_guard {
                g.signal();
            }
            return ShotgunSliceOutcome {
                worker_id: Some(worker_id),
                name: slice.name,
                model: Some(effective_model_label),
                target: Some(t_kw),
                file: Some(t_file),
                status: "cancelled".to_string(),
                elapsed_ms: wt0.elapsed().as_millis() as u64,
                warning_count: 0,
                error: Some("cancelled by user".to_string()),
            };
        }

        let raw = match raw_res {
            Ok(txt) => txt,
            Err(e) => {
                if streamed_any {
                    self.abort_ui_slice_preview(&sid, &t_file, worker_actor.clone(), &stream_id);
                }
                if let Some(ref mut g) = child_guard {
                    g.signal();
                }
                let err_msg = format!("worker LLM error: {e}");
                let rev = self.sessions.read().get(&sid).map(|s| s.rev).unwrap_or(0);
                self.emit(
                    &sid,
                    "shotgun_worker_failed",
                    rev,
                    json!({
                        "runId": rid,
                        "workerId": worker_id,
                        "name": slice.name,
                        "model": effective_model_label,
                        "error": err_msg,
                    }),
                );
                return ShotgunSliceOutcome {
                    worker_id: Some(worker_id),
                    name: slice.name,
                    model: Some(effective_model_label),
                    target: Some(t_kw),
                    file: Some(t_file),
                    status: "failed".to_string(),
                    elapsed_ms: wt0.elapsed().as_millis() as u64,
                    warning_count: 0,
                    error: Some(err_msg),
                };
            }
        };

        // Wait for wave-created child engine slices to finish committing so parent slices see them
        // in `workspace_files` when auto-wiring mounted imports.
        if has_mixed_engines && raw_mentions_pascal_component_tag(&raw) {
            if let Some(ref mut rx) = arch_done_rx {
                tokio::select! {
                    biased;
                    _ = worker_cancel_rx.wait_for(|&c| c) => {}
                    _ = run_cancel_all_rx.wait_for(|&c| c) => {}
                    _ = rx.wait_for(|&done| done) => {}
                }
            }
        }
        if let Some(signals_arc) = shared_child_signals {
            let pending: Vec<watch::Receiver<bool>> =
                signals_arc.lock().iter().cloned().collect();
            for mut rx in pending {
                if *worker_cancel_rx.borrow() || *run_cancel_all_rx.borrow() {
                    break;
                }
                tokio::select! {
                    biased;
                    _ = worker_cancel_rx.wait_for(|&c| c) => break,
                    _ = run_cancel_all_rx.wait_for(|&c| c) => break,
                    _ = rx.wait_for(|&done| done) => {}
                }
            }
        }

        if *worker_cancel_rx.borrow() || *run_cancel_all_rx.borrow() {
            if streamed_any {
                self.abort_ui_slice_preview(&sid, &t_file, worker_actor.clone(), &stream_id);
            }
            if let Some(ref mut g) = child_guard {
                g.signal();
            }
            return ShotgunSliceOutcome {
                worker_id: Some(worker_id),
                name: slice.name,
                model: Some(effective_model_label),
                target: Some(t_kw),
                file: Some(t_file),
                status: "cancelled".to_string(),
                elapsed_ms: wt0.elapsed().as_millis() as u64,
                warning_count: 0,
                error: Some("cancelled by user".to_string()),
            };
        }

        if streamed_any {
            self.clear_streaming_preview(&sid, &stream_id);
        }

        let mut source = infer_slice_source(
            &raw,
            if w_dialect == "pc" { Some("pc") } else { Some("html") },
        );
        let mut commit = self.upsert_ui_slices(
            &sid,
            UpsertUiSlicesRequest {
                target: Some(t_kw.clone()),
                file: Some(t_file.clone()),
                tokens_file: Some(tok_file.clone()),
                foundation: None,
                slices: vec![UiSliceSpec {
                    name: slice.name.clone(),
                    target: String::new(),
                    source: source.clone(),
                    frame: slice.frame,
                    implements: slice.implements.clone(),
                    props: slice.props.clone(),
                    variants: slice.variants.clone(),
                    imports: slice.imports.clone(),
                }],
                base_rev: w_rev,
            },
            worker_actor.clone(),
        );

        // 1-shot compiler-guided self-repair when a fast-tier worker emits a syntax slip
        // (0ms overhead on clean first-shot commits).
        let repair_err = commit.as_ref().ok().and_then(|out| {
            out.slices
                .first()
                .filter(|s| s.status != "committed")
                .and_then(|s| s.error.clone())
        });
        if let Some(err_msg) = repair_err {
            if !(*worker_cancel_rx.borrow() || *run_cancel_all_rx.borrow()) {
                let repair_prompt = format!(
                    "Your previous output for `{}` failed to compile with:\n{err_msg}\n\n\
                     Previous output:\n{raw}\n\n\
                     Fix ONLY this syntax error and return the complete corrected slice with zero prose.",
                    slice.name
                );
                let noop: TokenDeltaCallback = Arc::new(|_| {});
                let fixed_res = {
                    let _permit = sem.clone().acquire_owned().await.ok();
                    tokio::select! {
                        biased;
                        _ = worker_cancel_rx.wait_for(|&c| c) => Err("cancelled".to_string()),
                        _ = run_cancel_all_rx.wait_for(|&c| c) => Err("cancelled".to_string()),
                        res = self.designer.text_stream_with_model(
                            &sys,
                            &repair_prompt,
                            model_override.as_deref(),
                            true,
                            noop,
                        ) => res,
                    }
                };
                if let Ok(fixed_raw) = fixed_res {
                    if !(*worker_cancel_rx.borrow() || *run_cancel_all_rx.borrow()) {
                        source = infer_slice_source(
                            &fixed_raw,
                            if w_dialect == "pc" { Some("pc") } else { Some("html") },
                        );
                        commit = self.upsert_ui_slices(
                            &sid,
                            UpsertUiSlicesRequest {
                                target: Some(t_kw.clone()),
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
                                base_rev: w_rev,
                            },
                            worker_actor.clone(),
                        );
                    }
                }
            }
        }

        // Signal waiting parent slices immediately now that the child file is committed!
        if let Some(ref mut g) = child_guard {
            g.signal();
        }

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
                                "workerId": worker_id,
                                "name": first.name,
                                "model": effective_model_label,
                                "target": t_kw,
                                "file": t_file,
                                "elapsedMs": elapsed_ms,
                                "warningCount": first.warning_count,
                            }),
                        );
                    } else {
                        if streamed_any {
                            self.abort_ui_slice_preview(
                                &sid,
                                &t_file,
                                worker_actor.clone(),
                                &stream_id,
                            );
                        }
                        self.emit(
                            &sid,
                            "shotgun_worker_failed",
                            out.rev,
                            json!({
                                "runId": rid,
                                "workerId": worker_id,
                                "name": first.name,
                                "model": effective_model_label,
                                "error": first.error,
                            }),
                        );
                    }
                    ShotgunSliceOutcome {
                        worker_id: Some(worker_id),
                        name: first.name,
                        model: Some(effective_model_label),
                        target: Some(t_kw),
                        file: Some(t_file),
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
                    self.emit(
                        &sid,
                        "shotgun_worker_failed",
                        out.rev,
                        json!({
                            "runId": rid,
                            "workerId": worker_id,
                            "name": slice.name,
                            "model": effective_model_label,
                            "error": "slice committer returned no result",
                        }),
                    );
                    ShotgunSliceOutcome {
                        worker_id: Some(worker_id),
                        name: slice.name,
                        model: Some(effective_model_label),
                        target: Some(t_kw),
                        file: Some(t_file),
                        status: "failed".to_string(),
                        elapsed_ms,
                        warning_count: 0,
                        error: Some("slice committer returned no result".into()),
                    }
                }
            }
            Err(e) => {
                if streamed_any {
                    self.abort_ui_slice_preview(&sid, &t_file, worker_actor.clone(), &stream_id);
                }
                let rev = self.sessions.read().get(&sid).map(|s| s.rev).unwrap_or(0);
                self.emit(
                    &sid,
                    "shotgun_worker_failed",
                    rev,
                    json!({
                        "runId": rid,
                        "workerId": worker_id,
                        "name": slice.name,
                        "model": effective_model_label,
                        "error": e,
                    }),
                );
                ShotgunSliceOutcome {
                    worker_id: Some(worker_id),
                    name: slice.name,
                    model: Some(effective_model_label),
                    target: Some(t_kw),
                    file: Some(t_file),
                    status: "failed".to_string(),
                    elapsed_ms,
                    warning_count: 0,
                    error: Some(e),
                }
            }
        }
    }

    fn collect_engine_pipeline_interactive_map(
        &self,
        engine_files: &BTreeMap<String, String>,
    ) -> BTreeMap<String, bool> {
        let mut out = BTreeMap::new();
        for p in self.synthesizers.describe_pipelines(&[]) {
            out.insert(
                p.target_id.clone(),
                engine_requires_interactive_pipeline(&p),
            );
        }
        for (rel, content) in engine_files {
            if !rel.ends_with("/schema.json") && rel != "schema.json" {
                continue;
            }
            if let Some(p) = crate::synthesis::parse_custom_engine_pipeline(content) {
                let mut interactive = engine_requires_interactive_pipeline(&p);
                // Also honor forward-compatible `pipeline.intakeQuestions` in schema.json.
                if !interactive {
                    if let Ok(val) = serde_json::from_str::<Value>(content) {
                        if let Some(pipe_v) = val.get("pipeline") {
                            interactive = pipeline_json_requires_interactive(pipe_v);
                        }
                    }
                }
                out.insert(p.target_id, interactive);
            }
        }
        out
    }

    fn ensure_worker_prompt_for(
        st: &mut WaveDispatchState<'_>,
        slice_target: &str,
        slice_dialect: &str,
    ) -> Arc<String> {
        let key = (slice_target.to_string(), slice_dialect.to_string());
        if let Some(cached) = st.shared_sys_by_target.get(&key) {
            return cached.clone();
        }
        let token_summary =
            format_merged_token_summary(st.existing_tokens, &st.blueprint.theme_tokens);
        let (schema_sum, local_ex) = if slice_target == st.target_kw {
            (st.schema_summary.to_string(), st.local_example)
        } else {
            (summarize_target_schema(slice_target, st.engine_files), "")
        };
        let prompt = Arc::new(build_shared_worker_prompt(
            slice_target,
            slice_dialect,
            &token_summary,
            &schema_sum,
            st.components_summary,
            local_ex,
            st.conversation_context,
        ));
        st.shared_sys_by_target.insert(key, prompt.clone());
        prompt
    }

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
                    st.foundation_applied = true;
                    if st.wave_rev.is_none() {
                        st.wave_rev = self.sessions.read().get(st.session_id).map(|s| s.rev);
                    }
                    // Pre-populate primary target KV-cached worker prompt with merged tokens.
                    st.shared_sys_by_target.clear();
                    let _ = Self::ensure_worker_prompt_for(st, st.target_kw, st.dialect);
                }
            }
            PlanLine::Slice(mut slice) => {
                let idx = st.blueprint.slices.len();
                // Resolve per-slice target/file: honor declarative mountable mixed-media child
                // engines (`custom/lottie`, `custom/liquid-glass`, `custom/marker`, `dotwork/skin`,
                // etc.) into clean sibling `.pc` files; fall back safely to the wave's primary target.
                let requested_child_target = slice
                    .target
                    .as_deref()
                    .filter(|t| *t != st.target_kw && st.declarative_mountable_targets.contains(*t))
                    .map(str::to_string);
                let (t_kw, t_file, w_dialect, is_child_slice) =
                    if let Some(child_t) = requested_child_target {
                        let child_f = sanitize_child_pc_file(slice.file.as_deref(), &slice.name);
                        let child_d = resolve_worker_dialect(&child_t, None);
                        slice.target = Some(child_t.clone());
                        slice.file = Some(child_f.clone());
                        (child_t, child_f, child_d, true)
                    } else {
                        slice.target = Some(st.target_kw.to_string());
                        slice.file = Some(st.target_file.to_string());
                        (
                            st.target_kw.to_string(),
                            st.target_file.to_string(),
                            st.dialect.to_string(),
                            false,
                        )
                    };

                // Guarantee zero overlapping frames per file against existing artboards & sibling slices!
                let desired = slice
                    .frame
                    .unwrap_or([40.0 + (idx % 3) as f64 * 460.0, 40.0, 400.0, 300.0]);
                let occ = st
                    .occupied_frames_by_file
                    .entry(t_file.clone())
                    .or_default();
                slice.frame = Some(place_non_overlapping_frame(desired, occ));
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
                if !st.foundation_applied {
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
                    st.foundation_applied = true;
                    if st.wave_rev.is_none() {
                        st.wave_rev = self.sessions.read().get(st.session_id).map(|s| s.rev);
                    }
                }

                st.tracked_files.lock().insert(t_file.clone());
                let sys = Self::ensure_worker_prompt_for(st, &t_kw, &w_dialect);

                // Zero-deadlock parallel synchronization: child engine slices register a watch
                // signal in shared `wave_child_signals`; parent slices stream in parallel, drop
                // their semaphore permit, and snapshot `wave_child_signals` right before commit
                // (also awaiting `architect_done_rx` if raw output references a `<PascalCase>` tag
                // so out-of-order parent-before-child NDJSON still mounts cleanly!).
                let (child_guard, shared_child_signals, arch_done_rx, has_mixed_engines, mount_hint) =
                    if is_child_slice {
                        let (tx, rx) = watch::channel(false);
                        st.child_mount_list
                            .push((slice.name.clone(), t_file.clone()));
                        st.wave_child_signals.lock().push(rx);
                        (
                            Some(ChildCommitGuard(Some(tx))),
                            None,
                            None,
                            false,
                            String::new(),
                        )
                    } else {
                        let mut mount_entries: Vec<String> = st
                            .existing_mountables
                            .iter()
                            .map(|(n, p)| format!("{n} ({p})"))
                            .collect();
                        for (cn, cf) in &st.child_mount_list {
                            mount_entries.push(format!("{cn} (./{cf})"));
                        }
                        let hint = if mount_entries.is_empty() {
                            String::new()
                        } else if w_dialect == "html" {
                            format!(
                                "\nAvailable mountable components (embed directly with Tailwind sizing, e.g. `<Name class=\"w-48 h-48 rounded-xl\" />`): {}",
                                mount_entries.join(", ")
                            )
                        } else {
                            format!(
                                "\nAvailable mountable components: {}",
                                mount_entries.join(", ")
                            )
                        };
                        (
                            None,
                            Some(st.wave_child_signals.clone()),
                            Some(st.architect_done_rx.clone()),
                            !st.declarative_mountable_targets.is_empty(),
                            hint,
                        )
                    };

                let w_rev = if is_child_slice {
                    None
                } else {
                    Some(st.wave_rev.unwrap_or(st.start_rev))
                };
                let worker_id = format!("worker-{idx}");
                let model_override = st
                    .worker_models
                    .get(idx)
                    .map(|m| m.trim())
                    .filter(|m| !m.is_empty())
                    .map(str::to_string);
                let effective_model_label = model_override
                    .clone()
                    .unwrap_or_else(|| st.default_worker_model.to_string());
                let worker_cancel_rx =
                    self.register_shotgun_worker(st.run_id, &worker_id, &slice.name);
                let bold_nudge = if st.experiment_bold {
                    "\nCreative direction: Push bolder visual contrast, layout rhythm, and tactile craft while honoring all explicit requirements and design tokens."
                } else {
                    ""
                };
                let user_prompt = format!(
                    "Build component `{}` (role: {}).\nProps: {:?}\nVariants: {:?}\nDesign brief: {}{}{}",
                    slice.name, slice.role, slice.props, slice.variants, slice.brief, mount_hint, bold_nudge
                );
                let params = SliceWorkerParams {
                    session_id: st.session_id.to_string(),
                    run_id: st.run_id.to_string(),
                    worker_id,
                    slice,
                    target_kw: t_kw,
                    target_file: t_file,
                    tokens_file: st.tokens_file.to_string(),
                    dialect: w_dialect,
                    sys_prompt: sys,
                    user_prompt,
                    model_override,
                    effective_model_label,
                    activity_verb: "Building".to_string(),
                    w_rev,
                    sem: st.semaphore.clone(),
                    run_cancel_all_rx: st.run_cancel_all_rx.clone(),
                    worker_cancel_rx,
                    child_guard,
                    shared_child_signals,
                    arch_done_rx,
                    has_mixed_engines,
                };
                workers.push(Box::pin(async move {
                    self.execute_slice_worker(params).await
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
        // Pre-warm local CLI workers in the background while the Architect plans (0ms worker boot!).
        if !req.plan_only {
            self.designer.prewarm_fast_workers(max_workers.min(4));
        }
        let engine_files = self
            .sessions
            .read()
            .get(session_id)
            .map(|s| s.workspace.text_map_under("engines/"))
            .unwrap_or_default();
        let schema_summary = summarize_target_schema(&target_kw, &engine_files);
        let pipeline_interactive = self.collect_engine_pipeline_interactive_map(&engine_files);
        let parent_supports_child_mounts = {
            let reg = session_engine_registry(&engine_files);
            reg.capabilities_list()
                .into_iter()
                .find(|c| c.target_id == target_kw)
                .is_some_and(|c| c.supports_child_mounts)
        };
        let (installed_engines_line, declarative_mountable_targets) =
            summarize_installed_mixed_media_engines(
                &engine_files,
                &pipeline_interactive,
                &target_kw,
                parent_supports_child_mounts,
            );
        let existing_mountables = if parent_supports_child_mounts {
            collect_existing_mountables(&pc_files, &target_kw)
        } else {
            Vec::new()
        };
        let local_example: String = pc_files
            .get(&target_file)
            .map(|src| src.chars().take(600).collect())
            .unwrap_or_default();
        let existing_tokens = collect_workspace_token_pairs(&pc_files);
        let live_map = dotwork_paperclip::synthesize_live_ast_map(&pc_files);
        let components_summary = summarize_workspace_components(&live_map);
        let conversation_context: String = req
            .context
            .as_deref()
            .map(|c| c.trim().chars().take(800).collect())
            .unwrap_or_default();
        let map_json = serde_json::to_string(&live_map).unwrap_or_else(|_| "{}".to_string());
        let map_ms = map_t0.elapsed().as_millis() as u64;

        // Register cooperative whole-run & per-worker cancellation handle BEFORE emitting
        // `shotgun_started` so Studio / HTTP / MCP can stop individual workers or the whole wave.
        // Uses level-triggered `tokio::sync::watch` so no cancellation wakeup can ever be missed.
        let (run_cancel_all_tx, mut run_cancel_all_rx) = watch::channel(false);
        {
            let mut guard = self.active_shotguns.lock();
            guard.insert(
                run_id.clone(),
                ActiveShotgunRun {
                    session_id: session_id.to_string(),
                    run_id: run_id.clone(),
                    cancel_all_tx: run_cancel_all_tx,
                    workers: HashMap::new(),
                },
            );
        }
        let _run_registry_guard = ShotgunRunRegistryGuard {
            store: self,
            session_id: session_id.to_string(),
            run_id: run_id.clone(),
        };

        self.emit(
            session_id,
            "shotgun_started",
            start_rev,
            json!({
                "runId": run_id,
                "mode": req.mode.as_str(),
                "prompt": prompt,
                "target": target_kw,
                "dialect": dialect,
                "file": target_file,
                "architectModel": architect_model,
                "workerModel": worker_model,
                "variationAxis": req.variation_axis.as_str(),
                "experimentBold": req.experiment_bold,
                "mapMs": map_ms,
                "existingComponents": live_map.components.len(),
            }),
        );

        let tracked_files = Arc::new(Mutex::new({
            let mut set = BTreeSet::new();
            set.insert(target_file.clone());
            set
        }));
        let mut cleanup_guard = ShotgunStreamCleanupGuard {
            store: self,
            session_id: session_id.to_string(),
            tracked_files: tracked_files.clone(),
            stream_prefix: format!("shotgun:{run_id}:"),
            armed: !req.plan_only,
        };
        let mut occupied_frames_by_file = BTreeMap::new();
        occupied_frames_by_file.insert(
            target_file.clone(),
            collect_existing_frames(
                pc_files.get(&target_file).map(String::as_str),
                &target_file,
            ),
        );

        // ── Fast Direct Swarm Modes: `SeparateVersions` (parallel) & `ExploreVariations` (iterative)
        if matches!(
            req.mode,
            ShotgunMode::SeparateVersions | ShotgunMode::ExploreVariations
        ) {
            let count = req
                .max_workers
                .unwrap_or(if req.mode == ShotgunMode::SeparateVersions { 2 } else { 3 })
                .clamp(1, 6);
            let base_name = derive_prompt_base_name(prompt);
            let mut used_names: BTreeSet<String> = live_map
                .components
                .iter()
                .map(|c| c.name.clone())
                .collect();
            let occupied = occupied_frames_by_file
                .entry(target_file.clone())
                .or_default();

            let mut planned_slices: Vec<ShotgunSlicePlan> = Vec::with_capacity(count);
            for i in 0..count {
                let raw_name = match req.mode {
                    ShotgunMode::SeparateVersions => format!("{base_name}V{}", i + 1),
                    ShotgunMode::ExploreVariations => {
                        if i == 0 {
                            format!("{base_name}V1")
                        } else {
                            format!("{base_name}{}V{}", req.variation_axis.label(), i + 1)
                        }
                    }
                    ShotgunMode::DivideAndConquer => unreachable!(),
                };
                let comp_name = unique_component_name(&raw_name, &mut used_names);
                let desired = [40.0 + (i as f64) * 460.0, 40.0, 420.0, 520.0];
                let frame = place_non_overlapping_frame(desired, occupied);
                let role = match req.mode {
                    ShotgunMode::SeparateVersions => format!("Version {} of {count}", i + 1),
                    ShotgunMode::ExploreVariations => {
                        if i == 0 {
                            "Initial design".to_string()
                        } else {
                            format!("{} variation {}", req.variation_axis.label(), i)
                        }
                    }
                    ShotgunMode::DivideAndConquer => unreachable!(),
                };
                planned_slices.push(ShotgunSlicePlan {
                    name: comp_name,
                    role,
                    target: None,
                    file: None,
                    implements: None,
                    props: BTreeMap::new(),
                    variants: BTreeMap::new(),
                    frame: Some(frame),
                    imports: Vec::new(),
                    brief: prompt.to_string(),
                });
            }

            let blueprint = ShotgunBlueprint {
                summary: match req.mode {
                    ShotgunMode::SeparateVersions => {
                        format!("{count} competing versions for: {}", prompt.chars().take(60).collect::<String>())
                    }
                    ShotgunMode::ExploreVariations => {
                        format!(
                            "{} variations ({count} frames) for: {}",
                            req.variation_axis.label(),
                            prompt.chars().take(50).collect::<String>()
                        )
                    }
                    ShotgunMode::DivideAndConquer => unreachable!(),
                },
                slices: planned_slices.clone(),
                ..Default::default()
            };

            self.emit(
                session_id,
                "shotgun_plan",
                start_rev,
                json!({
                    "runId": run_id,
                    "mode": req.mode.as_str(),
                    "summary": blueprint.summary,
                    "planMs": 0,
                    "pipelined": true,
                    "sliceCount": blueprint.slices.len(),
                    "slices": blueprint.slices.iter().map(|s| json!({
                        "name": s.name,
                        "role": s.role,
                        "frame": s.frame,
                    })).collect::<Vec<_>>(),
                }),
            );

            if req.plan_only {
                cleanup_guard.armed = false;
                return Ok(ShotgunOutcome {
                    run_id,
                    mode: req.mode,
                    file: target_file,
                    tokens_file,
                    target: target_kw,
                    dialect,
                    architect_model,
                    worker_model,
                    plan_only: true,
                    pipelined: false,
                    map_ms,
                    plan_ms: 0,
                    fanout_ms: 0,
                    elapsed_ms: total_t0.elapsed().as_millis() as u64,
                    blueprint,
                    slices: Vec::new(),
                    committed_components: Vec::new(),
                    rev: start_rev,
                });
            }

            let token_summary = format_merged_token_summary(&existing_tokens, &BTreeMap::new());
            let shared_sys = Arc::new(build_shared_worker_prompt(
                &target_kw,
                &dialect,
                &token_summary,
                &schema_summary,
                &components_summary,
                &local_example,
                &conversation_context,
            ));
            let bold_nudge = if req.experiment_bold {
                "\nCreative direction: Be bold and surprise the user with a distinctive aesthetic and craft while honoring every explicit requirement."
            } else {
                ""
            };
            let fanout_t0 = Instant::now();
            let sem = Arc::new(Semaphore::new(count));
            let mut slice_outcomes = Vec::with_capacity(count);

            match req.mode {
                ShotgunMode::SeparateVersions => {
                    let mut workers: FuturesUnordered<
                        Pin<Box<dyn Future<Output = ShotgunSliceOutcome> + Send + '_>>,
                    > = FuturesUnordered::new();
                    for (idx, slice) in planned_slices.into_iter().enumerate() {
                        let worker_id = format!("worker-{idx}");
                        let model_override = req
                            .worker_models
                            .get(idx)
                            .map(|m| m.trim())
                            .filter(|m| !m.is_empty())
                            .map(str::to_string);
                        let effective_model_label = model_override
                            .clone()
                            .unwrap_or_else(|| worker_model.clone());
                        let worker_cancel_rx = self.register_shotgun_worker(
                            &run_id,
                            &worker_id,
                            &slice.name,
                        );
                        let diversity_hint = format!(
                            "You are Agent {} of {} building competing side-by-side versions of the SAME prompt. \
                             Commit to one strong, cohesive design direction distinct from a generic template.",
                            idx + 1,
                            count
                        );
                        let user_prompt = format!(
                            "Build standalone component `{}` ({}).\n{}\nUser request: {}{}",
                            slice.name, slice.role, diversity_hint, prompt, bold_nudge
                        );
                        let params = SliceWorkerParams {
                            session_id: session_id.to_string(),
                            run_id: run_id.clone(),
                            worker_id,
                            slice,
                            target_kw: target_kw.clone(),
                            target_file: target_file.clone(),
                            tokens_file: tokens_file.clone(),
                            dialect: dialect.clone(),
                            sys_prompt: shared_sys.clone(),
                            user_prompt,
                            model_override,
                            effective_model_label,
                            activity_verb: format!("Version {} ·", idx + 1),
                            w_rev: Some(req.base_rev.unwrap_or(start_rev)),
                            sem: sem.clone(),
                            run_cancel_all_rx: run_cancel_all_rx.clone(),
                            worker_cancel_rx,
                            child_guard: None,
                            shared_child_signals: None,
                            arch_done_rx: None,
                            has_mixed_engines: false,
                        };
                        workers.push(Box::pin(async move {
                            self.execute_slice_worker(params).await
                        }));
                    }
                    while let Some(outcome) = workers.next().await {
                        slice_outcomes.push(outcome);
                    }
                }
                ShotgunMode::ExploreVariations => {
                    let mut prior_source: Option<(String, String)> = None;
                    for (idx, slice) in planned_slices.into_iter().enumerate() {
                        if *run_cancel_all_rx.borrow() {
                            slice_outcomes.push(ShotgunSliceOutcome {
                                worker_id: Some(format!("worker-{idx}")),
                                name: slice.name,
                                model: Some(worker_model.clone()),
                                target: Some(target_kw.clone()),
                                file: Some(target_file.clone()),
                                status: "cancelled".to_string(),
                                elapsed_ms: 0,
                                warning_count: 0,
                                error: Some("cancelled by user".to_string()),
                            });
                            continue;
                        }
                        let worker_id = format!("worker-{idx}");
                        let model_override = req
                            .worker_models
                            .get(idx)
                            .map(|m| m.trim())
                            .filter(|m| !m.is_empty())
                            .map(str::to_string);
                        let effective_model_label = model_override
                            .clone()
                            .unwrap_or_else(|| worker_model.clone());
                        let worker_cancel_rx = self.register_shotgun_worker(
                            &run_id,
                            &worker_id,
                            &slice.name,
                        );
                        let user_prompt = if let Some((prev_name, prev_pc)) = &prior_source {
                            let snippet: String = prev_pc.chars().take(2400).collect();
                            format!(
                                "Build variation component `{}` ({} — axis: {}).\n\
                                 Axis instruction: {}\n\
                                 Original request: {}{}\n\n\
                                 Previous result (`{}`):\n```pc\n{}\n```",
                                slice.name,
                                slice.role,
                                req.variation_axis.label(),
                                req.variation_axis.guidance(),
                                prompt,
                                bold_nudge,
                                prev_name,
                                snippet,
                            )
                        } else {
                            format!(
                                "Build initial component `{}` (Version 1 of {} — baseline for {} variations).\n\
                                 User request: {}{}",
                                slice.name,
                                count,
                                req.variation_axis.label(),
                                prompt,
                                bold_nudge,
                            )
                        };
                        let comp_name_for_read = slice.name.clone();
                        let params = SliceWorkerParams {
                            session_id: session_id.to_string(),
                            run_id: run_id.clone(),
                            worker_id,
                            slice,
                            target_kw: target_kw.clone(),
                            target_file: target_file.clone(),
                            tokens_file: tokens_file.clone(),
                            dialect: dialect.clone(),
                            sys_prompt: shared_sys.clone(),
                            user_prompt,
                            model_override,
                            effective_model_label,
                            activity_verb: if idx == 0 {
                                "Drafting".to_string()
                            } else {
                                format!("{} {} ·", req.variation_axis.label(), idx)
                            },
                            w_rev: None,
                            sem: sem.clone(),
                            run_cancel_all_rx: run_cancel_all_rx.clone(),
                            worker_cancel_rx,
                            child_guard: None,
                            shared_child_signals: None,
                            arch_done_rx: None,
                            has_mixed_engines: false,
                        };
                        let outcome = self.execute_slice_worker(params).await;
                        if outcome.status == "committed" {
                            if let Ok(read) = self.pc_read_component(
                                session_id,
                                &target_file,
                                &comp_name_for_read,
                            ) {
                                if !read.source.trim().is_empty() {
                                    prior_source = Some((comp_name_for_read, read.source));
                                }
                            }
                        }
                        slice_outcomes.push(outcome);
                    }
                }
                ShotgunMode::DivideAndConquer => unreachable!(),
            }

            cleanup_guard.armed = false;
            let fanout_ms = fanout_t0.elapsed().as_millis() as u64;
            let elapsed_ms = total_t0.elapsed().as_millis() as u64;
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
                    "mode": req.mode.as_str(),
                    "file": target_file,
                    "target": target_kw,
                    "dialect": dialect,
                    "architectModel": architect_model,
                    "workerModel": worker_model,
                    "pipelined": req.mode == ShotgunMode::SeparateVersions,
                    "mapMs": map_ms,
                    "planMs": 0,
                    "fanoutMs": fanout_ms,
                    "elapsedMs": elapsed_ms,
                    "committedComponents": committed_components,
                }),
            );
            return Ok(ShotgunOutcome {
                run_id,
                mode: req.mode,
                file: target_file,
                tokens_file,
                target: target_kw,
                dialect,
                architect_model,
                worker_model,
                plan_only: false,
                pipelined: req.mode == ShotgunMode::SeparateVersions,
                map_ms,
                plan_ms: 0,
                fanout_ms,
                elapsed_ms,
                blueprint,
                slices: slice_outcomes,
                committed_components,
                rev: final_rev,
            });
        }

        // Stage 1 ⇄ Stage 2 (`DivideAndConquer`): Pipelined NDJSON Architect stream + parallel workers
        let plan_t0 = Instant::now();
        let mixed_media_rule = if declarative_mountable_targets.is_empty() {
            String::new()
        } else {
            "\nMixed-media mounts: For any slice using an installed declarative mixed-media engine \
             (e.g. custom/lottie, custom/liquid-glass, custom/marker, dotwork/skin), emit that child \
             slice FIRST with `\"target\":\"<engineId>\",\"file\":\"<snake>.pc\"`, then emit parent \
             layout slices referencing `<ChildName class=\"w-48 h-48\" />`."
                .to_string()
        };
        let bold_arch_rule = if req.experiment_bold {
            "\nCreative ambition: Propose bolder, more distinctive component compositions while staying faithful to the user's explicit instructions and tokens."
        } else {
            ""
        };
        let architect_sys = format!(
            "You are the Dotwork Shotgun UI Architect. Decompose the user request \
             into independent component slices for parallel workers.\n\
             Emit ULTRA-COMPACT STRICT NDJSON (one JSON object per line, NO fences, NO prose):\n\
             Line 1 (omit empty fields): {{\"kind\":\"tokens\",\"summary\":\"<=8 words\",\"themeTokens\":{{flatCamel:cssValue}}}}\n\
             Lines 2+: {{\"kind\":\"slice\",\"name\":\"PascalCase\",\"role\":\"<=4 words\",\"props\":{{k:\"default\"}},\"frame\":[x,y,w,h],\"brief\":\"<=12 words\"}}\n\
             Rules: Keep every line minimal so workers start fast. Omit `darkOverrides`, `contracts`, \
             `variants`, `imports`, `target`, and `file` unless needed. NEVER self-import the target file, \
             NEVER re-import existing tokens, reuse existing token names from the AST map (NEVER invent \
             duplicate synonyms like `surfaceColor` when `surface` exists), use `./` for relative `.pc` \
             imports, and NEVER put dotted namespace names (`palette.ink`) in `themeTokens`.{mixed_media_rule}{bold_arch_rule}"
        );
        let context_block = if conversation_context.is_empty() {
            String::new()
        } else {
            format!("\n\nRecent conversation & canvas context:\n{conversation_context}")
        };
        let engines_block = if installed_engines_line.is_empty() {
            String::new()
        } else {
            format!("\n{installed_engines_line}")
        };
        let architect_user = format!(
            "Target: {target_kw}\nDialect: {dialect}\nTarget file: {target_file}\nPrompt: {prompt}{context_block}{engines_block}\n\n\
             {schema_summary}\n\nWorkspace Live AST Map (Zoom-0):\n{map_json}"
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
            .vision_text_stream(&architect_sys, &architect_user, &[], on_arch_delta);
        let mut architect_done = false;
        let mut plan_ms = 0u64;
        let mut active_workers: FuturesUnordered<
            Pin<Box<dyn Future<Output = ShotgunSliceOutcome> + Send + '_>>,
        > = FuturesUnordered::new();
        let mut slice_outcomes = Vec::new();
        let (arch_done_tx, arch_done_rx) = watch::channel(false);
        let mut arch_done_guard = ChildCommitGuard(Some(arch_done_tx));
        let mut st = WaveDispatchState {
            session_id,
            run_id: &run_id,
            target_file: &target_file,
            tokens_file: &tokens_file,
            target_kw: &target_kw,
            dialect: &dialect,
            engine_files: &engine_files,
            declarative_mountable_targets: &declarative_mountable_targets,
            existing_tokens: &existing_tokens,
            schema_summary: &schema_summary,
            components_summary: &components_summary,
            local_example: &local_example,
            conversation_context: &conversation_context,
            existing_mountables: &existing_mountables,
            worker_models: &req.worker_models,
            default_worker_model: &worker_model,
            experiment_bold: req.experiment_bold,
            plan_only: req.plan_only,
            start_rev,
            semaphore: Arc::new(Semaphore::new(max_workers)),
            run_cancel_all_rx: run_cancel_all_rx.clone(),
            tracked_files,
            occupied_frames_by_file,
            blueprint: ShotgunBlueprint::default(),
            shared_sys_by_target: BTreeMap::new(),
            child_mount_list: Vec::new(),
            wave_child_signals: Arc::new(Mutex::new(Vec::new())),
            architect_done_rx: arch_done_rx,
            foundation_applied: false,
            wave_rev: req.base_rev,
            fanout_t0: None,
            pipelined: false,
        };

        let mut rx_open = true;
        while !architect_done || rx_open || !active_workers.is_empty() {
            tokio::select! {
                biased;

                _ = run_cancel_all_rx.wait_for(|&c| c), if !architect_done => {
                    architect_done = true;
                    rx_open = false;
                    arch_done_guard.signal();
                }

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
                    // Signal parent workers that all child slices (even out-of-order ones) are now registered!
                    arch_done_guard.signal();

                    if st.blueprint.slices.is_empty() {
                        return Err("Architect blueprint returned 0 component slices.".to_string());
                    }
                    self.emit(
                        session_id,
                        "shotgun_plan",
                        start_rev,
                        json!({
                            "runId": run_id,
                            "mode": req.mode.as_str(),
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
        // Normal completion: disarm cleanup guard only when NOT cancelled; if cancelled, let the
        // RAII guard sweep any remaining ghost previews immediately.
        if !*run_cancel_all_rx.borrow() {
            cleanup_guard.armed = false;
        }
        let blueprint = st.blueprint;
        let pipelined = st.pipelined;
        let fanout_ms = st.fanout_t0.map(|t| t.elapsed().as_millis() as u64).unwrap_or(0);
        let elapsed_ms = total_t0.elapsed().as_millis() as u64;

        if req.plan_only {
            return Ok(ShotgunOutcome {
                run_id,
                mode: req.mode,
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
                "mode": req.mode.as_str(),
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
            mode: req.mode,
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

    #[test]
    fn ndjson_scanner_tolerates_numeric_props_pipe_variants_and_object_frames() {
        let stream = concat!(
            "{\"kind\":\"tokens\",\"summary\":\"iOS Weather\",\"themeTokens\":{\"wind\":\"#7fb7d9\"}}\n",
            "{\"kind\":\"slice\",\"name\":\"SolarGaugeCard\",\"role\":\"Gauge\",\"props\":{\"uvIndex\":6,\"active\":true,\"label\":{\"default\":\"Golden hour\"}},\"variants\":{\"level\":\"low | high\"},\"frame\":{\"x\":40,\"y\":120,\"width\":360,\"height\":180},\"brief\":\"UV card\"}\n"
        );
        let mut sc = NdjsonPlanScanner::default();
        let mut evs = sc.push_delta(stream);
        evs.extend(sc.finish().unwrap());
        assert_eq!(evs.len(), 2);
        match &evs[1] {
            PlanLine::Slice(s) => {
                assert_eq!(s.name, "SolarGaugeCard");
                assert_eq!(s.props.get("uvIndex").map(String::as_str), Some("6"));
                assert_eq!(s.props.get("active").map(String::as_str), Some("true"));
                assert_eq!(s.props.get("label").map(String::as_str), Some("Golden hour"));
                assert_eq!(
                    s.variants.get("level"),
                    Some(&vec!["low".to_string(), "high".to_string()])
                );
                assert_eq!(s.frame, Some([40.0, 120.0, 360.0, 180.0]));
            }
            other => panic!("expected slice, got {other:?}"),
        }

        // Schema summary includes real registered elements for built-in targets.
        let bw_summary = summarize_target_schema("dotwork/brushwork", &BTreeMap::new());
        assert!(bw_summary.contains("Book"), "{bw_summary}");
        assert!(bw_summary.contains("Scene"), "{bw_summary}");
    }

    #[test]
    fn frame_placer_guarantees_zero_overlaps_against_existing_and_sibling_artboards() {
        let existing_src = "target swiftui\n/** @frame(x: 40, y: 40, width: 393, height: 200) */\npublic component HorizonHeader { render VStack root { } }\n";
        let mut occupied = collect_existing_frames(Some(existing_src), "ios.pc");
        assert_eq!(occupied.len(), 1);

        // Architect emits colliding frames `[0, 184, 358, 80]` and `[0, 184, 358, 180]`:
        let f1 = place_non_overlapping_frame([0.0, 184.0, 358.0, 80.0], &mut occupied);
        let f2 = place_non_overlapping_frame([0.0, 184.0, 358.0, 180.0], &mut occupied);
        assert!(
            !frames_overlap_with_gutter(occupied[0], f1, 0.0),
            "f1={f1:?} must NOT overlap existing HorizonHeader={:?}",
            occupied[0]
        );
        assert!(
            !frames_overlap_with_gutter(f1, f2, 0.0),
            "sibling f2={f2:?} must NOT overlap f1={f1:?}"
        );
        assert!(
            !frames_overlap_with_gutter(occupied[0], f2, 0.0),
            "sibling f2={f2:?} must NOT overlap existing HorizonHeader={:?}",
            occupied[0]
        );
    }

    struct SplitMix64(u64);
    impl SplitMix64 {
        fn next_u64(&mut self) -> u64 {
            self.0 = self.0.wrapping_add(0x9e3779b97f4a7c15);
            let mut z = self.0;
            z = (z ^ (z >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
            z = (z ^ (z >> 27)).wrapping_mul(0x94d049bb133111eb);
            z ^ (z >> 31)
        }
        fn range(&mut self, lo: i64, hi: i64) -> i64 {
            let span = (hi - lo + 1) as u64;
            lo + (self.next_u64() % span) as i64
        }
    }

    #[test]
    fn fuzz_01_frame_placer_500_random_dense_and_adversarial_boards_never_overlap() {
        let mut rng = SplitMix64(0xD07_F022_0001);
        for trial in 0..500 {
            let existing_n = rng.range(0, 40) as usize;
            let mut occupied: Vec<[f64; 4]> = Vec::new();
            for _ in 0..existing_n {
                let x = rng.range(-400, 2400) as f64;
                let y = rng.range(-200, 3000) as f64;
                let w = rng.range(80, 700) as f64;
                let h = rng.range(60, 500) as f64;
                occupied.push([x, y, w, h]);
            }
            let incoming_n = rng.range(1, 14) as usize;
            let mut placed = Vec::new();
            for k in 0..incoming_n {
                let desired = match rng.range(0, 7) {
                    0 => [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, -50.0],
                    1 => [0.0, 0.0, 0.0, 0.0],
                    2 => [1e18, -1e18, 999999.0, -999.0],
                    _ => [
                        rng.range(-200, 1600) as f64,
                        rng.range(-100, 1600) as f64,
                        rng.range(40, 800) as f64,
                        rng.range(20, 600) as f64,
                    ],
                };
                let f = place_non_overlapping_frame(desired, &mut occupied);
                assert!(
                    f.iter().all(|v| v.is_finite()) && f[2] >= 120.0 && f[3] >= 80.0,
                    "trial {trial} slice {k} invalid frame: {f:?}"
                );
                // Must NEVER overlap any prior occupied frame (existing or previously placed)!
                for (oi, &prev) in occupied[..occupied.len() - 1].iter().enumerate() {
                    assert!(
                        !frames_overlap_with_gutter(f, prev, 0.0),
                        "trial {trial} slice {k} placed={f:?} overlaps occupied[{oi}]={prev:?}"
                    );
                }
                placed.push(f);
            }
            assert_eq!(placed.len(), incoming_n);
        }
    }

    #[test]
    fn fuzz_02_ndjson_scanner_and_child_path_sanitizer_250_adversarial_streams() {
        let mut rng = SplitMix64(0xD07_F022_0002);
        let hostile_paths = [
            "../../etc/passwd",
            "/abs/evil.pc",
            "..\\windows\\system.pc",
            "nested/dir/escape.pc",
            "hero\0null.pc",
            "   ",
            "valid_child.pc",
            "my-widget",
            "a/b/c",
            "../tokens.pc",
            "emoji_🚀.pc",
        ];
        for raw in hostile_paths {
            let safe = sanitize_child_pc_file(Some(raw), "Hero Widget!!");
            assert!(safe.ends_with(".pc"), "must end with .pc: {safe}");
            assert!(
                !safe.contains("..") && !safe.contains('/') && !safe.contains('\\') && !safe.chars().any(|c| c.is_control()),
                "unsafe path escaped sanitizer for {raw:?}: {safe:?}"
            );
        }

        let junk_lines = [
            "```json",
            "```",
            "Sure! Here is your plan:",
            "{broken json",
            "{\"kind\":\"unknown\",\"x\":1}",
            "{\"kind\":\"slice\",\"name\":\"   \"}",
            "{\"kind\":\"slice\",\"name\":\"123-bad!!\",\"props\":{\"n\":42,\"b\":true,\"o\":{\"default\":\"hi\"}},\"variants\":{\"m\":\"a|b|c\"},\"frame\":{\"x\":10,\"y\":20,\"w\":300,\"h\":200},\"target\":\"custom/lottie\",\"file\":\"../../evil.pc\"}",
            "{\"kind\":\"tokens\",\"summary\":\"Café 🎨\",\"themeTokens\":{\"palette.ink\":\"#111\",\"accent\":\"#d94e2a\"}}",
            "{\"kind\":\"slice\",\"name\":\"card_α\",\"role\":\"KPI\",\"frame\":[0,0,400,250],\"brief\":\"Unicode 🚀 brief\"}",
        ];

        for trial in 0..250 {
            let mut stream = String::new();
            let line_count = rng.range(1, 12) as usize;
            for _ in 0..line_count {
                let pick = junk_lines[(rng.next_u64() as usize) % junk_lines.len()];
                stream.push_str(pick);
                stream.push('\n');
            }
            let mut sc = NdjsonPlanScanner::default();
            let chars: Vec<char> = stream.chars().collect();
            let mut pos = 0;
            let mut emitted = Vec::new();
            while pos < chars.len() {
                let step = (rng.range(1, 19) as usize).min(chars.len() - pos);
                let chunk: String = chars[pos..pos + step].iter().collect();
                emitted.extend(sc.push_delta(&chunk));
                pos += step;
            }
            if let Ok(rest) = sc.finish() {
                emitted.extend(rest);
            }
            for ev in emitted {
                if let PlanLine::Slice(s) = ev {
                    assert!(
                        s.name.chars().next().is_some_and(|c| c.is_ascii_alphabetic()),
                        "trial {trial} produced invalid component identifier: {:?}",
                        s.name
                    );
                    let f = sanitize_child_pc_file(s.file.as_deref(), &s.name);
                    assert!(!f.contains("..") && !f.contains('/') && f.ends_with(".pc"));
                }
            }
        }
    }

    #[test]
    fn dw_beyond_clarifiers_and_platforms_filter_work_cleanly() {
        // 1. `clarifiers` with `when: "ambiguous"` requires interactive; `when: "never"` does NOT.
        assert!(pipeline_json_requires_interactive(&json!({
            "clarifiers": [{ "id": "style", "when": "ambiguous", "question": "Style?" }]
        })));
        assert!(!pipeline_json_requires_interactive(&json!({
            "clarifiers": [{ "id": "style", "when": "never", "question": "Skip" }],
            "stages": [{ "id": "build", "hostCapability": "ai_json" }]
        })));

        // 2. `platforms` filtering: web-only WebGL2 engine excluded from `ios` (`swiftui`),
        //    portable-gpu (`["web","ios","android"]`) included on both `html` and `swiftui`!
        let mut engine_files = BTreeMap::new();
        engine_files.insert(
            "web-glass/schema.json".into(),
            r#"{"id":"custom/web-glass","label":"Web Glass","description":"WebGL2 glass","runtime":"web-dom","mountable":true,"pipeline":{"platforms":["web"]},"elements":[{"tag":"Glass"}]}"#.into(),
        );
        engine_files.insert(
            "metal-fx/schema.json".into(),
            r#"{"id":"custom/metal-fx","label":"Metal FX","description":"Portable GPU FX","runtime":"portable-gpu","mountable":true,"pipeline":{"platforms":["web","ios","android"]},"elements":[{"tag":"Fx"}]}"#.into(),
        );
        let pipe_map = BTreeMap::new();

        let (web_line, web_targets) =
            summarize_installed_mixed_media_engines(&engine_files, &pipe_map, "html", true);
        assert!(web_targets.contains("custom/web-glass") && web_targets.contains("custom/metal-fx"), "{web_line}");

        let (ios_line, ios_targets) =
            summarize_installed_mixed_media_engines(&engine_files, &pipe_map, "swiftui", true);
        assert!(
            !ios_targets.contains("custom/web-glass") && ios_targets.contains("custom/metal-fx"),
            "iOS must filter out web-only engines while keeping portable-gpu engines: {ios_line}"
        );
    }
}
