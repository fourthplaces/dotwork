# Living Floor & Rulings — Dotwork

> Single authoritative home for settled cross-organ truth in `fourthplaces/dotwork`. Status is a runnable command, never a stale prose sentence.

## Current Baseline
- **Milestone:** `M8 — Isolated Single-File Draft Stores, Canonical code_root_dir & pc_disk_base_dir, Fork Provenance Inheritance, Redo-Preserving Rollback & Exhaustive Strategy Validation` *(pending post-commit blind re-grade)*
- **Conservative Grade:** `UNVERIFIED` *(previous `M7 @ 866f7c7a`: `6.5 / 11` `FIX BEFORE SHIPPING` across 2-model blind re-grade — Claude `6.6`, Codex `6.5`; reset to `UNVERIFIED` pending M8 commit + 3/3 CI + fresh blind re-grade)*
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
| `2026-12-22 (M2–M8)` | **Live Bar draft recovery, OS-locked generation-serialized Keep/CAS persistence, isolated single-file stores, unified Take lifecycle, and fail-closed Keep/Revert/Compare** | Holds an OS-backed exclusive `File::lock()` across Keep generation verification, disk application, and atomic `head.json` publication (requiring `refs` on modern heads, embedding baselines + requested scopes, with strict M5 `draft_scopes.json` migration); keys single-file draft stores on `source_path`; shares canonical `pc_disk_base_dir()` and `code_root_dir` resolvers across load, fingerprint, write, delete, regen, and sync; inherits baselines & scopes across Take forks; preserves pre-existing Redo on failed Keep; aligns ancestor empty-Take no-op across Prepare & Keep; protects read-only `git/*` refs; enforces exhaustive strategy & non-empty ref validation across HTTP/MCP/browser. | `PROPOSED` *(confirm on M8 blind re-grade)* |

## 2. Retired Terms
- Legacy dual chat mirror *(retired `0e430a4d`)*
- React Live Bar *(ported to `pc-dom` at `82ef3a5e`)*

## 3. Known Cracks & `ALIGNMENT_DRIFT` Ledger
| ID | Severity | Location (`file:line`) | Honest Description of Crack / Drift | State |
|---|---|---|---|---|
| `P1-1` | `P1` | `libs/rust/dotwork-server/src/sessions/live_draft.rs`, `sessions/mod.rs`, `sessions/history.rs`, `history_engine/persist.rs` | Single-file `.pc` sessions key draft stores on `source_path` (zero cross-file bleed); restart recovery hydrates all persisted non-`main`/`git/*` Takes (including empty named Takes and strict M5 legacy `draft_scopes.json`), rejects dangling refs, and forces a fresh generation rewrite before incremental append; Take forks inherit source baselines & requested scopes; `pc_disk_base_dir()` and `code_root_dir` govern load, fingerprint, write, delete, regeneration, and disk sync cleanly. | `PROPOSED FIX (M8)` |
| `P1-2` | `P1` | `libs/live-bar/src/draftActions.ts` & `LiveDesignBarApp.ts` | `handleRevertDraft()`, `handleToggleCompare()`, and `commitLiveDraftSave()` fail closed on non-OK HTTP, malformed JSON, missing `diskWrittenPaths`, or `ok !== true`, and roll back `compareMode`. | `CLOSED (M6)` |
| `P1-3` | `P1` | `libs/rust/dotwork-server/src/sessions/mod.rs` (`apply_disk_batch_atomic`), `live_draft.rs`, `history_engine/store.rs` | Multi-file disk batch stages all temp files first and performs best-effort reverse-rollback on mid-batch I/O errors (note: not OS-crash WAL across power loss mid-rename); `rollback_failed_commit_with_undo()` removes rejected commits while preserving any pre-existing Redo branch; non-`.pc` destinations pre-validate before `apply_prepared_commit`. | `PROPOSED FIX (M8)` |
| `P1-4` | `P1` | `libs/live-bar/src/{LiveDesignBarApp.ts,draftActions.ts}` & `live_draft.rs` | `Keep` routes through `/draft/prepare`, requires non-empty `beatId`, embeds `requestedScope` & baselines atomically in `head.json`, enforces an exhaustive strategy match (`detach`/`fork`/`upstream`) with complete `file`+`elementId` for scoped kinds, separates `allowWarnings` from `allowDiskOverwrite`, preserves same-file scoped residuals with refreshed baselines, aligns ancestor empty-Take no-op across Prepare & Keep, and supports optional `expectedBeatId` on HTTP & MCP. | `PROPOSED FIX (M8)` |
| `P1-5` | `P1` | `libs/rust/dotwork-server/src/sessions/live_draft.rs` & `history_engine/persist.rs` | OS-backed `File::lock()` (`acquire_persist_lock`) spans generation verification, Keep disk writes, and `head.json` publication; `save_to_dir_with_meta` replaces `journal-gN.jsonl` and embeds baselines/scopes atomically inside `head.json`; `append_latest_beat_to_dir_with_meta` enforces an append-only committed prefix (`refs` + exact `committed_journal_bytes`) and rewrites on torn tails; corrupt (`{}` or missing modern `refs`), vanished, or mismatched generations and dangling refs fail closed. | `PROPOSED FIX (M8)` |
| `P1-6` | `P1` | `libs/rust/dotwork-server/src/mcp/dispatch.rs`, `dotwork-cli/src/mcp_cmd.rs`, `sessions/history.rs`, `session_routes/sources_and_pc.rs`, `live_draft.rs` | HTTP (`stage`/`prepare`/`save`/`discard`) and MCP Take entrypoints reject empty explicit ref/take names; read-only `git/*` refs reject create/stage/commit/apply/delete and are skipped on hydration; offline CLI rejects `takeId` slices before disk writes; `history_apply`, `history_prepare`, and `history_check_take_overlap` hydrate before resolving refs and persist Take mutations durably; AI pin reads live disk strictly for unchanged project-root host files and verifies disk freshness under write lock. | `PROPOSED FIX (M8)` |
| `CRK-1` | `P2` | `docs/dotwork-product-blueprint.md` | Removed 3 missing plan links and updated §4 to distinguish shipped capabilities from remaining Horizon items. | `CLOSED (M2)` |
| `CRK-2` | `P2` | Wave C monolith decomposition (`748e33d8`) | Landed cleanly in `748e33d8` + `bcadfd21` with 3/3 GREEN CI. | `CLOSED` |
| `CRK-3` | `P2` | `.fractal/*`, `contracts/README.md`, `AGENTS.md`, `scripts/check-walls.mjs` | Added `.fractal/` pointer to `AGENTS.md`, added `libs/live-bar` + `.kt` to walls (`16 web packages`), separated Android CI gate from `check:all`, and added `UC-04` Live Bar durability to `USE-CASES.md`. | `CLOSED (M2)` |
| `CRK-4` | `P2` | `libs/rust/dotwork-server/src/session_routes/mod.rs:93-94,209` | Legacy `/ws` and `/sessions/{id}/ws` coexist beside `/workspaces/{id}/channel`; schedule retirement once all external clients migrate. | `OPEN` |
| `CRK-5` | `P2` | `libs/android/` | Android CI runs JVM + JNI unit tests on the golden `portable-gpu` fixture; live Android emulator GLES frame pixel readback remains `UNVERIFIED`. | `OPEN` |
