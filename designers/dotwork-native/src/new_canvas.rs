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

/// Sizes a canvas can take, in points.
const SMALLEST: f32 = 16.;
const LARGEST: f32 = 8192.;

const WIDTH: f64 = 360.;
const HEIGHT: f64 = 188.;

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

                let title = label(mtm, "New Canvas", rect(20., HEIGHT - 40., 320., 18.), NSTextAlignment::Left);
                title.setFont(Some(&NSFont::boldSystemFontOfSize(13.)));
                content.addSubview(&title);

                // Labels end at one edge and controls start at the next, as in a macOS form.
                content.addSubview(&label(mtm, "Size:", rect(20., HEIGHT - 76., 64., 18.), NSTextAlignment::Right));
                let popup = NSPopUpButton::initWithFrame_pullsDown(
                    NSPopUpButton::alloc(mtm),
                    rect(88., HEIGHT - 81., 252., 26.),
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
                content.addSubview(&label(mtm, "Width:", rect(20., HEIGHT - 112., 64., 18.), NSTextAlignment::Right));
                let width = number_field(mtm, w, rect(90., HEIGHT - 114., 64., 22.));
                content.addSubview(&width);
                content.addSubview(&label(mtm, "Height:", rect(162., HEIGHT - 112., 56., 18.), NSTextAlignment::Right));
                let height = number_field(mtm, h, rect(224., HEIGHT - 114., 64., 22.));
                content.addSubview(&height);
                content.addSubview(&label(mtm, "pt", rect(294., HEIGHT - 112., 30., 18.), NSTextAlignment::Left));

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

                let cancel = push_button(mtm, "Cancel", "\u{1b}", rect(WIDTH - 20. - 88. - 12. - 88., 16., 88., 32.));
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

                let create = push_button(mtm, "Create", "\r", rect(WIDTH - 20. - 88., 16., 88., 32.));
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
