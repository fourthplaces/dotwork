//! A pad for two dials that make one position, like a ball's across and down: a surface with a
//! point to drag, laid out like the canvas (across left to right, down top to bottom).
//!
//! Pressing empty space puts the point there; pressing the point keeps the grab, so it never
//! jumps. A click near a grid crossing snaps to it. Shift locks the drag to the axis it moves
//! along most. A double-click hands both dials back to the station.

use gpui::{
    AnyElement, App, AppContext, Bounds, InteractiveElement, IntoElement, ParentElement, Pixels, Point, StatefulInteractiveElement, Styled,
    div, point, px, size,
};
use native_gpui::tokens::{SystemColor, system_color};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use crate::anim;

/// The plane values map onto sits this far inside the surface, so the point never clips.
const INSET: f32 = 12.;
/// The point's width.
const POINT: f32 = 12.;
/// The point can be grabbed this far from its center, twice as far as it's drawn.
const GRAB: f32 = POINT;
/// Grid divisions each way.
const DIVISIONS: usize = 6;
/// A click this close to a grid crossing, on both axes, lands on it.
const SNAP: f32 = 8.;
/// Shift decides its axis once the pointer has moved this far.
const LOCK_AFTER: f32 = 3.;

/// The surface's width before its first paint has measured it.
const FIRST_WIDTH: f32 = 268.;
const RADIUS: f32 = 6.;
/// The grid: its lines' width, and how strong the separator color is drawn.
const GRID_LINE: f32 = 1.;
const GRID_OPACITY: f32 = 0.65;
/// The dot marking the middle of the plane.
const CENTER_DOT: f32 = 3.;
/// The ring around a held point reaches this far past its edge.
const RING_REACH: f32 = 6.;
/// The ring's strength when fully shown, as a share of the label color.
const RING_OPACITY: f32 = 0.15;
/// The shadow under the point: how dark, how far down and how soft, at rest and while held.
const SHADOW_OPACITY: f32 = 0.2;
const SHADOW_OPACITY_HELD: f32 = 0.3;
const SHADOW_DROP: f32 = 2.;
const SHADOW_BLUR: f32 = 4.;
const SHADOW_BLUR_HELD: f32 = 6.;

/// Values round to a billionth, which clears the float error that stepping leaves.
const VALUE_GRAIN: f64 = 1e9;

/// The ring fading in and out: 0.15 s on the CSS `ease` curve.
fn ring_motion() -> anim::Motion {
    anim::Motion::ease(0.15, [0.25, 0.1, 0.25, 1.])
}

#[derive(Clone, Copy)]
pub struct Axis {
    pub value: f64,
    pub min: f64,
    pub max: f64,
    pub step: f64,
}

impl Axis {
    fn frac(self) -> f32 {
        if self.max > self.min { ((self.value - self.min) / (self.max - self.min)).clamp(0., 1.) as f32 } else { 0. }
    }

    /// The value at `frac` of the way, on a step from the low end; the ends are always reachable.
    fn at(self, frac: f32) -> f64 {
        let raw = self.min + (self.max - self.min) * frac.clamp(0., 1.) as f64;
        if self.step <= 0. {
            return raw;
        }
        let v = self.min + ((raw - self.min) / self.step).round() * self.step;
        let v = if (self.max - raw).abs() < self.step / 2. { self.max } else { v };
        (v.clamp(self.min, self.max) * VALUE_GRAIN).round() / VALUE_GRAIN
    }
}

/// What a pad drag carries: the pad's key.
pub struct PadDrag(String);

#[derive(Clone, Copy, PartialEq)]
enum Lock {
    Across,
    Down,
}

#[derive(Clone, Copy)]
struct Press {
    /// From the pointer to the point's center, kept through the drag.
    offset: Point<Pixels>,
    at: Point<Pixels>,
    /// The values when Shift picked its axis, so the other stays put.
    lock: Option<(Lock, f64, f64)>,
}

thread_local! {
    static BOUNDS: RefCell<HashMap<String, Bounds<Pixels>>> = RefCell::new(HashMap::new());
    /// Where the pointer went down, until a drag takes it over.
    static DOWN: RefCell<Option<(String, Press)>> = const { RefCell::new(None) };
    /// Each pad being dragged.
    static PRESS: RefCell<HashMap<String, Press>> = RefCell::new(HashMap::new());
}

type Move = Rc<dyn Fn(f64, f64, &mut App)>;

/// The surface for `x` (across) and `y` (down), `aspect` tall for its width. A drag or click
/// calls `on_move` with both values; a double-click calls `on_reset`.
pub fn pad(
    key: &str,
    aspect: f32,
    x: Axis,
    y: Axis,
    cx: &App,
    on_move: impl Fn(f64, f64, &mut App) + 'static,
    on_reset: impl Fn(&mut App) + 'static,
) -> AnyElement {
    let bounds = BOUNDS.with_borrow(|b| b.get(key).copied());
    let width = bounds.map_or(FIRST_WIDTH, |b| f32::from(b.size.width));
    let height = (width * aspect).round();
    let dragging = cx.has_active_drag() && PRESS.with_borrow(|p| p.contains_key(key));
    if !cx.has_active_drag() {
        PRESS.with_borrow_mut(|p| p.remove(key));
    }
    // The ring around the point fades in while it's held.
    let ring = anim::animate(&format!("pad-ring-{key}"), if dragging { 1. } else { 0. }, ring_motion());

    let plane = move |w: f32, h: f32| (w - 2. * INSET, h - 2. * INSET);
    let (pw, ph) = plane(width, height);
    let center = point(px(INSET + x.frac() * pw), px(INSET + y.frac() * ph));
    let on_move: Move = Rc::new(on_move);

    let k = key.to_owned();
    let mut surface = div()
        .id(gpui::SharedString::from(format!("pad-{key}")))
        .relative()
        .w_full()
        .h(px(height))
        .rounded(px(RADIUS))
        .overflow_hidden()
        .bg(system_color(SystemColor::TertiarySystemFill))
        .cursor(if dragging { gpui::CursorStyle::ClosedHand } else { gpui::CursorStyle::Crosshair })
        .child(
            gpui::canvas(
                move |b, _, _| BOUNDS.with_borrow_mut(|m| { m.insert(k, b); }),
                move |b, _, window, _| paint(b, x, y, dragging, ring, window),
            )
            .absolute()
            .size_full(),
        )
        // Over the point the cursor offers to grab it.
        .child(
            div()
                .absolute()
                .left(center.x - px(GRAB))
                .top(center.y - px(GRAB))
                .size(px(GRAB * 2.))
                .rounded_full()
                .cursor(if dragging { gpui::CursorStyle::ClosedHand } else { gpui::CursorStyle::OpenHand }),
        );

    // Values at a position inside the surface whose bounds are `b`.
    let values_at = move |b: Bounds<Pixels>, p: Point<Pixels>| {
        let (pw, ph) = plane(f32::from(b.size.width), f32::from(b.size.height));
        let fx = (f32::from(p.x - b.origin.x) - INSET) / pw;
        let fy = (f32::from(p.y - b.origin.y) - INSET) / ph;
        (x.at(fx), y.at(fy))
    };

    let (k, mv) = (key.to_owned(), on_move.clone());
    surface = surface.on_mouse_down(gpui::MouseButton::Left, move |e, _, cx| {
        let Some(b) = BOUNDS.with_borrow(|m| m.get(&k).copied()) else { return };
        let (pw, ph) = plane(f32::from(b.size.width), f32::from(b.size.height));
        let c = b.origin + point(px(INSET + x.frac() * pw), px(INSET + y.frac() * ph));
        let d = c - e.position;
        let on_point = f32::from(d.x).hypot(f32::from(d.y)) <= GRAB;
        let offset = if on_point { d } else { point(px(0.), px(0.)) };
        DOWN.set(Some((k.clone(), Press { offset, at: e.position, lock: None })));
        if !on_point && e.click_count == 1 {
            let (vx, vy) = values_at(b, e.position);
            mv(vx, vy, cx);
        }
        cx.stop_propagation();
    });

    let (k, mv) = (key.to_owned(), on_move.clone());
    let on_reset = Rc::new(on_reset);
    surface = surface.on_click(move |e, _, cx| {
        if e.click_count() >= 2 {
            on_reset(cx);
            return;
        }
        if e.modifiers().shift {
            return;
        }
        // A click, not a drag, near a grid crossing lands on it.
        let Some(b) = BOUNDS.with_borrow(|m| m.get(&k).copied()) else { return };
        let p = e.position() - b.origin;
        let (w, h) = (f32::from(b.size.width), f32::from(b.size.height));
        let near = |v: f32, len: f32| {
            (1..DIVISIONS).map(|i| len * i as f32 / DIVISIONS as f32).find(|g| (g - v).abs() <= SNAP)
        };
        if let (Some(gx), Some(gy)) = (near(f32::from(p.x), w), near(f32::from(p.y), h)) {
            let (vx, vy) = values_at(b, b.origin + point(px(gx), px(gy)));
            mv(vx, vy, cx);
        }
    });

    let k = key.to_owned();
    surface = surface.on_drag(PadDrag(k), |drag, _, _, cx| {
        if let Some((key, press)) = DOWN.take().filter(|(key, _)| *key == drag.0) {
            PRESS.with_borrow_mut(|p| p.insert(key, press));
        }
        cx.new(|_| crate::inspector::NoGhost)
    });

    let (k, mv) = (key.to_owned(), on_move);
    surface = surface.on_drag_move::<PadDrag>(move |e, window, cx| {
        if e.drag(cx).0 != k {
            return;
        }
        if cx.active_drag_cursor_style() != Some(gpui::CursorStyle::ClosedHand) {
            cx.set_active_drag_cursor_style(gpui::CursorStyle::ClosedHand, window);
        }
        let Some(b) = BOUNDS.with_borrow(|m| m.get(&k).copied()) else { return };
        let Some(mut press) = PRESS.with_borrow(|p| p.get(&k).copied()) else { return };
        let pos = e.event.position;
        let (mut vx, mut vy) = values_at(b, pos + press.offset);
        if e.event.modifiers.shift {
            if press.lock.is_none() {
                let d = pos - press.at;
                let (dx, dy) = (f32::from(d.x).abs(), f32::from(d.y).abs());
                if dx.max(dy) >= LOCK_AFTER {
                    press.lock = Some((if dx >= dy { Lock::Across } else { Lock::Down }, x.value, y.value));
                    PRESS.with_borrow_mut(|p| p.insert(k.clone(), press));
                }
            }
            match press.lock {
                Some((Lock::Across, _, held)) => vy = held,
                Some((Lock::Down, held, _)) => vx = held,
                None => {}
            }
        } else if press.lock.is_some() {
            // Letting go of Shift frees both axes again.
            press.lock = None;
            PRESS.with_borrow_mut(|p| p.insert(k.clone(), press));
        }
        mv(vx, vy, cx);
    });
    surface.into_any_element()
}

fn paint(b: Bounds<Pixels>, x: Axis, y: Axis, dragging: bool, ring: f32, window: &mut gpui::Window) {
    let (w, h) = (f32::from(b.size.width), f32::from(b.size.height));
    let grid = system_color(SystemColor::Separator).opacity(GRID_OPACITY);
    for i in 1..DIVISIONS {
        let f = i as f32 / DIVISIONS as f32;
        window.paint_quad(gpui::fill(Bounds { origin: b.origin + point(px((w * f).round()), px(0.)), size: size(px(GRID_LINE), b.size.height) }, grid));
        window.paint_quad(gpui::fill(Bounds { origin: b.origin + point(px(0.), px((h * f).round())), size: size(b.size.width, px(GRID_LINE)) }, grid));
    }
    let (pw, ph) = (w - 2. * INSET, h - 2. * INSET);
    let circle = |c: Point<Pixels>, d: f32| Bounds { origin: c - point(px(d / 2.), px(d / 2.)), size: size(px(d), px(d)) };
    // The middle of the plane.
    let mid = b.origin + point(px(w / 2.), px(h / 2.));
    window.paint_quad(gpui::fill(circle(mid, CENTER_DOT), system_color(SystemColor::TertiaryLabel)).corner_radii(px(CENTER_DOT / 2.)));

    let c = b.origin + point(px(INSET + x.frac() * pw), px(INSET + y.frac() * ph));
    let ink = system_color(SystemColor::Label);
    if ring > 0. {
        window.paint_quad(gpui::fill(circle(c, POINT + 2. * RING_REACH), ink.opacity(RING_OPACITY * ring)).corner_radii(px(POINT / 2. + RING_REACH)));
    }
    // A soft shadow under the point, a little deeper while held.
    let shadow = gpui::BoxShadow {
        color: gpui::black().opacity(if dragging { SHADOW_OPACITY_HELD } else { SHADOW_OPACITY }),
        offset: point(px(0.), px(SHADOW_DROP)),
        blur_radius: px(if dragging { SHADOW_BLUR_HELD } else { SHADOW_BLUR }),
        spread_radius: px(0.),
        inset: false,
    };
    window.paint_drop_shadows(circle(c, POINT), gpui::Corners::all(px(POINT / 2.)), &[shadow]);
    window.paint_quad(gpui::fill(circle(c, POINT), ink).corner_radii(px(POINT / 2.)));
}

#[cfg(test)]
mod tests {
    use super::Axis;

    #[test]
    fn an_axis_lands_on_steps_and_reaches_both_ends() {
        let axis = Axis { value: 0., min: 0., max: 1., step: 0.3 };
        assert_eq!(axis.at(0.), 0.);
        assert_eq!(axis.at(0.5), 0.6);
        // The far end isn't on a step, but the pad's edge still reaches it.
        assert_eq!(axis.at(1.), 1.);
        assert_eq!(axis.at(7.), 1.);
    }

    #[test]
    fn an_axis_with_no_room_sits_at_its_start() {
        let axis = Axis { value: 2., min: 2., max: 2., step: 0.1 };
        assert_eq!(axis.frac(), 0.);
        assert_eq!(axis.at(0.5), 2.);
    }
}
