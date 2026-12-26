use super::*;

mod surface_isolation_tests {
    use super::*;

    #[test]
    fn surface_subdomains_are_restricted_to_read_only_surface_routes() {
        assert!(is_surface_subdomain_host("dw-surface-main.localhost:8659"));
        assert!(is_surface_subdomain_host("http://dw-surface-s1.localhost:8659"));
        assert!(!is_surface_subdomain_host("localhost:5185"));
        assert!(!is_surface_subdomain_host("127.0.0.1:8659"));

        assert!(is_read_only_surface_route(&Method::GET, "/api/dotwork/surface-runtime.js"));
        assert!(is_read_only_surface_route(&Method::GET, "/api/dotwork/sessions/sess-1/surface/scene.pc"));
        assert!(is_read_only_surface_route(&Method::GET, "/api/dotwork/sessions/sess-1/engines-esm/pixel-platformer/engine.ts"));
        assert!(is_read_only_surface_route(&Method::GET, "/api/dotwork/sessions/sess-1/code-esm/interactive-map.ts"));
        assert!(is_read_only_surface_route(&Method::GET, "/api/dotwork/sessions/sess-1/events"));

        // Mutations, MCP, Studio, and workspace transactions MUST be blocked for surface origins
        assert!(!is_read_only_surface_route(&Method::POST, "/api/dotwork/sessions/sess-1/tx"));
        assert!(!is_read_only_surface_route(&Method::POST, "/api/dotwork/sessions/sess-1/command"));
        assert!(!is_read_only_surface_route(&Method::GET, "/api/dotwork/sessions/sess-1/tx"));
        assert!(!is_read_only_surface_route(&Method::GET, "/studio/"));
        assert!(!is_read_only_surface_route(&Method::POST, "/mcp"));
        assert!(!is_read_only_surface_route(&Method::GET, "/mcp"));
        assert!(!is_read_only_surface_route(&Method::GET, "/api/dotwork/mcp"));
        assert!(!is_read_only_surface_route(
            &Method::GET,
            "/api/dotwork/sessions/sess-1/runtime-errors"
        ));
        assert!(is_mutating_method(&Method::POST));
        assert!(is_mutating_method(&Method::PUT));
        assert!(is_mutating_method(&Method::DELETE));
        assert!(!is_mutating_method(&Method::GET));
    }

    #[tokio::test]
    async fn middleware_blocks_null_origin_and_surface_host_mutations_while_serving_runtime() {
        let store = SessionStore::new(
            crate::designer::LlmDesignerProvider::from_env(),
            crate::vision::AutoVisionProvider::from_env(),
            false,
        );
        let app = standalone_session_router(store);
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let server = tokio::spawn(async move {
            let _ = axum::serve(listener, app).await;
        });

        let client = reqwest::Client::new();

        // 1. Sandboxed `Origin: null` POST to /tx MUST be 403 Forbidden
        let resp = client
            .post(format!("http://{addr}/api/dotwork/sessions/sess-1/tx"))
            .header("Origin", "null")
            .header("Content-Type", "application/json")
            .body("{}")
            .send()
            .await
            .unwrap();
        assert_eq!(resp.status(), reqwest::StatusCode::FORBIDDEN);

        // 2. Surface subdomain Origin POST to /tx MUST be 403 Forbidden
        let resp = client
            .post(format!("http://{addr}/api/dotwork/sessions/sess-1/tx"))
            .header("Origin", format!("http://dw-surface-main.localhost:{}", addr.port()))
            .header("Content-Type", "application/json")
            .body("{}")
            .send()
            .await
            .unwrap();
        assert_eq!(resp.status(), reqwest::StatusCode::FORBIDDEN);

        // 3. Surface subdomain Host GET /api/dotwork/surface-runtime.js MUST be 200 OK
        let resp = client
            .get(format!("http://{addr}/api/dotwork/surface-runtime.js"))
            .header("Host", format!("dw-surface-main.localhost:{}", addr.port()))
            .send()
            .await
            .unwrap();
        assert_eq!(resp.status(), reqwest::StatusCode::OK);
        assert!(resp
            .headers()
            .get("content-type")
            .and_then(|v| v.to_str().ok())
            .unwrap_or("")
            .contains("javascript"));

        server.abort();
    }

    #[test]
    fn upsert_paperclip_lint_toml_section_preserves_unrelated_sections_and_comments() {
        let existing = r#"# Workspace header comment
[workspace]
name = "demo"

[paperclip]
entry = "src/app.pc"

[paperclip.lint] # old standards
preset = "relaxed"
contrast_policy = "off"

[paperclip.lint.rules]
"no-magic-color" = "off"

[build]
target = "web"
"#;

        let next_section = r#"[paperclip.lint]
preset = "strict"
contrast_policy = "wcag-aaa"

[paperclip.lint.rules]
"optical-concentric-radius" = "warn"
"#;

        let updated = upsert_paperclip_lint_toml_section(existing, next_section);
        assert!(updated.contains("# Workspace header comment"));
        assert!(updated.contains("[workspace]\nname = \"demo\""));
        assert!(updated.contains("[paperclip]\nentry = \"src/app.pc\""));
        assert!(updated.contains("[build]\ntarget = \"web\""));
        assert!(!updated.contains("preset = \"relaxed\""));
        assert!(!updated.contains("contrast_policy = \"off\""));
        assert!(!updated.contains("\"no-magic-color\" = \"off\""));
        assert!(updated.contains("preset = \"strict\""));
        assert!(updated.contains("contrast_policy = \"wcag-aaa\""));
        assert!(updated.contains("\"optical-concentric-radius\" = \"warn\""));
        assert_eq!(updated.matches("[paperclip.lint]").count(), 1);
        assert_eq!(updated.matches("[paperclip.lint.rules]").count(), 1);
        assert!(updated.ends_with('\n'));
    }

    #[tokio::test]
    async fn root_redirects_to_studio_and_legacy_session_ws_routes_are_retired() {
        let store = SessionStore::new(
            crate::designer::LlmDesignerProvider::from_env(),
            crate::vision::AutoVisionProvider::from_env(),
            false,
        );
        let tmp = std::env::temp_dir().join(format!(
            "dotwork-root-redirect-test-{}",
            std::process::id()
        ));
        let _ = std::fs::create_dir_all(&tmp);
        let _ = std::fs::write(tmp.join("index.html"), "<!doctype html><title>Studio</title>");
        store.set_studio_ui_dir(Some(tmp.clone()));

        let app = standalone_session_router(store);
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let server = tokio::spawn(async move {
            let _ = axum::serve(listener, app).await;
        });

        let client = reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .unwrap();

        let root_resp = client
            .get(format!("http://{addr}/?session=demo"))
            .send()
            .await
            .unwrap();
        assert_eq!(root_resp.status(), reqwest::StatusCode::TEMPORARY_REDIRECT);
        assert_eq!(
            root_resp
                .headers()
                .get("location")
                .and_then(|v| v.to_str().ok()),
            Some("/studio/?session=demo")
        );

        // CRK-4: Retired legacy session WS routes must return 404.
        let legacy_bridge = client
            .get(format!("http://{addr}/api/dotwork/sessions/ws"))
            .send()
            .await
            .unwrap();
        assert_eq!(legacy_bridge.status(), reqwest::StatusCode::NOT_FOUND);

        let legacy_session_ws = client
            .get(format!("http://{addr}/api/dotwork/sessions/s1/ws"))
            .send()
            .await
            .unwrap();
        assert_eq!(legacy_session_ws.status(), reqwest::StatusCode::NOT_FOUND);

        server.abort();
        let _ = std::fs::remove_dir_all(&tmp);
    }
}

