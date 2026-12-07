//! Live gRPC client bridge from `pc-lsp` to `DotworkSessionService` (`StreamPc` + `RefactorPc`).
//!
//! Keeps one persistent HTTP/2 bidirectional `StreamPc` stream open so editor `didChange`
//! keystrokes patch the live Shadow DOM canvas sub-millisecond with zero disk churn, committing
//! on `didSave` and aborting cleanly on `didClose`. `textDocument/rename` and
//! `workspace/willRenameFiles` run dry-run validation + atomic multi-file commit through
//! `DotworkSessionService.RefactorPc` so IDE and Studio share one AST engine.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use tokio::runtime::{Builder as RtBuilder, Runtime};
use tokio::sync::mpsc;
use tokio_stream::wrappers::UnboundedReceiverStream;
use tonic::transport::Channel;

use crate::text_index::normalize_path;

pub mod pb {
    tonic::include_proto!("dotwork.session.v1");
}

use pb::dotwork_session_service_client::DotworkSessionServiceClient;
use pb::{Empty, RefactorPcRequest, StreamPcChunkRequest};

const GRPC_CONNECT_TIMEOUT: Duration = Duration::from_millis(800);
const GRPC_RPC_TIMEOUT: Duration = Duration::from_secs(3);
const GRPC_REPLACE_TIMEOUT: Duration = Duration::from_millis(500);
const MAX_BACKOFF: Duration = Duration::from_secs(10);

enum GrpcCallErr {
    Connect(String),
    Rpc(String),
}

impl GrpcCallErr {
    fn into_string(self) -> String {
        match self {
            GrpcCallErr::Connect(s) | GrpcCallErr::Rpc(s) => s,
        }
    }
}

#[derive(Debug, Clone)]
pub struct StudioGrpcConfig {
    pub endpoint: String,
    pub session_id: Option<String>,
    pub pc_root: Option<PathBuf>,
}

impl StudioGrpcConfig {
    pub fn from_env() -> Option<Self> {
        let endpoint = std::env::var("DOTWORK_GRPC_ENDPOINT")
            .ok()
            .or_else(|| std::env::var("DOTWORK_GRPC_ADDR").ok())
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())?;
        let session_id = std::env::var("DOTWORK_SESSION_ID")
            .ok()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
        let pc_root = std::env::var("DOTWORK_PC_ROOT")
            .ok()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .map(PathBuf::from);
        Some(Self {
            endpoint: normalize_grpc_endpoint(&endpoint),
            session_id,
            pc_root,
        })
    }
}

pub fn normalize_grpc_endpoint(raw: &str) -> String {
    let trimmed = raw.trim().trim_end_matches('/');
    if trimmed.starts_with("http://") || trimmed.starts_with("https://") {
        trimmed.to_string()
    } else {
        format!("http://{trimmed}")
    }
}

#[derive(Debug, Clone)]
pub struct StreamAckInfo {
    pub ok: bool,
    pub error: String,
    pub rev: u64,
    pub applied: bool,
    pub hot_reloaded: bool,
    pub patch_count: u32,
    pub refactor_suggestions: Vec<serde_json::Value>,
}

#[derive(Debug, Clone)]
pub struct RefactorReplyInfo {
    pub ok: bool,
    pub error: String,
    pub rev: u64,
    pub dry_run: bool,
    pub changed_files: Vec<String>,
    pub added_files: Vec<String>,
    pub removed_files: Vec<String>,
}

struct LiveStream {
    tx: mpsc::UnboundedSender<StreamPcChunkRequest>,
    rx: tonic::Streaming<pb::StreamPcAck>,
}

pub struct StudioGrpcClient {
    config: StudioGrpcConfig,
    rt: Runtime,
    client: Option<DotworkSessionServiceClient<Channel>>,
    resolved_session_id: Option<String>,
    /// Session-authoritative `.pc` root learned from `ListSessions` (`SessionSummary.source_path`)
    /// when `config.pc_root` is not explicitly configured.
    session_pc_root: Option<PathBuf>,
    /// True once `ListSessions` has been queried for the current connection so memory-only
    /// sessions (empty `source_path`) do not re-query `ListSessions` on every keystroke.
    session_root_queried: bool,
    stream: Option<LiveStream>,
    consecutive_failures: u32,
    backoff_until: Option<Instant>,
}

/// Canonicalize the deepest existing ancestor of `path` so symlink aliases (such as macOS
/// `/tmp` vs `/private/tmp`) normalize identically even for not-yet-created rename targets.
fn canonicalize_preserving_tail(path: &std::path::Path) -> String {
    if let Ok(c) = std::fs::canonicalize(path) {
        return normalize_path(&c.to_string_lossy());
    }
    let mut cur = path;
    let mut tail: Vec<&std::ffi::OsStr> = Vec::new();
    while let Some(parent) = cur.parent() {
        if let Some(name) = cur.file_name() {
            tail.push(name);
        }
        if let Ok(canon_parent) = std::fs::canonicalize(parent) {
            let mut full = canon_parent;
            for seg in tail.into_iter().rev() {
                full.push(seg);
            }
            return normalize_path(&full.to_string_lossy());
        }
        cur = parent;
    }
    normalize_path(&path.to_string_lossy())
}

fn derive_pc_root_from_source(source_path: &str) -> Option<PathBuf> {
    let trimmed = source_path.trim();
    if trimmed.is_empty() {
        return None;
    }
    let p = PathBuf::from(trimmed);
    if p.extension().and_then(|e| e.to_str()) == Some("pc") {
        return p.parent().map(std::path::Path::to_path_buf);
    }
    if trimmed.ends_with(".dotproj") || p.join("project.json").is_file() {
        return Some(p.join("pc"));
    }
    let pc_sub = p.join("pc");
    if pc_sub.is_dir() {
        return Some(pc_sub);
    }
    Some(p)
}

impl StudioGrpcClient {
    pub fn new(mut config: StudioGrpcConfig) -> Result<Self, String> {
        config.endpoint = normalize_grpc_endpoint(&config.endpoint);
        let rt = RtBuilder::new_current_thread()
            .enable_all()
            .build()
            .map_err(|e| format!("failed to build tokio runtime for studio gRPC: {e}"))?;
        let resolved_session_id = config.session_id.clone();
        Ok(Self {
            config,
            rt,
            client: None,
            resolved_session_id,
            session_pc_root: None,
            session_root_queried: false,
            stream: None,
            consecutive_failures: 0,
            backoff_until: None,
        })
    }

    pub fn endpoint(&self) -> &str {
        &self.config.endpoint
    }

    pub fn session_id(&self) -> Option<&str> {
        self.resolved_session_id.as_deref()
    }

    /// Authoritative `.pc` root directory (explicit `config.pc_root` or session `source_path`).
    pub fn authoritative_pc_root(&self) -> Option<&PathBuf> {
        self.config.pc_root.as_ref().or(self.session_pc_root.as_ref())
    }

    /// Eagerly verify connectivity and session resolution (used by `paperclip/connectStudio`).
    pub fn probe_connection(&mut self) -> Result<String, String> {
        self.backoff_until = None;
        self.ensure_connected().map_err(GrpcCallErr::into_string)
    }

    fn record_success(&mut self) {
        self.consecutive_failures = 0;
        self.backoff_until = None;
    }

    fn record_failure(&mut self) {
        self.consecutive_failures = self.consecutive_failures.saturating_add(1);
        let shift = self.consecutive_failures.min(6);
        let wait = Duration::from_millis(250u64.saturating_mul(1u64 << shift)).min(MAX_BACKOFF);
        self.backoff_until = Some(Instant::now() + wait);
    }

    fn in_backoff(&self) -> bool {
        self.backoff_until.is_some_and(|until| Instant::now() < until)
    }

    /// Ensure the session's authoritative `source_path` has been queried (unless in backoff),
    /// then strictly map `abs_path` into a session-relative `.pc` path.
    pub fn rel_pc_path_checked(
        &mut self,
        abs_path: &str,
        workspace_roots: &[PathBuf],
    ) -> Option<String> {
        if self.config.pc_root.is_none() && !self.session_root_queried {
            if self.in_backoff() {
                // Never fall back to loose workspace heuristics while offline/in backoff.
                return None;
            }
            if self.ensure_connected().is_err() {
                self.record_failure();
                return None;
            } else {
                self.record_success();
            }
        }
        self.rel_pc_path(abs_path, workspace_roots)
    }

    /// Map an absolute workspace `.pc` file path to the relative path expected by
    /// `SessionStore` (under `pc/`). Strictly enforces session ownership via `config.pc_root`
    /// or the connected session's `source_path` (canonicalizing symlink aliases like `/tmp` vs
    /// `/private/tmp`) so multi-`.dotproj` workspaces never stream into the wrong session.
    pub fn rel_pc_path(&self, abs_path: &str, workspace_roots: &[PathBuf]) -> Option<String> {
        let norm_abs = canonicalize_preserving_tail(std::path::Path::new(abs_path));
        if !norm_abs.ends_with(".pc") {
            return None;
        }
        // 1. Authoritative pc_root (explicit config or learned from session `source_path`) —
        //    strict prefix match, never fall through to unrelated projects!
        if let Some(pc_root) = self.authoritative_pc_root() {
            let root = canonicalize_preserving_tail(pc_root);
            let root_trimmed = root.trim_end_matches('/');
            let prefix = format!("{root_trimmed}/");
            let rest = norm_abs.strip_prefix(&prefix)?;
            // Strip `"pc/"` AT MOST ONCE and only when pc_root points to the `.dotproj` container.
            let clean = if root_trimmed.ends_with(".dotproj") {
                rest.strip_prefix("pc/").unwrap_or(rest)
            } else {
                rest
            };
            return if clean.is_empty() {
                None
            } else {
                Some(clean.to_string())
            };
        }
        // 2. Fallback ONLY for memory-only sessions with no `source_path`: require explicit
        //    workspace_roots (never match arbitrary paths when workspace_roots is empty).
        for root_buf in workspace_roots {
            let root = canonicalize_preserving_tail(root_buf);
            let root_trimmed = root.trim_end_matches('/');
            let pc_prefix = format!("{root_trimmed}/pc/");
            if let Some(rest) = norm_abs.strip_prefix(&pc_prefix) {
                if !rest.is_empty() {
                    return Some(rest.to_string());
                }
            }
            let plain_prefix = format!("{root_trimmed}/");
            if let Some(rest) = norm_abs.strip_prefix(&plain_prefix) {
                if !rest.is_empty() {
                    return Some(rest.to_string());
                }
            }
        }
        None
    }

    fn ensure_connected(&mut self) -> Result<String, GrpcCallErr> {
        if self.client.is_none() {
            let endpoint = self.config.endpoint.clone();
            let client = self
                .rt
                .block_on(async {
                    let channel = tokio::time::timeout(
                        GRPC_CONNECT_TIMEOUT,
                        Channel::from_shared(endpoint.clone())
                            .map_err(|e| format!("invalid gRPC endpoint `{endpoint}`: {e}"))?
                            .connect(),
                    )
                    .await
                    .map_err(|_| format!("timed out connecting to gRPC endpoint `{endpoint}`"))?
                    .map_err(|e| format!("failed to connect to gRPC endpoint `{endpoint}`: {e}"))?;
                    Ok::<_, String>(DotworkSessionServiceClient::new(channel))
                })
                .map_err(GrpcCallErr::Connect)?;
            self.client = Some(client);
        }

        // If we already have a resolved session_id AND either explicit pc_root or we already
        // queried `ListSessions` for this connection, return immediately (zero per-keystroke RPC!).
        if let Some(ref sid) = self.resolved_session_id {
            if self.config.pc_root.is_some() || self.session_root_queried {
                return Ok(sid.clone());
            }
        }

        let client = self.client.as_mut().unwrap();
        let list_reply = self
            .rt
            .block_on(async {
                tokio::time::timeout(GRPC_CONNECT_TIMEOUT, client.list_sessions(Empty {}))
                    .await
                    .map_err(|_| "timed out listing Studio sessions".to_string())?
                    .map_err(|e| format!("ListSessions failed: {e}"))
            })
            .map_err(GrpcCallErr::Connect)?;
        let sessions = list_reply.into_inner().sessions;

        if let Some(ref target_sid) = self.resolved_session_id {
            if let Some(found) = sessions.iter().find(|s| s.session_id == *target_sid) {
                self.session_pc_root = derive_pc_root_from_source(&found.source_path);
                self.session_root_queried = true;
                return Ok(target_sid.clone());
            }
            return Err(GrpcCallErr::Connect(format!(
                "configured Studio session `{target_sid}` not found on gRPC server"
            )));
        }

        if sessions.is_empty() {
            return Err(GrpcCallErr::Connect(
                "no active Dotwork Studio session found on gRPC server".to_string(),
            ));
        }
        if sessions.len() > 1 {
            return Err(GrpcCallErr::Connect(format!(
                "multiple ({}) Studio sessions are open; configure `paperclip.sessionId` to target one explicitly",
                sessions.len()
            )));
        }
        let sid = sessions[0].session_id.clone();
        self.session_pc_root = derive_pc_root_from_source(&sessions[0].source_path);
        self.session_root_queried = true;
        self.resolved_session_id = Some(sid.clone());
        Ok(sid)
    }

    fn reset_connection(&mut self) {
        self.stream = None;
        self.client = None;
        self.session_pc_root = None;
        self.session_root_queried = false;
        if self.config.session_id.is_none() {
            self.resolved_session_id = None;
        }
    }

    /// Send a `"replace"`, `"commit"`, or `"abort"` chunk over the persistent bidirectional
    /// `DotworkSessionService.StreamPc` HTTP/2 stream.
    ///
    /// - Respects exponential backoff on all modes so offline Studio never stalls saves/closes.
    /// - `"replace"` uses a short bounded timeout without blocking retries.
    /// - `"commit"` never blindly retries after an RPC/ack timeout (only on pre-send connect/open
    ///   errors) so non-idempotent commits are never double-applied.
    pub fn stream_pc(
        &mut self,
        rel_path: &str,
        mode: &str,
        chunk: &str,
    ) -> Result<StreamAckInfo, String> {
        if self.in_backoff() {
            return Err("Studio gRPC client in backoff after recent connection failure".to_string());
        }
        let timeout = if mode == "replace" {
            GRPC_REPLACE_TIMEOUT
        } else {
            GRPC_RPC_TIMEOUT
        };
        match self.stream_pc_once(rel_path, mode, chunk, timeout) {
            Ok(ack) => {
                self.record_success();
                Ok(ack)
            }
            Err(GrpcCallErr::Connect(e)) => {
                // Pre-send connect/stream-open failure: safe to reconnect once for commit/abort.
                self.reset_connection();
                if mode == "replace" {
                    self.record_failure();
                    return Err(e);
                }
                match self.stream_pc_once(rel_path, mode, chunk, timeout) {
                    Ok(ack) => {
                        self.record_success();
                        Ok(ack)
                    }
                    Err(e2) => {
                        self.reset_connection();
                        self.record_failure();
                        Err(e2.into_string())
                    }
                }
            }
            Err(GrpcCallErr::Rpc(e)) => {
                // Request was already transmitted; reset stream without resending non-idempotent commit.
                self.reset_connection();
                self.record_failure();
                Err(e)
            }
        }
    }

    fn stream_pc_once(
        &mut self,
        rel_path: &str,
        mode: &str,
        chunk: &str,
        rpc_timeout: Duration,
    ) -> Result<StreamAckInfo, GrpcCallErr> {
        let session_id = self.ensure_connected()?;

        if self.stream.is_none() {
            let client = self.client.as_mut().unwrap();
            let (tx, rx) = mpsc::unbounded_channel::<StreamPcChunkRequest>();
            let outbound = UnboundedReceiverStream::new(rx);
            let inbound = self
                .rt
                .block_on(async {
                    tokio::time::timeout(GRPC_CONNECT_TIMEOUT, client.stream_pc(outbound))
                        .await
                        .map_err(|_| "timed out opening StreamPc stream".to_string())?
                        .map_err(|e| format!("StreamPc open failed: {e}"))
                })
                .map_err(GrpcCallErr::Connect)?;
            self.stream = Some(LiveStream {
                tx,
                rx: inbound.into_inner(),
            });
        }

        let req = StreamPcChunkRequest {
            session_id,
            path: rel_path.to_string(),
            mode: mode.to_string(),
            chunk: chunk.to_string(),
            origin: "lsp:pc-lsp".to_string(),
            stream_id: format!("lsp:{rel_path}"),
            base_rev: 0,
            include_snapshot: false,
        };

        let live = self.stream.as_mut().unwrap();
        live.tx
            .send(req)
            .map_err(|e| GrpcCallErr::Connect(format!("StreamPc send failed: {e}")))?;

        let ack = self
            .rt
            .block_on(async {
                tokio::time::timeout(rpc_timeout, live.rx.message())
                    .await
                    .map_err(|_| "timed out waiting for StreamPc ack".to_string())?
                    .map_err(|e| format!("StreamPc recv error: {e}"))?
                    .ok_or_else(|| "StreamPc stream closed by server".to_string())
            })
            .map_err(GrpcCallErr::Rpc)?;

        let refactor_suggestions = if ack.refactor_suggestions_json.trim().is_empty() {
            Vec::new()
        } else {
            serde_json::from_str::<Vec<serde_json::Value>>(&ack.refactor_suggestions_json)
                .unwrap_or_default()
        };

        Ok(StreamAckInfo {
            ok: ack.ok,
            error: ack.error,
            rev: ack.rev,
            applied: ack.applied,
            hot_reloaded: ack.hot_reloaded,
            patch_count: ack.patch_count,
            refactor_suggestions,
        })
    }

    /// Execute a dry-run validation or atomic multi-file commit via
    /// `DotworkSessionService.RefactorPc`, forwarding `expected_rev` (0 = unconstrained)
    /// and never blindly retrying non-idempotent commits after transmission.
    pub fn refactor_pc(
        &mut self,
        op: &paperclip::GraphMutationOp,
        dry_run: bool,
        expected_rev: u64,
    ) -> Result<RefactorReplyInfo, String> {
        if self.in_backoff() {
            return Err("Studio gRPC client in backoff after recent connection failure".to_string());
        }
        let op_json =
            serde_json::to_string(op).map_err(|e| format!("serialize GraphMutationOp: {e}"))?;
        match self.refactor_pc_once(&op_json, dry_run, expected_rev) {
            Ok(reply) => {
                self.record_success();
                Ok(reply)
            }
            Err(GrpcCallErr::Connect(_)) => {
                self.reset_connection();
                match self.refactor_pc_once(&op_json, dry_run, expected_rev) {
                    Ok(reply) => {
                        self.record_success();
                        Ok(reply)
                    }
                    Err(e2) => {
                        self.reset_connection();
                        self.record_failure();
                        Err(e2.into_string())
                    }
                }
            }
            Err(GrpcCallErr::Rpc(e)) => {
                // Only dry-run is idempotent to retry after an RPC error; commits are never re-sent.
                self.reset_connection();
                if dry_run {
                    if let Ok(reply) = self.refactor_pc_once(&op_json, true, expected_rev) {
                        self.record_success();
                        return Ok(reply);
                    }
                }
                self.record_failure();
                Err(e)
            }
        }
    }

    fn refactor_pc_once(
        &mut self,
        op_json: &str,
        dry_run: bool,
        expected_rev: u64,
    ) -> Result<RefactorReplyInfo, GrpcCallErr> {
        let session_id = self.ensure_connected()?;
        let client = self.client.as_mut().unwrap();
        let req = RefactorPcRequest {
            session_id,
            op_json: op_json.to_string(),
            dry_run,
            origin: "lsp:pc-lsp".to_string(),
            expected_rev,
            policy: "lastWriteWins".to_string(),
            include_snapshot: false,
        };
        let reply = self
            .rt
            .block_on(async {
                tokio::time::timeout(GRPC_RPC_TIMEOUT, client.refactor_pc(req))
                    .await
                    .map_err(|_| "timed out calling RefactorPc".to_string())?
                    .map_err(|e| format!("RefactorPc RPC failed: {e}"))
            })
            .map_err(GrpcCallErr::Rpc)?
            .into_inner();
        Ok(RefactorReplyInfo {
            ok: reply.ok,
            error: reply.error,
            rev: reply.rev,
            dry_run: reply.dry_run,
            changed_files: reply.changed_files,
            added_files: reply.added_files,
            removed_files: reply.removed_files,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rel_pc_path_is_strict_and_never_matches_unrelated_files() {
        let client_with_root = StudioGrpcClient::new(StudioGrpcConfig {
            endpoint: "127.0.0.1:50051".to_string(),
            session_id: Some("s1".to_string()),
            pc_root: Some(PathBuf::from("/work/proj.dotproj/pc")),
        })
        .unwrap();
        let roots = vec![PathBuf::from("/work/other")];
        assert_eq!(
            client_with_root
                .rel_pc_path("/work/proj.dotproj/pc/ui/card.pc", &roots)
                .as_deref(),
            Some("ui/card.pc")
        );
        // Subfolder literally named `pc/` inside pc_root must NOT be stripped!
        assert_eq!(
            client_with_root
                .rel_pc_path("/work/proj.dotproj/pc/pc/nested.pc", &roots)
                .as_deref(),
            Some("pc/nested.pc")
        );
        // Authoritative pc_root rejects files from another .dotproj or workspace root!
        assert_eq!(
            client_with_root.rel_pc_path("/work/other.dotproj/pc/card.pc", &roots),
            None
        );
        assert_eq!(
            client_with_root.rel_pc_path("/work/other/card.pc", &roots),
            None
        );

        let mut client_session_root = StudioGrpcClient::new(StudioGrpcConfig {
            endpoint: "127.0.0.1:50051".to_string(),
            session_id: Some("s1".to_string()),
            pc_root: None,
        })
        .unwrap();
        client_session_root.session_pc_root =
            derive_pc_root_from_source("/work/a.dotproj");
        assert_eq!(
            client_session_root
                .rel_pc_path("/work/a.dotproj/pc/ui.pc", &roots)
                .as_deref(),
            Some("ui.pc")
        );
        // Project B in the same workspace is strictly rejected!
        assert_eq!(
            client_session_root.rel_pc_path("/work/b.dotproj/pc/ui.pc", &roots),
            None
        );

        // Unrelated file with empty workspace_roots and no session root must return None.
        let client_empty = StudioGrpcClient::new(StudioGrpcConfig {
            endpoint: "127.0.0.1:50051".to_string(),
            session_id: None,
            pc_root: None,
        })
        .unwrap();
        assert_eq!(
            client_empty.rel_pc_path("/work/b.dotproj/pc/ui.pc", &[]),
            None
        );
        assert_eq!(
            client_empty.rel_pc_path("/Users/someone/stray.pc", &roots),
            None
        );
    }
}
