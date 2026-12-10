# Architecture — Mixed-Media & AI-Authored Paperclip Renderers ("Paperclip Provides the Bones, AI Fills in the Rest")

> **Homework Doc:** [mixed-media-ai-renderers-homework.md](./mixed-media-ai-renderers-homework.md)
> **Builds On:** [paperclip-agentic-ui-architecture.md](./paperclip-agentic-ui-architecture.md) (T62) & `dotwork test --visual` (`T61`)
> **Architectural Walls Preserved:** Zero `.pc` grammar changes (Wall 1); `dotwork-runtime` stays pure zero-I/O/GPU (Wall 2); `paperclip` / `paperclip-html` / `paperclip-lsp` stay 100% `dotwork-*`-free via data-driven `MountCodegen` & `TargetSchema` (Wall 3); zero cross-designer imports (Wall 4); zero `src/` deep imports (Wall 5); `pkg-player` stays `< 1 MB` raw WASM.

---

## 1. The Smallest Set of Primitives (5 Minimal Unlocks)

Every affordance, end-to-end flow, adversarial edge case, and behavioral invariant in [mixed-media-ai-renderers-homework.md](./mixed-media-ai-renderers-homework.md) reduces to **five surgical extensions to existing Dotwork primitives**—zero rival runtimes, zero parallel test runners, and zero `.pc` grammar changes.

```mermaid
flowchart LR
    PC[".pc Bones\n(slots, tokens, variants, props)"] --> CODEGEN["paperclip-html + dotwork-paperclip\n(wrapper mount codegen -> DotworkSurface)"]
    ENG["engines/<name>/\n(schema.json + engine.ts)"] --> RT["@dotwork/code-runtime\n(multi-medium defineWebEngine\n+ SharedWebGl2Pool + frame.ui)"]
    RT --> STUDIO["@dotwork/html-host + Studio\n(3-layer sandwich + Design/Preview\n+ live sliders + HMR)"]
    RT --> APP["@dotwork/player\n(SSR-safe DotworkSurface\nfor React / Vite / Next / Web)"]
    CODEGEN --> APP
    CODEGEN --> ORACLE["dotwork-cli visual_matrix (T61)\n(oxc-bundled Chrome headless\n+ shader/pixel/a11y sentinel)"]
    ENG --> ORACLE
    ENG --> AGENT["dotwork_paperclip::agent_context\n+ focused MCP (T62)\n(25-line recipe + --wrapper scaffold)"]
```

---

### Primitive 1 — Multi-Medium `defineWebEngine` + `SharedWebGl2Pool` (`@dotwork/code-runtime`, `@dotwork/stage-protocol`)

Extends the existing `defineWebEngine()` contract with **one declarative surface mode** and **one automatic GPU pooling primitive**—100% backwards-compatible with every existing 2D engine (`surface: '2d'` remains the default).

1. **Non-Locking Surface Modes (`surface`):**
   - `surface?: '2d' | 'webgl2' | 'webgpu' | 'dom' | 'custom'` (default `'2d'`).
   - **Critical fix:** `defineWebEngine.ts` only calls `canvas.getContext('2d')` when `surface === '2d'`.
   - **`'webgl2'`:** Lazily acquires a `WebGL2RenderingContext` (or binds to `SharedWebGl2Pool` when `sharedPool !== false`), wires `attachWebGlContextRecovery()` automatically, and provides `frame.gl` plus a tiny `frame.compileProgram(vs, fs)` helper that throws structured `ShaderCompileError`s with exact source line/column snippets caught by `guardEnginePlugin()`.
   - **`'webgpu'`:** Lazily requests `navigator.gpu` adapter/device + `GPUCanvasContext`, hooks `device.lost`, provides `frame.gpu = { device, context, format }`, and reports a clean capability fallback signal when WebGPU is unavailable (never throwing unhandled rejections).
   - **`'dom'` / `'custom'`:** Passes live `underlayEl` and `overlayEl` container elements directly (never clearing `container.textContent`!) so an AI can freely combine Three.js, CSS 3D, SVG filters, WebGL2, WebGPU, or custom DOM layers.

2. **Shared WebGL2 Scissor/Blit Pool (`SharedWebGl2Pool` in `@dotwork/code-runtime`):**
   - Solves the **25-LiquidButtons-on-one-page** browser WebGL context cap (8–16 contexts in Chrome/Safari/WKWebView).
   - Default `sharedPool: true` for `surface: 'webgl2'` wrapper engines:
     - Maintains **one** offscreen WebGL2 `<canvas>` per document (resized dynamically up to the largest active mount's backing pixel size), registered as a single `sharedPool: true` entry in the existing `globalGpuBudget` (`libs/stage-protocol/src/gpuBudget.ts`).
     - Each mounted component owns only a lightweight 2D presentation `<canvas>` (consuming **zero** WebGL contexts).
     - Each frame, visible mounts (tracked via one shared `IntersectionObserver`) render into the shared WebGL2 context (passing per-instance state + shared compiled shader cache) and blit via `ctx2d.drawImage(sharedGlCanvas, ...)` at exact DPR.
     - Off-screen instances automatically pause (0 CPU/GPU ticks).
     - Heavy full-screen engines (e.g., Three.js scenes) opt into a dedicated context with `sharedPool: false` and automatically use `GpuBudgetManager`'s existing poster freeze/thaw eviction.

3. **Deterministic Lifecycle & Zero-Leak HMR (`ctx.signal` + `ctx.onDispose`):**
   - Every engine instance gets a scoped `AbortController` (`signal`) and `onDispose(fn)` collector.
   - On HMR reload or unmount, `defineWebEngine` aborts `signal`, cancels any active `requestAnimationFrame`, disconnects observers, runs all `onDispose` hooks, and releases WebGL/WebGPU buffers before hydrating the replacement via `snapshot()` / `restore()`.

---

### Primitive 2 — 3-Layer Mixed-Media Wrapper Mount + `frame.ui` Bridge (`paperclip-html`, `dotwork-paperclip`, `@dotwork/html-host`, `@dotwork/code-runtime`)

Unlocks custom renderers that **wrap, frame, light, and physically react to real interactive HTML/Paperclip children**—using **existing `.pc` syntax** with zero grammar changes:

```pc
target html
import "./tokens.pc" as t
import "../engines/liquid-glass/scene.pc" as fx

public component LiquidButton {
  prop label: string = "Launch"
  prop viscosity: number = 0.45 { range: 0..1, step: 0.01 }
  variant hover
  variant press

  render fx.LiquidSurface shell(
    viscosity: viscosity,
    accent: t.accent,
    surface: t.surface,
    hover: hover,
    press: press
  ) {
    button trigger(type: "button") {
      style {
        position: relative
        background: transparent
        border: none
        color: t.ink
        padding: 12px 24px
      }
      slot children { text label }
    }
  }
}
```

1. **Schema Opt-In (Zero New Core Concepts):**
   - Uses existing `EngineTargetSchema` fields in `engines/<name>/schema.json`:
     ```json
     {
       "id": "custom/liquid-glass",
       "runtime": "web-dom",
       "mountable": true,
       "embedModes": ["wrapper", "layer"],
       "acceptsChildrenFrom": ["html"],
       "surface": "webgl2",
       "bleed": 16
     }
     ```
   - `paperclip-html` checks the mounted target's `MountInterface` / `TargetSchema` (`acceptsChildrenFrom` includes `"html"`): instead of treating a cross-target mount with children as an error or discarding children, it emits the mount as a **wrapping container** passing compiled children inside it.

2. **The Sacred 3-Layer DOM Sandwich (Identical in Studio & Shipped Apps):**
   Every wrapper mount renders three clean layers inside a `position: relative` host container:
   - **Layer 0 — `underlay`** (`position: absolute; inset: -<bleed>px; z-index: 0; pointer-events: none`): background canvas/WebGL/WebGPU/DOM layer with optional `bleed` overflow so ink, glow, or liquid refraction can spill past the element's box.
   - **Layer 1 — `content`** (`position: relative; z-index: 1`): **100% real, untouched semantic HTML** (`<button>`, `<input>`, selectable text, ARIA attributes, `:focus-visible`, nested `.pc` slots/children). Never rasterized, never wiped by the engine.
   - **Layer 2 — `overlay`** (`position: absolute; inset: -<bleed>px; z-index: 2; pointer-events: none`): optional foreground canvas/DOM layer for specular sheen, particles, masks, or ink highlights *over* the text—strictly `pointer-events: none` so clicks, Tab focus, text selection, and scroll wheels always pass through to real HTML.

3. **Zero-Boilerplate Live UI Observer (`frame.ui`):**
   A single lightweight `SurfaceUiBridge` (shared between `HtmlMountManager` in Studio and `<DotworkSurface />` in `@dotwork/player`) observes the `content` layer and hands every `render(frame)` call a cached, zero-thrash `frame.ui` snapshot:
   - `frame.ui.box`: `{ width, height, bleed, dpr }` (updated via `ResizeObserver` + `document.fonts.ready`).
   - `frame.ui.children`: `Array<{ id, tag, bounds: Box, borderRadius, hovered, focused, pressed }>` in surface-local CSS coordinates (automatically accounting for CSS transforms & Studio infinite-canvas zoom/pan, updated only on resize/mutation/interaction dirty flags).
   - `frame.ui.pointer`: `{ x, y, vx, vy, down, inside }` captured passively on the host container (never calling `stopPropagation()` or `preventDefault()`), so the renderer tracks cursor velocity right across an interactive `<button>` inside it.
   - `frame.ui.interaction`: `{ hovered, focused, focusVisible, pressed, disabled, reducedMotion }`.
   - `frame.ui.tokens`: live resolved token values re-sampled automatically whenever document theme variants or CSS custom properties change.
   - `frame.ui.emit(event, detail)`: scoped per-instance event channel wired directly to React callbacks (`onSurfaceEvent` / typed `on<Event>`), `.pc` triggers, or sibling drivers—zero global `window.dispatchEvent` leaks.

4. **Design Mode vs. Preview Mode Separation:**
   - In Studio **Design mode** (`mode === 'design'`): `HtmlStageHost` owns pointer hit-testing and selection on Layer 1 (`content`) as normal; the custom engine renders a calm, deterministic design frame (`pointer.inside = false`, clock paused unless scrubbed).
   - In **Preview mode** (`mode === 'preview'`) and the **shipped app**: full interactive pointer tracking, physics, shaders, and app callbacks run at full frame rate.

---

### Primitive 3 — App-First `<DotworkSurface />` & Direct ESM Codegen (`@dotwork/player`, `paperclip-html`, `dotwork-paperclip`)

Makes dropping a mixed-media `.pc` component into any existing React/Vite/Next app feel **identical to importing any normal React component**—with zero manual mounting, zero export-copy drift, and SSR safety by construction.

1. **Dual-Path `MountCodegen` (Data-Driven, Wall-3 Clean):**
   - `paperclip-html`'s `MountCodegen` gains an optional `custom_esm_component` descriptor (populated by `dotwork-paperclip` for `web-dom` custom engines; `.dotwork` bundle targets like `dotwork/skin`, `dotwork/brushwork`, and `portable-gpu` continue using `<DotworkCanvas />` unchanged):
     ```tsx
     // Generated by paperclip-html for LiquidButton.pc (zero manual glue!)
     import { DotworkSurface } from '@dotwork/player/react';
     import liquidGlassEngine from '../engines/liquid-glass/engine';

     export function LiquidButton({ label = 'Launch', viscosity = 0.45, children, ...props }) {
       return (
         <DotworkSurface
           engine={liquidGlassEngine}
           params={{ viscosity }}
           tokens={{ accent: 'var(--dw-accent)', surface: 'var(--dw-surface)' }}
           variants={{ hover: props.hover, press: props.press }}
           onSurfaceEvent={props.onSurfaceEvent}
           className={styles.shell}
         >
           <button type="button" className={styles.trigger} {...props}>
             {children ?? label}
           </button>
         </DotworkSurface>
       );
     }
     ```
   - Because generated `.pc.tsx` imports `../engines/<name>/engine` directly, **Vite, Next.js, Turbopack, and Webpack bundle, tree-shake, type-check, and HMR the custom renderer automatically**—exact same source files that Dotwork Studio edits live!

2. **SSR-Safe, Graceful-Degrading `<DotworkSurface />` (and `<dotwork-surface>` Web Component):**
   - **Server / SSR / Vitest:** Renders `<div data-dw-surface="..." className={...}>{children}</div>` with pure CSS fallback styles—**zero `window`, `document`, `WebGL`, or `WebGPU` touched during render**, zero hydration mismatch, immediate semantic HTML.
   - **Client Hydration (`useEffect`):** Boots `SurfaceUiBridge` + guarded `defineWebEngine` instance into Layer 0 (`underlay`) / Layer 2 (`overlay`), reads `prefers-reduced-motion` (`calm: 'auto'`), attaches `IntersectionObserver` pausing, and catches runtime/shader errors cleanly so `{children}` always remain 100% legible and clickable.

3. **Explicit Native Portability Graduation (`dotwork check --portable engines/<name>`):**
   - Static analyzer in `dotwork-compiler` inspects `schema.json` + `engine.ts` and emits an actionable readiness report:
     - Lists concrete native blockers (e.g., `surface: "webgl2"` raw GL calls vs. WGSL `passes`, DOM `overlay` usage, browser-only globals in frame loop).
     - When `runtime: "portable-gpu"` passes all profile checks, the exact same `.pc` component mounts natively on Apple Metal (`DotworkView` in SwiftUI) with zero WebView.

---

### Primitive 4 — Headless Visual & Shader Verification Oracle (Extending `T61` `visual_matrix.rs` + `T62` `verify`)

Eliminates the **"Silent Black Canvas"** failure mode for terminal/IDE coding agents by upgrading the existing zero-Playwright headless Chrome runner (`libs/rust/dotwork-cli/src/visual_matrix.rs`)—no new test stack required.

1. **In-Process Engine Bundling for Headless Harness:**
   - When `dotwork verify --visual <file.pc>` (or `dotwork test --visual`) encounters imported `custom/*` engines, `dotwork-cli` compiles each referenced `engines/<name>/engine.ts` in-process via existing `dotwork-compiler::code_bundler` (`oxc`, with inline sourcemaps!) and inlines the thin `SurfaceUiBridge` + engine module straight into the self-contained harness HTML passed to headless Chrome (`--headless=new --enable-webgl --use-gl=angle --use-angle=swiftshader-webgl`, hard timeout 8s).

2. **Automatic Mixed-Media State Matrix:**
   - For components mounting a custom engine, `enumerate_document_matrix` automatically adds high-signal mixed-media tiles:
     - `default (t=0.0s)` + `motion (t=1.2s)` (deterministic virtual clock advance)
     - `hover + pointer` (synthetic pointer entry with non-zero velocity `{ x: 0.65, y: 0.45, vx: 180, vy: -40 }`)
     - `press` / `focus-visible`
     - `dark` / theme variants
     - `reduced-motion` (emulating `prefers-reduced-motion: reduce`)

3. **4-Layer Automated Failure Sentinel (Pure Rust + Chrome DOM Telemetry):**
   - **Runtime & Console Sentinel:** Captures every uncaught exception, unhandled rejection, `console.error`, and WebGL/WebGPU validation message with mapped `engine.ts:line:col` stack frames.
   - **Shader Compile Sentinel:** `frame.compileProgram()` and WebGPU `getCompilationInfo()` report structured `{ stage, line, column, message, sourceLine }` directly into the harness telemetry JSON.
   - **Pixel Sanity Sentinel (Pure Rust on captured PNG tile bounds):**
     - Flags `canvas_blank_transparent` (100% alpha = 0) or `canvas_solid_uniform` (0 color variance across entire surface, e.g., silent solid black/NaN).
     - Flags `animation_frozen` when `animate: true` and `t=0.0s` vs. `t=1.2s` tiles are pixel-identical (`diff == 0%`).
   - **Wrapped UI Legibility & A11y Sentinel:** Reuses `T61`'s DOM layout oracle (`clippedNodes`, `zeroSize`, `horizontalOverflow`, `smallTouchTargets`) plus verifies that Layer 2 (`overlay`) keeps `pointer-events: none` and does not obscure wrapped text (`opacity === 0` or solid opaque fill covering `content` rect).

4. **1-Turn Multimodal AI Output:**
   - `dotwork verify --visual --json` returns `{ ok, pcDiagnostics, shaderErrors, runtimeErrors, pixelDiagnostics, layoutAudit, contactSheetPath }` in ~1–1.5s, giving any coding agent both structured diagnostics and a single labeled PNG contact sheet to inspect visually.

---

### Primitive 5 — 1-Turn Creative AI Onboarding & Scaffolding (Extending `T62` `agent_context` + Focused MCP)

Plugs directly into T62's compact briefing and ~10-tool `--profile coding` MCP server with minimal token overhead:

1. **Compact Mixed-Media Recipe in `.dotwork/AGENT.md` (~250 tokens):**
   - Included in `dotwork_paperclip::agent_context` whenever a workspace targets `html` or has `engines/*`: shows the 2-file `engines/<name>/` contract (`schema.json` + `engine.ts` with `surface: 'webgl2'`, `frame.ui.pointer`, `frame.ui.tokens`, `frame.ui.children`, `compileProgram`), the `.pc` wrapper syntax, and the single verify loop (`dotwork verify --visual --json`).
2. **Medium-Aware Wrapper Scaffolding (`dotwork new engine <name> --surface webgl2|webgpu|dom|2d|portable-gpu --wrapper`):**
   - Exposed in both CLI and focused coding MCP (`dotwork_engine_scaffold`, bringing `--profile coding` from ~10 to ~11 tools—zero Studio bloat).
   - Generates a working, strict-lint-clean 3-file starter (`schema.json`, `engine.ts`, `scene.pc`) automatically bound to the repo's existing `tokens.pc`, ready to import in React/Vite/Next and render green on `dotwork verify --visual` on Turn 1.
3. **Zero-Clobber Exploration & Studio Sync:**
   - Agents can iterate on sibling engine directories (`engines/liquid-a`, `engines/liquid-b`) or swap the wrapper tag in `.pc` without touching host app code, while Studio hot-reloads `engine.ts` and `schema.json` live via existing `workspace_reactors` + `snapshot()`/`restore()`.

---

## 2. Homework Traceability Matrix

| Homework Requirement / Edge Scenario / Invariant | Exact Mechanism | Status in v1 |
|---|---|---|
| **Aff #1–2:** Unconstrained WebGL2 / WebGPU / 2D / DOM + optional native upgrade | `defineWebEngine({ surface })` skips `getContext('2d')`; `dotwork check --portable` grades native Metal readiness | Full v1 |
| **Aff #3:** Zero-ceremony knobs → props, tokens, Studio sliders, AI manifest | Existing `schema.json` → `schemaKit` + live `schema_updated` HMR | Full v1 (already wired) |
| **Aff #4–5:** Wrap real HTML children + observe live child rects, pointer velocity, hover/focus, tokens | 3-layer DOM sandwich (`underlay`/`content`/`overlay`) + `SurfaceUiBridge` (`frame.ui`) | Full v1 |
| **Aff #6:** Per-instance two-way reactive bridge (zero global `window` events) | `frame.ui.emit(event, detail)` → `<DotworkSurface onSurfaceEvent>` + reactive `params`/`variants`/`tokens` | Full v1 |
| **Aff #8–11:** Effortless AI pick-up, 1-step scaffold, headless visual + shader verification | `.dotwork/AGENT.md` recipe + `dotwork new engine --surface --wrapper` + upgraded `visual_matrix.rs` sentinel | Full v1 |
| **Aff #13–14:** Drop straight into React/Vite/Next + optional Studio sculpting on same files | Direct ESM import in `paperclip-html` codegen → `<DotworkSurface engine={...}>` (zero export copy) | Full v1 |
| **Edge #1 / Inv #5:** 25+ GPU components on 1 page without blowing WebGL context cap | `SharedWebGl2Pool` (1 shared WebGL2 context + 2D blit targets + `IntersectionObserver` pausing) | Full v1 |
| **Edge #2 / Inv #1:** Real UI semantics sacred (clicks, Tab focus, selection, screen readers) | Layer 1 is untouched real DOM; Layer 0 & 2 default `pointer-events: none`; passive pointer bridge | Full v1 |
| **Edge #3:** Dynamic child reflow, font load, resize, Studio zoom | `SurfaceUiBridge` subscribes to `ResizeObserver`, `MutationObserver`, `document.fonts.ready` + zoom-aware inverse transform | Full v1 |
| **Edge #4 / Inv #2:** Silent black / transparent / frozen canvas AI failure mode | Pure-Rust pixel variance + motion delta + shader compile sentinel in `visual_matrix.rs` | Full v1 |
| **Edge #5:** Infinite loop / runaway GPU cost | 8s hard timeout in headless Chrome runner + `guardEnginePlugin()` frame error catch in Studio | Full v1 |
| **Edge #6 / Inv #6:** Next.js / SSR / Vitest hydration safety + graceful degradation | `<DotworkSurface>` emits pure semantic HTML + fallback CSS on server; client hydrates lazily in `useEffect` | Full v1 |
| **Edge #7 / Inv #6:** Reduced motion, no-WebGPU, `webglcontextlost` | `frame.ui.interaction.reducedMotion` + `calm: 'auto'` + `attachWebGlContextRecovery()` + CSS fallback | Full v1 |
| **Edge #8 / Inv #5:** 40+ AI hot-reloads without GPU/listener leaks | Scoped `AbortController` (`ctx.signal`) + `ctx.onDispose()` teardown before every HMR swap | Full v1 |
| **Edge #9:** Nested wrappers inside scroll/overflow/transformed containers | Surface-local coordinate projection via `getBoundingClientRect()` relative to host + `bleed` clipping opt-in | Full v1 |
| **Inv #4:** Design-mode predictability vs. Preview-mode aliveness | `mode === 'design'` yields Layer 1 directly to `HtmlStageHost` selection; `mode === 'preview'` enables full interaction | Full v1 |
| **Whole-UI automatic theme-renderer swapping (zero per-component wrapper)** | Composable wrapper component families (`<InkButton>`, `<InkCard>`) in v1; automatic target-level renderer override deferred cleanly to v2 | Deliberate v1 deferral (per Homework Non-Goal) |

---

## 3. Incremental Delivery Plan (4 Independently Shippable Waves)

Each wave keeps `pnpm check:all` green and delivers immediate, testable end-to-end value:

1. **Wave 1 — Unconstrained Media & Shared WebGL2 Pool (`@dotwork/code-runtime` + `@dotwork/stage-protocol`):**
   - Add `surface: '2d' | 'webgl2' | 'webgpu' | 'dom' | 'custom'`, non-locking context creation, `compileProgram()` structured shader diagnostics, scoped `AbortController` / `onDispose` teardown, and `SharedWebGl2Pool` (verified by a 25-instance WebGL2 stress test using ≤ 1 WebGL context!).
2. **Wave 2 — 3-Layer Wrapper Mounts, `frame.ui` Bridge, & `<DotworkSurface />` (`paperclip-html`, `dotwork-paperclip`, `@dotwork/html-host`, `@dotwork/player`):**
   - Wire `embedModes: ["wrapper"]` + `acceptsChildrenFrom: ["html"]` end-to-end: `SurfaceUiBridge` (`box`, `children`, `pointer`, `interaction`, `tokens`, `emit`), 3-layer DOM sandwich in both `HtmlMountManager` (Studio) and SSR-safe `<DotworkSurface />` (`@dotwork/player/react`), and direct ESM wrapper codegen in `paperclip-html`.
   - Ship a flagship reference example (`engines/liquid-glass/` + `LiquidButton` & `LiquidCard`) running live in Studio and in a React app.
3. **Wave 3 — Headless Visual & Shader Verification Sentinel (`dotwork-cli` `visual_matrix.rs` + `dotwork check --portable`):**
   - In-process `oxc` engine bundling inside `visual_matrix.rs`, mixed-media state matrix (`t=0`, `t=1.2s`, `hover`, `press`, `dark`, `reduced-motion`), pure-Rust blank/uniform/frozen pixel sentinel, shader error capture, and `dotwork check --portable`.
4. **Wave 4 — 1-Turn AI Onboarding & Scaffolding (`dotwork_paperclip::agent_context`, `dotwork-cli` scaffold & focused MCP):**
   - Add `--surface` and `--wrapper` to `dotwork new engine` + focused MCP `dotwork_engine_scaffold`, add the 25-line mixed-media recipe to `.dotwork/AGENT.md`, and run an end-to-end AI smoke benchmark (cold coding agent inventing a brand-new mixed-media WebGL2 wrapper component in 1–2 turns and verifying green headless).
