//! Changes to what a canvas shows: its station, its dials, its states and inputs. Each names
//! the canvas it's for, so it lands there whatever is selected by the time it runs, and the
//! ones a person makes by hand are undo steps.

use dotwork_player_ffi::SceneTransitionRequest;
use gpui::Context;
use serde_json::Value;

use crate::project::Project;
use crate::undo;

/// How the engine blends two stations: "auto" lets each look pick its own way.
pub const SCENE_MODE: &str = "auto";

impl Project {
    /// Move the selected canvas to `station`.
    pub fn go_to(&mut self, station: usize, cx: &mut Context<Self>) {
        if let Some(i) = self.selected {
            self.set_station(i, station, cx);
        }
    }

    /// Move canvas `i` to `station` with the project's transition, as one undo step. A station
    /// its look doesn't have is ignored.
    pub fn set_station(&mut self, i: usize, station: usize, cx: &mut Context<Self>) {
        let board = &self.boards[i];
        let Some(scene) = board.look.stations.get(station).map(|s| s.id.clone()) else { return };
        let (id, before) = (board.id, board.station);
        if station != before {
            self.record("Change Station", undo::Op::Station { board: id, station: before });
        }
        let request = SceneTransitionRequest {
            duration_secs: self.transition.duration,
            curve: self.transition.curve(),
            mode: SCENE_MODE.into(),
        };
        let board = &mut self.boards[i];
        board.station = station;
        if let Some(stage) = &board.stage {
            let mut stage = stage.borrow_mut();
            if let Err(e) = stage.player.go_to_scene(&scene, Some(&request)) {
                eprintln!("station: {e}");
            }
            stage.touch();
        }
        self.sync_sidebar();
        cx.notify();
    }

    /// Set one dial by hand on the canvas with id `board`, wherever the selection is by now: a
    /// value typed for one canvas lands on that canvas.
    pub fn set_param(&mut self, board: u64, id: &str, value: Value, cx: &mut Context<Self>) {
        let Some(i) = self.index_of(board) else { return };
        let name = format!("Change {}", self.boards[i].look.dial(id).map_or(id, |d| d.label.as_str()));
        self.set_dials(i, &name, vec![(id.to_owned(), Some(value))], cx);
    }

    /// Run an undo step; each arm records its own way back, which AppKit files as Redo.
    pub fn apply(&mut self, name: &str, op: undo::Op, cx: &mut Context<Self>) {
        match op {
            undo::Op::Remove(id) => {
                let Some(i) = self.index_of(id) else { return };
                let board = self.remove_board(i, cx);
                self.record(name, undo::Op::Restore(Box::new(board), i));
            }
            undo::Op::Restore(board, i) => {
                let (id, i) = (board.id, i.min(self.boards.len()));
                // Indexes shift under the selection, so it's found again by id.
                let keep = self.board().map(|b| b.id);
                self.boards.insert(i, *board);
                self.selected = keep.and_then(|id| self.index_of(id));
                self.select(Some(i), cx);
                self.sync_sidebar();
                cx.notify();
                self.record(name, undo::Op::Remove(id));
            }
            undo::Op::Station { board, station } => {
                let Some(i) = self.index_of(board) else { return };
                self.select(Some(i), cx);
                self.set_station(i, station, cx);
            }
            undo::Op::Rename { board, title } => {
                let Some(i) = self.index_of(board) else { return };
                self.rename(i, title, cx);
            }
            undo::Op::Dials { board, values } => {
                let Some(i) = self.index_of(board) else { return };
                self.select(Some(i), cx);
                self.set_dials(i, name, values, cx);
            }
        }
    }

    /// Set several dials on canvas `i` as one undo step; `None` hands a dial back to the station.
    pub fn set_dials(&mut self, i: usize, name: &str, values: Vec<(String, Option<Value>)>, cx: &mut Context<Self>) {
        let board = &mut self.boards[i];
        let Some(stage) = board.stage.clone() else { return };
        let before = values.iter().map(|(id, _)| (id.clone(), board.overrides.get(id).cloned())).collect();
        let mut stage = stage.borrow_mut();
        for (id, v) in values {
            match v {
                Some(v) => {
                    stage.player.set_param(&id, v.clone()).ok();
                    board.overrides.insert(id, v);
                }
                None => {
                    stage.player.clear_param(&id).ok();
                    board.overrides.remove(&id);
                }
            }
        }
        stage.touch();
        drop(stage);
        let id = board.id;
        if let Some(u) = &mut self.undo {
            u.record_dials(name, id, before);
        }
        cx.notify();
    }

    /// Put state layer `layer` of the canvas with id `board` in its state number `state`.
    pub fn set_state(&mut self, board: u64, layer: usize, state: usize, cx: &mut Context<Self>) {
        let Some(b) = self.index_of(board).map(|i| &mut self.boards[i]) else { return };
        let (Some(slot), Some(l)) = (b.states.get_mut(layer), b.look.layers.get(layer)) else { return };
        let Some((state_id, _)) = l.states.get(state) else { return };
        *slot = state;
        if let Some(stage) = &b.stage {
            let mut stage = stage.borrow_mut();
            if let Err(e) = stage.player.set_states(&[(l.id.as_str(), state_id.as_str())]) {
                eprintln!("{}: {e}", l.id);
            }
            stage.touch();
        }
        cx.notify();
    }

    /// Hold driver number `driver` of the canvas with id `board` at `v`.
    pub fn set_driver(&mut self, board: u64, driver: usize, v: f64, cx: &mut Context<Self>) {
        let Some(b) = self.index_of(board).map(|i| &mut self.boards[i]) else { return };
        let (Some(slot), Some(d)) = (b.drivers.get_mut(driver), b.look.drivers.get(driver)) else { return };
        *slot = v;
        if let Some(stage) = &b.stage {
            let mut stage = stage.borrow_mut();
            if let Err(e) = stage.player.set_driver(&d.id, v) {
                eprintln!("{}: {e}", d.id);
            }
            stage.touch();
        }
        cx.notify();
    }

    /// Fire cue `cue` on the canvas with id `board`.
    pub fn fire_cue(&mut self, board: u64, cue: &str) {
        let Some(stage) = self.index_of(board).and_then(|i| self.boards[i].stage.clone()) else { return };
        let mut stage = stage.borrow_mut();
        if let Err(e) = stage.player.fire_cue(cue) {
            eprintln!("{cue}: {e}");
        }
        stage.touch();
    }

    /// Turn the canvas with id `board`'s Reduce Motion on or off.
    pub fn set_calm(&mut self, board: u64, on: bool, cx: &mut Context<Self>) {
        let Some(b) = self.index_of(board).map(|i| &mut self.boards[i]) else { return };
        b.calm = on;
        if let Some(stage) = &b.stage {
            let mut stage = stage.borrow_mut();
            stage.player.set_calm(on);
            stage.touch();
        }
        cx.notify();
    }
}
