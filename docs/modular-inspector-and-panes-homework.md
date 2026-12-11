# Design Homework: Modular Studio Panes, Universal Property Controls, Hover-Peek & Provenance

> **Status:** Design Homework (Step 2 of Design-First Process — Zero Solutioning)
> **Scope:** Unified Left/Right side-pane modules, comprehensive ergonomic property controls across HTML/CSS, Maps, 3D, and Mixed-Media custom engines, ephemeral live hover-peek previews, Webflow-grade property provenance/overrides/defaults, and reusable global triggers across variants and tokens.

---

## 1. Problem & Non-Goals

### The Real User Job
Dotwork Studio is a universal visual design tool where one canvas can contain HTML/CSS interfaces, iOS SwiftUI / Android Compose screens, interactive geospatial maps, real-time 3D scenes, living Brushwork illustrations, and custom mixed-media shader wrappers.

Today, visual controls and side panels tend to grow ad-hoc per feature (separate trees for Pages vs. Layers, bespoke inputs per panel, raw property strings, unclear inheritance when a style comes from browser defaults vs. a parent component vs. an instance override). A designer coming from **Framer, Figma, or Webflow** expects:

1. **One cohesive modular grammar for both side panes** — Left and Right panes built from the same composable chrome (Pane → Section → Module → Control), with one ergonomic Tree View powering Pages, Layers, Components, and Tokens.
2. **Framer/Figma-caliber property controls** covering the complete surface area of HTML/CSS, Maps, 3D engines, and custom mixed-media engines — extracted into the smallest set of ultra-ergonomic, reusable input primitives rather than hundreds of one-off widgets.
3. **Instant ephemeral Hover-Peek** — hovering over a font family, color token, easing curve, lighting preset, or blend mode previews it live on the canvas before committing, with zero history clutter.
4. **Webflow-caliber Property Clarity (Defaults, Cascade, Tokens, Overrides)** — seeing at a glance *where* every value came from (browser/engine default, inherited/cascaded, token-bound, locally authored, or overridden in a variant/instance), inspecting the exact origin chain, and resetting cleanly in one click.
5. **Reusable Global Triggers** — defining breakpoints and environment conditions (`mobile`, `tablet`, `desktop`, `dark`, `highContrast`, `reducedMotion`, `hover`) once and applying them consistently across both **Component Variants** and **Design Token Variants**.
6. **Seamless Mixed-Media Adaptation** — selecting any element (an HTML button, a 3D mesh, a Map camera, or an HTML button wrapped inside a custom WebGL2 shader) naturally shows the exact sections and controls for that element's active engine(s) without mode confusion.

### Explicit Non-Goals (v1)
- **Not a full IDE code editor inside the inspector:** Raw CSS/shader source code remains a separate escape hatch; the Design tab prioritizes direct, scannable, ergonomic visual controls.
- **Not arbitrary node-graph visual programming (Blueprint/ShaderGraph) inside the right pane:** Custom shader/game internals stay authored in engine code or via AI, surfacing curated typed controls in the inspector.
- **Not a bespoke hand-coded panel per custom engine:** Third-party and AI-created custom engines must get first-class Framer-grade controls, hover-peek, and provenance automatically from their declared property metadata.
- **Not CSS DevTools specificity math quizzes:** Provenance shows human-readable origin chains ("Default `<button>` → `PrimaryButton` → `mobile` override"), not raw browser stylesheet line numbers.

---

## 2. Required User Affordances

### A. Unified Side-Pane & Structural Modules (Left & Right Panes)
1. **Shared Pane Chrome:** Both Left and Right panes share the same container, tab bar, header, scroll behavior, resizable width, collapse/expand toggle, and empty/loading states.
2. **Collapsible Section Module:** Consistent header (title, optional count/modified dot, `+` add action, collapse chevron, optional `...` menu) with remembered open/closed state per section.
3. **Universal Tree View Module:** One unified, keyboard-navigable tree supporting:
   - Expand/collapse chevrons (`←`/`→`), multi-select (`⇧`-click, `⌘`-click), inline double-click rename, drag-and-drop reorder/reparent with drop-line & inside-container highlights, visibility eye toggle, lock toggle, filter/search input, and context menu.
   - Powers **Pages / Files**, **Layers** (including mixed-media child engines and virtual engine sub-layers), **Component Library**, and **Token / Trigger Hierarchies**.
4. **Reusable Action & Header Modules:**
   - **Segmented Button Bars** (icon or short-label mutually exclusive toggles, e.g., alignment, flex direction, projection mode).
   - **Chip / Pill Rows** (quick-toggle tags, presets, active variants, filter pills).
   - **Icon Action Buttons** (with tooltip + keyboard shortcut hint).
   - **Anchored Popover Flyouts** (for rich pickers: Color/Gradient, Typography font picker, Easing curve editor, Provenance chain, Trigger editor — always clamping inside viewport bounds and closing cleanly on `Esc` or outside click).
   - **Inline Section Adders (`+`)** (progressive disclosure: optional properties like Shadows, Filters, Borders, Lighting Passes, or Pseudo-states stay hidden until added, keeping the pane calm).

---

### B. Comprehensive Domain Property Audit → Extracted Atomic & Compound Controls

Every property across **HTML/CSS**, **Geospatial Maps**, **3D Engines**, and **Mixed-Media Custom Engines** maps onto a finite, rock-solid catalog of **Atomic Inputs** and **Compound Controls**:

#### 1. Domain Property Coverage
| Domain | Core Editable Property Groups |
|---|---|
| **HTML & CSS Elements** | **Layout:** Display (`flex`, `grid`, `block`, `none`), Direction, Wrap, Align/Justify (3×3 matrix), Gap, Grid Columns/Rows/Tracks. **Position & Size:** Position (`relative`, `absolute`, `fixed`, `sticky`), Pin/Constraints (T/R/B/L), Width/Height (`Fixed`, `Fill`, `Fit`, `%`, `auto`), Min/Max, Aspect Ratio, Overflow (`visible`, `hidden`, `scroll`, `clip`), Z-Index. **Spacing:** Padding & Margin (linked all, H/V split, or 4-side T/R/B/L). **Typography:** Font Family (with rendered font preview), Weight, Size, Line Height, Letter Spacing, Align, Transform, Decoration, Color, Truncation/Clamp. **Appearance:** Opacity, Fill (Solid, Linear/Radial/Conic Gradient, Image), Blend Mode, Cursor, Pointer Events, Visibility. **Border & Radius:** Width (uniform or 4-side), Style, Color, Radius (uniform or 4-corner). **Effects:** Box Shadow / Text Shadow (repeatable stack), Blur / Backdrop Blur, CSS Filters (Brightness, Contrast, Saturate, Hue). **Transform & Motion:** Translate X/Y, Rotate, Scale X/Y, Skew, Origin, Variants, Transitions & Keyframe Blends. **Element Semantics:** `<a>` (`href`, `target`), `<img>` (`src`, `alt`, `objectFit`), `<input>` (`type`, `placeholder`, `value`, `disabled`), `<button>` (`type`, `disabled`), `<video>` (`src`, `autoplay`, `loop`, `muted`), ARIA label/role. |
| **Map / Geospatial Components** | **Camera / Viewport:** Center Latitude & Longitude, Zoom level, Pitch (tilt angle), Bearing (compass heading), Bounds/Padding, Projection (`mercator`, `globe`, `orthographic`). **Style & Atmosphere:** Basemap theme/preset, Day/Night sun angle, Fog/Atmosphere glow, Terrain exaggeration. **Data Layers & Overlays:** Layer visibility list (roads, labels, 3D buildings, heatmaps, routes, arcs), Marker/Pin placement & icon/color, Route arc height/animation speed, Cluster radius. **Interaction:** Pan/Zoom/Rotate locks, Inertia damping, Fly-to target bookmark. |
| **3D Engine Elements** | **Transform (3D):** Position (`X, Y, Z`), Rotation (`X, Y, Z` Euler degrees), Scale (`X, Y, Z` with uniform lock). **Subject / Geometry:** Mesh/Asset URL or procedural form (`torus-knot`, `prism`, `glb`), Sub-mesh/Material slot selection, Animation Clip & Playback speed/loop. **Camera:** Projection (`perspective`, `orthographic`), FOV, Near/Far clip, Orbit Target (`X, Y, Z`), Auto-turntable speed, Damping. **PBR Material:** Base Albedo Color / Texture, Metallic, Roughness, Emissive Color & Intensity, Transmission / Glass IOR, Clearcoat, Wireframe / Double-sided toggle. **Lighting & Environment:** Studio Light Preset, HDRI Environment map, Exposure, Key/Fill/Rim Light Direction (spherical/angle), Color & Intensity, Shadow softness. **Post-Processing:** Bloom threshold/intensity, Vignette, Tone mapping, Anti-aliasing. |
| **Mixed-Media & Custom Engines** | **Host Composition (when mounted inside HTML/Native):** Layer Placement (`underlay` behind children, `overlay` over children, `both`), Bleed padding (px), Wrapper vs. Standalone sizing, Pointer pass-through. **Engine-Specific Controls:** Auto-generated from `schema.json` — simulation speeds, shader uniforms, refraction/frost, particle counts, physics gravity/damping, game entity stats (`hp`, `fireRate`, `shape`), palette roles, playtest cues/states. |

#### 2. Extracted Reusable Control Primitives (The Ergonomic Core)
Every single property above reduces cleanly to **14 ergonomic controls**:
1. **Scrubbable Number / Length Input:** Direct numeric entry + drag-on-label/prefix scrubbing (`⇧` for 10×, `⌥` for 0.1× precision) + inline unit switcher (`px`, `%`, `rem`, `vw`, `vh`, `fr`, `deg`, `s`, `ms`, `auto`, `fill`, `fit`) + simple math expressions (`120/2`, `+16`).
2. **Slider + Readout:** Bounded continuous range with optional "sweet-spot" band highlight, click-to-type exact value, and double-click to reset to default.
3. **Linked Vector Input (`Vec2`, `Vec3`, `Quad`):** Compact 2-value (`X/Y`, `W/H`, `Lat/Lon`), 3-value (`X/Y/Z` 3D transform), or 4-value (`T/R/B/L` padding/margin/radius) with a 1-click **Uniform ↔ Split (All / H+V / 4-Side)** toggle.
4. **Angle / Compass Dial:** Circular miniature drag dial + degree input (handles CSS gradients, 2D rotation, map bearing, sun azimuth, light direction).
5. **Color & Fill Picker:** Swatch + hex/opacity readout opening an anchored flyout with: Solid Color (HSB/HSL/OKLCH/Hex + Eyedropper), Multi-Stop Gradient Editor (angle + draggable stops), Image/Texture fill, **Design Token Swatches tab**, and live hover-peek across swatches.
6. **Segmented Control / Button Bar:** 2–5 mutually exclusive compact options (icons or short labels), e.g., Flex Direction, Text Align, Ship Silhouette, Projection.
7. **Searchable Select / Dropdown (with Rich Preview):** For 6+ options (Font Family rendered in its own typeface, Blend Mode, Basemap Style, 3D Preset, Cursor) — **with live hover-peek as you move through options or arrow-key through the list**.
8. **Toggle / Boolean Switch:** Crisp binary switch (Clip content, Wireframe, Autoplay, Spin lock).
9. **Text / URL / Asset Input:** Single-line or multi-line text, URL/asset picker (image, `.glb`, `.json`, font), with token/prop binding button.
10. **Alignment Matrix (3×3) & Constraint Pin Widget:** Visual 9-dot alignment grid for Flex/Grid alignment + Framer/Figma-style edge-pinning diagram for absolute positioning.
11. **Repeatable Layer Stack:** Add (`+`), reorder (drag), toggle visibility (eye), and delete (`−`) stacked items — powers Box Shadows, Multiple Fills, CSS Filters, Map Layers, and 3D Light Rigs.
12. **Typography Compound Module:** Curated Framer-style compact grid combining Font Family (hover-peek), Weight, Size, Line Height, Letter Spacing, Alignment bar, Transform/Decoration, and Text Style/Token binding.
13. **Easing / Motion Curve Picker:** Visual cubic-bezier + spring physics curve preview (`duration`, `bounce` / `stiffness` / `damping`) with interactive handle drag and hover-peek replay.
14. **Variant & Trigger Picker (Specialized Module):** Active state/variant switcher, `+ New Variant`, trigger condition chips (`:hover`, `mobile`, `dark`, prop conditions), and live state preview toggle.

---

### C. Live Hover-Peek ("Ephemeral Preview")
1. **Hover-to-Preview Before Committing:** Moving the pointer (or pressing `↑`/`↓` keys) across items in a **Font picker**, **Color/Token swatch grid**, **Blend Mode list**, **3D Lighting / Arena Theme preset**, **Easing curve**, or **Variant/Style mixin list** immediately renders that candidate live on the stage.
2. **Clean Instant Revert:** Moving the pointer off the list, clicking outside, or pressing `Esc` immediately restores the exact committed value on stage with zero leftover artifact.
3. **Zero Side Effects:** Hover-peeking MUST NEVER create an Undo history entry, mark the document dirty, write to disk, or broadcast transient hover noise to other multiplayer collaborators on the canvas.
4. **Click / Enter to Commit:** Clicking an option (or pressing `Enter`) smoothly promotes the peeked value into a real atomic, undoable edit (no visual flash/double-render).

---

### D. Property Provenance, Computed Defaults & Overrides (Webflow-Grade Clarity)
1. **Computed Default Awareness:** When inspecting an HTML element (like `<button>` or `<h1>`) or a 3D/custom engine element, the inspector clearly shows the effective computed value (e.g., browser default `font-size: 13.33px`, `background`, `border`, or schema default `metallic: 0.82`) as a subtle placeholder/default value — never leaving every field blank as if the element has no styling.
2. **Distinct Color-Coded Property States:** Every property label carries a clear, consistent visual indicator (label color + subtle pill/dot) communicating its exact source:
   - **Default / Unset** *(muted neutral gray)*: Coming from browser User-Agent defaults (HTML) or engine schema defaults (3D/Map/Custom).
   - **Inherited / Cascaded** *(warm amber)*: Flowing down from an ancestor HTML element (CSS cascade like `color`/`font-family`), a parent component definition, or an extended style mixin.
   - **Token-Bound** *(emerald / teal badge)*: Bound to a named design token (`t.plasma`, `t.radiusCard`), showing both the token name and resolved preview swatch/value.
   - **Locally Authored** *(crisp blue)*: Explicitly set directly on this element in its base state.
   - **Variant / Trigger / Instance Override** *(vivid violet / magenta)*: Overridden specifically inside the currently active Variant/Trigger (e.g., `mobile`, `:hover`, `dark`) or on a component instance (`override`).
   - **Mixed (Multi-Selection)** *(striped/italic "Mixed" badge)*: Two or more selected elements hold different values for this property; editing overwrites all selected cleanly.
3. **Click Label → Provenance & Reset Popover (Webflow Pattern):**
   - Clicking any non-default property label opens a compact popover showing:
     - **Current value & origin badge** (e.g., *"Overridden in `mobile`"* or *"Inherited from `BaseButton`"*).
     - **Full Inheritance Chain** top-to-bottom (e.g., `Browser Default` → `tokens.ink` → `BaseButton` → **`mobile` (active)**), with struck-through overridden layers.
     - **1-Click "Reset"** (or `⌥`-Click directly on the label!) to strip the local override and fall back cleanly to the parent/inherited/default value.
     - **1-Click "Go to Origin"** to jump directly to the parent component, mixin, or token where an inherited value is defined.
     - **1-Click "Promote to Token"** when a raw color/spacing/font value is locally set.
4. **Hovering "Reset" Peeks the Fallback:** Hovering the Reset button in the provenance popover ephemerally peeks what the element will look like once reverted to its inherited/default value!

---

### E. Reusable Global Triggers (Variants + Tokens)
1. **First-Class Named Triggers:** Users can define reusable triggers once at project/theme level — e.g.:
   - **Viewport / Breakpoint:** `mobile` (`<= 768px`), `tablet`, `desktop`, `compact`
   - **Environment / Preference:** `dark`, `light`, `highContrast`, `reducedMotion`, `rtl`
   - **Interaction / Device:** `hover`, `focus`, `pressed`, `touch`
   - **Custom / Data / State:** Component prop or app-state conditions (`isLoading`, `alertLevel == "critical"`)
2. **Shared Across Variants AND Tokens:**
   - A **Component Variant** can attach one or more reusable triggers (e.g., `Card` adapts layout under `mobile`, lifts under `hover`).
   - A **Design Token** can vary its value under those exact same triggers (e.g., `t.surface` switches under `dark`, `t.pagePadding` tightens under `mobile`, `t.motionDuration` drops to `0s` under `reducedMotion`).
   - Editing the `mobile` breakpoint threshold in one place (`768px` → `640px`) updates every token and component referencing `mobile` automatically.
3. **Live Stage Trigger Preview Bar:** Users can toggle any combination of global triggers (`mobile + dark + reducedMotion`) in the Studio toolbar to preview and author overrides live on canvas.

---

### F. Multi-Engine & Mixed-Media Selection Adaptation
1. **Automatic Engine-Aware Sections:** Selecting an element inspects its target engine and dynamically composes the Design tab:
   - Selecting an **HTML `<div>`** shows Layout, Size, Spacing, Appearance, Border, Effects, Transform, and Variants.
   - Selecting an **HTML `<button>`** adds Button semantics & interactive pseudo-states (`:hover`, `:active`, `:focus-visible`).
   - Selecting a **Map** shows Camera (Lat/Lon/Zoom/Pitch/Bearing), Projection, Atmosphere, and Map Layers.
   - Selecting a **3D Mesh** shows 3D Transform (X/Y/Z), PBR Material, Lighting, and Geometry.
   - Selecting a **Mixed-Media Wrapper** (e.g., a WebGL2 `HudGlass` wrapping an HTML `<button>`) clearly separates the **Surface / Shader section** (`Tint`, `Refraction`, `Bleed`, `Layer: Underlay/Overlay`) from the **HTML Layout & Typography sections** without hiding either!
2. **Engine Identity Pill:** A quiet pill at the top of the Inspector always identifies the selected element's type and engine (`button · HTML`, `PlayerShip · Solaris Arena`, `Scene3D · 3D Studio`) so the user is never disoriented when moving across mixed-media boundaries.

---

## 3. End-to-End User Flows

### Flow 1 — Hover-Peeking Typography & Committing Cleanly
1. User selects a headline `<h1>` inside an HTML page.
2. Design tab opens showing Typography with `Inter` displayed in warm amber (inherited from `body` / `t.fontSans`).
3. User clicks the Font Family selector; a searchable popover opens listing fonts rendered in their own typefaces.
4. User moves the mouse (or presses `↓`) over `Space Grotesk`, `Instrument Serif`, and `Geist Mono`. On each hover, the stage headline updates live in <16ms so the designer evaluates visual hierarchy in context.
5. User presses `Esc` while hovering `Geist Mono` → stage instantly snaps back to `Inter`; Undo history count does **not** change.
6. User re-opens the picker, hovers `Space Grotesk`, and clicks → commits as a single undoable local edit; the `Font` label turns **blue** (Locally Authored).

### Flow 2 — Inspecting & Resetting a Nested Variant Override (Webflow Pattern)
1. User toggles the global `mobile` trigger on in the top bar.
2. User selects a `Card` instance's `padding` (currently amber `24px`, inherited from base) and scrubs it down to `14px`.
3. The `Padding` label turns **violet** (Variant Override for `mobile`).
4. Later, another designer selects that card while `mobile` is active and wonders why `padding` is `14px` instead of `24px`.
5. They click the violet `Padding` label → Provenance Popover displays:
   - `Base Card`: ~~`24px`~~ (`t.spaceLg`)
   - **`mobile` Override (active)**: `14px`
6. Hovering **Reset** ephemerally previews `24px` on the canvas; clicking **Reset** removes the `mobile` override cleanly, returning the label to amber `24px` (or `⌥`-Click on the label does it in one gesture).

### Flow 3 — Defining a Global Trigger Once & Using It in Both Tokens and Variants
1. User opens the Triggers section in the Left Pane and defines `compact` (`@media (max-width: 640px)`).
2. In Tokens, user adds a `compact` value to `t.spaceSection` (`48px` → `20px`).
3. On `HeroBanner`, user adds a variant bound to the existing `compact` trigger and switches `Flex Direction` from `Row` to `Column`.
4. User toggles `compact` in the stage preview bar → both the token spacing and the flex direction flip simultaneously.
5. Later, user adjusts `compact` from `640px` to `720px` in one place → every token and component using `compact` updates together.

### Flow 4 — Designing Across Mixed Media (HTML + WebGL2 Wrapper + 3D Mesh)
1. User selects an HTML `<button>` wrapped inside `custom/hud-glass`.
2. Right Inspector shows an identity header (`button · HTML inside HudGlass · WebGL2`) with both the HTML Layout/Typography controls and a collapsible **Surface Material (HudGlass)** section (`Glass Tint`, `Energy`, `Corner Radius`).
3. User hovers color token swatches in `Glass Tint` → live WebGL2 shader refracts each candidate tint ephemerally in real time!
4. Next, user selects a `Scene3D` element on the same page → Design tab seamlessly swaps to 3D sections (`Subject`, `Lighting`, `Material`, `Camera`) using the exact same scrubbed numbers, segmented bars, color pickers, and hover-peek mechanics.

### Flow 5 — Discovering & Overriding Browser User-Agent Defaults
1. User drops a brand-new bare `<button>` onto an HTML page.
2. Instead of blank inputs, the Design tab shows subtle neutral-gray computed defaults (`Background: #efefef`, `Border: 1px solid #767676`, `Font: 13.33px system-ui`, `Padding: 1px 6px`) tagged as `Browser Default`.
3. User clicks `Background` and picks `t.plasma` → the label turns **emerald** (Token-Bound), overriding the UA default cleanly.

### Flow 6 — Multi-Selection Bulk Edit Across Heterogeneous Nodes
1. User shift-selects 3 cards in the universal Tree View (`cardA`, `cardB`, `cardC`) where `cardA` has `borderRadius: 12px` and `cardB/C` have `16px`.
2. Right Inspector shows only shared applicable sections; `Corner Radius` displays `Mixed`.
3. User drags the `Corner Radius` scrubber to `20px` → all 3 cards update in one coalesced 60fps drag and commit as a single atomic Undo step (`⌘Z` restores `12px`, `16px`, `16px` individually!).

### Flow 7 — Scrubbing a Number Input & Cancelling Mid-Drag
1. User begins dragging left/right on `Metallic` or `Padding` label.
2. Stage updates smoothly at 60fps during drag.
3. User presses `Esc` before releasing mouse (or hits `⌘Z` after releasing) → value reverts cleanly to its exact pre-drag state with zero intermediate history clutter.

### Flow 8 — Reordering & Reparenting Across the Unified Tree View
1. User drags a `MetricTile` layer inside the Left **Layers** tree and drops it into a `GridContainer`.
2. A crisp insertion bar (between siblings) or container highlight (inside parent) previews exact drop placement; auto-expand triggers after hovering a collapsed parent for 500ms.
3. Same tree interactions work identically in **Pages** (reordering/nesting files) and **Tokens** (grouping tokens).

### Flow 9 — Keyboard-Only Power User Editing
1. User selects a node, presses `Tab` to step through Inspector controls, types `24+8` in `Padding` and hits `Enter` → evaluates to `32px`.
2. Presses `↑` / `↓` (`⇧↑` for ±10) to nudge numeric values live on stage; presses `⌘Z` immediately while focus is on a slider or dropdown without having to click away.

### Flow 10 — Collaborative Recovery (Concurrent Edit During Hover-Peek)
1. Designer A is hovering over font presets in the Font picker (ephemerally peeking `Playfair Display`).
2. Simultaneously, Designer B (or an AI agent) commits a color change to the same headline.
3. Designer A's hover-peek stays cleanly layered over Designer B's new color; when Designer A moves the cursor away, the canvas reverts to Designer B's committed color + the original font — never overwriting Designer B's edit!

---

## 4. Adversarial & Edge Scenarios

1. **Hover-Peek Leak / Stuck State:** What if the user hovers a font/preset, then switches browser tabs (`blur`), presses `⌘Tab`, deletes the selected node, or switches pages before `mouseleave` fires? *Must auto-clear ephemeral peek immediately on blur, selection change, page switch, unmount, or `Esc`.*
2. **Heavy Engine During Hover-Peek (3D / Shader / Native iOS/Android):** What if hovering 10 items in 500ms triggers slow recompiles (e.g., SwiftUI native preview compile or loading a remote Google Font)? *Rapid hover-peeks must debounce/coalesce and cancel stale in-flight previews so slow targets never stutter or flash an old hovered option after the mouse moved on.*
3. **CSS Cascade vs. Computed Default Disambiguation:** On HTML, `color` inherits down the DOM tree whereas `background` does not; `<button>` has UA default `background` and `border`, while `<div>` has `transparent`. *The inspector must never mislabel a non-inherited UA default as "Inherited from Parent", nor show `rgba(0,0,0,0)` on a `<div>` as if the user authored transparent black.*
4. **Resetting a Property Inside a Variant When Base Is Also Set:** If `Base` has `color: blue`, and `mobile` overrides `color: red`, resetting `color` while `mobile` is active must delete ONLY the `mobile` override (falling back to `blue`), NOT wipe `Base`!
5. **Resetting a Property on a Component Instance Override:** On an instance `<Card hero />`, resetting an overridden child's text or style must delete the `override` rule so the child re-inherits from the master `Card` component, without mutating the master component.
6. **Deleting or Renaming a Global Trigger In Use:** What if the user deletes `mobile` while 14 components and 6 tokens reference it? *Must warn with exact usage count and offer either safe rename-all or clean unlink — never leaving silent broken references.*
7. **Conflicting Active Triggers:** What if a user toggles both `mobile` and `tablet` (or `light` and `dark`) simultaneously in preview, or two variants override the same property? *Must show clear precedence order in the Provenance popover so the designer always knows which trigger won and why.*
8. **Mixed-Engine Multi-Selection:** User selects an HTML `<div>` AND a `Scene3D` node together. *Must show only truly shared host properties (e.g. outer box positioning/opacity/visibility) + a clear count badge (`2 mixed items`), never showing broken 3D material sliders that fail on the `<div>`.*
9. **Locked Properties / Read-Only Collaborator (`Commenter`):** When a collaborator has `Commenter` permissions or a property is locked against AI/edits, controls must still let them inspect values and provenance chains cleanly while preventing mutation (and explaining why it's locked).
10. **Huge Scenes (1,000+ Layers or 500+ Tokens):** Opening the Tree View or Token Color Picker in a large design system must stay 60fps with instant search filtering — no DOM freezes or laggy hover states.
11. **Unit Conversion Sanity:** Switching a width from `240px` to `%` (or `auto` → `px`) should convert sensibly using the element's current rendered size (e.g. `240px` in a `480px` parent becomes `50%`) rather than blindly jumping to `240%` and exploding the layout!
12. **Custom Engine Throwing During Ephemeral Peek:** If a third-party custom engine rejects an invalid peek value, the stage must isolate the error and cleanly restore the last valid committed state without crashing the Studio pane.
13. **Circular Token or Trigger References:** Attempting to bind Token A → Token B → Token A (or Trigger A referencing Trigger B referencing Trigger A) must be blocked in the picker with a clear inline message before committing.
14. **Coalesced Scrubbing + Undo Granularity:** Scrubbing a slider across 120 frames in 2 seconds must feel 60fps live on stage, yet pressing `⌘Z` once must undo the entire scrub back to the starting value — never requiring 120 `⌘Z` presses!

---

## 5. Behavioral Quirks & Hard Invariants

1. **Invariant 1 — Zero Dirty State from Hover-Peek:** Ephemeral previews must NEVER push to Undo/Redo history, never trigger disk saves, and never broadcast transient mutations to remote peers.
2. **Invariant 2 — Exact Revert Guarantee:** Exiting a hover-peek (via `mouseleave`, `Esc`, window `blur`, selection change, or page switch) MUST restore the exact committed visual state in all engines (HTML, WebGL2, 3D, Map, Native).
3. **Invariant 3 — Single Undo Per Continuous Gesture:** Scrubbing a number, dragging a color picker wheel, or sliding a 3D metallic slider commits **1** Undo step on pointer-up, and pressing `Esc` mid-drag cancels completely.
4. **Invariant 4 — `⌘Z` Always Works on Non-Text Controls:** Sliders, segmented button bars, color swatches, toggles, and dropdown triggers must never swallow `⌘Z` / `⌘⇧Z` Undo/Redo; only active text-typing fields (`<input type="text">`, `<textarea>`) own local text undo while typing.
5. **Invariant 5 — Honest Provenance Colors:** Every control label color must correspond 1-to-1 with real resolved provenance (`Default` vs. `Inherited/Cascaded` vs. `Token` vs. `Local` vs. `Variant/Instance Override`). Never fake "Local" on a browser default or hide an active override behind a gray label.
6. **Invariant 6 — Scope-Safe Reset:** Resetting a property ONLY removes the declaration at the currently active editing scope (active Variant, Instance Override, or Local Base) — never destructively mutating a parent component or token definition by accident.
7. **Invariant 7 — Zero Popover Clipping:** Every anchored flyout (Color Picker, Font Picker, Provenance Chain, Trigger Menu) must flip/clamp inside the viewport and never get cut off by screen edges or the bottom stage control bar.
8. **Invariant 8 — Zero Layout Explosion on Unit Switch:** Changing `px ↔ % ↔ rem ↔ auto/fill/fit` computes a sane equivalent value from live rendered geometry when available.
9. **Invariant 9 — Uniform Pane Modularity:** Pages, Layers, Components, and Tokens share one Tree View interaction model (shortcuts, multi-select, drag-drop, rename); Left and Right panes share one Panel/Section/Control grammar.
10. **Invariant 10 — Engine-First Extensibility:** Adding a brand-new engine (Map, 3D, Game, Audio Visualizer, Shader) requires **zero** custom React panel code in Studio to receive all 14 ergonomic control primitives, hover-peek, provenance badges, and coalesced Undo.
11. **Invariant 11 — No Focus Hijacking During Live Previews:** Hovering options or scrubbing sliders must not steal focus away from keyboard navigation or collapse open popovers unexpectedly.
12. **Invariant 12 — Calm Progressive Disclosure:** Rare/advanced properties (Shadows, Filters, Backdrop Blur, Pseudo-States, Custom Attributes, Lighting Passes) remain collapsed or behind `+` until added, keeping the default inspector scannable in under 2 seconds.

---

## 6. Reference Catalogue: `webstudio-is/webstudio`

Direct audit of the open-source [webstudio-is/webstudio](https://github.com/webstudio-is/webstudio) builder confirms strong convergence and surfaces several high-value patterns to adopt:

### A. 18 Style Panel Sections (`apps/builder/app/builder/features/style-panel/sections/sections.ts`)
1. `layout` (Display, Flex/Grid container, Gap, Alignment)
2. `flexChild` (Grow, Shrink, Basis, Align Self, Order — shown contextually when parent is Flex)
3. `gridChild` (Column/Row span & placement, Justify/Align Self — shown contextually when parent is Grid)
4. `listItem` (List style type/position/image — shown contextually on `<li>`/`<ul>`/`<ol>`)
5. `space` (Visual 4-side Margin & Padding box with Alt/Shift mirror scrubbing)
6. `size` (Width, Height, Min/Max, Overflow, Aspect Ratio, Object Fit/Position)
7. `position` (Static/Relative/Absolute/Fixed/Sticky, Inset T/R/B/L, Z-Index, Float/Clear)
8. `typography` (Font Family, Weight, Size, Height, Spacing, Color, Align, Decoration, Transform, Wrap)
9. `textShadows` (Repeatable stack)
10. `backgrounds` (Repeatable stack: Solid, Gradient, Image, Clip, Blend Mode)
11. `borders` (Width, Style, Color — uniform or per-side — plus 4-corner Border Radius)
12. `boxShadows` (Repeatable stack: Inset/Outset, X, Y, Blur, Spread, Color)
13. `filter` (Repeatable CSS Filter stack: Blur, Brightness, Contrast, Saturate, Hue-Rotate, etc.)
14. `backdropFilters` (Repeatable Backdrop Filter stack)
15. `transitions` (Repeatable CSS Transition stack: Property, Duration, Easing, Delay)
16. `transforms` (Repeatable 2D/3D Transform stack: Translate, Rotate, Scale, Skew, Origin, Perspective)
17. `outline` (Outline Width, Style, Color, Offset)
18. `advanced` (Cursor, Pointer Events, User Select, Isolation, Mix Blend Mode, Clip Path, Custom/Unlisted CSS properties + `ShowMore` disclosure)

### B. 5-State Provenance & Override Model (`property-label.tsx` + `style-source-color.ts`)
Webstudio distinguishes **5 semantic property origin states** (deriving hues cleanly from the theme accent in OKLCH so they never collide with error/warning semantics):
- **`local`**: Defined directly on the active style source / state.
- **`overwritten`**: Defined here, **but a higher-precedence declaration** (e.g. a later token, local override, or stronger state) currently wins! *(Crucial edge state we should include alongside our 5 states!)*
- **`remote`**: Inherited or cascaded from another style source, larger breakpoint, state, or parent element.
- **`preset`**: Component / system default value.
- **`default`**: Browser User-Agent default or CSS initial value.
- **Plus:** `ResettableLabel` (`⌥`-click instant reset), `PropertyInfo` tooltip/popover showing exact source + computed `usedValue` vs `cascadedValue` (`computed-value-preview.ts`), and `PropertyStatusIndicator` badges for experimental/non-standard/obsolete properties.

### C. Ephemeral Hover-Peek (`use-style-data.ts`)
- Unified `isEphemeral: true` preview mode writing into a dedicated `$ephemeralStyles` store completely decoupled from committed document mutations and Undo history, auto-cleared on commit, lock, or exit.

### D. Core Controls & Design-System Primitives (`style-panel/controls`, `settings-panel`, `packages/design-system`)
- **Style Controls (11 + Value Input Engine):** `color`, `font-family`, `font-weight`, `image`, `menu`, `position`, `select`, `text`, `toggle-group`, `toggle`, `repeated-style`, plus `css-value-input` (`convert-units`, `evaluate-math`, `unit-select`, `parse-intermediate-or-invalid-value`, `value-editor-dialog`).
- **Settings / Props / Variables Panel:** Element HTML attributes & props (`props-section`), typed variable editors (`variable-editors`, `variable-popover`), form/request inspectors.
- **Reusable Design-System Primitives:** `Tree` (shared across Navigator & Pages), `ResettableLabel`, `PositionGrid`, `ColorPicker`, `GradientPicker`, `Combobox`, `InputField`, `SearchField`, `Select`, `SplitButton`, `ToggleGroup`, `ToggleButton`, `Switch`, `Checkbox`, `Radio`, `InsetList`, `InteractiveListItem`, `PanelTabs`, `PanelTitle`, `PanelContent`, `SectionTitle`, `ShowMore`, `FloatingPanel`, `Popover`, `DropdownMenu`, `ContextMenu`, `Tooltip`, `InfoTooltip`, `Kbd`, `ScrollArea`, `SplitView`, `Chip`, `StyleSourceBadge`.

