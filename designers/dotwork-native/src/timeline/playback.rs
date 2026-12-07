//! What a timeline does: play, scrub, zoom and pan, and add, move, trim and remove clips. As
//! time moves, each animated dial's value goes straight to the engine.

use std::time::Instant;

use gpui::Context;
use serde_json::json;

use super::shelf::{BAR_PRESS, Grip, lane};
use super::{Clip, MIN_CLIP, NEW_CLIP_LENGTH, NEW_CLIP_TRAVEL, Timeline, round2};
use crate::model::{Dial, DialKind};
use crate::project::Project;
use crate::transition::Transition;

impl Project {
    /// Whether a clip's editor is open, which the floating playback bar makes way for.
    pub fn clip_editor_open(&self) -> bool {
        self.shelf && self.selected.is_some_and(|i| self.boards[i].timeline.open.is_some())
    }

    pub fn timeline_px(&self) -> f32 {
        if self.shelf && self.selected.is_some() { self.shelf_height } else { 0. }
    }

    pub fn toggle_timeline(&mut self, cx: &mut Context<Self>) {
        self.shelf = !self.shelf;
        cx.notify();
    }

    pub fn timeline_mut(&mut self) -> Option<&mut Timeline> {
        let i = self.selected?;
        Some(&mut self.boards[i].timeline)
    }

    /// Move playback on by the time since the last frame. Called every frame.
    pub fn tick_timeline(&mut self, window: &mut gpui::Window) {
        let Some(tl) = self.timeline_mut() else { return };
        if !tl.playing {
            tl.tick = None;
            return;
        }
        let now = Instant::now();
        let dt = tl.tick.map_or(0., |t| (now - t).as_secs_f64());
        tl.tick = Some(now);
        tl.time += dt;
        if tl.time >= tl.length {
            tl.time = tl.length;
            tl.playing = false;
        }
        self.apply_timeline();
        window.request_animation_frame();
    }

    /// Send every animated dial's value at the playhead to the engine.
    pub fn apply_timeline(&mut self) {
        let Some(i) = self.selected else { return };
        let board = &self.boards[i];
        let Some(stage) = board.stage.clone() else { return };
        let values = board.timeline.values(board.timeline.time);
        if values.is_empty() {
            return;
        }
        let mut stage = stage.borrow_mut();
        for (id, v) in values {
            stage.player.set_param(&id, json!(v)).ok();
        }
        stage.touch();
    }

    pub fn play_timeline(&mut self, cx: &mut Context<Self>) {
        let Some(tl) = self.timeline_mut() else { return };
        if tl.resume.is_some() {
            // Mid-scrub, play only decides what happens on letting go.
            tl.resume = Some(!tl.resume.unwrap_or(false));
        } else {
            if !tl.playing && tl.time >= tl.length {
                tl.time = 0.;
            }
            tl.playing = !tl.playing;
            tl.tick = None;
        }
        self.apply_timeline();
        cx.notify();
    }

    pub fn replay_timeline(&mut self, cx: &mut Context<Self>) {
        let Some(tl) = self.timeline_mut() else { return };
        tl.time = 0.;
        tl.start = 0.;
        tl.tick = None;
        match &mut tl.resume {
            Some(r) => *r = true,
            None => tl.playing = true,
        }
        self.apply_timeline();
        cx.notify();
    }

    /// Put the playhead at window x `x`, within the part in view.
    pub fn scrub_to(&mut self, x: f32, cx: &mut Context<Self>) {
        let Some(l) = lane() else { return };
        let Some(tl) = self.timeline_mut() else { return };
        // A lane squeezed to nothing still has a width to divide by.
        let w = f32::from(l.size.width).max(1.);
        let f = ((x - f32::from(l.origin.x)) / w).clamp(0., 1.) as f64;
        tl.time = (tl.start + f * tl.length / tl.zoom).clamp(0., tl.length);
        self.apply_timeline();
        cx.notify();
    }

    pub fn begin_scrub(&mut self, x: f32, reset_zoom: bool, cx: &mut Context<Self>) {
        let Some(tl) = self.timeline_mut() else { return };
        if tl.resume.is_none() {
            tl.resume = Some(tl.playing);
            tl.playing = false;
        }
        if reset_zoom {
            tl.zoom = 1.;
            tl.start = 0.;
        }
        self.scrub_to(x, cx);
    }

    /// The pointer let go anywhere: a scrub ends, and playback carries on if it was going.
    pub fn end_timeline_scrub(&mut self, cx: &mut Context<Self>) {
        let Some(tl) = self.timeline_mut() else { return };
        if let Some(resume) = tl.resume.take() {
            tl.playing = resume;
            tl.tick = None;
            cx.notify();
        }
    }

    pub fn zoom_timeline(&mut self, factor: f64, x: f32, cx: &mut Context<Self>) {
        let Some(l) = lane() else { return };
        let w = f32::from(l.size.width);
        let Some(tl) = self.timeline_mut() else { return };
        // The time under the pointer stays under it.
        let px_in = (x - f32::from(l.origin.x)).clamp(0., w) as f64;
        let anchor = tl.start + px_in / tl.pps(w);
        tl.zoom *= factor;
        tl.clamp_view(w);
        tl.start = anchor - px_in / tl.pps(w);
        tl.clamp_view(w);
        cx.notify();
    }

    pub fn pan_timeline(&mut self, dx: f32, cx: &mut Context<Self>) {
        let Some(l) = lane() else { return };
        let w = f32::from(l.size.width);
        let Some(tl) = self.timeline_mut() else { return };
        if tl.zoom <= 1. {
            return;
        }
        tl.start -= dx as f64 / tl.pps(w);
        tl.clamp_view(w);
        cx.notify();
    }

    /// Change the clip with id `clip` on the selected canvas. A clip that's gone is left alone.
    pub fn edit_clip(&mut self, clip: u64, f: impl FnOnce(&mut Clip, f64), cx: &mut Context<Self>) {
        let Some(tl) = self.timeline_mut() else { return };
        let length = tl.length;
        if let Some(c) = tl.clip_mut(clip) {
            f(c, length);
        }
        self.apply_timeline();
        cx.notify();
    }

    pub fn drag_bar(&mut self, x: f32, cx: &mut Context<Self>) {
        let Some(p) = BAR_PRESS.with_borrow(|p| *p) else { return };
        let dt = (x - p.x) as f64 / p.pps;
        self.edit_clip(
            p.clip,
            |c, length| match p.grip {
                Grip::Body => c.at = round2((p.at + dt).clamp(0., (length - c.length).max(0.))),
                Grip::End => c.length = round2((p.length + dt).clamp(MIN_CLIP, (length - c.at).max(MIN_CLIP))),
                Grip::Start => {
                    // The end stays put.
                    let end = p.at + p.length;
                    c.at = round2((p.at + dt).clamp(0., end - MIN_CLIP));
                    c.length = round2(end - c.at);
                }
            },
            cx,
        );
    }

    /// The value a dial shows now: set by hand, else the engine's.
    pub fn dial_value(&self, dial: &Dial) -> Option<f64> {
        let i = self.selected?;
        if let Some(v) = self.boards[i].overrides.get(&dial.id) {
            return v.as_f64();
        }
        let stage = self.stage()?;
        let mut stage = stage.borrow_mut();
        let plan = stage.player.frame();
        plan.pass(&dial.node).and_then(|p| p.value(&dial.param)).and_then(|v| v.as_f64())
    }

    /// A new clip for `dial` at the playhead: a second long, from its value a quarter of its
    /// range toward the far end.
    pub(crate) fn add_clip(&mut self, dial: &Dial, cx: &mut Context<Self>) {
        let DialKind::Number { min, max, .. } = dial.kind else { return };
        let v = self.dial_value(dial).unwrap_or(min);
        let span = (max - min) * NEW_CLIP_TRAVEL;
        let to = if v - min > max - v { v - span } else { v + span }.clamp(min, max);
        let Some(tl) = self.timeline_mut() else { return };
        let at = round2(tl.time.min(tl.length - NEW_CLIP_LENGTH).max(0.));
        let length = round2(NEW_CLIP_LENGTH.min(tl.length - at).max(MIN_CLIP));
        let id = tl.next_clip;
        tl.next_clip += 1;
        tl.clips.push(Clip { id, dial: dial.id.clone(), at, length, from: v, to, transition: Transition::default() });
        tl.open = Some(id);
        self.apply_timeline();
        cx.notify();
    }

    pub fn remove_clip(&mut self, clip: u64, cx: &mut Context<Self>) {
        let Some(i) = self.selected else { return };
        let board = &mut self.boards[i];
        let tl = &mut board.timeline;
        let Some(at) = tl.clips.iter().position(|c| c.id == clip) else { return };
        let dial = tl.clips.remove(at).dial;
        tl.open = None;
        // The engine keeps the last value the timeline sent. A dial no clip moves any more goes
        // back to what the canvas itself says: its hand-set value, or the station's.
        if !tl.animates(&dial) {
            if let Some(stage) = &board.stage {
                let mut stage = stage.borrow_mut();
                match board.overrides.get(&dial) {
                    Some(v) => drop(stage.player.set_param(&dial, v.clone())),
                    None => drop(stage.player.clear_param(&dial)),
                }
                stage.touch();
            }
        }
        self.apply_timeline();
        cx.notify();
    }

    pub fn set_open(&mut self, open: Option<u64>, cx: &mut Context<Self>) {
        if let Some(tl) = self.timeline_mut() {
            tl.open = open;
            cx.notify();
        }
    }
}
