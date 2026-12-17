//! Isolated `Surface::Web` HTML shell renderer for `GET /api/dotwork/sessions/{id}/surface/{*entry}`.
//!
//! Contains ZERO inline JavaScript engine/bridge shims — embeds only declarative JSON bootstrap
//! data (`<script id="dw-surface-boot" type="application/json">`) and loads the single-source
//! compiled TypeScript runtime from `/api/dotwork/surface-runtime.js`.

use paperclip_html::{HtmlCssOutput, HtmlNode};
use serde_json::{json, Value};

/// Single-source bundled surface runtime compiled from `libs/code-runtime/src/surfaceRuntime.ts`.
pub const SURFACE_RUNTIME_JS: &str = include_str!("../assets/surface-runtime.js");

fn escape_html(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

fn escape_script_json(val: &Value) -> String {
    serde_json::to_string(val)
        .unwrap_or_else(|_| "null".to_string())
        .replace('<', "\\u003c")
        .replace('\u{2028}', "\\u2028")
        .replace('\u{2029}', "\\u2029")
}

fn sanitize_inline_css(css: &str) -> String {
    // Neutralize any `</style` (case-insensitive) breakout sequence inside `<style>`.
    let mut out = String::with_capacity(css.len());
    let bytes = css.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'<'
            && i + 7 <= bytes.len()
            && bytes[i + 1] == b'/'
            && bytes[i + 2..i + 7].eq_ignore_ascii_case(b"style")
        {
            out.push_str("<\\/");
            i += 2;
        } else {
            let ch = css[i..].chars().next().unwrap();
            out.push(ch);
            i += ch.len_utf8();
        }
    }
    out
}

fn is_safe_tag(tag: &str) -> bool {
    let mut chars = tag.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    if !first.is_ascii_alphabetic() {
        return false;
    }
    if !chars.all(|c| c.is_ascii_alphanumeric() || c == '-') {
        return false;
    }
    !matches!(
        tag.to_ascii_lowercase().as_str(),
        "script" | "iframe" | "object" | "embed" | "base" | "meta" | "link" | "style" | "template"
    )
}

fn is_safe_attr_name(name: &str) -> bool {
    if name.is_empty() {
        return false;
    }
    let lower = name.to_ascii_lowercase();
    if lower.starts_with("on") || lower == "srcdoc" {
        return false;
    }
    name.chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | ':'))
}

fn is_safe_attr_value(name: &str, value: &str) -> bool {
    let lower_name = name.to_ascii_lowercase();
    if matches!(
        lower_name.as_str(),
        "href" | "src" | "action" | "formaction" | "xlink:href" | "poster"
    ) {
        let trimmed: String = value
            .chars()
            .filter(|c| !c.is_ascii_control() && !c.is_whitespace())
            .collect();
        let lower_val = trimmed.to_ascii_lowercase();
        if lower_val.starts_with("javascript:")
            || lower_val.starts_with("vbscript:")
            || lower_val.starts_with("data:text/html")
        {
            return false;
        }
    }
    true
}

fn is_safe_stylesheet_href(href: &str) -> bool {
    let trimmed = href.trim();
    trimmed.starts_with("https://")
        || trimmed.starts_with("http://")
        || (trimmed.starts_with('/') && !trimmed.starts_with("//"))
}

fn is_safe_relative_script_src(src: &str) -> bool {
    let clean = src.trim().trim_start_matches("./").trim_start_matches("code/");
    if clean.is_empty()
        || clean.starts_with('/')
        || clean.starts_with("http://")
        || clean.starts_with("https://")
        || clean.contains('\\')
    {
        return false;
    }
    clean
        .split('/')
        .all(|seg| !seg.is_empty() && seg != "." && seg != "..")
}

fn is_void_tag(tag: &str) -> bool {
    matches!(
        tag,
        "area"
            | "base"
            | "br"
            | "col"
            | "embed"
            | "hr"
            | "img"
            | "input"
            | "link"
            | "meta"
            | "param"
            | "source"
            | "track"
            | "wbr"
    )
}

fn render_html_node_safe(out: &mut String, node: &HtmlNode) {
    match node {
        HtmlNode::Element {
            tag,
            class_name,
            attrs,
            children,
            source_id,
            virt_id,
            ..
        } => {
            let safe_tag = if is_safe_tag(tag) { tag.as_str() } else { "div" };
            out.push('<');
            out.push_str(safe_tag);
            if !class_name.is_empty() {
                out.push_str(&format!(" class=\"{}\"", escape_html(class_name)));
            }
            let effective_virt = if virt_id.is_empty() { source_id } else { virt_id };
            if !effective_virt.is_empty() {
                out.push_str(&format!(" data-pc-virt-id=\"{}\"", escape_html(effective_virt)));
            }
            if !source_id.is_empty() {
                out.push_str(&format!(" data-pc-source-id=\"{}\"", escape_html(source_id)));
                out.push_str(&format!(" data-pc-id=\"{}\"", escape_html(source_id)));
            }
            for (k, v) in attrs {
                if is_safe_attr_name(k) && is_safe_attr_value(k, v) {
                    out.push_str(&format!(" {k}=\"{}\"", escape_html(v)));
                }
            }
            out.push('>');
            for ch in children {
                render_html_node_safe(out, ch);
            }
            if !(children.is_empty() && is_void_tag(safe_tag)) {
                out.push_str(&format!("</{safe_tag}>"));
            }
        }
        HtmlNode::Text {
            value,
            class_name,
            source_id,
            virt_id,
            ..
        } => {
            let effective_virt = if virt_id.is_empty() { source_id } else { virt_id };
            if let Some(cls) = class_name {
                out.push_str(&format!(
                    "<span class=\"{}\" data-pc-virt-id=\"{}\" data-pc-source-id=\"{}\" data-pc-id=\"{}\">{}</span>",
                    escape_html(cls),
                    escape_html(effective_virt),
                    escape_html(source_id),
                    escape_html(source_id),
                    escape_html(value),
                ));
            } else {
                out.push_str(&escape_html(value));
            }
        }
        HtmlNode::SlotStart {
            name,
            source_id,
            virt_id,
            ..
        } => {
            let sid = source_id.as_deref().unwrap_or("");
            out.push_str(&format!(
                "<span data-pc-slot=\"{}\" data-pc-virt-id=\"{}\" data-pc-source-id=\"{}\">",
                escape_html(name),
                escape_html(virt_id),
                escape_html(sid),
            ));
        }
        HtmlNode::SlotEnd { .. } => {
            out.push_str("</span>");
        }
        HtmlNode::MountedTarget {
            target,
            component_name,
            source_file,
            source_id,
            virt_id,
            class_name,
            children,
            ..
        } => {
            let effective_virt = if virt_id.is_empty() { source_id } else { virt_id };
            if children.is_empty() {
                out.push_str(&format!(
                    "<div class=\"{}\" data-pc-mount=\"{}\" data-pc-target=\"{}\" data-pc-source-file=\"{}\" data-pc-virt-id=\"{}\" data-pc-source-id=\"{}\" data-pc-id=\"{}\"></div>",
                    escape_html(class_name),
                    escape_html(component_name),
                    escape_html(target),
                    escape_html(source_file),
                    escape_html(effective_virt),
                    escape_html(source_id),
                    escape_html(source_id),
                ));
            } else {
                out.push_str(&format!(
                    "<div class=\"{}\" data-dw-wrapper=\"true\" data-pc-mount=\"{}\" data-pc-target=\"{}\" data-pc-source-file=\"{}\" data-pc-virt-id=\"{}\" data-pc-source-id=\"{}\" data-pc-id=\"{}\" style=\"position:relative\"><div data-dw-layer=\"content\" style=\"position:relative;z-index:1\">",
                    escape_html(class_name),
                    escape_html(component_name),
                    escape_html(target),
                    escape_html(source_file),
                    escape_html(effective_virt),
                    escape_html(source_id),
                    escape_html(source_id),
                ));
                for ch in children {
                    render_html_node_safe(out, ch);
                }
                out.push_str("</div></div>");
            }
        }
    }
}

/// Optional query parameters bound into the surface bootstrap config.
#[derive(Debug, Clone, Default)]
pub struct SurfaceRenderOptions<'a> {
    pub initial_mode: Option<&'a str>,
    pub parent_origin: Option<&'a str>,
    pub bridge_token: Option<&'a str>,
    pub engine_entries: std::collections::BTreeMap<String, String>,
}

/// Render an XSS-hardened, isolated `Surface::Web` HTML shell for any compiled `.pc` entry.
pub fn render_surface_html(
    session_id: &str,
    entry_path: &str,
    compiled: &Value,
    engine_entry_path: Option<&str>,
    opts: &SurfaceRenderOptions<'_>,
) -> String {
    let target_id = compiled
        .get("targetId")
        .and_then(Value::as_str)
        .unwrap_or("html");
    let explicit_mode = match opts.initial_mode {
        Some("design") => Some("design"),
        Some("preview") => Some("preview"),
        _ => None,
    };

    let mut head_links = String::new();
    let mut inline_css = String::new();
    let mut body_html = String::new();
    let mut scripts_meta: Vec<Value> = Vec::new();

    if target_id == "html" {
        let payload = compiled.get("payload").cloned().unwrap_or(Value::Null);
        if let Ok(out) = serde_json::from_value::<HtmlCssOutput>(payload) {
            let rendered_css = paperclip_html::render_output_css(&out);
            for font in &out.fonts {
                if let Some(ref href) = font.stylesheet {
                    if is_safe_stylesheet_href(href) {
                        head_links.push_str(&format!(
                            "  <link rel=\"stylesheet\" href=\"{}\" />\n",
                            escape_html(href)
                        ));
                    }
                }
                if let Some(ref rule) = font.css_rule {
                    if !rendered_css.contains(rule.as_str()) {
                        inline_css.push_str(&sanitize_inline_css(rule));
                        inline_css.push('\n');
                    }
                }
            }
            for gs in &out.global_styles {
                if paperclip::is_external_or_data_url(gs) {
                    if is_safe_stylesheet_href(gs) {
                        head_links.push_str(&format!(
                            "  <link rel=\"stylesheet\" href=\"{}\" />\n",
                            escape_html(gs)
                        ));
                    }
                } else {
                    inline_css.push_str(&sanitize_inline_css(gs));
                    inline_css.push('\n');
                }
            }
            inline_css.push_str(&sanitize_inline_css(&rendered_css));

            if out.frames.is_empty() {
                for comp in &out.components {
                    body_html.push_str(&format!(
                        "<div data-pc-component=\"{}\">",
                        escape_html(&comp.name)
                    ));
                    render_html_node_safe(&mut body_html, &comp.root);
                    body_html.push_str("</div>");
                }
            } else {
                for (_, node) in &out.frames {
                    render_html_node_safe(&mut body_html, node);
                }
            }

            for comp in &out.components {
                for s in &comp.scripts {
                    if (s.target.is_empty() || s.target == "web")
                        && is_safe_relative_script_src(&s.src)
                    {
                        scripts_meta.push(json!({
                            "component": comp.name,
                            "src": s.src,
                            "name": s.name,
                        }));
                    }
                }
            }
        }
    }

    let bootstrap = json!({
        "sessionId": session_id,
        "entryPath": entry_path,
        "targetId": target_id,
        "initialMode": explicit_mode,
        "engineEntryPath": engine_entry_path,
        "engineEntries": opts.engine_entries,
        "mountedArtifacts": compiled.get("mountedArtifacts").cloned().unwrap_or(Value::Null),
        "initialPayload": if target_id == "html" { Value::Null } else { compiled.get("payload").cloned().unwrap_or(Value::Null) },
        "scripts": scripts_meta,
        "parentOrigin": opts.parent_origin,
        "bridgeToken": opts.bridge_token,
    });
    let bootstrap_json = escape_script_json(&bootstrap);
    let root_style = if target_id == "html" {
        "width: 100%; min-height: 100%; box-sizing: border-box;"
    } else {
        "position: relative; width: 100%; height: 100%;"
    };

    format!(
        r#"<!doctype html>
<html lang="en">
<head>
  <meta charset="utf-8" />
  <meta name="viewport" content="width=device-width, initial-scale=1" />
  <title>Dotwork Surface — {title}</title>
{head_links}  <style>
    html, body {{ margin: 0; padding: 0; width: 100%; height: 100%; background: transparent; color: #f5f5f7; font-family: system-ui, -apple-system, sans-serif; }}
    #dw-surface-root {{ {root_style} }}
    #dw-surface-root canvas {{ width: 100%; height: 100%; display: block; }}
    #dw-standalone-hud {{ position: fixed; bottom: 14px; right: 14px; z-index: 50; display: none; align-items: center; gap: 6px; padding: 5px 8px 5px 12px; border-radius: 999px; background: rgba(12, 16, 28, 0.88); border: 1px solid rgba(255,255,255,0.16); backdrop-filter: blur(8px); font-size: 12px; color: #f5f5f7; }}
    #dw-standalone-hud button {{ appearance: none; border: 1px solid rgba(255,255,255,0.18); background: rgba(255,255,255,0.08); color: #fff; border-radius: 999px; padding: 3px 10px; cursor: pointer; font-size: 12px; }}
    #dw-standalone-hud button:hover {{ background: rgba(255,255,255,0.18); }}
    #dw-surface-error {{ position: fixed; inset: 16px; display: none; padding: 16px; border-radius: 12px; background: rgba(28, 12, 16, 0.94); border: 1px solid #ff5c7a; color: #ffd7df; font-family: ui-monospace, monospace; font-size: 13px; white-space: pre-wrap; overflow: auto; z-index: 60; }}
  </style>
  <style id="dw-surface-pc-css">{inline_css}</style>
</head>
<body>
  <div id="dw-surface-root">{body_html}</div>
  <div id="dw-standalone-hud">
    <span id="dw-hud-badge">Surface</span>
    <button id="dw-hud-mode" type="button">Design</button>
    <button id="dw-hud-reset" type="button">Reset</button>
  </div>
  <pre id="dw-surface-error"></pre>
  <script id="dw-surface-boot" type="application/json">{bootstrap_json}</script>
  <script type="module" src="/api/dotwork/surface-runtime.js"></script>
</body>
</html>
"#,
        title = escape_html(entry_path),
        head_links = head_links,
        root_style = root_style,
        inline_css = inline_css,
        body_html = body_html,
        bootstrap_json = bootstrap_json,
    )
}

/// Render a clean HTML diagnostic page when a `.pc` entry fails to compile (never raw JSON in an iframe).
pub fn render_surface_error_html(entry_path: &str, error_message: &str) -> String {
    format!(
        r#"<!doctype html>
<html lang="en">
<head>
  <meta charset="utf-8" />
  <title>Dotwork Surface Error — {title}</title>
  <style>
    body {{ margin: 0; padding: 24px; background: #120d11; color: #ffd7df; font-family: ui-monospace, SFMono-Regular, Menlo, monospace; font-size: 13px; }}
    .card {{ max-width: 720px; border-radius: 12px; padding: 16px 20px; background: rgba(42, 16, 22, 0.9); border: 1px solid #ff5c7a; white-space: pre-wrap; }}
    h1 {{ margin: 0 0 8px; font-size: 14px; color: #ff8aa0; }}
  </style>
</head>
<body>
  <div class="card">
    <h1>Surface compile error ({title})</h1>
    <div>{message}</div>
  </div>
</body>
</html>
"#,
        title = escape_html(entry_path),
        message = escape_html(error_message),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renders_custom_engine_surface_loading_single_source_runtime() {
        let compiled = json!({
            "targetId": "custom/platformer",
            "payload": { "components": [] }
        });
        let html = render_surface_html(
            "sess-42",
            "scene.pc",
            &compiled,
            Some("pixel-platformer/engine.ts"),
            &SurfaceRenderOptions {
                initial_mode: Some("preview"),
                parent_origin: Some("http://localhost:5185"),
                bridge_token: Some("tok-abc"),
                ..Default::default()
            },
        );
        assert!(html.contains("/api/dotwork/surface-runtime.js"));
        assert!(html.contains("dw-surface-boot"));
        assert!(html.contains("pixel-platformer/engine.ts"));
        assert!(html.contains("\"bridgeToken\":\"tok-abc\""));
        assert!(!html.contains("function defineWebEngine"));
    }

    #[test]
    fn escapes_xss_vectors_in_html_css_json_and_scripts() {
        let compiled = json!({
            "targetId": "custom/test",
            "payload": { "note": "<!--<script>alert(1)</script>" }
        });
        let html = render_surface_html(
            "sess-1",
            "a</title><script>x</script>.pc",
            &compiled,
            None,
            &SurfaceRenderOptions::default(),
        );
        assert!(!html.contains("<script>alert(1)"));
        assert!(!html.contains("<script>x</script>"));
        assert!(html.contains("\\u003c!--\\u003cscript>alert(1)\\u003c/script>"));
        assert_eq!(sanitize_inline_css("a{} </STYLE><script>x</script>"), "a{} <\\/STYLE><script>x</script>");
        assert!(!is_safe_attr_name("onclick"));
        assert!(!is_safe_attr_value("href", "  javascript:alert(1)"));
        assert!(!is_safe_relative_script_src("../../etc/passwd"));
        assert!(is_safe_relative_script_src("./code/interactive-map.ts"));
    }

    #[test]
    fn renders_html_target_surface_with_virt_and_source_provenance() {
        let mut files = std::collections::BTreeMap::new();
        files.insert(
            "card.pc".to_string(),
            "target html\npublic component Card {\n  render div root {\n    text \"Hello\"\n  }\n}\n"
                .to_string(),
        );
        let loader = paperclip::MemoryFileLoader { files };
        let graph = paperclip::PcGraph::load("card.pc", &loader).unwrap();
        let out = paperclip_html::lower_html_css(&graph).unwrap();
        let compiled = json!({
            "targetId": "html",
            "payload": serde_json::to_value(&out).unwrap(),
        });
        let html = render_surface_html(
            "sess-99",
            "card.pc",
            &compiled,
            None,
            &SurfaceRenderOptions::default(),
        );
        assert!(html.contains("/api/dotwork/surface-runtime.js"));
        assert!(html.contains("data-pc-virt-id="));
        assert!(html.contains("data-pc-source-id="));
        assert!(html.contains("Hello"));
    }
}
