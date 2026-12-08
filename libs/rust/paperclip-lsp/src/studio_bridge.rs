//! Live WebSocket JSON client bridge from `paperclip-lsp` to a Studio session server
//! (`list_sessions`, `stream_pc`, `refactor_pc`) over a single `/ws` endpoint.
//!
//! 100% target- and host-agnostic: zero gRPC/protobuf/tonic dependencies and zero `dotwork_*` imports.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use futures_util::{SinkExt, StreamExt};
use serde_json::{json, Value};
use tokio::net::TcpStream;
use tokio::runtime::{Builder as RtBuilder, Runtime};
use tokio_tungstenite::{connect_async, tungstenite::Message, MaybeTlsStream, WebSocketStream};

use crate::text_index::normalize_path;

const WS_CONNECT_TIMEOUT: Duration = Duration::from_millis(800);
const WS_RPC_TIMEOUT: Duration = Duration::from_secs(3);
const WS_REPLACE_TIMEOUT: Duration = Duration::from_millis(500);
const MAX_BACKOFF: Duration = Duration::from_secs(10);

enum BridgeErr {
    Connect(String),
    Rpc(String),
}

impl BridgeErr {
    fn into_string(self) -> String {
        match self {
            BridgeErr::Connect(s) | BridgeErr::Rpc(s) => s,
        }
    }
}

#[derive(Debug, Clone)]
pub struct StudioBridgeConfig {
    pub endpoint: String,
    pub session_id: Option<String>,
    pub pc_root: Option<PathBuf>,
}

impl StudioBridgeConfig {
    pub fn from_env() -> Option<Self> {
        let endpoint = std::env::var("PAPERCLIP_STUDIO_WS")
            .ok()
            .or_else(|| std::env::var("STUDIO_WS_URL").ok())
            .or_else(|| std::env::var("DOTWORK_STUDIO_WS").ok())
            .or_else(|| std::env::var("DOTWORK_HTTP_ENDPOINT").ok())
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())?;
        let session_id = std::env::var("PAPERCLIP_SESSION_ID")
            .ok()
            .or_else(|| std::env::var("DOTWORK_SESSION_ID").ok())
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
        let pc_root = std::env::var("PAPERCLIP_PC_ROOT")
            .ok()
            .or_else(|| std::env::var("DOTWORK_PC_ROOT").ok())
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .map(PathBuf::from);
        Some(Self {
            endpoint: normalize_ws_endpoint(&endpoint),
            session_id,
            pc_root,
        })
    }
}

pub fn normalize_ws_endpoint(raw: &str) -> String {
    let trimmed = raw.trim().trim_end_matches('/');
    let ws_base = if let Some(rest) = trimmed.strip_prefix("https://") {
        format!("wss://{rest}")
    } else if let Some(rest) = trimmed.strip_prefix("http://") {
        format!("ws://{rest}")
    } else if trimmed.starts_with("ws://") || trimmed.starts_with("wss://") {
        trimmed.to_string()
    } else {
        format!("ws://{trimmed}")
    };
    if ws_base.ends_with("/ws") {
        ws_base
    } else {
        format!("{ws_base}/ws")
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
    pub refactor_suggestions: Vec<Value>,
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

pub struct StudioBridgeClient {
    config: StudioBridgeConfig,
    rt: Runtime,
    ws: Option<WebSocketStream<MaybeTlsStream<TcpStream>>>,
    next_id: u64,
    resolved_session_id: Option<String>,
    session_pc_root: Option<PathBuf>,
    session_root_queried: bool,
    consecutive_failures: u32,
    backoff_until: Option<Instant>,
}

impl StudioBridgeClient {
    pub fn new(mut config: StudioBridgeConfig) -> Result<Self, String> {
        config.endpoint = normalize_ws_endpoint(&config.endpoint);
        let rt = RtBuilder::new_current_thread()
            .enable_all()
            .build()
            .map_err(|e| format!("failed to build tokio runtime for studio WS bridge: {e}"))?;
        let resolved_session_id = config.session_id.clone();
        Ok(Self {
            config,
            rt,
            ws: None,
            next_id: 1,
            resolved_session_id,
            session_pc_root: None,
            session_root_queried: false,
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

    pub fn authoritative_pc_root(&self) -> Option<&PathBuf> {
        self.config.pc_root.as_ref().or(self.session_pc_root.as_ref())
    }

    pub fn probe_connection(&mut self) -> Result<String, String> {
        self.backoff_until = None;
        self.ensure_connected().map_err(BridgeErr::into_string)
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

    fn reset_connection(&mut self) {
        self.ws = None;
        if self.config.session_id.is_none() {
            self.resolved_session_id = None;
        }
        self.session_pc_root = None;
        self.session_root_queried = false;
    }

    pub fn rel_pc_path_checked(
        &mut self,
        abs_path: &str,
        workspace_roots: &[PathBuf],
    ) -> Option<String> {
        if self.config.pc_root.is_none() && !self.session_root_queried {
            if self.in_backoff() {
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

    pub fn rel_pc_path(&self, abs_path: &str, workspace_roots: &[PathBuf]) -> Option<String> {
        let norm_abs = canonicalize_preserving_tail(std::path::Path::new(abs_path));
        if !norm_abs.ends_with(".pc") {
            return None;
        }
        if let Some(pc_root) = self.authoritative_pc_root() {
            let root = canonicalize_preserving_tail(pc_root);
            let root_trimmed = root.trim_end_matches('/');
            let prefix = format!("{root_trimmed}/");
            let rest = norm_abs.strip_prefix(&prefix)?;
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

    fn send_rpc(&mut self, mut payload: Value, timeout: Duration) -> Result<Value, BridgeErr> {
        let req_id = self.next_id;
        self.next_id += 1;
        if let Some(obj) = payload.as_object_mut() {
            obj.insert("id".to_string(), json!(req_id));
        }
        let ws = self
            .ws
            .as_mut()
            .ok_or_else(|| BridgeErr::Connect("WebSocket not connected".to_string()))?;
        let text = payload.to_string();
        self.rt.block_on(async {
            tokio::time::timeout(timeout, async {
                ws.send(Message::Text(text.into()))
                    .await
                    .map_err(|e| BridgeErr::Rpc(format!("ws send failed: {e}")))?;
                while let Some(frame) = ws.next().await {
                    match frame {
                        Ok(Message::Text(txt)) => {
                            if let Ok(val) = serde_json::from_str::<Value>(&txt) {
                                if val.get("id").and_then(Value::as_u64) == Some(req_id) {
                                    return Ok(val);
                                }
                            }
                        }
                        Ok(Message::Close(_)) => {
                            return Err(BridgeErr::Rpc("ws closed by server".to_string()));
                        }
                        Ok(_) => continue,
                        Err(e) => return Err(BridgeErr::Rpc(format!("ws recv failed: {e}"))),
                    }
                }
                Err(BridgeErr::Rpc("ws stream ended unexpectedly".to_string()))
            })
            .await
            .map_err(|_| BridgeErr::Rpc("timed out waiting for studio WS reply".to_string()))?
        })
    }

    fn ensure_connected(&mut self) -> Result<String, BridgeErr> {
        if self.ws.is_none() {
            let url = self.config.endpoint.clone();
            let ws = self
                .rt
                .block_on(async {
                    tokio::time::timeout(WS_CONNECT_TIMEOUT, connect_async(&url))
                        .await
                        .map_err(|_| format!("timed out connecting to studio WS at {url}"))?
                        .map_err(|e| format!("failed to connect to studio WS at {url}: {e}"))
                        .map(|(stream, _)| stream)
                })
                .map_err(BridgeErr::Connect)?;
            self.ws = Some(ws);
        }

        let need_root = self.config.pc_root.is_none() && !self.session_root_queried;
        if self.resolved_session_id.is_none() || need_root {
            let resp = self.send_rpc(json!({ "type": "list_sessions" }), WS_RPC_TIMEOUT)?;
            let sessions = resp
                .get("sessions")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default();
            if let Some(target_sid) = self.resolved_session_id.clone() {
                if let Some(found) = sessions
                    .iter()
                    .find(|s| s.get("id").and_then(Value::as_str) == Some(target_sid.as_str()))
                {
                    if let Some(src) = found.get("sourcePath").and_then(Value::as_str) {
                        self.session_pc_root = derive_pc_root_from_source(src);
                    }
                }
                self.session_root_queried = true;
            } else if let Some(first) = sessions.first() {
                let sid = first
                    .get("id")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string();
                if sid.is_empty() {
                    return Err(BridgeErr::Connect("no active studio session found".to_string()));
                }
                if let Some(src) = first.get("sourcePath").and_then(Value::as_str) {
                    self.session_pc_root = derive_pc_root_from_source(src);
                }
                self.resolved_session_id = Some(sid);
                self.session_root_queried = true;
            } else {
                return Err(BridgeErr::Connect("no active studio session found".to_string()));
            }
        }

        self.resolved_session_id
            .clone()
            .ok_or_else(|| BridgeErr::Connect("no active studio session".to_string()))
    }

    pub fn stream_pc(
        &mut self,
        rel_path: &str,
        mode: &str,
        chunk: &str,
    ) -> Result<StreamAckInfo, String> {
        if self.in_backoff() {
            return Err("studio bridge in reconnect backoff".to_string());
        }
        match self.stream_pc_once(rel_path, mode, chunk) {
            Ok(ack) => {
                self.record_success();
                Ok(ack)
            }
            Err(BridgeErr::Connect(_)) | Err(BridgeErr::Rpc(_)) => {
                self.reset_connection();
                if mode == "commit" {
                    self.record_failure();
                    return Err("stream_pc commit failed before reconnect".to_string());
                }
                match self.stream_pc_once(rel_path, mode, chunk) {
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
        }
    }

    fn stream_pc_once(
        &mut self,
        rel_path: &str,
        mode: &str,
        chunk: &str,
    ) -> Result<StreamAckInfo, BridgeErr> {
        let session_id = self.ensure_connected()?;
        let timeout = if mode == "replace" {
            WS_REPLACE_TIMEOUT
        } else {
            WS_RPC_TIMEOUT
        };
        let resp = self.send_rpc(
            json!({
                "type": "stream_pc",
                "sessionId": session_id,
                "path": rel_path,
                "mode": mode,
                "chunk": chunk,
                "origin": "lsp:pc-lsp",
                "streamId": format!("lsp:{rel_path}"),
            }),
            timeout,
        )?;
        Ok(StreamAckInfo {
            ok: resp.get("ok").and_then(Value::as_bool).unwrap_or(false),
            error: resp
                .get("error")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string(),
            rev: resp.get("rev").and_then(Value::as_u64).unwrap_or(0),
            applied: resp.get("applied").and_then(Value::as_bool).unwrap_or(false),
            hot_reloaded: resp
                .get("hotReloaded")
                .and_then(Value::as_bool)
                .unwrap_or(false),
            patch_count: resp
                .get("patchCount")
                .and_then(Value::as_u64)
                .unwrap_or(0) as u32,
            refactor_suggestions: resp
                .get("refactorSuggestions")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default(),
        })
    }

    pub fn refactor_pc(
        &mut self,
        op: &paperclip::GraphMutationOp,
        dry_run: bool,
        expected_rev: u64,
    ) -> Result<RefactorReplyInfo, String> {
        if self.in_backoff() {
            return Err("studio bridge in reconnect backoff".to_string());
        }
        let op_val = serde_json::to_value(op).map_err(|e| format!("serialize op: {e}"))?;
        match self.refactor_pc_once(&op_val, dry_run, expected_rev) {
            Ok(reply) => {
                self.record_success();
                Ok(reply)
            }
            Err(BridgeErr::Connect(_)) => {
                self.reset_connection();
                match self.refactor_pc_once(&op_val, dry_run, expected_rev) {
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
            Err(BridgeErr::Rpc(e)) => {
                self.reset_connection();
                if dry_run {
                    if let Ok(reply) = self.refactor_pc_once(&op_val, true, expected_rev) {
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
        op_val: &Value,
        dry_run: bool,
        expected_rev: u64,
    ) -> Result<RefactorReplyInfo, BridgeErr> {
        let session_id = self.ensure_connected()?;
        let resp = self.send_rpc(
            json!({
                "type": "refactor_pc",
                "sessionId": session_id,
                "op": op_val,
                "dryRun": dry_run,
                "origin": "lsp:pc-lsp",
                "expectedRev": expected_rev,
            }),
            WS_RPC_TIMEOUT,
        )?;
        let str_list = |key: &str| -> Vec<String> {
            resp.get(key)
                .and_then(Value::as_array)
                .map(|arr| {
                    arr.iter()
                        .filter_map(Value::as_str)
                        .map(str::to_string)
                        .collect()
                })
                .unwrap_or_default()
        };
        Ok(RefactorReplyInfo {
            ok: resp.get("ok").and_then(Value::as_bool).unwrap_or(false),
            error: resp
                .get("error")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string(),
            rev: resp.get("rev").and_then(Value::as_u64).unwrap_or(0),
            dry_run: resp.get("dryRun").and_then(Value::as_bool).unwrap_or(dry_run),
            changed_files: str_list("changedFiles"),
            added_files: str_list("addedFiles"),
            removed_files: str_list("removedFiles"),
        })
    }
}

fn canonicalize_preserving_tail(path: &std::path::Path) -> String {
    if let Ok(canon) = std::fs::canonicalize(path) {
        return normalize_path(&canon.to_string_lossy());
    }
    let mut cur = path.to_path_buf();
    let mut tail: Vec<std::ffi::OsString> = Vec::new();
    while let Some(name) = cur.file_name() {
        tail.push(name.to_os_string());
        if !cur.pop() {
            break;
        }
        if let Ok(mut base) = std::fs::canonicalize(&cur) {
            for part in tail.into_iter().rev() {
                base.push(part);
            }
            return normalize_path(&base.to_string_lossy());
        }
    }
    normalize_path(&path.to_string_lossy())
}

fn derive_pc_root_from_source(source_path: &str) -> Option<PathBuf> {
    let trimmed = source_path.trim();
    if trimmed.is_empty() {
        return None;
    }
    let p = std::path::Path::new(trimmed);
    if p.extension().and_then(|s| s.to_str()) == Some("pc") {
        p.parent().map(PathBuf::from)
    } else if p.extension().and_then(|s| s.to_str()) == Some("dotproj") {
        Some(p.join("pc"))
    } else {
        Some(p.to_path_buf())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rel_pc_path_is_strict_and_never_matches_unrelated_files() {
        let client_with_root = StudioBridgeClient::new(StudioBridgeConfig {
            endpoint: "127.0.0.1:8651".to_string(),
            session_id: Some("s1".to_string()),
            pc_root: Some(PathBuf::from("/work/proj.dotproj/pc")),
        })
        .unwrap();
        assert_eq!(client_with_root.endpoint(), "ws://127.0.0.1:8651/ws");
        let roots = vec![PathBuf::from("/work/other")];
        assert_eq!(
            client_with_root
                .rel_pc_path("/work/proj.dotproj/pc/ui/card.pc", &roots)
                .as_deref(),
            Some("ui/card.pc")
        );
        assert_eq!(
            client_with_root
                .rel_pc_path("/work/proj.dotproj/pc/pc/nested.pc", &roots)
                .as_deref(),
            Some("pc/nested.pc")
        );
        assert_eq!(
            client_with_root.rel_pc_path("/work/other.dotproj/pc/card.pc", &roots),
            None
        );

        let mut client_session_root = StudioBridgeClient::new(StudioBridgeConfig {
            endpoint: "http://127.0.0.1:8651".to_string(),
            session_id: Some("s1".to_string()),
            pc_root: None,
        })
        .unwrap();
        assert_eq!(client_session_root.endpoint(), "ws://127.0.0.1:8651/ws");
        client_session_root.session_pc_root = derive_pc_root_from_source("/work/a.dotproj");
        assert_eq!(
            client_session_root
                .rel_pc_path("/work/a.dotproj/pc/ui.pc", &roots)
                .as_deref(),
            Some("ui.pc")
        );
        assert_eq!(
            client_session_root.rel_pc_path("/work/b.dotproj/pc/ui.pc", &roots),
            None
        );

        let client_empty = StudioBridgeClient::new(StudioBridgeConfig {
            endpoint: "ws://127.0.0.1:8651/ws".to_string(),
            session_id: None,
            pc_root: None,
        })
        .unwrap();
        assert_eq!(client_empty.rel_pc_path("/work/b.dotproj/pc/ui.pc", &[]), None);
    }
}
