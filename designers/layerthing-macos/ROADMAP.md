# Roadmap

What is still to do, to decide, or to consider. One list, so nothing lives only in
someone's head. Written 2026-12-03. Items carried over from older lists are marked
"not rechecked": they were true when written and nobody has confirmed them since.

## In progress

**Moving the chrome from SwiftUI to AppKit.** The SwiftUI panes dropped frames while
scrolling. The board was always AppKit.

| Pane | State |
|---|---|
| Dials | AppKit. Smooth scrolling still to be confirmed in a real window |
| Sidebar (pages over canvases) | SwiftUI |
| Drawer (Activity, Log) | SwiftUI |
| Graph | SwiftUI. Goes last: it then reuses the AppKit dial row and the old SwiftUI row is deleted |
| Settings window | SwiftUI |

If the Dials pane still drops frames in AppKit, the cause is elsewhere. Next suspect:
web canvases share the main thread with the chrome.

## Next, no design question in the way

| What | Note |
|---|---|
| Units on a dial's value | A `unit` key on dials ("lpi", "mm", "°") shown after the number |
| GPU time per canvas | The board already measures it; show it beside the size in the Dials header |
| Swap width and height | One button beside the size pop-up; gives landscape paper for every preset |
| Reopen boards at launch | Today the app starts with the Open panel |
| Text dial and font dial | New dial types; needs a line in CONTRACT.md |
| Drop a look folder on the board | Same as Add Look…, with a drop ring |
| Menu dump for tests | An env var that prints every menu with its keys |
| Page changes in the Activity log | Adding, renaming and showing a page are not logged |
| Zoom keys with the graph showing | With focus in the sidebar, Command-plus and Command-minus zoom the hidden board |
| A click inside a web canvas | The page's `input` message should fire the look's input (not rechecked) |
| State machine test vectors | An engine test that checks `StateMachine` against `Bridge/states.vectors.json` (not rechecked) |

## The graph as a way to follow along

The graph is a view an agent writes so the designer can see what a look is doing:
its steps, what flows between them, and which dials belong to which step. Nothing
runs it. These ideas make that view more useful without making the app own what is
inside a canvas. They come from looking at node-based shader editors.

| What | Note | Size |
|---|---|---|
| A graph for every look | `layerthing check` warns when a look has no `graph.json`, or a visible dial sits on no node. Claude writes the graph as part of writing the look | Small |
| Say what flows on each wire | Wire labels exist and are optional. Ask for them, in plain words ("coverage", "dots") | Small |
| Show the built source | A menu item and a command that show the full shader the app compiled: the prelude, the generated dials struct, each spice, then the look. Today only a compile error reveals it | Small |
| A value on each node | Show each dial's current value on its node at a glance, and mark the ones a state is setting | Small |
| A picture on each node | Each node shows a small picture of the look up to that step. Needs a look to draw named stages, which roots-art also asks for | Needs design |
| Click a node to see its step | Selecting a node shows that stage on the canvas, full size | Needs design, same as above |
| Nodes the size of a spice | Real wires between chunks of open code, with the app writing the glue. This is the composition question under "Inside a canvas", and it waits for review | Large |

Decided against: nodes the size of one maths operation (add, multiply, smoothstep).
That is a programming language drawn as boxes. A look of a few hundred lines becomes
hundreds of nodes, and an agent writes and reads text better than it places boxes.

## Needs a design pick first

Mocks exist for the first seven; none has a pick yet.

| What | Why it waits |
|---|---|
| Canvas names | Mock, no pick |
| Welcome window, and a dashboard tab | Mock, no pick. The dashboard idea overlaps it |
| Interact mode (clicking into a canvas) | Mock, no pick |
| A dial held by a state | Mock, no pick |
| Fork and compare; compare with defaults | Mock, no pick |
| Roll history and bookmarks | Mock, no pick |
| Arrange canvases | Mock, no pick |
| Keep and kill on a roll | A new idea (taste). Where the buttons live is a design call |
| Overnight rolling that keeps the good ones | Needs keep and kill first |
| Control sweep: one dial stepped across a row of canvases | Pages make it cheap; how it is asked for is a design call |
| Tabs in the title bar | Native tabs sit under the toolbar. A title-bar strip means one window owning many documents |
| Hold Space to hide the chrome | Space already pans the board |
| Drop an image on a canvas | Needs image inputs first |

## Asked for by look development

[docs/LOOKDEV.md](docs/LOOKDEV.md) lists what building real looks has asked of the app: image
inputs for Metal, text and font dials, a reference image on the board, one clock for web looks,
`board.new`, keeping tuned values as defaults, cropped screenshots, and more. None is built.

## Inside a canvas: waiting for review

These change what a look is, so they wait for a design review before any code.

| Question | Where it stands |
|---|---|
| One look using another as a part | Not possible today. The only reuse inside a look is spices, which are files of functions pasted in by name. Until this exists, an ingredient is a whole look |
| The ingredient format | Provisional: a look folder plus a release number, a changelog and a provenance note. See [docs/SYSTEM.md](docs/SYSTEM.md) |
| Write a shader once | Every spice exists three times by hand (Metal, GLSL, WGSL), and no test holds the copies to the same pixels. Candidate: WGSL as the source, translated to Metal and WebGL2. Not tried on our code yet |
| Who owns what is inside a canvas | Today each canvas is its own program and the app knows only its dials. The other model is an app-owned tree of nodes drawn by one renderer. A middle version: the app owns layers, nodes and wires, and each node's inside stays open code |
| One shared render core | Looked at and not chosen for now: the Metal host is about 750 lines, and a shared core does not remove the shader translation problem. Worth another look if looks grow into scenes or the board holds thousands of canvases |
| Image inputs | `inputs` of kind `image` are parsed and not run. A Metal canvas binds no textures, so a look that finishes a photo only works as a web canvas |
| Bake | The `rebake` cost tier exists on dials; running a look's bake step does not |
| Approving a look in the app | Not built. Approval today is a decision made outside the app |
| Releasing into pantry | By hand with `layerthing export`. A release command is not built |

### What roots-art needs from an ingredient

Asks from the bulk side, from roots-art's `docs/CONTRACT.md`. None is settled.

| Ask | Today in `look.json` |
|---|---|
| A look renders at any width and height, and states its native size | A look lists size presets it likes. Nothing says it works at others |
| A stated scale, such as millimetres per pixel, so grain and dots keep their physical size | Nothing. Riso Dots does this itself with "print pixels" |
| A cost per render, for planning bulk runs | A cost word per dial (`live`, `rebake`). No number |
| Named image slots: photo, cutout, mask | `image` inputs are parsed and not run. Metal binds none |
| Every image slot can be empty, with a fallback | Not specified |
| Colour dials marked as ink slots, so a recipe can recolour without touching the look | Colour dials exist. Nothing marks one as an ink |
| The seed is a string and the only source of randomness | A `seed` dial is a string. Nothing stops a look using other randomness |
| Every dial value can be read back after a render, including ones the look rolled itself | The app reads back the values it set |
| Named presets of dial values for rolls to land on | Sweet spots per dial. No named sets |
| Named stages, each drawable | Nothing |
| A calibration flag for copies of one reference, which must never go on stories | Nothing |
| A headline slot, with the length range it handles | Nothing. Text is not a dial type yet |
| Image slots, each with a count, the kinds it takes (person, people, animal, object, scene), and whether it needs a clean cutout | `image` inputs have a name and nothing else |
| Optional slots, such as a dek or a credit | Nothing |

### Export, still open

From [docs/EXPORT.md](docs/EXPORT.md): one Metal file or a look plus its spices folder;
whether a host app takes the engine package for the state machine or fixed dial values;
exporting a canvas's current dials as the new defaults; and what a reference picture's
time should be. Not covered at all: image inputs, bakes, one file per layer, and
WebGL2, WebGPU and React outputs.

## Bigger pieces the old apps had and this one lacks

| Piece | What is missing |
|---|---|
| Taste | Keep and kill on a canvas, logged with its dial values, so rolls can lean toward what was kept |
| A layered document | Rendering a look flat or one file per layer, with a manifest |
| Images in, with provenance | Image slots stored by content hash, often with a subject mask |
| Timing | Each canvas's GPU time shown beside it; estimates for phones |
| Fonts and type | Listing installed families and files, for looks that set type |

## Spice candidates

Techniques that are not in the drawer yet. Port one when a second look wants it.

| Candidate | What it would give |
|---|---|
| Ink films | Inks that darken and shift hue as they stack, past plain multiply |
| Torn and deckled edges | A rough edge as a distance field, for masks and paper borders |
| Distance shapes | Circle, box, polygon and segment distances for crisp shapes |
| Curves and point sets (JS) | Chaikin, resample, ribbon, roughen, Poisson disk, marching squares |
| Colour transfer and LUTs | `.cube` reading and trilinear lookup |
| Kuwahara and line integral convolution | Painterly smoothing and flow streaks for image inputs |

## Never seen on a real screen

Built and tested, and nobody has looked at them in a real window yet.

- The graph in place of the board, the Settings window, the Print sheet.
- Renaming and reordering pages, and scrubbing a dial's name.
- Freezing: the hand-off from a frozen picture back to a live page, pinch feel while
  frozen, and frozen pictures at large zoom (not rechecked).
- VoiceOver, hover highlight and the colour picker in the AppKit Dials pane.

## Small known gaps

- A canvas on a page that isn't showing can't be screenshot; Claude has to show the page first.
- Window frames are saved per board file, which means little now that boards share a window.
- "Page" means two things in the docs: a board's page and a web page. CONTRACT.md's word list says how to tell them apart.
- The Pages add button sits close to the sidebar's edge.

## Decided against

Kept here so they are not proposed again.

| Idea | Why |
|---|---|
| Send to another design app | No longer applies |
| Preset groups that insert finished pictures | The app ships ingredients, never finished work |
| A seed card | A seed is a dial, with its own roll, lock and Copy Value |
| A wildness slider, splices and mutations | That is node-graph rolling. This app rolls dials inside sweet spots |
| A custom Roll button style | The panel uses system controls |
| "Coming soon" rows | Empty promises in the UI |
| A library popover of saved graphs | Boards and pages are the library |
| Command-1 to Command-9 to pick a canvas | Command-0, 1 and 2 are zoom |
| The whole UI in a web view | Settled: the chrome is native, only canvases are web |
| One WebGPU canvas for the whole board | WebKit can't paint live DOM into it, Metal can't paint into it, and one page lets one look break the rest |
