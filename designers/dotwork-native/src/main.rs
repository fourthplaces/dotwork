//! Spike: a Dotwork look running live on a native Metal canvas inside a NativeGPUI window.
//!
//! Proves three things: the engine runs in-process from Rust with no web view, a wgpu canvas can
//! sit inside GPUI layout beneath real AppKit chrome, and a frame cap snaps the look's clock.
//! Stations are the bundle's scenes: picking one springs the look to it.

mod canvas;
mod stage;

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use gpui::{App, Bounds, Context, Render, SharedString, Window, WindowBounds, WindowOptions, div, point, prelude::*, px, size};
use native_gpui::sidebar::{NativeSidebar, SidebarItem, SidebarMetrics, SidebarOptions, sidebar_group, sidebar_item};
use native_gpui::{ControlSize, native_root, native_segmented, native_slider, tokens, window_options};
use serde_json::json;

use crate::canvas::metal_canvas;
use crate::stage::{Cap, Stage};

const BUNDLE: &str = include_str!("../assets/currents.bundle.json");

/// The bundle's moods, shown as stations. (Its other scenes are internal states.)
const STATIONS: &[(&str, &str, &str)] = &[
    ("currents-classic", "Classic", "water.waves"),
    ("cyan-wake", "Cyan Wake", "drop"),
    ("amber-dusk", "Amber Dusk", "sun.horizon"),
];

const CAPS: &[(&str, Cap)] = &[("Live", Cap::Live), ("24", Cap::Fps(24)), ("12", Cap::Fps(12))];

struct Spike {
    stage: Rc<RefCell<Stage>>,
    sidebar: Option<NativeSidebar>,
    cap: usize,
    speed: f64,
}

impl Spike {
    fn install(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let sidebar = NativeSidebar::install(window, cx, SidebarOptions::default());
        let stage = self.stage.clone();
        sidebar.on_select(cx.listener(move |_, id: &Option<SharedString>, _, cx| {
            if let Some(id) = id {
                let mut stage = stage.borrow_mut();
                if let Err(e) = stage.player.go_to_scene(id, None) {
                    eprintln!("station {id}: {e}");
                }
                stage.touch();
            }
            cx.notify();
        }));
        let items: Vec<SidebarItem> = vec![sidebar_group("stations", "Stations").children(
            STATIONS.iter().map(|&(id, title, symbol)| sidebar_item(id, title).symbol(symbol)),
        )];
        sidebar.update(&items);
        sidebar.set_selected(Some(STATIONS[0].0));
        self.sidebar = Some(sidebar);
    }
}

impl Render for Spike {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.sidebar.is_none() {
            self.install(window, cx);
        }
        let metrics = cx.try_global::<SidebarMetrics>().copied().unwrap_or_default();
        let left = metrics.left;

        let this = cx.entity().downgrade();
        let cap_picker = native_segmented("cap", self.cap)
            .segments(CAPS.iter().map(|(label, _)| *label))
            .control_size(ControlSize::Small)
            .on_change({
                let this = this.clone();
                move |i, _, cx| {
                    this.update(cx, |t, cx| {
                        t.cap = *i;
                        t.stage.borrow_mut().set_cap(CAPS[*i].1);
                        cx.notify();
                    })
                    .ok();
                }
            });
        let speed = native_slider("speed", self.speed).range(0.0, 1.0).on_change(move |v, _, cx| {
            this.update(cx, |t, cx| {
                t.speed = *v;
                let mut stage = t.stage.borrow_mut();
                if let Err(e) = stage.player.set_param("speed", json!(*v)) {
                    eprintln!("speed: {e}");
                }
                stage.touch();
                cx.notify();
            })
            .ok();
        });

        // No background anywhere: the window is transparent, so the canvas below shows through.
        native_root(
            div().relative().size_full().child(
                div()
                    .absolute()
                    .left(left)
                    .top_0()
                    .right_0()
                    .bottom_0()
                    .child(metal_canvas("stage", self.stage.clone()))
                    .child(
                        div()
                            .absolute()
                            .bottom(px(20.))
                            .left(px(20.))
                            .right(px(20.))
                            .flex()
                            .items_center()
                            .gap_4()
                            .child(cap_picker)
                            .child(div().w(px(220.)).child(speed)),
                    ),
            ),
        )
    }
}

fn main() {
    let stage = match Stage::load(BUNDLE) {
        Ok(stage) => Rc::new(RefCell::new(stage)),
        Err(e) => {
            eprintln!("bundle: {e}");
            std::process::exit(1);
        }
    };

    gpui_platform::application().run(move |cx: &mut App| {
        tokens::init(cx);
        let ticking = stage.clone();
        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(Bounds {
                    origin: point(px(160.), px(120.)),
                    size: size(px(1100.), px(700.)),
                })),
                ..window_options()
            },
            move |_, cx| cx.new(|_| Spike { stage, sidebar: None, cap: 0, speed: 0.18 }),
        )
        .unwrap();

        // The canvas's own clock, apart from GPUI's repaints: GPUI only redraws when the chrome
        // changes. Fifo presentation paces the draws to the display.
        cx.spawn(async move |cx| {
            loop {
                cx.background_executor().timer(Duration::from_millis(8)).await;
                cx.update(|_| ticking.borrow_mut().tick());
            }
        })
        .detach();
        cx.activate(true);
    });
}
