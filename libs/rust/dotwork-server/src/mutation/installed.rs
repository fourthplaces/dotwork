//! Atomic `InstalledWorkspace` snapshot/swap unit, `CollaborationDelta`, and `AdmissionEnvelope`.
//!
//! Workspace-mutating planners that adopt the atomic swap path compute candidate state against a
//! cloned `InstalledWorkspace`, commit through the persistence coordinator, and install the
//! replacement state atomically under one short write guard.

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::path::PathBuf;

use dotwork_workspace_core::{DiskExpectation, PcIncarnationHistory};

use crate::dotproj::{DotprojManifest, PcEntrypoint, ProjectSourceItem};
use crate::history_engine::compose::{CompositionConflict, RequestedScope};
use crate::sessions::{DiskFlushedSnapshot, HostDiskProvenance, SessionDesign};
use crate::workspace_store::WorkspaceDocumentStore;

/// Typed request admission envelope validated in Phase 1 (Contract 1.4 & 1.7).
#[derive(Debug, Clone)]
pub struct AdmissionEnvelope {
    pub authority_instance_id: String,
    pub workspace_incarnation: u64,
    pub actor: String,
    pub label: String,
    pub target_ref: String,
    pub allow_warnings: bool,
    pub allow_disk_overwrite: bool,
    pub expected_beat_id: Option<String>,
    pub expected_tree_sha256: Option<String>,
    pub disk_expectations: BTreeMap<String, DiskExpectation>,
}

/// Optional atomic Bucket 3 collaboration delta applied in Phase 7 under the SAME
/// `SessionWriteGuard` as `InstalledWorkspace::replace_sealed` (Contract 1.7, Gate E2).
#[derive(Debug, Clone, Default)]
pub struct CollaborationDelta {
    /// Lease IDs to revoke atomically (e.g. on epoch bump / gross rewrite).
    pub revoke_lease_ids: Vec<String>,
    /// Source-anchor remaps (`old_anchor -> new_anchor`) applied to room threads/pins.
    pub anchor_remaps: BTreeMap<String, String>,
    /// Optional new `retained_rev_floor` to install on the reconciler commit history.
    pub new_retained_rev_floor: Option<u64>,
}

impl CollaborationDelta {
    pub fn is_empty(&self) -> bool {
        self.revoke_lease_ids.is_empty()
            && self.anchor_remaps.is_empty()
            && self.new_retained_rev_floor.is_none()
    }
}

/// Complete Bucket 1 atomic workspace state (all Bucket 1 fields from the 74-field table in
/// `docs/plans/clean-room-organ-blueprint.md`). Replaced infallibly as ONE unit in Phase 7!
#[derive(Debug, Clone)]
pub struct InstalledWorkspace {
    pub title: String,
    pub engine: Option<String>,
    pub render_module_id: Option<String>,
    pub project_fonts: Vec<paperclip::FontConfig>,
    pub project_global_styles: Vec<String>,
    pub project_assets_policy: Option<paperclip::AssetPolicy>,
    pub project_targets: Vec<paperclip::TargetEmitConfig>,
    pub epoch: u64,
    pub rev: u64,
    pub active_design_id: String,
    pub designs: Vec<SessionDesign>,
    pub removed_designs: BTreeMap<String, SessionDesign>,
    pub sources: Vec<ProjectSourceItem>,
    pub pc_entries: Vec<PcEntrypoint>,
    pub workspace: WorkspaceDocumentStore,
    pub recent_studio_pc_hashes: BTreeMap<String, VecDeque<String>>,
    pub pc_incarnations: PcIncarnationHistory,
    pub last_flushed_disk_pc: BTreeMap<String, DiskFlushedSnapshot>,
    pub last_git_head: Option<String>,
    pub draft_disk_baselines: BTreeMap<String, BTreeMap<String, String>>,
    pub beat_disk_baselines: BTreeMap<String, BTreeMap<String, String>>,
    pub beat_host_disk_images: BTreeMap<String, BTreeMap<String, HostDiskProvenance>>,
    pub removed_pc_companions: BTreeMap<String, BTreeSet<String>>,
    pub tracked_companion_disk_fps: BTreeMap<PathBuf, String>,
    pub initial_host_disk_fps: BTreeMap<PathBuf, String>,
    pub initial_host_scan_complete: bool,
    pub initial_host_unscanned_files: BTreeSet<PathBuf>,
    pub initial_host_unscanned_dirs: BTreeSet<PathBuf>,
    pub draft_pending_deletes: BTreeMap<String, BTreeSet<String>>,
    pub last_disk_flushed_non_pc: BTreeMap<String, String>,
    pub draft_requested_scopes: BTreeMap<String, RequestedScope>,
    pub draft_hydrated_meta_conflicts: BTreeMap<String, Vec<CompositionConflict>>,
    pub beat_hydrated_meta_conflicts: BTreeMap<String, Vec<CompositionConflict>>,
    pub persisted_drafts_hydrated: bool,
    pub persisted_draft_needs_full_rewrite: bool,
    pub persisted_draft_generation: u64,
    pub persisted_draft_head_exists: bool,
    pub single_file_watched_pc_rels: BTreeSet<String>,
    pub watched_disk_pc_rels: BTreeSet<String>,
    pub admitted_deep_disk_pc_rels: BTreeSet<String>,
    pub admitted_deep_disk_code_paths: BTreeSet<String>,
    pub watched_disk_code_fps: BTreeMap<String, String>,
    pub observed_project_manifest: Option<(DotprojManifest, String)>,
    pub last_style_id: Option<String>,
}

impl InstalledWorkspace {
    /// Capture an immutable Bucket 1 snapshot from a live `Session`.
    pub fn capture_from_session(s: &crate::sessions::Session) -> Self {
        Self {
            title: s.title.clone(),
            engine: s.engine.clone(),
            render_module_id: s.render_module_id.clone(),
            project_fonts: s.project_fonts.clone(),
            project_global_styles: s.project_global_styles.clone(),
            project_assets_policy: s.project_assets_policy.clone(),
            project_targets: s.project_targets.clone(),
            epoch: s.epoch,
            rev: s.rev,
            active_design_id: s.active_design_id.clone(),
            designs: s.designs.clone(),
            removed_designs: s.removed_designs.clone(),
            sources: s.sources.clone(),
            pc_entries: s.pc_entries.clone(),
            workspace: s.workspace.clone(),
            recent_studio_pc_hashes: s.recent_studio_pc_hashes.clone(),
            pc_incarnations: s.pc_incarnations.clone(),
            last_flushed_disk_pc: s.last_flushed_disk_pc.clone(),
            last_git_head: s.last_git_head.clone(),
            draft_disk_baselines: s.draft_disk_baselines.clone(),
            beat_disk_baselines: s.beat_disk_baselines.clone(),
            beat_host_disk_images: s.beat_host_disk_images.clone(),
            removed_pc_companions: s.removed_pc_companions.clone(),
            tracked_companion_disk_fps: s.tracked_companion_disk_fps.clone(),
            initial_host_disk_fps: s.initial_host_disk_fps.clone(),
            initial_host_scan_complete: s.initial_host_scan_complete,
            initial_host_unscanned_files: s.initial_host_unscanned_files.clone(),
            initial_host_unscanned_dirs: s.initial_host_unscanned_dirs.clone(),
            draft_pending_deletes: s.draft_pending_deletes.clone(),
            last_disk_flushed_non_pc: s.last_disk_flushed_non_pc.clone(),
            draft_requested_scopes: s.draft_requested_scopes.clone(),
            draft_hydrated_meta_conflicts: s.draft_hydrated_meta_conflicts.clone(),
            beat_hydrated_meta_conflicts: s.beat_hydrated_meta_conflicts.clone(),
            persisted_drafts_hydrated: s.persisted_drafts_hydrated,
            persisted_draft_needs_full_rewrite: s.persisted_draft_needs_full_rewrite,
            persisted_draft_generation: s.persisted_draft_generation,
            persisted_draft_head_exists: s.persisted_draft_head_exists,
            single_file_watched_pc_rels: s.single_file_watched_pc_rels.clone(),
            watched_disk_pc_rels: s.watched_disk_pc_rels.clone(),
            admitted_deep_disk_pc_rels: s.admitted_deep_disk_pc_rels.clone(),
            admitted_deep_disk_code_paths: s.admitted_deep_disk_code_paths.clone(),
            watched_disk_code_fps: s.watched_disk_code_fps.clone(),
            observed_project_manifest: s.observed_project_manifest.clone(),
            last_style_id: s.last_style_id().map(str::to_string),
        }
    }

    /// Phase 7 infallible atomic swap of ALL Bucket 1 fields onto `s`, paired with an optional
    /// atomic Bucket 3 [`CollaborationDelta`] under the SAME `SessionWriteGuard`!
    pub fn install_into_session(
        self,
        s: &mut crate::sessions::Session,
        collab_delta: Option<CollaborationDelta>,
    ) {
        s.title = self.title;
        s.engine = self.engine;
        s.render_module_id = self.render_module_id;
        s.project_fonts = self.project_fonts;
        s.project_global_styles = self.project_global_styles;
        s.project_assets_policy = self.project_assets_policy;
        s.project_targets = self.project_targets;
        s.epoch = self.epoch;
        s.rev = self.rev;
        s.active_design_id = self.active_design_id;
        s.designs = self.designs;
        s.removed_designs = self.removed_designs;
        s.sources = self.sources;
        s.pc_entries = self.pc_entries;
        s.workspace = self.workspace;
        s.recent_studio_pc_hashes = self.recent_studio_pc_hashes;
        s.pc_incarnations = self.pc_incarnations;
        s.last_flushed_disk_pc = self.last_flushed_disk_pc;
        s.last_git_head = self.last_git_head;
        s.draft_disk_baselines = self.draft_disk_baselines;
        s.beat_disk_baselines = self.beat_disk_baselines;
        s.beat_host_disk_images = self.beat_host_disk_images;
        s.removed_pc_companions = self.removed_pc_companions;
        s.tracked_companion_disk_fps = self.tracked_companion_disk_fps;
        s.initial_host_disk_fps = self.initial_host_disk_fps;
        s.initial_host_scan_complete = self.initial_host_scan_complete;
        s.initial_host_unscanned_files = self.initial_host_unscanned_files;
        s.initial_host_unscanned_dirs = self.initial_host_unscanned_dirs;
        s.draft_pending_deletes = self.draft_pending_deletes;
        s.last_disk_flushed_non_pc = self.last_disk_flushed_non_pc;
        s.draft_requested_scopes = self.draft_requested_scopes;
        s.draft_hydrated_meta_conflicts = self.draft_hydrated_meta_conflicts;
        s.beat_hydrated_meta_conflicts = self.beat_hydrated_meta_conflicts;
        s.persisted_drafts_hydrated = self.persisted_drafts_hydrated;
        s.persisted_draft_needs_full_rewrite = self.persisted_draft_needs_full_rewrite;
        s.persisted_draft_generation = self.persisted_draft_generation;
        s.persisted_draft_head_exists = self.persisted_draft_head_exists;
        s.single_file_watched_pc_rels = self.single_file_watched_pc_rels;
        s.watched_disk_pc_rels = self.watched_disk_pc_rels;
        s.admitted_deep_disk_pc_rels = self.admitted_deep_disk_pc_rels;
        s.admitted_deep_disk_code_paths = self.admitted_deep_disk_code_paths;
        s.watched_disk_code_fps = self.watched_disk_code_fps;
        s.observed_project_manifest = self.observed_project_manifest;
        s.set_last_style_id(self.last_style_id);

        if let Some(delta) = collab_delta {
            if let Some(floor) = delta.new_retained_rev_floor {
                s.reconciler.invalidate_undo_entries_after_global_restore(floor);
            }
            for lease_id in &delta.revoke_lease_ids {
                if let Some((_lease, deferred)) = s.reconciler.release_lease(lease_id) {
                    s.reconciler.push_pending_deferred(deferred);
                }
            }
            if !delta.anchor_remaps.is_empty() {
                for thread in s.room.threads.values_mut() {
                    if let Some(crate::room::ThreadAnchor::Html {
                        source_id_hint: Some(ref mut cur_id),
                        ..
                    }) = thread.anchor.as_mut()
                    {
                        if let Some(new_id) = delta.anchor_remaps.get(cur_id.as_str()) {
                            *cur_id = new_id.clone();
                        }
                    }
                }
            }
        }
    }
}
