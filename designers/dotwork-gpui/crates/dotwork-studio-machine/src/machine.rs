//! FIFO-queued `@fourthplaces/machine` runner + Engine trait + 60fps StageTelemetry side-channel.
//!
//! Queueing events guarantees re-entrancy safety (no nested mutable borrows when AppKit/Web
//! callbacks dispatch events during an engine reaction or GPUI render turn).

use std::collections::VecDeque;

use crate::events::DotworkEvent;
use crate::reducer::reduce;
use crate::state::DotworkState;

/// Dedicated 60/120fps telemetry snapshot kept outside [`DotworkState`] so high-frequency
/// frame timings never force Inspector or Sidebar re-renders.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct StageTelemetry {
    pub fps: f32,
    pub frame_ms: f32,
    pub active_boards: usize,
    pub backend: &'static str,
}

/// Side-effecting engine subscribed to every state transition.
///
/// Engines never mutate [`DotworkState`] directly — they react to `(prev, next, event)` and
/// push follow-up past-tense facts onto `outbox`.
pub trait Engine {
    fn name(&self) -> &'static str;
    fn on_event(
        &mut self,
        prev: &DotworkState,
        next: &DotworkState,
        event: &DotworkEvent,
        outbox: &mut Vec<DotworkEvent>,
    );
}

/// Deterministic single-owner state machine holding [`DotworkState`] and registered [`Engine`]s.
pub struct Machine {
    state: DotworkState,
    engines: Vec<Box<dyn Engine>>,
    queue: VecDeque<DotworkEvent>,
    draining: bool,
    telemetry: StageTelemetry,
}

impl Machine {
    pub fn new(initial: DotworkState) -> Self {
        Self {
            state: initial,
            engines: Vec::new(),
            queue: VecDeque::new(),
            draining: false,
            telemetry: StageTelemetry {
                fps: 60.0,
                frame_ms: 16.6,
                active_boards: 0,
                backend: "GPUI",
            },
        }
    }

    pub fn register_engine(&mut self, engine: impl Engine + 'static) {
        self.engines.push(Box::new(engine));
    }

    pub fn state(&self) -> &DotworkState {
        &self.state
    }

    pub fn telemetry(&self) -> StageTelemetry {
        self.telemetry
    }

    pub fn publish_telemetry(&mut self, telemetry: StageTelemetry) {
        self.telemetry = telemetry;
    }

    /// Enqueue an event and drain all resulting state transitions + engine follow-up facts.
    pub fn dispatch(&mut self, event: DotworkEvent) {
        self.queue.push_back(event);
        if self.draining {
            return;
        }
        self.draining = true;
        let mut steps = 0usize;
        while let Some(ev) = self.queue.pop_front() {
            steps += 1;
            if steps > 256 {
                break;
            }
            let prev = self.state.clone();
            reduce(&mut self.state, &ev);
            let mut outbox = Vec::new();
            for engine in &mut self.engines {
                engine.on_event(&prev, &self.state, &ev, &mut outbox);
            }
            for follow_up in outbox {
                self.queue.push_back(follow_up);
            }
        }
        self.draining = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::events::*;
    use crate::state::*;
    use serde_json::json;

    #[test]
    fn embed_mode_never_enters_gallery() {
        let mut m = Machine::new(DotworkState::for_web_embed());
        assert_eq!(m.state().workspace.surface, SurfaceMode::Studio);
        m.dispatch(DotworkEvent::Workspace(WorkspaceEvent::SurfaceSwitched(
            SurfaceMode::Gallery,
        )));
        assert_eq!(m.state().workspace.surface, SurfaceMode::Studio);
    }

    #[test]
    fn desktop_opens_gallery_and_switches_to_studio_on_project_open() {
        let mut m = Machine::new(DotworkState::for_desktop_gallery());
        assert_eq!(m.state().workspace.surface, SurfaceMode::Gallery);
        m.dispatch(DotworkEvent::Workspace(
            WorkspaceEvent::GalleryProjectOpened {
                project_id: "currents".into(),
                title: "Currents".into(),
                engine: EngineKind::GpuSkin,
            },
        ));
        assert_eq!(m.state().workspace.surface, SurfaceMode::Studio);
        assert_eq!(m.state().workspace.project_title, "Currents");
    }

    #[test]
    fn board_add_dial_edit_and_undo_redo_roundtrip() {
        let mut m = Machine::new(DotworkState::for_web_embed());
        m.dispatch(DotworkEvent::Canvas(CanvasEvent::BoardAdded {
            title: "Canvas 1".into(),
            engine: EngineKind::GpuSkin,
            width: 720.0,
            height: 540.0,
        }));
        let bid = m.state().selection.selected_board.expect("selected");
        m.dispatch(DotworkEvent::Canvas(CanvasEvent::BoardDialChanged {
            board_id: bid,
            dial_id: "speed".into(),
            value: json!(0.85),
        }));
        assert_eq!(
            m.state().canvas.boards[0].overrides.get("speed"),
            Some(&json!(0.85))
        );

        m.dispatch(DotworkEvent::History(HistoryEvent::UndoRequested));
        assert!(m.state().canvas.boards[0].overrides.is_empty());

        m.dispatch(DotworkEvent::History(HistoryEvent::RedoRequested));
        assert_eq!(
            m.state().canvas.boards[0].overrides.get("speed"),
            Some(&json!(0.85))
        );
    }

    #[test]
    fn escape_unwinds_one_layer_per_press() {
        let mut m = Machine::new(DotworkState::for_web_embed());
        m.dispatch(DotworkEvent::Modals(ModalsEvent::NewCanvasOpened));
        m.dispatch(DotworkEvent::Selection(SelectionEvent::ColorDialToggled(
            Some("tint".into()),
        )));

        // First Escape closes color picker, NOT the modal.
        m.dispatch(DotworkEvent::Selection(SelectionEvent::EscapePressed));
        assert!(m.state().selection.open_color_dial.is_none());
        assert!(m.state().modals.new_canvas_open);

        // Second Escape closes the modal.
        m.dispatch(DotworkEvent::Selection(SelectionEvent::EscapePressed));
        assert!(!m.state().modals.new_canvas_open);
    }

    #[test]
    fn parses_real_currents_bundle_stations_and_dials() {
        let json = include_str!("../../../assets/currents.bundle.json");
        let look = crate::LookModel::from_bundle_json(json).expect("currents bundle");
        assert!(
            look.stations.len() >= 3,
            "expected >= 3 stations, got {}",
            look.stations.len()
        );
        assert!(
            look.visible_dials().len() >= 8,
            "expected >= 8 visible dials, got {}",
            look.visible_dials().len()
        );
    }
}
