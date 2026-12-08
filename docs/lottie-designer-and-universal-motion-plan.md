# Lottie Designer & AI-Directed Motion Plan (Zero Timeline)

**Status:** Aligned Design Direction · **North Star:** [dotwork-product-blueprint.md](dotwork-product-blueprint.md) · **Architecture Rule:** Zero engine-specific code in Rust core, `@dotwork/studio`, or `@dotwork/ui` (Walls 1–24 strictly preserved).

## Core Philosophy: The Tasteful Edge Between AI Vibe-Coding & Design Knobs

Dotwork is **not** After Effects in the browser. **No linear keyframe timeline UI.**

AI is dramatically faster and better at authoring Bezier path geometry, multi-keyframe curves, and choreography than manual keyframe dragging. Humans are better at **art direction, pointing at a specific layer, sketching rough intent, feeling the motion, and dialing high-leverage taste knobs**.

The sweet spot is a tight **Direct + Dial** loop:
1. **Point & Direct (AI):** Drop a `.json`/`.lottie` file (or start blank), click a specific layer on canvas (or draw a rough doodle / motion arrow / pin), and tell AI *"turn this layer into a rocket ship"*, *"give the entrance a crisp spring overshoot"*, or *"recolor this to our midnight tokens"*. AI inspects the layer + Motion Filmstrip (`watch_motion`), edits `.pc`, verifies off-screen, and hot-reloads live.
2. **Dial by Hand (Tasteful Knobs):** A tight, contextual set of tactile right-sidebar knobs for instant human feel — scrub `Progress`, dial `Speed` / `Loop` / `Marker`, recolor via `var(...)` Project Color tokens, tweak `Position` / `Size` / `Rotation` / `Opacity`, or switch `Motion` feel + intensity.
3. **Ship Real Lottie:** Export standard Bodymovin `.json` or `.lottie` (dotLottie ZIP) with all AI edits, vibe-coded layers, and token overrides baked in — or `<Mount>` directly inside `target html`, SwiftUI, and Compose.

---

## Current Baseline (Landed & Verified End-to-End)

- **`examples/paperclip/engines/lottie/`** (`target custom/lottie`):
  - Declarative `schema.json` (`Lottie`, `ColorSlot`, `Layer`, `TextSlot`, `ShapeLayer`, `TextLayer`, `Marker`) + AI Designer `pipeline`.
  - Pure leaf `model.ts` (Bodymovin keyframe & cubic-bezier evaluator, separated X/Y tracks, spatial motion paths, `.json` + pure-TS `.lottie` ZIP unpacker, SVG path → Lottie Bezier parser, `.pc` → Bodymovin compiler, clean `.json` exporter).
  - Pure Canvas 2D `renderer.ts` (shapes `gr/rc/el/sr/sh/fl/st/gf/gs/tm/rp/tr`, solids, precomps, nulls, text, embedded images, masks, track mattes `tt: 1..4`, blend modes, gradient opacity stops, live token/layer overrides, per-layer world bounds).
  - Wall-24b-pure `engine.ts`, Preview-only `controller.ts`, standalone scenes (`scene.pc`, `vibe-badge.pc`), and 4 bundled Bodymovin `.json` animations.
- **`examples/paperclip/lottie-studio/`**: Interactive `target html` SPA mounting `custom/lottie` with drag-and-drop `.json`/`.lottie` import, live scrub, markers, layer toggles, live color swatch recoloring, and `.json` export.
- **Generic engine kit upgrades**: `defineWebEngine` `seek`, `captureFrames` (Motion Filmstrip & AI `watch_motion`), `isScrubbed`, `setVariants`, `invalidate()`, multi-file HMR, and `HtmlMountManager` `setMode`/`setPlaying`/`resetSim` forwarding.

---

## Wave 1 — Tasteful Lego Inspector & Token-Native Knobs (`schemaKit`)

**Goal:** Replace flat 20-field forms with concise, grouped, contextual Lego controls so only the knobs that matter for the selected element appear.

### Universal Changes (`libs/stage-protocol`, `libs/code-runtime`)
1. **Grouped & paired Lego controls in `schema.json`**:
   - Optional `group?: string` (`Playback`, `Appearance`, `Transform`, `Motion`) → collapsible sections.
   - Optional `rowGroup?: string` + `prefix?: string` → compact 2-up scrubbable Lego boxes (`[X] [Y]`, `[W] [H]`, `[Start] [End]`).
   - Optional `when?: Record<string, unknown[]>` → hide irrelevant controls (e.g., only show `Corner Radius` for `rect`, `Points` for `star`/`polygon`, `Path Data` for `path`, `Width/Height/FPS/Duration` for `procedural`).
   - Optional `advanced?: boolean` → collapse secondary knobs under a compact disclosure so the default Inspector stays uncluttered.
2. **Unlock existing Studio control kinds in `schemaKit`**:
   - `angle` dial for rotation, `segmented` pills for short enums (`Loop | Bounce | Once`, `Fwd | Rev`), compact `number` boxes alongside `slider`s.
3. **Token-preserving swatches**:
   - Clicking a Project Color token swatch (`theme.hot2`) writes `var(theme.hot2)` instead of flattening to raw hex `#ff5a93`.

### Lottie Extension Adoption (`engines/lottie/schema.json`)
- Curate `Lottie` into `Playback` (`Src`, `Progress`, `Speed`, `Loop`, `Direction`, `Marker`) + `Stage` (`Background`, `Fit`) + collapsible `Composition` (shown only when `src: "procedural"`).
- Curate `ShapeLayer` into `Appearance` (`Shape`, `Fill`, `Stroke`, `Opacity`), `Transform` (`X/Y`, `W/H`, `Rotation`, `Scale`), and `Motion` (`Motion`, `Amount`), tucking `Trim` / `Path Data` cleanly behind contextual `when` rules.

---

## Wave 2 — Point-at-Any-Layer AI Directing on Imported Lottie Files

**Goal:** Drop any `.json` or `.lottie` file onto Studio, click any internal layer directly on the canvas or in the Left Panel, and either tweak its knobs or tell AI *"turn this layer into a rocket ship"*.

### Universal Changes (`libs/stage-protocol`, `libs/code-runtime`, `libs/studio`, `libs/rust/dotwork-server`)
1. **Virtual Sub-Layers (`sceneLayersUpdated` `RendererFact`)**:
   - Any asset-backed engine (Lottie, Rive, GLTF 3D, SVG) can publish its internal layer tree (`{ id, name, kind, visible, bounds, colors }`) as selectable virtual children under its host `.pc` node.
   - **Click-to-select & AI focus**: Selecting a virtual layer highlights it on canvas AND feeds its exact name, geometry, colors, and bounds into Studio's `focus` brief so the AI Designer knows *precisely* what "make this into a rocket ship" refers to.
   - **Lazy promote-to-`.pc` on edit**: Toggling visibility, recoloring, dragging, or AI-replacing a virtual layer auto-promotes only that layer into a non-destructive `<Layer match="..." />`, `<ColorSlot />`, or replacement `<ShapeLayer>` in `.pc`.
2. **Direct File Drop onto Studio Canvas**:
   - Forward dropped `.json` / `.lottie` (and other engine-declared file types via `dropActions`) directly to the active custom engine host so standalone `target custom/lottie` canvases accept drops natively.
3. **Canvas Rotate Handle**:
   - Add generic `rotate` gesture support to Studio's selection manipulator (no timeline, just direct Figma-like move/resize/rotate on canvas).

### Lottie Extension Adoption (`engines/lottie/`)
- Publish live Bodymovin layers + world bounds via `sceneLayersUpdated` so clicking *any* layer inside an imported Lottie selects it on canvas.
- Support `replace: true` on `<Layer match="..." />` (or `hide` + overlay `<ShapeLayer>`) so AI can cleanly swap a single layer inside an imported `.json`/`.lottie` file into a newly vibe-coded vector subject (e.g. turning an icon layer into an animated rocket ship while keeping the rest of the Lottie intact!).
- Add expressive AI-authorable `<Keyframe>` child support in `model.ts` (strictly in `.pc` code for AI/vibe-coding — **no manual timeline UI needed!**) so AI can generate bespoke multi-stage Bodymovin motion, squash-and-stretch, and path morphs cleanly.

---

## Wave 3 — Effortless Export, Code View & `.lottie` Packaging

**Goal:** Shipping an edited or vibe-coded Lottie feels one-click effortless.

### Universal Changes (`libs/stage-protocol`, `libs/studio`, `libs/rust/dotwork-server`)
1. **Engine-Provided Export & Code Preview**:
   - Let custom engines declare export artifacts (e.g. `exportFormats: [{ id, label, ext }]`) and a code-preview generator so clicking Studio's `Code` / `Export` drawer on a non-HTML `.pc` file shows the engine's compiled artifact + `<Mount>` snippet (instead of returning HTTP 400 from the HTML/React compiler).

### Lottie Extension Adoption (`engines/lottie/`)
- Pure-TS **`.lottie` (dotLottie ZIP) packer** alongside standard Bodymovin **`.json`** export.
- Optional **AI / 1-click "Convert Layer to Editable `.pc`"** helper for decompiling individual Lottie layers when you want to vibe-code variations of them.
- Minor polish: move `Show Guides` readout to bottom-left in `renderer.ts` (clear of Studio's Stage nav pill) and add top clearance in `lottie-studio/app.pc` below Studio's floating Preview bar.

---

## Target Platform Fit Matrix for Dotwork

Dotwork's core advantage is **one target-agnostic `.pc` DSL + shared design tokens (`var(...)`) + algebraic AST mutations + live cross-target `<Mount>` + AI-directed Studio** across four runtime tiers (`native-ui`, `web-dom`, `portable-gpu`, `platform-adapter`):

| Category | Target Platform / Engine | Runtime Tier | Why It Fits Dotwork |
|---|---|---|---|
| **UI Frameworks** | **HTML / CSS / React** *(built-in)* + Vue / Svelte / Solid / Lit / Astro | `web-dom` | Core web layout, CSS tokens, Shadow DOM live editing |
| | **SwiftUI (iOS / macOS / visionOS)** *(built-in)* | `native-ui` | Native Apple views + `#Preview` + shared design tokens |
| | **Jetpack Compose (Android / Multiplatform)** *(built-in)* | `native-ui` | Native Kotlin UI + `@Preview` + shared design tokens |
| | **Flutter** | `native-ui` | Declarative widget tree + `ThemeExtension` tokens map 1:1 to `.pc` |
| | **React Native / Expo** | `native-ui` | Flexbox + StyleSheet + shared web/mobile tokens + native `<Mount>` |
| | **Email HTML (MJML / React Email)** | `web-dom` | Constrained layout + brand tokens + multi-client preview |
| | **Terminal UIs (Ink / Ratatui / Bubble Tea)** | `native-ui` | Flexbox box model + ANSI palette tokens + live CLI preview |
| **Motion, Vector & Illustration** | **Lottie / dotLottie (`custom/lottie`)** *(landed)* | `web-dom` + `platform-adapter` | AI-directed + imported `.json`/`.lottie` editing, token recoloring, `<Mount>` |
| | **Rive (`.riv` State Machines)** | `web-dom` + `platform-adapter` | State-machine inputs map 1:1 to `.pc` `prop`s, `variant`s, and `SignalBus` drivers |
| | **SVG / Parametric Icon Systems** | `web-dom` | Token-bound vector icons compiled to React, SwiftUI `Shape`, Compose `ImageVector` |
| | **Brushwork Painterly (`dotwork/brushwork`)** *(built-in)* | `web-dom` / `portable-gpu` | Organic living dot-cloud illustrations |
| | **Spring Micro-Interactions** | `web-dom` / `native-ui` | Spring choreography → CSS/WAAPI, Motion, SwiftUI `.spring`, Compose animations |
| **GPU, Shaders & 3D** | **WGSL Shader Skins (`dotwork/skin`)** *(built-in)* | `portable-gpu` | Write-once WGSL → Apple Metal MSL, WebGPU, WebGL2 |
| | **Portable-GPU Sims (`watercolor-sim`, fluids, particles)** *(built-in)* | `portable-gpu` | Native Apple Metal + JSC (zero `WKWebView`) + WebGPU/WebGL2 |
| | **Three.js / WebGPU 3D Scenes & Product Configurators** | `web-dom` / `portable-gpu` | Declarative `<Scene>`, `<Camera>`, `<Light>`, `<Mesh>` with token materials mounted in UI |
| | **Gaussian Splatting / 3D Capture Viewports** | `web-dom` / `portable-gpu` | Camera presets, spatial callouts, `<Mount>` inside web & visionOS |
| **Games & Spatial** | **2D Canvas / PixiJS / Arcade (`star-drifter`, `pixel-platformer`)** *(landed)* | `web-dom` | Declarative level layout in Design, decoupled 60fps `WebEngineController` in Preview |
| | **Game Engine UI & HUDs (Unity UXML, Godot TSCN, Unreal UMG)** | `native-ui` / `platform-adapter` | Tokenized game menus & HUDs exported directly to engine UI formats |
| | **visionOS RealityKit / WebXR Spatial UI** | `native-ui` / `platform-adapter` | Spatial glass panels, depth layers, and mounted Metal/Lottie ornaments |
| **Media, Slides & Docs** | **Programmatic Video (Remotion-style)** | `web-dom` | AI-directed compositions combining HTML, Lottie, shaders, and tokens → MP4/WebM/GIF |
| | **Presentations / Pitch Decks (Web / PDF / PPTX)** | `web-dom` | Token-themed slides with live `<Mount>` embeds (Lottie, charts, interactive apps) |
| | **Print, Posters, Social & OG Images (Typst / Satori)** | `web-dom` / `native-ui` | Parametric cards, certificates, invoices, and dynamic social templates |
| **Data, Maps & Audio** | **Data Visualization (D3 / Vega / Canvas Charts)** | `web-dom` | Token-styled declarative charts with live data & scrub/hover drivers |
| | **Interactive Maps (MapLibre / Mapbox GL)** | `web-dom` / `platform-adapter` | Brand-token map styles, pins, and camera presets |
| | **WebAudio / Audio-Reactive Visualizers & Synth UIs** | `web-dom` | Synth/rack UIs + `SignalBus` FFT/envelope drivers animating shaders & Lottie |
| **Embedded & Hardware** | **Embedded Displays (LVGL / Slint / Automotive HMI / E-Ink)** | `native-ui` | Tokenized zero-allocation UIs with strict compile-time layout/asset budgets |
| | **LED Matrix / DMX / Stage Lighting Choreography** | `web-dom` | Spatial fixture layout + AI-choreographed lighting effects previewed live |
