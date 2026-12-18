# `@dotwork/pc-dom`

**Zero-React, zero-dependency Direct-DOM runtime for compiled Paperclip (`.pc`) components.**

## What It Provides

- **SVG-namespace-safe `<template>` cloning (`tpl`) & O(1) `.firstChild`/`.nextSibling` walks** — zero `querySelector` at mount or update.
- **Comment-anchor slots (`createSlot`)** — no wrapper `<span>`, preserving Flex/Grid/`:empty`/`<svg>`/`<table>` semantics and automatically restoring `.pc` default fallback DOM nodes on clear.
- **Top-down coalesced scheduler (`createScheduler`)** — flushes mounts strictly outer-to-inner by depth, eliminating `when` zombie-child glitches and cross-view tearing.
- **Keyed LIS reconciler (`reconcileKeyed`) & 10k-row pooled virtual list (`reconcileVirtual`)** — 1 Shadow-DOM-safe delegated listener (`e.composedPath()`) per event, plus live-row `signals` routing for embedded host widgets across virtual recycling.
- **UX craft primitives** — IME-safe `bindInput` (`commit`/`cancel`, `autofocus`, `<select>` post-flush sync), exit-animation-aware `unmountWithExit`, global top-layer `Escape` & focus stack (`pushTopLayer`), viewport-clamped `anchorOverlay`, pointer-captured `bindScrubber`, and 33% hit-zone `bindDraggable`/`bindDropZone`.
- **Black-box host widget registry (`registerTargetAdapter` / `mountTarget`)** — mount Canvas, WebGL/WebGPU, Markdown, or CodeMirror surfaces cleanly with typed `spec.emit(signal, payload)` callbacks and zero React StrictMode double-mounts.

## What It Is — and Is Not

- **IS:** A tiny (~35 KB raw, 0 npm deps) DOM runtime backing Paperclip's compiled `pc-dom` target (`paperclip-html/src/dom.rs`) and `dotwork rail-mounts --target dom`.
- **IS NOT:** A VDOM framework, reactive signal library, router, or state container (state lives in `.machine`; wiring & validation live in `.rail`).

## Verification

```bash
node --test libs/pc-dom/test/metal.test.ts
```
