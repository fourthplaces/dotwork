//! Bidirectional Paperclip (`.pc`) <-> Constrained HTML + Tailwind Lens.
//!
//! Enables AI agents (and humans) to edit an *existing* `.pc` component in familiar
//! HTML + Tailwind without losing `.pc`-only constructs (`@frame`, `implements`, `style extends`,
//! `transition` / `blend` motion tracks, `script`, custom GPU engine mounts, `style "::pseudo"`,
//! top-level shared `style` mixins, or sibling components):
//!
//! 1. **Forward Lens (`project_pc_to_html_lens`)**:
//!    Projects a `.pc` component into constrained HTML + Tailwind with `data-pc-id="<source_id>"`
//!    stamped on every element, slot, and opaque non-HTML anchor (`<pc-node>`).
//! 2. **Backward Projection (`apply_html_lens_to_pc`)**:
//!    Reconciles the edited HTML + Tailwind against the original `.pc` AST by `data-pc-id`,
//!    mutating only what changed and preserving untouched `.pc` metadata, mixins, motion,
//!    and custom engine mounts, then serializes via `paperclip::serialize_document`.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use paperclip::graft::{merge_pc_documents, DocumentMergeConflict};
use paperclip::{
    parse_document, serialize_document, ChildNode, ComponentDecl, Decl, Document, ElementNode,
    Expr, ImportDecl, MutationOp, PropDecl, RefPath, Span, StyleBlock, VariantDecl, VariantKind,
};
use serde::{Deserialize, Serialize};

use crate::import::{
    decode_element_styles_for_lens, default_for_prop_for_lens, format_expr_compact,
    parse_html_nodes_for_lens, parse_prop_interpolation_for_lens, to_camel_case_for_lens,
    ImportDiagnostic, ImportOptions, LensHtmlElement, LensHtmlNode, SnappedToken,
};

/// Result of projecting an existing `.pc` component to an editable HTML + Tailwind lens.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LensProjection {
    pub component_name: String,
    pub html: String,
    pub base_hash: String,
    pub node_count: usize,
    pub opaque_anchors: Vec<String>,
    pub preserved_features: Vec<String>,
}

/// Summary of the surgical diff projected from edited HTML + Tailwind back onto `.pc`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LensDiffSummary {
    pub nodes_preserved: usize,
    pub nodes_modified: usize,
    pub nodes_added: usize,
    pub nodes_removed: usize,
    pub opaque_nodes_preserved: usize,
    pub variants_added: Vec<String>,
    pub props_added: Vec<String>,
    pub preserved_pc_features: Vec<String>,
}

/// Result of projecting edited HTML + Tailwind back onto an existing `.pc` file.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LensApplyResult {
    pub component_name: String,
    pub pc_source: String,
    pub diff: LensDiffSummary,
    pub snapped_tokens: Vec<SnappedToken>,
    pub unmapped_classes: Vec<String>,
    pub diagnostics: Vec<ImportDiagnostic>,
    pub has_errors: bool,
}

/// Result of diffing an edited Lens HTML snapshot against its base `.pc` into granular
/// algebraically invertible [`paperclip::MutationOp`]s for `SessionReconciler` (live locks,
/// drag leases, commutative stale-`base_rev` merge, and per-actor selective Undo).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LensOpsResult {
    pub component_name: String,
    pub desired_pc: String,
    pub ops: Vec<MutationOp>,
    pub used_component_fallback: bool,
    pub diff: LensDiffSummary,
    pub snapped_tokens: Vec<SnappedToken>,
    pub unmapped_classes: Vec<String>,
    pub diagnostics: Vec<ImportDiagnostic>,
    pub has_errors: bool,
}

/// Result of 3-way base-aware Lens reconciliation against a concurrently edited `.pc` file.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LensThreeWayResult {
    pub component_name: String,
    pub pc_source: String,
    pub merged_three_way: bool,
    pub conflicts: Vec<DocumentMergeConflict>,
    pub mutation_ops: Vec<MutationOp>,
    pub used_component_fallback: bool,
    pub diff: LensDiffSummary,
    pub snapped_tokens: Vec<SnappedToken>,
    pub unmapped_classes: Vec<String>,
    pub diagnostics: Vec<ImportDiagnostic>,
    pub has_errors: bool,
}

/// Deterministic 64-bit FNV-1a hex fingerprint of a `.pc` source document (CRLF-normalized).
pub fn compute_lens_base_hash(pc_source: &str) -> String {
    let mut hash: u64 = 0xcbf29ce484222325;
    for byte in pc_source.bytes() {
        if byte == b'\r' {
            continue;
        }
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x100000001b3);
    }
    format!("{hash:016x}")
}

/// Extract `base-hash: <16-hex>` embedded in a projected Lens HTML header comment, if present.
pub fn extract_lens_base_hash(edited_html: &str) -> Option<String> {
    let marker = "base-hash:";
    let idx = edited_html.find(marker)?;
    let rest = edited_html[idx + marker.len()..].trim_start();
    let hex: String = rest
        .chars()
        .take_while(|c| c.is_ascii_hexdigit())
        .collect();
    if hex.len() == 16 {
        Some(hex.to_ascii_lowercase())
    } else {
        None
    }
}

// ---------------------------------------------------------------------------
// 1. Forward Lens: `.pc` -> `data-pc-id` Constrained HTML + Tailwind
// ---------------------------------------------------------------------------

pub fn project_pc_to_html_lens(
    pc_source: &str,
    component_name: Option<&str>,
) -> Result<LensProjection, String> {
    project_pc_to_html_lens_for_path(pc_source, "lens.pc", component_name)
}

/// Forward Lens using the real workspace `file_path` so every `data-pc-id` matches
/// `parse_document(pc_source, file_path)` and `dotwork-server`'s `SessionReconciler` `FieldPath`s
/// bit-for-bit identically.
pub fn project_pc_to_html_lens_for_path(
    pc_source: &str,
    file_path: &str,
    component_name: Option<&str>,
) -> Result<LensProjection, String> {
    let doc = parse_document(pc_source, file_path)
        .map_err(|e| format!("Failed to parse .pc source: {e}"))?;

    let comp = select_component(&doc, component_name)?;
    let root = comp
        .render
        .as_ref()
        .ok_or_else(|| format!("Component `{}` has no `render` block.", comp.name))?;

    let prop_defaults: HashMap<String, String> = comp
        .props
        .iter()
        .map(|p| {
            let def = p
                .default
                .as_ref()
                .map(format_expr_compact)
                .unwrap_or_default();
            (p.name.clone(), def)
        })
        .collect();

    // Map variant arm -> Tailwind prefix (`pro` -> `tier-pro`, `compact` -> `compact`).
    let mut arm_to_prefix: HashMap<String, String> = HashMap::new();
    for v in &comp.variants {
        match &v.kind {
            VariantKind::Exclusive { group, states, .. } => {
                for arm in states {
                    arm_to_prefix.insert(arm.clone(), format!("{group}-{arm}"));
                }
            }
            VariantKind::Boolean { name, .. } => {
                arm_to_prefix.insert(name.clone(), name.clone());
            }
        }
    }

    let preserved_features = summarize_preserved_features(&doc, comp);
    let base_hash = compute_lens_base_hash(pc_source);
    let mut html = String::new();
    if !preserved_features.is_empty() {
        html.push_str(&format!(
            "<!-- Paperclip Lens for `{}` | base-hash: {} — keep `data-pc-id` intact on existing elements.\n     Preserved automatically in .pc: {} -->\n",
            comp.name,
            base_hash,
            preserved_features.join(", ")
        ));
    } else {
        html.push_str(&format!(
            "<!-- Paperclip Lens for `{}` | base-hash: {} — keep `data-pc-id` intact on existing elements. -->\n",
            comp.name, base_hash
        ));
    }

    let mut node_count = 0usize;
    let mut opaque_anchors = Vec::new();
    let is_html_target = doc.target.as_deref().unwrap_or("html") == "html";

    project_element_to_html(
        root,
        true,
        comp,
        &prop_defaults,
        &arm_to_prefix,
        is_html_target,
        0,
        &mut node_count,
        &mut opaque_anchors,
        &mut html,
    );

    Ok(LensProjection {
        component_name: comp.name.clone(),
        html,
        base_hash,
        node_count,
        opaque_anchors,
        preserved_features,
    })
}

#[allow(clippy::too_many_arguments)]
fn project_element_to_html(
    el: &ElementNode,
    is_root: bool,
    comp: &ComponentDecl,
    prop_defaults: &HashMap<String, String>,
    arm_to_prefix: &HashMap<String, String>,
    is_html_target: bool,
    indent: usize,
    node_count: &mut usize,
    opaque_anchors: &mut Vec<String>,
    out: &mut String,
) {
    *node_count += 1;
    let pad = "  ".repeat(indent);

    // Non-HTML component instances, custom engine mounts, or nodes with overrides become opaque anchors!
    let is_opaque = !is_root
        && (el.namespace.is_some()
            || !el.overrides.is_empty()
            || (is_html_target && el.tag.chars().next().is_some_and(|c| c.is_ascii_uppercase())));

    if is_opaque {
        let ref_label = match &el.namespace {
            Some(ns) => format!("{ns}.{}", el.tag),
            None => el.tag.clone(),
        };
        opaque_anchors.push(format!("{} ({ref_label})", el.id));
        out.push_str(&format!(
            "{pad}<pc-node data-pc-id=\"{}\" data-pc-ref=\"{}\" />\n",
            escape_attr(&el.id),
            escape_attr(&ref_label)
        ));
        return;
    }

    let mut attrs: Vec<(String, String)> = Vec::new();
    attrs.push(("data-pc-id".into(), el.id.clone()));

    if is_root {
        attrs.push(("data-component".into(), comp.name.clone()));
        for v in &comp.variants {
            match &v.kind {
                VariantKind::Exclusive { group, states, .. } => {
                    attrs.push((format!("data-variant-{group}"), states.join(" | ")));
                }
                VariantKind::Boolean { name, .. } => {
                    attrs.push((format!("data-variant-{name}"), "bool".into()));
                }
            }
        }
    } else if let Some(ref name) = el.name {
        attrs.push(("data-name".into(), name.clone()));
    }

    // Collect `style extends ...` names to annotate transparently.
    let mut extends_names = Vec::new();
    let mut tw_classes = Vec::new();
    let mut inline_css = Vec::new();

    for sb in &el.styles {
        if sb.pseudo.is_some() || sb.global_target.is_some() {
            // Preserved automatically on the AST node by data-pc-id.
            continue;
        }
        if sb.is_base() {
            for ext in &sb.extends {
                extends_names.push(ext.display());
            }
            project_decls_to_tailwind(&sb.declarations, None, &mut tw_classes, &mut inline_css);
        } else if sb.variant_combos.len() == 1 && sb.variant_combos[0].len() == 1 {
            let raw_var = &sb.variant_combos[0][0];
            let prefix = match raw_var.as_str() {
                "hover" => "hover".to_string(),
                "press" | "active" => "active".to_string(),
                "focus" => "focus".to_string(),
                "focusWithin" => "focus-within".to_string(),
                "disabled" => "disabled".to_string(),
                "checked" => "checked".to_string(),
                "open" => "open".to_string(),
                "dark" => "dark".to_string(),
                "light" => "light".to_string(),
                "rtl" => "rtl".to_string(),
                "reducedMotion" => "motion-reduce".to_string(),
                other => arm_to_prefix
                    .get(other)
                    .cloned()
                    .unwrap_or_else(|| other.to_string()),
            };
            project_decls_to_tailwind(
                &sb.declarations,
                Some(&prefix),
                &mut tw_classes,
                &mut inline_css,
            );
        }
    }

    if !extends_names.is_empty() {
        attrs.push(("data-pc-extends".into(), extends_names.join(" ")));
    }
    if !tw_classes.is_empty() {
        attrs.push(("class".into(), tw_classes.join(" ")));
    }
    if !inline_css.is_empty() {
        attrs.push(("style".into(), inline_css.join("; ")));
    }

    for (k, v) in &el.args {
        attrs.push((k.clone(), format_expr_compact(v)));
    }

    out.push_str(&format!("{pad}<{}", el.tag));
    for (k, v) in &attrs {
        out.push_str(&format!(" {k}=\"{}\"", escape_attr(v)));
    }

    if el.children.is_empty() {
        out.push_str(" />\n");
        return;
    }

    // Inline single text child for readability (`<h3>{title ?? "Hello"}</h3>`).
    if el.children.len() == 1 {
        if let ChildNode::Text { value, .. } = &el.children[0] {
            out.push('>');
            out.push_str(&format_text_child_for_html(value, prop_defaults));
            out.push_str(&format!("</{}>\n", el.tag));
            return;
        }
    }

    out.push_str(">\n");
    for child in &el.children {
        project_child_to_html(
            child,
            comp,
            prop_defaults,
            arm_to_prefix,
            is_html_target,
            indent + 1,
            node_count,
            opaque_anchors,
            out,
        );
    }
    out.push_str(&format!("{pad}</{}>\n", el.tag));
}

#[allow(clippy::too_many_arguments)]
fn project_child_to_html(
    child: &ChildNode,
    comp: &ComponentDecl,
    prop_defaults: &HashMap<String, String>,
    arm_to_prefix: &HashMap<String, String>,
    is_html_target: bool,
    indent: usize,
    node_count: &mut usize,
    opaque_anchors: &mut Vec<String>,
    out: &mut String,
) {
    let pad = "  ".repeat(indent);
    match child {
        ChildNode::Element(el) => project_element_to_html(
            el,
            false,
            comp,
            prop_defaults,
            arm_to_prefix,
            is_html_target,
            indent,
            node_count,
            opaque_anchors,
            out,
        ),
        ChildNode::Text { value, .. } => {
            out.push_str(&format!(
                "{pad}{}\n",
                format_text_child_for_html(value, prop_defaults)
            ));
        }
        ChildNode::Slot {
            id,
            name,
            children,
            ..
        } => {
            if children.is_empty() {
                out.push_str(&format!(
                    "{pad}<slot data-pc-id=\"{}\" name=\"{}\" />\n",
                    escape_attr(id),
                    escape_attr(name)
                ));
            } else {
                out.push_str(&format!(
                    "{pad}<slot data-pc-id=\"{}\" name=\"{}\">\n",
                    escape_attr(id),
                    escape_attr(name)
                ));
                for c in children {
                    project_child_to_html(
                        c,
                        comp,
                        prop_defaults,
                        arm_to_prefix,
                        is_html_target,
                        indent + 1,
                        node_count,
                        opaque_anchors,
                        out,
                    );
                }
                out.push_str(&format!("{pad}</slot>\n"));
            }
        }
        ChildNode::Insert { id, name, .. } => {
            opaque_anchors.push(format!("{id} (insert {name})"));
            out.push_str(&format!(
                "{pad}<pc-insert data-pc-id=\"{}\" name=\"{}\" />\n",
                escape_attr(id),
                escape_attr(name)
            ));
        }
    }
}

fn format_text_child_for_html(expr: &Expr, prop_defaults: &HashMap<String, String>) -> String {
    match expr {
        Expr::Reference(rp) | Expr::Var(rp) if rp.segments.len() == 1 => {
            let p = &rp.segments[0];
            if let Some(def) = prop_defaults.get(p).filter(|s| !s.is_empty()) {
                format!("{{{p} ?? \"{}\"}}", def.replace('"', "\\\""))
            } else {
                format!("{{{p}}}")
            }
        }
        Expr::Keyword(k) if prop_defaults.contains_key(k) => {
            if let Some(def) = prop_defaults.get(k).filter(|s| !s.is_empty()) {
                format!("{{{k} ?? \"{}\"}}", def.replace('"', "\\\""))
            } else {
                format!("{{{k}}}")
            }
        }
        Expr::Str(s) => s.clone(),
        other => format_expr_compact(other),
    }
}

// ---------------------------------------------------------------------------
// 2. Backward Projection: Edited HTML + Tailwind -> Surgical `.pc` AST Patch
// ---------------------------------------------------------------------------

pub fn apply_html_lens_to_pc(
    original_pc: &str,
    edited_html: &str,
    component_name: Option<&str>,
    options: &ImportOptions,
) -> Result<LensApplyResult, String> {
    let (_doc, res) =
        apply_html_lens_to_doc(original_pc, "lens.pc", edited_html, component_name, options)?;
    Ok(res)
}

/// Diff an edited Lens HTML snapshot against its base `.pc` source into granular, algebraically
/// invertible [`paperclip::MutationOp`]s ready for `dotwork-server`'s `SessionReconciler`
/// (giving external Claude Code / CLI / MCP edits the exact same `FieldLock`, `FieldLease`,
/// commutative stale-`base_rev` merge, and per-actor selective Undo as Studio UI edits).
pub fn diff_html_lens_to_ops(
    base_pc: &str,
    edited_html: &str,
    component_name: Option<&str>,
    options: &ImportOptions,
) -> Result<LensOpsResult, String> {
    diff_html_lens_to_ops_for_path(base_pc, "lens.pc", edited_html, component_name, options)
}

/// Same as [`diff_html_lens_to_ops`], parsing with the real workspace `file_path` so every
/// emitted `MutationOp.element_id` / `text_id` matches live `SessionReconciler` `FieldPath`s!
pub fn diff_html_lens_to_ops_for_path(
    base_pc: &str,
    file_path: &str,
    edited_html: &str,
    component_name: Option<&str>,
    options: &ImportOptions,
) -> Result<LensOpsResult, String> {
    let base_doc = parse_document(base_pc, file_path)
        .map_err(|e| format!("Failed to parse base .pc source: {e}"))?;
    let (desired_doc, applied) =
        apply_html_lens_to_doc(base_pc, file_path, edited_html, component_name, options)?;
    let (ops, used_component_fallback) =
        diff_documents_to_mutation_ops(&base_doc, &desired_doc, &applied.component_name);
    Ok(LensOpsResult {
        component_name: applied.component_name,
        desired_pc: applied.pc_source,
        ops,
        used_component_fallback,
        diff: applied.diff,
        snapped_tokens: applied.snapped_tokens,
        unmapped_classes: applied.unmapped_classes,
        diagnostics: applied.diagnostics,
        has_errors: applied.has_errors,
    })
}

/// Three-way base-aware Lens reconciliation:
/// 1. Projects `edited_html` against the `base_pc` snapshot it was originally projected from,
/// 2. Extracts granular [`paperclip::MutationOp`]s (`base_pc -> desired_pc`) for live reconcilers,
/// 3. If `current_pc` diverged concurrently (e.g. a teammate edited Studio or renamed a token
///    while the agent was editing HTML), merges `(base_pc, current_pc, desired_pc)` at
///    element & style-property granularity via [`paperclip::graft::merge_pc_documents`] —
///    preserving disjoint peer edits and surfacing true same-property collisions cleanly.
pub fn apply_html_lens_three_way(
    base_pc: &str,
    current_pc: &str,
    edited_html: &str,
    component_name: Option<&str>,
    options: &ImportOptions,
) -> Result<LensThreeWayResult, String> {
    apply_html_lens_three_way_for_path(
        base_pc,
        current_pc,
        "lens.pc",
        edited_html,
        component_name,
        options,
    )
}

/// Same as [`apply_html_lens_three_way`], parsing with the real workspace `file_path` so emitted
/// `mutation_ops` match live `dotwork-server` `FieldPath`s bit-for-bit!
pub fn apply_html_lens_three_way_for_path(
    base_pc: &str,
    current_pc: &str,
    file_path: &str,
    edited_html: &str,
    component_name: Option<&str>,
    options: &ImportOptions,
) -> Result<LensThreeWayResult, String> {
    let base_doc = parse_document(base_pc, file_path)
        .map_err(|e| format!("Failed to parse base .pc source: {e}"))?;
    let (desired_in_mem, applied) =
        apply_html_lens_to_doc(base_pc, file_path, edited_html, component_name, options)?;
    let (mutation_ops, used_component_fallback) =
        diff_documents_to_mutation_ops(&base_doc, &desired_in_mem, &applied.component_name);

    if compute_lens_base_hash(base_pc) == compute_lens_base_hash(current_pc) {
        return Ok(LensThreeWayResult {
            component_name: applied.component_name,
            pc_source: applied.pc_source,
            merged_three_way: false,
            conflicts: Vec::new(),
            mutation_ops,
            used_component_fallback,
            diff: applied.diff,
            snapped_tokens: applied.snapped_tokens,
            unmapped_classes: applied.unmapped_classes,
            diagnostics: applied.diagnostics,
            has_errors: applied.has_errors,
        });
    }

    let current_doc = parse_document(current_pc, file_path)
        .map_err(|e| format!("Failed to parse current .pc source: {e}"))?;
    let desired_doc = parse_document(&applied.pc_source, file_path)
        .map_err(|e| format!("Failed to parse desired .pc source: {e}"))?;
    let merged = merge_pc_documents(&base_doc, &current_doc, &desired_doc);
    let merged_source = serialize_document(&merged.merged);
    let has_errors = applied.has_errors || !merged.conflicts.is_empty();

    Ok(LensThreeWayResult {
        component_name: applied.component_name,
        pc_source: merged_source,
        merged_three_way: true,
        conflicts: merged.conflicts,
        mutation_ops,
        used_component_fallback,
        diff: applied.diff,
        snapped_tokens: applied.snapped_tokens,
        unmapped_classes: applied.unmapped_classes,
        diagnostics: applied.diagnostics,
        has_errors,
    })
}

fn apply_html_lens_to_doc(
    original_pc: &str,
    file_path: &str,
    edited_html: &str,
    component_name: Option<&str>,
    options: &ImportOptions,
) -> Result<(Document, LensApplyResult), String> {
    let mut doc = parse_document(original_pc, file_path)
        .map_err(|e| format!("Failed to parse original .pc source: {e}"))?;

    let mut diagnostics = Vec::new();
    let lower_html = edited_html.to_ascii_lowercase();
    if lower_html.contains("<script") || lower_html.contains("</script") {
        diagnostics.push(ImportDiagnostic {
            severity: "error".into(),
            code: "imperative-script-disallowed".into(),
            message: "Paperclip components are pure declarative UI: `<script>` is disallowed.".into(),
        });
    }

    let mut nodes = parse_html_nodes_for_lens(edited_html, &mut diagnostics);
    nodes.retain(|n| !matches!(n, LensHtmlNode::Text(t) if t.trim().is_empty()));
    let edited_root = nodes
        .into_iter()
        .find_map(|n| match n {
            LensHtmlNode::Element(el) => Some(el),
            LensHtmlNode::Text(_) => None,
        })
        .ok_or_else(|| "No root HTML element found in edited lens HTML.".to_string())?;

    // Locate target component index in `doc.components`.
    let comp_idx = {
        let target_name = component_name
            .map(str::to_string)
            .or_else(|| edited_root.attr("data-component").map(str::to_string));
        match target_name {
            Some(ref name) => doc
                .components
                .iter()
                .position(|c| c.name == *name)
                .ok_or_else(|| format!("Component `{name}` not found in original .pc file."))?,
            None => {
                if doc.components.is_empty() {
                    return Err("Original .pc file has no components.".into());
                }
                0
            }
        }
    };

    let preserved_features = summarize_preserved_features(&doc, &doc.components[comp_idx]);

    // Index every existing node in the component by `id` before mutating.
    let mut orig_elems: HashMap<String, ElementNode> = HashMap::new();
    let mut orig_inserts: HashMap<String, ChildNode> = HashMap::new();
    let mut orig_slots: HashMap<String, ChildNode> = HashMap::new();
    if let Some(ref root) = doc.components[comp_idx].render {
        index_element_tree(root, &mut orig_elems, &mut orig_slots, &mut orig_inserts);
    }
    let original_elem_ids: BTreeSet<String> = orig_elems.keys().cloned().collect();

    // Reconcile variants from `data-variant-*` on `edited_root`.
    let mut variant_arm_lookup: BTreeMap<String, String> = BTreeMap::new();
    let mut variants_added: Vec<String> = Vec::new();
    let existing_variants = doc.components[comp_idx].variants.clone();
    let mut next_variants: Vec<VariantDecl> = Vec::new();
    let mut seen_variant_keys = BTreeSet::new();

    for (k, v) in &edited_root.attrs {
        let Some(rest) = k.strip_prefix("data-variant-") else {
            continue;
        };
        let group = to_camel_case_for_lens(rest);
        if group.is_empty() {
            continue;
        }
        seen_variant_keys.insert(group.clone());
        let arms: Vec<String> = v
            .split('|')
            .map(|s| to_camel_case_for_lens(s.trim()))
            .filter(|s| !s.is_empty() && s != "bool" && s != "boolean" && s != "true")
            .collect();

        if arms.len() >= 2 {
            for arm in &arms {
                variant_arm_lookup.insert(format!("{group}-{arm}"), arm.clone());
                variant_arm_lookup.insert(format!("{rest}-{arm}"), arm.clone());
                variant_arm_lookup.insert(arm.clone(), arm.clone());
            }
            if let Some(prev) = existing_variants.iter().find(|ev| match &ev.kind {
                VariantKind::Exclusive { group: g, .. } => g == &group,
                _ => false,
            }) {
                let (prev_initial, prev_states, prev_triggers) = match &prev.kind {
                    VariantKind::Exclusive {
                        initial,
                        states,
                        triggers,
                        ..
                    } => (initial.clone(), states.clone(), triggers.clone()),
                    _ => (String::new(), Vec::new(), Vec::new()),
                };
                for a in &arms {
                    if !prev_states.contains(a) {
                        variants_added.push(format!("{group}.{a}"));
                    }
                }
                let next_initial = if arms.contains(&prev_initial) {
                    prev_initial
                } else {
                    arms[0].clone()
                };
                next_variants.push(VariantDecl {
                    id: prev.id.clone(),
                    kind: VariantKind::Exclusive {
                        group: group.clone(),
                        initial: next_initial,
                        states: arms,
                        triggers: prev_triggers,
                    },
                    span: prev.span,
                });
            } else {
                variants_added.push(format!("{group} = {}", arms.join(" | ")));
                next_variants.push(VariantDecl {
                    id: format!("v_lens_{group}"),
                    kind: VariantKind::Exclusive {
                        group: group.clone(),
                        initial: arms[0].clone(),
                        states: arms,
                        triggers: Vec::new(),
                    },
                    span: Span::default(),
                });
            }
        } else {
            variant_arm_lookup.insert(group.clone(), group.clone());
            variant_arm_lookup.insert(rest.to_string(), group.clone());
            if let Some(prev) = existing_variants.iter().find(|ev| match &ev.kind {
                VariantKind::Boolean { name, .. } => name == &group,
                _ => false,
            }) {
                next_variants.push(prev.clone());
            } else {
                variants_added.push(group.clone());
                next_variants.push(VariantDecl {
                    id: format!("v_lens_{group}"),
                    kind: VariantKind::Boolean {
                        name: group,
                        triggers: Vec::new(),
                    },
                    span: Span::default(),
                });
            }
        }
    }
    // Preserve any trigger-backed variants that weren't listed in HTML attributes.
    for ev in &existing_variants {
        let key = match &ev.kind {
            VariantKind::Boolean { name, triggers } if !triggers.is_empty() => Some(name.clone()),
            VariantKind::Exclusive { group, triggers, .. } if !triggers.is_empty() => {
                Some(group.clone())
            }
            _ => None,
        };
        if let Some(k) = key {
            if !seen_variant_keys.contains(&k) {
                next_variants.push(ev.clone());
            }
        }
    }

    let used_elem_ids: BTreeSet<String> = orig_elems.keys().cloned().collect();
    let used_elem_names: BTreeSet<String> = orig_elems
        .values()
        .filter_map(|e| e.name.clone())
        .collect();

    let mut patch_ctx = PatchCtx {
        options,
        orig_elems: &orig_elems,
        orig_slots: &orig_slots,
        orig_inserts: &orig_inserts,
        variant_arm_lookup: &variant_arm_lookup,
        referenced_props: BTreeMap::new(),
        visited_elem_ids: BTreeSet::new(),
        used_elem_ids,
        used_elem_names,
        used_tokens: false,
        snapped_tokens: Vec::new(),
        unmapped_classes: BTreeSet::new(),
        diagnostics: &mut diagnostics,
        diff: LensDiffSummary {
            variants_added,
            preserved_pc_features: preserved_features,
            ..Default::default()
        },
        new_node_counter: 0,
    };

    let patched_root = reconcile_element(&edited_root, true, &mut patch_ctx);

    // Count removed nodes from original element IDs not visited.
    for id in &original_elem_ids {
        if !patch_ctx.visited_elem_ids.contains(id) {
            patch_ctx.diff.nodes_removed += 1;
        }
    }

    // Reconcile props: preserve ALL existing props (including unwired draft string props,
    // callbacks, numbers, booleans), update defaults when referenced, and append newly added props.
    let comp = &mut doc.components[comp_idx];
    let existing_props: HashMap<String, PropDecl> = comp
        .props
        .iter()
        .map(|p| (p.name.clone(), p.clone()))
        .collect();
    let mut next_props: Vec<PropDecl> = Vec::new();
    let mut handled_props = BTreeSet::new();

    for prev in &comp.props {
        if let Some(new_def_opt) = patch_ctx.referenced_props.get(&prev.name) {
            let mut updated = prev.clone();
            if let Some(new_def) = new_def_opt {
                updated.default = Some(Expr::Str(new_def.clone()));
            }
            next_props.push(updated);
            handled_props.insert(prev.name.clone());
        } else {
            // Never silently drop an existing component prop (e.g. unwired studio draft props,
            // callbacks, or props consumed by opaque child mounts / host bindings).
            next_props.push(prev.clone());
            handled_props.insert(prev.name.clone());
        }
    }
    for (pname, def_opt) in &patch_ctx.referenced_props {
        if handled_props.contains(pname) {
            continue;
        }
        if !existing_props.contains_key(pname) {
            patch_ctx.diff.props_added.push(pname.clone());
        }
        let default_str = def_opt
            .clone()
            .unwrap_or_else(|| default_for_prop_for_lens(pname));
        next_props.push(PropDecl {
            id: format!("prop_lens_{pname}"),
            name: pname.clone(),
            optional: false,
            prop_type: Some("string".into()),
            type_expr: None,
            default: Some(Expr::Str(default_str)),
            constraints: Vec::new(),
            doc: None,
            span: Span::default(),
        });
    }

    comp.props = next_props;
    comp.variants = next_variants;
    comp.render = Some(patched_root);
    let comp_name = comp.name.clone();

    // Ensure token import exists if we introduced `t.*` token refs.
    if patch_ctx.used_tokens {
        let alias = &options.token_alias;
        if !doc.imports.iter().any(|imp| imp.namespace == *alias) {
            if let Some(ref tok_path) = options.token_import {
                doc.imports.push(ImportDecl {
                    id: format!("imp_lens_{alias}"),
                    path: tok_path.clone(),
                    namespace: alias.clone(),
                    span: Span::default(),
                });
            }
        }
    }

    let pc_source = serialize_document(&doc);
    let diff = patch_ctx.diff;
    let snapped_tokens = patch_ctx.snapped_tokens;
    let unmapped_classes = patch_ctx.unmapped_classes.into_iter().collect();
    let has_errors = diagnostics.iter().any(|d| d.severity == "error");

    Ok((
        doc,
        LensApplyResult {
            component_name: comp_name,
            pc_source,
            diff,
            snapped_tokens,
            unmapped_classes,
            diagnostics,
            has_errors,
        },
    ))
}

// ---------------------------------------------------------------------------
// 3. Granular AST Diff: `(base_doc, desired_doc) -> Vec<paperclip::MutationOp>`
// ---------------------------------------------------------------------------

fn diff_documents_to_mutation_ops(
    base_doc: &Document,
    desired_doc: &Document,
    component_name: &str,
) -> (Vec<MutationOp>, bool) {
    let mut ops = Vec::new();

    // 1. Newly introduced imports
    for imp in &desired_doc.imports {
        let existed = base_doc
            .imports
            .iter()
            .any(|b| b.namespace == imp.namespace && b.path == imp.path);
        if !existed {
            ops.push(MutationOp::EnsureImport {
                path: imp.path.clone(),
                namespace: imp.namespace.clone(),
            });
        }
    }

    let (Some(base_comp), Some(desired_comp)) = (
        base_doc.components.iter().find(|c| c.name == component_name),
        desired_doc
            .components
            .iter()
            .find(|c| c.name == component_name),
    ) else {
        return (ops, false);
    };

    // Check if structural component-level fields (added/removed props, variants, blends, transitions)
    // require a component-scoped `UpsertComponentSource` fallback.
    let props_structural_change = base_comp.props.len() != desired_comp.props.len()
        || base_comp
            .props
            .iter()
            .zip(desired_comp.props.iter())
            .any(|(a, b)| a.name != b.name || a.prop_type != b.prop_type);
    let variants_changed = base_comp.variants.len() != desired_comp.variants.len()
        || base_comp
            .variants
            .iter()
            .zip(desired_comp.variants.iter())
            .any(|(a, b)| a.kind != b.kind);

    if props_structural_change || variants_changed {
        let mut single = desired_doc.clone();
        single.components = vec![desired_comp.clone()];
        single.tokens.clear();
        single.styles.clear();
        single.frames.clear();
        ops.push(MutationOp::UpsertComponentSource {
            name: component_name.to_string(),
            source: serialize_document(&single),
        });
        return (ops, true);
    }

    // 2. Prop default updates
    for (bp, dp) in base_comp.props.iter().zip(desired_comp.props.iter()) {
        if bp.default != dp.default {
            if let Some(ref val) = dp.default {
                ops.push(MutationOp::SetPropDefault {
                    component: component_name.to_string(),
                    prop: dp.name.clone(),
                    value: val.clone(),
                });
            }
        }
    }

    // 3. Recursive element-tree diff
    if let (Some(base_root), Some(desired_root)) = (&base_comp.render, &desired_comp.render) {
        let mut granular_ok = true;
        diff_element_nodes(base_root, desired_root, &mut ops, &mut granular_ok);
        if !granular_ok {
            ops.retain(|op| matches!(op, MutationOp::EnsureImport { .. }));
            let mut single = desired_doc.clone();
            single.components = vec![desired_comp.clone()];
            single.tokens.clear();
            single.styles.clear();
            single.frames.clear();
            ops.push(MutationOp::UpsertComponentSource {
                name: component_name.to_string(),
                source: serialize_document(&single),
            });
            return (ops, true);
        }
    }

    (ops, false)
}

fn diff_element_nodes(
    base: &ElementNode,
    desired: &ElementNode,
    ops: &mut Vec<MutationOp>,
    granular_ok: &mut bool,
) {
    if !*granular_ok {
        return;
    }
    let el_id = &base.id;

    // Tag change
    if base.tag != desired.tag {
        ops.push(MutationOp::SetElementTag {
            element_id: el_id.clone(),
            tag: desired.tag.clone(),
        });
    }

    // Args diff
    let base_args: BTreeMap<&str, &Expr> =
        base.args.iter().map(|(k, v)| (k.as_str(), v)).collect();
    let desired_args: BTreeMap<&str, &Expr> =
        desired.args.iter().map(|(k, v)| (k.as_str(), v)).collect();
    for (k, dv) in &desired_args {
        let changed = match base_args.get(k) {
            Some(bv) => format_expr_compact(bv) != format_expr_compact(dv),
            None => true,
        };
        if changed {
            ops.push(MutationOp::SetElementArg {
                element_id: el_id.clone(),
                arg: (*k).to_string(),
                path: Vec::new(),
                value: (*dv).clone(),
            });
        }
    }
    for k in base_args.keys() {
        if !desired_args.contains_key(k) {
            ops.push(MutationOp::RemoveElementArg {
                element_id: el_id.clone(),
                arg: (*k).to_string(),
                path: Vec::new(),
            });
        }
    }

    // Style declarations diff (base + single-variant combos)
    let collect_style_map = |styles: &[StyleBlock]| -> BTreeMap<Vec<String>, BTreeMap<String, Expr>> {
        let mut out: BTreeMap<Vec<String>, BTreeMap<String, Expr>> = BTreeMap::new();
        for sb in styles {
            if sb.pseudo.is_some() || sb.global_target.is_some() {
                continue;
            }
            if sb.variant_combos.is_empty() {
                let entry = out.entry(Vec::new()).or_default();
                for d in &sb.declarations {
                    entry.insert(d.name.clone(), d.value.clone());
                }
            } else if sb.variant_combos.len() == 1 {
                let entry = out.entry(sb.variant_combos[0].clone()).or_default();
                for d in &sb.declarations {
                    entry.insert(d.name.clone(), d.value.clone());
                }
            }
        }
        out
    };
    let base_styles = collect_style_map(&base.styles);
    let desired_styles = collect_style_map(&desired.styles);
    let mut all_combos: BTreeSet<Vec<String>> = BTreeSet::new();
    all_combos.extend(base_styles.keys().cloned());
    all_combos.extend(desired_styles.keys().cloned());

    for combo in all_combos {
        let bm = base_styles.get(&combo);
        let dm = desired_styles.get(&combo);
        if let Some(dm) = dm {
            for (prop, dv) in dm {
                let changed = match bm.and_then(|m| m.get(prop)) {
                    Some(bv) => format_expr_compact(bv) != format_expr_compact(dv),
                    None => true,
                };
                if changed {
                    ops.push(MutationOp::SetElementStyleDecl {
                        element_id: el_id.clone(),
                        variant_combo: combo.clone(),
                        property: prop.clone(),
                        value: dv.clone(),
                    });
                }
            }
        }
        if let Some(bm) = bm {
            for prop in bm.keys() {
                let still_present = dm.is_some_and(|m| m.contains_key(prop));
                if !still_present {
                    ops.push(MutationOp::RemoveElementStyleDecl {
                        element_id: el_id.clone(),
                        variant_combo: combo.clone(),
                        property: prop.clone(),
                    });
                }
            }
        }
    }

    // Children diff:
    // 1. Direct text nodes (positional match when same text count)
    let base_texts: Vec<(&str, &Expr)> = base
        .children
        .iter()
        .filter_map(|c| match c {
            ChildNode::Text { id, value, .. } => Some((id.as_str(), value)),
            _ => None,
        })
        .collect();
    let desired_texts: Vec<&Expr> = desired
        .children
        .iter()
        .filter_map(|c| match c {
            ChildNode::Text { value, .. } => Some(value),
            _ => None,
        })
        .collect();
    if base_texts.len() == desired_texts.len() {
        for ((tid, bval), dval) in base_texts.iter().zip(desired_texts.iter()) {
            if format_expr_compact(bval) != format_expr_compact(dval) {
                ops.push(MutationOp::SetTextValue {
                    text_id: (*tid).to_string(),
                    value: (*dval).clone(),
                });
            }
        }
    } else {
        *granular_ok = false;
        return;
    }

    // 2. Direct slot/insert structural parity check
    let base_slots: Vec<&str> = base
        .children
        .iter()
        .filter_map(|c| match c {
            ChildNode::Slot { name, .. } => Some(name.as_str()),
            _ => None,
        })
        .collect();
    let desired_slots: Vec<&str> = desired
        .children
        .iter()
        .filter_map(|c| match c {
            ChildNode::Slot { name, .. } => Some(name.as_str()),
            _ => None,
        })
        .collect();
    if base_slots != desired_slots {
        *granular_ok = false;
        return;
    }

    // 3. Direct element children (keyed by preserved `id`)
    let base_els: Vec<&ElementNode> = base
        .children
        .iter()
        .filter_map(|c| match c {
            ChildNode::Element(e) => Some(e),
            _ => None,
        })
        .collect();
    let desired_els: Vec<&ElementNode> = desired
        .children
        .iter()
        .filter_map(|c| match c {
            ChildNode::Element(e) => Some(e),
            _ => None,
        })
        .collect();

    let base_el_map: HashMap<&str, &ElementNode> =
        base_els.iter().map(|e| (e.id.as_str(), *e)).collect();
    let desired_el_ids: BTreeSet<&str> = desired_els.iter().map(|e| e.id.as_str()).collect();

    // Removals
    for be in &base_els {
        if !desired_el_ids.contains(be.id.as_str()) {
            ops.push(MutationOp::RemoveChildElement {
                parent_id: el_id.clone(),
                child_id: be.id.clone(),
            });
        }
    }
    // Insertions & recursive updates
    for (idx, de) in desired_els.iter().enumerate() {
        if let Some(be) = base_el_map.get(de.id.as_str()) {
            diff_element_nodes(be, de, ops, granular_ok);
        } else {
            ops.push(MutationOp::InsertChildElement {
                parent_id: el_id.clone(),
                index: Some(idx),
                element: Box::new((*de).clone()),
            });
        }
    }
}

struct PatchCtx<'a> {
    options: &'a ImportOptions,
    orig_elems: &'a HashMap<String, ElementNode>,
    orig_slots: &'a HashMap<String, ChildNode>,
    orig_inserts: &'a HashMap<String, ChildNode>,
    variant_arm_lookup: &'a BTreeMap<String, String>,
    referenced_props: BTreeMap<String, Option<String>>,
    visited_elem_ids: BTreeSet<String>,
    used_elem_ids: BTreeSet<String>,
    used_elem_names: BTreeSet<String>,
    used_tokens: bool,
    snapped_tokens: Vec<SnappedToken>,
    unmapped_classes: BTreeSet<String>,
    diagnostics: &'a mut Vec<ImportDiagnostic>,
    diff: LensDiffSummary,
    new_node_counter: usize,
}

impl PatchCtx<'_> {
    fn mint_unique_elem_id(&mut self) -> String {
        loop {
            self.new_node_counter += 1;
            let cand = format!("el_lens_{}", self.new_node_counter);
            if self.used_elem_ids.insert(cand.clone()) {
                return cand;
            }
        }
    }

    fn mint_unique_elem_name(&mut self, el: &LensHtmlElement, tag_lower: &str) -> String {
        let base = infer_lens_node_name(el, tag_lower, self.new_node_counter);
        if self.used_elem_names.insert(base.clone()) {
            return base;
        }
        let mut suffix = 2usize;
        loop {
            let cand = format!("{base}_{suffix}");
            if self.used_elem_names.insert(cand.clone()) {
                return cand;
            }
            suffix += 1;
        }
    }
}

fn reconcile_element(
    el: &LensHtmlElement,
    is_root: bool,
    ctx: &mut PatchCtx<'_>,
) -> ElementNode {
    let pc_id = el.attr("data-pc-id").map(str::to_string);
    let tag_lower = el.tag.to_ascii_lowercase();

    // Opaque anchor `<pc-node data-pc-id="..." />` -> preserve original AST node verbatim!
    if tag_lower == "pc-node" {
        if let Some(ref id) = pc_id {
            if let Some(orig) = ctx.orig_elems.get(id) {
                ctx.visited_elem_ids.insert(id.clone());
                ctx.diff.opaque_nodes_preserved += 1;
                ctx.diff.nodes_preserved += 1;
                // Mark nested descendants as visited so they aren't counted as removed.
                mark_subtree_visited(orig, &mut ctx.visited_elem_ids);
                return orig.clone();
            }
        }
    }

    let existing = pc_id
        .as_ref()
        .and_then(|id| ctx.orig_elems.get(id))
        .cloned();
    if let Some(ref id) = pc_id {
        if existing.is_some() {
            ctx.visited_elem_ids.insert(id.clone());
        }
    }

    let class_attr = el
        .attr("class")
        .or_else(|| el.attr("className"))
        .unwrap_or("");
    let style_attr = el.attr("style");

    // Do not inject unsolicited `auto_a11y` resets (`margin: 0px`, `minHeight: 44px`,
    // `borderWidth: 0px`) onto EXISTING elements that were already in `.pc`!
    let decode_opts_owned;
    let decode_opts: &ImportOptions = if existing.is_some() && ctx.options.auto_a11y {
        decode_opts_owned = ImportOptions {
            auto_a11y: false,
            ..ctx.options.clone()
        };
        &decode_opts_owned
    } else {
        ctx.options
    };

    let decoded = decode_element_styles_for_lens(
        &tag_lower,
        class_attr,
        style_attr,
        ctx.variant_arm_lookup,
        decode_opts,
        ctx.diagnostics,
    );
    if decoded.used_tokens {
        ctx.used_tokens = true;
    }
    for s in decoded.snapped_tokens {
        if !ctx
            .snapped_tokens
            .iter()
            .any(|x| x.source == s.source && x.property == s.property && x.token == s.token)
        {
            ctx.snapped_tokens.push(s);
        }
    }
    // Restore any stale token class (e.g. `bg-accent` after an external cross-file rename
    // `t.accent -> t.brandPrimary`) from `orig`'s base declarations so 3-way merge sees the
    // property as untouched on the Lens side instead of silently erasing it!
    let mut restored_base_decls: BTreeMap<String, Expr> = BTreeMap::new();
    let mut restored_unmapped: BTreeSet<String> = BTreeSet::new();
    if let Some(ref orig) = existing {
        if let Some(orig_base) = orig.styles.iter().find(|s| s.is_base()) {
            for d in &orig_base.declarations {
                if decoded.base.contains_key(&d.name) {
                    continue;
                }
                let raw_val = format_expr_compact(&d.value);
                if let Some(proj_cls) = decl_to_tailwind(&d.name, &raw_val) {
                    if decoded.unmapped_classes.iter().any(|u| u == &proj_cls) {
                        restored_base_decls.insert(d.name.clone(), d.value.clone());
                        restored_unmapped.insert(proj_cls);
                    }
                }
            }
        }
    }

    for u in decoded.unmapped_classes {
        if !restored_unmapped.contains(&u) {
            ctx.unmapped_classes.insert(u);
        }
    }

    // Build reconciled StyleBlocks: preserve `extends`, `pseudo`, `global_target`, complex combos,
    // AND any non-Tailwind-projectable declarations inside single-variant style blocks
    // (e.g. `boxShadow`, `linear-gradient(...)`, `transform`, `backdropFilter`).
    let mut next_styles: Vec<StyleBlock> = Vec::new();
    let orig_extends: Vec<RefPath> = existing
        .as_ref()
        .and_then(|orig| orig.styles.iter().find(|s| s.is_base()))
        .map(|s| s.extends.clone())
        .unwrap_or_default();

    let mut base_decls: Vec<Decl> = decoded
        .base
        .iter()
        .map(|(k, v)| Decl {
            id: format!("d_lens_{k}_{}", ctx.new_node_counter),
            name: k.clone(),
            value: parse_pc_style_expr(v),
            span: Span::default(),
        })
        .collect();
    for (k, expr) in restored_base_decls {
        base_decls.push(Decl {
            id: format!("d_lens_{k}_{}", ctx.new_node_counter),
            name: k,
            value: expr,
            span: Span::default(),
        });
    }
    if !base_decls.is_empty() || !orig_extends.is_empty() {
        next_styles.push(StyleBlock {
            id: existing
                .as_ref()
                .and_then(|o| o.styles.iter().find(|s| s.is_base()).map(|s| s.id.clone()))
                .unwrap_or_else(|| format!("st_lens_{}", ctx.new_node_counter)),
            is_public: false,
            name: None,
            variant_combos: Vec::new(),
            pseudo: None,
            global_target: None,
            extends: orig_extends,
            declarations: base_decls,
            nested_styles: existing
                .as_ref()
                .and_then(|o| o.styles.iter().find(|s| s.is_base()).map(|s| s.nested_styles.clone()))
                .unwrap_or_default(),
            span: Span::default(),
        });
    }

    // Index single-variant original style blocks so we preserve their unprojectable CSS decls,
    // `extends`, and `nested_styles` without silent attrition on round-trip!
    let mut orig_single_variants: BTreeMap<String, &StyleBlock> = BTreeMap::new();
    if let Some(ref orig) = existing {
        for sb in &orig.styles {
            if sb.pseudo.is_none()
                && sb.global_target.is_none()
                && sb.variant_combos.len() == 1
                && sb.variant_combos[0].len() == 1
            {
                orig_single_variants.insert(sb.variant_combos[0][0].clone(), sb);
            }
        }
    }

    let mut handled_single_variants: BTreeSet<String> = BTreeSet::new();
    for (var_name, decl_map) in &decoded.variants {
        handled_single_variants.insert(var_name.clone());
        let mut decls: Vec<Decl> = decl_map
            .iter()
            .map(|(k, v)| Decl {
                id: format!("d_lens_{var_name}_{k}_{}", ctx.new_node_counter),
                name: k.clone(),
                value: parse_pc_style_expr(v),
                span: Span::default(),
            })
            .collect();
        let mut var_extends = Vec::new();
        let mut var_nested = Vec::new();
        let mut var_id = format!("st_lens_v_{var_name}_{}", ctx.new_node_counter);
        if let Some(orig_sb) = orig_single_variants.get(var_name) {
            var_id = orig_sb.id.clone();
            var_extends = orig_sb.extends.clone();
            var_nested = orig_sb.nested_styles.clone();
            for d in &orig_sb.declarations {
                if decl_map.contains_key(&d.name) {
                    continue;
                }
                let raw_val = format_expr_compact(&d.value);
                if decl_to_tailwind(&d.name, &raw_val).is_none() {
                    decls.push(d.clone());
                }
            }
        }
        if decls.is_empty() && var_extends.is_empty() && var_nested.is_empty() {
            continue;
        }
        next_styles.push(StyleBlock {
            id: var_id,
            is_public: false,
            name: None,
            variant_combos: vec![vec![var_name.clone()]],
            pseudo: None,
            global_target: None,
            extends: var_extends,
            declarations: decls,
            nested_styles: var_nested,
            span: Span::default(),
        });
    }

    // Re-attach single-variant blocks whose declarations were ALL unprojectable to Tailwind
    // (e.g. `style variant pro { boxShadow: ...; background: linear-gradient(...); transform: ... }`).
    for (var_name, orig_sb) in &orig_single_variants {
        if handled_single_variants.contains(var_name) {
            continue;
        }
        let preserved_decls: Vec<Decl> = orig_sb
            .declarations
            .iter()
            .filter(|d| decl_to_tailwind(&d.name, &format_expr_compact(&d.value)).is_none())
            .cloned()
            .collect();
        if !preserved_decls.is_empty() || !orig_sb.extends.is_empty() || !orig_sb.nested_styles.is_empty()
        {
            next_styles.push(StyleBlock {
                id: orig_sb.id.clone(),
                is_public: false,
                name: None,
                variant_combos: orig_sb.variant_combos.clone(),
                pseudo: None,
                global_target: None,
                extends: orig_sb.extends.clone(),
                declarations: preserved_decls,
                nested_styles: orig_sb.nested_styles.clone(),
                span: orig_sb.span,
            });
        }
    }

    // Re-attach preserved pseudo/global/multi-combo style blocks from original node!
    if let Some(ref orig) = existing {
        for sb in &orig.styles {
            let is_complex = sb.pseudo.is_some()
                || sb.global_target.is_some()
                || sb.variant_combos.len() > 1
                || (sb.variant_combos.len() == 1 && sb.variant_combos[0].len() > 1);
            if is_complex {
                next_styles.push(sb.clone());
            }
        }
    }

    // Reconcile HTML attributes.
    let mut next_args: Vec<(String, Expr)> = Vec::new();
    let mut has_type_attr = false;
    for (k, v) in &el.attrs {
        if matches!(
            k.as_str(),
            "class"
                | "className"
                | "style"
                | "data-pc-id"
                | "data-pc-extends"
                | "data-component"
                | "data-name"
        ) || k.starts_with("data-variant-")
            || k.starts_with("data-prop-")
            || (k.starts_with("on") && k.len() > 2)
        {
            continue;
        }
        if k == "type" {
            has_type_attr = true;
        }
        next_args.push((k.clone(), Expr::Str(v.clone())));
    }
    if tag_lower == "button" && !has_type_attr && ctx.options.auto_a11y {
        next_args.push(("type".into(), Expr::Str("button".into())));
    }

    // Reconcile children.
    let mut next_children: Vec<ChildNode> = Vec::new();
    for ch in &el.children {
        reconcile_child(ch, &mut next_children, ctx);
    }

    if let Some(orig) = existing {
        let styles_changed = !style_blocks_semantically_equal(&orig.styles, &next_styles);
        let tag_changed = orig.tag != tag_lower;
        let args_changed = orig.args != next_args;
        let children_changed = orig.children.len() != next_children.len();
        if styles_changed || tag_changed || args_changed || children_changed {
            ctx.diff.nodes_modified += 1;
        } else {
            ctx.diff.nodes_preserved += 1;
        }

        ElementNode {
            id: orig.id,
            namespace: orig.namespace,
            tag: tag_lower,
            name: el
                .attr("data-name")
                .map(str::to_string)
                .or(orig.name),
            extends: orig.extends,
            args: next_args,
            styles: next_styles,
            signals: orig.signals,
            overrides: orig.overrides,
            children: next_children,
            doc: orig.doc, // Preserves `@frame(...)` and doc comments!
            span: Span::default(),
        }
    } else {
        let new_id = ctx.mint_unique_elem_id();
        ctx.diff.nodes_added += 1;
        let name = if is_root {
            Some("root".into())
        } else {
            el.attr("data-name")
                .map(str::to_string)
                .or_else(|| Some(ctx.mint_unique_elem_name(el, &tag_lower)))
        };
        ElementNode {
            id: new_id,
            namespace: None,
            tag: tag_lower,
            name,
            extends: None,
            args: next_args,
            styles: next_styles,
            signals: Vec::new(),
            overrides: Vec::new(),
            children: next_children,
            doc: None,
            span: Span::default(),
        }
    }
}

fn reconcile_child(child: &LensHtmlNode, out: &mut Vec<ChildNode>, ctx: &mut PatchCtx<'_>) {
    match child {
        LensHtmlNode::Text(raw) => {
            let trimmed = raw.trim();
            if trimmed.is_empty() {
                return;
            }
            let mut rest = trimmed;
            while !rest.is_empty() {
                if let Some(open) = rest.find('{') {
                    let before = rest[..open].trim();
                    if !before.is_empty() {
                        ctx.new_node_counter += 1;
                        out.push(ChildNode::Text {
                            id: format!("txt_lens_{}", ctx.new_node_counter),
                            name: None,
                            value: Expr::Str(before.to_string()),
                            styles: Vec::new(),
                            span: Span::default(),
                        });
                    }
                    if let Some(close_rel) = rest[open + 1..].find('}') {
                        let expr = rest[open + 1..open + 1 + close_rel].trim();
                        rest = &rest[open + 1 + close_rel + 1..];
                        if let Some((prop_name, def_opt)) = parse_prop_interpolation_for_lens(expr) {
                            ctx.referenced_props
                                .entry(prop_name.clone())
                                .and_modify(|existing| {
                                    if existing.is_none() {
                                        *existing = def_opt.clone();
                                    }
                                })
                                .or_insert(def_opt);
                            ctx.new_node_counter += 1;
                            out.push(ChildNode::Text {
                                id: format!("txt_lens_{}", ctx.new_node_counter),
                                name: None,
                                value: Expr::Reference(RefPath::single(prop_name)),
                                styles: Vec::new(),
                                span: Span::default(),
                            });
                        }
                        continue;
                    }
                }
                let tail = rest.trim();
                if !tail.is_empty() {
                    ctx.new_node_counter += 1;
                    out.push(ChildNode::Text {
                        id: format!("txt_lens_{}", ctx.new_node_counter),
                        name: None,
                        value: Expr::Str(tail.to_string()),
                        styles: Vec::new(),
                        span: Span::default(),
                    });
                }
                break;
            }
        }
        LensHtmlNode::Element(el) => {
            let tag = el.tag.to_ascii_lowercase();
            if tag == "slot" {
                let name = el
                    .attr("name")
                    .map(to_camel_case_for_lens)
                    .filter(|s| !s.is_empty())
                    .unwrap_or_else(|| "children".into());
                let slot_id = el.attr("data-pc-id");
                let prev_styles = slot_id
                    .and_then(|id| ctx.orig_slots.get(id))
                    .and_then(|n| match n {
                        ChildNode::Slot { styles, .. } => Some(styles.clone()),
                        _ => None,
                    })
                    .unwrap_or_default();
                let mut slot_children = Vec::new();
                for sc in &el.children {
                    reconcile_child(sc, &mut slot_children, ctx);
                }
                ctx.new_node_counter += 1;
                out.push(ChildNode::Slot {
                    id: slot_id
                        .map(str::to_string)
                        .unwrap_or_else(|| format!("slot_lens_{}", ctx.new_node_counter)),
                    name,
                    styles: prev_styles,
                    children: slot_children,
                    span: Span::default(),
                });
            } else if tag == "pc-insert" {
                if let Some(id) = el.attr("data-pc-id") {
                    if let Some(orig) = ctx.orig_inserts.get(id) {
                        ctx.diff.opaque_nodes_preserved += 1;
                        out.push(orig.clone());
                    }
                }
            } else {
                out.push(ChildNode::Element(reconcile_element(el, false, ctx)));
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Style <-> Tailwind Projection Helpers
// ---------------------------------------------------------------------------

fn project_decls_to_tailwind(
    decls: &[Decl],
    variant_prefix: Option<&str>,
    tw_classes: &mut Vec<String>,
    inline_css: &mut Vec<String>,
) {
    let mut map: BTreeMap<&str, String> = BTreeMap::new();
    for d in decls {
        map.insert(d.name.as_str(), format_expr_compact(&d.value));
    }

    let push_tw = |cls: String, out: &mut Vec<String>| {
        if let Some(pref) = variant_prefix {
            out.push(format!("{pref}:{cls}"));
        } else {
            out.push(cls);
        }
    };

    // Collapse `borderWidth: 1px` + `borderStyle: solid` into `border`.
    let has_border_1 = map.get("borderWidth").map(String::as_str) == Some("1px")
        && map.get("borderStyle").map(String::as_str) == Some("solid");
    if has_border_1 {
        push_tw("border".into(), tw_classes);
    }

    for (prop, val) in &map {
        if has_border_1 && (*prop == "borderWidth" || *prop == "borderStyle") {
            continue;
        }
        if let Some(cls) = decl_to_tailwind(prop, val) {
            push_tw(cls, tw_classes);
        } else if variant_prefix.is_none() {
            inline_css.push(format!("{}: {val}", to_kebab_case(prop)));
        }
    }
}

fn decl_to_tailwind(prop: &str, val: &str) -> Option<String> {
    let is_valid_ident = |s: &str| -> bool {
        !s.is_empty()
            && !s.chars().next().is_some_and(|c| c.is_ascii_digit())
            && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
    };
    let tok_kebab = |v: &str| -> Option<String> {
        let (ns, name) = v.split_once('.')?;
        if is_valid_ident(ns) && is_valid_ident(name) {
            Some(to_kebab_case(name))
        } else {
            None
        }
    };
    // Complex CSS values with spaces/parens/commas (`rgba(...)`, `linear-gradient(...)`, `0 8px 24px ...`)
    // belong cleanly in inline `style="..."` rather than malformed bracketed Tailwind classes!
    let bracket_safe = |v: &str| -> bool {
        !v.contains(' ') && !v.contains(',') && !v.contains('(') && !v.contains(')')
    };

    match (prop, val) {
        ("display", "flex") => Some("flex".into()),
        ("display", "inline-flex") => Some("inline-flex".into()),
        ("display", "grid") => Some("grid".into()),
        ("display", "block") => Some("block".into()),
        ("display", "inline-block") => Some("inline-block".into()),
        ("display", "none") => Some("hidden".into()),
        ("flexDirection", "row") => Some("flex-row".into()),
        ("flexDirection", "column") => Some("flex-col".into()),
        ("flexWrap", "wrap") => Some("flex-wrap".into()),
        ("flexWrap", "nowrap") => Some("flex-nowrap".into()),
        ("alignItems", "center") => Some("items-center".into()),
        ("alignItems", "flex-start") => Some("items-start".into()),
        ("alignItems", "flex-end") => Some("items-end".into()),
        ("alignItems", "baseline") => Some("items-baseline".into()),
        ("alignItems", "stretch") => Some("items-stretch".into()),
        ("justifyContent", "center") => Some("justify-center".into()),
        ("justifyContent", "flex-start") => Some("justify-start".into()),
        ("justifyContent", "flex-end") => Some("justify-end".into()),
        ("justifyContent", "space-between") => Some("justify-between".into()),
        ("justifyContent", "space-around") => Some("justify-around".into()),
        ("justifyContent", "space-evenly") => Some("justify-evenly".into()),
        ("position", "relative") => Some("relative".into()),
        ("position", "absolute") => Some("absolute".into()),
        ("position", "fixed") => Some("fixed".into()),
        ("position", "sticky") => Some("sticky".into()),
        ("overflow", "hidden") => Some("overflow-hidden".into()),
        ("overflow", "auto") => Some("overflow-auto".into()),
        ("cursor", "pointer") => Some("cursor-pointer".into()),
        ("cursor", "not-allowed") => Some("cursor-not-allowed".into()),
        ("textAlign", "left") => Some("text-left".into()),
        ("textAlign", "center") => Some("text-center".into()),
        ("textAlign", "right") => Some("text-right".into()),
        ("fontWeight", "400") => Some("font-normal".into()),
        ("fontWeight", "500") => Some("font-medium".into()),
        ("fontWeight", "600") => Some("font-semibold".into()),
        ("fontWeight", "700") => Some("font-bold".into()),
        ("fontWeight", "800") => Some("font-extrabold".into()),
        ("width", "100%") => Some("w-full".into()),
        ("width", "fit-content") => Some("w-fit".into()),
        ("height", "100%") => Some("h-full".into()),
        ("borderWidth", "0px") => Some("border-0".into()),
        ("borderWidth", "2px") => Some("border-2".into()),
        ("borderStyle", "solid") => Some("border-solid".into()),
        ("borderStyle", "dashed") => Some("border-dashed".into()),
        ("margin", "0px") => Some("m-0".into()),
        ("outlineStyle", "solid") => None, // emitted by outlineWidth / ring-2
        ("outlineOffset", _) => None,
        ("outlineWidth", _) => Some("ring-2".into()),
        ("background", "transparent") => Some("bg-transparent".into()),
        ("borderColor", "transparent") => Some("border-transparent".into()),
        ("background", v) => tok_kebab(v)
            .map(|k| format!("bg-{k}"))
            .or_else(|| bracket_safe(v).then(|| format!("bg-[{v}]"))),
        ("color", v) => tok_kebab(v)
            .map(|k| format!("text-{k}"))
            .or_else(|| bracket_safe(v).then(|| format!("text-[{v}]"))),
        ("borderColor", v) => tok_kebab(v)
            .map(|k| format!("border-{k}"))
            .or_else(|| bracket_safe(v).then(|| format!("border-[{v}]"))),
        ("outlineColor", v) => tok_kebab(v)
            .map(|k| format!("ring-{k}"))
            .or_else(|| bracket_safe(v).then(|| format!("ring-[{v}]"))),
        ("padding", v) => tok_kebab(v)
            .map(|k| format!("p-{k}"))
            .or_else(|| bracket_safe(v).then(|| format!("p-[{v}]"))),
        ("paddingInline", v) => tok_kebab(v)
            .map(|k| format!("px-{k}"))
            .or_else(|| bracket_safe(v).then(|| format!("px-[{v}]"))),
        ("paddingBlock", v) => tok_kebab(v)
            .map(|k| format!("py-{k}"))
            .or_else(|| bracket_safe(v).then(|| format!("py-[{v}]"))),
        ("gap", v) => tok_kebab(v)
            .map(|k| format!("gap-{k}"))
            .or_else(|| bracket_safe(v).then(|| format!("gap-[{v}]"))),
        ("borderRadius", v) => tok_kebab(v)
            .map(|k| format!("rounded-{k}"))
            .or_else(|| bracket_safe(v).then(|| format!("rounded-[{v}]"))),
        ("fontSize", v) => tok_kebab(v)
            .map(|k| format!("text-{k}"))
            .or_else(|| bracket_safe(v).then(|| format!("text-[{v}]"))),
        ("opacity", v) => tok_kebab(v)
            .map(|k| format!("opacity-{k}"))
            .or_else(|| {
                v.parse::<f64>()
                    .ok()
                    .map(|n| format!("opacity-{}", (n * 100.0).round() as i64))
            }),
        ("minHeight", v) => Some(format!("min-h-[{v}]")),
        ("minWidth", v) => Some(format!("min-w-[{v}]")),
        ("maxWidth", "448px") => Some("max-w-md".into()),
        ("maxWidth", "512px") => Some("max-w-lg".into()),
        ("maxWidth", "384px") => Some("max-w-sm".into()),
        ("maxWidth", v) => Some(format!("max-w-[{v}]")),
        _ => None,
    }
}

fn parse_pc_style_expr(val: &str) -> Expr {
    let s = val.trim();
    if let Some((a, b)) = s.split_once('.') {
        if !a.is_empty()
            && !b.is_empty()
            && a.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
            && b.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
            && !a.chars().next().unwrap_or('0').is_ascii_digit()
        {
            return Expr::Reference(RefPath {
                segments: vec![a.to_string(), b.to_string()],
            });
        }
    }
    if s.starts_with('#') {
        return Expr::HexColor(s.to_string());
    }
    for unit in ["px", "rem", "em", "ms", "%", "vh", "vw", "s"] {
        if let Some(num_s) = s.strip_suffix(unit) {
            if let Ok(n) = num_s.parse::<f64>() {
                return Expr::Measurement {
                    value: n,
                    unit: unit.to_string(),
                };
            }
        }
    }
    if let Ok(n) = s.parse::<f64>() {
        return Expr::Number(n);
    }
    if s.contains(' ') || s.contains('(') {
        return Expr::Raw(s.to_string());
    }
    Expr::Keyword(s.to_string())
}

// ---------------------------------------------------------------------------
// AST Utilities
// ---------------------------------------------------------------------------

fn select_component<'a>(
    doc: &'a Document,
    component_name: Option<&str>,
) -> Result<&'a ComponentDecl, String> {
    if let Some(name) = component_name {
        doc.components
            .iter()
            .find(|c| c.name == name)
            .ok_or_else(|| format!("Component `{name}` not found in .pc file."))
    } else {
        doc.components
            .first()
            .ok_or_else(|| "No components found in .pc file.".to_string())
    }
}

fn summarize_preserved_features(doc: &Document, comp: &ComponentDecl) -> Vec<String> {
    let mut feats = Vec::new();
    if comp.doc.as_ref().and_then(|d| d.frame_bounds()).is_some()
        || comp
            .render
            .as_ref()
            .and_then(|r| r.doc.as_ref())
            .and_then(|d| d.frame_bounds())
            .is_some()
    {
        feats.push("@frame canvas bounds".into());
    }
    if let Some(ref imp) = comp.implements {
        feats.push(format!("implements {}", imp.display()));
    }
    if !comp.transitions.is_empty() {
        feats.push(format!("{} transition(s)", comp.transitions.len()));
    }
    if !comp.blends.is_empty() {
        feats.push(format!("{} blend timeline(s)", comp.blends.len()));
    }
    if !comp.scripts.is_empty() {
        feats.push(format!("{} controller script(s)", comp.scripts.len()));
    }
    if !doc.styles.is_empty() {
        feats.push(format!("{} shared style mixin(s)", doc.styles.len()));
    }
    if doc.components.len() > 1 {
        feats.push(format!("{} sibling component(s)", doc.components.len() - 1));
    }
    feats
}

fn index_element_tree(
    el: &ElementNode,
    elems: &mut HashMap<String, ElementNode>,
    slots: &mut HashMap<String, ChildNode>,
    inserts: &mut HashMap<String, ChildNode>,
) {
    elems.insert(el.id.clone(), el.clone());
    for ch in &el.children {
        match ch {
            ChildNode::Element(c) => index_element_tree(c, elems, slots, inserts),
            ChildNode::Slot { id, children, .. } => {
                slots.insert(id.clone(), ch.clone());
                for sc in children {
                    if let ChildNode::Element(se) = sc {
                        index_element_tree(se, elems, slots, inserts);
                    }
                }
            }
            ChildNode::Insert { id, .. } => {
                inserts.insert(id.clone(), ch.clone());
            }
            ChildNode::Text { .. } => {}
        }
    }
}

fn mark_subtree_visited(el: &ElementNode, visited: &mut BTreeSet<String>) {
    visited.insert(el.id.clone());
    for ch in &el.children {
        if let ChildNode::Element(c) = ch {
            mark_subtree_visited(c, visited);
        }
    }
}

fn style_blocks_semantically_equal(a: &[StyleBlock], b: &[StyleBlock]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    for (sa, sb) in a.iter().zip(b.iter()) {
        if sa.variant_combos != sb.variant_combos
            || sa.pseudo != sb.pseudo
            || sa.global_target != sb.global_target
            || sa.extends != sb.extends
        {
            return false;
        }
        let ma: BTreeMap<&str, String> = sa
            .declarations
            .iter()
            .map(|d| (d.name.as_str(), format_expr_compact(&d.value)))
            .collect();
        let mb: BTreeMap<&str, String> = sb
            .declarations
            .iter()
            .map(|d| (d.name.as_str(), format_expr_compact(&d.value)))
            .collect();
        if ma != mb {
            return false;
        }
    }
    true
}

fn infer_lens_node_name(el: &LensHtmlElement, tag_lower: &str, counter: usize) -> String {
    for ch in &el.children {
        if let LensHtmlNode::Text(t) = ch {
            if let Some(open) = t.find('{') {
                if let Some(close_rel) = t[open + 1..].find('}') {
                    if let Some((prop, _)) =
                        parse_prop_interpolation_for_lens(t[open + 1..open + 1 + close_rel].trim())
                    {
                        let suffix = match tag_lower {
                            "button" => "Btn",
                            "h1" | "h2" | "h3" | "h4" => "Heading",
                            "p" | "span" | "label" => "Text",
                            _ => "Node",
                        };
                        return format!("{prop}{suffix}");
                    }
                }
            }
        }
    }
    format!("{tag_lower}Node{counter}")
}

fn to_kebab_case(s: &str) -> String {
    let mut out = String::new();
    for (idx, ch) in s.chars().enumerate() {
        if ch.is_ascii_uppercase() {
            if idx > 0 {
                out.push('-');
            }
            out.push(ch.to_ascii_lowercase());
        } else {
            out.push(ch);
        }
    }
    out
}

fn escape_attr(s: &str) -> String {
    s.replace('&', "&amp;").replace('"', "&quot;")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::import::TokenCatalog;

    const SAMPLE_TOKENS: &str = r#"
public token surface = #141820
public token surfaceAlt = #1e2433
public token ink = #f8fafc
public token inkMuted = #cbd5e1
public token border = #334155
public token accent = #38bdf8
public token accentInk = #0b1120
public token danger = #f87171
public token dangerInk = #0b1120
public token spaceXs = 4px
public token spaceSm = 8px
public token spaceMd = 16px
public token spaceLg = 24px
public token radiusSm = 6px
public token radiusMd = 10px
public token radiusPill = 999px
public token fontSm = 13px
public token fontMd = 15px
public token fontLg = 18px
public token focusWidth = 2px
public token opacityHover = 0.92
public token opacityDisabled = 0.5
"#;

    const EXISTING_PC: &str = r#"target html

import "../tokens.pc" as t

public style cardShell {
  display: flex
  flexDirection: column
}

/**
 * Hero metric card.
 * @frame(x: 40, y: 80, width: 420, height: 240)
 */
public component MetricCard {
  prop title: string = "Active Agents"
  prop value: string = "1,284"
  variant tone = neutral | highlight

  transition neutral -> highlight {
    duration: 240ms
  }

  render article root {
    style extends cardShell {
      background: t.surface
      borderColor: t.border
      borderRadius: t.radiusMd
      borderStyle: solid
      borderWidth: 1px
      gap: t.spaceSm
      padding: t.spaceMd
    }
    style variant highlight {
      borderColor: t.accent
    }
    h3 heading {
      style {
        color: t.inkMuted
        fontSize: t.fontSm
        margin: 0px
      }
      text title
    }
    p metric {
      style {
        color: t.ink
        fontSize: t.fontLg
        fontWeight: 700
        margin: 0px
      }
      text value
    }
    slot footer
  }
}
"#;

    #[test]
    fn round_trip_lens_projects_edits_and_preserves_pc_only_constructs() {
        // 1. Project existing .pc -> data-pc-id HTML + Tailwind
        let proj = project_pc_to_html_lens(EXISTING_PC, None).expect("forward lens");
        assert_eq!(proj.component_name, "MetricCard");
        assert!(proj.html.contains("data-pc-id="), "{}", proj.html);
        assert!(proj.html.contains("data-pc-extends=\"cardShell\""), "{}", proj.html);
        assert!(proj.html.contains("data-variant-tone=\"neutral | highlight\""), "{}", proj.html);
        assert!(proj.html.contains("highlight:border-accent") || proj.html.contains("tone-highlight:border-accent"), "{}", proj.html);

        // 2. Simulate an AI editing ONLY HTML + Tailwind:
        //    - adds a new `danger` arm to `tone`
        //    - changes padding from `p-space-md` to `p-space-lg`
        //    - adds a brand-new `<span class="...">{badge ?? "Live"}</span>` element!
        let edited_html = proj
            .html
            .replace(
                "data-variant-tone=\"neutral | highlight\"",
                "data-variant-tone=\"neutral | highlight | danger\"",
            )
            .replace("p-space-md", "p-space-lg tone-danger:border-danger")
            .replace(
                "<slot ",
                "<span class=\"inline-flex items-center px-2 py-1 rounded-full bg-accent text-accent-ink text-xs font-semibold\">{badge ?? \"Live\"}</span>\n  <slot ",
            );

        let opts = ImportOptions {
            token_import: Some("../tokens.pc".into()),
            tokens: TokenCatalog::from_tokens_pc(SAMPLE_TOKENS),
            ..Default::default()
        };

        // 3. Project the HTML edits back onto the original .pc AST!
        let applied = apply_html_lens_to_pc(EXISTING_PC, &edited_html, None, &opts)
            .expect("backward lens");
        assert!(!applied.has_errors, "diagnostics: {:?}", applied.diagnostics);

        // Verify ALL Paperclip-only constructs survived 100% intact!
        assert!(applied.pc_source.contains("@frame"), "lost @frame:\n{}", applied.pc_source);
        assert!(applied.pc_source.contains("public style cardShell"), "lost mixin:\n{}", applied.pc_source);
        assert!(applied.pc_source.contains("style extends cardShell"), "lost extends:\n{}", applied.pc_source);
        assert!(applied.pc_source.contains("transition neutral -> highlight"), "lost transition:\n{}", applied.pc_source);

        // Verify the HTML+Tailwind edits projected cleanly onto .pc!
        assert!(applied.pc_source.contains("variant tone = neutral | highlight | danger"), "{}", applied.pc_source);
        assert!(applied.pc_source.contains("padding: t.spaceLg"), "{}", applied.pc_source);
        assert!(applied.pc_source.contains("borderColor: t.danger"), "{}", applied.pc_source);
        assert!(applied.pc_source.contains("prop badge: string = \"Live\""), "{}", applied.pc_source);
        assert_eq!(applied.diff.nodes_added, 1);
        assert!(applied.diff.variants_added.contains(&"tone.danger".to_string()));
        assert!(applied.diff.props_added.contains(&"badge".to_string()));

        // Must re-parse cleanly as canonical Paperclip!
        let reparsed = parse_document(&applied.pc_source, "metric-card.pc");
        assert!(reparsed.is_ok(), "reparse failed: {:?}\n{}", reparsed.err(), applied.pc_source);
    }
}
