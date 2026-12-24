//! THE single write funnel (`WorkspaceCommitKernel`) for all workspace mutations.
//!
//! Every commit — Studio edits, reconciler batches, `/tx`, Keep, metadata confirmation,
//! staged draft apply, Undo/Redo/Restore, and external disk watcher ingest — flows through
//! `WorkspaceCommitKernel`, guaranteeing:
//! 1. Exclusive single-owner [`ProjectRootLock`] held for the project root.
//! 2. Pre-commit lock/lease/base_rev authorization over direct + induced paths.
//! 3. Tinkertank [`TakeLifecycleMachine`] & [`StagedDraftMachine`] transition enforcement.
//! 4. Unforgeable `attest` receipt verification for staged drafts, confirm, and Keep.
//! 5. Single [`Reconciler::record_publication`] finalizer on EVERY irreversible commit.
//! 6. Single ACID SQLite WAL transaction (`SqliteLedger::save_all`) + crash-recoverable
//!    [`HostDiskPublisher`] (`shared/rust/durable` `sqlite`).

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use clock::Clock;
use dotwork_workspace_core::machines::staged_draft_gen::{
    StagedDraftEvent, StagedDraftMachine, StagedDraftState,
};
use dotwork_workspace_core::machines::take_lifecycle_gen::{
    TakeLifecycleEvent, TakeLifecycleMachine, TakeLifecycleState,
};
use dotwork_workspace_core::{
    collect_meta_changed_field_paths, issue_prepared_keep_receipt, issue_staged_draft_receipt,
    sha256_hex, verify_prepared_keep_receipt, verify_staged_draft_receipt, Actor, BeatKind,
    BeatProvenance, CommitIntent, ConflictPolicy, ConflictProvenance, DocKind, DocOp,
    EffectiveTakeIntent, FieldPath, FileMutation, HistoryGraph, HostDiskState, IncarnationId,
    NavigateAction, PcRelPath, PreparedKeepBasis, ProjectMetaState, Reconciler, SerializedReceipt,
    StagedDraftBasis, StagedDraftRules, TakeLifecycleRules, WorkspacePath, WorkspaceTx, MAIN_REF,
};
use serde::{Deserialize, Serialize};

use crate::error::StoreError;
use crate::ledger::{PersistedPreparedKeep, PersistedStagedDraft, SqliteLedger};
use crate::lock::ProjectRootLock;
use crate::publisher::{HostDiskPublisher, HostPublishOp};

/// Result returned by [`WorkspaceCommitKernel::execute`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KernelOutcome {
    pub rev: u64,
    pub ref_name: String,
    pub beat_id: Option<String>,
    pub changed_paths: Vec<WorkspacePath>,
    pub mutated: bool,
}

/// Result returned by [`WorkspaceCommitKernel::prepare_keep`].
#[derive(Debug, Clone)]
pub struct PreparedKeepResult {
    pub intent: EffectiveTakeIntent,
    pub receipt: SerializedReceipt,
    pub ready_to_keep: bool,
}

/// Payload persisted for a staged exploration draft.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StagedDraftPayload {
    pub label: String,
    pub actor: Actor,
    pub files: Vec<FileMutation>,
    pub meta: Option<ProjectMetaState>,
    pub target_pc_paths: Vec<PcRelPath>,
    pub touched_paths: Vec<WorkspacePath>,
    pub base_rev: u64,
}

/// Single-owner workspace commit kernel combining pure domain core, OS lock, SQLite WAL ledger,
/// and durable host-disk publisher.
pub struct WorkspaceCommitKernel {
    workspace_id: String,
    canonical_root: String,
    _root_lock: ProjectRootLock,
    ledger: SqliteLedger,
    publisher: HostDiskPublisher,
    clock: Clock,
    graph: HistoryGraph,
    reconciler: Reconciler,
    staged_drafts: BTreeMap<String, PersistedStagedDraft>,
    prepared_keeps: BTreeMap<String, PersistedPreparedKeep>,
    take_machines: BTreeMap<String, TakeLifecycleMachine>,
    draft_machines: BTreeMap<String, StagedDraftMachine>,
}

impl WorkspaceCommitKernel {
    /// Open (or bootstrap) a single-owner workspace kernel for `project_root` with durable SQLite
    /// state stored under `state_dir`.
    pub async fn open(
        project_root: impl AsRef<Path>,
        state_dir: impl AsRef<Path>,
        workspace_id: impl Into<String>,
        initial_meta: ProjectMetaState,
        clock: Clock,
    ) -> Result<Self, StoreError> {
        let now_ms = clock.now().timestamp_millis().max(0) as u64;
        // 1. Acquire OS lock keyed strictly to canonical `project_root` (independent of `state_dir`).
        let root_lock = ProjectRootLock::acquire(project_root.as_ref(), state_dir.as_ref(), now_ms)?;
        let canonical_root_path: PathBuf = root_lock.canonical_root().to_path_buf();
        let canonical_root = canonical_root_path.to_string_lossy().into_owned();

        // 2. Open SQLite WAL ledger and verify canonical root identity BEFORE starting publisher!
        let db_path = state_dir.as_ref().join("workspace.db");
        let durable_db_path = state_dir.as_ref().join("durable.db");
        let mut ledger = SqliteLedger::open(&db_path)?;

        let (workspace_id, graph, reconciler, staged_drafts, prepared_keeps, pending_batches) =
            if let Some(loaded) = ledger.load_all()? {
                if loaded.canonical_root != canonical_root {
                    return Err(StoreError::CorruptState(format!(
                        "state_dir belongs to canonical root `{}`, refusing to open for `{canonical_root}`",
                        loaded.canonical_root
                    )));
                }
                (
                    loaded.workspace_id,
                    loaded.graph,
                    loaded.reconciler,
                    loaded.staged_drafts,
                    loaded.prepared_keeps,
                    loaded.pending_publish_batches,
                )
            } else {
                let ws_id = workspace_id.into();
                let graph = HistoryGraph::new(initial_meta, now_ms);
                let reconciler = Reconciler::new();
                let staged_drafts = BTreeMap::new();
                let prepared_keeps = BTreeMap::new();
                ledger.save_all(
                    &ws_id,
                    &canonical_root,
                    &graph,
                    &reconciler,
                    &staged_drafts,
                    &prepared_keeps,
                )?;
                (
                    ws_id,
                    graph,
                    reconciler,
                    staged_drafts,
                    prepared_keeps,
                    Vec::new(),
                )
            };

        // 3. Start durable publisher ONLY after root lock + identity verification pass, then
        //    replay any committed transactional outbox batches left over from a prior crash!
        let publisher =
            HostDiskPublisher::start(canonical_root_path, &durable_db_path, clock.clone()).await?;
        for batch in pending_batches {
            publisher
                .deliver_committed_batch(&batch.batch_id, batch.ops)
                .await?;
            ledger.mark_publish_batch_complete(&batch.batch_id)?;
        }

        let mut take_machines = BTreeMap::new();
        for ref_name in graph.refs().keys() {
            if ref_name != MAIN_REF {
                let (mut m, _) = TakeLifecycleMachine::new_with_pure(&TakeLifecycleRules);
                if let Some(pk) = prepared_keeps.get(ref_name) {
                    if let Ok(intent) = EffectiveTakeIntent::compute(&graph, ref_name) {
                        if intent.draft_beat_id == pk.draft_beat_id
                            && intent.effective_review_sha256 == pk.effective_review_sha256
                        {
                            let ev = if intent.unresolved_meta_conflicts.is_empty() {
                                TakeLifecycleEvent::PrepareReady {
                                    beat_id: intent.draft_beat_id,
                                    review_sha: intent.effective_review_sha256,
                                }
                            } else {
                                TakeLifecycleEvent::PrepareConflicted {
                                    beat_id: intent.draft_beat_id,
                                    review_sha: intent.effective_review_sha256,
                                    unresolved_conflicts: intent.unresolved_meta_conflicts.len()
                                        as u64,
                                }
                            };
                            m.step_checked(ev, &TakeLifecycleRules)
                                .map_err(|e| StoreError::InvalidTransition(e.to_string()))?;
                        }
                    }
                }
                take_machines.insert(ref_name.clone(), m);
            }
        }

        let mut draft_machines = BTreeMap::new();
        for (pid, draft) in &staged_drafts {
            let (mut dm, _) = StagedDraftMachine::new_with_pure(&StagedDraftRules);
            if draft.status == "rejected" {
                dm.step_checked(StagedDraftEvent::Reject, &StagedDraftRules)
                    .map_err(|e| StoreError::InvalidTransition(e.to_string()))?;
            } else if draft.status == "invalidated" {
                dm.step_checked(StagedDraftEvent::VerifyDrift, &StagedDraftRules)
                    .map_err(|e| StoreError::InvalidTransition(e.to_string()))?;
            } else if draft.status == "committed" {
                let payload: StagedDraftPayload = serde_json::from_str(&draft.payload_json)?;
                dm.step_checked(
                    StagedDraftEvent::VerifyPass {
                        base_rev: payload.base_rev,
                        incarnation_digest: draft.receipt.digest.clone(),
                    },
                    &StagedDraftRules,
                )
                .map_err(|e| StoreError::InvalidTransition(e.to_string()))?;
                dm.step_checked(StagedDraftEvent::BeginApply, &StagedDraftRules)
                    .map_err(|e| StoreError::InvalidTransition(e.to_string()))?;
                dm.step_checked(StagedDraftEvent::ApplyCommitted, &StagedDraftRules)
                    .map_err(|e| StoreError::InvalidTransition(e.to_string()))?;
            }
            draft_machines.insert(pid.clone(), dm);
        }

        Ok(Self {
            workspace_id,
            canonical_root,
            _root_lock: root_lock,
            ledger,
            publisher,
            clock,
            graph,
            reconciler,
            staged_drafts,
            prepared_keeps,
            take_machines,
            draft_machines,
        })
    }

    fn now_ms(&self) -> u64 {
        self.clock.now().timestamp_millis().max(0) as u64
    }

    pub fn workspace_id(&self) -> &str {
        &self.workspace_id
    }

    pub fn graph(&self) -> &HistoryGraph {
        &self.graph
    }

    pub fn reconciler(&self) -> &Reconciler {
        &self.reconciler
    }

    pub fn reconciler_mut(&mut self) -> &mut Reconciler {
        &mut self.reconciler
    }

    pub fn persist_now(&mut self) -> Result<(), StoreError> {
        self.ledger.save_all(
            &self.workspace_id,
            &self.canonical_root,
            &self.graph,
            &self.reconciler,
            &self.staged_drafts,
            &self.prepared_keeps,
        )
    }

    /// Explicitly compact unprotected beats down to `keep_unprotected` and persist the compacted
    /// graph (including SQLite blob garbage collection) atomically (`C6 P2-03`).
    pub fn compact_now(&mut self, keep_unprotected: usize) -> Result<usize, StoreError> {
        let dropped = self.graph.compact(keep_unprotected);
        self.persist_now()?;
        Ok(dropped)
    }

    /// Persist full workspace state AND enqueue a host-disk publish outbox batch inside ONE
    /// atomic SQLite WAL transaction, then deliver the batch idempotently and clear the outbox row.
    async fn persist_and_deliver_outbox(
        &mut self,
        batch_id: &str,
        publish_ops: Vec<HostPublishOp>,
        now_ms: u64,
    ) -> Result<(), StoreError> {
        let outbox = if publish_ops.is_empty() {
            None
        } else {
            Some((batch_id, publish_ops.as_slice(), now_ms))
        };
        self.ledger.save_all_with_outbox(
            &self.workspace_id,
            &self.canonical_root,
            &self.graph,
            &self.reconciler,
            &self.staged_drafts,
            &self.prepared_keeps,
            outbox,
        )?;
        if !publish_ops.is_empty() {
            self.publisher
                .deliver_committed_batch(batch_id, publish_ops)
                .await?;
            self.ledger.mark_publish_batch_complete(batch_id)?;
        }
        Ok(())
    }

    /// When a `main` mutation deletes or changes the incarnation of a `.pc` path targeted by a
    /// pending staged draft, step its `StagedDraftMachine` through `InvalidateOnExternalChange`!
    fn invalidate_staged_drafts_on_external_pc_change(
        &mut self,
        changed_pc_snapshots: &[(PcRelPath, Option<String>)],
        exclude_proposal_id: Option<&str>,
    ) {
        if changed_pc_snapshots.is_empty() {
            return;
        }
        let changed_paths: BTreeSet<PcRelPath> = changed_pc_snapshots
            .iter()
            .filter(|(_, src)| src.is_none())
            .map(|(p, _)| p.clone())
            .collect();
        if changed_paths.is_empty() {
            return;
        }
        let candidate_ids: Vec<String> = self
            .staged_drafts
            .iter()
            .filter(|(pid, d)| {
                d.status == "staged" && exclude_proposal_id != Some(pid.as_str())
            })
            .map(|(pid, _)| pid.clone())
            .collect();
        for pid in candidate_ids {
            let touches = self
                .staged_drafts
                .get(&pid)
                .and_then(|d| serde_json::from_str::<StagedDraftPayload>(&d.payload_json).ok())
                .is_some_and(|payload| {
                    payload
                        .target_pc_paths
                        .iter()
                        .any(|p| changed_paths.contains(p))
                });
            if !touches {
                continue;
            }
            if let Some(dm) = self.draft_machines.get_mut(&pid) {
                if matches!(dm.state, StagedDraftState::Staged | StagedDraftState::Verified)
                    && dm
                        .step_checked(StagedDraftEvent::InvalidateOnExternalChange, &StagedDraftRules)
                        .is_ok()
                {
                    if let Some(d) = self.staged_drafts.get_mut(&pid) {
                        d.status = "invalidated".to_string();
                    }
                }
            }
        }
    }

    /// Create a new Take branch (forked from `from_beat_id` or `main` head) and persist atomically.
    pub fn create_take(
        &mut self,
        ref_name: &str,
        from_beat_id: Option<&str>,
    ) -> Result<String, StoreError> {
        let base = self.graph.create_take(ref_name, from_beat_id)?;
        let (m, _) = TakeLifecycleMachine::new_with_pure(&TakeLifecycleRules);
        self.take_machines.insert(ref_name.to_string(), m);
        self.persist_now()?;
        Ok(base)
    }

    /// Discard an active Take branch and persist atomically.
    pub fn discard_take(&mut self, ref_name: &str) -> Result<(), StoreError> {
        if let Some(m) = self.take_machines.get_mut(ref_name) {
            m.step_checked(TakeLifecycleEvent::Discard, &TakeLifecycleRules)
                .map_err(|e| StoreError::InvalidTransition(e.to_string()))?;
            if m.state != TakeLifecycleState::Discarded {
                return Err(StoreError::InvalidTransition(format!(
                    "take `{ref_name}` cannot be discarded from state `{}`",
                    m.state.path()
                )));
            }
        }
        self.graph.delete_take(ref_name)?;
        self.prepared_keeps.remove(ref_name);
        self.take_machines.remove(ref_name);
        self.persist_now()?;
        Ok(())
    }

    /// Bookmark/unbookmark a beat (protects it from compaction) and persist atomically.
    pub fn bookmark_beat(&mut self, beat_id: &str, bookmarked: bool) -> Result<(), StoreError> {
        self.graph.bookmark_beat(beat_id, bookmarked)?;
        self.persist_now()?;
        Ok(())
    }

    /// Prepare a Take for Keep using the unified [`EffectiveTakeIntent`] and issue an unforgeable
    /// `attest` [`PreparedKeepBasis`] receipt persisted in SQLite.
    pub fn prepare_keep(&mut self, ref_name: &str) -> Result<PreparedKeepResult, StoreError> {
        let intent = EffectiveTakeIntent::compute(&self.graph, ref_name)?;
        let pending_deletes: BTreeSet<String> = intent
            .pending_deletes
            .iter()
            .map(|p| p.as_str().to_string())
            .collect();
        let basis = PreparedKeepBasis::new(
            &self.workspace_id,
            ref_name,
            &intent.draft_beat_id,
            &intent.effective_review_sha256,
            &intent.main_tree_sha256,
            intent.unresolved_meta_conflicts.len() as u64,
            pending_deletes,
        )?;
        let receipt = issue_prepared_keep_receipt(&basis)?;
        let ready_to_keep = intent.unresolved_meta_conflicts.is_empty();

        // Reset/advance TakeLifecycleMachine cleanly into `Prepared` or `Conflicted`.
        let (mut m, _) = TakeLifecycleMachine::new_with_pure(&TakeLifecycleRules);
        let ev = if ready_to_keep {
            TakeLifecycleEvent::PrepareReady {
                beat_id: intent.draft_beat_id.clone(),
                review_sha: intent.effective_review_sha256.clone(),
            }
        } else {
            TakeLifecycleEvent::PrepareConflicted {
                beat_id: intent.draft_beat_id.clone(),
                review_sha: intent.effective_review_sha256.clone(),
                unresolved_conflicts: intent.unresolved_meta_conflicts.len() as u64,
            }
        };
        m.step_checked(ev, &TakeLifecycleRules)
            .map_err(|e| StoreError::InvalidTransition(e.to_string()))?;
        self.take_machines.insert(ref_name.to_string(), m);

        self.prepared_keeps.insert(
            ref_name.to_string(),
            PersistedPreparedKeep {
                ref_name: ref_name.to_string(),
                receipt: receipt.clone(),
                draft_beat_id: intent.draft_beat_id.clone(),
                effective_review_sha256: intent.effective_review_sha256.clone(),
                updated_at_ms: self.now_ms(),
            },
        );
        self.persist_now()?;

        Ok(PreparedKeepResult {
            intent,
            receipt,
            ready_to_keep,
        })
    }

    /// Stage an exploration proposal, binding it cryptographically via `attest` to the exact
    /// live `base_rev` and target `.pc` [`IncarnationId`]s, and persist in SQLite.
    pub fn stage_draft(
        &mut self,
        proposal_id: impl Into<String>,
        actor: Actor,
        label: impl Into<String>,
        files: Vec<FileMutation>,
        meta: Option<ProjectMetaState>,
    ) -> Result<SerializedReceipt, StoreError> {
        let proposal_id = proposal_id.into();
        let base_rev = self.graph.rev();
        let mut touched_paths = Vec::new();
        let mut target_pc_paths = Vec::new();
        let mut pc_incarnations: BTreeMap<PcRelPath, Option<IncarnationId>> = BTreeMap::new();

        for f in &files {
            let p = match f {
                FileMutation::PutText { path, .. }
                | FileMutation::PutBlob { path, .. }
                | FileMutation::Delete { path, .. } => path,
            };
            touched_paths.push(p.clone());
            if let Some(pc_rel) = p.to_pc_rel() {
                let inc = self.reconciler.incarnations().current_incarnation(&pc_rel);
                pc_incarnations.insert(pc_rel.clone(), inc);
                target_pc_paths.push(pc_rel);
            }
        }

        let basis = StagedDraftBasis::new(
            &self.workspace_id,
            &proposal_id,
            base_rev,
            touched_paths.clone(),
            pc_incarnations,
        )?;
        let receipt = issue_staged_draft_receipt(&basis)?;
        let payload = StagedDraftPayload {
            label: label.into(),
            actor,
            files,
            meta,
            target_pc_paths,
            touched_paths,
            base_rev,
        };
        let persisted = PersistedStagedDraft {
            proposal_id: proposal_id.clone(),
            status: "staged".to_string(),
            receipt: receipt.clone(),
            payload_json: serde_json::to_string(&payload)?,
            created_at_ms: self.now_ms(),
        };
        let (dm, _) = StagedDraftMachine::new_with_pure(&StagedDraftRules);
        self.staged_drafts.insert(proposal_id.clone(), persisted);
        self.draft_machines.insert(proposal_id, dm);
        self.persist_now()?;
        Ok(receipt)
    }

    /// Verify a staged proposal's `attest` receipt against LIVE `.pc` incarnations (rejecting
    /// any deletion or delete+recreate drift!) and apply it through THE single commit funnel.
    pub async fn apply_staged_draft(
        &mut self,
        proposal_id: &str,
        session_id: Option<String>,
    ) -> Result<KernelOutcome, StoreError> {
        let persisted = self
            .staged_drafts
            .get(proposal_id)
            .cloned()
            .ok_or_else(|| StoreError::NotFound(format!("staged draft `{proposal_id}`")))?;
        if persisted.status != "staged" {
            return Err(StoreError::InvalidTransition(format!(
                "staged draft `{proposal_id}` is already `{}`",
                persisted.status
            )));
        }
        let payload: StagedDraftPayload = serde_json::from_str(&persisted.payload_json)?;

        let mut live_incarnations: BTreeMap<PcRelPath, Option<IncarnationId>> = BTreeMap::new();
        for pc_rel in &payload.target_pc_paths {
            let inc = self.reconciler.incarnations().current_incarnation(pc_rel);
            live_incarnations.insert(pc_rel.clone(), inc);
        }
        let live_basis = StagedDraftBasis::new(
            &self.workspace_id,
            proposal_id,
            payload.base_rev,
            payload.touched_paths.clone(),
            live_incarnations,
        )?;

        let dm = self
            .draft_machines
            .entry(proposal_id.to_string())
            .or_insert_with(|| StagedDraftMachine::new_with_pure(&StagedDraftRules).0);

        if let Err(err) = verify_staged_draft_receipt(&persisted.receipt, &live_basis) {
            dm.step_checked(StagedDraftEvent::VerifyDrift, &StagedDraftRules)
                .map_err(|e| StoreError::InvalidTransition(e.to_string()))?;
            if let Some(d) = self.staged_drafts.get_mut(proposal_id) {
                d.status = "invalidated".to_string();
            }
            self.persist_now()?;
            return Err(StoreError::Receipt(err));
        }

        dm.step_checked(
            StagedDraftEvent::VerifyPass {
                base_rev: payload.base_rev,
                incarnation_digest: persisted.receipt.digest.clone(),
            },
            &StagedDraftRules,
        )
        .map_err(|e| StoreError::InvalidTransition(e.to_string()))?;
        if dm.state != StagedDraftState::Verified {
            return Err(StoreError::InvalidTransition(format!(
                "staged draft `{proposal_id}` failed to reach verified state (state `{}`)",
                dm.state.path()
            )));
        }
        dm.step_checked(StagedDraftEvent::BeginApply, &StagedDraftRules)
            .map_err(|e| StoreError::InvalidTransition(e.to_string()))?;
        if dm.state != StagedDraftState::Applying {
            return Err(StoreError::InvalidTransition(format!(
                "staged draft `{proposal_id}` failed to enter applying state (state `{}`)",
                dm.state.path()
            )));
        }

        // Execute the mutation and mark staged draft `committed` INSIDE THE SAME SQLite WAL
        // transaction so a crash can NEVER leave a committed mutation alongside a `staged` draft!
        match self
            .execute_mutate_batch_inner(
                MAIN_REF,
                payload.actor,
                session_id,
                Some(payload.base_rev),
                ConflictPolicy::RejectOnConflict,
                payload.label,
                payload.files,
                payload.meta,
                Vec::new(),
                Some(proposal_id),
            )
            .await
        {
            Ok(outcome) => Ok(outcome),
            Err(err) => {
                if let Some(dm2) = self.draft_machines.get_mut(proposal_id) {
                    let _ = dm2.step_checked(StagedDraftEvent::ApplyFailed, &StagedDraftRules);
                }
                if let Some(d) = self.staged_drafts.get_mut(proposal_id) {
                    d.status = "invalidated".to_string();
                }
                let _ = self.persist_now();
                Err(err)
            }
        }
    }

    /// THE SINGLE MUTATION ENTRY POINT for every workspace state transition.
    pub async fn execute(&mut self, intent: CommitIntent) -> Result<KernelOutcome, StoreError> {
        match intent {
            CommitIntent::MutateBatch {
                target_ref,
                actor,
                session_id,
                base_rev,
                policy,
                label,
                files,
                meta,
                extra_touched_paths,
            } => {
                self.execute_mutate_batch(
                    &target_ref,
                    actor,
                    session_id,
                    base_rev,
                    policy,
                    label,
                    files,
                    meta,
                    extra_touched_paths,
                )
                .await
            }
            CommitIntent::ConfirmTakeMetadata {
                ref_name,
                actor,
                expected_beat_id,
                expected_review_sha256,
                resolved_meta,
                resolved_paths,
            } => self.execute_confirm_take_metadata(
                &ref_name,
                actor,
                &expected_beat_id,
                &expected_review_sha256,
                resolved_meta,
                resolved_paths,
            ),
            CommitIntent::KeepTake {
                ref_name,
                actor,
                session_id,
                expected_beat_id,
                expected_review_sha256,
            } => {
                self.execute_keep_take(
                    &ref_name,
                    actor,
                    session_id,
                    &expected_beat_id,
                    &expected_review_sha256,
                )
                .await
            }
            CommitIntent::Navigate {
                target_ref,
                actor,
                action,
            } => self.execute_navigate(&target_ref, actor, action).await,
            CommitIntent::ExternalDiskIngest {
                actor,
                files,
                label,
            } => {
                self.execute_mutate_batch(
                    MAIN_REF,
                    actor,
                    None,
                    None,
                    ConflictPolicy::LastWriteWins,
                    label,
                    files,
                    None,
                    Vec::new(),
                )
                .await
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    async fn execute_mutate_batch(
        &mut self,
        target_ref: &str,
        actor: Actor,
        session_id: Option<String>,
        base_rev: Option<u64>,
        policy: ConflictPolicy,
        label: String,
        files: Vec<FileMutation>,
        meta: Option<ProjectMetaState>,
        extra_touched_paths: Vec<String>,
    ) -> Result<KernelOutcome, StoreError> {
        self.execute_mutate_batch_inner(
            target_ref,
            actor,
            session_id,
            base_rev,
            policy,
            label,
            files,
            meta,
            extra_touched_paths,
            None,
        )
        .await
    }

    #[allow(clippy::too_many_arguments)]
    async fn execute_mutate_batch_inner(
        &mut self,
        target_ref: &str,
        actor: Actor,
        session_id: Option<String>,
        base_rev: Option<u64>,
        policy: ConflictPolicy,
        label: String,
        files: Vec<FileMutation>,
        meta: Option<ProjectMetaState>,
        extra_touched_paths: Vec<String>,
        committing_staged_draft_id: Option<&str>,
    ) -> Result<KernelOutcome, StoreError> {
        let is_main = target_ref == MAIN_REF;
        let now_ms = self.now_ms();

        // 1. Collect ALL direct + induced field paths BEFORE authorizing.
        let mut direct_paths: Vec<FieldPath> = Vec::new();
        for f in &files {
            let p = match f {
                FileMutation::PutText { path, .. }
                | FileMutation::PutBlob { path, .. }
                | FileMutation::Delete { path, .. } => path,
            };
            direct_paths.push(FieldPath::from_workspace_path(p));
        }
        let mut induced_paths: Vec<FieldPath> = extra_touched_paths
            .into_iter()
            .map(|p| FieldPath::parse(&p))
            .collect();
        if let Some(ref next_meta) = meta {
            if let Some(cur_tree) = self.graph.tree_for_ref(target_ref) {
                for mp in collect_meta_changed_field_paths(&cur_tree.meta, next_meta) {
                    induced_paths.push(FieldPath::parse(&mp));
                }
            }
        }

        if is_main {
            self.reconciler
                .authorize_commit(
                    &actor,
                    session_id.as_deref(),
                    &direct_paths,
                    &induced_paths,
                    base_rev,
                    self.graph.rev(),
                    policy,
                    now_ms,
                )
                .map_err(|conflicts| StoreError::Conflict { conflicts })?;
        }

        // 2. Build WorkspaceTx + host publish ops.
        let mut tx = WorkspaceTx::new(actor.id.clone(), label.clone());
        tx.next_meta = meta;
        let mut publish_ops: Vec<HostPublishOp> = Vec::new();
        let mut pc_snapshots: Vec<(PcRelPath, Option<String>)> = Vec::new();
        let mut prov = BeatProvenance::default();

        for f in files {
            match f {
                FileMutation::PutText {
                    path,
                    content,
                    media_type,
                    publish_to_host,
                } => {
                    if let Some(pc_rel) = path.to_pc_rel() {
                        pc_snapshots.push((pc_rel, Some(content.clone())));
                    }
                    // Track `MemoryOnly` uniformly for BOTH `.pc` and non-`.pc` paths (kills P0-07!)
                    if !publish_to_host {
                        prov.host_disk.insert(path.clone(), HostDiskState::MemoryOnly);
                    }
                    if is_main && publish_to_host {
                        let bytes = content.as_bytes().to_vec();
                        let sha256 = sha256_hex(&bytes);
                        publish_ops.push(HostPublishOp::Write {
                            rel_host_path: path.as_str().to_string(),
                            workspace_path: path.clone(),
                            bytes,
                            sha256,
                            expected_prior_sha256: None,
                        });
                    }
                    tx.ops.push(DocOp::PutText {
                        path,
                        content,
                        media_type: Some(media_type),
                        retention: None,
                    });
                }
                FileMutation::PutBlob {
                    path,
                    bytes,
                    media_type,
                    publish_to_host,
                } => {
                    if !publish_to_host {
                        prov.host_disk.insert(path.clone(), HostDiskState::MemoryOnly);
                    }
                    if is_main && publish_to_host {
                        let sha256 = sha256_hex(&bytes);
                        publish_ops.push(HostPublishOp::Write {
                            rel_host_path: path.as_str().to_string(),
                            workspace_path: path.clone(),
                            bytes: bytes.clone(),
                            sha256,
                            expected_prior_sha256: None,
                        });
                    }
                    tx.ops.push(DocOp::PutBlob {
                        path,
                        bytes,
                        media_type: Some(media_type),
                        retention: None,
                    });
                }
                FileMutation::Delete {
                    path,
                    delete_from_host,
                } => {
                    if let Some(pc_rel) = path.to_pc_rel() {
                        pc_snapshots.push((pc_rel, None));
                    }
                    if !delete_from_host {
                        prov.host_disk.insert(path.clone(), HostDiskState::MemoryOnly);
                    }
                    if is_main && delete_from_host {
                        publish_ops.push(HostPublishOp::Delete {
                            rel_host_path: path.as_str().to_string(),
                            workspace_path: path.clone(),
                            expected_prior_sha256: None,
                        });
                    }
                    tx.ops.push(DocOp::Delete { path });
                }
            }
        }

        // 2b. Pre-validate EVERY host-publish path & hash, capture prior host images, AND stamp
        //     `expected_prior_sha256` BEFORE mutating graph or committing SQLite (kills P0-06,
        //     P0-07, and P0-10!).
        let prepared_host_report = if is_main && !publish_ops.is_empty() {
            Some(self.publisher.prepare_batch(&mut publish_ops)?)
        } else {
            None
        };

        // 3. Snapshot ALL mutable in-memory authorities BEFORE mutating anything so a SQLite
        //    persistence failure rolls back 100% cleanly (kills C6 audit P0-11!).
        let prev_main_beat_id = self.graph.live_beat_id().to_string();
        let main_snap = if is_main {
            Some(self.graph.main_abort_snapshot())
        } else {
            None
        };
        let take_snap = if !is_main {
            Some(self.graph.take_abort_snapshot(target_ref))
        } else {
            None
        };
        let prev_reconciler = self.reconciler.clone();
        let prev_staged_drafts = self.staged_drafts.clone();
        let prev_prepared_keeps = self.prepared_keeps.clone();
        let prev_take_machines = self.take_machines.clone();
        let prev_draft_machines = self.draft_machines.clone();

        self.graph.begin_deferred_compaction();
        let outcome = match self
            .graph
            .commit_on(target_ref, tx, prov, BeatKind::Edit, now_ms)
        {
            Ok(o) => o,
            Err(e) => {
                if let Some(s) = main_snap {
                    self.graph.rollback_main(s);
                }
                if let Some(s) = take_snap {
                    self.graph.rollback_take(s);
                }
                return Err(StoreError::History(e));
            }
        };

        // C6 audit (`P0-09`): If the graph recorded NO mutation (`!outcome.mutated` / `beat_id: None`),
        // NEVER enqueue or execute host writes/deletions without a history beat!
        if !outcome.mutated || outcome.beat_id.is_none() {
            let _ = self.graph.maybe_auto_compact();
            return Ok(KernelOutcome {
                rev: outcome.rev,
                ref_name: target_ref.to_string(),
                beat_id: outcome.beat_id,
                changed_paths: outcome.changed_paths,
                mutated: false,
            });
        }

        // 4. Record pre-publish and post-publish host images directly onto beats BEFORE SQLite commit.
        if let (Some(report), Some(ref new_bid)) = (&prepared_host_report, &outcome.beat_id) {
            self.graph.record_published_host_disk_batch(
                &prev_main_beat_id,
                new_bid,
                &report.prev_disk_images,
                &report.written_images,
            );
        }

        // 5. Run deferred compaction, invalidate prepared Keep if editing a Take, mark any
        //    applying staged draft committed in the SAME transaction, and invoke THE SINGLE
        //    `reconciler.record_publication` finalizer!
        let _ = self.graph.maybe_auto_compact();

        if !is_main && outcome.mutated {
            self.prepared_keeps.remove(target_ref);
            if let Some(tm) = self.take_machines.get_mut(target_ref) {
                if tm.state != TakeLifecycleState::Active {
                    tm.step_checked(TakeLifecycleEvent::InvalidateOnEdit, &TakeLifecycleRules)
                        .map_err(|e| StoreError::InvalidTransition(e.to_string()))?;
                }
            }
        }

        if let Some(pid) = committing_staged_draft_id {
            if let Some(dm2) = self.draft_machines.get_mut(pid) {
                dm2.step_checked(StagedDraftEvent::ApplyCommitted, &StagedDraftRules)
                    .map_err(|e| StoreError::InvalidTransition(e.to_string()))?;
            }
            if let Some(d) = self.staged_drafts.get_mut(pid) {
                d.status = "committed".to_string();
            }
        }

        if is_main && outcome.mutated {
            let mut touched = direct_paths;
            touched.extend(induced_paths);
            self.reconciler.record_publication(
                outcome.rev,
                now_ms,
                actor,
                session_id,
                None,
                label,
                touched,
                &pc_snapshots,
            );
            self.invalidate_staged_drafts_on_external_pc_change(
                &pc_snapshots,
                committing_staged_draft_id,
            );
        }

        // 6. SINGLE ACID COMMIT POINT: persist graph + reconciler + staged draft status + pending
        //    host-publish outbox in ONE SQLite WAL transaction; if SQLite fails, roll back ALL
        //    in-memory state cleanly BEFORE returning (kills P0-11!), then deliver host files!
        let batch_id = format!(
            "{}:beat:{}",
            self.workspace_id,
            outcome.beat_id.as_deref().unwrap_or("noop")
        );
        let outbox_ops = if is_main { publish_ops } else { Vec::new() };
        let outbox_ref = if outbox_ops.is_empty() {
            None
        } else {
            Some((batch_id.as_str(), outbox_ops.as_slice(), now_ms))
        };
        if let Err(e) = self.ledger.save_all_with_outbox(
            &self.workspace_id,
            &self.canonical_root,
            &self.graph,
            &self.reconciler,
            &self.staged_drafts,
            &self.prepared_keeps,
            outbox_ref,
        ) {
            if let Some(s) = main_snap {
                self.graph.rollback_main(s);
            }
            if let Some(s) = take_snap {
                self.graph.rollback_take(s);
            }
            self.reconciler = prev_reconciler;
            self.staged_drafts = prev_staged_drafts;
            self.prepared_keeps = prev_prepared_keeps;
            self.take_machines = prev_take_machines;
            self.draft_machines = prev_draft_machines;
            return Err(e);
        }
        if !outbox_ops.is_empty() {
            self.publisher
                .deliver_committed_batch(&batch_id, outbox_ops)
                .await?;
            self.ledger.mark_publish_batch_complete(&batch_id)?;
        }

        Ok(KernelOutcome {
            rev: outcome.rev,
            ref_name: target_ref.to_string(),
            beat_id: outcome.beat_id,
            changed_paths: outcome.changed_paths,
            mutated: outcome.mutated,
        })
    }

    fn execute_confirm_take_metadata(
        &mut self,
        ref_name: &str,
        actor: Actor,
        expected_beat_id: &str,
        expected_review_sha256: &str,
        resolved_meta: ProjectMetaState,
        resolved_paths: Vec<String>,
    ) -> Result<KernelOutcome, StoreError> {
        // C6 audit (`P1-07`): Reject `main`, blank, or `git/*` refs on ConfirmTakeMetadata!
        if ref_name == MAIN_REF || ref_name.trim().is_empty() || ref_name.starts_with("git/") {
            return Err(StoreError::InvalidTransition(format!(
                "confirm_take_metadata is only valid on Take refs, not `{ref_name}`"
            )));
        }
        let intent = EffectiveTakeIntent::compute(&self.graph, ref_name)?;
        if intent.draft_beat_id != expected_beat_id
            || intent.effective_review_sha256 != expected_review_sha256
        {
            return Err(StoreError::InvalidTransition(format!(
                "confirm metadata basis mismatch on `{ref_name}` (expected beat `{expected_beat_id}` / sha `{expected_review_sha256}`, live `{}` / `{}`)",
                intent.draft_beat_id, intent.effective_review_sha256
            )));
        }

        let resolved_set: BTreeSet<String> = resolved_paths.into_iter().collect();
        let remaining: Vec<_> = intent
            .unresolved_meta_conflicts
            .into_iter()
            .filter(|c| !resolved_set.contains(&c.path))
            .collect();

        let now_ms = self.now_ms();
        let snap = self.graph.take_abort_snapshot(ref_name);

        if let Some(tm) = self.take_machines.get_mut(ref_name) {
            if tm.state == TakeLifecycleState::Conflicted {
                tm.step_checked(TakeLifecycleEvent::BeginConfirm, &TakeLifecycleRules)
                    .map_err(|e| StoreError::InvalidTransition(e.to_string()))?;
            }
        }

        // Commit resolved metadata + explicit ResolvedTombstone pinned to `main`'s current
        // metadata snapshot (kills P1-14 so re-preparing Keep never recreates the resolved
        // conflict unless `main` advances further!) on the Take branch (NEVER bumping `main`'s rev!).
        let acknowledged_main_meta = self.graph.live_tree().meta.clone();
        let mut tx = WorkspaceTx::new(actor.id, "Confirm Take metadata resolution");
        tx.next_meta = Some(resolved_meta);
        let prov = BeatProvenance {
            host_disk: BTreeMap::new(),
            disk_baselines: BTreeMap::new(),
            meta_conflicts: if remaining.is_empty() {
                ConflictProvenance::ResolvedTombstone {
                    acknowledged_main_meta: Some(acknowledged_main_meta),
                }
            } else {
                ConflictProvenance::Unresolved {
                    conflicts: remaining,
                }
            },
        };
        let outcome = match self.graph.commit_on(
            ref_name,
            tx,
            prov,
            BeatKind::ResolutionTombstone,
            now_ms,
        ) {
            Ok(o) => o,
            Err(e) => {
                self.graph.rollback_take(snap);
                if let Some(tm) = self.take_machines.get_mut(ref_name) {
                    if tm.state == TakeLifecycleState::Confirming {
                        let _ =
                            tm.step_checked(TakeLifecycleEvent::ConfirmFailed, &TakeLifecycleRules);
                    }
                }
                return Err(StoreError::History(e));
            }
        };

        let next_intent = EffectiveTakeIntent::compute(&self.graph, ref_name)?;
        if let Some(tm) = self.take_machines.get_mut(ref_name) {
            if tm.state == TakeLifecycleState::Confirming {
                tm.step_checked(
                    TakeLifecycleEvent::ConfirmCommitted {
                        new_beat_id: next_intent.draft_beat_id,
                        new_review_sha: next_intent.effective_review_sha256,
                    },
                    &TakeLifecycleRules,
                )
                .map_err(|e| StoreError::InvalidTransition(e.to_string()))?;
            }
        }
        self.prepared_keeps.remove(ref_name);
        if let Err(e) = self.persist_now() {
            self.graph.rollback_take(snap);
            return Err(e);
        }

        Ok(KernelOutcome {
            rev: outcome.rev,
            ref_name: ref_name.to_string(),
            beat_id: outcome.beat_id,
            changed_paths: outcome.changed_paths,
            mutated: outcome.mutated,
        })
    }

    async fn execute_keep_take(
        &mut self,
        ref_name: &str,
        actor: Actor,
        session_id: Option<String>,
        expected_beat_id: &str,
        expected_review_sha256: &str,
    ) -> Result<KernelOutcome, StoreError> {
        let persisted_pk = self
            .prepared_keeps
            .get(ref_name)
            .cloned()
            .ok_or_else(|| {
                StoreError::InvalidTransition(format!(
                    "take `{ref_name}` must be prepared via `prepare_keep` before keeping"
                ))
            })?;

        let intent = EffectiveTakeIntent::compute(&self.graph, ref_name)?;
        if intent.draft_beat_id != expected_beat_id
            || intent.effective_review_sha256 != expected_review_sha256
        {
            return Err(StoreError::InvalidTransition(format!(
                "keep basis mismatch for `{ref_name}`"
            )));
        }

        // Verify unforgeable `attest` PreparedKeepBasis receipt against LIVE Take & `main`!
        let pending_deletes: BTreeSet<String> = intent
            .pending_deletes
            .iter()
            .map(|p| p.as_str().to_string())
            .collect();
        let live_basis = PreparedKeepBasis::new(
            &self.workspace_id,
            ref_name,
            &intent.draft_beat_id,
            &intent.effective_review_sha256,
            &intent.main_tree_sha256,
            intent.unresolved_meta_conflicts.len() as u64,
            pending_deletes,
        )?;
        verify_prepared_keep_receipt(&persisted_pk.receipt, &live_basis)?;

        // Enforce Tinkertank TakeLifecycleMachine state (`Prepared` -> `Keeping`).
        let tm = self
            .take_machines
            .get_mut(ref_name)
            .ok_or_else(|| StoreError::NotFound(format!("take lifecycle for `{ref_name}`")))?;
        if tm.state != TakeLifecycleState::Prepared {
            return Err(StoreError::InvalidTransition(format!(
                "take `{ref_name}` is in state `{}`, must be `prepared` to keep",
                tm.state.path()
            )));
        }
        tm.step_checked(TakeLifecycleEvent::BeginKeep, &TakeLifecycleRules)
            .map_err(|e| StoreError::InvalidTransition(e.to_string()))?;

        let now_ms = self.now_ms();
        let prev_main_beat_id = self.graph.live_beat_id().to_string();

        // Authorize ALL changed files, pending deletes, and changed metadata paths!
        let mut all_paths: Vec<FieldPath> = Vec::new();
        for p in &intent.changed_files {
            all_paths.push(FieldPath::from_workspace_path(p));
        }
        for p in &intent.pending_deletes {
            all_paths.push(FieldPath::from_workspace_path(p));
        }
        for mp in &intent.changed_meta_paths {
            all_paths.push(FieldPath::parse(mp));
        }
        if let Err(conflicts) =
            self.reconciler
                .check_locks_and_leases(&actor, session_id.as_deref(), &all_paths, now_ms)
        {
            if let Some(tm) = self.take_machines.get_mut(ref_name) {
                let _ = tm.step_checked(TakeLifecycleEvent::KeepFailed, &TakeLifecycleRules);
            }
            return Err(StoreError::Conflict { conflicts });
        }

        // Build WorkspaceTx + durable host publish batch + `.pc` snapshots/tombstones!
        let mut tx = WorkspaceTx::new(actor.id.clone(), format!("Keep {ref_name}"));
        tx.next_meta = Some(intent.effective_meta.clone());
        tx.merge_parents.push(intent.draft_beat_id.clone());

        let mut publish_ops = Vec::new();
        let mut pc_snapshots = Vec::new();

        for p in &intent.changed_files {
            if let Some(doc_ref) = intent.effective_tree.get(p) {
                let bytes = self
                    .graph
                    .blobs()
                    .get_verified(&doc_ref.sha256)?
                    .to_vec();
                let sha256 = sha256_hex(&bytes);
                publish_ops.push(HostPublishOp::Write {
                    rel_host_path: p.as_str().to_string(),
                    workspace_path: p.clone(),
                    bytes: bytes.clone(),
                    sha256,
                    expected_prior_sha256: None,
                });
                match doc_ref.kind {
                    DocKind::Text => {
                        let text = String::from_utf8(bytes).map_err(|_| {
                            StoreError::CorruptState(format!("non-UTF8 text doc `{p}`"))
                        })?;
                        if let Some(pc_rel) = p.to_pc_rel() {
                            pc_snapshots.push((pc_rel, Some(text.clone())));
                        }
                        tx.ops.push(DocOp::PutText {
                            path: p.clone(),
                            content: text,
                            media_type: Some(doc_ref.media_type.clone()),
                            retention: Some(doc_ref.retention),
                        });
                    }
                    DocKind::Blob => {
                        tx.ops.push(DocOp::PutBlob {
                            path: p.clone(),
                            bytes,
                            media_type: Some(doc_ref.media_type.clone()),
                            retention: Some(doc_ref.retention),
                        });
                    }
                }
            }
        }
        for p in &intent.pending_deletes {
            if let Some(pc_rel) = p.to_pc_rel() {
                pc_snapshots.push((pc_rel, None));
            }
            publish_ops.push(HostPublishOp::Delete {
                rel_host_path: p.as_str().to_string(),
                workspace_path: p.clone(),
                expected_prior_sha256: None,
            });
            tx.ops.push(DocOp::Delete { path: p.clone() });
        }

        let prepared_host_report = if !publish_ops.is_empty() {
            match self.publisher.prepare_batch(&mut publish_ops) {
                Ok(r) => Some(r),
                Err(e) => {
                    if let Some(tm) = self.take_machines.get_mut(ref_name) {
                        let _ = tm.step_checked(TakeLifecycleEvent::KeepFailed, &TakeLifecycleRules);
                    }
                    return Err(e);
                }
            }
        } else {
            None
        };

        let main_snap = self.graph.main_abort_snapshot();
        self.graph.begin_deferred_compaction();
        let outcome = match self.graph.commit_on(
            MAIN_REF,
            tx,
            BeatProvenance::default(),
            BeatKind::Edit,
            now_ms,
        ) {
            Ok(o) => o,
            Err(e) => {
                self.graph.rollback_main(main_snap);
                if let Some(tm) = self.take_machines.get_mut(ref_name) {
                    let _ = tm.step_checked(TakeLifecycleEvent::KeepFailed, &TakeLifecycleRules);
                }
                return Err(StoreError::History(e));
            }
        };

        if let (Some(report), Some(ref new_bid)) = (&prepared_host_report, &outcome.beat_id) {
            self.graph.record_published_host_disk_batch(
                &prev_main_beat_id,
                new_bid,
                &report.prev_disk_images,
                &report.written_images,
            );
        }

        // Single finalizer: record concurrency touches + `.pc` incarnations/tombstones (kills M35 P0-02!)
        self.reconciler.record_publication(
            outcome.rev,
            now_ms,
            actor,
            session_id,
            None,
            format!("Keep {ref_name}"),
            all_paths,
            &pc_snapshots,
        );
        self.invalidate_staged_drafts_on_external_pc_change(&pc_snapshots, None);

        let _ = self.graph.delete_take(ref_name);
        let _ = self.graph.maybe_auto_compact();
        self.prepared_keeps.remove(ref_name);
        if let Some(tm) = self.take_machines.get_mut(ref_name) {
            tm.step_checked(TakeLifecycleEvent::KeepCommitted, &TakeLifecycleRules)
                .map_err(|e| StoreError::InvalidTransition(e.to_string()))?;
        }
        self.take_machines.remove(ref_name);

        // Single ACID commit point: persist graph + reconciler + outbox batch, then deliver!
        let batch_id = format!(
            "{}:keep:{}:{}",
            self.workspace_id,
            ref_name,
            outcome.beat_id.as_deref().unwrap_or("noop")
        );
        self.persist_and_deliver_outbox(&batch_id, publish_ops, now_ms)
            .await?;

        Ok(KernelOutcome {
            rev: outcome.rev,
            ref_name: MAIN_REF.to_string(),
            beat_id: outcome.beat_id,
            changed_paths: outcome.changed_paths,
            mutated: outcome.mutated,
        })
    }

    async fn execute_navigate(
        &mut self,
        target_ref: &str,
        actor: Actor,
        action: NavigateAction,
    ) -> Result<KernelOutcome, StoreError> {
        if target_ref != MAIN_REF {
            return Err(StoreError::InvalidTransition(
                "undo/redo/restore navigation applies to `main`".to_string(),
            ));
        }
        // C6 (`P1-08`): Parity with server navigation — Restore may only jump to beats already on
        // `main`'s undo stack; publishing a Take beat MUST go through PrepareKeep/ApplyPreparedKeep!
        if let NavigateAction::Restore { ref beat_id } = action {
            if !self.graph.undo_stack_contains(beat_id) {
                return Err(StoreError::InvalidTransition(format!(
                    "Checkpoint `{beat_id}` is not on `main`'s undo stack; use PrepareKeep/ApplyPreparedKeep to publish a Take beat."
                )));
            }
        }
        let now_ms = self.now_ms();
        let prev_meta = self.graph.live_tree().meta.clone();
        let main_snap = self.graph.main_abort_snapshot();
        let prev_reconciler = self.reconciler.clone();
        let prev_staged = self.staged_drafts.clone();

        let nav = match action {
            NavigateAction::Undo => self.graph.undo(),
            NavigateAction::Redo => self.graph.redo(),
            NavigateAction::Restore { beat_id } => Some(self.graph.restore(&beat_id)?),
        };
        let Some(nav) = nav else {
            return Ok(KernelOutcome {
                rev: self.graph.rev(),
                ref_name: MAIN_REF.to_string(),
                beat_id: Some(self.graph.live_beat_id().to_string()),
                changed_paths: Vec::new(),
                mutated: false,
            });
        };

        // C6 (`P1-08`): Enforce active FieldLocks & FieldLeases on ALL changed document AND
        // metadata paths BEFORE preparing host disk or committing SQLite!
        let mut check_fps: Vec<FieldPath> = nav
            .changed_paths
            .iter()
            .map(FieldPath::from_workspace_path)
            .collect();
        for mp in collect_meta_changed_field_paths(&prev_meta, &self.graph.live_tree().meta) {
            let fp = FieldPath::parse(&mp);
            if !check_fps.contains(&fp) {
                check_fps.push(fp);
            }
        }
        if let Err(conflicts) = self
            .reconciler
            .check_locks_and_leases(&actor, None, &check_fps, now_ms)
        {
            self.graph.rollback_main(main_snap);
            return Err(StoreError::Conflict { conflicts });
        }

        // Reconcile host disk for ALL changed paths (both `.pc` and non-`.pc`), strictly
        // consulting beat-owned `HostDiskState` so Undo/Restore NEVER overwrites or deletes a
        // host file that the kernel never published (`MemoryOnly | None`) — kills P0-07!
        let mut publish_ops = Vec::new();
        let mut pc_snapshots = Vec::new();
        let live_tree = self.graph.live_tree().clone();

        for p in &nav.changed_paths {
            if let Some(pc_rel) = p.to_pc_rel() {
                match live_tree.docs.get(p) {
                    Some(dr) => {
                        if let Ok(bytes) = self.graph.blobs().get_verified(&dr.sha256) {
                            let text = String::from_utf8_lossy(&bytes).into_owned();
                            pc_snapshots.push((pc_rel, Some(text)));
                        }
                    }
                    None => {
                        pc_snapshots.push((pc_rel, None));
                    }
                }
            }
            match self.graph.resolve_host_disk_state(&nav.to_beat_id, p) {
                Some(HostDiskState::Published {
                    bytes,
                    bytes_sha256,
                    ..
                }) => {
                    publish_ops.push(HostPublishOp::Write {
                        rel_host_path: p.as_str().to_string(),
                        workspace_path: p.clone(),
                        bytes: bytes.to_vec(),
                        sha256: bytes_sha256,
                        expected_prior_sha256: None,
                    });
                }
                Some(HostDiskState::PublishedDeleted { .. }) => {
                    publish_ops.push(HostPublishOp::Delete {
                        rel_host_path: p.as_str().to_string(),
                        workspace_path: p.clone(),
                        expected_prior_sha256: None,
                    });
                }
                Some(HostDiskState::MemoryOnly) | None => {
                    // NEVER overwrite or delete host disk for a memory-only/unpublished checkpoint!
                }
            }
        }

        if !publish_ops.is_empty() {
            if let Err(e) = self.publisher.prepare_batch(&mut publish_ops) {
                self.graph.rollback_main(main_snap);
                return Err(e);
            }
        }

        self.reconciler.advance_floor_after_navigation(nav.rev);
        self.reconciler.record_publication(
            nav.rev,
            now_ms,
            actor,
            None,
            None,
            format!("Navigate to {}", nav.to_beat_id),
            check_fps,
            &pc_snapshots,
        );
        self.invalidate_staged_drafts_on_external_pc_change(&pc_snapshots, None);

        let batch_id = format!(
            "{}:nav:{}:rev{}",
            self.workspace_id, nav.to_beat_id, nav.rev
        );
        if let Err(err) = self
            .persist_and_deliver_outbox(&batch_id, publish_ops, now_ms)
            .await
        {
            self.graph.rollback_main(main_snap);
            self.reconciler = prev_reconciler;
            self.staged_drafts = prev_staged;
            return Err(err);
        }

        Ok(KernelOutcome {
            rev: nav.rev,
            ref_name: MAIN_REF.to_string(),
            beat_id: Some(nav.to_beat_id),
            changed_paths: nav.changed_paths,
            mutated: true,
        })
    }
}
