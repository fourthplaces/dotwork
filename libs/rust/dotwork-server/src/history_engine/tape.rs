//! Stateless content-addressed HTML compile cache, bidirectional `PatchTapeWindow`,
//! derived `changed_virt_ids` spotlight & `visual_magnitude` pacing, and `ActiveSourceMux`.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::Arc;

use paperclip::semantic::normalize_path;
use paperclip::{HttpUrlAssetResolver, ParsedDocCache, PcGraph};
use paperclip_html::{diff_html, lower_html_css_with_options, HtmlCssOutput, HtmlLowerOptions, HtmlPatch};
use serde::{Deserialize, Serialize};

use crate::dotproj::sha256_hex;
use crate::workspace_store::WorkspaceReader;

use super::store::{GraphHistoryStore, TreeView};

// ═════════════════════════════════════════════════════════════════════════════
// 4. Stateless Content-Addressed Compile Cache, Bidirectional PatchTape & Mux
// ═════════════════════════════════════════════════════════════════════════════

/// Shared stateless compile cache keyed by BOTH `(canvas_rel, tree_sha256)` AND the exact
/// transitive dependency closure `(canvas_rel, dep_closure_sha256)` — so beats touching
/// unrelated files in a large project hit cache in ~100ns with ZERO re-parse & ZERO re-lower!
#[derive(Default)]
pub struct HtmlCompileCache {
    ast_cache: ParsedDocCache,
    /// Optional content-addressed blob base URL (e.g. `"/api/dotwork/sessions/s1/history/blob"`)
    /// so historical & live assets resolve to immutable `{blob_base}/{sha256}?name={key}` URLs!
    blob_base_url: Option<String>,
    /// Fast exact hit when revisiting the exact same tree hash.
    outputs: HashMap<(String, String), Arc<HtmlCssOutput>>,
    /// Dependency-closure cache: `(canvas_rel, dep_closure_sha256) -> compiled output`.
    dep_outputs: HashMap<(String, String), Arc<HtmlCssOutput>>,
    /// Known transitive `.pc` workspace paths for each canvas (e.g. `["pc/pages/home.pc", "pc/tokens/theme.pc"]`).
    known_dep_paths: HashMap<String, Vec<String>>,
    pub compile_hits: usize,
    pub compile_misses: usize,
    pub dep_closure_hits: usize,
}

impl HtmlCompileCache {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with_blob_base_url(mut self, blob_base_url: impl Into<String>) -> Self {
        self.blob_base_url = Some(blob_base_url.into());
        self
    }

    fn build_view_asset_resolver(&self, view: &TreeView<'_>) -> Option<HttpUrlAssetResolver> {
        let blob_base = self.blob_base_url.as_deref()?;
        let mut entries: Vec<(String, String)> = Vec::new();
        for (ws_path, doc) in view.list_prefix("assets/") {
            let rel = ws_path.strip_prefix("assets/").unwrap_or(&ws_path);
            entries.push((rel.to_string(), doc.sha256.clone()));
            entries.push((ws_path, doc.sha256.clone()));
        }
        Some(HttpUrlAssetResolver::new(blob_base, None).with_blob_hashes(blob_base, entries))
    }

    fn compute_dep_fingerprint(view: &TreeView<'_>, ws_paths: &[String]) -> Option<String> {
        let mut acc = String::with_capacity(ws_paths.len() * 72 + 128);
        for ws_p in ws_paths {
            let doc = view.effective_doc_ref(ws_p)?;
            acc.push_str(ws_p);
            acc.push(':');
            acc.push_str(&doc.sha256);
            acc.push('\n');
        }
        // Fold `assets/` & `code/` hashes so overwritten images or edited scripts always invalidate!
        for (p, doc) in view.list_prefix("assets/") {
            acc.push_str(&p);
            acc.push(':');
            acc.push_str(&doc.sha256);
            acc.push('\n');
        }
        for (p, doc) in view.list_prefix("code/") {
            acc.push_str(&p);
            acc.push(':');
            acc.push_str(&doc.sha256);
            acc.push('\n');
        }
        Some(sha256_hex(acc.as_bytes()))
    }

    pub fn compile_tree(
        &mut self,
        view: &TreeView<'_>,
        tree_sha256: &str,
        canvas_rel: &str,
    ) -> Result<Arc<HtmlCssOutput>, String> {
        let norm = normalize_path(canvas_rel);
        let key = (norm.clone(), tree_sha256.to_string());
        if let Some(cached) = self.outputs.get(&key) {
            self.compile_hits += 1;
            return Ok(cached.clone());
        }
        // Fast path: check if this canvas's transitive `.pc` + asset + script closure is unchanged!
        if let Some(dep_paths) = self.known_dep_paths.get(&norm) {
            if let Some(dep_fp) = Self::compute_dep_fingerprint(view, dep_paths) {
                if let Some(cached) = self.dep_outputs.get(&(norm.clone(), dep_fp)) {
                    self.compile_hits += 1;
                    self.dep_closure_hits += 1;
                    self.outputs.insert(key, cached.clone());
                    return Ok(cached.clone());
                }
            }
        }
        self.compile_misses += 1;
        let graph = PcGraph::load_cached(&norm, view, &mut self.ast_cache)?;
        let resolver = self.build_view_asset_resolver(view);
        let lowered = if let Some(ref r) = resolver {
            let opts = HtmlLowerOptions {
                asset_resolver: r,
                preview_mode: true,
                ..Default::default()
            };
            lower_html_css_with_options(&graph, &opts)?
        } else {
            let opts = HtmlLowerOptions {
                preview_mode: true,
                ..Default::default()
            };
            lower_html_css_with_options(&graph, &opts)?
        };
        let out = Arc::new(lowered);
        let dep_paths: Vec<String> = graph
            .documents
            .keys()
            .map(|rel| {
                if rel.starts_with("pc/") {
                    rel.clone()
                } else {
                    format!("pc/{rel}")
                }
            })
            .collect();
        if let Some(dep_fp) = Self::compute_dep_fingerprint(view, &dep_paths) {
            self.dep_outputs.insert((norm.clone(), dep_fp), out.clone());
        }
        self.known_dep_paths.insert(norm, dep_paths);
        self.outputs.insert(key, out.clone());
        Ok(out)
    }

    /// Compile an uncached overlay/spliced `TreeView` directly (e.g. Element Time Machine).
    pub fn compile_ephemeral(
        &mut self,
        view: &TreeView<'_>,
        canvas_rel: &str,
    ) -> Result<Arc<HtmlCssOutput>, String> {
        let norm = normalize_path(canvas_rel);
        let graph = PcGraph::load_cached(&norm, view, &mut self.ast_cache)?;
        let resolver = self.build_view_asset_resolver(view);
        let lowered = if let Some(ref r) = resolver {
            let opts = HtmlLowerOptions {
                asset_resolver: r,
                preview_mode: true,
                ..Default::default()
            };
            lower_html_css_with_options(&graph, &opts)?
        } else {
            let opts = HtmlLowerOptions {
                preview_mode: true,
                ..Default::default()
            };
            lower_html_css_with_options(&graph, &opts)?
        };
        Ok(Arc::new(lowered))
    }
}

/// Extract normalized `code/*` script path -> content SHA-256 map from a `TreeView` so
/// backing controllers remount strictly on content hash changes (zero ESM leaks).
pub fn collect_view_script_hashes(view: &TreeView<'_>) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    for (ws_path, doc) in view.list_prefix("code/") {
        let rel = ws_path.strip_prefix("code/").unwrap_or(&ws_path).to_string();
        out.insert(rel, doc.sha256.clone());
    }
    out
}

/// One step in a client-local bidirectional [`PatchTapeWindow`].
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum PatchTapeStep {
    /// Adjacent beats on the same canvas: `< 0.3ms` synchronous `fwd`/`rev` replay.
    Incremental {
        from_beat_id: String,
        to_beat_id: String,
        fwd: Vec<HtmlPatch>,
        rev: Vec<HtmlPatch>,
        /// Exact `virt_id`s touched in `fwd` (powers live Stage change-spotlighting!).
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        changed_virt_ids: Vec<String>,
        /// Weighted magnitude score of visual/structural edits (powers smart timelapse pacing!).
        #[serde(default)]
        visual_magnitude: u32,
        /// Backing `code/*` script hashes at `to_beat_id` (only emitted when scripts changed!).
        #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
        script_hashes: BTreeMap<String, String>,
    },
    /// Create/delete or engine boundary where full payload hydration is cleaner.
    Snapshot {
        from_beat_id: String,
        to_beat_id: String,
        to_output: Option<HtmlCssOutput>,
        from_output: Option<HtmlCssOutput>,
        #[serde(default)]
        visual_magnitude: u32,
        #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
        script_hashes: BTreeMap<String, String>,
    },
}

fn node_virt_id(node: &paperclip_html::HtmlNode) -> Option<String> {
    match node {
        paperclip_html::HtmlNode::Element { virt_id, .. }
        | paperclip_html::HtmlNode::Text { virt_id, .. }
        | paperclip_html::HtmlNode::MountedTarget { virt_id, .. } => Some(virt_id.clone()),
        paperclip_html::HtmlNode::SlotStart { owner_virt_id, .. } => owner_virt_id.clone(),
        paperclip_html::HtmlNode::SlotEnd { .. } => None,
    }
}

fn nth_html_root(out: &HtmlCssOutput, frame_idx: usize) -> Option<&paperclip_html::HtmlNode> {
    if frame_idx < out.components.len() {
        Some(&out.components[frame_idx].root)
    } else {
        out.frames
            .get(frame_idx - out.components.len())
            .map(|(_, n)| n)
    }
}

fn resolve_virt_id_at_path(
    out: &HtmlCssOutput,
    frame_idx: usize,
    path: &[usize],
) -> Option<String> {
    let mut cur = nth_html_root(out, frame_idx)?;
    for &idx in path {
        match cur {
            paperclip_html::HtmlNode::Element { children, .. } => {
                cur = children.get(idx)?;
            }
            _ => return node_virt_id(cur),
        }
    }
    node_virt_id(cur)
}

/// Pure, zero-compile spotlight & timelapse pacing extractor straight from `HtmlPatch`es.
pub fn extract_patch_spotlight(
    prev_out: &HtmlCssOutput,
    next_out: &HtmlCssOutput,
    patches: &[HtmlPatch],
) -> (Vec<String>, u32) {
    let mut virt_ids: BTreeSet<String> = BTreeSet::new();
    let mut magnitude: u32 = 0;

    for p in patches {
        match p {
            HtmlPatch::SetRootTokens { tokens } => {
                magnitude = magnitude.saturating_add(2 * tokens.len().max(1) as u32);
            }
            HtmlPatch::InsertCssRule { .. }
            | HtmlPatch::DeleteCssRule { .. }
            | HtmlPatch::ReplaceCssRule { .. } => {
                magnitude = magnitude.saturating_add(2);
            }
            HtmlPatch::AddFrame { node, .. } => {
                if let Some(vid) = node_virt_id(node) {
                    virt_ids.insert(vid);
                }
                magnitude = magnitude.saturating_add(10);
            }
            HtmlPatch::RemoveFrame { index } => {
                if let Some(root) = nth_html_root(prev_out, *index) {
                    if let Some(vid) = node_virt_id(root) {
                        virt_ids.insert(vid);
                    }
                }
                magnitude = magnitude.saturating_add(10);
            }
            HtmlPatch::UpdateFrameBounds { index, .. } => {
                if let Some(root) = nth_html_root(next_out, *index) {
                    if let Some(vid) = node_virt_id(root) {
                        virt_ids.insert(vid);
                    }
                }
                magnitude = magnitude.saturating_add(3);
            }
            HtmlPatch::SetAttr { frame, path, .. }
            | HtmlPatch::SetClass { frame, path, .. }
            | HtmlPatch::SetText { frame, path, .. } => {
                if let Some(vid) = resolve_virt_id_at_path(next_out, *frame, path) {
                    virt_ids.insert(vid);
                }
                magnitude = magnitude.saturating_add(1);
            }
            HtmlPatch::InsertChild {
                frame,
                parent_path,
                node,
                ..
            } => {
                if let Some(vid) = node_virt_id(node)
                    .or_else(|| resolve_virt_id_at_path(next_out, *frame, parent_path))
                {
                    virt_ids.insert(vid);
                }
                magnitude = magnitude.saturating_add(5);
            }
            HtmlPatch::RemoveChild {
                frame,
                parent_path,
                index,
            } => {
                let mut child_path = parent_path.clone();
                child_path.push(*index);
                if let Some(vid) = resolve_virt_id_at_path(prev_out, *frame, &child_path)
                    .or_else(|| resolve_virt_id_at_path(prev_out, *frame, parent_path))
                {
                    virt_ids.insert(vid);
                }
                magnitude = magnitude.saturating_add(5);
            }
            HtmlPatch::ReplaceNode { frame, path, node } => {
                if let Some(vid) = node_virt_id(node)
                    .or_else(|| resolve_virt_id_at_path(next_out, *frame, path))
                {
                    virt_ids.insert(vid);
                }
                magnitude = magnitude.saturating_add(5);
            }
            HtmlPatch::UpdateMount {
                virt_id,
                frame,
                path,
                ..
            } => {
                if !virt_id.is_empty() {
                    virt_ids.insert(virt_id.clone());
                } else if let Some(vid) = resolve_virt_id_at_path(next_out, *frame, path) {
                    virt_ids.insert(vid);
                }
                magnitude = magnitude.saturating_add(3);
            }
        }
    }

    (virt_ids.into_iter().collect(), magnitude)
}

/// Windowed bidirectional patch tape shipped once to the client on entering History Mode.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PatchTapeWindow {
    pub canvas_path: String,
    pub beat_ids: Vec<String>,
    pub initial_beat_id: String,
    pub initial_output: Option<HtmlCssOutput>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub initial_script_hashes: BTreeMap<String, String>,
    pub steps: Vec<PatchTapeStep>,
}

/// Build a bidirectional [`PatchTapeWindow`] across `beat_ids` for `canvas_rel` (following
/// `HistoryOp::Move` lineage when `canvas_rel` was moved across beats!).
pub fn build_patch_tape(
    store: &GraphHistoryStore,
    cache: &mut HtmlCompileCache,
    canvas_rel: &str,
    beat_ids: &[String],
) -> Result<PatchTapeWindow, String> {
    if beat_ids.is_empty() {
        return Err("Cannot build PatchTapeWindow from empty beat_ids".to_string());
    }
    let head_id = store.live_beat_id();
    let head_ws_path = if canvas_rel.starts_with("pc/") {
        canvas_rel.to_string()
    } else {
        format!("pc/{}", normalize_path(canvas_rel))
    };

    let mut compiled: Vec<Option<Arc<HtmlCssOutput>>> = Vec::with_capacity(beat_ids.len());
    let mut beat_scripts: Vec<BTreeMap<String, String>> = Vec::with_capacity(beat_ids.len());
    for bid in beat_ids {
        let beat = store
            .get_beat(bid)
            .ok_or_else(|| format!("Unknown beat `{bid}`"))?;
        let view = store
            .project_beat(bid)
            .ok_or_else(|| format!("Missing tree for beat `{bid}`"))?;
        beat_scripts.push(collect_view_script_hashes(&view));
        let historical_ws_path = store.trace_path_lineage(head_id, bid, &head_ws_path);
        let rel = historical_ws_path
            .strip_prefix("pc/")
            .unwrap_or(&historical_ws_path);
        if view.exists(&historical_ws_path) && beat.render_ok {
            match cache.compile_tree(&view, &beat.tree_sha256, rel) {
                Ok(out) => compiled.push(Some(out)),
                Err(_) => compiled.push(None),
            }
        } else {
            compiled.push(None);
        }
    }

    const KEYFRAME_STRIDE: usize = 64;
    let use_periodic_keyframes = beat_ids.len() > KEYFRAME_STRIDE * 2;
    let mut steps = Vec::with_capacity(beat_ids.len().saturating_sub(1));
    for i in 1..beat_ids.len() {
        let from_id = beat_ids[i - 1].clone();
        let to_id = beat_ids[i].clone();
        let scripts_changed = beat_scripts[i - 1] != beat_scripts[i];
        let step_script_hashes = if scripts_changed {
            beat_scripts[i].clone()
        } else {
            BTreeMap::new()
        };
        match (&compiled[i - 1], &compiled[i]) {
            (Some(prev_out), Some(next_out)) => {
                // O(1) zero-diff short-circuit when both beats share the exact same cached Arc output!
                let (fwd, rev) = if Arc::ptr_eq(prev_out, next_out) {
                    (Vec::new(), Vec::new())
                } else {
                    (diff_html(prev_out, next_out), diff_html(next_out, prev_out))
                };
                let (changed_virt_ids, mut visual_magnitude) = if fwd.is_empty() {
                    (Vec::new(), 0)
                } else {
                    extract_patch_spotlight(prev_out, next_out, &fwd)
                };
                if scripts_changed {
                    visual_magnitude = visual_magnitude.saturating_add(4);
                }
                if use_periodic_keyframes && i % KEYFRAME_STRIDE == 0 {
                    // Periodic keyframe snapshot guarantees O(1) random-access jumps across 1,000+ beat reels!
                    steps.push(PatchTapeStep::Snapshot {
                        from_beat_id: from_id,
                        to_beat_id: to_id,
                        to_output: Some((**next_out).clone()),
                        from_output: Some((**prev_out).clone()),
                        visual_magnitude,
                        script_hashes: beat_scripts[i].clone(),
                    });
                } else {
                    steps.push(PatchTapeStep::Incremental {
                        from_beat_id: from_id,
                        to_beat_id: to_id,
                        fwd,
                        rev,
                        changed_virt_ids,
                        visual_magnitude,
                        script_hashes: step_script_hashes,
                    });
                }
            }
            (prev_opt, next_opt) => {
                steps.push(PatchTapeStep::Snapshot {
                    from_beat_id: from_id,
                    to_beat_id: to_id,
                    to_output: next_opt.as_ref().map(|o| (**o).clone()),
                    from_output: prev_opt.as_ref().map(|o| (**o).clone()),
                    visual_magnitude: 100,
                    script_hashes: beat_scripts[i].clone(),
                });
            }
        }
    }

    Ok(PatchTapeWindow {
        canvas_path: normalize_path(canvas_rel),
        beat_ids: beat_ids.to_vec(),
        initial_beat_id: beat_ids[0].clone(),
        initial_output: compiled[0].as_ref().map(|o| (**o).clone()),
        initial_script_hashes: beat_scripts[0].clone(),
        steps,
    })
}

/// Per-viewer [`ActiveSourceMux`] switching cleanly between `Committed` and `Draft(T)` (or
/// `ElementTimeMachine(T, element_id)`), always emitting minimal patches `diff(Displayed → Next)`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ActiveGraphSource {
    Committed,
    Draft {
        beat_id: String,
    },
    ElementTimeMachine {
        beat_id: String,
        head_file: String,
        element_id: String,
    },
}

