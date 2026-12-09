# Dotwork Android Player (`libs/android/`)

Pure-native **Kotlin + Jetpack Compose + OpenGL ES 3.0 + Rust JNI** player for **all three** `.dotwork` runtime classes (`skin`, `brushwork`, and `portable-gpu`) — 1:1 architectural parity with Apple's SwiftUI + Metal SDK (`libs/swift/`), with zero WebView, zero duplicated simulation math, and zero duplicated shaders.

## Write Once, Target Anywhere Architecture

| Bundle Kind | Single Source of Truth | Android Native Execution |
|---|---|---|
| **`dotwork/skin`** | `dotwork-runtime` `Player` + WGSL → Naga `glslEs300` | `DotworkNativeSession` (zero-alloc `dotwork_player_eval_frame_into` arena) → `DotworkSkinGlesRenderer` (multi-pass GLES 3.0, `glBindBufferRange`, `RGBA16F` ping-pong feedback, decoded slot textures) |
| **`dotwork/brushwork`** | `dotwork-runtime::brushwork::BrushworkEngine` + WGSL → Naga `glslEs300Vs`/`Fs` | `DotworkNativeBrushwork` (zero-alloc Rust step + touch wind-wake) → `DotworkBrushworkGlesRenderer` → shared `DotworkPortableGpuGlesRenderer` |
| **`portable-gpu`** (`custom/*`) | Custom WGSL passes → Naga `glslEs300Vs`/`Fs` | `DotworkPortableGpuGlesRenderer` (instanced `glDrawArraysInstanced`, `RGBA16F` feedback, `loadOp`, blend modes, Naga UBO & sampler reflection) |
| **UI Composition** | `.pc` (`target compose`) | Unified `DotworkView(bundleName = "...", params = mapOf(...))` |

## Building the Rust Native Libraries for Android

Install `cargo-ndk` (with Android NDK configured) and run:

```bash
bash scripts/build-android-ffi.sh
```

This builds `libs/rust/dotwork-player-ffi` into `libs/android/src/main/jniLibs/<abi>/libdotwork_player_ffi.a` for `arm64-v8a`, `armeabi-v7a`, and `x86_64`, sharing the exact `dotwork_player_ffi.h` C ABI header used by Apple Metal.

## Usage in Jetpack Compose

Place any exported `.dotwork` bundle in `app/src/main/assets/`, then mount it anywhere in Compose:

```kotlin
import com.dotwork.player.DotworkView

// Multi-pass GPU shader skin
DotworkView(
    bundleName = "currents",
    params = mapOf("wake" to 0.72),
    roles = mapOf("ink" to "#c9a3ea"),
    drivers = mapOf("scroll" to scrollProgress.toDouble()),
    modifier = Modifier.fillMaxSize(),
)

// Painterly Brushwork storybook with touch wind-wake + scroll scrubbing
DotworkView(
    bundleName = "brushwork",
    storyboard = scrollProgress,
    modifier = Modifier.fillMaxSize(),
)
```
