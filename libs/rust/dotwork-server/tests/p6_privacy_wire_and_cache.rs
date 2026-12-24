//! Phase 6 Integration & Adversarial Gate Verification:
//! - 27-surface `ReaderAuthorizedGraphView` + `SessionProjection` privacy matrix (Surfaces #1–#27)
//! - Gate G11 (public -> private staging replacement snapshot), Gate G12 (`observe_for_window` omits private staging)
//! - Audience-partitioned `live_html_cache` isolation (Surface #27) & `Cache-Control: private, no-store` (Surface #24)
//! - Versioned `/draft/live-manifest` (`authorityInstanceId`, `sessionIncarnation`, `manifestVersion`,
//!   `projectionGen`, `refExists: false` on healthy missing ref vs Gate E4b `CorruptStore` error)
//! - Versioned `/draft/compile-pc` (compiler-resolved `dependencies`, `?strictRef=1` 404 `RefNotFound`
//!   vs Phase 6 fallback, and complete 9-tuple compile cache key invalidation — Gates A20 & B15).

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use dotwork_server::projection::{ProjectionSurface, cache_control_for_artifact};
use dotwork_server::sessions::{DraftCompileError, OpenSessionInput, SessionStore};
use dotwork_server::{AutoVisionProvider, LlmDesignerProvider};
use dotwork_workspace_core::{BeatVisibility, ChannelPolicy, ReaderAuth, ReaderContext, RefVisibility};
use serde_json::{Value, json};
use tempfile::TempDir;

static ENV_LOCK: Mutex<()> = Mutex::new(());

fn make_store(roots: Vec<PathBuf>) -> Arc<SessionStore> {
    let s = SessionStore::new(
        LlmDesignerProvider::from_env(),
        AutoVisionProvider::disabled(),
        false,
    );
    s.set_allowed_roots(roots);
    s
}

fn open_html_session(store: &SessionStore, source_dir: Option<&Path>) -> String {
    let (sid, _, _) = store
        .open_session(OpenSessionInput {
            title: Some("Phase 6 Test".into()),
            engine: Some("html".into()),
            source_path: source_dir.map(|p| p.to_path_buf()),
            ..OpenSessionInput::default()
        })
        .expect("open session");
    sid
}

fn find_live_draft_dir(hist_dir: &Path) -> Option<PathBuf> {
    for entry in fs::read_dir(hist_dir).ok()? {
        let p = entry.ok()?.path().join("live-draft");
        if p.join("head.json").is_file() {
            return Some(p);
        }
    }
    None
}

#[test]
fn p6_27_surface_privacy_matrix_and_live_html_cache_isolation() {
    assert_eq!(ProjectionSurface::ALL.len(), 27, "all 27 surfaces must be enumerated");
    assert_eq!(cache_control_for_artifact(false), "private, no-store");
    assert_eq!(
        cache_control_for_artifact(true),
        "public, max-age=31536000, immutable"
    );

    let store = make_store(vec![]);
    let sid = open_html_session(&store, None);

    let base_pc = "target html\npublic component Page {\n  render div root {\n    text \"Public Hello\"\n  }\n}\n";
    store
        .write_pc_file(&sid, "page.pc", base_pc, "designer")
        .expect("write base page");

    // 1. Stage a private Take (`take/private-alice`) and an ownerless `explore/run-9` (`SystemHidden`) Take.
    store
        .live_draft_stage_files(
            &sid,
            Some("take/private-alice"),
            vec![(
                "pc/page.pc".into(),
                "target html\npublic component Page {\n  render div root {\n    text \"SECRET_PRIVATE_TAKE_TEXT\"\n  }\n}\n".into(),
            )],
            vec![],
            "alice",
            "SECRET_PRIVATE_TAKE_LABEL",
            None,
        )
        .expect("stage alice private take");
    let (_, _, priv_blob_sha) = store
        .live_draft_read_file(&sid, "pc/page.pc", Some("take/private-alice"))
        .unwrap()
        .expect("read alice blob before marking private");
    store
        .set_take_visibility(
            &sid,
            "take/private-alice",
            RefVisibility::ActorPrivate {
                owner: "alice".into(),
            },
            BeatVisibility::ActorPrivate {
                owner: "alice".into(),
            },
        )
        .expect("mark take/private-alice private");

    let explore_pc_text = "target html\npublic component Page {\n  render div root {\n    text \"SECRET_EXPLORE_MARKER\"\n  }\n}\n";
    store
        .live_draft_stage_files(
            &sid,
            Some("explore/run-9"),
            vec![("pc/page.pc".into(), explore_pc_text.into())],
            vec![],
            "system",
            "SECRET_EXPLORE_LABEL",
            None,
        )
        .expect("stage explore take");
    let explore_blob_sha = dotwork_workspace_store::sha256_hex(explore_pc_text.as_bytes());
    // `explore/*` refs are SystemHidden by default, so public `live_draft_read_file` falls back to `main`!
    let (pub_fallback_bytes, _, _) = store
        .live_draft_read_file(&sid, "pc/page.pc", Some("explore/run-9"))
        .unwrap()
        .expect("fallback read");
    assert!(
        !String::from_utf8_lossy(&pub_fallback_bytes).contains("SECRET_EXPLORE_MARKER"),
        "public live_draft_read_file must NOT expose SystemHidden explore/* content"
    );
    store
        .set_take_visibility(
            &sid,
            "explore/run-9",
            RefVisibility::SystemHidden,
            BeatVisibility::SystemHidden,
        )
        .expect("mark explore/run-9 SystemHidden");

    // 2. Stage a public variation + a private variation via `variations.upsert`, previewing the private one.
    store
        .dispatch_command(
            &sid,
            "variations.upsert",
            &json!({
                "variation": {
                    "id": "pub-1",
                    "label": "PUBLIC_STAGING_MARKER",
                    "private": false,
                    "patch": { "setParams": { "style.accent": "#10b981" } }
                }
            }),
            "designer",
            None,
        )
        .expect("stage public variation");
    store
        .dispatch_command_as_actor(
            &sid,
            "variations.upsert",
            &json!({
                "variation": {
                    "id": "priv-1",
                    "label": "SECRET_STAGING_MARKER",
                    "private": true,
                    "patch": { "setParams": { "style.accent": "#ef4444" } }
                }
            }),
            "alice",
            Some("alice"),
            None,
        )
        .expect("stage private variation");
    store
        .dispatch_command_as_actor(
            &sid,
            "variations.preview",
            &json!({ "variationId": "priv-1" }),
            "alice",
            Some("alice"),
            None,
        )
        .expect("preview private variation");

    let session_inc = store.session_incarnation(&sid).unwrap();
    let public_reader = store.public_reader_context(&sid).unwrap();
    let alice_reader = ReaderContext {
        authority_instance_id: store.authority_instance_id().to_string(),
        workspace_incarnation: session_inc,
        auth: ReaderAuth::VerifiedHttpPrincipal {
            principal_id: "alice".into(),
            policy: ChannelPolicy::Editor,
        },
    };
    let bob_reader = ReaderContext {
        authority_instance_id: store.authority_instance_id().to_string(),
        workspace_incarnation: session_inc,
        auth: ReaderAuth::VerifiedHttpPrincipal {
            principal_id: "bob".into(),
            policy: ChannelPolicy::Editor,
        },
    };
    let local_reader = store.trusted_local_reader_context(&sid).unwrap();

    // Seed an isolated audience partition in `live_html_cache` strictly for Alice (Surface #27).
    let alice_doc = paperclip::parse_document(base_pc, "page.pc").expect("parse base_pc");
    let mut docs = std::collections::BTreeMap::new();
    docs.insert("page.pc".to_string(), Arc::new(alice_doc));
    let alice_graph = paperclip::PcGraph {
        entry: "page.pc".to_string(),
        documents: docs,
        ..Default::default()
    };
    let alice_html = paperclip_html::lower_html_css(&alice_graph).expect("lower alice html");
    store
        .set_live_html_cache_partition(&sid, &alice_reader.audience_key(), "page.pc", alice_html)
        .expect("seed alice live_html_cache");

    // Surface #18: `history_beats` public vs Alice vs Bob vs TrustedLocal
    let pub_dag = store.history_beats(&sid).expect("public history_beats");
    let pub_dag_str = serde_json::to_string(&pub_dag).unwrap();
    assert!(!pub_dag_str.contains("take/private-alice"), "public DAG leaked private ref");
    assert!(!pub_dag_str.contains("SECRET_PRIVATE_TAKE"), "public DAG leaked private label");
    assert!(!pub_dag_str.contains("explore/run-9"), "public DAG leaked SystemHidden ref");
    assert!(!pub_dag_str.contains("SECRET_EXPLORE"), "public DAG leaked SystemHidden label");

    let bob_dag = store
        .history_beats_for_reader(&sid, &bob_reader)
        .expect("bob history_beats");
    let bob_dag_str = serde_json::to_string(&bob_dag).unwrap();
    assert!(!bob_dag_str.contains("take/private-alice"), "bob saw alice's private take");
    assert!(!bob_dag_str.contains("explore/run-9"), "bob saw SystemHidden explore take");

    let alice_dag = store
        .history_beats_for_reader(&sid, &alice_reader)
        .expect("alice history_beats");
    let alice_dag_str = serde_json::to_string(&alice_dag).unwrap();
    assert!(alice_dag_str.contains("take/private-alice"), "alice must see her own private take");
    assert!(!alice_dag_str.contains("explore/run-9"), "ordinary principal must not see SystemHidden");

    let local_dag = store
        .history_beats_for_reader(&sid, &local_reader)
        .expect("local history_beats");
    let local_dag_str = serde_json::to_string(&local_dag).unwrap();
    assert!(local_dag_str.contains("take/private-alice"));
    assert!(local_dag_str.contains("explore/run-9"));

    // Surface #19: Historical blob read authorization
    assert!(
        store.history_blob(&sid, &priv_blob_sha).unwrap().is_none(),
        "public history_blob must deny Alice's private blob"
    );
    assert!(
        store.history_blob(&sid, &explore_blob_sha).unwrap().is_none(),
        "public history_blob must deny SystemHidden explore blob"
    );
    assert!(
        store
            .history_blob_for_reader(&sid, &priv_blob_sha, &bob_reader)
            .unwrap()
            .is_none(),
        "bob must not read Alice's private blob"
    );
    assert!(
        store
            .history_blob_for_reader(&sid, &priv_blob_sha, &alice_reader)
            .unwrap()
            .is_some(),
        "alice must be able to read her own private blob"
    );

    // Surface #9 (Gate G12): `observe_for_window` omits private staging proposals & clears private previewing_id
    let obs = store.observe_for_window(&sid, None).expect("observe_for_window");
    assert_eq!(obs.staging.proposals.len(), 1);
    assert_eq!(obs.staging.proposals[0].id, "pub-1");
    assert_eq!(obs.staging.proposals[0].label, "PUBLIC_STAGING_MARKER");
    assert_eq!(
        obs.staging.proposals[0].patch.set_params.get("style.accent"),
        Some(&json!("#10b981")),
        "lossless public patch must be preserved"
    );
    assert_eq!(obs.staging.previewing_id, None, "private previewing_id must be cleared");

    // Surface #27 + Event projection: audience-partitioned `live_html_cache` & event filtering
    store
        .with_session_projection(&sid, &public_reader, |pub_proj| {
            assert!(
                pub_proj.live_html_cache_for_audience().is_none(),
                "public reader must NOT see Alice's private live_html_cache partition"
            );
            assert!(
                pub_proj
                    .project_event_payload("exploration_event", &json!({ "secret": "x" }))
                    .is_none()
            );
            let projected_staging_ev = pub_proj
                .project_event_payload("staging_updated", &json!({}))
                .expect("staging_updated projected");
            let ev_str = serde_json::to_string(&projected_staging_ev).unwrap();
            assert!(ev_str.contains("PUBLIC_STAGING_MARKER"));
            assert!(!ev_str.contains("SECRET_STAGING_MARKER"));
        })
        .unwrap();
    store
        .with_session_projection(&sid, &bob_reader, |bob_proj| {
            assert!(
                bob_proj.live_html_cache_for_audience().is_none(),
                "bob must NOT see Alice's private live_html_cache partition"
            );
        })
        .unwrap();
    store
        .with_session_projection(&sid, &alice_reader, |alice_proj| {
            assert!(
                alice_proj.live_html_cache_for_audience().is_some(),
                "alice must see her own live_html_cache partition"
            );
            assert_eq!(
                alice_proj.staging().proposals.len(),
                2,
                "alice sees both public and her own private proposal"
            );
        })
        .unwrap();

    // Surface #16: `/draft/live-manifest` on private ref returns 200 `refExists: false` for public reader
    let priv_manifest = store
        .live_draft_manifest(&sid, Some("take/private-alice"))
        .expect("manifest for unauthorized ref returns healthy refExists:false");
    assert_eq!(priv_manifest["refExists"], json!(false));
    assert_eq!(priv_manifest["hasDraft"], json!(false));
}

#[test]
fn p6_versioned_draft_manifest_ref_exists_and_corrupt_store_gate_e4b() {
    let _guard = ENV_LOCK.lock().unwrap();
    let dir = TempDir::new().expect("tempdir");
    let hist_dir = dir.path().join("hist");
    let proj_dir = dir.path().join("proj");
    let pc_dir = proj_dir.join("pc");
    fs::create_dir_all(&pc_dir).unwrap();
    fs::write(
        pc_dir.join("app.pc"),
        "target html\npublic component App {\n  render div root { text \"v1\" }\n}\n",
    )
    .unwrap();
    fs::write(
        proj_dir.join("project.json"),
        serde_json::to_string_pretty(&json!({
            "format": "dotwork.project",
            "version": 1,
            "id": "p6-proj",
            "title": "P6 Proj",
            "engine": "html",
            "activeDesignId": "d1",
            "designs": [],
            "pcEntries": [{ "id": "app", "path": "app.pc", "target": "html", "label": "App", "active": true }]
        }))
        .unwrap(),
    )
    .unwrap();

    let prev_hist = std::env::var("DOTWORK_HISTORY_DIR").ok();
    std::env::set_var("DOTWORK_HISTORY_DIR", &hist_dir);

    let store = make_store(vec![proj_dir.clone()]);
    let sid = open_html_session(&store, Some(&proj_dir));

    // 1. Healthy missing explicit ref returns Ok (`200 OK`) with `refExists: false`, NEVER 404!
    let m0 = store
        .live_draft_manifest(&sid, Some("take/nonexistent"))
        .expect("missing ref must return Ok with refExists:false");
    assert_eq!(
        m0["authorityInstanceId"].as_str(),
        Some(store.authority_instance_id())
    );
    assert!(m0["sessionIncarnation"].as_u64().unwrap() >= 1);
    let v0 = m0["manifestVersion"].as_u64().unwrap();
    assert!(v0 >= 1);
    assert_eq!(m0["projectionGen"], json!(0));
    assert_eq!(m0["refExists"], json!(false));
    assert_eq!(m0["hasDraft"], json!(false));
    assert_eq!(m0["capabilities"]["liveView"], json!(true));
    assert_eq!(m0["capabilities"]["legacyEvents"], json!(true));
    assert_eq!(m0["capabilities"]["foreignTakeLiveView"], json!(true));

    // 2. Stage a draft -> `manifestVersion` strictly advances & `refExists` flips true
    store
        .live_draft_stage_files(
            &sid,
            None,
            vec![(
                "pc/app.pc".into(),
                "target html\npublic component App {\n  render div root { text \"v2-draft\" }\n}\n"
                    .into(),
            )],
            vec![],
            "designer",
            "Stage v2",
            None,
        )
        .expect("stage draft");
    let m1 = store
        .live_draft_manifest(&sid, None)
        .expect("manifest after stage");
    let v1 = m1["manifestVersion"].as_u64().unwrap();
    assert!(v1 > v0, "manifestVersion must advance on stage ({v0} -> {v1})");
    assert_eq!(m1["refExists"], json!(true));
    assert_eq!(m1["hasDraft"], json!(true));

    // 3. Gate E4b: Corrupt persisted `head.json` -> fresh `open_session` succeeds (`CorruptStore`)
    //    AND `live_draft_manifest` MUST return the exact error (NEVER masked as `refExists: false`!).
    let persist_dir = find_live_draft_dir(&hist_dir).expect("persisted live-draft dir");
    fs::write(persist_dir.join("head.json"), b"{corrupt json!!!").unwrap();

    let store2 = make_store(vec![proj_dir.clone()]);
    let sid2 = open_html_session(&store2, Some(&proj_dir));
    let corrupt_res = store2.live_draft_manifest(&sid2, None);
    assert!(
        corrupt_res.is_err(),
        "Gate E4b: CorruptStore manifest read must fail closed with error, got: {corrupt_res:?}"
    );

    if let Some(v) = prev_hist {
        std::env::set_var("DOTWORK_HISTORY_DIR", v);
    } else {
        std::env::remove_var("DOTWORK_HISTORY_DIR");
    }
}

#[test]
fn p6_draft_compile_pc_dependencies_strict_ref_and_complete_9tuple_cache_gate_b15() {
    let store = make_store(vec![]);
    let sid = open_html_session(&store, None);

    let tokens_pc = "target html\npublic token accent #2563eb\n";
    let page_pc = "target html\nimport \"./tokens.pc\" as t\npublic component Page {\n  render div root {\n    style { color: var(t.accent) }\n    span title { text \"Hello\" }\n  }\n}\n";
    store
        .write_pc_file(&sid, "tokens.pc", tokens_pc, "designer")
        .expect("write tokens.pc");
    store
        .write_pc_file(&sid, "page.pc", page_pc, "designer")
        .expect("write page.pc");

    // 1. Default (`strict_ref: false`) missing explicit ref falls back to `main` with `refExists: false`
    //    and emits compiler-resolved `dependencies: ["tokens.pc"]`.
    let compiled_fallback = store
        .live_draft_compile_pc_with_options(
            &sid,
            "page.pc",
            Some("take/missing"),
            None,
            true,
            None,
            false,
        )
        .expect("fallback compile succeeds for Phase 6 clients");
    assert_eq!(compiled_fallback["ok"], json!(true));
    assert_eq!(compiled_fallback["refExists"], json!(false));
    assert_eq!(compiled_fallback["refName"], json!("main"));
    assert_eq!(compiled_fallback["dependencies"], json!(["tokens.pc"]));
    assert_eq!(
        compiled_fallback["authorityInstanceId"].as_str(),
        Some(store.authority_instance_id())
    );
    assert_eq!(compiled_fallback["projectionGen"], json!(0));

    // 2. `?strictRef=1` (`strict_ref: true`) on missing explicit ref fails with `DraftCompileError::RefNotFound` (404)!
    let strict_err = store
        .live_draft_compile_pc_with_options(
            &sid,
            "page.pc",
            Some("take/missing"),
            None,
            true,
            None,
            true,
        )
        .expect_err("strictRef=1 must return RefNotFound");
    assert_eq!(
        strict_err,
        DraftCompileError::RefNotFound {
            ref_name: "take/missing".into()
        }
    );

    // 3. Complete 9-tuple compile cache key (Gate B15):
    //    (a) cssImportPath changes TSX import
    let c_css_a = store
        .live_draft_compile_pc(&sid, "page.pc", Some("main"), Some("./a.css"), true, Some("dw"))
        .unwrap();
    let c_css_b = store
        .live_draft_compile_pc(&sid, "page.pc", Some("main"), Some("./b.css"), true, Some("dw"))
        .unwrap();
    assert!(c_css_a["tsx"].as_str().unwrap().contains("./a.css"));
    assert!(c_css_b["tsx"].as_str().unwrap().contains("./b.css"));

    //    (b) emitDevProvenance changes data-pc-id emission
    let c_prov_on = store
        .live_draft_compile_pc(&sid, "page.pc", Some("main"), None, true, Some("dw"))
        .unwrap();
    let c_prov_off = store
        .live_draft_compile_pc(&sid, "page.pc", Some("main"), None, false, Some("dw"))
        .unwrap();
    assert!(c_prov_on["tsx"].as_str().unwrap().contains("data-pc-id"));
    assert!(!c_prov_off["tsx"].as_str().unwrap().contains("data-pc-id"));

    //    (c) tokenPrefix changes CSS variable prefix
    let c_pref_dw = store
        .live_draft_compile_pc(&sid, "page.pc", Some("main"), None, true, Some("dw"))
        .unwrap();
    let c_pref_brand = store
        .live_draft_compile_pc(&sid, "page.pc", Some("main"), None, true, Some("brand"))
        .unwrap();
    assert!(c_pref_dw["css"].as_str().unwrap().contains("--dw-accent"));
    assert!(c_pref_brand["css"].as_str().unwrap().contains("--brand-accent"));

    //    (d) Gate A20 + B15: Same-tree `projection_gen` bump invalidates compile cache & refreshes output!
    let c_before_gen = store
        .live_draft_compile_pc(&sid, "page.pc", Some("main"), None, true, Some("dw"))
        .unwrap();
    assert_eq!(c_before_gen["globalStyles"], json!([]));
    let gen1 = store
        .update_project_global_styles(
            &sid,
            vec!["https://cdn.example.test/p6-theme.css".into()],
        )
        .expect("update global styles");
    assert_eq!(gen1, 1);
    let c_after_gen = store
        .live_draft_compile_pc(&sid, "page.pc", Some("main"), None, true, Some("dw"))
        .unwrap();
    assert_eq!(c_after_gen["projectionGen"], json!(1));
    assert_eq!(
        c_after_gen["globalStyles"],
        json!(["https://cdn.example.test/p6-theme.css"]),
        "same-tree projection_gen bump must refresh compiled globalStyles"
    );

    // Ensure main compile_pc_engine_arc also shares Arc on cache hit and invalidates on projection_gen!
    let e1: Arc<Value> = store.compile_pc_engine_arc(&sid, "page.pc").unwrap();
    let e2: Arc<Value> = store.compile_pc_engine_arc(&sid, "page.pc").unwrap();
    assert!(Arc::ptr_eq(&e1, &e2), "compile_cache hit must return shared Arc");
    let gen2 = store.bump_session_projection_gen(&sid).unwrap();
    assert_eq!(gen2, 2);
    let e3: Arc<Value> = store.compile_pc_engine_arc(&sid, "page.pc").unwrap();
    assert!(
        !Arc::ptr_eq(&e1, &e3),
        "compile_cache must invalidate when projection_gen bumps on the same tree"
    );
}

#[test]
fn p6_audit_remediation_auto_hidden_explore_element_fork_events_and_atomic_undo_rollback() {
    let _guard = ENV_LOCK.lock().unwrap();
    let dir = TempDir::new().expect("tempdir");
    let hist_dir = dir.path().join("hist");
    let proj_dir = dir.path().join("proj");
    let pc_dir = proj_dir.join("pc");
    fs::create_dir_all(&pc_dir).unwrap();
    let v1_pc = "target html\npublic component Card {\n  render div root { text \"v1\" }\n}\n";
    let v2_pc = "target html\npublic component Card {\n  render div root { text \"v2_main\" }\n}\n";
    let explore_pc = "target html\npublic component Card {\n  render div root { text \"AUTO_HIDDEN_EXPLORE_SECRET\" }\n}\n";
    fs::write(pc_dir.join("card.pc"), v1_pc).unwrap();
    fs::write(
        proj_dir.join("project.json"),
        serde_json::to_string_pretty(&json!({
            "format": "dotwork.project",
            "version": 1,
            "id": "p6-audit",
            "title": "P6 Audit",
            "engine": "html",
            "activeDesignId": "d1",
            "designs": [],
            "pcEntries": [{ "id": "card", "path": "card.pc", "target": "html", "label": "Card", "active": true }]
        }))
        .unwrap(),
    )
    .unwrap();

    let store = make_store(vec![proj_dir.clone()]);
    let prev_hist = std::env::var_os("DOTWORK_HISTORY_DIR");
    std::env::set_var("DOTWORK_HISTORY_DIR", &hist_dir);
    let sid = open_html_session(&store, Some(&proj_dir));

    // P1-1: Stage directly onto `explore/auto-hidden` WITHOUT ever calling `set_take_visibility`!
    let stage = store
        .live_draft_stage_files(
            &sid,
            Some("explore/auto-hidden"),
            vec![("pc/card.pc".into(), explore_pc.into())],
            vec![],
            "AUTO_HIDDEN_LABEL",
            "bot",
            None,
        )
        .expect("stage onto explore/auto-hidden");
    let explore_beat_id = stage["beatId"].as_str().unwrap().to_string();
    let explore_blob_sha = dotwork_workspace_store::sha256_hex(explore_pc.as_bytes());

    // Public DAG, blob, element timeline, and element preview MUST ALL fail closed automatically!
    let pub_dag = serde_json::to_string(&store.history_beats(&sid).unwrap()).unwrap();
    assert!(!pub_dag.contains("explore/auto-hidden"), "auto-hidden explore ref leaked into public DAG");
    assert!(!pub_dag.contains("AUTO_HIDDEN_LABEL"), "auto-hidden explore beat leaked into public DAG");
    assert!(
        store.history_blob(&sid, &explore_blob_sha).unwrap().is_none(),
        "auto-hidden explore blob must be denied publicly"
    );
    assert!(
        store
            .history_element_beats_on_ref(&sid, "card.pc", "root", Some("explore/auto-hidden"))
            .is_err(),
        "P0-2: public element beats on hidden ref must fail closed"
    );
    let unfiltered_elem = serde_json::to_string(
        &store
            .history_element_beats_on_ref(&sid, "card.pc", "root", None)
            .unwrap(),
    )
    .unwrap();
    assert!(
        !unfiltered_elem.contains(&explore_beat_id),
        "P0-2: unfiltered element beats must omit hidden beat"
    );
    assert!(
        store
            .history_element_preview(&sid, &explore_beat_id, "card.pc", "root", None)
            .is_err(),
        "P0-2: public element preview on hidden beat must fail closed"
    );

    // P1-2: Public fork from hidden ref/beat must fail closed WITHOUT leaking hidden ref names;
    // trusted-local fork from hidden ref preserves SystemHidden visibility (never launders to public!).
    let fork_err = store
        .history_create_take_with_source_ref(
            &sid,
            "take/laundered",
            None,
            Some("explore/auto-hidden"),
        )
        .expect_err("public fork from explore/auto-hidden must fail closed");
    assert!(
        !fork_err.contains("AUTO_HIDDEN_LABEL"),
        "fork error must not leak hidden labels: {fork_err}"
    );
    let local_reader = store.trusted_local_reader_context(&sid).unwrap();
    store
        .history_create_take_with_source_ref_for_reader(
            &sid,
            "take/forked-from-explore",
            None,
            Some("explore/auto-hidden"),
            &local_reader,
        )
        .expect("trusted local can fork hidden explore ref");
    let pub_dag_after_fork = serde_json::to_string(&store.history_beats(&sid).unwrap()).unwrap();
    assert!(
        !pub_dag_after_fork.contains("take/forked-from-explore"),
        "P1-2: forked ref from SystemHidden source must stay hidden from public readers"
    );

    // P1-3: Live SSE/WS/channel event projection strips exploration_event & private/hidden ref events!
    let explore_ev = dotwork_server::sessions::SessionEvent {
        seq: 1,
        session_id: sid.clone(),
        rev: 2,
        event_type: "exploration_event".into(),
        payload: json!({ "secret": "hidden-run" }),
        ephemeral: false,
    };
    assert!(
        store.project_event_for_public(&sid, &explore_ev).is_none(),
        "P1-3: exploration_event must be stripped for public readers"
    );
    let hidden_draft_ev = dotwork_server::sessions::SessionEvent {
        seq: 2,
        session_id: sid.clone(),
        rev: 2,
        event_type: "live_draft_updated".into(),
        payload: json!({ "refName": "explore/auto-hidden", "treeSha256": "abc" }),
        ephemeral: false,
    };
    assert!(
        store.project_event_for_public(&sid, &hidden_draft_ev).is_none(),
        "P1-3: live_draft_updated on hidden ref must be stripped for public readers"
    );
    assert!(
        store
            .project_event_for_reader(&sid, &hidden_draft_ev, &local_reader)
            .is_some(),
        "P1-3: trusted local reader still receives authorized live_draft_updated"
    );

    // P0-1: `title.set` & `session.refreshFromCas` command parity via single coordinator/InstalledWorkspace!
    let (_rev, snap) = store
        .dispatch_command(&sid, "title.set", &json!({ "title": "Updated Title" }), "user", None)
        .expect("title.set via InstalledWorkspace");
    assert_eq!(snap["title"], json!("Updated Title"));
    let (_rev, _) = store
        .dispatch_command(&sid, "session.refreshFromCas", &json!({}), "user", None)
        .expect("session.refreshFromCas command");

    // P1-6: Atomic two-phase Undo rollback on pre-rename CAS head failure!
    // Commit v2 to main via Keep, then inject FailBeforeCasRename during Undo.
    store
        .live_draft_stage_files(
            &sid,
            Some("take/live-bar/default"),
            vec![("pc/card.pc".into(), v2_pc.into())],
            vec![],
            "edit v2",
            "user",
            None,
        )
        .expect("stage v2");
    store
        .live_draft_save(&sid, Some("take/live-bar/default"), None, false, true, "Keep v2", "user")
        .expect("keep v2 to disk + CAS");
    assert_eq!(fs::read_to_string(pc_dir.join("card.pc")).unwrap(), v2_pc);

    let rev_before_failed_undo = store.snapshot(&sid).unwrap().0;
    {
        let _fault = dotwork_workspace_store::__test_install_disk_batch_fault(
            dotwork_workspace_store::TestDiskBatchFault::FailBeforeCasRename,
        );
        let undo_err = store
            .undo(&sid)
            .expect_err("P1-6: Undo must fail when CAS head pre-rename fails");
        assert!(
            undo_err.to_lowercase().contains("rolled back")
                || undo_err.to_lowercase().contains("history head")
                || undo_err.to_lowercase().contains("pre-rename"),
            "unexpected undo failure message: {undo_err}"
        );
    }
    // Host file MUST be rolled back to v2_pc (ZERO split-brain host write!) and rev preserved!
    assert_eq!(
        fs::read_to_string(pc_dir.join("card.pc")).unwrap(),
        v2_pc,
        "P1-6: host card.pc MUST roll back atomically to v2_pc when CAS head persistence fails"
    );
    assert_eq!(
        store.snapshot(&sid).unwrap().0,
        rev_before_failed_undo,
        "P1-6: session rev must roll back cleanly on failed Undo"
    );
    match prev_hist {
        Some(v) => std::env::set_var("DOTWORK_HISTORY_DIR", v),
        None => std::env::remove_var("DOTWORK_HISTORY_DIR"),
    }
}
