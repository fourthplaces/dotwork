//! Pure, deterministic Designer workspace shell state machine (Seam 2).
//!
//! `transition_workspace(&state, event) -> WorkspaceTransitionResult { state, effects, changed, keyHandled }`
//!
//! Owns the pure state and side-effect *decisions* that previously lived in the Swift
//! `reduceNativeStudio` shell reducer: active `.pc` file and stage surface kind, file list,
//! stage zoom/pan (step, reset, fit, cursor anchor, gesture-end commit), surface reload revision,
//! sidebar tab and panel visibility, Inspector target + optimistic `.pc` style edits with revert on
//! failure (respecting read-only nodes), server undo/redo availability, server invalidation
//! refreshes, request/target/revision fences, and canvas tool selection with a spring-loaded
//! Space → hand override routed through [`crate::commands::transition_keymap`].
//!
//! Hosts execute [`WorkspaceEffect`]s (HTTP/WS calls, applying fetched payloads) and feed results
//! back as [`WorkspaceEvent`] facts carrying the effect's `requestId`. Large payloads (the `.pc`
//! layer tree) stay host-side: Rust only fences the response and tells the host to apply it via
//! [`WorkspaceEffect::ApplyPcTree`]. Continuous gestures (pinch, hand-drag, wheel) stay host-local
//! and commit once with [`WorkspaceEvent::StageViewportCommitted`]; no per-frame JSON crosses the seam.
//!
//! Stage coordinates: `screen = world * stageZoom + stagePan`, with `screen` measured in points from
//! the stage viewport's top-left corner (same convention as the web Studio canvas transform).

use crate::commands::{
    transition_keymap, CommandBindingDescriptor, CommandEnv, CommandWhen, KeyEventInput,
    KeymapDecision, KeymapTransitionEvent,
};
use crate::gesture::Point2D;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

// ============================================================================
// Constants
// ============================================================================

/// Lower stage zoom bound (matches web Studio canvas `MIN_ZOOM`).
pub const MIN_STAGE_ZOOM: f64 = 0.05;
/// Upper stage zoom bound (matches web Studio canvas `MAX_ZOOM`).
pub const MAX_STAGE_ZOOM: f64 = 256.0;
/// Initial stage zoom (matches the native Designer's historical default).
pub const DEFAULT_STAGE_ZOOM: f64 = 0.65;
/// Base multiplicative zoom step below 2x (1.5x between 2x and 8x, 2x at/above 8x).
pub const STAGE_ZOOM_STEP: f64 = 1.25;
/// Fraction of the viewport the fitted content may fill on each axis.
pub const STAGE_FIT_FILL: f64 = 0.9;

pub const CMD_TOOL_SELECT: &str = "tool.select";
pub const CMD_TOOL_HAND: &str = "tool.hand";
pub const CMD_TOOL_BOX: &str = "tool.box";
pub const CMD_TOOL_TEXT: &str = "tool.text";
/// Spring-loaded (hold) Space → temporary hand tool.
pub const CMD_TOOL_HAND_TEMPORARY: &str = "tool.hand_temporary";
pub const CMD_ZOOM_IN: &str = "view.zoom_in";
pub const CMD_ZOOM_OUT: &str = "view.zoom_out";
pub const CMD_ZOOM_RESET: &str = "view.zoom_reset";

// ============================================================================
// Wire model
// ============================================================================

/// Active authoring stage surface kind (wire values match Swift `StageSurfaceKind` raw values).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum StageSurfaceKind {
    #[serde(rename = "html")]
    Html,
    #[default]
    #[serde(rename = "dotwork/brushwork")]
    Brushwork,
    #[serde(rename = "swiftui")]
    SwiftUi,
}

impl StageSurfaceKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Html => "html",
            Self::Brushwork => "dotwork/brushwork",
            Self::SwiftUi => "swiftui",
        }
    }

    /// `true` for Paperclip `.pc` surfaces (`html`, `swiftui`) whose nodes are server-inspectable.
    pub fn is_paperclip(self) -> bool {
        !matches!(self, Self::Brushwork)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum WorkspaceLeftTab {
    #[default]
    Layers,
    Files,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum WorkspaceTool {
    #[default]
    Select,
    Hand,
    Box,
    Text,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ZoomDirection {
    In,
    Out,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ServerCommand {
    Undo,
    Redo,
}

/// Server channel event types that may invalidate the open document. Wire values are the raw
/// `dotwork-server` event type strings; unknown strings round-trip through `Other`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "String", into = "String")]
pub enum ServerInvalidationReason {
    PcUpdated,
    ReconcileCommitted,
    ReconcileReverted,
    Undo,
    Redo,
    CommandApplied,
    Other(String),
}

impl ServerInvalidationReason {
    /// Whether this event changes `.pc` document content (and so requires refreshes).
    pub fn invalidates_document(&self) -> bool {
        !matches!(self, Self::Other(_))
    }
}

impl From<String> for ServerInvalidationReason {
    fn from(raw: String) -> Self {
        match raw.as_str() {
            "pc_updated" => Self::PcUpdated,
            "reconcile_committed" => Self::ReconcileCommitted,
            "reconcile_reverted" => Self::ReconcileReverted,
            "undo" => Self::Undo,
            "redo" => Self::Redo,
            "command_applied" => Self::CommandApplied,
            _ => Self::Other(raw),
        }
    }
}

impl From<ServerInvalidationReason> for String {
    fn from(reason: ServerInvalidationReason) -> Self {
        match reason {
            ServerInvalidationReason::PcUpdated => "pc_updated".to_string(),
            ServerInvalidationReason::ReconcileCommitted => "reconcile_committed".to_string(),
            ServerInvalidationReason::ReconcileReverted => "reconcile_reverted".to_string(),
            ServerInvalidationReason::Undo => "undo".to_string(),
            ServerInvalidationReason::Redo => "redo".to_string(),
            ServerInvalidationReason::CommandApplied => "command_applied".to_string(),
            ServerInvalidationReason::Other(raw) => raw,
        }
    }
}

/// Stage viewport size in screen points.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct StageSize {
    #[serde(default)]
    pub width: f64,
    #[serde(default)]
    pub height: f64,
}

/// World-space content bounds used by `stageZoomFit`.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct StageRect {
    #[serde(default)]
    pub x: f64,
    #[serde(default)]
    pub y: f64,
    #[serde(default)]
    pub width: f64,
    #[serde(default)]
    pub height: f64,
}

fn default_pc_target() -> String {
    "html".to_string()
}

fn default_node_kind() -> String {
    "element".to_string()
}

/// A `.pc` file declared by the open project. Unknown host fields (`id`, `active`) are ignored;
/// an empty `label` is normalized to `path` when synced.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PcFileEntry {
    pub path: String,
    #[serde(default)]
    pub label: String,
    #[serde(default = "default_pc_target")]
    pub target: String,
}

/// Inspected Paperclip node style & provenance summary (mirrors Swift `PcInspectedNodeSnapshot`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PcInspectedNode {
    pub virt_id: String,
    #[serde(default)]
    pub source_id: Option<String>,
    #[serde(default)]
    pub source_file: Option<String>,
    #[serde(default)]
    pub name: String,
    #[serde(default = "default_node_kind")]
    pub kind: String,
    #[serde(default)]
    pub is_read_only: bool,
    #[serde(default)]
    pub active_styles: BTreeMap<String, String>,
    #[serde(default)]
    pub authored_styles: BTreeMap<String, String>,
}

/// An optimistic `.pc` style edit awaiting server acknowledgement, with its rollback snapshot.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PendingStyleEdit {
    pub request_id: u64,
    pub virt_id: String,
    pub property: String,
    pub value: String,
    #[serde(default)]
    pub previous_active: Option<String>,
    #[serde(default)]
    pub previous_authored: Option<String>,
}

/// Latest outstanding request id per refresh channel. A response is accepted only if its
/// `requestId` equals the channel's latest issued id (stale-response fence).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct WorkspaceInflight {
    pub files: Option<u64>,
    pub tree: Option<u64>,
    pub history: Option<u64>,
    pub inspect: Option<u64>,
}

/// Pure, serializable workspace shell state. Every field has a default, so `{}` decodes to
/// [`WorkspaceState::default`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct WorkspaceState {
    /// Connected `dotwork-server` session id (`null` = offline; all server effects require it).
    pub session_id: Option<String>,
    /// Highest server document revision observed (revision fence for invalidations/commits).
    pub server_rev: u64,
    pub active_pc_path: Option<String>,
    pub active_surface_kind: StageSurfaceKind,
    pub pc_files: Vec<PcFileEntry>,
    /// Monotonic (wrapping) counter; hosts reload the rendered surface whenever it changes.
    pub surface_revision: u64,
    pub stage_zoom: f64,
    pub stage_pan: Point2D,
    pub stage_viewport: StageSize,
    pub left_tab: WorkspaceLeftTab,
    pub left_panel_open: bool,
    pub right_panel_open: bool,
    pub active_tool: WorkspaceTool,
    /// Temporary tool override (Space-held hand). Effective tool = `toolOverride ?? activeTool`.
    pub tool_override: Option<WorkspaceTool>,
    /// Spring-loaded hold command ids tracked by `transition_keymap`.
    pub active_holds: Vec<String>,
    /// Node (virtId) the Inspector should show; driven by host selection.
    pub inspect_target: Option<String>,
    pub inspected_node: Option<PcInspectedNode>,
    pub pending_style_edits: Vec<PendingStyleEdit>,
    pub can_undo: bool,
    pub can_redo: bool,
    /// Last issued request id (ids start at 1 and increase monotonically).
    pub next_request_id: u64,
    pub inflight: WorkspaceInflight,
}

impl Default for WorkspaceState {
    fn default() -> Self {
        Self {
            session_id: None,
            server_rev: 0,
            active_pc_path: None,
            active_surface_kind: StageSurfaceKind::default(),
            pc_files: Vec::new(),
            surface_revision: 0,
            stage_zoom: DEFAULT_STAGE_ZOOM,
            stage_pan: Point2D { x: 0.0, y: 0.0 },
            stage_viewport: StageSize::default(),
            left_tab: WorkspaceLeftTab::default(),
            left_panel_open: true,
            right_panel_open: true,
            active_tool: WorkspaceTool::default(),
            tool_override: None,
            active_holds: Vec::new(),
            inspect_target: None,
            inspected_node: None,
            pending_style_edits: Vec::new(),
            can_undo: false,
            can_redo: false,
            next_request_id: 0,
            inflight: WorkspaceInflight::default(),
        }
    }
}

impl WorkspaceState {
    /// Tool the canvas should currently behave as (`toolOverride ?? activeTool`).
    pub fn effective_tool(&self) -> WorkspaceTool {
        self.tool_override.unwrap_or(self.active_tool)
    }
}

/// User intents (`UI`) and host/server facts (`fact`) dispatched into [`transition_workspace`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum WorkspaceEvent {
    // ---- UI intents -------------------------------------------------------
    PcFileSelected {
        path: String,
    },
    SurfaceKindSelected {
        kind: StageSurfaceKind,
    },
    LeftTabSelected {
        tab: WorkspaceLeftTab,
    },
    LeftPanelToggled,
    RightPanelToggled,
    ToolSelected {
        tool: WorkspaceTool,
    },
    /// Settled stage viewport size (send on layout change, not every live-resize frame).
    StageViewportResized {
        width: f64,
        height: f64,
    },
    /// Discrete zoom step about `anchor` (cursor, viewport-local points); viewport center if absent.
    StageZoomStepped {
        direction: ZoomDirection,
        #[serde(default)]
        anchor: Option<Point2D>,
    },
    /// Zoom to 100% about the viewport center.
    StageZoomReset,
    /// Fit `content` (world space) into the current viewport (never upscales past 100%).
    StageZoomFit {
        content: StageRect,
    },
    /// Gesture-end commit of a host-local continuous pan/pinch.
    StageViewportCommitted {
        zoom: f64,
        pan: Point2D,
    },
    /// Host selection changed; the Inspector follows this node (`null` clears it).
    InspectTargetChanged {
        #[serde(default, rename = "virtId")]
        virt_id: Option<String>,
    },
    PcStyleEdited {
        property: String,
        value: String,
    },
    UndoRequested,
    RedoRequested,
    KeyDown {
        event: KeyEventInput,
    },
    KeyUp {
        event: KeyEventInput,
    },
    WindowBlurred,

    // ---- Host / server facts ---------------------------------------------
    SessionConnected {
        #[serde(rename = "sessionId")]
        session_id: String,
        #[serde(default)]
        rev: u64,
        #[serde(default, rename = "activePcPath")]
        active_pc_path: Option<String>,
        #[serde(default)]
        target: Option<String>,
    },
    SessionDisconnected,
    PcFilesSynced {
        #[serde(rename = "requestId")]
        request_id: u64,
        files: Vec<PcFileEntry>,
    },
    /// Tree payload stays host-side keyed by `requestId`; only metadata crosses the seam.
    PcTreeSynced {
        #[serde(rename = "requestId")]
        request_id: u64,
        #[serde(default)]
        entry: String,
        #[serde(default)]
        target: String,
    },
    HistorySynced {
        #[serde(rename = "requestId")]
        request_id: u64,
        #[serde(rename = "canUndo")]
        can_undo: bool,
        #[serde(rename = "canRedo")]
        can_redo: bool,
    },
    InspectedNodeSynced {
        #[serde(rename = "requestId")]
        request_id: u64,
        #[serde(default)]
        node: Option<PcInspectedNode>,
    },
    PcStyleEditCommitted {
        #[serde(rename = "requestId")]
        request_id: u64,
        #[serde(default)]
        rev: Option<u64>,
    },
    PcStyleEditFailed {
        #[serde(rename = "requestId")]
        request_id: u64,
        #[serde(default)]
        message: Option<String>,
    },
    ServerInvalidated {
        reason: ServerInvalidationReason,
        #[serde(default)]
        rev: Option<u64>,
    },
}

/// Declarative side effects for the host side-effect engine.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum WorkspaceEffect {
    RefreshPcFiles {
        #[serde(rename = "requestId")]
        request_id: u64,
        #[serde(rename = "sessionId")]
        session_id: String,
    },
    RefreshPcTree {
        #[serde(rename = "requestId")]
        request_id: u64,
        #[serde(rename = "sessionId")]
        session_id: String,
        #[serde(default)]
        entry: Option<String>,
    },
    RefreshHistory {
        #[serde(rename = "requestId")]
        request_id: u64,
        #[serde(rename = "sessionId")]
        session_id: String,
    },
    InspectPcNode {
        #[serde(rename = "requestId")]
        request_id: u64,
        #[serde(rename = "sessionId")]
        session_id: String,
        path: String,
        #[serde(rename = "virtId")]
        virt_id: String,
    },
    /// Apply the host-held tree payload received for `requestId` (it passed the fences).
    ApplyPcTree {
        #[serde(rename = "requestId")]
        request_id: u64,
    },
    MutatePcStyle {
        #[serde(rename = "requestId")]
        request_id: u64,
        #[serde(rename = "sessionId")]
        session_id: String,
        path: String,
        #[serde(rename = "elementId")]
        element_id: String,
        property: String,
        value: String,
    },
    StyleEditReverted {
        #[serde(rename = "requestId")]
        request_id: u64,
        #[serde(rename = "virtId")]
        virt_id: String,
        property: String,
        #[serde(default)]
        message: Option<String>,
    },
    DispatchServerCommand {
        #[serde(rename = "sessionId")]
        session_id: String,
        command: ServerCommand,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceTransitionResult {
    pub state: WorkspaceState,
    pub effects: Vec<WorkspaceEffect>,
    /// `state != previous state`.
    pub changed: bool,
    /// Key events only: the workspace keymap matched, so the host should consume the key.
    #[serde(default)]
    pub key_handled: bool,
}

// ============================================================================
// Keymap
// ============================================================================

fn binding(id: &str, shortcut: &str, aliases: &[&str], hold: bool) -> CommandBindingDescriptor {
    CommandBindingDescriptor {
        id: id.to_string(),
        shortcut: shortcut.to_string(),
        aliases: aliases.iter().map(|a| a.to_string()).collect(),
        when: CommandWhen::Canvas,
        hold,
    }
}

/// Workspace-owned canvas shortcuts (all `when: canvas`). Typing suppression follows
/// [`crate::commands::match_command_key`]: plain keys (V/H/R/T/Space) are ignored while typing;
/// `Mod+=`/`Mod+-`/`Mod+0` remain active.
pub fn workspace_command_bindings() -> Vec<CommandBindingDescriptor> {
    vec![
        binding(CMD_TOOL_SELECT, "V", &[], false),
        binding(CMD_TOOL_HAND, "H", &[], false),
        binding(CMD_TOOL_BOX, "R", &[], false),
        binding(CMD_TOOL_TEXT, "T", &[], false),
        binding(CMD_TOOL_HAND_TEMPORARY, "Space", &[], true),
        binding(CMD_ZOOM_IN, "Mod+=", &["Mod++"], false),
        binding(CMD_ZOOM_OUT, "Mod+-", &[], false),
        binding(CMD_ZOOM_RESET, "Mod+0", &[], false),
    ]
}

fn command_env(state: &WorkspaceState) -> CommandEnv {
    CommandEnv {
        in_workspace: true,
        right_panel_open: state.right_panel_open,
        ..CommandEnv::default()
    }
}

// ============================================================================
// Pure helpers
// ============================================================================

/// Rounds to 3 decimals and normalizes `-0.0` to `0.0` so wire values stay clean and stable.
fn round3(v: f64) -> f64 {
    let r = (v * 1000.0).round() / 1000.0;
    if r == 0.0 {
        0.0
    } else {
        r
    }
}

fn clamp_zoom(z: f64) -> f64 {
    z.clamp(MIN_STAGE_ZOOM, MAX_STAGE_ZOOM)
}

fn sanitize_zoom(z: f64) -> f64 {
    if z.is_finite() && z > 0.0 {
        clamp_zoom(z)
    } else {
        1.0
    }
}

fn finite_point(p: &Point2D) -> bool {
    p.x.is_finite() && p.y.is_finite()
}

fn non_empty(s: Option<String>) -> Option<String> {
    s.filter(|v| !v.is_empty())
}

fn viewport_center(state: &WorkspaceState) -> Point2D {
    Point2D {
        x: state.stage_viewport.width / 2.0,
        y: state.stage_viewport.height / 2.0,
    }
}

/// Sets zoom while keeping the world point under `anchor` fixed on screen.
fn zoom_about(next: &mut WorkspaceState, target_zoom: f64, anchor: Point2D) {
    let cur = sanitize_zoom(next.stage_zoom);
    if target_zoom == next.stage_zoom {
        return;
    }
    let ratio = target_zoom / cur;
    next.stage_pan = Point2D {
        x: round3(anchor.x - (anchor.x - next.stage_pan.x) * ratio),
        y: round3(anchor.y - (anchor.y - next.stage_pan.y) * ratio),
    };
    next.stage_zoom = target_zoom;
}

fn zoom_step(next: &mut WorkspaceState, direction: ZoomDirection, anchor: Option<Point2D>) {
    let cur = sanitize_zoom(next.stage_zoom);
    let raw = match direction {
        ZoomDirection::In => {
            let step = if cur >= 8.0 {
                2.0
            } else if cur >= 2.0 {
                1.5
            } else {
                STAGE_ZOOM_STEP
            };
            cur * step
        }
        ZoomDirection::Out => {
            let step = if cur > 8.0 {
                2.0
            } else if cur > 2.0 {
                1.5
            } else {
                STAGE_ZOOM_STEP
            };
            cur / step
        }
    };
    let target = clamp_zoom(round3(raw));
    let center = viewport_center(next);
    let anchor = anchor.filter(finite_point).unwrap_or(center);
    zoom_about(next, target, anchor);
}

fn zoom_reset(next: &mut WorkspaceState) {
    let center = viewport_center(next);
    zoom_about(next, 1.0, center);
}

fn zoom_fit(next: &mut WorkspaceState, content: StageRect) {
    let vw = next.stage_viewport.width;
    let vh = next.stage_viewport.height;
    let valid = vw.is_finite()
        && vh.is_finite()
        && vw > 0.0
        && vh > 0.0
        && content.x.is_finite()
        && content.y.is_finite()
        && content.width.is_finite()
        && content.height.is_finite()
        && content.width > 0.0
        && content.height > 0.0;
    if !valid {
        return;
    }
    let fit = (vw * STAGE_FIT_FILL / content.width)
        .min(vh * STAGE_FIT_FILL / content.height)
        .min(1.0);
    let z = clamp_zoom(round3(fit));
    let cx = content.x + content.width / 2.0;
    let cy = content.y + content.height / 2.0;
    next.stage_zoom = z;
    next.stage_pan = Point2D {
        x: round3(vw / 2.0 - cx * z),
        y: round3(vh / 2.0 - cy * z),
    };
}

fn surface_kind_for_file_target(target: &str) -> StageSurfaceKind {
    if target == "swiftui" {
        StageSurfaceKind::SwiftUi
    } else {
        StageSurfaceKind::Html
    }
}

fn issue_request_id(next: &mut WorkspaceState) -> u64 {
    next.next_request_id = next.next_request_id.wrapping_add(1);
    next.next_request_id
}

fn bump_surface(next: &mut WorkspaceState) {
    next.surface_revision = next.surface_revision.wrapping_add(1);
}

fn clear_inspection(next: &mut WorkspaceState) {
    next.inspect_target = None;
    next.inspected_node = None;
    next.inflight.inspect = None;
}

fn request_files(next: &mut WorkspaceState, effects: &mut Vec<WorkspaceEffect>) {
    let Some(session_id) = next.session_id.clone() else {
        next.inflight.files = None;
        return;
    };
    let request_id = issue_request_id(next);
    next.inflight.files = Some(request_id);
    effects.push(WorkspaceEffect::RefreshPcFiles {
        request_id,
        session_id,
    });
}

fn request_tree(next: &mut WorkspaceState, effects: &mut Vec<WorkspaceEffect>) {
    let Some(session_id) = next.session_id.clone() else {
        next.inflight.tree = None;
        return;
    };
    let request_id = issue_request_id(next);
    next.inflight.tree = Some(request_id);
    effects.push(WorkspaceEffect::RefreshPcTree {
        request_id,
        session_id,
        entry: next.active_pc_path.clone(),
    });
}

fn request_history(next: &mut WorkspaceState, effects: &mut Vec<WorkspaceEffect>) {
    let Some(session_id) = next.session_id.clone() else {
        next.inflight.history = None;
        return;
    };
    let request_id = issue_request_id(next);
    next.inflight.history = Some(request_id);
    effects.push(WorkspaceEffect::RefreshHistory {
        request_id,
        session_id,
    });
}

/// Issues an Inspector fetch for the current target when connected on a Paperclip surface with
/// an active `.pc` path; otherwise clears the inspect fence.
fn request_inspect(next: &mut WorkspaceState, effects: &mut Vec<WorkspaceEffect>) {
    next.inflight.inspect = None;
    if !next.active_surface_kind.is_paperclip() {
        return;
    }
    let (Some(session_id), Some(virt_id), Some(path)) = (
        next.session_id.clone(),
        next.inspect_target.clone(),
        non_empty(next.active_pc_path.clone()),
    ) else {
        return;
    };
    let request_id = issue_request_id(next);
    next.inflight.inspect = Some(request_id);
    effects.push(WorkspaceEffect::InspectPcNode {
        request_id,
        session_id,
        path,
        virt_id,
    });
}

/// Refresh order is fixed: files (optional) → tree → history → selected inspection.
fn refresh_document(
    next: &mut WorkspaceState,
    effects: &mut Vec<WorkspaceEffect>,
    include_files: bool,
) {
    if include_files {
        request_files(next, effects);
    }
    request_tree(next, effects);
    request_history(next, effects);
    request_inspect(next, effects);
}

fn select_pc_file(next: &mut WorkspaceState, effects: &mut Vec<WorkspaceEffect>, path: String) {
    if path.is_empty() || next.active_pc_path.as_deref() == Some(path.as_str()) {
        return;
    }
    if let Some(entry) = next.pc_files.iter().find(|f| f.path == path) {
        next.active_surface_kind = surface_kind_for_file_target(&entry.target);
    }
    next.active_pc_path = Some(path);
    clear_inspection(next);
    if next.session_id.is_some() {
        bump_surface(next);
        request_tree(next, effects);
    }
}

fn overlay_pending_edits(pending: &[PendingStyleEdit], node: &mut PcInspectedNode) {
    for edit in pending.iter().filter(|e| e.virt_id == node.virt_id) {
        node.active_styles
            .insert(edit.property.clone(), edit.value.clone());
        node.authored_styles
            .insert(edit.property.clone(), edit.value.clone());
    }
}

fn restore_style(map: &mut BTreeMap<String, String>, property: &str, previous: Option<String>) {
    match previous {
        Some(v) => {
            map.insert(property.to_string(), v);
        }
        None => {
            map.remove(property);
        }
    }
}

fn apply_style_edit(
    next: &mut WorkspaceState,
    effects: &mut Vec<WorkspaceEffect>,
    property: String,
    value: String,
) {
    if property.is_empty() {
        return;
    }
    let Some(session_id) = next.session_id.clone() else {
        return;
    };
    let Some(node) = next.inspected_node.as_ref() else {
        return;
    };
    if node.is_read_only {
        return;
    }
    if node.authored_styles.get(&property) == Some(&value) {
        return;
    }
    let Some(path) =
        non_empty(node.source_file.clone()).or_else(|| non_empty(next.active_pc_path.clone()))
    else {
        return;
    };
    let element_id = non_empty(node.source_id.clone()).unwrap_or_else(|| node.virt_id.clone());
    let virt_id = node.virt_id.clone();
    let previous_active = node.active_styles.get(&property).cloned();
    let previous_authored = node.authored_styles.get(&property).cloned();

    let request_id = issue_request_id(next);
    if let Some(node) = next.inspected_node.as_mut() {
        node.active_styles.insert(property.clone(), value.clone());
        node.authored_styles.insert(property.clone(), value.clone());
    }
    next.pending_style_edits.push(PendingStyleEdit {
        request_id,
        virt_id,
        property: property.clone(),
        value: value.clone(),
        previous_active,
        previous_authored,
    });
    effects.push(WorkspaceEffect::MutatePcStyle {
        request_id,
        session_id,
        path,
        element_id,
        property,
        value,
    });
}

fn fail_style_edit(
    next: &mut WorkspaceState,
    effects: &mut Vec<WorkspaceEffect>,
    request_id: u64,
    message: Option<String>,
) {
    let Some(idx) = next
        .pending_style_edits
        .iter()
        .position(|e| e.request_id == request_id)
    else {
        return;
    };
    let failed = next.pending_style_edits.remove(idx);
    // A later pending edit of the same property now owns the visible value: hand it the
    // pre-failure snapshot so its own failure would roll back to the last confirmed value.
    if let Some(later) = next.pending_style_edits[idx..]
        .iter_mut()
        .find(|e| e.virt_id == failed.virt_id && e.property == failed.property)
    {
        later.previous_active = failed.previous_active.clone();
        later.previous_authored = failed.previous_authored.clone();
    } else if let Some(node) = next
        .inspected_node
        .as_mut()
        .filter(|n| n.virt_id == failed.virt_id)
    {
        restore_style(
            &mut node.active_styles,
            &failed.property,
            failed.previous_active.clone(),
        );
        restore_style(
            &mut node.authored_styles,
            &failed.property,
            failed.previous_authored.clone(),
        );
    }
    effects.push(WorkspaceEffect::StyleEditReverted {
        request_id,
        virt_id: failed.virt_id,
        property: failed.property,
        message,
    });
}

fn run_workspace_command(
    next: &mut WorkspaceState,
    _effects: &mut Vec<WorkspaceEffect>,
    command_id: &str,
) {
    match command_id {
        CMD_TOOL_SELECT => next.active_tool = WorkspaceTool::Select,
        CMD_TOOL_HAND => next.active_tool = WorkspaceTool::Hand,
        CMD_TOOL_BOX => next.active_tool = WorkspaceTool::Box,
        CMD_TOOL_TEXT => next.active_tool = WorkspaceTool::Text,
        CMD_ZOOM_IN => zoom_step(next, ZoomDirection::In, None),
        CMD_ZOOM_OUT => zoom_step(next, ZoomDirection::Out, None),
        CMD_ZOOM_RESET => zoom_reset(next),
        _ => {}
    }
}

fn apply_key_decision(
    next: &mut WorkspaceState,
    effects: &mut Vec<WorkspaceEffect>,
    decision: KeymapDecision,
) -> bool {
    match decision {
        KeymapDecision::Noop => false,
        KeymapDecision::Execute { command_id } => {
            run_workspace_command(next, effects, &command_id);
            true
        }
        KeymapDecision::HoldBegin { command_id } => {
            if command_id == CMD_TOOL_HAND_TEMPORARY {
                next.tool_override = Some(WorkspaceTool::Hand);
            }
            true
        }
        KeymapDecision::HoldRepeatConsumed { .. } => true,
        KeymapDecision::HoldRelease { command_ids } => {
            if command_ids.iter().any(|id| id == CMD_TOOL_HAND_TEMPORARY) {
                next.tool_override = None;
            }
            true
        }
    }
}

fn route_key(
    next: &mut WorkspaceState,
    effects: &mut Vec<WorkspaceEffect>,
    ev: KeymapTransitionEvent,
) -> bool {
    let commands = workspace_command_bindings();
    let env = command_env(next);
    let res = transition_keymap(&next.active_holds, &commands, &env, ev);
    next.active_holds = res.active_holds;
    apply_key_decision(next, effects, res.decision)
}

// ============================================================================
// Transition
// ============================================================================

/// Pure, synchronous workspace shell transition. Never panics on any decodable input.
pub fn transition_workspace(
    current: &WorkspaceState,
    event: WorkspaceEvent,
) -> WorkspaceTransitionResult {
    let mut next = current.clone();
    let mut effects: Vec<WorkspaceEffect> = Vec::new();
    let mut key_handled = false;

    match event {
        // ---- UI intents ---------------------------------------------------
        WorkspaceEvent::PcFileSelected { path } => select_pc_file(&mut next, &mut effects, path),

        WorkspaceEvent::SurfaceKindSelected { kind } => {
            if next.active_surface_kind != kind {
                next.active_surface_kind = kind;
                clear_inspection(&mut next);
            }
        }

        WorkspaceEvent::LeftTabSelected { tab } => next.left_tab = tab,
        WorkspaceEvent::LeftPanelToggled => next.left_panel_open = !next.left_panel_open,
        WorkspaceEvent::RightPanelToggled => next.right_panel_open = !next.right_panel_open,
        WorkspaceEvent::ToolSelected { tool } => next.active_tool = tool,

        WorkspaceEvent::StageViewportResized { width, height } => {
            if width.is_finite() && height.is_finite() && width >= 0.0 && height >= 0.0 {
                next.stage_viewport = StageSize { width, height };
            }
        }
        WorkspaceEvent::StageZoomStepped { direction, anchor } => {
            zoom_step(&mut next, direction, anchor)
        }
        WorkspaceEvent::StageZoomReset => zoom_reset(&mut next),
        WorkspaceEvent::StageZoomFit { content } => zoom_fit(&mut next, content),
        WorkspaceEvent::StageViewportCommitted { zoom, pan } => {
            if zoom.is_finite() && zoom > 0.0 && finite_point(&pan) {
                next.stage_zoom = clamp_zoom(round3(zoom));
                next.stage_pan = Point2D {
                    x: round3(pan.x),
                    y: round3(pan.y),
                };
            }
        }

        WorkspaceEvent::InspectTargetChanged { virt_id } => {
            let virt_id = non_empty(virt_id);
            if next.inspect_target != virt_id {
                next.inspect_target = virt_id;
                next.inspected_node = None;
                request_inspect(&mut next, &mut effects);
            } else if next.inspect_target.is_some()
                && next.inspected_node.is_none()
                && next.inflight.inspect.is_none()
            {
                // Same target but nothing loaded or in flight: retry the fetch.
                request_inspect(&mut next, &mut effects);
            }
        }

        WorkspaceEvent::PcStyleEdited { property, value } => {
            apply_style_edit(&mut next, &mut effects, property, value)
        }

        WorkspaceEvent::UndoRequested => {
            if let (Some(session_id), true) = (next.session_id.clone(), next.can_undo) {
                effects.push(WorkspaceEffect::DispatchServerCommand {
                    session_id,
                    command: ServerCommand::Undo,
                });
            }
        }
        WorkspaceEvent::RedoRequested => {
            if let (Some(session_id), true) = (next.session_id.clone(), next.can_redo) {
                effects.push(WorkspaceEffect::DispatchServerCommand {
                    session_id,
                    command: ServerCommand::Redo,
                });
            }
        }

        WorkspaceEvent::KeyDown { event } => {
            key_handled = route_key(&mut next, &mut effects, KeymapTransitionEvent::KeyDown { event });
        }
        WorkspaceEvent::KeyUp { event } => {
            key_handled = route_key(&mut next, &mut effects, KeymapTransitionEvent::KeyUp { event });
        }
        WorkspaceEvent::WindowBlurred => {
            route_key(&mut next, &mut effects, KeymapTransitionEvent::WindowBlur);
            next.active_holds.clear();
            next.tool_override = None;
        }

        // ---- Host / server facts -----------------------------------------
        WorkspaceEvent::SessionConnected {
            session_id,
            rev,
            active_pc_path,
            target,
        } => {
            if !session_id.is_empty() {
                // A different live session means a different project: never inherit its file
                // list, active path, or inspector target (even if a filename matches).
                if next
                    .session_id
                    .as_deref()
                    .is_some_and(|prev| prev != session_id)
                {
                    next.pc_files.clear();
                    next.active_pc_path = None;
                    next.inspect_target = None;
                }
                next.session_id = Some(session_id);
                next.server_rev = rev;
                if let Some(path) = non_empty(active_pc_path) {
                    if next.active_pc_path.as_deref() != Some(path.as_str()) {
                        next.inspect_target = None;
                    }
                    next.active_pc_path = Some(path);
                }
                match target.as_deref() {
                    Some("swiftui") => next.active_surface_kind = StageSurfaceKind::SwiftUi,
                    Some("html") => next.active_surface_kind = StageSurfaceKind::Html,
                    _ => {}
                }
                next.can_undo = false;
                next.can_redo = false;
                next.inflight = WorkspaceInflight::default();
                next.pending_style_edits.clear();
                next.inspected_node = None;
                bump_surface(&mut next);
                refresh_document(&mut next, &mut effects, true);
            }
        }

        WorkspaceEvent::SessionDisconnected => {
            next.session_id = None;
            next.inflight = WorkspaceInflight::default();
            next.pending_style_edits.clear();
            next.can_undo = false;
            next.can_redo = false;
        }

        WorkspaceEvent::PcFilesSynced { request_id, files } => {
            if next.inflight.files == Some(request_id) {
                next.inflight.files = None;
                next.pc_files = files
                    .into_iter()
                    .filter(|f| !f.path.is_empty())
                    .map(|mut f| {
                        if f.label.is_empty() {
                            f.label = f.path.clone();
                        }
                        if f.target.is_empty() {
                            f.target = default_pc_target();
                        }
                        f
                    })
                    .collect();
                if next.active_pc_path.is_none() {
                    if let Some(first) = next.pc_files.first().map(|f| f.path.clone()) {
                        select_pc_file(&mut next, &mut effects, first);
                    }
                }
            }
        }

        WorkspaceEvent::PcTreeSynced {
            request_id,
            entry,
            target,
        } => {
            if next.inflight.tree == Some(request_id) {
                next.inflight.tree = None;
                if !entry.is_empty() && next.active_pc_path.as_deref() != Some(entry.as_str()) {
                    next.active_pc_path = Some(entry);
                }
                if target == "swiftui" && next.active_surface_kind == StageSurfaceKind::Brushwork
                {
                    next.active_surface_kind = StageSurfaceKind::SwiftUi;
                }
                effects.push(WorkspaceEffect::ApplyPcTree { request_id });
            }
        }

        WorkspaceEvent::HistorySynced {
            request_id,
            can_undo,
            can_redo,
        } => {
            if next.inflight.history == Some(request_id) {
                next.inflight.history = None;
                next.can_undo = can_undo;
                next.can_redo = can_redo;
            }
        }

        WorkspaceEvent::InspectedNodeSynced { request_id, node } => {
            let target_matches = match (&next.inspect_target, &node) {
                (Some(target), Some(n)) => &n.virt_id == target,
                (Some(_), None) => true,
                (None, _) => false,
            };
            if next.inflight.inspect == Some(request_id) && target_matches {
                next.inflight.inspect = None;
                let node = node.map(|mut n| {
                    overlay_pending_edits(&next.pending_style_edits, &mut n);
                    n
                });
                next.inspected_node = node;
            }
        }

        WorkspaceEvent::PcStyleEditCommitted { request_id, rev } => {
            if let Some(idx) = next
                .pending_style_edits
                .iter()
                .position(|e| e.request_id == request_id)
            {
                let committed = next.pending_style_edits.remove(idx);
                // Retire older in-flight edits of the same node+property: the server now holds
                // the newer value, so their late failure must not roll it back.
                let mut i = 0;
                next.pending_style_edits.retain(|e| {
                    let older = i < idx;
                    i += 1;
                    !(older
                        && e.virt_id == committed.virt_id
                        && e.property == committed.property)
                });
                if let Some(rev) = rev {
                    if next.session_id.is_some() && rev > next.server_rev {
                        next.server_rev = rev;
                        bump_surface(&mut next);
                        refresh_document(&mut next, &mut effects, false);
                    }
                }
            }
        }

        WorkspaceEvent::PcStyleEditFailed {
            request_id,
            message,
        } => fail_style_edit(&mut next, &mut effects, request_id, message),

        WorkspaceEvent::ServerInvalidated { reason, rev } => {
            let fresh = rev.map(|r| r > next.server_rev).unwrap_or(true);
            if next.session_id.is_some() && reason.invalidates_document() && fresh {
                if let Some(r) = rev {
                    next.server_rev = r;
                }
                bump_surface(&mut next);
                refresh_document(&mut next, &mut effects, true);
            }
        }
    }

    let changed = next != *current;
    WorkspaceTransitionResult {
        state: next,
        effects,
        changed,
        key_handled,
    }
}
