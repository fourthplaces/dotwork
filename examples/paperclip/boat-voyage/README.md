# The Boat & The Gull — Universal Web + Apple Metal + Android Showcase

A single Paperclip + Dotwork Brushwork project targeting **Web (HTML/WebGL2/WebGPU)**, **iOS/macOS (SwiftUI 6 + pure Apple Metal)**, and **Android (Jetpack Compose)** from one shared set of tokens and one shared 6-scene Brushwork stage:

- **`pc/theme.pc`** (`target any`) — shared midnight/gold color tokens across all platforms.
- **`pc/brushwork.pc`** (`target dotwork/brushwork`) — 6 choreographed scenes (`boat`, `boat, near`, `gull, lifting`, `gull, gliding`, `gull, skimming`, `both`) painted with 42,000+ brushstrokes from `assets/paintings/`. Exporting embeds single-source WGSL shaders (`brushwork_strokes.wgsl` + `brushwork_present.wgsl`) compiled at build time via Rust + Naga into **Apple Metal MSL 2.4**, **WebGPU WGSL**, and **WebGL2 GLSL ES 3.00** (zero runtime shader translation, zero WebKit on Apple).
- **`pc/site.pc`** (`target html`) + **`code/voyage-scroll.ts`** — 6-chapter scrollable editorial web SPA binding scroll progress directly to the Brushwork stage.
- **`pc/ios.pc`** (`target swiftui`) — native SwiftUI 6 companion mounting `ocean.TheBoatAndTheGull` directly as a pure-Metal `DotworkView`.
- **`pc/android.pc`** (`target compose`) — native Jetpack Compose companion mounting `ocean.TheBoatAndTheGull`.

## Export Standalone Web Bundle + Native `.dotwork` Metal Bundle

```bash
dotwork export examples/paperclip/boat-voyage -o dist/boat-voyage
```

## Render Natively on Apple Silicon Metal (Zero WebKit)

```bash
DEVELOPER_DIR=/Applications/Xcode.app/Contents/Developer swift run --package-path libs/swift dotwork-metal-preview \
  --bundle dist/boat-voyage/brushwork.dotwork --headless --width 1280 --height 800 --storyboard 0.0 --out boat-metal.png
```

## Compile SwiftUI 6 & Jetpack Compose Companions

```bash
RUSTC_WRAPPER='' cargo run --manifest-path libs/rust/Cargo.toml -p paperclip-native --bin pc-swift -- examples/paperclip/boat-voyage/pc/ios.pc
RUSTC_WRAPPER='' cargo run --manifest-path libs/rust/Cargo.toml -p paperclip-native --bin pc-compose -- --package com.dotwork.voyage examples/paperclip/boat-voyage/pc/android.pc
```
