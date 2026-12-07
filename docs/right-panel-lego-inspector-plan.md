# Right Panel "Lego-Block" Inspector & Paperclip UI Plan

> **Goal:** Unify and dress up Dotwork Studio's right-hand Design Inspector across **all** engines (Brushwork/Particle, Render-Module/Shaders, HTML/Paperclip, and future native/3D targets) using a single, platform-agnostic **Lego-block control schema**, Paperclip docco annotations (`@control`, `@section`, `@row`), and self-hosted Paperclip UI components (`inspector-controls.pc`).

---

## 1. Current-State Audit (Homework Summary)

Auditing the codebase reveals that the right panel is currently split across **two different visual systems** with **three overlapping code paths**:

| Layer / File | Current State | Gaps |
|---|---|---|
| [libs/stage-protocol/src/protocol.ts](file:///Users/craig/Developer/fourthplaces/dotwork/libs/stage-protocol/src/protocol.ts#L617-L719) & [schema.ts](file:///Users/craig/Developer/fourthplaces/dotwork/libs/stage-protocol/src/schema.ts) | Framer-inspired `PropertySchema` + 9 `InspectorControlSpec` kinds (`slider`, `select`, `color`, `toggle`, `seed`, `text`, `pills`, `image`, `action`), provenance chips, `sweetRange`, `lockable`, `tokenSwatches`. | Missing compact layout/numeric Lego blocks (`number`, `vec2`, `quad`, `angle`, `declList`), no 2-up row pairing (`W`/`H`, `X`/`Y`), and `InspectorSection` lacks collapsible/action-header metadata. |
| [libs/ui/src/views/panels/InspectorView.tsx](file:///Users/craig/Developer/fourthplaces/dotwork/libs/ui/src/views/panels/InspectorView.tsx) & [libs/ui/src/styles/inspector.css](file:///Users/craig/Developer/fourthplaces/dotwork/libs/ui/src/styles/inspector.css) | 906 lines of hand-coded TSX + 308 lines of legacy `.dw-insp-*` CSS. Shared by `RightDesignerPanel`, `DesignPopover`, and `BoardDialsPanel`. | Not converted to Paperclip yet (only imports `InspectorSwatchChip` from `inspector-board.pc`). Hardcoded dark-mode rgba gradients (`linear-gradient(...)` inline on sliders), inconsistent with Paperclip's `tokens.pc` Light/Compact themes. |
| [libs/ui/src/studio-ui.dotproj/pc/inspector-board.pc](file:///Users/craig/Developer/fourthplaces/dotwork/libs/ui/src/studio-ui.dotproj/pc/inspector-board.pc) | Only 3 early stub components (`InspectorControlRow`, `InspectorSliderBar`, `InspectorSwatchChip`) — `InspectorControlRow` and `InspectorSliderBar` are unused at runtime. | Needs the complete, interactive Lego-block control kit authored natively in Paperclip (now that `paperclip-html` supports `style "::-webkit-slider-thumb"`, `style "::placeholder"`, and `style ":focus-visible"`!). |
| [libs/ui/src/views/panels/PcPropertiesPanel.tsx](file:///Users/craig/Developer/fourthplaces/dotwork/libs/ui/src/views/panels/PcPropertiesPanel.tsx) & [libs/html-host/src/patcher.ts](file:///Users/craig/Developer/fourthplaces/dotwork/libs/html-host/src/patcher.ts#L607-L697) | `patcher.ts` emits a read-only `html-computed` dump of 8 raw CSS strings; `PcPropertiesPanel` (561 lines of inline `style={{ ... }}`) is bolted onto `dialsFooter` with raw `property: rawString` text inputs. | HTML elements don't get rich typed controls (layout segmented pills, spacing quad box, color swatches, typography selectors), and styling/spacing drifts from `InspectorView`. |
| [libs/rust/paperclip/src/infer.rs](file:///Users/craig/Developer/fourthplaces/dotwork/libs/rust/paperclip/src/infer.rs#L1060-L1142) & [libs/studio/src/session/pcInspector.ts](file:///Users/craig/Developer/fourthplaces/dotwork/libs/studio/src/session/pcInspector.ts) | `infer.rs` already reads `@label`, `@group`, `@role`, `@hidden` from `PropDecl.doc` and `min`/`max`/`step`/`sweet`/`options` from constraints. `pcInspector.ts` maps inferred props into `InspectorSection[]` + `PcMutationOp`. | `infer.rs` does not yet parse `range: a..b` (only `min`/`max`), `@control(...)`, `@section(...)`, or `@row(...)`. `pcInspector.ts` flattens all props into one `Component Props` section and skips `angle`, `vec2`, `quad`, `seed`, `pills`, and `hidden`. |
| [libs/particle-host/src/inspector.ts](file:///Users/craig/Developer/fourthplaces/dotwork/libs/particle-host/src/inspector.ts) & [libs/render-host/src/inspector.ts](file:///Users/craig/Developer/fourthplaces/dotwork/libs/render-host/src/inspector.ts) | Brushwork emits ~40 sliders/selects/colors/toggles across Brush, Marks, Flow, Arrow, Placement. Render-Module emits presets, states, transitions, image/text slots, sliders, colors, toggles, selects, seeds. | Long vertical walls of single sliders (e.g. `X`, `Y`, `Drift X`, `Drift Y`, `Parallax X`, `Parallax Y` could be crisp 2-up `vec2` Lego rows inside collapsible sections). |

---

## 2. Four-Layer Architecture

```mermaid
flowchart TB
    L1["1. Authoring Contract (Paperclip .pc)<br/>prop constraints + docco @section / @control / @row / @sweet / @hidden"]
    L2["2. Universal Lego Protocol (@dotwork/stage-protocol)<br/>InspectorSection[] + 13 typed InspectorControlSpec Lego blocks"]
    L3["3. Engine Adapters (Zero UI Coupling)<br/>Brushwork (particle-host) · Shaders (render-host) · HTML (pcInspector + html-host) · Future SwiftUI/3D"]
    L4["4. Self-Hosted Renderer Kit<br/>Web Studio: studio-ui.dotproj/pc/inspector-controls.pc<br/>Mobile (T12): Responsive bottom-sheet renderer<br/>Native (T13/T14): SwiftUI InspectorKit"]

    L1 --> L2
    L3 --> L2
    L2 --> L4
```

**Core invariants:**
- **Zero engine conditionals in `@dotwork/ui` (Wall 20):** `InspectorView` only renders `InspectorSection[]` + `InspectorControlSpec[]`.
- **One visual language everywhere:** `RightDesignerPanel`, `DesignPopover`, and `BoardDialsPanel` all compose the same Paperclip-compiled Lego blocks from `inspector-controls.pc`, honoring `tokens.pc` (`light` and `compact` variants).
- **Platform-agnostic wire contract:** Everything in `InspectorSection` / `InspectorControlSpec` stays plain JSON-serializable so Web Studio, mobile bottom sheets (T12), and native SwiftUI inspectors (T13/T14) can render the exact same right panel.

---

## 3. Layer 1: Paperclip Docco & Constraint Contract

Paperclip's parser **already supports** structured `@name(arg, key: val)` docco annotations on `PropDecl` (`ast::DocComment`). No grammar changes are required.

### Supported Docco Annotations on `prop`
```pc
/**
 * Particle density across the stroke.
 * @section("Brush")
 * @label("Density")
 * @control("slider", unit: "%", sweet: 0.6..1.4)
 */
prop density: number = 1.0 { range: 0.1..3.0, step: 0.05 }

/**
 * Stack direction.
 * @section("Layout")
 * @control("segmented")
 */
prop direction = "row" | "column"

/**
 * Offset in canvas space.
 * @section("Placement")
 * @row("position")
 * @control("vec2", labels: ["X", "Y"], unit: "px")
 */
prop at: vec2 = [0, 0]

/**
 * Inner spacing.
 * @section("Spacing")
 * @control("quad", unit: "px")
 */
prop padding = { top: 12px, right: 16px, bottom: 12px, left: 16px }
```

| Annotation / Constraint | Meaning |
|---|---|
| `@section("Name")` (or `@group("Name")`) | Groups prop into a collapsible `InspectorSection` (falls back to `prop namespace` name, then `"Properties"`). |
| `@label("Title")` | Human-readable display label (falls back to humanized prop name). |
| `@control("kind", ...)` | Explicit Framer-style control override: `slider`, `number`, `vec2`, `quad`, `segmented`, `select`, `color`, `toggle`, `text`, `seed`, `angle`, `image`, `action`. Optional named args: `unit`, `placeholder`, `labels`, `multiline`, `sweet`, `step`, `min`, `max`. |
| `@row("groupKey")` | Hints to place consecutive controls sharing the same `rowKey` side-by-side in a 2-column grid (e.g. `W` + `H`, `Size` + `Line Height`). |
| `@sweet(lo..hi)` | Visual sweet-spot range band on sliders (and Roll/Sweep bounds). |
| `@hidden` | Hides internal/plumbing props from the inspector. |
| `{ range: a..b, step: s, unit: "px", options: [...] }` | Also fix `infer.rs` to parse `range: a..b` into `min`/`max` alongside explicit `min`/`max`. |

### Smart Default Inference (When `@control` Is Omitted)
| Inferred Type + Constraints | Default Lego Control |
|---|---|
| `number` / `length` **with** `range` (`min` & `max`) | `slider` (scrubbable label + numeric readout + track) |
| `number` / `length` **without** `range` | `number` (compact scrubbable box + unit badge) |
| `angle` (`deg` / `rad`) | `angle` (compact degree scrub + dial indicator) |
| `enum` with `<= 4` short options (`<= 8` chars each) | `segmented` (pill bar) |
| `enum` with `> 4` options (or long labels) | `select` (dropdown) |
| `bool` | `toggle` (switch) |
| `color` | `color` (swatch + hex/token pill + palette) |
| `seed` (explicit `: seed` type) | `seed` (input + dice reroll button) |
| `vec2` / `{ x, y }` | `vec2` (paired `X` / `Y` scrub boxes, optional link toggle) |
| `{ top, right, bottom, left }` | `quad` (linked 1-input or split 4-side `T/R/B/L` grid) |
| `asset` (image) | `image` (preview + upload + sample pills) |
| `string` | `text` (single-line input with token autocomplete) |

---

## 4. Layer 2: Platform-Agnostic Lego Protocol (`@dotwork/stage-protocol`)

Extend `InspectorSection` and `InspectorControlSpec` cleanly (100% additive, backward-compatible with all existing engine adapters):

### Section Enhancements (`InspectorSection`)
```ts
export type InspectorSection = {
  id: string;
  title: string;
  scope: 'scene' | 'entity';
  role?: InspectorSectionRole; // add 'layout' | 'typography' | 'appearance' | 'advanced'
  summary?: string;
  /** Default collapsed state (e.g. true for advanced/raw declarations). */
  defaultCollapsed?: boolean;
  /** Optional inline header action (e.g. "+" to add a style declaration or attribute). */
  headerAction?: { id: string; label: string; icon?: 'plus' | 'reset' };
  targetId?: string | null;
  controls: InspectorControlSpec[];
};
```

### Common Control Metadata (on all `InspectorControlSpec` variants)
- `rowGroup?: string` — consecutive controls with matching `rowGroup` render in a 2-column grid row (e.g. `W` | `H`, `X` | `Y`).
- `provenance?: InspectorControlProvenance` (`local` | `inherited` | `override` | `token` | `variant` | `mixin` + `resettable`).
- `locked?: boolean`, `lockable?: boolean`.

### New Lego Control Variants (Added to Existing 9)
1. **`number`**: compact numeric box with prefix label (`W`, `H`, `Gap`), label-scrub (`Shift` for fine), unit suffix (`px`, `%`, `em`, `auto`), and token autocomplete.
2. **`vec2`**: paired 2-value control (`[number, number]`, labels like `['X', 'Y']` or `['W', 'H']`, optional `linkable` aspect/uniform lock).
3. **`quad`**: 4-sided box (`{ top, right, bottom, left }`, toggle between unified single input and 4-up `T / R / B / L` or `X / Y` inputs, with spacing token chips from `tokens.pc`!).
4. **`angle`**: compact degree input + mini circular dial indicator (`0°–360°`, `Shift` snaps to `15°`).
5. **`declList`**: structured key-value declaration list with provenance pills (`DeclProvenancePill` / `DeclOriginCard` already built in `right-panel.pc`!) + add/remove + token suggestions — giving HTML/Paperclip power users full access to *any* CSS property or attribute inside the same inspector shell.

*(Existing `pills` can be aliased/styled as `segmented` so existing adapters keep working unchanged.)*

---

## 5. Layer 3: Self-Hosted Paperclip UI Kit (`inspector-controls.pc`)

Create **`libs/ui/src/studio-ui.dotproj/pc/inspector-controls.pc`** (compiled via `pc-react` and showcased on an expanded `InspectorBoardCanvas` in `studio-showcase.pc` so every block can be visually tuned live in Dotwork Desktop!).

### Component Inventory (All Using `tokens.pc` Carbon Spacing + `light` / `compact` Variants)
1. **`InspectorSectionShell`** — collapsible section header (chevron, uppercase micro-label, optional muted summary, optional `+` icon button) + vertical control stack with hairline divider. Matches `SidebarSectionPanel` visual weight.
2. **`ControlRow`** — variants: `layout = stacked | inline | pair`, `origin = local | inherited | overridden | token`, `locked`. Renders the universal provenance dot, scrubbable label (`cursor: ew-resize`), optional provenance chip + `↺` reset, and lock icon button.
3. **`SliderControl`** — uses our newly supported `style "::-webkit-slider-thumb"` and `style "::-moz-range-thumb"` directly in `.pc`! Includes sweet-spot band, hairline fill track, and tabular-nums value readout (click to type exact value, double-click to reset).
4. **`NumberInputBox`** — compact recessed numeric field with muted prefix badge (`X`, `W`), right-aligned tabular number, unit suffix (`px`), `style ":focus-visible"`, and `style "::placeholder"`.
5. **`PairedGridRow`** — clean 2-column grid (`grid-template-columns: repeat(2, minmax(0, 1fr))`, `gap: theme.space02`) for `rowGroup` pairs, `vec2`, and `quad` (with optional link-chain button).
6. **`SegmentedBar` + `SegmentedOption`** — recessed pill track with crisp active surface pill (reusing/aligning with `SegmentedPillGroup` in `right-panel.pc`).
7. **`SelectField`** — crisp custom-styled select with chevron indicator and hover/focus states.
8. **`ToggleSwitch`** — clean pill switch (`on` / `off` variants) respecting both Dark and Light tokens.
9. **`ColorField` + `SwatchGrid` + `TokenSwatchChip`** — color chip (swatch + monospace hex or token name) + compact palette grid + live `theme.pc` token chips.
10. **`SeedField`** — monospace seed box + compact dice reroll button.
11. **`TextField`** — single/multi-line input with `style "::placeholder"` and token datalist support.
12. **`ImageSlotField`** — thumbnail preview + Upload button + sample pills.
13. **`ActionButton`** — full-width or inline secondary/accent action button.

### Retiring Legacy CSS
Once `InspectorView.tsx` composes `inspector-controls.pc.tsx`:
- Delete the `.dw-insp-*` control rules from [libs/ui/src/styles/inspector.css](file:///Users/craig/Developer/fourthplaces/dotwork/libs/ui/src/styles/inspector.css) (keeping only responsive layout media queries or moving them to `.pc`).
- Keep every existing `data-testid` (`design-inspector`, `inspector-section-*`, `inspector-control-*`, `inspector-lock-*`, `inspector-provenance-*`, `inspector-reset-*`, `inspector-sweet-*`, `inspector-pill-*`, `inspector-upload-*`, `inspector-action-*`) intact on the Paperclip component `root` props so all existing tests stay green.

---

## 6. Layer 4: Engine Integration & HTML Unification

### A. Brushwork (`libs/particle-host/src/inspector.ts`)
- Gets an immediate visual upgrade from Slice 1 with zero adapter rewrite.
- In Slice 2, tighten verbose single-slider lists:
  - Combine `Position X` + `Position Y` → `vec2` (`at`)
  - Combine `Drift X` + `Drift Y` → `vec2` (`drift`)
  - Combine `Parallax X` + `Parallax Y` → `vec2` (`parallax`)
  - Upgrade wind/flow direction to `angle`
  - Mark secondary sections (`Advanced`, `Parallax`, `Flow`) `defaultCollapsed: true` so the panel feels calm and scannable instead of a 40-slider scroll wall.

### B. Render-Module (`libs/render-host/src/inspector.ts`)
- Gets immediate Paperclip control styling + Light/Compact parity.
- Automatically groups paired shader params (`@row`) and displays live `theme.pc` color token swatches on color roles.

### C. HTML / Paperclip (`libs/studio/src/session/pcInspector.ts` + `libs/html-host/src/patcher.ts`)
- Replace the read-only `html-computed` 8-text dump in `patcher.ts` and unify `PcPropertiesPanel` into the same `InspectorSection[]` pipeline:
  1. **Identity & Frame** (`text` Id, `vec2` `X/Y`, `vec2` `W/H` when frame bounds exist)
  2. **Layout** (`segmented` `display` (`flex | grid | block`), `flexDirection` (`row | column`), `alignItems`, `justifyContent`, `number` `gap`)
  3. **Spacing** (`quad` `padding` and `margin` wired to `setElementStyleSubKey` + `tokens.pc` spacing chips!)
  4. **Typography** (`select` `fontFamily` populated from declared `font`s + tokens, `rowGroup` `fontSize` + `lineHeight`, `segmented` `textAlign`, `color` `color`)
  5. **Fill & Border** (`color` `background`, `color` `borderColor`, `rowGroup` `borderRadius` + `borderWidth`, `slider` `opacity`)
  6. **Component Props** (grouped by `@section` / `prop namespace`, respecting `@control`, `@row`, `@sweet`, `@hidden`)
  7. **All Styles & Attributes** (`defaultCollapsed: true`, `declList` with provenance pills + `+` add + `Used by` cross-file jumps)
- Every edit dispatches an invertible `PcMutationOp` (`setElementStyleDecl`, `setElementStyleSubKey`, `setElementArg`, `setPropDefault`, `setFrameBounds`), automatically supporting Undo/Redo, variant-scoped editing, and live Shadow DOM patching!

---

## 7. Phased Implementation Slices

| Slice | Scope | Key Files | Done When |
|---|---|---|---|
| **Slice 1 — Paperclip Lego UI Kit & Dressed-Up `InspectorView`** | Build `inspector-controls.pc` + expand `InspectorBoardCanvas` in `studio-showcase.pc`; migrate `InspectorView.tsx` (and `RightDesignerPanel` / `DesignPopover` / `BoardDialsPanel` by inheritance) off legacy `.dw-insp-*` CSS onto Paperclip components with Dark/Light/Compact parity. | `libs/ui/src/studio-ui.dotproj/pc/inspector-controls.pc`, `studio-showcase.pc`, `libs/ui/src/views/panels/InspectorView.tsx`, `libs/ui/src/styles/inspector.css` | Brushwork & Render-Module right panels render 100% via Paperclip `.pc` controls; `pnpm pc:check`, `pnpm typecheck`, `check-walls`, and visual showcase verify cleanly in Dark & Light modes. |
| **Slice 2 — New Lego Blocks (`number`, `vec2`, `quad`, `angle`) + Paperclip Docco (`@control`, `@section`, `@row`)** | Extend `paperclip/src/infer.rs` (`range`, `@control`, `@section`, `@row`), `@dotwork/stage-protocol` (`protocol.ts`, `schema.ts`), `pcInspector.ts`, and add the 4 new Lego components to `inspector-controls.pc` + `InspectorView.tsx`. | `libs/rust/paperclip/src/infer.rs`, `libs/stage-protocol/src/{protocol,schema}.ts`, `libs/studio/src/session/pcInspector.ts`, `inspector-controls.pc`, `InspectorView.tsx` | Any `.pc` component using `@section` / `@control` / `@row` automatically renders grouped, typed Lego controls; Brushwork `at`/`drift`/`parallax` collapse into crisp `vec2` rows. |
| **Slice 3 — Unified HTML Engine Inspector** | Map HTML/Paperclip selected elements into typed Lego sections (`Identity & Frame`, `Layout`, `Spacing`, `Typography`, `Fill & Border`, `Props`, `All Styles & Attrs` `declList`), replacing the read-only `html-computed` dump and retiring inline-styled `PcPropertiesPanel` duplication. | `libs/studio/src/session/pcInspector.ts`, `libs/studio/src/containers/RightPanel.tsx`, `libs/html-host/src/patcher.ts`, `libs/ui/src/views/panels/PcPropertiesPanel.tsx` | Selecting any HTML element in `studio-ui.dotproj` or `mothership` screens shows clean, editable typed Lego sections with provenance badges, token pickers, and full undo/redo. |
| **Slice 4 — Polish & Cross-Platform Validation** | Keyboard accessibility (`Arrow`/Tab/Enter/Esc across all Lego blocks), click-to-type numeric readouts on sliders, compact/mobile width adaptation (feeds T12), and `studio-ui.dotproj` screenshot verification. | `libs/ui/`, `libs/studio/`, unit & visual tests | All existing + new inspector tests pass across HTML, Brushwork, and Render-Module engines; zero `.dw-insp-*` legacy CSS left. |
