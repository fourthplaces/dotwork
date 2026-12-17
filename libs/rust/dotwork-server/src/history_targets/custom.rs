//! Custom engine adapter (`custom/*`, Lottie, 2D/3D Web/GPU, user-defined engines):
//! distinguishes fast `HotSceneSwap` from `ReloadEngineBundle` when `engines/*` or `shaders/*` change.

use std::collections::BTreeMap;

use paperclip::semantic::normalize_path;
use paperclip::{ParsedDocCache, PcGraph};
use serde::{Deserialize, Serialize};

use crate::dotproj::sha256_hex;
use crate::history_engine::{GraphHistoryStore, TreeView};
use crate::workspace_store::WorkspaceReader;

use super::TargetPatchAdapter;

// ═════════════════════════════════════════════════════════════════════════════
// 5. Concrete Adapter D — `CustomEngineTargetAdapter` (`custom/*`, Lottie, Web/GPU)
// ═════════════════════════════════════════════════════════════════════════════

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CustomEngineRenderState {
    pub target_id: String,
    pub isolated_component: Option<String>,
    pub tree_sha256: String,
    pub engine_code_sha256: String,
    pub shader_sha256: Option<String>,
    pub scene_sha256: String,
    pub asset_blob_urls: BTreeMap<String, String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum CustomEnginePatch {
    NoOp,
    /// Fast path: engine JS/TS & shaders unchanged — hot-swap scene + blob assets with override reset!
    HotSceneSwap {
        tree_sha256: String,
        scene_sha256: String,
        asset_blob_urls: BTreeMap<String, String>,
        reset_overrides: bool,
    },
    /// Engine JS/TS or WGSL shader changed between beats — reload bundle from `?tree=<tree_sha256>`!
    ReloadEngineBundle {
        tree_sha256: String,
        engine_code_sha256: String,
        shader_sha256: Option<String>,
        scene_sha256: String,
        asset_blob_urls: BTreeMap<String, String>,
    },
}

pub struct CustomEngineTargetAdapter {
    target_id: String,
    ast_cache: ParsedDocCache,
}

impl CustomEngineTargetAdapter {
    pub fn new(target_id: impl Into<String>) -> Self {
        Self {
            target_id: target_id.into(),
            ast_cache: ParsedDocCache::new(),
        }
    }

    fn project_custom_inner(
        &mut self,
        view: &TreeView<'_>,
        tree_sha256: &str,
        canvas_rel: &str,
        isolated_component: Option<&str>,
    ) -> Result<CustomEngineRenderState, String> {
        let norm = normalize_path(canvas_rel);
        let graph = PcGraph::load_cached(&norm, view, &mut self.ast_cache)?;
        let mut scene_acc = String::new();
        for (p, doc) in &graph.documents {
            scene_acc.push_str(p);
            scene_acc.push(':');
            if let Some(comp_name) = isolated_component {
                if p == &norm {
                    let mut filtered = (**doc).clone();
                    filtered.components.retain(|c| c.name == comp_name);
                    filtered.frames.clear();
                    scene_acc.push_str(&paperclip::serialize::serialize_document(&filtered));
                } else {
                    scene_acc.push_str(&paperclip::serialize::serialize_document(doc));
                }
            } else {
                scene_acc.push_str(&paperclip::serialize::serialize_document(doc));
            }
            scene_acc.push('\n');
        }
        let scene_sha256 = sha256_hex(scene_acc.as_bytes());

        // Hash engine JS/TS code (`engines/*` + `code/*`) directly from `TreeView`
        let mut code_acc = String::new();
        for (p, doc) in view
            .list_prefix("engines/")
            .into_iter()
            .chain(view.list_prefix("code/"))
        {
            code_acc.push_str(&p);
            code_acc.push(':');
            code_acc.push_str(&doc.sha256);
            code_acc.push('\n');
        }
        let engine_code_sha256 = sha256_hex(code_acc.as_bytes());

        let shaders = view.list_prefix("shaders/");
        let shader_sha256 = if shaders.is_empty() {
            None
        } else {
            let mut s = String::new();
            for (p, doc) in shaders {
                s.push_str(&p);
                s.push(':');
                s.push_str(&doc.sha256);
                s.push('\n');
            }
            Some(sha256_hex(s.as_bytes()))
        };

        let mut asset_blob_urls = BTreeMap::new();
        for (p, doc) in view.list_prefix("assets/") {
            asset_blob_urls.insert(p, format!("/api/blobs/{}", doc.sha256));
        }

        Ok(CustomEngineRenderState {
            target_id: self.target_id.clone(),
            isolated_component: isolated_component.map(str::to_string),
            tree_sha256: tree_sha256.to_string(),
            engine_code_sha256,
            shader_sha256,
            scene_sha256,
            asset_blob_urls,
        })
    }
}

impl TargetPatchAdapter for CustomEngineTargetAdapter {
    type State = CustomEngineRenderState;
    type Patch = CustomEnginePatch;

    fn target_id(&self) -> &str {
        &self.target_id
    }

    fn project_state(
        &mut self,
        _store: &GraphHistoryStore,
        view: &TreeView<'_>,
        _beat_id: &str,
        tree_sha256: &str,
        canvas_rel: &str,
    ) -> Result<Self::State, String> {
        self.project_custom_inner(view, tree_sha256, canvas_rel, None)
    }

    fn project_isolated_component(
        &mut self,
        _store: &GraphHistoryStore,
        view: &TreeView<'_>,
        _beat_id: &str,
        tree_sha256: &str,
        canvas_rel: &str,
        component_name: &str,
    ) -> Result<Self::State, String> {
        self.project_custom_inner(view, tree_sha256, canvas_rel, Some(component_name))
    }

    fn diff_states(&self, prev: &Self::State, next: &Self::State) -> Self::Patch {
        if prev == next {
            return CustomEnginePatch::NoOp;
        }
        if prev.engine_code_sha256 != next.engine_code_sha256
            || prev.shader_sha256 != next.shader_sha256
        {
            CustomEnginePatch::ReloadEngineBundle {
                tree_sha256: next.tree_sha256.clone(),
                engine_code_sha256: next.engine_code_sha256.clone(),
                shader_sha256: next.shader_sha256.clone(),
                scene_sha256: next.scene_sha256.clone(),
                asset_blob_urls: next.asset_blob_urls.clone(),
            }
        } else {
            CustomEnginePatch::HotSceneSwap {
                tree_sha256: next.tree_sha256.clone(),
                scene_sha256: next.scene_sha256.clone(),
                asset_blob_urls: next.asset_blob_urls.clone(),
                reset_overrides: true,
            }
        }
    }

    fn apply_patch(&self, state: &mut Self::State, patch: &Self::Patch) -> Result<(), String> {
        match patch {
            CustomEnginePatch::NoOp => {}
            CustomEnginePatch::HotSceneSwap {
                tree_sha256,
                scene_sha256,
                asset_blob_urls,
                ..
            } => {
                state.tree_sha256 = tree_sha256.clone();
                state.scene_sha256 = scene_sha256.clone();
                state.asset_blob_urls = asset_blob_urls.clone();
            }
            CustomEnginePatch::ReloadEngineBundle {
                tree_sha256,
                engine_code_sha256,
                shader_sha256,
                scene_sha256,
                asset_blob_urls,
            } => {
                state.tree_sha256 = tree_sha256.clone();
                state.engine_code_sha256 = engine_code_sha256.clone();
                state.shader_sha256 = shader_sha256.clone();
                state.scene_sha256 = scene_sha256.clone();
                state.asset_blob_urls = asset_blob_urls.clone();
            }
        }
        Ok(())
    }
}

