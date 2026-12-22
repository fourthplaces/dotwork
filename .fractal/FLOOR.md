# Living Floor & Rulings — Dotwork

> Single authoritative home for settled cross-organ truth in `fourthplaces/dotwork`. Status is a runnable command, never a stale prose sentence.

## Current Baseline
- **Milestone:** `M10 — Archive Keep Refusal & Full Isolation, Duplicate Disk-Destination Guard, Single-File Engines Root & Read-Path Hydration` *(pending post-commit blind re-grade)*
- **Conservative Grade:** `UNVERIFIED` *(previous `M9 @ 38951c0d`: `6.5 / 11` `FIX BEFORE SHIPPING` across 2-model blind re-grade — Claude `6.5`, Codex `6.5`; reset to `UNVERIFIED` pending M10 commit + 3/3 CI + fresh blind re-grade)*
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
| `2026-12-22 (M2–M10)` | **Live Bar draft recovery, OS-locked generation-serialized CAS persistence, archive/single-file isolation, canonical disk-destination guards, and fail-closed Keep/Revert/Compare** | Holds an OS-backed exclusive `File::lock()` across Keep generation verification, disk writes, and atomic `head.json` publication (requiring `refs["main"] == live_beat_id` on modern heads, verifying CAS blob/tree hashes on reload, embedding baselines + requested scopes with strict M5 migration); keys single-file `.pc` and archive (`.dotproj`/`.dotwork`) draft stores on `source_path`, refuses Keep directly on packed archives (preserving Takes and never mapping archive keys to loose parent files); routes `code/*` and `engines/*` explicitly by session mode and rejects duplicate canonical disk destinations before commit; carries exact fork provenance, restores exact `live_beat_id` + Redo stack on failed Keep/tx_commit, hydrates persisted Takes on all read/compile/source-map endpoints, and enforces exhaustive strategy & non-empty ref validation across HTTP/MCP/browser. | `PROPOSED` *(confirm on M10 blind re-grade)* |

## 2. Retired Terms
- Legacy dual chat mirror *(retired `0e430a4d`)*
- React Live Bar *(ported to `pc-dom` at `82ef3a5e`)*

## 3. Known Cracks & `ALIGNMENT_DRIFT` Ledger
| ID | Severity | Location (`file:line`) | Honest Description of Crack / Drift | State |
|---|---|---|---|---|
| `P1-1` | `P1` | `libs/rust/dotwork-server/src/sessions/live_draft.rs`, `sessions/mod.rs`, `sessions/history.rs`, `history_engine/persist.rs` | Single-file `.pc` and archive (`.dotproj`/`.dotwork`) sessions key draft stores on `source_path`; archives never resolve any workspace key to loose parent files and refuse Keep fail-closed (preserving the Take); restart recovery verifies CAS blob/tree hashes, hydrates non-`main`/`git/*` Takes on manifest, prepare, read, compile, and source-map endpoints, and forces a fresh generation rewrite before incremental append; explicit-ref Take forks inherit exact source baselines & scopes; `pc_disk_base_dir()`, `code_root_dir`, and `engines_root_dir` govern disk routing. | `PROPOSED FIX (M10)` |
| `P1-2` | `P1` | `libs/live-bar/src/draftActions.ts` & `LiveDesignBarApp.ts` | `handleRevertDraft()`, `handleToggleCompare()`, and `commitLiveDraftSave()` fail closed on non-OK HTTP, malformed JSON, missing `diskWrittenPaths`, incomplete scoped strategies, or `ok !== true`, and roll back `compareMode`. | `CLOSED (M6/M9)` |
| `P1-3` | `P1` | `libs/rust/dotwork-server/src/sessions/mod.rs` (`apply_disk_batch_atomic`), `live_draft.rs`, `tx_commit.rs`, `history_engine/store.rs` | Multi-file disk batch stages temp files first with best-effort reverse-rollback on mid-batch I/O errors (note: not OS-crash WAL across power loss mid-rename); `rollback_failed_commit_with_undo()` restores the exact pre-commit `live_beat_id` and pre-existing Redo stack in both `live_draft_save_checked` and `tx_commit.rs`; all destination paths (including duplicate canonical disk target collisions across keys) pre-validate before `apply_prepared_commit`. | `PROPOSED FIX (M10)` |
| `P1-4` | `P1` | `libs/live-bar/src/{LiveDesignBarApp.ts,draftActions.ts}` & `live_draft.rs` | `Keep` routes through `/draft/prepare`, requires non-empty `beatId`, embeds `requestedScope` & baselines atomically in `head.json`, validates strategy shape (`detach`, `fork`, `upstream`, requiring `file`+`elementId` for `detach`/`fork`/`upstream(includeSharedTokens:false)`) before any ancestor shortcut, separates `allowWarnings` from `allowDiskOverwrite`, preserves same-file scoped residuals, and supports optional `expectedBeatId` on HTTP & MCP. | `PROPOSED FIX (M10)` |
| `P1-5` | `P1` | `libs/rust/dotwork-server/src/sessions/live_draft.rs` & `history_engine/persist.rs` | OS-backed `File::lock()` spans Keep generation check, disk writes, and `head.json` publication; `save_to_dir_with_meta` writes generation-specific `journal-gN.jsonl` and embeds baselines/scopes atomically in `head.json`; `append_latest_beat_to_dir_with_meta` enforces an append-only committed prefix and rewrites on torn tails; modern heads require `refs["main"] == live_beat_id`, and `load_from_dir_with_meta` verifies every CAS blob/tree hash and rejects dangling refs. | `PROPOSED FIX (M10)` |
| `P1-6` | `P1` | `libs/rust/dotwork-server/src/mcp/dispatch.rs`, `dotwork-cli/src/mcp_cmd.rs`, `sessions/history.rs`, `session_routes/{sources_and_pc.rs,history_routes.rs}`, `live_draft.rs` | HTTP (`stage`/`prepare`/`save`/`discard`/`pin-turn`/`create_take`) and MCP Take entrypoints reject empty explicit ref/take/`fromRef`/`fromBeatId` names, support explicit HTTP `fromRef`, avoid false ambiguity on `main`'s beat ID, protect read-only `git/*` refs, reject offline CLI `takeId` slices before disk writes, and hydrate/persist Take mutations durably. | `PROPOSED FIX (M10)` |
| `CRK-1` | `P2` | `docs/dotwork-product-blueprint.md` | Removed 3 missing plan links and updated §4 to distinguish shipped capabilities from remaining Horizon items. | `CLOSED (M2)` |
| `CRK-2` | `P2` | Wave C monolith decomposition (`748e33d8`) | Landed cleanly in `748e33d8` + `bcadfd21` with 3/3 GREEN CI. | `CLOSED` |
| `CRK-3` | `P2` | `.fractal/*`, `contracts/README.md`, `AGENTS.md`, `scripts/check-walls.mjs` | Added `.fractal/` pointer to `AGENTS.md`, added `libs/live-bar` + `.kt` to walls (`16 web packages`), separated Android CI gate from `check:all`, and added `UC-04` Live Bar durability to `USE-CASES.md`. | `CLOSED (M2)` |
| `CRK-4` | `P2` | `libs/rust/dotwork-server/src/session_routes/mod.rs:93-94,209` | Legacy `/ws` and `/sessions/{id}/ws` coexist beside `/workspaces/{id}/channel`; schedule retirement once all external clients migrate. | `OPEN` |
| `CRK-5` | `P2` | `libs/android/` | Android CI runs JVM + JNI unit tests on the golden `portable-gpu` fixture; live Android emulator GLES frame pixel readback remains `UNVERIFIED`. | `OPEN` |
