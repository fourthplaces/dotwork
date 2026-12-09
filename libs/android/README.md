# Dotwork Android Player (`libs/android/`)

Pure-native **Kotlin + Jetpack Compose + OpenGL ES 3.0 + Rust JNI** player for `.dotwork` bundles — zero WebView, zero duplicated simulation math, and zero duplicated shaders.

## Write Once, Target Anywhere Architecture

| Layer | Single Source of Truth | Android Consumption |
|---|---|---|
| **Brushwork Simulation** | `libs/rust/dotwork-runtime/src/brushwork.rs` | Linked via `dotwork-player-ffi` (`libdotwork_player_ffi.a`) + thin 150-line `dotwork_jni.c` |
| **GPU Shaders** | `libs/rust/dotwork-compiler/src/shader/brushwork_strokes.wgsl` + `brushwork_present.wgsl` | Precompiled by Rust + Naga into `glslEs300Vs` / `glslEs300Fs` inside every `.dotwork` bundle |
| **UI Composition** | `.pc` (`target compose`) | `DotworkView(bundleName = "brushwork", params = mapOf(...))` |

## Building the Rust Native Libraries for Android

Install `cargo-ndk` (or configure your Android NDK toolchain) and run:

```bash
bash scripts/build-android-ffi.sh
```

This compiles `libs/rust/dotwork-player-ffi` into `libs/android/src/main/jniLibs/<abi>/libdotwork_player_ffi.a` for `arm64-v8a`, `armeabi-v7a`, and `x86_64`, matching the exact `dotwork_player_ffi.h` C ABI shared with Apple Metal (`libs/swift/`).

## Usage in Jetpack Compose

Place your exported `.dotwork` bundle in `app/src/main/assets/brushwork.dotwork`, then mount it anywhere in Compose:

```kotlin
import com.dotwork.player.DotworkView

@Composable
fun VoyageScreen(scrollProgress: Float) {
    DotworkView(
        bundleName = "brushwork",
        storyboard = scrollProgress,
        modifier = Modifier.fillMaxSize(),
    )
}
```
