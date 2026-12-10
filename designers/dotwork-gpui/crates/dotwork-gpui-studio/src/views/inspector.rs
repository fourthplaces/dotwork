//! Right Inspector column (Style | Motion | Assist tabs).
//!
//! Uses `.pc`-compiled `Tokens` and `BadgePill` plus DialKit-style interactive scrub fields,
//! inline color swatches, spring/easing curve graph, cues, and Assist staged looks.

use dotwork_studio_machine::{
    Artboard, CanvasEvent, CurveKind, DesignerEvent, DialKind, DialModel, DotworkEvent,
    InspectorTab, SelectionEvent, StageEvent, WorkspaceEvent, selectors,
};
use gpui::{
    Context, FontWeight, InteractiveElement, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, div, prelude::FluentBuilder, px, relative, rgba,
};
use serde_json::json;

use crate::pc::primitives::{BadgePill, BadgePillTone};
use crate::pc::Tokens;
use crate::views::root::DotworkStudioView;

const SWATCH_PALETTE: &[(&str, u32)] = &[
    ("#38bdf8", 0x38bdf8ff),
    ("#818cf8", 0x818cf8ff),
    ("#6ee7b7", 0x6ee7b7ff),
    ("#fbbf24", 0xfbbf24ff),
    ("#f43f5e", 0xf43f5eff),
    ("#c084fc", 0xc084fcff),
    ("#f3f2ed", 0xf3f2edff),
    ("#101217", 0x101217ff),
];

pub fn render_inspector(
    view: &DotworkStudioView,
    tokens: Tokens,
    cx: &mut Context<DotworkStudioView>,
) -> impl IntoElement {
    let state = view.machine.state();
    let tab = state.workspace.inspector_tab;
    let width = state.workspace.inspector_width;
    let board = selectors::selected_board(state).cloned();
    let light = state.workspace.light_theme;
    let open_color = state.selection.open_color_dial.clone();

    div()
        .w(px(width))
        .h_full()
        .flex()
        .flex_col()
        .bg(tokens.panel)
        .border_l_1()
        .border_color(tokens.border)
        // Top Segmented Tab Bar (Style | Motion | Assist)
        .child(
            div()
                .p(tokens.space03)
                .border_b_1()
                .border_color(tokens.border)
                .flex()
                .gap(px(4.0))
                .children([
                    ("Style", InspectorTab::Style),
                    ("Motion", InspectorTab::Motion),
                    ("Assist", InspectorTab::Assist),
                ]
                .into_iter()
                .map(|(label, t)| {
                    let active = tab == t;
                    div()
                        .id(SharedString::from(format!("insp-tab-{label}")))
                        .flex_1()
                        .py(px(6.0))
                        .rounded(tokens.radius_sm)
                        .flex()
                        .justify_center()
                        .cursor_pointer()
                        .text_size(px(12.0))
                        .font_weight(if active {
                            FontWeight::SEMIBOLD
                        } else {
                            FontWeight::NORMAL
                        })
                        .when(active, |el| el.bg(tokens.tint_active).text_color(tokens.ink))
                        .when(!active, |el| {
                            el.text_color(tokens.muted)
                                .hover(|s| s.bg(tokens.tint_hover).text_color(tokens.ink))
                        })
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.dispatch(
                                DotworkEvent::Workspace(WorkspaceEvent::InspectorTabSelected(t)),
                                cx,
                            );
                        }))
                        .child(label)
                })),
        )
        // Body
        .child(match board {
            None => div()
                .flex_1()
                .flex()
                .items_center()
                .justify_center()
                .text_size(px(12.5))
                .text_color(tokens.muted)
                .child("No Selection")
                .into_any_element(),
            Some(board) => {
                let header = div()
                    .px(tokens.space04)
                    .py(tokens.space03)
                    .border_b_1()
                    .border_color(tokens.border)
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(2.0))
                            .child(
                                div()
                                    .text_size(px(13.0))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(tokens.ink)
                                    .child(board.title.clone()),
                            )
                            .child(
                                div()
                                    .text_size(px(11.0))
                                    .text_color(tokens.muted)
                                    .child(format!(
                                        "{} × {} · {}",
                                        board.width as u32,
                                        board.height as u32,
                                        board.engine.badge()
                                    )),
                            ),
                    )
                    .child(
                        BadgePill::new(tokens)
                            .light(light)
                            .tone(BadgePillTone::Slot)
                            .children(format!("{} edits", board.overrides.len())),
                    );

                let content = match tab {
                    InspectorTab::Style => render_style_tab(&board, open_color, tokens, cx).into_any_element(),
                    InspectorTab::Motion => render_motion_tab(view, &board, tokens, cx).into_any_element(),
                    InspectorTab::Assist => render_assist_tab(&board, tokens, cx).into_any_element(),
                };

                div()
                    .flex_1()
                    .flex()
                    .flex_col()
                    .overflow_hidden()
                    .child(header)
                    .child(content)
                    .into_any_element()
            }
        })
}

fn render_style_tab(
    board: &Artboard,
    open_color: Option<String>,
    tokens: Tokens,
    cx: &mut Context<DotworkStudioView>,
) -> impl IntoElement {
    let bid = board.id;
    let groups = selectors::grouped_dials(board);
    let owned_groups: Vec<(String, Vec<DialModel>)> = groups
        .into_iter()
        .map(|(g, list)| (g, list.into_iter().cloned().collect()))
        .collect();

    let mut group_elements = Vec::new();
    for (group_name, dials) in owned_groups {
        let mut dial_rows = Vec::new();
        for dial in dials {
            let cur = board
                .effective_dial_value(&dial.id)
                .unwrap_or_else(|| dial.default.clone());
            let is_overridden = board.overrides.contains_key(&dial.id);
            dial_rows.push(render_dial_row(
                bid,
                dial,
                cur,
                is_overridden,
                &open_color,
                tokens,
                cx,
            ));
        }
        group_elements.push(
            div()
                .flex()
                .flex_col()
                .gap(tokens.space02)
                .child(
                    div()
                        .text_size(px(10.5))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(tokens.muted)
                        .child(group_name.to_uppercase()),
                )
                .children(dial_rows),
        );
    }

    div()
        .id("insp-style-scroll")
        .flex_1()
        .overflow_hidden()
        .p(tokens.space04)
        .flex()
        .flex_col()
        .gap(tokens.space04)
        .when(group_elements.is_empty(), |el| {
            el.child(
                div()
                    .text_size(px(12.0))
                    .text_color(tokens.muted)
                    .child("This look exposes no editable dials."),
            )
        })
        .children(group_elements)
}

fn render_dial_row(
    bid: u64,
    dial: DialModel,
    current: serde_json::Value,
    is_overridden: bool,
    open_color: &Option<String>,
    tokens: Tokens,
    cx: &mut Context<DotworkStudioView>,
) -> gpui::AnyElement {
    let did = dial.id.clone();
    match &dial.kind {
        DialKind::Number { min, max, step, .. } => {
            let val = current.as_f64().unwrap_or(*min);
            let frac = (((val - min) / (max - min).max(0.0001)).clamp(0.0, 1.0)) as f32;
            let formatted = dial.format_number(val);
            let step_val = (*step).max((*max - *min) / 20.0);
            let dec_val = dial.snap_and_clamp(val - step_val);
            let inc_val = dial.snap_and_clamp(val + step_val);
            let mid_val = dial.snap_and_clamp(min + (max - min) * 0.5);
            let did_dec = did.clone();
            let did_inc = did.clone();
            let did_reset = did.clone();
            let did_clip = did.clone();
            let clip_to = dial.snap_and_clamp((val + (max - min) * 0.35).min(*max));

            div()
                .flex()
                .flex_col()
                .gap(px(4.0))
                // DialKit-style filled scrub bar (name left, value right, filled progress behind)
                .child(
                    div()
                        .relative()
                        .h(px(26.0))
                        .w_full()
                        .rounded(tokens.radius_sm)
                        .overflow_hidden()
                        .bg(tokens.surface)
                        .border_1()
                        .border_color(if is_overridden {
                            tokens.accent_border
                        } else {
                            tokens.border
                        })
                        // Progress fill
                        .child(
                            div()
                                .absolute()
                                .left_0()
                                .top_0()
                                .bottom_0()
                                .w(relative(frac))
                                .bg(tokens.accent_soft),
                        )
                        // Interactive overlay row (- / label / value / +)
                        .child(
                            div()
                                .relative()
                                .size_full()
                                .px(px(8.0))
                                .flex()
                                .items_center()
                                .justify_between()
                                .child(
                                    div()
                                        .text_size(px(12.0))
                                        .text_color(tokens.ink)
                                        .child(dial.label.clone()),
                                )
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap(px(4.0))
                                        .child(
                                            div()
                                                .id(SharedString::from(format!("d-dec-{bid}-{did}")))
                                                .px(px(5.0))
                                                .rounded(px(3.0))
                                                .cursor_pointer()
                                                .text_size(px(11.0))
                                                .text_color(tokens.muted)
                                                .hover(|s| s.bg(tokens.tint_hover).text_color(tokens.ink))
                                                .on_click(cx.listener(move |this, _, _, cx| {
                                                    this.dispatch(
                                                        DotworkEvent::Canvas(
                                                            CanvasEvent::BoardDialChanged {
                                                                board_id: bid,
                                                                dial_id: did_dec.clone(),
                                                                value: json!(dec_val),
                                                            },
                                                        ),
                                                        cx,
                                                    );
                                                }))
                                                .child("−"),
                                        )
                                        .child(
                                            div()
                                                .id(SharedString::from(format!("d-val-{bid}-{did}")))
                                                .cursor_pointer()
                                                .text_size(px(11.5))
                                                .text_color(tokens.prose)
                                                .on_click(cx.listener(move |this, _, _, cx| {
                                                    this.dispatch(
                                                        DotworkEvent::Canvas(
                                                            CanvasEvent::BoardDialChanged {
                                                                board_id: bid,
                                                                dial_id: did_reset.clone(),
                                                                value: json!(mid_val),
                                                            },
                                                        ),
                                                        cx,
                                                    );
                                                }))
                                                .child(formatted),
                                        )
                                        .child(
                                            div()
                                                .id(SharedString::from(format!("d-inc-{bid}-{did}")))
                                                .px(px(5.0))
                                                .rounded(px(3.0))
                                                .cursor_pointer()
                                                .text_size(px(11.0))
                                                .text_color(tokens.muted)
                                                .hover(|s| s.bg(tokens.tint_hover).text_color(tokens.ink))
                                                .on_click(cx.listener(move |this, _, _, cx| {
                                                    this.dispatch(
                                                        DotworkEvent::Canvas(
                                                            CanvasEvent::BoardDialChanged {
                                                                board_id: bid,
                                                                dial_id: did_inc.clone(),
                                                                value: json!(inc_val),
                                                            },
                                                        ),
                                                        cx,
                                                    );
                                                }))
                                                .child("+"),
                                        )
                                        .child(
                                            div()
                                                .id(SharedString::from(format!("d-clip-{bid}-{did}")))
                                                .px(px(4.0))
                                                .rounded(px(3.0))
                                                .cursor_pointer()
                                                .text_size(px(10.0))
                                                .text_color(tokens.accent)
                                                .hover(|s| s.bg(tokens.tint_hover))
                                                .on_click(cx.listener(move |this, _, _, cx| {
                                                    this.dispatch(
                                                        DotworkEvent::Workspace(
                                                            WorkspaceEvent::TimelineToggled,
                                                        ),
                                                        cx,
                                                    );
                                                    this.dispatch(
                                                        DotworkEvent::Canvas(
                                                            CanvasEvent::TimelineClipAdded {
                                                                board_id: bid,
                                                                dial_id: did_clip.clone(),
                                                                from: val,
                                                                to: clip_to,
                                                            },
                                                        ),
                                                        cx,
                                                    );
                                                }))
                                                .child("◆"),
                                        ),
                                ),
                        ),
                )
                .into_any_element()
        }
        DialKind::Color => {
            let hex = current.as_str().unwrap_or("#38bdf8").to_string();
            let swatch_u32 = parse_hex_u32(&hex).unwrap_or(0x38bdf8ff);
            let is_open = open_color.as_deref() == Some(did.as_str());
            let did_toggle = did.clone();

            div()
                .flex()
                .flex_col()
                .gap(px(6.0))
                .child(
                    div()
                        .id(SharedString::from(format!("d-col-{bid}-{did}")))
                        .h(px(26.0))
                        .px(px(8.0))
                        .rounded(tokens.radius_sm)
                        .bg(tokens.surface)
                        .border_1()
                        .border_color(tokens.border)
                        .flex()
                        .items_center()
                        .justify_between()
                        .cursor_pointer()
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.dispatch(
                                DotworkEvent::Selection(SelectionEvent::ColorDialToggled(Some(
                                    did_toggle.clone(),
                                ))),
                                cx,
                            );
                        }))
                        .child(
                            div()
                                .text_size(px(12.0))
                                .text_color(tokens.ink)
                                .child(dial.label.clone()),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(6.0))
                                .child(
                                    div()
                                        .w(px(14.0))
                                        .h(px(14.0))
                                        .rounded(px(4.0))
                                        .bg(rgba(swatch_u32))
                                        .border_1()
                                        .border_color(tokens.border_strong),
                                )
                                .child(
                                    div()
                                        .text_size(px(11.0))
                                        .text_color(tokens.muted)
                                        .child(hex),
                                ),
                        ),
                )
                .when(is_open, |el| {
                    el.child(
                        div()
                            .p(px(6.0))
                            .rounded(tokens.radius_sm)
                            .bg(tokens.bg)
                            .border_1()
                            .border_color(tokens.border)
                            .flex()
                            .flex_wrap()
                            .gap(px(6.0))
                            .children(SWATCH_PALETTE.iter().map(|(hex_str, col_u32)| {
                                let did_pick = did.clone();
                                let picked = (*hex_str).to_string();
                                div()
                                    .id(SharedString::from(format!(
                                        "sw-{bid}-{did}-{hex_str}"
                                    )))
                                    .w(px(24.0))
                                    .h(px(24.0))
                                    .rounded(px(6.0))
                                    .bg(rgba(*col_u32))
                                    .border_1()
                                    .border_color(tokens.border_strong)
                                    .cursor_pointer()
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.dispatch(
                                            DotworkEvent::Canvas(CanvasEvent::BoardDialChanged {
                                                board_id: bid,
                                                dial_id: did_pick.clone(),
                                                value: json!(picked.clone()),
                                            }),
                                            cx,
                                        );
                                    }))
                            })),
                    )
                })
                .into_any_element()
        }
        DialKind::Seed => {
            let cur_seed = current.as_i64().unwrap_or(1);
            let next_seed = (cur_seed.wrapping_mul(1664525).wrapping_add(1013904223)).abs() % 9999 + 1;
            let did_shuf = did.clone();
            div()
                .h(px(26.0))
                .px(px(8.0))
                .rounded(tokens.radius_sm)
                .bg(tokens.surface)
                .border_1()
                .border_color(tokens.border)
                .flex()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .text_size(px(12.0))
                        .text_color(tokens.ink)
                        .child(dial.label.clone()),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .child(
                            div()
                                .text_size(px(11.5))
                                .text_color(tokens.muted)
                                .child(format!("#{cur_seed}")),
                        )
                        .child(
                            div()
                                .id(SharedString::from(format!("d-seed-{bid}-{did}")))
                                .px(px(7.0))
                                .py(px(2.0))
                                .rounded(px(4.0))
                                .bg(tokens.tint_hover)
                                .cursor_pointer()
                                .text_size(px(11.0))
                                .text_color(tokens.ink)
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.dispatch(
                                        DotworkEvent::Canvas(CanvasEvent::BoardDialChanged {
                                            board_id: bid,
                                            dial_id: did_shuf.clone(),
                                            value: json!(next_seed),
                                        }),
                                        cx,
                                    );
                                }))
                                .child("Shuffle"),
                        ),
                )
                .into_any_element()
        }
        DialKind::Toggle => {
            let on = current.as_bool().unwrap_or(false);
            let did_tog = did.clone();
            div()
                .id(SharedString::from(format!("d-tog-{bid}-{did}")))
                .h(px(26.0))
                .px(px(8.0))
                .rounded(tokens.radius_sm)
                .bg(tokens.surface)
                .border_1()
                .border_color(tokens.border)
                .flex()
                .items_center()
                .justify_between()
                .cursor_pointer()
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.dispatch(
                        DotworkEvent::Canvas(CanvasEvent::BoardDialChanged {
                            board_id: bid,
                            dial_id: did_tog.clone(),
                            value: json!(!on),
                        }),
                        cx,
                    );
                }))
                .child(div().text_size(px(12.0)).child(dial.label.clone()))
                .child(
                    div()
                        .text_size(px(11.0))
                        .text_color(if on { tokens.canvas_green } else { tokens.muted })
                        .child(if on { "On" } else { "Off" }),
                )
                .into_any_element()
        }
        DialKind::Choice(opts) => {
            let cur_s = current.as_str().unwrap_or("");
            div()
                .flex()
                .flex_col()
                .gap(px(4.0))
                .child(div().text_size(px(11.5)).text_color(tokens.muted).child(dial.label.clone()))
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .gap(px(4.0))
                        .children(opts.iter().map(|opt| {
                            let is_cur = opt == cur_s;
                            let did_opt = did.clone();
                            let opt_val = opt.clone();
                            div()
                                .id(SharedString::from(format!("d-opt-{bid}-{did}-{opt}")))
                                .px(px(8.0))
                                .py(px(4.0))
                                .rounded(tokens.radius_sm)
                                .cursor_pointer()
                                .text_size(px(11.0))
                                .when(is_cur, |el| el.bg(tokens.accent_soft).text_color(tokens.ink))
                                .when(!is_cur, |el| el.bg(tokens.surface).text_color(tokens.muted))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.dispatch(
                                        DotworkEvent::Canvas(CanvasEvent::BoardDialChanged {
                                            board_id: bid,
                                            dial_id: did_opt.clone(),
                                            value: json!(opt_val.clone()),
                                        }),
                                        cx,
                                    );
                                }))
                                .child(opt.clone())
                        })),
                )
                .into_any_element()
        }
    }
}

fn render_motion_tab(
    view: &DotworkStudioView,
    board: &Artboard,
    tokens: Tokens,
    cx: &mut Context<DotworkStudioView>,
) -> impl IntoElement {
    let bid = board.id;
    let tr = view.machine.state().stage.transition.clone();
    let calm = board.calm;
    let cues = board
        .look
        .as_ref()
        .map(|l| l.cues.clone())
        .unwrap_or_default();

    // Sample 18 points along the current curve for visual graph bars.
    let samples: Vec<f32> = (0..18)
        .map(|i| {
            let t = i as f64 / 17.0;
            let y = match tr.kind {
                CurveKind::Spring => {
                    let decay = (-5.0 * (1.0 - tr.bounce * 0.65) * t).exp();
                    let osc = (t * std::f64::consts::PI * (2.0 + tr.bounce * 3.0)).cos();
                    (1.0 - decay * osc).clamp(0.0, 1.18)
                }
                CurveKind::Easing => t * t * (3.0 - 2.0 * t),
            };
            (y as f32).clamp(0.05, 1.0)
        })
        .collect();

    div()
        .p(tokens.space04)
        .flex()
        .flex_col()
        .gap(tokens.space04)
        .child(
            div()
                .flex()
                .flex_col()
                .gap(tokens.space02)
                .child(
                    div()
                        .text_size(px(10.5))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(tokens.muted)
                        .child("TRANSITION CURVE"),
                )
                // Spring / Easing toggle
                .child(
                    div()
                        .flex()
                        .gap(px(6.0))
                        .children([("Spring", CurveKind::Spring), ("Easing", CurveKind::Easing)].into_iter().map(
                            |(lbl, k)| {
                                let active = tr.kind == k;
                                div()
                                    .id(SharedString::from(format!("tr-kind-{lbl}")))
                                    .flex_1()
                                    .py(px(5.0))
                                    .rounded(tokens.radius_sm)
                                    .flex()
                                    .justify_center()
                                    .cursor_pointer()
                                    .text_size(px(12.0))
                                    .when(active, |el| el.bg(tokens.accent_soft).text_color(tokens.ink))
                                    .when(!active, |el| el.bg(tokens.surface).text_color(tokens.muted))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.dispatch(DotworkEvent::Stage(StageEvent::CurveKindSet(k)), cx);
                                    }))
                                    .child(lbl)
                            },
                        )),
                )
                // Curve graph visualization
                .child(
                    div()
                        .h(px(88.0))
                        .w_full()
                        .p(px(10.0))
                        .rounded(tokens.radius_md)
                        .bg(tokens.bg)
                        .border_1()
                        .border_color(tokens.border)
                        .flex()
                        .items_end()
                        .gap(px(4.0))
                        .children(samples.into_iter().map(|h| {
                            div()
                                .flex_1()
                                .h(px((h * 64.0).max(4.0)))
                                .rounded(px(2.0))
                                .bg(tokens.accent)
                                .opacity(0.82)
                        })),
                )
                // Duration presets
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .text_size(px(12.0))
                        .child("Duration")
                        .child(
                            div()
                                .flex()
                                .gap(px(4.0))
                                .children([0.35, 0.72, 1.4].into_iter().map(|d| {
                                    let active = (tr.duration_secs - d).abs() < 0.05;
                                    div()
                                        .id(SharedString::from(format!("dur-{d}")))
                                        .px(px(6.0))
                                        .py(px(3.0))
                                        .rounded(px(4.0))
                                        .cursor_pointer()
                                        .text_size(px(11.0))
                                        .when(active, |el| el.bg(tokens.accent_soft).text_color(tokens.ink))
                                        .when(!active, |el| el.bg(tokens.surface).text_color(tokens.muted))
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.dispatch(
                                                DotworkEvent::Stage(
                                                    StageEvent::TransitionDurationSet(d),
                                                ),
                                                cx,
                                            );
                                        }))
                                        .child(format!("{d:.2}s"))
                                })),
                        ),
                ),
        )
        // Accessibility / Reduce Motion
        .child(
            div()
                .pt(tokens.space03)
                .border_t_1()
                .border_color(tokens.border)
                .flex()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .text_size(px(12.0))
                        .text_color(tokens.ink)
                        .child("Reduce Motion"),
                )
                .child(
                    div()
                        .id("mot-calm")
                        .px(px(10.0))
                        .py(px(4.0))
                        .rounded(tokens.radius_pill)
                        .cursor_pointer()
                        .text_size(px(11.5))
                        .bg(if calm { tokens.accent_soft } else { tokens.surface })
                        .text_color(if calm { tokens.ink } else { tokens.muted })
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.dispatch(
                                DotworkEvent::Canvas(CanvasEvent::BoardCalmToggled {
                                    board_id: bid,
                                    calm: !calm,
                                }),
                                cx,
                            );
                        }))
                        .child(if calm { "Enabled" } else { "Off" }),
                ),
        )
        // Cues
        .when(!cues.is_empty(), |el| {
            el.child(
                div()
                    .pt(tokens.space03)
                    .border_t_1()
                    .border_color(tokens.border)
                    .flex()
                    .flex_col()
                    .gap(tokens.space02)
                    .child(
                        div()
                            .text_size(px(10.5))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(tokens.muted)
                            .child("CUES"),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .gap(px(6.0))
                            .children(cues.into_iter().map(|c| {
                                let cue_name = c.clone();
                                div()
                                    .id(SharedString::from(format!("cue-{bid}-{c}")))
                                    .px(px(10.0))
                                    .py(px(5.0))
                                    .rounded(tokens.radius_sm)
                                    .bg(tokens.surface)
                                    .border_1()
                                    .border_color(tokens.border)
                                    .cursor_pointer()
                                    .text_size(px(11.5))
                                    .hover(|s| s.bg(tokens.surface_hover))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.dispatch(
                                            DotworkEvent::Stage(StageEvent::CueFired {
                                                board_id: bid,
                                                cue: cue_name.clone(),
                                            }),
                                            cx,
                                        );
                                    }))
                                    .child(format!("⚡ {c}"))
                            })),
                    ),
            )
        })
}

fn render_assist_tab(
    board: &Artboard,
    tokens: Tokens,
    cx: &mut Context<DotworkStudioView>,
) -> impl IntoElement {
    let bid = board.id;
    let messages = board.assist_messages.clone();
    let staged = board.staged_looks.clone();

    div()
        .flex_1()
        .p(tokens.space04)
        .flex()
        .flex_col()
        .justify_between()
        .gap(tokens.space03)
        .child(
            div()
                .flex()
                .flex_col()
                .gap(tokens.space03)
                .when(messages.is_empty(), |el| {
                    el.child(
                        div()
                            .p(tokens.space03)
                            .rounded(tokens.radius_md)
                            .bg(tokens.surface)
                            .border_1()
                            .border_color(tokens.border)
                            .text_size(px(12.0))
                            .text_color(tokens.muted)
                            .child("Ask Dotwork Assist to stage a look variation. Applied looks commit as one Undo step."),
                    )
                })
                .children(messages.into_iter().map(|m| {
                    let is_user = m.role == "user";
                    div()
                        .p(px(10.0))
                        .rounded(tokens.radius_md)
                        .bg(if is_user {
                            tokens.accent_soft
                        } else {
                            tokens.surface
                        })
                        .border_1()
                        .border_color(tokens.border)
                        .text_size(px(12.0))
                        .text_color(tokens.ink)
                        .child(m.text)
                }))
                .children(staged.into_iter().map(|s| {
                    let sid = s.id;
                    div()
                        .p(px(10.0))
                        .rounded(tokens.radius_md)
                        .bg(tokens.panel_strong)
                        .border_1()
                        .border_color(tokens.accent_border)
                        .flex()
                        .flex_col()
                        .gap(px(8.0))
                        .child(
                            div()
                                .text_size(px(12.5))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(tokens.ink)
                                .child(format!("Staged: {}", s.label)),
                        )
                        .child(
                            div()
                                .flex()
                                .gap(px(6.0))
                                .child(
                                    div()
                                        .id(SharedString::from(format!("st-apply-{sid}")))
                                        .flex_1()
                                        .py(px(5.0))
                                        .rounded(tokens.radius_sm)
                                        .bg(tokens.ivory)
                                        .text_color(tokens.ivory_ink)
                                        .flex()
                                        .justify_center()
                                        .cursor_pointer()
                                        .text_size(px(11.5))
                                        .font_weight(FontWeight::MEDIUM)
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.dispatch(
                                                DotworkEvent::Designer(
                                                    DesignerEvent::StagedLookApplied {
                                                        board_id: bid,
                                                        staged_id: sid,
                                                    },
                                                ),
                                                cx,
                                            );
                                        }))
                                        .child("Keep"),
                                )
                                .child(
                                    div()
                                        .id(SharedString::from(format!("st-dismiss-{sid}")))
                                        .flex_1()
                                        .py(px(5.0))
                                        .rounded(tokens.radius_sm)
                                        .bg(tokens.surface)
                                        .text_color(tokens.muted)
                                        .flex()
                                        .justify_center()
                                        .cursor_pointer()
                                        .text_size(px(11.5))
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.dispatch(
                                                DotworkEvent::Designer(
                                                    DesignerEvent::StagedLookDismissed {
                                                        board_id: bid,
                                                        staged_id: sid,
                                                    },
                                                ),
                                                cx,
                                            );
                                        }))
                                        .child("Dismiss"),
                                ),
                        )
                })),
        )
        // Quick direction prompts
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(6.0))
                .pt(tokens.space03)
                .border_t_1()
                .border_color(tokens.border)
                .child(
                    div()
                        .text_size(px(10.5))
                        .text_color(tokens.muted)
                        .child("QUICK DIRECTIONS"),
                )
                .children(
                    [
                        "Make it calmer & slower",
                        "Shift to warm amber glow",
                        "Boost energy & vividness",
                    ]
                    .into_iter()
                    .enumerate()
                    .map(|(i, prompt)| {
                        let p_str = prompt.to_string();
                        div()
                            .id(SharedString::from(format!("assist-p-{i}")))
                            .px(px(10.0))
                            .py(px(7.0))
                            .rounded(tokens.radius_sm)
                            .bg(tokens.surface)
                            .border_1()
                            .border_color(tokens.border)
                            .cursor_pointer()
                            .text_size(px(12.0))
                            .text_color(tokens.prose)
                            .hover(|s| s.bg(tokens.surface_hover).border_color(tokens.border_strong))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.dispatch(
                                    DotworkEvent::Designer(DesignerEvent::PromptSubmitted {
                                        board_id: bid,
                                        prompt: p_str.clone(),
                                    }),
                                    cx,
                                );
                            }))
                            .child(prompt)
                    }),
                ),
        )
}

fn parse_hex_u32(raw: &str) -> Option<u32> {
    let hex = raw.trim().trim_start_matches('#');
    if hex.len() == 6 {
        let rgb = u32::from_str_radix(hex, 16).ok()?;
        Some((rgb << 8) | 0xff)
    } else if hex.len() == 8 {
        u32::from_str_radix(hex, 16).ok()
    } else {
        None
    }
}
