//! The timeline as a drawer along the bottom of the canvas area: a header with play and add, a
//! ruler, a row per clip with its bar, and the playhead. Painted by GPUI throughout: native
//! glass or materials would sit over GPUI's drawing or under the canvas.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use gpui::{AnyElement, App, AppContext, Bounds, Context, Pixels, Point, div, point, prelude::*, px, size};
use native_gpui::tokens::{SystemColor, system_color};
use native_gpui::{ButtonBezel, ControlSize, MenuEntry, native_button, native_popup};

use super::clip_editor::Editor;
use super::{Clip, MIN_HEIGHT};
use crate::model::{Dial, DialKind};
use crate::project::Project;
use crate::text;

/// The drawer's parts: the header's and the ruler's heights, the width of a row's name, a row's
/// height, and the room at the drawer's sides.
const HEADER: f32 = 40.;
const RULER: f32 = 28.;
const LABEL: f32 = 96.;
const ROW: f32 = 28.;
const PAD: f32 = 12.;
/// The tallest the drawer can be dragged, as a share of the window's height.
const MAX_HEIGHT_SHARE: f32 = 0.7;
/// The strip along the drawer's top edge that drags to resize it: its height, and how much of
/// that sits above the edge.
const RESIZE_GRIP: f32 = 10.;
const RESIZE_GRIP_ABOVE: f32 = 4.;
/// The lane's width until the ruler has been painted once and its real width is known.
const LANE_GUESS: f32 = 400.;

/// The header's buttons, and the room between them.
const BUTTON: f32 = 28.;
const HEADER_GAP: f32 = 4.;

/// Room between a row's name and its lane.
const LABEL_GAP: f32 = 10.;
/// How strongly every other row is tinted with the label colour.
const STRIPE_OPACITY: f32 = 0.035;

/// Target room between the ruler's numbered ticks.
pub(super) const MAJOR_GAP: f64 = 140.;
/// The times, in seconds, that numbered ticks can be apart.
const STEPS: [f64; 19] = [0.001, 0.002, 0.005, 0.01, 0.02, 0.05, 0.1, 0.2, 0.5, 1., 2., 5., 10., 15., 30., 60., 120., 300., 600.];
/// A bar never draws narrower than this, so a short clip can still be grabbed.
const MIN_BAR: f32 = 14.;
/// Bars name their length only when there's room.
const BAR_LABEL: f32 = 56.;
/// The width of the strip at each end of a bar that trims the clip.
const EDGE: f32 = 8.;
/// How solid a clip's bar is drawn.
const BAR_OPACITY: f32 = 0.9;
/// Room above and below a bar in its row, the bar's corners, and the room inside its ends.
const BAR_INSET: f32 = 3.;
const BAR_RADIUS: f32 = 6.;
const BAR_PAD: f32 = 9.;
/// The ring around the bar whose editor is open: its width, which `border_2` draws, and how far
/// outside the bar it sits. Its corners follow the bar's.
const RING: f32 = 2.;
const RING_RADIUS: f32 = BAR_RADIUS + RING;

/// Below this zoom, a timeline a second or longer numbers its ticks in whole seconds.
const WHOLE_SECONDS_ZOOM: f64 = 1.5;
/// Where a tick's number sits: right of its tick, and down from the ruler's top.
const TICK_LABEL_LEFT: f32 = 4.;
const TICK_LABEL_TOP: f32 = 5.;
/// A time this close to a whole second reads as whole.
const WHOLE_SECOND: f64 = 1e-9;
/// The fewest and the most decimals a tick's number shows.
const TICK_DECIMALS: (f64, f64) = (1., 3.);
/// Small ticks from one numbered tick to the next. The middle one is drawn longer.
const FINE_TICKS: i64 = 10;
/// The middle tick's and the small ticks' lengths, and how strongly each is drawn in the label
/// colour. A numbered tick runs the ruler's whole height.
const MID_TICK: f32 = 16.;
const FINE_TICK: f32 = 8.;
const MID_TICK_OPACITY: f32 = 0.15;
const FINE_TICK_OPACITY: f32 = 0.1;

/// The playhead's flag: its width and height, and its corners.
const FLAG: (f32, f32) = (52., 18.);
const FLAG_RADIUS: f32 = 6.;
/// How solid the flag's border is, in the window's background colour.
const FLAG_BORDER_OPACITY: f32 = 0.75;
/// The flag's shadow: how dark, how far down, and how soft.
const FLAG_SHADOW_OPACITY: f32 = 0.28;
const FLAG_SHADOW_DROP: f32 = 1.;
const FLAG_SHADOW_BLUR: f32 = 4.;
/// The playhead's stem: its width, and how far it starts above the ruler's bottom edge.
const STEM: f32 = 2.;
const STEM_RISE: f32 = 1.;

/// Points one line of a mouse wheel scrolls.
const LINE_SCROLL: f32 = 16.;
/// Points of Cmd-scroll that zoom the timeline by a factor of e.
const ZOOM_SCROLL: f64 = 240.;

/// Clip bars and the playhead's flag are drawn in the label colour, with the window's
/// background colour for their text, so they read in light and dark alike.
fn ink() -> gpui::Hsla {
    system_color(SystemColor::Label)
}

fn paper() -> gpui::Hsla {
    system_color(SystemColor::WindowBackground)
}

/// What part of a bar a press took hold of.
#[derive(Clone, Copy, PartialEq)]
pub enum Grip {
    Body,
    Start,
    End,
}

#[derive(Clone, Copy)]
pub struct BarPress {
    pub(super) clip: u64,
    pub(super) grip: Grip,
    pub(super) at: f64,
    pub(super) length: f64,
    pub(super) x: f32,
    pub(super) pps: f64,
}

/// What a bar drag carries: its clip.
struct BarDrag;
/// What a scrub drag carries.
struct ScrubDrag;
/// What a shelf resize carries.
struct ShelfDrag;

thread_local! {
    /// The ruler's bounds as last painted: where the lanes start and how wide they are.
    pub(super) static LANE: RefCell<Option<Bounds<Pixels>>> = const { RefCell::new(None) };
    /// Each clip's bar as last painted, by clip id, for its editor's place.
    pub(super) static BARS: RefCell<HashMap<u64, Bounds<Pixels>>> = RefCell::new(HashMap::new());
    /// The shelf as last painted, so a clip's editor can sit above it.
    pub(super) static SHELF: RefCell<Option<Bounds<Pixels>>> = const { RefCell::new(None) };
    pub(super) static BAR_DOWN: RefCell<Option<BarPress>> = const { RefCell::new(None) };
    pub(super) static BAR_PRESS: RefCell<Option<BarPress>> = const { RefCell::new(None) };
}

pub fn lane() -> Option<Bounds<Pixels>> {
    LANE.with_borrow(|l| *l)
}

impl Project {
    /// The shelf, `left` and `right` in from the window's sides, or nothing while it's hidden.
    pub fn timeline_element(&mut self, left: Pixels, right: Pixels, window: &mut gpui::Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !self.shelf {
            return None;
        }
        let i = self.selected?;
        let this = cx.entity().downgrade();
        let dials: Vec<Dial> = self.boards[i].look.dials().filter(|d| matches!(d.kind, DialKind::Number { .. })).cloned().collect();
        let tl = &self.boards[i].timeline;
        let lane_w = lane().map_or(LANE_GUESS, |l| f32::from(l.size.width));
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
                .square(BUTTON)
                .on_click(move |_, _, cx| click(cx))
        };
        // The bar along the top: playback on the leading side, adding on the trailing side.
        let header = div()
            .h(px(HEADER))
            .flex_none()
            .px(px(PAD))
            .flex()
            .items_center()
            .gap(px(HEADER_GAP))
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
            let mut s = STEPS.iter().copied().find(|s| *s >= raw).unwrap_or(STEPS[STEPS.len() - 1]);
            if zoom < WHOLE_SECONDS_ZOOM && length >= 1. {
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
                    .left(px(x_of(t) + TICK_LABEL_LEFT))
                    .top(px(TICK_LABEL_TOP))
                    .text_size(px(text::TICK))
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
                    .when(r % 2 == 1, |row| row.bg(system_color(SystemColor::Label).opacity(STRIPE_OPACITY)))
                    .child(
                        div()
                            .w(px(PAD + LABEL))
                            .flex_none()
                            .pl(px(PAD))
                            .pr(px(LABEL_GAP))
                            .flex()
                            .items_center()
                            .text_size(px(text::CALLOUT))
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
                        gpui::ScrollDelta::Lines(d) => (d.x * LINE_SCROLL, d.y * LINE_SCROLL),
                    };
                    let x = f32::from(e.position.x);
                    if e.modifiers.platform || e.modifiers.control {
                        let d = if dy != 0. { dy } else { dx };
                        this.update(cx, |p, cx| p.zoom_timeline((d as f64 / ZOOM_SCROLL).exp(), x, cx)).ok();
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
        if (-STEM / 2. ..=lane_w + STEM / 2.).contains(&px_t) {
            let x = PAD + LABEL + px_t.clamp(0., lane_w);
            // The flag stays over the lanes at the ends; the stem stays on the true time.
            let flag_x = PAD + LABEL + px_t.clamp(FLAG.0 / 2. - STEM / 2., lane_w - FLAG.0 / 2. + STEM / 2.);
            grid = grid
                .child(div().absolute().left(px(x - STEM / 2.)).w(px(STEM)).top(px(RULER - STEM_RISE)).bottom_0().bg(system_color(SystemColor::Label)))
                .child(scrubbable(
                    div()
                        .id("timeline-flag")
                        .absolute()
                        .left(px(flag_x - FLAG.0 / 2.))
                        .top(px((RULER - FLAG.1) / 2.))
                        .w(px(FLAG.0))
                        .h(px(FLAG.1))
                        .rounded(px(FLAG_RADIUS))
                        .border_1()
                        .border_color(paper().opacity(FLAG_BORDER_OPACITY))
                        .bg(ink())
                        .shadow(vec![gpui::BoxShadow {
                            color: gpui::black().opacity(FLAG_SHADOW_OPACITY),
                            offset: point(px(0.), px(FLAG_SHADOW_DROP)),
                            blur_radius: px(FLAG_SHADOW_BLUR),
                            spread_radius: px(0.),
                            inset: false,
                        }])
                        .cursor(gpui::CursorStyle::ResizeLeftRight)
                        .flex()
                        .items_center()
                        .justify_center()
                        .text_size(px(text::TICK))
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
                    .top(px(-RESIZE_GRIP_ABOVE))
                    .left_0()
                    .right_0()
                    .h(px(RESIZE_GRIP))
                    .cursor(gpui::CursorStyle::ResizeRow)
                    .on_drag(ShelfDrag, |_, _, _, cx| cx.new(|_| crate::inspector::NoGhost)),
            )
            .on_drag_move::<ShelfDrag>({
                let this = this.clone();
                move |e, window, cx| {
                    let h = f32::from(window.viewport_size().height - e.event.position.y);
                    this.update(cx, |p, cx| {
                        p.shelf_height = h.clamp(MIN_HEIGHT, f32::from(window.viewport_size().height) * MAX_HEIGHT_SHARE).round();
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
}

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
        .top(px(BAR_INSET))
        .bottom(px(BAR_INSET))
        .left(px(x))
        .w(px(w))
        .rounded(px(BAR_RADIUS))
        .bg(ink().opacity(BAR_OPACITY))
        .px(px(BAR_PAD))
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
                .text_size(px(text::TICK))
                .font_family("SF Mono")
                .text_color(paper())
                .child(format!("{}s", format_seconds(c.length))),
        );
    }
    el = el.child(edge(Grip::Start)).child(edge(Grip::End));
    if open {
        // A ring around the clip whose editor is open.
        el = el.child(div().absolute().top(px(-RING)).bottom(px(-RING)).left(px(-RING)).right(px(-RING)).rounded(px(RING_RADIUS)).border_2().border_color(system_color(SystemColor::Label)));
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
    if step >= 1. && t.fract().abs() < WHOLE_SECOND {
        let s = t as i64;
        return format!("{:02}:{:02}", s / 60, s % 60);
    }
    let d = (-step.log10()).ceil().clamp(TICK_DECIMALS.0, TICK_DECIMALS.1) as usize;
    format!("{t:.d$}s")
}

fn paint_ticks(b: Bounds<Pixels>, start: f64, visible: f64, pps: f64, step: f64, window: &mut gpui::Window) {
    let fine = step / FINE_TICKS as f64;
    let h = f32::from(b.size.height);
    let first = (start / fine).floor() as i64;
    let last = ((start + visible) / fine).ceil() as i64;
    for k in first..=last {
        let x = ((k as f64 * fine - start) * pps) as f32;
        if !(0. ..=f32::from(b.size.width)).contains(&x) {
            continue;
        }
        let (len, color) = if k % FINE_TICKS == 0 {
            (h, system_color(SystemColor::TertiaryLabel))
        } else if k % (FINE_TICKS / 2) == 0 {
            (MID_TICK, system_color(SystemColor::Label).opacity(MID_TICK_OPACITY))
        } else {
            (FINE_TICK, system_color(SystemColor::Label).opacity(FINE_TICK_OPACITY))
        };
        let top = (h - len) / 2.;
        window.paint_quad(gpui::fill(Bounds { origin: b.origin + point(px(x.round()), px(top)), size: size(px(1.), px(len)) }, color));
    }
}

#[cfg(test)]
mod tests {
    use super::tick_label;

    #[test]
    fn ticks_read_as_times() {
        assert_eq!(tick_label(2., 1.), "00:02");
        assert_eq!(tick_label(0.5, 0.5), "0.5s");
        assert_eq!(tick_label(0.25, 0.05), "0.25s");
    }
}
