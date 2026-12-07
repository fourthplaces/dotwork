//! The project window: what it holds (`Project`), how its parts are wired to AppKit the first
//! time it draws, and how one frame of it is put together.
//!
//! `Project` is one struct, and its methods live with the part of the window they belong to:
//!
//! | File            | What it does to a `Project`                                   |
//! |-----------------|---------------------------------------------------------------|
//! | `canvases.rs`   | makes, copies, loads, deletes and selects canvases            |
//! | `edits.rs`      | changes a canvas's station and dials, and runs undo steps     |
//! | `sidebar.rs`    | the list of canvases and stations                             |
//! | `plane_view.rs` | draws the canvases; pans and zooms                            |
//! | `playbar.rs`    | the floating playback bar                                     |
//! | `toolbar.rs`    | the toolbar and the inspector's tabs                          |
//! | `inspector/`    | the Style, Motion and Assist columns                          |
//! | `timeline/`     | the timeline drawer                                           |

use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;

use gpui::{App, Bounds, Context, Render, WeakEntity, Window, WindowBounds, WindowHandle, WindowOptions, div, point, prelude::*, px, size};
use native_gpui::sidebar::NativeSidebar;
use native_gpui::surfaces::NativeSheet;
use native_gpui::{native_root, window_options};
use objc2_app_kit::NSWindow;
use objc2_foundation::NSString;

use crate::menus::{self, MenuState};
use crate::plane::{Board, View};
use crate::stage::Stage;
use crate::toolbar::Tab;
use crate::transition::Transition;
use crate::{anim, frame_clock, inspector, navigator, prefs, timeline, undo};

/// Where a new window opens, and how big, until someone moves it (AppKit remembers after that).
const WINDOW_ORIGIN: (f32, f32) = (120., 90.);
const WINDOW_SIZE: (f32, f32) = (1320., 820.);
/// The name AppKit saves the window's frame under.
const FRAME_NAME: &str = "Project";
/// What a project is called until documents exist.
const UNTITLED: &str = "Untitled";

pub struct Project {
    /// Every artboard on the plane, in the order they were added. Each holds its own state
    /// (look, station, dials, timeline); the inspector reads the selected one through `board()`.
    pub boards: Vec<Board>,
    pub selected: Option<usize>,
    /// Next canvas id and next "Canvas N" number. Ids never repeat, so a canvas keeps its
    /// own Metal view when others are deleted.
    pub next_id: u64,
    pub view: View,
    /// Keep refitting (as the window and sidebars settle) until someone pans or zooms.
    pub fit_mode: bool,
    /// Last laid-out plane: left edge in the window, and size.
    pub plane: (f32, (f32, f32)),
    pub sidebar: Option<NativeSidebar>,
    /// What the toolbar was last built for: the tab, and whether the inspector shows.
    pub toolbar_key: Option<(Tab, bool)>,
    pub tab: Tab,
    pub inspector: bool,
    pub playing: bool,
    /// The frame rate every canvas draws at, as an index into `playbar::CAPS`.
    pub cap: usize,
    /// Whether the sidebar highlights the station row rather than its canvas: true after a
    /// station row is picked, so the arrow keys walk the stations.
    pub station_row: bool,
    /// How a canvas moves to a new station. One setting for the project: every canvas uses it.
    pub transition: Transition,
    /// The inspector found a station change under way, so its numbers need another frame.
    pub following: bool,
    /// The project's name. No documents yet, so every project is Untitled.
    pub name: String,
    /// Inspector column width, and whether its edge is being dragged.
    pub inspector_width: f32,
    pub resizing: bool,
    /// Whether the timeline shelf shows, and how tall it is.
    pub shelf: bool,
    pub shelf_height: f32,
    /// The window's undo manager, once the window exists.
    pub undo: Option<undo::Undo>,
    /// The New Canvas sheet while it's up.
    pub sheet: Option<NativeSheet>,
    /// Steps the canvases once per screen refresh.
    clock: Option<frame_clock::Running>,
    /// The map of the plane at the foot of the sidebar.
    pub navigator: Option<navigator::Navigator>,
    /// Files sent to the app, opened on the next frame, once the window is set up.
    opening: Vec<PathBuf>,
}

thread_local! {
    /// The open project. AppKit's callbacks (menus, toolbar, undo) arrive with no window in
    /// hand, so they find it here.
    static PROJECT: RefCell<Option<WeakEntity<Project>>> = const { RefCell::new(None) };
}

/// Run `f` on the open project, if there is one.
pub fn with_project(cx: &mut App, f: impl FnOnce(&mut Project, &mut Context<Project>) + 'static) {
    if let Some(p) = PROJECT.with_borrow(|p| p.clone()) {
        p.update(cx, f).ok();
    }
}

/// Like `with_project`, for work that needs the window too, such as presenting a sheet.
pub fn with_project_in(window: &mut Window, cx: &mut App, f: impl FnOnce(&mut Project, &mut Window, &mut Context<Project>)) {
    if let Some(p) = PROJECT.with_borrow(|p| p.clone()) {
        p.update(cx, |p, cx| f(p, window, cx)).ok();
    }
}

impl Project {
    fn new() -> Self {
        Self {
            boards: Vec::new(),
            selected: None,
            next_id: 0,
            view: View { origin: (0., 0.), zoom: 1. },
            fit_mode: true,
            plane: (0., (0., 0.)),
            sidebar: None,
            toolbar_key: None,
            tab: Tab::Style,
            inspector: true,
            playing: true,
            cap: prefs::frame_rate(),
            station_row: false,
            transition: Transition::default(),
            following: false,
            name: UNTITLED.into(),
            inspector_width: prefs::inspector_width(),
            resizing: false,
            shelf: false,
            shelf_height: timeline::DEFAULT_HEIGHT,
            undo: None,
            sheet: None,
            clock: None,
            navigator: None,
            opening: Vec::new(),
        }
    }

    /// The selected canvas.
    pub fn board(&self) -> Option<&Board> {
        self.selected.map(|i| &self.boards[i])
    }

    /// What the selected canvas draws with, when it runs a project.
    pub fn stage(&self) -> Option<Rc<RefCell<Stage>>> {
        self.board().and_then(|b| b.stage.clone())
    }

    /// Where the canvas with id `board` is in `boards` now. Ids are stable; indexes shift.
    pub fn index_of(&self, board: u64) -> Option<usize> {
        self.boards.iter().position(|b| b.id == board)
    }

    /// Record `op` as the way back from a change named `name`.
    pub fn record(&mut self, name: &str, op: undo::Op) {
        if let Some(u) = &mut self.undo {
            u.record(name, op);
        }
    }

    /// Wire the window's native parts, the first time it draws: the sidebar, undo, the frame
    /// the window remembers, the canvases' clock and the navigator.
    fn install(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let sidebar = self.install_sidebar(window, cx);
        if let Some(ns_window) = sidebar.window_frame_window() {
            if let Some(manager) = ns_window.undoManager() {
                self.undo = Some(undo::Undo::new(manager, window.window_handle()));
            }
            remember_frame(&ns_window, window, cx);
            self.start_clock(&ns_window, window, cx);
            self.install_navigator(&ns_window, window, cx);
        }
        self.sidebar = Some(sidebar);
        self.sync_sidebar();
        // The selection's accent follows whether the window is in front.
        cx.observe_window_activation(window, |_, _, cx| cx.notify()).detach();
        window.set_window_title(&self.name);
    }

    /// Step the canvases once per screen refresh.
    fn start_clock(&mut self, ns_window: &NSWindow, window: &mut Window, cx: &mut Context<Self>) {
        let Some(view) = ns_window.contentView() else { return };
        // AppKit can fire the link mid-update, while a sheet slides in from inside one, so a
        // busy app skips the frame (`update_window` tries the borrow) instead of panicking.
        let app = cx.to_async();
        let handle = window.window_handle();
        self.clock = Some(frame_clock::start(&view, move || {
            app.clone().update_window(handle, |_, _, cx| on_frame(cx)).ok();
        }));
    }

    fn install_navigator(&mut self, ns_window: &NSWindow, window: &mut Window, cx: &mut Context<Self>) {
        // Off gpui's update like the clock: AppKit sends the map's events from its own loop.
        let this = cx.entity().downgrade();
        let app = cx.to_async();
        let handle = window.window_handle();
        self.navigator = navigator::Navigator::install(ns_window, move |m| {
            let this = this.clone();
            app.clone().update_window(handle, move |_, _, cx| this.update(cx, |p, cx| p.navigate(m, cx)).ok()).ok();
        });
    }
}

/// Have AppKit keep the window's size and place between launches.
fn remember_frame(ns_window: &objc2::rc::Retained<NSWindow>, window: &mut Window, cx: &mut Context<Project>) {
    // A closed window keeps its frame name, and a window opened after it couldn't take it.
    let closing = ns_window.clone();
    window.on_window_should_close(cx, move |_, _| {
        closing.setFrameAutosaveName(&NSString::from_str(""));
        true
    });
    // Off this update, so the resize it makes can reach gpui.
    let ns_window = ns_window.clone();
    cx.spawn(async move |_, _| {
        let name = NSString::from_str(FRAME_NAME);
        ns_window.setFrameUsingName(&name);
        ns_window.setFrameAutosaveName(&name);
    })
    .detach();
}

/// Each screen refresh: run what had to wait for the app to be free (undo steps, files sent to
/// the app), then step every canvas.
fn on_frame(cx: &mut App) {
    let Some(project) = PROJECT.with_borrow(|p| p.clone()).and_then(|p| p.upgrade()) else { return };
    undo::replay(cx);
    if !project.read(cx).opening.is_empty() {
        project.update(cx, |p, cx| {
            for path in std::mem::take(&mut p.opening) {
                p.open_path(&path, cx);
            }
        });
    }
    for stage in project.read(cx).boards.iter().filter_map(|b| b.stage.as_ref()) {
        stage.borrow_mut().tick();
    }
}

impl Render for Project {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.sidebar.is_none() {
            self.install(window, cx);
        }
        self.sync_toolbar(window, cx);
        // AppKit asks what's enabled outside gpui's update, so it reads this copy.
        menus::set_state(MenuState {
            inspector: self.inspector,
            timeline: self.shelf,
            selection: self.selected.is_some(),
            playing: self.playing,
            canvases: !self.boards.is_empty(),
            front: window.is_window_active(),
        });
        // This window's own sidebar: the global holds whichever sidebar laid out last, Settings' included.
        let metrics = self.sidebar.as_ref().map(|s| s.metrics()).unwrap_or_default();
        let (left, right, top) = (metrics.left, px(self.inspector_px()), metrics.top);

        self.tick_timeline(window);
        let inspector = self.inspector_element(top, cx);
        // The plane before the playback bar: fitting sets the zoom the bar shows.
        let plane = self.plane_element(window, left, right, top, cx);
        let shelf = self.timeline_element(left, right, window, cx);
        let playbar = self.playbar_element(left, right, cx);

        // Something still moving draws again next frame: a control springing or fading, or
        // the inspector's numbers during a station change.
        if anim::take_moving() | std::mem::take(&mut self.following) {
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

/// Open the project window, as at launch and after it's been closed.
pub fn open_window(cx: &mut App) {
    let bounds = Bounds { origin: point(px(WINDOW_ORIGIN.0), px(WINDOW_ORIGIN.1)), size: size(px(WINDOW_SIZE.0), px(WINDOW_SIZE.1)) };
    let options = WindowOptions { window_bounds: Some(WindowBounds::Windowed(bounds)), ..window_options() };
    let opened = cx.open_window(options, |_, cx| {
        let project = cx.new(|cx| {
            // With the window gone, the menus go back to having nothing to act on.
            cx.on_release(|_, _| menus::set_state(MenuState::default())).detach();
            Project::new()
        });
        PROJECT.with_borrow_mut(|p| *p = Some(project.downgrade()));
        project
    });
    if let Err(e) = opened {
        eprintln!("window: {e}");
    }
}

/// The project window, if one is open. Settings is a window too, so "any window" isn't the test.
pub fn project_window(cx: &App) -> Option<WindowHandle<Project>> {
    cx.windows().into_iter().find_map(|w| w.downcast::<Project>())
}

pub fn ensure_project_window(cx: &mut App) {
    if project_window(cx).is_none() {
        open_window(cx);
    }
}

/// Open project files, bringing the project window forward (or back, if it was closed).
pub fn open_files(cx: &mut App, paths: Vec<PathBuf>) {
    ensure_project_window(cx);
    if let Some(window) = project_window(cx) {
        window.update(cx, |_, window, _| window.activate_window()).ok();
    }
    with_project(cx, move |p, cx| {
        p.opening.extend(paths);
        cx.notify();
    });
}
