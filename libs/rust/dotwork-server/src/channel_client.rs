//! Generic, host-agnostic async Rust client SDK for Dotwork's Two-Lane `WorkspaceChannel`
//! (`/api/dotwork/workspaces/{id}/channel`) and workspace-scoped `/blobs` API.
//!
//! Designed so any external host, CLI tool, plugin, or headless participant can join a Dotwork
//! workspace cleanly with zero host-specific coupling inside Dotwork itself.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

use futures_util::{SinkExt, StreamExt};
use serde_json::{json, Value};
use tokio::sync::{mpsc, oneshot, Mutex};
use tokio_tungstenite::tungstenite::Message as WsMsg;

use crate::channel::{
    FeedTopic, ParticipantFeatures, VolatilePresenceFrame, WelcomeResponse,
    CHANNEL_PROTOCOL_VERSION,
};
use crate::doodle::{DoodleStroke, DoodleStrokeKind};
use crate::room::{BlobRef, MessageBlock, RoomEntryKind, RoomMessage};

/// Connection configuration for a generic `WorkspaceChannel` participant.
#[derive(Debug, Clone)]
pub struct ChannelClientConfig {
    /// Base HTTP URL of the Dotwork server (e.g. `"http://127.0.0.1:8651"`).
    pub base_http_url: String,
    /// Target workspace / session ID.
    pub workspace_id: String,
    /// Display name advertised in `Hello.profile.name`.
    pub name: String,
    /// Optional server launch bearer token (`?token=` / `Authorization: Bearer`).
    pub bearer_token: Option<String>,
    /// Optional server-minted capability grant token (`dwg_...`).
    pub grant_token: Option<String>,
    /// Optional boolean participant abilities advertised in `Hello.profile.features`.
    pub features: ParticipantFeatures,
    /// Capabilities advertised in `Hello.profile.capabilities` (e.g. `"ui"`, `"threads"`).
    pub capabilities: Vec<String>,
    /// Optional stable per-window identity (`?window=<id>` or tab ID).
    pub window_id: Option<String>,
    /// True when `window_id` is explicitly bound to an agent/host window (`?window=<id>`).
    pub window_bound: bool,
    /// Feed topics to subscribe to (defaults to `docs`, `threads`, `presence`, `staging`).
    pub topics: Vec<FeedTopic>,
}

impl ChannelClientConfig {
    pub fn new(
        base_http_url: impl Into<String>,
        workspace_id: impl Into<String>,
        name: impl Into<String>,
    ) -> Self {
        Self {
            base_http_url: base_http_url.into(),
            workspace_id: workspace_id.into(),
            name: name.into(),
            bearer_token: None,
            grant_token: None,
            features: ParticipantFeatures::default(),
            capabilities: vec!["threads".into(), "presence".into(), "doodle".into()],
            window_id: None,
            window_bound: false,
            topics: vec![
                FeedTopic::Docs,
                FeedTopic::Threads,
                FeedTopic::Presence,
                FeedTopic::Staging,
            ],
        }
    }
}

/// Incoming server-pushed feed or lifecycle event from the Two-Lane `WorkspaceChannel`.
#[derive(Debug, Clone)]
pub enum ChannelServerEvent {
    DurableFeed {
        topic: String,
        seq: u64,
        event_type: String,
        rev: u64,
        payload: Value,
    },
    VolatileFeed {
        event_type: String,
        rev: u64,
        payload: Value,
    },
    ResyncRequired {
        epoch: u64,
        rev: u64,
    },
    Closed,
}

type PendingMap = Arc<Mutex<HashMap<String, oneshot::Sender<Result<Value, String>>>>>;

/// Reusable async Rust client for Dotwork's Two-Lane `WorkspaceChannel` + `/blobs`.
pub struct ChannelClient {
    config: ChannelClientConfig,
    welcome: WelcomeResponse,
    http: reqwest::Client,
    outbound_tx: mpsc::UnboundedSender<String>,
    events_rx: Mutex<mpsc::UnboundedReceiver<ChannelServerEvent>>,
    pending: PendingMap,
    next_cmd_id: AtomicU64,
}

impl ChannelClient {
    /// Connect over WebSocket, perform the `Hello ↔ Welcome` handshake, and spawn the background
    /// reader/writer multiplexer task.
    pub async fn connect(config: ChannelClientConfig) -> Result<Self, String> {
        let base_http = config.base_http_url.trim_end_matches('/').to_string();
        let ws_base = if let Some(rest) = base_http.strip_prefix("https://") {
            format!("wss://{rest}")
        } else if let Some(rest) = base_http.strip_prefix("http://") {
            format!("ws://{rest}")
        } else {
            base_http.clone()
        };

        let mut qs: Vec<String> = Vec::new();
        if let Some(ref tok) = config.bearer_token {
            qs.push(format!("token={tok}"));
        }
        if let Some(ref grant) = config.grant_token {
            qs.push(format!("grant={grant}"));
        }
        let query_suffix = if qs.is_empty() {
            String::new()
        } else {
            format!("?{}", qs.join("&"))
        };
        let ws_url = format!(
            "{ws_base}/api/dotwork/workspaces/{}/channel{query_suffix}",
            config.workspace_id
        );

        let (mut ws, _) = tokio_tungstenite::connect_async(&ws_url)
            .await
            .map_err(|e| format!("Failed to connect WorkspaceChannel ({ws_url}): {e}"))?;

        let hello_frame = json!({
            "type": "hello",
            "protocolVersion": CHANNEL_PROTOCOL_VERSION,
            "workspaceId": config.workspace_id,
            "profile": {
                "name": config.name,
                "capabilities": config.capabilities,
                "features": config.features,
                "windowId": config.window_id,
                "windowBound": config.window_bound,
            },
            "topics": config.topics,
        });
        ws.send(WsMsg::Text(hello_frame.to_string().into()))
            .await
            .map_err(|e| format!("Failed to send hello frame: {e}"))?;

        let welcome: WelcomeResponse = loop {
            match ws.next().await {
                Some(Ok(WsMsg::Text(txt))) => {
                    let val: Value = serde_json::from_str(&txt)
                        .map_err(|e| format!("Invalid handshake JSON: {e}"))?;
                    match val.get("type").and_then(Value::as_str) {
                        Some("welcome") => {
                            let w = val
                                .get("welcome")
                                .cloned()
                                .ok_or_else(|| "Missing welcome payload.".to_string())?;
                            break serde_json::from_value(w)
                                .map_err(|e| format!("Invalid WelcomeResponse: {e}"))?;
                        }
                        Some("error") => {
                            let err = val
                                .get("error")
                                .and_then(Value::as_str)
                                .unwrap_or("Handshake rejected.");
                            return Err(err.to_string());
                        }
                        _ => continue,
                    }
                }
                Some(Ok(WsMsg::Ping(p))) => {
                    let _ = ws.send(WsMsg::Pong(p)).await;
                }
                Some(Err(e)) => return Err(format!("WebSocket handshake error: {e}")),
                None | Some(Ok(WsMsg::Close(_))) => {
                    return Err("WorkspaceChannel closed during handshake.".to_string());
                }
                _ => {}
            }
        };

        let (mut ws_sink, mut ws_stream) = ws.split();
        let (outbound_tx, mut outbound_rx) = mpsc::unbounded_channel::<String>();
        let (events_tx, events_rx) = mpsc::unbounded_channel::<ChannelServerEvent>();
        let pending: PendingMap = Arc::new(Mutex::new(HashMap::new()));

        let pending_reader = pending.clone();
        let events_reader = events_tx.clone();
        tokio::spawn(async move {
            loop {
                tokio::select! {
                    biased;
                    Some(raw) = outbound_rx.recv() => {
                        if ws_sink.send(WsMsg::Text(raw.into())).await.is_err() {
                            break;
                        }
                    }
                    incoming = ws_stream.next() => {
                        match incoming {
                            Some(Ok(WsMsg::Text(txt))) => {
                                let Ok(v) = serde_json::from_str::<Value>(&txt) else {
                                    continue;
                                };
                                match v.get("type").and_then(Value::as_str).unwrap_or("") {
                                    "reply" => {
                                        if let Some(id) = v.get("id").and_then(Value::as_str) {
                                            if let Some(tx) = pending_reader.lock().await.remove(id) {
                                                let ok = v.get("ok").and_then(Value::as_bool).unwrap_or(false);
                                                if ok {
                                                    let _ = tx.send(Ok(v.get("result").cloned().unwrap_or(Value::Null)));
                                                } else {
                                                    let err = v.get("error").and_then(Value::as_str).unwrap_or("Command failed").to_string();
                                                    let _ = tx.send(Err(err));
                                                }
                                            }
                                        }
                                    }
                                    "feed" => {
                                        let lane = v.get("lane").and_then(Value::as_str).unwrap_or("durable");
                                        let event_type = v.get("eventType").and_then(Value::as_str).unwrap_or("").to_string();
                                        let rev = v.get("rev").and_then(Value::as_u64).unwrap_or(0);
                                        let payload = v.get("payload").cloned().unwrap_or(Value::Null);
                                        if lane == "volatile" {
                                            let _ = events_reader.send(ChannelServerEvent::VolatileFeed { event_type, rev, payload });
                                        } else {
                                            let topic = v.get("topic").and_then(Value::as_str).unwrap_or("docs").to_string();
                                            let seq = v.get("seq").and_then(Value::as_u64).unwrap_or(0);
                                            let _ = events_reader.send(ChannelServerEvent::DurableFeed { topic, seq, event_type, rev, payload });
                                        }
                                    }
                                    "resync_required" => {
                                        let epoch = v.get("epoch").and_then(Value::as_u64).unwrap_or(0);
                                        let rev = v.get("rev").and_then(Value::as_u64).unwrap_or(0);
                                        let _ = events_reader.send(ChannelServerEvent::ResyncRequired { epoch, rev });
                                    }
                                    _ => {}
                                }
                            }
                            Some(Ok(WsMsg::Close(_))) | None | Some(Err(_)) => break,
                            _ => {}
                        }
                    }
                }
            }
            let mut map = pending_reader.lock().await;
            for (_, tx) in map.drain() {
                let _ = tx.send(Err("WorkspaceChannel disconnected.".to_string()));
            }
            let _ = events_reader.send(ChannelServerEvent::Closed);
        });

        Ok(Self {
            config,
            welcome,
            http: reqwest::Client::new(),
            outbound_tx,
            events_rx: Mutex::new(events_rx),
            pending,
            next_cmd_id: AtomicU64::new(1),
        })
    }

    pub fn welcome(&self) -> &WelcomeResponse {
        &self.welcome
    }

    /// Receive the next durable or volatile server event.
    pub async fn recv_event(&self) -> Option<ChannelServerEvent> {
        self.events_rx.lock().await.recv().await
    }

    /// Execute any `WorkspaceChannel` command and await its structured reply.
    pub async fn command(&self, command: &str, params: Value) -> Result<Value, String> {
        let id = format!("c-{}", self.next_cmd_id.fetch_add(1, Ordering::Relaxed));
        let (tx, rx) = oneshot::channel();
        self.pending.lock().await.insert(id.clone(), tx);
        let frame = json!({
            "type": "command",
            "id": id,
            "command": command,
            "params": params,
        });
        self.outbound_tx
            .send(frame.to_string())
            .map_err(|_| "WorkspaceChannel outbound closed.".to_string())?;
        rx.await
            .map_err(|_| "WorkspaceChannel reply channel dropped.".to_string())?
    }

    /// Publish a 60Hz best-effort Volatile presence frame (cursor, hover, live doodle stroke).
    pub fn send_volatile(&self, frame: &VolatilePresenceFrame) -> Result<(), String> {
        let wire = json!({ "type": "volatile", "frame": frame });
        self.outbound_tx
            .send(wire.to_string())
            .map_err(|_| "WorkspaceChannel outbound closed.".to_string())
    }

    pub async fn typing(&self, thread_id: &str, ttl_ms: Option<u64>) -> Result<Value, String> {
        let mut p = json!({ "threadId": thread_id });
        if let Some(ttl) = ttl_ms {
            p["ttlMs"] = json!(ttl);
        }
        self.command("presence.typing", p).await
    }

    pub async fn cursor_chat(&self, text: &str, ttl_ms: Option<u64>) -> Result<Value, String> {
        let mut p = json!({ "text": text });
        if let Some(ttl) = ttl_ms {
            p["ttlMs"] = json!(ttl);
        }
        self.command("presence.cursorChat", p).await
    }

    pub async fn spotlight(
        &self,
        x: f64,
        y: f64,
        document: Option<&str>,
        label: Option<&str>,
        ttl_ms: Option<u64>,
    ) -> Result<Value, String> {
        let mut p = json!({ "x": x, "y": y });
        if let Some(d) = document {
            p["document"] = json!(d);
        }
        if let Some(l) = label {
            p["label"] = json!(l);
        }
        if let Some(ttl) = ttl_ms {
            p["ttlMs"] = json!(ttl);
        }
        self.command("presence.spotlight", p).await
    }

    pub async fn post_entry(
        &self,
        thread_id: &str,
        text: impl Into<String>,
        attachments: Vec<BlobRef>,
        blocks: Vec<MessageBlock>,
    ) -> Result<RoomMessage, String> {
        let res = self
            .command(
                "thread.postEntry",
                json!({
                    "threadId": thread_id,
                    "kind": RoomEntryKind::Message,
                    "text": text.into(),
                    "attachments": attachments,
                    "blocks": blocks,
                }),
            )
            .await?;
        serde_json::from_value(res.get("message").cloned().unwrap_or(Value::Null))
            .map_err(|e| format!("Invalid RoomMessage reply: {e}"))
    }

    pub async fn answer_prompt(
        &self,
        entry_id: &str,
        prompt_id: &str,
        selected_ids: Vec<String>,
        value: Option<f64>,
        note: Option<String>,
    ) -> Result<RoomMessage, String> {
        let res = self
            .command(
                "thread.answerPrompt",
                json!({
                    "entryId": entry_id,
                    "promptId": prompt_id,
                    "selectedIds": selected_ids,
                    "value": value,
                    "note": note,
                    "appendReply": true,
                }),
            )
            .await?;
        serde_json::from_value(res.get("message").cloned().unwrap_or(Value::Null))
            .map_err(|e| format!("Invalid RoomMessage reply: {e}"))
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn doodle_upsert(
        &self,
        stroke_id: Option<&str>,
        kind: DoodleStrokeKind,
        points: Vec<[f64; 2]>,
        color: Option<&str>,
        width: Option<f64>,
        label: Option<&str>,
        document: Option<&str>,
    ) -> Result<DoodleStroke, String> {
        let res = self
            .command(
                "doodle.upsertStroke",
                json!({
                    "strokeId": stroke_id,
                    "kind": kind,
                    "points": points,
                    "color": color,
                    "width": width,
                    "label": label,
                    "document": document,
                }),
            )
            .await?;
        serde_json::from_value(res.get("stroke").cloned().unwrap_or(Value::Null))
            .map_err(|e| format!("Invalid DoodleStroke reply: {e}"))
    }

    pub async fn doodle_erase(&self, stroke_id: &str) -> Result<bool, String> {
        let res = self
            .command("doodle.eraseStroke", json!({ "strokeId": stroke_id }))
            .await?;
        Ok(res.get("erased").and_then(Value::as_bool).unwrap_or(false))
    }

    pub async fn set_following(&self, target_session_id: Option<&str>) -> Result<Value, String> {
        self.command(
            "presence.follow",
            json!({ "targetSessionId": target_session_id }),
        )
        .await
    }

    pub async fn doodle_clear(&self, document: Option<&str>) -> Result<usize, String> {
        let res = self
            .command("doodle.clear", json!({ "document": document }))
            .await?;
        Ok(res.get("cleared").and_then(Value::as_u64).unwrap_or(0) as usize)
    }

    pub async fn doodle_commit_to_thread(
        &self,
        thread_id: &str,
        title: Option<&str>,
        text: Option<&str>,
        document: Option<&str>,
        blob: Option<BlobRef>,
        clear_board: bool,
    ) -> Result<RoomMessage, String> {
        let res = self
            .command(
                "doodle.commitToThread",
                json!({
                    "threadId": thread_id,
                    "title": title,
                    "text": text,
                    "document": document,
                    "blob": blob,
                    "clearBoard": clear_board,
                }),
            )
            .await?;
        serde_json::from_value(res.get("message").cloned().unwrap_or(Value::Null))
            .map_err(|e| format!("Invalid RoomMessage reply: {e}"))
    }

    /// Discover all built-in AND custom engine (`engines/*/schema.json`) pipelines plus host capabilities.
    pub async fn describe_pipelines(&self) -> Result<Value, String> {
        self.command("pipeline.describe", json!({})).await
    }

    /// Broadcast a live `synthesis_progress` stage update for any built-in or custom engine pipeline.
    pub async fn report_pipeline_progress(
        &self,
        progress: &crate::synthesis::SynthesisProgress,
    ) -> Result<Value, String> {
        let payload = serde_json::to_value(progress).map_err(|e| e.to_string())?;
        self.command("pipeline.progress", payload).await
    }

    /// Run a built-in engine pipeline or obtain an `agent_driven` handoff for a custom engine.
    pub async fn run_pipeline(
        &self,
        style_id: Option<&str>,
        target_id: Option<&str>,
        art_direction: Option<&str>,
        blob_shas: &[String],
    ) -> Result<Value, String> {
        self.command(
            "pipeline.run",
            json!({
                "styleId": style_id,
                "targetId": target_id,
                "artDirection": art_direction,
                "blobShas": blob_shas,
            }),
        )
        .await
    }

    /// Promote a workspace-scoped `BlobStore` blob into immutable `sources/*` so any engine pipeline can consume it.
    pub async fn promote_blob_to_source(
        &self,
        sha256: &str,
        filename: Option<&str>,
    ) -> Result<Value, String> {
        self.command(
            "sources.promoteBlob",
            json!({ "sha256": sha256, "filename": filename }),
        )
        .await
    }

    /// Stage or iteratively update a non-destructive multi-file draft (`.pc` + `codeWrites` + `assetWrites`),
    /// supporting `private: true` off-screen self-critique polish loops before atomic publish.
    pub async fn upsert_draft(
        &self,
        proposal: &crate::observe::VariationProposal,
    ) -> Result<Value, String> {
        let val = serde_json::to_value(proposal).map_err(|e| e.to_string())?;
        self.command("staging.upsertDraft", json!({ "variation": val })).await
    }

    /// Off-screen dry-run validating a staged draft's `.pc` + custom engine schemas, blobs, and stale conflicts.
    pub async fn verify_draft(&self, variation_id: &str) -> Result<Value, String> {
        self.command("staging.verifyDraft", json!({ "variationId": variation_id }))
            .await
    }

    /// List visible staged variations (public proposals + caller's own private drafts).
    pub async fn list_staging(&self, include_private: bool) -> Result<Value, String> {
        self.command("staging.list", json!({ "includePrivate": include_private }))
            .await
    }

    /// Atomically publish a staged variation/draft (`.pc` + `codeWrites` + `assetWrites`) through
    /// `SessionReconciler` (returning `Committed | Rejected`), with optional thread Revision card & Undo group.
    pub async fn apply_draft_with_options(
        &self,
        variation_id: &str,
        thread_id: Option<&str>,
        tx_group_id: Option<&str>,
        force: bool,
    ) -> Result<Value, String> {
        self.command(
            "staging.apply",
            json!({
                "variationId": variation_id,
                "threadId": thread_id,
                "txGroupId": tx_group_id,
                "force": force,
            }),
        )
        .await
    }

    /// Atomically publish a staged variation/draft onto the live canvas.
    pub async fn apply_draft(&self, variation_id: &str) -> Result<Value, String> {
        self.apply_draft_with_options(variation_id, None, None, false)
            .await
    }

    /// Revert an atomic `txGroupId` (including `.pc`, `code/`, and binary `assetWrites` together).
    pub async fn revert_group(&self, tx_group_id: &str) -> Result<Value, String> {
        self.command("history.revertGroup", json!({ "txGroupId": tx_group_id }))
            .await
    }

    /// Engine-agnostic Vision ML primitive (CoreML / Qwen cutout or decompose) on a workspace BlobRef.
    pub async fn media_vision(&self, op: &str, blob_sha256: &str) -> Result<Value, String> {
        self.command("media.vision", json!({ "op": op, "blobSha256": blob_sha256 }))
            .await
    }

    /// Engine-agnostic raster image generation conditioned on optional workspace BlobRefs -> BlobRef.
    pub async fn media_generate(
        &self,
        prompt: &str,
        reference_blob_shas: &[String],
        name: Option<&str>,
    ) -> Result<Value, String> {
        self.command(
            "media.generate",
            json!({
                "prompt": prompt,
                "referenceBlobShas": reference_blob_shas,
                "name": name,
            }),
        )
        .await
    }

    /// Upload a safe content-addressed attachment blob scoped to this workspace.
    pub async fn upload_blob(
        &self,
        bytes: Vec<u8>,
        name: &str,
        media_type: &str,
    ) -> Result<BlobRef, String> {
        let base = self.config.base_http_url.trim_end_matches('/');
        let url = format!(
            "{base}/api/dotwork/workspaces/{}/blobs?name={name}&mediaType={media_type}",
            self.config.workspace_id
        );
        let mut req = self.http.post(&url).header("Content-Type", media_type).body(bytes);
        if let Some(ref tok) = self.config.bearer_token {
            req = req.header("Authorization", format!("Bearer {tok}"));
        }
        let resp = req
            .send()
            .await
            .map_err(|e| format!("Blob upload failed: {e}"))?;
        let status = resp.status();
        let val: Value = resp
            .json()
            .await
            .map_err(|e| format!("Invalid blob upload response: {e}"))?;
        if !status.is_success() || !val.get("ok").and_then(Value::as_bool).unwrap_or(false) {
            return Err(val
                .get("error")
                .and_then(Value::as_str)
                .unwrap_or("Blob upload rejected")
                .to_string());
        }
        serde_json::from_value(val.get("blob").cloned().unwrap_or(Value::Null))
            .map_err(|e| format!("Invalid BlobRef: {e}"))
    }

    /// Download a workspace-scoped attachment blob by SHA-256.
    pub async fn download_blob(&self, sha256: &str) -> Result<Vec<u8>, String> {
        let base = self.config.base_http_url.trim_end_matches('/');
        let url = format!(
            "{base}/api/dotwork/workspaces/{}/blobs/{sha256}",
            self.config.workspace_id
        );
        let mut req = self.http.get(&url);
        if let Some(ref tok) = self.config.bearer_token {
            req = req.header("Authorization", format!("Bearer {tok}"));
        }
        let resp = req
            .send()
            .await
            .map_err(|e| format!("Blob download failed: {e}"))?;
        if !resp.status().is_success() {
            return Err(format!("Blob download returned HTTP {}", resp.status()));
        }
        resp.bytes()
            .await
            .map(|b| b.to_vec())
            .map_err(|e| format!("Failed to read blob bytes: {e}"))
    }

    /// Send a clean `bye` frame so the server immediately evicts the session cleanly.
    pub fn close(&self) {
        let _ = self.outbound_tx.send(json!({ "type": "bye" }).to_string());
    }
}
