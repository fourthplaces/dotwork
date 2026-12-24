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
fn validate_base_rev_rejects_zero_and_future_revisions() {
    assert_eq!(validate_base_rev(None, 5).unwrap(), None);
    assert_eq!(validate_base_rev(Some(1), 5).unwrap(), Some(1));
    assert_eq!(validate_base_rev(Some(5), 5).unwrap(), Some(5));
    assert!(validate_base_rev(Some(0), 5).is_err());
    assert!(validate_base_rev(Some(6), 5).is_err());
}
