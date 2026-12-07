//! Dotwork, as if Apple designed it (docs/native-redesign.md): a project window with a native
//! toolbar, a sidebar of canvases and their stations, a plane of live canvases, a tabbed
//! inspector (Style, Motion, Assist), a timeline drawer and a glass playback bar. Each canvas
//! is a Dotwork look, run by the engine (`dotwork-player-ffi`) and drawn natively.
//!
//! How the pieces sit (README.md has the full map):
//!
//! - The window: `project` holds its state; `menus`, `toolbar`, `sidebar`, `plane_view`,
//!   `playbar`, `inspector`, `timeline`, `navigator`, `new_canvas` and `settings` are its parts.
//! - What it edits: `plane` (canvases on the plane), `model` (a look, read from its bundle),
//!   `canvases` and `edits` (changes), `undo`, `assist`, `transition`.
//! - Drawing a look: `stage` (engine and wgpu), `canvas` (the Metal view), `frame_clock`.
//! - Controls: `scrub` and `field` (in `inspector`), `pad`, `color_picker`, `curve_graph`, `anim`.
//! - The system: `files` (opened from Finder), `recent`, `prefs`.

mod anim;
mod assist;
mod canvas;
mod canvases;
mod color_picker;
mod curve_graph;
mod edits;
mod files;
mod frame_clock;
mod inspector;
mod menus;
mod model;
mod navigator;
mod new_canvas;
mod pad;
mod plane;
mod plane_view;
mod playbar;
mod prefs;
mod project;
mod recent;
mod settings;
mod sidebar;
mod stage;
mod text;
mod timeline;
mod toolbar;
mod transition;
mod undo;

fn main() {
    let app = gpui_platform::application();
    // Files from Finder, the Dock or `open -a` wait in an inbox until GPUI can take them.
    app.on_open_urls(|urls| files::receive(&urls));
    // Clicking the Dock icon with every window closed brings the project window back.
    app.on_reopen(project::open_window);
    app.run(|cx| {
        native_gpui::tokens::init(cx);
        native_gpui::install_menus(cx);
        menus::install(cx);
        undo::install(cx.to_async());
        files::watch(cx, project::open_files);
        project::open_window(cx);
        cx.activate(true);
    });
}
