//! The Assist tab: the canvas's thread with Claude, the looks Claude staged (pick one to try
//! it on the canvas, then keep it or dismiss them all) and the field for asking.

use gpui::{AnyElement, Context, div, prelude::*, px};
use native_gpui::tokens::{SystemColor, system_color};
use native_gpui::{ButtonBezel, ControlSize, native_button, native_text_field};

use super::INSET;
use super::rows::rule;
use crate::assist::Sender;
use crate::project::Project;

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
    pub fn looks(&self, i: usize, cx: &mut Context<Self>) -> AnyElement {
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
    pub fn ask_field(&mut self, cx: &mut Context<Self>) -> AnyElement {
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
