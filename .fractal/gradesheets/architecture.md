# Grade Sheet — Dotwork Architecture (`architecture`)

> **Rubric Doctrine:** Models propose findings; truth comes only from verified code, Walls 1–27 + bundle hygiene, multi-platform builds/golden tests, real browser E2E, and human rulings.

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
| `M2` | `2f7101e2` | `6.5 / 11` (`FIX BEFORE SHIPPING`) | Linux + Android CI `PASS`, macOS CI FFI p99 jitter; blind Claude (`6.5`) + Codex (`6.5`) | Confirmed `P1-2`, LCA recovery, 16-package walls, and baseline sync; surfaced MCP bypass/take-read, redo-stack leak, empty-gallery/beat-binding, and `Missing` baseline edge cases |
| `M3` | `19439254` | `6.5 / 11` (`FIX BEFORE SHIPPING`) | macOS + Android CI `PASS`, Linux CI failed on `docs/mcp-coding-schema.lock.json` drift; blind Claude (`6.5`) + Codex (`6.5`) | Verified all 6 single-Take M3 fixes held; surfaced 5 multi-Take / flag-separation / torn-journal defects (`C1`–`C5`) |
| `M4` | `54554156` | `6.0 / 11` (`FIX BEFORE SHIPPING`) | Walls 1–27, 42/42 wall tests, 13/13 E2E, CI running; blind Claude (`6.0`) + Codex (`6.5`) | Verified per-Take baselines, flag separation, and lockfile sync; converged on post-hydration beat-ID swap, torn-tail recommit, corrupt-store overwrite, stale host-file pin read, and HTTP/MCP Take lifecycle gaps |
| `M5` | `a417336b` | `6.2 / 11` (`FIX BEFORE SHIPPING`) | Walls 1–27, 42/42 wall tests, 21/21 live-draft, 13/13 E2E; blind Claude (`6.5`) + Codex (`6.2`) | Verified generation-stamped journal & torn-tail 2-restart recovery; surfaced `.pc` baseline ordering with `expected_disk_fps`, single-file `common_root` import path, volatile `history_create/commit`, non-atomic cross-session lock/metadata, offline CLI `takeId`, and browser Keep validation |
| `M6` | `ccd9d4a7` | `6.4 / 11` (`FIX BEFORE SHIPPING`) | Walls 1–27, 42/42 wall tests, 25/25 live-draft, 13/13 E2E; blind Claude (`6.6`) + Codex (`6.4`) | Verified embedded `head.json` metadata, dangling-ref validation, `main`-anchored `.pc` baselines, offline CLI guard, and browser Keep validation (`8.0`); surfaced `project.json` `code/*` path resolution, read-only `git/*` refs, Keep lock span & OS `File::lock()`, empty-ancestor no-op, regen/sync `pc_root_dir`, M5 `draft_scopes.json` migration, and `history_apply` Take durability |
| `M7` | `866f7c7a` | `6.5 / 11` (`FIX BEFORE SHIPPING`) | macOS + Android CI `PASS`, Linux hit unrelated `cdp_pool` Chrome startup timeout; blind Claude (`6.6`) + Codex (`6.5`) | Verified OS `File::lock()` spanning Keep (`7.6` persistence), exact generation/head-presence, read-only `git/*`, ancestor no-op, and M5 scope migration; surfaced single-file `code_root_dir` & isolated store anchor, fork baseline inheritance, `pc_disk_base_dir()` in `prepare_pc_disk_ops`, Redo-preserving rollback, exhaustive strategy match, HTTP blank-ref validation, and modern `head.json` `refs` requirement |
| `M8` | `ee6104be` | `6.4 / 11` (`FIX BEFORE SHIPPING`) | Walls 1–27, 42/42 wall tests, 33/33 live-draft, 13/13 E2E; blind Claude (`6.4`) + Codex (`6.8`) | Codex reached `6.8`; caught `.dotproj` archive loose-file regression, plain-folder `code/` + single-file `code/*` fallback, sibling archive store sharing, scoped `upstream(includeSharedTokens:false)`, non-undoable live-beat rollback, explicit fork ref provenance, modern empty `refs: {}`, and CAS blob/tree hash verification |
| `M9` | `38951c0d` | `6.5 / 11` (`FIX BEFORE SHIPPING`) | Walls 1–27, 42/42 wall tests, 36/36 live-draft, 13/13 E2E; blind Claude (`6.5`) + Codex (`6.5`) | Verified CAS hash verification, modern `refs["main"]`, exact `live_beat_id` rollback, explicit `fromRef` provenance, scoped `upstream`, and plain/single-file `code/*` routing; converged on final 3 P1s (archive `code/*` + Keep refusal, duplicate canonical disk destination collision, single-file `engines_root_dir`) plus read-path hydration & blank `fromRef`/`fromBeatId` polish |
| `M10` | *(pending post-commit blind re-grade)* | `UNVERIFIED` | Pending full `dotwork-mcp-schema` + `dotwork-server` (40 live-draft tests) + walls + 13-flow Chromium E2E + 3/3 CI + fresh blind re-grade | Closes archive Keep refusal + full loose-file isolation, batch duplicate canonical disk destination guard, single-file `engines_root_dir` persistence, `tx_commit` undo-snapshot rollback, `resolve_target_ast_context` checked host-file resolver, read/compile/source-map Take hydration, HTTP `fromRef`, and blank-ref / main-beat fork handling |
