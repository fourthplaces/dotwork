//! The Style tab: the look's dials in the bundle's own groups. A number is a scrub field, a
//! colour a swatch with a hex field and a picker, a seed a field with a shuffle button, and
//! two numbers that make one position share a pad.

use std::rc::Rc;

use gpui::{AnyElement, Context, SharedString, div, prelude::*, px};
use native_gpui::{ButtonBezel, native_button};
use serde_json::{Value, json};

use super::INSET;
use super::rows::{FULL_BOTTOM, LINE_BOTTOM, heading, line_row, number_row, rule, value_box};
use super::scrub::scrub_field;
use crate::model::{Dial, DialKind, format_number, hex, normalize_hex, parse_number};
use crate::project::Project;
use crate::{color_picker, pad};

/// A pad is as tall as its canvas is, relative to its width, within these limits.
const PAD_ASPECT: (f32, f32) = (0.5, 1.);
/// Room between a pair's two number fields, and between them and their pad.
const PAD_GAP: f32 = 6.;
/// The step of a pad axis whose dial isn't a number. `pair` only passes numbers, so this is a
/// fallback.
const FALLBACK_STEP: f64 = 0.01;
/// Room between a colour's swatch and its hex box.
const SWATCH_GAP: f32 = 6.;
/// The hex box's width: room for "#RRGGBB".
const HEX_WIDTH: f32 = 80.;
/// The seed box's width.
const SEED_WIDTH: f32 = 110.;
/// Room between the seed box and its shuffle button.
const SHUFFLE_GAP: f32 = 4.;
/// The shuffle button's side.
const SHUFFLE_SIZE: f32 = 24.;

impl Project {
    pub fn style_tab(&mut self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let this = cx.entity().downgrade();
        // Stations are picked in the sidebar, under their canvas.
        let mut out = Vec::new();

        let Some(i) = self.selected else { return out };
        let Some(stage) = self.boards[i].stage.clone() else { return out };
        let mut stage = stage.borrow_mut();
        // The engine's values, for the dials nothing here overrides. Its drawing path writes
        // packed uniforms only, so reading values by name means evaluating a plan.
        let plan = stage.player.frame();
        // During a station change the values are on the move: keep the numbers following them.
        self.following = plan.transition.is_some();
        let board = &self.boards[i];
        let board_id = board.id;
        let look = board.look.clone();
        // A value set by hand is shown as set: the frame is only drawn on the next tick.
        let overrides = &board.overrides;
        // A dial the timeline moves shows where the playhead has it.
        let animated = crate::timeline::animated(board);
        let current = |dial: &crate::model::Dial| {
            animated
                .get(&dial.id)
                .map(|v| json!(v))
                .or_else(|| overrides.get(&dial.id).cloned())
                .or_else(|| plan.pass(&dial.node).and_then(|p| p.value(&dial.param)).cloned())
        };

        let [_, _, w, h] = board.world;
        let aspect = (h / w.max(1.)).clamp(PAD_ASPECT.0, PAD_ASPECT.1);
        for group in &look.groups {
            out.push(rule());
            out.push(heading(&group.title));
            let mut paired = false;
            for (k, dial) in group.dials.iter().enumerate() {
                if std::mem::take(&mut paired) {
                    continue;
                }
                // Two dials that make one position get a pad.
                if let Some(down) = group.dials.get(k + 1).filter(|d| pair(dial, d)) {
                    let value = |d: &crate::model::Dial| current(d).as_ref().and_then(Value::as_f64);
                    out.push(self.pad_row(board_id, dial, value(dial), down, value(down), aspect, cx));
                    paired = true;
                    continue;
                }
                let value = current(dial);
                let id = dial.id.clone();
                let set = {
                    let this = this.clone();
                    move |v: Value, cx: &mut gpui::App| {
                        let id = id.clone();
                        this.update(cx, |p, cx| p.set_param(board_id, &id, v, cx)).ok();
                    }
                };
                out.push(match &dial.kind {
                    DialKind::Number { min, max, step, unit } => {
                        let (min, max, step) = (*min, *max, *step);
                        let v = value.as_ref().and_then(Value::as_f64).unwrap_or(min);
                        let set_field = set.clone();
                        number_row(
                            &dial.id,
                            &dial.label,
                            v,
                            (min, max),
                            Some(step),
                            &format_number(v, step, unit.as_deref()),
                            move |v, cx| set(json!(v), cx),
                            move |text, cx| {
                                if let Some(v) = parse_number(text) {
                                    set_field(json!(v.clamp(min, max)), cx);
                                }
                            },
                        )
                    }
                    DialKind::Color => {
                        let text = value.as_ref().and_then(Value::as_str).unwrap_or("#000000").to_owned();
                        let rgb = hex(&text).map_or([0; 3], |c| [c.r, c.g, c.b].map(|v| (v * 255.).round() as u8));
                        let set_pick = set.clone();
                        let row = line_row(
                            &dial.id,
                            &dial.label,
                            div()
                                .flex()
                                .items_center()
                                .gap(px(SWATCH_GAP))
                                .child(color_picker::swatch(&dial.id, rgb))
                                .child(value_box(&format!("hex-{}", dial.id), &text.to_uppercase(), HEX_WIDTH, move |t, cx| {
                                    if let Some(h) = normalize_hex(t) {
                                        set(json!(h), cx);
                                    }
                                }))
                                .into_any_element(),
                        );
                        match color_picker::picker(&dial.id, rgb, move |h, cx| set_pick(json!(h), cx)) {
                            Some(picker) => div().child(row).child(div().px(px(INSET)).pb(px(LINE_BOTTOM)).child(picker)).into_any_element(),
                            None => row,
                        }
                    }
                    DialKind::Seed => {
                        let text = value.as_ref().map(|v| v.as_str().map_or_else(|| v.to_string(), str::to_owned)).unwrap_or_default();
                        let set_field = set.clone();
                        line_row(
                            &dial.id,
                            &dial.label,
                            div()
                                .flex()
                                .items_center()
                                .gap(px(SHUFFLE_GAP))
                                .child(value_box(&format!("seed-{}", dial.id), &text, SEED_WIDTH, move |t, cx| {
                                    let t = t.trim();
                                    if !t.is_empty() {
                                        set_field(json!(t), cx);
                                    }
                                }))
                                .child(
                                    native_button(SharedString::from(format!("shuffle-{}", dial.id)), "")
                                        .symbol("shuffle")
                                        .bezel_style(ButtonBezel::Toolbar)
                                        .border_on_hover(true)
                                        .square(SHUFFLE_SIZE)
                                        .on_click(move |_, _, cx| set(json!(fresh_seed()), cx)),
                                )
                                .into_any_element(),
                        )
                    }
                });
            }
        }
        out
    }

    /// Two dials that make one position, like a ball's across and down: both numbers side by
    /// side over a pad to drag the point on. One drag is one undo step for both.
    pub fn pad_row(&self, board: u64, across: &Dial, x: Option<f64>, down: &Dial, y: Option<f64>, aspect: f32, cx: &mut Context<Self>) -> AnyElement {
        let axis = |d: &Dial, v: Option<f64>| match &d.kind {
            DialKind::Number { min, max, step, .. } => pad::Axis { value: v.unwrap_or(*min), min: *min, max: *max, step: *step },
            _ => pad::Axis { value: 0., min: 0., max: 1., step: FALLBACK_STEP },
        };
        let (ax, ay) = (axis(across, x), axis(down, y));
        let (title, names) = pair_names(&across.label, &down.label);
        let this = cx.entity().downgrade();
        let ids = [across.id.clone(), down.id.clone()];
        let undo_name = format!("Change {title}");
        // Each axis: `Some(Some(v))` sets it, `Some(None)` hands it back to the station, and
        // `None` leaves it as it is. The values go to the canvas the pad was drawn for.
        let set_axes = Rc::new(move |axes: [Option<Option<f64>>; 2], cx: &mut gpui::App| {
            let name = undo_name.clone();
            let values: Vec<_> = ids.iter().cloned().zip(axes).filter_map(|(id, v)| Some((id, v?.map(|v| json!(v))))).collect();
            this.update(cx, move |p, cx| {
                if let Some(i) = p.index_of(board) {
                    p.set_dials(i, &name, values, cx);
                }
            })
            .ok();
        });
        let field = |n: usize, dial: &Dial, a: pad::Axis| {
            let unit = match &dial.kind {
                DialKind::Number { unit, .. } => unit.clone(),
                _ => None,
            };
            // A number field sets its own axis only. The other may be following the station,
            // and setting it here would pin it by hand at whatever it happened to show.
            let at = move |v: f64| if n == 0 { [Some(Some(v)), None] } else { [None, Some(Some(v))] };
            let (slide, typed) = (set_axes.clone(), set_axes.clone());
            div()
                .flex_1()
                .min_w_0()
                .child(scrub_field(
                    &dial.id,
                    &names[n],
                    a.value,
                    (a.min, a.max),
                    Some(a.step),
                    &format_number(a.value, a.step, unit.as_deref()),
                    move |v, cx| slide(at(v), cx),
                    move |text, cx| {
                        if let Some(v) = parse_number(text) {
                            typed(at(v.clamp(a.min, a.max)), cx);
                        }
                    },
                ))
        };
        let (moved, reset) = (set_axes.clone(), set_axes.clone());
        div()
            .px(px(INSET))
            .pb(px(FULL_BOTTOM))
            .flex()
            .flex_col()
            .gap(px(PAD_GAP))
            .child(div().flex().gap(px(PAD_GAP)).child(field(0, across, ax)).child(field(1, down, ay)))
            .child(pad::pad(
                &format!("{}-{}", across.id, down.id),
                aspect,
                ax,
                ay,
                cx,
                move |x, y, cx| moved([Some(Some(x)), Some(Some(y))], cx),
                // Back to what the station says.
                move |cx| reset([Some(None), Some(None)], cx),
            ))
            .into_any_element()
    }
}

/// Whether `a` and `b` are one position's two numbers: ids that end in X and Y on one stem.
fn pair(a: &Dial, b: &Dial) -> bool {
    let number = |d: &Dial| matches!(d.kind, DialKind::Number { .. });
    match (a.id.strip_suffix('X'), b.id.strip_suffix('Y')) {
        (Some(x), Some(y)) => !x.is_empty() && x == y && number(a) && number(b),
        _ => false,
    }
}

/// A pair's shared name and each axis's own: "Ball across" and "Ball down" are Ball, Across
/// and Down. Labels with nothing in common keep their whole labels.
fn pair_names(a: &str, b: &str) -> (String, [String; 2]) {
    let (wa, wb): (Vec<&str>, Vec<&str>) = (a.split_whitespace().collect(), b.split_whitespace().collect());
    let shared = wa.iter().zip(&wb).take_while(|(x, y)| x.eq_ignore_ascii_case(y)).count();
    let rest = |w: &[&str], whole: &str| {
        let r = w[shared..].join(" ");
        if r.is_empty() || shared == 0 {
            return whole.to_owned();
        }
        let mut c = r.chars();
        c.next().map_or(r.clone(), |f| f.to_uppercase().chain(c).collect())
    };
    let title = if shared == 0 { format!("{a} and {b}") } else { wa[..shared].join(" ") };
    (title, [rest(&wa, a), rest(&wb, b)])
}

fn fresh_seed() -> String {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.subsec_nanos())
        .unwrap_or(7);
    format!("s{nanos:x}")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn number(id: &str) -> Dial {
        let kind = DialKind::Number { min: 0., max: 1., step: 0.01, unit: None };
        Dial { id: id.into(), node: "n".into(), param: id.into(), label: id.into(), kind }
    }

    #[test]
    fn two_numbers_on_one_stem_make_a_pair() {
        assert!(pair(&number("ballX"), &number("ballY")));
        assert!(!pair(&number("ballY"), &number("ballX")));
        assert!(!pair(&number("ballX"), &number("moonY")));
        assert!(!pair(&number("X"), &number("Y")));
        let colour = Dial { kind: DialKind::Color, ..number("ballY") };
        assert!(!pair(&number("ballX"), &colour));
    }

    #[test]
    fn a_pair_is_named_by_what_its_labels_share() {
        let (title, axes) = pair_names("Ball across", "Ball down");
        assert_eq!((title.as_str(), axes), ("Ball", ["Across".to_owned(), "Down".to_owned()]));
        let (title, axes) = pair_names("Across", "Down");
        assert_eq!((title.as_str(), axes), ("Across and Down", ["Across".to_owned(), "Down".to_owned()]));
        // Labels that are the same keep their whole text rather than an empty name.
        let (_, axes) = pair_names("Ball", "Ball");
        assert_eq!(axes, ["Ball".to_owned(), "Ball".to_owned()]);
    }
}
