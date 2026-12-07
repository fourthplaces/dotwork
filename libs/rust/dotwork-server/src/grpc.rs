//! gRPC (`tonic`) transport over [`SessionStore`] for mobile, desktop, and remote multi-tenant host apps.

use std::future::Future;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::pin::Pin;
use std::sync::Arc;

use futures_util::Stream;
use serde_json::Value;
use tokio_stream::wrappers::BroadcastStream;
use tokio_stream::StreamExt;
use tonic::metadata::MetadataMap;
use tonic::{Request, Response, Status};

use crate::ingest::AttachmentInput;
use crate::sessions::{OpenSessionInput, SessionStore};
use crate::vision::VisionOp;

pub mod pb {
    tonic::include_proto!("dotwork.session.v1");
}

use pb::dotwork_session_service_server::{DotworkSessionService, DotworkSessionServiceServer};
use pb::*;

/// Default maximum inbound/outbound gRPC message size (32 MiB) for high-resolution mobile sketches
/// and `.dotproj` bundles.
pub const DEFAULT_GRPC_MAX_MESSAGE_BYTES: usize = 32 * 1024 * 1024;

/// Configuration for [`GrpcSessionServer`].
#[derive(Debug, Clone)]
pub struct GrpcServerConfig {
    /// Optional shared bearer token required in `authorization: Bearer <token>` metadata on every RPC.
    pub bearer_token: Option<String>,
    /// When `true`, refuses host-local `source_path` filesystem reads in `OpenSession` and `AttachSources`,
    /// accepting only uploaded binary payloads (safe for hosted/remote servers serving mobile clients).
    pub remote_mode: bool,
    /// Maximum gRPC message size in bytes (both decoding and encoding).
    pub max_message_bytes: usize,
}

impl Default for GrpcServerConfig {
    fn default() -> Self {
        Self {
            bearer_token: None,
            remote_mode: false,
            max_message_bytes: DEFAULT_GRPC_MAX_MESSAGE_BYTES,
        }
    }
}

impl GrpcServerConfig {
    /// Convenience constructor for remote/hosted deployments (disables host-local disk reads and
    /// enforces bearer-token authentication when `bearer_token` is provided).
    pub fn remote(bearer_token: Option<String>) -> Self {
        Self {
            bearer_token: bearer_token.filter(|t| !t.trim().is_empty()),
            remote_mode: true,
            max_message_bytes: DEFAULT_GRPC_MAX_MESSAGE_BYTES,
        }
    }
}

#[derive(Clone)]
pub struct GrpcSessionServer {
    store: Arc<SessionStore>,
    config: Arc<GrpcServerConfig>,
}

impl GrpcSessionServer {
    pub fn new(store: Arc<SessionStore>) -> Self {
        Self::with_config(store, GrpcServerConfig::default())
    }

    pub fn with_config(store: Arc<SessionStore>, config: GrpcServerConfig) -> Self {
        Self {
            store,
            config: Arc::new(config),
        }
    }

    pub fn config(&self) -> &GrpcServerConfig {
        &self.config
    }

    pub fn into_service(self) -> DotworkSessionServiceServer<Self> {
        let limit = self.config.max_message_bytes.max(1024 * 1024);
        DotworkSessionServiceServer::new(self)
            .max_decoding_message_size(limit)
            .max_encoding_message_size(limit)
    }

    /// Serve `DotworkSessionService` over TCP until `shutdown` resolves.
    pub async fn serve(
        self,
        addr: SocketAddr,
        shutdown: impl Future<Output = ()> + Send + 'static,
    ) -> Result<(), tonic::transport::Error> {
        tonic::transport::Server::builder()
            .add_service(self.into_service())
            .serve_with_shutdown(addr, shutdown)
            .await
    }

    #[allow(clippy::result_large_err)]
    fn authorize(&self, metadata: &MetadataMap) -> Result<(), Status> {
        let Some(expected) = self.config.bearer_token.as_deref() else {
            return Ok(());
        };
        let raw = metadata
            .get("authorization")
            .and_then(|v| v.to_str().ok())
            .unwrap_or("");
        let provided = raw
            .strip_prefix("Bearer ")
            .or_else(|| raw.strip_prefix("bearer "))
            .unwrap_or("");
        if constant_time_eq(expected.as_bytes(), provided.as_bytes()) {
            Ok(())
        } else {
            Err(Status::unauthenticated(
                "Missing or invalid bearer token in authorization metadata.",
            ))
        }
    }
}

fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (&x, &y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

fn infer_asset_media_type(key: &str) -> &'static str {
    let lower = key.to_ascii_lowercase();
    if lower.ends_with(".json") {
        "application/json"
    } else if lower.ends_with(".png") {
        "image/png"
    } else if lower.ends_with(".jpg") || lower.ends_with(".jpeg") {
        "image/jpeg"
    } else if lower.ends_with(".webp") {
        "image/webp"
    } else if lower.ends_with(".svg") {
        "image/svg+xml"
    } else if lower.ends_with(".pc") || lower.ends_with(".txt") || lower.ends_with(".md") {
        "text/plain; charset=utf-8"
    } else if lower.ends_with(".dotproj") || lower.ends_with(".zip") {
        "application/zip"
    } else {
        "application/octet-stream"
    }
}

#[tonic::async_trait]
impl DotworkSessionService for GrpcSessionServer {
    type SubscribeEventsStream =
        Pin<Box<dyn Stream<Item = Result<SessionEventMessage, Status>> + Send + 'static>>;
    type StreamPcStream =
        Pin<Box<dyn Stream<Item = Result<StreamPcAck, Status>> + Send + 'static>>;

    async fn open_session(
        &self,
        request: Request<OpenSessionRequest>,
    ) -> Result<Response<SessionReply>, Status> {
        self.authorize(request.metadata())?;
        let req = request.into_inner();
        if self.config.remote_mode && !req.source_path.trim().is_empty() {
            return Err(Status::permission_denied(
                "Host-local source_path is disabled in remote_mode; upload bytes instead.",
            ));
        }
        let input = OpenSessionInput {
            title: (!req.title.is_empty()).then_some(req.title),
            dotwork_bytes: (!req.dotwork_bytes.is_empty()).then_some(req.dotwork_bytes),
            filename: (!req.filename.is_empty()).then_some(req.filename),
            dotproj_bytes: (!req.dotproj_bytes.is_empty()).then_some(req.dotproj_bytes),
            source_path: (!req.source_path.is_empty()).then(|| req.source_path.into()),
            ..Default::default()
        };
        let store = self.store.clone();
        let res = tokio::task::spawn_blocking(move || store.open_session(input))
            .await
            .map_err(|e| Status::internal(e.to_string()))?;
        match res {
            Ok((session_id, rev, snap)) => Ok(Response::new(SessionReply {
                ok: true,
                error: String::new(),
                session_id,
                rev,
                snapshot_json: snap.to_string(),
            })),
            Err(error) => Ok(Response::new(SessionReply {
                ok: false,
                error,
                session_id: String::new(),
                rev: 0,
                snapshot_json: String::new(),
            })),
        }
    }

    async fn close_session(
        &self,
        request: Request<SessionIdRequest>,
    ) -> Result<Response<StatusReply>, Status> {
        self.authorize(request.metadata())?;
        let id = request.into_inner().session_id;
        match self.store.close_session(&id) {
            Ok(()) => Ok(Response::new(StatusReply {
                ok: true,
                error: String::new(),
            })),
            Err(error) => Ok(Response::new(StatusReply { ok: false, error })),
        }
    }

    async fn list_sessions(
        &self,
        request: Request<Empty>,
    ) -> Result<Response<SessionListReply>, Status> {
        self.authorize(request.metadata())?;
        let sessions = self
            .store
            .list_sessions()
            .into_iter()
            .map(|s| SessionSummary {
                session_id: s.session_id,
                title: s.title,
                rev: s.rev,
                active_design_id: s.active_design_id,
                design_count: s.design_count as u32,
                source_path: s.source_path.unwrap_or_default(),
            })
            .collect();
        Ok(Response::new(SessionListReply { sessions }))
    }

    async fn get_snapshot(
        &self,
        request: Request<SessionIdRequest>,
    ) -> Result<Response<SessionReply>, Status> {
        self.authorize(request.metadata())?;
        let id = request.into_inner().session_id;
        match self.store.snapshot(&id) {
            Ok((rev, snap)) => Ok(Response::new(SessionReply {
                ok: true,
                error: String::new(),
                session_id: id,
                rev,
                snapshot_json: snap.to_string(),
            })),
            Err(error) => Ok(Response::new(SessionReply {
                ok: false,
                error,
                session_id: id,
                rev: 0,
                snapshot_json: String::new(),
            })),
        }
    }

    async fn dispatch_command(
        &self,
        request: Request<CommandRequest>,
    ) -> Result<Response<SessionReply>, Status> {
        self.authorize(request.metadata())?;
        let req = request.into_inner();
        let params: Value = if req.params_json.trim().is_empty() {
            Value::Object(Default::default())
        } else {
            serde_json::from_str(&req.params_json)
                .map_err(|e| Status::invalid_argument(format!("Invalid params_json: {e}")))?
        };
        let origin = if req.origin.is_empty() {
            "designer"
        } else {
            req.origin.as_str()
        };
        let expected = (req.expected_rev > 0).then_some(req.expected_rev);
        match self
            .store
            .dispatch_command(&req.session_id, &req.command, &params, origin, expected)
        {
            Ok((rev, snap)) => Ok(Response::new(SessionReply {
                ok: true,
                error: String::new(),
                session_id: req.session_id,
                rev,
                snapshot_json: snap.to_string(),
            })),
            Err(error) => Ok(Response::new(SessionReply {
                ok: false,
                error,
                session_id: req.session_id,
                rev: 0,
                snapshot_json: String::new(),
            })),
        }
    }

    async fn attach_sources(
        &self,
        request: Request<AttachSourcesRequest>,
    ) -> Result<Response<AttachSourcesReply>, Status> {
        self.authorize(request.metadata())?;
        let req = request.into_inner();
        let mut inputs = Vec::with_capacity(req.attachments.len());
        for att in req.attachments {
            let has_path = !att.source_path.trim().is_empty();
            if self.config.remote_mode && has_path {
                return Err(Status::permission_denied(
                    "Host-local source_path is disabled in remote_mode; upload bytes instead.",
                ));
            }
            inputs.push(AttachmentInput {
                filename: if att.filename.trim().is_empty() {
                    "sketch.png".to_string()
                } else {
                    att.filename
                },
                media_type: (!att.media_type.trim().is_empty()).then_some(att.media_type),
                bytes: (!att.data.is_empty()).then_some(att.data),
                disk_path: has_path.then(|| PathBuf::from(att.source_path)),
                role: None,
                note: (!att.note.trim().is_empty()).then_some(att.note),
            });
        }
        let store = self.store.clone();
        let session_id = req.session_id;
        let replace = req.replace;
        let author = if req.author.trim().is_empty() {
            "mobile".to_string()
        } else {
            req.author
        };
        let res = tokio::task::spawn_blocking(move || {
            store.ingest_attachments_with_replace(&session_id, inputs, &author, replace)
        })
        .await
        .map_err(|e| Status::internal(e.to_string()))?;

        match res {
            Ok((added, suggestions, snap)) => Ok(Response::new(AttachSourcesReply {
                ok: true,
                error: String::new(),
                sources_json: serde_json::to_string(&added).unwrap_or_default(),
                style_suggestions_json: serde_json::to_string(&suggestions).unwrap_or_default(),
                snapshot_json: snap.to_string(),
            })),
            Err(error) => Ok(Response::new(AttachSourcesReply {
                ok: false,
                error,
                sources_json: String::new(),
                style_suggestions_json: String::new(),
                snapshot_json: String::new(),
            })),
        }
    }

    async fn synthesize_style(
        &self,
        request: Request<SynthesizeStyleRequest>,
    ) -> Result<Response<SynthesizeStyleReply>, Status> {
        self.authorize(request.metadata())?;
        let req = request.into_inner();
        let style_id = if req.style_id.trim().is_empty() {
            "brushwork-painting".to_string()
        } else {
            req.style_id
        };
        let author = if req.author.trim().is_empty() {
            "mobile".to_string()
        } else {
            req.author
        };
        let art_direction = (!req.art_direction.trim().is_empty()).then_some(req.art_direction);
        match self
            .store
            .synthesize_style_with_options(&req.session_id, &style_id, &author, art_direction)
            .await
        {
            Ok((synth, snap)) => Ok(Response::new(SynthesizeStyleReply {
                ok: true,
                error: String::new(),
                style_id: synth.style_id,
                engine: synth.engine,
                render_module_id: synth.render_module_id.unwrap_or_default(),
                summary: synth.summary,
                quick_replies: synth
                    .quick_replies
                    .into_iter()
                    .map(|q| QuickReply {
                        label: q.label,
                        prompt: q.prompt,
                    })
                    .collect(),
                preview_png: synth.preview_png.unwrap_or_default(),
                snapshot_json: snap.to_string(),
            })),
            Err(error) => Ok(Response::new(SynthesizeStyleReply {
                ok: false,
                error,
                style_id: String::new(),
                engine: String::new(),
                render_module_id: String::new(),
                summary: String::new(),
                quick_replies: Vec::new(),
                preview_png: Vec::new(),
                snapshot_json: String::new(),
            })),
        }
    }

    async fn import_dotwork(
        &self,
        request: Request<ImportDotworkRequest>,
    ) -> Result<Response<SessionReply>, Status> {
        self.authorize(request.metadata())?;
        let req = request.into_inner();
        let store = self.store.clone();
        let session_id = req.session_id.clone();
        let res = tokio::task::spawn_blocking(move || {
            let fname = (!req.filename.is_empty()).then_some(req.filename.as_str());
            store.import_dotwork(&req.session_id, &req.dotwork_bytes, fname, req.activate)
        })
        .await
        .map_err(|e| Status::internal(e.to_string()))?;

        match res {
            Ok((rev, snap)) => Ok(Response::new(SessionReply {
                ok: true,
                error: String::new(),
                session_id,
                rev,
                snapshot_json: snap.to_string(),
            })),
            Err(error) => Ok(Response::new(SessionReply {
                ok: false,
                error,
                session_id,
                rev: 0,
                snapshot_json: String::new(),
            })),
        }
    }

    async fn export_dotwork(
        &self,
        request: Request<ExportDotworkRequest>,
    ) -> Result<Response<ExportDotworkReply>, Status> {
        self.authorize(request.metadata())?;
        let req = request.into_inner();
        let store = self.store.clone();
        let res = tokio::task::spawn_blocking(move || {
            let did = (!req.design_id.is_empty()).then_some(req.design_id.as_str());
            let targets = (!req.targets.is_empty()).then_some(req.targets);
            store.export_dotwork(&req.session_id, did, targets)
        })
        .await
        .map_err(|e| Status::internal(e.to_string()))?;

        match res {
            Ok(exported) => Ok(Response::new(ExportDotworkReply {
                ok: true,
                error: String::new(),
                filename: exported.filename,
                skin_hash: exported.skin_hash,
                dotwork_bytes: exported.bytes,
            })),
            Err(error) => Ok(Response::new(ExportDotworkReply {
                ok: false,
                error,
                filename: String::new(),
                skin_hash: String::new(),
                dotwork_bytes: Vec::new(),
            })),
        }
    }

    async fn export_dotproj(
        &self,
        request: Request<SessionIdRequest>,
    ) -> Result<Response<ExportDotprojReply>, Status> {
        self.authorize(request.metadata())?;
        let session_id = request.into_inner().session_id;
        let store = self.store.clone();
        let res = tokio::task::spawn_blocking(move || {
            let bytes = store.export_dotproj(&session_id, None)?;
            let filename = store
                .snapshot(&session_id)
                .ok()
                .and_then(|(_, snap)| snap["title"].as_str().map(str::to_string))
                .map(|t| {
                    let slug: String = t
                        .to_ascii_lowercase()
                        .chars()
                        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
                        .collect();
                    let trimmed = slug.trim_matches('-');
                    if trimmed.is_empty() {
                        "project.dotproj".to_string()
                    } else {
                        format!("{trimmed}.dotproj")
                    }
                })
                .unwrap_or_else(|| "project.dotproj".to_string());
            Ok::<_, String>((filename, bytes))
        })
        .await
        .map_err(|e| Status::internal(e.to_string()))?;

        match res {
            Ok((filename, dotproj_bytes)) => Ok(Response::new(ExportDotprojReply {
                ok: true,
                error: String::new(),
                filename,
                dotproj_bytes,
            })),
            Err(error) => Ok(Response::new(ExportDotprojReply {
                ok: false,
                error,
                filename: String::new(),
                dotproj_bytes: Vec::new(),
            })),
        }
    }

    async fn get_asset(
        &self,
        request: Request<GetAssetRequest>,
    ) -> Result<Response<GetAssetReply>, Status> {
        self.authorize(request.metadata())?;
        let req = request.into_inner();
        let key = req.key.trim().trim_start_matches('/').to_string();
        if key.is_empty() || key.contains("..") {
            return Err(Status::invalid_argument("Invalid asset key."));
        }
        let media_type = infer_asset_media_type(&key).to_string();
        let bytes_res = if let Some(rel) = key.strip_prefix("sources/") {
            self.store.get_source_file(&req.session_id, rel)
        } else {
            self.store.get_asset(&req.session_id, &key)
        };
        match bytes_res {
            Ok(Some(data)) => Ok(Response::new(GetAssetReply {
                ok: true,
                error: String::new(),
                media_type,
                data,
            })),
            Ok(None) => Ok(Response::new(GetAssetReply {
                ok: false,
                error: format!("Asset \"{key}\" not found."),
                media_type: String::new(),
                data: Vec::new(),
            })),
            Err(error) => Ok(Response::new(GetAssetReply {
                ok: false,
                error,
                media_type: String::new(),
                data: Vec::new(),
            })),
        }
    }

    async fn designer_turn(
        &self,
        request: Request<DesignerTurnRequest>,
    ) -> Result<Response<DesignerTurnReply>, Status> {
        self.authorize(request.metadata())?;
        let req = request.into_inner();
        let mode = (!req.mode.trim().is_empty()).then_some(req.mode.as_str());
        let style_id = (!req.style_id.trim().is_empty()).then_some(req.style_id.as_str());
        match self
            .store
            .designer_turn_with_options(
                &req.session_id,
                req.prompt,
                req.frames_base64,
                mode,
                style_id,
            )
            .await
        {
            Ok((out, snap)) => Ok(Response::new(DesignerTurnReply {
                ok: true,
                error: String::new(),
                provider: out.provider,
                model: out.model,
                reply: out.reply,
                applied_patch_json: serde_json::to_string(&out.patch).unwrap_or_default(),
                snapshot_json: snap.to_string(),
                quick_replies: out
                    .quick_replies
                    .into_iter()
                    .map(|q| QuickReply {
                        label: q.label,
                        prompt: q.prompt,
                    })
                    .collect(),
                resynthesized: out.resynthesized,
            })),
            Err(error) => Ok(Response::new(DesignerTurnReply {
                ok: false,
                error,
                provider: String::new(),
                model: String::new(),
                reply: String::new(),
                applied_patch_json: String::new(),
                snapshot_json: String::new(),
                quick_replies: Vec::new(),
                resynthesized: false,
            })),
        }
    }

    async fn run_vision(
        &self,
        request: Request<VisionRequest>,
    ) -> Result<Response<VisionReply>, Status> {
        self.authorize(request.metadata())?;
        let req = request.into_inner();
        let op = VisionOp::parse(&req.op);
        let slot = (!req.slot_id.is_empty()).then_some(req.slot_id.as_str());
        match self
            .store
            .run_vision(&req.session_id, op, &req.image_bytes, slot)
            .await
        {
            Ok(res) => Ok(Response::new(VisionReply {
                ok: true,
                error: String::new(),
                provider: res.provider,
                mask_png: res.mask_png.unwrap_or_default(),
                cutout_png: res.cutout_png.unwrap_or_default(),
                layers: res
                    .layers
                    .into_iter()
                    .map(|l| VisionLayer {
                        id: l.id,
                        label: l.label,
                        mime_type: l.mime_type,
                        bytes: l.bytes,
                    })
                    .collect(),
            })),
            Err(error) => Ok(Response::new(VisionReply {
                ok: false,
                error,
                provider: String::new(),
                mask_png: Vec::new(),
                cutout_png: Vec::new(),
                layers: Vec::new(),
            })),
        }
    }

    async fn get_capabilities(
        &self,
        request: Request<Empty>,
    ) -> Result<Response<CapabilitiesReply>, Status> {
        self.authorize(request.metadata())?;
        let caps = self.store.capabilities();
        Ok(Response::new(CapabilitiesReply {
            capabilities_json: serde_json::to_string(&caps).unwrap_or_default(),
        }))
    }

    async fn subscribe_events(
        &self,
        request: Request<SessionIdRequest>,
    ) -> Result<Response<Self::SubscribeEventsStream>, Status> {
        self.authorize(request.metadata())?;
        let filter_id = request.into_inner().session_id;
        let rx = self.store.subscribe();
        let stream = BroadcastStream::new(rx).filter_map(move |item| {
            let filter_id = filter_id.clone();
            match item {
                Ok(ev) if filter_id.is_empty() || ev.session_id == filter_id => {
                    Some(Ok(SessionEventMessage {
                        seq: ev.seq,
                        session_id: ev.session_id,
                        event_type: ev.event_type,
                        rev: ev.rev,
                        payload_json: ev.payload.to_string(),
                    }))
                }
                _ => None,
            }
        });
        Ok(Response::new(Box::pin(stream)))
    }

    async fn refactor_pc(
        &self,
        request: Request<RefactorPcRequest>,
    ) -> Result<Response<RefactorPcReply>, Status> {
        self.authorize(request.metadata())?;
        let req = request.into_inner();
        let op: paperclip::GraphMutationOp = serde_json::from_str(&req.op_json)
            .map_err(|e| Status::invalid_argument(format!("Invalid op_json: {e}")))?;
        let origin = if req.origin.trim().is_empty() {
            "designer"
        } else {
            req.origin.as_str()
        };
        let actor = crate::reconciler::Actor::from_origin(origin);
        let expected_rev = (req.expected_rev > 0).then_some(req.expected_rev);
        let policy = if req.policy.trim().is_empty() {
            crate::reconciler::ConflictPolicy::LastWriteWins
        } else {
            serde_json::from_value::<crate::reconciler::ConflictPolicy>(Value::String(
                req.policy.clone(),
            ))
            .unwrap_or(crate::reconciler::ConflictPolicy::LastWriteWins)
        };
        let store = self.store.clone();
        let session_id = req.session_id.clone();
        let dry_run = req.dry_run;
        let include_snapshot = req.include_snapshot;
        let res = tokio::task::spawn_blocking(move || {
            store.apply_pc_graph_op_with_options(
                &session_id,
                op,
                actor,
                expected_rev,
                policy,
                dry_run,
                include_snapshot,
            )
        })
        .await
        .map_err(|e| Status::internal(e.to_string()))?;

        match res {
            Ok(val) => {
                let str_vec = |k: &str| -> Vec<String> {
                    val.get(k)
                        .and_then(Value::as_array)
                        .map(|arr| {
                            arr.iter()
                                .filter_map(Value::as_str)
                                .map(str::to_string)
                                .collect()
                        })
                        .unwrap_or_default()
                };
                Ok(Response::new(RefactorPcReply {
                    ok: true,
                    error: String::new(),
                    session_id: req.session_id,
                    rev: val.get("rev").and_then(Value::as_u64).unwrap_or(0),
                    dry_run: val.get("dryRun").and_then(Value::as_bool).unwrap_or(dry_run),
                    changed_files: str_vec("changedFiles"),
                    added_files: str_vec("addedFiles"),
                    removed_files: str_vec("removedFiles"),
                    impact_json: val
                        .get("impact")
                        .map(Value::to_string)
                        .unwrap_or_default(),
                    external_api_impacts_json: val
                        .get("externalApiImpacts")
                        .map(Value::to_string)
                        .unwrap_or_default(),
                    anchor_rewrites_json: val
                        .get("anchorRewrites")
                        .map(Value::to_string)
                        .unwrap_or_default(),
                    snapshot_json: val
                        .get("snapshot")
                        .map(Value::to_string)
                        .unwrap_or_default(),
                }))
            }
            Err(error) => Ok(Response::new(RefactorPcReply {
                ok: false,
                error,
                session_id: req.session_id,
                rev: 0,
                dry_run,
                changed_files: Vec::new(),
                added_files: Vec::new(),
                removed_files: Vec::new(),
                impact_json: String::new(),
                external_api_impacts_json: String::new(),
                anchor_rewrites_json: String::new(),
                snapshot_json: String::new(),
            })),
        }
    }

    async fn stream_pc(
        &self,
        request: Request<tonic::Streaming<StreamPcChunkRequest>>,
    ) -> Result<Response<Self::StreamPcStream>, Status> {
        self.authorize(request.metadata())?;
        let mut inbound = request.into_inner();
        let store = self.store.clone();
        let (tx, rx) = tokio::sync::mpsc::channel::<Result<StreamPcAck, Status>>(64);

        tokio::spawn(async move {
            // Track open ephemeral streams so unexpected disconnects cleanly abort uncommitted buffers.
            let mut active: std::collections::HashMap<(String, String, String), crate::reconciler::Actor> =
                std::collections::HashMap::new();

            while let Some(item) = inbound.next().await {
                let req = match item {
                    Ok(r) => r,
                    Err(status) => {
                        let _ = tx.send(Err(status)).await;
                        break;
                    }
                };
                let origin = if req.origin.trim().is_empty() {
                    "stream"
                } else {
                    req.origin.as_str()
                };
                let actor = crate::reconciler::Actor::from_origin(origin);
                let mode = if req.mode.trim().is_empty() {
                    "replace".to_string()
                } else {
                    req.mode.clone()
                };
                let sid_opt = (!req.stream_id.trim().is_empty()).then(|| req.stream_id.clone());
                let base_rev = (req.base_rev > 0).then_some(req.base_rev);
                let store_clone = store.clone();
                let session_id = req.session_id.clone();
                let path = req.path.clone();
                let mode_clone = mode.clone();
                let chunk = req.chunk.clone();
                let actor_clone = actor.clone();
                let sid_opt_clone = sid_opt.clone();
                let include_snapshot = req.include_snapshot;

                let res = tokio::task::spawn_blocking(move || {
                    store_clone.stream_pc_chunk_with_options(
                        &session_id,
                        &path,
                        &mode_clone,
                        &chunk,
                        actor_clone,
                        sid_opt_clone.as_deref(),
                        base_rev,
                        include_snapshot,
                    )
                })
                .await;

                let ack = match res {
                    Ok(Ok(val)) => {
                        let resolved_stream_id = val
                            .get("streamId")
                            .and_then(Value::as_str)
                            .map(str::to_string)
                            .unwrap_or_else(|| {
                                sid_opt
                                    .clone()
                                    .unwrap_or_else(|| format!("{}:{}", actor.id, req.path))
                            });
                        let key = (
                            req.session_id.clone(),
                            req.path.clone(),
                            resolved_stream_id.clone(),
                        );
                        if mode == "commit" || mode == "abort" {
                            active.remove(&key);
                        } else {
                            active.insert(key, actor);
                        }
                        StreamPcAck {
                            ok: true,
                            error: String::new(),
                            session_id: req.session_id,
                            stream_id: resolved_stream_id,
                            path: val
                                .get("path")
                                .and_then(Value::as_str)
                                .unwrap_or(&req.path)
                                .to_string(),
                            mode,
                            rev: val.get("rev").and_then(Value::as_u64).unwrap_or(0),
                            applied: val.get("applied").and_then(Value::as_bool).unwrap_or(false),
                            hot_reloaded: val
                                .get("hotReloaded")
                                .and_then(Value::as_bool)
                                .unwrap_or(false),
                            patch_count: val
                                .get("patchCount")
                                .and_then(Value::as_u64)
                                .unwrap_or(0) as u32,
                            diagnostics_json: val
                                .get("diagnostics")
                                .map(Value::to_string)
                                .unwrap_or_default(),
                            refactor_suggestions_json: val
                                .get("refactorSuggestions")
                                .map(Value::to_string)
                                .unwrap_or_default(),
                            snapshot_json: val
                                .get("snapshot")
                                .map(Value::to_string)
                                .unwrap_or_default(),
                        }
                    }
                    Ok(Err(error)) => StreamPcAck {
                        ok: false,
                        error,
                        session_id: req.session_id,
                        stream_id: req.stream_id,
                        path: req.path,
                        mode,
                        rev: 0,
                        applied: false,
                        hot_reloaded: false,
                        patch_count: 0,
                        diagnostics_json: String::new(),
                        refactor_suggestions_json: String::new(),
                        snapshot_json: String::new(),
                    },
                    Err(join_err) => StreamPcAck {
                        ok: false,
                        error: join_err.to_string(),
                        session_id: req.session_id,
                        stream_id: req.stream_id,
                        path: req.path,
                        mode,
                        rev: 0,
                        applied: false,
                        hot_reloaded: false,
                        patch_count: 0,
                        diagnostics_json: String::new(),
                        refactor_suggestions_json: String::new(),
                        snapshot_json: String::new(),
                    },
                };

                if tx.send(Ok(ack)).await.is_err() {
                    break;
                }
            }

            // Cleanly abort any uncommitted ephemeral stream buffers if the gRPC client disconnected early.
            for ((session_id, path, stream_id), actor) in active {
                let _ = store.stream_pc_chunk_with_options(
                    &session_id,
                    &path,
                    "abort",
                    "",
                    actor,
                    Some(&stream_id),
                    None,
                    false,
                );
            }
        });

        let out_stream = tokio_stream::wrappers::ReceiverStream::new(rx);
        Ok(Response::new(Box::pin(out_stream)))
    }
}
