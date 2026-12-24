# Active Plan: Clean-Room Organ & Seam Refactor (Phases 0–7)

> **Status:** `SHIP THE PLAN` (`9.0 / 11` independent blind audit at baseline `f46bbeb4` — 0 P0, 0 blocking P1).
> **Current Phase:** **Phase 4 Complete — Ready for Phase 5 (Remaining 12 Planners, `PreviewCache`, `session.refresh_from_cas`, Legacy Funnel Deletion & Wall 29)**.
> **Rule:** Keep **one installed live authority** at every phase boundary. Every phase exits `0` on `RUSTC_WRAPPER='' DEVELOPER_DIR=/Applications/Xcode.app/Contents/Developer pnpm check:all`. Remove this file and the `AGENTS.md` pointer once all seams graduate to `.fractal/FLOOR.md` and `contracts/`.

---

## 1. Nine-Organ Architecture & Crate Boundaries

1. **Organ 1 — `dotwork-workspace-core` (Pure, zero I/O, zero `paperclip`):** 4 typed path domains, `PcIncarnationHistory` + `AncestorSelector`, pure plain-data types (`DesignMembership`, `DesignMemberRef`, `SlotAssetRef`, `CompanionFileState`, `RefVisibility`, `RefEntryV2`, `BeatVisibility`, `EdgeDisclosure`, `DiskExpectation`, `DeclassifiedDescriptions`, `Invalidation`, `ReaderContext`/`ReaderAuth`/`ChannelPolicy`), and pure `ReachableBlobs` / `AuthorizedReachability` traits.
2. **Organ 2 — `dotwork-workspace-store` (OS boundary, zero `dotwork-server`):** `PersistDirGuard` (`.dotwork-persist.lock`), host-global `SortedPhysicalDestGuards` (all 6 guarantees: OS `flock`, process condvar, canonical sorted paths, bounded deadlines, active-owner markers, foreign-owner recovery), `PhysicalPathResolver` + absolute store-root reservation, plain-data `CasPublicationRequest` (with read-only blob-healing provider), `lock_and_observe() -> LockedObservation` (carrying `prev_committed_tx_ids` + `prev_journal_len`), `prepare(CasPublicationRequest, LockedObservation) -> Result<PreparedPublication, PrepareError>` (compile-time requiring `&PersistDirGuard` for every journaled host or CAS write), `publish(PreparedPublication) -> PublishOutcome`, spill-cache flush & orphan cleanup, plus re-exported fault-injection hooks for `tests/live_draft_session.rs`.
3. **Organ 3 — `dotwork-server::mutation`:** Atomic `InstalledWorkspace` (Bucket 1 below), `AdmissionEnvelope`, Phase 0.5 (`ensure_hydrated` + in-memory exact-hash check) through Phase 7 coordinator (`lock_and_observe` -> `seal` -> `prepare` -> `publish` + atomic `CollaborationDelta`), all 13 planner families + `SameBackingSavePlan` / `RemoteArchiveExport`, typed `DiskExpectation` guard, `DeferredBatch` replay, `StreamSlotKey` lifecycle, `open_session`-only startup classifier, plus `history_engine` implementing core's pure reachability traits.
4. **Organ 4 — `dotwork-server::projection`:** `ReaderAuthorizedGraphView` (27 surfaces, parent+merge+graft+beat-content disclosure through compaction), Per-Incarnation `OutboxDispatcher` (single emitter) + safe replay cursor, LiveView registry + unified deadline timer, lossless Studio compatibility projector.
5. **Organ 5 — `dotwork-server::collaboration`:** `Session`'s `CollaborationState` (`roster`, `reconciler_coordination`, `room`, `doodle`, `staging`) mutated via `CollaborationStatePlan` + atomic Phase 7 `CollaborationDelta` (60Hz presence exempted on read lock + roster mutex per `sessions/mod.rs:282–316`).
6. **Organ 6 — `dotwork-server::streaming`:** Audience-scoped `streaming_pc_buffers`, audience-partitioned `live_html_cache`, Class B ephemeral `PreviewCache` (retired from Merkle tree; Class A authored `preview.png` kept versioned), live capture orchestration with reader revalidation.
7. **Organ 7 — `dotwork-server::routes`:** Thin HTTP, WS, Channel, SSE, LiveView, MCP adapters accepting ONLY typed projected DTOs.
8. **Organ 8 — `@dotwork/bundler-core` & `@dotwork/live-bar`:** Scoped `(authorityInstanceId, sessionIncarnation, resolvedRef)` manifest fence, shared `fetch`-SSE transport, Tinkertank `draftOverlay.machine` with compound operation permit + `"r:"`/`"o:"` maps, `LiveBar` state core (`<= 40,000` UTF-8 bytes minified Tinkertank gate or pure reducer, preserving `LiveDesignBarApp.ts` entry adapter).
9. **Organ 9 — `@dotwork/vite`:** 7-module HMR adapter (`stage.ts` + `index.ts`, `overlayBridge.ts`, `hmrRouter.ts`, `moduleCompiler.ts`, `depGraph.ts`, `htmlInjector.ts`) with 4-identity import propagation & compiler-resolved `(resolvedRef, pcRel)` dep graph.

---

## 2. Exhaustive 74 / 74 `Session` Field-Bucket Table (`sessions/mod.rs:401–600`)

Every field on `Session` (`73 pub` + `1` private `last_style_id` = `74` total) belongs to **exactly one** ownership bucket:

| # | Field (`sessions/mod.rs`) | Visibility | Target Bucket | Sub-Owner / Notes |
|---:|---|---|---|---|
| 1 | `id` | `pub` | Immutable Config | Session identity (frozen at open) |
| 2 | `incarnation` | `pub` | Immutable Config | Monotonic session incarnation (frozen at open) |
| 3 | `title` | `pub` | **Bucket 1 — `InstalledWorkspace`** | `WorkspaceTxPlan` (`title.set`, `MemoryOnly`) |
| 4 | `engine` | `pub` | **Bucket 1 — `InstalledWorkspace`** | Active engine spec |
| 5 | `render_module_id` | `pub` | **Bucket 1 — `InstalledWorkspace`** | Active render module (in rollback snapshot) |
| 6 | `source_path` | `pub` | Immutable Config | `WorkspaceBacking` |
| 7 | `project_root` | `pub` | Immutable Config | `WorkspaceBacking` |
| 8 | `project_fonts` | `pub` | **Bucket 1 — `InstalledWorkspace`** | Compiler/provenance inputs |
| 9 | `project_global_styles` | `pub` | **Bucket 1 — `InstalledWorkspace`** | Compiler/provenance inputs |
| 10 | `project_assets_policy` | `pub` | **Bucket 1 — `InstalledWorkspace`** | Asset resolution policy |
| 11 | `project_targets` | `pub` | **Bucket 1 — `InstalledWorkspace`** | Target emission config |
| 12 | `epoch` | `pub` | **Bucket 1 — `InstalledWorkspace`** | `counters.epoch` (init `1`) |
| 13 | `rev` | `pub` | **Bucket 1 — `InstalledWorkspace`** | `counters.main_rev` (init `1`) |
| 14 | `active_design_id` | `pub` | **Bucket 1 — `InstalledWorkspace`** | Active design selection |
| 15 | `designs` | `pub` | **Bucket 1 — `InstalledWorkspace`** | `DesignCatalogPlan` (replaces direct `export.rs:29` push) |
| 16 | `removed_designs` | `pub` | **Bucket 1 — `InstalledWorkspace`** | Undo/Restore archive (superseded by CAS `DesignMemberRef`) |
| 17 | `sources` | `pub` | **Bucket 1 — `InstalledWorkspace`** | Immutable attachments / source catalog |
| 18 | `pc_entries` | `pub` | **Bucket 1 — `InstalledWorkspace`** | Discovered `.pc` entrypoints |
| 19 | `workspace` | `pub` | **Bucket 1 — `InstalledWorkspace`** | `WorkspaceDocumentStore` + `GraphHistoryStore` |
| 20 | `html_cache` | `pub` | **Bucket 2 — `DerivedCaches`** | Committed HTML lowering cache |
| 21 | `live_html_cache` | `pub` | **Bucket 2 — `DerivedCaches`** | Partitioned by `audience_key` in Phase 6 |
| 22 | `compile_cache` | `pub` | **Bucket 2 — `DerivedCaches`** | Keyed by full compile input tuple in Phase 6 |
| 23 | `pc_ast_cache` | `pub` | **Bucket 2 — `DerivedCaches`** | Content-hashed parsed AST cache |
| 24 | `diagnostics_cache` | `pub` | **Bucket 2 — `DerivedCaches`** | `validate_graph` diagnostics cache |
| 25 | `mount_index` | `pub` | **Bucket 2 — `DerivedCaches`** | Cross-target `<Mount>` dependency index |
| 26 | `streaming_pc_buffers` | `pub` | **Bucket 4 — `OperationalState`** | Organ 6 audience-scoped streaming overlays |
| 27 | `stream_slot_gens` | `pub` | **Bucket 4 — `OperationalState`** | Organ 6 stream reservation tokens |
| 28 | `committing_stream_slots` | `pub` | **Bucket 4 — `OperationalState`** | Organ 6 in-flight stream exclusion set |
| 29 | `last_streaming_overlay_emit_ms` | `pub` | **Bucket 4 — `OperationalState`** | Organ 6 30fps coalesce timestamps |
| 30 | `room` | `pub` | **Bucket 3 — `CollaborationState`** | Organ 5 (`CollaborationStatePlan` + leaf locks) |
| 31 | `doodle` | `pub` | **Bucket 3 — `CollaborationState`** | Organ 5 (`CollaborationStatePlan`) |
| 32 | `focus` | `pub` | **Bucket 4 — `OperationalState`** | Volatile UI focus state |
| 33 | `roster` | `pub` | **Bucket 3 — `CollaborationState`** | Organ 5 (60Hz presence read-lock exempted) |
| 34 | `staging` | `pub` | **Bucket 3 — `CollaborationState`** | Organ 5 (projected via `ReaderContext`) |
| 35 | `reconciler` | `pub` | **SPLIT: Bucket 1 + Bucket 3** | Commit history (`touches`, `per_actor_undo`, `retained_rev_floor`) -> **Bucket 1** `reconciler_commit_history`; leases / hard `FieldLock`s / deferred queue -> **Bucket 3** `reconciler_coordination` |
| 36 | `recent_studio_pc_hashes` | `pub` | **Bucket 1 — `InstalledWorkspace`** | `host_scan_evidence` |
| 37 | `pc_incarnations` | `pub` | **Bucket 1 — `InstalledWorkspace`** | `incarnations` (`PcIncarnationHistory`) |
| 38 | `last_flushed_disk_pc` | `pub` | **Bucket 1 — `InstalledWorkspace`** | `host_scan_evidence` |
| 39 | `last_git_head` | `pub` | **Bucket 1 — `InstalledWorkspace`** | `host_scan_evidence` |
| 40 | `next_durable_seq` | `pub` | **Bucket 4 — `OperationalState`** | Owned by `Arc<OutboxDispatcher>` |
| 41 | `durable_log` | `pub` | **Bucket 4 — `OperationalState`** | Owned by `Arc<OutboxDispatcher>` |
| 42 | `runtime_errors` | `pub` | **Bucket 4 — `OperationalState`** | Volatile dev runtime error ring |
| 43 | `draft_disk_baselines` | `pub` | **Bucket 1 — `InstalledWorkspace`** | `draft_provenance` (`PersistedDraftMeta`) |
| 44 | `beat_disk_baselines` | `pub` | **Bucket 1 — `InstalledWorkspace`** | `draft_provenance` (`PersistedDraftMeta`) |
| 45 | `beat_host_disk_images` | `pub` | **Bucket 1 — `InstalledWorkspace`** | `draft_provenance` (`PersistedDraftMeta`, CAS blob refs in Phase 2) |
| 46 | `removed_pc_companions` | `pub` | **Bucket 1 — `InstalledWorkspace`** | `host_scan_evidence` |
| 47 | `tracked_companion_disk_fps` | `pub` | **Bucket 1 — `InstalledWorkspace`** | `host_scan_evidence` |
| 48 | `initial_host_disk_fps` | `pub` | **Bucket 1 — `InstalledWorkspace`** | `host_scan_evidence` |
| 49 | `initial_host_scan_complete` | `pub` | **Bucket 1 — `InstalledWorkspace`** | `host_scan_evidence` |
| 50 | `initial_host_unscanned_files` | `pub` | **Bucket 1 — `InstalledWorkspace`** | `host_scan_evidence` |
| 51 | `initial_host_unscanned_dirs` | `pub` | **Bucket 1 — `InstalledWorkspace`** | `host_scan_evidence` |
| 52 | `draft_pending_deletes` | `pub` | **Bucket 1 — `InstalledWorkspace`** | `draft_provenance` (`PersistedDraftMeta`) |
| 53 | `last_disk_flushed_non_pc` | `pub` | **Bucket 1 — `InstalledWorkspace`** | `draft_provenance` (`PersistedDraftMeta`) |
| 54 | `draft_requested_scopes` | `pub` | **Bucket 1 — `InstalledWorkspace`** | `draft_provenance` (`PersistedDraftMeta`) |
| 55 | `draft_hydrated_meta_conflicts` | `pub` | **Bucket 1 — `InstalledWorkspace`** | `draft_provenance` (`PersistedDraftMeta`) |
| 56 | `beat_hydrated_meta_conflicts` | `pub` | **Bucket 1 — `InstalledWorkspace`** | `draft_provenance` (`PersistedDraftMeta`) |
| 57 | `persisted_drafts_hydrated` | `pub` | **Bucket 1 — `InstalledWorkspace`** | `counters` |
| 58 | `persisted_draft_needs_full_rewrite` | `pub` | **Bucket 1 — `InstalledWorkspace`** | `counters` |
| 59 | `persisted_draft_generation` | `pub` | **Bucket 1 — `InstalledWorkspace`** | `counters` |
| 60 | `persisted_draft_head_exists` | `pub` | **Bucket 1 — `InstalledWorkspace`** | `counters` |
| 61 | `pc_root_dir` | `pub` | Immutable Config | `WorkspaceBacking` |
| 62 | `pc_allowed_dirs` | `pub` | Immutable Config | `WorkspaceBacking` |
| 63 | `single_file_watched_pc_rels` | `pub` | **Bucket 1 — `InstalledWorkspace`** | `host_scan_evidence` |
| 64 | `watched_disk_pc_rels` | `pub` | **Bucket 1 — `InstalledWorkspace`** | `host_scan_evidence` |
| 65 | `admitted_deep_disk_pc_rels` | `pub` | **Bucket 1 — `InstalledWorkspace`** | `host_scan_evidence` |
| 66 | `admitted_deep_disk_code_paths` | `pub` | **Bucket 1 — `InstalledWorkspace`** | `host_scan_evidence` |
| 67 | `watched_disk_code_fps` | `pub` | **Bucket 1 — `InstalledWorkspace`** | `host_scan_evidence` |
| 68 | `pc_key_is_project_relative` | `pub` | Immutable Config | `WorkspaceBacking` |
| 69 | `observed_project_manifest` | `pub` | **Bucket 1 — `InstalledWorkspace`** | `observed_manifest` |
| 70 | `code_root_dir` | `pub` | Immutable Config | `WorkspaceBacking` |
| 71 | `engines_root_dir` | `pub` | Immutable Config | `WorkspaceBacking` |
| 72 | `is_inline_archive` | `pub` | Immutable Config | `WorkspaceBacking` |
| 73 | `managed_web_stage` | `pub` | **Bucket 4 — `OperationalState`** | Managed child subprocess handle |
| 74 | `last_style_id` | private | **Bucket 1 — `InstalledWorkspace`** | Last applied style ID (in rollback snapshot) |

*(Note: `workspace_taste` lives in `ExplorationService` at `libs/rust/dotwork-server/src/exploration/service.rs:317`, NOT on `Session`, and is governed by Planner #13 `ArtifactStorePlan` using host-global leaf locks.)*

---

## 3. Complete 13-Planner Writer Inventory & CAS-Head-Owned Boundary

**Orthogonal Rules:**
- **Needs `PersistDirGuard` (`.dotwork-persist.lock`):** EVERY journaled host write (`HostOnly` + `HostAndCas`) AND EVERY CAS write (`CasOnly`).
- **Checks & Bumps `cas_generation`:** CAS-Head-Owned Operations ONLY (rows marked **Yes** below). Routine edits (`ReconcilePlan`), non-CAS `WorkspaceTxPlan`, watcher (`ExternalObservePlan`), streams (`StreamCommitPlan`), and exploration candidates stay `HostOnly` / `MemoryOnly` so hydrated peer sessions NEVER lock each other out (UC-05).

| # | Planner | Covered Writers | Persist Lock | CAS Head |
|---:|---|---|---|---|
| 1 | `ReconcilePlan` | Reconciled `.pc`/doc/meta ops, `write_pc_file_reconciled`, MCP/channel edits, `apply_staged` | Yes (host) | No (`HostOnly`/`MemoryOnly`) |
| 2 | `WorkspaceTxPlan` | Direct workspace txs, `sources.rs:764–785`, `dotwork.toml` lint, `title.set` (`MemoryOnly`), synthesis, designer/vision/paint, exploration promotion, **`cue.fire` & `pc.selectEntry`** (`CasOnly`/`HostAndCas`) | Yes (host/CAS) | Only `cue.fire`/`pc.selectEntry` |
| 3 | `KeepTakePlan` | `live_draft_save`, selective graft Keep, **`history_apply_with_guards(target = main)`** (`history.rs:1375,1881,1952`) | Yes | **Yes** (`HostAndCas`) / `Refused` (archive) |
| 4 | `ComposeHistoryPlan` | `stage_take`, `live_draft_edit`, `discard_take`, **`history_confirm_take_metadata`** (`history.rs:918,1072`), non-main `compose`/`graft`/`branch`/`fork`; exploration candidates (`MemoryOnly`) | Yes (Take/CAS) | **Yes** (`CasOnly` for Take/CAS); `MemoryOnly` for exploration |
| 5 | `NavigateMainPlan` | `undo`, `redo`, `restore_to_beat_or_cursor`, `checkout_beat` + **`session.refresh_from_cas`** (Phase 5) | Yes | **Yes** (`HostAndCas` whenever persist anchor exists) |
| 6 | `ExternalObservePlan` | Watcher edits, deletions, invalid `.pc` source commit, gross rewrites (atomic `CollaborationDelta`), Git branch switches, cooperating 3-way merges (`ObservedInput`) | Yes (3-way merge) | No (`HostOnly`/`MemoryOnly`) |
| 7 | `StreamCommitPlan` | Whole-file (`pc_live.rs:3043–3136`) AND component-slice (`shotgun.rs:1685–1693` -> `upsert_ui_slices`) | Yes (host) | No (`HostOnly`/`MemoryOnly`) |
| 8 | `DesignCatalogPlan` | Add/remove/reorder/update designs, direct import (`export.rs:29`), `driver.set` (`MemoryOnly`), **`design.select` & `design.remove`** (`room_commands.rs:674,1678`), `Explicit` UID membership | Yes (host/CAS) | Only `design.select`/`design.remove` & staged Take |
| 9 | `CompactionPlan` | Manual `history_compact_session` (`history.rs:2428`) & forced full CAS rewrite | Yes | **Yes** (`CasOnly`, synchronous full rewrite) |
| 10 | `GitHistoryImportPlan` | `POST /history/import-git` & fresh Git-backed startup seeding | Yes (anchor) | Iff locked `disk_cas_gen.is_some()` |
| 11 | `HistoryAnnotationPlan` | `bookmark_beat` & `add_beat_note` (`history.rs:2106,2118`) | Yes (anchor) | Iff locked `disk_cas_gen.is_some()` |
| 12 | `CollaborationStatePlan` | Join, resume, disconnect, role/delegation change, TTL expiry, leases, `FieldLock`s, room, doodle, staging (60Hz presence read-lock exempted) | Leaf locks (`room/*`) | No (`MemoryOnly`/`RoomSidecarOnly`) |
| 13 | `ArtifactStorePlan` | Exploration records (`service.rs:432–448`), exploration artifact blobs (`artifacts.rs:132–160`), `workspace_taste` (`service.rs:317,450–469`), channel blobs (`channel/storage.rs:165–176`) | Leaf locks only (no `SessionWriteGuard` needed on `ExplorationService`) | No (`ArtifactSidecarOnly`/`MemoryOnly`) |
| — | `SameBackingSavePlan` / `RemoteArchiveExport` | Embedded/Desktop directory save (`embedded.rs:503–510`, Desktop `lib.rs:1197,1424`) vs Save-As / `.dotproj` archive packing | Yes (same-backing) / leaf version check (remote) | No (`HostOnly`/`ArchiveExport`) |

---

## 4. Behavioral Migration Ledger (Explicit Rulings & Test Migrations)

| Item | Live Location | Planned Behavior / Migration | Target Phase |
|---|---|---|---|
| **Always-locked `open_session` fixture** | `tests/live_draft_session.rs:757–775` | Migrated in Phase 3 to inject persistence failure *below* the lock directory (`<persist_dir>/blobs`) while preserving every rollback & failed-stage assertion (Gate B1). | Phase 3 (Done) |
| **Stage-only 1-entry `ResumedExact` fixtures** | `tests/live_draft_session.rs:3645,11907,14611` | Gate A1 preserves exact stage-only Take beat IDs on clean restart instead of collapsing onto `b-1`/`b-2`. `m11`, `m26`, and `m29` add an offline `.pc` file before restart to trigger `ReconstructedOfflineDisk` so they continue exercising reconstructed `b-2` tree-SHA collision (`m11`) and `P1-10`/`P1-11` shared-beat pending-delete ambiguity (`m26`/`m29`). | Phase 3 (Done) |
| **Stale-CAS `NavigateMainPlan` fail-closed + `session.refresh_from_cas`** | `src/sessions/room_commands.rs:1960–1966` | Intentional hardening: when an already-hydrated session has `observed_cas_gen != disk_cas_gen`, fail closed BEFORE mutating host files (eliminating split-brain host-write + warning), paired with explicit non-clobbering `session.refresh_from_cas` recovery. | Phase 5 |
| **v1 `refs` corruption tests vs v2 `refsV2`** | `tests/live_draft_session.rs:2169,2815–2852,3029–3048` | Ordinary `.pc`-only Keeps stay v1 `refs` format (`DesignMembership::Explicit` mints ONLY on explicit design-catalog writes; `CompanionFileState::Absent` is omitted), preserving these tests untouched; add matching v2 `refsV2`-corruption & mutual-exclusion tests alongside them. | Phase 2 |
| **`disk_tx.rs` fault-injection test hooks (~20 sites)** | `tests/live_draft_session.rs:7616,7999,8031,8127,8470,8497,8544,9158,9502,9597,9635,9718,9738,9751,10205,10446,11175` | Re-export compatible `TestDiskBatchFault`, `TestDiskBatchFaultGuard`, and `__test_install_disk_batch_fault` wrappers from `dotwork-workspace-store` in Phase 3 before deleting `sessions/disk_tx.rs` in Phase 5. | Phases 3 & 5 |
| **`LiveBar` `MockEventSource` tests** | `libs/live-bar/test/liveBar.test.ts:837,920` | Migrate to shared `fetch`-SSE stream mocks in the same phase that switches `LiveBar` from browser `EventSource` to shared `fetch`-SSE. | Phase 7 |
| **`bundler-core` `overrideSubs` direct index** | `libs/bundler-core/test/bundlerCore.test.ts:2379,2382` | Preserve decoded public `overrideSubs` view (stripping `"r:"` prefix at view boundary) or migrate assertions in the same Phase 7 commit. | Phase 7 |

---

## 5. Strictly Acyclic 8-Phase Cutover Roadmap

| Phase | Scope | Exit Gate |
|---|---|---|
| **0 (Current)** | Freeze compatibility fixtures (`tests/p0_compat_fixtures.rs` incl. frozen `f46bbeb4` v1 head decoder), 74/74 `Session` field table, writer inventory, Behavioral Migration Ledger, hardened Walls 15f/15g + negative controls, align `.tinkertank-rev`. | `pnpm check:fast`, `p0_compat_fixtures`, `test:walls`, `machine:check` PASS |
| **1** | Core pure data types & traits in `dotwork-workspace-core` (4 path domains, `AncestorSelector`, `DiskExpectation`, `RefVisibility`/`RefEntryV2`, `CompanionFileState`, `ReaderContext`, `Invalidation`, `DeclassifiedDescriptions`) + `MaterializedPlanInputs`. | Path, dual-candidate, incarnation-break & auth tests PASS |
| **2** | Schema (`DesignMembership::Explicit` + `DesignUid` + `SlotAssetRef` MIME, beat-keyed `companion_states`, `BeatVisibility`/`parent_disclosure`/`EdgeDisclosure`, public/private compaction split, `before` redaction, structural v2 `refsV2` head, `AnnotationMutation`, CAS blob refs for `beat_host_disk_images`) + 4-level reachability traits. | Golden v1 fixtures, Gate C1/C3/F1a/F2, `refs`/`refsV2` mutual-exclusion PASS |
| **3** | OS persistence boundary in `dotwork-workspace-store` (`.dotwork-persist.lock`, host-global `SortedPhysicalDestGuards`, `PhysicalPathResolver` + absolute store-root reservation, `CandidateBlobArena`, `CasPublicationRequest` + healing provider, `lock_and_observe → prepare → publish`, fault-hook re-exports, `open_session`-only startup classifier + migrated `757` fixture). | Cross-process OS flock (`11212`), cross-anchor (`10421`), recovery fail-closed, Gate B1/B2/F1b PASS |
| **4** | Atomic `InstalledWorkspace` (Bucket 1 + temporary escape hatch), Phase 0.5–7 coordinator (`ensure_hydrated` with `is_dir()` shortcut, exact-hash resume, atomic `CollaborationDelta`), single-emitter `OutboxDispatcher` (routing legacy `emit()` + `session_closed`), minimal `ReaderAuthorizedGraphView`, Unified Deadline Timer (`coordination.rs:312` bridge), complete **`KeepTakePlan` vertical slice** (`live_draft_save` + `history_apply(main)`). | Keep matrix, `c4_clean_break_gates:950–957`, Gates D2/E1/E3/E4/E5/F1c PASS |
| **5** | Migrate ALL remaining 12 planners + `SameBackingSavePlan`/`RemoteArchiveExport` + `session.refresh_from_cas`; retire Class B runtime captures into `PreviewCache`; delete legacy funnels, `sessions/disk_tx.rs`, and escape hatch; activate **Wall 29** (with `#[cfg(test)]` exemption). | Complete 13-planner cutover, Gates D1/D3/E2, Wall 29 PASS |
| **6** | Complete 27-surface `ReaderAuthorizedGraphView` + **Wall 30**; lossless Studio projector & `wsSessionSync.ts`/`client.ts` migration; versioned `/draft/live-manifest` (`200 refExists:false`) & `/draft/compile-pc` (`?strictRef=1` gated 404 + `dependencies`) + complete compile cache keys. | 27-surface privacy matrix, Studio tests, A->B->A manifest fence PASS |
| **7** | Shared `fetch`-SSE transport, Tinkertank `draftOverlay.machine` compound permit + `"r:"`/`"o:"` maps (`overrideCache` + `overrideSubs`), measured `LiveBar` state core (`<= 40,000` B UTF-8 minified gate), Vite 7-module split with 4-identity HMR + `(resolvedRef, pcRel)` dep graph, final `sessions/mod.rs` split, **Wall 31**, all 77 gates, 13-scenario Chromium/CDP harness, blind audit `>= 9.0/11 SHIP`. | Full `pnpm check:all`, 77 gates, blind audit `>= 9.0/11 SHIP` |
