//! `target html` adapter backed by [`crate::history_engine::HtmlCompileCache`] (dependency-closure
//! fast-path + `<Mount>` content-addressed artifact hashing + isolated single-component framing).

use std::collections::BTreeMap;
use std::sync::Arc;

use paperclip::semantic::normalize_path;
use paperclip_html::{diff_html, HtmlCssOutput, HtmlPatch, PatchedHtmlState};

use crate::dotproj::sha256_hex;
use crate::history_engine::{GraphHistoryStore, HtmlCompileCache, TreeView};
use crate::workspace_store::WorkspaceReader;

use super::{to_ws_pc_path, TargetPatchAdapter};

// ═════════════════════════════════════════════════════════════════════════════
// 2. Concrete Adapter A — `HtmlTargetAdapter` (`target html` + `<Mount>` hashes)
// ═════════════════════════════════════════════════════════════════════════════

#[derive(Debug, Clone, PartialEq)]
pub struct HtmlAdapterState {
    pub dom: PatchedHtmlState,
    pub output: Arc<HtmlCssOutput>,
    /// Content-addressed `<Mount>` artifact hashes keyed by `virt_id` (prevents WebGL thrashing).
    pub mount_artifact_hashes: BTreeMap<String, String>,
}

#[derive(Debug, Clone)]
pub struct HtmlAdapterPatch {
    pub html_patches: Vec<HtmlPatch>,
    pub next_output: Arc<HtmlCssOutput>,
    pub mounts_updated: BTreeMap<String, String>,
    pub mounts_removed: Vec<String>,
}

#[derive(Default)]
pub struct HtmlTargetAdapter {
    pub cache: HtmlCompileCache,
}

impl HtmlTargetAdapter {
    pub fn new() -> Self {
        Self::default()
    }
}

impl TargetPatchAdapter for HtmlTargetAdapter {
    type State = HtmlAdapterState;
    type Patch = HtmlAdapterPatch;

    fn target_id(&self) -> &str {
        "html"
    }

    fn project_state(
        &mut self,
        _store: &GraphHistoryStore,
        view: &TreeView<'_>,
        _beat_id: &str,
        tree_sha256: &str,
        canvas_rel: &str,
    ) -> Result<Self::State, String> {
        let norm = normalize_path(canvas_rel);
        let output = if tree_sha256.starts_with("splice:") || tree_sha256.starts_with("candidate:")
        {
            self.cache.compile_ephemeral(view, &norm)?
        } else {
            self.cache.compile_tree(view, tree_sha256, &norm)?
        };
        let dom = PatchedHtmlState::from_output(&output);
        let mut mount_artifact_hashes = BTreeMap::new();
        collect_mount_hashes(&dom.frames, view, &mut mount_artifact_hashes);
        Ok(HtmlAdapterState {
            dom,
            output,
            mount_artifact_hashes,
        })
    }

    /// Paperclip-style isolated single-component frame: keeps ALL `:root` tokens & CSS rules
    /// and isolates `components` strictly to `component_name` (zero unrelated sibling frames!).
    fn project_isolated_component(
        &mut self,
        store: &GraphHistoryStore,
        view: &TreeView<'_>,
        beat_id: &str,
        tree_sha256: &str,
        canvas_rel: &str,
        component_name: &str,
    ) -> Result<Self::State, String> {
        let full = self.project_state(store, view, beat_id, tree_sha256, canvas_rel)?;
        let mut isolated = (*full.output).clone();
        if component_name == "<frame>" {
            isolated.components.clear();
        } else {
            isolated.components.retain(|c| c.name == component_name);
            isolated.frames.clear();
        }
        let output = Arc::new(isolated);
        let dom = PatchedHtmlState::from_output(&output);
        let mut mount_artifact_hashes = BTreeMap::new();
        collect_mount_hashes(&dom.frames, view, &mut mount_artifact_hashes);
        Ok(HtmlAdapterState {
            dom,
            output,
            mount_artifact_hashes,
        })
    }

    fn diff_states(&self, prev: &Self::State, next: &Self::State) -> Self::Patch {
        let html_patches = if Arc::ptr_eq(&prev.output, &next.output) {
            Vec::new()
        } else {
            diff_html(&prev.output, &next.output)
        };
        let mut mounts_updated = BTreeMap::new();
        for (k, v) in &next.mount_artifact_hashes {
            if prev.mount_artifact_hashes.get(k) != Some(v) {
                mounts_updated.insert(k.clone(), v.clone());
            }
        }
        let mounts_removed = prev
            .mount_artifact_hashes
            .keys()
            .filter(|k| !next.mount_artifact_hashes.contains_key(*k))
            .cloned()
            .collect();
        HtmlAdapterPatch {
            html_patches,
            next_output: next.output.clone(),
            mounts_updated,
            mounts_removed,
        }
    }

    fn apply_patch(&self, state: &mut Self::State, patch: &Self::Patch) -> Result<(), String> {
        state.dom.apply_patches(&patch.html_patches)?;
        state.output = patch.next_output.clone();
        for k in &patch.mounts_removed {
            state.mount_artifact_hashes.remove(k);
        }
        for (k, v) in &patch.mounts_updated {
            state.mount_artifact_hashes.insert(k.clone(), v.clone());
        }
        Ok(())
    }
}

fn collect_mount_hashes(
    frames: &[(Option<paperclip_html::FrameBounds>, paperclip_html::DomParityNode)],
    view: &TreeView<'_>,
    out: &mut BTreeMap<String, String>,
) {
    fn walk(
        node: &paperclip_html::DomParityNode,
        view: &TreeView<'_>,
        out: &mut BTreeMap<String, String>,
    ) {
        match node {
            paperclip_html::DomParityNode::MountedTarget {
                virt_id,
                source_file,
                params,
                variants,
                ..
            } => {
                let ws_src = to_ws_pc_path(source_file);
                let src_sha = view
                    .doc_ref(&ws_src)
                    .map(|d| d.sha256.as_str())
                    .unwrap_or("missing");
                let key_str = format!(
                    "{src_sha}|{}|{}",
                    serde_json::to_string(params).unwrap_or_default(),
                    serde_json::to_string(variants).unwrap_or_default()
                );
                out.insert(virt_id.clone(), sha256_hex(key_str.as_bytes()));
            }
            paperclip_html::DomParityNode::Element { children, .. } => {
                for ch in children {
                    walk(ch, view, out);
                }
            }
            _ => {}
        }
    }
    for (_, root) in frames {
        walk(root, view, out);
    }
}

