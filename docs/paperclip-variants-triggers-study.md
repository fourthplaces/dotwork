# Paperclip Variants & Triggers — Full AST Study & Zero-Syntax UX Map

> Ground-truth audit of `libs/rust/paperclip/src/ast.rs` & `parser.rs` mapped 1:1 to zero-syntax, interactive Studio affordances.

## 1. Complete Paperclip Variant & Trigger Capabilities (Ground Truth)

| Paperclip Construct | Exact DSL Capabilities (`ast.rs` / `parser.rs`) | Zero-Syntax Visual Representation in Studio |
|---|---|---|
| **Built-in Portable States** *(zero declaration required!)* | `hover`, `press`/`active`, `focus`, `focusWithin`, `disabled`, `checked`, `open`, `dark`, `light`, `highContrast`, `reducedMotion`, `reducedTransparency`, `rtl`, `compact`, `expanded`, plus lifecycle poses (`enter`/`exit`) | Direct human-readable icon/word toggles (`Hover`, `Press`, `Focus`, `Disabled`, `Dark`, `Reduced Motion`, `RTL`) — **never `:hover` or CSS pseudo-classes!** |
| **Component Exclusive Enum Group** | `variant tone = subtle \| solid \| outline` (with default `initial` arm) | Labeled segmented track (`Tone: Subtle \| Solid \| Outline`) — picking an arm swaps cleanly; clicking active arm returns to default. |
| **Component Boolean State** | `variant loading`, `variant selected` | Direct toggle pill (`Loading`, `Selected`) — lights up when active. |
| **Document / Theme Mode** | `public variant daylight`, `token variant daylight { ... }`, `mode: t.daylight` | Theme/Mode toggle pill (`Daylight`, `Compact`) usable globally or per artboard. |
| **Screen & Container Size Triggers** | `viewport.width < 640px`, `viewport.width >= 640px + viewport.width < 1024px`, `viewport.height`, `viewport.orientation`, `container.width`, `container.height` | **Interactive Canvas Breakpoint Ruler** (drag artboard edge or draggable notch on ruler!) + **Visual Width Range Slider** (`Screen \| Card` + `Phone / Tablet / Desktop` + draggable `[ 640 ━━━ 1024 ]` bar). Zero `<`, `>=`, `@media`, or `t.mobile` syntax! |
| **Device & Accessibility Triggers** | `system.colorScheme`, `system.contrast`, `system.reducedMotion`, `system.reducedTransparency`, `system.direction`, `input.pointer` (`coarse`/`fine`), `input.hover` | Simple human toggle chips (`Touch Device`, `Mouse / Trackpad`, `High Contrast`, `Reduced Motion`, `Right-to-Left`). |
| **Prop-Derived Triggers** | `variant isCompact trigger { count > 4 }`, `layout.display == "flex"` | Plain-English sentence row: `When [ Item Count ▾ ] [ is more than ▾ ] [ 4 ]`. |
| **DNF Combinations (`+` AND, `,` OR)** | Both `style variant a + b, c + d` and `trigger { a + b, c + d }` support full Disjunctive Normal Form (OR of AND groups) | **Spatial visual grammar (zero `+` or `,` syntax):** Pills in the **same horizontal row = together (AND)**; stacked rows separated by a subtle **`or`** hairline = **either case (OR)**. |
| **Reusable Named Triggers** | `public trigger mobile { ... }` | Shown simply by its friendly name (`Phone`, `Tablet`, `Narrow Card`) with a tiny linked-breakpoint indicator; editing the notch updates everywhere cleanly. |

## 2. The 5 Zero-Syntax Interactive Patterns Explored in `s01b-variants-triggers.pc`
1. **Interactive Width Range Bar (`Screen | Card`):** Direct draggable dual-handle range slider (`0 — 640 — 1024 — 1440`) with one-tap `Phone · Tablet · Desktop` presets — replaces all `<`, `>=`, and `@media` syntax.
2. **Spatial AND/OR Combination Rows (Full DNF, Zero Math):** Same row = AND (`[ Solid ] [ Hover ]`), stacked `or` row = OR (`[ Outline ] [ Focus ]`) — handles 100% of Paperclip's DNF combinations without a single `+` or `,`.
3. **Zero-Setup Built-In States & Environment Shelf:** Built-in portable states (`Hover`, `Press`, `Focus`, `Touch`, `High Contrast`, `Reduced Motion`, `RTL`) work immediately out of the box with zero rule setup.
4. **Plain-English Smart Condition Builder:** For prop-driven triggers (`When [ Item Count ] [ is more than ] [ 4 ]`) — zero `==`, `>`, or code expressions.
5. **Direct On-Canvas Responsive Breakpoint Ruler:** Drag the artboard edge or ruler notches directly on stage — crossing `640px` automatically switches the active visual state from `Desktop` → `Phone` with zero manual rule writing!

## 3. UI-First Simplified Model & Additive Paperclip DSL Refinements (Zero Breaking Changes)

To keep Studio calm, unambiguous, and 11/10 while preserving 100% of Paperclip's expressive power (and zero breaking changes to existing `.pc` grammar), the canonical Studio UX and additive DSL conventions align as follows:

| # | UI-First Rule (Studio & AI Canonical Pattern) | Additive Paperclip DSL Refinement | Backward Compatibility |
|---|---|---|---|
| **1** | **Single active combo on style edits (`AND` only)** — what is selected/checked in the `Variants` flyout is always the exact single state being viewed and edited (no ambiguous multi-branch `OR` rule strips). | Canonical emission uses `style variant a + b` (single combo). Shared styles across multiple states use either a **named trigger** (`any { hover, focus }`) or a **`public style` mixin**. | Parser continues accepting legacy comma-separated `style variant a, b` without error. |
| **2** | **Flat `Match: All \| Any` Trigger Sidecar + single-slider Range** — no nested `AND`-inside-`OR` builder cards. | Add first-class range sugar `viewport.width in 640px..1024px` (desugaring identically to `viewport.width >= 640px + viewport.width < 1024px`) and optional readable `all { ... }` / `any { ... }` trigger blocks. Rare `(A AND B) OR C` composes by referencing a named trigger inside `any { ... }`. | Pure parser sugar; lowers to existing `TriggerAtom::Compare` & DNF `combos`. |
| **3** | **3 Crystal-Clear State Buckets in UI:** (1) Component Variants, (2) Built-In States & Motion Poses, (3) Project Modes (Global Themes & Breakpoints). | Treat `public variant <name> [trigger { ... }]` as the single canonical project-wide construct for both Themes (`daylight`) and Breakpoints (`phone`, `tablet`), usable directly on both `token variant` and `style variant`. | `public trigger` remains supported as an alias/power primitive. |
| **4** | **Mutually-Exclusive Breakpoint Groups (`Phone \| Tablet \| Desktop`)** — radio buttons in the flyout + 1 continuous Breakpoint Ruler on canvas (impossible to combine `Phone + Desktop`). | Allow optional per-arm triggers on exclusive groups: `public variant screen = desktop \| tablet trigger { viewport.width in 640px..1024px } \| phone trigger { viewport.width < 640px }`. | Purely additive extension to `VariantKind::Exclusive` / `DocVariantDecl`. |
