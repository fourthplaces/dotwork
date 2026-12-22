# Living Floor & Rulings — Dotwork

> Single authoritative home for settled cross-organ truth in `fourthplaces/dotwork`. Status is a runnable command, never a stale prose sentence.

## Current Baseline
- **Milestone:** `M11 — Scoped Overwrite Guard, Content-Addressed Review Identity, history_apply Disk Flush, CAS fsync Durability, Inline Archive Guard & Strict MCP/Browser Validation` *(pending post-commit blind re-grade)*
- **Conservative Grade:** `UNVERIFIED` *(previous `M10 @ aa59af59`: `6.9 / 11` `FIX BEFORE SHIPPING` across 2-model blind re-grade — Claude `7.0`, Codex `6.9`, CI `51190294771` 3/3 GREEN; reset to `UNVERIFIED` pending M11 commit + 3/3 CI + fresh blind re-grade)*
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
| `2026-12-22 (M2–M11)` | **Live Bar draft recovery, OS-locked fsynced CAS persistence, archive/single-file isolation, content-addressed review guards, and fail-closed Keep/Apply/Revert/Compare** | Holds an OS-backed exclusive `File::lock()` across both hydration reads and Keep generation/disk/head publication, fsyncing blobs, trees, journal appends, `head.json`, and parent directories before pruning old journals; refuses direct Keep/main-apply on both path-backed and inline base64 archives (preserving Takes); binds Keep to both `expectedBeatId` and content-addressed `expectedTreeSha256`; restricts the diverged-`main` disk-baseline exemption strictly to FullGraph 3-way AST merges; flushes `history_apply` onto `main` through the same guarded atomic disk batch + exact `live_beat_id`/Redo rollback; hydrates persisted Takes across all read/history/manifest/prepare endpoints, reports ancestor Takes cleanly as `hasDraft: false`, and strictly validates strategy/guard fields across HTTP, MCP, and `@dotwork/live-bar`. | `PROPOSED` *(confirm on M11 blind re-grade)* |

## 2. Retired Terms
- Legacy dual chat mirror *(retired `0e430a4d`)*
- React Live Bar *(ported to `pc-dom` at `82ef3a5e`)*

## 3. Known Cracks & `ALIGNMENT_DRIFT` Ledger
| ID | Severity | Location (`file:line`) | Honest Description of Crack / Drift | State |
|---|---|---|---|---|
| `P1-1` | `P1` | `libs/rust/dotwork-server/src/sessions/live_draft.rs`, `sessions/mod.rs`, `sessions/history.rs`, `history_engine/persist.rs` | Single-file `.pc` and archive (path-backed & inline base64 `.dotproj`/`.dotwork`) sessions isolate stores and refuse direct Keep/main-apply (preserving Takes); restart recovery holds `acquire_persist_lock`, verifies CAS blob/tree hashes, hydrates persisted Takes on manifest, prepare, read, compile, source-map, and history discovery endpoints, reports ancestor Takes as `hasDraft: false`, and restricts diverged-`main` disk baseline exemptions strictly to FullGraph 3-way AST merges. | `PROPOSED FIX (M11)` |
| `P1-2` | `P1` | `libs/live-bar/src/draftActions.ts` & `LiveDesignBarApp.ts` | `handleRevertDraft()`, `handleToggleCompare()`, `prepareLiveDraftSave()`, and `commitLiveDraftSave()` fail closed on non-OK HTTP, malformed JSON, non-string `diskWrittenPaths` entries, invalid `compatibility`, or incomplete scoped strategies, bind `expectedBeatId` + `expectedTreeSha256`, force review whenever `compatibility !== 'clean'`, and roll back `compareMode`. | `PROPOSED FIX (M11)` |
| `P1-3` | `P1` | `libs/rust/dotwork-server/src/sessions/mod.rs` (`apply_disk_batch_atomic`), `live_draft.rs`, `history.rs`, `tx_commit.rs`, `history_engine/store.rs` | Both `live_draft_save_with_guards` and `history_apply` targeting `main` share destination pre-validation (root containment + duplicate canonical disk targets) and one atomic disk batch (best-effort reverse-rollback on mid-batch I/O errors; not OS-crash WAL across power loss mid-rename); `rollback_failed_commit_with_undo()` restores exact pre-commit `live_beat_id` and Redo stack across Keep, `history_apply`, and `tx_commit`. | `PROPOSED FIX (M11)` |
| `P1-4` | `P1` | `libs/live-bar/src/{LiveDesignBarApp.ts,draftActions.ts}` & `live_draft.rs` | `Keep` routes through `/draft/prepare`, requires non-empty `beatId` + valid `compatibility`, binds both `expectedBeatId` and content-addressed `expectedTreeSha256` across restarts, embeds `requestedScope` & baselines atomically in `head.json`, validates strategy shape before any ancestor shortcut, separates `allowWarnings` from `allowDiskOverwrite`, and preserves same-file scoped residuals. | `PROPOSED FIX (M11)` |
| `P1-5` | `P1` | `libs/rust/dotwork-server/src/sessions/live_draft.rs` & `history_engine/persist.rs` | OS-backed `File::lock()` covers both hydration reads and Keep publication; `write_file_atomic` and journal appends fsync file data (`sync_all()`) and parent directories before publishing `head.json` and pruning old journals; modern heads require `refs["main"] == live_beat_id`, and `load_from_dir_with_meta` verifies every CAS blob/tree hash and rejects dangling refs. | `PROPOSED FIX (M11)` |
| `P1-6` | `P1` | `libs/rust/dotwork-server/src/mcp/dispatch.rs`, `dotwork-mcp-schema`, `dotwork-cli/src/mcp_cmd.rs`, `sessions/history.rs`, `session_routes/{sources_and_pc.rs,history_routes.rs}`, `live_draft.rs` | HTTP and MCP entrypoints reject blank/non-string ref/take/`fromRef`/`fromBeatId`/`expectedBeatId`/`expectedTreeSha256`/`strategy` arguments, expose `includeSharedTokens` & `expectedTreeSha256` in `dotwork_take` (synced in `docs/mcp-coding-schema.lock.json`), protect read-only `git/*` refs, reject offline CLI `takeId` slices before disk writes, and hydrate/persist Take mutations durably. | `PROPOSED FIX (M11)` |
| `CRK-1` | `P2` | `docs/dotwork-product-blueprint.md` | Removed 3 missing plan links and updated §4 to distinguish shipped capabilities from remaining Horizon items. | `CLOSED (M2)` |
| `CRK-2` | `P2` | Wave C monolith decomposition (`748e33d8`) | Landed cleanly in `748e33d8` + `bcadfd21` with 3/3 GREEN CI. | `CLOSED` |
| `CRK-3` | `P2` | `.fractal/*`, `contracts/README.md`, `AGENTS.md`, `scripts/check-walls.mjs` | Added `.fractal/` pointer to `AGENTS.md`, added `libs/live-bar` + `.kt` to walls (`16 web packages`), separated Android CI gate from `check:all`, and added `UC-04` Live Bar durability to `USE-CASES.md`. | `CLOSED (M2)` |
| `CRK-4` | `P2` | `libs/rust/dotwork-server/src/session_routes/mod.rs:93-94,209` | Legacy `/ws` and `/sessions/{id}/ws` coexist beside `/workspaces/{id}/channel`; schedule retirement once all external clients migrate. | `OPEN` |
| `CRK-5` | `P2` | `libs/android/` | Android CI runs JVM + JNI unit tests on the golden `portable-gpu` fixture; live Android emulator GLES frame pixel readback remains `UNVERIFIED`. | `OPEN` |
