//! `dotwork shotgun "<prompt>" [options]`
//!
//! Triggers a live parallel Shotgun UI synthesis wave against a running `dotwork-server`
//! (`POST /api/dotwork/sessions/{id}/shotgun`):
//!   Zoom-0 Live AST Map (<20ms) → 1 Architect Blueprint → Parallel Fast-Model Workers →
//!   In-Process Strict `.pc` Lowering → Live `MutationOp::UpsertComponentSource` Streaming.

#![forbid(unsafe_code)]

use std::io::{Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::path::PathBuf;
use std::time::Duration;

use serde_json::{json, Value};

use crate::exit;

const SHOTGUN_USAGE: &str = "\
dotwork shotgun — parallel multi-component UI synthesis into a live Studio session

Usage:
  dotwork shotgun <prompt> [options]

Options:
  --url <http://host:port>   dotwork-server URL (default: auto-discovered daemon, $DOTWORK_SERVER_URL, or http://127.0.0.1:8651)
  --session <id>             Existing live session ID (auto-opens current project if omitted)
  --dir <path>               Project directory to open if --session is omitted (default: .)
  --target <html|swiftui|compose>
                             Target platform (defaults to session's active entry target)
  --file <app.pc>            Target `.pc` file (defaults to session's active entry)
  --tokens-file <tokens.pc>  Shared tokens file (defaults to tokens.pc / theme.pc)
  --max-workers <N>          Max parallel slice workers (default: 8, max: 16)
  --plan-only                Return only the Architect blueprint without spawning workers
  --json                     Print raw JSON outcome
";

fn parse_http_url(url: &str) -> Result<(String, u16, String), String> {
    let rest = url
        .trim()
        .strip_prefix("http://")
        .ok_or_else(|| format!("Only http:// URLs are supported for local dotwork-server (got {url})"))?;
    let (host_port, base_path) = match rest.find('/') {
        Some(idx) => (&rest[..idx], rest[idx..].trim_end_matches('/').to_string()),
        None => (rest, String::new()),
    };
    let (host, port) = match host_port.rsplit_once(':') {
        Some((h, p)) => (
            h.to_string(),
            p.parse::<u16>()
                .map_err(|_| format!("Invalid port in URL: {url}"))?,
        ),
        None => (host_port.to_string(), 80),
    };
    Ok((host, port, base_path))
}

fn http_post_json(
    base_url: &str,
    path: &str,
    bearer_token: Option<&str>,
    body: &Value,
) -> Result<(u16, Value), String> {
    let (host, port, base_path) = parse_http_url(base_url)?;
    let addr = format!("{host}:{port}")
        .to_socket_addrs()
        .map_err(|e| format!("Could not resolve {host}:{port}: {e}"))?
        .next()
        .ok_or_else(|| format!("No socket address for {host}:{port}"))?;

    let mut stream = TcpStream::connect_timeout(&addr, Duration::from_secs(5))
        .map_err(|e| format!("Could not connect to dotwork-server at {base_url}: {e}"))?;
    let _ = stream.set_read_timeout(Some(Duration::from_secs(180)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(30)));

    let payload = serde_json::to_string(body).map_err(|e| e.to_string())?;
    let full_path = format!("{base_path}{path}");
    let auth_header = bearer_token
        .map(str::trim)
        .filter(|t| !t.is_empty())
        .map(|t| format!("Authorization: Bearer {t}\r\n"))
        .unwrap_or_default();
    let req = format!(
        "POST {full_path} HTTP/1.1\r\nHost: {host}:{port}\r\nContent-Type: application/json\r\n{auth_header}Content-Length: {}\r\nConnection: close\r\n\r\n{}",
        payload.len(),
        payload
    );
    stream
        .write_all(req.as_bytes())
        .map_err(|e| format!("HTTP write failed: {e}"))?;

    let mut resp_bytes = Vec::new();
    stream
        .read_to_end(&mut resp_bytes)
        .map_err(|e| format!("HTTP read failed: {e}"))?;
    let sep = resp_bytes
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .ok_or_else(|| "Malformed HTTP response from dotwork-server".to_string())?;
    let head = String::from_utf8_lossy(&resp_bytes[..sep]);
    let raw_body_bytes = &resp_bytes[sep + 4..];
    let status = head
        .lines()
        .next()
        .and_then(|l| l.split_whitespace().nth(1))
        .and_then(|s| s.parse::<u16>().ok())
        .unwrap_or(500);
    let body_bytes = if head.to_ascii_lowercase().contains("transfer-encoding: chunked") {
        decode_chunked_body_bytes(raw_body_bytes)
    } else {
        raw_body_bytes.to_vec()
    };
    let body_text = String::from_utf8_lossy(&body_bytes);
    let parsed: Value = serde_json::from_str(body_text.trim())
        .unwrap_or_else(|_| json!({ "raw": body_text.trim() }));
    Ok((status, parsed))
}

fn decode_chunked_body_bytes(mut rest: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    loop {
        let Some(crlf) = rest.windows(2).position(|w| w == b"\r\n") else {
            break;
        };
        let size_line = String::from_utf8_lossy(&rest[..crlf]);
        let after_size = &rest[crlf + 2..];
        let hex = size_line.split(';').next().unwrap_or("").trim();
        let Ok(n) = usize::from_str_radix(hex, 16) else {
            break;
        };
        if n == 0 || after_size.len() < n {
            break;
        }
        out.extend_from_slice(&after_size[..n]);
        let tail = &after_size[n..];
        rest = tail.strip_prefix(b"\r\n").unwrap_or(tail);
    }
    out
}

pub fn run_shotgun_cli(args: &[String]) -> u8 {
    let mut prompt_parts: Vec<String> = Vec::new();
    let mut explicit_url = std::env::var("DOTWORK_SERVER_URL")
        .ok()
        .filter(|s| !s.trim().is_empty());
    let mut bearer_token = std::env::var("DOTWORK_SERVER_TOKEN")
        .ok()
        .filter(|s| !s.trim().is_empty());
    let mut session_id = std::env::var("DOTWORK_SESSION_ID")
        .ok()
        .filter(|s| !s.trim().is_empty());
    let mut dir: Option<PathBuf> = None;
    let mut target: Option<String> = None;
    let mut file: Option<String> = None;
    let mut tokens_file: Option<String> = None;
    let mut max_workers: Option<usize> = None;
    let mut plan_only = false;
    let mut json_out = false;

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "-h" | "--help" => {
                println!("{SHOTGUN_USAGE}");
                return exit::DONE;
            }
            "--url" => {
                i += 1;
                if i < args.len() {
                    explicit_url = Some(args[i].clone());
                }
            }
            "--session" => {
                i += 1;
                if i < args.len() {
                    session_id = Some(args[i].clone());
                }
            }
            "--dir" => {
                i += 1;
                if i < args.len() {
                    dir = Some(PathBuf::from(&args[i]));
                }
            }
            "--target" => {
                i += 1;
                if i < args.len() {
                    target = Some(args[i].clone());
                }
            }
            "--file" => {
                i += 1;
                if i < args.len() {
                    file = Some(args[i].clone());
                }
            }
            "--tokens-file" => {
                i += 1;
                if i < args.len() {
                    tokens_file = Some(args[i].clone());
                }
            }
            "--max-workers" => {
                i += 1;
                if i < args.len() {
                    max_workers = args[i].parse::<usize>().ok();
                }
            }
            "--plan-only" => plan_only = true,
            "--json" => json_out = true,
            other => prompt_parts.push(other.to_string()),
        }
        i += 1;
    }

    let prompt = prompt_parts.join(" ").trim().to_string();
    if prompt.is_empty() {
        eprintln!("dotwork shotgun requires a prompt.\n\n{SHOTGUN_USAGE}");
        return exit::USAGE;
    }

    let project_dir = dir
        .clone()
        .unwrap_or_else(|| std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")));
    let discovered = if explicit_url.is_none() {
        crate::mcp_cmd::discover_live_daemon_for_cwd(&project_dir)
    } else {
        None
    };
    let url = explicit_url
        .or_else(|| discovered.as_ref().map(|d| d.endpoint.clone()))
        .unwrap_or_else(|| "http://127.0.0.1:8651".to_string());
    if bearer_token.is_none() {
        bearer_token = discovered.as_ref().and_then(|d| d.bearer_token.clone());
    }
    if session_id.is_none() {
        session_id = discovered.as_ref().and_then(|d| d.session_id.clone());
    }

    // Auto-open a session for the target directory if --session was not provided.
    let sid = match session_id {
        Some(id) => id,
        None => {
            let abs = std::fs::canonicalize(&project_dir).unwrap_or(project_dir);
            let open_body = json!({ "sourcePath": abs.to_string_lossy() });
            match http_post_json(&url, "/api/dotwork/sessions", bearer_token.as_deref(), &open_body) {
                Ok((st, val)) if (200..300).contains(&st) => match val
                    .get("sessionId")
                    .and_then(Value::as_str)
                {
                    Some(id) => id.to_string(),
                    None => {
                        eprintln!("dotwork-server did not return a sessionId: {val}");
                        return exit::COMMAND_ERROR;
                    }
                },
                Ok((st, val)) => {
                    eprintln!("Failed to open session on {url} (HTTP {st}): {val}");
                    return exit::COMMAND_ERROR;
                }
                Err(e) => {
                    eprintln!("{e}");
                    return exit::COMMAND_ERROR;
                }
            }
        }
    };

    let mut req_body = json!({
        "prompt": prompt,
        "planOnly": plan_only,
    });
    if let Some(t) = target {
        req_body["target"] = json!(t);
    }
    if let Some(f) = file {
        req_body["file"] = json!(f);
    }
    if let Some(tf) = tokens_file {
        req_body["tokensFile"] = json!(tf);
    }
    if let Some(mw) = max_workers {
        req_body["maxWorkers"] = json!(mw);
    }

    match http_post_json(
        &url,
        &format!("/api/dotwork/sessions/{sid}/shotgun"),
        bearer_token.as_deref(),
        &req_body,
    ) {
        Ok((st, val)) if (200..300).contains(&st) => {
            if json_out {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&val).unwrap_or_else(|_| val.to_string())
                );
            } else if let Some(s) = val.get("shotgun") {
                let target_kw = s.get("target").and_then(Value::as_str).unwrap_or("html");
                let file_str = s.get("file").and_then(Value::as_str).unwrap_or("app.pc");
                let map_ms = s.get("mapMs").and_then(Value::as_u64).unwrap_or(0);
                let plan_ms = s.get("planMs").and_then(Value::as_u64).unwrap_or(0);
                let fanout_ms = s.get("fanoutMs").and_then(Value::as_u64).unwrap_or(0);
                let elapsed_ms = s.get("elapsedMs").and_then(Value::as_u64).unwrap_or(0);
                let rev = s.get("rev").and_then(Value::as_u64).unwrap_or(0);
                let arch_model = s.get("architectModel").and_then(Value::as_str).unwrap_or("?");
                let work_model = s.get("workerModel").and_then(Value::as_str).unwrap_or("?");
                let dialect = s.get("dialect").and_then(Value::as_str).unwrap_or("pc");
                let pipelined = s.get("pipelined").and_then(Value::as_bool).unwrap_or(false);
                println!(
                    "Shotgun [{target_kw}/{dialect}] -> pc/{file_str} (rev {rev}) in {elapsed_ms}ms (map {map_ms}ms | plan {plan_ms}ms | fanout {fanout_ms}ms | pipelined={pipelined} | {arch_model} -> {work_model})"
                );
                if let Some(summary) = s
                    .get("blueprint")
                    .and_then(|b| b.get("summary"))
                    .and_then(Value::as_str)
                {
                    if !summary.is_empty() {
                        println!("  Plan: {summary}");
                    }
                }
                if let Some(slices) = s.get("slices").and_then(Value::as_array) {
                    for sl in slices {
                        let name = sl.get("name").and_then(Value::as_str).unwrap_or("?");
                        let status = sl.get("status").and_then(Value::as_str).unwrap_or("?");
                        let ms = sl.get("elapsedMs").and_then(Value::as_u64).unwrap_or(0);
                        println!("  - {name}: {status} ({ms}ms)");
                    }
                }
            }
            exit::DONE
        }
        Ok((st, val)) => {
            eprintln!("Shotgun failed (HTTP {st}): {val}");
            exit::COMMAND_ERROR
        }
        Err(e) => {
            eprintln!("{e}");
            exit::COMMAND_ERROR
        }
    }
}

#[cfg(test)]
mod tests {
    use super::decode_chunked_body_bytes;

    #[test]
    fn decode_chunked_body_handles_multibyte_utf8_split_across_chunks() {
        // "✨" is 3 UTF-8 bytes: [0xE2, 0x9C, 0xA8]. Split across two HTTP chunks.
        let mut raw = Vec::new();
        raw.extend_from_slice(b"2\r\n");
        raw.extend_from_slice(&[0xE2, 0x9C]);
        raw.extend_from_slice(b"\r\n1\r\n");
        raw.extend_from_slice(&[0xA8]);
        raw.extend_from_slice(b"\r\n0\r\n\r\n");
        let decoded = decode_chunked_body_bytes(&raw);
        assert_eq!(std::str::from_utf8(&decoded).unwrap(), "✨");
    }
}
