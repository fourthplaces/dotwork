//! A clip's editor: a panel over its bar with the clip's curve, its length, and the values it
//! goes from and to.

use std::rc::Rc;

use gpui::{AnyElement, Context, div, point, prelude::*, px};
use native_gpui::tokens::{SystemColor, system_color};
use native_gpui::{ButtonBezel, native_button, native_label};

use super::shelf::{BARS, SHELF};
use super::{Clip, MIN_CLIP, round2};
use crate::inspector::{SetTransition, number_row, transition_rows};
use crate::model::{DialKind, format_number, parse_number};
use crate::project::Project;
use crate::transition::Transition;
use crate::text;

/// The panel's corner radius and its width.
const RADIUS: f32 = 14.;
const POPOVER: f32 = 280.;
/// The panel's header: its height, and the room left of the title and right of the buttons.
const HEADER: f32 = 36.;
const HEADER_LEFT: f32 = 16.;
const HEADER_RIGHT: f32 = 8.;
/// The header's remove and close buttons.
const BUTTON: f32 = 24.;
/// Room under the last row.
const FOOT: f32 = 6.;
/// The panel's shadow: how dark, how far down, and how soft.
const SHADOW_OPACITY: f32 = 0.5;
const SHADOW_DROP: f32 = 8.;
const SHADOW_BLUR: f32 = 32.;
/// Room between the panel's bottom and the shelf's top.
const LIFT: f32 = 8.;
/// The closest the panel comes to the window's edges.
const WINDOW_MARGIN: f32 = 12.;

/// What asking for a clip's editor gives back.
pub enum Editor {
    Shown(AnyElement),
    /// Its bar hasn't been painted yet, so there's nowhere to put it until the next frame.
    NextFrame,
    Gone,
}

impl Project {
    /// The editor over the bar of clip `ci` (an id): its curve, its length, and where it goes
    /// from and to.
    pub fn clip_editor(&mut self, ci: u64, cx: &mut Context<Self>) -> Editor {
        let Some(i) = self.selected else { return Editor::Gone };
        let board = &self.boards[i];
        let Some(clip) = board.timeline.clips.iter().find(|c| c.id == ci).cloned() else { return Editor::Gone };
        let length = board.timeline.length;
        let Some(dial) = board.look.dial(&clip.dial).cloned() else { return Editor::Gone };
        let DialKind::Number { min, max, step, ref unit } = dial.kind else { return Editor::Gone };
        let (Some(bar), Some(shelf)) = (BARS.with_borrow(|b| b.get(&ci).copied()), SHELF.with_borrow(|s| *s)) else {
            return Editor::NextFrame;
        };
        let this = cx.entity().downgrade();

        let set: SetTransition = {
            let this = this.clone();
            Rc::new(move |f, cx| {
                this.update(cx, |p, cx| {
                    p.edit_clip(
                        ci,
                        |c, length| {
                            let mut t = Transition { duration: c.length, ..c.transition };
                            f(&mut t);
                            c.length = round2(t.duration.clamp(MIN_CLIP, (length - c.at).max(MIN_CLIP)));
                            c.transition = Transition { duration: c.length, ..t };
                        },
                        cx,
                    )
                })
                .ok();
            })
        };
        let mut body = vec![];
        body.extend(transition_rows("clip", Transition { duration: clip.length, ..clip.transition }, (MIN_CLIP, length), cx, set));
        for (end, name, v) in [(0, "From", clip.from), (1, "To", clip.to)] {
            let (slide, typed) = (this.clone(), this.clone());
            let put = move |c: &mut Clip, v: f64| if end == 0 { c.from = v } else { c.to = v };
            body.push(number_row(
                &format!("clip-{name}"),
                name,
                v,
                (min, max),
                Some(step),
                &format_number(v, step, unit.as_deref()),
                move |v, cx| {
                    slide.update(cx, |p, cx| p.edit_clip(ci, |c, _| put(c, v), cx)).ok();
                },
                move |text, cx| {
                    if let Some(v) = parse_number(text) {
                        typed.update(cx, |p, cx| p.edit_clip(ci, |c, _| put(c, v.clamp(min, max)), cx)).ok();
                    }
                },
            ));
        }

        let close = this.clone();
        let remove = this.clone();
        let header = div()
            .h(px(HEADER))
            .pl(px(HEADER_LEFT))
            .pr(px(HEADER_RIGHT))
            .flex()
            .items_center()
            .child(div().flex_1().min_w_0().child(native_label("clip-title", &dial.label).font_size(px(text::BODY)).weight(gpui::FontWeight::SEMIBOLD)))
            .child(
                native_button("clip-remove", "")
                    .symbol("trash")
                    .bezel_style(ButtonBezel::Toolbar)
                    .border_on_hover(true)
                    .square(BUTTON)
                    .on_click(move |_, _, cx| {
                        remove.update(cx, |p, cx| p.remove_clip(ci, cx)).ok();
                    }),
            )
            .child(
                native_button("clip-close", "")
                    .symbol("xmark")
                    .bezel_style(ButtonBezel::Toolbar)
                    .border_on_hover(true)
                    .square(BUTTON)
                    .on_click(move |_, _, cx| {
                        close.update(cx, |p, cx| p.set_open(None, cx)).ok();
                    }),
            );

        let panel = div()
            .id("clip-editor")
            .occlude()
            .w(px(POPOVER))
            .rounded(px(RADIUS))
            .border_1()
            .border_color(system_color(SystemColor::Separator))
            .shadow(vec![gpui::BoxShadow {
                color: gpui::black().opacity(SHADOW_OPACITY),
                offset: point(px(0.), px(SHADOW_DROP)),
                blur_radius: px(SHADOW_BLUR),
                spread_radius: px(0.),
                inset: false,
            }])
            .pb(px(FOOT))
            .bg(system_color(SystemColor::WindowBackground))
            .child(header)
            .children(body)
            // Presses inside stay inside.
            .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation());
        // Centered over the bar, above the shelf, clear of the native buttons in its header.
        let at = point(bar.origin.x + bar.size.width / 2., shelf.origin.y - px(LIFT));
        Editor::Shown(
            gpui::deferred(gpui::anchored().position(at).anchor(gpui::Anchor::BottomCenter).snap_to_window_with_margin(px(WINDOW_MARGIN)).child(panel))
                .with_priority(1)
                .into_any_element(),
        )
    }
}
