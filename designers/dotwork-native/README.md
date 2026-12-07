# Dotwork Native

A spike: Dotwork's designer as a native Mac app. The design it follows is in
[`docs/native-redesign.md`](../../docs/native-redesign.md).

It is three things put together:

- **The chrome** is [NativeGPUI](https://github.com/Cafekery/NativeGPUI): GPUI for layout and
  drawing, with real AppKit controls (toolbar, sidebar, menus, buttons, sheets).
- **The canvas** is a Metal view under GPUI's, drawn by wgpu.
- **The engine** is `libs/rust/dotwork-player-ffi`, unchanged. This crate only calls it.

## Build, test, run

Needs macOS 26 and a current stable Rust (the crate is edition 2024).

```bash
make test     # cargo test
make build    # release build, wrapped in target/Dotwork Native.app
make run      # build, then open the app
make sample   # build, then open the app with the Currents look on a canvas
```

The app starts empty. `make sample` is the fast way to see a look running: it opens
`assets/currents.bundle.json` the same way Finder would. Run it twice for two canvases.

The first build fetches and compiles GPUI, which takes a while.

A bare `cargo run` works but the window never becomes the key window, so the native controls
don't take focus. That's why `make build` wraps the binary in an app (`scripts/bundle.sh`).

Errors print to stderr. To keep them: `open --stderr /tmp/dotwork-native.log "target/Dotwork Native.app"`.

## What works, and what doesn't yet

| Works | Not yet |
|---|---|
| Canvases on one plane: add, duplicate, rename, delete, pan, zoom, a navigator map | Saving. Nothing is written to disk but preferences and the recent list |
| Loading a compiled look (`.bundle.json`) onto a canvas | Looks with more than one pass, or with texture inputs. They're refused with a message |
| Stations, with the engine's own transitions | Triggers, comments, layers, the gallery |
| Dials: numbers, colors, seeds, two-number pads | Image dials |
| States, inputs and cues a look declares | Reaching Claude. The Assist tab is built, but nothing fills it |
| A timeline of clips that animate dials | Saving a timeline, or undoing a change to one |
| Undo and Redo for canvases, stations and dials | VoiceOver. GPUI doesn't expose its views to it |

## The pins

`Cargo.toml` pins three things that have to move together:

- `gpui` and `gpui_platform` at one zed commit.
- `native-gpui` at one NativeGPUI commit, which was written against that zed commit.
- A `[patch]` that swaps zed's `gpui_macos` for NativeGPUI's copy. That copy is zed's at the
  same commit plus the patches that let AppKit views sit inside a GPUI window.

To move to a newer GPUI: pick the NativeGPUI commit first, read which zed commit it builds
against, and set all three to match. Mixing commits fails to compile, or worse, builds two
copies of GPUI that don't share types.

This crate is its own Cargo workspace so that GPUI's dependency tree stays out of `libs/rust`.

## Where things are

Everything is in `src/`. The window's state is one struct, `Project` (`project.rs`). Its methods
live in the file for the part of the window they belong to.

**The window**

| File | What's in it |
|---|---|
| `main.rs` | starts the app: window, menus, undo, files from Finder |
| `project.rs` | `Project`: what the window holds, and how one frame is put together |
| `menus.rs` | the menu bar, every shortcut, and what each command does |
| `toolbar.rs` | the toolbar and the inspector's three tabs |
| `sidebar.rs` | the list of canvases and their stations |
| `navigator.rs` | the map of the plane at the foot of the sidebar |
| `plane_view.rs` | draws the canvases; pans and zooms |
| `playbar.rs` | the floating playback bar |
| `inspector/` | the Style, Motion and Assist tabs (its `mod.rs` maps the folder) |
| `timeline/` | the timeline drawer and its clips (its `mod.rs` maps the folder) |
| `new_canvas.rs` | the New Canvas sheet |
| `settings.rs` | the Settings window |

**What it edits**

| File | What's in it |
|---|---|
| `model.rs` | a look as the app sees it, read from its bundle: stations, dials, groups; how numbers are shown and read |
| `plane.rs` | a canvas on the plane (`Board`), and the view onto the plane |
| `canvases.rs` | makes, copies, loads, deletes and selects canvases |
| `edits.rs` | changes to what a canvas shows: station, dials, states, inputs |
| `undo.rs` | undo through the window's `NSUndoManager` |
| `transition.rs` | how a change moves: an easing curve or a spring, using the engine's curves |
| `assist.rs` | the Assist tab's thread and staged looks |

**Drawing a look**

| File | What's in it |
|---|---|
| `stage.rs` | runs the engine's `Player` and draws its passes with wgpu |
| `canvas.rs` | the Metal view a stage draws into, placed under GPUI |
| `frame_clock.rs` | a display link, so canvases step once per screen refresh |

**Controls**

| File | What's in it |
|---|---|
| `inspector/scrub.rs` | a number field that's also a slider |
| `inspector/field.rs` | typing into a value |
| `pad.rs` | two dials as one draggable point |
| `color_picker.rs` | a color dial's picker, in OKLCH |
| `curve_graph.rs` | the transition's graph, with draggable handles |
| `anim.rs` | small springs and eases for the controls themselves |
| `text.rs` | the text sizes |

**The system**

| File | What's in it |
|---|---|
| `files.rs` | files opened from Finder or `open` |
| `recent.rs` | File > Open Recent |
| `prefs.rs` | every preference key, with typed getters and setters |

## Things that will bite

- **One `Project` update at a time.** Calling `with_project` from inside a `Project` method
  panics (GPUI leases an entity to one caller). Use `cx.defer` to run after the current update.
- **AppKit calls back at any time.** The display link, the navigator's view and the undo manager
  can fire while GPUI is busy. They go through `update_window`, which declines when the app is
  already borrowed; undo steps that couldn't run wait in `undo::WAITING` for the next frame.
- **AppKit views draw over GPUI.** A native label, button or glass panel always sits above
  anything GPUI paints. Anything that can overlap (the timeline, a clip's editor) is painted by
  GPUI and has no native views under it.
- **GPUI clips to rectangles.** Rounded fills draw their own corners.
