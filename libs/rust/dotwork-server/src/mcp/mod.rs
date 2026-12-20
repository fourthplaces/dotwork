//! Streamable HTTP JSON-RPC 2.0 MCP Server endpoint (`POST /api/dotwork/mcp` and `POST /mcp`).
//!
//! Built directly on the 4 unified `dotwork-server` primitives:
//! - [`crate::observe::SessionObservation`] (real-time selection, locked dials, live eyes)
//! - [`crate::observe::CapturePlan`] + [`crate::observe::FrameRenderer`] (animation filmstrips & driver sweeps)
//! - [`crate::observe::StagingSet`] (non-destructive variation proposals, live previews, user-approved apply)
//! - Native multimodal MCP content blocks (`text` + `image`), MCP Resources, and MCP Prompts.

use std::path::PathBuf;
use std::sync::Arc;

use base64::engine::general_purpose::STANDARD as B64;
use base64::Engine as _;
use serde_json::{json, Value};

use crate::designer::DesignerPatch;
use crate::dotproj::SourceRole;
use crate::ingest::AttachmentInput;
use crate::observe::{ActivityStatus, CapturePlan, ParticipantActivity};
use crate::room::{CallContext, ThreadAnchor, ThreadStatus, ToolPolicy};
use crate::sessions::{OpenSessionInput, SessionStore};
use crate::vision::VisionOp;

/// Rich multimodal tool response shared by `/mcp` AND in-app Studio Chat (`dispatch_session_tool`).
pub struct ToolReply {
    pub content: Vec<Value>,
}

impl ToolReply {
    pub fn json(val: &Value) -> Self {
        Self {
            content: vec![json!({
                "type": "text",
                "text": serde_json::to_string_pretty(val).unwrap_or_default()
            })],
        }
    }

    pub fn first_json(&self) -> Value {
        self.content
            .iter()
            .find(|c| c.get("type").and_then(Value::as_str) == Some("text"))
            .and_then(|c| c.get("text").and_then(Value::as_str))
            .and_then(|t| serde_json::from_str::<Value>(t).ok())
            .unwrap_or(Value::Null)
    }

    pub fn first_png_bytes(&self) -> Option<Vec<u8>> {
        self.content
            .iter()
            .find(|c| c.get("type").and_then(Value::as_str) == Some("image"))
            .and_then(|c| c.get("data").and_then(Value::as_str))
            .and_then(|b64| B64.decode(b64).ok())
    }

    pub fn with_png(mut self, png_bytes: &[u8]) -> Self {
        self.content.push(json!({
            "type": "image",
            "data": B64.encode(png_bytes),
            "mimeType": "image/png"
        }));
        self
    }
}


mod catalog;
mod dispatch;
mod rpc;
mod verify_tool;
#[cfg(test)]
mod tests;

use catalog::*;
use rpc::run_blocking_store_op;
use verify_tool::*;
pub use catalog::{prompts_list, tools_list, tools_list_for_profile};
pub use dispatch::dispatch_session_tool;
pub use rpc::{
    handle_rpc, handle_rpc_with_client, handle_rpc_with_context, handle_rpc_with_proxy,
    handle_rpc_with_proxy_and_window, handle_rpc_with_proxy_window_profile,
    handle_rpc_with_session,
};
