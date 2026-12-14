# Architecture — Generalized External Component Libraries (`component` + `script(...)` + Host Stage)

> **Status:** Pressure-Tested Canonical Architecture (All 8 doc/wall/Prism-UI audit amendments folded in)  
> **Related Docs:** [paperclip-engine-and-scripting-plan.md](./paperclip-engine-and-scripting-plan.md), [multi-target-preview-architecture.md](./multi-target-preview-architecture.md), [live-design-bar-architecture.md](./live-design-bar-architecture.md), [paperclip-multi-target-fallbacks-architecture.md](./paperclip-multi-target-fallbacks-architecture.md), [paperclip-types-and-lego-inspector-architecture.md](./paperclip-types-and-lego-inspector-architecture.md), [computed-properties-and-overrides-architecture.md](./computed-properties-and-overrides-architecture.md), [SURFACE_STREAM_PROTOCOL.md](./SURFACE_STREAM_PROTOCOL.md), [portable-studio-core-architecture.md](./portable-studio-core-architecture.md), [ai-vibe-coding-seams-architecture.md](./ai-vibe-coding-seams-architecture.md)  
> **Architectural Walls Preserved:** Rule #1 (zero `.pc` grammar breakage), Walls 15d, 18/18b/18d, 19, 20, 22, 23, 24 (`scripts/check-walls.mjs`), T60 stateless `vite build`, 13-tool MCP schema lockfile.

---

## 1. Core Thesis (Zero Bolt-Ons, One Continuum)

Rather than introducing an `extern` keyword, a parallel component registry, or a framework bundler inside Dotwork Studio, external component libraries (React/StyleX/React Aria like `fourthplaces/prism-ui`, Vue 3, Svelte 5, Web Components, SwiftUI `PrismKit`, Jetpack Compose, or opt-in custom engines) use Paperclip's **existing `component` + `script(...)` + `PrimitiveType::Slot` primitives**:

| Component Form | `.pc` Shape | Production Emit |
|---|---|---|
| **Pure `.pc`** | `props` + `render { ... }` | Scoped CSS + framework component |
| **Controller-attached `.pc`** *(exists today)* | `props` + `script(...)` + `render { ... }` | `_Base` wrapped by controller HOC (e.g. `StatusToast.controller.tsx`) |
| **External / registered / code-drawn** *(this spec)* | `props` + `prop <x>?: slot` + `script(...)` *(no `render`)* | **Zero declaration file emitted;** caller inlines direct target import (`import { Card, Button } from "@fourthplaces/prism-ui"`) |

**Key consequences:**
- **Zero grammar changes** (`ComponentDecl.render` is already `Option<ElementNode>`; `ComponentDecl.scripts` already parses multi-target `script(...)`; `PrimitiveType::Slot` already parses `prop children?: slot`).
- **In-place graduation:** A component can start as External (`script` without `render`), later graduate to Controller-attached (`script` + `render`) or Pure `.pc`, with **zero call-site changes** in any `.pc` screen.
- **2-Kind File Rule preserved:** Untargeted files (`target any`) remain strictly `token` / `type` / `variant` / `token variant` only. Multi-platform external libraries declare shared `public type <Name>Props` contracts in `props.pc` (`target any`) and target-specialized declaration files (`web/prism.pc` with `target html`, `ios/prism.pc` with `target swiftui`, `android/prism.pc` with `target compose`) using `implements api.<Name>Props` — unlocking `check_contract_coverage()` and Studio's `Web | iOS | Android` switcher automatically.
- **Package-native declarations:** Libraries you own (e.g. `@fourthplaces/prism-ui`) can ship generated declaration `.pc` files inside the npm/SwiftPM/Maven package and be imported as `import "@fourthplaces/prism-ui" as prism` via Paperclip's existing `PackageSelfConfig` / `PackageMountConfig` (`config.rs`) and Vite bare-package resolution (`vite-paperclip-hmr.mjs`).

---

## 2. Zero-Leak 3-Layer Contract

```mermaid
flowchart TB
  subgraph L1["Layer 1: Pure Core & Studio (100% Target-Agnostic — Walls 18, 19, 20, 22)"]
    PC["paperclip\n(AST, PcGraph, Slot/Placement/Typecheck,\nMinimal Designer Docco, PcSourceMap)"]
    ST["@dotwork/studio & dotwork-designer-core\n(NodeRef + 5-Tuple Fence, Inspector, Layers, Theme Bar)"]
    CB["@dotwork/stage-protocol\n(dotwork.canvas-bridge/v1)"]
  end

  subgraph L2["Layer 2: Target Engines (Own ALL Platform Semantics)"]
    HTML["paperclip-html\n(React/Vue/Svelte/WC direct emit, styleMode,\nprovenanceMode, icon symbols, CSS StyleModel)"]
    NAT["paperclip-native\n(SwiftUI/Compose direct emit, arg_order,\n@ViewBuilder/@Composable, .pcNode)"]
    BW["dotwork/brushwork & custom/*\n(Opt-in via EngineCapabilities)"]
  end

  subgraph L3["Layer 3: Dev-Only Host Stage Adapters (User's Own Build System)"]
    VITE["@dotwork/vite + @dotwork/bundler-core\n(Virtual Draft Take HMR, /__dotwork/stage,\n@dotwork/canvas-bridge-dom, @dotwork/stage-react/-vue)"]
    STREAM["SURFACE_STREAM_PROTOCOL + DotworkDevDraftStore\n(SwiftUI Simulator / Compose Emulator — Zero WebKit)"]
  end

  PC --> HTML
  PC --> NAT
  PC --> BW
  ST <--> CB
  CB <--> VITE
  CB <--> STREAM
  CB <--> BW
```

### Strict Ownership Boundaries
1. **Layer 1 (`paperclip` core, `@dotwork/stage-protocol`, `@dotwork/studio`, `dotwork-designer-core`):**
   - **NEVER knows** `className`, `xstyle`, `StyleX`, `display: contents`, `provenanceMode`, `onOpenChange`, `v-model`, `@Binding`, `@ViewBuilder`, `Modifier`, React Aria collections, or `nextjs-portal`.
   - **Portable Type Core stays pure (zero `any`, zero `action` primitive):** Host-only props (`webOnly`, `action`, `logic`, `render`, hyphenated `aria-*`, `Ref`, `StyleXStyles`, `Set<string>`, `Iterable<Key>`, `Date`) are **omitted from `.pc` declarations** and passed natively by host code via Paperclip's existing named-instance prop bags (`exportBtn?: Partial<React.ComponentProps<typeof Button>>`).
   - **Minimal universal designer docco (5 hints + structural constraints):**
     - `@inline` — primary text prop editable on canvas over node `Box` (Puck pattern)
     - `@trapsFocus` — first click selects composite, double-click drills into slot (Plasmic pattern; maps directly to existing `drill_in` / `deep-select`)
     - `@treeLabel(<prop>)` — Layers display label such as `Button: Save` (Plasmic pattern)
     - `@reveal(ancestor: <Comp>, prop: <p>, value: <v>)` — selecting a hidden child transiently overrides an ancestor prop in live preview without mutating `.pc` (Webstudio pattern)
     - `@broadcast` — surface parent controls in Inspector when a child inside its slot is selected (Builder pattern)
     - `@accepts(...)` / `@parent(...)` — static placement rules (warn-level lint + Studio drop hints)
     - `@editableStyleGroups(...)` — opaque group IDs validated against the active target's `TargetStyleModel`
   - **`PropertyStack` & `ScopedOverride`:** Render-less external components report caller outer styles + `External` baseline fidelity; `override` targeting private internal sub-parts fails statically (`pc.override_external_component`).
   - **Zero new MCP tools:** External components flow through the existing 13-tool lockfile (`dotwork_context` compact area summary, `dotwork_inspect` per-part detail, `dotwork_apply_slices`, `dotwork_project_html` `<pc-node>` preservation, `dotwork_verify`).

2. **Layer 2 (Target Engines):**
   - **`paperclip-html` (`target html`):**
     - Declaration-only `.pc` files (all components `render: None`) emit **zero** `.pc.tsx`/`.pc.css` files; callers emit direct deduplicated imports (`import { Card, Button } from "@fourthplaces/prism-ui"`).
     - `script(target: "react" | "vue" | ..., ...)` engine-local options:
       - `src`: package/module path (`"@fourthplaces/prism-ui"`, `"@fourthplaces/prism-ui/charts"`, `"./Sparkline.tsx"`)
       - `name`: exported symbol name (`"Card"`), or `default: true`
       - `styleMode`: `"direct"` *(default: attach `className` directly)* | `"wrapper"` *(emit zero wrapper `<div>` when no outer `style { ... }` is present; wrap ONLY call sites with outer `style { ... }` — avoids breaking `ButtonGroup` / `Stack(hasDividers)` while solving Prism's `Omit<'className' | 'style'>`)*
       - `provenanceMode` *(dev/Studio emit only — `0` bytes in prod)*:
         - `"wrapper"` *(default)*: `<span data-pc-id="..." style={{ display: "contents" }}>` + union child bbox
         - `"attr"` *(mandatory for React Aria collection items like `SelectItem`, `MenuItem`, `Tab`, `ListBoxItem`, `ComboBoxItem`, `TreeRow`)*: emits `data-pc-id="..."` directly onto the component so React Aria's virtual Collection builder is never broken
         - `"none"` *(headless context providers like `DialogTrigger`)*: bbox computed from slotted children
       - `slotRenderParams`: e.g. `{ footer: ["close"] }` for React render-prop slots
     - **Icon symbols (`IconComponent`):** Paperclip `icon(...)` tokens can carry target symbol bindings (e.g. `icon(react: "@fourthplaces/prism-ui#AddIcon", sf: "plus", material: "add")`) so `icon: t.iconAdd` compiles to `import { AddIcon } from "@fourthplaces/prism-ui"` + `icon={AddIcon}` cleanly with zero raw JS expressions in `.pc`.
   - **`paperclip-native` (`target swiftui` / `target compose`):**
     - Lowers render-less `component` + `script(target: "swiftui" | "compose", import: ..., name: ...)` using declared `prop`/`slot` order (extending existing `extract_native_script`, `dev_provenance_file`, and `PlatformAdapterBinding`).
     - Supports `unlabeled` (Swift `_`) and `binding` (Swift `$prop`) inside `script(target: "swiftui", ...)`.
   - **`dotwork/brushwork` & `custom/*`:** Opt in or out via `EngineCapabilities.supports_external_scripts`.

3. **Layer 3 (Dev-Only Host Stage Adapters):**
   - **Web:** Mounted directly inside existing **`@dotwork/vite` (`libs/vite`) + `@dotwork/bundler-core` (`libs/bundler-core`)** at `/__dotwork/stage` (reusing virtual Draft Take HMR, `?take=` shadow-take rendering, red-screen immunity, and `PcSourceMap`), configured via `[surface.web] stage_url` in `dotwork.toml` and mounted transparently through Studio's existing `defineWebSurfacePlugin` (`Surface::Web`).
   - **Shared DOM CanvasBridge (`libs/code-runtime/src/domCanvasBridge.ts`, zero framework deps, Wall 22/24 compliant):**
     - Emits canonical `NodeRef` (`targetId`, `surfaceId`, `mountPath`, `runtimeId`, `virtId`, `sourceId`, `sourceFile`, `slotName`).
     - Union descendant bounding-box measurement for `display: contents` provenance wrappers; ancestor-walking `elementsFromPoint` hit-testing; `trapsFocus` first-click / `deep-select` drill-in; `document.body`-covering Design-mode event shield (so portaled `Dialog`/`Popover`/`Select` overlays stay safe); hides Next/Vite dev overlays; strict `parentOrigin` pinning + 128-bit bridge token validation (Wall 24).
   - **Zero-Trust Safe Mode:** Untrusted folders NEVER auto-connect to or spawn Vite/Xcode/Gradle; they open in Pure `.pc` Safe Mode (rendering `.pc` layout + clean labeled placeholder boxes for bodyless `script(...)` components) until explicit trust is granted.
   - **Native (iOS SwiftUI / Android Compose):** Reuses existing **`SURFACE_STREAM_PROTOCOL`** + **`DotworkDevDraftStore`** (`#if DEBUG` / `debugImplementation`) — **zero WebKit** in `DotworkDesigner` (Wall 15d).

---

## 3. Empirical Prism UI v1.0 Compatibility Mapping (All 461 Parts)

Audited across all **461 parts**, **3,676 props**, and **769 slots** in `fourthplaces/prism-ui/catalog/catalog.json`:

| Prism Catalog Construct | Count | Exact Paperclip Mapping |
|---|---|---|
| Root parts (`entry: "root"`) | 412 | `script(src: "@fourthplaces/prism-ui", target: "react", name: "<Name>", ...)` |
| Chart parts (`entry: "charts"`) | 49 | `script(src: "@fourthplaces/prism-ui/charts", target: "react", name: "<Name>", ...)` |
| `slots` with `kind: "text"` (`Button.label`, `Dialog.title`) | 461 | `prop <name>: string` (with `/** @inline */` on primary text slot) |
| `slots` with `kind: "parts" \| "any"` (`Card.children`, `Dialog.footer`, `ModuleFrame.actions`) | 308 | `prop <name>?: slot` (filled via direct children for `children` or `insert <name> { ... }`) |
| `props` with `role: "config" \| "content" \| "state"` (scalar/enum/icon) | ~1,647 | Typed `.pc` `prop` (`string`, `bool`, `number`, string-literal union from `options[]`, or `icon`) with `default` |
| `props` with `role: "data"` & JSON Schema in `$defs` | structured data | Named `public type` records in `prism-types.pc` + `@preview` sample fixtures |
| `props` with `role: "webOnly" \| "action" \| "logic" \| "render"`, hyphenated `aria-*`, or host-opaque types (`Set`, `Iterable`, `Date`, `Intl`) | ~1,150+ | **Omitted from `.pc`** — automatically available with 100% native TS types on `props.<namedInstance>` (`Partial<React.ComponentProps<typeof Comp>>`) |
| `IconComponent` props (`kind: "icon"`) | 53 | `prop <name>?: icon` resolved via `icon(react: "@fourthplaces/prism-ui#<Name>Icon", ...)` |
| React Aria collection items (`SelectItem`, `ComboBoxItem`, `MenuItem`, `Tab`, `ListBoxItem`, `MultiSelectItem`, `BoxSelectItem`, `SegmentedControlItem`, `TreeRow`, etc.) | ~25+ | `provenanceMode: "attr"` (never wrapped in `<span>`) |
| Hidden overlays (`Dialog`, `Drawer`, `Popover`, `AlertDialog`, `Menu`, `ContextMenu`) | ~10 | `@reveal(ancestor: <Comp>, prop: isOpen, value: true)` on body/footer slots |
| `placement.parents` / `slots[].accepts` | 138 sub-parts | `@parent(...)` / `@accepts(...)` static lint + Studio drop validation |
| `status: "deprecated"` | 40 | `@deprecated` (valid in existing `.pc`, hidden from top-level insert menu) |

---

## 4. Phased Implementation Plan (5 Minimal Vertical Slices)

1. **Slice 1 — Rust Compiler Core (`paperclip`, `paperclip-html`, `paperclip-native`):**
   - Support render-less `component` + `script(...)` (`render: None`), validate `render.is_some() || !scripts.is_empty()`, map `prop <x>: slot` → `insert <x>`, reject `override` into external interiors (`pc.override_external_component`), support `implements` conformance on render-less components, emit caller-site direct imports (zero barrel files), support `styleMode` (opt-in wrapper only when outer `style` present) & `provenanceMode: "wrapper" | "attr" | "none"`, support `icon(react: "pkg#Symbol")` target symbol emission, verify HTML Lens `<pc-node>` round-trip, and lower SwiftUI/Compose direct calls.
2. **Slice 2 — Prism UI v1.0 Importer & 100% 461-Part Verification (`scripts/prism-catalog-to-pc.mjs`):**
   - Generate `prism-tokens.pc` + `prism-types.pc` + `prism.pc` from Prism `catalog.json` + `tokens.json` and prove **all 461 parts** parse, validate, typecheck, and emit clean zero-runtime TSX + `.d.ts` (including gnarly screens with `ModuleFrame`, `Card`, `Button`, `Select`/`SelectItem`, `Tabs`/`TabList`/`TabPanel`, `Dialog`, `ChartCard`, `DataTable`).
3. **Slice 3 — Extend Existing `@dotwork/vite` + `@dotwork/bundler-core` with `/__dotwork/stage`:**
   - Add `patchNodeOverrides` & `selectNode` to `CanvasBridge`; build `@dotwork/canvas-bridge-dom` (full `NodeRef`, 5-tuple fence, `display: contents` union bbox, `trapsFocus`, `document.body`-safe Design shield, overlay hiding, settle debounce) + `@dotwork/stage-react`; wire `/__dotwork/stage` into `@dotwork/vite` and Pure `.pc` Safe Mode fallback into Studio.
4. **Slice 4 — Studio Designer Affordances & Shadow-Take `dotwork_verify`:**
   - Wire `@reveal`, `@inline`, `@treeLabel`, `@broadcast`, `@accepts`/`@parent`, `TargetStyleModel` group filtering, compact `dotwork_context` external-library summaries, and headless `dotwork_verify --visual` via Vite `?take=<shadowTakeId>`.
5. **Slice 5 — Generality Proof (Vue 3 + Native SwiftUI / Compose):**
   - Add `emit_vue_sfc` + `@dotwork/stage-vue` + `vue-component-meta` importer; wire `patchNodeOverrides` & `selectionReveal` into existing `SURFACE_STREAM_PROTOCOL` + `DotworkDevDraftStore` on SwiftUI/Compose.
