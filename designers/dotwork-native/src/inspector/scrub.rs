//! The scrub field: a number field that's also a slider, after DialKit's.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use gpui::{AnyElement, Context, SharedString, div, prelude::*, px};
use native_gpui::tokens::{SystemColor, system_color};

use super::field::{EDITING, ORDER, edit_field, set_editing};
use crate::anim;

/// A scrub field's corner radius.
/// A scrub field's corner radius.
const RADIUS: f32 = 5.;

/// What a scrub drags: the field's key.
pub(crate) struct Scrub(pub String);

/// GPUI draws a view under the pointer while dragging; a scrub has none.
pub(crate) struct NoGhost;

impl gpui::Render for NoGhost {
    fn render(&mut self, _: &mut gpui::Window, _: &mut Context<Self>) -> impl IntoElement {
        gpui::Empty
    }
}

/// Where the pointer has the field while it's dragged: the fill follows the pointer itself, the
/// value snaps to the step, and past an end the field stretches toward the pointer.
#[derive(Clone, Copy, Default)]
struct Pull {
    frac: f32,
    /// Stretch past the trailing end (positive) or the leading end (negative), in points.
    band: f32,
}

thread_local! {
    /// The field being scrubbed, while a drag is live (`DRAGGING`, read once per inspector frame).
    pub(super) static SCRUBBING: RefCell<Option<String>> = const { RefCell::new(None) };
    pub(super) static DRAGGING: Cell<bool> = const { Cell::new(false) };
    pub(super) static PULL: Cell<Pull> = Cell::new(Pull::default());
    /// The field under the pointer.
    pub(super) static HOVER: RefCell<Option<String>> = const { RefCell::new(None) };
    /// Each field's bounds as last painted, for where a click lands.
    pub(super) static BOUNDS: RefCell<std::collections::HashMap<String, gpui::Bounds<gpui::Pixels>>> = RefCell::new(Default::default());
    /// Where each field's name and number were painted, left and right in window points, so the
    /// handle can fade where it crosses them.
    pub(super) static TEXT: RefCell<std::collections::HashMap<String, [(f32, f32); 2]>> = RefCell::new(Default::default());
}

/// A canvas filling its parent that records the parent's left and right edges as `TEXT[key][slot]`.
fn text_edges(key: &str, slot: usize) -> impl IntoElement {
    let key = key.to_owned();
    gpui::canvas(
        move |b, _, _| {
            TEXT.with_borrow_mut(|m| m.entry(key).or_default()[slot] = (f32::from(b.origin.x), f32::from(b.origin.x + b.size.width)))
        },
        |_, _, _, _| {},
    )
    .absolute()
    .size_full()
}

/// Step dots show only for a slider with few positions; more read as a dotted line.
const MAX_DOTS: usize = 20;
/// A click on a slider with no more steps than this lands on the nearest step.
const CLICK_STEPS: usize = 10;
/// A click this close to a tenth of the range lands on it.
const MAGNET: f64 = 1. / 32.;
/// Past an end, the pointer travels this far before the field starts to stretch...
const BAND_DEAD: f32 = 32.;
/// ...and it stretches at most this much.
const BAND_MAX: f32 = 6.;

/// Where a click at `t` (0-1 across the field) puts the value: the nearest step when there are
/// few, else a tenth of the range when it's close to one, else where it landed.
fn click_value(t: f64, (min, max): (f64, f64), step: Option<f64>) -> f64 {
    let steps = step.filter(|s| *s > 0.).map(|s| ((max - min) / s).round() as usize);
    let mut t = t;
    if !steps.is_some_and(|n| n <= CLICK_STEPS) {
        let tenth = (t * 10.).round() / 10.;
        if (t - tenth).abs() <= MAGNET {
            t = tenth;
        }
    }
    snap(min + t * (max - min), (min, max), step)
}

fn snap(v: f64, (min, max): (f64, f64), step: Option<f64>) -> f64 {
    match step.filter(|s| *s > 0.) {
        Some(step) => (min + ((v - min) / step).round() * step).clamp(min, max),
        None => v.clamp(min, max),
    }
}

/// A number field that's also a slider, after DialKit's. The fill shows the value; hovering
/// shows a handle at its end and a dot at each step when there are few. Dragging anywhere sets
/// the value from the pointer (the fill follows the pointer, the value snaps to the step), and
/// pulling past an end stretches the field a little, springing back on release. A click on the
/// track jumps there with a spring; a click on the number types into it.
#[allow(clippy::too_many_arguments)]
pub fn scrub_field(
    key: &str,
    label: &str,
    value: f64,
    range: (f64, f64),
    step: Option<f64>,
    shown: &str,
    on_slide: impl Fn(f64, &mut gpui::App) + 'static,
    on_type: impl Fn(&str, &mut gpui::App) + 'static,
) -> AnyElement {
    let edit_key = format!("value-{key}");
    ORDER.with_borrow_mut(|o| o.push(edit_key.clone()));
    let editing = EDITING.with_borrow(|e| e.as_deref() == Some(edit_key.as_str()));
    let scrubbing = DRAGGING.get() && SCRUBBING.with_borrow(|s| s.as_deref() == Some(key));
    let hovered = HOVER.with_borrow(|h| h.as_deref() == Some(key));
    let active = scrubbing || hovered;
    let (min, max) = range;
    let target = if max > min { ((value - min) / (max - min)).clamp(0., 1.) as f32 } else { 0. };

    // While dragged the fill is the pointer's; otherwise it springs to the value, as a click's
    // jump does (DialKit's stiffness 300, damping 25, mass 0.8).
    let fill_key = format!("fill-{key}");
    let band_key = format!("band-{key}");
    let pull = PULL.get();
    let (frac, band) = if scrubbing {
        anim::jump(&fill_key, pull.frac);
        anim::jump(&band_key, pull.band);
        (pull.frac, pull.band)
    } else {
        (
            anim::animate(&fill_key, target, anim::Motion::physics(300., 25., 0.8)),
            anim::animate(&band_key, 0., anim::Motion::spring(0.35, 0.15)),
        )
    };

    // The handle: hidden and narrow at rest, half there on hover, nearly solid while dragging,
    // and faint and short where it would cross the name or the number.
    let bounds = BOUNDS.with_borrow(|b| b.get(key).copied());
    let width = bounds.map_or(240., |b| f32::from(b.size.width));
    // The handle sits 7 pt inside the fill's end, never closer than 4 pt to the leading edge.
    let handle_x = (frac * width - 7.).max(4.);
    let dodging = match (bounds, TEXT.with_borrow(|m| m.get(key).copied())) {
        (Some(b), Some(text)) => {
            let x = f32::from(b.origin.x) + handle_x + 1.5;
            text.iter().any(|&(l, r)| x > l - 6. && x < r + 6.)
        }
        _ => false,
    };
    let opacity = anim::animate(
        &format!("handle-o-{key}"),
        if scrubbing { if dodging { 0.1 } else { 0.9 } } else if hovered { if dodging { 0.1 } else { 0.5 } } else { 0. },
        anim::Motion::ease(0.15, [0.25, 0.1, 0.25, 1.]),
    );
    let scale_x = anim::animate(&format!("handle-x-{key}"), if active { 1. } else { 0.25 }, anim::Motion::spring(0.25, 0.15));
    let scale_y = anim::animate(&format!("handle-y-{key}"), if active && dodging { 0.75 } else { 1. }, anim::Motion::spring(0.2, 0.1));

    let fill = if active { SystemColor::SystemFill } else { SystemColor::SecondarySystemFill };
    let mut field = div()
        .id(SharedString::from(format!("scrub-{key}")))
        .relative()
        // Pulled past an end, the field grows toward the pointer.
        .ml(px(-band.min(0.).abs()))
        .mr(px(-band.max(0.)))
        .h(px(24.))
        .px(px(6.))
        .flex()
        .items_center()
        .gap(px(5.))
        .rounded(px(RADIUS))
        .overflow_hidden()
        .bg(system_color(SystemColor::TertiarySystemFill))
        .child({
            let key = key.to_owned();
            gpui::canvas(move |b, _, _| BOUNDS.with_borrow_mut(|m| { m.insert(key, b); }), |_, _, _, _| {})
                .absolute()
                .size_full()
        });

    if active {
        // A dot at each step between the ends, along the bottom edge, when there are few.
        let steps = step.filter(|s| *s > 0.).map_or(0, |s| ((max - min) / s).round() as usize);
        if (2..=MAX_DOTS).contains(&steps) {
            for i in 1..steps {
                field = field.child(
                    div()
                        .absolute()
                        .left(gpui::relative(i as f32 / steps as f32))
                        .ml(px(-1.))
                        .bottom(px(3.))
                        .size(px(2.))
                        .rounded_full()
                        .bg(system_color(SystemColor::TertiaryLabel)),
                );
            }
        }
    }
    // The value as a fill from the leading edge. GPUI clips children to a rectangle, not the
    // field's rounded one, so the fill rounds its own corners: the leading ones always, the
    // trailing ones as it reaches the far end.
    let trailing = (RADIUS - (width - frac * width)).clamp(0., RADIUS);
    field = field.child(
        div()
            .absolute()
            .left_0()
            .top_0()
            .bottom_0()
            .w(gpui::relative(frac))
            .rounded_l(px(RADIUS))
            .rounded_r(px(trailing))
            .bg(system_color(fill)),
    );
    field = field.child(
        div()
            .absolute()
            .top_0()
            .bottom_0()
            .left(px(handle_x + 1.5 - 1.5 * scale_x))
            .w(px(3. * scale_x))
            .flex()
            .items_center()
            .child(
                div()
                    .w_full()
                    .h(px(16. * scale_y))
                    .rounded_full()
                    .bg(system_color(SystemColor::Label))
                    .opacity(opacity),
            ),
    );

    field = field.child(
        div()
            .relative()
            .flex_shrink(1.)
            .min_w_0()
            .truncate()
            .text_size(px(13.))
            .text_color(system_color(SystemColor::SecondaryLabel))
            .child(text_edges(key, 0))
            .child(label.to_owned()),
    );

    if editing {
        // The field's own text inset sits its glyphs higher and further in than the resting text;
        // these offsets put them where the resting text was, so nothing moves on click.
        return field
            .child(
                div()
                    .flex_1()
                    .min_w(px(40.))
                    .relative()
                    .top(px(4.))
                    .mr(px(-2.))
                    .ml(px(-3.))
                    .child(edit_field(&edit_key, shown, 13., Rc::new(on_type))),
            )
            // The focus ring, outside the field so nothing inside shifts.
            .child(
                div()
                    .absolute()
                    .top(px(-2.))
                    .bottom(px(-2.))
                    .left(px(-2.))
                    .right(px(-2.))
                    .rounded(px(7.))
                    .border_2()
                    .border_color(system_color(SystemColor::KeyboardFocusIndicator)),
            )
            .into_any_element();
    }

    let owner = key.to_owned();
    let hover_key = key.to_owned();
    let click_key = key.to_owned();
    let on_slide = Rc::new(on_slide);
    let click_slide = on_slide.clone();
    field
        .child(
            // The number: a click here types, everywhere else on the field it sets.
            div()
                .id(SharedString::from(format!("number-{key}")))
                .relative()
                .flex_1()
                .min_w(px(40.))
                .flex()
                .justify_end()
                .child(
                    div()
                        .id(SharedString::from(format!("number-text-{key}")))
                        .text_size(px(13.))
                        .relative()
                        .text_color(system_color(SystemColor::Label))
                        .cursor(gpui::CursorStyle::IBeam)
                        .on_click(move |_, _, cx| {
                            cx.stop_propagation();
                            set_editing(Some(edit_key.clone()), cx);
                        })
                        .child(text_edges(key, 1))
                        .child(shown.to_owned()),
                ),
        )
        .cursor(gpui::CursorStyle::ResizeLeftRight)
        .on_hover(move |over, window, _| {
            HOVER.with_borrow_mut(|h| match (*over, h.as_deref() == Some(hover_key.as_str())) {
                (true, _) => *h = Some(hover_key.clone()),
                (false, true) => *h = None,
                _ => {}
            });
            window.refresh();
        })
        .on_click(move |e, _, cx| {
            let Some(b) = BOUNDS.with_borrow(|m| m.get(&click_key).copied()) else { return };
            let t = ((e.position().x - b.origin.x) / b.size.width).clamp(0., 1.) as f64;
            click_slide(click_value(t, (min, max), step), cx);
        })
        .on_drag(Scrub(key.to_owned()), |scrub, _, _, cx| {
            SCRUBBING.with_borrow_mut(|s| *s = Some(scrub.0.clone()));
            cx.new(|_| NoGhost)
        })
        .on_drag_move::<Scrub>(move |e, window, cx| {
            // Every field hears every scrub; only the one dragged answers.
            if e.drag(cx).0 != owner {
                return;
            }
            if cx.active_drag_cursor_style() != Some(gpui::CursorStyle::ResizeLeftRight) {
                cx.set_active_drag_cursor_style(gpui::CursorStyle::ResizeLeftRight, window);
            }
            // The bounds GPUI reports are the stretched field's; measure from the painted ones.
            let b = BOUNDS.with_borrow(|m| m.get(&owner).copied()).unwrap_or(e.bounds);
            let (left, right) = (f32::from(b.origin.x), f32::from(b.origin.x + b.size.width));
            let x = f32::from(e.event.position.x);
            let over = if x > right { x - right } else if x < left { x - left } else { 0. };
            let stretch = (over.abs() - BAND_DEAD).max(0.);
            let band = BAND_MAX * (stretch / 200.).min(1.).sqrt() * over.signum();
            let frac = ((x - left) / (right - left)).clamp(0., 1.);
            PULL.set(Pull { frac, band });
            on_slide(snap(min + frac as f64 * (max - min), (min, max), step), cx);
            window.refresh();
        })
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_value_snaps_to_its_step_and_stays_in_range() {
        assert_eq!(snap(0.26, (0., 1.), Some(0.25)), 0.25);
        assert_eq!(snap(0.9, (0., 1.), Some(0.25)), 1.);
        assert_eq!(snap(7., (0., 1.), Some(0.25)), 1.);
        assert_eq!(snap(-7., (0., 1.), None), 0.);
        // Steps count from the low end, not from zero.
        assert_eq!(snap(1.4, (1., 3.), Some(1.)), 1.);
        // A range with no room is its one value.
        assert_eq!(snap(5., (2., 2.), Some(0.5)), 2.);
    }

    #[test]
    fn a_click_lands_on_a_step_or_a_nearby_tenth() {
        // Few steps: the nearest one.
        assert_eq!(click_value(0.4, (0., 1.), Some(0.25)), 0.5);
        // Many steps: a click near a tenth lands on it, one further off stays put.
        assert_eq!(click_value(0.51, (0., 100.), Some(1.)), 50.);
        assert_eq!(click_value(0.56, (0., 100.), Some(1.)), 56.);
        assert!((click_value(0.56, (0., 100.), None) - 56.).abs() < 1e-9);
    }
}
