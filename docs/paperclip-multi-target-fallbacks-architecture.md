# Architecture — Paperclip Multi-Target Platform Fallbacks & Native iOS SwiftUI 6 (T53)

> **Status:** Approved Design (follows [`paperclip-multi-target-fallbacks-homework.md`](file:///Users/craig/Developer/fourthplaces/dotwork/docs/paperclip-multi-target-fallbacks-homework.md) & [`paperclip-native-ios-gap-audit.md`](file:///Users/craig/Developer/fourthplaces/dotwork/docs/paperclip-native-ios-gap-audit.md)).
> **Core Principle:** **Shared Contract + Platform Specialization + Progressive Capability Fallback** using the smallest possible set of primitives — zero silent HTML→fake-native translation, zero WebView on iOS, zero breaking changes to existing `.pc` files.

---

## 1. The Five Minimal Primitives

### Primitive 1 — Shared `public type ...Props` + `implements` + Explicit Fallback Policy (Layer 2)

Zero new top-level keywords! In an untargeted `.pc` file (`target any`), authors declare a typed, target-free component prop interface using Paperclip's existing `public type` record syntax (with `slot` as a primitive type for child slots):

```pc
public type FilterChipProps = {
  label: string,
  count?: int,
  icon?: string,
  selected?: bool,
  size?: "sm" | "md",
  trailing?: slot,
}
```

Target-specialized `.pc` files declare conformance explicitly with `implements`:

```pc
target swiftui
import "../props.pc" as api

public component FilterChip implements api.FilterChipProps {
  prop label: string = "All"
  prop count?: int
  prop icon?: string
  variant selected
  variant size = sm | md
  render Button root(buttonStyle: "plain") { ... }
}
```

- **AST & Parser (`libs/rust/paperclip`):**
  - Zero new top-level keywords: reuses existing `TypeDecl` (`public type FooProps = { ... }`) + adds `PrimitiveType::Slot` (`slot` field type) and `ComponentDecl::implements: Option<RefPath>`.
  - `Document::effective_target()` remains `"any"` when a file contains only `token` / `type` / `variant` / `token variant` declarations (pure untargeted library, importable by every target and directly exportable to A2UI `catalog.json`).
- **Compile-Time Conformance (`paperclip/src/schema.rs`):**
  - Resolves `implements <RefPath>` to a public record `TypeDecl` (`pc.contract_not_found`, `pc.contract_not_record`).
  - Verifies every record field against the implementing component: `slot` fields require a matching `slot <name>` (`pc.contract_missing_slot`), `bool` fields match either a boolean `variant` or `prop: bool`, string literal unions (`"sm" | "md"`) match either an exclusive `variant size = sm | md` or a typed `prop` (`pc.contract_variant_mismatch`), and all other fields match a typed `prop` with matching optionality and type (`pc.contract_missing_prop`, `pc.contract_prop_mismatch`).
- **Explicit Fallback Policy (`paperclip/src/config.rs` + `paperclip::fallback`):**
  - `TargetEmitConfig` adds `fallback: Vec<String>` (e.g., `mobile-web` declares `fallback = ["html"]`; `swiftui` defaults to `[]`).
  - `check_contract_coverage(graph, targets)` reports every component interface's status per target (`Implemented`, `InheritedFallback { from }`, `ForbiddenFallback`, or `Missing`) and forbids implicit cross-paradigm `html` → `swiftui` fallbacks.
  - Inside `paperclip-native`, `SwiftUiOptions::strict_native` (and `target swiftui` files) rejects raw HTML tags rather than silently turning them into `VStack`.

---

### Primitive 2 — OKLCH Color Engine + Reactive `@Environment` Theming & `surfaces.block` (Layer 1)

Paperclip **already** has `public variant`, `token variant <combo> { ... }`, and `oklch(...)` token classification. Rather than inventing a second theme language, we lower those exact primitives honestly to SwiftUI:

1. **OKLCH → Display P3 / sRGB Compiler Math (`paperclip-native/src/color.rs`):**
   - Parses `oklch(L C H)` and `oklch(L C H / A)` (supporting `%` or `0..1` lightness, unitless/`deg`/`rad`/`turn` hue, `%` or `0..1` alpha).
   - Converts `OKLCH → OKLab → Linear sRGB / Linear Display P3` with smooth bisection chroma-reduction gamut mapping so out-of-gamut colors preserve perceived lightness and hue without harsh clipping.
   - Emits `Color(.displayP3, red: ..., green: ..., blue: ..., opacity: ...)` on Apple targets (zero `Color.clear` drops!) and passes `oklch(...)` verbatim on CSS targets.
2. **Reactive `@Environment` Theme Struct & Scoped Surface Modifiers (`paperclip-native/src/swift.rs`):**
   - Simple token files with **no** `token_variants` keep emitting static `public enum ThemeTokens` (100% backwards-compatible).
   - Themeable token files **with** `token_variants` (e.g., Prism UI's 12 Page Colors × 12 Accents × Light/Dark + `surfaces.block`) emit:
     - A `public struct <Name>Theme: Equatable, Sendable` holding resolved token values, with `static func resolve(colorScheme: ColorScheme, variants: Set<String>) -> Self` and `func withSurface(_ surface: String) -> Self`.
     - A SwiftUI `EnvironmentKey` + `EnvironmentValues.<name>Theme` + `View.<name>Surface(_ surface: String)` modifier (so `.prismSurface("block")` remaps `well → blockWell`, `fill → blockFill`, `field → blockField`, `borderSubtle → blockBorder` for the entire SwiftUI subtree, propagating cleanly into `.sheet` and `DotworkView`!).
     - Components referencing themeable tokens automatically read `@Environment(\.<name>Theme) private var _pcTheme` instead of static globals.
     - Static `ThemeTokens` defaults remain available for non-View contexts (like `DotworkView` initializers or preview defaults).

---

### Primitive 3 — Progressive Capability Fallbacks (Layer 1)

Clean, zero-new-keyword expressions lowered natively per target:

| Authoring Intent in `.pc` | Native iOS (`paperclip-native`) | Web (`paperclip-html`) | Android Compose (`paperclip-native`) |
|---|---|---|---|
| `select(swiftui: "bookmark", html: "lucide:bookmark", fallback: "bookmark")` | Walks `[target, ...fallback]` → `"bookmark"` | Walks `[target, ...fallback]` → `"lucide:bookmark"` | Walks `[target, ...fallback]` → `"bookmark"` |
| `mode: t.block` / `mode: [t.dark, t.block]` | `.paperclipSurface(["dark", "block"])` (`ThemeValues.withModes`, preserving parent page/accent!) | `data-pc-variant="dark block"` + live Studio Inspector remapping | `CompositionLocalProvider(LocalThemeValues provides ...withModes(...))` |
| `viewport.width < 640px` / `container.width < 360px` | `@Environment(\.paperclipViewport)` + `.background(GeometryReader ...)` + `ThemeValues.resolve(..., viewport:)` | `@media (width < 640px)` + `@container (width < 360px)` (auto `container-type: inline-size` on parent) | `LocalConfiguration.current.screenWidthDp < 640` + `BoxWithConstraints { maxWidth < 360.dp }` |
| `background: glass(blur: 20px, fallback: t.overlay)` | `#if os(iOS) if #available(iOS 26, *) { .glassEffect(...) } else { .ultraThinMaterial }` + `_pcReduceTransparency` | `backdrop-filter: blur(20px) saturate(1.4)` + `@media (prefers-reduced-transparency: reduce)` | Opaque `fallback` color cleanly |
| `borderRadius: t.radiusMd; cornerShape: squircle` | `RoundedRectangle(cornerRadius: t.radiusMd, style: .continuous)` (`Capsule()` for pill) | `border-radius: var(--radiusMd); corner-shape: superellipse(1.3);` + `@property <length>` | `RoundedCornerShape(t.radiusMd)` |
| `borderWidth: hairline` | `@Environment(\.displayScale)` → `1.0 / _pcDisplayScale` | `1px` (`0.5px` on Retina) | `Dp.Hairline` / `0.5.dp` |
| `style variant highContrast \| reducedTransparency \| reducedMotion \| rtl` | `@Environment(\.colorSchemeContrast \| .accessibilityReduceTransparency \| .accessibilityReduceMotion \| .layoutDirection)` | `@media (prefers-contrast: more \| prefers-reduced-transparency \| prefers-reduced-motion)` / `:dir(rtl)` | `LocalLayoutDirection`, `ANIMATOR_DURATION_SCALE`, system checks |
| `prefer(100dvh, fallback: 100vh)` | Resolves to native scalar cleanly | Emits `fallback` first, `preferred` last for CSS progressive enhancement | Resolves to native scalar cleanly |

---

### Primitive 4 — Native iOS "Zero-Webbyness" Affordances (`paperclip-native`)

1. **Zero dead schema tags:** Implement real SwiftUI codegen for all 12 previously unimplemented tags (`NavigationStack`, `List`, `Button`, `Toggle`, `Slider`, `TextField`, `AsyncImage`, `Label`, `LazyVStack`, `LazyHStack`, `LazyVGrid`, `LazyHGrid`) PLUS add `TabView`, `Picker`, `Menu`, `Section`, `Form`, `NavigationLink` to both `schema.rs` and `swift.rs`.
2. **Real iOS chrome & tactile modifiers (guarded cleanly with `#if os(iOS)` where UIKit-only so macOS Studio streaming never breaks):**
   - `navigationTitle`, `navigationBarTitleDisplayMode` (`large` | `inline`), `toolbar`
   - `listStyle` (`insetGrouped` | `plain`), `scrollDismissesKeyboard` (`interactively`)
   - `buttonStyle` (`bordered` | `borderedProminent` | `plain` | `borderless`), `controlSize`, `tint`, `role`
   - `pickerStyle` (`segmented` | `menu` | `inline`)
   - `contentTransition: "numericText"` → `.contentTransition(.numericText())`
   - `sensoryFeedback` → `.sensoryFeedback(.selection | .impact | .success, trigger: ...)`
   - `hitTarget: 44px` → `.frame(minWidth: 44, minHeight: 44).contentShape(Rectangle())`
   - `surface: "block"` → `.prismSurface("block")` (or active theme's `.surface("block")`)
   - `refreshable`, `swipeActions`, `contextMenu`, `sheet` (`.presentationDetents([.medium, .large])`), `safeAreaInset`
   - Remove hardcoded `.preferredColorScheme(.dark)` from `compile_swiftui_app()`.
3. **Studio Runner Bridge (`dotwork-server/src/runners/swiftui.rs`):**
   - Provide a clean `#if !canImport(DotworkPlayer)` lightweight live-preview shim in `swiftui_stream_harness.swift` for `DotworkView` (rendering an animated SwiftUI gradient/canvas preview tinted by `.role(...)` colors when `DotworkPlayer` isn't linked in bare `swiftc` Studio streaming), while real iOS Simulator / Xcode builds link the real pure-Metal `DotworkPlayer` framework (`DotworkView`).

---

### Primitive 5 — Portable Visual Engine Fallbacks (Layer 3) & Prism UI Proof Point

1. **Renderer Fallback Ladder:** Every portable visual engine mount documents and executes `Metal (iOS/macOS) → WebGPU (Modern Web) → WebGL2 (Broad Web) → SVG / Calm (Headless / Reduced Motion)`, receiving live semantic colors from the host theme (`accent`, `ground`, `surface`).
2. **Prism UI Engine Evaluation:**
   - `Marker` (`shapes.ts`): Pure parametric geometry → portable SVG/Canvas2D + Metal SDF path engine with instant SVG fallback.
   - GPU chart marks (`dotGL`/`heatmapGL`/`streamGL`): Instanced `portable-gpu` shaders → Metal on iOS, WebGPU/WebGL2 on Web, SVG summary fallback.
   - `Constellation` (`layoutGraph.ts`): Deterministic layout script (`behavior.js` / JSC on iOS, JS on Web) feeding `portable-gpu` Metal/WebGPU edges+nodes with SVG fallback.
3. **1:1 Proof Point (`examples/prism-phone/`):**
   - `pc/tokens.pc`: Prism UI 12 Page Colors × 12 Accents × Light/Dark in raw `oklch(...)` + `token variant block` (`surfaces.block` remapping) + typography + semantic icons + `glass` + `continuous`.
   - `pc/props.pc`: Shared Layer 2 component prop interfaces for the Phone Template (`FeedStoryCardProps`, `FilterChipProps`, `StoryCalloutProps`, `AskComposerBarProps`, `AgentThinkingBannerProps`).
   - `pc/ios/app.pc` + `Sources/PrismPhoneApp/` (runnable SwiftPM / iOS 26.5 Simulator app): **Feed**, **Story**, **Filters**, **Ask** with zero-webbyness iOS SwiftUI 6 + embedded pure-Metal `DotworkView` (`AgentThinking`) tinted by active Prism OKLCH tokens.
   - `pc/web/app.pc`: Web specialization implementing the exact same contracts & tokens with Desktop/Mobile Web fallbacks.

---

## 2. Homework Traceability Matrix

| Homework Requirement / Edge Case | Mechanism |
|---|---|
| Zero silent HTML→SwiftUI translation (Inv. #1, Edge #1) | `public type ...Props` + `implements` + `TargetEmitConfig.fallback` defaults to `[]` for `swiftui`; `check_contract_coverage()` + strict validation |
| Zero silent `oklch(...)` → `Color.clear` drop (Inv. #2, Edge #5) | Exact OKLCH → Display P3/sRGB gamut-mapped converter in `paperclip-native/src/color.rs` |
| Zero dead schema tags (Inv. #3) | All 12 unimplemented tags + 6 new iOS 6 tags implemented in `schema.rs` & `swift.rs` |
| Native controls configured, never redrawn (Inv. #4) | Real `Button`, `Toggle`, `Slider`, `Picker`, `Menu`, `TextField`, `List`, `NavigationStack`, `TabView`, `.sheet` |
| Reactive 12×12 Light/Dark + `surfaces.block` across `.sheet` & `DotworkView` (Inv. #6, Edge #6) | `@Environment` `<Name>Theme` struct lowered from `token variant` blocks + `.surface("block")` modifier |
| Apple continuous corners, capsules, concentricity, hairlines, Dynamic Type (Inv. #7, Edge #7, #9) | `style: .continuous` default, `Capsule()`, `concentric()`, `1 / displayScale`, `Font.TextStyle` Dynamic Type |
| iOS 26 Liquid Glass vs iOS 17/18 + Reduced Transparency/Contrast/Motion (Inv. #7, #10, Edge #10) | `#available(iOS 26, *)` `.glassEffect()` → `.ultraThinMaterial` → solid; `accessibilityReduceTransparency`, `colorSchemeContrast`, `accessibilityReduceMotion` |
| macOS Studio streaming vs real iOS Simulator (Edge #3, #4) | `#if os(iOS)` guards in generated Swift + `DotworkView` preview bridge in `swiftui_stream_harness.swift` + real iOS Simulator app |
| Exported app respects system Light/Dark (Edge #14) | Removed hardcoded `.preferredColorScheme(.dark)` from `compile_swiftui_app()` |
| Architectural walls preserved (Inv. #11) | Zero `dotwork-*` deps in `paperclip` / `paperclip-native` / `paperclip-html`; zero Paperclip in `dotwork-runtime` |
