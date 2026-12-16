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

pub fn tools_list() -> Value {
    tools_list_for_profile(dotwork_mcp_schema::ToolProfile::Coding)
}

pub fn tools_list_for_profile(profile: dotwork_mcp_schema::ToolProfile) -> Value {
    if profile == dotwork_mcp_schema::ToolProfile::Coding {
        return json!({ "tools": dotwork_mcp_schema::coding_tools_list() });
    }
    let mut tools = dotwork_mcp_schema::coding_tools_list();
    tools.extend(vec![
        json!({
            "name": "dotwork_capabilities",
            "description": "Inspect dotwork-server capabilities (gRPC, MCP, LLM Designer provider, macOS CoreML / Qwen Vision provider).",
            "inputSchema": { "type": "object", "properties": {} },
            "annotations": { "readOnlyHint": true }
        }),
        json!({
            "name": "sessions_list",
            "description": "List all active Dotwork Studio sessions currently open on dotwork-server.",
            "inputSchema": { "type": "object", "properties": {} },
            "annotations": { "readOnlyHint": true }
        }),
        json!({
            "name": "feedback_submit",
            "description": "Submit structured product, UI, or engine feedback into Dotwork's universal Refinement Flywheel (persisted to ~/.dotwork/feedback.jsonl, streamed live to sidecar dev agents, and optionally filed as a GitHub Issue via `gh`). Automatically enriches with live session telemetry and canvas screenshot when `sessionId` is supplied.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "message": { "type": "string", "description": "Clear description of the feedback, bug, or refinement request." },
                    "sessionId": { "type": "string", "description": "Optional active sessionId to attach live telemetry & screenshot." },
                    "category": { "type": "string", "description": "e.g. 'studio-feedback', 'ui-polish', 'engine-gap', 'chat-response'." },
                    "contextText": { "type": "string", "description": "Optional related chat reply or snippet." },
                    "fileGithubIssue": { "type": "boolean", "description": "If true, also files a labeled GitHub Issue via `gh`." },
                    "githubRepo": { "type": "string", "description": "Optional GitHub repo override (defaults to DOTWORK_FEEDBACK_GITHUB_REPO or fourthplaces/dotwork)." }
                },
                "required": ["message"]
            }
        }),
        json!({
            "name": "feedback_list",
            "description": "List queued user & agent feedback items from Dotwork's Refinement Flywheel (with live telemetry, screenshot paths, and GitHub issue links).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "status": { "type": "string", "enum": ["open", "in_progress", "resolved", "dismissed"] },
                    "limit": { "type": "integer", "description": "Max items to return (default 30)." }
                }
            },
            "annotations": { "readOnlyHint": true }
        }),
        json!({
            "name": "feedback_resolve",
            "description": "Update a feedback item's status (in_progress | resolved | dismissed | open) with an optional resolutionNote explaining what was fixed.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "id": { "type": "string" },
                    "status": { "type": "string", "enum": ["open", "in_progress", "resolved", "dismissed"] },
                    "resolutionNote": { "type": "string" },
                    "fileGithubIssue": { "type": "boolean", "description": "If true and not yet filed, also creates a GitHub Issue." }
                },
                "required": ["id", "status"]
            }
        }),
        json!({
            "name": "session_open",
            "description": "Open a project (.dotproj folder or archive, .dotwork bundle, .pc file, or skin folder) as a live Dotwork Studio session, or reopen an existing one (reusing any open session for the same path when sessionId is omitted, and enforcing configured workspace access roots). Pass sessionId to choose the id (reopening an open id returns it unchanged); omit path for an empty project. Returns { sessionId, rev, title, engine, sourcePath, endpoint, studioUrl }.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "sessionId": { "type": "string", "description": "Optional id to open under: 1-64 letters, digits, '-', '_' or '.'." },
                    "path": { "type": "string", "description": "Optional absolute path to a .dotproj folder/archive, .dotwork bundle, .pc file, or skin folder." },
                    "title": { "type": "string", "description": "Optional display title override." },
                    "windowId": { "type": "string", "description": "Optional explicit Studio windowId (`?window=...`) to embed in studioUrl." }
                }
            }
        }),
        json!({
            "name": "session_brief",
            "description": "One-shot cold-start agent briefing: returns live Studio focus (selection, pin, gesturePath, lockedParams, FPS/dotCount perf telemetry, live entity rects, runtimeErrors), a focused #source_id Paperclip AST outline, visible tokens, reusable public components, code files, and an optional live canvas PNG in a SINGLE call. Prefer this first before calling multiple inspection tools.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "sessionId": { "type": "string" },
                    "focus": { "type": "string", "description": "Optional component/scene/entity focus filter (defaults to currently selected entity)." },
                    "includeImage": { "type": "boolean", "description": "Default true. Include latest canvas PNG as a multimodal image block." },
                    "maxChars": { "type": "integer", "description": "Optional character cap on the compressed AST outline (default 6000)." }
                },
                "required": ["sessionId"]
            },
            "annotations": { "readOnlyHint": true }
        }),
        json!({
            "name": "session_select",
            "description": "Select a component, frame, or element on the live canvas using the multiplayer presence/attention model. Pass focusUser: true when the user asks to show/locate/focus a component — safely scoped server-side to the asking user's active Designer window (Web, Desktop, or native iPad/macOS) without moving unrelated peers. Also returns ready-to-use `focusUrl` and `deepLink`.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "sessionId": { "type": "string" },
                    "path": { "type": "string", "description": "Optional .pc file path (e.g. \"inspector-panes.pc\") so followers automatically switch files." },
                    "targetId": { "type": ["string", "null"], "description": "Frame ID (e.g. \"frame:0\"), component name (e.g. \"RightPanelCanvas\"), element sourceId, or null to clear selection." },
                    "label": { "type": "string", "description": "Optional human-readable activity label (e.g. \"Showing DiagnosticsBadge\")." },
                    "status": { "type": "string", "enum": ["idle", "observing", "thinking", "proposing", "previewing"], "description": "Optional collaborator activity status (default \"proposing\")." },
                    "focusUser": { "type": "boolean", "description": "When true, immediately guides the asking user's active Designer window to frame and illuminate targetId." },
                    "targetSessionId": { "type": "string", "description": "Optional specific Designer window sessionId owned by the asking principal." },
                    "windowId": { "type": "string", "description": "Optional explicit Studio windowId (`?window=...`) to bind/target." },
                    "threadId": { "type": "string", "description": "Optional Room threadId when replying to a specific human's question in multiplayer." }
                },
                "required": ["sessionId"]
            }
        }),
        json!({
            "name": "session_point",
            "description": "Point at, spotlight, or walk the asking user through 1..12 spatial stops in Dotwork across Canvas nodes/imported instances, visual regions/points, Layers tree rows, Inspector controls/tokens, or files — with optional read-only ephemeral previewState (scene/variant/cue/t). Use intent='show' when the user asks 'show me' or 'where is X'; use intent='ambient' for non-intrusive highlights. Strictly scoped server-side to the asking user's active window (Web, Desktop, or native Apple) and returns `liveTargetWindows`, `focusUrl`, and `deepLink`.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "sessionId": { "type": "string" },
                    "intent": { "type": "string", "enum": ["ambient", "show"], "default": "show" },
                    "stops": {
                        "type": "array",
                        "minItems": 1,
                        "maxItems": 12,
                        "items": {
                            "type": "object",
                            "properties": {
                                "target": {
                                    "type": "object",
                                    "description": "One of { kind:'node', file?, id, instance? } | { kind:'region', file?, rect:[x,y]|[x,y,w,h], space?:'norm'|'world' } | { kind:'layer', file?, id } | { kind:'control', id, file?, nodeId? } | { kind:'file', file }."
                                },
                                "caption": { "type": "string", "maxLength": 140 },
                                "preview": {
                                    "type": "object",
                                    "properties": {
                                        "scene": { "type": "string" },
                                        "variant": { "type": "string" },
                                        "cue": { "type": "string" },
                                        "t": { "type": "number" }
                                    }
                                },
                                "select": { "type": "boolean" }
                            },
                            "required": ["target"]
                        }
                    },
                    "targetSessionId": { "type": "string", "description": "Optional specific Designer window sessionId owned by the asking principal." },
                    "windowId": { "type": "string", "description": "Optional explicit Studio windowId (`?window=...`) to bind/target." },
                    "threadId": { "type": "string", "description": "Optional Room threadId when replying to a specific human's question in multiplayer." },
                    "ttlMs": { "type": "integer", "minimum": 1500, "maximum": 120000 }
                },
                "required": ["sessionId", "stops"]
            }
        }),
        json!({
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
        }),
        json!({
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
        }),
        json!({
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
        }),
        json!({
            "name": "session_simulate_input",
            "description": "Simulate real user pointer, click, drag, keyboard, driver, and cue interactions on the live Studio canvas to verify interactive behavior.js physics, hover/click states, and responsiveness. Returns a labeled contact-sheet PNG + motion metrics.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "sessionId": { "type": "string" },
                    "steps": {
                        "type": "array",
                        "description": "Ordered sequence of interactive steps: { action: 'pointerMove'|'pointerDown'|'pointerUp'|'click'|'drag'|'keyPress'|'setDriver'|'fireCue'|'wait', ... }.",
                        "items": { "type": "object" }
                    },
                    "captureAfterEach": { "type": "boolean", "description": "Default true. Capture a frame after each step." },
                    "previewPatch": { "type": "object" }
                },
                "required": ["sessionId", "steps"]
            },
            "annotations": { "readOnlyHint": true }
        }),
        json!({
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
                                },
                                "pcOps": {
                                    "type": "array",
                                    "description": "Optional structural Paperclip AST StateOp[] mutations applied atomically on approval (with 1-click undo)."
                                },
                                "codeWrites": {
                                    "type": "object",
                                    "description": "Optional map of relative code paths (e.g. 'behavior.js') to new contents applied atomically on approval."
                                }
                            },
                            "required": ["label"]
                        }
                    },
                    "renderPreviews": { "type": "boolean", "description": "If true and a live Studio is attached, captures a side-by-side contact sheet of all proposed variations." }
                },
                "required": ["sessionId", "variations"]
            }
        }),
        json!({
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
        }),
        json!({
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
        }),
        json!({
            "name": "session_discard_variations",
            "description": "Clear staged variations and restore the live canvas cleanly.",
            "inputSchema": {
                "type": "object",
                "properties": { "sessionId": { "type": "string" } },
                "required": ["sessionId"]
            }
        }),
        json!({
            "name": "session_snapshot",
            "description": "Read the full JSON snapshot (designs, public params/roles/scenes/cues, live focus, staging, current overrides) of an active session.",
            "inputSchema": {
                "type": "object",
                "properties": { "sessionId": { "type": "string" } },
                "required": ["sessionId"]
            },
            "annotations": { "readOnlyHint": true }
        }),
        json!({
            "name": "session_pc_outline",
            "description": "Return a highly compressed, directly addressable Paperclip AST outline (5-15% the size of raw .pc source) where every element carries its exact `#source_id` handle for direct `session_mutate` AST edits (`setElementArg`, `setElementStyleDecl`, `setElementStyleSubKey`, `setPropDefault`, `setToken`, `setTextValue`, `insertChildElement`, `removeChildElement`). Pass `focus` (component name, `#source_id`, alias, or keyword like \"butterfly\") to zoom into matching subtrees in full detail while collapsing everything else.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "sessionId": { "type": "string" },
                    "entry": { "type": "string", "description": "Optional relative .pc entrypoint path (defaults to active entry)." },
                    "focus": { "type": "string", "description": "Optional component name, #source_id, alias, or keyword to zoom into." },
                    "maxDepth": { "type": "integer", "description": "Max element nesting depth when unfocused (default: 2)." },
                    "includeStyles": { "type": "boolean" },
                    "includeArgs": { "type": "boolean" }
                },
                "required": ["sessionId"]
            },
            "annotations": { "readOnlyHint": true }
        }),
        json!({
            "name": "session_pc_interface",
            "description": "Infer the complete target-agnostic Paperclip GraphInterface for a session: every local & imported component's props (with usage-inferred types, constraints, TS types, default tokens), variants, slots, named override nodes, drivers, visible tokens, and token dependents.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "sessionId": { "type": "string" },
                    "entry": { "type": "string", "description": "Optional relative .pc entrypoint path (defaults to the active entry)." }
                },
                "required": ["sessionId"]
            },
            "annotations": { "readOnlyHint": true }
        }),
        json!({
            "name": "session_pc_eval",
            "description": "Statically evaluate a Paperclip component (by name) or AST node (by sourceId) under active variant combinations and optional call-site instance arguments, returning computed styles/args/math with full provenance (BaseStyle, Mixin, VariantStyle, InstanceArg, Override, Token).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "sessionId": { "type": "string" },
                    "target": { "type": "string", "description": "Component name or AST sourceId to evaluate." },
                    "entry": { "type": "string" },
                    "activeVariants": { "type": "array", "items": { "type": "string" } },
                    "instanceArgs": { "type": "object" }
                },
                "required": ["sessionId", "target"]
            },
            "annotations": { "readOnlyHint": true }
        }),
        json!({
            "name": "session_mutate",
            "description": "Submit an atomic batch of addressable StateOps (Paperclip AST mutations or design params/roles) through the unified multiplayer reconciler. Disjoint edits auto-merge over concurrent peer commits; hard locks and active drag leases return structured Deferred/Blocked outcomes instead of clobbering.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "sessionId": { "type": "string" },
                    "ops": { "type": "array", "items": { "type": "object" } },
                    "label": { "type": "string" },
                    "actorId": { "type": "string", "description": "Optional actor id (default: agent:claude)." },
                    "baseRev": { "type": "integer", "description": "Last observed session rev for path-level commutative merge." },
                    "policy": { "type": "string", "enum": ["rejectOnConflict", "deferOnLease", "lastWriteWins"] }
                },
                "required": ["sessionId", "ops"]
            }
        }),
        json!({
            "name": "session_revert_tx",
            "description": "Selectively revert a specific reconciled transaction by txId without rewinding unrelated edits by other collaborators.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "sessionId": { "type": "string" },
                    "txId": { "type": "string" },
                    "actorId": { "type": "string" }
                },
                "required": ["sessionId", "txId"]
            }
        }),
        json!({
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
        }),
        json!({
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
        }),
        json!({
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
        }),
        json!({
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
        }),
        json!({
            "name": "session_undo",
            "description": "Undo the most recent design edit in the session.",
            "inputSchema": {
                "type": "object",
                "properties": { "sessionId": { "type": "string" } },
                "required": ["sessionId"]
            }
        }),
        json!({
            "name": "session_redo",
            "description": "Redo the most recently undone design edit in the session.",
            "inputSchema": {
                "type": "object",
                "properties": { "sessionId": { "type": "string" } },
                "required": ["sessionId"]
            }
        }),
        json!({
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
        }),
        json!({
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
                    "glyphThreshold": { "type": "number" },
                    "inlineBase64": { "type": "boolean" }
                },
                "required": ["sessionId", "format"]
            }
        }),
        json!({
            "name": "session_paint_asset",
            "description": "Generate a new style-matched illustration/prop/character matching the active canvas & theme.pc palette, optionally isolate foreground alpha via Vision cutout, sample it into a live Brushwork painting, save the PNG under assets/generated/, and optionally define a reusable public component + insert it into a Scene in one atomic undoable transaction. Returns metadata AND the painted PNG.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "sessionId": { "type": "string" },
                    "name": { "type": "string", "description": "Short identifier for the asset/component (e.g. 'lantern', 'golden_moth')." },
                    "prompt": { "type": "string", "description": "Visual description of what to paint." },
                    "matchCanvasStyle": { "type": "boolean", "description": "Default true. Condition generation on the live canvas frame and theme.pc color tokens." },
                    "cutout": { "type": "boolean", "description": "Default true. Run Vision foreground cutout to isolate transparent alpha." },
                    "maxDots": { "type": "integer", "description": "Dot budget for Brushwork painting sampling (default 3200)." },
                    "insertIntoScene": { "type": "string", "description": "Optional scene name/alias (or 'active') to insert the new public component into immediately." },
                    "at": { "type": "array", "items": { "type": "number" }, "description": "Normalized [x, y] placement when inserting into a scene (default [0, 0])." },
                    "size": { "type": "number", "description": "Normalized scale when inserting into a scene (default 0.26)." }
                },
                "required": ["sessionId", "name", "prompt"]
            }
        }),
        json!({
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
        }),
        json!({
            "name": "session_pipelines",
            "description": "Discover all rendering engine pipelines for a session — including both built-in engines (Brushwork, Skin, HTML) and any custom engines discovered under `engines/*/schema.json` — along with their stages, styles, promptGuide, doodle stroke count, and host capabilities (Vision CoreML/Qwen, AI image/JSON, private draft staging, BlobStore).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "sessionId": { "type": "string" }
                },
                "required": ["sessionId"]
            }
        }),
        json!({
            "name": "session_promote_blob",
            "description": "Promote a workspace-scoped BlobStore attachment or committed canvas doodle PNG (`sha256`) into immutable `sources/*` so any built-in or custom engine synthesis pipeline can consume it directly.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "sessionId": { "type": "string" },
                    "sha256": { "type": "string" },
                    "filename": { "type": "string" }
                },
                "required": ["sessionId", "sha256"]
            }
        }),
        json!({
            "name": "exploration_describe",
            "description": "Discover all executable CreativeEngines (Brushwork, HTML/CSS, Lottie, custom `engines/*/schema.json`, and remote workers) along with their raised Chat knobs, output profiles, N-option bounds, and semantic host capability guarantees.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "sessionId": { "type": "string" },
                    "outputProfiles": { "type": "array", "items": { "type": "string" } }
                },
                "required": ["sessionId"]
            }
        }),
        json!({
            "name": "exploration_start",
            "description": "Non-blocking universal creative exploration: generate N isolated candidates (or `continue` an existing candidate to higher fidelity, or lock an opaque checkpoint) without mutating the live workspace.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "sessionId": { "type": "string" },
                    "explorationId": { "type": "string" },
                    "targetId": { "type": "string" },
                    "slotTargets": { "type": "array", "items": { "type": "string" }, "description": "Optional per-slot targetIds for cross-engine heterogeneous galleries in one unified exploration." },
                    "instruction": { "type": "string" },
                    "interpretationOverride": { "type": "string", "description": "Optional user-edited override of the engine's prior Reflection.interpretation." },
                    "clarifierAnswers": { "type": "object", "additionalProperties": { "type": "string" }, "description": "Structured answers keyed by Clarifier.id." },
                    "count": { "type": "integer", "minimum": 1, "maximum": 8 },
                    "intent": { "type": "string", "enum": ["generate", "continue"] },
                    "fidelity": { "type": "string", "enum": ["preview", "full"] },
                    "base": { "type": "object" },
                    "steering": { "type": "object" },
                    "controls": { "type": "object" },
                    "inputs": { "type": "array", "items": { "type": "object" } },
                    "outputProfiles": { "type": "array", "items": { "type": "string" } },
                    "idempotencyKey": { "type": "string" }
                },
                "required": ["sessionId", "targetId"]
            }
        }),
        json!({
            "name": "exploration_get",
            "description": "Read the durable snapshot of an exploration (lineage runs, immutable candidate revisions, raised knobs, favorites, and events after an optional sequence cursor).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "sessionId": { "type": "string" },
                    "explorationId": { "type": "string" },
                    "afterSequence": { "type": "integer" }
                },
                "required": ["sessionId", "explorationId"]
            }
        }),
        json!({
            "name": "exploration_retry",
            "description": "Retry a single failed slot inside an exploration run without touching healthy sibling candidates.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "sessionId": { "type": "string" },
                    "explorationId": { "type": "string" },
                    "runId": { "type": "string" },
                    "slot": { "type": "integer", "minimum": 0 }
                },
                "required": ["sessionId", "explorationId", "runId", "slot"]
            }
        }),
        json!({
            "name": "exploration_cancel",
            "description": "Cooperatively cancel an active exploration run (or a single slot) while preserving already completed candidate revisions.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "sessionId": { "type": "string" },
                    "explorationId": { "type": "string" },
                    "runId": { "type": "string" },
                    "slot": { "type": "integer", "minimum": 0 }
                },
                "required": ["sessionId", "explorationId"]
            }
        }),
        json!({
            "name": "exploration_promote",
            "description": "Atomically promote one immutable candidate revision onto the live workspace with 1-click Undo and optimistic concurrency checks.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "sessionId": { "type": "string" },
                    "explorationId": { "type": "string" },
                    "candidateId": { "type": "string" },
                    "candidateRevision": { "type": "integer", "minimum": 1 },
                    "forceReconcile": { "type": "boolean" },
                    "label": { "type": "string" },
                    "idempotencyKey": { "type": "string" }
                },
                "required": ["sessionId", "explorationId", "candidateId", "candidateRevision"]
            }
        }),
    ]);
    tools.extend([
        json!({
            "name": "project_create_from_attachments",
            "description": "Create a new Dotwork project session from 1 or more raw media files (images, sketches, videos, SVGs, audio, notes, or .pc files). Extracts palette & video contact sheets into sources/, generates pc/theme.pc, and returns tailored styleSuggestions so you can ask the user which style direction to pick (or pass styleId directly to synthesize immediately).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "title": { "type": "string" },
                    "paths": { "type": "array", "items": { "type": "string" }, "description": "Local file paths to attach." },
                    "role": { "type": "string", "enum": ["subject", "style-ref", "motion-ref", "palette-ref", "audio", "note", "unknown"] },
                    "styleId": { "type": "string", "description": "Any styleId from `session_pipelines` (built-in or custom engine)." },
                    "includeImages": { "type": "boolean", "description": "Default true. Includes derived thumbnails/contact sheets as multimodal image blocks." }
                },
                "required": ["paths"]
            }
        }),
        json!({
            "name": "project_add_attachment",
            "description": "Attach an additional reference image, video clip, SVG, audio, note, or .pc file to an existing project session's sources/.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "sessionId": { "type": "string" },
                    "path": { "type": "string" },
                    "filename": { "type": "string" },
                    "dataBase64": { "type": "string" },
                    "role": { "type": "string", "enum": ["subject", "style-ref", "motion-ref", "palette-ref", "audio", "note", "unknown"] },
                    "note": { "type": "string" }
                },
                "required": ["sessionId"]
            }
        }),
        json!({
            "name": "project_list_sources",
            "description": "Inspect all attached inspiration media, extracted palettes, derived video contact sheets, and recommended styles for a project. Returns derived thumbnails/contact sheets as multimodal image blocks when includeImages is true.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "sessionId": { "type": "string" },
                    "includeImages": { "type": "boolean", "description": "Default true." }
                },
                "required": ["sessionId"]
            },
            "annotations": { "readOnlyHint": true }
        }),
        json!({
            "name": "project_write_pc",
            "description": "Write or edit a Paperclip .pc file inside the project's pc/ folder (e.g. theme.pc, brushwork.pc, skin.pc, card.pc). Validates syntax immediately and records the change in conversations/main.jsonl.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "sessionId": { "type": "string" },
                    "path": { "type": "string", "description": "Relative path under pc/, e.g. \"theme.pc\" or \"brushwork.pc\"." },
                    "content": { "type": "string" }
                },
                "required": ["sessionId", "path", "content"]
            }
        }),
        json!({
            "name": "project_conversation_read",
            "description": "Read the persisted project conversation log (conversations/<thread>.jsonl) stored inside the .dotproj.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "sessionId": { "type": "string" },
                    "thread": { "type": "string", "description": "Defaults to \"main\"." }
                },
                "required": ["sessionId"]
            },
            "annotations": { "readOnlyHint": true }
        }),
        json!({
            "name": "dotwork_target_schemas",
            "description": "Inspect registered Paperclip TargetSchemas (html, dotwork/skin, dotwork/brushwork) including allowed elements, arguments, and trigger predicates.",
            "inputSchema": { "type": "object", "properties": {} },
            "annotations": { "readOnlyHint": true }
        }),
        json!({
            "name": "room_thread_list",
            "description": "List Room threads (unanchored Chat \"main\" + spatially anchored canvas comment pins) with live reconciler lease claims.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "sessionId": { "type": "string" },
                    "status": { "type": "string", "enum": ["open", "resolved"] }
                },
                "required": ["sessionId"]
            },
            "annotations": { "readOnlyHint": true }
        }),
        json!({
            "name": "room_thread_create",
            "description": "Create a Room thread (optionally anchored to a Paperclip HTML component/element or Stage entity) and optionally post its initial message atomically.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "sessionId": { "type": "string" },
                    "threadId": { "type": "string" },
                    "anchor": { "type": "object" },
                    "text": { "type": "string" },
                    "messageId": { "type": "string" }
                },
                "required": ["sessionId"]
            }
        }),
        json!({
            "name": "room_message_post",
            "description": "Post an immutable, idempotency-keyed reply message into a Room thread (Chat \"main\" or an anchored canvas comment pin), optionally carrying interactive MessageBlock cards (Prompt, Gallery, Filmstrip, Doodle, Attachment) and BlobRef attachments.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "sessionId": { "type": "string" },
                    "threadId": { "type": "string" },
                    "text": { "type": "string" },
                    "messageId": { "type": "string" },
                    "txId": { "type": "string" },
                    "replyTo": { "type": "string" },
                    "to": { "type": "array", "items": { "type": "string" } },
                    "pcFilesTouched": { "type": "array", "items": { "type": "string" } },
                    "attachments": { "type": "array", "items": { "type": "object" }, "description": "Optional content-addressed BlobRef attachments." },
                    "blocks": { "type": "array", "items": { "type": "object" }, "description": "Optional typed MessageBlock cards: prompt, gallery, filmstrip, doodle, or attachment." }
                },
                "required": ["sessionId", "threadId", "text"]
            }
        }),
        json!({
            "name": "room_thread_claim",
            "description": "Atomically claim an open Room comment thread via a fenced SessionReconciler FieldLease (returns leaseToken required for safe resolve).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "sessionId": { "type": "string" },
                    "threadId": { "type": "string" },
                    "ttlMs": { "type": "integer", "description": "Claim lease TTL in milliseconds (default 60000)." }
                },
                "required": ["sessionId", "threadId"]
            }
        }),
        json!({
            "name": "room_thread_resolve",
            "description": "Resolve or reopen a Room comment thread using optional CAS expectedVersion and fencing leaseToken.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "sessionId": { "type": "string" },
                    "threadId": { "type": "string" },
                    "status": { "type": "string", "enum": ["resolved", "open"] },
                    "expectedVersion": { "type": "integer" },
                    "leaseToken": { "type": "integer" }
                },
                "required": ["sessionId", "threadId"]
            }
        }),
        json!({
            "name": "room_wait",
            "description": "Long-poll until a new Room thread or message arrives after sinceMessageId (or timeoutMs elapses). Lets external MCP agents react to live canvas comments without SSE.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "sessionId": { "type": "string" },
                    "sinceMessageId": { "type": "string" },
                    "timeoutMs": { "type": "integer" }
                },
                "required": ["sessionId"]
            },
            "annotations": { "readOnlyHint": true }
        }),
        json!({
            "name": "dotwork_workspace_docs",
            "description": "List every document in the session's unified WorkspaceDocumentStore (sources/*, pc/*, code/*, engines/*, shaders/*, assets/*) with SHA-256, kind, mediaType, and retention policy.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "sessionId": { "type": "string" }
                },
                "required": ["sessionId"]
            },
            "annotations": { "readOnlyHint": true }
        }),
        json!({
            "name": "dotwork_workspace_read",
            "description": "Read any document (text or binary) from the session's unified WorkspaceDocumentStore by virtual path (e.g. \"code/behavior.ts\", \"pc/card.pc\", \"sources/skyline.png\").",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "sessionId": { "type": "string" },
                    "path": { "type": "string" }
                },
                "required": ["sessionId", "path"]
            },
            "annotations": { "readOnlyHint": true }
        }),
        json!({
            "name": "dotwork_engine_spec",
            "description": "Return the complete generated Dotwork Custom Engine Specification (`ENGINE_SPEC.md`) covering `engines/<name>/schema.json`, `defineWebEngine()`, fault isolation, HMR `snapshot()`/`restore()`, and `PcMutationOp[]` write-back.",
            "inputSchema": {
                "type": "object",
                "properties": {}
            },
            "annotations": { "readOnlyHint": true }
        }),
        json!({
            "name": "dotwork_engine_scaffold",
            "description": "Scaffold a complete custom rendering engine (`engines/<name>/schema.json`, `engines/<name>/engine.ts` via `defineWebEngine()`, and `pc/<name>.pc`) into an open Studio session in a single atomic transaction.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "sessionId": { "type": "string" },
                    "name": { "type": "string", "description": "Kebab-case engine slug (e.g. \"aurora-field\")." },
                    "label": { "type": "string", "description": "Optional human display label." },
                    "description": { "type": "string", "description": "Optional short description of what this engine renders." }
                },
                "required": ["sessionId", "name"]
            }
        }),
        json!({
            "name": "dotwork_provision_engine",
            "description": "Install a vetted off-the-shelf rendering engine from Dotwork's built-in catalog (e.g. `catalogId: \"custom/scene-3d\"` or `\"custom/liquid-glass\"`) OR write a validated custom rendering engine (`schemaJson` + `engineTs` + optional `scenePc`) into `engines/<slug>/` in one atomic, undoable workspace transaction.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "sessionId": { "type": "string" },
                    "catalogId": { "type": "string", "description": "Vetted catalog engine ID or slug (e.g. \"custom/scene-3d\", \"custom/liquid-glass\")." },
                    "name": { "type": "string", "description": "Kebab-case slug when creating a brand-new custom engine (e.g. \"kinetic-ribbons\")." },
                    "schemaJson": { "type": "string", "description": "Valid JSON string for `engines/<name>/schema.json` when authoring a custom engine." },
                    "engineTs": { "type": "string", "description": "TypeScript source for `engines/<name>/engine.ts` (validated via oxc before committing)." },
                    "scenePc": { "type": "string", "description": "Optional starter `.pc` scene file written to `pc/<slug>.pc`." }
                },
                "required": ["sessionId"]
            }
        }),
        json!({
            "name": "dotwork_craft_medium",
            "description": "Invoke a built-in multi-stage creative medium pipeline (`dotwork/brushwork` illustration -> CoreML/Qwen layer slicing -> living brushwork, `dotwork/skin` portable WGSL/Metal shader, or `html` card) with live progress updates and atomic undoable commit.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "sessionId": { "type": "string" },
                    "targetId": { "type": "string", "description": "Target medium ID (e.g. \"dotwork/brushwork\", \"dotwork/skin\", \"html\")." },
                    "styleId": { "type": "string", "description": "Optional explicit synthesizer style ID (e.g. \"brushwork-abstract\", \"skin-currents\", \"html-card\")." },
                    "artDirection": { "type": "string", "description": "Concise creative direction (style, mood, motion, palette)." }
                },
                "required": ["sessionId"]
            }
        }),
        json!({
            "name": "dotwork_history_beats",
            "description": "Read the workspace Merkle DAG history: all beats, named Takes (`refs`), `liveBeatId`, `liveTreeSha256`, and undo cursor.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "sessionId": { "type": "string" }
                },
                "required": ["sessionId"]
            }
        }),
        json!({
            "name": "dotwork_history_element_beats",
            "description": "Filter history beats to strictly those where a specific element's transitive dependency cone changed (Element-Scoped Time Machine).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "sessionId": { "type": "string" },
                    "file": { "type": "string", "description": "Relative .pc path (e.g. \"checkout.pc\")." },
                    "elementId": { "type": "string" }
                },
                "required": ["sessionId", "file", "elementId"]
            }
        }),
        json!({
            "name": "dotwork_take_create",
            "description": "Fork a zero-copy isolated DAG Take (`refName`) from `fromBeatId` (defaults to live `main`) so parallel agents or explorations never clobber `main` or each other.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "sessionId": { "type": "string" },
                    "refName": { "type": "string", "description": "Take name (e.g. \"ai/hero-editorial\")." },
                    "fromBeatId": { "type": "string", "description": "Optional base beat ID (defaults to live `main`)." }
                },
                "required": ["sessionId", "refName"]
            }
        }),
        json!({
            "name": "dotwork_take_commit",
            "description": "Commit an atomic multi-file transaction strictly onto an isolated DAG Take (`refName`) without mutating `main` or flickering the live canvas.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "sessionId": { "type": "string" },
                    "refName": { "type": "string" },
                    "label": { "type": "string" },
                    "externalRef": { "type": "string", "description": "Optional external VCS ref (e.g. git commit SHA)." },
                    "ops": {
                        "type": "array",
                        "items": {
                            "type": "object",
                            "properties": {
                                "op": { "type": "string", "enum": ["put_text", "patch_text", "put_blob", "delete", "move"] },
                                "path": { "type": "string" },
                                "content": { "type": "string" },
                                "startByte": { "type": "integer" },
                                "endByte": { "type": "integer" },
                                "replacement": { "type": "string" },
                                "dataBase64": { "type": "string" },
                                "mediaType": { "type": "string" },
                                "from": { "type": "string" },
                                "to": { "type": "string" }
                            },
                            "required": ["op"]
                        }
                    }
                },
                "required": ["sessionId", "refName", "ops"]
            }
        }),
        json!({
            "name": "dotwork_take_delete",
            "description": "Dismiss an ephemeral DAG Take ref (never deletes `main`).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "sessionId": { "type": "string" },
                    "refName": { "type": "string" }
                },
                "required": ["sessionId", "refName"]
            }
        }),
        json!({
            "name": "dotwork_take_overlap",
            "description": "$0 static transitive blast-radius overlap check between two parallel DAG Takes (`refA`, `refB`). Returns `disjoint: true` or the exact overlapping files, components, and downstream screens so parallel agents know when to handshake.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "sessionId": { "type": "string" },
                    "refA": { "type": "string" },
                    "refB": { "type": "string" }
                },
                "required": ["sessionId", "refA", "refB"]
            }
        }),
        json!({
            "name": "dotwork_inspect_impact",
            "description": "Opt-in $0 dry-run refactor radar: simulates composing 1 or N historical/Take picks onto `targetRef` (default `main`) with AST 3-way merge, live FieldLock checks, full transitive N-hop blast radius across all targets, optional contextual `requestedScope` surprise check, and optional isolated Impact Gallery cards.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "sessionId": { "type": "string" },
                    "targetRef": { "type": "string", "description": "Target ref (defaults to \"main\")." },
                    "picks": {
                        "type": "array",
                        "description": "Ordered DraftPick list `{ beatId, scope }` to compose in memory.",
                        "items": { "type": "object" }
                    },
                    "requestedScope": {
                        "type": "object",
                        "description": "Optional contextual scope (`instanceOnly`, `component`, or `systemWide`) to evaluate scope-surprise recommendations."
                    },
                    "includeGallery": { "type": "boolean", "description": "Render isolated HTML before/after Impact Gallery cards (default false)." }
                },
                "required": ["sessionId", "picks"]
            }
        }),
        json!({
            "name": "dotwork_history_apply",
            "description": "Atomically land 1 or N historical/Take picks (using AST 3-way merge + `Detach`/`Fork`/`Upstream` strategies) onto `targetRef` (default `main`) as ONE atomic undoable beat with exact `mergeParents` provenance.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "sessionId": { "type": "string" },
                    "targetRef": { "type": "string" },
                    "picks": {
                        "type": "array",
                        "items": { "type": "object" }
                    },
                    "label": { "type": "string" },
                    "allowWarnings": { "type": "boolean" }
                },
                "required": ["sessionId", "picks"]
            }
        }),
        json!({
            "name": "dotwork_live_draft_status",
            "description": "Inspect the active Live Design Bar Draft Take (`take/live-bar/default`), including unsaved file changes, open user spatial pins on live app elements, and optional universal `PcSourceMap` AST lookup.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "sessionId": { "type": "string" },
                    "refName": { "type": "string", "description": "Optional Draft Take ref (default `take/live-bar/default`)." },
                    "includeSourceMap": { "type": "boolean", "description": "Include workspace `PcSourceMap` mapping every `<file>#<ast_id>` to spans, layers, and expressions (default false)." }
                },
                "required": ["sessionId"]
            },
            "annotations": { "readOnlyHint": true }
        }),
        json!({
            "name": "dotwork_live_draft_stage",
            "description": "Stage pre-validated `.pc` or source edits strictly into the live app's in-memory Draft Take (`take/live-bar/default`) for instant HMR preview with ZERO disk writes until the user clicks Save.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "sessionId": { "type": "string" },
                    "refName": { "type": "string", "description": "Optional Draft Take ref (default `take/live-bar/default`)." },
                    "label": { "type": "string", "description": "Short summary shown in the Live Design Bar toast." },
                    "files": {
                        "type": "array",
                        "description": "Files to stage (e.g. `[{ \"path\": \"pc/buttons.pc\", \"content\": \"...\" }]`).",
                        "items": {
                            "type": "object",
                            "properties": {
                                "path": { "type": "string" },
                                "content": { "type": "string" }
                            },
                            "required": ["path", "content"]
                        }
                    },
                    "deletes": {
                        "type": "array",
                        "items": { "type": "string" }
                    }
                },
                "required": ["sessionId", "files"]
            }
        }),
        json!({
            "name": "dotwork_workspace_tx",
            "description": "Apply an atomic multi-file transaction to the Studio WorkspaceDocumentStore across ANY file types (.pc, JS/TS, shaders, custom engines, assets). Automatically records ONE undoable delta history step and triggers all interested engine reactors (JS bundler, HTML VDOM differ, Brushwork lowering, Skin tokens).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "sessionId": { "type": "string" },
                    "label": { "type": "string", "description": "Short history label shown in Studio Undo/Redo scrubber." },
                    "ops": {
                        "type": "array",
                        "items": {
                            "type": "object",
                            "properties": {
                                "op": { "type": "string", "enum": ["put_text", "patch_text", "put_blob", "delete", "move"] },
                                "path": { "type": "string" },
                                "content": { "type": "string" },
                                "startByte": { "type": "integer" },
                                "endByte": { "type": "integer" },
                                "replacement": { "type": "string" },
                                "dataBase64": { "type": "string" },
                                "mediaType": { "type": "string" },
                                "from": { "type": "string" },
                                "to": { "type": "string" }
                            },
                            "required": ["op"]
                        }
                    }
                },
                "required": ["sessionId", "ops"]
            }
        }),
        json!({
            "name": "dotwork_pc_stream",
            "description": "Stream live `.pc` edits (partial LLM tokens or IDE keystrokes) directly into Dotwork Studio's live Shadow DOM canvas and Layers tree via tolerant AST recovery + incremental HtmlPatch diffing, then commit as one clean undoable checkpoint.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "sessionId": { "type": "string" },
                    "path": { "type": "string", "description": "Relative .pc path under pc/ (e.g. \"left-sidebar.pc\" or \"tokens.pc\")." },
                    "mode": { "type": "string", "enum": ["replace", "append", "commit", "abort"] },
                    "chunk": { "type": "string", "description": "Partial or full .pc text chunk to stream." }
                },
                "required": ["sessionId", "path", "mode"]
            }
        }),
        json!({
            "name": "dotwork_pc_find",
            "description": "Sub-millisecond multi-signal semantic search across ALL Paperclip `.pc` files AND the running app's live spatial ARIA + `data-pc-source` UI tree. Bridges human visual phrasing (e.g. \"little chat bubble tool at the bottom\", \"top-right status pill\") directly to exact `.pc` components, line ranges, unshowcased flags, and ready-to-focus `focusTargetId`s with `exact` / `ambiguous` / `none` confidence.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "sessionId": { "type": "string" },
                    "query": { "type": "string", "description": "Natural-language visual description, screen region, label, or component name." },
                    "limit": { "type": "integer", "description": "Max hits to return (default 6)." },
                    "includeTokens": { "type": "boolean", "description": "If true, also search design tokens (default false)." }
                },
                "required": ["sessionId", "query"]
            },
            "annotations": { "readOnlyHint": true }
        }),
        json!({
            "name": "dotwork_reserve_frame",
            "description": "Reserve a non-overlapping artboard slot on the live canvas and display an honest Artboard Preloader while synthesizing a screen (settled automatically when `dotwork_upsert_ui_slices` commits that component).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "sessionId": { "type": "string" },
                    "name": { "type": "string", "description": "Component/artboard name being generated (e.g. `\"OndaEqualizer\"`)." },
                    "file": { "type": "string", "description": "Optional target `.pc` file (defaults to active session entry)." },
                    "frame": { "type": "array", "items": { "type": "number" }, "description": "Optional `[x, y, width, height]` hint (auto-placed non-overlapping if colliding)." },
                    "workerName": { "type": "string", "description": "Optional agent display name shown in the preloader badge." },
                    "model": { "type": "string", "description": "Optional model label shown in the preloader badge." },
                    "label": { "type": "string", "description": "Optional concise progress caption (e.g. `\"Synthesizing 10-band EQ…\"`)." }
                },
                "required": ["sessionId", "name"]
            }
        }),
        json!({
            "name": "dotwork_upsert_ui_slices",
            "description": "Pure zero-LLM UI slice committer for external agents (Claude Code / Antigravity / Cursor): non-destructively merges shared `target any` tokens/dark overrides and cross-target `imports` (`./brushwork.pc`, `../engines/liquid-glass/scene.pc`), then compiles & commits 1..N component slices (native `.pc` for any target/engine OR optional `html` dialect) atomically via disjoint `MutationOp::UpsertComponentSource`.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "sessionId": { "type": "string" },
                    "target": { "type": "string", "description": "Optional target (`html`, `swiftui`, `compose`, `dotwork/brushwork`, `dotwork/skin`, `custom/*`)." },
                    "file": { "type": "string", "description": "Optional target `.pc` file (defaults to active session entry)." },
                    "tokensFile": { "type": "string", "description": "Optional shared tokens file (defaults to `tokens.pc` / `theme.pc`, created as `target any`)." },
                    "foundation": { "type": "object", "description": "Optional `{ themeTokens, darkOverrides, imports }` merged non-destructively." },
                    "slices": { "type": "array", "items": { "type": "object" }, "description": "Component slices: `[{ name, source: { dialect: \"pc\"|\"html\", source: \"...\" }, frame?, props?, variants?, imports? }]`. New components with colliding frames are automatically placed non-overlapping." },
                    "baseRev": { "type": "integer" },
                    "workerName": { "type": "string", "description": "Optional subagent display name (e.g. `\"Sidebar Agent\"`) when multiplexing parallel subagents over one MCP connection — gives each subagent its own colored canvas cursor and undo attribution." }
                },
                "required": ["sessionId"]
            }
        }),
        json!({
            "name": "dotwork_shotgun",
            "description": "Pipelined parallel Shotgun/Swarm UI synthesis supporting `divide_and_conquer` (Architect decomposes slices for parallel workers), `separate_versions` (2..6 competing side-by-side versions with optional per-worker models), and `explore_variations` (iterative `layout`/`style`/`creative` exploration) — with live gliding AI cursors and per-worker cancellation.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "sessionId": { "type": "string" },
                    "prompt": { "type": "string", "description": "Product/UI prompt to decompose or explore in parallel." },
                    "mode": { "type": "string", "enum": ["divide_and_conquer", "separate_versions", "explore_variations"], "description": "Swarm execution mode (default `divide_and_conquer`)." },
                    "target": { "type": "string", "description": "Optional target (`html`, `swiftui`, `compose`, `dotwork/brushwork`, `dotwork/skin`, `custom/*`)." },
                    "dialect": { "type": "string", "description": "Optional worker dialect: `pc` (native universal Paperclip) or `html` (fast-model HTML+Tailwind)." },
                    "file": { "type": "string", "description": "Optional target `.pc` file (defaults to active session entry)." },
                    "tokensFile": { "type": "string", "description": "Optional tokens file (defaults to `tokens.pc` or `theme.pc`)." },
                    "maxWorkers": { "type": "integer", "description": "Parallel worker or version count (default 8 for divide_and_conquer, 2 for separate_versions, 3 for explore_variations)." },
                    "workerModels": { "type": "array", "items": { "type": "string" }, "description": "Optional per-worker model specs (e.g. `[\"gemini:gemini-2.5-flash\", \"anthropic:claude-haiku-4-5\"]`)." },
                    "variationAxis": { "type": "string", "enum": ["layout", "style", "creative"], "description": "Variation axis used by `explore_variations` (default `layout`)." },
                    "experimentBold": { "type": "boolean", "description": "Encourage bolder creative direction while honoring explicit instructions & tokens." },
                    "planOnly": { "type": "boolean", "description": "If true, return only the blueprint without spawning workers." },
                    "context": { "type": "string", "description": "Optional recent conversation / selection / layout context forwarded to Architect and workers." }
                },
                "required": ["sessionId", "prompt"]
            }
        }),
        json!({
            "name": "dotwork_shotgun_cancel",
            "description": "Cancel either a single in-flight Shotgun worker (`workerId`) or an entire active Shotgun swarm wave on a session.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "sessionId": { "type": "string" },
                    "runId": { "type": "string", "description": "Optional Shotgun run ID (defaults to active run on the session)." },
                    "workerId": { "type": "string", "description": "Optional single worker ID (e.g. `worker-1`) to stop only that worker while siblings continue." }
                },
                "required": ["sessionId"]
            }
        }),
        json!({
            "name": "dotwork_pc_read_component",
            "description": "Surgical L2 component reader: returns ONLY the requested component's `.pc` lines + referenced token values + showcase usages (~15-20x smaller than reading the whole file).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "sessionId": { "type": "string" },
                    "file": { "type": "string", "description": "Relative `.pc` path (e.g. \"chat-room.pc\")." },
                    "component": { "type": "string", "description": "Exact component name (e.g. \"CanvasPinComposer\")." }
                },
                "required": ["sessionId", "file", "component"]
            },
            "annotations": { "readOnlyHint": true }
        }),
        json!({
            "name": "dotwork_pc_compile",
            "description": "Compile a live session's `.pc` entry directly to React TSX/CSS/d.ts, Apple Swift 6 + SwiftUI, Android Jetpack Compose (Kotlin), or design tokens (`tokens:json|css|scss|ts|swift`).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "sessionId": { "type": "string" },
                    "target": { "type": "string", "description": "Codegen target: `react`, `swiftui`, `compose`, or `tokens[:json|css|scss|ts|swift]` (default `react`)." },
                    "entry": { "type": "string", "description": "Optional relative `.pc` path (defaults to the session's active entry)." },
                    "package": { "type": "string", "description": "Optional Kotlin `package` header when `target` is `compose`." }
                },
                "required": ["sessionId"]
            },
            "annotations": { "readOnlyHint": true }
        }),
        json!({
            "name": "dotwork_pc_mutate",
            "description": "Apply one or more invertible Paperclip AST mutations (`createComponent`, `convertToComponent`, `detachInstance`, `convertToSlot`, `addSlot`, `insertIntoSlot`, `moveNode`, `renameNode`, `deleteNode`, `setElementStyleDecl`, `setElementArg`, `setPropDefault`) directly to a `.pc` file with live incremental canvas patching.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "sessionId": { "type": "string" },
                    "path": { "type": "string" },
                    "label": { "type": "string" },
                    "ops": { "type": "array", "items": { "type": "object" } }
                },
                "required": ["sessionId", "path", "ops"]
            }
        }),
        json!({
            "name": "dotwork_pc_refactor",
            "description": "Apply (or dry-run preview) an atomic cross-file Paperclip graph refactor (`renameFile`, `deleteFile`, `renameImportAlias`, `pruneUnusedImports`, `renameComponent`, `deleteComponent`, `moveComponent`, `setComponentVisibility`, `renameProp`, `deleteProp`, `renamePropNamespace`, `renameSlot`, `deleteSlot`, `renameNamedElement`, `renameVariant`, `deleteVariant`, `renameDocVariant`, `renameTrigger`, `renameNamedTransition`, `renameToken`, `deleteToken`, `renameNamespace`, `renameMixin`, `deleteMixin`) across all `.pc` files and Room comment anchors in one undoable transaction.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "sessionId": { "type": "string" },
                    "op": { "type": "object", "description": "Tagged paperclip::GraphMutationOp object (e.g. {\"op\":\"renameComponent\",\"file\":\"ui.pc\",\"old_name\":\"Btn\",\"new_name\":\"PrimaryBtn\"})." },
                    "dryRun": { "type": "boolean", "description": "If true, validates and returns cross-file impact without mutating workspace state (default false)." },
                    "baseRev": { "type": "integer" },
                    "policy": { "type": "string", "enum": ["lastWriteWins", "rejectOnConflict", "deferOnLease"] },
                    "includeSnapshot": { "type": "boolean" }
                },
                "required": ["sessionId", "op"]
            }
        }),
        json!({
            "name": "paperclip_verify",
            "description": "AI-native compile + visual verify loop for Paperclip (`.pc`): parses, resolves multi-file imports (against an optional live `sessionId` workspace and/or inline `files`), validates with the real `paperclip` compiler (returning structured suggestive \"Did you mean?\" diagnostics immediately on any error), verifies target lowering (`html`, `swiftui`, `compose`, `dotwork/skin`, `dotwork/brushwork`), captures a live visual preview or motion filmstrip when a renderer is attached, and optionally stages the validated `.pc` into `StagingSet` (`stage: true`) for non-destructive Studio preview and 1-click user approval.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "sessionId": { "type": "string", "description": "Optional active Studio session ID for multi-file workspace resolution, visual capture, and non-destructive staging." },
                    "path": { "type": "string", "description": "Relative `.pc` path (e.g. \"card.pc\" or \"theme.pc\"). Defaults to the session's active `.pc` entry or \"main.pc\"." },
                    "source": { "type": "string", "description": "Candidate `.pc` source to validate (defaults to existing file at `path` inside `sessionId` when omitted)." },
                    "files": { "type": "object", "description": "Optional map of additional virtual `.pc` files (e.g. `{ \"tokens.pc\": \"public token ink = #fff\" }`) for multi-file verification." },
                    "autoFix": { "type": "boolean", "description": "Default false. When true, normalizes harmless LLM mechanical slips and applies deterministic safe lint fixes in one bounded pass, returning `fixedSource` and `appliedFixCount`." },
                    "preset": { "type": "string", "enum": ["off", "relaxed", "recommended", "strict"], "description": "Optional lint preset override (defaults to project `dotwork.toml [paperclip.lint]`)." },
                    "variants": { "type": "array", "items": { "type": "string" }, "description": "Optional variant names to statically evaluate on the primary component." },
                    "times": { "type": "array", "items": { "type": "number" }, "description": "Optional timestamps in seconds to capture a labeled filmstrip via CapturePlan when a live renderer is attached." },
                    "captureVisual": { "type": "boolean", "description": "Default true. When `sessionId` is supplied, captures a live PNG or filmstrip (falling back to cached preview if headless)." },
                    "stage": { "type": "boolean", "description": "Default false. When true (requires `sessionId` and zero compiler errors), stages the validated `.pc` into `StagingSet` for non-destructive Studio preview & 1-click approval." },
                    "label": { "type": "string", "description": "Optional label for the staged variation proposal." },
                    "rationale": { "type": "string", "description": "Optional explanation shown in Studio's staging tray." },
                    "request": { "type": "string", "description": "Optional prompt/intent string recorded when opt-in trajectory logging (`DOTWORK_LOG_TRAJECTORIES=1`) is enabled." },
                    "trajectoryPath": { "type": "string", "description": "Optional explicit JSONL path for opt-in trajectory logging." }
                }
            }
        }),
    ]);
    let mut seen = std::collections::HashSet::new();
    tools.retain(|t| {
        t.get("name")
            .and_then(Value::as_str)
            .map(|n| seen.insert(n.to_string()))
            .unwrap_or(false)
    });
    json!({ "tools": tools })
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
            },
            {
                "name": "create_from_inspiration",
                "description": "Inspect dropped inspiration media (images, sketches, videos), ask the user which style direction fits best, then synthesize into Paperclip .pc and save context to conversations/main.jsonl.",
                "arguments": [
                    { "name": "sessionId", "required": true }
                ]
            },
            {
                "name": "paperclip_authoring_guide",
                "description": "Compiler-generated Paperclip v2 (`.pc`) language card and visual verification loop guide (`paperclip_verify` -> fix suggestive diagnostics -> stage for Studio approval).",
                "arguments": [
                    { "name": "sessionId", "required": false },
                    { "name": "target", "required": false }
                ]
            }
        ]
    })
}

fn resources_list(store: &SessionStore) -> Value {
    let mut resources = vec![json!({
        "uri": "dotwork://paperclip/spec",
        "name": "Paperclip v2 (.pc) Language Card & Target Schemas",
        "description": "Auto-generated compact Paperclip v2 syntax, semantics, and registered TargetSchema reference.",
        "mimeType": "text/markdown"
    })];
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
    if uri == "dotwork://paperclip/spec" {
        let reg = dotwork_paperclip::dotwork_schema_registry();
        let spec = paperclip::render_language_card_with_schemas(&reg);
        return Ok(json!({
            "contents": [{
                "uri": uri,
                "mimeType": "text/markdown",
                "text": spec
            }]
        }));
    }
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

/// Handle an MCP JSON-RPC 2.0 request over local loopback (deriving a strictly-Agent
/// `CallContext`). Remote/authenticated transports call [`handle_rpc_with_context`] with their
/// verified `CallContext` so caller arguments never control identity or policy.
pub async fn handle_rpc(store: Arc<SessionStore>, body: Value) -> Value {
    handle_rpc_with_client(store, None, body).await
}

/// Handle an MCP JSON-RPC 2.0 request over local loopback with an optional transport-level
/// `clientInfo.name` captured during `initialize` (via `Mcp-Session-Id`).
pub async fn handle_rpc_with_client(
    store: Arc<SessionStore>,
    session_client_name: Option<&str>,
    body: Value,
) -> Value {
    handle_rpc_with_session(store, session_client_name, None, body).await
}

/// Handle an MCP JSON-RPC 2.0 request over local loopback with transport-level `clientInfo.name`
/// and `Mcp-Session-Id` so each MCP client binds a stable delegated `WorkspaceChannel` session.
pub async fn handle_rpc_with_session(
    store: Arc<SessionStore>,
    session_client_name: Option<&str>,
    mcp_session_id: Option<&str>,
    body: Value,
) -> Value {
    handle_rpc_with_proxy(store, session_client_name, mcp_session_id, None, body).await
}

pub async fn handle_rpc_with_proxy(
    store: Arc<SessionStore>,
    session_client_name: Option<&str>,
    mcp_session_id: Option<&str>,
    verified_proxy: Option<&collab_guard::ProxyPrincipal>,
    body: Value,
) -> Value {
    handle_rpc_with_proxy_and_window(
        store,
        session_client_name,
        mcp_session_id,
        verified_proxy,
        None,
        body,
    )
    .await
}

pub async fn handle_rpc_with_proxy_and_window(
    store: Arc<SessionStore>,
    session_client_name: Option<&str>,
    mcp_session_id: Option<&str>,
    verified_proxy: Option<&collab_guard::ProxyPrincipal>,
    explicit_window_id: Option<&str>,
    body: Value,
) -> Value {
    handle_rpc_with_proxy_window_profile(
        store,
        session_client_name,
        mcp_session_id,
        verified_proxy,
        explicit_window_id,
        dotwork_mcp_schema::ToolProfile::Coding,
        body,
    )
    .await
}

pub async fn handle_rpc_with_proxy_window_profile(
    store: Arc<SessionStore>,
    session_client_name: Option<&str>,
    mcp_session_id: Option<&str>,
    verified_proxy: Option<&collab_guard::ProxyPrincipal>,
    explicit_window_id: Option<&str>,
    profile: dotwork_mcp_schema::ToolProfile,
    body: Value,
) -> Value {
    let arg_hint = body
        .get("params")
        .and_then(|p| p.get("arguments"))
        .and_then(|a| a.get("clientName"))
        .and_then(Value::as_str)
        .filter(|s| !s.trim().is_empty());
    let init_hint = body
        .get("params")
        .and_then(|p| p.get("clientInfo"))
        .and_then(|c| c.get("name"))
        .and_then(Value::as_str)
        .filter(|s| !s.trim().is_empty());
    let client_hint = arg_hint
        .or(session_client_name.filter(|s| !s.trim().is_empty()))
        .or(init_hint)
        .unwrap_or("MCP Agent");
    let clean_mcp_sid = mcp_session_id.map(str::trim).filter(|s| !s.is_empty());
    let conn = clean_mcp_sid.unwrap_or("mcp-http");
    let derived_window_id = explicit_window_id
        .and_then(crate::channel::sanitize_window_id)
        .or_else(|| {
            clean_mcp_sid
                .filter(|sid| *sid != "mcp-http")
                .map(crate::channel::derive_mcp_window_id)
        });
    let mut ctx = CallContext::mcp_agent(client_hint, client_hint, conn, ToolPolicy::Owner)
        .with_window_id(derived_window_id)
        .with_profile(profile);
    if let Some(proxy) = verified_proxy {
        ctx = ctx.with_proxy_principal(proxy);
    }
    handle_rpc_with_context(store, ctx, body).await
}

pub async fn handle_rpc_with_context(store: Arc<SessionStore>, ctx: CallContext, body: Value) -> Value {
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
            "result": tools_list_for_profile(ctx.profile)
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
                "create_from_inspiration" => format!(
                    "Call `project_list_sources` (with `includeImages: true`) and `project_conversation_read` on session `{sid}`. \
                     Look closely at the attached thumbnails/contact sheets and extracted palette, present the recommended `styleSuggestions` to the user, \
                     and once the user chooses a direction, call `project_apply_style` (and optionally refine `pc/theme.pc` or `pc/brushwork.pc` via `project_write_pc`)."
                ),
                "paperclip_authoring_guide" => {
                    let reg = dotwork_paperclip::dotwork_schema_registry();
                    let card = paperclip::render_language_card_with_schemas(&reg);
                    let target_note = args
                        .get("target")
                        .and_then(Value::as_str)
                        .filter(|s| !s.trim().is_empty())
                        .map(|t| format!(" Focus on `target {t}`."))
                        .unwrap_or_default();
                    let session_note = args
                        .get("sessionId")
                        .and_then(Value::as_str)
                        .filter(|s| !s.trim().is_empty())
                        .map(|s| format!(" Active session: `{s}` — inspect it first with `session_brief` / `session_pc_outline`."))
                        .unwrap_or_default();
                    format!(
                        "Author clean, idiomatic Paperclip v2 (`.pc`) following the compiler-generated language card below.{target_note}{session_note}\n\
                         Workflow:\n\
                         1. Reuse imported tokens (`t.accent`, `t.space04`) and explicit `style extends` mixins (zero implicit CSS cascade).\n\
                         2. Validate every candidate edit with `paperclip_verify` (passing `stage: true` with `sessionId` to stage non-destructively into Studio's StagingSet for user preview & 1-click approval).\n\
                         3. If `paperclip_verify` returns diagnostics, apply its \"Did you mean?\" suggestions and re-verify until `valid: true`.\n\n\
                         {card}"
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
            let outcome = dispatch_session_tool(&store, &ctx, name, args.clone()).await;
            if outcome.is_ok()
                && matches!(name, "session_point" | "session_select" | "dotwork_point")
            {
                if let Some(ws_id) = args.get("sessionId").and_then(Value::as_str) {
                    let ttl = args
                        .get("ttlMs")
                        .and_then(Value::as_u64)
                        .unwrap_or(crate::channel::DEFAULT_POINTER_TTL_MS)
                        .clamp(1_500, crate::channel::MAX_POINTER_TTL_MS);
                    crate::channel_routes::schedule_volatile_expiry(
                        store.clone(),
                        ws_id.to_string(),
                        ttl,
                    );
                }
            }
            let inbox_meta = args
                .get("sessionId")
                .and_then(Value::as_str)
                .and_then(|sid| store.unread_room_inbox_summary(sid));
            match outcome {
                Ok(reply) => {
                    let mut result_obj = json!({
                        "content": reply.content,
                        "isError": false
                    });
                    if let Some(inbox) = inbox_meta {
                        result_obj["_meta"] = json!({ "inbox": inbox });
                    }
                    json!({
                        "jsonrpc": "2.0",
                        "id": id,
                        "result": result_obj
                    })
                }
                Err(msg) => {
                    let mut result_obj = json!({
                        "content": [{ "type": "text", "text": msg }],
                        "isError": true
                    });
                    if let Some(inbox) = inbox_meta {
                        result_obj["_meta"] = json!({ "inbox": inbox });
                    }
                    json!({
                        "jsonrpc": "2.0",
                        "id": id,
                        "result": result_obj
                    })
                }
            }
        }
        other => json!({
            "jsonrpc": "2.0",
            "id": id,
            "error": { "code": -32601, "message": format!("Unknown MCP method \"{other}\"") }
        }),
    }
}

fn run_blocking_store_op<T>(f: impl FnOnce() -> T) -> T {
    if tokio::runtime::Handle::try_current()
        .is_ok_and(|h| h.runtime_flavor() == tokio::runtime::RuntimeFlavor::MultiThread)
    {
        tokio::task::block_in_place(f)
    } else {
        f()
    }
}

/// Canonical, transport-agnostic tool dispatcher shared identically by `/mcp`, in-app Studio Chat
/// (`agent:chat#<turnId>`), and future remote rooms. Caller identity (`ctx.actor`) and capability
/// tier (`ctx.policy`) ALWAYS come from the transport/session boundary, never from tool arguments.
pub async fn dispatch_session_tool(
    store: &SessionStore,
    ctx: &CallContext,
    name: &str,
    args: Value,
) -> Result<ToolReply, String> {
    if !ctx.policy.allows_tool(name) {
        return Err(format!(
            "Tool \"{name}\" is not permitted under policy {:?} for actor \"{}\".",
            ctx.policy, ctx.actor.id
        ));
    }

    let str_arg = |k: &str| {
        args.get(k)
            .and_then(Value::as_str)
            .map(str::to_string)
            .ok_or_else(|| format!("Missing required argument \"{k}\""))
    };

    let mcp_client_name = ctx.actor.name.clone();
    let mcp_agent_id = ctx.actor.id.clone();
    let conn_id = Some(ctx.connection_id.as_str());

    match name {
        "dotwork_capabilities" => {
            let val = serde_json::to_value(store.capabilities()).unwrap_or(Value::Null);
            Ok(ToolReply::json(&val))
        }
        "sessions_list" => Ok(ToolReply::json(&json!({ "sessions": store.list_sessions() }))),
        "session_open" => {
            let text = |key: &str| {
                args.get(key)
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(str::to_string)
            };
            let raw_path = text("path");
            let input = OpenSessionInput {
                title: text("title"),
                source_path: raw_path.as_ref().map(PathBuf::from),
                session_id: text("sessionId"),
                ..Default::default()
            };
            let (session_id, rev, snapshot) = run_blocking_store_op(|| store.open_session(input))?;
            let endpoint = store
                .session_endpoint_for(&session_id)
                .unwrap_or_else(|| format!("/api/dotwork/sessions/{session_id}"));
            let raw_studio_url = store
                .studio_url_for(&session_id)
                .unwrap_or_else(|| format!("/studio/?session={session_id}&layout=slim"));
            let effective_window_id = args
                .get("windowId")
                .and_then(Value::as_str)
                .and_then(crate::channel::sanitize_window_id)
                .or_else(|| ctx.window_id.clone());
            let studio_url = crate::channel::append_window_param(
                &raw_studio_url,
                effective_window_id.as_deref(),
            );
            Ok(ToolReply::json(&json!({
                "sessionId": session_id,
                "rev": rev,
                "title": snapshot.get("title").cloned().unwrap_or(Value::Null),
                "engine": snapshot.get("engine").and_then(Value::as_str),
                "sourcePath": raw_path,
                "endpoint": endpoint,
                "studioUrl": studio_url,
                "windowId": effective_window_id,
            })))
        }
        "session_brief" => {
            let sid = str_arg("sessionId")?;
            let focus = args.get("focus").and_then(Value::as_str);
            let include_image = args.get("includeImage").and_then(Value::as_bool).unwrap_or(true);
            let max_chars = args.get("maxChars").and_then(Value::as_u64).map(|n| n as usize);
            let (mut brief, cached_png) = store.brief_session(&sid, focus, max_chars)?;
            if let Some(obj) = brief.as_object_mut() {
                let raw_studio_url = store
                    .studio_url_for(&sid)
                    .unwrap_or_else(|| format!("/studio/?session={sid}&layout=slim"));
                let studio_url = crate::channel::append_window_param(
                    &raw_studio_url,
                    ctx.window_id.as_deref(),
                );
                obj.insert("studioUrl".to_string(), json!(studio_url));
                obj.insert("windowId".to_string(), json!(ctx.window_id));
                obj.insert("deepLinkBase".to_string(), json!(format!("dotwork://session/{sid}")));
                obj.insert("pairedPrincipalId".to_string(), json!("p:local-owner"));
                if let Some(hist) = store.history_brief_summary(&sid) {
                    obj.insert("history".to_string(), hist);
                }
            }
            let mut png_out = cached_png;
            if include_image && brief.get("liveStudioAttached").and_then(Value::as_bool) == Some(true) {
                let plan = CapturePlan::Single {
                    at_secs: None,
                    preview_patch: None,
                    pc_overrides: std::collections::BTreeMap::new(),
                };
                if let Ok(cap) = store
                    .capture_visual_for_window(&sid, ctx.window_id.as_deref(), &plan)
                    .await
                {
                    if let Some(png) = cap.contact_sheet_png {
                        png_out = Some(png);
                    }
                }
            }
            let mut reply = ToolReply::json(&brief);
            if include_image {
                if let Some(ref png) = png_out {
                    reply = reply.with_png(png);
                }
            }
            Ok(reply)
        }
        "session_select" => {
            let sid = str_arg("sessionId")?;
            let target_id = args
                .get("targetId")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string);
            let label = args
                .get("label")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string);
            let status = match args.get("status").and_then(Value::as_str) {
                Some("idle") => ActivityStatus::Idle,
                Some("observing") => ActivityStatus::Observing,
                Some("thinking") => ActivityStatus::Thinking,
                Some("previewing") => ActivityStatus::Previewing,
                _ => ActivityStatus::Proposing,
            };
            let focus_user = args
                .get("focusUser")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let explicit_path = args
                .get("path")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string);
            let thread_id = args.get("threadId").and_then(Value::as_str);
            store.set_agent_focus_connection(
                &sid,
                &mcp_agent_id,
                conn_id,
                &mcp_client_name,
                explicit_path.clone(),
                target_id.clone(),
                label.clone().or_else(|| target_id.clone()),
                ParticipantActivity {
                    status,
                    label: label
                        .clone()
                        .or_else(|| target_id.as_ref().map(|t| format!("Selected {t}"))),
                    target_scope: target_id.clone(),
                },
                Some(300_000),
            );
            let requested_target_session_id = args
                .get("targetSessionId")
                .or_else(|| args.get("forSessionId"))
                .and_then(Value::as_str);
            let effective_window_id = args
                .get("windowId")
                .and_then(Value::as_str)
                .and_then(crate::channel::sanitize_window_id)
                .or_else(|| ctx.window_id.clone());
            let raw_studio_url = store
                .studio_url_for(&sid)
                .unwrap_or_else(|| format!("/studio/?session={sid}&layout=slim"));
            let studio_url = crate::channel::append_window_param(
                &raw_studio_url,
                effective_window_id.as_deref(),
            );
            let mut pointer_id: Option<String> = None;
            let mut target_session_id: Option<String> = None;
            let mut live_target_windows: usize = 0;
            let mut downgraded_reason: Option<&'static str> = None;
            let mut effective_intent = if focus_user { "show" } else { "ambient" };
            let mut focus_url = studio_url.clone();
            let mut deep_link = format!("dotwork://session/{sid}");

            if let Some(ref tid) = target_id {
                let stop = crate::channel::AttentionStop {
                    target: crate::channel::TargetRef::Node {
                        file: explicit_path.clone(),
                        id: tid.clone(),
                        instance: None,
                    },
                    caption: label.clone(),
                    preview: None,
                    select: Some(focus_user),
                };
                let (fu, dl) = crate::channel::build_focus_urls(&studio_url, &sid, &stop);
                focus_url = fu;
                deep_link = dl;
                let mcp_key = conn_id.unwrap_or(&mcp_agent_id);
                if let Ok(ch_sid) = store.ensure_mcp_channel_session_with_window(
                    &sid,
                    mcp_key,
                    &mcp_client_name,
                    crate::channel::ChannelPolicy::Owner,
                    ctx.principal_kind,
                    ctx.on_behalf_of.as_deref(),
                    effective_window_id.as_deref(),
                ) {
                    let intent = if focus_user {
                        crate::channel::PointerIntent::Show
                    } else {
                        crate::channel::PointerIntent::Ambient
                    };
                    if let Ok(res) = store.set_channel_pointer(
                        &sid,
                        &ch_sid,
                        vec![stop],
                        intent,
                        requested_target_session_id,
                        thread_id,
                        None,
                    ) {
                        pointer_id = Some(res.pointer.id.clone());
                        target_session_id = res.pointer.target_session_id.clone();
                        live_target_windows = res.live_target_windows;
                        downgraded_reason = res.downgraded_reason;
                        effective_intent = match res.pointer.intent {
                            crate::channel::PointerIntent::Show => "show",
                            crate::channel::PointerIntent::Ambient => "ambient",
                        };
                    }
                }
            }
            let awareness = store.awareness(&sid).unwrap_or_default();
            Ok(ToolReply::json(&json!({
                "ok": true,
                "sessionId": sid,
                "selectedTarget": target_id,
                "focusedUser": effective_intent == "show" && target_session_id.is_some(),
                "pointerId": pointer_id,
                "intent": effective_intent,
                "targetSessionId": target_session_id,
                "windowId": effective_window_id,
                "liveTargetWindows": live_target_windows,
                "downgradedReason": downgraded_reason,
                "focusUrl": focus_url,
                "deepLink": deep_link,
                "awareness": awareness,
            })))
        }
        "session_point" => {
            let sid = str_arg("sessionId")?;
            let stops: Vec<crate::channel::AttentionStop> = args
                .get("stops")
                .and_then(|v| serde_json::from_value(v.clone()).ok())
                .ok_or_else(|| "Missing or invalid \"stops\" array.".to_string())?;
            let intent = match args.get("intent").and_then(Value::as_str) {
                Some("ambient") => crate::channel::PointerIntent::Ambient,
                _ => crate::channel::PointerIntent::Show,
            };
            let target_session_id = args
                .get("targetSessionId")
                .or_else(|| args.get("forSessionId"))
                .and_then(Value::as_str);
            let effective_window_id = args
                .get("windowId")
                .and_then(Value::as_str)
                .and_then(crate::channel::sanitize_window_id)
                .or_else(|| ctx.window_id.clone());
            let thread_id = args.get("threadId").and_then(Value::as_str);
            let ttl_ms = args.get("ttlMs").and_then(Value::as_u64);
            let mcp_key = conn_id.unwrap_or(&mcp_agent_id);
            let ch_sid = store.ensure_mcp_channel_session_with_window(
                &sid,
                mcp_key,
                &mcp_client_name,
                crate::channel::ChannelPolicy::Owner,
                ctx.principal_kind,
                ctx.on_behalf_of.as_deref(),
                effective_window_id.as_deref(),
            )?;
            let res = store.set_channel_pointer(
                &sid,
                &ch_sid,
                stops,
                intent,
                target_session_id,
                thread_id,
                ttl_ms,
            )?;
            let raw_studio_url = store
                .studio_url_for(&sid)
                .unwrap_or_else(|| format!("/studio/?session={sid}&layout=slim"));
            let studio_url = crate::channel::append_window_param(
                &raw_studio_url,
                effective_window_id.as_deref(),
            );
            let (focus_url, deep_link) = res
                .pointer
                .stops
                .first()
                .map(|st| crate::channel::build_focus_urls(&studio_url, &sid, st))
                .unwrap_or_else(|| (studio_url.clone(), format!("dotwork://session/{sid}")));
            Ok(ToolReply::json(&json!({
                "ok": true,
                "sessionId": sid,
                "pointerId": res.pointer.id,
                "intent": res.pointer.intent,
                "targetPrincipalId": res.pointer.target_principal_id,
                "targetSessionId": res.pointer.target_session_id,
                "windowId": effective_window_id,
                "liveTargetWindows": res.live_target_windows,
                "downgradedReason": res.downgraded_reason,
                "focusUrl": focus_url,
                "deepLink": deep_link,
                "stops": res.pointer.stops,
            })))
        }
        "session_observe" => {
            let sid = str_arg("sessionId")?;
            let include_image = args.get("includeImage").and_then(Value::as_bool).unwrap_or(true);
            let effective_window_id = args
                .get("windowId")
                .and_then(Value::as_str)
                .and_then(crate::channel::sanitize_window_id)
                .or_else(|| ctx.window_id.clone());
            let mut obs = store.observe_for_window(&sid, effective_window_id.as_deref())?;
            let target_scope = obs
                .focus
                .selected_layer_name
                .clone()
                .or_else(|| obs.focus.active_state_label.clone());
            store.set_agent_activity_connection(
                &sid,
                &mcp_agent_id,
                conn_id,
                &mcp_client_name,
                ParticipantActivity {
                    status: ActivityStatus::Observing,
                    label: Some("Observing canvas & selection".to_string()),
                    target_scope,
                },
                Some(300_000),
            );
            let mut image_source = if obs.preview_png.is_some() { "cached-preview" } else { "none" };
            if include_image && obs.live_studio_attached {
                let plan = CapturePlan::Single {
                    at_secs: None,
                    preview_patch: None,
                    pc_overrides: std::collections::BTreeMap::new(),
                };
                if let Ok(cap) = store
                    .capture_visual_for_window(&sid, effective_window_id.as_deref(), &plan)
                    .await
                {
                    if let Some(png) = cap.contact_sheet_png {
                        obs.preview_png = Some(png);
                        image_source = "live-studio";
                    }
                }
            }
            let awareness = store.awareness(&sid).unwrap_or(obs.awareness);
            let doodle_strokes: Vec<Value> = store
                .list_channel_doodle_strokes(&sid, None)
                .unwrap_or_default()
                .into_iter()
                .map(|s| s.to_ai_json())
                .collect();
            let raw_studio_url = store
                .studio_url_for(&sid)
                .unwrap_or_else(|| format!("/studio/?session={sid}&layout=slim"));
            let studio_url = crate::channel::append_window_param(
                &raw_studio_url,
                effective_window_id.as_deref(),
            );
            let payload = json!({
                "sessionId": sid,
                "studioUrl": studio_url,
                "windowId": effective_window_id,
                "deepLinkBase": format!("dotwork://session/{sid}"),
                "pairedPrincipalId": "p:local-owner",
                "liveStudioAttached": obs.live_studio_attached,
                "imageSource": image_source,
                "focus": obs.focus,
                "awareness": awareness,
                "doodleStrokes": doodle_strokes,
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
                Some(120_000),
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
                pc_overrides: std::collections::BTreeMap::new(),
            };
            let cap = store
                .capture_visual_for_window(&sid, ctx.window_id.as_deref(), &plan)
                .await?;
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
            let cap = store
                .capture_visual_for_window(&sid, ctx.window_id.as_deref(), &plan)
                .await?;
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
        "session_simulate_input" => {
            let sid = str_arg("sessionId")?;
            let steps_val = args
                .get("steps")
                .cloned()
                .ok_or_else(|| "Missing \"steps\" array.".to_string())?;
            let steps: Vec<crate::observe::SimulatedInputStep> = serde_json::from_value(steps_val)
                .map_err(|e| format!("Invalid simulated input steps: {e}"))?;
            let capture_after_each = args
                .get("captureAfterEach")
                .and_then(Value::as_bool)
                .unwrap_or(true);
            let preview_patch = args
                .get("previewPatch")
                .cloned()
                .and_then(|v| serde_json::from_value::<DesignerPatch>(v).ok());
            store.set_agent_activity(
                &sid,
                &mcp_agent_id,
                &mcp_client_name,
                ParticipantActivity {
                    status: ActivityStatus::Observing,
                    label: Some(format!("Simulating {} interactive steps", steps.len())),
                    target_scope: None,
                },
                Some(120_000),
            );
            let plan = CapturePlan::SimulateInput {
                steps: steps.clone(),
                capture_after_each,
                preview_patch,
            };
            let cap = store
                .capture_visual_for_window(&sid, ctx.window_id.as_deref(), &plan)
                .await?;
            let meta = json!({
                "sessionId": sid,
                "source": cap.source,
                "stepCount": steps.len(),
                "frameCount": cap.frames.len(),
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
                        pc_overrides: std::collections::BTreeMap::new(),
                    };
                    if let Ok(cap) = store
                        .capture_visual_for_window(&sid, ctx.window_id.as_deref(), &plan)
                        .await
                    {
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
        "session_pc_outline" | "dotwork_pc_outline" => {
            let sid = str_arg("sessionId")?;
            let entry = args.get("entry").and_then(Value::as_str);
            let mut opts = paperclip::OutlineOptions {
                focus: args.get("focus").and_then(Value::as_str).map(str::to_string),
                ..Default::default()
            };
            if let Some(d) = args.get("maxDepth").and_then(Value::as_u64) {
                opts.max_depth = d as usize;
            }
            if let Some(s) = args.get("includeStyles").and_then(Value::as_bool) {
                opts.include_styles = s;
            }
            if let Some(a) = args.get("includeArgs").and_then(Value::as_bool) {
                opts.include_args = a;
            }
            let outline = store.pc_outline(&sid, entry, &opts)?;
            Ok(ToolReply::json(&json!(outline)))
        }
        "session_pc_interface" => {
            let sid = str_arg("sessionId")?;
            let entry = args.get("entry").and_then(Value::as_str);
            let iface = store.pc_interface(&sid, entry)?;
            Ok(ToolReply::json(&json!(iface)))
        }
        "session_pc_eval" => {
            let sid = str_arg("sessionId")?;
            let target = str_arg("target")?;
            let entry = args.get("entry").and_then(Value::as_str);
            let active_variants: Vec<String> = args
                .get("activeVariants")
                .and_then(Value::as_array)
                .map(|arr| {
                    arr.iter()
                        .filter_map(|v| v.as_str().map(str::to_string))
                        .collect()
                })
                .unwrap_or_default();
            let instance_args = args
                .get("instanceArgs")
                .and_then(Value::as_object)
                .cloned()
                .unwrap_or_default();
            let evaluated = store.pc_eval_node(&sid, entry, &target, &active_variants, &instance_args)?;
            Ok(ToolReply::json(&json!(evaluated)))
        }
        "session_mutate" => {
            let sid = str_arg("sessionId")?;
            let raw_ops = args
                .get("ops")
                .ok_or_else(|| "Missing required argument \"ops\"".to_string())?;
            let ops: Vec<crate::reconciler::StateOp> = serde_json::from_value(raw_ops.clone())
                .map_err(|e| format!("Invalid ops: {e}"))?;
            let label = args
                .get("label")
                .and_then(Value::as_str)
                .unwrap_or("Edit");
            let base_rev = args.get("baseRev").and_then(Value::as_u64);
            let tx_group_id = args
                .get("txGroupId")
                .and_then(Value::as_str)
                .map(str::to_string);
            let thread_id = args
                .get("threadId")
                .and_then(Value::as_str)
                .map(str::to_string);
            let channel_policy = match ctx.policy {
                crate::room::ToolPolicy::Owner => crate::channel::ChannelPolicy::Owner,
                crate::room::ToolPolicy::Editor | crate::room::ToolPolicy::ScopedAgent => {
                    crate::channel::ChannelPolicy::Editor
                }
                crate::room::ToolPolicy::Commenter => crate::channel::ChannelPolicy::Commenter,
            };
            let _ = store.ensure_mcp_channel_session_with_window(
                &sid,
                &ctx.connection_id,
                &ctx.actor.name,
                channel_policy,
                ctx.principal_kind,
                ctx.on_behalf_of.as_deref(),
                ctx.window_id.as_deref(),
            );
            let include_snapshot = args
                .get("includeSnapshot")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            if tx_group_id.is_some() || thread_id.is_some() {
                let ch_sess = store.ensure_mcp_channel_session_with_window(
                    &sid,
                    &ctx.connection_id,
                    &ctx.actor.name,
                    channel_policy,
                    ctx.principal_kind,
                    ctx.on_behalf_of.as_deref(),
                    ctx.window_id.as_deref(),
                )?;
                let out = store.reconcile_channel_batch(
                    &sid,
                    &ch_sess,
                    label,
                    base_rev,
                    ops,
                    tx_group_id,
                    thread_id,
                )?;
                let mut payload = json!({ "result": out });
                if include_snapshot {
                    if let Ok((_, snap)) = store.snapshot(&sid) {
                        payload["snapshot"] = snap;
                    }
                }
                return Ok(ToolReply::json(&payload));
            }
            let actor = ctx.actor.clone();
            let policy = args
                .get("policy")
                .and_then(|v| serde_json::from_value::<crate::reconciler::ConflictPolicy>(v.clone()).ok())
                .unwrap_or(crate::reconciler::ConflictPolicy::DeferOnLease);
            let outcome = store.reconcile_batch(&sid, actor, label, base_rev, ops, policy)?;
            let mut payload = json!({
                "rev": outcome.rev,
                "result": outcome.status,
            });
            if include_snapshot {
                payload["snapshot"] = outcome.snapshot;
            }
            Ok(ToolReply::json(&payload))
        }
        "session_revert_tx" => {
            let sid = str_arg("sessionId")?;
            let tx_id = str_arg("txId")?;
            let include_snapshot = args
                .get("includeSnapshot")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let outcome = store.revert_tx(&sid, &tx_id, ctx.actor.clone())?;
            let mut payload = json!({
                "rev": outcome.rev,
                "result": outcome.status,
            });
            if include_snapshot {
                payload["snapshot"] = outcome.snapshot;
            }
            Ok(ToolReply::json(&payload))
        }
        "session_set_params" => {
            let sid = str_arg("sessionId")?;
            let values = args.get("values").cloned().unwrap_or_else(|| json!({}));
            let include_snapshot = args
                .get("includeSnapshot")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let (rev, snap) =
                store.dispatch_command(&sid, "params.set", &json!({ "values": values }), &ctx.actor.id, None)?;
            if include_snapshot {
                Ok(ToolReply::json(&snap))
            } else {
                Ok(ToolReply::json(&json!({ "ok": true, "sessionId": sid, "rev": rev })))
            }
        }
        "session_set_roles" => {
            let sid = str_arg("sessionId")?;
            let roles = args.get("roles").cloned().unwrap_or_else(|| json!({}));
            let include_snapshot = args
                .get("includeSnapshot")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let (rev, snap) =
                store.dispatch_command(&sid, "roles.set", &json!({ "roles": roles }), &ctx.actor.id, None)?;
            if include_snapshot {
                Ok(ToolReply::json(&snap))
            } else {
                Ok(ToolReply::json(&json!({ "ok": true, "sessionId": sid, "rev": rev })))
            }
        }
        "session_select_trigger" => {
            let sid = str_arg("sessionId")?;
            let trigger = str_arg("trigger")?;
            let include_snapshot = args
                .get("includeSnapshot")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let (rev, snap) = store.dispatch_command(
                &sid,
                "trigger.select",
                &json!({ "trigger": trigger }),
                &ctx.actor.id,
                None,
            )?;
            if include_snapshot {
                Ok(ToolReply::json(&snap))
            } else {
                Ok(ToolReply::json(&json!({ "ok": true, "sessionId": sid, "rev": rev, "trigger": trigger })))
            }
        }
        "session_fire_cue" => {
            let sid = str_arg("sessionId")?;
            let cue_id = str_arg("cueId")?;
            let include_snapshot = args
                .get("includeSnapshot")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let (rev, snap) = store.dispatch_command(
                &sid,
                "cue.fire",
                &json!({ "id": cue_id }),
                &ctx.actor.id,
                None,
            )?;
            if include_snapshot {
                Ok(ToolReply::json(&snap))
            } else {
                Ok(ToolReply::json(&json!({ "ok": true, "sessionId": sid, "rev": rev, "cueId": cue_id })))
            }
        }
        "session_undo" => {
            let sid = str_arg("sessionId")?;
            let include_snapshot = args
                .get("includeSnapshot")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let (rev, snap) = store.dispatch_command(&sid, "undo", &json!({}), &ctx.actor.id, None)?;
            if include_snapshot {
                Ok(ToolReply::json(&snap))
            } else {
                Ok(ToolReply::json(&json!({ "ok": true, "sessionId": sid, "rev": rev })))
            }
        }
        "session_redo" => {
            let sid = str_arg("sessionId")?;
            let include_snapshot = args
                .get("includeSnapshot")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let (rev, snap) = store.dispatch_command(&sid, "redo", &json!({}), &ctx.actor.id, None)?;
            if include_snapshot {
                Ok(ToolReply::json(&snap))
            } else {
                Ok(ToolReply::json(&json!({ "ok": true, "sessionId": sid, "rev": rev })))
            }
        }
        "session_designer_turn" => {
            let sid = str_arg("sessionId")?;
            let prompt = str_arg("prompt")?;
            let include_snapshot = args
                .get("includeSnapshot")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let (out, snap) = store.designer_turn(&sid, prompt, Vec::new()).await?;
            let mut payload = json!({
                "provider": out.provider,
                "model": out.model,
                "reply": out.reply,
                "patch": out.patch,
            });
            if include_snapshot {
                payload["snapshot"] = snap;
            }
            Ok(ToolReply::json(&payload))
        }
        "session_export" => {
            let sid = str_arg("sessionId")?;
            let fmt_str = str_arg("format")?;
            let inline_base64 = args
                .get("inlineBase64")
                .and_then(Value::as_bool)
                .unwrap_or(false);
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
            let export_dir = std::env::temp_dir().join("dotwork-exports").join(&sid);
            let _ = std::fs::create_dir_all(&export_dir);
            let safe_name: String = art
                .filename
                .chars()
                .map(|c| if c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_') { c } else { '_' })
                .collect();
            let export_path = export_dir.join(if safe_name.is_empty() { "export.bin" } else { &safe_name });
            let _ = std::fs::write(&export_path, &art.bytes);
            let mut meta = json!({
                "ok": true,
                "filename": art.filename,
                "exportPath": export_path.display().to_string(),
                "mimeType": art.mime_type,
                "format": art.format,
                "bytes": art.bytes.len(),
                "frameCount": art.frame_count,
                "width": art.width,
                "height": art.height,
                "loopMode": art.loop_mode,
            });
            if inline_base64 {
                meta["dataBase64"] = json!(B64.encode(&art.bytes));
            }
            let mut reply = ToolReply::json(&meta);
            if matches!(
                art.format,
                crate::media_export::ExportFormat::Png | crate::media_export::ExportFormat::SpriteSheet
            ) {
                reply = reply.with_png(&art.bytes);
            }
            Ok(reply)
        }
        "session_paint_asset" => {
            let sid = str_arg("sessionId")?;
            let req: crate::sessions::PaintAssetRequest = serde_json::from_value(args.clone())
                .map_err(|e| format!("Invalid session_paint_asset args: {e}"))?;
            store.set_agent_activity(
                &sid,
                &mcp_agent_id,
                &mcp_client_name,
                ParticipantActivity {
                    status: ActivityStatus::Thinking,
                    label: Some(format!("Painting \"{}\"", req.name)),
                    target_scope: req.insert_into_scene.clone(),
                },
                Some(45_000),
            );
            let res = store.paint_asset(&sid, req).await?;
            let mut reply = ToolReply::json(&json!(res));
            reply = reply.with_png(&res.png_bytes);
            Ok(reply)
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
        "project_create_from_attachments" => {
            let paths: Vec<PathBuf> = args
                .get("paths")
                .and_then(Value::as_array)
                .map(|arr| {
                    arr.iter()
                        .filter_map(Value::as_str)
                        .filter(|s| !s.trim().is_empty())
                        .map(PathBuf::from)
                        .collect()
                })
                .unwrap_or_default();
            if paths.is_empty() {
                return Err("Missing non-empty \"paths\" array.".to_string());
            }
            let title = args
                .get("title")
                .and_then(Value::as_str)
                .filter(|s| !s.trim().is_empty())
                .map(str::to_string)
                .or_else(|| {
                    paths
                        .first()
                        .and_then(|p| p.file_stem().and_then(|s| s.to_str()))
                        .map(str::to_string)
                })
                .unwrap_or_else(|| "Untitled Project".to_string());
            let default_role = args
                .get("role")
                .and_then(|r| serde_json::from_value::<SourceRole>(r.clone()).ok());
            let style_id = args
                .get("styleId")
                .and_then(Value::as_str)
                .filter(|s| !s.trim().is_empty())
                .map(str::to_string);
            let include_images = args
                .get("includeImages")
                .and_then(Value::as_bool)
                .unwrap_or(true);

            let inputs: Vec<AttachmentInput> = paths
                .into_iter()
                .map(|p| {
                    let filename = p
                        .file_name()
                        .and_then(|n| n.to_str())
                        .unwrap_or("attachment.bin")
                        .to_string();
                    AttachmentInput {
                        filename,
                        bytes: None,
                        disk_path: Some(p),
                        media_type: None,
                        role: default_role,
                        note: None,
                    }
                })
                .collect();

            let author = mcp_client_name.clone();
            let (sid, _, _) = run_blocking_store_op(|| {
                store.open_session(OpenSessionInput {
                    title: Some(title),
                    ..Default::default()
                })
            })?;
            let (added, suggestions, mut snap) = store.ingest_attachments(&sid, inputs, &author)?;
            let listing = store.list_sources(&sid)?;
            let mut derived_pngs = Vec::new();
            for item in &added {
                if let Some(d) = item
                    .derived
                    .iter()
                    .find(|d| d.kind == "contact-sheet" || d.kind == "thumbnail")
                {
                    if let Some(bytes) = listing.files.get(&d.path) {
                        derived_pngs.push(bytes.clone());
                    }
                }
            }
            let mut synth_summary = None;
            if let Some(ref style) = style_id {
                let (synth, new_snap) = store
                    .synthesize_style_with_options(&sid, style, &mcp_client_name, None)
                    .await?;
                synth_summary = Some(synth.summary);
                snap = new_snap;
            }

            let mut reply = ToolReply::json(&json!({
                "ok": true,
                "sessionId": sid,
                "sources": added,
                "styleSuggestions": suggestions,
                "synthesized": synth_summary,
                "nextStep": if synth_summary.is_some() {
                    "Project synthesized and ready in Studio."
                } else {
                    "Ask the user which option from styleSuggestions they prefer, then call project_apply_style."
                },
                "snapshot": snap,
            }));
            if include_images {
                for png in derived_pngs.iter().take(4) {
                    reply = reply.with_png(png);
                }
            }
            Ok(reply)
        }
        "project_add_attachment" => {
            let sid = str_arg("sessionId")?;
            let disk_path = args
                .get("path")
                .and_then(Value::as_str)
                .filter(|s| !s.trim().is_empty())
                .map(PathBuf::from);
            let bytes = if let Some(b64) = args.get("dataBase64").and_then(Value::as_str) {
                let clean = b64.split(',').next_back().unwrap_or(b64);
                Some(B64.decode(clean).map_err(|e| format!("Invalid dataBase64: {e}"))?)
            } else {
                None
            };
            let filename = args
                .get("filename")
                .and_then(Value::as_str)
                .map(str::to_string)
                .or_else(|| {
                    disk_path
                        .as_ref()
                        .and_then(|p| p.file_name().and_then(|n| n.to_str()))
                        .map(str::to_string)
                })
                .unwrap_or_else(|| "attachment.bin".to_string());
            let role = args
                .get("role")
                .and_then(|r| serde_json::from_value::<SourceRole>(r.clone()).ok());
            let note = args.get("note").and_then(Value::as_str).map(str::to_string);
            let input = AttachmentInput {
                filename,
                bytes,
                disk_path,
                media_type: None,
                role,
                note,
            };
            let (added, suggestions, snap) =
                store.ingest_attachments(&sid, vec![input], &mcp_client_name)?;
            Ok(ToolReply::json(&json!({
                "ok": true,
                "sessionId": sid,
                "added": added,
                "styleSuggestions": suggestions,
                "snapshot": snap,
            })))
        }
        "project_list_sources" => {
            let sid = str_arg("sessionId")?;
            let include_images = args
                .get("includeImages")
                .and_then(Value::as_bool)
                .unwrap_or(true);
            let listing = store.list_sources(&sid)?;
            let (pc_entries, _) = store.list_pc_files(&sid)?;
            let mut reply = ToolReply::json(&json!({
                "ok": true,
                "sessionId": sid,
                "sources": listing.sources,
                "styleSuggestions": listing.suggestions,
                "pcEntries": pc_entries,
            }));
            if include_images {
                let mut count = 0usize;
                for item in &listing.sources {
                    if count >= 4 {
                        break;
                    }
                    if let Some(d) = item
                        .derived
                        .iter()
                        .find(|d| d.kind == "contact-sheet" || d.kind == "thumbnail")
                    {
                        if let Some(bytes) = listing.files.get(&d.path) {
                            reply = reply.with_png(bytes);
                            count += 1;
                        }
                    }
                }
            }
            Ok(reply)
        }
        "dotwork_target_schemas" => {
            let sid_opt = args
                .get("sessionId")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty());
            let allowed = store.allowed_roots();
            let mut reg = if let Some(sid) = sid_opt {
                if let Some(root) = store.session_workspace_root(sid) {
                    dotwork_paperclip::dotwork_schema_registry_for_dir_bounded(&root, &allowed)
                } else {
                    dotwork_paperclip::dotwork_schema_registry()
                }
            } else {
                let mut r = dotwork_paperclip::dotwork_schema_registry();
                for root in &allowed {
                    let engines_dir = root.join("engines");
                    if let Ok(entries) = std::fs::read_dir(&engines_dir) {
                        for entry in entries.flatten() {
                            let sp = entry.path().join("schema.json");
                            if let Ok(raw) = std::fs::read_to_string(&sp) {
                                let _ = r.register_json(&raw);
                            }
                        }
                    }
                }
                r
            };
            if let Some(sid) = sid_opt {
                for raw in store.session_engine_schema_jsons(sid) {
                    let _ = reg.register_json(&raw);
                }
            }
            Ok(ToolReply::json(&json!({
                "ok": true,
                "schemas": reg.list(),
            })))
        }
        "project_write_pc" => {
            let sid = str_arg("sessionId")?;
            let path = str_arg("path")?;
            let content = str_arg("content")?;
            let active_target = extract_last_component_name(&content).unwrap_or_else(|| path.clone());
            store.set_agent_focus_connection(
                &sid,
                &mcp_agent_id,
                conn_id,
                &mcp_client_name,
                Some(path.clone()),
                Some(active_target.clone()),
                Some(active_target.clone()),
                ParticipantActivity {
                    status: ActivityStatus::Proposing,
                    label: Some(format!("Editing {path}")),
                    target_scope: Some(active_target),
                },
                Some(300_000),
            );
            let base_rev = ctx
                .expected_rev
                .or_else(|| args.get("baseRev").and_then(Value::as_u64));
            let policy = if base_rev.is_some() {
                crate::reconciler::ConflictPolicy::RejectOnConflict
            } else {
                crate::reconciler::ConflictPolicy::LastWriteWins
            };
            let outcome = store.write_pc_file_reconciled(
                &sid,
                &path,
                &content,
                ctx.actor.clone(),
                base_rev,
                policy,
            )?;
            let include_snapshot = args
                .get("includeSnapshot")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let mut resp = json!({
                "ok": true,
                "sessionId": sid,
                "path": path,
                "hotReloaded": outcome.hot_reloaded,
                "diagnostics": outcome.diagnostics,
                "refactorSuggestions": outcome.refactor_suggestions,
            });
            if include_snapshot {
                resp["snapshot"] = outcome.snapshot;
            }
            Ok(ToolReply::json(&resp))
        }
        "project_conversation_read" => {
            let sid = str_arg("sessionId")?;
            let thread = args.get("thread").and_then(Value::as_str).unwrap_or("main");
            let messages = store.read_conversation(&sid, thread)?;
            Ok(ToolReply::json(&json!({
                "ok": true,
                "sessionId": sid,
                "thread": thread,
                "messages": messages,
            })))
        }
        "room_thread_list" => {
            let sid = str_arg("sessionId")?;
            let status = match args.get("status").and_then(Value::as_str) {
                Some("open") => Some(ThreadStatus::Open),
                Some("resolved") => Some(ThreadStatus::Resolved),
                _ => None,
            };
            let threads = store.list_room_threads(&sid, status)?;
            let doodle_strokes: Vec<Value> = store
                .list_channel_doodle_strokes(&sid, None)
                .unwrap_or_default()
                .into_iter()
                .map(|s| s.to_ai_json())
                .collect();
            Ok(ToolReply::json(&json!({
                "ok": true,
                "sessionId": sid,
                "surfaceFeatures": crate::channel::SurfaceFeatures::dotwork_studio(),
                "threads": threads,
                "doodleStrokes": doodle_strokes,
            })))
        }
        "session_pipelines" => {
            let sid = str_arg("sessionId")?;
            let described = store.describe_session_pipelines(&sid)?;
            Ok(ToolReply::json(&json!({
                "ok": true,
                "pipelines": described.get("pipelines").cloned().unwrap_or_else(|| json!([])),
                "activeTarget": described.get("activeTarget").cloned().unwrap_or(Value::Null),
                "doodleStrokeCount": described.get("doodleStrokeCount").cloned().unwrap_or(json!(0)),
                "hostCapabilities": described.get("hostCapabilities").cloned().unwrap_or_else(|| json!({})),
            })))
        }
        "session_promote_blob" => {
            let sid = str_arg("sessionId")?;
            let sha256 = str_arg("sha256")?;
            let filename = args.get("filename").and_then(Value::as_str);
            let (sources, suggestions, _) =
                store.promote_blob_to_source(&sid, &sha256, filename, &ctx.actor.name)?;
            Ok(ToolReply::json(&json!({
                "ok": true,
                "sessionId": sid,
                "sources": sources,
                "suggestions": suggestions,
            })))
        }
        "exploration_describe" => {
            let sid = str_arg("sessionId")?;
            let profiles: Vec<String> = args
                .get("outputProfiles")
                .and_then(Value::as_array)
                .map(|arr| {
                    arr.iter()
                        .filter_map(Value::as_str)
                        .map(str::to_string)
                        .collect()
                })
                .unwrap_or_default();
            let described = store.exploration_describe(&sid, profiles)?;
            Ok(ToolReply::json(&described))
        }
        "exploration_start" => {
            let sid = str_arg("sessionId")?;
            let req: crate::exploration::StartExplorationRequest =
                serde_json::from_value(args.clone())
                    .map_err(|e| format!("Invalid exploration_start arguments: {e}"))?;
            let ack = store.exploration_start(&sid, &ctx.actor.id, req)?;
            Ok(ToolReply::json(&serde_json::to_value(&ack).unwrap_or_default()))
        }
        "exploration_get" => {
            let sid = str_arg("sessionId")?;
            let exp_id = str_arg("explorationId")?;
            let after_seq = args.get("afterSequence").and_then(Value::as_u64);
            let snap = store.exploration_get(&sid, &ctx.actor.id, &exp_id, after_seq)?;
            Ok(ToolReply::json(&serde_json::to_value(&snap).unwrap_or_default()))
        }
        "exploration_retry" => {
            let sid = str_arg("sessionId")?;
            let exp_id = str_arg("explorationId")?;
            let run_id = str_arg("runId")?;
            let slot = args
                .get("slot")
                .and_then(Value::as_u64)
                .ok_or_else(|| "Missing `slot`".to_string())? as usize;
            let ack = store.exploration_retry(&sid, &ctx.actor.id, &exp_id, &run_id, slot)?;
            Ok(ToolReply::json(&serde_json::to_value(&ack).unwrap_or_default()))
        }
        "exploration_cancel" => {
            let sid = str_arg("sessionId")?;
            let exp_id = str_arg("explorationId")?;
            let run_id = args.get("runId").and_then(Value::as_str);
            let slot = args.get("slot").and_then(Value::as_u64).map(|v| v as usize);
            let cancelled =
                store.exploration_cancel(&sid, &ctx.actor.id, &exp_id, run_id, slot)?;
            Ok(ToolReply::json(&json!({ "ok": true, "cancelled": cancelled })))
        }
        "exploration_promote" => {
            let sid = str_arg("sessionId")?;
            let req: crate::exploration::PromoteCandidateRequest =
                serde_json::from_value(args.clone())
                    .map_err(|e| format!("Invalid exploration_promote arguments: {e}"))?;
            let receipt =
                store.exploration_promote(&sid, &ctx.actor.id, &ctx.actor.name, req)?;
            Ok(ToolReply::json(&serde_json::to_value(&receipt).unwrap_or_default()))
        }
        "room_thread_create" => {
            let sid = str_arg("sessionId")?;
            let thread_id = args.get("threadId").and_then(Value::as_str).map(str::to_string);
            let anchor = args
                .get("anchor")
                .filter(|v| !v.is_null())
                .and_then(|v| serde_json::from_value::<ThreadAnchor>(v.clone()).ok());
            let text = args.get("text").and_then(Value::as_str).map(str::to_string);
            let message_id = args.get("messageId").and_then(Value::as_str).map(str::to_string);
            let (thread, message) = store.create_room_thread(
                &sid,
                thread_id,
                anchor,
                ctx.actor.clone(),
                text,
                message_id,
            )?;
            Ok(ToolReply::json(&json!({
                "ok": true,
                "sessionId": sid,
                "thread": thread,
                "message": message,
            })))
        }
        "room_message_post" => {
            let sid = str_arg("sessionId")?;
            let thread_id = str_arg("threadId")?;
            let text = str_arg("text")?;
            let message_id = args.get("messageId").and_then(Value::as_str).map(str::to_string);
            let tx_id = args.get("txId").and_then(Value::as_str).map(str::to_string);
            let reply_to = args.get("replyTo").and_then(Value::as_str).map(str::to_string);
            let to: Vec<String> = args
                .get("to")
                .and_then(|v| serde_json::from_value(v.clone()).ok())
                .unwrap_or_default();
            let pc_files_touched: Vec<String> = args
                .get("pcFilesTouched")
                .and_then(Value::as_array)
                .map(|a| a.iter().filter_map(Value::as_str).map(str::to_string).collect())
                .unwrap_or_default();
            let attachments: Vec<crate::room::BlobRef> = args
                .get("attachments")
                .and_then(|v| serde_json::from_value(v.clone()).ok())
                .unwrap_or_default();
            let blocks: Vec<crate::room::MessageBlock> = args
                .get("blocks")
                .and_then(|v| serde_json::from_value(v.clone()).ok())
                .unwrap_or_default();
            let message = store.post_room_message_rich(
                &sid,
                &thread_id,
                ctx.actor.clone(),
                text,
                message_id,
                tx_id,
                pc_files_touched,
                Vec::new(),
                reply_to,
                to,
                attachments,
                blocks,
            )?;
            Ok(ToolReply::json(&json!({
                "ok": true,
                "sessionId": sid,
                "message": message,
            })))
        }
        "room_thread_claim" => {
            let sid = str_arg("sessionId")?;
            let thread_id = str_arg("threadId")?;
            let ttl_ms = args.get("ttlMs").and_then(Value::as_u64).unwrap_or(60_000);
            let lease = store.claim_room_thread(&sid, &thread_id, &ctx.actor, ttl_ms)?;
            Ok(ToolReply::json(&json!({
                "ok": true,
                "sessionId": sid,
                "threadId": thread_id,
                "lease": lease,
            })))
        }
        "room_thread_resolve" => {
            let sid = str_arg("sessionId")?;
            let thread_id = str_arg("threadId")?;
            let status = match args.get("status").and_then(Value::as_str) {
                Some("open") => ThreadStatus::Open,
                _ => ThreadStatus::Resolved,
            };
            let expected_version = args.get("expectedVersion").and_then(Value::as_u64);
            let lease_token = args.get("leaseToken").and_then(Value::as_u64);
            let thread = store.resolve_room_thread(
                &sid,
                &thread_id,
                &ctx.actor,
                status,
                expected_version,
                lease_token,
            )?;
            Ok(ToolReply::json(&json!({
                "ok": true,
                "sessionId": sid,
                "thread": thread,
            })))
        }
        "room_wait" => {
            let sid = str_arg("sessionId")?;
            let since_id = args.get("sinceMessageId").and_then(Value::as_str);
            let timeout_ms = args.get("timeoutMs").and_then(Value::as_u64).unwrap_or(15_000);
            let res = store.wait_room_update(&sid, since_id, timeout_ms).await?;
            Ok(ToolReply::json(&res))
        }
        "dotwork_workspace_docs" => {
            let sid = str_arg("sessionId")?;
            let docs = store.list_workspace_docs(&sid)?;
            Ok(ToolReply::json(&json!({
                "ok": true,
                "sessionId": sid,
                "docs": docs,
            })))
        }
        "dotwork_read_code" => {
            let sid = str_arg("sessionId")?;
            let path = args.get("path").and_then(Value::as_str).unwrap_or("behavior.js");
            let content = store.read_code_file(&sid, path)?;
            Ok(ToolReply::json(&json!({
                "ok": true,
                "sessionId": sid,
                "path": path,
                "content": content,
            })))
        }
        "dotwork_write_code" => {
            let sid = str_arg("sessionId")?;
            let path = args.get("path").and_then(Value::as_str).unwrap_or("behavior.js");
            let content = str_arg("content")?;
            let out = store.write_code_file(&sid, path, &content)?;
            Ok(ToolReply::json(&out))
        }
        "dotwork_workspace_read" => {
            let sid = str_arg("sessionId")?;
            let path = str_arg("path")?;
            let Some((doc_ref, bytes)) = store.read_workspace_doc(&sid, &path)? else {
                return Err(format!("Document \"{path}\" not found in session \"{sid}\"."));
            };
            if doc_ref.kind == crate::workspace_store::DocKind::Text {
                Ok(ToolReply::json(&json!({
                    "ok": true,
                    "sessionId": sid,
                    "path": path,
                    "doc": doc_ref,
                    "content": String::from_utf8_lossy(&bytes),
                })))
            } else {
                let mut reply = ToolReply::json(&json!({
                    "ok": true,
                    "sessionId": sid,
                    "path": path,
                    "doc": doc_ref,
                }));
                if doc_ref.media_type == "image/png" {
                    reply = reply.with_png(&bytes);
                }
                Ok(reply)
            }
        }
        "dotwork_engine_spec" => {
            const ENGINE_SPEC_MD: &str = include_str!("../../../../docs/ENGINE_SPEC.md");
            Ok(ToolReply::json(&json!({
                "ok": true,
                "spec": ENGINE_SPEC_MD,
            })))
        }
        "dotwork_engine_scaffold" | "dotwork_scaffold_engine" => {
            let sid = str_arg("sessionId")?;
            let raw_name = str_arg("name")?;
            let slug: String = raw_name
                .trim()
                .to_ascii_lowercase()
                .chars()
                .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
                .collect::<String>()
                .trim_matches('-')
                .to_string();
            if slug.is_empty() {
                return Err("engine name must contain at least one ASCII letter or digit".to_string());
            }
            let label = args
                .get("label")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string)
                .unwrap_or_else(|| {
                    slug.split('-')
                        .filter(|p| !p.is_empty())
                        .map(|p| {
                            let mut chars = p.chars();
                            match chars.next() {
                                Some(first) => format!("{}{}", first.to_ascii_uppercase(), chars.as_str()),
                                None => String::new(),
                            }
                        })
                        .collect::<Vec<_>>()
                        .join(" ")
                });
            let description = args
                .get("description")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or("Custom Dotwork rendering engine.");
            let target_id = format!("custom/{slug}");
            let schema_json = serde_json::to_string_pretty(&json!({
                "id": target_id,
                "label": label,
                "description": description,
                "runtime": "web-dom",
                "mountable": true,
                "embedModes": ["layer"],
                "allowUnknownElements": false,
                "elements": [
                    {
                        "tag": "Stage",
                        "description": "Root canvas stage",
                        "allowedArgs": ["tint", "accent", "speed"],
                        "args": [
                            { "name": "tint", "type": "color", "default": "#101218", "doc": "Background color" },
                            { "name": "accent", "type": "color", "default": "#818cf8", "doc": "Primary accent pigment" },
                            { "name": "speed", "type": "number", "default": 1.0, "min": 0.0, "max": 4.0, "step": 0.05, "doc": "Animation speed multiplier" }
                        ],
                        "strictArgs": false
                    }
                ]
            }))
            .unwrap_or_else(|_| "{}".to_string());
            let engine_ts = r#"import { defineWebEngine } from '@dotwork/engine-kit';
import schema from './schema.json';

interface EngineState {
  phase: number;
}

export const plugin = defineWebEngine<EngineState>({
  schema,
  init() {
    return { phase: 0 };
  },
  render({ ctx2d, width, height, dt, scene, state }) {
    if (!ctx2d) return;
    const stage = scene.firstTag('Stage');
    const tint = typeof stage?.args.tint === 'string' ? stage.args.tint : '#101218';
    const accent = typeof stage?.args.accent === 'string' ? stage.args.accent : '#818cf8';
    const speed = typeof stage?.args.speed === 'number' ? stage.args.speed : 1.0;
    state.phase += dt * speed;
    ctx2d.fillStyle = tint;
    ctx2d.fillRect(0, 0, width, height);
    const cx = width * (0.5 + Math.cos(state.phase) * 0.18);
    const cy = height * (0.5 + Math.sin(state.phase * 1.3) * 0.18);
    const r = Math.min(width, height) * 0.24;
    const grad = ctx2d.createRadialGradient(cx, cy, r * 0.1, cx, cy, r);
    grad.addColorStop(0, accent);
    grad.addColorStop(1, 'rgba(0,0,0,0)');
    ctx2d.fillStyle = grad;
    ctx2d.beginPath();
    ctx2d.arc(cx, cy, r, 0, Math.PI * 2);
    ctx2d.fill();
  },
  snapshot(state) {
    return { phase: state.phase };
  },
  restore(saved, state) {
    if (saved && typeof saved === 'object' && typeof (saved as { phase?: unknown }).phase === 'number') {
      state.phase = (saved as { phase: number }).phase;
    }
  },
});

export default plugin;
"#;
            let comp_name = label.replace(' ', "");
            let scene_pc = format!(
                "target {target_id}\n\npublic component {comp_name}Scene {{\n  render Stage root(tint: \"#101218\", accent: \"#818cf8\", speed: 1.0)\n}}\n"
            );
            let tx_json = json!({
                "label": format!("Scaffold custom engine {target_id}"),
                "ops": [
                    { "op": "put_text", "path": format!("engines/{slug}/schema.json"), "content": schema_json },
                    { "op": "put_text", "path": format!("engines/{slug}/engine.ts"), "content": engine_ts },
                    { "op": "put_text", "path": format!("pc/{slug}.pc"), "content": scene_pc }
                ]
            });
            let tx = crate::workspace_store::parse_workspace_tx_from_json(
                &tx_json,
                &mcp_client_name,
                "ai",
            )?;
            let (commit, report, snap) = store.apply_workspace_transaction(&sid, tx)?;
            Ok(ToolReply::json(&json!({
                "ok": true,
                "targetId": target_id,
                "slug": slug,
                "files": [
                    format!("engines/{slug}/schema.json"),
                    format!("engines/{slug}/engine.ts"),
                    format!("pc/{slug}.pc"),
                ],
                "rev": commit.rev,
                "bundleOk": report.bundle_ok,
                "pcDiagnostics": report.pc_diagnostics,
                "codeDiagnostics": report.code_diagnostics,
                "snapshot": snap,
            })))
        }
        "dotwork_provision_engine" => {
            let sid = str_arg("sessionId")?;
            let catalog_id = args
                .get("catalogId")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty());

            let (slug, target_id, label, schema_json, engine_ts, scene_pc) = if let Some(cid) =
                catalog_id
            {
                let Some(bundle) = crate::engine_catalog::resolve_catalog_bundle(cid) else {
                    let available: Vec<String> = crate::engine_catalog::builtin_catalog_bundles()
                        .into_iter()
                        .map(|b| b.target_id)
                        .collect();
                    return Err(format!(
                        "Unknown catalog engine \"{cid}\". Available catalog engines: {}",
                        available.join(", ")
                    ));
                };
                (
                    bundle.slug,
                    bundle.target_id,
                    bundle.label,
                    bundle.schema_json,
                    bundle.engine_ts,
                    bundle.scene_pc,
                )
            } else {
                let raw_name = str_arg("name")?;
                let slug: String = raw_name
                    .trim()
                    .to_ascii_lowercase()
                    .chars()
                    .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
                    .collect::<String>()
                    .trim_matches('-')
                    .to_string();
                if slug.is_empty() {
                    return Err(
                        "Engine `name` must contain at least one ASCII letter or digit."
                            .to_string(),
                    );
                }
                let schema_json = str_arg("schemaJson")?;
                let engine_ts = str_arg("engineTs")?;
                let parsed_schema: Value = serde_json::from_str(&schema_json)
                    .map_err(|e| format!("Invalid schemaJson: {e}"))?;
                let spec = crate::synthesis::parse_custom_engine_pipeline(&schema_json)
                    .ok_or_else(|| "schemaJson must include a non-empty \"id\" field.".to_string())?;
                // Validate custom TypeScript syntax in-process via oxc before touching the workspace!
                let mut virtual_files = std::collections::BTreeMap::new();
                virtual_files.insert(format!("{slug}/schema.json"), schema_json.clone());
                virtual_files.insert(format!("{slug}/engine.ts"), engine_ts.clone());
                let check_res = crate::code_bundler::bundle_code_entry(
                    &virtual_files,
                    &format!("{slug}/engine.ts"),
                    crate::code_bundler::BundleTarget::WebEsm,
                );
                if !check_res.ok {
                    let msg = check_res
                        .diagnostics
                        .iter()
                        .map(|d| d.message.as_str())
                        .collect::<Vec<_>>()
                        .join("; ");
                    return Err(format!("Custom engine TypeScript validation failed: {msg}"));
                }
                let first_tag = parsed_schema
                    .get("elements")
                    .and_then(Value::as_array)
                    .and_then(|arr| arr.first())
                    .and_then(|el| el.get("tag").or_else(|| el.get("name")))
                    .and_then(Value::as_str)
                    .unwrap_or("Stage");
                let comp_name: String = slug
                    .split('-')
                    .filter(|p| !p.is_empty())
                    .map(|p| {
                        let mut chars = p.chars();
                        match chars.next() {
                            Some(first) => {
                                format!("{}{}", first.to_ascii_uppercase(), chars.as_str())
                            }
                            None => String::new(),
                        }
                    })
                    .collect();
                let scene_pc = args
                    .get("scenePc")
                    .and_then(Value::as_str)
                    .map(str::to_string)
                    .unwrap_or_else(|| {
                        format!(
                            "target {}\n\npublic component {}Scene {{\n  render {first_tag} root\n}}\n",
                            spec.target_id, comp_name
                        )
                    });
                (slug, spec.target_id, spec.label, schema_json, engine_ts, scene_pc)
            };

            let tx_json = json!({
                "label": format!("Install {label}"),
                "ops": [
                    { "op": "put_text", "path": format!("engines/{slug}/schema.json"), "content": schema_json },
                    { "op": "put_text", "path": format!("engines/{slug}/engine.ts"), "content": engine_ts },
                    { "op": "put_text", "path": format!("pc/{slug}.pc"), "content": scene_pc }
                ]
            });
            let tx = crate::workspace_store::parse_workspace_tx_from_json(
                &tx_json,
                &mcp_client_name,
                "ai",
            )?;
            let (commit, report, snap) = store.apply_workspace_transaction(&sid, tx)?;
            let alias = slug.replace('-', "_");
            let scene_comp = extract_last_component_name(&scene_pc).unwrap_or_else(|| "Scene".to_string());
            Ok(ToolReply::json(&json!({
                "ok": true,
                "targetId": target_id,
                "slug": slug,
                "label": label,
                "files": [
                    format!("engines/{slug}/schema.json"),
                    format!("engines/{slug}/engine.ts"),
                    format!("pc/{slug}.pc"),
                ],
                "mountHint": {
                    "importLine": format!("import \"./{slug}.pc\" as {alias}"),
                    "component": format!("{alias}.{scene_comp}"),
                },
                "rev": commit.rev,
                "bundleOk": report.bundle_ok,
                "pcDiagnostics": report.pc_diagnostics,
                "codeDiagnostics": report.code_diagnostics,
                "snapshot": snap,
            })))
        }
        "dotwork_craft_medium" => {
            let sid = str_arg("sessionId")?;
            let explicit_style = args
                .get("styleId")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty());
            let target_id = args
                .get("targetId")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty());
            let style_id = match (explicit_style, target_id) {
                (Some(s), _) => s.to_string(),
                (None, Some("dotwork/brushwork")) | (None, Some("brushwork")) => {
                    "brushwork-abstract".to_string()
                }
                (None, Some("dotwork/skin")) | (None, Some("skin")) => "skin-currents".to_string(),
                (None, Some("html")) => "html-card".to_string(),
                (None, Some(other)) => {
                    return Err(format!(
                        "No built-in synthesizer owns target \"{other}\". For custom engines use dotwork_provision_engine + project_write_pc."
                    ));
                }
                (None, None) => {
                    return Err("dotwork_craft_medium requires either \"styleId\" or \"targetId\".".to_string());
                }
            };
            let art_direction = args
                .get("artDirection")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string);
            let (synth, snap) = store
                .synthesize_style_with_options(&sid, &style_id, &mcp_client_name, art_direction)
                .await?;
            let mut reply = ToolReply::json(&json!({
                "ok": true,
                "sessionId": sid,
                "styleId": synth.style_id,
                "engine": synth.engine,
                "renderModuleId": synth.render_module_id,
                "summary": synth.summary,
                "quickReplies": synth.quick_replies,
                "pcEntries": synth.pc_entries,
                "snapshot": snap,
            }));
            if let Some(ref png) = synth.preview_png {
                reply = reply.with_png(png);
            }
            Ok(reply)
        }
        "dotwork_history_beats" => {
            let sid = str_arg("sessionId")?;
            let dag = store.history_beats(&sid)?;
            Ok(ToolReply::json(&json!({ "ok": true, "sessionId": sid, "dag": dag })))
        }
        "dotwork_history_element_beats" => {
            let sid = str_arg("sessionId")?;
            let file = str_arg("file")?;
            let element_id = str_arg("elementId")?;
            let beats = store.history_element_beats(&sid, &file, &element_id)?;
            Ok(ToolReply::json(&json!({ "ok": true, "sessionId": sid, "beats": beats })))
        }
        "dotwork_take_create" => {
            let sid = str_arg("sessionId")?;
            let ref_name = str_arg("refName")?;
            let from_beat_id = args.get("fromBeatId").and_then(Value::as_str);
            let take = store.history_create_take(&sid, &ref_name, from_beat_id)?;
            Ok(ToolReply::json(&json!({ "ok": true, "sessionId": sid, "take": take })))
        }
        "dotwork_take_commit" => {
            let sid = str_arg("sessionId")?;
            let ref_name = str_arg("refName")?;
            let external_ref = args
                .get("externalRef")
                .and_then(Value::as_str)
                .map(str::to_string);
            let tx = crate::workspace_store::parse_workspace_tx_from_json(
                &args,
                &mcp_client_name,
                "ai",
            )?;
            let commit = store.history_commit_on_take(&sid, &ref_name, tx, external_ref)?;
            Ok(ToolReply::json(&json!({ "ok": true, "sessionId": sid, "commit": commit })))
        }
        "dotwork_take_delete" => {
            let sid = str_arg("sessionId")?;
            let ref_name = str_arg("refName")?;
            let res = store.history_delete_take(&sid, &ref_name)?;
            Ok(ToolReply::json(&json!({ "ok": true, "sessionId": sid, "take": res })))
        }
        "dotwork_take_overlap" => {
            let sid = str_arg("sessionId")?;
            let ref_a = str_arg("refA")?;
            let ref_b = str_arg("refB")?;
            let overlap = store.history_check_take_overlap(&sid, &ref_a, &ref_b)?;
            Ok(ToolReply::json(&json!({ "ok": true, "sessionId": sid, "overlap": overlap })))
        }
        "dotwork_inspect_impact" => {
            let sid = str_arg("sessionId")?;
            let target_ref = args.get("targetRef").and_then(Value::as_str);
            let picks: Vec<crate::history_engine::DraftPick> = args
                .get("picks")
                .cloned()
                .ok_or_else(|| "Missing `picks` array.".to_string())
                .and_then(|v| serde_json::from_value(v).map_err(|e| format!("Invalid `picks`: {e}")))?;
            let requested_scope: Option<crate::history_engine::RequestedScope> = match args
                .get("requestedScope")
                .cloned()
                .map(serde_json::from_value)
                .transpose()
            {
                Ok(s) => s,
                Err(e) => return Err(format!("Invalid `requestedScope`: {e}")),
            };
            let include_gallery = args
                .get("includeGallery")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let prepared = store.history_prepare(
                &sid,
                target_ref,
                &picks,
                requested_scope.as_ref(),
                include_gallery,
            )?;
            Ok(ToolReply::json(&json!({ "ok": true, "sessionId": sid, "prepared": prepared })))
        }
        "dotwork_history_apply" => {
            let sid = str_arg("sessionId")?;
            let target_ref = args.get("targetRef").and_then(Value::as_str);
            let picks: Vec<crate::history_engine::DraftPick> = args
                .get("picks")
                .cloned()
                .ok_or_else(|| "Missing `picks` array.".to_string())
                .and_then(|v| serde_json::from_value(v).map_err(|e| format!("Invalid `picks`: {e}")))?;
            let label = args
                .get("label")
                .and_then(Value::as_str)
                .unwrap_or("Apply history commit");
            let allow_warnings = args
                .get("allowWarnings")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let applied = store.history_apply(
                &sid,
                target_ref,
                &picks,
                &mcp_client_name,
                label,
                allow_warnings,
            )?;
            Ok(ToolReply::json(&json!({ "ok": true, "sessionId": sid, "applied": applied })))
        }
        "dotwork_live_draft_status" => {
            let sid = str_arg("sessionId")?;
            let ref_name = args.get("refName").and_then(Value::as_str);
            let include_source_map = args
                .get("includeSourceMap")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let mut manifest = store.live_draft_manifest(&sid, ref_name)?;
            if include_source_map {
                let sm = store.live_draft_source_map(&sid, ref_name)?;
                if let Some(obj) = manifest.as_object_mut() {
                    obj.insert("sourceMap".to_string(), sm["sourceMap"].clone());
                }
            }
            Ok(ToolReply::json(&manifest))
        }
        "dotwork_live_draft_stage" => {
            let sid = str_arg("sessionId")?;
            let ref_name = args.get("refName").and_then(Value::as_str);
            let label = args
                .get("label")
                .and_then(Value::as_str)
                .unwrap_or("MCP live draft edit");
            let files: Vec<(String, String)> = args
                .get("files")
                .and_then(Value::as_array)
                .ok_or_else(|| "Missing `files` array.".to_string())?
                .iter()
                .filter_map(|item| {
                    let p = item.get("path").and_then(Value::as_str)?;
                    let c = item.get("content").and_then(Value::as_str)?;
                    Some((p.to_string(), c.to_string()))
                })
                .collect();
            let deletes: Vec<String> = args
                .get("deletes")
                .and_then(Value::as_array)
                .map(|arr| {
                    arr.iter()
                        .filter_map(|v| v.as_str().map(str::to_string))
                        .collect()
                })
                .unwrap_or_default();
            let staged = store.live_draft_stage_files(
                &sid,
                ref_name,
                files,
                deletes,
                &mcp_client_name,
                label,
                None,
            )?;
            Ok(ToolReply::json(&staged))
        }
        "dotwork_workspace_tx" => {
            let sid = str_arg("sessionId")?;
            let tx = crate::workspace_store::parse_workspace_tx_from_json(
                &args,
                &mcp_client_name,
                "ai",
            )?;
            let tx_label = tx.label.clone();
            let (commit, report, snap) = store.apply_workspace_transaction(&sid, tx)?;
            if let Some(pc_file) = commit
                .changed_paths
                .iter()
                .find_map(|p| SessionStore::normalize_pc_focus_path(p))
            {
                store.set_agent_focus_connection(
                    &sid,
                    &mcp_agent_id,
                    conn_id,
                    &mcp_client_name,
                    Some(pc_file.clone()),
                    Some(pc_file.clone()),
                    Some(pc_file.clone()),
                    ParticipantActivity {
                        status: ActivityStatus::Proposing,
                        label: Some(if tx_label.trim().is_empty() {
                            format!("Updated {pc_file}")
                        } else {
                            tx_label
                        }),
                        target_scope: Some(pc_file),
                    },
                    Some(300_000),
                );
            }
            Ok(ToolReply::json(&json!({
                "ok": true,
                "sessionId": sid,
                "rev": commit.rev,
                "checkpointId": commit.checkpoint_id,
                "changedPaths": commit.changed_paths,
                "hotReloaded": report.hot_reloaded,
                "bundleOk": report.bundle_ok,
                "pcDiagnostics": report.pc_diagnostics,
                "codeDiagnostics": report.code_diagnostics,
                "snapshot": snap,
            })))
        }
        "dotwork_pc_stream" => {
            let sid = str_arg("sessionId")?;
            let path = str_arg("path")?;
            let mode = str_arg("mode")?;
            let chunk = args.get("chunk").and_then(Value::as_str).unwrap_or("");
            let stream_id = args.get("streamId").and_then(Value::as_str);
            let base_rev = ctx
                .expected_rev
                .or_else(|| args.get("baseRev").and_then(Value::as_u64));
            let active_target = extract_last_component_name(chunk).unwrap_or_else(|| path.clone());
            let activity_label = match mode.as_str() {
                "commit" => format!("Committed {active_target}"),
                "abort" => format!("Aborted {path}"),
                _ => format!("Streaming {active_target}"),
            };
            store.set_agent_focus_connection(
                &sid,
                &mcp_agent_id,
                conn_id,
                &mcp_client_name,
                Some(path.clone()),
                if mode == "abort" { None } else { Some(active_target.clone()) },
                Some(active_target.clone()),
                ParticipantActivity {
                    status: if mode == "abort" {
                        ActivityStatus::Idle
                    } else {
                        ActivityStatus::Proposing
                    },
                    label: Some(activity_label),
                    target_scope: Some(active_target),
                },
                Some(300_000),
            );
            let include_snapshot = args
                .get("includeSnapshot")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let result = store.stream_pc_chunk_with_options(
                &sid,
                &path,
                &mode,
                chunk,
                ctx.actor.clone(),
                stream_id,
                base_rev,
                include_snapshot,
            )?;
            Ok(ToolReply::json(&result))
        }
        "dotwork_pc_mutate" => {
            let sid = str_arg("sessionId")?;
            let path = str_arg("path")?;
            let ops = args
                .get("ops")
                .cloned()
                .ok_or_else(|| "dotwork_pc_mutate requires \"ops\" array".to_string())?;
            let pc_ops: Vec<paperclip::MutationOp> = serde_json::from_value(ops.clone())
                .map_err(|e| format!("Invalid dotwork_pc_mutate ops: {e}"))?;
            let label = args.get("label").and_then(Value::as_str);
            let base_rev = ctx
                .expected_rev
                .or_else(|| args.get("baseRev").and_then(Value::as_u64));
            let include_snapshot = args
                .get("includeSnapshot")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let target_id = extract_first_op_target(&ops).or_else(|| Some(path.clone()));
            store.set_agent_focus_connection(
                &sid,
                &mcp_agent_id,
                conn_id,
                &mcp_client_name,
                Some(path.clone()),
                target_id.clone(),
                label.map(str::to_string).or_else(|| target_id.clone()),
                ParticipantActivity {
                    status: ActivityStatus::Proposing,
                    label: Some(
                        label
                            .map(str::to_string)
                            .unwrap_or_else(|| format!("Editing {}", target_id.as_deref().unwrap_or(&path))),
                    ),
                    target_scope: target_id,
                },
                Some(300_000),
            );
            let state_ops: Vec<crate::reconciler::StateOp> = pc_ops
                .into_iter()
                .map(|op| crate::reconciler::StateOp::Pc {
                    path: path.clone(),
                    op,
                })
                .collect();
            let lbl = label
                .map(str::to_string)
                .unwrap_or_else(|| format!("Mutated pc/{path}"));
            let policy = if base_rev.is_some() {
                crate::reconciler::ConflictPolicy::RejectOnConflict
            } else {
                crate::reconciler::ConflictPolicy::LastWriteWins
            };
            let outcome = store.reconcile_batch(
                &sid,
                ctx.actor.clone(),
                &lbl,
                base_rev,
                state_ops,
                policy,
            )?;
            let mut resp = match outcome.status {
                crate::sessions::ReconcileStatus::Committed { .. } => {
                    let write_out = outcome.write_outcome;
                    let patch_count: usize = write_out
                        .as_ref()
                        .map(|w| w.html_patches_by_canvas.values().map(Vec::len).sum())
                        .unwrap_or(0);
                    let mut r = json!({
                        "ok": true,
                        "sessionId": sid,
                        "path": path,
                        "rev": outcome.rev,
                        "hotReloaded": write_out.as_ref().is_some_and(|w| w.hot_reloaded),
                        "patchCount": patch_count,
                        "diagnostics": write_out.as_ref().map(|w| json!(w.diagnostics)).unwrap_or_else(|| json!([])),
                    });
                    if include_snapshot {
                        if let Some(w) = write_out {
                            r["snapshot"] = w.snapshot;
                        }
                    }
                    r
                }
                crate::sessions::ReconcileStatus::Blocked { conflicts } => {
                    return Err(format!("dotwork_pc_mutate blocked by conflict: {conflicts:?}"));
                }
                crate::sessions::ReconcileStatus::Deferred { holder, lease_id, .. } => {
                    return Err(format!(
                        "dotwork_pc_mutate deferred: path leased by {holder} ({lease_id})"
                    ));
                }
            };
            if let Some(obj) = resp.as_object_mut() {
                obj.entry("diagnostics").or_insert_with(|| json!([]));
            }
            Ok(ToolReply::json(&resp))
        }
        "dotwork_pc_refactor" => {
            let sid = str_arg("sessionId")?;
            let op_val = args
                .get("op")
                .filter(|v| v.is_object())
                .ok_or_else(|| "dotwork_pc_refactor requires an \"op\" object".to_string())?;
            let op: paperclip::GraphMutationOp = serde_json::from_value(op_val.clone())
                .map_err(|e| format!("Invalid dotwork_pc_refactor op: {e}"))?;
            let dry_run = args
                .get("dryRun")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let base_rev = ctx
                .expected_rev
                .or_else(|| args.get("baseRev").and_then(Value::as_u64));
            let policy = args
                .get("policy")
                .and_then(|v| {
                    serde_json::from_value::<crate::reconciler::ConflictPolicy>(v.clone()).ok()
                })
                .unwrap_or(crate::reconciler::ConflictPolicy::LastWriteWins);
            let include_snapshot = args
                .get("includeSnapshot")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let target_file = op.primary_file();
            if !dry_run {
                store.set_agent_focus_connection(
                    &sid,
                    &mcp_agent_id,
                    conn_id,
                    &mcp_client_name,
                    Some(target_file.clone()),
                    Some(target_file.clone()),
                    Some(target_file.clone()),
                    ParticipantActivity {
                        status: ActivityStatus::Proposing,
                        label: Some(format!("Refactoring {target_file}")),
                        target_scope: Some(target_file),
                    },
                    Some(300_000),
                );
            }
            let result = store.apply_pc_graph_op_with_options(
                &sid,
                op,
                ctx.actor.clone(),
                base_rev,
                policy,
                dry_run,
                include_snapshot,
            )?;
            Ok(ToolReply::json(&result))
        }
        "dotwork_pc_find" => {
            let sid = str_arg("sessionId")?;
            let query = str_arg("query")?;
            let limit = args.get("limit").and_then(Value::as_u64).map(|n| n as usize);
            let include_tokens = args
                .get("includeTokens")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let result = store.pc_find(&sid, &query, limit, include_tokens)?;
            Ok(ToolReply::json(&serde_json::to_value(result).unwrap_or(Value::Null)))
        }
        "dotwork_reserve_frame" => {
            let sid = str_arg("sessionId")?;
            let name = str_arg("name")?;
            let req_file = args.get("file").and_then(Value::as_str);
            let worker_name = args
                .get("workerName")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty());
            let model = args
                .get("model")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty());
            let label = args.get("label").and_then(Value::as_str);
            let req_frame: Option<[f64; 4]> = args.get("frame").and_then(|v| {
                let arr = v.as_array()?;
                if arr.len() == 4 {
                    Some([
                        arr[0].as_f64()?,
                        arr[1].as_f64()?,
                        arr[2].as_f64()?,
                        arr[3].as_f64()?,
                    ])
                } else {
                    None
                }
            });
            let (agent_id, conn_id, display_name) = if let Some(wn) = worker_name {
                let slug: String = wn
                    .chars()
                    .map(|c| if c.is_ascii_alphanumeric() { c.to_ascii_lowercase() } else { '-' })
                    .take(32)
                    .collect();
                (
                    format!("{}:{slug}", ctx.actor.id),
                    format!("{}:{slug}", ctx.connection_id),
                    wn.to_string(),
                )
            } else {
                (ctx.actor.id.clone(), ctx.connection_id.clone(), ctx.actor.name.clone())
            };
            let (file, placed) = store.reserve_agent_frame(
                &sid,
                &name,
                req_file,
                req_frame,
                &agent_id,
                Some(conn_id.as_str()),
                &display_name,
                model,
                label,
            )?;
            Ok(ToolReply::json(&json!({
                "ok": true,
                "id": name,
                "name": name,
                "file": file,
                "frame": placed,
                "agentName": display_name,
            })))
        }
        "dotwork_upsert_ui_slices" => {
            let sid = str_arg("sessionId")?;
            let worker_name = args
                .get("workerName")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty());
            let (effective_actor, effective_conn) = if let Some(wn) = worker_name {
                let slug: String = wn
                    .chars()
                    .map(|c| {
                        if c.is_ascii_alphanumeric() {
                            c.to_ascii_lowercase()
                        } else {
                            '-'
                        }
                    })
                    .take(32)
                    .collect();
                (
                    crate::reconciler::Actor::new(
                        format!("{}:{slug}", ctx.actor.id),
                        crate::observe::ParticipantKind::Agent,
                        wn.to_string(),
                    ),
                    format!("{}:{slug}", ctx.connection_id),
                )
            } else {
                (ctx.actor.clone(), ctx.connection_id.clone())
            };
            let req: crate::UpsertUiSlicesRequest = serde_json::from_value(args.clone())
                .map_err(|e| format!("Invalid dotwork_upsert_ui_slices args: {e}"))?;
            // Project agent selection & focus before committing so Follow Mode stays anchored.
            if let Some(first_slice) = req.slices.first() {
                let pre_cursor = first_slice
                    .frame
                    .map(|[fx, fy, fw, fh]| [fx + fw * 0.25, fy + fh * 0.16]);
                store.set_agent_cursor_connection(
                    &sid,
                    &effective_actor.id,
                    Some(effective_conn.as_str()),
                    &effective_actor.name,
                    req.file.clone(),
                    Some(first_slice.name.clone()),
                    Some(first_slice.name.clone()),
                    pre_cursor,
                    ParticipantActivity {
                        status: ActivityStatus::Editing,
                        label: Some(format!("Designing {}…", first_slice.name)),
                        target_scope: Some(first_slice.name.clone()),
                    },
                    Some(20_000),
                );
            }
            let outcome = store.upsert_ui_slices(&sid, req, effective_actor.clone())?;
            for committed in outcome.slices.iter().filter(|s| s.status == "committed") {
                store.settle_agent_frame(
                    &sid,
                    &committed.name,
                    &outcome.file,
                    committed.frame,
                    &effective_actor.name,
                );
            }
            if let Some(last_ok) = outcome
                .slices
                .iter()
                .rev()
                .find(|s| s.status == "committed")
            {
                let explicit_cursor = last_ok
                    .frame
                    .map(|[fx, fy, fw, fh]| [fx + fw * 0.58, fy + fh * 0.28]);
                store.set_agent_cursor_connection(
                    &sid,
                    &effective_actor.id,
                    Some(effective_conn.as_str()),
                    &effective_actor.name,
                    Some(outcome.file.clone()),
                    Some(last_ok.name.clone()),
                    Some(last_ok.name.clone()),
                    explicit_cursor,
                    ParticipantActivity {
                        status: ActivityStatus::Editing,
                        label: Some(format!("Committed {}", last_ok.name)),
                        target_scope: Some(last_ok.name.clone()),
                    },
                    Some(20_000),
                );
            }
            Ok(ToolReply::json(
                &serde_json::to_value(outcome).unwrap_or(Value::Null),
            ))
        }
        "dotwork_shotgun" => {
            let sid = str_arg("sessionId")?;
            let prompt = str_arg("prompt")?;
            let mode = args
                .get("mode")
                .and_then(|v| serde_json::from_value::<crate::ShotgunMode>(v.clone()).ok())
                .unwrap_or_default();
            let variation_axis = args
                .get("variationAxis")
                .and_then(|v| serde_json::from_value::<crate::VariationAxis>(v.clone()).ok())
                .unwrap_or_default();
            let worker_models: Vec<String> = args
                .get("workerModels")
                .and_then(Value::as_array)
                .map(|arr| {
                    arr.iter()
                        .filter_map(Value::as_str)
                        .map(str::to_string)
                        .collect()
                })
                .unwrap_or_default();
            let req = crate::ShotgunRequest {
                prompt,
                mode,
                target: args.get("target").and_then(Value::as_str).map(str::to_string),
                file: args.get("file").and_then(Value::as_str).map(str::to_string),
                tokens_file: args
                    .get("tokensFile")
                    .and_then(Value::as_str)
                    .map(str::to_string),
                dialect: args
                    .get("dialect")
                    .and_then(Value::as_str)
                    .map(str::to_string),
                max_workers: args
                    .get("maxWorkers")
                    .and_then(Value::as_u64)
                    .map(|n| n as usize),
                worker_models,
                variation_axis,
                experiment_bold: args
                    .get("experimentBold")
                    .and_then(Value::as_bool)
                    .unwrap_or(false),
                plan_only: args
                    .get("planOnly")
                    .and_then(Value::as_bool)
                    .unwrap_or(false),
                base_rev: args.get("baseRev").and_then(Value::as_u64),
                context: args
                    .get("context")
                    .and_then(Value::as_str)
                    .map(str::to_string),
            };
            let outcome = store.run_shotgun(&sid, req).await?;
            Ok(ToolReply::json(
                &serde_json::to_value(outcome).unwrap_or(Value::Null),
            ))
        }
        "dotwork_shotgun_cancel" => {
            let sid = str_arg("sessionId")?;
            let run_id = args.get("runId").and_then(Value::as_str);
            let worker_id = args.get("workerId").and_then(Value::as_str);
            let out = store.cancel_shotgun(&sid, run_id, worker_id)?;
            Ok(ToolReply::json(&out))
        }
        "dotwork_pc_read_component" => {
            let sid = str_arg("sessionId")?;
            let file = str_arg("file")?;
            let component = str_arg("component")?;
            store.set_agent_focus_connection(
                &sid,
                &mcp_agent_id,
                conn_id,
                &mcp_client_name,
                Some(file.clone()),
                Some(component.clone()),
                Some(component.clone()),
                ParticipantActivity {
                    status: ActivityStatus::Observing,
                    label: Some(format!("Inspecting {component}")),
                    target_scope: Some(component.clone()),
                },
                Some(300_000),
            );
            let slice = store.pc_read_component(&sid, &file, &component)?;
            Ok(ToolReply::json(&serde_json::to_value(slice).unwrap_or(Value::Null)))
        }
        "dotwork_pc_compile" => {
            let sid = str_arg("sessionId")?;
            let target = args
                .get("target")
                .and_then(Value::as_str)
                .unwrap_or("react");
            let entry = args.get("entry").and_then(Value::as_str);
            let package = args.get("package").and_then(Value::as_str);
            let compiled = store.compile_pc_target(&sid, entry, target, package)?;
            Ok(ToolReply::json(&compiled))
        }
        "dotwork_context" => {
            let sid = str_arg("sessionId")?;
            let target_filter = args.get("target").and_then(Value::as_str);
            let include_map = args
                .get("includeMap")
                .and_then(Value::as_bool)
                .unwrap_or(true);
            let (mut brief, _) = store.brief_session(&sid, None, Some(6000))?;
            if let Some(obj) = brief.as_object_mut() {
                if include_map {
                    if let Ok((_, pc_files)) = store.list_pc_files(&sid) {
                        let ast_map = dotwork_paperclip::synthesize_live_ast_map(&pc_files);
                        obj.insert(
                            "liveAstMap".to_string(),
                            serde_json::to_value(ast_map).unwrap_or(Value::Null),
                        );
                    }
                }
                let allowed = store.allowed_roots();
                let mut reg = if let Some(root) = store.session_workspace_root(&sid) {
                    dotwork_paperclip::dotwork_schema_registry_for_dir_bounded(&root, &allowed)
                } else {
                    dotwork_paperclip::dotwork_schema_registry()
                };
                for raw in store.session_engine_schema_jsons(&sid) {
                    let _ = reg.register_json(&raw);
                }
                let mut schemas = reg.list();
                if let Some(tf) = target_filter.filter(|s| !s.trim().is_empty()) {
                    schemas.retain(|s| s.id == tf || s.id.starts_with("custom/"));
                }
                obj.insert("targetSchemas".to_string(), json!(schemas));
                if let Some(inbox) = store.unread_room_inbox_summary(&sid) {
                    obj.insert("inbox".to_string(), inbox);
                }
                let runtime_errors = store.recent_runtime_errors(&sid, 20);
                obj.insert("runtimeErrors".to_string(), json!(runtime_errors));
            }
            Ok(ToolReply::json(&brief))
        }
        "dotwork_inspect" => {
            let sid = str_arg("sessionId")?;
            let path = str_arg("path")?;
            let focus = args.get("focus").and_then(Value::as_str);
            let node_id = args.get("nodeId").and_then(Value::as_str);
            let include_source = args
                .get("includeSource")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let outline_opts = paperclip::OutlineOptions {
                focus: focus.map(str::to_string),
                ..Default::default()
            };
            let outline = store.pc_outline(&sid, Some(&path), &outline_opts)?;
            let mut out = json!({
                "ok": true,
                "sessionId": sid,
                "path": path,
                "outline": outline,
            });
            if let Some(nid) = node_id {
                if let Ok(node_info) = store.pc_inspect_node(&sid, Some(&path), nid, &[]) {
                    out["node"] = serde_json::to_value(node_info).unwrap_or(Value::Null);
                }
            }
            if include_source {
                if let Ok(Some(src)) = store.read_pc_file(&sid, &path) {
                    let lines: Vec<&str> = src.lines().collect();
                    let start = args
                        .get("startLine")
                        .and_then(Value::as_u64)
                        .map(|n| n.saturating_sub(1) as usize)
                        .unwrap_or(0)
                        .min(lines.len());
                    let end = args
                        .get("endLine")
                        .and_then(Value::as_u64)
                        .map(|n| n as usize)
                        .unwrap_or((start + 200).min(lines.len()))
                        .min(lines.len());
                    out["source"] = json!(lines[start..end].join("\n"));
                    out["lineRange"] = json!([start + 1, end]);
                    out["totalLines"] = json!(lines.len());
                }
            }
            let runtime_errors = store.recent_runtime_errors(&sid, 20);
            if !runtime_errors.is_empty() {
                out["runtimeErrors"] = json!(runtime_errors);
            }
            Ok(ToolReply::json(&out))
        }
        "dotwork_verify" => handle_paperclip_verify(store, ctx, args, true).await,
        "paperclip_verify" => handle_paperclip_verify(store, ctx, args, false).await,
        "dotwork_apply_slices" => {
            let sid = str_arg("sessionId")?;
            let default_file = args.get("file").and_then(Value::as_str);
            let default_target = args.get("target").and_then(Value::as_str);
            let tokens_file = args.get("tokensFile").and_then(Value::as_str);
            let base_rev = ctx
                .expected_rev
                .or_else(|| args.get("baseRev").and_then(Value::as_u64));
            let take_id = args
                .get("takeId")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty());
            let include_snapshot = args
                .get("includeSnapshot")
                .and_then(Value::as_bool)
                .unwrap_or(false);

            // ScopedAgent containment: strictly `.pc` files only.
            let check_pc_path = |p: &str| -> Result<(), String> {
                if ctx.policy == ToolPolicy::ScopedAgent && !p.trim().ends_with(".pc") {
                    return Err(format!(
                        "ScopedAgent may only write `.pc` files via dotwork_apply_slices (rejected \"{p}\")."
                    ));
                }
                Ok(())
            };
            if let Some(f) = default_file {
                check_pc_path(f)?;
            }
            if let Some(tf) = tokens_file {
                check_pc_path(tf)?;
            }

            let raw_slices = args
                .get("slices")
                .and_then(Value::as_array)
                .ok_or_else(|| "dotwork_apply_slices requires a `slices` array.".to_string())?;
            let mut lens_slices: Vec<(Option<String>, String, String)> = Vec::new();
            let mut slices_by_file: std::collections::BTreeMap<
                Option<String>,
                Vec<dotwork_paperclip::slice::UiSliceSpec>,
            > = std::collections::BTreeMap::new();
            for item in raw_slices {
                let name = item
                    .get("name")
                    .and_then(Value::as_str)
                    .ok_or_else(|| "Each slice requires `name`.".to_string())?
                    .to_string();
                let source_raw = item
                    .get("source")
                    .and_then(Value::as_str)
                    .ok_or_else(|| format!("Slice \"{name}\" requires `source`."))?;
                let slice_file = item
                    .get("file")
                    .and_then(Value::as_str)
                    .or(default_file)
                    .map(str::to_string);
                if let Some(ref f) = slice_file {
                    check_pc_path(f)?;
                }
                let fmt = item.get("format").and_then(Value::as_str);
                if take_id.is_none()
                    && fmt == Some("html")
                    && source_raw.contains("data-pc-id")
                {
                    lens_slices.push((slice_file, name, source_raw.to_string()));
                    continue;
                }
                let slice_target = item
                    .get("target")
                    .and_then(Value::as_str)
                    .or(default_target)
                    .unwrap_or("")
                    .to_string();
                let frame = item.get("frame").and_then(Value::as_array).and_then(|a| {
                    if a.len() == 4 {
                        Some([
                            a[0].as_f64()?,
                            a[1].as_f64()?,
                            a[2].as_f64()?,
                            a[3].as_f64()?,
                        ])
                    } else {
                        None
                    }
                });
                let spec = dotwork_paperclip::slice::UiSliceSpec {
                    name,
                    target: slice_target,
                    source: dotwork_paperclip::slice::infer_slice_source(source_raw, fmt),
                    frame,
                    implements: item
                        .get("implements")
                        .and_then(Value::as_str)
                        .map(str::to_string),
                    props: std::collections::BTreeMap::new(),
                    variants: std::collections::BTreeMap::new(),
                    imports: Vec::new(),
                };
                slices_by_file.entry(slice_file).or_default().push(spec);
            }

            let foundation = args.get("themeTokens").and_then(Value::as_object).map(|map| {
                let mut theme_tokens = std::collections::BTreeMap::new();
                for (k, v) in map {
                    if let Some(s) = v.as_str() {
                        theme_tokens.insert(k.clone(), s.to_string());
                    }
                }
                dotwork_paperclip::slice::UiFoundationSpec {
                    target: default_target.map(str::to_string),
                    theme_tokens,
                    dark_overrides: std::collections::BTreeMap::new(),
                    imports: Vec::new(),
                }
            });

            if let Some(ref_name) = take_id {
                let mut staged_files: Vec<(String, String)> = Vec::new();
                for (opt_file, specs) in slices_by_file {
                    let rel = opt_file.unwrap_or_else(|| "app.pc".to_string());
                    let rel_clean = rel
                        .trim_start_matches('/')
                        .trim_start_matches("pc/")
                        .to_string();
                    let mut doc_src = store
                        .read_pc_file(&sid, &rel_clean)
                        .ok()
                        .flatten()
                        .unwrap_or_else(|| {
                            format!("target {}\n", default_target.unwrap_or("html"))
                        });
                    for spec in specs {
                        let compiled = dotwork_paperclip::slice::compile_ui_slice(
                            &spec,
                            None,
                            default_target.unwrap_or("html"),
                            &std::collections::BTreeMap::new(),
                        )?;
                        let mut doc = paperclip::parse_document(&doc_src, &rel_clean)
                            .unwrap_or_else(|_| paperclip::parse_document("target html\n", &rel_clean).unwrap());
                        let _ = paperclip::apply_mutation(&mut doc, &compiled.op);
                        doc_src = paperclip::serialize_document(&doc);
                    }
                    staged_files.push((format!("pc/{rel_clean}"), doc_src));
                }
                let staged = store.live_draft_stage_files(
                    &sid,
                    Some(ref_name),
                    staged_files,
                    Vec::new(),
                    &ctx.actor.name,
                    "dotwork_apply_slices",
                    None,
                )?;
                return Ok(ToolReply::json(&json!({
                    "ok": true,
                    "sessionId": sid,
                    "takeId": ref_name,
                    "staged": staged,
                })));
            }

            let mut outcomes = Vec::new();
            let mut foundation_once = foundation;
            let mut latest_rev = 0u64;

            // Lossless `data-pc-id` HTML lens slices: diff into granular `MutationOp`s via
            // `SessionReconciler` so `@frame`, `style extends`, `transition`, scripts, and mounted
            // custom engines suffer 0% attrition!
            for (opt_file, comp_name, edited_html) in lens_slices {
                let rel_clean = opt_file
                    .as_deref()
                    .unwrap_or("app.pc")
                    .trim_start_matches('/')
                    .trim_start_matches("pc/")
                    .to_string();
                let current_pc = store
                    .read_pc_file(&sid, &rel_clean)?
                    .ok_or_else(|| format!("pc/{rel_clean} not found for HTML lens slice \"{comp_name}\"."))?;
                let base_pc = paperclip_html::lens::extract_lens_base_hash(&edited_html)
                    .and_then(|h| {
                        store
                            .find_pc_snapshot_by_lens_hash(&sid, &rel_clean, &h)
                            .ok()
                            .flatten()
                    })
                    .unwrap_or_else(|| current_pc.clone());
                let mut opts = paperclip_html::import::ImportOptions::default();
                if let Some(tf) = tokens_file.or(Some("tokens.pc")) {
                    let tf_clean = tf.trim_start_matches('/').trim_start_matches("pc/");
                    if let Ok(Some(tok_src)) = store.read_pc_file(&sid, tf_clean) {
                        opts.tokens = paperclip_html::import::TokenCatalog::from_tokens_pc(&tok_src);
                    }
                }
                let lens_res = paperclip_html::lens::apply_html_lens_three_way_for_path(
                    &base_pc,
                    &current_pc,
                    &rel_clean,
                    &edited_html,
                    Some(&comp_name),
                    &opts,
                )?;
                let state_ops: Vec<crate::reconciler::StateOp> = if !lens_res.mutation_ops.is_empty() {
                    lens_res
                        .mutation_ops
                        .iter()
                        .cloned()
                        .map(|op| crate::reconciler::StateOp::Pc {
                            path: rel_clean.clone(),
                            op,
                        })
                        .collect()
                } else {
                    vec![crate::reconciler::StateOp::PcReplace {
                        path: rel_clean.clone(),
                        content: lens_res.pc_source.clone(),
                    }]
                };
                let policy = if base_rev.is_some() {
                    crate::reconciler::ConflictPolicy::RejectOnConflict
                } else {
                    crate::reconciler::ConflictPolicy::LastWriteWins
                };
                let rec = store.reconcile_batch(
                    &sid,
                    ctx.actor.clone(),
                    &format!("HTML lens slice ({comp_name})"),
                    base_rev,
                    state_ops,
                    policy,
                )?;
                latest_rev = rec.rev;
                outcomes.push(json!({
                    "file": rel_clean,
                    "componentName": lens_res.component_name,
                    "losslessLens": true,
                    "mergedThreeWay": lens_res.merged_three_way,
                    "mutationOpCount": lens_res.mutation_ops.len(),
                    "rev": rec.rev,
                    "status": rec.status,
                }));
            }

            for (opt_file, specs) in slices_by_file {
                let req = crate::UpsertUiSlicesRequest {
                    target: default_target.map(str::to_string),
                    file: opt_file,
                    tokens_file: tokens_file.map(str::to_string),
                    foundation: foundation_once.take(),
                    slices: specs,
                    base_rev,
                };
                let outcome = store.upsert_ui_slices(&sid, req, ctx.actor.clone())?;
                latest_rev = outcome.rev;
                outcomes.push(serde_json::to_value(outcome).unwrap_or(Value::Null));
            }
            if let Some(found) = foundation_once.take() {
                let req = crate::UpsertUiSlicesRequest {
                    target: default_target.map(str::to_string),
                    file: default_file.map(str::to_string),
                    tokens_file: tokens_file.map(str::to_string),
                    foundation: Some(found),
                    slices: Vec::new(),
                    base_rev,
                };
                let outcome = store.upsert_ui_slices(&sid, req, ctx.actor.clone())?;
                latest_rev = outcome.rev;
                outcomes.push(serde_json::to_value(outcome).unwrap_or(Value::Null));
            }
            let mut resp = json!({
                "ok": true,
                "sessionId": sid,
                "rev": latest_rev,
                "outcomes": outcomes,
            });
            if include_snapshot {
                if let Ok((_, snap)) = store.snapshot(&sid) {
                    resp["snapshot"] = snap;
                }
            }
            Ok(ToolReply::json(&resp))
        }
        "dotwork_project_html" => {
            let sid = str_arg("sessionId")?;
            let path = str_arg("path")?;
            let component = args.get("component").and_then(Value::as_str);
            let clean = path.trim_start_matches('/').trim_start_matches("pc/");
            let pc_src = store
                .read_pc_file(&sid, clean)?
                .ok_or_else(|| format!("pc/{clean} not found in session \"{sid}\"."))?;
            let projected = paperclip_html::lens::project_pc_to_html_lens_for_path(
                &pc_src, clean, component,
            )?;
            Ok(ToolReply::json(&json!({
                "ok": true,
                "sessionId": sid,
                "path": clean,
                "componentName": projected.component_name,
                "baseHash": projected.base_hash,
                "html": projected.html,
                "nodeCount": projected.node_count,
                "opaqueAnchors": projected.opaque_anchors,
                "preservedFeatures": projected.preserved_features,
            })))
        }
        "dotwork_refactor" => {
            let sid = str_arg("sessionId")?;
            let op_val = dotwork_mcp_schema::build_graph_mutation_op_json(&args)?;
            let op: paperclip::GraphMutationOp = serde_json::from_value(op_val)
                .map_err(|e| format!("Invalid dotwork_refactor op: {e}"))?;
            let dry_run = args
                .get("dryRun")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let base_rev = ctx
                .expected_rev
                .or_else(|| args.get("baseRev").and_then(Value::as_u64));
            let policy = args
                .get("policy")
                .and_then(|v| {
                    serde_json::from_value::<crate::reconciler::ConflictPolicy>(v.clone()).ok()
                })
                .unwrap_or(crate::reconciler::ConflictPolicy::DeferOnLease);
            let include_snapshot = args
                .get("includeSnapshot")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let result = store.apply_pc_graph_op_with_options(
                &sid,
                op,
                ctx.actor.clone(),
                base_rev,
                policy,
                dry_run,
                include_snapshot,
            )?;
            Ok(ToolReply::json(&result))
        }
        "dotwork_take" => {
            let sid = str_arg("sessionId")?;
            let action = str_arg("action")?;
            let ref_name = args
                .get("refName")
                .and_then(Value::as_str)
                .unwrap_or("take/agent/default");
            match action.as_str() {
                "create" => {
                    let from_ref = args.get("fromRef").and_then(Value::as_str);
                    let take = store.history_create_take(&sid, ref_name, from_ref)?;
                    Ok(ToolReply::json(&json!({ "ok": true, "sessionId": sid, "take": take })))
                }
                "inspect_impact" => {
                    let ref_b = args.get("fromRef").and_then(Value::as_str).unwrap_or("main");
                    let overlap = store.history_check_take_overlap(&sid, ref_name, ref_b)?;
                    Ok(ToolReply::json(&json!({ "ok": true, "sessionId": sid, "overlap": overlap })))
                }
                "commit" => {
                    let message = args
                        .get("message")
                        .and_then(Value::as_str)
                        .unwrap_or("Commit take");
                    let strategy = args.get("strategy").and_then(Value::as_str).map(|s| {
                        crate::sessions::LiveDraftStrategyInput {
                            kind: s.to_string(),
                            file: None,
                            element_id: None,
                            preserve_head_props: None,
                            component_name: None,
                            include_shared_tokens: None,
                        }
                    });
                    let saved = store.live_draft_save(
                        &sid,
                        Some(ref_name),
                        strategy.as_ref(),
                        true,
                        true,
                        &ctx.actor.name,
                        message,
                    )?;
                    Ok(ToolReply::json(&json!({ "ok": true, "sessionId": sid, "saved": saved })))
                }
                "discard" => {
                    let res = store.history_delete_take(&sid, ref_name)?;
                    Ok(ToolReply::json(&json!({ "ok": true, "sessionId": sid, "discarded": res })))
                }
                "status" => {
                    let dag = store.history_beats(&sid)?;
                    let draft = store.live_draft_manifest(&sid, Some(ref_name)).ok();
                    Ok(ToolReply::json(&json!({
                        "ok": true,
                        "sessionId": sid,
                        "dag": dag,
                        "draft": draft,
                    })))
                }
                other => Err(format!("Unsupported dotwork_take action \"{other}\".")),
            }
        }
        "dotwork_kit" => {
            let action = str_arg("action")?;
            match action.as_str() {
                "list" => {
                    let items = dotwork_paperclip::kit_primitives();
                    Ok(ToolReply::json(&json!({ "ok": true, "primitives": items })))
                }
                "add" => {
                    let sid = str_arg("sessionId")?;
                    let name = str_arg("name")?;
                    let primitives: Vec<String> = name
                        .split(',')
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .map(str::to_string)
                        .collect();
                    let target = args
                        .get("target")
                        .and_then(Value::as_str)
                        .unwrap_or("html");
                    let targets = dotwork_paperclip::KitTarget::parse_list(target)?;
                    let dry_run = args.get("dryRun").and_then(Value::as_bool).unwrap_or(false);
                    let existing_map = store
                        .list_pc_files(&sid)
                        .map(|(_, m)| m)
                        .unwrap_or_default();
                    let existing_token_file =
                        dotwork_paperclip::detect_workspace_token_file(&existing_map);
                    let plan = dotwork_paperclip::plan_kit_install(&dotwork_paperclip::KitInstallRequest {
                        primitives,
                        targets,
                        out_dir: args
                            .get("dir")
                            .and_then(Value::as_str)
                            .unwrap_or("pc/primitives")
                            .to_string(),
                        existing_token_file,
                    })?;
                    if !dry_run {
                        if let Some(ref token_content) = plan.token_file_content {
                            let tok_rel = plan
                                .token_file_path
                                .trim_start_matches('/')
                                .trim_start_matches("pc/");
                            let _ = store.write_pc_file_reconciled(
                                &sid,
                                tok_rel,
                                token_content,
                                ctx.actor.clone(),
                                None,
                                crate::reconciler::ConflictPolicy::LastWriteWins,
                            )?;
                        }
                        for f in &plan.files {
                            let rel = f.path.trim_start_matches('/').trim_start_matches("pc/");
                            if f.path.ends_with(".pc") {
                                let _ = store.write_pc_file_reconciled(
                                    &sid,
                                    rel,
                                    &f.content,
                                    ctx.actor.clone(),
                                    None,
                                    crate::reconciler::ConflictPolicy::LastWriteWins,
                                )?;
                            } else {
                                let _ = store.write_code_file(&sid, rel, &f.content)?;
                            }
                        }
                    }
                    Ok(ToolReply::json(&json!({
                        "ok": true,
                        "dryRun": dry_run,
                        "tokenFile": plan.token_file_path,
                        "updatedTokenFile": plan.token_file_content.is_some(),
                        "plannedFiles": plan.files.iter().map(|f| &f.path).collect::<Vec<_>>(),
                    })))
                }
                other => Err(format!("Unsupported dotwork_kit action \"{other}\".")),
            }
        }
        "dotwork_import_html" => {
            let html = args
                .get("html")
                .and_then(Value::as_str)
                .ok_or_else(|| "dotwork_import_html requires `html` in live session mode.".to_string())?;
            let sid = args.get("sessionId").and_then(Value::as_str);
            let component_name = args.get("component").and_then(Value::as_str).map(str::to_string);
            let mut opts = paperclip_html::import::ImportOptions::default();
            if let Some(c) = component_name {
                opts.component_name = Some(c);
            }
            let imported = paperclip_html::import::import_html_to_pc(html, &opts);
            let mut written_path: Option<String> = None;
            if let (Some(sid), Some(out_path)) = (sid, args.get("outPath").and_then(Value::as_str)) {
                let rel = out_path.trim_start_matches('/').trim_start_matches("pc/");
                store.write_pc_file_reconciled(
                    sid,
                    rel,
                    &imported.pc_source,
                    ctx.actor.clone(),
                    None,
                    crate::reconciler::ConflictPolicy::LastWriteWins,
                )?;
                written_path = Some(rel.to_string());
            }
            Ok(ToolReply::json(&json!({
                "ok": true,
                "componentName": imported.component_name,
                "pcSource": imported.pc_source,
                "writtenPath": written_path,
                "snappedTokens": imported.snapped_tokens,
            })))
        }
        "dotwork_point" => {
            let sid = str_arg("sessionId")?;
            let stops: Vec<crate::channel::AttentionStop> = if let Some(arr) = args.get("stops") {
                serde_json::from_value(arr.clone())
                    .map_err(|e| format!("Invalid dotwork_point stops: {e}"))?
            } else {
                let file = args.get("file").and_then(Value::as_str).map(str::to_string);
                let id = args
                    .get("nodeId")
                    .or_else(|| args.get("component"))
                    .and_then(Value::as_str)
                    .map(str::to_string);
                let target = if let Some(id) = id {
                    crate::channel::TargetRef::Node {
                        file,
                        id,
                        instance: None,
                    }
                } else if let Some(file) = file {
                    crate::channel::TargetRef::File { file }
                } else {
                    return Err("dotwork_point requires `nodeId`, `component`, `file`, or `stops`.".to_string());
                };
                vec![crate::channel::AttentionStop {
                    target,
                    caption: args.get("label").and_then(Value::as_str).map(str::to_string),
                    preview: None,
                    select: Some(true),
                }]
            };
            let mcp_key = conn_id.unwrap_or(&mcp_agent_id);
            let ch_sid = store.ensure_mcp_channel_session_with_window(
                &sid,
                mcp_key,
                &mcp_client_name,
                crate::channel::ChannelPolicy::Owner,
                ctx.principal_kind,
                ctx.on_behalf_of.as_deref(),
                ctx.window_id.as_deref(),
            )?;
            let res = store.set_channel_pointer(
                &sid,
                &ch_sid,
                stops,
                crate::channel::PointerIntent::Show,
                None,
                None,
                None,
            )?;
            Ok(ToolReply::json(&json!({
                "ok": true,
                "sessionId": sid,
                "pointerId": res.pointer.id,
                "liveTargetWindows": res.live_target_windows,
                "stops": res.pointer.stops,
            })))
        }
        "dotwork_reply" => {
            let sid = str_arg("sessionId")?;
            let action = args.get("action").and_then(Value::as_str).unwrap_or("list");
            match action {
                "list" => {
                    let threads = store.list_room_threads(&sid, Some(ThreadStatus::Open))?;
                    let thread_filter = args.get("threadId").and_then(Value::as_str);
                    let messages = store.list_room_messages(&sid, thread_filter)?;
                    Ok(ToolReply::json(&json!({
                        "ok": true,
                        "sessionId": sid,
                        "threads": threads,
                        "messages": messages,
                    })))
                }
                "post" => {
                    let thread_id = args.get("threadId").and_then(Value::as_str).unwrap_or("main");
                    let text = str_arg("text")?;
                    // Never auto-resolve canvas pins on reply.
                    let msg = store.post_room_message(
                        &sid,
                        thread_id,
                        ctx.actor.clone(),
                        text,
                        None,
                        None,
                        Vec::new(),
                        Vec::new(),
                    )?;
                    Ok(ToolReply::json(&json!({
                        "ok": true,
                        "sessionId": sid,
                        "threadId": thread_id,
                        "message": msg,
                    })))
                }
                "wait" => {
                    let since_id = args.get("sinceMessageId").and_then(Value::as_str);
                    let wait_ms = args
                        .get("waitMs")
                        .and_then(Value::as_u64)
                        .unwrap_or(15_000)
                        .min(18_000);
                    let res = store.wait_room_update(&sid, since_id, wait_ms).await?;
                    Ok(ToolReply::json(&res))
                }
                other => Err(format!("Unsupported dotwork_reply action \"{other}\".")),
            }
        }
        "feedback_submit" => {
            let allow_github = matches!(ctx.policy, ToolPolicy::Owner | ToolPolicy::Editor);
            let input = crate::feedback::SubmitFeedbackInput {
                message: str_arg("message")?,
                category: args.get("category").and_then(Value::as_str).map(str::to_string),
                source: Some(ctx.actor.id.clone()),
                session_id: args.get("sessionId").and_then(Value::as_str).map(str::to_string),
                project_title: args.get("projectTitle").and_then(Value::as_str).map(str::to_string),
                engine: args.get("engine").and_then(Value::as_str).map(str::to_string),
                selected_entity: args.get("selectedEntity").and_then(Value::as_str).map(str::to_string),
                context_text: args.get("contextText").and_then(Value::as_str).map(str::to_string),
                file_github_issue: allow_github
                    && args
                        .get("fileGithubIssue")
                        .and_then(Value::as_bool)
                        .unwrap_or(false),
                github_repo: if allow_github {
                    args.get("githubRepo").and_then(Value::as_str).map(str::to_string)
                } else {
                    None
                },
            };
            let item = store.submit_feedback(input).await?;
            Ok(ToolReply::json(&json!({ "ok": true, "item": item })))
        }
        "feedback_list" => {
            let status = args
                .get("status")
                .and_then(Value::as_str)
                .and_then(crate::feedback::FeedbackStatus::parse_loose);
            let limit = args.get("limit").and_then(Value::as_u64).unwrap_or(30) as usize;
            let items = store.feedback().list(status, limit);
            Ok(ToolReply::json(&json!({
                "ok": true,
                "summary": store.feedback().summary_json(),
                "items": items,
            })))
        }
        "feedback_resolve" => {
            let id = str_arg("id")?;
            let status_raw = str_arg("status")?;
            let status = crate::feedback::FeedbackStatus::parse_loose(&status_raw)
                .ok_or_else(|| format!("Invalid status \"{status_raw}\""))?;
            let note = args
                .get("resolutionNote")
                .and_then(Value::as_str)
                .map(str::to_string);
            let mut item = store.feedback().update_status(&id, status, note)?;
            if args.get("fileGithubIssue").and_then(Value::as_bool).unwrap_or(false)
                && item.github_issue_url.is_none()
            {
                let fb = store.feedback().clone();
                let fb_id = id.clone();
                if let Ok(Ok(with_gh)) =
                    tokio::task::spawn_blocking(move || fb.file_github_issue(&fb_id, None)).await
                {
                    item = with_gh;
                }
            }
            Ok(ToolReply::json(&json!({ "ok": true, "item": item })))
        }
        other => Err(format!("Unknown MCP tool \"{other}\"")),
    }
}

fn extract_last_component_name(chunk: &str) -> Option<String> {
    let mut last = None;
    for line in chunk.lines() {
        let trimmed = line.trim();
        let rest = trimmed
            .strip_prefix("public component ")
            .or_else(|| trimmed.strip_prefix("component "));
        if let Some(after) = rest {
            let ident: String = after
                .chars()
                .take_while(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-')
                .collect();
            if !ident.is_empty() {
                last = Some(ident);
            }
        }
    }
    last
}

fn extract_first_op_target(ops: &Value) -> Option<String> {
    let first = ops.as_array()?.first()?.as_object()?;
    for key in ["targetId", "elementId", "nodeId", "component", "parentId", "instanceId"] {
        if let Some(s) = first.get(key).and_then(Value::as_str).filter(|s| !s.is_empty()) {
            return Some(s.to_string());
        }
    }
    None
}

async fn handle_paperclip_verify(
    store: &SessionStore,
    ctx: &CallContext,
    args: Value,
    read_only: bool,
) -> Result<ToolReply, String> {
    let session_id = args
        .get("sessionId")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);
    let requested_path = args
        .get("path")
        .and_then(Value::as_str)
        .map(|s| s.trim().trim_start_matches('/').trim_start_matches("pc/"))
        .filter(|s| !s.is_empty())
        .map(str::to_string);
    if let Some(ref p) = requested_path {
        if p.contains("..") {
            return Err(format!("Invalid .pc path \"{p}\"."));
        }
    }
    let stage_requested = !read_only && args.get("stage").and_then(Value::as_bool).unwrap_or(false);
    if stage_requested && session_id.is_none() {
        return Err("paperclip_verify with `stage: true` requires \"sessionId\".".to_string());
    }
    let capture_visual = args
        .get("visual")
        .or_else(|| args.get("captureVisual"))
        .and_then(Value::as_bool)
        .unwrap_or(!read_only);

    // 1. Assemble virtual multi-file workspace (session pc/* + optional inline `files` + candidate `source`).
    let mut workspace_files: std::collections::BTreeMap<String, String> =
        std::collections::BTreeMap::new();
    let mut session_default_path: Option<String> = None;
    let mut session_files: std::collections::BTreeMap<String, String> =
        std::collections::BTreeMap::new();
    let mut extra_schema_jsons: std::collections::BTreeMap<String, String> =
        std::collections::BTreeMap::new();
    let mut lint_cfg = paperclip::LintConfig::default();

    if let Some(ref sid) = session_id {
        let (entries, pc_files) = store.list_pc_files(sid)?;
        session_default_path = entries
            .iter()
            .find(|e| e.active)
            .or_else(|| entries.first())
            .map(|e| e.path.clone());
        for (rel, content) in pc_files {
            workspace_files.insert(rel.clone(), content.clone());
            session_files.insert(rel, content);
        }
        if let Ok((_, snap)) = store.snapshot(sid) {
            if let Some(src_path) = snap.get("sourcePath").and_then(Value::as_str) {
                let root = std::path::Path::new(src_path);
                let anchor = if root.is_file() {
                    root.parent().unwrap_or(root)
                } else {
                    root
                };
                lint_cfg = paperclip::DotworkProjectConfig::load(anchor).paperclip.lint;
                let allowed_roots: Vec<std::path::PathBuf> = store
                    .allowed_roots()
                    .into_iter()
                    .map(|r| std::fs::canonicalize(&r).unwrap_or(r))
                    .collect();
                for dir in anchor.ancestors().take(4) {
                    if !allowed_roots.is_empty() {
                        let canon = std::fs::canonicalize(dir).unwrap_or_else(|_| dir.to_path_buf());
                        if !allowed_roots.iter().any(|root| canon.starts_with(root)) {
                            break;
                        }
                    }
                    let engines_dir = dir.join("engines");
                    if let Ok(read_dir) = std::fs::read_dir(&engines_dir) {
                        for entry in read_dir.flatten() {
                            let schema_path = entry.path().join("schema.json");
                            if let Ok(raw) = std::fs::read_to_string(&schema_path) {
                                if let Ok(rel) = schema_path.strip_prefix(dir) {
                                    extra_schema_jsons
                                        .entry(rel.to_string_lossy().replace('\\', "/"))
                                        .or_insert(raw);
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    if let Some(preset_str) = args.get("preset").and_then(Value::as_str) {
        match preset_str {
            "off" => lint_cfg.preset = paperclip::LintPreset::Off,
            "relaxed" => lint_cfg.preset = paperclip::LintPreset::Relaxed,
            "recommended" => lint_cfg.preset = paperclip::LintPreset::Recommended,
            "strict" => lint_cfg.preset = paperclip::LintPreset::Strict,
            _ => {}
        }
    }
    if let Some(extra) = args.get("files").and_then(Value::as_object) {
        for (k, v) in extra {
            if let Some(text) = v.as_str() {
                let rel = k.trim_start_matches('/').trim_start_matches("pc/");
                if !rel.is_empty() && !rel.contains("..") {
                    workspace_files.insert(rel.to_string(), text.to_string());
                }
            }
        }
    }

    let clean_path = requested_path
        .or(session_default_path)
        .unwrap_or_else(|| "main.pc".to_string());
    let before_pc = session_files.get(&clean_path).cloned();
    let candidate_source = match args.get("source").and_then(Value::as_str) {
        Some(src) => src.to_string(),
        None => before_pc.clone().ok_or_else(|| {
            format!(
                "paperclip_verify requires \"source\" (or an existing pc/{clean_path} in session)."
            )
        })?,
    };
    let auto_fix = args.get("autoFix").and_then(Value::as_bool).unwrap_or(false)
        || args.get("computeHeal").and_then(Value::as_bool).unwrap_or(false);
    let requested_variants: Vec<String> = args
        .get("variants")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(Value::as_str)
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default();

    // 2-6. Delegate parse, workspace graph, multi-target lint, bounded autoFix, lowering,
    //      Design System Report Card, and host call-site generation to shared `dotwork_paperclip::verify`.
    let verified = dotwork_paperclip::verify_pc_workspace(&dotwork_paperclip::VerifyRequest {
        path: clean_path.clone(),
        source: candidate_source.clone(),
        files: workspace_files,
        extra_schema_jsons,
        lint_config: lint_cfg,
        auto_fix,
        variants: requested_variants,
    });

    let stall_scope = match session_id.as_deref() {
        Some(sid) => format!("{sid}:{clean_path}"),
        None => clean_path.clone(),
    };

    if !verified.valid {
        let diag_sig = verified
            .diagnostics
            .iter()
            .take(3)
            .map(|d| format!("{}:{}", d.code, d.message))
            .collect::<Vec<_>>()
            .join("|");
        let stall_directive = store.record_verify_failure(&stall_scope, &diag_sig);
        let receipt = dotwork_mcp_schema::VerificationReceipt::for_source(
            &clean_path,
            verified.target.as_deref().unwrap_or("html"),
            verified.fixed_source.as_deref().unwrap_or(&candidate_source),
            false,
            verified.error_count,
            verified.warning_count,
            None,
        );
        let mut err_val = serde_json::to_value(&verified).unwrap_or_else(|_| json!({ "ok": false, "valid": false }));
        if let Some(obj) = err_val.as_object_mut() {
            obj.insert("staged".to_string(), json!(false));
            obj.insert(
                "verificationReceipt".to_string(),
                serde_json::to_value(&receipt).unwrap_or(Value::Null),
            );
            if let Some(dir) = stall_directive {
                obj.insert("stallDirective".to_string(), json!(dir));
            }
        }
        return Ok(ToolReply::json(&err_val));
    }

    store.record_verify_success(&stall_scope);

    let effective_source = verified
        .fixed_source
        .clone()
        .unwrap_or_else(|| candidate_source.clone());
    let target = verified.target.clone().unwrap_or_else(|| "html".to_string());
    let lower_summary = verified.lower.clone().unwrap_or(Value::Null);
    let variant_evals = verified.variants.clone();
    let warning_count = verified.warning_count;
    let diagnostics = verified.diagnostics.clone();
    let components: Vec<String> = verified
        .host_usage
        .iter()
        .map(|h| h.component.clone())
        .collect();

    // 7. Optional visual capture via CapturePlan / FrameRenderer (graceful headless fallback).
    // Invariant I3: NEVER return stale pre-edit pixels when candidate `source` differs from the
    // committed session document (preventing false-positive visual verification).
    let mut captured_png: Option<Vec<u8>> = None;
    let mut image_source = "none".to_string();
    let mut capture_metrics: Option<Value> = None;
    let mut layout_report: Option<Value> = None;
    let mut visual_skipped_stale_candidate = false;
    if capture_visual {
        if let Some(ref sid) = session_id {
            let committed_source = store.read_pc_file(sid, &clean_path).ok().flatten();
            let candidate_differs_from_committed = args
                .get("source")
                .and_then(Value::as_str)
                .is_some()
                && committed_source.as_deref() != Some(effective_source.as_str());

            let times: Vec<f32> = args
                .get("times")
                .and_then(Value::as_array)
                .map(|arr| arr.iter().filter_map(Value::as_f64).map(|v| v as f32).collect())
                .unwrap_or_default();
            let mut pc_overrides = std::collections::BTreeMap::new();
            if candidate_differs_from_committed {
                pc_overrides.insert(clean_path.clone(), effective_source.clone());
                if let Some(extra) = args.get("files").and_then(Value::as_object) {
                    for (k, v) in extra {
                        if let Some(text) = v.as_str() {
                            let rel = k.trim_start_matches('/').trim_start_matches("pc/");
                            if !rel.is_empty() && !rel.contains("..") {
                                pc_overrides.insert(rel.to_string(), text.to_string());
                            }
                        }
                    }
                }
            }
            let plan = if !times.is_empty() {
                CapturePlan::Filmstrip {
                    times,
                    cue: None,
                    from_state: None,
                    to_state: None,
                    loop_period_secs: None,
                    preview_patch: None,
                    pc_overrides,
                }
            } else {
                CapturePlan::Single {
                    at_secs: None,
                    preview_patch: None,
                    pc_overrides,
                }
            };
            if let Ok(cap) = store
                .capture_visual_for_window(sid, ctx.window_id.as_deref(), &plan)
                .await
            {
                let is_stale_live_canvas =
                    candidate_differs_from_committed && cap.source.starts_with("live");
                if is_stale_live_canvas {
                    image_source = "candidate-uncommitted-skipped".to_string();
                    visual_skipped_stale_candidate = true;
                } else {
                    capture_metrics = serde_json::to_value(&cap.metrics).ok();
                    layout_report = cap.layout_report;
                    if let Some(png) = cap.contact_sheet_png {
                        captured_png = Some(png);
                        image_source = cap.source;
                    }
                }
            }
            if captured_png.is_none() && !candidate_differs_from_committed {
                if let Ok(obs) = store.observe(sid) {
                    if let Some(png) = obs.preview_png {
                        captured_png = Some(png);
                        image_source = "cached-preview".to_string();
                    }
                }
            } else if captured_png.is_none() && candidate_differs_from_committed {
                image_source = "candidate-uncommitted-skipped".to_string();
                visual_skipped_stale_candidate = true;
            }
        }
    }
    let _ = visual_skipped_stale_candidate;

    // 8. Optional non-destructive staging into `StagingSet` for Studio preview & 1-click approval.
    let mut staged_variation_id: Option<String> = None;
    let mut staging_state: Value = Value::Null;
    if stage_requested {
        if let Some(ref sid) = session_id {
            let vid = format!(
                "pc-verify-{}",
                clean_path.replace(['/', '.'], "-")
            );
            let label = args
                .get("label")
                .and_then(Value::as_str)
                .filter(|s| !s.trim().is_empty())
                .map(str::to_string)
                .unwrap_or_else(|| format!("Verified pc/{clean_path}"));
            let rationale = args
                .get("rationale")
                .and_then(Value::as_str)
                .unwrap_or("Validated by paperclip_verify with zero compiler errors.")
                .to_string();
            let op_val = serde_json::to_value(crate::reconciler::StateOp::PcReplace {
                path: clean_path.clone(),
                content: effective_source.clone(),
            })
            .map_err(|e| format!("failed to serialize PcReplace op: {e}"))?;
            let proposal = json!({
                "id": vid,
                "label": label,
                "rationale": rationale,
                "targetScope": format!("pc/{clean_path}"),
                "pcOps": [op_val],
            });
            store.set_agent_focus_connection(
                sid,
                &ctx.actor.id,
                Some(ctx.connection_id.as_str()),
                &ctx.actor.name,
                Some(clean_path.clone()),
                Some(clean_path.clone()),
                Some(clean_path.clone()),
                ParticipantActivity {
                    status: ActivityStatus::Proposing,
                    label: Some(format!("Staged verified pc/{clean_path}")),
                    target_scope: Some(format!("pc/{clean_path}")),
                },
                Some(300_000),
            );
            let (_, snap) = store.dispatch_command(
                sid,
                "variations.propose",
                &json!({ "variations": [proposal] }),
                "mcp",
                None,
            )?;
            staged_variation_id = Some(vid);
            staging_state = snap.get("staging").cloned().unwrap_or(Value::Null);
        }
    }

    // 9. Opt-in trajectory logging (active only when DOTWORK_LOG_TRAJECTORIES=1 or explicit path).
    let explicit_traj = match args
        .get("trajectoryPath")
        .and_then(Value::as_str)
        .filter(|s| !s.trim().is_empty())
        .map(PathBuf::from)
    {
        Some(path) => Some(store.check_path_allowed(&path)?),
        None => None,
    };
    let request_text = args
        .get("request")
        .and_then(Value::as_str)
        .filter(|s| !s.trim().is_empty())
        .unwrap_or("paperclip_verify")
        .to_string();
    let layout_passed: Option<bool> = if image_source.starts_with("headless-chrome") {
        // Fail closed when headless Chrome ran without emitting `#dw-matrix-report`.
        Some(
            layout_report
                .as_ref()
                .and_then(|r| r.get("failedCount").and_then(Value::as_u64))
                .is_some_and(|n| n == 0),
        )
    } else {
        layout_report
            .as_ref()
            .and_then(|r| r.get("failedCount").and_then(Value::as_u64))
            .map(|n| n == 0)
    };
    let visual_passed = if capture_visual {
        Some(captured_png.is_some() && layout_passed.unwrap_or(true))
    } else {
        None
    };
    let receipt = dotwork_mcp_schema::VerificationReceipt::for_source(
        &clean_path,
        &target,
        &effective_source,
        true,
        0,
        warning_count,
        visual_passed,
    );
    let trajectory_logged = crate::trajectory::maybe_log_trajectory(
        explicit_traj.as_deref(),
        session_id.clone(),
        Some(clean_path.clone()),
        request_text,
        before_pc,
        effective_source,
        captured_png.as_deref(),
    )
    .ok()
    .flatten()
    .map(|p| p.to_string_lossy().to_string());

    let payload = json!({
        "ok": layout_passed.unwrap_or(true),
        "valid": true,
        "stage": "verified",
        "path": clean_path,
        "target": target,
        "components": components,
        "errorCount": 0,
        "warningCount": warning_count,
        "autoFixableCount": verified.auto_fixable_count,
        "appliedFixCount": verified.applied_fix_count,
        "normalizedSlips": verified.normalized_slips,
        "fixedSource": verified.fixed_source,
        "diagnostics": diagnostics,
        "lintFindings": verified.lint_findings,
        "reportCard": verified.report_card,
        "hostUsage": verified.host_usage,
        "lowerSummary": lower_summary,
        "variantEvaluations": variant_evals,
        "visualAvailable": captured_png.is_some(),
        "imageSource": image_source,
        "captureMetrics": capture_metrics,
        "layoutReport": layout_report,
        "layoutPassed": layout_passed,
        "verificationReceipt": receipt,
        "staged": staged_variation_id.is_some(),
        "variationId": staged_variation_id,
        "staging": staging_state,
        "trajectoryLogged": trajectory_logged,
    });

    let mut reply = ToolReply::json(&payload);
    if let Some(ref png) = captured_png {
        reply = reply.with_png(png);
    }
    Ok(reply)
}

#[cfg(test)]
mod window_pairing_tests {
    use super::*;
    use crate::channel::{FeedTopic, HelloProfile, HelloRequest, Principal};
    use std::collections::BTreeMap;

    #[tokio::test]
    async fn two_mcp_sessions_sharing_workspace_get_distinct_window_ids_and_never_cross_streams() {
        let store = SessionStore::new(
            crate::designer::LlmDesignerProvider::from_env(),
            crate::vision::AutoVisionProvider::from_env(),
            false,
        );
        store.set_http_base("http://127.0.0.1:8651".to_string());

        let open_body = json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "tools/call",
            "params": { "name": "session_open", "arguments": { "title": "Shared Board" } }
        });

        // Chat A opens workspace
        let reply_a = handle_rpc_with_proxy_and_window(
            store.clone(),
            Some("Antigravity A"),
            Some("mcp-sess-alpha"),
            None,
            None,
            open_body,
        )
        .await;
        let text_a = reply_a["result"]["content"][0]["text"].as_str().unwrap();
        let data_a: Value = serde_json::from_str(text_a).unwrap();
        let ws_id = data_a["sessionId"].as_str().unwrap().to_string();
        let win_a = data_a["windowId"].as_str().unwrap().to_string();
        assert!(data_a["studioUrl"].as_str().unwrap().contains(&format!("window={win_a}")));

        // Chat B opens the SAME workspace (`sessionId: ws_id`) with its own `Mcp-Session-Id`
        let open_b = json!({
            "jsonrpc": "2.0",
            "id": 2,
            "method": "tools/call",
            "params": { "name": "session_open", "arguments": { "sessionId": ws_id } }
        });
        let reply_b = handle_rpc_with_proxy_and_window(
            store.clone(),
            Some("Antigravity B"),
            Some("mcp-sess-beta"),
            None,
            None,
            open_b,
        )
        .await;
        let text_b = reply_b["result"]["content"][0]["text"].as_str().unwrap();
        let data_b: Value = serde_json::from_str(text_b).unwrap();
        let win_b = data_b["windowId"].as_str().unwrap().to_string();
        assert_ne!(win_a, win_b);
        assert!(data_b["studioUrl"].as_str().unwrap().contains(&format!("window={win_b}")));

        // Join two Studio UI windows using their respective `?window=` keys
        let ui_a = store
            .join_channel(
                &ws_id,
                Principal::local_owner("p:local-owner"),
                &HelloRequest {
                    protocol_version: 1,
                    workspace_id: ws_id.clone(),
                    resume_token: None,
                    profile: HelloProfile {
                        name: "Studio A".into(),
                        capabilities: vec!["ui".into()],
                        window_id: Some(win_a.clone()),
                        window_bound: true,
                        ..Default::default()
                    },
                    topics: vec![FeedTopic::Presence],
                    cursors: BTreeMap::new(),
                    stateless: false,
                },
            )
            .expect("join ui A");
        let ui_b = store
            .join_channel(
                &ws_id,
                Principal::local_owner("p:local-owner"),
                &HelloRequest {
                    protocol_version: 1,
                    workspace_id: ws_id.clone(),
                    resume_token: None,
                    profile: HelloProfile {
                        name: "Studio B".into(),
                        capabilities: vec!["ui".into()],
                        window_id: Some(win_b.clone()),
                        window_bound: true,
                        ..Default::default()
                    },
                    topics: vec![FeedTopic::Presence],
                    cursors: BTreeMap::new(),
                    stateless: false,
                },
            )
            .expect("join ui B");

        // Chat A calls `session_select(focusUser: true)` -> steers strictly Studio A (even though Studio B joined later!)
        let sel_a = handle_rpc_with_proxy_and_window(
            store.clone(),
            Some("Antigravity A"),
            Some("mcp-sess-alpha"),
            None,
            None,
            json!({
                "jsonrpc": "2.0",
                "id": 3,
                "method": "tools/call",
                "params": {
                    "name": "session_select",
                    "arguments": { "sessionId": ws_id, "targetId": "Hero", "focusUser": true }
                }
            }),
        )
        .await;
        let sel_a_data: Value =
            serde_json::from_str(sel_a["result"]["content"][0]["text"].as_str().unwrap()).unwrap();
        assert_eq!(sel_a_data["intent"], "show");
        assert_eq!(sel_a_data["targetSessionId"], ui_a.session_id);
        assert_eq!(sel_a_data["windowId"], win_a);
        assert!(sel_a_data["focusUrl"].as_str().unwrap().contains(&format!("window={win_a}")));

        // Chat B calls `session_point(intent: "show")` -> steers strictly Studio B
        let pt_b = handle_rpc_with_proxy_and_window(
            store.clone(),
            Some("Antigravity B"),
            Some("mcp-sess-beta"),
            None,
            None,
            json!({
                "jsonrpc": "2.0",
                "id": 4,
                "method": "tools/call",
                "params": {
                    "name": "session_point",
                    "arguments": {
                        "sessionId": ws_id,
                        "intent": "show",
                        "stops": [{ "target": { "kind": "node", "id": "Footer" } }]
                    }
                }
            }),
        )
        .await;
        let pt_b_data: Value =
            serde_json::from_str(pt_b["result"]["content"][0]["text"].as_str().unwrap()).unwrap();
        assert_eq!(pt_b_data["intent"], "show");
        assert_eq!(pt_b_data["targetSessionId"], ui_b.session_id);
        assert_eq!(pt_b_data["windowId"], win_b);
    }

    #[tokio::test]
    async fn playground_mcp_bridge_takes_overlap_impact_and_apply() {
        let store = SessionStore::new(
            crate::designer::LlmDesignerProvider::from_env(),
            crate::vision::AutoVisionProvider::from_env(),
            false,
        );
        let (sid, _, _) = store
            .open_session(crate::sessions::OpenSessionInput {
                title: Some("MCP Playground".into()),
                session_id: Some("mcp-play".into()),
                ..Default::default()
            })
            .unwrap();

        let call = |id: u64, name: &str, arguments: Value| {
            let s = store.clone();
            let name_owned = name.to_string();
            let req = json!({
                "jsonrpc": "2.0",
                "id": id,
                "method": "tools/call",
                "params": { "name": name, "arguments": arguments }
            });
            async move {
                let res = handle_rpc_with_proxy_and_window(
                    s,
                    Some("Codex"),
                    Some("mcp-codex-1"),
                    None,
                    None,
                    req,
                )
                .await;
                let txt = res["result"]["content"][0]["text"]
                    .as_str()
                    .unwrap_or_else(|| panic!("unexpected MCP reply for {name_owned}: {res}"));
                serde_json::from_str::<Value>(txt).unwrap()
            }
        };

        // 1. Seed initial graph via standard dotwork_workspace_tx
        let seed = call(
            1,
            "dotwork_workspace_tx",
            json!({
                "sessionId": sid,
                "label": "Seed",
                "ops": [
                    { "op": "put_text", "path": "pc/btn.pc", "content": "target html\npublic component Btn { render button b { text \"Go\" } }\n" },
                    { "op": "put_text", "path": "pc/hero.pc", "content": "target html\nimport \"./btn.pc\" as bt\npublic component Hero { render section h { bt.Btn cta() } }\n" },
                    { "op": "put_text", "path": "pc/footer.pc", "content": "target html\npublic component Footer { render footer f { text \"©\" } }\n" }
                ]
            }),
        )
        .await;
        assert_eq!(seed["ok"], true);

        // 2. Two parallel agents fork isolated Takes & commit without mutating `main`!
        assert_eq!(
            call(2, "dotwork_take_create", json!({ "sessionId": sid, "refName": "ai/btn" })).await["ok"],
            true
        );
        assert_eq!(
            call(3, "dotwork_take_create", json!({ "sessionId": sid, "refName": "ai/footer" })).await["ok"],
            true
        );
        let c_btn = call(
            4,
            "dotwork_take_commit",
            json!({
                "sessionId": sid,
                "refName": "ai/btn",
                "label": "Update Btn",
                "ops": [{ "op": "put_text", "path": "pc/btn.pc", "content": "target html\npublic component Btn { render button b { text \"Buy Now\" } }\n" }]
            }),
        )
        .await;
        let btn_bid = c_btn["commit"]["beatId"].as_str().unwrap().to_string();

        let c_foot = call(
            5,
            "dotwork_take_commit",
            json!({
                "sessionId": sid,
                "refName": "ai/footer",
                "label": "Update Footer",
                "ops": [{ "op": "put_text", "path": "pc/footer.pc", "content": "target html\npublic component Footer { render footer f { text \"© 2026\" } }\n" }]
            }),
        )
        .await;
        let foot_bid = c_foot["commit"]["beatId"].as_str().unwrap().to_string();

        // 3. $0 Overlap radar confirms `ai/btn` and `ai/footer` are strictly disjoint!
        let ov = call(
            6,
            "dotwork_take_overlap",
            json!({ "sessionId": sid, "refA": "ai/btn", "refB": "ai/footer" }),
        )
        .await;
        assert_eq!(ov["overlap"]["disjoint"], true);

        // 4. Opt-in `dotwork_inspect_impact` surfaces transitive Hero consumer on `ai/btn`!
        let impact = call(
            7,
            "dotwork_inspect_impact",
            json!({
                "sessionId": sid,
                "picks": [{ "beatId": btn_bid, "scope": { "kind": "view", "path": "btn.pc", "includeDependencies": false } }],
                "requestedScope": { "kind": "instanceOnly", "file": "hero.pc", "componentName": "Hero" },
                "includeGallery": true
            }),
        )
        .await;
        assert_eq!(impact["prepared"]["gateVerdict"]["status"], "requireReview");
        assert_eq!(impact["prepared"]["impactGallery"].as_array().unwrap().len(), 2);

        // 5. Land BOTH Takes onto `main` in 1 atomic beat via `dotwork_history_apply`!
        let applied = call(
            8,
            "dotwork_history_apply",
            json!({
                "sessionId": sid,
                "label": "Land Btn + Footer Takes",
                "picks": [
                    { "beatId": btn_bid, "scope": { "kind": "view", "path": "btn.pc", "includeDependencies": false } },
                    { "beatId": foot_bid, "scope": { "kind": "view", "path": "footer.pc", "includeDependencies": false } }
                ]
            }),
        )
        .await;
        assert_eq!(applied["ok"], true);
        let beats = call(9, "dotwork_history_beats", json!({ "sessionId": sid })).await;
        assert_eq!(beats["dag"]["refs"]["main"].as_str(), applied["applied"]["outcome"]["beatId"].as_str());
    }
}
