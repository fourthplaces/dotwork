use std::fs;
use std::path::{Path, PathBuf};

use paperclip::TargetSchemaRegistry;
use paperclip_html::html_target_schema;
use paperclip_lsp::protocol::{
    CodeLens, ColorInformation, ColorPresentation, CompletionItem, DocumentSymbol, Hover, Location,
    LspColor, Position, PrepareRenameResponse, TextEdit, WorkspaceEdit,
};
use paperclip_lsp::text_index::{path_to_uri, uri_to_path, LineIndex};
use paperclip_lsp::LspServer;
use serde_json::{json, Value};

fn new_test_server() -> LspServer {
    let mut registry = TargetSchemaRegistry::new();
    registry.register(html_target_schema());
    LspServer::with_registry(registry)
}

fn repo_root() -> PathBuf {
    // CARGO_MANIFEST_DIR = `<repo>/libs/rust/paperclip-lsp`
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(Path::parent)
        .and_then(Path::parent)
        .expect("repo root")
        .to_path_buf()
}

fn find_pos(text: &str, needle: &str) -> Position {
    let idx = text
        .find(needle)
        .unwrap_or_else(|| panic!("needle `{needle}` not found in source"));
    LineIndex::new(text).position_at(text, idx)
}

fn find_pos_nth(text: &str, needle: &str, nth: usize) -> Position {
    let mut start = 0usize;
    for i in 0..=nth {
        let rel = text[start..]
            .find(needle)
            .unwrap_or_else(|| panic!("needle `{needle}` occurrence #{i} not found"));
        let abs = start + rel;
        if i == nth {
            return LineIndex::new(text).position_at(text, abs);
        }
        start = abs + needle.len();
    }
    unreachable!()
}

fn init_server(server: &mut LspServer, root: &Path) {
    let init_resp = server.handle_message(json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "initialize",
        "params": {
            "rootUri": path_to_uri(&root.to_string_lossy()),
            "capabilities": {}
        }
    }));
    assert_eq!(init_resp.len(), 1);
    assert!(init_resp[0]["result"]["capabilities"]["hoverProvider"] == true);
    server.handle_message(json!({
        "jsonrpc": "2.0",
        "method": "initialized",
        "params": {}
    }));
}

fn open_file(server: &mut LspServer, path: &Path) -> (String, String, Vec<Value>) {
    let uri = path_to_uri(&path.to_string_lossy());
    let text = fs::read_to_string(path)
        .unwrap_or_else(|e| panic!("failed to read {}: {e}", path.display()));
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

fn apply_edits(original: &str, edits: &[TextEdit]) -> String {
    let idx = LineIndex::new(original);
    let mut byte_edits: Vec<(usize, usize, &str)> = edits
        .iter()
        .map(|e| {
            (
                idx.offset_at(original, e.range.start),
                idx.offset_at(original, e.range.end),
                e.new_text.as_str(),
            )
        })
        .collect();
    byte_edits.sort_by(|a, b| b.0.cmp(&a.0));
    let mut out = original.to_string();
    for (s, e, rep) in byte_edits {
        out.replace_range(s..e, rep);
    }
    out
}

#[test]
fn discovers_project_local_engine_schemas_without_dotwork_dependency() {
    let tmp = std::env::temp_dir().join("pc_lsp_dynamic_engine_schema_test");
    let _ = fs::remove_dir_all(&tmp);
    let engine_dir = tmp.join("engines/watercolor-sim");
    fs::create_dir_all(&engine_dir).unwrap();
    fs::write(
        engine_dir.join("schema.json"),
        r#"{
  "target": "custom/watercolor-sim",
  "runtimeKind": "portable_gpu",
  "embedModes": ["layer", "texture"],
  "elements": [
    {
      "name": "WatercolorCanvas",
      "doc": "Fluid watercolor simulation surface",
      "args": [
        { "name": "wetness", "type": "number", "doc": "Wetness 0..1" },
        { "name": "pigment", "type": "color", "doc": "Base pigment color" }
      ],
      "children": "none"
    }
  ]
}"#,
    )
    .unwrap();

    let pc_path = tmp.join("painting.pc");
    fs::write(
        &pc_path,
        r#"target custom/watercolor-sim

public component Study {
  render WatercolorCanvas(wetness: 0.75, pigment: #204080)
}
"#,
    )
    .unwrap();

    let mut server = new_test_server();
    init_server(&mut server, &tmp);
    let (_uri, _text, notifs) = open_file(&mut server, &pc_path);
    let diags = notifs[0]["params"]["diagnostics"].as_array().unwrap();
    let errors: Vec<&Value> = diags.iter().filter(|d| d["severity"] == 1).collect();
    assert!(
        errors.is_empty(),
        "expected zero errors for discovered engine target, got: {errors:?}"
    );
    let _ = fs::remove_dir_all(&tmp);
}

#[test]
fn diagnostics_parse_and_semantic_live_overlay() {
    let root = repo_root();
    let mut server = new_test_server();
    init_server(&mut server, &root);

    // Valid real files should have zero errors
    let card_path = root.join("examples/paperclip/card.pc");
    let (card_uri, card_text, notifs) = open_file(&mut server, &card_path);
    let card_diags = notifs[0]["params"]["diagnostics"].as_array().unwrap();
    let card_errors: Vec<&Value> = card_diags
        .iter()
        .filter(|d| d["severity"] == 1)
        .collect();
    assert!(
        card_errors.is_empty(),
        "expected zero errors on card.pc, got: {card_errors:?}"
    );

    let prim_path = root.join("libs/ui/src/studio-ui.dotproj/pc/primitives.pc");
    let (_, _, prim_notifs) = open_file(&mut server, &prim_path);
    let prim_diags = prim_notifs[0]["params"]["diagnostics"].as_array().unwrap();
    let prim_errors: Vec<&Value> = prim_diags.iter().filter(|d| d["severity"] == 1).collect();
    assert!(
        prim_errors.is_empty(),
        "expected zero errors on primitives.pc, got: {prim_errors:?}"
    );

    // Syntax error via didChange
    let broken_syntax = format!("{card_text}\npublic component Broken {{\n  render div {{\n");
    let notifs = server.handle_message(json!({
        "jsonrpc": "2.0",
        "method": "textDocument/didChange",
        "params": {
            "textDocument": { "uri": card_uri, "version": 2 },
            "contentChanges": [{ "text": broken_syntax }]
        }
    }));
    let card_pub = notifs
        .iter()
        .find(|n| n["params"]["uri"] == card_uri)
        .unwrap();
    let syntax_diags = card_pub["params"]["diagnostics"].as_array().unwrap();
    assert!(
        syntax_diags
            .iter()
            .any(|d| d["code"] == "pc.syntax_error" && d["severity"] == 1),
        "expected pc.syntax_error, got: {syntax_diags:?}"
    );

    // Multi-file semantic error: undefined token `midnight.nonExistentGlow`
    let bad_tok_src = card_text.replace("var(midnight.hot2)", "var(midnight.nonExistentGlow)");
    let notifs = server.handle_message(json!({
        "jsonrpc": "2.0",
        "method": "textDocument/didChange",
        "params": {
            "textDocument": { "uri": card_uri, "version": 3 },
            "contentChanges": [{ "text": bad_tok_src }]
        }
    }));
    let card_pub = notifs
        .iter()
        .find(|n| n["params"]["uri"] == card_uri)
        .unwrap();
    let sem_diags = card_pub["params"]["diagnostics"].as_array().unwrap();
    assert!(
        sem_diags
            .iter()
            .any(|d| d["severity"] == 1 && d["message"].as_str().unwrap_or("").contains("nonExistentGlow")),
        "expected semantic error for undefined token, got: {sem_diags:?}"
    );

    // Unsaved overlay edit in midnight.pc defining `nonExistentGlow` immediately resolves the error in card.pc!
    let midnight_path = root.join("examples/paperclip/themes/midnight.pc");
    let (midnight_uri, midnight_text, _) = open_file(&mut server, &midnight_path);
    let updated_midnight = format!("{midnight_text}\npublic token nonExistentGlow = #00ffaa\n");
    let notifs = server.handle_message(json!({
        "jsonrpc": "2.0",
        "method": "textDocument/didChange",
        "params": {
            "textDocument": { "uri": midnight_uri, "version": 2 },
            "contentChanges": [{ "text": updated_midnight }]
        }
    }));
    let card_pub = notifs
        .iter()
        .find(|n| n["params"]["uri"] == card_uri)
        .unwrap();
    let resolved_errors: Vec<&Value> = card_pub["params"]["diagnostics"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|d| d["severity"] == 1)
        .collect();
    assert!(
        resolved_errors.is_empty(),
        "expected error to clear after unsaved overlay edit in midnight.pc, got: {resolved_errors:?}"
    );

    // didClose clears diagnostics
    let close_notifs = server.handle_message(json!({
        "jsonrpc": "2.0",
        "method": "textDocument/didClose",
        "params": { "textDocument": { "uri": card_uri } }
    }));
    assert_eq!(close_notifs[0]["params"]["diagnostics"], json!([]));
}

#[test]
fn completions_tokens_mixins_props_variants_and_css() {
    let root = repo_root();
    let mut server = new_test_server();
    init_server(&mut server, &root);

    let card_path = root.join("examples/paperclip/card.pc");
    let (card_uri, card_text, _) = open_file(&mut server, &card_path);

    // 1. Token completions inside `var(midnight.`
    let edited_var = card_text.replace("border-color: var(midnight.hot2)", "border-color: var(midnight.");
    server.handle_message(json!({
        "jsonrpc": "2.0",
        "method": "textDocument/didChange",
        "params": {
            "textDocument": { "uri": card_uri, "version": 2 },
            "contentChanges": [{ "text": edited_var }]
        }
    }));
    let pos = {
        let mut p = find_pos(&edited_var, "var(midnight.");
        p.character += "var(midnight.".len() as u32;
        p
    };
    let resp = server.handle_message(json!({
        "jsonrpc": "2.0",
        "id": 10,
        "method": "textDocument/completion",
        "params": { "textDocument": { "uri": card_uri }, "position": pos }
    }));
    let items: Vec<CompletionItem> = serde_json::from_value(resp[0]["result"].clone()).unwrap();
    assert!(items.iter().any(|i| i.label == "hot2" && i.kind == 16));
    assert!(items.iter().any(|i| i.label == "ink" && i.detail.as_deref() == Some("#c9a3ea")));
    assert!(items.iter().any(|i| i.label == "cyan"));

    // 2. Style mixin completions after `style extends web.`
    let edited_ext = card_text.replace("style extends web.panelSurface {", "style extends web.");
    server.handle_message(json!({
        "jsonrpc": "2.0",
        "method": "textDocument/didChange",
        "params": {
            "textDocument": { "uri": card_uri, "version": 3 },
            "contentChanges": [{ "text": edited_ext }]
        }
    }));
    let pos = {
        let mut p = find_pos(&edited_ext, "style extends web.");
        p.character += "style extends web.".len() as u32;
        p
    };
    let resp = server.handle_message(json!({
        "jsonrpc": "2.0",
        "id": 11,
        "method": "textDocument/completion",
        "params": { "textDocument": { "uri": card_uri }, "position": pos }
    }));
    let items: Vec<CompletionItem> = serde_json::from_value(resp[0]["result"].clone()).unwrap();
    assert!(items.iter().any(|i| i.label == "panelSurface"));
    assert!(items.iter().any(|i| i.label == "monoCaption"));

    // 3. Component prop & variant completions inside `HeroCard(`
    let edited_call = card_text.replace(
        "HeroCard(title: \"Currents — Paperclip\", subtitle: \"Multi-Target\", primary: true)",
        "HeroCard(",
    );
    server.handle_message(json!({
        "jsonrpc": "2.0",
        "method": "textDocument/didChange",
        "params": {
            "textDocument": { "uri": card_uri, "version": 4 },
            "contentChanges": [{ "text": edited_call }]
        }
    }));
    let pos = {
        let mut p = find_pos(&edited_call, "HeroCard(");
        p.character += "HeroCard(".len() as u32;
        p
    };
    let resp = server.handle_message(json!({
        "jsonrpc": "2.0",
        "id": 12,
        "method": "textDocument/completion",
        "params": { "textDocument": { "uri": card_uri }, "position": pos }
    }));
    let items: Vec<CompletionItem> = serde_json::from_value(resp[0]["result"].clone()).unwrap();
    assert!(items.iter().any(|i| i.label == "title"));
    assert!(items.iter().any(|i| i.label == "subtitle"));
    assert!(items.iter().any(|i| i.label == "primary"));
    assert!(items.iter().any(|i| i.label == "stirred"));

    // 4. Variant completions inside `style variant `
    let edited_var_sel = card_text.replace("style variant narrow {", "style variant ");
    server.handle_message(json!({
        "jsonrpc": "2.0",
        "method": "textDocument/didChange",
        "params": {
            "textDocument": { "uri": card_uri, "version": 5 },
            "contentChanges": [{ "text": edited_var_sel }]
        }
    }));
    let pos = {
        let mut p = find_pos(&edited_var_sel, "style variant \n");
        p.character += "style variant ".len() as u32;
        p
    };
    let resp = server.handle_message(json!({
        "jsonrpc": "2.0",
        "id": 13,
        "method": "textDocument/completion",
        "params": { "textDocument": { "uri": card_uri }, "position": pos }
    }));
    let items: Vec<CompletionItem> = serde_json::from_value(resp[0]["result"].clone()).unwrap();
    assert!(items.iter().any(|i| i.label == "primary"));
    assert!(items.iter().any(|i| i.label == "narrow"));
    assert!(items.iter().any(|i| i.label == "stirred"));

    // 5. CSS property completions inside `style {`
    let edited_css = card_text.replace("      gap: 16px", "      ");
    server.handle_message(json!({
        "jsonrpc": "2.0",
        "method": "textDocument/didChange",
        "params": {
            "textDocument": { "uri": card_uri, "version": 6 },
            "contentChanges": [{ "text": edited_css }]
        }
    }));
    let pos = {
        let p = find_pos(&edited_css, "      \n      padding: 20px 24px");
        Position {
            line: p.line,
            character: 6,
        }
    };
    let resp = server.handle_message(json!({
        "jsonrpc": "2.0",
        "id": 14,
        "method": "textDocument/completion",
        "params": { "textDocument": { "uri": card_uri }, "position": pos }
    }));
    let items: Vec<CompletionItem> = serde_json::from_value(resp[0]["result"].clone()).unwrap();
    assert!(items.iter().any(|i| i.label == "display"));
    assert!(items.iter().any(|i| i.label == "border-color"));
    assert!(items.iter().any(|i| i.label == "padding"));
}

#[test]
fn document_colors_and_presentations_for_hex_rgba_and_tokens() {
    let root = repo_root();
    let mut server = new_test_server();
    init_server(&mut server, &root);

    // 1. Hex literals in midnight.pc
    let midnight_path = root.join("examples/paperclip/themes/midnight.pc");
    let (midnight_uri, _, _) = open_file(&mut server, &midnight_path);
    let resp = server.handle_message(json!({
        "jsonrpc": "2.0",
        "id": 20,
        "method": "textDocument/documentColor",
        "params": { "textDocument": { "uri": midnight_uri } }
    }));
    let colors: Vec<ColorInformation> = serde_json::from_value(resp[0]["result"].clone()).unwrap();
    assert!(
        colors.len() >= 18,
        "expected >= 18 hex color swatches in midnight.pc, got {}",
        colors.len()
    );

    // 2. Resolved `var(midnight.hot2)` (#ff5a93) and `rgba(...)` in card.pc
    let card_path = root.join("examples/paperclip/card.pc");
    let (card_uri, card_text, _) = open_file(&mut server, &card_path);
    let resp = server.handle_message(json!({
        "jsonrpc": "2.0",
        "id": 21,
        "method": "textDocument/documentColor",
        "params": { "textDocument": { "uri": card_uri } }
    }));
    let card_colors: Vec<ColorInformation> =
        serde_json::from_value(resp[0]["result"].clone()).unwrap();
    let hot2_pos = find_pos(&card_text, "var(midnight.hot2)");
    let hot2_swatch = card_colors
        .iter()
        .find(|c| c.range.start == hot2_pos)
        .expect("expected inline color swatch on var(midnight.hot2)");
    // #ff5a93 -> (255, 90, 147)
    assert!((hot2_swatch.color.red - 1.0).abs() < 0.01);
    assert!((hot2_swatch.color.green - (90.0 / 255.0)).abs() < 0.01);
    assert!((hot2_swatch.color.blue - (147.0 / 255.0)).abs() < 0.01);

    // 3. Bare token refs (`theme.faint`, `theme.glass`) & hex in Studio primitives.pc
    let prim_path = root.join("libs/ui/src/studio-ui.dotproj/pc/primitives.pc");
    let (prim_uri, prim_text, _) = open_file(&mut server, &prim_path);
    let resp = server.handle_message(json!({
        "jsonrpc": "2.0",
        "id": 22,
        "method": "textDocument/documentColor",
        "params": { "textDocument": { "uri": prim_uri } }
    }));
    let prim_colors: Vec<ColorInformation> =
        serde_json::from_value(resp[0]["result"].clone()).unwrap();
    let faint_pos = find_pos(&prim_text, "theme.faint");
    assert!(
        prim_colors.iter().any(|c| c.range.start == faint_pos),
        "expected swatch for bare color token theme.faint"
    );

    // 4. Color presentations include hex, rgb, and matching `var(midnight.hot2)` token!
    let resp = server.handle_message(json!({
        "jsonrpc": "2.0",
        "id": 23,
        "method": "textDocument/colorPresentation",
        "params": {
            "textDocument": { "uri": card_uri },
            "color": LspColor { red: 1.0, green: 90.0 / 255.0, blue: 147.0 / 255.0, alpha: 1.0 },
            "range": hot2_swatch.range
        }
    }));
    let pres: Vec<ColorPresentation> = serde_json::from_value(resp[0]["result"].clone()).unwrap();
    assert!(pres.iter().any(|p| p.label == "#ff5a93"));
    assert!(pres.iter().any(|p| p.label == "rgb(255, 90, 147)"));
    assert!(pres.iter().any(|p| p.label == "var(midnight.hot2)"));
}

#[test]
fn hover_and_goto_definition_across_files() {
    let root = repo_root();
    let mut server = new_test_server();
    init_server(&mut server, &root);

    let card_path = root.join("examples/paperclip/card.pc");
    let (card_uri, card_text, _) = open_file(&mut server, &card_path);

    // Hover on `var(midnight.hot2)` -> shows `#ff5a93`
    let pos = find_pos(&card_text, "midnight.hot2");
    let hover_pos = Position {
        line: pos.line,
        character: pos.character + "midnight.".len() as u32 + 1,
    };
    let resp = server.handle_message(json!({
        "jsonrpc": "2.0",
        "id": 30,
        "method": "textDocument/hover",
        "params": { "textDocument": { "uri": card_uri }, "position": hover_pos }
    }));
    let hv: Hover = serde_json::from_value(resp[0]["result"].clone()).unwrap();
    assert!(hv.contents.value.contains("#ff5a93"), "hover: {}", hv.contents.value);

    // Hover on `web.panelSurface` -> shows mixin style declarations
    let mix_pos = find_pos(&card_text, "web.panelSurface");
    let mix_leaf = Position {
        line: mix_pos.line,
        character: mix_pos.character + 6,
    };
    let resp = server.handle_message(json!({
        "jsonrpc": "2.0",
        "id": 31,
        "method": "textDocument/hover",
        "params": { "textDocument": { "uri": card_uri }, "position": mix_leaf }
    }));
    let hv: Hover = serde_json::from_value(resp[0]["result"].clone()).unwrap();
    assert!(hv.contents.value.contains("panelSurface"));
    assert!(hv.contents.value.contains("background"));

    // Hover on `HeroCard` -> shows props & variants
    let comp_pos = find_pos(&card_text, "HeroCard(title:");
    let resp = server.handle_message(json!({
        "jsonrpc": "2.0",
        "id": 32,
        "method": "textDocument/hover",
        "params": { "textDocument": { "uri": card_uri }, "position": comp_pos }
    }));
    let hv: Hover = serde_json::from_value(resp[0]["result"].clone()).unwrap();
    assert!(hv.contents.value.contains("HeroCard"));
    assert!(hv.contents.value.contains("title"));
    assert!(hv.contents.value.contains("stirred"));

    // Go-to-definition on import path `"./themes/midnight.pc"` -> midnight.pc
    let imp_pos = find_pos(&card_text, "\"./themes/midnight.pc\"");
    let resp = server.handle_message(json!({
        "jsonrpc": "2.0",
        "id": 33,
        "method": "textDocument/definition",
        "params": { "textDocument": { "uri": card_uri }, "position": imp_pos }
    }));
    let loc: Location = serde_json::from_value(resp[0]["result"].clone()).unwrap();
    assert!(uri_to_path(&loc.uri).ends_with("examples/paperclip/themes/midnight.pc"));

    // Go-to-definition on `midnight.hot2` -> exact line in midnight.pc
    let resp = server.handle_message(json!({
        "jsonrpc": "2.0",
        "id": 34,
        "method": "textDocument/definition",
        "params": { "textDocument": { "uri": card_uri }, "position": hover_pos }
    }));
    let loc: Location = serde_json::from_value(resp[0]["result"].clone()).unwrap();
    assert!(uri_to_path(&loc.uri).ends_with("examples/paperclip/themes/midnight.pc"));
    assert_eq!(loc.range.start.line, 9); // 0-based line 9 = line 10 `public token hot2 = #ff5a93`

    // Go-to-definition on `web.panelSurface` -> web-styles.pc
    let resp = server.handle_message(json!({
        "jsonrpc": "2.0",
        "id": 35,
        "method": "textDocument/definition",
        "params": { "textDocument": { "uri": card_uri }, "position": mix_leaf }
    }));
    let loc: Location = serde_json::from_value(resp[0]["result"].clone()).unwrap();
    assert!(uri_to_path(&loc.uri).ends_with("examples/paperclip/themes/web-styles.pc"));
    assert_eq!(loc.range.start.line, 6);

    // Go-to-definition on `currents.Currents` -> currents.pc
    let cur_pos = find_pos(&card_text, "currents.Currents");
    let cur_leaf = Position {
        line: cur_pos.line,
        character: cur_pos.character + "currents.".len() as u32 + 1,
    };
    let resp = server.handle_message(json!({
        "jsonrpc": "2.0",
        "id": 36,
        "method": "textDocument/definition",
        "params": { "textDocument": { "uri": card_uri }, "position": cur_leaf }
    }));
    let loc: Location = serde_json::from_value(resp[0]["result"].clone()).unwrap();
    assert!(uri_to_path(&loc.uri).ends_with("examples/paperclip/currents.pc"));

    // Go-to-definition on `primary` in `style variant primary + hovered` -> `variant primary`
    let var_use = find_pos(&card_text, "    style variant primary");
    let var_leaf = Position {
        line: var_use.line,
        character: var_use.character + "    style variant ".len() as u32 + 1,
    };
    let resp = server.handle_message(json!({
        "jsonrpc": "2.0",
        "id": 37,
        "method": "textDocument/definition",
        "params": { "textDocument": { "uri": card_uri }, "position": var_leaf }
    }));
    let loc: Location = serde_json::from_value(resp[0]["result"].clone()).unwrap();
    assert_eq!(loc.uri, card_uri);
    assert_eq!(loc.range.start.line, 18); // line 19 `  variant primary`

    // Studio UI: hover on `theme.bg` / definition on `theme.light` in primitives.pc
    let prim_path = root.join("libs/ui/src/studio-ui.dotproj/pc/primitives.pc");
    let (prim_uri, prim_text, _) = open_file(&mut server, &prim_path);
    let light_pos = find_pos(&prim_text, "theme.light");
    let light_leaf = Position {
        line: light_pos.line,
        character: light_pos.character + "theme.".len() as u32 + 1,
    };
    let resp = server.handle_message(json!({
        "jsonrpc": "2.0",
        "id": 38,
        "method": "textDocument/definition",
        "params": { "textDocument": { "uri": prim_uri }, "position": light_leaf }
    }));
    let loc: Location = serde_json::from_value(resp[0]["result"].clone()).unwrap();
    assert!(uri_to_path(&loc.uri).ends_with("libs/ui/src/studio-ui.dotproj/pc/tokens.pc"));
}

#[test]
fn prepare_rename_and_cross_file_rename_tokens_mixins_components_variants() {
    let tmp = std::env::temp_dir().join(format!("pc-lsp-rename-test-{}", std::process::id()));
    let _ = fs::remove_dir_all(&tmp);
    fs::create_dir_all(&tmp).unwrap();

    let tokens_path = tmp.join("tokens.pc");
    let styles_path = tmp.join("styles.pc");
    let card_path = tmp.join("card.pc");

    let tokens_src = r#"public token hot2 = #ff5a93
public token ink = #f3f2ed
"#;
    let styles_src = r#"target html

import "./tokens.pc" as tok

public style panelSurface {
  color: var(tok.ink)
  border-color: var(tok.hot2)
}
"#;
    let card_src = r#"target html

import "./tokens.pc" as tok
import "./styles.pc" as st

public component HeroCard {
  variant primary

  render div root {
    style extends st.panelSurface {
      color: var(tok.hot2)
    }
    style variant primary {
      background: var(tok.hot2)
    }
  }
}

HeroCard(primary: true)
"#;

    fs::write(&tokens_path, tokens_src).unwrap();
    fs::write(&styles_path, styles_src).unwrap();
    fs::write(&card_path, card_src).unwrap();

    let mut server = new_test_server();
    init_server(&mut server, &tmp);
    let (card_uri, _, _) = open_file(&mut server, &card_path);
    let tokens_uri = path_to_uri(&tokens_path.to_string_lossy());
    let styles_uri = path_to_uri(&styles_path.to_string_lossy());

    // 1. Cross-file token rename (`hot2` -> `accentPink`) triggered from `card.pc`
    let tok_pos = find_pos(card_src, "tok.hot2");
    let tok_leaf = Position {
        line: tok_pos.line,
        character: tok_pos.character + "tok.".len() as u32 + 1,
    };
    let prep = server.handle_message(json!({
        "jsonrpc": "2.0",
        "id": 40,
        "method": "textDocument/prepareRename",
        "params": { "textDocument": { "uri": card_uri }, "position": tok_leaf }
    }));
    let prep_res: PrepareRenameResponse = serde_json::from_value(prep[0]["result"].clone()).unwrap();
    assert_eq!(prep_res.placeholder, "hot2");

    let ren = server.handle_message(json!({
        "jsonrpc": "2.0",
        "id": 41,
        "method": "textDocument/rename",
        "params": {
            "textDocument": { "uri": card_uri },
            "position": tok_leaf,
            "newName": "accentPink"
        }
    }));
    let edit: WorkspaceEdit = serde_json::from_value(ren[0]["result"].clone()).unwrap();
    assert!(edit.changes.contains_key(&tokens_uri), "must update tokens.pc");
    assert!(edit.changes.contains_key(&styles_uri), "must update styles.pc");
    assert!(edit.changes.contains_key(&card_uri), "must update card.pc");

    let new_tokens = apply_edits(tokens_src, &edit.changes[&tokens_uri]);
    let new_styles = apply_edits(styles_src, &edit.changes[&styles_uri]);
    let new_card = apply_edits(card_src, &edit.changes[&card_uri]);
    assert!(new_tokens.contains("public token accentPink = #ff5a93"));
    assert!(new_styles.contains("border-color: var(tok.accentPink)"));
    assert_eq!(new_card.matches("var(tok.accentPink)").count(), 2);

    // 2. Cross-file style mixin rename (`panelSurface` -> `cardSurface`)
    let mix_pos = find_pos(card_src, "st.panelSurface");
    let mix_leaf = Position {
        line: mix_pos.line,
        character: mix_pos.character + "st.".len() as u32 + 2,
    };
    let ren = server.handle_message(json!({
        "jsonrpc": "2.0",
        "id": 42,
        "method": "textDocument/rename",
        "params": {
            "textDocument": { "uri": card_uri },
            "position": mix_leaf,
            "newName": "cardSurface"
        }
    }));
    let edit: WorkspaceEdit = serde_json::from_value(ren[0]["result"].clone()).unwrap();
    assert!(apply_edits(styles_src, &edit.changes[&styles_uri]).contains("public style cardSurface"));
    assert!(apply_edits(card_src, &edit.changes[&card_uri]).contains("style extends st.cardSurface"));

    // 3. Component rename (`HeroCard` -> `FeatureCard`)
    let comp_pos = find_pos_nth(card_src, "HeroCard", 1);
    let ren = server.handle_message(json!({
        "jsonrpc": "2.0",
        "id": 43,
        "method": "textDocument/rename",
        "params": {
            "textDocument": { "uri": card_uri },
            "position": comp_pos,
            "newName": "FeatureCard"
        }
    }));
    let edit: WorkspaceEdit = serde_json::from_value(ren[0]["result"].clone()).unwrap();
    let renamed_card = apply_edits(card_src, &edit.changes[&card_uri]);
    assert!(renamed_card.contains("public component FeatureCard"));
    assert!(renamed_card.contains("FeatureCard(primary: true)"));

    // 4. Variant rename (`primary` -> `featured`)
    let var_pos = find_pos(card_src, "variant primary");
    let var_leaf = Position {
        line: var_pos.line,
        character: var_pos.character + "variant ".len() as u32 + 1,
    };
    let ren = server.handle_message(json!({
        "jsonrpc": "2.0",
        "id": 44,
        "method": "textDocument/rename",
        "params": {
            "textDocument": { "uri": card_uri },
            "position": var_leaf,
            "newName": "featured"
        }
    }));
    let edit: WorkspaceEdit = serde_json::from_value(ren[0]["result"].clone()).unwrap();
    let renamed_var = apply_edits(card_src, &edit.changes[&card_uri]);
    assert!(renamed_var.contains("variant featured"));
    assert!(renamed_var.contains("style variant featured"));
    assert!(renamed_var.contains("HeroCard(featured: true)"));

    // 5. Invalid identifier rejected cleanly
    let bad_ren = server.handle_message(json!({
        "jsonrpc": "2.0",
        "id": 45,
        "method": "textDocument/rename",
        "params": {
            "textDocument": { "uri": card_uri },
            "position": var_leaf,
            "newName": "123bad"
        }
    }));
    assert!(bad_ren[0].get("error").is_some());

    let _ = fs::remove_dir_all(&tmp);
}

#[test]
fn formatting_matches_pc_fmt_exact_parity() {
    let mut server = new_test_server();
    let root = repo_root();
    init_server(&mut server, &root);

    let ugly = "target html\npublic   component   MiniCard{\nprop title=\"Hello\"\nrender div root{\nstyle{\npadding:12px\ncolor:#fff\n}\ntext title\n}\n}\n";
    let virtual_path = root.join("examples/paperclip/__fmt_test.pc");
    let uri = path_to_uri(&virtual_path.to_string_lossy());

    server.handle_message(json!({
        "jsonrpc": "2.0",
        "method": "textDocument/didOpen",
        "params": {
            "textDocument": {
                "uri": uri,
                "languageId": "paperclip",
                "version": 1,
                "text": ugly
            }
        }
    }));

    let resp = server.handle_message(json!({
        "jsonrpc": "2.0",
        "id": 50,
        "method": "textDocument/formatting",
        "params": {
            "textDocument": { "uri": uri },
            "options": { "tabSize": 2, "insertSpaces": true }
        }
    }));
    let edits: Vec<TextEdit> = serde_json::from_value(resp[0]["result"].clone()).unwrap();
    assert_eq!(edits.len(), 1);
    let formatted_via_lsp = apply_edits(ugly, &edits);
    let formatted_via_pc_fmt =
        paperclip::format_source(ugly, &uri_to_path(&uri)).expect("format_source");
    assert_eq!(
        formatted_via_lsp, formatted_via_pc_fmt,
        "LSP formatting must match pc-fmt byte-for-byte"
    );

    // Formatting an already-formatted buffer produces zero edits
    server.handle_message(json!({
        "jsonrpc": "2.0",
        "method": "textDocument/didChange",
        "params": {
            "textDocument": { "uri": uri, "version": 2 },
            "contentChanges": [{ "text": formatted_via_lsp }]
        }
    }));
    let resp2 = server.handle_message(json!({
        "jsonrpc": "2.0",
        "id": 51,
        "method": "textDocument/formatting",
        "params": {
            "textDocument": { "uri": uri },
            "options": { "tabSize": 2, "insertSpaces": true }
        }
    }));
    let edits2: Vec<TextEdit> = serde_json::from_value(resp2[0]["result"].clone()).unwrap();
    assert!(edits2.is_empty());
}

#[test]
fn document_symbols_and_studio_codelenses() {
    let root = repo_root();
    let mut server = new_test_server();
    init_server(&mut server, &root);

    let card_path = root.join("examples/paperclip/card.pc");
    let (card_uri, _, _) = open_file(&mut server, &card_path);

    // 1. Hierarchical documentSymbol
    let resp = server.handle_message(json!({
        "jsonrpc": "2.0",
        "id": 60,
        "method": "textDocument/documentSymbol",
        "params": { "textDocument": { "uri": card_uri } }
    }));
    let syms: Vec<DocumentSymbol> = serde_json::from_value(resp[0]["result"].clone()).unwrap();
    assert!(syms.iter().any(|s| s.name == "midnight"));
    let hero = syms
        .iter()
        .find(|s| s.name == "HeroCard")
        .expect("HeroCard symbol");
    assert!(hero.children.iter().any(|c| c.name == "title"));
    assert!(hero.children.iter().any(|c| c.name == "primary"));

    fn assert_selection_contained(sym: &DocumentSymbol) {
        assert!(
            sym.selection_range.start >= sym.range.start && sym.selection_range.end <= sym.range.end,
            "symbol `{}` selectionRange {:?} not contained in range {:?}",
            sym.name,
            sym.selection_range,
            sym.range
        );
        for child in &sym.children {
            assert_selection_contained(child);
        }
    }
    for s in &syms {
        assert_selection_contained(s);
    }

    // 2. Studio CodeLenses above `public component HeroCard` AND standalone `@frame` block
    let resp = server.handle_message(json!({
        "jsonrpc": "2.0",
        "id": 61,
        "method": "textDocument/codeLens",
        "params": { "textDocument": { "uri": card_uri } }
    }));
    let lenses: Vec<CodeLens> = serde_json::from_value(resp[0]["result"].clone()).unwrap();
    // 2 blocks (HeroCard + standalone @frame HeroCard preview) * 2 lenses = 4 lenses
    assert_eq!(lenses.len(), 4, "expected 4 CodeLenses on card.pc, got: {lenses:?}");
    assert_eq!(lenses[0].command.as_ref().unwrap().title, "Open in Dotwork Studio");
    assert_eq!(lenses[0].command.as_ref().unwrap().command, "paperclip.openInStudio");
    assert_eq!(lenses[1].command.as_ref().unwrap().title, "Preview Variants");
    assert_eq!(lenses[1].command.as_ref().unwrap().command, "paperclip.previewVariants");
    assert_eq!(lenses[2].command.as_ref().unwrap().title, "Open in Dotwork Studio");
    assert_eq!(lenses[3].command.as_ref().unwrap().title, "Preview Variants");
}

#[test]
fn type_system_hover_definition_completions_and_symbols() {
    let root = repo_root();
    let mut server = new_test_server();
    init_server(&mut server, &root);
    let showcase_path = root.join("examples/paperclip/typed-showcase.pc");
    let (uri, text, _) = open_file(&mut server, &showcase_path);
    let index = LineIndex::new(&text);
    let pos_in = |line_needle: &str, token: &str| {
        let base = text.find(line_needle).unwrap_or_else(|| panic!("missing `{line_needle}`"));
        let sub = text[base..].find(token).unwrap_or_else(|| panic!("missing `{token}`"));
        index.position_at(&text, base + sub + 1)
    };

    // 1. Document symbols include named `type` records (with field children) & discriminated unions
    let resp = server.handle_message(json!({
        "jsonrpc": "2.0",
        "id": 70,
        "method": "textDocument/documentSymbol",
        "params": { "textDocument": { "uri": uri } }
    }));
    let syms: Vec<DocumentSymbol> = serde_json::from_value(resp[0]["result"].clone()).unwrap();
    let border_sym = syms.iter().find(|s| s.name == "Border").expect("Border symbol");
    assert!(border_sym.children.iter().any(|c| c.name == "width"));
    assert!(border_sym.children.iter().any(|c| c.name == "color"));
    assert!(syms.iter().any(|s| s.name == "Layout"), "Layout union symbol");

    // 2. Hover on `Layout` in `prop layout: Layout`
    let layout_pos = pos_in("prop layout: Layout", "Layout");
    let resp = server.handle_message(json!({
        "jsonrpc": "2.0",
        "id": 71,
        "method": "textDocument/hover",
        "params": { "textDocument": { "uri": uri }, "position": layout_pos }
    }));
    let hover_md = resp[0]["result"]["contents"]["value"].as_str().unwrap_or("");
    assert!(
        hover_md.contains("Discriminated union") && hover_md.contains("FlexLayout"),
        "expected discriminated union hover on Layout, got:\n{hover_md}"
    );

    // 3. Go-to-definition on `Border` in `prop border?: Border` jumps to `public type Border`
    let border_ref_pos = pos_in("prop border?: Border", "Border");
    let resp = server.handle_message(json!({
        "jsonrpc": "2.0",
        "id": 72,
        "method": "textDocument/definition",
        "params": { "textDocument": { "uri": uri }, "position": border_ref_pos }
    }));
    let def_line = resp[0]["result"]["range"]["start"]["line"].as_u64().unwrap();
    let border_decl_line = pos_in("public type Border", "Border").line as u64;
    assert_eq!(def_line, border_decl_line);

    // 4. Hover on narrowed member path `border.width` shows resolved field type `length`
    let bw_pos = pos_in("borderWidth: border.width", "width");
    let resp = server.handle_message(json!({
        "jsonrpc": "2.0",
        "id": 73,
        "method": "textDocument/hover",
        "params": { "textDocument": { "uri": uri }, "position": bw_pos }
    }));
    let bw_md = resp[0]["result"]["contents"]["value"].as_str().unwrap_or("");
    assert!(
        bw_md.contains("border.width: length"),
        "expected member path hover `border.width: length`, got:\n{bw_md}"
    );

    // 5. Dot completion on `border.` and type annotation completion on `prop extra: ` and docco `@`
    let live_uri = "file:///tmp/lsp_typed_complete.pc";
    let live_src = r#"target html

public type Border = {
  width: length
  color: color
}

public component Demo {
  /** @ */
  prop extra: 
  prop border?: Border
  render div root {
    style {
      borderWidth: border.
    }
  }
}
"#;
    server.handle_message(json!({
        "jsonrpc": "2.0",
        "method": "textDocument/didOpen",
        "params": {
            "textDocument": { "uri": live_uri, "languageId": "paperclip", "version": 1, "text": live_src }
        }
    }));

    // Docco `@control` / `@sweet` / `@row` completion
    let resp = server.handle_message(json!({
        "jsonrpc": "2.0",
        "id": 74,
        "method": "textDocument/completion",
        "params": { "textDocument": { "uri": live_uri }, "position": { "line": 8, "character": 7 } }
    }));
    let doc_labels: Vec<String> = resp[0]["result"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| i["label"].as_str().unwrap().to_string())
        .collect();
    assert!(doc_labels.contains(&"@control".to_string()));
    assert!(doc_labels.contains(&"@row".to_string()));
    assert!(doc_labels.contains(&"@sweet".to_string()));

    // Type annotation completion (`prop extra: `)
    let resp = server.handle_message(json!({
        "jsonrpc": "2.0",
        "id": 75,
        "method": "textDocument/completion",
        "params": { "textDocument": { "uri": live_uri }, "position": { "line": 9, "character": 14 } }
    }));
    let ty_labels: Vec<String> = resp[0]["result"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| i["label"].as_str().unwrap().to_string())
        .collect();
    assert!(ty_labels.contains(&"insets".to_string()));
    assert!(ty_labels.contains(&"angle".to_string()));
    assert!(ty_labels.contains(&"Border".to_string()));

    // Record dot completion (`border.`) on a clean document where `border.` is the active edit
    let dot_uri = "file:///tmp/lsp_typed_dot_complete.pc";
    let dot_src = r#"target html

public type Border = {
  width: length
  color: color
}

public component Demo {
  prop border?: Border
  render div root {
    style {
      borderWidth: border.
    }
  }
}
"#;
    server.handle_message(json!({
        "jsonrpc": "2.0",
        "method": "textDocument/didOpen",
        "params": {
            "textDocument": { "uri": dot_uri, "languageId": "paperclip", "version": 1, "text": dot_src }
        }
    }));
    let resp = server.handle_message(json!({
        "jsonrpc": "2.0",
        "id": 76,
        "method": "textDocument/completion",
        "params": { "textDocument": { "uri": dot_uri }, "position": { "line": 11, "character": 26 } }
    }));
    let mem_labels: Vec<String> = resp[0]["result"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| i["label"].as_str().unwrap().to_string())
        .collect();
    assert!(mem_labels.contains(&"width".to_string()), "got: {mem_labels:?}");
    assert!(mem_labels.contains(&"color".to_string()), "got: {mem_labels:?}");
}

#[test]
fn code_actions_quick_fix_unused_imports_hardcoded_tokens_and_unnarrowed_access() {
    let tmp = std::env::temp_dir().join("pc_lsp_code_actions_test");
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).unwrap();

    let tokens_path = tmp.join("tokens.pc");
    std::fs::write(
        &tokens_path,
        "public token accent = #52ffd8\npublic token space04 = 16px\n",
    )
    .unwrap();
    let unused_path = tmp.join("unused.pc");
    std::fs::write(&unused_path, "public token dead = #000000\n").unwrap();

    let card_path = tmp.join("card.pc");
    let card_src = r#"target html
import "./tokens.pc" as theme
import "./unused.pc" as dead

public type Border = {
  width: length
  color: color
}

public component Card {
  prop border?: Border
  render div root {
    style {
      color: #52ffd8
      padding: theme.space04
      borderWidth: border.width
    }
  }
}
"#;
    std::fs::write(&card_path, card_src).unwrap();

    let mut server = new_test_server();
    init_server(&mut server, &tmp);
    let (card_uri, _, _) = open_file(&mut server, &card_path);

    // Request code actions across the entire document so all 3 quick fixes are returned
    let resp = server.handle_message(json!({
        "jsonrpc": "2.0",
        "id": 90,
        "method": "textDocument/codeAction",
        "params": {
            "textDocument": { "uri": card_uri },
            "range": {
                "start": { "line": 0, "character": 0 },
                "end": { "line": 25, "character": 0 }
            }
        }
    }));

    let actions = resp[0]["result"].as_array().expect("code actions array");
    let titles: Vec<&str> = actions
        .iter()
        .filter_map(|a| a["title"].as_str())
        .collect();

    // 1. Prune unused imports
    let prune = actions
        .iter()
        .find(|a| a["title"].as_str() == Some("Prune unused imports"))
        .unwrap_or_else(|| panic!("expected Prune unused imports action, got: {titles:?}"));
    let prune_new_text = prune["edit"]["changes"][&card_uri][0]["newText"]
        .as_str()
        .unwrap();
    assert!(!prune_new_text.contains("unused.pc"), "{prune_new_text}");
    assert!(prune_new_text.contains("tokens.pc"), "{prune_new_text}");

    // 2. Replace hardcoded hex color with matching imported token
    let replace_tok = actions
        .iter()
        .find(|a| {
            a["title"]
                .as_str()
                .is_some_and(|t| t.contains("Replace") && t.contains("theme.accent"))
        })
        .unwrap_or_else(|| panic!("expected Replace hardcoded token action, got: {titles:?}"));
    let tok_edit = &replace_tok["edit"]["changes"][&card_uri][0];
    assert!(
        tok_edit["newText"]
            .as_str()
            .unwrap()
            .contains("theme.accent"),
        "unexpected token replacement edit: {tok_edit}"
    );

    // 3. Add narrowing variant for unnarrowed optional record access `border.width`
    let add_variant = actions
        .iter()
        .find(|a| {
            a["title"]
                .as_str()
                .is_some_and(|t| t.contains("variant hasBorder trigger { border }"))
        })
        .unwrap_or_else(|| panic!("expected Add narrowing variant action, got: {titles:?}"));
    let var_edit = &add_variant["edit"]["changes"][&card_uri][0];
    assert_eq!(
        var_edit["newText"].as_str().unwrap(),
        "  variant hasBorder trigger { border }\n"
    );
    assert_eq!(var_edit["range"]["start"]["line"].as_u64(), Some(11));

    let _ = std::fs::remove_dir_all(&tmp);
}

#[cfg(unix)]
#[test]
fn lsp_resolves_bare_package_imports_for_diagnostics_definition_hover_and_completion() {
    let tmp = std::env::temp_dir().join(format!(
        "pc_lsp_pkg_{}_{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let _ = fs::remove_dir_all(&tmp);
    fs::create_dir_all(&tmp).unwrap();
    let kit_root = tmp.join("packages/mothership-kit");
    let kit_pc = kit_root.join("pc");
    fs::create_dir_all(&kit_pc).unwrap();
    fs::write(
        kit_root.join("package.json"),
        r#"{ "name": "@mothership/kit", "version": "0.2.0", "paperclip": { "dir": "pc" } }"#,
    )
    .unwrap();
    let kit_buttons = kit_pc.join("buttons.pc");
    fs::write(
        &kit_buttons,
        "target html\n\n/** Primary action button from Mothership Kit. */\npublic component KitButton {\n  variant kind = primary | secondary\n  render button root {\n    slot children\n  }\n}\n",
    )
    .unwrap();

    let app_root = tmp.join("apps/desktop");
    let app_ui = app_root.join("src/ui");
    fs::create_dir_all(&app_ui).unwrap();
    fs::write(
        app_root.join("package.json"),
        r#"{ "name": "@mothership/desktop", "dependencies": { "@mothership/kit": "workspace:*" } }"#,
    )
    .unwrap();
    fs::create_dir_all(app_root.join("node_modules/@mothership")).unwrap();
    std::os::unix::fs::symlink(&kit_root, app_root.join("node_modules/@mothership/kit")).unwrap();

    let chat_path = app_ui.join("chat.pc");
    let chat_src = "target html\nimport \"@mothership/kit/buttons\" as buttons\n\npublic component Chat {\n  render buttons.KitButton(kind: \"primary\") {\n    text \"Send\"\n  }\n}\n";
    fs::write(&chat_path, chat_src).unwrap();

    let mut server = new_test_server();
    init_server(&mut server, &app_root);
    let (chat_uri, _, diags) = open_file(&mut server, &chat_path);

    // 1. Zero error diagnostics for bare `@mothership/kit/buttons` import
    let errors: Vec<_> = diags
        .iter()
        .filter(|d| d["severity"].as_u64() == Some(1))
        .collect();
    assert!(
        errors.is_empty(),
        "expected zero LSP error diagnostics for bare package import, got: {errors:?}"
    );

    // 2. Go-to-Definition on the `import "@mothership/kit/buttons"` statement jumps to real kit file
    let imp_pos = find_pos(chat_src, "@mothership/kit/buttons");
    let def_imp = server.handle_message(json!({
        "jsonrpc": "2.0",
        "id": 90,
        "method": "textDocument/definition",
        "params": { "textDocument": { "uri": chat_uri }, "position": imp_pos }
    }));
    let def_uri = def_imp[0]["result"]["uri"]
        .as_str()
        .expect("definition URI for package import");
    assert!(
        def_uri.ends_with("packages/mothership-kit/pc/buttons.pc"),
        "expected F12 on import to jump to real kit buttons.pc, got: {def_uri}"
    );

    // 3. Go-to-Definition on `buttons.KitButton` jumps to `KitButton` inside real kit file
    let comp_pos = find_pos(chat_src, "KitButton");
    let def_comp = server.handle_message(json!({
        "jsonrpc": "2.0",
        "id": 91,
        "method": "textDocument/definition",
        "params": { "textDocument": { "uri": chat_uri }, "position": comp_pos }
    }));
    let comp_uri = def_comp[0]["result"]["uri"]
        .as_str()
        .expect("definition URI for buttons.KitButton");
    assert!(
        comp_uri.ends_with("packages/mothership-kit/pc/buttons.pc"),
        "expected F12 on buttons.KitButton to jump to real kit buttons.pc, got: {comp_uri}"
    );

    // 4. Hover on `buttons.KitButton` surfaces component signature/doc from kit
    let hover = server.handle_message(json!({
        "jsonrpc": "2.0",
        "id": 92,
        "method": "textDocument/hover",
        "params": { "textDocument": { "uri": chat_uri }, "position": comp_pos }
    }));
    let hover_val = hover[0]["result"]["contents"]["value"]
        .as_str()
        .expect("hover contents for buttons.KitButton");
    assert!(
        hover_val.contains("KitButton"),
        "expected hover to mention KitButton, got: {hover_val}"
    );

    // 5. Import path autocomplete suggests discovered Paperclip package modules (`@mothership/kit/buttons`)
    let draft_path = app_ui.join("draft.pc");
    let draft_src = "target html\nimport \"@mothership/\"\n";
    fs::write(&draft_path, draft_src).unwrap();
    let (draft_uri, _, _) = open_file(&mut server, &draft_path);
    let comp_resp = server.handle_message(json!({
        "jsonrpc": "2.0",
        "id": 93,
        "method": "textDocument/completion",
        "params": {
            "textDocument": { "uri": draft_uri },
            "position": { "line": 1, "character": 20 }
        }
    }));
    let items = comp_resp[0]["result"]
        .as_array()
        .expect("completion items for package import path");
    let kit_item = items
        .iter()
        .find(|i| i["label"].as_str() == Some("@mothership/kit/buttons"))
        .unwrap_or_else(|| {
            panic!("expected `@mothership/kit/buttons` import path completion, got: {items:?}")
        });
    assert!(
        kit_item["detail"]
            .as_str()
            .unwrap_or("")
            .contains("workspace"),
        "expected workspace detail on symlinked kit completion, got: {kit_item}"
    );

    let _ = fs::remove_dir_all(&tmp);
}

#[test]
fn completes_and_hovers_style_global_portable_triggers_and_enter_pose() {
    let tmp = std::env::temp_dir().join(format!(
        "pc_lsp_dev_unblocking_{}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&tmp);
    fs::create_dir_all(&tmp).unwrap();
    let mut reg = TargetSchemaRegistry::new();
    reg.register(html_target_schema());
    reg.register(paperclip::TargetSchema {
        id: "swiftui".to_string(),
        label: "SwiftUI".to_string(),
        global_style_targets: vec!["Button".to_string(), "TextField".to_string()],
        ..Default::default()
    });
    let mut server = LspServer::with_registry(reg);
    init_server(&mut server, &tmp);

    let pc_path = tmp.join("panel.pc");
    let pc_src = concat!(
        "target html\n",
        "public component DialogPanel {\n",
        "  render dialog {\n",
        "    style variant enter {\n",
        "      opacity: 0\n",
        "    }\n",
        "    slot children {\n",
        "      style global \"a\" {\n",
        "        color: #2563eb\n",
        "      }\n",
        "    }\n",
        "  }\n",
        "}\n",
    );
    fs::write(&pc_path, pc_src).unwrap();
    let (uri, _, _) = open_file(&mut server, &pc_path);

    // 1. Hover on `enter` inside `style variant enter`
    let hover_enter = server.handle_message(json!({
        "jsonrpc": "2.0",
        "id": 201,
        "method": "textDocument/hover",
        "params": {
            "textDocument": { "uri": uri },
            "position": { "line": 3, "character": 20 }
        }
    }));
    let enter_md = hover_enter[0]["result"]["contents"]["value"]
        .as_str()
        .expect("hover for enter pose");
    assert!(
        enter_md.contains("@starting-style"),
        "expected @starting-style docs on `enter` hover, got: {enter_md}"
    );

    // 2. Hover on `global` inside `style global "a"`
    let hover_global = server.handle_message(json!({
        "jsonrpc": "2.0",
        "id": 202,
        "method": "textDocument/hover",
        "params": {
            "textDocument": { "uri": uri },
            "position": { "line": 7, "character": 14 }
        }
    }));
    let global_md = hover_global[0]["result"]["contents"]["value"]
        .as_str()
        .expect("hover for style global");
    assert!(
        global_md.contains("@layer pc.inner") && global_md.contains("style-global-escape"),
        "expected @layer pc.inner + lint rule docs on `global` hover, got: {global_md}"
    );

    // 3. Target-aware `style global "` completions on `target swiftui`
    let swift_path = tmp.join("ios_panel.pc");
    let swift_src = concat!(
        "target swiftui\n",
        "public component Sheet {\n",
        "  render VStack {\n",
        "    slot children {\n",
        "      style global \"\n",
        "    }\n",
        "  }\n",
        "}\n",
    );
    fs::write(&swift_path, swift_src).unwrap();
    let (swift_uri, _, _) = open_file(&mut server, &swift_path);
    let comp_global = server.handle_message(json!({
        "jsonrpc": "2.0",
        "id": 203,
        "method": "textDocument/completion",
        "params": {
            "textDocument": { "uri": swift_uri },
            "position": { "line": 4, "character": 20 }
        }
    }));
    let g_items = comp_global[0]["result"]
        .as_array()
        .expect("style global completions");
    assert!(
        g_items.iter().any(|i| i["label"].as_str() == Some("Button"))
            && g_items.iter().any(|i| i["label"].as_str() == Some("TextField")),
        "expected SwiftUI style global target completions, got: {g_items:?}"
    );

    // 4. `style variant ` completions include `open`, `focusWithin`, and `enter`
    let var_path = tmp.join("variants.pc");
    let var_src = "target html\npublic component Box {\n  render div {\n    style variant \n  }\n}\n";
    fs::write(&var_path, var_src).unwrap();
    let (var_uri, _, _) = open_file(&mut server, &var_path);
    let comp_var = server.handle_message(json!({
        "jsonrpc": "2.0",
        "id": 204,
        "method": "textDocument/completion",
        "params": {
            "textDocument": { "uri": var_uri },
            "position": { "line": 3, "character": 18 }
        }
    }));
    let v_items = comp_var[0]["result"]
        .as_array()
        .expect("variant completions");
    for expected in ["open", "focusWithin", "disabled", "checked", "enter"] {
        assert!(
            v_items.iter().any(|i| i["label"].as_str() == Some(expected)),
            "expected `{expected}` in variant completions, got: {v_items:?}"
        );
    }

    // 5. Quick-fixes for `slot-non-ambient-style` and `style-global-escape`
    let fix_path = tmp.join("slot_fix.pc");
    let fix_src = concat!(
        "target html\n",
        "public component Article {\n",
        "  render article {\n",
        "    style global \"a\" {\n",
        "      color: #2563eb\n",
        "    }\n",
        "    slot children {\n",
        "      style {\n",
        "        color: #111827\n",
        "        padding: 16px\n",
        "      }\n",
        "    }\n",
        "  }\n",
        "}\n",
    );
    fs::write(&fix_path, fix_src).unwrap();
    let (fix_uri, _, _) = open_file(&mut server, &fix_path);

    // 5a. Quick-fix on line 9 (`padding: 16px` inside ambient slot style) -> move to enclosing `<article>`
    let slot_actions = server.handle_message(json!({
        "jsonrpc": "2.0",
        "id": 205,
        "method": "textDocument/codeAction",
        "params": {
            "textDocument": { "uri": fix_uri },
            "range": {
                "start": { "line": 9, "character": 0 },
                "end": { "line": 9, "character": 20 }
            },
            "context": { "diagnostics": [] }
        }
    }));
    let s_acts = slot_actions[0]["result"]
        .as_array()
        .expect("slot quickfix actions");
    let move_act = s_acts
        .iter()
        .find(|a| {
            a["title"]
                .as_str()
                .unwrap_or("")
                .contains("Move `padding` to enclosing `<article>`")
        })
        .unwrap_or_else(|| panic!("expected Move padding quickfix, got: {s_acts:?}"));
    let new_src = move_act["edit"]["changes"][&fix_uri][0]["newText"]
        .as_str()
        .expect("newText");
    assert!(
        new_src.contains("render article {\n    style {\n      padding: 16px"),
        "expected padding lifted onto enclosing article:\n{new_src}"
    );

    // 5b. Quick-fix on line 3 (`style global "a"` on regular element) -> `// pc-allow(style-global-escape)`
    let global_actions = server.handle_message(json!({
        "jsonrpc": "2.0",
        "id": 206,
        "method": "textDocument/codeAction",
        "params": {
            "textDocument": { "uri": fix_uri },
            "range": {
                "start": { "line": 3, "character": 0 },
                "end": { "line": 3, "character": 20 }
            },
            "context": { "diagnostics": [] }
        }
    }));
    let g_acts = global_actions[0]["result"]
        .as_array()
        .expect("global quickfix actions");
    assert!(
        g_acts.iter().any(|a| {
            a["title"]
                .as_str()
                .unwrap_or("")
                .contains("pc-allow(style-global-escape)")
        }),
        "expected pc-allow(style-global-escape) quickfix, got: {g_acts:?}"
    );

    let _ = fs::remove_dir_all(&tmp);
}

#[test]
fn lsp_emits_overlapping_frame_diagnostic_and_one_click_quick_fix() {
    let tmp = std::env::temp_dir().join("pc_lsp_overlapping_frames_test");
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).unwrap();

    let board_path = tmp.join("board.pc");
    let board_src = r#"target html

/**
 * @frame(x: 40, y: 40, width: 400, height: 300)
 */
public component FrameA {
  render div root {
    text "A"
  }
}

/**
 * @frame(x: 40, y: 40, width: 400, height: 300)
 */
public component FrameB {
  render div root {
    text "B"
  }
}
"#;
    std::fs::write(&board_path, board_src).unwrap();

    let mut server = new_test_server();
    init_server(&mut server, &tmp);
    let (board_uri, _, open_msgs) = open_file(&mut server, &board_path);

    // 1. `publishDiagnostics` emits `pc.lint.no-overlapping-frames` on FrameB.
    let diags = open_msgs
        .iter()
        .find(|m| m["method"].as_str() == Some("textDocument/publishDiagnostics"))
        .and_then(|m| m["params"]["diagnostics"].as_array())
        .cloned()
        .unwrap_or_default();
    let overlap_diag = diags
        .iter()
        .find(|d| d["code"].as_str() == Some("pc.lint.no-overlapping-frames"))
        .unwrap_or_else(|| panic!("expected pc.lint.no-overlapping-frames diagnostic, got: {diags:#?}"));
    assert!(
        overlap_diag["message"]
            .as_str()
            .unwrap_or("")
            .contains("FrameB"),
        "unexpected diagnostic message: {overlap_diag:#?}"
    );

    // 2. Requesting `textDocument/codeAction` on FrameB's line returns a preferred Quick Fix
    //    that rewrites ONLY FrameB's `@frame(...)` annotation to `(488, 40)`.
    let diag_line = overlap_diag["range"]["start"]["line"].as_u64().unwrap();
    let resp = server.handle_message(json!({
        "jsonrpc": "2.0",
        "id": 301,
        "method": "textDocument/codeAction",
        "params": {
            "textDocument": { "uri": board_uri },
            "range": {
                "start": { "line": diag_line, "character": 0 },
                "end": { "line": diag_line, "character": 24 }
            }
        }
    }));
    let actions = resp[0]["result"].as_array().expect("code actions array");
    let move_fix = actions
        .iter()
        .find(|a| {
            a["title"]
                .as_str()
                .unwrap_or("")
                .contains("Move `@frame` of `FrameB` to (488, 40)")
        })
        .unwrap_or_else(|| panic!("expected Move @frame quick fix, got: {actions:#?}"));
    let edits = move_fix["edit"]["changes"][&board_uri]
        .as_array()
        .expect("workspace edit");
    assert_eq!(edits.len(), 1);
    assert_eq!(
        edits[0]["newText"].as_str(),
        Some("@frame(x: 488, y: 40, width: 400, height: 300)")
    );
    // Edit must target the `@frame(...)` line (line 12, 0-based), NOT the `public component` line!
    assert_eq!(edits[0]["range"]["start"]["line"].as_u64(), Some(12));

    let _ = std::fs::remove_dir_all(&tmp);
}
