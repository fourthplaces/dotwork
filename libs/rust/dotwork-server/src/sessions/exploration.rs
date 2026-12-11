//! Workspace & SessionStore bridge for the Universal Creative Engine Exploration subsystem.
//!
//! Responsibilities strictly bounded to the Workspace Host seam:
//! - Constructs scoped [`HostCapabilities`] for each spawned exploration worker (without ever
//!   handing `SessionStore`, `WorkspaceTransaction`, or local disk paths to engines).
//! - Persists candidate document patches strictly into private isolated `explore/*` DAG Takes
//!   (NEVER mutating `"main"`, `live_docs`, `undo_stack`, or `s.rev` during exploration).
//! - Executes `exploration_promote` as the SOLE atomic Undoable live-workspace commit.
//! - Spawns exploration runs asynchronously so WebSocket / HTTP handlers never block.

use std::collections::BTreeMap;
use std::sync::Arc;

use serde_json::{json, Value};

use crate::designer::VisionImageInput;
use crate::dotproj::PcEntrypoint;
use crate::exploration::{
    ArtifactRef, ArtifactRole, CandidateDocPatch, CancellationSignal, CapImageFuture,
    CapInferenceFuture, CapVisionFuture, DescribeContext, EngineEvent, ExecutionBudget,
    ExplorationService, ExplorationSnapshot, HostCapabilities, PreparedRun,
    PromoteCandidateRequest, PromoteReceipt, StartExplorationAck, StartExplorationRequest,
    TasteDelta, TasteSnapshot, VisionGuarantees, WorkspaceBaseSnapshot,
};
use crate::history_engine::BeatKind;
use crate::vision::{VisionOp, VisionResult};
use crate::workspace_reactors::WorkspaceChangeReason;
use crate::workspace_store::{DocOp, RetentionPolicy, WorkspaceTransaction};

use super::SessionStore;

/// Prefix for private exploration Takes stored inside `GraphHistoryStore` (excluded from public
/// Change Reel history enumeration and production exports).
pub const EXPLORATION_TAKE_PREFIX: &str = "explore/";

fn vision_guarantees_from_caps(caps: &crate::vision::VisionCapabilities) -> VisionGuarantees {
    let provider_lower = caps.provider.to_ascii_lowercase();
    let supports_independent_layers = caps.qwen_available || provider_lower.contains("qwen");
    let has_decompose = caps.ops.iter().any(|op| op == "decompose");
    let has_cutout = caps.ops.iter().any(|op| op == "cutout") || caps.coreml_available;
    VisionGuarantees {
        subject_cutout: caps.ready && (has_cutout || has_decompose),
        layer_decomposition: caps.ready && has_decompose,
        max_layers: if supports_independent_layers {
            6
        } else if caps.ready && has_cutout {
            2
        } else {
            0
        },
        supports_independent_layers,
    }
}

/// Scoped, capability-gated bridge injected into one [`CreativeEngine::explore`] execution.
struct SessionCapabilitiesHost {
    store: Arc<SessionStore>,
    workspace_id: String,
    exploration_id: String,
    run_id: String,
    generation: u64,
    attempt: u32,
    cancellation: CancellationSignal,
    budget: ExecutionBudget,
}

impl HostCapabilities for SessionCapabilitiesHost {
    fn read_artifact(&self, digest: &str) -> Result<(String, Vec<u8>), String> {
        if let Some(art) = self
            .store
            .exploration
            .artifacts()
            .get(&self.workspace_id, digest)
        {
            return Ok((art.media_type, art.bytes));
        }
        // Fallback read-only lookup from workspace content-addressed BlobStore (without mutating `sources/*`).
        let persist_dir = {
            let guard = self.store.sessions.read();
            guard
                .get(&self.workspace_id)
                .and_then(|s| s.source_path.clone())
        };
        if let Some((mime, bytes)) =
            self.store
                .blobs
                .get_with_dir(&self.workspace_id, digest, persist_dir.as_deref())
        {
            return Ok((mime, bytes));
        }
        Err(format!(
            "Artifact \"{digest}\" not found in workspace \"{}\".",
            self.workspace_id
        ))
    }

    fn write_artifact(
        &self,
        bytes: &[u8],
        filename: &str,
        media_type: &str,
        role: ArtifactRole,
        format: &str,
        format_version: u32,
        requires: Vec<String>,
    ) -> Result<ArtifactRef, String> {
        Ok(self.store.exploration.artifacts().put(
            &self.workspace_id,
            bytes,
            filename,
            media_type,
            role,
            format,
            format_version,
            requires,
        ))
    }

    fn has_inference(&self) -> bool {
        self.store.designer.capabilities().ready
    }

    fn inference_json<'a>(
        &'a self,
        system_prompt: &'a str,
        user_prompt: &'a str,
        images: &'a [VisionImageInput],
    ) -> CapInferenceFuture<'a> {
        self.store
            .designer
            .vision_json(system_prompt, user_prompt, images)
    }

    fn has_image_generation(&self) -> bool {
        let caps = self.store.designer.capabilities();
        caps.ready && caps.has_gemini
    }

    fn generate_image<'a>(
        &'a self,
        prompt: &'a str,
        reference_images: &'a [VisionImageInput],
    ) -> CapImageFuture<'a> {
        self.store.designer.generate_image(prompt, reference_images)
    }

    fn vision_guarantees(&self) -> VisionGuarantees {
        vision_guarantees_from_caps(&self.store.vision.capabilities())
    }

    fn run_vision<'a>(&'a self, op: VisionOp, image_bytes: &'a [u8]) -> CapVisionFuture<'a> {
        self.store.vision.run(op, image_bytes)
    }

    fn validate_pc_draft(&self, pc_files: &BTreeMap<String, String>) -> Result<Vec<String>, String> {
        let mut errors = Vec::new();
        for (path, source) in pc_files {
            if let Err(err) = paperclip::parse(source) {
                errors.push(format!("{path}: {err}"));
            }
        }
        Ok(errors)
    }

    fn cancellation(&self) -> CancellationSignal {
        self.cancellation.clone()
    }

    fn budget(&self) -> ExecutionBudget {
        self.budget
    }

    fn emit(&self, event: EngineEvent) {
        let Some((mut envelope, persisted_patch)) = self.store.exploration.record_event(
            &self.exploration_id,
            &self.run_id,
            self.generation,
            self.attempt,
            event,
        ) else {
            // Fenced stale generation: drop silently so superseded runs never hijack active state.
            return;
        };

        // If this candidate carried a document patch, stage it strictly into a private isolated
        // `explore/*` DAG Take (ZERO live workspace / main / undo / rev mutation!).
        if let Some((cand_id, cand_rev, patch)) = persisted_patch {
            if let Some(take_ref) = self.store.stage_exploration_take(
                &self.workspace_id,
                &self.exploration_id,
                &cand_id,
                cand_rev,
                &patch,
            ) {
                self.store.exploration.set_candidate_take_ref(
                    &self.exploration_id,
                    &cand_id,
                    cand_rev,
                    take_ref.clone(),
                );
                if let EngineEvent::Candidate {
                    ref mut candidate, ..
                } = envelope.event
                {
                    candidate.draft_take_ref = Some(take_ref);
                }
            }
        }

        let rev = {
            let guard = self.store.sessions.read();
            guard.get(&self.workspace_id).map(|s| s.rev).unwrap_or(0)
        };
        if let Ok(payload) = serde_json::to_value(&envelope) {
            self.store
                .emit(&self.workspace_id, "exploration_event", rev, payload);
        }
    }
}

impl SessionStore {
    /// Access the host-owned [`ExplorationService`] (for registering built-in, custom, or test engines).
    pub fn exploration(&self) -> &Arc<ExplorationService> {
        &self.exploration
    }

    /// Build semantic [`DescribeContext`] from live host services (never leaking provider names).
    pub fn exploration_describe_context(&self, client_output_profiles: Vec<String>) -> DescribeContext {
        let ai_caps = self.designer.capabilities();
        let vision_caps = self.vision.capabilities();
        DescribeContext {
            has_inference: ai_caps.ready,
            has_image_generation: ai_caps.ready && ai_caps.has_gemini,
            vision: vision_guarantees_from_caps(&vision_caps),
            has_validation: true,
            has_capture: false,
            client_output_profiles,
        }
    }

    /// Negotiate available creative engines, host service guarantees, and client playback profiles.
    pub fn exploration_describe(
        &self,
        workspace_id: &str,
        client_output_profiles: Vec<String>,
    ) -> Result<Value, String> {
        let (rev, active_target) = {
            let guard = self.sessions.read();
            let s = guard
                .get(workspace_id)
                .ok_or_else(|| format!("Workspace \"{workspace_id}\" not found."))?;
            let active = s
                .pc_entries
                .iter()
                .find(|e| e.active)
                .map(|e| e.target.clone())
                .or_else(|| s.engine.clone())
                .unwrap_or_else(|| "html".to_string());
            (s.rev, active)
        };
        let ctx = self.exploration_describe_context(client_output_profiles);
        let engines = self.exploration.describe(&ctx);
        let taste = self.exploration.taste_snapshot(workspace_id);
        Ok(json!({
            "protocolVersion": crate::exploration::EXPLORATION_PROTOCOL_VERSION,
            "workspaceId": workspace_id,
            "rev": rev,
            "activeTarget": active_target,
            "hostCapabilities": ctx,
            "taste": taste,
            "engines": engines,
        }))
    }

    fn workspace_base_snapshot(&self, workspace_id: &str) -> Result<WorkspaceBaseSnapshot, String> {
        let guard = self.sessions.read();
        let s = guard
            .get(workspace_id)
            .ok_or_else(|| format!("Workspace \"{workspace_id}\" not found."))?;
        let mut pc_files = BTreeMap::new();
        for (rel, content) in s.workspace.text_map_under("pc/") {
            let clean = rel.strip_prefix("pc/").unwrap_or(&rel).to_string();
            pc_files.insert(clean, content);
        }
        Ok(WorkspaceBaseSnapshot {
            epoch: s.epoch,
            rev: s.rev,
            tree_sha256: s.workspace.history().live_tree_sha256().to_string(),
            pc_files,
        })
    }

    /// Stage a candidate's [`CandidateDocPatch`] strictly into a private isolated DAG Take
    /// (`explore/<exp>/<cand>-r<rev>`). NEVER mutates `"main"`, `live_docs`, `undo_stack`, or `s.rev`.
    fn stage_exploration_take(
        &self,
        workspace_id: &str,
        exploration_id: &str,
        candidate_id: &str,
        revision: u32,
        patch: &CandidateDocPatch,
    ) -> Option<String> {
        if patch.pc_files.is_empty() && patch.asset_digests.is_empty() {
            return None;
        }
        let mut tx = WorkspaceTransaction::new(
            "exploration",
            "ai",
            patch
                .summary
                .clone()
                .unwrap_or_else(|| format!("Explore {candidate_id}@r{revision}")),
        );
        for (path, content) in &patch.pc_files {
            let clean = path.trim_start_matches('/').trim_start_matches("pc/");
            tx.ops.push(DocOp::PutText {
                path: format!("pc/{clean}"),
                content: content.clone(),
                media_type: Some("text/x-paperclip".to_string()),
                retention: Some(RetentionPolicy::Versioned),
            });
        }
        for (asset_path, digest) in &patch.asset_digests {
            if let Some(art) = self.exploration.artifacts().get(workspace_id, digest) {
                let clean = asset_path.trim_start_matches('/').trim_start_matches("assets/");
                tx.ops.push(DocOp::PutBlob {
                    path: format!("assets/{clean}"),
                    bytes: art.bytes,
                    media_type: Some(art.media_type),
                    retention: Some(RetentionPolicy::Versioned),
                });
            }
        }

        let take_ref = format!("{EXPLORATION_TAKE_PREFIX}{exploration_id}/{candidate_id}-r{revision}");
        let mut guard = self.sessions.write();
        let s = guard.get_mut(workspace_id)?;
        let history = s.workspace.history_mut();
        if history.create_take(&take_ref, None).is_err() {
            return None;
        }
        if history
            .commit_tx_on(&take_ref, tx, BeatKind::AiApply, true, None, Vec::new(), None)
            .is_err()
        {
            return None;
        }
        Some(take_ref)
    }

    fn spawn_prepared_run(self: &Arc<Self>, workspace_id: String, prepared: PreparedRun) {
        let store = Arc::clone(self);
        let exploration_id = prepared.ack.exploration_id.clone();
        let run_id = prepared.ack.run_id.clone();
        let generation = prepared.ack.generation;
        let attempt = prepared.attempt;
        let engine = prepared.engine;
        let request = prepared.request;
        let cancellation = prepared.cancellation;
        let budget = prepared.budget;

        tokio::spawn(async move {
            let host = SessionCapabilitiesHost {
                store: Arc::clone(&store),
                workspace_id,
                exploration_id: exploration_id.clone(),
                run_id: run_id.clone(),
                generation,
                attempt,
                cancellation: cancellation.clone(),
                budget,
            };

            let res = engine.explore(&request, &host).await;
            if let Err(err) = res {
                let slot = request.target_slot.unwrap_or(0);
                host.emit(EngineEvent::Failed {
                    slot,
                    code: "engine_error".to_string(),
                    message: err,
                    retryable: true,
                });
            }
            host.emit(EngineEvent::Complete);
        });
    }

    /// Non-blocking `exploration.start`: allocates `N` slots, spawns background execution, and
    /// immediately returns [`StartExplorationAck`] without blocking the WS/HTTP handler.
    pub fn exploration_start(
        self: &Arc<Self>,
        workspace_id: &str,
        principal_id: &str,
        req: StartExplorationRequest,
    ) -> Result<StartExplorationAck, String> {
        let base_ws = self.workspace_base_snapshot(workspace_id)?;
        let describe_ctx = self.exploration_describe_context(req.output_profiles.clone());
        match self
            .exploration
            .prepare_start(workspace_id, principal_id, base_ws, &describe_ctx, req)?
        {
            Ok(prepared) => {
                let ack = prepared.ack.clone();
                self.spawn_prepared_run(workspace_id.to_string(), prepared);
                Ok(ack)
            }
            Err(idempotent_replay_ack) => Ok(idempotent_replay_ack),
        }
    }

    /// Non-blocking single-slot `exploration.retry`: regenerates ONLY `slot` without touching
    /// healthy sibling slots.
    pub fn exploration_retry(
        self: &Arc<Self>,
        workspace_id: &str,
        principal_id: &str,
        exploration_id: &str,
        run_id: &str,
        slot: usize,
    ) -> Result<StartExplorationAck, String> {
        // Verify workspace exists
        {
            let guard = self.sessions.read();
            if !guard.contains_key(workspace_id) {
                return Err(format!("Workspace \"{workspace_id}\" not found."));
            }
        }
        let prepared = self.exploration.prepare_retry(
            workspace_id,
            principal_id,
            exploration_id,
            run_id,
            slot,
        )?;
        let ack = prepared.ack.clone();
        self.spawn_prepared_run(workspace_id.to_string(), prepared);
        Ok(ack)
    }

    pub fn exploration_cancel(
        &self,
        workspace_id: &str,
        principal_id: &str,
        exploration_id: &str,
        run_id: Option<&str>,
        slot: Option<usize>,
    ) -> Result<bool, String> {
        self.exploration
            .cancel(workspace_id, principal_id, exploration_id, run_id, slot)
    }

    pub fn exploration_get(
        &self,
        workspace_id: &str,
        principal_id: &str,
        exploration_id: &str,
        after_sequence: Option<u64>,
    ) -> Result<ExplorationSnapshot, String> {
        self.exploration
            .get(workspace_id, principal_id, exploration_id, after_sequence)
    }

    pub fn exploration_favorite(
        &self,
        workspace_id: &str,
        principal_id: &str,
        exploration_id: &str,
        candidate_id: &str,
        favorited: bool,
    ) -> Result<Vec<String>, String> {
        self.exploration.set_favorite(
            workspace_id,
            principal_id,
            exploration_id,
            candidate_id,
            favorited,
        )
    }

    pub fn exploration_get_taste(&self, workspace_id: &str) -> Result<TasteSnapshot, String> {
        if !self.sessions.read().contains_key(workspace_id) {
            return Err(format!("Workspace \"{workspace_id}\" not found."));
        }
        Ok(self.exploration.taste_snapshot(workspace_id))
    }

    pub fn exploration_approve_taste(
        &self,
        workspace_id: &str,
        delta: &TasteDelta,
    ) -> Result<TasteSnapshot, String> {
        let rev = {
            let guard = self.sessions.read();
            let s = guard
                .get(workspace_id)
                .ok_or_else(|| format!("Workspace \"{workspace_id}\" not found."))?;
            s.rev
        };
        let next = self.exploration.approve_taste_delta(workspace_id, delta);
        if let Ok(payload) = serde_json::to_value(&next) {
            self.emit(workspace_id, "taste_memory_updated", rev, payload);
        }
        Ok(next)
    }

    pub fn exploration_get_artifact(
        &self,
        workspace_id: &str,
        digest: &str,
    ) -> Result<(String, Vec<u8>), String> {
        if let Some(art) = self.exploration.artifacts().get(workspace_id, digest) {
            return Ok((art.media_type, art.bytes));
        }
        Err(format!(
            "Exploration artifact \"{digest}\" not found in workspace \"{workspace_id}\"."
        ))
    }

    /// The SOLE operation allowed to mutate live workspace state from an exploration.
    /// Commits the chosen immutable candidate revision in ONE atomic Undoable `WorkspaceTransaction`.
    pub fn exploration_promote(
        &self,
        workspace_id: &str,
        principal_id: &str,
        author: &str,
        req: PromoteCandidateRequest,
    ) -> Result<PromoteReceipt, String> {
        let (current_rev, current_tree) = {
            let guard = self.sessions.read();
            let s = guard
                .get(workspace_id)
                .ok_or_else(|| format!("Workspace \"{workspace_id}\" not found."))?;
            (s.rev, s.workspace.history().live_tree_sha256().to_string())
        };

        let (candidate, patch, req_digest) = match self.exploration.prepare_promote(
            workspace_id,
            principal_id,
            current_rev,
            &current_tree,
            &req,
        )? {
            Ok(tuple) => tuple,
            Err(existing_receipt) => return Ok(existing_receipt),
        };

        // Resolve all referenced artifact bytes BEFORE acquiring the workspace write lock.
        let mut resolved_assets: Vec<(String, String, Vec<u8>)> = Vec::new();
        for (asset_path, digest) in &patch.asset_digests {
            let Some(art) = self.exploration.artifacts().get(workspace_id, digest) else {
                return Err(format!(
                    "Cannot promote candidate \"{}@{}\": missing artifact digest \"{digest}\".",
                    candidate.id, candidate.revision
                ));
            };
            resolved_assets.push((asset_path.clone(), art.media_type, art.bytes));
        }

        let label = req
            .label
            .clone()
            .filter(|s| !s.trim().is_empty())
            .or_else(|| patch.summary.clone())
            .unwrap_or_else(|| format!("Promote {} ({})", candidate.label, candidate.target_id));

        let (committed_rev, committed_tree, reactor_events) = {
            let mut guard = self.sessions.write();
            let s = guard
                .get_mut(workspace_id)
                .ok_or_else(|| format!("Workspace \"{workspace_id}\" not found."))?;

            // Re-check optimistic concurrency under write lock so concurrent commits never slip through.
            if !req.force_reconcile {
                let live_tree = s.workspace.history().live_tree_sha256();
                if s.rev != current_rev || live_tree != current_tree {
                    return Err(format!(
                        "Stale promotion conflict: workspace changed concurrently (rev {} -> {}).",
                        current_rev, s.rev
                    ));
                }
            }

            let mut tx = WorkspaceTransaction::new(author, "user", label);
            for (path, content) in &patch.pc_files {
                let clean = path.trim_start_matches('/').trim_start_matches("pc/");
                tx.ops.push(DocOp::PutText {
                    path: format!("pc/{clean}"),
                    content: content.clone(),
                    media_type: Some("text/x-paperclip".to_string()),
                    retention: Some(RetentionPolicy::Versioned),
                });
            }
            for (asset_path, media_type, bytes) in resolved_assets {
                let clean = asset_path.trim_start_matches('/').trim_start_matches("assets/");
                tx.ops.push(DocOp::PutBlob {
                    path: format!("assets/{clean}"),
                    bytes,
                    media_type: Some(media_type),
                    retention: Some(RetentionPolicy::Versioned),
                });
            }

            if let Some(ref active_pc) = patch.active_pc_path {
                let clean = active_pc.trim_start_matches('/').trim_start_matches("pc/");
                let target = patch
                    .active_target
                    .clone()
                    .unwrap_or_else(|| candidate.target_id.clone());
                for entry in &mut s.pc_entries {
                    entry.active = false;
                }
                if let Some(existing) = s.pc_entries.iter_mut().find(|e| e.path == clean) {
                    existing.target = target;
                    existing.active = true;
                } else {
                    s.pc_entries.push(PcEntrypoint {
                        id: clean.trim_end_matches(".pc").to_string(),
                        path: clean.to_string(),
                        target,
                        label: candidate.label.clone(),
                        active: true,
                    });
                }
            }
            if let Some(ref engine_name) = patch.engine {
                s.engine = Some(engine_name.clone());
            }

            tx.next_meta = Some(s.capture_meta());
            let commit = s.workspace.commit(tx)?;
            s.rev = commit.rev;
            let report = s.run_reactors(
                &self.reactors,
                &commit.changed_paths,
                WorkspaceChangeReason::TransactionCommit,
            );
            let tree = s.workspace.history().live_tree_sha256().to_string();
            (s.rev, tree, report.events)
        };

        for (ev_type, payload) in reactor_events {
            self.emit(workspace_id, &ev_type, committed_rev, payload);
        }

        let receipt = self
            .exploration
            .record_promote(&req, req_digest, committed_rev, committed_tree);
        if let Ok(payload) = serde_json::to_value(&receipt) {
            self.emit(workspace_id, "exploration_promoted", committed_rev, payload);
        }
        Ok(receipt)
    }
}
