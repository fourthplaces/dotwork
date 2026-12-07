//! Dotwork, as if Apple designed it (docs/native-redesign.md): a project window with a native
//! toolbar, a sidebar of stations and layers, an edge-to-edge live canvas, a tabbed inspector
//! (Style, Motion, Assist) and a glass playback bar. The canvas is a Dotwork look drawn natively.

mod anim;
mod assist;
mod canvas;
mod color_picker;
mod curve_graph;
mod frame_clock;
mod inspector;
mod model;
mod navigator;
mod new_canvas;
mod pad;
mod plane;
mod recent;
mod settings;
mod stage;
mod timeline;
mod transition;
mod undo;

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use dotwork_player_ffi::SceneTransitionRequest;
use gpui::{
    App, AnyElement, Bounds, Context, KeyBinding, Render, SharedString, WeakEntity, Window, WindowBounds,
    WindowOptions, actions, div, point, prelude::*, px, size,
};
use native_gpui::sidebar::{NativeSidebar, SidebarIcon, SidebarOptions, sidebar_group, sidebar_item};
use native_gpui::tokens::{SystemColor, system_color};
use native_gpui::{
    ButtonBezel, ControlSize, MenuCommand, MenuEntry, MenuSection, ToolbarItem, ToolbarSegment, ToolbarStyle,
    add_menu, extend_menu, glass, install_menus, native_button, native_label, native_popup, native_root, set_toolbar, tokens, window_options,
};
use serde_json::Value;

use crate::canvas::metal_canvas;
use crate::model::Look;
use crate::plane::{Board, TITLE_ROOM, View, extent, intersects};
use crate::stage::{Cap, Stage};


actions!(
    dotwork,
    [
        ToggleInspector, ToggleTimeline, TogglePlayback, ShowStyle, ShowMotion, ShowAssist, NextStation, ZoomIn, ZoomOut, ActualSize,
        ZoomToFit, NewCanvas, Open, ClearRecent, DuplicateCanvas, DeleteCanvas, LoadProject, AddComment,
        ExploreVariations, ExportMovie, ExportGif, ExportImage, ExportWebPage, ExportBundle, ShowSettings
    ]
);

/// Opens a project from File ▸ Open Recent.
#[derive(Clone, PartialEq, gpui::Action)]
#[action(namespace = dotwork, no_json, no_register)]
struct OpenRecent {
    path: std::path::PathBuf,
}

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
const TABS: &[(&str, &str)] = &[
    ("slider.horizontal.3", "Style"),
    ("point.topleft.down.to.point.bottomright.curvepath", "Motion"),
    ("text.bubble", "Assist"),
];
// Example requests, so written the way a person would type them.

struct Project {
    /// Every artboard on the plane, in the order they were added. The fields below from
    /// `stage` to `states` mirror the selected one, so the inspector code reads one canvas.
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
    /// The selected canvas's look (the default when none is selected or it's empty).
    look: Rc<Look>,
    sidebar: Option<NativeSidebar>,
    toolbar_key: Option<(usize, bool, bool)>,
    tab: usize,
    inspector: bool,
    playing: bool,
    cap: usize,
    station: usize,
    /// Whether the sidebar highlights the station row rather than its canvas: true after a
    /// station row is picked, so the arrow keys walk the stations.
    station_row: bool,
    /// How the canvas moves to a new station.
    transition: transition::Transition,
    /// Each driver's value, in `look.drivers` order.
    drivers: Vec<f64>,
    calm: bool,
    /// Each state layer's state, in `look.layers` order.
    states: Vec<usize>,
    /// The project's name. No documents yet, so every project is Untitled.
    name: String,
    /// Inspector column width, and whether its edge is being dragged.
    inspector_width: f32,
    resizing: bool,
    /// Whether the timeline shelf shows, and how tall it is.
    shelf: bool,
    shelf_height: f32,
    /// The window's undo manager, once the window exists.
    undo: Option<undo::Undo>,
    /// The New Canvas sheet while it's up.
    sheet: Option<native_gpui::surfaces::NativeSheet>,
    /// Steps the canvases once per screen refresh.
    clock: Option<frame_clock::Running>,
    /// The map of the plane at the foot of the sidebar.
    navigator: Option<navigator::Navigator>,
}

/// What menu validation needs, mirrored at each render: AppKit asks outside gpui's update.
#[derive(Clone, Copy, Default)]
struct MenuState {
    inspector: bool,
    timeline: bool,
    selection: bool,
    playing: bool,
    /// Whether there's anything on the plane to play or zoom.
    canvases: bool,
}

thread_local! {
    static MENU: std::cell::Cell<MenuState> = std::cell::Cell::new(MenuState::default());
}

fn is<A: gpui::Action>(action: &dyn gpui::Action) -> bool {
    action.as_any().downcast_ref::<A>().is_some()
}

/// Each screen refresh: open files sent to the app, then step every canvas.
fn on_frame(cx: &mut App) {
    let Some(project) = PROJECT.with_borrow(|p| p.clone()).and_then(|p| p.upgrade()) else { return };
    let opening = OPENING.with_borrow_mut(std::mem::take);
    if !opening.is_empty() {
        project.update(cx, |p, cx| {
            for path in &opening {
                p.open_path(path, cx);
            }
        });
    }
    for stage in project.read(cx).boards.iter().filter_map(|b| b.stage.as_ref()) {
        stage.borrow_mut().tick();
    }
}

thread_local! {
    static OPENING: RefCell<Vec<std::path::PathBuf>> = const { RefCell::new(Vec::new()) };
}

/// A `file://` URL as a path, with its percent escapes undone.
fn file_path(url: &str) -> Option<std::path::PathBuf> {
    let rest = url.strip_prefix("file://")?;
    let bytes = rest.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(b) = u8::from_str_radix(std::str::from_utf8(&bytes[i + 1..i + 3]).ok()?, 16) {
                out.push(b);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    Some(std::path::PathBuf::from(String::from_utf8(out).ok()?))
}

thread_local! {
    /// Each canvas in the sidebar and whether it had stations, as of the last sync.
    static SIDEBAR_SHAPE: RefCell<Vec<(u64, bool)>> = const { RefCell::new(Vec::new()) };
    static PROJECT: RefCell<Option<WeakEntity<Project>>> = const { RefCell::new(None) };
}

/// Like `with_project`, for work that needs the window too, such as presenting a sheet.
fn with_project_in(window: &mut Window, cx: &mut App, f: impl FnOnce(&mut Project, &mut Window, &mut Context<Project>)) {
    if let Some(p) = PROJECT.with_borrow(|p| p.clone()) {
        p.update(cx, |p, cx| f(p, window, cx)).ok();
    }
}

fn with_project(cx: &mut App, f: impl FnOnce(&mut Project, &mut Context<Project>) + 'static) {
    if let Some(p) = PROJECT.with_borrow(|p| p.clone()) {
        p.update(cx, f).ok();
    }
}

/// A sidebar row: a canvas, or one of its stations.
#[derive(Clone, Copy)]
enum Row {
    Canvas(u64),
    Station(u64, usize),
}

impl Row {
    fn id(self) -> String {
        match self {
            Row::Canvas(board) => format!("board/{board}"),
            Row::Station(board, station) => format!("board/{board}/{station}"),
        }
    }

    fn parse(id: &str) -> Option<Row> {
        let mut parts = id.strip_prefix("board/")?.split('/');
        let board = parts.next()?.parse().ok()?;
        match parts.next() {
            None => Some(Row::Canvas(board)),
            Some(s) => Some(Row::Station(board, s.parse().ok()?)),
        }
    }

    fn board(self) -> u64 {
        match self {
            Row::Canvas(board) | Row::Station(board, _) => board,
        }
    }
}

impl Project {
    fn install(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let sidebar = NativeSidebar::install(window, cx, SidebarOptions::default());
        sidebar.on_select(cx.listener(|this, id: &Option<SharedString>, _, cx| {
            let Some(row) = id.as_deref().and_then(Row::parse) else { return };
            let Some(i) = this.index_of(row.board()) else { return };
            this.select(Some(i), cx);
            this.station_row = matches!(row, Row::Station(..));
            if let Row::Station(_, station) = row {
                if station != this.station {
                    this.go_to(station, cx);
                }
            }
            this.sync_sidebar();
        }));
        // Right-click acts on the row clicked, as in Finder, and selects its canvas first.
        sidebar.on_menu(
            |id| match Row::parse(id) {
                Some(Row::Canvas(_)) => vec![
                    MenuEntry::item("Duplicate"),
                    MenuEntry::item("Load Project…"),
                    MenuEntry::separator(),
                    MenuEntry::item("Delete"),
                ],
                _ => Vec::new(),
            },
            |id, picked, _, cx| {
                let Some(Row::Canvas(board)) = Row::parse(id) else { return };
                with_project(cx, move |p, cx| {
                    let Some(i) = p.index_of(board) else { return };
                    p.select(Some(i), cx);
                    match picked {
                        0 => p.duplicate_canvas(cx),
                        1 => p.choose_project(board, cx),
                        3 => p.delete_canvas(cx),
                        _ => {}
                    }
                });
            },
        );
        if let Some(manager) = sidebar.window_frame_window().and_then(|w| w.undoManager()) {
            self.undo = Some(undo::Undo::new(manager));
        }
        if let Some(ns_window) = sidebar.window_frame_window() {
            // A closed window keeps its frame name, and a window opened after it couldn't take it.
            let closing = ns_window.clone();
            window.on_window_should_close(cx, move |_, _| {
                closing.setFrameAutosaveName(&objc2_foundation::NSString::from_str(""));
                true
            });
            // AppKit keeps the window's size and place between launches. Off this update, so
            // the resize it makes can reach gpui.
            cx.spawn(async move |_, _| {
                let name = objc2_foundation::NSString::from_str("Project");
                ns_window.setFrameUsingName(&name);
                ns_window.setFrameAutosaveName(&name);
            })
            .detach();
        }
        if let Some(view) = sidebar.window_frame_window().and_then(|w| w.contentView()) {
            // AppKit can fire the link mid-update, while a sheet slides in from inside one, so a
            // busy app skips the frame (`update_window` tries the borrow) instead of panicking.
            let app = cx.to_async();
            let handle = window.window_handle();
            self.clock = Some(frame_clock::start(&view, move || {
                app.clone().update_window(handle, |_, _, cx| on_frame(cx)).ok();
            }));
        }
        if let Some(ns_window) = sidebar.window_frame_window() {
            // Off gpui's update like the clock: AppKit sends the map's events from its own loop.
            let this = cx.entity().downgrade();
            let app = cx.to_async();
            let handle = window.window_handle();
            self.navigator = navigator::Navigator::install(&ns_window, move |m| {
                let this = this.clone();
                app.clone().update_window(handle, move |_, _, cx| this.update(cx, |p, cx| p.navigate(m, cx)).ok()).ok();
            });
        }
        self.sidebar = Some(sidebar);
        self.sync_sidebar();
        cx.observe_window_activation(window, |_, _, cx| cx.notify()).detach();
        window.set_window_title(&self.name);
    }

    /// Rebuild the sidebar from the canvases and show the selection.
    fn sync_sidebar(&self) {
        let Some(sidebar) = &self.sidebar else { return };
        // Each canvas, with its stations under it. A station's mark works like a radio button:
        // filled in the accent color for the one the canvas rests on.
        let boards = self.boards.iter().enumerate().map(|(i, board)| {
            let look = if Some(i) == self.selected { &self.look } else { &board.look };
            let active = if Some(i) == self.selected { self.station } else { board.station };
            sidebar_item(Row::Canvas(board.id).id(), board.title.clone()).symbol(board.symbol).children(
                look.stations.iter().enumerate().map(|(s, station)| {
                    let row = sidebar_item(Row::Station(board.id, s).id(), station.title.clone());
                    if s == active {
                        row.icon(SidebarIcon::TintedSymbol("circle.inset.filled".into(), SystemColor::ControlAccent))
                    } else {
                        row.symbol("circle")
                    }
                }),
            )
        });
        let items = [sidebar_group("canvases", self.name.clone()).children(boards)];
        // Workaround, NativeGPUI 63a384c: when a row gains its first children (or loses its last),
        // the sidebar inserts them without reloading the row itself, so AppKit keeps its old
        // layout and the disclosure arrow lands on the icon. Only an update from empty reloads
        // everything, so a canvas gaining or losing stations empties the sidebar first, keeping
        // which canvases were open. Remove once the sidebar reloads a row whose children change.
        let shape: Vec<(u64, bool)> = self.boards.iter().enumerate().map(|(i, b)| {
            let look = if Some(i) == self.selected { &self.look } else { &b.look };
            (b.id, !look.stations.is_empty())
        }).collect();
        let changed = SIDEBAR_SHAPE.with_borrow(|old| {
            shape.iter().any(|(id, has)| old.iter().any(|(o, had)| o == id && had != has))
        });
        if changed {
            let open: Vec<u64> = self.boards.iter().map(|b| b.id).filter(|&id| sidebar.is_expanded(&Row::Canvas(id).id())).collect();
            sidebar.update(&[]);
            // The project's name heads the sidebar; the window has no other title.
            sidebar.update(&items);
            for id in open {
                sidebar.set_expanded(&Row::Canvas(id).id(), true);
            }
        } else {
            sidebar.update(&items);
        }
        SIDEBAR_SHAPE.set(shape);
        match self.selected.map(|i| self.boards[i].id) {
            Some(id) => {
                // The canvas being worked on shows its stations; others stay as they were left.
                sidebar.set_expanded(&Row::Canvas(id).id(), true);
                // A highlighted station follows the station the canvas moves to (⌘], undo).
                let row = if self.station_row && self.station < self.look.stations.len() {
                    Row::Station(id, self.station)
                } else {
                    Row::Canvas(id)
                };
                sidebar.set_selected(Some(&row.id()));
            }
            None => sidebar.set_selected(None),
        }
    }

    /// Put a new canvas of `frame` to the right of the others and select it.
    fn add_canvas(&mut self, w: f32, h: f32, cx: &mut Context<Self>) {
        let symbol = if w > h {
            "rectangle"
        } else if h > w {
            "rectangle.portrait"
        } else {
            "square"
        };
        self.place(symbol, w, h, None, cx);
    }

    /// File ▸ Open: ask for a project, then open it.
    fn open_dialog(&mut self, cx: &mut Context<Self>) {
        let paths = cx.prompt_for_paths(gpui::PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Open".into()),
        });
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(paths))) = paths.await else { return };
            let Some(path) = paths.into_iter().next() else { return };
            this.update(cx, |p, cx| p.open_path(&path, cx)).ok();
        })
        .detach();
    }

    /// Open a project into the selected canvas if it's empty, else into a new one, so opening
    /// never replaces what a canvas already runs.
    fn open_path(&mut self, path: &std::path::Path, cx: &mut Context<Self>) {
        let target = match self.selected {
            Some(i) if self.boards[i].stage.is_none() => self.boards[i].id,
            _ => {
                let (_, _, w, h) = FRAMES[0];
                self.add_canvas(w, h, cx);
                self.boards[self.boards.len() - 1].id
            }
        };
        self.load_project_file(target, path, cx);
    }

    fn duplicate_canvas(&mut self, cx: &mut Context<Self>) {
        let Some(i) = self.selected else { return };
        let (symbol, w, h) = (self.boards[i].symbol, self.boards[i].world[2], self.boards[i].world[3]);
        self.place(symbol, w, h, Some(i), cx);
    }

    /// Make a canvas: empty, or with `copy`, running that canvas's project from its station and
    /// hand-set dials.
    fn place(&mut self, symbol: &'static str, w: f32, h: f32, copy: Option<usize>, cx: &mut Context<Self>) {
        self.save_selected();
        // A copy takes the station and only the dials someone changed by hand; the rest keep
        // following the station, as they do on the original.
        let source = copy.and_then(|src| {
            let b = &self.boards[src];
            Some((b.bundle.clone()?, b.station, b.overrides.clone()))
        });
        let x = self.boards.iter().map(|b| b.world[0] + b.world[2] + GAP).fold(0., f32::max);
        // Canvases share a bottom edge, like slides on a light table.
        let y = self.boards.first().map_or(0., |b| b.world[1] + b.world[3]) - h;
        let id = self.next_id;
        self.next_id += 1;
        self.boards.push(Board {
            id,
            title: format!("Canvas {}", id + 1),
            symbol,
            stage: None,
            look: Rc::new(Look::default()),
            bundle: None,
            problem: None,
            world: [x, y, w, h],
            station: 0,
            states: Vec::new(),
            calm: false,
            drivers: Vec::new(),
            overrides: Default::default(),
            assist: Default::default(),
            timeline: Default::default(),
        });
        if let Some((bundle, station, overrides)) = source {
            let last = self.boards.len() - 1;
            if let Err(e) = self.load_into(last, bundle, station, overrides) {
                self.boards[last].problem = Some(e);
            }
        }
        self.record(if copy.is_some() { "Duplicate Canvas" } else { "Add Canvas" }, undo::Op::Remove(id));
        self.selected = None;
        self.select(Some(self.boards.len() - 1), cx);
        // Show the new canvas: refit while the view hasn't been moved by hand, else refit too,
        // since a canvas placed off-screen would look like nothing happened.
        self.fit_mode = true;
        self.sync_sidebar();
        cx.notify();
    }

    /// Run a Dotwork project's bundle on canvas `i`, starting at `station` with `overrides` set.
    fn load_into(&mut self, i: usize, json: Rc<str>, station: usize, overrides: HashMap<String, Value>) -> Result<(), String> {
        let value: Value = serde_json::from_str(&json).map_err(|_| "It isn't a Dotwork project bundle.".to_owned())?;
        let look = Rc::new(Look::read(&value));
        let mut stage = Stage::load(&json)?;
        stage.set_cap(CAPS[self.cap].1);
        // A canvas starts out following the system's Reduce Motion; its own switch can differ.
        let calm = objc2_app_kit::NSWorkspace::sharedWorkspace().accessibilityDisplayShouldReduceMotion();
        if calm {
            stage.player.set_calm(true);
        }
        if !self.playing {
            stage.player.pause();
        }
        for (id, v) in &overrides {
            stage.player.set_param(id, v.clone()).ok();
        }
        if let Some(st) = look.stations.get(station) {
            if let Err(e) = stage.player.go_to_scene(&st.id, None) {
                eprintln!("station: {e}");
            }
        }
        let b = &mut self.boards[i];
        b.states = look.layers.iter().map(|l| l.initial).collect();
        b.drivers = look.drivers.iter().map(|d| d.min).collect();
        (b.station, b.overrides, b.calm) = (station, overrides, calm);
        (b.stage, b.look, b.bundle, b.problem) = (Some(Rc::new(RefCell::new(stage))), look, Some(json), None);
        Ok(())
    }

    /// Ask for a project bundle and load it onto the canvas with id `board`.
    fn choose_project(&mut self, board: u64, cx: &mut Context<Self>) {
        let paths = cx.prompt_for_paths(gpui::PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Load".into()),
        });
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(paths))) = paths.await else { return };
            let Some(path) = paths.into_iter().next() else { return };
            this.update(cx, |p, cx| p.load_project_file(board, &path, cx)).ok();
        })
        .detach();
    }

    fn load_project_file(&mut self, board: u64, path: &std::path::Path, cx: &mut Context<Self>) {
        let Some(i) = self.index_of(board) else { return };
        self.save_selected();
        let loaded = std::fs::read_to_string(path)
            .map_err(|e| e.to_string())
            .and_then(|json| self.load_into(i, json.into(), 0, Default::default()));
        match &loaded {
            Ok(()) => recent::add(path),
            Err(_) => {}
        }
        if let Err(e) = loaded {
            let name = path.file_name().map_or_else(String::new, |n| n.to_string_lossy().into_owned());
            eprintln!("{}: {e}", path.display());
            self.boards[i].problem = Some(format!("Couldn't load “{name}”. {e}"));
        }
        // Reselect so the inspector mirrors what the canvas now runs.
        let selected = self.selected.take();
        self.select(selected.or(Some(i)), cx);
        self.sync_sidebar();
        cx.notify();
    }

    fn delete_canvas(&mut self, cx: &mut Context<Self>) {
        let Some(i) = self.selected else { return };
        let board = self.remove_board(i, cx);
        self.record("Delete Canvas", undo::Op::Restore(Box::new(board), i));
    }

    /// Take the canvas at `i` off the plane, keeping the selection where it can stay.
    fn remove_board(&mut self, i: usize, cx: &mut Context<Self>) -> Board {
        self.save_selected();
        let keep = self.selected.map(|s| self.boards[s].id);
        let board = self.boards.remove(i);
        self.selected = None;
        let next = keep
            .and_then(|id| self.boards.iter().position(|b| b.id == id))
            .or_else(|| (!self.boards.is_empty()).then(|| i.min(self.boards.len() - 1)));
        self.select(next, cx);
        self.sync_sidebar();
        cx.notify();
        board
    }

    fn record(&mut self, name: &str, op: undo::Op) {
        if let Some(u) = &mut self.undo {
            u.record(name, op);
        }
    }

    fn index_of(&self, board: u64) -> Option<usize> {
        self.boards.iter().position(|b| b.id == board)
    }

    /// Run an undo step; each arm records its own way back, which AppKit files as Redo.
    fn apply(&mut self, name: &str, op: undo::Op, cx: &mut Context<Self>) {
        match op {
            undo::Op::Remove(id) => {
                let Some(i) = self.index_of(id) else { return };
                let board = self.remove_board(i, cx);
                self.record(name, undo::Op::Restore(Box::new(board), i));
            }
            undo::Op::Restore(board, i) => {
                let (id, i) = (board.id, i.min(self.boards.len()));
                self.save_selected();
                self.boards.insert(i, *board);
                self.selected = None;
                self.select(Some(i), cx);
                self.record(name, undo::Op::Remove(id));
            }
            undo::Op::Param { board, id, value } => {
                let Some(i) = self.index_of(board) else { return };
                self.select(Some(i), cx);
                let before = self.boards[i].overrides.get(&id).cloned();
                let Some(stage) = self.boards[i].stage.clone() else { return };
                let mut stage = stage.borrow_mut();
                match &value {
                    Some(v) => {
                        stage.player.set_param(&id, v.clone()).ok();
                    }
                    None => {
                        stage.player.clear_param(&id).ok();
                    }
                }
                stage.touch();
                drop(stage);
                match value {
                    Some(v) => self.boards[i].overrides.insert(id.clone(), v),
                    None => self.boards[i].overrides.remove(&id),
                };
                if let Some(u) = &mut self.undo {
                    u.record_param(name, board, &id, before);
                }
                cx.notify();
            }
            undo::Op::Station { board, station } => {
                let Some(i) = self.index_of(board) else { return };
                self.select(Some(i), cx);
                self.go_to(station, cx);
            }
            undo::Op::Rename { board, title } => {
                let Some(i) = self.index_of(board) else { return };
                self.rename(i, title, cx);
            }
            undo::Op::Dials { board, values } => {
                let Some(i) = self.index_of(board) else { return };
                self.select(Some(i), cx);
                self.set_dials(i, name, values, cx);
            }
        }
    }

    fn rename(&mut self, i: usize, title: String, cx: &mut Context<Self>) {
        let old = std::mem::replace(&mut self.boards[i].title, title);
        let board = self.boards[i].id;
        self.record("Rename Canvas", undo::Op::Rename { board, title: old });
        self.sync_sidebar();
        cx.notify();
    }

    /// Copy the inspector's mirror of the selected canvas back into it.
    fn save_selected(&mut self) {
        if let Some(i) = self.selected {
            let b = &mut self.boards[i];
            (b.station, b.calm) = (self.station, self.calm);
            b.states.clone_from(&self.states);
            b.drivers.clone_from(&self.drivers);
        }
    }

    fn go_to(&mut self, station: usize, cx: &mut Context<Self>) {
        let Some(i) = self.selected else { return };
        if station != self.station {
            let board = self.boards[i].id;
            self.record("Change Station", undo::Op::Station { board, station: self.station });
        }
        self.station = station;
        let request = SceneTransitionRequest {
            duration_secs: self.transition.duration,
            curve: self.transition.curve(),
            mode: "auto".into(),
        };
        let Some(stage) = self.stage.clone() else { return };
        let mut stage = stage.borrow_mut();
        if let Some(st) = self.look.stations.get(station) {
            if let Err(e) = stage.player.go_to_scene(&st.id, Some(&request)) {
                eprintln!("station: {e}");
            }
        }
        stage.touch();
        drop(stage);
        self.sync_sidebar();
        cx.notify();
    }

    fn set_param(&mut self, id: &str, value: Value, cx: &mut Context<Self>) {
        let Some(stage) = self.stage.clone() else { return };
        if let Some(i) = self.selected {
            let before = self.boards[i].overrides.insert(id.to_owned(), value.clone());
            let label = self.look.groups.iter().flat_map(|g| &g.dials).find(|d| d.id == id).map_or(id, |d| d.label.as_str());
            let name = format!("Change {label}");
            let board = self.boards[i].id;
            if let Some(u) = &mut self.undo {
                u.record_param(&name, board, id, before);
            }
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
        for stage in self.boards.iter().filter_map(|b| b.stage.as_ref()) {
            let mut stage = stage.borrow_mut();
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
        // A look being tried on the canvas being left goes away.
        if let Some(old) = self.selected {
            self.end_preview(old);
        }
        self.save_selected();
        self.selected = index;
        // Picking a canvas anywhere but its station rows highlights the canvas row.
        self.station_row = false;
        match index.map(|i| &self.boards[i]) {
            Some(new) => {
                (self.station, self.calm) = (new.station, new.calm);
                self.states.clone_from(&new.states);
                self.drivers.clone_from(&new.drivers);
                self.stage = new.stage.clone();
                self.look = new.look.clone();
            }
            None => {
                self.stage = None;
                self.look = Rc::new(Look::default());
            }
        }
        self.sync_sidebar();
        cx.notify();
    }

    /// Zoom around the middle of the plane to `zoom`.
    fn zoom_to(&mut self, zoom: f32, cx: &mut Context<Self>) {
        let (w, h) = self.plane.1;
        self.fit_mode = false;
        self.view.zoom_by(zoom / self.view.zoom, (w / 2., h / 2.));
        cx.notify();
    }

    /// The next rung of the zoom ladder strictly above (`up`) or below the current zoom.
    fn zoom_step(&mut self, up: bool, cx: &mut Context<Self>) {
        if let Some(next) = plane::ladder_step(self.view.zoom, up) {
            self.zoom_to(next, cx);
        }
    }

    fn actual_size(&mut self, cx: &mut Context<Self>) {
        self.zoom_to(1., cx);
    }

    /// Pan or zoom from the navigator.
    fn navigate(&mut self, m: navigator::Move, cx: &mut Context<Self>) {
        self.fit_mode = false;
        match m {
            navigator::Move::To(origin) => self.view.origin = origin,
            navigator::Move::Zoom(factor) => {
                let (w, h) = self.plane.1;
                self.view.zoom_by(factor, (w / 2., h / 2.));
            }
        }
        cx.notify();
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
        let key = (self.tab, self.inspector, false);
        if self.toolbar_key == Some(key) {
            return;
        }
        self.toolbar_key = Some(key);
        let share = [
            MenuEntry::item("Movie…").symbol("film"),
            MenuEntry::item("Animated GIF…").symbol("photo.stack"),
            MenuEntry::item("Image…").symbol("photo"),
            MenuEntry::item("Web Page…").symbol("globe"),
            MenuEntry::separator(),
            MenuEntry::item("Dotwork Bundle…").symbol("shippingbox"),
        ];
        let items = vec![
            ToolbarItem::symbol("sidebar", "sidebar.left", "Sidebar")
                .tool_tip("Show or Hide Sidebar")
                .on_click(|_, cx| with_project(cx, |p, _| if let Some(s) = &p.sidebar { s.toggle() })),
            ToolbarItem::flexible_space(),
            ToolbarItem::symbol("add", "plus", "New Canvas")
                .tool_tip("New Canvas")
                .on_click(|window, cx| with_project_in(window, cx, |p, window, cx| p.new_canvas_sheet(window, cx))),
            // Not built yet, so dimmed here and in their menus.
            ToolbarItem::symbol("comment", "text.bubble", "Comment").tool_tip("Add Comment").enabled(false),
            ToolbarItem::symbol("explore", "dice", "Explore").tool_tip("Explore Variations").enabled(false),
            ToolbarItem::menu("share", "square.and.arrow.up", "Share", share).tool_tip("Export").enabled(false),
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
}

/// A fixed-width slot, so a native control keeps its size inside a flex row.
fn slot(width: f32, child: AnyElement) -> AnyElement {
    div().flex_none().w(px(width)).h(px(28.)).flex().items_center().justify_center().child(child).into_any_element()
}

/// A borderless symbol button for the playback bar.
fn bar_button(id: &'static str, symbol: &str, enabled: bool, click: impl Fn(&mut App) + 'static) -> AnyElement {
    native_button(id, "")
        .enabled(enabled)
        .symbol(symbol)
        .bezel_style(ButtonBezel::Toolbar)
        // The glass bar is already the container; no box per icon until hover.
        .border_on_hover(true)
        .square(28.)
        .on_click(move |_, _, cx| click(cx))
        .into_any_element()
}

/// An artboard with nothing loaded: a frame with a button to load a project into it.
fn empty_canvas(board: &Board, cx: &mut Context<Project>) -> AnyElement {
    let id = board.id;
    let this = cx.entity().downgrade();
    let mut column = div()
        .size_full()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap_2()
        .px_4()
        .bg(system_color(SystemColor::QuaternaryLabel))
        .border_1()
        .border_color(system_color(SystemColor::Separator))
        .child(
            native_button(("load-project", id as usize), "Load Project…").on_click(move |_, _, cx| {
                this.update(cx, |p, cx| p.choose_project(id, cx)).ok();
            }),
        );
    if let Some(problem) = &board.problem {
        column = column.child(
            // A wrapping label takes its parent's size: the canvas's width, room for three lines.
            div().w_full().max_w(px(260.)).h(px(44.)).child(
                native_label(("load-problem", id as usize), problem)
                    .font_size(px(11.))
                    .color(SystemColor::SecondaryLabel)
                    .align(native_gpui::LabelAlign::Center)
                    .wraps(true),
            ),
        );
    }
    column.into_any_element()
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
            self.view = View::fit(extent(&self.boards), size, (f32::from(top), 62. + self.timeline_px()));
        }
        let screen = [0., 0., size.0, size.1];
        if let Some(nav) = &self.navigator {
            let shapes = self.boards.iter().enumerate().map(|(i, b)| navigator::Shape {
                world: b.world,
                filled: b.stage.is_some(),
                selected: Some(i) == self.selected,
            });
            let (origin, zoom) = (self.view.origin, self.view.zoom);
            nav.show(navigator::Picture {
                shapes: shapes.collect(),
                viewport: [origin.0, origin.1, size.0 / zoom, size.1 / zoom],
                active: window.is_window_active(),
            });
        }
        // Accent while the window is key, like a selection in any Mac list.
        let accent = system_color(if window.is_window_active() { SystemColor::ControlAccent } else { SystemColor::SecondaryLabel });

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
            if let Some(stage) = &board.stage {
                stage.borrow_mut().visible = visible;
            }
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
                    .child(match &board.stage {
                        Some(stage) => metal_canvas(("canvas", board.id as usize), stage.clone(), (board.world[2] as f64, board.world[3] as f64)).into_any_element(),
                        None => empty_canvas(board, cx),
                    }),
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
                        native_button("empty-add", "New Canvas…")
                            .on_click(cx.listener(|this, _, window, cx| this.new_canvas_sheet(window, cx))),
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
        let canvases = !self.boards.is_empty();
        MENU.set(MenuState { inspector: self.inspector, timeline: self.shelf, selection: self.selected.is_some(), playing: self.playing, canvases });
        // This window's own sidebar: the global holds whichever sidebar laid out last, Settings' included.
        let metrics = self.sidebar.as_ref().map(|s| s.metrics()).unwrap_or_default();
        let this = cx.entity().downgrade();

        let right = px(self.inspector_px());
        self.tick_timeline(window);
        let inspector = self.inspector_element(metrics.top, cx);
        // The plane first: fitting sets the zoom the playback bar shows.
        let plane = self.plane_element(window, metrics.left, right, metrics.top, cx);

        // The glass playback bar, floating over the bottom of the canvas like QuickTime's.
        let shelf = self.timeline_element(metrics.left, right, window, cx);
        let toggle_shelf = this.clone();
        let playbar = div()
            .absolute()
            .bottom(px(18. + self.timeline_px()))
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
                    .child(slot(28., bar_button("playpause", if self.playing { "pause.fill" } else { "play.fill" }, canvases, {
                        let this = this.clone();
                        move |cx| { this.update(cx, |p, cx| p.toggle_playback(cx)).ok(); }
                    })))
                    .child(slot(28., bar_button("zoom-out", "minus.magnifyingglass", canvases, {
                        let this = this.clone();
                        move |cx| { this.update(cx, |p, cx| p.zoom_step(false, cx)).ok(); }
                    })))
                    .child(slot(
                        44.,
                        native_label("zoom-value", &format!("{:.0}%", self.view.zoom * 100.))
                            .font_size(px(12.))
                            .tabular(true)
                            .disabled(!canvases)
                            .align(native_gpui::LabelAlign::Center)
                            .into_any_element(),
                    ))
                    .child(slot(28., bar_button("zoom-in", "plus.magnifyingglass", canvases, {
                        let this = this.clone();
                        move |cx| { this.update(cx, |p, cx| p.zoom_step(true, cx)).ok(); }
                    })))
                    .child(div().flex_none().w(px(1.)).h(px(20.)).mx(px(4.)).bg(system_color(SystemColor::Separator)))
                    .child(slot(
                        92.,
                        native_popup("cap", self.cap)
                            .enabled(canvases)
                            .items(CAPS.iter().map(|(l, _)| *l))
                            .control_size(ControlSize::Small)
                            .on_change(move |i, _, cx| {
                                this.update(cx, |p, cx| {
                                    p.cap = *i;
                                    for board in &p.boards {
                                        if let Some(stage) = &board.stage {
                                            stage.borrow_mut().set_cap(CAPS[*i].1);
                                        }
                                    }
                                    cx.notify();
                                })
                                .ok();
                            })
                            .into_any_element(),
                    ))
                    .child(div().flex_none().w(px(1.)).h(px(20.)).mx(px(4.)).bg(system_color(SystemColor::Separator)))
                    .child(slot(28., bar_button("timeline", "timeline.selection", self.selected.is_some(), move |cx| {
                        toggle_shelf.update(cx, |p, cx| p.toggle_timeline(cx)).ok();
                    }))),
            );

        // A control still springing or fading draws again next frame.
        if anim::take_moving() {
            window.request_animation_frame();
        }
        native_root(
            div()
                .relative()
                .size_full()
                .on_mouse_move(cx.listener(|this, e: &gpui::MouseMoveEvent, window, cx| {
                    if this.resizing {
                        let width = f32::from(window.viewport_size().width);
                        this.drag_inspector(width, f32::from(e.position.x), cx);
                    }
                }))
                .on_mouse_up(gpui::MouseButton::Left, cx.listener(|this, _: &gpui::MouseUpEvent, _, cx| {
                    this.end_inspector_drag();
                    this.end_timeline_scrub(cx);
                }))
                // A click anywhere GPUI draws ends typing in a value field, as in any Mac form.
                .capture_any_mouse_down(|_, window, cx| inspector::click_outside_field(window, cx))
                .child(plane)
                .children(shelf)
                // Native views draw over GPUI's, so the bar steps aside for a clip's editor.
                .when(!self.clip_editor_open(), |el| el.child(playbar))
                .child(inspector),
        )
    }
}

fn main() {
    let app = gpui_platform::application();
    // Files sent from Finder, the Dock or `open -a`, opened on the next tick once there's a window.
    app.on_open_urls(|urls| {
        let paths = urls.iter().filter_map(|u| file_path(u));
        OPENING.with_borrow_mut(|q| q.extend(paths));
    });
    // Clicking the Dock icon with the window closed brings one back.
    app.on_reopen(open_window);
    app.run(move |cx: &mut App| {
        tokens::init(cx);
        install_menus(cx);
        cx.bind_keys([
            KeyBinding::new("alt-cmd-i", ToggleInspector, None),
            KeyBinding::new("alt-cmd-t", ToggleTimeline, None),
            KeyBinding::new("space", TogglePlayback, None),
            KeyBinding::new("alt-cmd-1", ShowStyle, None),
            KeyBinding::new("alt-cmd-2", ShowMotion, None),
            KeyBinding::new("alt-cmd-3", ShowAssist, None),
            KeyBinding::new("cmd-]", NextStation, None),
            KeyBinding::new("cmd-=", ZoomIn, None),
            KeyBinding::new("cmd--", ZoomOut, None),
            KeyBinding::new("cmd-0", ActualSize, None),
            KeyBinding::new("alt-cmd-0", ZoomToFit, None),
            KeyBinding::new("cmd-n", NewCanvas, None),
            KeyBinding::new("cmd-o", Open, None),
            KeyBinding::new("cmd-d", DuplicateCanvas, None),
            KeyBinding::new("backspace", DeleteCanvas, None),
            KeyBinding::new("cmd-,", ShowSettings, None),
        ]);
        cx.on_action(|_: &NewCanvas, cx| {
            // With no window, a new one is the place to make a canvas.
            // The sheet goes on the project window, even when Settings is in front.
            match cx.windows().into_iter().find_map(|w| w.downcast::<Project>()) {
                Some(window) => {
                    window.update(cx, |_, window, cx| with_project_in(window, cx, |p, window, cx| p.new_canvas_sheet(window, cx))).ok();
                }
                None => open_window(cx),
            }
        });
        cx.on_action(|_: &ShowSettings, cx| settings::open(cx));
        extend_menu(MenuSection::App, [MenuCommand::new("Settings…", ShowSettings).key("cmd-,")]);
        cx.on_action(|_: &Open, cx| {
            ensure_window(cx);
            with_project(cx, |p, cx| p.open_dialog(cx))
        });
        cx.on_action(|a: &OpenRecent, cx| {
            ensure_window(cx);
            let path = a.path.clone();
            with_project(cx, move |p, cx| p.open_path(&path, cx))
        });
        cx.on_action(|_: &ClearRecent, _| recent::clear());
        cx.on_action(|_: &LoadProject, cx| {
            with_project(cx, |p, cx| {
                if let Some(i) = p.selected {
                    p.choose_project(p.boards[i].id, cx);
                }
            })
        });
        cx.on_action(|_: &DuplicateCanvas, cx| with_project(cx, |p, cx| p.duplicate_canvas(cx)));
        cx.on_action(|_: &DeleteCanvas, cx| with_project(cx, |p, cx| p.delete_canvas(cx)));
        add_menu(
            "Canvas",
            [
                MenuCommand::new("New Canvas…", NewCanvas).key("cmd-n"),
                MenuCommand::separator(),
                MenuCommand::new("Duplicate", DuplicateCanvas).key("cmd-d"),
                MenuCommand::new("Delete", DeleteCanvas).key("backspace"),
                MenuCommand::separator(),
                MenuCommand::new("Load Project…", LoadProject),
                MenuCommand::separator(),
                MenuCommand::new("Next Station", NextStation).key("cmd-]"),
                MenuCommand::separator(),
                MenuCommand::new("Add Comment", AddComment),
                MenuCommand::new("Explore Variations…", ExploreVariations),
            ],
        );
        extend_menu(
            MenuSection::File,
            [
                MenuCommand::new("Open…", Open).key("cmd-o"),
                MenuCommand::submenu("Open Recent", []).filled(|| {
                    let mut rows: Vec<MenuCommand> = recent::list()
                        .into_iter()
                        .map(|path| {
                            let name = path.file_name().map_or_else(|| path.to_string_lossy(), |n| n.to_string_lossy()).into_owned();
                            MenuCommand::new(name, OpenRecent { path })
                        })
                        .collect();
                    if !rows.is_empty() {
                        rows.push(MenuCommand::separator());
                    }
                    rows.push(MenuCommand::new("Clear Menu", ClearRecent));
                    rows
                }),
                MenuCommand::separator(),
                MenuCommand::submenu(
                    "Export To",
                    [
                        MenuCommand::new("Movie…", ExportMovie),
                        MenuCommand::new("Animated GIF…", ExportGif),
                        MenuCommand::new("Image…", ExportImage),
                        MenuCommand::new("Web Page…", ExportWebPage),
                        MenuCommand::separator(),
                        MenuCommand::new("Dotwork Bundle…", ExportBundle),
                    ],
                ),
            ],
        );
        // No help pages yet, so no Help item that would open an error.
        native_gpui::set_menu("Help", []);
        native_gpui::on_menu_enabled(|a| {
            let m = MENU.get();
            if is::<ClearRecent>(a) {
                return !recent::list().is_empty();
            }
            if is::<DuplicateCanvas>(a) || is::<DeleteCanvas>(a) || is::<ToggleTimeline>(a) || is::<NextStation>(a) || is::<LoadProject>(a) {
                return m.selection;
            }
            if is::<TogglePlayback>(a) || is::<ZoomIn>(a) || is::<ZoomOut>(a) || is::<ActualSize>(a) || is::<ZoomToFit>(a) {
                return m.canvases;
            }
            !(is::<AddComment>(a)
                || is::<ExploreVariations>(a)
                || is::<ExportMovie>(a)
                || is::<ExportGif>(a)
                || is::<ExportImage>(a)
                || is::<ExportWebPage>(a)
                || is::<ExportBundle>(a))
        });
        native_gpui::on_menu_title(|a| {
            let m = MENU.get();
            if is::<ToggleInspector>(a) {
                return Some(if m.inspector { "Hide Inspector" } else { "Show Inspector" }.into());
            }
            if is::<ToggleTimeline>(a) {
                return Some(if m.timeline { "Hide Timeline" } else { "Show Timeline" }.into());
            }
            if is::<TogglePlayback>(a) {
                return Some(if m.playing { "Pause" } else { "Play" }.into());
            }
            None
        });
        cx.on_action(|_: &ZoomIn, cx| with_project(cx, |p, cx| p.zoom_step(true, cx)));
        cx.on_action(|_: &ZoomOut, cx| with_project(cx, |p, cx| p.zoom_step(false, cx)));
        cx.on_action(|_: &ActualSize, cx| with_project(cx, |p, cx| p.actual_size(cx)));
        cx.on_action(|_: &ZoomToFit, cx| with_project(cx, |p, cx| p.zoom_to_fit(cx)));
        cx.on_action(|_: &ToggleInspector, cx| with_project(cx, |p, cx| p.toggle_inspector(cx)));
        cx.on_action(|_: &ToggleTimeline, cx| with_project(cx, |p, cx| p.toggle_timeline(cx)));
        cx.on_action(|_: &TogglePlayback, cx| with_project(cx, |p, cx| p.toggle_playback(cx)));
        cx.on_action(|_: &ShowStyle, cx| with_project(cx, |p, cx| p.show_tab(0, cx)));
        cx.on_action(|_: &ShowMotion, cx| with_project(cx, |p, cx| p.show_tab(1, cx)));
        cx.on_action(|_: &ShowAssist, cx| with_project(cx, |p, cx| p.show_tab(2, cx)));
        cx.on_action(|_: &NextStation, cx| {
            with_project(cx, |p, cx| {
                let count = p.look.stations.len();
                if count > 0 {
                    p.go_to((p.station + 1) % count, cx);
                }
            })
        });
        extend_menu(
            MenuSection::View,
            [
                MenuCommand::new("Show Inspector", ToggleInspector).key("alt-cmd-i"),
                MenuCommand::new("Show Timeline", ToggleTimeline).key("alt-cmd-t"),
                MenuCommand::new("Style", ShowStyle).key("alt-cmd-1"),
                MenuCommand::new("Motion", ShowMotion).key("alt-cmd-2"),
                MenuCommand::new("Assist", ShowAssist).key("alt-cmd-3"),
                MenuCommand::separator(),
                MenuCommand::new("Pause", TogglePlayback).key("space"),
                MenuCommand::separator(),
                MenuCommand::new("Zoom In", ZoomIn).key("cmd-="),
                MenuCommand::new("Zoom Out", ZoomOut).key("cmd--"),
                MenuCommand::new("Actual Size", ActualSize).key("cmd-0"),
                MenuCommand::new("Zoom to Fit", ZoomToFit).key("alt-cmd-0"),
            ],
        );

        undo::install(cx.to_async());
        open_window(cx);

        cx.activate(true);
    });
}

/// The project window, as it opens at launch and after it's been closed.
fn open_window(cx: &mut App) {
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
                look: Rc::new(Look::default()),
                sidebar: None,
                toolbar_key: None,
                tab: 0,
                inspector: true,
                playing: true,
                cap: settings::frame_rate(),
                station: 0,
                station_row: false,
                transition: Default::default(),
                drivers: Vec::new(),
                calm: false,
                states: Vec::new(),
                name: "Untitled".into(),
                inspector_width: inspector::saved_width(),
                resizing: false,
                shelf: false,
                shelf_height: timeline::DEFAULT_HEIGHT,
                undo: None,
                sheet: None,
                clock: None,
                navigator: None,
            });
            PROJECT.with_borrow_mut(|p| *p = Some(project.downgrade()));
            project
        },
    )
    .unwrap();
}

fn ensure_window(cx: &mut App) {
    if cx.windows().is_empty() {
        open_window(cx);
    }
}

#[cfg(test)]
mod tests {
    use super::{Row, file_path};
    use std::path::PathBuf;

    #[test]
    fn file_urls_become_paths() {
        assert_eq!(file_path("file:///tmp/a.json"), Some(PathBuf::from("/tmp/a.json")));
        assert_eq!(file_path("file:///tmp/my%20look.json"), Some(PathBuf::from("/tmp/my look.json")));
        // Multibyte characters arrive as several escapes.
        assert_eq!(file_path("file:///tmp/caf%C3%A9.json"), Some(PathBuf::from("/tmp/café.json")));
        // A stray percent sign is kept as written.
        assert_eq!(file_path("file:///tmp/100%.json"), Some(PathBuf::from("/tmp/100%.json")));
        assert_eq!(file_path("file:///tmp/end%2"), Some(PathBuf::from("/tmp/end%2")));
        assert_eq!(file_path("https://example.com/a.json"), None);
    }

    #[test]
    fn sidebar_rows_round_trip() {
        for row in [Row::Canvas(7), Row::Station(7, 0), Row::Station(12, 3)] {
            let back = Row::parse(&row.id()).expect("parses");
            assert_eq!(back.id(), row.id());
        }
        assert!(Row::parse("canvases").is_none());
        assert!(Row::parse("board/x").is_none());
    }
}
