# Architecture — Universal Computed Properties, Platform Defaults & Override Provenance

> **Status:** Occam's-Razor Architecture Proposal (Step 4 of Design-First Process)  
> **Homework Doc:** [computed-properties-and-overrides-homework.md](./computed-properties-and-overrides-homework.md)  
> **Related Docs:** [modular-inspector-and-panes-homework.md](./modular-inspector-and-panes-homework.md), [multi-target-preview-architecture.md](./multi-target-preview-architecture.md), [paperclip-multi-target-fallbacks-architecture.md](./paperclip-multi-target-fallbacks-architecture.md)  
> **Guiding Principle:** No sledgehammer. Zero layout-engine rewrites, zero platform leakage into `paperclip` core, zero per-frame provenance overhead. **Four small, composable primitives** snap onto existing crate boundaries and roll out in four independently shippable slices.

---

## 1. Historical Lessons Folded In from `legacy-paperclip`

Inspecting `paperclip-ui/legacy-paperclip` (`packages/paperclip-core/native/src/pc/runtime/inspect_node_styles.rs`, `inspect_selector_info.rs`, `packages/paperclip-utils/src/css/style-inspection.ts`, and `tandem-designer`'s `ComputedInspector` / `RuleInspector` / `EditManager`) surfaced **seven battle-tested lessons** that are folded directly into this design:

1. **Keep the dual projection (Property-Centric Stack *and* Source/Rule Grouping) without reverse-engineering compiled CSS:**  
   `legacy-paperclip` ran `inspect_node_styles` in Rust (returning ordered rules with per-declaration `active: bool` and `sourceId` handles) and pivoted it into a per-property view via `squashInspection`. Its biggest pain point — explicitly called out in `StyleRule.tsx` — was inspecting *compiled CSS selector strings* (`._376a18c0._376a18c0`, `[class]._80f4925f_item`) and trying to reverse-engineer scope/specificity back out in TypeScript. Here we compute directly over the **semantic Paperclip AST + `ScopedOverride` graph** so both per-property stacks and per-source groupings carry exact semantic origins natively across HTML, SwiftUI, Compose, and custom engines.
2. **Preserve inactive trigger/media rules instead of dropping them (`media: { conditionText, active: false }`):**  
   `legacy-paperclip` auto-derived `screen_width` from the enclosing `@frame` annotation, evaluated `@media` match status, and kept non-matching rules in the output with `active: false` while ensuring only active rules shadowed lower rules. Our `PropertyStack.inactive` + artboard-derived `EnvironmentContext` generalizes this to all variants, triggers, modes, pseudo-states, and `select(...)` platform branches.
3. **Full 38-property CSS inheritance table + `--*` custom property cascade + explicit `inherit` bridging:**  
   `legacy-paperclip` tracked all 38 standard CSS inheritable properties plus `--*` custom properties, AND handled explicit `prop: inherit` on non-inheritable properties (so `border-radius: inherit` bridges the ancestor's value instead of shadowing it!). Our `TargetStyleModel` adopts the full 38-property HTML list + `--*` + explicit `inherit`/`initial`/`unset` keyword semantics, while giving SwiftUI (`.foregroundStyle`/`.font`/`.tint`), Compose (`LocalContentColor`/`LocalTextStyle`), and custom engines their own native inheritance lists.
4. **Pseudo-element isolation:**  
   `legacy-paperclip` explicitly prevented rules with different `pseudo_element_name`s (`None` vs `Some("before")` vs `Some("placeholder")`) from overriding one another. Our `PropertyStack` partitions strictly by pseudo-element bucket.
5. **`!important` precedence inversion on HTML/CSS:**  
   In `legacy-paperclip`, `other.important() && !self.important()` inverted normal cascade shadowing. Supporting an optional `important: bool` flag in the `paperclip-html` layer comparator guarantees truthfulness when imported or `style global` CSS uses `!important`.
6. **Inherited source deduplication:**  
   `legacy-paperclip` explicitly tested skipping duplicate inherited rules when nested ancestors share the same style source (`inspect-test.ts`). Our ancestor walk deduplicates by `(source_file, style_id, instance_virt_id)` so repeated wrappers never spam the provenance stack.
7. **Direct AST `sourceId` write routing on every layer:**  
   In `legacy-paperclip`'s `EditManager`, editing a computed property carried the winning declaration's `sourceId` to mutate that exact declaration in place (or targeted the virtual node when creating a new one). Every `PropertyLayer.origin` in our design carries its exact `(file, ast_id, override_path)` handle for surgical edits and non-destructive per-layer resets.

---

## 2. The Anti-Sledgehammer Principle (What We Deliberately Cut)

Before defining what we build, here is what we explicitly **refuse** to build:

1. **No CSS/SwiftUI/Compose layout engine in Rust or TS.** Static inspection never tries to compute box geometry (`192px` from `50%`). Live runtimes report geometry; static inspection reports authored expressions, cascade/override provenance, and environment-aware platform baselines.
2. **No separate provenance engine per platform.** HTML, SwiftUI, Jetpack Compose, Brushwork, GPU Skins, and Custom engines all flow through the exact same `PropertyStack` and `ScopedOverride` evaluator in `paperclip` core — platforms only contribute thin, declarative metadata.
3. **No whole-document provenance computation on every frame.** Deep provenance (`PropertyStack`) is computed **strictly on-demand** for the selected node(s) on selection change or AST revision bump. The 60fps hot path (`patchVars`, drag scrubs, timeline playback) touches only lightweight `ComputedNodeState` deltas.
4. **No breaking wire rewrite.** Existing `InspectedNode.styles` (winning `EvaluatedValue` map) and `ComputedNodeState` stay backward-compatible while additive fields carry the full stack and fidelity metadata.
5. **No parallel modifier-AST graph for SwiftUI/Compose in v1.** Ordered modifier stacking (`.padding().background()` wrapping an inner `.background()`) is modeled via a single `layerMode: 'replace' | 'wrap'` hint on `PropertyLayer` rather than duplicating the entire property system.

---

## 3. The 4 Minimal Primitives

```mermaid
flowchart LR
  subgraph Static["Channel A — On-Demand Static Provenance (Rust)"]
    SM["Primitive 3: TargetStyleModel\n(HTML · SwiftUI · Compose · Engines)"]
    OV["Primitive 2: ScopedOverride\n(N-Hop Call-Site Chain)"]
    PS["Primitive 1: PropertyStack\n(Append-Only Layers + Inactive)"]
    SM --> PS
    OV --> PS
  end

  subgraph Live["Channel B — Live Runtime Snapshot (60fps Fenced)"]
    RT["StageHost ComputedNodeState\n(DOM · Simulator · Emulator · GPU · Custom)"]
  end

  PS --> JOIN["Primitive 4: reconcileProperty()\n(Pure TS Join in @dotwork/studio)"]
  RT --> JOIN
  ANIM["Active Animation / Blend State"] --> JOIN
  JOIN --> UI["Inspector Controls · Provenance Popover · Surgical Reset"]
```

---

### Primitive 1: `PropertyStack` (Append-Only Assignment Log in `paperclip::eval` & `paperclip::inspect`)

Today, `eval.rs` and `inspect.rs` write `styles.insert(name, EvaluatedValue)` — destroying every shadowed declaration and ignoring inactive branches.

Instead, during the **exact same single traversal**, `paperclip::inspect` appends to an ordered `PropertyStack` per property:

```rust
pub struct PropertyStack {
    /// Ordered lowest-precedence → highest-precedence active assignments.
    /// The last `Active` (non-`Inactive`) layer is the static winner.
    pub layers: Vec<PropertyLayer>,
    /// Dormant assignments on this node or its override chain (inactive variants,
    /// modes, pseudo-states, or `select(...)` branches for other targets).
    pub inactive: Vec<InactiveAssignment>,
    /// Optional shorthand ↔ longhand decomposition summary when sub-channels diverge.
    pub partial_channels: BTreeMap<String, usize>, // channel_name -> winning layer index
}

pub struct PropertyLayer {
    pub value: Value,                 // Resolved value under active tokens/modes/bindings
    pub raw_expr: Option<String>,     // Authored expression ("50%", "t.accent", "tint(t.accent, 0.12)")
    pub token_ref: Option<String>,    // Preserved token reference (plus active mode that resolved it)
    pub token_mode: Option<String>,   // e.g. "t.dark" when resolved via token variant
    pub prop_ref: Option<String>,     // Bound component prop path if any
    pub origin: LayerOrigin,          // Exact navigable source + write target
    pub status: LayerStatus,          // Active | Shadowed { by } | PartiallyShadowed { by_channels }
    pub channel: Option<String>,      // Longhand sub-channel if set via a sub-property
    pub layer_mode: LayerMode,        // Replace (default) | Wrap (SwiftUI/Compose stacked modifier)
    pub important: bool,              // HTML/CSS `!important` precedence inversion (false on native/GPU)
    pub caused_by: Option<OriginCause>, // e.g. "variant `danger` enabled by Page › override hero.btn"
    pub fidelity: ValueFidelity,      // Authored | Baseline
}
```

**Why this single structure handles every hidden/shadowed case cleanly:**
- **Shadowed layers & `!important`:** Every layer pushed before the final winner is automatically marked `Shadowed { by: winner_idx }` (respecting `!important` precedence inversion on HTML/CSS) — zero extra pass needed.
- **Explicit `inherit` / `initial` / `unset` keywords:** If a layer declares `inherit` (even on a non-inheritable property like `border-radius`), it bridges the nearest ancestor's layer through instead of shadowing it; `initial`/`unset` explicitly resets to platform baseline or inherited value.
- **Pseudo-element isolation:** Stacks are partitioned strictly by pseudo-element bucket (`main` vs. `::before` vs. `::after` vs. `::placeholder`), so pseudo-element declarations never shadow main-element properties.
- **Shorthand ↔ longhand sandwiches:** Using the target's declarative `ShorthandMap` (e.g. `padding` → `[padding-top, padding-right, padding-bottom, padding-left]`, `font` → `[font-family, font-size, font-weight, line-height, letter-spacing]`):
  - When a **shorthand** layer (`padding: 24px`) is appended, it updates *all* of its sub-channels (`top/right/bottom/left`), cleanly shadowing any earlier longhand (`padding-left: 8px`)!
  - When a **longhand** layer (`padding-left: 8px`) is appended after a shorthand (`padding: 16px`), it marks the shorthand layer `PartiallyShadowed { by_channels: ["padding-left"] }` while `top/right/bottom` keep pointing to the shorthand layer!
- **Inactive / dormant assignments:** When visiting a `StyleBlock`, `OverrideNode`, or `Expr::Select` that does *not* match the active variant/mode/target:
  - Instead of skipping it silently (`continue;`), record a lightweight `InactiveAssignment { condition, value, raw_expr, token_ref, origin }` in `stack.inactive`!
  - Covers inactive variants (`dark`, `mobile`, `solid + hover`), pseudo-parts (`::placeholder`, `:hover`), inactive overrides, AND other-platform `select(swiftui: ..., compose: ...)` branches in ~25 lines of code.
- **Surgical Reset & Hover-Reset Peek:** Because every `LayerOrigin` carries the exact `(file, ast_id, kind)` handle, resetting a layer sends a single targeted mutation to `paperclip::mutate` — and hovering Reset previews `layers[winner - 1]` (or the next active channel layer) immediately!

---

### Primitive 2: `ScopedOverride` & Causal Chain (Unified N-Hop Forwarding in `paperclip::overrides`)

Today, `eval.rs` and the target compilers forward multi-hop overrides using `strip_prefix_for_part`, while `inspect.rs:517` overwrites `overrides: el.overrides.clone()` (dropping outer overrides).

We promote **one shared forwarding primitive** in `paperclip::overrides` used identically by `eval.rs`, `inspect.rs`, and compilers:

```rust
pub struct ScopedOverride {
    pub node: OverrideNode,
    /// Lexical call site where this `override` was written (never lost during forwarding!).
    pub author_file: String,
    pub author_component: Option<String>,
    pub author_instance_virt_id: String,
    pub author_instance_source_id: String,
    /// Full path written by the author (e.g. ["hero", "card", "badge", "pill"]).
    pub original_path: Vec<String>,
    /// Unconsumed tail at the current component nesting depth (e.g. ["badge", "pill"]).
    pub remaining_path: Vec<String>,
    /// Nesting depth of the caller (outer call sites sort above inner call sites).
    pub caller_depth: usize,
    /// Snapshot of caller's active variants & prop bindings at the call site.
    pub caller_variants: BTreeSet<String>,
    pub caller_bindings: BTreeMap<String, PropBinding>,
}
```

**What this solves cleanly:**
1. **100% Renderer ↔ Inspector Parity:** Entering a component instance calls one shared `forward_scoped_overrides(&ctx.overrides, &cur_path, &el.overrides, caller_meta)` helper. Inner component overrides apply first; outer forwarded caller overrides apply on top in strictly outer-wins order (`MetricCard` → `DashboardHero` → `OverviewPage`).
2. **Exact Multi-Hop Override Path:** Every `LayerOrigin::Override` preserves `author_file`, `author_component`, `author_instance_virt_id`, `original_path`, and `override_id` — so Studio displays `OverviewPage › override hero.primary.status.pill` and "Go to Origin" jumps straight to that exact block.
3. **Variant-Flip & Prop-Forwarding Causality:**
   - When an override activates a variant (`override hero.btn { variant danger }`), `ScopeCtx` stores `variant_causes.insert("danger", OriginCause::Override { ... })`. Any `style variant danger` layer inside `Button` inherits `caused_by = Some(...)`.
   - When a component prop receives its value from an outer instance (`Page(size: "lg") → Toolbar(size) → Button(size)`), `PropBinding` carries its `hop_chain: Vec<PropHop>` so derived variants (`trigger { size == "lg" }`) and prop-bound styles report the full forwarding trail.
4. **Correct Evaluation Scope:** Expressions inside an outer override (like `override card.title { style { color: props.brand } }`) evaluate against `caller_bindings` and `caller_variants` (the file where the override was written), never accidentally resolving against the inner component's private scope!

---

### Primitive 3: `TargetStyleModel` (Target-Owned Defaults, Inheritance & Shorthands — Zero Leaks in `paperclip`)

To keep `paperclip` 100% target-agnostic (respecting `scripts/check-walls.mjs`), each target adapter (`paperclip-html`, `paperclip-native`, `dotwork-paperclip`, `engines/*/schema.json`) registers a small `TargetStyleModel` alongside its `TargetSchema`:

```rust
pub struct EnvironmentContext {
    pub appearance: Appearance,         // Light | Dark
    pub text_scale: TextScale,          // Default | XS..AX5 (Dynamic Type / Android fontScale)
    pub contrast: ContrastLevel,        // Standard | Increased
    pub reduced_motion: bool,
    pub reduced_transparency: bool,
    pub layout_direction: LayoutDir,    // Ltr | Rtl
    pub device_class: Option<String>,   // "iphone" | "ipad" | "macos" | "android-phone" | "web"
    pub viewport_size: Option<(f64, f64)>, // Auto-populated from enclosing `@frame(width, height)` or preview viewport
    pub theme_seed: Option<String>,     // Optional Material 3 dynamic seed / accent tint
}

pub trait TargetStyleModel: Send + Sync {
    /// Properties that propagate down from ancestors (and the human label for the channel:
    /// "CSS Cascade", "SwiftUI Environment", "CompositionLocal", "Scene Look").
    fn inheritable_properties(&self) -> (&'static str, &'static [&'static str]);

    /// Shorthand -> ordered longhand sub-channels for partial-override tracking.
    fn shorthand_map(&self) -> &'static [(&'static str, &'static [&'static str])];

    /// Pure, offline baseline defaults for `(tag, element_args, env)` (e.g. iOS 17pt SF Pro Body,
    /// Material 3 40dp Button, HTML `<button>` UA chrome, or engine `schema.json` defaults).
    fn resolve_baseline_defaults(
        &self,
        tag: &str,
        args: &BTreeMap<String, Value>,
        env: &EnvironmentContext,
    ) -> Vec<BaselineProp>;

    /// Non-meaningful default values that a live runtime may report for unauthored nodes
    /// (e.g. HTML `background-color: rgba(0,0,0,0)` on `<div>`) so Studio never treats them as authored.
    fn is_noop_runtime_default(&self, tag: &str, prop: &str, value: &str) -> bool { false }

    /// Optional pure layout no-op hints (e.g. `gap` when `display == "block"`).
    fn check_ineffective(
        &self,
        prop: &str,
        node_props: &BTreeMap<String, Value>,
        parent_props: &BTreeMap<String, Value>,
    ) -> Option<IneffectiveHint> { None }
}
```

**How each platform plugs in cleanly (zero core changes):**

| Target | Inheritable Channel | Baseline Defaults (`resolve_baseline_defaults`) | Live Upgrade Path |
|---|---|---|---|
| **`paperclip-html`** | `"CSS Cascade"` (all 38 standard CSS inheritable props from `legacy-paperclip` + `--*` custom properties + explicit `inherit` bridging) | Compact HTML UA table (`<button>`, `<h1>`–`<h6>`, `<a>`, `<input>`, `<p>`, `<ul>`, `<div>`) + `is_noop_runtime_default` filter | `html-host` `getComputedStyle` (`fidelity: 'live-dom'`) |
| **`paperclip-native` (`swiftui`)** | `"SwiftUI Environment"` (`color`/`.foregroundStyle`, `tint`, `font-*`/`text-style`, `text-align`, `line-limit`, `control-size`) | Compact Apple HIG table: Dynamic Type curves (`Body 17pt` iOS / `13pt` macOS × `text_scale`), semantic colors (`.primary`/`.secondary`/`.tint` × `appearance` × `contrast`), `VStack`/`HStack` spacing, `Button` styles, `TextField` | Attached iOS Simulator / macOS SwiftUI preview bridge (`fidelity: 'live-simulator'`) |
| **`paperclip-native` (`compose`)** | `"CompositionLocal"` (`color`/`LocalContentColor`, `font-*`/`LocalTextStyle`, `layout-direction`) | Compact Material 3 table: M3 typography (`bodyLarge 16sp`, `labelLarge 14sp` × `text_scale`), M3 light/dark `colorScheme` roles, `Button` (`40dp`, pill, `24dp/8dp` padding), `Card`, `Surface`, `Column`/`Row` | Attached Android Emulator / device bridge (`fidelity: 'live-device'`) |
| **`dotwork-paperclip` & `engines/*`** | Declared in `schema.json` (e.g., Brushwork `look`/`palette`) | Reads directly from `schema.json` / `PropDecl` defaults / Brushwork `STYLES` | `defineWebEngine` `getComputedProperties` / `DotworkPlayer` (`fidelity: 'live-gpu'`) |

**Ancestor inheritance during `inspect.rs` traversal:**
As `search_element` walks down to the target `virt_id`, `ScopeCtx` maintains a compact `inherited_env: BTreeMap<String, Vec<PropertyLayer>>` for `style_model.inheritable_properties()` (plus any `--*` custom properties, and on-demand ancestor lookup if the target node explicitly declares `prop: inherit` on a non-inheritable property). Identical inherited sources are deduplicated by `(source_file, style_id, instance_virt_id)` so nested wrappers never repeat the same rule. Whenever an ancestor element or enclosing `slot` sets an inheritable property, it pushes `LayerOrigin::AncestorInherited { virt_id, tag, channel }` (or `SlotAmbient`). When we reach the target node, `PlatformBaseline` is pushed first, then `inherited_env`, then mixins/component/variants/overrides!

---

### Primitive 4: `reconcileProperty()` — Pure Live-Runtime Join in `@dotwork/studio`

`ComputedNodeState` in `libs/stage-protocol/src/engine.ts` gets two tiny additive fields:
- `fidelity?: 'live-dom' | 'live-simulator' | 'live-device' | 'live-gpu' | 'baseline'`
- `revision?: number` (alongside existing `selectionRev`)

Then one pure, zero-DOM function in `libs/studio/src/domains/stage/propResolution.ts` joins **Channel A** (`PropertyStack` from Rust) + **Channel B** (`ComputedNodeState` from the active `StageHost`) + **Animation State**:

1. **Fencing:** Ignore `ComputedNodeState` unless `nodeId`, `selectionRev`, and `revision` match (or gracefully degrade to Channel A `'baseline'` if no live snapshot is available, e.g., Safe Mode or unmounted `when`/`match` branch).
2. **Active animation / blend:** If the property is currently driven by a running timeline/blend/spring, push a top `RuntimeAnimated` layer (preserving the static resting winner right below it!).
3. **Live value reconciliation:**
   - If the static stack has an **authored winner** (`A`) and live runtime reports a meaningfully different value (`L`):
     - If a sibling constraining property explains it (e.g., `width: 600px` authored, `max-width: 320px` present, live `320px`) → keep `A` as authored winner and attach `clamped: { rendered: L, byProp: 'max-width' }`.
     - Otherwise (external host CSS or SwiftUI root modifier won!) → push a top `RuntimeHostOverride { value: L }` layer above `A` so the inspector never lies!
   - If the static stack has **only Baseline / Inherited layers** and live runtime reports `L` (not filtered by `is_noop_runtime_default`) → upgrade the displayed resolved value to `L` with `fidelity: live.fidelity`.
4. **Ineffective / No-Op check:** Attach any `IneffectiveHint` from `TargetStyleModel` (e.g., `gap` on `display: block`) without hiding the authored value.
5. **Multi-Select Monoid:** Existing `aggregateProps()` reduces `N` reconciled `PropertyStack`s identically for single-select (`N = 1`) and multi-select (`N > 1`), deduplicating `EditRoute`s so shared AST nodes never double-mutate.

---

## 4. Traceability Matrix (Homework Scenarios & Invariants → Primitives)

| Homework Item | Handled By | Notes / Honest Deferrals |
|---|---|---|
| **Flow 1 / Scenario 1:** 3-hop nested overrides, diamond collisions, shadowed layers | **Primitive 1 (`PropertyStack`) + Primitive 2 (`ScopedOverride`)** | Outer-wins order matches `eval.rs` and all compilers identically. |
| **Flow 2 & 3:** iPhone SwiftUI & Android M3 defaults (offline Baseline → Live Simulator/Emulator) | **Primitive 3 (`TargetStyleModel` in `paperclip-native`) + Primitive 4 (`fidelity`)** | Offline baseline covers core HIG/M3 components & Dynamic Type / Dark Mode; live simulator bridge upgrades in Slice 4. |
| **Flow 4:** Hidden/inactive variant, mode, pseudo, and `select(...)` assignments | **Primitive 1 (`PropertyStack.inactive`)** | Captured in the same single AST walk; zero extra traversal. |
| **Flow 5 / Scenario 5:** Shorthand ↔ longhand partial overwrites & sandwiches | **Primitive 1 (`partial_channels`) + Primitive 3 (`shorthand_map`)** | Declarative sub-channel map handles `padding`, `margin`, `border`, `border-radius`, `font`, `background`. |
| **Flow 6:** Ineffective no-ops (`gap` on `block`) & clamped values (`max-width`) | **Primitive 3 (`check_ineffective`) + Primitive 4 (clamped check)** | v1 covers the top ~12 high-signal layout no-ops & min/max clamps; full CSS layout solver explicitly out of scope. |
| **Flow 7:** Active timeline/blend overriding static resting styles | **Primitive 4 (`RuntimeAnimated` top layer)** | Resting base layer stays visible & editable directly below. |
| **Flow 8:** Mixed-media `<Mount>` boundary (HTML + WebGL2 + Brushwork) | **Primitive 3 (per-target `TargetStyleModel`) + existing mount scope** | Outer host node and inner mounted scope each inspect with their own `TargetStyleModel`. |
| **Flow 9:** External host-app CSS / SwiftUI `.tint()` winning at runtime | **Primitive 4 (`RuntimeHostOverride` top layer)** | Detected automatically whenever live runtime differs from static winner without active animation/clamp. |
| **Scenario 2 & 4:** Variant flip inside override & prop-forwarding chains | **Primitive 2 (`variant_causes` + `PropBinding.hop_chain`)** | Populates `PropertyLayer.caused_by`. |
| **Scenario 3:** Subtree `mode: t.dark` token remapping | **Existing `apply_element_mode_variants` + `PropertyLayer.token_mode`** | Records which enclosing `mode:` selected the winning `token variant`. |
| **Scenario 6:** Non-inherited UA zeroes (`rgba(0,0,0,0)` on `<div>`) | **Primitive 3 (`is_noop_runtime_default`)** | Prevents fake fills/borders from polluting unstyled elements. |
| **Scenario 7 & 14:** Unmounted `when`/`match` nodes & Pure `.pc` Safe Mode | **Primitive 1 + Primitive 3 (offline static path)** | Degrades cleanly to static provenance + `'baseline'` with zero crash. |
| **Scenario 8:** SwiftUI / Compose stacked wrapper modifiers | **Primitive 1 (`layer_mode: 'wrap'`)** | Flagged on stacked backgrounds/paddings in v1; full arbitrary modifier-order editor deferred to v2. |
| **Scenario 9 & 10:** Cycles, mixin diamonds, repeated virtual instances | **Existing `CycleStack` + `visited_mixins` + `virt_id` keying** | Strictly bounded, deterministic, zero cross-instance bleed. |
| **Scenario 11 & 12:** Async Simulator races & 60fps drag/scrub budget | **Channel A/B split + `(nodeId, revision, selectionRev)` fence** | Deep provenance never runs per-frame; stale async snapshots dropped. |
| **Scenario 15:** Explicit `inherit`/`initial`/`unset` & `--*` custom property cascade | **Primitive 1 (`inherit` bridging) + Primitive 3 (`--*` & 38-prop HTML table)** | Directly preserves `legacy-paperclip`'s `can_inherit_from_style_rule` & `--*` resolution semantics. |
| **Scenario 16 & 17:** Pseudo-element isolation, `!important`, ancestor dedup & `@frame` viewport matching | **Primitive 1 (pseudo buckets + `important`) + Primitive 3 (`viewport_size` + dedup)** | Directly preserves `legacy-paperclip`'s tested edge cases without CSS selector reverse-engineering. |
| **Invariants 1–10:** Visual truth, parity, non-destructive reset, native units, zero core leaks | **All 4 primitives + `scripts/check-walls.mjs`** | Enforced by crate walls and unit/parity tests. |

---

## 5. Clean 4-Slice Incremental Rollout Path

Every slice is self-contained, small, backward-compatible, and keeps `pnpm check:all` green:

### Slice 1 — Core Engine: `ScopedOverride` Forwarding + `PropertyStack` (`libs/rust/paperclip`)
- Unify N-hop `ScopedOverride` forwarding in `overrides.rs` and wire it into both `eval.rs` and `inspect.rs` (immediately fixing the `inspect.rs:517` multi-hop override drop!).
- Add `PropertyStack`, `PropertyLayer`, `InactiveAssignment`, `OriginCause`, and shorthand/longhand tracking to `paperclip::inspect` (keeping `InspectedNode.styles` backward-compatible alongside additive `property_stacks`).
- Add comprehensive Rust unit tests covering 3-hop overrides, diamond overrides, variant-flip causality, prop-forwarding chains, inactive variants/`select(...)`, and shorthand↔longhand sandwiches.

### Slice 2 — Platform Baselines & Inheritance: `TargetStyleModel` (`paperclip-html`, `paperclip-native`, `dotwork-paperclip`)
- Add `TargetStyleModel` & `EnvironmentContext` to `paperclip` and wire ancestor `inherited_env` + `SlotAmbient` propagation into `inspect.rs`.
- Implement compact, data-driven `TargetStyleModel`s for:
  - `paperclip-html` (HTML UA defaults, CSS cascade list, shorthand map, UA no-op filter, top layout no-op hints)
  - `paperclip-native` (`swiftui`: iOS/macOS HIG Dynamic Type + semantic colors + SwiftUI Environment; `compose`: Material 3 defaults + `CompositionLocal`)
  - `dotwork-paperclip` & custom `schema.json` engines (schema/preset defaults)
- Pass `EnvironmentContext` (appearance, textScale, contrast, deviceClass) through `dotwork-server` inspect endpoints.

### Slice 3 — Live Runtime Reconciliation (`libs/stage-protocol`, `libs/html-host`, `libs/studio`)
- Add `fidelity` & `revision` fencing to `ComputedNodeState` and expand `html-host/src/patcher.ts` computed property extraction cleanly.
- Upgrade `libs/studio/src/domains/stage/propResolution.ts` with `reconcileProperty()` joining `PropertyStack` + `ComputedNodeState` + animation state (including clamped detection, `RuntimeHostOverride` detection, and per-layer surgical `ResetTarget`).
- Add pure TS unit tests in `libs/studio/test/propResolution.test.ts` verifying every reconciliation & multi-select case.

### Slice 4 — Designer UI Wiring & Native Live Bridges (`libs/ui`, `libs/studio`, native preview runners)
- Wire the right-pane inspector rows, color-coded provenance labels, Provenance Popover (full struck-through override path + `+N states` dormant pills + 1-click Go-to-Origin + hover-Reset peek), and Environment preview toggles (`Light/Dark`, `Dynamic Type`) directly onto `reconcileProperty()`.
- Hook live iOS Simulator / macOS SwiftUI and Android Compose preview bridges into `ComputedNodeState` (`fidelity: 'live-simulator' | 'live-device'`) when attached.
