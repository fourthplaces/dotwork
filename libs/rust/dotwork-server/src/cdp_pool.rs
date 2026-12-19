//! Warm persistent headless Chromium CDP pool for fast incremental visual verification.
//!
//! Instead of spawning two cold Chrome processes (`--dump-dom` + `--screenshot`, ~1.5–2.0s)
//! on every `dotwork_verify` / `dotwork_shotgun` call, `ChromeCdpPool` maintains one lazy-spawned
//! loopback-only headless Chrome instance (`--remote-debugging-port=0 --remote-debugging-address=127.0.0.1`)
//! over a single multiplexed CDP WebSocket connection.
//!
//! Each render runs inside a fresh isolated `BrowserContext` + `Target` protected by a
//! cancel-safe RAII [`CdpContextGuard`] (zero shared cookies, localStorage, or leaked tabs even
//! when futures are cancelled mid-flight), awaits exact `Page.frameStoppedLoading` matching the
//! navigated `frameId` plus `#dw-matrix-report` (and `#dw-engine-report` when custom WebGL2
//! engines are present), captures both JSON reports and a crisp PNG screenshot in **one** page
//! load (~100–180ms warm), and disposes the context immediately on completion.
//!
//! Safety & lifecycle guarantees:
//! - Loopback-only (`127.0.0.1`, ephemeral OS port `0`).
//! - Bounded concurrency semaphore (default 4 concurrent isolated contexts).
//! - Single shared render deadline across all CDP steps.
//! - Automatic self-healing respawn if Chrome crashes or disconnects mid-flight.
//! - Clean async `shutdown()` (kills + reaps child before removing temp profile) & infallible `Drop`.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use base64::engine::general_purpose::STANDARD as B64;
use base64::Engine as _;
use futures_util::{SinkExt, StreamExt};
use parking_lot::Mutex as SyncMutex;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::sync::{mpsc, oneshot, Mutex as AsyncMutex, Semaphore};
use tokio_tungstenite::tungstenite::Message;

/// Maximum concurrent isolated browser contexts executing on the shared warm Chrome instance.
pub const DEFAULT_MAX_CONCURRENT_CONTEXTS: usize = 4;

/// Default total per-render deadline (shared across all CDP commands for one render).
pub const DEFAULT_RENDER_TIMEOUT: Duration = Duration::from_secs(10);

/// Input parameters for a single isolated CDP render.
#[derive(Debug, Clone)]
pub struct CdpRenderRequest {
    pub url: String,
    pub width: u32,
    pub height: u32,
    /// Logical-to-physical pixel scale passed to `Emulation.setDeviceMetricsOverride`.
    pub device_scale_factor: f64,
    /// When true, also wait for `#dw-engine-report` emitted by `surface-runtime.js`.
    pub wait_for_engine_report: bool,
    pub timeout: Duration,
}

impl CdpRenderRequest {
    pub fn new(url: String, width: u32, height: u32, wait_for_engine_report: bool) -> Self {
        Self {
            url,
            width: width.max(1),
            height: height.max(1),
            device_scale_factor: 1.0,
            wait_for_engine_report,
            timeout: DEFAULT_RENDER_TIMEOUT,
        }
    }

    pub fn with_scale(mut self, scale: f64) -> Self {
        self.device_scale_factor = if scale.is_finite() {
            scale.clamp(1.0, 3.0)
        } else {
            1.0
        };
        self
    }
}

/// Result of a single isolated CDP render.
#[derive(Debug, Clone)]
pub struct CdpRenderResult {
    pub png_bytes: Vec<u8>,
    pub matrix_report: Option<Value>,
    pub engine_report: Option<Value>,
    pub warm_hit: bool,
    pub elapsed_ms: u64,
}

/// Observability counters for [`ChromeCdpPool`].
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CdpPoolStats {
    pub warm: bool,
    pub renders_total: u64,
    pub warm_hits: u64,
    pub cold_spawns: u64,
    pub respawns: u64,
    pub last_render_ms: u64,
}

enum CdpDriverMsg {
    Command {
        id: u64,
        method: String,
        params: Value,
        session_id: Option<String>,
        reply: oneshot::Sender<Result<Value, String>>,
    },
    FireAndForget {
        id: u64,
        method: String,
        params: Value,
        session_id: Option<String>,
    },
    SubscribeEvents {
        session_id: String,
        method: String,
        tx: mpsc::UnboundedSender<Value>,
    },
}

struct CdpBrowserHandle {
    child: SyncMutex<Option<tokio::process::Child>>,
    _profile_dir: tempfile::TempDir,
    tx: mpsc::UnboundedSender<CdpDriverMsg>,
    next_id: AtomicU64,
    alive: Arc<AtomicBool>,
    driver_task: tokio::task::JoinHandle<()>,
    stderr_task: tokio::task::JoinHandle<()>,
}

impl CdpBrowserHandle {
    fn is_alive(&self) -> bool {
        if !self.alive.load(Ordering::SeqCst) {
            return false;
        }
        let mut guard = self.child.lock();
        if let Some(ref mut child) = *guard {
            match child.try_wait() {
                Ok(None) => true,
                Ok(Some(_)) | Err(_) => {
                    self.alive.store(false, Ordering::SeqCst);
                    false
                }
            }
        } else {
            false
        }
    }

    fn kill_now(&self) {
        self.alive.store(false, Ordering::SeqCst);
        self.driver_task.abort();
        self.stderr_task.abort();
        let mut guard = self.child.lock();
        if let Some(ref mut child) = *guard {
            let _ = child.start_kill();
        }
    }

    /// Kills and reaps the Chrome child process before returning so `_profile_dir` can be
    /// removed cleanly without `ENOTEMPTY` races on shutdown.
    async fn shutdown_and_reap(&self) {
        self.alive.store(false, Ordering::SeqCst);
        self.driver_task.abort();
        self.stderr_task.abort();
        let taken = self.child.lock().take();
        if let Some(mut child) = taken {
            let _ = child.start_kill();
            let _ = tokio::time::timeout(Duration::from_secs(2), child.wait()).await;
        }
    }

    fn send_fire_and_forget(&self, method: &str, params: Value, session_id: Option<&str>) {
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        let _ = self.tx.send(CdpDriverMsg::FireAndForget {
            id,
            method: method.to_string(),
            params,
            session_id: session_id.map(str::to_string),
        });
    }

    async fn send_cmd(
        &self,
        method: &str,
        params: Value,
        session_id: Option<&str>,
        deadline: Instant,
    ) -> Result<Value, String> {
        let rem = remaining_budget(deadline, method)?;
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        let (reply_tx, reply_rx) = oneshot::channel();
        self.tx
            .send(CdpDriverMsg::Command {
                id,
                method: method.to_string(),
                params,
                session_id: session_id.map(str::to_string),
                reply: reply_tx,
            })
            .map_err(|_| "CDP driver channel closed".to_string())?;
        match tokio::time::timeout(rem, reply_rx).await {
            Ok(Ok(res)) => res,
            Ok(Err(_)) => Err(format!("CDP response dropped for {method}")),
            Err(_) => Err(format!("CDP command {method} timed out")),
        }
    }

    fn subscribe_events(
        &self,
        session_id: &str,
        method: &str,
    ) -> Result<mpsc::UnboundedReceiver<Value>, String> {
        let (tx, rx) = mpsc::unbounded_channel();
        self.tx
            .send(CdpDriverMsg::SubscribeEvents {
                session_id: session_id.to_string(),
                method: method.to_string(),
                tx,
            })
            .map_err(|_| "CDP driver channel closed".to_string())?;
        Ok(rx)
    }

    async fn spawn(chrome_bin: &Path) -> Result<Arc<Self>, String> {
        let profile_dir = tempfile::Builder::new()
            .prefix("dotwork-cdp-")
            .tempdir()
            .map_err(|e| format!("create CDP profile tempdir: {e}"))?;

        let mut cmd = tokio::process::Command::new(chrome_bin);
        #[cfg(target_os = "linux")]
        cmd.arg("--disable-dev-shm-usage");
        cmd.args([
            "--headless=new".to_string(),
            "--remote-debugging-port=0".to_string(),
            "--remote-debugging-address=127.0.0.1".to_string(),
            format!("--user-data-dir={}", profile_dir.path().display()),
            "--no-first-run".to_string(),
            "--no-default-browser-check".to_string(),
            "--disable-background-networking".to_string(),
            "--disable-background-timer-throttling".to_string(),
            "--disable-backgrounding-occluded-windows".to_string(),
            "--disable-renderer-backgrounding".to_string(),
            "--disable-component-update".to_string(),
            "--disable-sync".to_string(),
            "--metrics-recording-only".to_string(),
            "--mute-audio".to_string(),
            "--hide-scrollbars".to_string(),
            "--enable-webgl".to_string(),
            "--use-gl=angle".to_string(),
            "--use-angle=swiftshader-webgl".to_string(),
            "--enable-unsafe-swiftshader".to_string(),
            "about:blank".to_string(),
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .kill_on_drop(true);

        let mut child = cmd
            .spawn()
            .map_err(|e| format!("spawn headless Chrome CDP ({}): {e}", chrome_bin.display()))?;
        let stderr = child
            .stderr
            .take()
            .ok_or_else(|| "Chrome CDP stderr pipe missing".to_string())?;
        let mut lines = BufReader::new(stderr).lines();

        let ws_url = match tokio::time::timeout(Duration::from_secs(20), async {
            while let Ok(Some(line)) = lines.next_line().await {
                if let Some(url) = extract_devtools_ws_url(&line) {
                    return Ok(url);
                }
            }
            Err("Chrome exited before publishing DevTools WebSocket URL".to_string())
        })
        .await
        {
            Ok(Ok(url)) => url,
            Ok(Err(e)) => {
                let _ = child.start_kill();
                let _ = tokio::time::timeout(Duration::from_secs(1), child.wait()).await;
                return Err(e);
            }
            Err(_) => {
                let _ = child.start_kill();
                let _ = tokio::time::timeout(Duration::from_secs(1), child.wait()).await;
                return Err("Timed out waiting for Chrome DevTools WebSocket URL".to_string());
            }
        };

        // Drain stderr continuously so the pipe buffer never blocks Chrome; abort on connect error.
        let stderr_task = tokio::spawn(async move {
            while let Ok(Some(_)) = lines.next_line().await {}
        });

        let ws_res = tokio::time::timeout(
            Duration::from_secs(4),
            tokio_tungstenite::connect_async(&ws_url),
        )
        .await;
        let ws_stream = match ws_res {
            Ok(Ok((stream, _))) => stream,
            Ok(Err(e)) => {
                stderr_task.abort();
                let _ = child.start_kill();
                let _ = tokio::time::timeout(Duration::from_secs(1), child.wait()).await;
                return Err(format!("connect Chrome DevTools WebSocket ({ws_url}): {e}"));
            }
            Err(_) => {
                stderr_task.abort();
                let _ = child.start_kill();
                let _ = tokio::time::timeout(Duration::from_secs(1), child.wait()).await;
                return Err("Timed out connecting to Chrome DevTools WebSocket".to_string());
            }
        };

        let (mut ws_sink, mut ws_rx) = ws_stream.split();
        let (tx, mut rx) = mpsc::unbounded_channel::<CdpDriverMsg>();
        let alive = Arc::new(AtomicBool::new(true));
        let alive_driver = Arc::clone(&alive);

        let driver_task = tokio::spawn(async move {
            let mut pending: HashMap<u64, oneshot::Sender<Result<Value, String>>> = HashMap::new();
            let mut event_subs: HashMap<(String, String), Vec<mpsc::UnboundedSender<Value>>> =
                HashMap::new();

            loop {
                tokio::select! {
                    Some(msg) = rx.recv() => {
                        match msg {
                            CdpDriverMsg::Command { id, method, params, session_id, reply } => {
                                // Prune timed-out/cancelled pending senders so the map stays bounded.
                                pending.retain(|_, tx| !tx.is_closed());
                                let mut payload = json!({
                                    "id": id,
                                    "method": method,
                                    "params": params,
                                });
                                if let Some(sid) = session_id {
                                    payload["sessionId"] = Value::String(sid);
                                }
                                pending.insert(id, reply);
                                if ws_sink.send(Message::Text(payload.to_string().into())).await.is_err() {
                                    break;
                                }
                            }
                            CdpDriverMsg::FireAndForget { id, method, params, session_id } => {
                                let mut payload = json!({
                                    "id": id,
                                    "method": method,
                                    "params": params,
                                });
                                if let Some(sid) = session_id {
                                    payload["sessionId"] = Value::String(sid);
                                }
                                if ws_sink.send(Message::Text(payload.to_string().into())).await.is_err() {
                                    break;
                                }
                            }
                            CdpDriverMsg::SubscribeEvents { session_id, method, tx } => {
                                event_subs.retain(|_, list| {
                                    list.retain(|s| !s.is_closed());
                                    !list.is_empty()
                                });
                                event_subs
                                    .entry((session_id, method))
                                    .or_default()
                                    .push(tx);
                            }
                        }
                    }
                    incoming = ws_rx.next() => {
                        match incoming {
                            Some(Ok(Message::Text(text))) => {
                                let Ok(val) = serde_json::from_str::<Value>(&text) else {
                                    continue;
                                };
                                if let Some(id) = val.get("id").and_then(Value::as_u64) {
                                    if let Some(tx) = pending.remove(&id) {
                                        if let Some(err) = val.get("error") {
                                            let _ = tx.send(Err(err.to_string()));
                                        } else {
                                            let _ = tx.send(Ok(val.get("result").cloned().unwrap_or(Value::Null)));
                                        }
                                    }
                                } else if let Some(method) = val.get("method").and_then(Value::as_str) {
                                    let sid = val
                                        .get("sessionId")
                                        .and_then(Value::as_str)
                                        .unwrap_or_default()
                                        .to_string();
                                    let key = (sid, method.to_string());
                                    if let Some(subs) = event_subs.get_mut(&key) {
                                        let params = val.get("params").cloned().unwrap_or(Value::Null);
                                        subs.retain(|s| s.send(params.clone()).is_ok());
                                        if subs.is_empty() {
                                            event_subs.remove(&key);
                                        }
                                    }
                                }
                            }
                            Some(Ok(Message::Ping(payload))) => {
                                if ws_sink.send(Message::Pong(payload)).await.is_err() {
                                    break;
                                }
                            }
                            Some(Ok(Message::Close(_))) | Some(Err(_)) | None => {
                                break;
                            }
                            _ => {}
                        }
                    }
                }
            }

            alive_driver.store(false, Ordering::SeqCst);
            for (_, tx) in pending.drain() {
                let _ = tx.send(Err("Chrome CDP WebSocket disconnected".to_string()));
            }
        });

        Ok(Arc::new(Self {
            child: SyncMutex::new(Some(child)),
            _profile_dir: profile_dir,
            tx,
            next_id: AtomicU64::new(1),
            alive,
            driver_task,
            stderr_task,
        }))
    }
}

impl Drop for CdpBrowserHandle {
    fn drop(&mut self) {
        self.kill_now();
    }
}

/// Cancel-safe RAII guard ensuring every isolated `Target` and `BrowserContext` is disposed
/// even if the outer future is dropped/cancelled mid-render OR mid-cleanup.
struct CdpContextGuard {
    browser: Arc<CdpBrowserHandle>,
    ctx_id: Option<String>,
    target_id: Option<String>,
}

impl CdpContextGuard {
    fn new(browser: Arc<CdpBrowserHandle>, ctx_id: String) -> Self {
        Self {
            browser,
            ctx_id: Some(ctx_id),
            target_id: None,
        }
    }

    fn set_target(&mut self, target_id: String) {
        self.target_id = Some(target_id);
    }

    async fn dispose_async(mut self) {
        let cleanup_deadline = Instant::now() + Duration::from_secs(2);
        if let Some(tid) = self.target_id.clone() {
            let _ = self
                .browser
                .send_cmd(
                    "Target.closeTarget",
                    json!({ "targetId": tid }),
                    None,
                    cleanup_deadline,
                )
                .await;
            self.target_id = None;
        }
        if let Some(cid) = self.ctx_id.clone() {
            let _ = self
                .browser
                .send_cmd(
                    "Target.disposeBrowserContext",
                    json!({ "browserContextId": cid }),
                    None,
                    cleanup_deadline,
                )
                .await;
            self.ctx_id = None;
        }
    }
}

impl Drop for CdpContextGuard {
    fn drop(&mut self) {
        if let Some(tid) = self.target_id.take() {
            self.browser
                .send_fire_and_forget("Target.closeTarget", json!({ "targetId": tid }), None);
        }
        if let Some(cid) = self.ctx_id.take() {
            self.browser.send_fire_and_forget(
                "Target.disposeBrowserContext",
                json!({ "browserContextId": cid }),
                None,
            );
        }
    }
}

fn remaining_budget(deadline: Instant, op: &str) -> Result<Duration, String> {
    deadline
        .checked_duration_since(Instant::now())
        .filter(|d| !d.is_zero())
        .ok_or_else(|| format!("CDP render deadline exceeded before {op}"))
}

/// Shared warm persistent headless Chrome pool owned by [`crate::SessionStore`].
pub struct ChromeCdpPool {
    explicit_bin: Option<PathBuf>,
    concurrency: Arc<Semaphore>,
    handle: AsyncMutex<Option<Arc<CdpBrowserHandle>>>,
    stats: SyncMutex<CdpPoolStats>,
    shutting_down: AtomicBool,
}

impl ChromeCdpPool {
    /// Creates a lazy pool that discovers Chrome/Chromium automatically on first render.
    pub fn new() -> Arc<Self> {
        Self::with_options(None, DEFAULT_MAX_CONCURRENT_CONTEXTS)
    }

    /// Creates a pool with an explicit binary path (or `None` for auto-discovery) and concurrency cap.
    pub fn with_options(explicit_bin: Option<PathBuf>, max_concurrent: usize) -> Arc<Self> {
        Arc::new(Self {
            explicit_bin,
            concurrency: Arc::new(Semaphore::new(max_concurrent.max(1))),
            handle: AsyncMutex::new(None),
            stats: SyncMutex::new(CdpPoolStats::default()),
            shutting_down: AtomicBool::new(false),
        })
    }

    /// Returns a snapshot of pool statistics for observability and tests.
    pub fn stats(&self) -> CdpPoolStats {
        let mut s = self.stats.lock().clone();
        s.warm = self
            .handle
            .try_lock()
            .ok()
            .and_then(|g| g.as_ref().map(|h| h.is_alive()))
            .unwrap_or(s.warm);
        s
    }

    /// Gracefully kills and reaps the warm browser process before cleaning its temp profile.
    pub async fn shutdown(&self) {
        self.shutting_down.store(true, Ordering::SeqCst);
        let mut guard = self.handle.lock().await;
        if let Some(h) = guard.take() {
            h.shutdown_and_reap().await;
        }
        self.stats.lock().warm = false;
    }

    /// Terminates the underlying Chrome child process without clearing the slot so tests
    /// can verify automatic crash detection and self-healing respawn.
    #[cfg(test)]
    pub async fn kill_browser_for_test(&self) {
        let guard = self.handle.lock().await;
        if let Some(ref h) = *guard {
            h.kill_now();
        }
    }

    fn resolve_chrome_bin(&self) -> Option<PathBuf> {
        if let Some(ref explicit) = self.explicit_bin {
            return explicit.is_file().then(|| explicit.clone());
        }
        discover_headless_chrome_bin()
    }

    async fn ensure_browser(
        &self,
        chrome_bin: &Path,
        is_respawn_retry: bool,
    ) -> Result<(Arc<CdpBrowserHandle>, bool), String> {
        if self.shutting_down.load(Ordering::SeqCst) {
            return Err("CDP pool is shutting down".to_string());
        }
        let mut guard = self.handle.lock().await;
        if self.shutting_down.load(Ordering::SeqCst) {
            return Err("CDP pool is shutting down".to_string());
        }
        let had_previous = guard.is_some() || is_respawn_retry;
        if let Some(ref existing) = *guard {
            if existing.is_alive() {
                return Ok((Arc::clone(existing), true));
            }
            existing.shutdown_and_reap().await;
            *guard = None;
        }
        let fresh = CdpBrowserHandle::spawn(chrome_bin).await?;
        if self.shutting_down.load(Ordering::SeqCst) {
            fresh.shutdown_and_reap().await;
            return Err("CDP pool is shutting down".to_string());
        }
        *guard = Some(Arc::clone(&fresh));
        {
            let mut st = self.stats.lock();
            st.warm = true;
            if had_previous {
                st.respawns += 1;
            } else {
                st.cold_spawns += 1;
            }
        }
        Ok((fresh, false))
    }

    async fn invalidate_browser(&self, failed: &Arc<CdpBrowserHandle>) {
        let mut guard = self.handle.lock().await;
        if let Some(ref current) = *guard {
            if Arc::ptr_eq(current, failed) {
                current.shutdown_and_reap().await;
                *guard = None;
                self.stats.lock().warm = false;
            }
        }
    }

    /// Renders `req.url` in an isolated `BrowserContext` on the warm Chrome instance,
    /// returning both JSON oracle reports (`#dw-matrix-report`, `#dw-engine-report`) and PNG bytes.
    ///
    /// Returns `Ok(None)` when headless Chrome is disabled or unavailable on the host.
    pub async fn render(&self, req: &CdpRenderRequest) -> Result<Option<CdpRenderResult>, String> {
        let Some(chrome_bin) = self.resolve_chrome_bin() else {
            return Ok(None);
        };
        let _permit = self
            .concurrency
            .acquire()
            .await
            .map_err(|_| "CDP pool concurrency semaphore closed".to_string())?;

        let started = Instant::now();
        let (browser, warm_hit) = self.ensure_browser(&chrome_bin, false).await?;
        let deadline = Instant::now() + req.timeout;

        let outcome = match self.render_in_context(&browser, req, deadline).await {
            Ok(res) => Ok((res, warm_hit)),
            Err(first_err) => {
                // If the browser process died mid-flight (and pool isn't shutting down),
                // self-heal with one clean respawn.
                if !browser.is_alive() && !self.shutting_down.load(Ordering::SeqCst) {
                    self.invalidate_browser(&browser).await;
                    let (respawned, _) = self.ensure_browser(&chrome_bin, true).await?;
                    let retry_deadline = Instant::now() + req.timeout;
                    self.render_in_context(&respawned, req, retry_deadline)
                        .await
                        .map(|res| (res, false))
                } else {
                    Err(first_err)
                }
            }
        };

        let ((png_bytes, matrix_report, engine_report), was_warm) = outcome?;
        let elapsed_ms = started.elapsed().as_millis() as u64;
        {
            let mut st = self.stats.lock();
            st.renders_total += 1;
            if was_warm {
                st.warm_hits += 1;
            }
            st.last_render_ms = elapsed_ms;
            st.warm = true;
        }
        Ok(Some(CdpRenderResult {
            png_bytes,
            matrix_report,
            engine_report,
            warm_hit: was_warm,
            elapsed_ms,
        }))
    }

    async fn render_in_context(
        &self,
        browser: &Arc<CdpBrowserHandle>,
        req: &CdpRenderRequest,
        deadline: Instant,
    ) -> Result<(Vec<u8>, Option<Value>, Option<Value>), String> {
        let ctx = browser
            .send_cmd(
                "Target.createBrowserContext",
                json!({ "disposeOnDetach": true }),
                None,
                deadline,
            )
            .await?;
        let ctx_id = ctx
            .get("browserContextId")
            .and_then(Value::as_str)
            .ok_or_else(|| "Target.createBrowserContext missing browserContextId".to_string())?
            .to_string();

        // Cancel-safe RAII guard: disposes target + context even if future is dropped mid-flight.
        let mut guard = CdpContextGuard::new(Arc::clone(browser), ctx_id.clone());

        let target_res = browser
            .send_cmd(
                "Target.createTarget",
                json!({
                    "url": "",
                    "browserContextId": ctx_id,
                    "width": req.width,
                    "height": req.height,
                }),
                None,
                deadline,
            )
            .await?;
        let target_id = target_res
            .get("targetId")
            .and_then(Value::as_str)
            .ok_or_else(|| "Target.createTarget missing targetId".to_string())?
            .to_string();
        guard.set_target(target_id.clone());

        let result = self
            .run_attached_target(browser, &target_id, req, deadline)
            .await;

        guard.dispose_async().await;
        result
    }

    async fn run_attached_target(
        &self,
        browser: &Arc<CdpBrowserHandle>,
        target_id: &str,
        req: &CdpRenderRequest,
        deadline: Instant,
    ) -> Result<(Vec<u8>, Option<Value>, Option<Value>), String> {
        let attached = browser
            .send_cmd(
                "Target.attachToTarget",
                json!({ "targetId": target_id, "flatten": true }),
                None,
                deadline,
            )
            .await?;
        let session_id = attached
            .get("sessionId")
            .and_then(Value::as_str)
            .ok_or_else(|| "Target.attachToTarget missing sessionId".to_string())?
            .to_string();

        browser
            .send_cmd(
                "Emulation.setDeviceMetricsOverride",
                json!({
                    "width": req.width,
                    "height": req.height,
                    "deviceScaleFactor": req.device_scale_factor,
                    "mobile": false,
                }),
                Some(&session_id),
                deadline,
            )
            .await?;

        browser
            .send_cmd("Page.enable", json!({}), Some(&session_id), deadline)
            .await?;
        browser
            .send_cmd(
                "Page.setLifecycleEventsEnabled",
                json!({ "enabled": true }),
                Some(&session_id),
                deadline,
            )
            .await?;

        // Subscribe to `Page.lifecycleEvent` BEFORE `Page.navigate`, then match the exact
        // `(frameId, loaderId)` returned by `Page.navigate` so a delayed initial empty-document
        // `frameStoppedLoading` on the same `frameId` can never fire prematurely.
        let mut lifecycle_rx = browser.subscribe_events(&session_id, "Page.lifecycleEvent")?;
        let mut frame_rx = browser.subscribe_events(&session_id, "Page.frameStoppedLoading")?;

        let nav = browser
            .send_cmd(
                "Page.navigate",
                json!({ "url": req.url }),
                Some(&session_id),
                deadline,
            )
            .await?;
        if let Some(err_text) = nav.get("errorText").and_then(Value::as_str) {
            return Err(format!("Page.navigate failed: {err_text}"));
        }
        let expected_frame_id = nav.get("frameId").and_then(Value::as_str).map(str::to_string);
        let expected_loader_id = nav.get("loaderId").and_then(Value::as_str).map(str::to_string);

        if expected_loader_id.is_some() {
            loop {
                let rem = remaining_budget(deadline, "Page.lifecycleEvent(load)")?;
                let ev = tokio::time::timeout(rem, lifecycle_rx.recv())
                    .await
                    .map_err(|_| "Timed out waiting for Page.lifecycleEvent(load)".to_string())?
                    .ok_or_else(|| "CDP lifecycleEvent channel closed".to_string())?;
                let got_frame = ev.get("frameId").and_then(Value::as_str);
                let got_loader = ev.get("loaderId").and_then(Value::as_str);
                let got_name = ev.get("name").and_then(Value::as_str);
                if (expected_frame_id.as_deref().is_none()
                    || got_frame == expected_frame_id.as_deref())
                    && got_loader == expected_loader_id.as_deref()
                    && got_name == Some("load")
                {
                    break;
                }
            }
        } else {
            loop {
                let rem = remaining_budget(deadline, "Page.frameStoppedLoading")?;
                let ev = tokio::time::timeout(rem, frame_rx.recv())
                    .await
                    .map_err(|_| "Timed out waiting for Page.frameStoppedLoading".to_string())?
                    .ok_or_else(|| "CDP frameStoppedLoading channel closed".to_string())?;
                let got_id = ev.get("frameId").and_then(Value::as_str);
                if expected_frame_id.as_deref().is_none() || got_id == expected_frame_id.as_deref()
                {
                    break;
                }
            }
        }
        drop(lifecycle_rx);
        drop(frame_rx);

        // Await `#dw-matrix-report` (and `#dw-engine-report` when custom WebGL2 engines exist)
        // in one single JS Promise evaluation using MutationObserver + short poll fallback.
        let wait_engine_js = if req.wait_for_engine_report {
            "true"
        } else {
            "false"
        };
        let max_wait_ms: u64 = if req.wait_for_engine_report { 3500 } else { 2000 };
        let eval_expr = format!(
            r#"(function() {{
  var needEngine = {wait_engine_js};
  var maxMs = {max_wait_ms};
  function readJson(id) {{
    var el = document.getElementById(id);
    if (!el || !el.textContent) return null;
    try {{ return JSON.parse(el.textContent); }} catch (_) {{ return null; }}
  }}
  function snapshot() {{
    return {{
      matrixReport: readJson('dw-matrix-report'),
      engineReport: readJson('dw-engine-report')
    }};
  }}
  function isReady(s) {{
    if (!s.matrixReport) return false;
    if (needEngine && !s.engineReport) return false;
    return true;
  }}
  var initial = snapshot();
  if (isReady(initial)) return Promise.resolve(initial);
  return new Promise(function(resolve) {{
    var done = false;
    var obs = null;
    var interval = null;
    var timer = null;
    function finish(val) {{
      if (done) return;
      done = true;
      if (obs) try {{ obs.disconnect(); }} catch (_) {{}}
      if (interval) clearInterval(interval);
      if (timer) clearTimeout(timer);
      resolve(val);
    }}
    function check() {{
      var s = snapshot();
      if (isReady(s)) finish(s);
    }}
    try {{
      obs = new MutationObserver(check);
      if (document.body) obs.observe(document.body, {{ childList: true, subtree: true }});
    }} catch (_) {{}}
    interval = setInterval(check, 20);
    timer = setTimeout(function() {{ finish(snapshot()); }}, maxMs);
  }});
}})()"#
        );

        let eval_res = browser
            .send_cmd(
                "Runtime.evaluate",
                json!({
                    "expression": eval_expr,
                    "awaitPromise": true,
                    "returnByValue": true,
                }),
                Some(&session_id),
                deadline,
            )
            .await?;

        let report_val = eval_res
            .get("result")
            .and_then(|r| r.get("value"))
            .cloned()
            .unwrap_or(Value::Null);
        let matrix_report = report_val
            .get("matrixReport")
            .filter(|v| !v.is_null())
            .cloned();
        let engine_report = report_val
            .get("engineReport")
            .filter(|v| !v.is_null())
            .cloned();

        let shot = browser
            .send_cmd(
                "Page.captureScreenshot",
                json!({
                    "format": "png",
                    "fromSurface": true,
                }),
                Some(&session_id),
                deadline,
            )
            .await?;
        let b64 = shot
            .get("data")
            .and_then(Value::as_str)
            .ok_or_else(|| "Page.captureScreenshot missing base64 data".to_string())?;
        let png_bytes = B64
            .decode(b64)
            .map_err(|e| format!("decode CDP PNG screenshot: {e}"))?;

        Ok((png_bytes, matrix_report, engine_report))
    }
}

impl Drop for ChromeCdpPool {
    fn drop(&mut self) {
        if let Some(h) = self.handle.get_mut().take() {
            h.kill_now();
        }
    }
}

fn extract_devtools_ws_url(line: &str) -> Option<String> {
    let marker = "DevTools listening on ";
    let idx = line.find(marker)?;
    let url = line[idx + marker.len()..].trim();
    if url.starts_with("ws://127.0.0.1:") || url.starts_with("ws://localhost:") {
        Some(url.to_string())
    } else {
        None
    }
}

/// Discovers a local Chrome/Chromium/Brave binary for headless visual verification.
/// Returns `None` when `DOTWORK_DISABLE_HEADLESS_CHROME=1` or no browser binary exists.
pub fn discover_headless_chrome_bin() -> Option<PathBuf> {
    if std::env::var("DOTWORK_DISABLE_HEADLESS_CHROME").is_ok_and(|v| v == "1" || v == "true") {
        return None;
    }
    if let Ok(explicit) = std::env::var("CHROME_PATH") {
        let p = PathBuf::from(explicit.trim());
        if p.is_file() {
            return Some(p);
        }
    }
    for candidate in [
        "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
        "/Applications/Chromium.app/Contents/MacOS/Chromium",
        "/Applications/Brave Browser.app/Contents/MacOS/Brave Browser",
        "/usr/bin/google-chrome",
        "/usr/bin/chromium",
        "/usr/bin/chromium-browser",
    ] {
        let p = PathBuf::from(candidate);
        if p.is_file() {
            return Some(p);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    async fn serve_static_html(html: String) -> (std::net::SocketAddr, oneshot::Sender<()>) {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind loopback");
        let addr = listener.local_addr().expect("addr");
        let (tx, mut rx) = oneshot::channel::<()>();
        tokio::spawn(async move {
            loop {
                tokio::select! {
                    _ = &mut rx => break,
                    Ok((mut sock, _)) = listener.accept() => {
                        let body = html.clone();
                        tokio::spawn(async move {
                            let mut buf = [0u8; 1024];
                            let _ = tokio::time::timeout(Duration::from_secs(2), sock.read(&mut buf)).await;
                            let resp = format!(
                                "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nCache-Control: no-store\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                                body.len(),
                                body
                            );
                            let _ = sock.write_all(resp.as_bytes()).await;
                            let _ = sock.shutdown().await;
                        });
                    }
                }
            }
        });
        (addr, tx)
    }

    static CHROME_TEST_LOCK: std::sync::OnceLock<tokio::sync::Mutex<()>> =
        std::sync::OnceLock::new();

    #[test]
    fn parses_loopback_devtools_ws_url() {
        let line = "DevTools listening on ws://127.0.0.1:54321/devtools/browser/abc-123";
        assert_eq!(
            extract_devtools_ws_url(line).as_deref(),
            Some("ws://127.0.0.1:54321/devtools/browser/abc-123")
        );
        // Reject non-loopback endpoints.
        assert!(extract_devtools_ws_url("DevTools listening on ws://0.0.0.0:9222/x").is_none());
    }

    #[tokio::test]
    async fn warm_cdp_pool_renders_fast_isolated_and_self_heals() {
        if discover_headless_chrome_bin().is_none() {
            return;
        }
        let html = r#"<!doctype html>
<html>
<head><meta charset="utf-8"><style>body{margin:0;background:#111;color:#fff;font:16px sans-serif;padding:24px}</style></head>
<body>
  <div id="box">Hello Warm CDP</div>
  <script>
    window.addEventListener('load', function() {
      var prev = localStorage.getItem('leak_probe');
      localStorage.setItem('leak_probe', 'dirty');
      setTimeout(function() {
        var s = document.createElement('script');
        s.id = 'dw-matrix-report';
        s.type = 'application/json';
        s.textContent = JSON.stringify({
          tileCount: 1,
          passedCount: 1,
          failedCount: 0,
          leakedStorage: prev !== null
        });
        document.body.appendChild(s);
      }, 30);
    });
  </script>
</body>
</html>"#
            .to_string();

        let _chrome_guard = CHROME_TEST_LOCK
            .get_or_init(|| tokio::sync::Mutex::new(()))
            .lock()
            .await;

        let (addr, shutdown_srv) = serve_static_html(html).await;
        let url = format!("http://{addr}/matrix.html");
        let pool = ChromeCdpPool::new();

        // 1. Cold render spawns Chrome.
        let r1 = pool
            .render(&CdpRenderRequest::new(url.clone(), 480, 320, false))
            .await
            .expect("cold render")
            .expect("chrome available");
        assert!(!r1.warm_hit, "first render must be cold spawn");
        assert!(r1.png_bytes.starts_with(b"\x89PNG\r\n\x1a\n"), "valid PNG header");
        let rep1 = r1.matrix_report.expect("matrix report present");
        assert_eq!(rep1["failedCount"], 0);
        assert_eq!(rep1["leakedStorage"], false);

        // 2. Warm render reuses persistent Chrome with an isolated BrowserContext + 2x HiDPI scale.
        let r2 = pool
            .render(&CdpRenderRequest::new(url.clone(), 480, 320, false).with_scale(2.0))
            .await
            .expect("warm render")
            .expect("chrome available");
        assert!(r2.warm_hit, "second render must hit warm CDP browser");
        let img2 = image::load_from_memory(&r2.png_bytes).expect("decode 2x png");
        assert_eq!((img2.width(), img2.height()), (960, 640));
        let rep2 = r2.matrix_report.expect("matrix report present");
        assert_eq!(
            rep2["leakedStorage"], false,
            "isolated BrowserContext must never leak localStorage between renders"
        );
        eprintln!(
            "[cdp_pool test] cold={}ms, warm={}ms",
            r1.elapsed_ms, r2.elapsed_ms
        );

        // 3. Parallel renders over the shared warm browser succeed cleanly.
        let req1 = CdpRenderRequest::new(url.clone(), 400, 300, false);
        let req2 = CdpRenderRequest::new(url.clone(), 600, 300, false);
        let (p1, p2) = tokio::join!(pool.render(&req1), pool.render(&req2));
        assert!(p1.expect("p1").expect("p1 some").warm_hit);
        assert!(p2.expect("p2").expect("p2 some").warm_hit);

        // 4. Simulate unexpected Chrome crash -> automatic self-healing respawn!
        pool.kill_browser_for_test().await;
        let r_healed = pool
            .render(&CdpRenderRequest::new(url.clone(), 480, 320, false))
            .await
            .expect("self-healed render")
            .expect("chrome available");
        assert!(r_healed.png_bytes.starts_with(b"\x89PNG\r\n\x1a\n"));
        let st = pool.stats();
        assert_eq!(st.renders_total, 5);
        assert!(st.warm_hits >= 3);
        assert_eq!(st.cold_spawns, 1);
        assert_eq!(st.respawns, 1);

        pool.shutdown().await;
        let _ = shutdown_srv.send(());
    }

    #[tokio::test]
    async fn session_store_reuses_warm_cdp_pool_across_candidate_verifies() {
        if discover_headless_chrome_bin().is_none() {
            return;
        }
        let store = crate::SessionStore::new(
            crate::designer::LlmDesignerProvider::from_env(),
            crate::vision::AutoVisionProvider::from_env(),
            false,
        );
        let _chrome_guard = CHROME_TEST_LOCK
            .get_or_init(|| tokio::sync::Mutex::new(()))
            .lock()
            .await;

        let dir = tempfile::tempdir().expect("tempdir");
        std::fs::write(dir.path().join("dotwork.toml"), "[paperclip]\n").unwrap();
        let pc_a = r#"target html
public component Card {
  render div {
    style { padding: 16px; background: #18181b; color: #f4f4f5; }
    h2 { text "Hello Warm CDP" }
  }
}
"#;
        let pc_b = r#"target html
public component Card {
  render div {
    style { padding: 20px; background: #0f172a; color: #e2e8f0; }
    h2 { text "Updated Warm CDP" }
  }
}
"#;
        std::fs::write(dir.path().join("app.pc"), pc_a).unwrap();
        let (sid, _, _) = store
            .open_session(crate::OpenSessionInput {
                source_path: Some(dir.path().join("app.pc")),
                ..Default::default()
            })
            .expect("open session");

        let mut ov1 = std::collections::BTreeMap::new();
        ov1.insert("app.pc".to_string(), pc_a.to_string());
        let out1 = store
            .capture_visual(
                &sid,
                &crate::CapturePlan::Single {
                    at_secs: None,
                    preview_patch: None,
                    pc_overrides: ov1,
                },
            )
            .await
            .expect("first candidate capture");
        assert_eq!(out1.source, "headless-chrome-candidate");
        assert!(out1
            .contact_sheet_png
            .as_ref()
            .is_some_and(|b| b.starts_with(b"\x89PNG\r\n\x1a\n")));
        assert_eq!(
            out1.layout_report
                .as_ref()
                .and_then(|r| r["failedCount"].as_u64()),
            Some(0)
        );

        let mut ov2 = std::collections::BTreeMap::new();
        ov2.insert("app.pc".to_string(), pc_b.to_string());
        let t_warm = Instant::now();
        let out2 = store
            .capture_visual(
                &sid,
                &crate::CapturePlan::Single {
                    at_secs: None,
                    preview_patch: None,
                    pc_overrides: ov2,
                },
            )
            .await
            .expect("second warm candidate capture");
        let warm_ms = t_warm.elapsed().as_millis();
        assert_eq!(out2.source, "headless-chrome-candidate");
        assert_eq!(
            out2.layout_report
                .as_ref()
                .and_then(|r| r["failedCount"].as_u64()),
            Some(0)
        );
        let stats = store.cdp_pool().stats();
        assert_eq!(stats.cold_spawns, 1);
        assert!(
            stats.warm_hits >= 1,
            "expected warm hit on second verify: {stats:?}"
        );
        eprintln!("[session_store warm verify] warm_capture={warm_ms}ms stats={stats:?}");

        store.cdp_pool().shutdown().await;
    }
}
