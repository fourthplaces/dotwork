//! T41 security regression tests: centralized bearer auth, malformed Host/Origin rejection,
//! `allowed_roots` enforcement across inline-bytes opens / attachments / `.pc` imports /
//! `trajectoryPath`, symlink refusal in `.dotproj`, and server-bound `dw-surface-*.localhost`
//! cross-session isolation (even with `Referrer-Policy: no-referrer`).

use std::path::PathBuf;

use dotwork_server::channel::ChannelSecurityConfig;
use dotwork_server::config::ServerConfig;
use dotwork_server::designer::LlmDesignerProvider;
use dotwork_server::dotproj::DotprojArchive;
use dotwork_server::ingest::AttachmentInput;
use dotwork_server::mcp;
use dotwork_server::session_routes::{is_loopback_origin, standalone_session_router};
use dotwork_server::sessions::{OpenSessionInput, SessionStore};
use dotwork_server::vision::AutoVisionProvider;
use serde_json::json;

fn temp_test_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "dotwork-t41-{tag}-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn malformed_host_and_origin_headers_are_rejected() {
    let cfg = ServerConfig::default();
    let sec = ChannelSecurityConfig::default();

    // Legitimate loopback hosts & origins
    assert!(cfg.admits_host("127.0.0.1:8651"));
    assert!(cfg.admits_host("localhost:8651"));
    assert!(cfg.admits_host("[::1]:8651"));
    assert!(cfg.admits_origin("http://localhost:5185"));
    assert!(cfg.admits_origin("http://[::1]:8651"));
    assert!(is_loopback_origin("http://127.0.0.1:8651"));
    assert!(is_loopback_origin("http://dw-surface-a.localhost:8651"));
    assert!(sec.validate_host(Some("localhost:8651")).is_ok());
    assert!(sec.validate_ws_origin(Some("http://localhost:5185")).is_ok());

    // Malformed / userinfo-spoofed / empty authorities MUST fail closed
    for bad_origin in [
        "",
        "http://",
        "https:///evil",
        "http://localhost:80@evil.com",
        "http://127.0.0.1@evil.com:8651",
        "http://dw-surface-a.localhost@evil.com",
        "http://localhost:99999",
        "http://localhost:abc",
        "http://local host:8651",
        "null",
    ] {
        assert!(!cfg.admits_origin(bad_origin), "admits_origin must reject {bad_origin:?}");
        assert!(!is_loopback_origin(bad_origin), "is_loopback_origin must reject {bad_origin:?}");
        assert!(
            sec.validate_ws_origin(Some(bad_origin)).is_err(),
            "validate_ws_origin must reject {bad_origin:?}"
        );
    }

    for bad_host in [
        "",
        "   ",
        "localhost:80@evil.com",
        "localhost/evil",
        "localhost:99999",
        "[::1",
        "local host:8651",
    ] {
        assert!(!cfg.admits_host(bad_host), "admits_host must reject {bad_host:?}");
        assert!(
            sec.validate_host(Some(bad_host)).is_err(),
            "validate_host must reject {bad_host:?}"
        );
    }
    assert!(sec.validate_host(None).is_err(), "missing Host must fail closed");
}

#[tokio::test]
async fn centralized_bearer_auth_guards_standalone_router() {
    let store = SessionStore::new(
        LlmDesignerProvider::from_env(),
        AutoVisionProvider::disabled(),
        false,
    );
    store.set_security_config(ChannelSecurityConfig {
        bearer_token: Some("top+secret/t41=".into()),
        ..Default::default()
    });

    let app_standalone = standalone_session_router(store.clone());
    let l1 = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = l1.local_addr().unwrap();
    let s1 = tokio::spawn(async move {
        let _ = axum::serve(l1, app_standalone).await;
    });

    let client = reqwest::Client::new();
    // Health check stays public
    let health = client
        .get(format!("http://{addr}/api/dotwork/health"))
        .send()
        .await
        .unwrap();
    assert_eq!(health.status(), 200);

    // Unauthenticated session listing MUST be 401
    let unauth = client
        .get(format!("http://{addr}/api/dotwork/sessions"))
        .send()
        .await
        .unwrap();
    assert_eq!(unauth.status(), 401);

    // Wrong token MUST be 401
    let wrong = client
        .get(format!("http://{addr}/api/dotwork/sessions"))
        .header("Authorization", "Bearer wrong-token")
        .send()
        .await
        .unwrap();
    assert_eq!(wrong.status(), 401);

    // Valid Bearer token succeeds AND carries unified defense-in-depth headers
    let ok = client
        .get(format!("http://{addr}/api/dotwork/sessions"))
        .header("Authorization", "Bearer top+secret/t41=")
        .send()
        .await
        .unwrap();
    assert_eq!(ok.status(), 200);
    assert_eq!(ok.headers().get("cache-control").and_then(|v| v.to_str().ok()), Some("no-store"));
    assert_eq!(ok.headers().get("x-content-type-options").and_then(|v| v.to_str().ok()), Some("nosniff"));
    assert_eq!(ok.headers().get("referrer-policy").and_then(|v| v.to_str().ok()), Some("no-referrer"));

    // Unified POST Content-Type guard blocks browser simple-form CSRF (`text/plain`) with 415
    let bad_ct = client
        .post(format!("http://{addr}/api/dotwork/sessions"))
        .header("Authorization", "Bearer top+secret/t41=")
        .header("Content-Type", "text/plain")
        .body("{}")
        .send()
        .await
        .unwrap();
    assert_eq!(bad_ct.status(), 415);

    // Percent-encoded base64 `?token=` succeeds too
    let ok_query = client
        .get(format!(
            "http://{addr}/api/dotwork/sessions?token=top%2Bsecret%2Ft41%3D"
        ))
        .send()
        .await
        .unwrap();
    assert_eq!(ok_query.status(), 200);

    s1.abort();
}

#[tokio::test]
async fn allowed_roots_blocks_inline_bytes_source_path_attachments_imports_and_trajectory() {
    let base = temp_test_dir("roots");
    let allowed = base.join("allowed");
    let forbidden = base.join("forbidden");
    std::fs::create_dir_all(&allowed).unwrap();
    std::fs::create_dir_all(&forbidden).unwrap();

    let secret_file = forbidden.join("secret.txt");
    std::fs::write(&secret_file, "classified").unwrap();
    let secret_pc = forbidden.join("secret.pc");
    std::fs::write(
        &secret_pc,
        "target html\npublic token leaked = #ff0000\n",
    )
    .unwrap();
    let escaping_entry = allowed.join("app.pc");
    std::fs::write(
        &escaping_entry,
        "target html\nimport \"../forbidden/secret.pc\" as s\npublic component App { render div { text \"hi\" } }\n",
    )
    .unwrap();

    let store = SessionStore::new(
        LlmDesignerProvider::from_env(),
        AutoVisionProvider::disabled(),
        false,
    );
    store.set_allowed_roots(vec![allowed.clone()]);

    // 1. Inline-bytes open_session with disallowed `source_path` MUST be rejected
    let err_inline = store
        .open_session(OpenSessionInput {
            session_id: None,
            title: Some("Spoof".into()),
            engine: None,
            render_module_id: None,
            source_path: Some(forbidden.clone()),
            dotproj_bytes: None,
            dotwork_bytes: Some(b"{}".to_vec()),
            filename: Some("test.dotwork".into()),
        })
        .expect_err("inline-bytes open_session with disallowed source_path must fail");
    assert!(err_inline.contains("outside allowed workspace roots"), "{err_inline}");

    // 2. Single-.pc open_session importing outside allowed_roots MUST fail
    let err_import = store
        .open_session(OpenSessionInput {
            session_id: None,
            title: None,
            engine: None,
            render_module_id: None,
            source_path: Some(escaping_entry.clone()),
            dotproj_bytes: None,
            dotwork_bytes: None,
            filename: None,
        })
        .expect_err("relative .pc import outside allowed_roots must fail");
    assert!(
        err_import.contains("outside allowed workspace roots"),
        "expected allowed_roots error, got: {err_import}"
    );

    // 3. Open a valid empty session, then test attachment disk_path and MCP trajectoryPath escapes
    let (sid, _, _) = store
        .open_session(OpenSessionInput {
            session_id: Some("sess-roots-test".into()),
            title: Some("Safe".into()),
            engine: Some("html".into()),
            render_module_id: None,
            source_path: None,
            dotproj_bytes: None,
            dotwork_bytes: None,
            filename: None,
        })
        .unwrap();

    let err_attach = store
        .ingest_attachments(
            &sid,
            vec![AttachmentInput {
                filename: "secret.txt".into(),
                media_type: Some("text/plain".into()),
                role: None,
                bytes: None,
                disk_path: Some(secret_file.clone()),
                note: None,
            }],
            "tester",
        )
        .expect_err("attachment disk_path outside allowed_roots must fail");
    assert!(err_attach.contains("outside allowed workspace roots"), "{err_attach}");

    // 4. MCP paperclip_verify with trajectoryPath outside allowed_roots MUST fail
    let traj_escape = forbidden.join("escape.jsonl");
    let mcp_res = mcp::handle_rpc(
        store.clone(),
        json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "tools/call",
            "params": {
                "name": "paperclip_verify",
                "arguments": {
                    "sessionId": sid,
                    "path": "app.pc",
                    "source": "target html\npublic component App { render div { text \"ok\" } }\n",
                    "trajectoryPath": traj_escape.to_string_lossy().to_string(),
                }
            }
        }),
    )
    .await;
    assert!(
        mcp_res.get("error").is_some()
            || mcp_res["result"]["isError"].as_bool() == Some(true),
        "trajectoryPath outside allowed_roots must fail: {mcp_res}"
    );
    assert!(
        !traj_escape.exists(),
        "trajectory file must NOT be written outside allowed_roots"
    );

    // 5. Dangling symlink inside allowed root targeting outside path MUST fail check_path_allowed
    #[cfg(unix)]
    {
        let dangling_link = allowed.join("dotwork.toml");
        std::os::unix::fs::symlink(forbidden.join("pwned.toml"), &dangling_link)
            .expect("create dangling symlink");
        let err_dangling = store
            .check_path_allowed(&dangling_link)
            .expect_err("dangling symlink escaping allowed_roots must be rejected");
        assert!(err_dangling.contains("outside allowed workspace roots"), "{err_dangling}");

        // 6. Symlink inside code/ pointing outside allowed_roots MUST NOT be ingested by open_session
        let code_dir = allowed.join("code");
        std::fs::create_dir_all(&code_dir).unwrap();
        std::os::unix::fs::symlink(&secret_file, code_dir.join("leak.txt"))
            .expect("create escaping code symlink");
        let app_pc = allowed.join("app.pc");
        std::fs::write(&app_pc, "target html\npublic component App { render div { text \"hi\" } }\n")
            .unwrap();
        let (sid_sym, _, _) = store
            .open_session(OpenSessionInput {
                source_path: Some(app_pc.clone()),
                ..OpenSessionInput::default()
            })
            .expect("open session with symlink in code/");
        let code_leak = store.read_code_file(&sid_sym, "leak.txt").unwrap();
        assert!(
            code_leak.is_none(),
            "escaping symlink inside code/ must never be read into session"
        );
    }

    let _ = std::fs::remove_dir_all(&base);
}

#[tokio::test]
async fn server_bound_surface_origin_blocks_cross_session_fetches_without_referer() {
    let store = SessionStore::new(
        LlmDesignerProvider::from_env(),
        AutoVisionProvider::disabled(),
        false,
    );
    let (sid_a, _, _) = store
        .open_session(OpenSessionInput {
            session_id: Some("sess-alpha".into()),
            title: Some("Alpha".into()),
            engine: Some("html".into()),
            render_module_id: None,
            source_path: None,
            dotproj_bytes: None,
            dotwork_bytes: None,
            filename: None,
        })
        .unwrap();
    let (sid_b, _, _) = store
        .open_session(OpenSessionInput {
            session_id: Some("sess-beta".into()),
            title: Some("Beta".into()),
            engine: Some("html".into()),
            render_module_id: None,
            source_path: None,
            dotproj_bytes: None,
            dotwork_bytes: None,
            filename: None,
        })
        .unwrap();

    let app = standalone_session_router(store.clone());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let server = tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });

    let client = reqwest::Client::new();
    let surface_a_host = format!("dw-surface-alpha.localhost:{}", addr.port());

    // 1. Unbound surface origin directly fetching session B assets (no Referer) MUST be 403
    let unbound_fetch = client
        .get(format!("http://{addr}/api/dotwork/sessions/{sid_b}/assets/logo.png"))
        .header("Host", &surface_a_host)
        .send()
        .await
        .unwrap();
    assert_eq!(unbound_fetch.status(), 403);

    // 2. Loading session A's surface document binds `dw-surface-alpha.localhost` -> `sess-alpha`
    let _bind_resp = client
        .get(format!("http://{addr}/api/dotwork/sessions/{sid_a}/surface/app.pc"))
        .header("Host", &surface_a_host)
        .send()
        .await
        .unwrap();

    // 3. Even with NO `Referer` header (simulating `Referrer-Policy: no-referrer`),
    //    `dw-surface-alpha.localhost` MUST be blocked (403) from reading session B's assets or surface!
    let cross_asset = client
        .get(format!("http://{addr}/api/dotwork/sessions/{sid_b}/assets/logo.png"))
        .header("Host", &surface_a_host)
        .send()
        .await
        .unwrap();
    assert_eq!(
        cross_asset.status(),
        403,
        "no-referrer cross-session asset read from bound surface origin must be 403"
    );

    let cross_surface = client
        .get(format!("http://{addr}/api/dotwork/sessions/{sid_b}/surface/app.pc"))
        .header("Host", &surface_a_host)
        .send()
        .await
        .unwrap();
    assert_eq!(
        cross_surface.status(),
        403,
        "bound surface origin must not rebind to another active session"
    );

    // 4. Same-session asset lookup is NOT blocked by isolation (returns 404 for nonexistent asset, not 403)
    let own_asset = client
        .get(format!("http://{addr}/api/dotwork/sessions/{sid_a}/assets/nonexistent.png"))
        .header("Host", &surface_a_host)
        .send()
        .await
        .unwrap();
    assert_ne!(
        own_asset.status(),
        403,
        "bound surface origin must remain allowed to access its own session"
    );

    server.abort();
}

#[cfg(unix)]
#[test]
fn dotproj_from_dir_refuses_symlinks() {
    use std::os::unix::fs::symlink;

    let base = temp_test_dir("dotproj-sym");
    let proj_dir = base.join("demo.dotproj");
    let proj = DotprojArchive::new("p1", "Demo");
    proj.write_dir(&proj_dir).unwrap();
    let pc_dir = proj_dir.join("pc");
    std::fs::create_dir_all(&pc_dir).unwrap();
    let outside = base.join("outside.pc");
    std::fs::write(&outside, "target html\n").unwrap();
    symlink(&outside, pc_dir.join("escape.pc")).unwrap();

    let err = DotprojArchive::from_dir(&proj_dir)
        .expect_err("DotprojArchive::from_dir must refuse symlinks");
    assert!(err.contains("Refusing symlink"), "{err}");

    let _ = std::fs::remove_dir_all(&base);
}

#[tokio::test]
async fn t40_surface_stream_enforces_ws_handshake_auth_and_blocks_null_origin() {
    let store = SessionStore::new(
        LlmDesignerProvider::from_env(),
        AutoVisionProvider::disabled(),
        false,
    );
    store.set_security_config(ChannelSecurityConfig {
        bearer_token: Some("t40-secret".into()),
        ..ChannelSecurityConfig::default()
    });
    let (sid, _, _) = store
        .open_session(OpenSessionInput {
            session_id: Some("sess-t40-ws".into()),
            title: Some("T40".into()),
            engine: Some("html".into()),
            render_module_id: None,
            source_path: None,
            dotproj_bytes: None,
            dotwork_bytes: None,
            filename: None,
        })
        .unwrap();

    let app = standalone_session_router(store.clone());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let server = tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });

    let client = reqwest::Client::new();
    let ws_url = format!("http://{addr}/api/dotwork/sessions/{sid}/surface-stream/app.pc");

    // 1. Unauthenticated WebSocket upgrade MUST be rejected with 401
    let unauth = client
        .get(&ws_url)
        .header("Connection", "Upgrade")
        .header("Upgrade", "websocket")
        .header("Sec-WebSocket-Version", "13")
        .header("Sec-WebSocket-Key", "dGhlIHNhbXBsZSBub25jZQ==")
        .send()
        .await
        .unwrap();
    assert_eq!(unauth.status(), 401, "unauthenticated surface-stream WS upgrade must be 401");

    // 2. Cross-site `Origin: null` WebSocket upgrade (even with valid bearer token!) MUST be 403
    let null_origin = client
        .get(format!("{ws_url}?token=t40-secret"))
        .header("Connection", "Upgrade")
        .header("Upgrade", "websocket")
        .header("Sec-WebSocket-Version", "13")
        .header("Sec-WebSocket-Key", "dGhlIHNhbXBsZSBub25jZQ==")
        .header("Origin", "null")
        .send()
        .await
        .unwrap();
    assert_eq!(
        null_origin.status(),
        403,
        "Origin: null surface-stream WS upgrade must be 403"
    );

    server.abort();
}

#[test]
fn t40_resolve_pc_disk_path_blocks_traversal_and_enforces_allowed_roots() {
    let base = temp_test_dir("t40-pc-path");
    let proj_dir = base.join("workspace");
    let outside_dir = base.join("outside");
    std::fs::create_dir_all(proj_dir.join("pc")).unwrap();
    std::fs::create_dir_all(&outside_dir).unwrap();
    let app_pc = proj_dir.join("pc").join("app.pc");
    let secret_pc = outside_dir.join("secret.pc");
    std::fs::write(&app_pc, "target html\npublic component App { render div {} }\n").unwrap();
    std::fs::write(&secret_pc, "target html\n").unwrap();

    let store = SessionStore::new(
        LlmDesignerProvider::from_env(),
        AutoVisionProvider::disabled(),
        false,
    );
    store.set_allowed_roots(vec![proj_dir.clone()]);
    let (sid, _, _) = store
        .open_session(OpenSessionInput {
            session_id: Some("sess-t40-path".into()),
            title: Some("PathTest".into()),
            engine: Some("html".into()),
            render_module_id: None,
            source_path: Some(app_pc.clone()),
            dotproj_bytes: None,
            dotwork_bytes: None,
            filename: None,
        })
        .unwrap();

    // Valid matching file resolves to its canonical disk path
    let resolved = store
        .resolve_pc_disk_path(&sid, "app.pc")
        .expect("valid app.pc must resolve");
    assert_eq!(resolved, std::fs::canonicalize(&app_pc).unwrap());

    // Traversal, backslashes, and non-matching files MUST return None
    assert!(store.resolve_pc_disk_path(&sid, "../outside/secret.pc").is_none());
    assert!(store.resolve_pc_disk_path(&sid, "../../outside/secret.pc").is_none());
    assert!(store.resolve_pc_disk_path(&sid, "pc\\..\\secret.pc").is_none());
    assert!(store.resolve_pc_disk_path(&sid, "nonexistent.pc").is_none());

    let _ = std::fs::remove_dir_all(&base);
}
