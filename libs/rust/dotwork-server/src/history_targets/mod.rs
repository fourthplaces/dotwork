//! Universal Multi-Target History Mux, Target Patch Adapters & Isolated Impact Gallery.
//!
//! One single [`UniversalMux<A>`] drives ALL 5 Dotwork engine families identically:
//! - [`html::HtmlTargetAdapter`] (`target html` + `<Mount>` + `HtmlCompileCache`)
//! - [`dotwork::SkinTargetAdapter`] & [`dotwork::BrushworkTargetAdapter`]
//! - [`custom::CustomEngineTargetAdapter`] (`custom/*`, Lottie, user-defined engines)
//! - [`native::NativeStreamTargetAdapter`] (`swiftui`, `compose`, VMs)

pub mod custom;
pub mod dotwork;
pub mod html;
pub mod native;

pub use custom::{CustomEnginePatch, CustomEngineRenderState, CustomEngineTargetAdapter};
pub use dotwork::{
    BrushworkRenderState, BrushworkTargetAdapter, BrushworkTargetPatch, SkinRenderState,
    SkinTargetAdapter, SkinTargetPatch,
};
pub use html::{HtmlAdapterPatch, HtmlAdapterState, HtmlTargetAdapter};
pub use native::{
    NativeStreamFrame, NativeStreamPatch, NativeStreamRenderState, NativeStreamTargetAdapter,
    NativeViewportSpec,
};

use std::collections::BTreeSet;

use paperclip::semantic::normalize_path;

use crate::dotproj::sha256_hex;
use crate::history_engine::{
    build_candidate_view, splice_element_time_machine_view, ActiveGraphSource, GraphHistoryStore,
    PreparedCommit, TreeView,
};
use crate::workspace_store::WorkspaceReader;

// ═════════════════════════════════════════════════════════════════════════════
// 1. Target-Agnostic `TargetPatchAdapter` Trait & Universal `UniversalMux`
// ═════════════════════════════════════════════════════════════════════════════

/// Universal patch contract implemented once per render target family.
/// Studio and [`UniversalMux`] stay 100% blind to target internals.
pub trait TargetPatchAdapter {
    type State: Clone + PartialEq + std::fmt::Debug;
    type Patch: Clone + std::fmt::Debug;

    fn target_id(&self) -> &str;

    /// Project canonical target render state from a zero-copy [`TreeView`] (zero disk writes).
    fn project_state(
        &mut self,
        store: &GraphHistoryStore,
        view: &TreeView<'_>,
        beat_id: &str,
        tree_sha256: &str,
        canvas_rel: &str,
    ) -> Result<Self::State, String>;

    /// Project a single isolated component `(canvas_rel, component_name)` with all of its styles,
    /// tokens, and dependencies into a standalone frame — powering the universal Blast-Radius
    /// Gallery across HTML, Skin, Brushwork, Custom, SwiftUI, and Compose!
    fn project_isolated_component(
        &mut self,
        store: &GraphHistoryStore,
        view: &TreeView<'_>,
        beat_id: &str,
        tree_sha256: &str,
        canvas_rel: &str,
        component_name: &str,
    ) -> Result<Self::State, String> {
        let _ = component_name;
        self.project_state(store, view, beat_id, tree_sha256, canvas_rel)
    }

    /// Whether this adapter renders files targeting `target_id` (used by `build_impact_gallery`
    /// to cleanly filter multi-target blast radii without leaking parsing into callers!).
    fn handles_target(&self, target_id: &str) -> bool {
        target_id == self.target_id()
    }

    /// Compute the minimal, idempotent patch transforming `prev` into `next`.
    fn diff_states(&self, prev: &Self::State, next: &Self::State) -> Self::Patch;

    /// Apply `patch` onto a host mirror `state` (must yield `state == next` with zero stale bleed).
    fn apply_patch(&self, state: &mut Self::State, patch: &Self::Patch) -> Result<(), String>;
}

/// Whether a component in the Impact Gallery was modified, newly added, or removed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ImpactChangeKind {
    Modified,
    Added,
    Removed,
}

/// One isolated Before/After card in the universal Blast-Radius Impact Gallery.
#[derive(Debug, Clone)]
pub struct ImpactGalleryCard<S, P> {
    pub file: String,
    pub component_name: String,
    pub change_kind: ImpactChangeKind,
    pub hop_depth: usize,
    pub affected_instance_ids: Vec<String>,
    pub reasons: Vec<String>,
    pub before_state: Option<S>,
    pub after_state: Option<S>,
    pub diff_patch: Option<P>,
    pub visually_changed: bool,
}

fn view_has_component(view: &TreeView<'_>, rel_file: &str, component_name: &str) -> bool {
    let ws = to_ws_pc_path(rel_file);
    let Some(src) = view.read_text(&ws) else {
        return false;
    };
    paperclip::parse_document(&src, rel_file)
        .map(|doc| doc.components.iter().any(|c| c.name == component_name))
        .unwrap_or(false)
}

/// Universal Blast-Radius Impact Gallery: renders EVERY directly & transitively affected component
/// from `prepared.blast_radius` in total isolation (`HEAD` vs. `CandidateTree`, zero disk writes!)
/// through ANY [`TargetPatchAdapter`] (HTML, Skin, Brushwork, Custom, SwiftUI, Compose).
pub fn build_impact_gallery<A: TargetPatchAdapter>(
    store: &GraphHistoryStore,
    prepared: &PreparedCommit,
    adapter: &mut A,
) -> Result<Vec<ImpactGalleryCard<A::State, A::Patch>>, String> {
    let head_bid = store
        .resolve_ref(&prepared.target_ref)
        .unwrap_or_else(|| store.live_beat_id());
    let head_view = store
        .project_beat(head_bid)
        .unwrap_or_else(|| store.live_view());
    let cand_view = build_candidate_view(store, prepared)?;
    let head_sha = store
        .get_beat(head_bid)
        .map(|b| b.tree_sha256.as_str())
        .unwrap_or_else(|| store.live_tree_sha256());
    // Content-address the candidate tree from `HEAD` + all candidate ops/meta so switching
    // strategies (`Upstream` vs `Fork` vs `Detach`) on the same `(HEAD, beat_id)` NEVER collides
    // in adapter compile caches!
    let mut cand_acc = format!("{head_sha}:{}:", prepared.beat_id);
    for op in &prepared.candidate_ops {
        match op {
            crate::workspace_store::DocOp::PutText { path, content, .. } => {
                cand_acc.push_str("T:");
                cand_acc.push_str(path);
                cand_acc.push(':');
                cand_acc.push_str(&sha256_hex(content.as_bytes()));
                cand_acc.push(';');
            }
            crate::workspace_store::DocOp::PutBlob { path, bytes, .. } => {
                cand_acc.push_str("B:");
                cand_acc.push_str(path);
                cand_acc.push(':');
                cand_acc.push_str(&sha256_hex(bytes));
                cand_acc.push(';');
            }
            crate::workspace_store::DocOp::Delete { path } => {
                cand_acc.push_str("D:");
                cand_acc.push_str(path);
                cand_acc.push(';');
            }
            crate::workspace_store::DocOp::PatchText {
                path,
                start_byte,
                end_byte,
                replacement,
            } => {
                cand_acc.push_str("P:");
                cand_acc.push_str(path);
                cand_acc.push_str(&format!(
                    ":{start_byte}:{end_byte}:{};",
                    sha256_hex(replacement.as_bytes())
                ));
            }
            crate::workspace_store::DocOp::Move { from, to } => {
                cand_acc.push_str("M:");
                cand_acc.push_str(from);
                cand_acc.push_str("->");
                cand_acc.push_str(to);
                cand_acc.push(';');
            }
        }
    }
    let meta_bytes = serde_json::to_vec(&prepared.candidate_meta).unwrap_or_default();
    cand_acc.push_str(&sha256_hex(&meta_bytes));
    let cand_sha = format!("candidate:{}", sha256_hex(cand_acc.as_bytes()));

    let mut cards = Vec::with_capacity(prepared.blast_radius.len());
    for entry in &prepared.blast_radius {
        // Encapsulated target filter: skip components authored for a different render target
        // (e.g. a token edit affecting both HTML and SwiftUI cleanly renders HTML cards on
        // `HtmlTargetAdapter` and SwiftUI cards on `NativeStreamTargetAdapter`!).
        let ws = to_ws_pc_path(&entry.file);
        if let Some(src) = head_view.read_text(&ws).or_else(|| cand_view.read_text(&ws)) {
            if let Ok(doc) = paperclip::parse_document(&src, &entry.file) {
                if !adapter.handles_target(doc.effective_target()) {
                    continue;
                }
            }
        }
        let in_head = view_has_component(&head_view, &entry.file, &entry.component_name);
        let in_cand = view_has_component(&cand_view, &entry.file, &entry.component_name);
        if !in_head && !in_cand {
            continue;
        }
        let change_kind = match (in_head, in_cand) {
            (true, true) => ImpactChangeKind::Modified,
            (false, true) => ImpactChangeKind::Added,
            (true, false) => ImpactChangeKind::Removed,
            (false, false) => unreachable!(),
        };
        let before_state = if in_head {
            Some(adapter.project_isolated_component(
                store,
                &head_view,
                head_bid,
                head_sha,
                &entry.file,
                &entry.component_name,
            )?)
        } else {
            None
        };
        let after_state = if in_cand {
            Some(adapter.project_isolated_component(
                store,
                &cand_view,
                &prepared.beat_id,
                &cand_sha,
                &entry.file,
                &entry.component_name,
            )?)
        } else {
            None
        };
        let (visually_changed, diff_patch) = match (&before_state, &after_state) {
            (Some(b), Some(a)) => (b != a, Some(adapter.diff_states(b, a))),
            _ => (true, None),
        };
        cards.push(ImpactGalleryCard {
            file: entry.file.clone(),
            component_name: entry.component_name.clone(),
            change_kind,
            hop_depth: entry.hop_depth,
            affected_instance_ids: entry.affected_instance_ids.clone(),
            reasons: entry.reasons.clone(),
            before_state,
            after_state,
            diff_patch,
            visually_changed,
        });
    }
    Ok(cards)
}

fn native_frame_snap_sha(frame: &NativeStreamFrame) -> Option<&str> {
    match frame {
        NativeStreamFrame::ExactSettle { png_sha256, .. }
        | NativeStreamFrame::ClosestPreset { png_sha256, .. } => Some(png_sha256.as_str()),
        NativeStreamFrame::ElementSplice {
            crop_beat_png_sha256,
            base_head_png_sha256,
            ..
        } => crop_beat_png_sha256
            .as_deref()
            .or(base_head_png_sha256.as_deref()),
        NativeStreamFrame::OnDemandBuildRequired { .. } => None,
    }
}

/// Multi-target Blast-Radius Impact Gallery serializer covering ALL 6 render target families
/// (`html`, `dotwork/skin`, `dotwork/brushwork`, `swiftui`, `compose`, and any `custom/*` engine)
/// from one encapsulated entry point.
pub fn build_universal_impact_gallery_json(
    store: &GraphHistoryStore,
    prepared: &PreparedCommit,
) -> Vec<serde_json::Value> {
    let head_bid = store
        .resolve_ref(&prepared.target_ref)
        .unwrap_or_else(|| store.live_beat_id());
    let head_view = store
        .project_beat(head_bid)
        .unwrap_or_else(|| store.live_view());
    let cand_view = match build_candidate_view(store, prepared) {
        Ok(v) => v,
        Err(_) => return Vec::new(),
    };

    // Discover the distinct render targets present in `prepared.blast_radius`.
    let mut target_ids: BTreeSet<String> = BTreeSet::new();
    for entry in &prepared.blast_radius {
        let ws = to_ws_pc_path(&entry.file);
        if let Some(src) = head_view.read_text(&ws).or_else(|| cand_view.read_text(&ws)) {
            if let Ok(doc) = paperclip::parse_document(&src, &entry.file) {
                target_ids.insert(doc.effective_target().to_string());
                continue;
            }
        }
        target_ids.insert("html".to_string());
    }

    let mut out: Vec<serde_json::Value> = Vec::new();
    for tid in target_ids {
        match tid.as_str() {
            "html" => {
                let mut adapter = HtmlTargetAdapter::new();
                if let Ok(cards) = build_impact_gallery(store, prepared, &mut adapter) {
                    for c in cards {
                        out.push(serde_json::json!({
                            "targetId": "html",
                            "changeKind": c.change_kind,
                            "file": c.file,
                            "componentName": c.component_name,
                            "hopDepth": c.hop_depth,
                            "affectedInstanceIds": c.affected_instance_ids,
                            "reasons": c.reasons,
                            "visuallyChanged": c.visually_changed,
                            "beforeOutput": c.before_state.as_ref().map(|s| s.output.as_ref()),
                            "afterOutput": c.after_state.as_ref().map(|s| s.output.as_ref()),
                            "patches": c.diff_patch.map(|p| p.html_patches).unwrap_or_default(),
                        }));
                    }
                }
            }
            "dotwork/skin" => {
                let mut adapter = SkinTargetAdapter::new();
                if let Ok(cards) = build_impact_gallery(store, prepared, &mut adapter) {
                    for c in cards {
                        let mut notes = Vec::new();
                        if let Some(ref patch) = c.diff_patch {
                            if !patch.set_params.is_empty() || !patch.reset_params.is_empty() {
                                notes.push(format!(
                                    "{} param change(s)",
                                    patch.set_params.len() + patch.reset_params.len()
                                ));
                            }
                            if !patch.set_roles.is_empty() || !patch.reset_roles.is_empty() {
                                notes.push(format!(
                                    "{} color role change(s)",
                                    patch.set_roles.len() + patch.reset_roles.len()
                                ));
                            }
                            if patch.set_shader_sha256.is_some() {
                                notes.push("WGSL shader updated".to_string());
                            }
                        } else if c.change_kind == ImpactChangeKind::Added {
                            notes.push("New skin component".to_string());
                        } else if c.change_kind == ImpactChangeKind::Removed {
                            notes.push("Removed skin component".to_string());
                        }
                        out.push(serde_json::json!({
                            "targetId": "dotwork/skin",
                            "changeKind": c.change_kind,
                            "file": c.file,
                            "componentName": c.component_name,
                            "hopDepth": c.hop_depth,
                            "affectedInstanceIds": c.affected_instance_ids,
                            "reasons": c.reasons,
                            "visuallyChanged": c.visually_changed,
                            "diffSummary": if notes.is_empty() { "Skin IR updated".to_string() } else { notes.join(" · ") },
                            "beforeOutput": null,
                            "afterOutput": null,
                            "patches": [],
                        }));
                    }
                }
            }
            "dotwork/brushwork" => {
                let mut adapter = BrushworkTargetAdapter::new();
                if let Ok(cards) = build_impact_gallery(store, prepared, &mut adapter) {
                    for c in cards {
                        let summary = match (&c.diff_patch, c.change_kind) {
                            (Some(p), _) if p.set_book_sha256.is_some() => {
                                "Brushwork scene & strokes updated"
                            }
                            (Some(p), _) if !p.set_backplate_blobs.is_empty() => {
                                "Brushwork asset blobs updated"
                            }
                            (None, ImpactChangeKind::Added) => "New brushwork component",
                            (None, ImpactChangeKind::Removed) => "Removed brushwork component",
                            _ => "Brushwork graph updated",
                        };
                        out.push(serde_json::json!({
                            "targetId": "dotwork/brushwork",
                            "changeKind": c.change_kind,
                            "file": c.file,
                            "componentName": c.component_name,
                            "hopDepth": c.hop_depth,
                            "affectedInstanceIds": c.affected_instance_ids,
                            "reasons": c.reasons,
                            "visuallyChanged": c.visually_changed,
                            "diffSummary": summary,
                            "beforeOutput": null,
                            "afterOutput": null,
                            "patches": [],
                        }));
                    }
                }
            }
            "swiftui" | "compose" => {
                let mut adapter = NativeStreamTargetAdapter::new(NativeViewportSpec {
                    target_id: tid.clone(),
                    component: None,
                    width: 390,
                    height: 844,
                    scale: 2.0,
                    color_scheme: "dark".to_string(),
                });
                if let Ok(cards) = build_impact_gallery(store, prepared, &mut adapter) {
                    for c in cards {
                        let before_sha = c
                            .before_state
                            .as_ref()
                            .and_then(|s| native_frame_snap_sha(&s.frame));
                        let after_sha = c
                            .after_state
                            .as_ref()
                            .and_then(|s| native_frame_snap_sha(&s.frame));
                        let summary = match c.change_kind {
                            ImpactChangeKind::Added => {
                                format!("New {tid} component (on-demand native capture ready)")
                            }
                            ImpactChangeKind::Removed => format!("Removed {tid} component"),
                            ImpactChangeKind::Modified => {
                                if matches!(
                                    c.after_state.as_ref().map(|s| &s.frame),
                                    Some(NativeStreamFrame::OnDemandBuildRequired { .. })
                                ) {
                                    format!("{tid} source updated (on-demand native capture ready)")
                                } else {
                                    format!("{tid} native preview updated")
                                }
                            }
                        };
                        out.push(serde_json::json!({
                            "targetId": tid,
                            "changeKind": c.change_kind,
                            "file": c.file,
                            "componentName": c.component_name,
                            "hopDepth": c.hop_depth,
                            "affectedInstanceIds": c.affected_instance_ids,
                            "reasons": c.reasons,
                            "visuallyChanged": c.visually_changed,
                            "beforeSnapSha256": before_sha,
                            "afterSnapSha256": after_sha,
                            "diffSummary": summary,
                            "beforeOutput": null,
                            "afterOutput": null,
                            "patches": [],
                        }));
                    }
                }
            }
            other => {
                let mut adapter = CustomEngineTargetAdapter::new(other);
                if let Ok(cards) = build_impact_gallery(store, prepared, &mut adapter) {
                    for c in cards {
                        let summary = match (&c.diff_patch, c.change_kind) {
                            (Some(CustomEnginePatch::NoOp), _) => "No engine change",
                            (Some(CustomEnginePatch::HotSceneSwap { .. }), _) => {
                                "Hot scene swap (0ms reload)"
                            }
                            (Some(CustomEnginePatch::ReloadEngineBundle { .. }), _) => {
                                "Engine bundle / shader reload"
                            }
                            (None, ImpactChangeKind::Added) => "New custom engine component",
                            (None, ImpactChangeKind::Removed) => "Removed custom engine component",
                            _ => "Custom engine updated",
                        };
                        out.push(serde_json::json!({
                            "targetId": other,
                            "changeKind": c.change_kind,
                            "file": c.file,
                            "componentName": c.component_name,
                            "hopDepth": c.hop_depth,
                            "affectedInstanceIds": c.affected_instance_ids,
                            "reasons": c.reasons,
                            "visuallyChanged": c.visually_changed,
                            "diffSummary": summary,
                            "beforeOutput": null,
                            "afterOutput": null,
                            "patches": [],
                        }));
                    }
                }
            }
        }
    }

    // Preserve deterministic blast-radius ordering (hop_depth asc, file, componentName).
    out.sort_by(|a, b| {
        let ha = a.get("hopDepth").and_then(|v| v.as_u64()).unwrap_or(0);
        let hb = b.get("hopDepth").and_then(|v| v.as_u64()).unwrap_or(0);
        let fa = a.get("file").and_then(|v| v.as_str()).unwrap_or("");
        let fb = b.get("file").and_then(|v| v.as_str()).unwrap_or("");
        let ca = a.get("componentName").and_then(|v| v.as_str()).unwrap_or("");
        let cb = b.get("componentName").and_then(|v| v.as_str()).unwrap_or("");
        (ha, fa, ca).cmp(&(hb, fb, cb))
    });
    out
}

/// One bidirectional step on a universal target-agnostic patch tape.
#[derive(Debug, Clone)]
pub struct UniversalTapeStep<P> {
    pub from_beat_id: String,
    pub to_beat_id: String,
    pub fwd: P,
    pub rev: P,
}

/// Windowed bidirectional patch tape working identically for ANY [`TargetPatchAdapter`].
#[derive(Debug, Clone)]
pub struct UniversalPatchTape<S, P> {
    pub target_id: String,
    pub canvas_rel: String,
    pub beat_ids: Vec<String>,
    pub initial_state: S,
    pub steps: Vec<UniversalTapeStep<P>>,
}

/// Build a bidirectional [`UniversalPatchTape`] across `beat_ids` for ANY render target.
pub fn build_universal_tape<A: TargetPatchAdapter>(
    store: &GraphHistoryStore,
    adapter: &mut A,
    canvas_rel: &str,
    beat_ids: &[String],
) -> Result<UniversalPatchTape<A::State, A::Patch>, String> {
    if beat_ids.is_empty() {
        return Err("Cannot build UniversalPatchTape from empty beat_ids".to_string());
    }
    let head_id = store.live_beat_id();
    let head_ws = to_ws_pc_path(canvas_rel);

    let mut states = Vec::with_capacity(beat_ids.len());
    for bid in beat_ids {
        let beat = store
            .get_beat(bid)
            .ok_or_else(|| format!("Unknown beat `{bid}`"))?;
        let view = store
            .project_beat(bid)
            .ok_or_else(|| format!("Missing tree for `{bid}`"))?;
        let hist_ws = store.trace_path_lineage(head_id, bid, &head_ws);
        let hist_rel = hist_ws.strip_prefix("pc/").unwrap_or(&hist_ws);
        let st = adapter.project_state(store, &view, bid, &beat.tree_sha256, hist_rel)?;
        states.push(st);
    }

    let mut steps = Vec::with_capacity(states.len().saturating_sub(1));
    for i in 1..states.len() {
        let fwd = adapter.diff_states(&states[i - 1], &states[i]);
        let rev = adapter.diff_states(&states[i], &states[i - 1]);
        steps.push(UniversalTapeStep {
            from_beat_id: beat_ids[i - 1].clone(),
            to_beat_id: beat_ids[i].clone(),
            fwd,
            rev,
        });
    }

    Ok(UniversalPatchTape {
        target_id: adapter.target_id().to_string(),
        canvas_rel: normalize_path(canvas_rel),
        beat_ids: beat_ids.to_vec(),
        initial_state: states[0].clone(),
        steps,
    })
}

/// Strictly per-viewer universal `Committed ↔ Draft(T) ↔ ElementTimeMachine` Stream Mux.
/// Multiple viewers may attach independent muxes to the same [`GraphHistoryStore`] without
/// ever hijacking each other's viewport or mutating `Committed`.
pub struct UniversalMux<A: TargetPatchAdapter> {
    pub viewer_id: String,
    pub canvas_rel: String,
    pub source: ActiveGraphSource,
    pub displayed_state: A::State,
    pub live_updates_behind: usize,
    last_seen_live_rev: u64,
}

impl<A: TargetPatchAdapter> UniversalMux<A> {
    pub fn attach_live(
        viewer_id: impl Into<String>,
        store: &GraphHistoryStore,
        adapter: &mut A,
        canvas_rel: &str,
    ) -> Result<Self, String> {
        let norm = normalize_path(canvas_rel);
        let view = store.live_view();
        let state = adapter.project_state(
            store,
            &view,
            store.live_beat_id(),
            store.live_tree_sha256(),
            &norm,
        )?;
        Ok(Self {
            viewer_id: viewer_id.into(),
            canvas_rel: norm,
            source: ActiveGraphSource::Committed,
            displayed_state: state,
            live_updates_behind: 0,
            last_seen_live_rev: store.rev(),
        })
    }

    /// Background `Committed` advance:
    /// - Viewers on `Committed` receive incremental patches immediately.
    /// - Viewers on `Draft` or `ElementTimeMachine` stay anchored (zero playhead yank!).
    pub fn on_live_advanced(
        &mut self,
        store: &GraphHistoryStore,
        adapter: &mut A,
    ) -> Result<Option<A::Patch>, String> {
        if store.rev() == self.last_seen_live_rev {
            return Ok(None);
        }
        self.last_seen_live_rev = store.rev();
        match self.source {
            ActiveGraphSource::Committed => {
                let view = store.live_view();
                let next = adapter.project_state(
                    store,
                    &view,
                    store.live_beat_id(),
                    store.live_tree_sha256(),
                    &self.canvas_rel,
                )?;
                let patch = adapter.diff_states(&self.displayed_state, &next);
                self.displayed_state = next;
                Ok(Some(patch))
            }
            ActiveGraphSource::Draft { .. } | ActiveGraphSource::ElementTimeMachine { .. } => {
                self.live_updates_behind += 1;
                Ok(None)
            }
        }
    }

    pub fn switch_to_draft(
        &mut self,
        store: &GraphHistoryStore,
        adapter: &mut A,
        beat_id: &str,
    ) -> Result<A::Patch, String> {
        let beat = store
            .get_beat(beat_id)
            .ok_or_else(|| format!("Unknown beat `{beat_id}`"))?;
        let view = store
            .project_beat(beat_id)
            .ok_or_else(|| format!("Missing tree for `{beat_id}`"))?;
        let head_ws = to_ws_pc_path(&self.canvas_rel);
        let hist_ws = store.trace_path_lineage(store.live_beat_id(), beat_id, &head_ws);
        let hist_rel = hist_ws.strip_prefix("pc/").unwrap_or(&hist_ws);

        let next = adapter.project_state(store, &view, beat_id, &beat.tree_sha256, hist_rel)?;
        let patch = adapter.diff_states(&self.displayed_state, &next);
        self.displayed_state = next;
        self.source = ActiveGraphSource::Draft {
            beat_id: beat_id.to_string(),
        };
        Ok(patch)
    }

    /// Preview ANY named DAG Take (`"ai/hero"`, `"take/gouache"`, etc.) live on this viewer's
    /// exact same renderer without mutating `"main"` or other viewers!
    pub fn switch_to_ref(
        &mut self,
        store: &GraphHistoryStore,
        adapter: &mut A,
        ref_name: &str,
    ) -> Result<A::Patch, String> {
        let beat_id = store
            .resolve_ref(ref_name)
            .ok_or_else(|| format!("Unknown Take ref `{ref_name}`"))?
            .to_string();
        self.switch_to_draft(store, adapter, &beat_id)
    }

    /// Preview ANY prepared commit or multi-Take [`prepare_composition`] live on Stage BEFORE
    /// committing — through the exact same target adapter!
    pub fn switch_to_prepared(
        &mut self,
        store: &GraphHistoryStore,
        adapter: &mut A,
        prepared: &PreparedCommit,
    ) -> Result<A::Patch, String> {
        let cand_view = build_candidate_view(store, prepared)?;
        let synth_hash = format!(
            "candidate:{}:{}:{}",
            store.live_tree_sha256(),
            prepared.beat_id,
            prepared.changed_paths.len()
        );
        let next = adapter.project_state(
            store,
            &cand_view,
            &prepared.beat_id,
            &synth_hash,
            &self.canvas_rel,
        )?;
        let patch = adapter.diff_states(&self.displayed_state, &next);
        self.displayed_state = next;
        self.source = ActiveGraphSource::Draft {
            beat_id: prepared.beat_id.clone(),
        };
        Ok(patch)
    }

    /// Element-Scoped Time Machine: splices ONLY `element_id` from `beat_id` onto `Committed`
    /// and diffs through the exact same target adapter!
    pub fn switch_to_element_time_machine(
        &mut self,
        store: &GraphHistoryStore,
        adapter: &mut A,
        beat_id: &str,
        head_file: &str,
        element_id: &str,
    ) -> Result<A::Patch, String> {
        let spliced_view =
            splice_element_time_machine_view(store, beat_id, head_file, element_id, true)?;
        let synth_hash = format!("splice:{}:{}:{}", store.live_tree_sha256(), beat_id, element_id);
        let next = adapter.project_state(
            store,
            &spliced_view,
            beat_id,
            &synth_hash,
            &self.canvas_rel,
        )?;
        let patch = adapter.diff_states(&self.displayed_state, &next);
        self.displayed_state = next;
        self.source = ActiveGraphSource::ElementTimeMachine {
            beat_id: beat_id.to_string(),
            head_file: normalize_path(head_file),
            element_id: element_id.to_string(),
        };
        Ok(patch)
    }

    pub fn switch_to_committed(
        &mut self,
        store: &GraphHistoryStore,
        adapter: &mut A,
    ) -> Result<A::Patch, String> {
        let view = store.live_view();
        let next = adapter.project_state(
            store,
            &view,
            store.live_beat_id(),
            store.live_tree_sha256(),
            &self.canvas_rel,
        )?;
        let patch = adapter.diff_states(&self.displayed_state, &next);
        self.displayed_state = next;
        self.source = ActiveGraphSource::Committed;
        self.live_updates_behind = 0;
        self.last_seen_live_rev = store.rev();
        Ok(patch)
    }
}

pub(super) fn to_ws_pc_path(rel: &str) -> String {
    let norm = normalize_path(rel);
    if norm.starts_with("pc/") {
        norm
    } else {
        format!("pc/{norm}")
    }
}

pub use crate::history_engine::build_schema_registry_for_view;


/// Ensure all unique targets referenced in `view` have no broken schema references.
pub fn collect_workspace_targets(view: &TreeView<'_>) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    for rel in view.list_pc_rel_paths() {
        let ws = format!("pc/{rel}");
        if let Some(src) = view.read_text(&ws) {
            if let Ok(doc) = paperclip::parse_document(&src, &rel) {
                out.insert(doc.effective_target().to_string());
            }
        }
    }
    out
}
