# Dotwork

Visual particle & GPU shader designer with natural spring-based transitions, live multi-canvas boards, and local project storage.

## LayerThing for macOS

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="designers/layerthing-macos/docs/images/designer-dark.webp">
  <img src="designers/layerthing-macos/docs/images/designer-light.webp" alt="The Currents artwork open in LayerThing, with three canvases listed on the left and the Dials inspector on the right.">
</picture>

[Open the Currents demo and build the Mac app](designers/layerthing-macos/README.md).

## Workspace layout

| Path | Description |
| --- | --- |
| `apps/dotwork` | Dotwork Studio (`@dotwork/studio`) — domain-organized visual designer UI. |
| [designers/layerthing-macos](designers/layerthing-macos/) | LayerThing's native macOS designer and command-line tool. |
| [blueprint/layerthing](blueprint/layerthing/) | Pinned LayerThing behavior, original acceptance tests, sample boards, and UI checksums. |
| `packages/dotwork-ui` | Pure React UI kit and styling (`@dotwork/ui`). |
| `packages/machine` | Deterministic state-machine runtime (`@dotwork/machine`). |
| `packages/stage-protocol` | Zero-dependency engine/stage wire contract (`@dotwork/stage-protocol`). |
| `packages/particle-shapes` | Standalone WebGL2 particle & painterly engine (`@dotwork/particle-shapes`). |
| `packages/particle-host` | Stage host adapter over `particle-shapes` (`@dotwork/particle-host`). |
| `packages/render-host` | WGSL / WebGL2 Render Module runtime & embed (`@dotwork/render-host`). |
| `crates/dotwork-painterly` | Native Rust / wgpu Metal painterly renderer prototype. |
| `server/` | Zero-dependency Python local backend for projects, studio state, notes, and layered image decomposition. |
| `scripts/check-walls.mjs` | Architectural boundary checker (walls 1–12). |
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
