//! Exhaustive integration & crash-recovery invariants for `dotwork-workspace-store`.

use std::fs;

use clock::Clock;
use dotwork_workspace_core::{
    Actor, CommitIntent, ConflictPolicy, ConflictProvenance, FileMutation, HostDiskState,
    NavigateAction, ProjectMetaState, WorkspacePath, MAIN_REF,
};
use dotwork_workspace_store::{
    resolve_safe_host_path, ProjectRootLock, StoreError, WorkspaceCommitKernel,
};
use tempfile::TempDir;

fn ws(s: &str) -> WorkspacePath {
    WorkspacePath::parse(s).unwrap()
}

#[tokio::test]
async fn single_owner_project_root_lock_rejects_second_daemon_and_releases_on_drop() {
    let dir = TempDir::new().unwrap();
    let root = dir.path().join("proj");
    let state = dir.path().join("state");
    fs::create_dir_all(&root).unwrap();

    let lock1 = ProjectRootLock::acquire(&root, &state, 1000).unwrap();
    let err = ProjectRootLock::acquire(&root, &state, 1001).unwrap_err();
    assert!(
        matches!(err, StoreError::AlreadyLocked { .. }),
        "second daemon on same project root MUST fail with AlreadyLocked, got {err:?}"
    );
    drop(lock1);

    // After first owner drops, a new daemon can cleanly acquire the lock!
    let _lock2 = ProjectRootLock::acquire(&root, &state, 1002).unwrap();
}

#[tokio::test]
async fn host_publisher_blocks_path_traversal_and_symlink_escapes() {
    let dir = TempDir::new().unwrap();
    let root = dir.path().join("proj");
    let outside = dir.path().join("outside");
    fs::create_dir_all(&root).unwrap();
    fs::create_dir_all(&outside).unwrap();
    let canonical_root = fs::canonicalize(&root).unwrap();

    assert!(resolve_safe_host_path(&canonical_root, "../outside/secret.txt").is_err());
    assert!(resolve_safe_host_path(&canonical_root, "/etc/passwd").is_err());

    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(&outside, root.join("link_out")).unwrap();
        assert!(
            matches!(
                resolve_safe_host_path(&canonical_root, "link_out/pwn.txt"),
                Err(StoreError::PathEscape { .. })
            ),
            "symlink segment escaping project root MUST be rejected"
        );
    }
}

#[tokio::test]
async fn sqlite_wal_roundtrip_preserves_provenance_memory_only_and_tombstones_across_restart() {
    let dir = TempDir::new().unwrap();
    let root = dir.path().join("proj");
    let state = dir.path().join("state");
    fs::create_dir_all(&root).unwrap();

    let m0 = ProjectMetaState {
        engine: Some("html".into()),
        active_design_id: "d1".into(),
        ..ProjectMetaState::default()
    };

    let (b_v1, b_mem, take_confirm_beat) = {
        let mut k = WorkspaceCommitKernel::open(&root, &state, "ws-test", m0.clone(), Clock::real())
            .await
            .unwrap();

        // 1. Publish V1 of code/app.ts to host disk
        let out_v1 = k
            .execute(CommitIntent::MutateBatch {
                target_ref: MAIN_REF.into(),
                actor: Actor::from_origin("studio"),
                session_id: None,
                base_rev: None,
                policy: ConflictPolicy::RejectOnConflict,
                label: "publish v1".into(),
                files: vec![FileMutation::PutText {
                    path: ws("code/app.ts"),
                    content: "export const v = 1;".into(),
                    media_type: "text/typescript".into(),
                    publish_to_host: true,
                }],
                meta: None,
                extra_touched_paths: vec![],
            })
            .await
            .unwrap();
        assert_eq!(
            fs::read_to_string(root.join("code/app.ts")).unwrap(),
            "export const v = 1;"
        );

        // 2. Memory-only edit V2 (NOT published to host disk!)
        let out_mem = k
            .execute(CommitIntent::MutateBatch {
                target_ref: MAIN_REF.into(),
                actor: Actor::from_origin("studio"),
                session_id: None,
                base_rev: None,
                policy: ConflictPolicy::RejectOnConflict,
                label: "mem v2".into(),
                files: vec![FileMutation::PutText {
                    path: ws("code/app.ts"),
                    content: "export const v = 2;".into(),
                    media_type: "text/typescript".into(),
                    publish_to_host: false,
                }],
                meta: None,
                extra_touched_paths: vec![],
            })
            .await
            .unwrap();
        // Host disk MUST still have v1!
        assert_eq!(
            fs::read_to_string(root.join("code/app.ts")).unwrap(),
            "export const v = 1;"
        );

        // 3. Create Take forked before main changes engine, conflict on engine, confirm resolution -> ResolvedTombstone
        let base_id = out_mem.beat_id.clone().unwrap();
        k.create_take("take/t1", Some(&base_id)).unwrap();

        let mut m_main = m0.clone();
        m_main.engine = Some("shader".into());
        k.execute(CommitIntent::MutateBatch {
            target_ref: MAIN_REF.into(),
            actor: Actor::from_origin("studio"),
            session_id: None,
            base_rev: None,
            policy: ConflictPolicy::RejectOnConflict,
            label: "main engine".into(),
            files: vec![],
            meta: Some(m_main),
            extra_touched_paths: vec![],
        })
        .await
        .unwrap();

        let mut m_take = m0.clone();
        m_take.engine = Some("brushwork".into());
        k.execute(CommitIntent::MutateBatch {
            target_ref: "take/t1".into(),
            actor: Actor::from_origin("studio"),
            session_id: None,
            base_rev: None,
            policy: ConflictPolicy::RejectOnConflict,
            label: "take engine".into(),
            files: vec![FileMutation::PutText {
                path: ws("pc/card.pc"),
                content: "public component Card {}".into(),
                media_type: "text/x-paperclip".into(),
                publish_to_host: false,
            }],
            meta: Some(m_take.clone()),
            extra_touched_paths: vec![],
        })
        .await
        .unwrap();

        // Prepare must detect the 3-way conflict and refuse Keep!
        let prep1 = k.prepare_keep("take/t1").unwrap();
        assert!(!prep1.ready_to_keep);
        assert_eq!(prep1.intent.unresolved_meta_conflicts.len(), 1);
        let keep_err = k
            .execute(CommitIntent::KeepTake {
                ref_name: "take/t1".into(),
                actor: Actor::from_origin("studio"),
                session_id: None,
                expected_beat_id: prep1.intent.draft_beat_id.clone(),
                expected_review_sha256: prep1.intent.effective_review_sha256.clone(),
            })
            .await
            .unwrap_err();
        assert!(
            matches!(keep_err, StoreError::Receipt(_) | StoreError::InvalidTransition(_)),
            "conflicted Take MUST be blocked from Keeping, got {keep_err:?}"
        );

        // Confirm metadata conflict -> writes durable ResolvedTombstone!
        let conf_out = k
            .execute(CommitIntent::ConfirmTakeMetadata {
                ref_name: "take/t1".into(),
                actor: Actor::from_origin("studio"),
                expected_beat_id: prep1.intent.draft_beat_id,
                expected_review_sha256: prep1.intent.effective_review_sha256,
                resolved_meta: m_take,
                resolved_paths: vec!["design/meta/engine".into()],
            })
            .await
            .unwrap();

        (
            out_v1.beat_id.unwrap(),
            out_mem.beat_id.unwrap(),
            conf_out.beat_id.unwrap(),
        )
    };

    // === SIMULATE DAEMON RESTART: reopen from SQLite WAL! ===
    let mut k2 = WorkspaceCommitKernel::open(&root, &state, "ws-test", m0, Clock::real())
        .await
        .unwrap();

    // Beat-owned MemoryOnly provenance AND ResolvedTombstone MUST survive restart!
    assert_eq!(
        k2.graph().resolve_host_disk_state(&b_mem, &ws("code/app.ts")),
        Some(HostDiskState::MemoryOnly)
    );
    assert_eq!(
        k2.graph().resolve_host_disk_state(&b_v1, &ws("code/app.ts")),
        Some(HostDiskState::published(
            fs::canonicalize(&root)
                .unwrap()
                .join("code/app.ts")
                .to_string_lossy()
                .into_owned(),
            b"export const v = 1;".as_slice()
        ))
    );
    assert!(matches!(
        k2.graph().resolve_conflict_provenance(&take_confirm_beat),
        ConflictProvenance::ResolvedTombstone {
            acknowledged_main_meta: Some(_)
        }
    ));

    // C5 P1-14: Re-preparing Keep after confirmation MUST succeed cleanly (`ready_to_keep == true`)
    // without recreating the already-acknowledged M0/M1/M2 conflict!
    let prep2 = k2.prepare_keep("take/t1").unwrap();
    assert!(
        prep2.ready_to_keep && prep2.intent.unresolved_meta_conflicts.is_empty(),
        "re-preparing Keep after confirmation MUST NOT recreate acknowledged conflict, got {:?}",
        prep2.intent.unresolved_meta_conflicts
    );

    // Navigate back to `b_mem` (MemoryOnly): MUST NOT clobber host disk `code/app.ts`!
    fs::write(root.join("code/app.ts"), "export const v = 999;").unwrap();
    k2.execute(CommitIntent::Navigate {
        target_ref: MAIN_REF.into(),
        actor: Actor::from_origin("studio"),
        action: NavigateAction::Restore {
            beat_id: b_mem.clone(),
        },
    })
    .await
    .unwrap();
    assert_eq!(
        fs::read_to_string(root.join("code/app.ts")).unwrap(),
        "export const v = 999;",
        "restoring a MemoryOnly beat MUST NEVER overwrite host disk!"
    );

    // Navigate back to `b_v1` (Published): MUST restore exact published bytes `v = 1`!
    k2.execute(CommitIntent::Navigate {
        target_ref: MAIN_REF.into(),
        actor: Actor::from_origin("studio"),
        action: NavigateAction::Restore {
            beat_id: b_v1.clone(),
        },
    })
    .await
    .unwrap();
    assert_eq!(
        fs::read_to_string(root.join("code/app.ts")).unwrap(),
        "export const v = 1;"
    );
}

#[tokio::test]
async fn staged_draft_attest_receipt_rejects_delete_recreate_and_keep_updates_reconciler_atomically() {
    let dir = TempDir::new().unwrap();
    let root = dir.path().join("proj");
    let state = dir.path().join("state");
    fs::create_dir_all(&root).unwrap();

    let mut k = WorkspaceCommitKernel::open(
        &root,
        &state,
        "ws-stage",
        ProjectMetaState::default(),
        Clock::real(),
    )
    .await
    .unwrap();

    // 1. Create `pc/card.pc` (incarnation 1)
    k.execute(CommitIntent::MutateBatch {
        target_ref: MAIN_REF.into(),
        actor: Actor::from_origin("studio"),
        session_id: None,
        base_rev: None,
        policy: ConflictPolicy::RejectOnConflict,
        label: "create card".into(),
        files: vec![FileMutation::PutText {
            path: ws("pc/card.pc"),
            content: "public component Card { render div { text \"v1\" } }".into(),
            media_type: "text/x-paperclip".into(),
            publish_to_host: true,
        }],
        meta: None,
        extra_touched_paths: vec![],
    })
    .await
    .unwrap();

    // 2. Stage a draft editing `pc/card.pc` (bound via attest to IncarnationId(1))
    let _receipt = k
        .stage_draft(
            "prop-1",
            Actor::from_origin("agent"),
            "agent draft",
            vec![FileMutation::PutText {
                path: ws("pc/card.pc"),
                content: "public component Card { render div { text \"agent\" } }".into(),
                media_type: "text/x-paperclip".into(),
                publish_to_host: true,
            }],
            None,
        )
        .unwrap();

    // 3. Delete & recreate `pc/card.pc` on main -> bumps incarnation to IncarnationId(2)!
    k.execute(CommitIntent::MutateBatch {
        target_ref: MAIN_REF.into(),
        actor: Actor::from_origin("studio"),
        session_id: None,
        base_rev: None,
        policy: ConflictPolicy::RejectOnConflict,
        label: "delete card".into(),
        files: vec![FileMutation::Delete {
            path: ws("pc/card.pc"),
            delete_from_host: true,
        }],
        meta: None,
        extra_touched_paths: vec![],
    })
    .await
    .unwrap();
    k.execute(CommitIntent::MutateBatch {
        target_ref: MAIN_REF.into(),
        actor: Actor::from_origin("studio"),
        session_id: None,
        base_rev: None,
        policy: ConflictPolicy::RejectOnConflict,
        label: "recreate card".into(),
        files: vec![FileMutation::PutText {
            path: ws("pc/card.pc"),
            content: "public component Card { render div { text \"reborn\" } }".into(),
            media_type: "text/x-paperclip".into(),
            publish_to_host: true,
        }],
        meta: None,
        extra_touched_paths: vec![],
    })
    .await
    .unwrap();

    // 4. Applying `prop-1` MUST FAIL CLOSED (invalidated on external delete OR attest receipt mismatch)!
    let err = k.apply_staged_draft("prop-1", None).await.unwrap_err();
    assert!(
        matches!(
            err,
            StoreError::Receipt(_) | StoreError::InvalidTransition(_)
        ),
        "staged draft across delete+recreate MUST fail closed, got {err:?}"
    );

    // 5. Now test Keep -> Reconciler single finalizer blocks stale write on kept `.pc` file (kills M35 P0-02!)
    let pre_keep_rev = k.graph().rev();
    k.create_take("take/keep-test", None).unwrap();
    k.execute(CommitIntent::MutateBatch {
        target_ref: "take/keep-test".into(),
        actor: Actor::from_origin("designer-a"),
        session_id: None,
        base_rev: None,
        policy: ConflictPolicy::RejectOnConflict,
        label: "take edit card".into(),
        files: vec![FileMutation::PutText {
            path: ws("pc/card.pc"),
            content: "public component Card { render div { text \"kept\" } }".into(),
            media_type: "text/x-paperclip".into(),
            publish_to_host: false,
        }],
        meta: None,
        extra_touched_paths: vec![],
    })
    .await
    .unwrap();

    let prep = k.prepare_keep("take/keep-test").unwrap();
    assert!(prep.ready_to_keep);
    let kept = k
        .execute(CommitIntent::KeepTake {
            ref_name: "take/keep-test".into(),
            actor: Actor::from_origin("designer-a"),
            session_id: None,
            expected_beat_id: prep.intent.draft_beat_id,
            expected_review_sha256: prep.intent.effective_review_sha256,
        })
        .await
        .unwrap();
    assert!(kept.rev > pre_keep_rev);
    assert_eq!(
        fs::read_to_string(root.join("pc/card.pc")).unwrap(),
        "public component Card { render div { text \"kept\" } }"
    );

    // Another actor attempting a stale write based at `pre_keep_rev` MUST be rejected with Conflict!
    let stale_err = k
        .execute(CommitIntent::MutateBatch {
            target_ref: MAIN_REF.into(),
            actor: Actor::from_origin("designer-b"),
            session_id: None,
            base_rev: Some(pre_keep_rev),
            policy: ConflictPolicy::RejectOnConflict,
            label: "stale overwrite".into(),
            files: vec![FileMutation::PutText {
                path: ws("pc/card.pc"),
                content: "public component Card { render div { text \"stale\" } }".into(),
                media_type: "text/x-paperclip".into(),
                publish_to_host: true,
            }],
            meta: None,
            extra_touched_paths: vec![],
        })
        .await
        .unwrap_err();
    assert!(
        matches!(stale_err, StoreError::Conflict { .. }),
        "stale write after Keep MUST be rejected by single reconciler finalizer, got {stale_err:?}"
    );
}

#[tokio::test]
async fn c5_store_hardening_lock_root_scoping_pc_memory_only_undo_and_outbox_recovery() {
    use dotwork_workspace_core::sha256_hex;
    use dotwork_workspace_store::{HostPublishOp, SqliteLedger};

    let dir = TempDir::new().unwrap();
    let root_a = dir.path().join("proj_a");
    let root_b = dir.path().join("proj_b");
    let state_1 = dir.path().join("state_1");
    let state_2 = dir.path().join("state_2");
    fs::create_dir_all(&root_a).unwrap();
    fs::create_dir_all(&root_b).unwrap();

    // 1. C5 P0-08a: Same canonical project_root with TWO DIFFERENT state_dirs MUST collide on OS lock!
    let lock_a1 = ProjectRootLock::acquire(&root_a, &state_1, 1000).unwrap();
    let lock_a2_err = ProjectRootLock::acquire(&root_a, &state_2, 1001).unwrap_err();
    assert!(
        matches!(lock_a2_err, StoreError::AlreadyLocked { .. }),
        "different state_dir for same canonical root MUST fail with AlreadyLocked, got {lock_a2_err:?}"
    );
    drop(lock_a1);

    // 2. C5 P0-07: Existing host `.pc` file absent from graph + memory-only add + Undo MUST NOT delete host file!
    fs::create_dir_all(root_a.join("pc")).unwrap();
    fs::write(root_a.join("pc/existing.pc"), "/* host original */").unwrap();
    {
        let mut k = WorkspaceCommitKernel::open(
            &root_a,
            &state_1,
            "ws-c5",
            ProjectMetaState::default(),
            Clock::real(),
        )
        .await
        .unwrap();

        k.execute(CommitIntent::MutateBatch {
            target_ref: MAIN_REF.into(),
            actor: Actor::from_origin("studio"),
            session_id: None,
            base_rev: None,
            policy: ConflictPolicy::RejectOnConflict,
            label: "mem-only pc add".into(),
            files: vec![FileMutation::PutText {
                path: ws("pc/existing.pc"),
                content: "/* memory only */".into(),
                media_type: "text/x-paperclip".into(),
                publish_to_host: false,
            }],
            meta: None,
            extra_touched_paths: vec![],
        })
        .await
        .unwrap();

        // Undo the memory-only `.pc` add -> host disk MUST STILL have `/* host original */`!
        k.execute(CommitIntent::Navigate {
            target_ref: MAIN_REF.into(),
            actor: Actor::from_origin("studio"),
            action: NavigateAction::Undo,
        })
        .await
        .unwrap();
        assert_eq!(
            fs::read_to_string(root_a.join("pc/existing.pc")).unwrap(),
            "/* host original */",
            "Undo of a memory-only .pc addition MUST NEVER delete an existing host .pc file!"
        );
    }

    // 3. C5 P0-08b: Reusing `state_1` (bound to `root_a`) with `root_b` MUST fail closed BEFORE starting publisher!
    let mismatch = WorkspaceCommitKernel::open(
        &root_b,
        &state_1,
        "ws-c5",
        ProjectMetaState::default(),
        Clock::real(),
    )
    .await;
    assert!(
        matches!(mismatch, Err(StoreError::CorruptState(_))),
        "opening state_dir bound to root_a against root_b MUST fail closed with CorruptState"
    );

    // 4. C5 P0-06: Simulate a crash AFTER SQLite outbox commit and BEFORE host disk write ->
    //    reopening `WorkspaceCommitKernel` MUST replay the committed outbox batch and converge host disk!
    {
        let mut ledger = SqliteLedger::open(state_1.join("workspace.db")).unwrap();
        let loaded = ledger.load_all().unwrap().unwrap();
        let payload = b"export const recovered = true;".to_vec();
        let ops = vec![HostPublishOp::Write {
            workspace_path: ws("code/recovered.ts"),
            rel_host_path: "code/recovered.ts".into(),
            sha256: sha256_hex(&payload),
            bytes: payload,
            expected_prior_sha256: None,
        }];
        ledger
            .save_all_with_outbox(
                &loaded.workspace_id,
                &loaded.canonical_root,
                &loaded.graph,
                &loaded.reconciler,
                &loaded.staged_drafts,
                &loaded.prepared_keeps,
                Some(("crash-batch-1", &ops, 9999)),
            )
            .unwrap();
    }
    assert!(!root_a.join("code/recovered.ts").exists());

    // Reopen kernel -> crash recovery MUST replay `crash-batch-1` and clear outbox!
    let _k_recovered = WorkspaceCommitKernel::open(
        &root_a,
        &state_1,
        "ws-c5",
        ProjectMetaState::default(),
        Clock::real(),
    )
    .await
    .unwrap();
    assert_eq!(
        fs::read_to_string(root_a.join("code/recovered.ts")).unwrap(),
        "export const recovered = true;",
        "startup outbox recovery MUST replay uncommitted host disk publish batch cleanly!"
    );
}

#[tokio::test]
async fn c6_p1_08_p2_03_navigation_lock_and_take_guard_plus_sqlite_blob_gc() {
    use dotwork_workspace_core::{FieldPath, NavigateAction};
    use dotwork_workspace_store::SqliteLedger;

    let tmp = TempDir::new().unwrap();
    let root = tmp.path().join("proj");
    let state = tmp.path().join("state");
    fs::create_dir_all(&root).unwrap();
    fs::create_dir_all(&state).unwrap();

    let alice = Actor::from_origin("human:alice");

    {
        let mut k = WorkspaceCommitKernel::open(
            &root,
            &state,
            "ws-c6",
            ProjectMetaState::default(),
            Clock::real(),
        )
        .await
        .unwrap();

        // Commit v1 + v2 to main
        for (i, body) in [(1, "v1-payload"), (2, "v2-payload")] {
            k.execute(CommitIntent::MutateBatch {
                target_ref: MAIN_REF.into(),
                actor: alice.clone(),
                session_id: None,
                label: format!("write {i}"),
                base_rev: None,
                policy: ConflictPolicy::RejectOnConflict,
                files: vec![FileMutation::PutText {
                    path: ws("pc/card.pc"),
                    content: body.into(),
                    media_type: "text/x-paperclip".into(),
                    publish_to_host: true,
                }],
                meta: None,
                extra_touched_paths: vec![],
            })
            .await
            .unwrap();
        }

        // Create a Take beat NOT on main's undo stack -> Restore MUST reject it (`P1-08`)!
        let base_bid = k.graph().live_beat_id().to_string();
        k.create_take("take/draft", Some(&base_bid)).unwrap();
        let take_out = k
            .execute(CommitIntent::MutateBatch {
                target_ref: "take/draft".into(),
                actor: alice.clone(),
                session_id: None,
                label: "draft edit".into(),
                base_rev: None,
                policy: ConflictPolicy::RejectOnConflict,
                files: vec![FileMutation::PutText {
                    path: ws("pc/card.pc"),
                    content: "draft-only".into(),
                    media_type: "text/x-paperclip".into(),
                    publish_to_host: false,
                }],
                meta: None,
                extra_touched_paths: vec![],
            })
            .await
            .unwrap();
        let draft_beat = take_out.beat_id.unwrap();
        let restore_take_err = k
            .execute(CommitIntent::Navigate {
                target_ref: MAIN_REF.into(),
                actor: alice.clone(),
                action: NavigateAction::Restore {
                    beat_id: draft_beat,
                },
            })
            .await;
        assert!(
            matches!(restore_take_err, Err(StoreError::InvalidTransition(_))),
            "C6 P1-08: Restore MUST reject Take beats not on main's undo stack: {restore_take_err:?}"
        );

        // Bob locks `pc/card.pc` -> Alice's Undo MUST be blocked with ZERO disk/rev change (`P1-08`)!
        k.reconciler_mut()
            .set_lock(FieldPath::parse("pc/card.pc"), Some("human:bob".into()), true);
        let rev_before = k.graph().rev();
        let undo_blocked = k
            .execute(CommitIntent::Navigate {
                target_ref: MAIN_REF.into(),
                actor: alice.clone(),
                action: NavigateAction::Undo,
            })
            .await;
        assert!(
            matches!(undo_blocked, Err(StoreError::Conflict { .. })),
            "C6 P1-08: Undo touching foreign-locked path MUST be blocked: {undo_blocked:?}"
        );
        assert_eq!(k.graph().rev(), rev_before);
        assert_eq!(fs::read_to_string(root.join("pc/card.pc")).unwrap(), "v2-payload");
        k.reconciler_mut()
            .set_lock(FieldPath::parse("pc/card.pc"), None, false);

        // P2-03: Write 12 unique large blobs to trigger compaction and verify SQLite GC's obsolete blobs!
        for i in 0..12 {
            k.execute(CommitIntent::MutateBatch {
                target_ref: MAIN_REF.into(),
                actor: alice.clone(),
                session_id: None,
                label: format!("blob-{i}"),
                base_rev: None,
                policy: ConflictPolicy::RejectOnConflict,
                files: vec![FileMutation::PutText {
                    path: ws("code/big.ts"),
                    content: format!("export const v = {i}; // {}", "x".repeat(64)),
                    media_type: "text/typescript".into(),
                    publish_to_host: false,
                }],
                meta: None,
                extra_touched_paths: vec![],
            })
            .await
            .unwrap();
        }
        let dropped = k.compact_now(2).unwrap();
        assert!(dropped > 0);
    }

    // Reopen SQLite ledger and confirm compacted blobs were deleted from `blobs` table!
    let ledger = SqliteLedger::open(state.join("workspace.db")).unwrap();
    let loaded = ledger.load_all().unwrap().unwrap();
    assert!(
        loaded.graph.blobs_iter().count() < 10,
        "C6 P2-03: SQLite blobs table MUST GC compacted-away blobs, got {}",
        loaded.graph.blobs_iter().count()
    );
}
