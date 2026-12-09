//! Streamed native target adapter (`swiftui`, `compose`, VMs):
//! compiles real Swift 6 / Kotlin in memory from `TreeView` (zero `std::fs` companion reads),
//! injects cached `(LosslessPng, rects)` settles cleanly, and never triggers native rebuilds on scrub.

use std::collections::BTreeMap;

use dotwork_paperclip::paperclip_native::{compile_compose, compile_swiftui};
use paperclip::semantic::normalize_path;
use paperclip::{ParsedDocCache, PcGraph};
use serde::{Deserialize, Serialize};

use crate::dotproj::sha256_hex;
use crate::history_engine::{GraphHistoryStore, SurfaceSnap, TreeView};
use crate::workspace_store::WorkspaceReader;

use super::{to_ws_pc_path, TargetPatchAdapter};

// ═════════════════════════════════════════════════════════════════════════════
// 6. Concrete Adapter E — `NativeStreamTargetAdapter` (`swiftui`, `compose`, VMs)
// ═════════════════════════════════════════════════════════════════════════════

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NativeViewportSpec {
    pub target_id: String, // "swiftui" | "compose" | "flutter" | "godot"
    pub component: Option<String>,
    pub width: u32,
    pub height: u32,
    pub scale: f64,
    pub color_scheme: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "mode", rename_all = "camelCase")]
pub enum NativeStreamFrame {
    /// `< 1ms` exact cache hit injected straight down the viewer's existing binary WebSocket!
    ExactSettle {
        png_sha256: String,
        rects_sha256: Option<String>,
    },
    /// Viewport or colorScheme differed when beat was captured: honest closest preset + opt-in live build.
    ClosestPreset {
        captured_width: u32,
        captured_height: u32,
        captured_color_scheme: String,
        png_sha256: String,
        rects_sha256: Option<String>,
    },
    /// Element-Scoped Time Machine splice on native: composite historical element crop or on-demand render.
    ElementSplice {
        base_head_png_sha256: Option<String>,
        crop_beat_png_sha256: Option<String>,
        crop_rects_sha256: Option<String>,
        target_element_id: String,
    },
    /// Cold uncached beat (e.g. external git commit): zero automatic compile storm; on-demand build ready.
    OnDemandBuildRequired {
        tree_sha256: String,
        companion_files_from_tree: Vec<String>,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NativeStreamRenderState {
    pub target_id: String,
    pub compiled_source_sha256: String,
    pub companion_hashes: BTreeMap<String, String>,
    pub frame: NativeStreamFrame,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NativeStreamPatch {
    pub next_state: NativeStreamRenderState,
    pub triggered_native_rebuild: bool,
}

pub struct NativeStreamTargetAdapter {
    pub viewport: NativeViewportSpec,
    ast_cache: ParsedDocCache,
}

impl NativeStreamTargetAdapter {
    pub fn new(viewport: NativeViewportSpec) -> Self {
        Self {
            viewport,
            ast_cache: ParsedDocCache::new(),
        }
    }
}

impl TargetPatchAdapter for NativeStreamTargetAdapter {
    type State = NativeStreamRenderState;
    type Patch = NativeStreamPatch;

    fn target_id(&self) -> &str {
        &self.viewport.target_id
    }

    fn project_state(
        &mut self,
        store: &GraphHistoryStore,
        view: &TreeView<'_>,
        beat_id: &str,
        tree_sha256: &str,
        canvas_rel: &str,
    ) -> Result<Self::State, String> {
        let norm = normalize_path(canvas_rel);
        let graph = PcGraph::load_cached(&norm, view, &mut self.ast_cache)?;

        // Compile real native target code (Swift 6 SwiftUI or Kotlin Jetpack Compose) purely in memory!
        let compiled_src = match self.viewport.target_id.as_str() {
            "swiftui" => compile_swiftui(&graph)?.swift,
            "compose" => compile_compose(&graph)?.kotlin,
            _ => {
                let mut acc = String::new();
                for (p, doc) in &graph.documents {
                    acc.push_str(p);
                    acc.push(':');
                    acc.push_str(&paperclip::serialize::serialize_document(doc));
                }
                acc
            }
        };

        // Read companion `.swift` / `.kt` controller files strictly from `TreeView` — NEVER `std::fs`!
        let ext = match self.viewport.target_id.as_str() {
            "swiftui" => ".swift",
            "compose" => ".kt",
            _ => ".ts",
        };
        let mut companion_hashes = BTreeMap::new();
        for (p, doc) in view.list_prefix("") {
            if p.ends_with(ext) {
                companion_hashes.insert(p, doc.sha256.clone());
            }
        }

        let mut source_hash_input = compiled_src;
        for (p, h) in &companion_hashes {
            source_hash_input.push_str(p);
            source_hash_input.push(':');
            source_hash_input.push_str(h);
        }
        let compiled_source_sha256 = sha256_hex(source_hash_input.as_bytes());

        // Check for Element Time Machine synthetic splice first
        let frame = if let Some(rest) = tree_sha256.strip_prefix("splice:") {
            let parts: Vec<&str> = rest.split(':').collect();
            let target_element_id = parts.last().copied().unwrap_or("").to_string();
            let head_snap = store
                .get_beat(store.live_beat_id())
                .and_then(|b| find_best_snap(&b.surface_snaps, &self.viewport, &to_ws_pc_path(&norm)));
            let past_snap = store
                .get_beat(beat_id)
                .and_then(|b| find_best_snap(&b.surface_snaps, &self.viewport, &to_ws_pc_path(&norm)));
            NativeStreamFrame::ElementSplice {
                base_head_png_sha256: head_snap.map(|s| s.png_sha256.clone()),
                crop_beat_png_sha256: past_snap.map(|s| s.png_sha256.clone()),
                crop_rects_sha256: past_snap.and_then(|s| s.rects_sha256.clone()),
                target_element_id,
            }
        } else if tree_sha256.starts_with("candidate:") {
            // Candidate merge (`HEAD + staged_edits`) has never been rendered on native yet —
            // never reuse historical beat's PNG; request a clean isolated on-demand render!
            NativeStreamFrame::OnDemandBuildRequired {
                tree_sha256: tree_sha256.to_string(),
                companion_files_from_tree: companion_hashes.keys().cloned().collect(),
            }
        } else {
            let ws_path = to_ws_pc_path(&norm);
            let snaps = store
                .get_beat(beat_id)
                .map(|b| b.surface_snaps.as_slice())
                .unwrap_or(&[]);
            if let Some(exact) = snaps.iter().find(|s| {
                s.target_id == self.viewport.target_id
                    && s.canvas_path == ws_path
                    && s.component == self.viewport.component
                    && s.width == self.viewport.width
                    && s.height == self.viewport.height
                    && s.color_scheme == self.viewport.color_scheme
            }) {
                NativeStreamFrame::ExactSettle {
                    png_sha256: exact.png_sha256.clone(),
                    rects_sha256: exact.rects_sha256.clone(),
                }
            } else if let Some(closest) = find_best_snap(snaps, &self.viewport, &ws_path) {
                NativeStreamFrame::ClosestPreset {
                    captured_width: closest.width,
                    captured_height: closest.height,
                    captured_color_scheme: closest.color_scheme.clone(),
                    png_sha256: closest.png_sha256.clone(),
                    rects_sha256: closest.rects_sha256.clone(),
                }
            } else {
                NativeStreamFrame::OnDemandBuildRequired {
                    tree_sha256: tree_sha256.to_string(),
                    companion_files_from_tree: companion_hashes.keys().cloned().collect(),
                }
            }
        };

        Ok(NativeStreamRenderState {
            target_id: self.viewport.target_id.clone(),
            compiled_source_sha256,
            companion_hashes,
            frame,
        })
    }

    fn project_isolated_component(
        &mut self,
        store: &GraphHistoryStore,
        view: &TreeView<'_>,
        beat_id: &str,
        tree_sha256: &str,
        canvas_rel: &str,
        component_name: &str,
    ) -> Result<Self::State, String> {
        let prev_comp = self.viewport.component.clone();
        self.viewport.component = Some(component_name.to_string());
        let res = self.project_state(store, view, beat_id, tree_sha256, canvas_rel);
        self.viewport.component = prev_comp;
        res
    }

    fn diff_states(&self, _prev: &Self::State, next: &Self::State) -> Self::Patch {
        // Never triggers `swiftc` or `gradle` automatically while scrubbing!
        NativeStreamPatch {
            next_state: next.clone(),
            triggered_native_rebuild: false,
        }
    }

    fn apply_patch(&self, state: &mut Self::State, patch: &Self::Patch) -> Result<(), String> {
        *state = patch.next_state.clone();
        Ok(())
    }
}

fn find_best_snap<'a>(
    snaps: &'a [SurfaceSnap],
    vp: &NativeViewportSpec,
    ws_path: &str,
) -> Option<&'a SurfaceSnap> {
    // Only fall back across viewport/colorScheme for the EXACT same `(target_id, canvas_path, component)`
    // so an isolated gallery card for `CheckoutModal` NEVER displays `Header`'s screenshot!
    snaps
        .iter()
        .find(|s| s.target_id == vp.target_id && s.canvas_path == ws_path && s.component == vp.component)
}

