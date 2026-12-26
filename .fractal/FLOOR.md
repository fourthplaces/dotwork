# Living Floor & Rulings — Dotwork

> Single authoritative home for settled cross-organ truth in `fourthplaces/dotwork`. Status is a runnable command, never a stale prose sentence.

## Current Baseline
- **Milestone:** `Direct + Dial 9/9 & Single-Authority Consolidation` — Shipped and live-verified all 9/9 Direct + Dial Studio capabilities (`12e57fb5`), consolidated Keep + Exploration promotion onto single `publish_committed_main_two_phase` (`publish_main.rs`), unified Studio preview/staging ownership & History ↔ Variations exclusion (`cadc8dac`), retired legacy per-session WS routes (`CRK-4`), and added `/` → `/studio/` redirect + P2 polish.
- **Product Stance (Settled):** **Single-user, local-first, unshipped `greenfield`** — no multi-tenant cloud-SaaS threat model and no shipped-v1 downgrade obligations. Durability focuses strictly on protecting the local user's workspace files across IDE, Studio, Live Design Bar, and local AI agents.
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
| `2026-12-22 @ 82ef3a5e` | **Live Bar runs on `pc-dom` (zero React, Wall 25d) + 4-platform golden `portable-gpu` fixture** | Eliminates React runtime overhead in embedded Live Bar (`live-bar.js`, verified via `node scripts/build-live-bar.mjs --check`); golden fixture locks Swift Metal pixel render + Web/Android schema/ZIP decode parity. | `SETTLED` |
| `2026-12-22` | **Tinkertank `.machine` owns all Studio/Designer shell state** | Zero `useState`/`useReducer` in `designers/*` shells or `libs/studio/src/containers/` (`AGENTS.md` Rule 6). | `SETTLED` |
| `2026-12-22 @ bcadfd21` | **Paperclip bare prop variant triggers exclude `false` and `null` across all 4 targets** | Matches canonical `paperclip/src/eval.rs` across React (`pc-react`), Direct-DOM (`pc-dom`), SwiftUI 6, and Jetpack Compose. | `SETTLED` |
| `2026-12-24 @ 68a3f12a` | **Single-authority durability & reconciler invariants (`dotwork-workspace-store` + `dotwork-server` + `@dotwork/vite`)** | Single CAS commit point (`publish_cas_locked_with_healer` with `expected_prev_gen` check & `read_head_commit_info_strict`), conflict-aware two-phase disk+CAS Keep/Undo/Redo/Restore rollback, deferred-batch `base_rev` capture + isolated replay + MCP/channel `deferred_batch_rejected` delivery, per-boot unique session IDs, `/events` 404 on unknown sessions, and Vite/Live Bar reconnect + catch-up HMR. | `SETTLED` |
| `2026-12-24` | **Single-user, local-first, unshipped greenfield stance** | The sole user is the author working locally with local AI agents. Do not build or audit multi-tenant cloud-SaaS ACL perimeters or v1 backward-compatibility shims until Dotwork ships to external users. | `SETTLED` |
| `2026-12-24` | **Organ 1 (`dotwork-workspace-core`) + Organ 2 (`dotwork-workspace-store`) + decomposed `sessions/` & `@dotwork/vite` (Walls 15f, 15g, 29–31)** | Pure zero-I/O domain types live in `dotwork-workspace-core`; OS locks, 2PC host-disk recovery (`disk_tx`), and single CAS publication (`publish_cas_locked_with_healer`) live in `dotwork-workspace-store`; Class B runtime previews live in `PreviewCache`; decomposed `dotwork-server` and `libs/vite/src/` modules stay under Wall 31 shrink-only LOC ceilings. | `SETTLED` |
| `2026-12-25 @ 12e57fb5` | **9/9 Direct + Dial Studio capabilities (zero target branching, Tinkertank timers, `pc-dom` `safeUrl` PNG tiles)** | Inline canvas prompt (`⌘J`), canonical `FieldLock` layer/token guardrails, 0ms canvas before/after compare (`Hold \`), universal engine-aware Code & Export drawer (`⇧⌘E`), and universal 3-up Variations gallery (`⇧⌘V`) all run on Paperclip Metal + Tinkertank + Air Rail. Polling machines use state-scoped `on_enter emit pub` + `after <ms> -> state` (no raw JS timers, Wall 2d); variation image previews rasterize to `data:image/png` so `@dotwork/pc-dom` `safeUrl` never strips SVG data URLs. | `SETTLED` |
| `2026-12-26 @ cadc8dac` | **Single-authority main publish (`publish_main.rs`) + unified Studio preview/staging ownership + 5/5 live browser verification** | Both `live_draft/keep.rs` and `sessions/exploration.rs` commit through `publish_committed_main_two_phase` (2PC disk+CAS rollback, non-`.pc` prevalidation, `record_workspace_publication`, `durabilityWarnings`); Studio Dock Tray and Variations Gallery share one `previewStagingVariation`/`keepStagingVariation`/`dismissStagingVariations` owner with `CompiledPayloadHydrator.awaitLatest` and History ↔ Variations mutual exclusion; 5/5 Direct + Dial flows live-verified in browser on `card.pc` with 0 console/HTTP errors. | `SETTLED` |

## 2. Retired Terms
- Legacy dual chat mirror *(retired `0e430a4d`)*
- React Live Bar *(ported to `pc-dom` at `82ef3a5e`)*
- `sessions/disk_tx.rs` and `sessions/live_draft.rs` monoliths *(retired into `dotwork-workspace-store` and `sessions/live_draft/`)*
- Parallel unwired `publish.rs` (`lock_and_observe`/`prepare`/`publish`) and `connectFetchSse` scaffolding *(deleted in favor of live `publish_cas_locked_with_healer` + `disk_tx` and `parseSseBuffer`)*
- Legacy per-session WebSocket routes `/api/dotwork/sessions/ws` and `/api/dotwork/sessions/{id}/ws` *(retired; Swift `DotworkSessionClient` migrated onto canonical `/api/dotwork/workspaces/{id}/channel`; `/ws` retained solely for the multi-session `paperclip-lsp` IDE bridge)*

## 3. Known Cracks & `ALIGNMENT_DRIFT` Ledger
| ID | Severity | Location (`file:line`) | Honest Description of Crack / Drift | State |
|---|---|---|---|---|
| `CRK-1` | `P2` | `docs/dotwork-product-blueprint.md` | Removed 3 missing plan links and updated §4 to distinguish shipped capabilities from remaining Horizon items. | `CLOSED (M2)` |
| `CRK-2` | `P2` | Wave C monolith decomposition (`748e33d8`) | Landed cleanly in `748e33d8` + `bcadfd21` with 3/3 GREEN CI. | `CLOSED` |
| `CRK-3` | `P2` | `.fractal/*`, `contracts/README.md`, `AGENTS.md`, `scripts/check-walls.mjs` | Added `.fractal/` pointer to `AGENTS.md`, added `libs/live-bar` + `.kt` to walls (`16 web packages`), separated Android CI gate from `check:all`, and added `UC-04` Live Bar durability to `USE-CASES.md`. | `CLOSED (M2)` |
| `CRK-4` | `P2` | `libs/rust/dotwork-server/src/session_routes/mod.rs` | Retired legacy `/api/dotwork/sessions/ws` and `/api/dotwork/sessions/{id}/ws` (`drive_session_ws`); migrated Swift `DotworkSessionClient` onto canonical `/api/dotwork/workspaces/{id}/channel`. `/ws` remains solely as the multi-session `paperclip-lsp` IDE bridge. | `CLOSED` |
| `CRK-5` | `P2` | `libs/android/` | Android CI runs JVM golden-fixture decode/ZIP unit tests plus the `arm64-v8a` JNI native library build (`assembleDebug testDebugUnitTest`); live Android emulator JNI execution and GLES frame pixel readback remain `UNVERIFIED`. | `OPEN` |
