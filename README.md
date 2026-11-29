# Dotwork

A platform for stories told with particle pictures: a particle engine that stands on its own, a
Studio where stories are written and directed, a Reader that plays them, and a glue layer that ties a
story's words to the engine (a word, the end of a paragraph, any moment of the reading can set what
the picture does).

Everything on screen is dots: no solid paint, no surfaces. Motion is formula-based, so any moment can
be scrubbed to, and any state can be reached from any other.

## What is here

| Path | What it is |
| --- | --- |
| `packages/particle-engine` | The engine. Holds things made of dots, their states, and the changes between them; paints them on the graphics card or the processor. Start with its README. |
| `packages/particle-shapes` | A fork of the engine that goes past its first rules: shapes said in words (galaxy, torus knot, earth, maple...), per-dot flows, shapes by sums, glow and styles. See its FORK.md. |
| `packages/particle-glue` | Ties a story to the engine: which state stands at each word. |
| `packages/particles`, `packages/stage` | The earlier picture and its stage, used by the Reader today. |
| `packages/particle-game` | The older engine, set aside but kept playing. |
| `packages/content`, `packages/score`, `packages/importer` | The page format, the cue score, and the PDF/sketch importer. |
| `apps/studio` | The Studio: organize collections and pages, write, mark words, talk with the AI companion. |
| `apps/reader` | The Reader: the public site that plays a story. |
| `apps/server` | Postgres and the GraphQL API. Seeds a small neutral sample library. |
| `playground/` | Every experiment and trial in one place: engine demos, 3D sketches, transition labs. See its README. |
| `docs/` | The engine's design, its plans and decisions. Start with `docs/README.md`. |

## Running it

With Docker:

```
docker compose up
```

Or with Node 22 or newer and pnpm:

```
pnpm install
pnpm dev
```

- the Reader is at http://localhost:5173
- the Studio is at http://localhost:5174
- the API is at http://localhost:4000/graphql

To turn on the AI companion, copy `.env.example` to `.env` and put your Anthropic API key in it.

The playground: `python3 playground/demos/serve.py`, then http://localhost:8641/.

## Tests

- `pnpm test`: the apps and the content packages.
- `pnpm test:engine`: the engine.
- `pnpm test:shapes`: the shapes fork.
- `pnpm test:glue`: the glue.
- `pnpm e2e path/to/export.pdf`: drives a real browser through the Studio and Reader.
