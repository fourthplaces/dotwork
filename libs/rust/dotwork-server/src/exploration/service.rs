//! Host-owned Exploration Tree, Variant Store, Generation Fencing, Idempotency & Auth.
//!
//! Zero dependency on `SessionStore`, Studio UI, or any concrete engine implementation.
//! Clients (Desktop Studio, remote iOS app, CLI, MCP) talk to [`ExplorationService`] via
//! non-blocking lifecycle operations (`describe`, `start`, `cancel`, `retry`, `get`, `favorite`,
//! `prepare_promote`, `record_promote`).

use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

use parking_lot::{Mutex, RwLock};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::observe::now_epoch_ms;

use super::artifacts::ExplorationArtifactStore;
use super::protocol::{
    BranchTurn, Candidate, CandidateDocPatch, CandidateRef, CancellationSignal, CreativeEngine,
    DescribeContext, EngineEvent, EngineOffer, ExecutionBudget, ExplorationEventEnvelope,
    ExploreFidelity, ExploreIntent, ExploreRequest, ExploreSteering, InputRef, InteractionMode,
    TasteDelta, TasteSnapshot, EXPLORATION_PROTOCOL_VERSION,
};

/// Registry of executable [`CreativeEngine`] adapters keyed by canonical `target_id`.
#[derive(Default)]
pub struct CreativeEngineRegistry {
    engines: RwLock<BTreeMap<String, Arc<dyn CreativeEngine>>>,
}

impl CreativeEngineRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn register(&self, engine: Arc<dyn CreativeEngine>) {
        let key = engine.target_id().trim().to_string();
        if !key.is_empty() {
            self.engines.write().insert(key, engine);
        }
    }

    pub fn get(&self, target_id: &str) -> Option<Arc<dyn CreativeEngine>> {
        self.engines.read().get(target_id.trim()).cloned()
    }

    pub fn describe_all(&self, ctx: &DescribeContext) -> Vec<EngineOffer> {
        self.engines
            .read()
            .values()
            .map(|engine| engine.describe(ctx))
            .collect()
    }

    pub fn target_ids(&self) -> Vec<String> {
        self.engines.read().keys().cloned().collect()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SlotStatus {
    Queued,
    Running,
    Ready,
    Failed,
    Cancelled,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExplorationSlotRecord {
    pub slot: usize,
    pub attempt: u32,
    pub status: SlotStatus,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub candidate_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub latest_revision: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error_code: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error_message: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExplorationRunRecord {
    pub run_id: String,
    pub generation: u64,
    pub target_id: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub slot_targets: Vec<String>,
    pub intent: ExploreIntent,
    pub fidelity: ExploreFidelity,
    #[serde(default)]
    pub interaction_mode: InteractionMode,
    pub count: usize,
    pub nonce: String,
    pub steering: ExploreSteering,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub instruction: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub interpretation_override: Option<String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub clarifier_answers: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base: Option<CandidateRef>,
    #[serde(default)]
    pub controls: BTreeMap<String, Value>,
    #[serde(default)]
    pub output_profiles: Vec<String>,
    pub slots: Vec<ExplorationSlotRecord>,
    pub created_at_ms: u64,
    pub completed: bool,
    pub cancelled: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PromoteReceipt {
    pub exploration_id: String,
    pub candidate_id: String,
    pub candidate_revision: u32,
    pub committed_rev: u64,
    pub committed_tree_sha256: String,
    pub promoted_at_ms: u64,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub durability_warnings: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub persistence_warning: Option<String>,
}

/// Request accepted by [`ExplorationService::prepare_start`].
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StartExplorationRequest {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exploration_id: Option<String>,
    pub target_id: String,
    /// Optional per-slot engine targets for cross-medium exploration galleries (e.g.
    /// `["dotwork/brushwork", "html", "custom/lottie"]` in one unified exploration tree).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub slot_targets: Vec<String>,
    #[serde(default)]
    pub inputs: Vec<InputRef>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base: Option<CandidateRef>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub instruction: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub interpretation_override: Option<String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub clarifier_answers: BTreeMap<String, String>,
    #[serde(default)]
    pub count: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub nonce: Option<String>,
    #[serde(default)]
    pub intent: ExploreIntent,
    #[serde(default)]
    pub fidelity: ExploreFidelity,
    #[serde(default)]
    pub interaction_mode: InteractionMode,
    #[serde(default)]
    pub steering: ExploreSteering,
    #[serde(default)]
    pub controls: BTreeMap<String, Value>,
    #[serde(default)]
    pub output_profiles: Vec<String>,
    #[serde(default)]
    pub mute_taste: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub idempotency_key: Option<String>,
}

/// Immediate non-blocking acknowledgment returned by `exploration.start`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StartExplorationAck {
    pub protocol_version: u32,
    pub exploration_id: String,
    pub run_id: String,
    pub generation: u64,
    pub target_id: String,
    pub intent: ExploreIntent,
    pub fidelity: ExploreFidelity,
    pub slots: Vec<ExplorationSlotRecord>,
    pub base_epoch: u64,
    pub base_rev: u64,
    pub base_tree_sha256: String,
    pub idempotent_replay: bool,
}

/// Durable snapshot returned by `exploration.get` for reconnect/restore without re-running models.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExplorationSnapshot {
    pub protocol_version: u32,
    pub exploration_id: String,
    pub workspace_id: String,
    pub owner_principal_id: String,
    pub active_generation: u64,
    pub base_epoch: u64,
    pub base_rev: u64,
    pub base_tree_sha256: String,
    pub seed_inputs: Vec<InputRef>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub taste_snapshot: Option<TasteSnapshot>,
    pub runs: Vec<ExplorationRunRecord>,
    /// All immutable revisions per candidate ID (`candidateId -> [r1, r2, ...]`).
    pub candidates: BTreeMap<String, Vec<Candidate>>,
    pub turns: Vec<BranchTurn>,
    pub favorites: Vec<String>,
    pub promotions: Vec<PromoteReceipt>,
    pub latest_sequence: u64,
    pub events: Vec<ExplorationEventEnvelope>,
}

/// Request to promote an immutable candidate revision onto live project state.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PromoteCandidateRequest {
    pub exploration_id: String,
    pub candidate_id: String,
    pub candidate_revision: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expected_base_rev: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expected_tree_sha256: Option<String>,
    #[serde(default)]
    pub force_reconcile: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub idempotency_key: Option<String>,
}

/// Immutable workspace context snapshot passed into `prepare_start`.
#[derive(Debug, Clone, Default)]
pub struct WorkspaceBaseSnapshot {
    pub epoch: u64,
    pub rev: u64,
    pub tree_sha256: String,
    pub pc_files: BTreeMap<String, String>,
}

/// One executable engine leg inside a [`PreparedRun`] (1 leg for single-engine runs, or K legs
/// for heterogeneous cross-medium galleries via `slot_targets`).
pub struct PreparedEngineTask {
    pub engine: Arc<dyn CreativeEngine>,
    pub request: ExploreRequest,
}

/// Prepared background execution plan returned by [`ExplorationService::prepare_start`] or `prepare_retry`.
pub struct PreparedRun {
    pub ack: StartExplorationAck,
    pub tasks: Vec<PreparedEngineTask>,
    pub attempt: u32,
    pub cancellation: CancellationSignal,
    pub budget: ExecutionBudget,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ExplorationRecord {
    exploration_id: String,
    workspace_id: String,
    owner_principal_id: String,
    base_epoch: u64,
    base_rev: u64,
    base_tree_sha256: String,
    base_pc_files: BTreeMap<String, String>,
    seed_inputs: Vec<InputRef>,
    taste_snapshot: Option<TasteSnapshot>,
    active_generation: u64,
    next_sequence: u64,
    runs: Vec<ExplorationRunRecord>,
    candidates: BTreeMap<String, Vec<Candidate>>,
    /// Keyed as `"<candidateId>@<revision>"` so JSON serialization is lossless across restarts.
    doc_patches: BTreeMap<String, CandidateDocPatch>,
    turns: Vec<BranchTurn>,
    favorites: Vec<String>,
    promotions: Vec<PromoteReceipt>,
    events: Vec<ExplorationEventEnvelope>,
    start_idempotency: HashMap<String, (String, StartExplorationAck)>,
    promote_idempotency: HashMap<String, (String, PromoteReceipt)>,
}

fn patch_key(candidate_id: &str, revision: u32) -> String {
    format!("{candidate_id}@{revision}")
}

fn safe_disk_name(raw: &str) -> String {
    let clean: String = raw
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.') {
                c
            } else {
                '_'
            }
        })
        .collect();
    if clean.is_empty() || clean == "." || clean == ".." {
        "default".to_string()
    } else {
        clean
    }
}

const MAX_STORED_EVENTS_PER_EXPLORATION: usize = 512;

/// Host-owned exploration coordinator with optional durable disk persistence.
pub struct ExplorationService {
    registry: Arc<CreativeEngineRegistry>,
    artifacts: Arc<ExplorationArtifactStore>,
    explorations: RwLock<HashMap<String, ExplorationRecord>>,
    workspace_taste: RwLock<HashMap<String, TasteSnapshot>>,
    persist_root: RwLock<Option<PathBuf>>,
    active_cancels: Mutex<HashMap<(String, u64), CancellationSignal>>,
    slot_cancels: Mutex<HashMap<(String, String, usize), CancellationSignal>>,
    next_exp_id: AtomicU64,
    next_run_id: AtomicU64,
}

impl Default for ExplorationService {
    fn default() -> Self {
        Self::new(Arc::new(CreativeEngineRegistry::new()))
    }
}

impl ExplorationService {
    pub fn new(registry: Arc<CreativeEngineRegistry>) -> Self {
        let env_root = std::env::var("DOTWORK_EXPLORATION_DIR")
            .ok()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .map(PathBuf::from);
        let svc = Self {
            registry,
            artifacts: Arc::new(ExplorationArtifactStore::new()),
            explorations: RwLock::new(HashMap::new()),
            workspace_taste: RwLock::new(HashMap::new()),
            persist_root: RwLock::new(None),
            active_cancels: Mutex::new(HashMap::new()),
            slot_cancels: Mutex::new(HashMap::new()),
            next_exp_id: AtomicU64::new(1),
            next_run_id: AtomicU64::new(1),
        };
        if let Some(root) = env_root {
            svc.set_persist_root(Some(root));
        }
        svc
    }

    /// Enable (or disable) durable disk persistence for explorations, Taste Memory, and CAS blobs.
    /// Automatically hydrates any previously persisted records & bumps ID counters past them.
    pub fn set_persist_root(&self, root: Option<PathBuf>) {
        self.artifacts.set_persist_root(root.clone());
        *self.persist_root.write() = root.clone();
        if let Some(dir) = root {
            self.hydrate_from_disk(&dir);
        }
    }

    fn hydrate_from_disk(&self, root: &PathBuf) {
        let exp_dir = root.join("explorations");
        if let Ok(entries) = std::fs::read_dir(&exp_dir) {
            let mut max_exp = 0u64;
            let mut max_run = 0u64;
            let mut loaded = HashMap::new();
            for entry in entries.flatten() {
                let p = entry.path();
                if p.extension().and_then(|e| e.to_str()) != Some("json") {
                    continue;
                }
                if let Ok(bytes) = std::fs::read(&p) {
                    if let Ok(rec) = serde_json::from_slice::<ExplorationRecord>(&bytes) {
                        if let Some(n) = rec
                            .exploration_id
                            .strip_prefix("exp-")
                            .and_then(|s| s.parse::<u64>().ok())
                        {
                            max_exp = max_exp.max(n);
                        }
                        for run in &rec.runs {
                            if let Some(n) = run
                                .run_id
                                .strip_prefix("run-")
                                .and_then(|s| s.parse::<u64>().ok())
                            {
                                max_run = max_run.max(n);
                            }
                        }
                        loaded.insert(rec.exploration_id.clone(), rec);
                    }
                }
            }
            if !loaded.is_empty() {
                self.explorations.write().extend(loaded);
                self.next_exp_id.fetch_max(max_exp + 1, Ordering::Relaxed);
                self.next_run_id.fetch_max(max_run + 1, Ordering::Relaxed);
            }
        }

        let taste_dir = root.join("taste");
        if let Ok(entries) = std::fs::read_dir(&taste_dir) {
            let mut loaded_taste = HashMap::new();
            for entry in entries.flatten() {
                let p = entry.path();
                if p.extension().and_then(|e| e.to_str()) != Some("json") {
                    continue;
                }
                if let Ok(bytes) = std::fs::read(&p) {
                    if let Ok(v) = serde_json::from_slice::<Value>(&bytes) {
                        if let (Some(ws), Ok(snap)) = (
                            v.get("workspaceId").and_then(Value::as_str),
                            serde_json::from_value::<TasteSnapshot>(
                                v.get("taste").cloned().unwrap_or(Value::Null),
                            ),
                        ) {
                            loaded_taste.insert(ws.to_string(), snap);
                        }
                    }
                }
            }
            if !loaded_taste.is_empty() {
                self.workspace_taste.write().extend(loaded_taste);
            }
        }
    }

    fn persist_record(&self, rec: &ExplorationRecord) {
        let Some(root) = self.persist_root.read().clone() else {
            return;
        };
        let path = root
            .join("explorations")
            .join(format!("{}.json", safe_disk_name(&rec.exploration_id)));
        if let Ok(bytes) = serde_json::to_vec(rec) {
            if let Err(err) = crate::mutation::write_artifact_files_locked(&[(path.clone(), bytes)])
            {
                eprintln!(
                    "[dotwork-server] failed to persist exploration record {}: {err}",
                    path.display()
                );
            }
        }
    }

    fn persist_taste(&self, workspace_id: &str, snap: &TasteSnapshot) {
        let Some(root) = self.persist_root.read().clone() else {
            return;
        };
        let path = root
            .join("taste")
            .join(format!("{}.json", safe_disk_name(workspace_id)));
        if let Ok(bytes) = serde_json::to_vec(&json!({
            "workspaceId": workspace_id,
            "taste": snap,
        })) {
            if let Err(err) = crate::mutation::write_artifact_files_locked(&[(path.clone(), bytes)])
            {
                eprintln!(
                    "[dotwork-server] failed to persist workspace taste {}: {err}",
                    path.display()
                );
            }
        }
    }

    pub fn registry(&self) -> &Arc<CreativeEngineRegistry> {
        &self.registry
    }

    pub fn artifacts(&self) -> &Arc<ExplorationArtifactStore> {
        &self.artifacts
    }

    pub fn describe(&self, ctx: &DescribeContext) -> Vec<EngineOffer> {
        self.registry.describe_all(ctx)
    }

    /// Read immutable Project Taste Memory snapshot for a workspace.
    pub fn taste_snapshot(&self, workspace_id: &str) -> TasteSnapshot {
        self.workspace_taste
            .read()
            .get(workspace_id)
            .cloned()
            .unwrap_or_default()
    }

    /// Apply a human-approved [`TasteDelta`] to Project Taste Memory (never called directly by engines).
    pub fn approve_taste_delta(&self, workspace_id: &str, delta: &TasteDelta) -> TasteSnapshot {
        let mut guard = self.workspace_taste.write();
        let entry = guard.entry(workspace_id.to_string()).or_default();
        entry.version = entry.version.saturating_add(1);
        for item in &delta.add_keep {
            let trimmed = item.trim();
            if !trimmed.is_empty() && !entry.keep.iter().any(|k| k.eq_ignore_ascii_case(trimmed)) {
                entry.keep.push(trimmed.to_string());
            }
        }
        for item in &delta.add_avoid {
            let trimmed = item.trim();
            if !trimmed.is_empty() && !entry.avoid.iter().any(|k| k.eq_ignore_ascii_case(trimmed)) {
                entry.avoid.push(trimmed.to_string());
            }
        }
        if let Some(patch) = delta.summary_patch.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            entry.summary = patch.to_string();
        }
        let out = entry.clone();
        drop(guard);
        self.persist_taste(workspace_id, &out);
        out
    }

    fn request_digest<T: Serialize>(value: &T) -> String {
        let bytes = serde_json::to_vec(value).unwrap_or_default();
        ExplorationArtifactStore::compute_digest(&bytes)
    }

    fn ensure_owner(
        rec: &ExplorationRecord,
        workspace_id: &str,
        principal_id: &str,
    ) -> Result<(), String> {
        if rec.workspace_id != workspace_id || rec.owner_principal_id != principal_id {
            return Err("Forbidden: exploration belongs to another workspace or participant.".to_string());
        }
        Ok(())
    }

    pub fn get_candidate_revision(
        &self,
        exploration_id: &str,
        candidate_id: &str,
        revision: u32,
    ) -> Result<Candidate, String> {
        let guard = self.explorations.read();
        let rec = guard
            .get(exploration_id)
            .ok_or_else(|| format!("Exploration \"{exploration_id}\" not found."))?;
        rec.candidates
            .get(candidate_id)
            .and_then(|revs| revs.iter().find(|c| c.revision == revision))
            .cloned()
            .ok_or_else(|| {
                format!(
                    "Candidate \"{candidate_id}@{revision}\" not found in exploration \"{exploration_id}\"."
                )
            })
    }

    /// Validate, enforce idempotency, allocate `N` slots, fence superseded generations, and return
    /// either an immediate idempotent replay (`Ok(Err(ack))`) or a [`PreparedRun`] ready to spawn.
    pub fn prepare_start(
        &self,
        workspace_id: &str,
        principal_id: &str,
        base_ws: WorkspaceBaseSnapshot,
        describe_ctx: &DescribeContext,
        req: StartExplorationRequest,
    ) -> Result<Result<PreparedRun, StartExplorationAck>, String> {
        let is_cross_engine = !req.slot_targets.is_empty();
        let mut resolved_slot_engines: Vec<Arc<dyn CreativeEngine>> = Vec::new();
        let (primary_engine, count, default_output_profiles) = if is_cross_engine {
            for tid in &req.slot_targets {
                let eng = self
                    .registry
                    .get(tid)
                    .ok_or_else(|| format!("Unknown creative engine target \"{tid}\"."))?;
                let off = eng.describe(describe_ctx);
                if off.availability == super::protocol::EngineAvailability::Unavailable {
                    return Err(format!("Creative engine \"{tid}\" is currently unavailable."));
                }
                resolved_slot_engines.push(eng);
            }
            let first = Arc::clone(&resolved_slot_engines[0]);
            let profiles = first.describe(describe_ctx).output_profiles;
            (first, resolved_slot_engines.len(), profiles)
        } else {
            let engine = self
                .registry
                .get(&req.target_id)
                .ok_or_else(|| format!("Unknown creative engine target \"{}\".", req.target_id))?;
            let offer = engine.describe(describe_ctx);
            if offer.availability == super::protocol::EngineAvailability::Unavailable {
                return Err(format!(
                    "Creative engine \"{}\" is currently unavailable.",
                    req.target_id
                ));
            }
            let count = req.count.unwrap_or(offer.count.default);
            if count < offer.count.min || count > offer.count.max {
                return Err(format!(
                    "Requested option count {count} is out of bounds ({}..={}) for \"{}\".",
                    offer.count.min, offer.count.max, req.target_id
                ));
            }
            (engine, count, offer.output_profiles)
        };

        let req_digest = Self::request_digest(&json!({
            "explorationId": req.exploration_id,
            "targetId": req.target_id,
            "slotTargets": req.slot_targets,
            "inputs": req.inputs,
            "base": req.base,
            "instruction": req.instruction,
            "interpretationOverride": req.interpretation_override,
            "clarifierAnswers": req.clarifier_answers,
            "count": count,
            "intent": req.intent,
            "fidelity": req.fidelity,
            "interactionMode": req.interaction_mode,
            "steering": req.steering,
            "controls": req.controls,
            "outputProfiles": req.output_profiles,
            "muteTaste": req.mute_taste,
        }));

        let taste_snap = if req.mute_taste {
            None
        } else {
            let snap = self.taste_snapshot(workspace_id);
            if snap.version > 0 || !snap.summary.is_empty() || !snap.keep.is_empty() || !snap.avoid.is_empty() {
                Some(snap)
            } else {
                None
            }
        };

        let now = now_epoch_ms();
        let mut guard = self.explorations.write();

        let exploration_id = match req.exploration_id.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            Some(existing_id) => {
                let rec = guard
                    .get_mut(existing_id)
                    .ok_or_else(|| format!("Exploration \"{existing_id}\" not found."))?;
                Self::ensure_owner(rec, workspace_id, principal_id)?;
                if let Some(key) = req.idempotency_key.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
                    if let Some((prev_digest, prev_ack)) = rec.start_idempotency.get(key) {
                        if prev_digest == &req_digest {
                            let mut replayed = prev_ack.clone();
                            replayed.idempotent_replay = true;
                            return Ok(Err(replayed));
                        }
                        return Err(format!(
                            "Idempotency key \"{key}\" was already used with a different request payload."
                        ));
                    }
                }
                existing_id.to_string()
            }
            None => {
                // Check workspace-wide idempotency across explorations owned by this principal
                if let Some(key) = req.idempotency_key.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
                    for rec in guard.values() {
                        if rec.workspace_id == workspace_id && rec.owner_principal_id == principal_id {
                            if let Some((prev_digest, prev_ack)) = rec.start_idempotency.get(key) {
                                if prev_digest == &req_digest {
                                    let mut replayed = prev_ack.clone();
                                    replayed.idempotent_replay = true;
                                    return Ok(Err(replayed));
                                }
                                return Err(format!(
                                    "Idempotency key \"{key}\" was already used with a different request payload."
                                ));
                            }
                        }
                    }
                }
                let id = format!("exp-{}", self.next_exp_id.fetch_add(1, Ordering::Relaxed));
                guard.insert(
                    id.clone(),
                    ExplorationRecord {
                        exploration_id: id.clone(),
                        workspace_id: workspace_id.to_string(),
                        owner_principal_id: principal_id.to_string(),
                        base_epoch: base_ws.epoch,
                        base_rev: base_ws.rev,
                        base_tree_sha256: base_ws.tree_sha256.clone(),
                        base_pc_files: base_ws.pc_files.clone(),
                        seed_inputs: req.inputs.clone(),
                        taste_snapshot: taste_snap.clone(),
                        active_generation: 0,
                        next_sequence: 0,
                        runs: Vec::new(),
                        candidates: BTreeMap::new(),
                        doc_patches: BTreeMap::new(),
                        turns: Vec::new(),
                        favorites: Vec::new(),
                        promotions: Vec::new(),
                        events: Vec::new(),
                        start_idempotency: HashMap::new(),
                        promote_idempotency: HashMap::new(),
                    },
                );
                id
            }
        };

        let rec = guard.get_mut(&exploration_id).expect("exploration inserted");

        // Resolve parent continuation if caller specified base candidate without explicit continuation.
        let mut resolved_base = req.base.clone();
        if let Some(base_ref) = resolved_base.as_mut() {
            let found = rec
                .candidates
                .get(&base_ref.candidate_id)
                .and_then(|revs| revs.iter().find(|c| c.revision == base_ref.revision));
            let Some(cand) = found else {
                return Err(format!(
                    "Unknown base candidate \"{}@{}\" in exploration \"{exploration_id}\".",
                    base_ref.candidate_id, base_ref.revision
                ));
            };
            if base_ref.continuation.is_none() {
                base_ref.continuation = Some(cand.continuation.clone());
            }
        }

        // Advance generation. For new `Generate` rolls, cancel superseded active generations.
        // For `Continue` upgrades on an existing candidate, keep completed work intact.
        let prev_gen = rec.active_generation;
        let generation = prev_gen.saturating_add(1);
        rec.active_generation = generation;
        if req.intent == ExploreIntent::Generate && prev_gen > 0 {
            let mut cancels = self.active_cancels.lock();
            for g in 1..=prev_gen {
                if let Some(sig) = cancels.remove(&(exploration_id.clone(), g)) {
                    sig.cancel();
                }
            }
            for run in &mut rec.runs {
                if run.generation <= prev_gen && !run.completed {
                    run.cancelled = true;
                }
            }
        }

        if let Some(instr) = req.instruction.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            rec.turns.push(BranchTurn {
                role: "user".to_string(),
                text: instr.to_string(),
                interpretation: None,
                timestamp_ms: now,
            });
        }

        let run_id = format!("run-{}", self.next_run_id.fetch_add(1, Ordering::Relaxed));
        let nonce = req
            .nonce
            .clone()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| format!("{run_id}-g{generation}"));

        let slots: Vec<ExplorationSlotRecord> = (0..count)
            .map(|slot| ExplorationSlotRecord {
                slot,
                attempt: 1,
                status: SlotStatus::Queued,
                candidate_id: None,
                latest_revision: None,
                error_code: None,
                error_message: None,
            })
            .collect();

        let effective_inputs = if req.inputs.is_empty() {
            rec.seed_inputs.clone()
        } else {
            req.inputs.clone()
        };

        let output_profiles = if req.output_profiles.is_empty() {
            default_output_profiles
        } else {
            req.output_profiles.clone()
        };

        let run_record = ExplorationRunRecord {
            run_id: run_id.clone(),
            generation,
            target_id: req.target_id.clone(),
            slot_targets: req.slot_targets.clone(),
            intent: req.intent,
            fidelity: req.fidelity,
            interaction_mode: req.interaction_mode,
            count,
            nonce: nonce.clone(),
            steering: req.steering.clone(),
            instruction: req.instruction.clone(),
            interpretation_override: req.interpretation_override.clone(),
            clarifier_answers: req.clarifier_answers.clone(),
            base: resolved_base.clone(),
            controls: req.controls.clone(),
            output_profiles: output_profiles.clone(),
            slots: slots.clone(),
            created_at_ms: now,
            completed: false,
            cancelled: false,
        };
        rec.runs.push(run_record);

        let ack = StartExplorationAck {
            protocol_version: EXPLORATION_PROTOCOL_VERSION,
            exploration_id: exploration_id.clone(),
            run_id: run_id.clone(),
            generation,
            target_id: req.target_id.clone(),
            intent: req.intent,
            fidelity: req.fidelity,
            slots,
            base_epoch: rec.base_epoch,
            base_rev: rec.base_rev,
            base_tree_sha256: rec.base_tree_sha256.clone(),
            idempotent_replay: false,
        };

        if let Some(key) = req.idempotency_key.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            rec.start_idempotency
                .insert(key.to_string(), (req_digest, ack.clone()));
        }
        self.persist_record(rec);

        let cancellation = CancellationSignal::new();
        self.active_cancels
            .lock()
            .insert((exploration_id.clone(), generation), cancellation.clone());

        let base_explore_req = ExploreRequest {
            inputs: effective_inputs,
            base: resolved_base,
            instruction: req.instruction,
            turn_history: rec.turns.clone(),
            taste: taste_snap.or_else(|| rec.taste_snapshot.clone()),
            count,
            nonce,
            intent: req.intent,
            fidelity: req.fidelity,
            interaction_mode: req.interaction_mode,
            steering: req.steering,
            controls: req.controls,
            output_profiles,
            interpretation_override: req.interpretation_override,
            clarifier_answers: req.clarifier_answers,
            target_slot: None,
            base_pc_files: rec.base_pc_files.clone(),
        };

        let tasks = if is_cross_engine {
            resolved_slot_engines
                .into_iter()
                .enumerate()
                .map(|(slot_idx, eng)| {
                    let mut slot_req = base_explore_req.clone();
                    slot_req.count = 1;
                    slot_req.target_slot = Some(slot_idx);
                    PreparedEngineTask {
                        engine: eng,
                        request: slot_req,
                    }
                })
                .collect()
        } else {
            vec![PreparedEngineTask {
                engine: primary_engine,
                request: base_explore_req,
            }]
        };

        Ok(Ok(PreparedRun {
            ack,
            tasks,
            attempt: 1,
            cancellation,
            budget: ExecutionBudget::default(),
        }))
    }

    /// Retry a single failed/cancelled slot without touching healthy siblings.
    pub fn prepare_retry(
        &self,
        workspace_id: &str,
        principal_id: &str,
        exploration_id: &str,
        run_id: &str,
        slot: usize,
    ) -> Result<PreparedRun, String> {
        let mut guard = self.explorations.write();
        let rec = guard
            .get_mut(exploration_id)
            .ok_or_else(|| format!("Exploration \"{exploration_id}\" not found."))?;
        Self::ensure_owner(rec, workspace_id, principal_id)?;

        let run = rec
            .runs
            .iter_mut()
            .find(|r| r.run_id == run_id)
            .ok_or_else(|| format!("Run \"{run_id}\" not found in exploration \"{exploration_id}\"."))?;

        let slot_rec = run
            .slots
            .iter_mut()
            .find(|s| s.slot == slot)
            .ok_or_else(|| format!("Slot {slot} not found in run \"{run_id}\"."))?;

        slot_rec.attempt = slot_rec.attempt.saturating_add(1);
        slot_rec.status = SlotStatus::Queued;
        slot_rec.error_code = None;
        slot_rec.error_message = None;
        let attempt = slot_rec.attempt;
        // Preserve per-slot target in heterogeneous cross-engine galleries on retry!
        let target_id = run
            .slot_targets
            .get(slot)
            .cloned()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| run.target_id.clone());
        let generation = run.generation;
        let intent = run.intent;
        let fidelity = run.fidelity;
        let interaction_mode = run.interaction_mode;
        let count = if !run.slot_targets.is_empty() { 1 } else { run.count };
        let nonce = format!("{}-retry-s{slot}-a{attempt}", run.nonce);
        let steering = run.steering.clone();
        let instruction = run.instruction.clone();
        let interpretation_override = run.interpretation_override.clone();
        let clarifier_answers = run.clarifier_answers.clone();
        let base = run.base.clone();
        let controls = run.controls.clone();
        let output_profiles = run.output_profiles.clone();
        let slots_snapshot = run.slots.clone();
        run.completed = false;
        run.cancelled = false;

        let engine = self
            .registry
            .get(&target_id)
            .ok_or_else(|| format!("Unknown creative engine target \"{target_id}\"."))?;

        let cancellation = CancellationSignal::new();
        self.slot_cancels.lock().insert(
            (exploration_id.to_string(), run_id.to_string(), slot),
            cancellation.clone(),
        );

        let ack = StartExplorationAck {
            protocol_version: EXPLORATION_PROTOCOL_VERSION,
            exploration_id: exploration_id.to_string(),
            run_id: run_id.to_string(),
            generation,
            target_id,
            intent,
            fidelity,
            slots: slots_snapshot,
            base_epoch: rec.base_epoch,
            base_rev: rec.base_rev,
            base_tree_sha256: rec.base_tree_sha256.clone(),
            idempotent_replay: false,
        };

        let explore_req = ExploreRequest {
            inputs: rec.seed_inputs.clone(),
            base,
            instruction,
            turn_history: rec.turns.clone(),
            taste: rec.taste_snapshot.clone(),
            count,
            nonce,
            intent,
            fidelity,
            interaction_mode,
            steering,
            controls,
            output_profiles,
            interpretation_override,
            clarifier_answers,
            target_slot: Some(slot),
            base_pc_files: rec.base_pc_files.clone(),
        };

        Ok(PreparedRun {
            ack,
            tasks: vec![PreparedEngineTask {
                engine,
                request: explore_req,
            }],
            attempt,
            cancellation,
            budget: ExecutionBudget::default(),
        })
    }

    /// Cancel an active run or a single slot while keeping all completed revisions intact.
    pub fn cancel(
        &self,
        workspace_id: &str,
        principal_id: &str,
        exploration_id: &str,
        run_id: Option<&str>,
        slot: Option<usize>,
    ) -> Result<bool, String> {
        let mut guard = self.explorations.write();
        let rec = guard
            .get_mut(exploration_id)
            .ok_or_else(|| format!("Exploration \"{exploration_id}\" not found."))?;
        Self::ensure_owner(rec, workspace_id, principal_id)?;

        let target_run = match run_id {
            Some(rid) => rec.runs.iter_mut().find(|r| r.run_id == rid),
            None => rec.runs.last_mut(),
        };
        let Some(run) = target_run else {
            return Ok(false);
        };

        if let Some(sidx) = slot {
            if let Some(sig) = self
                .slot_cancels
                .lock()
                .remove(&(exploration_id.to_string(), run.run_id.clone(), sidx))
            {
                sig.cancel();
            }
            if let Some(srec) = run.slots.iter_mut().find(|s| s.slot == sidx) {
                if !matches!(srec.status, SlotStatus::Ready) {
                    srec.status = SlotStatus::Cancelled;
                }
            }
        } else {
            if let Some(sig) = self
                .active_cancels
                .lock()
                .remove(&(exploration_id.to_string(), run.generation))
            {
                sig.cancel();
            }
            run.cancelled = true;
            for srec in &mut run.slots {
                if matches!(srec.status, SlotStatus::Queued | SlotStatus::Running) {
                    srec.status = SlotStatus::Cancelled;
                }
            }
        }
        Ok(true)
    }

    /// Record a streamed [`EngineEvent`] from a worker, applying generation fencing, persisting
    /// candidate revisions + isolated doc patches, stripping doc patches from the wire event, and
    /// returning the fenced [`ExplorationEventEnvelope`] if it should be broadcast.
    pub fn record_event(
        &self,
        exploration_id: &str,
        run_id: &str,
        generation: u64,
        attempt: u32,
        event: EngineEvent,
    ) -> Option<(ExplorationEventEnvelope, Option<(String, u32, CandidateDocPatch)>)> {
        let mut guard = self.explorations.write();
        let rec = guard.get_mut(exploration_id)?;

        // Strict generation fencing for active-view protection:
        // If a newer `Generate` roll superseded this run, reject late mutations from stale generations
        // unless this run was an explicit `Continue` revision upgrade.
        let is_continue = rec
            .runs
            .iter()
            .find(|r| r.run_id == run_id)
            .is_some_and(|r| r.intent == ExploreIntent::Continue);
        if generation < rec.active_generation && !is_continue {
            return None;
        }

        let mut slot_out: Option<usize> = None;
        let mut candidate_id_out: Option<String> = None;
        let mut candidate_rev_out: Option<u32> = None;
        let mut persisted_patch: Option<(String, u32, CandidateDocPatch)> = None;

        let wire_event = match event {
            EngineEvent::Progress {
                slot,
                label,
                detail,
                fraction,
            } => {
                slot_out = slot;
                if let Some(run) = rec.runs.iter_mut().find(|r| r.run_id == run_id) {
                    if let Some(sidx) = slot {
                        if let Some(srec) = run.slots.iter_mut().find(|s| s.slot == sidx) {
                            if srec.attempt == attempt && srec.status == SlotStatus::Queued {
                                srec.status = SlotStatus::Running;
                            }
                        }
                    }
                }
                EngineEvent::Progress {
                    slot,
                    label,
                    detail,
                    fraction,
                }
            }
            EngineEvent::Reflection {
                summary,
                interpretation,
                diff,
                editable_interpretation,
            } => {
                rec.turns.push(BranchTurn {
                    role: "engine".to_string(),
                    text: summary.clone(),
                    interpretation: interpretation.clone(),
                    timestamp_ms: now_epoch_ms(),
                });
                EngineEvent::Reflection {
                    summary,
                    interpretation,
                    diff,
                    editable_interpretation,
                }
            }
            EngineEvent::Candidate {
                slot,
                mut candidate,
                doc_patch,
            } => {
                slot_out = Some(slot);
                // Enforce strictly monotonic immutable revision numbering per candidate ID.
                let revs = rec.candidates.entry(candidate.id.clone()).or_default();
                let next_rev = revs.last().map(|c| c.revision + 1).unwrap_or(1);
                if candidate.revision < next_rev {
                    candidate.revision = next_rev;
                }
                candidate_id_out = Some(candidate.id.clone());
                candidate_rev_out = Some(candidate.revision);

                if let Some(patch) = doc_patch {
                    rec.doc_patches
                        .insert(patch_key(&candidate.id, candidate.revision), patch.clone());
                    persisted_patch = Some((candidate.id.clone(), candidate.revision, patch));
                }

                revs.push(candidate.clone());

                if let Some(run) = rec.runs.iter_mut().find(|r| r.run_id == run_id) {
                    if let Some(srec) = run.slots.iter_mut().find(|s| s.slot == slot) {
                        if srec.attempt <= attempt {
                            srec.attempt = attempt;
                            srec.status = SlotStatus::Ready;
                            srec.candidate_id = Some(candidate.id.clone());
                            srec.latest_revision = Some(candidate.revision);
                            srec.error_code = None;
                            srec.error_message = None;
                        }
                    }
                }

                EngineEvent::Candidate {
                    slot,
                    candidate,
                    doc_patch: None,
                }
            }
            EngineEvent::Failed {
                slot,
                code,
                message,
                retryable,
            } => {
                slot_out = Some(slot);
                if let Some(run) = rec.runs.iter_mut().find(|r| r.run_id == run_id) {
                    if let Some(srec) = run.slots.iter_mut().find(|s| s.slot == slot) {
                        if srec.attempt <= attempt {
                            srec.attempt = attempt;
                            srec.status = SlotStatus::Failed;
                            srec.error_code = Some(code.clone());
                            srec.error_message = Some(message.clone());
                        }
                    }
                }
                EngineEvent::Failed {
                    slot,
                    code,
                    message,
                    retryable,
                }
            }
            EngineEvent::Complete => {
                if let Some(run) = rec.runs.iter_mut().find(|r| r.run_id == run_id) {
                    run.completed = true;
                }
                self.active_cancels
                    .lock()
                    .remove(&(exploration_id.to_string(), generation));
                EngineEvent::Complete
            }
            other => other,
        };

        rec.next_sequence = rec.next_sequence.saturating_add(1);
        let env = ExplorationEventEnvelope {
            protocol_version: EXPLORATION_PROTOCOL_VERSION,
            exploration_id: exploration_id.to_string(),
            run_id: run_id.to_string(),
            generation,
            sequence: rec.next_sequence,
            slot: slot_out,
            attempt,
            candidate_id: candidate_id_out,
            candidate_revision: candidate_rev_out,
            event: wire_event,
        };
        rec.events.push(env.clone());
        if rec.events.len() > MAX_STORED_EVENTS_PER_EXPLORATION {
            let excess = rec.events.len() - MAX_STORED_EVENTS_PER_EXPLORATION;
            rec.events.drain(0..excess);
        }
        let should_persist = matches!(
            env.event,
            EngineEvent::Candidate { .. }
                | EngineEvent::Failed { .. }
                | EngineEvent::Complete
                | EngineEvent::Reflection { .. }
        );
        if should_persist {
            self.persist_record(rec);
        }
        Some((env, persisted_patch))
    }

    /// Attach an isolated private `draft_take_ref` (and explicit `active_pc_path`) to an already recorded candidate revision.
    pub fn set_candidate_take_ref(
        &self,
        exploration_id: &str,
        candidate_id: &str,
        revision: u32,
        take_ref: String,
        active_pc_path: Option<String>,
    ) {
        let mut guard = self.explorations.write();
        if let Some(rec) = guard.get_mut(exploration_id) {
            if let Some(revs) = rec.candidates.get_mut(candidate_id) {
                if let Some(cand) = revs.iter_mut().find(|c| c.revision == revision) {
                    cand.draft_take_ref = Some(take_ref);
                    if active_pc_path.is_some() {
                        cand.active_pc_path = active_pc_path;
                    }
                }
            }
        }
    }

    /// Retrieve durable exploration state + missed events after `after_sequence` (reconnect support).
    pub fn get(
        &self,
        workspace_id: &str,
        principal_id: &str,
        exploration_id: &str,
        after_sequence: Option<u64>,
    ) -> Result<ExplorationSnapshot, String> {
        let guard = self.explorations.read();
        let rec = guard
            .get(exploration_id)
            .ok_or_else(|| format!("Exploration \"{exploration_id}\" not found."))?;
        Self::ensure_owner(rec, workspace_id, principal_id)?;

        let events = match after_sequence {
            Some(cursor) => rec
                .events
                .iter()
                .filter(|e| e.sequence > cursor)
                .cloned()
                .collect(),
            None => rec.events.clone(),
        };

        Ok(ExplorationSnapshot {
            protocol_version: EXPLORATION_PROTOCOL_VERSION,
            exploration_id: rec.exploration_id.clone(),
            workspace_id: rec.workspace_id.clone(),
            owner_principal_id: rec.owner_principal_id.clone(),
            active_generation: rec.active_generation,
            base_epoch: rec.base_epoch,
            base_rev: rec.base_rev,
            base_tree_sha256: rec.base_tree_sha256.clone(),
            seed_inputs: rec.seed_inputs.clone(),
            taste_snapshot: rec.taste_snapshot.clone(),
            runs: rec.runs.clone(),
            candidates: rec.candidates.clone(),
            turns: rec.turns.clone(),
            favorites: rec.favorites.clone(),
            promotions: rec.promotions.clone(),
            latest_sequence: rec.next_sequence,
            events,
        })
    }

    /// Host-only favorite toggle (zero engine involvement).
    pub fn set_favorite(
        &self,
        workspace_id: &str,
        principal_id: &str,
        exploration_id: &str,
        candidate_id: &str,
        favorited: bool,
    ) -> Result<Vec<String>, String> {
        let mut guard = self.explorations.write();
        let rec = guard
            .get_mut(exploration_id)
            .ok_or_else(|| format!("Exploration \"{exploration_id}\" not found."))?;
        Self::ensure_owner(rec, workspace_id, principal_id)?;
        if !rec.candidates.contains_key(candidate_id) {
            return Err(format!(
                "Candidate \"{candidate_id}\" not found in exploration \"{exploration_id}\"."
            ));
        }
        if favorited {
            if !rec.favorites.iter().any(|c| c == candidate_id) {
                rec.favorites.push(candidate_id.to_string());
            }
        } else {
            rec.favorites.retain(|c| c != candidate_id);
        }
        self.persist_record(rec);
        Ok(rec.favorites.clone())
    }

    /// Validate promotion preconditions, check idempotency, and return the immutable candidate
    /// metadata + isolated [`CandidateDocPatch`] for the Workspace Host to commit atomically.
    pub fn prepare_promote(
        &self,
        workspace_id: &str,
        principal_id: &str,
        current_rev: u64,
        current_tree_sha256: &str,
        req: &PromoteCandidateRequest,
    ) -> Result<Result<(Candidate, CandidateDocPatch, String), PromoteReceipt>, String> {
        let guard = self.explorations.read();
        let rec = guard
            .get(&req.exploration_id)
            .ok_or_else(|| format!("Exploration \"{}\" not found.", req.exploration_id))?;
        Self::ensure_owner(rec, workspace_id, principal_id)?;

        let req_digest = Self::request_digest(&json!({
            "explorationId": req.exploration_id,
            "candidateId": req.candidate_id,
            "candidateRevision": req.candidate_revision,
        }));

        if let Some(key) = req.idempotency_key.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            if let Some((prev_digest, receipt)) = rec.promote_idempotency.get(key) {
                if prev_digest == &req_digest {
                    return Ok(Err(receipt.clone()));
                }
                return Err(format!(
                    "Promote idempotency key \"{key}\" was already used for a different candidate."
                ));
            }
        }

        // Optimistic concurrency guard: reject stale promotion when concurrent project edits landed.
        if !req.force_reconcile {
            let expected_rev = req.expected_base_rev.unwrap_or(rec.base_rev);
            if current_rev != expected_rev {
                return Err(format!(
                    "Stale promotion conflict: live workspace moved from rev {expected_rev} to rev {current_rev}. Reconcile or pass forceReconcile=true."
                ));
            }
            let expected_tree = req
                .expected_tree_sha256
                .as_deref()
                .unwrap_or(rec.base_tree_sha256.as_str());
            if !expected_tree.is_empty() && expected_tree != current_tree_sha256 {
                return Err(format!(
                    "Stale promotion conflict: live workspace tree changed ({expected_tree} != {current_tree_sha256})."
                ));
            }
        }

        let candidate = rec
            .candidates
            .get(&req.candidate_id)
            .and_then(|revs| revs.iter().find(|c| c.revision == req.candidate_revision))
            .cloned()
            .ok_or_else(|| {
                format!(
                    "Candidate \"{}@{}\" not found in exploration \"{}\".",
                    req.candidate_id, req.candidate_revision, req.exploration_id
                )
            })?;

        let patch = rec
            .doc_patches
            .get(&patch_key(&req.candidate_id, req.candidate_revision))
            .cloned()
            .ok_or_else(|| {
                format!(
                    "Candidate \"{}@{}\" has no promotable document patch yet.",
                    req.candidate_id, req.candidate_revision
                )
            })?;

        Ok(Ok((candidate, patch, req_digest)))
    }

    /// Record a completed atomic Workspace promotion receipt and bind its idempotency key.
    pub fn record_promote(
        &self,
        req: &PromoteCandidateRequest,
        req_digest: String,
        committed_rev: u64,
        committed_tree_sha256: String,
    ) -> PromoteReceipt {
        self.record_promote_with_warnings(
            req,
            req_digest,
            committed_rev,
            committed_tree_sha256,
            Vec::new(),
            None,
        )
    }

    /// Record a completed atomic Workspace promotion receipt along with any post-commit
    /// durability warnings surfaced by `publish_committed_main_two_phase`.
    pub fn record_promote_with_warnings(
        &self,
        req: &PromoteCandidateRequest,
        req_digest: String,
        committed_rev: u64,
        committed_tree_sha256: String,
        durability_warnings: Vec<String>,
        persistence_warning: Option<String>,
    ) -> PromoteReceipt {
        let receipt = PromoteReceipt {
            exploration_id: req.exploration_id.clone(),
            candidate_id: req.candidate_id.clone(),
            candidate_revision: req.candidate_revision,
            committed_rev,
            committed_tree_sha256,
            promoted_at_ms: now_epoch_ms(),
            durability_warnings,
            persistence_warning,
        };
        let mut guard = self.explorations.write();
        if let Some(rec) = guard.get_mut(&req.exploration_id) {
            rec.promotions.push(receipt.clone());
            if let Some(key) = req.idempotency_key.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
                rec.promote_idempotency
                    .insert(key.to_string(), (req_digest, receipt.clone()));
            }
            self.persist_record(rec);
        }
        receipt
    }
}
