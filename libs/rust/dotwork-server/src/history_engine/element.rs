//! Element-Scoped Time Machine: cone-hash beat filtering & ephemeral `Fork` splicing.

use std::collections::BTreeMap;

use paperclip::graft::{
    collect_element_dependency_cone, find_element_across_graphs, graft_element_from_history,
    ElementMatchKind, GraftStrategy,
};
use paperclip::semantic::normalize_path;
use paperclip::{ParsedDocCache, PcGraph};
use serde::{Deserialize, Serialize};

use crate::workspace_store::WorkspaceReader;

use super::store::{load_workspace_pc_graph, GraphHistoryStore, TreeView};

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

/// Filter `GraphHistoryStore` down to ONLY the beats where `element_id`'s transitive dependency
/// cone actually changed — using a shared `ParsedDocCache` + O(cone_files) hash fast-skip so
/// hundreds of beats touching unrelated files skip in nanoseconds!
pub fn filter_beats_for_element(
    store: &GraphHistoryStore,
    head_file: &str,
    element_id: &str,
) -> Result<Vec<ElementTimelineBeat>, String> {
    let head_norm = normalize_path(head_file);
    let head_view = store.live_view();
    let mut shared_ast_cache = ParsedDocCache::new();
    let head_graph = PcGraph::load_cached(&head_norm, &head_view, &mut shared_ast_cache)?;
    let head_ws_path = format!("pc/{head_norm}");
    let head_beat_id = store.live_beat_id();

    let mut out = Vec::new();
    let mut last_cone_hash: Option<String> = None;
    let mut last_cone_file_shas: Option<BTreeMap<String, String>> = None;

    for beat in store.beats() {
        if !beat.render_ok {
            continue;
        }
        let Some(past_view) = store.project_beat(&beat.id) else {
            continue;
        };
        let past_ws_path = store.trace_path_lineage(head_beat_id, &beat.id, &head_ws_path);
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
        // Snapshot exact SHA-256 of every file in this element's cone for future O(cone) fast-skips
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
        last_cone_file_shas = Some(cone_shas);

        if last_cone_hash.as_deref() != Some(cone.cone_hash.as_str()) {
            last_cone_hash = Some(cone.cone_hash.clone());
            out.push(ElementTimelineBeat {
                beat_id: beat.id.clone(),
                past_file: loc.file,
                past_element_id: loc.element_id,
                matched_by: loc.matched_by,
                cone_hash: cone.cone_hash,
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
    Ok(view)
}
