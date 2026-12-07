//! The transition's graph: progress over the transition's time, drawn from the engine's own
//! curve. Easing and Spring share one scale, the 0-1 square kept square and centered, so the
//! straight line is always 45° and switching between them never jumps. The square shrinks to
//! keep an overshoot or a pulled handle in view.
//!
//! In Easing the two Bézier handles drag. A drag moves a handle by the pointer's travel at the
//! scale it had when pressed, so the graph refitting under the pointer can't speed it up.

use gpui::{
    AnyElement, App, AppContext, Bounds, InteractiveElement, IntoElement, ParentElement, PathBuilder, Pixels, Point, StatefulInteractiveElement,
    Styled, div, point, px, size,
};
use native_gpui::tokens::{SystemColor, system_color};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use crate::transition::{EASE_ROUND, EASE_Y, Kind, Transition};

/// The graph's height.
pub const HEIGHT: f32 = 172.;
/// The graph's width before its first paint has measured it.
const FIRST_WIDTH: f32 = 268.;
const RADIUS: f32 = 6.;
/// Room kept between the 0-1 square and the graph's edges.
const PAD: f32 = 12.;
/// The padding is never more than one part in this many of the graph's width or height.
const PAD_PARTS: f32 = 4.;
/// The 0-1 square's side is never shorter than this, so a tiny graph still has a scale.
const MIN_UNIT: f32 = 1.;
/// Points along a spring's curve, counted in gaps: enough that the line reads as smooth.
const SAMPLES: usize = 160;

/// A handle's hit area and the circle drawn.
const HIT: f32 = 24.;
const DOT: f32 = 10.;
/// The ring around a handle's middle.
const DOT_RING: f32 = 1.5;
/// The dots where the curve starts and lands.
const END_DOT: f32 = 5.;
/// Tangent lines stop this short of the handle's center, so they don't cross its ring.
const TANGENT_GAP: f32 = 5.;

/// The start and landing lines, the straight line and the tangents.
const GUIDE_LINE: f32 = 1.;
/// The curve itself.
const CURVE_LINE: f32 = 2.;
/// The straight line's dashes: on, then off.
const DASH: [f32; 2] = [3., 4.];
/// How strong the straight line is drawn, as a share of the tertiary label color.
const STRAIGHT_OPACITY: f32 = 0.6;

/// What a handle drag carries: the graph's key and which handle, 0 or 1.
pub struct Handle(String, usize);

#[derive(Clone)]
struct Press {
    key: String,
    handle: usize,
    start: [f64; 4],
    unit: f32,
    at: Point<Pixels>,
}

thread_local! {
    /// Each graph's bounds as last painted.
    static BOUNDS: RefCell<HashMap<String, Bounds<Pixels>>> = RefCell::new(HashMap::new());
    static HOVER: RefCell<Option<(String, usize)>> = const { RefCell::new(None) };
    /// Where the pointer went down on a handle, until a drag takes it over.
    static DOWN: RefCell<Option<Press>> = const { RefCell::new(None) };
    /// The handle being dragged.
    static PRESS: RefCell<Option<Press>> = const { RefCell::new(None) };
}

/// The 0-1 square inside a `w`×`h` graph holding values from `lo` to `hi`.
#[derive(Clone, Copy)]
struct Fit {
    w: f32,
    h: f32,
    unit: f32,
}

impl Fit {
    fn new(w: f32, h: f32, lo: f64, hi: f64) -> Self {
        let p = PAD.min(w / PAD_PARTS).min(h / PAD_PARTS);
        let r = 0.5f64.max((hi - 0.5).abs()).max((lo - 0.5).abs()) as f32;
        Self { w, h, unit: (w - 2. * p).min((h / 2. - p) / r).max(MIN_UNIT) }
    }

    /// A point of the curve, from the graph's top-left.
    fn at(self, x: f64, y: f64) -> Point<Pixels> {
        point(px(self.w / 2. + (x as f32 - 0.5) * self.unit), px(self.h / 2. - (y as f32 - 0.5) * self.unit))
    }
}

/// The curve's lowest and highest progress.
fn extent(t: Transition) -> (f64, f64) {
    match t.kind {
        // A Bézier stays inside its control points.
        Kind::Easing => (t.ease[1].min(t.ease[3]).min(0.), t.ease[1].max(t.ease[3]).max(1.)),
        Kind::Spring => samples(t).fold((0., 1.), |(lo, hi), (_, y)| (lo.min(y), hi.max(y))),
    }
}

fn samples(t: Transition) -> impl Iterator<Item = (f64, f64)> {
    (0..=SAMPLES).map(move |i| {
        let x = i as f64 / SAMPLES as f64;
        (x, t.eval(x))
    })
}

fn round2(v: f64) -> f64 {
    (v * EASE_ROUND).round() / EASE_ROUND
}

/// The graph for `t`, kept apart from others by `key`. In Easing, dragging a handle calls
/// `on_ease` with the new four numbers.
pub fn graph(key: &str, t: Transition, cx: &App, on_ease: impl Fn([f64; 4], &mut App) + 'static) -> AnyElement {
    if !cx.has_active_drag() {
        PRESS.set(None);
    }
    let dragging = PRESS.with_borrow(|p| p.as_ref().filter(|p| p.key == key).map(|p| p.handle));
    let hover = HOVER.with_borrow(|h| h.as_ref().filter(|(k, _)| k == key).map(|(_, i)| *i));
    let width = BOUNDS.with_borrow(|b| b.get(key).map_or(FIRST_WIDTH, |b| f32::from(b.size.width)));
    let (lo, hi) = extent(t);
    let fit = Fit::new(width, HEIGHT, lo, hi);

    let mut el = div()
        .id(gpui::SharedString::from(format!("curve-graph-{key}")))
        .relative()
        .w_full()
        .h(px(HEIGHT))
        .rounded(px(RADIUS))
        .overflow_hidden()
        .bg(system_color(SystemColor::TertiarySystemFill))
        .child(
            gpui::canvas(
                {
                    let key = key.to_owned();
                    move |b, _, _| BOUNDS.with_borrow_mut(|m| { m.insert(key, b); })
                },
                move |b, _, window, _| paint(t, b, Fit::new(f32::from(b.size.width), HEIGHT, lo, hi), dragging, hover, window),
            )
            .absolute()
            .size_full(),
        );

    if t.kind == Kind::Easing {
        for i in 0..2 {
            let c = fit.at(t.ease[i * 2], t.ease[i * 2 + 1]);
            let (hk, dk) = (key.to_owned(), key.to_owned());
            el = el.child(
                div()
                    .id(gpui::SharedString::from(format!("curve-handle-{key}-{i}")))
                    .absolute()
                    .left(c.x - px(HIT / 2.))
                    .top(c.y - px(HIT / 2.))
                    .size(px(HIT))
                    .rounded_full()
                    .cursor(if dragging == Some(i) { gpui::CursorStyle::ClosedHand } else { gpui::CursorStyle::OpenHand })
                    .on_hover(move |over, window, _| {
                        HOVER.with_borrow_mut(|h| {
                            if *over {
                                *h = Some((hk.clone(), i));
                            } else if h.as_ref().is_some_and(|(k, j)| *k == hk && *j == i) {
                                *h = None;
                            }
                        });
                        window.refresh();
                    })
                    .on_mouse_down(gpui::MouseButton::Left, move |e, _, cx| {
                        DOWN.set(Some(Press { key: dk.clone(), handle: i, start: t.ease, unit: fit.unit, at: e.position }));
                        cx.stop_propagation();
                    })
                    .on_drag(Handle(key.to_owned(), i), |_, _, _, cx| {
                        PRESS.set(DOWN.take());
                        cx.new(|_| crate::inspector::NoGhost)
                    }),
            );
        }
        let on_ease = Rc::new(on_ease);
        el = el.on_drag_move::<Handle>(move |e, window, cx| {
            let Some(p) = PRESS.with_borrow(Clone::clone) else { return };
            let d = e.drag(cx);
            if d.0 != p.key || d.1 != p.handle {
                return;
            }
            if cx.active_drag_cursor_style() != Some(gpui::CursorStyle::ClosedHand) {
                cx.set_active_drag_cursor_style(gpui::CursorStyle::ClosedHand, window);
            }
            let d = e.event.position - p.at;
            let (dx, dy) = (f32::from(d.x), f32::from(d.y));
            let mut ease = p.start;
            // An axis the pointer hasn't moved along keeps its exact value.
            if dx != 0. {
                ease[p.handle * 2] = round2((p.start[p.handle * 2] + (dx / p.unit) as f64).clamp(0., 1.));
            }
            if dy != 0. {
                ease[p.handle * 2 + 1] = round2((p.start[p.handle * 2 + 1] - (dy / p.unit) as f64).clamp(EASE_Y.0, EASE_Y.1));
            }
            on_ease(ease, cx);
        });
    }
    el.into_any_element()
}

fn paint(t: Transition, b: Bounds<Pixels>, fit: Fit, dragging: Option<usize>, hover: Option<usize>, window: &mut gpui::Window) {
    let at = |x: f64, y: f64| b.origin + fit.at(x, y);
    let faint = system_color(SystemColor::Separator);
    let tertiary = system_color(SystemColor::TertiaryLabel);
    let ink = system_color(SystemColor::Label);
    let mut stroke = |width: f32, dash: Option<[f32; 2]>, color: gpui::Hsla, draw: &dyn Fn(&mut PathBuilder)| {
        let mut path = PathBuilder::stroke(px(width));
        if let Some([on, off]) = dash {
            path = path.dash_array(&[px(on), px(off)]);
        }
        draw(&mut path);
        if let Ok(path) = path.build() {
            window.paint_path(path, color);
        }
    };

    // Where it starts and where it lands, across the whole width.
    for y in [0., 1.] {
        let p = at(0., y);
        stroke(GUIDE_LINE, None, faint, &|path| {
            path.move_to(point(b.origin.x, p.y));
            path.line_to(point(b.origin.x + b.size.width, p.y));
        });
    }
    // The straight line, for comparison.
    stroke(GUIDE_LINE, Some(DASH), tertiary.opacity(STRAIGHT_OPACITY), &|path| {
        path.move_to(at(0., 0.));
        path.line_to(at(1., 1.));
    });

    match t.kind {
        Kind::Easing => {
            let [x1, y1, x2, y2] = t.ease;
            for (from, to) in [(at(0., 0.), at(x1, y1)), (at(1., 1.), at(x2, y2))] {
                let d = to - from;
                let len = (f32::from(d.x).powi(2) + f32::from(d.y).powi(2)).sqrt();
                if len > TANGENT_GAP {
                    let k = (len - TANGENT_GAP) / len;
                    stroke(GUIDE_LINE, None, tertiary, &|path| {
                        path.move_to(from);
                        path.line_to(from + point(d.x * k, d.y * k));
                    });
                }
            }
            stroke(CURVE_LINE, None, ink, &|path| {
                path.move_to(at(0., 0.));
                path.cubic_bezier_to(at(1., 1.), at(x1, y1), at(x2, y2));
            });
        }
        Kind::Spring => {
            stroke(CURVE_LINE, None, ink, &|path| {
                let mut s = samples(t);
                if let Some((x, y)) = s.next() {
                    path.move_to(at(x, y));
                }
                for (x, y) in s {
                    path.line_to(at(x, y));
                }
            });
        }
    }

    // The ends.
    let secondary = system_color(SystemColor::SecondaryLabel);
    for c in [at(0., 0.), at(1., 1.)] {
        dot(window, c, END_DOT, secondary, None);
    }
    if t.kind == Kind::Easing {
        for i in 0..2 {
            let lit = hover == Some(i) || dragging == Some(i);
            let ring = if lit { ink } else { secondary };
            dot(window, at(t.ease[i * 2], t.ease[i * 2 + 1]), DOT, ring, Some(if lit { ink } else { system_color(SystemColor::WindowBackground) }));
        }
    }
}

/// A circle `d` across at `c`: solid, or a 1.5 pt ring around `inner`.
fn dot(window: &mut gpui::Window, c: Point<Pixels>, d: f32, color: gpui::Hsla, inner: Option<gpui::Hsla>) {
    let square = |d: f32| Bounds { origin: c - point(px(d / 2.), px(d / 2.)), size: size(px(d), px(d)) };
    window.paint_quad(gpui::fill(square(d), color).corner_radii(px(d / 2.)));
    if let Some(inner) = inner {
        window.paint_quad(gpui::fill(square(d - 2. * DOT_RING), inner).corner_radii(px((d - 2. * DOT_RING) / 2.)));
    }
}
