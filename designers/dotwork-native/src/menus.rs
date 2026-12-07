//! The menu bar and the keyboard: every command, its shortcut, where it sits in the menus, when
//! it's dimmed, and what it does.
//!
//! Each command is a GPUI action. `bind_keys` gives it a shortcut, `build_menus` gives it a
//! menu item (showing the same shortcut), `validate` says when it's enabled and what it's
//! called right now, and `handle` says what it does.

use std::cell::Cell;
use std::path::PathBuf;

use gpui::{Action, App, KeyBinding, actions};
use native_gpui::{MenuCommand, MenuSection, add_menu, extend_menu};

use crate::project::{ensure_project_window, open_files, open_window, project_window, with_project, with_project_in};
use crate::toolbar::Tab;
use crate::{inspector, recent, settings};

actions!(
    dotwork,
    [
        ToggleInspector, ToggleTimeline, TogglePlayback, ShowStyle, ShowMotion, ShowAssist, NextStation, ZoomIn, ZoomOut, ActualSize,
        ZoomToFit, NewCanvas, Open, ClearRecent, DuplicateCanvas, DeleteCanvas, LoadProject, AddComment,
        ExploreVariations, ExportMovie, ExportGif, ExportImage, ExportWebPage, ExportBundle, ShowSettings
    ]
);

/// Opens a project from File ▸ Open Recent.
#[derive(Clone, PartialEq, Action)]
#[action(namespace = dotwork, no_json, no_register)]
struct OpenRecent {
    path: PathBuf,
}

/// Each command's shortcut, written once: the key binding and the menu item both read it.
mod key {
    pub const SETTINGS: &str = "cmd-,";
    pub const OPEN: &str = "cmd-o";
    pub const NEW_CANVAS: &str = "cmd-n";
    pub const DUPLICATE: &str = "cmd-d";
    pub const DELETE: &str = "backspace";
    pub const NEXT_STATION: &str = "cmd-]";
    pub const INSPECTOR: &str = "alt-cmd-i";
    pub const TIMELINE: &str = "alt-cmd-t";
    pub const STYLE: &str = "alt-cmd-1";
    pub const MOTION: &str = "alt-cmd-2";
    pub const ASSIST: &str = "alt-cmd-3";
    pub const PLAYBACK: &str = "space";
    pub const ZOOM_IN: &str = "cmd-=";
    pub const ZOOM_OUT: &str = "cmd--";
    pub const ACTUAL_SIZE: &str = "cmd-0";
    pub const ZOOM_TO_FIT: &str = "alt-cmd-0";
}

/// What menu validation needs to know about the project window. AppKit asks outside gpui's
/// update, so the window copies this here each time it draws.
#[derive(Clone, Copy, Default)]
pub struct MenuState {
    pub inspector: bool,
    pub timeline: bool,
    pub selection: bool,
    pub playing: bool,
    /// Whether there's anything on the plane to play or zoom.
    pub canvases: bool,
    /// Whether the project window is the one in front. Keys with no modifier (Space, Delete)
    /// only act on it then, never from behind Settings.
    pub front: bool,
}

thread_local! {
    static STATE: Cell<MenuState> = Cell::new(MenuState::default());
}

pub fn set_state(state: MenuState) {
    STATE.set(state);
}

pub fn install(cx: &mut App) {
    bind_keys(cx);
    build_menus();
    validate();
    handle(cx);
}

fn bind_keys(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new(key::SETTINGS, ShowSettings, None),
        KeyBinding::new(key::OPEN, Open, None),
        KeyBinding::new(key::NEW_CANVAS, NewCanvas, None),
        KeyBinding::new(key::DUPLICATE, DuplicateCanvas, None),
        KeyBinding::new(key::DELETE, DeleteCanvas, None),
        KeyBinding::new(key::NEXT_STATION, NextStation, None),
        KeyBinding::new(key::INSPECTOR, ToggleInspector, None),
        KeyBinding::new(key::TIMELINE, ToggleTimeline, None),
        KeyBinding::new(key::STYLE, ShowStyle, None),
        KeyBinding::new(key::MOTION, ShowMotion, None),
        KeyBinding::new(key::ASSIST, ShowAssist, None),
        KeyBinding::new(key::PLAYBACK, TogglePlayback, None),
        KeyBinding::new(key::ZOOM_IN, ZoomIn, None),
        KeyBinding::new(key::ZOOM_OUT, ZoomOut, None),
        KeyBinding::new(key::ACTUAL_SIZE, ActualSize, None),
        KeyBinding::new(key::ZOOM_TO_FIT, ZoomToFit, None),
    ]);
}

fn build_menus() {
    extend_menu(MenuSection::App, [MenuCommand::new("Settings…", ShowSettings).key(key::SETTINGS)]);
    extend_menu(
        MenuSection::File,
        [
            MenuCommand::new("Open…", Open).key(key::OPEN),
            MenuCommand::submenu("Open Recent", []).filled(recent_rows),
            MenuCommand::separator(),
            // Nothing exports yet, so these are dimmed (see `validate`).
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
    add_menu(
        "Canvas",
        [
            MenuCommand::new("New Canvas…", NewCanvas).key(key::NEW_CANVAS),
            MenuCommand::separator(),
            MenuCommand::new("Duplicate", DuplicateCanvas).key(key::DUPLICATE),
            MenuCommand::new("Delete", DeleteCanvas).key(key::DELETE),
            MenuCommand::separator(),
            MenuCommand::new("Load Project…", LoadProject),
            MenuCommand::separator(),
            MenuCommand::new("Next Station", NextStation).key(key::NEXT_STATION),
            MenuCommand::separator(),
            MenuCommand::new("Add Comment", AddComment),
            MenuCommand::new("Explore Variations…", ExploreVariations),
        ],
    );
    extend_menu(
        MenuSection::View,
        [
            // These two and Pause are renamed as their state flips (see `validate`).
            MenuCommand::new("Show Inspector", ToggleInspector).key(key::INSPECTOR),
            MenuCommand::new("Show Timeline", ToggleTimeline).key(key::TIMELINE),
            MenuCommand::new(Tab::Style.title(), ShowStyle).key(key::STYLE),
            MenuCommand::new(Tab::Motion.title(), ShowMotion).key(key::MOTION),
            MenuCommand::new(Tab::Assist.title(), ShowAssist).key(key::ASSIST),
            MenuCommand::separator(),
            MenuCommand::new("Pause", TogglePlayback).key(key::PLAYBACK),
            MenuCommand::separator(),
            MenuCommand::new("Zoom In", ZoomIn).key(key::ZOOM_IN),
            MenuCommand::new("Zoom Out", ZoomOut).key(key::ZOOM_OUT),
            MenuCommand::new("Actual Size", ActualSize).key(key::ACTUAL_SIZE),
            MenuCommand::new("Zoom to Fit", ZoomToFit).key(key::ZOOM_TO_FIT),
        ],
    );
    // No help pages yet, so no Help item that would open an error.
    native_gpui::set_menu("Help", []);
}

/// File ▸ Open Recent, filled each time it opens.
fn recent_rows() -> Vec<MenuCommand> {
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
}

fn is<A: Action>(action: &dyn Action) -> bool {
    action.as_any().downcast_ref::<A>().is_some()
}

/// When each command is enabled, and what the ones that flip are called now.
fn validate() {
    native_gpui::on_menu_enabled(|a| {
        let m = STATE.get();
        if is::<ClearRecent>(a) {
            return !recent::list().is_empty();
        }
        // Delete and Space have no modifier, so they only act on a project window in front,
        // and never while someone is typing in a field.
        if is::<DeleteCanvas>(a) {
            return m.selection && m.front && !inspector::is_typing();
        }
        if is::<TogglePlayback>(a) {
            return m.canvases && m.front && !inspector::is_typing();
        }
        if is::<DuplicateCanvas>(a) || is::<ToggleTimeline>(a) || is::<NextStation>(a) || is::<LoadProject>(a) {
            return m.selection;
        }
        if is::<ZoomIn>(a) || is::<ZoomOut>(a) || is::<ActualSize>(a) || is::<ZoomToFit>(a) {
            return m.canvases;
        }
        // Not built yet.
        !(is::<AddComment>(a)
            || is::<ExploreVariations>(a)
            || is::<ExportMovie>(a)
            || is::<ExportGif>(a)
            || is::<ExportImage>(a)
            || is::<ExportWebPage>(a)
            || is::<ExportBundle>(a))
    });
    native_gpui::on_menu_title(|a| {
        let m = STATE.get();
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
}

/// What each command does.
fn handle(cx: &mut App) {
    cx.on_action(|_: &ShowSettings, cx| settings::open(cx));

    cx.on_action(|_: &Open, cx| {
        ensure_project_window(cx);
        with_project(cx, |p, cx| p.open_dialog(cx))
    });
    cx.on_action(|a: &OpenRecent, cx| open_files(cx, vec![a.path.clone()]));
    cx.on_action(|_: &ClearRecent, _| recent::clear());

    cx.on_action(|_: &NewCanvas, cx| {
        // The sheet goes on the project window, even when Settings is in front. With no
        // project window, a new one is the place to make a canvas.
        match project_window(cx) {
            Some(window) => {
                window.update(cx, |_, window, cx| with_project_in(window, cx, |p, window, cx| p.new_canvas_sheet(window, cx))).ok();
            }
            None => open_window(cx),
        }
    });
    cx.on_action(|_: &DuplicateCanvas, cx| with_project(cx, |p, cx| p.duplicate_canvas(cx)));
    cx.on_action(|_: &DeleteCanvas, cx| {
        if STATE.get().front {
            with_project(cx, |p, cx| p.delete_canvas(cx))
        }
    });
    cx.on_action(|_: &LoadProject, cx| {
        with_project(cx, |p, cx| {
            if let Some(board) = p.board().map(|b| b.id) {
                p.choose_project(board, cx);
            }
        })
    });
    cx.on_action(|_: &NextStation, cx| {
        with_project(cx, |p, cx| {
            let Some(board) = p.board() else { return };
            let count = board.look.stations.len();
            if count > 0 {
                p.go_to((board.station + 1) % count, cx);
            }
        })
    });

    cx.on_action(|_: &ToggleInspector, cx| with_project(cx, |p, cx| p.toggle_inspector(cx)));
    cx.on_action(|_: &ToggleTimeline, cx| with_project(cx, |p, cx| p.toggle_timeline(cx)));
    cx.on_action(|_: &ShowStyle, cx| with_project(cx, |p, cx| p.show_tab(Tab::Style, cx)));
    cx.on_action(|_: &ShowMotion, cx| with_project(cx, |p, cx| p.show_tab(Tab::Motion, cx)));
    cx.on_action(|_: &ShowAssist, cx| with_project(cx, |p, cx| p.show_tab(Tab::Assist, cx)));
    cx.on_action(|_: &TogglePlayback, cx| {
        if STATE.get().front {
            with_project(cx, |p, cx| p.toggle_playback(cx))
        }
    });
    cx.on_action(|_: &ZoomIn, cx| with_project(cx, |p, cx| p.zoom_step(true, cx)));
    cx.on_action(|_: &ZoomOut, cx| with_project(cx, |p, cx| p.zoom_step(false, cx)));
    cx.on_action(|_: &ActualSize, cx| with_project(cx, |p, cx| p.actual_size(cx)));
    cx.on_action(|_: &ZoomToFit, cx| with_project(cx, |p, cx| p.zoom_to_fit(cx)));
}
