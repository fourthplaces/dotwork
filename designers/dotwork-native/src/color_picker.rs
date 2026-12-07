//! A color dial's picker, opened in place under its row from the swatch. A field of lightness
//! (top light, bottom dark) by saturation (left gray, right the most saturated sRGB color at
//! that lightness), and a hue track under it. Colors move in OKLCH, so equal steps look equal.
//!
//! The picker keeps its own hue and saturation while it's the one setting the color, so a gray
//! or a dark color, which round to hex with no hue to speak of, doesn't send the hue flying.

use gpui::{
    AnyElement, App, AppContext, Bounds, InteractiveElement, IntoElement, ParentElement, Pixels, Point, StatefulInteractiveElement, Styled,
    div, point, px, size,
};
use native_gpui::tokens::{SystemColor, system_color};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use crate::anim;

/// The swatch's slot in its row. The swatch fills it at rest.
const SWATCH: f32 = 20.;
const SWATCH_RADIUS: f32 = 5.;
/// How much the swatch grows under the pointer.
const SWATCH_HOVER_SCALE: f32 = 1.08;

/// The field's height.
const FIELD: f32 = 140.;
const FIELD_RADIUS: f32 = 6.;
/// The hue track's height.
const TRACK: f32 = 16.;
const TRACK_RADIUS: f32 = 4.;
/// Room between the field and the hue track.
const GAP: f32 = 8.;
/// Room above the field.
const PAD_TOP: f32 = 2.;
/// Room under the hue track, for its mark and the mark's shadow.
const PAD_BOTTOM: f32 = 8.;
/// The open picker's full height.
const OPEN_HEIGHT: f32 = PAD_TOP + FIELD + GAP + TRACK + PAD_BOTTOM;
/// Under this height the picker counts as shut and draws nothing.
const SHUT_BELOW: f32 = 0.5;

/// The field's mark, a circle this wide.
const MARKER: f32 = 12.;
/// The hue track's mark, a pill this wide.
const HUE_MARKER_WIDTH: f32 = 12.;
/// The hue mark stands this far past the track, above and below.
const HUE_MARKER_OVERHANG: f32 = 2.;
const HUE_MARKER_HEIGHT: f32 = TRACK + 2. * HUE_MARKER_OVERHANG;
/// The white edge around a mark's color.
const MARK_EDGE: f32 = 2.;
/// The shadow under a mark: how dark, how far down, how soft.
const MARK_SHADOW_OPACITY: f32 = 0.3;
const MARK_SHADOW_DROP: f32 = 2.;
const MARK_SHADOW_BLUR: f32 = 4.;

/// The gradient angle that runs left to right.
const ACROSS: f32 = 90.;
/// Pieces the hue track is drawn in, one every 5°.
const HUE_STEPS: usize = 72;
/// The hue track follows the color's lightness, held between these so no hue goes too dark or
/// too pale to tell apart.
const HUE_LIGHTNESS: (f32, f32) = (0.5, 0.8);
/// The hue track is never grayer than this share of full saturation.
const HUE_MIN_SATURATION: f32 = 0.75;

/// How far outside 0-1 a channel may fall and still count as in sRGB.
const GAMUT_SLACK: f32 = 1e-4;
/// Where the search for the most chroma starts its top end. No sRGB color has more.
const CHROMA_CEILING: f32 = 0.4;
/// Times the search for the most chroma halves its range.
const CHROMA_STEPS: usize = 20;
/// Under this chroma a color has no hue to read.
const HUELESS_BELOW: f32 = 2e-3;
/// Under this much room for chroma a color has no saturation to read.
const NO_CHROMA: f32 = 1e-3;
/// This close to black or white a color has no saturation to read.
const LIGHTNESS_EDGE: f32 = 1e-3;

/// The swatch growing and shrinking under the pointer: 0.2 s, no bounce.
fn hover_motion() -> anim::Motion {
    anim::Motion::spring(0.2, 0.)
}

/// The picker sliding open and shut: 0.35 s with a little bounce.
fn open_motion() -> anim::Motion {
    anim::Motion::spring(0.35, 0.1)
}

/// A color as the picker holds it: lightness 0-1, saturation as a share of the most this
/// lightness and hue can have in sRGB, hue in degrees, and the hex it last sent.
#[derive(Clone, Copy, Debug)]
struct Pick {
    l: f32,
    s: f32,
    h: f32,
    sent: [u8; 3],
}

#[derive(Clone, Copy, PartialEq)]
enum Part {
    Field,
    Hue,
}

/// What a picker drag carries: the dial's key and the part held.
pub struct PickDrag(String, Part);

thread_local! {
    /// The dial whose picker is open.
    static OPEN: RefCell<Option<String>> = const { RefCell::new(None) };
    static PICKS: RefCell<HashMap<String, Pick>> = RefCell::new(HashMap::new());
    static BOUNDS: RefCell<HashMap<(String, u8), Bounds<Pixels>>> = RefCell::new(HashMap::new());
    static HOVER: RefCell<Option<String>> = const { RefCell::new(None) };
}

// OKLab, after Björn Ottosson. The two transfer functions are sRGB's own (IEC 61966-2-1).

fn to_linear(c: f32) -> f32 {
    if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
}

fn from_linear(c: f32) -> f32 {
    if c <= 0.0031308 { c * 12.92 } else { 1.055 * c.powf(1. / 2.4) - 0.055 }
}

/// sRGB 0-1 to lightness, chroma, hue in degrees.
fn oklch([r, g, b]: [f32; 3]) -> (f32, f32, f32) {
    let (r, g, b) = (to_linear(r), to_linear(g), to_linear(b));
    let l = (0.412_221_47 * r + 0.536_332_55 * g + 0.051_445_995 * b).cbrt();
    let m = (0.211_903_5 * r + 0.680_699_5 * g + 0.107_396_96 * b).cbrt();
    let s = (0.088_302_46 * r + 0.281_718_85 * g + 0.629_978_7 * b).cbrt();
    let ll = 0.210_454_26 * l + 0.793_617_8 * m - 0.004_072_047 * s;
    let a = 1.977_998_5 * l - 2.428_592_2 * m + 0.450_593_7 * s;
    let bb = 0.025_904_037 * l + 0.782_771_77 * m - 0.808_675_77 * s;
    (ll, a.hypot(bb), bb.atan2(a).to_degrees().rem_euclid(360.))
}

/// Lightness, chroma, hue to linear sRGB, which may fall outside 0-1.
fn linear_rgb(l: f32, c: f32, h: f32) -> [f32; 3] {
    let (a, b) = (c * h.to_radians().cos(), c * h.to_radians().sin());
    let l_ = (l + 0.396_337_78 * a + 0.215_803_76 * b).powi(3);
    let m_ = (l - 0.105_561_346 * a - 0.063_854_17 * b).powi(3);
    let s_ = (l - 0.089_484_18 * a - 1.291_485_5 * b).powi(3);
    [
        4.076_741_7 * l_ - 3.307_711_6 * m_ + 0.230_969_94 * s_,
        -1.268_438 * l_ + 2.609_757_4 * m_ - 0.341_319_38 * s_,
        -0.004_196_086 * l_ - 0.703_418_6 * m_ + 1.707_614_7 * s_,
    ]
}

fn in_gamut(rgb: [f32; 3]) -> bool {
    rgb.iter().all(|c| (-GAMUT_SLACK..=1. + GAMUT_SLACK).contains(c))
}

/// The most chroma lightness `l` and hue `h` can have in sRGB.
fn max_chroma(l: f32, h: f32) -> f32 {
    let (mut lo, mut hi) = (0f32, CHROMA_CEILING);
    for _ in 0..CHROMA_STEPS {
        let mid = (lo + hi) / 2.;
        if in_gamut(linear_rgb(l, mid, h)) { lo = mid } else { hi = mid }
    }
    lo
}

fn srgb(l: f32, s: f32, h: f32) -> [f32; 3] {
    linear_rgb(l, s * max_chroma(l, h), h).map(|c| from_linear(c.clamp(0., 1.)))
}

fn color(rgb: [f32; 3]) -> gpui::Hsla {
    gpui::Rgba { r: rgb[0], g: rgb[1], b: rgb[2], a: 1. }.into()
}

fn bytes(rgb: [f32; 3]) -> [u8; 3] {
    rgb.map(|c| (c.clamp(0., 1.) * 255.).round() as u8)
}

/// The picker's color for `key` showing `rgb`: its own while it's what it last sent, else
/// read from `rgb`, keeping the hue (and saturation) where `rgb` has none.
fn pick(key: &str, rgb: [u8; 3]) -> Pick {
    PICKS.with_borrow_mut(|m| {
        let prior = m.get(key).copied();
        if let Some(p) = prior.filter(|p| p.sent == rgb) {
            return p;
        }
        let (l, c, h) = oklch(rgb.map(|v| v as f32 / 255.));
        let h = if c < HUELESS_BELOW { prior.map_or(h, |p| p.h) } else { h };
        let max = max_chroma(l, h);
        // Black and white have no saturation to read. Black's gamut test passes small chromas
        // (0.05 at l = 0), so it needs the lightness check as well as `max`.
        let flat = max < NO_CHROMA || !(LIGHTNESS_EDGE..=1. - LIGHTNESS_EDGE).contains(&l);
        let s = if flat { prior.map_or(0., |p| p.s) } else { (c / max).clamp(0., 1.) };
        let p = Pick { l, s, h, sent: rgb };
        m.insert(key.to_owned(), p);
        p
    })
}

type Send = Rc<dyn Fn(String, &mut App)>;

/// Set `key`'s color to `p` and send it as hex.
fn send(key: &str, mut p: Pick, on_pick: &Send, cx: &mut App) {
    let rgb = bytes(srgb(p.l, p.s, p.h));
    p.sent = rgb;
    PICKS.with_borrow_mut(|m| m.insert(key.to_owned(), p));
    on_pick(format!("#{:02x}{:02x}{:02x}", rgb[0], rgb[1], rgb[2]), cx);
}

/// The swatch for `key` showing `rgb`. A click opens or closes its picker.
pub fn swatch(key: &str, rgb: [u8; 3]) -> AnyElement {
    let open = OPEN.with_borrow(|o| o.as_deref() == Some(key));
    let hovered = HOVER.with_borrow(|h| h.as_deref() == Some(key));
    let d = SWATCH * anim::animate(&format!("swatch-{key}"), if hovered { SWATCH_HOVER_SCALE } else { 1. }, hover_motion());
    let (k, hk) = (key.to_owned(), key.to_owned());
    div()
        .id(gpui::SharedString::from(format!("swatch-{key}")))
        .flex_none()
        .size(px(SWATCH))
        .flex()
        .items_center()
        .justify_center()
        .on_hover(move |over, window, _| {
            HOVER.with_borrow_mut(|h| match (*over, h.as_deref() == Some(hk.as_str())) {
                (true, _) => *h = Some(hk.clone()),
                (false, true) => *h = None,
                _ => {}
            });
            window.refresh();
        })
        .on_click(move |_, window, _| {
            OPEN.with_borrow_mut(|o| *o = if o.as_deref() == Some(k.as_str()) { None } else { Some(k.clone()) });
            window.refresh();
        })
        .child(
            div()
                .flex_none()
                .size(px(d))
                .rounded(px(SWATCH_RADIUS))
                .border_1()
                .border_color(system_color(if open { SystemColor::Label } else { SystemColor::Separator }))
                .bg(color(rgb.map(|v| v as f32 / 255.))),
        )
        .into_any_element()
}

/// The picker under `key`'s row, sliding open and shut with the swatch; empty while shut.
pub fn picker(key: &str, rgb: [u8; 3], on_pick: impl Fn(String, &mut App) + 'static) -> Option<AnyElement> {
    let open = OPEN.with_borrow(|o| o.as_deref() == Some(key));
    let height = anim::animate(&format!("picker-{key}"), if open { OPEN_HEIGHT } else { 0. }, open_motion());
    if height < SHUT_BELOW {
        return None;
    }
    let p = pick(key, rgb);
    let on_pick: Send = Rc::new(on_pick);

    let field = handlers(part(key, Part::Field), key, Part::Field, &on_pick)
        .h(px(FIELD))
        .rounded(px(FIELD_RADIUS))
        .cursor(gpui::CursorStyle::Crosshair)
        .child(gpui::canvas(record(key, Part::Field), move |b, _, window, _| paint_field(b, p, window)).absolute().size_full());
    let hue = handlers(part(key, Part::Hue), key, Part::Hue, &on_pick)
        .h(px(TRACK))
        .rounded(px(TRACK_RADIUS))
        .child(gpui::canvas(record(key, Part::Hue), move |b, _, window, _| paint_hue(b, p, window)).absolute().size_full());

    Some(
        div()
            .h(px(height))
            .overflow_hidden()
            .child(div().pt(px(PAD_TOP)).flex().flex_col().gap(px(GAP)).child(field).child(hue))
            .into_any_element(),
    )
}

fn part(key: &str, which: Part) -> gpui::Stateful<gpui::Div> {
    div().id(gpui::SharedString::from(format!("picker-{key}-{}", which as u8))).relative().w_full()
}

/// Press anywhere on `which` to set the color there, then drag.
fn handlers(el: gpui::Stateful<gpui::Div>, key: &str, which: Part, on_pick: &Send) -> gpui::Stateful<gpui::Div> {
    let (k, down) = (key.to_owned(), on_pick.clone());
    let (km, moved) = (key.to_owned(), on_pick.clone());
    el.on_mouse_down(gpui::MouseButton::Left, move |e, _, cx| {
        pick_at(&k, which, e.position, &down, cx);
        cx.stop_propagation();
    })
    .on_drag(PickDrag(key.to_owned(), which), |_, _, _, cx| cx.new(|_| crate::inspector::NoGhost))
    .on_drag_move::<PickDrag>(move |e, window, cx| {
        let d = e.drag(cx);
        if d.0 != km || d.1 != which {
            return;
        }
        let cursor = if which == Part::Field { gpui::CursorStyle::Crosshair } else { gpui::CursorStyle::Arrow };
        if cx.active_drag_cursor_style() != Some(cursor) {
            cx.set_active_drag_cursor_style(cursor, window);
        }
        pick_at(&km, which, e.event.position, &moved, cx);
    })
}

fn record(key: &str, which: Part) -> impl FnOnce(Bounds<Pixels>, &mut gpui::Window, &mut App) + 'static {
    let k = (key.to_owned(), which as u8);
    move |b, _, _| BOUNDS.with_borrow_mut(|m| { m.insert(k, b); })
}

/// Set the color from the pointer at `at` on `which`.
fn pick_at(key: &str, which: Part, at: Point<Pixels>, on_pick: &Send, cx: &mut App) {
    let Some(b) = BOUNDS.with_borrow(|m| m.get(&(key.to_owned(), which as u8)).copied()) else { return };
    let Some(mut p) = PICKS.with_borrow(|m| m.get(key).copied()) else { return };
    let fx = (f32::from(at.x - b.origin.x) / f32::from(b.size.width)).clamp(0., 1.);
    let fy = (f32::from(at.y - b.origin.y) / f32::from(b.size.height)).clamp(0., 1.);
    match which {
        Part::Field => {
            p.l = 1. - fy;
            p.s = fx;
        }
        // The saturation share stays, so the color keeps its place in the field.
        Part::Hue => p.h = fx * 360.,
    }
    send(key, p, on_pick, cx);
}

fn paint_field(b: Bounds<Pixels>, p: Pick, window: &mut gpui::Window) {
    let (w, h) = (f32::from(b.size.width), f32::from(b.size.height));
    // Each row runs from gray to the most saturated color at its lightness: a straight line in
    // OKLab, so one gradient per row is exact.
    let rows = h.round() as usize;
    let r = FIELD_RADIUS;
    // How far in from the side the rounded corner's edge is at height `y`.
    let inset = |y: f32| {
        let d = y.min(rows as f32 - y);
        if d < r { r - (r * r - (r - d).powi(2)).max(0.).sqrt() } else { 0. }
    };
    for i in 0..rows {
        let l = 1. - (i as f32 + 0.5) / rows as f32;
        let (y0, y1) = (i as f32, i as f32 + 1.);
        // GPUI clips to rectangles, so the corner rows round themselves. A square quad has hard
        // edges, so they're paths instead, whose ends follow the arc and get multisampled edges.
        let corner = y0 < r || y1 > rows as f32 - r;
        let left = if corner { inset(y0).min(inset(y1)) } else { 0. };
        // The row's gradient spans its own width, so its stops are the colors at its ends.
        let bg = gpui::linear_gradient(
            ACROSS,
            gpui::linear_color_stop(color(srgb(l, left / w, p.h)), 0.),
            gpui::linear_color_stop(color(srgb(l, 1. - left / w, p.h)), 1.),
        )
        .color_space(gpui::ColorSpace::Oklab);
        if !corner {
            window.paint_quad(gpui::fill(Bounds { origin: b.origin + point(px(0.), px(y0)), size: size(px(w), px(1.)) }, bg));
            continue;
        }
        /// Straight pieces each side of a corner row is drawn in, to follow the arc.
        const STEPS: usize = 4;
        let at = |x: f32, y: f32| b.origin + point(px(x), px(y));
        let mut path = gpui::PathBuilder::fill();
        path.move_to(at(inset(y0), y0));
        for k in 1..=STEPS {
            let y = y0 + k as f32 / STEPS as f32;
            path.line_to(at(inset(y), y));
        }
        for k in (0..=STEPS).rev() {
            let y = y0 + k as f32 / STEPS as f32;
            path.line_to(at(w - inset(y), y));
        }
        path.close();
        if let Ok(path) = path.build() {
            window.paint_path(path, bg);
        }
    }
    let c = b.origin + point(px(p.s * w), px((1. - p.l) * h));
    ring(window, c, MARKER, MARKER, color(srgb(p.l, p.s, p.h)));
}

fn paint_hue(b: Bounds<Pixels>, p: Pick, window: &mut gpui::Window) {
    let w = f32::from(b.size.width);
    // 72 pieces, every 5°, near the color's own lightness and saturation, but never so dark or
    // gray that the hues can't be told apart.
    let steps = HUE_STEPS;
    let at = |i: usize| color(srgb(p.l.clamp(HUE_LIGHTNESS.0, HUE_LIGHTNESS.1), p.s.max(HUE_MIN_SATURATION), i as f32 * 360. / steps as f32));
    for i in 0..steps {
        let x0 = (w * i as f32 / steps as f32).floor();
        let x1 = (w * (i + 1) as f32 / steps as f32).ceil();
        let bg = gpui::linear_gradient(ACROSS, gpui::linear_color_stop(at(i), 0.), gpui::linear_color_stop(at(i + 1), 1.))
            .color_space(gpui::ColorSpace::Oklab);
        let mut corners = gpui::Corners::all(px(0.));
        if i == 0 {
            (corners.top_left, corners.bottom_left) = (px(TRACK_RADIUS), px(TRACK_RADIUS));
        }
        if i == steps - 1 {
            (corners.top_right, corners.bottom_right) = (px(TRACK_RADIUS), px(TRACK_RADIUS));
        }
        window.paint_quad(
            gpui::fill(Bounds { origin: b.origin + point(px(x0), px(0.)), size: size(px(x1 - x0), b.size.height) }, bg).corner_radii(corners),
        );
    }
    let c = b.origin + point(px((p.h / 360. * w).clamp(HUE_MARKER_WIDTH / 2., w - HUE_MARKER_WIDTH / 2.)), px(f32::from(b.size.height) / 2.));
    ring(window, c, HUE_MARKER_WIDTH, HUE_MARKER_HEIGHT, color(srgb(p.l, p.s, p.h)));
}

/// A white-edged mark `w`×`h` at `c`, filled with `fill`, over a soft shadow.
fn ring(window: &mut gpui::Window, c: Point<Pixels>, w: f32, h: f32, fill: gpui::Hsla) {
    let r = w.min(h) / 2.;
    let outer = Bounds { origin: c - point(px(w / 2.), px(h / 2.)), size: size(px(w), px(h)) };
    let shadow = gpui::BoxShadow {
        color: gpui::black().opacity(MARK_SHADOW_OPACITY),
        offset: point(px(0.), px(MARK_SHADOW_DROP)),
        blur_radius: px(MARK_SHADOW_BLUR),
        spread_radius: px(0.),
        inset: false,
    };
    window.paint_drop_shadows(outer, gpui::Corners::all(px(r)), &[shadow]);
    window.paint_quad(gpui::fill(outer, gpui::white()).corner_radii(px(r)));
    let inner = Bounds { origin: outer.origin + point(px(MARK_EDGE), px(MARK_EDGE)), size: size(px(w - 2. * MARK_EDGE), px(h - 2. * MARK_EDGE)) };
    window.paint_quad(gpui::fill(inner, fill).corner_radii(px(r - MARK_EDGE)));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_through_oklch() {
        for rgb in [[0.8, 0.2, 0.1], [0.1, 0.5, 0.9], [0.5, 0.5, 0.5], [1., 1., 0.]] {
            let (l, c, h) = oklch(rgb);
            let back = linear_rgb(l, c, h).map(from_linear);
            for i in 0..3 {
                assert!((back[i] - rgb[i]).abs() < 1e-3, "{rgb:?} {back:?}");
            }
        }
    }

    #[test]
    fn full_saturation_reaches_the_edge() {
        // Pure red is as saturated as red gets.
        let (l, c, h) = oklch([1., 0., 0.]);
        assert!((max_chroma(l, h) - c).abs() < 2e-3);
    }

    #[test]
    fn grays_keep_their_hue() {
        let key = "test-gray";
        let red = pick(key, [200, 40, 30]);
        PICKS.with_borrow_mut(|m| m.get_mut(key).unwrap().sent = [0, 0, 0]);
        let gray = pick(key, [128, 128, 128]);
        assert!((gray.h - red.h).abs() < 1e-3);
    }

    #[test]
    fn black_and_white_keep_their_saturation() {
        for (key, rgb) in [("test-black", [0, 0, 0]), ("test-white", [255, 255, 255])] {
            let red = pick(key, [200, 40, 30]);
            let flat = pick(key, rgb);
            assert!((flat.s - red.s).abs() < 1e-6, "{rgb:?}: {} became {}", red.s, flat.s);
        }
    }
}

