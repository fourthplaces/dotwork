# Homework — 1:1 Paperclip v2 DSL ↔ Dotwork Studio Visual Map

> **Status:** DSL Research & Visual Mapping Homework (grounded directly in `libs/rust/paperclip/src/ast.rs`, `infer.rs`, `mutate.rs`, and `docs/paperclip-llms.txt`).  
> **Companion doc:** [studio-cleanroom-homework.md](studio-cleanroom-homework.md)  
> **Core Principle:** Everything meaningful in a `.pc` file must have a **1:1 visual representation and editing affordance** in Dotwork Studio — with zero raw CSS/code editing required. Behind the scenes, Paperclip's linter polices AI-authored syntax and tokens, while Studio keeps every construct tactile, visual, and invertible.

---

## 1. Document Structure & File Roles (`Document`, `PcFileKind`)

| Paperclip DSL Construct | Exact Syntax Example | 1:1 Visual Representation & Studio Affordance |
|---|---|---|
| **Token File** (`target any`) | `tokens.pc` (no `target`, no components/frames) | Dedicated **Tokens & Variables** view (global project-wide table) + appears in Pages with a token-grid icon. |
| **Style Library** (`target <id>`) | `styles.pc` (`public style`, `public trigger`, `public transition`) | Feeds the **Shared Styles** & **Motion Presets** sections in the Left Library & Right Inspector pickers. |
| **Canvas File** (`target <id>`) | `screens.pc` (`component`s and/or top-level `frames`) | Primary stage pages in the Left **Pages** list; renders every top-level `@frame` / artboard on the infinite canvas. |
| **Imports** (`ImportDecl`) | `import "./tokens.pc" as t` | **Completely invisible / automatic** (`EnsureImport` runs automatically whenever the user drags a cross-file component, binds a token, applies a shared style, or picks a font/transition). |
| **Namespaces** (`NamespaceDecl`) | `public namespace cyan { token ink = ... }` | Rendered as collapsible **Collections / Groups** inside the Tokens Table, Shared Styles list, and Motion Presets picker (e.g. `cyan / ink`). |
| **Public vs. Private** (`is_public`) | `public component`, `public style`, `public token` | Clean **"Shared / Local"** toggle pill (globe/export icon) on components, styles, and tokens; only `public` items appear in cross-file Library pickers. |

---

## 2. Global Tokens, Fonts, Document Modes & Expressions

| Paperclip DSL Construct | Exact Syntax Example | 1:1 Visual Representation & Studio Affordance |
|---|---|---|
| **Typed Tokens** (`TokenDecl`, 14 `PrimitiveType`s) | `public token accent: color = #818cf8`<br>`public token space4: length = 8px` | **Global Tokens & Variables Table** organized by type/collection (`Colors`, `Typography`, `Spacing`, `Radii`, `Angles`, `Motion`, `Assets`). Each cell renders the native visual editor for its type (Color swatch + picker, Length/Unit stepper, Angle dial, Toggle, Seed, Asset thumb). |
| **Document Modes & Multi-Theming** (`DocVariantDecl` + `mode:` arg) | `public variant light`<br>`public variant compact`<br>`public variant themeWarm`<br>`token variant light + compact { ... }`<br>`div card(mode: t.light) { ... }` | **Already built into Paperclip v2** (proven at 288-combo scale in `examples/prism-phone/pc/tokens.pc` across Web CSS, SwiftUI, and Compose!). In Studio: (1) **Mode Columns** in the Global Tokens Table (`Base` \| `Light` \| `Compact` \| `+ Add Theme`), (2) **Canvas Theme Switcher** (with live Hover-Peek across themes), and (3) **Per-Frame / Subtree Theme Mode** (`mode: t.light`) so Dark, Light, and custom brand themes can sit **live side-by-side on the same canvas** using the exact same components. |
| **Token Mode Overrides** (`TokenVariantBlock`) | `token variant light { bgCanvas: #eeeff2 }` | Inline cell values inside each mode column of the Tokens Table; inherited cells show muted reference values, overridden cells highlight cleanly with 1-click Reset. |
| **Fonts** (`FontDecl`) | `public font Geist { url: "..." }`<br>`public font Mono { src: asset("./Mono.woff2"), weight: "400 700" }` | **Fonts** section inside the Global Tokens / Typography manager (add Google Font URL or local font asset, configure weight range, preview live specimen) — automatically populates the **Font Family** dropdown in Typography controls. |
| **Token Reference** (`Expr::Reference` / `Var`) | `t.accent` | Bound **Token Pill** inside any visual control (Fill, Stroke, Spacing, Radius, Font Size) showing swatch/preview + name, with 1-click **Swap Token** or **Detach**. |
| **Color Functions** (`tint`, `darken`, `shade`, `mix`) | `tint(t.accent, 0.12)`<br>`mix(t.bg, t.accent, 0.2)` | Shown inside the **Color Picker** as a derived swatch linked to its base token + clean adjustment slider (*Tint / Darken / Mix %*) rather than a raw formula string. |
| **Platform Fallbacks & Materials** (`glass`, `select`, `prefer`) | `glass(fallback: t.bgOverlay)`<br>`select(swiftui: a, html: b, fallback: c)` | **Fill → Glass Material** visual mode (blur + tint + fallback swatch picker). Platform-specific overrides (`select(...)`) show a compact **Platform Override** badge (`Web` / `iOS` / `Android`) inside the property row so designers can inspect/edit per-platform values visually. |
| **Numeric Ranges & Built-ins** (`25..80`, `clamp`, `lerp`) | `25..80`, `clamp(12px, 2vw, 24px)` | Dual-thumb range slider for `a..b`; fluid min/preferred/max mini-fields for `clamp(...)`. |

---

## 3. Doc-Comment Metadata (`/** ... @ann(...) */`) — Drives Studio Automatically

Paperclip's `DocComment` prose and `@annotations` are **first-class Studio metadata**, not dead comments:

| Doc Annotation / Field | Exact Syntax Example | 1:1 Studio Representation |
|---|---|---|
| **`@frame(x, y, width, height)`** | `/** @frame(x: 40, y: 40, width: 390, height: 844) */` | Artboard position & dimensions on the infinite canvas; dragging/resizing an artboard mutates `@frame(...)` directly (`SetFrameBounds`). |
| **Comment Prose** (`doc.text`) | `/** Primary call-to-action button. */` | Clean description subtitle in Component Library cards, Inspector component header, and prop hover tooltips. |
| **`@label("...")`** | `/** @label("Corner Softness") */` | Human-friendly field label in the Right Inspector (falls back to title-cased prop name). |
| **`@group("...")`** | `/** @group("Surface") */` | Collapsible **Section Panel** header grouping related props in the Right Inspector. |
| **`@row("...")`** | `/** @row("size") */` | Places props sharing the same `@row` side-by-side in a compact **Paired Inputs** horizontal row. |
| **`@control("...")`** | `/** @control("slider" \| "pills" \| "segmented" \| "select" \| "color") */` | Selects the exact visual widget rendered for that prop in the Inspector. |
| **`@min`, `@max`, `@step`, `@range`** | `/** @range(0..100) @step(5) */` | Slider track bounds & stepper increment. |
| **`@sweet(a..b)`** | `/** @sweet(12..32) */` | Visual **sweet-spot highlight band** drawn directly on the slider track so creators immediately feel the recommended range. |
| **`@unit("...")`** | `/** @unit("px" \| "deg" \| "ms" \| "%") */` | Inline monospace unit suffix inside numeric inputs. |
| **`@role`, `@region`, `@aka`** | `/** @aka("cta", "pill button") */` | Semantic role badge & search aliases in `⌘K` Command Palette, Component Library search, and AI element targeting. |
| **`@hidden`** | `/** @hidden */` | Hides internal plumbing props from the visual Inspector cleanly. |
| **`@id("...")`** | `/** @id("hero") */` | Stable human-readable scene/artboard identity. |

---

## 4. Shared Style Mixins (`public style`)

| Paperclip DSL Construct | Exact Syntax Example | 1:1 Visual Representation & Studio Affordance |
|---|---|---|
| **Named Style Mixin** (`StyleBlock` with `name`) | `public style cardBase { background: t.bgChrome; radius: t.radiusLg }` | Listed in Left **Styles** library (with preview swatch) and applied via **Shared Styles** chips in the Right Inspector (`SetStyleExtends`). Creators can **Apply Style**, **Create Style from Selection**, **Edit Shared Style** (with live **Used By** count), or **Detach**. |
| **Mixin Inheritance** (`extends a, b`) | `style extends cardBase, elevated { ... }` | Ordered stack of applied Shared Style chips on the element; dragging reorders precedence, `×` detaches, `+` picks another style. |
| **Nested State Matrix inside `public style`** (`nested_styles`) | `public style btn { ... style variant hover { ... } style "::placeholder" { ... } }` | Selecting a Shared Style opens the exact same **State Bar** (`Base`, `Hover`, `Focus`, `Light`, `::placeholder`) so reusable styles carry their complete interactive states visually. |

---

## 5. Components, Props, Types & Contracts (`ComponentDecl`)

| Paperclip DSL Construct | Exact Syntax Example | 1:1 Visual Representation & Studio Affordance |
|---|---|---|
| **Component Definition** (`ComponentDecl`) | `public component Button { ... render button root { ... } }` | Violet component icon in Tree & Library; double-click enters **Component Workshop** isolation mode (`CreateComponent`, `ConvertToComponent`). Right-click any frame/element → **Create Component**. |
| **Cross-Platform Contract** (`implements`) | `public component Chip implements api.ChipProps` | Subtle **"Contract: ChipProps"** pill in Component Properties header showing multi-platform prop parity across Web / iOS / Android. |
| **Typed Props** (`PropDecl` + `TypeExpr`) | `prop title: string = "Save"`<br>`prop tone: "solid" \| "ghost" = "solid"`<br>`prop border?: Border` | **Component Properties** list (in `Properties` tab): Add / edit / reorder / remove props (`AddProp`, `RemoveProp`, `SetPropDefault`) with visual type picker (`Text`, `Number`, `Toggle`, `Color`, `Length`, `Angle`, `Percent`, `Choices`, `Asset`, `Group/Record`, `Optional ?`) + docco metadata popover (`Label`, `Group`, `Range`, `Sweet Spot`, `Control`)! |
| **Prop Namespaces** (`PropNamespaceDecl`) | `prop namespace shadow { prop blur: length = 12px }` | Rendered as clean collapsible nested groups inside the Component Properties & Instance Inspector. |
| **Reusable Structured Types** (`TypeDecl`) | `public type Border = { width: length, color: color }` | Rendered as a clean inline compound sub-card (e.g. `Border` toggle + `Width` + `Color`) whenever a prop uses that type (`SetPropDefaultSubKey`). |
| **Property Binding on Layers** | `text title` or `borderColor: border.color` | Small **Bind Prop** diamond/link icon on text content and style fields to wire a layer field directly to a component prop (or unbind back to a literal/token). |
| **Attached Behavior Scripts** (`ScriptDecl`) | `script(src: "./behavior.ts", target: "react")` | Calm **"Behavior"** chip in Tree & Properties header (e.g. `behavior.ts`) indicating interactive logic is attached — zero raw code editing inside Studio. |

---

## 6. Variants, Compound States (`a + b`) & Universal Triggers

| Paperclip DSL Construct | Exact Syntax Example | 1:1 Visual Representation & Studio Affordance |
|---|---|---|
| **Boolean Variant** (`VariantKind::Boolean`) | `variant disabled`<br>`variant selected` | Toggle row in the **States & Variants** section (`AddVariant`, `RemoveVariant`). |
| **Exclusive Variant Group** (`VariantKind::Exclusive`) | `variant tone = subtle \| solid \| accent \| danger`<br>`variant size = sm \| xs \| md` | Named option group with pills/dropdown (first option marked **Default**); add/rename/reorder options directly in Component Workshop. |
| **Built-in Portable Interactive States** | `hover`, `press`, `focus`, `focusWithin`, `disabled`, `checked`, `open`, `dark`, `light`, `highContrast`, `reducedMotion`, `reducedTransparency`, `rtl`, `compact`, `expanded` | One-click **Interactive State Chips** in the Inspector State Bar — zero manual trigger boilerplate needed! |
| **Lifecycle Poses** (`enter`, `exit`) | `style variant enter { opacity: 0; transform: translateY(8px) }` | Dedicated **`Enter`** and **`Exit`** pose chips in the Motion / State Bar so designers style initial/exit appearance visually on canvas. |
| **Universal Triggers** (`TriggerDecl`, `UniversalQuery`, prop triggers) | `trigger { viewport.width < 640px }`<br>`trigger { container.width < 360px }`<br>`trigger { input.pointer == "coarse" }`<br>`trigger { border }` | Visual **When…** rule builder on any variant or named `public trigger`: pick condition visually (*Viewport Width < `640px`*, *Container Width*, *Orientation*, *Color Scheme*, *High Contrast*, *Reduced Motion*, *Touch / Pointer*, or *When Prop is Set*) — zero CSS `@media` strings required. |
| **DNF Compound State Editing** (`style variant a + b, c`) | `style variant solid + hover { opacity: 0.92 }` | **Active State Bar** at the top of the Right Inspector allows activating **1 or multiple state chips simultaneously** (e.g. `solid` + `hover`, shown as a clear tinted banner *"Editing: `solid` + `hover`"* with `Done`). Every visual tweak automatically writes to that exact compound `style variant` block! |
| **Self-Targeting Pseudo-Parts** (`style "::placeholder"`, `"::before"`) | `style "::placeholder" { color: t.inkFaint }` | Clean **Sub-Part** pill selector on applicable elements (e.g. `Placeholder`, `Before`, `After`, `Selection`) so designers can visually style input placeholders without touching CSS syntax. |

---

## 7. Render Tree: Elements, Text, Slots, Inserts & Instance Overrides

| Paperclip DSL Construct | Exact Syntax Example | 1:1 Visual Representation & Studio Affordance |
|---|---|---|
| **Element & Semantic Node** (`ElementNode`) | `button root(type: "button") { ... }` | Layer row with semantic icon + editable layer name (`RenameNode`). Naming a node unlocks instance overrides; semantic role picker (`Box`, `Button`, `Link`, `Input`, `Section`, `Text`) sets the underlying tag (`SetElementTag`) cleanly. |
| **Text Node** (`ChildNode::Text`) | `text "Primary"` or `text label` | Double-click directly on canvas for **inline text editing** (`SetTextValue`), or click **Bind to Prop** in Inspector to bind to a component string prop. |
| **Slot Definition** (`ChildNode::Slot`) | `slot leading { style { color: t.inkMuted } i.IconPlus }` | Distinct blue **Slot** node in Tree & dashed slot well on Canvas. Right-click any layer → **Convert to Slot** / **Add Slot** / **Unwrap Slot** (`AddSlot`, `ConvertToSlot`, `UnwrapSlot`). Selecting a Slot lets designers visually edit both its **Default Fallback** children and its **Ambient Inherited Styles** (`SetSlotStyleDecl` — default text color/font for slotted content). |
| **Inserting into a Slot** (`ChildNode::Insert`) | `a.Button { insert icon { i.IconPlus } text "New" }` | Expanding a Component Instance in the Layer Tree reveals its named **Slot wells** (`icon`, `children`, `footer`). Dragging or adding any element/text into a slot well writes `insert <name> { ... }` (`InsertIntoSlot`, `OverrideSlot`, `RemoveFromSlot`); emptying it restores the fallback! |
| **Component Instance Args** (`ElementNode.args`) | `a.Button(tone: "solid", size: "md")` | Selecting an instance displays its **Variant pickers** (`tone`, `size`), **Boolean toggles** (`disabled`), and **Typed Prop controls** right at the top of the Right Inspector (`SetElementArg`, `RemoveElementArg`). |
| **Deep Instance Overrides** (`OverrideNode`) | `override heading { style { color: t.accent } text "Launch" }` | Clicking or deep-selecting a named child inside a Component Instance allows visually overriding **4 things** cleanly without detaching: **(1) Visual Styles** (`SetOverrideStyleDecl`), **(2) Text Content**, **(3) Nested Props/Args** (`SetOverrideAttr`), and **(4) Nested Variants** (`SetOverrideVariants`). Overridden nodes display a crisp **Override dot** with 1-click **Reset Override** or **Push Override to Main Component**. |
| **Detach / Swap / Go to Main** | Context menu & Instance header | One-click **Go to Main Component**, **Swap Instance** (component picker), **Reset All Overrides**, or **Detach Instance** (`DetachInstance`). |

---

## 8. Motion: Transitions, Named Presets & Blends (`TransitionDecl`, `NamedTransitionDecl`, `BlendDecl`)

| Paperclip DSL Construct | Exact Syntax Example | 1:1 Visual Representation & Studio Affordance |
|---|---|---|
| **Named Transition Presets** (`NamedTransitionDecl`) | `public transition hoverLift { duration: 0.22s; easing: spring(0.4s, bounce: 0.2) }` | First-class **Motion Presets** collection inside the global Tokens/Presets manager + selectable in any transition's **Preset** picker (`extends motion.hoverLift`). |
| **State Transitions** (`TransitionDecl`) | `transition idle <-> hover { duration: 0.2s; easing: easeOut }`<br>`transition enter -> open { duration: 0.35s }` | **Motion Tab → Transitions List:** Visual pill cards (`Base ↔ Hover`, `Enter → Open`, `Closed ↔ Open`) with: From/To state pickers, Direction toggle (`→` vs. `↔`), optional Trigger (`on`), Preset (`extends`), Duration/Delay, Easing/Spring curve visualizer, and inline **Playtest** button. |
| **Time-Driven Blends** (`BlendDecl` with `driver == "time"`) | `blend time wiggle { duration: 0.9s; loop: infinite; 0% -> *; 30% -> left with easeInOut; 100% -> * }` | **Motion Tab → Keyframe Blend Track:** Named parallel tracks (`wiggle`, `float`) displaying a horizontal **`0% → 100%` timeline**, draggable pose stops (`*`, `wiggleLeft`, `wiggleRight`), per-segment curve chips (`with spring(...)` / `with easeInOut`), Duration & Loop controls (`once` / `infinite` / `ping-pong`), and live **Play / Pause / Scrub** right on canvas! |
| **Driver-Scrubbed Blends** (`BlendDecl` with continuous driver, e.g. `scroll`, `pointerX`, custom prop) | `blend scroll { 0: resting, 0.5: lifted, 1: pinned }` | **Motion Tab → Driver Blend Scrubber:** Interactive `0 → 1` driver slider with pose stops placed along the bar — dragging the slider live-scrubs the component across its poses right on canvas! |

---

## 9. Deliberately Hidden / Background-Only Syntax (Never Clutters Studio Chrome)

To protect the **100% visual, zero-code, zero-error-chrome** invariant, these AST nodes are preserved faithfully on round-trip and managed automatically by the AI + linter rather than exposed as manual Studio forms:

- **`// pc-allow(<rule>): <reason>`** (`LintAllowDirective`) — preserved verbatim during formatting/mutations; never shown as a form in Studio.
- **`style global "..."`** (`global_target`) — audited by the linter as an explicit escape hatch; omitted from primary visual styling controls (if present on a node, shown only as a compact read-only indicator badge).
- **Raw CSS Expressions** (`Expr::Raw`) — never authored manually in Studio; AI + Paperclip's linter normalize into typed tokens and visual values.
- **`import` statements** (`ImportDecl`) — managed automatically whenever the designer uses a cross-file component, token, style, font, or transition.

---

## 10. Crisp Boundary: `Design` Tab vs. `Properties` Tab

To eliminate all fuzziness between the two primary right-sidebar tabs:

- **`Design` Tab = Visual Styling ("How it looks & lays out")**
  - Active **Compound State Bar** (`Base` · `Hover` · `solid + hover` · `Light` · `Mobile` · `::placeholder`)
  - **Shared Styles** (`extends`)
  - **Layout** (Auto-Layout/Stack/Grid, `Hug/Fill/Fixed`, Gap, Padding, Align) & **Position** (`X/Y`, `Rotation`, Constraints)
  - **Appearance** (Radius + Squircle, Opacity, Blend)
  - **Fill** (Solid, Gradient, Glass, Image), **Stroke**, **Typography**, **Effects** (Shadow, Blur), **Selection Colors**
- **`Properties` Tab = Identity, Inputs, Structure & Connections ("What it is & what it takes")**
  Adapts cleanly to the selected node type:
  1. **Component Instance (`a.Button`, `a.Card`):**
     - **Component Header + Swap Instance** picker (swap `Button` → `IconButton` in place while preserving matching props/slots), **Go to Main**, **Reset Overrides**, **Detach**.
     - **Variants & Typed Props** (`tone`, `size`, `disabled`, `title`, `border`…) grouped by `@group` / `prop namespace`, each supporting literal, token, or bound prop.
     - **Named Slots (`insert`)** showing fallback vs. inserted content with 1-click jump/fill/reset.
     - **Deep Overrides** (when a named child inside an instance is selected) with 1-click Reset or Push to Main.
  2. **Native / Semantic Element (`<a>`, `<input>`, `<img>`, `<button>`):**
     - **Element Role / Tag** picker (`Link`, `Button`, `Input`, `Image`, `Box`, `Heading`)
     - **Context-Relevant Semantic Attributes:** e.g. **`href`** & **`target`** on Links (hardcode URL directly in `.pc` OR bind to a `prop`), **`src`** & **`alt`** on Images, **`placeholder`** / **`type`** / **`value`** on Inputs, plus accessible **`aria-label`** and a typed `+ Add Attribute` picker.
  3. **Main Component Definition (in Workshop or root selected):**
     - **Contract & Doc Metadata** (`implements`, prose description, `@aka` aliases, `Public / Local`)
     - **Exposed Props** (`+ Add Prop`, type, default, optional `?`, docco settings popover)
     - **Variants & Universal Triggers** (`When…` viewport/container/system/prop rules)
     - **Named Slots**, **Used By** jump links, and attached **Behavior** badge.
  4. **Custom Engine Element / Mounted Surface:**
     - Schema-driven engine **Parameters** (`args`, `sweetRange`, `vec2`, `color`, `angle`, `enum`, `seed`) + **Mount Placement** (`Underlay/Overlay/Both`, `Bleed`, Platform support).
- **`Motion` Tab** appears only when the active target/engine supports transitions, blends, or simulation playback (hidden completely on static custom engines!).

---

## 11. Unified Smart Token / Variable / Prop Value Input & Autocomplete

Every visual value field in Studio (Padding, Gap, Radius, Width, Font Size, Color, Angle, Duration, Component Props, Element Attributes like `href`) shares **one unified Smart Value Input**:

1. **Click / Focus → Context-Filtered Live Preview List:**
   - **Measurements (`length`):** Shows visual bar + token name + resolved value (`▌ t.space4 · 8px`, `▌ t.space5 · 12px`).
   - **Colors (`color`):** Shows live swatch + token name + resolved hex (`■ t.bgOverlay · #16161a`), plus derived color transforms (`tint`, `darken`, `mix`) and visual color picker.
   - **Props / Strings / URLs (`string`, `href`):** Shows compatible **Component Props** (`◇ prop.href`, `◇ prop.title`) alongside tokens.
2. **Type-to-Match by Value *or* by Name:**
   - Typing **`8`** or **`8px`** ranks exact token match **`t.space4 · 8px`** first (press `Enter` to bind!), shows near matches (`6px`, `12px`), and offers **`Use raw 8px`** or **`+ Create token "8px"`** at the bottom.
   - Typing **`#818`** immediately surfaces **`■ t.accent · #818cf8`**.
   - Typing **`bg`** filters by token name with live swatches.
   - Typing **`@`** or a prop name surfaces **Component Props** for instant binding.
3. **One-Click Promote to Token:** Any raw literal in a field shows a subtle promote icon → creates a reusable token in `tokens.pc` and binds the field in one step.
4. **Token-to-Token Referencing:** The Global Tokens Table uses the exact same Smart Value Input in every cell so semantic tokens (`bgCard → zinc900` or `tint(accent, 0.12)`) compose with live previews.

---

## 12. Multi-Breakpoint Synced Artboards

- Resizing any artboard edge updates `@frame(width, height)` live so `viewport.width` / `container.width` triggers respond in real time.
- **"+ Add Breakpoint Artboard"** spawns synced sibling `@frame` instances of the **same Screen component** at different widths (`390px` Phone · `820px` Tablet · `1440px` Desktop) side-by-side on one canvas — editing the screen updates all breakpoint artboards simultaneously.

---

## 13. Structural Conditionals Exploration: Variant-Only `when` / `match` (Zero Business Logic)

### The Problem
Sometimes a responsive screen or UI state genuinely needs **different component trees** (e.g., `MobileTabBar` on Phone vs. `DesktopSidebar` on Desktop; `EmptyState` vs. `LoadingSkeleton` vs. `ProjectGrid`). Hiding inactive branches with CSS `display: none` still mounts heavy trees (and custom GPU/3D engines!) and does not translate cleanly to SwiftUI or Jetpack Compose.

### Recommended Occam's-Razor Direction
1. **Cross-Platform Divergence (iOS vs. Web vs. Android):** Already solved cleanly by Paperclip's `implements` contract (`ios/nav.pc`, `web/nav.pc`, `android/nav.pc`) — no conditionals needed.
2. **Same-Platform Responsive & Visual-State Branching:** Prefer **Variant-Only Structural `when` / `match`** over arbitrary `if/else` expressions (or clunky `<Switch>` wrapper components):
   ```pc
   variant mobile trigger { viewport.width < 640px }

   render div shell {
     when mobile {
       MobileTabBar
     } else {
       DesktopSidebar
     }
     slot content
   }
   ```
   ```pc
   variant view = empty | loading | ready

   render div body {
     match view {
       empty   => EmptyState
       loading => LoadingSkeleton
       ready   => ProjectGrid
     }
   }
   ```
   - **Ironclad Guardrail:** `when` / `match` may **only** reference declared Paperclip `variant`s (boolean or exclusive groups) or built-in universal triggers — **never** arbitrary expressions, comparisons, or app logic.
   - **Clean 1:1 Studio UX:** Every branch is finite and statically enumerable. The Layer Tree displays a clean **`Switch · mobile`** or **`Match · view`** node with collapsible branches; clicking a branch automatically previews that variant on canvas. Lowers to true conditional rendering (`if`/`switch`) in React, SwiftUI, and Jetpack Compose with zero hidden DOM/View mounting.

