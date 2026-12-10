//! Zero-dependency HTML/JSX parser and `<style>` CSS parser.

use std::collections::{BTreeMap, BTreeSet};

use super::tailwind::{apply_tailwind_class, snap_css_value};
use super::{
    ImportDiagnostic, ImportOptions, LowerCtx, SnappedToken, default_for_prop,
    parse_prop_interpolation, to_camel_case,
};

// ---------------------------------------------------------------------------
// Minimal HTML/JSX & CSS Parsers (zero external deps)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
pub(super) enum HtmlAstNode {
    Element(HtmlElement),
    Text(String),
}

#[derive(Debug, Clone)]
pub(super) struct HtmlElement {
    pub(super) tag: String,
    pub(super) attrs: Vec<(String, String)>,
    pub(super) children: Vec<HtmlAstNode>,
}

impl HtmlElement {
    pub(super) fn attr(&self, name: &str) -> Option<&str> {
        self.attrs
            .iter()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.as_str())
    }
}

pub(crate) fn parse_html_nodes_for_lens(
    input: &str,
    diagnostics: &mut Vec<ImportDiagnostic>,
) -> Vec<LensHtmlNode> {
    parse_html_nodes(input, diagnostics)
        .into_iter()
        .map(convert_ast_node)
        .collect()
}

pub(crate) enum LensHtmlNode {
    Element(LensHtmlElement),
    Text(String),
}

pub(crate) struct LensHtmlElement {
    pub tag: String,
    pub attrs: Vec<(String, String)>,
    pub children: Vec<LensHtmlNode>,
}

impl LensHtmlElement {
    pub fn attr(&self, name: &str) -> Option<&str> {
        self.attrs
            .iter()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.as_str())
    }
}

fn convert_ast_node(n: HtmlAstNode) -> LensHtmlNode {
    match n {
        HtmlAstNode::Text(t) => LensHtmlNode::Text(t),
        HtmlAstNode::Element(el) => LensHtmlNode::Element(LensHtmlElement {
            tag: el.tag,
            attrs: el.attrs,
            children: el.children.into_iter().map(convert_ast_node).collect(),
        }),
    }
}

pub(crate) struct DecodedElementStyles {
    pub base: BTreeMap<String, String>,
    pub variants: BTreeMap<String, BTreeMap<String, String>>,
    pub used_tokens: bool,
    pub snapped_tokens: Vec<SnappedToken>,
    pub unmapped_classes: BTreeSet<String>,
}

pub(crate) fn decode_element_styles_for_lens(
    tag: &str,
    class_attr: &str,
    inline_style_attr: Option<&str>,
    variant_arm_lookup: &BTreeMap<String, String>,
    options: &ImportOptions,
    diagnostics: &mut Vec<ImportDiagnostic>,
) -> DecodedElementStyles {
    let mut base = BTreeMap::new();
    let mut variants = BTreeMap::new();
    let mut dummy_props = BTreeMap::new();
    let empty_rules = Vec::new();
    let mut ctx = LowerCtx {
        options,
        css_rules: &empty_rules,
        variant_decls: &[],
        variant_arm_lookup,
        props: &mut dummy_props,
        slots: BTreeSet::new(),
        used_tokens: false,
        used_component_imports: BTreeMap::new(),
        used_triggers: BTreeSet::new(),
        snapped_tokens: Vec::new(),
        proposed_tokens: Vec::new(),
        unmapped_classes: BTreeSet::new(),
        diagnostics,
        node_counter: 0,
    };

    for raw_cls in class_attr.split_whitespace() {
        apply_tailwind_class(raw_cls, &mut base, &mut variants, &mut ctx);
    }
    if let Some(inline_style) = inline_style_attr {
        for (prop, val) in parse_css_declarations(inline_style) {
            let pc_prop = to_camel_case(&prop);
            let snapped = snap_css_value(&pc_prop, &val, &prop, &mut ctx);
            base.insert(pc_prop, snapped);
        }
    }
    // Auto-a11y for newly created or button nodes when requested.
    if options.auto_a11y {
        if tag == "button" {
            if !base.contains_key("borderWidth") && !base.contains_key("border") {
                base.insert("borderWidth".into(), "0px".into());
            }
            if !base.contains_key("minHeight") && !base.contains_key("height") {
                base.insert("minHeight".into(), "44px".into());
            }
            if !base.contains_key("minWidth") && !base.contains_key("width") {
                base.insert("minWidth".into(), "44px".into());
            }
            if !variants.contains_key("focus") {
                let focus_w = options
                    .tokens
                    .find_by_name("focusWidth")
                    .map(|e| format!("{}.{}", options.token_alias, e.name));
                let focus_c = options
                    .tokens
                    .find_by_name("accent")
                    .map(|e| format!("{}.{}", options.token_alias, e.name));
                if let (Some(fw), Some(fc)) = (focus_w, focus_c) {
                    ctx.used_tokens = true;
                    let f = variants.entry("focus".into()).or_default();
                    f.insert("outlineWidth".into(), fw.clone());
                    f.insert("outlineStyle".into(), "solid".into());
                    f.insert("outlineColor".into(), fc);
                    f.insert("outlineOffset".into(), fw);
                }
            }
        }
        if matches!(tag, "h1" | "h2" | "h3" | "h4" | "h5" | "h6" | "p")
            && !base.contains_key("margin")
            && !base.contains_key("marginTop")
            && !base.contains_key("marginBottom")
        {
            base.insert("margin".into(), "0px".into());
        }
    }

    // Prune redundant variant overrides whose resolved value matches base.
    for decls in variants.values_mut() {
        decls.retain(|k, v| {
            let Some(base_v) = base.get(k) else {
                return true;
            };
            if base_v == v {
                return false;
            }
            let prefix = format!("{}.", options.token_alias);
            let resolve = |s: &str| -> Option<&str> {
                let name = s.strip_prefix(&prefix)?;
                options
                    .tokens
                    .entries
                    .iter()
                    .find(|e| e.name == name)
                    .map(|e| e.raw_value.as_str())
            };
            match (resolve(base_v), resolve(v)) {
                (Some(a), Some(b)) if a == b => false,
                _ => true,
            }
        });
    }
    variants.retain(|_, decls| !decls.is_empty());

    DecodedElementStyles {
        base,
        variants,
        used_tokens: ctx.used_tokens,
        snapped_tokens: ctx.snapped_tokens,
        unmapped_classes: ctx.unmapped_classes,
    }
}

pub(crate) fn parse_prop_interpolation_for_lens(expr: &str) -> Option<(String, Option<String>)> {
    parse_prop_interpolation(expr)
}

pub(crate) fn default_for_prop_for_lens(name: &str) -> String {
    default_for_prop(name)
}

pub(crate) fn to_camel_case_for_lens(s: &str) -> String {
    to_camel_case(s)
}

pub(super) fn find_effective_root_element(nodes: Vec<HtmlAstNode>) -> Option<HtmlElement> {
    let el = nodes.into_iter().find_map(|n| match n {
        HtmlAstNode::Element(el) if !el.tag.starts_with('!') => Some(el),
        _ => None,
    })?;
    let tag_lower = el.tag.to_ascii_lowercase();
    if tag_lower == "html" {
        if let Some(body) = el.children.into_iter().find_map(|c| match c {
            HtmlAstNode::Element(ce) if ce.tag.eq_ignore_ascii_case("body") => Some(ce),
            _ => None,
        }) {
            return find_effective_root_element(body.children);
        }
        return None;
    }
    if tag_lower == "body" {
        return find_effective_root_element(el.children);
    }
    Some(el)
}

pub(super) fn unwrap_jsx_return(source: &str) -> (Option<String>, String) {
    let trimmed = source.trim();
    // Detect `export function Foo(...) { return ( <...> ); }`
    let fn_name = trimmed
        .find("function ")
        .and_then(|idx| {
            let after = &trimmed[idx + 9..];
            let end = after.find(|c: char| !c.is_ascii_alphanumeric() && c != '_')?;
            let name = after[..end].trim();
            if !name.is_empty() {
                Some(name.to_string())
            } else {
                None
            }
        });

    if let Some(ret_idx) = trimmed.find("return") {
        let after_ret = &trimmed[ret_idx + 6..];
        if let Some(lt) = after_ret.find('<') {
            if let Some(gt) = after_ret.rfind('>') {
                if gt > lt {
                    return (fn_name, after_ret[lt..=gt].to_string());
                }
            }
        }
    }
    (fn_name, trimmed.to_string())
}

pub(super) fn extract_style_blocks(source: &str) -> (String, String) {
    let mut html_out = String::new();
    let mut css_out = String::new();
    let mut rest = source;
    while let Some(start) = rest.find("<style") {
        html_out.push_str(&rest[..start]);
        let after = &rest[start..];
        let Some(open_end) = after.find('>') else {
            html_out.push_str(after);
            return (html_out, css_out);
        };
        let body = &after[open_end + 1..];
        if let Some(close) = body.find("</style>") {
            css_out.push_str(&body[..close]);
            css_out.push('\n');
            rest = &body[close + 8..];
        } else {
            css_out.push_str(body);
            return (html_out, css_out);
        }
    }
    html_out.push_str(rest);
    (html_out, css_out)
}

pub(super) fn parse_html_nodes(input: &str, diagnostics: &mut Vec<ImportDiagnostic>) -> Vec<HtmlAstNode> {
    let bytes = input.as_bytes();
    let mut pos = 0usize;
    let mut stack: Vec<HtmlElement> = Vec::new();
    let mut roots: Vec<HtmlAstNode> = Vec::new();

    while pos < bytes.len() {
        if input[pos..].starts_with("<!--") {
            if let Some(end) = input[pos + 4..].find("-->") {
                pos += 4 + end + 3;
                continue;
            }
            break;
        }
        if input[pos..].starts_with("{/*") {
            if let Some(end) = input[pos + 3..].find("*/}") {
                pos += 3 + end + 3;
                continue;
            }
            break;
        }
        if bytes[pos] == b'<' {
            // Closing tag
            if input[pos..].starts_with("</") {
                if let Some(gt) = input[pos + 2..].find('>') {
                    let close_tag = input[pos + 2..pos + 2 + gt].trim().to_ascii_lowercase();
                    pos += 2 + gt + 1;
                    while let Some(top) = stack.pop() {
                        let matched = top.tag.to_ascii_lowercase() == close_tag;
                        push_node(&mut stack, &mut roots, HtmlAstNode::Element(top));
                        if matched {
                            break;
                        }
                    }
                    continue;
                }
            }
            // Opening tag
            if let Some((el, self_closing, next_pos)) = parse_open_tag(input, pos) {
                pos = next_pos;
                let is_void = self_closing
                    || matches!(
                        el.tag.to_ascii_lowercase().as_str(),
                        "input" | "img" | "br" | "hr" | "meta" | "link" | "area" | "base" | "col"
                    );
                if is_void {
                    push_node(&mut stack, &mut roots, HtmlAstNode::Element(el));
                } else {
                    stack.push(el);
                }
                continue;
            } else {
                diagnostics.push(ImportDiagnostic {
                    severity: "warning".into(),
                    code: "malformed-tag".into(),
                    message: format!("Skipped malformed `<` near byte offset {pos}."),
                });
                pos += 1;
                continue;
            }
        }
        // Text node until next `<`
        let next_lt = input[pos..].find('<').map(|i| pos + i).unwrap_or(bytes.len());
        let text = &input[pos..next_lt];
        pos = next_lt;
        if !text.is_empty() {
            push_node(&mut stack, &mut roots, HtmlAstNode::Text(text.to_string()));
        }
    }

    while let Some(top) = stack.pop() {
        push_node(&mut stack, &mut roots, HtmlAstNode::Element(top));
    }
    roots
}

fn push_node(stack: &mut [HtmlElement], roots: &mut Vec<HtmlAstNode>, node: HtmlAstNode) {
    if let Some(parent) = stack.last_mut() {
        parent.children.push(node);
    } else {
        roots.push(node);
    }
}

fn parse_open_tag(input: &str, start: usize) -> Option<(HtmlElement, bool, usize)> {
    let bytes = input.as_bytes();
    let mut i = start + 1;
    while i < bytes.len() && bytes[i].is_ascii_whitespace() {
        i += 1;
    }
    let tag_start = i;
    while i < bytes.len()
        && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'-' || bytes[i] == b'_' || bytes[i] == b'.')
    {
        i += 1;
    }
    if i == tag_start {
        return None;
    }
    let tag = input[tag_start..i].to_string();
    let mut attrs = Vec::new();
    let mut self_closing = false;

    loop {
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= bytes.len() {
            return None;
        }
        if input[i..].starts_with("/>") {
            self_closing = true;
            i += 2;
            break;
        }
        if bytes[i] == b'>' {
            i += 1;
            break;
        }
        let name_start = i;
        while i < bytes.len()
            && !bytes[i].is_ascii_whitespace()
            && bytes[i] != b'='
            && bytes[i] != b'>'
            && bytes[i] != b'/'
        {
            i += 1;
        }
        if i == name_start {
            i += 1;
            continue;
        }
        let attr_name = input[name_start..i].to_string();
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        let attr_val = if i < bytes.len() && bytes[i] == b'=' {
            i += 1;
            while i < bytes.len() && bytes[i].is_ascii_whitespace() {
                i += 1;
            }
            if i < bytes.len() && (bytes[i] == b'"' || bytes[i] == b'\'') {
                let q = bytes[i];
                i += 1;
                let v_start = i;
                while i < bytes.len() && bytes[i] != q {
                    i += 1;
                }
                let v = input[v_start..i].to_string();
                if i < bytes.len() {
                    i += 1;
                }
                v
            } else if i < bytes.len() && bytes[i] == b'{' {
                // JSX `{...}` attribute value
                let mut depth = 0usize;
                let v_start = i + 1;
                while i < bytes.len() {
                    if bytes[i] == b'{' {
                        depth += 1;
                    } else if bytes[i] == b'}' {
                        depth -= 1;
                        if depth == 0 {
                            let inner = input[v_start..i].trim();
                            i += 1;
                            let stripped = inner
                                .strip_prefix('"')
                                .and_then(|s| s.strip_suffix('"'))
                                .or_else(|| inner.strip_prefix('\'').and_then(|s| s.strip_suffix('\'')))
                                .unwrap_or(inner);
                            attrs.push((attr_name, stripped.to_string()));
                            break;
                        }
                    }
                    i += 1;
                }
                continue;
            } else {
                let v_start = i;
                while i < bytes.len()
                    && !bytes[i].is_ascii_whitespace()
                    && bytes[i] != b'>'
                    && bytes[i] != b'/'
                {
                    i += 1;
                }
                input[v_start..i].to_string()
            }
        } else {
            "true".to_string()
        };
        attrs.push((attr_name, attr_val));
    }

    Some((
        HtmlElement {
            tag,
            attrs,
            children: Vec::new(),
        },
        self_closing,
        i,
    ))
}

#[derive(Debug, Clone)]
pub(super) struct CssRuleBlock {
    pub(super) selector: String,
    pub(super) media_variant: Option<String>,
    pub(super) decls: Vec<(String, String)>,
}

pub(super) fn parse_css_rules(css: &str) -> Vec<CssRuleBlock> {
    let mut rules = Vec::new();
    let cleaned = strip_css_comments(css);
    parse_css_block(&cleaned, None, &mut rules);
    rules
}

fn parse_css_block(css: &str, media_variant: Option<&str>, out: &mut Vec<CssRuleBlock>) {
    let bytes = css.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= bytes.len() {
            break;
        }
        let Some(open_rel) = css[i..].find('{') else {
            break;
        };
        let header = css[i..i + open_rel].trim();
        let body_start = i + open_rel + 1;
        let mut depth = 1usize;
        let mut j = body_start;
        while j < bytes.len() && depth > 0 {
            if bytes[j] == b'{' {
                depth += 1;
            } else if bytes[j] == b'}' {
                depth -= 1;
            }
            j += 1;
        }
        let body = &css[body_start..j.saturating_sub(1)];
        i = j;

        if header.starts_with("@media") {
            let mv = if header.contains("prefers-color-scheme: dark") {
                Some("dark")
            } else if header.contains("prefers-color-scheme: light") {
                Some("light")
            } else {
                None
            };
            parse_css_block(body, mv.or(media_variant), out);
        } else if header.starts_with("@theme") {
            out.push(CssRuleBlock {
                selector: "@theme".into(),
                media_variant: None,
                decls: parse_css_declarations(body),
            });
        } else {
            let decls = parse_css_declarations(body);
            for sel in header.split(',').map(str::trim).filter(|s| !s.is_empty()) {
                out.push(CssRuleBlock {
                    selector: sel.to_string(),
                    media_variant: media_variant.map(str::to_string),
                    decls: decls.clone(),
                });
            }
        }
    }
}

pub(super) fn parse_css_declarations(body: &str) -> Vec<(String, String)> {
    let mut decls = Vec::new();
    for part in body.split(';') {
        let Some((k, v)) = part.split_once(':') else {
            continue;
        };
        let key = k.trim();
        let val = v.trim().trim_end_matches("!important").trim();
        if !key.is_empty() && !val.is_empty() {
            decls.push((key.to_string(), val.to_string()));
        }
    }
    decls
}

pub(super) fn strip_css_comments(css: &str) -> String {
    let mut out = String::with_capacity(css.len());
    let mut rest = css;
    while let Some(start) = rest.find("/*") {
        out.push_str(&rest[..start]);
        if let Some(end) = rest[start + 2..].find("*/") {
            rest = &rest[start + 2 + end + 2..];
        } else {
            return out;
        }
    }
    out.push_str(rest);
    out
}

pub(super) fn match_css_rule(
    rule: &CssRuleBlock,
    tag: &str,
    id: Option<&str>,
    classes: &[String],
    variant_lookup: &BTreeMap<String, String>,
) -> Option<Option<String>> {
    let sel = rule.selector.trim();
    // Split off pseudo-class (`:hover`, `:focus`, `:disabled`) or `[data-tone="secondary"]`.
    let mut variant = rule.media_variant.clone();
    let mut base_sel = sel;
    for (pseudo, pv) in [
        (":hover", "hover"),
        (":active", "press"),
        (":focus-visible", "focus"),
        (":focus-within", "focusWithin"),
        (":focus", "focus"),
        (":disabled", "disabled"),
    ] {
        if let Some(stripped) = base_sel.strip_suffix(pseudo) {
            base_sel = stripped.trim();
            variant = Some(pv.to_string());
            break;
        }
    }
    if let Some(br_idx) = base_sel.find("[data-") {
        if let Some(end_idx) = base_sel[br_idx..].find(']') {
            let attr_expr = &base_sel[br_idx + 1..br_idx + end_idx];
            if let Some((_, rhs)) = attr_expr.split_once('=') {
                let arm = rhs.trim().trim_matches('"').trim_matches('\'');
                if let Some(mapped) = variant_lookup.get(arm) {
                    variant = Some(mapped.clone());
                } else {
                    variant = Some(to_camel_case(arm));
                }
            }
            base_sel = base_sel[..br_idx].trim();
        }
    }
    if base_sel.is_empty() {
        return None;
    }
    let matches_elem = if let Some(cls) = base_sel.strip_prefix('.') {
        classes.iter().any(|c| c == cls)
    } else if let Some(id_sel) = base_sel.strip_prefix('#') {
        id == Some(id_sel)
    } else {
        base_sel.eq_ignore_ascii_case(tag)
    };
    if matches_elem {
        Some(variant)
    } else {
        None
    }
}

