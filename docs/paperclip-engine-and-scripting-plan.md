# Paperclip Multi-Engine, Self-Hosting, Scripting & Game Engine Architecture Plan

> **Status:** Foundation + Phases A, B, C, and D implemented and verified across Rust, TypeScript, Web Player, Dotwork Desktop, and Apple Swift/Metal `JavaScriptCore`.
> **Scope:** Captures the complete architectural alignment across `paperclip`, `paperclip-engine`, `paperclip-html`, `dotwork-paperclip`, `@dotwork/stage-protocol`, `@dotwork/html-host`, `dotwork-server`, Dotwork Desktop, iOS Metal scripting, multi-framework codegen, and game-engine extensibility.

---

## 1. Locked Crate & Package Architecture (Walls 1–19 Enforced)

CSS/HTML is strictly an **output target plugin** — never baked into `paperclip`, `paperclip-engine`, or `@dotwork/stage-protocol`.

```text
Rust (libs/rust/)
├── paperclip/          100% pure language (AST, parser, semantic graph, TargetSchema, 2-kind file validator)
│                       ZERO HTML/CSS · ZERO Dotwork · ZERO wgpu · ZERO DOM (Wall 18)
├── paperclip-engine/   100% pure engine protocol (Box2D, NodeRect, RenderedNode, ComputedNodeState,
│                       EngineCapabilities, PaperclipTargetEngine, EngineRegistry, lower_generic_json)
│                       ZERO HTML/CSS · ZERO Dotwork (Wall 18)
├── paperclip-html/     Output plugin for `target html` (CSS/React lowerer, configurable MountCodegen,
│                       VDOM/CSSOM structural differ `diff_html -> HtmlPatch[]`, HtmlTargetEngine)
├── dotwork-paperclip/  Output plugin for `dotwork/skin` & `dotwork/brushwork` + `dotwork_mount_codegen()`
└── dotwork-server/     Project Graph Indexer, reactive token fan-out, live `HtmlPatch[]` streaming, MCP

TypeScript (libs/)
├── stage-protocol/     100% target-agnostic engine protocol + `RenderEngineRegistry` + optional `AuthoringHost` facets
│                       ZERO HTML/CSS IR types (Wall 19)
├── html-host/          `htmlEnginePlugin` — Shadow DOM + `CSSStyleSheet` live patcher, `ResizeObserver` rects,
│                       `@media -> @container` artboard framing, sibling re-indexing, zero React / zero stubs (Wall 19)
├── render-host/        `skinEnginePlugin` (`dotwork/skin`) — owns `<canvas>` inside `attachSurfaceElement(HTMLElement)`
└── particle-host/      `brushworkEnginePlugin` (`dotwork/brushwork`) — owns `<canvas>` inside `attachSurfaceElement(HTMLElement)`
```

---

## 2. Project & File Model (Strict 2-Kind File Rule)

Inside any `.dotproj` (local ZIP/folder or cloud S3/Postgres workspace):

```text
MyProject.dotproj
├── sources/            Universal dropped media (images, sketches, video, SVG, audio, notes)
├── pc/
│   ├── theme.pc        Pure Token File (no `target` pragma — `token` & token `namespace` ONLY; shared by EVERY engine)
│   ├── web-styles.pc   Style Library (`target html` — reusable HTML styles & triggers; HTML canvases only)
│   ├── brushwork.pc    Canvas (`target dotwork/brushwork`)
│   ├── skin.pc         Canvas (`target dotwork/skin`)
│   └── card.pc         Canvas (`target html` — can mount `skin.pc` or `brushwork.pc` live!)
├── code/               Vibe-coded backing components & behavior scripts (`*.ts`, `*.tsx`)
└── conversations/      Design notes & AI history
```

### Hard Invariants (Enforced by `paperclip::validate_graph`)
1. **Pure Token Files (`target == "any"`):** May ONLY declare `token`s and token `namespace`s (`pc.token_file_forbids_engine_decl` rejects `style`/`trigger`). Guarantees reusable colors/tokens **never disappear** when switching between engines.
2. **Engine-Scoped Styles & Triggers:** Cross-target `style extends` (`pc.cross_target_style`) and cross-target `trigger` imports (`pc.cross_target_trigger`) are compile errors.
3. **1 `.pc` Canvas File = 1 `target <engine>`:** Never destructively swap an existing `.pc` file's engine; create a new sibling `.pc` canvas sharing the same `sources/` and `pc/theme.pc`.
4. **Honest Asymmetric Composition (`EngineCapabilities.supportsChildMounts`):**
   - `html` (`supportsChildMounts: true`) can mount live `dotwork/skin`, `dotwork/brushwork`, or custom engines inside its DOM (`UpdateMount` preserves WebGL contexts across CSS edits) and overlay interactive HTML UI on top using emitted `NodeRect`s.
   - `dotwork/skin` & `dotwork/brushwork` (`supportsChildMounts: false`) remain pure GPU/particle renderers — HTML enters them only as rasterized snapshot textures (`sources/*.png`), never as fake DOM inside a fragment shader.
5. **Simple Studio Flow:** One **`+ New Project`** button opens a blank drop-ready `.dotproj` canvas → drop any media → extract shared `theme.pc` tokens → pick target engine (or start a blank Brushwork / GPU Skin / HTML canvas directly).

---

## 3. Self-Hosting React & Multi-Framework Compiler (`paperclip-html` Next Phase)

Derived directly from `paperclip-ui/paperclip` (`libs/compiler-react` + `libs/infer` + self-hosted `libs/designer/src/ui/*.pc`):

1. **Auto-Inferred `Base<Component>Props` (zero prop boilerplate in `.pc`):**
   - Every **named native element** (`button closeBtn`) → `closeBtn?: { as?: React.ElementType } & React.ButtonHTMLAttributes<HTMLButtonElement>`
   - Every **named composed component** (`ColorDrop drop`) → `drop?: { as?: React.ElementType } & React.ComponentProps<typeof ColorDrop>`
   - Every **`slot`** (`slot children { ...fallback... }`) → `children?: React.ReactNode` (design-time fallback shown on canvas, replaced at runtime)
   - Every declared **`prop`** and **`variant`** → typed fields on `Base<Component>Props`
2. **Prop Threading & Polymorphic `as`:**
   - Named elements render `<Tag {...omit(props.name, ["as", "className"])} className={...} />` with `Tag = props.name?.as ?? "div"`, plus `React.forwardRef` and `$$scopeClassName` override threading across composed components.
3. **60fps Dynamic CSS Vars from `prop`s:**
   - Referencing a `prop` inside `style { width: var(progress) }` compiles to `width: var(--pc-progress, ...)` and binds `style={{ "--pc-progress": props.progress }}` on the root element — zero stylesheet churn for sliders, progress bars, and drag overlays.
4. **Inversion-of-Control `script(...)` Controller HOC (`Base => Component`):**
   - `script(src: "../code/TabController.tsx", target: "react", name: "Tab")` compiles to `export const Tab = React.memo(React.forwardRef(_ctrl.Tab(_Tab)))` with `export type BaseTabProps` and `ReturnType<typeof _ctrl.Tab>` — enabling the Designer UI (`libs/ui`) to be authored inside the Designer itself.
5. **Multi-Framework & Native Targets:**
   - Other web frameworks (**Vue SFC**, **Svelte**, **Solid**, **Web Components**, custom JS) are thin codegen emitters over the exact same `HtmlCssOutput` (`emit_vue_sfc`, etc.) matching `script(target: "vue")`.
   - Native UI targets (**SwiftUI**, **Jetpack Compose**) are peer plugin crates implementing `PaperclipTargetEngine` (`target swiftui`), sharing `pc/theme.pc` tokens and mounting native `DotworkMetalView` for cross-target GPU Skins.

---

## 4. Framer-Inspired Live Backing Components & Portable Scripting

Unifies Framer's Code Components (`addPropertyControls`, `RenderTarget`, `ComponentInstance` slots, live ESM bundling, canvas isolation) with Paperclip's `script(...)`:

### 4.1 Two Script Targets
1. **Portable Behavior Scripts (`script("../code/orb-snap.ts", target: "behavior")`):**
   - Zero DOM / zero browser APIs — pure `onTick(world, input, dt)` and `onEvent(world, event)` driving universal commands (`setParam`, `setVariant`, `setHold`, `fireCue`, `snapThread`, `goToScene`).
   - Bundled via `esbuild` into a tiny plain ES2020 **`behavior.js`** right inside **`.dotwork`**.
   - **Runs everywhere with native GPU rendering:**
     - **Web:** Sandboxed JS Worker/closure → WebGL2/WebGPU.
     - **iOS Native (Apple App Store Guideline 2.5.2 compliant):** Isolated **`JavaScriptCore` (`JSContext`, 0 KB binary overhead)** driving `dotwork-player-ffi` → **Apple Metal GPU at 60/120Hz**!
     - **Android Native:** Sandboxed QuickJS → Vulkan/GLES.
   - Zero cost when unused (no JS context created if a `.dotwork` bundle has no `behavior.js`).
2. **Platform Backing Widgets (`target: "web"` / `target: "swift"` — e.g. Maps, Charts, 3D Scenes):**
   - Framework-agnostic web contract: `mount(ctx, props)`, `update(nextProps, nextStyles, variants)` (in-place via `UpdateMount` — never reloads the map/WebGL!), `tick(dt, input)`, `unmount()`.
   - `ctx` provides `renderMode: 'canvas' | 'preview' | 'export'` (calm on edit canvas, live in Play mode), `mountSlot(name, outletEl)` (Paperclip-styled pins/overlays rendered inside the widget!), `emit(event)`, `setVariant(name, on)`, and `getSiblingRects()`.
   - Every live script runs inside a guarded error boundary so a broken vibe-coded script renders an inline error card on that node only (with "Fix with AI") without crashing the Designer.

---

## 5. Building a Game Engine on Dotwork + Paperclip

**Verdict:** Yes — Paperclip + Dotwork maps 1:1 to the **Scene/Prefab/Material/UI Editor** half of a Godot/Unity-class engine, while a registered **Game Engine Plugin** owns the tight 60/120fps runtime simulation:

| Game Engine Concept | Paperclip + Dotwork Native Primitive |
| :--- | :--- |
| Scene / Prefab (`.tscn` / `.prefab`) | `public component Enemy`, `Scene extends base`, `omit`, `override` |
| Design Tokens / Tuning Tables | Pure `pc/theme.pc` Token Files (shared across HUD, shaders, levels) |
| Inspector / Exposed Properties | `namespace physics { prop gravity = 9.8 { range: 0..30, step: 0.1 } }` |
| Animation State Machine & Blends | `variant`, `transition ... { motion: spring(...) }`, `blend` |
| Shaders & Painterly Materials | `dotwork/skin` (WGSL → Metal/GLSL/SPIR-V) & `dotwork/brushwork` |
| Game Logic / AI / Collision Rules | Sandboxed `code/*.ts` (`target: "behavior"` → `behavior.js` in `.dotwork`) |
| HUD / Menus / Inventory UI | `target html` (or native UI) composited over the game viewport via `NodeRect`s |
| Editor Viewport & Gizmos | `RenderMode = 'canvas'` (drag/select via `ToolsLayer`) vs `'preview'` (live Playtest) |

**The one critical rule:** Never run per-frame physics, collision detection, or ECS loops inside the `.pc` AST or `HtmlPatch` diff loop. `.pc` is the authoring truth, prefab/material/UI definition, and hot-reload patch stream; the registered game engine plugin owns the tight 60/120fps ECS + physics (e.g. Rapier/Box2D) + audio + Metal/WebGL/WebGPU render loop.

---

## 6. Phased Implementation Roadmap

1. **Phase A — `paperclip-html` Self-Hosting Compiler Upgrade:**
   - Implement `Base<Comp>Props`, auto-inferred named-element & composed-component prop threading (`...omit(props.name, ["as", "className"])`), polymorphic `as`, `$$scopeClassName`, dynamic `prop` → `--pc-*` CSS vars, and `script(target: "react")` HOC codegen + `.d.ts` output.
   - Prove self-hosting by authoring a real stateless `libs/ui` component (e.g., `TabBar` or `StageChrome`) in `.pc`.
2. **Phase B — `code/*.ts` in `.dotproj` + `@dotwork/code-runtime` + `esbuild` Live Bundler:**
   - Add `code/` directory to `dotproj.rs`, `sessions.rs`, and `session_routes.rs` (`/api/dotwork/sessions/{id}/code/{*path}` + compiled ESM endpoint).
   - Wire `renderMode: 'canvas' | 'preview' | 'export'`, error-guarded `BackingComponent` mounting, and `mountSlot` into `@dotwork/html-host`.
   - Build two live demos: an interactive Map/Canvas widget with Paperclip-styled `slot pin`, and a Brushwork Magnetic Orbs + Snapping Thread behavior.
3. **Phase C — Portable `behavior.js` in `.dotwork` + iOS Metal `JavaScriptCore` Bridge:**
   - Bundle `target: "behavior"` scripts into `.dotwork` during export.
   - Execute `behavior.js` inside sandboxed Worker (`@dotwork/player`) and Apple `JavaScriptCore` (`JSContext` in Swift `DotworkPlayer` driving `dotwork-player-ffi` → Metal).
4. **Phase D — Main-Canvas Multi-Engine Mounting in `@dotwork/studio`:**
   - Route `Stage.tsx` / `DotworkStudio.tsx` through `RenderEngineRegistry` + `attachSurfaceElement(HTMLElement)` so HTML, GPU Skins, Brushwork, and future custom/game engines all run as first-class infinite-canvas artboards with unified `ToolsLayer` selection & Inspector.
