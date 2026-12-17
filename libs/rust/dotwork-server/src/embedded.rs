//! Encapsulated in-process session server (single-port HTTP/WS/SSE/MCP) for Rust embedders.
//!
//! Designed for desktop shells (Tauri, native macOS/Windows hosts), CLI tools, and tests that want
//! a full loopback `dotwork-server` without wiring Tokio runtimes or Axum transport boilerplate.
//!
//! ```no_run
//! use dotwork_server::EmbeddedSessionServer;
//!
//! let server = EmbeddedSessionServer::from_env().expect("embedded server");
//! println!("HTTP: {}", server.http_base());
//! println!("WS:   {}", server.ws_url());
//! println!("MCP:  {}", server.mcp_url());
//! // Automatically shuts down the listener when dropped.
//! ```

use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use base64::engine::general_purpose::STANDARD as B64;
use base64::Engine as _;
use serde_json::{json, Value};
use tokio::net::TcpListener;
use tokio::runtime::Runtime;
use tokio::sync::oneshot;

use crate::designer::{DesignerCapabilities, LlmDesignerProvider};
use crate::dotproj::ProjectSourceItem;
use crate::ingest::{AttachmentInput, StyleSuggestionSet, SynthesizedOutput};
use crate::media_export::{ExportArtifact, ExportRequest};
use crate::server::StartError;
use crate::session_routes::standalone_session_router;
use crate::sessions::{OpenSessionInput, ServerCapabilities, SessionStore};
use crate::vision::{AutoVisionProvider, VisionCapabilities};
use crate::watch;

/// A running in-process loopback session server exposing single-port HTTP/WS/SSE/MCP.
///
/// Stopping is automatic on [`Drop`], or explicit via [`EmbeddedSessionServer::stop`].
pub struct EmbeddedSessionServer {
    store: Arc<SessionStore>,
    http_addr: SocketAddr,
    stop_http: Option<oneshot::Sender<()>>,
    watcher: Option<watch::Watching>,
    tasks: Vec<tokio::task::JoinHandle<()>>,
    runtime: Option<Runtime>,
}

impl EmbeddedSessionServer {
    /// Starts an embedded loopback server configured from environment variables
    /// (`GEMINI_API_KEY`, `ANTHROPIC_API_KEY`, `DOTWORK_VISION_PROVIDER`, `DOTWORK_SERVER_PORT`, etc.).
    pub fn from_env() -> Result<Self, StartError> {
        let store = SessionStore::new(
            LlmDesignerProvider::from_env(),
            AutoVisionProvider::from_env(),
            false,
        );
        let port = std::env::var("DOTWORK_SERVER_PORT")
            .ok()
            .and_then(|raw| raw.trim().parse::<u16>().ok())
            .unwrap_or(0);
        Self::spawn_loopback_on_port(store, port)
    }

    /// Starts an embedded loopback server backed by an existing [`SessionStore`].
    ///
    /// Binds one ephemeral loopback port (`127.0.0.1:0`) for HTTP/WS/SSE/MCP.
    pub fn spawn_loopback(store: Arc<SessionStore>) -> Result<Self, StartError> {
        Self::spawn_loopback_on_port(store, 0)
    }

    /// Starts an embedded loopback server bound to `127.0.0.1:<http_port>` (use `0` for an
    /// ephemeral port). Returns [`StartError::InUse`] if `http_port` is already taken.
    pub fn spawn_loopback_on_port(store: Arc<SessionStore>, http_port: u16) -> Result<Self, StartError> {
        let runtime = Runtime::new().map_err(|e| StartError::Io(format!("tokio runtime: {e}")))?;

        let bind_addr = SocketAddr::from(([127, 0, 0, 1], http_port));
        let http_listener = runtime.block_on(async {
            TcpListener::bind(bind_addr).await.map_err(|e| {
                if e.kind() == std::io::ErrorKind::AddrInUse {
                    StartError::InUse(bind_addr)
                } else {
                    StartError::Io(format!("bind http: {e}"))
                }
            })
        })?;

        let http_addr = http_listener
            .local_addr()
            .map_err(|e| StartError::Io(format!("http local_addr: {e}")))?;

        store.set_http_base(format!("http://{http_addr}"));
        store.set_server_mode("embedded");

        let (stop_http, http_shutdown) = oneshot::channel::<()>();

        let http_router = standalone_session_router(store.clone());
        let http_task = runtime.spawn(async move {
            let _ = axum::serve(http_listener, http_router)
                .with_graceful_shutdown(async move {
                    let _ = http_shutdown.await;
                })
                .await;
        });

        let watch_ms = std::env::var("DOTWORK_WATCH_MS")
            .ok()
            .and_then(|raw| raw.trim().parse::<u64>().ok())
            .unwrap_or(300);
        let watcher = (watch_ms > 0)
            .then(|| watch::start_session_pc_watcher(store.clone(), Duration::from_millis(watch_ms.max(20))));

        Ok(Self {
            store,
            http_addr,
            stop_http: Some(stop_http),
            watcher,
            tasks: vec![http_task],
            runtime: Some(runtime),
        })
    }

    /// The shared in-process [`SessionStore`].
    pub fn store(&self) -> &Arc<SessionStore> {
        &self.store
    }

    /// Bound loopback socket address for HTTP/WS/SSE/MCP.
    pub fn http_addr(&self) -> SocketAddr {
        self.http_addr
    }

    /// Base HTTP URL (e.g. `http://127.0.0.1:54321`).
    pub fn http_base(&self) -> String {
        format!("http://{}", self.http_addr)
    }

    /// Unified WebSocket bridge URL (e.g. `ws://127.0.0.1:54321/ws`) for Studio & `pc-lsp`.
    pub fn ws_url(&self) -> String {
        format!("ws://{}/ws", self.http_addr)
    }

    /// Streamable HTTP MCP JSON-RPC endpoint URL.
    pub fn mcp_url(&self) -> String {
        format!("http://{}/mcp", self.http_addr)
    }

    /// Full per-session HTTP endpoint URL to pass to `<DotworkStudio endpoint={...} />`.
    pub fn session_endpoint(&self, session_id: &str) -> String {
        format!("http://{}/api/dotwork/sessions/{session_id}", self.http_addr)
    }

    /// Snapshot of server capabilities (LLM Designer, Vision/CoreML/Qwen, MCP).
    pub fn capabilities(&self) -> ServerCapabilities {
        self.store.capabilities()
    }

    /// Gracefully stops the HTTP/WS listener and drains the background runtime.
    pub fn stop(&mut self) {
        self.watcher.take();
        crate::surface_runner::shutdown_all_runners();
        if let Some(tx) = self.stop_http.take() {
            let _ = tx.send(());
        }
        if let Some(runtime) = self.runtime.as_ref() {
            for task in self.tasks.drain(..) {
                runtime.block_on(async {
                    let _ = tokio::time::timeout(Duration::from_secs(2), task).await;
                });
            }
            let cdp = self.store.cdp_pool().clone();
            runtime.block_on(async {
                let _ = tokio::time::timeout(Duration::from_secs(2), cdp.shutdown()).await;
            });
        }
        if let Some(runtime) = self.runtime.take() {
            runtime.shutdown_timeout(Duration::from_millis(500));
        }
    }
}

impl Drop for EmbeddedSessionServer {
    fn drop(&mut self) {
        self.stop();
    }
}

/// Unified session backend for desktop hosts and Rust embedders:
/// either an in-process [`EmbeddedSessionServer`] OR a healthy already-running loopback
/// `dotwork-server` (e.g. `dotwork-serve --port 8651`) attached over HTTP.
pub enum SessionBackend {
    Embedded(EmbeddedSessionServer),
    Remote {
        http_base: String,
        runtime: Runtime,
        http: reqwest::Client,
    },
}

fn is_healthy_dotwork_server(runtime: &Runtime, http: &reqwest::Client, base: &str) -> bool {
    let url = format!("{}/api/dotwork/health", base.trim_end_matches('/'));
    runtime.block_on(async {
        let Ok(resp) = http
            .get(&url)
            .timeout(Duration::from_millis(500))
            .send()
            .await
        else {
            return false;
        };
        if !resp.status().is_success() {
            return false;
        }
        let Ok(val) = resp.json::<Value>().await else {
            return false;
        };
        val.get("ok").and_then(Value::as_bool) == Some(true)
            && val
                .get("result")
                .and_then(|r| r.get("server"))
                .and_then(Value::as_str)
                == Some("dotwork-server")
    })
}

impl SessionBackend {
    /// Connects to an already-running healthy server when `DOTWORK_SERVER_URL` or
    /// `DOTWORK_SERVER_PORT` is set and occupied by `dotwork-server`; otherwise spawns an
    /// embedded server on `DOTWORK_SERVER_PORT` (or ephemeral `:0` if unset).
    pub fn connect_or_spawn_from_env() -> Result<Self, StartError> {
        if let Ok(raw_url) = std::env::var("DOTWORK_SERVER_URL") {
            let trimmed = raw_url.trim().trim_end_matches('/').to_string();
            if !trimmed.is_empty() {
                let runtime =
                    Runtime::new().map_err(|e| StartError::Io(format!("tokio runtime: {e}")))?;
                let http = reqwest::Client::new();
                if is_healthy_dotwork_server(&runtime, &http, &trimmed) {
                    return Ok(Self::Remote {
                        http_base: trimmed,
                        runtime,
                        http,
                    });
                }
            }
        }
        let port = std::env::var("DOTWORK_SERVER_PORT")
            .ok()
            .and_then(|raw| raw.trim().parse::<u16>().ok())
            .unwrap_or(0);
        Self::connect_or_spawn_on_port(port)
    }

    /// If `port > 0` and a healthy `dotwork-server` is already listening on `127.0.0.1:<port>`,
    /// attaches to it as [`Self::Remote`]; otherwise spawns an [`EmbeddedSessionServer`] on that port.
    pub fn connect_or_spawn_on_port(port: u16) -> Result<Self, StartError> {
        if port > 0 {
            let candidate = format!("http://127.0.0.1:{port}");
            let runtime =
                Runtime::new().map_err(|e| StartError::Io(format!("tokio runtime: {e}")))?;
            let http = reqwest::Client::new();
            if is_healthy_dotwork_server(&runtime, &http, &candidate) {
                return Ok(Self::Remote {
                    http_base: candidate,
                    runtime,
                    http,
                });
            }
        }

        let store = SessionStore::new(
            LlmDesignerProvider::from_env(),
            AutoVisionProvider::from_env(),
            true,
        );
        match EmbeddedSessionServer::spawn_loopback_on_port(store, port) {
            Ok(srv) => Ok(Self::Embedded(srv)),
            Err(StartError::InUse(addr)) if port > 0 => {
                let candidate = format!("http://{addr}");
                let runtime =
                    Runtime::new().map_err(|e| StartError::Io(format!("tokio runtime: {e}")))?;
                let http = reqwest::Client::new();
                if is_healthy_dotwork_server(&runtime, &http, &candidate) {
                    Ok(Self::Remote {
                        http_base: candidate,
                        runtime,
                        http,
                    })
                } else {
                    Err(StartError::InUse(addr))
                }
            }
            Err(e) => Err(e),
        }
    }

    pub fn mode(&self) -> &'static str {
        match self {
            Self::Embedded(_) => "embedded",
            Self::Remote { .. } => "remote",
        }
    }

    pub fn embedded_store(&self) -> Option<Arc<SessionStore>> {
        match self {
            Self::Embedded(srv) => Some(Arc::clone(srv.store())),
            Self::Remote { .. } => None,
        }
    }

    pub fn http_base(&self) -> String {
        match self {
            Self::Embedded(srv) => srv.http_base(),
            Self::Remote { http_base, .. } => http_base.clone(),
        }
    }

    pub fn ws_url(&self) -> String {
        match self {
            Self::Embedded(srv) => srv.ws_url(),
            Self::Remote { http_base, .. } => {
                let ws_base = http_base
                    .trim_end_matches('/')
                    .replacen("https://", "wss://", 1)
                    .replacen("http://", "ws://", 1);
                format!("{ws_base}/ws")
            }
        }
    }

    pub fn mcp_url(&self) -> String {
        format!("{}/mcp", self.http_base())
    }

    pub fn session_endpoint(&self, session_id: &str) -> String {
        format!("{}/api/dotwork/sessions/{session_id}", self.http_base())
    }

    pub fn capabilities(&self) -> ServerCapabilities {
        match self {
            Self::Embedded(srv) => srv.capabilities(),
            Self::Remote {
                http_base,
                runtime,
                http,
            } => {
                let url = format!("{http_base}/api/dotwork/sessions/capabilities");
                runtime
                    .block_on(async {
                        let resp = http.get(&url).send().await.ok()?;
                        let val: Value = resp.json().await.ok()?;
                        serde_json::from_value::<ServerCapabilities>(
                            val.get("capabilities")?.clone(),
                        )
                        .ok()
                    })
                    .unwrap_or(ServerCapabilities {
                        server: "dotwork-server".to_string(),
                        version: env!("CARGO_PKG_VERSION").to_string(),
                        grpc: false,
                        mcp: true,
                        designer: DesignerCapabilities {
                            provider: "remote".to_string(),
                            model: String::new(),
                            ready: false,
                            has_gemini: false,
                            has_anthropic: false,
                            ..Default::default()
                        },
                        vision: VisionCapabilities {
                            provider: "remote".to_string(),
                            ready: false,
                            coreml_available: false,
                            qwen_available: false,
                            ops: Vec::new(),
                            provider_pinned: false,
                        },
                    })
            }
        }
    }

    pub fn open_session(&self, input: OpenSessionInput) -> Result<(String, u64, Value), String> {
        match self {
            Self::Embedded(srv) => srv.store().open_session(input),
            Self::Remote {
                http_base,
                runtime,
                http,
            } => {
                let mut payload = serde_json::Map::new();
                if let Some(t) = input.title {
                    payload.insert("title".to_string(), Value::String(t));
                }
                if let Some(e) = input.engine {
                    payload.insert("engine".to_string(), Value::String(e));
                }
                if let Some(m) = input.render_module_id {
                    payload.insert("renderModuleId".to_string(), Value::String(m));
                }
                if let Some(f) = input.filename {
                    payload.insert("filename".to_string(), Value::String(f));
                }
                if let Some(b) = input.dotwork_bytes {
                    payload.insert("dotworkBase64".to_string(), Value::String(B64.encode(b)));
                }
                if let Some(b) = input.dotproj_bytes {
                    payload.insert("dotprojBase64".to_string(), Value::String(B64.encode(b)));
                }
                if let Some(p) = input.source_path {
                    payload.insert(
                        "sourcePath".to_string(),
                        Value::String(p.display().to_string()),
                    );
                }
                let url = format!("{http_base}/api/dotwork/sessions");
                runtime.block_on(async {
                    let resp = http
                        .post(&url)
                        .json(&Value::Object(payload))
                        .send()
                        .await
                        .map_err(|e| format!("remote open_session: {e}"))?;
                    let val: Value = resp
                        .json()
                        .await
                        .map_err(|e| format!("remote open_session json: {e}"))?;
                    if val.get("ok").and_then(Value::as_bool) != Some(true) {
                        return Err(val
                            .get("error")
                            .and_then(Value::as_str)
                            .unwrap_or("remote open_session failed")
                            .to_string());
                    }
                    let sid = val
                        .get("sessionId")
                        .and_then(Value::as_str)
                        .ok_or_else(|| "missing sessionId".to_string())?
                        .to_string();
                    let rev = val.get("rev").and_then(Value::as_u64).unwrap_or(1);
                    let snap = val.get("snapshot").cloned().unwrap_or(Value::Null);
                    Ok((sid, rev, snap))
                })
            }
        }
    }

    pub fn export_dotproj(
        &self,
        session_id: &str,
        preview_png: Option<Vec<u8>>,
    ) -> Result<Vec<u8>, String> {
        match self {
            Self::Embedded(srv) => srv.store().export_dotproj(session_id, preview_png),
            Self::Remote {
                http_base,
                runtime,
                http,
            } => {
                let url = format!("{http_base}/api/dotwork/sessions/{session_id}/export-dotproj");
                let body = match preview_png {
                    Some(png) => json!({ "previewPngBase64": B64.encode(png) }),
                    None => json!({}),
                };
                runtime.block_on(async {
                    let resp = http
                        .post(&url)
                        .json(&body)
                        .send()
                        .await
                        .map_err(|e| format!("remote export_dotproj: {e}"))?;
                    let val: Value = resp
                        .json()
                        .await
                        .map_err(|e| format!("remote export_dotproj json: {e}"))?;
                    if val.get("ok").and_then(Value::as_bool) != Some(true) {
                        return Err(val
                            .get("error")
                            .and_then(Value::as_str)
                            .unwrap_or("remote export_dotproj failed")
                            .to_string());
                    }
                    let b64 = val
                        .get("dotprojBase64")
                        .and_then(Value::as_str)
                        .ok_or_else(|| "missing dotprojBase64".to_string())?;
                    B64.decode(b64)
                        .map_err(|e| format!("decode dotprojBase64: {e}"))
                })
            }
        }
    }

    /// Persist a session directly to an exploded directory-backed `.dotproj` without
    /// ZIP-compressing and immediately ZIP-decompressing on embedded sessions.
    pub fn save_dotproj_dir(
        &self,
        session_id: &str,
        dir: &std::path::Path,
        preview_png: Option<Vec<u8>>,
        preservation: crate::dotproj::ActivePreservation,
    ) -> Result<(), String> {
        match self {
            Self::Embedded(srv) => {
                let archive = srv.store().build_dotproj_archive(session_id, preview_png)?;
                archive.write_dir_with_options(dir, preservation)
            }
            Self::Remote { .. } => {
                let bytes = self.export_dotproj(session_id, preview_png)?;
                let archive = crate::dotproj::DotprojArchive::from_bytes(&bytes)?;
                archive.write_dir_with_options(dir, preservation)
            }
        }
    }

    pub fn close_session(&self, session_id: &str) -> Result<(), String> {
        match self {
            Self::Embedded(srv) => srv.store().close_session(session_id),
            Self::Remote {
                http_base,
                runtime,
                http,
            } => {
                let url = format!("{http_base}/api/dotwork/sessions/{session_id}");
                runtime.block_on(async {
                    let resp = http
                        .delete(&url)
                        .send()
                        .await
                        .map_err(|e| format!("remote close_session: {e}"))?;
                    let val: Value = resp
                        .json()
                        .await
                        .map_err(|e| format!("remote close_session json: {e}"))?;
                    if val.get("ok").and_then(Value::as_bool) != Some(true) {
                        return Err(val
                            .get("error")
                            .and_then(Value::as_str)
                            .unwrap_or("remote close_session failed")
                            .to_string());
                    }
                    Ok(())
                })
            }
        }
    }

    pub fn ingest_attachments(
        &self,
        session_id: &str,
        inputs: Vec<AttachmentInput>,
        author: &str,
    ) -> Result<(Vec<ProjectSourceItem>, StyleSuggestionSet, Value), String> {
        match self {
            Self::Embedded(srv) => srv.store().ingest_attachments(session_id, inputs, author),
            Self::Remote {
                http_base,
                runtime,
                http,
            } => {
                let attachments: Vec<Value> = inputs
                    .into_iter()
                    .map(|item| {
                        let mut obj = serde_json::Map::new();
                        obj.insert("filename".to_string(), Value::String(item.filename));
                        if let Some(bytes) = item.bytes {
                            obj.insert("dataBase64".to_string(), Value::String(B64.encode(bytes)));
                        }
                        if let Some(p) = item.disk_path {
                            obj.insert("path".to_string(), Value::String(p.display().to_string()));
                        }
                        if let Some(mt) = item.media_type {
                            obj.insert("mediaType".to_string(), Value::String(mt));
                        }
                        if let Some(role) = item.role {
                            if let Ok(rv) = serde_json::to_value(role) {
                                obj.insert("role".to_string(), rv);
                            }
                        }
                        if let Some(note) = item.note {
                            obj.insert("note".to_string(), Value::String(note));
                        }
                        Value::Object(obj)
                    })
                    .collect();
                let url = format!("{http_base}/api/dotwork/sessions/{session_id}/sources");
                runtime.block_on(async {
                    let resp = http
                        .post(&url)
                        .json(&json!({ "author": author, "attachments": attachments }))
                        .send()
                        .await
                        .map_err(|e| format!("remote ingest_attachments: {e}"))?;
                    let val: Value = resp
                        .json()
                        .await
                        .map_err(|e| format!("remote ingest_attachments json: {e}"))?;
                    if val.get("ok").and_then(Value::as_bool) != Some(true) {
                        return Err(val
                            .get("error")
                            .and_then(Value::as_str)
                            .unwrap_or("remote ingest_attachments failed")
                            .to_string());
                    }
                    let added: Vec<ProjectSourceItem> = serde_json::from_value(
                        val.get("added").cloned().unwrap_or_else(|| json!([])),
                    )
                    .map_err(|e| format!("parse added sources: {e}"))?;
                    let suggestions: StyleSuggestionSet = serde_json::from_value(
                        val.get("styleSuggestions")
                            .cloned()
                            .unwrap_or(Value::Null),
                    )
                    .map_err(|e| format!("parse styleSuggestions: {e}"))?;
                    let snap = val.get("snapshot").cloned().unwrap_or(Value::Null);
                    Ok((added, suggestions, snap))
                })
            }
        }
    }

    pub async fn synthesize_style_with_options(
        &self,
        session_id: &str,
        style_id: &str,
        author: &str,
        art_direction: Option<String>,
    ) -> Result<(SynthesizedOutput, Value), String> {
        match self {
            Self::Embedded(srv) => {
                srv.store()
                    .synthesize_style_with_options(session_id, style_id, author, art_direction)
                    .await
            }
            Self::Remote {
                http_base, http, ..
            } => {
                let url = format!("{http_base}/api/dotwork/sessions/{session_id}/synthesize");
                let resp = http
                    .post(&url)
                    .json(&json!({
                        "styleId": style_id,
                        "author": author,
                        "artDirection": art_direction,
                    }))
                    .send()
                    .await
                    .map_err(|e| format!("remote synthesize_style: {e}"))?;
                let val: Value = resp
                    .json()
                    .await
                    .map_err(|e| format!("remote synthesize_style json: {e}"))?;
                if val.get("ok").and_then(Value::as_bool) != Some(true) {
                    return Err(val
                        .get("error")
                        .and_then(Value::as_str)
                        .unwrap_or("remote synthesize_style failed")
                        .to_string());
                }
                let synth = SynthesizedOutput {
                    style_id: val
                        .get("styleId")
                        .and_then(Value::as_str)
                        .unwrap_or(style_id)
                        .to_string(),
                    engine: val
                        .get("engine")
                        .and_then(Value::as_str)
                        .unwrap_or("particle")
                        .to_string(),
                    render_module_id: val
                        .get("renderModuleId")
                        .and_then(Value::as_str)
                        .map(str::to_string),
                    book_json: None,
                    pc_entries: serde_json::from_value(
                        val.get("pcEntries").cloned().unwrap_or_else(|| json!([])),
                    )
                    .unwrap_or_default(),
                    pc_files: Default::default(),
                    preview_png: None,
                    staged_variations: Vec::new(),
                    summary: val
                        .get("summary")
                        .and_then(Value::as_str)
                        .unwrap_or_default()
                        .to_string(),
                    quick_replies: serde_json::from_value(
                        val.get("quickReplies")
                            .cloned()
                            .unwrap_or_else(|| json!([])),
                    )
                    .unwrap_or_default(),
                };
                let snap = val.get("snapshot").cloned().unwrap_or(Value::Null);
                Ok((synth, snap))
            }
        }
    }

    pub async fn export_media_remote(
        http_base: &str,
        session_id: &str,
        request: &ExportRequest,
    ) -> Result<ExportArtifact, String> {
        let client = reqwest::Client::new();
        let url = format!("{http_base}/api/dotwork/sessions/{session_id}/export");
        let resp = client
            .post(&url)
            .json(request)
            .send()
            .await
            .map_err(|e| format!("remote export_media: {e}"))?;
        let val: Value = resp
            .json()
            .await
            .map_err(|e| format!("remote export_media json: {e}"))?;
        if val.get("ok").and_then(Value::as_bool) != Some(true) {
            return Err(val
                .get("error")
                .and_then(Value::as_str)
                .unwrap_or("remote export_media failed")
                .to_string());
        }
        let data_b64 = val
            .get("dataBase64")
            .and_then(Value::as_str)
            .ok_or_else(|| "missing dataBase64".to_string())?;
        let bytes = B64
            .decode(data_b64)
            .map_err(|e| format!("decode dataBase64: {e}"))?;
        Ok(ExportArtifact {
            filename: val
                .get("filename")
                .and_then(Value::as_str)
                .unwrap_or("export.bin")
                .to_string(),
            mime_type: val
                .get("mimeType")
                .and_then(Value::as_str)
                .unwrap_or("application/octet-stream")
                .to_string(),
            format: request.format,
            bytes,
            frame_count: val.get("frameCount").and_then(Value::as_u64).unwrap_or(1) as usize,
            width: val.get("width").and_then(Value::as_u64).map(|n| n as u32),
            height: val.get("height").and_then(Value::as_u64).map(|n| n as u32),
            loop_mode: request.timeline.loop_mode,
        })
    }
}
