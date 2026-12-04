//! Unified AI observation, capture-plan, frame-renderer, and non-destructive staging primitives.
//!
//! Shared identically across MCP (Claude / OpenAI / Cursor), built-in Studio Chat, HTTP/WS, and
//! future headless GPU renderers — zero per-transport glue.

use std::collections::HashMap;
use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tokio::sync::{mpsc, oneshot};

use crate::designer::DesignerPatch;
use crate::filmstrip::{CapturedFrame, MotionMetrics};

/// Live focus & selection context continuously synced from `<DotworkStudio />`.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StudioFocus {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub active_canvas_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub active_canvas_title: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub selected_layer_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub selected_layer_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub selected_entity_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub focused_entity_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub active_tab: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub active_state_label: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pin: Option<Value>,
    /// Parameters explicitly locked by the user — mechanically protected from AI overwrites.
    #[serde(default)]
    pub locked_params: Vec<String>,
    /// Visible canvases & layers currently rendered in the Studio tree.
    #[serde(default)]
    pub layers: Vec<Value>,
    /// Current inspector controls & live values shown in the Design panel.
    #[serde(default)]
    pub controls: Vec<Value>,
    /// Live viewport metadata (`{ width, height, zoom }`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub viewport: Option<Value>,
}

/// One candidate variation staged by an AI agent for user preview & approval.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VariationProposal {
    pub id: String,
    pub label: String,
    #[serde(default)]
    pub rationale: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_scope: Option<String>,
    #[serde(default)]
    pub patch: DesignerPatch,
    #[serde(default = "default_status_pending")]
    pub status: String,
    #[serde(default = "default_origin_mcp")]
    pub origin: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preview_data_url: Option<String>,
}

fn default_status_pending() -> String {
    "pending".to_string()
}

fn default_origin_mcp() -> String {
    "mcp".to_string()
}

/// Non-destructive staging tray shared between Studio UI and external MCP/AI clients.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StagingSet {
    #[serde(default)]
    pub proposals: Vec<VariationProposal>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub previewing_id: Option<String>,
}

impl StagingSet {
    pub fn is_empty(&self) -> bool {
        self.proposals.is_empty()
    }

    pub fn find(&self, id: &str) -> Option<&VariationProposal> {
        self.proposals.iter().find(|p| p.id == id)
    }
}

/// Declarative visual & motion capture request executed by any [`FrameRenderer`].
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum CapturePlan {
    Single {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        at_secs: Option<f32>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        preview_patch: Option<DesignerPatch>,
    },
    Filmstrip {
        times: Vec<f32>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        cue: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        from_state: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        to_state: Option<String>,
        /// Optional native mathematical loop period (`> 0` hints periodic shaders to wrap cleanly).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        loop_period_secs: Option<f32>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        preview_patch: Option<DesignerPatch>,
    },
    DriverSweep {
        driver: String,
        samples: Vec<f32>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        preview_patch: Option<DesignerPatch>,
    },
}

/// Result returned by [`FrameRenderer::capture`].
#[derive(Debug, Clone)]
pub struct CaptureOutput {
    pub frames: Vec<CapturedFrame>,
    pub contact_sheet_png: Option<Vec<u8>>,
    pub metrics: Option<MotionMetrics>,
    pub source: String,
}

pub type CaptureFuture<'a> = Pin<Box<dyn Future<Output = Result<CaptureOutput, String>> + Send + 'a>>;

/// Pluggable frame/motion renderer seam:
/// - [`LiveStudioBridge`] captures pixel-identical frames from a live attached `<DotworkStudio />`.
/// - A headless `wgpu` renderer can implement the exact same trait for UI-less CI / cloud agents.
pub trait FrameRenderer: Send + Sync {
    fn capture<'a>(&'a self, session_id: &'a str, plan: &'a CapturePlan) -> CaptureFuture<'a>;
}

/// Outbound JSON message sent to an attached `<DotworkStudio />` WebSocket to request frames.
#[derive(Debug, Clone)]
pub struct OutboundCaptureRequest {
    pub request_id: String,
    pub payload_json: String,
}

type CaptureWaiter = oneshot::Sender<Result<Vec<CapturedFrame>, String>>;

/// Live WebSocket bridge allowing `dotwork-server` (and MCP agents) to drive frame/filmstrip
/// captures directly on an attached `<DotworkStudio />` WebGL2 canvas.
pub struct LiveStudioBridge {
    next_req: AtomicU64,
    clients: Mutex<HashMap<String, mpsc::UnboundedSender<OutboundCaptureRequest>>>,
    pending: Mutex<HashMap<String, CaptureWaiter>>,
    timeout: Duration,
}

impl Default for LiveStudioBridge {
    fn default() -> Self {
        Self::new()
    }
}

impl LiveStudioBridge {
    pub fn new() -> Self {
        Self {
            next_req: AtomicU64::new(1),
            clients: Mutex::new(HashMap::new()),
            pending: Mutex::new(HashMap::new()),
            timeout: Duration::from_secs(60),
        }
    }

    /// Registers a live Studio WebSocket for `session_id`, returning the receiver it should forward.
    pub fn attach(&self, session_id: &str) -> mpsc::UnboundedReceiver<OutboundCaptureRequest> {
        let (tx, rx) = mpsc::unbounded_channel();
        self.clients
            .lock()
            .expect("bridge clients lock")
            .insert(session_id.to_string(), tx);
        rx
    }

    pub fn detach(&self, session_id: &str) {
        self.clients
            .lock()
            .expect("bridge clients lock")
            .remove(session_id);
    }

    pub fn has_live_client(&self, session_id: &str) -> bool {
        self.clients
            .lock()
            .expect("bridge clients lock")
            .contains_key(session_id)
    }

    /// Resolves a pending capture request when `<DotworkStudio />` replies over WebSocket.
    pub fn resolve(&self, request_id: &str, result: Result<Vec<CapturedFrame>, String>) {
        if let Some(tx) = self
            .pending
            .lock()
            .expect("bridge pending lock")
            .remove(request_id)
        {
            let _ = tx.send(result);
        }
    }

    /// Requests raw captured frames from the attached `<DotworkStudio />` for `session_id`.
    pub async fn request_frames(
        &self,
        session_id: &str,
        plan: &CapturePlan,
    ) -> Result<Vec<CapturedFrame>, String> {
        let sender = {
            self.clients
                .lock()
                .expect("bridge clients lock")
                .get(session_id)
                .cloned()
        }
        .ok_or_else(|| format!("No live Studio client attached to session \"{session_id}\"."))?;

        let req_id = format!("cap-{}", self.next_req.fetch_add(1, Ordering::Relaxed));
        let (tx, rx) = oneshot::channel();
        self.pending
            .lock()
            .expect("bridge pending lock")
            .insert(req_id.clone(), tx);

        let payload = json!({
            "type": "capture_request",
            "requestId": req_id,
            "plan": plan,
        });
        if sender
            .send(OutboundCaptureRequest {
                request_id: req_id.clone(),
                payload_json: payload.to_string(),
            })
            .is_err()
        {
            self.pending.lock().expect("bridge pending lock").remove(&req_id);
            return Err("Live Studio WebSocket disconnected before capture.".to_string());
        }

        match tokio::time::timeout(self.timeout, rx).await {
            Ok(Ok(res)) => res,
            Ok(Err(_)) => Err("Capture request cancelled.".to_string()),
            Err(_) => {
                self.pending.lock().expect("bridge pending lock").remove(&req_id);
                Err("Timed out waiting for live Studio canvas capture.".to_string())
            }
        }
    }
}

impl FrameRenderer for LiveStudioBridge {
    fn capture<'a>(&'a self, session_id: &'a str, plan: &'a CapturePlan) -> CaptureFuture<'a> {
        Box::pin(async move {
            let frames = self.request_frames(session_id, plan).await?;
            if frames.is_empty() {
                return Err("Studio returned zero frames.".to_string());
            }
            if frames.len() == 1 {
                let single = frames[0].png_bytes.clone();
                return Ok(CaptureOutput {
                    frames,
                    contact_sheet_png: Some(single),
                    metrics: None,
                    source: "live-studio".to_string(),
                });
            }
            let (sheet, metrics) = crate::filmstrip::stitch_contact_sheet(&frames, 420)?;
            Ok(CaptureOutput {
                frames,
                contact_sheet_png: Some(sheet),
                metrics: Some(metrics),
                source: "live-studio".to_string(),
            })
        })
    }
}

/// Complete canonical observation snapshot returned to MCP / AI clients.
#[derive(Debug, Clone)]
pub struct SessionObservation {
    pub snapshot: Value,
    pub focus: StudioFocus,
    pub staging: StagingSet,
    pub preview_png: Option<Vec<u8>>,
    pub live_studio_attached: bool,
}

/// Filter a [`DesignerPatch`] against locked parameters, returning `(filtered_patch, blocked_keys)`.
pub fn enforce_locks(patch: &DesignerPatch, locked: &[String]) -> (DesignerPatch, Vec<String>) {
    if locked.is_empty() {
        return (patch.clone(), Vec::new());
    }
    let mut filtered = patch.clone();
    let mut blocked = Vec::new();
    filtered.set_params.retain(|k, _| {
        let bare = k.strip_prefix("param.").unwrap_or(k);
        let is_locked = locked.iter().any(|l| {
            let lb = l.strip_prefix("param.").unwrap_or(l);
            l == k || lb == bare
        });
        if is_locked {
            blocked.push(k.clone());
            false
        } else {
            true
        }
    });
    (filtered, blocked)
}

/// Helper to create a shared [`LiveStudioBridge`].
pub fn shared_live_bridge() -> Arc<LiveStudioBridge> {
    Arc::new(LiveStudioBridge::new())
}
