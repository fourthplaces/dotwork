//! Target- and engine-adaptive agent briefing synthesizer and non-destructive repo setup
//! helpers (`dotwork init --agent`, `dotwork agent sync`, `dotwork_agent_context` MCP).
//!
//! Pure and zero-I/O:
//! - Compresses arbitrarily large token files (even 3,798-line multi-axis OKLCH themes) into a
//!   compact semantic role summary + variant list so coding agents never blow their context window.
//! - Adapts to the repo's actual configured targets (`html`, `swiftui`, `compose`, `dotwork/*`)
//!   and workspace custom engines (`engines/*/schema.json`).
//! - Provides byte-idempotent, non-destructive mergers for `AGENTS.md`, `.mcp.json`,
//!   `.claude/skills/paperclip/SKILL.md`, `.claude/settings.json` (15ms `.pc` PostToolUse hook),
//!   and `.cursor/rules/paperclip.mdc`.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use paperclip::{
    infer_type_from_expr, parse_document, render_language_card, Expr, InferredType, LintConfig,
    LintPreset, PcFileKind, TargetSchema, VariantKind,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

pub const AGENTS_MD_START_MARKER: &str = "<!-- dotwork:agent:start -->";
pub const AGENTS_MD_END_MARKER: &str = "<!-- dotwork:agent:end -->";
const MAX_TOKENS_PER_CATEGORY: usize = 24;
const MAX_COMPONENTS_LISTED: usize = 40;
const MAX_STYLES_LISTED: usize = 30;

/// Input for synthesizing a workspace's agent briefing.
#[derive(Debug, Clone, Default)]
pub struct AgentContextRequest {
    pub project_name: Option<String>,
    /// Workspace `.pc` files (`rel_path -> source`).
    pub files: BTreeMap<String, String>,
    /// Discovered custom workspace engine schemas (`engines/<name>/schema.json -> raw JSON`).
    pub extra_schema_jsons: BTreeMap<String, String>,
    /// Targets explicitly configured in `dotwork.toml` (`[[paperclip.targets]]`).
    pub configured_targets: Vec<String>,
    /// Active lint configuration from `dotwork.toml`.
    pub lint_config: LintConfig,
}

/// Compact summary of the workspace returned alongside the rendered Markdown handbook.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentContextSummary {
    pub targets: Vec<String>,
    pub custom_engines: Vec<String>,
    pub token_files: Vec<String>,
    pub total_public_tokens: usize,
    pub theme_variants: Vec<String>,
    pub public_styles: Vec<String>,
    pub public_types: Vec<String>,
    pub public_components: Vec<String>,
    pub lint_preset: String,
    pub locked_rules: Vec<String>,
}

/// Complete synthesized agent briefing (Markdown + structured JSON summary).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentBriefing {
    pub markdown: String,
    pub summary: AgentContextSummary,
}

/// Synthesize `.dotwork/AGENT.md` (compiler language card + compressed live workspace inventory).
pub fn synthesize_agent_briefing(req: &AgentContextRequest) -> AgentBriefing {
    let mut targets: BTreeSet<String> = req
        .configured_targets
        .iter()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect();

    let mut custom_schemas: Vec<TargetSchema> = Vec::new();
    for raw in req.extra_schema_jsons.values() {
        if let Ok(schema) = serde_json::from_str::<TargetSchema>(raw) {
            targets.insert(schema.id.clone());
            custom_schemas.push(schema);
        }
    }
    custom_schemas.sort_by(|a, b| a.id.cmp(&b.id));
    custom_schemas.dedup_by(|a, b| a.id == b.id);

    let mut token_files: Vec<String> = Vec::new();
    let mut tokens_by_cat: BTreeMap<&'static str, Vec<String>> = BTreeMap::new();
    let mut total_public_tokens = 0usize;
    let mut theme_variants: BTreeSet<String> = BTreeSet::new();
    let mut public_styles: Vec<(String, String)> = Vec::new();
    let mut public_types: Vec<(String, String)> = Vec::new();
    let mut public_components: Vec<String> = Vec::new();
    let mut component_lines: Vec<String> = Vec::new();

    for (path, content) in &req.files {
        let Ok(doc) = parse_document(content, path) else {
            continue;
        };
        let eff_target = doc.effective_target();
        if eff_target != "any" {
            targets.insert(eff_target.to_string());
        }
        if doc.classify_kind() == PcFileKind::TokenFile && !doc.tokens.is_empty() {
            token_files.push(path.clone());
        }
        for tok in doc.tokens.iter().filter(|t| t.is_public) {
            total_public_tokens += 1;
            let cat = classify_token_bucket(&tok.name, &tok.value);
            tokens_by_cat
                .entry(cat)
                .or_default()
                .push(format!("`{}`", tok.name));
        }
        for v in doc.variants.iter().filter(|v| v.is_public) {
            theme_variants.insert(v.name.clone());
        }
        for st in doc.styles.iter().filter(|s| s.is_public) {
            if let Some(ref name) = st.name {
                public_styles.push((name.clone(), path.clone()));
            }
        }
        for ty in doc.types.iter().filter(|t| t.is_public) {
            public_types.push((ty.name.clone(), path.clone()));
        }
        for comp in doc.components.iter().filter(|c| c.is_public) {
            public_components.push(comp.name.clone());
            let mut parts: Vec<String> = Vec::new();
            if !comp.props.is_empty() {
                let ps: Vec<&str> = comp.props.iter().map(|p| p.name.as_str()).collect();
                parts.push(format!("props: {}", ps.join(", ")));
            }
            if !comp.variants.is_empty() {
                let vs: Vec<String> = comp
                    .variants
                    .iter()
                    .map(|v| match &v.kind {
                        VariantKind::Boolean { name, .. } => name.clone(),
                        VariantKind::Exclusive { group, states, .. } => {
                            format!("{group}={}", states.join("|"))
                        }
                    })
                    .collect();
                parts.push(format!("variants: {}", vs.join(", ")));
            }
            let impl_part = comp
                .implements
                .as_ref()
                .map(|r| format!(" implements `{}`", r.segments.join(".")))
                .unwrap_or_default();
            let detail = if parts.is_empty() {
                String::new()
            } else {
                format!(" ({})", parts.join("; "))
            };
            component_lines.push(format!(
                "- `{}` (`target {eff_target}` in `{path}`){impl_part}{detail}",
                comp.name
            ));
        }
    }

    let targets_vec: Vec<String> = targets.into_iter().collect();
    let custom_engine_ids: Vec<String> = custom_schemas.iter().map(|s| s.id.clone()).collect();
    let theme_variants_vec: Vec<String> = theme_variants.into_iter().collect();

    let mut md = String::with_capacity(8_192);
    let title = req.project_name.as_deref().unwrap_or("Dotwork / Paperclip Workspace");
    let _ = writeln!(md, "# Agent Guide — {title}\n");
    md.push_str(
        "> Auto-generated by `dotwork init` / `dotwork agent sync`. Do not hand-edit; re-run `dotwork agent sync` after adding tokens or components.\n\n",
    );

    // 1. Golden Agent Workflow (always first so coding agents follow it immediately).
    md.push_str("## Quick Agent Workflow\n");
    md.push_str("1. **Use existing tokens & components below** — never hardcode hex colors, raw spacing, or duplicate existing primitives. Instantiate imported components as `alias.ComponentName instanceName(prop: val)` and toggle visibility via `style variant` (no inline JSX ternary).\n");
    md.push_str("2. **Need a standard UI primitive?** Run `dotwork add button dialog input tabs card badge select popover menu toast sheet [--target html,swiftui,compose|all]` (or MCP `dotwork_kit` with `action: \"add\"`) — adapts to your single `tokens.pc` and auto-syncs `.dotwork/AGENT.md`.\n");
    md.push_str("3. **Verify every `.pc` edit in one call:** run `dotwork verify --fix --visual --json <file.pc>` (or MCP `dotwork_verify` with `autoFix: true, captureVisual: true`) — normalizes mechanical slips, applies safe lint fixes, renders a headless multi-state contact sheet (`Default | Light/Dark | Mobile 390px | Variants`), audits real browser overflow/clipping/<44px hit targets, and prints exact host call-site snippets (`import { Name } from './file.pc'`).\n\n");

    // 2. Live Compressed Workspace Inventory.
    md.push_str("## Live Workspace Inventory\n");
    if !targets_vec.is_empty() {
        let _ = writeln!(md, "- **Active targets:** `{}`", targets_vec.join("`, `"));
    }
    let preset_str = lint_preset_label(req.lint_config.preset);
    let _ = writeln!(
        md,
        "- **Lint preset:** `{}`{}",
        preset_str,
        if req.lint_config.locked_rules.is_empty() {
            String::new()
        } else {
            format!(" (locked: `{}`)", req.lint_config.locked_rules.join("`, `"))
        }
    );
    if !token_files.is_empty() {
        let _ = writeln!(
            md,
            "- **Token file(s):** `{}` ({total_public_tokens} public tokens)",
            token_files.join("`, `")
        );
    }
    if !theme_variants_vec.is_empty() {
        let shown: Vec<&str> = theme_variants_vec.iter().take(16).map(String::as_str).collect();
        let more = if theme_variants_vec.len() > 16 {
            format!(" (+{} more)", theme_variants_vec.len() - 16)
        } else {
            String::new()
        };
        let _ = writeln!(
            md,
            "- **Theme / mode variants ({}):** `{}`{more}",
            theme_variants_vec.len(),
            shown.join("`, `")
        );
    }
    md.push('\n');

    if !tokens_by_cat.is_empty() {
        md.push_str("### Semantic Tokens (Deduplicated — Do Not Read Raw Variant Tables)\n");
        for (cat, mut names) in tokens_by_cat {
            names.sort();
            names.dedup();
            let extra = if names.len() > MAX_TOKENS_PER_CATEGORY {
                format!(" *(+{} more)*", names.len() - MAX_TOKENS_PER_CATEGORY)
            } else {
                String::new()
            };
            let slice: Vec<&str> = names
                .iter()
                .take(MAX_TOKENS_PER_CATEGORY)
                .map(String::as_str)
                .collect();
            let _ = writeln!(md, "- **{cat}:** {}{extra}", slice.join(", "));
        }
        md.push('\n');
    }

    if !public_styles.is_empty() {
        md.push_str("### Reusable Shared Styles (`style extends ...`)\n");
        for (name, path) in public_styles.iter().take(MAX_STYLES_LISTED) {
            let _ = writeln!(md, "- `{name}` (`{path}`)");
        }
        if public_styles.len() > MAX_STYLES_LISTED {
            let _ = writeln!(md, "- *(+{} more styles)*", public_styles.len() - MAX_STYLES_LISTED);
        }
        md.push('\n');
    }

    if !public_types.is_empty() {
        md.push_str("### Shared Types & Contracts (`implements ...`)\n");
        for (name, path) in public_types.iter().take(MAX_STYLES_LISTED) {
            let _ = writeln!(md, "- `{name}` (`{path}`)");
        }
        md.push('\n');
    }

    if !component_lines.is_empty() {
        md.push_str("### Existing Public Components\n");
        for line in component_lines.iter().take(MAX_COMPONENTS_LISTED) {
            let _ = writeln!(md, "{line}");
        }
        if component_lines.len() > MAX_COMPONENTS_LISTED {
            let _ = writeln!(
                md,
                "- *(+{} more components)*",
                component_lines.len() - MAX_COMPONENTS_LISTED
            );
        }
        md.push('\n');
    }

    if !custom_schemas.is_empty() {
        md.push_str("### Custom Workspace Engines (`engines/*/schema.json`)\n");
        for s in &custom_schemas {
            let elems: Vec<&str> = s.elements.iter().take(10).map(|e| e.tag.as_str()).collect();
            let _ = writeln!(md, "- **`target {}`** ({}): {}", s.id, s.label, s.description);
            if !elems.is_empty() {
                let _ = writeln!(md, "  - Elements: `{}`", elems.join("`, `"));
            }
        }
        md.push('\n');
    }

    // 3. Target-specific micro-idioms only for active targets in this repo.
    if targets_vec.iter().any(|t| t == "html" || t == "web") {
        md.push_str("### Fast Path: Constrained HTML + Tailwind Lens (0->1 & Round-Trip Edits)\n");
        md.push_str("You can author or edit components in familiar HTML + Tailwind and project deterministically to canonical `.pc`:\n");
        md.push_str("- **Create new `.pc` (Web / SwiftUI / Compose):** `dotwork import <file.tw.html> --out pc/components/foo.pc --target html|swiftui|compose --strict --visual --json` (or MCP `dotwork_html_lens` with `action: \"import\"`)\n");
        md.push_str("- **Edit existing `.pc` (preserves `@frame`, `style extends`, `transition`, child mounts):** `dotwork project <file.pc> --out foo.tw.html` -> edit HTML+Tailwind keeping `data-pc-id` & `<pc-node>` intact -> `dotwork apply <file.pc> --from foo.tw.html --strict --visual --json` (or MCP `dotwork_html_lens` with `action: \"project\"` / `\"apply\"`)\n");
        md.push_str("- **6 Lens Rules:** (1) Root `data-component=\"Name\"` + `data-variant-<group>=\"a | b\"`; (2) Variant prefixes `<group>-<arm>:` + `hover:`/`focus:`/`disabled:`/`dark:`; (3) Props `{prop ?? \"Default\"}`; (4) Slots `<slot name=\"x\">...</slot>`; (5) Use semantic token classes below (`bg-<color>`, `text-<color>`, `border-<color>`, `p-<space>`, `gap-<space>`, `rounded-<radius>`, `text-<font>`); (6) Pure declarative UI only (no `<script>`, `useState`, or `onClick`).\n");
        md.push_str("- **Theme Explorer:** `dotwork explore --visual` renders side-by-side design directions; `dotwork explore --apply obsidian|editorial|swiss|aurora|forest|latte` locks `tokens.pc` in one command.\n\n");
        md.push_str("### Web Target Notes (`target html`)\n");
        md.push_str("- Pass HTML/ARIA attrs as element args (`button closeBtn(type: \"button\", aria-label: \"Close\")`); always include `type: \"button\"`, `minHeight: 44px`, and `style variant focus { ... }` on interactive controls.\n\n");
        md.push_str("### Mixed-Media Custom Renderers (WebGL2 / WebGPU / DOM Wrappers)\n");
        md.push_str("Paperclip provides the bones (layout, slots, tokens, variants, SSR-safe React codegen); custom engines fill in unconstrained shaders, physics, or bespoke visuals:\n");
        md.push_str("- **1-Step Scaffold:** `dotwork new engine <name> --surface webgl2 --wrapper` (or MCP `dotwork_engine_scaffold`) — generates `schema.json` (`embedModes: [\"wrapper\"]`, `acceptsChildrenFrom: [\"html\"]`), pooled WebGL2 `engine.ts`, `scene.pc`, and `wrapper.pc`.\n");
        md.push_str("- **40-Line GLSL Wrapper (`defineShaderEngine`):** Export `defineShaderEngine({ schema, fragment, overlayFragment?, onFrame? })` from `@dotwork/engine-kit`. Auto-shares 1 WebGL2 context across 50+ instances (`SharedWebGl2Pool`) and auto-binds `uSize`, `uBleed`, `uDpr`, `uTime`, `uPointer`, `uVelocity`, `uState` (hover/press/focus/ripple), `uChildRects[0..7]`, and every `schema.json` arg/token as `u<Arg>`. Use `defineWebEngine({ surface: 'webgl2' | 'webgpu' | 'dom' | 'custom', layer: 'underlay' | 'overlay' | 'both' })` for Three.js, WebGPU, or hybrid DOM.\n");
        md.push_str("- **Wrap Real HTML in `.pc`:** `render fx.MySurface shell(accent: t.accent) { button trigger(type: \"button\") { slot children } }` compiles directly to SSR-safe `<DotworkSurface engine={...}>` with real accessible DOM in Layer 1 and `pointer-events: none` effects in Layers 0 & 2.\n");
        md.push_str("- **Verify Visually Headless & Graduate to Metal:** `dotwork verify <file.pc> --visual --json` bundles `engine.ts` via `oxc` into headless Chrome WebGL2 and flags shader compile errors, throws, blank/uniform canvases, and overlay pointer hijacks; `dotwork check --portable engines/<name>` audits native Apple Metal readiness.\n\n");
    }
    if targets_vec.iter().any(|t| t == "swiftui") {
        md.push_str("### SwiftUI Target Notes (`target swiftui`)\n");
        md.push_str("- Use native tags (`VStack`, `HStack`, `ZStack`, `Text`, `Button`, `Image`, `TextField`, `ScrollView`, `List`, `Spacer`), `minHeight: 44px` on interactive controls, `cornerShape: squircle`, `accessibilityLabel` on icon-only controls, and `textStyle` tokens.\n");
        md.push_str("- **Reserved prop names (do not use on `target swiftui` components):** `body`, `id`, `self`, `Self`, `Type`, `Protocol` (use `message`, `content`, or `itemId` instead).\n\n");
    }
    if targets_vec.iter().any(|t| t == "compose") {
        md.push_str("### Jetpack Compose Target Notes (`target compose`)\n");
        md.push_str("- Use native tags (`Column`, `Row`, `Box`, `Text`, `Button`, `TextField`, `Spacer`), `minHeight: 48px` on interactive controls, and `contentDescription` on icon controls.\n\n");
    }

    // 4. Compiler-generated Paperclip v2 Language Card (single source of truth).
    md.push_str("---\n\n");
    md.push_str(&render_language_card());

    let summary = AgentContextSummary {
        targets: targets_vec,
        custom_engines: custom_engine_ids,
        token_files,
        total_public_tokens,
        theme_variants: theme_variants_vec,
        public_styles: public_styles.into_iter().map(|(n, _)| n).collect(),
        public_types: public_types.into_iter().map(|(n, _)| n).collect(),
        public_components,
        lint_preset: preset_str.to_string(),
        locked_rules: req.lint_config.locked_rules.clone(),
    };

    AgentBriefing {
        markdown: md,
        summary,
    }
}

fn lint_preset_label(preset: LintPreset) -> &'static str {
    match preset {
        LintPreset::Off => "off",
        LintPreset::Relaxed => "relaxed",
        LintPreset::Recommended => "recommended",
        LintPreset::Strict => "strict",
    }
}

fn classify_token_bucket(name: &str, value: &Expr) -> &'static str {
    let lower = name.to_ascii_lowercase();
    if lower.contains("radius") || lower.contains("corner") {
        return "radius";
    }
    if lower.contains("font")
        || lower.contains("textsize")
        || lower.contains("titlesize")
        || lower.contains("bodysize")
        || lower.contains("lineheight")
        || lower.contains("leading")
    {
        return "typography";
    }
    if lower.contains("space")
        || lower.contains("gap")
        || lower.contains("pad")
        || (lower.starts_with('s') && lower.len() <= 3 && lower[1..].chars().all(|c| c.is_ascii_digit()))
    {
        return "spacing";
    }
    if lower.contains("shadow") || lower.contains("elev") {
        return "shadow";
    }
    if lower.contains("duration") || lower.contains("ease") || lower.contains("spring") || lower.contains("motion") {
        return "motion";
    }
    if matches!(infer_type_from_expr(value), InferredType::Color) {
        return "color";
    }
    match value {
        Expr::Measurement { .. } => "spacing",
        _ => "other",
    }
}

/// Thin Claude Code skill pointing at `.dotwork/AGENT.md`.
pub fn render_claude_skill_md() -> String {
    r#"---
name: paperclip
description: Author, scaffold, and verify Paperclip (`.pc`) multi-target UI files with zero cascade bugs and 100% token adherence. Activate whenever reading, creating, or editing `.pc` files or UI components in this repo.
---

# Paperclip UI Authoring

Read `.dotwork/AGENT.md` first for this workspace's live tokens, shared styles, components, active targets, and Paperclip v2 syntax card.

## Required Loop
1. Reuse existing tokens and components listed in `.dotwork/AGENT.md` (run `dotwork add <primitive>` or MCP `dotwork_kit` for standard accessible primitives).
2. After every `.pc` edit, run `dotwork verify --fix --json <file.pc>` (or call MCP `dotwork_verify` with `autoFix: true`) until `valid: true`.
3. Re-run `dotwork agent sync` after adding new public tokens or components so `.dotwork/AGENT.md` stays fresh.
"#
    .to_string()
}

/// Thin Cursor rule scoped to Paperclip UI files and host React/SwiftUI/Compose call-sites.
pub fn render_cursor_rule_mdc() -> String {
    r#"---
description: Paperclip (.pc) UI authoring rules, live workspace tokens, host integration, and instant verification loop
globs: ["**/*.pc", "**/*.tsx", "**/*.jsx", "**/*.swift", "**/*.kt"]
alwaysApply: false
---

Read `.dotwork/AGENT.md` before creating or editing `.pc` files or host UI components.
- Reuse workspace tokens and components listed in `.dotwork/AGENT.md` (or scaffold primitives via `dotwork add <primitive>` / MCP `dotwork_kit`).
- Import Paperclip components directly in React/Vite (`import { Name } from './file.pc'`) rather than hand-coding duplicate UI markup.
- Use bare portable states (`style variant hover|focus|press|disabled|open|dark|highContrast|reducedMotion`) and camelCase style keys inside `style { ... }`.
- Run `dotwork verify --fix --json <file.pc>` (or MCP `dotwork_verify` with `autoFix: true`) after every `.pc` edit until `valid: true`.
"#
    .to_string()
}

/// Fenced pointer block inserted non-destructively into `AGENTS.md`.
pub fn render_agents_md_block() -> String {
    format!(
        "{AGENTS_MD_START_MARKER}\n\
## Paperclip (`.pc`) UI Authoring\n\
- Read [`.dotwork/AGENT.md`](./.dotwork/AGENT.md) for the compiler-synced Paperclip v2 syntax card and this repo's live tokens, styles, components, and targets.\n\
- Scaffold strict-lint multi-target UI primitives with `dotwork add <primitive>` (`--list` to inspect) or MCP `dotwork_kit`.\n\
- Verify & auto-fix every `.pc` edit with `dotwork verify --fix --json <file.pc>` (or MCP `dotwork_verify` with `autoFix: true`).\n\
- Refresh `.dotwork/AGENT.md` after design-system changes with `dotwork agent sync`.\n\
{AGENTS_MD_END_MARKER}\n"
    )
}

/// Non-destructively merge the Paperclip pointer block into an existing `AGENTS.md` (byte-idempotent).
pub fn merge_agents_md(existing: Option<&str>) -> String {
    let block = render_agents_md_block();
    let Some(content) = existing else {
        return format!("# Agent Instructions\n\n{block}");
    };
    if let (Some(start), Some(end)) = (
        content.find(AGENTS_MD_START_MARKER),
        content.find(AGENTS_MD_END_MARKER),
    ) {
        if end >= start {
            let after_end = end + AGENTS_MD_END_MARKER.len();
            let after_nl = if content[after_end..].starts_with('\n') {
                after_end + 1
            } else {
                after_end
            };
            let mut out = String::with_capacity(content.len() + block.len());
            out.push_str(&content[..start]);
            out.push_str(&block);
            out.push_str(&content[after_nl..]);
            return out;
        }
    }
    let mut out = content.trim_end().to_string();
    if !out.is_empty() {
        out.push_str("\n\n");
    }
    out.push_str(&block);
    out
}

/// Non-destructively merge `"dotwork"` MCP server configuration into `.mcp.json`.
/// Fails cleanly if existing `.mcp.json` is malformed JSON (never truncating user config).
pub fn merge_mcp_json(existing: Option<&str>) -> Result<String, String> {
    let mut root: Value = match existing {
        Some(raw) if !raw.trim().is_empty() => serde_json::from_str(raw)
            .map_err(|e| format!("Refusing to overwrite malformed `.mcp.json`: {e}"))?,
        _ => json!({}),
    };
    let obj = root
        .as_object_mut()
        .ok_or_else(|| "Refusing to overwrite `.mcp.json`: top-level JSON must be an object.".to_string())?;
    let servers = obj
        .entry("mcpServers")
        .or_insert_with(|| json!({}))
        .as_object_mut()
        .ok_or_else(|| "Refusing to overwrite `.mcp.json`: `mcpServers` must be an object.".to_string())?;
    servers.insert(
        "dotwork".to_string(),
        json!({
            "command": "dotwork",
            "args": ["mcp", "--profile", "coding"]
        }),
    );
    let mut formatted = serde_json::to_string_pretty(&root).map_err(|e| e.to_string())?;
    formatted.push('\n');
    Ok(formatted)
}

const POST_EDIT_HOOK_MARKER: &str = "dotwork verify --fix --json";
const USER_PROMPT_HOOK_MARKER: &str = "dotwork-inbox-hook";

/// Non-destructively merge:
/// 1. A fast (~15ms) Claude Code `PostToolUse` hook into `.claude/settings.json` that parses
///    `$CLAUDE_TOOL_INPUT` safely as JSON and runs `dotwork verify --fix --json` on edited `.pc` files.
/// 2. A lightweight `UserPromptSubmit` hook that surfaces unread Studio pins/messages & runtime
///    errors from the active local `dotwork-serve` daemon (if running) on every user prompt turn.
pub fn merge_claude_settings_hook(existing: Option<&str>) -> Result<String, String> {
    let mut root: Value = match existing {
        Some(raw) if !raw.trim().is_empty() => serde_json::from_str(raw)
            .map_err(|e| format!("Refusing to overwrite malformed `.claude/settings.json`: {e}"))?,
        _ => json!({}),
    };
    let obj = root.as_object_mut().ok_or_else(|| {
        "Refusing to overwrite `.claude/settings.json`: top-level JSON must be an object."
            .to_string()
    })?;
    let hooks = obj
        .entry("hooks")
        .or_insert_with(|| json!({}))
        .as_object_mut()
        .ok_or_else(|| {
            "Refusing to overwrite `.claude/settings.json`: `hooks` must be an object.".to_string()
        })?;
    let post_tool = hooks
        .entry("PostToolUse")
        .or_insert_with(|| json!([]))
        .as_array_mut()
        .ok_or_else(|| {
            "Refusing to overwrite `.claude/settings.json`: `hooks.PostToolUse` must be an array."
                .to_string()
        })?;

    let already_installed = post_tool.iter().any(|entry| {
        entry
            .get("hooks")
            .and_then(Value::as_array)
            .is_some_and(|arr| {
                arr.iter().any(|h| {
                    h.get("command")
                        .and_then(Value::as_str)
                        .is_some_and(|cmd| cmd.contains(POST_EDIT_HOOK_MARKER))
                })
            })
    });

    if !already_installed {
        post_tool.push(json!({
            "matcher": "Edit|Write",
            "hooks": [
                {
                    "type": "command",
                    "command": "node -e 'try{const i=JSON.parse(process.env.CLAUDE_TOOL_INPUT||\"{}\");const f=i.file_path||i.path||\"\";if(typeof f===\"string\"&&f.endsWith(\".pc\")){require(\"node:child_process\").execFileSync(\"dotwork\",[\"verify\",\"--fix\",\"--json\",f],{stdio:\"inherit\"});}}catch(e){process.exitCode=e&&typeof e.status===\"number\"?e.status:0;}' # dotwork verify --fix --json"
                }
            ]
        }));
    }

    let prompt_submit = hooks
        .entry("UserPromptSubmit")
        .or_insert_with(|| json!([]))
        .as_array_mut()
        .ok_or_else(|| {
            "Refusing to overwrite `.claude/settings.json`: `hooks.UserPromptSubmit` must be an array."
                .to_string()
        })?;
    let prompt_hook_installed = prompt_submit.iter().any(|entry| {
        entry
            .get("hooks")
            .and_then(Value::as_array)
            .is_some_and(|arr| {
                arr.iter().any(|h| {
                    h.get("command")
                        .and_then(Value::as_str)
                        .is_some_and(|cmd| cmd.contains(USER_PROMPT_HOOK_MARKER))
                })
            })
    });
    if !prompt_hook_installed {
        prompt_submit.push(json!({
            "hooks": [
                {
                    "type": "command",
                    "command": "node -e 'const fs=require(\"node:fs\"),os=require(\"node:os\"),path=require(\"node:path\");const dir=path.join(os.homedir(),\".dotwork\",\"daemons\");if(!fs.existsSync(dir))process.exit(0);const cwd=fs.realpathSync(process.cwd());for(const f of fs.readdirSync(dir)){if(!f.endsWith(\".json\"))continue;try{const d=JSON.parse(fs.readFileSync(path.join(dir,f),\"utf8\"));if(!d.endpoint||!d.root||!cwd.startsWith(d.root))continue;const hdrs=d.token?{Authorization:\"Bearer \"+d.token}:{};fetch(d.endpoint+\"/api/dotwork/sessions\",{headers:hdrs,signal:AbortSignal.timeout(350)}).then(r=>r.ok?r.json():null).then(s=>{const list=(s&&s.sessions)||[];for(const x of list){if((x.unreadHumanThreads||0)>0||(x.runtimeErrorCount||0)>0){console.log(\"[Dotwork Live] session=\"+(x.sessionId||x.id)+\" unreadPins=\"+(x.unreadHumanThreads||0)+\" runtimeErrors=\"+(x.runtimeErrorCount||0)+\" — call dotwork_context / dotwork_reply\");}}}).catch(()=>{});break;}catch{}}' # dotwork-inbox-hook"
                }
            ]
        }));
    }

    let mut formatted = serde_json::to_string_pretty(&root).map_err(|e| e.to_string())?;
    formatted.push('\n');
    Ok(formatted)
}

/// Deterministic Zoom-0 entry for one `public component` in the live workspace AST map.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LiveComponentEntry {
    pub file: String,
    pub name: String,
    pub target: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub implements: Option<String>,
    pub props: Vec<String>,
    pub variants: Vec<String>,
    pub slots: Vec<String>,
    pub uses_components: Vec<String>,
    pub used_by: Vec<String>,
    /// Deterministic 16-hex FNV-1a checksum of this component's AST for Layer-B intent caching.
    pub content_hash: String,
}

/// Compact summary of a large declaration-only external component library (e.g. Prism UI's 461 parts)
/// so `dotwork_context` stays token-efficient while directing agents to `dotwork_inspect(path, focus)`.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExternalLibrarySummary {
    pub file: String,
    pub target: String,
    pub sources: Vec<String>,
    pub total_parts: usize,
    pub groups: BTreeMap<String, Vec<String>>,
}

/// Deterministic Zoom-0 Live Architect Map derived purely from workspace `.pc` ASTs (<5ms, zero drift).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LiveAstMap {
    pub workspace_hash: String,
    pub file_count: usize,
    pub token_files: Vec<String>,
    pub theme_variants: Vec<String>,
    pub tokens_by_role: BTreeMap<String, Vec<String>>,
    pub public_styles: Vec<String>,
    pub public_contracts: Vec<String>,
    pub components: Vec<LiveComponentEntry>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub external_libraries: Vec<ExternalLibrarySummary>,
    /// Ultra-compact Zoom-0 prompt summary (~1 line per component).
    pub compact_text: String,
}

fn fnv1a_hex(data: &str) -> String {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in data.as_bytes() {
        h ^= u64::from(*b);
        h = h.wrapping_mul(0x100000001b3);
    }
    format!("{h:016x}")
}

fn collect_slots_and_instances(
    el: &paperclip::ElementNode,
    slots: &mut BTreeSet<String>,
    instances: &mut BTreeSet<String>,
) {
    if el.tag.chars().next().is_some_and(|c| c.is_ascii_uppercase()) {
        if let Some(ref ns) = el.namespace {
            instances.insert(format!("{ns}.{}", el.tag));
        } else {
            instances.insert(el.tag.clone());
        }
    }
    for child in &el.children {
        match child {
            paperclip::ChildNode::Element(sub) => collect_slots_and_instances(sub, slots, instances),
            paperclip::ChildNode::Slot { name, children, .. } => {
                slots.insert(name.clone());
                for fb in children {
                    if let paperclip::ChildNode::Element(sub) = fb {
                        collect_slots_and_instances(sub, slots, instances);
                    }
                }
            }
            paperclip::ChildNode::Insert { children, .. } => {
                for sub_node in children {
                    if let paperclip::ChildNode::Element(sub) = sub_node {
                        collect_slots_and_instances(sub, slots, instances);
                    }
                }
            }
            paperclip::ChildNode::Text { .. } => {}
        }
    }
}

/// Deterministically synthesize a Zoom-0 Live Architect Map from workspace `.pc` files (<5ms).
pub fn synthesize_live_ast_map(files: &BTreeMap<String, String>) -> LiveAstMap {
    let mut ws_acc = String::new();
    let mut token_files = Vec::new();
    let mut theme_variants = BTreeSet::new();
    let mut tokens_by_role: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let mut public_styles = Vec::new();
    let mut public_contracts = Vec::new();
    let mut raw_components: Vec<LiveComponentEntry> = Vec::new();
    let mut external_libraries: Vec<ExternalLibrarySummary> = Vec::new();

    for (path, content) in files {
        ws_acc.push_str(path);
        ws_acc.push(':');
        ws_acc.push_str(&fnv1a_hex(content));
        ws_acc.push('\n');

        let Ok(doc) = parse_document(content, path) else {
            continue;
        };
        let eff_target = doc.effective_target().to_string();
        if doc.classify_kind() == PcFileKind::TokenFile {
            token_files.push(path.clone());
        }
        for v in &doc.variants {
            if v.is_public {
                theme_variants.insert(v.name.clone());
            }
        }
        fn collect_namespace_exports(
            path: &str,
            prefix: &str,
            ns: &paperclip::NamespaceDecl,
            theme_variants: &mut BTreeSet<String>,
            tokens_by_role: &mut BTreeMap<String, BTreeSet<String>>,
            public_styles: &mut Vec<String>,
            public_contracts: &mut Vec<String>,
        ) {
            if !ns.is_public {
                return;
            }
            let qual = if prefix.is_empty() {
                ns.name.clone()
            } else {
                format!("{prefix}.{}", ns.name)
            };
            for v in &ns.variants {
                theme_variants.insert(format!("{qual}.{}", v.name));
            }
            for tok in &ns.tokens {
                let role = classify_token_bucket(&tok.name, &tok.value);
                tokens_by_role
                    .entry(role.to_string())
                    .or_default()
                    .insert(format!("{qual}.{}", tok.name));
            }
            for st in &ns.styles {
                if let Some(ref name) = st.name {
                    public_styles.push(format!("{path}::{qual}.{name}"));
                }
            }
            for td in &ns.types {
                public_contracts.push(format!("{path}::{qual}.{}", td.name));
            }
            for child in &ns.namespaces {
                collect_namespace_exports(
                    path,
                    &qual,
                    child,
                    theme_variants,
                    tokens_by_role,
                    public_styles,
                    public_contracts,
                );
            }
        }

        for tok in &doc.tokens {
            if tok.is_public {
                let role = classify_token_bucket(&tok.name, &tok.value);
                tokens_by_role
                    .entry(role.to_string())
                    .or_default()
                    .insert(tok.name.clone());
            }
        }
        for ns in &doc.namespaces {
            collect_namespace_exports(
                path,
                "",
                ns,
                &mut theme_variants,
                &mut tokens_by_role,
                &mut public_styles,
                &mut public_contracts,
            );
        }
        for st in &doc.styles {
            if st.is_public {
                if let Some(ref name) = st.name {
                    public_styles.push(format!("{path}::{name}"));
                }
            }
        }
        for td in &doc.types {
            if td.is_public {
                public_contracts.push(format!("{path}::{}", td.name));
            }
        }
        let public_comps: Vec<&paperclip::ComponentDecl> =
            doc.components.iter().filter(|c| c.is_public).collect();
        let is_large_external_lib = public_comps.len() > 16
            && public_comps
                .iter()
                .all(|c| c.render.is_none() && !c.scripts.is_empty());

        if is_large_external_lib {
            let mut sources: BTreeSet<String> = BTreeSet::new();
            let mut groups: BTreeMap<String, Vec<String>> = BTreeMap::new();
            for comp in &public_comps {
                for sc in &comp.scripts {
                    for (k, v) in &sc.args {
                        if k == "src" {
                            if let Some(s) = v.as_str_like() {
                                sources.insert(s.to_string());
                            }
                        }
                    }
                }
                let grp = comp
                    .doc
                    .as_ref()
                    .and_then(|d| d.string_annotation("group"))
                    .unwrap_or_else(|| "general".to_string());
                groups.entry(grp).or_default().push(comp.name.clone());
            }
            for names in groups.values_mut() {
                names.sort();
            }
            external_libraries.push(ExternalLibrarySummary {
                file: path.clone(),
                target: eff_target.clone(),
                sources: sources.into_iter().collect(),
                total_parts: public_comps.len(),
                groups,
            });
            continue;
        }

        for comp in public_comps {
            let props: Vec<String> = comp.all_props().into_iter().map(|(_, p)| p.name.clone()).collect();
            let variants: Vec<String> = comp
                .variants
                .iter()
                .map(|v| match &v.kind {
                    VariantKind::Boolean { name, .. } => name.clone(),
                    VariantKind::Exclusive { group, states, .. } => {
                        format!("{group}={}", states.join("|"))
                    }
                })
                .collect();
            let mut slots = BTreeSet::new();
            let mut uses = BTreeSet::new();
            if let Some(ref root) = comp.render {
                collect_slots_and_instances(root, &mut slots, &mut uses);
            }
            for (_, p) in comp.all_props() {
                let is_slot = match p.type_expr.as_ref() {
                    Some(paperclip::TypeExpr::Primitive {
                        primitive: paperclip::PrimitiveType::Slot,
                    }) => true,
                    Some(paperclip::TypeExpr::Optional { inner }) => matches!(
                        inner.as_ref(),
                        paperclip::TypeExpr::Primitive {
                            primitive: paperclip::PrimitiveType::Slot
                        }
                    ),
                    _ => false,
                };
                if is_slot {
                    slots.insert(p.name.clone());
                }
            }
            let hash_seed = format!(
                "{path}::{}|{:?}|{:?}|{:?}|{:?}|{:?}",
                comp.name, comp.implements, props, variants, slots, uses
            );
            raw_components.push(LiveComponentEntry {
                file: path.clone(),
                name: comp.name.clone(),
                target: eff_target.clone(),
                implements: comp.implements.as_ref().map(|r| r.display()),
                props,
                variants,
                slots: slots.into_iter().collect(),
                uses_components: uses.into_iter().collect(),
                used_by: Vec::new(),
                content_hash: fnv1a_hex(&hash_seed),
            });
        }
    }

    // Populate reverse `used_by` edges across components.
    let all_names: Vec<String> = raw_components.iter().map(|c| c.name.clone()).collect();
    let mut reverse_edges: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for c in &raw_components {
        for used in &c.uses_components {
            let bare = used.rsplit('.').next().unwrap_or(used);
            if all_names.iter().any(|n| n == bare) {
                reverse_edges
                    .entry(bare.to_string())
                    .or_default()
                    .insert(c.name.clone());
            }
        }
    }
    for c in &mut raw_components {
        if let Some(callers) = reverse_edges.get(&c.name) {
            c.used_by = callers.iter().cloned().collect();
        }
    }

    let tokens_map: BTreeMap<String, Vec<String>> = tokens_by_role
        .into_iter()
        .map(|(k, v)| (k, v.into_iter().collect()))
        .collect();
    let theme_vec: Vec<String> = theme_variants.into_iter().collect();
    let workspace_hash = fnv1a_hex(&ws_acc);

    let mut compact = String::new();
    let _ = writeln!(
        compact,
        "# Live AST Map (hash={workspace_hash}, files={}, components={})",
        files.len(),
        raw_components.len()
    );
    if !theme_vec.is_empty() {
        let _ = writeln!(compact, "themes: {}", theme_vec.join(", "));
    }
    for (role, names) in &tokens_map {
        let _ = writeln!(compact, "tokens.{role}: {}", names.join(", "));
    }
    if !public_contracts.is_empty() {
        let _ = writeln!(compact, "contracts: {}", public_contracts.join(", "));
    }
    if !public_styles.is_empty() {
        let _ = writeln!(compact, "styles: {}", public_styles.join(", "));
    }
    for c in &raw_components {
        let imp = c
            .implements
            .as_deref()
            .map(|i| format!(" implements {i}"))
            .unwrap_or_default();
        let used_by = if c.used_by.is_empty() {
            String::new()
        } else {
            format!(" usedBy:[{}]", c.used_by.join(","))
        };
        let _ = writeln!(
            compact,
            "- {} ({}){imp} [{}] props:{{{}}} variants:[{}] slots:{{{}}}{used_by}",
            c.name,
            c.file,
            &c.content_hash[..8],
            c.props.join(","),
            c.variants.join(","),
            c.slots.join(","),
        );
    }

    for lib in &external_libraries {
        let group_brief: Vec<String> = lib
            .groups
            .iter()
            .map(|(g, names)| {
                let sample: Vec<&str> = names.iter().take(6).map(String::as_str).collect();
                let more = if names.len() > sample.len() {
                    format!(", +{}", names.len() - sample.len())
                } else {
                    String::new()
                };
                format!("{g}({}: {}{more})", names.len(), sample.join(","))
            })
            .collect();
        let _ = writeln!(
            compact,
            "externalLibrary: {} ({} parts from [{}], target={}) — {} | use dotwork_inspect(path: \"{}\", focus: \"<Component>\") for props/slots",
            lib.file,
            lib.total_parts,
            lib.sources.join(", "),
            lib.target,
            group_brief.join("; "),
            lib.file,
        );
    }

    LiveAstMap {
        workspace_hash,
        file_count: files.len(),
        token_files,
        theme_variants: theme_vec,
        tokens_by_role: tokens_map,
        public_styles,
        public_contracts,
        components: raw_components,
        external_libraries,
        compact_text: compact,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compresses_large_token_files_and_adapts_to_native_targets() {
        let mut big_tokens = String::from(
            "public token ground = #0b1020\npublic token text = #f8fafc\npublic token accent = #38bdf8\npublic token s4 = 16px\npublic variant dark\n",
        );
        for i in 0..200 {
            big_tokens.push_str(&format!(
                "token variant dark {{ ground: #{:06x} }}\n",
                i + 0x101010
            ));
        }

        let mut files = BTreeMap::new();
        files.insert("pc/tokens.pc".to_string(), big_tokens);
        files.insert(
            "pc/ios/app.pc".to_string(),
            "target swiftui\nimport \"../tokens.pc\" as t\npublic component Feed {\n  prop title: string = \"Hi\"\n  render VStack root { Text { text title } }\n}\n"
                .to_string(),
        );

        let briefing = synthesize_agent_briefing(&AgentContextRequest {
            project_name: Some("NativeDemo".to_string()),
            files,
            extra_schema_jsons: BTreeMap::new(),
            configured_targets: vec!["swiftui".to_string()],
            lint_config: LintConfig::default(),
        });

        assert_eq!(briefing.summary.total_public_tokens, 4);
        assert!(briefing.markdown.contains("SwiftUI Target Notes"));
        assert!(!briefing.markdown.contains("Jetpack Compose Target Notes"));
        // Compact even though input had 200 variant override blocks!
        assert!(briefing.markdown.len() < 9_500);
    }

    #[test]
    fn agents_md_mcp_json_and_claude_hook_mergers_are_non_destructive_and_idempotent() {
        let user_agents = "# Team Rules\n- Always run tests.\n";
        let once = merge_agents_md(Some(user_agents));
        let twice = merge_agents_md(Some(&once));
        assert_eq!(once, twice);
        assert!(once.contains("Always run tests."));
        assert!(once.contains(".dotwork/AGENT.md"));

        let existing_mcp = r#"{"mcpServers":{"other":{"command":"other-mcp"}}}"#;
        let mcp_once = merge_mcp_json(Some(existing_mcp)).expect("merge mcp");
        let mcp_twice = merge_mcp_json(Some(&mcp_once)).expect("merge mcp twice");
        assert_eq!(mcp_once, mcp_twice);
        assert!(mcp_once.contains("\"other\""));
        assert!(mcp_once.contains("\"dotwork\""));
        assert!(merge_mcp_json(Some("{broken json")).is_err());

        let hook_once = merge_claude_settings_hook(Some(r#"{"permissions":{"allow":[]}}"#)).unwrap();
        let hook_twice = merge_claude_settings_hook(Some(&hook_once)).unwrap();
        assert_eq!(hook_once, hook_twice);
        assert!(hook_once.contains("dotwork verify --fix --json"));
        assert!(hook_once.contains("UserPromptSubmit"));
        assert!(hook_once.contains("dotwork-inbox-hook"));
    }

    #[test]
    fn live_ast_map_compresses_large_declaration_only_external_libraries() {
        let mut ext_lib = String::from("target html\n");
        for i in 0..24 {
            let grp = if i < 12 { "actions" } else { "overlays" };
            ext_lib.push_str(&format!(
                "/** @group(\"{grp}\") */\npublic component Part{i} {{\n  script(src: \"@fourthplaces/prism-ui\", target: \"react\", name: \"Part{i}\")\n  prop label?: string\n  prop children?: slot\n}}\n"
            ));
        }
        let mut files = BTreeMap::new();
        files.insert("pc/prism.pc".to_string(), ext_lib);
        files.insert(
            "pc/screen.pc".to_string(),
            "target html\nimport \"./prism.pc\" as prism\npublic component Screen {\n  render div root { prism.Part0(label: \"Go\") }\n}\n".to_string(),
        );
        let map = synthesize_live_ast_map(&files);
        assert_eq!(map.components.len(), 1);
        assert_eq!(map.components[0].name, "Screen");
        assert_eq!(map.external_libraries.len(), 1);
        assert_eq!(map.external_libraries[0].total_parts, 24);
        assert_eq!(map.external_libraries[0].sources, vec!["@fourthplaces/prism-ui"]);
        assert!(map.compact_text.contains("externalLibrary: pc/prism.pc (24 parts"));
        assert!(map.compact_text.contains("dotwork_inspect"));
    }
}
