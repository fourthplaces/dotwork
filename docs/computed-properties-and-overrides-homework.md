# Design Homework — Universal Computed Properties, Platform Defaults & Override Provenance

> **Status:** Design Homework (Step 2 of Design-First Process — Zero Solutioning)  
> **Companion Context:** [modular-inspector-and-panes-homework.md](./modular-inspector-and-panes-homework.md), [paperclip-dsl-to-studio-map.md](./paperclip-dsl-to-studio-map.md), [multi-target-preview-architecture.md](./multi-target-preview-architecture.md), [paperclip-multi-target-fallbacks-homework.md](./paperclip-multi-target-fallbacks-homework.md)  
> **Scope:** How Dotwork Studio computes, represents, and explains the complete truth of every property on any selected element across **every supported platform** (Web HTML/CSS, Apple iOS/macOS SwiftUI, Android Jetpack Compose, GPU/Painterly engines, 3D/Maps, and Custom engines) — including platform/device defaults, environmental inheritance, deep multi-hop override paths, and every value assigned to a property even when it is shadowed, inactive, clamped, or not currently visible.

---

## 1. Problem & Non-Goals

### The Real User Job
When a designer selects any element on the canvas — an HTML `<button>`, an iPhone SwiftUI `Text` inside a `NavigationStack`, an Android Material 3 `Card`, a nested `Badge` three component instances deep, or a 3D mesh mounted inside a shader wrapper — they need instant, trustworthy answers to **four tightly linked questions**:

1. **"What is actually rendering right now?"**  
   Not blank inputs when a property wasn't typed in `.pc`, and not a lie when a relative expression (`50%`, `1.5rem`, `t.spaceLg`), a constraint (`max-width: 320px`), an active animation, or a platform default (`iOS 17pt SF Pro Body`, `Android 40dp Material 3 Button`, `HTML <button> chrome`) determines what the eye sees.
2. **"Where did this value come from?"**  
   A human-readable, verifiable trail from the lowest-precedence baseline (platform/device default → ancestor environment/cascade → shared style mixin → component definition → variant/mode/trigger → prop binding → nested instance override chain → live runtime/animation) all the way up to the winning layer.
3. **"What ELSE is assigned to this property, even if it isn't visible right now?"**  
   A property can hold many assignments that are currently hidden from view:
   - **Overwritten / shadowed** by a higher-precedence layer (e.g., `Base` set `color: gray`, `Card` overrode it to `blue`, and `HeroPage` overrode `hero.card.badge.label` to `red` — the designer must see *all three* and the exact override path between them).
   - **Conditionally inactive** right now (defined in `dark`, `mobile`, `:hover`, `disabled`, `select(swiftui: ...)`, or an inactive variant override, while the canvas is viewing Light Desktop resting state).
   - **Partially overwritten** through shorthand/longhand decomposition (e.g., `padding: 16px` overridden only on `padding-left: 8px`, or a typography mixin overridden only on `font-size`).
   - **Ineffective or clamped** in the current layout context (e.g., `gap: 12px` on `display: block`, `z-index: 10` on `position: static`, `width: 600px` clamped by `max-width: 320px`, or an ancestor hiding/clipping the node).
   - **Overwritten dynamically at runtime** (active animation/blend, scroll driver, or host-app stylesheet/environment overriding static `.pc` declarations).
4. **"If I edit or reset this property right now, what exact layer changes — and what happens to everything else?"**  
   Clicking edit, reset, or "Go to Origin" must target the exact right layer (active variant, current instance override path, component definition, or shared mixin) without accidentally destroying lower layers, silently mutating a shared component, or diverging across Web, iOS, Android, and custom engines.

### Why Naive "Computed Styles" Breaks Down Across Platforms
On the Web, calling `getComputedStyle` on a DOM node gives a flat bag of final resolved CSS strings — which is simultaneously **too little** and **too platform-specific**:
- It destroys the **override path and authorship history** (it cannot tell you *which* of 4 nested component instances, variants, mixins, or tokens lost the battle, nor show inactive variant/platform assignments).
- It blurs **authored intent** (`50%`, `t.accent`, `font: t.heading`) into flattened pixels/RGB (`192px`, `rgb(129, 140, 248)`), and dumps misleading browser artifacts (`background-color: rgba(0,0,0,0)` on a `<div>`).
- It **does not exist at all** on iPhone/macOS SwiftUI, Android Jetpack Compose, GPU skins, Brushwork particle books, 3D scenes, or custom engines — where defaults depend on OS/HIG/Material theme, Dynamic Type, Light/Dark appearance, device safe areas, SwiftUI `.environment(...)` / Compose `CompositionLocal` propagation, modifier order, or engine schema presets.

### Explicit Non-Goals (v1)
- **Not a pixel-perfect reimplementation of Safari, UIKit/SwiftUI, or Android Layout inside JavaScript:** When no native runtime is connected, Studio provides honest, high-fidelity baseline platform defaults (clearly labelled as estimated/baseline defaults when offline) and upgrades smoothly to live runtime truth whenever a real Web/iOS/Android/GPU surface is connected.
- **Not a raw CSS specificity / selector debugger:** Designers see semantic Paperclip & platform origin layers (`iPhone Default` → `NavHeader (Inherited)` → `style: cardBase` → `Card` → `HeroPage › override hero.card.title`), not raw compiler-generated class hashes or stylesheet line offsets.
- **Not arbitrary host-code static analysis:** If an external host React/SwiftUI/Kotlin app runs arbitrary imperative code (`if (user.isAdmin) color = random()`), Studio only reports what the live connected runtime actually observes at runtime — it does not try to symbolically execute host app business logic.
- **Not inventing cross-platform visual parity where platforms intentionally differ:** An iOS `Button` and an Android Material 3 `Button` have genuinely different native defaults; the system must represent each platform's own native reality accurately rather than forcing CSS concepts onto SwiftUI/Compose or vice versa.

---

## 2. Required User Affordances

### A. Truthful Dual-Readout: Authored Intent + Live Visual Reality
1. **Never Blank When Visually Styled:** Every inspectable property shows what is visually active, even if the user never authored a single line of style on that element (e.g., iPhone `Text` shows `17pt SF Pro · Regular · iOS Body`, HTML `<button>` shows its User-Agent chrome, Material 3 `Button` shows `40dp · Pill · M3 Primary`, Brushwork `Entity` shows its active look preset).
2. **Authored Expression Preserved Alongside Resolved Value:** Whenever an authored value is indirect — a design token (`t.ink`), a token mode (`t.surface` under `dark`), a color derivation (`tint(t.accent, 0.12)`), a relative length (`50%`, `1.5rem`, `clamp(...)`), a Dynamic Type style (`headline`), or a bound component prop (`props.accent`) — the designer sees **both** the authored expression (editable) and the live resolved visual value (e.g., `#1e2028`, `192px`, `17pt Semibold`) without losing the binding on inspection.
3. **Honest Fidelity Badge (Live Runtime vs. Platform Baseline):** When inspecting a target with a live connected surface (Web DOM, attached iOS Simulator/Device, Android Emulator/Device, running GPU/Custom engine), computed geometry and resolved values reflect live runtime truth. When inspecting an offline native target (e.g., editing an iPhone SwiftUI screen in Web Studio with no Simulator booted), platform defaults are clearly and calmly distinguished as **Platform Baseline (iOS 18 / Light / Default Text Size)** rather than pretending to be live Simulator measurements.
4. **Device & Environment Context Switching:** For platform-sensitive targets (iPhone, iPad, macOS, Android Phone/Tablet, Web), changing the preview environment — e.g., **Light ↔ Dark**, **Dynamic Type / Font Scale (`Default` → `AX3`)**, **High Contrast**, **Reduced Motion**, **RTL**, **iPhone Portrait ↔ iPad Regular**, or **Material Dynamic Seed** — immediately updates the computed platform defaults and resolved values in the inspector.

### B. Complete Provenance & Multi-Hop Override Path Visibility
5. **Full Ordered Assignment Stack (Winner + Every Overwritten Layer):** Clicking any property's provenance indicator reveals the complete ordered stack of every layer that assigns a value to that property, from lowest precedence (bottom) to active winner (top):
   - **Platform / Device / Engine Default** (e.g., `iPhone Default (Button)`, `Chrome UA Default (<button>)`, `Material 3 Default (Card)`, `3D Engine Default (PBR)`).
   - **Ancestor Environment / Cascade Inheritance** (e.g., CSS inherited `color` from `body`, SwiftUI `.foregroundStyle` from `NavigationStack`, Compose `LocalTextStyle` from `Surface`, Paperclip slot ambient style from `Card › slot leading`).
   - **Shared Style Mixins** (showing the full mixin inheritance chain in exact precedence order: `baseText → headingBase → heroHeading`, including mixin-internal variant blocks).
   - **Component Definition Layers** (defining component's base style, active single/compound variants, prop defaults, and element args).
   - **Multi-Hop Instance Override Path** (every call-site layer along the instantiation chain, e.g., `Card › override badge.pill` → `HeroSection › override card.badge.pill` → `HomePage › override hero.card.badge.pill` — showing *where* each override lives, the exact override path it targeted, whether it was a direct style/prop/variant/text override, and which higher override shadowed it!).
   - **Call-Site Instance Props & Forwarded Prop Chains** (showing when a prop flowed through multiple components: `HomePage(tone: "danger") → HeroSection(tone) → ActionButton(tone)`).
   - **Live Runtime / Motion / Host Overrides** (active timeline/blend interpolation, spring mid-flight, or host-app injected styles/environment).
6. **Struck-Through Overwritten Layers with Explicit Reason:** Every shadowed layer in the stack is visually struck through with a crisp reason (e.g., *"Overridden by `HomePage › override hero.card.title`"*, *"Overridden by `solid + hover` variant"*, *"Overridden by `padding-left`"*).
7. **Jump to Any Layer in the Chain:** Every authored layer in the provenance stack (token, mixin, ancestor element, defining component, or any intermediate instance in a 4-hop override chain) offers a 1-click **"Go to Origin"** action that navigates straight to that exact source node/file/variant/override.
8. **Surgical Per-Layer Reset & "Push to Main":**
   - Resetting a property removes **only** the targeted layer (e.g., deleting the `mobile` override without touching `Base`, or clearing `HomePage`'s deep override so `Card`'s intermediate override re-emerges cleanly).
   - Hovering Reset previews the exact fallback layer that will take over!
   - When an instance override is active, designers can **Push Override to Main Component** (or promote a local literal to a token) with clear awareness of whether intermediate overrides sit in between.

### C. Visibility Into Non-Visible / Inactive / Partial / Ineffective Assignments
9. **Inactive Conditional Assignments ("Also Set In…"):** Even when viewing the Base Light Desktop state, the designer can immediately see a compact indicator whenever a property has **dormant assignments** on this node (or in its override path) under other states:
   - Other variants / compound states (`hover`, `disabled`, `solid + hover`, `size = lg`)
   - Other global modes / triggers (`dark`, `mobile`, `reducedMotion`, `highContrast`)
   - Other pseudo-parts (`::placeholder`, `::before`)
   - Other platforms (`select(swiftui: ..., compose: ..., html: ...)`)
   - Clicking any inactive assignment pill previews/switches to that state (or platform preview) in one click so the designer can inspect or edit it!
10. **Shorthand ↔ Longhand Partial-Override Awareness:** When a compound/shorthand property (`padding: 16px`, `border: 1px solid t.line`, `font: t.heading`, `margin`, `background`) is partially overridden by a specific sub-property (`padding-left: 8px`, `font-size: 20px`, `background-image: linear-gradient(...)`):
    - The parent/compound control indicates **"Partially Overridden"** rather than falsely claiming the whole shorthand was replaced or hiding the sub-property override.
    - Expanding the sub-properties shows exact per-channel provenance (`Top/Right/Bottom: 16px from Card`, `Left: 8px from HomePage override`).
11. **Ineffective / Clamped / No-Op Property Diagnostics:** When a property IS authored (and even winning the cascade!) yet has **no visible effect** or is **clamped** by another property or layout rule:
    - Layout no-ops (`gap` on `display: block`, `z-index` on `position: static`, `width` on `display: inline`, `flex-grow` outside a flex container) show a calm informational indicator explaining *why* it isn't taking effect — with a 1-click fix where obvious (e.g., *"Switch parent to Flex"*).
    - Clamped values (`width: 600px` authored, rendered `320px` due to `max-width: 320px` or container bounds) show both authored (`600px`) and actual rendered (`320px`) with a direct pointer to the constraining property (`max-width`).
    - Target-unsupported or degraded properties (e.g., a CSS-only effect on SwiftUI, or `glass(...)` falling back to `t.bgOverlay` under `reducedTransparency` or on an unsupported OS) explicitly state *"Fallback active (`t.bgOverlay`) — primary value inactive on this target/setting"*.
12. **Modifier-Order & Stacking Awareness (SwiftUI / Compose / Multi-Layer Effects):** On platforms where modifier order changes geometry and visuals (SwiftUI `.padding().background()` vs `.background().padding()`, Jetpack Compose `Modifier.padding().background()`, or CSS multi-layer `background`/`box-shadow`), the inspector truthfully represents the ordered visual result and flags when an override inserts inside vs. wraps outside an existing modifier chain.

### D. Cross-Node, Slot & Multi-Select Coherence
13. **Slot & Fallback Provenance Clarity:** Selecting a node inside a component's **Slot fallback** vs. a caller-inserted child in a **Filled slot** clearly distinguishes:
    - Styles inherited from the **caller's lexical ancestors** vs. ambient styles inherited from the **slot host** (`slot leading { style { color: t.inkMuted } }`).
    - Whether the node is a read-only fallback preview (where editing triggers copy-on-write slot override) vs. a live caller node.
14. **Multi-Select Provenance Aggregation:** When selecting multiple elements, each property aggregates honestly across authored, inherited, overridden, and platform-default sources — clearly indicating `"Uniform"` (with shared provenance or `"Mixed origins, same value"`) vs. `"Mixed"` (with sample values) and routing edits cleanly to each node's legal write layer without double-editing shared AST nodes.

---

## 3. End-to-End User Flows

### Flow 1 — Tracing a 3-Hop Nested Override Chain & Discovering Shadowed Values
1. A design system has `Badge` (base `color: t.inkMuted`, `variant active { color: t.accent }`).
2. `MetricCard` instantiates `Badge status` and writes `override status.pill { style { color: t.warning } }`.
3. `DashboardHero` instantiates `MetricCard primary` and writes `override primary.status.pill { style { color: t.success } }`.
4. `OverviewPage` instantiates `DashboardHero hero` and writes `override hero.primary.status.pill { style { color: #ff3b30 } }`.
5. Designer selects the pill inside `OverviewPage` on canvas.
6. Inspector displays `Color: #ff3b30` with an **Override** indicator.
7. Designer clicks the `Color` label → Provenance Popover shows the **entire 5-layer override path**:
   - `HTML Default (span)` → ~~inherited `rgb(0,0,0)`~~
   - `Badge › pill (Base)` → ~~`t.inkMuted` (`#6b7280`)~~
   - `MetricCard › override status.pill` → ~~`t.warning` (`#f59e0b`)~~
   - `DashboardHero › override primary.status.pill` → ~~`t.success` (`#10b981`)~~
   - **`OverviewPage › override hero.primary.status.pill` (Active)** → `#ff3b30`
8. Designer hovers **Reset** on `OverviewPage`'s override → stage ephemerally previews `t.success` (`#10b981`, from `DashboardHero`), NOT `Badge`'s base gray!
9. Designer clicks **Reset** → only `OverviewPage`'s override is removed; `DashboardHero`'s override becomes the active winner cleanly.

### Flow 2 — Inspecting an iPhone SwiftUI Screen (Offline Baseline → Connected Simulator)
1. Designer opens an iOS `target swiftui` screen in Studio (Xcode Simulator is NOT running yet) and drops a bare `Text("Settings")` and a `Button("Continue")` inside a `VStack`.
2. Designer selects `Text("Settings")`. Instead of blank fields, the Inspector shows:
   - `Font`: `17pt · SF Pro · Regular (Body)` — tagged **iOS Default (Baseline)**
   - `Color`: `#000000` (`.primary`) — tagged **iOS Default (Baseline)**
   - `Line Limit`: `Unlimited` — tagged **iOS Default**
3. Designer switches the canvas environment toggle from **Light** to **Dark** and **Dynamic Type** from `Large (Default)` to `AX1`.
   - `Color` immediately updates to `#FFFFFF` (`.primary · Dark`), and `Font Size` updates to `28pt` (`Body @ AX1`) — still tagged **iOS Default**, zero AST edits made!
4. Designer sets `.foregroundStyle(t.brand)` on the parent `VStack`. Selecting `Text("Settings")` now shows `Color: t.brand` tagged **Inherited from `VStack` (SwiftUI Environment)**, with `iOS Default (.primary)` struck through underneath.
5. Designer connects live **iPhone 16 Pro Simulator**. Computed layout size (`width: 68pt, height: 20.33pt`) and exact runtime colors seamlessly upgrade from **Baseline** to **Live (iOS Simulator)** with zero UI jump.

### Flow 3 — Inspecting an Android Jetpack Compose Screen with Material 3 Defaults & CompositionLocals
1. Designer selects a `Text` inside a `Button` on a `target compose` screen.
2. Inspector shows `Color: #FFFFFF` tagged **Inherited from `Button` (`LocalContentColor` / `M3 onPrimary`)** and `Font: 14sp · Roboto · Medium` (`M3 labelLarge`), while the `Button` itself shows `Min Height: 40dp`, `Shape: Capsule`, `Padding: 24dp / 8dp` tagged **Material 3 Default**.
3. Designer switches the Material theme preview to **Dark Theme** → every M3 default updates immediately without authoring any overrides.

### Flow 4 — Discovering Hidden / Inactive Variant & Platform Assignments
1. Designer inspects a `Card` in Light Desktop mode; `Background` shows `t.bgCard` (`#ffffff`, Base).
2. Next to the `Background` row sits a subtle secondary indicator (`+3 states`).
3. Clicking the provenance popover shows the active stack **plus** an **"Also defined in (inactive)"** section:
   - `dark` variant → `t.bgCardDark` (`#16181d`)
   - `hover` variant → `t.bgCardHover` (`#f8fafc`)
   - `select(swiftui)` → `glass(fallback: t.bgCard)`
4. Designer clicks the `dark` pill inside that popover → canvas switches ephemeral preview to `dark` mode so they can inspect and tweak it live!

### Flow 5 — Partial Shorthand Overwrite (`padding` + `padding-left`, or `font` mixin + `font-size`)
1. `Card` base style applies `style extends t.cardPadding` (`padding: 24px`).
2. Under `mobile`, `Card` overrides only `padding-left: 12px` and `padding-right: 12px`.
3. While `mobile` is active, the `Padding` compound control automatically shows split H/V (`12px` / `24px`), where `Left`/`Right` carry **Variant (`mobile`)** indicators and `Top`/`Bottom` carry **Mixin (`t.cardPadding`)** indicators.
4. Clicking `Padding Left` provenance shows:
   - `HTML Default` → ~~`0px`~~
   - `Mixin · t.cardPadding (padding)` → ~~`24px`~~
   - **`mobile` Variant (`padding-left`) (Active)** → `12px`
5. Clicking Reset on `Padding Left` drops only `padding-left` from `mobile`, restoring `24px` cleanly without breaking `padding-right` or `t.cardPadding`.

### Flow 6 — Debugging an Ineffective / Clamped Property
1. Designer selects a `div` and sets `gap: 16px`, wondering why nothing moved.
2. Inspector displays `Gap: 16px` with a muted **"Inactive — parent is `display: block`"** indicator (and a 1-click **"Switch to Flex"** action).
3. On a sibling card, designer authored `width: 600px`, but `max-width: 320px` is set in an extended mixin `t.narrowCard`.
4. Inspector displays `Width: 600px (rendered 320px)` with a subtle note: *"Clamped by `max-width: 320px` (from `t.narrowCard`)"* and a 1-click jump to `max-width`.

### Flow 7 — Scrubbing a Timeline / Animation Blend Overriding Static Styles
1. A `HeroCard` has base `opacity: 1` and `transform: translateY(0px)`, plus a `blend time entrance` that starts at `opacity: 0; translateY(24px)`.
2. Designer scrubs the playhead to `t = 0.25s`.
3. Selecting `HeroCard` shows `Opacity: 0.42` tagged **Animated (`entrance @ 0.25s`)**, while clicking provenance clearly shows the resting base value (`1`, currently overridden by live animation) and lets the designer choose whether to edit the keyframe pose or the base state!

### Flow 8 — Inspecting a Mixed-Media Cross-Target `<Mount>` Boundary
1. An HTML `HeroPage` wraps a `<button>` inside a WebGL2 `HudGlass` wrapper (`custom/hud-glass`), and also embeds a `DotworkView` Brushwork illustration (`dotwork/brushwork`).
2. Selecting the `<button>` clearly separates:
   - **HTML element properties** (computed from DOM + HTML UA defaults + Paperclip cascade/overrides)
   - **Mounted `HudGlass` surface properties** (computed from `HudGlass` schema defaults + passed mount args + active shader uniforms)
3. Drilling into the Brushwork `Entity` shows Brushwork's own resolution chain (`Look Preset: Oil on Linen` → `Scene Palette` → `Entity Override` → `Live Frame Value`) using the exact same provenance grammar.

### Flow 9 — Inspecting a Live Connected App Where External Host CSS / Environment Wins
1. Designer opens a live connected React/Vite app or SwiftUI app in Studio's unified compiled canvas.
2. The host app has a global CSS rule (`.checkout-shell button { font-family: "Neue Haas"; }`) or a SwiftUI root modifier (`.tint(.purple)`) that lives outside `.pc`.
3. Selecting the Paperclip `Button` inside the live app reveals:
   - Paperclip authored `font-family: t.fontSans` (`Inter`), OR didn't author `tint` at all.
   - Live runtime reports `Neue Haas` / `#a855f7`.
4. Inspector **never silently lies** by displaying `Inter` when `Neue Haas` is on screen — it shows `Neue Haas` with a clear **Host Runtime Override** top layer above the struck-through `.pc` declaration, explaining *why* the live app looks different from isolated `.pc` preview.

---

## 4. Adversarial & Edge Scenarios

1. **Diamond / Multi-Hop Override Collisions & Same-Level Ambiguity:**  
   `A` contains `B` (named `card`) which contains `C` (named `badge`) which contains `span pill`. Both `A` (`override card.badge.pill`) and `B` (`override badge.pill`) override `color`, AND `A` also has a shorter path (`override pill`) AND a variant-gated override (`override card.badge.pill { style variant dark { ... } }`). What is the exact deterministic precedence order, and how is every layer displayed without duplicate or missing entries?
2. **Variant Flip Inside an Override Changing Downstream Styles:**  
   `Page` writes `override hero.btn { variant danger }` — it did *not* directly override `background`, yet activating `danger` on `btn` caused `Button`'s own `style variant danger { background: t.red }` to win! The provenance of `background` must truthfully show **both** that the value came from `Button › variant danger` AND that `danger` was activated by `Page › override hero.btn` (otherwise the user cannot tell why `danger` is on!).
3. **Token Mode Remapping Across Subtrees (`mode: t.dark`):**  
   A parent frame sets `mode: t.dark`, while a child card sets `mode: t.light`, and both reference the same token `t.surface`. The resolved value of `t.surface` changes at each subtree boundary — the inspector must resolve tokens under the **exact enclosing mode stack** and show which ancestor `mode` selected that token variant!
4. **Prop Forwarding Chains & Derived Variants:**  
   `Page` passes `size="lg"` to `Toolbar`, which forwards `size: props.size` to `Button`, which has `variant isLarge trigger { size == "lg" }`, which activates `style variant isLarge { padding: 16px }`. Tracing `padding` must explain that `isLarge` fired because `size` resolved to `"lg"` from `Page` (not from `Button`'s default `"md"`).
5. **Shorthand → Longhand → Shorthand Sandwich:**  
   Layer 1 (Mixin): `padding: 16px` → Layer 2 (Base): `padding-left: 8px` → Layer 3 (Override): `padding: 24px`. Here Layer 3 overwrites *both* Layer 1 and Layer 2 (`padding-left` is now `24px`, NOT `8px`!). Conversely, if Layer 3 is `padding-right: 4px`, then `left` is `8px` (Layer 2), `right` is `4px` (Layer 3), and `top/bottom` are `16px` (Layer 1). Naive flat string maps fail both cases!
6. **CSS / Platform Non-Inherited Defaults Masquerading as Authored or Inherited:**  
   - On HTML, `getComputedStyle(div).backgroundColor` returns `rgba(0, 0, 0, 0)` and `borderWidth` returns `0px`. Showing `Background: rgba(0,0,0,0)` as an active fill or mislabelling `<button>`'s gray background as "Inherited from parent" destroys trust.
   - On HTML, `color` inherits down the DOM tree; `opacity: 0.5` on a parent visually dims the child to 50% even though the child's own computed `opacity` is still `1`!
7. **Layout-Hidden / Unmounted / Off-Screen Nodes:**  
   - A node inside `display: none` (HTML) returns unresolved percentage strings or `0px` from `getComputedStyle` / `getBoundingClientRect`.
   - A node inside an inactive `when mobile { ... }` / `match` arm is **not mounted in the live runtime at all** — there is NO live DOM node or SwiftUI view to query! Static provenance + platform baseline must still inspect cleanly without crashing or showing stale numbers from a previously mounted node.
8. **SwiftUI / Compose Modifier Ordering & Wrapper Stacking:**  
   In SwiftUI, `.background(Color.red)` applied on a component root + an instance adding `.padding(12).background(Color.blue)` renders **two concentric backgrounds**, not a single overwritten background! Treating SwiftUI/Compose modifiers purely as a flat key-value overwrite map can misrepresent stacked visual layers.
9. **Recursive / Cyclic Components & Mixin Diamonds:**  
   A `TreeNode` component rendering a nested `TreeNode` (bounded recursion), or a diamond mixin `D extends B, C` where both `B` and `C` extend `A`. Provenance traversal must terminate deterministically, respect diamond precedence order, and never explode exponentially in memory or payload size.
10. **Repeated Virtual Instances Mapping to One AST Node (and Slot Fallbacks):**  
    Inside a page, two instances of `Card` each render a shadow `h2 title`. Each virtual instance can have completely different active variants, prop values, override chains, and inherited ancestor colors — even though both share the same defining `sourceId`. Editing vs. inspecting must stay strictly keyed to the **virtual instance path**, never bleeding provenance between sibling instances.
11. **Stale / Async Native Runtime Responses During Fast Selection Scrubbing:**  
    When a user holds `↓` to walk rapidly down a 200-node Layer Tree while connected to an iOS Simulator, Android Emulator, or WebWorker custom engine, async runtime inspection responses can arrive out of order (or fail/disconnect mid-session). Stale computed snapshots from Node A must NEVER flash onto Node B's inspector!
12. **High-Frequency 60fps Drag / Slider / Timeline Scrub:**  
    Dragging a slider or scrubbing a timeline at 60fps cannot recompute and ship megabytes of full provenance histories across IPC/WS on every frame. The live winning value must stay butter-smooth at 60fps while deep provenance stacks stay lightweight and on-demand.
13. **Multiple Platforms Inspected Side-by-Side (Cross-Target Contract `implements`):**  
    A project has `Button.html.pc`, `Button.ios.pc`, and `Button.android.pc` implementing `api.ButtonProps`, or a shared component using `select(swiftui: ..., compose: ..., html: ...)`. Switching artboards from iPhone to Web to Android must cleanly swap the platform default profile and active `select(...)` branch without cross-contaminating units (`px` vs `pt` vs `dp`/`sp`) or platform defaults.
14. **Disconnected / Crashed / Untrusted Runtime (Pure `.pc` Safe Mode):**  
    When a live App/Story fails to compile, crashes, or the folder is untrusted (Safe Mode), live runtime values vanish. The inspector must degrade gracefully to **Static AST Provenance + Platform Baseline Defaults**, clearly signalling that live runtime measurements are paused/unavailable — never going blank or locking out editing.
15. **Explicit CSS Inheritance & Reset Keywords (`inherit`, `initial`, `unset`, `revert`) & Custom Property (`--*`) Cascade:**  
    When a child element explicitly declares `border-radius: inherit` or `background: inherit` on a normally non-inheritable property, it does **not** shadow the parent's declaration — it bridges the parent's value through so the designer sees both the local `inherit` keyword and the ancestor source providing the actual value. Likewise, CSS custom properties (`--*`) defined on `:root` or an ancestor must cascade down through the ancestor chain so `var(--color)` resolves against the nearest enclosing ancestor override (mirroring Paperclip `mode:` token overrides).
16. **Pseudo-Element Isolation (`::before`, `::after`, `::placeholder`) & `!important` Precedence:**  
    Declarations targeting a pseudo-element (`::placeholder { color: gray }`) must never shadow or collide with declarations targeting the element itself (`color: black`), and on HTML/CSS targets, an `!important` declaration (e.g. from imported/global CSS) must truthfully win over a non-`!important` higher-specificity rule.
17. **Deduplicating Repeated Ancestor Rules & Artboard-Scoped Viewport Matching:**  
    When two nested ancestors share the same component definition or style mixin (e.g., nested `Card` inside `Card`), inherited provenance must deduplicate identical source blocks rather than repeating the same rule twice. And when inspecting an element inside a `@frame(width: 390, height: 844)` artboard, viewport-triggered rules (`viewport.width < 640px`, `@media`) must evaluate automatically against that enclosing artboard's dimensions while still surfacing non-matching rules as inactive rather than dropping them.

---

## 5. Behavioral Quirks & Invariants

1. **Invariant 1 — Never Lie About Visual Truth:**  
   If a live connected surface is rendering value `X` (e.g., `320px` due to `max-width`, `#ff0000` due to host CSS, or `0.42` due to an active animation), the inspector MUST NOT silently present only static value `Y` as if `Y` were on screen. Both the authored declaration (`Y`) and the live rendered truth (`X`) must be visible and reconciled with a clear explanation of the difference.
2. **Invariant 2 — Exact Override-Path Parity Between Renderer and Inspector:**  
   The precedence order used to compute winning and shadowed values in the Inspector MUST be **100% identical** to what every target compiler (`html`, `swiftui`, `compose`, `dotwork/skin`, `dotwork/brushwork`, `custom/*`) actually emits. If an outer 3-hop override wins in compiled output, it MUST win in inspection (never dropped at intermediate instance boundaries).
3. **Invariant 3 — Authored Intent Is Never Destroyed by Computed Values:**  
   Showing a computed default or inherited value (`17pt SF Pro`, `rgba(0,0,0,0.85)`, `192px`) MUST NEVER silently materialize that value into `.pc` source code. Only explicit user edits write to `.pc`, and editing a sibling property (e.g., changing `padding-top`) must never bake computed defaults of unrelated properties (`font-family`, `color`) into the file.
4. **Invariant 4 — Native Units & Vocabulary Stay Native to Each Platform:**  
   HTML uses `px`/`rem`/`%`, Apple SwiftUI uses `pt` and HIG Dynamic Type / semantic colors, Android Compose uses `dp`/`sp` and Material 3 roles, 3D/GPU engines use their own schema units (`deg`, `m`, `0..1`). The provenance system must never force-convert SwiftUI `pt` or Compose `sp` into fake CSS `px` strings.
5. **Invariant 5 — Honest Separation of "Unset / Default" vs. "Inherited" vs. "Authored" vs. "Overridden" vs. "Host Runtime":**  
   Every value must fall into an unambiguous provenance tier. In particular:
   - Non-inherited UA/platform defaults (`<div>` transparent background, `border-width: 0px`) must never look user-authored or parent-inherited.
   - Inherited values must distinguish **ancestor-element cascade/environment** from **component-definition inheritance** from **shared mixin inheritance**.
6. **Invariant 6 — Reset Is Strictly Scoped and Non-Destructive:**  
   Resetting a property removes *only* the exact targeted layer (current variant block, current instance override, or local base declaration) and reveals the next layer down in the stack — never nuking lower layers, base styles, or unrelated sub-properties in a shorthand.
7. **Invariant 7 — Zero Stale Cross-Selection or Cross-Revision Bleed:**  
   Every computed snapshot is fenced by `(nodeVirtualId, documentRevision, selectionRevision, environmentState)`. Out-of-order async runtime reports from slow native simulators or workers are silently discarded.
8. **Invariant 8 — Offline Baseline Must Always Be Honest:**  
   When platform defaults (e.g., iPhone Dynamic Type / Material 3 defaults) are synthesized without a running native OS runtime, the UI must honestly mark them as **Baseline** (not live device measurements) and upgrade smoothly in place when a real runtime attaches.
9. **Invariant 9 — Dormant & Shadowed Information Is Discoverable Without Clutter:**  
   The default right-pane row stays calm and scannable (showing only the active value + a subtle provenance color/dot + optional compact `+N states` / clamped cue). The full multi-hop override stack, inactive variants, and platform branches expand progressively on demand (click label / provenance popover) — never turning the inspector into a wall of DevTools CSS rules.
10. **Invariant 10 — Zero Platform Hardcoding in Studio Core:**  
    Adding a new target platform (e.g., visionOS, watchOS, Godot, Flutter, or a third-party `custom/*` engine) must plug its platform defaults, inheritance rules, and live runtime property reader into the same universal computed-property & provenance contract without editing Studio's core inspector UI or Paperclip's core parser.
