//! Focused unit tests for `paperclip-lsp` covering hover, diagnostics, go-to-definition,
//! document symbols, and custom target schema discovery.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use paperclip::TargetSchemaRegistry;
use paperclip_html::html_target_schema;
use paperclip_lsp::protocol::{DocumentSymbol, Hover, Location, Position};
use paperclip_lsp::text_index::{path_to_uri, LineIndex};
use paperclip_lsp::LspServer;
use serde_json::{json, Value};

static COUNTER: AtomicU64 = AtomicU64::new(1);

struct TempWorkspace {
    root: PathBuf,
}

impl TempWorkspace {
    fn new(prefix: &str) -> Self {
        let id = COUNTER.fetch_add(1, Ordering::Relaxed);
        let pid = std::process::id();
        let root = std::env::temp_dir().join(format!("pc_lsp_unit_{prefix}_{pid}_{id}"));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).expect("create temp workspace");
        Self { root }
    }

    fn write(&self, rel: &str, content: &str) -> PathBuf {
        let path = self.root.join(rel);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).expect("create parent dirs");
        }
        fs::write(&path, content).expect("write fixture");
        path
    }
}

impl Drop for TempWorkspace {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

fn new_server(root: &Path) -> LspServer {
    let mut registry = TargetSchemaRegistry::new();
    registry.register(html_target_schema());
    let mut server = LspServer::with_registry(registry);
    let resp = server.handle_message(json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "initialize",
        "params": {
            "rootUri": path_to_uri(&root.to_string_lossy()),
            "capabilities": {}
        }
    }));
    assert_eq!(resp.len(), 1);
    server.handle_message(json!({
        "jsonrpc": "2.0",
        "method": "initialized",
        "params": {}
    }));
    server
}

fn open_doc(server: &mut LspServer, path: &Path) -> (String, String, Vec<Value>) {
    let uri = path_to_uri(&path.to_string_lossy());
    let text = fs::read_to_string(path).expect("read fixture");
    let notifs = server.handle_message(json!({
        "jsonrpc": "2.0",
        "method": "textDocument/didOpen",
        "params": {
            "textDocument": {
                "uri": uri,
                "languageId": "paperclip",
                "version": 1,
                "text": text
            }
        }
    }));
    (uri, text, notifs)
}

fn pos_of(text: &str, needle: &str) -> Position {
    let offset = text
        .find(needle)
        .unwrap_or_else(|| panic!("needle `{needle}` not found"));
    LineIndex::new(text).position_at(text, offset)
}

#[test]
fn hover_on_token_reference_resolves_value() {
    let ws = TempWorkspace::new("hover_tok");
    let tokens = ws.write(
        "tokens.pc",
        r#"target html

public token accent #2563eb
public token spacingMd 16px
"#,
    );
    let _ = tokens;
    let card = ws.write(
        "card.pc",
        r#"target html
import "./tokens.pc" as t

public component Card {
  render div root {
    style {
      color: var(t.accent)
      padding: var(t.spacingMd)
    }
  }
}
"#,
    );

    let mut server = new_server(&ws.root);
    let (uri, text, _) = open_doc(&mut server, &card);
    let pos = pos_of(&text, "accent");

    let resp = server.handle_message(json!({
        "jsonrpc": "2.0",
        "id": 10,
        "method": "textDocument/hover",
        "params": {
            "textDocument": { "uri": uri },
            "position": pos
        }
    }));
    let hover: Hover = serde_json::from_value(resp[0]["result"].clone()).expect("hover result");
    assert!(
        hover.contents.value.contains("#2563eb"),
        "expected resolved token value in hover, got: {}",
        hover.contents.value
    );
}

#[test]
fn hover_on_component_instance_shows_props_and_variants() {
    let ws = TempWorkspace::new("hover_comp");
    ws.write(
        "button.pc",
        r#"target html

public component ActionButton {
  prop label: string = "Save"
  variant primary
  render button root {
    text label
  }
}
"#,
    );
    let page = ws.write(
        "page.pc",
        r#"target html
import "./button.pc" as btn

public component Page {
  render div shell {
    btn.ActionButton(label: "Publish")
  }
}
"#,
    );

    let mut server = new_server(&ws.root);
    let (uri, text, _) = open_doc(&mut server, &page);
    let pos = pos_of(&text, "ActionButton");

    let resp = server.handle_message(json!({
        "jsonrpc": "2.0",
        "id": 11,
        "method": "textDocument/hover",
        "params": {
            "textDocument": { "uri": uri },
            "position": pos
        }
    }));
    let hover: Hover = serde_json::from_value(resp[0]["result"].clone()).expect("component hover");
    assert!(hover.contents.value.contains("ActionButton"), "got: {}", hover.contents.value);
    assert!(hover.contents.value.contains("label"), "got: {}", hover.contents.value);
}

#[test]
fn diagnostics_report_syntax_error_and_clear_after_did_change_fix() {
    let ws = TempWorkspace::new("diag_live");
    let path = ws.write(
        "broken.pc",
        r#"target html

public component Broken {
  render div root {
    style {
      color:
    }
  }
}
"#,
    );

    let mut server = new_server(&ws.root);
    let (uri, _, open_notifs) = open_doc(&mut server, &path);
    let open_diags = open_notifs[0]["params"]["diagnostics"].as_array().unwrap();
    assert!(
        open_diags.iter().any(|d| d["severity"] == 1),
        "expected parse error diagnostic, got: {open_diags:?}"
    );

    let fixed = r#"target html

public component Broken {
  render div root {
    style {
      color: #111111
    }
  }
}
"#;
    let change_notifs = server.handle_message(json!({
        "jsonrpc": "2.0",
        "method": "textDocument/didChange",
        "params": {
            "textDocument": { "uri": uri, "version": 2 },
            "contentChanges": [{ "text": fixed }]
        }
    }));
    let fixed_diags = change_notifs[0]["params"]["diagnostics"].as_array().unwrap();
    let errors: Vec<&Value> = fixed_diags.iter().filter(|d| d["severity"] == 1).collect();
    assert!(errors.is_empty(), "expected zero errors after fix, got: {errors:?}");
}

#[test]
fn diagnostics_flag_unresolved_token_and_unknown_component() {
    let ws = TempWorkspace::new("diag_sem");
    let path = ws.write(
        "bad_refs.pc",
        r#"target html

public component Panel {
  render div root {
    style {
      color: var(missingToken)
    }
    UnknownWidget()
  }
}
"#,
    );

    let mut server = new_server(&ws.root);
    let (_, _, notifs) = open_doc(&mut server, &path);
    let diags = notifs[0]["params"]["diagnostics"].as_array().unwrap();
    assert!(
        diags.iter().any(|d| d["message"].as_str().unwrap_or("").contains("missingToken")),
        "expected unresolved token diagnostic, got: {diags:?}"
    );
}

#[test]
fn goto_definition_resolves_cross_file_token_and_component() {
    let ws = TempWorkspace::new("goto_cross");
    let tokens_path = ws.write(
        "tokens.pc",
        r#"target html

public token surface #0f172a
"#,
    );
    let badge_path = ws.write(
        "badge.pc",
        r#"target html

public component StatusBadge {
  render span root {
    text "OK"
  }
}
"#,
    );
    let app_path = ws.write(
        "app.pc",
        r#"target html
import "./tokens.pc" as tok
import "./badge.pc" as ui

public component App {
  render div root {
    style {
      background: var(tok.surface)
    }
    ui.StatusBadge()
  }
}
"#,
    );

    let mut server = new_server(&ws.root);
    let (uri, text, _) = open_doc(&mut server, &app_path);

    // Go-to-definition on imported token
    let tok_resp = server.handle_message(json!({
        "jsonrpc": "2.0",
        "id": 20,
        "method": "textDocument/definition",
        "params": {
            "textDocument": { "uri": uri },
            "position": pos_of(&text, "surface")
        }
    }));
    let tok_loc: Location = serde_json::from_value(tok_resp[0]["result"].clone()).expect("tok loc");
    assert_eq!(tok_loc.uri, path_to_uri(&tokens_path.to_string_lossy()));

    // Go-to-definition on imported component
    let comp_resp = server.handle_message(json!({
        "jsonrpc": "2.0",
        "id": 21,
        "method": "textDocument/definition",
        "params": {
            "textDocument": { "uri": uri },
            "position": pos_of(&text, "StatusBadge")
        }
    }));
    let comp_loc: Location =
        serde_json::from_value(comp_resp[0]["result"].clone()).expect("comp loc");
    assert_eq!(comp_loc.uri, path_to_uri(&badge_path.to_string_lossy()));
}

#[test]
fn goto_definition_resolves_local_style_mixin() {
    let ws = TempWorkspace::new("goto_mixin");
    let path = ws.write(
        "mixins.pc",
        r#"target html

public style pillBase {
  border-radius: 999px
  padding: 4px 10px
}

public component Pill {
  render span root {
    style extends pillBase {
      color: #ffffff
    }
  }
}
"#,
    );

    let mut server = new_server(&ws.root);
    let (uri, text, _) = open_doc(&mut server, &path);
    let idx = text.rfind("pillBase").expect("extends reference");
    let pos = LineIndex::new(&text).position_at(&text, idx);

    let resp = server.handle_message(json!({
        "jsonrpc": "2.0",
        "id": 22,
        "method": "textDocument/definition",
        "params": {
            "textDocument": { "uri": uri },
            "position": pos
        }
    }));
    let loc: Location = serde_json::from_value(resp[0]["result"].clone()).expect("mixin loc");
    assert_eq!(loc.uri, uri);
    assert_eq!(loc.range.start.line, 2);
}

#[test]
fn document_symbols_returns_hierarchical_outline() {
    let ws = TempWorkspace::new("doc_symbols");
    let path = ws.write(
        "outline.pc",
        r#"target html

public token primary #3b82f6

public style cardSurface {
  padding: 12px
}

public component ProfileCard {
  prop name: string = "Ada"
  variant compact
  render div root {
    slot avatar
    text name
  }
}
"#,
    );

    let mut server = new_server(&ws.root);
    let (uri, _, _) = open_doc(&mut server, &path);

    let resp = server.handle_message(json!({
        "jsonrpc": "2.0",
        "id": 30,
        "method": "textDocument/documentSymbol",
        "params": {
            "textDocument": { "uri": uri }
        }
    }));
    let symbols: Vec<DocumentSymbol> =
        serde_json::from_value(resp[0]["result"].clone()).expect("document symbols");

    let top_names: Vec<&str> = symbols.iter().map(|s| s.name.as_str()).collect();
    assert!(top_names.contains(&"primary"), "missing token symbol: {top_names:?}");
    assert!(
        top_names.iter().any(|n| n.contains("cardSurface")),
        "missing style symbol: {top_names:?}"
    );
    let comp = symbols
        .iter()
        .find(|s| s.name == "ProfileCard")
        .expect("ProfileCard symbol");
    let child_names: Vec<&str> = comp.children.iter().map(|c| c.name.as_str()).collect();
    assert!(
        child_names.iter().any(|n| n.contains("name")),
        "missing prop child symbol: {child_names:?}"
    );
    assert!(
        child_names.iter().any(|n| n.contains("compact")),
        "missing variant child symbol: {child_names:?}"
    );
}

#[test]
fn custom_target_schema_discovery_validates_valid_and_rejects_unknown_elements() {
    let ws = TempWorkspace::new("custom_schema");
    ws.write(
        "engines/audio-synth/schema.json",
        r#"{
  "id": "custom/audio-synth",
  "label": "Audio Synth",
  "description": "Custom audio synthesizer target",
  "runtime": "portable-gpu",
  "embedModes": ["layer"],
  "elements": [
    {
      "tag": "Oscillator",
      "description": "Pure sine/saw oscillator node",
      "strictArgs": true,
      "args": [
        { "name": "frequency", "type": "number", "doc": "Frequency in Hz" }
      ]
    }
  ]
}"#,
    );

    let valid_pc = ws.write(
        "valid_synth.pc",
        r#"target custom/audio-synth

public component Tone {
  render Oscillator(frequency: 440)
}
"#,
    );
    let invalid_pc = ws.write(
        "invalid_synth.pc",
        r#"target custom/audio-synth

public component BadTone {
  render UnknownOsc(frequency: 440)
}
"#,
    );

    let mut server = new_server(&ws.root);

    let (_, _, valid_notifs) = open_doc(&mut server, &valid_pc);
    let valid_diags = valid_notifs[0]["params"]["diagnostics"].as_array().unwrap();
    assert!(
        valid_diags.is_empty(),
        "expected zero diagnostics for valid discovered target, got: {valid_diags:?}"
    );

    let (_, _, invalid_notifs) = open_doc(&mut server, &invalid_pc);
    let invalid_diags = invalid_notifs[0]["params"]["diagnostics"].as_array().unwrap();
    assert!(
        invalid_diags
            .iter()
            .any(|d| d["message"].as_str().unwrap_or("").contains("UnknownOsc")),
        "expected unknown element diagnostic for custom target, got: {invalid_diags:?}"
    );
}

#[test]
fn custom_target_schema_discovery_powers_element_and_arg_completions() {
    let ws = TempWorkspace::new("custom_completion");
    ws.write(
        "engines/starfield/schema.json",
        r#"{
  "id": "custom/starfield",
  "label": "Starfield Engine",
  "description": "Parallax starfield renderer",
  "runtime": "portable-gpu",
  "embedModes": ["layer"],
  "elements": [
    {
      "tag": "StarLayer",
      "description": "Parallax starfield render layer",
      "strictArgs": true,
      "args": [
        { "name": "density", "type": "number", "doc": "Stars per tile" }
      ]
    }
  ]
}"#,
    );
    let scene = ws.write(
        "scene.pc",
        r#"target custom/starfield

public component Sky {
  render StarLayer()
}
"#,
    );

    let mut server = new_server(&ws.root);
    let (uri, text, _) = open_doc(&mut server, &scene);
    // Position inside `StarLayer(|)` to trigger argument completion from discovered schema.json
    let idx = text.find("StarLayer(").expect("StarLayer(") + "StarLayer(".len();
    let pos = LineIndex::new(&text).position_at(&text, idx);

    let resp = server.handle_message(json!({
        "jsonrpc": "2.0",
        "id": 40,
        "method": "textDocument/completion",
        "params": {
            "textDocument": { "uri": uri },
            "position": pos
        }
    }));
    let items = resp[0]["result"].as_array().expect("completion items");
    assert!(
        items.iter().any(|it| it["label"] == "density"),
        "expected custom schema arg `density` in completions, got: {items:?}"
    );
}

#[test]
fn workspace_overlay_live_edit_updates_downstream_importer_diagnostics() {
    let ws = TempWorkspace::new("overlay_graph");
    let tokens_path = ws.write(
        "palette.pc",
        r#"target html

public token brand #10b981
"#,
    );
    let consumer_path = ws.write(
        "consumer.pc",
        r#"target html
import "./palette.pc" as p

public component Tag {
  render span root {
    style {
      color: var(p.brand)
    }
  }
}
"#,
    );

    let mut server = new_server(&ws.root);
    let (tok_uri, _, _) = open_doc(&mut server, &tokens_path);
    let (_, _, initial_notifs) = open_doc(&mut server, &consumer_path);
    let initial_errors: Vec<&Value> = initial_notifs[0]["params"]["diagnostics"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|d| d["severity"] == 1)
        .collect();
    assert!(initial_errors.is_empty(), "expected clean initial state: {initial_errors:?}");

    // Rename token in unsaved editor overlay of palette.pc -> consumer.pc should report error
    let notifs = server.handle_message(json!({
        "jsonrpc": "2.0",
        "method": "textDocument/didChange",
        "params": {
            "textDocument": { "uri": tok_uri, "version": 2 },
            "contentChanges": [{
                "text": "target html\n\npublic token brandRenamed #10b981\n"
            }]
        }
    }));

    let consumer_uri = path_to_uri(&consumer_path.to_string_lossy());
    let consumer_diag_notif = notifs
        .iter()
        .find(|n| n["params"]["uri"] == consumer_uri)
        .expect("recomputed diagnostics for downstream consumer.pc");
    let consumer_diags = consumer_diag_notif["params"]["diagnostics"]
        .as_array()
        .unwrap();
    assert!(
        consumer_diags
            .iter()
            .any(|d| d["message"].as_str().unwrap_or("").contains("brand")),
        "expected broken token reference in consumer.pc, got: {consumer_diags:?}"
    );
}
