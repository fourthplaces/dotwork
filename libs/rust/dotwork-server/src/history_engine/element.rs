//! Element-Scoped Time Machine: cone-hash beat filtering & ephemeral `Fork` splicing.

use std::collections::{BTreeMap, BTreeSet};

use paperclip::ast::{ChildNode, Document, ElementNode, Expr};
use paperclip::graft::{
    collect_element_dependency_cone, find_element_across_graphs, graft_element_from_history,
    ElementMatchKind, GraftStrategy,
};
use paperclip::semantic::normalize_path;
use paperclip::{ParsedDocCache, PcGraph};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::workspace_store::WorkspaceReader;

use super::store::{load_workspace_pc_graph, GraphHistoryStore, TreeView, MAIN_REF};

// ═════════════════════════════════════════════════════════════════════════════
// 5. Element Time Machine & Two-Phase `PrepareCommit` (Upstream / Detach / Fork)
// ═════════════════════════════════════════════════════════════════════════════

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ElementTimelineBeat {
    pub beat_id: String,
    pub past_file: String,
    pub past_element_id: String,
    pub matched_by: ElementMatchKind,
    pub cone_hash: String,
}

/// Filter `GraphHistoryStore` down to ONLY the beats on `"main"` where `element_id`'s transitive
/// dependency cone actually changed — using a shared `ParsedDocCache` + O(cone_files) hash
/// fast-skip so hundreds of beats touching unrelated files skip in nanoseconds!
pub fn filter_beats_for_element(
    store: &GraphHistoryStore,
    head_file: &str,
    element_id: &str,
) -> Result<Vec<ElementTimelineBeat>, String> {
    filter_beats_for_element_on_ref(store, head_file, element_id, None)
}

fn find_element_in_tree<'a>(el: &'a ElementNode, id: &str) -> Option<&'a ElementNode> {
    if el.id == id {
        return Some(el);
    }
    for child in &el.children {
        match child {
            ChildNode::Element(sub) => {
                if let Some(hit) = find_element_in_tree(sub, id) {
                    return Some(hit);
                }
            }
            ChildNode::Slot { children, .. } | ChildNode::Insert { children, .. } => {
                for sc in children {
                    if let ChildNode::Element(sub) = sc {
                        if let Some(hit) = find_element_in_tree(sub, id) {
                            return Some(hit);
                        }
                    }
                }
            }
            ChildNode::Text { .. } => {}
        }
    }
    None
}

fn find_element_in_doc<'a>(doc: &'a Document, id: &str) -> Option<&'a ElementNode> {
    for comp in &doc.components {
        if let Some(ref root) = comp.render {
            if let Some(hit) = find_element_in_tree(root, id) {
                return Some(hit);
            }
        }
    }
    None
}

fn collect_expr_strings(expr: &Expr, out: &mut BTreeSet<String>) {
    match expr {
        Expr::Str(s) => {
            if !s.is_empty() && s.len() <= 256 {
                out.insert(s.clone());
            }
        }
        Expr::FunctionCall { args, .. } => {
            for a in args {
                collect_expr_strings(&a.value, out);
            }
        }
        Expr::List(items) | Expr::Spaced(items) | Expr::Comma(items) => {
            for it in items {
                collect_expr_strings(it, out);
            }
        }
        Expr::Map(entries) => {
            for (_, v) in entries {
                collect_expr_strings(v, out);
            }
        }
        _ => {}
    }
}

fn collect_element_strings(el: &ElementNode, out: &mut BTreeSet<String>) {
    for (_, val) in &el.args {
        collect_expr_strings(val, out);
    }
    for sb in &el.styles {
        for decl in &sb.declarations {
            collect_expr_strings(&decl.value, out);
        }
    }
    for ov in &el.overrides {
        for (_, val) in &ov.attrs {
            collect_expr_strings(val, out);
        }
        for sb in &ov.styles {
            for decl in &sb.declarations {
                collect_expr_strings(&decl.value, out);
            }
        }
    }
    for child in &el.children {
        match child {
            ChildNode::Element(sub) => collect_element_strings(sub, out),
            ChildNode::Slot { children, .. } | ChildNode::Insert { children, .. } => {
                for sc in children {
                    if let ChildNode::Element(sub) = sc {
                        collect_element_strings(sub, out);
                    }
                }
            }
            ChildNode::Text { value, .. } => collect_expr_strings(value, out),
        }
    }
}

/// Discover all workspace `assets/*` blobs referenced by `element_id`'s AST subtree (e.g.
/// Brushwork `assets/paintings/<id>.json`, Lottie `.lottie`, images/textures) inside `view`.
fn collect_element_referenced_assets(
    graph: &PcGraph,
    file: &str,
    element_id: &str,
    view: &TreeView<'_>,
) -> Vec<String> {
    let Some(doc) = graph.documents.get(file) else {
        return Vec::new();
    };
    let Some(el) = find_element_in_doc(doc, element_id) else {
        return Vec::new();
    };
    let mut strings = BTreeSet::new();
    collect_element_strings(el, &mut strings);
    if let Some((_, comp)) = graph.resolve_component(file, el.namespace.as_deref(), &el.tag) {
        if let Some(ref root) = comp.render {
            collect_element_strings(root, &mut strings);
        }
    }
    let mut assets = BTreeSet::new();
    for raw in strings {
        let trimmed = raw.trim();
        let clean = trimmed.trim_start_matches("./").trim_start_matches('/');
        let candidates = [
            if clean.starts_with("assets/") {
                clean.to_string()
            } else {
                format!("assets/{clean}")
            },
            format!("assets/paintings/{clean}.json"),
        ];
        for cand in candidates {
            if view.effective_doc_ref(&cand).is_some() {
                assets.insert(cand);
            }
        }
    }
    assets.into_iter().collect()
}

/// Resolve component wrapper IDs (`"comp:PulseIosHomeScreen"` or `"PulseIosHomeScreen"`) to
/// their concrete root render element ID so selecting a component in Layers or via API works
/// seamlessly in Element-Scoped Time Machine.
fn resolve_target_element_id(graph: &PcGraph, file: &str, raw_id: &str) -> String {
    let comp_name = raw_id.strip_prefix("comp:").unwrap_or(raw_id);
    if let Some(doc) = graph.documents.get(file) {
        if let Some(comp) = doc
            .components
            .iter()
            .find(|c| c.id == raw_id || c.name == comp_name)
        {
            if let Some(ref root) = comp.render {
                return root.id.clone();
            }
        }
    }
    raw_id.to_string()
}

/// Filter `GraphHistoryStore` strictly along `ref_name`'s DAG lineage (defaults to `"main"`) so
/// parallel AI Takes never bleed onto the active ref's isolated element timeline.
pub fn filter_beats_for_element_on_ref(
    store: &GraphHistoryStore,
    head_file: &str,
    element_id: &str,
    ref_name: Option<&str>,
) -> Result<Vec<ElementTimelineBeat>, String> {
    let head_norm = normalize_path(head_file);
    let target_ref = match ref_name {
        None => MAIN_REF,
        Some(raw) => {
            let trimmed = raw.trim();
            if trimmed.is_empty() {
                return Err("`refName` must not be blank or whitespace.".to_string());
            }
            trimmed
        }
    };
    let tip_beat_id = match store.resolve_ref(target_ref) {
        Some(bid) => bid.to_string(),
        None if target_ref == MAIN_REF => store.live_beat_id().to_string(),
        None => return Err(format!("Unknown ref `{target_ref}`.")),
    };
    let head_view = store
        .project_beat(&tip_beat_id)
        .unwrap_or_else(|| store.live_view());
    let mut shared_ast_cache = ParsedDocCache::new();
    let head_graph = PcGraph::load_cached(&head_norm, &head_view, &mut shared_ast_cache)?;
    let resolved_element_id = resolve_target_element_id(&head_graph, &head_norm, element_id);
    let element_id = resolved_element_id.as_str();
    let head_ws_path = format!("pc/{head_norm}");

    let lineage_ids = store.ancestry(&tip_beat_id);
    let candidate_beats: Vec<&super::store::HistoryBeat> = if lineage_ids.is_empty() {
        store.beats().iter().collect()
    } else {
        lineage_ids
            .iter()
            .filter_map(|id| store.get_beat(id))
            .collect()
    };

    let mut out = Vec::new();
    let mut last_cone_hash: Option<String> = None;
    let mut last_cone_file_shas: Option<BTreeMap<String, String>> = None;

    for beat in candidate_beats {
        if !beat.render_ok {
            continue;
        }
        let Some(past_view) = store.project_beat(&beat.id) else {
            continue;
        };
        let past_ws_path = store.trace_path_lineage(&tip_beat_id, &beat.id, &head_ws_path);
        // Fast skip: if every file in the element's last-seen dependency cone has the EXACT same
        // SHA-256 in this beat, the element's resolved AST & cone are guaranteed unchanged!
        if let Some(ref prev_shas) = last_cone_file_shas {
            if prev_shas.contains_key(&past_ws_path)
                && prev_shas.iter().all(|(ws_p, sha)| {
                    past_view
                        .effective_doc_ref(ws_p)
                        .is_some_and(|d| d.sha256 == *sha)
                })
            {
                continue;
            }
        }
        let past_rel = past_ws_path
            .strip_prefix("pc/")
            .unwrap_or(&past_ws_path)
            .to_string();
        if !past_view.exists(&past_ws_path) {
            last_cone_file_shas = None;
            continue;
        }
        let Ok(past_graph) = PcGraph::load_cached(&past_rel, &past_view, &mut shared_ast_cache)
        else {
            continue;
        };
        let Some(loc) = find_element_across_graphs(
            &head_graph,
            &past_graph,
            &head_norm,
            element_id,
            Some(&past_rel),
        ) else {
            last_cone_file_shas = None;
            continue;
        };
        let Some(cone) = collect_element_dependency_cone(&past_graph, &loc.file, &loc.element_id)
        else {
            continue;
        };
        // Snapshot exact SHA-256 of every `.pc` file AND referenced `assets/*` blob in this
        // element's cone so both `.pc` edits and Brushwork/Lottie/image blob edits are tracked!
        let mut cone_shas = BTreeMap::new();
        for f in &cone.files {
            let ws_f = if f.starts_with("pc/") {
                f.clone()
            } else {
                format!("pc/{f}")
            };
            if let Some(d) = past_view.effective_doc_ref(&ws_f) {
                cone_shas.insert(ws_f, d.sha256.clone());
            }
        }
        let referenced_assets =
            collect_element_referenced_assets(&past_graph, &loc.file, &loc.element_id, &past_view);
        let mut effective_cone_hash = cone.cone_hash.clone();
        if !referenced_assets.is_empty() {
            let mut hasher = Sha256::new();
            hasher.update(cone.cone_hash.as_bytes());
            for ws_a in &referenced_assets {
                if let Some(d) = past_view.effective_doc_ref(ws_a) {
                    cone_shas.insert(ws_a.clone(), d.sha256.clone());
                    hasher.update(ws_a.as_bytes());
                    hasher.update(b":");
                    hasher.update(d.sha256.as_bytes());
                    hasher.update(b"\n");
                }
            }
            effective_cone_hash = format!("{:x}", hasher.finalize())[..32].to_string();
        }
        last_cone_file_shas = Some(cone_shas);

        if last_cone_hash.as_deref() != Some(effective_cone_hash.as_str()) {
            last_cone_hash = Some(effective_cone_hash.clone());
            out.push(ElementTimelineBeat {
                beat_id: beat.id.clone(),
                past_file: loc.file,
                past_element_id: loc.element_id,
                matched_by: loc.matched_by,
                cone_hash: effective_cone_hash,
            });
        }
    }
    Ok(out)
}

/// Build an ephemeral `TreeView` equal to `Committed` with ONLY `element_id` spliced from `beat_id`.
pub fn splice_element_time_machine_view<'a>(
    store: &'a GraphHistoryStore,
    beat_id: &str,
    head_file: &str,
    element_id: &str,
    preserve_head_props: bool,
) -> Result<TreeView<'a>, String> {
    let head_norm = normalize_path(head_file);
    let head_view = store.live_view();
    let head_graph = load_workspace_pc_graph(&head_view, &head_norm)?;
    let resolved_element_id = resolve_target_element_id(&head_graph, &head_norm, element_id);
    let element_id = resolved_element_id.as_str();

    let past_view = store
        .project_beat(beat_id)
        .ok_or_else(|| format!("Unknown beat `{beat_id}`"))?;
    let head_ws = format!("pc/{head_norm}");
    let past_ws = store.trace_path_lineage(store.live_beat_id(), beat_id, &head_ws);
    let past_rel = past_ws.strip_prefix("pc/").unwrap_or(&past_ws).to_string();
    let past_graph = load_workspace_pc_graph(&past_view, &past_rel)?;

    let loc = find_element_across_graphs(
        &head_graph,
        &past_graph,
        &head_norm,
        element_id,
        Some(&past_rel),
    )
    .ok_or_else(|| format!("Element `{element_id}` did not exist in beat `{beat_id}`"))?;

    // Use ephemeral local `Fork` for component instances so 100% of component variants & triggers
    // remain live during Element Time Machine scrubbing (primitives automatically fall back to Detach).
    let strategy = if preserve_head_props {
        GraftStrategy::Fork {
            component_name: Some("__dw_tm_preview".to_string()),
        }
    } else {
        GraftStrategy::Detach {
            preserve_head_props: false,
        }
    };
    let grafted = graft_element_from_history(
        &head_graph,
        &past_graph,
        &head_norm,
        element_id,
        &loc.file,
        &loc.element_id,
        &strategy,
    )?;

    let mut view = head_view;
    for changed in &grafted.changed_files {
        if let Some(doc) = grafted.graph.documents.get(changed) {
            let src = paperclip::serialize::serialize_document(doc);
            let ws_p = if changed.starts_with("pc/") {
                changed.clone()
            } else {
                format!("pc/{changed}")
            };
            view = view.with_text_overlay(&ws_p, &src)?;
        }
    }
    // Generic asset carryover: carry any `assets/*` blobs referenced by the spliced element's
    // subtree (e.g. Brushwork `assets/paintings/<id>.json`, Lottie `.lottie`, images/textures)
    // from `past_view` onto `view` so isolated element time-travel reflects historical asset data!
    let mut carry_assets = BTreeSet::new();
    for a in collect_element_referenced_assets(&past_graph, &loc.file, &loc.element_id, &past_view)
    {
        carry_assets.insert(a);
    }
    for a in collect_element_referenced_assets(&head_graph, &head_norm, element_id, &past_view) {
        carry_assets.insert(a);
    }
    for ws_asset in carry_assets {
        if let Some(bytes) = past_view.read_bytes_strict(&ws_asset)? {
            view = view.with_blob_overlay(&ws_asset, &bytes)?;
        }
    }
    Ok(view)
}
