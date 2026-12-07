//! Dotwork, as if Apple designed it (docs/native-redesign.md): a project window with a native
//! toolbar, a sidebar of stations and layers, an edge-to-edge live canvas, a tabbed inspector
//! (Style, Motion, Assist) and a glass playback bar. The canvas is a Dotwork look drawn natively.

mod canvas;
mod model;
mod stage;

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use dotwork_player_ffi::{Curve, SceneTransitionRequest};
use gpui::{
    App, AnyElement, Bounds, Context, KeyBinding, Render, SharedString, WeakEntity, Window, WindowBounds,
    WindowOptions, actions, div, point, prelude::*, px, rgb, size,
};
use native_gpui::sidebar::{NativeSidebar, SidebarItem, SidebarMetrics, SidebarOptions, sidebar_group, sidebar_item};
use native_gpui::tokens::{SystemColor, system_color};
use native_gpui::{
    ButtonBezel, ControlSize, MenuCommand, MenuEntry, MenuSection, ToolbarItem, ToolbarSegment, ToolbarStyle,
    extend_menu, glass, install_menus, native_button, native_label, native_popup, native_root, native_segmented,
    native_slider, native_switch, native_text_field, set_toolbar, tokens, window_options,
};
use serde_json::{Value, json};

use crate::canvas::metal_canvas;
use crate::model::{DialKind, Group, STATIONS, groups, hex};
use crate::stage::{Cap, Stage};

const BUNDLE: &str = include_str!("../assets/currents.bundle.json");

actions!(dotwork, [ToggleInspector, TogglePlayback, ShowStyle, ShowMotion, ShowAssist, NextStation]);

const CAPS: &[(&str, Cap)] = &[("Live", Cap::Live), ("24 fps", Cap::Fps(24)), ("12 fps", Cap::Fps(12))];
const FEELS: &[(&str, f64)] = &[("Smooth", 0.0), ("Snappy", 0.15), ("Bouncy", 0.3)];
const TABS: &[(&str, &str)] = &[("paintbrush", "Style"), ("wind", "Motion"), ("sparkles", "Assist")];
const SUGGESTIONS: &[&str] = &["Make the Motion Calmer", "Try Three Palettes", "Add a Glow to the Ball"];
const INSPECTOR_WIDTH: f32 = 300.;

struct Project {
    stage: Rc<RefCell<Stage>>,
    groups: Vec<Group>,
    sidebar: Option<NativeSidebar>,
    toolbar_key: Option<(usize, bool, bool)>,
    tab: usize,
    inspector: bool,
    playing: bool,
    cap: usize,
    station: usize,
    feel: usize,
    duration: f64,
    scroll: f64,
    calm: bool,
    stirred: bool,
    ask: Vec<String>,
}

thread_local! {
    static PROJECT: RefCell<Option<WeakEntity<Project>>> = const { RefCell::new(None) };
}

fn with_project(cx: &mut App, f: impl FnOnce(&mut Project, &mut Context<Project>) + 'static) {
    if let Some(p) = PROJECT.with_borrow(|p| p.clone()) {
        p.update(cx, f).ok();
    }
}

impl Project {
    fn install(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let sidebar = NativeSidebar::install(window, cx, SidebarOptions::default());
        sidebar.on_select(cx.listener(|this, id: &Option<SharedString>, _, cx| {
            if let Some(i) = id.as_deref().and_then(|id| STATIONS.iter().position(|s| s.id == id)) {
                this.go_to(i, cx);
            }
        }));
        let items: Vec<SidebarItem> = vec![
            sidebar_group("stations", "Stations")
                .children(STATIONS.iter().map(|s| sidebar_item(s.id, s.title).symbol(s.symbol))),
            sidebar_group("layers", "Layers").child(sidebar_item("layer-currents", "Currents").symbol("square.3.layers.3d")),
        ];
        sidebar.update(&items);
        sidebar.set_selected(Some(STATIONS[0].id));
        self.sidebar = Some(sidebar);
        window.set_window_title("Currents");
    }

    fn go_to(&mut self, station: usize, cx: &mut Context<Self>) {
        self.station = station;
        let request = SceneTransitionRequest {
            duration_secs: self.duration,
            curve: Curve::Spring { bounce: FEELS[self.feel].1 },
            mode: "auto".into(),
        };
        let mut stage = self.stage.borrow_mut();
        if let Err(e) = stage.player.go_to_scene(STATIONS[station].id, Some(&request)) {
            eprintln!("station: {e}");
        }
        stage.touch();
        drop(stage);
        if let Some(s) = &self.sidebar {
            s.set_selected(Some(STATIONS[station].id));
        }
        cx.notify();
    }

    fn set_param(&mut self, id: &str, value: Value, cx: &mut Context<Self>) {
        let mut stage = self.stage.borrow_mut();
        if let Err(e) = stage.player.set_param(id, value) {
            eprintln!("{id}: {e}");
        }
        stage.touch();
        cx.notify();
    }

    fn toggle_playback(&mut self, cx: &mut Context<Self>) {
        self.playing = !self.playing;
        let mut stage = self.stage.borrow_mut();
        if self.playing { stage.player.play() } else { stage.player.pause() }
        stage.touch();
        cx.notify();
    }

    fn show_tab(&mut self, tab: usize, cx: &mut Context<Self>) {
        // Like Keynote: choosing the open tab again hides the inspector.
        self.inspector = !(self.inspector && self.tab == tab);
        self.tab = tab;
        cx.notify();
    }

    fn toggle_inspector(&mut self, cx: &mut Context<Self>) {
        self.inspector = !self.inspector;
        cx.notify();
    }

    fn sync_toolbar(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let key = (self.tab, self.inspector, self.playing);
        if self.toolbar_key == Some(key) {
            return;
        }
        self.toolbar_key = Some(key);
        let add = [
            MenuEntry::item("Layer").symbol("square.3.layers.3d"),
            MenuEntry::item("Station").symbol("mappin.and.ellipse"),
            MenuEntry::item("Media…").symbol("photo"),
            MenuEntry::item("Text").symbol("textformat"),
            MenuEntry::separator(),
            MenuEntry::item("Component Library…").symbol("square.grid.2x2"),
        ];
        let share = [
            MenuEntry::item("Movie…").symbol("film"),
            MenuEntry::item("Animated GIF…").symbol("photo.stack"),
            MenuEntry::item("Image…").symbol("photo"),
            MenuEntry::item("Web Page…").symbol("globe"),
            MenuEntry::separator(),
            MenuEntry::item("Dotwork Bundle…").symbol("shippingbox"),
        ];
        let items = vec![
            ToolbarItem::flexible_space(),
            ToolbarItem::symbol("play", if self.playing { "pause.fill" } else { "play.fill" }, if self.playing { "Pause" } else { "Play" })
                .tool_tip(if self.playing { "Pause" } else { "Play" })
                .on_click(|_, cx| with_project(cx, |p, cx| p.toggle_playback(cx))),
            ToolbarItem::space(),
            ToolbarItem::menu("add", "plus", "Add", add).tool_tip("Add"),
            ToolbarItem::symbol("comment", "text.bubble", "Comment").tool_tip("Add Comment"),
            ToolbarItem::symbol("explore", "dice", "Explore").tool_tip("Explore Variations"),
            ToolbarItem::menu("share", "square.and.arrow.up", "Share", share).tool_tip("Export"),
            ToolbarItem::flexible_space(),
            ToolbarItem::group(
                "inspector",
                "Inspector",
                TABS.iter().map(|(symbol, label)| ToolbarSegment::new(*symbol, *label)),
                if self.inspector { self.tab } else { usize::MAX },
            )
            .on_select(|i, _, cx| with_project(cx, move |p, cx| p.show_tab(i, cx))),
        ];
        set_toolbar(window, cx, Some(ToolbarStyle::Unified), &items);
    }

    // MARK: Inspector

    fn style_tab(&mut self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let this = cx.entity().downgrade();
        let mut out: Vec<AnyElement> = Vec::new();
        out.push(
            row(
                "Station",
                native_popup("station", self.station)
                    .items(STATIONS.iter().map(|s| s.title))
                    .control_size(ControlSize::Small)
                    .width(px(170.))
                    .on_change({
                        let this = this.clone();
                        move |i, _, cx| {
                            this.update(cx, |p, cx| p.go_to(*i, cx)).ok();
                        }
                    })
                    .into_any_element(),
            ),
        );

        let mut stage = self.stage.borrow_mut();
        let plan = stage.player.frame();
        let main = plan.pass("main");
        let current = |id: &str| main.and_then(|p| p.value(id)).cloned();

        for group in &self.groups {
            out.push(section(&group.title));
            for dial in &group.dials {
                let value = current(&dial.id);
                let control: AnyElement = match dial.kind {
                    DialKind::Number { min, max } => {
                        let v = value.as_ref().and_then(Value::as_f64).unwrap_or(min);
                        let id = dial.id.clone();
                        let this = this.clone();
                        native_slider(SharedString::from(format!("dial-{}", dial.id)), v)
                            .range(min, max)
                            .control_size(ControlSize::Small)
                            .on_change(move |v, _, cx| {
                                let id = id.clone();
                                this.update(cx, |p, cx| p.set_param(&id, json!(*v), cx)).ok();
                            })
                            .into_any_element()
                    }
                    DialKind::Color => {
                        let text = value.as_ref().and_then(Value::as_str).unwrap_or("#000000").to_owned();
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(
                                div()
                                    .w(px(44.))
                                    .h(px(20.))
                                    .rounded(px(5.))
                                    .border_1()
                                    .border_color(system_color(SystemColor::Separator))
                                    .bg(hex(&text).unwrap_or(rgb(0))),
                            )
                            .child(
                                native_label(format!("hex-{}", dial.id), &text.to_uppercase())
                                    .font_size(px(11.))
                                    .color(SystemColor::SecondaryLabel)
                                    .tabular(true),
                            )
                            .into_any_element()
                    }
                    DialKind::Seed => {
                        let this = this.clone();
                        native_button("shuffle", "Shuffle")
                            .symbol("shuffle")
                            .control_size(ControlSize::Small)
                            .on_click(move |_, _, cx| {
                                let seed = format!("s{}", std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.subsec_nanos()).unwrap_or(7));
                                this.update(cx, |p, cx| p.set_param("seed", json!(seed), cx)).ok();
                            })
                            .into_any_element()
                    }
                };
                out.push(row_keyed(&dial.id, &dial.label, control));
            }
        }
        out
    }

    fn motion_tab(&mut self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let this = cx.entity().downgrade();
        vec![
            section("Transition"),
            row(
                "Feel",
                native_segmented("feel", self.feel)
                    .segments(FEELS.iter().map(|(l, _)| *l))
                    .control_size(ControlSize::Small)
                    .on_change({
                        let this = this.clone();
                        move |i, _, cx| {
                            this.update(cx, |p, cx| {
                                p.feel = *i;
                                cx.notify();
                            })
                            .ok();
                        }
                    })
                    .into_any_element(),
            ),
            row(
                "Duration",
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(
                        div().w(px(134.)).h(px(22.)).child(
                            native_slider("duration", self.duration)
                                .range(0.2, 2.0)
                                .control_size(ControlSize::Small)
                                .on_change({
                                    let this = this.clone();
                                    move |v, _, cx| {
                                        this.update(cx, |p, cx| {
                                            p.duration = *v;
                                            cx.notify();
                                        })
                                        .ok();
                                    }
                                }),
                        ),
                    )
                    .child(
                        native_label("duration-value", &format!("{:.1} s", self.duration))
                            .font_size(px(11.))
                            .color(SystemColor::SecondaryLabel)
                            .tabular(true),
                    )
                    .into_any_element(),
            ),
            section("Water"),
            row(
                "State",
                native_segmented("water", usize::from(self.stirred))
                    .segments(["Calm", "Stirred"])
                    .control_size(ControlSize::Small)
                    .on_change({
                        let this = this.clone();
                        move |i, _, cx| {
                            this.update(cx, |p, cx| {
                                p.stirred = *i == 1;
                                let mut stage = p.stage.borrow_mut();
                                let state = if p.stirred { "stirred" } else { "calm" };
                                if let Err(e) = stage.player.set_states(&[("water", state)]) {
                                    eprintln!("water: {e}");
                                }
                                stage.touch();
                                cx.notify();
                            })
                            .ok();
                        }
                    })
                    .into_any_element(),
            ),
            section("Triggers"),
            row(
                "Tap",
                native_button("tap", "Send Tap")
                    .control_size(ControlSize::Small)
                    .on_click({
                        let this = this.clone();
                        move |_, _, cx| {
                            this.update(cx, |p, _| {
                                let mut stage = p.stage.borrow_mut();
                                if let Err(e) = stage.player.fire_cue("tap") {
                                    eprintln!("tap: {e}");
                                }
                                stage.touch();
                            })
                            .ok();
                        }
                    })
                    .into_any_element(),
            ),
            row(
                "Scroll",
                native_slider("scroll", self.scroll)
                    .range(0.0, 1.0)
                    .control_size(ControlSize::Small)
                    .on_change({
                        let this = this.clone();
                        move |v, _, cx| {
                            this.update(cx, |p, cx| {
                                p.scroll = *v;
                                let mut stage = p.stage.borrow_mut();
                                if let Err(e) = stage.player.set_driver("scroll", *v) {
                                    eprintln!("scroll: {e}");
                                }
                                stage.touch();
                                cx.notify();
                            })
                            .ok();
                        }
                    })
                    .into_any_element(),
            ),
            row(
                "Calm Motion",
                native_switch("calm", self.calm)
                    .control_size(ControlSize::Small)
                    .on_change(move |on, _, cx| {
                        this.update(cx, |p, cx| {
                            p.calm = *on;
                            let mut stage = p.stage.borrow_mut();
                            stage.player.set_calm(*on);
                            stage.touch();
                            cx.notify();
                        })
                        .ok();
                    })
                    .into_any_element(),
            ),
        ]
    }

    fn assist_tab(&mut self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let this = cx.entity().downgrade();
        let mut out: Vec<AnyElement> = Vec::new();
        if self.ask.is_empty() {
            out.push(
                div()
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap_2()
                    .pt(px(48.))
                    .pb(px(16.))
                    .child(native_gpui::native_symbol("assist-mark", "sparkles", 28., gpui::FontWeight::NORMAL))
                    .child(native_label("assist-title", "Ask for a Change").font_size(px(15.)).weight(gpui::FontWeight::SEMIBOLD).align(native_gpui::LabelAlign::Center))
                    .child(
                        native_label("assist-scope", "Changes apply to Currents.")
                            .font_size(px(12.))
                            .color(SystemColor::SecondaryLabel)
                            .align(native_gpui::LabelAlign::Center),
                    )
                    .into_any_element(),
            );
            for (i, s) in SUGGESTIONS.iter().enumerate() {
                let this = this.clone();
                let text = s.to_string();
                out.push(
                    div()
                        .px(px(16.))
                        .py(px(3.))
                        .child(
                            native_button(("suggest", i), *s)
                                .control_size(ControlSize::Small)
                                .width(gpui::relative(1.))
                                .on_click(move |_, _, cx| {
                                    let text = text.clone();
                                    this.update(cx, |p, cx| {
                                        p.ask.push(text);
                                        cx.notify();
                                    })
                                    .ok();
                                }),
                        )
                        .into_any_element(),
                );
            }
        } else {
            for (i, m) in self.ask.iter().enumerate() {
                out.push(
                    div()
                        .px(px(16.))
                        .py(px(6.))
                        .flex()
                        .flex_col()
                        .items_end()
                        .gap_1()
                        .child(
                            div()
                                .px(px(10.))
                                .py(px(6.))
                                .rounded(px(12.))
                                .bg(system_color(SystemColor::ControlAccent))
                                .child(native_label(("ask", i), m).font_size(px(12.)).color(SystemColor::AlternateSelectedControlText).wraps(true)),
                        )
                        .child(
                            native_label(("ask-status", i), "The assistant isn't connected in this build.")
                                .font_size(px(11.))
                                .color(SystemColor::TertiaryLabel)
                                .wraps(true),
                        )
                        .into_any_element(),
                );
            }
        }
        out
    }
}

/// A Keynote-style section title.
fn section(title: &str) -> AnyElement {
    div()
        .px(px(16.))
        .pt(px(18.))
        .pb(px(6.))
        .child(native_label(SharedString::from(format!("section-{title}")), title).font_size(px(13.)).weight(gpui::FontWeight::BOLD))
        .into_any_element()
}

/// A label on the leading side, its control filling the rest.
fn row(label: &str, control: AnyElement) -> AnyElement {
    row_keyed(label, label, control)
}

/// `key` keeps each label's native view distinct when two rows could share text.
fn row_keyed(key: &str, label: &str, control: AnyElement) -> AnyElement {
    div()
        .px(px(16.))
        .py(px(4.))
        .flex()
        .items_center()
        .gap_3()
        .child(
            div().w(px(80.)).flex_none().child(
                native_label(SharedString::from(format!("row-label-{key}")), label)
                    .font_size(px(12.))
                    .color(SystemColor::SecondaryLabel)
                    .truncates(true),
            ),
        )
        .child(div().flex_1().min_w_0().child(control))
        .into_any_element()
}

impl Render for Project {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.sidebar.is_none() {
            self.install(window, cx);
        }
        self.sync_toolbar(window, cx);
        let metrics = cx.try_global::<SidebarMetrics>().copied().unwrap_or_default();
        let this = cx.entity().downgrade();

        let body = match self.tab {
            0 => self.style_tab(cx),
            1 => self.motion_tab(cx),
            _ => self.assist_tab(cx),
        };

        // GPUI draws the inspector over a native sidebar material. NativeGPUI's split-view
        // inspector pane sits above GPUI's view, so content drawn here would be hidden under it.
        let right = if self.inspector { px(INSPECTOR_WIDTH) } else { px(0.) };
        let mut inspector = div()
            .absolute()
            .top_0()
            .right_0()
            .bottom_0()
            .w(right)
            .pt(metrics.top)
            .flex()
            .flex_col()
            .border_l_1()
            .border_color(system_color(SystemColor::Separator))
            .child(div().absolute().inset_0().child(native_gpui::material("inspector-bg", native_gpui::Material::Sidebar)));
        if self.inspector {
            inspector = inspector.child(
                div()
                    .id("inspector-scroll")
                    .flex_1()
                    .overflow_y_scroll()
                    .pb(px(24.))
                    .children(body),
            );
            if self.tab == 2 {
                inspector = inspector.child(
                    div().p(px(12.)).child(
                        native_text_field("ask-field", "")
                            .placeholder("Describe a change")
                            .stretch()
                            .on_submit({
                                let this = this.clone();
                                move |text, _, cx| {
                                    let text = text.trim().to_owned();
                                    if text.is_empty() {
                                        return;
                                    }
                                    this.update(cx, |p, cx| {
                                        p.ask.push(text);
                                        cx.notify();
                                    })
                                    .ok();
                                }
                            }),
                    ),
                );
            }
        }

        // The glass playback bar, floating over the bottom of the canvas like QuickTime's.
        let playbar = div()
            .absolute()
            .bottom(px(18.))
            .left(metrics.left + px(18.))
            .right(right + px(18.))
            .flex()
            .justify_center()
            .child(
                div()
                    .relative()
                    .h(px(44.))
                    .px(px(10.))
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(div().absolute().inset_0().child(glass("playbar-glass").frosting_desktop().corner_radius(px(22.))))
                    .child(
                        native_button("playpause", "")
                            .symbol(if self.playing { "pause.fill" } else { "play.fill" })
                            .bezel_style(ButtonBezel::Toolbar)
                            .square(28.)
                            .on_click({
                                let this = this.clone();
                                move |_, _, cx| {
                                    this.update(cx, |p, cx| p.toggle_playback(cx)).ok();
                                }
                            }),
                    )
                    .child(
                        native_popup("cap", self.cap)
                            .items(CAPS.iter().map(|(l, _)| *l))
                            .control_size(ControlSize::Small)
                            .bordered(false)
                            .on_change(move |i, _, cx| {
                                this.update(cx, |p, cx| {
                                    p.cap = *i;
                                    p.stage.borrow_mut().set_cap(CAPS[*i].1);
                                    cx.notify();
                                })
                                .ok();
                            }),
                    ),
            );

        native_root(
            div()
                .relative()
                .size_full()
                .child(
                    div()
                        .absolute()
                        .top_0()
                        .bottom_0()
                        .left(metrics.left)
                        .right(right)
                        .child(metal_canvas("stage", self.stage.clone())),
                )
                .child(playbar)
                .child(inspector),
        )
    }
}

fn main() {
    let bundle: Value = serde_json::from_str(BUNDLE).expect("bundle json");
    let stage = match Stage::load(BUNDLE) {
        Ok(stage) => Rc::new(RefCell::new(stage)),
        Err(e) => {
            eprintln!("bundle: {e}");
            std::process::exit(1);
        }
    };
    let groups = groups(&bundle);

    gpui_platform::application().run(move |cx: &mut App| {
        tokens::init(cx);
        install_menus(cx);
        cx.bind_keys([
            KeyBinding::new("alt-cmd-i", ToggleInspector, None),
            KeyBinding::new("alt-cmd-p", TogglePlayback, None),
            KeyBinding::new("alt-cmd-1", ShowStyle, None),
            KeyBinding::new("alt-cmd-2", ShowMotion, None),
            KeyBinding::new("alt-cmd-3", ShowAssist, None),
            KeyBinding::new("cmd-]", NextStation, None),
        ]);
        cx.on_action(|_: &ToggleInspector, cx| with_project(cx, |p, cx| p.toggle_inspector(cx)));
        cx.on_action(|_: &TogglePlayback, cx| with_project(cx, |p, cx| p.toggle_playback(cx)));
        cx.on_action(|_: &ShowStyle, cx| with_project(cx, |p, cx| p.show_tab(0, cx)));
        cx.on_action(|_: &ShowMotion, cx| with_project(cx, |p, cx| p.show_tab(1, cx)));
        cx.on_action(|_: &ShowAssist, cx| with_project(cx, |p, cx| p.show_tab(2, cx)));
        cx.on_action(|_: &NextStation, cx| {
            with_project(cx, |p, cx| {
                let next = (p.station + 1) % STATIONS.len();
                p.go_to(next, cx);
            })
        });
        extend_menu(
            MenuSection::View,
            [
                MenuCommand::new("Show Inspector", ToggleInspector).key("alt-cmd-i"),
                MenuCommand::new("Style", ShowStyle).key("alt-cmd-1"),
                MenuCommand::new("Motion", ShowMotion).key("alt-cmd-2"),
                MenuCommand::new("Assist", ShowAssist).key("alt-cmd-3"),
                MenuCommand::separator(),
                MenuCommand::new("Play/Pause", TogglePlayback).key("alt-cmd-p"),
                MenuCommand::new("Next Station", NextStation).key("cmd-]"),
            ],
        );

        let ticking = stage.clone();
        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(Bounds {
                    origin: point(px(120.), px(90.)),
                    size: size(px(1320.), px(820.)),
                })),
                ..window_options()
            },
            move |_, cx| {
                let project = cx.new(|_| Project {
                    stage,
                    groups,
                    sidebar: None,
                    toolbar_key: None,
                    tab: 0,
                    inspector: true,
                    playing: true,
                    cap: 0,
                    station: 0,
                    feel: 0,
                    duration: 0.55,
                    scroll: 0.0,
                    calm: false,
                    stirred: true,
                    ask: Vec::new(),
                });
                PROJECT.with_borrow_mut(|p| *p = Some(project.downgrade()));
                project
            },
        )
        .unwrap();

        // The canvas's own clock, apart from GPUI's repaints.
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
