# Prism Phone Template — Multi-Target Platform Fallbacks & Native iOS SwiftUI 6 Proof Point (T53)

A 1:1 proof point demonstrating Paperclip's **Shared Contract + Platform Specialization + Progressive Capability Fallback** model across **Native iOS (SwiftUI 6 + pure Metal)**, **Desktop Web**, and **Mobile Web** from a single shared OKLCH token and contract source.

## Structure

- [`dotwork.toml`](dotwork.toml) — Declares `ios` (`fallback = []`, zero silent HTML fallback), `desktop-web` (`fallback = []`), and `mobile-web` (`fallback = ["html"]`).
- [`pc/tokens.pc`](pc/tokens.pc) — Untargeted (`target any`) Prism UI OKLCH palette (**12 Page Colors × 12 Accents × Light/Dark**) + `token variant block` (`surfaces.block` contextual remapping) + `continuous(r)` radii + semantic `icon(sf:, material:)` tokens + Mobile Web `17/22` vs Desktop Web `13/16` typography.
- [`pc/props.pc`](pc/props.pc) — Untargeted (`target any`) Layer 2 shared component prop interfaces (`FeedStoryCardProps`, `FilterChipProps`, `StoryCalloutProps`, `AskComposerBarProps`, `AgentThinkingBannerProps`), statically verified against every platform specialization via `implements`.
- [`pc/ios/app.pc`](pc/ios/app.pc) + [`pc/ios/PrismPhoneController.swift`](pc/ios/PrismPhoneController.swift) — Native SwiftUI 6 implementation (**Feed**, **Story**, **Filters** `.sheet`, **Ask** with `.safeAreaInset` glass composer & live OKLCH-tinted pure-Metal `DotworkView`).
- [`pc/web/app.pc`](pc/web/app.pc) — Web specialization implementing the exact same 5 shared prop interfaces & tokens with `oklch(...)`, `corner-shape: superellipse(1.3)` fallback, `backdrop-filter` + `@media (prefers-reduced-transparency: reduce)`, `@media (prefers-contrast: more)`, and `surface: block` CSS custom property remapping.

## Generating `tokens.pc` from Prism UI `roots.json`

```bash
node ../../scripts/prism-roots-to-pc.mjs path/to/prism-ui/roots.json --out pc/tokens.pc
```

## Verifying Across macOS, iOS 26.5 Simulator, and Web

```bash
RUSTC_WRAPPER='' cargo test --manifest-path ../../libs/rust/Cargo.toml -p paperclip-native --test ios_zero_webbyness
```
