# Living Use Cases — Dotwork

> Code-free demand ledger for `fourthplaces/dotwork` (`[PROPOSED — confirm]`).

| ID | Lifecycle | Neutral Scenario (Situation → Need → Unacceptable Outcome) | Fit Today | Evidence / Contract |
|---|---|---|---|---|
| `UC-01` | `LIVE` | Designer/agent authors `.pc` UI + tokens and compiles to HTML/DOM (`pc-dom`), SwiftUI 6, and Jetpack Compose → pixel/token parity with zero cascade bugs → target bleed into `paperclip` or broken `.pc` grammar | `NATURAL` | `scripts/check-walls.mjs` (Walls 1–27), `82ef3a5e` |
| `UC-02` | `LIVE` | Author drops in a new custom engine (Lottie, shaders, Brushwork, 3D) under `engines/<name>/` → Studio loads, inspects, and exports it via `schema.json` + `stage-protocol` with zero Rust/Studio core edits → hardcoding `if engine == ...` inside core | `NATURAL` | `docs/ENGINE_SPEC.md`, `@dotwork/stage-protocol` |
| `UC-03` | `LIVE` | Portable GPU / `.dotwork` bundle plays across WebGPU/WebGL2, Apple Metal (zero WebKit), and Android → 4-platform golden parity with `<1 MB` `pkg-player` WASM → pulling `wgpu`/`naga`/`std::fs` into runtime or regressing WASM size | `NATURAL` | `82ef3a5e`, `AGENTS.md` |
| `UC-04` | `EMERGED` | Human clicks any layer (including imported assets), triggers inline prompt, or compares 3 live visual variations side-by-side → fast "Direct + Dial" flow with `var(...)` token preservation → flat 20-knob walls or raw hex flattening | `GAP` | `docs/dotwork-product-blueprint.md` §4 |
| `UC-05` | `HORIZON` | Multiplayer real-time visual direction across human + AI collaborators → conflict-safe AST edits & presence → race-corrupted `.pc` files | `GAP` | `docs/multiplayer-studio-blueprint.md` |
| `UC-06` | `REFUSED` | Building After Effects dopesheets/keyframe-curve editors, 50-tool manual vector chrome, or `useState`/`useReducer` inside Studio/Designer shells → violates Direct+Dial Edge & Tinkertank boundary | `N/A` | `PROJECT.md` §1, `AGENTS.md` Rule 6 |
