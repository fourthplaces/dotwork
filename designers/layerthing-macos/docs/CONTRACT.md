# LayerThing contract

How the app, a look's code, Claude and the designer meet. Read [SCOPE.md](SCOPE.md)
first for the why. This file is the what: formats, the web bridge, the Metal
calling convention, the command list and the words for things. Every part of
the app builds against it, so change it here first.

## Folders

| Folder | What | Ships in the app? |
|---|---|---|
| `App/` | The Mac app: board, canvases, Dials pane, drawer, command handlers | Yes |
| `Engine/` | Swift package `LayerThingEngine` (formats, dial maths, states, command catalog, control socket) and the `layerthing` command-line tool (`call`, `commands`, `check`, `mcp`) | Yes |
| `Bridge/` | `layerthing.js`, injected into every web canvas | Yes |
| `Spices/` | The spice drawer: basic ingredients by language (`metal/`, `glsl/`, `js/`) | Yes |
| `examples/` | Five small looks that show what the app does and feed the tests. Looks in development live outside this repo, one folder each | Never |

## A concept folder

```
flux/
  flux.layerthing       board file: double-click opens it
  look.json             the look
  outputs/web/index.html
  outputs/metal/look.metal
  graph.json            optional node view
  bakes/ assets/ ...    anything else
```

A board file may also point at looks in other folders (`"look": "../riso-dots"`).

## look.json

```json
{
  "format": "layerthing.look",
  "version": 1,
  "name": "Flux",
  "about": "Striped riso posters from one winding path.",
  "outputs": [
    { "kind": "web", "entry": "outputs/web/index.html" },
    { "kind": "metal", "entry": "outputs/metal/look.metal", "spices": ["hash", "noise"] }
  ],
  "dials": [
    { "id": "stripes", "label": "Stripes", "type": "number", "min": 2, "max": 80, "step": 1,
      "default": 24, "sweet": [12, 40], "group": "Field" },
    { "id": "ink1", "label": "Ink 1", "type": "color", "default": "#1d3fbb",
      "sweet": ["#1d3fbb", "#ff48b0", "#00a95c"] },
    { "id": "press", "type": "bool", "default": true },
    { "id": "mode", "type": "choice", "options": ["in", "out"], "default": "in" },
    { "id": "seed", "type": "seed", "default": "a1" },
    { "id": "spacing", "type": "number", "min": 0, "max": 1, "default": 0.5, "cost": "rebake" }
  ],
  "inputs": [ { "id": "tap", "kind": "trigger" } ],
  "states": [],
  "transitions": [],
  "sizes": ["4:5", "1:1"]
}
```

- `format` and `version` may be left out of a hand-written file.
- `outputs`: one per way to draw the look. `kind` is `web`, `metal`, `webgl2`, `webgpu` or
  `react`; in the app every kind but `metal` shows in a web view. `entry` is relative to the
  look folder. `spices` is read for Metal outputs only (see "Metal calling convention").
  `continuous` (Metal outputs only, optional): `true` redraws every display frame while the
  canvas is live; missing or `false` draws on demand. Other kinds ignore it.
- `sizes`: size preset ids the look prefers, best first. A new canvas with no size given
  takes the first. `presets` is the old name and still reads; when both are there, `sizes` wins.
- `inputs`, `states`, `transitions` and `layers`: see "States" below.

Dial fields:

| Field | Meaning |
|---|---|
| `id` | Stable name. ASCII letters, digits and `_`, not starting with a digit, and not a Metal keyword or macro. Used in code |
| `label` | Shown in the Dials pane. Defaults to the id with `_` as spaces and its first letter capitalized (`ink_weight` shows as "Ink weight") |
| `type` | `number`, `color`, `bool`, `choice`, `seed` |
| `min`, `max`, `step` | `number` only. `step: 1` means whole numbers |
| `default` | Required |
| `sweet` | Where a roll lands. `number`: `[lo, hi]`. `color`: a list of hex colours to pick from. `choice`: a list of options. Missing means the whole range |
| `options` | `choice` only |
| `group` | Section in the Dials pane and node in the default graph. Missing means "Dials" |
| `help` | One line on what the dial does. The Dials pane shows it as the help tag on the dial's name |
| `cost` | What changing it costs: `live` (default), `rebake`, or any word the look explains in `about`. A roll with no dial list skips dials that aren't `live` |
| `hidden` | `true` hides it from the Dials pane and the graph; Claude can still set it |

Colours are `#rrggbb` or `#rrggbbaa` strings; the app keeps them lowercase. A
`seed` is a string; a whole number becomes its digits.

Every value is brought into its dial's type and range before it is used: a
number snaps to `step` (counted from `min`), then stays within `min` and `max`;
a value of the wrong type falls back to the default.

## Checking a look

`LookValidator` in Engine reads a look.json and its graph.json and names each
mistake in a plain sentence. The Dials pane lists them as warnings for the
selected canvas; `look.check` and `layerthing check <folder>` report them
without a canvas. It finds:

- Ids used twice: dials, inputs, states, layers, graph nodes.
- Dial ids that aren't identifiers, or that are a Metal keyword, a Metal macro
  or `float4`, which would break the generated `LTDials` struct.
- Number dials with `min` above `max`, a `step` that isn't above 0, a default or
  sweet spot outside `min` and `max`, or a sweet spot that isn't `[low, high]`.
- Defaults and sweet entries of the wrong type: colours that aren't `#rrggbb` or
  `#rrggbbaa`, bools that aren't true or false, seeds that aren't strings, choices
  that aren't one of the options. A choice dial or input with no options.
- No outputs, an output with no entry, two outputs of one kind, and `sizes`
  entries that aren't size presets.
- Input kinds other than `image`, `number`, `choice`, `trigger` and `bool`, and
  input `min` above `max`.
- Names that point nowhere or to the wrong layer: a layer owning a missing dial,
  a dial owned by two layers, an `initial` state or blend stop on another layer,
  a blend on an input that isn't a number, a state on an undeclared layer or
  setting a dial its layer doesn't own, a transition to a missing state or
  across layers.
- State values of the wrong type for their dial.
- Transitions on a blend layer (they never run), an unknown `curve`, a negative
  `duration`, and a `when` that can't be read, names an undeclared input,
  compares a trigger, or compares a choice with a word that isn't an option.
- Graph nodes that show a missing dial, a dial on two nodes, a `position` that
  isn't `[x, y]`, and wires to missing nodes.

## States

The app runs a look's states with `StateMachine` in Engine (pure: same inputs,
input history and time give the same values).

Example, a look that opens and closes on tap and tilts as the page scrolls:

```json
"inputs": [ { "id": "tap", "kind": "trigger" }, { "id": "scroll", "kind": "number" } ],
"states": [
  { "id": "closed", "layer": "motion", "values": { "bloom": 0 } },
  { "id": "open", "layer": "motion", "values": { "bloom": 1 } },
  { "id": "flat", "layer": "page", "values": { "tilt": 0 } },
  { "id": "steep", "layer": "page", "values": { "tilt": 30 } }
],
"transitions": [
  { "from": "closed", "to": "open", "layer": "motion", "when": "tap", "duration": 1.2, "curve": "easeInOut" },
  { "from": "open", "to": "closed", "layer": "motion", "when": "tap", "duration": 0.8, "curve": "spring(0.3)" }
],
"layers": [
  { "id": "motion", "dials": ["bloom"], "initial": "closed" },
  { "id": "page", "dials": ["tilt"], "blend": { "input": "scroll", "stops": [[0, "flat"], [1, "steep"]] } }
]
```

- **Inputs** (`inputs`): values the host sets. Each has an `id`, a `kind` and an
  optional `label`. Kinds: `trigger` (a tap), `number` (0 to 1 unless the input
  gives `min` and `max`), `choice` (with `options`), `bool`, and `image`. Image
  inputs are not used yet: they can't be set, nothing shows them, and no texture
  reaches a Metal look. The Dials pane shows the others in a States section: a
  button per trigger, a slider per number, a picker per choice, a switch per bool,
  then each layer's current state.
- **States** (`states`): an `id`, an optional `label`, an optional `layer`, and
  `values`, the dial values it sets. A state sets only the dials it names.
- **Layers** (`layers`): separate state machines that run at once. Each has an
  `id`, an optional `label`, the `dials` it owns, an optional `initial` state
  (else its first state) and an optional `blend`. A dial belongs to one layer at
  most. Dials no layer owns belong to a default layer, which also holds the
  states that name no layer. A state may only set dials its layer owns.
- **Transitions** (`transitions`): `from`, `to`, and optional `layer`,
  `duration`, `curve`, `when` and `interruptible`.
  - `from` is a state id, or `"*"` for any state of the layer. `to` is a state of
    the same layer. With no `layer`, a transition belongs to its `to` state's layer.
  - `when` is an input id (a trigger firing, or any other input being true,
    non-zero or non-empty), or a comparison `<input> <op> <value>` with `==`,
    `!=`, `<`, `<=`, `>` or `>=`. Values are numbers, `true` or `false`, or words,
    quoted or not: `theme == purple`, `scroll > 0.5`. Only numbers compare with
    `<` and the like. A trigger can't be compared.
  - With no `when`, the transition fires as soon as the layer comes to rest in
    `from`. Such transitions can lead back round into a loop that runs for as long
    as the canvas is open.
  - While a transition runs, `from` matches the state being entered, so a second
    tap can send it back.
  - When several transitions could fire, the first in the file wins. A trigger
    fires at most one; transitions with no duration can chain at the same moment.
  - `duration` is in seconds; 0 or missing jumps.
  - `curve`: `linear` (the default), `easeIn`, `easeOut`, `easeInOut`,
    `cubic(x1, y1, x2, y2)` (CSS cubic-bezier), or `spring` / `spring(bounce)`
    with bounce from 0 (none) to 0.9, settling by the end. A name it doesn't know
    runs linear.
  - `interruptible` is true unless set. An interrupted transition carries on from
    the current values. `false` holds off every other transition on its layer
    until it ends.
- **In between.** Numbers blend, colours blend per channel in sRGB, and choices,
  bools and seeds jump to the new state's value as the transition starts. Results
  are clamped to each dial's range and step, so an overshooting curve stops at max.
- **Blend layers** (`blend: { "input", "stops" }`): the layer follows a number
  input across its stops (`[position, "state"]`) with no clock. Between two stops
  numbers and colours blend; choices, bools and seeds take the nearer stop's value.
  Past the first or last stop it holds there. Its state is the nearer stop.
  Transitions on a blend layer never run.
- **Base values** are the canvas's dials, the ones the Dials pane and `dials.*` change.
  A state only overrides the dials it names, so fiddling still shows through.
- **Rendered values** are the state machine's output at the current time. The
  renderer gets those: Metal redraws every frame while a transition or an
  input-driven blend is moving; a web canvas gets a `dials` message per frame
  while something moves, then stops.
- **Driven** dials are the ones a state is setting right now: at rest, the dials
  the layer's state names; mid-transition, every dial the layer's states name.
- **Time** is the canvas clock (see `LTFrame.time` below). Input changes are kept
  as timed events so the evaluation can be replayed.

## graph.json (the node view)

The advanced mode of fiddling: a node graph of the selected canvas's look,
with dials on its nodes. Claude writes it for each look. It is a view, not a
pipeline: nothing runs it, it can hide steps that aren't useful to fiddle with,
and it never has to match the code's real structure.

```json
{
  "format": "layerthing.graph",
  "version": 1,
  "nodes": [
    { "id": "path", "title": "Path", "note": "One winding line; stripes are offset copies.",
      "dials": ["seed", "swings", "wobble"], "position": [0, 0] },
    { "id": "inks", "title": "Inks", "dials": ["paper", "main", "accent"] },
    { "id": "print", "title": "Riso print", "dials": ["grain", "misregister"] },
    { "id": "canvas", "title": "Canvas", "dials": [] }
  ],
  "wires": [
    { "from": "path", "to": "print" },
    { "from": "inks", "to": "print", "label": "inks" },
    { "from": "print", "to": "canvas" }
  ]
}
```

- View ▸ Show Graph (⌥⌘G) shows it for the selected canvas, in place of the board. A node's `title`
  defaults to its id; `note`, `dials` and `position` are optional. Hidden dials
  don't show on nodes.
- A dial appears on at most one node. Dials on no node don't show in the graph
  (the Dials pane still lists them unless they're `hidden`).
- `position` is optional; nodes without one are laid out left to right by wire depth.
- With no graph.json, the view shows one node per dial group, unwired.
- Editing a dial on a node is the same as editing it in the Dials pane.

## Board file (`*.layerthing`)

```json
{
  "format": "layerthing.board",
  "version": 1,
  "canvases": [
    {
      "id": "c1",
      "name": "Flux, warm",
      "look": ".",
      "output": "web",
      "size": [1080, 1350],
      "position": [0, 0],
      "dials": { "stripes": 30 },
      "locked": ["seed"]
    },
    { "id": "c2", "look": "../riso-dots", "output": "metal", "size": [1080, 1080], "position": [1180, 0] },
    { "id": "c3", "url": "http://127.0.0.1:5173/", "size": [1440, 900], "position": [0, 1450] }
  ],
  "viewport": { "center": [1000, 700], "zoom": 0.35 }
}
```

- `format` and `version` may be left out of a hand-written file. A board whose
  `version` is newer than this build reads is refused with a plain error.
- `name` is the canvas's own name. Optional; the app keeps it but doesn't show it yet.
- `look` is a folder path relative to the board file. `output` picks one of the look's outputs.
- `url` instead of `look` makes a plain web canvas with no look and no dials, unless the page declares some (see the bridge).
- `size` is in canvas pixels. `position` is the canvas's top-left on the board, in board units (1 unit = 1 canvas pixel at zoom 1).
- `dials` holds only values that differ from the look's defaults, plus saved values
  for dials the look doesn't declare right now (a page that hasn't declared yet), so
  they come back with their dial.
- `locked` lists locked dials. A roll with no dial list skips them; the designer's Reset
  leaves them, and so does Claude's unless it names them.
- `viewport` is where the board view was: its `center` in board units and its
  `zoom`. With none, the board fits every canvas when it first shows.
- **Pages.** A board can group its canvases into pages; one page shows at a
  time, and only its canvases are drawn. Optional keys:

  ```json
  {
    "pages": [
      { "id": "p1", "name": "Posters", "viewport": { "center": [540, 675], "zoom": 0.5 } },
      { "id": "p2", "name": "Phone" }
    ],
    "page": "p2",
    "canvases": [
      { "id": "c1", "page": "p1", "look": ".", "output": "web", "size": [1080, 1350], "position": [0, 0] },
      { "id": "c4", "page": "p2", "look": ".", "output": "web", "size": [1179, 2556], "position": [0, 0] }
    ]
  }
  ```

  `pages` lists them in sidebar order, each with its own `viewport`. The top-level
  `page` is the id of the page that was showing. A canvas's `page` is the id of
  its page; with none, or with an id no page has, it is on the first page. Canvas
  ids are unique across the whole board, and each page has its own x-y plane. A
  file with no `pages` has one page, "Page 1" (`p1`), which uses the top-level
  `viewport`; the app writes such a board back with no `pages`, `page` or canvas
  `page` keys until a page is added or renamed.
- The app writes the board back about a second after canvases are added, closed,
  moved or resized, or dials change or are locked. Panning and zooming write it
  too once the view settles: the file keeps `viewport`, so looking around changes
  the file, though it doesn't mark the board as edited. That quiet write is
  skipped when someone else changed the file since the app read or wrote it.
- Writes are stable: `format` and `version` first, then the keys in a fixed
  order, short lists and flat objects on one line, numbers without float noise,
  and a trailing newline. Writing the same board twice gives the same bytes.
- Keys this build doesn't know are kept on each canvas when the app writes the
  board back. Elsewhere in the file (the top level, `viewport`) they are dropped
  for now.

## Size presets

`Engine` lists them (`SizePreset.all`). Each has an id, a label (what the Size
menu shows) and a size in pixels:

| Id | Label | Pixels |
|---|---|---|
| 1:1 | Square | 1080×1080 |
| 4:5 | Portrait 4:5 | 1080×1350 |
| 9:16 | Story 9:16 | 1080×1920 |
| 16:9 | Wide 16:9 | 1920×1080 |
| 3:2 | Landscape 3:2 | 1620×1080 |
| 2:3 | Portrait 2:3 | 1080×1620 |
| iphone | iPhone Pro | 1179×2556 |
| iphone-se | iPhone SE | 750×1334 |
| og | Link Preview | 1200×630 |
| a4 | A4 | 2480×3508 |
| a3 | A3 | 3508×4961 |
| letter | US Letter | 2550×3300 |
| tabloid | Tabloid | 3300×5100 |

The last four are paper, portrait, at 300 pixels per inch; File ▸ Print… fits a
canvas to the sheet.

## Web bridge (`Bridge/layerthing.js`)

Injected at document start into every web canvas. In the page:

```js
const lt = window.layerthing;
lt.canvas      // { id, width, height, output }: output is the look output's kind, such as "web"
lt.dials       // current values { stripes: 24, ink1: "#1d3fbb", ... }
lt.on("dials", (dials, changed) => draw());   // changed: array of ids
lt.on("size", ({ width, height }) => resize());
lt.on("trigger", (inputID) => handleTrigger(inputID)); // once per accepted trigger
const off = lt.on("dials", fn); off();   // on() returns a function that stops listening
lt.declare([{ id: "blur", type: "number", min: 0, max: 100, default: 24 }]);
lt.ready();    // call after the first frame is drawn
lt.frame();    // optional: call after each later frame, so snapshots are fresh
lt.log(text, level);   // level "info" (the default), "warn" or "error"
lt.bridge      // "app" inside LayerThing, "browser" when opened directly
lt.features    // includes "trigger" on bridges that deliver trigger events
await lt.look                       // the page's look.json, parsed, or null
await lt.spice("glsl/hash.glsl")    // a spice's source text
await lt.spiceURL("js/rng.js")      // a spice's address, for import()
```

- A web look draws at `lt.canvas.width` × `lt.canvas.height` backing pixels, never multiplied by devicePixelRatio. The board does the scaling.
- `init` arrives twice on each load: at document start, so the first frame already
  has the board's values, and again once the page has loaded. Each `init` fires
  `size` and `dials`, with `changed` listing every id.
- `lt.log` lines go to the canvas's log (the drawer's Log tab and `canvas.logs`),
  and recent error lines also show in `app.status`. Window errors, unhandled
  promise rejections and errors thrown in an `on` listener are logged as errors.
- `declare` lets a page with no look.json (or a `url` canvas) show dials in the
  Dials pane. Dials in look.json win over declared ones with the same id. A page may
  declare the same dials its look.json has, so it still runs in a browser.
- `lt.look`: in the app, the look.json at the root of the canvas's origin (the
  look folder); a `url` canvas gets null. In a browser, the nearest look.json at
  or above the page, no higher than the folder that holds `Bridge/`.
- `lt.spice(name)` and `lt.spiceURL(name)` take a spice's path in the drawer,
  language folder included (`"glsl/hash.glsl"`), because a bare name is ambiguous
  across languages. In the app they come from `/_spices/` on the canvas's own
  origin, the look's own `spices/` copy first; a `url` canvas has none and gets an
  error. In a browser, from the look folder's `spices/` first, then the `Spices/`
  folder next to the `Bridge/` folder the bridge was loaded from, so load it with
  `<script src>`.
- A web output's `spices` list in look.json is not read by anything: the app
  serves every spice, and the page loads the ones it wants.
- GLSL spices need `precision highp float;`, and the integer hashes also
  `precision highp int;`. A mediump float breaks the float hashes.

Outside LayerThing (opened in a browser) the bridge works when loaded with a
`<script src>` tag. It stands in for the app:

- `lt.dials` starts at the defaults from `declare`. Values in the address win:
  one per dial (`?stripes=30`, `?ink1=%23ff48b0`), or all at once as JSON
  (`?dials={"stripes":30}`), which wins over the single ones. Both are clamped
  as the app clamps them.
- A small floating panel changes the values and writes changes back into the
  address, so a reload or a shared link shows the same picture. `?panel=0` hides
  it. Its Roll lands each visible, live dial in its sweet spot; a number with no
  `step` rolls to 4 significant digits of its range (the app rounds one digit
  finer). Its Reset puts visible dials back to their defaults.
- `?w=` and `?h=` fix the canvas size; otherwise it follows the window.
- `<html data-layerthing="ready">` marks the first frame, for tests.

The app calls `window.__layerthing.receive(message)` with
`{ type: "init", canvas, dials }`, `{ type: "dials", dials, changed }`, `{ type: "size", width, height }` or
`{ type: "trigger", input }`. The trigger message carries the accepted input ID, including when the current state has no matching transition.

Page to native: `window.webkit.messageHandlers.layerthing.postMessage(message)` with
`{ type: "declare", dials }`, `{ type: "ready" }`, `{ type: "frame" }`, `{ type: "log", level, text }`.
Only the page's main frame on the canvas's own origin reaches the app; other
messages are dropped.

Web canvases load through the `layerthing` URL scheme. Canvas ids can be any
string (the first board uses `flux` and `dots`); the URL's host is the id in
lowercase, with characters other than letters, digits and `-` turned into `-`.
`layerthing://<canvas-id>/outputs/web/index.html` serves files from the look folder,
and `layerthing://<canvas-id>/_spices/<lang>/<file>` serves the spice drawer. ES
module imports between files in the look folder work as relative paths. A page
can also fetch its own `look.json` (for example `../../look.json` from
`outputs/web/`). A look page keeps no stored website data between loads, and a
web canvas stays on its own origin: a link or redirect elsewhere is stopped and
logged.

## Metal calling convention

The app builds one source string and compiles it at runtime with
`device.makeLibrary(source:options:)`:

1. The engine prelude: `#include <metal_stdlib>`, `using namespace metal;`, and
   ```metal
   struct LTVertexOut { float4 position [[position]]; float2 uv; };   // uv: 0,0 top-left
   struct LTFrame { float2 size; float time; float seconds; };        // size in pixels
   ```
   plus the full-screen vertex function `lt_vertex`.
2. A generated `struct LTDials` with one `float4` per dial, in look.json order, named by id:
   `number` → `(v, 0, 0, 0)`, `bool` → `(0 or 1, 0, 0, 0)`, `color` → `(r, g, b, a)` in 0–1 sRGB,
   `choice` → `(index, 0, 0, 0)`, `seed` → `(h0, h1, h2, h3)`, four floats in 0–1 hashed from the
   string (FNV-1a over its UTF-8 bytes, cut into four 16-bit parts, each over 65535).
3. Each spice named in the output's `spices`, in order: the look's own
   `spices/metal/<name>.metal` if it has one, else `Spices/metal/<name>.metal`. A name
   listed twice goes in once. A name with `..` or a leading `/` fails the canvas.
4. The look's own file.

`#line` marks make a compile error name the spice or look file and its own line.

The look defines exactly one fragment function:

```metal
fragment float4 look_main(LTVertexOut in [[stage_in]],
                          constant LTFrame& frame [[buffer(0)]],
                          constant LTDials& d [[buffer(1)]])
{
    return float4(d.ink1.rgb * in.uv.x, 1);
}
```

Image inputs get no texture yet: `look_main` takes only the two buffers.

`LTFrame.time` is the canvas clock in seconds, the time states are evaluated at.
It holds at 0 while loading and starts with the first frame: on the page's first
`lt.ready()` (web; or 1 s after load if the page never calls it) or on the first
good build (Metal). Reload Canvas (the menu or `canvas.reload`) starts it over;
a live reload after a file edit keeps it running, so states stay where they are.
`LTFrame.seconds` is seconds since the latest input change or tap on the canvas,
or since the clock started. By default a canvas only redraws on dial changes and
while a transition runs, so neither field animates a look by itself. A Metal
output with `"continuous": true` also redraws on every tick of its display while
the canvas is live (on screen, not frozen, built), with `time` and `seconds` taken
at the moment the frame will show; ticks stop while it is off screen or frozen.
A window on no display (a headless run) gets no ticks: there the canvas draws on
demand, and a snapshot draws the clock as it stands when taken.

`look_main` returns display-ready sRGB values; the target is `.bgra8Unorm`
(not an sRGB format), so the hardware does no conversion.

A compile error fails the canvas: it shows on the canvas and in the Dials pane,
and reaches `app.status`. The canvas keeps its last good frame. A Metal canvas
draws on demand: after a dial change, a resize, a reload, or while a transition runs;
a `continuous` one also draws every display frame while live.

## Spice drawer

`Spices/<lang>/<name>.<ext>`. Plain source, no build step. Each file starts with a
comment saying what it gives, the inputs it is safe for, and its function names.
Function names carry the spice name as a prefix (`noise_value2`, `hash_21`) so
spices never clash. A concept can copy a spice into its own folder and change
it: a file at `<look>/spices/<lang>/<file>` wins over the drawer. GLSL spices
need `precision highp float;` (see the bridge).

Development builds read `Spices/` and `Bridge/` from the source tree they were
built from (`LTSourceRoot` in Info.plist) while it exists, and reload look
canvases when a file there changes. Other builds use the copies inside the app.

## The Currents port (`demos/currents`)

Currents is Dotwork's `currents-wgsl` module run unchanged in LayerThing. Its sources of truth live in the
Dotwork checkout and are only ever read: the naga outputs in
`packages/render-host/assets/compiled/currents-wgsl/` and the manifest
`packages/render-host/assets/modules/currents-wgsl/module.json`.

- **Shaders.** `spices/metal/currents.metal` is `shader.metal` with three mechanical edits: helper
  parameters read `thread const` instead of `constant`, the generated entry points are left out, and the
  stream value's `metal::dfdy` in `shade()` is negated (Metal's screen y grows downward, WebGL's
  upward). The script finds that derivative by its shape (one stream sample, its `dfdx` and `dfdy`, then
  `grad`), not by naga's `_eNN` temporary numbers, and writes nothing if that shape isn't there exactly
  once. `outputs/web/currents.glsl` is `shader.glsl` unchanged.
- **Params.** `outputs/metal/look.metal` fills every named Params field from the dial of the same id
  (naga's `hot1_` is `hot1`): numbers from `.x`, colours and the seed as the whole `float4`. Padding
  (`_padN_`) stays 0. Every dial reaches the shader. FrameUniforms is filled the same way on both outputs:
  `resolution` the canvas size, `ambient_secs` the clock (`LTFrame.time`; the web page's animation frames),
  `cue_secs` seconds since the latest tap (`LTFrame.seconds`), and `backing_scale` 1, `mm_per_px` 0.25,
  `transition_secs` 0, `calm` 0.
- **look.json against module.json.** Dial ids, order, labels, groups, types, ranges, defaults and `hidden`
  match the params; `sweet` is `press` (`sweet_range` → `[min, max]`, `sweet_palette` → its colours,
  `rollable` → none). The input (`required: false` and `port` dropped), `states`, `transitions` and `layers`
  match exactly. `temporal: "continuous"` is the Metal output's `continuous: true`; Metal is the first
  output, so the default. The web output is chosen explicitly and animates itself.
- **Step exceptions.** Steps match, except three finer legacy steps LayerThing keeps:

  | Dial | look.json step | module.json step | Why |
  |---|---|---|---|
  | `ballY` | 0.001 | 0.005 | The default 0.672 is off the 0.005 grid from 0.1 |
  | `stream` | 0.0005 | 0.001 | The default 0.0125 is off the 0.001 grid |
  | `dusk` | 0.01 | 0.02 | The default 0.85 is off the 0.02 grid |

  A dial snaps to its step, so the manifest's own step would move these defaults. Each exception stays
  only while that holds and the finer step divides the manifest's. Any other difference is drift.
- **Presets.** `currents.layerthing` has one Metal canvas per module.json preset, named by the preset's
  label, with exactly the preset's values over the defaults.
- **Cue time on the web.** The bridge emits a `trigger` event when the canvas accepts a trigger from
  the artwork, inspector, MCP or standalone controls. Currents resets its cue clock on each tap.
  A direct click also works with older bridges. The current shader declares `cue_secs` for compatibility.

Run `python3 scripts/sync_currents_shader.py` to compare the compiled artifacts, uniform mappings,
look manifest and board presets with their Dotwork sources. The `--write` option regenerates the
two shader copies. The engine tests render the presets, advance the clock and exercise the calm state.

**Web and Metal pixel comparison.** The Currents shader multiplies elapsed time by the speed dial.
The end-to-end test sets speed to zero so both outputs draw the same moment. Each output gets its own
disposable one-canvas board with the same geometry: a 512 × 512 canvas at [0, 0], the view centred on
it at zoom 1, defaults, stirred state. The web board is opened first. The test waits until its canvas
shows real art and captures it while that board is in front, then does the same for Metal. A
screenshot counts as ready when it is the right size, opaque, and has more than 16 distinct colours. A
just-opened web canvas can briefly snapshot as its flat background, and the test treats that as
transient. The two ready captures are compared once, sample for sample, with no retry on a mismatch.
The tolerance is a mean absolute RGB difference of 2.5 levels on the 0–255 scale. Separate boards
measured under 0.03 levels on one Mac. The original flipped bevel derivative produced a difference
of about 10 levels.

## Commands

One catalog in `Engine` (`CommandCatalog`). The CLI and MCP read it. Each
command has a name, a one-line description, a JSON schema for its params, and
whether it only reads (`readOnly`) or removes something (`destructive`). Results
are JSON.

| Command | Params | Result |
|---|---|---|
| `app.status` | – | open boards, canvases with status, errors |
| `app.commands` | – | this app's catalog: `commands` |
| `board.open` | `path` | board summary |
| `board.save` | `board?` | path |
| `board.list` | `board?` | `showing`, `pages`, and canvases: id, title, page, look, output, size, position, status, selected |
| `page.list` | `board?` | `showing`, and pages: id, name, canvas count, showing |
| `page.add` | `name?`, `show?`, `board?` | page id, name, `showing` |
| `page.show` | `page`, `board?` | `showing` |
| `page.rename` | `page`, `name`, `board?` | page id, name |
| `canvas.spawn` | `look` or `url`, `output?`, `preset?` or `size?`, `position?`, `dials?`, `page?`, `select?`, `wait?`, `board?` | canvas id, `page`, `selected`, `status` |
| `canvas.close` | `canvas`, `board?` | – |
| `canvas.move` | `canvas`, `position?`, `page?`, `board?` | position, page |
| `canvas.resize` | `canvas`, `preset?` or `size?`, `board?` | size |
| `canvas.select` | `canvas`, `board?` | – |
| `canvas.screenshot` | `canvas`, `path?`, `board?` | path to a lossless PNG of the canvas's own pixels |
| `canvas.reload` | `canvas`, `wait?`, `board?` | `status` |
| `canvas.logs` | `canvas`, `level?`, `limit?`, `board?` | `lines`: time, level, text, oldest first |
| `dials.get` | `canvas`, `board?` | dial specs, base `values`, `locked`, `driven` (id → layer) and their `rendered` values |
| `dials.set` | `canvas`, `values`, `board?` | values after clamping, `deferred`, `driven` |
| `dials.roll` | `canvas`, `dials?`, `board?` | new values, `skipped` (id → why) |
| `dials.reset` | `canvas`, `dials?`, `board?` | values, `skipped` (id → why) |
| `dials.lock` | `canvas`, `dials`, `locked`, `board?` | `locked` |
| `graph.get` | `canvas`, `board?` | the canvas's node view: nodes with their dial specs and values, wires |
| `states.get` | `canvas`, `board?` | inputs with values, states, and each layer's current state and progress |
| `inputs.set` | `canvas`, `values`, `board?` | inputs and layer status after the change |
| `inputs.trigger` | `canvas`, `input`, `board?` | layer status after the trigger |
| `activity.list` | `board?`, `since?` | `entries` oldest first, `cursor` |
| `look.check` | `path` | `ok`, `problems`, `unknownKeys` |

`board` is a board's name, file name or path, as `app.status` lists them. With
one board open it may be left out; with several, leaving it out is an error that
lists them. A `canvas` that matches nothing is an error that lists the canvas
ids. Every result about a board includes `board`.

- **app.status** `errors` lists each failed canvas, and the error lines among
  each canvas's last 5 log lines.
- **Status.** `status` is `loading`, `ready` or `failed` (with `error`). With
  `wait: true`, `canvas.spawn` and `canvas.reload` answer once the canvas is
  ready or failed, or after 10 s (still `loading`).
- **Dial values.** `dials.set` and `canvas.spawn`'s `dials` refuse a value of the
  wrong type (a string for a number dial, a colour without `#`, a choice that
  isn't an option) and change nothing. Numbers out of range are clamped.
- **Driven** means a state is setting the dial right now, as the Dials pane shows it.
  Setting a driven dial changes its base value, which shows once the state lets
  go; `dials.set` lists those under `driven`. Sets to a dial the designer is dragging
  wait for their release and come back under `deferred`.
- **Roll and reset.** A roll with no `dials` covers live, visible dials that are
  unlocked, not held by the designer, and not driven; named dials roll unless locked or
  held. A reset with no `dials` leaves locked dials alone; named locked dials are
  reset. Held dials never change. `skipped` maps each left-out dial to `locked`,
  `held` or `driven`.
- **Screenshots.** A given `path` must end in `.png` and may only replace a PNG.
  Without one, the file goes in `~/Library/Application Support/LayerThing/screenshots/`,
  which keeps the newest 20 per canvas.
- **Logs** are what the page wrote (`lt.log`, window errors) and the app's notes
  about it (load errors, a stopped navigation, a crash, a graph.json that can't be
  read), at most the last 100 lines per canvas.
- **Activity.** Each entry has `id`, `time`, `canvas`, `kind` (dials, roll,
  reset, spawn, close, move, resize, fileChange, failed, recovered), `summary`,
  and `who` (`designer` or `claude`; none for file changes and load results). Pass
  `cursor` back as `since` to get only newer entries. The designer's quick repeats
  merge into one entry, which can come back with the same `id` and a later time.
- **look.check** reads a look folder (or its `look.json`) and its `graph.json`
  without the app's canvases: decode errors and `LookValidator` problems go in
  `problems`, keys the reader ignores (often a misspelling) in `unknownKeys`.
  `layerthing check <folder>` does the same with no app running.

### Transport

The app listens on a Unix socket at
`~/Library/Application Support/LayerThing/control.sock`. One JSON object per line:

```
→ {"id": 1, "command": "dials.set", "params": {"canvas": "c1", "values": {"stripes": 30}}}
← {"id": 1, "ok": true, "result": {"values": {"stripes": 30}}}
← {"id": 2, "ok": false, "error": "No canvas c9. Canvases: c1, c2"}
```

`layerthing call <command> '<json>'` sends one command and prints the result.
`layerthing commands` lists the catalog (`--json` for the full catalog).
`layerthing check <folder>` checks a look folder without the app. `layerthing mcp`
is an MCP server on stdio: one tool per command (dots become underscores,
`dials_set`), schemas and tool annotations from the running app's catalog
(`app.commands`), or the CLI's own when the app isn't running. If the app isn't
running, a call starts it in the background with `open -g` (it never takes
focus): the app at `LAYERTHING_APP` if set, else the CODEX build in the source
tree the CLI was built in, else `cool.wizard.LayerThing`. It prints what it
started on stderr and waits up to 10 seconds for the socket.

Exit codes: 0 done, 1 the app answered with an error (or `check` found
problems), 2 usage, 3 LayerThing isn't running and couldn't be started, 4 no
answer in time, 5 connection refused or broken.

### Testing without a window

Agents test with nothing on the designer's screen:

```bash
open -g -j -n -a <build>/LayerThing.app board.layerthing \
  --args -LTHeadless YES -LTSocket /tmp/x.sock -ApplePersistenceIgnoreState YES
LAYERTHING_SOCKET=/tmp/x.sock layerthing call app.status
```

`-LTHeadless YES` hides the Dock icon and parks board windows offscreen,
transparent and click-through. `-LTSocket` gives the instance its own socket.
With `LAYERTHING_SOCKET` set, the CLI never launches an app. Check results with
`canvas.screenshot` and `states.get`, not window captures. Quit with `kill` on
the instance's pid.

## Words

One name per thing, in the UI, in docs and in new code. "Code" lists the names
in code today, older ones included; "not" lists words to stop using for it.

| Thing | Say | Code | Not |
|---|---|---|---|
| A `.layerthing` file and its tab | board, board file | `Board`, `BoardModel`, `BoardDocument` | board index, document |
| Naming a board in a command | board | the `board` param: a name, file name or path | board id |
| A named group of canvases on a board; one shows at a time | page | `PageSpec`, `pages`, `BoardModel.pageID` | A web page is "web page" or "the look's page" where the two could be confused |
| A board in the window's tab bar | tab | `NSWindow` tabbing | |
| One picture on the board | canvas | `CanvasSpec`, `CanvasModel`, `CanvasItem` | |
| A canvas's own name | name | `CanvasSpec.name` (not shown yet) | |
| What the app shows for a canvas | title | `CanvasModel.title`: the look's name, else the URL, else the id | |
| Making a canvas | add (Add Look…, Add Web Page…) | `canvas.spawn` command, Activity kind `spawn`, `BoardModel.add` | spawn, outside the command name |
| Removing a canvas | Close Canvas, close | `canvas.close`, `BoardModel.remove`, Activity kind `close` | delete, remove (Edit ▸ Delete and the Delete key stay as aliases) |
| One idea with its dials and outputs | look | `Look`, look.json | shader |
| One way to draw a look | output | `LookOutput`, `OutputKind` | renderer |
| The app's code that shows an output | host | `WebCanvasHost`, `MetalCanvasHost` | |
| A named value to fiddle | dial | `DialSpec` | param, slider, uniform |
| Where a roll lands | sweet spot | `sweet`: a range for numbers, a list for colours and choices | range |
| A canvas size | size preset | `SizePreset`, look.json `sizes` (old name `presets`) | preset alone |
| New values in the sweet spots | roll | `dials.roll`, `Dials.roll` | randomize, shuffle |
| Back to the defaults | reset | `dials.reset` | |
| A dial a roll and Reset leave alone | locked | `locked`, `dials.lock` | pinned |
| A dial the designer is dragging | held | `isHeld`, `held` in `skipped` | |
| A dial a state is setting right now | driven | `dialDrivers`, `driven` in replies | |
| A dial some state can set, setting it now or not | a dial a state can set | `drivenDials` (old name) | driven |
| Claude's set waiting for the designer to let go | deferred | `deferred` in the `dials.set` reply | |
| A transition is running | transitioning | `isMoving` (old name) | moving |
| A canvas being dragged | moving a canvas | `beginInteractiveMove`, `checkNotMoving` | |
| A separate state machine in a look | layer | `LayerSpec`, `layers` | Core Animation layers are "CA layer"; LayerThing is the app |
| What a dial, an input or an output is | type for dials, kind for inputs and outputs | `DialSpec.type`, `InputSpec.kind`, `LookOutput.kind` | |
| The right pane | Dials | `DialPanel` | inspector, panel (in the UI) |
| The left pane | sidebar; its list is Canvases | `CanvasSidebar` | |
| The pane under the board | drawer | `GraphDrawerController`, `toggleGraph:`, `isGraphShown`, `App/Sources/Graph/` (old names) | graph, for the pane |
| The drawer's tabs | Activity, Log | `DrawerTab` | |
| A canvas's nodes, shown in place of the board | graph | `BoardAreaController`, `GraphArea`, `toggleGraph:` | Graph tab, graph drawer |
| A look's node view | graph, from graph.json | `GraphSpec`, `GraphPane` | node editor (nothing runs it) |
| An ingredient a look pulls in | spice; all of them are the spice drawer | `Spices/` | library, snippet |
| The page-side script | bridge | `Bridge/layerthing.js`, `window.layerthing` | |
| Who changed something | The designer, Claude. The Activity tab shows the designer as "You" | `EditOrigin` `.designer`, `.claude`; `who` in Activity | the user, a person's name |
| Claude in undo names | "<Action> by Claude" ("Add Canvas by Claude") | `EditOrigin.undoName` | "Claude: …", "Claude's …" |
| Something wrong | error (`xmark.octagon.fill`, red), warning (`exclamationmark.triangle.fill`, multicolor) | `ProblemSymbol` | |

## Identity

Bundle id `cool.wizard.LayerThing`. Board document type: extension `layerthing`,
UTI `cool.wizard.layerthing.board`. macOS 26 or later, Apple silicon. Not sandboxed:
it reads concept folders anywhere and serves a local socket. Agent builds (any
`AGENT_NAME` but `CODEX`) are `cool.wizard.LayerThing.agent` and claim no
documents, so they never open a board in place of the designer's app.
