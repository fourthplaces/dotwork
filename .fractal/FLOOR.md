# Living Floor & Rulings — Dotwork

> Single authoritative home for settled cross-organ truth in `fourthplaces/dotwork`. Status is a runnable command, never a stale prose sentence.

## Current Baseline
- **Milestone:** `M5 — Generation-Consistent CAS Persistence, Unified Take Ownership & Disk-Freshness Guard` *(pending post-commit blind re-grade)*
- **Conservative Grade:** `UNVERIFIED` *(previous `M4 @ 54554156`: `6.0 / 11` `FIX BEFORE SHIPPING` across 2-model blind re-grade — Claude `6.0`, Codex `6.5`; reset to `UNVERIFIED` pending M5 commit + 3/3 CI + fresh blind re-grade)*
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
| `2026-12-22 (M2–M5)` | **Live Bar draft recovery, generation-consistent CAS persistence, unified Take lifecycle, and fail-closed Keep/Revert/Compare** | Writes immutable generation-stamped `journal-gN.jsonl` before publishing `head.json`; forces fresh generation after restart hydration or torn tails; fails closed on corrupt persisted stores and stale cross-session generations; unifies Take create/delete/stage/save/prepare; verifies disk freshness & persisted `requestedScope` across restarts. | `PROPOSED` *(confirm on M5 blind re-grade)* |

## 2. Retired Terms
- Legacy dual chat mirror *(retired `0e430a4d`)*
- React Live Bar *(ported to `pc-dom` at `82ef3a5e`)*

## 3. Known Cracks & `ALIGNMENT_DRIFT` Ledger
| ID | Severity | Location (`file:line`) | Honest Description of Crack / Drift | State |
|---|---|---|---|---|
| `P1-1` | `P1` | `libs/rust/dotwork-server/src/sessions/live_draft.rs` & `history_engine/persist.rs` | Restart recovery hydrates all persisted non-`main` Takes onto current `main` using true persisted LCA diffs and forces a fresh generation journal rewrite before any subsequent incremental append; `.pc` disk check always hashes actual disk and anchors uningested `.pc` stages against `main`. | `PROPOSED FIX (M5)` |
| `P1-2` | `P1` | `libs/live-bar/src/draftActions.ts` & `LiveDesignBarApp.ts` | `handleRevertDraft()` & `handleToggleCompare()` fail closed on non-OK HTTP, malformed JSON, or `ok !== true`, and roll back `compareMode`. | `CLOSED (M2/M5)` |
| `P1-3` | `P1` | `libs/rust/dotwork-server/src/sessions/mod.rs` (`apply_disk_batch_atomic`), `live_draft.rs`, `history_engine/store.rs` | Multi-file disk batch stages all temp files first and performs best-effort reverse-rollback on mid-batch I/O errors (note: not OS-crash WAL across power loss mid-rename); `rollback_failed_commit()` pops rejected commits off `undo_stack` so `Redo` never resurrects them. | `CLOSED (M3)` |
| `P1-4` | `P1` | `libs/live-bar/src/{LiveDesignBarApp.ts,draftActions.ts}` & `live_draft.rs` | `Keep` routes through `/draft/prepare`, requires non-empty `beatId`, persists `requestedScope` across reloads/restarts, rejects incomplete `detach`/`fork` strategies, separates `allowWarnings` from `allowDiskOverwrite`, preserves same-file scoped residuals with refreshed baselines, and supports optional `expectedBeatId` on HTTP & MCP. | `PROPOSED FIX (M5)` |
| `P1-5` | `P1` | `libs/rust/dotwork-server/src/sessions/live_draft.rs` & `history_engine/persist.rs` | `save_to_dir` writes immutable `journal-gN.jsonl` before publishing `head.json`; `append_latest_beat_to_dir` verifies `refs` + exact physical journal length (`committed_journal_bytes`) and falls back to a fresh generation on torn tails; corrupt stores and stale cross-session generations fail closed without overwriting. | `PROPOSED FIX (M5)` |
| `P1-6` | `P1` | `libs/rust/dotwork-server/src/mcp/dispatch.rs`, `sessions/history.rs`, `live_draft.rs` | `dotwork_take` rejects empty explicit `refName` and defaults `allowWarnings`/`allowDiskOverwrite` to `false`; HTTP & MCP Take create/delete unify on durable hydration/persistence; `dotwork_apply_slices` checks base hashes + disk fingerprints + preflight `ok === true` and rejects `foundation` in Take mode; AI pin reads live disk for unchanged host files and verifies disk freshness under write lock. | `PROPOSED FIX (M5)` |
| `CRK-1` | `P2` | `docs/dotwork-product-blueprint.md` | Removed 3 missing plan links and updated §4 to distinguish shipped capabilities from remaining Horizon items. | `CLOSED (M2)` |
| `CRK-2` | `P2` | Wave C monolith decomposition (`748e33d8`) | Landed cleanly in `748e33d8` + `bcadfd21` with 3/3 GREEN CI. | `CLOSED` |
| `CRK-3` | `P2` | `.fractal/*`, `contracts/README.md`, `AGENTS.md`, `scripts/check-walls.mjs` | Added `.fractal/` pointer to `AGENTS.md`, added `libs/live-bar` + `.kt` to walls (`16 web packages`), separated Android CI gate from `check:all`, and added `UC-04` Live Bar durability to `USE-CASES.md`. | `CLOSED (M2)` |
| `CRK-4` | `P2` | `libs/rust/dotwork-server/src/session_routes/mod.rs:93-94,209` | Legacy `/ws` and `/sessions/{id}/ws` coexist beside `/workspaces/{id}/channel`; schedule retirement once all external clients migrate. | `OPEN` |
| `CRK-5` | `P2` | `libs/android/` | Android CI runs JVM + JNI unit tests on the golden `portable-gpu` fixture; live Android emulator GLES frame pixel readback remains `UNVERIFIED`. | `OPEN` |
