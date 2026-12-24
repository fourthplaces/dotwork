//! Phase 0.5–7 Transaction Coordinator & Phase 4 `KeepTakePlan` Vertical Slice (Contract 1.7).
//!
//! Owns:
//! - [`ensure_hydrated`]: Coordinator entry point for Phase 0.5 sibling hydration & non-`main`
//!   ref/history reads (`is_dir()` read-only shortcut, `CorruptStore` fail-closed propagation,
//!   exact-hash wholesale resume vs privacy-preserving sibling Take grafting, and `OutboxWakeGuard`
//!   waking `OutboxDispatcher` even when a triggering request is subsequently rejected — Gates E1,
//!   E3, E4, E5, F1c!).
//! - [`KeepTakePlan`]: Complete Phase 4 vertical slice routing BOTH `live_draft_save_with_full_guards`
//!   AND `history_apply_with_guards(target == main)` through the coordinator with typed
//!   `DiskExpectation`, archive refusal, `OutboxWakeGuard`, and post-lock ordered outbox drains!

use std::collections::BTreeSet;

use dotwork_workspace_core::{Invalidation, RefVisibility, VisibilityUnion, WorkspaceDocKey};
use dotwork_workspace_store::StartupDisposition;
use serde_json::Value;

use crate::history_engine::compose::DraftPick;
use crate::history_engine::store::MAIN_REF;
use crate::projection::OutboxWakeGuard;
use crate::sessions::{LiveDraftStrategyInput, SessionStore};

fn visibility_union_for_ref(vis: &RefVisibility) -> VisibilityUnion {
    match vis {
        RefVisibility::Public => VisibilityUnion::public(),
        RefVisibility::ActorPrivate { owner }
        | RefVisibility::SessionScoped { owner, .. } => VisibilityUnion::actor_only(owner.clone()),
        RefVisibility::SystemHidden => VisibilityUnion::default(),
    }
}

/// Outcome of a Phase 0.5 [`ensure_hydrated`] check.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HydrationOutcome {
    AlreadyHydrated,
    NoHeadYet,
    ResumedWholesale {
        generation: u64,
    },
    GraftedSiblingTakes {
        generation: u64,
        grafted_refs: Vec<String>,
    },
}

/// Phase 0.5 read/write coordinator entry point (Contract 1.7, Gates E1, E3, E4, E5, F1c).
///
/// 1. Keeps the unlocked `persist_dir.is_dir()` / `head.json` shortcut on fresh projects so reads
///    NEVER create `persist_dir` on disk.
/// 2. If `StartupDisposition::CorruptStore { error }` was recorded at `open_session`, fails closed
///    returning the exact stored corruption error (Gate E4b — NEVER masked as `refExists:false`!).
/// 3. If `persisted_drafts_hydrated == false` and a sibling session created `head.json`, performs
///    exact-hash Phase 0.5 live-session hydration (NEVER touching `main` when exact hashes differ,
///    preserving leases in Gate E3 and in-place `sources/*` attachments in Gate E5a; advancing
///    `main_rev = max(in_memory, persisted) + 1` on wholesale resume in Gate E5b!), enqueues
///    `Invalidation::RefChanged`, and wakes `OutboxDispatcher` strictly AFTER releasing
///    `SessionWriteGuard` via [`OutboxWakeGuard`]!
pub fn ensure_hydrated(
    store: &SessionStore,
    session_id: &str,
    ref_name: Option<&str>,
) -> Result<HydrationOutcome, String> {
    let mut wake_guard = OutboxWakeGuard::new(None);

    // Fast read-only pre-check (never creates `persist_dir` on disk!).
    let (already_hydrated, corrupt_err, persist_dir_opt, outbox) = {
        let s = store.read_session(session_id)?;
        let corrupt = match &s.startup_disposition {
            StartupDisposition::CorruptStore { error } => Some(error.clone()),
            _ => None,
        };
        let pdir = s
            .draft_persist_anchor()
            .map(crate::sessions::live_draft_persist_dir_pub);
        (
            s.persisted_drafts_hydrated || s.persisted_draft_head_exists,
            corrupt,
            pdir,
            s.outbox.clone(),
        )
    };
    wake_guard.bind(outbox);

    if let Some(err) = corrupt_err {
        return Err(err);
    }
    if already_hydrated {
        return Ok(HydrationOutcome::AlreadyHydrated);
    }
    let Some(persist_dir) = persist_dir_opt else {
        return Ok(HydrationOutcome::AlreadyHydrated);
    };
    // Unlocked read shortcut: if persist_dir or head.json does not exist yet, do NOT create
    // anything and leave `persisted_drafts_hydrated = false` (`observed_cas_gen = None`) so a
    // future peer Take written by another session is immediately discovered!
    if !persist_dir.is_dir() || !persist_dir.join("head.json").is_file() {
        return Ok(HydrationOutcome::NoHeadYet);
    }

    // Acquire SessionWriteGuard FIRST (strict lock order: SessionWriteGuard -> PersistDirGuard!).
    let outcome = {
        let mut guard = store.write_session(session_id)?;
        let s = &mut *guard;
        if let StartupDisposition::CorruptStore { ref error } = s.startup_disposition {
            return Err(error.clone());
        }
        if s.persisted_drafts_hydrated || s.persisted_draft_head_exists {
            return Ok(HydrationOutcome::AlreadyHydrated);
        }
        let target_ref = ref_name.unwrap_or(MAIN_REF);
        let disp = store.run_phase05_sibling_hydration(s, target_ref)?;
        match disp {
            StartupDisposition::FreshNoHead => HydrationOutcome::NoHeadYet,
            StartupDisposition::CorruptStore { error } => return Err(error),
            StartupDisposition::ResumedExact { generation } => {
                let vis = s.workspace.history().ref_visibility(target_ref);
                s.outbox.enqueue_invalidation(Invalidation::RefChanged {
                    ref_name: target_ref.to_string(),
                    visibility_union: visibility_union_for_ref(&vis),
                });
                wake_guard.mark_wake();
                HydrationOutcome::ResumedWholesale { generation }
            }
            StartupDisposition::ReconstructedOfflineDisk {
                persisted_generation,
                grafted_take_refs,
            } => {
                for r in &grafted_take_refs {
                    let vis = s.workspace.history().ref_visibility(r);
                    s.outbox.enqueue_invalidation(Invalidation::RefChanged {
                        ref_name: r.clone(),
                        visibility_union: visibility_union_for_ref(&vis),
                    });
                }
                if grafted_take_refs.is_empty() {
                    let vis = s.workspace.history().ref_visibility(target_ref);
                    s.outbox.enqueue_invalidation(Invalidation::RefChanged {
                        ref_name: target_ref.to_string(),
                        visibility_union: visibility_union_for_ref(&vis),
                    });
                }
                wake_guard.mark_wake();
                HydrationOutcome::GraftedSiblingTakes {
                    generation: persisted_generation,
                    grafted_refs: grafted_take_refs,
                }
            }
        }
    };
    // `guard` dropped BEFORE `wake_guard` drops -> strictly post-lock OutboxDispatcher wake!
    Ok(outcome)
}

/// Phase 4 `KeepTakePlan` request covering BOTH `live_draft_save_with_full_guards` AND
/// `history_apply_with_guards(target == "main")`.
pub enum KeepTakePlan<'a> {
    LiveDraftSave {
        ref_name: Option<&'a str>,
        strategy: Option<&'a LiveDraftStrategyInput>,
        allow_warnings: bool,
        allow_disk_overwrite: bool,
        regenerate_compiled: bool,
        expected_beat_id: Option<&'a str>,
        expected_tree_sha256: Option<&'a str>,
        expected_main_tree_sha256: Option<&'a str>,
        author: &'a str,
        label: &'a str,
    },
    HistoryApplyMain {
        picks: &'a [DraftPick],
        author: &'a str,
        label: &'a str,
        allow_warnings: bool,
        allow_disk_overwrite: bool,
        expected_pick_trees: Option<&'a std::collections::BTreeMap<String, String>>,
        expected_target_tree_sha256: Option<&'a str>,
    },
}

/// Execute a [`KeepTakePlan`] through the Phase 0.5 -> Phase 7 coordinator seam:
/// - Phase 0.5: runs [`ensure_hydrated`] BEFORE Phase 1 admission so sibling Takes are grafted
///   with full privacy preservation AND `Invalidation::RefChanged` wakes `OutboxDispatcher`
///   post-lock EVEN IF Phase 1 subsequently rejects the Keep (e.g., archive refusal, stale beat,
///   or `ExternalDiskDrift` — Gate F1c!).
/// - Phase 1: rejects archive Keep fail-closed before touching host or CAS.
/// - Phase 4–7: runs guarded 2PC disk+CAS publication and drains `Invalidation::MainCommitted`
///   strictly post-lock!
pub fn execute_keep_take(
    store: &SessionStore,
    session_id: &str,
    plan: KeepTakePlan<'_>,
) -> Result<Value, String> {
    let ref_hint = match &plan {
        KeepTakePlan::LiveDraftSave { ref_name, .. } => *ref_name,
        KeepTakePlan::HistoryApplyMain { .. } => Some(MAIN_REF),
    };

    // Phase 0.5: Sibling hydration runs BEFORE Phase 1 admission; `ensure_hydrated` owns its own
    // `OutboxWakeGuard`, so any grafted `Invalidation::RefChanged` wakes `OutboxDispatcher` even if
    // the Keep below fails Phase 1 admission (Gate F1c)!
    let _ = ensure_hydrated(store, session_id, ref_hint)?;

    // Phase 1..7 execution via the single live 2PC Keep/Apply authority + post-lock invalidation!
    let result = match plan {
        KeepTakePlan::LiveDraftSave {
            ref_name,
            strategy,
            allow_warnings,
            allow_disk_overwrite,
            regenerate_compiled,
            expected_beat_id,
            expected_tree_sha256,
            expected_main_tree_sha256,
            author,
            label,
        } => store.live_draft_save_with_full_guards_inner(
            session_id,
            ref_name,
            strategy,
            allow_warnings,
            allow_disk_overwrite,
            regenerate_compiled,
            expected_beat_id,
            expected_tree_sha256,
            expected_main_tree_sha256,
            author,
            label,
        ),
        KeepTakePlan::HistoryApplyMain {
            picks,
            author,
            label,
            allow_warnings,
            allow_disk_overwrite,
            expected_pick_trees,
            expected_target_tree_sha256,
        } => store.history_apply_with_guards_inner(
            session_id,
            Some(MAIN_REF),
            picks,
            author,
            label,
            allow_warnings,
            allow_disk_overwrite,
            expected_pick_trees,
            expected_target_tree_sha256,
        ),
    }?;

    // Phase 7 post-lock invalidation drain: emit `Invalidation::MainCommitted` with real changed
    // paths extracted from the Keep/Apply result via the single-emitter outbox!
    if let Some(outbox) = store.session_outbox(session_id) {
        let mut paths = BTreeSet::new();
        for key in ["changedPaths", "diskWrittenPaths", "writtenFiles", "removedFiles"] {
            if let Some(arr) = result.get(key).and_then(Value::as_array) {
                for item in arr {
                    let raw = item
                        .as_str()
                        .or_else(|| item.get("path").and_then(Value::as_str))
                        .map(str::trim)
                        .filter(|s| !s.is_empty());
                    if let Some(p) = raw {
                        if let Ok(doc_key) = WorkspaceDocKey::from_canonical(p) {
                            paths.insert(doc_key);
                        }
                    }
                }
            }
        }
        outbox.enqueue_invalidation(Invalidation::MainCommitted { paths });
        let _ = outbox.drain();
    }
    Ok(result)
}
