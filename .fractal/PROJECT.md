# Project Charter — Dotwork

> Canonical Height-1 entry point for `fourthplaces/dotwork`. **One authoritative home per fact:** link to `AGENTS.md`, `scripts/check-walls.mjs`, and `docs/ENGINE_SPEC.md` rather than duplicating them.

## 1. Problem, Edge & Bounds (IS / IS NOT)
- **What Dotwork IS:** An AI-directed, code-backed multi-engine visual studio and Paperclip (`.pc`) toolchain compiling one declarative language + design tokens into real production artifacts (`html`/React/`pc-dom`, SwiftUI 6, Jetpack Compose, Metal/WebGPU `.dotwork` bundles, `portable-gpu`, `dotwork/brushwork`, and pluggable `engines/*`).
- **The Edge (where we win):** The **"Direct + Dial"** middle ground — humans point spatially on canvas, direct AI fast, judge live variations side-by-side, and dial the last 15% of taste, while every visual compiles cleanly to portable zero-lock-in code (`docs/dotwork-product-blueprint.md`).
- **What Dotwork IS NOT:**
  - Not a 1:1 browser clone of After Effects, Figma, Illustrator, or Blender (no 400-diamond keyframe curves, dopesheets, or 50-tool manual vector-sculpting chrome).
  - Not a blind chat box where users describe layout/motion coordinates in vague paragraphs.
  - Zero bleed across organs: `paperclip`, `paperclip-html`, and `paperclip-lsp` never depend on `dotwork-*`; `dotwork-runtime` never touches `std::fs`, `wgpu`, or `naga`; new custom engines never modify Rust or Studio core.
- **Lifecycle stance:** `greenfield` *(active multi-platform studio/compiler evolution; protect `.pc` grammar & `<1 MB` `pkg-player` WASM budget)*.
- **Horizon goals (`HORIZON` — leave room in the bones, do NOT build early):** Universal side-by-side live variations, layer/token lock guardrails, inline selection prompt bar, and multiplayer studio (`docs/multiplayer-studio-blueprint.md`).

## 2. Key Domain Nouns
- **Paperclip (`.pc`):** Target-agnostic declarative UI/token/layout DSL with algebraic AST mutations.
- **Portable GPU (`portable-gpu`):** Single-source WGSL shader/compute profile compiled via `naga` to Metal, WebGPU, WebGL2, and Android.
- **Custom Engine (`engines/<name>/`):** Self-contained visual medium plugin governed strictly by `docs/ENGINE_SPEC.md` and `@dotwork/stage-protocol`.

## 3. Organ Map (Authoritative Source: `AGENTS.md` & `scripts/check-walls.mjs`)
22 Rust crates (`libs/rust/`), 15 TypeScript packages/designers (`libs/`, `designers/`), and pure Metal+JSC Apple SDK (`libs/swift/`) — guarded by Walls 1–27 in `scripts/check-walls.mjs`.

## 4. Project-Specific Lints & Mechanical Commands (`$0` First)
```sh
node scripts/check-walls.mjs && pnpm test:walls
pnpm machine:check
RUSTC_WRAPPER='' pnpm check:fast
RUSTC_WRAPPER='' DEVELOPER_DIR=/Applications/Xcode.app/Contents/Developer pnpm check:all
```

## 5. Authoritative Pointers (Zero Duplication)
- **Living Use Cases:** `.fractal/USE-CASES.md`
- **Living Floor, Rulings & Known Cracks:** `.fractal/FLOOR.md`
- **Runnable Grade Sheet:** `.fractal/gradesheets/architecture.md`
- **Executable Contracts & Specs:** `contracts/README.md`, `docs/ENGINE_SPEC.md`
- **Agent Guide & Blueprints:** `AGENTS.md`, `docs/dotwork-product-blueprint.md`, `docs/multiplayer-studio-blueprint.md`
