//! Universal, target-agnostic external `SurfaceRunner` process broker and binary WebSocket proxy.
//!
//! `dotwork-server` stays completely blind to platform toolchains (`swiftc`, `kotlinc`, `adb`,
//! `flutter`, etc.). Each target engine registers a [`SurfaceRunnerBackend`] (e.g. `runners::swiftui`,
//! future `runners::compose`, or external `engines/<name>/runner` binaries). This module simply:
//! 1. Supervises active loopback runner processes (`127.0.0.1:<ephemeralPort>`) with LRU eviction
//!    and guaranteed child-process cleanup on drop/eviction.
//! 2. Proxies authenticated WebSocket connections bidirectionally (binary video/PNG frames +
//!    JSON geometry rects & input events) between Dotwork Studio and the loopback runner.

use std::collections::{BTreeMap, VecDeque};
use std::path::{Component, Path, PathBuf};
use std::process::Stdio;
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

use axum::extract::ws::{Message as AxumWsMsg, WebSocket, WebSocketUpgrade};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use futures_util::{SinkExt, StreamExt};
use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::{Child, Command};
use tokio::sync::Semaphore;
use tokio_tungstenite::tungstenite::Message as TungWsMsg;

const MAX_ACTIVE_RUNNERS: usize = 4;
const MAX_CONCURRENT_STREAM_WS: usize = 32;
const READY_TIMEOUT_SECS: u64 = 12;
const IDLE_REAP_TTL: Duration = Duration::from_secs(180);

/// Input passed by `dotwork-server` to a target-specific [`SurfaceRunnerBackend`].
#[derive(Debug, Clone)]
pub struct SurfaceRunnerLaunch {
    pub target_id: String,
    pub compiled_payload: Value,
    pub pc_path: Option<PathBuf>,
    pub component: Option<String>,
    pub width: u32,
    pub height: u32,
    pub scale: f64,
    pub color_scheme: String,
}

/// Prepared executable command returned by a [`SurfaceRunnerBackend`].
#[derive(Debug, Clone)]
pub struct PreparedRunner {
    /// Stable cache key for reusing an already-running runner process (e.g. `swiftui:<sha256>`).
    pub cache_key: String,
    /// Binary path to spawn.
    pub program: PathBuf,
    /// Command-line arguments (should include `--port <port>` or accept port as first arg).
    pub args: Vec<String>,
    /// Optional working directory.
    pub cwd: Option<PathBuf>,
    /// Optional environment variables passed to the runner process.
    pub env: BTreeMap<String, String>,
}

/// Error returned when preparing or launching a target runner fails.
#[derive(Debug, Clone)]
pub struct SurfaceRunnerError {
    pub message: String,
    pub diagnostics: Vec<Value>,
    pub unavailable: bool,
}

/// Viewport device preset declared by a surface runner (e.g. iPhone/iPad or Pixel/Tablet).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SurfacePresetDescriptor {
    pub id: String,
    pub label: String,
    pub width: u32,
    pub height: u32,
    #[serde(default = "default_preset_scale")]
    pub scale: f64,
    #[serde(default = "default_preset_corner_radius")]
    pub corner_radius: u32,
}

fn default_preset_scale() -> f64 {
    2.0
}

fn default_preset_corner_radius() -> u32 {
    24
}

/// Declarative native primitive element names owned by a target engine (e.g. SwiftUI `VStack`/
/// `HStack`/`Text`/`Image(systemName:)` or Compose `Column`/`Row`/`Text`/`Image`), so Studio and
/// `@dotwork/code-runtime` stay 100% free of target-ID conditionals.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SurfacePrimitivesDescriptor {
    pub stack: String,
    pub row: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub overlay: Option<String>,
    pub text: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon_arg_name: Option<String>,
}

/// Target-agnostic runner capabilities & device presets advertised in session snapshots so
/// Studio shells never hardcode target IDs.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SurfaceRunnerDescriptor {
    pub target_id: String,
    pub label: String,
    pub category_label: String,
    pub plural_label: String,
    pub supports_stream: bool,
    pub supports_snapshot: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub presets: Vec<SurfacePresetDescriptor>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub primitives: Option<SurfacePrimitivesDescriptor>,
}

/// Target-specific adapter trait. Implementations live outside the broker (e.g. `runners/swiftui.rs`).
pub trait SurfaceRunnerBackend: Send + Sync {
    fn target_id(&self) -> &'static str;
    fn descriptor(&self) -> SurfaceRunnerDescriptor;
    fn prepare(&self, req: &SurfaceRunnerLaunch) -> Result<PreparedRunner, SurfaceRunnerError>;
}

struct ActiveRunner {
    cache_key: String,
    port: u16,
    child: Child,
    last_used: Instant,
    active_clients: usize,
    idle_since: Option<Instant>,
}

impl ActiveRunner {
    fn is_alive(&mut self) -> bool {
        matches!(self.child.try_wait(), Ok(None))
    }

    fn kill_now(&mut self) {
        let _ = self.child.start_kill();
    }
}

impl Drop for ActiveRunner {
    fn drop(&mut self) {
        self.kill_now();
    }
}

struct RunnerBroker {
    runners: Mutex<VecDeque<ActiveRunner>>,
    ws_slots: Arc<Semaphore>,
}

impl RunnerBroker {
    fn new() -> Self {
        Self {
            runners: Mutex::new(VecDeque::new()),
            ws_slots: Arc::new(Semaphore::new(MAX_CONCURRENT_STREAM_WS)),
        }
    }

    fn mark_client_connected(&self, port: u16) {
        let mut guard = self.runners.lock();
        if let Some(entry) = guard.iter_mut().find(|r| r.port == port) {
            entry.active_clients += 1;
            entry.idle_since = None;
            entry.last_used = Instant::now();
        }
    }

    fn mark_client_disconnected(&self, port: u16) {
        let mut guard = self.runners.lock();
        if let Some(entry) = guard.iter_mut().find(|r| r.port == port) {
            entry.active_clients = entry.active_clients.saturating_sub(1);
            if entry.active_clients == 0 {
                entry.idle_since = Some(Instant::now());
            }
        }
    }

    fn reap_idle_with_ttl(&self, ttl: Duration) -> usize {
        let now = Instant::now();
        let mut guard = self.runners.lock();
        let mut reaped = 0usize;
        let mut idx = 0usize;
        while idx < guard.len() {
            let should_reap = {
                let entry = &mut guard[idx];
                !entry.is_alive()
                    || (entry.active_clients == 0
                        && entry
                            .idle_since
                            .is_some_and(|since| now.saturating_duration_since(since) >= ttl))
            };
            if should_reap {
                if let Some(mut removed) = guard.remove(idx) {
                    removed.kill_now();
                    reaped += 1;
                }
            } else {
                idx += 1;
            }
        }
        reaped
    }

    async fn ensure_running(&self, prepared: PreparedRunner) -> Result<u16, SurfaceRunnerError> {
        // 1. Check if an identical live runner is already running.
        {
            let mut guard = self.runners.lock();
            if let Some(pos) = guard.iter().position(|r| r.cache_key == prepared.cache_key) {
                if let Some(mut entry) = guard.remove(pos) {
                    if entry.is_alive() {
                        let port = entry.port;
                        entry.last_used = Instant::now();
                        guard.push_back(entry);
                        return Ok(port);
                    }
                    entry.kill_now();
                }
            }
        }

        // 2. Pick a free loopback port & spawn the runner binary cleanly.
        let port = pick_free_loopback_port().map_err(|e| SurfaceRunnerError {
            message: format!("Failed to allocate loopback port for surface runner: {e}"),
            diagnostics: Vec::new(),
            unavailable: false,
        })?;

        let mut cmd = Command::new(&prepared.program);
        for arg in &prepared.args {
            if arg == "{port}" {
                cmd.arg(port.to_string());
            } else {
                cmd.arg(arg);
            }
        }
        if let Some(cwd) = &prepared.cwd {
            cmd.current_dir(cwd);
        }
        for (k, v) in &prepared.env {
            cmd.env(k, v);
        }
        cmd.stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true);

        let mut child = cmd.spawn().map_err(|e| SurfaceRunnerError {
            message: format!(
                "Failed to launch surface runner `{}`: {e}",
                prepared.program.display()
            ),
            diagnostics: Vec::new(),
            unavailable: false,
        })?;

        let stdout = child.stdout.take().ok_or_else(|| SurfaceRunnerError {
            message: "Surface runner stdout pipe unavailable".to_string(),
            diagnostics: Vec::new(),
            unavailable: false,
        })?;

        // Wait for `READY port=<N>` line from stdout.
        let mut reader = BufReader::new(stdout).lines();
        let ready_port = tokio::time::timeout(Duration::from_secs(READY_TIMEOUT_SECS), async {
            while let Ok(Some(line)) = reader.next_line().await {
                if let Some(rest) = line.trim().strip_prefix("READY port=") {
                    if let Ok(parsed) = rest.trim().parse::<u16>() {
                        return Ok(parsed);
                    }
                }
            }
            Err("Surface runner exited before signaling READY".to_string())
        })
        .await;

        let bound_port = match ready_port {
            Ok(Ok(p)) => p,
            Ok(Err(msg)) => {
                let _ = child.start_kill();
                return Err(SurfaceRunnerError {
                    message: msg,
                    diagnostics: Vec::new(),
                    unavailable: false,
                });
            }
            Err(_) => {
                let _ = child.start_kill();
                return Err(SurfaceRunnerError {
                    message: "Timed out waiting for surface runner READY signal".to_string(),
                    diagnostics: Vec::new(),
                    unavailable: false,
                });
            }
        };

        // Drain stdout in background so child never blocks on a full stdout pipe.
        tokio::spawn(async move {
            while let Ok(Some(_)) = reader.next_line().await {}
        });

        // Register in LRU pool and evict oldest if over cap.
        {
            let mut guard = self.runners.lock();
            while guard.len() >= MAX_ACTIVE_RUNNERS {
                if let Some(mut evicted) = guard.pop_front() {
                    evicted.kill_now();
                }
            }
            guard.push_back(ActiveRunner {
                cache_key: prepared.cache_key,
                port: bound_port,
                child,
                last_used: Instant::now(),
                active_clients: 0,
                idle_since: Some(Instant::now()),
            });
        }

        Ok(bound_port)
    }
}

fn broker() -> &'static RunnerBroker {
    static BROKER: OnceLock<RunnerBroker> = OnceLock::new();
    let b = BROKER.get_or_init(RunnerBroker::new);
    static REAPER_STARTED: OnceLock<()> = OnceLock::new();
    REAPER_STARTED.get_or_init(|| {
        if let Ok(handle) = tokio::runtime::Handle::try_current() {
            handle.spawn(async move {
                let mut tick = tokio::time::interval(Duration::from_secs(30));
                loop {
                    tick.tick().await;
                    broker().reap_idle_with_ttl(IDLE_REAP_TTL);
                }
            });
        }
    });
    b
}

fn pick_free_loopback_port() -> std::io::Result<u16> {
    let listener = std::net::TcpListener::bind("127.0.0.1:0")?;
    Ok(listener.local_addr()?.port())
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ExternalRunnerManifest {
    target_id: String,
    #[serde(default)]
    label: Option<String>,
    #[serde(default)]
    category_label: Option<String>,
    #[serde(default)]
    plural_label: Option<String>,
    #[serde(default)]
    presets: Vec<SurfacePresetDescriptor>,
    #[serde(default)]
    primitives: Option<SurfacePrimitivesDescriptor>,
    #[serde(default)]
    runtime: Option<String>,
    entry: String,
    #[serde(default)]
    args: Vec<String>,
}

/// Describe the active surface runner for `(target_id, pc_path)` (checking external
/// `engines/*/runner.json` manifests first, then built-in adapters) so designers mount
/// `defineStreamSurfacePlugin` generically with zero target hardcoding.
pub fn describe_runner(target_id: &str, pc_path: Option<&Path>) -> Option<SurfaceRunnerDescriptor> {
    if let Some(pc_file) = pc_path {
        if let Some(start_dir) = pc_file.parent() {
            let mut cur = Some(start_dir);
            for _ in 0..3 {
                if let Some(d) = cur {
                    let eng = d.join("engines");
                    if let Ok(entries) = std::fs::read_dir(&eng) {
                        let mut subdirs: Vec<PathBuf> = entries
                            .filter_map(|e| e.ok().map(|de| de.path()))
                            .filter(|p| p.is_dir())
                            .collect();
                        subdirs.sort();
                        for engine_dir in subdirs {
                            let manifest_path = engine_dir.join("runner.json");
                            if let Ok(raw) = std::fs::read_to_string(&manifest_path) {
                                if let Ok(m) = serde_json::from_str::<ExternalRunnerManifest>(&raw) {
                                    if m.target_id.trim() == target_id
                                        && is_safe_relative_entry(&m.entry)
                                    {
                                        return Some(SurfaceRunnerDescriptor {
                                            target_id: target_id.to_string(),
                                            label: m.label.unwrap_or_else(|| target_id.to_string()),
                                            category_label: m
                                                .category_label
                                                .unwrap_or_else(|| "Native".to_string()),
                                            plural_label: m
                                                .plural_label
                                                .unwrap_or_else(|| "Screens".to_string()),
                                            supports_stream: true,
                                            supports_snapshot: false,
                                            presets: m.presets,
                                            primitives: m.primitives,
                                        });
                                    }
                                }
                            }
                        }
                    }
                    cur = d.parent();
                }
            }
        }
    }
    resolve_backend(target_id).map(|b| b.descriptor())
}

fn is_safe_relative_entry(raw: &str) -> bool {
    let p = Path::new(raw);
    !raw.trim().is_empty()
        && !p.is_absolute()
        && p.components()
            .all(|c| matches!(c, Component::Normal(_) | Component::CurDir))
}

fn is_allowed_runtime(runtime: &str) -> bool {
    matches!(runtime, "node" | "python3" | "java" | "swift")
}

/// Discover a workspace/project-declared external runner inside `engines/<name>/runner.json`
/// for `req.target_id` with strict path-traversal and interpreter allowlist enforcement.
pub fn discover_external_runner(
    req: &SurfaceRunnerLaunch,
) -> Result<Option<PreparedRunner>, SurfaceRunnerError> {
    let Some(pc_file) = req.pc_path.as_deref() else {
        return Ok(None);
    };
    let Some(start_dir) = pc_file.parent() else {
        return Ok(None);
    };

    // Search `<pc_dir>/engines/*/runner.json` up to 2 ancestor levels (project root -> workspace).
    let mut search_roots = Vec::new();
    let mut cur = Some(start_dir);
    for _ in 0..3 {
        if let Some(d) = cur {
            let eng = d.join("engines");
            if eng.is_dir() {
                search_roots.push(eng);
            }
            cur = d.parent();
        }
    }

    for eng_root in search_roots {
        let Ok(entries) = std::fs::read_dir(&eng_root) else {
            continue;
        };
        let mut subdirs: Vec<PathBuf> = entries
            .filter_map(|e| e.ok().map(|de| de.path()))
            .filter(|p| p.is_dir())
            .collect();
        subdirs.sort();

        for engine_dir in subdirs {
            let manifest_path = engine_dir.join("runner.json");
            if !manifest_path.is_file() {
                continue;
            }
            let raw = std::fs::read_to_string(&manifest_path).map_err(|e| SurfaceRunnerError {
                message: format!("Failed to read {}: {e}", manifest_path.display()),
                diagnostics: Vec::new(),
                unavailable: false,
            })?;
            let manifest: ExternalRunnerManifest =
                serde_json::from_str(&raw).map_err(|e| SurfaceRunnerError {
                    message: format!("Invalid runner manifest {}: {e}", manifest_path.display()),
                    diagnostics: Vec::new(),
                    unavailable: false,
                })?;
            if manifest.target_id.trim() != req.target_id {
                continue;
            }
            if !is_safe_relative_entry(&manifest.entry) {
                return Err(SurfaceRunnerError {
                    message: format!(
                        "Refusing unsafe external runner entry `{}` (must stay inside engine dir).",
                        manifest.entry
                    ),
                    diagnostics: Vec::new(),
                    unavailable: false,
                });
            }
            let canon_dir = std::fs::canonicalize(&engine_dir).map_err(|e| SurfaceRunnerError {
                message: format!("Failed to resolve engine dir: {e}"),
                diagnostics: Vec::new(),
                unavailable: false,
            })?;
            let entry_path = canon_dir.join(&manifest.entry);
            let canon_entry = std::fs::canonicalize(&entry_path).map_err(|e| SurfaceRunnerError {
                message: format!(
                    "External runner entry `{}` not found: {e}",
                    entry_path.display()
                ),
                diagnostics: Vec::new(),
                unavailable: false,
            })?;
            if !canon_entry.starts_with(&canon_dir) || !canon_entry.is_file() {
                return Err(SurfaceRunnerError {
                    message: format!(
                        "Refusing external runner `{}` outside engine directory.",
                        manifest.entry
                    ),
                    diagnostics: Vec::new(),
                    unavailable: false,
                });
            }

            let entry_bytes = std::fs::read(&canon_entry).unwrap_or_default();
            let payload_json = serde_json::to_string(&req.compiled_payload).unwrap_or_default();
            let mut hasher = Sha256::new();
            hasher.update(req.target_id.as_bytes());
            hasher.update(b"\n---ENTRY---\n");
            hasher.update(&entry_bytes);
            hasher.update(b"\n---PAYLOAD---\n");
            hasher.update(payload_json.as_bytes());
            let hash_hex = format!("{:x}", hasher.finalize());
            let short = &hash_hex[..20];

            let cache_dir = std::env::temp_dir().join("dotwork-surface-runners");
            let _ = std::fs::create_dir_all(&cache_dir);
            let payload_file = cache_dir.join(format!("payload-{short}.json"));
            let _ = std::fs::write(&payload_file, payload_json.as_bytes());

            let (program, mut args) = match manifest.runtime.as_deref().map(str::trim) {
                Some(rt) if !rt.is_empty() => {
                    if !is_allowed_runtime(rt) {
                        return Err(SurfaceRunnerError {
                            message: format!(
                                "Refusing unsupported external runner runtime `{rt}` (allowed: node, python3, java, swift)."
                            ),
                            diagnostics: Vec::new(),
                            unavailable: false,
                        });
                    }
                    (PathBuf::from(rt), vec![canon_entry.to_string_lossy().into_owned()])
                }
                _ => (canon_entry.clone(), Vec::new()),
            };
            if manifest.args.is_empty() {
                args.push("{port}".to_string());
            } else {
                args.extend(manifest.args);
            }

            let mut env = BTreeMap::new();
            env.insert("DOTWORK_TARGET_ID".to_string(), req.target_id.clone());
            env.insert(
                "DOTWORK_COMPILED_JSON".to_string(),
                payload_file.to_string_lossy().into_owned(),
            );
            env.insert(
                "DOTWORK_PC_PATH".to_string(),
                pc_file.to_string_lossy().into_owned(),
            );

            return Ok(Some(PreparedRunner {
                cache_key: format!("ext:{}:{short}", req.target_id),
                program,
                args,
                cwd: Some(canon_dir),
                env,
            }));
        }
    }
    Ok(None)
}

/// Resolve a registered built-in [`SurfaceRunnerBackend`] by `target_id`.
pub fn resolve_backend(target_id: &str) -> Option<&'static dyn SurfaceRunnerBackend> {
    crate::runners::resolve_runner_backend(target_id)
}

/// Prepare the target runner (checking external `engines/*/runner.json` first, then built-in
/// adapters). When `ws` is `Some(upgrade)`, starts/reuses the loopback runner and upgrades into
/// a bidirectional binary+JSON WebSocket tunnel. When `ws` is `None` (plain HTTP `GET` preflight),
/// returns the exact same single-source-of-truth compile status & structured diagnostics as JSON.
pub async fn handle_surface_stream_request(
    ws: Option<WebSocketUpgrade>,
    req: SurfaceRunnerLaunch,
) -> Response {
    let req_clone = req.clone();
    let prepared_res = tokio::task::spawn_blocking(move || {
        if let Some(ext) = discover_external_runner(&req_clone)? {
            return Ok(ext);
        }
        let Some(backend) = resolve_backend(&req_clone.target_id) else {
            return Err(SurfaceRunnerError {
                message: format!(
                    "No live surface stream runner registered for target \"{}\".",
                    req_clone.target_id
                ),
                diagnostics: Vec::new(),
                unavailable: true,
            });
        };
        backend.prepare(&req_clone)
    })
    .await;

    let prepared = match prepared_res {
        Ok(Ok(p)) => p,
        Ok(Err(err)) => {
            let status = if err.unavailable {
                StatusCode::NOT_IMPLEMENTED
            } else {
                StatusCode::UNPROCESSABLE_ENTITY
            };
            return (
                status,
                Json(json!({
                    "ok": false,
                    "error": err.message,
                    "diagnostics": err.diagnostics,
                    "unavailable": err.unavailable,
                })),
            )
                .into_response();
        }
        Err(join_err) => {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({
                    "ok": false,
                    "error": format!("Surface runner compile task failed: {join_err}"),
                })),
            )
                .into_response();
        }
    };

    let Some(ws) = ws else {
        return (
            StatusCode::OK,
            Json(json!({
                "ok": true,
                "targetId": req.target_id,
                "cacheKey": prepared.cache_key,
            })),
        )
            .into_response();
    };

    let port = match broker().ensure_running(prepared).await {
        Ok(p) => p,
        Err(err) => {
            return (
                StatusCode::BAD_GATEWAY,
                Json(json!({
                    "ok": false,
                    "error": err.message,
                    "diagnostics": err.diagnostics,
                })),
            )
                .into_response();
        }
    };

    let initial_width = req.width;
    let initial_height = req.height;
    let initial_scale = req.scale;
    let initial_scheme = req.color_scheme;
    let initial_component = req.component;

    ws.max_message_size(16 * 1024 * 1024)
        .on_upgrade(move |socket| async move {
            proxy_bidirectional(
                socket,
                port,
                initial_width,
                initial_height,
                initial_scale,
                initial_scheme,
                initial_component,
            )
            .await;
        })
        .into_response()
}

async fn proxy_bidirectional(
    client_ws: WebSocket,
    runner_port: u16,
    width: u32,
    height: u32,
    scale: f64,
    color_scheme: String,
    component: Option<String>,
) {
    let Ok(_permit) = broker().ws_slots.clone().try_acquire_owned() else {
        return;
    };
    struct ClientLease(u16);
    impl Drop for ClientLease {
        fn drop(&mut self) {
            broker().mark_client_disconnected(self.0);
        }
    }
    broker().mark_client_connected(runner_port);
    let _client_lease = ClientLease(runner_port);

    let upstream_url = format!("ws://127.0.0.1:{runner_port}/");
    let Ok((mut upstream_ws, _)) = tokio_tungstenite::connect_async(&upstream_url).await else {
        return;
    };

    // Push initial viewport, appearance, and optional component selection immediately.
    let init_resize = json!({
        "type": "resize",
        "width": width,
        "height": height,
        "scale": scale,
    })
    .to_string();
    let _ = upstream_ws.send(TungWsMsg::Text(init_resize.into())).await;

    let init_scheme = json!({
        "type": "colorScheme",
        "value": color_scheme,
    })
    .to_string();
    let _ = upstream_ws.send(TungWsMsg::Text(init_scheme.into())).await;

    if let Some(comp) = component.filter(|c| !c.trim().is_empty()) {
        let init_comp = json!({
            "type": "component",
            "name": comp,
        })
        .to_string();
        let _ = upstream_ws.send(TungWsMsg::Text(init_comp.into())).await;
    }

    let (mut client_tx, mut client_rx) = client_ws.split();
    let (mut up_tx, mut up_rx) = upstream_ws.split();

    let c2u = tokio::spawn(async move {
        while let Some(Ok(msg)) = client_rx.next().await {
            let mapped = match msg {
                AxumWsMsg::Text(t) => TungWsMsg::Text(t.to_string().into()),
                AxumWsMsg::Binary(b) => TungWsMsg::Binary(b.to_vec().into()),
                AxumWsMsg::Ping(p) => TungWsMsg::Ping(p.to_vec().into()),
                AxumWsMsg::Pong(p) => TungWsMsg::Pong(p.to_vec().into()),
                AxumWsMsg::Close(_) => {
                    let _ = up_tx.send(TungWsMsg::Close(None)).await;
                    break;
                }
            };
            if up_tx.send(mapped).await.is_err() {
                break;
            }
        }
    });

    let u2c = tokio::spawn(async move {
        while let Some(Ok(msg)) = up_rx.next().await {
            let mapped = match msg {
                TungWsMsg::Text(t) => AxumWsMsg::Text(t.to_string().into()),
                TungWsMsg::Binary(b) => AxumWsMsg::Binary(b.to_vec().into()),
                TungWsMsg::Ping(p) => AxumWsMsg::Ping(p.to_vec().into()),
                TungWsMsg::Pong(p) => AxumWsMsg::Pong(p.to_vec().into()),
                TungWsMsg::Close(_) => {
                    let _ = client_tx.send(AxumWsMsg::Close(None)).await;
                    break;
                }
                TungWsMsg::Frame(_) => continue,
            };
            if client_tx.send(mapped).await.is_err() {
                break;
            }
        }
    });

    tokio::select! {
        _ = c2u => {},
        _ = u2c => {},
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_launch(pc_path: PathBuf, target_id: &str) -> SurfaceRunnerLaunch {
        SurfaceRunnerLaunch {
            target_id: target_id.to_string(),
            compiled_payload: json!({ "kotlin": "@Composable fun App() {}" }),
            pc_path: Some(pc_path),
            component: None,
            width: 412,
            height: 915,
            scale: 2.0,
            color_scheme: "dark".to_string(),
        }
    }

    #[test]
    fn external_runner_discovers_valid_manifest_and_writes_payload() {
        let dir = tempfile::tempdir().unwrap();
        let pc_file = dir.path().join("app.pc");
        std::fs::write(&pc_file, "target compose\n").unwrap();
        let eng_dir = dir.path().join("engines").join("compose");
        std::fs::create_dir_all(&eng_dir).unwrap();
        std::fs::write(eng_dir.join("runner.mjs"), "console.log('READY port=0');\n").unwrap();
        std::fs::write(
            eng_dir.join("runner.json"),
            r#"{ "targetId": "compose", "runtime": "node", "entry": "runner.mjs", "args": ["{port}"] }"#,
        )
        .unwrap();

        let prepared = discover_external_runner(&sample_launch(pc_file, "compose"))
            .expect("valid manifest")
            .expect("runner found");
        assert_eq!(prepared.program, PathBuf::from("node"));
        assert!(prepared.cache_key.starts_with("ext:compose:"));
        assert!(prepared.env.contains_key("DOTWORK_COMPILED_JSON"));
        assert!(Path::new(prepared.env.get("DOTWORK_COMPILED_JSON").unwrap()).is_file());
    }

    #[test]
    fn external_runner_rejects_path_traversal_and_shell_runtimes() {
        let dir = tempfile::tempdir().unwrap();
        let pc_file = dir.path().join("app.pc");
        std::fs::write(&pc_file, "target compose\n").unwrap();
        let eng_dir = dir.path().join("engines").join("compose");
        std::fs::create_dir_all(&eng_dir).unwrap();
        std::fs::write(eng_dir.join("runner.mjs"), "").unwrap();

        // 1. Path traversal MUST be rejected
        std::fs::write(
            eng_dir.join("runner.json"),
            r#"{ "targetId": "compose", "runtime": "node", "entry": "../../evil.js" }"#,
        )
        .unwrap();
        let err = discover_external_runner(&sample_launch(pc_file.clone(), "compose")).unwrap_err();
        assert!(err.message.contains("unsafe"));

        // 2. Shell interpreter (`sh`/`bash`) MUST be rejected
        std::fs::write(
            eng_dir.join("runner.json"),
            r#"{ "targetId": "compose", "runtime": "bash", "entry": "runner.mjs" }"#,
        )
        .unwrap();
        let err = discover_external_runner(&sample_launch(pc_file, "compose")).unwrap_err();
        assert!(err.message.contains("unsupported"));
    }

    #[tokio::test]
    async fn broker_reaps_idle_zero_client_runners_but_preserves_active_ones() {
        let broker = RunnerBroker::new();
        let child_active = Command::new("sleep")
            .arg("30")
            .kill_on_drop(true)
            .spawn()
            .expect("spawn active sleep");
        let child_idle = Command::new("sleep")
            .arg("30")
            .kill_on_drop(true)
            .spawn()
            .expect("spawn idle sleep");

        {
            let mut guard = broker.runners.lock();
            guard.push_back(ActiveRunner {
                cache_key: "active".to_string(),
                port: 41001,
                child: child_active,
                last_used: Instant::now(),
                active_clients: 1,
                idle_since: None,
            });
            guard.push_back(ActiveRunner {
                cache_key: "idle".to_string(),
                port: 41002,
                child: child_idle,
                last_used: Instant::now(),
                active_clients: 0,
                idle_since: Some(Instant::now() - Duration::from_secs(10)),
            });
        }

        let reaped = broker.reap_idle_with_ttl(Duration::from_secs(5));
        assert_eq!(reaped, 1);
        assert_eq!(broker.runners.lock().len(), 1);
        assert_eq!(broker.runners.lock()[0].cache_key, "active");

        // Disconnecting last client marks idle_since and allows reaping once TTL elapses
        broker.mark_client_disconnected(41001);
        let reaped2 = broker.reap_idle_with_ttl(Duration::from_secs(0));
        assert_eq!(reaped2, 1);
        assert!(broker.runners.lock().is_empty());
    }
}

