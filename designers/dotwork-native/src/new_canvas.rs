//! New Canvas: a sheet that sets the canvas's size, from a preset or typed, before it's made.

use gpui::{Context, Window};
use native_gpui::surfaces::{SheetResponse, present_sheet};
use objc2::MainThreadOnly;
use objc2::rc::Retained;
use objc2_app_kit::{
    NSBackingStoreType, NSBezelStyle, NSButton, NSFont, NSPopUpButton, NSTextAlignment, NSTextField, NSWindow,
    NSWindowStyleMask,
};
use objc2_foundation::{MainThreadMarker, NSPoint, NSRect, NSSize, NSString};

use crate::canvases::FRAMES;
use crate::project::Project;
use crate::text;

/// Sizes a canvas can take, in points.
const SMALLEST: f32 = 16.;
const LARGEST: f32 = 8192.;

/// The sheet's size.
const WIDTH: f64 = 360.;
const HEIGHT: f64 = 188.;
/// Room between the sheet's sides and what's in it.
const MARGIN: f64 = 20.;

/// AppKit measures up from the sheet's bottom, so each line is placed by how far its label's
/// bottom edge is below the sheet's top: the title, then a line every `LINE_PITCH`.
const TITLE_LINE: f64 = 40.;
const LINE_PITCH: f64 = 36.;
const SIZE_LINE: f64 = TITLE_LINE + LINE_PITCH;
const FIELDS_LINE: f64 = SIZE_LINE + LINE_PITCH;

/// A line of label text's height.
const LABEL_HEIGHT: f64 = 18.;
/// The width of the labels down the leading side, "Size:" and "Width:".
const LABEL_WIDTH: f64 = 64.;
/// Room between a label and the field after it.
const LABEL_GAP: f64 = 6.;

/// The preset popup's height, and how far its frame hangs below its label's bottom edge.
const POPUP_HEIGHT: f64 = 26.;
const POPUP_DROP: f64 = 5.;
/// The popup's left edge: 2 pt before the fields'.
const POPUP_X: f64 = 88.;

/// A size field's width and height, and how far its frame hangs below its label's bottom edge.
const FIELD_WIDTH: f64 = 64.;
const FIELD_HEIGHT: f64 = 22.;
const FIELD_DROP: f64 = 2.;
/// Where the width field starts: after the leading labels.
const FIELD_X: f64 = MARGIN + LABEL_WIDTH + LABEL_GAP;
/// Room between the width field and the "Height:" label.
const PAIR_GAP: f64 = 8.;
/// The "Height:" label's width, and where it and its field start.
const HEIGHT_LABEL_WIDTH: f64 = 56.;
const HEIGHT_LABEL_X: f64 = FIELD_X + FIELD_WIDTH + PAIR_GAP;
const HEIGHT_FIELD_X: f64 = HEIGHT_LABEL_X + HEIGHT_LABEL_WIDTH + LABEL_GAP;
/// The "pt" after the height field: where it starts and its width.
const UNIT_X: f64 = HEIGHT_FIELD_X + FIELD_WIDTH + LABEL_GAP;
const UNIT_WIDTH: f64 = 30.;

/// Cancel and Create: their size, the room between them, and the room under them.
const BUTTON_WIDTH: f64 = 88.;
const BUTTON_HEIGHT: f64 = 32.;
const BUTTON_GAP: f64 = 12.;
const BUTTON_BOTTOM: f64 = 16.;

fn rect(x: f64, y: f64, w: f64, h: f64) -> NSRect {
    NSRect::new(NSPoint::new(x, y), NSSize::new(w, h))
}

fn label(mtm: MainThreadMarker, text: &str, frame: NSRect, align: NSTextAlignment) -> Retained<NSTextField> {
    let label = NSTextField::labelWithString(&NSString::from_str(text), mtm);
    label.setFrame(frame);
    label.setAlignment(align);
    label
}

fn number_field(mtm: MainThreadMarker, value: f32, frame: NSRect) -> Retained<NSTextField> {
    let field = NSTextField::initWithFrame(NSTextField::alloc(mtm), frame);
    field.setStringValue(&NSString::from_str(&format!("{value:.0}")));
    field.setAlignment(NSTextAlignment::Right);
    field
}

fn push_button(mtm: MainThreadMarker, title: &str, key: &str, frame: NSRect) -> Retained<NSButton> {
    let button = NSButton::initWithFrame(NSButton::alloc(mtm), frame);
    button.setTitle(&NSString::from_str(title));
    button.setBezelStyle(NSBezelStyle::Push);
    button.setKeyEquivalent(&NSString::from_str(key));
    button
}

/// A typed size, or `None` when it isn't a number.
fn read(field: &NSTextField) -> Option<f32> {
    let text = field.stringValue().to_string();
    let n: f32 = text.trim().trim_end_matches("pt").trim().parse().ok()?;
    n.is_finite().then(|| n.clamp(SMALLEST, LARGEST).round())
}

impl Project {
    /// Show the New Canvas sheet; Create makes a canvas of the size it shows.
    pub fn new_canvas_sheet(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.sheet.as_ref().is_some_and(|s| s.is_attached()) {
            return;
        }
        let this = cx.weak_entity();
        let ended = this.clone();
        let sheet = present_sheet(
            window,
            cx,
            move |mtm, actions| {
                let sheet = unsafe {
                    NSWindow::initWithContentRect_styleMask_backing_defer(
                        NSWindow::alloc(mtm),
                        rect(0., 0., WIDTH, HEIGHT),
                        NSWindowStyleMask::Titled,
                        NSBackingStoreType::Buffered,
                        false,
                    )
                };
                let content = sheet.contentView().expect("a titled window has a content view");

                let title = label(mtm, "New Canvas", rect(MARGIN, HEIGHT - TITLE_LINE, WIDTH - 2. * MARGIN, LABEL_HEIGHT), NSTextAlignment::Left);
                title.setFont(Some(&NSFont::boldSystemFontOfSize(f64::from(text::BODY))));
                content.addSubview(&title);

                // Labels end at one edge and controls start at the next, as in a macOS form.
                content.addSubview(&label(mtm, "Size:", rect(MARGIN, HEIGHT - SIZE_LINE, LABEL_WIDTH, LABEL_HEIGHT), NSTextAlignment::Right));
                let popup = NSPopUpButton::initWithFrame_pullsDown(
                    NSPopUpButton::alloc(mtm),
                    rect(POPUP_X, HEIGHT - SIZE_LINE - POPUP_DROP, WIDTH - MARGIN - POPUP_X, POPUP_HEIGHT),
                    false,
                );
                for frame in FRAMES {
                    popup.addItemWithTitle(&NSString::from_str(frame.0));
                }
                popup.addItemWithTitle(&NSString::from_str("Custom"));
                let start = crate::prefs::new_canvas_frame();
                popup.selectItemAtIndex(start as isize);
                content.addSubview(&popup);

                let (_, _, w, h) = FRAMES[start];
                content.addSubview(&label(mtm, "Width:", rect(MARGIN, HEIGHT - FIELDS_LINE, LABEL_WIDTH, LABEL_HEIGHT), NSTextAlignment::Right));
                let width = number_field(mtm, w, rect(FIELD_X, HEIGHT - FIELDS_LINE - FIELD_DROP, FIELD_WIDTH, FIELD_HEIGHT));
                content.addSubview(&width);
                content.addSubview(&label(mtm, "Height:", rect(HEIGHT_LABEL_X, HEIGHT - FIELDS_LINE, HEIGHT_LABEL_WIDTH, LABEL_HEIGHT), NSTextAlignment::Right));
                let height = number_field(mtm, h, rect(HEIGHT_FIELD_X, HEIGHT - FIELDS_LINE - FIELD_DROP, FIELD_WIDTH, FIELD_HEIGHT));
                content.addSubview(&height);
                content.addSubview(&label(mtm, "pt", rect(UNIT_X, HEIGHT - FIELDS_LINE, UNIT_WIDTH, LABEL_HEIGHT), NSTextAlignment::Left));

                // A preset fills in its size; typing a size of your own is Custom.
                {
                    let (popup_read, width, height) = (popup.clone(), width.clone(), height.clone());
                    actions.on_action(&popup, move |_, _| {
                        let i = popup_read.indexOfSelectedItem();
                        if let Some(&(_, _, w, h)) = usize::try_from(i).ok().and_then(|i| FRAMES.get(i)) {
                            width.setStringValue(&NSString::from_str(&format!("{w:.0}")));
                            height.setStringValue(&NSString::from_str(&format!("{h:.0}")));
                        }
                    });
                }
                for field in [&width, &height] {
                    if let Some(cell) = field.cell() {
                        cell.setSendsActionOnEndEditing(true);
                    }
                    let (popup, width, height) = (popup.clone(), width.clone(), height.clone());
                    actions.on_action(field, move |_, _| {
                        let preset = usize::try_from(popup.indexOfSelectedItem()).ok().and_then(|i| FRAMES.get(i));
                        let typed = read(&width).zip(read(&height));
                        if preset.is_some_and(|&(_, _, w, h)| typed.is_some_and(|t| t != (w, h))) {
                            popup.selectItemAtIndex(popup.numberOfItems() - 1);
                        }
                    });
                }

                let cancel = push_button(mtm, "Cancel", "\u{1b}", rect(WIDTH - MARGIN - BUTTON_WIDTH - BUTTON_GAP - BUTTON_WIDTH, BUTTON_BOTTOM, BUTTON_WIDTH, BUTTON_HEIGHT));
                {
                    let this = this.clone();
                    actions.on_action(&cancel, move |_, app| {
                        this.update(app, |p, _| {
                            if let Some(s) = p.sheet.take() {
                                s.dismiss(SheetResponse::CANCEL);
                            }
                        })
                        .ok();
                    });
                }
                content.addSubview(&cancel);

                let create = push_button(mtm, "Create", "\r", rect(WIDTH - MARGIN - BUTTON_WIDTH, BUTTON_BOTTOM, BUTTON_WIDTH, BUTTON_HEIGHT));
                sheet.setInitialFirstResponder(Some(&width));
                {
                    let this = this.clone();
                    actions.on_action(&create, move |_, app| {
                        let fallback = FRAMES[0];
                        let size = (read(&width).unwrap_or(fallback.2), read(&height).unwrap_or(fallback.3));
                        this.update(app, |p, cx| {
                            if let Some(s) = p.sheet.take() {
                                s.dismiss(SheetResponse::OK);
                            }
                            p.add_canvas(size.0, size.1, cx);
                        })
                        .ok();
                    });
                }
                content.addSubview(&create);
                sheet
            },
            move |_, _, app| {
                ended.update(app, |p, _| p.sheet = None).ok();
            },
        );
        self.sheet = Some(sheet);
    }
}
