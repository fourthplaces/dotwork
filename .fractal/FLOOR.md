# Living Floor & Rulings — Dotwork

> Single authoritative home for settled cross-organ truth in `fourthplaces/dotwork`. Status is a runnable command, never a stale prose sentence.

## Current Baseline
- **Milestone:** `M6 — Atomic Head Metadata Transaction, Source-Anchored .pc Guard, Canonical Single-File Root & End-to-End Keep Validation` *(pending post-commit blind re-grade)*
- **Conservative Grade:** `UNVERIFIED` *(previous `M5 @ a417336b`: `6.2 / 11` `FIX BEFORE SHIPPING` across 2-model blind re-grade — Claude `6.5`, Codex `6.2`; reset to `UNVERIFIED` pending M6 commit + 3/3 CI + fresh blind re-grade)*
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
| `2026-12-22 (M2–M6)` | **Live Bar draft recovery, atomic generation-serialized CAS persistence, unified Take lifecycle, and fail-closed Keep/Revert/Compare** | Serializes persistence with a per-directory lock + strict generation checks before disk writes; embeds baselines & requested scopes atomically inside `head.json`; uses generation-specific journal replacement with an append-only committed prefix; validates all refs on reload; anchors `.pc` first-touch baselines to `main`; uses canonical `pc_root_dir` for single-file imports; enforces scoped strategy & strict `ok === true` response validation end-to-end. | `PROPOSED` *(confirm on M6 blind re-grade)* |

## 2. Retired Terms
- Legacy dual chat mirror *(retired `0e430a4d`)*
- React Live Bar *(ported to `pc-dom` at `82ef3a5e`)*

## 3. Known Cracks & `ALIGNMENT_DRIFT` Ledger
| ID | Severity | Location (`file:line`) | Honest Description of Crack / Drift | State |
|---|---|---|---|---|
| `P1-1` | `P1` | `libs/rust/dotwork-server/src/sessions/live_draft.rs` & `history_engine/persist.rs` | Restart recovery hydrates all persisted non-`main` Takes (including empty named Takes) onto current `main` using persisted LCA diffs, rejects dangling refs, and forces a fresh generation journal rewrite before incremental append; `.pc` first-touch baselines always anchor to `main` (even when `expected_disk_fps` is supplied); single-file `.pc` sessions resolve imports via canonical `pc_root_dir`. | `PROPOSED FIX (M6)` |
| `P1-2` | `P1` | `libs/live-bar/src/draftActions.ts` & `LiveDesignBarApp.ts` | `handleRevertDraft()`, `handleToggleCompare()`, and `commitLiveDraftSave()` fail closed on non-OK HTTP, malformed JSON, missing `diskWrittenPaths`, or `ok !== true`, and roll back `compareMode`. | `PROPOSED FIX (M6)` |
| `P1-3` | `P1` | `libs/rust/dotwork-server/src/sessions/mod.rs` (`apply_disk_batch_atomic`), `live_draft.rs`, `history_engine/store.rs` | Multi-file disk batch stages all temp files first and performs best-effort reverse-rollback on mid-batch I/O errors (note: not OS-crash WAL across power loss mid-rename); `rollback_failed_commit()` pops rejected commits off `undo_stack` so `Redo` never resurrects them. | `CLOSED (M3)` |
| `P1-4` | `P1` | `libs/live-bar/src/{LiveDesignBarApp.ts,draftActions.ts}` & `live_draft.rs` | `Keep` routes through `/draft/prepare`, requires non-empty `beatId`, embeds `requestedScope` & baselines atomically in `head.json`, shows/accepts `detach`/`fork` only with complete `file`+`elementId`, separates `allowWarnings` from `allowDiskOverwrite`, preserves same-file scoped residuals with refreshed baselines, and supports optional `expectedBeatId` on HTTP & MCP. | `PROPOSED FIX (M6)` |
| `P1-5` | `P1` | `libs/rust/dotwork-server/src/sessions/live_draft.rs` & `history_engine/persist.rs` | Per-directory persist lock serializes generation checks + publication; `save_to_dir_with_meta` writes generation-specific `journal-gN.jsonl` and embeds baselines/scopes atomically inside `head.json`; `append_latest_beat_to_dir_with_meta` enforces an append-only committed prefix (`refs` + exact `committed_journal_bytes`) and rewrites on torn tails; corrupt heads, dangling refs, and stale cross-session Keep fail closed before disk writes. | `PROPOSED FIX (M6)` |
| `P1-6` | `P1` | `libs/rust/dotwork-server/src/mcp/dispatch.rs`, `dotwork-cli/src/mcp_cmd.rs`, `sessions/history.rs`, `live_draft.rs` | `dotwork_take`, `dotwork_live_draft_stage`, and `dotwork_apply_slices` reject empty explicit ref/take names; offline CLI rejects `takeId` slices before disk writes; HTTP & MCP Take create/commit/delete persist durably; AI pin reads live disk strictly for unchanged project-root host files and verifies disk freshness under write lock. | `PROPOSED FIX (M6)` |
| `CRK-1` | `P2` | `docs/dotwork-product-blueprint.md` | Removed 3 missing plan links and updated §4 to distinguish shipped capabilities from remaining Horizon items. | `CLOSED (M2)` |
| `CRK-2` | `P2` | Wave C monolith decomposition (`748e33d8`) | Landed cleanly in `748e33d8` + `bcadfd21` with 3/3 GREEN CI. | `CLOSED` |
| `CRK-3` | `P2` | `.fractal/*`, `contracts/README.md`, `AGENTS.md`, `scripts/check-walls.mjs` | Added `.fractal/` pointer to `AGENTS.md`, added `libs/live-bar` + `.kt` to walls (`16 web packages`), separated Android CI gate from `check:all`, and added `UC-04` Live Bar durability to `USE-CASES.md`. | `CLOSED (M2)` |
| `CRK-4` | `P2` | `libs/rust/dotwork-server/src/session_routes/mod.rs:93-94,209` | Legacy `/ws` and `/sessions/{id}/ws` coexist beside `/workspaces/{id}/channel`; schedule retirement once all external clients migrate. | `OPEN` |
| `CRK-5` | `P2` | `libs/android/` | Android CI runs JVM + JNI unit tests on the golden `portable-gpu` fixture; live Android emulator GLES frame pixel readback remains `UNVERIFIED`. | `OPEN` |
