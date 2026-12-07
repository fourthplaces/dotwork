//! Typing into a value. One field is open at a time. Return applies what's typed, Escape leaves
//! the value as it was, Tab and Shift-Tab apply and move to the next or previous field, and a
//! click elsewhere applies and closes it.
//!
//! The rows are built by free functions each frame, so which field is open and what's been
//! typed live here, in thread-locals, rather than being threaded through every row.

use std::cell::RefCell;
use std::rc::Rc;

use gpui::{AnyElement, SharedString, prelude::*};
use native_gpui::native_text_field;

/// A borderless native field draws its text higher and further in than the resting text it
/// replaces. A field's wrapper moves by these to put the glyphs back: down, and out on each side.
pub(super) const EDIT_DROP: f32 = 4.;
pub(super) const EDIT_LEADING: f32 = -3.;
pub(super) const EDIT_TRAILING: f32 = -2.;

/// Applies typed text to whatever a field edits.
pub type Apply = Rc<dyn Fn(&str, &mut gpui::App)>;

/// What typing into a field applies, and what's typed so far.
struct Draft {
    key: String,
    text: Option<String>,
    apply: Apply,
    /// It has had focus, so losing it means someone left.
    focused: bool,
}

thread_local! {
    /// The value being typed into, by key. Only one field edits at a time, and the rows are built
    /// by free functions, so it lives here rather than threaded through every row.
    pub(super) static EDITING: RefCell<Option<String>> = const { RefCell::new(None) };
    pub(super) static DRAFT: RefCell<Option<Draft>> = const { RefCell::new(None) };
    /// Value fields in the order they're drawn, for Tab.
    pub(super) static ORDER: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
}

/// Open `key` for typing, or close the open field. Leaving a field for another applies what was
/// typed in it, as Tab and a click elsewhere do in any Mac form.
pub fn set_editing(key: Option<String>, cx: &mut gpui::App) {
    if let Some(draft) = DRAFT.take() {
        if key.as_deref() == Some(draft.key.as_str()) {
            DRAFT.set(Some(draft));
        } else if let Some(text) = &draft.text {
            (draft.apply)(text, cx);
        }
    }
    EDITING.with_borrow_mut(|e| *e = key);
    crate::project::with_project(cx, |_, cx| cx.notify());
}

/// Apply what's typed in the open field and close it, as when the selection moves on.
pub fn end_typing(cx: &mut gpui::App) {
    if EDITING.with_borrow(Option::is_some) {
        set_editing(None, cx);
    }
}

/// Close the open field and drop what's typed in it, as when what it edited is gone.
pub fn discard_typing(cx: &mut gpui::App) {
    DRAFT.set(None);
    end_typing(cx);
}

/// Whether someone is typing in a text field in any of the app's windows.
pub fn is_typing() -> bool {
    typing_field().is_some()
}

/// A click outside the open field: apply what's typed, close it, and give the keyboard back.
pub fn click_outside_field(window: &mut gpui::Window, cx: &mut gpui::App) {
    if EDITING.with_borrow(Option::is_some) {
        set_editing(None, cx);
        native_gpui::focus_gpui(window);
    }
}

/// Close the open field without applying anything more, and give the keyboard back to the app.
fn close_field(window: &mut gpui::Window, cx: &mut gpui::App) {
    DRAFT.set(None);
    set_editing(None, cx);
    native_gpui::focus_gpui(window);
}

/// The text field for typing a value: Return applies it, Escape leaves it as it was, Tab and
/// Shift-Tab apply it and move to the next or previous field.
pub fn edit_field(key: &str, shown: &str, font: f32, apply: Apply) -> AnyElement {
    // NativeGPUI sets a field back to the text it's given, so give it what's been typed.
    let text = DRAFT.with_borrow_mut(|d| match d {
        Some(d) if d.key == key => {
            d.apply = apply.clone();
            d.text.clone()
        }
        _ => {
            *d = Some(Draft { key: key.to_owned(), text: None, apply: apply.clone(), focused: false });
            None
        }
    });
    let text = text.as_deref().unwrap_or(shown);
    // Return or Tab on text nobody changed isn't an edit. Applying it would write the rounded
    // number on screen over the exact value behind it.
    let apply: Apply = {
        let shown = shown.to_owned();
        Rc::new(move |text, cx| {
            if text != shown {
                apply(text, cx)
            }
        })
    };
    let (submit, tabbed, from) = (apply.clone(), apply, key.to_owned());
    native_text_field(SharedString::from(format!("edit-{key}")), text)
        .borderless()
        .font_size(font)
        .stretch()
        .editing(0..text.encode_utf16().count())
        .on_change(|t, _, _| {
            DRAFT.with_borrow_mut(|d| {
                if let Some(d) = d {
                    d.text = Some(t.clone());
                }
            })
        })
        .on_submit(move |t, window, cx| {
            DRAFT.set(None);
            submit(t, cx);
            close_field(window, cx);
        })
        .on_cancel(|_, window, cx| close_field(window, cx))
        .on_command(&["insertTab:", "insertBacktab:"], move |command, t, window, cx| {
            DRAFT.set(None);
            tabbed(t, cx);
            let forward = command == "insertTab:";
            let next = ORDER.with_borrow(|o| {
                let i = o.iter().position(|k| *k == from)?;
                if forward { o.get(i + 1).cloned() } else { i.checked_sub(1).and_then(|i| o.get(i).cloned()) }
            });
            match next {
                Some(next) => set_editing(Some(next), cx),
                None => close_field(window, cx),
            }
        })
        .into_any_element()
}

/// Runs after each frame with a field open. NativeGPUI's text field has no alignment, so a
/// number's field is right-aligned here, before AppKit first draws it. A field that had focus
/// and lost it (a click elsewhere) closes, applying what was typed.
pub fn watch_typing(cx: &mut gpui::App) {
    let Some(key) = EDITING.with_borrow(Clone::clone) else { return };
    match typing_field() {
        Some(field) => {
            if key.starts_with("value-") {
                right_align(&field);
            }
            DRAFT.with_borrow_mut(|d| {
                if let Some(d) = d {
                    d.focused = true;
                }
            });
        }
        None => {
            if DRAFT.with_borrow(|d| d.as_ref().is_some_and(|d| d.focused)) {
                set_editing(None, cx);
            }
        }
    }
}

/// The text field being typed into, in any of the app's windows.
fn typing_field() -> Option<objc2::rc::Retained<objc2_app_kit::NSTextField>> {
    use objc2_app_kit::{NSApplication, NSTextField, NSTextView};
    let mtm = objc2_foundation::MainThreadMarker::new()?;
    // Other windows can hold text views of their own as first responder, so match on the
    // field the editor serves.
    NSApplication::sharedApplication(mtm).windows().iter().find_map(|w| {
        let editor = w.firstResponder()?.downcast::<NSTextView>().ok().filter(|e| e.isFieldEditor())?;
        let field: Option<objc2::rc::Retained<objc2::runtime::AnyObject>> = unsafe { objc2::msg_send![&*editor, delegate] };
        field?.downcast::<NSTextField>().ok()
    })
}

fn right_align(field: &objc2_app_kit::NSTextField) {
    use objc2_app_kit::NSTextAlignment;
    // A field mid-edit ignores a new alignment, and AppKit lays out the editor as editing
    // begins. So stop, align, and start again. Nothing's typed yet, so stopping loses nothing,
    // and `selectText` selects it all, as `editing` did.
    if field.alignment() != NSTextAlignment::Right {
        field.abortEditing();
        field.setAlignment(NSTextAlignment::Right);
        // SAFETY: main thread; a nil sender is allowed.
        unsafe { field.selectText(None) };
    }
}
