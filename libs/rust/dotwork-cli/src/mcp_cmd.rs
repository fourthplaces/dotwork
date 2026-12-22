//! `dotwork mcp [--url <http://...>] [--standalone]`
//!
//! Stdio JSON-RPC 2.0 Model Context Protocol (MCP) server and HTTP `/mcp` bridge.
//! - Always handles local CLI tools standalone (zero daemon required).
//! - When `--url`, `DOTWORK_SERVER_URL`, or `dotwork.toml` `[mcp].url` is configured,
//!   bridges transparently to `dotwork-server`'s HTTP `/mcp` endpoint (merging remote
//!   tools/resources/prompts with local CLI tools) over a zero-dependency `TcpStream` HTTP client.
//! - `--session <id>` (or `DOTWORK_SESSION_ID`) binds this bridge to one session: every remote
//!   call without a `sessionId` gets that id, so several agents can share one server without
//!   touching each other's sessions. `--worktree <path>` is where local tools and relative
//!   paths resolve (defaults to the current directory).

#![forbid(unsafe_code)]

use std::collections::BTreeSet;
use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use base64::Engine as _;
use dotwork_compiler::export::{parse_platforms, Container, Remix};
use dotwork_runtime::schema::Platform;
use serde_json::{json, Value};

use crate::config::DotworkConfig;
use crate::export_cmd::{execute_export, load_or_compile_bundle, ExportArgs};
use crate::render_cmd::{execute_render, RenderArgs};
use crate::{
    check_path_value, check_project_paperclip, check_project_targets, load_project_schema_registry,
};

const PROTOCOL_VERSION: &str = "2024-11-05";
const SERVER_NAME: &str = "dotwork-cli";

const LOCAL_TOOL_NAMES: &[&str] = &[
    "dotwork_project_config",
    "dotwork_check",
    "dotwork_compile",
    "dotwork_export_web",
    "dotwork_render",
    "dotwork_pc_inspect",
    "dotwork_agent_context",
    "dotwork_kit_list",
    "dotwork_kit_add",
    "dotwork_engine_scaffold",
    "dotwork_test_matrix",
    "paperclip_import",
    "paperclip_project_html",
    "paperclip_apply_html",
];

static LOCAL_STALL_BREAKER: std::sync::LazyLock<Mutex<dotwork_mcp_schema::StallBreaker>> =
    std::sync::LazyLock::new(|| Mutex::new(dotwork_mcp_schema::StallBreaker::default()));

static NEXT_BRIDGE_ID: AtomicU64 = AtomicU64::new(1);

pub fn generate_bridge_mcp_session_id() -> String {
    let seq = NEXT_BRIDGE_ID.fetch_add(1, Ordering::Relaxed);
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    format!("mcp-cli-{}-{seq}-{:x}", std::process::id(), nanos & 0xffff_ffff)
}

#[derive(Debug, Clone)]
pub struct McpBridgeConfig {
    pub remote_url: Option<String>,
    pub bearer_token: Option<String>,
    pub cwd: PathBuf,
    /// The session this bridge is bound to, injected into remote calls that name none.
    pub session_id: Option<String>,
    /// Optional explicit Studio window ID (`--window` / `DOTWORK_WINDOW_ID`) forwarded as `X-Dotwork-Window`.
    pub window_id: Option<String>,
    /// Stable per-bridge `Mcp-Session-Id` sent to `dotwork-server` (updated if server issues one on `initialize`).
    pub mcp_session_id: Arc<Mutex<String>>,
    /// Optional MCP tool profile (`"coding"` filters remote Studio bloat to a focused coding surface; `"studio"` exposes all).
    pub profile: Option<String>,
}

impl McpBridgeConfig {
    pub fn current_mcp_session_id(&self) -> String {
        self.mcp_session_id
            .lock()
            .map(|g| g.clone())
            .unwrap_or_default()
    }

    pub fn set_mcp_session_id(&self, sid: String) {
        if let Ok(mut g) = self.mcp_session_id.lock() {
            *g = sid;
        }
    }

    pub fn resolved_profile(&self) -> dotwork_mcp_schema::ToolProfile {
        self.profile
            .as_deref()
            .and_then(dotwork_mcp_schema::ToolProfile::parse)
            .unwrap_or(dotwork_mcp_schema::ToolProfile::Coding)
    }
}

/// A remote `tools/call` with the bound session filled in where the caller named none.
pub fn bind_session(body: &Value, session_id: Option<&str>) -> Value {
    let mut out = body.clone();
    let Some(sid) = session_id else { return out };
    if let Some(params) = out.get_mut("params").and_then(Value::as_object_mut) {
        let args = params.entry("arguments").or_insert_with(|| json!({}));
        if let Some(args) = args.as_object_mut() {
            let missing = args.get("sessionId").and_then(Value::as_str).map(str::trim).is_none_or(str::is_empty);
            if missing {
                args.insert("sessionId".into(), json!(sid));
            }
        }
    }
    out
}

/// `session_open`'s `path` is resolved here, where the agent works, not on the server.
fn absolutize_open_path(body: &mut Value, cwd: &Path) {
    let is_open = body.pointer("/params/name").and_then(Value::as_str) == Some("session_open");
    if let Some(path) = body.pointer_mut("/params/arguments/path").filter(|_| is_open) {
        if let Some(rel) = path.as_str().filter(|p| !p.is_empty() && !Path::new(p).is_absolute()) {
            *path = json!(cwd.join(rel).display().to_string());
        }
    }
}

/// With a bound session, `sessionId` is optional in every remote tool's schema.
fn relax_session_requirement(tool: &mut Value, session_id: &str) {
    if let Some(req) = tool.pointer_mut("/inputSchema/required").and_then(Value::as_array_mut) {
        req.retain(|r| r.as_str() != Some("sessionId"));
    }
    if let Some(prop) = tool.pointer_mut("/inputSchema/properties/sessionId").and_then(Value::as_object_mut) {
        prop.insert("description".into(), json!(format!("Defaults to this agent's session \"{session_id}\".")));
    }
}

/// Normalize a user-supplied server URL to its `/mcp` endpoint.
pub fn normalize_mcp_url(raw: &str) -> String {
    let trimmed = raw.trim().trim_end_matches('/');
    if trimmed.ends_with("/mcp") {
        trimmed.to_string()
    } else {
        format!("{trimmed}/mcp")
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiscoveredDaemon {
    pub endpoint: String,
    pub session_id: Option<String>,
    pub bearer_token: Option<String>,
}

pub fn discover_live_daemon_for_cwd(cwd: &Path) -> Option<DiscoveredDaemon> {
    default_daemons_dir().and_then(|dir| discover_live_daemon_in_dir(&dir, cwd))
}

fn default_daemons_dir() -> Option<PathBuf> {
    if let Ok(override_dir) = std::env::var("DOTWORK_DAEMONS_DIR") {
        let trimmed = override_dir.trim();
        if !trimmed.is_empty() {
            return Some(PathBuf::from(trimmed));
        }
    }
    std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".dotwork").join("daemons"))
}

fn canon_or_abs(p: &Path) -> PathBuf {
    std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf())
}

fn probe_daemon_health(endpoint: &str, token: Option<&str>) -> bool {
    let trimmed = endpoint.trim().trim_end_matches('/');
    let without_scheme = trimmed
        .strip_prefix("http://")
        .or_else(|| trimmed.strip_prefix("https://"))
        .unwrap_or(trimmed);
    let authority = without_scheme.split('/').next().unwrap_or("");
    let Ok(mut addrs) = authority.to_socket_addrs() else {
        return false;
    };
    let Some(addr) = addrs.next() else {
        return false;
    };
    let Ok(mut stream) = TcpStream::connect_timeout(&addr, Duration::from_millis(250)) else {
        return false;
    };
    let _ = stream.set_read_timeout(Some(Duration::from_millis(350)));
    let _ = stream.set_write_timeout(Some(Duration::from_millis(250)));
    let auth = token
        .filter(|t| !t.trim().is_empty())
        .map(|t| format!("Authorization: Bearer {}\r\n", t.trim()))
        .unwrap_or_default();
    let req = format!(
        "GET /api/dotwork/health HTTP/1.1\r\nHost: {authority}\r\n{auth}Connection: close\r\n\r\n"
    );
    if stream.write_all(req.as_bytes()).is_err() {
        return false;
    }
    let mut buf = [0u8; 256];
    let Ok(n) = stream.read(&mut buf) else {
        return false;
    };
    let head = String::from_utf8_lossy(&buf[..n]);
    head.starts_with("HTTP/1.1 200") || head.starts_with("HTTP/1.0 200")
}

/// Auto-discover a live `dotwork-serve` daemon registered in `daemons_dir` (`~/.dotwork/daemons/*.json`)
/// matching `cwd` across exact project root, nested `.dotproj`, or enclosing Git `repoRoot`.
pub fn discover_live_daemon_in_dir(daemons_dir: &Path, cwd: &Path) -> Option<DiscoveredDaemon> {
    let entries = std::fs::read_dir(daemons_dir).ok()?;
    let cwd_canon = canon_or_abs(cwd);
    let mut ranked: Vec<(u32, u64, PathBuf, DiscoveredDaemon)> = Vec::new();

    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some("json") {
            continue;
        }
        let Ok(raw) = std::fs::read_to_string(&path) else {
            continue;
        };
        let Ok(val) = serde_json::from_str::<Value>(&raw) else {
            continue;
        };
        let Some(endpoint) = val
            .get("endpoint")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
        else {
            continue;
        };
        let proj_path = val
            .get("projectRoot")
            .and_then(Value::as_str)
            .map(|s| canon_or_abs(Path::new(s)));
        let repo_path = val
            .get("repoRoot")
            .and_then(Value::as_str)
            .map(|s| canon_or_abs(Path::new(s)));

        let mut score = 0u32;
        if let Some(ref p) = proj_path {
            if *p == cwd_canon {
                score = score.max(300);
            } else if cwd_canon.starts_with(p) || p.starts_with(&cwd_canon) {
                score = score.max(200);
            }
        }
        if let Some(ref r) = repo_path {
            if *r == cwd_canon {
                score = score.max(250);
            } else if cwd_canon.starts_with(r) || r.starts_with(&cwd_canon) {
                score = score.max(150);
            }
        }
        if score == 0 {
            continue;
        }
        let started_at = val
            .get("startedAtMs")
            .or_else(|| val.get("startedAt"))
            .and_then(Value::as_u64)
            .unwrap_or(0);
        let session_id = val
            .get("sessionId")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string);
        let bearer_token = val
            .get("token")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string);

        ranked.push((
            score,
            started_at,
            path,
            DiscoveredDaemon {
                endpoint: endpoint.to_string(),
                session_id,
                bearer_token,
            },
        ));
    }

    ranked.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| b.1.cmp(&a.1)));
    for (_, _, lock_path, cand) in ranked {
        if probe_daemon_health(&cand.endpoint, cand.bearer_token.as_deref()) {
            return Some(cand);
        }
        let _ = std::fs::remove_file(lock_path);
    }
    None
}

pub fn local_tools_list() -> Vec<Value> {
    vec![
        json!({
            "name": "dotwork_project_config",
            "description": "Inspect the resolved dotwork.toml project configuration (Paperclip dirs/entries/watch, export player_js, and MCP settings).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "dir": { "type": "string", "description": "Optional starting directory (defaults to current working directory)." }
                }
            },
            "annotations": { "readOnlyHint": true }
        }),
        json!({
            "name": "dotwork_check",
            "description": "Validate a skin folder, look folder, .dotwork bundle, .pc file, or every .pc file configured in dotwork.toml. Pass `targets: true` or `targets: [\"html\", \"swiftui\", \"compose\"]` to run the multi-target contract drift gate (`implements <ContractProps>`, variant/prop parity, semantic `icon(...)` keys, and fallback chains).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "path": { "type": "string", "description": "Optional path to a skin folder, look folder, .dotwork bundle, .pc file, or project directory." },
                    "targets": {
                        "description": "Run multi-target contract drift check (`true` uses `[[paperclip.targets]]` from dotwork.toml, or pass explicit target array e.g. [\"html\", \"swiftui\", \"compose\"]).",
                        "oneOf": [
                            { "type": "boolean" },
                            { "type": "array", "items": { "type": "string" } }
                        ]
                    }
                }
            },
            "annotations": { "readOnlyHint": true }
        }),
        json!({
            "name": "dotwork_compile",
            "description": "Compile a skin folder, module folder, .pc file (to .dotwork, SwiftUI .swift, or Jetpack Compose .kt), or remix an existing .dotwork bundle.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "input": { "type": "string", "description": "Path to skin dir, module dir, .pc file, or .dotwork bundle." },
                    "out": { "type": "string", "description": "Output .dotwork, .swift, or .kt file path." },
                    "targets": { "type": "string", "description": "Comma-separated platform list: web,ios,android (default web,ios,android)." },
                    "package": { "type": "string", "description": "Optional Kotlin package name when compiling `.pc` -> `.kt`." },
                    "scene": { "type": "string" },
                    "seed": { "type": "string" },
                    "params": { "type": "object", "description": "Key-value parameter overrides." },
                    "roles": { "type": "object", "description": "Color role overrides (e.g. { \"ink\": \"#ff0088\" })." }
                },
                "required": ["input", "out"]
            }
        }),
        json!({
            "name": "dotwork_export_web",
            "description": "Export one or more skins, modules, or .dotwork bundles into a standalone static web player folder (index.html, dotwork-player.js, <name>.dotwork).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "input": { "type": "string", "description": "Input skin folder, module folder, .pc skin, or .dotwork bundle." },
                    "to": { "type": "string", "description": "Destination folder (must be new or empty)." },
                    "title": { "type": "string" },
                    "name": { "type": "string", "description": "Artwork file stem." },
                    "player": { "type": "string", "description": "Optional explicit path to built dotwork-player.js." }
                },
                "required": ["input", "to"]
            }
        }),
        json!({
            "name": "dotwork_render",
            "description": "Render a skin, module, .dotwork bundle, raster image (Brushwork), look folder, or Paperclip .pc file to a PNG image.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "input": { "type": "string" },
                    "out": { "type": "string", "description": "Output PNG file path." },
                    "width": { "type": "integer", "description": "Output width in pixels (default 512)." },
                    "height": { "type": "integer", "description": "Output height in pixels (default 512)." },
                    "time": { "type": "number", "description": "Animation timestamp in seconds (default 0.0)." },
                    "seed": { "type": "string" },
                    "scene": { "type": "string" },
                    "frames": { "type": "integer" },
                    "params": { "type": "object" },
                    "roles": { "type": "object" },
                    "includeImage": { "type": "boolean", "description": "If true, include the rendered PNG inline as an MCP image content block." }
                },
                "required": ["input", "out"]
            }
        }),
        json!({
            "name": "dotwork_pc_inspect",
            "description": "Parse and inspect a Paperclip (.pc) file: target, public components, tokens, imports, and diagnostics.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "path": { "type": "string", "description": "Path to a .pc file." }
                },
                "required": ["path"]
            },
            "annotations": { "readOnlyHint": true }
        }),
        json!({
            "name": "paperclip_verify",
            "description": "Single-call Paperclip (.pc) verify loop: normalizes harmless LLM slips, parses with surgical recovery hints, validates against project dotwork.toml lint rules + HTML/SwiftUI/Compose linters + custom workspace engines, optionally applies safe auto-fixes (`autoFix: true`), lowers for target, and returns Design System Report Card + exact host call-site snippets. Works standalone without Studio and upgrades to live capture/staging when connected.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "path": { "type": "string", "description": "Workspace-relative .pc file path." },
                    "source": { "type": "string", "description": "Optional candidate .pc source text (defaults to reading `path` from disk)." },
                    "files": { "type": "object", "description": "Optional inline sibling .pc files map (`relPath -> source`)." },
                    "autoFix": { "type": "boolean", "description": "Apply deterministic LLM slip normalization + safe lint fixes in one pass and return `fixedSource`." },
                    "write": { "type": "boolean", "description": "If true with `autoFix`, persist `fixedSource` back to disk." },
                    "captureVisual": { "type": "boolean", "description": "If true, render a real headless-browser variant-matrix contact sheet (Default | Light/Dark | Mobile 390px | Variants) + live layout audit (overflow, clipping, <44px touch targets) and attach the PNG inline as an MCP image block." },
                    "preset": { "type": "string", "enum": ["off", "relaxed", "recommended", "strict"], "description": "Optional lint preset override." },
                    "variants": { "type": "array", "items": { "type": "string" }, "description": "Optional variant names to statically evaluate on the primary component." }
                }
            }
        }),
        json!({
            "name": "dotwork_agent_context",
            "description": "Return a compact, context-budgeted Paperclip briefing for this workspace: compiler-generated language card, deduplicated semantic token summary (safe on 4,000-line theme files), existing styles/contracts/components, active targets, custom engines, and lint policy.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "dir": { "type": "string", "description": "Optional project directory (defaults to workspace cwd)." },
                    "summaryOnly": { "type": "boolean", "description": "If true, return only structured JSON summary without Markdown." }
                }
            },
            "annotations": { "readOnlyHint": true }
        }),
        json!({
            "name": "dotwork_kit_list",
            "description": "List all 11 strict-lint multi-target Paperclip starter primitives (`button`, `badge`, `card`, `input`, `select`, `tabs`, `dialog`, `popover`, `menu`, `toast`, `sheet`).",
            "inputSchema": {
                "type": "object",
                "properties": {}
            },
            "annotations": { "readOnlyHint": true }
        }),
        json!({
            "name": "dotwork_kit_add",
            "description": "Install strict-lint multi-target starter primitives adapted cleanly to the workspace's single canonical tokens.pc (progressive contracts for multi-target repos; zero-dep native HTML/ARIA React controllers).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "primitives": { "type": "array", "items": { "type": "string" }, "description": "Primitive ids to install (e.g. [\"button\", \"dialog\", \"input\"])." },
                    "target": { "type": "string", "description": "Target(s): html, swiftui, compose, all (defaults to targets in dotwork.toml or html)." },
                    "dir": { "type": "string", "description": "Optional workspace-relative output directory." },
                    "dryRun": { "type": "boolean", "description": "Preview planned files and token bindings without writing to disk." },
                    "overwrite": { "type": "boolean", "description": "Overwrite existing customized primitive files (default false)." }
                },
                "required": ["primitives"]
            }
        }),
        json!({
            "name": "dotwork_engine_scaffold",
            "description": "Scaffold a custom Paperclip rendering engine (`engines/<name>/{schema.json,engine.ts,scene.pc}` plus optional `wrapper.pc`) supporting `2d`, pooled `webgl2` (`defineShaderEngine`), `webgpu`, `dom`, or `portable-gpu`, with `--wrapper` mode for wrapping real interactive HTML children.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "name": { "type": "string", "description": "Engine slug name (e.g. \"liquid-glass\")." },
                    "surface": { "type": "string", "description": "Rendering medium: 2d | webgl2 | webgpu | dom | custom | portable-gpu (defaults to webgl2 when wrapper=true)." },
                    "wrapper": { "type": "boolean", "description": "Enable mixed-media wrapper mode (`embedModes: [\"wrapper\"]`, `acceptsChildrenFrom: [\"html\"]`) and emit `wrapper.pc`." },
                    "bleed": { "type": "integer", "description": "Optional bleed padding in CSS px for underlay/overlay glow or refraction." },
                    "label": { "type": "string", "description": "Optional human-readable label." },
                    "dir": { "type": "string", "description": "Optional target project root directory." }
                },
                "required": ["name"]
            }
        }),
        json!({
            "name": "dotwork_test_matrix",
            "description": "Zero-config variant-matrix visual regression & live browser layout oracle across one `.pc` file or the whole project (overflow, clipping, <44px touch targets, PNG snapshot diff against `.dotwork/snapshots/*.png`). Returns structured JSON + optional inline contact-sheet PNG.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "path": { "type": "string", "description": "Optional `.pc` file or directory (defaults to whole workspace)." },
                    "visual": { "type": "boolean", "description": "Run headless browser visual contact-sheet & layout oracle (default true)." },
                    "update": { "type": "boolean", "description": "Create/update `.dotwork/snapshots/*.png` golden baselines (default false)." },
                    "threshold": { "type": "number", "description": "Allowed perceptual pixel diff percent (default 0.5)." },
                    "strict": { "type": "boolean", "description": "Run with strict lint preset." },
                    "includeImage": { "type": "boolean", "description": "Include rendered contact-sheet PNG inline as MCP image block (default true)." }
                }
            }
        }),
        json!({
            "name": "paperclip_import",
            "description": "Deterministically translate familiar constrained HTML/JSX + Tailwind CSS + `<style>` (or CSS `:root` tokens) into canonical tokenized `.pc` targeting `html`, `swiftui`, or `compose`, snapping colors/spacing/radii to `tokens.pc` and optionally verifying + capturing a visual contact-sheet PNG in one call.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "source": { "type": "string", "description": "HTML/JSX + Tailwind/CSS snippet (or CSS `:root` custom properties when from=\"tokens\")." },
                    "outPath": { "type": "string", "description": "Optional workspace-relative `.pc` path to write (e.g. `pc/components/pricing-card.pc`)." },
                    "name": { "type": "string", "description": "Optional PascalCase component name override." },
                    "target": { "type": "string", "description": "Target platform: html (default), swiftui, or compose." },
                    "from": { "type": "string", "description": "Input mode: auto (default), html, tailwind, or tokens." },
                    "tokensPath": { "type": "string", "description": "Optional explicit path to `tokens.pc` (auto-detected if omitted)." },
                    "strict": { "type": "boolean", "description": "Verify with strict lint preset and flag unmapped tokens." },
                    "verify": { "type": "boolean", "description": "Run `paperclip_verify` automatically after translation (default true)." },
                    "captureVisual": { "type": "boolean", "description": "Capture headless browser contact-sheet PNG & layout oracle (requires outPath + html target)." }
                },
                "required": ["source"]
            }
        }),
        json!({
            "name": "paperclip_project_html",
            "description": "Forward Lens: project an existing `.pc` component to editable Constrained HTML + Tailwind with `data-pc-id` anchors so edits can be projected back without losing `@frame`, `style extends`, `transition`, or custom mounts.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "path": { "type": "string", "description": "Workspace-relative path to `.pc` file." },
                    "component": { "type": "string", "description": "Optional component name (defaults to first component)." }
                },
                "required": ["path"]
            },
            "annotations": { "readOnlyHint": true }
        }),
        json!({
            "name": "paperclip_apply_html",
            "description": "Backward Projection: diffs edited `data-pc-id` HTML + Tailwind against its base `.pc` snapshot (auto-loaded via `base-hash` or `basePc`) into granular invertible `MutationOp`s. Routes through `dotwork_pc_mutate` (`SessionReconciler`: locks, drag leases, stale `baseRev` merge, per-actor Undo) when connected to a live Studio session, or performs lossless 3-way element/property AST merge offline.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "path": { "type": "string", "description": "Workspace-relative path to existing `.pc` file." },
                    "html": { "type": "string", "description": "Edited Constrained HTML + Tailwind from `paperclip_project_html`." },
                    "component": { "type": "string", "description": "Optional component name." },
                    "basePc": { "type": "string", "description": "Optional explicit base `.pc` source snapshot for 3-way merge (otherwise auto-resolved via `base-hash`)." },
                    "baseRev": { "type": "integer", "description": "Optional live session revision for commutative reconciliation through `SessionReconciler`." },
                    "sessionId": { "type": "string", "description": "Optional live Studio session ID (routes granular `MutationOp`s through `dotwork_pc_mutate`)." },
                    "force": { "type": "boolean", "description": "Force apply even when offline 3-way merge reports same-property conflicts." },
                    "strict": { "type": "boolean", "description": "Verify with strict lint preset." },
                    "captureVisual": { "type": "boolean", "description": "Capture headless Chrome contact-sheet PNG & layout audit." },
                    "dryRun": { "type": "boolean", "description": "Preview projected `.pc`, `mutationOps`, and diff without writing." }
                },
                "required": ["path", "html"]
            }
        }),
    ]
}

fn is_local_tool(name: &str) -> bool {
    LOCAL_TOOL_NAMES.contains(&name)
}

/// Dispatch one JSON-RPC 2.0 MCP message. Returns `None` for notifications (messages with no `id`).
pub fn handle_rpc(cfg: &McpBridgeConfig, body: &Value) -> Option<Value> {
    let id = body.get("id").cloned();
    let method = body.get("method").and_then(Value::as_str).unwrap_or("");
    let params = body.get("params").cloned().unwrap_or_else(|| json!({}));

    // JSON-RPC notifications have no "id" and MUST NOT receive a response on stdout.
    let is_notification = id.is_none() || method.starts_with("notifications/");
    if is_notification && id.is_none() {
        return None;
    }
    let id = id.unwrap_or(Value::Null);

    let reply = match method {
        "initialize" => {
            if let Some(ref url) = cfg.remote_url {
                let _ = http_post_json(url, cfg, body);
            }
            let mut server_info = json!({
                "name": SERVER_NAME,
                "version": env!("CARGO_PKG_VERSION"),
            });
            if let Some(ref url) = cfg.remote_url {
                server_info["bridgeUrl"] = json!(url);
            }
            json!({
                "jsonrpc": "2.0",
                "id": id,
                "result": {
                    "protocolVersion": PROTOCOL_VERSION,
                    "serverInfo": server_info,
                    "capabilities": {
                        "tools": {},
                        "resources": {},
                        "prompts": {}
                    }
                }
            })
        }
        "notifications/initialized" | "ping" => json!({
            "jsonrpc": "2.0",
            "id": id,
            "result": {}
        }),
        "tools/list" => {
            if cfg.resolved_profile() == dotwork_mcp_schema::ToolProfile::Coding {
                let mut tools = dotwork_mcp_schema::coding_tools_list();
                if let Some(ref sid) = cfg.session_id {
                    for t in &mut tools {
                        relax_session_requirement(t, sid);
                    }
                }
                return Some(json!({
                    "jsonrpc": "2.0",
                    "id": id,
                    "result": { "tools": tools }
                }));
            }
            let mut merged = Vec::new();
            let mut seen = BTreeSet::new();
            if let Some(ref url) = cfg.remote_url {
                match http_post_json(url, cfg, body) {
                    Ok(remote) => {
                        if let Some(arr) = remote
                            .get("result")
                            .and_then(|r| r.get("tools"))
                            .and_then(Value::as_array)
                        {
                            for t in arr {
                                let name = t.get("name").and_then(Value::as_str).unwrap_or("");
                                if !name.is_empty() {
                                    seen.insert(name.to_string());
                                }
                                let mut t = t.clone();
                                if let Some(ref sid) = cfg.session_id {
                                    relax_session_requirement(&mut t, sid);
                                }
                                merged.push(t);
                            }
                        }
                    }
                    Err(e) => {
                        eprintln!("[dotwork mcp] remote tools/list failed ({url}): {e}; serving local CLI tools.");
                    }
                }
            }
            for tool in local_tools_list() {
                let name = tool.get("name").and_then(Value::as_str).unwrap_or("");
                if seen.insert(name.to_string()) {
                    merged.push(tool);
                }
            }
            json!({
                "jsonrpc": "2.0",
                "id": id,
                "result": { "tools": merged }
            })
        }
        "tools/call" => {
            let name = params.get("name").and_then(Value::as_str).unwrap_or("");
            let args = params.get("arguments").cloned().unwrap_or_else(|| json!({}));

            // Canonical 13 coding tools: always forward to the live dotwork-server whenever a
            // remote URL is configured (server auto-resolves sole active session when `sessionId`
            // is omitted), and only fall back to local offline execution when running standalone
            // (no live server) or explicitly targeting a local filesystem `--dir` / `surface`.
            if dotwork_mcp_schema::is_coding_tool(name) {
                let prefer_local = matches!(name, "dotwork_scaffold_engine" | "dotwork_kit")
                    && (args.get("dir").is_some() || args.get("surface").is_some());
                if cfg.remote_url.is_some() && !prefer_local {
                    let url = cfg.remote_url.as_deref().unwrap();
                    return Some(match http_post_json(url, cfg, &{
                        let mut b = bind_session(body, cfg.session_id.as_deref());
                        absolutize_open_path(&mut b, &cfg.cwd);
                        b
                    }) {
                        Ok(mut remote) => {
                            if let Some(obj) = remote.as_object_mut() {
                                obj.insert("id".to_string(), id);
                            }
                            remote
                        }
                        Err(e) => json!({
                            "jsonrpc": "2.0",
                            "id": id,
                            "result": {
                                "content": [{ "type": "text", "text": format!("MCP bridge error calling \"{name}\" at {url}: {e}") }],
                                "isError": true
                            }
                        }),
                    });
                }
                return Some(match execute_coding_tool_offline(cfg, name, &args) {
                    Ok(content) => json!({
                        "jsonrpc": "2.0",
                        "id": id,
                        "result": { "content": content, "isError": false }
                    }),
                    Err(msg) => json!({
                        "jsonrpc": "2.0",
                        "id": id,
                        "result": { "content": [{ "type": "text", "text": msg }], "isError": true }
                    }),
                });
            }

            // `paperclip_verify` forwards to `dotwork-server` when connected AND using live session/staging,
            // otherwise runs standalone locally with zero Studio daemon required!
            let run_verify_locally = name == "paperclip_verify"
                && (cfg.remote_url.is_none()
                    || (args.get("sessionId").is_none()
                        && cfg.session_id.is_none()
                        && !args.get("stage").and_then(Value::as_bool).unwrap_or(false)));

            // `dotwork_engine_scaffold` forwards to `dotwork-server` when connected AND targeting a live
            // session (matching the remote schema advertised in `tools/list`), avoiding silent shadowing.
            let forward_scaffold_remote = name == "dotwork_engine_scaffold"
                && cfg.remote_url.is_some()
                && (args.get("sessionId").is_some() || cfg.session_id.is_some())
                && args.get("dir").is_none()
                && args.get("surface").is_none();

            if (!forward_scaffold_remote && is_local_tool(name)) || run_verify_locally {
                match execute_local_tool(cfg, name, &args) {
                    Ok(content) => json!({
                        "jsonrpc": "2.0",
                        "id": id,
                        "result": {
                            "content": content,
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
            } else if let Some(ref url) = cfg.remote_url {
                match http_post_json(url, cfg, &{
                    let mut b = bind_session(body, cfg.session_id.as_deref());
                    absolutize_open_path(&mut b, &cfg.cwd);
                    b
                }) {
                    Ok(mut remote) => {
                        if let Some(obj) = remote.as_object_mut() {
                            obj.insert("id".to_string(), id);
                        }
                        remote
                    }
                    Err(e) => json!({
                        "jsonrpc": "2.0",
                        "id": id,
                        "result": {
                            "content": [{ "type": "text", "text": format!("MCP bridge error calling \"{name}\" at {url}: {e}") }],
                            "isError": true
                        }
                    }),
                }
            } else {
                json!({
                    "jsonrpc": "2.0",
                    "id": id,
                    "result": {
                        "content": [{ "type": "text", "text": format!("Unknown MCP tool \"{name}\" (no remote --url configured).") }],
                        "isError": true
                    }
                })
            }
        }
        "resources/list" => {
            let local_resources = vec![
                json!({
                    "uri": "dotwork://paperclip/spec",
                    "name": "Paperclip v2 Language Card",
                    "description": "Compiler-generated Paperclip v2 (.pc) syntax, portable states, expressions, and pitfalls.",
                    "mimeType": "text/markdown"
                }),
                json!({
                    "uri": "dotwork://paperclip/project-context",
                    "name": "Workspace Agent Briefing",
                    "description": "Live compressed workspace briefing: tokens, styles, contracts, components, targets, custom engines, and language card.",
                    "mimeType": "text/markdown"
                }),
            ];
            if let Some(ref url) = cfg.remote_url {
                let mut resp = forward_or_fallback(
                    url,
                    cfg,
                    body,
                    id,
                    json!({ "resources": local_resources }),
                );
                if let Some(arr) = resp
                    .pointer_mut("/result/resources")
                    .and_then(Value::as_array_mut)
                {
                    let existing: BTreeSet<String> = arr
                        .iter()
                        .filter_map(|r| r.get("uri").and_then(Value::as_str).map(str::to_string))
                        .collect();
                    for lr in local_resources {
                        if let Some(u) = lr.get("uri").and_then(Value::as_str) {
                            if !existing.contains(u) {
                                arr.push(lr);
                            }
                        }
                    }
                }
                resp
            } else {
                json!({
                    "jsonrpc": "2.0",
                    "id": id,
                    "result": { "resources": local_resources }
                })
            }
        }
        "prompts/list" => {
            if let Some(ref url) = cfg.remote_url {
                forward_or_fallback(url, cfg, body, id, json!({ "prompts": [] }))
            } else {
                json!({
                    "jsonrpc": "2.0",
                    "id": id,
                    "result": { "prompts": [] }
                })
            }
        }
        "resources/read" => {
            let uri = params.get("uri").and_then(Value::as_str).unwrap_or("");
            if uri == "dotwork://paperclip/spec" {
                json!({
                    "jsonrpc": "2.0",
                    "id": id,
                    "result": {
                        "contents": [{
                            "uri": uri,
                            "mimeType": "text/markdown",
                            "text": paperclip::spec::render_language_card()
                        }]
                    }
                })
            } else if uri == "dotwork://paperclip/project-context" {
                let root = crate::agent_cmd::resolve_project_root(&cfg.cwd);
                let briefing = crate::agent_cmd::build_agent_briefing_for_root(&root);
                json!({
                    "jsonrpc": "2.0",
                    "id": id,
                    "result": {
                        "contents": [{
                            "uri": uri,
                            "mimeType": "text/markdown",
                            "text": briefing.markdown
                        }]
                    }
                })
            } else if let Some(ref url) = cfg.remote_url {
                match http_post_json(url, cfg, body) {
                    Ok(mut remote) => {
                        if let Some(obj) = remote.as_object_mut() {
                            obj.insert("id".to_string(), id);
                        }
                        remote
                    }
                    Err(e) => json!({
                        "jsonrpc": "2.0",
                        "id": id,
                        "error": { "code": -32002, "message": format!("MCP bridge error ({url}): {e}") }
                    }),
                }
            } else {
                json!({
                    "jsonrpc": "2.0",
                    "id": id,
                    "error": { "code": -32002, "message": format!("Unknown local resource \"{uri}\" (no connected dotwork-server).") }
                })
            }
        }
        "prompts/get" => {
            if let Some(ref url) = cfg.remote_url {
                match http_post_json(url, cfg, body) {
                    Ok(mut remote) => {
                        if let Some(obj) = remote.as_object_mut() {
                            obj.insert("id".to_string(), id);
                        }
                        remote
                    }
                    Err(e) => json!({
                        "jsonrpc": "2.0",
                        "id": id,
                        "error": { "code": -32002, "message": format!("MCP bridge error ({url}): {e}") }
                    }),
                }
            } else {
                json!({
                    "jsonrpc": "2.0",
                    "id": id,
                    "error": { "code": -32002, "message": format!("{method} requires a connected dotwork-server (--url or DOTWORK_SERVER_URL).") }
                })
            }
        }
        other => {
            if let Some(ref url) = cfg.remote_url {
                match http_post_json(url, cfg, body) {
                    Ok(mut remote) => {
                        if let Some(obj) = remote.as_object_mut() {
                            obj.insert("id".to_string(), id);
                        }
                        remote
                    }
                    Err(_) => json!({
                        "jsonrpc": "2.0",
                        "id": id,
                        "error": { "code": -32601, "message": format!("Unknown MCP method \"{other}\"") }
                    }),
                }
            } else {
                json!({
                    "jsonrpc": "2.0",
                    "id": id,
                    "error": { "code": -32601, "message": format!("Unknown MCP method \"{other}\"") }
                })
            }
        }
    };
    Some(reply)
}

fn forward_or_fallback(
    url: &str,
    cfg: &McpBridgeConfig,
    body: &Value,
    id: Value,
    fallback_result: Value,
) -> Value {
    match http_post_json(url, cfg, body) {
        Ok(mut remote) => {
            if let Some(obj) = remote.as_object_mut() {
                obj.insert("id".to_string(), id);
            }
            remote
        }
        Err(e) => {
            eprintln!("[dotwork mcp] remote forward failed ({url}): {e}");
            json!({
                "jsonrpc": "2.0",
                "id": id,
                "result": fallback_result
            })
        }
    }
}

fn text_block(val: &Value) -> Vec<Value> {
    vec![json!({
        "type": "text",
        "text": serde_json::to_string_pretty(val).unwrap_or_default()
    })]
}

fn execute_coding_tool_offline(
    cfg: &McpBridgeConfig,
    name: &str,
    args: &Value,
) -> Result<Vec<Value>, String> {
    let req_str = |k: &str| -> Result<String, String> {
        args.get(k)
            .and_then(Value::as_str)
            .map(str::to_string)
            .ok_or_else(|| format!("Missing required argument \"{k}\"."))
    };
    match name {
        "dotwork_context" => {
            let dir = args
                .get("dir")
                .and_then(Value::as_str)
                .map(|p| {
                    let pb = PathBuf::from(p);
                    if pb.is_absolute() { pb } else { cfg.cwd.join(pb) }
                })
                .unwrap_or_else(|| cfg.cwd.clone());
            let root = crate::agent_cmd::resolve_project_root(&dir);
            let briefing = crate::agent_cmd::build_agent_briefing_for_root(&root);
            let include_map = args
                .get("includeMap")
                .and_then(Value::as_bool)
                .unwrap_or(true);
            let target_filter = args.get("target").and_then(Value::as_str);
            let reg = load_project_schema_registry(&root);
            let mut schemas = reg.list();
            if let Some(tf) = target_filter.filter(|s| !s.trim().is_empty()) {
                schemas.retain(|s| s.id == tf || s.id.starts_with("custom/"));
            }
            let mut out = json!({
                "ok": true,
                "root": root.display().to_string(),
                "summary": briefing.summary,
                "markdown": briefing.markdown,
                "targetSchemas": schemas,
            });
            if include_map {
                let mut pc_files = std::collections::BTreeMap::new();
                for rel in collect_workspace_pc_files(&root) {
                    if let Ok(src) = std::fs::read_to_string(root.join(&rel)) {
                        pc_files.insert(rel, src);
                    }
                }
                let ast_map = dotwork_paperclip::synthesize_live_ast_map(&pc_files);
                out["liveAstMap"] = serde_json::to_value(ast_map).unwrap_or(Value::Null);
            }
            Ok(text_block(&out))
        }
        "dotwork_inspect" => {
            let path_str = req_str("path")?;
            let full = resolve_cli_path(&cfg.cwd, &path_str);
            let graph = paperclip::PcGraph::load_fs(&full)
                .map_err(|e| format!("failed to load {}: {e}", full.display()))?;
            let root = crate::agent_cmd::resolve_project_root(full.parent().unwrap_or(&cfg.cwd));
            let reg = load_project_schema_registry(&root);
            let focus = args.get("focus").and_then(Value::as_str);
            let outline = paperclip::outline_graph(
                &graph,
                &paperclip::OutlineOptions {
                    focus: focus.map(str::to_string),
                    ..Default::default()
                },
            )?;
            let diagnostics = paperclip::validate_graph(&graph, &reg);
            let mut out = json!({
                "ok": true,
                "path": full.display().to_string(),
                "outline": outline,
                "diagnostics": diagnostics,
            });
            if let Some(nid) = args.get("nodeId").and_then(Value::as_str) {
                let empty_variants = BTreeSet::new();
                if let Ok(node_info) =
                    paperclip::inspect_node_with_registry(&graph, nid, &empty_variants, Some(&reg))
                {
                    out["node"] = serde_json::to_value(node_info).unwrap_or(Value::Null);
                }
            }
            if args
                .get("includeSource")
                .and_then(Value::as_bool)
                .unwrap_or(false)
            {
                if let Ok(src) = std::fs::read_to_string(&full) {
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
            Ok(text_block(&out))
        }
        "dotwork_verify" => {
            let path = args.get("path").and_then(Value::as_str);
            let source = args.get("source").and_then(Value::as_str);
            let auto_fix = args.get("autoFix").and_then(Value::as_bool).unwrap_or(false)
                || args
                    .get("computeHeal")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
            let preset = args
                .get("preset")
                .and_then(Value::as_str)
                .and_then(|s| match s {
                    "off" => Some(paperclip::LintPreset::Off),
                    "relaxed" => Some(paperclip::LintPreset::Relaxed),
                    "recommended" => Some(paperclip::LintPreset::Recommended),
                    "strict" => Some(paperclip::LintPreset::Strict),
                    _ => None,
                });
            let variants: Vec<String> = args
                .get("variants")
                .and_then(Value::as_array)
                .map(|arr| {
                    arr.iter()
                        .filter_map(Value::as_str)
                        .map(str::to_string)
                        .collect()
                })
                .unwrap_or_default();
            let mut extra_files = std::collections::BTreeMap::new();
            if let Some(obj) = args.get("files").and_then(Value::as_object) {
                for (k, v) in obj {
                    if let Some(text) = v.as_str() {
                        extra_files.insert(k.clone(), text.to_string());
                    }
                }
            }
            // Strictly read-only (`write = false`)!
            let res = crate::agent_cmd::execute_verify_local(
                &cfg.cwd,
                path,
                source,
                &extra_files,
                auto_fix,
                false,
                preset,
                variants,
            )?;
            let capture_visual = args
                .get("visual")
                .or_else(|| args.get("captureVisual"))
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let mut val = serde_json::to_value(&res).map_err(|e| e.to_string())?;
            let mut inline_png: Option<Vec<u8>> = None;
            let mut visual_passed: Option<bool> = None;
            if capture_visual && res.valid {
                let root = crate::agent_cmd::resolve_project_root_or(&cfg.cwd, &cfg.cwd);
                let effective_src = res.fixed_source.as_deref().or(source);
                if let Ok(vm) = crate::visual_matrix::run_visual_matrix_for_file(
                    &root,
                    &res.path,
                    effective_src,
                    &extra_files,
                    None,
                    None,
                ) {
                    inline_png = vm.png_bytes.clone();
                    visual_passed = Some(vm.layout_passed);
                    if let Some(obj) = val.as_object_mut() {
                        obj.insert(
                            "visualMatrix".to_string(),
                            serde_json::to_value(&vm).unwrap_or(Value::Null),
                        );
                        if !vm.layout_passed {
                            obj.insert("ok".to_string(), json!(false));
                        }
                    }
                } else {
                    visual_passed = Some(false);
                }
            }
            let effective_for_hash = res
                .fixed_source
                .clone()
                .or_else(|| source.map(str::to_string))
                .or_else(|| std::fs::read_to_string(resolve_cli_path(&cfg.cwd, &res.path)).ok())
                .unwrap_or_default();
            let receipt = dotwork_mcp_schema::VerificationReceipt::for_source(
                &res.path,
                res.target.as_deref().unwrap_or("html"),
                &effective_for_hash,
                res.valid,
                res.error_count,
                res.warning_count,
                visual_passed,
            );
            let stall_directive = if let Ok(mut sb) = LOCAL_STALL_BREAKER.lock() {
                if !res.valid {
                    let sig = res
                        .diagnostics
                        .iter()
                        .take(3)
                        .map(|d| format!("{}:{}", d.code, d.message))
                        .collect::<Vec<_>>()
                        .join("|");
                    sb.record_failure(&res.path, &sig)
                } else {
                    sb.record_success(&res.path);
                    None
                }
            } else {
                None
            };
            if let Some(obj) = val.as_object_mut() {
                obj.insert(
                    "verificationReceipt".to_string(),
                    serde_json::to_value(&receipt).unwrap_or(Value::Null),
                );
                if let Some(dir) = stall_directive {
                    obj.insert("stallDirective".to_string(), json!(dir));
                }
            }
            let mut content = text_block(&val);
            if let Some(png) = inline_png {
                content.push(json!({
                    "type": "image",
                    "data": base64::engine::general_purpose::STANDARD.encode(&png),
                    "mimeType": "image/png"
                }));
            }
            Ok(content)
        }
        "dotwork_apply_slices" => {
            if args.get("takeId").is_some_and(|v| !v.is_null()) {
                return Err(
                    "`takeId` staging requires a running live Dotwork server (`dotwork dev` / `dotwork-serve`); refusing to write Take-targeted slices directly to disk offline."
                        .to_string(),
                );
            }
            let default_file = args.get("file").and_then(Value::as_str).unwrap_or("pc/app.pc");
            let default_target = args.get("target").and_then(Value::as_str).unwrap_or("html");
            let raw_slices = args
                .get("slices")
                .and_then(Value::as_array)
                .ok_or_else(|| "dotwork_apply_slices requires `slices` array.".to_string())?;
            let mut written_files = Vec::new();
            let mut committed = Vec::new();
            let mut foundation_updated = false;
            let mut tokens_src_for_slices: Option<String> = None;

            // Merge optional `themeTokens` into `tokensFile` (default sibling `tokens.pc`) offline.
            let tokens_rel = args
                .get("tokensFile")
                .and_then(Value::as_str)
                .map(str::to_string)
                .unwrap_or_else(|| {
                    let parent = Path::new(default_file).parent().unwrap_or_else(|| Path::new(""));
                    if parent.as_os_str().is_empty() {
                        "tokens.pc".to_string()
                    } else {
                        parent.join("tokens.pc").to_string_lossy().replace('\\', "/")
                    }
                });
            let tokens_full = resolve_cli_path(&cfg.cwd, &tokens_rel);
            let existing_tokens = std::fs::read_to_string(&tokens_full).ok();
            if let Some(foundation) =
                dotwork_paperclip::slice::parse_ui_foundation_tokens_json(args, Some("any"))
            {
                if let Some(merged_tokens) = dotwork_paperclip::slice::merge_ui_foundation(
                    existing_tokens.as_deref(),
                    &tokens_rel,
                    &foundation,
                )? {
                    if let Some(parent) = tokens_full.parent() {
                        let _ = std::fs::create_dir_all(parent);
                    }
                    std::fs::write(&tokens_full, &merged_tokens)
                        .map_err(|e| format!("failed to write {}: {e}", tokens_full.display()))?;
                    foundation_updated = true;
                    written_files.push(tokens_rel.clone());
                    tokens_src_for_slices = Some(merged_tokens);
                }
            }
            if tokens_src_for_slices.is_none() {
                tokens_src_for_slices = existing_tokens;
            }

            for item in raw_slices {
                let slice_name = item
                    .get("name")
                    .and_then(Value::as_str)
                    .ok_or_else(|| "Each slice requires `name`.".to_string())?;
                let src = item
                    .get("source")
                    .and_then(Value::as_str)
                    .ok_or_else(|| format!("Slice \"{slice_name}\" requires `source`."))?;
                let file = item
                    .get("file")
                    .and_then(Value::as_str)
                    .unwrap_or(default_file);
                let fmt = item.get("format").and_then(Value::as_str);
                let full_path = resolve_cli_path(&cfg.cwd, file);
                if fmt == Some("html") && src.contains("data-pc-id") && full_path.exists() {
                    let (_val, _) = crate::import_cmd::execute_apply_local(
                        &cfg.cwd,
                        file,
                        src,
                        Some(slice_name),
                        None,
                        None,
                        false,
                        args.get("strict").and_then(Value::as_bool).unwrap_or(false),
                        false,
                        false,
                    )?;
                    committed.push(slice_name.to_string());
                    if !written_files.contains(&file.to_string()) {
                        written_files.push(file.to_string());
                    }
                    continue;
                }
                let spec = dotwork_paperclip::slice::parse_ui_slice_spec_json(item, default_target)?;
                let target = spec.target.as_str();
                let mut pc_context = std::collections::BTreeMap::new();
                if let Some(ref ts) = tokens_src_for_slices {
                    pc_context.insert(tokens_rel.clone(), ts.clone());
                }
                let compiled = dotwork_paperclip::slice::compile_ui_slice(
                    &spec,
                    tokens_src_for_slices.as_ref().map(|_| tokens_rel.as_str()),
                    file,
                    &pc_context,
                )?;
                let existing = std::fs::read_to_string(&full_path)
                    .unwrap_or_else(|_| format!("target {target}\n"));
                let mut doc = paperclip::parse_document(&existing, file)
                    .map_err(|e| format!("failed to parse {file}: {e}"))?;
                if !paperclip::apply_mutation(&mut doc, &compiled.op) {
                    return Err(format!(
                        "failed to apply slice `{slice_name}` to {file}"
                    ));
                }
                if let Some(parent) = full_path.parent() {
                    let _ = std::fs::create_dir_all(parent);
                }
                let out_src = paperclip::serialize_document(&doc);
                std::fs::write(&full_path, out_src)
                    .map_err(|e| format!("failed to write {}: {e}", full_path.display()))?;
                committed.push(slice_name.to_string());
                if !written_files.contains(&file.to_string()) {
                    written_files.push(file.to_string());
                }
            }
            Ok(text_block(&json!({
                "ok": true,
                "foundationUpdated": foundation_updated,
                "files": written_files,
                "committedComponents": committed,
            })))
        }
        "dotwork_project_html" => {
            let path = req_str("path")?;
            let component = args.get("component").and_then(Value::as_str);
            let val = crate::import_cmd::execute_project_local(&cfg.cwd, &path, component, None)?;
            Ok(text_block(&val))
        }
        "dotwork_refactor" => {
            let op_val = dotwork_mcp_schema::build_graph_mutation_op_json(args)?;
            let op: paperclip::GraphMutationOp = serde_json::from_value(op_val)
                .map_err(|e| format!("Invalid dotwork_refactor op: {e}"))?;
            let dry_run = args.get("dryRun").and_then(Value::as_bool).unwrap_or(false);
            let dir = args
                .get("dir")
                .and_then(Value::as_str)
                .map(|p| resolve_cli_path(&cfg.cwd, p))
                .unwrap_or_else(|| cfg.cwd.clone());
            let root = crate::agent_cmd::resolve_project_root(&dir);
            let mut files = std::collections::BTreeMap::new();
            for rel in collect_workspace_pc_files(&root) {
                if let Ok(src) = std::fs::read_to_string(root.join(&rel)) {
                    files.insert(rel, src);
                }
            }
            let entry = op.primary_file();
            let loader = paperclip::MemoryFileLoader { files: files.clone() };
            let mut graph = paperclip::PcGraph::load(&entry, &loader)
                .map_err(|e| format!("failed to load workspace graph for {entry}: {e}"))?;
            // Include all sibling workspace `.pc` files so callers importing `entry` are also refactored.
            for (rel, src) in &files {
                if !graph.documents.contains_key(rel) {
                    if let Ok(doc) = paperclip::parse_document(src, rel) {
                        graph.documents.insert(rel.clone(), std::sync::Arc::new(doc));
                    }
                }
            }
            let outcome = paperclip::apply_graph_op(&mut graph, &op)
                .map_err(|e| format!("refactor failed: {e}"))?;
            if !dry_run {
                for rel in outcome.changed_files.iter().chain(outcome.added_files.iter()) {
                    if let Some(doc) = graph.documents.get(rel) {
                        let dest = root.join(rel);
                        if let Some(p) = dest.parent() {
                            let _ = std::fs::create_dir_all(p);
                        }
                        std::fs::write(&dest, paperclip::serialize_document(doc))
                            .map_err(|e| format!("write {}: {e}", dest.display()))?;
                    }
                }
                for rel in &outcome.removed_files {
                    let _ = std::fs::remove_file(root.join(rel));
                }
            }
            Ok(text_block(&json!({
                "ok": true,
                "dryRun": dry_run,
                "changedFiles": outcome.changed_files,
                "addedFiles": outcome.added_files,
                "removedFiles": outcome.removed_files,
                "externalApiImpacts": outcome.external_api_impacts,
            })))
        }
        "dotwork_kit" => {
            let action = req_str("action")?;
            match action.as_str() {
                "list" => {
                    let items = dotwork_paperclip::kit_primitives();
                    Ok(text_block(&json!({ "ok": true, "primitives": items })))
                }
                "add" => {
                    let name = req_str("name")?;
                    let primitives: Vec<String> = name
                        .split(',')
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .map(str::to_string)
                        .collect();
                    let target = args.get("target").and_then(Value::as_str);
                    let dir = args.get("dir").and_then(Value::as_str);
                    let dry_run = args.get("dryRun").and_then(Value::as_bool).unwrap_or(false);
                    let res = crate::agent_cmd::execute_kit_add_local(
                        &cfg.cwd, primitives, target, dir, dry_run, false,
                    )?;
                    Ok(text_block(&res))
                }
                other => Err(format!("Unsupported dotwork_kit action \"{other}\".")),
            }
        }
        "dotwork_scaffold_engine" => execute_local_tool(cfg, "dotwork_engine_scaffold", args),
        "dotwork_import_html" => {
            let source = args
                .get("html")
                .or_else(|| args.get("source"))
                .and_then(Value::as_str)
                .ok_or_else(|| "dotwork_import_html requires `html`.".to_string())?;
            let (val, _) = crate::import_cmd::execute_import_local(
                &cfg.cwd,
                source,
                "auto",
                None,
                args.get("component").and_then(Value::as_str),
                args.get("tokensFile").and_then(Value::as_str),
                args.get("outPath").and_then(Value::as_str),
                args.get("strict").and_then(Value::as_bool).unwrap_or(false),
                true,
                false,
                true,
            )?;
            Ok(text_block(&val))
        }
        "dotwork_shotgun" | "dotwork_take" | "dotwork_point" | "dotwork_reply" => Err(format!(
            "Tool \"{name}\" requires a connected Dotwork session (run `dotwork serve` or open Dotwork Studio)."
        )),
        other => Err(format!("Unknown coding tool \"{other}\".")),
    }
}

fn resolve_cli_path(cwd: &Path, raw: &str) -> PathBuf {
    let p = PathBuf::from(raw);
    if p.is_absolute() { p } else { cwd.join(p) }
}

fn collect_workspace_pc_files(root: &Path) -> Vec<String> {
    let (pc_files, _) = crate::agent_cmd::collect_workspace_pc_and_schemas(root);
    pc_files.into_keys().collect()
}

fn execute_local_tool(cfg: &McpBridgeConfig, name: &str, args: &Value) -> Result<Vec<Value>, String> {
    let req_str = |k: &str| -> Result<String, String> {
        args.get(k)
            .and_then(Value::as_str)
            .map(str::to_string)
            .ok_or_else(|| format!("Missing required argument \"{k}\"."))
    };

    match name {
        "dotwork_project_config" => {
            let dir = args
                .get("dir")
                .and_then(Value::as_str)
                .map(PathBuf::from)
                .unwrap_or_else(|| cfg.cwd.clone());
            let loaded = DotworkConfig::load(&dir);
            Ok(text_block(&loaded.to_json()))
        }
        "dotwork_check" => {
            let targets_arg = args.get("targets");
            let run_targets = targets_arg.is_some_and(|v| {
                v.as_bool() == Some(true) || v.as_array().is_some_and(|a| !a.is_empty())
            });
            let result = if run_targets {
                let explicit: Vec<String> = targets_arg
                    .and_then(Value::as_array)
                    .map(|arr| {
                        arr.iter()
                            .filter_map(Value::as_str)
                            .map(str::to_string)
                            .collect()
                    })
                    .unwrap_or_default();
                let start = args
                    .get("path")
                    .and_then(Value::as_str)
                    .map(PathBuf::from)
                    .unwrap_or_else(|| cfg.cwd.clone());
                check_project_targets(&start, &explicit)
            } else if let Some(p) = args.get("path").and_then(Value::as_str) {
                check_path_value(Path::new(p))
            } else {
                check_project_paperclip(&cfg.cwd)
            };
            Ok(text_block(&result))
        }
        "dotwork_compile" => {
            let input = PathBuf::from(req_str("input")?);
            let out = PathBuf::from(req_str("out")?);
            let out_ext = out.extension().and_then(|s| s.to_str());
            if input.extension().and_then(|s| s.to_str()) == Some("pc")
                && matches!(out_ext, Some("swift" | "kt"))
            {
                let graph = paperclip::PcGraph::load_fs(&input)
                    .map_err(|e| format!("failed to load {}: {e}", input.display()))?;
                let proj_cfg = DotworkConfig::load(input.parent().unwrap_or(&cfg.cwd));
                let reg = load_project_schema_registry(&proj_cfg.root_dir);
                let errors: Vec<String> = paperclip::validate_graph(&graph, &reg)
                    .into_iter()
                    .filter(|d| matches!(d.severity, paperclip::DiagnosticSeverity::Error))
                    .map(|d| format!("{}:{}:{}: [{}] {}", d.file, d.line, d.col, d.code, d.message))
                    .collect();
                if !errors.is_empty() {
                    return Err(errors.join("\n"));
                }
                let (target_label, code, emitted_types, emitted_components) =
                    if out_ext == Some("swift") {
                        let sw_opts = paperclip_native::SwiftUiOptions {
                            platform_bindings: paperclip_native::collect_platform_bindings(
                                &reg, "swiftui",
                            ),
                            ..Default::default()
                        };
                        let compiled =
                            paperclip_native::compile_swiftui_with_options(&graph, &sw_opts)?;
                        (
                            "swiftui",
                            compiled.swift,
                            compiled.emitted_types,
                            compiled.emitted_components,
                        )
                    } else {
                        let opts = paperclip_native::ComposeOptions {
                            package: args
                                .get("package")
                                .and_then(Value::as_str)
                                .unwrap_or("paperclip.generated")
                                .to_string(),
                            platform_bindings: paperclip_native::collect_platform_bindings(
                                &reg, "compose",
                            ),
                            ..Default::default()
                        };
                        let compiled =
                            paperclip_native::compile_compose_with_options(&graph, &opts)?;
                        (
                            "compose",
                            compiled.kotlin,
                            compiled.emitted_types,
                            compiled.emitted_components,
                        )
                    };
                if let Some(parent) = out.parent() {
                    if !parent.as_os_str().is_empty() {
                        std::fs::create_dir_all(parent).map_err(|e| {
                            format!("failed to create {}: {e}", parent.display())
                        })?;
                    }
                }
                std::fs::write(&out, &code)
                    .map_err(|e| format!("failed to write {}: {e}", out.display()))?;
                return Ok(text_block(&json!({
                    "ok": true,
                    "target": target_label,
                    "out": out.display().to_string(),
                    "emittedTypes": emitted_types,
                    "emittedComponents": emitted_components,
                    "bytes": code.len(),
                })));
            }
            let platforms = match args.get("targets").and_then(Value::as_str) {
                Some(t) => parse_platforms(t).map_err(|e| e.to_string())?,
                None => vec![Platform::Web, Platform::Ios, Platform::Android],
            };
            let remix = remix_from_json(args);
            let packed = load_or_compile_bundle(&input, platforms, None, &remix)?;
            packed
                .write_file(&out, Container::Auto)
                .map_err(|e| format!("failed to write {}: {e}", out.display()))?;
            let bytes = std::fs::metadata(&out).map(|m| m.len()).unwrap_or(0);
            Ok(text_block(&json!({
                "ok": true,
                "out": out.display().to_string(),
                "skinHash": packed.bundle.skin_hash,
                "bytes": bytes,
            })))
        }
        "dotwork_export_web" => {
            let input = PathBuf::from(req_str("input")?);
            let to = PathBuf::from(req_str("to")?);
            let export_args = ExportArgs {
                inputs: vec![input],
                target: "web".to_string(),
                to,
                title: args.get("title").and_then(Value::as_str).map(str::to_string),
                name: args.get("name").and_then(Value::as_str).map(str::to_string),
                player_js: args.get("player").and_then(Value::as_str).map(PathBuf::from),
                spices: None,
                container: Container::Auto,
                remix: remix_from_json(args),
            };
            let summary = execute_export(&export_args)?;
            Ok(text_block(&summary))
        }
        "dotwork_render" => {
            let input = PathBuf::from(req_str("input")?);
            let out = PathBuf::from(req_str("out")?);
            let render_args = RenderArgs {
                input,
                out,
                width: args.get("width").and_then(Value::as_u64).map(|n| n as u32),
                height: args.get("height").and_then(Value::as_u64).map(|n| n as u32),
                time: args.get("time").and_then(Value::as_f64).unwrap_or(0.0),
                frames: args.get("frames").and_then(Value::as_u64).map(|n| n as u32),
                spices: None,
                remix: remix_from_json(args),
            };
            let (summary, png_bytes) = execute_render(&render_args)?;
            let mut content = text_block(&summary);
            if args
                .get("includeImage")
                .and_then(Value::as_bool)
                .unwrap_or(false)
            {
                content.push(json!({
                    "type": "image",
                    "data": base64::engine::general_purpose::STANDARD.encode(&png_bytes),
                    "mimeType": "image/png"
                }));
            }
            Ok(content)
        }
        "dotwork_pc_inspect" => {
            let path_str = req_str("path")?;
            let path = Path::new(&path_str);
            let graph = paperclip::PcGraph::load_fs(path)
                .map_err(|e| format!("failed to parse {}: {e}", path.display()))?;
            let doc = graph.entry_doc()?;
            let target = doc
                .target
                .clone()
                .unwrap_or_else(|| "html".to_string());
            let components: Vec<Value> = doc
                .components
                .iter()
                .map(|c| {
                    json!({
                        "name": c.name,
                        "public": c.is_public,
                        "props": c.props.iter().map(|p| p.name.clone()).collect::<Vec<_>>(),
                        "variants": c.variants.iter().map(|v| format!("{:?}", v.kind)).collect::<Vec<_>>(),
                    })
                })
                .collect();
            let tokens: Vec<Value> = doc
                .tokens
                .iter()
                .map(|t| json!({ "name": t.name, "public": t.is_public }))
                .collect();
            let imports: Vec<Value> = doc
                .imports
                .iter()
                .map(|imp| json!({ "path": imp.path, "namespace": imp.namespace }))
                .collect();
            Ok(text_block(&json!({
                "ok": true,
                "path": path.display().to_string(),
                "target": target,
                "documentsLoaded": graph.documents.len(),
                "components": components,
                "tokens": tokens,
                "imports": imports,
            })))
        }
        "paperclip_verify" => {
            let path = args.get("path").and_then(Value::as_str);
            let source = args.get("source").and_then(Value::as_str);
            let auto_fix = args.get("autoFix").and_then(Value::as_bool).unwrap_or(false);
            let write = args.get("write").and_then(Value::as_bool).unwrap_or(false);
            let preset = args
                .get("preset")
                .and_then(Value::as_str)
                .and_then(|s| match s {
                    "off" => Some(paperclip::LintPreset::Off),
                    "relaxed" => Some(paperclip::LintPreset::Relaxed),
                    "recommended" => Some(paperclip::LintPreset::Recommended),
                    "strict" => Some(paperclip::LintPreset::Strict),
                    _ => None,
                });
            let variants: Vec<String> = args
                .get("variants")
                .and_then(Value::as_array)
                .map(|arr| {
                    arr.iter()
                        .filter_map(Value::as_str)
                        .map(str::to_string)
                        .collect()
                })
                .unwrap_or_default();
            let mut extra_files = std::collections::BTreeMap::new();
            if let Some(obj) = args.get("files").and_then(Value::as_object) {
                for (k, v) in obj {
                    if let Some(text) = v.as_str() {
                        extra_files.insert(k.clone(), text.to_string());
                    }
                }
            }
            let res = crate::agent_cmd::execute_verify_local(
                &cfg.cwd,
                path,
                source,
                &extra_files,
                auto_fix,
                write && auto_fix,
                preset,
                variants,
            )?;
            let capture_visual = args
                .get("captureVisual")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let mut val = serde_json::to_value(&res).map_err(|e| e.to_string())?;
            let mut inline_png: Option<Vec<u8>> = None;
            if capture_visual && res.valid {
                let root = crate::agent_cmd::resolve_project_root_or(&cfg.cwd, &cfg.cwd);
                let effective_src = res.fixed_source.as_deref().or(source);
                if let Ok(vm) = crate::visual_matrix::run_visual_matrix_for_file(
                    &root,
                    &res.path,
                    effective_src,
                    &extra_files,
                    None,
                    None,
                ) {
                    inline_png = vm.png_bytes.clone();
                    if let Some(obj) = val.as_object_mut() {
                        obj.insert(
                            "visualMatrix".to_string(),
                            serde_json::to_value(&vm).unwrap_or(Value::Null),
                        );
                        if !vm.layout_passed {
                            obj.insert("ok".to_string(), json!(false));
                        }
                    }
                }
            }
            let mut content = text_block(&val);
            if let Some(png) = inline_png {
                content.push(json!({
                    "type": "image",
                    "data": base64::engine::general_purpose::STANDARD.encode(&png),
                    "mimeType": "image/png"
                }));
            }
            Ok(content)
        }
        "dotwork_agent_context" => {
            let dir = args
                .get("dir")
                .and_then(Value::as_str)
                .map(PathBuf::from)
                .unwrap_or_else(|| cfg.cwd.clone());
            let root = crate::agent_cmd::resolve_project_root(&dir);
            let briefing = crate::agent_cmd::build_agent_briefing_for_root(&root);
            let summary_only = args
                .get("summaryOnly")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            if summary_only {
                Ok(text_block(&json!({ "ok": true, "summary": briefing.summary })))
            } else {
                Ok(text_block(&json!({
                    "ok": true,
                    "summary": briefing.summary,
                    "markdown": briefing.markdown,
                })))
            }
        }
        "dotwork_kit_list" => {
            let items = dotwork_paperclip::kit_primitives();
            Ok(text_block(&json!({ "ok": true, "primitives": items })))
        }
        "dotwork_kit_add" => {
            let primitives: Vec<String> = args
                .get("primitives")
                .and_then(Value::as_array)
                .map(|arr| {
                    arr.iter()
                        .filter_map(Value::as_str)
                        .map(str::to_string)
                        .collect()
                })
                .unwrap_or_default();
            let target = args.get("target").and_then(Value::as_str);
            let dir = args.get("dir").and_then(Value::as_str);
            let dry_run = args.get("dryRun").and_then(Value::as_bool).unwrap_or(false);
            let overwrite = args
                .get("overwrite")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let res = crate::agent_cmd::execute_kit_add_local(
                &cfg.cwd, primitives, target, dir, dry_run, overwrite,
            )?;
            Ok(text_block(&res))
        }
        "dotwork_engine_scaffold" => {
            let name = args
                .get("name")
                .and_then(Value::as_str)
                .ok_or_else(|| "dotwork_engine_scaffold requires `name`".to_string())?
                .to_string();
            let dir = args
                .get("dir")
                .and_then(Value::as_str)
                .map(|p| cfg.cwd.join(p))
                .or_else(|| Some(cfg.cwd.clone()));
            let label = args.get("label").and_then(Value::as_str).map(str::to_string);
            let surface = args.get("surface").and_then(Value::as_str).map(str::to_string);
            let wrapper = args.get("wrapper").and_then(Value::as_bool).unwrap_or(false);
            let bleed = args
                .get("bleed")
                .and_then(Value::as_u64)
                .and_then(|v| u32::try_from(v).ok());
            let receipt = crate::scaffold_cmd::scaffold_custom_engine(
                &crate::scaffold_cmd::EngineScaffoldOpts {
                    name,
                    dir,
                    label,
                    surface,
                    wrapper,
                    bleed,
                },
            )?;
            Ok(text_block(&receipt))
        }
        "dotwork_test_matrix" => {
            let path = args.get("path").and_then(Value::as_str);
            let visual = args.get("visual").and_then(Value::as_bool).unwrap_or(true);
            let update = args.get("update").and_then(Value::as_bool).unwrap_or(false);
            let strict = args.get("strict").and_then(Value::as_bool).unwrap_or(false);
            let threshold = args
                .get("threshold")
                .and_then(Value::as_f64)
                .unwrap_or(0.5);
            let include_image = args
                .get("includeImage")
                .and_then(Value::as_bool)
                .unwrap_or(true);
            let (summary, sheet_png) = crate::visual_matrix::execute_test_matrix_local(
                &cfg.cwd, path, visual, update, threshold, strict,
            )?;
            let mut content = text_block(&summary);
            if include_image {
                if let Some(png) = sheet_png {
                    content.push(json!({
                        "type": "image",
                        "data": base64::engine::general_purpose::STANDARD.encode(&png),
                        "mimeType": "image/png"
                    }));
                }
            }
            Ok(content)
        }
        "paperclip_import" => {
            let source = args
                .get("source")
                .and_then(Value::as_str)
                .ok_or_else(|| "paperclip_import requires `source`.".to_string())?;
            let from_mode = args.get("from").and_then(Value::as_str).unwrap_or("auto");
            let target = args.get("target").and_then(Value::as_str);
            let name = args.get("name").and_then(Value::as_str);
            let tokens_path = args.get("tokensPath").and_then(Value::as_str);
            let out_path = args.get("outPath").and_then(Value::as_str);
            let strict = args.get("strict").and_then(Value::as_bool).unwrap_or(false);
            let verify = args.get("verify").and_then(Value::as_bool).unwrap_or(true);
            let visual = args
                .get("captureVisual")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let (val, png_opt) = crate::import_cmd::execute_import_local(
                &cfg.cwd,
                source,
                from_mode,
                target,
                name,
                tokens_path,
                out_path,
                strict,
                verify,
                visual,
                true,
            )?;
            let mut content = text_block(&val);
            if let Some(png) = png_opt {
                content.push(json!({
                    "type": "image",
                    "data": base64::engine::general_purpose::STANDARD.encode(&png),
                    "mimeType": "image/png"
                }));
            }
            Ok(content)
        }
        "paperclip_project_html" => {
            let path = args
                .get("path")
                .and_then(Value::as_str)
                .ok_or_else(|| "paperclip_project_html requires `path`.".to_string())?;
            let component = args.get("component").and_then(Value::as_str);
            let val = crate::import_cmd::execute_project_local(&cfg.cwd, path, component, None)?;
            Ok(text_block(&val))
        }
        "paperclip_apply_html" => {
            let path = args
                .get("path")
                .and_then(Value::as_str)
                .ok_or_else(|| "paperclip_apply_html requires `path`.".to_string())?;
            let html = args
                .get("html")
                .and_then(Value::as_str)
                .ok_or_else(|| "paperclip_apply_html requires `html`.".to_string())?;
            let component = args.get("component").and_then(Value::as_str);
            let base_pc = args.get("basePc").and_then(Value::as_str);
            let base_rev = args.get("baseRev").and_then(Value::as_u64);
            let session_id = args
                .get("sessionId")
                .and_then(Value::as_str)
                .or(cfg.session_id.as_deref());
            let force = args.get("force").and_then(Value::as_bool).unwrap_or(false);
            let strict = args.get("strict").and_then(Value::as_bool).unwrap_or(false);
            let visual = args
                .get("captureVisual")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let dry_run = args.get("dryRun").and_then(Value::as_bool).unwrap_or(false);

            // When connected to a live `dotwork-server` session, route the Lens diff as granular
            // invertible `MutationOp`s through `dotwork_pc_mutate` (`SessionReconciler`: locks,
            // drag leases, stale `baseRev` commutative merge, live agent cursor, per-actor Undo).
            if !dry_run {
                if let (Some(url), Some(sid)) = (cfg.remote_url.as_deref(), session_id) {
                    let (_full, _root, prepared) = crate::import_cmd::prepare_lens_three_way_local(
                        &cfg.cwd, path, html, component, None, base_pc, strict,
                    )?;
                    if !prepared.mutation_ops.is_empty() {
                        let mut mutate_args = json!({
                            "sessionId": sid,
                            "path": path,
                            "ops": prepared.mutation_ops,
                            "label": format!("Lens apply ({})", prepared.component_name),
                        });
                        if let Some(rev) = base_rev {
                            mutate_args["baseRev"] = json!(rev);
                        }
                        let rpc = json!({
                            "jsonrpc": "2.0",
                            "id": 1,
                            "method": "tools/call",
                            "params": {
                                "name": "dotwork_pc_mutate",
                                "arguments": mutate_args
                            }
                        });
                        let remote = http_post_json(url, cfg, &rpc)
                            .map_err(|e| format!("Live dotwork_pc_mutate reconcile failed: {e}"))?;
                        let is_err = remote
                            .pointer("/result/isError")
                            .and_then(Value::as_bool)
                            .unwrap_or(false)
                            || remote.get("error").is_some();
                        let reply = json!({
                            "ok": !is_err,
                            "reconciledLive": true,
                            "path": path,
                            "componentName": prepared.component_name,
                            "mutationOps": prepared.mutation_ops,
                            "usedComponentFallback": prepared.used_component_fallback,
                            "diff": prepared.diff,
                            "liveResponse": remote.get("result").or_else(|| remote.get("error")).cloned().unwrap_or(Value::Null),
                        });
                        if is_err {
                            return Err(serde_json::to_string_pretty(&reply)
                                .unwrap_or_else(|_| "Live reconcile blocked".into()));
                        }
                        return Ok(text_block(&reply));
                    }
                }
            }

            let (val, png_opt) = crate::import_cmd::execute_apply_local(
                &cfg.cwd, path, html, component, None, base_pc, force, strict, visual, dry_run,
            )?;
            let mut content = text_block(&val);
            if let Some(png) = png_opt {
                content.push(json!({
                    "type": "image",
                    "data": base64::engine::general_purpose::STANDARD.encode(&png),
                    "mimeType": "image/png"
                }));
            }
            Ok(content)
        }
        other => Err(format!("Unknown local tool \"{other}\".")),
    }
}

fn remix_from_json(args: &Value) -> Remix {
    let mut remix = Remix::default();
    if let Some(scene) = args.get("scene").and_then(Value::as_str) {
        remix.scene = Some(scene.to_string());
    }
    if let Some(seed) = args.get("seed").and_then(Value::as_str) {
        remix.seed = Some(seed.to_string());
    }
    if let Some(params) = args.get("params").and_then(Value::as_object) {
        for (k, v) in params {
            remix.params.insert(k.clone(), v.clone());
        }
    }
    if let Some(roles) = args.get("roles").and_then(Value::as_object) {
        for (k, v) in roles {
            if let Some(s) = v.as_str() {
                remix.roles.insert(k.clone(), s.to_string());
            }
        }
    }
    remix
}

/// Minimal zero-dependency HTTP/1.1 JSON POST client over `std::net::TcpStream`.
/// Supports `http://host[:port]/path`, `Content-Length`, and `Transfer-Encoding: chunked`.
fn compute_http_read_timeout(payload: &Value) -> Duration {
    let params = payload.get("params");
    let tool_name = params
        .and_then(|p| p.get("name"))
        .and_then(Value::as_str)
        .unwrap_or("");
    let args = params.and_then(|p| p.get("arguments"));
    if matches!(tool_name, "room_wait" | "dotwork_reply") {
        let wait_ms = args
            .and_then(|a| a.get("waitMs").or_else(|| a.get("timeoutMs")))
            .and_then(Value::as_u64)
            .unwrap_or(18_000)
            .min(120_000);
        return Duration::from_millis(wait_ms + 15_000);
    }
    if matches!(
        tool_name,
        "dotwork_shotgun"
            | "dotwork_verify"
            | "dotwork_apply_slices"
            | "session_designer_turn"
            | "session_export"
            | "session_paint_asset"
            | "dotwork_craft_medium"
            | "paperclip_verify"
    ) {
        return Duration::from_secs(180);
    }
    Duration::from_secs(60)
}

fn http_post_json(url: &str, cfg: &McpBridgeConfig, payload: &Value) -> Result<Value, String> {
    let rest = url
        .strip_prefix("http://")
        .ok_or_else(|| format!("MCP bridge currently supports http:// URLs, got \"{url}\"."))?;
    let (authority, path) = match rest.find('/') {
        Some(idx) => (&rest[..idx], &rest[idx..]),
        None => (rest, "/mcp"),
    };
    let (host, port) = if let Some(after_bracket) = authority.strip_prefix('[') {
        let (v6, rest) = after_bracket
            .split_once(']')
            .ok_or_else(|| format!("Invalid IPv6 host in URL \"{url}\"."))?;
        let parsed_port = if rest.is_empty() {
            80u16
        } else if let Some(p) = rest.strip_prefix(':') {
            p.parse::<u16>()
                .map_err(|_| format!("Invalid port \"{p}\" in URL \"{url}\"."))?
        } else {
            return Err(format!("Invalid authority \"{authority}\" in URL \"{url}\"."));
        };
        (v6, parsed_port)
    } else {
        match authority.rsplit_once(':') {
            Some((h, p)) => {
                let parsed = p
                    .parse::<u16>()
                    .map_err(|_| format!("Invalid port \"{p}\" in URL \"{url}\"."))?;
                (h, parsed)
            }
            None => (authority, 80u16),
        }
    };

    let dial_target = if host.contains(':') {
        format!("[{host}]:{port}")
    } else {
        format!("{host}:{port}")
    };
    let addr = dial_target
        .to_socket_addrs()
        .map_err(|e| format!("resolve {dial_target}: {e}"))?
        .next()
        .ok_or_else(|| format!("no socket address resolved for {dial_target}"))?;

    let mut stream = TcpStream::connect_timeout(&addr, Duration::from_secs(5))
        .map_err(|e| format!("connect {host}:{port}: {e}"))?;
    let read_timeout = compute_http_read_timeout(payload);
    let _ = stream.set_read_timeout(Some(read_timeout));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(15)));

    let body_bytes =
        serde_json::to_vec(payload).map_err(|e| format!("serialize JSON-RPC body: {e}"))?;
    let mut req = format!(
        "POST {path} HTTP/1.1\r\nHost: {authority}\r\nContent-Type: application/json\r\nAccept: application/json\r\nContent-Length: {}\r\nConnection: close\r\n",
        body_bytes.len()
    );
    if let Some(tok) = cfg.bearer_token.as_deref().filter(|t| !t.trim().is_empty()) {
        req.push_str(&format!("Authorization: Bearer {}\r\n", tok.trim()));
    }
    let mcp_sid = cfg.current_mcp_session_id();
    if !mcp_sid.trim().is_empty() {
        req.push_str(&format!("Mcp-Session-Id: {}\r\n", mcp_sid.trim()));
    }
    req.push_str(&format!(
        "X-Dotwork-Profile: {}\r\n",
        cfg.resolved_profile().as_str()
    ));
    if let Some(wid) = cfg.window_id.as_deref() {
        let clean: String = wid
            .trim()
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.'))
            .take(64)
            .collect();
        if !clean.is_empty() {
            req.push_str(&format!("X-Dotwork-Window: {clean}\r\n"));
        }
    }
    req.push_str("\r\n");

    let mut wire = req.into_bytes();
    wire.extend_from_slice(&body_bytes);
    stream
        .write_all(&wire)
        .and_then(|_| stream.flush())
        .map_err(|e| format!("write HTTP request: {e}"))?;

    let mut raw_response = Vec::new();
    stream
        .read_to_end(&mut raw_response)
        .map_err(|e| format!("read HTTP response: {e}"))?;

    let header_end = raw_response
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .ok_or_else(|| "Malformed HTTP response (missing header separator).".to_string())?;
    let headers_str = String::from_utf8_lossy(&raw_response[..header_end]);
    let status_line = headers_str.lines().next().unwrap_or("");
    let status_code: u16 = status_line
        .split_whitespace()
        .nth(1)
        .and_then(|s| s.parse().ok())
        .unwrap_or(0);

    for line in headers_str.lines() {
        if let Some((k, v)) = line.split_once(':') {
            if k.trim().eq_ignore_ascii_case("mcp-session-id") {
                let sid = v.trim();
                if !sid.is_empty() {
                    cfg.set_mcp_session_id(sid.to_string());
                }
            }
        }
    }

    let is_chunked = headers_str.lines().any(|line| {
        let lower = line.to_ascii_lowercase();
        lower.starts_with("transfer-encoding:") && lower.contains("chunked")
    });

    let raw_body = &raw_response[header_end + 4..];
    let decoded_body = if is_chunked {
        decode_chunked_body(raw_body)?
    } else {
        raw_body.to_vec()
    };

    if !(200..300).contains(&status_code) {
        return Err(format!(
            "HTTP {status_code} from {url}: {}",
            String::from_utf8_lossy(&decoded_body).trim()
        ));
    }

    serde_json::from_slice(&decoded_body)
        .map_err(|e| format!("invalid JSON response from {url}: {e}"))
}

fn decode_chunked_body(mut data: &[u8]) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    loop {
        let Some(pos) = data.windows(2).position(|w| w == b"\r\n") else {
            break;
        };
        let size_line = std::str::from_utf8(&data[..pos])
            .map_err(|_| "Invalid UTF-8 in chunk size.".to_string())?
            .split(';')
            .next()
            .unwrap_or("")
            .trim();
        let size = usize::from_str_radix(size_line, 16)
            .map_err(|e| format!("Invalid chunk size \"{size_line}\": {e}"))?;
        data = &data[pos + 2..];
        if size == 0 {
            break;
        }
        if data.len() < size {
            return Err("Truncated chunked HTTP response.".to_string());
        }
        out.extend_from_slice(&data[..size]);
        data = &data[size..];
        if data.starts_with(b"\r\n") {
            data = &data[2..];
        }
    }
    Ok(out)
}

/// Read the next JSON-RPC message from `reader`, supporting both MCP newline-delimited JSON
/// and LSP-style `Content-Length: N\r\n\r\n` framing.
fn read_next_message<R: BufRead>(reader: &mut R) -> io::Result<Option<String>> {
    let mut line = String::new();
    loop {
        line.clear();
        let n = reader.read_line(&mut line)?;
        if n == 0 {
            return Ok(None);
        }
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if trimmed.to_ascii_lowercase().starts_with("content-length:") {
            let len_str = trimmed
                .split_once(':')
                .map(|(_, v)| v.trim())
                .unwrap_or("0");
            const MAX_MCP_MESSAGE_BYTES: usize = 64 * 1024 * 1024;
            let content_len = len_str.parse::<usize>().unwrap_or(0);
            if content_len > MAX_MCP_MESSAGE_BYTES {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    format!("MCP Content-Length {content_len} exceeds maximum allowed size ({MAX_MCP_MESSAGE_BYTES})"),
                ));
            }
            // Consume remaining headers until blank line.
            loop {
                line.clear();
                let hn = reader.read_line(&mut line)?;
                if hn == 0 || line.trim().is_empty() {
                    break;
                }
            }
            let mut buf = vec![0u8; content_len];
            reader.read_exact(&mut buf)?;
            return Ok(Some(String::from_utf8_lossy(&buf).into_owned()));
        }
        return Ok(Some(trimmed.to_string()));
    }
}

pub fn run_mcp_cli(arguments: &[String]) -> u8 {
    let mut url_arg: Option<String> = None;
    let mut session_arg: Option<String> = None;
    let mut window_arg: Option<String> = None;
    let mut worktree_arg: Option<PathBuf> = None;
    let mut profile_arg: Option<String> = None;
    let mut dump_schema = false;
    let mut standalone = false;

    let mut i = 0;
    while i < arguments.len() {
        match arguments[i].as_str() {
            "--url" => {
                i += 1;
                let Some(val) = arguments.get(i) else {
                    eprintln!("--url requires an HTTP URL (e.g. http://127.0.0.1:8651/mcp).");
                    return 2;
                };
                url_arg = Some(val.clone());
            }
            "--profile" => {
                i += 1;
                let Some(val) = arguments.get(i).filter(|v| !v.trim().is_empty()) else {
                    eprintln!("--profile requires `coding` or `studio`.");
                    return 2;
                };
                profile_arg = Some(val.trim().to_string());
            }
            "--dump-schema" => dump_schema = true,
            "--session" | "--window" | "--worktree" => {
                let flag = arguments[i].clone();
                i += 1;
                let Some(val) = arguments.get(i).filter(|v| !v.trim().is_empty()) else {
                    eprintln!("{flag} requires a value.");
                    return 2;
                };
                if flag == "--session" {
                    session_arg = Some(val.trim().to_string());
                } else if flag == "--window" {
                    window_arg = Some(val.trim().to_string());
                } else {
                    worktree_arg = Some(PathBuf::from(val));
                }
            }
            "--standalone" => standalone = true,
            "-h" | "--help" => {
                println!(
                    "Usage: dotwork mcp [--profile coding|studio] [--dump-schema] [--url <http://127.0.0.1:8651/mcp>] [--session <id>] [--window <id>] [--worktree <path>] [--standalone]\n\
                     Serve JSON-RPC 2.0 MCP over stdin/stdout (defaults to 13-tool `--profile coding`; opt into `--profile studio` for full Studio/media tools)."
                );
                return 0;
            }
            other => {
                eprintln!("Unknown argument \"{other}\" for `dotwork mcp`.");
                return 2;
            }
        }
        i += 1;
    }

    if dump_schema {
        let profile = profile_arg
            .as_deref()
            .and_then(dotwork_mcp_schema::ToolProfile::parse)
            .unwrap_or(dotwork_mcp_schema::ToolProfile::Coding);
        if profile == dotwork_mcp_schema::ToolProfile::Studio {
            let mut tools = dotwork_mcp_schema::coding_tools_list();
            tools.extend(local_tools_list());
            print!(
                "{}",
                dotwork_mcp_schema::render_schema_lockfile_for_tools(profile, &tools)
            );
        } else {
            print!("{}", dotwork_mcp_schema::render_schema_lockfile(profile));
        }
        return 0;
    }

    let cwd = worktree_arg.unwrap_or_else(|| std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")));
    if let Err(e) = std::env::set_current_dir(&cwd) {
        eprintln!("--worktree {}: {e}", cwd.display());
        return 2;
    }
    let mut session_id = session_arg.or_else(|| {
        std::env::var("DOTWORK_SESSION_ID").ok().map(|s| s.trim().to_string()).filter(|s| !s.is_empty())
    });
    let project_cfg = DotworkConfig::load(&cwd);

    let explicit_url = if standalone {
        None
    } else {
        url_arg
            .or_else(|| {
                std::env::var("DOTWORK_SERVER_URL")
                    .ok()
                    .filter(|s| !s.trim().is_empty())
            })
            .or(project_cfg.mcp.url)
    };

    let discovered = if !standalone && explicit_url.is_none() {
        default_daemons_dir().and_then(|dir| discover_live_daemon_in_dir(&dir, &cwd))
    } else {
        None
    };

    let remote_url = if standalone {
        None
    } else {
        explicit_url
            .or_else(|| discovered.as_ref().map(|d| d.endpoint.clone()))
            .map(|u| normalize_mcp_url(&u))
    };
    if session_id.is_none() {
        session_id = discovered.as_ref().and_then(|d| d.session_id.clone());
    }

    let bearer_token = std::env::var("DOTWORK_SERVER_TOKEN")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .or_else(|| {
            std::env::var("DOTWORK_AUTH_TOKEN")
                .ok()
                .filter(|s| !s.trim().is_empty())
        })
        .or_else(|| discovered.and_then(|d| d.bearer_token));

    let window_id = window_arg.or_else(|| {
        std::env::var("DOTWORK_WINDOW_ID")
            .ok()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
    });

    let bridge_cfg = McpBridgeConfig {
        remote_url,
        bearer_token,
        cwd,
        session_id,
        window_id,
        mcp_session_id: Arc::new(Mutex::new(generate_bridge_mcp_session_id())),
        profile: profile_arg,
    };

    let stdout_shared = Arc::new(Mutex::new(io::stdout()));
    let sse_stop = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let sse_thread = if let Some(ref url) = bridge_cfg.remote_url {
        if std::env::var("DOTWORK_MCP_DISABLE_SSE").as_deref() != Ok("1") {
            let url_clone = url.clone();
            let cfg_clone = McpBridgeConfig {
                remote_url: bridge_cfg.remote_url.clone(),
                bearer_token: bridge_cfg.bearer_token.clone(),
                cwd: bridge_cfg.cwd.clone(),
                session_id: bridge_cfg.session_id.clone(),
                window_id: bridge_cfg.window_id.clone(),
                mcp_session_id: Arc::clone(&bridge_cfg.mcp_session_id),
                profile: bridge_cfg.profile.clone(),
            };
            let out_clone = Arc::clone(&stdout_shared);
            let stop_clone = Arc::clone(&sse_stop);
            Some(std::thread::spawn(move || {
                run_http_sse_push_reader(&url_clone, &cfg_clone, out_clone, stop_clone);
            }))
        } else {
            None
        }
    } else {
        None
    };

    let write_line = |line: &str| -> bool {
        let Ok(mut out) = stdout_shared.lock() else {
            return false;
        };
        writeln!(out, "{line}").is_ok() && out.flush().is_ok()
    };

    let stdin = io::stdin();
    let mut reader = BufReader::new(stdin.lock());

    loop {
        let raw = match read_next_message(&mut reader) {
            Ok(Some(msg)) => msg,
            Ok(None) => break,
            Err(e) => {
                eprintln!("[dotwork mcp] stdin read error: {e}");
                sse_stop.store(true, std::sync::atomic::Ordering::Relaxed);
                if let Some(t) = sse_thread {
                    let _ = t.join();
                }
                return 1;
            }
        };

        let parsed: Value = match serde_json::from_str(&raw) {
            Ok(v) => v,
            Err(e) => {
                let err_resp = json!({
                    "jsonrpc": "2.0",
                    "id": null,
                    "error": { "code": -32700, "message": format!("Parse error: {e}") }
                });
                let _ = write_line(&serde_json::to_string(&err_resp).unwrap_or_default());
                continue;
            }
        };

        if let Some(reply) = handle_rpc(&bridge_cfg, &parsed) {
            if let Ok(line) = serde_json::to_string(&reply) {
                if !write_line(&line) {
                    break;
                }
            }
        }
    }

    sse_stop.store(true, std::sync::atomic::Ordering::Relaxed);
    if let Some(t) = sse_thread {
        let _ = t.join();
    }
    0
}

/// Dedicated background `GET /mcp` SSE reader thread (pure stdlib `TcpStream`, zero `tokio`).
/// Streams server-pushed JSON-RPC 2.0 notifications (`notifications/dotwork/inbox`) atomically
/// onto the shared stdio stdout channel alongside normal request/response traffic.
fn run_http_sse_push_reader(
    url: &str,
    cfg: &McpBridgeConfig,
    stdout_shared: Arc<Mutex<io::Stdout>>,
    stop: Arc<std::sync::atomic::AtomicBool>,
) {
    use std::sync::atomic::Ordering;

    let Some(stripped) = url.strip_prefix("http://") else {
        return;
    };
    let (authority, base_path) = match stripped.find('/') {
        Some(idx) => (&stripped[..idx], &stripped[idx..]),
        None => (stripped, "/mcp"),
    };
    let path = if let Some(ref sid) = cfg.session_id {
        if base_path.contains('?') {
            format!("{base_path}&sessionId={sid}")
        } else {
            format!("{base_path}?sessionId={sid}")
        }
    } else {
        base_path.to_string()
    };
    let (host, port) = if let Some(rest) = authority.strip_prefix('[') {
        let Some((v6, rem)) = rest.split_once(']') else {
            return;
        };
        let p = rem
            .strip_prefix(':')
            .and_then(|s| s.parse::<u16>().ok())
            .unwrap_or(80);
        (v6, p)
    } else {
        match authority.rsplit_once(':') {
            Some((h, p)) => (h, p.parse::<u16>().unwrap_or(80)),
            None => (authority, 80),
        }
    };
    let dial_target = if host.contains(':') {
        format!("[{host}]:{port}")
    } else {
        format!("{host}:{port}")
    };

    let mut backoff_ms = 200u64;
    let sleep_backoff = |ms: u64, stop: &std::sync::atomic::AtomicBool| -> bool {
        for _ in 0..(ms / 50).max(1) {
            if stop.load(Ordering::Relaxed) {
                return false;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        true
    };
    while !stop.load(Ordering::Relaxed) {
        let Ok(mut addrs) = dial_target.to_socket_addrs() else {
            return;
        };
        let Some(addr) = addrs.next() else {
            return;
        };
        let Ok(mut stream) = TcpStream::connect_timeout(&addr, Duration::from_secs(2)) else {
            if !sleep_backoff(backoff_ms, &stop) {
                return;
            }
            backoff_ms = (backoff_ms * 2).min(2000);
            continue;
        };
        let _ = stream.set_read_timeout(Some(Duration::from_millis(150)));
        let _ = stream.set_write_timeout(Some(Duration::from_secs(5)));

        let mut req = format!(
            "GET {path} HTTP/1.1\r\nHost: {authority}\r\nAccept: text/event-stream\r\nCache-Control: no-cache\r\nConnection: keep-alive\r\n"
        );
        if let Some(tok) = cfg.bearer_token.as_deref().filter(|t| !t.trim().is_empty()) {
            req.push_str(&format!("Authorization: Bearer {}\r\n", tok.trim()));
        }
        let mcp_sid = cfg.current_mcp_session_id();
        if !mcp_sid.trim().is_empty() {
            req.push_str(&format!("Mcp-Session-Id: {}\r\n", mcp_sid.trim()));
        }
        req.push_str("\r\n");
        if stream.write_all(req.as_bytes()).is_err() || stream.flush().is_err() {
            if !sleep_backoff(backoff_ms, &stop) {
                return;
            }
            backoff_ms = (backoff_ms * 2).min(2000);
            continue;
        }

        // Read HTTP response headers + stream SSE lines (handles both raw and chunked framing).
        let mut raw_buf: Vec<u8> = Vec::new();
        let mut headers_done = false;
        let mut is_chunked = false;
        let mut status_ok = false;
        let mut received_sse_data = false;
        let mut sse_text = String::new();
        let mut tmp = [0u8; 4096];

        while !stop.load(Ordering::Relaxed) {
            match stream.read(&mut tmp) {
                Ok(0) => break,
                Ok(n) => {
                    raw_buf.extend_from_slice(&tmp[..n]);
                    if !headers_done {
                        if let Some(hdr_end) = raw_buf.windows(4).position(|w| w == b"\r\n\r\n") {
                            let hdr_str = String::from_utf8_lossy(&raw_buf[..hdr_end]);
                            let first_line = hdr_str.lines().next().unwrap_or("");
                            status_ok = first_line.contains(" 200 ");
                            let is_sse = hdr_str
                                .lines()
                                .any(|l| {
                                    let low = l.to_ascii_lowercase();
                                    low.starts_with("content-type:") && low.contains("text/event-stream")
                                });
                            if !status_ok || !is_sse {
                                // Remote server does not support GET /mcp SSE (e.g. simple mock); exit cleanly.
                                return;
                            }
                            is_chunked = hdr_str.lines().any(|l| {
                                let low = l.to_ascii_lowercase();
                                low.starts_with("transfer-encoding:") && low.contains("chunked")
                            });
                            raw_buf.drain(..hdr_end + 4);
                            headers_done = true;
                        } else {
                            continue;
                        }
                    }

                    // Decode newly arrived body bytes (chunked or identity) into `sse_text`.
                    if is_chunked {
                        loop {
                            let Some(line_end) = raw_buf.windows(2).position(|w| w == b"\r\n") else {
                                break;
                            };
                            let size_hex = String::from_utf8_lossy(&raw_buf[..line_end]);
                            let size_str = size_hex.split(';').next().unwrap_or("").trim();
                            let Ok(chunk_len) = usize::from_str_radix(size_str, 16) else {
                                break;
                            };
                            if chunk_len == 0 {
                                raw_buf.clear();
                                break;
                            }
                            let total_needed = line_end + 2 + chunk_len + 2;
                            if raw_buf.len() < total_needed {
                                break;
                            }
                            let payload = &raw_buf[line_end + 2..line_end + 2 + chunk_len];
                            sse_text.push_str(&String::from_utf8_lossy(payload));
                            raw_buf.drain(..total_needed);
                            received_sse_data = true;
                        }
                    } else if !raw_buf.is_empty() {
                        sse_text.push_str(&String::from_utf8_lossy(&raw_buf));
                        raw_buf.clear();
                        received_sse_data = true;
                    }

                    if received_sse_data {
                        backoff_ms = 200;
                    }

                    // Drain complete newline-delimited SSE lines and emit valid JSON-RPC notifications.
                    while let Some(nl) = sse_text.find('\n') {
                        let line = sse_text[..nl].trim_end_matches('\r').to_string();
                        sse_text.drain(..nl + 1);
                        if let Some(data) = line.strip_prefix("data:") {
                            let trimmed = data.trim();
                            if let Ok(v) = serde_json::from_str::<Value>(trimmed) {
                                if v.get("jsonrpc").and_then(Value::as_str) == Some("2.0")
                                    && v.get("method").and_then(Value::as_str).is_some()
                                {
                                    if let Ok(compact) = serde_json::to_string(&v) {
                                        if let Ok(mut out) = stdout_shared.lock() {
                                            if writeln!(out, "{compact}").is_err() || out.flush().is_err() {
                                                return;
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
                Err(e) if matches!(e.kind(), io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut) => {
                    continue;
                }
                Err(_) => break,
            }
        }
        if !status_ok {
            return;
        }
        // Back off before reconnecting after an EOF or socket error so a dropping server never spins CPU.
        if !sleep_backoff(backoff_ms, &stop) {
            return;
        }
        backoff_ms = (backoff_ms * 2).min(2000);
    }
}

#[cfg(test)]
mod session_binding_tests {
    use super::*;

    #[test]
    fn a_bound_session_fills_in_only_missing_ids() {
        let call = json!({"method": "tools/call", "params": {"name": "session_brief", "arguments": {}}});
        assert_eq!(bind_session(&call, Some("node-7"))["params"]["arguments"]["sessionId"], "node-7");
        let named = json!({"method": "tools/call", "params": {"name": "session_brief", "arguments": {"sessionId": "other"}}});
        assert_eq!(bind_session(&named, Some("node-7"))["params"]["arguments"]["sessionId"], "other");
        let bare = json!({"method": "tools/call", "params": {"name": "session_brief"}});
        assert_eq!(bind_session(&bare, Some("node-7"))["params"]["arguments"]["sessionId"], "node-7");
        assert_eq!(bind_session(&call, None), call);
    }

    #[test]
    fn a_bound_session_makes_session_id_optional_in_schemas() {
        let mut tool = json!({"name": "session_brief", "inputSchema": {"properties": {"sessionId": {"type": "string"}}, "required": ["sessionId", "focus"]}});
        relax_session_requirement(&mut tool, "node-7");
        assert_eq!(tool["inputSchema"]["required"], json!(["focus"]));
        assert!(tool["inputSchema"]["properties"]["sessionId"]["description"].as_str().unwrap().contains("node-7"));
    }

    #[test]
    fn session_open_paths_resolve_in_the_worktree() {
        let mut call = json!({"params": {"name": "session_open", "arguments": {"path": "design/app.dotproj"}}});
        absolutize_open_path(&mut call, Path::new("/work/tree"));
        assert_eq!(call["params"]["arguments"]["path"], "/work/tree/design/app.dotproj");
        let mut other = json!({"params": {"name": "dotwork_check", "arguments": {"path": "x.pc"}}});
        absolutize_open_path(&mut other, Path::new("/work/tree"));
        assert_eq!(other["params"]["arguments"]["path"], "x.pc");
    }

    #[test]
    fn mcp_bridge_persists_distinct_session_ids_and_forwards_window_header() {
        use std::net::TcpListener;
        use std::thread;

        let listener = TcpListener::bind("127.0.0.1:0").expect("bind mock mcp server");
        let addr = listener.local_addr().unwrap();
        let captured: Arc<Mutex<Vec<(String, Option<String>, Option<String>)>>> =
            Arc::new(Mutex::new(Vec::new()));
        let captured_srv = captured.clone();

        let srv = thread::spawn(move || {
            for i in 0..4 {
                let (mut stream, _) = listener.accept().expect("accept");
                let mut buf = [0u8; 4096];
                let n = stream.read(&mut buf).unwrap_or(0);
                let raw = String::from_utf8_lossy(&buf[..n]).to_string();
                let (hdrs, body) = raw.split_once("\r\n\r\n").unwrap_or((&raw, "{}"));
                let mut mcp_sid = None;
                let mut win_hdr = None;
                for line in hdrs.lines() {
                    if let Some((k, v)) = line.split_once(':') {
                        if k.trim().eq_ignore_ascii_case("mcp-session-id") {
                            mcp_sid = Some(v.trim().to_string());
                        } else if k.trim().eq_ignore_ascii_case("x-dotwork-window") {
                            win_hdr = Some(v.trim().to_string());
                        }
                    }
                }
                let val: Value = serde_json::from_str(body.trim()).unwrap_or(Value::Null);
                let method = val.get("method").and_then(Value::as_str).unwrap_or("").to_string();
                captured_srv.lock().unwrap().push((method.clone(), mcp_sid.clone(), win_hdr));
                let issued = if method == "initialize" {
                    format!("srv-mcp-sess-{}", i + 1)
                } else {
                    mcp_sid.unwrap_or_default()
                };
                let resp_body = json!({"jsonrpc":"2.0","id":1,"result":{"content":[{"type":"text","text":"ok"}],"isError":false}}).to_string();
                let resp = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nMcp-Session-Id: {issued}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{resp_body}",
                    resp_body.len()
                );
                let _ = stream.write_all(resp.as_bytes());
            }
        });

        let url = format!("http://{addr}/mcp");
        let cfg_a = McpBridgeConfig {
            remote_url: Some(url.clone()),
            bearer_token: None,
            cwd: PathBuf::from("."),
            session_id: None,
            window_id: Some("win-chat-a".to_string()),
            mcp_session_id: Arc::new(Mutex::new(generate_bridge_mcp_session_id())),
            profile: None,
        };
        let cfg_b = McpBridgeConfig {
            remote_url: Some(url),
            bearer_token: None,
            cwd: PathBuf::from("."),
            session_id: None,
            window_id: Some("win-chat-b".to_string()),
            mcp_session_id: Arc::new(Mutex::new(generate_bridge_mcp_session_id())),
            profile: None,
        };
        assert_ne!(cfg_a.current_mcp_session_id(), cfg_b.current_mcp_session_id());

        let init = json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"clientInfo":{"name":"Antigravity"}}});
        let call = json!({"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"sessions_list","arguments":{}}});

        let _ = handle_rpc(&cfg_a, &init);
        let _ = handle_rpc(&cfg_a, &call);
        let _ = handle_rpc(&cfg_b, &init);
        let _ = handle_rpc(&cfg_b, &call);
        srv.join().expect("server thread");

        let log = captured.lock().unwrap();
        assert_eq!(log.len(), 4);
        assert_eq!(log[0].0, "initialize");
        assert_eq!(log[0].2.as_deref(), Some("win-chat-a"));
        assert_eq!(log[1].0, "tools/call");
        assert_eq!(log[1].1.as_deref(), Some("srv-mcp-sess-1"));
        assert_eq!(log[1].2.as_deref(), Some("win-chat-a"));
        assert_eq!(log[2].0, "initialize");
        assert_eq!(log[2].2.as_deref(), Some("win-chat-b"));
        assert_eq!(log[3].0, "tools/call");
        assert_eq!(log[3].1.as_deref(), Some("srv-mcp-sess-3"));
        assert_eq!(log[3].2.as_deref(), Some("win-chat-b"));
    }

    #[test]
    fn auto_discovers_live_daemon_across_nested_dotproj_and_prunes_dead_locks() {
        use std::net::TcpListener;
        use std::thread;

        let listener = TcpListener::bind("127.0.0.1:0").expect("bind mock health server");
        let addr = listener.local_addr().unwrap();
        let srv = thread::spawn(move || {
            if let Ok((mut stream, _)) = listener.accept() {
                let mut buf = [0u8; 512];
                let _ = stream.read(&mut buf);
                let _ = stream.write_all(
                    b"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: 11\r\nConnection: close\r\n\r\n{\"ok\":true}",
                );
            }
        });

        let tmp = std::env::temp_dir().join(format!("dotwork_mcp_disc_{}", std::process::id()));
        let daemons_dir = tmp.join("daemons");
        let repo_root = tmp.join("mothership");
        let dotproj = repo_root.join("design").join("mothership.dotproj");
        std::fs::create_dir_all(&daemons_dir).unwrap();
        std::fs::create_dir_all(&dotproj).unwrap();

        // Stale dead daemon entry (unreachable port) should be skipped & pruned.
        let dead_lock = daemons_dir.join("dead.json");
        std::fs::write(
            &dead_lock,
            serde_json::to_string(&json!({
                "endpoint": "http://127.0.0.1:1",
                "sessionId": "dead-sess",
                "projectRoot": dotproj.display().to_string(),
                "repoRoot": repo_root.display().to_string(),
                "startedAt": 9999999999999u64,
            }))
            .unwrap(),
        )
        .unwrap();

        // Live daemon registered at nested `design/mothership.dotproj` should match from `repo_root`.
        let live_lock = daemons_dir.join("live.json");
        std::fs::write(
            &live_lock,
            serde_json::to_string(&json!({
                "endpoint": format!("http://{addr}"),
                "sessionId": "live-sess-42",
                "projectRoot": dotproj.display().to_string(),
                "repoRoot": repo_root.display().to_string(),
                "startedAt": 1000u64,
            }))
            .unwrap(),
        )
        .unwrap();

        let found = discover_live_daemon_in_dir(&daemons_dir, &repo_root)
            .expect("should discover live daemon from enclosing repo root");
        srv.join().expect("health thread");

        assert_eq!(found.endpoint, format!("http://{addr}"));
        assert_eq!(found.session_id.as_deref(), Some("live-sess-42"));
        assert!(!dead_lock.exists(), "dead daemon lockfile should be auto-pruned");

        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn coding_tools_forward_to_remote_url_even_without_session_id_and_sort_by_started_at_ms() {
        use std::net::TcpListener;
        use std::thread;

        let listener = TcpListener::bind("127.0.0.1:0").expect("bind mock remote mcp");
        let addr = listener.local_addr().unwrap();
        let seen_methods = Arc::new(Mutex::new(Vec::<String>::new()));
        let seen_srv = Arc::clone(&seen_methods);
        let srv = thread::spawn(move || {
            if let Ok((mut stream, _)) = listener.accept() {
                let mut buf = [0u8; 4096];
                let n = stream.read(&mut buf).unwrap_or(0);
                let req = String::from_utf8_lossy(&buf[..n]);
                let body_str = req.split("\r\n\r\n").nth(1).unwrap_or("");
                if let Ok(v) = serde_json::from_str::<Value>(body_str) {
                    let tool = v.pointer("/params/name").and_then(Value::as_str).unwrap_or("").to_string();
                    seen_srv.lock().unwrap().push(tool);
                }
                let resp = serde_json::to_string(&json!({
                    "jsonrpc": "2.0",
                    "id": 9,
                    "result": { "content": [{ "type": "text", "text": "{\"ok\":true,\"from\":\"remote\"}" }], "isError": false }
                }))
                .unwrap();
                let wire = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    resp.len(),
                    resp
                );
                let _ = stream.write_all(wire.as_bytes());
            }
        });

        let cfg = McpBridgeConfig {
            remote_url: Some(format!("http://{addr}/mcp")),
            bearer_token: None,
            cwd: PathBuf::from("/"),
            session_id: None,
            window_id: None,
            mcp_session_id: Arc::new(Mutex::new("test-sid".to_string())),
            profile: Some("coding".to_string()),
        };

        // Even with cwd = "/" and sessionId omitted, dotwork_context MUST forward to remote_url
        // (never hang walking `/` offline!).
        let reply = handle_rpc(
            &cfg,
            &json!({
                "jsonrpc": "2.0",
                "id": 9,
                "method": "tools/call",
                "params": { "name": "dotwork_context", "arguments": {} }
            }),
        )
        .expect("rpc reply");
        srv.join().expect("server thread");

        assert_eq!(seen_methods.lock().unwrap().as_slice(), &["dotwork_context"]);
        let text = reply["result"]["content"][0]["text"].as_str().unwrap_or("");
        assert!(text.contains("\"from\":\"remote\""), "expected remote reply, got: {reply}");

        // Verify `startedAtMs` (the actual daemon lockfile schema) ranks newer daemons first.
        let l1 = TcpListener::bind("127.0.0.1:0").unwrap();
        let a1 = l1.local_addr().unwrap();
        let l2 = TcpListener::bind("127.0.0.1:0").unwrap();
        let a2 = l2.local_addr().unwrap();
        let t2 = thread::spawn(move || {
            if let Ok((mut s, _)) = l2.accept() {
                let mut b = [0u8; 512];
                let _ = s.read(&mut b);
                let _ = s.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 11\r\nConnection: close\r\n\r\n{\"ok\":true}");
            }
        });
        let tmp = tempfile::tempdir().unwrap();
        let daemons_dir = tmp.path().join("daemons");
        let proj = tmp.path().join("proj");
        std::fs::create_dir_all(&daemons_dir).unwrap();
        std::fs::create_dir_all(&proj).unwrap();
        std::fs::write(
            daemons_dir.join("older.json"),
            serde_json::to_string(&json!({
                "endpoint": format!("http://{a1}"),
                "projectRoot": proj.display().to_string(),
                "repoRoot": proj.display().to_string(),
                "startedAtMs": 1000u64,
            }))
            .unwrap(),
        )
        .unwrap();
        std::fs::write(
            daemons_dir.join("newer.json"),
            serde_json::to_string(&json!({
                "endpoint": format!("http://{a2}"),
                "projectRoot": proj.display().to_string(),
                "repoRoot": proj.display().to_string(),
                "startedAtMs": 9999u64,
            }))
            .unwrap(),
        )
        .unwrap();
        let picked = discover_live_daemon_in_dir(&daemons_dir, &proj).expect("picked newer daemon");
        drop(l1);
        t2.join().unwrap();
        assert_eq!(picked.endpoint, format!("http://{a2}"));
    }
}
