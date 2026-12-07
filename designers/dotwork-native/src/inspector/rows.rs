//! The row shapes every tab is built from: a section's heading and rule, a full-width control,
//! a name with a compact control beside it, a number, and a boxed value you can type into.

use std::rc::Rc;

use gpui::{AnyElement, SharedString, div, prelude::*, px};
use native_gpui::native_label;
use native_gpui::tokens::{SystemColor, system_color};

use super::INSET;
use super::field::{EDIT_DROP, EDIT_LEADING, EDIT_TRAILING, EDITING, ORDER, edit_field, set_editing};
use super::scrub::{self, scrub_field};
use crate::text;

/// Room above and below a section's heading.
const HEADING_TOP: f32 = 12.;
const HEADING_BOTTOM: f32 = 8.;
/// Room above a section's rule.
const RULE_TOP: f32 = 8.;
/// Room under a full-width row: a control, a number, a pad.
pub(super) const FULL_BOTTOM: f32 = 6.;
/// Room under a one-line row, and under anything that opens beneath one.
pub(super) const LINE_BOTTOM: f32 = 8.;
/// Room between a one-line row's name and its control.
const LINE_GAP: f32 = 8.;
/// A value box's height.
const BOX_HEIGHT: f32 = 22.;

/// A section's bold title.
pub(crate) fn heading(title: &str) -> AnyElement {
    div()
        .px(px(INSET))
        .pt(px(HEADING_TOP))
        .pb(px(HEADING_BOTTOM))
        .child(
            native_label(SharedString::from(format!("heading-{title}")), title)
                .font_size(px(text::CALLOUT))
                .weight(gpui::FontWeight::BOLD),
        )
        .into_any_element()
}

/// A hairline between sections.
pub(crate) fn rule() -> AnyElement {
    div().mx(px(INSET)).mt(px(RULE_TOP)).h(px(1.)).bg(system_color(SystemColor::Separator)).into_any_element()
}

/// A control the column's full width.
pub(crate) fn full(control: AnyElement) -> AnyElement {
    div().px(px(INSET)).pb(px(FULL_BOTTOM)).child(control).into_any_element()
}

fn name(key: &str, label: &str) -> AnyElement {
    // Single line: a wrapping label has no width of its own inside a flexible row. Number
    // rows give the name the whole line, so it only shares space in one-line rows.
    native_label(SharedString::from(format!("name-{key}")), label).font_size(px(text::CALLOUT)).into_any_element()
}

/// Name on the leading side, a compact control on the trailing side, one line.
pub(crate) fn line_row(key: &str, label: &str, control: AnyElement) -> AnyElement {
    div()
        .px(px(INSET))
        .pb(px(LINE_BOTTOM))
        .flex()
        .items_center()
        .gap(px(LINE_GAP))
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
        .pb(px(FULL_BOTTOM))
        .child(scrub_field(key, label, value, range, step, shown, on_slide, on_type))
        .into_any_element()
}

/// A value at rest: a filled box. A click turns it into a field with the text selected.
pub(crate) fn value_box(key: &str, shown: &str, width: f32, on_type: impl Fn(&str, &mut gpui::App) + 'static) -> AnyElement {
    ORDER.with_borrow_mut(|o| o.push(key.to_owned()));
    let base = div()
        .flex_none()
        .w(px(width))
        .h(px(BOX_HEIGHT))
        .px(px(scrub::PAD))
        .flex()
        .items_center()
        .rounded(px(scrub::RADIUS))
        .bg(system_color(SystemColor::TertiarySystemFill));
    if EDITING.with_borrow(|e| e.as_deref() == Some(key)) {
        // The field's own text inset sits its glyphs higher and further in than the resting text;
        // these offsets put them where the resting text was, so nothing moves on click.
        return base
            .child(div().flex_1().relative().top(px(EDIT_DROP)).mr(px(EDIT_TRAILING)).ml(px(EDIT_LEADING)).child(edit_field(key, shown, text::CALLOUT, Rc::new(on_type))))
            .into_any_element();
    }
    let key = key.to_owned();
    base.id(SharedString::from(format!("box-{key}")))
        .cursor_text()
        .on_click(move |_, _, cx| set_editing(Some(key.clone()), cx))
        .child(div().w_full().text_size(px(text::CALLOUT)).text_color(system_color(SystemColor::Label)).child(shown.to_owned()))
        .into_any_element()
}
