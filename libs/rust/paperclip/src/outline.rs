//! Compressed, addressable Paperclip AST outline (`paperclip::outline`) designed for fast,
//! low-token, zero-syntax-error LLM inspection and direct `MutationOp` editing.
//!
//! Instead of feeding an LLM 500–2,500 lines of raw `.pc` source (or verbose AST JSON),
//! `outline_graph` compresses the AST down to a compact, indented skeleton where every
//! mutable symbol carries its exact `source_id` handle (`#el-...`, `#txt-...`), prop types
//! & ranges, active tokens, and concise args/styles.
//!
//! Supports progressive zoom via [`OutlineOptions::focus`]: pass a component name, element
//! `source_id`, alias, or keyword (e.g. `"butterfly"`, `"Take Care"`, `"el-42"`) to expand
//! matching subtrees in full detail while collapsing unrelated components to 1-line summaries.

use std::fmt::Write as _;

use serde::{Deserialize, Serialize};

use crate::ast::*;
use crate::infer::infer_graph_interface;
use crate::semantic::PcGraph;

/// Options controlling compression depth and progressive zoom for [`outline_graph`].
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OutlineOptions {
    /// Optional component name, element `source_id`, alias, or case-insensitive keyword to zoom into.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub focus: Option<String>,
    /// Maximum element nesting depth to expand when unfocused (default: 2).
    #[serde(default = "default_max_depth")]
    pub max_depth: usize,
    /// Maximum list items shown inline before summarizing as `[N items]` (default: 4).
    #[serde(default = "default_max_list_items")]
    pub max_list_items: usize,
    /// Include inline `style { ... }` key/value summaries (default: true).
    #[serde(default = "default_true")]
    pub include_styles: bool,
    /// Include inline element `(k: v)` args (default: true).
    #[serde(default = "default_true")]
    pub include_args: bool,
}

fn default_max_depth() -> usize {
    2
}
fn default_max_list_items() -> usize {
    4
}
fn default_true() -> bool {
    true
}

impl Default for OutlineOptions {
    fn default() -> Self {
        Self {
            focus: None,
            max_depth: default_max_depth(),
            max_list_items: default_max_list_items(),
            include_styles: true,
            include_args: true,
        }
    }
}

/// Compressed AST outline result returned to Studio, HTTP clients, and MCP agents.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AstOutline {
    pub entry: String,
    pub target: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub focus: Option<String>,
    pub raw_chars: usize,
    pub outline_chars: usize,
    pub component_count: usize,
    pub token_count: usize,
    pub matched_focus_count: usize,
    pub text: String,
}

/// Produce an ultra-compact, directly addressable AST outline for `graph`.
pub fn outline_graph(graph: &PcGraph, opts: &OutlineOptions) -> Result<AstOutline, String> {
    let doc = graph.entry_doc()?;
    let target = doc.effective_target().to_string();
    let iface = infer_graph_interface(graph)?;
    let raw_chars = crate::serialize_document(doc).len();

    let focus_low = opts
        .focus
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_ascii_lowercase);

    let mut out = String::new();
    let _ = writeln!(out, "# {} [target: {}]", graph.entry, target);

    // 1. Imports
    if !doc.imports.is_empty() {
        let imps: Vec<String> = doc
            .imports
            .iter()
            .map(|i| format!("{} as {}", i.path, i.namespace))
            .collect();
        let _ = writeln!(out, "imports: {}", imps.join(", "));
    }

    // 2. Visible tokens (compact 1-line summary or full list if small)
    if !iface.tokens.is_empty() {
        let max_toks = if focus_low.is_some() { 16 } else { 12 };
        let shown: Vec<String> = iface
            .tokens
            .iter()
            .take(max_toks)
            .map(|t| format!("{}={}", t.name, compact_json_val(&t.value)))
            .collect();
        let more = if iface.tokens.len() > max_toks {
            format!(" (+{} more)", iface.tokens.len() - max_toks)
        } else {
            String::new()
        };
        let _ = writeln!(out, "tokens ({}): {}{}", iface.tokens.len(), shown.join("  "), more);
    }

    // 3. Named transitions
    if !iface.named_transitions.is_empty() {
        let _ = writeln!(out, "transitions: {}", iface.named_transitions.join(", "));
    }

    // 4. Local style mixins
    if !doc.styles.is_empty() {
        let names: Vec<String> = doc
            .styles
            .iter()
            .filter_map(|s| s.name.clone())
            .collect();
        if !names.is_empty() {
            let _ = writeln!(out, "mixins: {}", names.join(", "));
        }
    }

    // 5. Components
    let mut matched_focus_count = 0usize;
    if !doc.components.is_empty() {
        let _ = writeln!(out, "components ({}):", doc.components.len());
        for comp in &doc.components {
            let comp_iface = iface.components.iter().find(|c| c.name == comp.name && c.file == graph.entry);
            let comp_matches = focus_low
                .as_deref()
                .map(|q| component_matches_query(comp, q))
                .unwrap_or(false);
            if comp_matches {
                matched_focus_count += 1;
            }

            // If a focus filter is active and this component does NOT match, collapse to a crisp 1-line entry
            if focus_low.is_some() && !comp_matches {
                let vis = if comp.is_public { "pub " } else { "" };
                let root_tag = comp
                    .render
                    .as_ref()
                    .map(|r| format!(" -> {}#{}", r.tag, r.id))
                    .unwrap_or_default();
                let _ = writeln!(out, "  {vis}{}{root_tag} [collapsed]", comp.name);
                continue;
            }

            let vis = if comp.is_public { "pub " } else { "" };
            let id_ann = comp
                .doc
                .as_ref()
                .and_then(|d| d.string_annotation("id"))
                .map(|s| format!(" @id(\"{s}\")"))
                .unwrap_or_default();
            let _ = writeln!(out, "  {vis}{}{id_ann}", comp.name);

            // Compact props with inferred types & bounds
            if let Some(ci) = comp_iface {
                if !ci.props.is_empty() {
                    let prop_strs: Vec<String> = ci
                        .props
                        .iter()
                        .map(|p| {
                            let mut s = format!("{}:{}", p.id, p.type_name);
                            if let (Some(lo), Some(hi)) = (p.constraints.min, p.constraints.max) {
                                let _ = write!(s, "[{}..{}]", fmt_num(lo), fmt_num(hi));
                            }
                            if let Some(ref dv) = p.default_value {
                                let _ = write!(s, "={}", compact_json_val(dv));
                            }
                            s
                        })
                        .collect();
                    let _ = writeln!(out, "    props: {}", prop_strs.join(", "));
                }
                if !ci.variants.is_empty() {
                    let v_strs: Vec<String> = ci
                        .variants
                        .iter()
                        .map(|v| match v {
                            crate::infer::InferredVariant::Boolean { name, .. } => name.clone(),
                            crate::infer::InferredVariant::Exclusive { group, states, .. } => {
                                format!("{group}=({})", states.join("|"))
                            }
                        })
                        .collect();
                    let _ = writeln!(out, "    variants: {}", v_strs.join(", "));
                }
                if !ci.slots.is_empty() {
                    let s_strs: Vec<String> = ci.slots.iter().map(|s| s.name.clone()).collect();
                    let _ = writeln!(out, "    slots: {}", s_strs.join(", "));
                }
            }

            if let Some(ref render) = comp.render {
                let effective_depth = if comp_matches {
                    opts.max_depth.max(6)
                } else {
                    opts.max_depth
                };
                write_element_outline(
                    render,
                    4,
                    0,
                    effective_depth,
                    focus_low.as_deref(),
                    opts,
                    &mut out,
                );
            }
        }
    }

    // 6. Standalone frames
    if !doc.frames.is_empty() {
        let _ = writeln!(out, "frames ({}):", doc.frames.len());
        for frame in &doc.frames {
            let matches = focus_low
                .as_deref()
                .map(|q| element_tree_matches_query(frame, q))
                .unwrap_or(false);
            if matches {
                matched_focus_count += 1;
            }
            if focus_low.is_some() && !matches {
                let _ = writeln!(out, "  {}#{} [collapsed]", frame.tag, frame.id);
                continue;
            }
            let effective_depth = if matches {
                opts.max_depth.max(6)
            } else {
                opts.max_depth
            };
            write_element_outline(
                frame,
                2,
                0,
                effective_depth,
                focus_low.as_deref(),
                opts,
                &mut out,
            );
        }
    }

    let outline_chars = out.len();
    Ok(AstOutline {
        entry: graph.entry.clone(),
        target,
        focus: opts.focus.clone(),
        raw_chars,
        outline_chars,
        component_count: doc.components.len(),
        token_count: iface.tokens.len(),
        matched_focus_count,
        text: out,
    })
}

fn component_matches_query(comp: &ComponentDecl, q: &str) -> bool {
    if comp.name.to_ascii_lowercase().contains(q) || comp.id.to_ascii_lowercase() == q {
        return true;
    }
    if let Some(ref doc) = comp.doc {
        if let Some(id_ann) = doc.string_annotation("id") {
            if id_ann.to_ascii_lowercase().contains(q) {
                return true;
            }
        }
    }
    if comp.all_props().iter().any(|(_, p)| p.name.to_ascii_lowercase().contains(q)) {
        return true;
    }
    comp.render
        .as_ref()
        .map(|r| element_tree_matches_query(r, q))
        .unwrap_or(false)
}

fn element_matches_directly(el: &ElementNode, q: &str) -> bool {
    if el.id.to_ascii_lowercase() == q || el.tag.to_ascii_lowercase().contains(q) {
        return true;
    }
    if let Some(ref name) = el.name {
        if name.to_ascii_lowercase().contains(q) {
            return true;
        }
    }
    for (k, v) in &el.args {
        if k == "name" || k == "label" || k == "part" {
            if let Some(s) = v.as_str_like() {
                if s.to_ascii_lowercase().contains(q) {
                    return true;
                }
            }
        }
    }
    false
}

fn element_tree_matches_query(el: &ElementNode, q: &str) -> bool {
    if element_matches_directly(el, q) {
        return true;
    }
    for child in &el.children {
        match child {
            ChildNode::Element(c) if element_tree_matches_query(c, q) => return true,
            ChildNode::Text { id, name, value, .. } => {
                if id.to_ascii_lowercase() == q
                    || name
                        .as_deref()
                        .map(|n| n.to_ascii_lowercase().contains(q))
                        .unwrap_or(false)
                    || value
                        .as_str_like()
                        .map(|s| s.to_ascii_lowercase().contains(q))
                        .unwrap_or(false)
                {
                    return true;
                }
            }
            ChildNode::Slot { name, children, .. } | ChildNode::Insert { name, children, .. } => {
                if name.to_ascii_lowercase().contains(q) {
                    return true;
                }
                for nested in children {
                    if let ChildNode::Element(c) = nested {
                        if element_tree_matches_query(c, q) {
                            return true;
                        }
                    }
                }
            }
            _ => {}
        }
    }
    false
}

fn write_element_outline(
    el: &ElementNode,
    indent: usize,
    depth: usize,
    max_depth: usize,
    focus_low: Option<&str>,
    opts: &OutlineOptions,
    out: &mut String,
) {
    let pad = " ".repeat(indent);
    let tag = match &el.namespace {
        Some(ns) => format!("{ns}.{}", el.tag),
        None => el.tag.clone(),
    };
    let name_part = el
        .name
        .as_deref()
        .map(|n| format!(" {n}"))
        .unwrap_or_default();

    let mut line = format!("{pad}{tag}#{}{name_part}", el.id);

    if opts.include_args && !el.args.is_empty() {
        let arg_limit = if focus_low.is_some() { 12 } else { 6 };
        let args: Vec<String> = el
            .args
            .iter()
            .take(arg_limit)
            .map(|(k, v)| format!("{k}:{}", compact_expr(v, opts.max_list_items)))
            .collect();
        let extra = if el.args.len() > arg_limit {
            format!(", +{}", el.args.len() - arg_limit)
        } else {
            String::new()
        };
        let _ = write!(line, " ({}{})", args.join(", "), extra);
    }

    if opts.include_styles && !el.styles.is_empty() {
        let mut style_parts = Vec::new();
        for st in &el.styles {
            let prefix = if st.variant_combos.is_empty() {
                String::new()
            } else {
                let combos: Vec<String> = st
                    .variant_combos
                    .iter()
                    .map(|c| c.join("+"))
                    .collect();
                format!("@{} ", combos.join(","))
            };
            let decls: Vec<String> = st
                .declarations
                .iter()
                .map(|d| format!("{}:{}", d.name, compact_expr(&d.value, opts.max_list_items)))
                .collect();
            if !decls.is_empty() {
                style_parts.push(format!("{prefix}{{{}}}", decls.join(", ")));
            }
        }
        if !style_parts.is_empty() {
            let _ = write!(line, " {}", style_parts.join(" "));
        }
    }

    if depth >= max_depth && !el.children.is_empty() {
        let preview: Vec<String> = el
            .children
            .iter()
            .take(5)
            .map(|c| match c {
                ChildNode::Element(ce) => match &ce.name {
                    Some(n) => format!("{n}#{}", ce.id),
                    None => format!("{}#{}", ce.tag, ce.id),
                },
                ChildNode::Text { id, .. } => format!("text#{id}"),
                ChildNode::Slot { name, .. } => format!("slot:{name}"),
                ChildNode::Insert { name, .. } => format!("insert:{name}"),
            })
            .collect();
        let more = if el.children.len() > 5 { ", ..." } else { "" };
        let _ = writeln!(
            out,
            "{line} [{} children: {}{}]",
            el.children.len(),
            preview.join(", "),
            more
        );
        return;
    }

    let _ = writeln!(out, "{line}");

    // When a focus query is active inside a container with many children (e.g. a 6-scene Book),
    // collapse non-matching sibling branches to 1 line so the focused branch gets full clarity!
    let direct_match = focus_low.map(|q| element_matches_directly(el, q)).unwrap_or(false);
    let any_child_matches = focus_low
        .map(|q| {
            el.children.iter().any(|c| match c {
                ChildNode::Element(ce) => element_tree_matches_query(ce, q),
                _ => false,
            })
        })
        .unwrap_or(false);

    for child in &el.children {
        match child {
            ChildNode::Element(ce) => {
                if let Some(q) = focus_low {
                    if !direct_match && any_child_matches && !element_tree_matches_query(ce, q) {
                        let cname = ce.name.as_deref().unwrap_or(&ce.tag);
                        let _ = writeln!(
                            out,
                            "{}{}#{} [{} children, collapsed]",
                            " ".repeat(indent + 2),
                            cname,
                            ce.id,
                            ce.children.len()
                        );
                        continue;
                    }
                }
                write_element_outline(ce, indent + 2, depth + 1, max_depth, focus_low, opts, out);
            }
            ChildNode::Text { id, name, value, .. } => {
                let n = name.as_deref().map(|s| format!(" {s}")).unwrap_or_default();
                let _ = writeln!(
                    out,
                    "{}text#{id}{n} {}",
                    " ".repeat(indent + 2),
                    compact_expr(value, opts.max_list_items)
                );
            }
            ChildNode::Slot { id, name, children, .. } => {
                let _ = writeln!(
                    out,
                    "{}slot#{id} {name} [{} fallback]",
                    " ".repeat(indent + 2),
                    children.len()
                );
            }
            ChildNode::Insert { id, name, children, .. } => {
                let _ = writeln!(
                    out,
                    "{}insert#{id} {name} [{} children]",
                    " ".repeat(indent + 2),
                    children.len()
                );
            }
        }
    }
}

fn compact_expr(expr: &Expr, max_list: usize) -> String {
    match expr {
        Expr::Number(n) => fmt_num(*n),
        Expr::Measurement { value, unit } => format!("{}{unit}", fmt_num(*value)),
        Expr::HexColor(h) => h.clone(),
        Expr::Bool(b) => b.to_string(),
        Expr::Str(s) => {
            if s.chars().count() > 28 {
                let trunc: String = s.chars().take(26).collect();
                format!("\"{trunc}…\"")
            } else {
                format!("\"{s}\"")
            }
        }
        Expr::Keyword(k) => k.clone(),
        Expr::Reference(r) => r.display(),
        Expr::Var(r) => format!("var({})", r.display()),
        Expr::Raw(r) => {
            if r.chars().count() > 28 {
                let trunc: String = r.chars().take(26).collect();
                format!("{trunc}…")
            } else {
                r.clone()
            }
        }
        Expr::Range { min, max } => format!(
            "{}..{}",
            compact_expr(min, max_list),
            compact_expr(max, max_list)
        ),
        Expr::List(items) => {
            if items.len() > max_list {
                format!("[{} items]", items.len())
            } else {
                let parts: Vec<String> = items.iter().map(|i| compact_expr(i, max_list)).collect();
                format!("[{}]", parts.join(","))
            }
        }
        Expr::Map(entries) => {
            if entries.len() > 4 {
                let keys: Vec<&str> = entries.iter().take(4).map(|(k, _)| k.as_str()).collect();
                format!("{{{}, +{} keys}}", keys.join(","), entries.len() - 4)
            } else {
                let parts: Vec<String> = entries
                    .iter()
                    .map(|(k, v)| format!("{k}:{}", compact_expr(v, max_list)))
                    .collect();
                format!("{{{}}}", parts.join(","))
            }
        }
        Expr::FunctionCall { name, args } => {
            let parts: Vec<String> = args
                .iter()
                .take(3)
                .map(|a| compact_expr(&a.value, max_list))
                .collect();
            format!("{name}({})", parts.join(","))
        }
        Expr::Spaced(items) => items
            .iter()
            .take(4)
            .map(|i| compact_expr(i, max_list))
            .collect::<Vec<_>>()
            .join(" "),
        Expr::Comma(items) => items
            .iter()
            .take(4)
            .map(|i| compact_expr(i, max_list))
            .collect::<Vec<_>>()
            .join(","),
    }
}

fn compact_json_val(v: &serde_json::Value) -> String {
    match v {
        serde_json::Value::String(s) => {
            if s.chars().count() > 24 {
                let trunc: String = s.chars().take(22).collect();
                format!("\"{trunc}…\"")
            } else {
                s.clone()
            }
        }
        serde_json::Value::Number(n) => n.to_string(),
        serde_json::Value::Bool(b) => b.to_string(),
        serde_json::Value::Array(a) => format!("[{}]", a.len()),
        serde_json::Value::Object(m) => format!("{{{} keys}}", m.len()),
        serde_json::Value::Null => "null".to_string(),
    }
}

fn fmt_num(n: f64) -> String {
    if (n - n.round()).abs() < 1e-6 {
        format!("{}", n.round() as i64)
    } else {
        let s = format!("{n:.4}");
        s.trim_end_matches('0').trim_end_matches('.').to_string()
    }
}
