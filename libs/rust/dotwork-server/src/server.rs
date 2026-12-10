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
        sessions.set_server_mode("standalone");
        sessions.set_studio_ui_dir(config.resolved_ui_dir());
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
