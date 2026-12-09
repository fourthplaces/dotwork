# Baseline Gap Audit — Paperclip Multi-Target Fallbacks & Native iOS SwiftUI 6 (T53)

> **Purpose:** Factual, line-grounded inventory of what exists today across `paperclip`, `paperclip-native`, `paperclip-html`, `dotwork-server/src/runners/swiftui.rs`, and `libs/swift/` versus what T53 requires. No premature architecture or syntax is proposed here — open architectural calls are listed cleanly at the end for review alongside [`paperclip-multi-target-fallbacks-homework.md`](file:///Users/craig/Developer/fourthplaces/dotwork/docs/paperclip-multi-target-fallbacks-homework.md).

---

## 1. Layer 1 — Token & Capability Fallbacks Audit

| Capability | Current State in `paperclip` / `paperclip-html` | Current State in `paperclip-native` (`swift.rs` / `typography.rs`) | Gap vs. T53 |
|---|---|---|---|
| **OKLCH Colors** | `paperclip/src/tokens_export.rs:85`, `typecheck.rs:1100`, `infer.rs:2365` classify `oklch(...)` as Color; `paperclip-html/src/css.rs:749` passes `oklch` through to CSS. | `swift_color_literal()` (`swift.rs:2987-3006`) **only** parses `HexColor` and `rgb`/`rgba`. Any `oklch(...)` or `color-mix(...)` silently lowers to **`Color.clear`**! | **Critical:** Need accurate OKLCH → sRGB / Display P3 `Color` conversion (with gamut mapping) in `paperclip-native` + token exporter. |
| **Reactive Theming (12×12×Light/Dark + `surfaces.block`)** | CSS custom properties support theme class/attribute overrides; Prism UI's `surfaces.ts:66-81` remaps `color.well`, `color.fill`, `color.field`, `color.borderSubtle`, etc. on `.block`. | Tokens emit as compile-time static constants (`public enum ThemeTokens { public static let ... }`, `swift.rs:386-421`). `compile_swiftui_app()` hardcodes `.preferredColorScheme(.dark)` (`swift.rs:162, 165`). | **Critical:** No `@Environment` theme struct, no Light/Dark + PageColor × Accent dynamic switching, no contextual `surfaces.block` subtree remapping, and hardcoded dark mode in app export. |
| **Glass / System Materials** | `paperclip-html/src/css.rs:4651` duplicates `backdrop-filter` → `-webkit-backdrop-filter`. No `prefers-reduced-transparency` fallback generation. | None. `background` only lowers to `Color`. | Missing semantic material intent (`glass` → iOS 26 `#available` `.glassEffect()` → `.ultraThinMaterial` → Web `backdrop-filter` → reduced-transparency solid). |
| **Continuous Squircle & Concentric Radii** | Prism UI sets `cornerShape: 'squircle'` in StyleX; `paperclip-html` has no `corner-shape` / `superellipse(1.3)` progressive fallback helper. | `swift.rs:1357, 1778, 1798, 1823, 1828` hardcode `RoundedRectangle(cornerRadius: r)` **without** `style: .continuous`. Pill radii (`9999px`) do not emit `Capsule()`. No concentric radius math. | Switch default iOS corner shape to `style: .continuous`, emit `Capsule()` for full/pill radii, add concentric radius & Web `corner-shape: superellipse(1.3)` fallback. |
| **Dynamic Type & Platform Density** | `paperclip-html` emits static `font-size`/`line-height` tokens. No built-in Mobile Web (`17/22`) vs. Desktop Web (`13/16`) semantic role mapping. | `emit_swift_typography_modifiers()` (`swift.rs:2290-2376`) **only** emits fixed `.font(.system(size: ...))` or `.font(.custom(..., size: ...))`. Zero `Font.TextStyle` Dynamic Type or `.monospacedDigit()`. | Map semantic text roles to `Font.TextStyle` (`.largeTitle`..`.caption2`) + design (`.serif`/`.monospaced`) on iOS and responsive Mobile/Desktop scales on Web. |
| **Semantic Icons (SF Symbols ↔ Material)** | HTML uses raw `<img>` / SVG / slots. | `swift.rs:1294-1340` emits `Image(systemName: ...)` when `systemName`/`icon`/`symbol` arg is given, with no cross-target mapping. | Need semantic icon token/intent layer mapping cleanly to SF Symbols on iOS and Material Symbols/SVG on Web with compile-time missing-mapping checks. |
| **Springs & Reduced Motion** | **Strong baseline:** `paperclip-html/src/css.rs:4255-4309` already lowers `spring(duration, bounce)` → CSS `linear(...)` and emits `prefers-reduced-motion: reduce` (`css.rs:3396, 3613`). | **Partial baseline:** `swift.rs:4014-4068` already lowers `spring(duration, bounce)` → `.spring(duration: ..., bounce: ...)`. Missing `@Environment(\.accessibilityReduceMotion)` guard in generated SwiftUI animations. | Wire SwiftUI `accessibilityReduceMotion` guard and ensure interruptible spring bindings work on interactive controls/transitions. |
| **Hairlines & Increased Contrast** | Prism UI uses `edges.contrast` (`@media (prefers-contrast: more)`). `paperclip-html` supports `@media` triggers. | `swift.rs:1800-1831` emits raw `lineWidth: 1` (1pt = 2–3 physical px on Retina), no `@Environment(\.displayScale)` (`1 / displayScale`), no `@Environment(\.colorSchemeContrast)` support. | Add `hairline` (`1 / displayScale`) and `colorSchemeContrast == .increased` support on iOS + `prefers-contrast: more` parity on Web. |

---

## 2. Layer 2 — Shared Component Contracts & Target Fallbacks Audit

| Area | Current State | Gap vs. T53 |
|---|---|---|
| **Document Target Model** | `Document::effective_target()` (`libs/rust/paperclip/src/ast.rs:1016-1024`) assigns each `.pc` file exactly one target (`any`, `html`, `swiftui`, `compose`, `dotwork/*`). | No construct for a **target-agnostic shared component contract** (`prop`s, `variant`s, `slot`s, actions, docco metadata) separate from platform-specialized implementations. |
| **Cross-Target Compatibility** | `infer.rs:732, 767` checks `is_target_compatible(&target, imp_target)` (exact match or `any`), treating other mountable targets as rectangular black-box `<Mount>` surfaces. | No concept of **multi-target component resolution** (importing `FilterSheet` from a kit and resolving `swiftui`, `html/mobile`, or `html/desktop` based on build target + explicit fallback chain). |
| **Accidental HTML → SwiftUI Translation** | `paperclip-native/src/swift.rs:1150, 1513-1531` silently accepts `target html` components and turns any unknown tag (`div`, `article`, `button`, `span`) into `VStack` or `HStack`! | Directly violates T53's core rule (*"never silently translating arbitrary HTML/CSS into fake native views"*). Must be gated behind explicit opt-in fallback policy and surfaced in diagnostics/coverage. |
| **Target Sub-Profiles (Desktop Web vs. Mobile Web)** | `dotwork.toml` (`config.rs:68-101`) supports multiple `[[paperclip.targets]]` entries (`emit`, `out_dir`, `package`), but no fallback chain declaration between targets or sub-profiles. | Need explicit target fallback policy (e.g., `mobile-web` → `html`, while `swiftui` has **no** implicit fallback to `html`). |
| **A2UI Synergy (T54)** | `infer.rs` already computes `InferredComponentInterface` (props, types, variants, slots, docco). | A clean Layer 2 contract makes `contract → A2UI catalog.json` direct and target-neutral. |

---

## 3. Native iOS "Zero-Webbyness" Affordances Audit (`paperclip-native`)

### A. Tags Declared in `schema.rs` That Silently Collapse to `VStack` in `swift.rs`
`libs/rust/paperclip-native/src/schema.rs:20-48` registers **27** SwiftUI element tags, but `libs/rust/paperclip-native/src/swift.rs:1259-1565` only implements **15** of them (`Spacer`, `Divider`, `Image`, `Circle`, `Capsule`, `Rectangle`, `RoundedRectangle`, `ProgressView`, `VStack`, `HStack`, `ZStack`, `Group`, `ScrollView`, `Text`, `DotworkView`).

The remaining **12 schema-registered tags silently fall through to `VStack`** (zero error, zero native control):
- `NavigationStack`
- `List`
- `Button`
- `Toggle`
- `Slider`
- `TextField`
- `AsyncImage`
- `Label`
- `LazyVStack`, `LazyHStack`, `LazyVGrid`, `LazyHGrid`

### B. Essential SwiftUI 6 iOS Affordances Missing From Both `schema.rs` and `swift.rs`
- **Chrome & Presentations:** `TabView` (with `.tabItem` / `Tab`), `NavigationLink`, `.navigationTitle` / `.navigationBarTitleDisplayMode(.large | .inline)`, `.toolbar` / `ToolbarItem`, `.sheet(isPresented:)` with `.presentationDetents([.medium, .large])` & `.presentationDragIndicator`, `.safeAreaInset(edge:)`, `.scrollDismissesKeyboard(.interactively)`, `.refreshable`.
- **Native Controls & Styles:** `Picker` (`.pickerStyle(.segmented | .menu | .inline)`), `Menu`, `Section`, `Form`, `Button` modifiers (`.buttonStyle(.bordered | .borderedProminent | .plain | .borderless)`, `.controlSize`, `.tint`, `role: .destructive`), `List` styles (`.listStyle(.insetGrouped | .plain)`).
- **Tactile & Apple Feel:** `.sensoryFeedback(...)`, `.swipeActions(...)`, `.contextMenu(...)`, `.contentTransition(.numericText())`, `.frame(minWidth: 44, minHeight: 44)` + `.contentShape(Rectangle())` hit-target enforcement, `ScrollView` indicator control (currently hardcoded `showsIndicators: false` at `swift.rs:1559-1561`).

### C. Studio Live-Stream Runner & iOS Simulator Gap (`dotwork-server/src/runners/swiftui.rs`)
1. **macOS AppKit host, not iOS UIKit:** `runners/swiftui.rs:234-250` compiles `swiftui_stream_harness.swift` with `swiftc -framework AppKit -framework SwiftUI ...` into a native **macOS** binary hosting an `NSHostingView` inside an offscreen `NSWindow` (`swiftui_stream_harness.swift:82-85`).
   - Any iOS-only SwiftUI modifier (`.navigationBarTitleDisplayMode`, `.listStyle(.insetGrouped)`, `.toolbarItem(placement: .topBarTrailing)`, `.scrollDismissesKeyboard`) fails to compile under macOS unless wrapped in `#if os(iOS)` (or compiled for iOS Simulator).
2. **`DotworkView` (`DotworkPlayer`) not linked in live-stream harness:** `runners/swiftui.rs:241-249` links only Apple system frameworks, not `DotworkPlayer`. A `.pc` file mounting a `DotworkView` (`AgentThinking`) cannot currently live-stream through `runners/swiftui.rs` without linking `DotworkPlayer` (or providing a Metal-backed host bridge).
3. **Existing native iOS Metal reference:** `libs/swift/Examples/DotworkIOSDemo/` already proves pure-Metal `DotworkView` running on iOS with `.param(...)`, `.role(...)`, `.scene(..., spring: .snappy)`, `.calm(...)` (reduced motion), and native SwiftUI controls (`Picker(.segmented)`, `Slider`, `Toggle`, `Button(.borderedProminent)`).

---

## 4. Layer 3 — Portable Visual Engine Fallbacks Audit

- **What already works:** Dotwork already has the `portable-gpu` Metal + WebGPU + WebGL2 execution stack (`DotworkPortableGpuRenderer` on Apple Metal, `@dotwork/render-host/gpu` on Web) and `DotworkView` cross-target mounting in `swift.rs:1148-1178`.
- **What is missing for T53:**
  - Formal fallback declaration & static/SVG/reduced-motion tier for engines (`Metal → WebGPU → WebGL2 → SVG/calm`) when WebGPU/WebGL2 is unavailable or `prefers-reduced-motion` is active.
  - Automatic reactive token role binding from the active SwiftUI `@Environment` / Web theme into `DotworkView.role(...)` (so switching Prism UI's 12×12 OKLCH theme retints `AgentThinking` live without manual string-hex plumbing).
  - Evaluation of Prism UI's 3 candidate engines (`Marker/shapes.ts`, GPU chart marks `dotGL`/`heatmapGL`/`streamGL`, `Constellation/layoutGraph.ts`) against Dotwork's custom engine spec (`docs/ENGINE_SPEC.md`) — note that local sibling repos currently have Prism UI `v0.141.0` (`unplug`), which contains `Marker/shapes.ts`, while `v0.178.0`'s `roots.json`, `dotGL`/`heatmapGL`/`streamGL`, `Constellation/layoutGraph.ts`, `AgentThinking`, and the Expo/RSD Phone Template (**Feed**, **Story**, **Filters**, **Ask**) are not yet present in this local machine's checkout.

---

## 5. Open Architectural Calls to Settle Before Design & Prototyping

These are the exact decision points named in T53's *Done when* criteria, surfaced for alignment before we write the minimal Occam's-razor design:

1. **Shared Component Contract Representation (Layer 2):**
   - Should contracts be first-class declarations inside untargeted `.pc` files (e.g., a contract block in `target any` implemented by `target swiftui` / `target html` files), or file/convention-paired across target directories (`kit/contracts/`, `kit/ios/`, `kit/web/`)?
2. **OKLCH `roots.json` → `tokens.pc` Flow (Layer 1):**
   - Should Paperclip accept raw `oklch(L C H)` directly in `tokens.pc` (generated from Prism UI's `roots.json` by a small generator/importer) and convert to Display P3/sRGB at compile time for SwiftUI, or should `tokens.pc` carry pre-resolved P3/hex pairs alongside semantic intent?
3. **`surfaces.block` & 12×12 Theme in SwiftUI `@Environment`:**
   - Should `paperclip-native` emit a reactive `EnvironmentValues` theme struct (with a `.surface(.block)` / scoped environment modifier that remaps `well`/`fill`/`field`/`borderSubtle` identically to Prism UI's `surfaces.block`) as the default for themeable token files, or opt-in via a token/theme construct?
4. **Fallback Policy Strictness & Studio Preview Strategy:**
   - Confirm strict default: `mobile-web → html` allowed via explicit target fallback chain; `swiftui` **never** silently falls back to `html` (hard compile diagnostic unless explicitly opted into a portable primitive/stub).
   - For the iOS proof point in Studio: should we keep macOS `runners/swiftui.rs` compiling with `#if os(iOS)` guards for instant Studio live-streaming *and* add a clean `xcrun simctl` / Xcode iOS Simulator target (`DotworkIOSDemo` / Prism Phone prototype) for 100% authentic iOS Simulator verification, or also build an iOS Simulator stream backend in `runners/`?
