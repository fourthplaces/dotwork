//! Settings (⌘,): a window with a sidebar of panes, like System Settings. Only settings that work
//! today are here; Assist and Developer panes come when there's something in them to set.

use gpui::{
    AnyElement, App, AppContext, Bounds, Context, IntoElement, ParentElement, Render, SharedString, Styled,
    TitlebarOptions, Window, WindowBounds, WindowOptions, div, point, px, size,
};
use native_gpui::sidebar::{NativeSidebar, SidebarIcon, SidebarOptions, sidebar_item};
use native_gpui::tokens::{SystemColor, system_color};
use native_gpui::{MenuEntry, native_label, native_popup, native_root, native_segmented, window_options};
use objc2_foundation::{NSString, NSUserDefaults};

use crate::{CAPS, FRAMES};

const WIDTH: f32 = 640.;
const HEIGHT: f32 = 400.;
const SIDEBAR: f32 = 200.;
const ROW: f32 = 40.;

/// Pane id, title, symbol, and the symbol's tint.
const PANES: &[(&str, &str, &str, SystemColor)] = &[
    ("general", "General", "gearshape", SystemColor::SystemGray),
    ("playback", "Playback", "play.rectangle", SystemColor::SystemPink),
    ("engine", "Engine", "cpu", SystemColor::SystemTeal),
];

const PANE_KEY: &str = "SettingsPane";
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

/// The GPU the canvases draw with and its graphics API, asked once.
fn graphics() -> &'static (String, String) {
    static INFO: std::sync::OnceLock<(String, String)> = std::sync::OnceLock::new();
    INFO.get_or_init(|| {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
            backends: wgpu::Backends::METAL,
            ..wgpu::InstanceDescriptor::new_without_display_handle()
        });
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            compatible_surface: None,
            force_fallback_adapter: false,
        }));
        match adapter {
            Ok(adapter) => {
                let info = adapter.get_info();
                (info.name, format!("{:?}", info.backend))
            }
            Err(_) => ("Not available".into(), "None".into()),
        }
    })
}

pub struct Settings {
    pane: usize,
    sidebar: Option<NativeSidebar>,
}

/// Bring Settings forward, opening it on the pane last shown.
pub fn open(cx: &mut App) {
    // Off the menu's update, so opening a window doesn't land inside another's.
    cx.defer(|cx| {
        let window = cx.windows().into_iter().find_map(|w| w.downcast::<Settings>()).or_else(|| {
            let pane = read(PANE_KEY, PANES.len());
            cx.open_window(
                WindowOptions {
                    titlebar: Some(TitlebarOptions { title: Some(PANES[pane].1.into()), ..Default::default() }),
                    window_bounds: Some(WindowBounds::Windowed(Bounds {
                        origin: point(px(240.), px(160.)),
                        size: size(px(WIDTH), px(HEIGHT)),
                    })),
                    is_resizable: false,
                    ..window_options()
                },
                |_, cx| cx.new(|_| Settings { pane, sidebar: None }),
            )
            .ok()
        });
        if let Some(window) = window {
            window.update(cx, |_, window, _| window.activate_window()).ok();
        }
    });
}

impl Settings {
    fn install(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let sidebar = NativeSidebar::install(
            window,
            cx,
            SidebarOptions {
                thickness: px(SIDEBAR),
                min_thickness: px(SIDEBAR),
                max_thickness: px(SIDEBAR),
                ..SidebarOptions::default()
            },
        );
        sidebar.update(
            &PANES
                .iter()
                .map(|&(id, title, symbol, tint)| sidebar_item(id, title).icon(SidebarIcon::TintedSymbol(symbol.into(), tint)))
                .collect::<Vec<_>>(),
        );
        sidebar.set_selected(Some(PANES[self.pane].0));
        sidebar.on_select(cx.listener(|this, id: &Option<SharedString>, window, cx| {
            if let Some(i) = id.as_deref().and_then(|id| PANES.iter().position(|p| p.0 == id)) {
                this.pane = i;
                write(PANE_KEY, i);
                window.set_window_title(PANES[i].1);
                cx.notify();
            }
        }));
        self.sidebar = Some(sidebar);
    }

    fn rows(&self) -> Vec<AnyElement> {
        match PANES[self.pane].0 {
            "general" => vec![group(vec![row(
                "New canvases",
                native_popup("settings-frame", new_canvas_frame())
                    .entries(FRAMES.iter().map(|f| MenuEntry::item(f.0).symbol(f.1)))
                    .on_change(|i, _, _| write(FRAME_KEY, *i))
                    .into_any_element(),
            )])],
            "playback" => vec![group(vec![row(
                "Frame rate",
                native_segmented("settings-rate", frame_rate())
                    .segments(CAPS.iter().map(|c| c.0.trim_end_matches(" fps")))
                    .on_change(|i, _, _| write(RATE_KEY, *i))
                    .into_any_element(),
            )])],
            _ => {
                let (gpu, api) = graphics();
                vec![group(vec![row("Graphics", value(gpu)), row("Renders with", value(api))])]
            }
        }
    }
}

/// System Settings' rounded box of rows, with a hairline between each.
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

fn value(text: &str) -> AnyElement {
    native_label(SharedString::from(format!("settings-value-{text}")), text)
        .color(SystemColor::SecondaryLabel)
        .into_any_element()
}

impl Render for Settings {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.sidebar.is_none() {
            self.install(window, cx);
        }
        // This window's own sidebar, not the global the last sidebar to lay out wrote.
        let m = self.sidebar.as_ref().map(|s| s.metrics()).unwrap_or_default();
        native_root(
            div().relative().size_full().child(
                div()
                    .absolute()
                    .left(m.left)
                    .top(m.top)
                    .right(m.right)
                    .bottom(m.bottom)
                    .p(px(20.))
                    .flex()
                    .flex_col()
                    .gap(px(16.))
                    .children(self.rows()),
            ),
        )
    }
}
