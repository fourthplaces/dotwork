//! Invariant tests for `dotwork-workspace-core`:
//! - Typed `PcRelPath` / `PcPathConfig` normalization (nested `pc/` preservation)
//! - `PcIncarnationHistory` same-rev delete+recreate boundaries & absence intervals
//! - `attest` receipts (`StagedDraftBasis`, `PreparedKeepBasis`, `ConfirmMetadataBasis`)
//! - Canonical `validate_base_rev`

use std::collections::BTreeMap;

use dotwork_workspace_core::{
    issue_staged_draft_receipt, validate_base_rev, verify_staged_draft_receipt, IncarnationId,
    PcIncarnationHistory, PcPathConfig, PcRelPath, StagedDraftBasis, WorkspacePath,
};

fn ws(s: &str) -> WorkspacePath {
    WorkspacePath::parse(s).unwrap()
}

#[test]
fn typed_pc_paths_never_misstrip_nested_pc_directories() {
    let single = PcPathConfig::SingleDir;
    assert_eq!(
        PcRelPath::parse_client_input("card.pc", &single, |_| false)
            .unwrap()
            .as_str(),
        "card.pc"
    );
    assert_eq!(
        PcRelPath::parse_client_input("pc/card.pc", &single, |_| false)
            .unwrap()
            .as_str(),
        "card.pc"
    );
    assert_eq!(
        PcRelPath::parse_client_input("pc/card.pc", &single, |wp| wp.as_str() == "pc/pc/card.pc")
            .unwrap()
            .as_str(),
        "pc/card.pc"
    );

    let multi = PcPathConfig::MultiDir {
        allowed_prefixes: vec!["pc".into(), "ui".into()],
    };
    assert_eq!(
        PcRelPath::parse_client_input("pc/ui/card.pc", &multi, |_| false)
            .unwrap()
            .as_str(),
        "pc/ui/card.pc"
    );
    assert_eq!(
        PcRelPath::parse_client_input("ui/card.pc", &multi, |_| false)
            .unwrap()
            .as_str(),
        "ui/card.pc"
    );
    assert!(PcRelPath::parse_client_input("../escape.pc", &multi, |_| false).is_err());
    assert!(PcRelPath::parse_client_input("\0bad.pc", &multi, |_| false).is_err());
}

#[test]
fn pc_incarnation_history_tracks_delete_recreate_intervals_and_same_rev_breaks() {
    let mut hist = PcIncarnationHistory::new();
    let card = PcRelPath::from_canonical("card.pc").unwrap();

    let inc1 = hist.record_present(&card, 1, "v1".into());
    assert_eq!(inc1, IncarnationId(1));
    assert_eq!(hist.record_present(&card, 2, "v2".into()), inc1);
    assert!(!hist.had_absence_between(&card, 1, 2));

    // Delete at rev 3, recreate at rev 4 -> incarnation MUST advance to 2!
    hist.record_deleted(&card, 3);
    assert_eq!(hist.current_incarnation(&card), None);
    let inc2 = hist.record_present(&card, 4, "v3".into());
    assert_eq!(inc2, IncarnationId(2));
    assert!(hist.had_absence_between(&card, 1, 4));
    assert!(hist.had_absence_between(&card, 2, 4));
    assert!(!hist.had_absence_between(&card, 4, 4));

    // Same-revision delete + recreate at rev 5 MUST also bump incarnation to 3!
    hist.record_deleted(&card, 5);
    let inc3 = hist.record_present(&card, 5, "v4".into());
    assert_eq!(inc3, IncarnationId(3));
    assert!(hist.had_absence_between(&card, 4, 5));

    // C9 P0-02: Even after 40 further edits (> MAX_PC_REV_HISTORY = 32) evict the tombstone
    // from the source ring, permanent incarnation watermarks MUST still detect absence across
    // the old incarnation boundary!
    for rev in 6..=46 {
        assert_eq!(hist.record_present(&card, rev, format!("v{rev}")), inc3);
    }
    assert!(
        hist.had_absence_between(&card, 1, 46),
        "C9 P0-02: incarnation boundary MUST remain enforced after >32 subsequent edits!"
    );
    assert!(
        hist.had_absence_between(&card, 4, 46),
        "C9 P0-02: deletion boundary at rev 5 MUST remain enforced after >32 subsequent edits!"
    );
    assert!(
        !hist.had_absence_between(&card, 5, 46),
        "Same incarnation edits after rev 5 must not falsely report absence"
    );

    // Explicit gross-rewrite incarnation break MUST advance incarnation & block older baseRevs
    let inc4 = hist.record_incarnation_break(&card, 47, "gross-rewrite".into());
    assert_eq!(inc4, IncarnationId(4));
    assert!(hist.had_absence_between(&card, 46, 47));
}

#[test]
fn attest_staged_draft_receipts_reject_incarnation_and_touched_path_drift() {
    let card = PcRelPath::from_canonical("card.pc").unwrap();
    let mut inc_v1 = BTreeMap::new();
    inc_v1.insert(card.clone(), Some(IncarnationId(1)));
    let basis = StagedDraftBasis::new(
        "ws-1",
        "prop-1",
        5,
        vec![ws("pc/card.pc"), ws("code/app.ts")],
        inc_v1,
    )
    .unwrap();
    let receipt = issue_staged_draft_receipt(&basis).unwrap();
    assert!(verify_staged_draft_receipt(&receipt, &basis).is_ok());

    let mut inc_del = BTreeMap::new();
    inc_del.insert(card.clone(), None);
    let basis_del = StagedDraftBasis::new(
        "ws-1",
        "prop-1",
        5,
        vec![ws("pc/card.pc"), ws("code/app.ts")],
        inc_del,
    )
    .unwrap();
    assert!(verify_staged_draft_receipt(&receipt, &basis_del).is_err());

    let mut inc_v2 = BTreeMap::new();
    inc_v2.insert(card.clone(), Some(IncarnationId(2)));
    let basis_recreated = StagedDraftBasis::new(
        "ws-1",
        "prop-1",
        5,
        vec![ws("pc/card.pc"), ws("code/app.ts")],
        inc_v2,
    )
    .unwrap();
    assert!(verify_staged_draft_receipt(&receipt, &basis_recreated).is_err());

    // Code-only staged draft (zero .pc targets) still produces a verifiable receipt over touched_paths
    let code_basis = StagedDraftBasis::new(
        "ws-1",
        "prop-code",
        5,
        vec![ws("code/behavior.js")],
        BTreeMap::new(),
    )
    .unwrap();
    let code_receipt = issue_staged_draft_receipt(&code_basis).unwrap();
    assert!(verify_staged_draft_receipt(&code_receipt, &code_basis).is_ok());
}

#[test]
fn code_asset_path_strips_at_most_one_code_prefix_and_doc_key_classifies_all_namespaces() {
    use dotwork_workspace_core::{CodeAssetPath, DocNamespace, WorkspaceDocKey};

    // Direction-sensitive import normalization MUST NOT loop stripping nested `code/`!
    assert_eq!(
        CodeAssetPath::from_raw_compiler_import("./app.ts")
            .unwrap()
            .as_str(),
        "app.ts"
    );
    assert_eq!(
        CodeAssetPath::from_raw_compiler_import("/code/app.ts")
            .unwrap()
            .as_str(),
        "app.ts"
    );
    let nested = CodeAssetPath::from_raw_compiler_import("code/code/nested.ts").unwrap();
    assert_eq!(nested.as_str(), "code/nested.ts");
    assert_eq!(nested.to_workspace_path().as_str(), "code/code/nested.ts");

    // Canonical constructor never strips even one `code/` prefix.
    assert_eq!(
        CodeAssetPath::from_canonical("code/nested.ts")
            .unwrap()
            .as_str(),
        "code/nested.ts"
    );

    // Complete namespace partition (incl. brushwork/*, derived/*, shaders/*, sources/*, project.json).
    let cases = [
        ("pc/card.pc", DocNamespace::Pc, true, false),
        ("code/app.ts", DocNamespace::Code, true, false),
        ("assets/book.json", DocNamespace::Assets, true, false),
        ("designs/hero.dotwork", DocNamespace::Designs, true, false),
        ("engines/custom/index.ts", DocNamespace::Engines, true, false),
        ("shaders/glow.wgsl", DocNamespace::Shaders, true, false),
        ("brushwork/canvas.dwpt", DocNamespace::Brushwork, true, false),
        ("derived/cache.json", DocNamespace::Derived, false, false),
        ("sources/ref.png", DocNamespace::Sources, false, false),
        ("dotwork.toml", DocNamespace::DotworkToml, true, false),
        ("project.json", DocNamespace::ProjectManifest, false, true),
        ("preview.png", DocNamespace::AuthoredPreview, true, false),
        ("Card.swift", DocNamespace::NativeCompanion, true, false),
    ];
    for (raw, expected_ns, authorable, semantic_manifest) in cases {
        let key = WorkspaceDocKey::from_canonical(raw).unwrap();
        assert_eq!(key.namespace(), expected_ns, "namespace for {raw}");
        assert_eq!(
            key.is_client_authorable(),
            authorable,
            "authorable for {raw}"
        );
        assert_eq!(
            key.is_semantic_manifest(),
            semantic_manifest,
            "semantic manifest for {raw}"
        );
    }
}

#[test]
fn ancestor_selector_enforces_hash_domains_and_fails_legacy_hash_only_after_incarnation_break() {
    use dotwork_workspace_core::{
        fnv1a_64_lf_hex16, sha256_hex, AncestorSelector, AncestorUnavailable, IncarnationProof,
    };

    let mut hist = PcIncarnationHistory::new();
    let card = PcRelPath::from_canonical("card.pc").unwrap();
    let v1 = "public component Card {\n  render div { text \"v1\" }\n}\n";
    let v1_crlf = v1.replace('\n', "\r\n");
    assert_eq!(
        fnv1a_64_lf_hex16(v1),
        fnv1a_64_lf_hex16(&v1_crlf),
        "FNV-1a lens hash must ignore \\r bytes"
    );

    let inc1 = hist.record_present(&card, 1, v1.to_string());
    let v1_sha = sha256_hex(v1.as_bytes());
    let v1_lens = fnv1a_64_lf_hex16(v1);

    // Before any break, BOTH LegacyHashOnly and Verified(inc1) succeed across exact SHA and Lens hash!
    assert_eq!(
        hist.ancestor_for_merge(
            &card,
            &AncestorSelector::ByExactDiskSha256 {
                sha256: v1_sha.clone(),
                proof: IncarnationProof::LegacyHashOnly,
            }
        )
        .unwrap(),
        v1
    );
    assert_eq!(
        hist.ancestor_for_merge(
            &card,
            &AncestorSelector::ByLensHash16 {
                fnv1a_lf_hex16: v1_lens.clone(),
                proof: IncarnationProof::Verified(inc1),
            }
        )
        .unwrap(),
        v1
    );

    // Delete and recreate with IDENTICAL bytes (Gate B12)!
    hist.record_deleted(&card, 2);
    let inc2 = hist.record_present(&card, 3, v1.to_string());
    assert_ne!(inc1, inc2);

    // LegacyHashOnly MUST fail conservatively even though bytes are identical!
    assert_eq!(
        hist.ancestor_for_merge(
            &card,
            &AncestorSelector::ByLensHash16 {
                fnv1a_lf_hex16: v1_lens.clone(),
                proof: IncarnationProof::LegacyHashOnly,
            }
        ),
        Err(AncestorUnavailable::IncarnationBreakRequiresToken(
            "card.pc".to_string()
        ))
    );
    assert_eq!(
        hist.ancestor_for_merge(
            &card,
            &AncestorSelector::ByExactDiskSha256 {
                sha256: v1_sha.clone(),
                proof: IncarnationProof::Verified(inc1),
            }
        ),
        Err(AncestorUnavailable::IncarnationMismatch {
            path: "card.pc".to_string(),
            expected: inc1,
            current: inc2,
        })
    );
    // Verified(inc2) succeeds cleanly!
    assert_eq!(
        hist.ancestor_for_merge(
            &card,
            &AncestorSelector::ByExactDiskSha256 {
                sha256: v1_sha,
                proof: IncarnationProof::Verified(inc2),
            }
        )
        .unwrap(),
        v1
    );
}

#[test]
fn disk_expectation_reader_context_disclosure_and_replay_cursor_invariants() {
    use dotwork_workspace_core::{
        AuthoritativeCounters, BeatVisibility, ChannelPolicy, DiskExpectation, EdgeDisclosure,
        ReaderAuth, ReaderContext, RefVisibility, ReplayCursor, VisibilityUnion, INITIAL_EPOCH,
        INITIAL_MAIN_REV,
    };

    // Counter defaults (epoch MUST initialize to 1, matching sessions/mod.rs:2994!)
    let counters = AuthoritativeCounters::default();
    assert_eq!(counters.main_rev, INITIAL_MAIN_REV);
    assert_eq!(counters.epoch, INITIAL_EPOCH);
    assert_eq!(counters.epoch, 1);

    // All 4 DiskExpectation modes
    assert!(DiskExpectation::Baseline("sha-a".into()).is_satisfied_by("sha-a"));
    assert!(!DiskExpectation::Baseline("sha-a".into()).is_satisfied_by("sha-b"));
    let merged = DiskExpectation::MergedAgainst {
        baseline_sha: "sha-base".into(),
        main_head_sha: "sha-main".into(),
    };
    assert!(merged.is_satisfied_by("sha-base"));
    assert!(merged.is_satisfied_by("sha-main"));
    assert!(!merged.is_satisfied_by("sha-ide-edit"));
    assert!(DiskExpectation::ObservedInput("sha-obs".into()).is_satisfied_by("sha-obs"));
    assert!(DiskExpectation::ExplicitOverwrite.is_satisfied_by("anything"));

    // ReaderContext authorization across Public, ActorPrivate, SessionScoped, SystemHidden
    let anon = ReaderContext::public("boot-1", 1);
    let alice = ReaderContext {
        authority_instance_id: "boot-1".into(),
        workspace_incarnation: 1,
        auth: ReaderAuth::ChannelParticipant {
            principal_id: "alice".into(),
            on_behalf_of: None,
            badge: None,
            channel_session_id: "cs-1".into(),
            channel_id: "ch-1".into(),
            auth_gen: 1,
            policy: ChannelPolicy::Editor,
            include_private_admin: false,
        },
    };
    let trusted = ReaderContext {
        authority_instance_id: "boot-1".into(),
        workspace_incarnation: 1,
        auth: ReaderAuth::TrustedLocalCaller,
    };

    let priv_ref = RefVisibility::ActorPrivate {
        owner: "alice".into(),
    };
    assert!(!anon.can_view_ref(&priv_ref));
    assert!(alice.can_view_ref(&priv_ref));
    assert!(trusted.can_view_ref(&priv_ref));

    assert!(!anon.can_view_ref(&RefVisibility::SystemHidden));
    assert!(!alice.can_view_ref(&RefVisibility::SystemHidden));
    assert!(trusted.can_view_ref(&RefVisibility::SystemHidden));
    assert!(!anon.can_view_beat(&BeatVisibility::SystemHidden));

    // Compaction edge disclosure inherits most restrictive
    let combined = EdgeDisclosure::most_restrictive(
        &EdgeDisclosure::PublicAncestry,
        &EdgeDisclosure::PrivateProvenance {
            owner: "alice".into(),
        },
    );
    assert!(!anon.can_traverse_edge(&combined));
    assert!(alice.can_traverse_edge(&combined));

    // VisibilityUnion public->private transition wakes public viewers too!
    let pub_to_priv = VisibilityUnion::public().merge(&VisibilityUnion::actor_only("alice"));
    assert!(pub_to_priv.matches_reader(&anon));
    assert!(pub_to_priv.matches_reader(&alice));

    // Gate B17: ReplayCursor forces resync if durable_seq > current (reopen reset) or boot/incarnation differs!
    let cursor = ReplayCursor {
        authority_instance_id: "boot-1".into(),
        workspace_incarnation: 1,
        durable_seq: 50,
        epoch: 1,
        audience_hash: alice.audience_key(),
        topic_scope: Default::default(),
    };
    assert!(!cursor.requires_resync("boot-1", 1, 55, 1, &alice.audience_key()));
    assert!(cursor.requires_resync("boot-1", 1, 10, 1, &alice.audience_key()));
    assert!(cursor.requires_resync("boot-2", 1, 55, 1, &alice.audience_key()));
    assert!(cursor.requires_resync("boot-1", 2, 55, 1, &alice.audience_key()));
    assert!(cursor.requires_resync("boot-1", 1, 55, 2, &alice.audience_key()));
    assert!(cursor.requires_resync("boot-1", 1, 55, 1, &anon.audience_key()));
}

#[test]
fn validate_base_rev_rejects_zero_and_future_revisions() {
    assert_eq!(validate_base_rev(None, 5).unwrap(), None);
    assert_eq!(validate_base_rev(Some(1), 5).unwrap(), Some(1));
    assert_eq!(validate_base_rev(Some(5), 5).unwrap(), Some(5));
    assert!(validate_base_rev(Some(0), 5).is_err());
    assert!(validate_base_rev(Some(6), 5).is_err());
}
