# What look development has asked of the app

Looks are not in this repo. They are developed in a local folder that is never
pushed, on LayerThing's board. This page records what that work has pushed into
the app, the contract and the spice drawer, and what it is still asking for.

Read it with [CONTRACT.md](CONTRACT.md) (what exists) and
[../ROADMAP.md](../ROADMAP.md) (what is planned).

## The looks so far

| Look | Draws with | What it is |
|---|---|---|
| Riso Dots | Metal | A two-ink risograph print of a soft field: halftone screens, off register, on toothy paper |
| Flux | WebGL2 | Striped riso posters from one winding path, in four spot inks |
| Pop | WebGL2 | A grid of dots that open and shut. Small on purpose; it is `examples/pop` here |
| Flow Lines | WebGL2 plus DOM type | Flow lines on a tilted plane, parted by a ball. Built from a blank folder entirely through the MCP |
| Print processes | Metal and WebGL2 | In progress: a riso press, woodblock, inkjet, receipt and sticker finishes that take a photo |

## What each one pushed into the app

| From | What the app or contract gained |
|---|---|
| Riso Dots | The Metal calling convention: one `float4` per dial in `LTDials`, `LTFrame` for size and time, spices pasted by name with `#line` marks. States that drive hidden dials (the print "blooms" in on load). A blend layer driven by a scroll input. Sizes in print pixels, so every canvas size prints the same picture |
| Flux | Web canvases and the bridge. A page that declares its own dials (`declare`). Looks that run in a plain browser with the bridge standing in for the app: defaults, `?name=value`, a small panel. The web export |
| Pop | States run in a browser by the bridge. `lt.spice` and `lt.spiceURL`. The `tap` trigger through `lt.input` |
| Flow Lines | The command set proved out end to end: `look.check`, `canvas.spawn` with `wait`, `dials.set`, `canvas.screenshot` inline. File watching made the loop fast: ten rounds from blank folder to final picture. It also wrote the list of asks below |
| An earlier watercolour study | Cost tiers on dials (`live`, `rebake`) and the Bake primitive: some dials take seconds, so a roll skips them |
| The earlier apps (the parts bin) | Sweet spots and rolling inside them, locks, a seed as a dial, help text on a dial, scrubbing a number, pages, boards as tabs, paper sizes, the node view as something a look writes and the app only shows |

## Where each spice came from

A spice is extracted when a second look needs the same thing. The code is ours
except where a file's header credits someone else; those credits are gathered in
[../THIRD-PARTY.md](../THIRD-PARTY.md).

| Spice | From |
|---|---|
| `hash`, `noise` | The first spices, written with the engine. The float hashes are Dave Hoskins' "Hash without Sine" (MIT) |
| `paper` | An earlier overprint proof shader of ours. Flux and Riso Dots each carried a copy before it became a spice |
| `color` | Written with the engine: sRGB and linear, luminance, and Björn Ottosson's OKLab |
| `halftone`, `dither` | Pulled from the earlier apps' print shaders |
| `blend` | Ported from an earlier app's WGSL layer compositor |
| `rng` (JS) | roots-art's seeded random streams, so a seed gives the same four numbers on a page and in Metal |

Each exists in Metal, GLSL and WGSL, written three times by hand. That cost is
the reason "write a shader once" is on the roadmap.

## What look development is still asking for

From building Flow Lines and the print processes. Each is on the roadmap.

| Ask | Why it came up |
|---|---|
| Image inputs for Metal | A Metal look can't be given a photo, a reference picture or type. Flow Lines became a web look for this reason, and every photo finish needs it |
| A text dial and a font dial | Flow Lines' two lines of type are hard-coded in its page |
| Assets a look needs from outside the repo | A licensed font was copied in by hand. A look should name local-only assets and fail clearly when one is missing |
| A reference image on the board | Comparing against a reference meant screenshotting and reading two pictures by hand. Wanted: an image canvas, with an overlay or difference view |
| One clock for web looks | Metal looks get `LTFrame.time`. A page runs its own clock, so time can't be scrubbed or frozen and a moving look's screenshot isn't repeatable |
| `board.new` | `board.open` needs a file that exists |
| A state value meaning "the dial's own value" | A dial a state owns can't be tuned; the look needed a hidden dial as a workaround |
| Keep tuned values as the look's defaults | Nine tuned dials were copied into `look.json` by hand. This would be the one case where the app writes a look file, triggered by the designer |
| `region` and `scale` on `canvas.screenshot` | Judging fine shading needed a 3× crop |
| A clearer `inputs.trigger` reply | It names where a layer is going, not where it is. Wanted: `from`, `to`, `progress` |
| Source marks for web shaders | Spices are pasted into a JS string, so a GLSL error's line number is in the pasted whole. Metal looks already get `#line` marks |
| One look, more than one output | A Metal twin of a WebGL2 look is the same shader written again and kept in step by hand |
| A distance-shapes spice | Drawn shapes (drips, droplets) have nothing in the drawer to build on |
| A canvas that exists only on one Mac | A board can point at a local-only file, which fails on another checkout |

## What is headed for the pantry

Nothing has been released yet. The print processes are the first candidates.
[SYSTEM.md](SYSTEM.md) says what the pantry will hold and what it takes to get in.
