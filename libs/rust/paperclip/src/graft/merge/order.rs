//! Reorder-preserving 3-way sequence merging and generic named-item merging.

use std::collections::{BTreeMap, BTreeSet};

use super::DocumentMergeConflict;

pub(super) fn compute_3way_order(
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

pub(super) fn merge_named_items<T: Clone>(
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

