# Design Homework — Variant-Only Structural Conditionals (`when` / `match`)

> **Status:** **Parked / Rejected (Zero Structural Conditionals in `.pc`)**  
> **Decision Summary:** After pressure-testing against real app wiring (`EmptyState`/`LoadingSkeleton`/`ProjectGrid` prop & slot tunneling), Web SSR hydration tradeoffs, and 25 years of view/controller precedents (**Terence Parr's StringTemplate**, **Android Data Binding → ViewBinding**, **Apple Storyboard Size-Class `Installed`**, **Qt QML**, **WinUI `AdaptiveTrigger`**, **Slint**, and **Plasmic**), we decided **not** to add `when`/`match` (or `each`) to Paperclip.  
> **Settled 3-Bucket Rule:** *If it changes **how** it looks (tokens, responsive reflow, `display: none` for minor chrome, transitions, blends), it lives in `.pc`; if it changes **what** mounts (screen states, lists, data/event wiring, divergent device shells), it lives in host code (`.tsx` / `.swift` / `.kt` / `.machine`) filling named `slot`s and interchangeable `implements` shells.*  
> **What Actually Earns Its Weight (Zero DSL Changes):** Closing `paperclip-native` (`swift.rs` / `compose.rs`) lowering parity for existing `.pc` syntax — element-level `style variant ... { display: none }`, variant-driven `flexDirection` (`AnyLayout` / `Row`↔`Column`), and multi-named `slot` + `insert` (`T65` Tracks 2–3).  
> **Revisit Trigger:** Only revisit if a Studio-first / `.pc`+`.machine` (`T58`) workflow with no hand-written host container repeatedly hits cases that `slot` + `implements` shells + `style variant` cannot cleanly express.  
> **Companion Context:** [paperclip-dsl-to-studio-map.md](./paperclip-dsl-to-studio-map.md) (Section 13), [outstanding-tickets.md](./outstanding-tickets.md) (`T65`), [paperclip-llms.txt](./paperclip-llms.txt)

---

## 1. Problem, T65 Boundary Alignment & Non-Goals

### The Real User Job
Designers and engineers authoring responsive screens and stateful UI shells in Paperclip hit a hard ceiling when two visual states need **genuinely different component trees**, not just CSS property tweaks:

1. **Responsive shell swaps:** `MobileTabBar` on compact viewports (`viewport.width < 640px`) vs. `DesktopSidebar` on wide viewports.
2. **Exclusive screen/panel visual states:** `EmptyState` vs. `LoadingSkeleton` vs. `ProjectGrid` driven by `variant view = empty | loading | ready`.
3. **Optional visual chrome & reduced-motion fallbacks:** Rendering an optional subtitle/badge only when `variant hasSubtitle trigger { subtitle }` is active, or swapping a heavy GPU/3D `<HeroShader>` (`dotwork/skin`, `custom/*`) for a `<StaticHeroPoster>` under `reducedMotion` or `compact`.

Today, authors have only two bad workarounds:
- **CSS `display: none` toggling:** Still mounts inactive subtrees in React/DOM (spawning duplicate WebGL/WebGPU/Lottie GPU surfaces, running effects, leaking duplicate IDs/landmarks), and **does not translate cleanly to SwiftUI or Jetpack Compose** (where hiding views with `.opacity(0)` still measures layout or keeps heavyweight views alive).
- **Lifting every structural swap out to host `.tsx` / `.swift` / `.kt` code via fragmented slots:** Breaks Studio's ability to preview and visually edit complete responsive screens (`Phone 390px` beside `Desktop 1440px`) and fractures visual states across `.pc` and host code.

### Reconciling with `T65` ("Zero Conditional Rendering in `.pc`")
`T65` established a vital boundary: *application logic (`if`/`else` expressions, filtering, permissions, data comparisons, routing, state machines) must live in host code, keeping `.pc` 100% statically inspectable, visually editable in Studio, and 3-way mergeable.*

**Variant-only `when` / `match` preserves every single `T65` invariant while closing the structural-swap gap:**
- **Zero business logic:** `when` / `match` cannot parse comparisons (`count > 0`), boolean negation/operators (`!a && b`), function calls, or prop expressions. The host app (or `.machine` / `script(...)`) still decides *which* variant (`view="loading"`) is active.
- **Finite & statically enumerable:** Every branch corresponds to a declared `variant` or built-in environment trigger, so Studio's Layer Tree, `paperclip::matrix` (`dotwork test`), `overrides.rs`, and `graft` 3-way merge know every branch statically.
- **No cross-platform sprawl:** Cross-platform divergence (iOS vs. Android vs. Web) remains solved by `implements api.<Name>Props` + per-target `.pc` files — never by `when platform == "ios"`.

### Explicit Non-Goals (v1)
- **No arbitrary expressions in conditions:** No `when items.length == 0`, no `when user.role == "admin"`, no `when a != b`.
- **No `else if` chains or `!` negation operators:** Multi-way exclusive states belong in `match <group>`; binary inversion belongs in `when x { ... } else { ... }` or a named exclusive variant (`variant layout = compact | wide`).
- **No platform branching (`when ios`, `when web`):** Handled by `implements` + target files and `select(...)` for leaf values.
- **No collection iteration (`each`):** Separate exploration tracked in `T65` Track 1.
- **No dynamic `when`/`match` inside non-UI shader/book targets** (`dotwork/skin`, `dotwork/brushwork` already model scenes/variants natively).
- **No `insert <slot>` directly inside `when`/`match`** in v1 (place `when`/`match` *inside* `insert <slot> { ... }` instead; see Section 7).

---

## 2. Required User Affordances

1. **Author boolean & compound structural branches (`when`):** Swap or conditionally mount one or more child nodes on a boolean variant, exclusive variant state, imported document variant (`t.mobile`), DNF combo (`when a + b, c`), or structural-eligible built-in trigger, with an optional `else { ... }`.
2. **Author exhaustive exclusive-group switches (`match`):** Branch cleanly across every state of a `variant group = a | b | c`, with compile-time exhaustiveness checking so adding a fourth state (`error`) immediately flags every `match` that needs updating.
3. **True unmounting on Web, SwiftUI, and Jetpack Compose:** Inactive branches do not mount DOM nodes, SwiftUI views, Compose nodes, or mounted GPU/WebGL/Metal custom engines.
4. **Zero-click-friction Studio Layer Tree & Canvas preview:** Every branch appears statically in the Layers tree (active branch highlighted, inactive branches dimmed but expandable). Clicking any inactive branch — or any layer inside it — switches Studio's ephemeral preview state to activate that variant (or responsive preview) with zero AST mutation.
5. **Visual wrap/unwrap & branch editing with full undo:** Wrap selected canvas element(s) in `when` or `match`, switch/edit conditions, add/remove `else` or `match` arms, drag/insert/delete layers inside any branch, and undo/redo every step cleanly.
6. **Safe cross-file refactoring & concurrent editing:** Renaming/deleting a variant updates all `when` / `match` references via `graph_mutate`; simultaneous Designer edits to one branch and AI edits to another branch merge cleanly with zero conflicts.
7. **Complete IDE & Agent feedback:** LSP autocomplete for valid variants/groups/uncovered arms, go-to-definition, rename, exhaustiveness diagnostics with 1-click quick-fixes, and zero-config visual matrix coverage (`dotwork test`).

---

## 3. End-to-End User Flows

### Flow 1 — Responsive Navigation Shell (`when` + Synced Breakpoint Artboards)
1. Designer declares `public variant mobile trigger { viewport.width < 640px }` (in `tokens.pc` or component).
2. Inside `AppShell`, designer writes (or wraps via Studio):
   ```pc
   render div shell {
     when mobile {
       MobileTabBar
     } else {
       DesktopSidebar
     }
     main content {
       slot children
     }
   }
   ```
3. On Studio's infinite canvas with synced `390px` Phone and `1440px` Desktop artboards side-by-side, Phone mounts `MobileTabBar` and Desktop mounts `DesktopSidebar` simultaneously.
4. Compiling to React, SwiftUI, and Compose yields true conditional rendering on all three targets.

### Flow 2 — Exclusive Screen States (`match` + Exhaustiveness Refactor)
1. Component declares `variant view = empty | loading | ready` and renders `match view { empty => { EmptyState } loading => { LoadingSkeleton } ready => { ProjectGrid } }`.
2. In Studio's Layers tree, designer expands `Match · view` and clicks the `loading` arm → canvas immediately previews `view = loading` so the designer can tweak `LoadingSkeleton` spacing visually.
3. Later, an engineer adds `| error` to `variant view = empty | loading | ready | error`.
4. Immediately, `paperclip` typecheck + LSP report `pc.non_exhaustive_match` (*"Missing arm `error` in `match view`"*), offering a 1-click LSP quick-fix to insert the `error => { ... }` arm.

### Flow 3 — Optional Prop Narrowing (`when` + Typechecker Narrowing)
1. Component declares `prop subtitle?: string` and `variant hasSubtitle trigger { subtitle }`.
2. Inside `when hasSubtitle { p { text subtitle } }`, Paperclip's existing `typecheck.rs` variant-trigger narrowing proves `subtitle` is non-null — zero null-safety errors and clean unmounting of the `<p>` element when `subtitle` is omitted (no empty `<p></p>` tag in DOM/SwiftUI/Compose).

### Flow 4 — Concurrent Designer + AI Edit Across Branches (3-Way Merge)
1. Designer polishes padding inside `ready => { ProjectGrid }` in Studio while an AI worker builds out `empty => { EmptyState }` on the same component.
2. `paperclip::graft::merge` aligns `match:view` and merges each arm independently by state key (`arm:empty`, `arm:ready`) → **0 merge conflicts**, preserving Designer IDs and comment pins.

### Flow 5 — Heavy GPU Engine Fallback on Reduced Motion / Compact
1. Component mounts a `dotwork/skin` or `custom/shader` surface inside `when reducedMotion { img poster(src: heroPoster) } else { fx.HeroCanvas }`.
2. When a user enables Reduced Motion (or switches to mobile), `fx.HeroCanvas` unmounts cleanly — freeing its WebGL2/WebGPU context / Metal `MTKView` and stopping its 60fps render loop.

---

## 4. Grammar, AST & First-Class DSL vs. `<Switch>` Evaluation

### 4.1 Exact Grammar Proposal

Two contextual child keywords (`when` and `match`) added to `RESERVED_CHILD_KEYWORDS` alongside `text`, `style`, `slot`, `insert`, `override`, `omit` (only recognized in child-statement position inside `{ ... }`; zero breakage to existing identifiers, props, element names, or backtick-escaped tags):

```ebnf
WhenNode   := "when" VariantCombos "{" ChildNode* "}" [ "else" "{" ChildNode* "}" ]
VariantCombos := VariantAndGroup ( "," VariantAndGroup )*
VariantAndGroup := RefPath ( "+" RefPath )*

MatchNode  := "match" RefPath "{" MatchArm+ "}"
MatchArm   := Ident ( "|" Ident )* "=>" MatchBody
MatchBody  := "{" ChildNode* "}" | SingleChildShorthand
```

**Canonical examples:**

```pc
// Boolean / DNF combo conditional with optional else
when mobile {
  MobileTabBar
} else {
  DesktopSidebar
}

// DNF combo (exact same + / , grammar as `style variant`)
when compact + dark, t.highContrast {
  CompactHighContrastBanner
}

// Exclusive group match (supports single-child shorthand OR braced multi-child block;
// `pc-fmt` normalizes to one canonical style)
match view {
  empty   => EmptyState
  loading => LoadingSkeleton
  ready   => {
    Toolbar
    ProjectGrid
  }
}

// Grouping multiple exclusive states into one arm (same `|` syntax as `variant` decls)
match status {
  idle | loading => SpinnerCard
  ready          => ResultCard
  error          => ErrorBanner
}
```

**Why DNF (`+` AND, `,` OR) and no `!` / `&&` / `||`:**
- Identical mental model and parser routine to `style variant a + b, c` and `token variant a + b`.
- Guarantees conditions remain monotonic, visually representable as state chips in Studio's State Bar, and strictly incapable of expressing arbitrary boolean logic trees.

**Exhaustiveness rules on `match <group>`:**
- Target `<group>` MUST resolve to a declared `VariantKind::Exclusive` on the enclosing component (using a boolean variant produces `pc.match_requires_exclusive_variant` with a 1-click quick-fix to convert to `when`).
- Every state declared in `variant <group> = s1 | s2 | ...` MUST appear in **exactly one** arm:
  - Missing state(s) → compile error `pc.non_exhaustive_match` (lists exact missing states + quick-fix).
  - Unknown state → compile error `pc.unknown_match_state`.
  - Repeated state across arms → compile error `pc.duplicate_match_arm`.
- **No `_ =>` wildcard in v1 (recommended — open checkpoint question):** Disallowing `_` guarantees that adding a new state to `variant view` is always a loud compiler error everywhere the UI branches structurally, and ensures every arm has an explicit, finite state label in Studio's Layer Tree. Grouping (`idle | loading => ...`) already solves sharing a branch across multiple states cleanly without hiding future states.

### 4.2 Structural Trigger Eligibility Matrix (Critical Guardrail)

Not every Paperclip `variant` or portable trigger makes sense for *structural mounting/unmounting*:

| Category | Examples | Allowed in `when` / `match`? | Reason |
|---|---|---|---|
| **Component boolean variant** (manual or prop-triggered) | `variant open`, `variant hasBorder trigger { border }`, `variant isFlex trigger { layout.display == "flex" }` | **Yes** | Deterministic state/prop boolean on all targets; enables sound type narrowing. |
| **Component exclusive variant group / state** | `match view { ... }`, `when ready { ... }` | **Yes** | Finite enum; exhaustive in `match`, discrete boolean check in `when`. |
| **Document-level `public variant`** | `t.dark`, `t.compact`, `t.mobile` (explicit mode or universal query) | **Yes** | Theme/density/breakpoint mode available across all targets & Studio. |
| **Environment & semantic portable triggers** | `dark`, `light`, `compact`, `expanded`, `highContrast`, `reducedMotion`, `reducedTransparency`, `rtl`, `open`, `disabled`, `checked` | **Yes** | Stable environment/accessibility/semantic state across Web, SwiftUI, Compose. |
| **Universal queries** (via named `variant` `trigger { ... }`) | `viewport.width < 640px`, `container.width < 360px`, `system.colorScheme == "dark"`, `input.pointer == "coarse"` | **Yes** *(with SSR lint note on Web)* | Target-agnostic responsive & system queries already lowered on Web/SwiftUI/Compose. |
| **Transient pointer/focus pseudo-triggers** | `hover`, `press`, `active`, `focus`, `focusWithin`, raw CSS `":hover"`, `":nth-child(2n)"`, `":has(...)"` | **No (Error)** | Structural mount/unmount on `:hover`/`:focus` causes infinite layout-shift oscillation, destroys keyboard focus, and cannot lower cleanly without invasive JS listeners. Use `style variant hover` or an explicit `variant open` state. |
| **Lifecycle pose & blend-only variants** | `enter`, `exit`, variants driven only by `blend` stops | **No (Error)** | Continuous animation poses, not discrete structural trees. |
| **Raw expressions / comparisons** | `when count > 0`, `when items.length` | **Unparseable (Syntax Error)** | Grammar-enforced guardrail: business logic literally cannot be written. |

### 4.3 Honest Evaluation: First-Class DSL Nodes (`when`/`match`) vs. Built-in `<Switch>` Component

| Dimension | First-Class DSL (`ChildNode::When` & `ChildNode::Match`) | Built-in `<Switch>` / `<Case>` Pseudo-Element |
|---|---|---|
| **Grammar guardrail (zero app logic)** | **Enforced at parse time:** only `RefPath` DNF combos and exclusive group identifiers parse. Impossible to write `when count > 0`. | **Weak:** element args accept arbitrary `Expr`; must reject invalid expressions ad-hoc in typecheck. |
| **Tag collisions** | Zero collisions (`when`/`match` are contextual child keywords; no HTML/SVG/SwiftUI/Compose tag is named `when` or `match`). | **Direct collision:** Jetpack Compose (`paperclip-native/src/compose.rs`) **already defines a native Material 3 `Switch` toggle control**! `<Switch>` would collide immediately. |
| **Static typing, narrowing & exhaustiveness** | First-class AST fields (`variant_combos`, `group`, `arms`) plug cleanly into `typecheck.rs` narrowing, exhaustiveness checks, `renameVariant` refactors, and LSP completions. | Stringly-typed args (`Case(is: "empty")`) require magic-tag special-casing across `typecheck.rs`, `graph_mutate.rs`, `overrides.rs`, `expand.rs`, `lsp`, `css.rs`, `swift.rs`, `compose.rs`. |
| **Layout & Wrapper Semantics** | Transparent structural control node — never implies a DOM/View wrapper box, never accepts `style { ... }` or `args`. | Looks like an `ElementNode` — authors/agents try to attach `style { ... }`, `className`, or `override` to `<Switch>`, creating confusing diagnostics. |
| **AST Blast Radius (`ChildNode` match sites)** | **Cost:** `ChildNode::` is matched across ~55 Rust files (`paperclip`, `paperclip-html`, `paperclip-native`, `paperclip-lsp`, `dotwork-paperclip`, `dotwork-server`). Mitigated cleanly by adding shared `ChildNode::for_each_child` / `branch_lists` helpers and letting Rust's exhaustive `match` guarantee zero forgotten sites! | Looks like "0 new `ChildNode` variants," **but** in reality ~35 of those same sites still need `if el.tag == "Switch"` branches — *without* Rust compiler exhaustiveness checking to catch missed sites! |

**Verdict:** First-class `ChildNode::When` and `ChildNode::Match` win decisively. The compiler-enforced exhaustiveness across Rust's ~55 `ChildNode` match sites is a **feature, not a bug** — it guarantees `graft`, `mutate`, `overrides`, `expand`, `lint`, `html`, `swift`, `compose`, and `lsp` all handle conditionals truthfully, and avoids colliding with Compose's `Switch` component.

### 4.4 Proposed AST Representation (`libs/rust/paperclip/src/ast.rs`)

```rust
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MatchArm {
    pub id: String,
    /// One or more states from the matched exclusive variant group (e.g. `["empty"]` or `["idle", "loading"]`).
    pub states: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub children: Vec<ChildNode>,
    #[serde(default)]
    pub span: Span,
}

// Added to `pub enum ChildNode`:
When {
    id: String,
    /// Stable ID for the `then` branch container (targetable by `InsertChildElement` / `MoveNode`).
    then_id: String,
    /// Stable ID for the `else` branch container (present when `else` block exists or materializable).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    else_id: Option<String>,
    /// DNF combos: outer = OR (`,`), inner = AND (`+`). Supports local (`mobile`) and imported (`t.mobile`) refs.
    variant_combos: Vec<Vec<RefPath>>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    then_children: Vec<ChildNode>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    else_children: Vec<ChildNode>,
    #[serde(default)]
    span: Span,
},
Match {
    id: String,
    /// Exclusive variant group name (e.g. `view`).
    group: RefPath,
    arms: Vec<MatchArm>,
    #[serde(default)]
    span: Span,
},
```

*Why explicit `then_id`, `else_id`, and `MatchArm.id`?* Every branch is an addressable container for invertible `mutate.rs` ops (`InsertChildElement { parent_id: arm.id }`, `MoveNode { target_id: then_id }`) and stable Studio Layer Tree `virt_id`s (`make_virt_id(branch_id, stack)`).

---

## 5. Multi-Target Lowering Analysis

### 5.1 Web Lowering (`paperclip-html`)

#### A. Prop- & State-Driven `when` / `match` (Deterministic — Zero Hydration Risk)
Variants driven by component props, exclusive variant groups, derived prop triggers (`variant hasBorder trigger { border }`), or explicit document mode props lower to **pure, idiomatic React conditional JSX**:

```tsx
// when hasSubtitle { p { text subtitle } }
{_v_hasSubtitle ? <p className="Card_p_1">{props.subtitle}</p> : null}

// match view { empty => EmptyState; loading => LoadingSkeleton; ready => { Toolbar; ProjectGrid } }
{(() => {
  const _m = props.view ?? "empty";
  if (_m === "empty") return <EmptyState />;
  if (_m === "loading") return <LoadingSkeleton />;
  return (<><Toolbar /><ProjectGrid /></>);
})()}
```
- **Zero hidden DOM nodes, zero mounted GPU engines, zero SSR mismatch, zero React hooks emitted.**
- For `HtmlNode` (Studio live preview & `diff.rs`), `lower_html_css` evaluates the active variant set for the current artboard/preview and emits only the active branch's children (bracketed by lightweight conditional comment anchors or keyed provenance so `diff.rs` cleanly emits `RemoveMount` / `InsertMount` patches when toggling branches!).

#### B. Viewport, Container & System-Media Triggers on Web — Honest SSR Hydration Analysis
On the Web, `viewport.width < 640px`, `container.width < 360px`, `compact`, `dark`, and `reducedMotion` cannot be known by a Node/Edge SSR server during HTML generation. There are three possible strategies:

| Strategy | True Unmounting (GPU/DOM)? | SSR Hydration Error-Free? | First-Paint Mobile Flash (CLS)? | Verdict |
|---|---|---|---|---|
| **1. `useSyncExternalStore` + `matchMedia` / `ResizeObserver` hook** (`getServerSnapshot = () => false`) | **Yes** — inactive branch & GPU engines completely unmounted | **Yes** — server & initial hydration match deterministically (`false` / `else` branch), then client syncs | **Tradeoff:** Mobile SSR users see desktop (`else`) branch until JS hydrates unless caller passes an explicit override prop (`mobile={isMobileHint}`) | **Best default** — honors the core unmounting contract; caller prop override solves SSR cleanly when needed. |
| **2. CSS `display: none` fallback** (`@media` / `@container` toggling both branches) | **No** — mounts *both* branches, spawns duplicate WebGL/WebGPU canvases, runs inactive hooks/effects, risks duplicate IDs | **Yes** | **No flash** (pure CSS before JS) | **Rejected as default** — breaks the #1 reason `when` exists (unmounting heavy subtrees/engines). |
| **3. Forbid viewport/container triggers in `when`** (prop-only) | **Yes** (caller writes `useMediaQuery`) | **Yes** | Same as #1 (pushed to caller) | **Rejected** — breaks responsive screens in Studio (synced artboards) and breaks 1:1 parity with SwiftUI & Compose. |

**Recommended Web Strategy (Hybrid Occam's Razor):**
1. **Emit hooks on demand only:** Components without media/container `when` emit zero React hooks.
2. **Viewport & system queries (`viewport.*`, `system.*`, `input.*`, `compact`, `expanded`, `dark`, `light`, `reducedMotion`, etc.):** Lower to a tiny, zero-dep, tree-shakeable `_usePcMedia(query, override?)` helper built on `React.useSyncExternalStore`:
   - If the caller explicitly passes the variant prop (e.g. `<AppShell mobile={isMobile} />` from Next.js headers/Client Hints, tests, or Studio), the explicit boolean wins synchronously on **both** server and client (zero flash!).
   - Otherwise, `getServerSnapshot` returns `false` (deterministic, zero React #418 hydration mismatch) and client subscribes to `window.matchMedia(query)`.
3. **Container queries (`container.width` / `container.height`):** Lower to `_usePcContainer(ref, predicate, override?)` backed by `ResizeObserver` attached to the component's root element ref (or nearest container-query root), using `useLayoutEffect` on client and `false` on SSR.
4. **Honest SSR Lint Guidance (`ssr-media-conditional`, info/hint severity in `paperclip-html`):** When a `viewport.*` or `container.*` trigger drives a structural `when` in `target html`, surface an opt-in diagnostic note explaining that SSR defaults to the `else` branch unless overridden by prop — and recommending `style variant` when only CSS layout (e.g. `flexDirection: column`) is changing.
5. **Studio live preview (`@dotwork/html-host`):** Studio evaluates `viewport.*` against the artboard's `@frame(width, height)` and `container.*` against measured container bounds in Rust/host — so synced `390px` and `1440px` artboards render their exact respective branches live with zero JS hooks needed in preview!

### 5.2 Native Lowering (`paperclip-native`)

Both native targets **already have** almost all environment plumbing in place (`swift.rs:1533-1567, 5770-5840` and `compose.rs:1409-1477, 5176-5225`) — structural `when`/`match` lowers directly into native, zero-overhead control flow:

#### SwiftUI 6 (`libs/rust/paperclip-native/src/swift.rs`)
- **`when` → native SwiftUI `if { ... } else { ... }` inside `@ViewBuilder`:**
  ```swift
  if mobile {
      MobileTabBar()
  } else {
      DesktopSidebar()
  }
  ```
- **`match` → native SwiftUI `switch` over the already-generated `enum <Comp><Group>`:**
  ```swift
  switch view {
  case .empty:
      EmptyState()
  case .loading:
      LoadingSkeleton()
  case .ready:
      Toolbar()
      ProjectGrid()
  }
  ```
  (Swift's own compiler double-checks exhaustiveness!)
- **Environment triggers & the macOS `horizontalSizeClass` nuance:**
  - `dark` / `light` → `_pcColorScheme == .dark` (`@Environment(\.colorScheme)` — already emitted by `scan_swift_env_needs`!).
  - `highContrast`, `reducedMotion`, `reducedTransparency`, `rtl` → already emitted via `@Environment`!
  - `viewport.*` → already lowered via `@Environment(\.paperclipViewport)` (`_pcViewport.width < 640`).
  - **`compact` / `expanded` nuance:** `@Environment(\.horizontalSizeClass)` exists on iOS/iPadOS/visionOS, **not on macOS** (and `dotwork-server`'s macOS `NSHostingView` live runner compiles on macOS!). Therefore:
    - Under `#if os(iOS)`, `compact` can check `(_pcHorizontalSizeClass == .compact || _pcViewport.width < 640)` (or strictly `_pcHorizontalSizeClass == .compact` when viewport isn't pinned by Studio), falling back to `_pcViewport.width < 640` on `#else` (macOS), keeping `swiftc` green on both iOS and macOS!
  - `container.*` → already tracks `@State private var _pcContainerSize: CGSize` via `.onGeometryChange` / `GeometryReader` (extend `scan_swift_env_needs` to walk `ChildNode::When`/`Match` conditions too!).
- **Important SwiftUI identity detail:** Never wrap branches in `AnyView` — native `if`/`else` and `switch` preserve SwiftUI's structural `_ConditionalContent` identity, `@State`, focus, and `.transition(...)` animations.

#### Jetpack Compose (`libs/rust/paperclip-native/src/compose.rs`)
- **`when` → native Kotlin `if (...) { ... } else { ... }`:**
  ```kotlin
  if (mobile) {
      MobileTabBar()
  } else {
      DesktopSidebar()
  }
  ```
- **`match` → native Kotlin exhaustive `when (<group>)` over the generated `enum class`:**
  ```kotlin
  when (view) {
      AppShellView.Empty -> EmptyState()
      AppShellView.Loading -> LoadingSkeleton()
      AppShellView.Ready -> {
          Toolbar()
          ProjectGrid()
      }
  }
  ```
- **Environment triggers:**
  - `viewport.*` / `compact` / `expanded` → `LocalConfiguration.current.screenWidthDp < 640` (already emitted in `compose.rs:5178`!).
  - `container.*` → already wraps the component in `BoxWithConstraints` (`maxWidth < 360.dp`, `compose.rs:1463`!). Just extend the pre-scan loop in `compose.rs:1411` to also inspect `ChildNode::When`/`Match` conditions (including document variants & bare portable triggers).
  - `dark` / `light` → `isSystemInDarkTheme()`.
  - `reducedMotion` / `rtl` → `_pcReduceMotion` / `LocalLayoutDirection.current == LayoutDirection.Rtl`.

### 5.3 Cross-Target Mounted Custom Engines (`dotwork-paperclip`) & Architectural Walls
- **Wall #3 compliance (`paperclip` and `paperclip-html` remain 100% `dotwork-*`-free):**
  - Add a target-agnostic `pub supports_structural_conditionals: bool` flag on `TargetSchema` in `libs/rust/paperclip/src/schema.rs` (default `false`; set `true` in `paperclip-html` and `paperclip-native` schemas).
  - Targets like `dotwork/skin`, `dotwork/brushwork`, and custom leaf engines automatically get a clean `pc.unsupported_structural_conditional` diagnostic if someone writes `when`/`match` *inside* a shader/book `.pc` file, with zero `dotwork-*` imports in `paperclip`.
- **Mounted custom engines inside HTML/SwiftUI/Compose branches:**
  - When a `target html` / `swiftui` / `compose` screen places a cross-target mounted engine (`fx.HeroShader`, `lottie.Spinner`) inside `when`/`match`, `paperclip-html` already represents it via target-agnostic `HtmlNode::MountedTarget`.
  - Unmounting an inactive branch tears down `<DotworkCanvas>` (Web) / `DotworkView` (Metal/SwiftUI) / Compose host cleanly, releasing GPU contexts, FBOs, textures, and animation loops — both in exported production apps and in Studio's `HtmlMountManager` / `GpuBudgetManager`!

---

## 6. Studio & AST Ecosystem 1:1

1. **Deterministic `pc-fmt` (`serialize.rs`):**
   - `when <combos> {\n  ...\n}` and optional ` else {\n  ...\n}` (K&R brace style matching `style` / `element`).
   - `match <group> {\n  <states> => {\n    ...\n  }\n}` (or single-line `<state> => <Child>` when the arm contains a single childless element/text, strictly canonical & idempotent: `format(format(s)) == format(s)`).
   - Preserves authored arm order, `// pc-allow(...)` directives bound to `when`/`match`/`arm` IDs, and doc comments on child elements inside branches.

2. **Invertible AST Mutations (`mutate.rs` & `graph_mutate.rs`):**
   - **Existing ops work seamlessly inside branches:** Recursive parent lookup (`find_children_mut(parent_id)`) resolves `then_id`, `else_id`, and every `MatchArm.id` as child-list containers — so `InsertChildElement`, `RemoveChildElement`, `MoveNode`, `DeleteNode`, `DuplicateNode`, `SetElementStyleDecl`, `SetTextValue` work inside any branch with exact undo/redo.
   - **Minimal new invertible structural ops (6 ops + exact inverses):**
     - `WrapInWhen { target_id, variant_combos }` ↔ `UnwrapWhen { when_id, keep_branch }` (preserves both branches in inverse payload so undo never loses `else` children!)
     - `SetWhenCondition { when_id, variant_combos }` ↔ `SetWhenCondition` (previous combos)
     - `SetWhenElse { when_id, children }` / `RemoveWhenElse { when_id }`
     - `WrapInMatch { target_id, group, initial_state }` ↔ `UnwrapMatch { match_id, keep_state }`
     - `AddMatchArm { match_id, states, index? }` ↔ `RemoveMatchArm { match_id, arm_id }`
     - `SetMatchArmStates { match_id, arm_id, states }`
   - **Cross-file refactoring (`graph_mutate.rs`):** `RenameVariant` and `DeleteVariant` traverse `ChildNode::When` and `ChildNode::Match` (updating `when` combos, `match` group names, and `match` arm state names, and reporting every affected conditional in dry-run impact analysis).

3. **`graft` 3-Way Merge Safety (`graft/merge/`, `lineage.rs`, `blast_radius.rs`):**
   - **Deterministic parser `alloc_id` scoping:** Push `when:<canonical_cond>:then`, `when:<canonical_cond>:else`, and `match:<group>:<states>` onto `Parser.id_scope` so edits inside one branch never shift node IDs, CSS class hashes, or canvas comment pins in sibling branches.
   - **Content-anchored 3-way keys (`align.rs`):**
     - `ChildNode::When` → explicit key `when:<canonical_combos>` (disambiguated `#1` if duplicated in same parent).
     - `ChildNode::Match` → explicit key `match:<group>`.
   - **Per-branch recursive merging (`element.rs`):**
     - `When`: merge `variant_combos` (conflict only if both sides changed the condition differently), then independently run `merge_children_3way` on `then_children` and `else_children`.
     - `Match`: align arms by sorted state-set key (`arm:empty`, `arm:idle|loading`), merge arm order via `compute_3way_order`, and independently run `merge_children_3way` on each arm's children.
     - Result: Designer editing `DesktopSidebar` in `else` while AI worker edits `MobileTabBar` in `then` merges with **0 conflicts**.

4. **LSP (`paperclip-lsp`):**
   - **Completions (`completion.rs`):**
     - `when` and `match` snippets in `RENDER_BODY_KEYWORDS`.
     - After `when `: declared boolean variants, exclusive states, imported `public variant`s, and structural-eligible portable triggers (actively excluding `hover`, `press`, `focus`, `enter`, `exit`).
     - After `match `: only declared `VariantKind::Exclusive` group names.
     - Inside `match <group> { ... }`: only **still-uncovered** states of `<group>`!
   - **Navigation & Rename (`navigation.rs`, `symbols.rs`):** Go-to-definition from `when`/`match`/arm state to the `variant` declaration; `textDocument/rename` updates declarations, `style variant`, `when`, and `match` together.
   - **Diagnostics & Quick-Fixes (`diagnostics.rs`, `actions.rs`):**
     - `pc.non_exhaustive_match` → 1-click *"Add missing match arm(s)"*.
     - `pc.match_requires_exclusive_variant` → 1-click *"Convert `match` to `when`"*.
     - `pc.invalid_structural_trigger` → actionable hint directing to `style variant` or explicit state `variant`.

5. **Studio Layer Tree & Visual Matrix (`paperclip::tree`, `paperclip::matrix`, `libs/studio`, `libs/ui`):**
   - Extend `PcLayerKind` with `When`, `Match`, and `Branch` (labeled `Then` / `Else` or arm state like `empty`, `loading`, `ready`, plus `is_active_branch: bool` and `activates_variants: Vec<String>`).
   - **Layers Tree UX:**
     - Renders `Switch · mobile` (with `mobile` and `else` children) or `Match · view` (with `empty`, `loading`, `ready` children).
     - Active branch displays a crisp active indicator dot; inactive branches render subtly muted (`opacity: 0.65`) and remain collapsible/inspectable.
     - **Click-to-preview:** Clicking an inactive branch (or any child layer inside it) dispatches Studio's ephemeral preview variant activation (`activates_variants`) — automatically clearing conflicting states in the same exclusive group — so the clicked branch mounts immediately on canvas with **zero document mutation**.
     - For `else` on a boolean variant (`when mobile`), clicking `else` deactivates `mobile` in preview state.
     - For viewport-triggered variants (`when mobile` with `viewport.width < 640px`), clicking the `mobile` branch activates `mobile` in Studio's preview override (and displays a subtle *"Previewing `mobile`"* pill with 1-click Reset).
   - **Zero-config Visual Matrix (`matrix.rs` / `dotwork test`):** Prioritize variants referenced by `when`/`match` ahead of style-only variants so structural branches are always rendered and audited in `dotwork test --visual` within the 8-tile budget.

---

## 7. Adversarial & Edge Scenarios

1. **Nested `when` / `match` & Static Contradictions:**
   - Nested conditionals compose naturally (type narrowing accumulates from outer to inner).
   - **Contradiction check:** Track active variant facts down the recursion (`required_true`, `required_false`, and exclusive-group `active_state`). Flag impossible inner branches (`when empty { when ready { ... } }` or `when mobile { ... } else { when mobile { ... } }`) with `pc.unreachable_conditional_branch`.
   - **Readability lint:** Warn if conditional nesting exceeds depth 3 (`deep-conditional-nesting`) to nudge authors toward flat exclusive variant groups (`variant layout = ...`).

2. **`override` Targeting Named Nodes Inside a Branch:**
   - `overrides.rs::collect_overridable_parts` walks into all `when`/`match` branches so every named element inside any branch is exposed on the component's typed override surface (`override emptyTitle { text "No projects yet" }`).
   - At runtime, overrides apply whenever the branch containing that named node is mounted, and are harmless no-ops when another branch is mounted.
   - **Same-name collision across sibling branches** (e.g., `when mobile { nav bar } else { aside bar }`):
     - Today `overrides.rs` would silently turn the second one into `bar_2` (brittle and surprising when both are authored as `bar`).
     - **Rule (v1):** Emit `pc.duplicate_named_node_in_conditional` when two branches of a `when`/`match` declare the same bare element name directly under the same naming scope, hinting to give distinct semantic names (`mobileBar` / `desktopBar`) or wrap in named containers (`mobile.bar` / `desktop.bar`). Keeps override surfaces 100% unambiguous across React, SwiftUI, and Compose.

3. **`slot` & `insert` Inside a Branch:**
   - **Same `slot <name>` in mutually exclusive branches** (e.g., `when mobile { MobileShell { slot content } } else { DesktopShell { slot content } }`):
     - **MUST work seamlessly!** Because branches are mutually exclusive, at most one `slot content` mounts at runtime.
     - Update `expand.rs::collect_declared_slots` to allow a slot name to appear once per mutually exclusive branch (deduplicating the public component slot prop while preserving each branch's own `slot_def_id` / `virt_id` anchor), while still flagging duplicate `slot <name>` across co-rendered siblings!
     - Slots that exist *only* inside an inactive branch (e.g., `slot inspector` only inside `when expanded`) report `SlotState::Unrendered` (reusing the existing `SlotState` enum variant from `expand.rs:51`!).
   - **`insert <name>` inside a branch** (at a call site of a component instance):
     - Placing `when`/`match` *inside* `insert <name> { when mobile { ... } }` works naturally with zero special-casing.
     - Placing `insert <name>` *directly inside* `when`/`match` (`Card { when hasFooter { insert footer { ... } } }`) is **disallowed in v1** (`pc.insert_inside_conditional`) with a clear hint to move `when` inside `insert footer { ... }` (because `insert` lowers to a named prop, not a child element, and conditional slot-fallback triggering can be added cleanly later if real usage demands it).

4. **`enter` / `exit` Transitions When Switching Branches:**
   - **Enter (`false → true` / arm switch):** Works natively on all 3 platforms with zero extra runtime!
     - Web: existing `@starting-style` rules fire automatically when React mounts the DOM node.
     - SwiftUI: existing `.transition(...)` modifiers fire when `if`/`switch` inserts the view (attach `.animation(..., value: <cond>)` on the parent container when a branch child declares `enter`/`exit` transitions).
     - Compose: wrap `when` in `AnimatedVisibility` or `match` in `AnimatedContent(targetState = <group>)` when branch children declare `enter`/`exit` transitions (with `_pcReduceMotion` `snap()` fallback!).
   - **Exit (`true → false`) — Honest Platform Asymmetry:**
     - SwiftUI (`if`/`switch` + `.transition`) and Compose (`AnimatedVisibility` / `AnimatedContent`) natively retain exiting views until the exit animation completes, then unmount them.
     - React unmounts `{cond ? <A /> : null}` synchronously on the render frame, so CSS exit transitions cannot play on a synchronously unmounted node.
     - **Two honest options for Web `exit` on conditional children:**
       - **Option 1 (Occam's razor v1):** Keep Web `when`/`match` zero-wrapper synchronous unmount; emit a clear lint hint (`exit-transition-on-conditional`) if a branch child declares `transition ... -> exit` on `target html`, guiding to `style variant open` (`allow-discrete`) or v2 presence helper.
       - **Option 2 (v1/v2 optional helper):** Only when a branch child explicitly declares `exit` transition on `target html`, wrap that single branch in a ~25-line generated `_PcPresence` component that keeps the DOM node mounted until `getAnimations()` / `onTransitionEnd` finishes (respecting `prefers-reduced-motion`).

5. **Empty Branches & Fragment Semantics:**
   - `when mobile { ... }` with no `else` renders nothing (`null` in React, `EmptyView` implicit in SwiftUI `if`, no-op in Compose `if`).
   - Empty `match` arm (`empty => {}`) is legal (renders nothing cleanly without breaking exhaustiveness).
   - Multi-child branches emit React fragments (`<>...</>`), bare statements inside SwiftUI `@ViewBuilder` `if`/`switch` (zero extra `Group` unless needed for modifiers), and bare statements inside Compose `if`/`when`.

6. **Cross-Target Mounts & Resource Budgets:**
   - Switching `when` / `match` branches in Studio (`html-host`) or production apps immediately disposes unmounted `MountedTarget` surfaces (WebGL2/WebGPU/Lottie/Metal), preventing leaked GPU contexts or runaway background loops.

---

## 8. Behavioral Quirks & Non-Negotiable Invariants

1. **Zero business logic by grammar:** If it requires an operator other than DNF `+` / `,` (on `when`) or `|` state grouping (on `match`), it does not belong in `.pc`.
2. **Zero hidden subtree mounting:** Inactive branches must never mount in React, SwiftUI, Compose, or Studio's active canvas DOM (no silent `display: none` fallback).
3. **Zero SSR hydration crashes on Web:** Generated React code must never read `window.matchMedia` or `ResizeObserver` unconditionally during render (`useSyncExternalStore` with deterministic `getServerSnapshot = () => false` + explicit caller prop override).
4. **Zero accidental mutations when browsing branches in Studio:** Clicking an inactive branch in the Layers tree changes only ephemeral preview state, never mutates the `.pc` file or dirty undo stack.
5. **100% deterministic round-trip & idempotent formatting:** `parse → serialize → parse` preserves every `when`/`match` node, arm order, doc comment, and `// pc-allow` directive losslessly.
6. **Zero ID/pin drift across branches:** Adding or deleting elements inside one branch never shifts AST `source_id`s, CSS class hashes, or comment pins in sibling branches.
7. **Zero `dotwork-*` leaks into `paperclip` / `paperclip-html` / `paperclip-lsp`:** Capability gating uses a target-agnostic `TargetSchema` flag (`supports_structural_conditionals`).
8. **100% backwards-compatible `.pc` grammar:** Every existing `.pc` file across the repo parses, formats, and compiles identically (`pnpm check:all` green).

---

## 9. Minimal Occam's-Razor Proposal & Checkpoint Questions

### Smallest Set of Primitives That Satisfies Everything Above
1. **AST & Parser (`paperclip`):** Two `ChildNode` variants (`ChildNode::When` with `then_id`/`else_id` + DNF `Vec<Vec<RefPath>>`, and `ChildNode::Match` with `group: RefPath` + `Vec<MatchArm>`), contextual child keywords `when`/`match` in `RESERVED_CHILD_KEYWORDS`, and scoped `alloc_id`s per branch.
2. **Static Semantics (`paperclip`):**
   - `TargetSchema.supports_structural_conditionals` (opted in by `html`, `swiftui`, `compose`).
   - Exhaustiveness, duplicate/unknown arm, trigger-eligibility, contradiction, duplicate-name, and `insert`-inside-conditional checks in `typecheck.rs` + `semantic.rs`, reusing existing variant-trigger narrowing for prop safety inside `when` branches.
   - `expand.rs` mutual-exclusion slot support + `SlotState::Unrendered`; `overrides.rs` branch traversal; `matrix.rs` structural-branch prioritization.
3. **Ecosystem (`paperclip`, `paperclip-lsp`):** `serialize.rs`, 6 invertible `mutate.rs` ops + branch-container resolution, `graph_mutate.rs` `RenameVariant`/`DeleteVariant` support, `graft/merge` branch-keyed 3-way merge, and `paperclip-lsp` completions + exhaustiveness quick-fixes.
4. **Target Lowerers (`paperclip-html`, `paperclip-native`):**
   - `paperclip-html`: pure React conditionals for prop/state variants, on-demand `_usePcMedia` / `_usePcContainer` (`useSyncExternalStore` + explicit prop override) for viewport/container/system triggers, plus active-branch evaluation in Studio preview/diffing.
   - `paperclip-native`: native SwiftUI `if`/`else`/`switch` (`@Environment` + `#if os(iOS)` `horizontalSizeClass` fallback) and native Compose `if`/`else`/`when` (`BoxWithConstraints` + `LocalConfiguration` + `isSystemInDarkTheme()`).
5. **Studio (`paperclip::tree`, `dotwork-server`, `libs/studio`, `libs/ui`):** `PcLayerKind::{When, Match, Branch}` with click-branch-to-preview-variant and wrap/unwrap context menu actions.

### 4 Crisp Decisions to Settle Before Implementing

1. **`match` wildcard (`_ =>`):** Should `match` **forbid `_`** in v1 (forcing explicit state grouping like `idle | loading => ...` so adding a new state to `variant view` is always a loud compiler error everywhere), or allow `_ => { ... }` as an explicit fallback arm? *(Recommended: forbid `_` in v1; support `a | b => ...` grouping.)*
2. **Web `exit` transitions on unmounted `when`/`match` branches:** Start v1 with **zero-wrapper synchronous unmount + lint hint** (`enter` works natively on all 3 platforms via `@starting-style`/`.transition`/`AnimatedVisibility`; SwiftUI/Compose also get `exit`), or include an on-demand **`_PcPresence` retention wrapper** in `paperclip-html` right away? *(Recommended: zero-wrapper v1 + lint hint, defer `_PcPresence` unless needed.)*
3. **Viewport/container triggers on Web SSR:** Confirm the **Hybrid `useSyncExternalStore` hook + explicit caller prop override + `ssr-media-conditional` info lint** strategy (true unmounting, zero hydration crash, optional SSR prop override for zero-CLS first paint)? *(Recommended: yes.)*
4. **Rollout phasing:** Land in **2 clean waves** — **Wave 1** (Core AST, parser, serializer, typecheck/narrowing/exhaustiveness, `expand`/`overrides`/`matrix`/`mutate`/`graft`, `paperclip-html`, `paperclip-native`, `paperclip-lsp` + full `pnpm check:all`) followed by **Wave 2** (Studio Layers tree `When`/`Match`/`Branch` UX, click-to-preview variant activation, wrap/unwrap Inspector actions)? *(Recommended: yes.)*
