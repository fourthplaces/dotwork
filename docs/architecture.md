# Architecture

First agreed 2026-11-19 and revised the same day when the author chose Postgres and GraphQL. This says how the code is organized and how the parts talk to each other. The screens are in [studio.md](studio.md); the order of work is in [plan.md](plan.md).

## Decisions

| Decision | Choice | Why |
| --- | --- | --- |
| Repository | One monorepo, pnpm workspaces | The Reader and the Studio share the particle code and the page format. |
| Language | TypeScript everywhere, on Node | One language across server, Studio and Reader. |
| Database | Postgres | The author's choice. |
| API | GraphQL, one endpoint (`/graphql`) | The author's choice. The Reader and the Studio both use it. |
| Reader | Plain TypeScript and Three.js, built with Vite | One focused experience; no framework needed. |
| Studio | React with Vite | Drag and drop, an editor and a live preview are stateful enough to justify it. |
| Files | Behind one small storage interface: a folder on disk now, S3-style object storage when hosted | Nothing needs an account to run locally; the database only ever holds a file's key. |
| PDF reading | `pdfjs-dist` with `@napi-rs/canvas`, in Node | The tablet's PDFs carry real text, so no handwriting recognition is needed. Both libraries are permissively licensed and need nothing installed on the machine. |
| Running it | Docker Compose | One command starts Postgres, the server, the Reader and the Studio. |
| Rust | Not used | Nothing here is heavy to compute. |

An earlier plan had the server write static files for the Reader. That was dropped when GraphQL was chosen: the Reader now asks the server directly, so the server must be running wherever the Reader is hosted.

## Layout

```
apps/
  reader/      the public site                      http://localhost:5173
  studio/      the private admin app                http://localhost:5174
  server/      Postgres + GraphQL API               http://localhost:4000/graphql
packages/
  particles/   the Three.js particle engine: it draws
  stage/       the new player: one population of particles, sent between scenes and frames. Not yet used by the apps
  score/       what a particle picture is doing at any moment: pure, draws nothing, knows nothing of pages
  content/     the page format, and a small helper for asking the API
  importer/    PDF in, draft pages and sketches out
docs/
compose.yaml   db, and one app container running server, reader and studio
Dockerfile     the app container's image
```

Rules that keep this tidy:

- `particles` knows nothing about the Studio, the server or the network. It is given a cue and a canvas and it draws.
- `score` knows nothing about drawing, pages or recordings. Given a scene and a time it says what every value is. The engine, the server and the Reader all take their knowledge of knobs, steps and arrivals from it.
- `content` holds the page format once.
- The Reader imports `particles` and `content` only, and asks one question of the API: `library`.
- `importer` knows nothing about the database. It reads a PDF and hands back pages.

## What is stored

Postgres tables:

- **folder:** id, the folder it sits inside (if any), title, position, visible.
- **page:** id, folder, title, position, visible, lines (text and picture cue for each), the key of its recording, word timings, the history point readers see.
- **marker:** an animation a page's text refers to by a mark (`[words](~id)` or a line `[picture](~id)`): its scene, and whether the text refers to it now.
- **shape:** what a layer is made of: points, how they were made, from what. Never changed once written.
- **source:** an image kept with a marker: file key, where it came from, traced or reference, size.
- **message:** one line of a conversation, about a page or one of its markers.
- **import:** id, folder, file name, pages done, pages total, pages added, state. This drives the progress line.
- **revision:** a page's history. Each row is the whole page at one moment: its lines, the key of its recording, and each marker's place and scene. Rows are only ever added.
- **setting**, **migration.**

Markers, scenes, shapes and sources are described in [particles.md](particles.md).

Files (PDFs, sketches, recordings) are kept by key: `imports/…`, `sketches/…`, `audio/…`. They are served at `/files/<key>`.

A folder may sit inside another, one level deep: a top-level folder is a book and a folder inside it is a chapter. The server refuses anything deeper.

## Rules the server enforces

- **A page cannot be made visible without a recording.** Removing a page's recording hides it. The three pages the Reader began with are the one exception, kept visible so the Reader is not empty; this is to be confirmed.
- **Readers see a page only if it and its folder are both visible.**
- **A PDF dropped again skips pages whose title is already in that folder.**
- **Blank PDF pages are skipped.**

## The GraphQL API

- `library`: the home page, and each visible folder with its visible pages and their lines. The Reader's only question.
- `folders`: every folder with every page, drafts included. The Studio's main question.
- `imports`: imports that are running or just finished.
- Changes: create, rename, delete, hide and show folders and pages; put folders in an order; put pages into a folder in an order (which also moves a page between folders); import a PDF; attach or remove a recording.

There is no login. That is acceptable only while everything runs on the author's own machine. Before hosting, the Studio's changes must sit behind a login and the Reader must be limited to `library`.

## How a PDF becomes pages

Found by reading the author's 16-page example:

- The PDF carries real, typed text, so text is read directly. The first row of a page is its title.
- Rows are rejoined into paragraphs and split into sentences, one reading line each. Short rows that all stop early are treated as verse and keep the author's line breaks.
- The tablet's heading font drops joined letters ("Su ering"). A heading is mended when putting letters back makes a word the document uses elsewhere.
- Sketches are drawn strokes with no text. Each page is rendered, the places where text sits are covered, and whatever ink is left is cut out as a sketch. Two sketches on one page come out as two.
- Handwritten labels inside a sketch stay in the sketch image. The author will redraw without them.

On the example this gives 14 pages (one blank and one repeated title are skipped) and 4 sketches.

## Pictures (planned)

Every visual is converted to particles; nothing is shown as a plain image. The conversion has two layers:

1. **Trace.** The sketch is separated by colour and stroke, and particles are scattered along the strokes and inside the fills. Works on any drawing, with no AI.
2. **Director.** A vision model reads the sketch and the page's text and returns a description in the engine's own terms: which part is the field, which the sphere, which figures walk, and at which line each thing arrives. The engine draws from that description.

A page can hold several pictures. Each is a block in the text and is on screen until the next; the particles of one re-gather into the next.

The **companion** is where a picture is changed, and where the writing is questioned and researched: one chat in the editor. The server sends the model the page, its sketches, each picture's settings, the highlighted passage and the author's instructions, and offers it two tools: web search, and `change_picture`, which may set only a layer's motion, colour, size, brightness and density, and the picture's size, mist and line. The engine redraws from the changed description. New kinds of thing (a walking figure, an animal) are not something the model can add.

Set `ANTHROPIC_API_KEY` on the server to turn it on. `AI_MODEL` picks the model. `ANTHROPIC_BASE_URL` points it at a different address, which is how it is tested.

## Clips and social posting (planned)

- **Making a clip** is separate from posting it. Stills come from the picture as drawn in the Studio; reels are rendered with the recording.
- **Posting** takes a finished clip and a caption and hands them to one platform. Instagram is first; YouTube and TikTok sit behind the same small interface.

## How things stand in the code

- `packages/particles` and the Reader's `src/main.js` are still plain JavaScript, moved across from the first single-file Reader without rewriting. New code is TypeScript.
- Without Docker, `pnpm dev` runs everything with Postgres running inside the server process (PGlite) and files under `apps/server/data/`. This is also how the server was tested; it has not yet been run against a separate Postgres server.
- The page's text is stored as lines, each with its picture cue. The plan to store Markdown with picture blocks waits for the editor.

## Not decided

- Which speech service for word timings. (The AI is Anthropic's API, with the key held on the server.)
- Where it is hosted, the domain, and which object storage.
