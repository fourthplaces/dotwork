//! Component, top-level canvas frame, child-list, and recursive element 3-way AST merging.

use std::collections::{BTreeMap, BTreeSet};

use crate::ast::*;
use crate::serialize::serialize_document;

use super::align::{align_children_3way_keys, align_frames_3way_keys};
use super::doc::{decls_fp, merge_doc_comment_3way, prop_fp};
use super::order::{compute_3way_order, merge_named_items};
use super::style::{merge_overrides_3way, merge_style_blocks_3way, override_fp, style_block_fp};
use super::DocumentMergeConflict;

fn component_fp(base_doc: &Document, c: &ComponentDecl) -> String {
    let mut single = base_doc.clone();
    single.components = vec![c.clone()];
    single.tokens.clear();
    single.styles.clear();
    single.frames.clear();
    single.types.clear();
    single.token_variants.clear();
    single.namespaces.clear();
    serialize_document(&single)
}

pub(super) fn merge_components_3way(
    base: &[ComponentDecl],
    left: &[ComponentDecl],
    right: &[ComponentDecl],
    base_doc: &Document,
    conflicts: &mut Vec<DocumentMergeConflict>,
) -> Vec<ComponentDecl> {
    let mut base_keys = Vec::new();
    let mut left_keys = Vec::new();
    let mut right_keys = Vec::new();
    let mut all_keys = BTreeSet::new();
    let mut base_map: BTreeMap<String, (&ComponentDecl, String)> = BTreeMap::new();
    let mut left_map: BTreeMap<String, (&ComponentDecl, String)> = BTreeMap::new();
    let mut right_map: BTreeMap<String, (&ComponentDecl, String)> = BTreeMap::new();

    for c in base {
        if !base_map.contains_key(&c.name) {
            base_keys.push(c.name.clone());
        }
        all_keys.insert(c.name.clone());
        base_map.insert(c.name.clone(), (c, component_fp(base_doc, c)));
    }
    for c in left {
        if !left_map.contains_key(&c.name) {
            left_keys.push(c.name.clone());
        }
        all_keys.insert(c.name.clone());
        left_map.insert(c.name.clone(), (c, component_fp(base_doc, c)));
    }
    for c in right {
        if !right_map.contains_key(&c.name) {
            right_keys.push(c.name.clone());
        }
        all_keys.insert(c.name.clone());
        right_map.insert(c.name.clone(), (c, component_fp(base_doc, c)));
    }

    let mut resolved: BTreeMap<String, ComponentDecl> = BTreeMap::new();
    for k in all_keys {
        match (base_map.get(&k), left_map.get(&k), right_map.get(&k)) {
            (Some((b_comp, bf)), Some((li, lf)), Some((ri, rf))) => {
                if lf == rf || rf == bf {
                    resolved.insert(k, (*li).clone());
                } else if lf == bf {
                    resolved.insert(k, (*ri).clone());
                } else {
                    resolved.insert(k, merge_component_3way(b_comp, li, ri, conflicts));
                }
            }
            (Some((_, bf)), Some((li, lf)), None) => {
                if lf != bf {
                    conflicts.push(DocumentMergeConflict {
                        symbol_kind: "component".into(),
                        symbol_name: k.clone(),
                        reason: format!("Take A modified component `{k}` while Take B deleted it"),
                    });
                    resolved.insert(k, (*li).clone());
                }
            }
            (Some((_, bf)), None, Some((ri, rf))) => {
                if rf != bf {
                    conflicts.push(DocumentMergeConflict {
                        symbol_kind: "component".into(),
                        symbol_name: k.clone(),
                        reason: format!("Take A deleted component `{k}` while Take B modified it"),
                    });
                    resolved.insert(k, (*ri).clone());
                }
            }
            (Some(_), None, None) => {}
            (None, Some((li, _)), None) => {
                resolved.insert(k, (*li).clone());
            }
            (None, None, Some((ri, _))) => {
                resolved.insert(k, (*ri).clone());
            }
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
                resolved.insert(k, (*li).clone());
            }
            (None, None, None) => {}
        }
    }

    let surviving: BTreeSet<String> = resolved.keys().cloned().collect();
    let ordered = compute_3way_order(&base_keys, &left_keys, &right_keys, &surviving, "components", conflicts);
    ordered.into_iter().filter_map(|k| resolved.remove(&k)).collect()
}


pub(super) fn merge_frames_3way(
    base: &[ElementNode],
    left: &[ElementNode],
    right: &[ElementNode],
    conflicts: &mut Vec<DocumentMergeConflict>,
) -> Vec<ElementNode> {
    let (base_keys, left_keys, right_keys) = align_frames_3way_keys(base, left, right);
    let mut all_keys = BTreeSet::new();
    let mut b_map: BTreeMap<String, (&ElementNode, String)> = BTreeMap::new();
    let mut l_map: BTreeMap<String, (&ElementNode, String)> = BTreeMap::new();
    let mut r_map: BTreeMap<String, (&ElementNode, String)> = BTreeMap::new();

    for (f, k) in base.iter().zip(base_keys.iter()) {
        all_keys.insert(k.clone());
        b_map.insert(k.clone(), (f, element_semantic_fp(f)));
    }
    for (f, k) in left.iter().zip(left_keys.iter()) {
        all_keys.insert(k.clone());
        l_map.insert(k.clone(), (f, element_semantic_fp(f)));
    }
    for (f, k) in right.iter().zip(right_keys.iter()) {
        all_keys.insert(k.clone());
        r_map.insert(k.clone(), (f, element_semantic_fp(f)));
    }

    let mut resolved: BTreeMap<String, ElementNode> = BTreeMap::new();
    for k in all_keys {
        match (b_map.get(&k), l_map.get(&k), r_map.get(&k)) {
            (Some((bf_el, bf)), Some((lf_el, lf)), Some((rf_el, rf))) => {
                if lf == rf || rf == bf {
                    resolved.insert(k, (*lf_el).clone());
                } else if lf == bf {
                    resolved.insert(k, (*rf_el).clone());
                } else {
                    resolved.insert(k, merge_element_3way("frame", bf_el, lf_el, rf_el, conflicts));
                }
            }
            (Some((_, bf)), Some((lf_el, lf)), None) => {
                if lf != bf {
                    conflicts.push(DocumentMergeConflict {
                        symbol_kind: "frame".into(),
                        symbol_name: k.clone(),
                        reason: format!("Left modified frame `{k}` while right deleted it"),
                    });
                    resolved.insert(k, (*lf_el).clone());
                }
            }
            (Some((_, bf)), None, Some((rf_el, rf))) => {
                if rf != bf {
                    conflicts.push(DocumentMergeConflict {
                        symbol_kind: "frame".into(),
                        symbol_name: k.clone(),
                        reason: format!("Left deleted frame `{k}` while right modified it"),
                    });
                    resolved.insert(k, (*rf_el).clone());
                }
            }
            (Some(_), None, None) => {}
            (None, Some((lf_el, _)), None) => {
                resolved.insert(k, (*lf_el).clone());
            }
            (None, None, Some((rf_el, _))) => {
                resolved.insert(k, (*rf_el).clone());
            }
            (None, Some((lf_el, lf)), Some((_, rf))) => {
                if lf != rf {
                    conflicts.push(DocumentMergeConflict {
                        symbol_kind: "frame".into(),
                        symbol_name: k.clone(),
                        reason: format!("Both edits independently added frame `{k}` differently"),
                    });
                }
                resolved.insert(k, (*lf_el).clone());
            }
            (None, None, None) => {}
        }
    }

    let surviving: BTreeSet<String> = resolved.keys().cloned().collect();
    let ordered = compute_3way_order(&base_keys, &left_keys, &right_keys, &surviving, "frames", conflicts);
    ordered.into_iter().filter_map(|k| resolved.remove(&k)).collect()
}

/// Element- and style-property-level 3-way AST merge for two concurrent edits (`left` = Designer /
/// HEAD, `right` = AI worker / Peer) to the SAME [`ComponentDecl`] relative to `base`.
///
/// - Disjoint props, prop namespaces, scripts, variants, transitions, blends, elements, overrides,
///   text values vs. text styles, and CSS declarations merge with **0 conflicts**.
/// - Stable element `id`s, `@frame` doc comments, reorders, and Paperclip-only constructs survive.
/// - Same-property collisions resolve deterministically in favor of `left` (Designer wins) while
///   recording an exact path-scoped [`DocumentMergeConflict`] (e.g. `Card.root.header.padding`).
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
    merged.doc = merge_doc_comment_3way(cname, &base.doc, &left.doc, &right.doc, conflicts);

    merged.scripts = merge_named_items(
        &base.scripts,
        &left.scripts,
        &right.scripts,
        |s| format!("{:?}", s.args),
        |s| format!("{:?}", s.args),
        "script",
        conflicts,
    );

    merged.props = merge_named_items(
        &base.props,
        &left.props,
        &right.props,
        |p| p.name.clone(),
        prop_fp,
        "prop",
        conflicts,
    );

    merged.namespaces = merge_named_items(
        &base.namespaces,
        &left.namespaces,
        &right.namespaces,
        |ns| ns.name.clone(),
        |ns| ns.props.iter().map(prop_fp).collect::<Vec<_>>().join(";"),
        "prop_namespace",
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
        |t| format!("{}:{:?}:{}:{:?}", t.bidirectional, t.extends, decls_fp(&t.props), t.stops),
        "transition",
        conflicts,
    );

    merged.blends = merge_named_items(
        &base.blends,
        &left.blends,
        &right.blends,
        |b| b.name.clone().unwrap_or_else(|| format!("driver:{}", b.driver)),
        |b| format!("{}:{}:{:?}", b.driver, decls_fp(&b.props), b.stops),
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


pub(super) fn child_semantic_fp(ch: &ChildNode) -> String {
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

pub(super) fn element_semantic_fp(el: &ElementNode) -> String {
    let args: Vec<String> = el.args.iter().map(|(k, v)| format!("{k}={v:?}")).collect();
    let st: Vec<String> = el.styles.iter().map(style_block_fp).collect();
    let ovs: Vec<String> = el.overrides.iter().map(override_fp).collect();
    let chs: Vec<String> = el.children.iter().map(child_semantic_fp).collect();
    format!(
        "el:{:?}:{}:{:?}:{:?}|doc:{:?}|args:[{}]|st:[{}]|ovs:[{}]|ch:[{}]",
        el.namespace,
        el.tag,
        el.name,
        el.extends,
        el.doc,
        args.join(","),
        st.join(","),
        ovs.join(";"),
        chs.join(",")
    )
}

fn merge_children_3way(
    el_path: &str,
    base_children: &[ChildNode],
    left_children: &[ChildNode],
    right_children: &[ChildNode],
    conflicts: &mut Vec<DocumentMergeConflict>,
) -> Vec<ChildNode> {
    let (base_keys, left_keys, right_keys) =
        align_children_3way_keys(base_children, left_children, right_children);
    let mut all_keys = BTreeSet::new();
    let mut b_map: BTreeMap<String, (&ChildNode, String)> = BTreeMap::new();
    let mut l_map: BTreeMap<String, (&ChildNode, String)> = BTreeMap::new();
    let mut r_map: BTreeMap<String, (&ChildNode, String)> = BTreeMap::new();

    for (ch, k) in base_children.iter().zip(base_keys.iter()) {
        all_keys.insert(k.clone());
        b_map.insert(k.clone(), (ch, child_semantic_fp(ch)));
    }
    for (ch, k) in left_children.iter().zip(left_keys.iter()) {
        all_keys.insert(k.clone());
        l_map.insert(k.clone(), (ch, child_semantic_fp(ch)));
    }
    for (ch, k) in right_children.iter().zip(right_keys.iter()) {
        all_keys.insert(k.clone());
        r_map.insert(k.clone(), (ch, child_semantic_fp(ch)));
    }

    let mut resolved: BTreeMap<String, ChildNode> = BTreeMap::new();
    for k in all_keys {
        match (b_map.get(&k), l_map.get(&k), r_map.get(&k)) {
            (Some((bc, bf)), Some((lc, lf)), Some((rc, rf))) => {
                if lf == rf || rf == bf {
                    resolved.insert(k, (*lc).clone());
                } else if lf == bf {
                    resolved.insert(k, (*rc).clone());
                } else {
                    match (bc, lc, rc) {
                        (ChildNode::Element(be), ChildNode::Element(le), ChildNode::Element(re)) => {
                            resolved.insert(
                                k,
                                ChildNode::Element(merge_element_3way(el_path, be, le, re, conflicts)),
                            );
                        }
                        (
                            ChildNode::Text { value: bv, styles: bs, .. },
                            ChildNode::Text { id: lid, name: ln, value: lv, styles: ls, span: lsp },
                            ChildNode::Text { value: rv, styles: rs, .. },
                        ) => {
                            let text_path = format!("{el_path}.{k}");
                            let merged_value = if lv == bv && rv != bv {
                                rv.clone()
                            } else if lv != bv && rv != bv && lv != rv {
                                conflicts.push(DocumentMergeConflict {
                                    symbol_kind: "text".into(),
                                    symbol_name: text_path.clone(),
                                    reason: format!(
                                        "Both edits changed text `{k}` inside `{el_path}` differently (kept left)"
                                    ),
                                });
                                lv.clone()
                            } else {
                                lv.clone()
                            };
                            let merged_styles = merge_style_blocks_3way(&text_path, bs, ls, rs, conflicts);
                            resolved.insert(
                                k,
                                ChildNode::Text {
                                    id: lid.clone(),
                                    name: ln.clone(),
                                    value: merged_value,
                                    styles: merged_styles,
                                    span: *lsp,
                                },
                            );
                        }
                        (
                            ChildNode::Slot { styles: bs, children: bch, .. },
                            ChildNode::Slot { id: lid, name: ln, styles: ls, children: lch, span: lsp },
                            ChildNode::Slot { styles: rs, children: rch, .. },
                        ) => {
                            let slot_path = format!("{el_path}.slot({ln})");
                            let merged_styles = merge_style_blocks_3way(&slot_path, bs, ls, rs, conflicts);
                            let merged_children = merge_children_3way(&slot_path, bch, lch, rch, conflicts);
                            resolved.insert(
                                k,
                                ChildNode::Slot {
                                    id: lid.clone(),
                                    name: ln.clone(),
                                    styles: merged_styles,
                                    children: merged_children,
                                    span: *lsp,
                                },
                            );
                        }
                        (
                            ChildNode::Insert { children: bch, .. },
                            ChildNode::Insert { id: lid, name: ln, children: lch, span: lsp },
                            ChildNode::Insert { children: rch, .. },
                        ) => {
                            let ins_path = format!("{el_path}.insert({ln})");
                            let merged_children = merge_children_3way(&ins_path, bch, lch, rch, conflicts);
                            resolved.insert(
                                k,
                                ChildNode::Insert {
                                    id: lid.clone(),
                                    name: ln.clone(),
                                    children: merged_children,
                                    span: *lsp,
                                },
                            );
                        }
                        _ => {
                            conflicts.push(DocumentMergeConflict {
                                symbol_kind: "child".into(),
                                symbol_name: format!("{el_path}.{k}"),
                                reason: format!(
                                    "Both edits modified child `{k}` inside `{el_path}` differently (kept left)"
                                ),
                            });
                            resolved.insert(k, (*lc).clone());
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
                    resolved.insert(k, (*lc).clone());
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
                    resolved.insert(k, (*rc).clone());
                }
            }
            (Some(_), None, None) => {}
            (None, Some((lc, _)), None) => {
                resolved.insert(k, (*lc).clone());
            }
            (None, None, Some((rc, _))) => {
                resolved.insert(k, (*rc).clone());
            }
            (None, Some((lc, lf)), Some((_rc, rf))) => {
                if lf != rf {
                    conflicts.push(DocumentMergeConflict {
                        symbol_kind: "child".into(),
                        symbol_name: format!("{el_path}.{k}"),
                        reason: format!(
                            "Both edits independently added child `{k}` inside `{el_path}` differently"
                        ),
                    });
                }
                resolved.insert(k, (*lc).clone());
            }
            (None, None, None) => {}
        }
    }

    let surviving: BTreeSet<String> = resolved.keys().cloned().collect();
    let ordered = compute_3way_order(&base_keys, &left_keys, &right_keys, &surviving, el_path, conflicts);
    ordered.into_iter().filter_map(|k| resolved.remove(&k)).collect()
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
    if merged.id.is_empty() && !base.id.is_empty() {
        merged.id = base.id.clone();
    }

    if left.namespace == base.namespace && right.namespace != base.namespace {
        merged.namespace = right.namespace.clone();
    }
    if left.extends == base.extends && right.extends != base.extends {
        merged.extends = right.extends.clone();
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

    merged.doc = merge_doc_comment_3way(&el_path, &base.doc, &left.doc, &right.doc, conflicts);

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

    merged.overrides = merge_overrides_3way(
        &el_path,
        &base.overrides,
        &left.overrides,
        &right.overrides,
        conflicts,
    );

    merged.children = merge_children_3way(
        &el_path,
        &base.children,
        &left.children,
        &right.children,
        conflicts,
    );

    merged
}

