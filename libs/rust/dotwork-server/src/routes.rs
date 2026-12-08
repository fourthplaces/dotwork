//! HTTP/WS router and security guard for `dotwork-server`.
//!
//! Enforces loopback `Host` (DNS-rebinding defense), `Origin` allowlist, `Sec-Fetch-Site`
//! cross-site refusal, strict `Content-Type` on POST bodies, `DefaultBodyLimit`, and
//! `Cache-Control: no-store` / `X-Content-Type-Options: nosniff` / `Referrer-Policy: no-referrer`
//! across all `/api/dotwork/*`, `/ws`, `/mcp`, and `/studio/*` routes.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

use axum::extract::{DefaultBodyLimit, Request, State};
use axum::http::{header, HeaderMap, HeaderValue, Method, StatusCode, Uri};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::{Json, Router};
use serde_json::{json, Value};

use crate::config::ServerConfig;
use crate::designer::LlmDesignerProvider;
use crate::session_routes::{attach_cors, session_routes_inner};
use crate::sessions::SessionStore;
use crate::vision::AutoVisionProvider;

/// Maximum HTTP request body size (64 MB for media attachments / `.dotwork` imports).
pub const MAX_BODY: usize = 64 * 1024 * 1024;

/// Shared state mounted on [`router`].
#[derive(Clone)]
pub struct App {
    config: Arc<ServerConfig>,
    ticks: Arc<AtomicU64>,
    sessions: Arc<SessionStore>,
}

impl App {
    pub fn new(config: Arc<ServerConfig>, ticks: Arc<AtomicU64>) -> App {
        let sessions = SessionStore::new(
            LlmDesignerProvider::from_env(),
            AutoVisionProvider::from_env(),
            false,
        );
        sessions.set_allowed_roots(config.roots.clone());
        sessions.set_server_mode("standalone");
        sessions.set_studio_ui_dir(config.resolved_ui_dir());
        if config.bind.port() != 0 {
            sessions.set_http_base(format!("http://{}", config.bind));
        }
        App::with_sessions(config, ticks, sessions)
    }

    pub fn with_sessions(
        config: Arc<ServerConfig>,
        ticks: Arc<AtomicU64>,
        sessions: Arc<SessionStore>,
    ) -> App {
        App { config, ticks, sessions }
    }

    pub fn config(&self) -> &ServerConfig {
        &self.config
    }

    pub fn sessions(&self) -> &Arc<SessionStore> {
        &self.sessions
    }
}

/// Unified HTTP/WS/MCP router over `app` with loopback `Host`/`Origin` guard and security headers.
pub fn router(app: App) -> Router {
    let sessions = app.sessions.clone();
    Router::new()
        .route("/api/dotwork/health", get(health))
        .with_state(app.clone())
        .merge(session_routes_inner(sessions))
        .fallback(not_found)
        .layer(DefaultBodyLimit::max(MAX_BODY))
        .layer(middleware::from_fn_with_state(app, guard))
}

fn json_error(status: StatusCode, code: &'static str, error: impl Into<String>) -> Response {
    (
        status,
        Json(json!({
            "ok": false,
            "code": code,
            "error": error.into(),
        })),
    )
        .into_response()
}

fn header_text(headers: &HeaderMap, name: header::HeaderName) -> Option<&str> {
    headers.get(name).and_then(|value| value.to_str().ok())
}

fn refuse(config: &ServerConfig, method: &Method, uri: &Uri, headers: &HeaderMap) -> Option<Response> {
    let host = header_text(headers, header::HOST).or_else(|| uri.authority().map(|a| a.as_str()));
    if !host.is_some_and(|h| config.admits_host(h)) {
        return Some(json_error(
            StatusCode::FORBIDDEN,
            "denied",
            format!(
                "This server answers only requests for localhost (Host was {}). Start it with --allow-host to add a name.",
                host.unwrap_or("missing")
            ),
        ));
    }
    if let Some(origin) = headers.get(header::ORIGIN) {
        let origin = origin.to_str().unwrap_or("");
        if !config.admits_origin(origin) {
            return Some(json_error(
                StatusCode::FORBIDDEN,
                "denied",
                format!("This server answers only pages from localhost, not {origin}."),
            ));
        }
    }
    let is_surface_iframe_nav = *method == Method::GET
        && host.is_some_and(crate::session_routes::is_surface_subdomain_host)
        && crate::session_routes::is_read_only_surface_route(method, uri.path())
        && header_text(headers, header::HeaderName::from_static("sec-fetch-dest")) == Some("iframe")
        && header_text(headers, header::HeaderName::from_static("sec-fetch-mode")) == Some("navigate")
        && header_text(headers, header::REFERER).is_none_or(|r| config.admits_origin(r));
    if header_text(headers, header::HeaderName::from_static("sec-fetch-site")) == Some("cross-site")
        && !is_surface_iframe_nav
    {
        return Some(json_error(
            StatusCode::FORBIDDEN,
            "denied",
            "This server answers no cross-site requests.",
        ));
    }
    if method == Method::POST {
        let path = uri.path();
        let is_binary_import = path.ends_with("/import-dotwork");
        let is_binary_upload = path.ends_with("/blobs") || path.ends_with("/avatars");
        let ct = header_text(headers, header::CONTENT_TYPE).unwrap_or("");
        let essence = ct.split(';').next().unwrap_or("").trim();
        let is_safe_blob_ct = matches!(
            essence.to_ascii_lowercase().as_str(),
            "application/octet-stream"
                | "image/png"
                | "image/jpeg"
                | "image/webp"
                | "image/gif"
                | "application/pdf"
                | "audio/mpeg"
                | "audio/wav"
                | "video/mp4"
        );
        let ok_type = essence.eq_ignore_ascii_case("application/json")
            || (is_binary_import && essence.eq_ignore_ascii_case("application/octet-stream"))
            || (is_binary_upload && is_safe_blob_ct);
        if !ok_type {
            return Some(json_error(
                StatusCode::UNSUPPORTED_MEDIA_TYPE,
                "bad_request",
                "Send the body as Content-Type: application/json.",
            ));
        }
    }
    None
}

async fn guard(State(app): State<App>, request: Request, next: Next) -> Response {
    let origin = request
        .headers()
        .get(header::ORIGIN)
        .and_then(|v| v.to_str().ok())
        .map(str::to_string);
    let allowed_origin = origin.as_deref().filter(|o| app.config.admits_origin(o));

    if request.method() == Method::OPTIONS {
        let mut resp = StatusCode::NO_CONTENT.into_response();
        attach_cors(resp.headers_mut(), allowed_origin);
        return resp;
    }

    let mut response = match refuse(&app.config, request.method(), request.uri(), request.headers()) {
        Some(refused) => refused,
        None => {
            if !crate::session_routes::is_public_unauthenticated_route(
                request.method(),
                request.uri().path(),
            ) {
                let sec = app.sessions.security_config();
                let auth_hdr = header_text(request.headers(), header::AUTHORIZATION);
                let q_tok = crate::session_routes::extract_query_token(request.uri().query());
                if let Err(err) = sec.verify_bearer(auth_hdr, q_tok.as_deref()) {
                    let mut resp = json_error(StatusCode::UNAUTHORIZED, "unauthorized", err);
                    let headers = resp.headers_mut();
                    attach_cors(headers, allowed_origin);
                    headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
                    headers.insert(
                        header::X_CONTENT_TYPE_OPTIONS,
                        HeaderValue::from_static("nosniff"),
                    );
                    headers.insert(header::REFERRER_POLICY, HeaderValue::from_static("no-referrer"));
                    return resp;
                }
            }
            next.run(request).await
        }
    };
    let headers = response.headers_mut();
    attach_cors(headers, allowed_origin);
    headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    headers.insert(header::X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff"));
    headers.insert(header::REFERRER_POLICY, HeaderValue::from_static("no-referrer"));
    response
}

async fn not_found(uri: Uri) -> Response {
    json_error(
        StatusCode::NOT_FOUND,
        "not_found",
        format!("No route {}. GET /api/dotwork/health lists them.", uri.path()),
    )
}

async fn health(State(app): State<App>) -> Json<Value> {
    let roots: Vec<String> = app
        .config
        .roots
        .iter()
        .map(|p| p.display().to_string())
        .collect();
    Json(json!({
        "ok": true,
        "result": {
            "server": "dotwork-server",
            "version": env!("CARGO_PKG_VERSION"),
            "roots": roots,
            "routes": crate::ROUTES,
            "sessions": app.sessions.list_sessions().len(),
            "watching": app.config.poll_interval.is_some(),
            "watchTicks": app.ticks.load(Ordering::Relaxed),
        }
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mk_headers(pairs: &[(&str, &str)]) -> HeaderMap {
        let mut h = HeaderMap::new();
        for (k, v) in pairs {
            h.insert(
                header::HeaderName::from_bytes(k.as_bytes()).unwrap(),
                HeaderValue::from_str(v).unwrap(),
            );
        }
        h
    }

    #[test]
    fn surface_cross_site_iframe_navigation_admits_loopback_and_blocks_fetch_or_evil_referer() {
        let config = ServerConfig::default();
        let uri: Uri = "/api/dotwork/sessions/sess-1/surface/arcade-spa/app.pc"
            .parse()
            .unwrap();

        // Real browser 127.0.0.1 / tauri://localhost -> dw-surface-*.localhost iframe navigation
        let iframe_headers = mk_headers(&[
            ("host", "dw-surface-gauntlet.localhost:8659"),
            ("sec-fetch-site", "cross-site"),
            ("sec-fetch-dest", "iframe"),
            ("sec-fetch-mode", "navigate"),
            ("referer", "http://127.0.0.1:5199/"),
        ]);
        assert!(
            refuse(&config, &Method::GET, &uri, &iframe_headers).is_none(),
            "read-only cross-site iframe navigation from loopback to dw-surface-*.localhost should pass"
        );

        // No Referer (e.g. Referrer-Policy: no-referrer) still passes because CSP frame-ancestors guards embedding
        let no_ref_headers = mk_headers(&[
            ("host", "dw-surface-gauntlet.localhost:8659"),
            ("sec-fetch-site", "cross-site"),
            ("sec-fetch-dest", "iframe"),
            ("sec-fetch-mode", "navigate"),
        ]);
        assert!(refuse(&config, &Method::GET, &uri, &no_ref_headers).is_none());

        // External evil.example Referer is refused immediately
        let evil_ref_headers = mk_headers(&[
            ("host", "dw-surface-gauntlet.localhost:8659"),
            ("sec-fetch-site", "cross-site"),
            ("sec-fetch-dest", "iframe"),
            ("sec-fetch-mode", "navigate"),
            ("referer", "https://evil.example/"),
        ]);
        assert!(refuse(&config, &Method::GET, &uri, &evil_ref_headers).is_some());

        // Cross-site fetch() (not iframe navigate) is refused
        let fetch_headers = mk_headers(&[
            ("host", "dw-surface-gauntlet.localhost:8659"),
            ("sec-fetch-site", "cross-site"),
            ("sec-fetch-dest", "empty"),
            ("sec-fetch-mode", "cors"),
        ]);
        assert!(refuse(&config, &Method::GET, &uri, &fetch_headers).is_some());

        // Cross-site POST /tx is refused
        let tx_uri: Uri = "/api/dotwork/sessions/sess-1/tx".parse().unwrap();
        let tx_headers = mk_headers(&[
            ("host", "dw-surface-gauntlet.localhost:8659"),
            ("sec-fetch-site", "cross-site"),
            ("sec-fetch-dest", "iframe"),
            ("sec-fetch-mode", "navigate"),
            ("content-type", "application/json"),
        ]);
        assert!(refuse(&config, &Method::POST, &tx_uri, &tx_headers).is_some());
    }

    #[tokio::test]
    async fn main_router_guard_enforces_bearer_token_and_keeps_health_public() {
        let app = App::new(Arc::new(ServerConfig::default()), Arc::new(AtomicU64::new(0)));
        app.sessions().set_security_config(crate::channel::ChannelSecurityConfig {
            bearer_token: Some("routes-secret-41".into()),
            ..Default::default()
        });
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let srv = tokio::spawn(async move {
            let _ = axum::serve(listener, router(app)).await;
        });

        let client = reqwest::Client::new();
        assert_eq!(
            client
                .get(format!("http://{addr}/api/dotwork/health"))
                .send()
                .await
                .unwrap()
                .status(),
            200
        );
        assert_eq!(
            client
                .get(format!("http://{addr}/api/dotwork/sessions"))
                .send()
                .await
                .unwrap()
                .status(),
            401
        );
        assert_eq!(
            client
                .get(format!("http://{addr}/api/dotwork/sessions"))
                .header("Authorization", "Bearer routes-secret-41")
                .send()
                .await
                .unwrap()
                .status(),
            200
        );
        srv.abort();
    }
}
