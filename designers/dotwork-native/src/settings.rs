//! Settings (⌘,): one short pane of the settings that work today. Tabs come when a second area
//! earns them.

use gpui::{
    AnyElement, App, AppContext, Bounds, Context, IntoElement, ParentElement, Render, SharedString, Styled,
    TitlebarOptions, Window, WindowBounds, WindowOptions, div, point, px, size,
};
use native_gpui::tokens::{SystemColor, system_color};
use native_gpui::{MenuEntry, native_label, native_popup, native_root, native_segmented, window_options};
use objc2_foundation::{NSString, NSUserDefaults};

use crate::{CAPS, FRAMES};

const WIDTH: f32 = 420.;
const PAD: f32 = 20.;
const ROW: f32 = 40.;

const FRAME_KEY: &str = "NewCanvasFrame";
const RATE_KEY: &str = "FrameRate";

fn read(key: &str, count: usize) -> usize {
    let n = NSUserDefaults::standardUserDefaults().integerForKey(&NSString::from_str(key));
    usize::try_from(n).ok().filter(|&n| n < count).unwrap_or(0)
}

fn write(key: &str, value: usize) {
    NSUserDefaults::standardUserDefaults().setInteger_forKey(value as isize, &NSString::from_str(key));
}

/// The size the New Canvas sheet starts on, as an index into `FRAMES`.
pub fn new_canvas_frame() -> usize {
    read(FRAME_KEY, FRAMES.len())
}

/// The frame rate a new window starts at, as an index into `CAPS`.
pub fn frame_rate() -> usize {
    read(RATE_KEY, CAPS.len())
}

pub struct Settings;

/// Bring Settings forward, opening it if it isn't.
pub fn open(cx: &mut App) {
    // Off the menu's update, so opening a window doesn't land inside another's.
    cx.defer(|cx| {
        let window = cx.windows().into_iter().find_map(|w| w.downcast::<Settings>()).or_else(|| {
            let rows = 2.;
            cx.open_window(
                WindowOptions {
                    titlebar: Some(TitlebarOptions { title: Some("Settings".into()), ..Default::default() }),
                    window_bounds: Some(WindowBounds::Windowed(Bounds {
                        origin: point(px(240.), px(160.)),
                        size: size(px(WIDTH), px(2. * PAD + rows * ROW + 1.)),
                    })),
                    is_resizable: false,
                    is_minimizable: false,
                    window_background: gpui::WindowBackgroundAppearance::Opaque,
                    ..window_options()
                },
                |_, cx| cx.new(|_| Settings),
            )
            .ok()
        });
        if let Some(window) = window {
            window.update(cx, |_, window, _| window.activate_window()).ok();
        }
    });
}

/// A rounded box of rows, with a hairline between each.
fn group(rows: Vec<AnyElement>) -> AnyElement {
    let count = rows.len();
    let mut column = div().flex().flex_col().rounded(px(10.)).bg(system_color(SystemColor::QuaternarySystemFill));
    for (i, r) in rows.into_iter().enumerate() {
        column = column.child(r);
        if i + 1 < count {
            column = column.child(div().mx(px(12.)).h(px(1.)).bg(system_color(SystemColor::Separator)));
        }
    }
    column.into_any_element()
}

fn row(title: &str, control: AnyElement) -> AnyElement {
    div()
        .h(px(ROW))
        .px(px(12.))
        .flex()
        .items_center()
        .justify_between()
        .gap(px(16.))
        .child(div().flex_1().child(native_label(SharedString::from(format!("settings-{title}")), title)))
        .child(control)
        .into_any_element()
}

impl Render for Settings {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let rows = vec![
            row(
                "New canvases",
                native_popup("settings-frame", new_canvas_frame())
                    .entries(FRAMES.iter().map(|f| MenuEntry::item(f.0).symbol(f.1)))
                    .on_change(|i, _, _| write(FRAME_KEY, *i))
                    .into_any_element(),
            ),
            row(
                "Frame rate",
                native_segmented("settings-rate", frame_rate())
                    .segments(CAPS.iter().map(|c| c.0.trim_end_matches(" fps")))
                    .on_change(|i, _, _| write(RATE_KEY, *i))
                    .into_any_element(),
            ),
        ];
        native_root(
            div()
                .relative()
                .size_full()
                // Solid, like any settings window: the window-background material blends with what's
                // behind it.
                .bg(system_color(SystemColor::WindowBackground))
                .child(div().absolute().inset_0().p(px(PAD)).child(group(rows))),
        )
    }
}
