//! Headless Live Design Bar Draft Session (`take/live-bar/*`) built directly on
//! [`crate::history_engine::GraphHistoryStore`], [`crate::history_engine::prepare_composition`],
//! and `paperclip_html` dev provenance codegen.
//!
//! Hard invariants:
//! - Exploratory edits NEVER mutate `main` or tracked disk files until explicit `live_draft_save`.
//! - Draft Takes persist to a git-clean local CAS directory (`~/.dotwork/history/<hash>/live-draft/`)
//!   so browser refreshes and dev-server restarts restore unsaved changes cleanly.
//! - Candidate `.pc` edits are pre-flight validated before advancing the draft Take so invalid
//!   output never triggers broken HMR in a live app.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use paperclip::graft::GraftStrategy;
use paperclip::source_map::PcSourceMap;
use paperclip::PcGraph;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::designer::VisionImageInput;
use crate::dotproj::{sha256_hex, ConversationMessage};
use crate::history_engine::{
    evaluate_blast_radius_gate, prepare_composition, CommitCompatibility, CommitScope, DraftPick,
    GraphHistoryStore, RequestedScope, TreeView, MAIN_REF,
};
use crate::history_targets::build_universal_impact_gallery_json;
use crate::observe::{now_epoch_ms, ParticipantKind};
use crate::reconciler::Actor;
use crate::room::{next_room_id, RoomMessage, ThreadAnchor};
use crate::workspace_reactors::WorkspaceChangeReason;
use crate::workspace_store::{
    normalize_doc_path, DocOp, WorkspaceReader, WorkspaceTransaction,
};

mod disk;
mod hydrate;
mod keep;
mod publish_main;
mod read;

pub(crate) use disk::*;
pub(crate) use publish_main::*;
pub use read::DraftCompileError;
use read::{build_source_map_for_view, compile_pc_from_view};
use super::SessionStore;

pub const LIVE_BAR_DEFAULT_REF: &str = "take/live-bar/default";

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LivePinTarget {
    /// Canonical `data-pc-id` / `.pcNode` (`"<file>#<ast_id>"`) indexing directly into `PcSourceMap`.
    #[serde(default)]
    pub pc_id: Option<String>,
    /// Optional caller instance `data-pc-inst` / `.pcInst` (`"<file>#<inst_id>"`) indexing into `PcSourceMap`.
    #[serde(default)]
    pub inst_id: Option<String>,
    /// Optional sub-layer ID inside a custom/GPU/canvas `<Mount>` engine (e.g. brushwork layer, Lottie layer, mesh).
    #[serde(default)]
    pub layer_id: Option<String>,
    /// Optional human-readable sub-layer label reported by a custom/GPU/canvas engine.
    #[serde(default)]
    pub layer_label: Option<String>,
    /// Optional custom engine kind (e.g. `dotwork/brushwork`, `dotwork/skin`, `custom/lottie`).
    #[serde(default)]
    pub engine_kind: Option<String>,
    #[serde(default)]
    pub file: Option<String>,
    #[serde(default)]
    pub node_id: Option<String>,
    #[serde(default)]
    pub component_name: Option<String>,
    #[serde(default)]
    pub element_name: Option<String>,
    #[serde(default)]
    pub instance_path: Option<String>,
    #[serde(default)]
    pub src_hint: Option<String>,
    #[serde(default)]
    pub tag_name: Option<String>,
    #[serde(default)]
    pub text_preview: Option<String>,
    #[serde(default)]
    pub x: Option<f64>,
    #[serde(default)]
    pub y: Option<f64>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LiveDraftStrategyInput {
    pub kind: String,
    #[serde(default)]
    pub file: Option<String>,
    #[serde(default)]
    pub element_id: Option<String>,
    #[serde(default)]
    pub preserve_head_props: Option<bool>,
    #[serde(default)]
    pub component_name: Option<String>,
    #[serde(default)]
    pub include_shared_tokens: Option<bool>,
}

pub(crate) fn live_draft_persist_dir(project_root: &Path) -> PathBuf {
    let base = std::env::var_os("DOTWORK_HISTORY_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            let home = std::env::var_os("HOME")
                .map(PathBuf::from)
                .unwrap_or_else(std::env::temp_dir);
            home.join(".dotwork").join("history")
        });
    let abs_base = SessionStore::canonical_or_absolute(&base);
    let canon = SessionStore::canonical_or_absolute(project_root);
    let digest = sha256_hex(canon.to_string_lossy().as_bytes());
    let short = &digest[..16.min(digest.len())];
    abs_base.join(short).join("live-draft")
}

/// Single canonical predicate for non-`.pc` workspace paths that map to real project files
/// across Keep, `history_apply(main)`, Undo, Redo, and Restore.
pub(crate) fn is_publishable_non_pc_path(ws_path: &str) -> bool {
    ws_path.starts_with("code/")
        || ws_path.starts_with("assets/")
        || ws_path.starts_with("engines/")
        || ws_path.starts_with("shaders/")
        || ws_path == "dotwork.toml"
        || ws_path == "project.json"
}

pub(crate) fn normalize_ws_path_for_draft(raw: &str) -> Result<String, String> {
    let clean = raw.trim().trim_start_matches('/').replace('\\', "/");
    if clean.is_empty() {
        return Err("Empty path".to_string());
    }
    let with_prefix = if clean.starts_with("pc/") || is_publishable_non_pc_path(&clean) {
        clean
    } else if clean.ends_with(".pc") {
        format!("pc/{clean}")
    } else {
        format!("code/{clean}")
    };
    normalize_doc_path(&with_prefix)
}

pub(crate) fn infer_token_prefix_from_view(view: &TreeView<'_>) -> Option<String> {
    if let Some(toml_str) = view.read_text("dotwork.toml") {
        for line in toml_str.lines() {
            let trimmed = line.trim();
            if let Some(rest) = trimmed.strip_prefix("token_prefix") {
                if let Some((_, val)) = rest.split_once('=') {
                    let clean = val.trim().trim_matches('"').trim_matches('\'').trim();
                    if !clean.is_empty() {
                        return Some(clean.to_string());
                    }
                }
            }
        }
    }
    None
}

pub(crate) fn diff_tree_paths(base: &TreeView<'_>, draft: &TreeView<'_>) -> Vec<Value> {
    let base_docs = &base.tree_snapshot().docs;
    let draft_docs = &draft.tree_snapshot().docs;
    let mut all_paths: BTreeSet<&str> = BTreeSet::new();
    for k in base_docs.keys() {
        all_paths.insert(k.as_str());
    }
    for k in draft_docs.keys() {
        all_paths.insert(k.as_str());
    }
    let mut out = Vec::new();
    for path in all_paths {
        match (base_docs.get(path), draft_docs.get(path)) {
            (None, Some(after)) => out.push(json!({
                "path": path,
                "changeKind": "added",
                "sha256": after.sha256,
                "mediaType": after.media_type,
            })),
            (Some(before), None) => out.push(json!({
                "path": path,
                "changeKind": "removed",
                "sha256": before.sha256,
                "mediaType": before.media_type,
            })),
            (Some(before), Some(after)) if before != after => out.push(json!({
                "path": path,
                "changeKind": "modified",
                "sha256": after.sha256,
                "beforeSha256": before.sha256,
                "mediaType": after.media_type,
            })),
            _ => {}
        }
    }
    out
}

/// M35 (`P2-02`): Single canonical resolver for a Take's effective unresolved hydrated metadata
/// conflicts, shared across Manifest, Prepare (ancestor + non-ancestor), and Keep so all three
/// agree strictly on conflicted Takes (including conflicted ancestor Takes).
pub(crate) fn collect_effective_take_unresolved_conflicts(
    s: &super::Session,
    ref_key: &str,
    draft_beat: &str,
) -> Vec<crate::history_engine::CompositionConflict> {
    let mut out: Vec<crate::history_engine::CompositionConflict> = Vec::new();
    if let Some(list) = s.draft_hydrated_meta_conflicts.get(ref_key) {
        for c in list {
            if !out.iter().any(|e| e.path == c.path && e.reason == c.reason) {
                out.push(c.clone());
            }
        }
    }
    for c in s.resolve_beat_hydrated_meta_conflicts(draft_beat) {
        if !out.iter().any(|e| e.path == c.path && e.reason == c.reason) {
            out.push(c);
        }
    }
    out
}

/// P2.2 + P1-7: Count ALL beats reachable from `ref_name`'s tip (traversing BOTH `parent_id` AND
/// `merge_parents`) that are NOT reachable from `main`, deduplicating shared `compacted_ancestors`
/// across diamond DAG paths so displayed unsaved beat counts stay exact across compaction & merges!
pub(crate) fn count_beats_ahead(h: &GraphHistoryStore, ref_name: &str) -> usize {
    let Some(tip) = h.resolve_ref(ref_name).map(str::to_string) else {
        return 0;
    };
    let main_id = h.live_beat_id();
    if tip == main_id {
        return 0;
    }
    let main_ancestors = h.reachable_ancestors(main_id);
    let mut visited: BTreeSet<String> = BTreeSet::new();
    let mut compacted_ids: BTreeSet<String> = BTreeSet::new();
    let mut legacy_extra_hops = 0usize;
    let mut stack: Vec<String> = vec![tip];
    while let Some(cur_id) = stack.pop() {
        if main_ancestors.contains(&cur_id) || !visited.insert(cur_id.clone()) {
            continue;
        }
        let Some(beat) = h.get_beat(&cur_id) else {
            continue;
        };
        for anc_id in &beat.compacted_ancestors {
            if !main_ancestors.contains(anc_id) {
                compacted_ids.insert(anc_id.clone());
            }
        }
        legacy_extra_hops = legacy_extra_hops.saturating_add(
            beat.compacted_parent_hops
                .saturating_sub(beat.compacted_ancestors.len()),
        );
        if let Some(ref parent) = beat.parent_id {
            if !main_ancestors.contains(parent) && !visited.contains(parent) {
                stack.push(parent.clone());
            }
        }
        for mp in &beat.merge_parents {
            if !main_ancestors.contains(mp) && !visited.contains(mp) {
                stack.push(mp.clone());
            }
        }
    }
    compacted_ids.retain(|id| !visited.contains(id));
    visited
        .len()
        .saturating_add(compacted_ids.len())
        .saturating_add(legacy_extra_hops)
}

fn build_draft_picks(
    s: &super::Session,
    ref_name: &str,
    strategy: Option<&LiveDraftStrategyInput>,
) -> Result<Vec<DraftPick>, String> {
    let h = s.workspace.history();
    let draft_beat = h
        .resolve_ref(ref_name)
        .ok_or_else(|| format!("No active live draft ref `{ref_name}`."))?
        .to_string();

    if let Some(strat) = strategy {
        match strat.kind.as_str() {
            "detach" | "fork" => {
                let file = strat
                    .file
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .ok_or_else(|| {
                        format!(
                            "Scoped save strategy `{}` requires a non-empty `file`.",
                            strat.kind
                        )
                    })?;
                let element_id = strat
                    .element_id
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .ok_or_else(|| {
                        format!(
                            "Scoped save strategy `{}` requires a non-empty `elementId`.",
                            strat.kind
                        )
                    })?;
                let graft_strategy = match strat.kind.as_str() {
                    "detach" => GraftStrategy::Detach {
                        preserve_head_props: strat.preserve_head_props.unwrap_or(true),
                    },
                    "fork" => GraftStrategy::Fork {
                        component_name: strat.component_name.clone(),
                    },
                    _ => unreachable!(),
                };
                return Ok(vec![DraftPick {
                    beat_id: draft_beat,
                    scope: CommitScope::Element {
                        file: s.normalize_pc_rel(file),
                        element_id: element_id.to_string(),
                        strategy: graft_strategy,
                    },
                    source_ref: Some(ref_name.to_string()),
                }]);
            }
            "upstream" => {
                if strat.include_shared_tokens.unwrap_or(true) {
                    return Ok(vec![DraftPick {
                        beat_id: draft_beat,
                        scope: CommitScope::FullGraph,
                        source_ref: Some(ref_name.to_string()),
                    }]);
                }
                let file = strat
                    .file
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .ok_or_else(|| {
                        "Scoped `upstream` save with `includeSharedTokens: false` requires a non-empty `file`."
                            .to_string()
                    })?;
                let element_id = strat
                    .element_id
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .ok_or_else(|| {
                        "Scoped `upstream` save with `includeSharedTokens: false` requires a non-empty `elementId`."
                            .to_string()
                    })?;
                return Ok(vec![DraftPick {
                    beat_id: draft_beat,
                    scope: CommitScope::Element {
                        file: s.normalize_pc_rel(file),
                        element_id: element_id.to_string(),
                        strategy: GraftStrategy::Upstream {
                            include_shared_tokens: false,
                        },
                    },
                    source_ref: Some(ref_name.to_string()),
                }]);
            }
            other => {
                return Err(format!(
                    "Unsupported save strategy `{other}` (expected `detach`, `fork`, or `upstream`)."
                ));
            }
        }
    }

    Ok(vec![DraftPick {
        beat_id: draft_beat,
        scope: CommitScope::FullGraph,
        source_ref: Some(ref_name.to_string()),
    }])
}

// (`compile_pc_from_view` and `build_source_map_for_view` moved to `sessions/live_draft_read.rs`)

fn slice_numbered_lines(src: &str, target_line: usize, radius: usize) -> String {
    let lines: Vec<&str> = src.lines().collect();
    if lines.is_empty() {
        return String::new();
    }
    let idx = target_line.saturating_sub(1).min(lines.len().saturating_sub(1));
    let start = idx.saturating_sub(radius);
    let end = (idx + radius + 1).min(lines.len());
    let mut out = String::new();
    for (i, line) in lines.iter().enumerate().take(end).skip(start) {
        let lineno = i + 1;
        let marker = if lineno == target_line { ">>>" } else { "   " };
        out.push_str(&format!("{marker} {lineno:>4} | {line}\n"));
    }
    out
}

fn resolve_target_ast_context(
    s: &super::Session,
    view: &TreeView<'_>,
    source_map: &PcSourceMap,
    target: &LivePinTarget,
    allowed_roots: &[PathBuf],
) -> Value {
    let pc_id_key = target.pc_id.clone().or_else(|| {
        match (target.file.as_deref(), target.node_id.as_deref()) {
            (Some(f), Some(n)) => Some(format!("{}#{n}", s.normalize_pc_rel(f))),
            _ => None,
        }
    });

    if let Some(ref key) = pc_id_key {
        if let Some(entry) = source_map.nodes.get(key) {
            let ancestors: Vec<Value> = source_map
                .ancestors(key)
                .into_iter()
                .map(|a| {
                    json!({
                        "id": a.id,
                        "layerName": a.layer_name,
                        "component": a.component,
                        "line": a.span.start_line,
                    })
                })
                .collect();
            let caller_entry = target
                .inst_id
                .as_deref()
                .and_then(|iid| source_map.nodes.get(iid));
            let reuse_count = source_map.reuse_count(&entry.file, &entry.component);
            let inspected_styles = PcGraph::load(&entry.file, view)
                .ok()
                .and_then(|graph| {
                    let empty_variants = BTreeSet::new();
                    paperclip::inspect::inspect_node(&graph, &entry.node_id, &empty_variants).ok()
                })
                .map(|ins| {
                    json!({
                        "styles": ins.styles,
                        "args": ins.args,
                        "styleExtends": ins.style_extends,
                        "activeVariants": ins.active_variants,
                        "resolvedTokens": ins.resolved_tokens,
                    })
                });
            let engine_layer = target.layer_id.as_deref().map(|lid| {
                json!({
                    "layerId": lid,
                    "label": target.layer_label.as_deref().unwrap_or(lid),
                    "engineKind": target.engine_kind,
                })
            });
            return json!({
                "kind": if engine_layer.is_some() { "paperclipEngineLayer" } else { "paperclip" },
                "pcId": entry.id,
                "file": entry.file,
                "component": entry.component,
                "layerName": entry.layer_name,
                "span": entry.span,
                "expression": entry.expression,
                "tokens": entry.tokens,
                "variants": entry.variants,
                "reuseCount": reuse_count,
                "ancestors": ancestors,
                "callerInstance": caller_entry.map(|c| json!({
                    "id": c.id,
                    "file": c.file,
                    "component": c.component,
                    "layerName": c.layer_name,
                    "span": c.span,
                    "expression": c.expression,
                })),
                "engineLayer": engine_layer,
                "inspected": inspected_styles,
            });
        }
    }

    // Standalone custom/GPU/canvas engine sub-layer without an enclosing `.pc` node.
    if let Some(lid) = target.layer_id.as_deref() {
        return json!({
            "kind": "engineLayer",
            "layerId": lid,
            "label": target.layer_label.as_deref().unwrap_or(lid),
            "engineKind": target.engine_kind,
            "file": target.file,
        });
    }

    // Fallback for hand-written JSX/TSX via `data-dw-src="<relFile>:<line>"`.
    if let Some(hint) = target.src_hint.as_deref() {
        let mut parts = hint.rsplitn(2, ':');
        let line_num = parts.next().and_then(|s| s.parse::<usize>().ok());
        let file_rel = parts.next().unwrap_or(hint);
        let src_text = normalize_ws_path_for_draft(file_rel)
            .ok()
            .and_then(|ws| {
                view.read_text(&ws).or_else(|| {
                    let candidate = resolve_ws_path_on_disk_checked(s, &ws).ok().flatten()?;
                    let canon_candidate = SessionStore::canonical_or_absolute(&candidate);
                    let inside_root = s.project_root.as_ref().is_some_and(|root| {
                        canon_candidate.starts_with(&SessionStore::canonical_or_absolute(root))
                    }) || (ws.starts_with("engines/")
                        && s.engines_root_dir.as_ref().is_some_and(|er| {
                            canon_candidate.starts_with(&SessionStore::canonical_or_absolute(er))
                        }));
                    if !inside_root {
                        return None;
                    }
                    if !allowed_roots.is_empty()
                        && !allowed_roots.iter().any(|r| {
                            canon_candidate.starts_with(&SessionStore::canonical_or_absolute(r))
                        })
                    {
                        return None;
                    }
                    std::fs::read_to_string(&candidate).ok()
                })
            });
        if let (Some(text), Some(ln)) = (src_text, line_num) {
            return json!({
                "kind": "hostSource",
                "file": file_rel,
                "line": ln,
                "expression": slice_numbered_lines(&text, ln, 8),
            });
        }
    }

    json!({ "kind": "unresolved", "target": target })
}

fn extract_pc_code_block(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if let Some(start) = trimmed.find("```pc") {
        let after = &trimmed[start + 5..];
        let body = after.strip_prefix('\n').unwrap_or(after);
        if let Some(end) = body.find("```") {
            return Some(body[..end].trim().to_string());
        }
    }
    if let Some(start) = trimmed.find("```") {
        let after = &trimmed[start + 3..];
        let body = after.split_once('\n').map(|(_, b)| b).unwrap_or(after);
        if let Some(end) = body.find("```") {
            return Some(body[..end].trim().to_string());
        }
    }
    None
}

fn draft_baselines_path(dir: &Path) -> PathBuf {
    dir.join("draft_baselines.json")
}

fn load_draft_baselines(dir: &Path) -> BTreeMap<String, BTreeMap<String, String>> {
    let path = draft_baselines_path(dir);
    let Ok(bytes) = std::fs::read(&path) else {
        return BTreeMap::new();
    };
    if let Ok(nested) = serde_json::from_slice::<BTreeMap<String, BTreeMap<String, String>>>(&bytes)
    {
        return nested;
    }
    // Backwards compatibility with legacy flat `{ path: sha }` baseline files.
    if let Ok(flat) = serde_json::from_slice::<BTreeMap<String, String>>(&bytes) {
        let mut out = BTreeMap::new();
        if !flat.is_empty() {
            out.insert(LIVE_BAR_DEFAULT_REF.to_string(), flat);
        }
        return out;
    }
    BTreeMap::new()
}

fn load_legacy_draft_scopes_strict(
    dir: &Path,
) -> Result<BTreeMap<String, RequestedScope>, String> {
    let path = dir.join("draft_scopes.json");
    match std::fs::read(&path) {
        Ok(bytes) => serde_json::from_slice::<BTreeMap<String, RequestedScope>>(&bytes)
            .map_err(|e| format!("corrupt legacy draft_scopes.json at {}: {e}", path.display())),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(BTreeMap::new()),
        Err(e) => Err(format!("read {}: {e}", path.display())),
    }
}


impl SessionStore {
    /// Stage one or more text writes / deletes strictly onto the live-bar Draft Take
    /// (`take/live-bar/default`), pre-flight validating `.pc` syntax before advancing the draft
    /// so broken edits never crash HMR. Never mutates `main` or tracked disk files!
    pub fn live_draft_stage_files(
        &self,
        session_id: &str,
        ref_name: Option<&str>,
        writes: Vec<(String, String)>,
        deletes: Vec<String>,
        author: &str,
        label: &str,
        requested_scope: Option<&RequestedScope>,
    ) -> Result<Value, String> {
        self.live_draft_stage_files_checked(
            session_id,
            ref_name,
            writes,
            deletes,
            author,
            label,
            requested_scope,
            None,
            None,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn live_draft_stage_files_checked(
        &self,
        session_id: &str,
        ref_name: Option<&str>,
        writes: Vec<(String, String)>,
        deletes: Vec<String>,
        author: &str,
        label: &str,
        requested_scope: Option<&RequestedScope>,
        expected_base_hashes: Option<&BTreeMap<String, String>>,
        expected_disk_fps: Option<&BTreeMap<String, String>>,
    ) -> Result<Value, String> {
        let ref_key = ref_name
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(LIVE_BAR_DEFAULT_REF)
            .to_string();
        if ref_key == MAIN_REF {
            return Err("live_draft_stage_files cannot write directly to `main`.".to_string());
        }
        if ref_key.starts_with("git/") {
            return Err(format!(
                "Imported git branch ref `{ref_key}` is read-only; fork a new `take/...` ref first."
            ));
        }

        let mut ops: Vec<DocOp> = Vec::new();
        let mut touched_pc_rels: Vec<String> = Vec::new();
        let mut normalized_writes: Vec<(String, String)> = Vec::new();
        for (raw_path, content) in writes {
            let ws_path = normalize_ws_path_for_draft(&raw_path)?;
            if let Some(rel) = ws_path.strip_prefix("pc/") {
                touched_pc_rels.push(rel.to_string());
            }
            normalized_writes.push((ws_path.clone(), content.clone()));
            ops.push(DocOp::PutText {
                path: ws_path,
                content,
                media_type: None,
                retention: None,
            });
        }
        let mut normalized_deletes: Vec<String> = Vec::new();
        for raw_path in deletes {
            let ws_path = normalize_ws_path_for_draft(&raw_path)?;
            normalized_deletes.push(ws_path.clone());
            ops.push(DocOp::Delete { path: ws_path });
        }
        if ops.is_empty() {
            return Err("No file changes provided.".to_string());
        }

        let (rev, response_val, event_payload) = {
            let mut guard = self.write_session(session_id)?;
            let s = &mut *guard;
            self.hydrate_persisted_live_draft_if_present(s, &ref_key)?;

            // Fail closed if staging a deletion of an existing disk host file that is NOT loaded
            // in the workspace tree yet (prevents silent `ok: true, mutated: false` no-op!).
            if !normalized_deletes.is_empty() {
                let h = s.workspace.history();
                let cur_view = h.project_ref(&ref_key).unwrap_or_else(|| h.live_view());
                for del_path in &normalized_deletes {
                    if cur_view.effective_doc_ref(del_path).is_none() {
                        if let Some(dst) = resolve_ws_path_on_disk_checked(s, del_path)? {
                            if dst.is_file() {
                                return Err(format!(
                                    "Cannot stage deletion of unloaded host file `{del_path}`: it is not tracked in workspace history yet. Stage or load it before deleting."
                                ));
                            }
                        }
                    }
                }
            }

            // Atomic optimistic base check under the write lock (prevents overlapping AI pin
            // turns, concurrent slice edits, or mid-flight IDE edits from silently clobbering
            // each other!).
            if let Some(expected_map) = expected_base_hashes {
                let h = s.workspace.history();
                let main_view = h.live_view();
                let cur_view = h.project_ref(&ref_key).unwrap_or_else(|| h.live_view());
                for (ws_path, expected_sha) in expected_map {
                    let take_diverged_from_main =
                        cur_view.read_bytes(ws_path) != main_view.read_bytes(ws_path);
                    let cur_text = if !ws_path.starts_with("pc/") && !take_diverged_from_main {
                        if s.project_root.is_some() {
                            resolve_ws_path_on_disk_checked(s, ws_path)?
                                .and_then(|dst| std::fs::read_to_string(dst).ok())
                        } else {
                            cur_view.read_text(ws_path)
                        }
                    } else {
                        cur_view.read_text(ws_path).or_else(|| {
                            if ws_path.starts_with("pc/") {
                                None
                            } else {
                                resolve_ws_path_on_disk(s, ws_path)
                                    .and_then(|dst| std::fs::read_to_string(dst).ok())
                            }
                        })
                    };
                    let actual_fp = match cur_text {
                        Some(src) => super::sha256_hex(src.as_bytes()),
                        None => MISSING_BASELINE_SENTINEL.to_string(),
                    };
                    if actual_fp != *expected_sha {
                        return Err(format!(
                            "Draft or disk file `{ws_path}` changed while this turn was in flight. Please retry on the latest draft."
                        ));
                    }
                }
            }
            if let Some(disk_map) = expected_disk_fps {
                for (ws_path, expected_fp) in disk_map {
                    if let Some(dst) = resolve_ws_path_on_disk(s, ws_path) {
                        let actual_fp = disk_baseline_fingerprint(&dst).map_err(|e| {
                            format!("Disk freshness check failed for `{ws_path}`: {e}")
                        })?;
                        if actual_fp != *expected_fp {
                            return Err(format!(
                                "Draft or disk file `{ws_path}` changed on disk while this turn was in flight. Please retry on the latest disk version."
                            ));
                        }
                    }
                }
            }

            // 1. Pre-flight validate every touched `.pc` AND host `.tsx`/`.jsx`/`.ts`/`.js` file
            //    BEFORE mutating the draft Take (100% red-screen immunity on both Paperclip and plain React/Vite!).
            {
                let h = s.workspace.history();
                let mut tentative = h
                    .project_ref(&ref_key)
                    .unwrap_or_else(|| h.live_view());
                for (ws_path, content) in &normalized_writes {
                    tentative = tentative.with_text_overlay(ws_path, content)?;
                }
                for ws_path in &normalized_deletes {
                    tentative = tentative.with_delete_overlay(ws_path)?;
                }
                for rel in &touched_pc_rels {
                    if let Err(err) = PcGraph::load(rel, &tentative) {
                        return Ok(json!({
                            "ok": false,
                            "refName": ref_key,
                            "error": format!("Pre-flight validation failed for `{rel}`: {err}"),
                        }));
                    }
                }
                for (ws_path, content) in &normalized_writes {
                    if !ws_path.starts_with("pc/")
                        && (ws_path.ends_with(".tsx")
                            || ws_path.ends_with(".jsx")
                            || ws_path.ends_with(".ts")
                            || ws_path.ends_with(".js")
                            || ws_path.ends_with(".mjs"))
                    {
                        if let Err(err) = dotwork_compiler::code_bundler::transpile_tsx_to_esm(ws_path, content) {
                            return Ok(json!({
                                "ok": false,
                                "refName": ref_key,
                                "error": format!("Pre-flight TSX/JS parse failed for `{ws_path}`: {err}"),
                            }));
                        }
                    }
                }
            }

            // Snapshot exact pre-mutation Take state + baselines + pending deletes + scopes so
            // any commit or CAS persistence failure rolls back cleanly with ZERO orphaned beats!
            let take_abort_snap = s.workspace.history().take_abort_snapshot(&ref_key);
            let prev_baselines = s.draft_disk_baselines.clone();
            let prev_beat_baselines = s.beat_disk_baselines.clone();
            let prev_pending_deletes = s.draft_pending_deletes.clone();
            let prev_scopes = s.draft_requested_scopes.clone();

            // Record per-Take first-touch baseline fingerprints (`Missing` or `sha256`), anchoring
            // on the Take's fork-point LCA if already diverged from `main`!
            let touched_paths: Vec<String> = normalized_writes
                .iter()
                .map(|(p, _)| p.clone())
                .chain(normalized_deletes.iter().cloned())
                .collect();
            record_take_first_touch_baselines(s, &ref_key, &touched_paths, expected_disk_fps)?;
            // P0-2: Reconcile `draft_pending_deletes` via ONE canonical owner!
            reconcile_take_pending_deletes_after_ops(s, &ref_key, &ops);
            if let Some(scope) = requested_scope {
                s.draft_requested_scopes
                    .insert(ref_key.clone(), scope.clone());
            }

            // 2. Lazily fork `ref_key` from `main` if it does not exist yet.
            if s.workspace.history().resolve_ref(&ref_key).is_none() {
                if let Err(err) = s.workspace.history_mut().create_take(&ref_key, None) {
                    s.draft_disk_baselines = prev_baselines;
                    s.beat_disk_baselines = prev_beat_baselines;
                    s.draft_pending_deletes = prev_pending_deletes;
                    s.draft_requested_scopes = prev_scopes;
                    return Err(err);
                }
            }

            // 3. Commit atomically onto the Draft Take (NEVER touching `main` or disk!).
            // Defer auto-compaction ONLY after fallible pre-checks have succeeded (P2-1).
            s.workspace.history_mut().begin_deferred_compaction();
            let by = if author == "designer" || author == "ai" {
                "ai"
            } else {
                "user"
            };
            let mut tx = WorkspaceTransaction::new(author, by, label);
            tx.ops = ops;
            let outcome = match s.workspace.history_mut().commit_tx_on(
                &ref_key,
                tx,
                crate::history_engine::BeatKind::Edit,
                true,
                None,
                Vec::new(),
                None,
            ) {
                Ok(out) => out,
                Err(err) => {
                    s.draft_disk_baselines = prev_baselines;
                    s.beat_disk_baselines = prev_beat_baselines;
                    s.draft_pending_deletes = prev_pending_deletes;
                    s.draft_requested_scopes = prev_scopes;
                    s.workspace
                        .history_mut()
                        .rollback_failed_take_commit(take_abort_snap);
                    return Err(err);
                }
            };
            if let Some(ref bid) = outcome.beat_id {
                if let Some(map) = s.draft_disk_baselines.get(&ref_key).cloned() {
                    s.beat_disk_baselines.insert(bid.clone(), map);
                }
            }

            // 4. Persist git-clean CAS journal + baselines + scopes; fail closed & roll back Take
            //    beat + ref + baselines cleanly on I/O error (zero orphaned beats!).
            let cas_durability_warning = match self.persist_live_draft_store_if_disk_backed(s) {
                Ok(warn) => warn,
                Err(err) => {
                    s.draft_disk_baselines = prev_baselines;
                    s.beat_disk_baselines = prev_beat_baselines;
                    s.draft_pending_deletes = prev_pending_deletes;
                    s.draft_requested_scopes = prev_scopes;
                    s.workspace
                        .history_mut()
                        .rollback_failed_take_commit(take_abort_snap);
                    return Err(format!("Failed to persist live draft to disk: {err}"));
                }
            };
            s.maybe_auto_compact_and_prune();

            // 5. Build Layer-1 instant CSS patch map + Blast-Radius gate & gallery preview.
            let h = s.workspace.history();
            let draft_view = h
                .project_ref(&ref_key)
                .ok_or_else(|| format!("Draft ref `{ref_key}` vanished after commit."))?;
            let mut live_css_patch: BTreeMap<String, String> = BTreeMap::new();
            for rel in &touched_pc_rels {
                if let Ok(compiled) = compile_pc_from_view(
                    &draft_view,
                    rel,
                    None,
                    true,
                    None,
                    &s.project_fonts,
                    &s.project_global_styles,
                ) {
                    if let Some(css) = compiled.get("css").and_then(Value::as_str) {
                        live_css_patch.insert(rel.clone(), css.to_string());
                    }
                }
            }

            let changed_paths = diff_tree_paths(&h.live_view(), &draft_view);
            let unsaved_beats = count_beats_ahead(h, &ref_key);
            let durability_warnings: Vec<String> = cas_durability_warning.into_iter().collect();

            // Keep `draft/stage` blazing fast (< 30 ms even on 50+ file repos like Mothership!):
            // heavy blast-radius gallery projection runs strictly on demand during `draft/prepare`
            // (when clicking `Save (N)`).
            let _ = requested_scope;
            let effective_tree_sha =
                effective_ref_revision_hash(s, &ref_key, &outcome.tree_sha256);
            s.bump_manifest_version();
            let resp = json!({
                "ok": true,
                "refName": ref_key,
                "beatId": outcome.beat_id,
                "treeSha256": effective_tree_sha,
                "unsavedBeats": unsaved_beats,
                "changedPaths": changed_paths,
                "liveCssPatch": live_css_patch,
                "durabilityWarnings": durability_warnings,
            });
            let ev = json!({
                "refName": ref_key,
                "beatId": outcome.beat_id,
                "treeSha256": effective_tree_sha,
                "unsavedBeats": unsaved_beats,
                "changedPaths": changed_paths,
                "liveCssPatch": live_css_patch,
                "label": label,
            });
            (s.rev, resp, ev)
        };

        self.emit(session_id, "live_draft_updated", rev, event_payload);
        Ok(response_val)
    }

    /// Phase 1 Save Preview: evaluate `prepare_composition` + Blast-Radius Gate + Impact Gallery
    /// for the live-bar Draft Take with an optional `detach` / `fork` / `upstream` strategy.
    pub fn live_draft_prepare(
        &self,
        session_id: &str,
        ref_name: Option<&str>,
        strategy: Option<&LiveDraftStrategyInput>,
        requested_scope: Option<&RequestedScope>,
    ) -> Result<Value, String> {
        let ref_key = ref_name
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(LIVE_BAR_DEFAULT_REF);
        let needs_hydrate = {
            let guard = self.read_session(session_id)?;
            !guard.persisted_drafts_hydrated
        };
        if needs_hydrate {
            let mut guard = self.write_session(session_id)?;
            self.hydrate_persisted_live_draft_if_present(&mut guard, ref_key)?;
        }
        let guard = self.read_session(session_id)?;
        let s = &*guard;
        let h = s.workspace.history();
        // Always validate strategy shape FIRST (even on ancestor no-op Takes!).
        let picks = build_draft_picks(s, ref_key, strategy)?;
        let all_ref_pending_deletes: Vec<String> = s
            .draft_pending_deletes
            .get(ref_key)
            .map(|set| set.iter().cloned().collect())
            .unwrap_or_default();
        let pending_deletes = pending_deletes_for_picks(s, ref_key, &picks);
        let raw_draft_tree_sha = h
            .project_ref(ref_key)
            .map(|v| v.tree_snapshot().compute_hash());
        // P1-5: Compute Take identity from the COMPLETE normalized intent (tree + all_ref_pending_deletes)
        // regardless of publication scope so manifest, Prepare, and Keep ALWAYS agree on `draftTreeSha256`!
        let draft_tree_sha = raw_draft_tree_sha
            .as_deref()
            .map(|sha| compute_review_draft_hash(sha, &all_ref_pending_deletes));
        let main_tree_sha = h.live_tree_sha256().to_string();
        let locked_paths = s
            .reconciler
            .blocking_paths_readonly(None, now_epoch_ms());
        // Match Keep's exact publication plan: an ancestor Take contributes ZERO graph edits
        // (NEVER calling `prepare_composition` on an ancestor beat, which would roll `main`
        // backwards!), while any rehydrated `pending_deletes` still surface as explicit,
        // lock-checked, review-requiring changes bound into `draftTreeSha256`!
        if let Some(draft_beat) = h.resolve_ref(ref_key) {
            if h.lca_beat(h.live_beat_id(), draft_beat).as_deref() == Some(draft_beat) {
                let unresolved_conflicts =
                    collect_effective_take_unresolved_conflicts(s, ref_key, draft_beat);
                if pending_deletes.is_empty() && unresolved_conflicts.is_empty() {
                    return Ok(json!({
                        "refName": ref_key,
                        "beatId": draft_beat,
                        "draftTreeSha256": draft_tree_sha,
                        "mainTreeSha256": main_tree_sha,
                        "compatibility": "clean",
                        "changedPaths": Vec::<String>::new(),
                        "affectedFiles": Vec::<String>::new(),
                        "affectedComponents": Vec::<String>::new(),
                        "affectedComponentCount": 0,
                        "blastRadius": Vec::<Value>::new(),
                        "compositionConflicts": Vec::<Value>::new(),
                        "missingDependencyPaths": Vec::<String>::new(),
                        "lockedConflicts": Vec::<String>::new(),
                        "diagnostics": Vec::<Value>::new(),
                        "gateVerdict": { "status": "autoPass" },
                        "impactGallery": Vec::<Value>::new(),
                    }));
                }
                let locked_conflicts =
                    crate::history_engine::compose::find_locked_path_conflicts(
                        &pending_deletes,
                        &locked_paths,
                    );
                let compat = if !locked_conflicts.is_empty() {
                    CommitCompatibility::BlockedByLock
                } else if !unresolved_conflicts.is_empty() {
                    CommitCompatibility::HasConflicts
                } else {
                    CommitCompatibility::Clean
                };
                let (verdict_status, reason) = if !locked_conflicts.is_empty() {
                    (
                        "blocked",
                        format!("Blocked by FieldLock(s): {}", locked_conflicts.join(", ")),
                    )
                } else if !unresolved_conflicts.is_empty() {
                    (
                        "blocked",
                        format!(
                            "Take has {} unresolved metadata conflict(s): {}",
                            unresolved_conflicts.len(),
                            unresolved_conflicts
                                .iter()
                                .map(|c| c.reason.as_str())
                                .collect::<Vec<_>>()
                                .join("; ")
                        ),
                    )
                } else {
                    (
                        "requireReview",
                        format!(
                            "Deletes {} staged host file(s) from disk.",
                            pending_deletes.len()
                        ),
                    )
                };
                return Ok(json!({
                    "refName": ref_key,
                    "beatId": draft_beat,
                    "draftTreeSha256": draft_tree_sha,
                    "mainTreeSha256": main_tree_sha,
                    "compatibility": compat,
                    "changedPaths": pending_deletes,
                    "affectedFiles": pending_deletes,
                    "affectedComponents": Vec::<String>::new(),
                    "affectedComponentCount": 0,
                    "blastRadius": Vec::<Value>::new(),
                    "compositionConflicts": unresolved_conflicts,
                    "missingDependencyPaths": Vec::<String>::new(),
                    "lockedConflicts": locked_conflicts,
                    "diagnostics": Vec::<Value>::new(),
                    "gateVerdict": {
                        "status": verdict_status,
                        "reason": reason,
                        "unexpectedComponentCount": 0,
                        "affectedFileCount": pending_deletes.len(),
                    },
                    "impactGallery": Vec::<Value>::new(),
                }));
            }
        }
        let mut prepared = prepare_composition(h, MAIN_REF, &picks, &locked_paths, None)?;
        if let Some(draft_beat) = h.resolve_ref(ref_key) {
            let hydrated_conflicts =
                collect_effective_take_unresolved_conflicts(s, ref_key, draft_beat);
            if !hydrated_conflicts.is_empty() {
                for c in hydrated_conflicts {
                    if !prepared.composition_conflicts.iter().any(|e| e.path == c.path && e.reason == c.reason) {
                        prepared.composition_conflicts.push(c);
                    }
                }
                if !matches!(prepared.compatibility, CommitCompatibility::BlockedByLock) {
                    prepared.compatibility = CommitCompatibility::HasConflicts;
                }
            }
        }
        if !pending_deletes.is_empty() {
            for del_p in &pending_deletes {
                if !prepared.changed_paths.contains(del_p) {
                    prepared.changed_paths.push(del_p.clone());
                }
                if !prepared.affected_files.contains(del_p) {
                    prepared.affected_files.push(del_p.clone());
                }
            }
            let del_locks = crate::history_engine::compose::find_locked_path_conflicts(
                &pending_deletes,
                &locked_paths,
            );
            for lp in del_locks {
                if !prepared.locked_conflicts.contains(&lp) {
                    prepared.locked_conflicts.push(lp);
                }
            }
            if !prepared.locked_conflicts.is_empty() {
                prepared.compatibility = CommitCompatibility::BlockedByLock;
            }
        }
        let req = requested_scope
            .cloned()
            .or_else(|| s.draft_requested_scopes.get(ref_key).cloned())
            .unwrap_or(RequestedScope::SystemWide);
        let mut gate_verdict = serde_json::to_value(evaluate_blast_radius_gate(h, &prepared, &req))
            .unwrap_or_else(|_| json!({ "status": "autoPass" }));
        if !pending_deletes.is_empty()
            && gate_verdict.get("status").and_then(Value::as_str) == Some("autoPass")
        {
            gate_verdict = json!({
                "status": "requireReview",
                "reason": format!(
                    "Deletes {} staged host file(s) from disk.",
                    pending_deletes.len()
                ),
                "unexpectedComponentCount": 0,
                "affectedFileCount": prepared.affected_files.len(),
            });
        }
        // For focused edits (<= 16 affected components), build full isolated before/after renders;
        // for sweeping token/theme changes across 50+ files, emit instant static blast-radius cards
        // so the ImpactGalleryDrawer opens in < 30 ms without blocking on 150 full compilations.
        let gallery: Vec<Value> = if prepared.blast_radius.len() <= 16 {
            build_universal_impact_gallery_json(h, &prepared)
        } else {
            prepared
                .blast_radius
                .iter()
                .take(48)
                .map(|entry| {
                    json!({
                        "targetId": "html",
                        "changeKind": "modified",
                        "file": entry.file,
                        "componentName": entry.component_name,
                        "hopDepth": entry.hop_depth,
                        "affectedInstanceIds": entry.affected_instance_ids,
                        "reasons": entry.reasons,
                        "visuallyChanged": true,
                        "diffSummary": entry.reasons.join(" · "),
                        "beforeImageUrl": Value::Null,
                        "afterImageUrl": Value::Null,
                    })
                })
                .collect()
        };

        Ok(json!({
            "refName": ref_key,
            "beatId": prepared.beat_id,
            "draftTreeSha256": draft_tree_sha,
            "mainTreeSha256": main_tree_sha,
            "compatibility": prepared.compatibility,
            "changedPaths": prepared.changed_paths,
            "affectedFiles": prepared.affected_files,
            "affectedComponents": prepared.affected_components,
            "affectedComponentCount": prepared.affected_components.len(),
            "blastRadius": prepared.blast_radius,
            "compositionConflicts": prepared.composition_conflicts,
            "missingDependencyPaths": prepared.missing_dependency_paths,
            "lockedConflicts": prepared.locked_conflicts,
            "diagnostics": prepared.diagnostics,
            "warnings": prepared.warnings,
            "gateVerdict": gate_verdict,
            "impactGallery": gallery,
        }))
    }

}
