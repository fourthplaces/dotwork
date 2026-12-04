# The spice drawer

Basic ingredients a look pulls in by name. Each file starts with a comment
saying what it gives, the inputs it is safe for, and its function names;
every function carries the spice's name as a prefix. See docs/CONTRACT.md,
"Spice drawer".

| Spice | Metal | GLSL | WGSL | JS | What |
|---|---|---|---|---|---|
| hash | yes | yes | yes | | Random numbers from positions and whole-number cells |
| noise | yes | yes | yes | | Value and gradient noise, fbm, ridges, warp, and cell-hash versions for big inputs. Needs hash |
| color | yes | yes | yes | | sRGB and linear, OKLab, luminance |
| halftone | yes | yes | yes | | Round, cosine and line screens, dot gain |
| dither | yes | yes | yes | | Bayer 4 and 8, interleaved gradient noise, quantizing |
| blend | yes | yes | yes | | The standard blend modes (as in CSS), straight-alpha compositing |
| paper | yes | yes | yes | | Fibre, tooth, flecks and grain of a sheet, with its tuning as parameters. Needs hash and noise |
| rng | | | | yes | Seeded random streams per purpose, and a seed's four Metal floats |

A Metal look lists spices by name in its output's `spices` and the app pastes
them in. A web page asks the bridge: `await layerthing.spice("glsl/hash.glsl")`
gives the source text, `layerthing.spiceURL("js/rng.js")` an address to
`import()`. A copy at `<look>/spices/<lang>/<file>` wins over the drawer, in the
app and in a browser.

GLSL files are GLSL ES 3.00 (WebGL2) and need `precision highp float;`; the
integer hashes also need `precision highp int;`.

WGSL files are for WebGPU, pasted in the same order as the Metal ones. WGSL has
no default arguments or overloads, so `paper_stock` and `paper_sheet` take
every parameter; `wgsl/paper.wgsl` lists the values the Metal defaults use.

## What is checked

- Metal: the engine tests compile the Metal spices (`make test`), and Riso
  Dots compiles hash, noise, paper and color whenever it opens.
- GLSL: `glsl/check.html` compiles and links every GLSL file in WebGL2,
  calling each function. Serve the repo (`python3 -m http.server`) and open
  `/libs/spices/glsl/check.html`. It is not part of `make test`.
- WGSL: `wgsl/check.html` does the same in WebGPU: it compiles every WGSL
  file with a fragment shader that calls each function and builds a render
  pipeline. Open `/libs/spices/wgsl/check.html` the same way, in a browser with
  WebGPU. It passed in headless Chrome 158 on 2026-12-01. It is not part of
  `make test`.
- JS: `js/rng.test.js` checks `rng_seedFloats` against the engine's test
  vectors. Run it with macOS's JavaScriptCore:
  `/System/Library/Frameworks/JavaScriptCore.framework/Versions/Current/Helpers/jsc -m libs/spices/js/rng.test.js`.
  It is not part of `make test`.

## What is not checked

- That a Metal spice and its GLSL and WGSL twins draw the same pixels. They
  share names and formulas line for line, but GPUs, compilers and fast maths
  differ in the last bits, and no standing test compares their output. Once,
  on 2026-12-01, a throwaway page ran every WGSL function against its GLSL
  twin in headless Chrome on an Apple GPU, 256 inputs each: the largest
  difference was 3e-5.
- The safe input ranges in each file's comment. They were measured once, on
  Apple GPUs with the Metal files, and no test holds them.
