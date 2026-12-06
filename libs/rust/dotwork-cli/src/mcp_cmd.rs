//! `dotwork mcp [--url <http://...>] [--standalone]`
//!
//! Stdio JSON-RPC 2.0 Model Context Protocol (MCP) server and HTTP `/mcp` bridge.
//! - Always handles local CLI tools standalone (zero daemon required).
//! - When `--url`, `DOTWORK_SERVER_URL`, or `dotwork.toml` `[mcp].url` is configured,
//!   bridges transparently to `dotwork-server`'s HTTP `/mcp` endpoint (merging remote
//!   tools/resources/prompts with local CLI tools) over a zero-dependency `TcpStream` HTTP client.

#![forbid(unsafe_code)]

use std::collections::BTreeSet;
use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::path::{Path, PathBuf};
use std::time::Duration;

use base64::Engine as _;
use dotwork_export::{parse_platforms, Container, Remix};
use dotwork_schema::Platform;
use dotwork_studio::catalog;
use serde_json::{json, Value};

use crate::config::DotworkConfig;
use crate::export_cmd::{execute_export, load_or_compile_bundle, ExportArgs};
use crate::render_cmd::{execute_render, RenderArgs};
use crate::{check_path_value, check_project_paperclip};

const PROTOCOL_VERSION: &str = "2024-11-05";
const SERVER_NAME: &str = "dotwork-cli";

const LOCAL_TOOL_NAMES: &[&str] = &[
    "dotwork_commands",
    "dotwork_project_config",
    "dotwork_check",
    "dotwork_compile",
    "dotwork_export_web",
    "dotwork_render",
    "dotwork_pc_inspect",
];

#[derive(Debug, Clone)]
pub struct McpBridgeConfig {
    pub remote_url: Option<String>,
    pub bearer_token: Option<String>,
    pub cwd: PathBuf,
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

pub fn local_tools_list() -> Vec<Value> {
    vec![
        json!({
            "name": "dotwork_commands",
            "description": "List the Dotwork Studio command catalog with summaries and parameter schemas.",
            "inputSchema": {
                "type": "object",
                "properties": {}
            },
            "annotations": { "readOnlyHint": true }
        }),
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
            "description": "Validate a skin folder, look folder, .dotwork bundle, .pc file, or (when path is omitted) every .pc file configured in dotwork.toml.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "path": { "type": "string", "description": "Optional path to a skin folder, look folder, .dotwork bundle, or .pc file." }
                }
            },
            "annotations": { "readOnlyHint": true }
        }),
        json!({
            "name": "dotwork_compile",
            "description": "Compile a skin folder, module folder, .pc skin, or remix an existing .dotwork bundle to a .dotwork output file.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "input": { "type": "string", "description": "Path to skin dir, module dir, .pc file, or .dotwork bundle." },
                    "out": { "type": "string", "description": "Output .dotwork file path." },
                    "targets": { "type": "string", "description": "Comma-separated platform list: web,ios,android (default web,ios,android)." },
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
            let mut merged = Vec::new();
            let mut seen = BTreeSet::new();
            if let Some(ref url) = cfg.remote_url {
                match http_post_json(url, cfg.bearer_token.as_deref(), body) {
                    Ok(remote) => {
                        if let Some(arr) = remote
                            .get("result")
                            .and_then(|r| r.get("tools"))
                            .and_then(Value::as_array)
                        {
                            for t in arr {
                                if let Some(n) = t.get("name").and_then(Value::as_str) {
                                    seen.insert(n.to_string());
                                }
                                merged.push(t.clone());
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

            if is_local_tool(name) {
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
                match http_post_json(url, cfg.bearer_token.as_deref(), body) {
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
            if let Some(ref url) = cfg.remote_url {
                forward_or_fallback(url, cfg.bearer_token.as_deref(), body, id, json!({ "resources": [] }))
            } else {
                json!({
                    "jsonrpc": "2.0",
                    "id": id,
                    "result": { "resources": [] }
                })
            }
        }
        "prompts/list" => {
            if let Some(ref url) = cfg.remote_url {
                forward_or_fallback(url, cfg.bearer_token.as_deref(), body, id, json!({ "prompts": [] }))
            } else {
                json!({
                    "jsonrpc": "2.0",
                    "id": id,
                    "result": { "prompts": [] }
                })
            }
        }
        "resources/read" | "prompts/get" => {
            if let Some(ref url) = cfg.remote_url {
                match http_post_json(url, cfg.bearer_token.as_deref(), body) {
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
                match http_post_json(url, cfg.bearer_token.as_deref(), body) {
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
    token: Option<&str>,
    body: &Value,
    id: Value,
    fallback_result: Value,
) -> Value {
    match http_post_json(url, token, body) {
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

fn execute_local_tool(cfg: &McpBridgeConfig, name: &str, args: &Value) -> Result<Vec<Value>, String> {
    let req_str = |k: &str| -> Result<String, String> {
        args.get(k)
            .and_then(Value::as_str)
            .map(str::to_string)
            .ok_or_else(|| format!("Missing required argument \"{k}\"."))
    };

    match name {
        "dotwork_commands" => {
            let list: Vec<Value> = catalog::all().iter().map(|spec| spec.to_json()).collect();
            Ok(text_block(&json!({ "commands": list })))
        }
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
            let result = if let Some(p) = args.get("path").and_then(Value::as_str) {
                check_path_value(Path::new(p))
            } else {
                check_project_paperclip(&cfg.cwd)
            };
            Ok(text_block(&result))
        }
        "dotwork_compile" => {
            let input = PathBuf::from(req_str("input")?);
            let out = PathBuf::from(req_str("out")?);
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
fn http_post_json(url: &str, bearer_token: Option<&str>, payload: &Value) -> Result<Value, String> {
    let rest = url
        .strip_prefix("http://")
        .ok_or_else(|| format!("MCP bridge currently supports http:// URLs, got \"{url}\"."))?;
    let (authority, path) = match rest.find('/') {
        Some(idx) => (&rest[..idx], &rest[idx..]),
        None => (rest, "/mcp"),
    };
    let (host, port) = match authority.rsplit_once(':') {
        Some((h, p)) if !h.contains(']') => {
            let parsed = p
                .parse::<u16>()
                .map_err(|_| format!("Invalid port \"{p}\" in URL \"{url}\"."))?;
            (h, parsed)
        }
        _ => (authority, 80u16),
    };

    let addr = format!("{host}:{port}")
        .to_socket_addrs()
        .map_err(|e| format!("resolve {host}:{port}: {e}"))?
        .next()
        .ok_or_else(|| format!("no socket address resolved for {host}:{port}"))?;

    let mut stream = TcpStream::connect_timeout(&addr, Duration::from_secs(5))
        .map_err(|e| format!("connect {host}:{port}: {e}"))?;
    let _ = stream.set_read_timeout(Some(Duration::from_secs(30)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(10)));

    let body_bytes =
        serde_json::to_vec(payload).map_err(|e| format!("serialize JSON-RPC body: {e}"))?;
    let mut req = format!(
        "POST {path} HTTP/1.1\r\nHost: {authority}\r\nContent-Type: application/json\r\nAccept: application/json\r\nContent-Length: {}\r\nConnection: close\r\n",
        body_bytes.len()
    );
    if let Some(tok) = bearer_token.filter(|t| !t.trim().is_empty()) {
        req.push_str(&format!("Authorization: Bearer {}\r\n", tok.trim()));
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
            let content_len = len_str.parse::<usize>().unwrap_or(0);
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
            "--standalone" => standalone = true,
            "-h" | "--help" => {
                println!(
                    "Usage: dotwork mcp [--url <http://127.0.0.1:8651/mcp>] [--standalone]\n\
                     Serve JSON-RPC 2.0 MCP over stdin/stdout (standalone CLI tools + optional dotwork-server HTTP bridge)."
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

    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    let project_cfg = DotworkConfig::load(&cwd);

    let remote_url = if standalone {
        None
    } else {
        url_arg
            .or_else(|| {
                std::env::var("DOTWORK_SERVER_URL")
                    .ok()
                    .filter(|s| !s.trim().is_empty())
            })
            .or(project_cfg.mcp.url)
            .map(|u| normalize_mcp_url(&u))
    };

    let bearer_token = std::env::var("DOTWORK_SERVER_TOKEN")
        .ok()
        .filter(|s| !s.trim().is_empty());

    let bridge_cfg = McpBridgeConfig {
        remote_url,
        bearer_token,
        cwd,
    };

    let stdin = io::stdin();
    let stdout = io::stdout();
    let mut reader = BufReader::new(stdin.lock());
    let mut writer = stdout.lock();

    loop {
        let raw = match read_next_message(&mut reader) {
            Ok(Some(msg)) => msg,
            Ok(None) => break,
            Err(e) => {
                eprintln!("[dotwork mcp] stdin read error: {e}");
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
                let _ = writeln!(writer, "{}", serde_json::to_string(&err_resp).unwrap_or_default());
                let _ = writer.flush();
                continue;
            }
        };

        if let Some(reply) = handle_rpc(&bridge_cfg, &parsed) {
            if let Ok(line) = serde_json::to_string(&reply) {
                if writeln!(writer, "{line}").is_err() || writer.flush().is_err() {
                    break;
                }
            }
        }
    }

    0
}
