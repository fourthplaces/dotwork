use super::*;

pub(super) async fn gzip_response_middleware(
    req: axum::extract::Request,
    next: axum::middleware::Next,
) -> Response {
    let accepts_gzip = req
        .headers()
        .get(header::ACCEPT_ENCODING)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|v| {
            v.split(',')
                .any(|part| part.split(';').next().unwrap_or("").trim().eq_ignore_ascii_case("gzip"))
        });
    let is_upgrade = req.headers().contains_key(header::UPGRADE);
    let resp = next.run(req).await;
    if !accepts_gzip || is_upgrade || resp.status() != StatusCode::OK {
        return resp;
    }
    if resp.headers().contains_key(header::CONTENT_ENCODING) {
        return resp;
    }
    let is_compressible = resp
        .headers()
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|ct| {
            let mime = ct.split(';').next().unwrap_or("").trim();
            mime.eq_ignore_ascii_case("application/json")
                || mime.eq_ignore_ascii_case("text/javascript")
                || mime.eq_ignore_ascii_case("application/javascript")
                || mime.eq_ignore_ascii_case("text/css")
                || mime.eq_ignore_ascii_case("text/html")
        });
    if !is_compressible {
        return resp;
    }
    let (mut parts, body) = resp.into_parts();
    let Ok(bytes) = axum::body::to_bytes(body, 64 * 1024 * 1024).await else {
        return Response::from_parts(parts, axum::body::Body::empty());
    };
    if bytes.len() < 1024 {
        return Response::from_parts(parts, axum::body::Body::from(bytes));
    }
    let compressed = {
        use flate2::{write::GzEncoder, Compression};
        use std::io::Write as _;
        let mut enc = GzEncoder::new(Vec::with_capacity(bytes.len() / 4), Compression::fast());
        if enc.write_all(&bytes).is_ok() {
            enc.finish().ok()
        } else {
            None
        }
    };
    match compressed {
        Some(gz) if gz.len() < bytes.len() => {
            parts
                .headers
                .insert(header::CONTENT_ENCODING, header::HeaderValue::from_static("gzip"));
            parts
                .headers
                .append(header::VARY, header::HeaderValue::from_static("accept-encoding"));
            if let Ok(len_val) = header::HeaderValue::from_str(&gz.len().to_string()) {
                parts.headers.insert(header::CONTENT_LENGTH, len_val);
            }
            Response::from_parts(parts, axum::body::Body::from(gz))
        }
        _ => Response::from_parts(parts, axum::body::Body::from(bytes)),
    }
}

pub(super) fn extract_host_name(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.contains("://") {
        crate::config::parse_origin_host(trimmed).unwrap_or_default()
    } else {
        crate::config::parse_authority_host(trimmed).unwrap_or_default()
    }
}

pub fn is_surface_subdomain_host(host_or_origin: &str) -> bool {
    let host = extract_host_name(host_or_origin);
    host.starts_with("dw-surface-") && host.ends_with(".localhost")
}

/// Routes intentionally readable without a Dotwork bearer token when `DOTWORK_AUTH_TOKEN` is set.
pub fn is_public_unauthenticated_route(method: &Method, path: &str) -> bool {
    if !matches!(*method, Method::GET | Method::HEAD) {
        return false;
    }
    path == "/"
        || path == "/api/dotwork/health"
        || path == "/api/dotwork/surface-runtime.js"
        || path == "/api/dotwork/live-bar.js"
        || path.starts_with("/api/dotwork/avatars/")
        || path == "/studio"
        || path == "/studio/"
        || path.starts_with("/studio/")
}

pub(super) fn percent_decode_query_value(raw: &str) -> String {
    let bytes = raw.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            let hi = (bytes[i + 1] as char).to_digit(16);
            let lo = (bytes[i + 2] as char).to_digit(16);
            if let (Some(h), Some(l)) = (hi, lo) {
                out.push(((h << 4) | l) as u8);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Extract optional `?token=...` query parameter (percent-decoded, used by WS/SSE/iframe requests).
pub fn extract_query_token(query: Option<&str>) -> Option<String> {
    let q = query?;
    for pair in q.split('&') {
        if let Some((k, v)) = pair.split_once('=') {
            if k == "token" {
                let decoded = percent_decode_query_value(v);
                let trimmed = decoded.trim();
                if !trimmed.is_empty() {
                    return Some(trimmed.to_string());
                }
            }
        }
    }
    None
}

/// Shared cross-site check: only allow `Sec-Fetch-Site: cross-site` for read-only iframe
/// navigations to isolated `dw-surface-*.localhost` hosts (and never from a disallowed `Referer`).
pub(crate) fn is_allowed_cross_site_surface_iframe(
    method: &Method,
    path: &str,
    host: Option<&str>,
    headers: &HeaderMap,
    admit_referer: impl FnOnce(&str) -> bool,
) -> bool {
    *method == Method::GET
        && host.is_some_and(is_surface_subdomain_host)
        && is_read_only_surface_route(method, path)
        && headers
            .get(header::HeaderName::from_static("sec-fetch-dest"))
            .and_then(|v| v.to_str().ok())
            == Some("iframe")
        && headers
            .get(header::HeaderName::from_static("sec-fetch-mode"))
            .and_then(|v| v.to_str().ok())
            == Some("navigate")
        && headers
            .get(header::REFERER)
            .and_then(|v| v.to_str().ok())
            .is_none_or(admit_referer)
}

/// Shared centralized bearer check invoked by both `routes::guard` and `standalone_security_middleware`.
pub(crate) fn enforce_request_bearer(
    sec: &crate::channel::ChannelSecurityConfig,
    method: &Method,
    uri: &axum::http::Uri,
    headers: &HeaderMap,
) -> Result<(), String> {
    if is_public_unauthenticated_route(method, uri.path()) {
        return Ok(());
    }
    let auth_hdr = headers
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok());
    let q_tok = extract_query_token(uri.query());
    sec.verify_bearer(auth_hdr, q_tok.as_deref())
}

pub fn is_read_only_surface_route(method: &Method, path: &str) -> bool {
    if !matches!(*method, Method::GET | Method::HEAD | Method::OPTIONS) {
        return false;
    }
    if path == "/api/dotwork/surface-runtime.js" {
        return true;
    }
    let Some(rest) = path.strip_prefix("/api/dotwork/sessions/") else {
        return false;
    };
    let Some((session_id, tail)) = rest.split_once('/') else {
        return false;
    };
    if session_id.is_empty() {
        return false;
    }
    tail == "events"
        || tail.starts_with("surface/")
        || tail.starts_with("engines-esm/")
        || tail.starts_with("code-esm/")
        || tail.starts_with("assets/")
        || tail.starts_with("pc-compile/")
}

pub fn is_mutating_method(method: &Method) -> bool {
    !matches!(*method, Method::GET | Method::HEAD | Method::OPTIONS)
}

pub(super) fn extract_session_id_from_path(path: &str) -> Option<&str> {
    let rest = path.strip_prefix("/api/dotwork/sessions/")?;
    let (sid, _) = rest.split_once('/')?;
    if sid.is_empty() { None } else { Some(sid) }
}

pub(super) fn extract_referer_session_id(referer: &str) -> Option<&str> {
    let after_scheme = referer.split_once("://").map(|(_, r)| r).unwrap_or(referer);
    let path_start = after_scheme.find('/')?;
    let path = after_scheme[path_start..].split('?').next().unwrap_or("");
    extract_session_id_from_path(path)
}

/// Shared strict POST Content-Type guard invoked by both `routes::guard` and `standalone_security_middleware`.
/// Blocks browser simple-request CSRF (`text/plain`, `application/x-www-form-urlencoded`,
/// `multipart/form-data`) while admitting `application/json`, explicit binary upload/import MIME
/// types, and authenticated zero-length empty-body POSTs (no `Content-Type` + `Content-Length: 0`).
pub(crate) fn validate_post_content_type(
    method: &Method,
    path: &str,
    headers: &HeaderMap,
) -> Result<(), &'static str> {
    if *method != Method::POST {
        return Ok(());
    }
    let raw_ct = headers.get(header::CONTENT_TYPE).and_then(|v| v.to_str().ok());
    if raw_ct.is_none() {
        let zero_len = headers
            .get(header::CONTENT_LENGTH)
            .and_then(|v| v.to_str().ok())
            .map(str::trim)
            == Some("0");
        if zero_len {
            return Ok(());
        }
    }
    let ct = raw_ct.unwrap_or("");
    let essence = ct.split(';').next().unwrap_or("").trim();
    let is_binary_import = path.ends_with("/import-dotwork");
    let is_binary_upload = path.ends_with("/blobs") || path.ends_with("/avatars");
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
        return Err("Send the body as Content-Type: application/json.");
    }
    Ok(())
}

/// Shared security response headers attached by both `routes::guard` and `standalone_security_middleware`.
pub(crate) fn attach_security_headers(headers: &mut HeaderMap) {
    headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    headers.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    headers.insert(
        header::REFERRER_POLICY,
        HeaderValue::from_static("no-referrer"),
    );
}

/// Single unified HTTP security gate shared by `routes::guard` (full server) and
/// `standalone_security_middleware` (embedded/Tauri/standalone router).
///
/// Enforces Host (DNS-rebinding), Origin allowlist, Sec-Fetch-Site cross-site refusal,
/// bearer token auth (when `sec` is provided), and strict POST Content-Type validation.
pub(crate) fn check_http_security_gate<H, O>(
    method: &Method,
    uri: &axum::http::Uri,
    headers: &HeaderMap,
    sec: Option<&crate::channel::ChannelSecurityConfig>,
    allow_null_origin_on_readonly: bool,
    validate_host: H,
    admits_origin: O,
) -> Option<(StatusCode, &'static str, String)>
where
    H: FnOnce(Option<&str>) -> Result<(), String>,
    O: Fn(&str) -> bool,
{
    let host_hdr = headers
        .get(header::HOST)
        .and_then(|v| v.to_str().ok())
        .or_else(|| uri.authority().map(|a| a.as_str()));
    if let Err(err) = validate_host(host_hdr) {
        return Some((StatusCode::FORBIDDEN, "denied", err));
    }
    if let Some(origin) = headers
        .get(header::ORIGIN)
        .and_then(|v| v.to_str().ok())
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        let null_allowed =
            allow_null_origin_on_readonly && origin.eq_ignore_ascii_case("null") && !is_mutating_method(method);
        if !null_allowed && !admits_origin(origin) {
            return Some((
                StatusCode::FORBIDDEN,
                "denied",
                format!("Rejected disallowed Origin \"{origin}\"."),
            ));
        }
    }
    let sec_fetch_site = headers
        .get(header::HeaderName::from_static("sec-fetch-site"))
        .and_then(|v| v.to_str().ok());
    if sec_fetch_site == Some("cross-site")
        && !is_allowed_cross_site_surface_iframe(
            method,
            uri.path(),
            host_hdr,
            headers,
            |referer| {
                // Extract exact `scheme://authority` origin from full Referer URL so allowlists
                // match exact origins (never vulnerable to `https://ok.com.evil.com` prefix bugs).
                let origin_part = if let Some((scheme, rest)) = referer.split_once("://") {
                    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
                    format!("{scheme}://{authority}")
                } else {
                    referer.to_string()
                };
                admits_origin(&origin_part)
            },
        )
    {
        return Some((
            StatusCode::FORBIDDEN,
            "denied",
            "This server refuses cross-site requests.".to_string(),
        ));
    }
    if let Some(sec_cfg) = sec {
        if let Err(err) = enforce_request_bearer(sec_cfg, method, uri, headers) {
            return Some((StatusCode::UNAUTHORIZED, "unauthorized", err));
        }
    }
    // M29 (`P0-02`, `P2-01`): Single router-level proxy-auth & Viewer mutation gate covering EVERY
    // non-public route (sessions, feedback, MCP SSE/RPC, history, explorations, uploads).
    if !is_public_unauthenticated_route(method, uri.path()) {
        let is_channel_ws_grant_opt_in = uri.path().starts_with("/api/dotwork/workspaces/")
            && uri.path().ends_with("/channel")
            && std::env::var("DOTWORK_ALLOW_GRANT_ONLY_IN_PROXY_MODE")
                .ok()
                .as_deref()
                == Some("1");
        if !is_channel_ws_grant_opt_in {
            match crate::channel_routes::verify_proxy_principal_strict(headers) {
                crate::channel_routes::ProxyAuthResolution::Invalid(reason) => {
                    return Some((StatusCode::UNAUTHORIZED, "unauthorized", reason));
                }
                crate::channel_routes::ProxyAuthResolution::Verified(proxy) => {
                    // MCP uses `POST /mcp` for both read-only and mutating JSON-RPC tools and
                    // enforces `ToolPolicy::Viewer` per tool inside `mcp/dispatch.rs`. Every
                    // other mutating HTTP route is denied to `Viewer` right at the router boundary!
                    let is_mcp_rpc =
                        uri.path() == "/mcp" || uri.path() == "/api/dotwork/mcp";
                    if is_mutating_method(method)
                        && !is_mcp_rpc
                        && crate::channel_routes::principal_from_proxy(&proxy).policy
                            == crate::channel::ChannelPolicy::Viewer
                    {
                        return Some((
                            StatusCode::FORBIDDEN,
                            "forbidden",
                            "Forbidden: Viewer role is read-only and cannot invoke mutating HTTP routes."
                                .to_string(),
                        ));
                    }
                }
                crate::channel_routes::ProxyAuthResolution::Standalone => {}
            }
        }
    }
    if let Err(msg) = validate_post_content_type(method, uri.path(), headers) {
        return Some((
            StatusCode::UNSUPPORTED_MEDIA_TYPE,
            "bad_request",
            msg.to_string(),
        ));
    }
    None
}

pub(super) async fn standalone_security_middleware(
    request: axum::extract::Request,
    next: axum::middleware::Next,
    store: Arc<SessionStore>,
    extra_origins: Arc<Vec<String>>,
) -> Response {
    let sec = store.security_config();
    let admits_origin = |o: &str| -> bool {
        is_loopback_origin(o)
            || sec
                .allowed_origins
                .iter()
                .any(|a| a.eq_ignore_ascii_case(o))
            || extra_origins
                .iter()
                .any(|a| a == "*" || a.eq_ignore_ascii_case(o))
    };
    let origin = request
        .headers()
        .get(header::ORIGIN)
        .and_then(|v| v.to_str().ok())
        .map(str::to_string);
    let allowed_origin = origin.as_deref().filter(|o| admits_origin(o));

    if request.method() == Method::OPTIONS {
        let mut resp = StatusCode::NO_CONTENT.into_response();
        attach_cors(resp.headers_mut(), allowed_origin);
        return resp;
    }

    let mut resp = match check_http_security_gate(
        request.method(),
        request.uri(),
        request.headers(),
        Some(&sec),
        true,
        |h| sec.validate_host(h),
        &admits_origin,
    ) {
        Some((status, _code, msg)) => err_json(status, msg),
        None => next.run(request).await,
    };
    attach_cors(resp.headers_mut(), allowed_origin);
    attach_security_headers(resp.headers_mut());
    resp
}

pub(super) async fn surface_host_isolation_middleware(
    request: axum::extract::Request,
    next: axum::middleware::Next,
    store: Arc<SessionStore>,
) -> Response {
    let host_header = request
        .headers()
        .get(header::HOST)
        .and_then(|v| v.to_str().ok())
        .map(str::trim);
    let host_is_surface = host_header.map(is_surface_subdomain_host).unwrap_or(false);
    let origin_header = request
        .headers()
        .get(header::ORIGIN)
        .and_then(|v| v.to_str().ok())
        .map(str::trim);
    let origin_is_surface = origin_header.map(is_surface_subdomain_host).unwrap_or(false);
    let origin_is_null = origin_header
        .map(|o| o.eq_ignore_ascii_case("null"))
        .unwrap_or(false);

    if origin_is_null && is_mutating_method(request.method()) {
        return err_json(
            StatusCode::FORBIDDEN,
            "Sandboxed null origins may not invoke mutating session or workspace routes.",
        );
    }

    if host_is_surface || origin_is_surface {
        if !is_read_only_surface_route(request.method(), request.uri().path()) {
            return err_json(
                StatusCode::FORBIDDEN,
                "Isolated surface origins may only access read-only surface, ESM, asset, and event routes.",
            );
        }
        // Server-bound `dw-surface-<token>.localhost` -> `session_id` isolation (immune to
        // `Referrer-Policy: no-referrer` stripping the `Referer` header).
        let surface_host = if origin_is_surface {
            origin_header.map(extract_host_name).unwrap_or_default()
        } else {
            host_header.map(extract_host_name).unwrap_or_default()
        };
        if let Some(target_sid) = extract_session_id_from_path(request.uri().path()) {
            let is_surface_doc = request
                .uri()
                .path()
                .strip_prefix(&format!("/api/dotwork/sessions/{target_sid}/"))
                .is_some_and(|tail| tail.starts_with("surface/"));
            if is_surface_doc {
                if let Err(msg) = store.bind_surface_host(&surface_host, target_sid) {
                    return err_json(StatusCode::FORBIDDEN, msg);
                }
            } else if let Err(msg) = store.check_surface_host_session(&surface_host, target_sid) {
                return err_json(StatusCode::FORBIDDEN, msg);
            }
            // Defense-in-depth Referer check when present.
            if let Some(referer) = request
                .headers()
                .get(header::REFERER)
                .and_then(|v| v.to_str().ok())
            {
                if is_surface_subdomain_host(referer) {
                    if let Some(ref_sid) = extract_referer_session_id(referer) {
                        if ref_sid != target_sid {
                            return err_json(
                                StatusCode::FORBIDDEN,
                                "Isolated surface origin may not read resources from another session.",
                            );
                        }
                    }
                }
            }
        }
    }

    next.run(request).await
}

pub fn is_loopback_origin(origin: &str) -> bool {
    let Ok(host) = crate::config::parse_origin_host(origin) else {
        return false;
    };
    host == "localhost"
        || host == "127.0.0.1"
        || host == "::1"
        || host == "tauri.localhost"
        || host.ends_with(".localhost")
}

pub fn attach_cors(headers: &mut HeaderMap, origin: Option<&str>) {
    if let Some(o) = origin {
        if let Ok(val) = HeaderValue::from_str(o) {
            headers.insert(header::ACCESS_CONTROL_ALLOW_ORIGIN, val);
            headers.insert(
                header::ACCESS_CONTROL_ALLOW_METHODS,
                HeaderValue::from_static("GET, POST, PUT, DELETE, OPTIONS"),
            );
            headers.insert(
                header::ACCESS_CONTROL_ALLOW_HEADERS,
                HeaderValue::from_static("Content-Type, Authorization, X-Dotwork-Filename, X-Dotwork-Window, Mcp-Session-Id"),
            );
            headers.insert(
                header::ACCESS_CONTROL_EXPOSE_HEADERS,
                HeaderValue::from_static("Mcp-Session-Id"),
            );
        }
    }
}

