//! Core `LspServer` JSON-RPC 2.0 dispatcher driving Paperclip v2 IDE features.

use std::io::{BufRead, Write};
use std::path::PathBuf;

use serde_json::{json, Value};

use crate::actions::code_actions;
use crate::colors::{color_presentations, document_colors};
use crate::completion::complete;
use crate::diagnostics::compute_diagnostics;
use crate::navigation::{goto_definition, hover, prepare_rename, rename};
use crate::protocol::{
    jsonrpc_error, jsonrpc_notification, jsonrpc_response, read_message, write_message, LspColor,
    Position, Range,
};
use crate::symbols::{code_lenses, document_symbols, format_document};
use crate::text_index::uri_to_path;
use crate::workspace::Workspace;

pub struct LspServer {
    pub workspace: Workspace,
    pub shutdown_requested: bool,
    pub should_exit: bool,
}

impl Default for LspServer {
    fn default() -> Self {
        Self::new()
    }
}

impl LspServer {
    pub fn new() -> Self {
        Self {
            workspace: Workspace::new(),
            shutdown_requested: false,
            should_exit: false,
        }
    }

    pub fn exit_code(&self) -> u8 {
        if self.shutdown_requested {
            0
        } else {
            1
        }
    }

    /// Run a blocking stdio LSP message loop until `exit` or EOF.
    pub fn run_stdio<R: BufRead, W: Write>(
        &mut self,
        reader: &mut R,
        writer: &mut W,
    ) -> std::io::Result<u8> {
        while let Some(msg) = read_message(reader)? {
            let outbound = self.handle_message(msg);
            for out in outbound {
                write_message(writer, &out)?;
            }
            if self.should_exit {
                break;
            }
        }
        Ok(self.exit_code())
    }

    /// Handle one decoded JSON-RPC 2.0 request or notification and return zero or more
    /// outbound JSON-RPC messages (responses and/or `publishDiagnostics` notifications).
    pub fn handle_message(&mut self, msg: Value) -> Vec<Value> {
        let method = msg
            .get("method")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string();
        let id = msg.get("id").cloned();
        let params = msg.get("params").cloned().unwrap_or(Value::Null);

        match method.as_str() {
            "initialize" => {
                self.ingest_workspace_roots(&params);
                let result = json!({
                    "capabilities": {
                        "textDocumentSync": {
                            "openClose": true,
                            "change": 1,
                            "save": { "includeText": true }
                        },
                        "completionProvider": {
                            "triggerCharacters": [".", ":", "(", "\"", "/", "@", "#"],
                            "resolveProvider": false
                        },
                        "hoverProvider": true,
                        "definitionProvider": true,
                        "colorProvider": true,
                        "renameProvider": {
                            "prepareProvider": true
                        },
                        "documentFormattingProvider": true,
                        "documentSymbolProvider": true,
                        "codeLensProvider": {
                            "resolveProvider": false
                        },
                        "codeActionProvider": {
                            "codeActionKinds": ["quickfix"]
                        }
                    },
                    "serverInfo": {
                        "name": "pc-lsp",
                        "version": env!("CARGO_PKG_VERSION")
                    }
                });
                id.map(|i| vec![jsonrpc_response(i, result)])
                    .unwrap_or_default()
            }
            "initialized" => Vec::new(),
            "shutdown" => {
                self.shutdown_requested = true;
                id.map(|i| vec![jsonrpc_response(i, Value::Null)])
                    .unwrap_or_default()
            }
            "exit" => {
                self.should_exit = true;
                Vec::new()
            }
            "textDocument/didOpen" => self.handle_did_open(&params),
            "textDocument/didChange" => self.handle_did_change(&params),
            "textDocument/didSave" => self.handle_did_save(&params),
            "textDocument/didClose" => self.handle_did_close(&params),

            "textDocument/completion" => respond(id, || {
                let (uri, pos) = parse_text_doc_position(&params)?;
                let path = uri_to_path(&uri);
                let items = complete(&mut self.workspace, &path, pos);
                Ok(serde_json::to_value(items).unwrap_or(Value::Array(Vec::new())))
            }),
            "textDocument/documentColor" => respond(id, || {
                let uri = parse_text_doc_uri(&params)?;
                let path = uri_to_path(&uri);
                let colors = document_colors(&mut self.workspace, &path);
                Ok(serde_json::to_value(colors).unwrap_or(Value::Array(Vec::new())))
            }),
            "textDocument/colorPresentation" => respond(id, || {
                let uri = parse_text_doc_uri(&params)?;
                let path = uri_to_path(&uri);
                let color: LspColor = serde_json::from_value(
                    params.get("color").cloned().unwrap_or(Value::Null),
                )
                .map_err(|e| format!("invalid color param: {e}"))?;
                let range: Range = serde_json::from_value(
                    params.get("range").cloned().unwrap_or(Value::Null),
                )
                .map_err(|e| format!("invalid range param: {e}"))?;
                let pres = color_presentations(&mut self.workspace, &path, color, range);
                Ok(serde_json::to_value(pres).unwrap_or(Value::Array(Vec::new())))
            }),
            "textDocument/hover" => respond(id, || {
                let (uri, pos) = parse_text_doc_position(&params)?;
                let path = uri_to_path(&uri);
                let res = hover(&mut self.workspace, &path, pos);
                Ok(serde_json::to_value(res).unwrap_or(Value::Null))
            }),
            "textDocument/definition" => respond(id, || {
                let (uri, pos) = parse_text_doc_position(&params)?;
                let path = uri_to_path(&uri);
                let res = goto_definition(&mut self.workspace, &path, pos);
                Ok(serde_json::to_value(res).unwrap_or(Value::Null))
            }),
            "textDocument/prepareRename" => respond(id, || {
                let (uri, pos) = parse_text_doc_position(&params)?;
                let path = uri_to_path(&uri);
                let res = prepare_rename(&mut self.workspace, &path, pos);
                Ok(serde_json::to_value(res).unwrap_or(Value::Null))
            }),
            "textDocument/rename" => respond(id, || {
                let (uri, pos) = parse_text_doc_position(&params)?;
                let path = uri_to_path(&uri);
                let new_name = params
                    .get("newName")
                    .and_then(Value::as_str)
                    .ok_or_else(|| "missing `newName`".to_string())?;
                let edit = rename(&mut self.workspace, &path, pos, new_name)?;
                Ok(serde_json::to_value(edit).unwrap_or(Value::Null))
            }),
            "textDocument/formatting" => respond(id, || {
                let uri = parse_text_doc_uri(&params)?;
                let path = uri_to_path(&uri);
                let edits = format_document(&self.workspace, &path);
                Ok(serde_json::to_value(edits).unwrap_or(Value::Array(Vec::new())))
            }),
            "textDocument/documentSymbol" => respond(id, || {
                let uri = parse_text_doc_uri(&params)?;
                let path = uri_to_path(&uri);
                let syms = document_symbols(&mut self.workspace, &path);
                Ok(serde_json::to_value(syms).unwrap_or(Value::Array(Vec::new())))
            }),
            "textDocument/codeLens" => respond(id, || {
                let uri = parse_text_doc_uri(&params)?;
                let path = uri_to_path(&uri);
                let lenses = code_lenses(&mut self.workspace, &path);
                Ok(serde_json::to_value(lenses).unwrap_or(Value::Array(Vec::new())))
            }),
            "textDocument/codeAction" => respond(id, || {
                let uri = parse_text_doc_uri(&params)?;
                let path = uri_to_path(&uri);
                let range: Range = serde_json::from_value(
                    params.get("range").cloned().unwrap_or(Value::Null),
                )
                .unwrap_or_else(|_| Range::point(0, 0));
                let actions = code_actions(&mut self.workspace, &path, range);
                Ok(serde_json::to_value(actions).unwrap_or(Value::Array(Vec::new())))
            }),
            _ => {
                // Reply MethodNotFound to unknown requests; silently ignore unknown notifications (`$/...`).
                if let Some(req_id) = id {
                    vec![jsonrpc_error(
                        req_id,
                        -32601,
                        format!("Method not found: {method}"),
                    )]
                } else {
                    Vec::new()
                }
            }
        }
    }

    fn ingest_workspace_roots(&mut self, params: &Value) {
        if let Some(folders) = params.get("workspaceFolders").and_then(Value::as_array) {
            for folder in folders {
                if let Some(uri) = folder.get("uri").and_then(Value::as_str) {
                    self.workspace.add_root(PathBuf::from(uri_to_path(uri)));
                }
            }
        }
        if let Some(root_uri) = params.get("rootUri").and_then(Value::as_str) {
            self.workspace
                .add_root(PathBuf::from(uri_to_path(root_uri)));
        } else if let Some(root_path) = params.get("rootPath").and_then(Value::as_str) {
            self.workspace.add_root(PathBuf::from(root_path));
        }
    }

    fn handle_did_open(&mut self, params: &Value) -> Vec<Value> {
        let Some(td) = params.get("textDocument") else {
            return Vec::new();
        };
        let Some(uri) = td.get("uri").and_then(Value::as_str) else {
            return Vec::new();
        };
        let version = td.get("version").and_then(Value::as_i64).unwrap_or(0);
        let text = td
            .get("text")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string();
        let path = self.workspace.open(uri.to_string(), version, text);
        self.publish_diagnostics_for_and_dependents(&path)
    }

    fn handle_did_change(&mut self, params: &Value) -> Vec<Value> {
        let Some(td) = params.get("textDocument") else {
            return Vec::new();
        };
        let Some(uri) = td.get("uri").and_then(Value::as_str) else {
            return Vec::new();
        };
        let version = td.get("version").and_then(Value::as_i64).unwrap_or(0);
        let Some(changes) = params.get("contentChanges").and_then(Value::as_array) else {
            return Vec::new();
        };

        if let Some(doc) = self.workspace.get_by_uri_mut(uri) {
            for change in changes {
                let text = change
                    .get("text")
                    .and_then(Value::as_str)
                    .unwrap_or_default();
                if let Some(range_val) = change.get("range") {
                    if let Ok(range) = serde_json::from_value::<Range>(range_val.clone()) {
                        doc.apply_range_edit(version, range, text);
                        continue;
                    }
                }
                doc.update_full(version, text.to_string());
            }
        }
        let path = uri_to_path(uri);
        self.publish_diagnostics_for_and_dependents(&path)
    }

    fn handle_did_save(&mut self, params: &Value) -> Vec<Value> {
        let Some(uri) = params
            .get("textDocument")
            .and_then(|td| td.get("uri"))
            .and_then(Value::as_str)
        else {
            return Vec::new();
        };
        if let Some(text) = params.get("text").and_then(Value::as_str) {
            if let Some(doc) = self.workspace.get_by_uri_mut(uri) {
                let ver = doc.version;
                doc.update_full(ver, text.to_string());
            }
        }
        let path = uri_to_path(uri);
        self.publish_diagnostics_for_and_dependents(&path)
    }

    fn handle_did_close(&mut self, params: &Value) -> Vec<Value> {
        let Some(uri) = params
            .get("textDocument")
            .and_then(|td| td.get("uri"))
            .and_then(Value::as_str)
        else {
            return Vec::new();
        };
        self.workspace.close(uri);
        vec![jsonrpc_notification(
            "textDocument/publishDiagnostics",
            json!({
                "uri": uri,
                "diagnostics": []
            }),
        )]
    }

    /// Publish diagnostics for `changed_path` plus any other open documents (so edits in a
    /// token or style file immediately update diagnostics in open consumer components!).
    fn publish_diagnostics_for_and_dependents(&mut self, changed_path: &str) -> Vec<Value> {
        let mut notifications = Vec::new();
        let mut targets: Vec<String> = vec![changed_path.to_string()];
        for open_path in self.workspace.open_docs.keys() {
            if open_path != changed_path {
                targets.push(open_path.clone());
            }
        }
        for path in targets {
            let Some(doc) = self.workspace.open_docs.get(&path) else {
                continue;
            };
            let uri = doc.uri.clone();
            let version = doc.version;
            let diags = compute_diagnostics(&mut self.workspace, &path);
            notifications.push(jsonrpc_notification(
                "textDocument/publishDiagnostics",
                json!({
                    "uri": uri,
                    "version": version,
                    "diagnostics": diags
                }),
            ));
        }
        notifications
    }
}

fn respond<F>(id: Option<Value>, f: F) -> Vec<Value>
where
    F: FnOnce() -> Result<Value, String>,
{
    let Some(req_id) = id else {
        return Vec::new();
    };
    match f() {
        Ok(val) => vec![jsonrpc_response(req_id, val)],
        Err(msg) => vec![jsonrpc_error(req_id, -32602, msg)],
    }
}

fn parse_text_doc_uri(params: &Value) -> Result<String, String> {
    params
        .get("textDocument")
        .and_then(|td| td.get("uri"))
        .and_then(Value::as_str)
        .map(str::to_string)
        .ok_or_else(|| "missing `textDocument.uri`".to_string())
}

fn parse_text_doc_position(params: &Value) -> Result<(String, Position), String> {
    let uri = parse_text_doc_uri(params)?;
    let pos: Position = serde_json::from_value(
        params.get("position").cloned().unwrap_or(Value::Null),
    )
    .map_err(|e| format!("invalid `position`: {e}"))?;
    Ok((uri, pos))
}
