# Clean-Room Dotwork Studio — Modular Shell, Controls, Provenance & Multi-Engine Spec

> **Status:** Phase 1C — Modular System & Control Taxonomy (bridges [studio-cleanroom-homework.md](studio-cleanroom-homework.md), [paperclip-dsl-to-studio-map.md](paperclip-dsl-to-studio-map.md), and the detailed Webstudio catalogue in [modular-inspector-and-panes-homework.md](modular-inspector-and-panes-homework.md) into the clean-room Paperclip project `libs/ui/src/studio-cleanroom.dotproj/`).  
> **Goal:** Prove that **one tiny, modular set of reusable shells, sections, and 14 universal controls** cleanly powers HTML/CSS/SwiftUI/Compose UIs, Paperclip's full DSL, Maps, 3D Engines, and Mixed-Media Custom Engines — with Webflow-grade provenance, Framer-grade hover-peek, and global reusable triggers.

---

## 1. The 4-Layer Modular Shell Hierarchy

Every panel in Dotwork Studio composes from the exact same 4 nested layers (zero duplicate chrome):

1. **`RailShell` (L1 `bgChromeGlass`):** One shared floating rail container used identically for **both** the Left Rail and Right Rail (collapsible, edge-resizable, auto-tucks to drawer in Embedded Slim mode).
2. **`ModulePane` (Tab / View Slot):** Plug-in panes inside a rail (`Pages & Tree`, `Library`, `Tokens & Triggers`, `Comments` on the Left; `Design`, `Properties`, `Motion` on the Right — capability-gated so irrelevant panes never render).
3. **`SectionCard`:** One shared collapsible section primitive (`header` with uppercase micro title, **collapsed provenance summary dots** showing at a glance whether `local` / `inherited` / `overwritten` values exist inside without expanding, `+` / reset / overflow actions, `body`, and an optional **`Show more`** progressive-disclosure toggle for secondary properties).
4. **`FieldRow` + Control Primitive:** One universal provenance-aware field wrapper hosting any of the **14 Universal Controls** below.

### Universal Structural Primitives Shared Everywhere
- **`TreeView`:** One general virtualized tree component (sticky parent headers, drag-reorder drop lines, inline rename, hover eye/lock, semantic type glyphs, override dots) powering **Pages/Files**, **UI Layers**, **3D Scene Graphs**, **Map Layers**, **Token Collections**, and **Used By** lists.
- **`ButtonBar` / `FloatingToolbar`:** One colorizable floating dock shell obeying the Strict 2-Bar Law.
- **`SmartPopover` (L2 `bgOverlayGlass`):** One floating overlay surface for all pickers, autocomplete menus, provenance popovers, and context menus.

---

## 2. Universal Property Provenance & Ephemeral Live "Peek"

### A. 6-State Provenance Grammar (Webflow / Webstudio-Caliber Clarity)
Every `FieldRow` label and control across HTML/CSS, SwiftUI, Compose, Maps, 3D, and Custom Engines uses **one consistent color-coded origin system** (and rolls up into tiny **summary dots** on collapsed `SectionCard` headers):

| State | Visual Cue on Label / Dot | Meaning |
|---|---|---|
| **1. Default / Preset** | Muted (`inkMuted`) | Browser/platform default (e.g. `<button>` default padding/font) or engine schema default — displayed as a subtle computed value so fields are never misleadingly blank. |
| **2. Inherited / Cascaded (`remote`)** | Warm Amber (`warning`) | Inherited down the HTML/CSS cascade (e.g. `color`, `fontFamily`), from a base breakpoint, or from an applied Shared Style Mixin (`extends cardBase`). |
| **3. Token / Prop Bound** | Indigo (`accent`) | Bound to a Design Token (`t.space4`, `t.bgOverlay`) or a Component Prop (`prop.title`, `prop.href`). |
| **4. Locally Set (`local`)** | Blue (`slot`) | Explicitly set on this node, on the active Variant/State (`solid + hover`), or as a Component Instance Override (`override heading`). |
| **5. Overwritten** | Violet (`component`) + subtle indicator | Defined in this style source, *but* a higher-precedence state, breakpoint, or instance override currently wins (inspected cleanly via the Origin Popover). |
| **6. Mixed (Multi-Select)** | Subtle dash (`Mixed`) | Multiple selected items have differing values; editing applies cleanly across all selected items. |

**Clickable Label → Origin Popover:**
Clicking any colored property label opens a compact L2 **Origin Popover** showing:
- Exact cascade / override chain (*e.g. `Local on solid + hover` ← `cardBase` ← `Browser default`*) + live **Computed / Used value** readout
- **Reset** (removes local set/override and reverts cleanly to inherited/default; **`⌥`-click** on any colored label resets immediately, and **hovering Reset peeks the fallback value** live before committing!)
- **Promote to Token…** (extracts raw value into `tokens.pc` and binds it)
- **Push to Main Component** (when editing an instance override)

### B. Ephemeral Live "Peek" (Hover-to-Preview Engine Channel)
Hovering over any candidate inside a picker — **Font Family / Typography preset**, **Color / Token swatch**, **Shared Style mixin**, **Component Variant**, **Map Style**, **3D Material / HDRI**, or **Motion Curve** — injects an **ephemeral preview** into the active rendering engine without mutating the `.pc` AST or polluting Undo history.
- Hover out → snaps back cleanly to committed state.
- Click / `Enter` → commits the mutation.

---

## 3. Global Reusable Triggers (`public trigger` & `public variant`)

Paperclip v2 natively supports document-level reusable triggers (`public trigger` + `UniversalQuery`), unifying responsive breakpoints, appearance modes, and accessibility across the entire project:

- **Global Triggers Library (inside Global Tokens & Modes Manager):**
  - **Breakpoints:** `mobile` (`viewport.width < 640px`), `tablet` (`640px..1024px`), `laptop` (`1024px..1440px`), `desktop` (`>= 1440px`), plus container queries (`narrowCard`: `container.width < 320px`).
  - **Appearance & A11y:** `dark`, `light`, `compact`, `highContrast`, `reducedMotion`, `reducedTransparency`, `rtl`, `touch` (`input.pointer == "coarse"`).
- **Used Everywhere Consistently:**
  1. **Tokens Table:** `token variant mobile { space6: 12px }` and `token variant light { ... }`
  2. **Component Variants:** `variant stacked trigger { t.mobile }` (via the **Variant Picker** + visual `When…` trigger builder)
  3. **Multi-Breakpoint Synced Artboards:** One-click add/resize artboards snapped to the project's declared breakpoint triggers!

---

## 4. The 14 Universal Control Primitives (Extracted Across All Mediums)

Every property across HTML/CSS/Native UI, Maps, 3D Engines, Shaders, and Mixed-Media Custom Engines maps cleanly to these **14 composable controls**:

| # | Control Primitive | Core Ergonomics | Examples Across Mediums |
|---|---|---|---|
| **1** | **`ScrubNumber`** | Prefix icon/label, inline unit (`px`, `rem`, `ms`, `%`, `m`) with smart unit conversion & inline math (`16*2`, `100/3`), drag-label scrub, **Smart Token Autocomplete** (type `8px` → suggests `t.space4 · 8px`) | Width/Height, Gap, Font Size, Opacity, Z-Index, Bleed, 3D FOV, Map Zoom, Duration |
| **2** | **`RangeSlider`** | Filled track, optional **`@sweet` recommended band**, inline scrub readout, double-click reset | Blur, Opacity, 3D Roughness/Metalness/Intensity, Map Zoom/Pitch, Shader Params, Scroll Driver |
| **3** | **`VectorInput` (`Vec2` / `Vec3` / `Quad4` / `BoxInset`)** | Linked/unlinked lock toggle; `Vec3` has subtle `X/Y/Z` color indicators; `BoxInset` renders an interactive visual **Spacing Box** (Margin/Padding) or **Position Inset Box** (`Alt`-drag opposite sides, `Shift`-drag all 4) | `W/H`, `X/Y`, Visual Margin/Padding Box, Position Insets, 4-corner Radius, Map `Lat/Lng`, 3D `Position / Rotation / Scale` |
| **4** | **`AngleDial`** | Interactive circular compass/dial + degree input (`Shift` snaps 15°) | CSS Rotation, Gradient Angle, Map Bearing & Pitch, 3D Light Direction |
| **5** | **`ColorTokenControl`** | Live swatch + Smart Token Autocomplete + **Color Popover** (Solid / Multi-stop Gradient / Glass Material / Derived Token `tint`/`mix` / Palette Swatches + Live Peek) | Fill, Stroke, Text Color, Shadow Color, 3D Albedo/Emissive, Light Color, Map Pin Color |
| **6** | **`SegmentedBar` / `PillGroup`** | Crisp icon or text segmented choices (`framed` or `inline`) | Flex Direction, Text Align, Sizing (`Hug / Fill / Fixed`), Mount Placement (`Underlay / Overlay / Both`), Camera Projection |
| **7** | **`AlignmentMatrix`** | Interactive 3×3 alignment grid + spacing/distribute mode | Auto-Layout / Stack Alignment, Anchor Origin, Constraints |
| **8** | **`SelectPicker`** | Searchable popover with visual previews (type specimens, color thumbs, HDRI spheres, component thumbs) + **Live Hover Peek** | Font Family, Typography Scale, Variant Picker, **Swap Component Instance**, Map Style, 3D HDRI, Easing Preset, Element Role |
| **9** | **`ToggleSwitch` / `Checkbox`** | Clean boolean control with optional provenance dot | Boolean Props/Variants, Clip Content, Cast/Receive Shadow, Map Pan/Zoom/3D Buildings, Loop |
| **10** | **`SmartTextInput` / `Textarea`** | Literal entry + `◇ Bind Prop` + Token Autocomplete | Link `href`, Image `alt`, Input `placeholder`, Text Content, Component String Props, Notes |
| **11** | **`AssetPicker`** | Thumbnail preview well + drag/drop + Library picker + Live Peek | Image Fill, `<img> src`, Local Font File, 3D `.glb/.gltf` Model, HDRI Environment, Shader Texture |
| **12** | **`LayerStackList`** | `+` Add, drag-reorder, eye visibility toggle, `-` Remove, row click opens detail popover or inline `subFields` | Multi-layer Fills, Strokes, Effects (Shadows/Blurs), Shared Style Mixins (`extends`), Map Overlay Layers, Transitions, **Repeatable `Array<Record>` Props (`subFields`)** |
| **13** | **`CurveEditor`** | Interactive Bezier / Spring physics curve graph + duration/bounce/damping + inline **Playtest** | UI Transitions, Spring Physics, Blend Segment Curves, Camera Fly-To Easing |
| **14** | **`TrackScrubber`** | `0%→100%` Keyframe Track OR `0→1` Continuous Driver Scrubber + Play/Pause/Loop + Seed reroll | `blend time` animations, `blend scroll`/`pointer`, 3D Animation Clips, Shader Simulation Clock |

---

## 5. Domain Stress-Test Matrix (Proving Zero One-Off Panel Hacks)

| Domain / Medium | Left `TreeView` | Right `Design` Tab | Right `Properties` Tab | Right `Motion` Tab |
|---|---|---|---|---|
| **HTML / SwiftUI / Compose UI** | Pages + Component/Slot/Element Layers (with override dots) | State Bar · Shared Styles · Layout + contextual **Flex Child / Grid Child** sections (`AlignmentMatrix`, `SegmentedBar`) · Visual **Spacing Box** (`BoxInset`) · Size & Position Inset · Appearance (`Quad4` + Squircle) · Fill/Stroke/Outline (`LayerStackList`, `ColorTokenControl`) · Typography (`SelectPicker` w/ Peek + Text Shadows) · Effects (Box Shadows, Filter, Backdrop Filter, Transforms via `Show more`) · Selection Colors | Component Instance (`SelectPicker` Swap, Variants, Typed Props, Slots) OR Semantic Element (`href`, `src`, `placeholder`, `aria-label`) OR Component Def (Props, `@doc`, Variants/Triggers, Slots, Used By) | State Transitions (`CurveEditor`), Time Keyframe Blends & Driver Blends (`TrackScrubber`), Live Playtest |
| **Map Component** | Map Root → Data/Marker/Tile Layers (`LayerStackList` / `TreeView`) | Frame Size, Radius, Elevation, Border (from host UI box) | Center (`Vec2` Lat/Lng), Zoom (`RangeSlider`), Pitch & Bearing (`AngleDial`), Map Style (`SelectPicker` w/ live Peek), Controls (`ToggleSwitch`: pan/zoom/3D buildings), Marker/Pin Styling (`ColorTokenControl`, `AssetPicker`) | Fly-To Camera Transitions (`CurveEditor`) *(only if animated camera transitions enabled)* |
| **3D Engine / Scene** | 3D Scene Graph (`Scene → Camera, Lights, Meshes, Environment`) | *(Hidden if standalone 3D canvas; or host UI box if mounted inside UI!)* | Transform (`Vec3` Position/Rotation/Scale), Camera (`ScrubNumber` FOV/Near/Far, `SegmentedBar` Persp/Ortho), PBR Material (`ColorTokenControl` Albedo, `RangeSlider` Roughness/Metalness/IOR, `AssetPicker` Texture/GLTF), Environment (`SelectPicker` HDRI w/ Peek), Lights (`AngleDial`, `RangeSlider` Intensity) | Animation Clips & Turntable/Orbit Drivers (`TrackScrubber`), Cues *(hidden if static 3D render!)* |
| **Mixed-Media / Mounted Custom Engine** | UI Node showing subtle **Mounted Surface** child badge (`liquid-glass`, `particles`, `3d-stage`) | **Surface Switcher** (`UI Layer` ↔ `Mounted Surface`) · UI Styling on `UI Layer` | On `Mounted Surface`: Placement (`SegmentedBar`: Underlay/Overlay/Both), Bleed (`ScrubNumber`), Honest Platform Badges (`Web ✓ / iOS Metal ✓ / Android fallback`), plus all `schema.json` `args` auto-rendered via the 14 controls! | Only appears if mounted engine declares `animate: true` or `triggers`! |

---

## 6. The 5 Final Bridges Between Visual Design & Vibe Coding

Distilled from scanning **Utopia**, **Onlook**, **Framer**, **Webstudio**, **Open-Pencil**, and **Paperclip**:

1. **Direct On-Canvas Spatial Handles (Utopia / Framer):** Hovering a selected container reveals tactile **Padding & Gap scrub handles** (snapping to `t.space*` tokens with a live readout pill), **Corner Radius drag dots** (`t.radius*`), **Inline `+` sibling insertion buttons**, and direct **drag-to-reorder** — so quick spatial polish never requires a trip to the sidebar.
2. **Whisper-Quiet Selection Action Pill (Vibe-Coding Fast Path):** Floating unobtrusively above a selected element (hiding immediately during drags): **`✦ Ask AI`** (inline prompt anchored straight to that node), **Pin (`C`)**, and **`⋯`** (Create Component / Swap / Reset).
3. **Component Workshop State Matrix (Zero-Storybook Verification):** One-click toggle inside Component Workshop that spreads every Variant × Interactive State (`Base | Hover | Disabled` × `Dark | Light`) side-by-side on canvas so you visually polish the entire matrix in one glance.
4. **AI-Protect Lock (Solving Vibe-Coding's #1 Anxiety):** A clean lock toggle on any layer or property marks it **Protected from AI** (`locked`) — so once you hand-craft a header, token, or spacing, the AI can freely iterate around it without ever clobbering your craft.
5. **Drop Reference → Instant Vibe / Palette / Asset Remix:** Dropping any screenshot, photo, or media onto the canvas surfaces a clean action menu: **Place Image** · **Extract Palette Tokens** · **Match This Vibe (3 Variations)** · or any active engine's custom `dropActions`.
6. **Interact-to-Edit State Handoff & Sample Prop Presets (from Builder.io Fusion):** Flip into **Preview** to interact naturally (open a drawer, dropdown, or tab), then click **Edit / Pin Here** to freeze and tweak that exact runtime state in place; plus **Sample Prop Presets** (*Default* · *Long Copy* · *Empty*) in Component Workshop to stress-test layouts visually without app logic.

---

## 7. Deep Homework & UX Distillation: Expressive Token Inputs (Distilled from `crcn/paperclip` `ASTInput`)

Auditing `/Users/craig/Developer/crcn/paperclip/libs/designer/src/ui/token-input.pc`, `ASTInput/index.tsx`, and `StylePanel/Declarations/DeclarationValue/` surfaced genuinely clever ideas — AND clarified what *not* to over-engineer for a visual-first, vibe-coding Studio.

### What We Steal vs. What We Simplify Away
| Borrow from Paperclip `ASTInput` (High Value, Zero Noise) | Simplify Away (Too Code-Centric for Vibe-Coders) |
|---|---|
| **Unmistakable Reference Pills (`TokenRefPill` / `PropRefPill`):** Bound tokens render as tactile pills (`[ ◆ radiusLg · 12px ]`, `[ ◇ prop.href ]`) with live swatch/value preview, never plain text. | **No mini CSS syntax editor / caret gymnastics:** Don't make users cursor through `0px 12px 32px rgba(...)` or `tint(t.accent, 14%)` with inline `( , )` punctuation. |
| **Inline Unit-on-Value (`14 px`):** Unit sits directly on the number at muted opacity; drag number to scrub, click `px` to flip `px ↔ % ↔ rem ↔ auto` in place. | **No raw multi-token expression strings for Shadow/Gradient/Border:** Use a clean visual summary row/chip (with Token Pills!) that opens a calm structured popover when clicked. |
| **Smart Value-First Autocomplete (`8px → ◆ space4`):** Typing a raw value ranks matching theme tokens first with live Hover-Peek + one-click `+ Save as token`. | **No unrequested `calc()` / CSS function authoring:** Keep derived tints as a simple Color Pill + opacity/tint chip (`[ ■ t.accent ] [ 14% ]`). |

### The 4 Clean Expressive Input Primitives
1. **Expressive Value Input:** Displays either a clean scrubbable measurement with inline muted unit (`14 px`), OR transforms into a **Token Pill** (`[ ◆ space4 · 8px ]`) or **Prop Pill** (`[ ◇ prop.gap ]`). Typing `8px` immediately surfaces `◆ space4` at the top with live Hover-Peek.
2. **Expressive Color Input:** Live swatch + **Token Pill** (`[ ■ t.accent ]`) OR hex literal + optional inline opacity chip (`[ 14% ]` / `[ 94% ]`). Clicking opens Solid / Gradient / Material picker.
3. **Expressive Choice / Style Input:** Compact selector pill with live **Hover-Peek** previews (Typography style, Border style, Blend mode, Lighting preset) — also bindable to a **Prop Pill**.
4. **Compact Compound Row / Summary Chip (Border, Shadow, Spacing):** Keeps the rail calm by showing only the meaningful visual parts using Token Pills (e.g. Border = `[ ■ t.border ] [ 1 px ] [ Solid ]`, Shadow = `[ ◐ Soft · t.shadow ]` or `[ ◐ 0 · 12 · 32 ]` → opens clean visual Shadow popover). Zero syntax punctuation.


