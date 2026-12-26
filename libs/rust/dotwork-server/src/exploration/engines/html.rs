//! Paperclip HTML / CSS UI [`CreativeEngine`] (`html`).
//!
//! Encapsulated behind the universal 2-verb seam (`describe` + `explore`):
//! - Generates `N` isolated, interactive Paperclip HTML/CSS candidates (validated via
//!   `host.validate_pc_draft`) without ever touching the live workspace.
//! - Consumes immutable `TasteSnapshot` + `turnHistory` + `drift` + `referencePull` + Chat knobs
//!   (`paperGrain`, `cornerSoftness`, `density`, `paletteTemp`).
//! - Emits conversational `Reflection` with structured Taste Diff (`cut` / `keep` / `shift`)
//!   and optional approval-gated `TasteProposal` (never mutating Project Taste directly).
//! - Supports verifiable non-linear `CheckpointOffer`s:
//!   - `Keep layout`: freezes layout archetype & verifies structural preservation while varying style.
//!   - `Keep visual style`: freezes exact `theme.pc` token digest while varying layout composition.
//! - Enforces strict `SelectionRef` boundaries: when `steering.selection` targets a specific
//!   component in `req.base_pc_files`, unrelated components and shared `theme.pc` stay untouched.

use std::collections::BTreeMap;
use std::sync::Arc;

use base64::engine::general_purpose::STANDARD as B64;
use base64::Engine as _;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tokio::sync::Semaphore;

use crate::designer::VisionImageInput;
use crate::exploration::protocol::{
    ArtifactRole, Candidate, CandidateDocPatch, CandidateReadiness, CheckpointOffer,
    ControlEffect, ControlOption, CountBounds, CreativeEngine, CreativeExploreFuture,
    DescribeContext, EngineAvailability, EngineControlKind, EngineControlSpec, EngineEvent,
    EngineOffer, ExploreIntent, ExploreRequest, HostCapabilities, InputKind, ReflectionDiff,
    SteeringCapabilities, TasteDelta,
};

const OUTPUT_PROFILE_HTML_PC: &str = "dotwork.html.pc.v1";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct HtmlCheckpointPayload {
    kind: String, // "layout" | "style" | "full"
    layout_id: String,
    layout_signature: Vec<String>,
    theme_pc: String,
    theme_digest: String,
    style_name: String,
    heading: String,
    subtitle: String,
}

#[derive(Debug, Clone)]
struct UiStylePreset {
    id: &'static str,
    label: &'static str,
    bg: &'static str,
    surface: &'static str,
    ink: &'static str,
    muted: &'static str,
    accent: &'static str,
    border: &'static str,
    radius_px: u32,
    font_family: &'static str,
    grain: f32,
}

const UI_STYLE_PRESETS: &[UiStylePreset] = &[
    UiStylePreset {
        id: "cool-mist",
        label: "Cool Mist",
        bg: "#f3f6f8",
        surface: "#ffffff",
        ink: "#15202b",
        muted: "#5b6b7c",
        accent: "#3b6e8c",
        border: "rgba(21, 32, 43, 0.08)",
        radius_px: 12,
        font_family: "\"Geist\", -apple-system, sans-serif",
        grain: 0.14,
    },
    UiStylePreset {
        id: "warm-cedar",
        label: "Warm Cedar",
        bg: "#f7f3ec",
        surface: "#fcfaf5",
        ink: "#231f1a",
        muted: "#6d6357",
        accent: "#9a5b32",
        border: "rgba(35, 31, 26, 0.09)",
        radius_px: 14,
        font_family: "\"Iowan Old Style\", Georgia, serif",
        grain: 0.28,
    },
    UiStylePreset {
        id: "deep-dusk",
        label: "Deep Dusk",
        bg: "#12151c",
        surface: "#1a1f2a",
        ink: "#eef2f6",
        muted: "#9aa5b5",
        accent: "#7ea8cc",
        border: "rgba(238, 242, 246, 0.1)",
        radius_px: 10,
        font_family: "\"Geist\", -apple-system, sans-serif",
        grain: 0.18,
    },
    UiStylePreset {
        id: "zen-washi",
        label: "Airy Zen Washi",
        bg: "#f6f4ee",
        surface: "#fbfaf6",
        ink: "#262420",
        muted: "#706b61",
        accent: "#5b7462",
        border: "rgba(38, 36, 32, 0.06)",
        radius_px: 16,
        font_family: "\"Iowan Old Style\", Georgia, serif",
        grain: 0.34,
    },
    UiStylePreset {
        id: "editorial-ivory",
        label: "Editorial Ivory",
        bg: "#faf8f3",
        surface: "#ffffff",
        ink: "#1a1917",
        muted: "#64615a",
        accent: "#2d4a3e",
        border: "rgba(26, 25, 23, 0.1)",
        radius_px: 8,
        font_family: "Georgia, serif",
        grain: 0.2,
    },
    UiStylePreset {
        id: "slate-studio",
        label: "Slate Studio",
        bg: "#14171d",
        surface: "#1c212b",
        ink: "#f1f4f8",
        muted: "#8d99aa",
        accent: "#c2ade0",
        border: "rgba(255, 255, 255, 0.09)",
        radius_px: 12,
        font_family: "\"Geist\", -apple-system, sans-serif",
        grain: 0.12,
    },
];

const LAYOUT_ARCHETYPES: &[(&str, &str)] = &[
    ("editorial-split", "Editorial Split"),
    ("calm-stack", "Calm Stack"),
    ("studio-grid", "Studio Grid"),
    ("zen-sidebar", "Zen Sidebar"),
    ("gallery-triptych", "Gallery Triptych"),
    ("focused-plate", "Focused Plate"),
];

pub struct HtmlCreativeEngine;

impl HtmlCreativeEngine {
    pub fn new() -> Self {
        Self
    }

    fn default_controls() -> Vec<EngineControlSpec> {
        vec![
            EngineControlSpec {
                id: "paperGrain".to_string(),
                label: "Paper grain".to_string(),
                kind: EngineControlKind::Slider,
                effect: ControlEffect::Live,
                live_binding: Some("--dw-grain".to_string()),
                default_value: json!(0.25),
                min: Some(0.0),
                max: Some(1.0),
                step: Some(0.05),
                options: vec![],
                group: Some("Surface".to_string()),
            },
            EngineControlSpec {
                id: "cornerSoftness".to_string(),
                label: "Corner softness".to_string(),
                kind: EngineControlKind::Slider,
                effect: ControlEffect::Live,
                live_binding: Some("--dw-radius".to_string()),
                default_value: json!(12),
                min: Some(0.0),
                max: Some(24.0),
                step: Some(2.0),
                options: vec![],
                group: Some("Surface".to_string()),
            },
            EngineControlSpec {
                id: "density".to_string(),
                label: "Spacing density".to_string(),
                kind: EngineControlKind::Pills,
                effect: ControlEffect::Reroll,
                live_binding: None,
                default_value: json!("balanced"),
                min: None,
                max: None,
                step: None,
                options: vec![
                    ControlOption { value: "airy".into(), label: "Airy".into() },
                    ControlOption { value: "balanced".into(), label: "Balanced".into() },
                    ControlOption { value: "compact".into(), label: "Compact".into() },
                ],
                group: Some("Layout".to_string()),
            },
            EngineControlSpec {
                id: "paletteTemp".to_string(),
                label: "Palette mood".to_string(),
                kind: EngineControlKind::Pills,
                effect: ControlEffect::Reroll,
                live_binding: None,
                default_value: json!("auto"),
                min: None,
                max: None,
                step: None,
                options: vec![
                    ControlOption { value: "auto".into(), label: "Explore".into() },
                    ControlOption { value: "cool-mist".into(), label: "Cool Mist".into() },
                    ControlOption { value: "warm-cedar".into(), label: "Warm Cedar".into() },
                    ControlOption { value: "deep-dusk".into(), label: "Deep Dusk".into() },
                    ControlOption { value: "zen-washi".into(), label: "Zen Washi".into() },
                ],
                group: Some("Style".to_string()),
            },
        ]
    }
}

impl Default for HtmlCreativeEngine {
    fn default() -> Self {
        Self::new()
    }
}

fn stable_hash(s: &str) -> usize {
    let mut h: u64 = 14695981039346656037;
    for b in s.as_bytes() {
        h ^= *b as u64;
        h = h.wrapping_mul(1099511628211);
    }
    h as usize
}

fn build_theme_pc(
    preset: &UiStylePreset,
    corner_override: Option<u32>,
    softer_borders: bool,
    pad_px: u32,
) -> String {
    let radius = corner_override.unwrap_or(preset.radius_px);
    let border = if softer_borders {
        "rgba(0, 0, 0, 0.04)"
    } else {
        preset.border
    };
    format!(
        "target any\n\n\
         public token bg: color = {bg}\n\
         public token surface: color = {surface}\n\
         public token ink: color = {ink}\n\
         public token muted: color = {muted}\n\
         public token accent: color = {accent}\n\
         public token border: color = {border}\n\
         public token radius: length = {radius}px\n\
         public token pad: length = {pad_px}px\n\
         public token gap: length = {gap}px\n\
         public token grain: number = {grain:.2}\n\
         public token fontDisplay: string = {font}\n",
        bg = preset.bg,
        surface = preset.surface,
        ink = preset.ink,
        muted = preset.muted,
        accent = preset.accent,
        border = border,
        radius = radius,
        pad_px = pad_px,
        gap = (pad_px / 2).max(8),
        grain = preset.grain,
        font = format!("\"{}\"", escape_pc_str(preset.font_family)),
    )
}

fn escape_pc_str(raw: &str) -> String {
    raw.replace('\\', "\\\\").replace('"', "\\\"")
}

fn build_screen_pc(
    layout_id: &str,
    heading: &str,
    subtitle: &str,
    cta: &str,
    style_label: &str,
    no_hard_borders: bool,
) -> (String, Vec<String>) {
    let h = escape_pc_str(heading);
    let sub = escape_pc_str(subtitle);
    let cta_s = escape_pc_str(cta);
    let lbl = escape_pc_str(style_label);
    let border_rule = if no_hard_borders {
        "borderWidth: 0px"
    } else {
        "borderWidth: 1px\n    borderStyle: solid\n    borderColor: t.border"
    };

    let (body, signature) = match layout_id {
        "calm-stack" => (
            format!(
                "target html\nimport \"./theme.pc\" as t\n\n\
                 public component Screen {{\n\
                   render div shell {{\n\
                     style {{\n\
                       display: flex\n\
                       flexDirection: column\n\
                       gap: t.gap\n\
                       padding: t.pad\n\
                       backgroundColor: t.bg\n\
                       color: t.ink\n\
                     }}\n\
                     header topBar {{\n\
                       span kicker {{ text \"{lbl}\" }}\n\
                       h1 title {{ text \"{h}\" }}\n\
                       p lead {{ text \"{sub}\" }}\n\
                     }}\n\
                     section bodyCard {{\n\
                       style {{\n\
                         backgroundColor: t.surface\n\
                         borderRadius: t.radius\n\
                         padding: t.pad\n\
                         {border_rule}\n\
                       }}\n\
                       button primaryAction(type: \"button\") {{ text \"{cta_s}\" }}\n\
                     }}\n\
                   }}\n\
                 }}\n"
            ),
            vec!["Screen".into(), "shell".into(), "topBar".into(), "bodyCard".into()],
        ),
        "studio-grid" => (
            format!(
                "target html\nimport \"./theme.pc\" as t\n\n\
                 public component Screen {{\n\
                   render div shell {{\n\
                     style {{\n\
                       display: flex\n\
                       flexDirection: column\n\
                       gap: t.gap\n\
                       padding: t.pad\n\
                       backgroundColor: t.bg\n\
                       color: t.ink\n\
                     }}\n\
                     header masthead {{\n\
                       h1 title {{ text \"{h}\" }}\n\
                       p subtitle {{ text \"{sub}\" }}\n\
                     }}\n\
                     div gridRow {{\n\
                       style {{\n\
                         display: flex\n\
                         gap: t.gap\n\
                       }}\n\
                       article metricA {{\n\
                         style {{\n\
                           flex: 1\n\
                           backgroundColor: t.surface\n\
                           borderRadius: t.radius\n\
                           padding: t.pad\n\
                           {border_rule}\n\
                         }}\n\
                         span tagA {{ text \"{lbl}\" }}\n\
                       }}\n\
                       article metricB {{\n\
                         style {{\n\
                           flex: 1\n\
                           backgroundColor: t.surface\n\
                           borderRadius: t.radius\n\
                           padding: t.pad\n\
                           {border_rule}\n\
                         }}\n\
                         button ctaBtn(type: \"button\") {{ text \"{cta_s}\" }}\n\
                       }}\n\
                     }}\n\
                   }}\n\
                 }}\n"
            ),
            vec!["Screen".into(), "shell".into(), "masthead".into(), "gridRow".into(), "metricA".into(), "metricB".into()],
        ),
        "zen-sidebar" => (
            format!(
                "target html\nimport \"./theme.pc\" as t\n\n\
                 public component Screen {{\n\
                   render div shell {{\n\
                     style {{\n\
                       display: flex\n\
                       flexDirection: row\n\
                       gap: t.gap\n\
                       padding: t.pad\n\
                       backgroundColor: t.bg\n\
                       color: t.ink\n\
                     }}\n\
                     aside navRail {{\n\
                       style {{\n\
                         width: 220px\n\
                         backgroundColor: t.surface\n\
                         borderRadius: t.radius\n\
                         padding: t.pad\n\
                         {border_rule}\n\
                       }}\n\
                       span navLabel {{ text \"{lbl}\" }}\n\
                     }}\n\
                     main workspace {{\n\
                       style {{\n\
                         flex: 1\n\
                         backgroundColor: t.surface\n\
                         borderRadius: t.radius\n\
                         padding: t.pad\n\
                         {border_rule}\n\
                       }}\n\
                       h1 title {{ text \"{h}\" }}\n\
                       p subtitle {{ text \"{sub}\" }}\n\
                       button ctaBtn(type: \"button\") {{ text \"{cta_s}\" }}\n\
                     }}\n\
                   }}\n\
                 }}\n"
            ),
            vec!["Screen".into(), "shell".into(), "navRail".into(), "workspace".into()],
        ),
        _ => (
            format!(
                "target html\nimport \"./theme.pc\" as t\n\n\
                 public component Screen {{\n\
                   render div shell {{\n\
                     style {{\n\
                       display: flex\n\
                       flexDirection: column\n\
                       gap: t.gap\n\
                       padding: t.pad\n\
                       backgroundColor: t.bg\n\
                       color: t.ink\n\
                     }}\n\
                     section hero {{\n\
                       style {{\n\
                         backgroundColor: t.surface\n\
                         borderRadius: t.radius\n\
                         padding: t.pad\n\
                         {border_rule}\n\
                       }}\n\
                       span badge {{ text \"{lbl}\" }}\n\
                       h1 title {{ text \"{h}\" }}\n\
                       p subtitle {{ text \"{sub}\" }}\n\
                       button ctaBtn(type: \"button\") {{ text \"{cta_s}\" }}\n\
                     }}\n\
                   }}\n\
                 }}\n"
            ),
            vec!["Screen".into(), "shell".into(), "hero".into()],
        ),
    };
    (body, signature)
}

/// Extract structural signature (`component` names + element identifiers) from a `.pc` source
/// for verifiable layout-lock enforcement (never trusting an LLM prompt alone!).
pub fn extract_pc_structural_signature(source: &str) -> Result<Vec<String>, String> {
    let doc = paperclip::parse_document(source, "candidate.pc").map_err(|e| format!("parse .pc: {e}"))?;
    let mut sig = Vec::new();
    for comp in &doc.components {
        sig.push(comp.name.clone());
        if let Some(ref root) = comp.render {
            collect_element_sig(root, &mut sig);
        }
    }
    Ok(sig)
}

fn collect_element_sig(el: &paperclip::ast::ElementNode, out: &mut Vec<String>) {
    if let Some(ref name) = el.name {
        out.push(name.clone());
    } else {
        out.push(el.tag.clone());
    }
    for child in &el.children {
        if let paperclip::ast::ChildNode::Element(child_el) = child {
            collect_element_sig(child_el, out);
        }
    }
}

/// Enforce selection-only scope on an existing multi-component `.pc` workspace:
/// ONLY the AST-exact named component in `selection.node_id` / `selection.label` (and optional
/// `selection.source_file`) may change; all other components AND untouched files stay byte-identical.
///
/// Returns `(full_preview_files, modified_patch_files, matched_file)`.
fn build_selection_scoped_patch(
    base_pc_files: &BTreeMap<String, String>,
    target_name: &str,
    source_file_hint: Option<&str>,
    preset: &UiStylePreset,
    instruction: Option<&str>,
    slot: usize,
) -> Result<(BTreeMap<String, String>, BTreeMap<String, String>, String), String> {
    let mut out = base_pc_files.clone();
    let normalized_hint: Option<String> = source_file_hint.and_then(|raw| {
        let mut s = raw.trim();
        loop {
            if let Some(rest) = s.strip_prefix('/') {
                s = rest;
            } else if let Some(rest) = s.strip_prefix("./") {
                s = rest;
            } else {
                break;
            }
        }
        if s.is_empty() {
            None
        } else {
            Some(s.to_string())
        }
    });

    let find_exact_component =
        |path: &str, src: &str| -> Option<(usize, usize, bool)> {
            let doc = paperclip::parse_document(src, path).ok()?;
            let comp = doc.components.iter().find(|c| c.name == target_name)?;
            let start = comp.span.start;
            let end = comp.span.end;
            if start <= end
                && end <= src.len()
                && src.is_char_boundary(start)
                && src.is_char_boundary(end)
            {
                Some((start, end, comp.is_public))
            } else {
                None
            }
        };

    let matched: Option<(String, usize, usize, bool)> = if let Some(ref hint) = normalized_hint {
        base_pc_files
            .get(hint)
            .and_then(|src| find_exact_component(hint, src).map(|(s, e, p)| (hint.clone(), s, e, p)))
    } else {
        base_pc_files
            .iter()
            .filter(|(path, _)| path.as_str() != "theme.pc" && path.as_str() != "tokens.pc")
            .find_map(|(path, src)| {
                find_exact_component(path, src).map(|(s, e, p)| (path.clone(), s, e, p))
            })
    };

    let Some((file_key, start_idx, end_idx, is_public)) = matched else {
        return Err(match normalized_hint {
            Some(hint) => format!(
                "Selection target component \"{target_name}\" not found in \"{hint}\"."
            ),
            None => format!(
                "Selection target component \"{target_name}\" not found in workspace `.pc` files."
            ),
        });
    };

    let original = &base_pc_files[&file_key];
    let prefix_before_comp = &original[..start_idx];
    let suffix_after_comp = &original[end_idx..];
    let pub_kw = if is_public { "public " } else { "" };
    let note = escape_pc_str(
        instruction
            .filter(|s| !s.trim().is_empty())
            .unwrap_or(preset.label),
    );
    let updated_block = format!(
        "{pub_kw}component {target_name} {{\n  render div scopedRoot {{\n    style {{\n      backgroundColor: {surface}\n      color: {ink}\n      borderRadius: {rad}px\n      padding: 16px\n    }}\n    span variantLabel {{ text \"{lbl} · #{num} ({note})\" }}\n  }}\n}}",
        pub_kw = pub_kw,
        surface = preset.surface,
        ink = preset.ink,
        rad = preset.radius_px,
        lbl = preset.label,
        num = slot + 1,
        note = note,
    );

    let mut next_src = String::with_capacity(original.len() + updated_block.len());
    next_src.push_str(prefix_before_comp);
    next_src.push_str(&updated_block);
    next_src.push_str(suffix_after_comp);

    // Structural verification: unrelated components before/after MUST remain byte-identical!
    if !next_src.starts_with(prefix_before_comp) || !next_src.ends_with(suffix_after_comp) {
        return Err("Selection scope violation: edit leaked outside targeted component.".to_string());
    }

    out.insert(file_key.clone(), next_src.clone());
    let mut patch_only = BTreeMap::new();
    patch_only.insert(file_key.clone(), next_src);
    Ok((out, patch_only, file_key))
}

/// Attempt real LLM-authored Paperclip HTML/CSS generation with up to 1 automatic
/// compiler-guided repair turn, strictly verifying locked layout AST signatures and
/// locked `theme.pc` preservation before accepting the output.
#[allow(clippy::too_many_arguments)]
async fn try_llm_generate_html_slot(
    host: &dyn HostCapabilities,
    req: &ExploreRequest,
    slot: usize,
    preset: &UiStylePreset,
    layout_id: &str,
    locked_ckpt: Option<&HtmlCheckpointPayload>,
    ref_images: &[VisionImageInput],
    drift: f32,
    ref_pull: f32,
) -> Option<(String, String, String)> {
    if !host.has_inference() {
        return None;
    }

    let taste_clause = req
        .taste
        .as_ref()
        .map(|t| {
            format!(
                "Project Taste (v{}): {}. KEEP: {:?}. AVOID: {:?}.",
                t.version, t.summary, t.keep, t.avoid
            )
        })
        .unwrap_or_else(|| "No locked Taste Memory yet.".to_string());

    let history_clause = if req.turn_history.is_empty() {
        String::new()
    } else {
        let turns: Vec<String> = req
            .turn_history
            .iter()
            .rev()
            .take(6)
            .rev()
            .map(|t| format!("{}: {}", t.role, t.text))
            .collect();
        format!("\nConversation history:\n{}", turns.join("\n"))
    };

    let lock_clause = match locked_ckpt {
        Some(ck) if ck.kind == "layout" => format!(
            "\nLOCKED LAYOUT CONSTRAINT (MUST PRESERVE EXACT COMPONENT & ELEMENT STRUCTURE): {:?}",
            ck.layout_signature
        ),
        Some(ck) if ck.kind == "style" => format!(
            "\nLOCKED VISUAL STYLE (DO NOT MODIFY theme.pc — import and use its tokens):\n```pc\n{}\n```",
            ck.theme_pc
        ),
        _ => String::new(),
    };

    let system_prompt = "You are a Staff UI Designer authoring valid Paperclip v2 (.pc) files. \
        Return STRICT JSON only: {\"label\": \"short direction name\", \"themePc\": \"...\", \"screenPc\": \"...\"}. \
        Paperclip v2 syntax rules: `target any` for theme.pc with `public token name: color|length|number|string = value`; \
        `target html` + `import \"./theme.pc\" as t` for screen.pc; `public component Screen { render div shell { style { prop: value } ... } }`; \
        one CSS property per line inside `style { ... }` (NO commas or semicolons between properties), `text \"...\"` for text nodes.";

    let mut user_prompt = format!(
        "Create option #{num} of {total} (archetype hint: {layout_id}, mood hint: {mood}, drift={drift:.2}, referencePull={ref_pull:.2}).\n\
         User request: {instr}\n\
         {taste_clause}{history_clause}{lock_clause}\n\
         Controls: {controls}",
        num = slot + 1,
        total = req.count,
        mood = preset.label,
        instr = req.instruction.as_deref().unwrap_or("Design a clean cohesive screen."),
        controls = serde_json::to_string(&req.controls).unwrap_or_else(|_| "{}".to_string()),
    );

    // Up to 2 attempts: initial generation + 1 automatic compiler-guided repair turn!
    for attempt in 0..2 {
        if host.cancellation().is_cancelled() {
            return None;
        }
        let Ok(val) = host
            .inference_json(system_prompt, &user_prompt, ref_images)
            .await
        else {
            return None;
        };

        let label = val
            .get("label")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(preset.label)
            .to_string();

        // Enforce verifiable locked visual style: never allow LLM to overwrite locked theme.pc!
        let theme_pc = match locked_ckpt {
            Some(ck) if ck.kind == "style" => ck.theme_pc.clone(),
            _ => match val
                .get("themePc")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                Some(s) => s.to_string(),
                None => return None,
            },
        };
        let Some(screen_pc) = val
            .get("screenPc")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
        else {
            return None;
        };

        let mut pc_files = BTreeMap::new();
        pc_files.insert("theme.pc".to_string(), theme_pc.clone());
        pc_files.insert("screen.pc".to_string(), screen_pc.clone());

        let mut diagnostics = host.validate_pc_draft(&pc_files).unwrap_or_default();

        // Enforce verifiable structural layout lock!
        if let Some(ck) = locked_ckpt {
            if ck.kind == "layout" {
                match extract_pc_structural_signature(&screen_pc) {
                    Ok(sig) if sig == ck.layout_signature => {}
                    Ok(sig) => diagnostics.push(format!(
                        "Layout lock violation: expected element structure {:?} but got {:?}",
                        ck.layout_signature, sig
                    )),
                    Err(e) => diagnostics.push(e),
                }
            }
        }

        if diagnostics.is_empty() {
            return Some((label, theme_pc, screen_pc));
        }

        if attempt == 0 {
            user_prompt = format!(
                "Your previous Paperclip v2 draft had compiler/lock errors:\n- {}\n\n\
                 Repair `themePc` and `screenPc` so they parse cleanly and obey every constraint. Return strict JSON only.",
                diagnostics.join("\n- ")
            );
        }
    }

    None
}

impl CreativeEngine for HtmlCreativeEngine {
    fn target_id(&self) -> &str {
        "html"
    }

    fn describe(&self, _ctx: &DescribeContext) -> EngineOffer {
        EngineOffer {
            target_id: "html".to_string(),
            executor_version: "html-v2".to_string(),
            label: "Paperclip HTML / CSS UI".to_string(),
            description: Some(
                "Generates N live, interactive HTML/CSS Paperclip candidates steered by Taste Memory, Drift, Reference Pull, and Chat knobs."
                    .to_string(),
            ),
            accepted_inputs: vec![
                InputKind::Doodle,
                InputKind::Image,
                InputKind::Text,
                InputKind::Selection,
                InputKind::Taste,
                InputKind::Candidate,
            ],
            output_profiles: vec![OUTPUT_PROFILE_HTML_PC.to_string()],
            count: CountBounds {
                default: 3,
                min: 1,
                max: 6,
            },
            steering: SteeringCapabilities {
                supports_drift: true,
                supports_reference_pull: true,
                supports_selection_scope: true,
                supports_multi_parent_blend: true,
            },
            controls: Self::default_controls(),
            availability: EngineAvailability::Available,
            limitations: vec![],
        }
    }

    fn explore<'a>(
        &'a self,
        req: &'a ExploreRequest,
        host: &'a dyn HostCapabilities,
    ) -> CreativeExploreFuture<'a> {
        Box::pin(async move {
            let cancel = host.cancellation();
            if cancel.is_cancelled() {
                return Ok(());
            }

            let instruction = req
                .instruction
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty());
            let lower_instr = instruction.unwrap_or("").to_ascii_lowercase();
            let taste_avoids_borders = req.taste.as_ref().is_some_and(|t| {
                t.avoid
                    .iter()
                    .any(|a| a.to_ascii_lowercase().contains("border"))
            });
            let softer_borders = taste_avoids_borders
                || lower_instr.contains("border")
                || lower_instr.contains("zen")
                || lower_instr.contains("clean")
                || lower_instr.contains("natural");

            let density = req
                .controls
                .get("density")
                .and_then(Value::as_str)
                .unwrap_or("balanced");
            let pad_px = match density {
                "airy" => 28,
                "compact" => 12,
                _ => 20,
            };
            let corner_override = req
                .controls
                .get("cornerSoftness")
                .and_then(Value::as_u64)
                .map(|v| v as u32);
            let palette_pref = req.controls.get("paletteTemp").and_then(Value::as_str);
            let drift = req.steering.drift.unwrap_or(0.45).clamp(0.0, 1.0);
            let ref_pull = req.steering.reference_pull.unwrap_or(0.4).clamp(0.0, 1.0);

            // Decode optional locked checkpoint (either "layout" or "style")
            let locked_ckpt: Option<HtmlCheckpointPayload> = req
                .steering
                .lock_checkpoint
                .as_deref()
                .and_then(|s| s.strip_prefix("ckpt:html:"))
                .and_then(|digest| host.read_artifact(digest).ok())
                .and_then(|(_, bytes)| serde_json::from_slice(&bytes).ok());

            // Emit conversational Taste Diff reflection into Chat
            let mut cut = Vec::new();
            let mut keep = Vec::new();
            let mut shift = Vec::new();
            if softer_borders {
                cut.push("sharp boxy borders".to_string());
                shift.push("open spacing & gentle corners".to_string());
            }
            if let Some(ref t) = req.taste {
                if !t.summary.is_empty() {
                    keep.push(format!("Taste: {}", t.summary));
                }
                for k in t.keep.iter().take(2) {
                    keep.push(k.clone());
                }
            }
            if let Some(ref ck) = locked_ckpt {
                if ck.kind == "layout" {
                    keep.push(format!("locked layout ({})", ck.layout_id));
                    shift.push("exploring surface & palette treatments".to_string());
                } else if ck.kind == "style" {
                    keep.push(format!("locked visual style ({})", ck.style_name));
                    shift.push("exploring layout compositions".to_string());
                }
            }
            if let Some(ref sel) = req.steering.selection {
                let target = sel
                    .node_id
                    .as_deref()
                    .or(sel.label.as_deref())
                    .unwrap_or("selection");
                keep.push("surrounding screen & shared tokens".to_string());
                shift.push(format!("scoped variations for `{target}` only"));
            }

            host.emit(EngineEvent::Reflection {
                summary: format!(
                    "Drafted {} live HTML/CSS options (drift={:.0}%, pull={:.0}%).",
                    req.count,
                    drift * 100.0,
                    ref_pull * 100.0
                ),
                interpretation: instruction.map(str::to_string),
                diff: Some(ReflectionDiff { cut, keep, shift }),
                editable_interpretation: false,
            });

            // Optional approval-gated Taste Memory proposal when user articulates a strong durable rule
            if softer_borders && req.intent == ExploreIntent::Generate {
                host.emit(EngineEvent::TasteProposal {
                    summary: "Save \"Soft borderless surfaces & breathable spacing\" to Project Taste?".to_string(),
                    delta: TasteDelta {
                        add_keep: vec!["breathable spacing & gentle corners".to_string()],
                        add_avoid: vec!["harsh 90s borders".to_string()],
                        summary_patch: None,
                    },
                });
            }

            let base_heading = locked_ckpt
                .as_ref()
                .map(|c| c.heading.clone())
                .or_else(|| instruction.map(str::to_string))
                .unwrap_or_else(|| "Design Direction Study".to_string());
            let base_subtitle = locked_ckpt
                .as_ref()
                .map(|c| c.subtitle.clone())
                .unwrap_or_else(|| {
                    req.taste
                        .as_ref()
                        .map(|t| format!("Steered by {} (v{})", t.summary, t.version))
                        .unwrap_or_else(|| "Interactive zero-cascade Paperclip layout.".to_string())
                });

            // Collect optional reference/doodle images once for vision-grounded HTML generation.
            let ref_images: Vec<VisionImageInput> = req
                .inputs
                .iter()
                .filter(|i| matches!(i.kind, InputKind::Image | InputKind::Doodle))
                .filter_map(|i| i.digest.as_deref())
                .filter_map(|d| host.read_artifact(d).ok())
                .take(3)
                .map(|(mime, bytes)| VisionImageInput {
                    mime_type: mime,
                    data_base64: B64.encode(bytes),
                })
                .collect();

            let slots: Vec<usize> = match req.target_slot {
                Some(s) => vec![s],
                None => (0..req.count).collect(),
            };

            let sem = Arc::new(Semaphore::new(host.budget().max_concurrency.max(1)));
            let mut futs = Vec::with_capacity(slots.len());

            for slot in slots {
                let sem = Arc::clone(&sem);
                let cancel = cancel.clone();
                let nonce = req.nonce.clone();
                let base_heading = base_heading.clone();
                let base_subtitle = base_subtitle.clone();
                let locked_ckpt = locked_ckpt.clone();
                let selection = req.steering.selection.clone();
                let base_pc_files = req.base_pc_files.clone();
                let base_ref = req.base.clone();
                let ref_images = ref_images.clone();

                futs.push(async move {
                    let _permit = sem.acquire_owned().await.ok();
                    if cancel.is_cancelled() {
                        return;
                    }

                    let offset = stable_hash(&nonce) % UI_STYLE_PRESETS.len();
                    let preset = if let Some(pref) =
                        palette_pref.filter(|p| !p.is_empty() && *p != "auto")
                    {
                        if slot == 0 && drift < 0.6 {
                            UI_STYLE_PRESETS
                                .iter()
                                .find(|p| p.id == pref)
                                .unwrap_or(&UI_STYLE_PRESETS[(offset + slot) % UI_STYLE_PRESETS.len()])
                        } else {
                            &UI_STYLE_PRESETS[(offset + slot) % UI_STYLE_PRESETS.len()]
                        }
                    } else {
                        &UI_STYLE_PRESETS[(offset + slot) % UI_STYLE_PRESETS.len()]
                    };

                    // Selection-scoped mode: strictly mutate ONLY the targeted component
                    if let Some(ref sel) = selection {
                        if let Some(target_comp) = sel.node_id.as_deref().or(sel.label.as_deref()) {
                            if !base_pc_files.is_empty() {
                                match build_selection_scoped_patch(
                                    &base_pc_files,
                                    target_comp,
                                    sel.source_file.as_deref(),
                                    preset,
                                    instruction,
                                    slot,
                                ) {
                                    Ok((preview_files, patch_files, matched_file)) => {
                                        if let Ok(errs) = host.validate_pc_draft(&patch_files) {
                                            if !errs.is_empty() {
                                                host.emit(EngineEvent::Failed {
                                                    slot,
                                                    code: "pc_validation_failed".to_string(),
                                                    message: errs.join("; "),
                                                    retryable: true,
                                                });
                                                return;
                                            }
                                        }
                                        let payload_bytes =
                                            serde_json::to_vec(&preview_files).unwrap_or_default();
                                        let Ok(art) = host.write_artifact(
                                            &payload_bytes,
                                            &format!("html-scoped-{slot}.json"),
                                            "application/json",
                                            ArtifactRole::Playable,
                                            OUTPUT_PROFILE_HTML_PC,
                                            1,
                                            vec!["html-dom".to_string()],
                                        ) else {
                                            return;
                                        };
                                        let cand_id = format!("html-{nonce}-sel-{slot}");
                                        host.emit(EngineEvent::Candidate {
                                            slot,
                                            candidate: Candidate {
                                                id: cand_id.clone(),
                                                revision: 1,
                                                target_id: "html".to_string(),
                                                label: format!("{} · {} ({target_comp})", slot + 1, preset.label),
                                                readiness: CandidateReadiness::Ready,
                                                artifacts: vec![art.clone()],
                                                checkpoints: vec![],
                                                controls: Self::default_controls(),
                                                continuation: format!("ckpt:html:{}", art.digest),
                                                draft_take_ref: None,
                                                active_pc_path: Some(matched_file.clone()),
                                                parent_candidate_id: base_ref
                                                    .as_ref()
                                                    .map(|b| b.candidate_id.clone()),
                                                parent_revision: base_ref
                                                    .as_ref()
                                                    .map(|b| b.revision),
                                                locked_checkpoint: None,
                                            },
                                            doc_patch: Some(CandidateDocPatch {
                                                active_pc_path: Some(matched_file),
                                                pc_files: patch_files,
                                                extra_text_files: BTreeMap::new(),
                                                asset_digests: BTreeMap::new(),
                                                active_target: Some("html".to_string()),
                                                engine: Some("html".to_string()),
                                                summary: Some(format!(
                                                    "Scoped update to {target_comp} ({})",
                                                    preset.label
                                                )),
                                            }),
                                        });
                                        return;
                                    }
                                    Err(err) => {
                                        host.emit(EngineEvent::Failed {
                                            slot,
                                            code: "selection_scope_error".to_string(),
                                            message: err,
                                            retryable: false,
                                        });
                                        return;
                                    }
                                }
                            }
                        }
                    }

                    // Determine layout & theme respecting verifiable non-linear locks
                    let (layout_id, layout_label) = match locked_ckpt.as_ref() {
                        Some(ck) if ck.kind == "layout" => {
                            let lbl = LAYOUT_ARCHETYPES
                                .iter()
                                .find(|(id, _)| *id == ck.layout_id)
                                .map(|(_, l)| *l)
                                .unwrap_or("Locked Layout");
                            (ck.layout_id.as_str(), lbl)
                        }
                        _ => {
                            let idx = (offset + slot) % LAYOUT_ARCHETYPES.len();
                            LAYOUT_ARCHETYPES[idx]
                        }
                    };

                    // Try real LLM-authored Paperclip generation (+ 1-turn compiler repair) when
                    // inference is available; seamlessly fall back to strict deterministic synthesis offline.
                    let (style_label, theme_pc, screen_pc) = if let Some((llm_lbl, llm_theme, llm_screen)) =
                        try_llm_generate_html_slot(
                            host,
                            req,
                            slot,
                            preset,
                            layout_id,
                            locked_ckpt.as_ref(),
                            &ref_images,
                            drift,
                            ref_pull,
                        )
                        .await
                    {
                        (llm_lbl, llm_theme, llm_screen)
                    } else {
                        let (theme_pc, style_label) = match locked_ckpt.as_ref() {
                            Some(ck) if ck.kind == "style" => {
                                (ck.theme_pc.clone(), ck.style_name.clone())
                            }
                            _ => (
                                build_theme_pc(preset, corner_override, softer_borders, pad_px),
                                preset.label.to_string(),
                            ),
                        };
                        let (screen_pc, _fallback_sig) = build_screen_pc(
                            layout_id,
                            &base_heading,
                            &base_subtitle,
                            "Explore Direction",
                            &style_label,
                            softer_borders,
                        );
                        (style_label, theme_pc, screen_pc)
                    };
                    let sig = match extract_pc_structural_signature(&screen_pc) {
                        Ok(s) => s,
                        Err(err) => {
                            host.emit(EngineEvent::Failed {
                                slot,
                                code: "pc_parse_failed".to_string(),
                                message: err,
                                retryable: true,
                            });
                            return;
                        }
                    };

                    // Structural lock verification: if layout was locked, parsed AST signature MUST match!
                    if let Some(ref ck) = locked_ckpt {
                        if ck.kind == "layout" {
                            match extract_pc_structural_signature(&screen_pc) {
                                Ok(actual_sig) if actual_sig == ck.layout_signature => {}
                                Ok(_) | Err(_) => {
                                    host.emit(EngineEvent::Failed {
                                        slot,
                                        code: "layout_lock_violation".to_string(),
                                        message: "Generated UI deviated from locked layout structure.".to_string(),
                                        retryable: true,
                                    });
                                    return;
                                }
                            }
                        }
                    }

                    let mut pc_files = BTreeMap::new();
                    pc_files.insert("theme.pc".to_string(), theme_pc.clone());
                    pc_files.insert("screen.pc".to_string(), screen_pc.clone());

                    if let Ok(errs) = host.validate_pc_draft(&pc_files) {
                        if !errs.is_empty() {
                            host.emit(EngineEvent::Failed {
                                slot,
                                code: "pc_validation_failed".to_string(),
                                message: errs.join("; "),
                                retryable: true,
                            });
                            return;
                        }
                    }

                    let Ok(theme_art) = host.write_artifact(
                        theme_pc.as_bytes(),
                        &format!("theme-{slot}.pc"),
                        "text/x-paperclip",
                        ArtifactRole::Source,
                        "dotwork.theme.pc.v1",
                        1,
                        vec![],
                    ) else {
                        return;
                    };
                    let playable_bytes = serde_json::to_vec(&pc_files).unwrap_or_default();
                    let Ok(playable_art) = host.write_artifact(
                        &playable_bytes,
                        &format!("html-candidate-{slot}.json"),
                        "application/json",
                        ArtifactRole::Playable,
                        OUTPUT_PROFILE_HTML_PC,
                        1,
                        vec!["html-dom".to_string()],
                    ) else {
                        return;
                    };

                    // Emit TWO non-linear opaque checkpoints: "Keep layout" & "Keep visual style"
                    let layout_ckpt = HtmlCheckpointPayload {
                        kind: "layout".to_string(),
                        layout_id: layout_id.to_string(),
                        layout_signature: sig.clone(),
                        theme_pc: theme_pc.clone(),
                        theme_digest: theme_art.digest.clone(),
                        style_name: style_label.clone(),
                        heading: base_heading.clone(),
                        subtitle: base_subtitle.clone(),
                    };
                    let style_ckpt = HtmlCheckpointPayload {
                        kind: "style".to_string(),
                        ..layout_ckpt.clone()
                    };

                    let Ok(layout_ckpt_art) = host.write_artifact(
                        &serde_json::to_vec(&layout_ckpt).unwrap_or_default(),
                        &format!("ckpt-layout-{slot}.json"),
                        "application/json",
                        ArtifactRole::Checkpoint,
                        "dotwork.html.checkpoint.v1",
                        1,
                        vec![],
                    ) else {
                        return;
                    };
                    let Ok(style_ckpt_art) = host.write_artifact(
                        &serde_json::to_vec(&style_ckpt).unwrap_or_default(),
                        &format!("ckpt-style-{slot}.json"),
                        "application/json",
                        ArtifactRole::Checkpoint,
                        "dotwork.html.checkpoint.v1",
                        1,
                        vec![],
                    ) else {
                        return;
                    };

                    let cand_id = format!("html-{nonce}-s{slot}");
                    host.emit(EngineEvent::Candidate {
                        slot,
                        candidate: Candidate {
                            id: cand_id,
                            revision: 1,
                            target_id: "html".to_string(),
                            label: format!("{} · {} ({})", slot + 1, style_label, layout_label),
                            readiness: CandidateReadiness::Ready,
                            artifacts: vec![theme_art, playable_art],
                            checkpoints: vec![
                                CheckpointOffer {
                                    checkpoint_ref: format!("ckpt:html:{}", layout_ckpt_art.digest),
                                    label: "Keep layout".to_string(),
                                    description: Some("Freeze structure and vary color, texture & typography".to_string()),
                                },
                                CheckpointOffer {
                                    checkpoint_ref: format!("ckpt:html:{}", style_ckpt_art.digest),
                                    label: "Keep visual style".to_string(),
                                    description: Some("Freeze theme tokens and explore fresh layouts".to_string()),
                                },
                            ],
                            controls: Self::default_controls(),
                            continuation: format!("ckpt:html:{}", style_ckpt_art.digest),
                            draft_take_ref: None,
                            active_pc_path: Some("screen.pc".to_string()),
                            parent_candidate_id: base_ref.as_ref().map(|b| b.candidate_id.clone()),
                            parent_revision: base_ref.as_ref().map(|b| b.revision),
                            locked_checkpoint: req.steering.lock_checkpoint.clone(),
                        },
                        doc_patch: Some(CandidateDocPatch {
                            pc_files,
                            extra_text_files: BTreeMap::new(),
                            asset_digests: BTreeMap::new(),
                            active_pc_path: Some("screen.pc".to_string()),
                            active_target: Some("html".to_string()),
                            engine: Some("html".to_string()),
                            summary: Some(format!("HTML {} ({})", style_label, layout_label)),
                        }),
                    });
                });
            }

            futures_util::future::join_all(futs).await;
            Ok(())
        })
    }
}
