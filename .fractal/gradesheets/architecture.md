# Grade Sheet — Dotwork Architecture (`architecture`)

> **Rubric Doctrine:** Models propose findings; truth comes only from verified code, Walls 1–28, multi-platform builds/golden tests, real browser E2E, and human rulings.

## 1. Scope & Runbook
- **Target:** `fourthplaces/dotwork` (21 Rust workspace crates + Tauri desktop crate, 16 TS packages/designers, Swift Metal SDK, Android JNI/Compose/GLES SDK)
- **Hard guardrails:** `$0` local walls & builds; prefix Cargo with `RUSTC_WRAPPER=''` and Swift with `DEVELOPER_DIR=/Applications/Xcode.app/Contents/Developer`.
- **Exact commands to run:**
  ```sh
  node scripts/check-walls.mjs && pnpm test:walls
  pnpm machine:check
  RUSTC_WRAPPER='' pnpm check:fast
  RUSTC_WRAPPER='' DEVELOPER_DIR=/Applications/Xcode.app/Contents/Developer pnpm check:all
  pnpm test:e2e:live-bar
  # Android gate (runs in GitHub Actions `android-sdk` job; requires Android NDK/SDK locally):
  gradle -p libs/android -PdotworkAbis=arm64-v8a assembleDebug testDebugUnitTest --stacktrace
  ```

## 2. Wave Progression
| Wave | Commit | Conservative Grade (`/ 11`) | Verified Gates | Key Outcome |
|---|---|---:|---|---|
| `M0` | `fd0892a9` (dirty WIP) | `UNVERIFIED` | `check-walls` `PASS`; rest `UNVERIFIED` | Initial Fractal setup baseline |
| `M1` | `ed58c424` | `7.0 / 11` (`FIX BEFORE SHIPPING`) | Blind 3-model pass (Claude `6.5`, Codex `7.0`, Gemini `7.0`); Walls 1–27, 42/42 wall tests, `machine:check`, CI `51157291038` 3/3 `PASS` | Exposed 5 P1s in Live Bar draft recovery/save/review/revert (`P1-1`..`P1-5`) and `D1`–`D9` baseline drift |
| `M2` | *(pending post-fix commit + re-grade)* | `UNVERIFIED` *(run fresh blind re-grade after F1–F3 push)* | Pending full `check:all` + `test:e2e:live-bar` + 3/3 CI + blind re-grade | Closes `P1-1`..`P1-5`, tightens `check-walls.mjs` (`libs/live-bar` + `.kt`), and resolves `D1`–`D9` |
