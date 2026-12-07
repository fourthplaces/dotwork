//! Dotwork, as if Apple designed it (docs/native-redesign.md): a project window with a native
//! toolbar, a sidebar of stations and layers, an edge-to-edge live canvas, a tabbed inspector
//! (Style, Motion, Assist) and a glass playback bar. The canvas is a Dotwork look drawn natively.

mod canvas;
mod model;
mod plane;
mod stage;

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use dotwork_player_ffi::{Curve, SceneTransitionRequest};
use gpui::{
    App, AnyElement, Bounds, Context, KeyBinding, Render, SharedString, WeakEntity, Window, WindowBounds,
    WindowOptions, actions, div, point, prelude::*, px, rgb, size,
};
use native_gpui::sidebar::{NativeSidebar, SidebarMetrics, SidebarOptions, sidebar_group, sidebar_item};
use native_gpui::tokens::{SystemColor, system_color};
use native_gpui::{
    ButtonBezel, ControlSize, MenuCommand, MenuEntry, MenuSection, ToolbarItem, ToolbarSegment, ToolbarStyle,
    add_menu, extend_menu, glass, install_menus, native_button, native_label, native_popup, native_root, native_segmented,
    native_slider, native_switch, native_text_field, set_toolbar, tokens, window_options,
};
use serde_json::{Value, json};

use crate::canvas::metal_canvas;
use crate::model::{DialKind, Group, STATIONS, groups, hex};
use crate::plane::{Board, TITLE_ROOM, View, extent, intersects};
use crate::stage::{Cap, Stage};

const BUNDLE: &str = include_str!("../assets/currents.bundle.json");

actions!(
    dotwork,
    [
        ToggleInspector, TogglePlayback, ShowStyle, ShowMotion, ShowAssist, NextStation, ZoomIn, ZoomOut, ActualSize,
        ZoomToFit, NewLandscape, NewPortrait, NewSquare, NewTall, DuplicateCanvas, DeleteCanvas
    ]
);

/// Frames a new canvas can take: menu title, sidebar symbol, size in points.
const FRAMES: &[(&str, &str, f32, f32)] = &[
    ("Landscape 16:9", "rectangle", 960., 540.),
    ("Portrait 9:16", "rectangle.portrait", 304., 540.),
    ("Square 1:1", "square", 540., 540.),
    ("Portrait 4:5", "rectangle.portrait", 432., 540.),
];
/// Space between canvases placed side by side.
const GAP: f32 = 60.;

const CAPS: &[(&str, Cap)] = &[("Live", Cap::Live), ("24 fps", Cap::Fps(24)), ("12 fps", Cap::Fps(12))];
const FEELS: &[(&str, f64)] = &[("Smooth", 0.0), ("Snappy", 0.15), ("Bouncy", 0.3)];
const TABS: &[(&str, &str)] = &[("paintbrush", "Style"), ("wind", "Motion"), ("sparkles", "Assist")];
const SUGGESTIONS: &[&str] = &["Make the Motion Calmer", "Try Three Palettes", "Add a Glow to the Ball"];
const INSPECTOR_WIDTH: f32 = 300.;

struct Project {
    /// Every artboard on the plane, in the order they were added. The fields below from
    /// `stage` to `stirred` mirror the selected one, so the inspector code reads one canvas.
    boards: Vec<Board>,
    selected: Option<usize>,
    /// Next canvas id and next "Canvas N" number. Ids never repeat, so a canvas keeps its
    /// own Metal view when others are deleted.
    next_id: u64,
    view: View,
    /// Keep refitting (as the window and sidebars settle) until someone pans or zooms.
    fit_mode: bool,
    /// Last laid-out plane: left edge in the window, and size.
    plane: (f32, (f32, f32)),
    stage: Option<Rc<RefCell<Stage>>>,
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
            let Some(id) = id.as_deref() else { return };
            let index_of = |this: &Project, board: u64| this.boards.iter().position(|b| b.id == board);
            if let Some(i) = id.strip_prefix("board/").and_then(|b| b.parse().ok()).and_then(|b| index_of(this, b)) {
                this.select(Some(i), cx);
            } else if let Some((board, station)) = parse_row(id) {
                let Some(i) = index_of(this, board) else { return };
                this.select(Some(i), cx);
                if station != this.station {
                    this.go_to(station, cx);
                }
            }
        }));
        self.sidebar = Some(sidebar);
        self.sync_sidebar();
        window.set_window_title("Currents");
    }

    /// Rebuild the sidebar from the canvases and show the selection.
    fn sync_sidebar(&self) {
        let Some(sidebar) = &self.sidebar else { return };
        let boards = self.boards.iter().map(|board| {
            sidebar_item(format!("board/{}", board.id), board.title.clone()).symbol(board.symbol).children(
                STATIONS
                    .iter()
                    .enumerate()
                    .map(|(s, st)| sidebar_item(row_id(board.id, s), st.title).symbol(st.symbol)),
            )
        });
        sidebar.update(&[sidebar_group("canvases", "Canvases").children(boards)]);
        match self.selected.map(|i| self.boards[i].id) {
            Some(id) => {
                sidebar.set_expanded(&format!("board/{id}"), true);
                sidebar.set_selected(Some(&row_id(id, self.station)));
            }
            None => sidebar.set_selected(None),
        }
    }

    /// Put a new canvas of `frame` to the right of the others and select it.
    fn add_canvas(&mut self, frame: usize, cx: &mut Context<Self>) {
        let (_, symbol, w, h) = FRAMES[frame];
        self.place(symbol, w, h, None, cx);
    }

    fn duplicate_canvas(&mut self, cx: &mut Context<Self>) {
        let Some(i) = self.selected else { return };
        let (symbol, w, h) = (self.boards[i].symbol, self.boards[i].world[2], self.boards[i].world[3]);
        self.place(symbol, w, h, Some(i), cx);
    }

    /// Make a canvas. With `copy`, it starts from that canvas's station and dial values.
    fn place(&mut self, symbol: &'static str, w: f32, h: f32, copy: Option<usize>, cx: &mut Context<Self>) {
        let mut stage = match Stage::load(BUNDLE) {
            Ok(stage) => stage,
            Err(e) => {
                eprintln!("bundle: {e}");
                return;
            }
        };
        stage.set_cap(CAPS[self.cap].1);
        if !self.playing {
            stage.player.pause();
        }
        self.save_selected();
        // A copy takes the station and only the dials someone changed by hand; the rest keep
        // following the station, as they do on the original.
        let (station, overrides) = match copy {
            Some(src) => (self.boards[src].station, self.boards[src].overrides.clone()),
            None => (0, Default::default()),
        };
        for (id, v) in &overrides {
            stage.player.set_param(id, v.clone()).ok();
        }
        if let Err(e) = stage.player.go_to_scene(STATIONS[station].id, None) {
            eprintln!("station: {e}");
        }
        let x = self.boards.iter().map(|b| b.world[0] + b.world[2] + GAP).fold(0., f32::max);
        // Canvases share a bottom edge, like slides on a light table.
        let y = self.boards.first().map_or(0., |b| b.world[1] + b.world[3]) - h;
        let id = self.next_id;
        self.next_id += 1;
        self.boards.push(Board {
            id,
            title: format!("Canvas {}", id + 1),
            symbol,
            stage: Rc::new(RefCell::new(stage)),
            world: [x, y, w, h],
            station,
            stirred: true,
            calm: false,
            scroll: 0.0,
            overrides,
        });
        self.selected = None;
        self.select(Some(self.boards.len() - 1), cx);
        // Show the new canvas: refit while the view hasn't been moved by hand, else refit too,
        // since a canvas placed off-screen would look like nothing happened.
        self.fit_mode = true;
        self.sync_sidebar();
        cx.notify();
    }

    fn delete_canvas(&mut self, cx: &mut Context<Self>) {
        let Some(i) = self.selected else { return };
        self.boards.remove(i);
        self.selected = None;
        let next = if self.boards.is_empty() { None } else { Some(i.min(self.boards.len() - 1)) };
        self.select(next, cx);
        self.sync_sidebar();
        cx.notify();
    }

    /// Copy the inspector's mirror of the selected canvas back into it.
    fn save_selected(&mut self) {
        if let Some(i) = self.selected {
            let b = &mut self.boards[i];
            (b.station, b.stirred, b.calm, b.scroll) = (self.station, self.stirred, self.calm, self.scroll);
        }
    }

    fn go_to(&mut self, station: usize, cx: &mut Context<Self>) {
        self.station = station;
        let request = SceneTransitionRequest {
            duration_secs: self.duration,
            curve: Curve::Spring { bounce: FEELS[self.feel].1 },
            mode: "auto".into(),
        };
        let Some(stage) = self.stage.clone() else { return };
        let mut stage = stage.borrow_mut();
        if let Err(e) = stage.player.go_to_scene(STATIONS[station].id, Some(&request)) {
            eprintln!("station: {e}");
        }
        stage.touch();
        drop(stage);
        if let (Some(s), Some(i)) = (&self.sidebar, self.selected) {
            s.set_selected(Some(&row_id(self.boards[i].id, station)));
        }
        cx.notify();
    }

    fn set_param(&mut self, id: &str, value: Value, cx: &mut Context<Self>) {
        let Some(stage) = self.stage.clone() else { return };
        if let Some(i) = self.selected {
            self.boards[i].overrides.insert(id.to_owned(), value.clone());
        }
        let mut stage = stage.borrow_mut();
        if let Err(e) = stage.player.set_param(id, value) {
            eprintln!("{id}: {e}");
        }
        stage.touch();
        cx.notify();
    }

    fn toggle_playback(&mut self, cx: &mut Context<Self>) {
        self.playing = !self.playing;
        for board in &self.boards {
            let mut stage = board.stage.borrow_mut();
            if self.playing { stage.player.play() } else { stage.player.pause() }
            stage.touch();
        }
        cx.notify();
    }

    /// Make another artboard the one the inspector edits.
    fn select(&mut self, index: Option<usize>, cx: &mut Context<Self>) {
        if index == self.selected || index.is_some_and(|i| i >= self.boards.len()) {
            return;
        }
        self.save_selected();
        self.selected = index;
        match index.map(|i| &self.boards[i]) {
            Some(new) => {
                (self.station, self.stirred, self.calm, self.scroll) = (new.station, new.stirred, new.calm, new.scroll);
                self.stage = Some(new.stage.clone());
                if let Some(s) = &self.sidebar {
                    s.set_expanded(&format!("board/{}", new.id), true);
                    s.set_selected(Some(&row_id(new.id, self.station)));
                }
            }
            None => {
                self.stage = None;
                if let Some(s) = &self.sidebar {
                    s.set_selected(None);
                }
            }
        }
        cx.notify();
    }

    /// Zoom around the middle of the plane.
    fn zoom_step(&mut self, factor: f32, cx: &mut Context<Self>) {
        let (w, h) = self.plane.1;
        self.fit_mode = false;
        self.view.zoom_by(factor, (w / 2., h / 2.));
        cx.notify();
    }

    fn actual_size(&mut self, cx: &mut Context<Self>) {
        self.zoom_step(1. / self.view.zoom, cx);
    }

    fn zoom_to_fit(&mut self, cx: &mut Context<Self>) {
        self.fit_mode = true;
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
        let add: Vec<MenuEntry> =
            FRAMES.iter().map(|(title, symbol, _, _)| MenuEntry::item(format!("{title} Canvas")).symbol(*symbol)).collect();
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
            ToolbarItem::menu("add", "plus", "Add", add)
                .tool_tip("Add Canvas")
                .on_select(|i, _, cx| with_project(cx, move |p, cx| p.add_canvas(i, cx))),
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

        let Some(stage) = self.stage.clone() else { return out };
        let mut stage = stage.borrow_mut();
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
                                let Some(stage) = p.stage.clone() else { return };
                                let mut stage = stage.borrow_mut();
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
                                let Some(stage) = p.stage.clone() else { return };
                                let mut stage = stage.borrow_mut();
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
                                let Some(stage) = p.stage.clone() else { return };
                                let mut stage = stage.borrow_mut();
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
                            let Some(stage) = p.stage.clone() else { return };
                            let mut stage = stage.borrow_mut();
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

/// A fixed-width slot, so a native control keeps its size inside a flex row.
fn slot(width: f32, child: AnyElement) -> AnyElement {
    div().flex_none().w(px(width)).h(px(28.)).flex().items_center().justify_center().child(child).into_any_element()
}

/// A borderless symbol button for the playback bar.
fn bar_button(id: &'static str, symbol: &str, click: impl Fn(&mut App) + 'static) -> AnyElement {
    native_button(id, "")
        .symbol(symbol)
        .bezel_style(ButtonBezel::Toolbar)
        // The glass bar is already the container; no box per icon until hover.
        .border_on_hover(true)
        .square(28.)
        .on_click(move |_, _, cx| click(cx))
        .into_any_element()
}

/// Sidebar row id for a station on an artboard.
fn row_id(board: u64, station: usize) -> String {
    format!("{board}/{station}")
}

fn parse_row(id: &str) -> Option<(u64, usize)> {
    let (b, s) = id.split_once('/')?;
    Some((b.parse().ok()?, s.parse().ok()?))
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

impl Project {
    /// The plane: a pannable, zoomable field with each artboard's live canvas on it.
    fn plane_element(
        &mut self,
        window: &mut Window,
        left: gpui::Pixels,
        right: gpui::Pixels,
        top: gpui::Pixels,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let viewport = window.viewport_size();
        let size = (f32::from(viewport.width - left - right), f32::from(viewport.height));
        self.plane = (f32::from(left), size);
        if self.fit_mode && size.0 > 100. && !self.boards.is_empty() {
            // Clear the toolbar at the top and the playback bar at the bottom.
            self.view = View::fit(extent(&self.boards), size, (f32::from(top), 62.));
        }
        let screen = [0., 0., size.0, size.1];
        let accent = system_color(SystemColor::ControlAccent);

        let mut out = div()
            .id("plane")
            .absolute()
            .top_0()
            .bottom_0()
            .left(left)
            .right(right)
            .overflow_hidden()
            .child(div().absolute().inset_0().child(native_gpui::material("plane-bg", native_gpui::Material::WindowBackground)))
            .on_scroll_wheel(cx.listener(|this, e: &gpui::ScrollWheelEvent, _, cx| {
                let (dx, dy) = match e.delta {
                    gpui::ScrollDelta::Pixels(d) => (f32::from(d.x), f32::from(d.y)),
                    gpui::ScrollDelta::Lines(d) => (d.x * 20., d.y * 20.),
                };
                this.fit_mode = false;
                if e.modifiers.platform {
                    // ⌘-scroll zooms, for mice without a pinch.
                    let at = (f32::from(e.position.x) - this.plane.0, f32::from(e.position.y));
                    this.view.zoom_by((dy * 0.01).exp(), at);
                } else {
                    this.view.pan(dx, dy);
                }
                cx.notify();
            }))
            .on_pinch(cx.listener(|this, e: &gpui::PinchEvent, _, cx| {
                let at = (f32::from(e.position.x) - this.plane.0, f32::from(e.position.y));
                this.fit_mode = false;
                this.view.zoom_by(1. + e.delta, at);
                cx.notify();
            }));

        for (i, board) in self.boards.iter().enumerate() {
            let r = self.view.to_screen(board.world);
            let visible = intersects(r, screen);
            board.stage.borrow_mut().visible = visible;
            if !visible {
                continue;
            }
            let selected = Some(i) == self.selected;
            out = out.child(
                div()
                    .absolute()
                    .left(px(r[0]))
                    .top(px(r[1] - TITLE_ROOM + 4.))
                    .h(px(TITLE_ROOM - 8.))
                    .text_size(px(12.))
                    .text_color(system_color(if selected { SystemColor::Label } else { SystemColor::SecondaryLabel }))
                    .child(board.title.clone()),
            );
            out = out.child(
                div()
                    .id(("board", board.id as usize))
                    .absolute()
                    .left(px(r[0]))
                    .top(px(r[1]))
                    .w(px(r[2]))
                    .h(px(r[3]))
                    .on_mouse_down(
                        gpui::MouseButton::Left,
                        cx.listener(move |this, _: &gpui::MouseDownEvent, _, cx| this.select(Some(i), cx)),
                    )
                    .child(metal_canvas(("canvas", board.id as usize), board.stage.clone(), (board.world[2] as f64, board.world[3] as f64))),
            );
            if selected {
                // GPUI paints over the Metal views, so the ring sits on top of the art.
                out = out.child(
                    div()
                        .absolute()
                        .left(px(r[0] - 3.))
                        .top(px(r[1] - 3.))
                        .w(px(r[2] + 6.))
                        .h(px(r[3] + 6.))
                        .rounded(px(3.))
                        .border_2()
                        .border_color(accent),
                );
            }
        }
        if self.boards.is_empty() {
            out = out.child(
                div()
                    .absolute()
                    .inset_0()
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .gap_3()
                    .child(
                        div().w(px(200.)).child(
                            native_label("empty-plane", "No Canvases")
                                .font_size(px(15.))
                                .color(SystemColor::SecondaryLabel)
                                .align(native_gpui::LabelAlign::Center),
                        ),
                    )
                    .child(
                        native_button("empty-add", "New Canvas")
                            .on_click(cx.listener(|this, _, _, cx| this.add_canvas(0, cx))),
                    ),
            );
        }
        out.into_any_element()
    }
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
            _ if self.selected.is_none() => vec![
                div()
                    .pt(px(48.))
                    .px(px(16.))
                    .child(
                        native_label("no-selection", "No Selection")
                            .font_size(px(13.))
                            .color(SystemColor::SecondaryLabel)
                            .align(native_gpui::LabelAlign::Center),
                    )
                    .into_any_element(),
            ],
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
                    .flex_none()
                    .h(px(44.))
                    .px(px(10.))
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(div().absolute().inset_0().child(glass("playbar-glass").frosting_desktop().corner_radius(px(22.))))
                    .child(slot(28., bar_button("playpause", if self.playing { "pause.fill" } else { "play.fill" }, {
                        let this = this.clone();
                        move |cx| { this.update(cx, |p, cx| p.toggle_playback(cx)).ok(); }
                    })))
                    .child(slot(28., bar_button("zoom-out", "minus.magnifyingglass", {
                        let this = this.clone();
                        move |cx| { this.update(cx, |p, cx| p.zoom_step(1. / 1.25, cx)).ok(); }
                    })))
                    .child(slot(
                        44.,
                        native_label("zoom-value", &format!("{:.0}%", self.view.zoom * 100.))
                            .font_size(px(12.))
                            .tabular(true)
                            .align(native_gpui::LabelAlign::Center)
                            .into_any_element(),
                    ))
                    .child(slot(28., bar_button("zoom-in", "plus.magnifyingglass", {
                        let this = this.clone();
                        move |cx| { this.update(cx, |p, cx| p.zoom_step(1.25, cx)).ok(); }
                    })))
                    .child(div().flex_none().w(px(1.)).h(px(20.)).mx(px(4.)).bg(system_color(SystemColor::Separator)))
                    .child(slot(
                        92.,
                        native_popup("cap", self.cap)
                            .items(CAPS.iter().map(|(l, _)| *l))
                            .control_size(ControlSize::Small)
                            .on_change(move |i, _, cx| {
                                this.update(cx, |p, cx| {
                                    p.cap = *i;
                                    for board in &p.boards {
                                        board.stage.borrow_mut().set_cap(CAPS[*i].1);
                                    }
                                    cx.notify();
                                })
                                .ok();
                            })
                            .into_any_element(),
                    )),
            );

        let plane = self.plane_element(window, metrics.left, right, metrics.top, cx);
        native_root(
            div()
                .relative()
                .size_full()
                .child(plane)
                .child(playbar)
                .child(inspector),
        )
    }
}

fn main() {
    let bundle: Value = serde_json::from_str(BUNDLE).expect("bundle json");
    let groups = groups(&bundle);
    // Fail at launch, not on the first New Canvas, if the look can't load.
    if let Err(e) = Stage::load(BUNDLE) {
        eprintln!("bundle: {e}");
        std::process::exit(1);
    }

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
            KeyBinding::new("cmd-=", ZoomIn, None),
            KeyBinding::new("cmd--", ZoomOut, None),
            KeyBinding::new("cmd-0", ActualSize, None),
            KeyBinding::new("alt-cmd-0", ZoomToFit, None),
            KeyBinding::new("cmd-n", NewLandscape, None),
            KeyBinding::new("cmd-d", DuplicateCanvas, None),
            KeyBinding::new("backspace", DeleteCanvas, None),
        ]);
        cx.on_action(|_: &NewLandscape, cx| with_project(cx, |p, cx| p.add_canvas(0, cx)));
        cx.on_action(|_: &NewPortrait, cx| with_project(cx, |p, cx| p.add_canvas(1, cx)));
        cx.on_action(|_: &NewSquare, cx| with_project(cx, |p, cx| p.add_canvas(2, cx)));
        cx.on_action(|_: &NewTall, cx| with_project(cx, |p, cx| p.add_canvas(3, cx)));
        cx.on_action(|_: &DuplicateCanvas, cx| with_project(cx, |p, cx| p.duplicate_canvas(cx)));
        cx.on_action(|_: &DeleteCanvas, cx| with_project(cx, |p, cx| p.delete_canvas(cx)));
        add_menu(
            "Canvas",
            [
                MenuCommand::new(format!("New {} Canvas", FRAMES[0].0), NewLandscape).key("cmd-n"),
                MenuCommand::new(format!("New {} Canvas", FRAMES[1].0), NewPortrait),
                MenuCommand::new(format!("New {} Canvas", FRAMES[2].0), NewSquare),
                MenuCommand::new(format!("New {} Canvas", FRAMES[3].0), NewTall),
                MenuCommand::separator(),
                MenuCommand::new("Duplicate", DuplicateCanvas).key("cmd-d"),
                MenuCommand::new("Delete", DeleteCanvas).key("backspace"),
                MenuCommand::separator(),
                MenuCommand::new("Next Station", NextStation).key("cmd-]"),
            ],
        );
        cx.on_action(|_: &ZoomIn, cx| with_project(cx, |p, cx| p.zoom_step(1.25, cx)));
        cx.on_action(|_: &ZoomOut, cx| with_project(cx, |p, cx| p.zoom_step(1. / 1.25, cx)));
        cx.on_action(|_: &ActualSize, cx| with_project(cx, |p, cx| p.actual_size(cx)));
        cx.on_action(|_: &ZoomToFit, cx| with_project(cx, |p, cx| p.zoom_to_fit(cx)));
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
                MenuCommand::separator(),
                MenuCommand::new("Zoom In", ZoomIn).key("cmd-="),
                MenuCommand::new("Zoom Out", ZoomOut).key("cmd--"),
                MenuCommand::new("Actual Size", ActualSize).key("cmd-0"),
                MenuCommand::new("Zoom to Fit", ZoomToFit).key("alt-cmd-0"),
            ],
        );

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
                    boards: Vec::new(),
                    selected: None,
                    next_id: 0,
                    view: View { origin: (0., 0.), zoom: 1. },
                    fit_mode: true,
                    plane: (0., (0., 0.)),
                    stage: None,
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
                cx.update(|cx| {
                    let Some(project) = PROJECT.with_borrow(|p| p.clone()).and_then(|p| p.upgrade()) else { return };
                    for board in &project.read(cx).boards {
                        board.stage.borrow_mut().tick();
                    }
                });
            }
        })
        .detach();
        cx.activate(true);
    });
}
