//! [`Server`]: bind a socket, build the studio and start the routes. [`RunningServer`]: one you
//! can stop from another thread (`spawn`), or block on the terminal with Ctrl-C (`run`).

use std::fmt;
use std::net::{SocketAddr, TcpListener as StdTcpListener};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

use tokio::net::TcpListener;
use tokio::runtime::Runtime;
use tokio::sync::oneshot;

use crate::config::ServerConfig;
use crate::designer::LlmDesignerProvider;
use crate::events::Hub;
use crate::host::StudioHost;
use crate::routes::{self, App};
use crate::sessions::SessionStore;
use crate::vision::AutoVisionProvider;
use crate::watch;

/// Why [`Server::bind`] couldn't start.
#[derive(Debug)]
pub enum StartError {
    /// Bad config: roots empty, non-loopback bind without `--allow-remote`, ...
    Config(String),
    /// Another server is already on this port.
    InUse(SocketAddr),
    /// An OS error.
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

/// A bound, ready server: the socket is open, the studio is running, but routes aren't serving
/// yet. Call [`Server::serve`] (async), [`Server::spawn`] (another thread) or [`Server::run`]
/// (this thread, Ctrl-C) to start answering.
pub struct Server {
    config: Arc<ServerConfig>,
    listener: StdTcpListener,
    host: StudioHost,
    hub: Hub,
    ticks: Arc<AtomicU64>,
    sessions: Arc<SessionStore>,
}

impl Server {
    /// Binds the socket and starts the studio thread. The server isn't serving yet.
    pub fn bind(config: ServerConfig) -> Result<Server, StartError> {
        config.check().map_err(StartError::Config)?;
        let listener = StdTcpListener::bind(config.bind).map_err(|error| {
            if error.kind() == std::io::ErrorKind::AddrInUse {
                StartError::InUse(config.bind)
            } else {
                StartError::Io(error.to_string())
            }
        })?;
        listener.set_nonblocking(true).map_err(|error| StartError::Io(error.to_string()))?;
        let local_addr = listener.local_addr().unwrap_or(config.bind);
        let config = Arc::new(config);
        let hub = Hub::new();
        let host = StudioHost::start(&config, hub.clone()).map_err(StartError::Config)?;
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
        Ok(Server { config, listener, host, hub, ticks, sessions })
    }

    pub fn local_addr(&self) -> SocketAddr {
        self.listener.local_addr().unwrap_or(self.config.bind)
    }

    pub fn config(&self) -> &ServerConfig {
        &self.config
    }

    pub fn host(&self) -> &StudioHost {
        &self.host
    }

    pub fn hub(&self) -> &Hub {
        &self.hub
    }

    pub fn sessions(&self) -> &Arc<SessionStore> {
        &self.sessions
    }

    /// An axum `Router` over this server's studio. Mount it in a larger router to add your own
    /// routes; otherwise call [`serve`](Self::serve) or [`run`](Self::run).
    pub fn router(&self) -> axum::Router {
        let app = App::with_sessions(
            self.config.clone(),
            self.host.clone(),
            self.ticks.clone(),
            self.sessions.clone(),
        );
        routes::router(app)
    }

    /// Serves until `shutdown` resolves, inside an already-running Tokio runtime.
    pub async fn serve(self, shutdown: impl std::future::Future<Output = ()> + Send + 'static) {
        let watcher = self.start_watcher();
        let hub = self.hub.clone();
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
                hub.close();
            })
            .await;
        drop(watcher);
    }

    /// Drives a Tokio runtime on this thread, serving until Ctrl-C.
    pub fn run(self) {
        let runtime = Runtime::new().expect("Tokio runtime");
        runtime.block_on(async {
            let shutdown = tokio::signal::ctrl_c();
            let hub = self.hub.clone();
            let watcher = self.start_watcher();
            let router = self.router();
            let listener = TcpListener::from_std(self.listener).expect("TcpListener");
            let _ = axum::serve(listener, router)
                .with_graceful_shutdown(async move {
                    let _ = shutdown.await;
                    hub.close();
                })
                .await;
            drop(watcher);
        });
    }

    /// Starts serving on its own runtime (another thread). The caller gets a handle to stop it.
    pub fn spawn(self) -> RunningServer {
        let addr = self.local_addr();
        let hub = self.hub.clone();
        let host = self.host.clone();
        let ticks = self.ticks.clone();
        let (stop, stopped) = oneshot::channel::<()>();
        let runtime = Runtime::new().expect("Tokio runtime");
        let handle = runtime.handle().clone();
        let task = handle.spawn(async move {
            self.serve(async {
                let _ = stopped.await;
            })
            .await;
        });
        RunningServer { addr, hub, host, ticks, stop: Some(stop), task: Some(task), runtime: Some(runtime) }
    }

    fn start_watcher(&self) -> Option<watch::Watching> {
        let interval = self.config.poll_interval?;
        Some(watch::start(
            self.host.clone(),
            Some(self.sessions.clone()),
            self.config.gallery_every,
            interval,
            self.ticks.clone(),
        ))
    }
}

/// A server that was [`Server::spawn`]ed: stop it by calling [`RunningServer::stop`] or dropping
/// it.
pub struct RunningServer {
    addr: SocketAddr,
    hub: Hub,
    host: StudioHost,
    ticks: Arc<AtomicU64>,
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

    pub fn host(&self) -> &StudioHost {
        &self.host
    }

    pub fn hub(&self) -> &Hub {
        &self.hub
    }

    /// How many watcher polls have finished.
    pub fn watch_ticks(&self) -> u64 {
        self.ticks.load(Ordering::Relaxed)
    }

    /// Stops the server and waits for it to finish (up to 5 seconds).
    pub fn stop(&mut self) {
        if let Some(stop) = self.stop.take() {
            let _ = stop.send(());
        }
        self.hub.close();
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
