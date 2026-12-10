# Prism Phone Template — Multi-Target Platform Fallbacks & Native iOS SwiftUI 6 Proof Point (T53)

A 1:1 proof point demonstrating Paperclip's **Shared Props + Platform Specialization + Universal Queries + Progressive Capability Fallback** model across **Native iOS / iPadOS (SwiftUI 6)**, **Desktop Web**, and **Mobile Web** from a single shared OKLCH token and props source.

## Structure

- [`dotwork.toml`](dotwork.toml) — Declares `ios` (`fallback = []`, zero silent HTML fallback), `desktop-web` (`fallback = []`), and `mobile-web` (`fallback = ["html"]`).
- [`pc/tokens.pc`](pc/tokens.pc) — Untargeted (`target any`) Prism UI OKLCH palette (**12 Page Colors × 12 Accents × Light/Dark**) + `token variant block` (`mode: t.block` contextual remapping) + pure length radii (paired with CSS Borders 4 `cornerShape: squircle`) + target-keyed `select(swiftui: ..., html: ..., fallback: ...)` iconography + universal `viewport.width < 640px` typography (`17/22` mobile vs `14/20` desktop).
- [`pc/props.pc`](pc/props.pc) — Untargeted (`target any`) Layer 2 shared component prop types (`public type FeedStoryCardProps`, `FilterChipProps`, `StoryCalloutProps`, `AskComposerBarProps`, `AgentThinkingBannerProps`), statically verified against every platform specialization via `implements`.
- [`pc/ios/app.pc`](pc/ios/app.pc) + [`pc/ios/PrismPhoneController.swift`](pc/ios/PrismPhoneController.swift) — Native SwiftUI 6 implementation (**Feed**, **Story**, **Filters & OKLCH Theme** `.sheet`, **Ask** with `.safeAreaInset` glass composer & live OKLCH-tinted `DotworkView`), adaptive iPhone/iPad reading width, and zero-webbyness iOS 26 / iPadOS 26 chrome.
- [`pc/web/app.pc`](pc/web/app.pc) — Web specialization implementing the exact same 5 shared prop types & tokens with `oklch(...)`, `corner-shape: superellipse(1.3)`, `backdrop-filter` + `@media (prefers-reduced-transparency: reduce)`, `@media (prefers-contrast: more)`, auto `container-type: inline-size` for `container.width < 360px`, and `mode: t.block` (`data-pc-variant="block"`) CSS custom property remapping.

## Generating `tokens.pc` from Prism UI `roots.json`

```bash
node ../../scripts/prism-roots-to-pc.mjs path/to/prism-ui/roots.json --out pc/tokens.pc
```

## Verifying Across macOS, iOS 26.5 Simulator, and Web

```bash
RUSTC_WRAPPER='' DEVELOPER_DIR=/Applications/Xcode.app/Contents/Developer \
  cargo test --manifest-path ../../libs/rust/Cargo.toml -p paperclip-native --test ios_zero_webbyness
```
