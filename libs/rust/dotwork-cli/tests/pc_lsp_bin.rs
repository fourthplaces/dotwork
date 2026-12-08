use std::fs;
use std::io::{BufReader, BufWriter};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use paperclip_lsp::protocol::{read_message, write_message, DocumentSymbol};
use paperclip_lsp::text_index::path_to_uri;
use serde_json::json;

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(Path::parent)
        .and_then(Path::parent)
        .expect("repo root")
        .to_path_buf()
}

#[test]
fn lifecycle_and_stdio_framing_against_pc_lsp_binary() {
    let bin = env!("CARGO_BIN_EXE_pc-lsp");
    let root = repo_root();
    let card_path = root.join("examples/paperclip/card.pc");
    let card_uri = path_to_uri(&card_path.to_string_lossy());
    let card_text = fs::read_to_string(&card_path).expect("read card.pc");

    let mut child = Command::new(bin)
        .arg("--stdio")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn pc-lsp");

    let mut writer = BufWriter::new(child.stdin.take().unwrap());
    let mut reader = BufReader::new(child.stdout.take().unwrap());

    write_message(
        &mut writer,
        &json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "initialize",
            "params": {
                "rootUri": path_to_uri(&root.to_string_lossy()),
                "capabilities": {}
            }
        }),
    )
    .unwrap();
    let init_msg = read_message(&mut reader).unwrap().expect("init response");
    assert_eq!(init_msg["id"], 1);
    assert_eq!(init_msg["result"]["serverInfo"]["name"], "pc-lsp");
    assert_eq!(init_msg["result"]["capabilities"]["colorProvider"], true);
    assert_eq!(
        init_msg["result"]["capabilities"]["documentFormattingProvider"],
        true
    );

    write_message(
        &mut writer,
        &json!({ "jsonrpc": "2.0", "method": "initialized", "params": {} }),
    )
    .unwrap();
    write_message(
        &mut writer,
        &json!({
            "jsonrpc": "2.0",
            "method": "textDocument/didOpen",
            "params": {
                "textDocument": {
                    "uri": card_uri,
                    "languageId": "paperclip",
                    "version": 1,
                    "text": card_text
                }
            }
        }),
    )
    .unwrap();
    let diag_notif = read_message(&mut reader).unwrap().expect("diagnostics notification");
    assert_eq!(diag_notif["method"], "textDocument/publishDiagnostics");
    assert_eq!(diag_notif["params"]["uri"], card_uri);

    write_message(
        &mut writer,
        &json!({
            "jsonrpc": "2.0",
            "id": 2,
            "method": "textDocument/documentSymbol",
            "params": { "textDocument": { "uri": card_uri } }
        }),
    )
    .unwrap();
    let sym_resp = read_message(&mut reader).unwrap().expect("documentSymbol resp");
    assert_eq!(sym_resp["id"], 2);
    let syms: Vec<DocumentSymbol> = serde_json::from_value(sym_resp["result"].clone()).unwrap();
    assert!(syms.iter().any(|s| s.name == "HeroCard"));

    write_message(
        &mut writer,
        &json!({ "jsonrpc": "2.0", "id": 3, "method": "shutdown", "params": null }),
    )
    .unwrap();
    let shutdown_resp = read_message(&mut reader).unwrap().expect("shutdown resp");
    assert_eq!(shutdown_resp["id"], 3);
    assert!(shutdown_resp["result"].is_null());

    write_message(
        &mut writer,
        &json!({ "jsonrpc": "2.0", "method": "exit", "params": null }),
    )
    .unwrap();
    drop(writer);

    let status = child.wait().expect("wait pc-lsp");
    assert!(status.success(), "expected exit 0, got {status:?}");
}
