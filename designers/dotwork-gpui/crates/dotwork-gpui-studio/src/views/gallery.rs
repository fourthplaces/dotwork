//! Native Desktop Gallery view (`embed_mode == false` only).
//!
//! Styled with `.pc`-compiled `Tokens` and `BadgePill` from `studio-ui.dotproj`.

use dotwork_studio_machine::{
    DotworkEvent, EngineKind, SurfaceMode, WorkspaceEvent, selectors,
};
use gpui::{
    Context, FontWeight, InteractiveElement, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, div, prelude::FluentBuilder, px, rgba,
};

use crate::pc::primitives::{BadgePill, BadgePillTone};
use crate::pc::Tokens;
use crate::views::root::DotworkStudioView;

pub fn render_gallery(
    view: &DotworkStudioView,
    tokens: Tokens,
    cx: &mut Context<DotworkStudioView>,
) -> impl IntoElement {
    let state = view.machine.state();
    let light = state.workspace.light_theme;
    let compact = state.workspace.compact;
    let active_filter = state.workspace.gallery_filter.clone();
    let cards: Vec<_> = selectors::filtered_gallery_projects(state)
        .into_iter()
        .cloned()
        .collect();
    let has_open_boards = !state.canvas.boards.is_empty();
    let server_label = if state.session.connected {
        format!("dotwork-server · {} peers", state.session.peer_count.max(1))
    } else if let Some(url) = &state.session.server_url {
        format!("Offline · {url}")
    } else {
        "Standalone Metal Engine".into()
    };

    let filters = ["All", "GPU", "SwiftUI", "HTML"];

    div()
        .size_full()
        .flex()
        .bg(tokens.bg)
        .text_color(tokens.ink)
        // Left Gallery navigation rail
        .child(
            div()
                .w(px(236.0))
                .h_full()
                .flex()
                .flex_col()
                .justify_between()
                .p(tokens.space05)
                .bg(tokens.panel)
                .border_r_1()
                .border_color(tokens.border)
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(tokens.space04)
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .justify_between()
                                .child(
                                    div()
                                        .text_size(px(15.0))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .child("Dotwork"),
                                )
                                .child(
                                    BadgePill::new(tokens)
                                        .light(light)
                                        .compact(compact)
                                        .tone(BadgePillTone::Active)
                                        .children("GPUI"),
                                ),
                        )
                        .child(
                            div()
                                .text_size(px(11.0))
                                .text_color(tokens.muted)
                                .child("Desktop Gallery · Multi-Engine"),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .gap(tokens.space01)
                                .children(filters.into_iter().map(|f| {
                                    let is_active = active_filter == f;
                                    let f_str = f.to_string();
                                    div()
                                        .id(SharedString::from(format!("gal-filter-{f}")))
                                        .px(tokens.space03)
                                        .py(px(7.0))
                                        .rounded(tokens.radius_row)
                                        .cursor_pointer()
                                        .text_size(px(13.0))
                                        .when(is_active, |el| {
                                            el.bg(tokens.tint_active)
                                                .text_color(tokens.ink)
                                                .font_weight(FontWeight::MEDIUM)
                                        })
                                        .when(!is_active, |el| {
                                            el.text_color(tokens.muted)
                                                .hover(|s| s.bg(tokens.tint_hover).text_color(tokens.ink))
                                        })
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.dispatch(
                                                DotworkEvent::Workspace(
                                                    WorkspaceEvent::GalleryFilterChanged(
                                                        f_str.clone(),
                                                    ),
                                                ),
                                                cx,
                                            );
                                        }))
                                        .child(f)
                                })),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(tokens.space02)
                        .pt(tokens.space04)
                        .border_t_1()
                        .border_color(tokens.border)
                        .child(
                            div()
                                .text_size(px(11.0))
                                .text_color(tokens.muted)
                                .child(server_label),
                        )
                        .child(
                            div()
                                .id("gal-theme-toggle")
                                .px(tokens.space03)
                                .py(px(6.0))
                                .rounded(tokens.radius_sm)
                                .bg(tokens.surface)
                                .border_1()
                                .border_color(tokens.border)
                                .cursor_pointer()
                                .text_size(px(12.0))
                                .text_color(tokens.prose)
                                .hover(|s| s.bg(tokens.surface_hover))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.dispatch(
                                        DotworkEvent::Workspace(WorkspaceEvent::ThemeLightToggled),
                                        cx,
                                    );
                                }))
                                .child(if light { "Switch to Dark" } else { "Switch to Light" }),
                        ),
                ),
        )
        // Main Gallery Grid
        .child(
            div()
                .flex_1()
                .h_full()
                .flex()
                .flex_col()
                .p(px(28.0))
                .gap(px(20.0))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .gap(px(4.0))
                                .child(
                                    div()
                                        .text_size(px(22.0))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .child("Projects & Starter Looks"),
                                )
                                .child(
                                    div()
                                        .text_size(px(13.0))
                                        .text_color(tokens.muted)
                                        .child("Pick any engine target — GPU Skin, SwiftUI, HTML, or Brushwork — to open inside the embeddable GPUI Studio."),
                                ),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(tokens.space03)
                                .when(has_open_boards, |el| {
                                    el.child(
                                        div()
                                            .id("gal-resume")
                                            .px(px(14.0))
                                            .py(px(8.0))
                                            .rounded(tokens.radius_md)
                                            .bg(tokens.surface)
                                            .border_1()
                                            .border_color(tokens.border_strong)
                                            .cursor_pointer()
                                            .text_size(px(13.0))
                                            .hover(|s| s.bg(tokens.surface_hover))
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.dispatch(
                                                    DotworkEvent::Workspace(
                                                        WorkspaceEvent::SurfaceSwitched(
                                                            SurfaceMode::Studio,
                                                        ),
                                                    ),
                                                    cx,
                                                );
                                            }))
                                            .child("Resume Studio"),
                                    )
                                })
                                .child(
                                    div()
                                        .id("gal-new-currents")
                                        .px(px(14.0))
                                        .py(px(8.0))
                                        .rounded(tokens.radius_md)
                                        .bg(tokens.ivory)
                                        .text_color(tokens.ivory_ink)
                                        .font_weight(FontWeight::MEDIUM)
                                        .cursor_pointer()
                                        .text_size(px(13.0))
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.dispatch(
                                                DotworkEvent::Workspace(
                                                    WorkspaceEvent::GalleryProjectOpened {
                                                        project_id: "currents".into(),
                                                        title: "Currents".into(),
                                                        engine: EngineKind::GpuSkin,
                                                    },
                                                ),
                                                cx,
                                            );
                                        }))
                                        .child("+ New Project"),
                                ),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .gap(px(16.0))
                        .children(cards.into_iter().map(|card| {
                            let tone = match card.engine {
                                EngineKind::GpuSkin => BadgePillTone::Slot,
                                EngineKind::SwiftUi => BadgePillTone::Component,
                                EngineKind::HtmlWeb => BadgePillTone::Active,
                                EngineKind::Brushwork => BadgePillTone::Neutral,
                            };
                            let pid = card.id.clone();
                            let title = card.title.clone();
                            let engine = card.engine;
                            div()
                                .id(SharedString::from(format!("gal-card-{}", card.id)))
                                .w(px(300.0))
                                .flex()
                                .flex_col()
                                .rounded(px(12.0))
                                .overflow_hidden()
                                .bg(tokens.surface)
                                .border_1()
                                .border_color(tokens.border)
                                .cursor_pointer()
                                .hover(|s| {
                                    s.bg(tokens.surface_hover)
                                        .border_color(tokens.border_strong)
                                })
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.dispatch(
                                        DotworkEvent::Workspace(
                                            WorkspaceEvent::GalleryProjectOpened {
                                                project_id: pid.clone(),
                                                title: title.clone(),
                                                engine,
                                            },
                                        ),
                                        cx,
                                    );
                                }))
                                // Preview banner
                                .child(
                                    div()
                                        .h(px(132.0))
                                        .w_full()
                                        .p(tokens.space04)
                                        .flex()
                                        .flex_col()
                                        .justify_between()
                                        .bg(rgba(card.accent_hex).opacity(0.18))
                                        .border_b_1()
                                        .border_color(tokens.border)
                                        .child(
                                            div()
                                                .flex()
                                                .justify_between()
                                                .items_center()
                                                .child(
                                                    BadgePill::new(tokens)
                                                        .light(light)
                                                        .compact(compact)
                                                        .tone(tone)
                                                        .children(card.engine.badge()),
                                                )
                                                .child(
                                                    div()
                                                        .text_size(px(11.0))
                                                        .text_color(tokens.muted)
                                                        .child(card.updated_label.clone()),
                                                ),
                                        )
                                        .child(
                                            div()
                                                .text_size(px(16.0))
                                                .font_weight(FontWeight::SEMIBOLD)
                                                .child(card.title.clone()),
                                        ),
                                )
                                // Subtitle
                                .child(
                                    div()
                                        .p(tokens.space04)
                                        .text_size(px(12.0))
                                        .text_color(tokens.muted)
                                        .child(card.subtitle.clone()),
                                )
                        })),
                ),
        )
}
