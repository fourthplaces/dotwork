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
use paperclip::source_map::{build_workspace_source_map, PcSourceMap};
use paperclip::{parse_document, PcGraph};
use paperclip_html::{
    emit_react_dts, emit_react_tsx_with_options, lower_html_css_with_options, HtmlLowerOptions,
    ReactCodegenOptions,
};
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
pub(super) fn is_publishable_non_pc_path(ws_path: &str) -> bool {
    ws_path.starts_with("code/")
        || ws_path.starts_with("assets/")
        || ws_path.starts_with("engines/")
        || ws_path.starts_with("shaders/")
        || ws_path == "dotwork.toml"
        || ws_path == "project.json"
}

fn normalize_ws_path_for_draft(raw: &str) -> Result<String, String> {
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

fn infer_token_prefix_from_view(view: &TreeView<'_>) -> Option<String> {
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

pub(super) fn diff_tree_paths(base: &TreeView<'_>, draft: &TreeView<'_>) -> Vec<Value> {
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
pub(super) fn collect_effective_take_unresolved_conflicts(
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
fn count_beats_ahead(h: &GraphHistoryStore, ref_name: &str) -> usize {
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

fn compile_pc_from_view(
    view: &TreeView<'_>,
    pc_path: &str,
    css_import_path: Option<&str>,
    emit_dev_provenance: bool,
    token_prefix_override: Option<&str>,
    extra_fonts: &[paperclip::FontConfig],
    global_styles: &[String],
) -> Result<Value, String> {
    let clean_pc = pc_path.trim().trim_start_matches('/').replace('\\', "/");
    if clean_pc.is_empty() || view.read_text(&format!("pc/{clean_pc}")).is_none() {
        return Err(format!(
            "Compile `{clean_pc}` failed: document `pc/{clean_pc}` not found in selected view."
        ));
    }
    let graph = PcGraph::load(&clean_pc, view)
        .map_err(|e| format!("Compile `{clean_pc}` failed: {e}"))?;
    let inferred_prefix = infer_token_prefix_from_view(view);
    let token_prefix = token_prefix_override.or(inferred_prefix.as_deref());
    let lower_opts = HtmlLowerOptions {
        extra_fonts,
        global_styles,
        token_prefix,
        emit_imported_tokens: false,
        emit_imported_component_css: false,
        ..HtmlLowerOptions::default()
    };
    let output = lower_html_css_with_options(&graph, &lower_opts)?;

    let file_name = Path::new(&clean_pc)
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or(&clean_pc);
    let css_import = css_import_path
        .map(str::to_string)
        .unwrap_or_else(|| format!("./{file_name}.css"));

    let react_opts = ReactCodegenOptions {
        dev_provenance_file: emit_dev_provenance.then(|| clean_pc.clone()),
        ..ReactCodegenOptions::default()
    };
    let tsx = emit_react_tsx_with_options(&output, &css_import, &react_opts);
    let js = dotwork_compiler::code_bundler::transpile_tsx_to_esm(
        &format!("{clean_pc}.tsx"),
        &tsx,
    )
    .ok();
    let dts = emit_react_dts(&output);

    let components: Vec<Value> = output
        .components
        .iter()
        .map(|c| {
            let variants: Vec<String> = c
                .variants
                .iter()
                .map(|v| match &v.kind {
                    paperclip::ast::VariantKind::Boolean { name, .. } => name.clone(),
                    paperclip::ast::VariantKind::Exclusive { group, .. } => group.clone(),
                })
                .collect();
            json!({
                "name": c.name,
                "variants": variants,
            })
        })
        .collect();

    Ok(json!({
        "ok": true,
        "pcPath": clean_pc,
        "js": js,
        "tsx": tsx,
        "css": output.css,
        "dts": dts,
        "components": components,
    }))
}

fn build_source_map_for_view(view: &TreeView<'_>) -> PcSourceMap {
    let mut parsed_docs: BTreeMap<String, (paperclip::Document, String)> = BTreeMap::new();
    for rel in view.list_pc_rel_paths() {
        let ws_path = format!("pc/{rel}");
        let Some(src) = view.read_text(&ws_path) else {
            continue;
        };
        if let Ok(doc) = parse_document(&src, &rel) {
            parsed_docs.insert(rel, (doc, src));
        }
    }
    build_workspace_source_map(&parsed_docs)
}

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

/// Shared canonical resolver for both `pc/*` and non-`.pc` (`code/*`, `assets/*`) workspace keys.
/// For `code/<rel>`, distinguishes real `project.json` / `<root>/code/` projects from Vite/React
/// host files mapped under `code/src/...`, and fails closed if both `<root>/code/<rel>` and
/// `<root>/<rel>` exist simultaneously on disk!
fn resolve_ws_path_on_disk_checked(
    s: &super::Session,
    ws_path: &str,
) -> Result<Option<PathBuf>, String> {
    // Packed archive files (`.dotproj`, `.dotwork`) NEVER map workspace keys to loose files in
    // their parent directory or ancestor repo!
    if s.is_archive_session() {
        return Ok(None);
    }
    if let Some(rel) = ws_path.strip_prefix("pc/") {
        let Some(base) = s.pc_disk_base_dir() else {
            return Ok(None);
        };
        return Ok(Some(base.join(rel)));
    }
    let Some(root) = s.project_root.as_ref().or(s.source_path.as_ref()) else {
        return Ok(None);
    };
    if let Some(rel) = ws_path.strip_prefix("code/") {
        let p = Path::new(rel);
        if rel.is_empty()
            || p.is_absolute()
            || p.components()
                .any(|c| matches!(c, std::path::Component::ParentDir))
        {
            return Err(format!("Unsafe non-.pc workspace path `{ws_path}`."));
        }
        // Single-file `.pc` sessions resolve `code/*` EXCLUSIVELY under their recorded sibling
        // `code_root_dir` (`<src_dir>/code`), NEVER falling back to an unrelated ancestor repo file!
        if s.pc_root_dir.is_some() {
            return Ok(s.code_root_dir.as_ref().map(|r| r.join(rel)));
        }
        // Fail closed when both `<project>/code/<rel>` and `<project>/<rel>` exist simultaneously.
        let cand_code = root.join("code").join(rel);
        let cand_root = root.join(rel);
        if cand_code.exists() && cand_root.exists() {
            return Err(format!(
                "Ambiguous host file path `{ws_path}`: both `{}` and `{}` exist on disk.",
                cand_code.display(),
                cand_root.display()
            ));
        }
        if let Some(ref code_root) = s.code_root_dir {
            // Plain Vite/React folder (`code_root == root`): prefer an existing `<root>/code/<rel>`
            // over `<root>/<rel>` so folders that happen to have a real `code/` subdir write to it!
            if code_root == root {
                if cand_code.exists() {
                    return Ok(Some(cand_code));
                }
                return Ok(Some(cand_root));
            }
            // `project.json` project (`code_root == <root>/code`): prefer `<root>/code/<rel>`,
            // falling back to `<root>/<rel>` only when `<root>/<rel>` already exists (hybrid repo).
            let canonical = code_root.join(rel);
            if canonical.exists() || !cand_root.exists() {
                return Ok(Some(canonical));
            }
            return Ok(Some(cand_root));
        }
        if cand_code.exists() || root.join("project.json").is_file() {
            return Ok(Some(cand_code));
        }
        return Ok(Some(cand_root));
    }
    if let Some(rel) = ws_path.strip_prefix("engines/") {
        let p = Path::new(rel);
        if rel.is_empty()
            || p.is_absolute()
            || p.components()
                .any(|c| matches!(c, std::path::Component::ParentDir))
        {
            return Err(format!("Unsafe non-.pc workspace path `{ws_path}`."));
        }
        if let Some(ref eng_root) = s.engines_root_dir {
            return Ok(Some(eng_root.join(rel)));
        }
        return Ok(Some(root.join("engines").join(rel)));
    }
    let p = Path::new(ws_path);
    if ws_path.is_empty()
        || p.is_absolute()
        || p.components()
            .any(|c| matches!(c, std::path::Component::ParentDir))
    {
        return Err(format!("Unsafe workspace path `{ws_path}`."));
    }
    Ok(Some(root.join(ws_path)))
}

fn resolve_ws_path_on_disk(s: &super::Session, ws_path: &str) -> Option<PathBuf> {
    resolve_ws_path_on_disk_checked(s, ws_path).ok().flatten()
}

const MISSING_BASELINE_SENTINEL: &str = "__MISSING__";

/// Single canonical ancestor-walking disk baseline resolver shared by Fork (`history_create_take`),
/// Keep (`live_draft_save`), and `history_apply(main)`:
/// walks `beat_id` and its non-`main` ancestors (stopping at `lca(main, beat_id)`), collecting
/// per-path baselines from both `s.beat_disk_baselines` and any non-`main` ref currently pointing
/// at each visited beat so advancing a Take tip or forking a historical beat NEVER drops freshness
/// obligations.
pub(super) fn resolve_beat_disk_baselines(
    s: &super::Session,
    beat_id: &str,
) -> BTreeMap<String, String> {
    let h = s.workspace.history();
    let stop_lca = h.lca_beat(h.live_beat_id(), beat_id);
    let mut out: BTreeMap<String, String> = BTreeMap::new();
    let mut cur = Some(beat_id.to_string());
    let mut seen: BTreeSet<String> = BTreeSet::new();
    while let Some(bid) = cur {
        if !seen.insert(bid.clone()) {
            break;
        }
        if stop_lca.as_deref() == Some(bid.as_str()) {
            break;
        }
        if let Some(map) = s.beat_disk_baselines.get(&bid) {
            for (k, v) in map {
                out.entry(k.clone()).or_insert_with(|| v.clone());
            }
        }
        for (ref_name, ref_beat) in h.refs() {
            if ref_name.as_str() != MAIN_REF && ref_beat.as_str() == bid.as_str() {
                if let Some(map) = s.draft_disk_baselines.get(ref_name) {
                    for (k, v) in map {
                        out.entry(k.clone()).or_insert_with(|| v.clone());
                    }
                }
            }
        }
        cur = h.get_beat(&bid).and_then(|b| b.parent_id.clone());
    }
    out
}

/// Verify disk freshness for `history_apply(..., "main", ...)` using the SAME safety contract as
/// Keep:
/// 1. Every disk file in `changed_paths` must still match `main`'s current tree (blocks dirty
///    uncommitted IDE edits), EXCEPT unloaded Vite host files not in `main` whose disk fingerprint
///    matches a recorded Take/beat first-touch baseline!
/// 2. If any pick has recorded first-touch baselines along its non-`main` ancestry (including
///    restarted Takes, advanced tips, historical forks, and cross-Take compositions), disk must
///    still match that recorded baseline — UNLESS all picks are `FullGraph` `.pc` merges with a
///    real diverged DAG LCA whose fingerprint equals the baseline AND disk matches `main`!
/// 3. If any pick is element-scoped (`!FullGraph`) and has diverged from `main` via an LCA, disk
///    must still match the fork-point LCA (never silently overwrite a collaborator's newer element!).
pub(super) fn verify_history_apply_main_freshness(
    s: &super::Session,
    picks: &[DraftPick],
    changed_paths: &[String],
) -> Result<BTreeMap<PathBuf, String>, String> {
    let h = s.workspace.history();
    let main_view = h.live_view();
    let all_full_graph = picks
        .iter()
        .all(|p| matches!(p.scope, CommitScope::FullGraph));

    let pick_baselines: Vec<(String, BTreeMap<String, String>)> = picks
        .iter()
        .map(|p| (p.beat_id.clone(), resolve_beat_disk_baselines(s, &p.beat_id)))
        .collect();
    let mut verified_fps: BTreeMap<PathBuf, String> = BTreeMap::new();

    for ws_path in changed_paths {
        let Some(dst) = resolve_ws_path_on_disk_checked(s, ws_path)? else {
            continue;
        };
        let actual_fp = disk_baseline_fingerprint(&dst).map_err(|e| {
            format!("Optimistic concurrency check failed for `{ws_path}`: {e}")
        })?;
        let main_fp = match main_view.read_bytes(ws_path) {
            Some(b) => super::sha256_hex(b.as_ref()),
            None => MISSING_BASELINE_SENTINEL.to_string(),
        };
        let rel_label = ws_path
            .strip_prefix("code/")
            .unwrap_or(ws_path.as_str());

        let mut matched_recorded_baseline = false;
        for (bid, map) in &pick_baselines {
            let Some(expected_fp) = map.get(ws_path) else {
                continue;
            };
            if actual_fp == *expected_fp {
                matched_recorded_baseline = true;
            } else {
                // Only allow a diverged-`main` FullGraph 3-way `.pc` merge when THIS SPECIFIC
                // originating pick `bid`'s own fork-point LCA matches `expected_fp` AND disk
                // matches `main` (NEVER let an unrelated sibling pick's LCA excuse a stale pick!).
                let lca_matches = all_full_graph
                    && ws_path.starts_with("pc/")
                    && actual_fp == main_fp
                    && h.lca_beat(h.live_beat_id(), bid)
                        .filter(|lca| lca != h.live_beat_id() && lca != bid)
                        .and_then(|lca| h.project_beat(&lca))
                        .map(|lv| match lv.read_bytes(ws_path) {
                            Some(b) => super::sha256_hex(b.as_ref()),
                            None => MISSING_BASELINE_SENTINEL.to_string(),
                        })
                        .as_deref()
                        == Some(expected_fp.as_str());
                if !lca_matches {
                    return Err(format!(
                        "Optimistic concurrency conflict: `{rel_label}` changed on disk since beat `{bid}` started (expected {}, found {}). Pass allowDiskOverwrite: true to overwrite.",
                        short_hash_prefix(expected_fp),
                        short_hash_prefix(&actual_fp)
                    ));
                }
            }
        }

        // Check uncommitted / uningested disk edits relative to current `main` (allowing unloaded
        // host files whose disk state matches a recorded Take/beat baseline).
        let unloaded_host_with_matching_baseline =
            !ws_path.starts_with("pc/") && main_fp == MISSING_BASELINE_SENTINEL && matched_recorded_baseline;
        if actual_fp != main_fp && !unloaded_host_with_matching_baseline {
            return Err(format!(
                "Optimistic concurrency conflict: `{rel_label}` has uncommitted or newer edits on disk (expected {}, found {}). Pass allowDiskOverwrite: true to overwrite.",
                short_hash_prefix(&main_fp),
                short_hash_prefix(&actual_fp)
            ));
        }

        // For any element-scoped pick diverged from `main`, compare the fork-point LCA against
        // disk so scoped `history_apply` never overwrites a collaborator's newer element!
        for pick in picks {
            if matches!(pick.scope, CommitScope::FullGraph) {
                continue;
            }
            if let Some(lca) = h
                .lca_beat(h.live_beat_id(), &pick.beat_id)
                .filter(|lca| lca != h.live_beat_id() && lca != &pick.beat_id)
            {
                if let Some(lca_view) = h.project_beat(&lca) {
                    let lca_fp = match lca_view.read_bytes(ws_path) {
                        Some(b) => super::sha256_hex(b.as_ref()),
                        None => MISSING_BASELINE_SENTINEL.to_string(),
                    };
                    if actual_fp != lca_fp {
                        return Err(format!(
                            "Optimistic concurrency conflict: `{rel_label}` changed on `main`/disk since fork point `{lca}` (expected {}, found {}). Pass allowDiskOverwrite: true to overwrite.",
                            short_hash_prefix(&lca_fp),
                            short_hash_prefix(&actual_fp)
                        ));
                    }
                }
            }
        }
        verified_fps.insert(SessionStore::canonical_or_absolute(&dst), actual_fp);
    }
    Ok(verified_fps)
}

/// Safe UTF-8 char-boundary hash prefix (never panics on non-ASCII persisted baseline strings).
fn short_hash_prefix(raw: &str) -> String {
    raw.chars().take(12).collect()
}

/// Canonical list of rehydrated host-file pending deletions applicable to `picks` (FullGraph only).
fn pending_deletes_for_picks(
    s: &super::Session,
    ref_key: &str,
    picks: &[DraftPick],
) -> Vec<String> {
    if picks
        .iter()
        .all(|p| matches!(p.scope, CommitScope::FullGraph))
    {
        s.draft_pending_deletes
            .get(ref_key)
            .map(|set| set.iter().cloned().collect())
            .unwrap_or_default()
    } else {
        Vec::new()
    }
}

/// Canonical review identity hash for a Draft Take: equals the raw tree SHA-256 when there are
/// no out-of-graph rehydrated pending deletions, and folds sorted pending deletion paths in
/// identically across Prepare and Keep whenever pending deletions exist!
/// P1.14: Single canonical effective revision hash for any ref across manifest, source-map,
/// compile-pc, and `live_draft_updated` events (incorporates pending host deletions for non-`main`
/// refs so flight CSS, Vite HMR, overlay cache, and Live Bar always compare the exact same hash).
pub(super) fn effective_ref_revision_hash(
    s: &super::Session,
    ref_name: &str,
    raw_tree_sha: &str,
) -> String {
    if ref_name == MAIN_REF {
        return raw_tree_sha.to_string();
    }
    let pending_dels: Vec<String> = s
        .draft_pending_deletes
        .get(ref_name)
        .map(|set| set.iter().cloned().collect())
        .unwrap_or_default();
    compute_review_draft_hash(raw_tree_sha, &pending_dels)
}

pub(super) fn compute_review_draft_hash(tree_sha: &str, pending_deletes: &[String]) -> String {
    if pending_deletes.is_empty() {
        return tree_sha.to_string();
    }
    let mut material = format!("draft:{tree_sha}");
    for p in pending_deletes {
        material.push('\0');
        material.push_str("delete:");
        material.push_str(p);
    }
    super::sha256_hex(material.as_bytes())
}

/// Single canonical owner for reconciling `draft_pending_deletes` after ANY Take write/compose
/// (`live_draft_stage_files`, `history_commit_on_take`, `history_apply(take)`):
/// - Any write, patch, or Move destination clears a stale pending deletion for that normalized
///   path so a Take can NEVER simultaneously carry live content and an unresolved tombstone!
/// - P1-4: Any Delete (or Move source) of a non-`.pc` path that is NOT materialized in `main`
///   (`live_view`) yet exists on disk (or was tracked in `initial_host_disk_fps` /
///   `last_disk_flushed_non_pc`) records a pending tombstone so write-then-delete on a restarted
///   host deletion stays closed and NEVER silently drops the deletion!
pub(super) fn reconcile_take_pending_deletes_after_ops(
    s: &mut super::Session,
    ref_key: &str,
    ops: &[DocOp],
) {
    let mut to_remove: Vec<String> = Vec::new();
    let mut to_add: Vec<String> = Vec::new();
    let is_unmaterialized_disk_host_file = |s: &super::Session, norm: &str| -> bool {
        if norm.starts_with("pc/") || !is_publishable_non_pc_path(norm) {
            return false;
        }
        if s.workspace.history().live_view().effective_doc_ref(norm).is_some() {
            return false;
        }
        if s.last_disk_flushed_non_pc
            .get(norm)
            .is_some_and(|fp| fp != MISSING_BASELINE_SENTINEL)
        {
            return true;
        }
        if let Some(dst) = resolve_ws_path_on_disk(s, norm) {
            let canon = SessionStore::canonical_or_absolute(&dst);
            if dst.is_file()
                || s.initial_host_disk_fps
                    .get(&canon)
                    .is_some_and(|fp| fp != MISSING_BASELINE_SENTINEL)
            {
                return true;
            }
        }
        false
    };
    for op in ops {
        match op {
            DocOp::PutText { path, .. }
            | DocOp::PutBlob { path, .. }
            | DocOp::PatchText { path, .. } => {
                if let Ok(norm) = crate::workspace_store::normalize_doc_path(path) {
                    to_add.retain(|p| p != &norm);
                    to_remove.push(norm);
                }
            }
            DocOp::Move { from, to } => {
                if let Ok(norm_from) = crate::workspace_store::normalize_doc_path(from) {
                    if is_unmaterialized_disk_host_file(s, &norm_from) {
                        to_remove.retain(|p| p != &norm_from);
                        to_add.push(norm_from);
                    }
                }
                if let Ok(norm_to) = crate::workspace_store::normalize_doc_path(to) {
                    to_add.retain(|p| p != &norm_to);
                    to_remove.push(norm_to);
                }
            }
            DocOp::Delete { path } => {
                if let Ok(norm) = crate::workspace_store::normalize_doc_path(path) {
                    if is_unmaterialized_disk_host_file(s, &norm) {
                        to_remove.retain(|p| p != &norm);
                        to_add.push(norm);
                    }
                }
            }
        }
    }
    if !to_remove.is_empty() {
        if let Some(del_set) = s.draft_pending_deletes.get_mut(ref_key) {
            for p in &to_remove {
                del_set.remove(p);
            }
            if del_set.is_empty() {
                s.draft_pending_deletes.remove(ref_key);
            }
        }
    }
    if !to_add.is_empty() {
        let del_set = s
            .draft_pending_deletes
            .entry(ref_key.to_string())
            .or_default();
        for p in to_add {
            del_set.insert(p);
        }
    }
}

/// Verify that every disk-mapped path in `changed_paths` still matches what Dotwork last
/// persisted to disk (for `pc/*`, `expected_fps`; for publishable non-`.pc` paths,
/// `s.last_disk_flushed_non_pc` so memory-only edits like `write_code_file` never touch disk or
/// falsely block Undo, while post-Keep IDE edits STILL fail closed!).
/// Returns the exact canonical destination -> verified fingerprint map for checked publication!
pub(super) fn verify_disk_matches_snapshot_fps(
    s: &super::Session,
    changed_paths: &[String],
    expected_fps: &BTreeMap<String, String>,
) -> Result<BTreeMap<PathBuf, String>, String> {
    let mut verified_fps: BTreeMap<PathBuf, String> = BTreeMap::new();
    for ws_path in changed_paths {
        if !(ws_path.starts_with("pc/") || is_publishable_non_pc_path(ws_path)) {
            continue;
        }
        let Some(dst) = resolve_ws_path_on_disk_checked(s, ws_path)? else {
            continue;
        };
        let expected_fp = if ws_path.starts_with("pc/") {
            expected_fps
                .get(ws_path)
                .map(String::as_str)
                .unwrap_or(MISSING_BASELINE_SENTINEL)
        } else {
            // Only enforce disk-freshness (and disk persistence) for non-`.pc` paths Dotwork
            // actually flushed to disk!
            let Some(flushed_fp) = s.last_disk_flushed_non_pc.get(ws_path) else {
                continue;
            };
            flushed_fp.as_str()
        };
        let actual_fp = disk_baseline_fingerprint(&dst).map_err(|e| {
            format!("Optimistic concurrency check failed for `{ws_path}`: {e}")
        })?;
        if actual_fp != expected_fp {
            let rel_label = ws_path
                .strip_prefix("code/")
                .unwrap_or(ws_path.as_str());
            return Err(format!(
                "Optimistic concurrency conflict: `{rel_label}` has newer uningested edits on disk (expected {}, found {}). Save or revert disk changes first.",
                short_hash_prefix(expected_fp),
                short_hash_prefix(&actual_fp)
            ));
        }
        verified_fps.insert(SessionStore::canonical_or_absolute(&dst), actual_fp);
    }
    Ok(verified_fps)
}

/// Commit per-beat published disk images ONLY AFTER `flush_main_commit_to_disk` has succeeded:
/// - Always overwrites `prev_main_beat_id`'s entry with the exact `(dst, bytes)` observed
///   immediately before this publish (preserving both intervening IDE edits and
///   `allowDiskOverwrite` bytes!).
/// - Backfills ALL earlier beats on `main`'s undo stack that do not yet have an entry for
///   `ws_path` (recording the earlier beat's own tree bytes if loaded, OR `orig_opt` if unloaded!)
///   so direct `Restore` to `b0` works for both unloaded Vite files AND loaded `project.json` files!
/// - Records `new_main_beat_id`'s exact post-publish `(dst, Some(bytes)|None)`, inheriting prior
///   published non-`.pc` entries for untouched paths so intentional deletions stay deleted on
///   Redo/Restore and never resurrect V1 or drift destinations.
pub(super) fn commit_post_publish_disk_images(
    s: &mut super::Session,
    prev_main_beat_id: &str,
    new_main_beat_id: &str,
    prev_disk_images: BTreeMap<String, (PathBuf, Option<Vec<u8>>)>,
    written_non_pc: &[(String, PathBuf, Option<Vec<u8>>)],
) {
    if prev_disk_images.is_empty() && written_non_pc.is_empty() {
        return;
    }
    let stack: Vec<String> = s.workspace.history().undo_stack().to_vec();
    let prev_pos = stack.iter().rposition(|id| id == prev_main_beat_id);

    // M35 (`P1-03`): Step 1 — Materialize `prev_main_beat_id`'s direct memory-only non-`.pc`
    // edits as `MemoryOnly` BEFORE seeding inherited `carried` images or `prev_disk_images`, so
    // an adjacent Keep NEVER overwrites a memory-only checkpoint's nonpublication status!
    let prev_direct_non_pc: Vec<String> = s
        .workspace
        .history()
        .get_beat(prev_main_beat_id)
        .map(|beat| {
            beat.ops
                .iter()
                .flat_map(|op| op.touched_paths())
                .filter(|p| !p.starts_with("pc/"))
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default();
    if !prev_direct_non_pc.is_empty() {
        let prev_entry = s
            .beat_host_disk_images
            .entry(prev_main_beat_id.to_string())
            .or_default();
        for ws_path in prev_direct_non_pc {
            prev_entry
                .entry(ws_path)
                .or_insert(super::HostDiskProvenance::MemoryOnly);
        }
    }

    // Seed `prev_main_beat_id` with any already-published non-`.pc` entries from the nearest
    // earlier beat on the undo stack (in case an intervening `.pc`-only beat sat between Keeps).
    if let Some(p_pos) = prev_pos {
        let mut carried: BTreeMap<String, super::HostDiskProvenance> = BTreeMap::new();
        for earlier_id in stack[..p_pos].iter().rev() {
            if let Some(m) = s.beat_host_disk_images.get(earlier_id) {
                for (k, v) in m {
                    if !matches!(v, super::HostDiskProvenance::MemoryOnly) {
                        carried.entry(k.clone()).or_insert_with(|| v.clone());
                    }
                }
            }
        }
        let prev_entry = s
            .beat_host_disk_images
            .entry(prev_main_beat_id.to_string())
            .or_default();
        for (k, v) in carried {
            prev_entry.entry(k).or_insert(v);
        }
    }

    let make_prov = |dst: &PathBuf, bytes_opt: Option<std::sync::Arc<[u8]>>| -> super::HostDiskProvenance {
        match bytes_opt {
            Some(bytes) => super::HostDiskProvenance::Published {
                dst: dst.clone(),
                bytes,
            },
            None => super::HostDiskProvenance::PublishedDeleted { dst: dst.clone() },
        }
    };

    for (ws_path, (dst, orig_opt)) in &prev_disk_images {
        let orig_arc: Option<std::sync::Arc<[u8]>> =
            orig_opt.as_ref().map(|v| std::sync::Arc::from(v.as_slice()));
        let orig_prov = make_prov(dst, orig_arc);
        let prev_is_mem_only = s
            .beat_host_disk_images
            .get(prev_main_beat_id)
            .and_then(|m| m.get(ws_path))
            .is_some_and(|p| matches!(p, super::HostDiskProvenance::MemoryOnly));
        if !prev_is_mem_only {
            s.beat_host_disk_images
                .entry(prev_main_beat_id.to_string())
                .or_default()
                .insert(ws_path.clone(), orig_prov.clone());
        }
        if let Some(p_pos) = prev_pos {
            for earlier_id in &stack[..p_pos] {
                let already = s
                    .beat_host_disk_images
                    .get(earlier_id)
                    .is_some_and(|m| m.contains_key(ws_path));
                if !already {
                    // M35 (`P1-03`): Explicitly stamp `MemoryOnly` on beats that directly mutated
                    // `ws_path` in memory (`write_code_file`) without publishing to disk so
                    // navigation sync and compaction preserve their nonpublication status!
                    let is_memory_only_edit = s
                        .workspace
                        .history()
                        .get_beat(earlier_id)
                        .is_some_and(|beat| {
                            beat.ops
                                .iter()
                                .any(|op| op.touched_paths().iter().any(|p| *p == ws_path))
                        });
                    if is_memory_only_edit {
                        s.beat_host_disk_images
                            .entry(earlier_id.clone())
                            .or_default()
                            .insert(ws_path.clone(), super::HostDiskProvenance::MemoryOnly);
                        continue;
                    }
                    // For all non-memory-only earlier beats (including `b0` loaded from disk and
                    // intervening `.pc`-only beats), disk held `orig_prov` prior to this publish!
                    s.beat_host_disk_images
                        .entry(earlier_id.clone())
                        .or_default()
                        .insert(ws_path.clone(), orig_prov.clone());
                }
            }
        }
    }

    let mut new_map = s
        .beat_host_disk_images
        .get(prev_main_beat_id)
        .cloned()
        .unwrap_or_default();
    for (ws_path, dst, new_opt) in written_non_pc {
        let new_arc: Option<std::sync::Arc<[u8]>> =
            new_opt.as_ref().map(|v| std::sync::Arc::from(v.as_slice()));
        new_map.insert(ws_path.clone(), make_prov(&dst, new_arc));
    }
    if !new_map.is_empty() {
        s.beat_host_disk_images
            .insert(new_main_beat_id.to_string(), new_map);
    }
}

/// Build `DiskBatchOp::Write` / `DiskBatchOp::Remove` operations for any existing (or recently
/// deleted-by-Dotwork) paired `.pc.tsx` / `.pc.css` companions of `written_pc` and `removed_pc`
/// so Keep, `history_apply(main)`, AND Undo/Redo/Restore regenerate, restore, or remove companions
/// atomically inside the SAME journaled disk batch as the `.pc` source files, failing closed on
/// compilation errors!
///
/// - P1-2: Compiles companions from a **prospective `TreeView`** overlaid with `written_pc` and
///   `removed_pc` so callers flushing BEFORE `s.workspace.commit` (such as S1 3-way disk merges)
///   NEVER regenerate stale companions from the pre-merge workspace!
/// - P0-3: Returns `companion_expected_fps` populated from `s.tracked_companion_disk_fps`
///   (defaulting to `__MISSING__` for untracked companions) so every companion op carries a strict
///   optimistic-concurrency expectation into `apply_disk_batch_atomic_two_phase`!
pub(super) fn prepare_companion_disk_ops(
    s: &super::Session,
    written_pc: &[(String, String)],
    removed_pc: &[String],
    pre_existing_companions: Option<&BTreeSet<PathBuf>>,
    allowed_roots: &[PathBuf],
    pre_mutation_tree_sha: &str,
) -> Result<
    (
        Vec<super::DiskBatchOp>,
        Vec<(String, String)>,
        Vec<(String, String)>,
        BTreeMap<PathBuf, String>,
    ),
    String,
> {
    let mut ops = Vec::new();
    let mut removed_companions: Vec<(String, String)> = Vec::new();
    let mut restored_companions: Vec<(String, String)> = Vec::new();
    let mut companion_expected_fps: BTreeMap<PathBuf, String> = BTreeMap::new();
    if (written_pc.is_empty() && removed_pc.is_empty()) || s.is_archive_session() {
        return Ok((ops, removed_companions, restored_companions, companion_expected_fps));
    }
    let Some(pc_base) = s.pc_disk_base_dir() else {
        return Ok((ops, removed_companions, restored_companions, companion_expected_fps));
    };
    let allowed_ok = |canon: &Path| {
        allowed_roots.is_empty()
            || allowed_roots
                .iter()
                .any(|r| canon.starts_with(&SessionStore::canonical_or_absolute(r)))
    };
    // Build prospective view containing the exact `.pc` sources being written/removed in this batch!
    // P1.4: Project immutable `pre_mutation_tree_sha` (captured BEFORE `apply_prepared_commit` /
    // `workspace.commit` / `undo`) so unscanned companion fallback compiles the TRUE pre-mutation
    // `.pc` source even when `record_history = false` updates a beat's `tree_sha256` in place!
    let pre_mutation_view = s.workspace.history().project_tree(pre_mutation_tree_sha);
    let mut prospective_view = s.workspace.history().live_view();
    for (rel, text) in written_pc {
        prospective_view = prospective_view.with_text_overlay(&format!("pc/{rel}"), text)?;
    }
    for rel in removed_pc {
        prospective_view = prospective_view.with_delete_overlay(&format!("pc/{rel}"))?;
    }
    // P1.14 + P1.2: For companions outside the startup scan cap, verify whether the on-disk
    // companion matches the exact compiled output of `pre_mutation_view` (proving it is an
    // unmodified generated companion); hand-edited companions still fail closed!
    let expected_companion_fp = |rel: &str, ext: &str, abs: &Path, canon: &Path| -> String {
        if let Some(tracked) = s.tracked_companion_disk_fps.get(canon) {
            return tracked.clone();
        }
        if abs.is_file() {
            if let Some(ref pre_view) = pre_mutation_view {
                if let Ok(disk_bytes) = std::fs::read(abs) {
                    if let Ok(pre_compiled) = compile_pc_from_view(
                        pre_view,
                        rel,
                        None,
                        false,
                        None,
                        &s.project_fonts,
                        &s.project_global_styles,
                    ) {
                        if let Some(expected_str) = pre_compiled.get(ext).and_then(Value::as_str) {
                            if disk_bytes == expected_str.as_bytes() {
                                return super::sha256_hex(&disk_bytes);
                            }
                        }
                    }
                }
            }
        }
        MISSING_BASELINE_SENTINEL.to_string()
    };
    for (rel, _) in written_pc {
        let pc_abs = pc_base.join(rel);
        let tsx_abs = PathBuf::from(format!("{}.tsx", pc_abs.display()));
        let css_abs = PathBuf::from(format!("{}.css", pc_abs.display()));
        let canon_tsx = SessionStore::canonical_or_absolute(&tsx_abs);
        let canon_css = SessionStore::canonical_or_absolute(&css_abs);
        let was_removed_tsx = s
            .removed_pc_companions
            .get(rel)
            .is_some_and(|exts| exts.contains("tsx"));
        let was_removed_css = s
            .removed_pc_companions
            .get(rel)
            .is_some_and(|exts| exts.contains("css"));
        let regen_tsx = allowed_ok(&canon_tsx)
            && pre_existing_companions
                .map(|set| set.contains(&canon_tsx) || was_removed_tsx)
                .unwrap_or_else(|| tsx_abs.is_file() || was_removed_tsx);
        let regen_css = allowed_ok(&canon_css)
            && pre_existing_companions
                .map(|set| set.contains(&canon_css) || was_removed_css)
                .unwrap_or_else(|| css_abs.is_file() || was_removed_css);
        if !(regen_tsx || regen_css) {
            continue;
        }
        let compiled = compile_pc_from_view(
            &prospective_view,
            rel,
            None,
            false,
            None,
            &s.project_fonts,
            &s.project_global_styles,
        )
        .map_err(|err| format!("Failed to regenerate compiled companion for `{rel}`: {err}"))?;
        if regen_tsx {
            let tsx = compiled
                .get("tsx")
                .and_then(Value::as_str)
                .ok_or_else(|| format!("Compiled output for `{rel}` missing `tsx` payload."))?;
            companion_expected_fps.insert(
                canon_tsx.clone(),
                expected_companion_fp(rel, "tsx", &tsx_abs, &canon_tsx),
            );
            ops.push(super::DiskBatchOp::Write {
                dst: tsx_abs,
                bytes: tsx.as_bytes().to_vec(),
            });
            if was_removed_tsx {
                restored_companions.push((rel.clone(), "tsx".to_string()));
            }
        }
        if regen_css {
            let css = compiled
                .get("css")
                .and_then(Value::as_str)
                .ok_or_else(|| format!("Compiled output for `{rel}` missing `css` payload."))?;
            companion_expected_fps.insert(
                canon_css.clone(),
                expected_companion_fp(rel, "css", &css_abs, &canon_css),
            );
            ops.push(super::DiskBatchOp::Write {
                dst: css_abs,
                bytes: css.as_bytes().to_vec(),
            });
            if was_removed_css {
                restored_companions.push((rel.clone(), "css".to_string()));
            }
        }
    }
    for rel in removed_pc {
        let pc_abs = pc_base.join(rel);
        for ext in ["tsx", "css"] {
            let comp_abs = PathBuf::from(format!("{}.{ext}", pc_abs.display()));
            let canon_comp = SessionStore::canonical_or_absolute(&comp_abs);
            let exists_on_disk = match std::fs::symlink_metadata(&comp_abs) {
                Ok(m) if m.is_file() => true,
                Ok(_) => {
                    return Err(format!(
                        "Refusing to remove non-regular companion path: {}",
                        comp_abs.display()
                    ));
                }
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => false,
                Err(e) => {
                    return Err(format!(
                        "Failed to inspect companion {} before removal: {e}",
                        comp_abs.display()
                    ));
                }
            };
            let should_remove = allowed_ok(&canon_comp)
                && pre_existing_companions
                    .map(|set| set.contains(&canon_comp))
                    .unwrap_or(exists_on_disk);
            if should_remove && exists_on_disk {
                companion_expected_fps.insert(
                    canon_comp.clone(),
                    expected_companion_fp(rel, ext, &comp_abs, &canon_comp),
                );
                ops.push(super::DiskBatchOp::Remove { dst: comp_abs });
                removed_companions.push((rel.clone(), ext.to_string()));
            }
        }
    }
    Ok((ops, removed_companions, restored_companions, companion_expected_fps))
}

/// Record per-Take first-touch baseline fingerprints (`Missing` or `sha256`) for any workspace
/// paths touched by either Live Bar staging (`live_draft_stage_files`) or generic history Take
/// commits (`history_commit_on_take`):
/// - When `ref_key` already exists and has diverged from `main` via an earlier LCA, `.pc` (and
///   fallback non-`.pc`) first-touch baselines anchor on the Take's **fork-point LCA** rather
///   than newer `main`, so scoped grafts cannot bypass a collaborator's newer edit on `main`!
/// - When `ref_key` is brand-new or still at `main`, `.pc` anchors on `main_view` and non-`.pc`
///   prefers `expected_disk_fps` -> live disk fingerprint.
pub(super) fn record_take_first_touch_baselines(
    s: &mut super::Session,
    ref_key: &str,
    touched_paths: &[String],
    expected_disk_fps: Option<&BTreeMap<String, String>>,
) -> Result<(), String> {
    let mut disk_fps: Vec<(String, String)> = Vec::new();
    {
        let h = s.workspace.history();
        let main_view = h.live_view();
        let lca_view = h
            .resolve_ref(ref_key)
            .and_then(|draft_beat| {
                h.lca_beat(h.live_beat_id(), draft_beat)
                    .filter(|lca| lca != h.live_beat_id())
            })
            .and_then(|lca| h.project_beat(&lca));
        for ws_path in touched_paths {
            let already = s
                .draft_disk_baselines
                .get(ref_key)
                .is_some_and(|m| m.contains_key(ws_path));
            if already {
                continue;
            }
            if ws_path.starts_with("pc/") {
                let anchor_view = lca_view.as_ref().unwrap_or(&main_view);
                let fp = match anchor_view.read_bytes(ws_path) {
                    Some(b) => super::sha256_hex(b.as_ref()),
                    None => MISSING_BASELINE_SENTINEL.to_string(),
                };
                disk_fps.push((ws_path.clone(), fp));
            } else if let Some(orig_fp) = expected_disk_fps.and_then(|m| m.get(ws_path)) {
                disk_fps.push((ws_path.clone(), orig_fp.clone()));
            } else if let Some(ref lv) = lca_view {
                let fp = match lv.read_bytes_strict(ws_path)? {
                    Some(b) => super::sha256_hex(b.as_ref()),
                    None => MISSING_BASELINE_SENTINEL.to_string(),
                };
                disk_fps.push((ws_path.clone(), fp));
            } else if let Some(last_fp) = s.last_disk_flushed_non_pc.get(ws_path) {
                disk_fps.push((ws_path.clone(), last_fp.clone()));
            } else if let Some(dst) = resolve_ws_path_on_disk_checked(s, ws_path)? {
                // P0.5 + P1-3 + P2.1: Anchor on the session-open disk fingerprint
                // (`initial_host_disk_fps`) and distinguish known-missing paths from specifically
                // unscanned files/directories or budget-truncated scans!
                let canon = SessionStore::canonical_or_absolute(&dst);
                let path_unscanned = s.initial_host_unscanned_files.contains(&canon)
                    || s.initial_host_unscanned_dirs
                        .iter()
                        .any(|d| canon == *d || canon.starts_with(d))
                    || !s.initial_host_scan_complete;
                if let Some(open_fp) = s.initial_host_disk_fps.get(&canon) {
                    disk_fps.push((ws_path.clone(), open_fp.clone()));
                } else if !path_unscanned {
                    disk_fps.push((ws_path.clone(), MISSING_BASELINE_SENTINEL.to_string()));
                } else if dst.exists() {
                    return Err(format!(
                        "Cannot establish first-touch baseline for `{ws_path}` without explicit `expectedDiskFps`: file was outside startup scan coverage."
                    ));
                } else {
                    disk_fps.push((ws_path.clone(), MISSING_BASELINE_SENTINEL.to_string()));
                }
            }
        }
    }
    if !disk_fps.is_empty() {
        let entry = s.draft_disk_baselines.entry(ref_key.to_string()).or_default();
        for (ws_path, fp) in disk_fps {
            entry.entry(ws_path).or_insert(fp);
        }
    }
    Ok(())
}

/// Expose checked workspace-to-disk path resolution to sibling session modules (Undo/Redo/Restore).
/// Single canonical pre-validation planner shared by Keep AND `history_apply(main)`:
/// enforces `is_publishable_non_pc_path`, root containment, allowed roots, duplicate canonical
/// disk target collisions across logical keys, AND prospective `.pc.tsx`/`.pc.css` companion
/// collisions BEFORE `apply_prepared_commit` mutates `main`!
pub(super) fn prevalidate_main_disk_destinations(
    s: &super::Session,
    changed_paths: &[String],
    allowed_roots: &[PathBuf],
    check_companions: bool,
) -> Result<(BTreeMap<String, PathBuf>, BTreeSet<PathBuf>), String> {
    let mut validated_non_pc_dsts: BTreeMap<String, PathBuf> = BTreeMap::new();
    let mut seen_disk_dsts: BTreeMap<PathBuf, String> = BTreeMap::new();
    let mut pre_existing_companions: BTreeSet<PathBuf> = BTreeSet::new();
    let mut prospective_companions: BTreeMap<PathBuf, String> = BTreeMap::new();
    if let Some(_pc_base) = s.pc_disk_base_dir() {
        for ws_path in changed_paths {
            if let Some(rel) = ws_path.strip_prefix("pc/") {
                // M28 (`P1-03`): Route every `.pc` publication path through the single canonical
                // disk admission gate (`.pc` extension, traversal, `paperclip.dirs`, `allowed_roots`).
                let Some(canon_dst) = s.validate_pc_disk_admission(rel, allowed_roots)? else {
                    continue;
                };
                if let Some(prev) = seen_disk_dsts.insert(canon_dst.clone(), ws_path.clone()) {
                    return Err(format!(
                        "Duplicate disk destination `{}` mapped from both `{prev}` and `{ws_path}`.",
                        canon_dst.display()
                    ));
                }
                if check_companions {
                    for ext in ["tsx", "css"] {
                        let comp = PathBuf::from(format!("{}.{ext}", canon_dst.display()));
                        let canon_comp = SessionStore::canonical_or_absolute(&comp);
                        let was_removed = s
                            .removed_pc_companions
                            .get(rel)
                            .is_some_and(|exts| exts.contains(ext));
                        if comp.is_file() || was_removed {
                            pre_existing_companions.insert(canon_comp.clone());
                        }
                        prospective_companions.insert(canon_comp, ws_path.clone());
                    }
                }
            }
        }
    }
    if let Some(ref root) = s.project_root {
        let canon_root = SessionStore::canonical_or_absolute(root);
        for ws_path in changed_paths {
            if ws_path.starts_with("pc/") {
                continue;
            }
            if !is_publishable_non_pc_path(ws_path) {
                return Err(format!(
                    "Refusing to persist non-publishable workspace path `{ws_path}` to disk."
                ));
            }
            let Some(dst) = resolve_ws_path_on_disk_checked(s, ws_path)? else {
                return Err(format!(
                    "Refusing to persist unmapped non-.pc path `{ws_path}`."
                ));
            };
            let canon_dst = SessionStore::canonical_or_absolute(&dst);
            // C6 (`P1-01`): Enforce symlink- and traversal-safe host destination checks through
            // `dotwork-workspace-store`'s canonical `resolve_safe_host_path` gate when inside `root`.
            if let Ok(rel_in_root) = dst.strip_prefix(root).or_else(|_| canon_dst.strip_prefix(&canon_root)) {
                let rel_str = rel_in_root.to_string_lossy().replace('\\', "/");
                if !rel_str.is_empty() {
                    if let Err(err) = dotwork_workspace_store::resolve_safe_host_path(&canon_root, &rel_str) {
                        return Err(format!(
                            "Refusing unsafe host destination for `{ws_path}`: {err}"
                        ));
                    }
                }
            }
            let inside_root = canon_dst.starts_with(&canon_root)
                || (ws_path.starts_with("engines/")
                    && s.engines_root_dir.as_ref().is_some_and(|er| {
                        canon_dst.starts_with(&SessionStore::canonical_or_absolute(er))
                    }));
            let allowed = inside_root
                && (allowed_roots.is_empty()
                    || allowed_roots
                        .iter()
                        .any(|r| canon_dst.starts_with(&SessionStore::canonical_or_absolute(r))));
            if !allowed {
                return Err(format!(
                    "Refusing to persist `{ws_path}` outside project/allowed roots."
                ));
            }
            if let Some(prev) = seen_disk_dsts.insert(canon_dst.clone(), ws_path.clone()) {
                return Err(format!(
                    "Duplicate disk destination `{}` mapped from both `{prev}` and `{ws_path}`.",
                    canon_dst.display()
                ));
            }
            if let Some(pc_owner) = prospective_companions.get(&canon_dst) {
                return Err(format!(
                    "Duplicate disk destination `{}`: `{ws_path}` collides with regenerated compiled companion of `{pc_owner}`.",
                    canon_dst.display()
                ));
            }
            validated_non_pc_dsts.insert(ws_path.clone(), dst);
        }
    }
    Ok((validated_non_pc_dsts, pre_existing_companions))
}

pub(super) struct PreparedMainDiskCommit {
    pub written_pc: Vec<(String, String)>,
    pub removed_pc: Vec<String>,
    pub persisted_pc_written: Vec<(String, String)>,
    pub persisted_pc_removed: Vec<String>,
    pub persisted_pc_paths: Vec<String>,
    pub non_pc_writes: Vec<(String, PathBuf, Option<Vec<u8>>)>,
    pub batch_ops: Vec<super::DiskBatchOp>,
    pub removed_companions: Vec<(String, String)>,
    pub restored_companions: Vec<(String, String)>,
    pub flushed_project_manifest: Option<(crate::dotproj::DotprojManifest, String)>,
}

impl PreparedMainDiskCommit {
    pub(super) fn commit_session_trackers(
        self,
        s: &mut super::Session,
    ) -> (
        Vec<(String, String)>,
        Vec<String>,
        Vec<String>,
        Vec<(String, PathBuf, Option<Vec<u8>>)>,
    ) {
        s.record_persisted_companion_fps(&self.batch_ops);
        for (rel, ext) in self.removed_companions {
            s.removed_pc_companions.entry(rel).or_default().insert(ext);
        }
        for (rel, ext) in self.restored_companions {
            if let Some(set) = s.removed_pc_companions.get_mut(&rel) {
                set.remove(&ext);
                if set.is_empty() {
                    s.removed_pc_companions.remove(&rel);
                }
            }
        }
        s.record_persisted_pc_flush(&self.persisted_pc_written, &self.persisted_pc_removed);
        // M32 (`P1-08`): Advance watcher `.pc` baselines & durable probe paths on internal publish!
        if !s.is_archive_session() {
            for (rel, _) in &self.persisted_pc_written {
                s.watched_disk_pc_rels.insert(rel.clone());
                s.admitted_deep_disk_pc_rels.insert(rel.clone());
            }
            for rel in &self.persisted_pc_removed {
                s.watched_disk_pc_rels.remove(rel);
            }
        }
        let mut disk_written_paths = Vec::new();
        for rel in &self.persisted_pc_paths {
            disk_written_paths.push(format!("pc/{rel}"));
        }
        let mut written_non_pc_images = Vec::with_capacity(self.non_pc_writes.len());
        for (ws_path, dst, maybe_bytes) in self.non_pc_writes {
            let fp = match maybe_bytes {
                Some(ref bytes) => super::sha256_hex(bytes),
                None => MISSING_BASELINE_SENTINEL.to_string(),
            };
            s.last_disk_flushed_non_pc
                .insert(ws_path.clone(), fp.clone());
            s.initial_host_disk_fps
                .insert(SessionStore::canonical_or_absolute(&dst), fp.clone());
            // M32 (`P1-08`): Advance watcher code/engine baselines & durable probe paths on
            // internal disk publication so a subsequent unpublished Studio edit before the next
            // watcher poll is never overwritten!
            if !s.is_archive_session()
                && (ws_path.starts_with("code/") || ws_path.starts_with("engines/"))
            {
                if maybe_bytes.is_some() {
                    s.watched_disk_code_fps.insert(ws_path.clone(), fp);
                    s.admitted_deep_disk_code_paths.insert(ws_path.clone());
                } else {
                    s.watched_disk_code_fps.remove(&ws_path);
                }
            }
            disk_written_paths.push(ws_path.clone());
            written_non_pc_images.push((ws_path, dst, maybe_bytes));
        }
        if let Some(updated_manifest) = self.flushed_project_manifest {
            s.observed_project_manifest = Some(updated_manifest);
            s.restore_session_meta_from_workspace();
        }
        (
            self.written_pc,
            self.removed_pc,
            disk_written_paths,
            written_non_pc_images,
        )
    }
}

/// M26 (`P0-5`, `P0-6`): Single shared helper computing residual Take metadata after a scoped
/// Keep (used by BOTH mutating and no-op scoped Keep paths so metadata-only residuals are never
/// dropped and unrelated `main` edits are never reverted!).
fn compute_residual_take_meta(
    pre_keep_lca_meta: Option<&crate::workspace_store::ProjectMetaState>,
    pre_keep_draft_meta: Option<&crate::workspace_store::ProjectMetaState>,
    new_main_meta: &crate::workspace_store::ProjectMetaState,
    ref_key: &str,
) -> Option<crate::workspace_store::ProjectMetaState> {
    match (pre_keep_lca_meta, pre_keep_draft_meta) {
        (Some(lca_m), Some(draft_m)) if lca_m != draft_m => {
            let candidate =
                crate::history_engine::compose::three_way_merge_project_meta_preserving_take_conflicts(
                    lca_m,
                    new_main_meta,
                    draft_m,
                    ref_key,
                    MAIN_REF,
                );
            if &candidate != new_main_meta {
                Some(candidate)
            } else {
                None
            }
        }
        _ => None,
    }
}

/// M27 (`P0-3`, `P1-11`): Convert a `DotprojManifest` into its comparable `ProjectMetaState`
/// projection so manifest publication applies ONLY the transaction's authored metadata delta
/// against the observed manifest baseline (3-way merging with concurrent disk changes and
/// supporting explicit field/collection clearing!).
pub(super) fn manifest_to_meta_projection(
    m: &crate::dotproj::DotprojManifest,
) -> crate::workspace_store::ProjectMetaState {
    crate::workspace_store::ProjectMetaState {
        engine: m.engine.clone(),
        render_module_id: m.render_module_id.clone(),
        active_design_id: m.active_design_id.clone().unwrap_or_default(),
        pc_entries: m.pc_entries.clone(),
        design_states: m.design_states.clone(),
        last_style_id: None,
        design_membership: Default::default(),
    }
}

/// M26 (`P0-8`) + M27 (`P0-1`, `P0-3`, `P1-11`): For directory `.dotproj` projects (`project.json`
/// present), prepare ONE atomic `DiskBatchOp::Write` updating `project.json` (paired with its
/// verified prior disk fingerprint and resulting manifest snapshot) ONLY when `pre_meta != post_meta`:
/// - Zero authored metadata delta (`pre_meta == post_meta`) -> returns `Ok(None)` immediately so
///   unrelated document commits NEVER touch `project.json` or revert another session's metadata!
/// - When disk `project.json` changed since `s.observed_project_manifest`, runs a strict 3-way
///   merge against the observed baseline and fails closed on overlapping metadata conflicts!
/// - Applies explicit clearing (`None`, empty `pc_entries`, removed `design_states`) faithfully.
/// M32 (`P1-05`): Planned project manifest synchronization separating whether a disk write is
/// needed (`disk_op`) from whether in-memory `observed_project_manifest` & `workspace.meta` must
/// synchronize (e.g. when 3-way merge yields a result already identical to disk!).
pub(super) struct PlannedProjectManifestMeta {
    pub disk_op: Option<(super::DiskBatchOp, PathBuf, String)>,
    pub next_manifest: crate::dotproj::DotprojManifest,
    pub next_fp: String,
}

pub(super) fn prepare_project_json_meta_disk_op(
    s: &super::Session,
    pre_meta: &crate::workspace_store::ProjectMetaState,
    post_meta: &crate::workspace_store::ProjectMetaState,
    allowed_roots: &[PathBuf],
) -> Result<Option<PlannedProjectManifestMeta>, String> {
    prepare_project_json_meta_disk_op_with_mode(s, pre_meta, post_meta, allowed_roots, false)
}

/// M34 (`P0-01`): Mode-aware `project.json` 3-way metadata planner. When `is_navigation == true`
/// (global Undo / Redo / Restore), BOTH fingerprint branches apply the authored historical
/// navigation delta (`pre_meta -> post_meta`) against live `disk_meta`, preserving disjoint peer
/// edits from any number of cooperating sessions even if another session edited `project.json`
/// between Undo and Redo!
pub(super) fn prepare_project_json_meta_disk_op_with_mode(
    s: &super::Session,
    pre_meta: &crate::workspace_store::ProjectMetaState,
    post_meta: &crate::workspace_store::ProjectMetaState,
    allowed_roots: &[PathBuf],
    is_navigation: bool,
) -> Result<Option<PlannedProjectManifestMeta>, String> {
    if s.is_archive_session() {
        return Ok(None);
    }
    let Some(sp) = s.source_path.as_deref() else {
        return Ok(None);
    };
    if !sp.is_dir() {
        return Ok(None);
    }
    // Strip `last_style_id` (not stored in `project.json`) before checking disk manifest state so
    // non-manifest metadata changes stay no-ops while any real manifest change fails closed if
    // a previously observed `project.json` disappeared or became non-regular (`P0-02`)!
    let mut pre_proj = pre_meta.clone();
    pre_proj.last_style_id = None;
    let mut post_proj = post_meta.clone();
    post_proj.last_style_id = None;
    if pre_proj == post_proj {
        // M35: On document-only navigation (`is_navigation == true`), `project.json` on disk needs
        // no write, BUT if a cooperating session updated `project.json` on disk (so disk differs
        // from the navigated checkpoint's old `meta_after`), return a read-only projection plan
        // (`disk_op: None`) so the live workspace retains the effective merged manifest projection!
        if is_navigation {
            let manifest_path = sp.join("project.json");
            if let Ok(meta) = std::fs::symlink_metadata(&manifest_path) {
                if !meta.file_type().is_symlink() && meta.file_type().is_file() {
                    let canon_manifest = SessionStore::canonical_or_absolute(&manifest_path);
                    let in_roots = allowed_roots.is_empty()
                        || allowed_roots
                            .iter()
                            .any(|r| canon_manifest.starts_with(&SessionStore::canonical_or_absolute(r)));
                    if in_roots {
                        if let Ok(existing_bytes) = std::fs::read(&manifest_path) {
                            let existing_fp = super::sha256_hex(&existing_bytes);
                            if let Ok(existing_manifest) =
                                serde_json::from_slice::<crate::dotproj::DotprojManifest>(&existing_bytes)
                            {
                                let mut disk_proj = manifest_to_meta_projection(&existing_manifest);
                                disk_proj.last_style_id = None;
                                let mut live_proj = s.workspace.meta().clone();
                                live_proj.last_style_id = None;
                                // M35 (`P1-01`): 3-way merge `(lca = obs_proj, head = pre_proj, take = disk_proj)`
                                // so BOTH (a) already-synced peer changes on `pre_proj` carry across
                                // doc-only navigation AND (b) locally induced metadata absent from
                                // `project.json` is NEVER overwritten by an older manifest!
                                if let Some((ref obs_manifest, _)) = s.observed_project_manifest {
                                    let mut obs_proj = manifest_to_meta_projection(obs_manifest);
                                    obs_proj.last_style_id = None;
                                    let (merged_live, _) =
                                        crate::history_engine::compose::three_way_merge_project_meta(
                                            &obs_proj,
                                            &pre_proj,
                                            &disk_proj,
                                            "disk-meta",
                                            "observed-manifest",
                                        );
                                    if merged_live != live_proj {
                                        let mut merged_manifest = existing_manifest.clone();
                                        merged_manifest.engine = merged_live.engine;
                                        merged_manifest.render_module_id =
                                            merged_live.render_module_id;
                                        merged_manifest.active_design_id =
                                            if merged_live.active_design_id.is_empty() {
                                                None
                                            } else {
                                                Some(merged_live.active_design_id)
                                            };
                                        merged_manifest.pc_entries = merged_live.pc_entries;
                                        merged_manifest.design_states = merged_live.design_states;
                                        return Ok(Some(PlannedProjectManifestMeta {
                                            disk_op: None,
                                            next_manifest: merged_manifest,
                                            next_fp: existing_fp,
                                        }));
                                    }
                                } else if disk_proj != live_proj {
                                    return Ok(Some(PlannedProjectManifestMeta {
                                        disk_op: None,
                                        next_manifest: existing_manifest,
                                        next_fp: existing_fp,
                                    }));
                                }
                            }
                        }
                    }
                }
            }
        }
        return Ok(None);
    }

    let manifest_path = sp.join("project.json");
    match std::fs::symlink_metadata(&manifest_path) {
        Ok(meta) => {
            if meta.file_type().is_symlink() {
                return Err(format!(
                    "Refusing to write project manifest through symlink {}.",
                    manifest_path.display()
                ));
            }
            if !meta.file_type().is_file() {
                return Err(format!(
                    "Project manifest {} is not a regular file; refusing to publish metadata changes.",
                    manifest_path.display()
                ));
            }
        }
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
            if s.observed_project_manifest.is_some() {
                return Err(format!(
                    "Project manifest {} is missing on disk after being observed at session open; refusing to retire Take without persisting project metadata.",
                    manifest_path.display()
                ));
            }
            return Ok(None);
        }
        Err(err) => {
            return Err(format!(
                "Failed to inspect project manifest {}: {err}",
                manifest_path.display()
            ));
        }
    }
    let canon_manifest = SessionStore::canonical_or_absolute(&manifest_path);
    if !allowed_roots.is_empty()
        && !allowed_roots
            .iter()
            .any(|r| canon_manifest.starts_with(&SessionStore::canonical_or_absolute(r)))
    {
        return Err(format!(
            "Project manifest {} is outside allowed workspace roots.",
            manifest_path.display()
        ));
    }
    let existing_bytes = std::fs::read(&manifest_path)
        .map_err(|e| format!("Failed to read {}: {e}", manifest_path.display()))?;
    let existing_fp = super::sha256_hex(&existing_bytes);
    let existing_manifest: crate::dotproj::DotprojManifest = serde_json::from_slice(&existing_bytes)
        .map_err(|e| format!("Invalid project.json {}: {e}", manifest_path.display()))?;
    let disk_meta = manifest_to_meta_projection(&existing_manifest);

    // M27 (`P0-3`) + M31 (`P0-05`) + M34 (`P0-01`): Never discard 3-way metadata merge conflicts
    // in ANY branch! For global Undo/Redo/Restore (`is_navigation == true`), ALWAYS merge the
    // exact authored historical delta (`pre_proj -> post_proj`) onto `disk_meta` regardless of
    // whether `observed_project_manifest` drifted, so intervening peer edits are NEVER reverted!
    let merged_meta = if is_navigation {
        let (merged, conflicts) = crate::history_engine::compose::three_way_merge_project_meta(
            &pre_proj,
            &disk_meta,
            &post_proj,
            "local-meta",
            "nav-historical",
        );
        if !conflicts.is_empty() {
            let paths: Vec<&str> = conflicts.iter().map(|c| c.path.as_str()).collect();
            return Err(format!(
                "Optimistic concurrency conflict on project.json metadata ({}): disk manifest changed concurrently on a field reverted by navigation.",
                paths.join(", ")
            ));
        }
        merged
    } else if let Some((ref obs_manifest, ref obs_fp)) = s.observed_project_manifest {
        if obs_fp != &existing_fp {
            let obs_meta = manifest_to_meta_projection(obs_manifest);
            let (merged, conflicts) =
                crate::history_engine::compose::three_way_merge_project_meta(
                    &obs_meta,
                    &disk_meta,
                    &post_proj,
                    "local-meta",
                    "observed-manifest",
                );
            if !conflicts.is_empty() {
                let paths: Vec<&str> = conflicts.iter().map(|c| c.path.as_str()).collect();
                return Err(format!(
                    "Optimistic concurrency conflict on project.json metadata ({}): disk manifest changed concurrently since session opened.",
                    paths.join(", ")
                ));
            }
            merged
        } else {
            let (merged, conflicts) =
                crate::history_engine::compose::three_way_merge_project_meta(
                    &pre_proj,
                    &disk_meta,
                    &post_proj,
                    "local-meta",
                    "pre-tx",
                );
            if !conflicts.is_empty() {
                let paths: Vec<&str> = conflicts.iter().map(|c| c.path.as_str()).collect();
                return Err(format!(
                    "Optimistic concurrency conflict on project.json metadata ({}): local preimage diverged from observed disk manifest.",
                    paths.join(", ")
                ));
            }
            merged
        }
    } else {
        let (merged, conflicts) = crate::history_engine::compose::three_way_merge_project_meta(
            &pre_proj,
            &disk_meta,
            &post_proj,
            "local-meta",
            "pre-tx",
        );
        if !conflicts.is_empty() {
            let paths: Vec<&str> = conflicts.iter().map(|c| c.path.as_str()).collect();
            return Err(format!(
                "Optimistic concurrency conflict on project.json metadata ({}): local preimage diverged from disk manifest.",
                paths.join(", ")
            ));
        }
        merged
    };

    let mut next_manifest = existing_manifest.clone();
    next_manifest.engine = merged_meta.engine;
    next_manifest.render_module_id = merged_meta.render_module_id;
    next_manifest.active_design_id = if merged_meta.active_design_id.is_empty() {
        None
    } else {
        Some(merged_meta.active_design_id)
    };
    next_manifest.pc_entries = merged_meta.pc_entries;
    next_manifest.design_states = merged_meta.design_states;
    if next_manifest == existing_manifest {
        // M32 (`P1-05`): Even when the clean 3-way merge already equals `existing_manifest` on
        // disk (no redundant disk write needed), STILL return the observed manifest snapshot so
        // the session advances `observed_project_manifest` and synchronizes its live metadata!
        return Ok(Some(PlannedProjectManifestMeta {
            disk_op: None,
            next_manifest: existing_manifest,
            next_fp: existing_fp,
        }));
    }
    let next_bytes = serde_json::to_vec_pretty(&next_manifest)
        .map_err(|e| format!("Serialize project.json metadata: {e}"))?;
    let next_fp = super::sha256_hex(&next_bytes);
    Ok(Some(PlannedProjectManifestMeta {
        disk_op: Some((
            super::DiskBatchOp::Write {
                dst: manifest_path,
                bytes: next_bytes,
            },
            canon_manifest,
            existing_fp,
        )),
        next_manifest,
        next_fp,
    }))
}

/// Phase-1 two-store publication helper: executes complete fingerprint verification, journaled
/// disk renames/removals, and parent-dir fsyncs while keeping `disk-tx/pending.json` (with
/// optional `cas_commit` generation marker) intact so paired CAS head persistence can atomically
/// commit or roll back BOTH stores (P1-1)!
#[allow(clippy::too_many_arguments)]
pub(super) fn flush_main_commit_to_disk_two_phase(
    s: &mut super::Session,
    changed_paths: &[String],
    validated_non_pc_dsts: &BTreeMap<String, PathBuf>,
    allowed_roots: &[PathBuf],
    regenerate_compiled: bool,
    pre_existing_companions: Option<&BTreeSet<PathBuf>>,
    explicit_deletes: &BTreeSet<String>,
    expected_prior_fps: Option<&BTreeMap<PathBuf, String>>,
    cas_commit: Option<super::DiskTxCasCommitMarker>,
    pre_mutation_tree_sha: &str,
    pre_meta: &crate::workspace_store::ProjectMetaState,
    held_persist_lock: Option<&crate::history_engine::persist::PersistDirLock>,
) -> Result<(PreparedMainDiskCommit, super::PreparedDiskTxCommit), String> {
    let mut written_pc: Vec<(String, String)> = Vec::new();
    let mut removed_pc: Vec<String> = Vec::new();
    let mut non_pc_writes: Vec<(String, PathBuf, Option<Vec<u8>>)> = Vec::new();
    {
        let live_view = s.workspace.history().live_view();
        for ws_path in changed_paths {
            if let Ok(rel) = s.pc_rel_from_workspace_path(ws_path) {
                let rel_str = rel.into_string();
                if explicit_deletes.contains(ws_path)
                    || live_view.effective_doc_ref(ws_path).is_none()
                {
                    removed_pc.push(rel_str);
                } else if let Some(text) = live_view.read_text_strict(ws_path)? {
                    written_pc.push((rel_str, text));
                } else {
                    removed_pc.push(rel_str);
                }
            } else if let Some(dst) = validated_non_pc_dsts.get(ws_path).cloned() {
                if explicit_deletes.contains(ws_path) {
                    // Explicit deletion ALWAYS removes on disk and NEVER infers Write from a
                    // memory-only document!
                    non_pc_writes.push((ws_path.clone(), dst, None));
                } else {
                    // P0-8: Strictly distinguish absent document (`Ok(None)`) from unreadable/
                    // corrupt spilled blob (`Err(...)`) so a missing spill file NEVER becomes a
                    // disk deletion!
                    match live_view.read_bytes_strict(ws_path)? {
                        Some(bytes) => {
                            non_pc_writes.push((ws_path.clone(), dst, Some(bytes.as_ref().to_vec())));
                        }
                        None => {
                            non_pc_writes.push((ws_path.clone(), dst, None));
                        }
                    }
                }
            }
        }
    }

    let (mut batch_ops, persisted_pc_written, persisted_pc_removed, persisted_pc_paths) = s
        .prepare_pc_disk_ops(&written_pc, &removed_pc, allowed_roots)
        .map_err(|err| format!("Failed to prepare saved draft .pc files for disk: {err}"))?;
    let (removed_companions, restored_companions, companion_expected_fps) = if regenerate_compiled {
        let (companion_ops, rem_comp, res_comp, comp_fps) = prepare_companion_disk_ops(
            s,
            &written_pc,
            &removed_pc,
            pre_existing_companions,
            allowed_roots,
            pre_mutation_tree_sha,
        )?;
        batch_ops.extend(companion_ops);
        (rem_comp, res_comp, comp_fps)
    } else {
        (Vec::new(), Vec::new(), BTreeMap::new())
    };
    for (_, dst, maybe_bytes) in &non_pc_writes {
        match maybe_bytes {
            Some(bytes) => batch_ops.push(super::DiskBatchOp::Write {
                dst: dst.clone(),
                bytes: bytes.clone(),
            }),
            None => batch_ops.push(super::DiskBatchOp::Remove { dst: dst.clone() }),
        }
    }
    // M26 (`P0-8`) + M27 (`P0-3`, `P1-11`): Plan delta-based `project.json` metadata update inside
    // the EXACT SAME physical disk batch (skipping manifest write on zero metadata delta!).
    let mut proj_meta_prior_fp: Option<(PathBuf, String)> = None;
    let mut flushed_project_manifest: Option<(crate::dotproj::DotprojManifest, String)> = None;
    let post_meta = s.workspace.history().live_view().tree_snapshot().meta.clone();
    if let Some(planned) =
        prepare_project_json_meta_disk_op(s, pre_meta, &post_meta, allowed_roots)?
    {
        // M31/M32 (`P0-05`, `P0-02`, `P1-05`): Synchronize ONLY `s.workspace` live metadata BEFORE
        // `cas_commit` runs (never mutating `Session` mirror fields until disk + CAS succeed!), so
        // disk, CAS, and workspace agree 100% AND any disk/CAS failure rolls back cleanly!
        s.sync_workspace_meta_from_manifest(&planned.next_manifest);
        if let Some((proj_meta_op, canon_manifest, prior_fp)) = planned.disk_op {
            batch_ops.push(proj_meta_op);
            proj_meta_prior_fp = Some((canon_manifest, prior_fp));
        }
        flushed_project_manifest = Some((planned.next_manifest, planned.next_fp));
    }
    let merged_expected_fps = expected_prior_fps.map(|base| {
        let mut m = base.clone();
        for (k, v) in &companion_expected_fps {
            m.entry(k.clone()).or_insert_with(|| v.clone());
        }
        if let Some((canon_manifest, prior_fp)) = &proj_meta_prior_fp {
            m.entry(canon_manifest.clone())
                .or_insert_with(|| prior_fp.clone());
        }
        m
    });
    let tx_dir = s
        .draft_persist_anchor()
        .map(|root| live_draft_persist_dir(root).join("disk-tx"));
    let tx_journal = match (tx_dir.as_deref(), held_persist_lock) {
        (Some(dir), Some(lock)) => Some((dir, lock)),
        (Some(_), None) if !batch_ops.is_empty() => {
            return Err(
                "Internal error: journaled disk publication requires a held PersistDirLock."
                    .to_string(),
            );
        }
        _ => None,
    };
    let disk_guard = super::apply_disk_batch_atomic_two_phase(
        &batch_ops,
        tx_journal,
        merged_expected_fps.as_ref(),
        cas_commit,
    )
    .map_err(|err| format!("Failed to persist saved draft files to disk: {err}"))?;
    Ok((
        PreparedMainDiskCommit {
            written_pc,
            removed_pc,
            persisted_pc_written,
            persisted_pc_removed,
            persisted_pc_paths,
            non_pc_writes,
            batch_ops,
            removed_companions,
            restored_companions,
            flushed_project_manifest,
        },
        disk_guard,
    ))
}


fn disk_baseline_fingerprint(dst: &Path) -> Result<String, String> {
    match std::fs::read(dst) {
        Ok(bytes) => Ok(super::sha256_hex(&bytes)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            Ok(MISSING_BASELINE_SENTINEL.to_string())
        }
        Err(e) => Err(format!("read {}: {e}", dst.display())),
    }
}

impl SessionStore {
    /// Read a `.pc` file from an active Take ref if present, falling back to canonical `main`.
    pub fn read_pc_file_on_ref(
        &self,
        session_id: &str,
        ref_name: Option<&str>,
        rel_path: &str,
    ) -> Result<Option<String>, String> {
        let guard = self.read_session(session_id)?;
        let rel = guard.normalize_pc_rel(rel_path);
        let ws_path = format!("pc/{rel}");
        if let Some(ref_key) = ref_name.map(str::trim).filter(|s| !s.is_empty()) {
            let needs_hydrate = !guard.persisted_drafts_hydrated;
            drop(guard);
            if needs_hydrate {
                let mut wguard = self.write_session(session_id)?;
                self.hydrate_persisted_live_draft_if_present(&mut wguard, ref_key)?;
            }
            let rguard = self.read_session(session_id)?;
            if let Some(view) = rguard.workspace.history().project_ref(ref_key) {
                if let Some(text) = view.read_text(&ws_path) {
                    return Ok(Some(text));
                }
            }
        } else {
            drop(guard);
        }
        self.read_pc_file(session_id, &rel)
    }

    /// Resolve a ref name (such as `"main"` or `"take/..."`) to its current beat ID, hydrating
    /// persisted Takes first so MCP `dotwork_take create --fromRef main` works cleanly.
    pub fn resolve_ref_to_beat(
        &self,
        session_id: &str,
        ref_name: &str,
    ) -> Result<Option<String>, String> {
        let needs_hydrate = {
            let guard = self.read_session(session_id)?;
            !guard.persisted_drafts_hydrated
        };
        if needs_hydrate {
            let mut guard = self.write_session(session_id)?;
            self.hydrate_persisted_live_draft_if_present(&mut guard, ref_name)?;
        }
        let guard = self.read_session(session_id)?;
        Ok(guard
            .workspace
            .history()
            .resolve_ref(ref_name)
            .map(str::to_string))
    }

    /// Snapshot the current disk fingerprint for a `.pc` path (for MCP slice callers that want
    /// atomic disk-freshness verification alongside Take base-hash checking).
    pub fn read_pc_disk_fingerprint(
        &self,
        session_id: &str,
        rel_path: &str,
    ) -> Result<Option<String>, String> {
        let guard = self.read_session(session_id)?;
        let rel = guard.normalize_pc_rel(rel_path);
        let ws_path = format!("pc/{rel}");
        let Some(dst) = resolve_ws_path_on_disk(&guard, &ws_path) else {
            return Ok(None);
        };
        Ok(Some(disk_baseline_fingerprint(&dst)?))
    }

    pub(super) fn verify_persisted_generation_for_write(
        &self,
        s: &super::Session,
        dir: &Path,
    ) -> Result<(), String> {
        match crate::history_engine::persist::read_head_generation_strict(dir)? {
            Some(disk_gen) => {
                if !s.persisted_draft_head_exists {
                    return Err(format!(
                        "Persisted draft store was created by another session (disk generation {disk_gen}). Reload before persisting."
                    ));
                }
                if disk_gen != s.persisted_draft_generation {
                    return Err(format!(
                        "Persisted draft store was updated by another session (disk generation {disk_gen} != session generation {}). Reload before persisting.",
                        s.persisted_draft_generation
                    ));
                }
            }
            None => {
                if s.persisted_draft_head_exists {
                    return Err(format!(
                        "Persisted draft head.json disappeared since hydration (expected generation {}). Refusing to overwrite.",
                        s.persisted_draft_generation
                    ));
                }
            }
        }
        Ok(())
    }

    fn build_persisted_draft_meta(
        s: &super::Session,
    ) -> crate::history_engine::persist::PersistedDraftMeta {
        let non_empty_baselines = s
            .draft_disk_baselines
            .iter()
            .filter(|(_, m)| !m.is_empty())
            .map(|(k, m)| (k.clone(), m.clone()))
            .collect();
        let non_empty_beat_baselines = s
            .beat_disk_baselines
            .iter()
            .filter(|(_, m)| !m.is_empty())
            .map(|(k, m)| (k.clone(), m.clone()))
            .collect();
        let non_empty_pending_deletes = s
            .draft_pending_deletes
            .iter()
            .filter(|(_, set)| !set.is_empty())
            .map(|(k, set)| (k.clone(), set.clone()))
            .collect();
        let non_empty_hydrated_meta_conflicts = s
            .draft_hydrated_meta_conflicts
            .iter()
            .filter(|(_, list)| !list.is_empty())
            .map(|(k, list)| (k.clone(), list.clone()))
            .collect();
        let non_empty_host_disk_images: BTreeMap<
            String,
            BTreeMap<String, crate::history_engine::persist::PersistedHostDiskProvenance>,
        > = s
            .beat_host_disk_images
            .iter()
            .filter(|(_, m)| !m.is_empty())
            .map(|(bid, m)| {
                let encoded = m
                    .iter()
                    .map(|(ws_path, prov)| {
                        let p = match prov {
                            super::HostDiskProvenance::Published { dst, bytes } => {
                                crate::history_engine::persist::PersistedHostDiskProvenance::Published {
                                    dst: dst.to_string_lossy().to_string(),
                                    bytes_b64: base64::Engine::encode(
                                        &base64::engine::general_purpose::STANDARD,
                                        bytes.as_ref(),
                                    ),
                                }
                            }
                            super::HostDiskProvenance::PublishedDeleted { dst } => {
                                crate::history_engine::persist::PersistedHostDiskProvenance::PublishedDeleted {
                                    dst: dst.to_string_lossy().to_string(),
                                }
                            }
                            super::HostDiskProvenance::MemoryOnly => {
                                crate::history_engine::persist::PersistedHostDiskProvenance::MemoryOnly
                            }
                        };
                        (ws_path.clone(), p)
                    })
                    .collect();
                (bid.clone(), encoded)
            })
            .collect();
        crate::history_engine::persist::PersistedDraftMeta {
            disk_baselines: non_empty_baselines,
            beat_disk_baselines: non_empty_beat_baselines,
            pending_deletes: non_empty_pending_deletes,
            requested_scopes: s.draft_requested_scopes.clone(),
            hydrated_meta_conflicts: non_empty_hydrated_meta_conflicts,
            beat_hydrated_meta_conflicts: s.beat_hydrated_meta_conflicts.clone(),
            beat_host_disk_images: non_empty_host_disk_images,
            last_disk_flushed_non_pc: s.last_disk_flushed_non_pc.clone(),
            companion_states: BTreeMap::new(),
        }
    }

    pub(super) fn persist_live_draft_store_if_disk_backed(
        &self,
        s: &mut super::Session,
    ) -> Result<Option<String>, String> {
        let Some(root) = s.draft_persist_anchor().map(Path::to_path_buf) else {
            return Ok(None);
        };
        let dir = live_draft_persist_dir(&root);
        let lock = crate::history_engine::persist::acquire_persist_lock(&dir)?;
        self.verify_persisted_generation_for_write(s, &dir)?;
        let draft_meta = Self::build_persisted_draft_meta(s);
        let (new_gen, head_sync_warn) = if s.persisted_draft_needs_full_rewrite {
            let res = s
                .workspace
                .history()
                .save_to_dir_with_meta_and_tx_locked(&dir, &lock, Some(&draft_meta), None)?;
            s.persisted_draft_needs_full_rewrite = false;
            res
        } else {
            s.workspace
                .history()
                .append_latest_beat_to_dir_with_meta_locked(&dir, &lock, Some(&draft_meta))?
        };
        s.persisted_draft_generation = new_gen;
        s.persisted_draft_head_exists = true;
        s.persisted_drafts_hydrated = true;
        Ok(head_sync_warn)
    }

    pub(super) fn persist_live_draft_store_full_with_held_lock(
        &self,
        s: &mut super::Session,
        dir: &Path,
        lock: &crate::history_engine::persist::PersistDirLock,
    ) -> Result<Option<String>, String> {
        self.persist_live_draft_store_full_with_held_lock_and_tx(s, dir, lock, None)
    }

    pub(super) fn persist_live_draft_store_full_with_held_lock_and_tx(
        &self,
        s: &mut super::Session,
        dir: &Path,
        lock: &crate::history_engine::persist::PersistDirLock,
        committed_tx_id: Option<&str>,
    ) -> Result<Option<String>, String> {
        self.verify_persisted_generation_for_write(s, dir)?;
        let draft_meta = Self::build_persisted_draft_meta(s);
        let (new_gen, head_sync_warn) = s
            .workspace
            .history()
            .save_to_dir_with_meta_and_tx_locked(dir, lock, Some(&draft_meta), committed_tx_id)?;
        s.persisted_draft_needs_full_rewrite = false;
        s.persisted_draft_generation = new_gen;
        s.persisted_draft_head_exists = true;
        s.persisted_drafts_hydrated = true;
        Ok(head_sync_warn)
    }

    pub(super) fn persist_live_draft_store_full(
        &self,
        s: &mut super::Session,
    ) -> Result<Option<String>, String> {
        let Some(root) = s.draft_persist_anchor().map(Path::to_path_buf) else {
            return Ok(None);
        };
        let dir = live_draft_persist_dir(&root);
        let lock = crate::history_engine::persist::acquire_persist_lock(&dir)?;
        self.persist_live_draft_store_full_with_held_lock(s, &dir, &lock)
    }

    pub(super) fn persist_annotation_mutation_if_disk_backed(
        &self,
        s: &mut super::Session,
        beat_id: &str,
    ) -> Result<Option<String>, String> {
        let Some(root) = s.draft_persist_anchor().map(Path::to_path_buf) else {
            return Ok(None);
        };
        let dir = live_draft_persist_dir(&root);
        let lock = crate::history_engine::persist::acquire_persist_lock(&dir)?;
        self.verify_persisted_generation_for_write(s, &dir)?;
        let draft_meta = Self::build_persisted_draft_meta(s);
        let (new_gen, head_sync_warn) = if s.persisted_draft_needs_full_rewrite {
            let res = s.workspace.history().save_to_dir_with_meta_and_tx_locked(
                &dir,
                &lock,
                Some(&draft_meta),
                None,
            )?;
            s.persisted_draft_needs_full_rewrite = false;
            res
        } else {
            s.workspace.history().append_annotation_mutation_locked(
                &dir,
                &lock,
                beat_id,
                Some(&draft_meta),
            )?
        };
        s.persisted_draft_generation = new_gen;
        s.persisted_draft_head_exists = true;
        s.persisted_drafts_hydrated = true;
        Ok(head_sync_warn)
    }

    /// Field-by-field semantic tree equivalence for **`open_session`-ONLY startup classification**
    /// (Contract 3.2): compares host-backed documents (`pc/*`, `code/*`, `assets/*`, `shaders/*`,
    /// `brushwork/*`, `dotwork.toml`, authored `preview.png`) and host-observable `project.json`
    /// metadata while ignoring immutable `sources/*`, `derived/*`, absent ephemeral `preview.png`,
    /// and `DesignMembership::LegacyUnspecified` vs `Explicit` wrappers.
    ///
    /// NEVER called during Phase 0.5 live-session hydration (which compares exact `compute_hash()`
    /// strictly against in-memory `main`).
    pub(super) fn trees_semantically_equivalent_for_startup(
        persisted: &crate::history_engine::TreeSnapshot,
        disk_fresh: &crate::history_engine::TreeSnapshot,
    ) -> bool {
        fn is_host_backed_startup_doc(path: &str) -> bool {
            path.starts_with("pc/")
                || path.starts_with("code/")
                || path.starts_with("assets/")
                || path.starts_with("shaders/")
                || path.starts_with("brushwork/")
                || path == "dotwork.toml"
                || path == "preview.png"
        }
        fn collect_host_docs<'a>(
            snap: &'a crate::history_engine::TreeSnapshot,
        ) -> Vec<(&'a str, &'a str, crate::workspace_store::DocKind)> {
            snap.docs
                .iter()
                .filter(|(k, _)| is_host_backed_startup_doc(k))
                .map(|(k, v)| (k.as_str(), v.sha256.as_str(), v.kind))
                .collect()
        }
        let mut p_docs = collect_host_docs(persisted);
        let d_docs = collect_host_docs(disk_fresh);
        // Ignore retired ephemeral `preview.png` noise if persisted has it but disk does not.
        if !disk_fresh.docs.contains_key("preview.png") {
            p_docs.retain(|(k, _, _)| *k != "preview.png");
        }
        if p_docs != d_docs {
            return false;
        }
        // Compare host-observable `project.json` metadata fields (ignoring `last_style_id` and
        // `design_membership` wrapper differences on v1 trees).
        persisted.meta.engine == disk_fresh.meta.engine
            && persisted.meta.render_module_id == disk_fresh.meta.render_module_id
            && persisted.meta.active_design_id == disk_fresh.meta.active_design_id
            && persisted.meta.pc_entries == disk_fresh.meta.pc_entries
            && persisted.meta.design_states == disk_fresh.meta.design_states
    }

    /// **`open_session`-ONLY** startup classifier (Contract 3.2): called while holding the startup
    /// `PersistDirLock` continuously from crash recovery through initial disk load so no concurrent
    /// publisher can race startup.
    ///
    /// Classifies persisted CAS state into one of the four explicit [`StartupDisposition`] states:
    /// - `FreshNoHead`: no `head.json` on disk (`persisted_drafts_hydrated` stays `false` for Phase 0.5).
    /// - `CorruptStore`: `head.json` or reachable CAS blobs/trees corrupt/missing (`open_session`
    ///   succeeds `Ok`, while `persisted_drafts_hydrated` stays `false` so writes & non-`main` reads
    ///   fail closed).
    /// - `ResumedExact`: valid `head.json` semantically equivalent to fresh disk for ANY
    ///   `undo_stack.len() >= 1` (including stage-only Take workspaces! Gate A1).
    /// - `ReconstructedOfflineDisk`: valid `head.json` diverged from offline disk -> grafts
    ///   surviving Takes preserving visibility/author/label/notes (Gate F1b), bumps `rev` past
    ///   `persisted.rev`, and marks `persisted_draft_needs_full_rewrite = true`.
    pub(super) fn classify_and_hydrate_startup_locked(
        &self,
        s: &mut super::Session,
        dir: &Path,
        lock: &crate::history_engine::persist::PersistDirLock,
    ) -> dotwork_workspace_store::StartupDisposition {
        if let Err(err) = lock.assert_matches(dir) {
            return dotwork_workspace_store::StartupDisposition::CorruptStore { error: err };
        }
        if !dir.join("head.json").is_file() {
            s.persisted_drafts_hydrated = false;
            s.persisted_draft_head_exists = false;
            return dotwork_workspace_store::StartupDisposition::FreshNoHead;
        }
        match self.hydrate_persisted_live_draft_inner(s, dir, Some(lock), true) {
            Ok(disp) => disp,
            Err(err) => {
                s.persisted_drafts_hydrated = false;
                dotwork_workspace_store::StartupDisposition::CorruptStore { error: err }
            }
        }
    }

    /// Phase 5 (`session.refresh_from_cas`): reload locked `head.json` under an already-held
    /// `PersistDirLock` without clobbering unsaved host files.
    pub(crate) fn run_phase05_refresh_locked(
        &self,
        s: &mut super::Session,
        dir: &Path,
        lock: &crate::history_engine::persist::PersistDirLock,
    ) -> Result<dotwork_workspace_store::StartupDisposition, String> {
        self.hydrate_persisted_live_draft_inner(s, dir, Some(lock), false)
    }

    /// Phase 0.5 coordinator entry hook: runs in-memory exact-hash sibling hydration under an
    /// already-held `SessionWriteGuard` and returns the explicit [`StartupDisposition`] so the
    /// coordinator can enqueue `Invalidation::RefChanged` and wake `OutboxDispatcher` post-lock.
    pub(crate) fn run_phase05_sibling_hydration(
        &self,
        s: &mut super::Session,
        _target_ref: &str,
    ) -> Result<dotwork_workspace_store::StartupDisposition, String> {
        if s.persisted_drafts_hydrated || s.persisted_draft_head_exists {
            return Ok(dotwork_workspace_store::StartupDisposition::FreshNoHead);
        }
        let Some(root) = s.draft_persist_anchor().map(Path::to_path_buf) else {
            s.persisted_drafts_hydrated = true;
            return Ok(dotwork_workspace_store::StartupDisposition::FreshNoHead);
        };
        let dir = live_draft_persist_dir(&root);
        if !dir.is_dir() {
            return Ok(dotwork_workspace_store::StartupDisposition::FreshNoHead);
        }
        self.hydrate_persisted_live_draft_inner(s, &dir, None, false)
    }

    /// Rehydrate ALL previously persisted unsaved Takes from `~/.dotwork/history/<project_hash>/live-draft/`
    /// once per session so touching one Take after a restart never erases sibling Takes in `head.json`.
    /// Fails closed on corrupt/unreadable stores or dangling refs without marking hydration complete,
    /// preventing any subsequent stage/discard from overwriting unreadable persisted drafts!
    pub(super) fn hydrate_persisted_live_draft_if_present(
        &self,
        s: &mut super::Session,
        _ref_name: &str,
    ) -> Result<(), String> {
        if let dotwork_workspace_store::StartupDisposition::CorruptStore { ref error } =
            s.startup_disposition
        {
            return Err(error.clone());
        }
        if s.persisted_drafts_hydrated || s.persisted_draft_head_exists {
            return Ok(());
        }
        let Some(root) = s.draft_persist_anchor().map(Path::to_path_buf) else {
            s.persisted_drafts_hydrated = true;
            return Ok(());
        };
        let dir = live_draft_persist_dir(&root);
        if !dir.is_dir() || !dir.join("head.json").is_file() {
            // Keep `persisted_drafts_hydrated = false` while no `head.json` exists yet so a
            // sibling session writing gen 1 is picked up cleanly by Phase 0.5!
            s.persisted_draft_head_exists = false;
            return Ok(());
        }
        let _ = self.hydrate_persisted_live_draft_inner(s, &dir, None, false)?;
        Ok(())
    }

    fn hydrate_persisted_live_draft_inner(
        &self,
        s: &mut super::Session,
        dir: &Path,
        held_lock: Option<&crate::history_engine::persist::PersistDirLock>,
        is_startup_classifier: bool,
    ) -> Result<dotwork_workspace_store::StartupDisposition, String> {
        // Hold the OS directory lock across `head.json` + journal selection/loading so a
        // concurrent writer publishing a new generation and pruning older journals cannot race
        // this reader!
        let _owned_lock = match held_lock {
            Some(lock) => {
                lock.assert_matches(dir)?;
                None
            }
            None => Some(crate::history_engine::persist::acquire_persist_lock(dir)?),
        };
        if !dir.join("head.json").is_file() {
            // Leave `persisted_drafts_hydrated = false` until a `head.json` actually exists or
            // is written by this session so peer sessions creating gen 1 are always discovered!
            s.persisted_draft_head_exists = false;
            return Ok(dotwork_workspace_store::StartupDisposition::FreshNoHead);
        }
        let loaded = GraphHistoryStore::load_from_dir_with_meta(&dir).map_err(|err| {
            format!(
                "Failed to reload persisted live draft from {}: {err}. Refusing to overwrite existing draft store.",
                dir.display()
            )
        })?;
        let persisted = loaded.store;
        let loaded_gen = loaded.generation;
        let (
            loaded_baselines,
            loaded_pending_deletes,
            loaded_scopes,
            loaded_hydrated_conflicts,
            loaded_beat_hydrated_conflicts,
        ) = if loaded.had_embedded_meta {
            (
                loaded.draft_meta.disk_baselines,
                loaded.draft_meta.pending_deletes,
                loaded.draft_meta.requested_scopes,
                loaded.draft_meta.hydrated_meta_conflicts,
                loaded.draft_meta.beat_hydrated_meta_conflicts,
            )
        } else {
            let legacy_scopes = load_legacy_draft_scopes_strict(&dir).map_err(|err| {
                format!(
                    "Failed to reload persisted draft scopes from {}: {err}. Refusing to overwrite existing draft store.",
                    dir.display()
                )
            })?;
            (
                load_draft_baselines(&dir),
                BTreeMap::new(),
                legacy_scopes,
                BTreeMap::new(),
                BTreeMap::new(),
            )
        };
        // P1-4: Reconstruct ALL persisted Takes into cloned temporary state FIRST and commit into
        // `s` ONLY AFTER every Take succeeds, so a corrupt or failing Nth Take NEVER leaves half-
        // hydrated Takes or baselines in the live session!
        let mut tmp_baselines = s.draft_disk_baselines.clone();
        let mut tmp_beat_baselines = s.beat_disk_baselines.clone();
        let mut tmp_pending_deletes = s.draft_pending_deletes.clone();
        let mut tmp_scopes = s.draft_requested_scopes.clone();
        let mut tmp_hydrated_meta_conflicts = s.draft_hydrated_meta_conflicts.clone();
        let mut tmp_beat_hydrated_meta_conflicts = s.beat_hydrated_meta_conflicts.clone();
        let mut tmp_beat_host_disk_images = s.beat_host_disk_images.clone();
        let mut tmp_last_disk_flushed_non_pc = s.last_disk_flushed_non_pc.clone();

        // Contract 3.2 vs Phase 0.5:
        // - During `open_session` startup (`is_startup_classifier == true`), resume wholesale for
        //   ANY `undo_stack.len() >= 1` (including stage-only Take workspaces! Gate A1) whenever
        //   `trees_semantically_equivalent_for_startup` holds!
        // - During Phase 0.5 live-session hydration (`is_startup_classifier == false`), resume
        //   wholesale ONLY when `beats().len() == 1`, `undo_stack().len() > 1`, AND exact
        //   `compute_hash()` matches in-memory `main` (preserving in-place attachments & leases!).
        let persisted_rev = persisted.rev();
        let can_resume_persisted_graph = if is_startup_classifier {
            s.workspace.history().beats().len() == 1
                && !persisted.undo_stack().is_empty()
                && Self::trees_semantically_equivalent_for_startup(
                    persisted.live_view().tree_snapshot(),
                    s.workspace.history().live_view().tree_snapshot(),
                )
        } else {
            s.workspace.history().beats().len() == 1
                && persisted.undo_stack().len() > 1
                && persisted.live_view().tree_snapshot().compute_hash()
                    == s.workspace.history().live_view().tree_snapshot().compute_hash()
        };

        let mut tmp_history = if can_resume_persisted_graph {
            for (bid, map) in loaded.draft_meta.beat_disk_baselines {
                let dst = tmp_beat_baselines.entry(bid).or_default();
                for (k, v) in map {
                    dst.entry(k).or_insert(v);
                }
            }
            for (bid, conflicts) in &loaded_beat_hydrated_conflicts {
                tmp_beat_hydrated_meta_conflicts
                    .entry(bid.clone())
                    .or_insert_with(|| conflicts.clone());
            }
            for (bid, prov_map) in loaded.draft_meta.beat_host_disk_images {
                let dst_map = tmp_beat_host_disk_images.entry(bid).or_default();
                for (ws_path, p) in prov_map {
                    let decoded = match p {
                        crate::history_engine::persist::PersistedHostDiskProvenance::Published {
                            dst,
                            bytes_b64,
                        } => {
                            let bytes = base64::Engine::decode(
                                &base64::engine::general_purpose::STANDARD,
                                &bytes_b64,
                            )
                            .map_err(|e| {
                                format!(
                                    "Corrupt persisted host-disk provenance for `{ws_path}`: {e}"
                                )
                            })?;
                            super::HostDiskProvenance::Published {
                                dst: PathBuf::from(dst),
                                bytes: std::sync::Arc::from(bytes.into_boxed_slice()),
                            }
                        }
                        crate::history_engine::persist::PersistedHostDiskProvenance::PublishedBlob {
                            dst,
                            sha256,
                        } => {
                            let bytes = persisted
                                .blob_store()
                                .get(&sha256)
                                .ok_or_else(|| {
                                    format!(
                                        "Missing CAS blob `{sha256}` for persisted host-disk provenance `{ws_path}`"
                                    )
                                })?;
                            super::HostDiskProvenance::Published {
                                dst: PathBuf::from(dst),
                                bytes,
                            }
                        }
                        crate::history_engine::persist::PersistedHostDiskProvenance::PublishedDeleted {
                            dst,
                        } => super::HostDiskProvenance::PublishedDeleted {
                            dst: PathBuf::from(dst),
                        },
                        crate::history_engine::persist::PersistedHostDiskProvenance::MemoryOnly => {
                            super::HostDiskProvenance::MemoryOnly
                        }
                    };
                    dst_map.entry(ws_path).or_insert(decoded);
                }
            }
            for (ws_path, fp) in loaded.draft_meta.last_disk_flushed_non_pc {
                tmp_last_disk_flushed_non_pc.entry(ws_path).or_insert(fp);
            }
            persisted.clone()
        } else {
            s.workspace.history().clone()
        };

        for (ref_k, map) in loaded_baselines {
            let dst = tmp_baselines.entry(ref_k).or_default();
            for (k, v) in map {
                dst.entry(k).or_insert(v);
            }
        }
        for (ref_k, set) in loaded_pending_deletes {
            tmp_pending_deletes.entry(ref_k).or_default().extend(set);
        }
        for (ref_k, scope) in loaded_scopes {
            tmp_scopes.entry(ref_k).or_insert(scope);
        }
        // M32 (`P0-03`): NEVER import raw persisted `b-N` keys from `loaded_beat_hydrated_conflicts`
        // directly into `tmp_beat_hydrated_meta_conflicts` (reconstructed Takes allocate fresh
        // sequential beat IDs in `tmp_history`!). Instead, resolve each persisted Take's own
        // authoritative conflict snapshot by walking `persisted`'s DAG and bind it ONLY to the
        // newly minted beat ID created in `tmp_history`!
        let resolve_persisted_beat_conflicts =
            |start_bid: &str| -> Option<Vec<crate::history_engine::CompositionConflict>> {
                let mut seen = std::collections::BTreeSet::new();
                let mut cur = Some(start_bid.to_string());
                let p_main = persisted.live_beat_id();
                while let Some(bid) = cur {
                    if bid == p_main || !seen.insert(bid.clone()) {
                        break;
                    }
                    if let Some(snap) = loaded_beat_hydrated_conflicts.get(&bid) {
                        return Some(snap.clone());
                    }
                    cur = persisted.get_beat(&bid).and_then(|b| b.parent_id.clone());
                }
                None
            };
        for (ref_k, conflicts) in loaded_hydrated_conflicts {
            if !conflicts.is_empty() {
                let dst = tmp_hydrated_meta_conflicts.entry(ref_k).or_default();
                for c in conflicts {
                    if !dst.iter().any(|e| e.path == c.path && e.reason == c.reason) {
                        dst.push(c);
                    }
                }
            }
        }

        let persisted_take_refs: Vec<(String, String)> = persisted
            .refs()
            .iter()
            .filter(|(name, _)| name.as_str() != MAIN_REF && !name.starts_with("git/"))
            .map(|(name, beat)| (name.clone(), beat.clone()))
            .collect();

        let current_main_meta = s.workspace.meta().clone();
        let mut reconstructed_any = false;
        let persisted_take_refs = if can_resume_persisted_graph {
            Vec::new()
        } else {
            persisted_take_refs
        };
        for (take_ref, persisted_draft_beat) in persisted_take_refs {
            if tmp_history.resolve_ref(&take_ref).is_some() {
                continue;
            }
            let persisted_draft_view = persisted.project_ref(&take_ref).ok_or_else(|| {
                format!(
                    "Failed to project persisted take `{take_ref}` at beat `{persisted_draft_beat}`. Refusing to overwrite existing draft store."
                )
            })?;
            // Diff against the TRUE fork ancestor (LCA of persisted `main` and the draft Take) so
            // unrelated collaborator edits on `main` are NEVER misclassified as draft changes!
            let persisted_base_view = persisted
                .lca_beat(persisted.live_beat_id(), &persisted_draft_beat)
                .and_then(|lca| persisted.project_beat(&lca))
                .unwrap_or_else(|| persisted.live_view());
            let persisted_diff = diff_tree_paths(&persisted_base_view, &persisted_draft_view);
            let persisted_base_meta = &persisted_base_view.tree_snapshot().meta;
            let persisted_draft_meta = &persisted_draft_view.tree_snapshot().meta;
            let meta_changed = persisted_base_meta != persisted_draft_meta;
            if persisted_diff.is_empty() && !meta_changed {
                // Preserve empty named Takes across restarts too (e.g. created via `dotwork_take create`).
                tmp_history
                    .create_take(&take_ref, None)
                    .map_err(|e| format!("Failed to restore empty take `{take_ref}`: {e}"))?;
                reconstructed_any = true;
                continue;
            }

            let ref_baselines = tmp_baselines.entry(take_ref.clone()).or_default();
            let mut ops: Vec<DocOp> = Vec::new();
            for item in &persisted_diff {
                let Some(path) = item.get("path").and_then(Value::as_str) else {
                    continue;
                };
                if !ref_baselines.contains_key(path) {
                    let fp = match persisted_base_view.read_bytes_strict(path)? {
                        Some(base_bytes) => super::sha256_hex(base_bytes.as_ref()),
                        None => MISSING_BASELINE_SENTINEL.to_string(),
                    };
                    ref_baselines.insert(path.to_string(), fp);
                }
                let kind = item
                    .get("changeKind")
                    .and_then(Value::as_str)
                    .unwrap_or("modified");
                if kind == "removed" {
                    // If the freshly opened workspace omits this host file (e.g. plain Vite folder
                    // restart after staging deletion of a previously published file), preserve the
                    // deletion intent in `draft_pending_deletes` so Keep still deletes it instead
                    // of collapsing into an empty ancestor no-op!
                    if tmp_history.live_view().effective_doc_ref(path).is_none() {
                        tmp_pending_deletes
                            .entry(take_ref.clone())
                            .or_default()
                            .insert(path.to_string());
                    } else {
                        ops.push(DocOp::Delete {
                            path: path.to_string(),
                        });
                    }
                } else if let Some(doc_ref) = persisted_draft_view.effective_doc_ref(path) {
                    let media = Some(doc_ref.media_type.clone());
                    let retention = Some(doc_ref.retention);
                    if doc_ref.kind == crate::workspace_store::DocKind::Text {
                        let text = persisted_draft_view
                            .read_text_strict(path)?
                            .ok_or_else(|| {
                                format!("Hydration integrity error: missing text doc `{path}`.")
                            })?;
                        ops.push(DocOp::PutText {
                            path: path.to_string(),
                            content: text,
                            media_type: media,
                            retention,
                        });
                    } else {
                        let bytes = persisted_draft_view
                            .read_bytes_strict(path)?
                            .ok_or_else(|| {
                                format!("Hydration integrity error: missing blob doc `{path}`.")
                            })?;
                        ops.push(DocOp::PutBlob {
                            path: path.to_string(),
                            media_type: media,
                            bytes: bytes.to_vec(),
                            retention,
                        });
                    }
                }
            }
            let source_ref_vis = persisted.ref_visibility(&take_ref);
            let source_beat_meta = persisted.get_beat(&persisted_draft_beat);
            let graft_author = source_beat_meta
                .map(|b| b.author.as_str())
                .unwrap_or("live-bar");
            let graft_by = source_beat_meta
                .map(|b| b.by.as_str())
                .unwrap_or("user");
            let graft_label = source_beat_meta
                .map(|b| b.label.as_str())
                .filter(|s| !s.is_empty())
                .unwrap_or("Restored unsaved draft");
            if ops.is_empty() && !meta_changed {
                tmp_history
                    .create_take(&take_ref, None)
                    .map_err(|e| format!("Failed to restore take `{take_ref}`: {e}"))?;
                tmp_history.set_ref_visibility(&take_ref, source_ref_vis);
                reconstructed_any = true;
                continue;
            }
            tmp_history
                .create_take(&take_ref, None)
                .map_err(|e| format!("Failed to restore take `{take_ref}`: {e}"))?;
            tmp_history.set_ref_visibility(&take_ref, source_ref_vis.clone());
            let mut tx = WorkspaceTransaction::new(graft_author, graft_by, graft_label);
            tx.ops = ops;
            // M32 (`P0-03`): Reconcile this Take's persisted per-beat conflict snapshot (including
            // explicit `Some(vec![])` resolution tombstones!) from `persisted`'s own beat namespace
            // before re-evaluating against `current_main_meta`!
            let persisted_beat_snap = resolve_persisted_beat_conflicts(&persisted_draft_beat);
            match &persisted_beat_snap {
                Some(snap) if snap.is_empty() => {
                    tmp_hydrated_meta_conflicts.remove(&take_ref);
                }
                Some(snap) => {
                    let dst = tmp_hydrated_meta_conflicts
                        .entry(take_ref.clone())
                        .or_default();
                    for c in snap {
                        if !dst.iter().any(|e| e.path == c.path && e.reason == c.reason) {
                            dst.push(c.clone());
                        }
                    }
                }
                None => {}
            }
            if meta_changed {
                // M26/M28 (`P0-6`, `P0-10`): Per-key conflict-preserving 3-way metadata merge keeps
                // ALL unrelated `main` edits alongside non-conflicting Take edits AND records any
                // unresolved metadata conflicts explicitly on the session so Prepare/Keep MUST
                // surface `HasConflicts` instead of silently overwriting `main`!
                let (merged_meta, meta_conflicts) =
                    crate::history_engine::compose::three_way_merge_project_meta_preserving_take_conflicts_with_report(
                        persisted_base_meta,
                        &current_main_meta,
                        persisted_draft_meta,
                        &persisted_draft_beat,
                        persisted.live_beat_id(),
                    );
                if !meta_conflicts.is_empty() {
                    // M29 (`P0-05`): Merge newly detected restart conflicts with any previously
                    // persisted unresolved conflicts — never wipe persisted conflicts on a second
                    // restart after an unrelated document save rewrites the Take onto the new main!
                    let dst = tmp_hydrated_meta_conflicts
                        .entry(take_ref.clone())
                        .or_default();
                    for c in meta_conflicts {
                        if !dst.iter().any(|e| e.path == c.path && e.reason == c.reason) {
                            dst.push(c);
                        }
                    }
                }
                tx.next_meta = Some(merged_meta);
            }
            tmp_history.begin_deferred_compaction();
            let commit_out = tmp_history
                .commit_tx_on(
                    &take_ref,
                    tx,
                    crate::history_engine::BeatKind::Edit,
                    true,
                    None,
                    Vec::new(),
                    None,
                )
                .map_err(|e| format!("Failed to commit restored take `{take_ref}`: {e}"))?;
            let mut committed_bid = commit_out.beat_id;
            // M33 (`P1-04`): If a Take with unresolved hydrated metadata conflicts converged to be
            // byte-and-metadata identical to current `main` (`committed_bid == None`), NEVER attach
            // its Take-specific conflicts to the shared `main` beat! Mint a dedicated Take-only
            // provenance beat so historical `main` forks are never polluted.
            if committed_bid.is_none()
                && tmp_hydrated_meta_conflicts
                    .get(&take_ref)
                    .is_some_and(|c| !c.is_empty())
            {
                let prov = tmp_history
                    .record_metadata_resolution_beat_on(
                        &take_ref,
                        "dotwork",
                        "Preserve hydrated Take conflict provenance",
                    )
                    .map_err(|e| {
                        format!("Failed to preserve conflict provenance for `{take_ref}`: {e}")
                    })?;
                committed_bid = prov.beat_id;
            }
            if let Some(ref bid) = committed_bid {
                if let Some(src_beat) = source_beat_meta {
                    tmp_history.copy_beat_provenance_from(bid, src_beat);
                }
                if let Some(map) = tmp_baselines.get(&take_ref).cloned() {
                    tmp_beat_baselines.insert(bid.clone(), map);
                }
                if let Some(conflicts) = tmp_hydrated_meta_conflicts.get(&take_ref).cloned() {
                    if !conflicts.is_empty() {
                        tmp_beat_hydrated_meta_conflicts.insert(bid.clone(), conflicts);
                    }
                } else if matches!(persisted_beat_snap.as_ref(), Some(snap) if snap.is_empty()) {
                    tmp_beat_hydrated_meta_conflicts.insert(bid.clone(), Vec::new());
                }
            }
            reconstructed_any = true;
        }
        // Also bind any hydrated conflicts on directly restored (non-reconstructed) Take tips
        // to their beat IDs so branching from a raw historical beat ID preserves provenance (`P0-01`),
        // NEVER attaching Take-specific conflicts to `main`'s shared live beat (`P1-04`)!
        let ref_conflict_pairs: Vec<(String, Vec<crate::history_engine::CompositionConflict>)> =
            tmp_hydrated_meta_conflicts
                .iter()
                .filter(|(rk, c)| rk.as_str() != MAIN_REF && !c.is_empty())
                .map(|(rk, c)| (rk.clone(), c.clone()))
                .collect();
        for (ref_k, conflicts) in ref_conflict_pairs {
            if let Some(bid) = tmp_history.resolve_ref(&ref_k).map(str::to_string) {
                let target_bid = if bid == tmp_history.live_beat_id() {
                    tmp_history
                        .record_metadata_resolution_beat_on(
                            &ref_k,
                            "dotwork",
                            "Preserve hydrated Take conflict provenance",
                        )
                        .ok()
                        .and_then(|o| o.beat_id)
                        .unwrap_or(bid)
                } else {
                    bid
                };
                if target_bid != tmp_history.live_beat_id() {
                    tmp_beat_hydrated_meta_conflicts
                        .entry(target_bid)
                        .or_insert(conflicts);
                }
            }
        }
        let grafted_take_refs: Vec<String> = tmp_history
            .refs()
            .keys()
            .filter(|k| k.as_str() != MAIN_REF)
            .cloned()
            .collect();
        *s.workspace.history_mut() = tmp_history;
        let disposition = if can_resume_persisted_graph {
            if is_startup_classifier {
                s.rev = s.rev.max(s.workspace.rev());
            } else {
                // Gate E5b: Phase 0.5 wholesale resume NEVER regresses `main_rev` (e.g. after
                // `title.set` / `driver.set`) and guarantees a strictly monotonic jump past both!
                let next_rev = s.rev.max(s.workspace.rev()).saturating_add(1);
                s.workspace.history_mut().raise_rev_floor(next_rev);
                s.rev = s.workspace.rev();
            }
            let resumed_meta = s.workspace.meta().clone();
            s.apply_meta(&resumed_meta);
            s.beat_host_disk_images = tmp_beat_host_disk_images;
            s.last_disk_flushed_non_pc = tmp_last_disk_flushed_non_pc;
            // C7 (`P1-03`): Set conservative reconciler retained floor to `s.rev` AND snapshot
            // current `.pc` files at `s.rev` so pre-restart stale `baseRev < s.rev` operations
            // never bypass concurrency reconciliation against missing pre-restart entries!
            s.reconciler.invalidate_undo_entries_after_global_restore(s.rev);
            let live_pc_rels: Vec<String> = s
                .workspace
                .text_map_under("pc/")
                .into_keys()
                .collect();
            s.snapshot_pc_files_at_current_rev(&live_pc_rels);
            dotwork_workspace_store::StartupDisposition::ResumedExact {
                generation: loaded_gen,
            }
        } else {
            if is_startup_classifier {
                // Contract 3.2: ReconstructedOfflineDisk advances `main_rev = persisted.rev + 1`
                // on BOTH `s.rev` and `s.workspace.history()` (one single authoritative `main_rev`!)
                // and raises `retained_rev_floor` so stale pre-restart `baseRev` never bypasses
                // reconciliation against the diverged offline disk!
                let target_rev = s.rev.max(persisted_rev.saturating_add(1));
                s.workspace.history_mut().raise_rev_floor(target_rev);
                s.rev = s.workspace.rev();
                s.reconciler.invalidate_undo_entries_after_global_restore(s.rev);
                let live_pc_rels: Vec<String> = s
                    .workspace
                    .text_map_under("pc/")
                    .into_keys()
                    .collect();
                s.snapshot_pc_files_at_current_rev(&live_pc_rels);
            }
            dotwork_workspace_store::StartupDisposition::ReconstructedOfflineDisk {
                persisted_generation: loaded_gen,
                grafted_take_refs,
            }
        };
        s.draft_disk_baselines = tmp_baselines;
        s.beat_disk_baselines = tmp_beat_baselines;
        s.draft_pending_deletes = tmp_pending_deletes;
        s.draft_requested_scopes = tmp_scopes;
        s.draft_hydrated_meta_conflicts = tmp_hydrated_meta_conflicts;
        s.beat_hydrated_meta_conflicts = tmp_beat_hydrated_meta_conflicts;
        // M35 (`P1-02`): Run session-aware compaction ONLY AFTER all reconstructed side maps are
        // installed onto `s`, so threshold auto-compaction preserves beat-keyed conflict provenance!
        s.maybe_auto_compact_and_prune();
        s.persisted_drafts_hydrated = true;
        s.persisted_draft_generation = loaded_gen;
        s.persisted_draft_head_exists = true;
        if reconstructed_any || (is_startup_classifier && !can_resume_persisted_graph) {
            // Reconstructed Take beats carry fresh sequential IDs in this process, so force a
            // clean full-generation journal publication on the next persist before allowing
            // incremental appends!
            s.persisted_draft_needs_full_rewrite = true;
        }
        Ok(disposition)
    }

    /// Snapshot of the live-bar Draft Take vs. disk `main` (auto-hydrating any saved local draft).
    pub fn live_draft_manifest(
        &self,
        session_id: &str,
        ref_name: Option<&str>,
    ) -> Result<Value, String> {
        self.live_draft_manifest_for_incarnation(session_id, ref_name, None)
    }

    /// Incarnation-fenced snapshot of the live-bar Draft Take vs. disk `main` (`C6 P1-11`):
    /// validates `expected_incarnation` atomically inside the session lock AND embeds the locked
    /// `sessionIncarnation` in the returned JSON payload.
    pub fn live_draft_manifest_for_incarnation(
        &self,
        session_id: &str,
        ref_name: Option<&str>,
        expected_incarnation: Option<u64>,
    ) -> Result<Value, String> {
        let ref_key = ref_name
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(LIVE_BAR_DEFAULT_REF);
        let caps = self.designer.capabilities();

        let mut guard = self.write_session_for_incarnation(session_id, expected_incarnation)?;
        let s = &mut *guard;
        let locked_incarnation = s.incarnation;
        self.hydrate_persisted_live_draft_if_present(s, ref_key)?;

        let h = s.workspace.history();
        let main_view = h.live_view();
        let main_beat_id = h.live_beat_id().to_string();
        let main_tree_sha = h.live_tree_sha256().to_string();

        let pending_del_vec: Vec<String> = s
            .draft_pending_deletes
            .get(ref_key)
            .map(|set| set.iter().cloned().collect())
            .unwrap_or_default();
        let allowed_roots = self.allowed_roots.read().clone().unwrap_or_default();
        let (has_draft, meta_changed, draft_beat_id, draft_tree_sha, mut changed_paths, unsaved_beats) =
            if let Some(draft_beat) = h.resolve_ref(ref_key).map(str::to_string) {
                if let Some(draft_view) = h.project_ref(ref_key) {
                    let raw_sha = draft_view.tree_snapshot().compute_hash();
                    let sha = compute_review_draft_hash(&raw_sha, &pending_del_vec);
                    let is_ancestor = h.lca_beat(h.live_beat_id(), &draft_beat).as_deref()
                        == Some(draft_beat.as_str());
                    let mut changes = if is_ancestor {
                        Vec::new()
                    } else {
                        diff_tree_paths(&main_view, &draft_view)
                    };
                    for dp in &pending_del_vec {
                        let already = changes
                            .iter()
                            .any(|v| v.get("path").and_then(Value::as_str) == Some(dp.as_str()));
                        if !already {
                            changes.push(json!({
                                "path": dp,
                                "changeKind": "removed",
                                "sha256": Value::Null,
                                "mediaType": Value::Null,
                            }));
                        }
                    }
                    // P1-14 + M34 (`P1-04`): Metadata-only Takes (`next_meta` edits without doc
                    // diffs) AND converged Takes with unresolved hydrated conflict provenance MUST
                    // be visible as active drafts (`hasDraft: true`) in the manifest and Live Bar!
                    let meta_changed = !is_ancestor
                        && draft_view.tree_snapshot().meta != main_view.tree_snapshot().meta;
                    let has_unresolved_conflicts =
                        !collect_effective_take_unresolved_conflicts(s, ref_key, &draft_beat)
                            .is_empty();
                    let has_any_draft = !changes.is_empty() || meta_changed || has_unresolved_conflicts;
                    let ahead = if is_ancestor {
                        if has_any_draft { 1 } else { 0 }
                    } else {
                        count_beats_ahead(h, ref_key)
                    };
                    (
                        has_any_draft,
                        meta_changed,
                        Some(draft_beat),
                        Some(sha),
                        changes,
                        ahead,
                    )
                } else {
                    (false, false, None, None, Vec::new(), 0)
                }
            } else {
                (false, false, None, None, Vec::new(), 0)
            };

        // M27 (`P1-19`): Attach server-authoritative canonical `diskPath` to every changed path
        // so Vite/LiveOverlayController match host files strictly by server resolution instead of
        // probing multiple physical paths (`projectRoot/code/...`, `projectRoot/...`, etc.).
        for item in &mut changed_paths {
            let Some(ws_path) = item.get("path").and_then(Value::as_str).map(str::to_string) else {
                continue;
            };
            let resolved_disk: Option<PathBuf> = if let Some(rel) = ws_path.strip_prefix("pc/") {
                s.pc_disk_base_dir()
                    .map(|base| SessionStore::canonical_or_absolute(&base.join(rel)))
            } else if is_publishable_non_pc_path(&ws_path) {
                resolve_ws_path_on_disk_checked(s, &ws_path)
                    .ok()
                    .flatten()
                    .map(|p| SessionStore::canonical_or_absolute(&p))
                    .filter(|p| {
                        allowed_roots.is_empty()
                            || allowed_roots
                                .iter()
                                .any(|r| p.starts_with(&SessionStore::canonical_or_absolute(r)))
                    })
            } else {
                None
            };
            if let (Some(obj), Some(dp)) = (item.as_object_mut(), resolved_disk) {
                obj.insert("diskPath".to_string(), json!(dp.display().to_string()));
            }
        }

        let pc_dirs_rel: Vec<String> = s
            .project_root
            .as_ref()
            .map(|root| {
                let canon_root = SessionStore::canonical_or_absolute(root);
                s.pc_allowed_dirs
                    .iter()
                    .filter_map(|d| {
                        let cd = SessionStore::canonical_or_absolute(d);
                        cd.strip_prefix(&canon_root)
                            .ok()
                            .map(|p| p.to_string_lossy().replace('\\', "/"))
                    })
                    .collect()
            })
            .unwrap_or_default();

        let pc_files = main_view.list_pc_rel_paths();
        let open_threads: Vec<Value> = s
            .room
            .threads
            .values()
            .filter(|t| t.id != crate::room::MAIN_THREAD_ID)
            .map(|t| {
                let entries = s.room.messages_for(Some(&t.id));
                json!({
                    "id": t.id,
                    "status": t.status,
                    "anchor": t.anchor,
                    "entryCount": t.entry_count,
                    "messages": entries,
                })
            })
            .collect();

        Ok(json!({
            "sessionId": session_id,
            "sessionIncarnation": locked_incarnation,
            "refName": ref_key,
            "hasDraft": has_draft,
            "metaChanged": meta_changed,
            "unsavedBeats": unsaved_beats,
            "mainBeatId": main_beat_id,
            "mainTreeSha256": main_tree_sha,
            "draftBeatId": draft_beat_id,
            "draftTreeSha256": draft_tree_sha,
            "changedPaths": changed_paths,
            "pcFiles": pc_files,
            "pcKeyMode": if s.pc_key_is_project_relative { "project-relative" } else { "dir-relative" },
            "pcDirs": pc_dirs_rel,
            "threads": open_threads,
            "designerReady": caps.ready,
            "designerProvider": caps.provider,
            "designerModel": caps.model,
            "projectRoot": s.project_root.as_ref().map(|p| p.display().to_string()),
        }))
    }

    pub(super) fn ensure_persisted_drafts_hydrated_for_ref(
        &self,
        session_id: &str,
        ref_name: Option<&str>,
    ) -> Result<(), String> {
        let target_ref = ref_name
            .map(str::trim)
            .filter(|r| !r.is_empty())
            .unwrap_or(LIVE_BAR_DEFAULT_REF);
        if target_ref == MAIN_REF {
            return Ok(());
        }
        let _ = crate::mutation::ensure_hydrated(self, session_id, Some(target_ref))?;
        Ok(())
    }

    /// Build and return the workspace-wide [`PcSourceMap`] strictly from `TreeView(ref_name)`
    /// (maps every `data-pc-id` to exact `.pc` line/column spans, semantic layer names, AST
    /// parent chains, verbatim expressions, tokens, and workspace-wide reuse counts).
    pub fn live_draft_source_map(
        &self,
        session_id: &str,
        ref_name: Option<&str>,
    ) -> Result<Value, String> {
        self.ensure_persisted_drafts_hydrated_for_ref(session_id, ref_name)?;
        let guard = self.read_session(session_id)?;
        let s = &*guard;
        let h = s.workspace.history();
        let requested_ref = ref_name.map(str::trim).filter(|r| !r.is_empty());
        let (effective_ref, view) = match requested_ref {
            Some(MAIN_REF) => (MAIN_REF.to_string(), h.live_view()),
            Some(other) => match h.project_ref(other) {
                Some(v) => (other.to_string(), v),
                None => (MAIN_REF.to_string(), h.live_view()),
            },
            None => match h.project_ref(LIVE_BAR_DEFAULT_REF) {
                Some(v) => (LIVE_BAR_DEFAULT_REF.to_string(), v),
                None => (MAIN_REF.to_string(), h.live_view()),
            },
        };
        let tree_sha = effective_ref_revision_hash(s, &effective_ref, &view.tree_snapshot().compute_hash());
        let source_map = build_source_map_for_view(&view);
        Ok(json!({
            "refName": effective_ref,
            "treeSha256": tree_sha,
            "sourceMap": source_map,
        }))
    }

    /// Compile a single `.pc` file strictly from `TreeView(ref_name)` (defaults to active live
    /// draft if present, or `main` when `ref_name == Some("main")`), with opt-in dev provenance.
    pub fn live_draft_compile_pc(
        &self,
        session_id: &str,
        pc_path: &str,
        ref_name: Option<&str>,
        css_import_path: Option<&str>,
        emit_dev_provenance: bool,
        token_prefix: Option<&str>,
    ) -> Result<Value, String> {
        self.ensure_persisted_drafts_hydrated_for_ref(session_id, ref_name)?;
        let guard = self.read_session(session_id)?;
        let s = &*guard;
        let h = s.workspace.history();
        let requested_ref = ref_name.map(str::trim).filter(|r| !r.is_empty());
        let (effective_ref, view) = match requested_ref {
            Some(MAIN_REF) => (MAIN_REF.to_string(), h.live_view()),
            Some(other) => match h.project_ref(other) {
                Some(v) => (other.to_string(), v),
                None => (MAIN_REF.to_string(), h.live_view()),
            },
            None => match h.project_ref(LIVE_BAR_DEFAULT_REF) {
                Some(v) => (LIVE_BAR_DEFAULT_REF.to_string(), v),
                None => (MAIN_REF.to_string(), h.live_view()),
            },
        };
        let tree_sha =
            effective_ref_revision_hash(s, &effective_ref, &view.tree_snapshot().compute_hash());

        let norm_pc_path = s.normalize_pc_rel(pc_path);
        match compile_pc_from_view(
            &view,
            &norm_pc_path,
            css_import_path,
            emit_dev_provenance,
            token_prefix,
            &s.project_fonts,
            &s.project_global_styles,
        ) {
            Ok(mut val) => {
                if let Some(obj) = val.as_object_mut() {
                    obj.insert("refName".to_string(), json!(effective_ref));
                    obj.insert("treeSha256".to_string(), json!(tree_sha));
                }
                Ok(val)
            }
            Err(err) => Ok(json!({
                "ok": false,
                "pcPath": norm_pc_path,
                "refName": effective_ref,
                "treeSha256": tree_sha,
                "error": err,
            })),
        }
    }

    /// Read any overlaid file (`pc/*`, `code/*`, `assets/*`, etc.) directly from `TreeView(ref_name)`.
    pub fn live_draft_read_file(
        &self,
        session_id: &str,
        raw_path: &str,
        ref_name: Option<&str>,
    ) -> Result<Option<(Vec<u8>, String, String)>, String> {
        Ok(self
            .live_draft_read_file_with_revision(session_id, raw_path, ref_name)?
            .map(|(bytes, media_type, sha256, _, _)| (bytes, media_type, sha256)))
    }

    /// M26 (`P1-14`): Read an overlaid file together with the exact `(resolved_ref, effective_tree_sha256)`
    /// snapshot identity so HTTP `/draft/file` clients can detect revision drift fail-closed.
    pub fn live_draft_read_file_with_revision(
        &self,
        session_id: &str,
        raw_path: &str,
        ref_name: Option<&str>,
    ) -> Result<Option<(Vec<u8>, String, String, String, String)>, String> {
        let ws_path = normalize_ws_path_for_draft(raw_path)?;
        self.ensure_persisted_drafts_hydrated_for_ref(session_id, ref_name)?;
        let guard = self.read_session(session_id)?;
        let s = &*guard;
        let h = s.workspace.history();
        let (resolved_ref, view) = match ref_name.map(str::trim).filter(|r| !r.is_empty()) {
            Some(MAIN_REF) => (MAIN_REF.to_string(), h.live_view()),
            Some(other) => match h.project_ref(other) {
                Some(v) => (other.to_string(), v),
                None => (MAIN_REF.to_string(), h.live_view()),
            },
            None => match h.project_ref(LIVE_BAR_DEFAULT_REF) {
                Some(v) => (LIVE_BAR_DEFAULT_REF.to_string(), v),
                None => (MAIN_REF.to_string(), h.live_view()),
            },
        };
        let Some(doc_ref) = view.effective_doc_ref(&ws_path) else {
            return Ok(None);
        };
        let Some(bytes) = view.effective_blob(&doc_ref.sha256) else {
            // M27 (`P1-18`): NEVER downgrade missing/corrupt blob bytes for an existing tree doc
            // into HTTP 404 (`Ok(None)`), which clients could misinterpret as "unoverlaid".
            return Err(format!(
                "Corrupt/missing blob bytes `{}` for `{ws_path}` in ref `{resolved_ref}`.",
                doc_ref.sha256
            ));
        };
        let raw_tree_sha = if resolved_ref == MAIN_REF {
            h.live_tree_sha256().to_string()
        } else {
            h.resolve_ref(&resolved_ref)
                .and_then(|bid| h.get_beat(bid))
                .map(|b| b.tree_sha256.clone())
                .unwrap_or_else(|| h.live_tree_sha256().to_string())
        };
        let effective_tree_sha =
            effective_ref_revision_hash(s, &resolved_ref, &raw_tree_sha);
        Ok(Some((
            bytes.to_vec(),
            doc_ref.media_type.clone(),
            doc_ref.sha256.clone(),
            resolved_ref,
            effective_tree_sha,
        )))
    }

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

    /// Phase 2 Explicit Save: atomically commit the live-bar Draft Take onto `main`, flush
    /// modified `.pc` (and any paired `.pc.tsx`/`.pc.css` + `code/*` files) to real disk,
    /// clear the draft Take, and broadcast `live_draft_saved`.
    pub fn live_draft_save(
        &self,
        session_id: &str,
        ref_name: Option<&str>,
        strategy: Option<&LiveDraftStrategyInput>,
        allow_warnings: bool,
        regenerate_compiled: bool,
        author: &str,
        label: &str,
    ) -> Result<Value, String> {
        self.live_draft_save_checked(
            session_id,
            ref_name,
            strategy,
            allow_warnings,
            false,
            regenerate_compiled,
            None,
            author,
            label,
        )
    }

    /// Phase 2 Explicit Save with separate `allow_warnings` (diagnostics/dependencies) vs
    /// `allow_disk_overwrite` (explicit disk-conflict override) and optional `expected_beat_id`
    /// binding from `draft/prepare`.
    #[allow(clippy::too_many_arguments)]
    pub fn live_draft_save_checked(
        &self,
        session_id: &str,
        ref_name: Option<&str>,
        strategy: Option<&LiveDraftStrategyInput>,
        allow_warnings: bool,
        allow_disk_overwrite: bool,
        regenerate_compiled: bool,
        expected_beat_id: Option<&str>,
        author: &str,
        label: &str,
    ) -> Result<Value, String> {
        self.live_draft_save_with_guards(
            session_id,
            ref_name,
            strategy,
            allow_warnings,
            allow_disk_overwrite,
            regenerate_compiled,
            expected_beat_id,
            None,
            author,
            label,
        )
    }

    /// Phase 2 Explicit Save with both `expected_beat_id` AND content-addressed
    /// `expected_tree_sha256` review identity binding (survives process restart where sequential
    /// beat IDs reset!).
    #[allow(clippy::too_many_arguments)]
    pub fn live_draft_save_with_guards(
        &self,
        session_id: &str,
        ref_name: Option<&str>,
        strategy: Option<&LiveDraftStrategyInput>,
        allow_warnings: bool,
        allow_disk_overwrite: bool,
        regenerate_compiled: bool,
        expected_beat_id: Option<&str>,
        expected_tree_sha256: Option<&str>,
        author: &str,
        label: &str,
    ) -> Result<Value, String> {
        self.live_draft_save_with_full_guards(
            session_id,
            ref_name,
            strategy,
            allow_warnings,
            allow_disk_overwrite,
            regenerate_compiled,
            expected_beat_id,
            expected_tree_sha256,
            None,
            author,
            label,
        )
    }

    /// Phase 2 Explicit Save with full review-to-save identity binding: `expected_beat_id`,
    /// `expected_tree_sha256` (draft tree), AND `expected_main_tree_sha256` (target `main` tree
    /// so a concurrent `main` advance cannot silently recompose after review!).
    ///
    /// Phase 4 Vertical Slice: routes through `crate::mutation::execute_keep_take` (`KeepTakePlan`).
    #[allow(clippy::too_many_arguments)]
    pub fn live_draft_save_with_full_guards(
        &self,
        session_id: &str,
        ref_name: Option<&str>,
        strategy: Option<&LiveDraftStrategyInput>,
        allow_warnings: bool,
        allow_disk_overwrite: bool,
        regenerate_compiled: bool,
        expected_beat_id: Option<&str>,
        expected_tree_sha256: Option<&str>,
        expected_main_tree_sha256: Option<&str>,
        author: &str,
        label: &str,
    ) -> Result<Value, String> {
        crate::mutation::execute_keep_take(
            self,
            session_id,
            crate::mutation::KeepTakePlan::LiveDraftSave {
                ref_name,
                strategy,
                allow_warnings,
                allow_disk_overwrite,
                regenerate_compiled,
                expected_beat_id,
                expected_tree_sha256,
                expected_main_tree_sha256,
                author,
                label,
            },
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn live_draft_save_with_full_guards_inner(
        &self,
        session_id: &str,
        ref_name: Option<&str>,
        strategy: Option<&LiveDraftStrategyInput>,
        allow_warnings: bool,
        allow_disk_overwrite: bool,
        regenerate_compiled: bool,
        expected_beat_id: Option<&str>,
        expected_tree_sha256: Option<&str>,
        expected_main_tree_sha256: Option<&str>,
        author: &str,
        label: &str,
    ) -> Result<Value, String> {
        let ref_key = ref_name
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(LIVE_BAR_DEFAULT_REF)
            .to_string();
        if ref_key.starts_with("git/") {
            return Err(format!(
                "Imported git branch ref `{ref_key}` is read-only; fork a new `take/...` ref first."
            ));
        }
        let allowed_roots = self.allowed_roots.read().clone().unwrap_or_default();

        let (rev, out_val, events, restored_payload) = {
            let mut guard = self.write_session(session_id)?;
            let s = &mut *guard;
            self.hydrate_persisted_live_draft_if_present(s, &ref_key)?;

            // Acquire the project-level persistence lock BEFORE freshness, generation, and disk
            // application, and hold it through final `head.json` publication so no concurrent
            // session/process can interleave a stale generation during Keep!
            let held_persist_lock = if let Some(root) =
                s.draft_persist_anchor().map(Path::to_path_buf)
            {
                let dir = live_draft_persist_dir(&root);
                let lock = crate::history_engine::persist::acquire_persist_lock(&dir)?;
                self.verify_persisted_generation_for_write(s, &dir)?;
                Some((dir, lock))
            } else {
                None
            };

            if s.is_archive_session() {
                return Err(
                    "Live Draft Keep cannot persist directly into a packed archive (.dotproj/.dotwork); export/save the archive project instead. Your draft Take remains intact."
                        .to_string(),
                );
            }

            // Always validate strategy shape BEFORE any ancestor no-op shortcut, and separate
            // the Take's COMPLETE outstanding pending deletions (`all_ref_pending_deletes`) from
            // the subset selected for this publication (`pending_deletes`) so a scoped Keep NEVER
            // silently discards pending host deletions!
            let picks = build_draft_picks(s, &ref_key, strategy)?;
            let is_full_graph_save = picks
                .iter()
                .all(|p| matches!(p.scope, CommitScope::FullGraph));
            let all_ref_pending_deletes: Vec<String> = s
                .draft_pending_deletes
                .get(&ref_key)
                .map(|set| set.iter().cloned().collect())
                .unwrap_or_default();
            let pending_deletes = pending_deletes_for_picks(s, &ref_key, &picks);

            if let Some(raw_expected_beat) = expected_beat_id {
                let expected = raw_expected_beat.trim();
                if expected.is_empty() {
                    return Err("`expectedBeatId` must not be blank.".to_string());
                }
                let current_beat = s.workspace.history().resolve_ref(&ref_key);
                if current_beat != Some(expected) {
                    return Err(format!(
                        "Draft changed since prepare (expected beat `{expected}`, found `{}`). Please review again before saving.",
                        current_beat.unwrap_or("none")
                    ));
                }
            }
            if let Some(raw_expected_tree) = expected_tree_sha256 {
                let expected_sha = raw_expected_tree.trim();
                if expected_sha.is_empty() {
                    return Err("`expectedTreeSha256` must not be blank.".to_string());
                }
                let current_sha = s
                    .workspace
                    .history()
                    .project_ref(&ref_key)
                    .map(|v| {
                        compute_review_draft_hash(
                            &v.tree_snapshot().compute_hash(),
                            &all_ref_pending_deletes,
                        )
                    });
                if current_sha.as_deref() != Some(expected_sha) {
                    let exp_short = short_hash_prefix(expected_sha);
                    let cur_short = current_sha
                        .as_deref()
                        .map(short_hash_prefix)
                        .unwrap_or_else(|| "none".to_string());
                    return Err(format!(
                        "Draft contents changed since prepare (expected tree `{exp_short}`, found `{cur_short}`). Please review again before saving."
                    ));
                }
            }
            if let Some(raw_expected_main) = expected_main_tree_sha256 {
                let expected_main = raw_expected_main.trim();
                if expected_main.is_empty() {
                    return Err("`expectedMainTreeSha256` must not be blank.".to_string());
                }
                let current_main = s.workspace.history().live_tree_sha256();
                if current_main != expected_main {
                    let exp_short = short_hash_prefix(expected_main);
                    let cur_short = short_hash_prefix(current_main);
                    return Err(format!(
                        "Target `main` changed since prepare (expected tree `{exp_short}`, found `{cur_short}`). Please review again before saving."
                    ));
                }
            }

            // Keep `take_is_ancestor_of_main` strictly about graph ancestry! NEVER pass an
            // ancestor beat into `prepare_composition` (which treats `lca == beat_id` as an exact
            // full-tree rollback of `main`!). When `take_is_ancestor_of_main` is true:
            // - if `pending_deletes` is empty -> safe no-op (delete empty Take).
            // - if `pending_deletes` is non-empty -> publish ONLY `pending_deletes` as a new
            //   undoable `record_disk_delete_checkpoint` on `main`, preserving every newer `main`
            //   file untouched!
            let (take_is_ancestor_of_main, ancestor_unresolved_conflicts) = {
                let h = s.workspace.history();
                if let Some(draft_beat) = h.resolve_ref(&ref_key) {
                    let is_anc = h.lca_beat(h.live_beat_id(), draft_beat).as_deref() == Some(draft_beat);
                    let conflicts =
                        collect_effective_take_unresolved_conflicts(s, &ref_key, draft_beat);
                    (is_anc, conflicts)
                } else {
                    (false, Vec::new())
                }
            };
            // M35 (`P2-02`): Manifest, Prepare, and Keep MUST agree on conflicted ancestor Takes —
            // NEVER silently retire or publish an ancestor Take carrying unresolved metadata conflicts!
            if take_is_ancestor_of_main && !ancestor_unresolved_conflicts.is_empty() {
                return Err(format!(
                    "Save has {} conflict(s): {}",
                    ancestor_unresolved_conflicts.len(),
                    ancestor_unresolved_conflicts
                        .iter()
                        .map(|c| c.reason.as_str())
                        .collect::<Vec<_>>()
                        .join("; ")
                ));
            }
            if take_is_ancestor_of_main && pending_deletes.is_empty() {
                let beat_id = s.workspace.history().live_beat_id().to_string();
                let tree_sha = s.workspace.history().live_tree_sha256().to_string();
                let rev = s.rev;
                // ONLY retire the Take when the COMPLETE outstanding Take intent (including any
                // un-selected pending deletions on a scoped Keep!) is empty!
                let remaining_unsaved_paths = all_ref_pending_deletes.clone();
                let prev_take_abort = s.workspace.history().take_abort_snapshot(&ref_key);
                let prev_side_state = s.snapshot_take_side_state();
                if remaining_unsaved_paths.is_empty() {
                    s.remove_take_side_state(&ref_key);
                    let _ = s.workspace.history_mut().delete_take(&ref_key);
                }
                // P1.2: Pre-commit CAS failure on non-mutating Keep MUST roll back in-memory
                // Take retirement and fail closed (NEVER convert pre-commit failure to ok:true!).
                let persistence_warning = if remaining_unsaved_paths.is_empty() {
                    if let Some((ref dir, ref lock)) = held_persist_lock {
                        match self.persist_live_draft_store_full_with_held_lock(s, dir, lock) {
                            Ok(warn) => warn,
                            Err(err) => {
                                s.workspace
                                    .history_mut()
                                    .rollback_failed_take_commit(prev_take_abort);
                                s.restore_take_side_state(prev_side_state);
                                return Err(format!(
                                    "Failed to persist Take retirement to CAS: {err}"
                                ));
                            }
                        }
                    } else {
                        None
                    }
                } else {
                    None
                };
                let durability_warnings: Vec<String> = persistence_warning.iter().cloned().collect();
                let out = json!({
                    "ok": true,
                    "refName": ref_key,
                    "rev": rev,
                    "beatId": beat_id,
                    "treeSha256": tree_sha,
                    "changedPaths": Vec::<String>::new(),
                    "diskWrittenPaths": Vec::<String>::new(),
                    "remainingUnsavedPaths": remaining_unsaved_paths,
                    "mutated": false,
                    "regenerationWarnings": Vec::<String>::new(),
                    "durabilityWarnings": durability_warnings,
                    "persistenceWarning": persistence_warning,
                });
                (rev, out, Vec::new(), None)
            } else {
            let locked_paths = s
                .reconciler
                .blocking_paths_for_actor(Some(author), now_epoch_ms());
            let (maybe_prepared, planned_changed_paths): (
                Option<crate::history_engine::PreparedCommit>,
                Vec<String>,
            ) =
                if take_is_ancestor_of_main {
                    // Ancestor Take with rehydrated host deletions ONLY: zero graph rollback!
                    let del_locks = crate::history_engine::compose::find_locked_path_conflicts(
                        &pending_deletes,
                        &locked_paths,
                    );
                    if !del_locks.is_empty() {
                        return Err(format!(
                            "Blocked by FieldLock(s): {}",
                            del_locks.join(", ")
                        ));
                    }
                    (None, pending_deletes.clone())
                } else {
                    let mut prepared = prepare_composition(
                        s.workspace.history(),
                        MAIN_REF,
                        &picks,
                        &locked_paths,
                        None,
                    )?;
                    let hydrated_conflicts = s
                        .workspace
                        .history()
                        .resolve_ref(&ref_key)
                        .map(|db| collect_effective_take_unresolved_conflicts(s, &ref_key, db))
                        .unwrap_or_default();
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
                    if !pending_deletes.is_empty() {
                        for del_p in &pending_deletes {
                            if !prepared.changed_paths.contains(del_p) {
                                prepared.changed_paths.push(del_p.clone());
                            }
                        }
                        let del_locks =
                            crate::history_engine::compose::find_locked_path_conflicts(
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
                    match prepared.compatibility {
                        CommitCompatibility::BlockedByLock => {
                            return Err(format!(
                                "Blocked by FieldLock(s): {}",
                                prepared.locked_conflicts.join(", ")
                            ));
                        }
                        CommitCompatibility::HasConflicts => {
                            return Err(format!(
                                "Save has {} conflict(s): {}",
                                prepared.composition_conflicts.len(),
                                prepared
                                    .composition_conflicts
                                    .iter()
                                    .map(|c| c.reason.as_str())
                                    .collect::<Vec<_>>()
                                    .join("; ")
                            ));
                        }
                        CommitCompatibility::NeedsDependencies if !allow_warnings => {
                            return Err(format!(
                                "Missing dependencies: {}",
                                prepared.missing_dependency_paths.join(", ")
                            ));
                        }
                        CommitCompatibility::HasDiagnostics if !allow_warnings => {
                            return Err(format!(
                                "Candidate has {} diagnostic(s).",
                                prepared.diagnostics.len()
                            ));
                        }
                        _ => {}
                    }
                    let paths = prepared.changed_paths.clone();
                    (Some(prepared), paths)
                };

            // Optimistic concurrency guard (governed strictly by `allow_disk_overwrite`, NEVER
            // disabled by accepting diagnostics via `allow_warnings`!):
            // Always fingerprint the actual disk destination. Accept a changed baseline ONLY when
            // a real diverged DAG LCA matches the recorded baseline AND disk still matches the
            // exact `main` tree version consumed by the 3-way AST merge (so an uningested external
            // IDE edit on disk can NEVER be overwritten!).
            let (diverged_lca_fps, main_head_fps): (
                BTreeMap<String, String>,
                BTreeMap<String, String>,
            ) = {
                let h = s.workspace.history();
                let mut lca_map = BTreeMap::new();
                let mut head_map = BTreeMap::new();
                let live_view = h.live_view();
                for ws_path in &planned_changed_paths {
                    let hfp = match live_view.read_bytes(ws_path) {
                        Some(b) => super::sha256_hex(b.as_ref()),
                        None => MISSING_BASELINE_SENTINEL.to_string(),
                    };
                    head_map.insert(ws_path.clone(), hfp);
                }
                if let Some(draft_beat) = h.resolve_ref(&ref_key) {
                    if let Some(lca) = h
                        .lca_beat(h.live_beat_id(), draft_beat)
                        .filter(|lca| lca != h.live_beat_id() && lca != draft_beat)
                    {
                        if let Some(lca_view) = h.project_beat(&lca) {
                            for ws_path in &planned_changed_paths {
                                let fp = match lca_view.read_bytes(ws_path) {
                                    Some(b) => super::sha256_hex(b.as_ref()),
                                    None => MISSING_BASELINE_SENTINEL.to_string(),
                                };
                                lca_map.insert(ws_path.clone(), fp);
                            }
                        }
                    }
                }
                (lca_map, head_map)
            };
            // Reject pending deletion if a collaborator added/modified that exact path in `main`
            // (e.g. via memory-only `write_code_file`), unless `allow_disk_overwrite` is explicit!
            if !pending_deletes.is_empty() && !allow_disk_overwrite {
                let lv = s.workspace.history().live_view();
                for del_p in &pending_deletes {
                    if lv.effective_doc_ref(del_p).is_some() {
                        let rel_label = del_p.strip_prefix("code/").unwrap_or(del_p.as_str());
                        return Err(format!(
                            "Optimistic concurrency conflict: `{rel_label}` was modified on `main` while deletion was pending. Pass allowDiskOverwrite: true to force delete."
                        ));
                    }
                }
            }
            let explicit_deletes: BTreeSet<String> = pending_deletes.iter().cloned().collect();
            let mut expected_prior_fps: BTreeMap<PathBuf, String> = BTreeMap::new();
            if !allow_disk_overwrite {
                // Use the SAME ancestor-walking baseline resolver as Fork & `history_apply(main)`,
                // letting the active ref's refreshed `draft_disk_baselines` take priority so a
                // second scoped Keep on the same file never trips on its own first save!
                let mut resolved_baselines = s
                    .workspace
                    .history()
                    .resolve_ref(&ref_key)
                    .map(|bid| resolve_beat_disk_baselines(s, bid))
                    .unwrap_or_default();
                if let Some(ref_map) = s.draft_disk_baselines.get(&ref_key) {
                    for (k, v) in ref_map {
                        resolved_baselines.insert(k.clone(), v.clone());
                    }
                }
                for ws_path in &planned_changed_paths {
                    let Some(dst) = resolve_ws_path_on_disk_checked(s, ws_path)? else {
                        continue;
                    };
                    let actual_fp = disk_baseline_fingerprint(&dst).map_err(|e| {
                        format!("Optimistic concurrency check failed for `{ws_path}`: {e}")
                    })?;
                    let expected_fp = match resolved_baselines.get(ws_path) {
                        Some(fp) => fp.as_str(),
                        None => {
                            // If a Take was created via generic history API without a recorded disk
                            // baseline, anchor against the Take's diverged fork-point LCA first
                            // (so scoped grafts cannot bypass a collaborator's newer edit on
                            // `main`), falling back to `main`'s tree fingerprint when undiverged!
                            diverged_lca_fps
                                .get(ws_path)
                                .or_else(|| main_head_fps.get(ws_path))
                                .map(String::as_str)
                                .unwrap_or(MISSING_BASELINE_SENTINEL)
                        }
                    };
                    if actual_fp != expected_fp {
                        // ONLY a FullGraph 3-way AST merge incorporates newer `main` edits into the
                        // candidate; element-scoped grafts (`detach`/`fork`/scoped `upstream`)
                        // replace the target component wholesale, so they MUST reject a changed
                        // disk baseline unless `allow_disk_overwrite` is explicitly authorized!
                        let merged_against_exact_disk = is_full_graph_save
                            && ws_path.starts_with("pc/")
                            && diverged_lca_fps.get(ws_path).map(String::as_str)
                                == Some(expected_fp)
                            && main_head_fps.get(ws_path).map(String::as_str)
                                == Some(actual_fp.as_str());
                        if !merged_against_exact_disk {
                            let rel_label = ws_path
                                .strip_prefix("code/")
                                .unwrap_or(ws_path.as_str());
                            return Err(format!(
                                "Optimistic concurrency conflict: `{rel_label}` changed on disk since draft started (expected {}, found {}). Re-stage or pass allowDiskOverwrite: true to overwrite.",
                                short_hash_prefix(expected_fp),
                                short_hash_prefix(&actual_fp)
                            ));
                        }
                    }
                    expected_prior_fps.insert(
                        SessionStore::canonical_or_absolute(&dst),
                        actual_fp,
                    );
                }
            }

            // Pre-validate every destination path (publishable predicate, root containment,
            // duplicate canonical disk targets, and prospective `.pc.tsx`/`.pc.css` companion
            // collisions) via ONE shared planner BEFORE mutating `main`!
            let (validated_non_pc_dsts, pre_existing_companions) =
                prevalidate_main_disk_destinations(
                    s,
                    &planned_changed_paths,
                    &allowed_roots,
                    regenerate_compiled,
                )?;

            let rollback_snap = s.capture_rollback_snapshot();
            let prev_main_beat_id = s.workspace.history().live_beat_id().to_string();
            let pre_keep_main_meta = s.workspace.meta().clone();
            // Capture original Take authored paths AND metadata BEFORE mutating `main` so a scoped
            // Keep can construct a clean residual Take against the NEW `main` without pulling in
            // unrelated main-only edits, resurrecting already-published files, OR dropping residual
            // Take metadata (`P0-4`, `P1-6`)!
            let (pre_keep_take_authored_paths, pre_keep_lca_meta, pre_keep_draft_meta): (
                BTreeSet<String>,
                Option<crate::workspace_store::ProjectMetaState>,
                Option<crate::workspace_store::ProjectMetaState>,
            ) = if !is_full_graph_save {
                let h = s.workspace.history();
                if let (Some(draft_beat), Some(draft_view)) =
                    (h.resolve_ref(&ref_key), h.project_ref(&ref_key))
                {
                    let base_view = h
                        .lca_beat(&prev_main_beat_id, draft_beat)
                        .and_then(|lca| h.project_beat(&lca))
                        .unwrap_or_else(|| h.live_view());
                    let paths = diff_tree_paths(&base_view, &draft_view)
                        .into_iter()
                        .filter_map(|v| v.get("path").and_then(Value::as_str).map(str::to_string))
                        .collect();
                    (
                        paths,
                        Some(base_view.tree_snapshot().meta.clone()),
                        Some(draft_view.tree_snapshot().meta.clone()),
                    )
                } else {
                    (BTreeSet::new(), None, None)
                }
            } else {
                (BTreeSet::new(), None, None)
            };
            let prev_take_abort = s.workspace.history().take_abort_snapshot(&ref_key);
            let prev_side_state = s.snapshot_take_side_state();
            let pre_mutation_tree_sha = s.workspace.history().live_tree_sha256().to_string();
            s.workspace.history_mut().begin_deferred_compaction();
            let res = match maybe_prepared {
                Some(mut prepared) => {
                    // P1-1: Merge explicit pending deletions into `prepared.candidate_ops` BEFORE
                    // `apply_prepared_commit` so a mixed forced Keep removes any memory-only
                    // collaborator doc from `live_docs` inside the SAME beat!
                    if !pending_deletes.is_empty() {
                        let lv = s.workspace.history().live_view();
                        for del_p in &pending_deletes {
                            if lv.effective_doc_ref(del_p).is_some() {
                                prepared.candidate_ops.push(DocOp::Delete {
                                    path: del_p.clone(),
                                });
                            }
                        }
                    }
                    let mut outcome = match crate::history_engine::apply_prepared_commit_with_policy(
                        s.workspace.history_mut(),
                        prepared,
                        author,
                        label,
                        allow_warnings,
                    ) {
                        Ok(o) => o,
                        Err(err) => {
                            s.maybe_auto_compact_and_prune();
                            return Err(err);
                        }
                    };
                    if !outcome.mutated && !pending_deletes.is_empty() {
                        outcome = match s.workspace.history_mut().record_disk_delete_checkpoint(
                            author,
                            label,
                            &pending_deletes,
                        ) {
                            Ok(o) => o,
                            Err(err) => {
                                s.maybe_auto_compact_and_prune();
                                return Err(err);
                            }
                        };
                    } else if !pending_deletes.is_empty() {
                        for del_p in &pending_deletes {
                            if !outcome.changed_paths.contains(del_p) {
                                outcome.changed_paths.push(del_p.clone());
                            }
                        }
                    }
                    outcome
                }
                None => match s.workspace.history_mut().record_disk_delete_checkpoint(
                    author,
                    label,
                    &pending_deletes,
                ) {
                    Ok(o) => o,
                    Err(err) => {
                        s.maybe_auto_compact_and_prune();
                        return Err(err);
                    }
                },
            };
            let rollback_in_memory = |s: &mut super::Session,
                                      rollback_snap: super::commit_pipeline::SessionRollbackSnapshot,
                                      prev_take_abort,
                                      prev_side_state: super::TakeSideStateSnapshot| {
                let _ = s
                    .workspace
                    .history_mut()
                    .rollback_failed_commit_with_undo(rollback_snap.prev_rev, rollback_snap.prev_undo);
                s.workspace
                    .history_mut()
                    .rollback_failed_take_commit(prev_take_abort);
                s.restore_take_side_state(prev_side_state);
                s.designs = rollback_snap.prev_designs;
                s.pc_entries = rollback_snap.prev_pc_entries;
                s.html_cache = rollback_snap.prev_html_cache;
                s.live_html_cache = rollback_snap.prev_live_html_cache;
                s.mount_index = rollback_snap.prev_mount_index;
                s.pc_ast_cache.get_mut().clear();
                s.engine = rollback_snap.prev_engine;
                s.render_module_id = rollback_snap.prev_render_module_id;
                s.active_design_id = rollback_snap.prev_active_design_id;
                s.last_style_id = rollback_snap.prev_last_style_id;
                s.rev = rollback_snap.prev_rev;
                s.restore_session_meta_from_workspace();
                s.maybe_auto_compact_and_prune();
            };

            if res.mutated {
                // P0-6 & P1-1: Prepare & validate the complete post-Keep Take state (including
                // scoped residual Take rebase + strict blob reads + checked `create_take` /
                // `commit_tx_on`) BEFORE touching disk or CAS, so ANY residual failure fails
                // closed with ZERO disk writes and ZERO silently lost residual edits!
                let mut remaining_unsaved_paths: Vec<String> = Vec::new();
                let take_transition_res: Result<(), String> = (|| {
                    if is_full_graph_save {
                        s.remove_take_side_state(&ref_key);
                        let _ = s.workspace.history_mut().delete_take(&ref_key)?;
                    } else {
                        let mut residual_ops: Vec<DocOp> = Vec::new();
                        if let Some(old_draft_view) = s.workspace.history().project_ref(&ref_key) {
                            let new_main_view = s.workspace.history().live_view();
                            for item in diff_tree_paths(&new_main_view, &old_draft_view) {
                                let Some(p) = item.get("path").and_then(Value::as_str) else {
                                    continue;
                                };
                                if !pre_keep_take_authored_paths.contains(p) {
                                    continue;
                                }
                                remaining_unsaved_paths.push(p.to_string());
                                let kind = item
                                    .get("changeKind")
                                    .and_then(Value::as_str)
                                    .unwrap_or("modified");
                                if kind == "removed" {
                                    residual_ops.push(DocOp::Delete {
                                        path: p.to_string(),
                                    });
                                } else if let Some(doc_ref) = old_draft_view.effective_doc_ref(p) {
                                    if doc_ref.kind == crate::workspace_store::DocKind::Text {
                                        let text = old_draft_view
                                            .read_text_strict(p)?
                                            .ok_or_else(|| {
                                                format!("Missing residual text document `{p}`.")
                                            })?;
                                        residual_ops.push(DocOp::PutText {
                                            path: p.to_string(),
                                            content: text,
                                            media_type: Some(doc_ref.media_type.clone()),
                                            retention: Some(doc_ref.retention),
                                        });
                                    } else {
                                        let bytes = old_draft_view
                                            .read_bytes_strict(p)?
                                            .ok_or_else(|| {
                                                format!("Missing residual blob document `{p}`.")
                                            })?;
                                        residual_ops.push(DocOp::PutBlob {
                                            path: p.to_string(),
                                            media_type: Some(doc_ref.media_type.clone()),
                                            bytes: bytes.to_vec(),
                                            retention: Some(doc_ref.retention),
                                        });
                                    }
                                }
                            }
                        }
                        for dp in &all_ref_pending_deletes {
                            if !remaining_unsaved_paths.contains(dp) {
                                remaining_unsaved_paths.push(dp.clone());
                            }
                        }
                        // P0-4 + M26 (`P0-5`, `P0-6`): Compute residual Take metadata via ONE
                        // per-key conflict-preserving 3-way merge helper shared across mutating
                        // and no-op scoped Keeps.
                        let residual_meta = compute_residual_take_meta(
                            pre_keep_lca_meta.as_ref(),
                            pre_keep_draft_meta.as_ref(),
                            &s.workspace.history().live_view().tree_snapshot().meta,
                            &ref_key,
                        );
                        if remaining_unsaved_paths.is_empty() && residual_meta.is_none() {
                            s.draft_disk_baselines.remove(&ref_key);
                            s.draft_pending_deletes.remove(&ref_key);
                            s.draft_requested_scopes.remove(&ref_key);
                            let _ = s.workspace.history_mut().delete_take(&ref_key)?;
                        } else {
                            let remain_set: std::collections::BTreeSet<&str> =
                                remaining_unsaved_paths.iter().map(String::as_str).collect();
                            let mut refreshed_fps: Vec<(String, String)> = Vec::new();
                            {
                                let new_main_view = s.workspace.history().live_view();
                                for saved_path in &res.changed_paths {
                                    if remain_set.contains(saved_path.as_str()) {
                                        let fp = match new_main_view.read_bytes_strict(saved_path)? {
                                            Some(b) => super::sha256_hex(b.as_ref()),
                                            None => MISSING_BASELINE_SENTINEL.to_string(),
                                        };
                                        refreshed_fps.push((saved_path.clone(), fp));
                                    }
                                }
                            }
                            if let Some(ref_map) = s.draft_disk_baselines.get_mut(&ref_key) {
                                ref_map.retain(|k, _| remain_set.contains(k.as_str()));
                                for (p, fp) in &refreshed_fps {
                                    ref_map.insert(p.clone(), fp.clone());
                                }
                            }
                            // P0-6: NEVER discard `create_take` or residual `commit_tx_on` errors!
                            s.workspace.history_mut().create_take(&ref_key, None)?;
                            if !residual_ops.is_empty() || residual_meta.is_some() {
                                let mut residual_tx = WorkspaceTransaction::new(
                                    author,
                                    "user",
                                    "Residual unsaved edits after scoped Keep",
                                );
                                residual_tx.ops = residual_ops;
                                residual_tx.next_meta = residual_meta;
                                s.workspace.history_mut().commit_tx_on(
                                    &ref_key,
                                    residual_tx,
                                    crate::history_engine::BeatKind::Edit,
                                    true,
                                    None,
                                    Vec::new(),
                                    None,
                                )?;
                            }
                            if let Some(tip_bid) =
                                s.workspace.history().resolve_ref(&ref_key).map(str::to_string)
                            {
                                if let Some(ref_map) = s.draft_disk_baselines.get(&ref_key).cloned() {
                                    s.beat_disk_baselines.insert(tip_bid, ref_map);
                                }
                            }
                        }
                    }
                    Ok(())
                })();
                if let Err(err) = take_transition_res {
                    rollback_in_memory(
                        s,
                        rollback_snap,
                        prev_take_abort,
                        prev_side_state,
                    );
                    return Err(format!("Failed to prepare residual draft state: {err}"));
                }

                // C6 (`P1-02`): Run reactors and authorize ALL reactor-induced metadata BEFORE
                // 2PC disk flush, CAS head persistence, and `final_tree_sha` capture so `project.json`,
                // CAS, session mirror, and returned `treeSha256` are 100% atomic and identical!
                {
                    let candidate_meta = s.workspace.meta().clone();
                    s.apply_meta(&candidate_meta);
                    s.rev = s.workspace.rev();
                }
                let report = match s.run_candidate_reactors_and_authorize(
                    &self.reactors,
                    &res.changed_paths,
                    WorkspaceChangeReason::Restore,
                    &pre_keep_main_meta,
                    Some(author),
                    None,
                    true,
                ) {
                    Ok(r) => r,
                    Err(err) => {
                        rollback_in_memory(
                            s,
                            rollback_snap,
                            prev_take_abort,
                            prev_side_state,
                        );
                        return Err(err);
                    }
                };

                // P0.2 + P1-1: Compute unique durable `tx_id` + target CAS generation for 2PC so
                // `disk-tx/pending.json` proves THIS exact transaction committed in CAS!
                static KEEP_TX_SEQ: std::sync::atomic::AtomicU64 =
                    std::sync::atomic::AtomicU64::new(1);
                let tx_id = format!(
                    "keep-{}-{}-{}",
                    std::process::id(),
                    now_epoch_ms(),
                    KEEP_TX_SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
                );
                let cas_commit_marker = match held_persist_lock {
                    Some((ref dir, ref lock)) => {
                        match crate::history_engine::persist::next_head_generation_strict(dir) {
                            Ok(target_gen) => Some(super::DiskTxCasCommitMarker {
                                cas_dir: lock.dir().to_string_lossy().to_string(),
                                target_generation: target_gen,
                                tx_id: tx_id.clone(),
                            }),
                            Err(err) => {
                                rollback_in_memory(
                                    s,
                                    rollback_snap,
                                    prev_take_abort,
                                    prev_side_state,
                                );
                                return Err(err);
                            }
                        }
                    }
                    None => None,
                };

                let (prepared_disk_commit, disk_guard) = match flush_main_commit_to_disk_two_phase(
                    s,
                    &res.changed_paths,
                    &validated_non_pc_dsts,
                    &allowed_roots,
                    regenerate_compiled,
                    Some(&pre_existing_companions),
                    &explicit_deletes,
                    if allow_disk_overwrite {
                        None
                    } else {
                        Some(&expected_prior_fps)
                    },
                    cas_commit_marker,
                    &pre_mutation_tree_sha,
                    &pre_keep_main_meta,
                    held_persist_lock.as_ref().map(|(_, lock)| lock),
                ) {
                    Ok(pair) => pair,
                    Err(err) => {
                        rollback_in_memory(
                            s,
                            rollback_snap,
                            prev_take_abort,
                            prev_side_state,
                        );
                        return Err(err);
                    }
                };

                // M26 (`P0-2`) + C6 (`P1-01`): Derive pre-publish non-`.pc` disk images directly
                // from `disk_guard.verified_priors()` and record host provenance + flushed
                // fingerprints BEFORE persisting CAS `head.json` so restart recovery preserves
                // exact Undo/Redo host-file provenance (rolled back via `prev_side_state` on CAS error!).
                let verified_priors = disk_guard.verified_priors();
                let mut prev_disk_images: BTreeMap<String, (PathBuf, Option<Vec<u8>>)> =
                    BTreeMap::new();
                for (ws_path, dst, _) in &prepared_disk_commit.non_pc_writes {
                    let canon = SessionStore::canonical_or_absolute(dst);
                    let prior = verified_priors.get(&canon).cloned().unwrap_or(None);
                    prev_disk_images.insert(ws_path.clone(), (dst.clone(), prior));
                }
                let new_main_beat_id = s.workspace.history().live_beat_id().to_string();
                commit_post_publish_disk_images(
                    s,
                    &prev_main_beat_id,
                    &new_main_beat_id,
                    prev_disk_images,
                    &prepared_disk_commit.non_pc_writes,
                );
                for (ws_path, _dst, maybe_bytes) in &prepared_disk_commit.non_pc_writes {
                    let fp = match maybe_bytes {
                        Some(b) => sha256_hex(b),
                        None => MISSING_BASELINE_SENTINEL.to_string(),
                    };
                    s.last_disk_flushed_non_pc.insert(ws_path.clone(), fp);
                }

                // Two-store atomic commit point: install CAS `head.json` carrying `tx_id` BEFORE
                // unlinking `disk-tx/pending.json`! If CAS persistence fails BEFORE head rename,
                // conflict-aware roll back BOTH disk AND in-memory state cleanly!
                let cas_warn = if let Some((ref dir, ref lock)) = held_persist_lock {
                    match self.persist_live_draft_store_full_with_held_lock_and_tx(
                        s,
                        dir,
                        lock,
                        Some(&tx_id),
                    ) {
                        Ok(warn) => warn,
                        Err(err) => {
                            let rb_err = match disk_guard.rollback(format!(
                                "Failed to persist CAS draft head after disk staging: {err}"
                            )) {
                                Err(e) => e,
                                Ok(_) => err,
                            };
                            rollback_in_memory(
                                s,
                                rollback_snap,
                                prev_take_abort,
                                prev_side_state,
                            );
                            return Err(rb_err);
                        }
                    }
                } else {
                    None
                };

                // P0.1 + P1.1: CAS head is now installed (single irreversible commit point crossed!).
                // NEVER roll back disk after CAS success! If CAS dir fsync failed (`cas_warn.is_some()`),
                // retain `pending.json` + `pending-priors/`; otherwise unlink `pending.json` without
                // ever rolling back disk on cleanup error!
                let disk_finalize_warn = if held_persist_lock.is_some() {
                    disk_guard.finalize_after_cas_commit(cas_warn.is_none())
                } else {
                    match disk_guard.finalize_disk_only() {
                        Ok(warn) => warn,
                        Err(err) => Some(err),
                    }
                };

                let (written_pc, _removed_pc, disk_written_paths, _written_non_pc) =
                    prepared_disk_commit.commit_session_trackers(s);
                let mut durability_warnings: Vec<String> = Vec::new();
                if let Some(w) = cas_warn {
                    durability_warnings.push(w);
                }
                if let Some(w) = disk_finalize_warn {
                    durability_warnings.push(w);
                }
                let persistence_warning = if durability_warnings.is_empty() {
                    None
                } else {
                    Some(durability_warnings.join("; "))
                };
                let regeneration_warnings: Vec<String> = durability_warnings.clone();

                // Explicit Save (`Keep`) establishes a new clean disk baseline: clear the S1
                // burst ancestor so subsequent editor saves on the same property within 15s are
                // never mistaken for stale-base writes and clobbered back to the saved value.
                for (rel, _) in &written_pc {
                    if let Some(snap) = s.last_flushed_disk_pc.get_mut(rel) {
                        snap.prev_source = None;
                        snap.flushed_at_ms = 0;
                    }
                }

                // Run deferred compaction ONLY AFTER both disk flush AND CAS head persistence finish!
                s.maybe_auto_compact_and_prune();

                let next_meta = s.workspace.meta().clone();
                s.apply_meta(&next_meta);
                // M32 (`P1-04`) + C6 (`P1-02`): Report the actual finalized post-reactor,
                // post-disk-sync `main` beat/tree/rev!
                let final_rev = s.workspace.rev();
                let final_beat_id = Some(s.workspace.history().live_beat_id().to_string());
                let final_tree_sha = s.workspace.history().live_tree_sha256().to_string();
                s.rev = final_rev;
                // M35 (`P0-02`): Route Keep through the single session publication finalizer so
                // reconciler concurrency history + `pc_incarnations` snapshots/tombstones ALWAYS
                // record kept files and metadata at `final_rev`!
                let post_keep_meta = s.workspace.meta().clone();
                let keep_meta_paths = crate::history_engine::compose::collect_meta_changed_field_paths(
                    &pre_keep_main_meta,
                    &post_keep_meta,
                );
                s.record_workspace_publication(
                    final_rev,
                    author,
                    format!("Keep {ref_key}"),
                    &res.changed_paths,
                    &keep_meta_paths,
                );
                let events = report.events;
                let restored_payload = Some(json!({
                    "rev": s.rev,
                    "beatId": final_beat_id,
                    "changedPaths": res.changed_paths,
                }));

                let out = json!({
                    "ok": true,
                    "refName": ref_key,
                    "rev": final_rev,
                    "beatId": final_beat_id,
                    "treeSha256": final_tree_sha,
                    "changedPaths": res.changed_paths,
                    "diskWrittenPaths": disk_written_paths,
                    "remainingUnsavedPaths": remaining_unsaved_paths,
                    "mutated": res.mutated,
                    "regenerationWarnings": regeneration_warnings,
                    "durabilityWarnings": durability_warnings,
                    "persistenceWarning": persistence_warning,
                });
                (s.rev, out, events, restored_payload)
            } else {
                let mut remaining_unsaved_paths: Vec<String> = Vec::new();
                if is_full_graph_save {
                    s.draft_disk_baselines.remove(&ref_key);
                    s.draft_pending_deletes.remove(&ref_key);
                    s.draft_requested_scopes.remove(&ref_key);
                    let _ = s.workspace.history_mut().delete_take(&ref_key);
                } else {
                    if let Some(draft_view) = s.workspace.history().project_ref(&ref_key) {
                        for item in diff_tree_paths(&s.workspace.history().live_view(), &draft_view)
                        {
                            if let Some(p) = item.get("path").and_then(Value::as_str) {
                                remaining_unsaved_paths.push(p.to_string());
                            }
                        }
                    }
                    for dp in &all_ref_pending_deletes {
                        if !remaining_unsaved_paths.contains(dp) {
                            remaining_unsaved_paths.push(dp.clone());
                        }
                    }
                    // M26 (`P0-5`): Check residual metadata via the SAME helper on the scoped
                    // no-op branch so a scoped Keep that is a document no-op NEVER deletes a Take
                    // carrying unpublished metadata edits!
                    let residual_meta = compute_residual_take_meta(
                        pre_keep_lca_meta.as_ref(),
                        pre_keep_draft_meta.as_ref(),
                        &s.workspace.history().live_view().tree_snapshot().meta,
                        &ref_key,
                    );
                    if remaining_unsaved_paths.is_empty() && residual_meta.is_none() {
                        s.draft_disk_baselines.remove(&ref_key);
                        s.draft_pending_deletes.remove(&ref_key);
                        s.draft_requested_scopes.remove(&ref_key);
                        let _ = s.workspace.history_mut().delete_take(&ref_key);
                    }
                }
                // P1.2: Roll back Take retirement cleanly if pre-commit CAS persistence fails!
                let persistence_warning = if let Some((ref dir, ref lock)) = held_persist_lock {
                    match self.persist_live_draft_store_full_with_held_lock(s, dir, lock) {
                        Ok(warn) => warn,
                        Err(err) => {
                            rollback_in_memory(
                                s,
                                rollback_snap,
                                prev_take_abort,
                                prev_side_state,
                            );
                            return Err(format!("Failed to persist Take retirement to CAS: {err}"));
                        }
                    }
                } else {
                    None
                };
                s.maybe_auto_compact_and_prune();
                let durability_warnings: Vec<String> = persistence_warning.iter().cloned().collect();
                let out = json!({
                    "ok": true,
                    "refName": ref_key,
                    "rev": res.rev,
                    "beatId": res.beat_id,
                    "treeSha256": res.tree_sha256,
                    "changedPaths": res.changed_paths,
                    "diskWrittenPaths": Vec::<String>::new(),
                    "remainingUnsavedPaths": remaining_unsaved_paths,
                    "mutated": res.mutated,
                    "regenerationWarnings": Vec::<String>::new(),
                    "durabilityWarnings": durability_warnings,
                    "persistenceWarning": persistence_warning,
                });
                (s.rev, out, Vec::new(), None)
            }
            }
        };

        for ev in events {
            self.emit(session_id, &ev.event_type, rev, ev.payload);
        }
        if let Some(payload) = restored_payload {
            self.emit(session_id, "project_restored", rev, payload);
        }
        self.emit(session_id, "live_draft_saved", rev, out_val.clone());
        Ok(out_val)
    }

    /// Discard the active live-bar Draft Take cleanly (zero disk files touched!).
    /// Discard (revert) a Draft Take cleanly without touching `main` or disk.
    pub fn live_draft_discard(
        &self,
        session_id: &str,
        ref_name: Option<&str>,
    ) -> Result<Value, String> {
        self.live_draft_discard_checked(session_id, ref_name, None, None)
    }

    /// Guarded Discard (P1-9): optionally enforces `expected_beat_id` and
    /// `expected_draft_tree_sha256` (tombstone-inclusive!) before discarding so a stale Revert
    /// click NEVER wipes newer draft work staged concurrently by a collaborator or agent!
    pub fn live_draft_discard_checked(
        &self,
        session_id: &str,
        ref_name: Option<&str>,
        expected_beat_id: Option<&str>,
        expected_draft_tree_sha256: Option<&str>,
    ) -> Result<Value, String> {
        let ref_key = ref_name
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(LIVE_BAR_DEFAULT_REF)
            .to_string();
        if ref_key.starts_with("git/") {
            return Err(format!(
                "Imported git branch ref `{ref_key}` is read-only and cannot be discarded."
            ));
        }
        let (rev, out_val) = {
            let mut guard = self.write_session(session_id)?;
            let s = &mut *guard;
            self.hydrate_persisted_live_draft_if_present(s, &ref_key)?;
            let prev_ref_head = s.workspace.history().resolve_ref(&ref_key).map(str::to_string);
            if let Some(exp_beat) = expected_beat_id {
                let actual_beat = prev_ref_head.as_deref().unwrap_or("");
                if actual_beat != exp_beat {
                    return Err(format!(
                        "Stale discard rejected: draft `{ref_key}` moved to `{actual_beat}` (expected `{exp_beat}`)."
                    ));
                }
            }
            if let Some(exp_tree) = expected_draft_tree_sha256 {
                let pending_dels: Vec<String> = s
                    .draft_pending_deletes
                    .get(&ref_key)
                    .map(|set| set.iter().cloned().collect())
                    .unwrap_or_default();
                let base_draft_tree = s
                    .workspace
                    .history()
                    .project_ref(&ref_key)
                    .map(|v| v.tree_snapshot().compute_hash())
                    .unwrap_or_else(|| s.workspace.history().live_tree_sha256().to_string());
                let actual_tree = compute_review_draft_hash(&base_draft_tree, &pending_dels);
                if actual_tree != exp_tree {
                    return Err(format!(
                        "Stale discard rejected: draft tree hash `{actual_tree}` changed (expected `{exp_tree}`)."
                    ));
                }
            }
            let prev_side_state = s.snapshot_take_side_state();
            let discarded_paths: Vec<String> = {
                let h = s.workspace.history();
                if let Some(draft_view) = h.project_ref(&ref_key) {
                    diff_tree_paths(&h.live_view(), &draft_view)
                        .into_iter()
                        .filter_map(|v| v.get("path").and_then(Value::as_str).map(str::to_string))
                        .collect()
                } else {
                    Vec::new()
                }
            };
            let deleted = s.workspace.history_mut().delete_take(&ref_key)?;
            s.remove_take_side_state(&ref_key);
            let durability_warning = match self.persist_live_draft_store_full(s) {
                Ok(warn) => warn,
                Err(err) => {
                    s.restore_take_side_state(prev_side_state);
                    if let Some(old_beat) = prev_ref_head {
                        let _ = s.workspace.history_mut().create_take(&ref_key, Some(&old_beat));
                    }
                    return Err(format!("Failed to persist live draft discard to disk: {err}"));
                }
            };
            let durability_warnings: Vec<String> = durability_warning.into_iter().collect();
            let out = json!({
                "ok": true,
                "refName": ref_key,
                "deleted": deleted,
                "changedPaths": discarded_paths,
                "mainBeatId": s.workspace.history().live_beat_id(),
                "mainTreeSha256": s.workspace.history().live_tree_sha256(),
                "durabilityWarnings": durability_warnings,
            });
            (s.rev, out)
        };
        self.emit(session_id, "live_draft_discarded", rev, out_val.clone());
        Ok(out_val)
    }

    /// Synchronously ingest an external disk `.pc` edit into the live session so Vite's
    /// `handleHotUpdate` never races the background polling watcher.
    pub fn live_draft_sync_disk_pc(
        &self,
        session_id: &str,
        pc_path: &str,
    ) -> Result<Value, String> {
        let allowed = self.allowed_roots.read().clone().unwrap_or_default();
        let (rel, disk_path) = {
            let guard = self.read_session(session_id)?;
            let s = &*guard;
            let rel = s.normalize_pc_rel(pc_path);
            let Some(canon_full) = s.validate_pc_disk_admission(&rel, &allowed)? else {
                return Ok(json!({ "ok": true, "pcPath": rel, "ingested": false }));
            };
            (rel, canon_full)
        };

        match std::fs::symlink_metadata(&disk_path) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                // M28 (`P1-04`): Explicit disk sync reconciles confirmed deletions too!
                let ingested = self.ingest_external_pc_deletion(session_id, &rel)?;
                return Ok(json!({
                    "ok": true,
                    "pcPath": rel,
                    "deleted": ingested,
                    "ingested": ingested,
                }));
            }
            Ok(m) if !m.is_file() => {
                return Ok(json!({ "ok": true, "pcPath": rel, "ingested": false }));
            }
            Err(e) => {
                return Err(format!("Failed to stat {}: {e}", disk_path.display()));
            }
            Ok(_) => {}
        }
        let content = std::fs::read_to_string(&disk_path)
            .map_err(|e| format!("Failed to read {}: {e}", disk_path.display()))?;
        let ingested = self
            .ingest_external_pc_change(session_id, &rel, &content)?
            .is_some();
        Ok(json!({
            "ok": true,
            "pcPath": rel,
            "ingested": ingested,
        }))
    }

    /// Star Button / Spatial Pin AI Turn: records the pin in `RoomState` and executes a focused
    /// edit strictly against the live-bar Draft Take (`take/live-bar/default`), returning instant
    /// Layer-1 CSS patches + Blast-Radius gate & gallery cards (or queueing cleanly on MCP if no
    /// built-in LLM provider is configured).
    pub async fn live_draft_pin_turn(
        &self,
        session_id: &str,
        prompt: &str,
        target: LivePinTarget,
        ref_name: Option<&str>,
        screenshot_base64: Option<String>,
        author: Option<&str>,
    ) -> Result<Value, String> {
        let clean_prompt = prompt.trim();
        if clean_prompt.is_empty() {
            return Err("Prompt cannot be empty.".to_string());
        }
        let ref_key = ref_name
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(LIVE_BAR_DEFAULT_REF)
            .to_string();
        let author_name = author.unwrap_or("user").to_string();

        // 1. Record pin thread + user message in `s.room` so Live Bar, Studio & MCP stay in sync.
        let (thread_id, target_ws_path, current_source, disk_fp_at_start, project_context, caps) = {
            let mut guard = self.write_session(session_id)?;
            let s = &mut *guard;
            self.hydrate_persisted_live_draft_if_present(s, &ref_key)?;

            let tid = next_room_id("pin");
            let now = now_epoch_ms();
            let anchor_label = target
                .layer_label
                .clone()
                .or_else(|| target.element_name.clone())
                .or_else(|| target.component_name.clone())
                .or_else(|| target.tag_name.clone())
                .unwrap_or_else(|| "Element".to_string());
            let anchor = ThreadAnchor::Html {
                file: target.file.clone().unwrap_or_default(),
                source_file: None,
                component: target.component_name.clone().unwrap_or_default(),
                source_id_hint: target.node_id.clone().or_else(|| target.src_hint.clone()),
                instance_path: target.instance_path.clone(),
                element_label: Some(anchor_label),
                local_uv: [0.5, 0.5],
                world_fallback: [target.x.unwrap_or(0.0), target.y.unwrap_or(0.0)],
                orphaned: false,
            };
            s.room.create_thread(
                Some(tid.clone()),
                Some(anchor),
                Actor::new(&author_name, ParticipantKind::Human, &author_name),
                now,
            );
            let legacy_msg = ConversationMessage {
                id: next_room_id("msg"),
                at_ms: now,
                role: "user".to_string(),
                author: author_name.clone(),
                text: clean_prompt.to_string(),
                source_ids: Vec::new(),
                pc_files_touched: Vec::new(),
                rev: None,
                style_id: None,
                quick_replies: Vec::new(),
            };
            let room_msg = RoomMessage::from_legacy(&tid, &legacy_msg);
            s.room.append_message(room_msg, now);

            let allowed_roots = self.allowed_roots.read().clone().unwrap_or_default();
            let h = s.workspace.history();
            let draft_view = h.project_ref(&ref_key).unwrap_or_else(|| h.live_view());
            let source_map = build_source_map_for_view(&draft_view);
            let resolved_target = resolve_target_ast_context(
                s,
                &draft_view,
                &source_map,
                &target,
                &allowed_roots,
            );
            let resolved_file_from_sm = resolved_target
                .get("file")
                .and_then(Value::as_str)
                .and_then(|f| {
                    if f.trim().ends_with(".pc") {
                        normalize_doc_path(s.parse_pc_rel_path(f).to_workspace_path().as_str()).ok()
                    } else {
                        normalize_ws_path_for_draft(f).ok()
                    }
                });
            let candidate_path = resolved_file_from_sm
                .or_else(|| {
                    target.file.as_deref().and_then(|f| {
                        if f.trim().ends_with(".pc") {
                            normalize_doc_path(s.parse_pc_rel_path(f).to_workspace_path().as_str())
                                .ok()
                        } else {
                            normalize_ws_path_for_draft(f).ok()
                        }
                    })
                })
                .or_else(|| {
                    target
                        .src_hint
                        .as_deref()
                        .and_then(|hint| hint.split(':').next())
                        .and_then(|f| {
                            if f.trim().ends_with(".pc") {
                                normalize_doc_path(
                                    s.parse_pc_rel_path(f).to_workspace_path().as_str(),
                                )
                                .ok()
                            } else {
                                normalize_ws_path_for_draft(f).ok()
                            }
                        })
                })
                .or_else(|| {
                    draft_view
                        .list_pc_rel_paths()
                        .into_iter()
                        .next()
                        .map(|p| format!("pc/{p}"))
                });
            let main_view = h.live_view();
            let read_disk_host_file = |p: &str| -> Option<String> {
                if p.starts_with("pc/") {
                    return None;
                }
                let candidate = resolve_ws_path_on_disk_checked(s, p).ok().flatten()?;
                let canon_cand = SessionStore::canonical_or_absolute(&candidate);
                let inside_root = s.project_root.as_ref().is_some_and(|root| {
                    canon_cand.starts_with(&SessionStore::canonical_or_absolute(root))
                }) || (p.starts_with("engines/")
                    && s.engines_root_dir.as_ref().is_some_and(|er| {
                        canon_cand.starts_with(&SessionStore::canonical_or_absolute(er))
                    }));
                if !inside_root {
                    return None;
                }
                if !allowed_roots.is_empty()
                    && !allowed_roots
                        .iter()
                        .any(|r| canon_cand.starts_with(&SessionStore::canonical_or_absolute(r)))
                {
                    return None;
                }
                std::fs::read_to_string(&candidate).ok()
            };
            let src = candidate_path.as_deref().and_then(|p| {
                // For host (`code/*`) files, if the Take does not yet have a staged draft edit
                // overriding `main`, ALWAYS read live disk first so uncommitted git edits or
                // post-Keep IDE edits are never replaced by a stale `HEAD` / `main` copy!
                let take_has_local_edit =
                    draft_view.read_bytes(p) != main_view.read_bytes(p);
                if !p.starts_with("pc/") && !take_has_local_edit {
                    // When backed by a loose-file project root on disk (not a packed archive),
                    // read strictly from disk so a deleted host file does NOT silently fall back
                    // to a stale workspace `HEAD` copy!
                    if s.project_root.is_some() && !s.is_archive_session() {
                        read_disk_host_file(p)
                    } else {
                        draft_view.read_text(p)
                    }
                } else {
                    draft_view.read_text(p).or_else(|| read_disk_host_file(p))
                }
            });
            let disk_fp_at_start = candidate_path.as_deref().and_then(|p| {
                resolve_ws_path_on_disk(s, p)
                    .and_then(|dst| disk_baseline_fingerprint(&dst).ok())
            });
            let pc_list = draft_view.list_pc_rel_paths();
            let ctx = json!({
                "pcFiles": pc_list,
                "target": &target,
                "resolvedExpression": resolved_target,
            });
            (tid, candidate_path, src, disk_fp_at_start, ctx, self.designer.capabilities())
        };

        self.emit(
            session_id,
            "live_draft_pin_started",
            0,
            json!({
                "threadId": thread_id,
                "refName": ref_key,
                "prompt": clean_prompt,
                "target": target,
            }),
        );

        // 2. If no built-in LLM provider is configured, leave the pin open for MCP / external agents.
        if !caps.ready {
            return Ok(json!({
                "ok": true,
                "mode": "mcp_queued",
                "threadId": thread_id,
                "refName": ref_key,
                "designerReady": false,
                "reply": "Pin queued on WorkspaceChannel for your connected coding agent (MCP).",
            }));
        }

        let Some(ws_path) = target_ws_path else {
            return Ok(json!({
                "ok": true,
                "mode": "mcp_queued",
                "threadId": thread_id,
                "refName": ref_key,
                "designerReady": true,
                "reply": "Pinned element has no editable workspace file mapped yet; queued for external coding agent.",
            }));
        };
        let Some(file_content) = current_source else {
            return Ok(json!({
                "ok": true,
                "mode": "mcp_queued",
                "threadId": thread_id,
                "refName": ref_key,
                "designerReady": true,
                "reply": format!("Target file `{ws_path}` is outside the workspace TreeView; queued for external coding agent."),
            }));
        };

        // 3. Call the DesignerProvider strictly in draft mode (JSON response with full updated file).
        let is_pc = ws_path.ends_with(".pc");
        let system_prompt = if is_pc {
            "You are Dotwork Live Designer editing a Paperclip (.pc) file inside an in-memory live Draft Take.\n\
             Return ONLY valid JSON: {\"reply\": \"short 1-sentence summary\", \"content\": \"<complete updated .pc file>\", \"scope\": \"instance\" | \"component\" | \"system\"}.\n\
             Preserve existing component names, props, imports, and valid Paperclip syntax. Never drop unrelated components."
        } else {
            "You are Dotwork Live Designer editing a UI source file inside an in-memory live Draft Take.\n\
             Prefer surgical patches: return ONLY valid JSON: {\"reply\": \"short 1-sentence summary\", \"edits\": [{\"find\": \"exact existing snippet\", \"replace\": \"updated snippet\"}], \"scope\": \"instance\" | \"component\" | \"system\"} (or \"content\" for small files).\n\
             Preserve exports, types, and surrounding application logic."
        };
        let user_prompt = format!(
            "Target element metadata:\n{}\n\nFile `{ws_path}` current source:\n```\n{file_content}\n```\n\nUser request: {clean_prompt}",
            serde_json::to_string_pretty(&project_context).unwrap_or_default()
        );
        let images: Vec<VisionImageInput> = screenshot_base64
            .filter(|b| !b.trim().is_empty())
            .map(|data_base64| VisionImageInput {
                mime_type: "image/png".to_string(),
                data_base64,
            })
            .into_iter()
            .collect();

        let ai_val = match self
            .designer
            .vision_json(system_prompt, &user_prompt, &images)
            .await
        {
            Ok(v) => v,
            Err(err) => {
                return Ok(json!({
                    "ok": false,
                    "mode": "error",
                    "threadId": thread_id,
                    "refName": ref_key,
                    "error": err,
                }));
            }
        };

        let reply = ai_val
            .get("reply")
            .and_then(Value::as_str)
            .unwrap_or("Updated live draft.")
            .to_string();
        let next_content = if let Some(edits_val) = ai_val.get("edits") {
            // P2.5: Explicit `"edits": null` MUST fail closed rather than falling through to
            // whole-file `content` replacement (distinguish omitted vs malformed!).
            let Some(edits_arr) = edits_val.as_array() else {
                return Ok(json!({
                    "ok": false,
                    "mode": "error",
                    "threadId": thread_id,
                    "refName": ref_key,
                    "reply": reply,
                    "error": "Designer `edits` field must be an array.",
                }));
            };
            if edits_arr.is_empty() {
                return Ok(json!({
                    "ok": false,
                    "mode": "error",
                    "threadId": thread_id,
                    "refName": ref_key,
                    "reply": reply,
                    "error": "Designer `edits` array must not be empty.",
                }));
            }
            let mut patched = file_content.clone();
            for (idx, ed) in edits_arr.iter().enumerate() {
                let Some(find) = ed.get("find").and_then(Value::as_str).filter(|s| !s.is_empty()) else {
                    return Ok(json!({
                        "ok": false,
                        "mode": "error",
                        "threadId": thread_id,
                        "refName": ref_key,
                        "reply": reply,
                        "error": format!("Designer edit #{idx} is missing a non-empty `find` string."),
                    }));
                };
                let Some(replace) = ed.get("replace").and_then(Value::as_str) else {
                    return Ok(json!({
                        "ok": false,
                        "mode": "error",
                        "threadId": thread_id,
                        "refName": ref_key,
                        "reply": reply,
                        "error": format!("Designer edit #{idx} is missing a `replace` string."),
                    }));
                };
                let match_count = patched.matches(find).count();
                if match_count == 0 {
                    return Ok(json!({
                        "ok": false,
                        "mode": "error",
                        "threadId": thread_id,
                        "refName": ref_key,
                        "reply": reply,
                        "error": format!("Designer edit #{idx} did not match current file content."),
                    }));
                }
                if match_count > 1 {
                    return Ok(json!({
                        "ok": false,
                        "mode": "error",
                        "threadId": thread_id,
                        "refName": ref_key,
                        "reply": reply,
                        "error": format!("Designer edit #{idx} matched {match_count} locations ambiguously; provide more context."),
                    }));
                }
                patched = patched.replacen(find, replace, 1);
            }
            Some(patched)
        } else {
            None
        }
        .or_else(|| {
            ai_val
                .get("content")
                .and_then(Value::as_str)
                .map(str::to_string)
        })
        .or_else(|| {
            ai_val
                .as_str()
                .and_then(extract_pc_code_block)
        });

        let Some(updated_src) = next_content.filter(|s| !s.trim().is_empty()) else {
            return Ok(json!({
                "ok": false,
                "mode": "error",
                "threadId": thread_id,
                "refName": ref_key,
                "reply": reply,
                "error": "Designer returned no updated file content.",
            }));
        };

        let req_scope = match (
            target.file.as_deref(),
            target.component_name.as_deref(),
            ai_val.get("scope").and_then(Value::as_str),
        ) {
            (Some(f), Some(c), Some("instance") | None) => Some(RequestedScope::InstanceOnly {
                file: self.normalize_session_pc_rel(session_id, f),
                component_name: c.to_string(),
            }),
            (Some(f), Some(c), Some("component")) => Some(RequestedScope::Component {
                file: self.normalize_session_pc_rel(session_id, f),
                component_name: c.to_string(),
            }),
            _ => Some(RequestedScope::SystemWide),
        };

        // Guard against overlapping AI pin turns or mid-flight IDE edits atomically under the
        // staging write lock (verifies BOTH in-session Take view AND live disk fingerprint!).
        let mut expected_base_hashes = BTreeMap::new();
        expected_base_hashes.insert(ws_path.clone(), super::sha256_hex(file_content.as_bytes()));
        let mut expected_disk_fps = BTreeMap::new();
        if let Some(fp) = disk_fp_at_start {
            expected_disk_fps.insert(ws_path.clone(), fp);
        }

        let staged = match self.live_draft_stage_files_checked(
            session_id,
            Some(&ref_key),
            vec![(ws_path.clone(), updated_src)],
            Vec::new(),
            "designer",
            &format!("Pin: {}", clean_prompt.chars().take(48).collect::<String>()),
            req_scope.as_ref(),
            Some(&expected_base_hashes),
            if expected_disk_fps.is_empty() {
                None
            } else {
                Some(&expected_disk_fps)
            },
        ) {
            Ok(v) => v,
            Err(err) => {
                return Ok(json!({
                    "ok": false,
                    "mode": "error",
                    "threadId": thread_id,
                    "refName": ref_key,
                    "error": err,
                }));
            }
        };

        // Mirror assistant reply into the pin thread.
        {
            if let Some(mut s) = self.try_write_session(session_id) {
                let now = now_epoch_ms();
                let legacy_msg = ConversationMessage {
                    id: next_room_id("msg"),
                    at_ms: now,
                    role: "assistant".to_string(),
                    author: "Designer".to_string(),
                    text: reply.clone(),
                    source_ids: Vec::new(),
                    pc_files_touched: Vec::new(),
                    rev: None,
                    style_id: None,
                    quick_replies: Vec::new(),
                };
                let room_msg = RoomMessage::from_legacy(&thread_id, &legacy_msg);
                s.room.append_message(room_msg, now);
            }
        }

        let mut merged = staged;
        if let Some(obj) = merged.as_object_mut() {
            obj.insert("mode".to_string(), json!("applied"));
            obj.insert("threadId".to_string(), json!(thread_id));
            obj.insert("reply".to_string(), json!(reply));
        }
        Ok(merged)
    }
}
