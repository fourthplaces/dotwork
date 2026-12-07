//! The inspector: the selected canvas's dials (Style), its motion (Motion) and the assistant
//! (Assist), in a column GPUI draws over a native sidebar material.
//!
//! Layout, the same on every tab: the canvas header at one top inset, then sections with a
//! bold heading, separated by hairline rules. Numbers are full-width scrub fields: drag across
//! one to set it, click to type. Labels from the bundle show as written.
//!
//! | File            | What's in it                                                     |
//! |-----------------|------------------------------------------------------------------|
//! | `mod.rs`        | the column itself, its resizable edge and the canvas header      |
//! | `style.rs`      | the Style tab: a row per dial, pads for dials that pair up       |
//! | `motion.rs`     | the Motion tab, and the transition editor the timeline reuses    |
//! | `assist_tab.rs` | the Assist tab: the thread, staged looks and the ask field       |
//! | `rows.rs`       | the row shapes every tab is built from                           |
//! | `scrub.rs`      | the number field that's also a slider                            |
//! | `field.rs`      | typing into a value: one field at a time, Return, Escape and Tab |

mod assist_tab;
mod field;
mod motion;
mod rows;
mod scrub;
mod style;

pub(crate) use field::{click_outside_field, discard_typing, end_typing, is_typing};
pub(crate) use motion::{SetTransition, transition_rows};
pub(crate) use rows::number_row;
pub(crate) use scrub::NoGhost;

use gpui::{AnyElement, Context, div, prelude::*, px};
use native_gpui::tokens::{SystemColor, system_color};
use native_gpui::{LabelAlign, native_button, native_label, native_text_field};

use self::field::{EDITING, ORDER, watch_typing};
use self::scrub::DRAGGING;
use crate::canvases::FRAMES;
use crate::project::Project;
use crate::toolbar::Tab;
use crate::text;

/// The narrowest the column drags to.
pub const MIN_WIDTH: f32 = 280.;

/// The widest the column drags to.
pub const MAX_WIDTH: f32 = 420.;

/// The column's width until someone drags its edge.
pub const DEFAULT_WIDTH: f32 = 300.;
/// The column's side padding, which every row shares.
const INSET: f32 = 16.;
/// Room for a load problem under the canvas's name: three lines of small text.
const PROBLEM_HEIGHT: f32 = 44.;
/// Room under the last row, so it scrolls clear of the column's bottom edge.
const SCROLL_BOTTOM: f32 = 24.;
/// How wide the strip on the column's leading edge is that drags to resize. Half is outside.
const EDGE_GRAB: f32 = 6.;
/// Room above an empty canvas's "No Project" message.
const NO_PROJECT_TOP: f32 = 48.;
/// Room under the canvas header, before the first section's rule.
const HEADER_BOTTOM: f32 = 12.;
/// Room between the canvas's name and its frame size.
const HEADER_GAP: f32 = 2.;
/// The height of the field that holds the canvas's name.
const NAME_HEIGHT: f32 = 24.;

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
                            .font_size(px(text::BODY))
                            .color(SystemColor::SecondaryLabel)
                            .align(LabelAlign::Center),
                    )
                    .into_any_element(),
            ],
            Some(i) if self.boards[i].stage.is_none() => vec![self.canvas_header(cx), self.no_project(self.boards[i].id, cx)],
            Some(_) => {
                let mut body = vec![self.canvas_header(cx)];
                body.extend(match self.tab {
                    Tab::Style => self.style_tab(cx),
                    Tab::Motion => self.motion_tab(cx),
                    Tab::Assist => self.assist_tab(cx),
                });
                body
            }
        };
        // The scroll area runs the full height and pads its content instead, so rows scroll up under
        // the toolbar the way the canvas sits under it, rather than stopping at its edge.
        column = column.child(div().id("inspector-scroll").flex_1().overflow_y_scroll().pt(top).pb(px(SCROLL_BOTTOM)).children(body));
        if self.tab == Tab::Assist && self.stage().is_some() {
            column = column.child(self.ask_field(cx));
        }

        // The leading edge drags to resize, like a split view's divider.
        column = column.child(
            div()
                .id("inspector-edge")
                .absolute()
                .top_0()
                .bottom_0()
                .left(px(-EDGE_GRAB / 2.))
                .w(px(EDGE_GRAB))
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
            crate::prefs::set_inspector_width(self.inspector_width);
        }
    }

    // MARK: Pieces

    /// What an empty canvas's inspector shows: a way to load a project.
    pub fn no_project(&mut self, board: u64, cx: &mut Context<Self>) -> AnyElement {
        let this = cx.entity().downgrade();
        div()
            .flex()
            .flex_col()
            .items_center()
            .gap_3()
            .pt(px(NO_PROJECT_TOP))
            .px(px(INSET))
            .child(
                native_label("no-project", "No Project")
                    .font_size(px(text::BODY))
                    .color(SystemColor::SecondaryLabel)
                    .align(LabelAlign::Center),
            )
            .child(native_button("inspector-load", "Load Project…").on_click(move |_, _, cx| {
                this.update(cx, |p, cx| p.choose_project(board, cx)).ok();
            }))
            .into_any_element()
    }

    /// The selected canvas: its name, which can be edited, and its frame.
    pub fn canvas_header(&mut self, cx: &mut Context<Self>) -> AnyElement {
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
            .pb(px(HEADER_BOTTOM))
            .flex()
            .flex_col()
            .gap(px(HEADER_GAP))
            .child(
                div().h(px(NAME_HEIGHT)).child(
                    native_text_field(("canvas-name", board.id as usize), &board.title)
                        .borderless()
                        .font_size(text::TITLE)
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
                    native_label("canvas-frame", &frame).font_size(px(text::SUBHEAD)).color(SystemColor::SecondaryLabel),
                ),
            )
            .children(problem.map(|problem| {
                div().w_full().h(px(PROBLEM_HEIGHT)).child(
                    native_label("canvas-problem", &problem).font_size(px(text::SUBHEAD)).color(SystemColor::SecondaryLabel).wraps(true),
                )
            }))
            .into_any_element()
    }
}
