//! Console-style bottom Timeline drawer animating dials over time directly into `dotwork-runtime`.

use dotwork_studio_machine::{CanvasEvent, DialKind, DotworkEvent, WorkspaceEvent, selectors};
use gpui::{
    Context, FontWeight, InteractiveElement, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, div, prelude::FluentBuilder, px, relative,
};

use crate::pc::Tokens;
use crate::views::root::DotworkStudioView;

pub fn render_timeline(
    view: &DotworkStudioView,
    tokens: Tokens,
    cx: &mut Context<DotworkStudioView>,
) -> impl IntoElement {
    let state = view.machine.state();
    let height = state.workspace.timeline_height;
    let board = selectors::selected_board(state).cloned();

    div()
        .h(px(height))
        .w_full()
        .bg(tokens.panel)
        .border_t_1()
        .border_color(tokens.border_strong)
        .flex()
        .flex_col()
        .child(match board {
            None => div()
                .flex_1()
                .flex()
                .items_center()
                .justify_center()
                .text_size(px(12.0))
                .text_color(tokens.muted)
                .child("Select a canvas to edit its timeline.")
                .into_any_element(),
            Some(board) => {
                let bid = board.id;
                let total = board.timeline.total_secs.max(1.0);
                let playhead = board.timeline.playhead_secs;
                let clips = board.timeline.clips.clone();
                let first_num_dial = board.look.as_ref().and_then(|l| {
                    l.visible_dials().into_iter().find_map(|d| match d.kind {
                        DialKind::Number { min, max, .. } => {
                            Some((d.id.clone(), min, max))
                        }
                        _ => None,
                    })
                });

                div()
                    .flex_1()
                    .flex()
                    .flex_col()
                    // Drawer control bar
                    .child(
                        div()
                            .px(tokens.space04)
                            .py(px(7.0))
                            .border_b_1()
                            .border_color(tokens.border)
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(10.0))
                                    .child(
                                        div()
                                            .text_size(px(11.5))
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(tokens.ink)
                                            .child("Timeline"),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(11.0))
                                            .text_color(tokens.muted)
                                            .child(format!("{playhead:.2}s / {total:.1}s")),
                                    )
                                    // Scrub time steps
                                    .children([0.0, 1.5, 3.0, 4.5, 6.0].into_iter().map(|sec| {
                                        div()
                                            .id(SharedString::from(format!("tl-scrub-{sec}")))
                                            .px(px(6.0))
                                            .py(px(2.0))
                                            .rounded(px(4.0))
                                            .bg(tokens.surface)
                                            .cursor_pointer()
                                            .text_size(px(10.5))
                                            .text_color(tokens.muted)
                                            .hover(|s| s.bg(tokens.surface_hover).text_color(tokens.ink))
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                this.dispatch(
                                                    DotworkEvent::Canvas(
                                                        CanvasEvent::TimelinePlayheadScrubbed {
                                                            board_id: bid,
                                                            secs: sec,
                                                        },
                                                    ),
                                                    cx,
                                                );
                                            }))
                                            .child(format!("{sec:.1}s"))
                                    })),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(6.0))
                                    .when_some(first_num_dial, |el, (did, min, max)| {
                                        el.child(
                                            div()
                                                .id("tl-add-clip")
                                                .px(px(8.0))
                                                .py(px(4.0))
                                                .rounded(tokens.radius_sm)
                                                .bg(tokens.accent_soft)
                                                .border_1()
                                                .border_color(tokens.accent_border)
                                                .cursor_pointer()
                                                .text_size(px(11.0))
                                                .text_color(tokens.ink)
                                                .on_click(cx.listener(move |this, _, _, cx| {
                                                    this.dispatch(
                                                        DotworkEvent::Canvas(
                                                            CanvasEvent::TimelineClipAdded {
                                                                board_id: bid,
                                                                dial_id: did.clone(),
                                                                from: min,
                                                                to: max,
                                                            },
                                                        ),
                                                        cx,
                                                    );
                                                }))
                                                .child("+ Add Clip"),
                                        )
                                    })
                                    .child(
                                        div()
                                            .id("tl-close")
                                            .px(px(8.0))
                                            .py(px(4.0))
                                            .rounded(tokens.radius_sm)
                                            .bg(tokens.surface)
                                            .cursor_pointer()
                                            .text_size(px(11.0))
                                            .text_color(tokens.muted)
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.dispatch(
                                                    DotworkEvent::Workspace(
                                                        WorkspaceEvent::TimelineToggled,
                                                    ),
                                                    cx,
                                                );
                                            }))
                                            .child("Hide"),
                                    ),
                            ),
                    )
                    // Clip lanes
                    .child(
                        div()
                            .flex_1()
                            .p(tokens.space03)
                            .flex()
                            .flex_col()
                            .gap(px(6.0))
                            .when(clips.is_empty(), |el| {
                                el.child(
                                    div()
                                        .text_size(px(12.0))
                                        .text_color(tokens.muted)
                                        .child("No clips yet. Click + Add Clip or ◆ on any number dial to animate it over time."),
                                )
                            })
                            .children(clips.into_iter().map(|clip| {
                                let cid = clip.id;
                                let left_frac = (clip.start_secs / total).clamp(0.0, 0.95) as f32;
                                let width_frac =
                                    (clip.duration_secs / total).clamp(0.08, 1.0 - left_frac as f64) as f32;
                                div()
                                    .h(px(28.0))
                                    .w_full()
                                    .flex()
                                    .items_center()
                                    .gap(px(8.0))
                                    .child(
                                        div()
                                            .w(px(110.0))
                                            .text_size(px(11.5))
                                            .text_color(tokens.prose)
                                            .child(clip.dial_id.clone()),
                                    )
                                    .child(
                                        div()
                                            .relative()
                                            .flex_1()
                                            .h(px(22.0))
                                            .rounded(px(4.0))
                                            .bg(tokens.bg)
                                            .child(
                                                div()
                                                    .absolute()
                                                    .left(relative(left_frac))
                                                    .w(relative(width_frac))
                                                    .top(px(2.0))
                                                    .bottom(px(2.0))
                                                    .rounded(px(4.0))
                                                    .bg(tokens.accent_soft)
                                                    .border_1()
                                                    .border_color(tokens.accent_border)
                                                    .px(px(6.0))
                                                    .flex()
                                                    .items_center()
                                                    .text_size(px(10.0))
                                                    .text_color(tokens.ink)
                                                    .child(format!(
                                                        "{:.2} → {:.2}",
                                                        clip.from, clip.to
                                                    )),
                                            ),
                                    )
                                    .child(
                                        div()
                                            .id(SharedString::from(format!("clip-rm-{cid}")))
                                            .px(px(6.0))
                                            .py(px(2.0))
                                            .rounded(px(4.0))
                                            .bg(tokens.danger_bg)
                                            .text_color(tokens.danger_ink)
                                            .cursor_pointer()
                                            .text_size(px(10.5))
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                this.dispatch(
                                                    DotworkEvent::Canvas(
                                                        CanvasEvent::TimelineClipRemoved {
                                                            board_id: bid,
                                                            clip_id: cid,
                                                        },
                                                    ),
                                                    cx,
                                                );
                                            }))
                                            .child("×"),
                                    )
                            })),
                    )
                    .into_any_element()
            }
        })
}
