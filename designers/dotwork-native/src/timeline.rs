//! The timeline: a shelf along the bottom of the canvas area where dials move over time.
//!
//! Each row is a clip, after DialKit's: one dial going from one value to another, starting at
//! a time, over a length, with one curve. Drag a clip to move it, drag its ends to trim it,
//! click it to edit its curve and values. Press the ruler or an empty lane to scrub, which
//! pauses playback until you let go. Cmd-scroll or pinch zooms on the pointer; scrolling
//! sideways pans once zoomed.
//!
//! The timeline sends its values straight to the engine as time moves. They aren't hand
//! changes, so they leave no undo steps and no overrides behind.

use gpui::{
    prelude::FluentBuilder, AnyElement, App, AppContext, Bounds, Context, InteractiveElement, IntoElement, ParentElement, Pixels, Point,
    StatefulInteractiveElement, Styled, div, point, px, size,
};
use native_gpui::tokens::{SystemColor, system_color};
use native_gpui::{ButtonBezel, ControlSize, MenuEntry, native_button, native_label, native_popup};
use serde_json::json;
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::time::Instant;

use crate::project::Project;
use crate::inspector::{SetTransition, number_row, transition_rows};
use crate::model::{Dial, DialKind, format_number, parse_number};
use crate::transition::Transition;

/// Each animated dial's value at the playhead on canvas `board`, for the inspector to show.
pub fn animated(board: &crate::plane::Board) -> HashMap<String, f64> {
    board.timeline.values(board.timeline.time).into_iter().collect()
}

pub const DEFAULT_HEIGHT: f32 = 236.;
pub const MIN_HEIGHT: f32 = 140.;
/// The clip editor's corners.
const RADIUS: f32 = 14.;
const HEADER: f32 = 40.;
const RULER: f32 = 28.;
const LABEL: f32 = 96.;
const ROW: f32 = 28.;
const PAD: f32 = 12.;
/// Target room between the ruler's numbered ticks.
const MAJOR_GAP: f64 = 140.;
const STEPS: [f64; 19] = [0.001, 0.002, 0.005, 0.01, 0.02, 0.05, 0.1, 0.2, 0.5, 1., 2., 5., 10., 15., 30., 60., 120., 300., 600.];
const MIN_CLIP: f64 = 0.05;
/// A bar never draws narrower than this, so a short clip can still be grabbed.
const MIN_BAR: f32 = 14.;
/// Bars name their length only when there's room.
const BAR_LABEL: f32 = 56.;
const EDGE: f32 = 8.;
const FLAG: (f32, f32) = (52., 18.);
const POPOVER: f32 = 280.;
/// How solid a clip's bar is drawn.
const BAR_OPACITY: f32 = 0.9;

/// Clip bars and the playhead's flag are drawn in the label colour, with the window's
/// background colour for their text, so they read in light and dark alike.
fn ink() -> gpui::Hsla {
    system_color(SystemColor::Label)
}

fn paper() -> gpui::Hsla {
    system_color(SystemColor::WindowBackground)
}

/// One dial moving from `from` to `to`, starting at `at` seconds, over `length` seconds.
#[derive(Clone, Debug)]
pub struct Clip {
    /// Its own for as long as it lives. Rows shift when a clip is removed, so anything that
    /// outlasts a frame (an open editor, a drag, a value being typed) names the clip by this.
    pub id: u64,
    pub dial: String,
    pub at: f64,
    pub length: f64,
    pub from: f64,
    pub to: f64,
    /// Its curve. The clip's length is its duration.
    pub transition: Transition,
}

impl Clip {
    fn value(&self, t: f64) -> f64 {
        let p = ((t - self.at) / self.length.max(1e-6)).clamp(0., 1.);
        self.from + (self.to - self.from) * self.transition.eval(p)
    }
}

pub struct Timeline {
    pub clips: Vec<Clip>,
    /// How many seconds it spans.
    pub length: f64,
    pub time: f64,
    pub playing: bool,
    /// 1 shows the whole length; more shows less of it, from `start`.
    zoom: f64,
    start: f64,
    tick: Option<Instant>,
    /// While scrubbing: whether it was playing, to carry on when the scrub ends.
    resume: Option<bool>,
    /// The clip whose editor is open, by id.
    open: Option<u64>,
    next_clip: u64,
}

/// How long a new timeline runs, in seconds.
const DEFAULT_LENGTH: f64 = 5.;
/// A new clip's length, and how far it moves its dial: this share of the dial's range.
const NEW_CLIP_LENGTH: f64 = 1.;
const NEW_CLIP_TRAVEL: f64 = 0.25;

impl Default for Timeline {
    fn default() -> Self {
        Self {
            clips: Vec::new(),
            length: DEFAULT_LENGTH,
            time: 0.,
            playing: false,
            zoom: 1.,
            start: 0.,
            tick: None,
            resume: None,
            open: None,
            next_clip: 0,
        }
    }
}

impl Timeline {
    /// Stop where it is, as when its canvas stops being the selected one: only the selected
    /// canvas's timeline is stepped, so one left playing would jump ahead on coming back.
    pub fn leave(&mut self) {
        self.playing = false;
        self.resume = None;
        self.tick = None;
    }

    fn clip_mut(&mut self, id: u64) -> Option<&mut Clip> {
        self.clips.iter_mut().find(|c| c.id == id)
    }

    /// Whether any clip moves `dial`.
    fn animates(&self, dial: &str) -> bool {
        self.clips.iter().any(|c| c.dial == dial)
    }

    /// Each animated dial's value at `t`: before its first clip it holds that clip's start; after
    /// that, the latest clip to have started sets it.
    pub fn values(&self, t: f64) -> Vec<(String, f64)> {
        let mut by_dial: HashMap<&str, Vec<&Clip>> = HashMap::new();
        for c in &self.clips {
            by_dial.entry(c.dial.as_str()).or_default().push(c);
        }
        let mut out: Vec<(String, f64)> = by_dial
            .into_iter()
            .map(|(dial, mut clips)| {
                clips.sort_by(|a, b| a.at.total_cmp(&b.at));
                let v = match clips.iter().rev().find(|c| c.at <= t) {
                    Some(c) => c.value(t),
                    None => clips[0].from,
                };
                (dial.to_owned(), v)
            })
            .collect();
        out.sort_by(|a, b| a.0.cmp(&b.0));
        out
    }

    fn max_zoom(&self, lane: f32) -> f64 {
        // Deep enough that 10 ms ticks sit a major gap apart.
        8f64.max(MAJOR_GAP * self.length / (0.01 * lane.max(1.) as f64))
    }

    fn clamp_view(&mut self, lane: f32) {
        self.zoom = self.zoom.clamp(1., self.max_zoom(lane));
        self.start = self.start.clamp(0., (self.length - self.length / self.zoom).max(0.));
    }

    /// Points per second across a lane `lane` wide.
    fn pps(&self, lane: f32) -> f64 {
        lane.max(1.) as f64 * self.zoom / self.length
    }
}

fn round2(v: f64) -> f64 {
    (v * 100.).round() / 100.
}

/// What part of a bar a press took hold of.
#[derive(Clone, Copy, PartialEq)]
enum Grip {
    Body,
    Start,
    End,
}

#[derive(Clone, Copy)]
struct BarPress {
    clip: u64,
    grip: Grip,
    at: f64,
    length: f64,
    x: f32,
    pps: f64,
}

/// What a bar drag carries: its clip.
struct BarDrag;
/// What a scrub drag carries.
struct ScrubDrag;

thread_local! {
    /// The ruler's bounds as last painted: where the lanes start and how wide they are.
    static LANE: RefCell<Option<Bounds<Pixels>>> = const { RefCell::new(None) };
    /// Each clip's bar as last painted, by clip id, for its editor's place.
    static BARS: RefCell<HashMap<u64, Bounds<Pixels>>> = RefCell::new(HashMap::new());
    /// The shelf as last painted, so a clip's editor can sit above it.
    static SHELF: RefCell<Option<Bounds<Pixels>>> = const { RefCell::new(None) };
    static BAR_DOWN: RefCell<Option<BarPress>> = const { RefCell::new(None) };
    static BAR_PRESS: RefCell<Option<BarPress>> = const { RefCell::new(None) };
}

fn lane() -> Option<Bounds<Pixels>> {
    LANE.with_borrow(|l| *l)
}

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

    fn timeline_mut(&mut self) -> Option<&mut Timeline> {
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
    fn apply_timeline(&mut self) {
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

    fn play_timeline(&mut self, cx: &mut Context<Self>) {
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

    fn replay_timeline(&mut self, cx: &mut Context<Self>) {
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
    fn scrub_to(&mut self, x: f32, cx: &mut Context<Self>) {
        let Some(l) = lane() else { return };
        let Some(tl) = self.timeline_mut() else { return };
        // A lane squeezed to nothing still has a width to divide by.
        let w = f32::from(l.size.width).max(1.);
        let f = ((x - f32::from(l.origin.x)) / w).clamp(0., 1.) as f64;
        tl.time = (tl.start + f * tl.length / tl.zoom).clamp(0., tl.length);
        self.apply_timeline();
        cx.notify();
    }

    fn begin_scrub(&mut self, x: f32, reset_zoom: bool, cx: &mut Context<Self>) {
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

    fn zoom_timeline(&mut self, factor: f64, x: f32, cx: &mut Context<Self>) {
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

    fn pan_timeline(&mut self, dx: f32, cx: &mut Context<Self>) {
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
    fn edit_clip(&mut self, clip: u64, f: impl FnOnce(&mut Clip, f64), cx: &mut Context<Self>) {
        let Some(tl) = self.timeline_mut() else { return };
        let length = tl.length;
        if let Some(c) = tl.clip_mut(clip) {
            f(c, length);
        }
        self.apply_timeline();
        cx.notify();
    }

    fn drag_bar(&mut self, x: f32, cx: &mut Context<Self>) {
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
    fn dial_value(&self, dial: &Dial) -> Option<f64> {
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

    fn remove_clip(&mut self, clip: u64, cx: &mut Context<Self>) {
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

    fn set_open(&mut self, open: Option<u64>, cx: &mut Context<Self>) {
        if let Some(tl) = self.timeline_mut() {
            tl.open = open;
            cx.notify();
        }
    }

    /// The shelf, `left` and `right` in from the window's sides, or nothing while it's hidden.
    pub fn timeline_element(&mut self, left: Pixels, right: Pixels, window: &mut gpui::Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !self.shelf {
            return None;
        }
        let i = self.selected?;
        let this = cx.entity().downgrade();
        let dials: Vec<Dial> = self.boards[i].look.dials().filter(|d| matches!(d.kind, DialKind::Number { .. })).cloned().collect();
        let tl = &self.boards[i].timeline;
        let lane_w = lane().map_or(400., |l| f32::from(l.size.width));
        let pps = tl.pps(lane_w);
        let (time, start, zoom, length, playing, open) = (tl.time, tl.start, tl.zoom, tl.length, tl.playing || tl.resume == Some(true), tl.open);
        let x_of = move |t: f64| ((t - start) * pps) as f32;

        // The header: title, then add, replay and play.
        let add = {
            let this = this.clone();
            let dials = dials.clone();
            native_popup("timeline-add", 0)
                .pull_down(true)
                .entries(std::iter::once(MenuEntry::item("Add Clip")).chain(dials.iter().map(|d| MenuEntry::item(d.label.clone()))))
                .control_size(ControlSize::Small)
                .bezel_style(ButtonBezel::Toolbar)
                .on_change(move |i, _, cx| {
                    let Some(d) = i.checked_sub(1).and_then(|i| dials.get(i)).cloned() else { return };
                    this.update(cx, |p, cx| p.add_clip(&d, cx)).ok();
                })
        };
        let button = |id: &'static str, symbol: &str, click: Rc<dyn Fn(&mut App)>| {
            native_button(id, "")
                .symbol(symbol)
                .bezel_style(ButtonBezel::Toolbar)
                .border_on_hover(true)
                .square(28.)
                .on_click(move |_, _, cx| click(cx))
        };
        // The bar along the top: playback on the leading side, adding on the trailing side.
        let header = div()
            .h(px(HEADER))
            .flex_none()
            .px(px(PAD))
            .flex()
            .items_center()
            .gap(px(4.))
            .border_b_1()
            .border_color(system_color(SystemColor::Separator))
            .child(button("timeline-play", if playing { "pause.fill" } else { "play.fill" }, {
                let this = this.clone();
                Rc::new(move |cx| {
                    this.update(cx, |p, cx| p.play_timeline(cx)).ok();
                })
            }))
            .child(button("timeline-replay", "arrow.counterclockwise", {
                let this = this.clone();
                Rc::new(move |cx| {
                    this.update(cx, |p, cx| p.replay_timeline(cx)).ok();
                })
            }))
            .child(div().flex_1())
            .child(div().flex_none().child(add));

        // The ruler: press to scrub there; Shift first shows the whole length.
        let step = {
            let raw = MAJOR_GAP / pps;
            let mut s = STEPS.iter().copied().find(|s| *s >= raw).unwrap_or(600.);
            if zoom < 1.5 && length >= 1. {
                s = s.max(1.);
            }
            s
        };
        let visible = length / zoom;
        let mut ruler = div()
            .id("timeline-ruler")
            .relative()
            .flex_1()
            .h_full()
            .overflow_hidden()
            .cursor(gpui::CursorStyle::ResizeColumn)
            .child(
                gpui::canvas(
                    |b, _, _| LANE.with_borrow_mut(|l| *l = Some(b)),
                    move |b, _, window, _| paint_ticks(b, start, visible, pps, step, window),
                )
                .absolute()
                .size_full(),
            );
        let first = (start / step).floor() as i64;
        let last = ((start + visible) / step).ceil() as i64;
        for k in first..=last {
            let t = k as f64 * step;
            if !(0. ..=length).contains(&t) {
                continue;
            }
            ruler = ruler.child(
                div()
                    .absolute()
                    .left(px(x_of(t) + 4.))
                    .top(px(5.))
                    .text_size(px(9.5))
                    .font_family("SF Mono")
                    .text_color(system_color(SystemColor::TertiaryLabel))
                    .child(tick_label(t, step)),
            );
        }
        let ruler = scrubbable(ruler, &this, true);

        // The rows: a name, then a lane with the clip's bar, striped like a list, with empty
        // stripes down to the bottom.
        let label_of = |id: &str| dials.iter().find(|d| d.id == id).map_or(id.to_owned(), |d| d.label.clone());
        let fill = ((self.shelf_height - HEADER - RULER) / ROW).ceil().max(0.) as usize;
        let mut rows = div().id("timeline-rows").flex_1().min_h_0().overflow_y_scroll().flex().flex_col();
        for r in 0..tl.clips.len().max(fill) {
            let c = tl.clips.get(r);
            let mut lane_el = div()
                .id(gpui::SharedString::from(format!("timeline-lane-{r}")))
                .relative()
                .flex_1()
                .h_full()
                .mr(px(PAD))
                .overflow_hidden();
            if let Some(c) = c {
                let w = ((c.length * pps) as f32).max(MIN_BAR);
                lane_el = lane_el.child(bar(c, x_of(c.at), w, pps, open == Some(c.id), &this));
            }
            rows = rows.child(
                div()
                    .h(px(ROW))
                    .flex_none()
                    .flex()
                    .when(r % 2 == 1, |row| row.bg(system_color(SystemColor::Label).opacity(0.035)))
                    .child(
                        div()
                            .w(px(PAD + LABEL))
                            .flex_none()
                            .pl(px(PAD))
                            .pr(px(10.))
                            .flex()
                            .items_center()
                            .text_size(px(12.))
                            .text_color(system_color(SystemColor::SecondaryLabel))
                            .children(c.map(|c| div().truncate().child(label_of(&c.dial)))),
                    )
                    .child(scrubbable(lane_el, &this, false)),
            );
        }

        // The playhead: a stem down from the ruler and a flag with the time, kept over the lanes.
        let mut grid = div()
            .id("timeline-grid")
            .relative()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .child(div().h(px(RULER)).flex_none().flex().child(div().w(px(PAD + LABEL)).flex_none()).child(div().flex_1().h_full().mr(px(PAD)).flex().child(ruler)))
            .child(rows)
            .on_scroll_wheel({
                let this = this.clone();
                move |e, _, cx| {
                    let (dx, dy) = match e.delta {
                        gpui::ScrollDelta::Pixels(d) => (f32::from(d.x), f32::from(d.y)),
                        gpui::ScrollDelta::Lines(d) => (d.x * 16., d.y * 16.),
                    };
                    let x = f32::from(e.position.x);
                    if e.modifiers.platform || e.modifiers.control {
                        let d = if dy != 0. { dy } else { dx };
                        this.update(cx, |p, cx| p.zoom_timeline((d as f64 / 240.).exp(), x, cx)).ok();
                        cx.stop_propagation();
                    } else if dx.abs() > dy.abs() || e.modifiers.shift {
                        let d = if dx != 0. { dx } else { dy };
                        this.update(cx, |p, cx| p.pan_timeline(d, cx)).ok();
                        cx.stop_propagation();
                    }
                }
            })
            .on_pinch({
                let this = this.clone();
                move |e, _, cx| {
                    let x = f32::from(e.position.x);
                    this.update(cx, |p, cx| p.zoom_timeline((e.delta as f64).exp(), x, cx)).ok();
                    cx.stop_propagation();
                }
            });
        let px_t = x_of(time);
        if (-1. ..=lane_w + 1.).contains(&px_t) {
            let x = PAD + LABEL + px_t.clamp(0., lane_w);
            // The flag stays over the lanes at the ends; the stem stays on the true time.
            let flag_x = PAD + LABEL + px_t.clamp(FLAG.0 / 2. - 1., lane_w - FLAG.0 / 2. + 1.);
            grid = grid
                .child(div().absolute().left(px(x - 1.)).w(px(2.)).top(px(RULER - 1.)).bottom_0().bg(system_color(SystemColor::Label)))
                .child(scrubbable(
                    div()
                        .id("timeline-flag")
                        .absolute()
                        .left(px(flag_x - FLAG.0 / 2.))
                        .top(px((RULER - FLAG.1) / 2.))
                        .w(px(FLAG.0))
                        .h(px(FLAG.1))
                        .rounded(px(6.))
                        .border_1()
                        .border_color(paper().opacity(0.75))
                        .bg(ink())
                        .shadow(vec![gpui::BoxShadow {
                            color: gpui::black().opacity(0.28),
                            offset: point(px(0.), px(1.)),
                            blur_radius: px(4.),
                            spread_radius: px(0.),
                            inset: false,
                        }])
                        .cursor(gpui::CursorStyle::ResizeLeftRight)
                        .flex()
                        .items_center()
                        .justify_center()
                        .text_size(px(9.5))
                        .font_family("SF Mono")
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .text_color(paper())
                        .child(format!("{time:.2}")),
                    &this,
                    true,
                ));
        }

        let shelf = div()
            .id("timeline-shelf")
            .absolute()
            .left(left)
            .right(right)
            .bottom_0()
            .h(px(self.shelf_height))
            .flex()
            .flex_col()
            // A drawer along the bottom of the canvas area, under a hairline. Painted by GPUI:
            // native glass or materials would sit over GPUI's drawing or under the canvas.
            .bg(system_color(SystemColor::WindowBackground))
            .border_t_1()
            .border_color(system_color(SystemColor::Separator))
            .child(gpui::canvas(|b, _, _| SHELF.with_borrow_mut(|s| *s = Some(b)), |_, _, _, _| {}).absolute().size_full())
            .child(header)
            .child(grid)
            // Its top edge drags to resize it.
            .child(
                div()
                    .id("timeline-edge")
                    .absolute()
                    .top(px(-4.))
                    .left_0()
                    .right_0()
                    .h(px(10.))
                    .cursor(gpui::CursorStyle::ResizeRow)
                    .on_drag(ShelfDrag, |_, _, _, cx| cx.new(|_| crate::inspector::NoGhost)),
            )
            .on_drag_move::<ShelfDrag>({
                let this = this.clone();
                move |e, window, cx| {
                    let h = f32::from(window.viewport_size().height - e.event.position.y);
                    this.update(cx, |p, cx| {
                        p.shelf_height = h.clamp(MIN_HEIGHT, f32::from(window.viewport_size().height) * 0.7).round();
                        cx.notify();
                    })
                    .ok();
                }
            })
            .on_drag_move::<ScrubDrag>({
                let this = this.clone();
                move |e, _, cx| {
                    let x = f32::from(e.event.position.x);
                    this.update(cx, |p, cx| p.scrub_to(x, cx)).ok();
                }
            })
            .on_drag_move::<BarDrag>({
                let this = this.clone();
                move |e, window, cx| {
                    if cx.active_drag_cursor_style().is_none() {
                        let grip = BAR_PRESS.with_borrow(|p| p.map(|p| p.grip));
                        let cursor = if grip == Some(Grip::Body) { gpui::CursorStyle::ClosedHand } else { gpui::CursorStyle::ResizeLeftRight };
                        cx.set_active_drag_cursor_style(cursor, window);
                    }
                    let x = f32::from(e.event.position.x);
                    this.update(cx, |p, cx| p.drag_bar(x, cx)).ok();
                }
            });

        let mut out = div().absolute().inset_0().child(shelf);
        if let Some(clip) = open {
            match self.clip_editor(clip, cx) {
                Editor::Shown(editor) => out = out.child(editor),
                // It goes over its bar, which is painted for the first time this frame.
                Editor::NextFrame => window.request_animation_frame(),
                // Its clip or the clip's dial is gone, so there's nothing to edit.
                Editor::Gone => self.boards[i].timeline.open = None,
            }
        }
        Some(out.into_any_element())
    }

    /// The editor over the bar of clip `ci` (an id): its curve, its length, and where it goes
    /// from and to.
    fn clip_editor(&mut self, ci: u64, cx: &mut Context<Self>) -> Editor {
        let Some(i) = self.selected else { return Editor::Gone };
        let board = &self.boards[i];
        let Some(clip) = board.timeline.clips.iter().find(|c| c.id == ci).cloned() else { return Editor::Gone };
        let length = board.timeline.length;
        let Some(dial) = board.look.dial(&clip.dial).cloned() else { return Editor::Gone };
        let DialKind::Number { min, max, step, ref unit } = dial.kind else { return Editor::Gone };
        let (Some(bar), Some(shelf)) = (BARS.with_borrow(|b| b.get(&ci).copied()), SHELF.with_borrow(|s| *s)) else {
            return Editor::NextFrame;
        };
        let this = cx.entity().downgrade();

        let set: SetTransition = {
            let this = this.clone();
            Rc::new(move |f, cx| {
                this.update(cx, |p, cx| {
                    p.edit_clip(
                        ci,
                        |c, length| {
                            let mut t = Transition { duration: c.length, ..c.transition };
                            f(&mut t);
                            c.length = round2(t.duration.clamp(MIN_CLIP, (length - c.at).max(MIN_CLIP)));
                            c.transition = Transition { duration: c.length, ..t };
                        },
                        cx,
                    )
                })
                .ok();
            })
        };
        let mut body = vec![];
        body.extend(transition_rows("clip", Transition { duration: clip.length, ..clip.transition }, (MIN_CLIP, length), cx, set));
        for (end, name, v) in [(0, "From", clip.from), (1, "To", clip.to)] {
            let (slide, typed) = (this.clone(), this.clone());
            let put = move |c: &mut Clip, v: f64| if end == 0 { c.from = v } else { c.to = v };
            body.push(number_row(
                &format!("clip-{name}"),
                name,
                v,
                (min, max),
                Some(step),
                &format_number(v, step, unit.as_deref()),
                move |v, cx| {
                    slide.update(cx, |p, cx| p.edit_clip(ci, |c, _| put(c, v), cx)).ok();
                },
                move |text, cx| {
                    if let Some(v) = parse_number(text) {
                        typed.update(cx, |p, cx| p.edit_clip(ci, |c, _| put(c, v.clamp(min, max)), cx)).ok();
                    }
                },
            ));
        }

        let close = this.clone();
        let remove = this.clone();
        let header = div()
            .h(px(36.))
            .pl(px(16.))
            .pr(px(8.))
            .flex()
            .items_center()
            .child(div().flex_1().min_w_0().child(native_label("clip-title", &dial.label).font_size(px(13.)).weight(gpui::FontWeight::SEMIBOLD)))
            .child(
                native_button("clip-remove", "")
                    .symbol("trash")
                    .bezel_style(ButtonBezel::Toolbar)
                    .border_on_hover(true)
                    .square(24.)
                    .on_click(move |_, _, cx| {
                        remove.update(cx, |p, cx| p.remove_clip(ci, cx)).ok();
                    }),
            )
            .child(
                native_button("clip-close", "")
                    .symbol("xmark")
                    .bezel_style(ButtonBezel::Toolbar)
                    .border_on_hover(true)
                    .square(24.)
                    .on_click(move |_, _, cx| {
                        close.update(cx, |p, cx| p.set_open(None, cx)).ok();
                    }),
            );

        let panel = div()
            .id("clip-editor")
            .occlude()
            .w(px(POPOVER))
            .rounded(px(RADIUS))
            .border_1()
            .border_color(system_color(SystemColor::Separator))
            .shadow(vec![gpui::BoxShadow {
                color: gpui::black().opacity(0.5),
                offset: point(px(0.), px(8.)),
                blur_radius: px(32.),
                spread_radius: px(0.),
                inset: false,
            }])
            .pb(px(6.))
            .bg(system_color(SystemColor::WindowBackground))
            .child(header)
            .children(body)
            // Presses inside stay inside.
            .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation());
        // Centered over the bar, above the shelf, clear of the native buttons in its header.
        let at = point(bar.origin.x + bar.size.width / 2., shelf.origin.y - px(8.));
        Editor::Shown(
            gpui::deferred(gpui::anchored().position(at).anchor(gpui::Anchor::BottomCenter).snap_to_window_with_margin(px(12.)).child(panel))
                .with_priority(1)
                .into_any_element(),
        )
    }
}

/// What asking for a clip's editor gives back.
enum Editor {
    Shown(AnyElement),
    /// Its bar hasn't been painted yet, so there's nowhere to put it until the next frame.
    NextFrame,
    Gone,
}

/// What a shelf resize carries.
struct ShelfDrag;

/// `el`, made to scrub: a press puts the playhead there and a drag carries it along. On the
/// ruler, Shift first shows the whole length; on a lane, the press also closes the editor.
fn scrubbable(el: gpui::Stateful<gpui::Div>, this: &gpui::WeakEntity<Project>, ruler: bool) -> gpui::Stateful<gpui::Div> {
    let this = this.clone();
    el.on_mouse_down(gpui::MouseButton::Left, move |e, _, cx| {
        let x = f32::from(e.position.x);
        let reset = e.modifiers.shift;
        this.update(cx, |p, cx| {
            if !ruler {
                p.set_open(None, cx);
            }
            p.begin_scrub(x, reset, cx);
        })
        .ok();
        cx.stop_propagation();
    })
    .on_drag(ScrubDrag, |_, _, _, cx| cx.new(|_| crate::inspector::NoGhost))
}

/// Clip `c`'s bar at `x`, `w` wide: grab the middle to move it, an end to trim it, click to
/// open its editor.
fn bar(c: &Clip, x: f32, w: f32, pps: f64, open: bool, this: &gpui::WeakEntity<Project>) -> AnyElement {
    let ci = c.id;
    let press = |grip: Grip, (at, length): (f64, f64)| {
        move |e: &gpui::MouseDownEvent, _: &mut gpui::Window, cx: &mut App| {
            BAR_DOWN.set(Some(BarPress { clip: ci, grip, at, length, x: f32::from(e.position.x), pps }));
            cx.stop_propagation();
        }
    };
    let start_drag = |_: &BarDrag, _: Point<Pixels>, _: &mut gpui::Window, cx: &mut App| {
        BAR_PRESS.set(BAR_DOWN.take());
        cx.new(|_| crate::inspector::NoGhost)
    };
    let span = (c.at, c.length);
    let edge = |grip: Grip| {
        let mut e = div()
            .id(gpui::SharedString::from(format!("bar-{ci}-{}", grip as u8)))
            .absolute()
            .top_0()
            .bottom_0()
            .w(px(EDGE))
            .cursor(gpui::CursorStyle::ResizeLeftRight)
            .on_mouse_down(gpui::MouseButton::Left, press(grip, span))
            .on_drag(BarDrag, start_drag);
        e = if grip == Grip::Start { e.left_0() } else { e.right_0() };
        e
    };
    let close = this.clone();
    let mut el = div()
        .id(gpui::SharedString::from(format!("bar-{ci}")))
        .absolute()
        .top(px(3.))
        .bottom(px(3.))
        .left(px(x))
        .w(px(w))
        .rounded(px(6.))
        .bg(ink().opacity(BAR_OPACITY))
        .px(px(9.))
        .flex()
        .items_center()
        .justify_end()
        .cursor(gpui::CursorStyle::OpenHand)
        .child(
            gpui::canvas(move |b, _, _| BARS.with_borrow_mut(|m| { m.insert(ci, b); }), |_, _, _, _| {})
                .absolute()
                .size_full(),
        )
        .on_mouse_down(gpui::MouseButton::Left, press(Grip::Body, span))
        .on_drag(BarDrag, move |d, p, w, cx| {
            // Picking a clip up puts its editor away.
            close.update(cx, |p, cx| p.set_open(None, cx)).ok();
            start_drag(d, p, w, cx)
        })
        .on_click({
            let this = this.clone();
            move |_, _, cx| {
                this.update(cx, |p, cx| {
                    let open = p.timeline_mut().and_then(|t| t.open);
                    p.set_open(if open == Some(ci) { None } else { Some(ci) }, cx);
                })
                .ok();
            }
        });
    if w > BAR_LABEL {
        el = el.child(
            div()
                .text_size(px(9.5))
                .font_family("SF Mono")
                .text_color(paper())
                .child(format!("{}s", format_seconds(c.length))),
        );
    }
    el = el.child(edge(Grip::Start)).child(edge(Grip::End));
    if open {
        // A ring around the clip whose editor is open.
        el = el.child(div().absolute().top(px(-2.)).bottom(px(-2.)).left(px(-2.)).right(px(-2.)).rounded(px(8.)).border_2().border_color(system_color(SystemColor::Label)));
    }
    el.into_any_element()
}

fn format_seconds(v: f64) -> String {
    let s = format!("{v:.2}");
    s.trim_end_matches('0').trim_end_matches('.').to_owned()
}

/// A numbered tick's text: `00:02` for whole seconds when ticks are a second or more apart,
/// else seconds to the ticks' precision, like `0.50s`.
fn tick_label(t: f64, step: f64) -> String {
    if step >= 1. && t.fract().abs() < 1e-9 {
        let s = t as i64;
        return format!("{:02}:{:02}", s / 60, s % 60);
    }
    let d = (-step.log10()).ceil().clamp(1., 3.) as usize;
    format!("{t:.d$}s")
}

fn paint_ticks(b: Bounds<Pixels>, start: f64, visible: f64, pps: f64, step: f64, window: &mut gpui::Window) {
    let fine = step / 10.;
    let h = f32::from(b.size.height);
    let first = (start / fine).floor() as i64;
    let last = ((start + visible) / fine).ceil() as i64;
    for k in first..=last {
        let x = ((k as f64 * fine - start) * pps) as f32;
        if !(0. ..=f32::from(b.size.width)).contains(&x) {
            continue;
        }
        let (len, color) = if k % 10 == 0 {
            (h, system_color(SystemColor::TertiaryLabel))
        } else if k % 5 == 0 {
            (16., system_color(SystemColor::Label).opacity(0.15))
        } else {
            (8., system_color(SystemColor::Label).opacity(0.1))
        };
        let top = (h - len) / 2.;
        window.paint_quad(gpui::fill(Bounds { origin: b.origin + point(px(x.round()), px(top)), size: size(px(1.), px(len)) }, color));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::transition::Kind;

    fn clip(at: f64, length: f64, from: f64, to: f64) -> Clip {
        Clip { id: 0, dial: "x".into(), at, length, from, to, transition: Transition { kind: Kind::Easing, ease: [0., 0., 1., 1.], bounce: 0., duration: length } }
    }

    #[test]
    fn values_hold_before_and_after() {
        let tl = Timeline { clips: vec![clip(1., 2., 0., 10.)], ..Default::default() };
        assert_eq!(tl.values(0.)[0].1, 0.);
        assert!((tl.values(2.)[0].1 - 5.).abs() < 1e-6);
        assert_eq!(tl.values(4.)[0].1, 10.);
    }

    #[test]
    fn the_latest_clip_to_start_wins() {
        let tl = Timeline { clips: vec![clip(0., 1., 0., 10.), clip(2., 1., 10., 0.)], ..Default::default() };
        assert_eq!(tl.values(1.5)[0].1, 10.);
        assert_eq!(tl.values(3.)[0].1, 0.);
    }

    #[test]
    fn leaving_a_timeline_stops_it_where_it_is() {
        let mut tl = Timeline { clips: vec![clip(0., 1., 0., 10.)], time: 0.4, playing: true, resume: Some(true), tick: Some(Instant::now()), ..Default::default() };
        tl.leave();
        assert!(!tl.playing && tl.resume.is_none() && tl.tick.is_none());
        assert_eq!(tl.time, 0.4);
    }

    #[test]
    fn a_timeline_knows_which_dials_it_moves() {
        let tl = Timeline { clips: vec![clip(0., 1., 0., 10.)], ..Default::default() };
        assert!(tl.animates("x"));
        assert!(!tl.animates("y"));
    }

    #[test]
    fn ticks_read_as_times() {
        assert_eq!(tick_label(2., 1.), "00:02");
        assert_eq!(tick_label(0.5, 0.5), "0.5s");
        assert_eq!(tick_label(0.25, 0.05), "0.25s");
    }
}
