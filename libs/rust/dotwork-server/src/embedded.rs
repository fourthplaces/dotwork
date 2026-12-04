//! Encapsulated in-process session server (HTTP/SSE/WS/MCP + `tonic` gRPC) for Rust embedders.
//!
//! Designed for desktop shells (Tauri, native macOS/Windows hosts), CLI tools, and tests that want
//! a full loopback `dotwork-server` without wiring Tokio runtimes, Axum routers, or Tonic
//! transport boilerplate themselves.
//!
//! ```no_run
//! use dotwork_server::EmbeddedSessionServer;
//!
//! let server = EmbeddedSessionServer::from_env().expect("embedded server");
//! println!("HTTP: {}", server.http_base());
//! println!("gRPC: {}", server.grpc_addr());
//! println!("MCP:  {}", server.mcp_url());
//! // Automatically shuts down both HTTP and gRPC listeners when dropped.
//! ```

use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use tokio::net::TcpListener;
use tokio::runtime::Runtime;
use tokio::sync::oneshot;
use tokio_stream::wrappers::TcpListenerStream;

use crate::designer::LlmDesignerProvider;
use crate::grpc::GrpcSessionServer;
use crate::server::StartError;
use crate::session_routes::standalone_session_router;
use crate::sessions::{ServerCapabilities, SessionStore};
use crate::vision::AutoVisionProvider;

/// A running in-process loopback session server exposing HTTP/SSE/WS/MCP and `tonic` gRPC.
///
/// Stopping is automatic on [`Drop`], or explicit via [`EmbeddedSessionServer::stop`].
pub struct EmbeddedSessionServer {
    store: Arc<SessionStore>,
    http_addr: SocketAddr,
    grpc_addr: SocketAddr,
    stop_http: Option<oneshot::Sender<()>>,
    stop_grpc: Option<oneshot::Sender<()>>,
    tasks: Vec<tokio::task::JoinHandle<()>>,
    runtime: Option<Runtime>,
}

impl EmbeddedSessionServer {
    /// Starts an embedded loopback server configured from environment variables
    /// (`GEMINI_API_KEY`, `ANTHROPIC_API_KEY`, `DOTWORK_VISION_PROVIDER`, etc.).
    pub fn from_env() -> Result<Self, StartError> {
        let store = SessionStore::new(
            LlmDesignerProvider::from_env(),
            AutoVisionProvider::from_env(),
            true,
        );
        Self::spawn_loopback(store)
    }

    /// Starts an embedded loopback server backed by an existing [`SessionStore`].
    ///
    /// Binds ephemeral loopback ports (`127.0.0.1:0`) for both HTTP/WS/SSE/MCP and `tonic` gRPC.
    pub fn spawn_loopback(store: Arc<SessionStore>) -> Result<Self, StartError> {
        let runtime = Runtime::new().map_err(|e| StartError::Io(format!("tokio runtime: {e}")))?;

        let (http_listener, grpc_listener) = runtime.block_on(async {
            let http = TcpListener::bind("127.0.0.1:0")
                .await
                .map_err(|e| StartError::Io(format!("bind http: {e}")))?;
            let grpc = TcpListener::bind("127.0.0.1:0")
                .await
                .map_err(|e| StartError::Io(format!("bind grpc: {e}")))?;
            Ok::<_, StartError>((http, grpc))
        })?;

        let http_addr = http_listener
            .local_addr()
            .map_err(|e| StartError::Io(format!("http local_addr: {e}")))?;
        let grpc_addr = grpc_listener
            .local_addr()
            .map_err(|e| StartError::Io(format!("grpc local_addr: {e}")))?;

        let (stop_http, http_shutdown) = oneshot::channel::<()>();
        let (stop_grpc, grpc_shutdown) = oneshot::channel::<()>();

        let http_router = standalone_session_router(store.clone());
        let http_task = runtime.spawn(async move {
            let _ = axum::serve(http_listener, http_router)
                .with_graceful_shutdown(async move {
                    let _ = http_shutdown.await;
                })
                .await;
        });

        let grpc_svc = GrpcSessionServer::new(store.clone()).into_service();
        let grpc_incoming = TcpListenerStream::new(grpc_listener);
        let grpc_task = runtime.spawn(async move {
            let _ = tonic::transport::Server::builder()
                .add_service(grpc_svc)
                .serve_with_incoming_shutdown(grpc_incoming, async move {
                    let _ = grpc_shutdown.await;
                })
                .await;
        });

        Ok(Self {
            store,
            http_addr,
            grpc_addr,
            stop_http: Some(stop_http),
            stop_grpc: Some(stop_grpc),
            tasks: vec![http_task, grpc_task],
            runtime: Some(runtime),
        })
    }

    /// The shared in-process [`SessionStore`].
    pub fn store(&self) -> &Arc<SessionStore> {
        &self.store
    }

    /// Bound loopback socket address for HTTP/SSE/WS/MCP.
    pub fn http_addr(&self) -> SocketAddr {
        self.http_addr
    }

    /// Base HTTP URL (e.g. `http://127.0.0.1:54321`).
    pub fn http_base(&self) -> String {
        format!("http://{}", self.http_addr)
    }

    /// Bound loopback socket address for `tonic` gRPC (`DotworkSessionService`).
    pub fn grpc_addr(&self) -> SocketAddr {
        self.grpc_addr
    }

    /// Streamable HTTP MCP JSON-RPC endpoint URL.
    pub fn mcp_url(&self) -> String {
        format!("http://{}/mcp", self.http_addr)
    }

    /// Full per-session HTTP endpoint URL to pass to `<DotworkStudio endpoint={...} />`.
    pub fn session_endpoint(&self, session_id: &str) -> String {
        format!("http://{}/api/dotwork/sessions/{session_id}", self.http_addr)
    }

    /// Snapshot of server capabilities (LLM Designer, Vision/CoreML/Qwen, gRPC, MCP).
    pub fn capabilities(&self) -> ServerCapabilities {
        self.store.capabilities()
    }

    /// Gracefully stops both HTTP and gRPC listeners and drains the background runtime.
    pub fn stop(&mut self) {
        if let Some(tx) = self.stop_http.take() {
            let _ = tx.send(());
        }
        if let Some(tx) = self.stop_grpc.take() {
            let _ = tx.send(());
        }
        if let Some(runtime) = self.runtime.as_ref() {
            for task in self.tasks.drain(..) {
                runtime.block_on(async {
                    let _ = tokio::time::timeout(Duration::from_secs(2), task).await;
                });
            }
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
