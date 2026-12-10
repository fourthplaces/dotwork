//! Target-agnostic Paperclip AST Source Map (`PcSourceMap`).
//!
//! Maps compact runtime `data-pc-id` tokens (`"<file>#<ast_id>"`) back to exact `.pc` AST
//! expressions, line/column spans, semantic layer names, AST parent chains, referenced design
//! tokens, and workspace-wide component reuse counts.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::ast::{
    ChildNode, ComponentDecl, Document, ElementNode, Expr, StyleBlock, VariantKind,
};
use crate::semantic::resolve_relative_path;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PcSourceSpan {
    pub start: usize,
    pub end: usize,
    pub start_line: usize,
    pub start_col: usize,
    pub end_line: usize,
    pub end_col: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PcInstanceTarget {
    pub file: String,
    pub component: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PcSourceMapEntry {
    /// Canonical source-map key (`"<file>#<node_id>"`), matching `data-pc-id`.
    pub id: String,
    pub node_id: String,
    pub file: String,
    pub component: String,
    /// Human-readable semantic layer name (prefers component name over generic `root`).
    pub layer_name: String,
    /// `true` for component roots, named layers, and component instances; `false` for bare unnamed
    /// structural wrappers like `div` so UI breadcrumbs stay clean and semantic.
    pub is_meaningful_layer: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub raw_name: Option<String>,
    /// `"element"` | `"instance"` | `"text"` | `"slot"` | `"insert"`
    pub kind: String,
    pub tag: String,
    pub span: PcSourceSpan,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub instance_of: Option<PcInstanceTarget>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tokens: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub variants: Vec<String>,
    /// Canonical `"<file>#<MixinName>"` keys of `public style` / `style` mixins extended by this node.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub style_mixins: Vec<String>,
    /// Exact verbatim `.pc` expression sliced from source at `span.start..span.end`.
    pub expression: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PcSourceMap {
    pub version: u32,
    pub files: Vec<String>,
    pub nodes: BTreeMap<String, PcSourceMapEntry>,
    /// Workspace-wide reuse counts keyed by `"<file>#<ComponentName>"`.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub component_reuse_counts: BTreeMap<String, usize>,
    /// Workspace-wide reuse counts keyed by `"<file>#<StyleMixinName>"`.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub style_mixin_reuse_counts: BTreeMap<String, usize>,
}

impl PcSourceMap {
    /// Walk `parent_id` pointers up the Paperclip AST graph starting at `id`.
    pub fn ancestors<'a>(&'a self, id: &str) -> Vec<&'a PcSourceMapEntry> {
        let mut out = Vec::new();
        let mut seen = BTreeSet::new();
        let mut cur = Some(id);
        while let Some(key) = cur {
            if !seen.insert(key) {
                break;
            }
            let Some(entry) = self.nodes.get(key) else {
                break;
            };
            out.push(entry);
            cur = entry.parent_id.as_deref();
        }
        out
    }

    pub fn reuse_count(&self, file: &str, component: &str) -> usize {
        self.component_reuse_counts
            .get(&format!("{file}#{component}"))
            .copied()
            .unwrap_or(0)
    }

    pub fn style_mixin_reuse_count(&self, file: &str, mixin_name: &str) -> usize {
        self.style_mixin_reuse_counts
            .get(&format!("{file}#{mixin_name}"))
            .copied()
            .unwrap_or(0)
    }
}

fn line_col_at(source: &str, byte_offset: usize) -> (usize, usize) {
    let clamped = byte_offset.min(source.len());
    let mut line = 1usize;
    let mut col = 1usize;
    for (idx, ch) in source.char_indices() {
        if idx >= clamped {
            break;
        }
        if ch == '\n' {
            line += 1;
            col = 1;
        } else {
            col += 1;
        }
    }
    (line, col)
}

fn make_source_span(source: &str, start: usize, end: usize, fallback_line: usize, fallback_col: usize) -> PcSourceSpan {
    let clamped_start = start.min(source.len());
    let clamped_end = end.max(clamped_start).min(source.len());
    let (start_line, start_col) = if clamped_start > 0 || fallback_line == 0 {
        line_col_at(source, clamped_start)
    } else {
        (fallback_line.max(1), fallback_col.max(1))
    };
    let (end_line, end_col) = line_col_at(source, clamped_end);
    PcSourceSpan {
        start: clamped_start,
        end: clamped_end,
        start_line,
        start_col,
        end_line,
        end_col,
    }
}

fn slice_expression(source: &str, start: usize, end: usize) -> String {
    let s = start.min(source.len());
    let e = end.max(s).min(source.len());
    if !source.is_char_boundary(s) || !source.is_char_boundary(e) {
        return String::new();
    }
    let raw = source[s..e].trim();
    const MAX_CHARS: usize = 900;
    if raw.chars().count() <= MAX_CHARS {
        raw.to_string()
    } else {
        let mut head: String = raw.chars().take(MAX_CHARS).collect();
        head.push_str("\n  // … (truncated)");
        head
    }
}

fn collect_tokens_from_expr(expr: &Expr, out: &mut BTreeSet<String>) {
    match expr {
        Expr::Reference(r) if r.segments.len() >= 2 => {
            out.insert(r.segments.join("."));
        }
        Expr::Var(r) => {
            out.insert(r.segments.join("."));
        }
        Expr::FunctionCall { name, args } => {
            if name == "var" {
                for a in args {
                    if let Expr::Reference(r) = &a.value {
                        out.insert(r.segments.join("."));
                    }
                }
            }
            for a in args {
                collect_tokens_from_expr(&a.value, out);
            }
        }
        Expr::List(items) | Expr::Spaced(items) | Expr::Comma(items) => {
            for item in items {
                collect_tokens_from_expr(item, out);
            }
        }
        Expr::Map(entries) => {
            for (_, v) in entries {
                collect_tokens_from_expr(v, out);
            }
        }
        _ => {}
    }
}

fn collect_tokens_from_styles(styles: &[StyleBlock], out: &mut BTreeSet<String>) {
    for sb in styles {
        for ext in &sb.extends {
            out.insert(ext.segments.join("."));
        }
        for decl in &sb.declarations {
            collect_tokens_from_expr(&decl.value, out);
        }
        collect_tokens_from_styles(&sb.nested_styles, out);
    }
}

fn collect_style_mixins_from_styles(
    file: &str,
    import_map: &BTreeMap<String, String>,
    styles: &[StyleBlock],
    out: &mut BTreeSet<String>,
    reuse_counts: &mut BTreeMap<String, usize>,
) {
    for sb in styles {
        for ext in &sb.extends {
            let key = if ext.segments.len() >= 2 {
                let ns = &ext.segments[0];
                let name = ext.segments[1..].join(".");
                if let Some(target_file) = import_map.get(ns) {
                    format!("{target_file}#{name}")
                } else {
                    format!("{file}#{}", ext.segments.join("."))
                }
            } else if let Some(name) = ext.segments.first() {
                format!("{file}#{name}")
            } else {
                continue;
            };
            if out.insert(key.clone()) {
                *reuse_counts.entry(key).or_insert(0) += 1;
            }
        }
        collect_style_mixins_from_styles(file, import_map, &sb.nested_styles, out, reuse_counts);
    }
}

fn is_generic_root_name(name: &str) -> bool {
    matches!(name.trim().to_ascii_lowercase().as_str(), "root" | "container" | "wrapper")
}

fn component_variant_names(comp: &ComponentDecl) -> Vec<String> {
    comp.variants
        .iter()
        .map(|v| match &v.kind {
            VariantKind::Boolean { name, .. } => name.clone(),
            VariantKind::Exclusive { group, .. } => group.clone(),
        })
        .collect()
}

fn is_component_call(el: &ElementNode, local_components: &BTreeSet<String>) -> bool {
    el.namespace.is_some()
        || local_components.contains(&el.tag)
        || el
            .tag
            .chars()
            .next()
            .is_some_and(|c| c.is_ascii_uppercase())
}

#[allow(clippy::too_many_arguments)]
fn walk_element(
    file: &str,
    source: &str,
    comp_name: &str,
    comp_variants: &[String],
    el: &ElementNode,
    is_root: bool,
    parent_key: Option<&str>,
    import_map: &BTreeMap<String, String>,
    local_components: &BTreeSet<String>,
    nodes: &mut BTreeMap<String, PcSourceMapEntry>,
    reuse_counts: &mut BTreeMap<String, usize>,
    style_mixin_reuse_counts: &mut BTreeMap<String, usize>,
) {
    let key = format!("{file}#{}", el.id);
    let is_inst = !is_root && is_component_call(el, local_components);
    let instance_of = if is_inst {
        let target_file = match el.namespace.as_deref() {
            Some(ns) => import_map
                .get(ns)
                .cloned()
                .unwrap_or_else(|| file.to_string()),
            None => file.to_string(),
        };
        *reuse_counts
            .entry(format!("{target_file}#{}", el.tag))
            .or_insert(0) += 1;
        Some(PcInstanceTarget {
            file: target_file,
            component: el.tag.clone(),
        })
    } else {
        None
    };

    let raw_name = el.name.clone().filter(|s| !s.trim().is_empty());
    let (layer_name, is_meaningful_layer) = if is_root {
        let label = match raw_name.as_deref() {
            Some(n) if !is_generic_root_name(n) => format!("{comp_name} ({n})"),
            _ => comp_name.to_string(),
        };
        (label, true)
    } else if is_inst {
        let label = match raw_name.as_deref() {
            Some(n) if n != el.tag => format!("{n} · {}", el.tag),
            _ => el.tag.clone(),
        };
        (label, true)
    } else if let Some(ref n) = raw_name {
        (n.clone(), true)
    } else {
        (el.tag.clone(), false)
    };

    let mut token_set = BTreeSet::new();
    collect_tokens_from_styles(&el.styles, &mut token_set);
    for (_, arg_expr) in &el.args {
        collect_tokens_from_expr(arg_expr, &mut token_set);
    }
    let mut style_mixin_set = BTreeSet::new();
    collect_style_mixins_from_styles(
        file,
        import_map,
        &el.styles,
        &mut style_mixin_set,
        style_mixin_reuse_counts,
    );

    let span = make_source_span(source, el.span.start, el.span.end, el.span.line, el.span.col);
    let expression = slice_expression(source, span.start, span.end);

    nodes.insert(
        key.clone(),
        PcSourceMapEntry {
            id: key.clone(),
            node_id: el.id.clone(),
            file: file.to_string(),
            component: comp_name.to_string(),
            layer_name,
            is_meaningful_layer,
            raw_name,
            kind: if is_inst { "instance" } else { "element" }.to_string(),
            tag: el.tag.clone(),
            span,
            parent_id: parent_key.map(str::to_string),
            instance_of,
            tokens: token_set.into_iter().collect(),
            variants: if is_root {
                comp_variants.to_vec()
            } else {
                Vec::new()
            },
            style_mixins: style_mixin_set.into_iter().collect(),
            expression,
        },
    );

    walk_children(
        file,
        source,
        comp_name,
        comp_variants,
        &el.children,
        &key,
        import_map,
        local_components,
        nodes,
        reuse_counts,
        style_mixin_reuse_counts,
    );
}

#[allow(clippy::too_many_arguments)]
fn walk_children(
    file: &str,
    source: &str,
    comp_name: &str,
    comp_variants: &[String],
    children: &[ChildNode],
    parent_key: &str,
    import_map: &BTreeMap<String, String>,
    local_components: &BTreeSet<String>,
    nodes: &mut BTreeMap<String, PcSourceMapEntry>,
    reuse_counts: &mut BTreeMap<String, usize>,
    style_mixin_reuse_counts: &mut BTreeMap<String, usize>,
) {
    for child in children {
        match child {
            ChildNode::Element(el) => walk_element(
                file,
                source,
                comp_name,
                comp_variants,
                el,
                false,
                Some(parent_key),
                import_map,
                local_components,
                nodes,
                reuse_counts,
                style_mixin_reuse_counts,
            ),
            ChildNode::Text {
                id,
                name,
                styles,
                span,
                ..
            } => {
                let key = format!("{file}#{id}");
                let mut token_set = BTreeSet::new();
                collect_tokens_from_styles(styles, &mut token_set);
                let mut style_mixin_set = BTreeSet::new();
                collect_style_mixins_from_styles(
                    file,
                    import_map,
                    styles,
                    &mut style_mixin_set,
                    style_mixin_reuse_counts,
                );
                let src_span = make_source_span(source, span.start, span.end, span.line, span.col);
                let expression = slice_expression(source, src_span.start, src_span.end);
                let raw_name = name.clone().filter(|s| !s.trim().is_empty());
                let layer_name = raw_name.clone().unwrap_or_else(|| "text".to_string());
                nodes.insert(
                    key.clone(),
                    PcSourceMapEntry {
                        id: key,
                        node_id: id.clone(),
                        file: file.to_string(),
                        component: comp_name.to_string(),
                        layer_name,
                        is_meaningful_layer: raw_name.is_some(),
                        raw_name,
                        kind: "text".to_string(),
                        tag: "text".to_string(),
                        span: src_span,
                        parent_id: Some(parent_key.to_string()),
                        instance_of: None,
                        tokens: token_set.into_iter().collect(),
                        variants: Vec::new(),
                        style_mixins: style_mixin_set.into_iter().collect(),
                        expression,
                    },
                );
            }
            ChildNode::Slot {
                id,
                name,
                styles,
                children: slot_children,
                span,
            } => {
                let key = format!("{file}#{id}");
                let mut token_set = BTreeSet::new();
                collect_tokens_from_styles(styles, &mut token_set);
                let mut style_mixin_set = BTreeSet::new();
                collect_style_mixins_from_styles(
                    file,
                    import_map,
                    styles,
                    &mut style_mixin_set,
                    style_mixin_reuse_counts,
                );
                let src_span = make_source_span(source, span.start, span.end, span.line, span.col);
                let expression = slice_expression(source, src_span.start, src_span.end);
                nodes.insert(
                    key.clone(),
                    PcSourceMapEntry {
                        id: key.clone(),
                        node_id: id.clone(),
                        file: file.to_string(),
                        component: comp_name.to_string(),
                        layer_name: format!("slot {name}"),
                        is_meaningful_layer: true,
                        raw_name: Some(name.clone()),
                        kind: "slot".to_string(),
                        tag: "slot".to_string(),
                        span: src_span,
                        parent_id: Some(parent_key.to_string()),
                        instance_of: None,
                        tokens: token_set.into_iter().collect(),
                        variants: Vec::new(),
                        style_mixins: style_mixin_set.into_iter().collect(),
                        expression,
                    },
                );
                walk_children(
                    file,
                    source,
                    comp_name,
                    comp_variants,
                    slot_children,
                    &key,
                    import_map,
                    local_components,
                    nodes,
                    reuse_counts,
                    style_mixin_reuse_counts,
                );
            }
            ChildNode::Insert {
                id,
                name,
                children: insert_children,
                span,
            } => {
                let key = format!("{file}#{id}");
                let src_span = make_source_span(source, span.start, span.end, span.line, span.col);
                let expression = slice_expression(source, src_span.start, src_span.end);
                nodes.insert(
                    key.clone(),
                    PcSourceMapEntry {
                        id: key.clone(),
                        node_id: id.clone(),
                        file: file.to_string(),
                        component: comp_name.to_string(),
                        layer_name: format!("insert {name}"),
                        is_meaningful_layer: true,
                        raw_name: Some(name.clone()),
                        kind: "insert".to_string(),
                        tag: "insert".to_string(),
                        span: src_span,
                        parent_id: Some(parent_key.to_string()),
                        instance_of: None,
                        tokens: Vec::new(),
                        variants: Vec::new(),
                        style_mixins: Vec::new(),
                        expression,
                    },
                );
                walk_children(
                    file,
                    source,
                    comp_name,
                    comp_variants,
                    insert_children,
                    &key,
                    import_map,
                    local_components,
                    nodes,
                    reuse_counts,
                    style_mixin_reuse_counts,
                );
            }
        }
    }
}

/// Build a workspace-wide [`PcSourceMap`] across all parsed `.pc` documents and their raw sources.
pub fn build_workspace_source_map(docs: &BTreeMap<String, (Document, String)>) -> PcSourceMap {
    let mut nodes: BTreeMap<String, PcSourceMapEntry> = BTreeMap::new();
    let mut reuse_counts: BTreeMap<String, usize> = BTreeMap::new();
    let mut style_mixin_reuse_counts: BTreeMap<String, usize> = BTreeMap::new();
    let mut files: Vec<String> = Vec::with_capacity(docs.len());

    for (file, (doc, source)) in docs {
        files.push(file.clone());
        let mut import_map: BTreeMap<String, String> = BTreeMap::new();
        for imp in &doc.imports {
            let resolved = resolve_relative_path(file, &imp.path);
            if !imp.namespace.is_empty() {
                import_map.insert(imp.namespace.clone(), resolved);
            }
        }
        let local_components: BTreeSet<String> =
            doc.components.iter().map(|c| c.name.clone()).collect();

        for comp in &doc.components {
            if let Some(ref root) = comp.render {
                let variants = component_variant_names(comp);
                walk_element(
                    file,
                    source,
                    &comp.name,
                    &variants,
                    root,
                    true,
                    None,
                    &import_map,
                    &local_components,
                    &mut nodes,
                    &mut reuse_counts,
                    &mut style_mixin_reuse_counts,
                );
            }
        }
    }

    PcSourceMap {
        version: 1,
        files,
        nodes,
        component_reuse_counts: reuse_counts,
        style_mixin_reuse_counts,
    }
}
