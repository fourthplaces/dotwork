//! Unified AI observation, capture-plan, frame-renderer, and non-destructive staging primitives.
//!
//! Shared identically across MCP (Claude / OpenAI / Cursor), built-in Studio Chat, HTTP/WS, and
//! future headless GPU renderers — zero per-transport glue.

use std::collections::{BTreeMap, HashMap};
use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

use parking_lot::Mutex;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tokio::sync::{mpsc, oneshot};

use crate::designer::DesignerPatch;
use crate::filmstrip::{CapturedFrame, MotionMetrics};

/// Live playback cursor & state reported by `<DotworkStudio />`.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlaybackFocus {
    pub playing: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub time_secs: Option<f64>,
}

/// Live performance & scene budget telemetry reported by `<DotworkStudio />`.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PerfFocus {
    pub fps: f64,
    pub dot_count: u64,
    pub entity_count: usize,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scene_index: Option<usize>,
}

/// Live focus & selection context continuously synced from `<DotworkStudio />`.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StudioFocus {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub active_canvas_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub active_canvas_title: Option<String>,
    /// Active `.pc` file relative to `pc/` (e.g. `"inspector-panes.pc"`), synced for cross-file Follow Mode.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub active_pc_path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub selected_layer_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub selected_layer_name: Option<String>,
    /// Structured metadata for the selected node/layer (`virtId`, `sourceId`, `ownerComponentName`, `sourceFile`, `tag`, `slotInfo`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub selected_layer_meta: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub selected_entity_id: Option<String>,
    /// Ordered canonical selection set when Batch/AI multi-selection is active (`len > 1`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub selected_entity_ids: Vec<String>,
    /// Structured metadata for every node in a multi-selection (`virtId`, `sourceId`, `name`, `ownerComponentName`, `sourceFile`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub selected_nodes: Vec<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub focused_entity_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub active_tab: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub active_state_label: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub playback: Option<PlaybackFocus>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pin: Option<Value>,
    /// Live world-space canvas cursor `[x, y]` for multiplayer & agent pointer following.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cursor: Option<[f64; 2]>,
    /// Optional normalized spatial gesture polyline (`[[x, y], ...]`) drawn by the user as prompt context.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub gesture_path: Vec<[f64; 2]>,
    /// Parameters explicitly locked by the user — mechanically protected from AI overwrites.
    #[serde(default)]
    pub locked_params: Vec<String>,
    /// Canonical reconciler FieldLock paths (`pc/<rel>/{el,text,component,token}/...`) locked by the user.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub locked_fields: Vec<String>,
    /// Visible canvases & layers currently rendered in the Studio tree.
    #[serde(default)]
    pub layers: Vec<Value>,
    /// Current inspector controls & live values shown in the Design panel.
    #[serde(default)]
    pub controls: Vec<Value>,
    /// Live viewport metadata (`{ width, height, zoom }`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub viewport: Option<Value>,
    /// Live normalized bounding boxes (`id -> { x, y, width, height }`) for spatial & overlap reasoning.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub rects: BTreeMap<String, Value>,
    /// Live FPS, dot budget, and active entity count telemetry.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub perf: Option<PerfFocus>,
    /// Recent runtime errors from `behavior.js`, WebGL/WGSL shaders, or custom engine plugins.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub runtime_errors: Vec<String>,
    /// Recent human dial/variant edits so agents infer taste without overwriting fresh work.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub recent_edits: Vec<Value>,
    /// Live spatial ARIA + `data-pc-source` screen map captured from the running host UI.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub live_ui: Vec<paperclip::LiveUiNode>,
}

impl StudioFocus {
    /// Lightweight projection for session snapshots and presence rosters: preserves active
    /// document, selection, cursor, viewport, playback, and perf telemetry while omitting
    /// megabyte-scale spatial maps (`rects`, `layers`, `controls`, `live_ui`) that agents
    /// fetch on demand via `GET /brief` or `dotwork_context`.
    pub fn lean_presence(&self) -> Self {
        Self {
            active_canvas_id: self.active_canvas_id.clone(),
            active_canvas_title: self.active_canvas_title.clone(),
            active_pc_path: self.active_pc_path.clone(),
            selected_layer_id: self.selected_layer_id.clone(),
            selected_layer_name: self.selected_layer_name.clone(),
            selected_layer_meta: None,
            selected_entity_id: self.selected_entity_id.clone(),
            selected_entity_ids: self.selected_entity_ids.clone(),
            selected_nodes: Vec::new(),
            focused_entity_id: self.focused_entity_id.clone(),
            active_tab: self.active_tab.clone(),
            active_state_label: self.active_state_label.clone(),
            playback: self.playback.clone(),
            pin: self.pin.clone(),
            cursor: self.cursor,
            gesture_path: Vec::new(),
            locked_params: self.locked_params.clone(),
            locked_fields: self.locked_fields.clone(),
            layers: Vec::new(),
            controls: Vec::new(),
            viewport: self.viewport.clone(),
            rects: BTreeMap::new(),
            perf: self.perf.clone(),
            runtime_errors: self.runtime_errors.clone(),
            recent_edits: Vec::new(),
            live_ui: Vec::new(),
        }
    }
}

/// Role of a live participant in a Dotwork session's ephemeral Awareness plane.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ParticipantKind {
    Human,
    Agent,
    Tool,
}

/// Transient activity state published by AI agents, tools, or collaborators.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ActivityStatus {
    Idle,
    Viewing,
    Typing,
    Selecting,
    Inspecting,
    Observing,
    Thinking,
    Editing,
    Working,
    Running,
    Proposing,
    Previewing,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ParticipantActivity {
    pub status: ActivityStatus,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_scope: Option<String>,
}

/// Ephemeral presence entry for one connected participant (human designer, Chat, MCP agent, or tool).
/// Keyed by `(id, connection_id)` so multiple tabs or concurrent agent turns never clobber or
/// disconnect each other. Never bumps document revision and never enters the undo stack.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ParticipantPresence {
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub connection_id: Option<String>,
    pub kind: ParticipantKind,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub focus: Option<StudioFocus>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub activity: Option<ParticipantActivity>,
    #[serde(default)]
    pub updated_at_ms: u64,
    /// Optional idle TTL in milliseconds (used for stateless HTTP/MCP callers; WS clients clear on close).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ttl_ms: Option<u64>,
}

impl ParticipantPresence {
    /// Lightweight presence copy for session snapshots (strips bulky spatial maps from `focus`).
    pub fn lean_snapshot(&self) -> Self {
        Self {
            id: self.id.clone(),
            connection_id: self.connection_id.clone(),
            kind: self.kind,
            name: self.name.clone(),
            focus: self.focus.as_ref().map(StudioFocus::lean_presence),
            activity: self.activity.clone(),
            updated_at_ms: self.updated_at_ms,
            ttl_ms: self.ttl_ms,
        }
    }
}

pub fn now_epoch_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// Multi-participant ephemeral Awareness table shared across humans, Chat, MCP, and future tools.
/// Keyed by `(participant_id, connection_id)` so multi-tab users or concurrent Chat turns never
/// clobber or prematurely disconnect each other.
#[derive(Debug, Clone, Default)]
pub struct AwarenessState {
    participants: BTreeMap<(String, String), ParticipantPresence>,
}

impl AwarenessState {
    fn key(participant_id: &str, connection_id: Option<&str>) -> (String, String) {
        (
            participant_id.to_string(),
            connection_id.unwrap_or("").to_string(),
        )
    }

    pub fn upsert(&mut self, mut presence: ParticipantPresence, now_ms: u64) {
        // Server clock is authoritative for heartbeat/TTL expiry.
        presence.updated_at_ms = now_ms;
        self.prune_expired(now_ms);
        let key = Self::key(&presence.id, presence.connection_id.as_deref());
        self.participants.insert(key, presence);
    }

    /// Atomically update a participant's activity while preserving any active canvas selection `focus`.
    pub fn patch_activity(
        &mut self,
        participant_id: &str,
        kind: ParticipantKind,
        name: String,
        activity: ParticipantActivity,
        ttl_ms: Option<u64>,
        now_ms: u64,
    ) {
        self.patch_activity_connection(participant_id, None, kind, name, activity, ttl_ms, now_ms);
    }

    /// Connection-scoped atomic activity update preserving existing canvas selection `focus`.
    #[allow(clippy::too_many_arguments)]
    pub fn patch_activity_connection(
        &mut self,
        participant_id: &str,
        connection_id: Option<&str>,
        kind: ParticipantKind,
        name: String,
        activity: ParticipantActivity,
        ttl_ms: Option<u64>,
        now_ms: u64,
    ) {
        self.prune_expired(now_ms);
        let key = Self::key(participant_id, connection_id);
        let existing_focus = self
            .participants
            .get(&key)
            .and_then(|p| p.focus.clone());
        self.participants.insert(
            key,
            ParticipantPresence {
                id: participant_id.to_string(),
                connection_id: connection_id.map(str::to_string),
                kind,
                name,
                focus: existing_focus,
                activity: Some(activity),
                updated_at_ms: now_ms,
                ttl_ms,
            },
        );
    }

    pub fn remove(&mut self, participant_id: &str) -> bool {
        let before = self.participants.len();
        self.participants.retain(|(id, _), _| id != participant_id);
        self.participants.len() != before
    }

    pub fn remove_connection(&mut self, participant_id: &str, connection_id: Option<&str>) -> bool {
        let key = Self::key(participant_id, connection_id);
        self.participants.remove(&key).is_some()
    }

    pub fn prune_expired(&mut self, now_ms: u64) -> bool {
        let before = self.participants.len();
        self.participants.retain(|_, p| match p.ttl_ms {
            Some(ttl) => now_ms.saturating_sub(p.updated_at_ms) <= ttl,
            None => true,
        });
        self.participants.len() != before
    }

    pub fn active_list(&self, now_ms: u64) -> Vec<ParticipantPresence> {
        self.participants
            .values()
            .filter(|p| match p.ttl_ms {
                Some(ttl) => now_ms.saturating_sub(p.updated_at_ms) <= ttl,
                None => true,
            })
            .cloned()
            .collect()
    }

    /// Returns the most recently updated human participant's [`StudioFocus`], if any.
    pub fn primary_human_focus(&self, now_ms: u64) -> Option<&StudioFocus> {
        self.participants
            .values()
            .filter(|p| {
                p.kind == ParticipantKind::Human
                    && p.focus.is_some()
                    && p.ttl_ms
                        .map(|ttl| now_ms.saturating_sub(p.updated_at_ms) <= ttl)
                        .unwrap_or(true)
            })
            .max_by_key(|p| p.updated_at_ms)
            .and_then(|p| p.focus.as_ref())
    }
}

/// One candidate variation staged by an AI agent for user preview & approval.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VariationProposal {
    pub id: String,
    pub label: String,
    #[serde(default)]
    pub rationale: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_scope: Option<String>,
    #[serde(default)]
    pub patch: DesignerPatch,
    /// Optional structural Paperclip AST / design mutations applied atomically on approval.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pc_ops: Vec<crate::reconciler::StateOp>,
    /// Optional code file writes (e.g. `behavior.js`) applied atomically on approval.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub code_writes: BTreeMap<String, String>,
    /// Optional binary/text workspace asset writes (`workspace/relative/path` -> `BlobStore` sha256)
    /// applied atomically alongside `pc_ops` & `code_writes` on approval — works for any engine
    /// (Brushwork sliced layers, custom engine sprites/textures/tilemaps, shaders, etc.).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub asset_writes: BTreeMap<String, String>,
    /// When `true`, marks this proposal as a private off-screen draft (e.g., during a quiet
    /// multi-pass self-critique polish loop) so Studio keeps the live canvas calm until published.
    #[serde(default)]
    pub private: bool,
    /// Optional workspace revision against which this draft was authored — checked by
    /// `SessionReconciler` on `staging.apply` so stale long-running pipelines never silently
    /// clobber concurrent human edits.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base_rev: Option<u64>,
    /// Optional thread ID that should receive a server-minted `Revision` Undo entry when applied.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thread_id: Option<String>,
    /// Optional explicit transaction group ID for atomic multi-file 1-click Undo (`history.revertGroup`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tx_group_id: Option<String>,
    #[serde(default = "default_status_pending")]
    pub status: String,
    #[serde(default = "default_origin_mcp")]
    pub origin: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preview_data_url: Option<String>,
    /// M35 (`P0-02`): True once `pc_ops` paths were resolved to typed canonical relative paths at
    /// staging admission so `verify` and `apply` NEVER re-normalize a raw path onto a different file!
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub pc_paths_normalized: bool,
    /// M35 (`P0-02`): Existence snapshot (`canonical_pc_rel -> existed_at_staging`) captured at
    /// staging admission so concurrent deletion/creation of the verified target fails closed!
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub staged_pc_target_existed: BTreeMap<String, bool>,
    /// Clean-break (`P1-02`): Per-file `IncarnationId` snapshot captured at staging admission and
    /// validated atomically inside the write-locked reconciler kernel so delete+recreate drift
    /// fails closed!
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub staged_pc_target_incarnations: BTreeMap<String, Option<u64>>,
}

fn default_status_pending() -> String {
    "pending".to_string()
}

fn default_origin_mcp() -> String {
    "mcp".to_string()
}

/// Non-destructive staging tray shared between Studio UI and external MCP/AI clients.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StagingSet {
    #[serde(default)]
    pub proposals: Vec<VariationProposal>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub previewing_id: Option<String>,
    /// Server-owned monotonic revision counter stamped on every staged proposal upsert so
    /// concurrent replacement (`V1 -> V2`) or discard between locks can NEVER be clobbered by an
    /// in-flight `apply` (kills C4 audit P0-02).
    #[serde(skip)]
    pub next_staged_seq: u64,
    #[serde(skip)]
    pub staged_seqs: BTreeMap<String, u64>,
    /// Unforgeable `dotwork-workspace-core` (`attest`) staged draft receipts bound to each
    /// staged proposal's `base_rev` and target `.pc` `IncarnationId`s at admission time.
    #[serde(skip)]
    pub staged_receipts: BTreeMap<String, dotwork_workspace_core::SerializedReceipt>,
}

impl StagingSet {
    pub fn is_empty(&self) -> bool {
        self.proposals.is_empty()
    }

    pub fn find(&self, id: &str) -> Option<&VariationProposal> {
        self.proposals.iter().find(|p| p.id == id)
    }

    /// C9 (`P0-03`): Return a public-safe projection excluding all `private: true` proposals
    /// (and clearing `previewing_id` if it references a private proposal) for broadcasts,
    /// `snapshot_json()`, and unfiltered LiveViews.
    pub fn public_only_projection(&self) -> Self {
        let proposals: Vec<VariationProposal> = self
            .proposals
            .iter()
            .filter(|p| !p.private)
            .cloned()
            .collect();
        let previewing_id = self
            .previewing_id
            .as_ref()
            .filter(|id| proposals.iter().any(|p| &p.id == *id))
            .cloned();
        Self {
            proposals,
            previewing_id,
            next_staged_seq: self.next_staged_seq,
            staged_seqs: BTreeMap::new(),
            staged_receipts: BTreeMap::new(),
        }
    }
}

/// One interactive input action executed on a live Studio canvas to verify `behavior.js`,
/// hover/click states, pointer physics, drivers, and cues.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "action", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum SimulatedInputStep {
    PointerMove {
        x: f32,
        y: f32,
        #[serde(default)]
        hold_ms: Option<u64>,
    },
    PointerDown {
        x: f32,
        y: f32,
        #[serde(default)]
        hold_ms: Option<u64>,
    },
    PointerUp {
        x: f32,
        y: f32,
        #[serde(default)]
        hold_ms: Option<u64>,
    },
    Click {
        x: f32,
        y: f32,
        #[serde(default)]
        hold_ms: Option<u64>,
    },
    Drag {
        from_x: f32,
        from_y: f32,
        to_x: f32,
        to_y: f32,
        #[serde(default)]
        steps: Option<u32>,
        #[serde(default)]
        hold_ms: Option<u64>,
    },
    KeyPress {
        key: String,
        #[serde(default)]
        hold_ms: Option<u64>,
    },
    SetDriver {
        #[serde(alias = "name")]
        driver: String,
        value: f32,
        #[serde(default)]
        hold_ms: Option<u64>,
    },
    FireCue {
        #[serde(alias = "id")]
        cue_id: String,
        #[serde(default)]
        hold_ms: Option<u64>,
    },
    Wait {
        ms: u64,
    },
}

/// Declarative visual & motion capture request executed by any [`FrameRenderer`].
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum CapturePlan {
    Single {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        at_secs: Option<f32>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        preview_patch: Option<DesignerPatch>,
        /// Optional uncommitted candidate `.pc` source overlays (`rel_path -> source`) rendered in
        /// an isolated shadow overlay without mutating committed session state or returning stale pixels.
        #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
        pc_overrides: BTreeMap<String, String>,
    },
    Filmstrip {
        times: Vec<f32>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        cue: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        from_state: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        to_state: Option<String>,
        /// Optional native mathematical loop period (`> 0` hints periodic shaders to wrap cleanly).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        loop_period_secs: Option<f32>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        preview_patch: Option<DesignerPatch>,
        #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
        pc_overrides: BTreeMap<String, String>,
    },
    DriverSweep {
        driver: String,
        samples: Vec<f32>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        preview_patch: Option<DesignerPatch>,
    },
    SimulateInput {
        steps: Vec<SimulatedInputStep>,
        #[serde(rename = "captureAfterEach", alias = "capture_after_each", default = "default_capture_each")]
        capture_after_each: bool,
        #[serde(rename = "previewPatch", alias = "preview_patch", default, skip_serializing_if = "Option::is_none")]
        preview_patch: Option<DesignerPatch>,
    },
}

impl CapturePlan {
    pub fn pc_overrides(&self) -> Option<&BTreeMap<String, String>> {
        match self {
            CapturePlan::Single { pc_overrides, .. }
            | CapturePlan::Filmstrip { pc_overrides, .. }
                if !pc_overrides.is_empty() =>
            {
                Some(pc_overrides)
            }
            _ => None,
        }
    }

    pub fn has_pc_overrides(&self) -> bool {
        self.pc_overrides().is_some()
    }
}

fn default_capture_each() -> bool {
    true
}

/// Result returned by [`FrameRenderer::capture`].
#[derive(Debug, Clone)]
pub struct CaptureOutput {
    pub frames: Vec<CapturedFrame>,
    pub contact_sheet_png: Option<Vec<u8>>,
    pub metrics: Option<MotionMetrics>,
    pub source: String,
    /// Optional structured browser DOM layout oracle report (`#dw-matrix-report`: overflow,
    /// clipping, `<44px` touch targets, `failedCount`) captured by headless Chrome.
    pub layout_report: Option<Value>,
}

pub type CaptureFuture<'a> = Pin<Box<dyn Future<Output = Result<CaptureOutput, String>> + Send + 'a>>;

/// Pluggable frame/motion renderer seam:
/// - [`LiveStudioBridge`] captures pixel-identical frames from a live attached `<DotworkStudio />`.
/// - A headless `wgpu` renderer can implement the exact same trait for UI-less CI / cloud agents.
pub trait FrameRenderer: Send + Sync {
    fn capture<'a>(&'a self, session_id: &'a str, plan: &'a CapturePlan) -> CaptureFuture<'a>;
}

/// Outbound JSON message sent to an attached `<DotworkStudio />` WebSocket to request frames.
#[derive(Debug, Clone)]
pub struct OutboundCaptureRequest {
    pub request_id: String,
    pub payload_json: String,
}

type CaptureWaiter = oneshot::Sender<Result<Vec<CapturedFrame>, String>>;

/// Live WebSocket bridge allowing `dotwork-server` (and MCP agents) to drive frame/filmstrip
/// captures directly on an attached `<DotworkStudio />` WebGL2 canvas.
pub struct LiveStudioBridge {
    next_req: AtomicU64,
    clients: Mutex<
        HashMap<
            String,
            Vec<(
                String,
                Option<String>,
                mpsc::UnboundedSender<OutboundCaptureRequest>,
            )>,
        >,
    >,
    pending: Mutex<HashMap<String, CaptureWaiter>>,
    timeout: Duration,
}

impl Default for LiveStudioBridge {
    fn default() -> Self {
        Self::new()
    }
}

impl LiveStudioBridge {
    pub fn new() -> Self {
        Self {
            next_req: AtomicU64::new(1),
            clients: Mutex::new(HashMap::new()),
            pending: Mutex::new(HashMap::new()),
            timeout: Duration::from_secs(60),
        }
    }

    /// Registers a live Studio WebSocket for `(session_id, client_id)`, returning its capture receiver.
    pub fn attach_client(
        &self,
        session_id: &str,
        client_id: &str,
    ) -> mpsc::UnboundedReceiver<OutboundCaptureRequest> {
        self.attach_client_inner(session_id, client_id, None)
    }

    /// M30 (`P1-06`): Register a channel-incarnation-bound capture client so a superseded socket
    /// tearing down after a lossless resume can NEVER detach the resumed channel's capture bridge!
    pub fn attach_client_for_channel(
        &self,
        session_id: &str,
        client_id: &str,
        channel_id: &str,
    ) -> mpsc::UnboundedReceiver<OutboundCaptureRequest> {
        self.attach_client_inner(session_id, client_id, Some(channel_id.to_string()))
    }

    fn attach_client_inner(
        &self,
        session_id: &str,
        client_id: &str,
        channel_id: Option<String>,
    ) -> mpsc::UnboundedReceiver<OutboundCaptureRequest> {
        let (tx, rx) = mpsc::unbounded_channel();
        let mut guard = self.clients.lock();
        let list = guard.entry(session_id.to_string()).or_default();
        list.retain(|(id, _, sender)| id != client_id && !sender.is_closed());
        list.push((client_id.to_string(), channel_id, tx));
        rx
    }

    /// Detaches only `client_id` from `session_id`, keeping other open tabs intact.
    pub fn detach_client(&self, session_id: &str, client_id: &str) {
        let mut guard = self.clients.lock();
        if let Some(list) = guard.get_mut(session_id) {
            list.retain(|(id, _, sender)| id != client_id && !sender.is_closed());
            if list.is_empty() {
                guard.remove(session_id);
            }
        }
    }

    /// M30 (`P1-06`): Detaches `client_id` ONLY when its currently attached channel incarnation
    /// matches `channel_id`, leaving any resumed replacement socket attached.
    pub fn detach_client_for_channel(&self, session_id: &str, client_id: &str, channel_id: &str) {
        let mut guard = self.clients.lock();
        if let Some(list) = guard.get_mut(session_id) {
            list.retain(|(id, ch, sender)| {
                !sender.is_closed()
                    && !(id == client_id && ch.as_deref() == Some(channel_id))
            });
            if list.is_empty() {
                guard.remove(session_id);
            }
        }
    }

    /// Registers a live Studio WebSocket for `session_id` under a default client id.
    pub fn attach(&self, session_id: &str) -> mpsc::UnboundedReceiver<OutboundCaptureRequest> {
        self.attach_client(session_id, "default")
    }

    pub fn detach(&self, session_id: &str) {
        self.detach_client(session_id, "default");
    }

    pub fn has_live_client(&self, session_id: &str) -> bool {
        let mut guard = self.clients.lock();
        if let Some(list) = guard.get_mut(session_id) {
            list.retain(|(_, _, sender)| !sender.is_closed());
            if list.is_empty() {
                guard.remove(session_id);
                return false;
            }
            return true;
        }
        false
    }

    pub fn has_client(&self, session_id: &str, client_id: &str) -> bool {
        let mut guard = self.clients.lock();
        if let Some(list) = guard.get_mut(session_id) {
            list.retain(|(_, _, sender)| !sender.is_closed());
            let found = list.iter().any(|(id, _, _)| id == client_id);
            if list.is_empty() {
                guard.remove(session_id);
                return false;
            }
            return found;
        }
        false
    }

    /// Resolves a pending capture request when `<DotworkStudio />` replies over WebSocket.
    pub fn resolve(&self, request_id: &str, result: Result<Vec<CapturedFrame>, String>) {
        if let Some(tx) = self
            .pending
            .lock()
            .remove(request_id)
        {
            let _ = tx.send(result);
        }
    }

    /// Requests raw captured frames from an attached `<DotworkStudio />` for `session_id`,
    /// preferring `preferred_client_id` (e.g. the live Studio window paired to an agent's `windowId`).
    /// When `strict_client` is true, ONLY `preferred_client_id` is tried (never borrowing another tab).
    pub async fn request_frames_for_client(
        &self,
        session_id: &str,
        preferred_client_id: Option<&str>,
        strict_client: bool,
        plan: &CapturePlan,
    ) -> Result<Vec<CapturedFrame>, String> {
        let senders: Vec<mpsc::UnboundedSender<OutboundCaptureRequest>> = {
            let mut guard = self.clients.lock();
            if let Some(list) = guard.get_mut(session_id) {
                list.retain(|(_, _, sender)| !sender.is_closed());
                let mut active: Vec<mpsc::UnboundedSender<OutboundCaptureRequest>> = Vec::with_capacity(list.len());
                if let Some(pref) = preferred_client_id {
                    for (id, _, s) in list.iter().rev() {
                        if id == pref {
                            active.push(s.clone());
                        }
                    }
                }
                if !strict_client {
                    for (id, _, s) in list.iter().rev() {
                        if preferred_client_id != Some(id.as_str()) {
                            active.push(s.clone());
                        }
                    }
                }
                if list.is_empty() {
                    guard.remove(session_id);
                }
                active
            } else {
                Vec::new()
            }
        };
        if senders.is_empty() {
            return Err(format!(
                "No live Studio client attached to session \"{session_id}\"."
            ));
        }

        let req_id = format!("cap-{}", self.next_req.fetch_add(1, Ordering::Relaxed));
        let (tx, rx) = oneshot::channel();
        self.pending
            .lock()
            .insert(req_id.clone(), tx);

        let payload = json!({
            "type": "capture_request",
            "requestId": req_id,
            "plan": plan,
        });
        let outbound = OutboundCaptureRequest {
            request_id: req_id.clone(),
            payload_json: payload.to_string(),
        };
        let mut dispatched = false;
        for sender in senders {
            if sender.send(outbound.clone()).is_ok() {
                dispatched = true;
                break;
            }
        }
        if !dispatched {
            self.pending.lock().remove(&req_id);
            return Err("Live Studio WebSocket disconnected before capture.".to_string());
        }

        match tokio::time::timeout(self.timeout, rx).await {
            Ok(Ok(res)) => res,
            Ok(Err(_)) => Err("Capture request cancelled.".to_string()),
            Err(_) => {
                self.pending.lock().remove(&req_id);
                Err("Timed out waiting for live Studio canvas capture.".to_string())
            }
        }
    }

    /// Requests raw captured frames from an attached `<DotworkStudio />` for `session_id`.
    pub async fn request_frames(
        &self,
        session_id: &str,
        plan: &CapturePlan,
    ) -> Result<Vec<CapturedFrame>, String> {
        self.request_frames_for_client(session_id, None, false, plan).await
    }

    /// Capture frames & optional contact sheet, preferring `preferred_client_id` when connected.
    pub async fn capture_for_client(
        &self,
        session_id: &str,
        preferred_client_id: Option<&str>,
        strict_client: bool,
        plan: &CapturePlan,
    ) -> Result<CaptureOutput, String> {
        let frames = self
            .request_frames_for_client(session_id, preferred_client_id, strict_client, plan)
            .await?;
        if frames.is_empty() {
            return Err("Studio returned zero frames.".to_string());
        }
        if frames.len() == 1 {
            let single = frames[0].png_bytes.clone();
            return Ok(CaptureOutput {
                frames,
                contact_sheet_png: Some(single),
                metrics: None,
                source: "live-studio".to_string(),
                layout_report: None,
            });
        }
        let (sheet, metrics) = crate::filmstrip::stitch_contact_sheet(&frames, 420)?;
        Ok(CaptureOutput {
            frames,
            contact_sheet_png: Some(sheet),
            metrics: Some(metrics),
            source: "live-studio".to_string(),
            layout_report: None,
        })
    }
}

impl FrameRenderer for LiveStudioBridge {
    fn capture<'a>(&'a self, session_id: &'a str, plan: &'a CapturePlan) -> CaptureFuture<'a> {
        Box::pin(async move { self.capture_for_client(session_id, None, false, plan).await })
    }
}

/// Complete canonical observation snapshot returned to MCP / AI clients.
#[derive(Debug, Clone)]
pub struct SessionObservation {
    pub snapshot: Value,
    pub focus: StudioFocus,
    pub awareness: Vec<ParticipantPresence>,
    pub staging: StagingSet,
    pub preview_png: Option<Vec<u8>>,
    pub live_studio_attached: bool,
}

/// Filter a [`DesignerPatch`] against locked parameters, returning `(filtered_patch, blocked_keys)`.
pub fn enforce_locks(patch: &DesignerPatch, locked: &[String]) -> (DesignerPatch, Vec<String>) {
    if locked.is_empty() {
        return (patch.clone(), Vec::new());
    }
    let mut filtered = patch.clone();
    let mut blocked = Vec::new();
    filtered.set_params.retain(|k, _| {
        let bare = k.strip_prefix("param.").unwrap_or(k);
        let is_locked = locked.iter().any(|l| {
            let lb = l.strip_prefix("param.").unwrap_or(l);
            l == k || lb == bare
        });
        if is_locked {
            blocked.push(k.clone());
            false
        } else {
            true
        }
    });
    (filtered, blocked)
}

/// Helper to create a shared [`LiveStudioBridge`].
pub fn shared_live_bridge() -> Arc<LiveStudioBridge> {
    Arc::new(LiveStudioBridge::new())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn live_studio_bridge_preserves_other_tab_when_first_detaches() {
        let bridge = LiveStudioBridge::new();
        let _rx1 = bridge.attach_client("s1", "tab-1");
        let mut rx2 = bridge.attach_client("s1", "tab-2");
        assert!(bridge.has_live_client("s1"));

        // Detaching tab-1 must NOT sever live captures for tab-2.
        bridge.detach_client("s1", "tab-1");
        assert!(bridge.has_live_client("s1"));

        let bridge_arc = Arc::new(bridge);
        let b2 = bridge_arc.clone();
        let handle = tokio::spawn(async move {
            let req = rx2.recv().await.expect("tab-2 receives capture request");
            b2.resolve(
                &req.request_id,
                Ok(vec![CapturedFrame {
                    label: "ok".to_string(),
                    png_bytes: vec![1, 2, 3],
                }]),
            );
        });

        let frames = bridge_arc
            .request_frames(
                "s1",
                &CapturePlan::Single {
                    at_secs: None,
                    preview_patch: None,
                    pc_overrides: BTreeMap::new(),
                },
            )
            .await
            .expect("capture succeeds via tab-2");
        handle.await.expect("task joins");
        assert_eq!(frames.len(), 1);
        assert_eq!(frames[0].label, "ok");

        bridge_arc.detach_client("s1", "tab-2");
        assert!(!bridge_arc.has_live_client("s1"));
    }

    #[tokio::test]
    async fn live_studio_bridge_prefers_matching_window_client_over_newer_tab() {
        let bridge = Arc::new(LiveStudioBridge::new());
        let mut rx1 = bridge.attach_client("s1", "tab-a");
        let mut rx2 = bridge.attach_client("s1", "tab-b");

        let b_clone = bridge.clone();
        let h1 = tokio::spawn(async move {
            let req = rx1.recv().await.expect("tab-a receives preferred capture");
            b_clone.resolve(
                &req.request_id,
                Ok(vec![CapturedFrame {
                    label: "from-tab-a".to_string(),
                    png_bytes: vec![10, 20, 30],
                }]),
            );
        });

        let frames = bridge
            .request_frames_for_client(
                "s1",
                Some("tab-a"),
                true,
                &CapturePlan::Single {
                    at_secs: None,
                    preview_patch: None,
                    pc_overrides: BTreeMap::new(),
                },
            )
            .await
            .expect("preferred tab-a capture succeeds");
        h1.await.expect("h1 joins");
        assert_eq!(frames[0].label, "from-tab-a");
        assert!(
            rx2.try_recv().is_err(),
            "newer tab-b must NOT receive capture meant for tab-a"
        );
    }

    #[test]
    fn studio_focus_round_trips_locked_fields_and_preserves_in_lean_presence() {
        let raw = serde_json::json!({
            "activePcPath": "screens/recipes.pc",
            "lockedParams": ["speed"],
            "lockedFields": ["pc/screens/recipes.pc/el/hero", "pc/tokens.pc/token/accent"]
        });
        let focus: StudioFocus = serde_json::from_value(raw).expect("StudioFocus deserializes");
        assert_eq!(
            focus.locked_fields,
            vec![
                "pc/screens/recipes.pc/el/hero".to_string(),
                "pc/tokens.pc/token/accent".to_string()
            ]
        );
        let lean = focus.lean_presence();
        assert_eq!(lean.locked_fields, focus.locked_fields);
        let reserialized = serde_json::to_value(&lean).expect("StudioFocus serializes");
        assert_eq!(
            reserialized["lockedFields"][0],
            "pc/screens/recipes.pc/el/hero"
        );
    }
}
