//! First-party Dotwork engine adapters: `dotwork/skin` (WGSL/WebGPU) & `dotwork/brushwork`.

use std::collections::BTreeMap;

use dotwork_paperclip::{lower_book, lower_skin};
use paperclip::semantic::normalize_path;
use paperclip::{ParsedDocCache, PcGraph};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::dotproj::sha256_hex;
use crate::history_engine::{GraphHistoryStore, TreeView};
use crate::workspace_store::WorkspaceReader;

use super::TargetPatchAdapter;

// ═════════════════════════════════════════════════════════════════════════════
// 3. Concrete Adapter B — `SkinTargetAdapter` (`target dotwork/skin` & WGSL GPU)
// ═════════════════════════════════════════════════════════════════════════════

/// Full canonical render state for `SkinStageHost` — proves zero stale param/role bleed,
/// content-addressed shader pipeline caching, and `/api/blobs/<sha256>` slot refs.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SkinRenderState {
    pub module_id: String,
    pub shader_sha256: Option<String>,
    pub params: BTreeMap<String, Value>,
    pub roles: BTreeMap<String, String>,
    pub slot_blob_urls: BTreeMap<String, String>,
    pub skin_ir_sha256: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SkinTargetPatch {
    pub set_module_id: Option<String>,
    pub set_shader_sha256: Option<Option<String>>,
    pub set_params: BTreeMap<String, Value>,
    /// Explicit list of params removed since the prior beat — guarantees zero stale bleed!
    pub reset_params: Vec<String>,
    pub set_roles: BTreeMap<String, String>,
    pub reset_roles: Vec<String>,
    pub set_slot_blob_urls: BTreeMap<String, String>,
    pub reset_slot_blob_urls: Vec<String>,
    pub set_skin_ir_sha256: Option<String>,
}

#[derive(Default)]
pub struct SkinTargetAdapter {
    ast_cache: ParsedDocCache,
}

impl SkinTargetAdapter {
    pub fn new() -> Self {
        Self::default()
    }

    fn project_skin_inner(
        &mut self,
        view: &TreeView<'_>,
        canvas_rel: &str,
        component_name: Option<&str>,
    ) -> Result<SkinRenderState, String> {
        let norm = normalize_path(canvas_rel);
        let graph = PcGraph::load_cached(&norm, view, &mut self.ast_cache)?;
        let skin = lower_skin(&graph, component_name)?;
        let ir_bytes = serde_json::to_vec(&skin).unwrap_or_default();
        let skin_ir_sha256 = sha256_hex(&ir_bytes);

        let ir_val: Value = serde_json::from_slice(&ir_bytes).unwrap_or(Value::Null);
        let mut params = BTreeMap::new();
        let mut roles = BTreeMap::new();
        let mut module_id = view
            .meta()
            .render_module_id
            .clone()
            .unwrap_or_else(|| "skin".to_string());

        if let Some(id) = ir_val.get("id").and_then(Value::as_str) {
            if !id.is_empty() {
                module_id = id.to_string();
            }
        }
        if let Some(p_arr) = ir_val.get("params").and_then(Value::as_array) {
            for p in p_arr {
                if let Some(pid) = p.get("id").and_then(Value::as_str) {
                    if let Some(def) = p.get("default") {
                        params.insert(pid.to_string(), def.clone());
                    }
                }
            }
        }
        if let Some(r_obj) = ir_val.get("roles").and_then(Value::as_object) {
            for (k, v) in r_obj {
                if let Some(hex) = v.as_str() {
                    roles.insert(k.clone(), hex.to_string());
                }
            }
        }
        if let Some(ds) = view.meta().design_states.get(&view.meta().active_design_id) {
            for (k, v) in &ds.params {
                params.insert(k.clone(), v.clone());
            }
            for (k, v) in &ds.roles {
                roles.insert(k.clone(), v.clone());
            }
        }

        let shaders = view.list_prefix("shaders/");
        let shader_sha256 = if shaders.is_empty() {
            None
        } else {
            let mut acc = String::new();
            for (p, doc) in shaders {
                acc.push_str(&p);
                acc.push(':');
                acc.push_str(&doc.sha256);
                acc.push('\n');
            }
            Some(sha256_hex(acc.as_bytes()))
        };

        let mut slot_blob_urls = BTreeMap::new();
        for (p, doc) in view.list_prefix("assets/") {
            slot_blob_urls.insert(p, format!("/api/blobs/{}", doc.sha256));
        }

        Ok(SkinRenderState {
            module_id,
            shader_sha256,
            params,
            roles,
            slot_blob_urls,
            skin_ir_sha256,
        })
    }
}

impl TargetPatchAdapter for SkinTargetAdapter {
    type State = SkinRenderState;
    type Patch = SkinTargetPatch;

    fn target_id(&self) -> &str {
        "dotwork/skin"
    }

    fn project_state(
        &mut self,
        _store: &GraphHistoryStore,
        view: &TreeView<'_>,
        _beat_id: &str,
        _tree_sha256: &str,
        canvas_rel: &str,
    ) -> Result<Self::State, String> {
        self.project_skin_inner(view, canvas_rel, None)
    }

    fn project_isolated_component(
        &mut self,
        _store: &GraphHistoryStore,
        view: &TreeView<'_>,
        _beat_id: &str,
        _tree_sha256: &str,
        canvas_rel: &str,
        component_name: &str,
    ) -> Result<Self::State, String> {
        self.project_skin_inner(view, canvas_rel, Some(component_name))
    }

    fn diff_states(&self, prev: &Self::State, next: &Self::State) -> Self::Patch {
        let mut set_params = BTreeMap::new();
        for (k, v) in &next.params {
            if prev.params.get(k) != Some(v) {
                set_params.insert(k.clone(), v.clone());
            }
        }
        let reset_params = prev
            .params
            .keys()
            .filter(|k| !next.params.contains_key(*k))
            .cloned()
            .collect();

        let mut set_roles = BTreeMap::new();
        for (k, v) in &next.roles {
            if prev.roles.get(k) != Some(v) {
                set_roles.insert(k.clone(), v.clone());
            }
        }
        let reset_roles = prev
            .roles
            .keys()
            .filter(|k| !next.roles.contains_key(*k))
            .cloned()
            .collect();

        let mut set_slot_blob_urls = BTreeMap::new();
        for (k, v) in &next.slot_blob_urls {
            if prev.slot_blob_urls.get(k) != Some(v) {
                set_slot_blob_urls.insert(k.clone(), v.clone());
            }
        }
        let reset_slot_blob_urls = prev
            .slot_blob_urls
            .keys()
            .filter(|k| !next.slot_blob_urls.contains_key(*k))
            .cloned()
            .collect();

        SkinTargetPatch {
            set_module_id: (prev.module_id != next.module_id).then(|| next.module_id.clone()),
            set_shader_sha256: (prev.shader_sha256 != next.shader_sha256)
                .then(|| next.shader_sha256.clone()),
            set_params,
            reset_params,
            set_roles,
            reset_roles,
            set_slot_blob_urls,
            reset_slot_blob_urls,
            set_skin_ir_sha256: (prev.skin_ir_sha256 != next.skin_ir_sha256)
                .then(|| next.skin_ir_sha256.clone()),
        }
    }

    fn apply_patch(&self, state: &mut Self::State, patch: &Self::Patch) -> Result<(), String> {
        if let Some(ref m) = patch.set_module_id {
            state.module_id = m.clone();
        }
        if let Some(ref s) = patch.set_shader_sha256 {
            state.shader_sha256 = s.clone();
        }
        for k in &patch.reset_params {
            state.params.remove(k);
        }
        for (k, v) in &patch.set_params {
            state.params.insert(k.clone(), v.clone());
        }
        for k in &patch.reset_roles {
            state.roles.remove(k);
        }
        for (k, v) in &patch.set_roles {
            state.roles.insert(k.clone(), v.clone());
        }
        for k in &patch.reset_slot_blob_urls {
            state.slot_blob_urls.remove(k);
        }
        for (k, v) in &patch.set_slot_blob_urls {
            state.slot_blob_urls.insert(k.clone(), v.clone());
        }
        if let Some(ref ir) = patch.set_skin_ir_sha256 {
            state.skin_ir_sha256 = ir.clone();
        }
        Ok(())
    }
}

// ═════════════════════════════════════════════════════════════════════════════
// 4. Concrete Adapter C — `BrushworkTargetAdapter` (`target dotwork/brushwork`)
// ═════════════════════════════════════════════════════════════════════════════

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BrushworkRenderState {
    pub book_sha256: String,
    pub entity_count: usize,
    pub scene_count: usize,
    /// Backplate & painting media addressed strictly by `/api/blobs/<sha256>` (zero 404s!).
    pub backplate_blob_urls: BTreeMap<String, String>,
    pub look_overrides: BTreeMap<String, Value>,
    pub role_overrides: BTreeMap<String, String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BrushworkTargetPatch {
    pub set_book_sha256: Option<(String, usize, usize)>,
    pub set_backplate_blobs: BTreeMap<String, String>,
    pub remove_backplate_blobs: Vec<String>,
    pub clear_stale_overrides: bool,
    pub set_look_overrides: BTreeMap<String, Value>,
    pub set_role_overrides: BTreeMap<String, String>,
}

#[derive(Default)]
pub struct BrushworkTargetAdapter {
    ast_cache: ParsedDocCache,
}

impl BrushworkTargetAdapter {
    pub fn new() -> Self {
        Self::default()
    }

    fn project_book_inner(
        &mut self,
        view: &TreeView<'_>,
        canvas_rel: &str,
        component_name: Option<&str>,
    ) -> Result<BrushworkRenderState, String> {
        let norm = normalize_path(canvas_rel);
        let graph = PcGraph::load_cached(&norm, view, &mut self.ast_cache)?;
        let lowered = lower_book(&graph, component_name)?;
        let book_bytes = serde_json::to_vec(&lowered).unwrap_or_default();
        let book_sha256 = sha256_hex(&book_bytes);
        let entity_count = lowered.entities.len();
        let scene_count = lowered.scenes.len();

        let mut backplate_blob_urls = BTreeMap::new();
        for (p, doc) in view.list_prefix("assets/") {
            backplate_blob_urls.insert(p, format!("/api/blobs/{}", doc.sha256));
        }
        let mut look_overrides = BTreeMap::new();
        let mut role_overrides = BTreeMap::new();
        if let Some(ds) = view.meta().design_states.get(&view.meta().active_design_id) {
            for (k, v) in &ds.params {
                look_overrides.insert(k.clone(), v.clone());
            }
            for (k, v) in &ds.roles {
                role_overrides.insert(k.clone(), v.clone());
            }
        }

        Ok(BrushworkRenderState {
            book_sha256,
            entity_count,
            scene_count,
            backplate_blob_urls,
            look_overrides,
            role_overrides,
        })
    }
}

impl TargetPatchAdapter for BrushworkTargetAdapter {
    type State = BrushworkRenderState;
    type Patch = BrushworkTargetPatch;

    fn target_id(&self) -> &str {
        "dotwork/brushwork"
    }

    fn project_state(
        &mut self,
        _store: &GraphHistoryStore,
        view: &TreeView<'_>,
        _beat_id: &str,
        _tree_sha256: &str,
        canvas_rel: &str,
    ) -> Result<Self::State, String> {
        self.project_book_inner(view, canvas_rel, None)
    }

    fn project_isolated_component(
        &mut self,
        _store: &GraphHistoryStore,
        view: &TreeView<'_>,
        _beat_id: &str,
        _tree_sha256: &str,
        canvas_rel: &str,
        component_name: &str,
    ) -> Result<Self::State, String> {
        self.project_book_inner(view, canvas_rel, Some(component_name))
    }

    fn diff_states(&self, prev: &Self::State, next: &Self::State) -> Self::Patch {
        let mut set_backplate_blobs = BTreeMap::new();
        for (k, v) in &next.backplate_blob_urls {
            if prev.backplate_blob_urls.get(k) != Some(v) {
                set_backplate_blobs.insert(k.clone(), v.clone());
            }
        }
        let remove_backplate_blobs = prev
            .backplate_blob_urls
            .keys()
            .filter(|k| !next.backplate_blob_urls.contains_key(*k))
            .cloned()
            .collect();
        let overrides_changed =
            prev.look_overrides != next.look_overrides || prev.role_overrides != next.role_overrides;
        BrushworkTargetPatch {
            set_book_sha256: (prev.book_sha256 != next.book_sha256
                || prev.entity_count != next.entity_count
                || prev.scene_count != next.scene_count)
                .then(|| (next.book_sha256.clone(), next.entity_count, next.scene_count)),
            set_backplate_blobs,
            remove_backplate_blobs,
            clear_stale_overrides: overrides_changed,
            set_look_overrides: if overrides_changed {
                next.look_overrides.clone()
            } else {
                BTreeMap::new()
            },
            set_role_overrides: if overrides_changed {
                next.role_overrides.clone()
            } else {
                BTreeMap::new()
            },
        }
    }

    fn apply_patch(&self, state: &mut Self::State, patch: &Self::Patch) -> Result<(), String> {
        if let Some((ref sha, ec, sc)) = patch.set_book_sha256 {
            state.book_sha256 = sha.clone();
            state.entity_count = ec;
            state.scene_count = sc;
        }
        for k in &patch.remove_backplate_blobs {
            state.backplate_blob_urls.remove(k);
        }
        for (k, v) in &patch.set_backplate_blobs {
            state.backplate_blob_urls.insert(k.clone(), v.clone());
        }
        if patch.clear_stale_overrides {
            state.look_overrides = patch.set_look_overrides.clone();
            state.role_overrides = patch.set_role_overrides.clone();
        }
        Ok(())
    }
}

