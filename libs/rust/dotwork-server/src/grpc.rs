//! gRPC (`tonic`) transport over [`SessionStore`] for remote / multi-tenant host apps.

use std::pin::Pin;
use std::sync::Arc;

use futures_util::Stream;
use serde_json::Value;
use tokio_stream::wrappers::BroadcastStream;
use tokio_stream::StreamExt;
use tonic::{Request, Response, Status};

use crate::sessions::{OpenSessionInput, SessionStore};
use crate::vision::VisionOp;

pub mod pb {
    tonic::include_proto!("dotwork.session.v1");
}

use pb::dotwork_session_service_server::{DotworkSessionService, DotworkSessionServiceServer};
use pb::*;

#[derive(Clone)]
pub struct GrpcSessionServer {
    store: Arc<SessionStore>,
}

impl GrpcSessionServer {
    pub fn new(store: Arc<SessionStore>) -> Self {
        Self { store }
    }

    pub fn into_service(self) -> DotworkSessionServiceServer<Self> {
        DotworkSessionServiceServer::new(self)
    }
}

#[tonic::async_trait]
impl DotworkSessionService for GrpcSessionServer {
    type SubscribeEventsStream = Pin<Box<dyn Stream<Item = Result<SessionEventMessage, Status>> + Send + 'static>>;

    async fn open_session(&self, request: Request<OpenSessionRequest>) -> Result<Response<SessionReply>, Status> {
        let req = request.into_inner();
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

    async fn close_session(&self, request: Request<SessionIdRequest>) -> Result<Response<StatusReply>, Status> {
        let id = request.into_inner().session_id;
        match self.store.close_session(&id) {
            Ok(()) => Ok(Response::new(StatusReply { ok: true, error: String::new() })),
            Err(error) => Ok(Response::new(StatusReply { ok: false, error })),
        }
    }

    async fn list_sessions(&self, _request: Request<Empty>) -> Result<Response<SessionListReply>, Status> {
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
            })
            .collect();
        Ok(Response::new(SessionListReply { sessions }))
    }

    async fn get_snapshot(&self, request: Request<SessionIdRequest>) -> Result<Response<SessionReply>, Status> {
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

    async fn dispatch_command(&self, request: Request<CommandRequest>) -> Result<Response<SessionReply>, Status> {
        let req = request.into_inner();
        let params: Value = if req.params_json.trim().is_empty() {
            Value::Object(Default::default())
        } else {
            serde_json::from_str(&req.params_json)
                .map_err(|e| Status::invalid_argument(format!("Invalid params_json: {e}")))?
        };
        let origin = if req.origin.is_empty() { "designer" } else { req.origin.as_str() };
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

    async fn import_dotwork(&self, request: Request<ImportDotworkRequest>) -> Result<Response<SessionReply>, Status> {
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

    async fn designer_turn(&self, request: Request<DesignerTurnRequest>) -> Result<Response<DesignerTurnReply>, Status> {
        let req = request.into_inner();
        match self
            .store
            .designer_turn(&req.session_id, req.prompt, req.frames_base64)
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
            })),
            Err(error) => Ok(Response::new(DesignerTurnReply {
                ok: false,
                error,
                provider: String::new(),
                model: String::new(),
                reply: String::new(),
                applied_patch_json: String::new(),
                snapshot_json: String::new(),
            })),
        }
    }

    async fn run_vision(&self, request: Request<VisionRequest>) -> Result<Response<VisionReply>, Status> {
        let req = request.into_inner();
        let op = VisionOp::parse(&req.op);
        let slot = (!req.slot_id.is_empty()).then_some(req.slot_id.as_str());
        match self.store.run_vision(&req.session_id, op, &req.image_bytes, slot).await {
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

    async fn get_capabilities(&self, _request: Request<Empty>) -> Result<Response<CapabilitiesReply>, Status> {
        let caps = self.store.capabilities();
        Ok(Response::new(CapabilitiesReply {
            capabilities_json: serde_json::to_string(&caps).unwrap_or_default(),
        }))
    }

    async fn subscribe_events(
        &self,
        request: Request<SessionIdRequest>,
    ) -> Result<Response<Self::SubscribeEventsStream>, Status> {
        let filter_id = request.into_inner().session_id;
        let rx = self.store.subscribe();
        let stream = BroadcastStream::new(rx).filter_map(move |item| {
            let filter_id = filter_id.clone();
            match item {
                Ok(ev) if filter_id.is_empty() || ev.session_id == filter_id => Some(Ok(SessionEventMessage {
                    seq: ev.seq,
                    session_id: ev.session_id,
                    event_type: ev.event_type,
                    rev: ev.rev,
                    payload_json: ev.payload.to_string(),
                })),
                _ => None,
            }
        });
        Ok(Response::new(Box::pin(stream)))
    }
}
