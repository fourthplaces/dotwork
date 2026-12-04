# How LayerThing is built

A map for someone reading the code for the first time. [SCOPE.md](SCOPE.md) says
what the app is for, [CONTRACT.md](CONTRACT.md) owns every format and command,
and this page says where things live in the code and why.

## The idea in one paragraph

A designer and Claude develop a **look** together. A look is a folder: a
`look.json` that names its dials, states and inputs, plus the code that draws it.
The app puts looks on a **board** as **canvases**, each a live web page or a live
Metal renderer at its own size. The designer turns dials in the Dials pane; Claude
turns the same dials over a socket. The app never knows what is inside a canvas. It
knows the look's dials, and it hands values in.

## Three parts

| Part | What it is | Lines of Swift |
|---|---|---|
| `Engine/` | A Swift package with no UI: the formats, dial maths, the state machine, the Metal source builder, the command catalog, the socket, the CLI and the MCP server | about 4,300 |
| `App/` | The Mac app: documents, the board, canvas hosts, the panes, and the handler that runs commands against a live board | about 12,600 |
| `Bridge/` | One JavaScript file put into every web canvas. In a plain browser it stands in for the app | one file |

`Spices/` is not code the app runs. It is a drawer of small shader and JS files a
look pulls in by name.

The split matters: everything in `Engine/` runs with no app. `layerthing check`,
`render` and `export` work from a terminal, and the engine's tests need no window.

## Engine

| File | Job |
|---|---|
| `Look.swift`, `Board.swift`, `Graph.swift` | The three file formats as Swift types. Unknown keys are kept and written back, so a newer file survives an older build |
| `Dials.swift` | Clamping, rolling inside sweet spots, colour parsing |
| `StateMachine.swift` | States, transitions, layers and blends. Pure: time and inputs in, dial values out. The bridge has a JS twin, and `Bridge/states.vectors.json` holds shared test vectors |
| `LookValidator.swift` | What `layerthing check` reports |
| `MetalSource.swift` | Builds the Metal source for a look: a fixed prelude, a generated `LTDials` struct, the spices, then the look's code |
| `Render.swift`, `Export.swift` | Draw a Metal look to a PNG with no window; write a look out so it runs with no app |
| `Commands.swift`, `CommandCatalog.swift` | Every command as typed JSON, with its description. One list feeds the CLI, the MCP tools and the docs |
| `ControlServer.swift`, `ControlClient.swift`, `UnixSocket.swift` | The app listens on a Unix socket; the CLI and MCP server are clients |
| `MCPServer.swift` | MCP over stdin and stdout, one tool per command |

## App

| Folder | Job |
|---|---|
| `App/` | `NSDocument` per board, the window controller, menus, toolbar, Settings |
| `Model/` | `BoardModel` and `CanvasModel`, both `@Observable`. All edits go through them, with undo and the Activity log |
| `Board/` | The board: an AppKit view where each canvas is one layer. Pan and zoom move layers without redrawing them. `FreezePolicy` decides which canvases stay live |
| `Canvas/` | `MetalCanvasHost` and `WebCanvasHost`, the two ways a canvas draws. `LookWatcher` reloads on file changes. `LookSchemeHandler` serves a look's files to its page from one origin |
| `Commands/` | `AppCommandHandler` runs engine commands against the live models |
| `Panel/` | The Dials pane (AppKit) |
| `Sidebar/`, `Drawer/` | Pages and canvases; Activity, Log and the graph (SwiftUI today, moving to AppKit) |

### How a change travels

1. A slider moves, or Claude sends `dials.set`.
2. Both call the same method on `CanvasModel`, tagged with who did it
   (`EditOrigin.designer` or `.claude`).
3. The model clamps the value, registers undo, and adds an Activity entry.
4. The canvas host sees the change and pushes it to the look: a uniform buffer for
   Metal, a message through the bridge for a page.
5. Each view that shows the value updates itself. Views watch the model with
   Observation (`track` in `Board/Track.swift`); nothing is pushed to them.

Menus call the model directly. The socket goes through `AppCommandHandler`. Both end
in the same model methods, so the designer and Claude can never do different things.

### Two people at once

The model carries the rules for sharing a board. A dial the designer is dragging
holds Claude's value until release. Claude's edits get their own undo steps, named
"<Action> by Claude". Claude never takes the selection or the view unless asked.
Agent builds use a different bundle id and their own socket, so an agent testing
the app never touches the designer's copy.

## The three seams

These are the contracts worth reviewing. Each is specified in CONTRACT.md.

| Seam | Between | Shape |
|---|---|---|
| The look folder | The app and a look's author | `look.json`: dials (type, range, default, sweet spot, cost), states, inputs, outputs. The app writes board files only; it never writes a look |
| The drawing interface | The app and a look's code | **Metal:** one fragment function, `LTFrame` and `LTDials` buffers, one `float4` per dial. **Web:** `window.layerthing`, with dials, size, states, spices and `ready`/`frame` |
| The commands | The app and Claude | Typed JSON over a Unix socket, the same list as CLI and MCP. Reads are side-effect free; edits are undoable and logged |

## What the app does not do, on purpose

- It does not own what is inside a canvas. There is no node tree, no scene, no
  shared renderer. A look is a program.
- It ships no finished shaders. Spices are ingredients; looks live outside the repo.
- It does not write `look.json` or `graph.json`. The graph is a view the look
  describes and the app draws.
- It has no network service. Everything is local files and one local socket.

## What a redesign must keep

A note from the designer for anyone reviewing the contract or proposing a new
core. In his words: resist abstracting too much. LayerThing needs access to
machine-learning models that run on the Mac, and it should not be ported to web
technology alone, which could not reach them.

What that rules in and out:

- **It stays a native Mac app.** Web canvases are one kind of canvas. They are not
  the platform. A design that only works if everything is a web page is out.
- **Native canvases stay first class.** Metal looks, and anything else that needs
  the machine: Core ML and Vision models on device, the GPU directly, local files
  and local weights. The planned "eye" (craft checks, a taste model trained on the
  designer's own choices, cutouts and masks for image inputs) runs on these.
- **Abstract only what has been needed twice.** A look is open code today, and that
  is why four very different looks exist. A node language or an owned scene tree
  has to earn its place against that. Every added layer is one more thing a new
  idea must fit inside before anyone can try it.
- **It is a workshop, not a page builder.** The point is finding a look by making
  it, with the designer's hands on real dials and Claude beside them. It is not a
  tool for laying out web pages, and it should not grow into one.

A good change makes the contracts smaller or clearer. A change that makes the
app know more about what is inside a canvas needs a strong reason.

## Where the design is thin

Said plainly, so a review starts in the right places. Details are in
[../ROADMAP.md](../ROADMAP.md) and [LOOKDEV.md](LOOKDEV.md).

- **No composition.** A look cannot use another look. Reuse is spices, which are
  pasted text.
- **Three copies of every shader helper.** Metal, GLSL and WGSL are written by hand
  and no test holds them to the same pixels.
- **No image inputs for Metal.** A Metal look cannot take a photo.
- **Web looks keep their own clock.** Only Metal looks get time from the app.
- **Each web look sets up WebGL itself.** There is no shared web host for a shader.
- **The graph is a description, not the source.** `graph.json` is written beside the
  code and nothing checks that they agree.
