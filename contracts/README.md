# Executable Contracts — Dotwork

> Visible determinism anchor pointing to Dotwork's canonical compiler specs, walls, E2E gates, and platform parity contracts.

| Contract | File | What It Locks | Verify Command |
|---|---|---|---|
| Architecture walls (1–27) + self-tests | `scripts/check-walls.mjs`, `scripts/check-walls.test.mjs` | Crate/package isolation across 16 web packages (`libs/live-bar` included), `.kt` scan, zero `dotwork-*` in `paperclip*`, zero `wgpu`/`naga`/`std::fs` in `dotwork-runtime`, zero React in Studio/Desktop/Live Bar, `.machine` shell boundary | `node scripts/check-walls.mjs && pnpm test:walls` |
| Production bundle & WASM hygiene (Wall 28) | `scripts/check-bundle-hygiene.mjs`, `scripts/check-player-wasm.mjs`, `scripts/check-brushwork-wasm.mjs` | Zero React in built Studio/Desktop dist, zero Studio/Tinkertank leak in `@dotwork/player`, `<1 MB` `pkg-player` WASM | `node scripts/check-player-wasm.mjs && node scripts/check-brushwork-wasm.mjs && node scripts/check-bundle-hygiene.mjs` |
| Custom engine protocol | `docs/ENGINE_SPEC.md` (`scripts/generate-engine-spec.mjs`) | Pluggable `engines/<name>/` schema, `schemaKit`, host protocol, zero core bleed | `node scripts/generate-engine-spec.mjs --check` |
| Tinkertank statecharts | `.tinkertank-rev`, `scripts/machine-build.mjs` | 38 Studio + 4 Desktop closed-world `.machine` contexts | `pnpm machine:check` |
| Paperclip `.pc`, `pc-dom`, and Live Bar bundle | `.dotwork/AGENT.md`, `scripts/build-live-bar.mjs` | `.pc` grammar, `--dw-*` tokens, `binding.evidence.v1`, zero-React deterministic `live-bar.js` | `RUSTC_WRAPPER='' pnpm check:fast` |
| Live Design Bar + Vite 7 Chromium E2E | `scripts/test-live-bar-e2e.mjs` | 13 real Chromium + Vite 7 HMR/pin/compare/keep/revert/stage flows with 0 errors and 0 reloads | `pnpm test:e2e:live-bar` |
| Apple Metal + JSC + Tauri Desktop gate | `libs/swift/`, `libs/rust/dotwork-compiler/tests/fixtures/golden_portable_gpu.dotwork.json` | Real Metal GPU pixel render of golden `portable-gpu` fixture, Swift 6 strict, Tauri desktop check | `RUSTC_WRAPPER='' DEVELOPER_DIR=/Applications/Xcode.app/Contents/Developer pnpm check:all` |
| Android JNI + Kotlin Compose + GLES 3.0 gate | `libs/android/`, `.github/workflows/ci.yml` (`android-sdk` job) | `arm64-v8a` `dotwork-player-ffi` staticlib, `pc-compose` emission, AAR build, JNI bridge, golden `portable-gpu` decode/ZIP parity *(runs in CI `android-sdk` job; not part of local `pnpm check:all`)* | `gradle -p libs/android -PdotworkAbis=arm64-v8a assembleDebug testDebugUnitTest --stacktrace` |
