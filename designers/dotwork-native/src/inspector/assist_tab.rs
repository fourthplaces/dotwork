//! The Assist tab: the canvas's thread with Claude, the looks Claude staged (pick one to try
//! it on the canvas, then keep it or dismiss them all) and the field for asking.

use gpui::{AnyElement, Context, div, prelude::*, px};
use native_gpui::tokens::{SystemColor, system_color};
use native_gpui::{ButtonBezel, ControlSize, native_button, native_text_field};

use super::INSET;
use super::field::EDIT_LEADING;
use super::rows::rule;
use crate::assist::Sender;
use crate::project::Project;
use crate::text;

/// Room above the line an empty thread shows.
const EMPTY_TOP: f32 = 28.;

/// Room above the thread, and between its messages.
const THREAD_TOP: f32 = 12.;
const MESSAGE_GAP: f32 = 10.;
/// Your own message's bubble: its widest, its padding across and down, and its corner radius.
const BUBBLE_MAX_WIDTH: f32 = 220.;
const BUBBLE_PAD_X: f32 = 10.;
const BUBBLE_PAD_Y: f32 = 6.;
const BUBBLE_RADIUS: f32 = 13.;
/// Room between "Claude" and what Claude said.
const SENDER_GAP: f32 = 2.;
/// The app's note sits this much closer to the message above than `MESSAGE_GAP`.
const NOTE_LIFT: f32 = 6.;

/// The staged looks' panel: the room above it, its padding, its corner radius, and the room
/// between its rows.
const PANEL_TOP: f32 = 12.;
const PANEL_PAD: f32 = 8.;
const PANEL_RADIUS: f32 = 9.;
const PANEL_GAP: f32 = 4.;
/// How far in the panel's title sits, to line up with the rows' letters.
const PANEL_TITLE_INSET: f32 = 4.;
/// A staged look's row: its padding, its corner radius, and the room between its columns.
const LOOK_PAD: f32 = 6.;
const LOOK_RADIUS: f32 = 6.;
const LOOK_GAP: f32 = 8.;
/// The round tag that holds a look's letter.
const TAG_SIZE: f32 = 18.;
/// A look lists this many of the dials it changes, then counts the rest.
const MAX_NAMES: usize = 3;
/// The checkmark on the look that's showing: its point size, its column's width, and how far
/// down it sits to meet the look's first line.
const CHECK_SIZE: f32 = 11.;
const CHECK_SLOT: f32 = 12.;
const CHECK_TOP: f32 = 3.;
/// Room above the Keep button.
const KEEP_TOP: f32 = 4.;

/// The ask box's height, its side padding, and the room above and below it.
const ASK_HEIGHT: f32 = 28.;
const ASK_PAD_X: f32 = 10.;
const ASK_PAD_Y: f32 = 12.;
/// Sits a borderless field's text on the middle of the ask box.
const ASK_NUDGE: f32 = 3.;

impl Project {
    pub fn assist_tab(&mut self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let Some(i) = self.selected else { return Vec::new() };
        let assist = &self.boards[i].assist;
        let mut out = vec![rule()];
        if assist.thread.is_empty() && assist.looks.is_empty() {
            out.push(
                div()
                    .px(px(INSET))
                    .pt(px(EMPTY_TOP))
                    .flex()
                    .justify_center()
                    .text_size(px(text::BODY))
                    .text_color(system_color(SystemColor::SecondaryLabel))
                    .child("Ask Claude to change this canvas.")
                    .into_any_element(),
            );
            return out;
        }

        let mut thread = div().px(px(INSET)).pt(px(THREAD_TOP)).flex().flex_col().gap(px(MESSAGE_GAP));
        for m in &assist.thread {
            thread = thread.child(match m.from {
                Sender::You => div()
                    .flex()
                    .justify_end()
                    .child(
                        div()
                            .max_w(px(BUBBLE_MAX_WIDTH))
                            .px(px(BUBBLE_PAD_X))
                            .py(px(BUBBLE_PAD_Y))
                            .rounded(px(BUBBLE_RADIUS))
                            .bg(system_color(SystemColor::ControlAccent))
                            .text_size(px(text::BODY))
                            .text_color(gpui::white())
                            .child(m.text.clone()),
                    )
                    .into_any_element(),
                Sender::Claude => div()
                    .flex()
                    .flex_col()
                    .gap(px(SENDER_GAP))
                    .child(
                        div()
                            .text_size(px(text::SUBHEAD))
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(system_color(SystemColor::SecondaryLabel))
                            .child("Claude"),
                    )
                    .child(div().text_size(px(text::BODY)).text_color(system_color(SystemColor::Label)).child(m.text.clone()))
                    .into_any_element(),
                Sender::App => div()
                    .mt(px(-NOTE_LIFT))
                    .flex()
                    .justify_end()
                    .text_size(px(text::SUBHEAD))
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
    pub fn looks(&self, i: usize, cx: &mut Context<Self>) -> AnyElement {
        let this = cx.entity().downgrade();
        let assist = &self.boards[i].assist;
        let look = &self.boards[i].look;
        let dial_name = |id: &str| look.dial(id).map_or(id.to_owned(), |d| d.label.clone());
        let dismiss = this.clone();
        let mut panel = div()
            .mx(px(INSET))
            .mt(px(PANEL_TOP))
            .p(px(PANEL_PAD))
            .rounded(px(PANEL_RADIUS))
            .bg(system_color(SystemColor::QuinarySystemFill))
            .flex()
            .flex_col()
            .gap(px(PANEL_GAP))
            .child(
                div()
                    .pl(px(PANEL_TITLE_INSET))
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_size(px(text::CALLOUT))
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
            let mut names: Vec<String> = look.set.iter().take(MAX_NAMES).map(|(id, _)| dial_name(id)).collect();
            if look.set.len() > MAX_NAMES {
                names.push(format!("{} more", look.set.len() - MAX_NAMES));
            }
            let toggle = this.clone();
            let check = showing
                .then(|| {
                    let color = native_gpui::tokens::SymbolColor::Hierarchical(SystemColor::ControlAccent);
                    native_gpui::tokens::sf_symbol_colored("checkmark", px(CHECK_SIZE), gpui::FontWeight::SEMIBOLD, &color)
                })
                .flatten();
            panel = panel.child(
                div()
                    .id(("look", k))
                    .p(px(LOOK_PAD))
                    .rounded(px(LOOK_RADIUS))
                    .flex()
                    .gap(px(LOOK_GAP))
                    .when(showing, |d| d.bg(system_color(SystemColor::UnemphasizedSelectedContentBackground)))
                    .hover(|d| d.bg(system_color(SystemColor::QuaternarySystemFill)))
                    .on_click(move |_, _, cx| {
                        toggle.update(cx, |p, cx| p.preview_look((!showing).then_some(k), cx)).ok();
                    })
                    .child(
                        div()
                            .flex_none()
                            .size(px(TAG_SIZE))
                            .rounded_full()
                            .flex()
                            .items_center()
                            .justify_center()
                            .text_size(px(text::FOOTNOTE))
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
                                    .text_size(px(text::BODY))
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(system_color(SystemColor::Label))
                                    .child(look.label.clone()),
                            )
                            .when(!look.rationale.is_empty(), |d| {
                                d.child(
                                    div()
                                        .text_size(px(text::CALLOUT))
                                        .text_color(system_color(SystemColor::SecondaryLabel))
                                        .child(look.rationale.clone()),
                                )
                            })
                            .child(
                                div()
                                    .text_size(px(text::SUBHEAD))
                                    .text_color(system_color(SystemColor::TertiaryLabel))
                                    .child(names.join(" · ")),
                            ),
                    )
                    .child(div().flex_none().w(px(CHECK_SLOT)).pt(px(CHECK_TOP)).children(check.map(|c| c.img()))),
            );
        }
        if assist.previewing.is_some() {
            let keep = this.clone();
            panel = panel.child(
                div().flex().justify_end().pt(px(KEEP_TOP)).child(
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
    pub fn ask_field(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let draft = self.selected.map(|i| self.boards[i].assist.draft.clone()).unwrap_or_default();
        let this = cx.entity().downgrade();
        let edit = this.clone();
        div()
            .flex_none()
            .border_t_1()
            .border_color(system_color(SystemColor::Separator))
            .px(px(INSET))
            .py(px(ASK_PAD_Y))
            .child(
                // A borderless field in a filled, rounded box, like the inspector's value fields.
                div()
                    .h(px(ASK_HEIGHT))
                    .px(px(ASK_PAD_X))
                    .rounded(px(ASK_HEIGHT / 2.))
                    .bg(system_color(SystemColor::TertiarySystemFill))
                    .flex()
                    .items_center()
                    .child(div().flex_1().relative().top(px(ASK_NUDGE)).ml(px(EDIT_LEADING)).child(
                native_text_field("ask-field", &draft)
                    .placeholder("Ask Claude")
                    .borderless()
                    .font_size(text::BODY)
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
