# The Spice Drawer (`libs/spices/`)

Single-source reusable shader and RNG libraries pulled in by name (`dw::<name>`; legacy `lt::<name>` remains supported as a deprecated alias for existing `.dotwork` skins).

All GPU spices are authored **once in WGSL** under `libs/spices/wgsl/` and compiled automatically by `dotwork-compiler` via Naga into Metal MSL 2.4, GLSL ES 3.00, SPIR-V, and canonical WGSL. Legacy hand-maintained `glsl/` and `metal/` duplicates were retired in Wave 1.

| Spice | Target | Path | Purpose |
| --- | --- | --- | --- |
| `hash` | WGSL → MSL / GLSL / SPIR-V | `wgsl/hash.wgsl` | Deterministic hash functions from positions and integer cells |
| `noise` | WGSL → MSL / GLSL / SPIR-V | `wgsl/noise.wgsl` | Value & gradient noise, fbm, ridges, domain warp (requires `hash`) |
| `color` | WGSL → MSL / GLSL / SPIR-V | `wgsl/color.wgsl` | sRGB ↔ linear conversion, OKLab, luminance |
| `halftone` | WGSL → MSL / GLSL / SPIR-V | `wgsl/halftone.wgsl` | Round, cosine, and line halftone screens with dot gain |
| `dither` | WGSL → MSL / GLSL / SPIR-V | `wgsl/dither.wgsl` | Bayer 4×4 / 8×8, interleaved gradient noise, quantization |
| `blend` | WGSL → MSL / GLSL / SPIR-V | `wgsl/blend.wgsl` | Standard blend modes and straight/premultiplied alpha compositing |
| `paper` | WGSL → MSL / GLSL / SPIR-V | `wgsl/paper.wgsl` | Cold-press fiber, tooth, flecks, and paper grain (requires `hash`, `noise`) |
| `rng` | JS / JavaScriptCore | `js/rng.js` | Deterministic Mulberry32 PRNG streams shared bit-exact across Web and Apple `JavaScriptCore` |

## Verification

- WGSL spices are linked, validated, and compiled to MSL 2.4, GLSL ES 3.00, and SPIR-V in `dotwork-compiler`'s test suite (`RUSTC_WRAPPER='' cargo test --manifest-path libs/rust/Cargo.toml -p dotwork-compiler`).
- Deterministic Mulberry32 parity between Node and macOS `JSC_useJIT=false jsc` is verified in `libs/code-runtime/test/defineGpuEngine.test.ts` and `libs/spices/js/rng.test.js`.
