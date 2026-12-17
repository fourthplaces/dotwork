'use strict';

const cp = require('node:child_process');
const fs = require('node:fs');
const path = require('node:path');
const { fileURLToPath, pathToFileURL } = require('node:url');

/**
 * Locate the `pc-lsp` binary using explicit config, workspace build output, or PATH.
 * @param {{ configuredPath?: string, workspaceRoots?: string[], envPath?: string, platform?: string }} opts
 * @returns {string}
 */
function discoverLspBinary(opts = {}) {
  const configured = (opts.configuredPath || '').trim();
  if (configured) {
    return configured;
  }
  const platform = opts.platform || process.platform;
  const exe = platform === 'win32' ? 'pc-lsp.exe' : 'pc-lsp';
  const roots = opts.workspaceRoots || [];

  for (const root of roots) {
    for (const profile of ['release', 'debug']) {
      const candidate = path.join(root, 'libs', 'rust', 'target', profile, exe);
      if (fs.existsSync(candidate)) {
        return candidate;
      }
    }
  }

  const envPath = opts.envPath ?? process.env.PATH ?? '';
  for (const dir of envPath.split(path.delimiter)) {
    if (!dir) continue;
    const candidate = path.join(dir, exe);
    if (fs.existsSync(candidate)) {
      return candidate;
    }
  }

  return exe;
}

/**
 * Build a Dotwork Studio deep-link URL for CodeLens actions.
 * @param {string} studioUrl
 * @param {string} docUri
 * @param {string} componentName
 * @param {{ view?: string, variants?: string[] }} [options]
 * @returns {string}
 */
function buildStudioUrl(studioUrl, docUri, componentName, options = {}) {
  const base = (studioUrl || 'http://127.0.0.1:8651/studio/').replace(/\/+$/, '');
  const params = new URLSearchParams();
  if (docUri) {
    let filePath = docUri;
    if (docUri.startsWith('file://')) {
      try {
        filePath = fileURLToPath(docUri);
      } catch {
        filePath = docUri;
      }
    }
    params.set('file', filePath);
  }
  if (componentName) {
    params.set('component', componentName);
  }
  if (options.view) {
    params.set('view', options.view);
  }
  if (Array.isArray(options.variants) && options.variants.length > 0) {
    params.set('variants', options.variants.join(','));
  }
  return `${base}/?${params.toString()}`;
}

/**
 * Lightweight zero-dependency stdio JSON-RPC 2.0 `Content-Length` LSP client bridge.
 */
class PaperclipLspClient {
  /**
   * @param {string} command
   * @param {{ cwd?: string, onNotification?: (method: string, params: any) => void, onLog?: (line: string) => void }} [opts]
   */
  constructor(command, opts = {}) {
    this.command = command;
    this.cwd = opts.cwd;
    this.onNotification = opts.onNotification || (() => {});
    this.onLog = opts.onLog || (() => {});
    this.proc = null;
    this.nextId = 1;
    this.pending = new Map();
    this.buffer = Buffer.alloc(0);
  }

  start() {
    this.proc = cp.spawn(this.command, ['--stdio'], {
      cwd: this.cwd,
      stdio: ['pipe', 'pipe', 'pipe'],
    });
    this.proc.stdout.on('data', (chunk) => this._onData(chunk));
    this.proc.stderr.on('data', (chunk) => this.onLog(chunk.toString('utf8')));
    this.proc.on('exit', (code) => {
      for (const { reject } of this.pending.values()) {
        reject(new Error(`pc-lsp exited with code ${code}`));
      }
      this.pending.clear();
    });
    this.proc.on('error', (err) => {
      for (const { reject } of this.pending.values()) {
        reject(err);
      }
      this.pending.clear();
    });
  }

  _onData(chunk) {
    this.buffer = Buffer.concat([this.buffer, chunk]);
    while (true) {
      const headerEnd = this.buffer.indexOf('\r\n\r\n');
      if (headerEnd === -1) return;
      const headerText = this.buffer.subarray(0, headerEnd).toString('ascii');
      const match = /content-length:\s*(\d+)/i.exec(headerText);
      if (!match) {
        this.buffer = this.buffer.subarray(headerEnd + 4);
        continue;
      }
      const length = Number.parseInt(match[1], 10);
      const bodyStart = headerEnd + 4;
      if (this.buffer.length < bodyStart + length) return;
      const bodyBytes = this.buffer.subarray(bodyStart, bodyStart + length);
      this.buffer = this.buffer.subarray(bodyStart + length);
      let msg;
      try {
        msg = JSON.parse(bodyBytes.toString('utf8'));
      } catch (err) {
        this.onLog(`JSON parse error from pc-lsp: ${err.message}`);
        continue;
      }
      if (Object.prototype.hasOwnProperty.call(msg, 'id') && !msg.method) {
        const entry = this.pending.get(msg.id);
        if (entry) {
          this.pending.delete(msg.id);
          if (msg.error) {
            entry.reject(new Error(msg.error.message || 'LSP error'));
          } else {
            entry.resolve(msg.result);
          }
        }
      } else if (msg.method) {
        this.onNotification(msg.method, msg.params);
      }
    }
  }

  _send(payload) {
    if (!this.proc || !this.proc.stdin.writable) {
      throw new Error('pc-lsp stdin is not writable');
    }
    const json = JSON.stringify(payload);
    const bytes = Buffer.byteLength(json, 'utf8');
    this.proc.stdin.write(`Content-Length: ${bytes}\r\n\r\n${json}`, 'utf8');
  }

  request(method, params) {
    const id = this.nextId++;
    return new Promise((resolve, reject) => {
      this.pending.set(id, { resolve, reject });
      try {
        this._send({ jsonrpc: '2.0', id, method, params });
      } catch (err) {
        this.pending.delete(id);
        reject(err);
      }
    });
  }

  notify(method, params) {
    this._send({ jsonrpc: '2.0', method, params });
  }

  async stop() {
    if (!this.proc) return;
    try {
      await this.request('shutdown', null);
      this.notify('exit', null);
    } catch {
      // Ignore shutdown transport errors if process already exited.
    }
    if (this.proc && !this.proc.killed) {
      this.proc.kill();
    }
    this.proc = null;
  }
}

// ---------------------------------------------------------------------------
// VS Code Extension Activation (only loaded when running inside VS Code/Cursor)
// ---------------------------------------------------------------------------

let activeClient = null;

function activate(context) {
  const vscode = require('vscode');
  const output = vscode.window.createOutputChannel('Paperclip LSP');
  const diagnostics = vscode.languages.createDiagnosticCollection('paperclip');
  context.subscriptions.push(output, diagnostics);

  const toVscodePos = (p) => new vscode.Position(p.line, p.character);
  const toVscodeRange = (r) => new vscode.Range(toVscodePos(r.start), toVscodePos(r.end));
  const fromVscodePos = (p) => ({ line: p.line, character: p.character });
  const fromVscodeRange = (r) => ({ start: fromVscodePos(r.start), end: fromVscodePos(r.end) });
  const toWorkspaceEdit = (res) => {
    if (!res) return null;
    const edit = new vscode.WorkspaceEdit();
    let hasEdits = false;
    // Prefer `documentChanges` when present (per LSP spec, never apply both `documentChanges` and `changes`).
    if (Array.isArray(res.documentChanges) && res.documentChanges.length > 0) {
      for (const change of res.documentChanges) {
        if (!change) continue;
        if (change.kind === 'create' && change.uri) {
          edit.createFile(vscode.Uri.parse(change.uri), {
            overwrite: Boolean(change.options && change.options.overwrite),
            ignoreIfExists: Boolean(change.options && change.options.ignoreIfExists),
          });
          hasEdits = true;
        } else if (change.kind === 'rename' && change.oldUri && change.newUri) {
          edit.renameFile(vscode.Uri.parse(change.oldUri), vscode.Uri.parse(change.newUri), {
            overwrite: Boolean(change.options && change.options.overwrite),
            ignoreIfExists: Boolean(change.options && change.options.ignoreIfExists),
          });
          hasEdits = true;
        } else if (change.kind === 'delete' && change.uri) {
          edit.deleteFile(vscode.Uri.parse(change.uri), {
            recursive: Boolean(change.options && change.options.recursive),
            ignoreIfNotExists: Boolean(change.options && change.options.ignoreIfNotExists),
          });
          hasEdits = true;
        } else if (change.textDocument && change.textDocument.uri && Array.isArray(change.edits)) {
          const uri = vscode.Uri.parse(change.textDocument.uri);
          for (const e of change.edits) {
            edit.replace(uri, toVscodeRange(e.range), e.newText);
            hasEdits = true;
          }
        }
      }
      return hasEdits ? edit : null;
    }
    if (res.changes && typeof res.changes === 'object') {
      for (const [uriStr, edits] of Object.entries(res.changes)) {
        const uri = vscode.Uri.parse(uriStr);
        for (const e of edits || []) {
          edit.replace(uri, toVscodeRange(e.range), e.newText);
          hasEdits = true;
        }
      }
    }
    return hasEdits ? edit : null;
  };

  const shownRefactorSuggestions = new Set();

  function collectPcFilesInDir(dirPath, out = []) {
    let entries;
    try {
      entries = fs.readdirSync(dirPath, { withFileTypes: true });
    } catch {
      return out;
    }
    for (const ent of entries) {
      if (ent.name.startsWith('.') || ent.name === 'node_modules' || ent.name === 'target') {
        continue;
      }
      const full = path.join(dirPath, ent.name);
      if (ent.isDirectory()) {
        collectPcFilesInDir(full, out);
      } else if (ent.isFile() && ent.name.endsWith('.pc')) {
        out.push(full);
      }
    }
    return out;
  }

  async function startServer() {
    if (activeClient) {
      await activeClient.stop();
      activeClient = null;
    }
    const cfg = vscode.workspace.getConfiguration('paperclip');
    const folders = (vscode.workspace.workspaceFolders || []).map((f) => f.uri.fsPath);
    const bin = discoverLspBinary({
      configuredPath: cfg.get('lspPath', ''),
      workspaceRoots: folders,
    });
    output.appendLine(`[pc-lsp] starting: ${bin}`);

    const client = new PaperclipLspClient(bin, {
      cwd: folders[0],
      onLog: (line) => output.append(line),
      onNotification: (method, params) => {
        if (method === 'textDocument/publishDiagnostics' && params && params.uri) {
          const uri = vscode.Uri.parse(params.uri);
          const list = (params.diagnostics || []).map((d) => {
            const sev =
              d.severity === 1
                ? vscode.DiagnosticSeverity.Error
                : d.severity === 2
                  ? vscode.DiagnosticSeverity.Warning
                  : vscode.DiagnosticSeverity.Information;
            const diag = new vscode.Diagnostic(toVscodeRange(d.range), d.message, sev);
            diag.source = d.source || 'pc-lsp';
            if (d.code) diag.code = d.code;
            return diag;
          });
          diagnostics.set(uri, list);
        } else if (method === 'paperclip/refactorSuggestions' && params && Array.isArray(params.suggestions)) {
          const anchorDoc = vscode.workspace.textDocuments.find((d) => d.uri.toString() === params.uri);
          const anchorVersion = anchorDoc ? anchorDoc.version : null;
          for (const sugg of params.suggestions) {
            const label = sugg.title || sugg.summary || 'Apply cross-file Paperclip refactor?';
            const dedupeKey = `${params.uri || ''}:${label}:${JSON.stringify(sugg.op || null)}`;
            if (shownRefactorSuggestions.has(dedupeKey)) continue;
            shownRefactorSuggestions.add(dedupeKey);
            void vscode.window.showInformationMessage(label, 'Apply Refactor').then(async (choice) => {
              shownRefactorSuggestions.delete(dedupeKey);
              if (choice !== 'Apply Refactor' || !activeClient || !sugg.op) return;
              if (anchorVersion !== null) {
                const liveDoc = vscode.workspace.textDocuments.find((d) => d.uri.toString() === params.uri);
                if (liveDoc && liveDoc.version !== anchorVersion) {
                  vscode.window.showWarningMessage(
                    'Document changed since refactor suggestion was created — save again to refresh.',
                  );
                  return;
                }
              }
              try {
                const editRes = await activeClient.request('paperclip/applyRefactor', {
                  uri: params.uri,
                  op: sugg.op,
                });
                const wsEdit = toWorkspaceEdit(editRes);
                if (wsEdit) {
                  const applied = await vscode.workspace.applyEdit(wsEdit);
                  if (!applied) {
                    vscode.window.showErrorMessage('Paperclip refactor edits could not be applied to workspace.');
                  }
                }
              } catch (err) {
                vscode.window.showErrorMessage(`Paperclip refactor failed: ${err.message}`);
              }
            });
          }
        }
      },
    });
    client.start();
    activeClient = client;

    const studioEndpoint = (cfg.get('studioEndpoint', '') || '').trim();
    const sessionId = (cfg.get('sessionId', '') || '').trim();
    await client.request('initialize', {
      processId: process.pid,
      rootUri: folders[0] ? pathToFileURL(folders[0]).toString() : null,
      workspaceFolders: folders.map((f) => ({
        uri: pathToFileURL(f).toString(),
        name: path.basename(f),
      })),
      initializationOptions: {
        ...(studioEndpoint ? { studioEndpoint } : {}),
        ...(sessionId ? { sessionId } : {}),
      },
      capabilities: {},
    });
    client.notify('initialized', {});

    for (const doc of vscode.workspace.textDocuments) {
      if (doc.languageId === 'paperclip') {
        client.notify('textDocument/didOpen', {
          textDocument: {
            uri: doc.uri.toString(),
            languageId: 'paperclip',
            version: doc.version,
            text: doc.getText(),
          },
        });
      }
    }
  }

  const selector = { language: 'paperclip', scheme: 'file' };

  context.subscriptions.push(
    vscode.workspace.onDidOpenTextDocument((doc) => {
      if (doc.languageId !== 'paperclip' || !activeClient) return;
      activeClient.notify('textDocument/didOpen', {
        textDocument: {
          uri: doc.uri.toString(),
          languageId: 'paperclip',
          version: doc.version,
          text: doc.getText(),
        },
      });
    }),
    vscode.workspace.onDidChangeTextDocument((ev) => {
      if (ev.document.languageId !== 'paperclip' || !activeClient) return;
      activeClient.notify('textDocument/didChange', {
        textDocument: { uri: ev.document.uri.toString(), version: ev.document.version },
        contentChanges: [{ text: ev.document.getText() }],
      });
    }),
    vscode.workspace.onDidSaveTextDocument((doc) => {
      if (doc.languageId !== 'paperclip' || !activeClient) return;
      activeClient.notify('textDocument/didSave', {
        textDocument: { uri: doc.uri.toString() },
        text: doc.getText(),
      });
    }),
    vscode.workspace.onDidCloseTextDocument((doc) => {
      if (doc.languageId !== 'paperclip' || !activeClient) return;
      activeClient.notify('textDocument/didClose', {
        textDocument: { uri: doc.uri.toString() },
      });
    }),
    vscode.languages.registerCompletionItemProvider(
      selector,
      {
        async provideCompletionItems(doc, pos) {
          if (!activeClient) return [];
          const items = await activeClient.request('textDocument/completion', {
            textDocument: { uri: doc.uri.toString() },
            position: fromVscodePos(pos),
          });
          return (items || []).map((it) => {
            const ci = new vscode.CompletionItem(it.label, Math.max(0, (it.kind || 1) - 1));
            if (it.detail) ci.detail = it.detail;
            if (it.documentation && it.documentation.value) {
              ci.documentation = new vscode.MarkdownString(it.documentation.value);
            }
            if (it.insertText) ci.insertText = it.insertText;
            if (it.sortText) ci.sortText = it.sortText;
            return ci;
          });
        },
      },
      '.',
      ':',
      '(',
      '"',
      '/',
      '@',
      '#',
    ),
    vscode.languages.registerHoverProvider(selector, {
      async provideHover(doc, pos) {
        if (!activeClient) return null;
        const res = await activeClient.request('textDocument/hover', {
          textDocument: { uri: doc.uri.toString() },
          position: fromVscodePos(pos),
        });
        if (!res || !res.contents) return null;
        return new vscode.Hover(
          new vscode.MarkdownString(res.contents.value || ''),
          res.range ? toVscodeRange(res.range) : undefined,
        );
      },
    }),
    vscode.languages.registerDefinitionProvider(selector, {
      async provideDefinition(doc, pos) {
        if (!activeClient) return null;
        const res = await activeClient.request('textDocument/definition', {
          textDocument: { uri: doc.uri.toString() },
          position: fromVscodePos(pos),
        });
        if (!res || !res.uri) return null;
        return new vscode.Location(vscode.Uri.parse(res.uri), toVscodeRange(res.range));
      },
    }),
    vscode.languages.registerColorProvider(selector, {
      async provideDocumentColors(doc) {
        if (!activeClient) return [];
        const res = await activeClient.request('textDocument/documentColor', {
          textDocument: { uri: doc.uri.toString() },
        });
        return (res || []).map(
          (c) =>
            new vscode.ColorInformation(
              toVscodeRange(c.range),
              new vscode.Color(c.color.red, c.color.green, c.color.blue, c.color.alpha),
            ),
        );
      },
      async provideColorPresentations(color, ctx) {
        if (!activeClient) return [];
        const res = await activeClient.request('textDocument/colorPresentation', {
          textDocument: { uri: ctx.document.uri.toString() },
          color: { red: color.red, green: color.green, blue: color.blue, alpha: color.alpha },
          range: fromVscodeRange(ctx.range),
        });
        return (res || []).map((p) => {
          const cpItem = new vscode.ColorPresentation(p.label);
          if (p.textEdit) {
            cpItem.textEdit = vscode.TextEdit.replace(
              toVscodeRange(p.textEdit.range),
              p.textEdit.newText,
            );
          }
          return cpItem;
        });
      },
    }),
    vscode.languages.registerRenameProvider(selector, {
      async prepareRename(doc, pos) {
        if (!activeClient) return null;
        const res = await activeClient.request('textDocument/prepareRename', {
          textDocument: { uri: doc.uri.toString() },
          position: fromVscodePos(pos),
        });
        if (!res || !res.range) throw new Error('Cannot rename symbol at cursor');
        return { range: toVscodeRange(res.range), placeholder: res.placeholder };
      },
      async provideRenameEdits(doc, pos, newName) {
        if (!activeClient) return null;
        const res = await activeClient.request('textDocument/rename', {
          textDocument: { uri: doc.uri.toString() },
          position: fromVscodePos(pos),
          newName,
        });
        return toWorkspaceEdit(res);
      },
    }),
    vscode.workspace.onWillRenameFiles((ev) => {
      if (!activeClient) return;
      const pcFiles = [];
      for (const f of ev.files) {
        const oldFs = f.oldUri.fsPath;
        const newFs = f.newUri.fsPath;
        if (oldFs.endsWith('.pc') && newFs.endsWith('.pc')) {
          pcFiles.push({ oldUri: f.oldUri.toString(), newUri: f.newUri.toString() });
        } else {
          try {
            if (fs.existsSync(oldFs) && fs.statSync(oldFs).isDirectory()) {
              for (const childOld of collectPcFilesInDir(oldFs)) {
                const rel = path.relative(oldFs, childOld);
                const childNew = path.join(newFs, rel);
                pcFiles.push({
                  oldUri: pathToFileURL(childOld).toString(),
                  newUri: pathToFileURL(childNew).toString(),
                });
              }
            }
          } catch {
            // Ignore stat errors on virtual/inaccessible paths.
          }
        }
      }
      if (pcFiles.length === 0) return;
      ev.waitUntil(
        activeClient
          .request('workspace/willRenameFiles', { files: pcFiles })
          .then((res) => toWorkspaceEdit(res) || new vscode.WorkspaceEdit())
          .catch((err) => {
            output.appendLine(`[pc-lsp] willRenameFiles failed: ${err.message}`);
            return new vscode.WorkspaceEdit();
          }),
      );
    }),
    vscode.workspace.onDidRenameFiles((ev) => {
      if (!activeClient) return;
      const pcFiles = [];
      for (const f of ev.files) {
        const oldFs = f.oldUri.fsPath;
        const newFs = f.newUri.fsPath;
        if (oldFs.endsWith('.pc') && newFs.endsWith('.pc')) {
          pcFiles.push({ oldUri: f.oldUri.toString(), newUri: f.newUri.toString() });
        } else {
          try {
            if (fs.existsSync(newFs) && fs.statSync(newFs).isDirectory()) {
              for (const childNew of collectPcFilesInDir(newFs)) {
                const rel = path.relative(newFs, childNew);
                const childOld = path.join(oldFs, rel);
                pcFiles.push({
                  oldUri: pathToFileURL(childOld).toString(),
                  newUri: pathToFileURL(childNew).toString(),
                });
              }
            }
          } catch {
            // Ignore stat errors on virtual/inaccessible paths.
          }
        }
      }
      if (pcFiles.length === 0) return;
      activeClient.notify('workspace/didRenameFiles', { files: pcFiles });
    }),
    vscode.workspace.onDidChangeConfiguration((ev) => {
      if (!activeClient) return;
      if (
        ev.affectsConfiguration('paperclip.studioEndpoint') ||
        ev.affectsConfiguration('paperclip.sessionId')
      ) {
        const cfg = vscode.workspace.getConfiguration('paperclip');
        void activeClient
          .request('paperclip/connectStudio', {
            studioEndpoint: (cfg.get('studioEndpoint', '') || '').trim(),
            sessionId: (cfg.get('sessionId', '') || '').trim(),
          })
          .then((res) => {
            if (res && res.connected === false && res.error) {
              output.appendLine(`[pc-lsp] connectStudio failed: ${res.error}`);
            }
          })
          .catch((err) => {
            output.appendLine(`[pc-lsp] connectStudio error: ${err.message}`);
          });
      }
    }),
    vscode.languages.registerCodeActionsProvider(selector, {
      async provideCodeActions(doc, range, ctx, token) {
        if (!activeClient || (token && token.isCancellationRequested)) return [];
        const ctxDiags = ctx && Array.isArray(ctx.diagnostics) ? ctx.diagnostics : [];
        const onlyStr = ctx && ctx.only && typeof ctx.only.value === 'string' ? ctx.only.value : null;
        const wantsRefactor = Boolean(onlyStr && (onlyStr.startsWith('refactor') || onlyStr.startsWith('source')));
        if (
          ctxDiags.length === 0 &&
          !wantsRefactor &&
          (!ctx || ctx.triggerKind === vscode.CodeActionTriggerKind.Automatic)
        ) {
          return [];
        }
        const lspDiagnostics = ctxDiags.map((d) => ({
          range: fromVscodeRange(d.range),
          severity:
            d.severity === vscode.DiagnosticSeverity.Error
              ? 1
              : d.severity === vscode.DiagnosticSeverity.Warning
                ? 2
                : d.severity === vscode.DiagnosticSeverity.Information
                  ? 3
                  : 4,
          code: typeof d.code === 'object' && d.code !== null ? d.code.value : d.code,
          source: d.source || 'pc-lsp',
          message: d.message,
        }));
        const res = await activeClient.request('textDocument/codeAction', {
          textDocument: { uri: doc.uri.toString() },
          range: fromVscodeRange(range),
          context: {
            diagnostics: lspDiagnostics,
            ...(onlyStr ? { only: [onlyStr] } : {}),
            ...(ctx && ctx.triggerKind ? { triggerKind: ctx.triggerKind } : {}),
          },
        });
        if (token && token.isCancellationRequested) return [];
        return (res || []).map((a) => {
          const kind =
            typeof a.kind === 'string' && a.kind
              ? vscode.CodeActionKind.Empty.append(a.kind)
              : vscode.CodeActionKind.QuickFix;
          const action = new vscode.CodeAction(a.title, kind);
          if (a.edit) {
            action.edit = toWorkspaceEdit(a.edit);
          }
          if (typeof a.command === 'string') {
            action.command = { title: a.title, command: a.command, arguments: a.arguments };
          } else if (a.command && typeof a.command === 'object' && typeof a.command.command === 'string') {
            action.command = a.command;
          }
          if (Array.isArray(a.diagnostics) && a.diagnostics.length > 0) {
            action.diagnostics = a.diagnostics.map((d) => {
              const sev =
                d.severity === 1
                  ? vscode.DiagnosticSeverity.Error
                  : d.severity === 2
                    ? vscode.DiagnosticSeverity.Warning
                    : vscode.DiagnosticSeverity.Information;
              const diag = new vscode.Diagnostic(toVscodeRange(d.range), d.message, sev);
              if (d.code) diag.code = d.code;
              if (d.source) diag.source = d.source;
              return diag;
            });
          }
          if (a.isPreferred) action.isPreferred = true;
          return action;
        });
      },
    }),
    vscode.languages.registerDocumentFormattingEditProvider(selector, {
      async provideDocumentFormattingEdits(doc) {
        if (!activeClient) return [];
        const res = await activeClient.request('textDocument/formatting', {
          textDocument: { uri: doc.uri.toString() },
          options: { tabSize: 2, insertSpaces: true },
        });
        return (res || []).map((e) =>
          vscode.TextEdit.replace(toVscodeRange(e.range), e.newText),
        );
      },
    }),
    vscode.languages.registerDocumentSymbolProvider(selector, {
      async provideDocumentSymbols(doc) {
        if (!activeClient) return [];
        const res = await activeClient.request('textDocument/documentSymbol', {
          textDocument: { uri: doc.uri.toString() },
        });
        const mapSym = (s) => {
          const ds = new vscode.DocumentSymbol(
            s.name,
            s.detail || '',
            Math.max(0, (s.kind || 1) - 1),
            toVscodeRange(s.range),
            toVscodeRange(s.selectionRange),
          );
          ds.children = (s.children || []).map(mapSym);
          return ds;
        };
        return (res || []).map(mapSym);
      },
    }),
    vscode.languages.registerCodeLensProvider(selector, {
      async provideCodeLenses(doc) {
        if (!activeClient) return [];
        const res = await activeClient.request('textDocument/codeLens', {
          textDocument: { uri: doc.uri.toString() },
        });
        return (res || []).map(
          (l) =>
            new vscode.CodeLens(
              toVscodeRange(l.range),
              l.command
                ? {
                    title: l.command.title,
                    command: l.command.command,
                    arguments: l.command.arguments || [],
                  }
                : undefined,
            ),
        );
      },
    }),
    vscode.commands.registerCommand('paperclip.openInStudio', (uri, componentName) => {
      const studioUrl = vscode.workspace
        .getConfiguration('paperclip')
        .get('studioUrl', 'http://127.0.0.1:8651/studio/');
      const targetUrl = buildStudioUrl(studioUrl, uri, componentName);
      return vscode.env.openExternal(vscode.Uri.parse(targetUrl));
    }),
    vscode.commands.registerCommand(
      'paperclip.previewVariants',
      (uri, componentName, variants) => {
        const studioUrl = vscode.workspace
          .getConfiguration('paperclip')
          .get('studioUrl', 'http://127.0.0.1:8651/studio/');
        const targetUrl = buildStudioUrl(studioUrl, uri, componentName, {
          view: 'variants',
          variants: Array.isArray(variants) ? variants : [],
        });
        return vscode.env.openExternal(vscode.Uri.parse(targetUrl));
      },
    ),
    vscode.commands.registerCommand('paperclip.restartServer', () => startServer()),
  );

  startServer().catch((err) => {
    output.appendLine(`[pc-lsp] failed to start: ${err.message}`);
    vscode.window.showWarningMessage(
      `Paperclip LSP (pc-lsp) failed to start: ${err.message}. Build with: cargo build --release --manifest-path libs/rust/Cargo.toml --bin pc-lsp`,
    );
  });
}

async function deactivate() {
  if (activeClient) {
    await activeClient.stop();
    activeClient = null;
  }
}

module.exports = {
  activate,
  deactivate,
  discoverLspBinary,
  buildStudioUrl,
  PaperclipLspClient,
};
