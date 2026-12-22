# Living Floor & Rulings — Dotwork

> Single authoritative home for settled cross-organ truth in `fourthplaces/dotwork`. Status is a runnable command, never a stale prose sentence.

## Current Baseline
- **Milestone:** `M4 — Multi-Take Isolation, Flag Separation, Torn-Journal Resilience & Lockfile Sync` *(pending post-commit blind re-grade)*
- **Conservative Grade:** `UNVERIFIED` *(previous `M3 @ 19439254`: `6.5 / 11` `FIX BEFORE SHIPPING` across 2-model blind re-grade; reset to `UNVERIFIED` pending M4 commit + 3/3 CI + fresh blind re-grade)*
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
| `2026-12-22 (M2–M4)` | **Live Bar draft recovery, multi-Take isolation, staged multi-file disk saves, CAS persistence, and Keep/Revert/Compare fail closed** | Hydrates all persisted Takes once per session with per-Take disk baselines and true LCA ancestry; stages multi-file disk writes to temp files with reverse-rollback on I/O errors; separates `allowWarnings` from `allowDiskOverwrite`; binds `Keep` via `draft/prepare` + `expectedBeatId`; truncates uncommitted torn `journal.jsonl` tails via `committed_journal_bytes`. | `PROPOSED` *(confirm on M4 blind re-grade)* |

## 2. Retired Terms
- Legacy dual chat mirror *(retired `0e430a4d`)*
- React Live Bar *(ported to `pc-dom` at `82ef3a5e`)*

## 3. Known Cracks & `ALIGNMENT_DRIFT` Ledger
| ID | Severity | Location (`file:line`) | Honest Description of Crack / Drift | State |
|---|---|---|---|---|
| `P1-1` | `P1` | `libs/rust/dotwork-server/src/sessions/live_draft.rs` & `history_engine/persist.rs` | Restart recovery hydrates ALL persisted non-`main` Takes once per session with per-Take `Missing`/`sha256` baselines and true LCA ancestry; `.pc` disk check always hashes actual disk and only permits 3-way merge when diverged LCA matches baseline AND disk matches `main_head_fps`. | `CLOSED (M4)` |
| `P1-2` | `P1` | `libs/live-bar/src/draftActions.ts` & `LiveDesignBarApp.ts` | `handleRevertDraft()` & `handleToggleCompare()` fail closed on non-OK HTTP / `ok: false` and roll back `compareMode`. | `CLOSED (M2)` |
| `P1-3` | `P1` | `libs/rust/dotwork-server/src/sessions/mod.rs` (`apply_disk_batch_atomic`), `live_draft.rs`, `history_engine/store.rs` | Multi-file disk batch stages all temp files first and performs reverse-rollback on mid-batch I/O errors (note: not OS-crash WAL across power loss mid-rename); `rollback_failed_commit()` pops rejected commits off `undo_stack` so `Redo` never resurrects them. | `CLOSED (M3)` |
| `P1-4` | `P1` | `libs/live-bar/src/{LiveDesignBarApp.ts,draftActions.ts}` & `live_draft.rs` | `Keep` routes through `/draft/prepare`, honors `requireReview` even with empty gallery, fails closed on missing verdict, binds Save via `expectedBeatId`, separates `allowWarnings` from `allowDiskOverwrite`, preserves remaining staged edits (including same-file scoped residuals) on `Detach`/`Fork`, and surfaces regeneration/persistence warnings. | `CLOSED (M4)` |
| `P1-5` | `P1` | `libs/rust/dotwork-server/src/sessions/live_draft.rs` & `history_engine/persist.rs` | `journal.jsonl`/blobs/trees write via `write_file_atomic`; `head.json` records `committed_journal_bytes` so torn incremental journal tails never corrupt previously acknowledged drafts; `draft_baselines.json` writes before `head.json`; `stage`/`discard` fail closed and roll back on persistence I/O error. | `CLOSED (M4)` |
| `P1-6` | `P1` | `libs/rust/dotwork-server/src/mcp/dispatch.rs` & `live_draft.rs` | `dotwork_take commit` defaults both `allowWarnings` and `allowDiskOverwrite` to `false`; `dotwork_take discard` and `dotwork_take_delete` persist deletion via `live_draft_discard` (zero resurrection); `dotwork_apply_slices` reads active Take (hydrating on restart); overlapping AI pin turns check base hashes atomically under the write lock. | `CLOSED (M4)` |
| `CRK-1` | `P2` | `docs/dotwork-product-blueprint.md` | Removed 3 missing plan links and updated §4 to distinguish shipped capabilities from remaining Horizon items. | `CLOSED (M2)` |
| `CRK-2` | `P2` | Wave C monolith decomposition (`748e33d8`) | Landed cleanly in `748e33d8` + `bcadfd21` with 3/3 GREEN CI. | `CLOSED` |
| `CRK-3` | `P2` | `.fractal/*`, `contracts/README.md`, `AGENTS.md`, `scripts/check-walls.mjs` | Added `.fractal/` pointer to `AGENTS.md`, added `libs/live-bar` + `.kt` to walls (`16 web packages`), separated Android CI gate from `check:all`, and added `UC-04` Live Bar durability to `USE-CASES.md`. | `CLOSED (M2)` |
| `CRK-4` | `P2` | `libs/rust/dotwork-server/src/session_routes/mod.rs:93-94,209` | Legacy `/ws` and `/sessions/{id}/ws` coexist beside `/workspaces/{id}/channel`; schedule retirement once all external clients migrate. | `OPEN` |
| `CRK-5` | `P2` | `libs/android/` | Android CI runs JVM + JNI unit tests on the golden `portable-gpu` fixture; live Android emulator GLES frame pixel readback remains `UNVERIFIED`. | `OPEN` |
