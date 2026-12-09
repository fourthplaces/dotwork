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

    // 5. Components (keyed by component name)
    merged.components = merge_named_items(
        &base.components,
        &left.components,
        &right.components,
        |c| c.name.clone(),
        |c| {
            let mut single = base.clone();
            single.components = vec![c.clone()];
            single.tokens.clear();
            single.styles.clear();
            single.frames.clear();
            serialize_document(&single)
        },
        "component",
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
