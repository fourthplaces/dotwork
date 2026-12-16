//! Single-source declarative app starter catalog for Paperclip / Dotwork projects.
//!
//! Pure, zero-I/O, zero-GPU generator consumed by both `dotwork-cli` (`dotwork new app|ios|android|web`)
//! and `dotwork-desktop` (Gallery 1-click native/web project creation) so starter templates and
//! target metadata never drift across frontends.

use serde::{Deserialize, Serialize};

/// Declarative descriptor for a first-party Paperclip app starter.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppStarterSpec {
    /// Canonical starter identifier (matches the Paperclip `target` id).
    pub id: &'static str,
    /// Accepted CLI/UI shorthand aliases (e.g. `"ios"`, `"android"`, `"web"`).
    pub aliases: &'static [&'static str],
    /// Paperclip `target` directive id written to `app.pc`.
    pub target_id: &'static str,
    /// Full human-readable label (e.g. `"iOS App (SwiftUI)"`).
    pub label: &'static str,
    /// Compact button label for Gallery toolbars (e.g. `"New iOS App"`).
    pub short_label: &'static str,
    /// One-sentence description of what gets scaffolded.
    pub description: &'static str,
    /// Short badge displayed on Gallery cards.
    pub category_badge: &'static str,
    /// Primary `.pc` entrypoint relative to the project root.
    pub entry_file: &'static str,
}

/// Owned serializable copy of [`AppStarterSpec`] for RPC/IPC payloads.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppStarterInfo {
    pub id: String,
    pub aliases: Vec<String>,
    pub target_id: String,
    pub label: String,
    pub short_label: String,
    pub description: String,
    pub category_badge: String,
    pub entry_file: String,
}

impl From<&AppStarterSpec> for AppStarterInfo {
    fn from(spec: &AppStarterSpec) -> Self {
        Self {
            id: spec.id.to_string(),
            aliases: spec.aliases.iter().map(|s| (*s).to_string()).collect(),
            target_id: spec.target_id.to_string(),
            label: spec.label.to_string(),
            short_label: spec.short_label.to_string(),
            description: spec.description.to_string(),
            category_badge: spec.category_badge.to_string(),
            entry_file: spec.entry_file.to_string(),
        }
    }
}

/// One generated relative file inside a scaffolded app project.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScaffoldFile {
    pub path: String,
    pub content: String,
}

/// Complete pure-data result of scaffolding an app starter.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScaffoldedApp {
    pub starter_id: String,
    pub target_id: String,
    pub slug: String,
    pub title: String,
    pub component_name: String,
    pub entry_file: String,
    pub files: Vec<ScaffoldFile>,
}

const APP_STARTERS: &[AppStarterSpec] = &[
    AppStarterSpec {
        id: "swiftui",
        aliases: &["ios", "apple", "macos"],
        target_id: "swiftui",
        label: "iOS App (SwiftUI)",
        short_label: "New iOS App",
        description: "Native SwiftUI (Swift 6) app with shared design tokens and live macOS preview.",
        category_badge: "SwiftUI",
        entry_file: "app.pc",
    },
    AppStarterSpec {
        id: "compose",
        aliases: &["android", "kotlin"],
        target_id: "compose",
        label: "Android App (Compose)",
        short_label: "New Android App",
        description: "Native Jetpack Compose (Kotlin) app with Material-dark tokens and live preview.",
        category_badge: "Compose",
        entry_file: "app.pc",
    },
    AppStarterSpec {
        id: "html",
        aliases: &["web", "react"],
        target_id: "html",
        label: "Web App (HTML / React)",
        short_label: "New Web App",
        description: "Responsive Paperclip HTML/CSS + React TSX app with shared design tokens.",
        category_badge: "HTML",
        entry_file: "app.pc",
    },
];

/// Return all registered first-party app starters in display order.
pub fn app_starters() -> &'static [AppStarterSpec] {
    APP_STARTERS
}

/// Look up an app starter by canonical `id` or any registered alias (case-insensitive).
pub fn find_app_starter(query: &str) -> Option<&'static AppStarterSpec> {
    let needle = query.trim().to_ascii_lowercase();
    if needle.is_empty() {
        return None;
    }
    APP_STARTERS.iter().find(|spec| {
        spec.id == needle || spec.aliases.iter().any(|alias| *alias == needle)
    })
}

/// Sanitize a raw user-provided app name into a kebab-case filesystem slug.
pub fn sanitize_slug(raw: &str) -> String {
    let mut out = String::new();
    let mut prev_dash = false;
    for ch in raw.trim().to_ascii_lowercase().chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch);
            prev_dash = false;
        } else if !prev_dash && !out.is_empty() {
            out.push('-');
            prev_dash = true;
        }
    }
    out.trim_matches('-').to_string()
}

/// Convert a kebab-case slug into a spaced Title Case label.
pub fn title_from_slug(slug: &str) -> String {
    slug.split('-')
        .filter(|part| !part.is_empty())
        .map(|part| {
            let mut chars = part.chars();
            match chars.next() {
                Some(first) => format!("{}{}", first.to_ascii_uppercase(), chars.as_str()),
                None => String::new(),
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// Derive a valid PascalCase Paperclip component identifier from an arbitrary title.
pub fn component_name_from_title(title: &str) -> String {
    let mut ident = String::new();
    for part in title
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|p| !p.is_empty())
    {
        let mut chars = part.chars();
        if let Some(first) = chars.next() {
            ident.push(first.to_ascii_uppercase());
            ident.push_str(chars.as_str());
        }
    }
    if ident.is_empty() {
        ident.push_str("Main");
    }
    if ident
        .chars()
        .next()
        .is_some_and(|c| !c.is_ascii_alphabetic())
    {
        ident.insert_str(0, "App");
    }
    if !ident.ends_with("Screen") && !ident.ends_with("View") && !ident.ends_with("App") {
        ident.push_str("Screen");
    }
    ident
}

fn escape_pc_string(raw: &str) -> String {
    raw.replace('\\', "\\\\").replace('"', "\\\"")
}

fn shared_tokens_pc() -> String {
    r#"target any

public token bgCanvas = #0b1020
public token bgCard = #141c31
public token bgCardAlt = #1c2742
public token borderSubtle = #263354
public token accentPrimary = #38bdf8
public token accentMint = #34d399
public token accentWarm = #fbbf24
public token textPrimary = #f8fafc
public token textSecondary = #94a3b8
public token radiusCard = 18px
public token radiusPill = 999px
public token spaceMd = 16px
"#
    .to_string()
}

fn swiftui_app_pc(title: &str, comp_name: &str) -> String {
    let escaped = escape_pc_string(title);
    format!(
        r#"target swiftui

import "./tokens.pc" as t

public component MetricTile {{
  prop icon = "sparkles"
  prop accent: color = #38bdf8
  prop label = "Status"
  prop value = "Live"

  render VStack {{
    style {{
      width: 100%
      padding: 14px
      gap: 8px
      background: t.bgCard
      borderRadius: t.radiusCard
      borderColor: t.borderSubtle
      borderWidth: 1px
    }}
    HStack {{
      style {{ gap: 8px }}
      Image(systemName: icon) {{
        style {{ color: accent; fontSize: 15px; fontWeight: 700 }}
      }}
      Text {{
        style {{ color: t.textSecondary; fontSize: 12px; fontWeight: 600 }}
        text label
      }}
      Spacer
    }}
    Text {{
      style {{ color: t.textPrimary; fontSize: 22px; fontWeight: 700 }}
      text value
    }}
  }}
}}

/** @frame(x: 0, y: 0, width: 393, height: 852) */
public component {comp_name} {{
  prop title = "{escaped}"
  prop subtitle = "Native SwiftUI · Designed live in Dotwork"

  render VStack {{
    style {{
      width: 100%
      height: 100%
      padding: 20px
      gap: 16px
      background: t.bgCanvas
    }}
    HStack {{
      style {{ width: 100%; gap: 10px }}
      VStack {{
        style {{ gap: 4px }}
        Text {{
          style {{ color: t.textPrimary; fontSize: 28px; fontWeight: 700 }}
          text title
        }}
        Text {{
          style {{ color: t.textSecondary; fontSize: 13px }}
          text subtitle
        }}
      }}
      Spacer
      Image(systemName: "apple.logo") {{
        style {{ color: t.accentPrimary; fontSize: 20px }}
      }}
    }}
    HStack {{
      style {{ width: 100%; gap: 12px }}
      MetricTile(icon: "bolt.fill", accent: t.accentPrimary, label: "Engine", value: "Swift 6")
      MetricTile(icon: "checkmark.seal.fill", accent: t.accentMint, label: "Preview", value: "60 fps")
    }}
    VStack {{
      style {{
        width: 100%
        padding: 18px
        gap: 10px
        background: t.bgCard
        borderRadius: t.radiusCard
        borderColor: t.borderSubtle
        borderWidth: 1px
      }}
      Text {{
        style {{ color: t.textPrimary; fontSize: 16px; fontWeight: 600 }}
        text "Ready to customize"
      }}
      Text {{
        style {{ color: t.textSecondary; fontSize: 13px }}
        text "Use the bottom canvas tools, right inspector, or Direct with AI to evolve this screen live."
      }}
    }}
    Spacer
  }}
}}
"#
    )
}

fn compose_app_pc(title: &str, comp_name: &str) -> String {
    let escaped = escape_pc_string(title);
    format!(
        r#"target compose

import "./tokens.pc" as t

public component MetricTile {{
  prop label = "Status"
  prop value = "Live"
  prop accent: color = #38bdf8

  render Column {{
    style {{
      padding: 16px
      gap: 6px
      background: t.bgCard
      borderRadius: t.radiusCard
    }}
    Text {{
      style {{ color: accent; fontSize: 12px; fontWeight: 700 }}
      text label
    }}
    Text {{
      style {{ color: t.textPrimary; fontSize: 22px; fontWeight: 700 }}
      text value
    }}
  }}
}}

/** @frame(x: 0, y: 0, width: 412, height: 915) */
public component {comp_name} {{
  prop title = "{escaped}"
  prop subtitle = "Jetpack Compose · Designed live in Dotwork"

  render Column {{
    style {{
      width: 100%
      height: 100%
      padding: 20px
      gap: 16px
      background: t.bgCanvas
    }}
    Column {{
      style {{ gap: 4px }}
      Text {{
        style {{ color: t.textPrimary; fontSize: 28px; fontWeight: 700 }}
        text title
      }}
      Text {{
        style {{ color: t.textSecondary; fontSize: 13px }}
        text subtitle
      }}
    }}
    Row {{
      style {{ width: 100%; gap: 12px }}
      MetricTile(label: "Target", value: "Compose", accent: t.accentPrimary)
      MetricTile(label: "Design", value: "Live", accent: t.accentMint)
    }}
    Column {{
      style {{
        width: 100%
        padding: 18px
        gap: 8px
        background: t.bgCard
        borderRadius: t.radiusCard
      }}
      Text {{
        style {{ color: t.textPrimary; fontSize: 16px; fontWeight: 600 }}
        text "Ready to customize"
      }}
      Text {{
        style {{ color: t.textSecondary; fontSize: 13px }}
        text "Use the canvas tools, right inspector, or Direct with AI to evolve this Android screen live."
      }}
    }}
  }}
}}
"#
    )
}

fn html_app_pc(title: &str, comp_name: &str) -> String {
    let escaped = escape_pc_string(title);
    format!(
        r#"target html

import "./tokens.pc" as t

public component MetricTile {{
  prop label: string = "Status"
  prop value: string = "Live"

  render div card {{
    style {{
      display: flex
      flexDirection: column
      gap: 6px
      padding: 16px
      background: t.bgCard
      borderRadius: t.radiusCard
      border: 1px solid t.borderSubtle
      flex: 1
    }}
    span metricLabel {{
      style {{
        color: t.accentPrimary
        fontSize: 12px
        fontWeight: 700
        textTransform: uppercase
        letterSpacing: 0.06em
      }}
      text label
    }}
    span metricValue {{
      style {{
        color: t.textPrimary
        fontSize: 24px
        fontWeight: 700
      }}
      text value
    }}
  }}
}}

/** @frame(x: 0, y: 0, width: 1280, height: 800) */
public component {comp_name} {{
  prop title: string = "{escaped}"
  prop subtitle: string = "Web App · Designed live in Dotwork"

  render div page {{
    style {{
      display: flex
      flexDirection: column
      gap: 20px
      padding: 32px
      width: 100%
      minHeight: 100%
      background: t.bgCanvas
      color: t.textPrimary
      fontFamily: system-ui, -apple-system, sans-serif
    }}
    div header {{
      style {{
        display: flex
        flexDirection: column
        gap: 6px
      }}
      h1 heading {{
        style {{ fontSize: 32px; fontWeight: 700; margin: 0 }}
        text title
      }}
      p subheading {{
        style {{ fontSize: 14px; color: t.textSecondary; margin: 0 }}
        text subtitle
      }}
    }}
    div metrics {{
      style {{
        display: flex
        gap: 16px
        width: 100%
      }}
      MetricTile(label: "Target", value: "HTML + React")
      MetricTile(label: "Tokens", value: "Shared .pc")
    }}
  }}
}}
"#
    )
}

fn dotwork_toml(spec: &AppStarterSpec, slug: &str) -> String {
    match spec.id {
        "swiftui" => format!(
            r#"[paperclip]
dirs = ["."]
tokens_entry = "tokens.pc"
token_prefix = "dw"

[[paperclip.targets]]
name = "{slug}-ios"
emit = ["swiftui"]
"#
        ),
        "compose" => format!(
            r#"[paperclip]
dirs = ["."]
tokens_entry = "tokens.pc"
token_prefix = "dw"

[[paperclip.targets]]
name = "{slug}-android"
emit = ["compose"]
"#
        ),
        _ => format!(
            r#"[paperclip]
dirs = ["."]
tokens_entry = "tokens.pc"
token_prefix = "dw"

[[paperclip.targets]]
name = "{slug}-web"
emit = ["react.tsx", "css", "react.d.ts"]
"#
        ),
    }
}

/// Generate all project files for a first-party app starter without touching the filesystem.
pub fn scaffold_app_files(
    starter_id_or_alias: &str,
    raw_app_name: &str,
) -> Result<ScaffoldedApp, String> {
    let spec = find_app_starter(starter_id_or_alias).ok_or_else(|| {
        let supported: Vec<&str> = APP_STARTERS.iter().map(|s| s.id).collect();
        format!(
            "Unknown app target `{starter_id_or_alias}` (supported: {}).",
            supported.join(", ")
        )
    })?;
    let slug = sanitize_slug(raw_app_name);
    if slug.is_empty() {
        return Err(format!("Invalid app name `{raw_app_name}`."));
    }
    let trimmed = raw_app_name.trim();
    let title = if trimmed.chars().any(|c| c.is_ascii_uppercase()) || trimmed.contains(' ') {
        trimmed.to_string()
    } else {
        title_from_slug(&slug)
    };
    let component_name = component_name_from_title(&title);

    let app_pc = match spec.id {
        "swiftui" => swiftui_app_pc(&title, &component_name),
        "compose" => compose_app_pc(&title, &component_name),
        "html" => html_app_pc(&title, &component_name),
        other => return Err(format!("Unsupported starter `{other}`.")),
    };

    let files = vec![
        ScaffoldFile {
            path: "dotwork.toml".to_string(),
            content: dotwork_toml(spec, &slug),
        },
        ScaffoldFile {
            path: "tokens.pc".to_string(),
            content: shared_tokens_pc(),
        },
        ScaffoldFile {
            path: spec.entry_file.to_string(),
            content: app_pc,
        },
    ];

    Ok(ScaffoldedApp {
        starter_id: spec.id.to_string(),
        target_id: spec.target_id.to_string(),
        slug,
        title,
        component_name,
        entry_file: spec.entry_file.to_string(),
        files,
    })
}

/// Pure input options for scaffolding a custom Dotwork rendering engine (`engines/<slug>/`).
#[derive(Debug, Clone, Default)]
pub struct CustomEngineScaffoldSpec<'a> {
    pub name: &'a str,
    pub label: Option<&'a str>,
    pub description: Option<&'a str>,
    pub surface: Option<&'a str>,
    pub wrapper: bool,
    pub bleed: Option<u32>,
}

/// Complete pure-data result of scaffolding a custom rendering engine (zero I/O).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScaffoldedCustomEngine {
    pub slug: String,
    pub target_id: String,
    pub label: String,
    pub surface: String,
    pub wrapper: bool,
    pub schema_json: String,
    pub engine_ts: String,
    pub scene_pc: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub wrapper_pc: Option<String>,
}

/// Single-source pure custom engine scaffolder shared by `dotwork-cli` (`dotwork new engine` /
/// offline MCP) and `dotwork-server` (live session MCP `dotwork_scaffold_engine`).
pub fn plan_custom_engine_scaffold(
    spec: &CustomEngineScaffoldSpec<'_>,
) -> Result<ScaffoldedCustomEngine, String> {
    let slug = sanitize_slug(spec.name);
    if slug.is_empty() {
        return Err(format!("invalid engine name `{}`", spec.name));
    }
    let label = spec
        .label
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| title_from_slug(&slug));
    let target_id = format!("custom/{slug}");
    let comp_name = component_name_from_title(&label);
    let surface = spec
        .surface
        .unwrap_or(if spec.wrapper { "webgl2" } else { "2d" });
    if !matches!(
        surface,
        "2d" | "webgl2" | "webgpu" | "dom" | "custom" | "portable-gpu"
    ) {
        return Err(format!(
            "unsupported --surface `{surface}` (expected 2d | webgl2 | webgpu | dom | custom | portable-gpu)"
        ));
    }
    let is_portable = surface == "portable-gpu";
    let bleed = spec.bleed.unwrap_or(if spec.wrapper { 12 } else { 0 });
    let embed_modes: Vec<&str> = if spec.wrapper {
        vec!["wrapper", "layer"]
    } else {
        vec!["layer"]
    };
    let primary_tag = if spec.wrapper { "Surface" } else { "Stage" };
    let description = spec
        .description
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| {
            if spec.wrapper {
                format!(
                    "Mixed-media {surface} wrapper renderer ({target_id}) around real interactive HTML children."
                )
            } else {
                format!("Custom Dotwork rendering engine ({target_id}).")
            }
        });

    let mut schema_obj = serde_json::json!({
        "id": target_id,
        "label": label,
        "description": description,
        "runtime": if is_portable { "portable-gpu" } else { "web-dom" },
        "mountable": true,
        "embedModes": embed_modes,
        "allowUnknownElements": false,
        "elements": [
            {
                "tag": primary_tag,
                "description": if spec.wrapper { "Mixed-media wrapper surface" } else { "Root canvas stage" },
                "allowedArgs": ["tint", "accent", "intensity", "radius"],
                "args": [
                    { "name": "tint", "type": "color", "default": "#101422", "doc": "Surface tint" },
                    { "name": "accent", "type": "color", "default": "#52ffd8", "doc": "Accent pigment" },
                    { "name": "intensity", "type": "number", "default": 0.75, "min": 0.0, "max": 2.0, "step": 0.05, "doc": "Effect intensity" },
                    { "name": "radius", "type": "number", "default": 14, "min": 0, "max": 48, "step": 1, "unit": "px", "doc": "Corner radius" }
                ],
                "strictArgs": false
            }
        ],
        "pipeline": {
            "supportsDoodleInput": true,
            "supportsMotionArrows": true,
            "supportsLayerSlicing": false,
            "supportsPrivateDrafts": true,
            "promptGuide": format!("Map rough canvas doodles and hand-drawn directional arrows onto valid `{target_id}` elements and args from this schema.json, then verify off-screen via `staging.verifyDraft` before publishing."),
            "styles": [
                {
                    "id": format!("{slug}-default"),
                    "label": format!("{label} Studio"),
                    "description": "Balanced signature palette and motion feel",
                    "recommended": true
                },
                {
                    "id": format!("{slug}-vivid"),
                    "label": format!("{label} Vivid"),
                    "description": "High-contrast saturated look with energetic motion"
                }
            ],
            "stages": [
                { "id": "read-doodle", "label": "Inspecting Canvas Doodle" },
                { "id": "synthesize", "label": "Synthesizing Scene", "hostCapability": "ai_json" },
                { "id": "verify", "label": "Verifying Custom Engine Schema Off-Screen", "hostCapability": "draft_staging", "private": true },
                { "id": "publish", "label": "Publishing Live Scene" }
            ]
        }
    });
    if let Some(map) = schema_obj.as_object_mut() {
        if !is_portable {
            map.insert("surface".to_string(), serde_json::json!(surface));
        }
        if bleed > 0 {
            map.insert("bleed".to_string(), serde_json::json!(bleed));
        }
        if spec.wrapper {
            map.insert("acceptsChildrenFrom".to_string(), serde_json::json!(["html"]));
        }
    }
    let schema_json = serde_json::to_string_pretty(&schema_obj).unwrap_or_else(|_| "{}".to_string());

    let engine_ts = match surface {
        "webgl2" => format!(
            r#"import {{ defineShaderEngine }} from '@dotwork/engine-kit';
import schema from './schema.json';

// Pooled 1-context WebGL2 shader engine: auto-binds uSize, uBleed, uDpr, uTime, uPointer,
// uState (hover, press, focus, ripple), uChildRects[0..7], and all schema.json args/tokens.
export const plugin = defineShaderEngine({{
  schema,
  bleed: {bleed},
  fragment: `#version 300 es
precision highp float;
in vec2 vUv;
out vec4 outColor;

uniform vec2 uSize;
uniform float uBleed;
uniform float uDpr;
uniform float uTime;
uniform float uIntensity;
uniform float uRadius;
uniform vec2 uPointer;
uniform vec4 uState;
uniform vec3 uTint;
uniform vec3 uAccent;

float sdRoundRect(vec2 p, vec2 b, float r) {{
  vec2 q = abs(p) - b + vec2(r);
  return min(max(q.x, q.y), 0.0) + length(max(q, 0.0)) - r;
}}

void main() {{
  vec2 px = vUv * uSize;
  vec2 inner = max(vec2(4.0), uSize - vec2(uBleed * 2.0));
  vec2 p = px - uSize * 0.5;
  float r = min(uRadius * uDpr, min(inner.x, inner.y) * 0.5);
  float d = sdRoundRect(p, inner * 0.5, r);
  float body = 1.0 - smoothstep(-1.0, 1.0, d);
  float rim = exp(-abs(d) * 0.35) * (0.45 + 0.55 * uState.x) * uIntensity;
  float ptr = exp(-length(px - (vec2(uBleed) + uPointer * inner)) / max(36.0, length(inner) * 0.35));
  vec3 col = mix(uTint, uAccent, 0.16 + 0.35 * ptr * (0.3 + 0.7 * uState.x)) * body + uAccent * rim;
  float alpha = clamp(body * 0.9 + rim * 0.7, 0.0, 1.0);
  outColor = vec4(col * alpha, alpha);
}}`,
}});

export default plugin;
"#
        ),
        "webgpu" => format!(
            r#"import {{ defineWebEngine }} from '@dotwork/engine-kit';
import schema from './schema.json';

export const plugin = defineWebEngine({{
  schema,
  surface: 'webgpu',
  bleed: {bleed},
  render({{ gpu, ui, width, height }}) {{
    if (!gpu || width <= 0 || height <= 0) return;
    // WebGPU device, configured canvas context, and preferred format are ready in `gpu`.
    void ui;
  }},
}});

export default plugin;
"#
        ),
        "dom" | "custom" => format!(
            r#"import {{ defineWebEngine }} from '@dotwork/engine-kit';
import schema from './schema.json';

export const plugin = defineWebEngine({{
  schema,
  surface: '{surface}',
  bleed: {bleed},
  animate: false,
  render({{ underlayEl, ui, scene }}) {{
    if (!underlayEl) return;
    const accent = String(ui.tokens.accent ?? scene.params.accent ?? '#52ffd8');
    const tint = String(ui.tokens.tint ?? scene.params.tint ?? '#101422');
    const glow = ui.interaction.hovered ? 0.38 : 0.18;
    underlayEl.style.borderRadius = '14px';
    underlayEl.style.background = `radial-gradient(circle at ${{Math.round(ui.pointer.nx * 100)}}% ${{Math.round(ui.pointer.ny * 100)}}%, ${{accent}}, ${{tint}} 72%)`;
    underlayEl.style.opacity = String(0.75 + glow * 0.5);
  }},
}});

export default plugin;
"#
        ),
        _ => r#"import { defineWebEngine } from '@dotwork/engine-kit';
import schema from './schema.json';

interface EngineState {
  phase: number;
}

export const plugin = defineWebEngine<EngineState>({
  schema,
  init() {
    return { phase: 0 };
  },
  render({ ctx2d, width, height, dt, scene, state }) {
    if (!ctx2d) return;
    const stage = scene.firstTag('Stage') ?? scene.firstTag('Surface');
    const tint = typeof stage?.args.tint === 'string' ? stage.args.tint : '#101422';
    const accent = typeof stage?.args.accent === 'string' ? stage.args.accent : '#52ffd8';
    const intensity = typeof stage?.args.intensity === 'number' ? stage.args.intensity : 0.75;
    state.phase += dt * Math.max(0.2, intensity);
    ctx2d.fillStyle = tint;
    ctx2d.fillRect(0, 0, width, height);
    const cx = width * (0.5 + Math.cos(state.phase) * 0.18);
    const cy = height * (0.5 + Math.sin(state.phase * 1.3) * 0.18);
    const r = Math.min(width, height) * 0.24;
    const grad = ctx2d.createRadialGradient(cx, cy, r * 0.1, cx, cy, r);
    grad.addColorStop(0, accent);
    grad.addColorStop(1, 'rgba(0,0,0,0)');
    ctx2d.fillStyle = grad;
    ctx2d.beginPath();
    ctx2d.arc(cx, cy, r, 0, Math.PI * 2);
    ctx2d.fill();
  },
  snapshot(state) {
    return { phase: state.phase };
  },
  restore(saved, state) {
    if (saved && typeof saved === 'object' && typeof (saved as { phase?: unknown }).phase === 'number') {
      state.phase = (saved as { phase: number }).phase;
    }
  },
});

export default plugin;
"#
        .to_string(),
    };

    let scene_pc = if spec.wrapper {
        format!(
            "target {target_id}\n\npublic component {comp_name}Surface {{\n  prop tint: color = #101422\n  prop accent: color = #52ffd8\n  prop intensity: number = 0.75 {{ range: 0..2, step: 0.05 }}\n  prop radius: number = 14 {{ range: 0..48, step: 1 }}\n  render {primary_tag}(tint: tint, accent: accent, intensity: intensity, radius: radius)\n}}\n"
        )
    } else {
        format!(
            "target {target_id}\n\npublic component {comp_name}Scene {{\n  render {primary_tag} root(tint: \"#101422\", accent: \"#52ffd8\", intensity: 0.75)\n}}\n"
        )
    };

    let wrapper_pc = if spec.wrapper {
        let escaped_label = escape_pc_string(&label);
        Some(format!(
            "target html\n\nimport \"./scene.pc\" as fx\n\n/**\n * Mixed-media wrapper demo for `{target_id}`.\n * @frame(x: 40, y: 40, width: 260, height: 64)\n */\npublic component {comp_name}Button {{\n  prop label: string = \"{escaped_label}\"\n  prop intensity: number = 0.85\n\n  render fx.{comp_name}Surface shell(intensity: intensity, radius: 14) {{\n    style {{\n      display: inline-flex\n      borderRadius: 14px\n    }}\n    button trigger(type: \"button\") {{\n      style {{\n        appearance: none\n        background: transparent\n        border: none\n        color: #f8fafc\n        padding: 12px 24px\n        minHeight: 44px\n        fontSize: 15px\n        fontWeight: 600\n        cursor: pointer\n      }}\n      slot children {{\n        text label\n      }}\n    }}\n  }}\n}}\n"
        ))
    } else {
        None
    };

    Ok(ScaffoldedCustomEngine {
        slug,
        target_id,
        label,
        surface: surface.to_string(),
        wrapper: spec.wrapper,
        schema_json,
        engine_ts,
        scene_pc,
        wrapper_pc,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse_and_check_scaffold(app: &ScaffoldedApp) -> paperclip::PcGraph {
        let mut loader = paperclip::MemoryFileLoader::default();
        for f in &app.files {
            if f.path.ends_with(".pc") {
                loader = loader.with_file(&f.path, &f.content);
            }
        }
        let graph = paperclip::PcGraph::load(&app.entry_file, &loader)
            .unwrap_or_else(|e| panic!("starter `{}` failed to load graph: {e}", app.starter_id));
        let mut reg = crate::dotwork_schema_registry();
        reg.register(paperclip_html::html_target_schema());
        reg.register(paperclip_native::swiftui_schema());
        reg.register(paperclip_native::compose_schema());
        let diags = paperclip::validate_graph(&graph, &reg);
        let errors: Vec<_> = diags
            .iter()
            .filter(|d| d.severity == paperclip::DiagnosticSeverity::Error)
            .collect();
        assert!(
            errors.is_empty(),
            "starter `{}` failed validation: {errors:?}",
            app.starter_id
        );
        graph
    }

    #[test]
    fn resolves_canonical_ids_and_aliases() {
        assert_eq!(find_app_starter("swiftui").map(|s| s.id), Some("swiftui"));
        assert_eq!(find_app_starter("ios").map(|s| s.id), Some("swiftui"));
        assert_eq!(find_app_starter("ANDROID").map(|s| s.id), Some("compose"));
        assert_eq!(find_app_starter("web").map(|s| s.id), Some("html"));
        assert_eq!(find_app_starter("react").map(|s| s.id), Some("html"));
        assert!(find_app_starter("unknown").is_none());
    }

    #[test]
    fn sanitizes_slug_and_component_identifiers() {
        assert_eq!(sanitize_slug("Skyline Weather!"), "skyline-weather");
        assert_eq!(title_from_slug("skyline-weather"), "Skyline Weather");
        assert_eq!(component_name_from_title("Skyline Weather"), "SkylineWeatherScreen");
        assert_eq!(component_name_from_title("123 Go"), "App123GoScreen");
        assert_eq!(component_name_from_title("Pulse View"), "PulseView");
    }

    #[test]
    fn swiftui_starter_parses_checks_and_compiles_to_swift6() {
        let app = scaffold_app_files("ios", "Skyline Weather").expect("scaffold ios");
        assert_eq!(app.target_id, "swiftui");
        assert_eq!(app.slug, "skyline-weather");
        let graph = parse_and_check_scaffold(&app);
        let swift = paperclip_native::compile_swiftui(&graph).expect("compile swiftui");
        assert!(
            swift.swift.contains("struct SkylineWeatherScreen: View"),
            "missing compiled SwiftUI view: {}",
            swift.swift
        );
    }

    #[test]
    fn compose_starter_parses_checks_and_compiles_to_kotlin() {
        let app = scaffold_app_files("android", "Pulse Tracker").expect("scaffold android");
        assert_eq!(app.target_id, "compose");
        let graph = parse_and_check_scaffold(&app);
        let kotlin = paperclip_native::compile_compose(&graph).expect("compile compose");
        assert!(
            kotlin.kotlin.contains("@Composable") && kotlin.kotlin.contains("fun PulseTrackerScreen"),
            "missing compiled Compose screen: {}",
            kotlin.kotlin
        );
    }

    #[test]
    fn html_starter_parses_checks_and_lowers_to_html_css() {
        let app = scaffold_app_files("web", "Launch Pad").expect("scaffold web");
        assert_eq!(app.target_id, "html");
        let graph = parse_and_check_scaffold(&app);
        let lowered = paperclip_html::lower_html_css(&graph).expect("lower html");
        assert!(
            lowered
                .components
                .iter()
                .any(|c| c.name == "LaunchPadScreen"),
            "missing lowered HTML component"
        );
    }

    #[test]
    fn custom_engine_scaffold_sanitizes_punctuation_labels_and_parses_wrapper_pc() {
        let plan = plan_custom_engine_scaffold(&CustomEngineScaffoldSpec {
            name: "3d-glass",
            label: Some("3D-Glass! FX"),
            description: None,
            surface: Some("webgl2"),
            wrapper: true,
            bleed: Some(12),
        })
        .expect("plan custom engine");
        assert_eq!(plan.slug, "3d-glass");
        assert_eq!(plan.target_id, "custom/3d-glass");
        paperclip::parse_document(&plan.scene_pc, "scene.pc").expect("scene.pc must parse cleanly");
        let wrapper_pc = plan.wrapper_pc.as_deref().expect("wrapper.pc generated");
        paperclip::parse_document(wrapper_pc, "wrapper.pc").expect("wrapper.pc must parse cleanly");
    }
}
