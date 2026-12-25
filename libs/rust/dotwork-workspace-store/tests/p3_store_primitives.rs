//! Phase 3 store-boundary invariants (Organ 2 — `dotwork-workspace-store`):
//! - Absolute canonical store-root reservation while allowing user Vite/bundler artifacts.
//! - CandidateBlobArena pure staging + spill-cache flush & orphan cleanup.
//! - Live `disk_tx::apply_disk_batch_atomic_two_phase` + `publish_cas_locked` 2PC commit,
//!   pre-rename host rollback, on-demand `BlobHealingProvider`, and post-CAS dir-sync warnings.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::sync::{Arc, Mutex};

use dotwork_workspace_store::{
    __test_install_disk_batch_fault, acquire_persist_lock, apply_disk_batch_atomic_two_phase,
    canonical_or_absolute, prune_orphan_spills, publish_cas_locked, sha256_hex,
    CandidateBlobArena, DiskBatchOp, DiskTxCasCommitMarker, JournalWriteOp, PhysicalPathResolver,
    ReservedStoreRoots, SealedCasPayload, StoreError, TestDiskBatchFault,
};

static ENV_LOCK: Mutex<()> = Mutex::new(());

#[test]
fn p3_gate_a25_absolute_store_root_reservation_allows_vite_user_artifacts() {
    let tmp = tempfile::tempdir().unwrap();
    let project_root = tmp.path().join("my-vite-app");
    let persist_dir = tmp.path().join("persist-root");
    let exploration_dir = tmp.path().join("explore-root");
    fs::create_dir_all(project_root.join("src/artifacts")).unwrap();
    fs::create_dir_all(project_root.join("pc")).unwrap();
    fs::create_dir_all(&persist_dir).unwrap();
    fs::create_dir_all(&exploration_dir).unwrap();

    let reserved = ReservedStoreRoots::for_project(
        Some(&project_root),
        false,
        Some(&persist_dir),
        Some(&exploration_dir),
    );
    let resolver = PhysicalPathResolver::new(vec![tmp.path().to_path_buf()], reserved);

    assert!(resolver
        .resolve_raw_host_dest(&project_root, "src/artifacts/foo.ts", true)
        .is_ok());
    assert!(resolver
        .resolve_raw_host_dest(&project_root, "artifacts/foo.ts", true)
        .is_ok());

    assert!(matches!(
        resolver.resolve_raw_host_dest(&project_root, "project.json", true),
        Err(StoreError::ReservedStorePath { .. })
    ));

    assert!(matches!(
        resolver.resolve_raw_host_dest(&project_root, "pc/card.pc.tsx", true),
        Err(StoreError::ReservedCompanionPath { .. })
    ));
    assert!(resolver
        .resolve_raw_host_dest(&project_root, "pc/card.pc.tsx", false)
        .is_ok());

    assert!(matches!(
        resolver.validate_canonical_dest(&persist_dir.join("head.json"), true),
        Err(StoreError::ReservedStorePath { .. })
    ));
    assert!(matches!(
        resolver.validate_canonical_dest(&exploration_dir.join("blobs/w1/abc"), true),
        Err(StoreError::ReservedStorePath { .. })
    ));

    let dotproj_reserved = ReservedStoreRoots::for_project(
        Some(&project_root),
        true,
        Some(&persist_dir),
        Some(&exploration_dir),
    );
    let dotproj_resolver =
        PhysicalPathResolver::new(vec![tmp.path().to_path_buf()], dotproj_reserved);
    assert!(matches!(
        dotproj_resolver.resolve_raw_host_dest(&project_root, "room/messages.jsonl", true),
        Err(StoreError::ReservedStorePath { .. })
    ));
    assert!(matches!(
        dotproj_resolver.resolve_raw_host_dest(&project_root, "blobs/deadbeef", true),
        Err(StoreError::ReservedStorePath { .. })
    ));
}

#[test]
fn p3_candidate_blob_arena_spill_and_orphan_prune() {
    let tmp = tempfile::tempdir().unwrap();
    let spill_dir = tmp.path().join("spill");
    let mut arena = CandidateBlobArena::new();
    let (small_sha, small_len) = arena.stage(b"tiny".to_vec());
    let (big_sha, big_len) = arena.stage(vec![0xABu8; 4096]);
    assert_eq!(small_len, 4);
    assert_eq!(big_len, 4096);
    assert_eq!(arena.len(), 2);

    let flushed = arena.flush_large_to_spill_dir(&spill_dir, 1024).unwrap();
    assert_eq!(flushed, vec![big_sha.clone()]);
    assert!(spill_dir.join(&big_sha).is_file());
    assert!(!spill_dir.join(&small_sha).exists());

    fs::write(spill_dir.join("orphan-deadbeef"), b"old").unwrap();
    let mut keep = BTreeSet::new();
    keep.insert(big_sha.clone());
    let removed = prune_orphan_spills(&spill_dir, &keep).unwrap();
    assert_eq!(removed, 1);
    assert!(spill_dir.join(&big_sha).is_file());
    assert!(!spill_dir.join("orphan-deadbeef").exists());
}

#[test]
fn p3_live_two_phase_disk_tx_and_publish_cas_locked_with_blob_healing() {
    let _guard = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let tmp = tempfile::tempdir().unwrap();
    let locks_dir = tmp.path().join("dest-locks");
    std::env::set_var("DOTWORK_DEST_LOCKS_DIR", &locks_dir);

    let persist_dir = tmp.path().join("persist");
    let tx_dir = persist_dir.join("disk-tx");
    let host_file = tmp.path().join("proj/card.pc");
    fs::create_dir_all(host_file.parent().unwrap()).unwrap();
    fs::write(&host_file, b"v0-host").unwrap();
    let v0_fp = sha256_hex(b"v0-host");

    let lock = acquire_persist_lock(&persist_dir).expect("persist lock");

    // 1. Happy-path two-phase disk + CAS commit (gen 0 -> gen 1)
    let blob_bytes = b"hello-cas-blob-1".to_vec();
    let blob_sha = sha256_hex(&blob_bytes);
    let mut expected_fps = BTreeMap::new();
    expected_fps.insert(canonical_or_absolute(&host_file), v0_fp);
    let disk_guard = apply_disk_batch_atomic_two_phase(
        &[DiskBatchOp::Write {
            dst: host_file.clone(),
            bytes: b"v1-host".to_vec(),
        }],
        Some((&tx_dir, &lock)),
        Some(&expected_fps),
        Some(DiskTxCasCommitMarker {
            cas_dir: lock.dir().to_string_lossy().to_string(),
            target_generation: 1,
            tx_id: "tx-1".into(),
        }),
    )
    .expect("stage host v1");

    let mut req_blobs = BTreeMap::new();
    req_blobs.insert(blob_sha.clone(), blob_bytes.clone());
    let mut verify_shas = BTreeSet::new();
    verify_shas.insert(blob_sha.clone());
    let head_g1 = serde_json::to_vec_pretty(&serde_json::json!({
        "generation": 1,
        "live_beat_id": "b-1",
        "live_tree_sha256": "tree-1",
        "refs": { "main": "b-1" },
        "journal_file": "journal-g1.jsonl",
        "committed_journal_bytes": 3,
        "last_committed_tx_id": "tx-1",
        "committed_tx_ids": ["tx-1"],
    }))
    .unwrap();
    let (gen1, warn1) = publish_cas_locked(
        &lock,
        &SealedCasPayload {
            expected_prev_gen: None,
            next_gen: 1,
            required_blobs: req_blobs,
            required_trees: BTreeMap::new(),
            verify_blob_shas: verify_shas.clone(),
            blob_healer: None,
            journal_op: JournalWriteOp::WriteFull {
                journal_file: "journal-g1.jsonl".into(),
                bytes: b"{}\n".to_vec(),
            },
            sealed_head_json: head_g1,
        },
    )
    .expect("publish cas g1");
    assert_eq!(gen1, 1);
    assert!(warn1.is_none());
    assert!(disk_guard.finalize_after_cas_commit(true).is_none());
    assert_eq!(fs::read(&host_file).unwrap(), b"v1-host");

    // 2. Host-ok / CAS-pre-rename-fail rolls back host file cleanly to v1-host!
    let mut exp_v1 = BTreeMap::new();
    exp_v1.insert(canonical_or_absolute(&host_file), sha256_hex(b"v1-host"));
    let guard_rb = apply_disk_batch_atomic_two_phase(
        &[DiskBatchOp::Write {
            dst: host_file.clone(),
            bytes: b"v2-should-rollback".to_vec(),
        }],
        Some((&tx_dir, &lock)),
        Some(&exp_v1),
        Some(DiskTxCasCommitMarker {
            cas_dir: lock.dir().to_string_lossy().to_string(),
            target_generation: 2,
            tx_id: "tx-rb".into(),
        }),
    )
    .expect("stage host v2");
    {
        let _fault = __test_install_disk_batch_fault(TestDiskBatchFault::FailBeforeCasRename);
        let cas_err = publish_cas_locked(
            &lock,
            &SealedCasPayload {
                expected_prev_gen: Some(1),
                next_gen: 2,
                required_blobs: BTreeMap::new(),
                required_trees: BTreeMap::new(),
                verify_blob_shas: BTreeSet::new(),
                blob_healer: None,
                journal_op: JournalWriteOp::WriteFull {
                    journal_file: "journal-g2.jsonl".into(),
                    bytes: b"{}\n".to_vec(),
                },
                sealed_head_json: b"{\"generation\":2}".to_vec(),
            },
        );
        assert!(cas_err.is_err());
    }
    let _ = guard_rb.rollback("cas pre-rename failed".into());
    assert_eq!(fs::read(&host_file).unwrap(), b"v1-host");

    // 3. Corrupt on-disk CAS blob is healed via BlobHealingProvider + dir-fsync fault yields warning!
    fs::write(persist_dir.join("blobs").join(&blob_sha), b"corrupted").unwrap();
    let blob_for_healer = blob_bytes.clone();
    let sha_for_healer = blob_sha.clone();
    {
        let _fault = __test_install_disk_batch_fault(TestDiskBatchFault::FailCasDirSync);
        let (gen2, warn2) = publish_cas_locked(
            &lock,
            &SealedCasPayload {
                expected_prev_gen: Some(1),
                next_gen: 2,
                required_blobs: BTreeMap::new(),
                required_trees: BTreeMap::new(),
                verify_blob_shas: verify_shas,
                blob_healer: Some(Arc::new(move |s| {
                    (s == sha_for_healer).then(|| blob_for_healer.clone())
                })),
                journal_op: JournalWriteOp::WriteFull {
                    journal_file: "journal-g2.jsonl".into(),
                    bytes: b"{}\n".to_vec(),
                },
                sealed_head_json: b"{\"generation\":2}".to_vec(),
            },
        )
        .expect("post-rename dir sync fault must yield warning, not Err");
        assert_eq!(gen2, 2);
        assert!(warn2.is_some());
    }
    assert_eq!(
        fs::read(persist_dir.join("blobs").join(&blob_sha)).unwrap(),
        blob_bytes
    );

    // 4. Stale expected_prev_gen must fail closed before mutating CAS.
    let stale_err = publish_cas_locked(
        &lock,
        &SealedCasPayload {
            expected_prev_gen: Some(99),
            next_gen: 100,
            required_blobs: BTreeMap::new(),
            required_trees: BTreeMap::new(),
            verify_blob_shas: BTreeSet::new(),
            blob_healer: None,
            journal_op: JournalWriteOp::WriteFull {
                journal_file: "journal-g100.jsonl".into(),
                bytes: b"{}\n".to_vec(),
            },
            sealed_head_json: b"{}".to_vec(),
        },
    );
    assert!(stale_err.is_err(), "mismatched expected_prev_gen must fail closed");

    std::env::remove_var("DOTWORK_DEST_LOCKS_DIR");
}
