use super::*;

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
                "properties": {
                    "sessionId": { "type": "string" },
                    "expectedRev": { "type": "integer", "minimum": 1 }
                },
                "required": ["sessionId"]
            }
        }),
        json!({
            "name": "session_redo",
            "description": "Redo the most recently undone design edit in the session.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "sessionId": { "type": "string" },
                    "expectedRev": { "type": "integer", "minimum": 1 }
                },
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
                    "elementId": { "type": "string" },
                    "refName": { "type": "string", "description": "Optional history ref (defaults to `main`; pass e.g. `take/live-bar/default` to inspect a Take's timeline)." }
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
                    "confirmMetadata": { "type": "boolean", "description": "Set true (with omitted or empty `ops`) to explicitly confirm the Take's metadata and record a durable conflict-resolution tombstone beat." },
                    "expectedBeatId": { "type": "string", "description": "Optional expected Take tip beatId when confirming metadata." },
                    "expectedTreeSha256": { "type": "string", "description": "Optional expected Take treeSha256 when confirming metadata." },
                    "resolvePaths": { "type": "array", "items": { "type": "string" }, "description": "Optional subset of conflicted metadata field paths to confirm." },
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
                "required": ["sessionId", "refName"]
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
                    "allowWarnings": { "type": "boolean" },
                    "allowDiskOverwrite": { "type": "boolean" },
                    "expectedPickTrees": { "type": "object", "description": "Optional map of `beatId -> treeSha256` returned by `dotwork_inspect_impact`." },
                    "expectedTargetTreeSha256": { "type": "string", "description": "Optional expected target ref tree SHA-256 returned by `dotwork_inspect_impact`." }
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

pub(super) fn resources_list(store: &SessionStore) -> Value {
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

pub(super) fn read_resource(store: &SessionStore, uri: &str) -> Result<Value, String> {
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

