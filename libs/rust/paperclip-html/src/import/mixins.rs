//! External `styles.pc` multi-mixin matching & intra-file auto-DRY mixin extraction.

use std::collections::{BTreeMap, BTreeSet};

use super::{IrChild, IrNode, StyleMixinCatalog, StyleMixinEntry};

// ---------------------------------------------------------------------------
// External `styles.pc` Mixin Matching + Intra-File Auto-DRY Extraction
// ---------------------------------------------------------------------------

pub(super) fn css_initial_reset(prop: &str) -> Option<&'static str> {
    match prop {
        "width" | "height" | "cursor" => Some("auto"),
        "justifyContent" => Some("flex-start"),
        "alignItems" => Some("stretch"),
        "flexDirection" => Some("row"),
        "flexWrap" => Some("nowrap"),
        "gap" | "padding" | "paddingInline" | "paddingBlock" | "margin" | "borderRadius"
        | "borderWidth" | "minHeight" | "minWidth" => Some("0px"),
        "borderStyle" => Some("none"),
        "background" | "backgroundColor" | "borderColor" => Some("transparent"),
        "overflow" => Some("visible"),
        "flex" => Some("0 1 auto"),
        _ => None,
    }
}

pub(super) fn apply_external_style_mixins(
    node: &mut IrNode,
    catalog: &StyleMixinCatalog,
    used_imports: &mut BTreeMap<String, String>,
) {
    if node.component_ref.is_none() && node.base_styles.len() >= 3 {
        // Greedily compose up to 3 orthogonal mixins (e.g. `style extends s.borderedCard, s.rowBar`)
        // so elements never trip `pc.lint.prefer-mixin` on their remaining declarations!
        let mut inherited_keys: BTreeSet<String> = BTreeSet::new();
        for _ in 0..3 {
            if node.base_styles.len() < 3 {
                break;
            }
            let mut best: Option<(&StyleMixinEntry, usize, f64)> = None;
            for entry in &catalog.entries {
                if entry.declarations.len() < 3 {
                    continue;
                }
                let ext_ref = format!("{}.{}", entry.namespace, entry.name);
                if node.extends_styles.contains(&ext_ref) {
                    continue;
                }
                // Don't apply a second mixin that would clobber keys already inherited from an earlier mixin.
                if entry
                    .declarations
                    .keys()
                    .any(|k| inherited_keys.contains(k) && !node.base_styles.contains_key(k))
                {
                    continue;
                }
                let exact_matches = entry
                    .declarations
                    .iter()
                    .filter(|(k, v)| node.base_styles.get(*k) == Some(*v))
                    .count();
                let ratio = exact_matches as f64 / entry.declarations.len() as f64;
                let missing_resettable = entry
                    .declarations
                    .keys()
                    .filter(|k| !node.base_styles.contains_key(*k))
                    .all(|k| css_initial_reset(k).is_some());
                if exact_matches >= 3 && ratio >= 0.75 && missing_resettable {
                    let better = match best {
                        None => true,
                        Some((_, b_cnt, b_ratio)) => {
                            exact_matches > b_cnt || (exact_matches == b_cnt && ratio > b_ratio)
                        }
                    };
                    if better {
                        best = Some((entry, exact_matches, ratio));
                    }
                }
            }
            if let Some((entry, _, _)) = best {
                node.extends_styles
                    .push(format!("{}.{}", entry.namespace, entry.name));
                used_imports.insert(entry.namespace.clone(), entry.import_path.clone());
                for (k, v) in &entry.declarations {
                    inherited_keys.insert(k.clone());
                    if node.base_styles.get(k) == Some(v) {
                        node.base_styles.remove(k);
                    } else if !node.base_styles.contains_key(k) {
                        if let Some(reset) = css_initial_reset(k) {
                            if reset != v.as_str() {
                                node.base_styles.insert(k.clone(), reset.to_string());
                            }
                        }
                    }
                }
            } else {
                break;
            }
        }
    }
    for child in &mut node.children {
        match child {
            IrChild::Element(el) => apply_external_style_mixins(el, catalog, used_imports),
            IrChild::Slot { fallback, .. } => {
                for fc in fallback {
                    if let IrChild::Element(el) = fc {
                        apply_external_style_mixins(el, catalog, used_imports);
                    }
                }
            }
            _ => {}
        }
    }
}

fn collect_node_styles_snapshot(
    node: &IrNode,
    out: &mut Vec<(String, BTreeMap<String, String>)>,
) {
    if node.component_ref.is_none() && node.extends_styles.is_empty() && node.base_styles.len() >= 4 {
        out.push((node.tag.clone(), node.base_styles.clone()));
    }
    for child in &node.children {
        match child {
            IrChild::Element(el) => collect_node_styles_snapshot(el, out),
            IrChild::Slot { fallback, .. } => {
                for fc in fallback {
                    if let IrChild::Element(el) = fc {
                        collect_node_styles_snapshot(el, out);
                    }
                }
            }
            _ => {}
        }
    }
}

fn apply_local_mixin_to_tree(
    node: &mut IrNode,
    mixin_name: &str,
    shared: &BTreeMap<String, String>,
) {
    if node.component_ref.is_none()
        && !node.extends_styles.iter().any(|s| s == mixin_name)
        && shared.len() >= 3
    {
        let exact_matches = shared
            .iter()
            .filter(|(k, v)| node.base_styles.get(*k) == Some(*v))
            .count();
        let ratio = exact_matches as f64 / shared.len() as f64;
        let missing_resettable = shared
            .keys()
            .filter(|k| !node.base_styles.contains_key(*k))
            .all(|k| css_initial_reset(k).is_some());
        if exact_matches >= 3 && ratio >= 0.75 && missing_resettable {
            node.extends_styles.push(mixin_name.to_string());
            for (k, v) in shared {
                if node.base_styles.get(k) == Some(v) {
                    node.base_styles.remove(k);
                } else if !node.base_styles.contains_key(k) {
                    if let Some(reset) = css_initial_reset(k) {
                        if reset != v.as_str() {
                            node.base_styles.insert(k.clone(), reset.to_string());
                        }
                    }
                }
            }
        }
    }
    for child in &mut node.children {
        match child {
            IrChild::Element(el) => apply_local_mixin_to_tree(el, mixin_name, shared),
            IrChild::Slot { fallback, .. } => {
                for fc in fallback {
                    if let IrChild::Element(el) = fc {
                        apply_local_mixin_to_tree(el, mixin_name, shared);
                    }
                }
            }
            _ => {}
        }
    }
}

pub(super) fn extract_local_dry_mixins(
    root: &mut IrNode,
    out_mixins: &mut Vec<(String, BTreeMap<String, String>)>,
) {
    for round in 1..=5 {
        let mut nodes = Vec::new();
        collect_node_styles_snapshot(root, &mut nodes);
        if nodes.len() < 2 {
            break;
        }
        let mut best_shared: Option<(String, BTreeMap<String, String>, usize)> = None;
        for i in 0..nodes.len() {
            for j in (i + 1)..nodes.len() {
                let mut inter = BTreeMap::new();
                for (k, v) in &nodes[i].1 {
                    if nodes[j].1.get(k) == Some(v) {
                        inter.insert(k.clone(), v.clone());
                    }
                }
                if inter.len() < 4 {
                    continue;
                }
                let match_count = nodes
                    .iter()
                    .filter(|(_, m)| inter.iter().all(|(k, v)| m.get(k) == Some(v)))
                    .count();
                let score = match_count * inter.len();
                if best_shared.as_ref().map(|(_, _, s)| score > *s).unwrap_or(true) {
                    let hint = if nodes[i].0 == nodes[j].0 {
                        nodes[i].0.clone()
                    } else {
                        "shared".to_string()
                    };
                    best_shared = Some((hint, inter, score));
                }
            }
        }
        let Some((hint, shared, _)) = best_shared else {
            break;
        };
        let suffix = if round == 1 {
            "Base".to_string()
        } else {
            format!("Base{round}")
        };
        let mixin_name = format!("{hint}{suffix}");
        apply_local_mixin_to_tree(root, &mixin_name, &shared);
        out_mixins.push((mixin_name, shared));
    }
}

