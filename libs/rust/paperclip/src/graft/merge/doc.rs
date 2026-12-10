//! Span-free semantic fingerprints, token variants, recursive namespaces, and `@frame`/doc comments.

use std::collections::{BTreeMap, BTreeSet};

use crate::ast::*;

use super::order::{compute_3way_order, merge_named_items};
use super::style::{merge_style_blocks_3way, style_block_fp, style_block_key};
use super::DocumentMergeConflict;

pub(super) fn decls_fp(decls: &[Decl]) -> String {
    decls
        .iter()
        .map(|d| format!("{}={:?}", d.name, d.value))
        .collect::<Vec<_>>()
        .join(";")
}

pub(super) fn type_fp(t: &TypeDecl) -> String {
    format!("{}:{:?}:{:?}", t.is_public, t.ty, t.doc)
}

pub(super) fn token_fp(t: &TokenDecl) -> String {
    format!("{}:{:?}:{:?}:{:?}", t.is_public, t.type_expr, t.value, t.doc)
}

pub(super) fn font_fp(f: &FontDecl) -> String {
    format!("{}:{}:{:?}", f.is_public, decls_fp(&f.props), f.doc)
}

pub(super) fn doc_variant_fp(v: &DocVariantDecl) -> String {
    format!("{}:{:?}:{:?}", v.is_public, v.triggers, v.doc)
}

pub(super) fn trigger_fp(t: &TriggerDecl) -> String {
    format!("{}:{:?}", t.is_public, t.combos)
}

pub(super) fn named_transition_fp(t: &NamedTransitionDecl) -> String {
    format!("{}:{}:{:?}", t.is_public, decls_fp(&t.props), t.doc)
}

pub(super) fn prop_fp(p: &PropDecl) -> String {
    format!(
        "{}:{}:{:?}:{:?}:{:?}:{}",
        p.name,
        p.optional,
        p.prop_type,
        p.type_expr,
        p.default,
        decls_fp(&p.constraints)
    )
}

pub(super) fn namespace_fp(n: &NamespaceDecl) -> String {
    let types: Vec<String> = n.types.iter().map(|t| format!("{}={}", t.name, type_fp(t))).collect();
    let tokens: Vec<String> = n.tokens.iter().map(|t| format!("{}={}", t.name, token_fp(t))).collect();
    let fonts: Vec<String> = n.fonts.iter().map(|f| format!("{}={}", f.name, font_fp(f))).collect();
    let vars: Vec<String> = n.variants.iter().map(|v| format!("{}={}", v.name, doc_variant_fp(v))).collect();
    let tvs: Vec<String> = n.token_variants.iter().map(token_variant_fp).collect();
    let styles: Vec<String> = n.styles.iter().map(|s| format!("{}={}", style_block_key(s), style_block_fp(s))).collect();
    let trigs: Vec<String> = n.triggers.iter().map(|t| format!("{}={}", t.name, trigger_fp(t))).collect();
    let trans: Vec<String> = n.transitions.iter().map(|t| format!("{}={}", t.name, named_transition_fp(t))).collect();
    let sub: Vec<String> = n.namespaces.iter().map(|s| format!("{}={}", s.name, namespace_fp(s))).collect();
    format!(
        "pub:{}|ty:[{}]|tok:[{}]|f:[{}]|v:[{}]|tv:[{}]|st:[{}]|tr:[{}]|nt:[{}]|ns:[{}]",
        n.is_public,
        types.join(","),
        tokens.join(","),
        fonts.join(","),
        vars.join(","),
        tvs.join(","),
        styles.join(","),
        trigs.join(","),
        trans.join(","),
        sub.join(",")
    )
}

fn token_variant_key(tv: &TokenVariantBlock) -> String {
    tv.variant_combos
        .iter()
        .map(|combo| {
            combo
                .iter()
                .map(|r| r.segments.join("."))
                .collect::<Vec<_>>()
                .join("+")
        })
        .collect::<Vec<_>>()
        .join(",")
}

fn token_variant_fp(tv: &TokenVariantBlock) -> String {
    let ovs: Vec<String> = tv
        .overrides
        .iter()
        .map(|o| format!("{}={:?}", o.target.segments.join("."), o.value))
        .collect();
    format!("{}|{}", token_variant_key(tv), ovs.join(";"))
}

fn merge_token_variant_block_3way(
    scope_prefix: &str,
    base: &TokenVariantBlock,
    left: &TokenVariantBlock,
    right: &TokenVariantBlock,
    conflicts: &mut Vec<DocumentMergeConflict>,
) -> TokenVariantBlock {
    let mut merged = left.clone();
    let key = token_variant_key(base);
    let label = if scope_prefix.is_empty() {
        format!("token_variant.{key}")
    } else {
        format!("{scope_prefix}.token_variant.{key}")
    };

    let mut base_keys = Vec::new();
    let mut left_keys = Vec::new();
    let mut right_keys = Vec::new();
    let mut b_map: BTreeMap<String, (&TokenVariantOverride, String)> = BTreeMap::new();
    let mut l_map: BTreeMap<String, (&TokenVariantOverride, String)> = BTreeMap::new();
    let mut r_map: BTreeMap<String, (&TokenVariantOverride, String)> = BTreeMap::new();
    let mut all_keys = BTreeSet::new();

    for o in &base.overrides {
        let k = o.target.segments.join(".");
        if !b_map.contains_key(&k) {
            base_keys.push(k.clone());
        }
        all_keys.insert(k.clone());
        b_map.insert(k, (o, format!("{:?}", o.value)));
    }
    for o in &left.overrides {
        let k = o.target.segments.join(".");
        if !l_map.contains_key(&k) {
            left_keys.push(k.clone());
        }
        all_keys.insert(k.clone());
        l_map.insert(k, (o, format!("{:?}", o.value)));
    }
    for o in &right.overrides {
        let k = o.target.segments.join(".");
        if !r_map.contains_key(&k) {
            right_keys.push(k.clone());
        }
        all_keys.insert(k.clone());
        r_map.insert(k, (o, format!("{:?}", o.value)));
    }

    let mut resolved: BTreeMap<String, TokenVariantOverride> = BTreeMap::new();
    for k in all_keys {
        match (b_map.get(&k), l_map.get(&k), r_map.get(&k)) {
            (Some((_, bf)), Some((lo, lf)), Some((ro, rf))) => {
                if lf == rf || rf == bf {
                    resolved.insert(k, (*lo).clone());
                } else if lf == bf {
                    resolved.insert(k, (*ro).clone());
                } else {
                    conflicts.push(DocumentMergeConflict {
                        symbol_kind: "token_override".into(),
                        symbol_name: format!("{label}.{k}"),
                        reason: format!("Both edits changed `{label}.{k}` differently (kept left)"),
                    });
                    resolved.insert(k, (*lo).clone());
                }
            }
            (Some((_, bf)), Some((lo, lf)), None) => {
                if lf != bf {
                    conflicts.push(DocumentMergeConflict {
                        symbol_kind: "token_override".into(),
                        symbol_name: format!("{label}.{k}"),
                        reason: format!("Left modified `{label}.{k}` while right removed it"),
                    });
                    resolved.insert(k, (*lo).clone());
                }
            }
            (Some((_, bf)), None, Some((ro, rf))) => {
                if rf != bf {
                    conflicts.push(DocumentMergeConflict {
                        symbol_kind: "token_override".into(),
                        symbol_name: format!("{label}.{k}"),
                        reason: format!("Left removed `{label}.{k}` while right modified it"),
                    });
                    resolved.insert(k, (*ro).clone());
                }
            }
            (Some(_), None, None) => {}
            (None, Some((lo, _)), None) => {
                resolved.insert(k, (*lo).clone());
            }
            (None, None, Some((ro, _))) => {
                resolved.insert(k, (*ro).clone());
            }
            (None, Some((lo, lf)), Some((_, rf))) => {
                if lf != rf {
                    conflicts.push(DocumentMergeConflict {
                        symbol_kind: "token_override".into(),
                        symbol_name: format!("{label}.{k}"),
                        reason: format!("Both edits independently added `{label}.{k}` with different values"),
                    });
                }
                resolved.insert(k, (*lo).clone());
            }
            (None, None, None) => {}
        }
    }

    let surviving: BTreeSet<String> = resolved.keys().cloned().collect();
    let ordered = compute_3way_order(&base_keys, &left_keys, &right_keys, &surviving, &label, conflicts);
    merged.overrides = ordered.into_iter().filter_map(|k| resolved.remove(&k)).collect();
    merged
}

pub(super) fn merge_token_variants_3way(
    base: &[TokenVariantBlock],
    left: &[TokenVariantBlock],
    right: &[TokenVariantBlock],
    scope_prefix: &str,
    conflicts: &mut Vec<DocumentMergeConflict>,
) -> Vec<TokenVariantBlock> {
    let mut order = Vec::new();
    let mut seen = BTreeSet::new();
    let mut b_map: BTreeMap<String, (&TokenVariantBlock, String)> = BTreeMap::new();
    let mut l_map: BTreeMap<String, (&TokenVariantBlock, String)> = BTreeMap::new();
    let mut r_map: BTreeMap<String, (&TokenVariantBlock, String)> = BTreeMap::new();

    for tv in base {
        let k = token_variant_key(tv);
        if seen.insert(k.clone()) {
            order.push(k.clone());
        }
        b_map.insert(k, (tv, token_variant_fp(tv)));
    }
    for tv in left {
        let k = token_variant_key(tv);
        if seen.insert(k.clone()) {
            order.push(k.clone());
        }
        l_map.insert(k, (tv, token_variant_fp(tv)));
    }
    for tv in right {
        let k = token_variant_key(tv);
        if seen.insert(k.clone()) {
            order.push(k.clone());
        }
        r_map.insert(k, (tv, token_variant_fp(tv)));
    }

    let mut out = Vec::new();
    for k in order {
        match (b_map.get(&k), l_map.get(&k), r_map.get(&k)) {
            (Some((btv, bf)), Some((ltv, lf)), Some((rtv, rf))) => {
                if lf == rf || rf == bf {
                    out.push((*ltv).clone());
                } else if lf == bf {
                    out.push((*rtv).clone());
                } else {
                    out.push(merge_token_variant_block_3way(scope_prefix, btv, ltv, rtv, conflicts));
                }
            }
            (Some((_, bf)), Some((ltv, lf)), None) => {
                if lf != bf {
                    out.push((*ltv).clone());
                }
            }
            (Some((_, bf)), None, Some((rtv, rf))) => {
                if rf != bf {
                    out.push((*rtv).clone());
                }
            }
            (Some(_), None, None) => {}
            (None, Some((ltv, _)), None) => out.push((*ltv).clone()),
            (None, None, Some((rtv, _))) => out.push((*rtv).clone()),
            (None, Some((ltv, lf)), Some((rtv, rf))) => {
                if lf == rf {
                    out.push((*ltv).clone());
                } else {
                    let empty_base = TokenVariantBlock {
                        id: ltv.id.clone(),
                        variant_combos: ltv.variant_combos.clone(),
                        overrides: Vec::new(),
                        span: ltv.span,
                    };
                    out.push(merge_token_variant_block_3way(scope_prefix, &empty_base, ltv, rtv, conflicts));
                }
            }
            (None, None, None) => {}
        }
    }
    out
}

fn merge_namespace_body_3way(
    ns_path: &str,
    bn: &NamespaceDecl,
    ln: &NamespaceDecl,
    rn: &NamespaceDecl,
    conflicts: &mut Vec<DocumentMergeConflict>,
) -> NamespaceDecl {
    let mut m = ln.clone();
    if ln.is_public == bn.is_public && rn.is_public != bn.is_public {
        m.is_public = rn.is_public;
    }
    m.types = merge_named_items(&bn.types, &ln.types, &rn.types, |t| t.name.clone(), type_fp, "type", conflicts);
    m.tokens = merge_named_items(&bn.tokens, &ln.tokens, &rn.tokens, |t| t.name.clone(), token_fp, "token", conflicts);
    m.fonts = merge_named_items(&bn.fonts, &ln.fonts, &rn.fonts, |f| f.name.clone(), font_fp, "font", conflicts);
    m.variants = merge_named_items(&bn.variants, &ln.variants, &rn.variants, |v| v.name.clone(), doc_variant_fp, "doc_variant", conflicts);
    m.token_variants = merge_token_variants_3way(&bn.token_variants, &ln.token_variants, &rn.token_variants, ns_path, conflicts);
    m.styles = merge_style_blocks_3way(ns_path, &bn.styles, &ln.styles, &rn.styles, conflicts);
    m.triggers = merge_named_items(&bn.triggers, &ln.triggers, &rn.triggers, |t| t.name.clone(), trigger_fp, "trigger", conflicts);
    m.transitions = merge_named_items(&bn.transitions, &ln.transitions, &rn.transitions, |t| t.name.clone(), named_transition_fp, "named_transition", conflicts);
    m.namespaces = merge_namespaces_3way(&bn.namespaces, &ln.namespaces, &rn.namespaces, ns_path, conflicts);
    m
}

pub(super) fn merge_namespaces_3way(
    base: &[NamespaceDecl],
    left: &[NamespaceDecl],
    right: &[NamespaceDecl],
    prefix: &str,
    conflicts: &mut Vec<DocumentMergeConflict>,
) -> Vec<NamespaceDecl> {
    let mut order = Vec::new();
    let mut seen = BTreeSet::new();
    let mut b_map: BTreeMap<String, (&NamespaceDecl, String)> = BTreeMap::new();
    let mut l_map: BTreeMap<String, (&NamespaceDecl, String)> = BTreeMap::new();
    let mut r_map: BTreeMap<String, (&NamespaceDecl, String)> = BTreeMap::new();

    for n in base {
        if seen.insert(n.name.clone()) {
            order.push(n.name.clone());
        }
        b_map.insert(n.name.clone(), (n, namespace_fp(n)));
    }
    for n in left {
        if seen.insert(n.name.clone()) {
            order.push(n.name.clone());
        }
        l_map.insert(n.name.clone(), (n, namespace_fp(n)));
    }
    for n in right {
        if seen.insert(n.name.clone()) {
            order.push(n.name.clone());
        }
        r_map.insert(n.name.clone(), (n, namespace_fp(n)));
    }

    let mut out = Vec::new();
    for k in order {
        let ns_path = if prefix.is_empty() {
            k.clone()
        } else {
            format!("{prefix}.{k}")
        };
        match (b_map.get(&k), l_map.get(&k), r_map.get(&k)) {
            (Some((bn, bf)), Some((ln, lf)), Some((rn, rf))) => {
                if lf == rf || rf == bf {
                    out.push((*ln).clone());
                } else if lf == bf {
                    out.push((*rn).clone());
                } else {
                    out.push(merge_namespace_body_3way(&ns_path, bn, ln, rn, conflicts));
                }
            }
            (Some((_, bf)), Some((ln, lf)), None) => {
                if lf != bf {
                    conflicts.push(DocumentMergeConflict {
                        symbol_kind: "namespace".into(),
                        symbol_name: ns_path,
                        reason: format!("Left modified namespace `{k}` while right deleted it"),
                    });
                    out.push((*ln).clone());
                }
            }
            (Some((_, bf)), None, Some((rn, rf))) => {
                if rf != bf {
                    conflicts.push(DocumentMergeConflict {
                        symbol_kind: "namespace".into(),
                        symbol_name: ns_path,
                        reason: format!("Left deleted namespace `{k}` while right modified it"),
                    });
                    out.push((*rn).clone());
                }
            }
            (Some(_), None, None) => {}
            (None, Some((ln, _)), None) => out.push((*ln).clone()),
            (None, None, Some((rn, _))) => out.push((*rn).clone()),
            (None, Some((ln, lf)), Some((rn, rf))) => {
                if lf == rf {
                    out.push((*ln).clone());
                } else {
                    let empty_base = NamespaceDecl {
                        id: ln.id.clone(),
                        is_public: ln.is_public,
                        name: ln.name.clone(),
                        span: ln.span,
                        ..Default::default()
                    };
                    out.push(merge_namespace_body_3way(&ns_path, &empty_base, ln, rn, conflicts));
                }
            }
            (None, None, None) => {}
        }
    }
    out
}


fn merge_frame_args_3way(
    path: &str,
    base: &[CallArg],
    left: &[CallArg],
    right: &[CallArg],
    conflicts: &mut Vec<DocumentMergeConflict>,
) -> Vec<CallArg> {
    let key_fn = |a: &CallArg, idx: usize| {
        a.name.clone().unwrap_or_else(|| match idx {
            0 => "x".to_string(),
            1 => "y".to_string(),
            2 => "width".to_string(),
            3 => "height".to_string(),
            _ => format!("arg{idx}"),
        })
    };
    let mut base_keys = Vec::new();
    let mut left_keys = Vec::new();
    let mut right_keys = Vec::new();
    let mut all_keys = BTreeSet::new();
    let mut b_map: BTreeMap<String, (&CallArg, String)> = BTreeMap::new();
    let mut l_map: BTreeMap<String, (&CallArg, String)> = BTreeMap::new();
    let mut r_map: BTreeMap<String, (&CallArg, String)> = BTreeMap::new();

    for (i, a) in base.iter().enumerate() {
        let k = key_fn(a, i);
        if !b_map.contains_key(&k) {
            base_keys.push(k.clone());
        }
        all_keys.insert(k.clone());
        b_map.insert(k, (a, format!("{:?}", a.value)));
    }
    for (i, a) in left.iter().enumerate() {
        let k = key_fn(a, i);
        if !l_map.contains_key(&k) {
            left_keys.push(k.clone());
        }
        all_keys.insert(k.clone());
        l_map.insert(k, (a, format!("{:?}", a.value)));
    }
    for (i, a) in right.iter().enumerate() {
        let k = key_fn(a, i);
        if !r_map.contains_key(&k) {
            right_keys.push(k.clone());
        }
        all_keys.insert(k.clone());
        r_map.insert(k, (a, format!("{:?}", a.value)));
    }

    let mut resolved: BTreeMap<String, CallArg> = BTreeMap::new();
    for k in all_keys {
        match (b_map.get(&k), l_map.get(&k), r_map.get(&k)) {
            (Some((_, bf)), Some((la, lf)), Some((ra, rf))) => {
                if lf == rf || rf == bf {
                    resolved.insert(k, (*la).clone());
                } else if lf == bf {
                    resolved.insert(k, (*ra).clone());
                } else {
                    conflicts.push(DocumentMergeConflict {
                        symbol_kind: "doc_frame".into(),
                        symbol_name: format!("{path}.@frame.{k}"),
                        reason: format!("Both edits changed `@frame.{k}` on `{path}` differently (kept left)"),
                    });
                    resolved.insert(k, (*la).clone());
                }
            }
            (Some((_, bf)), Some((la, lf)), None) => {
                if lf != bf {
                    conflicts.push(DocumentMergeConflict {
                        symbol_kind: "doc_frame".into(),
                        symbol_name: format!("{path}.@frame.{k}"),
                        reason: format!("Left modified `@frame.{k}` on `{path}` while right removed it"),
                    });
                    resolved.insert(k, (*la).clone());
                }
            }
            (Some((_, bf)), None, Some((ra, rf))) => {
                if rf != bf {
                    conflicts.push(DocumentMergeConflict {
                        symbol_kind: "doc_frame".into(),
                        symbol_name: format!("{path}.@frame.{k}"),
                        reason: format!("Left removed `@frame.{k}` on `{path}` while right modified it"),
                    });
                    resolved.insert(k, (*ra).clone());
                }
            }
            (Some(_), None, None) => {}
            (None, Some((la, _)), None) => {
                resolved.insert(k, (*la).clone());
            }
            (None, None, Some((ra, _))) => {
                resolved.insert(k, (*ra).clone());
            }
            (None, Some((la, lf)), Some((_, rf))) => {
                if lf != rf {
                    conflicts.push(DocumentMergeConflict {
                        symbol_kind: "doc_frame".into(),
                        symbol_name: format!("{path}.@frame.{k}"),
                        reason: format!("Both edits independently added `@frame.{k}` on `{path}` differently"),
                    });
                }
                resolved.insert(k, (*la).clone());
            }
            (None, None, None) => {}
        }
    }
    let surviving: BTreeSet<String> = resolved.keys().cloned().collect();
    let ordered = compute_3way_order(&base_keys, &left_keys, &right_keys, &surviving, path, conflicts);
    ordered.into_iter().filter_map(|k| resolved.remove(&k)).collect()
}

pub(super) fn merge_doc_comment_3way(
    path: &str,
    base: &Option<DocComment>,
    left: &Option<DocComment>,
    right: &Option<DocComment>,
    conflicts: &mut Vec<DocumentMergeConflict>,
) -> Option<DocComment> {
    if left == right || right == base {
        return left.clone();
    }
    if left == base {
        return right.clone();
    }
    let empty = DocComment::default();
    let b = base.as_ref().unwrap_or(&empty);
    let l = left.as_ref().unwrap_or(&empty);
    let r = right.as_ref().unwrap_or(&empty);

    let merged_text = if l.text == r.text || r.text == b.text {
        l.text.clone()
    } else if l.text == b.text {
        r.text.clone()
    } else {
        conflicts.push(DocumentMergeConflict {
            symbol_kind: "doc".into(),
            symbol_name: path.to_string(),
            reason: format!("Both edits changed doc comment text on `{path}` differently (kept left)"),
        });
        l.text.clone()
    };

    // 3-way merge annotations by name, with field-level merge for `@frame(...)`.
    let mut base_keys = Vec::new();
    let mut left_keys = Vec::new();
    let mut right_keys = Vec::new();
    let mut all_keys = BTreeSet::new();
    let mut b_map: BTreeMap<String, (&DocAnnotation, String)> = BTreeMap::new();
    let mut l_map: BTreeMap<String, (&DocAnnotation, String)> = BTreeMap::new();
    let mut r_map: BTreeMap<String, (&DocAnnotation, String)> = BTreeMap::new();

    for a in &b.annotations {
        if !b_map.contains_key(&a.name) {
            base_keys.push(a.name.clone());
        }
        all_keys.insert(a.name.clone());
        b_map.insert(a.name.clone(), (a, format!("{:?}", a.args)));
    }
    for a in &l.annotations {
        if !l_map.contains_key(&a.name) {
            left_keys.push(a.name.clone());
        }
        all_keys.insert(a.name.clone());
        l_map.insert(a.name.clone(), (a, format!("{:?}", a.args)));
    }
    for a in &r.annotations {
        if !r_map.contains_key(&a.name) {
            right_keys.push(a.name.clone());
        }
        all_keys.insert(a.name.clone());
        r_map.insert(a.name.clone(), (a, format!("{:?}", a.args)));
    }

    let mut resolved: BTreeMap<String, DocAnnotation> = BTreeMap::new();
    for k in all_keys {
        match (b_map.get(&k), l_map.get(&k), r_map.get(&k)) {
            (Some((ba, bf)), Some((la, lf)), Some((ra, rf))) => {
                if lf == rf || rf == bf {
                    resolved.insert(k, (*la).clone());
                } else if lf == bf {
                    resolved.insert(k, (*ra).clone());
                } else if k == "frame" {
                    resolved.insert(
                        k,
                        DocAnnotation {
                            name: "frame".to_string(),
                            args: merge_frame_args_3way(path, &ba.args, &la.args, &ra.args, conflicts),
                        },
                    );
                } else {
                    conflicts.push(DocumentMergeConflict {
                        symbol_kind: "doc".into(),
                        symbol_name: format!("{path}.@{k}"),
                        reason: format!("Both edits changed `@{k}` annotation on `{path}` differently (kept left)"),
                    });
                    resolved.insert(k, (*la).clone());
                }
            }
            (Some((_, bf)), Some((la, lf)), None) => {
                if lf != bf {
                    conflicts.push(DocumentMergeConflict {
                        symbol_kind: "doc".into(),
                        symbol_name: format!("{path}.@{k}"),
                        reason: format!("Left modified `@{k}` on `{path}` while right removed it"),
                    });
                    resolved.insert(k, (*la).clone());
                }
            }
            (Some((_, bf)), None, Some((ra, rf))) => {
                if rf != bf {
                    conflicts.push(DocumentMergeConflict {
                        symbol_kind: "doc".into(),
                        symbol_name: format!("{path}.@{k}"),
                        reason: format!("Left removed `@{k}` on `{path}` while right modified it"),
                    });
                    resolved.insert(k, (*ra).clone());
                }
            }
            (Some(_), None, None) => {}
            (None, Some((la, _)), None) => {
                resolved.insert(k, (*la).clone());
            }
            (None, None, Some((ra, _))) => {
                resolved.insert(k, (*ra).clone());
            }
            (None, Some((la, lf)), Some((ra, rf))) => {
                if lf == rf {
                    resolved.insert(k, (*la).clone());
                } else if k == "frame" {
                    resolved.insert(
                        k,
                        DocAnnotation {
                            name: "frame".to_string(),
                            args: merge_frame_args_3way(path, &[], &la.args, &ra.args, conflicts),
                        },
                    );
                } else {
                    conflicts.push(DocumentMergeConflict {
                        symbol_kind: "doc".into(),
                        symbol_name: format!("{path}.@{k}"),
                        reason: format!("Both edits independently added `@{k}` on `{path}` differently"),
                    });
                    resolved.insert(k, (*la).clone());
                }
            }
            (None, None, None) => {}
        }
    }
    let surviving: BTreeSet<String> = resolved.keys().cloned().collect();
    let ordered = compute_3way_order(&base_keys, &left_keys, &right_keys, &surviving, path, conflicts);
    let merged_annotations: Vec<DocAnnotation> = ordered.into_iter().filter_map(|k| resolved.remove(&k)).collect();

    if merged_text.is_empty() && merged_annotations.is_empty() {
        None
    } else {
        Some(DocComment {
            text: merged_text,
            annotations: merged_annotations,
        })
    }
}

