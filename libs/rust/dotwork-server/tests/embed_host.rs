use std::sync::Arc;

use dotwork_server::{
    standalone_session_router, AutoVisionProvider, EmbeddedSessionServer, LlmDesignerProvider,
    OpenSessionInput, SessionBackend, SessionStore, StartError,
};
use serde_json::{json, Value};
use tokio::net::TcpListener;

async fn spawn_test_http(store: Arc<SessionStore>) -> (String, tokio::task::JoinHandle<()>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let addr = listener.local_addr().expect("addr");
    let base = format!("http://{addr}");
    store.set_http_base(base.clone());
    store.set_server_mode("standalone");
    let router = standalone_session_router(store);
    let task = tokio::spawn(async move {
        let _ = axum::serve(listener, router).await;
    });
    (base, task)
}

fn test_store() -> Arc<SessionStore> {
    SessionStore::new(
        LlmDesignerProvider::from_env(),
        AutoVisionProvider::disabled(),
        false,
    )
}

fn no_redirect_client() -> reqwest::Client {
    reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .expect("reqwest client")
}

#[tokio::test]
async fn mcp_streamable_http_notifications_and_client_info() {
    let store = test_store();
    let (base, server_task) = spawn_test_http(store.clone()).await;
    let client = no_redirect_client();

    // 1. initialize captures clientInfo.name and issues Mcp-Session-Id.
    let init_resp = client
        .post(format!("{base}/mcp"))
        .json(&json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "initialize",
            "params": {
                "protocolVersion": "2024-11-05",
                "clientInfo": { "name": "StudioCompanion", "version": "1.0.0" }
            }
        }))
        .send()
        .await
        .expect("init request");
    assert_eq!(init_resp.status(), reqwest::StatusCode::OK);
    let mcp_sid = init_resp
        .headers()
        .get("mcp-session-id")
        .expect("Mcp-Session-Id header")
        .to_str()
        .unwrap()
        .to_string();
    assert!(!mcp_sid.is_empty());

    // 2. notifications/initialized (no "id") returns 202 Accepted with empty body.
    let notif_resp = client
        .post(format!("{base}/mcp"))
        .header("mcp-session-id", &mcp_sid)
        .json(&json!({
            "jsonrpc": "2.0",
            "method": "notifications/initialized",
            "params": {}
        }))
        .send()
        .await
        .expect("notification request");
    assert_eq!(notif_resp.status(), reqwest::StatusCode::ACCEPTED);
    let notif_bytes = notif_resp.bytes().await.expect("notification body");
    assert!(
        notif_bytes.is_empty(),
        "202 notification reply must have empty body"
    );

    // 3. Subsequent tool call carrying Mcp-Session-Id uses clientInfo.name for presence.
    let (sid, _, _) = store.open_session(Default::default()).unwrap();
    let select_resp = client
        .post(format!("{base}/mcp"))
        .header("mcp-session-id", &mcp_sid)
        .json(&json!({
            "jsonrpc": "2.0",
            "id": 2,
            "method": "tools/call",
            "params": {
                "name": "session_select",
                "arguments": {
                    "sessionId": sid,
                    "targetId": "frame:0",
                    "label": "Inspecting hero"
                }
            }
        }))
        .send()
        .await
        .expect("session_select request");
    assert_eq!(select_resp.status(), reqwest::StatusCode::OK);

    let obs = store.observe(&sid).unwrap();
    assert!(
        obs.awareness.iter().any(|p| p.name == "StudioCompanion"),
        "expected StudioCompanion in awareness: {:?}",
        obs.awareness
    );

    server_task.abort();
}

#[tokio::test]
async fn session_open_dedupes_by_path_and_enforces_roots() {
    let tmp = std::env::temp_dir().join(format!("dotwork-embed-test-{}", std::process::id()));
    let allowed_dir = tmp.join("allowed");
    let outside_dir = tmp.join("outside");
    let proj_dir = allowed_dir.join("sample.dotproj");
    let outside_proj = outside_dir.join("secret.dotproj");
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&proj_dir).unwrap();
    std::fs::create_dir_all(&outside_proj).unwrap();
    let manifest = json!({
        "format": "dotwork.project",
        "version": 1,
        "id": "sample-1",
        "title": "Sample Embed Project",
        "engine": "html",
        "designs": []
    });
    std::fs::write(proj_dir.join("project.json"), manifest.to_string()).unwrap();
    std::fs::write(outside_proj.join("project.json"), manifest.to_string()).unwrap();

    let store = test_store();
    store.set_allowed_roots(vec![allowed_dir.clone()]);
    let (base, server_task) = spawn_test_http(store).await;
    let client = no_redirect_client();

    let call_open = |path: &std::path::Path, id: u64| {
        client
            .post(format!("{base}/mcp"))
            .json(&json!({
                "jsonrpc": "2.0",
                "id": id,
                "method": "tools/call",
                "params": {
                    "name": "session_open",
                    "arguments": { "path": path.to_string_lossy() }
                }
            }))
            .send()
    };

    // Open via MCP session_open inside allowed root.
    let resp1 = call_open(&proj_dir, 1).await.unwrap();
    assert_eq!(resp1.status(), reqwest::StatusCode::OK);
    let body1: Value = resp1.json().await.unwrap();
    let text1 = body1["result"]["content"][0]["text"].as_str().unwrap();
    let data1: Value = serde_json::from_str(text1).unwrap();
    let sid1 = data1["sessionId"].as_str().unwrap().to_string();
    assert_eq!(
        data1["endpoint"].as_str(),
        Some(format!("{base}/api/dotwork/sessions/{sid1}").as_str())
    );
    assert_eq!(
        data1["studioUrl"].as_str(),
        Some(format!("{base}/studio/?session={sid1}&layout=slim").as_str())
    );

    // Second open for the same path returns the existing sessionId (no duplicate).
    let resp2 = call_open(&proj_dir, 2).await.unwrap();
    let body2: Value = resp2.json().await.unwrap();
    let text2 = body2["result"]["content"][0]["text"].as_str().unwrap();
    let data2: Value = serde_json::from_str(text2).unwrap();
    assert_eq!(data2["sessionId"].as_str(), Some(sid1.as_str()));

    // Opening outside allowed_roots is refused via MCP.
    let resp3 = call_open(&outside_proj, 3).await.unwrap();
    let body3: Value = resp3.json().await.unwrap();
    assert_eq!(body3["result"]["isError"], json!(true));

    // HTTP POST /api/dotwork/sessions outside roots returns 403 Forbidden.
    let resp4 = client
        .post(format!("{base}/api/dotwork/sessions"))
        .json(&json!({ "sourcePath": outside_proj.to_string_lossy() }))
        .send()
        .await
        .unwrap();
    assert_eq!(resp4.status(), reqwest::StatusCode::FORBIDDEN);

    server_task.abort();
    let _ = std::fs::remove_dir_all(&tmp);
}

#[tokio::test]
async fn studio_static_route_and_health_work() {
    let tmp = std::env::temp_dir().join(format!("dotwork-studio-ui-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(tmp.join("assets")).unwrap();
    std::fs::write(
        tmp.join("index.html"),
        "<!doctype html><html><body>Studio</body></html>",
    )
    .unwrap();
    std::fs::write(tmp.join("assets/app.js"), "console.log('ok');").unwrap();

    let store = test_store();
    store.set_studio_ui_dir(Some(tmp.clone()));
    let (base, server_task) = spawn_test_http(store).await;
    let client = no_redirect_client();

    // /studio?open=foo redirects preserving query string.
    let redir = client
        .get(format!("{base}/studio?open=/tmp/a"))
        .send()
        .await
        .unwrap();
    assert_eq!(redir.status(), reqwest::StatusCode::TEMPORARY_REDIRECT);
    assert_eq!(
        redir.headers().get("location").unwrap().to_str().unwrap(),
        "/studio/?open=/tmp/a"
    );

    // /studio/ serves index.html.
    let idx = client.get(format!("{base}/studio/")).send().await.unwrap();
    assert_eq!(idx.status(), reqwest::StatusCode::OK);
    assert_eq!(
        idx.headers().get("content-type").unwrap().to_str().unwrap(),
        "text/html; charset=utf-8"
    );

    // /studio/assets/app.js serves JS.
    let js = client
        .get(format!("{base}/studio/assets/app.js"))
        .send()
        .await
        .unwrap();
    assert_eq!(js.status(), reqwest::StatusCode::OK);
    assert_eq!(
        js.headers().get("content-type").unwrap().to_str().unwrap(),
        "application/javascript; charset=utf-8"
    );

    // /api/dotwork/health reports address and mode.
    let health = client
        .get(format!("{base}/api/dotwork/health"))
        .send()
        .await
        .unwrap();
    assert_eq!(health.status(), reqwest::StatusCode::OK);
    let body: Value = health.json().await.unwrap();
    assert_eq!(body["ok"], json!(true));
    assert_eq!(body["result"]["mode"], json!("standalone"));
    assert_eq!(body["result"]["address"], json!(base));

    server_task.abort();
    let _ = std::fs::remove_dir_all(&tmp);
}

#[test]
fn embedded_server_fixed_port_reports_in_use() {
    let store1 = test_store();
    let srv1 = EmbeddedSessionServer::spawn_loopback_on_port(store1, 0).expect("spawn first");
    let port = srv1.http_addr().port();
    assert_eq!(srv1.store().server_mode(), "embedded");
    assert_eq!(srv1.store().http_base(), Some(srv1.http_base()));

    let store2 = test_store();
    let err = match EmbeddedSessionServer::spawn_loopback_on_port(store2, port) {
        Ok(_) => panic!("expected InUse error on already-bound port {port}"),
        Err(e) => e,
    };
    assert!(matches!(err, StartError::InUse(_)), "expected InUse, got {err:?}");
}

#[test]
fn session_backend_attaches_remotely_when_port_already_served() {
    let primary = SessionBackend::connect_or_spawn_on_port(0).expect("spawn primary");
    assert_eq!(primary.mode(), "embedded");
    let port: u16 = primary
        .http_base()
        .rsplit(':')
        .next()
        .unwrap()
        .parse()
        .unwrap();

    // Second backend pointed at the same port detects /api/dotwork/health and attaches remotely.
    let secondary = SessionBackend::connect_or_spawn_on_port(port).expect("attach remote");
    assert_eq!(secondary.mode(), "remote");
    assert_eq!(secondary.http_base(), primary.http_base());

    // Opening a session through the remote backend creates it on the primary store.
    let (sid, _, _) = secondary
        .open_session(OpenSessionInput {
            title: Some("Shared Session".to_string()),
            ..Default::default()
        })
        .expect("remote open_session");
    let primary_store = primary.embedded_store().expect("primary store");
    assert!(
        primary_store
            .list_sessions()
            .iter()
            .any(|s| s.session_id == sid),
        "primary store should list session opened through remote backend"
    );

    // Export and close round-trip cleanly over HTTP.
    let bytes = secondary.export_dotproj(&sid, None).expect("remote export_dotproj");
    assert!(!bytes.is_empty());
    secondary.close_session(&sid).expect("remote close_session");
    assert!(primary_store.list_sessions().is_empty());
}

#[tokio::test]
async fn dotwork_toml_fonts_and_local_font_assets_serve_over_session_http() {
    let tmp = std::env::temp_dir().join(format!("dotwork-font-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(tmp.join("assets/fonts")).unwrap();
    std::fs::create_dir_all(tmp.join("design/pc")).unwrap();
    std::fs::write(tmp.join("assets/fonts/Manrope.woff2"), b"wOF2-demo-bytes").unwrap();
    std::fs::write(
        tmp.join("dotwork.toml"),
        r#"
[paperclip]
dirs = ["design/pc"]

[[paperclip.fonts]]
stylesheet = "https://fonts.googleapis.com/css2?family=Inter:wght@400..700&display=swap"

[[paperclip.fonts]]
family = "Manrope"
src = "assets/fonts/Manrope.woff2"
weight = "200 800"
"#,
    )
    .unwrap();
    let pc_path = tmp.join("design/pc/search.pc");
    std::fs::write(
        &pc_path,
        r#"
target html
public component Search {
  render div root {
    input field(placeholder: "Ask Sage…") {
      style { fontFamily: "Manrope", "Inter", sans-serif }
      style "::placeholder" { color: #8e939e }
    }
  }
}
"#,
    )
    .unwrap();

    let store = test_store();
    let (base, server_task) = spawn_test_http(store.clone()).await;
    let (sid, _, _) = store
        .open_session(OpenSessionInput {
            source_path: Some(pc_path),
            ..Default::default()
        })
        .expect("open search.pc");

    let compiled = store
        .compile_pc_engine(&sid, "search.pc")
        .expect("compile search.pc");
    let fonts = compiled["payload"]["fonts"]
        .as_array()
        .expect("fonts array in html payload");
    assert_eq!(fonts.len(), 2, "expected Inter stylesheet + Manrope face: {fonts:?}");
    let manrope = fonts
        .iter()
        .find(|f| f["family"] == json!("Manrope"))
        .expect("Manrope font entry");
    let src_url = manrope["src"].as_str().expect("Manrope HTTP src URL");
    assert!(
        src_url.starts_with(&format!("{base}/api/dotwork/sessions/{sid}/assets/")),
        "local font should resolve to session HTTP asset URL (not base64): {src_url}"
    );
    let lowered: paperclip_html::HtmlCssOutput =
        serde_json::from_value(compiled["payload"].clone()).expect("deserialize HtmlCssOutput");
    let css = paperclip_html::render_output_css(&lowered);
    assert!(
        css.contains("::placeholder {\n  color: #8e939e;"),
        "expected ::placeholder CSS rule:\n{css}"
    );

    // Fetching the font URL returns the bytes with Content-Type: font/woff2
    let client = no_redirect_client();
    let resp = client.get(src_url).send().await.expect("fetch font asset");
    assert_eq!(resp.status(), reqwest::StatusCode::OK);
    assert_eq!(
        resp.headers().get("content-type").unwrap().to_str().unwrap(),
        "font/woff2"
    );
    assert_eq!(resp.bytes().await.unwrap().as_ref(), b"wOF2-demo-bytes");

    server_task.abort();
    let _ = std::fs::remove_dir_all(&tmp);
}
