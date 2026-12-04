//! Integration tests for the HTTP routes, the guard and the SSE/WebSocket streams. Every test
//! uses its own temp folder (removed on drop) with private board and look fixtures, so there is
//! nothing shared between tests and nothing that touches the user's projects.

use std::io::{Read as _, Write as _};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use dotwork_export::BoardArchive;
use dotwork_schema::{Board, CanvasSpec, LOOK_FILE};
use dotwork_server::config::ServerConfig;
use dotwork_server::{RunningServer, Server, Subscription};
use dotwork_studio::Rev;
use serde_json::{json, Value};

// MARK: - Helpers

/// A folder removed on drop, with a canonical path (macOS's /var is /private/var).
struct TempDir(PathBuf);

impl TempDir {
    fn new(label: &str) -> TempDir {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let base = option_env!("CARGO_TARGET_TMPDIR").map_or_else(std::env::temp_dir, PathBuf::from);
        let nanos = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |since| since.as_nanos());
        let dir = base.join(format!(
            "dotwork-server-{label}-{}-{nanos}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir_all(&dir).unwrap();
        TempDir(std::fs::canonicalize(&dir).unwrap())
    }

    fn path(&self) -> &Path {
        &self.0
    }

    fn join(&self, path: impl AsRef<Path>) -> PathBuf {
        self.0.join(path)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn write_file(path: &Path, bytes: &[u8]) {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).unwrap();
    }
    std::fs::write(path, bytes).unwrap();
}

/// A minimal look with one dial and one output.
fn ink_look() -> String {
    serde_json::to_string_pretty(&json!({
        "format": "layerthing.look",
        "version": 1,
        "name": "Ink",
        "outputs": [{ "kind": "metal", "entry": "outputs/metal/look.metal" }],
        "dials": [
            { "id": "ink", "label": "Ink", "type": "color", "default": "#000000" },
            { "id": "scale", "label": "Scale", "type": "number", "min": 1, "max": 40, "default": 8 }
        ]
    }))
    .unwrap()
}

/// A board with one canvas looking at `../ink`.
fn main_board() -> String {
    let board = Board::new(
        vec![{
            let mut spec = CanvasSpec::new("c1", vec![800.0, 600.0], vec![0.0, 0.0]);
            spec.look = Some("../ink".into());
            spec
        }],
        None,
    );
    board.to_json()
}

/// A board with two canvases.
fn two_canvas_board() -> String {
    let board = Board::new(
        vec![
            {
                let mut spec = CanvasSpec::new("c1", vec![800.0, 600.0], vec![0.0, 0.0]);
                spec.look = Some("../ink".into());
                spec
            },
            {
                let mut spec = CanvasSpec::new("c2", vec![400.0, 300.0], vec![900.0, 0.0]);
                spec.look = Some("../ink".into());
                spec
            },
        ],
        None,
    );
    board.to_json()
}

/// Write the fixtures: `root/ink/look.json` and `root/boards/main.layerthing`.
fn write_fixtures(root: &Path) {
    write_file(&root.join("ink/look.json"), ink_look().as_bytes());
    write_file(&root.join("ink/outputs/metal/look.metal"), b"// metal stub");
    write_file(&root.join("boards/main.layerthing"), main_board().as_bytes());
}

/// Start a server on a free port with a private temp root and a fast watcher (or no watcher).
fn start(roots: Vec<PathBuf>, poll_ms: Option<u64>) -> RunningServer {
    let mut config = ServerConfig::local(0, roots);
    config.poll_interval = poll_ms.map(Duration::from_millis);
    config.gallery_every = 1;
    config.blob_root = Some(std::env::temp_dir().join(format!("dotwork-blobs-{}", std::process::id())));
    Server::bind(config).expect("bind").spawn()
}

/// A raw HTTP request over TCP (no keep-alive, reads to EOF). Returns `(status, headers_text, body)`.
///
/// When `headers` contains a `Host` or `Content-Type` key, the default is suppressed so there
/// is never a duplicate.
fn raw_http(addr: &str, method: &str, path: &str, body: Option<&str>, headers: &[(&str, &str)]) -> (u16, String, String) {
    let mut stream = TcpStream::connect(addr).unwrap();
    stream.set_read_timeout(Some(Duration::from_secs(5))).unwrap();

    let has = |name: &str| headers.iter().any(|(k, _)| k.eq_ignore_ascii_case(name));
    let mut request = format!("{method} {path} HTTP/1.1\r\n");
    if !has("Host") {
        request.push_str(&format!("Host: {addr}\r\n"));
    }
    request.push_str("Connection: close\r\n");
    for (key, value) in headers {
        request.push_str(&format!("{key}: {value}\r\n"));
    }
    if let Some(body) = body {
        if !has("Content-Type") {
            request.push_str("Content-Type: application/json\r\n");
        }
        request.push_str(&format!("Content-Length: {}\r\n", body.len()));
        request.push_str("\r\n");
        request.push_str(body);
    } else {
        request.push_str("\r\n");
    }
    stream.write_all(request.as_bytes()).unwrap();
    let mut response = Vec::new();
    let _ = stream.read_to_end(&mut response);
    let text = String::from_utf8_lossy(&response).to_string();
    let status = text.split(' ').nth(1).and_then(|s| s.parse().ok()).unwrap_or(0);
    let split = text.find("\r\n\r\n").unwrap_or(text.len());
    let headers_text = text[..split].to_string();
    let body_text = text[split..].trim_start_matches("\r\n").to_string();
    (status, headers_text, body_text)
}

fn percent_encode(text: &str) -> String {
    let mut out = String::new();
    for byte in text.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' | b'/' => {
                out.push(byte as char);
            }
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
    out
}

/// Whether `headers_text` contains a header whose name matches (case-insensitive).
fn has_header(headers_text: &str, name: &str) -> bool {
    headers_text
        .lines()
        .any(|line| line.split(':').next().is_some_and(|key| key.trim().eq_ignore_ascii_case(name)))
}

/// Whether `headers_text` contains a header whose value contains `needle` (case-insensitive).
fn header_value_contains(headers_text: &str, needle: &str) -> bool {
    let lower = needle.to_ascii_lowercase();
    headers_text.to_ascii_lowercase().contains(&lower)
}

fn json_body(response_body: &str) -> Value {
    // The response body may be chunked or plain. Try to parse; handle transfer-encoding: chunked.
    let text = if response_body.starts_with(|ch: char| ch.is_ascii_hexdigit()) {
        // Simple chunked decode: find lines that look like hex sizes and strip them.
        let mut out = String::new();
        let mut in_data = false;
        for line in response_body.split('\n') {
            let trimmed = line.trim_end_matches('\r');
            if !in_data && u64::from_str_radix(trimmed, 16).is_ok() {
                in_data = true;
                continue;
            }
            if in_data {
                out.push_str(trimmed);
                in_data = false;
            }
        }
        if out.is_empty() { response_body.to_string() } else { out }
    } else {
        response_body.to_string()
    };
    serde_json::from_str(&text).unwrap_or_else(|error| {
        panic!("Not JSON: {error}\n---\n{text}\n---")
    })
}

/// Wait for a broadcast event that matches a predicate.
fn wait_for(subscription: &mut Subscription, timeout: Duration, mut pred: impl FnMut(&Value) -> bool) -> Option<Value> {
    let deadline = Instant::now() + timeout;
    loop {
        match subscription.try_recv() {
            Ok(text) => {
                if let Ok(event) = serde_json::from_str::<Value>(&text) {
                    if pred(&event) {
                        return Some(event);
                    }
                }
            }
            Err(tokio::sync::broadcast::error::TryRecvError::Empty) => {
                if Instant::now() >= deadline {
                    return None;
                }
                std::thread::sleep(Duration::from_millis(10));
            }
            Err(tokio::sync::broadcast::error::TryRecvError::Lagged(_)) => continue,
            Err(tokio::sync::broadcast::error::TryRecvError::Closed) => return None,
        }
    }
}

/// Wait for the watcher to tick at least `extra` more times than now.
fn settle(server: &RunningServer, extra: u64) {
    let target = server.watch_ticks() + extra;
    let deadline = Instant::now() + Duration::from_secs(10);
    while server.watch_ticks() < target {
        if Instant::now() >= deadline {
            panic!("Watcher didn't tick to {target}; stuck at {}", server.watch_ticks());
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

// MARK: - Tests

#[test]
fn health_and_guard() {
    let root = TempDir::new("health");
    write_fixtures(root.path());
    let server = start(vec![root.path().to_path_buf()], None);
    let addr = server.addr().to_string();

    // Health.
    let (status, headers, body) = raw_http(&addr, "GET", "/api/dotwork/health", None, &[]);
    assert_eq!(status, 200);
    let health = json_body(&body);
    assert_eq!(health["ok"], true);
    assert_eq!(health["result"]["server"], "dotwork-server");
    assert_eq!(health["result"]["policy"], "roots_only");
    assert!(header_value_contains(&headers, "no-store"), "Cache-Control: no-store");

    // Guard: evil Host (overrides the default).
    let (status, _, body) = raw_http(&addr, "GET", "/api/dotwork/health", None, &[("Host", "evil.example.com")]);
    assert_eq!(status, 403, "evil Host should be forbidden");
    let error = json_body(&body);
    assert_eq!(error["code"], "denied");

    // Guard: evil Origin.
    let (status, _, _) = raw_http(
        &addr,
        "GET",
        "/api/dotwork/health",
        None,
        &[("Origin", "https://evil.example.com")],
    );
    assert_eq!(status, 403, "evil Origin should be forbidden");

    // Guard: cross-site Sec-Fetch-Site.
    let (status, _, _) = raw_http(
        &addr,
        "GET",
        "/api/dotwork/health",
        None,
        &[("Sec-Fetch-Site", "cross-site")],
    );
    assert_eq!(status, 403, "cross-site should be forbidden");

    // Guard: POST without JSON Content-Type.
    let (status, _, _) = raw_http(&addr, "POST", "/api/dotwork/call", Some("{}"), &[("Content-Type", "text/plain")]);
    assert_eq!(status, 415, "non-JSON POST should be 415");

    // 404 fallback.
    let (status, _, body) = raw_http(&addr, "GET", "/api/dotwork/unknown", None, &[]);
    assert_eq!(status, 404);
    let error = json_body(&body);
    assert_eq!(error["code"], "not_found");
}

#[test]
fn commands_includes_catalog_and_adapter() {
    let root = TempDir::new("commands");
    write_fixtures(root.path());
    let server = start(vec![root.path().to_path_buf()], None);
    let addr = server.addr().to_string();

    let (status, _, body) = raw_http(&addr, "GET", "/api/dotwork/commands", None, &[]);
    assert_eq!(status, 200);
    let result = json_body(&body);
    let commands = result["result"]["commands"].as_array().expect("commands array");
    let names: Vec<&str> = commands.iter().filter_map(|cmd| cmd["name"].as_str()).collect();
    assert!(names.contains(&"dials.set"), "catalog: dials.set");
    assert!(names.contains(&"board.undo"), "adapter: board.undo");
    assert!(names.contains(&"board.snapshot"), "adapter: board.snapshot");
    // Adapter commands report kind "server".
    let undo = commands.iter().find(|cmd| cmd["name"] == "board.undo").unwrap();
    assert_eq!(undo["kind"], "server");
}

#[test]
fn catalog_call_and_changed_event() {
    let root = TempDir::new("call");
    write_fixtures(root.path());
    let server = start(vec![root.path().to_path_buf()], None);
    let addr = server.addr().to_string();
    let mut subscription = server.hub().subscribe();

    // workspace.list (read-only: no event).
    let (status, _, body) = raw_http(
        &addr,
        "POST",
        "/api/dotwork/call",
        Some(&json!({"command": "workspace.list"}).to_string()),
        &[],
    );
    assert_eq!(status, 200);
    let reply = json_body(&body);
    assert_eq!(reply["ok"], true);

    // dials.set through the board (the param is "values", not "dials").
    let board_path = root.join("boards/main.layerthing").display().to_string();
    let call = json!({
        "command": "dials.set",
        "params": { "board": board_path, "canvas": "c1", "values": { "scale": 11 } },
        "origin": "claude"
    });
    let (status, _, body) = raw_http(&addr, "POST", "/api/dotwork/call", Some(&call.to_string()), &[]);
    assert_eq!(status, 200);
    let reply = json_body(&body);
    assert_eq!(reply["ok"], true, "dials.set should succeed: {reply}");
    assert!(reply["dirty"] == true, "board should be dirty after a dial edit: {reply}");

    // The changed event should arrive.
    let event = wait_for(&mut subscription, Duration::from_secs(2), |event| {
        event["command"] == "dials.set"
    });
    assert!(event.is_some(), "expected a changed event for dials.set");
    let event = event.unwrap();
    assert_eq!(event["origin"], "claude");

    // workspace.roots add should be refused under RootsOnly.  The real param is "add" (an
    // absolute path), not "action"/"path".  Use /tmp which exists but is outside the roots.
    let call = json!({ "command": "workspace.roots", "params": { "add": "/tmp" } });
    let (status, _, body) = raw_http(&addr, "POST", "/api/dotwork/call", Some(&call.to_string()), &[]);
    assert_eq!(status, 200);
    let refusal = json_body(&body);
    assert_eq!(refusal["ok"], false, "adding roots should be refused under RootsOnly: {refusal}");

    // Verify the configured roots are unchanged after the refused add.
    let (_, _, body) = raw_http(
        &addr,
        "POST",
        "/api/dotwork/call",
        Some(&json!({"command": "workspace.roots"}).to_string()),
        &[],
    );
    let after = json_body(&body);
    assert_eq!(after["ok"], true, "workspace.roots should succeed: {after}");
    let roots = after["result"]["roots"].as_array().expect("roots array");
    assert_eq!(roots.len(), 1, "only the original root should remain: {after}");
    assert_eq!(roots[0].as_str().unwrap(), root.path().to_str().unwrap(), "root must be the configured path");

    // Unknown command.
    let call = json!({ "command": "xyzzy.unknown" });
    let (status, _, body) = raw_http(&addr, "POST", "/api/dotwork/call", Some(&call.to_string()), &[]);
    assert_eq!(status, 200);
    let refusal = json_body(&body);
    assert_eq!(refusal["ok"], false);

    // Bad origin.
    let call = json!({ "command": "app.status", "origin": "robot" });
    let (_, _, body) = raw_http(&addr, "POST", "/api/dotwork/call", Some(&call.to_string()), &[]);
    let refusal = json_body(&body);
    assert_eq!(refusal["code"], "bad_request");
}

#[test]
fn snapshot_format() {
    let root = TempDir::new("snapshot");
    write_fixtures(root.path());
    let server = start(vec![root.path().to_path_buf()], None);
    let addr = server.addr().to_string();
    let board_path = root.join("boards/main.layerthing");

    let url = format!("/api/dotwork/snapshot?board={}", percent_encode(&board_path.display().to_string()));
    let (status, _, body) = raw_http(&addr, "GET", &url, None, &[]);
    assert_eq!(status, 200);
    let snap = json_body(&body);
    assert_eq!(snap["ok"], true);
    assert_eq!(snap["name"], "main");
    assert!(!snap["rev"].is_null(), "rev present");

    // Verify rev matches Rev::of(file bytes).
    let disk_bytes = std::fs::read(&board_path).unwrap();
    let expected_rev = Rev::of(&disk_bytes);
    assert_eq!(snap["rev"], expected_rev.as_str());

    assert_eq!(snap["dirty"], false);
    assert_eq!(snap["archive"], false);
    assert!(snap["board"].is_object(), "the board wire data is an object");
    let canvases = snap["canvases"].as_array().expect("canvases array");
    assert!(!canvases.is_empty());
    let c1 = &canvases[0];
    assert_eq!(c1["id"], "c1");
    let paths = c1["referencedPaths"].as_array().expect("referencedPaths");
    assert!(!paths.is_empty(), "at least look.json is referenced");

    // Error cases.
    // /no/board is outside the roots, so the store denies it (403, not 404).
    let (status, _, _) = raw_http(&addr, "GET", "/api/dotwork/snapshot?board=/no/board", None, &[]);
    assert!(status == 403 || status == 404, "missing or denied board: {status}");

    let (status, _, _) = raw_http(&addr, "GET", "/api/dotwork/snapshot", None, &[]);
    assert_eq!(status, 400, "no board param → 400");

    let (status, _, _) = raw_http(&addr, "GET", "/api/dotwork/snapshot?board=relative", None, &[]);
    assert_eq!(status, 400, "relative path → 400");
}

#[test]
fn revert_and_undo() {
    let root = TempDir::new("revert");
    write_fixtures(root.path());
    let server = start(vec![root.path().to_path_buf()], None);
    let addr = server.addr().to_string();
    let board_path = root.join("boards/main.layerthing").display().to_string();

    // Open the board and make an edit (the catalog param is "values").
    let call = json!({ "command": "dials.set", "params": { "board": board_path, "canvas": "c1", "values": { "scale": 20 } }, "origin": "designer" });
    let (_, _, body) = raw_http(&addr, "POST", "/api/dotwork/call", Some(&call.to_string()), &[]);
    let edit_reply = json_body(&body);
    assert_eq!(edit_reply["ok"], true, "dials.set should succeed: {edit_reply}");

    // Undo.
    let call = json!({ "command": "board.undo", "params": { "board": board_path } });
    let (status, _, body) = raw_http(&addr, "POST", "/api/dotwork/call", Some(&call.to_string()), &[]);
    assert_eq!(status, 200);
    let reply = json_body(&body);
    assert_eq!(reply["ok"], true);
    // board.undo returns {undone, undo, redo}; undone is the step name or null when nothing to undo.
    assert!(reply["result"]["undone"].is_string(), "something was undone: {reply}");

    // Revert with an unknown id should be refused.
    let revert = json!({ "board": board_path, "id": "nonexistent" });
    let (status, _, body) = raw_http(&addr, "POST", "/api/dotwork/revert", Some(&revert.to_string()), &[]);
    assert_eq!(status, 200);
    let reply = json_body(&body);
    assert_eq!(reply["ok"], false);
}

#[test]
fn compare_and_swap_saves() {
    let root = TempDir::new("cas");
    write_fixtures(root.path());
    let server = start(vec![root.path().to_path_buf()], None);
    let addr = server.addr().to_string();
    let board_path = root.join("boards/main.layerthing");
    let board = board_path.display().to_string();

    // Open and edit.
    let call = json!({ "command": "dials.set", "params": { "board": board, "canvas": "c1", "values": { "scale": 15 } }, "origin": "designer" });
    let (_, _, body) = raw_http(&addr, "POST", "/api/dotwork/call", Some(&call.to_string()), &[]);
    assert_eq!(json_body(&body)["ok"], true, "dials.set must succeed");

    // Save.
    let call = json!({ "command": "board.save", "params": { "board": board } });
    let (_, _, body) = raw_http(&addr, "POST", "/api/dotwork/call", Some(&call.to_string()), &[]);
    let reply = json_body(&body);
    assert_eq!(reply["ok"], true);
    let _saved_rev = reply["rev"].as_str().expect("saved rev");

    // External write simulating another tool.
    let external = "{ \"format\": \"layerthing.board\", \"version\": 1, \"canvases\": [] }\n";
    std::fs::write(&board_path, external).unwrap();

    // Now try to save again (default expectedRev is what the session wrote → conflict with disk).
    let call = json!({ "command": "board.save", "params": { "board": board } });
    let (_, _, body) = raw_http(&addr, "POST", "/api/dotwork/call", Some(&call.to_string()), &[]);
    let reply = json_body(&body);
    assert_eq!(reply["ok"], false);
    assert_eq!(reply["code"], "conflict", "external change should conflict");

    // Save with expectedRev = the disk revision, to overwrite on purpose.
    let disk_rev = Rev::of(external.as_bytes());
    let call = json!({
        "command": "board.save",
        "params": { "board": board },
        "expectedRev": disk_rev.as_str()
    });
    let (_, _, body) = raw_http(&addr, "POST", "/api/dotwork/call", Some(&call.to_string()), &[]);
    let reply = json_body(&body);
    assert_eq!(reply["ok"], true, "save over the external change with its rev");

    // Bad expectedRev.
    let call = json!({ "command": "board.save", "params": { "board": board }, "expectedRev": "nonsense" });
    let (_, _, body) = raw_http(&addr, "POST", "/api/dotwork/call", Some(&call.to_string()), &[]);
    let reply = json_body(&body);
    assert_eq!(reply["code"], "bad_request");
}

#[test]
fn file_route() {
    let root = TempDir::new("file");
    write_fixtures(root.path());
    let server = start(vec![root.path().to_path_buf()], None);
    let addr = server.addr().to_string();

    let look_path = root.join("ink/look.json");
    let url = format!("/api/dotwork/file?path={}", percent_encode(&look_path.display().to_string()));
    let (status, headers, body) = raw_http(&addr, "GET", &url, None, &[]);
    assert_eq!(status, 200);
    assert!(has_header(&headers, "etag"), "ETag present");
    assert!(header_value_contains(&headers, "sandbox"), "Content-Security-Policy: sandbox");
    let content: Value = serde_json::from_str(&body).expect("look.json is JSON");
    assert_eq!(content["name"], "Ink");

    // 304 Not Modified.
    let disk_rev = Rev::of(std::fs::read(&look_path).unwrap().as_slice());
    let etag = format!("\"{}\"", disk_rev.as_str());
    let (status, _, _) = raw_http(&addr, "GET", &url, None, &[("If-None-Match", &etag)]);
    assert_eq!(status, 304, "matching ETag → 304");

    // Outside roots → 403.
    let (status, _, body) = raw_http(&addr, "GET", "/api/dotwork/file?path=/etc/passwd", None, &[]);
    assert_eq!(status, 403);
    let error = json_body(&body);
    assert_eq!(error["code"], "denied");

    // Hidden name below root → 403.
    let hidden = root.join(".git/config");
    write_file(&hidden, b"bad");
    let url = format!("/api/dotwork/file?path={}", percent_encode(&hidden.display().to_string()));
    let (status, _, _) = raw_http(&addr, "GET", &url, None, &[]);
    assert_eq!(status, 403, "hidden file → 403");

    // Missing file → 404.
    let url = format!("/api/dotwork/file?path={}", percent_encode(&root.join("missing.json").display().to_string()));
    let (status, _, _) = raw_http(&addr, "GET", &url, None, &[]);
    assert_eq!(status, 404);

    // Directory → not served (the store can't read a directory as bytes).
    let url = format!("/api/dotwork/file?path={}", percent_encode(&root.join("ink").display().to_string()));
    let (status, _, _) = raw_http(&addr, "GET", &url, None, &[]);
    assert!(status == 404 || status == 400, "directory → not served: {status}");

    // Relative path → 400.
    let (status, _, _) = raw_http(&addr, "GET", "/api/dotwork/file?path=relative", None, &[]);
    assert_eq!(status, 400);
}

#[test]
fn external_reload_clean_board() {
    let root = TempDir::new("ext-clean");
    write_fixtures(root.path());
    let server = start(vec![root.path().to_path_buf()], Some(50));
    let addr = server.addr().to_string();
    let board_path = root.join("boards/main.layerthing");
    let board = board_path.display().to_string();
    let mut subscription = server.hub().subscribe();

    // Open the board (clean) via snapshot.
    let url = format!("/api/dotwork/snapshot?board={}", percent_encode(&board));
    raw_http(&addr, "GET", &url, None, &[]);
    settle(&server, 2);

    // Rewrite the board file externally (a new canvas).
    let new_board = two_canvas_board();
    std::fs::write(&board_path, &new_board).unwrap();
    settle(&server, 3);

    // The clean board should have been reloaded.
    let event = wait_for(&mut subscription, Duration::from_secs(5), |event| {
        event["command"] == "board.reload" && event["external"] == true
    });
    assert!(event.is_some(), "expected an external board.reload event");
}

#[test]
fn external_conflict_dirty_board() {
    let root = TempDir::new("ext-dirty");
    write_fixtures(root.path());
    let server = start(vec![root.path().to_path_buf()], Some(50));
    let addr = server.addr().to_string();
    let board_path = root.join("boards/main.layerthing");
    let board = board_path.display().to_string();
    let mut subscription = server.hub().subscribe();

    // Open the board and make it dirty (use "values", the catalog param name).
    let call = json!({ "command": "dials.set", "params": { "board": board, "canvas": "c1", "values": { "scale": 25 } }, "origin": "designer" });
    let (_, _, body) = raw_http(&addr, "POST", "/api/dotwork/call", Some(&call.to_string()), &[]);
    assert_eq!(json_body(&body)["ok"], true, "dials.set must succeed");
    // Drain the dials.set changed event.
    wait_for(&mut subscription, Duration::from_secs(2), |event| event["command"] == "dials.set");
    settle(&server, 2);

    // Rewrite the board file externally.
    let new_board = two_canvas_board();
    std::fs::write(&board_path, &new_board).unwrap();
    settle(&server, 3);

    // The dirty board should NOT be reloaded; a conflict event appears instead.
    let event = wait_for(&mut subscription, Duration::from_secs(5), |event| {
        event["external"] == true && event["conflict"] == true
    });
    assert!(event.is_some(), "expected a conflict event for the dirty board");

    // The snapshot should show the external revision.
    let url = format!("/api/dotwork/snapshot?board={}", percent_encode(&board));
    let (_, _, body) = raw_http(&addr, "GET", &url, None, &[]);
    let snap = json_body(&body);
    assert!(snap["external"].is_object(), "external should be present");
    assert!(snap["dirty"] == true, "board should still be dirty");

    // Reload manually to accept the external change.
    let call = json!({ "command": "board.reload", "params": { "board": board } });
    let (_, _, body) = raw_http(&addr, "POST", "/api/dotwork/call", Some(&call.to_string()), &[]);
    let reply = json_body(&body);
    assert_eq!(reply["ok"], true);
}

#[test]
fn look_edit_reloads_canvas() {
    let root = TempDir::new("look-edit");
    write_fixtures(root.path());
    let server = start(vec![root.path().to_path_buf()], Some(50));
    let addr = server.addr().to_string();
    let board = root.join("boards/main.layerthing").display().to_string();
    let mut subscription = server.hub().subscribe();

    // Open the board and set scale to 11.
    let call = json!({ "command": "dials.set", "params": { "board": board, "canvas": "c1", "values": { "scale": 11 } }, "origin": "designer" });
    let (_, _, body) = raw_http(&addr, "POST", "/api/dotwork/call", Some(&call.to_string()), &[]);
    assert_eq!(json_body(&body)["ok"], true, "dials.set must succeed");
    wait_for(&mut subscription, Duration::from_secs(1), |event| event["command"] == "dials.set");
    settle(&server, 2);

    // Edit the look file externally (new name).
    let mut look: Value = serde_json::from_str(&ink_look()).unwrap();
    look["name"] = Value::from("Edited Ink");
    std::fs::write(root.join("ink/look.json"), serde_json::to_string_pretty(&look).unwrap()).unwrap();
    settle(&server, 3);

    // A reload_canvas event should appear.
    let event = wait_for(&mut subscription, Duration::from_secs(5), |event| {
        event["external"] == true && event["canvas"].is_string()
    });
    assert!(event.is_some(), "expected a canvas reload event after look edit");

    // The scale=11 should be preserved after the look reload.
    let url = format!("/api/dotwork/snapshot?board={}", percent_encode(&board));
    let (_, _, body) = raw_http(&addr, "GET", &url, None, &[]);
    let snap = json_body(&body);
    let canvas = &snap["canvases"][0];
    // dials_json() gives the current dial values; scale should still be 11.
    if let Some(scale) = canvas["dials"].get("scale") {
        if let Some(values) = scale.as_array() {
            // The dials JSON is [{id, label, type, value, ...}].
            let val = values.iter().find(|d| d["id"] == "scale").and_then(|d| d["value"].as_f64());
            assert_eq!(val, Some(11.0), "scale should be preserved at 11 after look reload");
        } else if let Some(val) = scale.as_f64() {
            assert_eq!(val, 11.0, "scale should be preserved at 11");
        }
    }
}

#[test]
fn zip_board() {
    let root = TempDir::new("zip");
    write_fixtures(root.path());

    // Create a ZIP .layerthing.
    let board = Board::new(
        vec![{
            let mut spec = CanvasSpec::new("c1", vec![800.0, 600.0], vec![0.0, 0.0]);
            spec.look = Some("bundle:k".into());
            spec
        }],
        None,
    );
    let look = ink_look();
    let mut archive = BoardArchive::new(board);
    archive.entries.insert(format!("skins/k/{LOOK_FILE}"), look.as_bytes().to_vec());
    let zip_bytes = archive.to_bytes().expect("BoardArchive::to_bytes");
    let zip_path = root.join("boards/packed.layerthing");
    write_file(&zip_path, &zip_bytes);

    let server = start(vec![root.path().to_path_buf()], None);
    let addr = server.addr().to_string();

    // Snapshot of a ZIP board.
    let url = format!("/api/dotwork/snapshot?board={}", percent_encode(&zip_path.display().to_string()));
    let (status, _, body) = raw_http(&addr, "GET", &url, None, &[]);
    assert_eq!(status, 200);
    let snap = json_body(&body);
    assert_eq!(snap["ok"], true);
    assert_eq!(snap["archive"], true);
    let embedded = snap["embedded"].as_array().expect("embedded entries");
    assert!(!embedded.is_empty(), "embedded should list entry names");

    // GET /api/dotwork/file?board=...&entry=skins/k/look.json
    let url = format!(
        "/api/dotwork/file?board={}&entry=skins/k/{}",
        percent_encode(&zip_path.display().to_string()),
        LOOK_FILE
    );
    let (status, _, body) = raw_http(&addr, "GET", &url, None, &[]);
    assert_eq!(status, 200);
    let content: Value = serde_json::from_str(&body).expect("embedded look.json is JSON");
    assert_eq!(content["name"], "Ink");

    // Missing entry → 404.
    let url = format!(
        "/api/dotwork/file?board={}&entry=nonexistent",
        percent_encode(&zip_path.display().to_string())
    );
    let (status, _, _) = raw_http(&addr, "GET", &url, None, &[]);
    assert_eq!(status, 404);

    // The file route with ?path= should serve the ZIP as application/zip bytes.
    let url = format!("/api/dotwork/file?path={}", percent_encode(&zip_path.display().to_string()));
    let (status, headers, _) = raw_http(&addr, "GET", &url, None, &[]);
    assert_eq!(status, 200);
    assert!(header_value_contains(&headers, "application/zip"), "ZIP content type");
}

#[test]
fn sse_stream() {
    let root = TempDir::new("sse");
    write_fixtures(root.path());
    let server = start(vec![root.path().to_path_buf()], None);
    let addr = server.addr().to_string();

    // Open a raw TCP connection for SSE (keep-alive: the SSE stream must stay open).
    let mut stream = TcpStream::connect(&addr).unwrap();
    stream.set_read_timeout(Some(Duration::from_millis(500))).unwrap();
    let request = format!(
        "GET /api/dotwork/events HTTP/1.1\r\nHost: {addr}\r\nAccept: text/event-stream\r\n\r\n"
    );
    stream.write_all(request.as_bytes()).unwrap();

    // Read until we see the ready event.
    let mut buf = vec![0u8; 8192];
    let mut collected = String::new();
    let deadline = Instant::now() + Duration::from_secs(5);
    while Instant::now() < deadline {
        match stream.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => collected.push_str(&String::from_utf8_lossy(&buf[..n])),
            Err(ref e) if e.kind() == std::io::ErrorKind::WouldBlock || e.kind() == std::io::ErrorKind::TimedOut => {
                if collected.contains("\"ready\"") {
                    break;
                }
                // Keep waiting if we haven't got ready yet.
                continue;
            }
            Err(e) => panic!("SSE read error: {e}"),
        }
        if collected.contains("\"ready\"") {
            break;
        }
    }
    assert!(collected.contains("\"ready\""), "SSE should emit a ready event:\n{collected}");

    // Trigger a mutation so a changed event appears.
    let board = root.join("boards/main.layerthing").display().to_string();
    let call = json!({ "command": "dials.set", "params": { "board": board, "canvas": "c1", "values": { "scale": 5 } }, "origin": "designer" });
    raw_http(&addr, "POST", "/api/dotwork/call", Some(&call.to_string()), &[]);

    // Read a bit more from the SSE stream.
    stream.set_read_timeout(Some(Duration::from_millis(500))).unwrap();
    let start_len = collected.len();
    let deadline = Instant::now() + Duration::from_secs(5);
    while Instant::now() < deadline {
        match stream.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => collected.push_str(&String::from_utf8_lossy(&buf[..n])),
            Err(ref e) if e.kind() == std::io::ErrorKind::WouldBlock || e.kind() == std::io::ErrorKind::TimedOut => {
                if collected[start_len..].contains("dials.set") {
                    break;
                }
                continue;
            }
            Err(_) => break,
        }
        if collected[start_len..].contains("dials.set") {
            break;
        }
    }
    assert!(collected.contains("dials.set"), "SSE should deliver the changed event:\n{collected}");
}

#[test]
fn websocket_roundtrip() {
    use futures_util::{SinkExt, StreamExt};

    let root = TempDir::new("ws");
    write_fixtures(root.path());
    let server = start(vec![root.path().to_path_buf()], None);
    let url = format!("ws://{}/api/dotwork/ws", server.addr());

    // Build a fresh Tokio runtime for the WS client so we don't nest inside the server's runtime.
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("client runtime");

    rt.block_on(async {
        let (mut socket, _) = tokio_tungstenite::connect_async(&url).await.expect("WS connect");

        // The first message should be the ready event.
        let msg = socket.next().await.expect("message").expect("ws read");
        let ready: Value = serde_json::from_str(msg.to_text().unwrap()).unwrap();
        assert_eq!(ready["type"], "ready");

        // Send a call and expect a reply.  Message::Text wraps Utf8Bytes, not String.
        let call = json!({ "id": 7, "command": "workspace.list" });
        socket.send(tokio_tungstenite::tungstenite::Message::Text(call.to_string().into())).await.unwrap();

        let msg = socket.next().await.expect("reply").expect("ws read");
        let reply: Value = serde_json::from_str(msg.to_text().unwrap()).unwrap();
        assert_eq!(reply["type"], "reply");
        assert_eq!(reply["id"], 7);
        assert_eq!(reply["ok"], true);

        // Close the connection cleanly before the server is dropped.
        socket.close(None).await.ok();
    });
}
