//! Infinite canvas plane + multi-engine live artboards + floating playback bar + minimap navigator.

use dotwork_studio_machine::{
    CanvasEvent, DotworkEvent, EngineKind, HistoryEvent, InteractionMode, SelectionEvent,
    StageEvent, WorkspaceEvent, selectors,
};
use gpui::{
    Context, FontWeight, InteractiveElement, IntoElement, MouseButton, ParentElement, ScrollDelta,
    SharedString, StatefulInteractiveElement, Styled, div, img, prelude::FluentBuilder, px,
    relative, rgba,
};

use crate::pc::primitives::{BadgePill, BadgePillTone};
use crate::pc::Tokens;
use crate::views::root::DotworkStudioView;

pub fn render_plane(
    view: &DotworkStudioView,
    tokens: Tokens,
    cx: &mut Context<DotworkStudioView>,
) -> impl IntoElement {
    let state = view.machine.state();
    let light = state.workspace.light_theme;
    let compact = state.workspace.compact;
    let boards = state.canvas.boards.clone();
    let selected_id = state.selection.selected_board;
    let selected_node = state.selection.selected_node_id.clone();
    let interaction_mode = state.selection.interaction_mode;
    let pan_x = state.canvas.pan_x;
    let pan_y = state.canvas.pan_y;
    let zoom = state.canvas.zoom;
    let zoom_pct = selectors::zoom_percent(state);
    let playing = state.stage.playing;
    let fps_cap = state.stage.fps_cap;
    let timeline_open = state.workspace.timeline_open;
    let can_undo = selectors::can_undo(state);
    let can_redo = selectors::can_redo(state);
    let telemetry = view.machine.telemetry();

    let mut board_elements = Vec::new();
    for board in &boards {
        let bid = board.id;
        let is_sel = selected_id == Some(bid);
        let left = 56.0 + pan_x + board.world_x * zoom;
        let top = 56.0 + pan_y + board.world_y * zoom;
        let w = (board.width * zoom).max(120.0);
        let h = (board.height * zoom).max(90.0);
        let live_img = view.stage.image_for(bid);
        let tone = match board.engine {
            EngineKind::GpuSkin => BadgePillTone::Slot,
            EngineKind::SwiftUi => BadgePillTone::Component,
            EngineKind::HtmlWeb => BadgePillTone::Active,
            EngineKind::Brushwork => BadgePillTone::Neutral,
        };
        let station_label = board
            .look
            .as_ref()
            .and_then(|l| l.stations.get(board.active_station))
            .map(|s| s.label.clone())
            .unwrap_or_else(|| "Default".into());

        let mut swift_rect_els = Vec::new();
        if board.engine == EngineKind::SwiftUi && !board.native_rects.is_empty() {
            let sx = w / board.width.max(1.0);
            let sy = h / board.height.max(1.0);
            for r in &board.native_rects {
                let node_id = r.node_id.clone();
                let is_node_sel = selected_node.as_deref() == Some(node_id.as_str());
                let nid_click = node_id.clone();
                swift_rect_els.push(
                    div()
                        .id(SharedString::from(format!("swift-rect-{bid}-{node_id}")))
                        .absolute()
                        .left(px(r.x * sx))
                        .top(px(r.y * sy))
                        .w(px(r.width * sx))
                        .h(px(r.height * sy))
                        .rounded(px(12.0 * sx.min(1.2)))
                        .bg(rgba(0xffffff12))
                        .border_1()
                        .border_color(if is_node_sel {
                            tokens.accent
                        } else {
                            rgba(0xffffff33).into()
                        })
                        .p(px(10.0))
                        .flex()
                        .flex_col()
                        .justify_between()
                        .cursor_pointer()
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.dispatch(
                                DotworkEvent::Selection(SelectionEvent::BoardSelected(Some(bid))),
                                cx,
                            );
                            this.dispatch(
                                DotworkEvent::Selection(SelectionEvent::NodeSelected(Some(
                                    nid_click.clone(),
                                ))),
                                cx,
                            );
                        }))
                        .child(
                            div()
                                .text_size(px(11.0))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(tokens.ink)
                                .child(node_id),
                        )
                        .child(
                            div()
                                .text_size(px(10.0))
                                .text_color(tokens.ink_dim)
                                .child("SwiftUI PreferenceKey Bounds"),
                        ),
                );
            }
        }

        board_elements.push(
            div()
                .id(SharedString::from(format!("board-frame-{bid}")))
                .absolute()
                .left(px(left))
                .top(px(top))
                .w(px(w))
                .flex()
                .flex_col()
                .gap(px(6.0))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _, _, cx| {
                        this.dispatch(
                            DotworkEvent::Selection(SelectionEvent::BoardSelected(Some(bid))),
                            cx,
                        );
                    }),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .px(px(2.0))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(8.0))
                                .child(
                                    div()
                                        .text_size(px(12.0))
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_color(if is_sel { tokens.ink } else { tokens.muted })
                                        .child(format!("{} · {}", board.title, station_label)),
                                )
                                .child(
                                    BadgePill::new(tokens)
                                        .light(light)
                                        .compact(compact)
                                        .tone(tone)
                                        .children(board.engine.badge()),
                                ),
                        )
                        .child(
                            div()
                                .text_size(px(11.0))
                                .text_color(tokens.faint)
                                .child(format!("{}×{}", board.width as u32, board.height as u32)),
                        ),
                )
                .child(
                    div()
                        .relative()
                        .w(px(w))
                        .h(px(h))
                        .rounded(px(12.0))
                        .overflow_hidden()
                        .bg(tokens.surface)
                        .border_2()
                        .border_color(if is_sel {
                            tokens.accent
                        } else {
                            tokens.border_strong
                        })
                        .when_some(live_img, |el, render_img| {
                            el.child(img(render_img).size_full())
                        })
                        .children(swift_rect_els)
                        .when(board.engine == EngineKind::HtmlWeb, |el| {
                            el.child(
                                div()
                                    .absolute()
                                    .inset_0()
                                    .p(px(20.0))
                                    .flex()
                                    .flex_col()
                                    .justify_between()
                                    .child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .justify_between()
                                            .child(
                                                div()
                                                    .text_size(px(14.0))
                                                    .font_weight(FontWeight::SEMIBOLD)
                                                    .text_color(tokens.ink)
                                                    .child("Paperclip target html · Web Engine Host"),
                                            )
                                            .child(
                                                BadgePill::new(tokens)
                                                    .light(light)
                                                    .tone(BadgePillTone::Active)
                                                    .children(match interaction_mode {
                                                        InteractionMode::Design => "Design Overlay",
                                                        InteractionMode::Interact => "Live Interactive",
                                                    }),
                                            ),
                                    )
                                    .child(
                                        div()
                                            .p(px(14.0))
                                            .rounded(px(10.0))
                                            .bg(rgba(0x0a0a0dcc))
                                            .border_1()
                                            .border_color(tokens.border_strong)
                                            .text_size(px(11.5))
                                            .text_color(tokens.prose)
                                            .child("Hosts @dotwork/html-host & defineWebEngine via WKWebView (macOS) or synced Shadow DOM (Web)."),
                                    ),
                            )
                        }),
                ),
        );
    }

    let mut mini_elements = Vec::new();
    for b in &boards {
        let bid = b.id;
        let is_sel = selected_id == Some(bid);
        mini_elements.push(
            div()
                .id(SharedString::from(format!("mini-{bid}")))
                .h(px(30.0))
                .flex_1()
                .rounded(px(3.0))
                .cursor_pointer()
                .bg(if is_sel {
                    tokens.accent_soft
                } else {
                    tokens.surface
                })
                .border_1()
                .border_color(if is_sel {
                    tokens.accent
                } else {
                    tokens.border
                })
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.dispatch(
                        DotworkEvent::Selection(SelectionEvent::BoardSelected(Some(bid))),
                        cx,
                    );
                })),
        );
    }

    div()
        .id("studio-plane")
        .relative()
        .flex_1()
        .h_full()
        .overflow_hidden()
        .bg(tokens.bg)
        .on_scroll(cx.listener(|this, ev: &gpui::ScrollEvent, _, cx| {
            let delta = match ev.delta {
                ScrollDelta::Pixels(p) => (f32::from(p.x), f32::from(p.y)),
                ScrollDelta::Lines(l) => (l.x * 24.0, l.y * 24.0),
            };
            if ev.modifiers.platform || ev.modifiers.control {
                let factor = (1.0 + delta.1 * 0.004).clamp(0.85, 1.15);
                let next_zoom = this.machine.state().canvas.zoom * factor;
                this.dispatch(DotworkEvent::Canvas(CanvasEvent::Zoomed { zoom: next_zoom }), cx);
            } else {
                this.dispatch(
                    DotworkEvent::Canvas(CanvasEvent::Panned {
                        dx: delta.0,
                        dy: delta.1,
                    }),
                    cx,
                );
            }
        }))
        // Empty plane callout
        .when(boards.is_empty(), |el| {
            el.child(
                div()
                    .size_full()
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .gap(tokens.space04)
                    .child(
                        div()
                            .text_size(px(16.0))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(tokens.prose)
                            .child("Empty Plane"),
                    )
                    .child(
                        div()
                            .text_size(px(12.5))
                            .text_color(tokens.muted)
                            .child("Add a GPU Skin, SwiftUI, HTML, or Brushwork artboard from the sidebar."),
                    )
                    .child(
                        div()
                            .id("empty-add-currents")
                            .px(px(14.0))
                            .py(px(8.0))
                            .rounded(tokens.radius_md)
                            .bg(tokens.ivory)
                            .text_color(tokens.ivory_ink)
                            .font_weight(FontWeight::MEDIUM)
                            .cursor_pointer()
                            .text_size(px(12.5))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.dispatch(
                                    DotworkEvent::Canvas(CanvasEvent::BoardAdded {
                                        title: "Currents 1".into(),
                                        engine: EngineKind::GpuSkin,
                                        width: 720.0,
                                        height: 480.0,
                                    }),
                                    cx,
                                );
                            }))
                            .child("+ Add Currents Canvas"),
                    ),
            )
        })
        .children(board_elements)
        // Bottom-left Minimap Navigator (when >= 1 board)
        .when(!mini_elements.is_empty(), |el| {
            el.child(
                div()
                    .absolute()
                    .left(px(14.0))
                    .bottom(px(14.0))
                    .w(px(156.0))
                    .p(px(8.0))
                    .rounded(px(10.0))
                    .bg(tokens.glass)
                    .border_1()
                    .border_color(tokens.border_strong)
                    .flex()
                    .flex_col()
                    .gap(px(6.0))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .text_size(px(10.0))
                            .text_color(tokens.muted)
                            .child("NAVIGATOR")
                            .child(format!("{}x", boards.len())),
                    )
                    .child(
                        div()
                            .h(px(46.0))
                            .w_full()
                            .rounded(px(6.0))
                            .bg(tokens.bg)
                            .p(px(4.0))
                            .flex()
                            .items_center()
                            .gap(px(4.0))
                            .children(mini_elements),
                    ),
            )
        })
        // Floating Bottom Glass Playback & Telemetry Bar
        .child(
            div()
                .absolute()
                .bottom(px(14.0))
                .left(relative(0.5))
                .ml(px(-270.0))
                .w(px(540.0))
                .px(px(12.0))
                .py(px(7.0))
                .rounded(tokens.radius_pill)
                .bg(tokens.glass)
                .border_1()
                .border_color(tokens.border_strong)
                .flex()
                .items_center()
                .justify_between()
                .gap(px(8.0))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.0))
                        .child(bar_btn(
                            "pb-play",
                            if playing { "❚❚" } else { "▶" },
                            playing,
                            tokens,
                            cx.listener(|this, _, _, cx| {
                                this.dispatch(DotworkEvent::Stage(StageEvent::PlayPauseToggled), cx);
                            }),
                        ))
                        .child(bar_btn(
                            "pb-cap",
                            fps_cap.label(),
                            false,
                            tokens,
                            cx.listener(|this, _, _, cx| {
                                this.dispatch(DotworkEvent::Stage(StageEvent::FpsCapCycled), cx);
                            }),
                        ))
                        .child(bar_btn(
                            "pb-timeline",
                            "Timeline",
                            timeline_open,
                            tokens,
                            cx.listener(|this, _, _, cx| {
                                this.dispatch(
                                    DotworkEvent::Workspace(WorkspaceEvent::TimelineToggled),
                                    cx,
                                );
                            }),
                        )),
                )
                // Zoom controls
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(4.0))
                        .child(bar_btn(
                            "pb-zout",
                            "−",
                            false,
                            tokens,
                            cx.listener(|this, _, _, cx| {
                                this.dispatch(
                                    DotworkEvent::Canvas(CanvasEvent::ZoomStepped { in_dir: false }),
                                    cx,
                                );
                            }),
                        ))
                        .child(bar_btn(
                            "pb-zfit",
                            &format!("{zoom_pct}%"),
                            false,
                            tokens,
                            cx.listener(|this, _, _, cx| {
                                this.dispatch(DotworkEvent::Canvas(CanvasEvent::FitRequested), cx);
                            }),
                        ))
                        .child(bar_btn(
                            "pb-zin",
                            "+",
                            false,
                            tokens,
                            cx.listener(|this, _, _, cx| {
                                this.dispatch(
                                    DotworkEvent::Canvas(CanvasEvent::ZoomStepped { in_dir: true }),
                                    cx,
                                );
                            }),
                        )),
                )
                // Undo / Redo + 60fps Telemetry side-channel readout
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.0))
                        .child(bar_btn(
                            "pb-undo",
                            "↶",
                            can_undo,
                            tokens,
                            cx.listener(|this, _, _, cx| {
                                this.dispatch(
                                    DotworkEvent::History(HistoryEvent::UndoRequested),
                                    cx,
                                );
                            }),
                        ))
                        .child(bar_btn(
                            "pb-redo",
                            "↷",
                            can_redo,
                            tokens,
                            cx.listener(|this, _, _, cx| {
                                this.dispatch(
                                    DotworkEvent::History(HistoryEvent::RedoRequested),
                                    cx,
                                );
                            }),
                        ))
                        .child(
                            div()
                                .text_size(px(10.5))
                                .text_color(tokens.muted)
                                .child(format!(
                                    "{:.0} fps · {}",
                                    telemetry.fps, telemetry.backend
                                )),
                        ),
                ),
        )
}

fn bar_btn(
    id: &'static str,
    label: &str,
    active: bool,
    tokens: Tokens,
    on_click: impl Fn(&gpui::ClickEvent, &mut gpui::Window, &mut gpui::App) + 'static,
) -> impl IntoElement {
    div()
        .id(SharedString::from(id))
        .px(px(8.0))
        .py(px(4.0))
        .rounded(tokens.radius_pill)
        .cursor_pointer()
        .text_size(px(11.5))
        .when(active, |el| {
            el.bg(tokens.accent_soft)
                .text_color(tokens.ink)
                .border_1()
                .border_color(tokens.accent_border)
        })
        .when(!active, |el| {
            el.bg(tokens.surface)
                .text_color(tokens.prose)
                .hover(|s| s.bg(tokens.surface_hover))
        })
        .on_click(on_click)
        .child(label.to_string())
}
