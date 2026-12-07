//! The inspector: the selected canvas's dials (Style), its motion (Motion) and the assistant
//! (Assist), in a column GPUI draws over a native sidebar material.
//!
//! Layout, the same on every tab: the canvas header at one top inset, then sections with a
//! bold heading, separated by hairline rules. Numbers are full-width scrub fields: drag across
//! one to set it, click to type. Labels from the bundle show as written.

use gpui::{AnyElement, Context, IntoElement, ParentElement, SharedString, Styled, div, prelude::*, px};
use native_gpui::tokens::{SystemColor, system_color};
use native_gpui::{
    ButtonBezel, ControlSize, LabelAlign, native_button, native_label,
    native_segmented, native_switch, native_text_field,
};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

use serde_json::{Value, json};

use crate::model::{Dial, DialKind, display_step, format_number, hex, normalize_hex, parse_number};
use crate::assist::Sender;
use crate::{anim, color_picker, pad};
use crate::transition::{DURATION, Kind, MAX_BOUNCE, Transition, parse_ease};
use crate::{FRAMES, Project};

pub const MIN_WIDTH: f32 = 280.;
pub const MAX_WIDTH: f32 = 420.;
pub const DEFAULT_WIDTH: f32 = 300.;
const INSET: f32 = 16.;
/// A scrub field's corner radius.
const RADIUS: f32 = 5.;
const WIDTH_KEY: &str = "InspectorWidth";
/// Room for a load problem under the canvas's name: three lines of small text.
const PROBLEM_HEIGHT: f32 = 44.;
/// A pad is as tall as its canvas is, relative to its width, within these limits.
const PAD_ASPECT: (f32, f32) = (0.5, 1.);

impl Project {
    /// The column's width now: zero while hidden.
    pub fn inspector_px(&self) -> f32 {
        if self.inspector { self.inspector_width } else { 0. }
    }

    pub fn inspector_element(&mut self, top: gpui::Pixels, cx: &mut Context<Self>) -> AnyElement {
        DRAGGING.set(cx.has_active_drag());
        ORDER.with_borrow_mut(Vec::clear);
        // An open field takes focus as it's painted. Look at it once this frame is painted but
        // before AppKit draws, so a number never shows on the wrong side.
        if EDITING.with_borrow(Option::is_some) {
            cx.defer(watch_typing);
        }
        let width = self.inspector_px();
        let mut column = div()
            .absolute()
            .top_0()
            .right_0()
            .bottom_0()
            .w(px(width))
            .flex()
            .flex_col()
            .border_l_1()
            .border_color(system_color(SystemColor::Separator))
            .child(div().absolute().inset_0().child(native_gpui::material("inspector-bg", native_gpui::Material::Sidebar)));
        if !self.inspector {
            return column.into_any_element();
        }

        let body = match self.selected {
            None => vec![
                div()
                    .size_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .px(px(INSET))
                    .child(
                        native_label("no-selection", "No Selection")
                            .font_size(px(13.))
                            .color(SystemColor::SecondaryLabel)
                            .align(LabelAlign::Center),
                    )
                    .into_any_element(),
            ],
            Some(i) if self.boards[i].stage.is_none() => vec![self.canvas_header(cx), self.no_project(self.boards[i].id, cx)],
            Some(_) => {
                let mut body = vec![self.canvas_header(cx)];
                body.extend(match self.tab {
                    0 => self.style_tab(cx),
                    1 => self.motion_tab(cx),
                    _ => self.assist_tab(cx),
                });
                body
            }
        };
        // The scroll area runs the full height and pads its content instead, so rows scroll up under
        // the toolbar the way the canvas sits under it, rather than stopping at its edge.
        column = column.child(div().id("inspector-scroll").flex_1().overflow_y_scroll().pt(top).pb(px(24.)).children(body));
        if self.tab == 2 && self.stage().is_some() {
            column = column.child(self.ask_field(cx));
        }

        // The leading edge drags to resize, like a split view's divider.
        column = column.child(
            div()
                .id("inspector-edge")
                .absolute()
                .top_0()
                .bottom_0()
                .left(px(-3.))
                .w(px(6.))
                .cursor_col_resize()
                .on_mouse_down(gpui::MouseButton::Left, cx.listener(|this, _: &gpui::MouseDownEvent, _, cx| {
                    this.resizing = true;
                    cx.stop_propagation();
                })),
        );
        column.into_any_element()
    }

    /// Called from the window's mouse moves while the edge is held.
    pub fn drag_inspector(&mut self, window_width: f32, x: f32, cx: &mut Context<Self>) {
        self.inspector_width = (window_width - x).clamp(MIN_WIDTH, MAX_WIDTH).round();
        cx.notify();
    }

    pub fn end_inspector_drag(&mut self) {
        if std::mem::take(&mut self.resizing) {
            save_width(self.inspector_width);
        }
    }

    // MARK: Pieces

    /// What an empty canvas's inspector shows: a way to load a project.
    fn no_project(&mut self, board: u64, cx: &mut Context<Self>) -> AnyElement {
        let this = cx.entity().downgrade();
        div()
            .flex()
            .flex_col()
            .items_center()
            .gap_3()
            .pt(px(48.))
            .px(px(INSET))
            .child(
                native_label("no-project", "No Project")
                    .font_size(px(13.))
                    .color(SystemColor::SecondaryLabel)
                    .align(LabelAlign::Center),
            )
            .child(native_button("inspector-load", "Load Project…").on_click(move |_, _, cx| {
                this.update(cx, |p, cx| p.choose_project(board, cx)).ok();
            }))
            .into_any_element()
    }

    /// Two dials that make one position, like a ball's across and down: both numbers side by
    /// side over a pad to drag the point on. One drag is one undo step for both.
    fn pad_row(&self, board: u64, across: &Dial, x: Option<f64>, down: &Dial, y: Option<f64>, aspect: f32, cx: &mut Context<Self>) -> AnyElement {
        let axis = |d: &Dial, v: Option<f64>| match &d.kind {
            DialKind::Number { min, max, step, .. } => pad::Axis { value: v.unwrap_or(*min), min: *min, max: *max, step: *step },
            _ => pad::Axis { value: 0., min: 0., max: 1., step: 0.01 },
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
            .pb(px(6.))
            .flex()
            .flex_col()
            .gap(px(6.))
            .child(div().flex().gap(px(6.)).child(field(0, across, ax)).child(field(1, down, ay)))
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

    /// The selected canvas: its name, which can be edited, and its frame.
    fn canvas_header(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let i = self.selected.expect("header only with a selection");
        let board = &self.boards[i];
        let id = board.id;
        // A load that failed over a running canvas leaves it running; this is where it says so.
        let problem = board.problem.clone().filter(|_| board.stage.is_some());
        let (w, h) = (board.world[2], board.world[3]);
        let frame = FRAMES
            .iter()
            .find(|f| f.2 == w && f.3 == h)
            .map_or_else(|| format!("{w:.0} × {h:.0}"), |f| format!("{} · {w:.0} × {h:.0}", f.0));
        let this = cx.entity().downgrade();
        div()
            .px(px(INSET))
            .pt(px(INSET))
            .pb(px(12.))
            .flex()
            .flex_col()
            .gap(px(2.))
            .child(
                div().h(px(24.)).child(
                    native_text_field(("canvas-name", board.id as usize), &board.title)
                        .borderless()
                        .font_size(15.)
                        .stretch()
                        .on_submit(move |text, _, cx| {
                            let name = text.trim().to_owned();
                            this.update(cx, |p, cx| {
                                if let (Some(i), false) = (p.index_of(id), name.is_empty()) {
                                    if p.boards[i].title != name {
                                        p.rename(i, name, cx);
                                    }
                                }
                            })
                            .ok();
                        }),
                ),
            )
            .child(
                div().child(
                    native_label("canvas-frame", &frame).font_size(px(11.)).color(SystemColor::SecondaryLabel),
                ),
            )
            .children(problem.map(|problem| {
                div().w_full().h(px(PROBLEM_HEIGHT)).child(
                    native_label("canvas-problem", &problem).font_size(px(11.)).color(SystemColor::SecondaryLabel).wraps(true),
                )
            }))
            .into_any_element()
    }

    fn style_tab(&mut self, cx: &mut Context<Self>) -> Vec<AnyElement> {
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
                                .gap(px(6.))
                                .child(color_picker::swatch(&dial.id, rgb))
                                .child(value_box(&format!("hex-{}", dial.id), &text.to_uppercase(), 80., move |t, cx| {
                                    if let Some(h) = normalize_hex(t) {
                                        set(json!(h), cx);
                                    }
                                }))
                                .into_any_element(),
                        );
                        match color_picker::picker(&dial.id, rgb, move |h, cx| set_pick(json!(h), cx)) {
                            Some(picker) => div().child(row).child(div().px(px(INSET)).pb(px(8.)).child(picker)).into_any_element(),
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
                                .gap(px(4.))
                                .child(value_box(&format!("seed-{}", dial.id), &text, 110., move |t, cx| {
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
                                        .square(24.)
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

    fn motion_tab(&mut self, cx: &mut Context<Self>) -> Vec<AnyElement> {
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
    fn look_inputs(&mut self, cx: &mut Context<Self>) -> Vec<AnyElement> {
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

    /// Put state layer `layer` of the canvas with id `board` in its state number `state`.
    fn set_state(&mut self, board: u64, layer: usize, state: usize, cx: &mut Context<Self>) {
        let Some(b) = self.index_of(board).map(|i| &mut self.boards[i]) else { return };
        let (Some(slot), Some(l)) = (b.states.get_mut(layer), b.look.layers.get(layer)) else { return };
        let Some((state_id, _)) = l.states.get(state) else { return };
        *slot = state;
        if let Some(stage) = &b.stage {
            let mut stage = stage.borrow_mut();
            if let Err(e) = stage.player.set_states(&[(l.id.as_str(), state_id.as_str())]) {
                eprintln!("{}: {e}", l.id);
            }
            stage.touch();
        }
        cx.notify();
    }

    /// Hold driver number `driver` of the canvas with id `board` at `v`.
    fn set_driver(&mut self, board: u64, driver: usize, v: f64, cx: &mut Context<Self>) {
        let Some(b) = self.index_of(board).map(|i| &mut self.boards[i]) else { return };
        let (Some(slot), Some(d)) = (b.drivers.get_mut(driver), b.look.drivers.get(driver)) else { return };
        *slot = v;
        if let Some(stage) = &b.stage {
            let mut stage = stage.borrow_mut();
            if let Err(e) = stage.player.set_driver(&d.id, v) {
                eprintln!("{}: {e}", d.id);
            }
            stage.touch();
        }
        cx.notify();
    }

    /// Fire cue `cue` on the canvas with id `board`.
    fn fire_cue(&mut self, board: u64, cue: &str) {
        let Some(stage) = self.index_of(board).and_then(|i| self.boards[i].stage.clone()) else { return };
        let mut stage = stage.borrow_mut();
        if let Err(e) = stage.player.fire_cue(cue) {
            eprintln!("{cue}: {e}");
        }
        stage.touch();
    }

    /// Turn the canvas with id `board`'s Reduce Motion on or off.
    fn set_calm(&mut self, board: u64, on: bool, cx: &mut Context<Self>) {
        let Some(b) = self.index_of(board).map(|i| &mut self.boards[i]) else { return };
        b.calm = on;
        if let Some(stage) = &b.stage {
            let mut stage = stage.borrow_mut();
            stage.player.set_calm(on);
            stage.touch();
        }
        cx.notify();
    }

    fn assist_tab(&mut self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let Some(i) = self.selected else { return Vec::new() };
        let assist = &self.boards[i].assist;
        let mut out = vec![rule()];
        if assist.thread.is_empty() && assist.looks.is_empty() {
            out.push(
                div()
                    .px(px(INSET))
                    .pt(px(28.))
                    .flex()
                    .justify_center()
                    .text_size(px(13.))
                    .text_color(system_color(SystemColor::SecondaryLabel))
                    .child("Ask Claude to change this canvas.")
                    .into_any_element(),
            );
            return out;
        }

        let mut thread = div().px(px(INSET)).pt(px(12.)).flex().flex_col().gap(px(10.));
        for m in &assist.thread {
            thread = thread.child(match m.from {
                Sender::You => div()
                    .flex()
                    .justify_end()
                    .child(
                        div()
                            .max_w(px(220.))
                            .px(px(10.))
                            .py(px(6.))
                            .rounded(px(13.))
                            .bg(system_color(SystemColor::ControlAccent))
                            .text_size(px(13.))
                            .text_color(gpui::white())
                            .child(m.text.clone()),
                    )
                    .into_any_element(),
                Sender::Claude => div()
                    .flex()
                    .flex_col()
                    .gap(px(2.))
                    .child(
                        div()
                            .text_size(px(11.))
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(system_color(SystemColor::SecondaryLabel))
                            .child("Claude"),
                    )
                    .child(div().text_size(px(13.)).text_color(system_color(SystemColor::Label)).child(m.text.clone()))
                    .into_any_element(),
                Sender::App => div()
                    .mt(px(-6.))
                    .flex()
                    .justify_end()
                    .text_size(px(11.))
                    .text_color(system_color(SystemColor::TertiaryLabel))
                    .child(m.text.clone())
                    .into_any_element(),
            });
        }
        out.push(thread.into_any_element());
        if !assist.looks.is_empty() {
            out.push(self.looks(i, cx));
        }
        out
    }

    /// The looks Claude staged: pick one to see it on the canvas, then keep it or dismiss them all.
    fn looks(&self, i: usize, cx: &mut Context<Self>) -> AnyElement {
        let this = cx.entity().downgrade();
        let assist = &self.boards[i].assist;
        let look = &self.boards[i].look;
        let dial_name = |id: &str| look.dial(id).map_or(id.to_owned(), |d| d.label.clone());
        let dismiss = this.clone();
        let mut panel = div()
            .mx(px(INSET))
            .mt(px(12.))
            .p(px(8.))
            .rounded(px(9.))
            .bg(system_color(SystemColor::QuinarySystemFill))
            .flex()
            .flex_col()
            .gap(px(4.))
            .child(
                div()
                    .pl(px(4.))
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_size(px(12.))
                            .font_weight(gpui::FontWeight::BOLD)
                            .text_color(system_color(SystemColor::Label))
                            .child("Looks"),
                    )
                    .child(
                        native_button("looks-dismiss", "Dismiss")
                            .bezel_style(ButtonBezel::Toolbar)
                            .border_on_hover(true)
                            .control_size(ControlSize::Small)
                            .on_click(move |_, _, cx| {
                                dismiss.update(cx, |p, cx| p.dismiss_looks(cx)).ok();
                            }),
                    ),
            );
        for (k, look) in assist.looks.iter().enumerate() {
            let showing = assist.previewing == Some(k);
            let letter = char::from(b'A' + (k as u8 % 26)).to_string();
            let mut names: Vec<String> = look.set.iter().take(3).map(|(id, _)| dial_name(id)).collect();
            if look.set.len() > 3 {
                names.push(format!("{} more", look.set.len() - 3));
            }
            let toggle = this.clone();
            let check = showing
                .then(|| {
                    let color = native_gpui::tokens::SymbolColor::Hierarchical(SystemColor::ControlAccent);
                    native_gpui::tokens::sf_symbol_colored("checkmark", px(11.), gpui::FontWeight::SEMIBOLD, &color)
                })
                .flatten();
            panel = panel.child(
                div()
                    .id(("look", k))
                    .p(px(6.))
                    .rounded(px(6.))
                    .flex()
                    .gap(px(8.))
                    .when(showing, |d| d.bg(system_color(SystemColor::UnemphasizedSelectedContentBackground)))
                    .hover(|d| d.bg(system_color(SystemColor::QuaternarySystemFill)))
                    .on_click(move |_, _, cx| {
                        toggle.update(cx, |p, cx| p.preview_look((!showing).then_some(k), cx)).ok();
                    })
                    .child(
                        div()
                            .flex_none()
                            .size(px(18.))
                            .rounded_full()
                            .flex()
                            .items_center()
                            .justify_center()
                            .text_size(px(10.))
                            .font_weight(gpui::FontWeight::BOLD)
                            .bg(system_color(if showing { SystemColor::ControlAccent } else { SystemColor::TertiarySystemFill }))
                            .text_color(if showing { gpui::white() } else { system_color(SystemColor::SecondaryLabel) })
                            .child(letter),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap(px(1.))
                            .child(
                                div()
                                    .text_size(px(13.))
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(system_color(SystemColor::Label))
                                    .child(look.label.clone()),
                            )
                            .when(!look.rationale.is_empty(), |d| {
                                d.child(
                                    div()
                                        .text_size(px(12.))
                                        .text_color(system_color(SystemColor::SecondaryLabel))
                                        .child(look.rationale.clone()),
                                )
                            })
                            .child(
                                div()
                                    .text_size(px(11.))
                                    .text_color(system_color(SystemColor::TertiaryLabel))
                                    .child(names.join(" · ")),
                            ),
                    )
                    .child(div().flex_none().w(px(12.)).pt(px(3.)).children(check.map(|c| c.img()))),
            );
        }
        if assist.previewing.is_some() {
            let keep = this.clone();
            panel = panel.child(
                div().flex().justify_end().pt(px(4.)).child(
                    native_button("looks-keep", "Keep")
                        .control_size(ControlSize::Small)
                        .on_click(move |_, _, cx| {
                            keep.update(cx, |p, cx| p.keep_look(cx)).ok();
                        }),
                ),
            );
        }
        panel.into_any_element()
    }

    /// The field for asking Claude, pinned under the Assist tab's scroll.
    fn ask_field(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let draft = self.selected.map(|i| self.boards[i].assist.draft.clone()).unwrap_or_default();
        let this = cx.entity().downgrade();
        let edit = this.clone();
        div()
            .flex_none()
            .border_t_1()
            .border_color(system_color(SystemColor::Separator))
            .px(px(INSET))
            .py(px(12.))
            .child(
                // A borderless field in a filled, rounded box, like the inspector's value fields.
                div()
                    .h(px(28.))
                    .px(px(10.))
                    .rounded(px(14.))
                    .bg(system_color(SystemColor::TertiarySystemFill))
                    .flex()
                    .items_center()
                    .child(div().flex_1().relative().top(px(ASK_NUDGE)).ml(px(-3.)).child(
                native_text_field("ask-field", &draft)
                    .placeholder("Ask Claude")
                    .borderless()
                    .font_size(13.)
                    .stretch()
                    .on_change(move |t, _, cx| {
                        let t = t.clone();
                        edit.update(cx, |p, _| {
                            if let Some(i) = p.selected {
                                p.boards[i].assist.draft = t;
                            }
                        })
                        .ok();
                    })
                    .on_submit(move |text, _, cx| {
                        let text = text.trim().to_owned();
                        if !text.is_empty() {
                            this.update(cx, |p, cx| p.send_ask(text, cx)).ok();
                        }
                    }),
                    )),
            )
            .into_any_element()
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
            Some(0.05),
            &format_number(t.bounce, 0.05, None),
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
            value_box(&format!("{key}-ease"), &t.ease_text(), 150., move |text, cx| {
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
        Some(0.05),
        &format_number(t.duration, 0.05, Some("s")),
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

/// A section's bold title.
pub(crate) fn heading(title: &str) -> AnyElement {
    div()
        .px(px(INSET))
        .pt(px(12.))
        .pb(px(8.))
        .child(
            native_label(SharedString::from(format!("heading-{title}")), title)
                .font_size(px(12.))
                .weight(gpui::FontWeight::BOLD),
        )
        .into_any_element()
}

/// A hairline between sections.
pub(crate) fn rule() -> AnyElement {
    div().mx(px(INSET)).mt(px(8.)).h(px(1.)).bg(system_color(SystemColor::Separator)).into_any_element()
}

/// A control the column's full width.
pub(crate) fn full(control: AnyElement) -> AnyElement {
    div().px(px(INSET)).pb(px(6.)).child(control).into_any_element()
}

fn name(key: &str, label: &str) -> AnyElement {
    // Single line: a wrapping label has no width of its own inside a flexible row. Number
    // rows give the name the whole line, so it only shares space in one-line rows.
    native_label(SharedString::from(format!("name-{key}")), label).font_size(px(12.)).into_any_element()
}

/// Name on the leading side, a compact control on the trailing side, one line.
pub(crate) fn line_row(key: &str, label: &str, control: AnyElement) -> AnyElement {
    div()
        .px(px(INSET))
        .pb(px(8.))
        .flex()
        .items_center()
        .gap(px(8.))
        .child(div().flex_1().min_w_0().child(name(key, label)))
        .child(div().flex_none().child(control))
        .into_any_element()
}

/// A number as one full-width field: name, value. Drag across it to scrub, click to type.
#[allow(clippy::too_many_arguments)]
pub(crate) fn number_row(
    key: &str,
    label: &str,
    value: f64,
    range: (f64, f64),
    step: Option<f64>,
    shown: &str,
    on_slide: impl Fn(f64, &mut gpui::App) + 'static,
    on_type: impl Fn(&str, &mut gpui::App) + 'static,
) -> AnyElement {
    div()
        .px(px(INSET))
        .pb(px(6.))
        .child(scrub_field(key, label, value, range, step, shown, on_slide, on_type))
        .into_any_element()
}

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
    static SCRUBBING: RefCell<Option<String>> = const { RefCell::new(None) };
    static DRAGGING: Cell<bool> = const { Cell::new(false) };
    static PULL: Cell<Pull> = Cell::new(Pull::default());
    /// The field under the pointer.
    static HOVER: RefCell<Option<String>> = const { RefCell::new(None) };
    /// Each field's bounds as last painted, for where a click lands.
    static BOUNDS: RefCell<std::collections::HashMap<String, gpui::Bounds<gpui::Pixels>>> = RefCell::new(Default::default());
    /// Where each field's name and number were painted, left and right in window points, so the
    /// handle can fade where it crosses them.
    static TEXT: RefCell<std::collections::HashMap<String, [(f32, f32); 2]>> = RefCell::new(Default::default());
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

/// Sits a borderless field's text on the middle of the ask box.
const ASK_NUDGE: f32 = 3.;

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
fn scrub_field(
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

/// Applies typed text to whatever a field edits.
type Apply = Rc<dyn Fn(&str, &mut gpui::App)>;

/// What typing into a field applies, and what's typed so far.
struct Draft {
    key: String,
    text: Option<String>,
    apply: Apply,
    /// It has had focus, so losing it means someone left.
    focused: bool,
}

thread_local! {
    /// The value being typed into, by key. Only one field edits at a time, and the rows are built
    /// by free functions, so it lives here rather than threaded through every row.
    static EDITING: RefCell<Option<String>> = const { RefCell::new(None) };
    static DRAFT: RefCell<Option<Draft>> = const { RefCell::new(None) };
    /// Value fields in the order they're drawn, for Tab.
    static ORDER: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
}

/// Open `key` for typing, or close the open field. Leaving a field for another applies what was
/// typed in it, as Tab and a click elsewhere do in any Mac form.
fn set_editing(key: Option<String>, cx: &mut gpui::App) {
    if let Some(draft) = DRAFT.take() {
        if key.as_deref() == Some(draft.key.as_str()) {
            DRAFT.set(Some(draft));
        } else if let Some(text) = &draft.text {
            (draft.apply)(text, cx);
        }
    }
    EDITING.with_borrow_mut(|e| *e = key);
    crate::with_project(cx, |_, cx| cx.notify());
}

/// Apply what's typed in the open field and close it, as when the selection moves on.
pub fn end_typing(cx: &mut gpui::App) {
    if EDITING.with_borrow(Option::is_some) {
        set_editing(None, cx);
    }
}

/// Close the open field and drop what's typed in it, as when what it edited is gone.
pub fn discard_typing(cx: &mut gpui::App) {
    DRAFT.set(None);
    end_typing(cx);
}

/// Whether someone is typing in a text field in any of the app's windows.
pub fn is_typing() -> bool {
    typing_field().is_some()
}

/// A click outside the open field: apply what's typed, close it, and give the keyboard back.
pub fn click_outside_field(window: &mut gpui::Window, cx: &mut gpui::App) {
    if EDITING.with_borrow(Option::is_some) {
        set_editing(None, cx);
        native_gpui::focus_gpui(window);
    }
}

/// Close the open field without applying anything more, and give the keyboard back to the app.
fn close_field(window: &mut gpui::Window, cx: &mut gpui::App) {
    DRAFT.set(None);
    set_editing(None, cx);
    native_gpui::focus_gpui(window);
}

/// The text field for typing a value: Return applies it, Escape leaves it as it was, Tab and
/// Shift-Tab apply it and move to the next or previous field.
fn edit_field(key: &str, shown: &str, font: f32, apply: Apply) -> AnyElement {
    // NativeGPUI sets a field back to the text it's given, so give it what's been typed.
    let text = DRAFT.with_borrow_mut(|d| match d {
        Some(d) if d.key == key => {
            d.apply = apply.clone();
            d.text.clone()
        }
        _ => {
            *d = Some(Draft { key: key.to_owned(), text: None, apply: apply.clone(), focused: false });
            None
        }
    });
    let text = text.as_deref().unwrap_or(shown);
    // Return or Tab on text nobody changed isn't an edit. Applying it would write the rounded
    // number on screen over the exact value behind it.
    let apply: Apply = {
        let shown = shown.to_owned();
        Rc::new(move |text, cx| {
            if text != shown {
                apply(text, cx)
            }
        })
    };
    let (submit, tabbed, from) = (apply.clone(), apply, key.to_owned());
    native_text_field(SharedString::from(format!("edit-{key}")), text)
        .borderless()
        .font_size(font)
        .stretch()
        .editing(0..text.encode_utf16().count())
        .on_change(|t, _, _| {
            DRAFT.with_borrow_mut(|d| {
                if let Some(d) = d {
                    d.text = Some(t.clone());
                }
            })
        })
        .on_submit(move |t, window, cx| {
            DRAFT.set(None);
            submit(t, cx);
            close_field(window, cx);
        })
        .on_cancel(|_, window, cx| close_field(window, cx))
        .on_command(&["insertTab:", "insertBacktab:"], move |command, t, window, cx| {
            DRAFT.set(None);
            tabbed(t, cx);
            let forward = command == "insertTab:";
            let next = ORDER.with_borrow(|o| {
                let i = o.iter().position(|k| *k == from)?;
                if forward { o.get(i + 1).cloned() } else { i.checked_sub(1).and_then(|i| o.get(i).cloned()) }
            });
            match next {
                Some(next) => set_editing(Some(next), cx),
                None => close_field(window, cx),
            }
        })
        .into_any_element()
}

/// Runs after each frame with a field open. NativeGPUI's text field has no alignment, so a
/// number's field is right-aligned here, before AppKit first draws it. A field that had focus
/// and lost it (a click elsewhere) closes, applying what was typed.
fn watch_typing(cx: &mut gpui::App) {
    let Some(key) = EDITING.with_borrow(Clone::clone) else { return };
    match typing_field() {
        Some(field) => {
            if key.starts_with("value-") {
                right_align(&field);
            }
            DRAFT.with_borrow_mut(|d| {
                if let Some(d) = d {
                    d.focused = true;
                }
            });
        }
        None => {
            if DRAFT.with_borrow(|d| d.as_ref().is_some_and(|d| d.focused)) {
                set_editing(None, cx);
            }
        }
    }
}

/// The text field being typed into, in any of the app's windows.
fn typing_field() -> Option<objc2::rc::Retained<objc2_app_kit::NSTextField>> {
    use objc2_app_kit::{NSApplication, NSTextField, NSTextView};
    let mtm = objc2_foundation::MainThreadMarker::new()?;
    // Other windows can hold text views of their own as first responder, so match on the
    // field the editor serves.
    NSApplication::sharedApplication(mtm).windows().iter().find_map(|w| {
        let editor = w.firstResponder()?.downcast::<NSTextView>().ok().filter(|e| e.isFieldEditor())?;
        let field: Option<objc2::rc::Retained<objc2::runtime::AnyObject>> = unsafe { objc2::msg_send![&*editor, delegate] };
        field?.downcast::<NSTextField>().ok()
    })
}

fn right_align(field: &objc2_app_kit::NSTextField) {
    use objc2_app_kit::NSTextAlignment;
    // A field mid-edit ignores a new alignment, and AppKit lays out the editor as editing
    // begins. So stop, align, and start again. Nothing's typed yet, so stopping loses nothing,
    // and `selectText` selects it all, as `editing` did.
    if field.alignment() != NSTextAlignment::Right {
        field.abortEditing();
        field.setAlignment(NSTextAlignment::Right);
        // SAFETY: main thread; a nil sender is allowed.
        unsafe { field.selectText(None) };
    }
}

/// A value at rest: a filled box. A click turns it into a field with the text selected.
pub(crate) fn value_box(key: &str, shown: &str, width: f32, on_type: impl Fn(&str, &mut gpui::App) + 'static) -> AnyElement {
    ORDER.with_borrow_mut(|o| o.push(key.to_owned()));
    let base = div()
        .flex_none()
        .w(px(width))
        .h(px(22.))
        .px(px(6.))
        .flex()
        .items_center()
        .rounded(px(5.))
        .bg(system_color(SystemColor::TertiarySystemFill));
    if EDITING.with_borrow(|e| e.as_deref() == Some(key)) {
        // The field's own text inset sits its glyphs higher and further in than the resting text;
        // these offsets put them where the resting text was, so nothing moves on click.
        return base
            .child(div().flex_1().relative().top(px(4.)).mr(px(-2.)).ml(px(-3.)).child(edit_field(key, shown, 12., Rc::new(on_type))))
            .into_any_element();
    }
    let key = key.to_owned();
    base.id(SharedString::from(format!("box-{key}")))
        .cursor_text()
        .on_click(move |_, _, cx| set_editing(Some(key.clone()), cx))
        .child(div().w_full().text_size(px(12.)).text_color(system_color(SystemColor::Label)).child(shown.to_owned()))
        .into_any_element()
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

/// The inspector width someone last dragged to, or the default.
pub fn saved_width() -> f32 {
    use objc2_foundation::{NSString, NSUserDefaults};
    let v = NSUserDefaults::standardUserDefaults().doubleForKey(&NSString::from_str(WIDTH_KEY)) as f32;
    if v >= MIN_WIDTH && v <= MAX_WIDTH { v } else { DEFAULT_WIDTH }
}

fn save_width(width: f32) {
    use objc2_foundation::{NSString, NSUserDefaults};
    NSUserDefaults::standardUserDefaults().setDouble_forKey(width as f64, &NSString::from_str(WIDTH_KEY));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn number(id: &str) -> Dial {
        let kind = DialKind::Number { min: 0., max: 1., step: 0.01, unit: None };
        Dial { id: id.into(), node: "n".into(), param: id.into(), label: id.into(), kind }
    }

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
