# LayerThing for agents

A Mac app for developing looks with Claude: canvases on a board, dials in the Dials pane, a
control socket and MCP for Claude. Start with `README.md`, then `docs/SCOPE.md` and `docs/CONTRACT.md`.

## Source and material

Source (edit, build, test): `App/`, `Engine/`, `../../libs/bridge/`, `../../libs/spices/`, `../../examples/`, `docs/`,
plus `Makefile`, `project.yml`, `scripts/`.

Local only, not in git (read only unless the designer asks): `plans/`, `mocks/`, `checkpoints/`,
`quarantine/`, `agents/` (agent names and worktrees), `build/`.

Looks are not developed here. Look work and raw material live in their own folder outside this
repo; `../../examples/` holds only five small looks that show the app and feed the tests.

`LayerThing.xcodeproj` is generated from `project.yml`; edit the spec, never the project.

## Building

| Target | What it does |
|---|---|
| `make build` | Generates the project, builds the release `layerthing` CLI, builds the app |
| `make test` | App tests (`App/Tests/`, hostless, launches nothing) and the engine suite (`Engine/Tests/`) |
| `make cli` | Only the release CLI (`Engine/.build/release/layerthing`, what `.mcp.json` runs) |
| `make engine-test` | Only the engine suite |
| `make agent-verify` | `build`, then `test` |

Always set `AGENT_NAME` to your own name: `AGENT_NAME=<you> make build`. Never use `CODEX`:
that is the designer's own build, and `make run` replaces a running copy of it. Any other name builds
`cool.wizard.LayerThing.agent`, which claims no documents, so it never passes for their app.

New tests use Swift Testing (`import Testing`, `@Test`, `#expect`).

## Never touch the designer's app

The designer's LayerThing is usually running. Never quit or relaunch it, never talk to its socket,
never take focus, never capture the screen. Prefer tests over launching. If you must run the
app, run your own build headless on a copy of a board in `/tmp/lt-<you>/`:

```bash
open -g -j -n -a <your build>/LayerThing.app <board> --args \
  -LTHeadless YES -LTSocket /tmp/lt-<you>/x.sock -ApplePersistenceIgnoreState YES
LAYERTHING_SOCKET=/tmp/lt-<you>/x.sock Engine/.build/release/layerthing call app.status '{}'
```

Then kill that process by pid and delete `/tmp/lt-<you>/`.

## Formats

`docs/CONTRACT.md` owns every format (board, look.json, graph.json, the bridge, the Metal
calling convention, the commands). Change it in the same commit as the code. Old files stay
readable: a new key is optional, a renamed key keeps its old name as an alias on read.

The app writes board files only. It never writes `look.json` or `graph.json`.
The app ships ingredients (spices), never finished shaders.

## Words and rules

- One name per thing: use the word list in `docs/CONTRACT.md` ("Words").
- Removing a canvas is "Close Canvas" in every string and accessibility action. Edit > Delete
  and the Delete key stay as the standard alias.
- Problem symbols: error `xmark.octagon.fill` in red; warning `exclamationmark.triangle.fill`
  with multicolor rendering.
- Claude in undo names: "<Action> by Claude" ("Add Canvas by Claude"). Never "Claude: ..." or
  "Claude's ...".
- Rolling with no dial list covers dials that are unlocked, not held by the designer, and not being
  set by a state right now, for the designer and Claude alike. Claude's reply lists the rest under
  `skipped`.
- Reset by Claude leaves locked dials alone unless Claude names them.
- Claude's set to a dial the designer is dragging waits and lands on release. Only the designer changes that.
- The graph is not in the drawer: Option-Command-G shows the selected canvas's graph in place of
  the board, and again brings the board back.
- Drawer keys: Option-Command-A Activity, Option-Command-L Log; the key of the showing tab
  closes the drawer. Show/Hide Drawer is Shift-Command-Y.
- Zoom steps for Command-plus and Command-minus: 2, 5, 10, 25, 33, 50, 67, 100, 150, 200, 300,
  400, 600, 800 percent; step to the next entry strictly above or below.
