# Living Floor & Rulings — Dotwork

> Single authoritative home for settled cross-organ truth in `fourthplaces/dotwork`. Status is a runnable command, never a stale prose sentence.

## Current Baseline
- **Milestone:** `M2 — Fractal P1 Hardening + Wall & Doc Sync` *(pending post-commit blind re-grade)*
- **Conservative Grade:** `UNVERIFIED` *(previous `M1 @ ed58c424`: `7.0 / 11` `FIX BEFORE SHIPPING` across 3-model blind pass; reset to `UNVERIFIED` pending M2 commit + fresh blind re-grade)*
- **Verify commands:**
  - `node scripts/check-walls.mjs && pnpm test:walls && pnpm machine:check`
  - `RUSTC_WRAPPER='' pnpm check:fast`
  - `RUSTC_WRAPPER='' DEVELOPER_DIR=/Applications/Xcode.app/Contents/Developer pnpm check:all`
  - `pnpm test:e2e:live-bar`
  - Android CI gate (`android-sdk` job in `.github/workflows/ci.yml`): `gradle -p libs/android -PdotworkAbis=arm64-v8a assembleDebug testDebugUnitTest --stacktrace`
- **Reconstruction status:** `UNVERIFIED`

## 1. Settled Rulings & Chesterton's Fences
| Date / SHA | Ruling or Fence | Why (What Breaks If Undone) | State |
|---|---|---|---|
| `2026-12-13` | **Direct + Dial Litmus Test** | Only add Studio UI that helps humans point spatially, direct AI faster, judge live, or dial the last 15% of taste (`docs/dotwork-product-blueprint.md`). | `SETTLED` |
| `2026-12-18` | **Zero `dotwork-*` deps in `paperclip` / `paperclip-html` / `paperclip-mount` / `paperclip-lsp`; zero `std::fs`/`wgpu`/`naga` in `dotwork-runtime`** | Preserves Double-Deletion & `<1 MB` WASM player (`scripts/check-walls.mjs` Walls 1–27). | `SETTLED` |
| `2026-12-22 @ 82ef3a5e` | **Live Bar runs on `pc-dom` (zero React, Wall 25d) + 4-platform golden `portable-gpu` fixture** | Eliminates React runtime overhead in embedded Live Bar (`live-bar.js` 449 KB); golden fixture locks Swift Metal pixel render + Web/Android schema/ZIP decode parity. | `SETTLED` |
| `2026-12-22` | **Tinkertank `.machine` owns all Studio/Designer shell state** | Zero `useState`/`useReducer` in `designers/*` shells or `libs/studio/src/containers/` (`AGENTS.md` Rule 6). | `SETTLED` |
| `2026-12-22 @ bcadfd21` | **Paperclip bare prop variant triggers exclude `false` and `null` across all 4 targets** | Matches canonical `paperclip/src/eval.rs` across React (`pc-react`), Direct-DOM (`pc-dom`), SwiftUI 6, and Jetpack Compose. | `SETTLED` |
| `2026-12-22 (M2)` | **Live Bar draft recovery, multi-file disk saves, CAS persistence, and Keep/Revert/Compare fail closed** | Preserves true LCA fork ancestry + persisted disk baselines across restart; commits multi-file disk writes transactionally with prior-file rollback; routes `Keep` through `draft/prepare` for blast-radius review; rejects non-OK HTTP on Revert/Compare. | `PROPOSED` *(confirm on M2 blind re-grade)* |

## 2. Retired Terms
- Legacy dual chat mirror *(retired `0e430a4d`)*
- React Live Bar *(ported to `pc-dom` at `82ef3a5e`)*

## 3. Known Cracks & `ALIGNMENT_DRIFT` Ledger
| ID | Severity | Location (`file:line`) | Honest Description of Crack / Drift | State |
|---|---|---|---|---|
| `P1-1` | `P1` | `libs/rust/dotwork-server/src/sessions/live_draft.rs` & `history_engine/persist.rs` | Restart recovery diffs against true LCA ancestor, `append_latest_beat_to_dir` syncs full journal when `main` advances, and `draft_baselines.json` enforces same-file optimistic concurrency across restarts. | `CLOSED (M2)` |
| `P1-2` | `P1` | `libs/live-bar/src/draftActions.ts` & `LiveDesignBarApp.ts` | `handleRevertDraft()` & `handleToggleCompare()` fail closed on non-OK HTTP / `ok: false` and roll back `compareMode`. | `CLOSED (M2)` |
| `P1-3` | `P1` | `libs/rust/dotwork-server/src/sessions/mod.rs` (`apply_disk_batch_atomic`) & `live_draft.rs` | Shared transactional multi-file disk batch stages all temp files first and rolls back every applied target file on mid-batch failure (covers both Live Bar `Keep` and Studio `tx_commit`). | `CLOSED (M2)` |
| `P1-4` | `P1` | `libs/live-bar/src/LiveDesignBarApp.ts` (`handleKeepDraft`) & `draftActions.ts` | `Keep` routes through `/draft/prepare`; opens Impact Review modal on `requireReview`/conflicts/diagnostics and auto-commits clean local edits. | `CLOSED (M2)` |
| `P1-5` | `P1` | `libs/rust/dotwork-server/src/sessions/live_draft.rs` | CAS draft persistence returns `Result`; `stage` and `discard` roll back ref/baselines and fail closed on I/O error; `save` surfaces `regenerationWarnings` & `persistenceWarning`. | `CLOSED (M2)` |
| `CRK-1` | `P2` | `docs/dotwork-product-blueprint.md` | Removed 3 missing plan links and updated §4 to distinguish shipped capabilities from remaining Horizon items. | `CLOSED (M2)` |
| `CRK-2` | `P2` | Wave C monolith decomposition (`748e33d8`) | Landed cleanly in `748e33d8` + `bcadfd21` with 3/3 GREEN CI. | `CLOSED` |
| `CRK-3` | `P2` | `.fractal/*`, `contracts/README.md`, `AGENTS.md`, `scripts/check-walls.mjs` | Added `.fractal/` pointer to `AGENTS.md`, added `libs/live-bar` + `.kt` to walls (`16 web packages`), separated Android CI gate from `check:all`, and added `UC-04` Live Bar durability to `USE-CASES.md`. | `CLOSED (M2)` |
| `CRK-4` | `P2` | `libs/rust/dotwork-server/src/session_routes/mod.rs:93-94,209` | Legacy `/ws` and `/sessions/{id}/ws` coexist beside `/workspaces/{id}/channel`; schedule retirement once all external clients migrate. | `OPEN` |
| `CRK-5` | `P2` | `libs/android/` | Android CI runs JVM + JNI unit tests on the golden `portable-gpu` fixture; live Android emulator GLES frame pixel readback remains `UNVERIFIED`. | `OPEN` |
