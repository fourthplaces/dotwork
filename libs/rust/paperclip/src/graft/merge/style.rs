//! Style-block, CSS declaration, nested style, and component-instance override 3-way merging.

use std::collections::{BTreeMap, BTreeSet};

use crate::ast::*;

use super::order::{compute_3way_order, merge_named_items};
use super::DocumentMergeConflict;

pub(super) fn style_block_key(st: &StyleBlock) -> String {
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

pub(super) fn decl_fp(d: &Decl) -> String {
    format!("{:?}", d.value)
}

pub(super) fn style_block_fp(st: &StyleBlock) -> String {
    let ext: Vec<String> = st.extends.iter().map(|r| r.segments.join(".")).collect();
    let decls: Vec<String> = st
        .declarations
        .iter()
        .map(|d| format!("{}={:?}", d.name, d.value))
        .collect();
    let nested: Vec<String> = st
        .nested_styles
        .iter()
        .map(|ns| format!("{}({})", style_block_key(ns), style_block_fp(ns)))
        .collect();
    format!(
        "pub:{}|ext:[{}]|decls:[{}]|nested:[{}]",
        st.is_public,
        ext.join(","),
        decls.join(";"),
        nested.join(";")
    )
}

fn merge_style_block_3way(
    el_path: &str,
    base: &StyleBlock,
    left: &StyleBlock,
    right: &StyleBlock,
    conflicts: &mut Vec<DocumentMergeConflict>,
) -> StyleBlock {
    let mut merged = left.clone();

    if left.is_public == base.is_public && right.is_public != base.is_public {
        merged.is_public = right.is_public;
    }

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
    let mut base_keys = Vec::new();
    let mut left_keys = Vec::new();
    let mut right_keys = Vec::new();
    let mut all_keys = BTreeSet::new();
    let mut b_map: BTreeMap<String, (&Decl, String)> = BTreeMap::new();
    let mut l_map: BTreeMap<String, (&Decl, String)> = BTreeMap::new();
    let mut r_map: BTreeMap<String, (&Decl, String)> = BTreeMap::new();

    for d in &base.declarations {
        if !b_map.contains_key(&d.name) {
            base_keys.push(d.name.clone());
        }
        all_keys.insert(d.name.clone());
        b_map.insert(d.name.clone(), (d, decl_fp(d)));
    }
    for d in &left.declarations {
        if !l_map.contains_key(&d.name) {
            left_keys.push(d.name.clone());
        }
        all_keys.insert(d.name.clone());
        l_map.insert(d.name.clone(), (d, decl_fp(d)));
    }
    for d in &right.declarations {
        if !r_map.contains_key(&d.name) {
            right_keys.push(d.name.clone());
        }
        all_keys.insert(d.name.clone());
        r_map.insert(d.name.clone(), (d, decl_fp(d)));
    }

    let mut resolved: BTreeMap<String, Decl> = BTreeMap::new();
    for prop in all_keys {
        match (b_map.get(&prop), l_map.get(&prop), r_map.get(&prop)) {
            (Some((_, bf)), Some((ld, lf)), Some((rd, rf))) => {
                if lf == rf || rf == bf {
                    resolved.insert(prop, (*ld).clone());
                } else if lf == bf {
                    resolved.insert(prop, (*rd).clone());
                } else {
                    conflicts.push(DocumentMergeConflict {
                        symbol_kind: "style_decl".into(),
                        symbol_name: format!("{el_path}.{prop}"),
                        reason: format!(
                            "Both edits changed `{prop}` on `{el_path}` differently (kept left)"
                        ),
                    });
                    resolved.insert(prop, (*ld).clone());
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
                    resolved.insert(prop, (*ld).clone());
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
                    resolved.insert(prop, (*rd).clone());
                }
            }
            (Some(_), None, None) => {}
            (None, Some((ld, _)), None) => {
                resolved.insert(prop, (*ld).clone());
            }
            (None, None, Some((rd, _))) => {
                resolved.insert(prop, (*rd).clone());
            }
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
                resolved.insert(prop, (*ld).clone());
            }
            (None, None, None) => {}
        }
    }
    let surviving: BTreeSet<String> = resolved.keys().cloned().collect();
    let ordered = compute_3way_order(&base_keys, &left_keys, &right_keys, &surviving, el_path, conflicts);
    merged.declarations = ordered.into_iter().filter_map(|k| resolved.remove(&k)).collect();

    // Recursively 3-way merge `nested_styles` inside `public style` blocks!
    merged.nested_styles = merge_style_blocks_3way(
        el_path,
        &base.nested_styles,
        &left.nested_styles,
        &right.nested_styles,
        conflicts,
    );

    merged
}

pub(super) fn merge_style_blocks_3way(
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
        let sub_path = if k == "base" {
            el_path.to_string()
        } else {
            format!("{el_path}[{k}]")
        };
        match (b_map.get(&k), l_map.get(&k), r_map.get(&k)) {
            (Some((bs, bf)), Some((ls, lf)), Some((rs, rf))) => {
                if lf == rf || rf == bf {
                    out.push((*ls).clone());
                } else if lf == bf {
                    out.push((*rs).clone());
                } else {
                    out.push(merge_style_block_3way(&sub_path, bs, ls, rs, conflicts));
                }
            }
            (Some((_, bf)), Some((ls, lf)), None) => {
                if lf != bf {
                    conflicts.push(DocumentMergeConflict {
                        symbol_kind: "style".into(),
                        symbol_name: sub_path,
                        reason: format!("Left modified style block `{k}` while right deleted it"),
                    });
                    out.push((*ls).clone());
                }
            }
            (Some((_, bf)), None, Some((rs, rf))) => {
                if rf != bf {
                    conflicts.push(DocumentMergeConflict {
                        symbol_kind: "style".into(),
                        symbol_name: sub_path,
                        reason: format!("Left deleted style block `{k}` while right modified it"),
                    });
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
                    out.push(merge_style_block_3way(&sub_path, &empty_base, ls, rs, conflicts));
                }
            }
            (None, None, None) => {}
        }
    }
    out
}

pub(super) fn override_fp(o: &OverrideNode) -> String {
    let st: Vec<String> = o.styles.iter().map(style_block_fp).collect();
    let attrs: Vec<String> = o.attrs.iter().map(|(k, v)| format!("{k}={v:?}")).collect();
    format!(
        "path:{}|st:[{}]|attrs:[{}]|vars:[{}]|text:{:?}",
        o.path.join("."),
        st.join(";"),
        attrs.join(","),
        o.variants.join(","),
        o.text
    )
}

fn merge_override_node_3way(
    el_path: &str,
    base: &OverrideNode,
    left: &OverrideNode,
    right: &OverrideNode,
    conflicts: &mut Vec<DocumentMergeConflict>,
) -> OverrideNode {
    let ov_path = format!("{el_path}.override({})", base.path.join("."));
    let mut merged = left.clone();

    merged.styles = merge_style_blocks_3way(&ov_path, &base.styles, &left.styles, &right.styles, conflicts);
    merged.attrs = merge_named_items(
        &base.attrs,
        &left.attrs,
        &right.attrs,
        |(k, _)| k.clone(),
        |(_, v)| format!("{v:?}"),
        "override_attr",
        conflicts,
    );
    merged.variants = merge_named_items(
        &base.variants,
        &left.variants,
        &right.variants,
        |v| v.clone(),
        |v| v.clone(),
        "override_variant",
        conflicts,
    );

    if left.text == base.text && right.text != base.text {
        merged.text = right.text.clone();
    } else if left.text != base.text && right.text != base.text && left.text != right.text {
        conflicts.push(DocumentMergeConflict {
            symbol_kind: "override_text".into(),
            symbol_name: ov_path,
            reason: "Both edits changed override text differently (kept left)".into(),
        });
    }

    merged
}

pub(super) fn merge_overrides_3way(
    el_path: &str,
    base: &[OverrideNode],
    left: &[OverrideNode],
    right: &[OverrideNode],
    conflicts: &mut Vec<DocumentMergeConflict>,
) -> Vec<OverrideNode> {
    let mut order = Vec::new();
    let mut seen = BTreeSet::new();
    let mut b_map: BTreeMap<String, (&OverrideNode, String)> = BTreeMap::new();
    let mut l_map: BTreeMap<String, (&OverrideNode, String)> = BTreeMap::new();
    let mut r_map: BTreeMap<String, (&OverrideNode, String)> = BTreeMap::new();

    for o in base {
        let k = o.path.join(".");
        if seen.insert(k.clone()) {
            order.push(k.clone());
        }
        b_map.insert(k, (o, override_fp(o)));
    }
    for o in left {
        let k = o.path.join(".");
        if seen.insert(k.clone()) {
            order.push(k.clone());
        }
        l_map.insert(k, (o, override_fp(o)));
    }
    for o in right {
        let k = o.path.join(".");
        if seen.insert(k.clone()) {
            order.push(k.clone());
        }
        r_map.insert(k, (o, override_fp(o)));
    }

    let mut out = Vec::new();
    for k in order {
        match (b_map.get(&k), l_map.get(&k), r_map.get(&k)) {
            (Some((bo, bf)), Some((lo, lf)), Some((ro, rf))) => {
                if lf == rf || rf == bf {
                    out.push((*lo).clone());
                } else if lf == bf {
                    out.push((*ro).clone());
                } else {
                    out.push(merge_override_node_3way(el_path, bo, lo, ro, conflicts));
                }
            }
            (Some((_, bf)), Some((lo, lf)), None) => {
                if lf != bf {
                    conflicts.push(DocumentMergeConflict {
                        symbol_kind: "override".into(),
                        symbol_name: format!("{el_path}.override({k})"),
                        reason: format!("Left modified override `{k}` while right deleted it"),
                    });
                    out.push((*lo).clone());
                }
            }
            (Some((_, bf)), None, Some((ro, rf))) => {
                if rf != bf {
                    conflicts.push(DocumentMergeConflict {
                        symbol_kind: "override".into(),
                        symbol_name: format!("{el_path}.override({k})"),
                        reason: format!("Left deleted override `{k}` while right modified it"),
                    });
                    out.push((*ro).clone());
                }
            }
            (Some(_), None, None) => {}
            (None, Some((lo, _)), None) => out.push((*lo).clone()),
            (None, None, Some((ro, _))) => out.push((*ro).clone()),
            (None, Some((lo, lf)), Some((ro, rf))) => {
                if lf == rf {
                    out.push((*lo).clone());
                } else {
                    let empty_base = OverrideNode {
                        id: lo.id.clone(),
                        path: lo.path.clone(),
                        styles: Vec::new(),
                        attrs: Vec::new(),
                        variants: Vec::new(),
                        text: None,
                        span: lo.span,
                    };
                    out.push(merge_override_node_3way(el_path, &empty_base, lo, ro, conflicts));
                }
            }
            (None, None, None) => {}
        }
    }
    out
}

