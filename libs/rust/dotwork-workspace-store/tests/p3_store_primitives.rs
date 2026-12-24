//! Phase 3 store-boundary invariants (Organ 2 — `dotwork-workspace-store`):
//! - Gate A25: Absolute canonical store-root reservation (`project.json`, `.dotproj` `room/*` &
//!   `blobs/*`, `<persist_dir>/*`, `<exploration_dir>/*`, paired `.pc.{tsx,css,d.ts}`) while
//!   allowing user `artifacts/foo.ts` in plain Vite folders.
//! - CandidateBlobArena pure staging + spill-cache flush & orphan cleanup.
//! - Plain-data `lock_and_observe -> prepare -> publish` 2PC matrix (happy path, `StaleCasGen`,
//!   `ExternalDiskDrift`, host-ok/CAS-fail rollback, irreversible post-CAS finalizer, on-demand
//!   `BlobHealingProvider`, and cross-anchor foreign active-owner refusal).

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use dotwork_workspace_store::{
    __test_install_disk_batch_fault, lock_and_observe, prepare, prune_orphan_spills, publish,
    sha256_hex, write_dest_active_owners, CandidateBlobArena, CasPublicationRequest, HostWriteOp,
    JournalWriteOp, PhysicalPathResolver, PrepareError, PublishOutcome, RejectReason,
    ReservedStoreRoots, SealedCasPayload, StoreError, TestDiskBatchFault, MISSING_DISK_FP,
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

    // Plain Vite project (`is_dotproj_dir_layout = false`) with active persist & exploration roots.
    let reserved = ReservedStoreRoots::for_project(
        Some(&project_root),
        false,
        Some(&persist_dir),
        Some(&exploration_dir),
    );
    let resolver = PhysicalPathResolver::new(
        vec![tmp.path().to_path_buf()],
        reserved,
    );

    // Gate A25: User `src/artifacts/foo.ts` and `artifacts/foo.ts` MUST BE ALLOWED!
    assert!(resolver
        .resolve_raw_host_dest(&project_root, "src/artifacts/foo.ts", true)
        .is_ok());
    assert!(resolver
        .resolve_raw_host_dest(&project_root, "artifacts/foo.ts", true)
        .is_ok());

    // `project.json` MUST be rejected as reserved store path!
    assert!(matches!(
        resolver.resolve_raw_host_dest(&project_root, "project.json", true),
        Err(StoreError::ReservedStorePath { .. })
    ));

    // Paired companions `.pc.tsx` / `.pc.css` / `.pc.d.ts` rejected at host-publication time,
    // allowed when `forbid_companions = false` (diagnostic Take staging).
    assert!(matches!(
        resolver.resolve_raw_host_dest(&project_root, "pc/card.pc.tsx", true),
        Err(StoreError::ReservedCompanionPath { .. })
    ));
    assert!(resolver
        .resolve_raw_host_dest(&project_root, "pc/card.pc.tsx", false)
        .is_ok());

    // Paths inside configured `<persist_dir>` and `<exploration_dir>` MUST be rejected!
    assert!(matches!(
        resolver.validate_canonical_dest(&persist_dir.join("head.json"), true),
        Err(StoreError::ReservedStorePath { .. })
    ));
    assert!(matches!(
        resolver.validate_canonical_dest(&exploration_dir.join("blobs/w1/abc"), true),
        Err(StoreError::ReservedStorePath { .. })
    ));

    // `.dotproj` directory layout additionally reserves `<project_root>/room/*` and `blobs/*`!
    let dotproj_reserved = ReservedStoreRoots::for_project(
        Some(&project_root),
        true,
        Some(&persist_dir),
        Some(&exploration_dir),
    );
    let dotproj_resolver = PhysicalPathResolver::new(
        vec![tmp.path().to_path_buf()],
        dotproj_reserved,
    );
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

    // Flush only >= 1024-byte blobs to spill dir; small stays memory-only.
    let flushed = arena.flush_large_to_spill_dir(&spill_dir, 1024).unwrap();
    assert_eq!(flushed, vec![big_sha.clone()]);
    assert!(spill_dir.join(&big_sha).is_file());
    assert!(!spill_dir.join(&small_sha).exists());

    // Plant an orphan spill file and prune keeping only `big_sha`.
    fs::write(spill_dir.join("orphan-deadbeef"), b"old").unwrap();
    let mut keep = BTreeSet::new();
    keep.insert(big_sha.clone());
    let removed = prune_orphan_spills(&spill_dir, &keep).unwrap();
    assert_eq!(removed, 1);
    assert!(spill_dir.join(&big_sha).is_file());
    assert!(!spill_dir.join("orphan-deadbeef").exists());
}

#[test]
fn p3_lock_and_observe_prepare_publish_2pc_matrix_and_blob_healing() {
    let _guard = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let tmp = tempfile::tempdir().unwrap();
    let locks_dir = tmp.path().join("dest-locks");
    std::env::set_var("DOTWORK_DEST_LOCKS_DIR", &locks_dir);

    let persist_dir = tmp.path().join("persist");
    let host_file = tmp.path().join("proj/card.pc");
    fs::create_dir_all(host_file.parent().unwrap()).unwrap();
    fs::write(&host_file, b"v0-host").unwrap();
    let v0_fp = sha256_hex(b"v0-host");

    let mut dsts = BTreeSet::new();
    dsts.insert(host_file.clone());

    // 1. Happy-path `HostAndCas` commit (gen 0 -> gen 1)
    let blob_bytes = b"hello-cas-blob-1".to_vec();
    let blob_sha = sha256_hex(&blob_bytes);
    let head_g1 = serde_json::to_vec_pretty(&serde_json::json!({
        "generation": 1,
        "journal_file": "journal-g1.jsonl",
        "committed_journal_bytes": 3,
        "last_committed_tx_id": "tx-1",
        "committed_tx_ids": ["tx-1"],
    }))
    .unwrap();
    let obs1 = lock_and_observe(&persist_dir, &dsts).expect("observe g0");
    assert_eq!(obs1.locked_cas_gen, None);
    let mut req_blobs = BTreeMap::new();
    req_blobs.insert(blob_sha.clone(), blob_bytes.clone());
    let mut verify_shas = BTreeSet::new();
    verify_shas.insert(blob_sha.clone());
    let prep1 = prepare(
        CasPublicationRequest {
            tx_id: "tx-1".into(),
            host_writes: vec![HostWriteOp {
                dst: host_file.clone(),
                bytes: b"v1-host".to_vec(),
                expected_prior_fp: Some(v0_fp.clone()),
            }],
            host_deletes: Vec::new(),
            cas_payload: Some(SealedCasPayload {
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
            }),
        },
        obs1,
    )
    .expect("prepare g1");
    let out1 = publish(prep1);
    assert_eq!(
        out1,
        PublishOutcome::CommittedCas {
            generation: 1,
            tx_id: "tx-1".into(),
            host_written: true,
            warning: None,
            write_fenced: false,
        }
    );
    assert_eq!(fs::read(&host_file).unwrap(), b"v1-host");

    // 2. Stale CAS generation MUST reject cleanly before any host write!
    let obs_stale = lock_and_observe(&persist_dir, &dsts).expect("observe g1");
    assert_eq!(obs_stale.locked_cas_gen, Some(1));
    assert_eq!(obs_stale.prev_committed_tx_ids, vec!["tx-1".to_string()]);
    let stale_err = prepare(
        CasPublicationRequest {
            tx_id: "tx-stale".into(),
            host_writes: vec![HostWriteOp {
                dst: host_file.clone(),
                bytes: b"stale-write".to_vec(),
                expected_prior_fp: Some(sha256_hex(b"v1-host")),
            }],
            host_deletes: Vec::new(),
            cas_payload: Some(SealedCasPayload {
                expected_prev_gen: Some(0), // stale!
                next_gen: 1,
                required_blobs: BTreeMap::new(),
                required_trees: BTreeMap::new(),
                verify_blob_shas: BTreeSet::new(),
                blob_healer: None,
                journal_op: JournalWriteOp::WriteFull {
                    journal_file: "journal-g1.jsonl".into(),
                    bytes: b"{}\n".to_vec(),
                },
                sealed_head_json: b"{}".to_vec(),
            }),
        },
        obs_stale,
    )
    .err()
    .expect("stale gen must fail closed");
    assert!(matches!(
        stale_err,
        PrepareError::Rejected(RejectReason::StaleCasGen {
            expected: Some(0),
            actual: Some(1)
        })
    ));
    assert_eq!(fs::read(&host_file).unwrap(), b"v1-host");

    // 3. ExternalDiskDrift MUST reject cleanly before any host write!
    let obs_drift = lock_and_observe(&persist_dir, &dsts).expect("observe g1");
    let drift_err = prepare(
        CasPublicationRequest {
            tx_id: "tx-drift".into(),
            host_writes: vec![HostWriteOp {
                dst: host_file.clone(),
                bytes: b"drift-write".to_vec(),
                expected_prior_fp: Some(MISSING_DISK_FP.into()),
            }],
            host_deletes: Vec::new(),
            cas_payload: None,
        },
        obs_drift,
    )
    .err()
    .expect("disk drift must fail closed");
    assert!(matches!(
        drift_err,
        PrepareError::Rejected(RejectReason::ExternalDiskDrift { .. })
    ));

    // 4. Host-ok / CAS-fail BEFORE head.json rename -> MUST roll back host to `v1-host`!
    {
        let _fault = __test_install_disk_batch_fault(TestDiskBatchFault::FailBeforeCasRename);
        let obs_rb = lock_and_observe(&persist_dir, &dsts).unwrap();
        let prep_rb = prepare(
            CasPublicationRequest {
                tx_id: "tx-rb".into(),
                host_writes: vec![HostWriteOp {
                    dst: host_file.clone(),
                    bytes: b"v2-should-rollback".to_vec(),
                    expected_prior_fp: Some(sha256_hex(b"v1-host")),
                }],
                host_deletes: Vec::new(),
                cas_payload: Some(SealedCasPayload {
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
                    sealed_head_json: b"{}".to_vec(),
                }),
            },
            obs_rb,
        )
        .unwrap();
        let out_rb = publish(prep_rb);
        assert!(matches!(out_rb, PublishOutcome::RejectedClean { .. }));
        assert_eq!(
            fs::read(&host_file).unwrap(),
            b"v1-host",
            "Pre-CAS failure MUST roll back host files to exact before-images!"
        );
    }

    // 5. On-demand BlobHealingProvider + Post-CAS irreversible finalizer (`FailCasDirSync`):
    //    Delete `blob_sha` on disk; healer restores it, head.json swaps to gen 2, and
    //    FailCasDirSync emits warning + write_fenced=true WITHOUT rolling back `v2-healed`!
    fs::remove_file(persist_dir.join("blobs").join(&blob_sha)).unwrap();
    {
        let _fault = __test_install_disk_batch_fault(TestDiskBatchFault::FailCasDirSync);
        let obs_heal = lock_and_observe(&persist_dir, &dsts).unwrap();
        let healer_bytes = blob_bytes.clone();
        let healer_sha = blob_sha.clone();
        let head_g2 = serde_json::to_vec_pretty(&serde_json::json!({
            "generation": 2,
            "journal_file": "journal-g2.jsonl",
            "committed_journal_bytes": 3,
            "last_committed_tx_id": "tx-2",
            "committed_tx_ids": ["tx-1", "tx-2"],
        }))
        .unwrap();
        let prep_heal = prepare(
            CasPublicationRequest {
                tx_id: "tx-2".into(),
                host_writes: vec![HostWriteOp {
                    dst: host_file.clone(),
                    bytes: b"v2-healed".to_vec(),
                    expected_prior_fp: Some(sha256_hex(b"v1-host")),
                }],
                host_deletes: Vec::new(),
                cas_payload: Some(SealedCasPayload {
                    expected_prev_gen: Some(1),
                    next_gen: 2,
                    required_blobs: BTreeMap::new(),
                    required_trees: BTreeMap::new(),
                    verify_blob_shas: verify_shas.clone(),
                    blob_healer: Some(Arc::new(move |sha: &str| {
                        if sha == healer_sha {
                            Some(healer_bytes.clone())
                        } else {
                            None
                        }
                    })),
                    journal_op: JournalWriteOp::WriteFull {
                        journal_file: "journal-g2.jsonl".into(),
                        bytes: b"{}\n".to_vec(),
                    },
                    sealed_head_json: head_g2,
                }),
            },
            obs_heal,
        )
        .unwrap();
        let out_heal = publish(prep_heal);
        assert!(out_heal.must_install(), "Post-CAS swap MUST be irreversible");
        assert!(out_heal.write_fenced(), "FailCasDirSync MUST set write_fenced");
        assert!(out_heal.warning().is_some());
        assert_eq!(
            fs::read(&host_file).unwrap(),
            b"v2-healed",
            "Post-CAS finalizer MUST NEVER roll back committed host files!"
        );
        assert_eq!(
            fs::read(persist_dir.join("blobs").join(&blob_sha)).unwrap(),
            blob_bytes,
            "Missing CAS blob must be healed on disk!"
        );
    }

    // 6. Cross-anchor foreign active-owner refusal!
    let foreign_tx_dir = tmp.path().join("foreign-anchor/disk-tx");
    fs::create_dir_all(&foreign_tx_dir).unwrap();
    fs::write(foreign_tx_dir.join("pending.json"), b"{}").unwrap();
    let canon_dsts: BTreeSet<PathBuf> = dsts
        .iter()
        .map(|p| fs::canonicalize(p).unwrap())
        .collect();
    write_dest_active_owners(&canon_dsts, "foreign-tx-99", &foreign_tx_dir, 42, 99).unwrap();
    let err_foreign = lock_and_observe(&persist_dir, &dsts)
        .err()
        .expect("foreign unresolved pending.json must block lock_and_observe");
    assert!(matches!(
        err_foreign,
        PrepareError::Rejected(RejectReason::Conflict(_))
    ));

    std::env::remove_var("DOTWORK_DEST_LOCKS_DIR");
}
