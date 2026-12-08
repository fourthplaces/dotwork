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
      flex-direction: column
      gap: 6px
      padding: 16px
      background: t.bgCard
      border-radius: t.radiusCard
      border: 1px solid t.borderSubtle
      flex: 1
    }}
    span metricLabel {{
      style {{
        color: t.accentPrimary
        font-size: 12px
        font-weight: 700
        text-transform: uppercase
        letter-spacing: 0.06em
      }}
      text label
    }}
    span metricValue {{
      style {{
        color: t.textPrimary
        font-size: 24px
        font-weight: 700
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
      flex-direction: column
      gap: 20px
      padding: 32px
      width: 100%
      min-height: 100%
      background: t.bgCanvas
      color: t.textPrimary
      font-family: system-ui, -apple-system, sans-serif
    }}
    div header {{
      style {{
        display: flex
        flex-direction: column
        gap: 6px
      }}
      h1 heading {{
        style {{ font-size: 32px; font-weight: 700; margin: 0 }}
        text title
      }}
      p subheading {{
        style {{ font-size: 14px; color: t.textSecondary; margin: 0 }}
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
}
