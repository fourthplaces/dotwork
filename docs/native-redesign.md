# Dotwork, as if Apple designed it

Status: draft, 2026-12-07, on branch `spike/native-gpui`. Built partly in `designers/dotwork-native`; its README says how to build it and where the code is.

Timmy's direction: "take the UI craig has, imagine it as if designed by Apple, read all my skills that might be related."

Reading: keep Craig's feature set and drop his layout. Design it the way Apple's own pro apps work (Keynote, Motion, Final Cut Pro, Freeform), using the HIG and Timmy's skills: `native-app-design`, `apple-hig`, `macos-defaults` (+ visual language), `macos-liquid-glass`, `spatial-interfaces`, `interface-integrity`, `transitional-interfaces`, `apple-native-motion`, `apple-ui-copy`, `clean-copy`. The web-only `better-*` skills were skipped.

The inventory of Craig's UI this maps from: about 60 surfaces across a tab bar, gallery, two sidebars, a bottom toolbar, a right panel with Design and Chat, presence bar, Preview HUD, board screen, drawers and modals.

## Principles taken from the skills

1. **Native containers first.** Sidebar, toolbar, inspector, sheets, popovers, menus. Custom UI only where Dotwork is unique: the canvas. (`native-app-design`)
2. **Menus are the command architecture.** Every toolbar button also lives in a menu. The toolbar is a short list of frequent actions. (`macos-defaults`)
3. **The art is the hero.** The canvas runs edge to edge, under the floating sidebar and toolbar. Chrome stays monochrome so the art carries the color. (HIG: sidebars, toolbars, Liquid Glass color)
4. **Few navigation dimensions.** One window per document (system tabs), a sidebar with two levels at most, one inspector with tabs. No drawers, no second tab bar. (`spatial-interfaces`) One drawer came back on 2026-12-07, at Timmy's direction: the timeline (see "Built in this pass").
5. **Recoverable, not confirmed.** Autosave and Versions in place of manual checkpoints. Recently Deleted in place of Delete Permanently. Undo for everything. (`interface-integrity`, HIG: undo)
6. **Say less.** Symbols with tooltips, title-case buttons and menus, no captions that restate a label. (`apple-ui-copy`, `clean-copy`)
7. **Motion is rare and small on the Mac.** Springs only for state changes people cause; nothing animates on keyboard-driven actions. (`apple-native-motion`)

## Object model

A **project** holds **canvases**, laid out as artboards on one infinite plane (Craig's Studio already works this way: pins anchor to world x/y through pan and zoom, `libs/studio/src/session/roomAnchors.ts`). A canvas has **stations** (the resting states, Craig's scenes and variants) and **layers** (looks, media, type, finishing passes). Each layer has **dials**. **Triggers** (tap, scroll, beat) move between stations along **transitions**. **Comments** pin to the canvas. The **assistant** proposes changes to any of these.

Every feature below attaches to one of those objects.

## The windows

### 1. Gallery (like Keynote's document browser)

| Craig's | Apple-style |
|---|---|
| Home tab inside the tab bar | Its own window: the app's document browser, opened with ⌘1 or at launch |
| Filters: All, Recents, Local Folder, Archive | Sidebar: Recents, Projects, Shared, Recently Deleted |
| Delete Permanently, Empty Archive (no confirmation) | Move to Recently Deleted (undoable), emptied after 30 days or with a confirmed Empty |
| "New Project" makes "Untitled N" | **New** opens a look chooser sheet (like Keynote's theme chooser): starter looks + "From Media…" |
| "Local Engine" status in the sidebar | Settings → Engine, and a status item only when something's wrong |

### 2. Project window

```
┌─ toolbar (Liquid Glass) ────────────────────────────────────────────────────┐
│ ◧                             ＋ 💬 🎲 ⇪          [Style|Motion|Assist]   │
├─ sidebar (floating glass) ─┬─ canvas (edge to edge, under the glass) ─┬─ inspector ─┤
│ Untitled                   │                                          │  tabbed     │
│ ▾ ▭ Canvas 1               │                                          │  sections   │
│     ≈ Classic              │              live art                    │  with       │
│     ◊ Cyan Wake            │                                          │  native     │
│     ☼ Amber Dusk           │                                          │  controls   │
│                            │   ┌ glass playback bar ────────────┐     │             │
│                            │   │ ⏯  −  100%  +  Live ▾          │     │             │
└────────────────────────────┴──────────────────────────────────────────┴─────────────┘
```

**Toolbar** (leading → trailing): sidebar toggle · Add (opens the New Canvas sheet) · Comment · Explore · Share · inspector tabs. Search isn't needed at this scale. Play lives only in the playback bar (and Space, and the View menu).

Decision, 2026-12-06. Timmy, on the review's "no title in the window": "Thats what the left sidebar is for?" Reading: the project name heads the sidebar, so the toolbar carries no title.

**Sidebar:** one group, titled with the project name, and one row per canvas (its symbol shows its frame shape) with its stations under it. A station's mark works like a radio button: a filled accent circle for the station the canvas rests on, empty circles for the rest. Clicking a station picks its canvas and moves to it; the highlight stays on that row, so the arrow keys walk the stations. The selected canvas opens to show its stations; others stay as left. Right-click a canvas for Duplicate, Load Project… and Delete.

Decision, 2026-12-07. Stations had moved to the inspector after Timmy showed LayerThing's inspector ("sidebars are still worse than layerthing. look at theirs"), read then as "make the canvas list flat like LayerThing's". Timmy: "Why do we even represent stations in the right sidebar. They feel like children of the canvas and could be indented in the left bar, no?", then "Move it back". Layers come back as children once a canvas has more than one; how they sit beside stations is open. Components move to a Library popover from Add, like Keynote's shape picker.

**Inspector:** three tabs, chosen from the toolbar the way Keynote does Format / Animate / Document.
- **Style:** dials grouped by the bundle's own groups (stations are picked in the sidebar). Reset and Lock live in each dial's context menu, not as inline icons.
- **Motion:** transition (Smooth / Snappy / Bouncy and a duration), a section per state layer the look has (Currents: Water, Calm / Stirred), triggers for its cues and drivers, and Reduce Motion under Accessibility.
- **Assist:** the AI chat, scoped to the selection, with suggestions in the empty state.

**Plane:** an endless field like Freeform's. Each canvas is an artboard running live, titled above its frame; click one to select it, and the inspector edits it. Two-finger scroll pans, pinch zooms around the pointer, ⌘-scroll zooms with a mouse. View → Zoom In (⌘=), Zoom Out (⌘−), Actual Size (⌘0), Zoom to Fit (⌥⌘0). The window fits all canvases until you pan or zoom. Off-screen canvases pause.

Decision, 2026-12-06. Timmy: "the canvas is meant to be on an infinite x-y plane, I thought?" Reading: one artboard per canvas, and stations stay states you switch between (his game-engine model), not side-by-side artboards.

A floating glass playback bar sits at the bottom like QuickTime: play/pause, zoom out, zoom %, zoom in, frame rate (Live, 24, 12). Craig's fps and dot-count telemetry go to View → Show Frame Rate.

### Where each of Craig's features goes

| Craig's surface | Apple-style home | Why |
|---|---|---|
| Custom tab bar | System window tabs (Window → Merge All Windows) | Native, free, restorable |
| Design / Preview segmented control | **Play** button (⌥⌘P), like Keynote. Esc to stop | Preview is a mode you enter and leave, not a peer view |
| Engine dropdown in the sidebar | Canvas → Engine submenu | Rare, so it doesn't earn sidebar space |
| Layers / Components tabs | Layers in the sidebar; Components in the Add → Library popover | No tabs inside the sidebar |
| + menu (New Component, Add Slot, Add Element, Add Canvas) | Add toolbar menu + Insert menu | Same commands, one home each |
| Layer row icons (preview, eye, delete, slot) | Context menu + Arrange menu + keys | Rows stay calm; actions stay findable in menus |
| Variants list + Roll / Sweep / Morph | Stations in the sidebar; **Explore** popover for Roll / Sweep / Morph | Stations are places; exploring is a tool |
| Inspector provenance chips and lock icons | Dial context menu: Reset to Default, Lock During Roll | Less chrome per row |
| Triggers & Playback footer | Inspector → Motion | Groups motion with transitions |
| Motion Feel Presets | Inspector → Motion → Preset pop-up | Same |
| Output row (Cutout, PNG, .rlbundle, Embed) + Export popover | File → Export To ▸ Movie…, Animated GIF…, Images…, Web Page…, Dotwork Bundle… and the Share button | One export path, Keynote's |
| Bottom toolbar undo / redo / history | Edit menu; history becomes File → Revert To → Browse All Versions | Versions is Apple's checkpoint history |
| Zoom − % + | View menu, pinch, and the % in the playback bar | Pinch is native on a trackpad |
| Comment pin tool (C) | Comment toolbar button + Insert → Comment (C) | Same as Pages / Freeform |
| Presence bar avatars + Follow | Share button becomes the collaboration button; follow from its popover | Apple's collaboration pattern |
| AI Variations tray + "Try a look live" | Explore popover: proposals as tiles, **Keep** / **Discard** | One place to accept or reject |
| Chat tab | Inspector → Assist | Scoped to the selection, beside the art |
| Diagnostics badge "0 issues" | A warning toolbar item, only when there are issues | Don't show what's fine |
| Paperclip text editor (hidden drawer) | Developer → Show Source (hidden until enabled in Settings) | Pro feature, out of the way |
| Pipeline strip, Doodle, Multiplane Layers drawer | Steps of the From Media… sheet; Doodle as Insert → Sketch | Drawers removed |
| Keyboard Shortcuts modal | Help menu + the shortcuts in every menu | The menu bar *is* the shortcut list |
| Close dirty tab without asking; delete without asking | Autosave; Recently Deleted; undo | Recoverable instead of confirmed |

## Built in this pass

In `designers/dotwork-native`, around the live canvas:

- Unified toolbar with the items above
- Floating sidebar: Canvases, each with its stations
- Navigator at the foot of the sidebar, picked from three mocks (navigator, add by shape, recent looks). Timmy: "A". A map of the whole plane: each canvas in its frame shape, the selected one ringed in the accent, and a box for what's on screen. Drag the box to pan, click to jump there, pinch on the map to zoom. It's native, in the sidebar's bottom accessory (macOS 26), so it sits in the sidebar's glass. Canvases are flat shapes, not thumbnails; it hides while the plane is empty.
- The plane: canvases you make, pan, pinch and menu zoom
- Canvases are made, not shipped. Timmy: "the three canvases are hard-coded. Uh, dont do that?" A new project opens empty ("No Canvases" and a New Canvas button). New canvases come from the New Canvas sheet (below) and are placed to the right of the rest. Canvas → Duplicate (⌘D) copies the station and hand-set dials; Delete (⌫) removes the selected canvas. No saving yet.
- Playback bar icons are plain glyphs, no box per icon. Timmy: "dont draw boxes around the icons, they're already on an island".
- Inspector with the Style, Motion and Assist tabs, built from the bundle's real dials
- Glass playback bar with play/pause, zoom steps (2% to 400%) and the frame cap
- Inspector width drags between 280 and 420 and is remembered. Number dials show a typeable value; colours have a swatch (it opens the picker described below) and a hex field; Seed has a field and a shuffle button.
- Edit → Undo and Redo through AppKit's undo manager, named ("Undo Add Canvas"): add, duplicate, delete and rename canvases, station changes and Style dials. Changes to the same dials a moment apart are one step, so a slider or pad drag is one step. Motion-tab changes aren't undoable yet.
- Menu items dim when they can't run; Show/Hide Inspector and Play/Pause flip their titles. The File menu (Export To) is spike-only: nothing exports yet.

- Nothing names Currents. Stations, state layers, cues, drivers and dials are read from the bundle, so another look shows its own. Timmy: "Remember to remove anything hardcoded, if I loaded different dotwork projects in". Canvas ▸ New Canvas… (⌘N), the toolbar's + and the empty plane's button open one sheet: a Size menu of presets and Custom, Width and Height in points, Cancel and Create. Timmy, on the four New … Canvas menu items: "not ideal. make it a generic action with a UI pane for defining the canvas size before its made". File ▸ Open… (⌘O) opens a project into the selected canvas if it's empty, else into a new one; File ▸ Open Recent lists the last ten. A new canvas starts empty with a Load Project… button (also Canvas → Load Project…), and each canvas runs its own project, so one board can hold several looks. Timmy: "New Canvas does not open an empty new canvas, it loads a project". The Currents sample is a file in `assets/` now, loaded like any other. Canvas frames (16:9, 9:16, 1:1, 4:5) stay app presets, not the bundle's `sizes`.

- Number dials are scrub fields, after a reference clip Timmy shared ("study this and design new components in GPUI"). Each is one full-width field: the name, then the value. Dragging across it makes it a slider, filled to the value with a handle at the pointer; a click without a drag types into it, with a focus ring. The separate slider under each name is gone. No icon per dial. Timmy: "Dont use a custom icon for each param, thats nuts".
- The Assist tab follows Studio's chat (`RightDesignerPanel`), picked from three mocks. Timmy: "Yes, A like Craig's". Each canvas keeps its own thread with Claude and the looks Claude stages; picking a look shows it on the canvas, Keep sets its dials in one undo step, Dismiss puts the canvas back. Nothing reaches Claude yet: dotwork-server's chat is what would fill the thread and the looks, so today a question is answered "Not connected to Claude." No canned prompts: the empty tab says "Ask Claude to change this canvas." Timmy, on the old suggestions: "hard coded?" and "Dont repeat the mistake". Studio's copy is cut down ("Try a look live" is "Looks", "Keep this look" is "Keep"). Timmy: "Good chance his UI copy is too verbose. Be willing to cut it down". Nothing reaches Claude yet: a request gets "Not connected to Claude."

- Controls after DialKit (dialkit.dev). Timmy: "Study these controls, all of the sliders, colors, images, pads, and spring or easing controls. We need GPUI versions of each with the same finesse and detail of interaction." Read as: match DialKit's gestures and numbers (springs, thresholds, snapping), drawn in this app's system colors.
  - Control springs keep their speed when sent somewhere new mid-flight, as Motion's do (DialKit animates with Motion). They used to restart from rest. Timmy, asked whether that betrays Craig's intended use: "Not sure, does that betray craig's intended use?", then "Yes, port it". Reading: it only touches the spike's own control motion, not the engine's curves.
  - Sliders: a click springs the fill to the spot; a drag follows the pointer and snaps the value; pulling past an end stretches the field a little. The handle grows in on hover and fades where it crosses the name or number. Dots only for 20 steps or fewer. Timmy: "if theres gonna be a zillion dots in there, dont render them".
  - Motion ▸ Transition replaces Feel and Duration: a graph of the curve the canvas plays, Easing or Spring, Bounce or a typed Ease, Duration. Bézier handles drag on the graph. DialKit's Physics mode is left out: the engine's spring takes only bounce and duration.
  - Dials whose ids end in X and Y on one stem (ballX, ballY) get a pad, laid out like the canvas. Click snaps to grid crossings, Shift locks an axis, double-click hands both back to the station.
  - Color swatches open an OKLCH picker in place, in place of the system color panel. sRGB only, since dials are hex.
  - No image control yet: the native stage draws without texture inputs, so it would have nothing to change.
- Timeline drawer, after DialKit's clip timeline. Timmy: "Timeline will be likely a bottom shelf, or however you see best to do it", then "timeline should not be a rounded card but a drawer thing like this" (a Console-style drawer: flush, hairline top, control bar, striped rows). Each row is one dial going from one value to another over a length, with one curve. Clips are added from Add Clip (DialKit has no add UI). Its values go to the engine without undo steps or overrides.
- Settings (⌘,), picked from three mocks (toolbar tabs, one pane, sidebar). Timmy first chose "C, native" (the sidebar), then "Eh, switch to B". So: one short window, no tabs, one rounded group of AppKit controls. Only settings that work: New canvases (the size the New Canvas sheet starts on) and Frame rate (what a new window starts at). Tabs come when a second area earns them. Engine status stays out of Settings, for the toolbar warning item, shown only when something's wrong.

Not built yet: Gallery window, export sheet, Explore popover, comments, collaboration, saving, Versions.

## Getting it ready for review

2026-12-07. Timmy, after an audit of `designers/dotwork-native` listed 16 findings: "We're prepping for a PR. address all of this … and make sure to organize the code into clean and modular blocks, so craig can clearly understand what's going on. No cut corners, no hard coded values, good docs, etc."

Reading:

- "address all of this": fix every finding. One wasn't changed, and the reason is below.
- "clean and modular blocks": one file per part of the window. `main.rs` went from about 1,400 lines to 60; the inspector and the timeline are folders. The README has the map.
- "no hard coded values": two things. Nothing in the code names a particular look (already true; a test now loads the sample bundle to keep it so). And numbers that are design choices (sizes, radii, opacities, springs, thresholds) are named constants with a comment, colours are system colours, text sizes come from one file (`text.rs`), preference keys from another (`prefs.rs`). Plain arithmetic (0, 1, halving) stays as written. If Timmy meant something stricter, this is the line to change.
- "good docs": the README, a module comment on every file, and this document brought up to date.

What changed in behaviour:

- Each canvas owns its state. The window used to keep a copy of the selected canvas's station, dials and timeline; edits now name the canvas they're for, so an edit that lands after the selection moved goes to the right canvas.
- Loading a project onto a canvas that already has one resets that canvas's timeline and Assist thread and drops its dial and station undo steps, since they'd point at dials the new look may not have. The load itself is not undoable.
- A look the native stage can't draw yet (more than one pass, or texture inputs) is refused with a message on the canvas, where before it drew wrong or not at all.
- Numbers show the decimals their step has (a step of 0.25 shows 0.25, where it showed 0.2) and typed numbers are read strictly: "1,5" and "−3" work, "1e3" and stray text don't.
- A range written backwards in a bundle (min above max) is put in order on read, where a clamp on it used to crash.
- Delete and Space only act on the project window, and never while a value is being typed.
- Removing a dial's last clip hands the dial back to its station.
- Open Recent hides files that are gone.

Left as it was, on purpose:

- The inspector still asks the engine to evaluate a frame to show live values (finding 16). The engine's `last_frame()` only reflects `frame()`, which the native stage's fast path doesn't call, so reading it would show stale values. The cost is one small evaluation per inspector redraw.
- The transition is one setting for the project, as in the design above, though each canvas could have its own.

Needs trying by hand, since no test or screenshot can settle it: Undo while renaming a canvas in the sidebar's text field; Delete and Space while typing in a value; the feel of the fixes above.
