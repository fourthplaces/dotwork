//! Live Multi-Actor `dotwork-server` Multiplayer Stress Suite.
//!
//! Exercises the FULL live stack (`SessionStore` + `SessionReconciler` + `pc_rev_history` +
//! `paperclip::graft::merge_pc_documents` + `MutationOp::UpsertComponentSource` + `p:filesystem`
//! Disk Participant) when Studio Designers, external Claude Code disk writes, and parallel AI
//! agents edit the SAME `.pc` file simultaneously.

use std::collections::BTreeMap;
use std::sync::Arc;

use dotwork_server::{
    Actor, AutoVisionProvider, ChannelBatchOutcome, ConflictPolicy, FeedTopic, FieldPath,
    HelloProfile, HelloRequest, LlmDesignerProvider, OpenSessionInput, ParticipantKind, Principal,
    SessionStore, StateOp, CHANNEL_PROTOCOL_VERSION,
};
use paperclip::{Expr, MutationOp};
use serde_json::json;

const APP_PC_BASE: &str = r#"target html

public token surface = #f6f2ea
public token ink = #141210
public variant dark
token variant dark {
  surface: #141210
  ink: #f3eee6
}

/**
 * Primary exhibition hero
 * @frame(x: 40, y: 40, width: 640, height: 480)
 */
public component Hero {
  prop title: string = "Atelier"
  render section root {
    style {
      display: flex
      flexDirection: column
      padding: 20px
      gap: 12px
    }
    header masthead {
      style {
        padding: 16px
        color: #141210
      }
      text "Issue 04"
    }
    div body {
      style {
        padding: 12px
      }
      text "Light and Shadow"
    }
  }
}
"#;

fn make_live_store() -> (Arc<SessionStore>, String, tempfile::TempDir) {
    let tmp = tempfile::tempdir().expect("tempdir");
    let pc_dir = tmp.path().join("pc");
    std::fs::create_dir_all(&pc_dir).expect("mkdir pc");
    std::fs::write(pc_dir.join("app.pc"), APP_PC_BASE).expect("write app.pc");
    std::fs::write(
        tmp.path().join("project.json"),
        json!({
            "format": "dotwork.project",
            "version": 1,
            "id": "live-mp-stress",
            "title": "Live Multiplayer Stress",
            "engine": "html",
            "designs": [],
            "pcEntries": [
                { "id": "app", "path": "app.pc", "target": "html", "label": "App", "active": true }
            ]
        })
        .to_string(),
    )
    .expect("write project.json");

    let store = SessionStore::new(
        LlmDesignerProvider::from_env(),
        AutoVisionProvider::disabled(),
        false,
    );
    let (ws_id, _, _) = store
        .open_session(OpenSessionInput {
            source_path: Some(tmp.path().to_path_buf()),
            ..Default::default()
        })
        .expect("open workspace");
    (store, ws_id, tmp)
}

fn hello_req(ws_id: &str, name: &str) -> HelloRequest {
    HelloRequest {
        protocol_version: CHANNEL_PROTOCOL_VERSION,
        workspace_id: ws_id.to_string(),
        resume_token: None,
        profile: HelloProfile {
            name: name.to_string(),
            avatar_hash: None,
            capabilities: vec!["ui".to_string()],
            features: Default::default(),
            ..Default::default()
        },
        topics: vec![FeedTopic::Docs],
        cursors: BTreeMap::new(),
        stateless: false,
    }
}

#[test]
fn live_01_stale_base_rev_pc_replace_merges_with_concurrent_studio_style_edit() {
    let (store, ws_id, _tmp) = make_live_store();
    let designer_sess = store
        .join_channel(
            &ws_id,
            Principal::local_owner("p:craig"),
            &hello_req(&ws_id, "Craig"),
        )
        .expect("join designer");

    // 1. At rev 1, Studio Designer edits `masthead.padding` from `16px` -> `32px` via fine op.
    let base_doc = paperclip::parse_document(APP_PC_BASE, "app.pc").unwrap();
    let masthead_id = match &base_doc.components[0].render.as_ref().unwrap().children[0] {
        paperclip::ChildNode::Element(el) => el.id.clone(),
        _ => panic!("expected masthead element"),
    };
    let designer_out = store
        .reconcile_channel_batch(
            &ws_id,
            &designer_sess.session_id,
            "Designer adjusts masthead padding",
            Some(1),
            vec![StateOp::Pc {
                path: "app.pc".into(),
                op: MutationOp::SetElementStyleDecl {
                    element_id: masthead_id,
                    variant_combo: Vec::new(),
                    property: "padding".into(),
                    value: Expr::Measurement {
                        value: 32.0,
                        unit: "px".into(),
                    },
                },
            }],
            None,
            None,
        )
        .expect("designer edit");
    assert!(matches!(designer_out, ChannelBatchOutcome::Committed { rev: 2, .. }));

    // 2. External Claude Code / Peer computed its edit from STALE rev 1 (still has padding: 16px!)
    //    and changed `masthead.color` to `#b83724` + appended `footer colophon`!
    let claude_stale_pc = APP_PC_BASE
        .replace("color: #141210", "color: #b83724")
        .replace(
            "      text \"Light and Shadow\"\n    }\n  }",
            "      text \"Light and Shadow\"\n    }\n    footer colophon {\n      style { padding: 8px }\n      text \"Edition 04\"\n    }\n  }",
        );

    let write_out = store
        .write_pc_file_reconciled(
            &ws_id,
            "app.pc",
            &claude_stale_pc,
            Actor::new("agent:claude", ParticipantKind::Agent, "Claude"),
            Some(1), // STALE base_rev!
            ConflictPolicy::RejectOnConflict,
        )
        .expect("disjoint stale PcReplace must algebraically merge cleanly with 0 conflicts");
    assert!(write_out.hot_reloaded);

    let live_src = store.read_pc_file(&ws_id, "app.pc").unwrap().unwrap();
    assert!(live_src.contains("padding: 32px"), "Designer padding clobbered:\n{live_src}");
    assert!(live_src.contains("color: #b83724"), "Claude color missing:\n{live_src}");
    assert!(live_src.contains("footer colophon"), "Claude footer missing:\n{live_src}");
    assert!(paperclip::parse_document(&live_src, "app.pc").is_ok());
}

#[test]
fn live_02_stale_base_rev_same_property_collision_rejects_with_exact_path_and_lww_preserves_designer() {
    let (store, ws_id, _tmp) = make_live_store();
    let designer_sess = store
        .join_channel(
            &ws_id,
            Principal::local_owner("p:craig"),
            &hello_req(&ws_id, "Craig"),
        )
        .expect("join designer");

    let base_doc = paperclip::parse_document(APP_PC_BASE, "app.pc").unwrap();
    let masthead_id = match &base_doc.components[0].render.as_ref().unwrap().children[0] {
        paperclip::ChildNode::Element(el) => el.id.clone(),
        _ => panic!("expected masthead element"),
    };
    store
        .reconcile_channel_batch(
            &ws_id,
            &designer_sess.session_id,
            "Designer sets padding 32px",
            Some(1),
            vec![StateOp::Pc {
                path: "app.pc".into(),
                op: MutationOp::SetElementStyleDecl {
                    element_id: masthead_id,
                    variant_combo: Vec::new(),
                    property: "padding".into(),
                    value: Expr::Measurement {
                        value: 32.0,
                        unit: "px".into(),
                    },
                },
            }],
            None,
            None,
        )
        .unwrap();

    // Peer submits STALE rev 1 changing BOTH the SAME `padding` (16->8px) AND disjoint `color`!
    let conflicting_pc = APP_PC_BASE
        .replace("padding: 16px", "padding: 8px")
        .replace("color: #141210", "color: #b83724");

    // 1. Under RejectOnConflict: blocked with exact AST conflict path `Hero.root.masthead.padding`!
    let err = match store.write_pc_file_reconciled(
        &ws_id,
        "app.pc",
        &conflicting_pc,
        Actor::new("agent:peer", ParticipantKind::Agent, "Peer"),
        Some(1),
        ConflictPolicy::RejectOnConflict,
    ) {
        Ok(_) => panic!("exact same-property collision must block under RejectOnConflict"),
        Err(e) => e,
    };
    assert!(
        err.contains("Hero.root.masthead.padding"),
        "expected exact AST conflict path, got: {err}"
    );
    let after_reject = store.read_pc_file(&ws_id, "app.pc").unwrap().unwrap();
    assert!(after_reject.contains("padding: 32px"), "{after_reject}");

    // 2. Under LastWriteWins: Studio Designer STILL wins the `padding` tie (32px), while Peer's
    //    disjoint `color: #b83724` lands cleanly instead of whole-file clobbering!
    store
        .write_pc_file_reconciled(
            &ws_id,
            "app.pc",
            &conflicting_pc,
            Actor::new("agent:peer", ParticipantKind::Agent, "Peer"),
            Some(1),
            ConflictPolicy::LastWriteWins,
        )
        .expect("LWW merged write succeeds");
    let after_lww = store.read_pc_file(&ws_id, "app.pc").unwrap().unwrap();
    assert!(after_lww.contains("padding: 32px"), "Designer must win exact tie:\n{after_lww}");
    assert!(after_lww.contains("color: #b83724"), "Peer disjoint color must land:\n{after_lww}");
}

#[test]
fn live_03_four_parallel_agents_upsert_components_in_same_file_plus_independent_undo() {
    let (store, ws_id, _tmp) = make_live_store();

    let agents: Vec<_> = ["Nav", "Card", "Sidebar", "Footer"]
        .iter()
        .enumerate()
        .map(|(i, name)| {
            let sess = store
                .join_channel(
                    &ws_id,
                    Principal::local_owner(format!("p:worker-{i}")),
                    &hello_req(&ws_id, name),
                )
                .expect("join worker");
            (*name, sess)
        })
        .collect();

    // All 4 agents submit `UpsertComponentSource` against `app.pc` from the EXACT SAME `base_rev: Some(1)`!
    for (name, sess) in &agents {
        let comp_src = format!(
            "public component {name} {{\n  render div root {{\n    style {{ padding: 12px }}\n    text \"{name} Slice\"\n  }}\n}}\n"
        );
        let out = store
            .reconcile_channel_batch(
                &ws_id,
                &sess.session_id,
                &format!("Add {name}"),
                Some(1), // ALL stale at rev 1!
                vec![StateOp::Pc {
                    path: "app.pc".into(),
                    op: MutationOp::UpsertComponentSource {
                        name: (*name).to_string(),
                        source: comp_src,
                    },
                }],
                Some(format!("tx-{name}")),
                None,
            )
            .expect("upsert batch");
        assert!(
            matches!(out, ChannelBatchOutcome::Committed { .. }),
            "disjoint component `{name}` must commit cleanly from base_rev=1, got {out:?}"
        );
    }

    let combined = store.read_pc_file(&ws_id, "app.pc").unwrap().unwrap();
    for name in ["Hero", "Nav", "Card", "Sidebar", "Footer"] {
        assert!(
            combined.contains(&format!("public component {name}")),
            "missing `{name}`:\n{combined}"
        );
    }

    // Worker 1 (`Card`) independently undoes ONLY `Card` — `Nav`, `Sidebar`, `Footer`, `Hero` stay intact!
    let undo_out = store
        .undo_channel_session(&ws_id, &agents[1].1.session_id)
        .expect("undo Card");
    assert!(
        matches!(undo_out, Some(ChannelBatchOutcome::Committed { .. })),
        "independent undo of Card failed: {undo_out:?}"
    );
    let after_undo = store.read_pc_file(&ws_id, "app.pc").unwrap().unwrap();
    assert!(!after_undo.contains("public component Card"), "Card should be undone:\n{after_undo}");
    for name in ["Hero", "Nav", "Sidebar", "Footer"] {
        assert!(
            after_undo.contains(&format!("public component {name}")),
            "undo of Card must NOT disturb `{name}`:\n{after_undo}"
        );
    }

    // Redo brings `Card` right back!
    let redo_out = store
        .redo_channel_session(&ws_id, &agents[1].1.session_id)
        .expect("redo Card");
    assert!(matches!(redo_out, Some(ChannelBatchOutcome::Committed { .. })));
    let after_redo = store.read_pc_file(&ws_id, "app.pc").unwrap().unwrap();
    assert!(after_redo.contains("public component Card"), "{after_redo}");
}

#[test]
fn live_04_external_claude_disk_add_component_preserves_designer_lease_without_epoch_bump() {
    let (store, ws_id, _tmp) = make_live_store();
    let designer = store
        .join_channel(
            &ws_id,
            Principal::local_owner("p:craig"),
            &hello_req(&ws_id, "Craig"),
        )
        .expect("join designer");

    // Designer holds an active live drag/style lease on `Hero`'s root padding!
    store
        .acquire_channel_lease(
            &ws_id,
            &designer.session_id,
            FieldPath::parse("pc/app.pc/el/root/style/_base/padding"),
            60_000,
        )
        .expect("acquire lease");

    // External Claude Code adds a brand-new `PricingCard` component + token `gold` to `app.pc` on disk!
    let claude_disk = format!(
        "{}\n\npublic component PricingCard {{\n  render article root {{\n    style {{ padding: 24px }}\n    text \"Pro Plan\"\n  }}\n}}\n",
        APP_PC_BASE.replace(
            "public token ink = #141210",
            "public token ink = #141210\npublic token gold = #b88b3a"
        )
    );
    let disk_out = store
        .ingest_disk_pc_change(&ws_id, "app.pc", &claude_disk, false)
        .expect("disk ingest");
    assert!(
        !disk_out.epoch_bumped,
        "adding a component on disk must lower to UpsertComponentSource WITHOUT an epoch bump!"
    );
    assert_eq!(disk_out.epoch, 1);
    assert_eq!(
        disk_out.revoked_lease_count, 0,
        "Designer's active lease on Hero must NOT be revoked!"
    );
    assert!(disk_out.lowered_op_count >= 2);

    let live_src = store.read_pc_file(&ws_id, "app.pc").unwrap().unwrap();
    assert!(live_src.contains("public token gold = #b88b3a"), "{live_src}");
    assert!(live_src.contains("public component PricingCard"), "{live_src}");

    // Conversely, a destructive branch switch (`force_epoch_bump: true`, as signaled on `.git/HEAD`
    // change) that deletes `Hero` MUST still trigger an epoch bump and revoke the lease!
    let branch_switch = "target html\n\npublic component TotallyDifferent {\n  render div root {\n    text \"Branch B\"\n  }\n}\n";
    let switch_out = store
        .ingest_disk_pc_change(&ws_id, "app.pc", branch_switch, true)
        .expect("branch switch");
    assert!(
        switch_out.epoch_bumped,
        "destructive component deletion must still bump epoch!"
    );
    assert_eq!(switch_out.epoch, 2);
}

#[test]
fn live_05_channel_stale_pc_replace_preserves_designer_frame_drag_and_reorder() {
    let (store, ws_id, _tmp) = make_live_store();
    let designer = store
        .join_channel(
            &ws_id,
            Principal::local_owner("p:craig"),
            &hello_req(&ws_id, "Craig"),
        )
        .expect("join designer");
    let agent = store
        .join_channel(
            &ws_id,
            Principal::local_owner("p:shotgun"),
            &hello_req(&ws_id, "Shotgun"),
        )
        .expect("join agent");

    // 1. Designer drags `@frame(x: 40->320, y: 40->180)` AND reorders `body` above `masthead`!
    let designer_pc = r#"target html

public token surface = #f6f2ea
public token ink = #141210
public variant dark
token variant dark {
  surface: #141210
  ink: #f3eee6
}

/**
 * Primary exhibition hero
 * @frame(x: 320, y: 180, width: 640, height: 480)
 */
public component Hero {
  prop title: string = "Atelier"
  render section root {
    style {
      display: flex
      flexDirection: column
      padding: 20px
      gap: 12px
    }
    div body {
      style {
        padding: 12px
      }
      text "Light and Shadow"
    }
    header masthead {
      style {
        padding: 16px
        color: #141210
      }
      text "Issue 04"
    }
  }
}
"#;
    let d_out = store
        .reconcile_channel_batch(
            &ws_id,
            &designer.session_id,
            "Designer drags @frame & reorders Hero",
            Some(1),
            vec![StateOp::PcReplace {
                path: "app.pc".into(),
                content: designer_pc.into(),
            }],
            None,
            None,
        )
        .expect("designer commit");
    assert!(matches!(d_out, ChannelBatchOutcome::Committed { rev: 2, .. }));

    // 2. Stale Agent (from rev 1!) resizes `@frame(width: 640->960)`, edits `masthead.color`,
    //    and adds dark theme `accent` override!
    let agent_pc = APP_PC_BASE
        .replace("width: 640", "width: 960")
        .replace("color: #141210", "color: #b83724")
        .replace("  ink: #f3eee6", "  ink: #f3eee6\n  accent: #e05a47");

    let a_out = store
        .reconcile_channel_batch(
            &ws_id,
            &agent.session_id,
            "Agent resizes frame & adds dark accent",
            Some(1), // STALE rev 1!
            vec![StateOp::PcReplace {
                path: "app.pc".into(),
                content: agent_pc,
            }],
            None,
            None,
        )
        .expect("agent commit");
    assert!(
        matches!(a_out, ChannelBatchOutcome::Committed { .. }),
        "stale channel PcReplace must 3-way merge cleanly, got {a_out:?}"
    );

    let live_src = store.read_pc_file(&ws_id, "app.pc").unwrap().unwrap();
    assert!(live_src.contains("x: 320"), "{live_src}");
    assert!(live_src.contains("y: 180"), "{live_src}");
    assert!(live_src.contains("width: 960"), "{live_src}");
    assert!(live_src.contains("color: #b83724"), "{live_src}");
    assert!(live_src.contains("accent: #e05a47"), "{live_src}");
    let p_body = live_src.find("div body").expect("body missing");
    let p_mast = live_src.find("header masthead").expect("masthead missing");
    assert!(p_body < p_mast, "Designer reorder must survive:\n{live_src}");
}

#[test]
fn live_06_undo_of_pc_replace_merges_algebraically_over_concurrent_peer_edit() {
    let (store, ws_id, _tmp) = make_live_store();
    let designer = store
        .join_channel(
            &ws_id,
            Principal::local_owner("p:craig"),
            &hello_req(&ws_id, "Craig"),
        )
        .expect("join designer");
    let peer = store
        .join_channel(
            &ws_id,
            Principal::local_owner("p:peer"),
            &hello_req(&ws_id, "Peer"),
        )
        .expect("join peer");

    // 1. Designer changes `masthead.padding: 16px -> 28px` via PcReplace in txGroup "g-pad"
    let step1 = store
        .reconcile_channel_batch(
            &ws_id,
            &designer.session_id,
            "Designer pads masthead",
            Some(1),
            vec![StateOp::PcReplace {
                path: "app.pc".into(),
                content: APP_PC_BASE.replace("padding: 16px", "padding: 28px"),
            }],
            Some("g-pad".into()),
            None,
        )
        .unwrap();
    assert!(matches!(step1, ChannelBatchOutcome::Committed { rev: 2, .. }));

    // 2. Peer changes disjoint `masthead.color: #141210 -> #b83724` via PcReplace at rev 2
    let rev2_src = store.read_pc_file(&ws_id, "app.pc").unwrap().unwrap();
    let step2 = store
        .reconcile_channel_batch(
            &ws_id,
            &peer.session_id,
            "Peer colors masthead",
            Some(2),
            vec![StateOp::PcReplace {
                path: "app.pc".into(),
                content: rev2_src.replace("color: #141210", "color: #b83724"),
            }],
            Some("g-col".into()),
            None,
        )
        .unwrap();
    assert!(matches!(step2, ChannelBatchOutcome::Committed { rev: 3, .. }));

    // 3. Designer hits Undo on "g-pad" AFTER Peer's disjoint edit landed!
    let undo_out = store
        .undo_channel_session(&ws_id, &designer.session_id)
        .expect("algebraic undo over peer edit");
    assert!(
        matches!(undo_out, Some(ChannelBatchOutcome::Committed { .. })),
        "disjoint undo of PcReplace must merge algebraically, got {undo_out:?}"
    );
    let after = store.read_pc_file(&ws_id, "app.pc").unwrap().unwrap();
    assert!(after.contains("padding: 16px"), "Designer padding should revert to 16px:\n{after}");
    assert!(after.contains("color: #b83724"), "Peer color MUST survive Designer's undo:\n{after}");
}
