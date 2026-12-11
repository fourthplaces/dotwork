//! End-to-end integration tests for `dotwork` CLI subcommands:
//! - `dotwork config` & `dotwork check` (`dotwork.toml` discovery + `.pc` files)
//! - `dotwork export <in> --target web --to <folder>`
//! - `dotwork render <in> --out <file.png>` (WGSL module, multi-pass skin, .dotwork bundle, .pc, image, look)
//! - `dotwork mcp` (standalone stdio JSON-RPC 2.0 + HTTP `/mcp` bridge)

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread;

use base64::Engine as _;
use serde_json::{json, Value};

fn bin() -> &'static str {
    env!("CARGO_BIN_EXE_dotwork")
}

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(Path::parent)
        .and_then(Path::parent)
        .expect("repo root")
        .to_path_buf()
}

fn scratch(name: &str) -> PathBuf {
    let folder = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("dotwork-cli-subcommands")
        .join(name);
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(&folder).expect("scratch folder");
    folder
}

fn run_json(args: &[&str], cwd: Option<&Path>) -> (i32, Value, String) {
    let mut cmd = Command::new(bin());
    cmd.args(args);
    if let Some(dir) = cwd {
        cmd.current_dir(dir);
    }
    let output = cmd.output().expect("run dotwork");
    let code = output.status.code().expect("exit code");
    let stderr = String::from_utf8_lossy(&output.stderr).into_owned();
    let stdout = String::from_utf8_lossy(&output.stdout).into_owned();
    let val = serde_json::from_str::<Value>(&stdout).unwrap_or_else(|e| {
        panic!("invalid JSON stdout ({e}):\nstdout: {stdout}\nstderr: {stderr}");
    });
    (code, val, stderr)
}

#[test]
fn config_and_check_discover_dotwork_toml_upward() {
    let root = scratch("config-discovery");
    let pc_dir = root.join("ui/pc");
    let nested = root.join("apps/web/src");
    std::fs::create_dir_all(&pc_dir).unwrap();
    std::fs::create_dir_all(&nested).unwrap();

    std::fs::write(
        root.join("dotwork.toml"),
        r#"
[paperclip]
dirs = ["ui/pc"]
entries = ["extra.pc"]
target = "react"
emit_dts = true

[export]
player_js = "dist/player.js"

[mcp]
url = "http://127.0.0.1:9999"
"#,
    )
    .unwrap();

    std::fs::write(
        pc_dir.join("card.pc"),
        "public component HeroCard {\n  render div {\n    text \"Hello\"\n  }\n}\n",
    )
    .unwrap();
    std::fs::write(
        root.join("extra.pc"),
        "public component Badge {\n  render span {\n    text \"New\"\n  }\n}\n",
    )
    .unwrap();

    // `dotwork config` from nested subdir walks upward and loads `dotwork.toml`.
    let (code, cfg, _) = run_json(&["config"], Some(&nested));
    assert_eq!(code, 0);
    assert!(cfg["configPath"]
        .as_str()
        .unwrap()
        .ends_with("dotwork.toml"));
    assert_eq!(cfg["paperclip"]["dirs"], json!(["ui/pc"]));
    assert_eq!(cfg["paperclip"]["entries"], json!(["extra.pc"]));
    assert_eq!(cfg["paperclip"]["emitDts"], json!(true));
    assert_eq!(cfg["export"]["playerJs"], json!("dist/player.js"));
    assert_eq!(cfg["mcp"]["url"], json!("http://127.0.0.1:9999"));

    // Zero-arg `dotwork check` validates all .pc files discovered from `dotwork.toml`.
    let (code, check_res, _) = run_json(&["check"], Some(&nested));
    assert_eq!(code, 0, "{check_res}");
    assert_eq!(check_res["ok"], json!(true));
    assert_eq!(check_res["kind"], json!("project"));
    assert_eq!(check_res["checkedCount"], json!(2));

    // Checking a single .pc file directly also works.
    let card_str = pc_dir.join("card.pc").to_string_lossy().into_owned();
    let (code, single, _) = run_json(&["check", &card_str], None);
    assert_eq!(code, 0, "{single}");
    assert_eq!(single["ok"], json!(true));
    assert_eq!(single["kind"], json!("paperclip"));
    assert_eq!(single["target"], json!("html"));
    assert_eq!(single["components"], json!(1));
}

#[test]
fn export_web_writes_atomic_player_folder_and_discovers_player_from_config() {
    let work = scratch("export-web");
    let player_dir = work.join("dist");
    std::fs::create_dir_all(&player_dir).unwrap();
    let player_js_path = player_dir.join("dotwork-player.js");
    std::fs::write(
        &player_js_path,
        b"export const DOTWORK_TEST_PLAYER = 'v1';\n",
    )
    .unwrap();
    std::fs::write(
        work.join("dotwork.toml"),
        "[export]\nplayer_js = \"dist/dotwork-player.js\"\n",
    )
    .unwrap();

    let glow_fixture = repo_root().join("libs/rust/dotwork-compiler/tests/fixtures/glow");
    let out_dir = work.join("web-out");
    let glow_str = glow_fixture.to_string_lossy().into_owned();
    let out_str = out_dir.to_string_lossy().into_owned();

    // Auto-discovers `player_js` from `dotwork.toml` when `--player` is not passed.
    let (code, summary, stderr) = run_json(
        &["export", &glow_str, "--target", "web", "--to", &out_str, "--title", "Glow Demo", "--name", "glow"],
        Some(&work),
    );
    assert_eq!(code, 0, "stderr: {stderr}\nsummary: {summary}");
    assert_eq!(summary["ok"], json!(true));
    assert_eq!(summary["target"], json!("web"));
    assert_eq!(
        summary["files"],
        json!(["dotwork-player.js", "glow.dotwork", "index.html"])
    );

    let index_html = std::fs::read_to_string(out_dir.join("index.html")).unwrap();
    assert!(index_html.contains("<title>Glow Demo</title>"));
    assert!(index_html.contains("<script type=\"module\" src=\"./dotwork-player.js\"></script>"));
    assert!(index_html.contains("<dotwork-canvas src=\"./glow.dotwork\"></dotwork-canvas>"));

    // The exported `.dotwork` bundle passes `dotwork check`.
    let bundle_str = out_dir.join("glow.dotwork").to_string_lossy().into_owned();
    let (chk_code, chk, _) = run_json(&["check", &bundle_str], None);
    assert_eq!(chk_code, 0, "{chk}");
    assert_eq!(chk["ok"], json!(true));

    // Exporting again into the non-empty folder is refused cleanly.
    let output = Command::new(bin())
        .args(["export", &glow_str, "--target", "web", "--to", &out_str])
        .current_dir(&work)
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&output.stderr).contains("isn't empty"));

    // Exporting from a precompiled `.dotwork` bundle with explicit `--player`.
    let out_from_bundle = work.join("web-from-bundle");
    let out_from_bundle_str = out_from_bundle.to_string_lossy().into_owned();
    let player_str = player_js_path.to_string_lossy().into_owned();
    let (code2, summary2, _) = run_json(
        &[
            "export",
            &bundle_str,
            "--target",
            "web",
            "--to",
            &out_from_bundle_str,
            "--player",
            &player_str,
        ],
        None,
    );
    assert_eq!(code2, 0, "{summary2}");
    assert_eq!(summary2["ok"], json!(true));
    assert!(out_from_bundle.join("index.html").is_file());
    assert!(out_from_bundle.join("dotwork-player.js").is_file());
}

fn assert_valid_png(path: &Path, expected_w: u32, expected_h: u32) {
    let bytes = std::fs::read(path).expect("read rendered PNG");
    assert!(
        bytes.starts_with(b"\x89PNG\r\n\x1a\n"),
        "{} is not a PNG file",
        path.display()
    );
    let decoded = image::load_from_memory(&bytes).expect("decode PNG");
    assert_eq!(decoded.width(), expected_w);
    assert_eq!(decoded.height(), expected_h);
}

#[test]
fn render_supports_wgsl_module_multipass_skin_bundle_image_pc_and_look() {
    let work = scratch("render-all");
    let glow = repo_root().join("libs/rust/dotwork-compiler/tests/fixtures/glow");
    let trails = repo_root().join("libs/rust/dotwork-compiler/tests/fixtures/trails");

    // Always verify CPU-only render & compile targets first (work even on GPU-less Linux runners).
    // 1. Paperclip `.pc` file
    let pc_file = work.join("card.pc");
    std::fs::write(
        &pc_file,
        r#"
public component PromoCard {
  render div {
    style {
      background: #141824
      color: #f8fafc
      border: 1px solid #6366f1
    }
    text "Dotwork"
  }
}
"#,
    )
    .unwrap();
    let pc_png = work.join("card.png");
    let (code, res, _) = run_json(
        &[
            "render",
            pc_file.to_str().unwrap(),
            "--out",
            pc_png.to_str().unwrap(),
            "--width",
            "120",
            "--height",
            "80",
        ],
        None,
    );
    assert_eq!(code, 0, "{res}");
    assert_eq!(res["kind"], json!("paperclip-html"));
    assert_valid_png(&pc_png, 120, 80);

    // 2. Legacy `look.json` folder
    let look_dir = work.join("sample-look");
    std::fs::create_dir_all(&look_dir).unwrap();
    std::fs::write(
        look_dir.join("look.json"),
        r##"{
  "name": "Sunset",
  "outputs": [{"kind": "web", "entry": "index.html"}],
  "dials": [
    {"id": "sky", "type": "color", "default": "#1e1b4b"},
    {"id": "sun", "type": "color", "default": "#f97316"}
  ]
}"##,
    )
    .unwrap();
    let look_png = work.join("look.png");
    let (code, res, _) = run_json(
        &[
            "render",
            look_dir.to_str().unwrap(),
            "--out",
            look_png.to_str().unwrap(),
            "--width",
            "64",
            "--height",
            "64",
        ],
        None,
    );
    assert_eq!(code, 0, "{res}");
    assert_eq!(res["kind"], json!("look"));
    assert_valid_png(&look_png, 64, 64);

    // 3. Compile WGSL module to `.dotwork` bundle (CPU-only)
    let compiled_bundle = work.join("glow.dotwork");
    let (c_code, _, c_err) = run_json(
        &[
            "compile",
            glow.to_str().unwrap(),
            "--targets",
            "web",
            "--out",
            compiled_bundle.to_str().unwrap(),
        ],
        None,
    );
    assert_eq!(c_code, 0, "{c_err}");

    // 4. Single-pass WGSL module (requires headless GPU or software adapter)
    let glow_png = work.join("glow.png");
    let glow_out = Command::new(bin())
        .args([
            "render",
            glow.to_str().unwrap(),
            "--out",
            glow_png.to_str().unwrap(),
            "--width",
            "64",
            "--height",
            "48",
            "--time",
            "0.5",
            "--set",
            "gain=0.8",
        ])
        .output()
        .expect("run dotwork render");
    let glow_code = glow_out.status.code().expect("exit code");
    let glow_stderr = String::from_utf8_lossy(&glow_out.stderr);
    if glow_code != 0 && glow_stderr.contains("headless GPU unavailable") {
        if cfg!(target_os = "macos") || std::env::var_os("DOTWORK_REQUIRE_GPU").is_some() {
            panic!("headless GPU render failed on GPU-required host: {glow_stderr}");
        }
        eprintln!("skipping headless GPU render checks: {}", glow_stderr.trim());
        return;
    }
    let glow_stdout = String::from_utf8_lossy(&glow_out.stdout);
    let res: Value = serde_json::from_str(&glow_stdout).unwrap_or_else(|e| {
        panic!("invalid JSON stdout ({e}):\nstdout: {glow_stdout}\nstderr: {glow_stderr}");
    });
    assert_eq!(glow_code, 0, "stderr: {glow_stderr}\nres: {res}");
    assert_eq!(res["ok"], json!(true));
    assert_eq!(res["kind"], json!("skin-wgsl"));
    assert_valid_png(&glow_png, 64, 48);

    // 5. Multi-pass feedback WGSL skin (`trails`)
    let trails_png = work.join("trails.png");
    let (code, res, stderr) = run_json(
        &[
            "render",
            trails.to_str().unwrap(),
            "--out",
            trails_png.to_str().unwrap(),
            "--width",
            "64",
            "--height",
            "64",
            "--scene",
            "ember",
            "--seed",
            "test-seed",
            "--frames",
            "2",
        ],
        None,
    );
    assert_eq!(code, 0, "stderr: {stderr}\nres: {res}");
    assert_eq!(res["ok"], json!(true));
    assert_eq!(res["details"]["passes"], json!(2));
    assert_valid_png(&trails_png, 64, 64);

    // 6. Precompiled `.dotwork` bundle render
    let bundle_png = work.join("bundle.png");
    let (code, res, _) = run_json(
        &[
            "render",
            compiled_bundle.to_str().unwrap(),
            "--out",
            bundle_png.to_str().unwrap(),
            "--width",
            "48",
            "--height",
            "48",
        ],
        None,
    );
    assert_eq!(code, 0, "{res}");
    assert_valid_png(&bundle_png, 48, 48);

    // 7. Raster PNG input via Brushwork GPU painter
    let painted_png = work.join("painted.png");
    let (code, res, stderr) = run_json(
        &[
            "render",
            glow_png.to_str().unwrap(),
            "--out",
            painted_png.to_str().unwrap(),
            "--frames",
            "4",
            "--set",
            "grid_size=12",
        ],
        None,
    );
    assert_eq!(code, 0, "stderr: {stderr}\nres: {res}");
    assert_eq!(res["kind"], json!("brushwork-image"));
    assert_valid_png(&painted_png, 64, 48);
}

#[test]
fn mcp_standalone_serves_jsonrpc_and_multimodal_render() {
    let work = scratch("mcp-standalone");
    let pc_file = work.join("sample.pc");
    std::fs::write(
        &pc_file,
        "public token accent #6366f1\npublic component Pill {\n  render div {\n    text \"Hi\"\n  }\n}\n",
    )
    .unwrap();
    let out_png = work.join("mcp-pill.png");

    let mut child = Command::new(bin())
        .args(["mcp", "--standalone"])
        .current_dir(repo_root())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn dotwork mcp");

    let mut stdin = child.stdin.take().unwrap();
    let stdout = child.stdout.take().unwrap();
    let mut reader = BufReader::new(stdout);

    let send_and_recv = |stdin: &mut std::process::ChildStdin,
                         reader: &mut BufReader<std::process::ChildStdout>,
                         msg: &Value|
     -> Value {
        writeln!(stdin, "{}", serde_json::to_string(msg).unwrap()).unwrap();
        stdin.flush().unwrap();
        let mut line = String::new();
        let n = reader.read_line(&mut line).unwrap();
        assert!(n > 0, "unexpected EOF from dotwork mcp");
        serde_json::from_str(&line).expect("JSON-RPC response")
    };

    // 1. initialize
    let init = send_and_recv(
        &mut stdin,
        &mut reader,
        &json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "initialize",
            "params": { "protocolVersion": "2024-11-05", "clientInfo": { "name": "test" } }
        }),
    );
    assert_eq!(init["id"], json!(1));
    assert_eq!(init["result"]["serverInfo"]["name"], json!("dotwork-cli"));

    // 2. Notification (no `id`) MUST NOT produce a response; send ping right after and confirm id == 2.
    writeln!(
        stdin,
        "{}",
        json!({ "jsonrpc": "2.0", "method": "notifications/initialized" })
    )
    .unwrap();
    let ping = send_and_recv(
        &mut stdin,
        &mut reader,
        &json!({ "jsonrpc": "2.0", "id": 2, "method": "ping" }),
    );
    assert_eq!(ping["id"], json!(2));
    assert_eq!(ping["result"], json!({}));

    // 3. tools/list
    let tools_resp = send_and_recv(
        &mut stdin,
        &mut reader,
        &json!({ "jsonrpc": "2.0", "id": 3, "method": "tools/list" }),
    );
    let tools = tools_resp["result"]["tools"].as_array().unwrap();
    let names: Vec<&str> = tools
        .iter()
        .filter_map(|t| t["name"].as_str())
        .collect();
    assert_eq!(names.len(), 13, "default coding profile should expose exactly 13 flat tools: {names:?}");
    for expected in [
        "dotwork_context",
        "dotwork_inspect",
        "dotwork_verify",
        "dotwork_apply_slices",
        "dotwork_project_html",
        "dotwork_refactor",
        "dotwork_kit",
        "dotwork_scaffold_engine",
        "dotwork_import_html",
    ] {
        assert!(names.contains(&expected), "missing tool {expected} in {names:?}");
    }
    assert!(!names.contains(&"dotwork_commands"), "dead dotwork_commands must be retired from MCP");

    // 4. tools/call -> dotwork_inspect
    let inspect = send_and_recv(
        &mut stdin,
        &mut reader,
        &json!({
            "jsonrpc": "2.0",
            "id": 4,
            "method": "tools/call",
            "params": {
                "name": "dotwork_inspect",
                "arguments": { "path": pc_file.to_str().unwrap(), "includeSource": true }
            }
        }),
    );
    assert_eq!(inspect["result"]["isError"], json!(false));
    let inspect_text = inspect["result"]["content"][0]["text"].as_str().unwrap();
    let inspect_json: Value = serde_json::from_str(inspect_text).unwrap();
    assert_eq!(inspect_json["ok"], json!(true));
    assert!(inspect_json["outline"]["text"].as_str().unwrap_or("").contains("Pill"));
    assert!(inspect_json["source"].as_str().unwrap_or("").contains("token accent"));

    // 5. tools/call -> dotwork_render with multimodal image block (`includeImage: true`)
    let render_resp = send_and_recv(
        &mut stdin,
        &mut reader,
        &json!({
            "jsonrpc": "2.0",
            "id": 5,
            "method": "tools/call",
            "params": {
                "name": "dotwork_render",
                "arguments": {
                    "input": pc_file.to_str().unwrap(),
                    "out": out_png.to_str().unwrap(),
                    "width": 64,
                    "height": 40,
                    "includeImage": true
                }
            }
        }),
    );
    assert_eq!(render_resp["result"]["isError"], json!(false));
    let content = render_resp["result"]["content"].as_array().unwrap();
    assert_eq!(content.len(), 2);
    assert_eq!(content[1]["type"], json!("image"));
    assert_eq!(content[1]["mimeType"], json!("image/png"));
    let decoded_png = base64::engine::general_purpose::STANDARD
        .decode(content[1]["data"].as_str().unwrap())
        .unwrap();
    assert!(decoded_png.starts_with(b"\x89PNG\r\n\x1a\n"));

    // 6. Content-Length framed input also works cleanly.
    let framed_body = serde_json::to_string(&json!({
        "jsonrpc": "2.0",
        "id": 6,
        "method": "tools/call",
        "params": { "name": "dotwork_project_config", "arguments": {} }
    }))
    .unwrap();
    write!(
        stdin,
        "Content-Length: {}\r\n\r\n{}",
        framed_body.len(),
        framed_body
    )
    .unwrap();
    stdin.flush().unwrap();
    let mut line = String::new();
    reader.read_line(&mut line).unwrap();
    let cfg_resp: Value = serde_json::from_str(&line).unwrap();
    assert_eq!(cfg_resp["id"], json!(6));
    assert_eq!(cfg_resp["result"]["isError"], json!(false));

    drop(stdin);
    let status = child.wait().unwrap();
    assert!(status.success());
}

#[test]
fn mcp_bridges_to_remote_http_server_and_merges_local_tools() {
    // Minimal mock HTTP `/mcp` server on an ephemeral loopback port.
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind mock mcp server");
    let addr = listener.local_addr().unwrap();
    let server_handle = thread::spawn(move || {
        // Expect 3 POST HTTP requests (tools/list, tools/call, resources/list); gracefully reject
        // optional background `GET /mcp` SSE probes with 405 so the SSE thread exits cleanly.
        let mut handled_posts = 0;
        while handled_posts < 3 {
            let (mut stream, _) = listener.accept().expect("accept");
            let mut raw = Vec::new();
            let mut chunk = [0u8; 4096];
            let header_end = loop {
                let n = stream.read(&mut chunk).unwrap();
                assert!(n > 0, "EOF before HTTP headers");
                raw.extend_from_slice(&chunk[..n]);
                if let Some(pos) = raw.windows(4).position(|w| w == b"\r\n\r\n") {
                    break pos;
                }
            };
            let headers = String::from_utf8_lossy(&raw[..header_end]).into_owned();
            if headers.starts_with("GET /mcp ") {
                let _ = stream.write_all(
                    b"HTTP/1.1 405 Method Not Allowed\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                );
                continue;
            }
            handled_posts += 1;
            assert!(
                headers.starts_with("POST /mcp HTTP/1.1"),
                "expected POST /mcp, got: {headers}"
            );
            let content_len: usize = headers
                .lines()
                .find_map(|l| {
                    let lower = l.to_ascii_lowercase();
                    lower
                        .strip_prefix("content-length:")
                        .and_then(|v| v.trim().parse().ok())
                })
                .unwrap_or(0);
            let body_start = header_end + 4;
            while raw.len() < body_start + content_len {
                let n = stream.read(&mut chunk).unwrap();
                assert!(n > 0, "EOF before HTTP body");
                raw.extend_from_slice(&chunk[..n]);
            }
            let body: Value =
                serde_json::from_slice(&raw[body_start..body_start + content_len]).unwrap();
            let id = body["id"].clone();
            let method = body["method"].as_str().unwrap_or("");
            let resp_json = match method {
                "tools/list" => json!({
                    "jsonrpc": "2.0",
                    "id": id,
                    "result": {
                        "tools": [{
                            "name": "session_observe",
                            "description": "Mock remote studio observe tool",
                            "inputSchema": { "type": "object", "properties": {} }
                        }]
                    }
                }),
                "tools/call" => json!({
                    "jsonrpc": "2.0",
                    "id": id,
                    "result": {
                        "content": [{ "type": "text", "text": "{\"remote\":true,\"ok\":true}" }],
                        "isError": false
                    }
                }),
                "resources/list" => json!({
                    "jsonrpc": "2.0",
                    "id": id,
                    "result": {
                        "resources": [{ "uri": "dotwork://sessions/sess-1/snapshot", "name": "Snapshot" }]
                    }
                }),
                _ => json!({ "jsonrpc": "2.0", "id": id, "result": {} }),
            };
            let payload = serde_json::to_string(&resp_json).unwrap();
            let http_reply = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                payload.len(),
                payload
            );
            stream.write_all(http_reply.as_bytes()).unwrap();
            stream.flush().unwrap();
        }
    });

    let url = format!("http://{addr}");
    let mut child = Command::new(bin())
        .args(["mcp", "--profile", "studio", "--url", &url])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn dotwork mcp bridge");

    let mut stdin = child.stdin.take().unwrap();
    let stdout = child.stdout.take().unwrap();
    let mut reader = BufReader::new(stdout);

    let send_and_recv = |stdin: &mut std::process::ChildStdin,
                         reader: &mut BufReader<std::process::ChildStdout>,
                         msg: &Value|
     -> Value {
        writeln!(stdin, "{}", serde_json::to_string(msg).unwrap()).unwrap();
        stdin.flush().unwrap();
        let mut line = String::new();
        reader.read_line(&mut line).unwrap();
        serde_json::from_str(&line).expect("JSON-RPC response")
    };

    // tools/list merges remote `session_observe` + local CLI tools.
    let list = send_and_recv(
        &mut stdin,
        &mut reader,
        &json!({ "jsonrpc": "2.0", "id": 10, "method": "tools/list" }),
    );
    let names: Vec<&str> = list["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|t| t["name"].as_str())
        .collect();
    assert!(names.contains(&"session_observe"), "remote tool missing: {names:?}");
    assert!(names.contains(&"dotwork_render"), "local tool missing: {names:?}");

    // Remote tool call is bridged over HTTP `/mcp`.
    let remote_call = send_and_recv(
        &mut stdin,
        &mut reader,
        &json!({
            "jsonrpc": "2.0",
            "id": 11,
            "method": "tools/call",
            "params": { "name": "session_observe", "arguments": { "sessionId": "sess-1" } }
        }),
    );
    assert_eq!(remote_call["id"], json!(11));
    assert_eq!(remote_call["result"]["isError"], json!(false));
    assert!(remote_call["result"]["content"][0]["text"]
        .as_str()
        .unwrap()
        .contains("\"remote\":true"));

    // resources/list is bridged over HTTP `/mcp`.
    let resources = send_and_recv(
        &mut stdin,
        &mut reader,
        &json!({ "jsonrpc": "2.0", "id": 12, "method": "resources/list" }),
    );
    assert_eq!(
        resources["result"]["resources"][0]["uri"],
        json!("dotwork://sessions/sess-1/snapshot")
    );

    drop(stdin);
    let status = child.wait().unwrap();
    assert!(status.success());
    server_handle.join().unwrap();
}

#[test]
fn compile_brushwork_pc_and_export_mixed_html_react() {
    let work = scratch("phase1-pc-compile-react");

    // 1. `dotwork compile examples/paperclip/voyage.pc --out ...` produces a brushwork `.dotwork` bundle.
    let voyage_pc = repo_root().join("examples/paperclip/voyage.pc");
    let voyage_out = work.join("voyage.dotwork");
    let (code, res, stderr) = run_json(
        &[
            "compile",
            voyage_pc.to_str().unwrap(),
            "--out",
            voyage_out.to_str().unwrap(),
        ],
        None,
    );
    assert_eq!(code, 0, "stderr: {stderr}\nres: {res}");
    assert_eq!(res["ok"], json!(true));
    assert!(voyage_out.is_file(), "expected {}", voyage_out.display());
    let voyage_bundle: Value =
        serde_json::from_slice(&std::fs::read(&voyage_out).unwrap()).expect("valid json bundle");
    assert_eq!(voyage_bundle["runtimeClass"], json!("brushwork"));

    // 2. `dotwork export examples/paperclip/card.pc --target react --to ...` emits TSX, CSS,
    //    and sibling `.dotwork` + `.dotwork.d.ts` bundles for mounted children.
    let card_pc = repo_root().join("examples/paperclip/card.pc");
    let react_out = work.join("card-react");
    let (code2, res2, stderr2) = run_json(
        &[
            "export",
            card_pc.to_str().unwrap(),
            "--target",
            "react",
            "--to",
            react_out.to_str().unwrap(),
        ],
        None,
    );
    assert_eq!(code2, 0, "stderr: {stderr2}\nres: {res2}");
    assert_eq!(res2["ok"], json!(true));
    assert_eq!(res2["target"], json!("react"));
    assert!(react_out.join("card.tsx").is_file());
    assert!(react_out.join("card.css").is_file());
    assert!(react_out.join("currents.dotwork").is_file());
    assert!(react_out.join("currents.dotwork.d.ts").is_file());
    let tsx = std::fs::read_to_string(react_out.join("card.tsx")).unwrap();
    assert!(tsx.contains("DotworkCanvas"));
    assert!(tsx.contains("currents.dotwork"));
}

#[test]
fn dotwork_build_compiles_multi_target_project_and_detects_drift() {
    let work = scratch("multi-target-build");
    let pc_dir = work.join("pc");
    std::fs::create_dir_all(&pc_dir).unwrap();

    std::fs::write(
        pc_dir.join("tokens.pc"),
        "public token ink = #111827\npublic token accent = #52ffd8\npublic token space04 = 16px\n",
    )
    .unwrap();

    std::fs::write(
        pc_dir.join("card.pc"),
        r#"
target html
import "./tokens.pc" as theme

public type Border = {
  width: length
  color: color
}

public component ActionCard {
  prop title: string = "Hello"
  prop border?: Border
  variant hasBorder trigger { border }

  render div root {
    style {
      padding: theme.space04
      color: theme.ink
    }
    style variant hasBorder {
      borderWidth: border.width
      borderColor: border.color
    }
    span heading { text title }
  }
}
"#,
    )
    .unwrap();

    std::fs::write(
        work.join("dotwork.toml"),
        r#"
[paperclip]
dirs = ["pc"]
tokens_entry = "pc/tokens.pc"

[[paperclip.targets]]
name = "web"
emit = ["react.tsx", "css", "react.d.ts"]
out_dir = "dist/web"

[[paperclip.targets]]
name = "ios"
emit = ["swiftui"]
out_dir = "dist/ios"

[[paperclip.targets]]
name = "android"
emit = ["compose"]
package = "com.dotwork.multi"
out_dir = "dist/android"

[[paperclip.targets]]
name = "tokens"
emit = ["tokens:json", "tokens:swift"]
out_dir = "dist/tokens"
"#,
    )
    .unwrap();

    // 1. Full multi-target build
    let (code, res, stderr) = run_json(&["build", "--json", work.to_str().unwrap()], None);
    assert_eq!(code, 0, "stderr: {stderr}\nres: {res}");
    assert_eq!(res["ok"], json!(true));
    assert_eq!(res["targetCount"], json!(4));

    assert!(work.join("dist/web/pc/card.pc.tsx").is_file());
    assert!(work.join("dist/web/pc/card.pc.css").is_file());
    assert!(work.join("dist/web/pc/card.pc.d.ts").is_file());
    let swift_file = work.join("dist/ios/Card.swift");
    let kt_file = work.join("dist/android/Card.kt");
    assert!(swift_file.is_file(), "expected {}", swift_file.display());
    assert!(kt_file.is_file(), "expected {}", kt_file.display());
    assert!(work.join("dist/tokens/tokens.tokens.json").is_file());
    assert!(work.join("dist/tokens/TokensTokens.swift").is_file());

    let swift_src = std::fs::read_to_string(&swift_file).unwrap();
    assert!(swift_src.contains("public struct Border: Equatable, Sendable"));
    assert!(swift_src.contains("public struct ActionCard: View"));
    let kt_src = std::fs::read_to_string(&kt_file).unwrap();
    assert!(kt_src.contains("package com.dotwork.multi\n"));
    assert!(kt_src.contains("data class Border("));

    // 2. `--check` passes cleanly with zero drift
    let (check_code, check_res, check_stderr) =
        run_json(&["build", "--check", "--json", work.to_str().unwrap()], None);
    assert_eq!(check_code, 0, "stderr: {check_stderr}\nres: {check_res}");
    assert_eq!(check_res["ok"], json!(true));
    assert_eq!(check_res["drifted"], json!([]));

    // 3. Mutate one generated file and verify `--check --target android` catches drift cleanly
    std::fs::write(&kt_file, "// drifted\n").unwrap();
    let (drift_code, drift_res, _) = run_json(
        &[
            "build",
            "--check",
            "--json",
            "--target",
            "android",
            work.to_str().unwrap(),
        ],
        None,
    );
    assert_eq!(drift_code, 1);
    assert_eq!(drift_res["ok"], json!(false));
    assert_eq!(drift_res["drifted"].as_array().unwrap().len(), 1);
}

#[test]
fn dotwork_build_watch_rebuilds_incrementally_and_emits_ndjson() {
    let work = scratch("build-watch");
    let pc_dir = work.join("pc");
    std::fs::create_dir_all(&pc_dir).unwrap();
    let card_pc = pc_dir.join("card.pc");
    std::fs::write(
        &card_pc,
        "target html\npublic component WatchCard {\n  render div {\n    text \"v1\"\n  }\n}\n",
    )
    .unwrap();
    std::fs::write(
        work.join("dotwork.toml"),
        r#"[paperclip]
dirs = ["pc"]

[[paperclip.targets]]
name = "web"
emit = ["react.tsx", "css"]
out_dir = "dist/web"
"#,
    )
    .unwrap();

    let mut child = Command::new(bin())
        .args([
            "build",
            "--watch",
            "--watch-interval-ms",
            "40",
            "--max-builds",
            "2",
            "--json",
            work.to_str().unwrap(),
        ])
        .current_dir(repo_root())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn dotwork build --watch");

    let stdout = child.stdout.take().unwrap();
    let mut reader = BufReader::new(stdout);
    let mut first_line = String::new();
    let n1 = reader.read_line(&mut first_line).unwrap();
    assert!(n1 > 0, "expected initial NDJSON build line");
    let v1: Value = serde_json::from_str(&first_line).expect("valid NDJSON line 1");
    assert_eq!(v1["ok"], json!(true));
    let out_tsx = work.join("dist/web/pc/card.pc.tsx");
    assert!(std::fs::read_to_string(&out_tsx).unwrap().contains("v1"));

    // Modify `.pc` file on disk and verify watcher triggers rebuild #2 cleanly!
    std::thread::sleep(std::time::Duration::from_millis(60));
    std::fs::write(
        &card_pc,
        "target html\npublic component WatchCard {\n  render div {\n    text \"v2-watched\"\n  }\n}\n",
    )
    .unwrap();

    let mut second_line = String::new();
    let n2 = reader.read_line(&mut second_line).unwrap();
    assert!(n2 > 0, "expected second NDJSON build line after edit");
    let v2: Value = serde_json::from_str(&second_line).expect("valid NDJSON line 2");
    assert_eq!(v2["ok"], json!(true));
    assert!(std::fs::read_to_string(&out_tsx)
        .unwrap()
        .contains("v2-watched"));

    let status = child.wait().unwrap();
    assert!(status.success(), "dotwork build --watch exited with {status}");
}

#[test]
fn wave25_init_new_engine_and_oxc_bundle_watercolor_sim() {
    let work = std::env::temp_dir().join("dotwork_wave25_scaffold_test");
    let _ = std::fs::remove_dir_all(&work);
    std::fs::create_dir_all(&work).unwrap();

    // 1. `dotwork init` scaffolds dotwork.toml + pc/tokens.pc + pc/app.pc
    let (code, init_res, stderr) = run_json(&["init", "--json", work.to_str().unwrap()], None);
    assert_eq!(code, 0, "stderr: {stderr}\nres: {init_res}");
    assert_eq!(init_res["ok"], json!(true));
    assert!(work.join("dotwork.toml").is_file());
    assert!(work.join("pc/tokens.pc").is_file());
    assert!(work.join("pc/app.pc").is_file());

    // 2. `dotwork new engine aurora-field` scaffolds engines/aurora-field/*
    let (code, new_res, stderr) = run_json(
        &[
            "new",
            "engine",
            "aurora-field",
            "--dir",
            work.to_str().unwrap(),
            "--json",
        ],
        None,
    );
    assert_eq!(code, 0, "stderr: {stderr}\nres: {new_res}");
    assert_eq!(new_res["ok"], json!(true));
    assert_eq!(new_res["targetId"], json!("custom/aurora-field"));
    let engine_dir = work.join("engines/aurora-field");
    assert!(engine_dir.join("schema.json").is_file());
    assert!(engine_dir.join("engine.ts").is_file());
    assert!(engine_dir.join("scene.pc").is_file());
    assert!(engine_dir.join("ENGINE_SPEC.md").is_file());

    // 3. `dotwork build` succeeds on the initialized project (using readable `--dw-*` token_prefix!)
    let (code, build_res, stderr) = run_json(&["build", "--json", work.to_str().unwrap()], None);
    assert_eq!(code, 0, "stderr: {stderr}\nres: {build_res}");
    assert_eq!(build_res["ok"], json!(true));
    let tokens_css = std::fs::read_to_string(work.join("pc/tokens.pc.css")).unwrap();
    assert!(tokens_css.contains("--dw-surface: #181c26;"), "{tokens_css}");

    // 4. In-process `oxc` bundler compiles BOTH scaffolded `aurora-field/engine.ts` AND real
    //    `examples/paperclip/engines/watercolor-sim/engine.ts` with zero Node/esbuild!
    let mut aurora_files = std::collections::BTreeMap::new();
    aurora_files.insert(
        "aurora-field/schema.json".to_string(),
        std::fs::read_to_string(engine_dir.join("schema.json")).unwrap(),
    );
    aurora_files.insert(
        "aurora-field/engine.ts".to_string(),
        std::fs::read_to_string(engine_dir.join("engine.ts")).unwrap(),
    );
    let aurora_bundle = dotwork_compiler::code_bundler::bundle_code_entry(
        &aurora_files,
        "aurora-field/engine.ts",
        dotwork_compiler::code_bundler::BundleTarget::WebEsm,
    );
    assert!(aurora_bundle.ok, "aurora bundle failed: {:?}", aurora_bundle.diagnostics);
    assert_eq!(aurora_bundle.bundler, "oxc");
    assert!(aurora_bundle.js.contains("@dotwork/engine-kit"));

    let wc_dir = repo_root().join("examples/paperclip/engines/watercolor-sim");
    let mut wc_files = std::collections::BTreeMap::new();
    wc_files.insert(
        "watercolor-sim/schema.json".to_string(),
        std::fs::read_to_string(wc_dir.join("schema.json")).unwrap(),
    );
    wc_files.insert(
        "watercolor-sim/engine.ts".to_string(),
        std::fs::read_to_string(wc_dir.join("engine.ts")).unwrap(),
    );
    let wc_bundle = dotwork_compiler::code_bundler::bundle_code_entry(
        &wc_files,
        "watercolor-sim/engine.ts",
        dotwork_compiler::code_bundler::BundleTarget::WebEsm,
    );
    assert!(wc_bundle.ok, "watercolor bundle failed: {:?}", wc_bundle.diagnostics);
    assert_eq!(wc_bundle.bundler, "oxc");
    assert!(wc_bundle.js.contains("custom/watercolor"));
    let _ = std::fs::remove_dir_all(&work);
}

#[test]
fn portable_gpu_end_to_end_compile_and_metal_preview() {
    let work = scratch("portable-gpu-e2e");
    let root = repo_root();
    let wc_dir = root.join("examples/paperclip/engines/watercolor-sim");
    let out_bundle = work.join("watercolor.dotwork");

    // 1. Compile custom portable-gpu engine directory -> self-contained .dotwork bundle.
    let (code, receipt, stderr) = run_json(
        &[
            "compile",
            wc_dir.to_str().unwrap(),
            "--out",
            out_bundle.to_str().unwrap(),
            "--receipt",
        ],
        Some(&root),
    );
    assert_eq!(code, 0, "dotwork compile failed:\nstderr: {stderr}");
    assert!(out_bundle.is_file());
    assert_eq!(receipt["ok"], json!(true));
    assert_eq!(receipt["runtimeClass"], json!("portable-gpu"));

    let bundle_json: Value =
        serde_json::from_str(&std::fs::read_to_string(&out_bundle).unwrap()).unwrap();
    assert_eq!(bundle_json["runtimeClass"], json!("portable-gpu"));
    assert_eq!(bundle_json["portableGpu"]["passes"].as_array().unwrap().len(), 2);
    assert_eq!(bundle_json["scripts"][0]["role"], json!("gpu-engine"));

    // 2. On macOS with Metal, render 60 real frames via `dotwork preview --metal --headless`
    //    AND verify 60-frame Metal vs wgpu pixel parity on `currents.dotwork`!
    #[cfg(target_os = "macos")]
    {
        let out_png = work.join("watercolor-metal.png");
        let (pcode, pjson, pstderr) = run_json(
            &[
                "preview",
                out_bundle.to_str().unwrap(),
                "--metal",
                "--headless",
                "--width",
                "64",
                "--height",
                "64",
                "--frames",
                "60",
                "--out",
                out_png.to_str().unwrap(),
                "--json",
            ],
            Some(&root),
        );
        assert_eq!(pcode, 0, "dotwork preview --metal failed:\nstderr: {pstderr}");
        assert_eq!(pjson["ok"], json!(true));
        let png_bytes = std::fs::read(&out_png).expect("read metal png");
        assert!(png_bytes.starts_with(&[0x89, b'P', b'N', b'G']), "must emit valid PNG");
        assert!(png_bytes.len() > 200, "rendered metal PNG should be non-empty");

        let currents = root.join("libs/swift/Tests/DotworkPlayerTests/Resources/currents.dotwork");
        let (dcode, diff_json, dstderr) = run_json(
            &[
                "preview",
                currents.to_str().unwrap(),
                "--diff",
                "--width",
                "64",
                "--height",
                "64",
                "--frames",
                "60",
                "--json",
            ],
            Some(&root),
        );
        assert_eq!(dcode, 0, "dotwork preview --diff 60 frames failed:\nstderr: {dstderr}");
        assert_eq!(diff_json["ok"], json!(true));
        assert!(diff_json["pctWithin1"].as_f64().unwrap() >= 99.9);
        assert!(diff_json["maxChannelDelta"].as_u64().unwrap() <= 2);
    }

    let _ = std::fs::remove_dir_all(&work);
}

#[test]
fn dotwork_build_package_emits_esm_js_dts_css_and_validates_exports() {
    let work = scratch("build-package-publisher");
    let pc_forms = work.join("pc/forms");
    std::fs::create_dir_all(&pc_forms).unwrap();

    std::fs::write(
        work.join("dotwork.toml"),
        r#"[paperclip.package]
name = "@acme/kit"
dir = "pc"
token_prefix = "acme"
out_dir = "dist/pc"
"#,
    )
    .unwrap();
    // Missing `./dist/pc/*` export initially -> should surface actionable warning!
    std::fs::write(
        work.join("package.json"),
        r#"{
  "name": "@acme/kit",
  "version": "1.0.0",
  "exports": {
    ".": "./dist/index.js"
  }
}"#,
    )
    .unwrap();
    std::fs::write(
        work.join("pc/tokens.pc"),
        r#"target html
public token accent #2563eb
public type FieldSize = "sm" | "md"
"#,
    )
    .unwrap();
    std::fs::write(
        pc_forms.join("input.pc"),
        r#"target html
import "../tokens.pc" as tokens

public component TextInput {
  prop size?: tokens.FieldSize
  prop placeholder: string = "Type..."
  render input root(placeholder: placeholder) {
    style {
      borderColor: tokens.accent
    }
  }
}
"#,
    )
    .unwrap();

    // 1. Run `dotwork build --package --json`
    let (code, res, stderr) =
        run_json(&["build", "--package", "--json", work.to_str().unwrap()], None);
    assert_eq!(code, 0, "stderr: {stderr}\nres: {res}");
    assert_eq!(res["ok"], json!(true));
    assert_eq!(res["packageMode"], json!(true));
    assert_eq!(res["outDir"], json!("dist/pc"));

    // Actionable exports warning surfaced because `./dist/pc/*` wasn't exported yet
    let warnings = res["warnings"].as_array().expect("warnings array");
    assert!(
        warnings
            .iter()
            .any(|w| w.as_str().unwrap_or("").contains("./dist/pc/")),
        "expected exports warning for missing ./dist/pc/*, got: {warnings:?}"
    );

    // 2. Verify emitted `.pc.js`, `.pc.d.ts`, `.pc.css` under `dist/pc/`
    let input_js = std::fs::read_to_string(work.join("dist/pc/forms/input.pc.js"))
        .expect("read dist/pc/forms/input.pc.js");
    let input_dts = std::fs::read_to_string(work.join("dist/pc/forms/input.pc.d.ts"))
        .expect("read dist/pc/forms/input.pc.d.ts");
    let input_css = std::fs::read_to_string(work.join("dist/pc/forms/input.pc.css"))
        .expect("read dist/pc/forms/input.pc.css");
    let tokens_css = std::fs::read_to_string(work.join("dist/pc/tokens.pc.css"))
        .expect("read dist/pc/tokens.pc.css");

    assert!(
        input_js.contains("React.createElement"),
        "emitted .pc.js must be transpiled JS (no raw JSX):\n{input_js}"
    );
    assert!(
        !input_js.contains("export type "),
        "emitted .pc.js must strip TypeScript types:\n{input_js}"
    );
    assert!(
        input_js.contains("\"./input.pc.css\""),
        "emitted .pc.js must import sibling CSS:\n{input_js}"
    );
    assert!(
        input_dts.contains("import type * as tokens from \"../tokens.pc.js\";"),
        "emitted .pc.d.ts must reference relative .pc.js module:\n{input_dts}"
    );
    assert!(
        input_css.contains("var(--acme-accent"),
        "package token_prefix must be respected:\n{input_css}"
    );
    assert!(
        tokens_css.contains("--acme-accent: #2563eb;"),
        "tokens.pc.css must declare --acme-accent:\n{tokens_css}"
    );

    // 3. Add `"./dist/pc/*": "./dist/pc/*"` to package.json#exports and run `--package --check`
    std::fs::write(
        work.join("package.json"),
        r#"{
  "name": "@acme/kit",
  "version": "1.0.0",
  "exports": {
    ".": "./dist/index.js",
    "./dist/pc/*": "./dist/pc/*"
  }
}"#,
    )
    .unwrap();
    let (code2, res2, stderr2) = run_json(
        &[
            "build",
            "--package",
            "--check",
            "--json",
            work.to_str().unwrap(),
        ],
        None,
    );
    assert_eq!(code2, 0, "stderr: {stderr2}\nres: {res2}");
    assert_eq!(res2["ok"], json!(true));
    assert!(
        res2["warnings"].as_array().unwrap().is_empty(),
        "expected zero exports warnings once ./dist/pc/* is exported: {}",
        res2["warnings"]
    );

    let _ = std::fs::remove_dir_all(&work);
}

#[test]
fn dotwork_project_and_apply_three_way_merges_concurrent_edits_and_refuses_conflicts() {
    let work = scratch("lens-three-way-cli");
    let pc_dir = work.join("pc");
    std::fs::create_dir_all(&pc_dir).unwrap();
    std::fs::write(work.join("dotwork.toml"), "[paperclip]\ndirs = [\"pc\"]\n").unwrap();
    let card_pc = pc_dir.join("hero.pc");
    let base_src = r#"target html

public component HeroCard {
  render div root {
    style {
      display: flex
      flexDirection: column
      gap: 16px
      padding: 24px
      background: #0f172a
    }
    h1 title {
      style {
        fontSize: 28px
        color: #f8fafc
      }
      text "Hello"
    }
    button cta(type: "button") {
      style {
        padding: 12px 20px
        background: #334155
        color: #ffffff
      }
      text "Launch"
    }
  }
}
"#;
    std::fs::write(&card_pc, base_src).unwrap();

    // 1. External agent runs `dotwork project pc/hero.pc --out lens.tw.html --json`
    //    -> embeds `base-hash` AND caches `.dotwork/lens-bases/<hash>.pc` automatically!
    let lens_html_path = work.join("lens.tw.html");
    let (p_code, p_val, p_err) = run_json(
        &[
            "project",
            "pc/hero.pc",
            "--out",
            lens_html_path.to_str().unwrap(),
            "--json",
        ],
        Some(&work),
    );
    assert_eq!(p_code, 0, "stderr: {p_err}\nval: {p_val}");
    assert_eq!(p_val["ok"], json!(true));
    let base_hash = p_val["baseHash"].as_str().expect("baseHash");
    assert_eq!(base_hash.len(), 16);
    assert!(work
        .join(".dotwork")
        .join("lens-bases")
        .join(format!("{base_hash}.pc"))
        .is_file());

    // 2. Concurrent teammate edits `pc/hero.pc` on disk (changes title color to #38bdf8 + adds badge)
    let concurrent_src = base_src
        .replace("color: #f8fafc", "color: #38bdf8")
        .replace(
            "    h1 title {",
            "    span badge {\n      text \"LIVE\"\n    }\n    h1 title {",
        );
    std::fs::write(&card_pc, &concurrent_src).unwrap();

    // 3. External agent edits ONLY CTA background in its V0 HTML and runs `dotwork apply`
    let lens_html = std::fs::read_to_string(&lens_html_path).unwrap();
    let edited_disjoint = work.join("lens-disjoint.tw.html");
    std::fs::write(
        &edited_disjoint,
        lens_html.replace("bg-[#334155]", "bg-[#6366f1]"),
    )
    .unwrap();

    let (a_code, a_val, a_err) = run_json(
        &[
            "apply",
            "pc/hero.pc",
            "--from",
            edited_disjoint.to_str().unwrap(),
            "--json",
        ],
        Some(&work),
    );
    assert_eq!(a_code, 0, "stderr: {a_err}\nval: {a_val}");
    assert_eq!(a_val["ok"], json!(true));
    assert_eq!(a_val["mergedThreeWay"], json!(true));
    assert!(a_val["conflicts"].as_array().unwrap().is_empty());
    let merged_disk = std::fs::read_to_string(&card_pc).unwrap();
    assert!(merged_disk.contains("LIVE"), "teammate badge lost:\n{merged_disk}");
    assert!(merged_disk.contains("#38bdf8"), "teammate title color lost:\n{merged_disk}");
    assert!(merged_disk.contains("#6366f1"), "agent CTA color lost:\n{merged_disk}");

    // 4. True same-property conflict: teammate changed title color -> #38bdf8,
    //    agent ALSO changed title color -> #ef4444 from V0 -> `dotwork apply` MUST REFUSE to clobber!
    let edited_conflict = work.join("lens-conflict.tw.html");
    std::fs::write(
        &edited_conflict,
        lens_html.replace("text-[#f8fafc]", "text-[#ef4444]"),
    )
    .unwrap();
    let (c_code, c_val, _c_err) = run_json(
        &[
            "apply",
            "pc/hero.pc",
            "--from",
            edited_conflict.to_str().unwrap(),
            "--json",
        ],
        Some(&work),
    );
    assert_ne!(c_code, 0, "true conflict must exit non-zero: {c_val}");
    assert_eq!(c_val["ok"], json!(false));
    assert!(
        !c_val["conflicts"].as_array().unwrap().is_empty(),
        "expected structured conflict list: {c_val}"
    );
    let untouched = std::fs::read_to_string(&card_pc).unwrap();
    assert!(untouched.contains("#38bdf8") && !untouched.contains("#ef4444"));

    let _ = std::fs::remove_dir_all(&work);
}

#[test]
fn dotwork_check_targets_detects_contract_drift_and_passes_complete_multi_target_kit() {
    let work = scratch("check-targets-gate");
    std::fs::create_dir_all(work.join("pc/web")).unwrap();
    std::fs::create_dir_all(work.join("pc/ios")).unwrap();
    std::fs::create_dir_all(work.join("pc/android")).unwrap();

    std::fs::write(
        work.join("dotwork.toml"),
        r#"
[paperclip]
dirs = ["pc"]

[[paperclip.targets]]
name = "html"
emit = ["react.tsx", "css"]

[[paperclip.targets]]
name = "swiftui"
emit = ["swiftui"]

[[paperclip.targets]]
name = "compose"
emit = ["compose"]
"#,
    )
    .unwrap();

    std::fs::write(
        work.join("pc/contracts.pc"),
        "public type PillProps = {\n  label: string\n}\n",
    )
    .unwrap();
    std::fs::write(
        work.join("pc/tokens.pc"),
        "public token star = icon(sf: \"star.fill\")\n",
    )
    .unwrap();
    std::fs::write(
        work.join("pc/web/pill.pc"),
        "target html\nimport \"../contracts.pc\" as api\npublic component Pill implements api.PillProps {\n  prop label: string = \"New\"\n  variant tone = neutral | accent\n  render span root { text label }\n}\n",
    )
    .unwrap();
    std::fs::write(
        work.join("pc/ios/pill.pc"),
        "target swiftui\nimport \"../contracts.pc\" as api\npublic component Pill implements api.PillProps {\n  prop label: string = \"New\"\n  variant tone = neutral | accent\n  render Text root { text label }\n}\n",
    )
    .unwrap();

    // 1. Missing `compose` implementation + missing `material:` icon key -> MUST fail non-zero!
    let (code_bad, res_bad, err_bad) = run_json(&["check", "--targets"], Some(&work));
    assert_ne!(code_bad, 0, "expected drift failure, stderr: {err_bad}\nres: {res_bad}");
    assert_eq!(res_bad["ok"], json!(false));
    let diagnostics = res_bad["diagnostics"].as_array().expect("diagnostics array");
    assert!(
        diagnostics.iter().any(|d| d["code"] == "pc.target.missing_implementation" && d["line"].as_u64().unwrap_or(0) >= 1),
        "expected missing compose impl diagnostic with real line span: {res_bad}"
    );
    assert!(
        diagnostics.iter().any(|d| d["code"] == "pc.target.missing_material_icon" && d["line"] == json!(1)),
        "expected missing material icon diagnostic with line 1: {res_bad}"
    );

    // 2. Add `material:` icon key + Compose implementation -> MUST pass with exit 0!
    std::fs::write(
        work.join("pc/tokens.pc"),
        "public token star = icon(sf: \"star.fill\", material: \"star\", lucide: \"star\")\n",
    )
    .unwrap();
    std::fs::write(
        work.join("pc/android/pill.pc"),
        "target compose\nimport \"../contracts.pc\" as api\npublic component Pill implements api.PillProps {\n  prop label: string = \"New\"\n  variant tone = neutral | accent\n  render Text root { text label }\n}\n",
    )
    .unwrap();

    let (code_ok, res_ok, err_ok) = run_json(&["check", "--targets"], Some(&work));
    assert_eq!(code_ok, 0, "stderr: {err_ok}\nres: {res_ok}");
    assert_eq!(res_ok["ok"], json!(true));
    assert_eq!(res_ok["errorCount"], json!(0));
    assert_eq!(res_ok["contracts"][0]["contractName"], json!("PillProps"));
    assert_eq!(res_ok["contracts"][0]["targets"]["html"]["kind"], json!("implemented"));
    assert_eq!(res_ok["contracts"][0]["targets"]["swiftui"]["kind"], json!("implemented"));
    assert_eq!(res_ok["contracts"][0]["targets"]["compose"]["kind"], json!("implemented"));

    let _ = std::fs::remove_dir_all(&work);
}

#[test]
fn terrain_g_offline_stdio_13_tool_torture_suite() {
    let work = scratch("mcp-torture-offline");
    std::fs::create_dir_all(work.join("pc")).unwrap();
    std::fs::write(
        work.join("dotwork.toml"),
        "[paperclip]\ndirs = [\"pc\"]\n",
    )
    .unwrap();

    let mut child = Command::new(bin())
        .args(["mcp", "--standalone", "--worktree", work.to_str().unwrap()])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn standalone dotwork mcp");
    let mut stdin = child.stdin.take().unwrap();
    let stdout = child.stdout.take().unwrap();
    let mut reader = BufReader::new(stdout);

    let mut call = |id: u64, name: &str, arguments: Value| -> Value {
        let req = json!({
            "jsonrpc": "2.0",
            "id": id,
            "method": "tools/call",
            "params": { "name": name, "arguments": arguments }
        });
        writeln!(stdin, "{}", serde_json::to_string(&req).unwrap()).unwrap();
        stdin.flush().unwrap();
        let mut line = String::new();
        reader.read_line(&mut line).unwrap();
        serde_json::from_str(&line).expect("json-rpc response")
    };

    // 1. Offline dotwork_apply_slices merges themeTokens into tokens.pc AND writes .pc slice!
    let slice_res = call(
        1,
        "dotwork_apply_slices",
        json!({
            "file": "pc/card.pc",
            "target": "html",
            "themeTokens": { "surface": "#0f172a", "ink": "#f8fafc" },
            "slices": [{
                "name": "HeroCard",
                "format": "pc",
                "frame": [40, 40, 360, 200],
                "source": "public component HeroCard {\n  render article root {\n    style {\n      background: #0f172a\n      color: #f8fafc\n      padding: 16px\n      transition: transform 200ms ease\n    }\n    h2 title { text \"Alpha\" }\n  }\n}"
            }]
        }),
    );
    assert_eq!(slice_res["result"]["isError"], json!(false), "{slice_res}");
    assert!(work.join("pc/tokens.pc").is_file(), "themeTokens must create pc/tokens.pc offline");
    let tok_text = std::fs::read_to_string(work.join("pc/tokens.pc")).unwrap();
    assert!(tok_text.contains("public token surface"));

    // 2. Lossless offline HTML lens round-trip: dotwork_project_html -> edit -> dotwork_apply_slices(format: "html")
    let proj_res = call(
        2,
        "dotwork_project_html",
        json!({ "path": "pc/card.pc", "component": "HeroCard" }),
    );
    assert_eq!(proj_res["result"]["isError"], json!(false), "{proj_res}");
    let proj_json: Value = serde_json::from_str(proj_res["result"]["content"][0]["text"].as_str().unwrap()).unwrap();
    let edited_html = proj_json["html"].as_str().unwrap().replace("Alpha", "Omega");
    let apply_html = call(
        3,
        "dotwork_apply_slices",
        json!({
            "file": "pc/card.pc",
            "slices": [{ "name": "HeroCard", "format": "html", "source": edited_html }]
        }),
    );
    assert_eq!(apply_html["result"]["isError"], json!(false), "{apply_html}");
    let card_pc = std::fs::read_to_string(work.join("pc/card.pc")).unwrap();
    assert!(card_pc.contains("Omega"), "HTML lens edit lost:\n{card_pc}");
    assert!(card_pc.contains("@frame(x: 40, y: 40, width: 360, height: 200)"), "@frame lost offline:\n{card_pc}");
    assert!(card_pc.contains("transition:"), "transition lost offline:\n{card_pc}");

    // 3. Offline cross-file dotwork_refactor (renameComponent updates both pc/card.pc and pc/app.pc!)
    std::fs::write(
        work.join("pc/app.pc"),
        "target html\nimport \"./card.pc\" as c\npublic component App {\n  render div page {\n    c.HeroCard {}\n  }\n}\n",
    )
    .unwrap();
    let ref_res = call(
        4,
        "dotwork_refactor",
        json!({
            "op": "renameComponent",
            "file": "pc/card.pc",
            "oldName": "HeroCard",
            "newName": "FeatureCard"
        }),
    );
    assert_eq!(ref_res["result"]["isError"], json!(false), "{ref_res}");
    assert!(std::fs::read_to_string(work.join("pc/card.pc")).unwrap().contains("FeatureCard"));
    assert!(std::fs::read_to_string(work.join("pc/app.pc")).unwrap().contains("c.FeatureCard"));

    // 4. Offline 2-strike StallBreaker + computeHeal via dotwork_verify
    let broken_src = "target html\nimport \"./tokens.pc\" as t\npublic component Broken {\n  render div root {\n    style { background: t.surfce; color: t.ink }\n    text \"x\"\n  }\n}\n";
    let v1: Value = serde_json::from_str(
        call(5, "dotwork_verify", json!({ "path": "pc/broken.pc", "source": broken_src }))["result"]["content"][0]["text"].as_str().unwrap(),
    )
    .unwrap();
    assert_eq!(v1["valid"], json!(false));
    assert!(v1.get("stallDirective").is_none());
    let v2: Value = serde_json::from_str(
        call(6, "dotwork_verify", json!({ "path": "pc/broken.pc", "source": broken_src }))["result"]["content"][0]["text"].as_str().unwrap(),
    )
    .unwrap();
    assert!(v2["stallDirective"].as_str().is_some_and(|s| s.contains("Stall circuit-breaker")));
    let v3: Value = serde_json::from_str(
        call(7, "dotwork_verify", json!({ "path": "pc/broken.pc", "source": broken_src, "computeHeal": true }))["result"]["content"][0]["text"].as_str().unwrap(),
    )
    .unwrap();
    assert_eq!(v3["valid"], json!(true), "{v3}");
    assert_eq!(v3["verificationReceipt"]["valid"], json!(true));

    // 5. Offline dotwork_context, dotwork_kit, dotwork_scaffold_engine, dotwork_import_html
    assert_eq!(call(8, "dotwork_context", json!({ "target": "html" }))["result"]["isError"], json!(false));
    assert_eq!(call(9, "dotwork_kit", json!({ "action": "list" }))["result"]["isError"], json!(false));
    assert_eq!(call(10, "dotwork_scaffold_engine", json!({ "name": "neon-grid", "surface": "2d" }))["result"]["isError"], json!(false));
    assert!(work.join("engines/neon-grid/schema.json").is_file());
    assert_eq!(call(11, "dotwork_import_html", json!({ "html": "<div class=\"p-4\">Hi</div>", "component": "Mini" }))["result"]["isError"], json!(false));

    drop(stdin);
    let _ = child.wait();
    let _ = std::fs::remove_dir_all(&work);
}
