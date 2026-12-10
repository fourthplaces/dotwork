//! Universal, target-agnostic external `SurfaceRunner` process broker and binary WebSocket proxy.
//!
//! `dotwork-server` stays completely blind to platform toolchains (`swiftc`, `kotlinc`, `adb`,
//! `flutter`, etc.). Each target engine registers a [`SurfaceRunnerBackend`] (e.g. `runners::swiftui`,
//! future `runners::compose`, or external `engines/<name>/runner` binaries). This module simply:
//! 1. Supervises active loopback runner processes (`127.0.0.1:<ephemeralPort>`) with LRU eviction
//!    and guaranteed child-process cleanup on drop/eviction.
//! 2. Proxies authenticated WebSocket connections bidirectionally (binary video/PNG frames +
//!    JSON geometry rects & input events) between Dotwork Studio and the loopback runner.

use std::collections::{BTreeMap, HashMap, VecDeque};
use std::path::{Component, Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

use axum::extract::ws::{Message as AxumWsMsg, WebSocket, WebSocketUpgrade};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use collab_guard::{BatonHolder, BatonSnapshot, ControlBaton, PrincipalKind};
use futures_util::{SinkExt, StreamExt};
use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::process::{Child, ChildStdin, Command};
use tokio::sync::{broadcast, Semaphore};
use tokio_tungstenite::tungstenite::Message as TungWsMsg;

const MAX_ACTIVE_RUNNERS: usize = 4;
const MAX_CONCURRENT_STREAM_WS: usize = 32;
const READY_TIMEOUT_SECS: u64 = 12;
const IDLE_REAP_TTL: Duration = Duration::from_secs(180);

static NEXT_RUNNER_CLIENT_ID: AtomicU64 = AtomicU64::new(1);

/// Transport-attested caller identity for a Live Surface Runner client (used to arbitrate
/// single-framebuffer `ControlBaton` ownership so multiple viewers never thrash `resize`/input).
#[derive(Debug, Clone)]
pub struct RunnerClientIdentity {
    pub principal_id: String,
    pub label: String,
    pub kind: PrincipalKind,
    pub on_behalf_of: Option<String>,
    pub palette_slot: Option<u8>,
}

impl Default for RunnerClientIdentity {
    fn default() -> Self {
        Self {
            principal_id: "p:local-owner".to_string(),
            label: "Designer".to_string(),
            kind: PrincipalKind::Human,
            on_behalf_of: None,
            palette_slot: Some(0),
        }
    }
}

impl RunnerClientIdentity {
    pub fn from_proxy(proxy: collab_guard::ProxyPrincipal) -> Self {
        Self {
            principal_id: crate::channel_routes::dotwork_principal_id(&proxy.principal_id),
            label: proxy.label,
            kind: proxy.kind,
            on_behalf_of: proxy
                .on_behalf_of
                .as_deref()
                .map(crate::channel_routes::dotwork_principal_id),
            palette_slot: proxy.palette_slot,
        }
    }

    fn to_baton_holder(&self, session_id: String, now_ms: u64) -> BatonHolder {
        BatonHolder {
            session_id,
            principal_id: self.principal_id.clone(),
            label: self.label.clone(),
            kind: self.kind,
            on_behalf_of: self.on_behalf_of.clone(),
            palette_slot: self.palette_slot,
            activity_label: Some("Live preview".to_string()),
            claimed_at_ms: now_ms,
            last_input_at_ms: now_ms,
        }
    }
}

/// Input passed by `dotwork-server` to a target-specific [`SurfaceRunnerBackend`].
#[derive(Debug, Clone)]
pub struct SurfaceRunnerLaunch {
    /// Owning Studio session ID — live runner processes are scoped per `(session_id, cache_key)`
    /// so independent tabs/sessions never share one offscreen window or clobber each other's state.
    pub session_id: String,
    pub target_id: String,
    pub compiled_payload: Value,
    pub pc_path: Option<PathBuf>,
    pub component: Option<String>,
    pub width: u32,
    pub height: u32,
    pub scale: f64,
    pub color_scheme: String,
    pub client_identity: RunnerClientIdentity,
}

/// Prepared executable command returned by a [`SurfaceRunnerBackend`].
#[derive(Debug, Clone)]
pub struct PreparedRunner {
    /// Stable binary cache key (e.g. `swiftui:<sha256>`).
    pub cache_key: String,
    /// Binary path to spawn.
    pub program: PathBuf,
    /// Command-line arguments (`{port}` expands to `"0"` for atomic loopback binding when
    /// `uses_stdin_auth` is true, or an ephemeral port for external runners).
    pub args: Vec<String>,
    /// Optional working directory.
    pub cwd: Option<PathBuf>,
    /// Optional environment variables passed to the runner process.
    pub env: BTreeMap<String, String>,
    /// When true, the broker sends `AUTH <hex-token>\n` over `stdin`, keeps `stdin` open so the
    /// child exits immediately on server crash/drop, binds port `0` atomically inside the child,
    /// and authenticates each loopback WebSocket connection with `{"type":"auth","token":...}`.
    pub uses_stdin_auth: bool,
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

/// Shared single-framebuffer control baton & live broadcast channel for one active runner.
struct RunnerBaton {
    baton: Mutex<ControlBaton>,
    tx: broadcast::Sender<String>,
}

impl RunnerBaton {
    fn new() -> Arc<Self> {
        let (tx, _rx) = broadcast::channel(32);
        Arc::new(Self {
            baton: Mutex::new(ControlBaton::default()),
            tx,
        })
    }

    fn snapshot_wire(snapshot: &BatonSnapshot) -> String {
        json!({ "type": "baton", "baton": snapshot }).to_string()
    }

    fn broadcast(&self, snapshot: &BatonSnapshot) {
        let _ = self.tx.send(Self::snapshot_wire(snapshot));
    }

    fn subscribe(&self) -> broadcast::Receiver<String> {
        self.tx.subscribe()
    }
}

fn is_mutating_runner_message(text: &str) -> bool {
    let Ok(val) = serde_json::from_str::<Value>(text) else {
        return false;
    };
    matches!(
        val.get("type").and_then(Value::as_str),
        Some("resize" | "colorScheme" | "component" | "pointer" | "key" | "wheel" | "touch")
    )
}

fn generate_launch_token() -> String {
    let mut bytes = [0u8; 32];
    let mut filled = false;
    #[cfg(unix)]
    {
        use std::io::Read;
        if let Ok(mut f) = std::fs::File::open("/dev/urandom") {
            if f.read_exact(&mut bytes).is_ok() {
                filled = true;
            }
        }
    }
    if !filled {
        use std::collections::hash_map::RandomState;
        use std::hash::{BuildHasher, Hasher};
        let mut h = Sha256::new();
        h.update(std::process::id().to_le_bytes());
        h.update(NEXT_RUNNER_CLIENT_ID.fetch_add(1, Ordering::Relaxed).to_le_bytes());
        if let Ok(dur) = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH) {
            h.update(dur.as_nanos().to_le_bytes());
        }
        h.update(RandomState::new().build_hasher().finish().to_le_bytes());
        bytes.copy_from_slice(&h.finalize());
    }
    let mut hex = String::with_capacity(64);
    for b in bytes {
        use std::fmt::Write;
        let _ = write!(&mut hex, "{b:02x}");
    }
    hex
}

fn runner_runtime_key(session_id: &str, cache_key: &str) -> String {
    if session_id.trim().is_empty() {
        cache_key.to_string()
    } else {
        format!("{session_id}::{cache_key}")
    }
}

struct ActiveRunner {
    runtime_key: String,
    session_id: String,
    #[allow(dead_code)]
    cache_key: String,
    port: u16,
    auth_token: Option<String>,
    child: Child,
    /// Held open for the runner's lifetime; dropping/killing/server crash closes the pipe so the
    /// child immediately observes `stdin` EOF and exits with zero orphan processes.
    _stdin: Option<ChildStdin>,
    last_used: Instant,
    active_clients: usize,
    idle_since: Option<Instant>,
    baton: Arc<RunnerBaton>,
}

impl ActiveRunner {
    fn is_alive(&mut self) -> bool {
        matches!(self.child.try_wait(), Ok(None))
    }

    fn kill_now(&mut self) {
        self._stdin.take();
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
    /// Per-`runtime_key` async launch lock eliminating `ensure_running` TOCTOU races.
    launch_locks: Mutex<HashMap<String, Arc<tokio::sync::Mutex<()>>>>,
    ws_slots: Arc<Semaphore>,
}

impl RunnerBroker {
    fn new() -> Self {
        Self {
            runners: Mutex::new(VecDeque::new()),
            launch_locks: Mutex::new(HashMap::new()),
            ws_slots: Arc::new(Semaphore::new(MAX_CONCURRENT_STREAM_WS)),
        }
    }

    fn launch_lock_for(&self, runtime_key: &str) -> Arc<tokio::sync::Mutex<()>> {
        let mut guard = self.launch_locks.lock();
        guard
            .entry(runtime_key.to_string())
            .or_insert_with(|| Arc::new(tokio::sync::Mutex::new(())))
            .clone()
    }

    fn close_session(&self, session_id: &str) -> usize {
        if session_id.trim().is_empty() {
            return 0;
        }
        let mut guard = self.runners.lock();
        let mut removed = 0usize;
        let mut idx = 0usize;
        while idx < guard.len() {
            if guard[idx].session_id == session_id {
                if let Some(mut entry) = guard.remove(idx) {
                    entry.kill_now();
                    removed += 1;
                }
            } else {
                idx += 1;
            }
        }
        removed
    }

    fn shutdown_all(&self) -> usize {
        let mut guard = self.runners.lock();
        let count = guard.len();
        while let Some(mut entry) = guard.pop_front() {
            entry.kill_now();
        }
        self.launch_locks.lock().clear();
        count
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

    async fn ensure_running(
        &self,
        session_id: &str,
        prepared: PreparedRunner,
    ) -> Result<(u16, Option<String>, Arc<RunnerBaton>), SurfaceRunnerError> {
        let runtime_key = runner_runtime_key(session_id, &prepared.cache_key);
        // Coalesce concurrent launches for the same `(session_id, cache_key)` so two simultaneous
        // connects never race and spawn duplicate offscreen windows.
        let launch_lock = self.launch_lock_for(&runtime_key);
        let _launch_guard = launch_lock.lock().await;

        // 1. Check if an identical live runner for this session is already running.
        {
            let mut guard = self.runners.lock();
            if let Some(pos) = guard.iter().position(|r| r.runtime_key == runtime_key) {
                if let Some(mut entry) = guard.remove(pos) {
                    if entry.is_alive() {
                        let port = entry.port;
                        let auth_token = entry.auth_token.clone();
                        let baton = entry.baton.clone();
                        entry.last_used = Instant::now();
                        guard.push_back(entry);
                        return Ok((port, auth_token, baton));
                    }
                    entry.kill_now();
                }
            }
        }

        // 2. For stdin-auth runners, let the child bind `127.0.0.1:0` atomically (eliminating
        //    port-picker TOCTOU). External legacy runners still receive an allocated port.
        let port_arg = if prepared.uses_stdin_auth {
            "0".to_string()
        } else {
            pick_free_loopback_port()
                .map_err(|e| SurfaceRunnerError {
                    message: format!("Failed to allocate loopback port for surface runner: {e}"),
                    diagnostics: Vec::new(),
                    unavailable: false,
                })?
                .to_string()
        };

        let mut cmd = Command::new(&prepared.program);
        for arg in &prepared.args {
            if arg == "{port}" {
                cmd.arg(&port_arg);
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
        cmd.stdin(if prepared.uses_stdin_auth {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::piped())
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

        let (auth_token, child_stdin) = if prepared.uses_stdin_auth {
            let token = generate_launch_token();
            let mut stdin = child.stdin.take().ok_or_else(|| {
                let _ = child.start_kill();
                SurfaceRunnerError {
                    message: "Surface runner stdin pipe unavailable".to_string(),
                    diagnostics: Vec::new(),
                    unavailable: false,
                }
            })?;
            let line = format!("AUTH {token}\n");
            if let Err(e) = stdin.write_all(line.as_bytes()).await {
                let _ = child.start_kill();
                return Err(SurfaceRunnerError {
                    message: format!("Failed to deliver auth token to surface runner: {e}"),
                    diagnostics: Vec::new(),
                    unavailable: false,
                });
            }
            let _ = stdin.flush().await;
            (Some(token), Some(stdin))
        } else {
            (None, None)
        };

        // Always drain stderr asynchronously so OS pipe buffers can never fill and deadlock
        // AppKit/VideoToolbox, while keeping a bounded 4 KiB tail for startup diagnostics.
        let stderr_tail: Arc<Mutex<String>> = Arc::new(Mutex::new(String::new()));
        if let Some(mut stderr) = child.stderr.take() {
            let tail_ref = stderr_tail.clone();
            tokio::spawn(async move {
                let mut buf = [0u8; 1024];
                while let Ok(n) = stderr.read(&mut buf).await {
                    if n == 0 {
                        break;
                    }
                    let chunk = String::from_utf8_lossy(&buf[..n]);
                    let mut guard = tail_ref.lock();
                    if guard.len() < 4096 {
                        guard.push_str(&chunk);
                    }
                }
            });
        }

        let stdout = child.stdout.take().ok_or_else(|| {
            let _ = child.start_kill();
            SurfaceRunnerError {
                message: "Surface runner stdout pipe unavailable".to_string(),
                diagnostics: Vec::new(),
                unavailable: false,
            }
        })?;

        // Wait for `READY port=<N>` line from stdout.
        let mut reader = BufReader::new(stdout).lines();
        let ready_port = tokio::time::timeout(Duration::from_secs(READY_TIMEOUT_SECS), async {
            while let Ok(Some(line)) = reader.next_line().await {
                if let Some(rest) = line.trim().strip_prefix("READY port=") {
                    if let Ok(parsed) = rest.trim().parse::<u16>() {
                        if parsed > 0 {
                            return Ok(parsed);
                        }
                    }
                }
            }
            Err("Surface runner exited before signaling READY".to_string())
        })
        .await;

        let bound_port = match ready_port {
            Ok(Ok(p)) => p,
            Ok(Err(msg)) => {
                drop(child_stdin);
                let _ = child.start_kill();
                let tail = stderr_tail.lock().trim().to_string();
                let detail = if tail.is_empty() {
                    msg
                } else {
                    format!("{msg}: {tail}")
                };
                return Err(SurfaceRunnerError {
                    message: detail,
                    diagnostics: Vec::new(),
                    unavailable: false,
                });
            }
            Err(_) => {
                drop(child_stdin);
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

        let baton = RunnerBaton::new();
        // Register in LRU pool and evict oldest if over cap.
        {
            let mut guard = self.runners.lock();
            while guard.len() >= MAX_ACTIVE_RUNNERS {
                if let Some(mut evicted) = guard.pop_front() {
                    evicted.kill_now();
                }
            }
            guard.push_back(ActiveRunner {
                runtime_key,
                session_id: session_id.to_string(),
                cache_key: prepared.cache_key,
                port: bound_port,
                auth_token: auth_token.clone(),
                child,
                _stdin: child_stdin,
                last_used: Instant::now(),
                active_clients: 0,
                idle_since: Some(Instant::now()),
                baton: baton.clone(),
            });
        }

        Ok((bound_port, auth_token, baton))
    }
}

/// Immediately terminate all live surface runners owned by `session_id` (called on `close_session`).
pub fn close_session_runners(session_id: &str) -> usize {
    broker().close_session(session_id)
}

/// Immediately terminate every live surface runner across all sessions (called on server shutdown).
pub fn shutdown_all_runners() -> usize {
    broker().shutdown_all()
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
                uses_stdin_auth: false,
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

    let (port, auth_token, runner_baton) = match broker().ensure_running(&req.session_id, prepared).await {
        Ok(res) => res,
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
    let client_identity = req.client_identity;

    ws.max_message_size(16 * 1024 * 1024)
        .on_upgrade(move |socket| async move {
            proxy_bidirectional(
                socket,
                port,
                auth_token,
                runner_baton,
                client_identity,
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

#[allow(clippy::too_many_arguments)]
async fn proxy_bidirectional(
    client_ws: WebSocket,
    runner_port: u16,
    auth_token: Option<String>,
    runner_baton: Arc<RunnerBaton>,
    client_identity: RunnerClientIdentity,
    width: u32,
    height: u32,
    scale: f64,
    color_scheme: String,
    component: Option<String>,
) {
    let Ok(_permit) = broker().ws_slots.clone().try_acquire_owned() else {
        return;
    };
    let client_sid = format!(
        "runner-client-{}",
        NEXT_RUNNER_CLIENT_ID.fetch_add(1, Ordering::Relaxed)
    );
    struct ClientLease {
        port: u16,
        sid: String,
        baton: Arc<RunnerBaton>,
    }
    impl Drop for ClientLease {
        fn drop(&mut self) {
            if let Some(transfer) = self.baton.baton.lock().on_disconnect(&self.sid) {
                self.baton.broadcast(&transfer.snapshot);
            }
            broker().mark_client_disconnected(self.port);
        }
    }
    broker().mark_client_connected(runner_port);
    let _client_lease = ClientLease {
        port: runner_port,
        sid: client_sid.clone(),
        baton: runner_baton.clone(),
    };

    let upstream_url = format!("ws://127.0.0.1:{runner_port}/");
    let Ok((mut upstream_ws, _)) = tokio_tungstenite::connect_async(&upstream_url).await else {
        return;
    };

    // Authenticate with the per-launch stdin-delivered token before sending any frames.
    if let Some(ref token) = auth_token {
        let auth_wire = json!({
            "type": "auth",
            "token": token,
        })
        .to_string();
        if upstream_ws.send(TungWsMsg::Text(auth_wire.into())).await.is_err() {
            return;
        }
    }

    let mut baton_rx = runner_baton.subscribe();

    // Auto-claim baton on connect ONLY if idle or already held by the same principal (e.g. solo
    // Mac -> iPad handoff). A second distinct teammate connects as a live watcher without
    // thrashing the active driver's viewport resize or stealing pointer input.
    let (initial_snapshot, drives_initially) = {
        let now_ms = crate::observe::now_epoch_ms();
        let mut guard = runner_baton.baton.lock();
        if guard.can_drive_immediately(&client_sid, &client_identity.principal_id) {
            let transfer = guard.claim(
                client_identity.to_baton_holder(client_sid.clone(), now_ms),
                now_ms,
            );
            (transfer.snapshot, true)
        } else {
            (guard.snapshot(), false)
        }
    };
    if drives_initially {
        runner_baton.broadcast(&initial_snapshot);
        // Push initial viewport, appearance, and optional component selection strictly for driver.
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
    }

    let (mut client_tx, mut client_rx) = client_ws.split();
    let (mut up_tx, mut up_rx) = upstream_ws.split();

    // Always push current baton snapshot + self identity to this client immediately on connect
    // so the Live preview UI knows with 100% certainty whether it holds the wheel vs. a teammate.
    let initial_baton_wire = json!({
        "type": "baton",
        "selfSessionId": client_sid,
        "selfPrincipalId": client_identity.principal_id,
        "baton": initial_snapshot,
    })
    .to_string();
    let _ = client_tx
        .send(AxumWsMsg::Text(initial_baton_wire.into()))
        .await;

    // Cancel both directions directly inside `tokio::select!` (zero detached `tokio::spawn` leaks).
    let c2u_baton = runner_baton.clone();
    let c2u_sid = client_sid.clone();
    let c2u_ident = client_identity.clone();
    let c2u = async move {
        while let Some(Ok(msg)) = client_rx.next().await {
            match msg {
                AxumWsMsg::Text(t) => {
                    let text = t.to_string();
                    if let Ok(val) = serde_json::from_str::<Value>(&text) {
                        match val.get("type").and_then(Value::as_str) {
                            Some("baton_claim") => {
                                let now_ms = crate::observe::now_epoch_ms();
                                let transfer = c2u_baton.baton.lock().claim(
                                    c2u_ident.to_baton_holder(c2u_sid.clone(), now_ms),
                                    now_ms,
                                );
                                c2u_baton.broadcast(&transfer.snapshot);
                                continue;
                            }
                            Some("baton_release") => {
                                let released = c2u_baton.baton.lock().release(&c2u_sid);
                                if let Some(transfer) = released {
                                    c2u_baton.broadcast(&transfer.snapshot);
                                }
                                continue;
                            }
                            Some("baton_handback") => {
                                let now_ms = crate::observe::now_epoch_ms();
                                let handed = c2u_baton.baton.lock().handback(&c2u_sid, now_ms);
                                if let Some(transfer) = handed {
                                    c2u_baton.broadcast(&transfer.snapshot);
                                }
                                continue;
                            }
                            _ => {}
                        }
                    }
                    if is_mutating_runner_message(&text) {
                        let now_ms = crate::observe::now_epoch_ms();
                        let allowed = {
                            let mut guard = c2u_baton.baton.lock();
                            if guard.touch_input(&c2u_sid, now_ms) {
                                true
                            } else if guard.can_drive_immediately(&c2u_sid, &c2u_ident.principal_id) {
                                let transfer = guard.claim(
                                    c2u_ident.to_baton_holder(c2u_sid.clone(), now_ms),
                                    now_ms,
                                );
                                c2u_baton.broadcast(&transfer.snapshot);
                                true
                            } else {
                                false
                            }
                        };
                        if !allowed {
                            continue;
                        }
                    }
                    if up_tx.send(TungWsMsg::Text(text.into())).await.is_err() {
                        break;
                    }
                }
                AxumWsMsg::Binary(b) => {
                    if up_tx.send(TungWsMsg::Binary(b.to_vec().into())).await.is_err() {
                        break;
                    }
                }
                AxumWsMsg::Ping(p) => {
                    if up_tx.send(TungWsMsg::Ping(p.to_vec().into())).await.is_err() {
                        break;
                    }
                }
                AxumWsMsg::Pong(p) => {
                    if up_tx.send(TungWsMsg::Pong(p.to_vec().into())).await.is_err() {
                        break;
                    }
                }
                AxumWsMsg::Close(_) => {
                    let _ = up_tx.send(TungWsMsg::Close(None)).await;
                    break;
                }
            }
        }
    };

    let u2c = async move {
        loop {
            tokio::select! {
                Ok(baton_wire) = baton_rx.recv() => {
                    if client_tx.send(AxumWsMsg::Text(baton_wire.into())).await.is_err() {
                        break;
                    }
                }
                maybe_msg = up_rx.next() => {
                    let Some(Ok(msg)) = maybe_msg else {
                        break;
                    };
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
            }
        }
    };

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
            session_id: "sess_test".to_string(),
            target_id: target_id.to_string(),
            compiled_payload: json!({ "kotlin": "@Composable fun App() {}" }),
            pc_path: Some(pc_path),
            component: None,
            width: 412,
            height: 915,
            scale: 2.0,
            color_scheme: "dark".to_string(),
            client_identity: RunnerClientIdentity::default(),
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
                runtime_key: "sess_1::active".to_string(),
                session_id: "sess_1".to_string(),
                cache_key: "active".to_string(),
                port: 41001,
                auth_token: None,
                child: child_active,
                _stdin: None,
                last_used: Instant::now(),
                active_clients: 1,
                idle_since: None,
                baton: RunnerBaton::new(),
            });
            guard.push_back(ActiveRunner {
                runtime_key: "sess_2::idle".to_string(),
                session_id: "sess_2".to_string(),
                cache_key: "idle".to_string(),
                port: 41002,
                auth_token: None,
                child: child_idle,
                _stdin: None,
                last_used: Instant::now(),
                active_clients: 0,
                idle_since: Some(Instant::now() - Duration::from_secs(10)),
                baton: RunnerBaton::new(),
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

    #[test]
    fn runner_baton_gates_mutating_frames_and_maps_proxy_identities() {
        assert!(is_mutating_runner_message(r#"{"type":"resize","width":400,"height":800}"#));
        assert!(is_mutating_runner_message(r#"{"type":"pointer","x":10,"y":20}"#));
        assert!(!is_mutating_runner_message(r#"{"type":"ping"}"#));

        let rb = RunnerBaton::new();
        let craig = RunnerClientIdentity::default();
        let alex = RunnerClientIdentity::from_proxy(collab_guard::ProxyPrincipal::human(
            "grant:g_alex",
            "Alex",
            collab_guard::ProxyRole::Collaborator,
            "surf_1",
            1_000,
        ));

        {
            let mut g = rb.baton.lock();
            assert!(g.can_drive_immediately("c1", &craig.principal_id));
            g.claim(craig.to_baton_holder("c1".into(), 1_000), 1_000);
            // Alex connects while Craig drives -> cannot steal input without explicit claim!
            assert!(!g.can_drive_immediately("c2", &alex.principal_id));
            assert!(!g.touch_input("c2", 1_100));
            assert!(g.touch_input("c1", 1_100));
            // Craig disconnects -> Alex can now drive immediately.
            g.on_disconnect("c1");
            assert!(g.can_drive_immediately("c2", &alex.principal_id));
        }
    }

    #[tokio::test]
    async fn broker_scopes_runners_by_session_and_terminates_on_close_or_shutdown() {
        let broker = RunnerBroker::new();
        let child_a = Command::new("sleep")
            .arg("30")
            .kill_on_drop(true)
            .spawn()
            .expect("spawn sess_a");
        let child_b = Command::new("sleep")
            .arg("30")
            .kill_on_drop(true)
            .spawn()
            .expect("spawn sess_b");

        {
            let mut guard = broker.runners.lock();
            guard.push_back(ActiveRunner {
                runtime_key: runner_runtime_key("sess_a", "swiftui:samehash"),
                session_id: "sess_a".to_string(),
                cache_key: "swiftui:samehash".to_string(),
                port: 42001,
                auth_token: Some("tok_a".to_string()),
                child: child_a,
                _stdin: None,
                last_used: Instant::now(),
                active_clients: 1,
                idle_since: None,
                baton: RunnerBaton::new(),
            });
            guard.push_back(ActiveRunner {
                runtime_key: runner_runtime_key("sess_b", "swiftui:samehash"),
                session_id: "sess_b".to_string(),
                cache_key: "swiftui:samehash".to_string(),
                port: 42002,
                auth_token: Some("tok_b".to_string()),
                child: child_b,
                _stdin: None,
                last_used: Instant::now(),
                active_clients: 1,
                idle_since: None,
                baton: RunnerBaton::new(),
            });
        }

        // Distinct sessions have distinct runtime keys even for identical binary hashes
        assert_ne!(
            runner_runtime_key("sess_a", "swiftui:samehash"),
            runner_runtime_key("sess_b", "swiftui:samehash")
        );

        // Closing sess_a kills ONLY sess_a's runner
        assert_eq!(broker.close_session("sess_a"), 1);
        assert_eq!(broker.runners.lock().len(), 1);
        assert_eq!(broker.runners.lock()[0].session_id, "sess_b");

        // Shutdown clears every remaining runner
        assert_eq!(broker.shutdown_all(), 1);
        assert!(broker.runners.lock().is_empty());
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn broker_coalesces_concurrent_ensure_running_and_delivers_stdin_auth() {
        let dir = tempfile::tempdir().unwrap();
        let script = dir.path().join("fake-runner.sh");
        let spawn_log = dir.path().join("spawns.log");
        let auth_log = dir.path().join("auth.log");
        std::fs::write(
            &script,
            format!(
                "#!/bin/sh\necho spawned >> \"{}\"\nIFS= read -r line\necho \"$line\" > \"{}\"\necho \"READY port=45123\"\ncat >/dev/null\n",
                spawn_log.display(),
                auth_log.display()
            ),
        )
        .unwrap();

        let broker = Arc::new(RunnerBroker::new());
        let prep = PreparedRunner {
            cache_key: "swiftui:coalesce".to_string(),
            program: PathBuf::from("/bin/sh"),
            args: vec![script.to_string_lossy().into_owned(), "{port}".to_string()],
            cwd: None,
            env: BTreeMap::new(),
            uses_stdin_auth: true,
        };

        let b1 = broker.clone();
        let b2 = broker.clone();
        let p1 = prep.clone();
        let p2 = prep;
        let (r1, r2) = tokio::join!(
            b1.ensure_running("sess_coalesce", p1),
            b2.ensure_running("sess_coalesce", p2)
        );
        let (port1, tok1, _) = r1.expect("first ensure_running");
        let (port2, tok2, _) = r2.expect("second ensure_running");

        assert_eq!(port1, 45123);
        assert_eq!(port2, 45123);
        assert!(tok1.is_some());
        assert_eq!(tok1, tok2, "coalesced callers must share the exact same per-launch token");

        let spawns = std::fs::read_to_string(&spawn_log).unwrap();
        assert_eq!(spawns.lines().count(), 1, "concurrent callers must spawn only ONE process");

        let auth_line = std::fs::read_to_string(&auth_log).unwrap();
        assert_eq!(
            auth_line.trim(),
            format!("AUTH {}", tok1.as_deref().unwrap()),
            "runner must receive AUTH <token> over stdin"
        );

        // Shutting down closes stdin and cleans up child
        assert_eq!(broker.shutdown_all(), 1);
    }
}

