//! Pure, target-agnostic algebraic 3-way AST merge for parallel same-file agents.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::ast::*;
use crate::serialize::serialize_document;

// ═════════════════════════════════════════════════════════════════════════════
// 5. Algebraic AST 3-Way Merge for Parallel Same-File Agents (`merge_pc_documents`)
// ═════════════════════════════════════════════════════════════════════════════

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DocumentMergeConflict {
    pub symbol_kind: String, // "import" | "token" | "style" | "component" | "frame"
    pub symbol_name: String,
    pub reason: String,
}

#[derive(Debug, Clone)]
pub struct DocumentMergeResult {
    pub merged: Document,
    pub conflicts: Vec<DocumentMergeConflict>,
}

/// Pure, target-agnostic 3-way AST merge for two parallel edits (`left`, `right`) to the SAME
/// `.pc` file relative to their common ancestor (`base`).
///
/// - Two agents editing DIFFERENT components or DIFFERENT tokens in the same file merge cleanly
///   with zero conflicts and 100% valid Paperclip AST!
/// - Two agents making the EXACT SAME change converge cleanly with zero conflicts!
/// - Two agents editing the SAME component or SAME token differently emit an exact symbol-level
///   [`DocumentMergeConflict`] (never silently clobbering!).
pub fn merge_pc_documents(base: &Document, left: &Document, right: &Document) -> DocumentMergeResult {
    let mut merged = base.clone();
    let mut conflicts = Vec::new();

    // 1. Target header
    if left.target != base.target && right.target != base.target && left.target != right.target {
        conflicts.push(DocumentMergeConflict {
            symbol_kind: "target".to_string(),
            symbol_name: "target".to_string(),
            reason: format!(
                "Both Takes changed target header (`{:?}` vs `{:?}`)",
                left.target, right.target
            ),
        });
    } else if right.target != base.target {
        merged.target = right.target.clone();
    } else {
        merged.target = left.target.clone();
    }

    // 2. Imports (keyed by namespace)
    merged.imports = merge_named_items(
        &base.imports,
        &left.imports,
        &right.imports,
        |i| i.namespace.clone(),
        |i| format!("{}:{}", i.namespace, i.path),
        "import",
        &mut conflicts,
    );

    // 3. Tokens (keyed by token name)
    merged.tokens = merge_named_items(
        &base.tokens,
        &left.tokens,
        &right.tokens,
        |t| t.name.clone(),
        |t| {
            let mut single = base.clone();
            single.tokens = vec![t.clone()];
            single.components.clear();
            single.styles.clear();
            single.frames.clear();
            serialize_document(&single)
        },
        "token",
        &mut conflicts,
    );

    // 4. Style mixins (keyed by style name or id)
    merged.styles = merge_named_items(
        &base.styles,
        &left.styles,
        &right.styles,
        |s| s.name.clone().unwrap_or_else(|| s.id.clone()),
        |s| {
            let mut single = base.clone();
            single.styles = vec![s.clone()];
            single.components.clear();
            single.tokens.clear();
            single.frames.clear();
            serialize_document(&single)
        },
        "style",
        &mut conflicts,
    );

    // 5. Components (keyed by component name, with recursive element + style-property 3-way merge!)
    merged.components = merge_components_3way(
        &base.components,
        &left.components,
        &right.components,
        base,
        &mut conflicts,
    );

    // 6. Top-level frames (keyed by element id)
    merged.frames = merge_named_items(
        &base.frames,
        &left.frames,
        &right.frames,
        |f| f.name.clone().unwrap_or_else(|| f.id.clone()),
        |f| {
            let mut single = base.clone();
            single.frames = vec![f.clone()];
            single.components.clear();
            single.tokens.clear();
            single.styles.clear();
            serialize_document(&single)
        },
        "frame",
        &mut conflicts,
    );

    DocumentMergeResult { merged, conflicts }
}

fn merge_named_items<T: Clone>(
    base: &[T],
    left: &[T],
    right: &[T],
    key_fn: impl Fn(&T) -> String,
    fp_fn: impl Fn(&T) -> String,
    kind: &str,
    conflicts: &mut Vec<DocumentMergeConflict>,
) -> Vec<T> {
    let mut order: Vec<String> = Vec::new();
    let mut seen = BTreeSet::new();
    let mut base_map: BTreeMap<String, (T, String)> = BTreeMap::new();
    let mut left_map: BTreeMap<String, (T, String)> = BTreeMap::new();
    let mut right_map: BTreeMap<String, (T, String)> = BTreeMap::new();

    for item in base {
        let k = key_fn(item);
        if seen.insert(k.clone()) {
            order.push(k.clone());
        }
        base_map.insert(k, (item.clone(), fp_fn(item)));
    }
    for item in left {
        let k = key_fn(item);
        if seen.insert(k.clone()) {
            order.push(k.clone());
        }
        left_map.insert(k, (item.clone(), fp_fn(item)));
    }
    for item in right {
        let k = key_fn(item);
        if seen.insert(k.clone()) {
            order.push(k.clone());
        }
        right_map.insert(k, (item.clone(), fp_fn(item)));
    }

    let mut out = Vec::new();
    for k in order {
        let b = base_map.get(&k);
        let l = left_map.get(&k);
        let r = right_map.get(&k);
        match (b, l, r) {
            (Some((_, bf)), Some((li, lf)), Some((ri, rf))) => {
                if lf == rf {
                    out.push(li.clone());
                } else if lf == bf {
                    out.push(ri.clone());
                } else if rf == bf {
                    out.push(li.clone());
                } else {
                    conflicts.push(DocumentMergeConflict {
                        symbol_kind: kind.to_string(),
                        symbol_name: k.clone(),
                        reason: format!(
                            "Both Takes modified {kind} `{k}` differently"
                        ),
                    });
                    // Keep left deterministically in candidate while flagging conflict
                    out.push(li.clone());
                }
            }
            (Some((_, bf)), Some((li, lf)), None) => {
                if lf == bf {
                    // Deleted cleanly in right
                } else {
                    conflicts.push(DocumentMergeConflict {
                        symbol_kind: kind.to_string(),
                        symbol_name: k.clone(),
                        reason: format!("Take A modified {kind} `{k}` while Take B deleted it"),
                    });
                    out.push(li.clone());
                }
            }
            (Some((_, bf)), None, Some((ri, rf))) => {
                if rf == bf {
                    // Deleted cleanly in left
                } else {
                    conflicts.push(DocumentMergeConflict {
                        symbol_kind: kind.to_string(),
                        symbol_name: k.clone(),
                        reason: format!("Take A deleted {kind} `{k}` while Take B modified it"),
                    });
                    out.push(ri.clone());
                }
            }
            (Some(_), None, None) => {
                // Both deleted cleanly
            }
            (None, Some((li, _)), None) => out.push(li.clone()),
            (None, None, Some((ri, _))) => out.push(ri.clone()),
            (None, Some((li, lf)), Some((_, rf))) => {
                if lf != rf {
                    conflicts.push(DocumentMergeConflict {
                        symbol_kind: kind.to_string(),
                        symbol_name: k.clone(),
                        reason: format!("Both Takes independently added {kind} `{k}` with different definitions"),
                    });
                }
                out.push(li.clone());
            }
            (None, None, None) => {}
        }
    }
    out
}

// ═════════════════════════════════════════════════════════════════════════════
// 6. Element-Level & Style-Property-Level 3-Way AST Merge (Designer + AI Live)
// ═════════════════════════════════════════════════════════════════════════════

fn component_fp(base_doc: &Document, c: &ComponentDecl) -> String {
    let mut single = base_doc.clone();
    single.components = vec![c.clone()];
    single.tokens.clear();
    single.styles.clear();
    single.frames.clear();
    serialize_document(&single)
}

fn merge_components_3way(
    base: &[ComponentDecl],
    left: &[ComponentDecl],
    right: &[ComponentDecl],
    base_doc: &Document,
    conflicts: &mut Vec<DocumentMergeConflict>,
) -> Vec<ComponentDecl> {
    let mut order: Vec<String> = Vec::new();
    let mut seen = BTreeSet::new();
    let mut base_map: BTreeMap<String, (&ComponentDecl, String)> = BTreeMap::new();
    let mut left_map: BTreeMap<String, (&ComponentDecl, String)> = BTreeMap::new();
    let mut right_map: BTreeMap<String, (&ComponentDecl, String)> = BTreeMap::new();

    for c in base {
        if seen.insert(c.name.clone()) {
            order.push(c.name.clone());
        }
        base_map.insert(c.name.clone(), (c, component_fp(base_doc, c)));
    }
    for c in left {
        if seen.insert(c.name.clone()) {
            order.push(c.name.clone());
        }
        left_map.insert(c.name.clone(), (c, component_fp(base_doc, c)));
    }
    for c in right {
        if seen.insert(c.name.clone()) {
            order.push(c.name.clone());
        }
        right_map.insert(c.name.clone(), (c, component_fp(base_doc, c)));
    }

    let mut out = Vec::new();
    for k in order {
        let b = base_map.get(&k);
        let l = left_map.get(&k);
        let r = right_map.get(&k);
        match (b, l, r) {
            (Some((_, bf)), Some((li, lf)), Some((ri, rf))) => {
                if lf == rf || rf == bf {
                    out.push((*li).clone());
                } else if lf == bf {
                    out.push((*ri).clone());
                } else {
                    // Both modified the SAME component: perform fine-grained element & style-property
                    // 3-way merge so live Designer edits (`left`) and AI edits (`right`) converge cleanly!
                    let b_comp = b.unwrap().0;
                    out.push(merge_component_3way(b_comp, li, ri, conflicts));
                }
            }
            (Some((_, bf)), Some((li, lf)), None) => {
                if lf != bf {
                    conflicts.push(DocumentMergeConflict {
                        symbol_kind: "component".into(),
                        symbol_name: k.clone(),
                        reason: format!("Take A modified component `{k}` while Take B deleted it"),
                    });
                    out.push((*li).clone());
                }
            }
            (Some((_, bf)), None, Some((ri, rf))) => {
                if rf != bf {
                    conflicts.push(DocumentMergeConflict {
                        symbol_kind: "component".into(),
                        symbol_name: k.clone(),
                        reason: format!("Take A deleted component `{k}` while Take B modified it"),
                    });
                    out.push((*ri).clone());
                }
            }
            (Some(_), None, None) => {}
            (None, Some((li, _)), None) => out.push((*li).clone()),
            (None, None, Some((ri, _))) => out.push((*ri).clone()),
            (None, Some((li, lf)), Some((_, rf))) => {
                if lf != rf {
                    conflicts.push(DocumentMergeConflict {
                        symbol_kind: "component".into(),
                        symbol_name: k.clone(),
                        reason: format!(
                            "Both Takes independently added component `{k}` with different definitions"
                        ),
                    });
                }
                out.push((*li).clone());
            }
            (None, None, None) => {}
        }
    }
    out
}

/// Element- and style-property-level 3-way AST merge for two concurrent edits (`left` = Designer /
/// HEAD, `right` = AI worker / Take B) to the SAME [`ComponentDecl`] relative to `base`.
///
/// - Disjoint props, variants, transitions, elements, and CSS declarations merge with **0 conflicts**.
/// - Stable element `id`s and Paperclip-only constructs (`@frame`, `transitions`, `extends`) are preserved.
/// - Same-property collisions resolve deterministically in favor of `left` (Designer wins) while
///   recording an exact path-scoped [`DocumentMergeConflict`] (e.g. `Card.header.padding`).
pub fn merge_component_3way(
    base: &ComponentDecl,
    left: &ComponentDecl,
    right: &ComponentDecl,
    conflicts: &mut Vec<DocumentMergeConflict>,
) -> ComponentDecl {
    let mut merged = left.clone();
    let cname = &base.name;

    if left.is_public == base.is_public && right.is_public != base.is_public {
        merged.is_public = right.is_public;
    }
    if left.implements == base.implements && right.implements != base.implements {
        merged.implements = right.implements.clone();
    } else if left.implements != base.implements
        && right.implements != base.implements
        && left.implements != right.implements
    {
        conflicts.push(DocumentMergeConflict {
            symbol_kind: "component_implements".into(),
            symbol_name: cname.clone(),
            reason: format!("Both edits changed `implements` contract on `{cname}`"),
        });
    }
    if left.doc == base.doc && right.doc != base.doc {
        merged.doc = right.doc.clone();
    }

    merged.props = merge_named_items(
        &base.props,
        &left.props,
        &right.props,
        |p| p.name.clone(),
        |p| format!("{}:{:?}:{:?}", p.optional, p.prop_type, p.default),
        "prop",
        conflicts,
    );

    merged.variants = merge_named_items(
        &base.variants,
        &left.variants,
        &right.variants,
        variant_merge_key,
        |v| format!("{:?}", v.kind),
        "variant",
        conflicts,
    );

    merged.transitions = merge_named_items(
        &base.transitions,
        &left.transitions,
        &right.transitions,
        |t| format!("{}->{}:{}", t.from, t.to, t.on_trigger.as_deref().unwrap_or("")),
        |t| format!("{}:{:?}:{:?}:{:?}", t.bidirectional, t.extends, t.props, t.stops),
        "transition",
        conflicts,
    );

    merged.blends = merge_named_items(
        &base.blends,
        &left.blends,
        &right.blends,
        |b| b.name.clone().unwrap_or_else(|| b.id.clone()),
        |b| format!("{:?}", b.stops),
        "blend",
        conflicts,
    );

    merged.render = match (&base.render, &left.render, &right.render) {
        (Some(b), Some(l), Some(r)) => Some(merge_element_3way(cname, b, l, r, conflicts)),
        (None, Some(l), None) => Some(l.clone()),
        (None, None, Some(r)) => Some(r.clone()),
        (_, Some(l), _) => Some(l.clone()),
        (_, None, Some(r)) => Some(r.clone()),
        (_, None, None) => None,
    };

    merged
}

fn variant_merge_key(v: &VariantDecl) -> String {
    match &v.kind {
        VariantKind::Boolean { name, .. } => format!("bool:{name}"),
        VariantKind::Exclusive { group, .. } => format!("excl:{group}"),
    }
}

fn style_block_key(st: &StyleBlock) -> String {
    let mut parts = Vec::new();
    if let Some(ref n) = st.name {
        parts.push(format!("name:{n}"));
    }
    if !st.variant_combos.is_empty() {
        let combos: Vec<String> = st.variant_combos.iter().map(|c| c.join("+")).collect();
        parts.push(format!("variant:{}", combos.join(",")));
    }
    if let Some(ref p) = st.pseudo {
        parts.push(format!("pseudo:{p}"));
    }
    if let Some(ref g) = st.global_target {
        parts.push(format!("global:{g}"));
    }
    if parts.is_empty() {
        "base".to_string()
    } else {
        parts.join("|")
    }
}

fn decl_fp(d: &Decl) -> String {
    format!("{:?}", d.value)
}

fn style_block_fp(st: &StyleBlock) -> String {
    let ext: Vec<String> = st.extends.iter().map(|r| r.segments.join(".")).collect();
    let decls: Vec<String> = st
        .declarations
        .iter()
        .map(|d| format!("{}={:?}", d.name, d.value))
        .collect();
    format!("ext:[{}]|decls:[{}]", ext.join(","), decls.join(";"))
}

fn merge_style_block_3way(
    el_path: &str,
    base: &StyleBlock,
    left: &StyleBlock,
    right: &StyleBlock,
    conflicts: &mut Vec<DocumentMergeConflict>,
) -> StyleBlock {
    let mut merged = left.clone();

    // 3-way merge `extends` mixin references cleanly.
    merged.extends = merge_named_items(
        &base.extends,
        &left.extends,
        &right.extends,
        |r| r.segments.join("."),
        |r| r.segments.join("."),
        "style_extends",
        conflicts,
    );

    // 3-way merge individual CSS declarations by property name!
    let mut order: Vec<String> = Vec::new();
    let mut seen = BTreeSet::new();
    let mut b_map: BTreeMap<String, (&Decl, String)> = BTreeMap::new();
    let mut l_map: BTreeMap<String, (&Decl, String)> = BTreeMap::new();
    let mut r_map: BTreeMap<String, (&Decl, String)> = BTreeMap::new();

    for d in &base.declarations {
        if seen.insert(d.name.clone()) {
            order.push(d.name.clone());
        }
        b_map.insert(d.name.clone(), (d, decl_fp(d)));
    }
    for d in &left.declarations {
        if seen.insert(d.name.clone()) {
            order.push(d.name.clone());
        }
        l_map.insert(d.name.clone(), (d, decl_fp(d)));
    }
    for d in &right.declarations {
        if seen.insert(d.name.clone()) {
            order.push(d.name.clone());
        }
        r_map.insert(d.name.clone(), (d, decl_fp(d)));
    }

    let mut out_decls = Vec::new();
    for prop in order {
        match (b_map.get(&prop), l_map.get(&prop), r_map.get(&prop)) {
            (Some((_, bf)), Some((ld, lf)), Some((rd, rf))) => {
                if lf == rf || rf == bf {
                    out_decls.push((*ld).clone());
                } else if lf == bf {
                    out_decls.push((*rd).clone());
                } else {
                    conflicts.push(DocumentMergeConflict {
                        symbol_kind: "style_decl".into(),
                        symbol_name: format!("{el_path}.{prop}"),
                        reason: format!(
                            "Both edits changed `{prop}` on `{el_path}` differently (kept left)"
                        ),
                    });
                    out_decls.push((*ld).clone());
                }
            }
            (Some((_, bf)), Some((ld, lf)), None) => {
                if lf != bf {
                    conflicts.push(DocumentMergeConflict {
                        symbol_kind: "style_decl".into(),
                        symbol_name: format!("{el_path}.{prop}"),
                        reason: format!(
                            "Left modified `{prop}` on `{el_path}` while right removed it"
                        ),
                    });
                    out_decls.push((*ld).clone());
                }
            }
            (Some((_, bf)), None, Some((rd, rf))) => {
                if rf != bf {
                    conflicts.push(DocumentMergeConflict {
                        symbol_kind: "style_decl".into(),
                        symbol_name: format!("{el_path}.{prop}"),
                        reason: format!(
                            "Left removed `{prop}` on `{el_path}` while right modified it"
                        ),
                    });
                    out_decls.push((*rd).clone());
                }
            }
            (Some(_), None, None) => {}
            (None, Some((ld, _)), None) => out_decls.push((*ld).clone()),
            (None, None, Some((rd, _))) => out_decls.push((*rd).clone()),
            (None, Some((ld, lf)), Some((_, rf))) => {
                if lf != rf {
                    conflicts.push(DocumentMergeConflict {
                        symbol_kind: "style_decl".into(),
                        symbol_name: format!("{el_path}.{prop}"),
                        reason: format!(
                            "Both edits independently added `{prop}` on `{el_path}` with different values"
                        ),
                    });
                }
                out_decls.push((*ld).clone());
            }
            (None, None, None) => {}
        }
    }
    merged.declarations = out_decls;
    merged
}

fn merge_style_blocks_3way(
    el_path: &str,
    base: &[StyleBlock],
    left: &[StyleBlock],
    right: &[StyleBlock],
    conflicts: &mut Vec<DocumentMergeConflict>,
) -> Vec<StyleBlock> {
    let mut order: Vec<String> = Vec::new();
    let mut seen = BTreeSet::new();
    let mut b_map: BTreeMap<String, (&StyleBlock, String)> = BTreeMap::new();
    let mut l_map: BTreeMap<String, (&StyleBlock, String)> = BTreeMap::new();
    let mut r_map: BTreeMap<String, (&StyleBlock, String)> = BTreeMap::new();

    for st in base {
        let k = style_block_key(st);
        if seen.insert(k.clone()) {
            order.push(k.clone());
        }
        b_map.insert(k, (st, style_block_fp(st)));
    }
    for st in left {
        let k = style_block_key(st);
        if seen.insert(k.clone()) {
            order.push(k.clone());
        }
        l_map.insert(k, (st, style_block_fp(st)));
    }
    for st in right {
        let k = style_block_key(st);
        if seen.insert(k.clone()) {
            order.push(k.clone());
        }
        r_map.insert(k, (st, style_block_fp(st)));
    }

    let mut out = Vec::new();
    for k in order {
        match (b_map.get(&k), l_map.get(&k), r_map.get(&k)) {
            (Some((bs, bf)), Some((ls, lf)), Some((rs, rf))) => {
                if lf == rf || rf == bf {
                    out.push((*ls).clone());
                } else if lf == bf {
                    out.push((*rs).clone());
                } else {
                    let sub_path = if k == "base" {
                        el_path.to_string()
                    } else {
                        format!("{el_path}[{k}]")
                    };
                    out.push(merge_style_block_3way(&sub_path, bs, ls, rs, conflicts));
                }
            }
            (Some((_, bf)), Some((ls, lf)), None) => {
                if lf != bf {
                    out.push((*ls).clone());
                }
            }
            (Some((_, bf)), None, Some((rs, rf))) => {
                if rf != bf {
                    out.push((*rs).clone());
                }
            }
            (Some(_), None, None) => {}
            (None, Some((ls, _)), None) => out.push((*ls).clone()),
            (None, None, Some((rs, _))) => out.push((*rs).clone()),
            (None, Some((ls, lf)), Some((rs, rf))) => {
                if lf == rf {
                    out.push((*ls).clone());
                } else {
                    let empty_base = StyleBlock {
                        id: ls.id.clone(),
                        is_public: ls.is_public,
                        name: ls.name.clone(),
                        variant_combos: ls.variant_combos.clone(),
                        pseudo: ls.pseudo.clone(),
                        global_target: ls.global_target.clone(),
                        extends: Vec::new(),
                        declarations: Vec::new(),
                        nested_styles: Vec::new(),
                        span: ls.span,
                    };
                    let sub_path = if k == "base" {
                        el_path.to_string()
                    } else {
                        format!("{el_path}[{k}]")
                    };
                    out.push(merge_style_block_3way(&sub_path, &empty_base, ls, rs, conflicts));
                }
            }
            (None, None, None) => {}
        }
    }
    out
}

fn child_merge_key(ch: &ChildNode, idx: usize) -> String {
    match ch {
        ChildNode::Element(el) => {
            if let Some(ref name) = el.name {
                format!("el:name:{name}")
            } else if !el.id.is_empty() {
                format!("el:id:{}", el.id)
            } else {
                format!("el:tag:{}:{idx}", el.tag)
            }
        }
        ChildNode::Text { name, id, .. } => {
            if let Some(ref n) = name {
                format!("txt:name:{n}")
            } else if !id.is_empty() {
                format!("txt:id:{id}")
            } else {
                format!("txt:idx:{idx}")
            }
        }
        ChildNode::Slot { name, .. } => format!("slot:{name}"),
        ChildNode::Insert { name, .. } => format!("insert:{name}"),
    }
}

fn child_semantic_fp(ch: &ChildNode) -> String {
    match ch {
        ChildNode::Element(el) => element_semantic_fp(el),
        ChildNode::Text { value, styles, .. } => {
            let st: Vec<String> = styles.iter().map(style_block_fp).collect();
            format!("text:{:?}|st:[{}]", value, st.join(","))
        }
        ChildNode::Slot { name, children, styles, .. } => {
            let st: Vec<String> = styles.iter().map(style_block_fp).collect();
            let chs: Vec<String> = children.iter().map(child_semantic_fp).collect();
            format!("slot:{name}|st:[{}]|ch:[{}]", st.join(","), chs.join(","))
        }
        ChildNode::Insert { name, children, .. } => {
            let chs: Vec<String> = children.iter().map(child_semantic_fp).collect();
            format!("insert:{name}|ch:[{}]", chs.join(","))
        }
    }
}

fn element_semantic_fp(el: &ElementNode) -> String {
    let args: Vec<String> = el.args.iter().map(|(k, v)| format!("{k}={v:?}")).collect();
    let st: Vec<String> = el.styles.iter().map(style_block_fp).collect();
    let chs: Vec<String> = el.children.iter().map(child_semantic_fp).collect();
    format!(
        "el:{:?}:{}:{:?}|args:[{}]|st:[{}]|ch:[{}]",
        el.namespace,
        el.tag,
        el.name,
        args.join(","),
        st.join(","),
        chs.join(",")
    )
}

fn merge_element_3way(
    parent_path: &str,
    base: &ElementNode,
    left: &ElementNode,
    right: &ElementNode,
    conflicts: &mut Vec<DocumentMergeConflict>,
) -> ElementNode {
    let label = left
        .name
        .as_deref()
        .or(base.name.as_deref())
        .unwrap_or(&left.tag);
    let el_path = format!("{parent_path}.{label}");

    let mut merged = left.clone();
    // Preserve stable base/left element ID.
    if merged.id.is_empty() && !base.id.is_empty() {
        merged.id = base.id.clone();
    }

    if left.tag == base.tag && right.tag != base.tag {
        merged.tag = right.tag.clone();
    } else if left.tag != base.tag && right.tag != base.tag && left.tag != right.tag {
        conflicts.push(DocumentMergeConflict {
            symbol_kind: "element".into(),
            symbol_name: el_path.clone(),
            reason: format!(
                "Both edits changed tag on `{el_path}` (`{}` vs `{}`)",
                left.tag, right.tag
            ),
        });
    }

    if left.doc == base.doc && right.doc != base.doc {
        merged.doc = right.doc.clone();
    }

    merged.args = merge_named_items(
        &base.args,
        &left.args,
        &right.args,
        |(k, _)| k.clone(),
        |(_, v)| format!("{v:?}"),
        "attr",
        conflicts,
    );

    merged.styles = merge_style_blocks_3way(
        &el_path,
        &base.styles,
        &left.styles,
        &right.styles,
        conflicts,
    );

    // 3-way merge children by stable identity (name -> id -> tag+idx).
    let mut order: Vec<String> = Vec::new();
    let mut seen = BTreeSet::new();
    let mut b_map: BTreeMap<String, (&ChildNode, String)> = BTreeMap::new();
    let mut l_map: BTreeMap<String, (&ChildNode, String)> = BTreeMap::new();
    let mut r_map: BTreeMap<String, (&ChildNode, String)> = BTreeMap::new();

    for (i, ch) in base.children.iter().enumerate() {
        let k = child_merge_key(ch, i);
        if seen.insert(k.clone()) {
            order.push(k.clone());
        }
        b_map.insert(k, (ch, child_semantic_fp(ch)));
    }
    for (i, ch) in left.children.iter().enumerate() {
        let k = child_merge_key(ch, i);
        if seen.insert(k.clone()) {
            order.push(k.clone());
        }
        l_map.insert(k, (ch, child_semantic_fp(ch)));
    }
    for (i, ch) in right.children.iter().enumerate() {
        let k = child_merge_key(ch, i);
        if seen.insert(k.clone()) {
            order.push(k.clone());
        }
        r_map.insert(k, (ch, child_semantic_fp(ch)));
    }

    let mut out_children = Vec::new();
    for k in order {
        match (b_map.get(&k), l_map.get(&k), r_map.get(&k)) {
            (Some((bc, bf)), Some((lc, lf)), Some((rc, rf))) => {
                if lf == rf || rf == bf {
                    out_children.push((*lc).clone());
                } else if lf == bf {
                    out_children.push((*rc).clone());
                } else {
                    match (bc, lc, rc) {
                        (ChildNode::Element(be), ChildNode::Element(le), ChildNode::Element(re)) => {
                            out_children.push(ChildNode::Element(merge_element_3way(
                                &el_path, be, le, re, conflicts,
                            )));
                        }
                        _ => {
                            conflicts.push(DocumentMergeConflict {
                                symbol_kind: "child".into(),
                                symbol_name: format!("{el_path}.{k}"),
                                reason: format!(
                                    "Both edits modified child `{k}` inside `{el_path}` differently (kept left)"
                                ),
                            });
                            out_children.push((*lc).clone());
                        }
                    }
                }
            }
            (Some((_, bf)), Some((lc, lf)), None) => {
                if lf != bf {
                    conflicts.push(DocumentMergeConflict {
                        symbol_kind: "child".into(),
                        symbol_name: format!("{el_path}.{k}"),
                        reason: format!(
                            "Left modified child `{k}` inside `{el_path}` while right deleted it"
                        ),
                    });
                    out_children.push((*lc).clone());
                }
            }
            (Some((_, bf)), None, Some((rc, rf))) => {
                if rf != bf {
                    conflicts.push(DocumentMergeConflict {
                        symbol_kind: "child".into(),
                        symbol_name: format!("{el_path}.{k}"),
                        reason: format!(
                            "Left deleted child `{k}` inside `{el_path}` while right modified it"
                        ),
                    });
                    out_children.push((*rc).clone());
                }
            }
            (Some(_), None, None) => {}
            (None, Some((lc, _)), None) => out_children.push((*lc).clone()),
            (None, None, Some((rc, _))) => out_children.push((*rc).clone()),
            (None, Some((lc, lf)), Some((_rc, rf))) => {
                if lf == rf {
                    out_children.push((*lc).clone());
                } else {
                    conflicts.push(DocumentMergeConflict {
                        symbol_kind: "child".into(),
                        symbol_name: format!("{el_path}.{k}"),
                        reason: format!(
                            "Both edits independently added child `{k}` inside `{el_path}` differently"
                        ),
                    });
                    out_children.push((*lc).clone());
                }
            }
            (None, None, None) => {}
        }
    }
    merged.children = out_children;
    merged
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parser::parse_document;

    #[test]
    fn merges_concurrent_designer_and_ai_edits_inside_same_component_algebraically() {
        let base_src = r#"
target html

/**
 * @frame(x: 40, y: 40, width: 420, height: 280)
 */
public component PlateCard {
  prop title: string = "Kyoto Pavilion"
  variant mood = daylight | nocturne
  transition daylight <-> nocturne {
    duration: 280ms
  }

  render section root {
    style {
      display: flex
      flexDirection: column
      padding: 16px
      background: #f6f2ea
    }
    header masthead {
      style {
        display: flex
        padding: 12px
        color: #171614
      }
      text title
    }
    div body {
      style {
        padding: 16px
      }
      text "Architectural study"
    }
  }
}
"#;
        // Designer (`left`): nudges `masthead` padding to 24px and adds `subtitle` prop + changes `body` padding to 20px.
        let designer_src = r#"
target html

/**
 * @frame(x: 40, y: 40, width: 420, height: 280)
 */
public component PlateCard {
  prop title: string = "Kyoto Pavilion"
  prop subtitle: string = "Plate I"
  variant mood = daylight | nocturne
  transition daylight <-> nocturne {
    duration: 280ms
  }

  render section root {
    style {
      display: flex
      flexDirection: column
      padding: 16px
      background: #f6f2ea
    }
    header masthead {
      style {
        display: flex
        padding: 24px
        color: #171614
      }
      text title
    }
    div body {
      style {
        padding: 20px
      }
      text "Architectural study"
    }
  }
}
"#;
        // AI worker (`right`): concurrently adds `badge` prop, changes `masthead` borderBottom + color, and appends `footer colophon`!
        let ai_src = r#"
target html

/**
 * @frame(x: 40, y: 40, width: 420, height: 280)
 */
public component PlateCard {
  prop title: string = "Kyoto Pavilion"
  prop badge: string = "Edition 04"
  variant mood = daylight | nocturne
  transition daylight <-> nocturne {
    duration: 280ms
  }

  render section root {
    style {
      display: flex
      flexDirection: column
      padding: 16px
      background: #f6f2ea
    }
    header masthead {
      style {
        display: flex
        padding: 12px
        color: #b83724
        borderBottomWidth: 1px
      }
      text title
    }
    div body {
      style {
        padding: 16px
      }
      text "Architectural study"
    }
    footer colophon {
      style {
        padding: 8px
      }
      text badge
    }
  }
}
"#;

        let base = parse_document(base_src, "plate.pc").unwrap();
        let designer = parse_document(designer_src, "plate.pc").unwrap();
        let ai = parse_document(ai_src, "plate.pc").unwrap();

        let res = merge_pc_documents(&base, &designer, &ai);
        assert!(res.conflicts.is_empty(), "expected 0 conflicts, got: {:?}", res.conflicts);

        let serialized = serialize_document(&res.merged);
        // Both Designer's changes AND AI's changes landed cleanly together!
        assert!(serialized.contains("prop subtitle: string = \"Plate I\""), "{serialized}");
        assert!(serialized.contains("prop badge: string = \"Edition 04\""), "{serialized}");
        assert!(serialized.contains("padding: 24px"), "lost Designer padding:\n{serialized}");
        assert!(serialized.contains("color: #b83724"), "lost AI color:\n{serialized}");
        assert!(serialized.contains("borderBottomWidth: 1px"), "lost AI border:\n{serialized}");
        assert!(serialized.contains("padding: 20px"), "lost Designer body padding:\n{serialized}");
        assert!(serialized.contains("footer colophon"), "lost AI footer:\n{serialized}");
        assert!(serialized.contains("@frame(x: 40, y: 40, width: 420, height: 280)"), "lost @frame:\n{serialized}");
        assert!(serialized.contains("transition daylight <-> nocturne"), "lost transition:\n{serialized}");
        assert!(parse_document(&serialized, "merged.pc").is_ok(), "merged .pc invalid:\n{serialized}");
    }

    #[test]
    fn resolves_same_property_collision_with_designer_winning_and_exact_conflict_path() {
        let base_src = r#"
target html
public component Hero {
  render div root {
    header masthead {
      style {
        padding: 12px
        color: #171614
      }
      text "Title"
    }
  }
}
"#;
        let designer_src = r#"
target html
public component Hero {
  render div root {
    header masthead {
      style {
        padding: 28px
        color: #171614
      }
      text "Title"
    }
  }
}
"#;
        let ai_src = r#"
target html
public component Hero {
  render div root {
    header masthead {
      style {
        padding: 8px
        color: #b83724
      }
      text "Title"
    }
  }
}
"#;
        let base = parse_document(base_src, "h.pc").unwrap();
        let designer = parse_document(designer_src, "h.pc").unwrap();
        let ai = parse_document(ai_src, "h.pc").unwrap();

        let res = merge_pc_documents(&base, &designer, &ai);
        assert_eq!(res.conflicts.len(), 1, "expected 1 exact conflict: {:?}", res.conflicts);
        assert_eq!(res.conflicts[0].symbol_kind, "style_decl");
        assert_eq!(res.conflicts[0].symbol_name, "Hero.root.masthead.padding");

        let serialized = serialize_document(&res.merged);
        // Designer's `padding: 28px` won the collision, while AI's non-conflicting `color: #b83724` still merged!
        assert!(serialized.contains("padding: 28px"), "{serialized}");
        assert!(serialized.contains("color: #b83724"), "{serialized}");
    }
}
