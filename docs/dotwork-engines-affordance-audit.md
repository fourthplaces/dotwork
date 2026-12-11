# Research Audit — All 18 Dotwork Engines & Their Required Studio Affordances

> **Status:** Phase 1D — Ground-Truth Engine Audit (extracted directly from `libs/html-host`, `libs/render-host`, `libs/particle-host`, `libs/rust/paperclip-native`, `engines/*`, and `examples/paperclip/**/schema.json`).  
> **Companion docs:** [studio-cleanroom-homework.md](studio-cleanroom-homework.md) · [paperclip-dsl-to-studio-map.md](paperclip-dsl-to-studio-map.md) · [studio-modular-controls-spec.md](studio-modular-controls-spec.md)

---

## 1. The 3 Clock Models (Directly Governing Playback & Motion Chrome)

Inspecting all 18 engines proves Studio must handle **three** distinct clock models — never forcing one timeline onto every engine:

| Clock Model | Real Engines | Studio Chrome Behavior |
|---|---|---|
| **`static`** | `html`, `swiftui`, `compose`, `custom/svg-studio` | **Zero simulation playbar.** Right Inspector shows `Motion` tab *only* when transitions or `blend`s exist; Preview Mode tests live user interaction (hover/click/scroll/responsive). |
| **`scrubbable`** | `dotwork/skin` (8 WGSL modules), `custom/lottie` | **Timeline Scrubber + Named Markers** (`start` / `duration`), Play/Pause/Loop, Driver Scrubbers (`time`, `scroll`, `signal:*`), exact frame/percent readout. |
| **`simulation`** | `dotwork/brushwork`, `custom/watercolor`, `custom/marker`, `custom/liquid-glass`, `custom/ferro-synth`, `custom/scene-3d`, `custom/meridian-globe`, `custom/pixel-platformer`, `custom/star-drifter`, `custom/solaris-arena` | **Paused in Design Mode** (so entities/washes/marks are calmly selectable & draggable), **Live 60fps in Preview Mode** with Play/Pause/Restart, Seed reroll, and (for playable games) an interactive **Controls / Keybindings HUD pill** (`previewController`). |

---

## 2. Complete 18-Engine Inventory Across 6 Archetypes

### Family 1 — Declarative Multi-Platform UI (3 Built-In Targets)
- **Engines:** `html` (`libs/html-host`), `swiftui` (`paperclip-native` + live macOS/iOS runner), `compose` (`paperclip-native` Android)
- **Surface / Clock:** DOM / Native Stream · `static` (Design) / `running` (Preview)
- **Tools & Drops:** `Select (V)`, `Container/Frame (F)`, `Text (T)`, `Comment (C)`, `Doodle (D)` · Drop image/PDF/SVG → *Embed Image Layer* or *Extract Palette Tokens*
- **Required Studio Affordances:**
  - Full visual **Design** tab (6-state Provenance, Active Compound State Bar, Shared Styles, Auto-Layout/Flex-Child/Grid-Child, Visual Spacing Box, Appearance + Squircle, Multi-Layer Fill/Glass/Stroke/Effects, Typography w/ Hover-Peek, Selection Colors)
  - Full **Properties** tab (Component Instance Swap, Typed Props, Slots/Inserts, Deep Overrides, Semantic Attributes like `href`/`src`/`placeholder`, Variants & Global Triggers, Used By)
  - Full **Motion** tab (State Transitions + Presets, `blend time` Keyframe Tracks, `blend <driver>` Scrubbers)
  - On-canvas Padding/Gap/Radius handles, Inline Text Editing, Multi-Breakpoint Synced Artboards, Component Workshop + State Matrix, Platform & A11y Preview HUD (`Web` / `iOS` / `Android` · `Contrast` / `Calm` / `No Blur` / `RTL`).

### Family 2 — Portable GPU Shaders & Painterly Media (2 Built-In + 1 Custom)
- **Engines:**
  - `dotwork/skin` (8 built-in WGSL modules: `currents-wgsl`, `omono-icon-wgsl`, `pop`, `poster`, `riso-print`, `screen-wgsl`, `specks-wgsl`, `tide-wgsl`) — `scrubbable`, `normalized` rectSpace
  - `dotwork/brushwork` (`libs/particle-host`) — `simulation`, multi-pass painterly layers
  - `custom/watercolor` (`examples/paperclip/engines/watercolor-sim`) — `portable-gpu`, `embedModes: ["layer", "texture"]`, elements `Paper`, `Wash`, `Wind`, signal trigger `signal:wet`, 3 named styles (`Midnight Lagoon`, `Golden Dawn`, `Stormy Ink`), 4-stage AI pipeline
- **Required Studio Affordances:**
  - **Schema-Driven Parameter Groups** (`Surface`, `Pigment`, `Drift`) with `@sweet` range highlights and **Seed Reroll**
  - **Multi-Element Spatial Scene Tree** (`Paper → Wash, Wind` — draggable on canvas!)
  - **Virtual Sub-Layers / Passes Strip Drawer** (horizontal pass thumbnails with visibility/solo/add)
  - **Pipeline Progress Strip** (only when `schema.pipeline.stages` is declared) + **Style Starter Picker** (`pipeline.styles`)
  - **Contextual Doodle Hint** (`doodleSemantics`: *"Draw loops for pigment washes · Arrows for wind drift"*)
  - **Signal / Driver Scrubbers** (`signal:wet`, `time`) + Metal/WebGPU cross-backend preview parity.

### Family 3 — Mountable Optical, Glass & Annotation Wrappers (5 Custom Engines)
- **Engines:**
  - `custom/liquid-glass` — `webgl2`, `bleed: 14`, `embedModes: ["wrapper", "layer"]`, `acceptsChildrenFrom: ["html"]` (`viscosity`, `refraction`, `edgeGlow`, `radius`, `accent`, `surfaceColor`)
  - `custom/ferro-synth` — `webgl2`, `layer: "both"`, `bleed: 22`, `acceptsChildrenFrom: ["html"]` (`magnetism`, `iridescence`, `fluidity`, `depth`, `coreColor`, `plasmaColor`, `goldColor`)
  - `custom/glass-key` (`meridian`) — `webgl2`, `layer: "underlay"`, `bleed: 6`, `acceptsChildrenFrom: ["html"]`
  - `custom/hud-glass` (`solaris-drift`) — `webgl2`, `layer: "underlay"`, `acceptsChildrenFrom: ["html"]`, `platforms: ["web"]`
  - `custom/marker` (`engines/marker`) — `2d`, `embedModes: ["layer"]`, elements `Stage` & `Mark` (`variant`, `seed`, `progress`, `taperStart/End`, `overshoot`, `bendMiddle`, `returnLength/Drift`, `showGuides`)
- **Required Studio Affordances:**
  - **Dual-Layer Surface Switcher** in Right Rail when mounted on UI (**`UI Layer` ↔ `Mounted Material`**)
  - **Wrapper Mount Controls:** Placement (`Underlay` · `Overlay` · `Both`), **Bleed (`px`)** with faint bleed-extent guide box on canvas, **Platform Support Badges** (`Web ✓` · `iOS Metal` · `Android fallback`), and 1-click **Detach Surface**
  - **Smart Material Sliders** (`Material`, `Optics`, `Stroke`, `Underline` groups) + **Seed Reroll** + optional **Guides Toggle** (`showGuides`).

### Family 4 — Interactive 3D & Geospatial Globes (2 Custom Engines)
- **Engines:**
  - `custom/scene-3d` (`Interactive 3D Studio`) — `webgl2`, `platforms: ["web"]`, `embedModes: ["layer", "overlay"]`, `clarifiers: 1`, `doodleSemantics`, groups: `Subject` (`form`), `Lighting` (`lighting`, `accentColor`), `Material` (`baseColor`, `metallic`, `roughness`), `Camera` (`spinSpeed`, `elevation`, `zoom`)
  - `custom/meridian-globe` (`Meridian 3D Globe`) — `webgl2`, `layer: "both"`, `bleed: 6`, `acceptsChildrenFrom: ["html"]` (`targetLon`, `targetLat`, `sunAngle`, `atmosphere`, `arcIntensity`, `spinSpeed`, `oceanColor`, `atmosphereColor`, `beaconColor`)
- **Required Studio Affordances:**
  - **Camera & Orientation Controls:** `AngleDial` for `sunAngle` / `elevation` / bearing, paired `Vec2` (`Lat / Lng`), `Vec3` (`Position / Rotation / Scale`) for multi-mesh 3D scenes, `Zoom` & `Spin Speed` sliders
  - **PBR Material & Lighting Controls:** `Lighting` visual pill selector (with Hover-Peek), `metallic`/`roughness` sliders, `baseColor`/`accentColor` token swatches
  - **Doodle Semantics Hint** (*"Strokes place silhouette · Arrows set orbit axis & spin"*) + **Clarifier Choice Card** (`schema.clarifiers`) when prompting AI
  - **Honest Platform Badge** (`WebGL2 · Web only` with fallback guidance if embedded in an iOS/Android project).

### Family 5 — Vector & Scrubbable Motion Graphics (2 Custom Engines)
- **Engines:**
  - `custom/svg-studio` — **`static`**, `hiddenInLayers` on `LayerOverride`, groups: `Artwork` (`src`, `styleMode`), `Stroke & Color`, `ViewBox` (`width`, `height`, `padding`, `showGrid`), custom `dropActions` & `exportFormats`
  - `custom/lottie` — **`scrubbable`**, `animate: true`, elements `ShapeLayer`, `TextLayer`, `Text`, `Marker` (`name`, `start`, `duration`), groups: `Appearance`, `Transform` (`x/y/w/h/radius/points/rotation/scale`), `Motion`, `Trim` (`trimStart`, `trimEnd`, `pathData`), `Typography`, custom `dropActions` & `exportFormats`
- **Required Studio Affordances:**
  - **Strict Static vs. Scrubbable Separation:** `svg-studio` shows **zero** timeline chrome; `lottie` automatically composes a **Timeline Scrubber with Named `Marker` Pills** (`intro`, `loop`, `outro`) and **Trim Path** sliders
  - **Virtual Sub-Layer Tree (`hiddenInLayers`):** Hides internal `LayerOverride` plumbing tags in the Layer Tree and surfaces selectable SVG/vector sub-layers directly
  - **Engine-Contributed Drop Actions & Export Formats:** Dropping an `.svg` or `.json` file triggers the engine's `dropActions`; Export Popover surfaces `SVG` / `Lottie JSON` chips automatically.

### Family 6 — Playable Interactive Games & Real-Time Arenas (3 Custom Engines)
- **Engines:**
  - `custom/pixel-platformer` — 8 selectable `.pc` entity types (`Level`, `Player`, `Platform`, `QuestionBlock`, `Pipe`, `Enemy`, `Coin`, `Flagpole`), `Physics & World`, `Spawn`, `Layout`, `Behavior`
  - `custom/star-drifter` — 5 selectable `.pc` entity types (`Arena`, `Ship`, `Asteroid`, `Drone`, `Beacon`), `Backdrop`, `Gameplay`, `Handling`, `Placement`
  - `custom/solaris-arena` — `webgl2`, 5 selectable `.pc` entity types (`SolarisArena`, `PlayerShip`, `EnemyDrone`, `BossShip`, `SolarShard`), `Atmosphere`, `Gameplay`, `Design`, `Transform`, `Combat`, `doodleSemantics` (*"Strokes carve flight paths · Arrows set drift/attack lanes"*), `clarifiers`
- **Required Studio Affordances:**
  - **Spatial Entity Authoring in Design Mode:** Simulation paused; every entity (`PlayerShip`, `BossShip`, `Platform`, `Coin`) is directly selectable on canvas, listed in the universal **TreeView**, draggable to reposition (`x`/`y`), and inspectable via grouped schema controls (`Combat`, `Physics`, `Handling`, `Design`) + **Add Entity** palette!
  - **Playable Preview Mode (`previewController`):** Switching to **Preview** starts the live 60fps game loop and morphs the Top/Bottom HUD to show a crisp **Restart** button + **Controls / Keybindings Chip** (`WASD · Space · Esc to stop`) — cleanly tearing down and restoring exact Design-Mode spawn positions on exit!

---

## 3. Summary of 5 New Studio Modules Unlocked by This Audit

Every single one of these 18 engines — plus any future engine a user creates via `dotwork new engine <name>` — works seamlessly out of the box with zero custom Studio code once we include these **5 modular affordances** in our clean-room Paperclip design:

1. **Clock-Adaptive Timeline / Playback Bar:** `static` (hidden) · `scrubbable` (Timeline + Named `Marker`s + Driver scrubbers) · `simulation` (Play/Pause/Restart + Seed + Preview Keybindings chip).
2. **Mounted Wrapper Dual-Layer Inspector:** `UI Layer ↔ Mounted Surface` toggle, Placement (`Underlay/Overlay/Both`), Bleed guide (`px`), Platform compatibility badges, Detach.
3. **Contextual Doodle Hint Pill:** Reads `schema.doodleSemantics` right into the Doodle Toolbar so sketching feels self-explanatory in every medium.
4. **Virtual Sub-Layer & Entity Tree Support:** Honors `hiddenInLayers` cleanly (SVG paths, Brushwork passes) and renders multi-entity scenes (3D objects, Watercolor washes, Game entities) with **Add Entity** pills in the exact same `TreeView`.
5. **Engine Starter Styles, Clarifiers, Drop Actions & Export Chips:** Plugs `pipeline.styles`, `clarifiers`, `dropActions`, and `exportFormats` directly into the existing **AI Shelf**, **Drop Menu**, and **Export Popover** — zero bespoke modals per engine!

---

## 4. Storytelling & Intent-Communication Insights (from `crcn/findinglight`)

Auditing [findinglight/docs/particle-studio.md](file:///Users/craig/Developer/crcn/findinglight/docs/particle-studio.md) and [engine-storytelling.md](file:///Users/craig/Developer/crcn/findinglight/docs/engine-storytelling.md) crystallizes the **3 crisp intent channels** between creator and AI (scaling seamlessly from desktop to phone/pencil):

1. **Knobs (Direct Tactile Control):** Immediate 60fps sculpting via the 14 universal controls.
2. **Comments / Pins (`C`):** Point directly at any element, doodle, or entity and iterate through focused back-and-forth dialogue — where your standing focus (Workshop vs. Scene) naturally defines whether edits apply globally or to this scene only.
3. **Doodle / Pen (`D`) + Sketch ↔ Rendered Lens:**
   - Draw freely with mouse, stylus, or phone finger/pencil (shapes, stick figures, flows, motion arrows) → AI produces an immediate first reading → select the doodle and narrate/refine in dialogue.
   - **Sketch ↔ Rendered Toggle:** Any scene with attached doodle intent can smoothly toggle between the author's raw **Sketch** strokes and the **Rendered** output so the sketch remains a living, editable source of truth.
4. **Optional Storytelling / Narration Module (Capability-Gated — Zero Bloat on UI Apps):**
   - For storybook/narrative projects (`dotwork/book` / Finding Light): a calm, collapsible **Manuscript & Cue Strip** (click any word/line to jump to its scene; first edit on an unmarked word mints a cue marker automatically), a **slim 4-state Voice Recorder row** (`Record / Attach` → `Recording` → `Timing` → `Play + Waveform`), and draggable **Page Cards**.

