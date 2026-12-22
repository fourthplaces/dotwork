//! [`Server`]: bind a socket and serve Dotwork's unified HTTP/WS/MCP session router.
//! [`RunningServer`]: a spawned server handle that stops cleanly on drop or `stop()`.

use std::fmt;
use std::net::{SocketAddr, TcpListener as StdTcpListener};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

use tokio::net::TcpListener;
use tokio::runtime::Runtime;
use tokio::sync::oneshot;

use crate::config::ServerConfig;
use crate::designer::LlmDesignerProvider;
use crate::routes::{self, App};
use crate::sessions::SessionStore;
use crate::vision::AutoVisionProvider;
use crate::watch;

/// Why [`Server::bind`] couldn't start.
#[derive(Debug)]
pub enum StartError {
    Config(String),
    InUse(SocketAddr),
    Io(String),
}

impl fmt::Display for StartError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            StartError::Config(message) => write!(f, "Config: {message}"),
            StartError::InUse(addr) => write!(f, "{addr} is already in use: another server is running there."),
            StartError::Io(message) => write!(f, "I/O: {message}"),
        }
    }
}

impl std::error::Error for StartError {}

/// A bound, ready server over [`SessionStore`].
pub struct Server {
    config: Arc<ServerConfig>,
    listener: StdTcpListener,
    ticks: Arc<AtomicU64>,
    sessions: Arc<SessionStore>,
}

impl Server {
    pub fn bind(config: ServerConfig) -> Result<Server, StartError> {
        config.check().map_err(StartError::Config)?;
        let listener = StdTcpListener::bind(config.bind).map_err(|error| {
            if error.kind() == std::io::ErrorKind::AddrInUse {
                StartError::InUse(config.bind)
            } else {
                StartError::Io(error.to_string())
            }
        })?;
        listener
            .set_nonblocking(true)
            .map_err(|error| StartError::Io(error.to_string()))?;
        let local_addr = listener.local_addr().unwrap_or(config.bind);
        let config = Arc::new(config);
        let ticks = Arc::new(AtomicU64::new(0));
        let sessions = SessionStore::new(
            LlmDesignerProvider::from_env(),
            AutoVisionProvider::from_env(),
            false,
        );
        sessions.set_allowed_roots(config.roots.clone());
        sessions.set_auto_trust(config.auto_trust);
        sessions.set_server_mode("standalone");
        sessions.set_studio_ui_dir(config.resolved_ui_dir());
        if !config.allowed_hosts.is_empty() || config.auth_token.is_some() {
            let mut sec = sessions.security_config();
            for h in &config.allowed_hosts {
                if !sec.allowed_hosts.iter().any(|e| e.eq_ignore_ascii_case(h)) {
                    sec.allowed_hosts.push(h.clone());
                }
            }
            if let Some(ref token) = config.auth_token {
                sec.bearer_token = Some(token.clone());
            }
            sessions.set_security_config(sec);
        }
        sessions.set_http_base(format!("http://{local_addr}"));
        Ok(Server {
            config,
            listener,
            ticks,
            sessions,
        })
    }

    pub fn local_addr(&self) -> SocketAddr {
        self.listener.local_addr().unwrap_or(self.config.bind)
    }

    pub fn config(&self) -> &ServerConfig {
        &self.config
    }

    pub fn sessions(&self) -> &Arc<SessionStore> {
        &self.sessions
    }

    pub fn router(&self) -> axum::Router {
        let app = App::with_sessions(
            self.config.clone(),
            self.ticks.clone(),
            self.sessions.clone(),
        );
        routes::router(app)
    }

    pub async fn serve(self, shutdown: impl std::future::Future<Output = ()> + Send + 'static) {
        let watcher = self.start_watcher();
        let router = self.router();
        let listener = match TcpListener::from_std(self.listener) {
            Ok(listener) => listener,
            Err(error) => {
                eprintln!("dotwork-server: can't listen: {error}");
                return;
            }
        };
        let _ = axum::serve(listener, router)
            .with_graceful_shutdown(async move {
                shutdown.await;
            })
            .await;
        self.sessions.cdp_pool().shutdown().await;
        crate::surface_runner::shutdown_all_runners();
        drop(watcher);
    }

    pub fn run(self) {
        let runtime = Runtime::new().expect("Tokio runtime");
        runtime.block_on(async {
            let shutdown = tokio::signal::ctrl_c();
            let watcher = self.start_watcher();
            let router = self.router();
            let listener = TcpListener::from_std(self.listener).expect("TcpListener");
            let _ = axum::serve(listener, router)
                .with_graceful_shutdown(async move {
                    let _ = shutdown.await;
                })
                .await;
            self.sessions.cdp_pool().shutdown().await;
            crate::surface_runner::shutdown_all_runners();
            drop(watcher);
        });
    }

    pub fn spawn(self) -> RunningServer {
        let addr = self.local_addr();
        let ticks = self.ticks.clone();
        let sessions = self.sessions.clone();
        let (stop, stopped) = oneshot::channel::<()>();
        let runtime = Runtime::new().expect("Tokio runtime");
        let handle = runtime.handle().clone();
        let task = handle.spawn(async move {
            self.serve(async {
                let _ = stopped.await;
            })
            .await;
        });
        RunningServer {
            addr,
            ticks,
            sessions,
            stop: Some(stop),
            task: Some(task),
            runtime: Some(runtime),
        }
    }

    fn start_watcher(&self) -> Option<watch::Watching> {
        let interval = self.config.poll_interval?;
        Some(watch::start_session_pc_watcher_with_ticks(
            self.sessions.clone(),
            interval,
            self.ticks.clone(),
        ))
    }
}

pub struct RunningServer {
    addr: SocketAddr,
    ticks: Arc<AtomicU64>,
    sessions: Arc<SessionStore>,
    stop: Option<oneshot::Sender<()>>,
    task: Option<tokio::task::JoinHandle<()>>,
    runtime: Option<Runtime>,
}

impl RunningServer {
    pub fn addr(&self) -> SocketAddr {
        self.addr
    }

    pub fn url(&self) -> String {
        format!("http://{}", self.addr)
    }

    pub fn sessions(&self) -> &Arc<SessionStore> {
        &self.sessions
    }

    pub fn watch_ticks(&self) -> u64 {
        self.ticks.load(Ordering::Relaxed)
    }

    pub fn stop(&mut self) {
        if let Some(stop) = self.stop.take() {
            let _ = stop.send(());
        }
        if let (Some(task), Some(runtime)) = (self.task.take(), self.runtime.as_ref()) {
            let _ = runtime.block_on(async {
                tokio::time::timeout(std::time::Duration::from_secs(5), task).await
            });
        }
        if let Some(runtime) = self.runtime.as_ref() {
            let cdp = self.sessions.cdp_pool().clone();
            let _ = runtime.block_on(async {
                tokio::time::timeout(std::time::Duration::from_secs(2), cdp.shutdown()).await
            });
        }
        if let Some(runtime) = self.runtime.take() {
            runtime.shutdown_timeout(std::time::Duration::from_secs(1));
        }
    }
}

impl Drop for RunningServer {
    fn drop(&mut self) {
        self.stop();
    }
}

/// RAII daemon discovery lockfile under `~/.dotwork/daemons/` (or `$DOTWORK_DAEMONS_DIR`) so
/// `dotwork mcp` and `dotwork shotgun` automatically discover running `dotwork-serve` and
/// `dotwork-desktop` instances without manual `--url` wiring.
pub struct DaemonLockGuard {
    paths: Vec<std::path::PathBuf>,
}

impl Drop for DaemonLockGuard {
    fn drop(&mut self) {
        for p in &self.paths {
            let _ = std::fs::remove_file(p);
        }
    }
}

fn default_daemons_dir() -> Option<std::path::PathBuf> {
    if let Ok(override_dir) = std::env::var("DOTWORK_DAEMONS_DIR") {
        let trimmed = override_dir.trim();
        if !trimmed.is_empty() {
            return Some(std::path::PathBuf::from(trimmed));
        }
    }
    std::env::var_os("HOME").map(|h| std::path::PathBuf::from(h).join(".dotwork").join("daemons"))
}

fn find_enclosing_git_root(start: &std::path::Path) -> Option<std::path::PathBuf> {
    let mut cur = Some(start);
    while let Some(dir) = cur {
        if dir.join(".git").exists() {
            return Some(dir.to_path_buf());
        }
        cur = dir.parent();
    }
    None
}

/// Write a `~/.dotwork/daemons/*.json` discovery lockfile for one or more project roots and return
/// an RAII guard that removes them cleanly on shutdown.
pub fn register_daemon_lockfiles(
    endpoint: &str,
    roots: &[std::path::PathBuf],
    token: Option<&str>,
    kind: &str,
) -> DaemonLockGuard {
    if std::env::var("DOTWORK_DISABLE_DAEMON_LOCK")
        .ok()
        .is_some_and(|v| v == "1" || v.eq_ignore_ascii_case("true"))
    {
        return DaemonLockGuard { paths: Vec::new() };
    }
    let Some(dir) = default_daemons_dir() else {
        return DaemonLockGuard { paths: Vec::new() };
    };
    if std::fs::create_dir_all(&dir).is_err() {
        return DaemonLockGuard { paths: Vec::new() };
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700));
    }
    let pid = std::process::id();
    let now_ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0);
    let effective_roots: Vec<std::path::PathBuf> = if roots.is_empty() {
        std::env::current_dir().into_iter().collect()
    } else {
        roots.to_vec()
    };
    let mut paths = Vec::new();
    for (idx, root) in effective_roots.iter().enumerate() {
        let canon = std::fs::canonicalize(root).unwrap_or_else(|_| root.clone());
        let repo_root = find_enclosing_git_root(&canon).unwrap_or_else(|| canon.clone());
        let file = dir.join(format!("{kind}-{pid}-{idx}.json"));
        let tmp_file = dir.join(format!(".{kind}-{pid}-{idx}-{now_ms}.tmp"));
        let payload = serde_json::json!({
            "pid": pid,
            "kind": kind,
            "endpoint": endpoint,
            "mcpUrl": format!("{}/mcp", endpoint.trim_end_matches('/')),
            "token": token,
            "projectRoot": canon.to_string_lossy(),
            "repoRoot": repo_root.to_string_lossy(),
            "serverVersion": env!("CARGO_PKG_VERSION"),
            "startedAtMs": now_ms,
        });
        if let Ok(bytes) = serde_json::to_vec_pretty(&payload) {
            if write_private_atomic(&tmp_file, &file, &bytes).is_ok() {
                paths.push(file);
            }
        }
    }
    DaemonLockGuard { paths }
}

fn write_private_atomic(
    tmp: &std::path::Path,
    dest: &std::path::Path,
    bytes: &[u8],
) -> std::io::Result<()> {
    use std::io::Write;
    let mut opts = std::fs::OpenOptions::new();
    opts.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    let mut f = opts.open(tmp)?;
    f.write_all(bytes)?;
    f.sync_all()?;
    drop(f);
    if let Err(e) = std::fs::rename(tmp, dest) {
        let _ = std::fs::remove_file(tmp);
        return Err(e);
    }
    Ok(())
}
