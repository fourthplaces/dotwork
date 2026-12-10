//! Parent-local, content-anchored 3-way key alignment for unnamed elements, text, and frames.

use std::collections::{BTreeMap, BTreeSet};

use crate::ast::*;

use super::element::{child_semantic_fp, element_semantic_fp};
use super::style::decl_fp;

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

pub(super) fn align_frames_3way_keys(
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
pub(super) fn align_children_3way_keys(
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

