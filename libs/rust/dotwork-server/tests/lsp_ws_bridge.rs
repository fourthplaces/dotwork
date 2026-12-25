//! End-to-end integration test proving `pc-lsp` (`paperclip-lsp::LspServer`) talks directly to a
//! live `dotwork-server` over the single-port WebSocket bridge (`stream_pc` + `refactor_pc`).

use dotwork_server::dotproj::{DotprojArchive, PcEntrypoint};
use dotwork_server::sessions::OpenSessionInput;
use dotwork_server::EmbeddedSessionServer;
use paperclip_lsp::text_index::path_to_uri;
use paperclip_lsp::LspServer;
use serde_json::json;

#[test]
fn lsp_streams_did_change_save_close_and_commits_renames_over_live_ws() {
    let tmp = tempfile::tempdir().unwrap();
    let proj_dir = std::fs::canonicalize(tmp.path())
        .unwrap_or_else(|_| tmp.path().to_path_buf())
        .join("demo.dotproj");

    let ui_v1 = "target html\n\npublic component Badge {\n  render span {\n    text \"ok\"\n  }\n}\n";
    let page_v1 = "target html\nimport \"./ui.pc\" as ui\n\npublic component Page {\n  render div {\n    ui.Badge()\n  }\n}\n";

    let mut archive = DotprojArchive::new("demo", "Demo");
    archive.manifest.engine = Some("html".to_string());
    archive.manifest.pc_entries = vec![
        PcEntrypoint {
            id: "page".into(),
            path: "page.pc".into(),
            target: "html".into(),
            label: "Page".into(),
            active: true,
        },
        PcEntrypoint {
            id: "ui".into(),
            path: "ui.pc".into(),
            target: "html".into(),
            label: "UI".into(),
            active: false,
        },
    ];
    archive.pc_files.insert("ui.pc".into(), ui_v1.into());
    archive.pc_files.insert("page.pc".into(), page_v1.into());
    archive.write_dir(&proj_dir).unwrap();

    // Disable background disk watcher in this test so we isolate gRPC StreamPc/RefactorPc behavior.
    let server = EmbeddedSessionServer::from_env().expect("spawn embedded server");
    let (sid, initial_rev, _) = server
        .store()
        .open_session(OpenSessionInput {
            source_path: Some(proj_dir.clone()),
            ..Default::default()
        })
        .expect("open session");

    let mut rx = server.store().subscribe();

    let ui_abs = proj_dir.join("pc").join("ui.pc");
    let page_abs = proj_dir.join("pc").join("page.pc");
    let ui_uri = path_to_uri(&ui_abs.to_string_lossy());
    let page_uri = path_to_uri(&page_abs.to_string_lossy());

    let mut lsp = LspServer::with_registry(dotwork_paperclip::dotwork_schema_registry());
    let init_out = lsp.handle_message(json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "initialize",
        "params": {
            "rootUri": path_to_uri(&proj_dir.to_string_lossy()),
            "initializationOptions": {
                "wsEndpoint": server.ws_url(),
                "sessionId": sid,
            }
        }
    }));
    assert!(
        init_out[0]["result"]["capabilities"]["workspace"]["fileOperations"]["willRename"]
            .is_object(),
        "LSP initialize must advertise workspace/willRenameFiles capability"
    );

    // 1. Open ui.pc & send unsaved didChange -> streams live over gRPC StreamPc without committing.
    lsp.handle_message(json!({
        "jsonrpc": "2.0",
        "method": "textDocument/didOpen",
        "params": {
            "textDocument": {
                "uri": ui_uri,
                "languageId": "paperclip",
                "version": 1,
                "text": ui_v1,
            }
        }
    }));
    let ui_draft = ui_v1.replace("\"ok\"", "\"draft-live\"");
    lsp.handle_message(json!({
        "jsonrpc": "2.0",
        "method": "textDocument/didChange",
        "params": {
            "textDocument": { "uri": ui_uri, "version": 2 },
            "contentChanges": [{ "text": ui_draft }]
        }
    }));

    // Live pc_updated streaming event arrived while committed session rev is still unchanged!
    let mut saw_stream_patch = false;
    while let Ok(ev) = rx.try_recv() {
        if ev.session_id == sid
            && ev.event_type == "pc_updated"
            && ev.payload.get("streaming") == Some(&json!(true))
        {
            saw_stream_patch = true;
        }
    }
    assert!(saw_stream_patch, "didChange must stream live pc_updated over gRPC StreamPc");
    assert_eq!(
        server.store().snapshot(&sid).unwrap().0,
        initial_rev,
        "unsaved didChange must not commit or bump session rev"
    );

    // 2. Closing buffer without saving auto-aborts the StreamPc overlay cleanly.
    lsp.handle_message(json!({
        "jsonrpc": "2.0",
        "method": "textDocument/didClose",
        "params": { "textDocument": { "uri": ui_uri } }
    }));
    assert_eq!(
        server.store().read_pc_file(&sid, "ui.pc").unwrap().as_deref(),
        Some(ui_v1),
        "didClose must abort ephemeral stream without mutating committed ui.pc"
    );

    // 3. Re-open, edit, and didSave -> commits over gRPC StreamPc.
    let ui_v2 = ui_v1.replace("\"ok\"", "\"saved-live\"");
    lsp.handle_message(json!({
        "jsonrpc": "2.0",
        "method": "textDocument/didOpen",
        "params": {
            "textDocument": {
                "uri": ui_uri,
                "languageId": "paperclip",
                "version": 1,
                "text": ui_v1,
            }
        }
    }));
    lsp.handle_message(json!({
        "jsonrpc": "2.0",
        "method": "textDocument/didChange",
        "params": {
            "textDocument": { "uri": ui_uri, "version": 2 },
            "contentChanges": [{ "text": ui_v2 }]
        }
    }));
    lsp.handle_message(json!({
        "jsonrpc": "2.0",
        "method": "textDocument/didSave",
        "params": {
            "textDocument": { "uri": ui_uri },
            "text": ui_v2,
        }
    }));
    std::fs::write(&ui_abs, &ui_v2).unwrap();
    assert_eq!(
        server.store().read_pc_file(&sid, "ui.pc").unwrap().as_deref(),
        Some(ui_v2.as_str()),
        "didSave must commit via StreamPc"
    );

    // 4. textDocument/rename on `Badge` -> `Pill` dry-run validates via gRPC RefactorPc WITHOUT
    //    mutating Studio prematurely (so cancelling VS Code's rename preview never corrupts Studio)!
    let rev_before_rename = server.store().snapshot(&sid).unwrap().0;
    let rename_out = lsp.handle_message(json!({
        "jsonrpc": "2.0",
        "id": 2,
        "method": "textDocument/rename",
        "params": {
            "textDocument": { "uri": ui_uri },
            "position": { "line": 2, "character": 18 },
            "newName": "Pill",
        }
    }));
    assert!(
        rename_out[0].get("error").is_none(),
        "textDocument/rename failed: {}",
        rename_out[0]
    );
    let changes = rename_out[0]["result"]["changes"].as_object().unwrap();
    assert!(changes.contains_key(&ui_uri), "expected WorkspaceEdit for ui.pc");
    assert!(changes.contains_key(&page_uri), "expected WorkspaceEdit for page.pc");
    assert_eq!(
        server.store().snapshot(&sid).unwrap().0,
        rev_before_rename,
        "textDocument/rename must dry-run only and not prematurely mutate Studio before editor accepts"
    );

    // 4b. Explicit paperclip/applyRefactor commits atomically via gRPC RefactorPc!
    let apply_out = lsp.handle_message(json!({
        "jsonrpc": "2.0",
        "id": 21,
        "method": "paperclip/applyRefactor",
        "params": {
            "uri": ui_uri,
            "op": {
                "op": "renameComponent",
                "file": "ui.pc",
                "old_name": "Badge",
                "new_name": "Pill",
            }
        }
    }));
    assert!(
        apply_out[0].get("error").is_none(),
        "paperclip/applyRefactor failed: {}",
        apply_out[0]
    );
    let studio_ui = server.store().read_pc_file(&sid, "ui.pc").unwrap().unwrap();
    let studio_page = server.store().read_pc_file(&sid, "page.pc").unwrap().unwrap();
    assert!(studio_ui.contains("public component Pill"), "{studio_ui}");
    assert!(studio_page.contains("ui.Pill"), "{studio_page}");

    // Sync disk files as editor would after applying WorkspaceEdit, then test willRenameFiles.
    std::fs::write(&ui_abs, &studio_ui).unwrap();
    std::fs::write(&page_abs, &studio_page).unwrap();
    lsp.handle_message(json!({
        "jsonrpc": "2.0",
        "method": "textDocument/didChange",
        "params": {
            "textDocument": { "uri": ui_uri, "version": 3 },
            "contentChanges": [{ "text": studio_ui }]
        }
    }));

    // 5. workspace/willRenameFiles dry-run validates without mutating Studio; workspace/didRenameFiles
    //    commits the confirmed file move (`ui.pc` -> `components/ui.pc`) via gRPC RefactorPc!
    let new_ui_abs = proj_dir.join("pc").join("components").join("ui.pc");
    let new_ui_uri = path_to_uri(&new_ui_abs.to_string_lossy());
    let rev_before_file_rename = server.store().snapshot(&sid).unwrap().0;
    let will_rename_out = lsp.handle_message(json!({
        "jsonrpc": "2.0",
        "id": 3,
        "method": "workspace/willRenameFiles",
        "params": {
            "files": [{
                "oldUri": ui_uri,
                "newUri": new_ui_uri,
            }]
        }
    }));
    assert!(
        will_rename_out[0].get("error").is_none(),
        "workspace/willRenameFiles failed: {}",
        will_rename_out[0]
    );
    let file_changes = will_rename_out[0]["result"]["changes"].as_object().unwrap();
    let page_edits = file_changes
        .get(&page_uri)
        .and_then(|v| v.as_array())
        .expect("expected import rewrite edit on page.pc");
    assert!(
        page_edits[0]["newText"]
            .as_str()
            .unwrap()
            .contains("./components/ui.pc"),
        "page.pc edit must rewrite import path: {:?}",
        page_edits
    );
    assert_eq!(
        server.store().snapshot(&sid).unwrap().0,
        rev_before_file_rename,
        "willRenameFiles must dry-run only and not mutate Studio before rename completes"
    );

    // Editor confirms rename on disk and sends workspace/didRenameFiles -> commits to Studio!
    lsp.handle_message(json!({
        "jsonrpc": "2.0",
        "method": "workspace/didRenameFiles",
        "params": {
            "files": [{
                "oldUri": ui_uri,
                "newUri": new_ui_uri,
            }]
        }
    }));

    // Studio session must now reflect the renamed file and updated importer!
    let studio_page_after = server.store().read_pc_file(&sid, "page.pc").unwrap().unwrap();
    assert!(
        studio_page_after.contains("./components/ui.pc"),
        "Studio session page.pc must have updated import: {studio_page_after}"
    );
    assert!(
        server
            .store()
            .read_pc_file(&sid, "components/ui.pc")
            .unwrap()
            .is_some(),
        "Studio session must contain moved components/ui.pc"
    );
}
