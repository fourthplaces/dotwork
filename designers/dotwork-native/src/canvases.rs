//! Canvases coming and going: making one, copying one, loading a project onto one, deleting
//! one, and which one is selected. Every change here that someone made by hand is an undo step.

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::Path;
use std::rc::Rc;

use gpui::Context;
use serde_json::Value;

use crate::model::Look;
use crate::plane::Board;
use crate::playbar::CAPS;
use crate::project::Project;
use crate::stage::Stage;
use crate::{inspector, recent, undo};

/// Frames a new canvas can take: menu title, sidebar symbol, size in points.
pub const FRAMES: &[(&str, &str, f32, f32)] = &[
    ("Landscape 16:9", "rectangle", 960., 540.),
    ("Portrait 9:16", "rectangle.portrait", 304., 540.),
    ("Square 1:1", "square", 540., 540.),
    ("Portrait 4:5", "rectangle.portrait", 432., 540.),
];

/// Space between canvases placed side by side.
pub const GAP: f32 = 60.;

impl Project {
    /// Put a new canvas of `frame` to the right of the others and select it.
    pub fn add_canvas(&mut self, w: f32, h: f32, cx: &mut Context<Self>) {
        let symbol = if w > h {
            "rectangle"
        } else if h > w {
            "rectangle.portrait"
        } else {
            "square"
        };
        self.place(symbol, w, h, None, cx);
    }

    pub fn duplicate_canvas(&mut self, cx: &mut Context<Self>) {
        let Some(i) = self.selected else { return };
        let (symbol, w, h) = (self.boards[i].symbol, self.boards[i].world[2], self.boards[i].world[3]);
        self.place(symbol, w, h, Some(i), cx);
    }

    /// Make a canvas: empty, or with `copy`, running that canvas's project from its station and
    /// hand-set dials.
    pub fn place(&mut self, symbol: &'static str, w: f32, h: f32, copy: Option<usize>, cx: &mut Context<Self>) {
        // A copy takes the station and only the dials someone changed by hand; the rest keep
        // following the station, as they do on the original.
        let source = copy.and_then(|src| {
            let b = &self.boards[src];
            Some((b.bundle.clone()?, b.station, b.overrides.clone()))
        });
        let x = self.boards.iter().map(|b| b.world[0] + b.world[2] + GAP).fold(0., f32::max);
        // Canvases share a bottom edge, like slides on a light table.
        let y = self.boards.first().map_or(0., |b| b.world[1] + b.world[3]) - h;
        let id = self.next_id;
        self.next_id += 1;
        self.boards.push(Board {
            id,
            title: format!("Canvas {}", id + 1),
            symbol,
            stage: None,
            look: Rc::new(Look::default()),
            bundle: None,
            problem: None,
            world: [x, y, w, h],
            station: 0,
            states: Vec::new(),
            calm: false,
            drivers: Vec::new(),
            overrides: Default::default(),
            assist: Default::default(),
            timeline: Default::default(),
        });
        if let Some((bundle, station, overrides)) = source {
            let last = self.boards.len() - 1;
            if let Err(e) = self.load_into(last, bundle, station, overrides) {
                self.boards[last].problem = Some(e);
            }
        }
        self.record(if copy.is_some() { "Duplicate Canvas" } else { "Add Canvas" }, undo::Op::Remove(id));
        self.select(Some(self.boards.len() - 1), cx);
        // Show the new canvas: refit while the view hasn't been moved by hand, else refit too,
        // since a canvas placed off-screen would look like nothing happened.
        self.fit_mode = true;
        self.sync_sidebar();
        cx.notify();
    }

    /// File ▸ Open: ask for a project, then open it.
    pub fn open_dialog(&mut self, cx: &mut Context<Self>) {
        let paths = cx.prompt_for_paths(gpui::PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Open".into()),
        });
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(paths))) = paths.await else { return };
            let Some(path) = paths.into_iter().next() else { return };
            this.update(cx, |p, cx| p.open_path(&path, cx)).ok();
        })
        .detach();
    }

    /// Open a project into the selected canvas if it's empty, else into a new one, so opening
    /// never replaces what a canvas already runs.
    pub fn open_path(&mut self, path: &Path, cx: &mut Context<Self>) {
        let target = match self.selected {
            Some(i) if self.boards[i].stage.is_none() => self.boards[i].id,
            _ => {
                let (_, _, w, h) = FRAMES[0];
                self.add_canvas(w, h, cx);
                self.boards[self.boards.len() - 1].id
            }
        };
        self.load_project_file(target, path, cx);
    }

    /// Ask for a project bundle and load it onto the canvas with id `board`.
    pub fn choose_project(&mut self, board: u64, cx: &mut Context<Self>) {
        let paths = cx.prompt_for_paths(gpui::PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Load".into()),
        });
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(paths))) = paths.await else { return };
            let Some(path) = paths.into_iter().next() else { return };
            this.update(cx, |p, cx| p.load_project_file(board, &path, cx)).ok();
        })
        .detach();
    }

    pub fn load_project_file(&mut self, board: u64, path: &Path, cx: &mut Context<Self>) {
        let Some(i) = self.index_of(board) else { return };
        let loaded = std::fs::read_to_string(path)
            .map_err(|e| e.to_string())
            .and_then(|json| self.load_into(i, json.into(), 0, Default::default()));
        match loaded {
            Ok(()) => {
                recent::add(path);
                // The canvas runs another look now. Undo steps for the old look's dials and
                // stations would land on the wrong things, and so would a value half typed.
                if let Some(undo) = &mut self.undo {
                    undo.forget(board);
                }
                cx.defer(inspector::discard_typing);
            }
            Err(e) => {
                let name = path.file_name().map_or_else(String::new, |n| n.to_string_lossy().into_owned());
                eprintln!("{}: {e}", path.display());
                self.boards[i].problem = Some(format!("Couldn't load “{name}”. {e}"));
            }
        }
        if self.selected.is_none() {
            self.select(Some(i), cx);
        }
        self.sync_sidebar();
        cx.notify();
    }

    /// Run a Dotwork project's bundle on canvas `i`, starting at `station` with `overrides` set.
    pub fn load_into(&mut self, i: usize, json: Rc<str>, station: usize, overrides: HashMap<String, Value>) -> Result<(), String> {
        let value: Value = serde_json::from_str(&json).map_err(|_| "It isn't a Dotwork project bundle.".to_owned())?;
        let look = Rc::new(Look::read(&value));
        let mut stage = Stage::load(&json)?;
        stage.set_cap(CAPS[self.cap].1);
        // A canvas starts out following the system's Reduce Motion; its own switch can differ.
        let calm = objc2_app_kit::NSWorkspace::sharedWorkspace().accessibilityDisplayShouldReduceMotion();
        if calm {
            stage.player.set_calm(true);
        }
        if !self.playing {
            stage.player.pause();
        }
        for (id, v) in &overrides {
            stage.player.set_param(id, v.clone()).ok();
        }
        // A station the look doesn't have (a copy can't bring one, but a bundle can change) is its first.
        let station = if station < look.stations.len() { station } else { 0 };
        if let Some(st) = look.stations.get(station) {
            if let Err(e) = stage.player.go_to_scene(&st.id, None) {
                eprintln!("station: {e}");
            }
        }
        let b = &mut self.boards[i];
        b.states = look.layers.iter().map(|l| l.initial).collect();
        b.drivers = look.drivers.iter().map(|d| d.min).collect();
        (b.station, b.overrides, b.calm) = (station, overrides, calm);
        (b.stage, b.look, b.bundle, b.problem) = (Some(Rc::new(RefCell::new(stage))), look, Some(json), None);
        // Clips and staged looks name the old look's dials, so they go with it.
        (b.timeline, b.assist) = Default::default();
        Ok(())
    }

    pub fn delete_canvas(&mut self, cx: &mut Context<Self>) {
        let Some(i) = self.selected else { return };
        let board = self.remove_board(i, cx);
        self.record("Delete Canvas", undo::Op::Restore(Box::new(board), i));
    }

    /// Take the canvas at `i` off the plane, keeping the selection where it can stay.
    pub fn remove_board(&mut self, i: usize, cx: &mut Context<Self>) -> Board {
        // Indexes shift under the selection, so it's found again by id.
        let keep = self.board().map(|b| b.id);
        if self.selected == Some(i) {
            self.leave_selection(cx);
        }
        let board = self.boards.remove(i);
        self.selected = keep.filter(|&id| id != board.id).and_then(|id| self.index_of(id));
        if self.selected.is_none() && !self.boards.is_empty() {
            // The deleted canvas was the selected one: its neighbour takes over.
            self.select(Some(i.min(self.boards.len() - 1)), cx);
        }
        self.sync_sidebar();
        cx.notify();
        board
    }

    pub fn rename(&mut self, i: usize, title: String, cx: &mut Context<Self>) {
        let old = std::mem::replace(&mut self.boards[i].title, title);
        let board = self.boards[i].id;
        self.record("Rename Canvas", undo::Op::Rename { board, title: old });
        self.sync_sidebar();
        cx.notify();
    }

    /// Make another artboard the one the inspector edits.
    pub fn select(&mut self, index: Option<usize>, cx: &mut Context<Self>) {
        if index == self.selected || index.is_some_and(|i| i >= self.boards.len()) {
            return;
        }
        self.leave_selection(cx);
        self.selected = index;
        // Picking a canvas anywhere but its station rows highlights the canvas row.
        self.station_row = false;
        self.sync_sidebar();
        cx.notify();
    }

    /// Deselect, settling what only makes sense while a canvas is selected: a look being tried
    /// goes away, its timeline stops where it is, and a value being typed is applied.
    pub fn leave_selection(&mut self, cx: &mut Context<Self>) {
        if let Some(old) = self.selected.take() {
            self.end_preview(old);
            self.boards[old].timeline.leave();
        }
        // Applying typed text updates this project, so it waits until this update is over.
        cx.defer(inspector::end_typing);
    }
}
