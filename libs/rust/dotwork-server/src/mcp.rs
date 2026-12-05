//! Streamable HTTP JSON-RPC 2.0 MCP Server endpoint (`POST /api/dotwork/mcp` and `POST /mcp`).
//!
//! Built directly on the 4 unified `dotwork-server` primitives:
//! - [`crate::observe::SessionObservation`] (real-time selection, locked dials, live eyes)
//! - [`crate::observe::CapturePlan`] + [`crate::observe::FrameRenderer`] (animation filmstrips & driver sweeps)
//! - [`crate::observe::StagingSet`] (non-destructive variation proposals, live previews, user-approved apply)
//! - Native multimodal MCP content blocks (`text` + `image`), MCP Resources, and MCP Prompts.

use std::sync::Arc;

use base64::engine::general_purpose::STANDARD as B64;
use base64::Engine as _;
use serde_json::{json, Value};

use crate::designer::DesignerPatch;
use crate::observe::{ActivityStatus, CapturePlan, ParticipantActivity};
use crate::sessions::SessionStore;
use crate::vision::VisionOp;

/// Rich multimodal MCP tool response (supports both structured text AND native PNG image blocks).
struct ToolReply {
    content: Vec<Value>,
}

impl ToolReply {
    fn json(val: &Value) -> Self {
        Self {
            content: vec![json!({
                "type": "text",
                "text": serde_json::to_string_pretty(val).unwrap_or_default()
            })],
        }
    }

    fn with_png(mut self, png_bytes: &[u8]) -> Self {
        self.content.push(json!({
            "type": "image",
            "data": B64.encode(png_bytes),
            "mimeType": "image/png"
        }));
        self
    }
}

pub fn tools_list() -> Value {
    json!({
        "tools": [
            {
                "name": "dotwork_capabilities",
                "description": "Inspect dotwork-server capabilities (gRPC, MCP, LLM Designer provider, macOS CoreML / Qwen Vision provider).",
                "inputSchema": { "type": "object", "properties": {} },
                "annotations": { "readOnlyHint": true }
            },
            {
                "name": "sessions_list",
                "description": "List all active Dotwork Studio sessions currently open on dotwork-server.",
                "inputSchema": { "type": "object", "properties": {} },
                "annotations": { "readOnlyHint": true }
            },
            {
                "name": "session_observe",
                "description": "See what the designer sees right now: returns live selection (selected canvas, layer, entity, pin, lockedParams, visible inspector controls, staged variations) AND the live rendered canvas PNG as a multimodal image block.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "sessionId": { "type": "string" },
                        "includeImage": { "type": "boolean", "description": "Default true. Captures a fresh live canvas PNG when a Studio window is attached, falling back to cached preview." }
                    },
                    "required": ["sessionId"]
                },
                "annotations": { "readOnlyHint": true }
            },
            {
                "name": "session_watch_motion",
                "description": "Watch the animation play back across timestamps, a fired cue, or a state transition — optionally with a speculative previewPatch without touching the user's canvas! Returns a labeled horizontal filmstrip contact-sheet PNG (image block) plus quantitative frame-to-frame motion deltas.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "sessionId": { "type": "string" },
                        "times": { "type": "array", "items": { "type": "number" }, "description": "Timestamps in seconds to sample (default [0, 0.5, 1.0, 1.5])." },
                        "cue": { "type": "string", "description": "Optional cue ID to fire at the start of the strip." },
                        "fromState": { "type": "string", "description": "Optional starting state/scene ID." },
                        "toState": { "type": "string", "description": "Optional target state/scene ID to watch transition into." },
                        "previewPatch": { "type": "object", "description": "Optional non-destructive { setParams, setRoles, setScene, fireCue } to evaluate visually before proposing." }
                    },
                    "required": ["sessionId"]
                },
                "annotations": { "readOnlyHint": true }
            },
            {
                "name": "session_sweep_driver",
                "description": "Sweep an interactive driver (e.g. scroll, hover, audio) across sample values (default [0, 0.25, 0.5, 0.75, 1.0]) and return a labeled contact-sheet PNG + motion metrics so you can inspect interactive responsiveness.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "sessionId": { "type": "string" },
                        "driver": { "type": "string" },
                        "samples": { "type": "array", "items": { "type": "number" } },
                        "previewPatch": { "type": "object" }
                    },
                    "required": ["sessionId", "driver"]
                },
                "annotations": { "readOnlyHint": true }
            },
            {
                "name": "session_propose_variations",
                "description": "Stage 2-6 named variations for the user to inspect, hover-preview on their live Studio canvas, and approve BEFORE mutating anything. Respects user-locked parameters mechanically.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "sessionId": { "type": "string" },
                        "variations": {
                            "type": "array",
                            "items": {
                                "type": "object",
                                "properties": {
                                    "id": { "type": "string" },
                                    "label": { "type": "string" },
                                    "rationale": { "type": "string" },
                                    "targetScope": { "type": "string" },
                                    "patch": {
                                        "type": "object",
                                        "properties": {
                                            "setParams": { "type": "object" },
                                            "setRoles": { "type": "object" },
                                            "setScene": { "type": "string" },
                                            "fireCue": { "type": "string" }
                                        }
                                    }
                                },
                                "required": ["label", "patch"]
                            }
                        },
                        "renderPreviews": { "type": "boolean", "description": "If true and a live Studio is attached, captures a side-by-side contact sheet of all proposed variations." }
                    },
                    "required": ["sessionId", "variations"]
                }
            },
            {
                "name": "session_preview_variation",
                "description": "Non-destructively preview a staged variation live on the user's Studio canvas (pass variationId: null or empty string to restore).",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "sessionId": { "type": "string" },
                        "variationId": { "type": ["string", "null"] }
                    },
                    "required": ["sessionId"]
                }
            },
            {
                "name": "session_apply_variation",
                "description": "Commit a user-approved staged variation onto the live canvas with a clean undo checkpoint.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "sessionId": { "type": "string" },
                        "variationId": { "type": "string" }
                    },
                    "required": ["sessionId", "variationId"]
                }
            },
            {
                "name": "session_discard_variations",
                "description": "Clear staged variations and restore the live canvas cleanly.",
                "inputSchema": {
                    "type": "object",
                    "properties": { "sessionId": { "type": "string" } },
                    "required": ["sessionId"]
                }
            },
            {
                "name": "session_snapshot",
                "description": "Read the full JSON snapshot (designs, public params/roles/scenes/cues, live focus, staging, current overrides) of an active session.",
                "inputSchema": {
                    "type": "object",
                    "properties": { "sessionId": { "type": "string" } },
                    "required": ["sessionId"]
                },
                "annotations": { "readOnlyHint": true }
            },
            {
                "name": "session_set_params",
                "description": "Directly set one or more dial/param values on the active design (automatically skips user-locked params).",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "sessionId": { "type": "string" },
                        "values": { "type": "object" }
                    },
                    "required": ["sessionId", "values"]
                }
            },
            {
                "name": "session_set_roles",
                "description": "Set semantic color roles (e.g. ink, paper, accent) on the active design in a live session.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "sessionId": { "type": "string" },
                        "roles": { "type": "object" }
                    },
                    "required": ["sessionId", "roles"]
                }
            },
            {
                "name": "session_select_trigger",
                "description": "Switch the active scene or trigger in a live Dotwork Studio session.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "sessionId": { "type": "string" },
                        "trigger": { "type": "string" }
                    },
                    "required": ["sessionId", "trigger"]
                }
            },
            {
                "name": "session_fire_cue",
                "description": "Fire a named interactive cue (e.g. ripple, stir, pulse) on the live Studio canvas.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "sessionId": { "type": "string" },
                        "cueId": { "type": "string" }
                    },
                    "required": ["sessionId", "cueId"]
                }
            },
            {
                "name": "session_undo",
                "description": "Undo the most recent design edit in the session.",
                "inputSchema": {
                    "type": "object",
                    "properties": { "sessionId": { "type": "string" } },
                    "required": ["sessionId"]
                }
            },
            {
                "name": "session_redo",
                "description": "Redo the most recently undone design edit in the session.",
                "inputSchema": {
                    "type": "object",
                    "properties": { "sessionId": { "type": "string" } },
                    "required": ["sessionId"]
                }
            },
            {
                "name": "session_designer_turn",
                "description": "Run a server-side vision-capable LLM Designer turn on the active design.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "sessionId": { "type": "string" },
                        "prompt": { "type": "string" }
                    },
                    "required": ["sessionId", "prompt"]
                }
            },
            {
                "name": "session_export",
                "description": "Unified export for any session: export as .dotwork bundle, offline single-file portable-html, Paperclip .pc source, high-DPI png, monochrome svg-glyph, looping animated gif, mov/mp4 video (fixed duration + seamless/ping-pong/native loop), or sprite-sheet.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "sessionId": { "type": "string" },
                        "format": { "type": "string", "enum": ["dotwork", "portable-html", "pc", "png", "svg-glyph", "gif", "mov", "mp4", "sprite-sheet"] },
                        "durationSecs": { "type": "number" },
                        "fps": { "type": "integer" },
                        "loopMode": { "type": "string", "enum": ["none", "native", "crossfade", "ping-pong"] },
                        "includeControls": { "type": "boolean" },
                        "maxWidth": { "type": "integer" },
                        "glyphThreshold": { "type": "number" }
                    },
                    "required": ["sessionId", "format"]
                }
            },
            {
                "name": "session_export_dotwork",
                "description": "Compile and export the active design as a portable .dotwork bundle (returns filename, skinHash, and base64 bytes).",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "sessionId": { "type": "string" },
                        "targets": { "type": "array", "items": { "type": "string" } }
                    },
                    "required": ["sessionId"]
                }
            },
            {
                "name": "session_vision",
                "description": "Run foreground cutout or layer decomposition on a base64 PNG via macOS CoreML Vision or cloud Qwen adapter.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "sessionId": { "type": "string" },
                        "op": { "type": "string", "enum": ["cutout", "decompose"] },
                        "imageBase64": { "type": "string" },
                        "slotId": { "type": "string" }
                    },
                    "required": ["sessionId", "imageBase64"]
                }
            }
        ]
    })
}

pub fn prompts_list() -> Value {
    json!({
        "prompts": [
            {
                "name": "explore_variations",
                "description": "Inspect what the designer currently has selected, respect all locked dials, and propose 3-4 creative variations for user approval before applying.",
                "arguments": [
                    { "name": "sessionId", "required": true },
                    { "name": "direction", "required": false }
                ]
            },
            {
                "name": "critique_motion",
                "description": "Watch a multi-frame motion filmstrip of the active design, diagnose pacing/visual flaws, test a candidate improvement non-destructively, and propose refined variations.",
                "arguments": [
                    { "name": "sessionId", "required": true }
                ]
            },
            {
                "name": "match_mood_keep_locks",
                "description": "Keep every locked parameter intact while transforming palette, lighting, and atmosphere toward a described mood.",
                "arguments": [
                    { "name": "sessionId", "required": true },
                    { "name": "mood", "required": true }
                ]
            }
        ]
    })
}

fn resources_list(store: &SessionStore) -> Value {
    let mut resources = Vec::new();
    for s in store.list_sessions() {
        resources.push(json!({
            "uri": format!("dotwork://session/{}/context", s.session_id),
            "name": format!("{} — Live Studio Context & Selection", s.title),
            "mimeType": "application/json"
        }));
        resources.push(json!({
            "uri": format!("dotwork://session/{}/preview.png", s.session_id),
            "name": format!("{} — Live Canvas Preview", s.title),
            "mimeType": "image/png"
        }));
    }
    json!({ "resources": resources })
}

fn read_resource(store: &SessionStore, uri: &str) -> Result<Value, String> {
    let rest = uri
        .strip_prefix("dotwork://session/")
        .ok_or_else(|| format!("Unsupported resource URI \"{uri}\""))?;
    let (sid, leaf) = rest
        .split_once('/')
        .ok_or_else(|| format!("Malformed session resource URI \"{uri}\""))?;
    let obs = store.observe(sid)?;
    match leaf {
        "context" => Ok(json!({
            "contents": [{
                "uri": uri,
                "mimeType": "application/json",
                "text": serde_json::to_string_pretty(&json!({
                    "sessionId": sid,
                    "liveStudioAttached": obs.live_studio_attached,
                    "focus": obs.focus,
                    "awareness": obs.awareness,
                    "staging": obs.staging,
                    "snapshot": obs.snapshot,
                })).unwrap_or_default()
            }]
        })),
        "preview.png" => {
            let png = obs
                .preview_png
                .ok_or_else(|| format!("No preview image available for session \"{sid}\" yet."))?;
            Ok(json!({
                "contents": [{
                    "uri": uri,
                    "mimeType": "image/png",
                    "blob": B64.encode(png)
                }]
            }))
        }
        _ => Err(format!("Unknown session resource \"{leaf}\"")),
    }
}

pub async fn handle_rpc(store: Arc<SessionStore>, body: Value) -> Value {
    let id = body.get("id").cloned().unwrap_or(Value::Null);
    let method = body.get("method").and_then(Value::as_str).unwrap_or("");
    let params = body.get("params").cloned().unwrap_or_else(|| json!({}));

    match method {
        "initialize" => json!({
            "jsonrpc": "2.0",
            "id": id,
            "result": {
                "protocolVersion": "2024-11-05",
                "serverInfo": { "name": "dotwork-server", "version": env!("CARGO_PKG_VERSION") },
                "capabilities": {
                    "tools": {},
                    "resources": {},
                    "prompts": {}
                }
            }
        }),
        "notifications/initialized" | "ping" => json!({
            "jsonrpc": "2.0",
            "id": id,
            "result": {}
        }),
        "tools/list" => json!({
            "jsonrpc": "2.0",
            "id": id,
            "result": tools_list()
        }),
        "resources/list" => json!({
            "jsonrpc": "2.0",
            "id": id,
            "result": resources_list(&store)
        }),
        "resources/read" => {
            let uri = params.get("uri").and_then(Value::as_str).unwrap_or("");
            match read_resource(&store, uri) {
                Ok(res) => json!({ "jsonrpc": "2.0", "id": id, "result": res }),
                Err(msg) => json!({
                    "jsonrpc": "2.0",
                    "id": id,
                    "error": { "code": -32002, "message": msg }
                }),
            }
        }
        "prompts/list" => json!({
            "jsonrpc": "2.0",
            "id": id,
            "result": prompts_list()
        }),
        "prompts/get" => {
            let name = params.get("name").and_then(Value::as_str).unwrap_or("");
            let args = params.get("arguments").cloned().unwrap_or_else(|| json!({}));
            let sid = args.get("sessionId").and_then(Value::as_str).unwrap_or("sess-1");
            let text = match name {
                "explore_variations" => {
                    let dir = args.get("direction").and_then(Value::as_str).unwrap_or("creative visual exploration");
                    format!(
                        "First call `session_observe` on session `{sid}` to see the user's current selection, locked parameters, and live canvas. \
                         Then stage 3-4 distinct, tasteful variations toward \"{dir}\" using `session_propose_variations` (with `renderPreviews: true` if helpful). \
                         NEVER overwrite lockedParams and do NOT call `session_apply_variation` until the user picks one."
                    )
                }
                "critique_motion" => format!(
                    "Call `session_observe` and `session_watch_motion` (times: [0, 0.45, 0.9, 1.35]) on session `{sid}`. \
                     Critique pacing, silhouette clarity, and visual balance from the contact sheet and motion metrics. \
                     Test a candidate improvement using `session_watch_motion` with `previewPatch`, then stage the winning 2-3 variations via `session_propose_variations`."
                ),
                "match_mood_keep_locks" => {
                    let mood = args.get("mood").and_then(Value::as_str).unwrap_or("refined atmospheric mood");
                    format!(
                        "Call `session_observe` on session `{sid}`. Keep every parameter in `focus.lockedParams` strictly unchanged, \
                         and propose 3 variations matching the mood \"{mood}\" using `session_propose_variations`."
                    )
                }
                other => {
                    return json!({
                        "jsonrpc": "2.0",
                        "id": id,
                        "error": { "code": -32602, "message": format!("Unknown prompt \"{other}\"") }
                    });
                }
            };
            json!({
                "jsonrpc": "2.0",
                "id": id,
                "result": {
                    "messages": [{
                        "role": "user",
                        "content": { "type": "text", "text": text }
                    }]
                }
            })
        }
        "tools/call" => {
            let name = params.get("name").and_then(Value::as_str).unwrap_or("");
            let args = params.get("arguments").cloned().unwrap_or_else(|| json!({}));
            let outcome = call_tool(store, name, args).await;
            match outcome {
                Ok(reply) => json!({
                    "jsonrpc": "2.0",
                    "id": id,
                    "result": {
                        "content": reply.content,
                        "isError": false
                    }
                }),
                Err(msg) => json!({
                    "jsonrpc": "2.0",
                    "id": id,
                    "result": {
                        "content": [{ "type": "text", "text": msg }],
                        "isError": true
                    }
                }),
            }
        }
        other => json!({
            "jsonrpc": "2.0",
            "id": id,
            "error": { "code": -32601, "message": format!("Unknown MCP method \"{other}\"") }
        }),
    }
}

async fn call_tool(store: Arc<SessionStore>, name: &str, args: Value) -> Result<ToolReply, String> {
    let str_arg = |k: &str| {
        args.get(k)
            .and_then(Value::as_str)
            .map(str::to_string)
            .ok_or_else(|| format!("Missing required argument \"{k}\""))
    };

    let mcp_client_name = args
        .get("clientName")
        .and_then(Value::as_str)
        .filter(|s| !s.trim().is_empty())
        .unwrap_or("MCP Agent")
        .to_string();
    let mcp_agent_id = format!(
        "mcp:{}",
        mcp_client_name
            .to_ascii_lowercase()
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
            .collect::<String>()
            .trim_matches('-')
    );

    match name {
        "dotwork_capabilities" => {
            let val = serde_json::to_value(store.capabilities()).unwrap_or(Value::Null);
            Ok(ToolReply::json(&val))
        }
        "sessions_list" => Ok(ToolReply::json(&json!({ "sessions": store.list_sessions() }))),
        "session_observe" => {
            let sid = str_arg("sessionId")?;
            let include_image = args.get("includeImage").and_then(Value::as_bool).unwrap_or(true);
            let mut obs = store.observe(&sid)?;
            let target_scope = obs
                .focus
                .selected_layer_name
                .clone()
                .or_else(|| obs.focus.active_state_label.clone());
            store.set_agent_activity(
                &sid,
                &mcp_agent_id,
                &mcp_client_name,
                ParticipantActivity {
                    status: ActivityStatus::Observing,
                    label: Some("Observing canvas & selection".to_string()),
                    target_scope,
                },
                Some(20_000),
            );
            let mut image_source = if obs.preview_png.is_some() { "cached-preview" } else { "none" };
            if include_image && obs.live_studio_attached {
                let plan = CapturePlan::Single {
                    at_secs: None,
                    preview_patch: None,
                };
                if let Ok(cap) = store.capture_visual(&sid, &plan).await {
                    if let Some(png) = cap.contact_sheet_png {
                        obs.preview_png = Some(png);
                        image_source = "live-studio";
                    }
                }
            }
            let awareness = store.awareness(&sid).unwrap_or(obs.awareness);
            let payload = json!({
                "sessionId": sid,
                "liveStudioAttached": obs.live_studio_attached,
                "imageSource": image_source,
                "focus": obs.focus,
                "awareness": awareness,
                "staging": obs.staging,
                "activeDesign": obs.snapshot.get("activeDesign").cloned().unwrap_or(Value::Null),
                "rev": obs.snapshot.get("rev").cloned().unwrap_or(Value::Null),
                "canUndo": obs.snapshot.get("canUndo").cloned().unwrap_or(Value::Bool(false)),
                "canRedo": obs.snapshot.get("canRedo").cloned().unwrap_or(Value::Bool(false)),
            });
            let mut reply = ToolReply::json(&payload);
            if include_image {
                if let Some(ref png) = obs.preview_png {
                    reply = reply.with_png(png);
                }
            }
            Ok(reply)
        }
        "session_watch_motion" => {
            let sid = str_arg("sessionId")?;
            store.set_agent_activity(
                &sid,
                &mcp_agent_id,
                &mcp_client_name,
                ParticipantActivity {
                    status: ActivityStatus::Observing,
                    label: Some("Watching motion filmstrip".to_string()),
                    target_scope: args
                        .get("toState")
                        .or_else(|| args.get("cue"))
                        .and_then(Value::as_str)
                        .map(str::to_string),
                },
                Some(25_000),
            );
            let times: Vec<f32> = args
                .get("times")
                .and_then(Value::as_array)
                .map(|arr| arr.iter().filter_map(Value::as_f64).map(|v| v as f32).collect())
                .filter(|v: &Vec<f32>| !v.is_empty())
                .unwrap_or_else(|| vec![0.0, 0.5, 1.0, 1.5]);
            let cue = args.get("cue").and_then(Value::as_str).map(str::to_string);
            let from_state = args.get("fromState").and_then(Value::as_str).map(str::to_string);
            let to_state = args.get("toState").and_then(Value::as_str).map(str::to_string);
            let preview_patch = args
                .get("previewPatch")
                .cloned()
                .and_then(|v| serde_json::from_value::<DesignerPatch>(v).ok());

            let plan = CapturePlan::Filmstrip {
                times: times.clone(),
                cue: cue.clone(),
                from_state: from_state.clone(),
                to_state: to_state.clone(),
                loop_period_secs: None,
                preview_patch,
            };
            let cap = store.capture_visual(&sid, &plan).await?;
            let meta = json!({
                "sessionId": sid,
                "source": cap.source,
                "times": times,
                "cue": cue,
                "fromState": from_state,
                "toState": to_state,
                "metrics": cap.metrics,
            });
            let mut reply = ToolReply::json(&meta);
            if let Some(ref png) = cap.contact_sheet_png {
                reply = reply.with_png(png);
            }
            Ok(reply)
        }
        "session_sweep_driver" => {
            let sid = str_arg("sessionId")?;
            let driver = str_arg("driver")?;
            let samples: Vec<f32> = args
                .get("samples")
                .and_then(Value::as_array)
                .map(|arr| arr.iter().filter_map(Value::as_f64).map(|v| v as f32).collect())
                .filter(|v: &Vec<f32>| !v.is_empty())
                .unwrap_or_else(|| vec![0.0, 0.25, 0.5, 0.75, 1.0]);
            let preview_patch = args
                .get("previewPatch")
                .cloned()
                .and_then(|v| serde_json::from_value::<DesignerPatch>(v).ok());

            let plan = CapturePlan::DriverSweep {
                driver: driver.clone(),
                samples: samples.clone(),
                preview_patch,
            };
            let cap = store.capture_visual(&sid, &plan).await?;
            let meta = json!({
                "sessionId": sid,
                "driver": driver,
                "samples": samples,
                "source": cap.source,
                "metrics": cap.metrics,
            });
            let mut reply = ToolReply::json(&meta);
            if let Some(ref png) = cap.contact_sheet_png {
                reply = reply.with_png(png);
            }
            Ok(reply)
        }
        "session_propose_variations" => {
            let sid = str_arg("sessionId")?;
            store.set_agent_activity(
                &sid,
                &mcp_agent_id,
                &mcp_client_name,
                ParticipantActivity {
                    status: ActivityStatus::Proposing,
                    label: Some("Staging variations for review".to_string()),
                    target_scope: None,
                },
                Some(45_000),
            );
            let variations = args
                .get("variations")
                .cloned()
                .ok_or_else(|| "Missing required argument \"variations\"".to_string())?;
            let render_previews = args
                .get("renderPreviews")
                .and_then(Value::as_bool)
                .unwrap_or(false);

            let (_, snap) = store.dispatch_command(
                &sid,
                "variations.propose",
                &json!({ "variations": variations }),
                "mcp",
                None,
            )?;

            let mut reply = ToolReply::json(&json!({
                "ok": true,
                "sessionId": sid,
                "staging": snap.get("staging").cloned().unwrap_or(Value::Null),
                "message": "Variations staged non-destructively. Ask the user which one to preview or apply."
            }));

            if render_previews && store.live_bridge().has_live_client(&sid) {
                let obs = store.observe(&sid)?;
                let mut frames = Vec::new();
                for p in &obs.staging.proposals {
                    let plan = CapturePlan::Single {
                        at_secs: None,
                        preview_patch: Some(p.patch.clone()),
                    };
                    if let Ok(cap) = store.capture_visual(&sid, &plan).await {
                        if let Some(png) = cap.contact_sheet_png {
                            frames.push(crate::filmstrip::CapturedFrame {
                                label: p.label.clone(),
                                png_bytes: png,
                            });
                        }
                    }
                }
                if !frames.is_empty() {
                    if let Ok((sheet, _)) = crate::filmstrip::stitch_contact_sheet(&frames, 360) {
                        reply = reply.with_png(&sheet);
                    }
                }
            }
            Ok(reply)
        }
        "session_preview_variation" => {
            let sid = str_arg("sessionId")?;
            let vid = args.get("variationId").cloned().unwrap_or(Value::Null);
            let (_, snap) = store.dispatch_command(
                &sid,
                "variations.preview",
                &json!({ "variationId": vid }),
                "mcp",
                None,
            )?;
            Ok(ToolReply::json(&json!({
                "ok": true,
                "sessionId": sid,
                "staging": snap.get("staging").cloned().unwrap_or(Value::Null),
            })))
        }
        "session_apply_variation" => {
            let sid = str_arg("sessionId")?;
            let vid = str_arg("variationId")?;
            let (_, snap) = store.dispatch_command(
                &sid,
                "variations.apply",
                &json!({ "variationId": vid }),
                "mcp",
                None,
            )?;
            Ok(ToolReply::json(&snap))
        }
        "session_discard_variations" => {
            let sid = str_arg("sessionId")?;
            let (_, snap) = store.dispatch_command(
                &sid,
                "variations.discard",
                &json!({}),
                "mcp",
                None,
            )?;
            Ok(ToolReply::json(&snap))
        }
        "session_snapshot" => {
            let sid = str_arg("sessionId")?;
            let (_, snap) = store.snapshot(&sid)?;
            Ok(ToolReply::json(&snap))
        }
        "session_set_params" => {
            let sid = str_arg("sessionId")?;
            let values = args.get("values").cloned().unwrap_or_else(|| json!({}));
            let (_, snap) = store.dispatch_command(&sid, "params.set", &json!({ "values": values }), "claude", None)?;
            Ok(ToolReply::json(&snap))
        }
        "session_set_roles" => {
            let sid = str_arg("sessionId")?;
            let roles = args.get("roles").cloned().unwrap_or_else(|| json!({}));
            let (_, snap) = store.dispatch_command(&sid, "roles.set", &json!({ "roles": roles }), "claude", None)?;
            Ok(ToolReply::json(&snap))
        }
        "session_select_trigger" => {
            let sid = str_arg("sessionId")?;
            let trigger = str_arg("trigger")?;
            let (_, snap) =
                store.dispatch_command(&sid, "trigger.select", &json!({ "trigger": trigger }), "claude", None)?;
            Ok(ToolReply::json(&snap))
        }
        "session_fire_cue" => {
            let sid = str_arg("sessionId")?;
            let cue_id = str_arg("cueId")?;
            let (_, snap) =
                store.dispatch_command(&sid, "cue.fire", &json!({ "id": cue_id }), "claude", None)?;
            Ok(ToolReply::json(&snap))
        }
        "session_undo" => {
            let sid = str_arg("sessionId")?;
            let (_, snap) = store.dispatch_command(&sid, "undo", &json!({}), "claude", None)?;
            Ok(ToolReply::json(&snap))
        }
        "session_redo" => {
            let sid = str_arg("sessionId")?;
            let (_, snap) = store.dispatch_command(&sid, "redo", &json!({}), "claude", None)?;
            Ok(ToolReply::json(&snap))
        }
        "session_designer_turn" => {
            let sid = str_arg("sessionId")?;
            let prompt = str_arg("prompt")?;
            let (out, snap) = store.designer_turn(&sid, prompt, Vec::new()).await?;
            Ok(ToolReply::json(&json!({
                "provider": out.provider,
                "model": out.model,
                "reply": out.reply,
                "patch": out.patch,
                "snapshot": snap,
            })))
        }
        "session_export" => {
            let sid = str_arg("sessionId")?;
            let fmt_str = str_arg("format")?;
            let format: crate::media_export::ExportFormat =
                serde_json::from_value(Value::String(fmt_str))
                    .map_err(|e| format!("Invalid export format: {e}"))?;
            let loop_mode = match args.get("loopMode").and_then(Value::as_str).unwrap_or("none") {
                "native" => crate::media_export::LoopMode::Native,
                "crossfade" => crate::media_export::LoopMode::Crossfade { overlap_ratio: 0.2 },
                "ping-pong" => crate::media_export::LoopMode::PingPong,
                _ => crate::media_export::LoopMode::None,
            };
            let req = crate::media_export::ExportRequest {
                format,
                design_id: args.get("designId").and_then(Value::as_str).map(str::to_string),
                timeline: crate::media_export::TimelineSpec {
                    duration_secs: args.get("durationSecs").and_then(Value::as_f64).unwrap_or(3.0) as f32,
                    fps: args.get("fps").and_then(Value::as_u64).unwrap_or(24) as u32,
                    warmup_secs: 0.5,
                    loop_mode,
                    cue: args.get("cue").and_then(Value::as_str).map(str::to_string),
                    from_state: args.get("fromState").and_then(Value::as_str).map(str::to_string),
                    to_state: args.get("toState").and_then(Value::as_str).map(str::to_string),
                },
                max_width: args.get("maxWidth").and_then(Value::as_u64).map(|v| v as u32),
                include_controls: args.get("includeControls").and_then(Value::as_bool).unwrap_or(true),
                glyph_threshold: args.get("glyphThreshold").and_then(Value::as_f64).map(|v| v as f32),
            };
            let art = store.export_media(&sid, req).await?;
            let mut reply = ToolReply::json(&json!({
                "ok": true,
                "filename": art.filename,
                "mimeType": art.mime_type,
                "format": art.format,
                "bytes": art.bytes.len(),
                "frameCount": art.frame_count,
                "width": art.width,
                "height": art.height,
                "loopMode": art.loop_mode,
                "dataBase64": B64.encode(&art.bytes),
            }));
            if matches!(
                art.format,
                crate::media_export::ExportFormat::Png | crate::media_export::ExportFormat::SpriteSheet
            ) {
                reply = reply.with_png(&art.bytes);
            }
            Ok(reply)
        }
        "session_export_dotwork" => {
            let sid = str_arg("sessionId")?;
            let targets = args.get("targets").and_then(Value::as_array).map(|arr| {
                arr.iter()
                    .filter_map(Value::as_str)
                    .map(str::to_string)
                    .collect()
            });
            let exported = tokio::task::spawn_blocking(move || store.export_dotwork(&sid, None, targets))
                .await
                .map_err(|e| e.to_string())??;
            Ok(ToolReply::json(&json!({
                "filename": exported.filename,
                "skinHash": exported.skin_hash,
                "bytes": exported.bytes.len(),
                "dotworkBase64": B64.encode(&exported.bytes),
            })))
        }
        "session_vision" => {
            let sid = str_arg("sessionId")?;
            let raw_b64 = str_arg("imageBase64")?;
            let clean = raw_b64.split(',').next_back().unwrap_or(&raw_b64);
            let bytes = B64.decode(clean).map_err(|e| format!("invalid base64 image: {e}"))?;
            let op = VisionOp::parse(args.get("op").and_then(Value::as_str).unwrap_or("cutout"));
            let slot = args.get("slotId").and_then(Value::as_str);
            let res = store.run_vision(&sid, op, &bytes, slot).await?;
            Ok(ToolReply::json(&json!({
                "provider": res.provider,
                "hasMask": res.mask_png.is_some(),
                "hasCutout": res.cutout_png.is_some(),
                "layerCount": res.layers.len(),
            })))
        }
        other => Err(format!("Unknown MCP tool \"{other}\"")),
    }
}
