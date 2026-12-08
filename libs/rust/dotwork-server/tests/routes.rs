//! Integration tests for `dotwork-server`'s security guard (loopback Host DNS-rebinding check,
//! Origin allowlist, Sec-Fetch-Site cross-site refusal, Content-Type enforcement, security
//! headers) and core `/api/dotwork/health`, `/api/dotwork/projects`, `/api/dotwork/sessions` routes.

use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::path::PathBuf;
use std::time::Duration;

use dotwork_server::{Server, ServerConfig};
use reqwest::{header, Client};
use serde_json::{json, Value};

struct AsyncTestServer {
    url: String,
    stop: Option<tokio::sync::oneshot::Sender<()>>,
}

impl AsyncTestServer {
    fn url(&self) -> &str {
        &self.url
    }
}

impl Drop for AsyncTestServer {
    fn drop(&mut self) {
        if let Some(tx) = self.stop.take() {
            let _ = tx.send(());
        }
    }
}

fn spawn_test_server(root: PathBuf) -> AsyncTestServer {
    let mut config = ServerConfig::default();
    config.bind = SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 0);
    config.roots = vec![root];
    config.poll_interval = Some(Duration::from_millis(40));
    let server = Server::bind(config).expect("bind");
    let url = format!("http://{}", server.local_addr());
    let (tx, rx) = tokio::sync::oneshot::channel();
    tokio::spawn(async move {
        server
            .serve(async {
                let _ = rx.await;
            })
            .await;
    });
    AsyncTestServer { url, stop: Some(tx) }
}

#[tokio::test]
async fn health_projects_and_sessions_work_with_security_headers() {
    let tmp = tempfile::tempdir().unwrap();
    let sample_pc = tmp.path().join("demo.pc");
    std::fs::write(
        &sample_pc,
        "target html\n\npublic component Hero {\n  render div { text \"hello\" }\n}\n",
    )
    .unwrap();

    let server = spawn_test_server(tmp.path().to_path_buf());
    let client = Client::new();

    let res = client
        .get(format!("{}/api/dotwork/health", server.url()))
        .send()
        .await
        .unwrap();
    assert_eq!(res.status(), 200);
    assert_eq!(
        res.headers().get(header::CACHE_CONTROL).and_then(|v| v.to_str().ok()),
        Some("no-store")
    );
    assert_eq!(
        res.headers()
            .get(header::X_CONTENT_TYPE_OPTIONS)
            .and_then(|v| v.to_str().ok()),
        Some("nosniff")
    );
    assert_eq!(
        res.headers().get(header::REFERRER_POLICY).and_then(|v| v.to_str().ok()),
        Some("no-referrer")
    );
    let body: Value = res.json().await.unwrap();
    assert_eq!(body["ok"], true);
    assert_eq!(body["result"]["server"], "dotwork-server");

    let proj_res = client
        .get(format!("{}/api/dotwork/projects", server.url()))
        .send()
        .await
        .unwrap();
    assert_eq!(proj_res.status(), 200);
    let proj_body: Value = proj_res.json().await.unwrap();
    assert_eq!(proj_body["ok"], true);

    let open_res = client
        .post(format!("{}/api/dotwork/sessions", server.url()))
        .json(&json!({ "sourcePath": sample_pc }))
        .send()
        .await
        .unwrap();
    assert_eq!(open_res.status(), 200);
    let open_body: Value = open_res.json().await.unwrap();
    assert_eq!(open_body["ok"], true);
    assert!(open_body["sessionId"].as_str().is_some());
}

#[tokio::test]
async fn guard_refuses_dns_rebinding_host_foreign_origin_cross_site_and_non_json_post() {
    let tmp = tempfile::tempdir().unwrap();
    let server = spawn_test_server(tmp.path().to_path_buf());
    let client = Client::new();

    let bad_host = client
        .get(format!("{}/api/dotwork/health", server.url()))
        .header(header::HOST, "evil.example.com:8651")
        .send()
        .await
        .unwrap();
    assert_eq!(bad_host.status(), 403);

    let bad_origin = client
        .get(format!("{}/api/dotwork/health", server.url()))
        .header(header::ORIGIN, "https://evil.example.com")
        .send()
        .await
        .unwrap();
    assert_eq!(bad_origin.status(), 403);

    let cross_site = client
        .get(format!("{}/api/dotwork/health", server.url()))
        .header("sec-fetch-site", "cross-site")
        .send()
        .await
        .unwrap();
    assert_eq!(cross_site.status(), 403);

    let bad_ct = client
        .post(format!("{}/api/dotwork/sessions", server.url()))
        .header(header::CONTENT_TYPE, "text/plain")
        .body("{}")
        .send()
        .await
        .unwrap();
    assert_eq!(bad_ct.status(), 415);

    let missing = client
        .get(format!("{}/api/dotwork/does-not-exist", server.url()))
        .send()
        .await
        .unwrap();
    assert_eq!(missing.status(), 404);
}
