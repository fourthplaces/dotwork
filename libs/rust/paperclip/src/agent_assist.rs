//! Pure, target-agnostic AI-agent authoring helpers for Paperclip (`.pc`):
//! - [`normalize_llm_pc_draft`]: forgiving, deterministic pre-pass that canonicalizes harmless
//!   mechanical LLM slips from CSS/JS/SwiftUI muscle memory into canonical `.pc` syntax.
//! - [`diagnose_parse_error_hint`]: surgical, example-backed recovery hints for the most common
//!   cross-language syntax mistakes made by coding agents.
//! - [`host_call_sites_for_document`]: concise React / SwiftUI / Jetpack Compose call-site
//!   snippets derived directly from parsed `public component` declarations so agents wire `.pc`
//!   components into host code on the first try with zero file hunting.

use serde::{Deserialize, Serialize};

use crate::ast::{ChildNode, ComponentDecl, Document, ElementNode, VariantKind};
use crate::parser::ParseError;

/// One mechanical LLM syntax slip automatically canonicalized by [`normalize_llm_pc_draft`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NormalizedSlip {
    pub kind: String,
    pub line: usize,
    pub summary: String,
}

/// Result of running [`normalize_llm_pc_draft`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NormalizedDraft {
    pub text: String,
    pub slips: Vec<NormalizedSlip>,
}

/// Concise host-language usage snippet for one `public component`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HostCallSite {
    pub component: String,
    pub target: String,
    pub import_hint: String,
    pub usage: String,
}

/// Deterministically normalize harmless mechanical LLM slips outside strings and comments:
/// 1. Top-level `export component|token|style|type|variant|font|trigger|transition|namespace` -> `public ...`
/// 2. Unquoted CSS pseudo triggers inside `trigger { :hover }` -> `trigger { hover }` / `trigger { ":focus-visible" }`
/// 3. Element/component call args written with `=` (`Tag(type="button")`) -> `Tag(type: "button")`
///
/// Strictly preserves strings, comments, line count, and already-valid `.pc` files unchanged.
pub fn normalize_llm_pc_draft(source: &str) -> NormalizedDraft {
    let mut slips: Vec<NormalizedSlip> = Vec::new();
    let mut out_lines: Vec<String> = Vec::new();
    let mut in_block_comment = false;
    // Track brace depth inside `style ... { ... }` blocks so kebab-case CSS normalization
    // NEVER corrupts hyphenated SVG/element attributes (`stroke-width: "2"`) or `token { ... }` keys.
    let mut brace_depth: usize = 0;
    let mut style_block_depths: Vec<usize> = Vec::new();
    // Track open multiline element/component call argument lists `Tag(\n  key="val"\n)`.
    let mut call_arg_paren_depth: usize = 0;

    for (idx, raw_line) in source.split('\n').enumerate() {
        let line_no = idx + 1;
        let mut line = raw_line.to_string();

        if !in_block_comment {
            let trimmed = line.trim_start();
            let line_starts_style = is_style_block_header(trimmed);
            let inside_style_block = !style_block_depths.is_empty();

            // 1. Top-level `export <decl>` -> `public <decl>`
            if let Some((patched, slip)) = normalize_export_keyword(&line, line_no) {
                line = patched;
                slips.push(slip);
            }

            // 2. Unquoted CSS pseudo inside `trigger { :pseudo }`
            if let Some((patched, slip)) = normalize_unquoted_trigger_pseudo(&line, line_no) {
                line = patched;
                slips.push(slip);
            }

            // 3. Call args written with `=` instead of `:` on single-line OR multiline element/component calls
            if call_arg_paren_depth > 0 {
                if let Some((patched, slip)) = normalize_multiline_call_arg_equals(&line, line_no) {
                    line = patched;
                    slips.push(slip);
                }
            } else if let Some((patched, slip)) = normalize_call_arg_equals(&line, line_no) {
                line = patched;
                slips.push(slip);
            }

            // 4. Kebab-case CSS style property keys (`border-radius:` -> `borderRadius:`)
            //    ONLY when inside a `style ... { ... }` block (or inline `style { border-radius: ... }`).
            if inside_style_block || (line_starts_style && line.contains('{')) {
                if let Some((patched, slip)) = normalize_kebab_style_prop(&line, line_no) {
                    line = patched;
                    slips.push(slip);
                }
            }

            // Update brace / style-block / multiline call-arg paren state across lines.
            let prev_brace_depth = brace_depth;
            let (next_brace, next_call_paren) =
                advance_scope_depths(&line, brace_depth, call_arg_paren_depth, line_starts_style, &mut style_block_depths);
            let _ = prev_brace_depth;
            brace_depth = next_brace;
            call_arg_paren_depth = next_call_paren;
        }

        // Update block-comment state cleanly across lines.
        in_block_comment = advance_block_comment_state(&line, in_block_comment);
        out_lines.push(line);
    }

    NormalizedDraft {
        text: out_lines.join("\n"),
        slips,
    }
}

fn is_style_block_header(trimmed: &str) -> bool {
    let rest = trimmed.strip_prefix("public ").unwrap_or(trimmed);
    rest.starts_with("style ") || rest.starts_with("style{") || rest == "style"
}

fn is_non_call_declaration(trimmed: &str) -> bool {
    trimmed.is_empty()
        || trimmed.starts_with("//")
        || trimmed.starts_with("/*")
        || trimmed.starts_with('*')
        || trimmed.starts_with("prop ")
        || trimmed.starts_with("public ")
        || trimmed.starts_with("token ")
        || trimmed.starts_with("variant ")
        || trimmed.starts_with("type ")
        || trimmed.starts_with("import ")
        || trimmed.starts_with("style")
        || trimmed.starts_with("transition ")
        || trimmed.starts_with("blend ")
        || trimmed.starts_with("trigger ")
        || trimmed.starts_with("text ")
}

fn advance_scope_depths(
    line: &str,
    mut brace_depth: usize,
    mut call_paren_depth: usize,
    line_starts_style: bool,
    style_block_depths: &mut Vec<usize>,
) -> (usize, usize) {
    let trimmed = line.trim_start();
    let can_open_call = call_paren_depth > 0 || !is_non_call_declaration(trimmed);
    let bytes = line.as_bytes();
    let mut i = 0usize;
    let mut quote: Option<u8> = None;
    let mut escape = false;
    let mut pushed_style_for_line = false;
    let mut saw_colon_before_paren = false;

    while i < bytes.len() {
        let b = bytes[i];
        let next = bytes.get(i + 1).copied();
        if let Some(q) = quote {
            if escape {
                escape = false;
            } else if b == b'\\' {
                escape = true;
            } else if b == q {
                quote = None;
            }
            i += 1;
            continue;
        }
        if b == b'/' && next == Some(b'/') {
            break;
        }
        match b {
            b'"' | b'\'' => quote = Some(b),
            b':' if call_paren_depth == 0 => saw_colon_before_paren = true,
            b'(' if can_open_call && (call_paren_depth > 0 || !saw_colon_before_paren) => {
                call_paren_depth += 1;
            }
            b')' if call_paren_depth > 0 => {
                call_paren_depth -= 1;
            }
            b'{' => {
                brace_depth += 1;
                if line_starts_style && !pushed_style_for_line {
                    style_block_depths.push(brace_depth);
                    pushed_style_for_line = true;
                }
            }
            b'}' => {
                if style_block_depths.last().copied() == Some(brace_depth) {
                    style_block_depths.pop();
                }
                brace_depth = brace_depth.saturating_sub(1);
            }
            _ => {}
        }
        i += 1;
    }
    (brace_depth, call_paren_depth)
}

fn normalize_multiline_call_arg_equals(line: &str, line_no: usize) -> Option<(String, NormalizedSlip)> {
    let trimmed = line.trim_start();
    if trimmed.is_empty() || trimmed.starts_with("//") || trimmed.starts_with("/*") || trimmed.starts_with('*') {
        return None;
    }
    let code_end = line.find("//").unwrap_or(line.len());
    let code = &line[..code_end];
    let (rewritten, changed) = rewrite_equals_in_arg_segment(code);
    if !changed {
        return None;
    }
    let mut patched = String::with_capacity(line.len() + 4);
    patched.push_str(&rewritten);
    patched.push_str(&line[code_end..]);
    Some((
        patched,
        NormalizedSlip {
            kind: "call_arg_equals".to_string(),
            line: line_no,
            summary: "Rewrote `key=value` element arg syntax to canonical `key: value`.".to_string(),
        },
    ))
}

fn rewrite_equals_in_arg_segment(args: &str) -> (String, bool) {
    let mut new_args = String::with_capacity(args.len() + 4);
    let bytes = args.as_bytes();
    let mut i = 0usize;
    let mut quote: Option<u8> = None;
    let mut escape = false;
    let mut depth = 0usize;
    let mut changed = false;

    while i < bytes.len() {
        let b = bytes[i];
        if let Some(q) = quote {
            new_args.push(b as char);
            if escape {
                escape = false;
            } else if b == b'\\' {
                escape = true;
            } else if b == q {
                quote = None;
            }
            i += 1;
            continue;
        }
        match b {
            b'"' | b'\'' => {
                quote = Some(b);
                new_args.push(b as char);
            }
            b'(' | b'[' | b'{' => {
                depth += 1;
                new_args.push(b as char);
            }
            b')' | b']' | b'}' => {
                depth = depth.saturating_sub(1);
                new_args.push(b as char);
            }
            b'=' if depth == 0 => {
                let prev = if i > 0 { Some(bytes[i - 1]) } else { None };
                let next = bytes.get(i + 1).copied();
                let is_op = matches!(prev, Some(b'=' | b'!' | b'<' | b'>'))
                    || matches!(next, Some(b'=' | b'>'));
                if !is_op && precedes_ident(&args[..i]) {
                    while new_args.ends_with(' ') {
                        new_args.pop();
                    }
                    new_args.push(':');
                    if next != Some(b' ') {
                        new_args.push(' ');
                    }
                    changed = true;
                } else {
                    new_args.push('=');
                }
            }
            _ => new_args.push(b as char),
        }
        i += 1;
    }
    (new_args, changed)
}

fn advance_block_comment_state(line: &str, mut in_comment: bool) -> bool {
    let bytes = line.as_bytes();
    let mut i = 0usize;
    let mut quote: Option<u8> = None;
    let mut escape = false;
    while i < bytes.len() {
        let b = bytes[i];
        let next = bytes.get(i + 1).copied();
        if in_comment {
            if b == b'*' && next == Some(b'/') {
                in_comment = false;
                i += 2;
                continue;
            }
            i += 1;
            continue;
        }
        if let Some(q) = quote {
            if escape {
                escape = false;
            } else if b == b'\\' {
                escape = true;
            } else if b == q {
                quote = None;
            }
            i += 1;
            continue;
        }
        if b == b'/' && next == Some(b'/') {
            break;
        }
        if b == b'/' && next == Some(b'*') {
            in_comment = true;
            i += 2;
            continue;
        }
        if b == b'"' || b == b'\'' {
            quote = Some(b);
        }
        i += 1;
    }
    in_comment
}

fn normalize_export_keyword(line: &str, line_no: usize) -> Option<(String, NormalizedSlip)> {
    let leading_ws_len = line.len() - line.trim_start().len();
    let rest = &line[leading_ws_len..];
    let after_export = rest.strip_prefix("export ")?;
    let trimmed_after = after_export.trim_start();
    const EXPORTABLE: &[&str] = &[
        "component ",
        "token ",
        "style ",
        "type ",
        "variant ",
        "font ",
        "trigger ",
        "transition ",
        "namespace ",
    ];
    if !EXPORTABLE.iter().any(|kw| trimmed_after.starts_with(kw)) {
        return None;
    }
    let patched = format!("{}public {after_export}", &line[..leading_ws_len]);
    Some((
        patched,
        NormalizedSlip {
            kind: "export_to_public".to_string(),
            line: line_no,
            summary: "Rewrote `export` to canonical `public`.".to_string(),
        },
    ))
}

fn normalize_unquoted_trigger_pseudo(line: &str, line_no: usize) -> Option<(String, NormalizedSlip)> {
    // Only touch lines containing `trigger` and `{` outside comments.
    let code_end = line.find("//").unwrap_or(line.len());
    let code = &line[..code_end];
    let trig_idx = code.find("trigger")?;
    let brace_rel = code[trig_idx..].find('{')?;
    let brace_start = trig_idx + brace_rel + 1;
    let close_rel = code[brace_start..].find('}')?;
    let brace_end = brace_start + close_rel;
    let body = &code[brace_start..brace_end];
    let trimmed = body.trim();
    if !trimmed.starts_with(':') {
        return None;
    }
    // Check that the body is a simple pseudo-class / pseudo-element token like `:hover` or `:focus-visible`.
    let token = trimmed.trim_end_matches(';').trim();
    if token.contains('"') || token.contains('\'') || token.contains(char::is_whitespace) {
        return None;
    }
    let replacement = match token {
        ":hover" => "hover".to_string(),
        ":active" => "press".to_string(),
        ":focus" => "focus".to_string(),
        ":focus-within" => "focusWithin".to_string(),
        ":disabled" => "disabled".to_string(),
        ":checked" => "checked".to_string(),
        ":open" | ":popover-open" => "open".to_string(),
        other => format!("\"{other}\""),
    };
    let mut patched = String::with_capacity(line.len() + 4);
    patched.push_str(&line[..brace_start]);
    patched.push(' ');
    patched.push_str(&replacement);
    patched.push(' ');
    patched.push_str(&line[brace_end..]);
    Some((
        patched,
        NormalizedSlip {
            kind: "unquoted_css_trigger".to_string(),
            line: line_no,
            summary: format!("Normalized unquoted trigger `{token}` to `{replacement}`."),
        },
    ))
}

fn normalize_call_arg_equals(line: &str, line_no: usize) -> Option<(String, NormalizedSlip)> {
    let trimmed = line.trim_start();
    // Never rewrite declarations, doc comments, style properties, or imports.
    if trimmed.is_empty()
        || trimmed.starts_with("//")
        || trimmed.starts_with("/*")
        || trimmed.starts_with('*')
        || trimmed.starts_with("prop ")
        || trimmed.starts_with("public ")
        || trimmed.starts_with("token ")
        || trimmed.starts_with("variant ")
        || trimmed.starts_with("type ")
        || trimmed.starts_with("import ")
        || trimmed.starts_with("style")
        || trimmed.starts_with("transition ")
        || trimmed.starts_with("blend ")
        || trimmed.starts_with("trigger ")
        || trimmed.starts_with("text ")
    {
        return None;
    }
    // Only rewrite lines that look like `render <Tag>...(...)` or `<Tag>...(...)` or `script(...)`.
    let code_end = line.find("//").unwrap_or(line.len());
    let code = &line[..code_end];
    let paren_open = code.find('(')?;
    // Skip CSS/style function lines that contain `:` before `(` (like `padding: calc(...)`).
    if code[..paren_open].contains(':') {
        return None;
    }
    let paren_close = code.rfind(')')?;
    if paren_close <= paren_open + 1 {
        return None;
    }

    let args = &code[paren_open + 1..paren_close];
    let mut new_args = String::with_capacity(args.len() + 4);
    let bytes = args.as_bytes();
    let mut i = 0usize;
    let mut quote: Option<u8> = None;
    let mut escape = false;
    let mut depth = 0usize;
    let mut changed = false;

    while i < bytes.len() {
        let b = bytes[i];
        if let Some(q) = quote {
            new_args.push(b as char);
            if escape {
                escape = false;
            } else if b == b'\\' {
                escape = true;
            } else if b == q {
                quote = None;
            }
            i += 1;
            continue;
        }
        match b {
            b'"' | b'\'' => {
                quote = Some(b);
                new_args.push(b as char);
            }
            b'(' | b'[' | b'{' => {
                depth += 1;
                new_args.push(b as char);
            }
            b')' | b']' | b'}' => {
                depth = depth.saturating_sub(1);
                new_args.push(b as char);
            }
            b'=' if depth == 0 => {
                let prev = if i > 0 { Some(bytes[i - 1]) } else { None };
                let next = bytes.get(i + 1).copied();
                let is_op = matches!(prev, Some(b'=' | b'!' | b'<' | b'>'))
                    || matches!(next, Some(b'=' | b'>'));
                if !is_op && precedes_ident(&args[..i]) {
                    // Trim trailing spaces before `=` so `foo = "bar"` becomes `foo: "bar"`.
                    while new_args.ends_with(' ') {
                        new_args.pop();
                    }
                    new_args.push(':');
                    if next != Some(b' ') {
                        new_args.push(' ');
                    }
                    changed = true;
                } else {
                    new_args.push('=');
                }
            }
            _ => new_args.push(b as char),
        }
        i += 1;
    }

    if !changed {
        return None;
    }
    let mut patched = String::with_capacity(line.len() + 4);
    patched.push_str(&line[..paren_open + 1]);
    patched.push_str(&new_args);
    patched.push_str(&line[paren_close..]);
    Some((
        patched,
        NormalizedSlip {
            kind: "call_arg_equals".to_string(),
            line: line_no,
            summary: "Rewrote `key=value` element arg syntax to canonical `key: value`.".to_string(),
        },
    ))
}

fn normalize_kebab_style_prop(line: &str, line_no: usize) -> Option<(String, NormalizedSlip)> {
    let leading_ws_len = line.len() - line.trim_start().len();
    let rest = &line[leading_ws_len..];
    if rest.is_empty()
        || rest.starts_with("//")
        || rest.starts_with("/*")
        || rest.starts_with('*')
        || rest.starts_with("--")
        || rest.starts_with('-')
    {
        return None;
    }
    let colon = rest.find(':')?;
    // Ignore `foo::bar`, URLs (`http://`), or lines with `(` / `{` before `:`.
    if rest[colon..].starts_with("::") || rest[colon..].starts_with("://") {
        return None;
    }
    let key = rest[..colon].trim();
    if !key.contains('-')
        || key.starts_with("data-")
        || key.starts_with("aria-")
        || !key
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
    {
        return None;
    }
    let mut camel = String::with_capacity(key.len());
    let mut upper_next = false;
    for ch in key.chars() {
        if ch == '-' {
            upper_next = true;
        } else if upper_next {
            camel.push(ch.to_ascii_uppercase());
            upper_next = false;
        } else {
            camel.push(ch);
        }
    }
    if camel == key {
        return None;
    }
    let patched = format!("{}{camel}{}", &line[..leading_ws_len], &rest[colon..]);
    Some((
        patched,
        NormalizedSlip {
            kind: "kebab_to_camel_style".to_string(),
            line: line_no,
            summary: format!("Normalized CSS property `{key}` to canonical camelCase `{camel}`."),
        },
    ))
}

fn precedes_ident(prefix: &str) -> bool {
    let trimmed = prefix.trim_end();
    if trimmed.is_empty() {
        return false;
    }
    // Extract last token after comma or start.
    let seg = trimmed.rsplit(',').next().unwrap_or(trimmed).trim();
    !seg.is_empty()
        && seg
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

/// Produce a targeted, example-backed recovery hint for a [`ParseError`], recognizing the most
/// common mistakes made by LLMs switching from JSX, CSS, Tailwind, or SwiftUI into `.pc`.
pub fn diagnose_parse_error_hint(source: &str, err: &ParseError) -> String {
    let line_text = source
        .lines()
        .nth(err.span.line.saturating_sub(1))
        .unwrap_or("")
        .trim();

    if line_text.starts_with('<') && (line_text.contains('>') || line_text.contains("className")) {
        return "Paperclip uses block syntax, not JSX/HTML tags. Write `div root { style { ... } text \"Hi\" }` instead of `<div className=\"...\">Hi</div>`.".to_string();
    }
    if line_text.starts_with("export ") {
        return "Paperclip uses `public` instead of `export`. Write `public component Name { ... }` or `public token name = ...`.".to_string();
    }
    if line_text.starts_with('.') && line_text.ends_with('{') {
        return "Paperclip has no top-level CSS class selectors. Declare a reusable mixin with `public style cardBase { ... }` or nest `style { ... }` inside an element.".to_string();
    }
    if line_text.starts_with("render {") || line_text == "render{" {
        return "Place the root element tag directly after `render`: write `render div root { ... }` instead of `render { div { ... } }`.".to_string();
    }
    if line_text.contains("trigger") && line_text.contains(':') && !line_text.contains('"') {
        return "Use bare portable triggers (`hover`, `press`, `focus`, `disabled`, `open`, `dark`) directly in `style variant hover { ... }`, or quote raw CSS selectors: `trigger { \":focus-visible\" }`.".to_string();
    }
    if line_text.contains("class=") || line_text.contains("className=") {
        return "Element args use `:` instead of `=`, and visual styles belong inside `style { ... }` (or `style extends myMixin`) rather than utility class strings.".to_string();
    }
    if line_text.contains('(') && line_text.contains('=') && !line_text.contains("==") {
        return "Element/component arguments use `key: value` syntax. Write `Button(type: \"button\", label: \"Save\")` instead of `Button(type=\"button\")`.".to_string();
    }
    if line_text.starts_with('.') && line_text.contains('(') {
        return "Paperclip uses declarative `style { ... }` blocks instead of chained SwiftUI modifiers. Write `Text { style { color: t.text; fontSize: 16px } text title }`.".to_string();
    }
    if err.message.contains("expected") && line_text.contains(':') && !line_text.contains("style") {
        return "Style declarations must live inside a `style { ... }` block inside the element (e.g. `div root { style { padding: t.s4 } }`).".to_string();
    }

    "Read `dotwork://paperclip/spec` (or `.dotwork/AGENT.md`) for Paperclip v2 syntax and canonical examples.".to_string()
}

/// Generate concise host-language call-site snippets for every `public component` in `doc`.
pub fn host_call_sites_for_document(doc: &Document, file_path: &str) -> Vec<HostCallSite> {
    let target = doc.effective_target().to_string();
    doc.components
        .iter()
        .filter(|c| c.is_public)
        .map(|comp| format_host_call_site(&target, comp, file_path))
        .collect()
}

fn format_host_call_site(target: &str, comp: &ComponentDecl, file_path: &str) -> HostCallSite {
    let slots = comp
        .render
        .as_ref()
        .map(collect_slot_names)
        .unwrap_or_default();
    match target {
        "swiftui" => {
            let mut params = Vec::new();
            for p in &comp.props {
                params.push(format!("{}: {}", p.name, sample_swift_val(p)));
            }
            for v in &comp.variants {
                match &v.kind {
                    VariantKind::Boolean { name, .. } => params.push(format!("{name}: false")),
                    VariantKind::Exclusive { group, initial, .. } => {
                        params.push(format!("{group}: .{initial}"));
                    }
                }
            }
            let sig = if slots.is_empty() {
                format!("{}({})", comp.name, params.join(", "))
            } else {
                format!("{}({}) {{ /* {} */ }}", comp.name, params.join(", "), slots.join(", "))
            };
            HostCallSite {
                component: comp.name.clone(),
                target: target.to_string(),
                import_hint: format!("SwiftUI view generated from `{file_path}`"),
                usage: sig,
            }
        }
        "compose" => {
            let mut params = Vec::new();
            for p in &comp.props {
                params.push(format!("{} = {}", p.name, sample_kotlin_val(p)));
            }
            for v in &comp.variants {
                match &v.kind {
                    VariantKind::Boolean { name, .. } => params.push(format!("{name} = false")),
                    VariantKind::Exclusive { group, initial, .. } => {
                        params.push(format!("{group} = \"{initial}\""));
                    }
                }
            }
            let sig = if slots.is_empty() {
                format!("{}({})", comp.name, params.join(", "))
            } else {
                format!("{}({}) {{ /* {} */ }}", comp.name, params.join(", "), slots.join(", "))
            };
            HostCallSite {
                component: comp.name.clone(),
                target: target.to_string(),
                import_hint: format!("@Composable generated from `{file_path}`"),
                usage: sig,
            }
        }
        _ => {
            let import_path = if file_path.starts_with("./") || file_path.starts_with("../") {
                file_path.to_string()
            } else {
                format!("./{file_path}")
            };
            let mut attrs = Vec::new();
            for p in &comp.props {
                attrs.push(format!("{}={}", p.name, sample_jsx_val(p)));
            }
            for v in &comp.variants {
                match &v.kind {
                    VariantKind::Boolean { name, triggers } => {
                        if triggers.is_empty() {
                            attrs.push(format!("{name}={{false}}"));
                        }
                    }
                    VariantKind::Exclusive { group, initial, .. } => {
                        attrs.push(format!("{group}=\"{initial}\""));
                    }
                }
            }
            let attrs_str = if attrs.is_empty() {
                String::new()
            } else {
                format!(" {}", attrs.join(" "))
            };
            let usage = if slots.iter().any(|s| s == "children") {
                format!("<{}{}>...</{}>", comp.name, attrs_str, comp.name)
            } else {
                format!("<{}{} />", comp.name, attrs_str)
            };
            HostCallSite {
                component: comp.name.clone(),
                target: target.to_string(),
                import_hint: format!("import {{ {} }} from \"{}\";", comp.name, import_path),
                usage,
            }
        }
    }
}

fn collect_slot_names(el: &ElementNode) -> Vec<String> {
    let mut out = Vec::new();
    fn walk(children: &[ChildNode], out: &mut Vec<String>) {
        for c in children {
            match c {
                ChildNode::Slot { name, .. } => {
                    if !out.contains(name) {
                        out.push(name.clone());
                    }
                }
                ChildNode::Element(el) => walk(&el.children, out),
                ChildNode::Insert { children, .. } => walk(children, out),
                _ => {}
            }
        }
    }
    walk(&el.children, &mut out);
    out
}

fn sample_jsx_val(p: &crate::ast::PropDecl) -> String {
    match &p.default {
        Some(crate::ast::Expr::Str(s)) => format!("\"{s}\""),
        Some(crate::ast::Expr::Number(n)) => format!("{{{n}}}"),
        Some(crate::ast::Expr::Bool(b)) => format!("{{{b}}}"),
        _ => "\"...\"".to_string(),
    }
}

fn sample_swift_val(p: &crate::ast::PropDecl) -> String {
    match &p.default {
        Some(crate::ast::Expr::Str(s)) => format!("\"{s}\""),
        Some(crate::ast::Expr::Number(n)) => format!("{n}"),
        Some(crate::ast::Expr::Bool(b)) => format!("{b}"),
        _ => "\"...\"".to_string(),
    }
}

fn sample_kotlin_val(p: &crate::ast::PropDecl) -> String {
    sample_swift_val(p)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parser::parse_document;

    #[test]
    fn normalizes_common_llm_mechanical_slips_into_valid_pc() {
        let sloppy = "\
target html
export component SaveBtn {
  variant hovered trigger { :hover }
  render button root(type=\"button\") {
    style variant hovered { opacity: 0.9 }
    text \"Save\"
  }
}
";
        let norm = normalize_llm_pc_draft(sloppy);
        assert_eq!(norm.slips.len(), 3, "slips: {:?}", norm.slips);
        assert!(norm.text.contains("public component SaveBtn"));
        assert!(norm.text.contains("trigger { hover }"));
        assert!(norm.text.contains("button root(type: \"button\")"));
        let doc = parse_document(&norm.text, "btn.pc").expect("normalized pc must parse");
        assert_eq!(doc.components[0].name, "SaveBtn");
    }

    #[test]
    fn surgical_hints_catch_jsx_and_css_mistakes() {
        let jsx = "target html\n<div className=\"flex\">Hello</div>\n";
        let err = parse_document(jsx, "bad.pc").unwrap_err();
        let hint = diagnose_parse_error_hint(jsx, &err);
        assert!(hint.contains("block syntax, not JSX"), "got hint: {hint}");
    }

    #[test]
    fn host_call_sites_cover_html_swiftui_and_compose() {
        let pc = "\
target html
public component Pill {
  prop label: string = \"New\"
  variant tone = neutral | accent
  render span root { text label }
}
";
        let doc = parse_document(pc, "pill.pc").unwrap();
        let sites = host_call_sites_for_document(&doc, "pill.pc");
        assert_eq!(sites.len(), 1);
        assert!(sites[0].import_hint.contains("./pill.pc\""));
        assert!(sites[0].usage.contains("<Pill label=\"New\" tone=\"neutral\" />"));
    }

    #[test]
    fn normalizer_scopes_kebab_css_to_style_blocks_and_handles_multiline_call_args() {
        let src = "\
target html
public component IconButton {
  render button root(
    type=\"button\",
    title=\"Save\"
  ) {
    style {
      border-radius: 8px
      min-height: 44px
    }
    svg glyph(
      viewBox: \"0 0 24 24\",
      stroke-width: \"2\",
      stroke-linecap: \"round\"
    ) {
      path line(d: \"M4 12h16\")
    }
  }
}
";
        let norm = normalize_llm_pc_draft(src);
        assert!(norm.text.contains("type: \"button\""), "multiline = should normalize:\n{}", norm.text);
        assert!(norm.text.contains("title: \"Save\""), "multiline = should normalize:\n{}", norm.text);
        assert!(norm.text.contains("borderRadius: 8px"), "style kebab should normalize:\n{}", norm.text);
        assert!(norm.text.contains("minHeight: 44px"), "style kebab should normalize:\n{}", norm.text);
        assert!(norm.text.contains("stroke-width: \"2\""), "SVG attr outside style block must NOT be corrupted:\n{}", norm.text);
        assert!(norm.text.contains("stroke-linecap: \"round\""), "SVG attr outside style block must NOT be corrupted:\n{}", norm.text);
    }
}
