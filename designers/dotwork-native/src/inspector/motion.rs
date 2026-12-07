//! The Motion tab: how a canvas moves to a new station, the look's own states and inputs, and
//! Reduce Motion. `transition_rows` is the transition editor, which a timeline clip reuses.

use std::rc::Rc;

use gpui::{AnyElement, Context, SharedString, prelude::*};
use native_gpui::{ControlSize, native_button, native_segmented, native_switch};

use super::rows::{full, heading, line_row, number_row, rule, value_box};
use crate::model::{display_step, format_number, parse_number};
use crate::project::Project;
use crate::transition::{DURATION, Kind, MAX_BOUNCE, Transition, parse_ease};

/// What one step of the Bounce field changes it by.
const BOUNCE_STEP: f64 = 0.05;
/// What one step of the Duration field changes it by, in seconds.
const DURATION_STEP: f64 = 0.05;
/// The typed Ease box's width: room for four numbers.
const EASE_WIDTH: f32 = 150.;

impl Project {
    pub fn motion_tab(&mut self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let this = cx.entity().downgrade();
        let calm = this.clone();
        // Every edit goes through here: the next station change plays it.
        let set: SetTransition = Rc::new(move |f, cx| {
            this.update(cx, |p, cx| {
                f(&mut p.transition);
                cx.notify();
            })
            .ok();
        });
        let mut out = vec![rule(), heading("Transition")];
        out.extend(transition_rows("station", self.transition, DURATION, cx, set));
        out.extend(self.look_inputs(cx));
        let Some(board) = self.board() else { return out };
        let (board_id, is_calm) = (board.id, board.calm);
        out.extend([
            rule(),
            heading("Accessibility"),
            // The engine's calm mode is reduced motion: transitions land at once and ambient
            // motion stops. Apple's name for it, so it isn't confused with calm water.
            line_row(
                "reduce-motion",
                "Reduce Motion",
                native_switch("calm", is_calm)
                    .control_size(ControlSize::Small)
                    .on_change(move |on, _, cx| {
                        let on = *on;
                        calm.update(cx, |p, cx| p.set_calm(board_id, on, cx)).ok();
                    })
                    .into_any_element(),
            ),
        ]);
        out
    }

    /// The look's own inputs: a section per state layer, then its cues and drivers.
    pub fn look_inputs(&mut self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let this = cx.entity().downgrade();
        let mut out = Vec::new();
        let Some(board) = self.board() else { return out };
        let (board_id, look) = (board.id, board.look.clone());
        for (l, layer) in look.layers.iter().enumerate() {
            let this = this.clone();
            out.push(rule());
            out.push(heading(&layer.title));
            out.push(full(
                native_segmented(SharedString::from(format!("layer-{}", layer.id)), board.states.get(l).copied().unwrap_or(0))
                    .segments(layer.states.iter().map(|s| s.1.clone()))
                    .control_size(ControlSize::Small)
                    .on_change(move |i, _, cx| {
                        let i = *i;
                        this.update(cx, |p, cx| p.set_state(board_id, l, i, cx)).ok();
                    })
                    .into_any_element(),
            ));
        }
        if look.cues.is_empty() && look.drivers.is_empty() {
            return out;
        }
        out.push(rule());
        out.push(heading("Triggers"));
        for cue in &look.cues {
            let (this, id) = (this.clone(), cue.id.clone());
            out.push(line_row(
                &format!("cue-{}", cue.id),
                &cue.title,
                native_button(SharedString::from(format!("send-{}", cue.id)), "Send")
                    .control_size(ControlSize::Small)
                    .on_click(move |_, _, cx| {
                        let id = id.clone();
                        this.update(cx, |p, _| p.fire_cue(board_id, &id)).ok();
                    })
                    .into_any_element(),
            ));
        }
        for (d, driver) in look.drivers.iter().enumerate() {
            let (slide, typed) = (this.clone(), this.clone());
            let (min, max) = (driver.min, driver.max);
            let v = board.drivers.get(d).copied().unwrap_or(min);
            out.push(number_row(
                &format!("driver-{}", driver.id),
                &driver.title,
                v,
                (min, max),
                None,
                &format_number(v, display_step((min, max)), None),
                move |v, cx| {
                    slide.update(cx, |p, cx| p.set_driver(board_id, d, v, cx)).ok();
                },
                move |t, cx| {
                    if let Some(v) = parse_number(t) {
                        typed.update(cx, |p, cx| p.set_driver(board_id, d, v.clamp(min, max), cx)).ok();
                    }
                },
            ));
        }
        out
    }
}

/// Changes a transition in place.
pub(crate) type SetTransition = Rc<dyn Fn(&dyn Fn(&mut Transition), &mut gpui::App)>;

/// A transition's editor: its graph, Easing or Spring, Bounce or the typed Ease, and Duration
/// within `durations`. `key` keeps two editors on screen apart.
pub(crate) fn transition_rows(key: &str, t: Transition, durations: (f64, f64), cx: &gpui::App, set: SetTransition) -> Vec<AnyElement> {
    let mut out = vec![
        full({
            let set = set.clone();
            crate::curve_graph::graph(key, t, cx, move |ease, cx| set(&|t| t.ease = ease, cx))
        }),
        full({
            let set = set.clone();
            native_segmented(SharedString::from(format!("{key}-kind")), if t.kind == Kind::Easing { 0 } else { 1 })
                .segments(["Easing", "Spring"])
                .control_size(ControlSize::Small)
                .on_change(move |i, _, cx| {
                    let kind = if *i == 0 { Kind::Easing } else { Kind::Spring };
                    set(&|t| t.kind = kind, cx)
                })
                .into_any_element()
        }),
    ];
    match t.kind {
        Kind::Spring => out.push(number_row(
            &format!("{key}-bounce"),
            "Bounce",
            t.bounce,
            (0., MAX_BOUNCE),
            Some(BOUNCE_STEP),
            &format_number(t.bounce, BOUNCE_STEP, None),
            {
                let set = set.clone();
                move |v, cx| set(&|t| t.bounce = v, cx)
            },
            {
                let set = set.clone();
                move |text, cx| {
                    if let Some(v) = parse_number(text) {
                        set(&|t| t.bounce = v.clamp(0., MAX_BOUNCE), cx)
                    }
                }
            },
        )),
        Kind::Easing => out.push(line_row(&format!("{key}-ease"), "Ease", {
            let set = set.clone();
            value_box(&format!("{key}-ease"), &t.ease_text(), EASE_WIDTH, move |text, cx| {
                if let Some(ease) = parse_ease(text) {
                    set(&|t| t.ease = ease, cx)
                }
            })
        })),
    }
    out.push(number_row(
        &format!("{key}-duration"),
        "Duration",
        t.duration,
        durations,
        Some(DURATION_STEP),
        &format_number(t.duration, DURATION_STEP, Some("s")),
        {
            let set = set.clone();
            move |v, cx| set(&|t| t.duration = v, cx)
        },
        move |text, cx| {
            if let Some(v) = parse_number(text) {
                set(&|t| t.duration = v.clamp(durations.0, durations.1), cx)
            }
        },
    ));
    out
}
