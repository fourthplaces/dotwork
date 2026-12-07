//! Settings (⌘,): one short pane of the settings that work today. Tabs come when a second area
//! earns them.

use gpui::{
    AnyElement, App, AppContext, Bounds, Context, IntoElement, ParentElement, Render, SharedString, Styled,
    TitlebarOptions, Window, WindowBounds, WindowOptions, div, point, px, size,
};
use native_gpui::tokens::{SystemColor, system_color};
use native_gpui::{MenuEntry, native_label, native_popup, native_root, native_segmented, window_options};

use crate::canvases::FRAMES;
use crate::playbar::CAPS;
use crate::prefs;

/// The window's width.
const WIDTH: f32 = 420.;
/// Room between the window's edges and the group of rows.
const PAD: f32 = 20.;
/// A row's height.
const ROW: f32 = 40.;
/// The least room between a row's title and its control.
const ROW_GAP: f32 = 16.;

/// Where the window opens.
const ORIGIN: (f32, f32) = (240., 160.);
/// The rows the pane has; its height follows.
const ROWS: f32 = 2.;
/// The group's corner radius and the inset of its rows and hairlines.
const GROUP_RADIUS: f32 = 10.;
const ROW_INSET: f32 = 12.;

pub struct Settings;

/// Bring Settings forward, opening it if it isn't.
pub fn open(cx: &mut App) {
    // Off the menu's update, so opening a window doesn't land inside another's.
    cx.defer(|cx| {
        let window = cx.windows().into_iter().find_map(|w| w.downcast::<Settings>()).or_else(|| {
            cx.open_window(
                WindowOptions {
                    titlebar: Some(TitlebarOptions { title: Some("Settings".into()), ..Default::default() }),
                    window_bounds: Some(WindowBounds::Windowed(Bounds {
                        origin: point(px(ORIGIN.0), px(ORIGIN.1)),
                        // One hairline between the rows.
                        size: size(px(WIDTH), px(2. * PAD + ROWS * ROW + (ROWS - 1.))),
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
    let mut column = div().flex().flex_col().rounded(px(GROUP_RADIUS)).bg(system_color(SystemColor::QuaternarySystemFill));
    for (i, r) in rows.into_iter().enumerate() {
        column = column.child(r);
        if i + 1 < count {
            column = column.child(div().mx(px(ROW_INSET)).h(px(1.)).bg(system_color(SystemColor::Separator)));
        }
    }
    column.into_any_element()
}

fn row(title: &str, control: AnyElement) -> AnyElement {
    div()
        .h(px(ROW))
        .px(px(ROW_INSET))
        .flex()
        .items_center()
        .justify_between()
        .gap(px(ROW_GAP))
        .child(div().flex_1().child(native_label(SharedString::from(format!("settings-{title}")), title)))
        .child(control)
        .into_any_element()
}

impl Render for Settings {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let rows = vec![
            row(
                "New canvases",
                native_popup("settings-frame", prefs::new_canvas_frame())
                    .entries(FRAMES.iter().map(|f| MenuEntry::item(f.0).symbol(f.1)))
                    .on_change(|i, _, _| prefs::set_new_canvas_frame(*i))
                    .into_any_element(),
            ),
            row(
                "Frame rate",
                native_segmented("settings-rate", prefs::frame_rate())
                    .segments(CAPS.iter().map(|c| c.0.trim_end_matches(" fps")))
                    .on_change(|i, _, _| prefs::set_frame_rate(*i))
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
