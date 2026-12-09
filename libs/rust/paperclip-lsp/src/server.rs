//! Core `LspServer` JSON-RPC 2.0 dispatcher driving Paperclip v2 IDE features.

use std::io::{BufRead, Write};
use std::path::PathBuf;

use serde_json::{json, Value};

use crate::actions::code_actions;
use crate::colors::{color_presentations, document_colors};
use crate::completion::complete;
use crate::diagnostics::compute_diagnostics;
use crate::navigation::{
    apply_graph_op_workspace_edit, goto_definition, hover, prepare_rename, rename, rename_graph_op,
    will_rename_files_edit,
};
use crate::protocol::{
    jsonrpc_error, jsonrpc_notification, jsonrpc_response, read_message, write_message, LspColor,
    Position, Range,
};
use crate::studio_bridge::{StudioBridgeClient, StudioBridgeConfig};
use crate::symbols::{code_lenses, document_symbols, format_document};
use crate::text_index::{normalize_path, uri_to_path};
use crate::workspace::Workspace;

pub struct LspServer {
    pub workspace: Workspace,
    pub studio: Option<StudioBridgeClient>,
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
        Self::with_registry(paperclip::TargetSchemaRegistry::new())
    }

    pub fn with_registry(registry: paperclip::TargetSchemaRegistry) -> Self {
        Self::with_registries(registry, paperclip::LinterRegistry::new())
    }

    pub fn with_registries(
        registry: paperclip::TargetSchemaRegistry,
        linters: paperclip::LinterRegistry,
    ) -> Self {
        Self {
            workspace: Workspace::with_registries(registry, linters),
            studio: None,
            shutdown_requested: false,
            should_exit: false,
        }
    }

    /// Attach a live Dotwork Studio gRPC client (`StreamPc` + `RefactorPc`).
    pub fn connect_studio(&mut self, config: StudioBridgeConfig) -> Result<(), String> {
        self.studio = Some(StudioBridgeClient::new(config)?);
        Ok(())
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
                self.configure_studio_from_init(&params);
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
                        },
                        "workspace": {
                            "fileOperations": {
                                "willRename": {
                                    "filters": [
                                        {
                                            "scheme": "file",
                                            "pattern": { "glob": "**/*.pc", "matches": "file" }
                                        }
                                    ]
                                },
                                "didRename": {
                                    "filters": [
                                        {
                                            "scheme": "file",
                                            "pattern": { "glob": "**/*.pc", "matches": "file" }
                                        }
                                    ]
                                }
                            }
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
                self.handle_rename(&path, pos, new_name)
            }),
            "workspace/willRenameFiles" => respond(id, || self.handle_will_rename_files(&params)),
            "workspace/didRenameFiles" => {
                self.handle_did_rename_files(&params);
                Vec::new()
            }
            "paperclip/connectStudio" => {
                let res = self.handle_connect_studio(&params);
                if let Some(req_id) = id {
                    match res {
                        Ok(val) => vec![jsonrpc_response(req_id, val)],
                        Err(msg) => vec![jsonrpc_error(req_id, -32602, msg)],
                    }
                } else {
                    Vec::new()
                }
            }
            "paperclip/applyRefactor" => respond(id, || self.handle_apply_refactor(&params)),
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

    fn configure_studio_from_init(&mut self, params: &Value) {
        let init_opts = params.get("initializationOptions");
        let endpoint = init_opts
            .and_then(|o| {
                o.get("wsEndpoint")
                    .or_else(|| o.get("studioEndpoint"))
                    .or_else(|| o.get("endpoint"))
                    .or_else(|| o.get("grpcEndpoint"))
                    .or_else(|| o.get("grpcAddr"))
            })
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string);
        let session_id = init_opts
            .and_then(|o| o.get("sessionId"))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string);
        let pc_root = init_opts
            .and_then(|o| o.get("pcRoot"))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(PathBuf::from);

        let config = if let Some(endpoint) = endpoint {
            Some(StudioBridgeConfig {
                endpoint,
                session_id,
                pc_root,
            })
        } else {
            StudioBridgeConfig::from_env()
        };

        if let Some(cfg) = config {
            let _ = self.connect_studio(cfg);
        }
    }

    fn handle_connect_studio(&mut self, params: &Value) -> Result<Value, String> {
        let endpoint = params
            .get("wsEndpoint")
            .or_else(|| params.get("studioEndpoint"))
            .or_else(|| params.get("endpoint"))
            .or_else(|| params.get("grpcEndpoint"))
            .or_else(|| params.get("grpcAddr"))
            .and_then(Value::as_str)
            .map(str::trim)
            .unwrap_or("");
        if endpoint.is_empty() {
            self.studio = None;
            return Ok(json!({ "connected": false }));
        }
        let session_id = params
            .get("sessionId")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string);
        let pc_root = params
            .get("pcRoot")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(PathBuf::from);
        self.connect_studio(StudioBridgeConfig {
            endpoint: endpoint.to_string(),
            session_id,
            pc_root,
        })?;
        let (connected, resolved_sid, error) = match self.studio.as_mut() {
            Some(studio) => match studio.probe_connection() {
                Ok(sid) => (true, Some(sid), None),
                Err(err) => (false, studio.session_id().map(str::to_string), Some(err)),
            },
            None => (false, None, None),
        };
        Ok(json!({
            "connected": connected,
            "endpoint": self.studio.as_ref().map(|s| s.endpoint()).unwrap_or(endpoint),
            "sessionId": resolved_sid,
            "error": error,
        }))
    }

    fn handle_rename(
        &mut self,
        path: &str,
        pos: Position,
        new_name: &str,
    ) -> Result<Value, String> {
        // Compute local LSP WorkspaceEdit first so invalid symbols/names fail fast.
        let edit = rename(&mut self.workspace, path, pos, new_name)?;

        // When connected to a live Studio gRPC server and the file belongs to its session root,
        // run a dry-run validation via `RefactorPc(dry_run: true)` so Studio validates locks and
        // graph invariants BEFORE the editor applies the rename — without mutating Studio
        // prematurely (preserving single-authority ownership so cancelling VS Code's rename
        // preview never corrupts Studio, and accepting+saving syncs once cleanly via `StreamPc`).
        let roots = self.workspace.workspace_roots.clone();
        let in_studio_scope = self
            .studio
            .as_mut()
            .and_then(|s| s.rel_pc_path_checked(path, &roots))
            .is_some();
        if in_studio_scope {
            let mut out_of_scope_owner: Option<String> = None;
            let op = {
                let studio_ref = self.studio.as_ref().unwrap();
                rename_graph_op(&mut self.workspace, path, pos, new_name, |abs| {
                    match studio_ref.rel_pc_path(abs, &roots) {
                        Some(rel) => rel,
                        None => {
                            out_of_scope_owner = Some(abs.to_string());
                            String::new()
                        }
                    }
                })?
            };
            if let Some(owner) = out_of_scope_owner {
                return Err(format!(
                    "cannot validate Studio rename: symbol owner `{owner}` is outside the connected Studio session root"
                ));
            }
            let studio = self.studio.as_mut().unwrap();
            let dry = studio.refactor_pc(&op, true, 0)?;
            if !dry.ok {
                return Err(if dry.error.is_empty() {
                    "Studio RefactorPc dry-run rejected rename".to_string()
                } else {
                    dry.error
                });
            }
        }

        Ok(serde_json::to_value(edit).unwrap_or(Value::Null))
    }

    fn handle_will_rename_files(&mut self, params: &Value) -> Result<Value, String> {
        let files = params
            .get("files")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        let mut renames: Vec<(String, String)> = Vec::new();
        for item in &files {
            let Some(old_uri) = item.get("oldUri").and_then(Value::as_str) else {
                continue;
            };
            let Some(new_uri) = item.get("newUri").and_then(Value::as_str) else {
                continue;
            };
            let old_path = uri_to_path(old_uri);
            let new_path = uri_to_path(new_uri);
            if old_path.ends_with(".pc") && new_path.ends_with(".pc") {
                renames.push((old_path, new_path));
            }
        }
        if renames.is_empty() {
            return Ok(json!({ "changes": {} }));
        }

        // Compute local LSP edits first so invalid paths fail fast before querying Studio.
        let edit = will_rename_files_edit(&mut self.workspace, &renames)?;

        // Dry-run validate ONLY in `willRenameFiles` (never mutate Studio prematurely before the
        // rename actually commits — VS Code may still cancel preview or time out participants!).
        // Actual Studio `RenameFile` commits happen in `workspace/didRenameFiles` after the rename.
        if let Some(studio) = self.studio.as_mut() {
            let roots = self.workspace.workspace_roots.clone();
            for (old_abs, new_abs) in &renames {
                let from_rel = studio.rel_pc_path_checked(old_abs, &roots);
                let to_rel = studio.rel_pc_path_checked(new_abs, &roots);
                match (from_rel, to_rel) {
                    (Some(from_file), Some(to_file)) if from_file != to_file => {
                        let op = paperclip::GraphMutationOp::RenameFile { from_file, to_file };
                        let dry = studio.refactor_pc(&op, true, 0)?;
                        if !dry.ok {
                            return Err(if dry.error.is_empty() {
                                "Studio RefactorPc dry-run rejected file rename".to_string()
                            } else {
                                dry.error
                            });
                        }
                    }
                    (Some(_), None) | (None, Some(_)) => {
                        return Err(format!(
                            "cannot move `{old_abs}` -> `{new_abs}` across the connected Studio session boundary"
                        ));
                    }
                    _ => {}
                }
            }
        }

        Ok(serde_json::to_value(edit).unwrap_or(Value::Null))
    }

    /// Commit confirmed `.pc` file renames to Studio via `RefactorPc(dry_run: false)` AFTER the
    /// editor has actually performed the rename on disk (`workspace/didRenameFiles`), aborting any
    /// stale `StreamPc` overlay on the old path and chaining `expected_rev`.
    fn handle_did_rename_files(&mut self, params: &Value) {
        let Some(studio) = self.studio.as_mut() else {
            return;
        };
        let files = params
            .get("files")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        let roots = self.workspace.workspace_roots.clone();
        let mut next_rev = 0u64;
        for item in &files {
            let (Some(old_uri), Some(new_uri)) = (
                item.get("oldUri").and_then(Value::as_str),
                item.get("newUri").and_then(Value::as_str),
            ) else {
                continue;
            };
            let old_abs = uri_to_path(old_uri);
            let new_abs = uri_to_path(new_uri);
            if !old_abs.ends_with(".pc") || !new_abs.ends_with(".pc") {
                continue;
            }
            if let (Some(from_file), Some(to_file)) = (
                studio.rel_pc_path_checked(&old_abs, &roots),
                studio.rel_pc_path_checked(&new_abs, &roots),
            ) {
                if from_file == to_file {
                    continue;
                }
                let _ = studio.stream_pc(&from_file, "abort", "");
                let op = paperclip::GraphMutationOp::RenameFile { from_file, to_file };
                if let Ok(committed) = studio.refactor_pc(&op, false, next_rev) {
                    if committed.ok {
                        next_rev = committed.rev;
                    }
                }
            }
        }
    }

    fn handle_apply_refactor(&mut self, params: &Value) -> Result<Value, String> {
        let op_val = params
            .get("op")
            .ok_or_else(|| "missing `op` in paperclip/applyRefactor".to_string())?;
        let op: paperclip::GraphMutationOp =
            serde_json::from_value(op_val.clone()).map_err(|e| format!("invalid op: {e}"))?;
        let anchor_uri = params
            .get("uri")
            .and_then(Value::as_str)
            .map(uri_to_path)
            .or_else(|| self.workspace.open_docs.keys().next().cloned())
            .unwrap_or_else(|| op.primary_file());

        // Compute local WorkspaceEdit FIRST so invalid ops fail cleanly before committing to Studio.
        let roots = self.workspace.workspace_roots.clone();
        let studio_root = self
            .studio
            .as_ref()
            .and_then(|s| s.authoritative_pc_root().cloned());
        let edit = apply_graph_op_workspace_edit(
            &mut self.workspace,
            &anchor_uri,
            |rel| {
                if let Some(ref sroot) = studio_root {
                    let direct = sroot.join(rel);
                    if direct.is_file() || sroot.is_dir() {
                        return normalize_path(&direct.to_string_lossy());
                    }
                }
                for root in &roots {
                    let pc_candidate = root.join("pc").join(rel);
                    if pc_candidate.is_file() {
                        return normalize_path(&pc_candidate.to_string_lossy());
                    }
                    let direct_candidate = root.join(rel);
                    if direct_candidate.is_file() {
                        return normalize_path(&direct_candidate.to_string_lossy());
                    }
                }
                if let Some(idx) = anchor_uri.find(".dotproj/pc/") {
                    let base = &anchor_uri[..idx + ".dotproj/pc/".len()];
                    return normalize_path(&format!("{base}{rel}"));
                }
                rel.to_string()
            },
            &op,
        )?;

        if let Some(studio) = self.studio.as_mut() {
            let dry = studio.refactor_pc(&op, true, 0)?;
            if !dry.ok {
                return Err(if dry.error.is_empty() {
                    "Studio RefactorPc dry-run failed".to_string()
                } else {
                    dry.error
                });
            }
            let committed = studio.refactor_pc(&op, false, dry.rev)?;
            if !committed.ok {
                return Err(if committed.error.is_empty() {
                    "Studio RefactorPc commit failed".to_string()
                } else {
                    committed.error
                });
            }
        }

        Ok(serde_json::to_value(edit).unwrap_or(Value::Null))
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

        let mut latest_text: Option<String> = None;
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
            latest_text = Some(doc.text.clone());
        }
        let path = uri_to_path(uri);
        if let (Some(text), Some(studio)) = (latest_text.as_deref(), self.studio.as_mut()) {
            if let Some(rel) = studio.rel_pc_path_checked(&path, &self.workspace.workspace_roots) {
                let _ = studio.stream_pc(&rel, "replace", text);
            }
        }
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
        let mut latest_text: Option<String> = None;
        if let Some(text) = params.get("text").and_then(Value::as_str) {
            if let Some(doc) = self.workspace.get_by_uri_mut(uri) {
                let ver = doc.version;
                doc.update_full(ver, text.to_string());
            }
            latest_text = Some(text.to_string());
        } else if let Some(doc) = self.workspace.open_docs.get(&uri_to_path(uri)) {
            latest_text = Some(doc.text.clone());
        }
        let path = uri_to_path(uri);
        let mut out = self.publish_diagnostics_for_and_dependents(&path);
        if let (Some(chunk), Some(studio)) = (latest_text.as_deref(), self.studio.as_mut()) {
            if let Some(rel) = studio.rel_pc_path_checked(&path, &self.workspace.workspace_roots) {
                if let Ok(ack) = studio.stream_pc(&rel, "commit", chunk) {
                    if !ack.refactor_suggestions.is_empty() {
                        out.push(jsonrpc_notification(
                            "paperclip/refactorSuggestions",
                            json!({
                                "uri": uri,
                                "path": rel,
                                "suggestions": ack.refactor_suggestions,
                            }),
                        ));
                    }
                }
            }
        }
        out
    }

    fn handle_did_close(&mut self, params: &Value) -> Vec<Value> {
        let Some(uri) = params
            .get("textDocument")
            .and_then(|td| td.get("uri"))
            .and_then(Value::as_str)
        else {
            return Vec::new();
        };
        let path = uri_to_path(uri);
        if let Some(studio) = self.studio.as_mut() {
            if let Some(rel) = studio.rel_pc_path_checked(&path, &self.workspace.workspace_roots) {
                let _ = studio.stream_pc(&rel, "abort", "");
            }
        }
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
