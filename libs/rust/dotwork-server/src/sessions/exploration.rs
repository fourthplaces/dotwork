//! Workspace & SessionStore bridge for the Universal Creative Engine Exploration subsystem.
//!
//! Responsibilities strictly bounded to the Workspace Host seam:
//! - Constructs scoped [`HostCapabilities`] for each spawned exploration worker (without ever
//!   handing `SessionStore`, `WorkspaceTransaction`, or local disk paths to engines).
//! - Persists candidate document patches strictly into private isolated `explore/*` DAG Takes
//!   (NEVER mutating `"main"`, `live_docs`, `undo_stack`, or `s.rev` during exploration).
//! - Executes `exploration_promote` as the SOLE atomic Undoable live-workspace commit.
//! - Spawns exploration runs asynchronously so WebSocket / HTTP handlers never block.

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use std::sync::Arc;

use serde_json::{json, Value};

use crate::designer::VisionImageInput;
use crate::DesignerCapabilities;
use crate::dotproj::PcEntrypoint;
use crate::exploration::{
    ArtifactRef, ArtifactRole, CandidateDocPatch, CancellationSignal, CapImageFuture,
    CapInferenceFuture, CapVisionFuture, CreativeEngine, DescribeContext, EngineEvent,
    ExecutionBudget, ExplorationService, ExplorationSnapshot, HostCapabilities, PreparedRun,
    PromoteCandidateRequest, PromoteReceipt, StartExplorationAck, StartExplorationRequest,
    TasteDelta, TasteSnapshot, VisionGuarantees, WorkspaceBaseSnapshot,
};
use crate::history_engine::BeatKind;
use crate::vision::VisionOp;
use crate::workspace_reactors::WorkspaceChangeReason;
use crate::workspace_store::{DocOp, RetentionPolicy, WorkspaceReader, WorkspaceTransaction};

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
        vision_provider_pinned: caps.provider_pinned,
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

fn designer_has_image_generation(caps: &DesignerCapabilities) -> bool {
    caps.ready
        && (caps.has_gemini
            || caps.has_anthropic
            || caps.provider == "claude-cli"
            || caps.provider == "codex-cli")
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
        let persist_dir = self
            .store
            .try_read_session(&self.workspace_id)
            .and_then(|s| s.source_path.clone());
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

    fn read_candidate(
        &self,
        candidate_id: &str,
        revision: u32,
    ) -> Result<crate::exploration::Candidate, String> {
        self.store
            .exploration
            .get_candidate_revision(&self.exploration_id, candidate_id, revision)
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
        designer_has_image_generation(&self.store.designer.capabilities())
    }

    fn generate_image<'a>(
        &'a self,
        prompt: &'a str,
        reference_images: &'a [VisionImageInput],
    ) -> CapImageFuture<'a> {
        self.store.designer.generate_image(prompt, reference_images)
    }

    fn edit_image<'a>(
        &'a self,
        prompt: &'a str,
        reference_images: &'a [VisionImageInput],
    ) -> CapImageFuture<'a> {
        let cancellation = self.cancellation.clone();
        Box::pin(async move {
            if cancellation.is_cancelled() {
                return Err("Image edit cancelled.".to_string());
            }
            tokio::select! {
                res = self.store.designer.edit_image(prompt, reference_images) => res,
                _ = cancellation.cancelled() => Err("Image edit cancelled.".to_string()),
            }
        })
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
            if let Err(err) = paperclip::parse_document(source, path) {
                errors.push(format!("{path}: {err}"));
            }
        }
        Ok(errors)
    }

    fn has_capture(&self) -> bool {
        true
    }

    fn capture_html_preview<'a>(
        &'a self,
        html: &'a str,
        width: u32,
        height: u32,
    ) -> crate::exploration::CapCaptureFuture<'a> {
        let pool = Arc::clone(&self.store.cdp_pool);
        let html_owned = html.to_string();
        Box::pin(async move {
            use base64::engine::general_purpose::STANDARD as B64;
            use base64::Engine as _;
            let data_url = format!("data:text/html;base64,{}", B64.encode(html_owned.as_bytes()));
            let req = crate::cdp_pool::CdpRenderRequest::new(data_url, width, height, false);
            let res = pool
                .render(&req)
                .await?
                .ok_or_else(|| "Headless Chrome CDP unavailable for visual capture.".to_string())?;
            Ok(res.png_bytes)
        })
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
            let effective_active_pc = patch
                .active_pc_path
                .clone()
                .or_else(|| {
                    patch
                        .pc_files
                        .keys()
                        .find(|k| !k.ends_with("theme.pc") && !k.ends_with("tokens.pc"))
                        .cloned()
                })
                .or_else(|| patch.pc_files.keys().next().cloned());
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
                    effective_active_pc.clone(),
                );
                if let EngineEvent::Candidate {
                    ref mut candidate, ..
                } = envelope.event
                {
                    candidate.draft_take_ref = Some(take_ref);
                    if effective_active_pc.is_some() {
                        candidate.active_pc_path = effective_active_pc;
                    }
                }
            }
        }

        let rev = self
            .store
            .try_read_session(&self.workspace_id)
            .map(|s| s.rev)
            .unwrap_or(0);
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
            has_image_generation: designer_has_image_generation(&ai_caps),
            vision: vision_guarantees_from_caps(&vision_caps),
            has_validation: true,
            has_capture: true,
            client_output_profiles,
        }
    }

    /// Auto-discover any custom `engines/*/schema.json` in `workspace_id` and register a
    /// [`SchemaAgentCreativeEngine`] into the registry if not already registered.
    fn sync_workspace_custom_creative_engines(&self, workspace_id: &str) {
        let engine_files = {
            self.try_read_session(workspace_id)
                .map(|s| s.workspace.text_map_under("engines/"))
                .unwrap_or_default()
        };
        for (rel, content) in engine_files {
            if !rel.ends_with("schema.json") {
                continue;
            }
            if let Ok(engine) = crate::exploration::SchemaAgentCreativeEngine::from_schema_json(&content) {
                let tid = engine.target_id().to_string();
                if self.exploration.registry().get(&tid).is_none() {
                    self.exploration.registry().register(Arc::new(engine));
                }
            }
        }
    }

    /// Negotiate available creative engines, host service guarantees, and client playback profiles.
    pub fn exploration_describe(
        &self,
        workspace_id: &str,
        client_output_profiles: Vec<String>,
    ) -> Result<Value, String> {
        self.sync_workspace_custom_creative_engines(workspace_id);
        let (rev, active_target) = {
            let guard = self.read_session(workspace_id)?;
            let s = &*guard;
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
        let guard = self.read_session(workspace_id)?;
        let s = &*guard;
        let mut pc_files = BTreeMap::new();
        for (rel, content) in s.workspace.text_map_under("pc/") {
            // `text_map_under("pc/")` ALREADY yields canonical PC-relative paths
            // (`card.pc` for `pc/card.pc`, `pc/card.pc` for `pc/pc/card.pc`). Never re-strip `pc/`.
            pc_files.insert(rel, content);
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
        if patch.pc_files.is_empty()
            && patch.extra_text_files.is_empty()
            && patch.asset_digests.is_empty()
        {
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
            if let Ok(clean) = normalize_pc_relative_path(path) {
                tx.ops.push(DocOp::PutText {
                    path: format!("pc/{clean}"),
                    content: content.clone(),
                    media_type: Some("text/x-paperclip".to_string()),
                    retention: Some(RetentionPolicy::Versioned),
                });
            }
        }
        for (path, content) in &patch.extra_text_files {
            if let Some(norm) = normalize_extra_workspace_path(path) {
                tx.ops.push(DocOp::PutText {
                    path: norm,
                    content: content.clone(),
                    media_type: None,
                    retention: Some(RetentionPolicy::Versioned),
                });
            }
        }
        for (asset_path, digest) in &patch.asset_digests {
            if let Some(art) = self.exploration.artifacts().get(workspace_id, digest) {
                if let Ok(clean) = normalize_asset_relative_path(asset_path) {
                    tx.ops.push(DocOp::PutBlob {
                        path: format!("assets/{clean}"),
                        bytes: art.bytes,
                        media_type: Some(art.media_type),
                        retention: Some(RetentionPolicy::Versioned),
                    });
                }
            }
        }

        let take_ref = format!("{EXPLORATION_TAKE_PREFIX}{exploration_id}/{candidate_id}-r{revision}");
        let mut s = self.try_write_session(workspace_id)?;
        // M35 (`P1-02`): Route exploration Take staging through deferred session-aware compaction
        // so threshold auto-compaction NEVER drops beat-keyed conflict/host provenance!
        s.workspace.history_mut().begin_deferred_compaction();
        if s.workspace.history_mut().create_take(&take_ref, None).is_err() {
            s.maybe_auto_compact_and_prune();
            return None;
        }
        let committed = s.workspace.history_mut().commit_tx_on(
            &take_ref,
            tx,
            BeatKind::AiTurn,
            true,
            None,
            Vec::new(),
            None,
        );
        s.maybe_auto_compact_and_prune();
        if committed.is_err() {
            return None;
        }
        Some(take_ref)
    }

    fn spawn_prepared_run(&self, workspace_id: String, prepared: PreparedRun) {
        let Some(store) = self.self_weak.upgrade() else {
            return;
        };
        let exploration_id = prepared.ack.exploration_id.clone();
        let run_id = prepared.ack.run_id.clone();
        let generation = prepared.ack.generation;
        let attempt = prepared.attempt;
        let tasks = prepared.tasks;
        let cancellation = prepared.cancellation;
        let budget = prepared.budget;

        tokio::spawn(async move {
            let host = Arc::new(SessionCapabilitiesHost {
                store: Arc::clone(&store),
                workspace_id,
                exploration_id: exploration_id.clone(),
                run_id: run_id.clone(),
                generation,
                attempt,
                cancellation: cancellation.clone(),
                budget,
            });

            let futs = tasks.into_iter().map(|task| {
                let host = Arc::clone(&host);
                async move {
                    let res = task.engine.explore(&task.request, host.as_ref()).await;
                    if let Err(err) = res {
                        let slot = task.request.target_slot.unwrap_or(0);
                        host.emit(EngineEvent::Failed {
                            slot,
                            code: "engine_error".to_string(),
                            message: err,
                            retryable: true,
                        });
                    }
                }
            });
            futures_util::future::join_all(futs).await;
            host.emit(EngineEvent::Complete);
        });
    }

    /// Non-blocking `exploration.start`: allocates `N` slots, spawns background execution, and
    /// immediately returns [`StartExplorationAck`] without blocking the WS/HTTP/MCP handler.
    pub fn exploration_start(
        &self,
        workspace_id: &str,
        principal_id: &str,
        req: StartExplorationRequest,
    ) -> Result<StartExplorationAck, String> {
        self.sync_workspace_custom_creative_engines(workspace_id);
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
        &self,
        workspace_id: &str,
        principal_id: &str,
        exploration_id: &str,
        run_id: &str,
        slot: usize,
    ) -> Result<StartExplorationAck, String> {
        // Verify workspace exists
        if !self.sessions.contains_key(workspace_id) {
            return Err(format!("Workspace \"{workspace_id}\" not found."));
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
        if !self.sessions.contains_key(workspace_id) {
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
            let guard = self.read_session(workspace_id)?;
            let s = &*guard;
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
            let guard = self.read_session(workspace_id)?;
            let s = &*guard;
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

        let allowed_roots = self.allowed_roots();
        let (committed_rev, committed_tree, reactor_events) = {
            let mut guard = self.write_session(workspace_id)?;
            let s = &mut *guard;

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
            let mut touched_pc_paths: Vec<String> = Vec::new();
            let mut seen_pc_paths: BTreeSet<String> = BTreeSet::new();
            let mut seen_asset_paths: BTreeSet<String> = BTreeSet::new();
            let mut candidate_field_paths: Vec<crate::reconciler::FieldPath> = Vec::new();

            for (path, content) in &patch.pc_files {
                let clean = normalize_pc_relative_path(path)?;
                if !seen_pc_paths.insert(clean.clone()) {
                    return Err(format!(
                        "Refused promotion: duplicate normalized .pc path \"{clean}\"."
                    ));
                }
                let ws_path = format!("pc/{clean}");
                candidate_field_paths.push(crate::reconciler::FieldPath::from_workspace_path(&ws_path));
                touched_pc_paths.push(clean);
                tx.ops.push(DocOp::PutText {
                    path: ws_path,
                    content: content.clone(),
                    media_type: Some("text/x-paperclip".to_string()),
                    retention: Some(RetentionPolicy::Versioned),
                });
            }
            for (path, content) in &patch.extra_text_files {
                let Some(norm) = normalize_extra_workspace_path(path) else {
                    return Err(format!(
                        "Refused promotion: invalid workspace file path \"{path}\"."
                    ));
                };
                candidate_field_paths.push(crate::reconciler::FieldPath::from_workspace_path(&norm));
                tx.ops.push(DocOp::PutText {
                    path: norm,
                    content: content.clone(),
                    media_type: None,
                    retention: Some(RetentionPolicy::Versioned),
                });
            }
            for (asset_path, media_type, bytes) in resolved_assets {
                let clean = normalize_asset_relative_path(&asset_path)?;
                if !seen_asset_paths.insert(clean.clone()) {
                    return Err(format!(
                        "Refused promotion: duplicate normalized asset path \"assets/{clean}\"."
                    ));
                }
                let ws_path = format!("assets/{clean}");
                candidate_field_paths.push(crate::reconciler::FieldPath::from_workspace_path(&ws_path));
                tx.ops.push(DocOp::PutBlob {
                    path: ws_path,
                    bytes,
                    media_type: Some(media_type),
                    retention: Some(RetentionPolicy::Versioned),
                });
            }

            // Build prospective metadata delta BEFORE mutating `s` so FieldLock checks cover metadata too
            let pre_commit_meta = s.capture_meta();
            let mut staged_pc_entries = s.pc_entries.clone();
            if let Some(ref active_pc) = patch.active_pc_path {
                let clean = normalize_pc_relative_path(active_pc)?;
                let target = patch
                    .active_target
                    .clone()
                    .unwrap_or_else(|| candidate.target_id.clone());
                for entry in &mut staged_pc_entries {
                    entry.active = false;
                }
                if let Some(existing) = staged_pc_entries.iter_mut().find(|e| e.path == clean) {
                    existing.target = target;
                    existing.active = true;
                } else {
                    staged_pc_entries.push(PcEntrypoint {
                        id: clean.trim_end_matches(".pc").to_string(),
                        path: clean,
                        target,
                        label: candidate.label.clone(),
                        active: true,
                    });
                }
            }
            let mut candidate_meta = s.capture_meta_with(None, Some(&staged_pc_entries));
            if let Some(ref engine_name) = patch.engine {
                candidate_meta.engine = Some(engine_name.clone());
            }
            for meta_path in crate::history_engine::compose::collect_meta_changed_field_paths(
                &pre_commit_meta,
                &candidate_meta,
            ) {
                candidate_field_paths.push(crate::reconciler::FieldPath::parse(&meta_path));
            }

            // Enforce active reconciler FieldLocks & leases across ALL tx.ops + metadata (`R2-P1-10`, `R3-P1-06`)
            let now_ms = crate::observe::now_epoch_ms();
            s.reconciler
                .check_paths_authorized(author, None, &candidate_field_paths, now_ms)?;

            // Acquire persist lock, verify CAS generation & prior disk fps BEFORE mutating (`R3-P0-01`)
            let will_flush_pc =
                s.source_path.is_some() && !s.is_archive_session() && !touched_pc_paths.is_empty();
            let persist_dir = if will_flush_pc {
                s.draft_persist_anchor()
                    .map(|root| super::live_draft::live_draft_persist_dir(root))
            } else {
                None
            };
            let held_persist_lock = if let Some(ref dir) = persist_dir {
                let lock = crate::history_engine::persist::acquire_persist_lock(dir)?;
                self.verify_persisted_generation_for_write(s, dir)?;
                Some((dir.clone(), lock))
            } else {
                None
            };
            let pre_mutation_tree_sha = s.workspace.history().live_tree_sha256().to_string();
            let verified_prior_fps = if will_flush_pc {
                let pc_ws_paths: Vec<String> = touched_pc_paths
                    .iter()
                    .map(|clean| format!("pc/{clean}"))
                    .collect();
                let pre_fps: BTreeMap<String, String> = pc_ws_paths
                    .iter()
                    .filter_map(|p| s.observed_pc_disk_fp(p).map(|fp| (p.clone(), fp)))
                    .collect();
                Some(super::live_draft::verify_disk_matches_snapshot_fps(
                    s,
                    &pc_ws_paths,
                    &pre_fps,
                )?)
            } else {
                None
            };

            let rollback_snap = s.capture_rollback_snapshot();
            s.pc_entries = staged_pc_entries;
            if let Some(ref engine_name) = patch.engine {
                s.engine = Some(engine_name.clone());
            }

            tx.next_meta = Some(s.capture_meta());
            let commit = match s.commit_workspace_preserving_provenance(tx) {
                Ok(c) => c,
                Err(err) => {
                    s.restore_rollback_snapshot(rollback_snap);
                    return Err(err);
                }
            };
            s.rev = commit.rev;
            // Authorize ALL reactor-induced metadata & derived doc writes against active locks/leases (`R3-P1-06`)
            let (report, _derived_doc_paths) = match s.run_candidate_reactors_and_authorize_with_derived(
                &self.reactors,
                &commit.changed_paths,
                WorkspaceChangeReason::Commit,
                &pre_commit_meta,
                Some(author),
                None,
                true,
            ) {
                Ok(pair) => pair,
                Err(err) => {
                    s.restore_rollback_snapshot(rollback_snap);
                    return Err(err);
                }
            };
            if will_flush_pc {
                // Two-store atomic commit (`R3-P0-01`, `.fractal/FLOOR.md` settled ruling):
                // Hold `disk_guard` open through CAS head rename (`tx_id` commit marker).
                // On any CAS error before head rename, roll back BOTH disk AND memory cleanly!
                static PROMOTE_TX_SEQ: std::sync::atomic::AtomicU64 =
                    std::sync::atomic::AtomicU64::new(1);
                let tx_id = format!(
                    "promote-{}-{}-{}",
                    std::process::id(),
                    crate::observe::now_epoch_ms(),
                    PROMOTE_TX_SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
                );
                let cas_commit_marker = match held_persist_lock {
                    Some((ref dir, ref lock)) => {
                        match crate::history_engine::persist::next_head_generation_strict(dir) {
                            Ok(target_gen) => Some(crate::sessions::DiskTxCasCommitMarker {
                                cas_dir: lock.dir().to_string_lossy().to_string(),
                                target_generation: target_gen,
                                tx_id: tx_id.clone(),
                            }),
                            Err(err) => {
                                s.restore_rollback_snapshot(rollback_snap);
                                return Err(err);
                            }
                        }
                    }
                    None => None,
                };
                let empty_non_pc: BTreeMap<String, PathBuf> = BTreeMap::new();
                let empty_deletes: BTreeSet<String> = BTreeSet::new();
                let (prepared_disk_commit, disk_guard) =
                    match super::live_draft::flush_main_commit_to_disk_two_phase(
                        s,
                        &commit.changed_paths,
                        &empty_non_pc,
                        &allowed_roots,
                        true,
                        None,
                        &empty_deletes,
                        verified_prior_fps.as_ref(),
                        cas_commit_marker,
                        &pre_mutation_tree_sha,
                        &pre_commit_meta,
                        held_persist_lock.as_ref().map(|(_, lock)| lock),
                    ) {
                        Ok(pair) => pair,
                        Err(err) => {
                            s.restore_rollback_snapshot(rollback_snap);
                            return Err(format!("Failed to persist promoted .pc files to disk: {err}"));
                        }
                    };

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
                                "Failed to persist promoted history CAS after disk staging: {err}"
                            )) {
                                Err(e) => e,
                                Ok(_) => err,
                            };
                            s.restore_rollback_snapshot(rollback_snap);
                            return Err(format!("Failed to persist promoted history CAS: {rb_err}"));
                        }
                    }
                } else {
                    None
                };

                if held_persist_lock.is_some() {
                    let _ = disk_guard.finalize_after_cas_commit(cas_warn.is_none());
                } else {
                    let _ = disk_guard.finalize_disk_only();
                }
                let _ = prepared_disk_commit.commit_session_trackers(s);
            }
            if !touched_pc_paths.is_empty() {
                s.snapshot_pc_files_at_current_rev(&touched_pc_paths);
            }
            let tree = s.workspace.history().live_tree_sha256().to_string();
            (s.rev, tree, report.events)
        };

        for ev in reactor_events {
            self.emit(workspace_id, &ev.event_type, committed_rev, ev.payload);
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

/// Validates a canonical PC-relative path (`card.pc` for `pc/card.pc`, `pc/card.pc` for
/// `pc/pc/card.pc`). NEVER strips a `pc/` directory prefix so nested `pc/pc/...` files keep
/// distinct identities from root `pc/...` files (`R3-P0-02`).
fn normalize_pc_relative_path(raw: &str) -> Result<String, String> {
    let mut clean = raw.trim();
    loop {
        if let Some(rest) = clean.strip_prefix('/') {
            clean = rest;
        } else if let Some(rest) = clean.strip_prefix("./") {
            clean = rest;
        } else {
            break;
        }
    }
    if clean.is_empty()
        || clean.contains("..")
        || clean.contains('\\')
        || clean.split('/').any(|seg| seg.is_empty() || seg == ".")
    {
        return Err(format!("Refused promotion: invalid .pc path \"{raw}\"."));
    }
    Ok(clean.to_string())
}

/// Validates an asset path relative to `assets/`, stripping a single leading `assets/` prefix at most once.
fn normalize_asset_relative_path(raw: &str) -> Result<String, String> {
    let mut clean = raw.trim();
    loop {
        if let Some(rest) = clean.strip_prefix('/') {
            clean = rest;
        } else if let Some(rest) = clean.strip_prefix("./") {
            clean = rest;
        } else {
            break;
        }
    }
    let clean = clean.strip_prefix("assets/").unwrap_or(clean);
    if clean.is_empty()
        || clean.contains("..")
        || clean.contains('\\')
        || clean.split('/').any(|seg| seg.is_empty() || seg == ".")
    {
        return Err(format!("Refused promotion: invalid asset path \"{raw}\"."));
    }
    Ok(clean.to_string())
}

/// Validates and normalizes additional workspace text paths emitted by multi-file creative engines
/// (e.g. `shaders/flow.wgsl`, `code/behavior.ts`, `engines/liquid/engine.ts`).
/// Rejects path traversal and restricts writes strictly to safe workspace namespaces.
fn normalize_extra_workspace_path(raw: &str) -> Option<String> {
    let clean = raw.trim().trim_start_matches('/').trim_start_matches("./");
    if clean.is_empty() || clean.contains("..") || clean.contains('\\') {
        return None;
    }
    if clean.starts_with("pc/")
        || clean.starts_with("code/")
        || clean.starts_with("shaders/")
        || clean.starts_with("engines/")
        || clean.starts_with("assets/")
    {
        Some(clean.to_string())
    } else {
        None
    }
}

#[cfg(test)]
mod hero_peel_host_tests {
    use std::sync::atomic::Ordering;

    use super::*;
    use crate::exploration::engines::brushwork_hero::peel_hero_with_host;
    use crate::exploration::engines::brushwork_hero::test_support::{
        hero_png, layer, plan, FakeEdit, FakeHeroDesigner,
    };
    use crate::vision::{VisionCapabilities, VisionFuture, VisionProvider};

    /// Vision provider relying on unpinned vision guarantees (allowing engine-owned hero peel via `HostCapabilities`).
    struct DefaultPeelVision;

    impl VisionProvider for DefaultPeelVision {
        fn capabilities(&self) -> VisionCapabilities {
            VisionCapabilities {
                ready: false,
                provider: "none".to_string(),
                coreml_available: false,
                qwen_available: false,
                ops: Vec::new(),
                provider_pinned: false,
            }
        }
        fn run<'a>(&'a self, _op: VisionOp, _image_bytes: &'a [u8]) -> VisionFuture<'a> {
            Box::pin(async { Err("unused".to_string()) })
        }
    }

    fn host_with(designer: Arc<FakeHeroDesigner>, max_concurrency: usize) -> SessionCapabilitiesHost {
        let store = SessionStore::new(designer, Arc::new(DefaultPeelVision), false);
        SessionCapabilitiesHost {
            store,
            workspace_id: "ws-hero".to_string(),
            exploration_id: "exp-hero".to_string(),
            run_id: "run-hero".to_string(),
            generation: 1,
            attempt: 0,
            cancellation: CancellationSignal::new(),
            budget: ExecutionBudget {
                max_concurrency,
                deadline_ms: 60_000,
            },
        }
    }

    fn five_layer_plan() -> Value {
        plan(vec![
            layer("sky_base", "Sky"),
            layer("far", "Far hills"),
            layer("mid", "Village"),
            layer("light", "Village windows"),
            layer("character", "Wanderer"),
        ])
    }

    #[tokio::test]
    async fn hero_session_host_delegates_peel_through_vision_provider_with_designer() {
        let fake = FakeHeroDesigner::with_delay(
            vec![Ok(five_layer_plan())],
            |_| FakeEdit::Correct { w: 80, h: 60 },
            |idx| (6 - idx as u64) * 3,
        );
        let host = host_with(Arc::clone(&fake), 2);
        let res = peel_hero_with_host(&host, &hero_png(80, 60), 8).await.unwrap();
        let ids: Vec<&str> = res.layers.iter().map(|l| l.id.as_str()).collect();
        assert_eq!(ids, vec!["sky_base_0", "far_1", "mid_2", "light_3", "character_4"]);
        assert_eq!(fake.director_calls.load(Ordering::SeqCst), 1);
        assert_eq!(fake.edit_calls.load(Ordering::SeqCst), 5);
        assert_eq!(
            fake.max_in_flight.load(Ordering::SeqCst),
            2,
            "requested fan-out is clamped to the run budget"
        );
    }

    #[tokio::test]
    async fn hero_session_host_peel_honours_cancellation() {
        let fake = FakeHeroDesigner::new(vec![Ok(five_layer_plan())], |_| FakeEdit::Correct {
            w: 80,
            h: 60,
        });
        let host = host_with(Arc::clone(&fake), 3);
        host.cancellation.cancel();
        let err = peel_hero_with_host(&host, &hero_png(80, 60), 3).await.unwrap_err();
        assert!(err.contains("cancelled"), "{err}");
        assert_eq!(fake.director_calls.load(Ordering::SeqCst), 0);

        let slow = FakeHeroDesigner::with_delay(
            vec![Ok(five_layer_plan())],
            |_| FakeEdit::Correct { w: 80, h: 60 },
            |_| 30_000,
        );
        let host = host_with(Arc::clone(&slow), 3);
        let signal = host.cancellation.clone();
        tokio::spawn(async move {
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
            signal.cancel();
        });
        let err = peel_hero_with_host(&host, &hero_png(80, 60), 3).await.unwrap_err();
        assert!(err.contains("cancelled"), "{err}");
        assert!(slow.edit_calls.load(Ordering::SeqCst) >= 1, "edits were in flight");
    }
}
