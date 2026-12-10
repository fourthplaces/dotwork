//! Canonical Dotwork Studio state composed of domain-owned slices.
//!
//! Mirrors `libs/studio/src/app/state.ts` 1:1 — each slice is owned and mutated
//! exclusively by its corresponding domain reducer.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::look::LookModel;

/// Top-level mode: Desktop opens on Gallery (and switches into Studio);
/// Web embed mounts directly into Studio with `embed_mode = true` (no Gallery chrome).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum SurfaceMode {
    Gallery,
    #[default]
    Studio,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum InspectorTab {
    #[default]
    Style,
    Motion,
    Assist,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum EngineKind {
    #[default]
    GpuSkin,
    SwiftUi,
    HtmlWeb,
    Brushwork,
}

impl EngineKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::GpuSkin => "GPU Skin",
            Self::SwiftUi => "SwiftUI",
            Self::HtmlWeb => "HTML / Web",
            Self::Brushwork => "Brushwork",
        }
    }

    pub fn badge(self) -> &'static str {
        match self {
            Self::GpuSkin => "WGSL / Metal",
            Self::SwiftUi => "SwiftUI",
            Self::HtmlWeb => "HTML / JS",
            Self::Brushwork => "Metal Instanced",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum InteractionMode {
    #[default]
    Design,
    Interact,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum FpsCap {
    #[default]
    Live,
    Fps24,
    Fps12,
}

impl FpsCap {
    pub fn label(self) -> &'static str {
        match self {
            Self::Live => "Live",
            Self::Fps24 => "24 fps",
            Self::Fps12 => "12 fps",
        }
    }

    pub fn next(self) -> Self {
        match self {
            Self::Live => Self::Fps24,
            Self::Fps24 => Self::Fps12,
            Self::Fps12 => Self::Live,
        }
    }

    pub fn step_secs(self) -> Option<f64> {
        match self {
            Self::Live => None,
            Self::Fps24 => Some(1.0 / 24.0),
            Self::Fps12 => Some(1.0 / 12.0),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum CurveKind {
    #[default]
    Spring,
    Easing,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TransitionSpec {
    pub kind: CurveKind,
    pub duration_secs: f64,
    pub bounce: f64,
    pub bezier: [f64; 4],
}

impl Default for TransitionSpec {
    fn default() -> Self {
        Self {
            kind: CurveKind::Spring,
            duration_secs: 0.72,
            bounce: 0.18,
            bezier: [0.22, 1.0, 0.36, 1.0],
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TimelineClip {
    pub id: u64,
    pub dial_id: String,
    pub start_secs: f64,
    pub duration_secs: f64,
    pub from: f64,
    pub to: f64,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct TimelineState {
    pub playhead_secs: f64,
    pub total_secs: f64,
    pub clips: Vec<TimelineClip>,
    pub selected_clip: Option<u64>,
    pub next_clip_id: u64,
}

impl TimelineState {
    pub fn new() -> Self {
        Self {
            playhead_secs: 0.0,
            total_secs: 6.0,
            clips: Vec::new(),
            selected_clip: None,
            next_clip_id: 1,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AssistMessage {
    pub role: String,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StagedLook {
    pub id: u64,
    pub label: String,
    pub summary: String,
    pub overrides: BTreeMap<String, Value>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NativeBoundsRect {
    pub node_id: String,
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

/// One artboard on the infinite canvas plane.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Artboard {
    pub id: u64,
    pub title: String,
    pub engine: EngineKind,
    pub width: f32,
    pub height: f32,
    pub world_x: f32,
    pub world_y: f32,
    pub bundle_json: Option<String>,
    pub look: Option<LookModel>,
    pub active_station: usize,
    pub overrides: BTreeMap<String, Value>,
    pub states: BTreeMap<String, String>,
    pub drivers: BTreeMap<String, f64>,
    pub calm: bool,
    pub timeline: TimelineState,
    pub assist_messages: Vec<AssistMessage>,
    pub staged_looks: Vec<StagedLook>,
    pub preview_url: Option<String>,
    pub native_rects: Vec<NativeBoundsRect>,
    pub load_error: Option<String>,
}

impl Artboard {
    pub fn effective_dial_value(&self, dial_id: &str) -> Option<Value> {
        if let Some(v) = self.overrides.get(dial_id) {
            return Some(v.clone());
        }
        if let Some(look) = &self.look {
            if let Some(station) = look.stations.get(self.active_station) {
                if let Some(v) = station.params.get(dial_id) {
                    return Some(v.clone());
                }
            }
            if let Some(dial) = look.dial(dial_id) {
                return Some(dial.default.clone());
            }
        }
        None
    }
}

/// Gallery item shown only in Desktop shell (`embed_mode == false`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GalleryProjectCard {
    pub id: String,
    pub title: String,
    pub subtitle: String,
    pub engine: EngineKind,
    pub accent_hex: u32,
    pub bundle_key: String,
    pub updated_label: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WorkspaceState {
    /// True for embeddable Web target (`dotwork-gpui-web`), false for Desktop with Gallery.
    pub embed_mode: bool,
    pub surface: SurfaceMode,
    pub project_title: String,
    pub light_theme: bool,
    pub compact: bool,
    pub sidebar_open: bool,
    pub inspector_open: bool,
    pub inspector_tab: InspectorTab,
    pub inspector_width: f32,
    pub timeline_open: bool,
    pub timeline_height: f32,
    pub gallery_filter: String,
    pub gallery_projects: Vec<GalleryProjectCard>,
}

impl Default for WorkspaceState {
    fn default() -> Self {
        Self {
            embed_mode: false,
            surface: SurfaceMode::Studio,
            project_title: "Untitled Studio".into(),
            light_theme: false,
            compact: false,
            sidebar_open: true,
            inspector_open: true,
            inspector_tab: InspectorTab::Style,
            inspector_width: 300.0,
            timeline_open: false,
            timeline_height: 196.0,
            gallery_filter: "All".into(),
            gallery_projects: default_gallery_projects(),
        }
    }
}

pub fn default_gallery_projects() -> Vec<GalleryProjectCard> {
    vec![
        GalleryProjectCard {
            id: "currents".into(),
            title: "Currents".into(),
            subtitle: "Multi-station WGSL / Metal fluid look with 12 live dials".into(),
            engine: EngineKind::GpuSkin,
            accent_hex: 0x38bdf8ff,
            bundle_key: "currents".into(),
            updated_label: "Starter Look".into(),
        },
        GalleryProjectCard {
            id: "swiftui-prism".into(),
            title: "Prism Phone (SwiftUI)".into(),
            subtitle: "Native Apple SwiftUI target synced with dotwork-server preview".into(),
            engine: EngineKind::SwiftUi,
            accent_hex: 0x818cf8ff,
            bundle_key: "swiftui-demo".into(),
            updated_label: "Native Target".into(),
        },
        GalleryProjectCard {
            id: "html-studio-kit".into(),
            title: "Studio Design Kit (HTML)".into(),
            subtitle: "Paperclip target html + web custom engines host".into(),
            engine: EngineKind::HtmlWeb,
            accent_hex: 0x6ee7b7ff,
            bundle_key: "html-demo".into(),
            updated_label: "Web Engine".into(),
        },
        GalleryProjectCard {
            id: "brushwork-canvas".into(),
            title: "Brushwork Impasto".into(),
            subtitle: "Instanced Metal brushstroke choreography over dotwork-runtime".into(),
            engine: EngineKind::Brushwork,
            accent_hex: 0xfbbf24ff,
            bundle_key: "brushwork-demo".into(),
            updated_label: "Metal Engine".into(),
        },
    ]
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CanvasState {
    pub boards: Vec<Artboard>,
    pub next_board_id: u64,
    pub pan_x: f32,
    pub pan_y: f32,
    pub zoom: f32,
    pub fit_mode: bool,
}

impl Default for CanvasState {
    fn default() -> Self {
        Self {
            boards: Vec::new(),
            next_board_id: 1,
            pan_x: 0.0,
            pan_y: 0.0,
            zoom: 1.0,
            fit_mode: true,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct SelectionState {
    pub selected_board: Option<u64>,
    pub hovered_board: Option<u64>,
    pub selected_node_id: Option<String>,
    pub interaction_mode: InteractionMode,
    pub open_color_dial: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StageState {
    pub playing: bool,
    pub fps_cap: FpsCap,
    pub transition: TransitionSpec,
    pub elapsed_secs: f64,
}

impl Default for StageState {
    fn default() -> Self {
        Self {
            playing: true,
            fps_cap: FpsCap::Live,
            transition: TransitionSpec::default(),
            elapsed_secs: 0.0,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct SessionSliceState {
    pub server_url: Option<String>,
    pub room_id: String,
    pub connected: bool,
    pub peer_count: usize,
    pub sync_rev: u64,
    pub last_status: String,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct DesignerState {
    pub prompt_draft: String,
    pub busy: bool,
    pub next_staged_id: u64,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct ModalsState {
    pub new_canvas_open: bool,
    pub new_canvas_preset: usize,
    pub settings_open: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct UndoSnapshot {
    pub label: String,
    pub canvas: CanvasState,
    pub selection: SelectionState,
}

/// Complete canonical Dotwork Studio state.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct DotworkState {
    pub workspace: WorkspaceState,
    pub canvas: CanvasState,
    pub selection: SelectionState,
    pub stage: StageState,
    pub session: SessionSliceState,
    pub designer: DesignerState,
    pub modals: ModalsState,
    pub undo_stack: Vec<UndoSnapshot>,
    pub redo_stack: Vec<UndoSnapshot>,
}

impl DotworkState {
    pub fn for_desktop_gallery() -> Self {
        let mut s = Self::default();
        s.workspace.embed_mode = false;
        s.workspace.surface = SurfaceMode::Gallery;
        s
    }

    pub fn for_web_embed() -> Self {
        let mut s = Self::default();
        s.workspace.embed_mode = true;
        s.workspace.surface = SurfaceMode::Studio;
        s
    }
}
