# LayerThing

Imported into Dotwork; see [import notes](docs/DOTWORK-IMPORT.md) for the shared resource paths and verification.

A Mac app for developing looks (shaders, type, raster and vector work) with
Claude. Many canvases sit on an endless board; each is a live web page or a
live Metal renderer at its own size. You turn dials in the Dials pane on the
right; Claude turns them over MCP. A finished look exports as a folder that
runs with no app.

Reading order for a review: [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) for how the app is
built, what a redesign must keep, and where its design is thin, [docs/SCOPE.md](docs/SCOPE.md) for what was agreed and why,
[docs/NOUNS.md](docs/NOUNS.md) for the shared nouns and the open contract questions (a draft),
[ROADMAP.md](ROADMAP.md) for what is still to do and to decide, and
[docs/CONTRACT.md](docs/CONTRACT.md) for the formats, the web bridge, the Metal
calling convention and the command list.

This repo is the app and its plumbing. Looks are developed in their own
folders outside it; the app opens a look from anywhere on disk.

## Where things live

Two published repos, one local repo, and two places that are never pushed. Each holds one
kind of thing. [docs/SYSTEM.md](docs/SYSTEM.md) is the long version: what each is for, how work
moves, and what the pantry will hold.

| Place | Holds | Never holds |
|---|---|---|
| **layerthing** (this repo) | The app, the engine, the web bridge, the CLI and MCP, and the spice drawer of basic primitives such as noise and hashes | Looks, ingredients, model weights |
| **pantry** (local for now, not published) | Approved ingredients, one folder each, with a release number. Filled from here; read by roots-art | Raw material, unlicensed code, model weights |
| **roots-art** | The press: it runs approved ingredients across many stories, and knows nothing about any one look. Pins a pantry commit | Look work, ingredient source, photos, renders |
| Look development (local, never pushed) | Looks in progress, raw material, study of other people's work, story photos, renders | |
| Model weights (local, never pushed) | One folder per model | Code |

How work moves: a look is developed outside the repos, on LayerThing's board. Once approved it is
released into pantry as a standalone export (`layerthing export`). roots-art reads pantry and never
writes to it.

Two words: a **spice** is a small shared function file a look pastes in by name, and ships with the
app. An **ingredient** is a whole approved look, bigger than a spice, versioned in pantry.

Not built yet: approving a look inside the app, a Metal canvas taking an image input, and one look
using another as a part. The ingredient format is provisional until that last one is designed.

## Build and run

```bash
make build    # the app, plus the release layerthing CLI
make run
make test     # the app tests (App/Tests) and the engine suite (Engine/Tests)
```

Needs macOS 26, Xcode and [XcodeGen](https://github.com/yonaskolb/XcodeGen).

Open `../../examples/examples.layerthing` to see five small looks on a board: web and
Metal, still and moving, shader and plain HTML. [examples/README.md](../../examples/README.md)
says what each one shows. `make build` also runs `make cli`, which builds the
`layerthing` command-line tool in release (`Engine/.build/release/layerthing`,
the path `.mcp.json` runs): `layerthing call <command> '<json>'` and
`layerthing mcp`. `make cli` builds only the CLI.

Agents: read [CLAUDE.md](CLAUDE.md) first.

| Folder | What's in it | Ships in the app? |
|---|---|---|
| `App/` | The Mac app: board, canvases, Dials pane, drawer, command handlers | Yes |
| `Engine/` | Formats, dial maths, Metal source builder, control socket, the `layerthing` CLI | Yes |
| `../../libs/bridge/` | `layerthing.js`, injected into every web canvas | Yes |
| `../../libs/spices/` | The spice drawer: basic ingredients such as noise and hashes, per language | Yes |
| `../../examples/` | Five small looks that show what the app does and feed the tests | Never |
| `docs/` | Scope, the contract, export, help, how the designer and Claude work together, and what look development has asked of the app | No |
