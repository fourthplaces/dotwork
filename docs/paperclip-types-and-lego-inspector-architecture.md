# Paperclip TypeScript-Lite Type System & Visual Lego-Block Inspector — Architecture & Pressure Test

> **Status:** Design & Multi-Target Pressure Test (Aligned & Ready to Build)  
> **Related Tickets:** T16 (Unified Right-Panel Lego Inspector), T21 (Visual CSS Styles), T30 (Native SwiftUI/Metal Target)  
> **Related Docs:** [right-panel-lego-inspector-plan.md](./right-panel-lego-inspector-plan.md), [designer-evaluator-architecture.md](./designer-evaluator-architecture.md)

---

## 1. Executive Summary & Core Philosophy

Dotwork Studio needs a Right-Panel Inspector that feels **Framer-caliber** — visual, structured, conditional ("gets out of your way"), token-aware, and zero-ceiling — across **every** Paperclip target (`html`, `dotwork/brushwork`, `dotwork/skin`, future `swiftui`, `compose` / Android, `wgsl`, `three`) and **every** custom `.pc` or code-backed component.

Rather than encoding inspector structure inside doc comments (`/** @control("segmented") @when("...") */`) or overloading `=` for both types and defaults, Paperclip adopts a **Portable TypeScript-Lite Type System** (`type` declarations + `TypeExpr` on `prop`s + existing `variant ... trigger { ... }` narrowing + target `StyleSchema`s).

### Design Tenets
1. **Explicit, Obvious, Transparent:** One syntax for every concept, zero magic scope-spreading, zero hidden "works here, breaks there" cliffs.
2. **Paperclip Stands on Its Own:** Target languages (TypeScript, Swift, Kotlin, Rust/WGSL) triangulate a clean **Portable Core**, never wagging the dog — every type you can declare in Paperclip is 100% usable inside pure `.pc` without requiring a host script.
3. **Explicit Layer Boundary (`target`):**
   - **Portable Core (`target any`):** `type`, `prop`, `variant`, `slot`, portable `token`s, `trigger` narrowing — guaranteed 1-to-1 lowering to **every** target with zero lossy `Any` hacks.
   - **Platform Layer (`target html`, `target swiftui`, `target compose`, `target dotwork/brushwork`):** Platform elements (`div`, `VStack`, `Column`), platform `style` properties & units (`1fr`, `100vh`, `::placeholder`, `backdrop-filter`), platform-specific tokens & `script`s — validated explicitly by each target's `TargetSchema`.
4. **`:` is always a Type, `=` is always a Default Value** — zero ambiguity.
5. **One `TypeExpr` AST drives five consumers:**
   1. **Static Validation (`paperclip::schema`)** — type-checks prop defaults, instance call sites, token bindings, and narrowed variant triggers with *"Did you mean…?"* hints.
   2. **Strongly Typed Codegen (`pc-react`, future `pc-swift`, `pc-compose`, `pc-rust`)** — emits idiomatic, HOC-safe types with zero runtime bloat.
   3. **Studio Visual Lego Inspector (`InspectorView` + `inspector-controls.pc`)** — maps types to Lego blocks, discriminated unions to conditional UI, and optional records (`border?: Border`) to Framer-style `+ Section` progressive disclosure.
   4. **Target Style Panels (HTML CSS, Brushwork, SwiftUI, Compose)** — HTML's `Layout`, `Spacing`, `Size`, `Typography`, `Fill`, `+ Border`, `+ Effects` sections use the **exact same `TypeExpr` → Lego compiler** as custom components.
   5. **AI / MCP Introspection (`dotwork_pc_interface`, `dotwork_target_schemas`)** — agents receive exact machine-readable schemas automatically.

---

## 2. Proposed Paperclip Syntax (TypeScript-Lite)

### 2.1 Named Type Declarations (`type` / `public type`)
Records and discriminated unions are always declared as explicit named `type`s (allowed at top-level and inside `namespace` blocks). Types are pure shapes (no `= default` inside `type`; defaults live on `prop`s, just like TypeScript).

```pc
target any

public type Direction = "row" | "column"
public type Align     = "start" | "center" | "end" | "stretch"

public type Border = {
  /** @control("slider") @min(0) @max(12) @step(1) */
  width: length
  style: "solid" | "dashed" | "dotted"
  color: color
}

// Discriminated union -> automatic conditional Inspector fields & portable sum type
public type Layout =
  | { display: "block" }
  | { display: "flex", direction: Direction, align?: Align, gap?: length }
  | { display: "grid", columns: int, gap?: length }
```

Cross-file imports work identically to tokens/components:
```pc
import "./types.pc" as t

public component Card {
  prop title: string = "Untitled"
  /** @group("Layout") */
  prop layout: t.Layout = { display: "flex", direction: "column", gap: 8px }
  /** @group("Spacing") */
  prop padding: insets = 12px
  prop border?: t.Border
  /** @control("slider") @min(0) @max(1) @step(0.05) @sweet(0.3..1.0) @group("Effects") */
  prop opacity: number = 1.0

  render div root {
    text title
  }
}
```

### 2.2 Pure-`.pc` Narrowing via Existing `variant ... trigger { ... }` (Zero New Keywords!)
Paperclip **already** parses and serializes `TriggerAtom::Compare` (`layout.display == "flex"`) and `TriggerAtom::Reference` (`border`) inside `variant ... trigger { ... }` (`ast.rs:384-397`). We reuse it directly for sound type narrowing inside `style variant ...` blocks:

```pc
public component Stack {
  prop layout: Layout = { display: "flex", direction: "column", gap: 8px }
  prop border?: Border

  variant isFlex trigger { layout.display == "flex" }
  variant isGrid trigger { layout.display == "grid" }
  variant hasBorder trigger { border }

  render div root {
    style {
      display: layout.display
      gap: layout.gap
    }
    style variant isFlex {
      flexDirection: layout.direction
    }
    style variant isGrid {
      gridTemplateColumns: repeat(layout.columns, 1fr)
    }
    style variant hasBorder {
      borderWidth: border.width
      borderColor: border.color
    }
  }
}
```

**Narrowing & derived-variant rules (100% explicit & sound):**
- **Derived prop-trigger variants:** A `variant` whose triggers reference component `prop`s (`layout.display == "flex"`, `border`) is **computed automatically** from those props — it is NOT emitted as a conflicting manual boolean prop on `Base*Props` (so a caller can never force `isFlex={true}` while `layout.display == "grid"`).
- **Existing CSS/media variants unchanged:** Variants triggered by `:hover`, `:focus`, `@media`, or with no trigger keep their existing optional boolean override prop — 100% backwards-compatible.
- **Sound narrowing:** Inside `style variant V`, a prop is narrowed ONLY when every OR-branch of `V`'s trigger establishes that narrowing (mixing `:hover` with `layout.display == "flex"` does not narrow `layout`). Writing `layout.direction` outside a narrowed `style variant` fails statically with a clear hint (*"`direction` is only present when `layout.display == \"flex\"`."*).

### 2.3 Three Distinct Prop Optionality Forms
Every target keeps these three cases cleanly separated:

| Paperclip (`.pc`) | Meaning | TypeScript | SwiftUI | Jetpack Compose (Kotlin) | Rust |
|---|---|---|---|---|---|
| `prop label: string` | Required, non-null | `label: string` | `let label: String` | `label: String` | `pub label: String` |
| `prop tone: Tone = "a"` | Optional at call site, has default (never null inside body) | `tone?: Tone` | `var tone: Tone = .a` | `tone: Tone = Tone.A` | `tone: Tone` *(default)* |
| `prop border?: Border` | Optional & nullable (may be absent inside body) | `border?: Border` | `var border: Border? = nil` | `border: Border? = null` | `pub border: Option<Border>` |

### 2.4 Clean Boundary Between `variant` and `prop`
- **`variant`** = visual state / interaction / media / derived prop-condition trigger (`variant active`, `variant tone = neutral | warning | error`, `variant isFlex trigger { layout.display == "flex" }`). Drives `style variant ...` blocks.
- **`prop`** = typed parameter / data / structured configuration (`prop layout: Layout`, `prop opacity: number`, `prop label: string`). Drives expressions, text, style bindings, derived variant triggers, script logic, and strongly typed host APIs.

---

## 3. Portable TypeScript-Lite Core (`paperclip::ast::TypeExpr`)

To stay **100% target-agnostic (Wall 20)** and compile cleanly to TypeScript, Swift, Kotlin, Rust, WGSL, and JSON Schema without lossy `Any` fallbacks, Paperclip defines a deliberate **Portable Core** (no conditional types `T extends U ? X : Y`, no `infer`, no mapped types, no arbitrary untagged unions):

```rust
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum TypeExpr {
    /// Built-in scalar or semantic design primitive:
    /// `string`, `int`, `number` (float), `bool` (alias `boolean`),
    /// `color`, `length`, `percent`, `angle`, `insets`,
    /// `vec2`, `vec3`, `seed`, `asset`
    Primitive(PrimitiveType),

    /// Literal singleton (`"flex"`, `"row"`, `1`, `true`) — building block for enums & union tags.
    Literal(TypeLiteral),

    /// Reference to a local, namespaced, or imported `type` alias (`Direction`, `ui.Border`, `t.Layout`).
    Named(RefPath),

    /// Record / struct (`{ width: length, style?: "solid" | "dashed", color: color }`) —
    /// allowed in `type` declarations (not anonymous inline on `prop`s, keeping nominal targets portable).
    Record { fields: Vec<TypeField> },

    /// Homogeneous array (`color[]`, `Stop[]`).
    Array(Box<TypeExpr>),

    /// Fixed-length tuple (`[number, number]`).
    Tuple(Vec<TypeExpr>),

    /// Union: strictly restricted to Portable Core forms:
    ///   1. Literal union (`"row" | "column"`)
    ///   2. Discriminated record union (`{ display: "flex", ... } | { display: "grid", ... }`)
    ///   3. Nullable union (`T | null`, equivalent to `T?`)
    Union(Vec<TypeExpr>),

    /// Nullable / optional shorthand (`Border?`).
    Optional(Box<TypeExpr>),
}

pub struct TypeField {
    pub name: String,
    pub optional: bool,
    pub ty: TypeExpr,
    pub doc: Option<DocComment>,
    pub constraints: Vec<Decl>, // optional `where { range: 0..1, step: 0.05, ... }`
    pub span: Span,
}
```

### Why These Primitives Matter Across All Targets
- **`int` vs `number`:** SwiftUI (`.lineLimit(Int)` vs `.opacity(Double)`), Jetpack Compose (`Text(maxLines: Int)` vs `Modifier.alpha(Float)`), and WGSL (`i32` vs `f32`) all require distinct integer and float types.
- **`insets` (first-class 4-side spacing):** Replaces fragile `length | { top, right, bottom, left }` unions — lowers natively to CSS `PcInsets`, SwiftUI `EdgeInsets`, Jetpack Compose `PaddingValues`, Rust/WGSL `[f32; 4]`, and the Studio linked/split Quad Lego block. Accepts shorthand `12px`, `8px 12px`, or `{ top: 8px, right: 12px, bottom: 8px, left: 12px }` in `.pc`.
- **Pure `length` + `percent`:** `length` is always a physical/logical distance (`PcLength` / `CGFloat` / `Dp` / `f32`); `percent` is a relative fraction (`"50%"` / `Double` / `Float` / `f32`). Platform-specific CSS sizing (`auto`, `1fr`, `100vh`, `calc(...)`) is validated by `target html`'s `TargetSchema` without polluting `target any`.
- **Semantic `color` & `asset`:** Parsed semantically in Rust so `#ff0000` compiles to `#ff0000` (CSS), `Color(red: 1, green: 0, blue: 0)` (SwiftUI), `Color(0xFFFF0000)` (Compose), `vec4<f32>(1, 0, 0, 1)` (WGSL), and `asset` compiles to URL/import (HTML), `ImageResource` (SwiftUI), or `@DrawableRes`/`Painter` (Compose).

---

## 4. Mapping Types → Visual Lego Blocks (Zero Boilerplate)

| `TypeExpr` Pattern | Default Lego Block (`inspector-controls.pc`) | Example |
|---|---|---|
| `Union` of ≤4 string literals | `InspectorSegmented` (pill bar + optional icons) | `"row" \| "column"` |
| `Union` of >4 string literals | `InspectorSelect` (dropdown) | `"Inter" \| "Manrope" \| ...` |
| `Primitive(Bool)` | `InspectorToggle` | `wrap: bool` |
| `Primitive(String)` | `InspectorTextInput` | `label: string` |
| `Primitive(Int)` | `InspectorNumberBox` (`step: 1`, integer snap) | `columns: int` |
| `Primitive(Number)` + `@min/@max` or `range` | `InspectorSlider` (with optional `@sweet` band) | `/** @control("slider") @min(0) @max(1) */ prop opacity: number = 1` |
| `Primitive(Number)` (no range) | `InspectorNumberBox` | `aspect: number` |
| `Primitive(Length \| Percent)` | `InspectorNumberBox` + unit + spacing/radius token chips | `gap: length` |
| `Primitive(Angle)` | `InspectorAngleField` (degree scrub + mini dial, `Shift` 15° snap) | `rotate: angle` |
| `Primitive(Insets)` | Linked/split `quad` box + spacing token chips | `padding: insets` |
| `Primitive(Color)` | `InspectorColorChip` + `InspectorSwatchGrid` (`tokens.pc` swatches) | `fill: color` |
| `Primitive(Seed)` | `InspectorSeedRow` (input + dice reroll) | `seed: seed` |
| `Primitive(Asset)` | Image/asset thumbnail + upload + sample pills | `poster: asset` |
| `Primitive(Vec2)` or `[number, number]` | `InspectorPairedGrid` (`vec2` 2-up scrub + optional link) | `at: vec2` |
| `Record` (required) | Collapsible `InspectorSection` / nested group | `font: Typography` |
| `Record` (optional: `border?: Border`) | **Progressive `+ Border` row** — collapsed single line until activated | `border?: Border` |
| **Discriminated `Union`** of `Record`s | Tag selector (`display`) + fields of **only** the active branch | `Layout` |
| `Array<T>` | Compact repeatable list (`+ Add item`, reorder, delete — e.g. shadows/stops) | `shadows?: Shadow[]` |

### 4.2 Framer-Style Designer Control Mapping via `docco` Comments

Paperclip's existing structured `docco` comments (`ast.rs:2` — *"cleanly separated from runtime semantics"*) already support `@label`, `@group`, `@role`, and `@hidden` on `prop`s (`infer.rs:1331-1344`). Extending `docco` to **`type` declarations**, **`type` fields**, and **`prop`s** lets authors customize how any type or property maps to the Designer's registered Lego controls — **without** polluting runtime types or compiled code:

```pc
public type Border = {
  /** @control("slider") @min(0) @max(12) @step(1) @unit("px") */
  width: length
  /** @control("segmented") */
  style: "solid" | "dashed" | "dotted"
  color: color
}

public component Card {
  /** @control("slider") @min(0) @max(1) @step(0.05) @sweet(0.3..1.0) @group("Effects") */
  prop opacity: number = 1.0

  /** @label("Width") @row("size") @group("Size") */
  prop width: length = 240px
  /** @label("Height") @row("size") @group("Size") */
  prop height: length = 160px

  /** @hidden */
  prop debugId?: string
}
```

**How this wires end-to-end into Dotwork Studio's Designer Control Registry:**
1. **`paperclip::infer` (`ControlHint` on `InferredProp` & `InferredTypeField`)** extracts structured `docco` annotations (`@control`, `@min`, `@max`, `@step`, `@sweet`, `@unit`, `@label`, `@group`, `@row`, `@role`, `@hidden`) alongside the resolved `TypeExpr` (and merges any legacy `{ min, max, step }` constraints as fallback).
2. **Designer Control Registry (`@dotwork/stage-protocol` + `InspectorView.tsx`)** registers each Lego control kind (`slider`, `number`, `segmented`, `select`, `toggle`, `text`, `color`, `vec2`, `quad`, `angle`, `seed`, `asset`, `optionalSection`).
3. **Zero-Config Default + Explicit Override:**
   - No `docco` comment? The Designer automatically picks the smart default Lego block from the `TypeExpr` table above.
   - Explicit `@control("slider")` (or `@control("segmented")`, `@row("size")`, etc.) overrides the default control directly and validates against the Designer's registered control kinds (unknown `@control("...")` produces a helpful warning with registered control names).
   - `docco` on a `type` field (`Border.width`) applies everywhere `Border` is used, and a component `prop` can override presentation locally (`@group`, `@label`, `@hidden`).
4. **Zero Runtime Footprint:** Every `docco` annotation is stripped from compiled TypeScript, SwiftUI, Jetpack Compose, and Rust/WGSL output — keeping compiled code 100% pure.

---

## 5. Deep Pressure Test — 8 Hard Questions & Concrete Mitigations

### Pressure Test #1: TypeScript Codegen & Higher-Order Components (`pc-react`)
**How `pc-react` works today** ([libs/rust/paperclip-html/src/css.rs:3315-3757](file:///Users/craig/Developer/fourthplaces/dotwork/libs/rust/paperclip-html/src/css.rs#L3315-L3757)):
```tsx
export type BaseButtonProps = {
  // 1. `.pc` props
  // 2. `.pc` manual/CSS variants (NOT derived prop-trigger variants)
  // 3. named slots (excluding `children`)
  // 4. named element override objects (`root?: HTMLAttributes`, `icon?: Partial<ComponentProps<typeof Icon>>`)
  className?: string;
  style?: React.CSSProperties;
  $$scopeClassName?: string;
  children?: React.ReactNode;
};

const _Button = React.forwardRef<HTMLElement, BaseButtonProps>(...);
export const Button = React.memo(_script_0.Button(_Button));
export type ButtonProps = React.ComponentProps<typeof Button>;
```

**Mitigations built into the design:**
1. **`Base<Comp>Props` is ALWAYS a flat object type `{ ... }`:** Because there is no `props:` root-union shorthand, discriminated unions always live as named fields (`layout?: Layout`), so HOCs writing `Omit<BaseCardProps, "internal">` NEVER collapse unions in TypeScript!
2. **Zero Silent Key Shadowing:** Static validation in `paperclip::schema` catches:
   - `pc.duplicate_component_member` — forbids a `prop` colliding with a `variant`, `slot`, or named `render` element on the same component.
   - `pc.reserved_target_prop` (target-schema-driven, Wall 20 clean) — `paperclip-html`'s `TargetSchema` reserves `className`, `style`, `children`, `ref`, `key`, `$$scopeClassName`; `compose` reserves `modifier`, etc.
3. **Type-Only Cross-File Imports & HOC Re-Exports:**
   - `public type Border = ...` in `types.pc` emits `export type Border = ...` in `types.pc.tsx` AND `types.pc.d.ts`, so HOCs (`./Card.tsx`) can `import type { BaseCardProps } from "./card.pc"` and `import type { Border } from "./types.pc"` with zero circular runtime deps.
   - Importing `import "./types.pc" as t` solely for types emits `import type * as t from "./types.pc";` (separate from runtime `collect_used_import_namespaces`).
4. **Derived Prop-Trigger Variants:** Variants with prop triggers (`variant isFlex trigger { layout.display == "flex" }`) evaluate the trigger expression at runtime (`const _isFlex = layout.display === "flex"`) and are NOT emitted as conflicting manual boolean props on `Base*Props`.

---

### Pressure Test #2: Dynamic CSS Values vs. Typed Props in `paperclip-html`
When a prop is bound in `style { gap: gap; padding: padding; borderWidth: border.width }`:
1. Emit tiny deterministic helpers **only when referenced** in `.pc.tsx`:
   - `_pcLen(v)` → `typeof v === "number" ? `${v}px` : v`
   - `_pcAngle(v)` → `typeof v === "number" ? `${v}deg` : v`
   - `_pcInsets(v)` → handles both scalar (`_pcLen(v)`) and `{ top, right, bottom, left }` → `"8px 12px 8px 12px"`!
2. Support **member-path references** (`border.width`, `border.color`, `layout.gap`, `layout.direction`) across `eval.rs`, `css.rs`, and `inspect.rs`, guarded cleanly by derived variant triggers (`...(isFlex ? { "--pc-flex-direction": layout.direction } : {})`).

---

### Pressure Test #3: Multi-Target Compilation (`html`, `swiftui`, `compose`, `dotwork/brushwork`, `wgsl`)

| `TypeExpr` | HTML / TypeScript (`pc-react`) | SwiftUI (`swiftui`) | Jetpack Compose (`compose` / Kotlin) | Brushwork / Rust / WGSL |
|---|---|---|---|---|
| `string` | `string` | `String` | `String` | `String` *(CPU-side)* |
| `int` | `number` | `Int` | `Int` | `i32` |
| `number` | `number` | `Double` | `Float` | `f32` |
| `bool` | `boolean` | `Bool` | `Boolean` | `bool` / `u32` |
| `color` | `string` (`#hex` / `var(...)`) | `Color` | `androidx.compose.ui.graphics.Color` | `[f32; 4]` / `vec4<f32>` |
| `length` | `PcLength` (`number \| string`) | `CGFloat` | `Dp` | `f32` |
| `percent` | `PcPercent` (`number \| string`) | `Double` (`0..1`) | `Float` (`0f..1f`) | `f32` (`0..1`) |
| `angle` | `PcAngle` (`number \| string`) | `Angle` | `Float` (deg) | `f32` (rad) |
| `insets` | `PcInsets` | `EdgeInsets` | `PaddingValues` | `[f32; 4]` |
| `vec2` / `vec3` | `[number, number]` | `CGPoint` / `SIMD3<Float>` | `Offset` / `FloatArray` | `[f32; 2]` / `vec2<f32>` |
| `asset` | URL / ES import | `ImageResource` | `@DrawableRes Int` / `Painter` | Texture / resource handle |
| `"a" \| "b"` | `"a" \| "b"` | `enum T: String, Hashable, Sendable` | `enum class T` | `enum T` / `u32` tag |
| `Record` | `{ k: T; k2?: T2 }` | `struct T: Hashable, Sendable` | `data class T(...)` | `struct T` |
| Discriminated `Union` | `{ tag: "a"; ... } \| { tag: "b"; ... }` | `enum T { case a(...); case b(...) }` | `sealed interface T { data class A(...): T }` | `enum T { A { ... }, B { ... } }` |
| `Optional<T>` | `T \| undefined` (`?`) | `T?` | `T?` | `Option<T>` / `has_flag + T` |

**Portability Guardrails:**
1. **No arbitrary untagged unions:** Only literal unions, discriminated record unions (with identifier-safe tag values for clean enum case names in Swift/Kotlin/Rust), and nullables (`T?`). Reject `string | bool | { a: number }` with `pc.non_portable_union`.
2. **Named `type`s for records & discriminated unions:** Keeps nominal languages (Swift, Kotlin, Rust) 100% consistent — passing `border: Border` from Component A to Component B works identically on every target with zero nominal mismatch.
3. **Target keyword escaping:** Backends escape target-reserved keywords (`\`default\`` in Swift, `` `val` `` in Kotlin, `r#match` in Rust) and convert `camelCase` → `snake_case` in Rust/WGSL deterministically.

---

### Pressure Test #4: Token Interoperability (`var(theme.accent)` vs. `color` / `length`)
- Type checking resolves `Expr::Var(path)` via `PcGraph::resolve_token` first, infers the token's `TypeExpr`, and checks assignability!
- `theme.surface` (`color`) → assignable to `color` ✓; `theme.ink` (`color`) passed to `gap: length` → static error: *"Token `theme.ink` has type `color`, expected `length`."* ✓
- Optional explicit annotation on tokens (`public token gap: length = 8px`) is accepted cleanly when desired, while inference remains the effortless default.
- In the Designer Inspector, `color`, `length`, and `insets` controls auto-filter `tokens.pc` chips to matching token types and show the green `Token` provenance pill when bound.

---

### Pressure Test #5: Parser & Streaming-Fuzz Ambiguities (`libs/rust/paperclip/src/parser.rs`)
1. **`type` is a contextual keyword:** Valid ONLY at top-level and inside `namespace` blocks (just like `font`, `trigger`, `frame`). Existing element attributes like `render button root(type: "button")` keep parsing identically.
2. **Canonical `where { ... }` constraints:** Unambiguous on every `prop` and every `type` field (`prop opacity: number = 1 where { range: 0..1, step: 0.05 }`, `prop border: Border = { ... } where { label: "Stroke" }`). Legacy scalar `{ min: 0, max: 2 }` continues parsing silently for 100% backwards compatibility; canonical formatting emits `where { ... }`.
3. **Leading `|` on multi-line unions & flexible field separators:** Optional leading `|` after `=` in `type` unions; commas, newlines, or semicolons (plus optional trailing comma) inside `{ ... }` records.
4. **Friendly `boolean` alias:** Accepts both `bool` and `boolean`, formatting canonically to `bool`.
5. **Cycle detection & cross-file refactors:** Direct alias cycles (`type X = Y; type Y = X`) fail fast with `pc.cyclic_type`; recursive records are cycle-guarded in `infer.rs`. `graph_mutate.rs` gains `RenameType` / `DeleteType` and updates `TypeExpr::Named` across `RenameFile` / `RenameImportAlias` / `PruneUnusedImports`.

---

### Pressure Test #6: Designer AST Round-Trip & Undo Semantics
1. **Nested record field edits (`border.width: 1px → 2px`):** Uses `SetElementArg` / `SetPropDefaultSubKey` — never clobbers sibling keys or `var(theme.*)` tokens.
2. **Discriminated union branch switch (`layout.display: "flex" → "grid"`):** Merges shared keys (`gap`), strips old-branch-only keys (`direction`, `align`), seeds required new-branch keys (`columns: 2`), and commits as ONE atomic op (`⌘Z` restores the exact prior branch).
3. **Optional record toggle (`+ Border` / `× Remove Border`):** One atomic op to populate defaults or remove the prop/arg.
4. **HTML Visual Style Sections:** `Layout`, `Spacing`, `Size`, `Typography`, `Fill`, `+ Border`, `+ Effects` read `PcInspectedNode.styles` (with T18 `Token` / `Inherited from <Component>` / `Variant` / `Local` provenance pills) and commit variant-scoped `setElementStyleDecl` / `setElementStyleSubKey` / `removeElementStyleDecl`, plus editable Pseudo States and collapsed "All Declarations" escape hatch. Continuous scrubs preview at 60fps and commit one coalesced op on `pointerup`.

---

### Pressure Test #7 & #8: Backwards Compatibility & Architectural Walls
- **Zero migration tax:** Every existing `.pc` file parses identically; `PropDecl` upgrades cleanly from `prop_type: Option<String>` to `type_expr: Option<TypeExpr>` (projecting `type_name` for legacy consumers).
- **Wall 20 (Target Agnosticism):** `paperclip` core knows `TypeExpr` (never HTML/CSS/React/Swift/Compose); `@dotwork/ui` (`InspectorView`) knows `InspectorSection[]` + `InspectorControlSpec[]` (never CSS properties or Paperclip ASTs).
- **Wall 21 (Zero `useEffect` in views):** All new Lego controls (`NumberControl`, `Vec2Control`, `QuadControl`, `AngleControl`) use pure `useReducer` / `null`-when-idle drafts.

---

## 6. Phased Implementation Plan (4 Clean, Shippable Slices)

| Slice | Scope | Key Files | Acceptance Gate |
|---|---|---|---|
| **Slice 1 — Paperclip TypeScript-Lite Core (`TypeExpr` + `type` decls + trigger narrowing)** | Add `TypeDecl`, `TypeExpr`, `TypeField`, `int`/`insets`/`percent` primitives, `where { ... }` constraints, contextual `type` keyword (top-level & `namespace`), serializer/formatter idempotency, cycle + assignability + reserved-key + `variant` trigger narrowing validation, and cross-file `graph_mutate` (`RenameType`/`DeleteType`/`RenameFile` type-ref rewrites). | `libs/rust/paperclip/src/{ast,parser,serialize,semantic,schema,infer,graph_mutate,mutate}.rs`, `tests/` | `cargo test -p paperclip` passes (`format_idempotency`, `streaming_fuzz`, `graph_fuzz`, type-checking & variant-trigger narrowing tests). |
| **Slice 2 — Strongly Typed `pc-react` Codegen + HOC & Multi-Target Proof** | Emit `export type` aliases, type-only `import type`s, exact TS union/record prop types on flat `Base<Comp>Props`, derived prop-trigger variant evaluation (`TriggerAtom::Compare`/`Reference`), `_pcLen`/`_pcAngle`/`_pcInsets` helpers, member-path prop bindings (`border.width`), and `.d.ts` emission; add Swift/Compose lowering matrix unit tests. | `libs/rust/paperclip-html/src/css.rs`, `libs/rust/paperclip/src/eval.rs`, `libs/rust/paperclip/src/inspect.rs`, tests | `cargo test -p paperclip-html` + `pnpm pc:build && pnpm pc:check && pnpm typecheck` pass with real HOC + discriminated union + derived variant trigger + cross-file `public type` fixtures. |
| **Slice 3 — Lego Block Renderer Completion (`@dotwork/stage-protocol` + `@dotwork/ui`)** | Add `number`, `vec2`, `quad`, `angle` control kinds + `rowGroup` 2-up pairing + progressive `optional` (`+ Section`) activation + token-type picker chips to `protocol.ts`, `schema.ts`, and `InspectorView.tsx` (100% self-hosted in `inspector-controls.pc`, zero `useEffect` — Wall 21). | `libs/stage-protocol/src/{protocol,schema}.ts`, `libs/ui/src/views/panels/InspectorView.tsx`, `libs/ui/src/studio-ui.dotproj/pc/inspector-controls.pc` | `pnpm typecheck && node scripts/check-walls.mjs && pnpm test` pass; visual showcase verified in Dark & Light modes on `:8651`. |
| **Slice 4 — Unified HTML Style Schema & Component Type Inspector** | Build declarative `htmlStyleSchema.ts` (`Layout`, `Spacing`, `Size`, `Typography`, `Fill`, `+ Border`, `+ Effects`) + upgrade `pcInspector.ts` to compile `TypeExpr` (discriminated unions, optional records, `insets`/`quad`, `vec2`, `angle`, token chips) into `InspectorSection[]`; wire into `RightPanel.tsx` alongside T18 provenance, Pseudo States, and collapsed "All Declarations" escape hatch. | `libs/studio/src/session/{htmlStyleSchema,pcInspector}.ts`, `libs/studio/src/containers/RightPanel.tsx`, `libs/ui/src/views/panels/PcPropertiesPanel.tsx` | End-to-end verification on `studio-ui.dotproj` (`sess-1`): visual Flex/Grid switching, Padding quad + token binding, `+ Border` progressive activation, discriminated-union component props, and single-step `⌘Z` undo across every edit. |
