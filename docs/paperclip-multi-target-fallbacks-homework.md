# Design Homework — Paperclip Multi-Target Platform Fallbacks & Native iOS "Zero-Webbyness" Affordances (T53)

> **Status:** Design Homework (Pre-Architecture — **zero premature syntax, AST schemas, or implementation picks**).
> **Ticket:** T53 — *Paperclip Multi-Target Platform Fallbacks & Native iOS "Zero-Webbyness" Affordances (Prism UI Proof Point)*
> **Scope:** Defining the user-visible requirements, workflows, edge cases, and invariants for a **Shared Contract + Platform Specialization + Progressive Capability Fallback** model in Paperclip, proven against Prism UI on **Native iOS (SwiftUI 6)** alongside **Desktop Web & Mobile Web**.

---

## 1. Problem & Non-Goals

### The Real User Job
Teams building a real product UI kit (like **Prism UI**) across **Native iOS**, **Mobile Web**, and **Desktop Web** currently get trapped between two bad extremes:

1. **The "Write Once, Feel Bad Everywhere" trap (WebView / React Strict DOM / Lowest-Common-Denominator translation):**
   - Translating web layouts (`div`, CSS flexbox, custom-drawn checkboxes, fake top bars, fixed pixel fonts) directly into native iOS produces apps that *look* roughly like screenshots of a web app — and *feel* unmistakably wrong the instant a user touches them: wrong corner curves, no collapsing large navigation titles, fake tab bars without system translucency or haptics, buttons that don't respond with native highlight/press physics, sheets that don't pull interactively or snap to detents, text that ignores iOS Dynamic Type, and lists that lack native inset-grouped ergonomics and swipe actions.
2. **The "Rewrite Everything Twice and Watch It Drift" trap (Disconnected UI kits):**
   - Hand-authoring an independent SwiftUI library alongside a React/Web library lets iOS feel native, but design tokens, semantic color systems (e.g., Prism UI's 12 Page Colors × 12 Accents × Light/Dark + contextual `block` surface remapping), component prop/variant contracts, slot structures, and custom visual/GPU engines immediately drift apart. Designers can no longer edit once in Studio and trust that iOS and Web still speak the same product language.

The job is straightforward: **a UI kit author and product engineer must be able to define one shared product contract, one shared semantic token & theme system, and one portable visual engine library — while shipping an unapologetically native iOS experience (zero webbyness, zero WebView) alongside full-power Desktop Web and Mobile Web, with explicit, predictable, inspectable fallbacks whenever a platform or OS version lacks a capability.**

### Explicit Non-Goals (v1)
- **No silent HTML/CSS → fake-native auto-translation:** Paperclip must *never* silently take an arbitrary web component tree (`div`, `span`, CSS grid, hover menus) and pretend it is a native iOS screen. When a native implementation does not exist, fallback behavior must be explicit, opt-in, and visible to the author.
- **No WebView or React Strict DOM runtime inside native iOS:** Native iOS output must be real compiled SwiftUI (with pure Metal for embedded Dotwork visual engines), with zero hidden browser engines.
- **No lowest-common-denominator API ceiling:** Native iOS must not be stripped of iOS-specific chrome (`NavigationStack`, `.sheet` detents, `.sensoryFeedback`, SF Symbols, Dynamic Type, Liquid Glass / system materials) just because Web doesn't have them; Desktop Web must not lose keyboard focus fills, hover states, dense `13/16` desktop typography, or rich popovers just because iOS is touch-first.
- **No full-parity Android/Compose proof point in T53 v1:** Everything designed here must remain cleanly target-agnostic so Jetpack Compose (and future targets) fit naturally, but the T53 benchmark proof point focuses on **Native iOS (SwiftUI 6) + Desktop Web + Mobile Web**.
- **No app business logic, networking, or routing framework inside `.pc`:** Navigation state, data fetching, search filtering, and live agent streaming remain owned by host app code / companion controllers; Paperclip owns contracts, tokens, layouts, native affordances, visual states, and motion.
- **No breaking existing `.pc` files:** Existing single-target HTML, SwiftUI, Compose, Skin, and Brushwork `.pc` files must keep compiling identically without opt-in.

---

## 2. Required User Affordances

Every capability below is phrased in plain author/designer/end-user terms, organized across the three fallback layers plus native iOS feel and Studio workflow.

### Layer 1 — Semantic Token & Progressive Capability Fallbacks
1. **Material & Translucency Fallbacks (`glass` / elevated surfaces):**
   - An author expresses a surface's *semantic material intent* (e.g., floating chrome glass, translucent bar, elevated overlay, flat block) rather than hardcoding one OS API.
   - Each target resolves the highest supported tier automatically, degrading gracefully down an explicit chain:
     - **iOS 26+:** Native Liquid Glass effect.
     - **iOS 17–18 / older Apple OS:** Native system blur material (e.g., ultra-thin / regular material).
     - **Modern Web:** Translucent backdrop blur with tinted fill.
     - **Reduced Transparency (iOS Accessibility or Web `prefers-reduced-transparency`) / Unsupported browsers:** High-legibility opaque solid surface with hairline edge.
2. **Corner Geometry Fallbacks (Continuous Squircle, Pill/Capsule, Concentric Radii):**
   - Authors express continuous Apple-style corners once, and each target renders the best curve it supports:
     - **iOS:** Native continuous rounded rectangle (`continuous` curve), true capsule for pill shapes, and concentric inner/outer radius pairing (e.g., a button nested inside a padded card/sheet automatically derives `outerRadius - padding` so corners stay optically parallel).
     - **Supporting Web browsers (e.g., Chrome with `corner-shape`):** Superellipse / squircle curve.
     - **Other Web browsers:** Standard circular `border-radius` (never broken, never clipped weirdly).
3. **Adaptive Typography & Density Across Platforms:**
   - Authors reference semantic text roles (`largeTitle`, `title1`, `title2`, `title3`, `headline`, `body`, `callout`, `subheadline`, `footnote`, `caption`, `prose`, `mono`).
   - On **iOS**, text roles bind to real Dynamic Type text styles so user Accessibility text-size preferences scale naturally (including optional tabular numerals for counters/timers and serif/mono design intent).
   - On **Mobile Web**, text roles resolve to comfortable mobile reading sizes (e.g., `17px / 22px` body to match iOS rhythm and avoid Safari input zoom).
   - On **Desktop Web**, text roles resolve to information-dense desktop sizes (e.g., `13px–14px` UI body).
4. **Semantic Iconography Fallbacks:**
   - Authors reference a semantic icon intent (e.g., `search`, `filter`, `share`, `bookmark`, `sparkles`, `close`, `chevronRight`) once in contracts/tokens.
   - **iOS** resolves to native SF Symbols (respecting weight, scale, rendering mode, and Dynamic Type scaling).
   - **Web** resolves to Material Symbols / bundled SVG icons with matching optical weight and size.
   - If a custom icon has no platform symbol equivalent, authors can explicitly supply a shared vector fallback — and missing icon mappings are caught at build/lint time, never silently rendered as a blank box or raw string.
5. **Physical Motion & Reduced-Motion Fallbacks:**
   - Authors declare spring motion once using perceptual `(duration, bounce)` parameters.
   - **iOS** runs real interruptible native SwiftUI spring physics (re-targeting mid-flight without teleporting or restarting from zero).
   - **Web** runs matched CSS spring curves (with graceful easing fallback where unsupported).
   - **Reduced Motion (iOS `accessibilityReduceMotion` / Web `prefers-reduced-motion: reduce`):** Automatically softens or disables spatial travel while preserving instant/cross-fade state feedback.
6. **Perceptual Color System (OKLCH) & Multi-Axis Reactive Theming:**
   - Authors can author or ingest Prism UI's full perceptual OKLCH palette model (**12 Page Colors × 12 Accents × Light/Dark**) from a single canonical source so iOS and Web display perceptually matched colors (including Display P3 / wide-gamut fidelity on Apple displays and sRGB gamut clamping where needed).
   - Switching Page Color, Accent, or Light/Dark mode at runtime updates the entire view hierarchy reactively — **including** embedded GPU visual engines (`DotworkView`) — without restarting the app or recompiling.
7. **Contextual Surface Remapping (`surfaces.block` & Surface Levels):**
   - Placing any child component (a text field, secondary button, segmented track, hairline divider, or pill) inside an elevated/attached block surface automatically remaps its semantic fills, wells, borders, and field colors (for example, fields turning crisp white inside a warm gray block in Light mode, while keeping distinct contrast steps in Dark mode).
   - This contextual remapping works identically on **Web** and **Native iOS** without forcing every leaf component to accept an `onBlock: Bool` prop.
8. **Accessibility & Contrast Fallbacks:**
   - When the user enables **Increase Contrast** (iOS or Web `prefers-contrast: more`), fill-only surfaces (blocks, wells, modals, tracks) automatically gain crisp hairline contrast edges.
   - Hairline borders render as true physical 1-pixel lines on Retina displays (`1 / displayScale` on iOS) rather than blurry 1pt–2px strokes.

---

### Layer 2 — Shared Component Contracts, Platform Specializations & Explicit Fallback Policy
9. **One Typed Component Contract Shared Across Targets:**
   - A UI kit author can declare a component's public contract in one place: its typed `prop`s, mutually exclusive & boolean `variant`s, named `slot`s, semantic actions/callbacks, token dependencies, and inspector metadata.
   - Every target implementation (`iOS SwiftUI`, `Desktop Web`, `Mobile Web`, and future `Compose`) is statically checked against that contract so props, variants, and slots can never drift silently across platforms.
   - That same contract is clean, self-contained, and target-free so downstream tooling (Studio Inspector, docs, LLM catalogs like A2UI `catalog.json`) can consume one authoritative definition.
10. **Platform-Specialized Implementations Without Compromise:**
    - For a given contract (e.g., `FilterSheet`, `StoryScreen`, `ActionButton`, `SegmentedControl`, `FeedHeader`), authors can provide genuinely distinct platform implementations:
      - **iOS (`swiftui`):** Uses real `NavigationStack` with collapsing large title, native `.sheet` with detents, native `List(.insetGrouped)`, native `Picker(.segmented)`, native `Menu`, haptics, and swipe actions.
      - **Desktop Web (`html` desktop):** Uses sticky header, keyboard-navigable popover/dialog, hover highlights, dense table/card spacing, and focus fills.
      - **Mobile Web (`html` mobile):** Uses touch-sized `44px` targets, bottom-drawer sheet ergonomics, mobile typography scale, and safe-area padding.
11. **Explicit, Auditable Fallback Chain (Never Accidental):**
    - When a team requests a build or preview for target `T` (say `mobile-web`, or `ios`, or `compose`) and a component has not yet specialized for `T`:
      - **Web sub-targets** (e.g., `mobile-web` → `desktop-web` / `html`) can explicitly declare a fallback chain so Mobile Web inherits Desktop Web's implementation (with Mobile Web tokens/density applied) until a mobile-specific specialization is written.
      - **Cross-paradigm boundaries** (`html` ↔ `swiftui`) **never** silently fall back by translating arbitrary DOM nodes into fake `VStack`s. Either:
        - the build fails with a crisp, actionable diagnostic naming the missing target implementation and exact contract to satisfy, **or**
        - the author has *explicitly* opted a specific pure-layout/primitive contract into a portable fallback mode (or an explicit placeholder/stub during early prototyping) that is visibly badged in Studio and diagnostics.
    - At any moment, an author can inspect **coverage**: which kit components have native iOS implementations, which have specialized Mobile Web implementations, which are inheriting a fallback, and which are missing.

---

### Layer 3 — Portable Visual Engine Fallbacks
12. **Graceful Renderer Degradation for Custom Visual & Geometry Engines:**
    - Custom visual engines embedded inside UI kit components (such as Prism UI's `AgentThinking` ambient visual, `Marker` procedural shapes, GPU chart marks like `dotGL`/`heatmapGL`/`streamGL`, and `Constellation` force/graph layouts) declare a clean fallback ladder across runtimes:
      - **Apple Native:** Pure Metal (`DotworkView`) — zero WebView.
      - **Modern Web:** WebGPU.
      - **Broader Web:** WebGL2.
      - **Constrained / Headless / SSR / Reduced-Motion:** Crisp SVG or Canvas2D static/calm representation (never a black box, crash, or blank hole).
13. **Live Semantic Token Tinting Across Engine Boundaries:**
    - When the host screen's active theme changes (Page Color, Accent, Light/Dark, or entering a `block` surface), embedded visual engines receive updated semantic colors automatically so an `AgentThinking` shader or `Marker` shape always looks native to the active Prism palette on both iOS and Web.

---

### Native iOS "Zero-Webbyness" Affordances
14. **Real Navigation, Chrome, and Presentations:**
    - Screens compose real iOS navigation chrome: `NavigationStack` with collapsing large titles, inline transition on scroll, trailing/leading toolbar items, native back swipe gestures, `TabView` bottom tabs (with system material / Liquid Glass bar), native `.sheet` presentations with configurable detents (`.medium`, `.large`) and drag indicators, `.safeAreaInset` for floating composers/action bars (like **Ask**), interactive keyboard dismissal while scrolling, and native pull-to-refresh.
15. **Real Native Controls (Configured, Never Redrawn):**
    - Interactive elements compile to real SwiftUI controls styled via native modifiers — not tap-gesture rectangles disguised as buttons:
      - `Button` with native button styles (`bordered`, `borderedProminent`, `plain`, `borderless`), control sizes, semantic roles (`.destructive`, `.cancel`), and theme tinting.
      - `Toggle` (native iOS switch), `Slider`, `Picker` (`.segmented`, `.menu`, `.inline`), `Menu` (native pull-down menu), `TextField` / `TextEditor` (native cursor, selection loupe, keyboard accessory), and `List` (`.insetGrouped` / `.plain` with native disclosure chevrons and separators).
16. **Apple Tactile Polish & Micro-Interactions:**
    - Native `.sensoryFeedback` haptics on key interactions (filter toggle, bookmark, sheet detent/confirm, pull-to-refresh).
    - Native `.swipeActions` on feed/list rows (e.g., bookmark, mute/hide) and `.contextMenu` on long-press with native preview lift.
    - Numeric value transitions (`.contentTransition(.numericText())`) for live counts, filter badges, and metrics.
    - Minimum `44×44pt` touch hit targets enforced on every interactive control without distorting visual icon size.
17. **Honest Studio Live Preview & Real iOS Simulator Parity:**
    - Designers and engineers can iterate live on Prism UI `.pc` screens in Dotwork Studio *and* launch/verify the exact same compiled SwiftUI 6 code in a real **iOS Simulator** (so iOS-only chrome like `.insetGrouped`, collapsing large nav titles, detented `.sheet`s, and pure-Metal `DotworkView` are verified on real iOS, not only approximated on macOS AppKit).
    - Where Studio's macOS live-stream runner previews an iOS screen, any iOS-only modifier degrades cleanly without failing compilation and clearly indicates when the user is viewing a macOS-hosted preview vs. real iOS Simulator.

---

## 3. End-to-End User Flows

### Flow 1 — Authoring a Shared Prism UI Component for iOS + Desktop Web + Mobile Web
1. Kit author defines a shared contract for `FilterChip` (props: `label`, `count`, `icon`; variants: `selected`, `size = sm | md`; action: `onToggle`) referencing shared semantic tokens (`color.fill`, `color.accentTint`, `color.accentInk`, `radius.full`, `text.footnote`).
2. Author creates the **Web (`html`)** implementation: button with `:hover`, keyboard focus fill, Material Symbol icon, `corner-shape: squircle` / capsule fallback, and CSS spring press curve.
3. Author creates the **Native iOS (`swiftui`)** implementation: real SwiftUI `Button` with `.buttonStyle(.plain)`, `Capsule()` continuous clip, `44pt` accessible hit target, SF Symbol mapped from the semantic `icon` token, `.contentTransition(.numericText())` on `count`, `.sensoryFeedback(.selection, trigger: selected)`, and `.spring(duration: 0.28, bounce: 0.15)`.
4. Author adds a new prop `disabled: bool = false` to the shared contract.
5. Both implementations are immediately checked: any implementation that hasn't wired or acknowledged the updated contract gets an instant compile/LSP diagnostic; neither target silently drops the prop.
6. **Recovery path:** If the author tries to import the Web-only `FilterChip` directly into an iOS screen before the iOS specialization exists, the compiler refuses to fake-translate it and tells the author which contract is missing its `swiftui` implementation (with a quick-scaffold path).

### Flow 2 — Switching Prism UI Themes (12 Page Colors × 12 Accents × Light/Dark) & Nesting Inside `surfaces.block`
1. User opens the Prism UI Phone Template (**Feed**, **Story**, **Filters**, **Ask**) in iOS Simulator (and side-by-side on Web).
2. User opens theme controls and switches Page Color (e.g., Warm Stone → Sage Paper → Midnight Ink), Accent (e.g., Amber → Cobalt → Plum), and toggles Light ↔ Dark.
3. Every screen, native navigation tint, button tint, hairline border, and embedded pure-Metal `DotworkView` (`AgentThinking`) transitions immediately with zero flicker and perceptually identical OKLCH color relationships across iOS and Web.
4. Inside the **Story** screen, a search/note `TextField` and secondary `Button` sit inside a `Card` using `surfaces.block`.
5. Without passing any manual `onBlock` prop to `TextField` or `Button`, the `TextField` automatically switches to `blockField` (crisp lifted fill in Light mode) and the `Button` switches to `blockFill`, matching Prism UI's surface elevation rules on both iOS and Web.
6. **Recovery path:** If a developer nests a `well` inside a `block` (or a `block` inside a `modal`), the contextual surface environment overrides cleanly to the innermost surface's remapped tokens and restores cleanly outside its subtree.

### Flow 3 — Using the Native iOS Phone Template (1:1 Benchmark Against Expo/RSD)
1. **Feed:** User scrolls a native `NavigationStack` + `List`/lazy feed with a collapsing large title ("Feed"), pulls down to trigger native `.refreshable`, swipes a story row left/right for native `.swipeActions` (Save / Dismiss), and long-presses a card for a native `.contextMenu`.
2. **Filters:** User taps the toolbar filter button; a native `.sheet` glides up to `.medium` detent with a native drag indicator, `.insetGrouped` filter sections, native `Toggle` switches, a native `.segmented` `Picker` for sort order, and a native `Slider` — triggering subtle `.sensoryFeedback` haptics and updating the active filter count badge with `.contentTransition(.numericText())`.
3. **Story:** User taps a feed item; native `NavigationStack` push transition slides in the Story screen with interactive edge-swipe back, readable Dynamic Type prose typography, continuous squircle callout blocks (`surfaces.block`), and a native toolbar share/bookmark `Menu`.
4. **Ask:** User switches to the **Ask** tab in the native `TabView`; a floating glass/material composer pinned via `.safeAreaInset(edge: .bottom)` rises smoothly with the keyboard, scrolling the conversation interactively dismisses the keyboard (`.scrollDismissesKeyboard(.interactively)`), and while the agent responds, an embedded pure-Metal `DotworkView` (`AgentThinking`) animates smoothly tinted by the active Prism OKLCH accent & ground tokens.
5. **Web Parity:** Opening the exact same shared contracts and token set on **Mobile Web** and **Desktop Web** renders a clean, idiomatic web experience (real HTML buttons/inputs, bottom sheet / popover modal, responsive typography, WebGPU/WebGL2/SVG fallback for `AgentThinking`) with zero iOS-only errors leaking into the web build.

### Flow 4 — Progressive Capability Degradation (Accessibility & Older OS/Browser)
1. User enables **Reduce Transparency** and **Increase Contrast** in iOS Accessibility Settings (or OS preferences on Web).
2. Floating `glass` bars and toolbars drop translucency cleanly to high-contrast opaque fills, and `surfaces.block` cards automatically gain a crisp `1 / displayScale` hairline border (`borderStrong`).
3. User bumps **Dynamic Type** to Accessibility Extra Large (`AX2`): headings and body text scale smoothly, row layouts wrap/reflow instead of clipping text off-screen, and SF Symbols scale proportionally.
4. User enables **Reduce Motion**: spring bounces settle to calm cross-fades, and the embedded `AgentThinking` Metal/WebGL visual switches automatically to its calm/reduced-motion state.
5. **Recovery path:** Opening the Web version in a browser without `corner-shape: superellipse` or without WebGPU silently steps down to standard `border-radius` and WebGL2 (or SVG), keeping layout geometry and visual hierarchy intact.

### Flow 5 — Studio Live Authoring → iOS Simulator Verification
1. Designer edits a Prism UI token (`radius.md`, `space.s4`, or a Page Color root) or adjusts a component layout in Dotwork Studio.
2. Both the Web preview and the SwiftUI live preview update immediately on the Studio Stage, with bounding-box selection working on SwiftUI nodes.
3. When the designer wants to feel true iOS scroll physics, sheet detents, keyboard dismissal, and native Metal `DotworkView` rendering, they run/update the iOS Simulator build from the exact same `.pc` source with zero manual edits to generated Swift files.

---

## 4. Adversarial & Edge Scenarios

1. **Silent Fake-Native Regression Trap:**
   - A developer imports a complex Desktop Web component (`DataTable` using CSS Grid, `:hover` tooltips, sticky columns) into a `target swiftui` screen.
   - If the compiler falls back to turning every `div` into a `VStack`, it compiles "successfully" while shipping a broken, unscrollable, un-idiomatic mess on iOS. The system must block this by default and surface a clear missing-target diagnostic.
2. **Contract Drift Between Target Implementations:**
   - The `html` implementation adds a new variant value (`size = xs | sm | md | lg`) or renames a slot (`leading` → `icon`), while the `swiftui` implementation still expects the old contract.
   - Without a single authoritative contract check, one platform silently stops compiling downstream or silently ignores caller arguments.
3. **iOS-Only Modifiers Breaking macOS Studio Live Streaming (`runners/swiftui.rs`):**
   - A `target swiftui` screen uses `.navigationBarTitleDisplayMode(.large)`, `.listStyle(.insetGrouped)`, `.toolbarItem(placement: .topBarTrailing)`, or `.scrollDismissesKeyboard(.interactively)`.
   - Dotwork Studio's live stream harness currently compiles against macOS AppKit, where those symbols do not exist. Without clean platform-conditional handling or an iOS Simulator runner path, every real iOS screen fails to preview in Studio!
4. **Embedded `DotworkView` in Studio SwiftUI Live Stream vs. iOS App Build:**
   - A Prism UI screen embeds `AgentThinking` (`DotworkView`).
   - In the Xcode / iOS Simulator app, `DotworkPlayer` links and renders pure Metal; in a standalone `swiftc` live-stream compile that doesn't link `DotworkPlayer`, compiling fails unless the runner links `DotworkPlayer` or provides a clean preview bridge.
5. **OKLCH Wide-Gamut Colors on sRGB vs. Display P3 Devices:**
   - Prism UI's 12 Page Colors × 12 Accents are authored in OKLCH; some saturated accents fall inside Display P3 on iPhone but outside sRGB on older displays/browsers.
   - Naive hex-only parsing silently drops `oklch(...)` to transparent (`Color.clear` — which actually happens today in `paperclip-native`!), while naive unclamped RGB conversion produces harsh channel clipping and hue shifts.
6. **Deeply Nested Contextual Surfaces (`ground` → `block` → `well` → `modal` → `block`):**
   - A `TextField` sits inside a `block` inside a `.sheet` (`modal`), while a sibling `SegmentedControl` sits directly on `ground`.
   - On iOS, `.sheet` creates a new presentation hierarchy; if surface/theme `@Environment` values don't propagate cleanly into `.sheet` and `.popover` content closures, the sheet suddenly flashes the wrong Page Color or loses `surfaces.block` remapping!
7. **Dynamic Type Scaling Overflowing Fixed-Height Controls & Horizontal Rows:**
   - A card header puts a title, metadata badge, and trailing action button in an `HStack` with a hardcoded `height: 44px` copied from Web.
   - At iOS Dynamic Type `AX3`, text truncates to `"F..."` or clips vertically. Native iOS layouts must use `minHeight` (not rigid `height`) and allow graceful wrapping/stacking under large text sizes.
8. **Missing Icon Mapping Across SF Symbols ↔ Material Symbols:**
   - An author uses an iOS-specific SF Symbol name (e.g., `"figure.run.circle.fill"`) directly inside a shared contract prop, and then renders that contract on Web (or uses a Material icon name on iOS).
   - Without a semantic icon layer (plus explicit per-target mapping and compile-time validation), the other platform renders a broken glyph or blank space.
9. **Continuous Squircle Concentricity Mismatch:**
   - A sheet has `radius.xl` (`28pt`) and `space.s4` (`16pt`) inner padding containing a button. Hardcoding `radius.md` (`14pt`) instead of concentric `28 - 16 = 12pt` creates an awkward pinched corner on iOS.
   - Conversely, if padding exceeds outer radius (`outerRadius - padding <= 0`), naive subtraction produces a negative corner radius (crashing or glitching rendering) instead of clamping cleanly to a minimum radius.
10. **iOS 26 Liquid Glass vs. iOS 17/18 Availability Gates:**
    - Generated Swift code that calls iOS 26 APIs (`.glassEffect()`) unconditionally fails to compile or crashes on iOS 17/18 deployment targets.
    - Every progressive OS capability must emit valid `#available` / fallback branches so a single generated Swift source compiles cleanly on both Xcode 16 (iOS 17/18) and Xcode 26 (iOS 26+).
11. **Desktop Web vs. Mobile Web Divergence Inside One Web Bundle:**
    - A single web app serves both Desktop Web (pointer + hover + dense `13/16` scale) and Mobile Web (coarse touch + `44px` targets + `17/22` body + bottom-sheet ergonomics).
    - If Mobile Web and Desktop Web require mutually exclusive builds with incompatible CSS classes, responsive web apps break when a user resizes a window or switches between tablet split-view and full screen.
12. **Visual Engine Runtime Failure (Lost WebGL Context / No WebGPU / Headless CI):**
    - A user's browser disables WebGPU or loses WebGL context on background tab resume, or a visual snapshot test runs headless.
    - Embedded engines (`AgentThinking`, `Marker`, `Constellation`, chart marks) must step down automatically to the next healthy renderer or static SVG fallback without crashing the surrounding UI tree or leaving a blank rectangle.
13. **Hit Target vs. Visual Bounds Mismatch in Studio Selection:**
    - A `20×20pt` icon button expands its iOS tap target to `44×44pt` for Apple HIG compliance.
    - Tapping anywhere in the `44×44pt` region must trigger the button on iOS, while Studio's Inspector/selection overlay still reports clear, predictable bounds without making layout alignment look shifted.
14. **Exported App Forcing Dark Mode Over User Preference:**
    - If exported iOS apps hardcode `.preferredColorScheme(.dark)` (as `compile_swiftui_app` currently does), Light/Dark mode testing and system appearance switching break completely.

---

## 5. Behavioral Quirks & Invariants

These are hard "must never happen" rules that any eventual architecture must uphold:

1. **Zero silent fake-native fallback:** Compiling or importing a `target html` component into `target swiftui` must **never** silently turn arbitrary DOM tags into `VStack`/`HStack`. Cross-paradigm fallbacks must be explicitly opted in and visibly surfaced; otherwise the compiler emits a clear, actionable diagnostic.
2. **Zero silent color or token drops:** Any valid color expression in shared tokens (including `oklch(...)`, `color-mix(...)`, hex, `rgb`/`rgba`) must resolve accurately on every supported target (with proper gamut mapping on sRGB targets) — **never** silently collapsing to `Color.clear` or `transparent`.
3. **Zero dead schema tags:** Every element tag declared in a target's schema (e.g., `NavigationStack`, `List`, `Button`, `Toggle`, `Slider`, `TextField`, `Label`, `AsyncImage`, `TabView`, `Picker`, `Menu`) must have real, idiomatic code generation in that target's compiler — never quietly falling through to a generic container.
4. **Native controls are configured, never redrawn:** On iOS, interactive primitives (`Button`, `Toggle`, `Slider`, `Picker`, `Menu`, `TextField`, `List`, `NavigationStack`, `TabView`, `.sheet`) must lower to genuine SwiftUI controls so Apple accessibility (VoiceOver, Switch Control, Dynamic Type, keyboard navigation), haptics, highlight physics, and OS updates (like iOS 26 Liquid Glass) work automatically.
5. **Single source of truth for component contracts:** Props, variants, slots, and actions for a multi-target component are declared once; any mismatch in a platform implementation is a compile-time error, never a silent runtime surprise.
6. **Reactive environment theming across presentation boundaries:** Changing Page Color, Accent, Light/Dark mode, or entering a contextual surface (`surfaces.block`) must propagate live through the entire SwiftUI view tree — including `.sheet` / `.popover` presentations and embedded `DotworkView` Metal surfaces — with zero static-constant lock-in.
7. **Apple geometry & accessibility by default on iOS:**
   - Rounded corners use `.continuous` curvature by default; pills use `Capsule()`.
   - Hairlines scale with display scale (`1 / displayScale`).
   - Semantic text roles bind to Dynamic Type `Font.TextStyle` (never freezing user accessibility text sizes unless explicitly marked fixed-size).
   - Interactive controls meet `44×44pt` minimum hit targets.
   - Reduced Motion, Reduced Transparency, and Increased Contrast are honored automatically across all three layers.
8. **Fallback chains are ordered, finite, and inspectable:** Every Layer 1 capability fallback, Layer 2 target fallback, and Layer 3 renderer fallback has a deterministic, acyclic resolution order that both the compiler and Studio can display to the user ("Active: Metal · Fallbacks: WebGPU → WebGL2 → SVG").
9. **Web ergonomics never degraded by iOS support (and vice versa):** Authoring for iOS must never force Web to give up hover states, focus fills, dense desktop typography, or zero-cascade CSS; authoring for Web must never force iOS into fixed pixel fonts, circular corners, or fake navigation bars.
10. **Deployment-target safe codegen:** Generated Swift code must compile cleanly with zero warnings under Swift 6 strict concurrency (`Sendable`) across supported Apple deployment targets (gating iOS 26+ APIs cleanly behind availability checks, and gating iOS-only modifiers cleanly when previewed in macOS hosts).
11. **Zero runtime bloat in consumer players (Architectural Wall preserved):** All contract checking, fallback resolution, and target specialization happen at compile/authoring time. `dotwork-runtime` stays pure/zero-I/O, `paperclip` stays free of `dotwork-*` dependencies, and consumer apps ship only the code for their target platform.
