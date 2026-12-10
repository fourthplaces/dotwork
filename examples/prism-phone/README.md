# Prism Phone — Multi-Target Prism UI Proof Point (Native SwiftUI 6 + Web)

A 1:1 proof point demonstrating Paperclip's **Shared Props + Platform Specialization + Universal Queries + Progressive Capability Fallback** model across **Native iOS / iPadOS (SwiftUI 6)**, **Desktop Web**, and **Mobile Web** from a single contrast-proved Prism UI `v0.178.0` OKLCH token and props source.

## Structure

- [`dotwork.toml`](dotwork.toml) — Declares `ios` (`fallback = []`, zero silent HTML fallback), `desktop-web` (`fallback = []`), and `mobile-web` (`fallback = ["html"]`).
- [`pc/tokens.pc`](pc/tokens.pc) — Untargeted (`target any`) contrast-proved Prism UI `v0.178.0` OKLCH palette (**12 Page Colors × 12 Accents × Light/Dark = 288 proved pairs**: `Coconut`, `System`, `Pear`, `Peach`, `Apricot`, `Almond`, `Lemon`, `Honeydew`, `Lime`, `Blueberry`, `Plum`) + `token variant block` (`mode: t.block` contextual remapping) + pure length radii (`cornerShape: squircle`) + target-keyed `select(swiftui: ..., html: ..., fallback: ...)` iconography + universal `viewport.width < 640px` typography (`17/22` mobile vs `14/20` desktop).
- [`pc/props.pc`](pc/props.pc) — Untargeted (`target any`) Layer 2 shared component prop contracts (`public type FeedStoryCardProps`, `FilterChipProps`, `StoryCalloutProps`, `AskComposerBarProps`, `AgentThinkingBannerProps`) with docco comments, statically verified across every platform via `implements` and exported to **A2UI v1.0 `catalog.json`**.
- [`pc/ios/app.pc`](pc/ios/app.pc) + [`pc/ios/PrismPhoneController.swift`](pc/ios/PrismPhoneController.swift) + [`pc/ios/PrismMarkerView.swift`](pc/ios/PrismMarkerView.swift) — Native SwiftUI 6 implementation (**Feed**, **Story** with deterministic Mulberry32 hand-drawn `PrismMarker` highlights/underlines, **Filters & OKLCH Theme** `.sheet`, **Ask** with `.safeAreaInset` glass composer & live OKLCH-tinted `DotworkView`), synced with Dotwork Studio's Preview Environment bar (`page*`, `accent*`, `dark`, `highContrast`, `reducedTransparency`, `reducedMotion`, `rtl`).
- [`pc/web/app.pc`](pc/web/app.pc) — Web specialization implementing the exact same 5 shared prop types & tokens with `oklch(...)`, `corner-shape: superellipse(1.3)`, `backdrop-filter` + `@media (prefers-reduced-transparency: reduce)`, `@media (prefers-contrast: more)`, auto `container-type: inline-size` for `container.width < 360px`, and `mode: t.block` (`data-pc-variant="block"`) CSS custom property remapping.
- [`ios-app/`](ios-app/) — Ready-to-run iOS Simulator Xcode project (`project.yml`, `PrismPhoneApp.swift`, and 1-command `run-simulator.sh`).

## 1. Launch in iOS Simulator (1 Command)

```bash
./examples/prism-phone/ios-app/run-simulator.sh
```

Or open [`ios-app/PrismPhoneIOS.xcodeproj`](ios-app/PrismPhoneIOS.xcodeproj) directly in Xcode and press **Run (`⌘R`)**.

## 2. Live Visual Directing in Dotwork Studio

```bash
RUSTC_WRAPPER='' cargo run --manifest-path libs/rust/Cargo.toml -p dotwork-cli --bin dotwork -- dev
```

Open `examples/prism-phone/pc/ios/app.pc` or `examples/prism-phone/pc/web/app.pc` (and `engines/marker/scene.pc` for the portable Marker tuning bench):
- Switch targets 1-click via the **`implements <Props>`** switcher (`Web | iOS`).
- Flip orthogonal **Page × Accent × Light/Dark**, **High Contrast / Reduced Transparency / Reduced Motion / RTL**, and **iPhone 390 / iPad Split 507 / iPad 1024 / Desktop 1440** presets live across both HTML and SwiftUI streams.

## 3. Consumer Library Packaging (`--lib`) & A2UI v1.0 Catalog (`--a2ui`)

```bash
RUSTC_WRAPPER='' cargo run --manifest-path libs/rust/Cargo.toml -p dotwork-cli --bin dotwork -- \
  build --lib --a2ui --out /tmp/prism-kit-dist examples/prism-phone
```

Emits zero-bundler-config `web/` (ESM + `.d.ts` + single `.css`), `swift/` (`Package.swift` + SwiftUI 6 module), and `a2ui/catalog.json` from the single `.pc` source.

## 4. Regenerating `tokens.pc` from Prism UI `roots.json`

```bash
node scripts/prism-roots-to-pc.mjs path/to/prism-ui/scripts/palettes/roots.json --out examples/prism-phone/pc/tokens.pc
```

## 5. Verifying Across macOS, iOS Simulator, and Web

```bash
RUSTC_WRAPPER='' DEVELOPER_DIR=/Applications/Xcode.app/Contents/Developer \
  cargo test --manifest-path libs/rust/Cargo.toml -p paperclip-native --test ios_zero_webbyness
```
