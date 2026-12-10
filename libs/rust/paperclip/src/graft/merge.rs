//! Pure, target-agnostic algebraic 3-way AST merge for parallel multiplayer & same-file agents.
//!
//! Covers EVERY top-level `Document` section (`target`, `imports`, `namespaces`, `types`, `tokens`,
//! `fonts`, `variants`, `token_variants`, `styles`, `triggers`, `transitions`, `components`,
//! `frames`, `lint_allows`) down to individual CSS declarations, nested style blocks, component
//! instance overrides, text value vs. styles, slot fallback children, and reorder-preserving
//! element trees.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::ast::*;
use crate::serialize::serialize_document;

// ═════════════════════════════════════════════════════════════════════════════
// 1. Public Merge Result & Conflict Types
// ═════════════════════════════════════════════════════════════════════════════

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DocumentMergeConflict {
    pub symbol_kind: String, // "import" | "token" | "token_override" | "type" | "style" | "style_decl" | "component" | "override" | "element" | "text" | "reorder" | "frame"
    pub symbol_name: String,
    pub reason: String,
}

#[derive(Debug, Clone)]
pub struct DocumentMergeResult {
    pub merged: Document,
    pub conflicts: Vec<DocumentMergeConflict>,
}

/// Pure, target-agnostic 3-way AST merge for two parallel edits (`left` = Designer / HEAD,
/// `right` = External Agent / AI Worker / Peer) to the SAME `.pc` file relative to their
/// common ancestor (`base`).
///
/// Guarantees:
/// - **Identity:** `merge(base, base, x) == x` and `merge(base, x, base) == x`.
/// - **Idempotence:** `merge(base, x, x) == x` with 0 conflicts.
/// - **Disjoint convergence:** Concurrent edits across tokens, theme overrides, contracts (`types`),
///   mixins (`styles`), triggers, transitions, namespaces, components, sibling elements, component
///   overrides, and individual CSS properties on the same element merge with **0 conflicts**.
/// - **Reorder preservation:** A designer reordering children while a peer edits a child's styles
///   preserves BOTH the new order AND the peer's style edits.
/// - **Human-safe conflict resolution:** Same-property collisions resolve deterministically in
///   favor of `left` while emitting an exact path-scoped [`DocumentMergeConflict`].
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
        merged.target = left.target.clone();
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

    // 3. Recursive Namespaces (`public namespace brand { ... }`)
    merged.namespaces = merge_namespaces_3way(
        &base.namespaces,
        &left.namespaces,
        &right.namespaces,
        "",
        &mut conflicts,
    );

    // 4. Contract / Type declarations (`public type CardProps = ...`)
    merged.types = merge_named_items(
        &base.types,
        &left.types,
        &right.types,
        |t| t.name.clone(),
        type_fp,
        "type",
        &mut conflicts,
    );

    // 5. Tokens (keyed by token name)
    merged.tokens = merge_named_items(
        &base.tokens,
        &left.tokens,
        &right.tokens,
        |t| t.name.clone(),
        token_fp,
        "token",
        &mut conflicts,
    );

    // 6. Fonts (keyed by font name)
    merged.fonts = merge_named_items(
        &base.fonts,
        &left.fonts,
        &right.fonts,
        |f| f.name.clone(),
        font_fp,
        "font",
        &mut conflicts,
    );

    // 7. Document-level theme variants (`public variant dark`)
    merged.variants = merge_named_items(
        &base.variants,
        &left.variants,
        &right.variants,
        |v| v.name.clone(),
        doc_variant_fp,
        "doc_variant",
        &mut conflicts,
    );

    // 8. Token variant override blocks (`token variant dark { surface: ..., accent: ... }`)
    //    Merged down to individual token overrides so two editors modifying `dark.surface`
    //    and `dark.accent` converge with ZERO conflicts!
    merged.token_variants = merge_token_variants_3way(
        &base.token_variants,
        &left.token_variants,
        &right.token_variants,
        "",
        &mut conflicts,
    );

    // 9. Top-level Style mixins (`public style cardShell { ... }`) — declaration + nested_styles 3-way merge!
    merged.styles = merge_style_blocks_3way(
        "doc",
        &base.styles,
        &left.styles,
        &right.styles,
        &mut conflicts,
    );

    // 10. Media/selector triggers (`trigger sm { ... }`)
    merged.triggers = merge_named_items(
        &base.triggers,
        &left.triggers,
        &right.triggers,
        |t| t.name.clone(),
        trigger_fp,
        "trigger",
        &mut conflicts,
    );

    // 11. Named reusable transitions (`public transition galleryFade { ... }`)
    merged.transitions = merge_named_items(
        &base.transitions,
        &left.transitions,
        &right.transitions,
        |t| t.name.clone(),
        named_transition_fp,
        "named_transition",
        &mut conflicts,
    );

    // 12. Components (keyed by component name, with recursive element + style-property + override 3-way merge!)
    merged.components = merge_components_3way(
        &base.components,
        &left.components,
        &right.components,
        base,
        &mut conflicts,
    );

    // 13. Top-level canvas frames (recursive element-level 3-way merge!)
    merged.frames = merge_frames_3way(
        &base.frames,
        &left.frames,
        &right.frames,
        &mut conflicts,
    );

    // 14. Lint allow directives (`// pc-allow(...): ...`)
    merged.lint_allows = merge_named_items(
        &base.lint_allows,
        &left.lint_allows,
        &right.lint_allows,
        |a| format!("{}:{}:{}", a.target_id.as_deref().unwrap_or(""), a.rules.join(","), a.line),
        |a| format!("{:?}:{}:{:?}", a.rules, a.reason, a.target_id),
        "lint_allow",
        &mut conflicts,
    );

    DocumentMergeResult { merged, conflicts }
}

// ═════════════════════════════════════════════════════════════════════════════
// 2. Generic Order-Preserving Named Collection 3-Way Merge
// ═════════════════════════════════════════════════════════════════════════════

/// Compute a 3-way merged key ordering that preserves reorders made by `left` or `right`
/// relative to `base`, and splices newly added items near their insertion anchor.
fn compute_3way_order(
    base_keys: &[String],
    left_keys: &[String],
    right_keys: &[String],
    surviving: &BTreeSet<String>,
    parent_path: &str,
    conflicts: &mut Vec<DocumentMergeConflict>,
) -> Vec<String> {
    let common_base: Vec<&String> = base_keys.iter().filter(|k| surviving.contains(*k)).collect();
    let common_left: Vec<&String> = left_keys.iter().filter(|k| surviving.contains(*k) && base_keys.contains(*k)).collect();
    let common_right: Vec<&String> = right_keys.iter().filter(|k| surviving.contains(*k) && base_keys.contains(*k)).collect();

    let left_reordered = common_left != common_base;
    let right_reordered = common_right != common_base;

    let mut out: Vec<String> = if left_reordered && !right_reordered {
        common_left.into_iter().cloned().collect()
    } else if right_reordered && !left_reordered {
        common_right.into_iter().cloned().collect()
    } else if left_reordered && right_reordered && common_left != common_right {
        conflicts.push(DocumentMergeConflict {
            symbol_kind: "reorder".into(),
            symbol_name: parent_path.to_string(),
            reason: format!(
                "Both edits reordered children inside `{parent_path}` differently (kept left order)"
            ),
        });
        common_left.into_iter().cloned().collect()
    } else {
        common_base.into_iter().cloned().collect()
    };

    // Splice newly inserted keys from `left` at their exact neighbor position (before next surviving
    // sibling or after preceding surviving sibling), then do the same for `right`.
    let base_set: BTreeSet<&String> = base_keys.iter().collect();
    let mut inserted: BTreeSet<String> = out.iter().cloned().collect();

    let splice_additions = |src_keys: &[String], out: &mut Vec<String>, inserted: &mut BTreeSet<String>| {
        for (idx, key) in src_keys.iter().enumerate() {
            if base_set.contains(key) || !surviving.contains(key) || inserted.contains(key) {
                continue;
            }
            // Prefer anchoring right after the nearest preceding item already in `out`.
            let mut pos = None;
            for prev in src_keys[..idx].iter().rev() {
                if let Some(p) = out.iter().position(|x| x == prev) {
                    pos = Some(p + 1);
                    break;
                }
            }
            // If inserted at index 0 (no predecessor), anchor right before the nearest following item in `out`.
            if pos.is_none() {
                for next in &src_keys[idx + 1..] {
                    if let Some(p) = out.iter().position(|x| x == next) {
                        pos = Some(p);
                        break;
                    }
                }
            }
            let target_idx = pos.unwrap_or(out.len());
            out.insert(target_idx, key.clone());
            inserted.insert(key.clone());
        }
    };

    splice_additions(left_keys, &mut out, &mut inserted);
    splice_additions(right_keys, &mut out, &mut inserted);

    // Safety net: ensure any surviving key not yet placed is appended deterministically.
    for k in surviving {
        if inserted.insert(k.clone()) {
            out.push(k.clone());
        }
    }
    out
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
    let mut base_keys = Vec::new();
    let mut left_keys = Vec::new();
    let mut right_keys = Vec::new();
    let mut base_map: BTreeMap<String, (T, String)> = BTreeMap::new();
    let mut left_map: BTreeMap<String, (T, String)> = BTreeMap::new();
    let mut right_map: BTreeMap<String, (T, String)> = BTreeMap::new();
    let mut all_keys = BTreeSet::new();

    for item in base {
        let k = key_fn(item);
        if !base_map.contains_key(&k) {
            base_keys.push(k.clone());
        }
        all_keys.insert(k.clone());
        base_map.insert(k, (item.clone(), fp_fn(item)));
    }
    for item in left {
        let k = key_fn(item);
        if !left_map.contains_key(&k) {
            left_keys.push(k.clone());
        }
        all_keys.insert(k.clone());
        left_map.insert(k, (item.clone(), fp_fn(item)));
    }
    for item in right {
        let k = key_fn(item);
        if !right_map.contains_key(&k) {
            right_keys.push(k.clone());
        }
        all_keys.insert(k.clone());
        right_map.insert(k, (item.clone(), fp_fn(item)));
    }

    let mut resolved: BTreeMap<String, T> = BTreeMap::new();
    for k in all_keys {
        match (base_map.get(&k), left_map.get(&k), right_map.get(&k)) {
            (Some((_, bf)), Some((li, lf)), Some((ri, rf))) => {
                if lf == rf || rf == bf {
                    resolved.insert(k, li.clone());
                } else if lf == bf {
                    resolved.insert(k, ri.clone());
                } else {
                    conflicts.push(DocumentMergeConflict {
                        symbol_kind: kind.to_string(),
                        symbol_name: k.clone(),
                        reason: format!("Both Takes modified {kind} `{k}` differently"),
                    });
                    resolved.insert(k, li.clone());
                }
            }
            (Some((_, bf)), Some((li, lf)), None) => {
                if lf != bf {
                    conflicts.push(DocumentMergeConflict {
                        symbol_kind: kind.to_string(),
                        symbol_name: k.clone(),
                        reason: format!("Take A modified {kind} `{k}` while Take B deleted it"),
                    });
                    resolved.insert(k, li.clone());
                }
            }
            (Some((_, bf)), None, Some((ri, rf))) => {
                if rf != bf {
                    conflicts.push(DocumentMergeConflict {
                        symbol_kind: kind.to_string(),
                        symbol_name: k.clone(),
                        reason: format!("Take A deleted {kind} `{k}` while Take B modified it"),
                    });
                    resolved.insert(k, ri.clone());
                }
            }
            (Some(_), None, None) => {}
            (None, Some((li, _)), None) => {
                resolved.insert(k, li.clone());
            }
            (None, None, Some((ri, _))) => {
                resolved.insert(k, ri.clone());
            }
            (None, Some((li, lf)), Some((_, rf))) => {
                if lf != rf {
                    conflicts.push(DocumentMergeConflict {
                        symbol_kind: kind.to_string(),
                        symbol_name: k.clone(),
                        reason: format!(
                            "Both Takes independently added {kind} `{k}` with different definitions"
                        ),
                    });
                }
                resolved.insert(k, li.clone());
            }
            (None, None, None) => {}
        }
    }

    let surviving: BTreeSet<String> = resolved.keys().cloned().collect();
    let ordered = compute_3way_order(&base_keys, &left_keys, &right_keys, &surviving, kind, conflicts);
    ordered.into_iter().filter_map(|k| resolved.remove(&k)).collect()
}

// ═════════════════════════════════════════════════════════════════════════════
// 3. Span-Free Semantic Fingerprints, Token Variants & Recursive Namespaces
// ═════════════════════════════════════════════════════════════════════════════

fn decls_fp(decls: &[Decl]) -> String {
    decls
        .iter()
        .map(|d| format!("{}={:?}", d.name, d.value))
        .collect::<Vec<_>>()
        .join(";")
}

fn type_fp(t: &TypeDecl) -> String {
    format!("{}:{:?}:{:?}", t.is_public, t.ty, t.doc)
}

fn token_fp(t: &TokenDecl) -> String {
    format!("{}:{:?}:{:?}:{:?}", t.is_public, t.type_expr, t.value, t.doc)
}

fn font_fp(f: &FontDecl) -> String {
    format!("{}:{}:{:?}", f.is_public, decls_fp(&f.props), f.doc)
}

fn doc_variant_fp(v: &DocVariantDecl) -> String {
    format!("{}:{:?}:{:?}", v.is_public, v.triggers, v.doc)
}

fn trigger_fp(t: &TriggerDecl) -> String {
    format!("{}:{:?}", t.is_public, t.combos)
}

fn named_transition_fp(t: &NamedTransitionDecl) -> String {
    format!("{}:{}:{:?}", t.is_public, decls_fp(&t.props), t.doc)
}

fn prop_fp(p: &PropDecl) -> String {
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

fn namespace_fp(n: &NamespaceDecl) -> String {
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

fn merge_token_variants_3way(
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

fn merge_namespaces_3way(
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

// ═════════════════════════════════════════════════════════════════════════════
// 4. Component, Frame, Element, Style, Override & Child 3-Way AST Merge
// ═════════════════════════════════════════════════════════════════════════════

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

fn merge_components_3way(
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

fn merge_doc_comment_3way(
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

fn fnv1a_hex(s: &str) -> String {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in s.as_bytes() {
        h ^= *b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    format!("{h:016x}")
}

fn element_similarity(a: &ElementNode, b: &ElementNode) -> usize {
    let mut score = 0usize;
    if a.namespace == b.namespace && a.namespace.is_some() {
        score += 2;
    }
    if a.extends == b.extends && a.extends.is_some() {
        score += 2;
    }
    let a_child_names: BTreeSet<&str> = a
        .children
        .iter()
        .filter_map(|c| match c {
            ChildNode::Element(e) => e.name.as_deref(),
            ChildNode::Text { name, .. } => name.as_deref(),
            ChildNode::Slot { name, .. } | ChildNode::Insert { name, .. } => Some(name.as_str()),
        })
        .collect();
    for c in &b.children {
        let name = match c {
            ChildNode::Element(e) => e.name.as_deref(),
            ChildNode::Text { name, .. } => name.as_deref(),
            ChildNode::Slot { name, .. } | ChildNode::Insert { name, .. } => Some(name.as_str()),
        };
        if let Some(n) = name {
            if a_child_names.contains(n) {
                score += 6;
            }
        }
    }
    // Compare literal text children (helps match unnamed divs wrapping distinct text!).
    let a_texts: BTreeSet<String> = a
        .children
        .iter()
        .filter_map(|c| match c {
            ChildNode::Text { value, .. } => Some(format!("{value:?}")),
            _ => None,
        })
        .collect();
    for c in &b.children {
        if let ChildNode::Text { value, .. } = c {
            if a_texts.contains(&format!("{value:?}")) {
                score += 8;
            }
        }
    }
    let a_decls: BTreeMap<&str, String> = a
        .styles
        .iter()
        .flat_map(|s| s.declarations.iter())
        .map(|d| (d.name.as_str(), decl_fp(d)))
        .collect();
    for d in b.styles.iter().flat_map(|s| s.declarations.iter()) {
        if let Some(av) = a_decls.get(d.name.as_str()) {
            score += 2;
            if *av == decl_fp(d) {
                score += 3;
            }
        }
    }
    let a_args: BTreeSet<&str> = a.args.iter().map(|(k, _)| k.as_str()).collect();
    for (k, _) in &b.args {
        if a_args.contains(k.as_str()) {
            score += 3;
        }
    }
    if a.children.len() == b.children.len() {
        score += 1;
    }
    score
}

fn align_frames_3way_keys(
    base: &[ElementNode],
    left: &[ElementNode],
    right: &[ElementNode],
) -> (Vec<String>, Vec<String>, Vec<String>) {
    let explicit_key = |f: &ElementNode| -> Option<String> {
        f.name.clone().filter(|n| !n.is_empty()).map(|n| format!("frame:name:{n}"))
    };
    let disambiguate = |items: &[ElementNode]| -> Vec<Option<String>> {
        let mut counts: BTreeMap<String, usize> = BTreeMap::new();
        items
            .iter()
            .map(|f| {
                explicit_key(f).map(|k| {
                    let c = counts.entry(k.clone()).or_insert(0);
                    let res = if *c == 0 { k } else { format!("{k}#{c}") };
                    *c += 1;
                    res
                })
            })
            .collect()
    };

    let b_exp = disambiguate(base);
    let l_exp = disambiguate(left);
    let r_exp = disambiguate(right);

    let mut base_keys: Vec<String> = vec![String::new(); base.len()];
    let mut b_anon: Vec<(usize, String, &ElementNode)> = Vec::new();
    for (i, f) in base.iter().enumerate() {
        if let Some(ref k) = b_exp[i] {
            base_keys[i] = k.clone();
        } else {
            let k = format!("frame:anon:b{}", b_anon.len());
            base_keys[i] = k;
            b_anon.push((i, element_semantic_fp(f), f));
        }
    }

    let align_side = |items: &[ElementNode], exp: &[Option<String>]| -> (Vec<Option<String>>, Vec<(usize, String)>) {
        let mut keys: Vec<Option<String>> = exp.to_vec();
        let mut side_anon: Vec<(usize, String, &ElementNode)> = Vec::new();
        for (i, f) in items.iter().enumerate() {
            if keys[i].is_none() {
                side_anon.push((i, element_semantic_fp(f), f));
            }
        }
        let mut used_base = vec![false; b_anon.len()];
        let mut used_side = vec![false; side_anon.len()];

        // Pass 1: exact semantic match
        for (si, (orig_si, sfp, sf)) in side_anon.iter().enumerate() {
            for (bi, (_, bfp, bf)) in b_anon.iter().enumerate() {
                if !used_base[bi] && bf.tag == sf.tag && bfp == sfp {
                    keys[*orig_si] = Some(format!("frame:anon:b{bi}"));
                    used_base[bi] = true;
                    used_side[si] = true;
                    break;
                }
            }
        }
        // Pass 2: best similarity match for in-place modified unnamed frames
        let mut pairs: Vec<(usize, usize, usize, usize)> = Vec::new();
        for (si, (_, _, sf)) in side_anon.iter().enumerate() {
            if used_side[si] {
                continue;
            }
            for (bi, (_, _, bf)) in b_anon.iter().enumerate() {
                if used_base[bi] || bf.tag != sf.tag {
                    continue;
                }
                let sim = element_similarity(bf, sf);
                let dist = bi.abs_diff(si);
                pairs.push((sim, dist, bi, si));
            }
        }
        pairs.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)).then_with(|| a.2.cmp(&b.2)));
        for (_, _, bi, si) in pairs {
            if !used_base[bi] && !used_side[si] {
                keys[side_anon[si].0] = Some(format!("frame:anon:b{bi}"));
                used_base[bi] = true;
                used_side[si] = true;
            }
        }

        let mut unmatched = Vec::new();
        for (si, (orig_si, sfp, _)) in side_anon.into_iter().enumerate() {
            if !used_side[si] {
                unmatched.push((orig_si, sfp));
            }
        }
        (keys, unmatched)
    };

    let (mut l_opt, l_unmatched) = align_side(left, &l_exp);
    let (mut r_opt, r_unmatched) = align_side(right, &r_exp);

    // Pass 3: pair identical dual additions so idempotence & identical peer additions deduplicate.
    let mut r_paired = vec![false; r_unmatched.len()];
    let mut both_counts: BTreeMap<String, usize> = BTreeMap::new();
    for (li, (orig_li, lfp)) in l_unmatched.iter().enumerate() {
        if let Some((ri, (orig_ri, _))) = r_unmatched
            .iter()
            .enumerate()
            .find(|(ri, (_, rfp))| !r_paired[*ri] && rfp == lfp)
        {
            let h = fnv1a_hex(lfp);
            let occ = both_counts.entry(h.clone()).or_insert(0);
            let k = format!("frame:anon:both:{h}#{occ}");
            *occ += 1;
            l_opt[*orig_li] = Some(k.clone());
            r_opt[*orig_ri] = Some(k);
            r_paired[ri] = true;
        } else {
            l_opt[*orig_li] = Some(format!("frame:anon:l{li}"));
        }
    }
    for (ri, (orig_ri, _)) in r_unmatched.iter().enumerate() {
        if !r_paired[ri] {
            r_opt[*orig_ri] = Some(format!("frame:anon:r{ri}"));
        }
    }

    let left_keys = l_opt.into_iter().map(|o| o.unwrap()).collect();
    let right_keys = r_opt.into_iter().map(|o| o.unwrap()).collect();
    (base_keys, left_keys, right_keys)
}

fn merge_frames_3way(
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

fn override_fp(o: &OverrideNode) -> String {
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

fn merge_overrides_3way(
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

fn explicit_child_key(ch: &ChildNode) -> Option<String> {
    match ch {
        ChildNode::Element(el) => el
            .name
            .as_ref()
            .filter(|n| !n.is_empty())
            .map(|n| format!("el:name:{n}")),
        ChildNode::Text { name, .. } => name
            .as_ref()
            .filter(|n| !n.is_empty())
            .map(|n| format!("txt:name:{n}")),
        ChildNode::Slot { name, .. } => Some(format!("slot:{name}")),
        ChildNode::Insert { name, .. } => Some(format!("insert:{name}")),
    }
}

fn anon_child_kind(ch: &ChildNode) -> String {
    match ch {
        ChildNode::Element(el) => format!("el:{}", el.tag),
        ChildNode::Text { .. } => "txt".to_string(),
        ChildNode::Slot { name, .. } => format!("slot:{name}"),
        ChildNode::Insert { name, .. } => format!("insert:{name}"),
    }
}

fn child_similarity(a: &ChildNode, b: &ChildNode) -> usize {
    match (a, b) {
        (ChildNode::Element(ea), ChildNode::Element(eb)) => element_similarity(ea, eb),
        (
            ChildNode::Text { value: va, styles: sa, .. },
            ChildNode::Text { value: vb, styles: sb, .. },
        ) => {
            let mut score = 0usize;
            if va == vb {
                score += 10;
            } else if std::mem::discriminant(va) == std::mem::discriminant(vb) {
                score += 1;
            }
            let a_decls: BTreeSet<&str> = sa
                .iter()
                .flat_map(|s| s.declarations.iter())
                .map(|d| d.name.as_str())
                .collect();
            for d in sb.iter().flat_map(|s| s.declarations.iter()) {
                if a_decls.contains(d.name.as_str()) {
                    score += 2;
                }
            }
            score
        }
        _ => 0,
    }
}

/// Parent-local, content-anchored 3-way key alignment for sibling [`ChildNode`]s.
///
/// Explicitly named nodes (`el.name`, `text.name`, `slot`, `insert`) keep deterministic name keys.
/// Unnamed elements and unnamed `text` nodes are aligned **purely within this parent** by:
/// 1. Exact semantic fingerprint match (immune to prepending/inserting unnamed siblings elsewhere in
///    the component or even inside the same parent!).
/// 2. Highest structural similarity match among remaining same-tag unnamed siblings.
/// 3. Deduplicated addition keys when both edits independently added identical unnamed nodes.
///
/// Never uses parser sequential `alloc_id`s, eliminating cross-branch ordinal shift corruption!
fn align_children_3way_keys(
    base: &[ChildNode],
    left: &[ChildNode],
    right: &[ChildNode],
) -> (Vec<String>, Vec<String>, Vec<String>) {
    let disambiguate = |items: &[ChildNode]| -> Vec<Option<String>> {
        let mut counts: BTreeMap<String, usize> = BTreeMap::new();
        items
            .iter()
            .map(|ch| {
                explicit_child_key(ch).map(|k| {
                    let c = counts.entry(k.clone()).or_insert(0);
                    let res = if *c == 0 { k } else { format!("{k}#{c}") };
                    *c += 1;
                    res
                })
            })
            .collect()
    };

    let b_exp = disambiguate(base);
    let l_exp = disambiguate(left);
    let r_exp = disambiguate(right);

    let mut base_keys: Vec<String> = vec![String::new(); base.len()];
    let mut b_anon: Vec<(usize, String, String, &ChildNode)> = Vec::new();
    for (i, ch) in base.iter().enumerate() {
        if let Some(ref k) = b_exp[i] {
            base_keys[i] = k.clone();
        } else {
            let k = format!("anon:b{}", b_anon.len());
            base_keys[i] = k;
            b_anon.push((i, anon_child_kind(ch), child_semantic_fp(ch), ch));
        }
    }

    let align_side = |items: &[ChildNode], exp: &[Option<String>]| -> (Vec<Option<String>>, Vec<(usize, String, String)>) {
        let mut keys: Vec<Option<String>> = exp.to_vec();
        let mut side_anon: Vec<(usize, String, String, &ChildNode)> = Vec::new();
        for (i, ch) in items.iter().enumerate() {
            if keys[i].is_none() {
                side_anon.push((i, anon_child_kind(ch), child_semantic_fp(ch), ch));
            }
        }
        let mut used_base = vec![false; b_anon.len()];
        let mut used_side = vec![false; side_anon.len()];

        // Pass 1: exact semantic match
        for (si, (orig_si, skind, sfp, _)) in side_anon.iter().enumerate() {
            for (bi, (_, bkind, bfp, _)) in b_anon.iter().enumerate() {
                if !used_base[bi] && bkind == skind && bfp == sfp {
                    keys[*orig_si] = Some(format!("anon:b{bi}"));
                    used_base[bi] = true;
                    used_side[si] = true;
                    break;
                }
            }
        }
        // Pass 2: best similarity match for in-place modified unnamed children
        let mut pairs: Vec<(usize, usize, usize, usize)> = Vec::new();
        for (si, (_, skind, _, sch)) in side_anon.iter().enumerate() {
            if used_side[si] {
                continue;
            }
            for (bi, (_, bkind, _, bch)) in b_anon.iter().enumerate() {
                if used_base[bi] || bkind != skind {
                    continue;
                }
                let sim = child_similarity(bch, sch);
                let dist = bi.abs_diff(si);
                pairs.push((sim, dist, bi, si));
            }
        }
        pairs.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)).then_with(|| a.2.cmp(&b.2)));
        for (_, _, bi, si) in pairs {
            if !used_base[bi] && !used_side[si] {
                keys[side_anon[si].0] = Some(format!("anon:b{bi}"));
                used_base[bi] = true;
                used_side[si] = true;
            }
        }

        let mut unmatched = Vec::new();
        for (si, (orig_si, skind, sfp, _)) in side_anon.into_iter().enumerate() {
            if !used_side[si] {
                unmatched.push((orig_si, skind, sfp));
            }
        }
        (keys, unmatched)
    };

    let (mut l_opt, l_unmatched) = align_side(left, &l_exp);
    let (mut r_opt, r_unmatched) = align_side(right, &r_exp);

    // Pass 3: pair identical dual additions so idempotence & identical peer additions deduplicate.
    let mut r_paired = vec![false; r_unmatched.len()];
    let mut both_counts: BTreeMap<String, usize> = BTreeMap::new();
    for (li, (orig_li, lkind, lfp)) in l_unmatched.iter().enumerate() {
        if let Some((ri, (orig_ri, _, _))) = r_unmatched
            .iter()
            .enumerate()
            .find(|(ri, (_, rkind, rfp))| !r_paired[*ri] && rkind == lkind && rfp == lfp)
        {
            let h = fnv1a_hex(lfp);
            let occ = both_counts.entry(h.clone()).or_insert(0);
            let k = format!("anon:both:{h}#{occ}");
            *occ += 1;
            l_opt[*orig_li] = Some(k.clone());
            r_opt[*orig_ri] = Some(k);
            r_paired[ri] = true;
        } else {
            l_opt[*orig_li] = Some(format!("anon:l{li}"));
        }
    }
    for (ri, (orig_ri, _, _)) in r_unmatched.iter().enumerate() {
        if !r_paired[ri] {
            r_opt[*orig_ri] = Some(format!("anon:r{ri}"));
        }
    }

    let left_keys = l_opt.into_iter().map(|o| o.unwrap()).collect();
    let right_keys = r_opt.into_iter().map(|o| o.unwrap()).collect();
    (base_keys, left_keys, right_keys)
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
        assert!(serialized.contains("padding: 28px"), "{serialized}");
        assert!(serialized.contains("color: #b83724"), "{serialized}");
    }
}
