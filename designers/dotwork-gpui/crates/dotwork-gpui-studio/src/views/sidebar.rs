//! Left Studio sidebar: canvases with nested stations + engine badges + quick-add engine buttons.

use dotwork_studio_machine::{
    CanvasEvent, DotworkEvent, EngineKind, SelectionEvent, SurfaceMode, WorkspaceEvent,
};
use gpui::{
    Context, FontWeight, InteractiveElement, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, div, prelude::FluentBuilder, px,
};

use crate::pc::primitives::{BadgePill, BadgePillTone};
use crate::pc::Tokens;
use crate::views::root::DotworkStudioView;

pub fn render_sidebar(
    view: &DotworkStudioView,
    tokens: Tokens,
    cx: &mut Context<DotworkStudioView>,
) -> impl IntoElement {
    let state = view.machine.state();
    let light = state.workspace.light_theme;
    let compact = state.workspace.compact;
    let embed_mode = state.workspace.embed_mode;
    let selected_id = state.selection.selected_board;
    let boards = state.canvas.boards.clone();
    let project_title = state.workspace.project_title.clone();

    div()
        .w(px(236.0))
        .h_full()
        .flex()
        .flex_col()
        .justify_between()
        .bg(tokens.panel)
        .border_r_1()
        .border_color(tokens.border)
        .child(
            div()
                .flex()
                .flex_col()
                .gap(tokens.space02)
                .p(tokens.space04)
                // Header
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .pb(tokens.space03)
                        .border_b_1()
                        .border_color(tokens.border)
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(tokens.space02)
                                .when(!embed_mode, |el| {
                                    el.child(
                                        div()
                                            .id("sb-back-gallery")
                                            .px(px(6.0))
                                            .py(px(3.0))
                                            .rounded(tokens.radius_sm)
                                            .bg(tokens.surface)
                                            .border_1()
                                            .border_color(tokens.border)
                                            .cursor_pointer()
                                            .text_size(px(11.0))
                                            .text_color(tokens.muted)
                                            .hover(|s| s.bg(tokens.surface_hover).text_color(tokens.ink))
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.dispatch(
                                                    DotworkEvent::Workspace(
                                                        WorkspaceEvent::SurfaceSwitched(
                                                            SurfaceMode::Gallery,
                                                        ),
                                                    ),
                                                    cx,
                                                );
                                            }))
                                            .child("←"),
                                    )
                                })
                                .child(
                                    div()
                                        .text_size(px(13.0))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(tokens.ink)
                                        .child(project_title),
                                ),
                        )
                        .child(
                            BadgePill::new(tokens)
                                .light(light)
                                .compact(compact)
                                .tone(if embed_mode {
                                    BadgePillTone::Slot
                                } else {
                                    BadgePillTone::Active
                                })
                                .children(if embed_mode { "Embed" } else { "Desktop" }),
                        ),
                )
                // Canvases section label
                .child(
                    div()
                        .pt(tokens.space02)
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(
                            div()
                                .text_size(px(11.0))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(tokens.muted)
                                .child(format!("CANVASES ({})", boards.len())),
                        ),
                )
                // Canvas list with indented stations (per docs/native-redesign.md)
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(4.0))
                        .children(boards.into_iter().map(|board| {
                            let bid = board.id;
                            let is_sel = selected_id == Some(bid);
                            let stations = board
                                .look
                                .as_ref()
                                .map(|l| l.stations.clone())
                                .unwrap_or_default();
                            let active_station = board.active_station;
                            let tone = match board.engine {
                                EngineKind::GpuSkin => BadgePillTone::Slot,
                                EngineKind::SwiftUi => BadgePillTone::Component,
                                EngineKind::HtmlWeb => BadgePillTone::Active,
                                EngineKind::Brushwork => BadgePillTone::Neutral,
                            };

                            div()
                                .flex()
                                .flex_col()
                                .gap(px(2.0))
                                .child(
                                    div()
                                        .id(SharedString::from(format!("sb-board-{bid}")))
                                        .flex()
                                        .items_center()
                                        .justify_between()
                                        .px(tokens.space03)
                                        .py(px(6.0))
                                        .rounded(tokens.radius_row)
                                        .cursor_pointer()
                                        .when(is_sel, |el| {
                                            el.bg(tokens.tint_active)
                                                .border_1()
                                                .border_color(tokens.tint_border)
                                        })
                                        .when(!is_sel, |el| {
                                            el.hover(|s| s.bg(tokens.tint_hover))
                                        })
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.dispatch(
                                                DotworkEvent::Selection(
                                                    SelectionEvent::BoardSelected(Some(bid)),
                                                ),
                                                cx,
                                            );
                                        }))
                                        .child(
                                            div()
                                                .text_size(px(12.5))
                                                .font_weight(if is_sel {
                                                    FontWeight::MEDIUM
                                                } else {
                                                    FontWeight::NORMAL
                                                })
                                                .text_color(if is_sel {
                                                    tokens.ink
                                                } else {
                                                    tokens.prose
                                                })
                                                .child(board.title.clone()),
                                        )
                                        .child(
                                            BadgePill::new(tokens)
                                                .light(light)
                                                .compact(compact)
                                                .tone(tone)
                                                .children(board.engine.label()),
                                        ),
                                )
                                // Indented stations for the selected canvas
                                .when(is_sel && !stations.is_empty(), |el| {
                                    el.child(
                                        div()
                                            .pl(px(16.0))
                                            .flex()
                                            .flex_col()
                                            .gap(px(2.0))
                                            .children(stations.into_iter().enumerate().map(
                                                |(sidx, st)| {
                                                    let st_active = sidx == active_station;
                                                    div()
                                                        .id(SharedString::from(format!(
                                                            "sb-st-{bid}-{sidx}"
                                                        )))
                                                        .flex()
                                                        .items_center()
                                                        .gap(px(6.0))
                                                        .px(px(8.0))
                                                        .py(px(4.0))
                                                        .rounded(tokens.radius_sm)
                                                        .cursor_pointer()
                                                        .text_size(px(12.0))
                                                        .when(st_active, |el| {
                                                            el.bg(tokens.accent_soft)
                                                                .text_color(tokens.ink)
                                                        })
                                                        .when(!st_active, |el| {
                                                            el.text_color(tokens.muted)
                                                                .hover(|s| s.bg(tokens.tint_hover))
                                                        })
                                                        .on_click(cx.listener(
                                                            move |this, _, _, cx| {
                                                                this.dispatch(
                                                                    DotworkEvent::Canvas(
                                                                        CanvasEvent::BoardStationSelected {
                                                                            board_id: bid,
                                                                            station_index: sidx,
                                                                        },
                                                                    ),
                                                                    cx,
                                                                );
                                                            },
                                                        ))
                                                        .child(if st_active { "●" } else { "○" })
                                                        .child(st.label)
                                                },
                                            )),
                                    )
                                })
                        })),
                ),
        )
        // Footer: Quick-add artboards for every engine + Duplicate/Delete
        .child(
            div()
                .p(tokens.space04)
                .border_t_1()
                .border_color(tokens.border)
                .flex()
                .flex_col()
                .gap(tokens.space02)
                .child(
                    div()
                        .text_size(px(10.5))
                        .text_color(tokens.muted)
                        .child("ADD ARTBOARD BY ENGINE"),
                )
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .gap(px(6.0))
                        .children([
                            ("+ GPU Skin", EngineKind::GpuSkin, 720.0, 480.0),
                            ("+ SwiftUI", EngineKind::SwiftUi, 393.0, 680.0),
                            ("+ HTML", EngineKind::HtmlWeb, 760.0, 500.0),
                            ("+ Brushwork", EngineKind::Brushwork, 680.0, 480.0),
                        ]
                        .into_iter()
                        .map(|(label, engine, w, h)| {
                            div()
                                .id(SharedString::from(format!("add-{label}")))
                                .px(px(8.0))
                                .py(px(5.0))
                                .rounded(tokens.radius_sm)
                                .bg(tokens.surface)
                                .border_1()
                                .border_color(tokens.border)
                                .cursor_pointer()
                                .text_size(px(11.0))
                                .text_color(tokens.prose)
                                .hover(|s| s.bg(tokens.surface_hover).border_color(tokens.border_strong))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    let count = this.machine.state().canvas.boards.len() + 1;
                                    this.dispatch(
                                        DotworkEvent::Canvas(CanvasEvent::BoardAdded {
                                            title: format!("{} {}", engine.label(), count),
                                            engine,
                                            width: w,
                                            height: h,
                                        }),
                                        cx,
                                    );
                                }))
                                .child(label)
                        })),
                )
                .when_some(selected_id, |el, bid| {
                    el.child(
                        div()
                            .flex()
                            .gap(px(6.0))
                            .pt(px(4.0))
                            .child(
                                div()
                                    .id("sb-dup")
                                    .flex_1()
                                    .py(px(5.0))
                                    .rounded(tokens.radius_sm)
                                    .bg(tokens.surface)
                                    .border_1()
                                    .border_color(tokens.border)
                                    .cursor_pointer()
                                    .flex()
                                    .justify_center()
                                    .text_size(px(11.0))
                                    .text_color(tokens.prose)
                                    .hover(|s| s.bg(tokens.surface_hover))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.dispatch(
                                            DotworkEvent::Canvas(CanvasEvent::BoardDuplicated(bid)),
                                            cx,
                                        );
                                    }))
                                    .child("Duplicate"),
                            )
                            .child(
                                div()
                                    .id("sb-del")
                                    .flex_1()
                                    .py(px(5.0))
                                    .rounded(tokens.radius_sm)
                                    .bg(tokens.danger_bg)
                                    .cursor_pointer()
                                    .flex()
                                    .justify_center()
                                    .text_size(px(11.0))
                                    .text_color(tokens.danger_ink)
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.dispatch(
                                            DotworkEvent::Canvas(CanvasEvent::BoardDeleted(bid)),
                                            cx,
                                        );
                                    }))
                                    .child("Delete"),
                            ),
                    )
                }),
        )
}
