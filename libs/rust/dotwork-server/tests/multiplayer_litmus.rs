//! Golden Litmus Test Suite (`L1–L9`) for the Dotwork Multiplayer Studio & Headless Designer
//! Blueprint (`docs/multiplayer-studio-blueprint.md` §10).
//!
//! Proves end-to-end against real `SessionStore` + live `axum` HTTP/WebSocket servers:
//! - L1: Disjoint files concurrently + `viewer` docs-only Renderer topic isolation
//! - L2: Same file, disjoint properties concurrently (`FieldPath` commutative merge + implicit presence)
//! - L3: Same node & property collision (`Rejected` binary outcome, breadth cap, owner `lease.steal`)
//! - L4: Concurrent stage comment pin claim race + server-minted `Step`/`Revision` + live pin activity
//! - L5: Independent per-Session undo & redo preserving peer edits
//! - L6: Transient WS drop (15s grace `Suspended` → `resumeToken` resume) vs. eviction lease release
//! - L7: External VS Code edit (`p:filesystem` AST diff lowering + duplicate-ID `idRemap`) + `git checkout` `epoch` bump
//! - L8: Multi-file `txGroupId` group undo with partial conflict (all-or-nothing rejection + clean revert)
//! - L9: Two delegated participants + human loop breaker + forged `revision` 403 + cross-origin WS 403 + raster-only avatar re-encode

use std::collections::BTreeMap;
use std::io::Cursor as IoCursor;
use std::sync::Arc;
use std::time::Duration;

use dotwork_server::room::{RoomEntryKind, ThreadAnchor, ThreadStatus};
use dotwork_server::{
    standalone_session_router, AutoVisionProvider, ChannelBatchOutcome, ChannelPolicy,
    ChannelSecurityConfig, ConflictReason, CursorState, FeedTopic, FieldPath, HelloProfile,
    HelloRequest, LlmDesignerProvider, OpenSessionInput, Principal, SessionStore, StateOp,
    VolatilePresenceFrame, CHANNEL_PROTOCOL_VERSION,
};
use futures_util::{SinkExt, StreamExt};
use paperclip::{Expr, MutationOp};
use serde_json::{json, Value};
use tokio::net::TcpListener;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::tungstenite::http::HeaderValue;
use tokio_tungstenite::tungstenite::Message as WsMsg;

const TOKENS_PC: &str = r#"target html

public token space04 = 12px
public token accent = #38bdf8
"#;

const HEADER_PC: &str = r#"target html

import "./tokens.pc" as theme

public component HeaderCard {
  render div root {
    style {
      padding: theme.space04
      background: #111827
    }
    span title {
      text "Dotwork"
    }
  }
}
"#;

const FOOTER_PC: &str = r#"target html

public component FooterBar {
  render div footerRoot {
    style {
      gap: 8px
      padding: 10px
    }
    span copy {
      text "Footer"
    }
  }
}
"#;

fn make_multi_file_store() -> (Arc<SessionStore>, String, tempfile::TempDir) {
    let tmp = tempfile::tempdir().expect("tempdir");
    let pc_dir = tmp.path().join("pc");
    std::fs::create_dir_all(&pc_dir).expect("mkdir pc");
    std::fs::write(pc_dir.join("tokens.pc"), TOKENS_PC).expect("write tokens.pc");
    std::fs::write(pc_dir.join("header.pc"), HEADER_PC).expect("write header.pc");
    std::fs::write(pc_dir.join("footer.pc"), FOOTER_PC).expect("write footer.pc");
    std::fs::write(
        tmp.path().join("project.json"),
        json!({
            "format": "dotwork.project",
            "version": 1,
            "id": "litmus-ws",
            "title": "Litmus Workspace",
            "engine": "html",
            "designs": [],
            "pcEntries": [
                { "id": "header", "path": "header.pc", "target": "html", "label": "Header", "active": true },
                { "id": "footer", "path": "footer.pc", "target": "html", "label": "Footer", "active": false },
                { "id": "tokens", "path": "tokens.pc", "target": "html", "label": "Tokens", "active": false }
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

async fn spawn_test_server(store: Arc<SessionStore>) -> String {
    let app = standalone_session_router(store);
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let addr = listener.local_addr().expect("local_addr");
    tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });
    format!("127.0.0.1:{}", addr.port())
}

fn hello_req(ws_id: &str, name: &str, topics: Vec<FeedTopic>, resume_token: Option<String>) -> HelloRequest {
    HelloRequest {
        protocol_version: CHANNEL_PROTOCOL_VERSION,
        workspace_id: ws_id.to_string(),
        resume_token,
        profile: HelloProfile {
            name: name.to_string(),
            avatar_hash: None,
            capabilities: vec!["ui".to_string()],
            features: Default::default(),
            ..Default::default()
        },
        topics,
        cursors: BTreeMap::new(),
        stateless: false,
    }
}

#[tokio::test]
async fn l1_disjoint_files_concurrently_and_docs_only_renderer_isolation() {
    let (store, ws_id, _tmp) = make_multi_file_store();
    let host = spawn_test_server(store.clone()).await;

    // Connect a read-only Live Renderer subscribed ONLY to `["docs"]` using a server-minted grant.
    let render_grant = store
        .issue_channel_grant(
            &ws_id,
            Principal {
                id: "p:renderer".into(),
                policy: ChannelPolicy::Viewer,
                on_behalf_of: None,
                badge: dotwork_server::PrincipalBadge::Guest,
            },
            None,
        )
        .unwrap();
    let render_url = format!(
        "ws://{host}/api/dotwork/workspaces/{ws_id}/channel?grant={}",
        render_grant.token
    );
    let (mut render_ws, _) = tokio_tungstenite::connect_async(&render_url)
        .await
        .expect("connect renderer");
    render_ws
        .send(WsMsg::Text(
            json!({
                "type": "hello",
                "protocolVersion": 1,
                "profile": { "name": "Metal Preview", "capabilities": ["render-capture"] },
                "topics": ["docs"]
            })
            .to_string()
            .into(),
        ))
        .await
        .expect("send hello");
    let welcome_raw = render_ws.next().await.expect("welcome").expect("ok").into_text().unwrap();
    let welcome: Value = serde_json::from_str(&welcome_raw).unwrap();
    assert_eq!(welcome["type"], "welcome");

    // Two editors join at the same `base_rev`.
    let w_a = store
        .join_channel(
            &ws_id,
            Principal::local_owner("p:craig"),
            &hello_req(&ws_id, "Craig", vec![FeedTopic::Docs, FeedTopic::Threads, FeedTopic::Presence], None),
        )
        .unwrap();
    let w_b = store
        .join_channel(
            &ws_id,
            Principal::delegated("p:claude", "p:craig", ChannelPolicy::Editor),
            &hello_req(&ws_id, "Claude", vec![FeedTopic::Docs, FeedTopic::Threads, FeedTopic::Presence], None),
        )
        .unwrap();
    let base_rev = w_a.workspace.rev;

    // Session A edits `header.pc`; Session B edits `footer.pc` against the EXACT SAME `base_rev`.
    let out_a = store
        .reconcile_channel_batch(
            &ws_id,
            &w_a.session_id,
            "Header bg",
            Some(base_rev),
            vec![StateOp::Pc {
                path: "header.pc".into(),
                op: MutationOp::SetElementStyleDecl {
                    element_id: "root".into(),
                    variant_combo: vec![],
                    property: "background".into(),
                    value: Expr::HexColor("#1e293b".into()),
                },
            }],
            None,
            None,
        )
        .unwrap();
    let out_b = store
        .reconcile_channel_batch(
            &ws_id,
            &w_b.session_id,
            "Footer gap",
            Some(base_rev),
            vec![StateOp::Pc {
                path: "footer.pc".into(),
                op: MutationOp::SetElementStyleDecl {
                    element_id: "footerRoot".into(),
                    variant_combo: vec![],
                    property: "gap".into(),
                    value: Expr::Measurement { value: 16.0, unit: "px".into() },
                },
            }],
            None,
            None,
        )
        .unwrap();

    assert!(matches!(out_a, ChannelBatchOutcome::Committed { .. }));
    assert!(matches!(
        out_b,
        ChannelBatchOutcome::Committed { merged_over_revs: 1, .. }
    ));

    // Also post a chat message + volatile presence — Renderer MUST ONLY receive `docs` frames!
    let _ = store
        .post_channel_entry(
            &ws_id,
            &w_a.session_id,
            "main",
            RoomEntryKind::Message,
            "Chat noise".into(),
            Some("c-1".into()),
            None,
            false,
            vec![],
            vec![],
            vec![],
        )
        .unwrap();

    let mut received_docs = 0usize;
    for _ in 0..4 {
        match tokio::time::timeout(Duration::from_millis(250), render_ws.next()).await {
            Ok(Some(Ok(WsMsg::Text(t)))) => {
                let v: Value = serde_json::from_str(&t).unwrap();
                assert_eq!(
                    v["topic"], "docs",
                    "docs-only renderer must never receive non-docs noise: {v}"
                );
                received_docs += 1;
            }
            _ => break,
        }
    }
    assert!(received_docs >= 2, "renderer must receive both disjoint file commits");
}

#[test]
fn l2_same_file_disjoint_properties_commute_and_derive_implicit_presence() {
    let (store, ws_id, _tmp) = make_multi_file_store();
    let w_a = store
        .join_channel(
            &ws_id,
            Principal::local_owner("p:craig"),
            &hello_req(&ws_id, "Craig", vec![FeedTopic::Docs, FeedTopic::Presence], None),
        )
        .unwrap();
    let w_b = store
        .join_channel(
            &ws_id,
            Principal::delegated("p:codex", "p:craig", ChannelPolicy::Editor),
            &hello_req(&ws_id, "Codex", vec![FeedTopic::Docs, FeedTopic::Presence], None),
        )
        .unwrap();
    let base_rev = w_a.workspace.rev;

    // A edits `root.padding`; B edits `root.background` in the SAME `header.pc` at the SAME `base_rev`.
    let out_a = store
        .reconcile_channel_batch(
            &ws_id,
            &w_a.session_id,
            "Update padding",
            Some(base_rev),
            vec![StateOp::Pc {
                path: "header.pc".into(),
                op: MutationOp::SetElementStyleDecl {
                    element_id: "root".into(),
                    variant_combo: vec![],
                    property: "padding".into(),
                    value: Expr::Measurement { value: 24.0, unit: "px".into() },
                },
            }],
            None,
            None,
        )
        .unwrap();
    let out_b = store
        .reconcile_channel_batch(
            &ws_id,
            &w_b.session_id,
            "Update background",
            Some(base_rev),
            vec![StateOp::Pc {
                path: "header.pc".into(),
                op: MutationOp::SetElementStyleDecl {
                    element_id: "root".into(),
                    variant_combo: vec![],
                    property: "background".into(),
                    value: Expr::HexColor("#0f172a".into()),
                },
            }],
            None,
            None,
        )
        .unwrap();

    assert!(matches!(out_a, ChannelBatchOutcome::Committed { .. }));
    assert!(matches!(
        out_b,
        ChannelBatchOutcome::Committed { merged_over_revs: 1, .. }
    ));

    // Verify both edits survive in `header.pc`.
    let src = store.read_pc_file(&ws_id, "header.pc").unwrap().unwrap();
    assert!(src.contains("24px"), "padding edit preserved: {src}");
    assert!(src.contains("#0f172a"), "background edit preserved: {src}");

    // Verify implicit presence derived server-side for Codex without explicit presence calls!
    let roster = store.list_channel_roster(&ws_id).unwrap();
    let codex = roster.iter().find(|s| s.session_id == w_b.session_id).unwrap();
    let pres = codex.presence.as_ref().expect("implicit presence populated");
    assert_eq!(pres.active_document.as_deref(), Some("header.pc"));
    assert!(pres.selection.contains(&"root".to_string()));
}

#[test]
fn l3_same_property_collision_breadth_cap_and_owner_lease_steal() {
    let (store, ws_id, _tmp) = make_multi_file_store();
    let owner = store
        .join_channel(
            &ws_id,
            Principal::local_owner("p:craig"),
            &hello_req(&ws_id, "Craig", vec![FeedTopic::Docs], None),
        )
        .unwrap();
    let peer = store
        .join_channel(
            &ws_id,
            Principal::delegated("p:bot", "p:craig", ChannelPolicy::Editor),
            &hello_req(&ws_id, "Bot", vec![FeedTopic::Docs], None),
        )
        .unwrap();

    // Lease breadth cap blocks root `/` lease.
    assert!(store
        .acquire_channel_lease(&ws_id, &peer.session_id, FieldPath::parse("/"), 5_000)
        .is_err());

    // Peer holds a narrow lease on `pc/header.pc/el/root/style/_base/padding`.
    let pad_path = FieldPath::parse("pc/header.pc/el/root/style/_base/padding");
    let _lease = store
        .acquire_channel_lease(&ws_id, &peer.session_id, pad_path.clone(), 15_000)
        .expect("acquire narrow lease");

    // Owner attempting to edit leased property gets binary `Rejected` (never silent clobber or Deferred).
    let rej = store
        .reconcile_channel_batch(
            &ws_id,
            &owner.session_id,
            "Edit leased padding",
            None,
            vec![StateOp::Pc {
                path: "header.pc".into(),
                op: MutationOp::SetElementStyleDecl {
                    element_id: "root".into(),
                    variant_combo: vec![],
                    property: "padding".into(),
                    value: Expr::Measurement { value: 32.0, unit: "px".into() },
                },
            }],
            None,
            None,
        )
        .unwrap();
    match rej {
        ChannelBatchOutcome::Rejected { conflicts, .. } => {
            assert_eq!(conflicts.len(), 1);
            assert!(matches!(conflicts[0].detail, ConflictReason::HeldByLease { .. }));
        }
        other => panic!("expected Rejected, got {other:?}"),
    }

    // Editor cannot steal leases, but Owner can break stuck leases via `steal_channel_lease`.
    assert!(store
        .steal_channel_lease(&ws_id, &peer.session_id, &pad_path)
        .is_err());
    let stolen = store
        .steal_channel_lease(&ws_id, &owner.session_id, &pad_path)
        .expect("owner steal");
    assert_eq!(stolen.len(), 1);

    // Owner edit now commits cleanly!
    let ok = store
        .reconcile_channel_batch(
            &ws_id,
            &owner.session_id,
            "Edit after steal",
            None,
            vec![StateOp::Pc {
                path: "header.pc".into(),
                op: MutationOp::SetElementStyleDecl {
                    element_id: "root".into(),
                    variant_combo: vec![],
                    property: "padding".into(),
                    value: Expr::Measurement { value: 32.0, unit: "px".into() },
                },
            }],
            None,
            None,
        )
        .unwrap();
    assert!(matches!(ok, ChannelBatchOutcome::Committed { .. }));
}

#[test]
fn l4_concurrent_pin_claim_race_and_server_minted_step_revision() {
    let (store, ws_id, _tmp) = make_multi_file_store();
    let s1 = store
        .join_channel(
            &ws_id,
            Principal::delegated("p:bot1", "p:craig", ChannelPolicy::Editor),
            &hello_req(&ws_id, "Bot1", vec![FeedTopic::Docs, FeedTopic::Threads], None),
        )
        .unwrap();
    let s2 = store
        .join_channel(
            &ws_id,
            Principal::delegated("p:bot2", "p:craig", ChannelPolicy::Editor),
            &hello_req(&ws_id, "Bot2", vec![FeedTopic::Docs, FeedTopic::Threads], None),
        )
        .unwrap();

    // Create an anchored stage comment pin.
    let (thread, _) = store
        .create_room_thread(
            &ws_id,
            Some("pin-1".into()),
            Some(ThreadAnchor::Html {
                file: "header.pc".into(),
                source_file: None,
                component: "HeaderCard".into(),
                source_id_hint: Some("root".into()),
                instance_path: None,
                element_label: None,
                local_uv: [0.5, 0.5],
                world_fallback: [100.0, 100.0],
                orphaned: false,
            }),
            dotwork_server::Actor::from_origin("human:craig"),
            Some("Make padding tighter".into()),
            Some("m-1".into()),
        )
        .unwrap();
    assert_eq!(thread.id, "pin-1");

    // Both sessions race to claim `pin-1`: exactly one wins!
    let claim1 = store
        .claim_channel_thread(&ws_id, &s1.session_id, "pin-1", 30_000)
        .expect("s1 wins claim");
    assert!(claim1.lease_token > 0);
    assert!(store
        .claim_channel_thread(&ws_id, &s2.session_id, "pin-1", 30_000)
        .is_err());

    // Winner mutates `header.pc` with explicit `threadId: "pin-1"` and `txGroupId: "grp-1"`.
    let out = store
        .reconcile_channel_batch(
            &ws_id,
            &s1.session_id,
            "Tighten HeaderCard padding",
            None,
            vec![StateOp::Pc {
                path: "header.pc".into(),
                op: MutationOp::SetElementStyleDecl {
                    element_id: "root".into(),
                    variant_combo: vec![],
                    property: "padding".into(),
                    value: Expr::Measurement { value: 6.0, unit: "px".into() },
                },
            }],
            Some("grp-1".into()),
            Some("pin-1".into()),
        )
        .unwrap();
    assert!(matches!(out, ChannelBatchOutcome::Committed { .. }));

    // Thread projection now carries `active_claim`, `active_participants`, and server-minted Step + Revision!
    let threads = store.list_room_threads(&ws_id, Some(ThreadStatus::Open)).unwrap();
    let pin = threads.iter().find(|t| t.id == "pin-1").unwrap();
    assert_eq!(pin.active_claim.as_ref().unwrap().session_id.as_deref(), Some(s1.session_id.as_str()));
    assert_eq!(pin.active_participants.len(), 1);
    assert_eq!(pin.active_participants[0].session_id, s1.session_id);
    assert!(pin.entry_count >= 3); // user comment + Step + Revision

    let msgs = store.list_room_messages(&ws_id, Some("pin-1")).unwrap();
    assert!(msgs.iter().any(|m| m.kind == RoomEntryKind::Step));
    assert!(msgs
        .iter()
        .any(|m| m.kind == RoomEntryKind::Revision && m.tx_group_id.as_deref() == Some("grp-1")));
}

#[test]
fn l5_independent_per_session_undo_and_redo() {
    let (store, ws_id, _tmp) = make_multi_file_store();
    let sa = store
        .join_channel(
            &ws_id,
            Principal::local_owner("p:craig"),
            &hello_req(&ws_id, "Craig", vec![FeedTopic::Docs], None),
        )
        .unwrap();
    let sb = store
        .join_channel(
            &ws_id,
            Principal::local_owner("p:alice"),
            &hello_req(&ws_id, "Alice", vec![FeedTopic::Docs], None),
        )
        .unwrap();

    // A edits `header.pc` background; B edits `footer.pc` gap.
    assert!(matches!(
        store
            .reconcile_channel_batch(
                &ws_id,
                &sa.session_id,
                "A bg",
                None,
                vec![StateOp::Pc {
                    path: "header.pc".into(),
                    op: MutationOp::SetElementStyleDecl {
                        element_id: "root".into(),
                        variant_combo: vec![],
                        property: "background".into(),
                        value: Expr::HexColor("#ef4444".into()),
                    },
                }],
                None,
                None,
            )
            .unwrap(),
        ChannelBatchOutcome::Committed { .. }
    ));
    assert!(matches!(
        store
            .reconcile_channel_batch(
                &ws_id,
                &sb.session_id,
                "B gap",
                None,
                vec![StateOp::Pc {
                    path: "footer.pc".into(),
                    op: MutationOp::SetElementStyleDecl {
                        element_id: "footerRoot".into(),
                        variant_combo: vec![],
                        property: "gap".into(),
                        value: Expr::Measurement { value: 28.0, unit: "px".into() },
                    },
                }],
                None,
                None,
            )
            .unwrap(),
        ChannelBatchOutcome::Committed { .. }
    ));

    // A undoes ONLY A's edit; B's `footer.pc` gap stays untouched!
    let undo_out = store
        .undo_channel_session(&ws_id, &sa.session_id)
        .unwrap()
        .expect("undo applied");
    assert!(matches!(undo_out, ChannelBatchOutcome::Committed { .. }));
    let header_after = store.read_pc_file(&ws_id, "header.pc").unwrap().unwrap();
    let footer_after = store.read_pc_file(&ws_id, "footer.pc").unwrap().unwrap();
    assert!(header_after.contains("#111827"), "A's header edit reverted");
    assert!(footer_after.contains("28px"), "B's footer edit preserved");

    // A redoes cleanly.
    let redo_out = store
        .redo_channel_session(&ws_id, &sa.session_id)
        .unwrap()
        .expect("redo applied");
    assert!(matches!(redo_out, ChannelBatchOutcome::Committed { .. }));
    let header_redone = store.read_pc_file(&ws_id, "header.pc").unwrap().unwrap();
    assert!(header_redone.contains("#ef4444"), "A's header edit redone");
}

#[tokio::test]
async fn l6_transient_ws_drop_resumes_within_grace_and_evicts_after_grace() {
    let (store, ws_id, _tmp) = make_multi_file_store();
    let host = spawn_test_server(store.clone()).await;

    // Session B joins over real WS with a 400ms grace window using a server-minted Editor grant.
    let bob_grant = store
        .issue_channel_grant(
            &ws_id,
            Principal {
                id: "p:bob".into(),
                policy: ChannelPolicy::Editor,
                on_behalf_of: None,
                badge: dotwork_server::PrincipalBadge::Local,
            },
            None,
        )
        .unwrap();
    let ws_url = format!(
        "ws://{host}/api/dotwork/workspaces/{ws_id}/channel?grant={}&grace_ms=400",
        bob_grant.token
    );
    let (mut ws_b, _) = tokio_tungstenite::connect_async(&ws_url).await.unwrap();
    ws_b.send(WsMsg::Text(
        json!({ "type": "hello", "protocolVersion": 1, "profile": { "name": "Bob" } })
            .to_string()
            .into(),
    ))
    .await
    .unwrap();
    let w_txt = ws_b.next().await.unwrap().unwrap().into_text().unwrap();
    let w_val: Value = serde_json::from_str(&w_txt).unwrap();
    let sess_b = w_val["welcome"]["sessionId"].as_str().unwrap().to_string();
    let rtok_b = w_val["welcome"]["resumeToken"].as_str().unwrap().to_string();

    // Acquire lease via WS command.
    ws_b.send(WsMsg::Text(
        json!({
            "type": "command",
            "id": 1,
            "command": "lease.acquire",
            "params": { "path": "pc/header.pc/el/root/style/_base/padding", "ttlMs": 15000 }
        })
        .to_string()
        .into(),
    ))
    .await
    .unwrap();
    let reply_txt = ws_b.next().await.unwrap().unwrap().into_text().unwrap();
    let reply_val: Value = serde_json::from_str(&reply_txt).unwrap();
    assert_eq!(reply_val["ok"], true);

    // Abruptly drop socket B (no `bye`), then reconnect within grace using `resumeToken`.
    drop(ws_b);
    tokio::time::sleep(Duration::from_millis(60)).await;

    let (mut ws_b2, _) = tokio_tungstenite::connect_async(&ws_url).await.unwrap();
    ws_b2
        .send(WsMsg::Text(
            json!({
                "type": "hello",
                "protocolVersion": 1,
                "resumeToken": rtok_b,
                "profile": { "name": "Bob" }
            })
            .to_string()
            .into(),
        ))
        .await
        .unwrap();
    let w2_txt = ws_b2.next().await.unwrap().unwrap().into_text().unwrap();
    let w2_val: Value = serde_json::from_str(&w2_txt).unwrap();
    assert_eq!(w2_val["welcome"]["resumed"], true);
    assert_eq!(w2_val["welcome"]["sessionId"], sess_b);

    // Now drop socket B2 and wait past grace (400ms) -> evicted + lease auto-released!
    drop(ws_b2);
    tokio::time::sleep(Duration::from_millis(550)).await;

    let roster = store.list_channel_roster(&ws_id).unwrap();
    assert!(roster.is_empty(), "Bob should be evicted after grace expiry");

    // Session A can now acquire the same lease immediately!
    let sa = store
        .join_channel(
            &ws_id,
            Principal::local_owner("p:alice"),
            &hello_req(&ws_id, "Alice", vec![FeedTopic::Docs], None),
        )
        .unwrap();
    assert!(store
        .acquire_channel_lease(
            &ws_id,
            &sa.session_id,
            FieldPath::parse("pc/header.pc/el/root/style/_base/padding"),
            5_000,
        )
        .is_ok());
}

#[test]
fn l7_external_disk_edit_ast_lowering_duplicate_id_remap_and_branch_switch_epoch_bump() {
    let (store, ws_id, _tmp) = make_multi_file_store();
    let sa = store
        .join_channel(
            &ws_id,
            Principal::local_owner("p:craig"),
            &hello_req(&ws_id, "Craig", vec![FeedTopic::Docs, FeedTopic::Threads], None),
        )
        .unwrap();

    // Anchor a pin to `title` in `header.pc` and acquire a lease on `header.pc`.
    let _ = store
        .create_room_thread(
            &ws_id,
            Some("pin-title".into()),
            Some(ThreadAnchor::Html {
                file: "header.pc".into(),
                source_file: None,
                component: "HeaderCard".into(),
                source_id_hint: Some("title".into()),
                instance_path: None,
                element_label: None,
                local_uv: [0.5, 0.5],
                world_fallback: [50.0, 50.0],
                orphaned: false,
            }),
            dotwork_server::Actor::from_origin("human:craig"),
            Some("Watch title".into()),
            None,
        )
        .unwrap();
    let lease_pad = store
        .acquire_channel_lease(
            &ws_id,
            &sa.session_id,
            FieldPath::parse("pc/header.pc/el/root/style/_base/padding"),
            60_000,
        )
        .unwrap();

    // 1. Small VS Code edit (changes background only, disjoint from `padding` lease!) ->
    //    AST diff lowered cleanly, NO epoch bump, commutes with Craig's padding lease!
    let edited_header = HEADER_PC.replace("#111827", "#222222");
    let d1 = store
        .ingest_disk_pc_change(&ws_id, "header.pc", &edited_header, false)
        .expect("disk fine edit");
    assert!(!d1.epoch_bumped);
    assert_eq!(d1.epoch, 1);
    assert!(d1.lowered_op_count >= 1);

    // 2. Copy-paste duplicate element name `title` (drops `style { padding }`) -> blocked while
    //    Craig holds the `padding` lease (`M33 P1-01`), then emits deterministic `idRemap` once released!
    let dup_header = r#"target html

public component HeaderCard {
  render div root {
    span title {
      text "One"
    }
    span title {
      text "Two"
    }
  }
}
"#;
    assert!(
        store
            .ingest_disk_pc_change(&ws_id, "header.pc", dup_header, false)
            .is_err(),
        "whole-file rewrite dropping leased `padding` must be blocked while lease is active"
    );
    store.release_lease(&ws_id, &lease_pad.id).unwrap();
    let d2 = store
        .ingest_disk_pc_change(&ws_id, "header.pc", dup_header, false)
        .expect("disk dup edit");
    assert!(!d2.id_remap.is_empty(), "duplicate element name must emit idRemap");

    // 3. Gross branch switch (`git checkout`, `force_epoch_bump = true`) replacing `HeaderCard`
    //    with `AltBanner` (no `title` node) -> bumps `epoch`, revokes active leases, and orphans pin!
    let _lease_for_branch = store
        .acquire_channel_lease(
            &ws_id,
            &sa.session_id,
            FieldPath::parse("pc/header.pc/el/root/style/_base/padding"),
            60_000,
        )
        .unwrap();
    let branch_header = r#"target html

public component AltBanner {
  render div bannerRoot {
    span subtitle {
      text "Other branch"
    }
  }
}
"#;
    let d3 = store
        .ingest_disk_pc_change(&ws_id, "header.pc", branch_header, true)
        .expect("branch switch");
    assert!(d3.epoch_bumped);
    assert!(d3.epoch > d2.epoch);
    let threads = store.list_room_threads(&ws_id, None).unwrap();
    let pin = threads.iter().find(|t| t.id == "pin-title").unwrap();
    match pin.anchor.as_ref().unwrap() {
        ThreadAnchor::Html { orphaned, .. } => {
            assert!(*orphaned, "pin anchor on deleted node must become orphaned");
        }
        other => panic!("expected Html anchor, got {other:?}"),
    }
}

#[test]
fn l8_multifile_tx_group_undo_rejects_all_or_nothing_on_partial_conflict() {
    let (store, ws_id, _tmp) = make_multi_file_store();
    let sa = store
        .join_channel(
            &ws_id,
            Principal::local_owner("p:craig"),
            &hello_req(&ws_id, "Craig", vec![FeedTopic::Docs], None),
        )
        .unwrap();
    let sb = store
        .join_channel(
            &ws_id,
            Principal::local_owner("p:alice"),
            &hello_req(&ws_id, "Alice", vec![FeedTopic::Docs], None),
        )
        .unwrap();

    // Session A executes a 2-file turn under `txGroupId = "turn-42"` (`tokens.pc` + `header.pc`).
    let c1 = store
        .reconcile_channel_batch(
            &ws_id,
            &sa.session_id,
            "Turn step 1: token",
            None,
            vec![StateOp::Pc {
                path: "tokens.pc".into(),
                op: MutationOp::SetToken {
                    name: "space04".into(),
                    value: Expr::Measurement { value: 20.0, unit: "px".into() },
                },
            }],
            Some("turn-42".into()),
            None,
        )
        .unwrap();
    assert!(matches!(c1, ChannelBatchOutcome::Committed { .. }));
    let c2 = store
        .reconcile_channel_batch(
            &ws_id,
            &sa.session_id,
            "Turn step 2: header bg",
            None,
            vec![StateOp::Pc {
                path: "header.pc".into(),
                op: MutationOp::SetElementStyleDecl {
                    element_id: "root".into(),
                    variant_combo: vec![],
                    property: "background".into(),
                    value: Expr::HexColor("#1d4ed8".into()),
                },
            }],
            Some("turn-42".into()),
            None,
        )
        .unwrap();
    assert!(matches!(c2, ChannelBatchOutcome::Committed { .. }));

    // Session B subsequently edits `header.pc` root.background (overlapping with step 2 of `turn-42`).
    assert!(matches!(
        store
            .reconcile_channel_batch(
                &ws_id,
                &sb.session_id,
                "Alice overrides header bg",
                None,
                vec![StateOp::Pc {
                    path: "header.pc".into(),
                    op: MutationOp::SetElementStyleDecl {
                        element_id: "root".into(),
                        variant_combo: vec![],
                        property: "background".into(),
                        value: Expr::HexColor("#047857".into()),
                    },
                }],
                None,
                None,
            )
            .unwrap(),
        ChannelBatchOutcome::Committed { .. }
    ));

    // Session A attempts `undo_channel_session` -> MUST fail all-or-nothing with ConcurrentWrite,
    // leaving BOTH `tokens.pc` (`20px`) AND Alice's `header.pc` (`#047857`) intact!
    let undo_rej = store
        .undo_channel_session(&ws_id, &sa.session_id)
        .unwrap()
        .expect("undo result");
    assert!(
        matches!(undo_rej, ChannelBatchOutcome::Rejected { .. }),
        "partial conflict must reject group undo all-or-nothing: {undo_rej:?}"
    );
    let tokens_after = store.read_pc_file(&ws_id, "tokens.pc").unwrap().unwrap();
    let header_after = store.read_pc_file(&ws_id, "header.pc").unwrap().unwrap();
    assert!(tokens_after.contains("20px"), "tokens.pc must NOT be partially reverted");
    assert!(header_after.contains("#047857"), "Alice's edit must NOT be clobbered");
}

#[tokio::test]
async fn l9_loop_breaker_forged_revision_cross_origin_ws_and_safe_avatars() {
    let (store, ws_id, _tmp) = make_multi_file_store();
    store.set_security_config(ChannelSecurityConfig {
        bearer_token: Some("launch-secret-99".into()),
        ..Default::default()
    });
    let host = spawn_test_server(store.clone()).await;

    // 1. Cross-origin WebSocket hijack MUST be rejected with 403 Forbidden.
    let mut evil_req = format!(
        "ws://{host}/api/dotwork/workspaces/{ws_id}/channel?token=launch-secret-99"
    )
    .into_client_request()
    .unwrap();
    evil_req
        .headers_mut()
        .insert("Origin", HeaderValue::from_static("https://evil.attacker.example"));
    let evil_res = tokio_tungstenite::connect_async(evil_req).await;
    assert!(evil_res.is_err(), "cross-origin WS must be rejected");

    // 2. Missing bearer token MUST be rejected with 401 Unauthorized.
    let no_tok_res = tokio_tungstenite::connect_async(format!(
        "ws://{host}/api/dotwork/workspaces/{ws_id}/channel"
    ))
    .await;
    assert!(no_tok_res.is_err(), "missing bearer token must be rejected");

    // 3. Forged `revision` entry from a commenter MUST be rejected!
    let commenter = store
        .join_channel(
            &ws_id,
            Principal {
                id: "p:guest".into(),
                policy: ChannelPolicy::Commenter,
                on_behalf_of: None,
                badge: dotwork_server::PrincipalBadge::Guest,
            },
            &hello_req(&ws_id, "Guest", vec![FeedTopic::Threads], None),
        )
        .unwrap();
    assert!(store
        .post_channel_entry(
            &ws_id,
            &commenter.session_id,
            "main",
            RoomEntryKind::Revision,
            "Forged undo chip".into(),
            None,
            None,
            false,
            vec![],
            vec![],
            vec![],
        )
        .is_err());

    // 4. Two delegated participants + human in one thread: loop breaker blocks 3rd consecutive bot reply!
    let human = store
        .join_channel(
            &ws_id,
            Principal::local_owner("p:craig"),
            &hello_req(&ws_id, "Craig", vec![FeedTopic::Threads], None),
        )
        .unwrap();
    let bot1 = store
        .join_channel(
            &ws_id,
            Principal::delegated("p:bot1", "p:craig", ChannelPolicy::Editor),
            &hello_req(&ws_id, "Bot1", vec![FeedTopic::Threads], None),
        )
        .unwrap();
    let bot2 = store
        .join_channel(
            &ws_id,
            Principal::delegated("p:bot2", "p:craig", ChannelPolicy::Editor),
            &hello_req(&ws_id, "Bot2", vec![FeedTopic::Threads], None),
        )
        .unwrap();

    store
        .post_channel_entry(
            &ws_id,
            &human.session_id,
            "main",
            RoomEntryKind::Message,
            "Thoughts?".into(),
            None,
            None,
            false,
            vec![],
            vec![],
            vec![],
        )
        .unwrap();
    store
        .post_channel_entry(
            &ws_id,
            &bot1.session_id,
            "main",
            RoomEntryKind::Message,
            "Reply 1".into(),
            None,
            None,
            false,
            vec!["Bot2".into()],
            vec![],
            vec![],
        )
        .unwrap();
    store
        .post_channel_entry(
            &ws_id,
            &bot2.session_id,
            "main",
            RoomEntryKind::Message,
            "Reply 2".into(),
            None,
            None,
            false,
            vec!["Bot1".into()],
            vec![],
            vec![],
        )
        .unwrap();
    // 3rd consecutive delegated reply without human input -> loop breaker trips!
    assert!(store
        .post_channel_entry(
            &ws_id,
            &bot1.session_id,
            "main",
            RoomEntryKind::Message,
            "Reply 3 ping-pong".into(),
            None,
            None,
            false,
            vec![],
            vec![],
            vec![],
        )
        .is_err());

    // Human speaks -> resets loop breaker so Bot1 may reply again.
    store
        .post_channel_entry(
            &ws_id,
            &human.session_id,
            "main",
            RoomEntryKind::Message,
            "Go ahead Bot1".into(),
            None,
            None,
            false,
            vec![],
            vec![],
            vec![],
        )
        .unwrap();
    assert!(store
        .post_channel_entry(
            &ws_id,
            &bot1.session_id,
            "main",
            RoomEntryKind::Message,
            "Done!".into(),
            None,
            None,
            false,
            vec![],
            vec![],
            vec![],
        )
        .is_ok());

    // 5. HTTP raster-only avatar endpoint enforces bearer auth, rejects SVG XSS, and re-encodes PNG <= 128px.
    let http = reqwest::Client::new();
    let unauth_resp = http
        .post(format!("http://{host}/api/dotwork/avatars"))
        .body("not-authed")
        .send()
        .await
        .unwrap();
    assert_eq!(unauth_resp.status(), 401, "avatar upload must require bearer token when configured");

    let svg_resp = http
        .post(format!("http://{host}/api/dotwork/avatars"))
        .header("Authorization", "Bearer launch-secret-99")
        .header("Content-Type", "image/png")
        .body("<svg xmlns='http://www.w3.org/2000/svg'><script>alert(1)</script></svg>")
        .send()
        .await
        .unwrap();
    assert_eq!(svg_resp.status(), 400);

    let img = image::RgbaImage::from_pixel(256, 256, image::Rgba([99, 102, 241, 255]));
    let mut png_bytes = Vec::new();
    image::DynamicImage::ImageRgba8(img)
        .write_to(&mut IoCursor::new(&mut png_bytes), image::ImageFormat::Png)
        .unwrap();
    let ok_resp = http
        .post(format!("http://{host}/api/dotwork/avatars"))
        .header("Authorization", "Bearer launch-secret-99")
        .header("Content-Type", "image/png")
        .body(png_bytes)
        .send()
        .await
        .unwrap();
    assert_eq!(ok_resp.status(), 200);
    let body: Value = ok_resp.json().await.unwrap();
    let hash = body["avatarHash"].as_str().unwrap();
    let get_resp = http
        .get(format!("http://{host}/api/dotwork/avatars/{hash}"))
        .send()
        .await
        .unwrap();
    assert_eq!(get_resp.status(), 200);
    assert_eq!(get_resp.headers()["content-type"], "image/png");
}

#[tokio::test]
async fn l10_two_lane_volatile_flood_never_drops_durable_commits() {
    let (store, ws_id, _tmp) = make_multi_file_store();
    let host = spawn_test_server(store.clone()).await;

    // Connect a live subscriber listening to BOTH `docs` and `presence` over WS.
    let (mut sub_ws, _) = tokio_tungstenite::connect_async(format!(
        "ws://{host}/api/dotwork/workspaces/{ws_id}/channel"
    ))
    .await
    .unwrap();
    sub_ws
        .send(WsMsg::Text(
            json!({
                "type": "hello",
                "protocolVersion": 1,
                "profile": { "name": "Observer" },
                "topics": ["docs", "presence"]
            })
            .to_string()
            .into(),
        ))
        .await
        .unwrap();
    let _welcome = sub_ws.next().await.unwrap().unwrap();

    // Join 8 distinct participants so volatile rate budgets (60/sec per principal) let us blast
    // 400 volatile cursor frames without tripping the per-principal rate limiter, overflowing
    // the 256-slot volatile broadcast ring while interleaving 5 durable commits!
    let mut cursors_sessions = Vec::new();
    for idx in 0..8 {
        let w = store
            .join_channel(
                &ws_id,
                Principal::local_owner(format!("p:cursor-{idx}")),
                &hello_req(&ws_id, &format!("User{idx}"), vec![FeedTopic::Presence], None),
            )
            .unwrap();
        cursors_sessions.push(w.session_id);
    }
    let editor = store
        .join_channel(
            &ws_id,
            Principal::local_owner("p:editor"),
            &hello_req(&ws_id, "Editor", vec![FeedTopic::Docs], None),
        )
        .unwrap();

    // Blast 400 volatile frames interspersed with 5 durable commits BEFORE subscriber drains.
    for round in 0..5usize {
        for (i, sid) in cursors_sessions.iter().enumerate() {
            for step in 0..10usize {
                let _ = store.publish_volatile_presence(
                    &ws_id,
                    sid,
                    VolatilePresenceFrame {
                        epoch: 1,
                        base_rev: 1,
                        cursor: Some(CursorState {
                            x: (round * 100 + i * 10 + step) as f64,
                            y: step as f64,
                            visible: true,
                        }),
                        ..Default::default()
                    },
                );
            }
        }
        let color = format!("#{:02x}88ff", 10 + round * 30);
        let out = store
            .reconcile_channel_batch(
                &ws_id,
                &editor.session_id,
                &format!("Durable edit {round}"),
                None,
                vec![StateOp::Pc {
                    path: "header.pc".into(),
                    op: paperclip::MutationOp::SetElementStyleDecl {
                        element_id: "root".into(),
                        variant_combo: vec![],
                        property: "background".into(),
                        value: Expr::HexColor(color),
                    },
                }],
                None,
                None,
            )
            .unwrap();
        assert!(matches!(out, ChannelBatchOutcome::Committed { .. }));
    }

    // Drain subscriber frames: ALL 5 durable `reconcile_committed` commits MUST arrive intact
    // with ZERO `resync_required` events despite volatile ring overflow!
    let mut durable_commits = 0usize;
    let mut saw_resync = false;
    let deadline = tokio::time::Instant::now() + std::time::Duration::from_millis(800);
    while tokio::time::Instant::now() < deadline && durable_commits < 5 {
        match tokio::time::timeout(std::time::Duration::from_millis(120), sub_ws.next()).await {
            Ok(Some(Ok(WsMsg::Text(txt)))) => {
                let v: Value = serde_json::from_str(&txt).unwrap();
                if v["type"] == "resync_required" {
                    saw_resync = true;
                }
                if v["type"] == "feed"
                    && v["lane"] == "durable"
                    && v["eventType"] == "reconcile_committed"
                {
                    durable_commits += 1;
                }
            }
            _ => break,
        }
    }
    assert!(!saw_resync, "volatile cursor flood must NEVER trigger durable resync_required");
    assert_eq!(durable_commits, 5, "all 5 durable commits must survive volatile flood intact");
}

#[tokio::test]
async fn l11_disconnect_reconnect_replays_missed_durable_events_and_flags_epoch_resync() {
    let (store, ws_id, _tmp) = make_multi_file_store();

    // 1. Alice connects and records her durable watermark `(epoch, durable_seq)`.
    let w_a = store
        .join_channel(
            &ws_id,
            Principal::local_owner("p:alice"),
            &hello_req(&ws_id, "Alice", vec![FeedTopic::Docs, FeedTopic::Threads], None),
        )
        .unwrap();
    let seq_before = w_a.durable_seq;
    let epoch_before = w_a.workspace.epoch;

    // 2. Alice disconnects into suspension; Bob joins and makes 1 doc edit + 1 thread reply.
    store.suspend_channel(&ws_id, &w_a.channel_id, Some(15_000)).unwrap();
    let w_b = store
        .join_channel(
            &ws_id,
            Principal::local_owner("p:bob"),
            &hello_req(&ws_id, "Bob", vec![FeedTopic::Docs, FeedTopic::Threads], None),
        )
        .unwrap();
    let commit = store
        .reconcile_channel_batch(
            &ws_id,
            &w_b.session_id,
            "Bob tint",
            None,
            vec![StateOp::Pc {
                path: "header.pc".into(),
                op: paperclip::MutationOp::SetElementStyleDecl {
                    element_id: "root".into(),
                    variant_combo: vec![],
                    property: "background".into(),
                    value: Expr::HexColor("#10b981".into()),
                },
            }],
            None,
            None,
        )
        .unwrap();
    assert!(matches!(commit, ChannelBatchOutcome::Committed { .. }));
    store
        .post_channel_entry(
            &ws_id,
            &w_b.session_id,
            "main",
            RoomEntryKind::Message,
            "Updated header while you were offline!".into(),
            Some("cmsg-offline-1".into()),
            None,
            false,
            vec![],
            vec![],
            vec![],
        )
        .unwrap();

    // 3. Alice reconnects with `resume_token` + `cursors: { durable, epoch }`.
    let mut resume_hello = hello_req(
        &ws_id,
        "Alice",
        vec![FeedTopic::Docs, FeedTopic::Threads],
        Some(w_a.resume_token.clone()),
    );
    resume_hello.cursors.insert("durable".into(), seq_before.to_string());
    resume_hello.cursors.insert("epoch".into(), epoch_before.to_string());
    let w_resumed = store
        .join_channel(&ws_id, Principal::local_owner("p:alice"), &resume_hello)
        .unwrap();
    assert!(w_resumed.resumed);
    assert!(!w_resumed.resync_required);
    assert!(
        w_resumed.missed_events.iter().any(|e| e["eventType"] == "reconcile_committed"),
        "missed doc edit must replay on reconnect"
    );
    assert!(
        w_resumed.missed_events.iter().any(|e| e["eventType"] == "room_message_appended"),
        "missed thread message must replay on reconnect"
    );

    // 4. External `git checkout` bumps epoch -> stale `baseEpoch` batch rejected with `epochMismatch`,
    //    and reconnecting with old `epoch` cursor sets `resync_required: true`.
    let rewritten = store.read_pc_file(&ws_id, "header.pc").unwrap().unwrap();
    let disk = store
        .ingest_disk_pc_change(&ws_id, "header.pc", &rewritten, true)
        .unwrap();
    assert!(disk.epoch_bumped);
    assert_eq!(disk.epoch, epoch_before + 1);

    let stale_out = store
        .reconcile_channel_batch_with_epoch(
            &ws_id,
            &w_resumed.session_id,
            "Stale cross-epoch edit",
            Some(epoch_before),
            None,
            vec![StateOp::Pc {
                path: "header.pc".into(),
                op: paperclip::MutationOp::SetElementStyleDecl {
                    element_id: "root".into(),
                    variant_combo: vec![],
                    property: "background".into(),
                    value: Expr::HexColor("#000000".into()),
                },
            }],
            None,
            None,
        )
        .unwrap();
    match stale_out {
        ChannelBatchOutcome::Rejected { epoch, conflicts, .. } => {
            assert_eq!(epoch, epoch_before + 1);
            assert!(
                conflicts.iter().any(|c| matches!(
                    c.detail,
                    dotwork_server::ConflictReason::EpochMismatch { .. }
                )),
                "stale baseEpoch must produce explicit EpochMismatch conflict"
            );
        }
        other => panic!("expected Rejected on stale baseEpoch, got {other:?}"),
    }

    let w_stale_epoch = store
        .join_channel(&ws_id, Principal::local_owner("p:alice"), &resume_hello)
        .unwrap();
    assert!(
        w_stale_epoch.resync_required,
        "reconnecting with old epoch cursor must force full snapshot resync"
    );
}

#[tokio::test]
async fn l12_security_grants_policy_matrix_and_untrusted_query_rejection() {
    let (store, ws_id, _tmp) = make_multi_file_store();
    store.set_security_config(ChannelSecurityConfig {
        bearer_token: Some("sec-token-42".into()),
        ..Default::default()
    });
    let host = spawn_test_server(store.clone()).await;
    let http = reqwest::Client::new();

    // 1. Unauthenticated roster / cancel / grants HTTP routes must return 401.
    assert_eq!(
        http.get(format!("http://{host}/api/dotwork/workspaces/{ws_id}/roster"))
            .send()
            .await
            .unwrap()
            .status(),
        401
    );
    assert_eq!(
        http.post(format!("http://{host}/api/dotwork/sessions/{ws_id}/room/threads/main/cancel"))
            .send()
            .await
            .unwrap()
            .status(),
        401
    );
    assert_eq!(
        http.post(format!("http://{host}/api/dotwork/workspaces/{ws_id}/grants"))
            .json(&json!({ "principalId": "p:spoof", "policy": "owner" }))
            .send()
            .await
            .unwrap()
            .status(),
        401
    );

    // 2. Forged `?grant=dwg_forged` on WS MUST be rejected (403 Forbidden).
    let forged_ws = tokio_tungstenite::connect_async(format!(
        "ws://{host}/api/dotwork/workspaces/{ws_id}/channel?token=sec-token-42&grant=dwg_forged"
    ))
    .await;
    assert!(forged_ws.is_err(), "forged capability grant must be rejected");

    // 3. Untrusted `?principal=p:spoof&policy=viewer` query params MUST be ignored (server binds `p:local-owner`).
    let (mut owner_ws, _) = tokio_tungstenite::connect_async(format!(
        "ws://{host}/api/dotwork/workspaces/{ws_id}/channel?token=sec-token-42&principal=p:spoof&policy=viewer"
    ))
    .await
    .unwrap();
    owner_ws
        .send(WsMsg::Text(
            json!({ "type": "hello", "protocolVersion": 1, "profile": { "name": "Local" } })
                .to_string()
                .into(),
        ))
        .await
        .unwrap();
    let ow: Value =
        serde_json::from_str(&owner_ws.next().await.unwrap().unwrap().into_text().unwrap()).unwrap();
    assert_eq!(ow["welcome"]["principal"]["id"], "p:local-owner");
    assert_eq!(ow["welcome"]["principal"]["policy"], "owner");

    // Create a thread owned by `p:local-owner`.
    owner_ws
        .send(WsMsg::Text(
            json!({
                "type": "command",
                "id": "c1",
                "command": "thread.create",
                "params": { "threadId": "pin-owner-1", "text": "Owner thread" }
            })
            .to_string()
            .into(),
        ))
        .await
        .unwrap();
    let _created = owner_ws.next().await.unwrap().unwrap();

    // 4. Mint a Viewer grant via authenticated HTTP route -> Viewer MUST be blocked from `thread.resolve`.
    let viewer_grant_resp: Value = http
        .post(format!("http://{host}/api/dotwork/workspaces/{ws_id}/grants"))
        .header("Authorization", "Bearer sec-token-42")
        .json(&json!({ "principalId": "p:viewer-1", "policy": "viewer" }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let viewer_tok = viewer_grant_resp["grant"]["token"].as_str().unwrap();
    let (mut viewer_ws, _) = tokio_tungstenite::connect_async(format!(
        "ws://{host}/api/dotwork/workspaces/{ws_id}/channel?token=sec-token-42&grant={viewer_tok}"
    ))
    .await
    .unwrap();
    viewer_ws
        .send(WsMsg::Text(
            json!({ "type": "hello", "protocolVersion": 1, "profile": { "name": "Viewer" } })
                .to_string()
                .into(),
        ))
        .await
        .unwrap();
    let _vw = viewer_ws.next().await.unwrap().unwrap();
    viewer_ws
        .send(WsMsg::Text(
            json!({
                "type": "command",
                "id": "v-res",
                "command": "thread.resolve",
                "params": { "threadId": "pin-owner-1", "resolved": true }
            })
            .to_string()
            .into(),
        ))
        .await
        .unwrap();
    let v_reply = loop {
        let txt = viewer_ws.next().await.unwrap().unwrap().into_text().unwrap();
        let val: Value = serde_json::from_str(&txt).unwrap();
        if val["type"] == "reply" && val["id"] == "v-res" {
            break val;
        }
    };
    assert_eq!(v_reply["ok"], false);
    assert_eq!(v_reply["status"], 403, "Viewer must be denied thread.resolve");

    // 5. Mint a Commenter grant -> denied resolving owner's thread, allowed resolving own thread!
    let commenter_grant_resp: Value = http
        .post(format!("http://{host}/api/dotwork/workspaces/{ws_id}/grants"))
        .header("Authorization", "Bearer sec-token-42")
        .json(&json!({ "principalId": "p:commenter-1", "policy": "commenter" }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let commenter_tok = commenter_grant_resp["grant"]["token"].as_str().unwrap();
    let (mut commenter_ws, _) = tokio_tungstenite::connect_async(format!(
        "ws://{host}/api/dotwork/workspaces/{ws_id}/channel?token=sec-token-42&grant={commenter_tok}"
    ))
    .await
    .unwrap();
    commenter_ws
        .send(WsMsg::Text(
            json!({ "type": "hello", "protocolVersion": 1, "profile": { "name": "Commenter" } })
                .to_string()
                .into(),
        ))
        .await
        .unwrap();
    let _cw = commenter_ws.next().await.unwrap().unwrap();
    commenter_ws
        .send(WsMsg::Text(
            json!({
                "type": "command",
                "id": "c-res-other",
                "command": "thread.resolve",
                "params": { "threadId": "pin-owner-1", "resolved": true }
            })
            .to_string()
            .into(),
        ))
        .await
        .unwrap();
    let c_other_reply = loop {
        let txt = commenter_ws.next().await.unwrap().unwrap().into_text().unwrap();
        let val: Value = serde_json::from_str(&txt).unwrap();
        if val["type"] == "reply" && val["id"] == "c-res-other" {
            break val;
        }
    };
    assert_eq!(c_other_reply["ok"], false);
    assert_eq!(c_other_reply["status"], 403, "Commenter must be denied resolving another participant's thread");

    commenter_ws
        .send(WsMsg::Text(
            json!({
                "type": "command",
                "id": "c-create",
                "command": "thread.create",
                "params": { "threadId": "pin-commenter-1", "text": "My comment" }
            })
            .to_string()
            .into(),
        ))
        .await
        .unwrap();
    let _cc = loop {
        let txt = commenter_ws.next().await.unwrap().unwrap().into_text().unwrap();
        let val: Value = serde_json::from_str(&txt).unwrap();
        if val["type"] == "reply" && val["id"] == "c-create" {
            break val;
        }
    };
    commenter_ws
        .send(WsMsg::Text(
            json!({
                "type": "command",
                "id": "c-res-own",
                "command": "thread.resolve",
                "params": { "threadId": "pin-commenter-1", "resolved": true }
            })
            .to_string()
            .into(),
        ))
        .await
        .unwrap();
    let c_own_reply = loop {
        let txt = commenter_ws.next().await.unwrap().unwrap().into_text().unwrap();
        let val: Value = serde_json::from_str(&txt).unwrap();
        if val["type"] == "reply" && val["id"] == "c-res-own" {
            break val;
        }
    };
    assert_eq!(c_own_reply["ok"], true, "Commenter must be allowed to resolve own thread");
}

#[tokio::test]
async fn l13_live_disk_watcher_p_filesystem_self_echo_hmr_and_room_wait_cancel() {
    let (store, ws_id, tmp) = make_multi_file_store();
    let mut rx = store.subscribe();

    // 1. Editor commits via WorkspaceChannel -> records SHA-256 frontier & emits `pc_updated` for Studio HMR.
    let w_ed = store
        .join_channel(
            &ws_id,
            Principal::local_owner("p:ed"),
            &hello_req(&ws_id, "Ed", vec![FeedTopic::Docs], None),
        )
        .unwrap();
    let out = store
        .reconcile_channel_batch(
            &ws_id,
            &w_ed.session_id,
            "Channel edit",
            None,
            vec![StateOp::Pc {
                path: "header.pc".into(),
                op: paperclip::MutationOp::SetElementStyleDecl {
                    element_id: "root".into(),
                    variant_combo: vec![],
                    property: "background".into(),
                    value: Expr::HexColor("#2563eb".into()),
                },
            }],
            None,
            None,
        )
        .unwrap();
    assert!(matches!(out, ChannelBatchOutcome::Committed { .. }));

    // Verify `pc_updated` was emitted on the live bus so Studio tabs HMR-recompile immediately!
    let mut saw_pc_updated = false;
    while let Ok(ev) = rx.try_recv() {
        if ev.session_id == ws_id && ev.event_type == "pc_updated" {
            saw_pc_updated = true;
        }
    }
    assert!(saw_pc_updated, "channel doc.mutate must emit pc_updated for Studio HMR");

    // 2. Feeding the exact same committed `.pc` bytes into `ingest_external_pc_change` MUST be suppressed as self-echo!
    let committed_header = store.read_pc_file(&ws_id, "header.pc").unwrap().unwrap();
    let echo = store
        .ingest_external_pc_change(&ws_id, "header.pc", &committed_header)
        .unwrap();
    assert!(echo.is_none(), "disk watcher self-echo after channel commit must be suppressed");

    // 3. Feeding a genuine external IDE token edit into `ingest_external_pc_change` routes through
    //    `p:filesystem` with fine-grained AST lowering (NO epoch bump!).
    let (epoch_before, _) = store.workspace_epoch_rev(&ws_id).unwrap();
    let tokens_edited = store
        .read_pc_file(&ws_id, "tokens.pc")
        .unwrap()
        .unwrap()
        .replace("12px", "28px");
    std::fs::write(tmp.path().join("pc/tokens.pc"), &tokens_edited).unwrap();
    let ext = store
        .ingest_external_pc_change(&ws_id, "tokens.pc", &tokens_edited)
        .unwrap();
    assert!(ext.is_some(), "external IDE token edit must ingest cleanly");
    let (epoch_after, _) = store.workspace_epoch_rev(&ws_id).unwrap();
    assert_eq!(
        epoch_after, epoch_before,
        "fine-grained external token edit through ingest_external_pc_change must NOT bump epoch"
    );

    // 4. `room_wait` (`wait_room_update`) wakes immediately when `cancel_channel_thread` fires!
    let post = store
        .post_channel_entry(
            &ws_id,
            &w_ed.session_id,
            "main",
            RoomEntryKind::Message,
            "Start working".into(),
            Some("cmsg-wait-base".into()),
            None,
            false,
            vec![],
            vec![],
            vec![],
        )
        .unwrap();
    let store_bg = store.clone();
    let ws_bg = ws_id.clone();
    let wait_task = tokio::spawn(async move {
        store_bg
            .wait_room_update(&ws_bg, Some(&post.id), 4_000)
            .await
            .unwrap()
    });
    tokio::time::sleep(std::time::Duration::from_millis(40)).await;
    store
        .cancel_channel_thread(&ws_id, Some(&w_ed.session_id), "main")
        .unwrap();
    let wake = tokio::time::timeout(std::time::Duration::from_millis(800), wait_task)
        .await
        .expect("room_wait must wake quickly on cancel")
        .unwrap();
    assert_eq!(wake["cancelled"], true);
    assert_eq!(wake["cancelledThreadId"], "main");

    // 5. Unified Presence Plane: `/channel`-only participant publishing a Volatile cursor/selection
    //    immediately appears in `store.observe(&ws_id).awareness` and `store.list_awareness(&ws_id)`!
    store
        .publish_volatile_presence(
            &ws_id,
            &w_ed.session_id,
            VolatilePresenceFrame {
                epoch: epoch_after,
                base_rev: 1,
                active_document: Some("header.pc".into()),
                selection: vec!["root".into()],
                cursor: Some(CursorState {
                    x: 420.0,
                    y: 180.0,
                    visible: true,
                }),
                ..Default::default()
            },
        )
        .unwrap();
    let obs = store.observe(&ws_id).unwrap();
    let ed_pres = obs
        .awareness
        .iter()
        .find(|p| p.id == w_ed.session_id)
        .expect("channel participant must project into unified observe.awareness");
    assert_eq!(
        ed_pres.focus.as_ref().and_then(|f| f.active_pc_path.as_deref()),
        Some("header.pc")
    );
    assert_eq!(
        ed_pres.focus.as_ref().and_then(|f| f.cursor),
        Some([420.0, 180.0])
    );
    assert!(
        store
            .awareness(&ws_id)
            .unwrap()
            .iter()
            .any(|p| p.id == w_ed.session_id),
        "channel participant must project into unified awareness"
    );
}

#[tokio::test]
async fn l14_ephemeral_typing_ttl_clear_on_post_cursor_chat_spotlight_and_follow() {
    let (store, ws_id, _tmp) = make_multi_file_store();
    let host = spawn_test_server(store.clone()).await;

    let grant_a = store
        .issue_channel_grant(&ws_id, Principal::local_owner("p:alice"), None)
        .unwrap();
    let grant_b = store
        .issue_channel_grant(&ws_id, Principal::local_owner("p:bob"), None)
        .unwrap();

    // Connect Alice and Bob over live Two-Lane WS.
    let (mut ws_a, _) = tokio_tungstenite::connect_async(format!(
        "ws://{host}/api/dotwork/workspaces/{ws_id}/channel?grant={}",
        grant_a.token
    ))
    .await
    .unwrap();
    ws_a.send(WsMsg::Text(
        json!({ "type": "hello", "protocolVersion": 1, "profile": { "name": "Alice" } })
            .to_string()
            .into(),
    ))
    .await
    .unwrap();
    let w_a: Value =
        serde_json::from_str(&ws_a.next().await.unwrap().unwrap().into_text().unwrap()).unwrap();
    let sess_a = w_a["welcome"]["sessionId"].as_str().unwrap().to_string();

    let (mut ws_b, _) = tokio_tungstenite::connect_async(format!(
        "ws://{host}/api/dotwork/workspaces/{ws_id}/channel?grant={}",
        grant_b.token
    ))
    .await
    .unwrap();
    ws_b.send(WsMsg::Text(
        json!({ "type": "hello", "protocolVersion": 1, "profile": { "name": "Bob" } })
            .to_string()
            .into(),
    ))
    .await
    .unwrap();
    let w_b: Value =
        serde_json::from_str(&ws_b.next().await.unwrap().unwrap().into_text().unwrap()).unwrap();
    let sess_b = w_b["welcome"]["sessionId"].as_str().unwrap().to_string();

    // 1. Alice signals typing on a custom messaging thread `"dm-alice-bob"` with a short 450ms server TTL.
    ws_a.send(WsMsg::Text(
        json!({
            "type": "command",
            "id": "t1",
            "command": "presence.typing",
            "params": { "threadId": "dm-alice-bob", "ttlMs": 450 }
        })
        .to_string()
        .into(),
    ))
    .await
    .unwrap();
    let reply_t1 = loop {
        let txt = ws_a.next().await.unwrap().unwrap().into_text().unwrap();
        let v: Value = serde_json::from_str(&txt).unwrap();
        if v["type"] == "reply" && v["id"] == "t1" {
            break v;
        }
    };
    assert_eq!(reply_t1["ok"], true);
    assert_eq!(reply_t1["result"]["frame"]["typing"]["threadId"], "dm-alice-bob");

    // 2. High-frequency cursor update preserves active typing signal!
    ws_a.send(WsMsg::Text(
        json!({
            "type": "volatile",
            "frame": { "epoch": 1, "baseRev": 1, "cursor": { "x": 100.0, "y": 200.0, "visible": true } }
        })
        .to_string()
        .into(),
    ))
    .await
    .unwrap();
    tokio::time::sleep(Duration::from_millis(60)).await;
    let roster_mid = store.list_channel_roster(&ws_id).unwrap();
    let alice_mid = roster_mid.iter().find(|s| s.session_id == sess_a).unwrap();
    assert_eq!(
        alice_mid.presence.as_ref().and_then(|p| p.typing.as_ref()).map(|t| t.thread_id.as_str()),
        Some("dm-alice-bob"),
        "cursor frames must preserve active server-TTL typing signal"
    );

    // 3. After ~560ms without refresh, the Rust backend timer automatically clears typing!
    tokio::time::sleep(Duration::from_millis(560)).await;
    let roster_after_ttl = store.list_channel_roster(&ws_id).unwrap();
    let alice_after_ttl = roster_after_ttl.iter().find(|s| s.session_id == sess_a).unwrap();
    assert!(
        alice_after_ttl.presence.as_ref().and_then(|p| p.typing.as_ref()).is_none(),
        "typing signal must auto-expire server-side without client needing to send stop"
    );

    // 4. Typing on `"main"` clears ATOMICALLY the instant Alice posts a message to `"main"`!
    ws_a.send(WsMsg::Text(
        json!({
            "type": "command",
            "id": "t2",
            "command": "presence.typing",
            "params": { "threadId": "main", "ttlMs": 5000 }
        })
        .to_string()
        .into(),
    ))
    .await
    .unwrap();
    loop {
        let txt = ws_a.next().await.unwrap().unwrap().into_text().unwrap();
        let v: Value = serde_json::from_str(&txt).unwrap();
        if v["type"] == "reply" && v["id"] == "t2" {
            break;
        }
    }
    ws_a.send(WsMsg::Text(
        json!({
            "type": "command",
            "id": "post1",
            "command": "thread.postEntry",
            "params": { "threadId": "main", "kind": "message", "text": "Here is my update!" }
        })
        .to_string()
        .into(),
    ))
    .await
    .unwrap();
    loop {
        let txt = ws_a.next().await.unwrap().unwrap().into_text().unwrap();
        let v: Value = serde_json::from_str(&txt).unwrap();
        if v["type"] == "reply" && v["id"] == "post1" {
            break;
        }
    }
    let roster_after_post = store.list_channel_roster(&ws_id).unwrap();
    let alice_after_post = roster_after_post.iter().find(|s| s.session_id == sess_a).unwrap();
    assert!(
        alice_after_post.presence.as_ref().and_then(|p| p.typing.as_ref()).is_none(),
        "posting a message to a thread must clear typing immediately"
    );

    // 5. Cursor Chat, Canvas Spotlight (both auto-expiring server-side), and Follow!
    ws_a.send(WsMsg::Text(
        json!({
            "type": "command",
            "id": "cc1",
            "command": "presence.cursorChat",
            "params": { "text": "Try 16px here?", "ttlMs": 550 }
        })
        .to_string()
        .into(),
    ))
    .await
    .unwrap();
    ws_a.send(WsMsg::Text(
        json!({
            "type": "command",
            "id": "sp1",
            "command": "presence.spotlight",
            "params": { "x": 320.0, "y": 140.0, "document": "header.pc", "label": "Check contrast", "ttlMs": 550 }
        })
        .to_string()
        .into(),
    ))
    .await
    .unwrap();
    ws_b.send(WsMsg::Text(
        json!({
            "type": "command",
            "id": "f1",
            "command": "presence.follow",
            "params": { "targetSessionId": sess_a }
        })
        .to_string()
        .into(),
    ))
    .await
    .unwrap();

    // Drain replies
    let mut got = 0;
    while got < 2 {
        let txt = ws_a.next().await.unwrap().unwrap().into_text().unwrap();
        let v: Value = serde_json::from_str(&txt).unwrap();
        if v["type"] == "reply" && (v["id"] == "cc1" || v["id"] == "sp1") {
            assert_eq!(v["ok"], true);
            got += 1;
        }
    }
    loop {
        let txt = ws_b.next().await.unwrap().unwrap().into_text().unwrap();
        let v: Value = serde_json::from_str(&txt).unwrap();
        if v["type"] == "reply" && v["id"] == "f1" {
            assert_eq!(v["ok"], true);
            break;
        }
    }

    let r_active = store.list_channel_roster(&ws_id).unwrap();
    let a_active = r_active.iter().find(|s| s.session_id == sess_a).unwrap();
    let b_active = r_active.iter().find(|s| s.session_id == sess_b).unwrap();
    assert_eq!(
        a_active.presence.as_ref().and_then(|p| p.cursor_chat.as_ref()).map(|c| c.text.as_str()),
        Some("Try 16px here?")
    );
    assert_eq!(
        a_active.presence.as_ref().and_then(|p| p.spotlight.as_ref()).and_then(|s| s.label.as_deref()),
        Some("Check contrast")
    );
    assert_eq!(
        b_active.presence.as_ref().and_then(|p| p.following_session_id.as_deref()),
        Some(sess_a.as_str())
    );

    // Wait for server-side TTL auto-expiry of both cursorChat and spotlight!
    tokio::time::sleep(Duration::from_millis(650)).await;
    let r_exp = store.list_channel_roster(&ws_id).unwrap();
    let a_exp = r_exp.iter().find(|s| s.session_id == sess_a).unwrap();
    assert!(a_exp.presence.as_ref().and_then(|p| p.cursor_chat.as_ref()).is_none());
    assert!(a_exp.presence.as_ref().and_then(|p| p.spotlight.as_ref()).is_none());
}

#[tokio::test]
async fn l15_feature_flags_blob_attachments_prompt_first_wins_gallery_reactions_read_and_hover() {
    let (store, ws_id, _tmp) = make_multi_file_store();
    store.set_security_config(ChannelSecurityConfig {
        bearer_token: Some("wave3a-secret".into()),
        ..Default::default()
    });
    let host = spawn_test_server(store.clone()).await;
    let http = reqwest::Client::new();

    // 1. Blob upload requires bearer auth, blocks SVG/HTML XSS, and round-trips PNG content-addressed!
    let fake_png: Vec<u8> = vec![0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x01, 0x02];
    let unauth_resp = http
        .post(format!("http://{host}/api/dotwork/workspaces/{ws_id}/blobs?name=sketch.png"))
        .header("Content-Type", "image/png")
        .body(fake_png.clone())
        .send()
        .await
        .unwrap();
    assert_eq!(unauth_resp.status(), 401, "blob upload must enforce bearer token");

    let svg_resp = http
        .post(format!("http://{host}/api/dotwork/workspaces/{ws_id}/blobs?name=evil.svg"))
        .header("Authorization", "Bearer wave3a-secret")
        .header("Content-Type", "image/svg+xml")
        .body("<svg xmlns='http://www.w3.org/2000/svg'><script>alert(1)</script></svg>")
        .send()
        .await
        .unwrap();
    assert_eq!(svg_resp.status(), 415, "SVG XSS upload must be rejected at Content-Type gate with 415");

    let html_resp = http
        .post(format!("http://{host}/api/dotwork/workspaces/{ws_id}/blobs?name=evil.html"))
        .header("Authorization", "Bearer wave3a-secret")
        .header("Content-Type", "text/html")
        .body("<html><script>alert(1)</script></html>")
        .send()
        .await
        .unwrap();
    assert_eq!(html_resp.status(), 415, "HTML XSS upload must be rejected at Content-Type gate with 415");

    let png_upload: Value = http
        .post(format!("http://{host}/api/dotwork/workspaces/{ws_id}/blobs?name=sketch.png"))
        .header("Authorization", "Bearer wave3a-secret")
        .header("Content-Type", "image/png")
        .body(fake_png.clone())
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(png_upload["ok"], true);
    let blob_ref = png_upload["blob"].clone();
    let sha = blob_ref["sha256"].as_str().unwrap().to_string();
    assert_eq!(blob_ref["mediaType"], "image/png");
    assert_eq!(blob_ref["name"], "sketch.png");
    assert_eq!(blob_ref["size"], fake_png.len());

    // Unauthenticated GET must return 401; cross-workspace GET must return 404!
    let unauth_get = http
        .get(format!("http://{host}/api/dotwork/workspaces/{ws_id}/blobs/{sha}"))
        .send()
        .await
        .unwrap();
    assert_eq!(unauth_get.status(), 401, "blob download must enforce bearer token");

    let cross_ws_get = http
        .get(format!(
            "http://{host}/api/dotwork/workspaces/other-workspace/blobs/{sha}?token=wave3a-secret"
        ))
        .send()
        .await
        .unwrap();
    assert_eq!(cross_ws_get.status(), 404, "blob cache must be strictly isolated per workspace");

    let fetched = http
        .get(format!(
            "http://{host}/api/dotwork/workspaces/{ws_id}/blobs/{sha}?token=wave3a-secret"
        ))
        .send()
        .await
        .unwrap();
    assert_eq!(fetched.status(), 200);
    assert_eq!(
        fetched.headers().get("x-content-type-options").and_then(|v| v.to_str().ok()),
        Some("nosniff")
    );
    assert_eq!(fetched.bytes().await.unwrap().as_ref(), fake_png.as_slice());

    // Verify blob persisted to `<dotproj>/blobs/<sha256>` and survives a cold BlobStore restart!
    let persist_dir = store.workspace_source_dir(&ws_id).expect("temp workspace dir");
    assert!(
        persist_dir.join("blobs").join(&sha).is_file(),
        "uploaded blob must persist under <dotproj>/blobs/<sha256>"
    );
    let cold_blobs = dotwork_server::BlobStore::new();
    let (cold_mt, cold_bytes) = cold_blobs
        .get_with_dir(&ws_id, &sha, Some(&persist_dir))
        .expect("cold BlobStore must recover persisted blob from disk");
    assert_eq!(cold_mt, "image/png");
    assert_eq!(cold_bytes, fake_png);

    // 2. Connect Alice (declaring ParticipantFeatures) and Bob over WS and verify Welcome.features!
    let grant_a = store
        .issue_channel_grant(&ws_id, Principal::local_owner("p:alice"), None)
        .unwrap();
    let grant_b = store
        .issue_channel_grant(&ws_id, Principal::local_owner("p:bob"), None)
        .unwrap();

    let (mut ws_a, _) = tokio_tungstenite::connect_async(format!(
        "ws://{host}/api/dotwork/workspaces/{ws_id}/channel?token=wave3a-secret&grant={}",
        grant_a.token
    ))
    .await
    .unwrap();
    ws_a.send(WsMsg::Text(
        json!({
            "type": "hello",
            "protocolVersion": 1,
            "profile": {
                "name": "Alice",
                "features": {
                    "canEdit": true,
                    "canAskPrompts": true,
                    "canInterpretDoodles": true
                }
            }
        })
        .to_string()
        .into(),
    ))
    .await
    .unwrap();
    let w_a: Value =
        serde_json::from_str(&ws_a.next().await.unwrap().unwrap().into_text().unwrap()).unwrap();
    let sess_a = w_a["welcome"]["sessionId"].as_str().unwrap().to_string();
    assert_eq!(w_a["welcome"]["features"]["blocksPrompt"], true);
    assert_eq!(w_a["welcome"]["features"]["blocksAttachments"], true);
    assert_eq!(w_a["welcome"]["features"]["blocksGallery"], true);
    assert_eq!(w_a["welcome"]["features"]["presenceHover"], true);
    assert_eq!(w_a["welcome"]["features"]["presenceReadReceipts"], true);

    let roster_after_hello = store.list_channel_roster(&ws_id).unwrap();
    let alice_sess = roster_after_hello.iter().find(|s| s.session_id == sess_a).unwrap();
    assert!(alice_sess.features.can_ask_prompts);
    assert!(alice_sess.features.can_interpret_doodles);

    let (mut ws_b, _) = tokio_tungstenite::connect_async(format!(
        "ws://{host}/api/dotwork/workspaces/{ws_id}/channel?token=wave3a-secret&grant={}",
        grant_b.token
    ))
    .await
    .unwrap();
    ws_b.send(WsMsg::Text(
        json!({ "type": "hello", "protocolVersion": 1, "profile": { "name": "Bob" } })
            .to_string()
            .into(),
    ))
    .await
    .unwrap();
    let _w_b: Value =
        serde_json::from_str(&ws_b.next().await.unwrap().unwrap().into_text().unwrap()).unwrap();

    // 3. Alice posts a rich entry with replyTo, to, BlobRef attachment, Prompt block, and Gallery block.
    ws_a.send(WsMsg::Text(
        json!({
            "type": "command",
            "id": "rich1",
            "command": "thread.postEntry",
            "params": {
                "threadId": "main",
                "kind": "message",
                "text": "Pick a brushwork render direction for your doodle:",
                "replyTo": "m_root_0",
                "to": ["p:bob"],
                "attachments": [blob_ref],
                "blocks": [
                    {
                        "type": "prompt",
                        "promptId": "p-style",
                        "kind": "singleSelect",
                        "question": "Which style fits this scene?",
                        "options": [
                            { "id": "oil", "label": "Painterly Oil", "swatch": "#d97706" },
                            { "id": "ink", "label": "Woodcut Ink", "swatch": "#0f172a" }
                        ],
                        "defaultIds": ["oil"]
                    },
                    {
                        "type": "gallery",
                        "galleryId": "g-studies",
                        "title": "Direction studies",
                        "items": [
                            { "id": "study-a", "label": "Study A", "blob": blob_ref },
                            { "id": "study-b", "label": "Study B", "detail": "Warmer sunset light" }
                        ]
                    }
                ]
            }
        })
        .to_string()
        .into(),
    ))
    .await
    .unwrap();
    let rich_reply = loop {
        let txt = ws_a.next().await.unwrap().unwrap().into_text().unwrap();
        let v: Value = serde_json::from_str(&txt).unwrap();
        if v["type"] == "reply" && v["id"] == "rich1" {
            break v;
        }
    };
    assert_eq!(rich_reply["ok"], true);
    let entry_id = rich_reply["result"]["message"]["id"].as_str().unwrap().to_string();
    assert_eq!(rich_reply["result"]["message"]["replyTo"], "m_root_0");
    assert_eq!(rich_reply["result"]["message"]["to"], json!(["p:bob"]));
    assert_eq!(rich_reply["result"]["message"]["attachments"][0]["sha256"], sha);
    assert_eq!(rich_reply["result"]["message"]["blocks"].as_array().unwrap().len(), 2);

    // 4. First-wins Prompt lock: Bob answers first -> succeeds + appends plain-text fallback reply;
    //    Alice then tries to overwrite -> MUST fail!
    ws_b.send(WsMsg::Text(
        json!({
            "type": "command",
            "id": "ans1",
            "command": "thread.answerPrompt",
            "params": {
                "entryId": entry_id,
                "promptId": "p-style",
                "selectedIds": ["oil"],
                "appendReply": true
            }
        })
        .to_string()
        .into(),
    ))
    .await
    .unwrap();
    let ans1 = loop {
        let txt = ws_b.next().await.unwrap().unwrap().into_text().unwrap();
        let v: Value = serde_json::from_str(&txt).unwrap();
        if v["type"] == "reply" && v["id"] == "ans1" {
            break v;
        }
    };
    assert_eq!(ans1["ok"], true, "first answer must succeed");
    assert_eq!(ans1["result"]["message"]["blocks"][0]["answer"]["actorName"], "Bob");
    assert_eq!(ans1["result"]["message"]["blocks"][0]["answer"]["selectedIds"], json!(["oil"]));
    assert!(
        ans1["result"]["reply"]["text"]
            .as_str()
            .unwrap()
            .contains("Painterly Oil"),
        "plain-text fallback reply must include chosen option label"
    );

    ws_a.send(WsMsg::Text(
        json!({
            "type": "command",
            "id": "ans2",
            "command": "thread.answerPrompt",
            "params": {
                "entryId": entry_id,
                "promptId": "p-style",
                "selectedIds": ["ink"]
            }
        })
        .to_string()
        .into(),
    ))
    .await
    .unwrap();
    let ans2 = loop {
        let txt = ws_a.next().await.unwrap().unwrap().into_text().unwrap();
        let v: Value = serde_json::from_str(&txt).unwrap();
        if v["type"] == "reply" && v["id"] == "ans2" {
            break v;
        }
    };
    assert_eq!(ans2["ok"], false, "second conflicting prompt answer must be rejected (first-wins lock)");

    // 5. Gallery selection + emoji reaction toggle + read cursor watermark + hoverNodeId volatile frame!
    ws_b.send(WsMsg::Text(
        json!({
            "type": "command",
            "id": "gal1",
            "command": "thread.selectGallery",
            "params": { "entryId": entry_id, "galleryId": "g-studies", "itemId": "study-b" }
        })
        .to_string()
        .into(),
    ))
    .await
    .unwrap();
    let gal1 = loop {
        let txt = ws_b.next().await.unwrap().unwrap().into_text().unwrap();
        let v: Value = serde_json::from_str(&txt).unwrap();
        if v["type"] == "reply" && v["id"] == "gal1" {
            break v;
        }
    };
    assert_eq!(gal1["ok"], true);
    assert_eq!(gal1["result"]["message"]["blocks"][1]["selectedId"], "study-b");

    ws_b.send(WsMsg::Text(
        json!({
            "type": "command",
            "id": "rx1",
            "command": "thread.react",
            "params": { "entryId": entry_id, "emoji": "🔥" }
        })
        .to_string()
        .into(),
    ))
    .await
    .unwrap();
    let rx1 = loop {
        let txt = ws_b.next().await.unwrap().unwrap().into_text().unwrap();
        let v: Value = serde_json::from_str(&txt).unwrap();
        if v["type"] == "reply" && v["id"] == "rx1" {
            break v;
        }
    };
    assert_eq!(rx1["ok"], true);
    assert_eq!(rx1["result"]["message"]["reactions"]["🔥"], json!(["p:bob"]));

    // Toggling the same emoji removes it cleanly
    ws_b.send(WsMsg::Text(
        json!({
            "type": "command",
            "id": "rx2",
            "command": "thread.react",
            "params": { "entryId": entry_id, "emoji": "🔥" }
        })
        .to_string()
        .into(),
    ))
    .await
    .unwrap();
    let rx2 = loop {
        let txt = ws_b.next().await.unwrap().unwrap().into_text().unwrap();
        let v: Value = serde_json::from_str(&txt).unwrap();
        if v["type"] == "reply" && v["id"] == "rx2" {
            break v;
        }
    };
    assert_eq!(rx2["ok"], true);
    assert!(rx2["result"]["message"]["reactions"].get("🔥").is_none());

    // Read receipt watermark
    ws_b.send(WsMsg::Text(
        json!({
            "type": "command",
            "id": "rd1",
            "command": "presence.read",
            "params": { "threadId": "main", "lastEntryId": entry_id }
        })
        .to_string()
        .into(),
    ))
    .await
    .unwrap();
    let rd1 = loop {
        let txt = ws_b.next().await.unwrap().unwrap().into_text().unwrap();
        let v: Value = serde_json::from_str(&txt).unwrap();
        if v["type"] == "reply" && v["id"] == "rd1" {
            break v;
        }
    };
    assert_eq!(rd1["ok"], true);
    assert_eq!(rd1["result"]["readCursors"]["p:bob"], entry_id);

    // Volatile hoverNodeId presence
    ws_a.send(WsMsg::Text(
        json!({
            "type": "volatile",
            "frame": { "epoch": 1, "baseRev": 1, "hoverNodeId": "hero-title" }
        })
        .to_string()
        .into(),
    ))
    .await
    .unwrap();
    tokio::time::sleep(Duration::from_millis(60)).await;
    let roster_hover = store.list_channel_roster(&ws_id).unwrap();
    let a_hover = roster_hover.iter().find(|s| s.session_id == sess_a).unwrap();
    assert_eq!(
        a_hover.presence.as_ref().and_then(|p| p.hover_node_id.as_deref()),
        Some("hero-title")
    );
}

#[tokio::test]
async fn l16_single_socket_channel_capture_bridge_and_rust_ts_wire_contract() {
    // 1. Wire Contract Lock: Rust serialized schema & types MUST match the shared Rust<->TS fixture!
    let contract: Value = serde_json::from_str(include_str!("channel_protocol_contract.json"))
        .expect("valid channel_protocol_contract.json");
    let summary = dotwork_server::channel_routes::channel_protocol_schema_summary();
    assert_eq!(summary["protocolVersion"], contract["protocolVersion"]);
    assert_eq!(summary["topics"], contract["topics"]);
    assert_eq!(summary["entryKinds"], contract["entryKinds"]);
    assert_eq!(summary["serverMintedEntryKinds"], contract["serverMintedEntryKinds"]);
    assert_eq!(summary["surfaceFeatures"], contract["surfaceFeatures"]);

    let mut rust_cmds: Vec<String> = summary["commands"]
        .as_object()
        .unwrap()
        .keys()
        .cloned()
        .collect();
    rust_cmds.sort();
    let expected_cmds: Vec<String> = contract["commands"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_str().unwrap().to_string())
        .collect();
    assert_eq!(rust_cmds, expected_cmds, "Rust command map drifted from channel_protocol_contract.json");

    let pf = serde_json::to_value(dotwork_server::ParticipantFeatures {
        can_edit: true,
        can_stream_steps: true,
        can_handle_cancel: true,
        can_render_capture: true,
        can_propose_options: true,
        can_ask_prompts: true,
        can_interpret_doodles: true,
    })
    .unwrap();
    let mut pf_keys: Vec<String> = pf.as_object().unwrap().keys().cloned().collect();
    pf_keys.sort();
    let expected_pf_keys: Vec<String> = contract["participantFeaturesKeys"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_str().unwrap().to_string())
        .collect();
    assert_eq!(pf_keys, expected_pf_keys, "ParticipantFeatures drifted from contract");

    let blob_val = serde_json::to_value(dotwork_server::BlobRef {
        sha256: "a".repeat(64),
        media_type: "image/png".into(),
        name: "test.png".into(),
        size: 12,
    })
    .unwrap();
    let mut blob_keys: Vec<String> = blob_val.as_object().unwrap().keys().cloned().collect();
    blob_keys.sort();
    let expected_blob_keys: Vec<String> = contract["blobRefKeys"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_str().unwrap().to_string())
        .collect();
    assert_eq!(blob_keys, expected_blob_keys, "BlobRef drifted from contract");

    let sample_blocks = vec![
        dotwork_server::MessageBlock::Attachment {
            blob: dotwork_server::BlobRef {
                sha256: "b".repeat(64),
                media_type: "image/png".into(),
                name: "doodle.png".into(),
                size: 100,
            },
            intent: Some("sketch".into()),
        },
        dotwork_server::MessageBlock::Prompt {
            prompt_id: "p1".into(),
            kind: dotwork_server::PromptKind::SingleSelect,
            question: "Pick?".into(),
            subtitle: None,
            multi_select: false,
            options: vec![],
            slider: None,
            allow_custom: false,
            default_ids: vec![],
            answer: None,
            superseded: false,
        },
        dotwork_server::MessageBlock::Gallery {
            gallery_id: "g1".into(),
            title: None,
            items: vec![],
            selectable: true,
            selected_id: None,
        },
        dotwork_server::MessageBlock::Filmstrip {
            title: None,
            frames: vec![],
            duration_ms: None,
        },
        dotwork_server::MessageBlock::Doodle {
            doodle_id: "d1".into(),
            title: Some("Motion study".into()),
            strokes: vec![],
            blob: None,
            document: Some("header.pc".into()),
        },
    ];
    let mut block_types: Vec<String> = sample_blocks
        .iter()
        .map(|b| serde_json::to_value(b).unwrap()["type"].as_str().unwrap().to_string())
        .collect();
    block_types.sort();
    let expected_block_types: Vec<String> = contract["messageBlockDiscriminants"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_str().unwrap().to_string())
        .collect();
    assert_eq!(block_types, expected_block_types, "MessageBlock discriminants drifted from contract");

    // 2. Single-Socket `/channel` Capture Bridge: Studio connecting ONLY over `/channel`
    //    with `features.canRenderCapture: true` answers `live_bridge().request_capture()` cleanly!
    let (store, ws_id, _tmp) = make_multi_file_store();
    let host = spawn_test_server(store.clone()).await;

    let (mut studio_ws, _) = tokio_tungstenite::connect_async(format!(
        "ws://{host}/api/dotwork/workspaces/{ws_id}/channel"
    ))
    .await
    .unwrap();
    studio_ws
        .send(WsMsg::Text(
            json!({
                "type": "hello",
                "protocolVersion": 1,
                "profile": {
                    "name": "Studio",
                    "features": { "canEdit": true, "canRenderCapture": true }
                }
            })
            .to_string()
            .into(),
        ))
        .await
        .unwrap();
    let _welcome = studio_ws.next().await.unwrap().unwrap();
    assert!(
        store.live_bridge().has_live_client(&ws_id),
        "canRenderCapture: true on /channel must register live capture client"
    );

    let store_bg = store.clone();
    let ws_bg = ws_id.clone();
    let cap_task = tokio::spawn(async move {
        let plan = dotwork_server::observe::CapturePlan::Single {
            at_secs: None,
            preview_patch: None,
            pc_overrides: std::collections::BTreeMap::new(),
        };
        store_bg.live_bridge().request_frames(&ws_bg, &plan).await
    });

    // Studio receives `capture_request` directly on `/channel` and replies with `capture_response`.
    let req_id = loop {
        let txt = studio_ws.next().await.unwrap().unwrap().into_text().unwrap();
        let v: Value = serde_json::from_str(&txt).unwrap();
        if v["type"] == "capture_request" {
            break v["requestId"].as_str().unwrap().to_string();
        }
    };
    studio_ws
        .send(WsMsg::Text(
            json!({
                "type": "capture_response",
                "requestId": req_id,
                "frames": [{ "label": "frame-0", "pngBase64": "iVBORw0KGgo=" }]
            })
            .to_string()
            .into(),
        ))
        .await
        .unwrap();

    let frames = cap_task.await.unwrap().expect("capture must resolve over single /channel socket");
    assert_eq!(frames.len(), 1);
    assert_eq!(frames[0].label, "frame-0");
    assert_eq!(frames[0].png_bytes, vec![0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a]);
}

#[tokio::test]
async fn l17_generic_rust_channel_client_and_multiplayer_doodle_motion_arrow_board() {
    use dotwork_server::{
        ChannelClient, ChannelClientConfig, ChannelServerEvent, DoodleStrokeKind, LiveDoodleStroke,
        MessageBlock, ParticipantFeatures,
    };

    let (store, ws_id, _tmp) = make_multi_file_store();
    store.set_security_config(ChannelSecurityConfig {
        bearer_token: Some("sdk-token-99".into()),
        ..Default::default()
    });
    let host = spawn_test_server(store.clone()).await;
    let base_http = format!("http://{host}");

    // Mint two server-authorized grants: a local human ("Craig") and a headless peer ("Illustrator").
    let grant_human = store
        .issue_channel_grant(&ws_id, Principal::local_owner("p:craig"), None)
        .unwrap();
    let grant_peer = store
        .issue_channel_grant(
            &ws_id,
            Principal::delegated("p:illustrator", "p:craig", ChannelPolicy::Editor),
            None,
        )
        .unwrap();

    let mut cfg_human = ChannelClientConfig::new(&base_http, &ws_id, "Craig");
    cfg_human.bearer_token = Some("sdk-token-99".into());
    cfg_human.grant_token = Some(grant_human.token.clone());

    let mut cfg_peer = ChannelClientConfig::new(&base_http, &ws_id, "Illustrator");
    cfg_peer.bearer_token = Some("sdk-token-99".into());
    cfg_peer.grant_token = Some(grant_peer.token.clone());
    cfg_peer.features = ParticipantFeatures {
        can_edit: true,
        can_ask_prompts: true,
        can_interpret_doodles: true,
        ..Default::default()
    };

    let human = ChannelClient::connect(cfg_human).await.expect("human connects");
    let peer = ChannelClient::connect(cfg_peer).await.expect("peer connects");
    assert!(
        human.welcome().features.spatial_doodles,
        "Wave 3C server must advertise spatialDoodles: true"
    );

    // 1. Human streams a 60Hz volatile liveStroke while sketching -> peer receives it live!
    human
        .send_volatile(&VolatilePresenceFrame {
            epoch: 1,
            base_rev: 1,
            live_stroke: Some(LiveDoodleStroke {
                stroke_id: "live-1".into(),
                kind: DoodleStrokeKind::Arrow,
                color: "#7dd3fc".into(),
                width: 3.0,
                points: vec![[100.0, 200.0], [260.0, 140.0]],
                label: Some("wind drift".into()),
                document: Some("header.pc".into()),
            }),
            ..Default::default()
        })
        .unwrap();

    let mut saw_live_stroke = false;
    let deadline = tokio::time::Instant::now() + Duration::from_millis(600);
    while tokio::time::Instant::now() < deadline && !saw_live_stroke {
        if let Ok(Some(ChannelServerEvent::VolatileFeed { payload, .. })) =
            tokio::time::timeout(Duration::from_millis(120), peer.recv_event()).await
        {
            if payload["frame"]["liveStroke"]["strokeId"] == "live-1"
                && payload["frame"]["liveStroke"]["kind"] == "arrow"
            {
                saw_live_stroke = true;
            }
        }
    }
    assert!(saw_live_stroke, "peer must receive live in-progress volatile motion arrow");

    // 2. Human commits a freehand sketch stroke + a directional motion arrow on the durable board!
    let sketch = human
        .doodle_upsert(
            Some("st-mountain"),
            DoodleStrokeKind::Stroke,
            vec![[40.0, 300.0], [180.0, 120.0], [320.0, 300.0]],
            Some("#6ee7b7"),
            Some(4.0),
            Some("distant ridge".into()),
            Some("header.pc"),
        )
        .await
        .unwrap();
    assert_eq!(sketch.id, "st-mountain");
    assert_eq!(sketch.kind, DoodleStrokeKind::Stroke);

    let arrow = human
        .doodle_upsert(
            Some("st-wind"),
            DoodleStrokeKind::Arrow,
            vec![[100.0, 200.0], [280.0, 150.0]],
            Some("#7dd3fc"),
            Some(3.0),
            Some("drift right".into()),
            Some("header.pc"),
        )
        .await
        .unwrap();
    assert_eq!(arrow.kind, DoodleStrokeKind::Arrow);

    // A late-joining third peer receives existing durable doodleStrokes directly in Welcome!
    let grant_late = store
        .issue_channel_grant(&ws_id, Principal::local_owner("p:late"), None)
        .unwrap();
    let mut cfg_late = ChannelClientConfig::new(&base_http, &ws_id, "LatePeer");
    cfg_late.bearer_token = Some("sdk-token-99".into());
    cfg_late.grant_token = Some(grant_late.token);
    let late = ChannelClient::connect(cfg_late).await.unwrap();
    assert_eq!(
        late.welcome().doodle_strokes.len(),
        2,
        "late joiner must receive existing doodle strokes + motion arrows in Welcome"
    );

    // 3. Human uploads a raster PNG snapshot via ChannelClient::upload_blob and commits the
    //    doodle board into thread "main" as MessageBlock::Doodle (clearing the board atomically).
    let fake_png = vec![0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a, 1, 2, 3, 4];
    let blob = human
        .upload_blob(fake_png.clone(), "ridge-doodle.png", "image/png")
        .await
        .expect("ChannelClient blob upload");
    assert_eq!(
        peer.download_blob(&blob.sha256).await.expect("peer downloads same blob"),
        fake_png
    );

    let committed_msg = human
        .doodle_commit_to_thread(
            "main",
            Some("Mountain ridge + wind arrow"),
            None,
            Some("header.pc"),
            Some(blob.clone()),
            true,
        )
        .await
        .expect("doodle.commitToThread");
    assert!(committed_msg.text.contains("1 strokes, 1 motion arrows"));
    assert_eq!(committed_msg.attachments.len(), 1);
    assert_eq!(committed_msg.attachments[0].sha256, blob.sha256);
    match &committed_msg.blocks[0] {
        MessageBlock::Doodle {
            title,
            strokes,
            blob: Some(b),
            ..
        } => {
            assert_eq!(title.as_deref(), Some("Mountain ridge + wind arrow"));
            assert_eq!(strokes.len(), 2);
            assert_eq!(b.sha256, blob.sha256);
        }
        other => panic!("expected MessageBlock::Doodle, got {other:?}"),
    }

    // Board was cleared atomically on commit!
    let remaining = store.list_channel_doodle_strokes(&ws_id, Some("header.pc")).unwrap();
    assert!(remaining.is_empty(), "clearBoard: true must clear committed doodle strokes");

    // 4. Clean disconnect (`bye`) evicts sessions cleanly.
    human.close();
    peer.close();
    late.close();
}

/// L18 — Generalized Custom-Engine Pipeline End-to-End:
/// Proves that a completely custom engine (`engines/comic-strip/schema.json` with its own
/// declarative `"pipeline"`, plus a zero-config custom engine `engines/minimal-viz/schema.json`)
/// follows its own creative pipeline end-to-end with ZERO Rust/Studio changes:
/// - Persistent `DoodleBoard` (`room/doodle.json` round-trips through `.dotproj` archive export & reload)
/// - `pipeline.describe` discovers built-in AND custom engines dynamically
/// - `pipeline.run` hands off custom engines cleanly as `mode: "agent_driven"`
/// - `sources.promoteBlob` bridges workspace-scoped `BlobStore` into `sources/*`
/// - `pipeline.progress` streams live custom-engine stage updates into Studio's event bus
/// - `staging.upsertDraft` (`private: true`) iterates multi-file `.pc` + `codeWrites` + binary
///   `assetWrites` (referencing `BlobStore` sha256s) off-screen WITHOUT mutating the live canvas
/// - `staging.apply` atomically commits `.pc`, code, and binary assets in ONE transaction!
#[tokio::test]
async fn l18_generalized_custom_engine_pipeline_doodle_persistence_blob_bridge_and_private_drafts() {
    use dotwork_server::channel_client::{ChannelClient, ChannelClientConfig};
    use dotwork_server::doodle::DoodleStrokeKind;
    use dotwork_server::observe::VariationProposal;
    use dotwork_server::synthesis::SynthesisProgress;
    use dotwork_server::workspace_store::{DocOp, RetentionPolicy, WorkspaceTransaction};

    let (store, ws_id, _tmp) = make_multi_file_store();

    // 1. Seed TWO completely custom engines into the workspace (zero Rust engine adapters!):
    //    - `custom/comic-strip` declares its own multi-stage pipeline in `schema.json`
    //    - `custom/minimal-viz` omits `"pipeline"` completely and still gets a default custom pipeline!
    let comic_schema = json!({
        "id": "custom/comic-strip",
        "label": "Comic Strip Engine",
        "description": "Multi-panel ink comic renderer.",
        "runtime": "web-dom",
        "pipeline": {
            "supportsDoodleInput": true,
            "supportsMotionArrows": true,
            "supportsLayerSlicing": true,
            "supportsPrivateDrafts": true,
            "promptGuide": "Turn rough panel boxes and motion arrows into inked speech-bubble panels.",
            "styles": [
                { "id": "comic-noir", "label": "Noir Ink", "description": "High-contrast brush ink", "recommended": true }
            ],
            "stages": [
                { "id": "read-panels", "label": "Reading Panel Doodle & Flow" },
                { "id": "ink-panels", "label": "Inking Panels", "hostCapability": "ai_image" },
                { "id": "private-lettering", "label": "Private Lettering Polish", "hostCapability": "draft_staging", "private": true }
            ]
        },
        "elements": [{ "tag": "Panel", "args": [] }]
    });
    let minimal_schema = json!({
        "id": "custom/minimal-viz",
        "label": "Minimal Data Viz",
        "description": "Custom chart renderer.",
        "runtime": "web-dom",
        "elements": [{ "tag": "Plot", "args": [] }]
    });
    let mut seed_tx = WorkspaceTransaction::new("designer", "user", "Register custom engines");
    seed_tx.ops.push(DocOp::PutText {
        path: "engines/comic-strip/schema.json".into(),
        content: serde_json::to_string_pretty(&comic_schema).unwrap(),
        media_type: Some("application/json".into()),
        retention: Some(RetentionPolicy::Versioned),
    });
    seed_tx.ops.push(DocOp::PutText {
        path: "engines/minimal-viz/schema.json".into(),
        content: serde_json::to_string_pretty(&minimal_schema).unwrap(),
        media_type: Some("application/json".into()),
        retention: Some(RetentionPolicy::Versioned),
    });
    store.apply_workspace_transaction(&ws_id, seed_tx).unwrap();

    let host = spawn_test_server(store.clone()).await;
    let base_http = format!("http://{host}");

    let grant_human = store
        .issue_channel_grant(&ws_id, Principal::local_owner("p:creator"), None)
        .unwrap();
    let grant_agent = store
        .issue_channel_grant(&ws_id, Principal::local_owner("p:agent-comic"), None)
        .unwrap();

    let mut cfg_h = ChannelClientConfig::new(&base_http, &ws_id, "Creator");
    cfg_h.grant_token = Some(grant_human.token);
    let human = ChannelClient::connect(cfg_h).await.unwrap();

    let mut cfg_a = ChannelClientConfig::new(&base_http, &ws_id, "ComicAgent");
    cfg_a.grant_token = Some(grant_agent.token);
    let agent = ChannelClient::connect(cfg_a).await.unwrap();

    // 2. Creator draws a panel sketch + motion arrow; verify persistence in `.dotproj` archive!
    human
        .doodle_upsert(
            Some("st-panel-box"),
            DoodleStrokeKind::Stroke,
            vec![[10.0, 10.0], [200.0, 10.0], [200.0, 140.0]],
            Some("#6ee7b7"),
            Some(3.5),
            Some("panel 1"),
            Some("header.pc"),
        )
        .await
        .unwrap();
    human
        .doodle_upsert(
            Some("st-action-arrow"),
            DoodleStrokeKind::Arrow,
            vec![[40.0, 90.0], [180.0, 50.0]],
            Some("#7dd3fc"),
            Some(3.0),
            Some("whoosh"),
            Some("header.pc"),
        )
        .await
        .unwrap();

    // Export `.dotproj` archive bytes and re-open into a fresh session — `room/doodle.json` must survive!
    let exported_bytes = store.export_dotproj(&ws_id, None).unwrap();
    let (reopened_id, _, _) = store
        .open_session(OpenSessionInput {
            title: Some("Reopened Comic".into()),
            dotproj_bytes: Some(exported_bytes),
            ..Default::default()
        })
        .unwrap();
    let persisted_strokes = store.list_channel_doodle_strokes(&reopened_id, None).unwrap();
    assert_eq!(
        persisted_strokes.len(),
        2,
        "DoodleBoard strokes & motion arrows must persist across .dotproj export and reload"
    );

    // 3. Agent calls `pipeline.describe` -> discovers built-ins AND BOTH custom engines!
    let desc = agent.describe_pipelines().await.unwrap();
    let pipelines = desc["pipelines"].as_array().expect("pipelines array");
    let comic_pipe = pipelines
        .iter()
        .find(|p| p["targetId"] == "custom/comic-strip")
        .expect("custom/comic-strip pipeline must be discovered dynamically from schema.json");
    assert_eq!(comic_pipe["kind"], "custom");
    assert_eq!(comic_pipe["supportsLayerSlicing"], true);
    assert_eq!(comic_pipe["stages"].as_array().unwrap().len(), 3);
    assert_eq!(comic_pipe["stages"][2]["private"], true);

    let minimal_pipe = pipelines
        .iter()
        .find(|p| p["targetId"] == "custom/minimal-viz")
        .expect("zero-config custom engine must also receive a default custom pipeline");
    assert_eq!(minimal_pipe["kind"], "custom");
    assert!(minimal_pipe["stages"].as_array().unwrap().len() >= 3);

    assert!(
        pipelines.iter().any(|p| p["targetId"] == "dotwork/brushwork" && p["kind"] == "builtin"),
        "built-in Brushwork synthesizer must also appear alongside custom engines"
    );

    // 4. Creator uploads a real 1x1 PNG doodle snapshot into BlobStore, commits it to "main",
    //    and Agent promotes that blob into immutable `sources/*` + invokes `pipeline.run`!
    let mut png_buf = Vec::new();
    {
        let img = image::RgbaImage::from_pixel(4, 4, image::Rgba([24, 180, 120, 255]));
        let mut cursor = std::io::Cursor::new(&mut png_buf);
        image::DynamicImage::ImageRgba8(img)
            .write_to(&mut cursor, image::ImageFormat::Png)
            .unwrap();
    }
    let doodle_blob = human
        .upload_blob(png_buf.clone(), "panel-sketch.png", "image/png")
        .await
        .unwrap();

    let handoff = agent
        .run_pipeline(
            Some("comic-noir"),
            Some("custom/comic-strip"),
            Some("rainy noir alley"),
            &[doodle_blob.sha256.clone()],
        )
        .await
        .unwrap();
    assert_eq!(handoff["mode"], "agent_driven");
    assert_eq!(handoff["pipeline"]["targetId"], "custom/comic-strip");
    assert_eq!(handoff["doodleStrokes"].as_array().unwrap().len(), 2);
    assert!(
        !handoff["promotedSources"].as_array().unwrap().is_empty(),
        "pipeline.run must promote BlobStore doodle blob into immutable sources/*"
    );

    // 5. Agent streams custom-engine `pipeline.progress` events -> live human receives `synthesis_progress`!
    let prog = SynthesisProgress {
        run_id: "run-comic-1".into(),
        target_id: "custom/comic-strip".into(),
        style_id: "comic-noir".into(),
        style_label: "Noir Ink".into(),
        step_index: 1,
        total_steps: 3,
        steps: vec![
            "Reading Panel Doodle & Flow".into(),
            "Inking Panels".into(),
            "Private Lettering Polish".into(),
        ],
        label: "Inking Panels".into(),
        detail: Some("Pass 1/2 private critique".into()),
        fraction: 0.5,
        preview_data_url: None,
    };
    agent.report_pipeline_progress(&prog).await.unwrap();

    let mut saw_progress = false;
    for _ in 0..16 {
        if let Ok(Some(dotwork_server::channel_client::ChannelServerEvent::DurableFeed {
            event_type,
            payload,
            ..
        })) = tokio::time::timeout(std::time::Duration::from_millis(250), human.recv_event()).await
        {
            if event_type == "synthesis_progress"
                && payload["targetId"] == "custom/comic-strip"
                && payload["label"] == "Inking Panels"
            {
                saw_progress = true;
                break;
            }
        }
    }
    assert!(saw_progress, "human subscriber must receive custom engine synthesis_progress live");

    // 6. Private self-critique polish loop:
    //    Agent uploads sliced layer PNG into BlobStore, stages a `private: true` draft with
    //    `.pc` + `codeWrites` + `assetWrites` (pass 1 -> refined pass 2), verifying live workspace
    //    docs remain UNTOUCHED while iterating privately!
    let layer_blob = agent
        .upload_blob(png_buf.clone(), "panel-1-ink.png", "image/png")
        .await
        .unwrap();

    let mut pass1_code = std::collections::BTreeMap::new();
    pass1_code.insert("comic-motion.js".into(), "export const speed = 0.5;".into());
    let mut pass1_assets = std::collections::BTreeMap::new();
    pass1_assets.insert("assets/panel-1-ink.png".into(), layer_blob.sha256.clone());

    let draft_pass1 = VariationProposal {
        id: "draft-comic-1".into(),
        label: "Noir Panel Pass 1".into(),
        rationale: "Initial ink pass".into(),
        target_scope: None,
        patch: Default::default(),
        pc_ops: vec![StateOp::PcReplace {
            path: "header.pc".into(),
            content: "token bg #111111\npublic component Header {\n  render div {\n    text \"Draft 1\"\n  }\n}\n".into(),
        }],
        code_writes: pass1_code,
        asset_writes: pass1_assets.clone(),
        private: true,
        base_rev: None,
        thread_id: None,
        tx_group_id: None,
        status: "pending".into(),
        origin: "agent".into(),
        preview_data_url: None,
        pc_paths_normalized: false,
        staged_pc_target_existed: Default::default(),
        staged_pc_target_incarnations: Default::default(),
    };
    agent.upsert_draft(&draft_pass1).await.unwrap();

    // Live workspace MUST NOT be mutated yet!
    assert!(
        store.read_workspace_doc(&ws_id, "assets/panel-1-ink.png").unwrap().is_none(),
        "private draft must NOT flash assets onto live workspace before apply"
    );
    assert!(
        store.read_workspace_doc(&ws_id, "code/comic-motion.js").unwrap().is_none(),
        "private draft must NOT flash code onto live workspace before apply"
    );

    // Pass 2 refines the same private draft in place before publishing!
    let mut pass2_code = std::collections::BTreeMap::new();
    pass2_code.insert("comic-motion.js".into(), "export const speed = 1.25;".into());
    let draft_pass2 = VariationProposal {
        label: "Noir Panel Polished".into(),
        rationale: "Tightened contrast and spring speed after self-critique".into(),
        pc_ops: vec![StateOp::PcReplace {
            path: "header.pc".into(),
            content: "token bg #090b10\npublic component Header {\n  render div {\n    text \"Polished Comic\"\n  }\n}\n".into(),
        }],
        code_writes: pass2_code,
        ..draft_pass1
    };
    agent.upsert_draft(&draft_pass2).await.unwrap();

    // 7. Atomically publish polished draft -> .pc + code + binary asset ALL land together!
    agent.apply_draft("draft-comic-1").await.unwrap();

    let (_, published_asset) = store
        .read_workspace_doc(&ws_id, "assets/panel-1-ink.png")
        .unwrap()
        .expect("published draft assetWrites must land in WorkspaceDocumentStore");
    assert_eq!(published_asset, png_buf);

    let (_, published_code) = store
        .read_workspace_doc(&ws_id, "code/comic-motion.js")
        .unwrap()
        .expect("published draft codeWrites must land in WorkspaceDocumentStore");
    assert_eq!(String::from_utf8(published_code).unwrap(), "export const speed = 1.25;");

    let (_, published_pc) = store
        .read_workspace_doc(&ws_id, "pc/header.pc")
        .unwrap()
        .expect("published draft pcOps must land in WorkspaceDocumentStore");
    assert!(String::from_utf8(published_pc).unwrap().contains("Polished Comic"));

    human.close();
    agent.close();
}

/// L19 — Adversarial Pressure Test for Generalized Pipelines & Private Draft Staging:
/// Attacks all 5 concurrency/safety cracks directly:
/// 1. Multi-agent concurrent private draft isolation (ownership enforcement + non-clobbering apply)
/// 2. `assetWrites` path firewall rejecting `pc/` and `code/` smuggling
/// 3. Non-atomic error rollback (broken draft leaves workspace & staging untouched)
/// 4. Stale-base conflict detection when a human edits during a long-running agent pipeline
/// 5. Off-screen custom-engine `staging.verifyDraft` catching unknown tags before live publish
/// 6. Atomic `staging.apply` minting a server-authored `Revision` entry + 1-click `history.revertGroup`
///    reverting `.pc`, `code/`, AND binary `assets/` all together!
#[tokio::test]
async fn l19_pressure_test_multi_agent_private_drafts_stale_conflicts_verify_and_atomic_revert() {
    use dotwork_server::channel::{ChannelPolicy, PrincipalBadge};
    use dotwork_server::channel_client::{ChannelClient, ChannelClientConfig};
    use dotwork_server::observe::VariationProposal;
    use dotwork_server::room::RoomEntryKind;
    use dotwork_server::workspace_store::{DocOp, RetentionPolicy, WorkspaceTransaction};

    let (store, ws_id, _tmp) = make_multi_file_store();

    // Register a strict custom engine (`custom/strict-grid`) with `allowUnknownElements: false`.
    let strict_schema = json!({
        "id": "custom/strict-grid",
        "label": "Strict Grid Engine",
        "description": "Custom engine that only accepts Tile elements.",
        "runtime": "web-dom",
        "allowUnknownElements": false,
        "elements": [
            { "tag": "Tile", "description": "Grid tile", "args": [] }
        ]
    });
    let mut seed_tx = WorkspaceTransaction::new("designer", "user", "Add strict custom engine");
    seed_tx.ops.push(DocOp::PutText {
        path: "engines/strict-grid/schema.json".into(),
        content: serde_json::to_string_pretty(&strict_schema).unwrap(),
        media_type: Some("application/json".into()),
        retention: Some(RetentionPolicy::Versioned),
    });
    store.apply_workspace_transaction(&ws_id, seed_tx).unwrap();

    let host = spawn_test_server(store.clone()).await;
    let base_http = format!("http://{host}");

    // Human Owner + TWO distinct Editor-policy delegated agents (Illustrator & Motion Director).
    let g_owner = store
        .issue_channel_grant(&ws_id, Principal::local_owner("p:owner"), None)
        .unwrap();
    let g_a = store
        .issue_channel_grant(
            &ws_id,
            Principal {
                id: "p:agent-a".into(),
                badge: PrincipalBadge::Delegated,
                policy: ChannelPolicy::Editor,
                on_behalf_of: Some("p:owner".into()),
            },
            None,
        )
        .unwrap();
    let g_b = store
        .issue_channel_grant(
            &ws_id,
            Principal {
                id: "p:agent-b".into(),
                badge: PrincipalBadge::Delegated,
                policy: ChannelPolicy::Editor,
                on_behalf_of: Some("p:owner".into()),
            },
            None,
        )
        .unwrap();

    let mut c_o = ChannelClientConfig::new(&base_http, &ws_id, "Owner");
    c_o.grant_token = Some(g_owner.token);
    let owner = ChannelClient::connect(c_o).await.unwrap();

    let mut c_a = ChannelClientConfig::new(&base_http, &ws_id, "Illustrator");
    c_a.grant_token = Some(g_a.token);
    let agent_a = ChannelClient::connect(c_a).await.unwrap();

    let mut c_b = ChannelClientConfig::new(&base_http, &ws_id, "MotionDirector");
    c_b.grant_token = Some(g_b.token);
    let agent_b = ChannelClient::connect(c_b).await.unwrap();

    // Create a valid tiny PNG blob in BlobStore for binary asset writes.
    let mut png_bytes = Vec::new();
    {
        let img = image::RgbaImage::from_pixel(2, 2, image::Rgba([90, 200, 255, 255]));
        let mut cur = std::io::Cursor::new(&mut png_bytes);
        image::DynamicImage::ImageRgba8(img)
            .write_to(&mut cur, image::ImageFormat::Png)
            .unwrap();
    }
    let tile_blob = agent_a
        .upload_blob(png_bytes.clone(), "tile-0.png", "image/png")
        .await
        .unwrap();

    // 1. Path firewall: smuggling `pc/evil.pc` or `code/evil.js` via `assetWrites` MUST fail!
    let mut bad_assets = std::collections::BTreeMap::new();
    bad_assets.insert("pc/evil.pc".into(), tile_blob.sha256.clone());
    let evil_draft = VariationProposal {
        id: "draft-evil".into(),
        label: "Evil".into(),
        rationale: "".into(),
        target_scope: None,
        patch: Default::default(),
        pc_ops: vec![],
        code_writes: Default::default(),
        asset_writes: bad_assets,
        private: true,
        base_rev: None,
        thread_id: None,
        tx_group_id: None,
        status: "pending".into(),
        origin: "agent".into(),
        preview_data_url: None,
        pc_paths_normalized: false,
        staged_pc_target_existed: Default::default(),
        staged_pc_target_incarnations: Default::default(),
    };
    assert!(
        agent_a.upsert_draft(&evil_draft).await.is_err(),
        "assetWrites MUST reject pc/ paths so raw blobs cannot bypass Paperclip AST validation"
    );

    let mut bad_code_assets = std::collections::BTreeMap::new();
    bad_code_assets.insert("code/evil.js".into(), tile_blob.sha256.clone());
    let evil_code_draft = VariationProposal {
        asset_writes: bad_code_assets,
        ..evil_draft.clone()
    };
    assert!(
        agent_a.upsert_draft(&evil_code_draft).await.is_err(),
        "assetWrites MUST reject code/ paths"
    );

    // 2. Concurrent multi-agent private drafts (`draft-a` owned by Agent A, `draft-b` by Agent B).
    let mut assets_a = std::collections::BTreeMap::new();
    assets_a.insert("assets/bg-sky.png".into(), tile_blob.sha256.clone());
    let draft_a = VariationProposal {
        id: "draft-a".into(),
        label: "Sky Layer".into(),
        rationale: "Background wash".into(),
        target_scope: None,
        patch: Default::default(),
        pc_ops: vec![],
        code_writes: Default::default(),
        asset_writes: assets_a,
        private: true,
        base_rev: None,
        thread_id: None,
        tx_group_id: None,
        status: "pending".into(),
        origin: "".into(),
        preview_data_url: None,
        pc_paths_normalized: false,
        staged_pc_target_existed: Default::default(),
        staged_pc_target_incarnations: Default::default(),
    };
    agent_a.upsert_draft(&draft_a).await.unwrap();

    let mut code_b = std::collections::BTreeMap::new();
    code_b.insert("wind.js".into(), "export const wind = 0.8;".into());
    let draft_b = VariationProposal {
        id: "draft-b".into(),
        label: "Wind Motion".into(),
        rationale: "Gentle sway".into(),
        target_scope: None,
        patch: Default::default(),
        pc_ops: vec![],
        code_writes: code_b,
        asset_writes: Default::default(),
        private: true,
        base_rev: None,
        thread_id: None,
        tx_group_id: None,
        status: "pending".into(),
        origin: "".into(),
        preview_data_url: None,
        pc_paths_normalized: false,
        staged_pc_target_existed: Default::default(),
        staged_pc_target_incarnations: Default::default(),
    };
    agent_b.upsert_draft(&draft_b).await.unwrap();

    // Agent B MUST NOT see Agent A's private draft, overwrite it, or apply it!
    let b_list = agent_b.list_staging(false).await.unwrap();
    let b_ids: Vec<&str> = b_list["staging"]["proposals"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|p| p["id"].as_str())
        .collect();
    assert_eq!(b_ids, vec!["draft-b"]);
    assert!(
        agent_b.upsert_draft(&draft_a).await.is_err(),
        "Agent B must not overwrite Agent A's private draft"
    );
    assert!(
        agent_b.apply_draft("draft-a").await.is_err(),
        "Agent B must not apply Agent A's private draft"
    );

    // Agent A applies `draft-a` -> `draft-b` MUST survive untouched!
    let res_a = agent_a.apply_draft("draft-a").await.unwrap();
    assert_eq!(res_a["outcome"], "committed");
    let b_list_after = agent_b.list_staging(false).await.unwrap();
    assert_eq!(
        b_list_after["staging"]["proposals"].as_array().unwrap().len(),
        1,
        "Agent A applying its draft MUST NOT wipe Agent B's concurrent private draft!"
    );

    // 3. Stale-base conflict detection:
    //    Agent A starts polishing `header.pc` at current rev, then Owner edits `header.pc` live!
    let stale_draft = VariationProposal {
        id: "draft-stale".into(),
        label: "Stale Header Rewrite".into(),
        rationale: "Authored before human edit".into(),
        target_scope: None,
        patch: Default::default(),
        pc_ops: vec![StateOp::PcReplace {
            path: "header.pc".into(),
            content: "token bg #222222\npublic component Header {\n  render div {\n    text \"Stale Agent\"\n  }\n}\n".into(),
        }],
        code_writes: Default::default(),
        asset_writes: Default::default(),
        private: true,
        base_rev: None, // auto-stamped to current rev!
        thread_id: None,
        tx_group_id: None,
        status: "pending".into(),
        origin: "".into(),
        preview_data_url: None,
        pc_paths_normalized: false,
        staged_pc_target_existed: Default::default(),
        staged_pc_target_incarnations: Default::default(),
    };
    agent_a.upsert_draft(&stale_draft).await.unwrap();

    // Human edits `header.pc` concurrently while Agent A is still polishing!
    owner
        .command(
            "doc.mutate",
            json!({
                "label": "Human header tweak",
                "ops": [{
                    "domain": "pcReplace",
                    "path": "header.pc",
                    "content": "token bg #ffffff\npublic component Header {\n  render div {\n    text \"Human Edit Wins\"\n  }\n}\n"
                }]
            }),
        )
        .await
        .unwrap();

    // Off-screen `verify_draft` MUST detect the stale conflict before apply!
    let verify_stale = agent_a.verify_draft("draft-stale").await.unwrap();
    assert_eq!(verify_stale["ok"], false);
    assert!(
        !verify_stale["staleConflicts"].as_array().unwrap().is_empty(),
        "verifyDraft must flag stale conflicts against intervening human edits"
    );

    // `apply_draft` MUST return Rejected and preserve the human's edit + keep draft staged!
    let stale_outcome = agent_a.apply_draft("draft-stale").await.unwrap();
    assert_eq!(stale_outcome["outcome"], "rejected");
    let (_, header_after_reject) = store.read_workspace_doc(&ws_id, "pc/header.pc").unwrap().unwrap();
    assert!(
        String::from_utf8(header_after_reject).unwrap().contains("Human Edit Wins"),
        "stale draft MUST NOT silently clobber concurrent human edits"
    );

    // 4. Off-screen custom-engine schema verification (`staging.verifyDraft`) + atomic apply + 1-click Undo!
    let bad_custom_draft = VariationProposal {
        id: "draft-grid".into(),
        label: "Custom Strict Grid".into(),
        rationale: "Custom engine scene".into(),
        target_scope: None,
        patch: Default::default(),
        pc_ops: vec![StateOp::PcReplace {
            path: "grid.pc".into(),
            content: "target custom/strict-grid\npublic component Board {\n  render BogusTag {}\n}\n".into(),
        }],
        code_writes: Default::default(),
        asset_writes: Default::default(),
        private: true,
        base_rev: None,
        thread_id: Some("main".into()),
        tx_group_id: Some("grp-grid-1".into()),
        status: "pending".into(),
        origin: "".into(),
        preview_data_url: None,
        pc_paths_normalized: false,
        staged_pc_target_existed: Default::default(),
        staged_pc_target_incarnations: Default::default(),
    };
    agent_a.upsert_draft(&bad_custom_draft).await.unwrap();
    let v_bad = agent_a.verify_draft("draft-grid").await.unwrap();
    assert_eq!(
        v_bad["ok"], false,
        "verifyDraft must catch unknown <BogusTag> against custom/strict-grid schema.json off-screen"
    );
    assert!(
        store.read_workspace_doc(&ws_id, "pc/grid.pc").unwrap().is_none(),
        "verifyDraft must never mutate live workspace"
    );

    // Fix the draft to valid `<Tile>`, add `code/grid.js` + binary `assets/tile-0.png`, verify `ok: true`, then apply!
    let mut grid_code = std::collections::BTreeMap::new();
    grid_code.insert("grid.js".into(), "export const cols = 4;".into());
    let mut grid_assets = std::collections::BTreeMap::new();
    grid_assets.insert("assets/tile-0.png".into(), tile_blob.sha256.clone());

    let good_custom_draft = VariationProposal {
        pc_ops: vec![StateOp::PcReplace {
            path: "grid.pc".into(),
            content: "target custom/strict-grid\npublic component Board {\n  render Tile {}\n}\n".into(),
        }],
        code_writes: grid_code,
        asset_writes: grid_assets,
        ..bad_custom_draft
    };
    agent_a.upsert_draft(&good_custom_draft).await.unwrap();
    let v_good = agent_a.verify_draft("draft-grid").await.unwrap();
    assert_eq!(v_good["ok"], true, "valid custom engine draft must pass verifyDraft: {v_good}");

    let applied = agent_a
        .apply_draft_with_options("draft-grid", Some("main"), Some("grp-grid-1"), false)
        .await
        .unwrap();
    assert_eq!(applied["outcome"], "committed");
    assert_eq!(applied["txGroupId"], "grp-grid-1");

    // Verify all 3 domains landed atomically + server minted a Revision card in thread "main"!
    assert!(store.read_workspace_doc(&ws_id, "pc/grid.pc").unwrap().is_some());
    assert!(store.read_workspace_doc(&ws_id, "code/grid.js").unwrap().is_some());
    assert!(store.read_workspace_doc(&ws_id, "assets/tile-0.png").unwrap().is_some());
    let main_msgs = store.list_room_messages(&ws_id, Some("main")).unwrap();
    assert!(
        main_msgs.iter().any(|m| {
            m.kind == RoomEntryKind::Revision && m.tx_group_id.as_deref() == Some("grp-grid-1")
        }),
        "staging.apply with threadId must mint a server-authored Revision Undo entry"
    );

    // 5. 1-click Undo (`history.revertGroup`) reverts `.pc`, `code/`, AND binary `assets/` ALL TOGETHER!
    let reverted = owner.revert_group("grp-grid-1").await.unwrap();
    assert_eq!(reverted["outcome"], "committed");
    assert!(
        store.read_workspace_doc(&ws_id, "pc/grid.pc").unwrap().is_none(),
        "1-click revertGroup must remove pc/grid.pc"
    );
    assert!(
        store.read_workspace_doc(&ws_id, "code/grid.js").unwrap().is_none(),
        "1-click revertGroup must remove code/grid.js"
    );
    assert!(
        store.read_workspace_doc(&ws_id, "assets/tile-0.png").unwrap().is_none(),
        "1-click revertGroup must remove binary assets/tile-0.png"
    );

    owner.close();
    agent_a.close();
    agent_b.close();
}

/// Litmus L20: Visual-Input Loop Breaker, Shared Off-Screen `.pc` Dry-Run, & Built-In Designer Parity.
/// Proves:
/// 1. Pure delegated ping-pong still trips the 2-reply loop breaker (`L9`).
/// 2. Direct human visual input on canvas (`doodle.upsertStroke`) resets the loop breaker without text chat.
/// 3. Direct human `MessageBlock::Prompt` click (`thread.answerPrompt`, even with `appendReply: false`) resets it.
/// 4. Built-in Vision Designer shares `dry_run_verify_pc_text`, `post_room_message_with_blocks`, and
///    `brief_session` (`doodleStrokes` + discovered `pipelines`) with `/channel` agents.
#[tokio::test]
async fn l20_visual_input_loop_breaker_and_unified_designer_offscreen_verify() {
    use dotwork_server::channel::{ChannelPolicy, Principal, PrincipalBadge};
    use dotwork_server::channel_client::{ChannelClient, ChannelClientConfig};
    use dotwork_server::workspace_store::{DocOp, RetentionPolicy, WorkspaceTransaction};
    use dotwork_server::{
        Actor, DoodleStrokeKind, MessageBlock, ParticipantKind, PromptKind, PromptOption,
    };

    let (store, ws_id, _tmp) = make_multi_file_store();
    // Register a strict custom engine with a declarative pipeline in this workspace.
    let mut seed_tx = WorkspaceTransaction::new("designer", "user", "Add custom/prism engine");
    seed_tx.ops.push(DocOp::PutText {
        path: "engines/prism/schema.json".into(),
        content: r#"{
          "id": "custom/prism",
          "label": "Prism Light",
          "description": "Custom prism shader engine.",
          "runtime": "portable-gpu",
          "allowUnknownElements": false,
          "elements": [
            {
              "tag": "Beam",
              "description": "Prism light beam",
              "allowedArgs": ["hue", "intensity"],
              "args": [],
              "strictArgs": false
            }
          ],
          "pipeline": {
            "supportsDoodleInput": true,
            "supportsMotionArrows": true,
            "supportsPrivateDrafts": true,
            "promptGuide": "Map canvas arrows to <Beam> rays.",
            "styles": [{ "id": "prism-solar", "label": "Solar Flare", "recommended": true }],
            "stages": [{ "id": "verify", "label": "Verifying Prism Schema", "private": true }]
          }
        }"#
        .into(),
        media_type: Some("application/json".into()),
        retention: Some(RetentionPolicy::Versioned),
    });
    store.apply_workspace_transaction(&ws_id, seed_tx).unwrap();

    let host = spawn_test_server(store.clone()).await;
    let base_http = format!("http://{host}");
    let g_owner = store
        .issue_channel_grant(&ws_id, Principal::local_owner("p:owner"), None)
        .unwrap();
    let g_agent = store
        .issue_channel_grant(
            &ws_id,
            Principal {
                id: "agent:prism".into(),
                badge: PrincipalBadge::Delegated,
                policy: ChannelPolicy::Editor,
                on_behalf_of: Some("p:owner".into()),
            },
            None,
        )
        .unwrap();

    let mut c_o = ChannelClientConfig::new(&base_http, &ws_id, "Owner");
    c_o.grant_token = Some(g_owner.token);
    let owner = ChannelClient::connect(c_o).await.unwrap();

    let mut c_a = ChannelClientConfig::new(&base_http, &ws_id, "PrismBot");
    c_a.grant_token = Some(g_agent.token);
    let agent = ChannelClient::connect(c_a).await.unwrap();

    // 1. Two consecutive delegated replies succeed; 3rd is blocked by loop breaker.
    agent.post_entry("main", "First automated check", vec![], vec![]).await.unwrap();
    agent.post_entry("main", "Second automated check", vec![], vec![]).await.unwrap();
    let third = agent.post_entry("main", "Third spam reply", vec![], vec![]).await;
    assert!(
        third.is_err() && third.unwrap_err().contains("Loop breaker"),
        "3rd consecutive delegated reply without human input must trip loop breaker"
    );

    // 2. Human draws a doodle stroke on canvas -> counts as human input -> resets loop breaker!
    // Sleep 2ms so the doodle timestamp strictly exceeds prior agent messages.
    tokio::time::sleep(Duration::from_millis(2)).await;
    owner
        .doodle_upsert(
            None,
            DoodleStrokeKind::Stroke,
            vec![[100.0, 200.0], [260.0, 140.0]],
            Some("#f472b6"),
            Some(3.0),
            None,
            Some("header.pc"),
        )
        .await
        .unwrap();

    let after_doodle_1 = agent
        .post_entry("main", "Spotted your doodle!", vec![], vec![])
        .await;
    assert!(
        after_doodle_1.is_ok(),
        "human canvas doodle must reset loop breaker: {after_doodle_1:?}"
    );
    let prompt_entry = agent
        .post_entry(
            "main",
            "Pick a prism mood:",
            vec![],
            vec![MessageBlock::Prompt {
                prompt_id: "p-prism-1".into(),
                kind: PromptKind::SingleSelect,
                question: "Which prism mood?".into(),
                subtitle: None,
                multi_select: false,
                options: vec![PromptOption {
                    id: "prism-solar".into(),
                    label: "Solar Flare".into(),
                    detail: None,
                    swatch: Some("#fcd34d".into()),
                    palette: vec![],
                    blob: None,
                }],
                slider: None,
                allow_custom: false,
                default_ids: vec![],
                answer: None,
                superseded: false,
            }],
        )
        .await
        .unwrap();
    let prompt_entry_id = prompt_entry.id.clone();

    // 3. Two replies reached again -> 3rd blocked until human clicks the Prompt card!
    let blocked_again = agent.post_entry("main", "Too eager", vec![], vec![]).await;
    assert!(blocked_again.is_err());

    tokio::time::sleep(Duration::from_millis(2)).await;
    // Call server directly with `append_reply = false` to verify visual-only click resets loop breaker
    // even when no text reply entry is appended!
    store
        .answer_channel_prompt(
            &ws_id,
            &owner.welcome().session_id,
            &prompt_entry_id,
            "p-prism-1",
            vec!["prism-solar".into()],
            None,
            None,
            false,
        )
        .unwrap();
    let after_prompt_click = agent
        .post_entry("main", "Published Solar Flare!", vec![], vec![])
        .await;
    assert!(
        after_prompt_click.is_ok(),
        "human prompt answer (even without appended text) must reset loop breaker: {after_prompt_click:?}"
    );

    // 4. Built-in Vision Designer shared off-screen dry-run validator catches invalid custom tags
    //    without mutating the live workspace, and passes valid custom/prism scenes.
    let bad = store
        .dry_run_verify_pc_text(
            &ws_id,
            "prism.pc",
            "target custom/prism\npublic component Scene {\n  render BogusNode {}\n}\n",
        )
        .unwrap();
    assert_eq!(bad["ok"], false, "invalid custom/prism tag must fail off-screen verify");
    assert!(
        store.read_workspace_doc(&ws_id, "pc/prism.pc").unwrap().is_none(),
        "dry_run_verify_pc_text must never mutate live workspace"
    );

    let good = store
        .dry_run_verify_pc_text(
            &ws_id,
            "prism.pc",
            "target custom/prism\npublic component Scene {\n  render Beam(hue: \"#fcd34d\", intensity: 0.9)\n}\n",
        )
        .unwrap();
    assert_eq!(good["ok"], true, "valid custom/prism scene must pass off-screen verify: {good}");

    // 5. Built-in Vision Designer `post_room_message_with_blocks` & `brief_session` surface
    //    structured Prompt blocks, active `doodleStrokes`, and discovered `pipelines`.
    let built_in_prompt = store
        .post_room_message_with_blocks(
            &ws_id,
            "main",
            Actor::new("agent:designer", ParticipantKind::Agent, "Dotwork Designer"),
            "Choose next look:".into(),
            None,
            None,
            vec![],
            vec![],
            vec![MessageBlock::Prompt {
                prompt_id: "p-builtin-1".into(),
                kind: PromptKind::SingleSelect,
                question: "Built-in Designer Prompt?".into(),
                subtitle: None,
                multi_select: false,
                options: vec![PromptOption {
                    id: "opt-a".into(),
                    label: "Option A".into(),
                    detail: None,
                    swatch: None,
                    palette: vec![],
                    blob: None,
                }],
                slider: None,
                allow_custom: false,
                default_ids: vec![],
                answer: None,
                superseded: false,
            }],
        )
        .unwrap();
    assert_eq!(built_in_prompt.blocks.len(), 1);
    let answered_builtin = owner
        .answer_prompt(&built_in_prompt.id, "p-builtin-1", vec!["opt-a".into()], None, None)
        .await;
    assert!(
        answered_builtin.is_ok(),
        "owner must be able to answer Prompt blocks posted by built-in Vision Designer"
    );

    let (brief, _) = store.brief_session(&ws_id, None, Some(4_000)).unwrap();
    assert_eq!(
        brief["doodleStrokes"].as_array().map(|a| a.len()),
        Some(1),
        "brief_session must include active doodleStrokes"
    );
    assert!(
        brief["pipelines"]
            .as_array()
            .is_some_and(|arr| arr.iter().any(|p| p["targetId"] == "custom/prism")),
        "brief_session must include discovered custom/prism EnginePipelineSpec"
    );

    owner.close();
    agent.close();
}

/// L21 — Real HTTP `/mcp` + WebSocket `/channel` Multi-Window Stream Isolation E2E:
/// Verifies every edge case end-to-end over live TCP sockets:
/// 1. Two independent MCP sessions calling `initialize` get distinct `Mcp-Session-Id`s and
///    distinct opaque `windowId`s (`win_*`) embedded in `studioUrl` (never leaking raw session IDs).
/// 2. Studio Tab A (`?window=win_a`) and Studio Tab B (`?window=win_b`, opened later) stay
///    strictly isolated: Chat A steers ONLY Tab A, Chat B steers ONLY Tab B.
/// 3. Closing Tab A immediately puts it in `Suspended` -> Chat A fails closed (`no_matching_window`)
///    and NEVER hijacks Tab B; reopening Tab A with `?window=win_a` restores steering immediately.
/// 4. Manual tabs without `?window=` (`windowBound: false`, per-tab `tab_*` IDs):
///    - 1 manual tab -> steered cleanly.
///    - 2 manual tabs -> fails closed (`ambiguous_target_window`) rather than hijacking a random tab.
///    - Following Chat A in Manual Tab 1 (`presence.follow`) while designing in Manual Tab 2 ->
///      Chat A steers ONLY Manual Tab 1!
/// 5. Explicit `X-Dotwork-Window` header pairs directly with a Studio tab opened with that `?window=`.
#[tokio::test]
async fn l21_multi_window_stream_isolation_e2e_over_http_mcp_and_ws_channel() {
    use dotwork_server::channel_client::{ChannelClient, ChannelClientConfig, ChannelServerEvent};

    let (store, ws_id, _tmp) = make_multi_file_store();
    let host = spawn_test_server(store.clone()).await;
    let base_http = format!("http://{host}");
    let mcp_url = format!("{base_http}/mcp");
    let http = reqwest::Client::new();

    // Helper: initialize an MCP HTTP client and return its server-issued `Mcp-Session-Id`.
    let init_mcp = |client_name: &str| {
        let http = http.clone();
        let mcp_url = mcp_url.clone();
        let name = client_name.to_string();
        async move {
            let resp = http
                .post(&mcp_url)
                .json(&json!({
                    "jsonrpc": "2.0",
                    "id": 1,
                    "method": "initialize",
                    "params": {
                        "protocolVersion": "2025-03-26",
                        "capabilities": {},
                        "clientInfo": { "name": name, "version": "1.0" }
                    }
                }))
                .send()
                .await
                .unwrap();
            assert!(resp.status().is_success());
            let sid = resp
                .headers()
                .get("mcp-session-id")
                .expect("server must mint Mcp-Session-Id on initialize")
                .to_str()
                .unwrap()
                .to_string();
            let _body: Value = resp.json().await.unwrap();
            sid
        }
    };

    let call_tool = |mcp_sid: &str, extra_win: Option<&str>, tool: &str, args: Value| {
        let http = http.clone();
        let mcp_url = mcp_url.clone();
        let sid = mcp_sid.to_string();
        let win = extra_win.map(str::to_string);
        let tool = tool.to_string();
        async move {
            let mut req = http.post(&mcp_url).header("Mcp-Session-Id", &sid);
            if let Some(w) = win {
                req = req.header("X-Dotwork-Window", w);
            }
            let resp = req
                .json(&json!({
                    "jsonrpc": "2.0",
                    "id": 2,
                    "method": "tools/call",
                    "params": { "name": tool, "arguments": args }
                }))
                .send()
                .await
                .unwrap();
            assert!(resp.status().is_success());
            let body: Value = resp.json().await.unwrap();
            let txt = body["result"]["content"][0]["text"]
                .as_str()
                .expect("tool reply text");
            serde_json::from_str::<Value>(txt).expect("tool JSON payload")
        }
    };

    // 1. Two independent Antigravity sessions initialize and open the SAME workspace.
    let mcp_a = init_mcp("Antigravity Chat A").await;
    let mcp_b = init_mcp("Antigravity Chat B").await;
    assert_ne!(mcp_a, mcp_b, "distinct MCP sessions must get distinct Mcp-Session-Ids");

    let open_a = call_tool(&mcp_a, None, "session_open", json!({ "sessionId": ws_id })).await;
    let open_b = call_tool(&mcp_b, None, "session_open", json!({ "sessionId": ws_id })).await;
    let win_a = open_a["windowId"].as_str().expect("Chat A windowId").to_string();
    let win_b = open_b["windowId"].as_str().expect("Chat B windowId").to_string();
    assert_ne!(win_a, win_b, "Chat A and Chat B must get distinct windowIds");
    assert!(!win_a.contains(&mcp_a), "windowId must be opaque, never leaking Mcp-Session-Id");
    assert!(open_a["studioUrl"].as_str().unwrap().contains(&format!("window={win_a}")));
    assert!(open_b["studioUrl"].as_str().unwrap().contains(&format!("window={win_b}")));

    let connect_studio = |label: &str, win_id: &str, bound: bool| {
        let base_http = base_http.clone();
        let ws_id = ws_id.clone();
        let label = label.to_string();
        let win_id = win_id.to_string();
        async move {
            let mut cfg = ChannelClientConfig::new(&base_http, &ws_id, label);
            cfg.capabilities = vec!["ui".into(), "followable".into(), "presence".into()];
            cfg.window_id = Some(win_id);
            cfg.window_bound = bound;
            ChannelClient::connect(cfg).await.unwrap()
        }
    };

    // 2. Open Studio Tab A (?window=win_a) and later Studio Tab B (?window=win_b).
    let tab_a = connect_studio("Studio A", &win_a, true).await;
    tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    let tab_b = connect_studio("Studio B", &win_b, true).await;
    let tab_a_sid = tab_a.welcome().session_id.clone();
    let tab_b_sid = tab_b.welcome().session_id.clone();

    // Tab A is viewing `header.pc` (selected `Hero`); Tab B later sends `presence_update` (like
    // real Studio's `syncContext`) on `tokens.pc` (`Accent`), which updates global `s.focus`.
    let _ = store.update_presence(
        &ws_id,
        dotwork_server::observe::ParticipantPresence {
            id: tab_a_sid.clone(),
            connection_id: None,
            kind: dotwork_server::observe::ParticipantKind::Human,
            name: "Studio A".into(),
            focus: Some(dotwork_server::observe::StudioFocus {
                active_pc_path: Some("header.pc".into()),
                selected_entity_id: Some("Hero".into()),
                selected_layer_id: Some("Hero".into()),
                ..Default::default()
            }),
            activity: None,
            updated_at_ms: 1000,
            ttl_ms: None,
        },
        None,
    );
    let _ = store.update_presence(
        &ws_id,
        dotwork_server::observe::ParticipantPresence {
            id: tab_b_sid.clone(),
            connection_id: None,
            kind: dotwork_server::observe::ParticipantKind::Human,
            name: "Studio B".into(),
            focus: Some(dotwork_server::observe::StudioFocus {
                active_pc_path: Some("tokens.pc".into()),
                selected_entity_id: Some("Accent".into()),
                selected_layer_id: Some("Accent".into()),
                ..Default::default()
            }),
            activity: None,
            updated_at_ms: 2000,
            ttl_ms: None,
        },
        None,
    );

    // Chat A `session_observe(includeImage: false)` MUST see Tab A's file/selection & `?window=win_a`, NOT Tab B's!
    let obs_a = call_tool(
        &mcp_a,
        None,
        "session_observe",
        json!({ "sessionId": ws_id, "includeImage": false }),
    )
    .await;
    assert_eq!(obs_a["windowId"].as_str(), Some(win_a.as_str()));
    assert!(obs_a["studioUrl"].as_str().unwrap().contains(&format!("window={win_a}")));
    assert_eq!(obs_a["focus"]["activePcPath"].as_str(), Some("header.pc"));
    assert_eq!(obs_a["focus"]["selectedEntityId"].as_str(), Some("Hero"));

    // Chat B `session_observe(includeImage: false)` MUST see Tab B's file/selection & `?window=win_b`!
    let obs_b = call_tool(
        &mcp_b,
        None,
        "session_observe",
        json!({ "sessionId": ws_id, "includeImage": false }),
    )
    .await;
    assert_eq!(obs_b["windowId"].as_str(), Some(win_b.as_str()));
    assert_eq!(obs_b["focus"]["activePcPath"].as_str(), Some("tokens.pc"));
    assert_eq!(obs_b["focus"]["selectedEntityId"].as_str(), Some("Accent"));

    // Chat A Show -> steers ONLY Tab A (even though Tab B joined & updated presence later!).
    let sel_a = call_tool(
        &mcp_a,
        None,
        "session_select",
        json!({ "sessionId": ws_id, "targetId": "Hero", "focusUser": true }),
    )
    .await;
    assert_eq!(sel_a["intent"].as_str(), Some("show"));
    assert_eq!(sel_a["targetSessionId"].as_str(), Some(tab_a_sid.as_str()));
    assert!(sel_a["focusUrl"].as_str().unwrap().contains(&format!("window={win_a}")));

    // Confirm Tab A receives the live volatile pointer frame targeting tab_a_sid.
    let mut saw_pointer_for_a = false;
    let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(2);
    while tokio::time::Instant::now() < deadline {
        if let Ok(Some(ev)) =
            tokio::time::timeout(std::time::Duration::from_millis(300), tab_a.recv_event()).await
        {
            if let ChannelServerEvent::VolatileFeed { event_type, payload, .. } = ev {
                if event_type == "presence_volatile"
                    && payload["frame"]["pointer"]["targetSessionId"].as_str() == Some(&tab_a_sid)
                {
                    saw_pointer_for_a = true;
                    break;
                }
            }
        }
    }
    assert!(saw_pointer_for_a, "Tab A must receive volatile Show pointer directed at Tab A");

    // Chat B Show -> steers ONLY Tab B.
    let sel_b = call_tool(
        &mcp_b,
        None,
        "session_select",
        json!({ "sessionId": ws_id, "targetId": "Header", "focusUser": true }),
    )
    .await;
    assert_eq!(sel_b["intent"].as_str(), Some("show"));
    assert_eq!(sel_b["targetSessionId"].as_str(), Some(tab_b_sid.as_str()));

    // 3. Close Tab A -> Chat A fails closed IMMEDIATELY (never hijacks Tab B!).
    tab_a.close();
    // Wait briefly for server WS disconnect handler to mark Tab A Suspended.
    let mut downgraded = Value::Null;
    for _ in 0..20 {
        tokio::time::sleep(std::time::Duration::from_millis(35)).await;
        downgraded = call_tool(
            &mcp_a,
            None,
            "session_select",
            json!({ "sessionId": ws_id, "targetId": "Hero", "focusUser": true }),
        )
        .await;
        if downgraded["downgradedReason"].as_str() == Some("no_matching_window") {
            break;
        }
    }
    assert_eq!(downgraded["intent"].as_str(), Some("ambient"));
    assert_eq!(downgraded["downgradedReason"].as_str(), Some("no_matching_window"));
    assert!(downgraded["targetSessionId"].is_null());

    // Reopen Tab A with the SAME `?window=win_a` -> Chat A steers Tab A again immediately!
    let tab_a2 = connect_studio("Studio A Reopened", &win_a, true).await;
    let tab_a2_sid = tab_a2.welcome().session_id.clone();
    let sel_a2 = call_tool(
        &mcp_a,
        None,
        "session_select",
        json!({ "sessionId": ws_id, "targetId": "Hero", "focusUser": true }),
    )
    .await;
    assert_eq!(sel_a2["intent"].as_str(), Some("show"));
    assert_eq!(sel_a2["targetSessionId"].as_str(), Some(tab_a2_sid.as_str()));

    // 4. Manual tabs (no `?window=`, `windowBound: false`):
    tab_a2.close();
    tokio::time::sleep(std::time::Duration::from_millis(80)).await;

    // 4a. Single manual Tab M1 (while Tab B is bound to Chat B) -> Chat A steers M1 cleanly.
    let tab_m1 = connect_studio("Manual Tab 1", "tab_manual_1", false).await;
    let tab_m1_sid = tab_m1.welcome().session_id.clone();
    let sel_m1 = call_tool(
        &mcp_a,
        None,
        "session_select",
        json!({ "sessionId": ws_id, "targetId": "Hero", "focusUser": true }),
    )
    .await;
    assert_eq!(sel_m1["intent"].as_str(), Some("show"));
    assert_eq!(sel_m1["targetSessionId"].as_str(), Some(tab_m1_sid.as_str()));

    // 4b. Open a 2nd manual Tab M2 -> Chat A MUST fail closed (`ambiguous_target_window`).
    let tab_m2 = connect_studio("Manual Tab 2", "tab_manual_2", false).await;
    let sel_ambig = call_tool(
        &mcp_a,
        None,
        "session_select",
        json!({ "sessionId": ws_id, "targetId": "Hero", "focusUser": true }),
    )
    .await;
    assert_eq!(sel_ambig["intent"].as_str(), Some("ambient"));
    assert_eq!(sel_ambig["downgradedReason"].as_str(), Some("ambiguous_target_window"));
    assert!(sel_ambig["targetSessionId"].is_null());

    // 4c. Tab M1 explicitly follows Chat A via `presence.follow` while user designs in Tab M2 ->
    //     Chat A now unambiguously steers ONLY Tab M1!
    let chat_a_sid = store
        .list_channel_roster(&ws_id)
        .unwrap()
        .into_iter()
        .find(|s| s.window_id.as_deref() == Some(win_a.as_str()) && s.principal.is_delegated())
        .expect("Chat A channel session in roster")
        .session_id;
    tab_m1.set_following(Some(&chat_a_sid)).await.unwrap();
    let sel_follow = call_tool(
        &mcp_a,
        None,
        "session_select",
        json!({ "sessionId": ws_id, "targetId": "Hero", "focusUser": true }),
    )
    .await;
    assert_eq!(sel_follow["intent"].as_str(), Some("show"));
    assert_eq!(sel_follow["targetSessionId"].as_str(), Some(tab_m1_sid.as_str()));

    // 5. Explicit `X-Dotwork-Window` header override pairs deterministically with a matching tab.
    let mcp_c = init_mcp("Antigravity Chat C").await;
    let tab_c = connect_studio("Studio C", "custom_win_42", true).await;
    let tab_c_sid = tab_c.welcome().session_id.clone();
    let sel_c = call_tool(
        &mcp_c,
        Some("custom_win_42"),
        "session_select",
        json!({ "sessionId": ws_id, "targetId": "Hero", "focusUser": true }),
    )
    .await;
    assert_eq!(sel_c["intent"].as_str(), Some("show"));
    assert_eq!(sel_c["targetSessionId"].as_str(), Some(tab_c_sid.as_str()));
    assert_eq!(sel_c["windowId"].as_str(), Some("custom_win_42"));

    tab_b.close();
    tab_m1.close();
    tab_m2.close();
    tab_c.close();
}

/// L22 — Headless Agent Isolation & Edge-Case Pressure Test:
/// Proves headless agents (CI, CLI, background chats with 0 matching windows) work cleanly AND
/// NEVER borrow another agent's bound window for focus observation, live canvas capture, or steering:
/// 1. 0 Studio windows open: `session_open`, `session_brief`, `session_observe`, `session_select`,
///    `session_point`, and `session_mutate` all succeed cleanly with `liveStudioAttached: false`
///    and valid `&window=` URLs.
/// 2. Headless Chat A while Bound Tab B (`win_b`) IS open with live capture attached on `tokens.pc`:
///    - Chat A `session_observe(includeImage: true)` sees `liveStudioAttached: false`, does NOT leak
///      Tab B's `tokens.pc` focus, and NEVER dispatches a `capture_request` to Tab B.
///    - Chat B `session_observe(includeImage: true)` sees `liveStudioAttached: true`, `tokens.pc`,
///      and captures directly from Tab B (`imageSource: "live-studio"`).
/// 3. Headless Chat A with 1 manual unclaimed tab -> cleanly observes it; with 2 manual tabs ->
///    fails closed on both steering (`ambiguous_target_window`) and observation (`liveStudioAttached: false`).
#[tokio::test]
async fn l22_headless_agent_isolation_never_borrows_other_bound_windows_or_crashes() {
    use dotwork_server::channel_client::{ChannelClient, ChannelClientConfig};
    use dotwork_server::observe::{ParticipantKind, ParticipantPresence, StudioFocus};

    let (store, ws_id, _tmp) = make_multi_file_store();
    let host = spawn_test_server(store.clone()).await;
    let base_http = format!("http://{host}");
    let mcp_url = format!("{base_http}/mcp");
    let http = reqwest::Client::new();

    let init_mcp = |name: &str| {
        let http = http.clone();
        let mcp_url = mcp_url.clone();
        let name = name.to_string();
        async move {
            let resp = http
                .post(&mcp_url)
                .json(&json!({
                    "jsonrpc": "2.0",
                    "id": 1,
                    "method": "initialize",
                    "params": {
                        "protocolVersion": "2025-03-26",
                        "capabilities": {},
                        "clientInfo": { "name": name, "version": "1.0" }
                    }
                }))
                .send()
                .await
                .unwrap();
            assert!(resp.status().is_success());
            resp.headers()
                .get("mcp-session-id")
                .unwrap()
                .to_str()
                .unwrap()
                .to_string()
        }
    };

    let call_tool = |mcp_sid: &str, tool: &str, args: Value| {
        let http = http.clone();
        let mcp_url = mcp_url.clone();
        let sid = mcp_sid.to_string();
        let tool = tool.to_string();
        async move {
            let resp = http
                .post(&mcp_url)
                .header("Mcp-Session-Id", &sid)
                .json(&json!({
                    "jsonrpc": "2.0",
                    "id": 2,
                    "method": "tools/call",
                    "params": { "name": tool, "arguments": args }
                }))
                .send()
                .await
                .unwrap();
            assert!(resp.status().is_success());
            let body: Value = resp.json().await.unwrap();
            assert_eq!(body["result"]["isError"], json!(false), "tool {tool} failed: {body}");
            let txt = body["result"]["content"][0]["text"].as_str().unwrap();
            serde_json::from_str::<Value>(txt).unwrap()
        }
    };

    // 1. Pure headless (0 Studio windows open): every core MCP tool succeeds cleanly.
    let mcp_a = init_mcp("Headless Chat A").await;
    let mcp_b = init_mcp("Live Chat B").await;

    let open_a = call_tool(&mcp_a, "session_open", json!({ "sessionId": ws_id })).await;
    let open_b = call_tool(&mcp_b, "session_open", json!({ "sessionId": ws_id })).await;
    let win_a = open_a["windowId"].as_str().unwrap().to_string();
    let win_b = open_b["windowId"].as_str().unwrap().to_string();
    assert_ne!(win_a, win_b);

    let brief_headless = call_tool(
        &mcp_a,
        "session_brief",
        json!({ "sessionId": ws_id, "includeImage": true }),
    )
    .await;
    assert_eq!(brief_headless["windowId"].as_str(), Some(win_a.as_str()));
    assert!(brief_headless["studioUrl"].as_str().unwrap().contains(&format!("window={win_a}")));

    let obs_headless = call_tool(
        &mcp_a,
        "session_observe",
        json!({ "sessionId": ws_id, "includeImage": true }),
    )
    .await;
    assert_eq!(obs_headless["liveStudioAttached"], json!(false));
    assert_eq!(obs_headless["windowId"].as_str(), Some(win_a.as_str()));

    let sel_headless = call_tool(
        &mcp_a,
        "session_select",
        json!({ "sessionId": ws_id, "targetId": "Hero", "focusUser": true }),
    )
    .await;
    assert_eq!(sel_headless["liveTargetWindows"], json!(0));
    assert_eq!(sel_headless["intent"].as_str(), Some("ambient"));
    assert!(sel_headless["focusUrl"].as_str().unwrap().contains(&format!("window={win_a}")));

    let pt_headless = call_tool(
        &mcp_a,
        "session_point",
        json!({
            "sessionId": ws_id,
            "intent": "show",
            "stops": [{ "target": { "kind": "node", "file": "header.pc", "id": "Hero" } }]
        }),
    )
    .await;
    assert_eq!(pt_headless["liveTargetWindows"], json!(0));
    assert_eq!(pt_headless["intent"].as_str(), Some("ambient"));
    assert!(pt_headless["focusUrl"].as_str().unwrap().contains(&format!("window={win_a}")));

    // 2. Now Bound Tab B (`?window=win_b`) connects, reports focus on `tokens.pc`, and has a live capture socket.
    let mut cfg_b = ChannelClientConfig::new(&base_http, &ws_id, "Studio B");
    cfg_b.capabilities = vec!["ui".into(), "followable".into(), "presence".into()];
    cfg_b.window_id = Some(win_b.clone());
    cfg_b.window_bound = true;
    let tab_b = ChannelClient::connect(cfg_b).await.unwrap();
    let tab_b_sid = tab_b.welcome().session_id.clone();

    // Critical late-join race guard: Tab B joining right after headless Chat A's Show MUST NOT
    // see any lingering `Show` pointer targeting `p:local-owner` in `welcome.roster`!
    assert!(
        tab_b.welcome().roster.iter().all(|p| {
            p.presence
                .as_ref()
                .and_then(|pr| pr.pointer.as_ref())
                .is_none_or(|ptr| ptr.intent != dotwork_server::channel::PointerIntent::Show)
        }),
        "late-joining Tab B must never inherit a lingering Show pointer from headless Chat A"
    );

    // Publish Tab B's focus on `tokens.pc` (`Accent`), which also updates legacy global `s.focus`.
    let _ = store.update_presence(
        &ws_id,
        ParticipantPresence {
            id: tab_b_sid.clone(),
            connection_id: None,
            kind: ParticipantKind::Human,
            name: "Studio B".into(),
            focus: Some(StudioFocus {
                active_pc_path: Some("tokens.pc".into()),
                selected_entity_id: Some("Accent".into()),
                selected_layer_id: Some("Accent".into()),
                ..Default::default()
            }),
            activity: None,
            updated_at_ms: 1000,
            ttl_ms: None,
        },
        None,
    );

    // Attach an explicit live capture receiver for Tab B's exact `session_id` to detect any leaked capture.
    let mut cap_rx_b = store.live_bridge().attach_client(&ws_id, &tab_b_sid);

    // Headless Chat A calls `session_observe(includeImage: true)` ->
    // MUST NOT see Tab B as attached, MUST NOT leak Tab B's `tokens.pc` focus, and MUST NOT trigger Tab B capture!
    let obs_a_while_b_open = call_tool(
        &mcp_a,
        "session_observe",
        json!({ "sessionId": ws_id, "includeImage": true }),
    )
    .await;
    assert_eq!(
        obs_a_while_b_open["liveStudioAttached"],
        json!(false),
        "headless Chat A must NOT see Chat B's bound window as its own attached Studio"
    );
    assert!(
        obs_a_while_b_open["focus"]["activePcPath"].is_null(),
        "headless Chat A must NOT inherit Tab B's bound activePcPath"
    );
    assert!(
        cap_rx_b.try_recv().is_err(),
        "headless Chat A capture MUST NEVER hit Tab B's bound canvas"
    );

    // Meanwhile, Chat B (`win_b`) calling `session_observe(includeImage: true)` DOES hit Tab B's capture!
    let bridge_clone = store.live_bridge().clone();
    let responder_b = tokio::spawn(async move {
        let req = cap_rx_b.recv().await.expect("Tab B receives Chat B capture");
        bridge_clone.resolve(
            &req.request_id,
            Ok(vec![dotwork_server::filmstrip::CapturedFrame {
                label: "tab-b-canvas".into(),
                png_bytes: vec![0x89, 0x50, 0x4E, 0x47],
            }]),
        );
    });
    let obs_b = call_tool(
        &mcp_b,
        "session_observe",
        json!({ "sessionId": ws_id, "includeImage": true }),
    )
    .await;
    responder_b.await.unwrap();
    assert_eq!(obs_b["liveStudioAttached"], json!(true));
    assert_eq!(obs_b["imageSource"].as_str(), Some("live-studio"));
    assert_eq!(obs_b["focus"]["activePcPath"].as_str(), Some("tokens.pc"));

    // 3. Open 1 manual unclaimed tab M1 (`windowBound: false`, `can_render_capture: true`) -> Chat A cleanly observes M1.
    let mut cfg_m1 = ChannelClientConfig::new(&base_http, &ws_id, "Manual Tab 1");
    cfg_m1.capabilities = vec!["ui".into(), "stage".into(), "presence".into()];
    cfg_m1.features.can_render_capture = true;
    cfg_m1.window_id = Some("tab_m1".into());
    cfg_m1.window_bound = false;
    let tab_m1 = ChannelClient::connect(cfg_m1).await.unwrap();
    let tab_m1_sid = tab_m1.welcome().session_id.clone();
    let _ = store.update_presence(
        &ws_id,
        ParticipantPresence {
            id: tab_m1_sid.clone(),
            connection_id: None,
            kind: ParticipantKind::Human,
            name: "Manual Tab 1".into(),
            focus: Some(StudioFocus {
                active_pc_path: Some("header.pc".into()),
                selected_entity_id: Some("Hero".into()),
                selected_layer_id: Some("Hero".into()),
                ..Default::default()
            }),
            activity: None,
            updated_at_ms: 2000,
            ttl_ms: None,
        },
        None,
    );
    let obs_a_m1 = call_tool(
        &mcp_a,
        "session_observe",
        json!({ "sessionId": ws_id, "includeImage": false }),
    )
    .await;
    assert_eq!(obs_a_m1["liveStudioAttached"], json!(true));
    assert_eq!(obs_a_m1["focus"]["activePcPath"].as_str(), Some("header.pc"));

    // 4. Open 2nd manual unclaimed tab M2 -> Chat A fails closed on BOTH observation & steering.
    let mut cfg_m2 = ChannelClientConfig::new(&base_http, &ws_id, "Manual Tab 2");
    cfg_m2.capabilities = vec!["ui".into(), "presence".into()];
    cfg_m2.window_id = Some("tab_m2".into());
    cfg_m2.window_bound = false;
    let tab_m2 = ChannelClient::connect(cfg_m2).await.unwrap();

    let obs_a_ambig = call_tool(
        &mcp_a,
        "session_observe",
        json!({ "sessionId": ws_id, "includeImage": false }),
    )
    .await;
    assert_eq!(obs_a_ambig["liveStudioAttached"], json!(false));
    assert!(obs_a_ambig["focus"]["activePcPath"].is_null());

    let sel_a_ambig = call_tool(
        &mcp_a,
        "session_select",
        json!({ "sessionId": ws_id, "targetId": "Hero", "focusUser": true }),
    )
    .await;
    assert_eq!(sel_a_ambig["intent"].as_str(), Some("ambient"));
    assert_eq!(sel_a_ambig["downgradedReason"].as_str(), Some("ambiguous_target_window"));

    tab_b.close();
    tab_m1.close();
    tab_m2.close();
}

#[test]
fn ai_dry_run_blocks_overlapping_canvas_frames_and_brief_exposes_next_frame_origin() {
    let (store, ws_id, _tmp) = make_multi_file_store();

    // 1. Overlapping `@frame(...)` artboards fail AI off-screen verification (`ok: false`)
    //    with exact `suggestedFrame` coordinates so the AI self-corrects before publishing live.
    let overlapping_pc = r#"target html

/**
 * @frame(x: 40, y: 40, width: 400, height: 300)
 */
public component HeroA {
  render div root {
    text "Hero A"
  }
}

/**
 * @frame(x: 40, y: 40, width: 400, height: 300)
 */
public component HeroB {
  render div root {
    text "Hero B"
  }
}
"#;
    let bad = store
        .dry_run_verify_pc_text(&ws_id, "header.pc", overlapping_pc)
        .expect("dry_run_verify_pc_text");
    assert_eq!(
        bad["ok"], false,
        "overlapping frames must block AI dry-run verification: {bad:#}"
    );
    let overlap_diag = bad["diagnostics"]
        .as_array()
        .expect("diagnostics array")
        .iter()
        .find(|d| d["ruleId"].as_str() == Some("no-overlapping-frames"))
        .unwrap_or_else(|| panic!("expected no-overlapping-frames diagnostic, got: {bad:#}"));
    assert_eq!(overlap_diag["severity"].as_str(), Some("error"));
    assert_eq!(
        overlap_diag["fixContext"]["suggestedFrame"]["x"].as_f64(),
        Some(488.0)
    );
    assert_eq!(
        overlap_diag["fixContext"]["suggestedFrame"]["y"].as_f64(),
        Some(40.0)
    );

    // 2. Moving HeroB to the suggested non-overlapping slot passes cleanly!
    let clean_pc = overlapping_pc.replace(
        "/**\n * @frame(x: 40, y: 40, width: 400, height: 300)\n */\npublic component HeroB",
        "/**\n * @frame(x: 488, y: 40, width: 400, height: 300)\n */\npublic component HeroB",
    );
    let good = store
        .dry_run_verify_pc_text(&ws_id, "header.pc", &clean_pc)
        .expect("dry_run_verify_pc_text");
    assert_eq!(
        good["ok"], true,
        "non-overlapping frames must pass AI dry-run verification: {good:#}"
    );

    // 3. After writing the clean framed file, `brief_session` surfaces `canvasFrames`
    //    and a guaranteed-clear `nextFrameOrigin` right in Step 0!
    store
        .write_pc_file(&ws_id, "header.pc", &clean_pc, "test")
        .expect("write clean header.pc");
    let (brief, _) = store
        .brief_session(&ws_id, None, Some(4_000))
        .expect("brief_session");
    let frames = brief["canvasFrames"]
        .as_array()
        .expect("canvasFrames in brief");
    assert_eq!(frames.len(), 2, "expected 2 canvasFrames: {brief:#}");
    assert_eq!(brief["nextFrameOrigin"]["x"].as_f64(), Some(936.0));
    assert_eq!(brief["nextFrameOrigin"]["y"].as_f64(), Some(40.0));
}

#[tokio::test]
async fn s1_safe_three_way_disk_merge_preserves_studio_edit_and_respects_revert_and_l7_git_head() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let root = tmp.path();
    std::fs::create_dir_all(root.join(".git")).unwrap();
    std::fs::write(root.join(".git/HEAD"), "ref: refs/heads/main\n").unwrap();
    std::fs::create_dir_all(root.join("pc")).unwrap();

    let v1 = r#"target html

public component HeroCard {
  render div card {
    style {
      padding: 16px
      background: #101218
    }
    text title "Initial Title"
  }
}
"#;
    std::fs::write(root.join("pc/app.pc"), v1).unwrap();

    let store = SessionStore::new(
        dotwork_server::designer::LlmDesignerProvider::from_env(),
        dotwork_server::vision::AutoVisionProvider::disabled(),
        false,
    );
    let (ws_id, _, _) = store
        .open_session(OpenSessionInput {
            source_path: Some(root.join("pc/app.pc")),
            ..Default::default()
        })
        .expect("open session");

    // 1. Human drags/edits `padding: 28px` in Studio -> commits V2 and flushes V2 to disk.
    let v2 = v1.replace("padding: 16px", "padding: 28px");
    let human = dotwork_server::Actor::new(
        "human:craig",
        dotwork_server::ParticipantKind::Human,
        "Craig",
    );
    store
        .reconcile_batch(
            &ws_id,
            human,
            "Studio drag padding",
            None,
            vec![StateOp::PcReplace {
                path: "app.pc".to_string(),
                content: v2.clone(),
            }],
            dotwork_server::ConflictPolicy::LastWriteWins,
        )
        .expect("studio commit V2");
    assert!(
        std::fs::read_to_string(root.join("pc/app.pc"))
            .unwrap()
            .contains("padding: 28px"),
        "Studio must flush V2 to disk"
    );

    // 2A. M23 (P0.4): Unattributed external disk save (no proven base hash!) where an editor
    //     read V2, intentionally reverted `padding` back to `16px`, AND changed `title`:
    //     Dotwork MUST NOT guess V1 as base or silently overwrite the editor's intentional `16px`!
    let intentional_revert_plus_edit = v1.replace("\"Initial Title\"", "\"Intentional Edit\"");
    std::fs::write(root.join("pc/app.pc"), &intentional_revert_plus_edit).unwrap();
    let unattributed_outcome = store
        .ingest_disk_pc_change(&ws_id, "app.pc", &intentional_revert_plus_edit, false)
        .expect("ingest unattributed disk edit");
    assert!(
        !unattributed_outcome.merged_with_studio_head,
        "P0.4: unattributed disk save without proven base must NEVER silently infer a 3-way merge!"
    );
    assert!(
        std::fs::read_to_string(root.join("pc/app.pc"))
            .unwrap()
            .contains("padding: 16px"),
        "P0.4: intentional external revert of padding to 16px must survive intact on disk!"
    );

    // Re-apply V2 (`padding: 28px`, `"Initial Title"`) from V1 to test proven-base cooperating S1:
    let v1_sha = dotwork_server::dotproj::sha256_hex(v1.as_bytes());
    let human_reset = dotwork_server::Actor::new(
        "human:craig",
        dotwork_server::ParticipantKind::Human,
        "Craig",
    );
    store
        .reconcile_batch(
            &ws_id,
            human_reset.clone(),
            "Reset to V1",
            None,
            vec![StateOp::PcReplace {
                path: "app.pc".to_string(),
                content: v1.to_string(),
            }],
            dotwork_server::ConflictPolicy::LastWriteWins,
        )
        .expect("reset to V1");
    store
        .reconcile_batch(
            &ws_id,
            human_reset,
            "Studio drag padding",
            None,
            vec![StateOp::PcReplace {
                path: "app.pc".to_string(),
                content: v2.clone(),
            }],
            dotwork_server::ConflictPolicy::LastWriteWins,
        )
        .expect("studio commit V2");

    // 2B. Proven-base S1 Race: Cooperating agent explicitly proves it edited from `v1_sha` and
    //     edited `title` text -> safe 3-way merge preserves BOTH `padding: 28px` and
    //     `"Updated By Agent"` AND writes merged result back to disk!
    let v1_agent = v1.replace("\"Initial Title\"", "\"Updated By Agent\"");
    std::fs::write(root.join("pc/app.pc"), &v1_agent).unwrap();
    let outcome = store
        .ingest_disk_pc_change_with_base(&ws_id, "app.pc", &v1_agent, false, Some(&v1_sha))
        .expect("ingest proven-base stale disk edit");
    assert!(
        outcome.merged_with_studio_head,
        "proven-base concurrent disk edit must trigger safe 3-way merge with Studio HEAD"
    );
    assert!(!outcome.epoch_bumped);

    let in_mem = store.read_pc_file(&ws_id, "app.pc").unwrap().unwrap();
    let on_disk = std::fs::read_to_string(root.join("pc/app.pc")).unwrap();
    for (label, text) in [("memory", &in_mem), ("disk", &on_disk)] {
        assert!(
            text.contains("28px"),
            "{label} lost human Studio padding edit: {text}"
        );
        assert!(
            text.contains("Updated By Agent"),
            "{label} lost agent disk text edit: {text}"
        );
    }

    // 3. M21 (P0-1): Same-property external collision (even with proven base!) MUST NOT silently
    //    overwrite disk with left-winning Studio HEAD! Studio sets padding: 40px, external IDE
    //    sets padding: 20px -> disk's 20px MUST be preserved (zero silent clobber!) and epoch bumps!
    let merged_base_sha = dotwork_server::dotproj::sha256_hex(in_mem.as_bytes());
    let studio_pad_40 = in_mem.replace("padding: 28px", "padding: 40px");
    let human2 = dotwork_server::Actor::new("human:craig", dotwork_server::ParticipantKind::Human, "Craig");
    store
        .reconcile_batch(
            &ws_id,
            human2,
            "Studio padding 40px",
            None,
            vec![StateOp::PcReplace {
                path: "app.pc".to_string(),
                content: studio_pad_40.clone(),
            }],
            dotwork_server::ConflictPolicy::LastWriteWins,
        )
        .expect("studio commit padding 40px");
    let ide_pad_20 = in_mem.replace("padding: 28px", "padding: 20px");
    std::fs::write(root.join("pc/app.pc"), &ide_pad_20).unwrap();
    let collision_outcome = store
        .ingest_disk_pc_change_with_base(
            &ws_id,
            "app.pc",
            &ide_pad_20,
            false,
            Some(&merged_base_sha),
        )
        .expect("ingest same-property collision");
    assert!(
        !collision_outcome.merged_with_studio_head,
        "P0-1: same-property collision must NOT silently left-win overwrite external disk edit!"
    );
    assert!(
        collision_outcome.epoch_bumped,
        "P0-1: same-property collision must bump epoch so Studio converges to disk!"
    );
    let disk_after_collision = std::fs::read_to_string(root.join("pc/app.pc")).unwrap();
    assert!(
        disk_after_collision.contains("padding: 20px"),
        "P0-1: external IDE padding: 20px must be preserved on disk! got: {disk_after_collision}"
    );

    // 4. Intentional Revert Guard (`git checkout -- pc/app.pc` restoring V1 verbatim):
    //    MUST NOT 3-way merge old Studio edits back on top!
    let revert_outcome = store
        .ingest_disk_pc_change(&ws_id, "app.pc", v1, false)
        .expect("ingest intentional revert");
    assert!(
        !revert_outcome.merged_with_studio_head,
        "intentional revert matching an earlier rev snapshot must NOT be 3-way merged"
    );
    let reverted = store.read_pc_file(&ws_id, "app.pc").unwrap().unwrap();
    assert!(reverted.contains("16px") && reverted.contains("Initial Title"));

    // 5. Litmus L7 Guard: `.git/HEAD` changes (branch switch) -> immediate epoch bump, zero merge!
    std::fs::write(root.join(".git/HEAD"), "ref: refs/heads/feat/other\n").unwrap();
    let branch_v = v1.replace("\"Initial Title\"", "\"Branch Title\"");
    let l7_outcome = store
        .ingest_disk_pc_change(&ws_id, "app.pc", &branch_v, false)
        .expect("ingest git branch switch");
    assert!(
        l7_outcome.epoch_bumped,
        ".git/HEAD change must trigger Litmus L7 epoch bump"
    );
    assert!(!l7_outcome.merged_with_studio_head);
}
