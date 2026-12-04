# Dotwork

Visual particle & GPU shader designer with natural spring-based transitions, live multi-canvas boards, and local project storage.

## Workspace layout

| Path | Description |
| --- | --- |
| `designers/dotwork-web/app` | Dotwork Studio (`@dotwork/studio`) — domain-organized visual designer UI. |
| `designers/dotwork-web/ui` | Pure React UI kit and styling (`@dotwork/ui`). |
| `libs/machine` | Deterministic state-machine runtime (`@dotwork/machine`). |
| `libs/stage-protocol` | Zero-dependency engine/stage wire contract (`@dotwork/stage-protocol`). |
| `libs/particle-shapes` | Standalone WebGL2 Brushwork particle & painterly engine (`@dotwork/particle-shapes`). |
| `libs/particle-host` | Stage host adapter over `particle-shapes` (`@dotwork/particle-host`). |
| `libs/render-host` | WGSL / WebGL2 Render Module runtime & embed (`@dotwork/render-host`). |
| `libs/rust/dotwork-brushwork` | Native Rust / wgpu Metal Brushwork sandbox; the shared Rust workspace follows in Phase 1. |
| `designers/layerthing-macos/` | Native AppKit / Metal / WebKit LayerThing app, temporarily retaining its Swift engine baseline. |
| `libs/bridge/` and `libs/spices/` | Shared LayerThing web bridge, state vectors, and shader ingredients. |
| `examples/` | Five shared LayerThing looks and example boards. |
| `server/` | Zero-dependency Python local backend for projects, studio state, notes, and layered image decomposition. |
| `scripts/check-walls.mjs` | Architectural boundary checker (walls 1–14). |
| `docs/dotwork-transitions-and-natural-motion.md` | Canonical transitions & natural motion specification. |

## Running locally

```bash
pnpm install
```

Start the local project & API server in one terminal:

```bash
pnpm server
```

Start the Studio UI in another terminal:

```bash
pnpm dev
```

Open http://localhost:5185/.

## Local design projects (gitignored)

Personal design files, books, sketches, references, and studio workspace state are stored locally in `projects/` (ignored by Git) — never committed to the repository.

Set `DOTWORK_PROJECTS_DIR=/path/to/your/projects` to point the local server at any folder on your machine.

- `projects/packs/<pack-id>/` — Self-contained project packs with a `pack.json` manifest.
- `projects/custom/<id>.dotwork.json` — Individual custom design files saved from the Designer.
- `projects/.workspace/` — Studio state (`studio-state.json`), notes (`gallery-notes.json`), uploaded sources (`studio-sources/`), references (`references/`), escalations (`escalations.json`), and cached image layers (`layered-cache/`).

## Verification

```bash
pnpm check:dotwork
```

For the native macOS baseline (macOS 26, Xcode with Swift 6.2, and XcodeGen):

```bash
brew install xcodegen
AGENT_NAME=dotwork make -C designers/layerthing-macos agent-verify
```

App tests are hostless. Agent builds use `cool.wizard.LayerThing.agent` and claim no documents.
Never launch or replace the designer's running build. Any app smoke test must use a copied
board in `/tmp/lt-dotwork/`, `-LTHeadless YES -LTSocket /tmp/lt-dotwork/x.sock
-ApplePersistenceIgnoreState YES`, and `LAYERTHING_SOCKET=/tmp/lt-dotwork/x.sock`;
kill only that test PID and remove the temporary directory afterward.

The phased shared-core migration is specified in
[the unified engine plan](docs/unified-engine-and-designers-plan.md).
[LayerThing import notes](designers/layerthing-macos/docs/DOTWORK-IMPORT.md) record
its upstream revision and the Phase 0 adaptation. The WASM binaries and Swift engine
remain the existing baselines until their planned Rust replacements pass parity gates.
