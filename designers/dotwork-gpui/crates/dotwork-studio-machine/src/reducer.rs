//! Pure deterministic root reducer composed from domain-owned reducers.
//!
//! Order mirrors `libs/studio/src/app/reducer.ts`:
//! `selection -> workspace -> canvas -> stage -> session -> designer -> modals`.
//! Rust's borrow checker enforces that each domain reducer mutates ONLY its own slice.

use crate::events::*;
use crate::state::*;

const ZOOM_LADDER: &[f32] = &[0.25, 0.33, 0.5, 0.67, 0.75, 1.0, 1.25, 1.5, 2.0, 3.0, 4.0];
const MAX_UNDO_STEPS: usize = 64;

/// Pure root reducer: updates `state` in place for `event`. Zero I/O, zero UI dependencies.
pub fn reduce(state: &mut DotworkState, event: &DotworkEvent) {
    // 0. Handle Undo / Redo first.
    if let DotworkEvent::History(h) = event {
        reduce_history(state, h);
        return;
    }

    // Snapshot undoable canvas mutations before mutating slices.
    if let Some(label) = undo_label_for(event) {
        push_undo(state, label);
    }

    // 1. Selection (runs first so Escape unwinds strictly one layer at a time).
    let escape_consumed = reduce_selection(&mut state.selection, &state.canvas, event);

    // 2. Workspace.
    reduce_workspace(&mut state.workspace, event);

    // 3. Canvas.
    let added_or_removed_selection = reduce_canvas(&mut state.canvas, &state.selection, event);
    if let Some(next_sel) = added_or_removed_selection {
        state.selection.selected_board = next_sel;
        state.selection.open_color_dial = None;
    }

    // 4. Stage.
    reduce_stage(&mut state.stage, event);

    // 5. Session.
    reduce_session(&mut state.session, event);

    // 6. Designer (mutates DesignerState + appends Assist replies onto the target board).
    reduce_designer(&mut state.designer, &mut state.canvas, event);

    // 7. Modals.
    reduce_modals(&mut state.modals, escape_consumed, event);
}

fn undo_label_for(event: &DotworkEvent) -> Option<&'static str> {
    match event {
        DotworkEvent::Canvas(CanvasEvent::BoardAdded { .. }) => Some("Add Canvas"),
        DotworkEvent::Canvas(CanvasEvent::BoardDuplicated(_)) => Some("Duplicate Canvas"),
        DotworkEvent::Canvas(CanvasEvent::BoardDeleted(_)) => Some("Delete Canvas"),
        DotworkEvent::Canvas(CanvasEvent::BoardStationSelected { .. }) => Some("Change Station"),
        DotworkEvent::Canvas(CanvasEvent::BoardDialChanged { .. }) => Some("Change Dial"),
        DotworkEvent::Canvas(CanvasEvent::BoardDialReset { .. }) => Some("Reset Dial"),
        DotworkEvent::Designer(DesignerEvent::StagedLookApplied { .. }) => Some("Apply Assist Look"),
        _ => None,
    }
}

fn push_undo(state: &mut DotworkState, label: &str) {
    state.undo_stack.push(UndoSnapshot {
        label: label.to_string(),
        canvas: state.canvas.clone(),
        selection: state.selection.clone(),
    });
    if state.undo_stack.len() > MAX_UNDO_STEPS {
        state.undo_stack.remove(0);
    }
    state.redo_stack.clear();
}

fn reduce_history(state: &mut DotworkState, event: &HistoryEvent) {
    match event {
        HistoryEvent::UndoRequested => {
            if let Some(prev) = state.undo_stack.pop() {
                state.redo_stack.push(UndoSnapshot {
                    label: prev.label,
                    canvas: state.canvas.clone(),
                    selection: state.selection.clone(),
                });
                state.canvas = prev.canvas;
                state.selection = prev.selection;
            }
        }
        HistoryEvent::RedoRequested => {
            if let Some(next) = state.redo_stack.pop() {
                state.undo_stack.push(UndoSnapshot {
                    label: next.label,
                    canvas: state.canvas.clone(),
                    selection: state.selection.clone(),
                });
                state.canvas = next.canvas;
                state.selection = next.selection;
            }
        }
    }
}

fn reduce_selection(
    selection: &mut SelectionState,
    _canvas: &CanvasState,
    event: &DotworkEvent,
) -> bool {
    match event {
        DotworkEvent::Selection(SelectionEvent::BoardSelected(id)) => {
            if selection.selected_board != *id {
                selection.selected_board = *id;
                selection.selected_node_id = None;
                selection.open_color_dial = None;
            }
            false
        }
        DotworkEvent::Selection(SelectionEvent::BoardHovered(id)) => {
            selection.hovered_board = *id;
            false
        }
        DotworkEvent::Selection(SelectionEvent::NodeSelected(node)) => {
            selection.selected_node_id = node.clone();
            false
        }
        DotworkEvent::Selection(SelectionEvent::InteractionModeChanged(mode)) => {
            selection.interaction_mode = *mode;
            false
        }
        DotworkEvent::Selection(SelectionEvent::ColorDialToggled(dial)) => {
            if selection.open_color_dial == *dial {
                selection.open_color_dial = None;
            } else {
                selection.open_color_dial = dial.clone();
            }
            false
        }
        DotworkEvent::Selection(SelectionEvent::EscapePressed) => {
            if selection.open_color_dial.is_some() {
                selection.open_color_dial = None;
                return true;
            }
            if selection.selected_node_id.is_some() {
                selection.selected_node_id = None;
                return true;
            }
            if selection.interaction_mode == InteractionMode::Interact {
                selection.interaction_mode = InteractionMode::Design;
                return true;
            }
            false
        }
        _ => false,
    }
}

fn reduce_workspace(workspace: &mut WorkspaceState, event: &DotworkEvent) {
    let DotworkEvent::Workspace(ev) = event else {
        return;
    };
    match ev {
        WorkspaceEvent::SurfaceSwitched(mode) => {
            // Embeddable web shell never enters Gallery mode.
            if workspace.embed_mode && *mode == SurfaceMode::Gallery {
                workspace.surface = SurfaceMode::Studio;
            } else {
                workspace.surface = *mode;
            }
        }
        WorkspaceEvent::GalleryProjectOpened { title, .. } => {
            workspace.project_title = title.clone();
            workspace.surface = SurfaceMode::Studio;
        }
        WorkspaceEvent::GalleryFilterChanged(filter) => {
            workspace.gallery_filter = filter.clone();
        }
        WorkspaceEvent::ThemeLightToggled => {
            workspace.light_theme = !workspace.light_theme;
        }
        WorkspaceEvent::CompactToggled => {
            workspace.compact = !workspace.compact;
        }
        WorkspaceEvent::SidebarToggled => {
            workspace.sidebar_open = !workspace.sidebar_open;
        }
        WorkspaceEvent::InspectorToggled => {
            workspace.inspector_open = !workspace.inspector_open;
        }
        WorkspaceEvent::InspectorTabSelected(tab) => {
            workspace.inspector_tab = *tab;
            workspace.inspector_open = true;
        }
        WorkspaceEvent::InspectorWidthChanged(w) => {
            workspace.inspector_width = w.clamp(260.0, 420.0);
        }
        WorkspaceEvent::TimelineToggled => {
            workspace.timeline_open = !workspace.timeline_open;
        }
        WorkspaceEvent::ProjectRenamed(title) => {
            workspace.project_title = title.clone();
        }
    }
}

fn reduce_canvas(
    canvas: &mut CanvasState,
    selection: &SelectionState,
    event: &DotworkEvent,
) -> Option<Option<u64>> {
    let DotworkEvent::Canvas(ev) = event else {
        return None;
    };
    match ev {
        CanvasEvent::BoardAdded {
            title,
            engine,
            width,
            height,
        } => {
            let id = canvas.next_board_id;
            canvas.next_board_id += 1;
            let world_x = canvas
                .boards
                .last()
                .map_or(0.0, |b| b.world_x + b.width + 64.0);
            canvas.boards.push(Artboard {
                id,
                title: title.clone(),
                engine: *engine,
                width: *width,
                height: *height,
                world_x,
                world_y: 0.0,
                bundle_json: None,
                look: None,
                active_station: 0,
                overrides: Default::default(),
                states: Default::default(),
                drivers: Default::default(),
                calm: false,
                timeline: TimelineState::new(),
                assist_messages: Vec::new(),
                staged_looks: Vec::new(),
                preview_url: None,
                native_rects: Vec::new(),
                load_error: None,
            });
            return Some(Some(id));
        }
        CanvasEvent::BoardDuplicated(source_id) => {
            let Some(orig) = canvas.boards.iter().find(|b| b.id == *source_id).cloned() else {
                return None;
            };
            let id = canvas.next_board_id;
            canvas.next_board_id += 1;
            let world_x = canvas
                .boards
                .iter()
                .map(|b| b.world_x + b.width)
                .fold(0.0_f32, f32::max)
                + 64.0;
            let mut copy = orig;
            copy.id = id;
            copy.title = format!("{} Copy", copy.title);
            copy.world_x = world_x;
            canvas.boards.push(copy);
            return Some(Some(id));
        }
        CanvasEvent::BoardDeleted(board_id) => {
            let Some(idx) = canvas.boards.iter().position(|b| b.id == *board_id) else {
                return None;
            };
            canvas.boards.remove(idx);
            if selection.selected_board == Some(*board_id) {
                let next = canvas
                    .boards
                    .get(idx)
                    .or_else(|| canvas.boards.last())
                    .map(|b| b.id);
                return Some(next);
            }
        }
        CanvasEvent::BoardRenamed { board_id, title } => {
            if let Some(b) = canvas.boards.iter_mut().find(|b| b.id == *board_id) {
                b.title = title.clone();
            }
        }
        CanvasEvent::BoardLookLoaded {
            board_id,
            bundle_json,
            look,
        } => {
            if let Some(b) = canvas.boards.iter_mut().find(|b| b.id == *board_id) {
                b.bundle_json = Some(bundle_json.clone());
                b.look = Some(look.clone());
                b.active_station = 0;
                b.overrides.clear();
                b.load_error = None;
                b.timeline = TimelineState::new();
            }
        }
        CanvasEvent::BoardLoadFailed { board_id, error } => {
            if let Some(b) = canvas.boards.iter_mut().find(|b| b.id == *board_id) {
                b.load_error = Some(error.clone());
            }
        }
        CanvasEvent::BoardStationSelected {
            board_id,
            station_index,
        } => {
            if let Some(b) = canvas.boards.iter_mut().find(|b| b.id == *board_id) {
                let count = b.look.as_ref().map_or(0, |l| l.stations.len());
                if *station_index < count {
                    b.active_station = *station_index;
                    b.overrides.clear();
                }
            }
        }
        CanvasEvent::BoardDialChanged {
            board_id,
            dial_id,
            value,
        } => {
            if let Some(b) = canvas.boards.iter_mut().find(|b| b.id == *board_id) {
                b.overrides.insert(dial_id.clone(), value.clone());
            }
        }
        CanvasEvent::BoardDialReset { board_id, dial_id } => {
            if let Some(b) = canvas.boards.iter_mut().find(|b| b.id == *board_id) {
                b.overrides.remove(dial_id);
            }
        }
        CanvasEvent::BoardStateLayerChanged {
            board_id,
            layer_id,
            state_id,
        } => {
            if let Some(b) = canvas.boards.iter_mut().find(|b| b.id == *board_id) {
                b.states.insert(layer_id.clone(), state_id.clone());
            }
        }
        CanvasEvent::BoardDriverChanged {
            board_id,
            driver_id,
            value,
        } => {
            if let Some(b) = canvas.boards.iter_mut().find(|b| b.id == *board_id) {
                b.drivers.insert(driver_id.clone(), *value);
            }
        }
        CanvasEvent::BoardCalmToggled { board_id, calm } => {
            if let Some(b) = canvas.boards.iter_mut().find(|b| b.id == *board_id) {
                b.calm = *calm;
            }
        }
        CanvasEvent::BoardNativeRectsUpdated { board_id, rects } => {
            if let Some(b) = canvas.boards.iter_mut().find(|b| b.id == *board_id) {
                b.native_rects = rects.clone();
            }
        }
        CanvasEvent::TimelineClipAdded {
            board_id,
            dial_id,
            from,
            to,
        } => {
            if let Some(b) = canvas.boards.iter_mut().find(|b| b.id == *board_id) {
                let cid = b.timeline.next_clip_id;
                b.timeline.next_clip_id += 1;
                b.timeline.clips.push(TimelineClip {
                    id: cid,
                    dial_id: dial_id.clone(),
                    start_secs: (b.timeline.playhead_secs).clamp(0.0, 4.0),
                    duration_secs: 2.0,
                    from: *from,
                    to: *to,
                });
                b.timeline.selected_clip = Some(cid);
            }
        }
        CanvasEvent::TimelineClipRemoved { board_id, clip_id } => {
            if let Some(b) = canvas.boards.iter_mut().find(|b| b.id == *board_id) {
                b.timeline.clips.retain(|c| c.id != *clip_id);
                if b.timeline.selected_clip == Some(*clip_id) {
                    b.timeline.selected_clip = None;
                }
            }
        }
        CanvasEvent::TimelinePlayheadScrubbed { board_id, secs } => {
            if let Some(b) = canvas.boards.iter_mut().find(|b| b.id == *board_id) {
                b.timeline.playhead_secs = secs.clamp(0.0, b.timeline.total_secs);
            }
        }
        CanvasEvent::Panned { dx, dy } => {
            canvas.fit_mode = false;
            canvas.pan_x += *dx;
            canvas.pan_y += *dy;
        }
        CanvasEvent::Zoomed { zoom } => {
            canvas.fit_mode = false;
            canvas.zoom = zoom.clamp(0.2, 4.0);
        }
        CanvasEvent::ZoomStepped { in_dir } => {
            canvas.fit_mode = false;
            canvas.zoom = step_zoom(canvas.zoom, *in_dir);
        }
        CanvasEvent::FitRequested => {
            canvas.fit_mode = true;
            canvas.pan_x = 0.0;
            canvas.pan_y = 0.0;
            canvas.zoom = 1.0;
        }
    }
    None
}

fn step_zoom(current: f32, zoom_in: bool) -> f32 {
    if zoom_in {
        ZOOM_LADDER
            .iter()
            .copied()
            .find(|&z| z > current + 0.01)
            .unwrap_or(*ZOOM_LADDER.last().unwrap())
    } else {
        ZOOM_LADDER
            .iter()
            .rev()
            .copied()
            .find(|&z| z < current - 0.01)
            .unwrap_or(ZOOM_LADDER[0])
    }
}

fn reduce_stage(stage: &mut StageState, event: &DotworkEvent) {
    let DotworkEvent::Stage(ev) = event else {
        return;
    };
    match ev {
        StageEvent::PlayPauseToggled => stage.playing = !stage.playing,
        StageEvent::PlayingSet(p) => stage.playing = *p,
        StageEvent::FpsCapCycled => stage.fps_cap = stage.fps_cap.next(),
        StageEvent::FpsCapSet(c) => stage.fps_cap = *c,
        StageEvent::CurveKindSet(k) => stage.transition.kind = *k,
        StageEvent::TransitionDurationSet(d) => stage.transition.duration_secs = d.clamp(0.05, 5.0),
        StageEvent::TransitionBounceSet(b) => stage.transition.bounce = b.clamp(0.0, 0.95),
        StageEvent::ClockAdvanced(dt) => {
            if stage.playing {
                stage.elapsed_secs += *dt;
            }
        }
        StageEvent::CueFired { .. } => {}
    }
}

fn reduce_session(session: &mut SessionSliceState, event: &DotworkEvent) {
    let DotworkEvent::Session(ev) = event else {
        return;
    };
    match ev {
        SessionEvent::ServerConfigured { url, room_id } => {
            session.server_url = Some(url.clone());
            session.room_id = room_id.clone();
            session.last_status = format!("Connecting to {url}…");
        }
        SessionEvent::Connected {
            peer_count,
            sync_rev,
        } => {
            session.connected = true;
            session.peer_count = *peer_count;
            session.sync_rev = *sync_rev;
            session.last_status = "Live synced with dotwork-server".into();
        }
        SessionEvent::Disconnected(reason) => {
            session.connected = false;
            session.last_status = reason.clone();
        }
        SessionEvent::RemoteSyncApplied { sync_rev, summary } => {
            session.sync_rev = *sync_rev;
            session.last_status = summary.clone();
        }
    }
}

fn reduce_designer(designer: &mut DesignerState, canvas: &mut CanvasState, event: &DotworkEvent) {
    let DotworkEvent::Designer(ev) = event else {
        return;
    };
    match ev {
        DesignerEvent::PromptSubmitted { board_id, prompt } => {
            designer.busy = true;
            designer.prompt_draft.clear();
            if let Some(b) = canvas.boards.iter_mut().find(|b| b.id == *board_id) {
                b.assist_messages.push(AssistMessage {
                    role: "user".into(),
                    text: prompt.clone(),
                });
            }
        }
        DesignerEvent::ResponseReceived {
            board_id,
            reply,
            staged_label,
            staged_overrides,
        } => {
            designer.busy = false;
            if let Some(b) = canvas.boards.iter_mut().find(|b| b.id == *board_id) {
                b.assist_messages.push(AssistMessage {
                    role: "assistant".into(),
                    text: reply.clone(),
                });
                if let (Some(label), Some(overrides)) = (staged_label, staged_overrides) {
                    designer.next_staged_id += 1;
                    b.staged_looks.push(StagedLook {
                        id: designer.next_staged_id,
                        label: label.clone(),
                        summary: reply.clone(),
                        overrides: overrides.clone(),
                    });
                }
            }
        }
        DesignerEvent::StagedLookApplied {
            board_id,
            staged_id,
        } => {
            if let Some(b) = canvas.boards.iter_mut().find(|b| b.id == *board_id) {
                if let Some(idx) = b.staged_looks.iter().position(|s| s.id == *staged_id) {
                    let staged = b.staged_looks.remove(idx);
                    for (k, v) in staged.overrides {
                        b.overrides.insert(k, v);
                    }
                }
            }
        }
        DesignerEvent::StagedLookDismissed {
            board_id,
            staged_id,
        } => {
            if let Some(b) = canvas.boards.iter_mut().find(|b| b.id == *board_id) {
                b.staged_looks.retain(|s| s.id != *staged_id);
            }
        }
    }
}

fn reduce_modals(modals: &mut ModalsState, escape_consumed: bool, event: &DotworkEvent) {
    match event {
        DotworkEvent::Modals(ModalsEvent::NewCanvasOpened) => modals.new_canvas_open = true,
        DotworkEvent::Modals(ModalsEvent::NewCanvasClosed) => modals.new_canvas_open = false,
        DotworkEvent::Modals(ModalsEvent::NewCanvasPresetSelected(idx)) => {
            modals.new_canvas_preset = *idx;
        }
        DotworkEvent::Modals(ModalsEvent::SettingsToggled) => {
            modals.settings_open = !modals.settings_open;
        }
        DotworkEvent::Selection(SelectionEvent::EscapePressed) if !escape_consumed => {
            if modals.new_canvas_open {
                modals.new_canvas_open = false;
            } else if modals.settings_open {
                modals.settings_open = false;
            }
        }
        _ => {}
    }
}
