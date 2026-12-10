//! Single union of all past-tense fact events across Dotwork Studio domains.
//!
//! Mirrors `libs/studio/src/app/events.ts`. UI views and Engines only mutate state
//! by dispatching [`DotworkEvent`] values into [`crate::Machine`].

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::look::LookModel;
use crate::state::{
    CurveKind, EngineKind, FpsCap, InspectorTab, InteractionMode, NativeBoundsRect, SurfaceMode,
};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum DotworkEvent {
    Workspace(WorkspaceEvent),
    Canvas(CanvasEvent),
    Selection(SelectionEvent),
    Stage(StageEvent),
    Session(SessionEvent),
    Designer(DesignerEvent),
    Modals(ModalsEvent),
    History(HistoryEvent),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum WorkspaceEvent {
    SurfaceSwitched(SurfaceMode),
    GalleryProjectOpened {
        project_id: String,
        title: String,
        engine: EngineKind,
    },
    GalleryFilterChanged(String),
    ThemeLightToggled,
    CompactToggled,
    SidebarToggled,
    InspectorToggled,
    InspectorTabSelected(InspectorTab),
    InspectorWidthChanged(f32),
    TimelineToggled,
    ProjectRenamed(String),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum CanvasEvent {
    BoardAdded {
        title: String,
        engine: EngineKind,
        width: f32,
        height: f32,
    },
    BoardDuplicated(u64),
    BoardDeleted(u64),
    BoardRenamed {
        board_id: u64,
        title: String,
    },
    BoardLookLoaded {
        board_id: u64,
        bundle_json: String,
        look: LookModel,
    },
    BoardLoadFailed {
        board_id: u64,
        error: String,
    },
    BoardStationSelected {
        board_id: u64,
        station_index: usize,
    },
    BoardDialChanged {
        board_id: u64,
        dial_id: String,
        value: Value,
    },
    BoardDialReset {
        board_id: u64,
        dial_id: String,
    },
    BoardStateLayerChanged {
        board_id: u64,
        layer_id: String,
        state_id: String,
    },
    BoardDriverChanged {
        board_id: u64,
        driver_id: String,
        value: f64,
    },
    BoardCalmToggled {
        board_id: u64,
        calm: bool,
    },
    BoardNativeRectsUpdated {
        board_id: u64,
        rects: Vec<NativeBoundsRect>,
    },
    TimelineClipAdded {
        board_id: u64,
        dial_id: String,
        from: f64,
        to: f64,
    },
    TimelineClipRemoved {
        board_id: u64,
        clip_id: u64,
    },
    TimelinePlayheadScrubbed {
        board_id: u64,
        secs: f64,
    },
    Panned {
        dx: f32,
        dy: f32,
    },
    Zoomed {
        zoom: f32,
    },
    ZoomStepped {
        in_dir: bool,
    },
    FitRequested,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum SelectionEvent {
    BoardSelected(Option<u64>),
    BoardHovered(Option<u64>),
    NodeSelected(Option<String>),
    InteractionModeChanged(InteractionMode),
    ColorDialToggled(Option<String>),
    EscapePressed,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum StageEvent {
    PlayPauseToggled,
    PlayingSet(bool),
    FpsCapCycled,
    FpsCapSet(FpsCap),
    CurveKindSet(CurveKind),
    TransitionDurationSet(f64),
    TransitionBounceSet(f64),
    ClockAdvanced(f64),
    CueFired {
        board_id: u64,
        cue: String,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum SessionEvent {
    ServerConfigured {
        url: String,
        room_id: String,
    },
    Connected {
        peer_count: usize,
        sync_rev: u64,
    },
    Disconnected(String),
    RemoteSyncApplied {
        sync_rev: u64,
        summary: String,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum DesignerEvent {
    PromptSubmitted {
        board_id: u64,
        prompt: String,
    },
    ResponseReceived {
        board_id: u64,
        reply: String,
        staged_label: Option<String>,
        staged_overrides: Option<std::collections::BTreeMap<String, Value>>,
    },
    StagedLookApplied {
        board_id: u64,
        staged_id: u64,
    },
    StagedLookDismissed {
        board_id: u64,
        staged_id: u64,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum ModalsEvent {
    NewCanvasOpened,
    NewCanvasClosed,
    NewCanvasPresetSelected(usize),
    SettingsToggled,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum HistoryEvent {
    UndoRequested,
    RedoRequested,
}
