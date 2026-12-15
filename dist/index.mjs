// libs/vite/src/index.ts
import { execFile } from "node:child_process";
import crypto from "node:crypto";
import fs3 from "node:fs";
import { createRequire as createRequire2 } from "node:module";
import path4 from "node:path";
import { fileURLToPath } from "node:url";
import { promisify } from "node:util";

// libs/bundler-core/src/daemon.ts
import { spawn } from "node:child_process";
import { createHash } from "node:crypto";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
function resolveRepoRoot(projectRoot) {
  const start = fs.existsSync(projectRoot) ? fs.realpathSync(projectRoot) : path.resolve(projectRoot);
  let dir = fs.existsSync(start) && fs.statSync(start).isFile() ? path.dirname(start) : start;
  for (let depth = 0; depth < 8; depth += 1) {
    if (fs.existsSync(path.join(dir, ".git"))) {
      return dir;
    }
    const parent = path.dirname(dir);
    if (parent === dir) break;
    dir = parent;
  }
  if (start.endsWith(".dotproj")) {
    const parent = path.dirname(start);
    return path.basename(parent) === "design" ? path.dirname(parent) : parent;
  }
  return start;
}
function hasStudioEntry(dir) {
  return fs.existsSync(path.join(dir, "embed.html")) || fs.existsSync(path.join(dir, "index.html"));
}
function resolveStudioDir(binaryPath) {
  const candidates = [];
  if (process.env.DOTWORK_STUDIO_DIR) candidates.push(process.env.DOTWORK_STUDIO_DIR);
  if (process.env.DOTWORK_STUDIO_UI_DIR) candidates.push(process.env.DOTWORK_STUDIO_UI_DIR);
  if (binaryPath) {
    const binDir = path.dirname(binaryPath);
    candidates.push(path.join(binDir, "studio"));
    candidates.push(path.join(path.dirname(binDir), "share", "dotwork", "studio"));
  }
  let cur = path.dirname(new URL(import.meta.url).pathname);
  for (let i = 0; i < 6; i += 1) {
    candidates.push(path.join(cur, "designers", "dotwork-web", "dist"));
    candidates.push(path.join(cur, "designers", "dotwork-desktop", "dist"));
    const parent = path.dirname(cur);
    if (parent === cur) break;
    cur = parent;
  }
  candidates.push(path.join(os.homedir(), ".local", "share", "dotwork", "studio"));
  for (const cand of candidates) {
    if (cand && hasStudioEntry(cand)) {
      return cand;
    }
  }
  return null;
}
async function probeStudioUrl(endpoint, token) {
  const studioBase = `${endpoint.replace(/\/+$/, "")}/studio/`;
  try {
    const headers = {};
    if (token) headers.authorization = `Bearer ${token}`;
    const res = await fetch(studioBase, {
      method: "GET",
      headers,
      signal: AbortSignal.timeout(1200)
    });
    if (res.ok) {
      const ct = res.headers.get("content-type") ?? "";
      if (ct.includes("text/html")) {
        return studioBase;
      }
    }
  } catch {
  }
  return void 0;
}
function repoHash(projectRoot) {
  const resolved = fs.existsSync(projectRoot) ? fs.realpathSync(projectRoot) : path.resolve(projectRoot);
  return createHash("sha256").update(resolved).digest("hex").slice(0, 16);
}
function resolveProjectRoot(cwd, explicitProject) {
  if (explicitProject) {
    return path.resolve(cwd, explicitProject);
  }
  let dir = path.resolve(cwd);
  for (let depth = 0; depth < 6; depth += 1) {
    if (fs.existsSync(path.join(dir, "dotwork.toml")) || fs.existsSync(path.join(dir, "project.json"))) {
      return dir;
    }
    const entries = fs.existsSync(dir) ? fs.readdirSync(dir) : [];
    const dotproj = entries.find((e) => e.endsWith(".dotproj"));
    if (dotproj) return path.join(dir, dotproj);
    const designDir = path.join(dir, "design");
    if (fs.existsSync(designDir) && fs.statSync(designDir).isDirectory()) {
      const nested = fs.readdirSync(designDir).find((e) => e.endsWith(".dotproj"));
      if (nested) return path.join(designDir, nested);
    }
    const parent = path.dirname(dir);
    if (parent === dir) break;
    dir = parent;
  }
  return path.resolve(cwd);
}
function resolveDotworkBinary(explicitBinary) {
  const candidates = [];
  if (explicitBinary) candidates.push(explicitBinary);
  if (process.env.DOTWORK_BIN) candidates.push(process.env.DOTWORK_BIN);
  let cur = path.dirname(new URL(import.meta.url).pathname);
  const localBuilt = [];
  for (let i = 0; i < 6; i += 1) {
    for (const rel of [
      "libs/rust/target/release/dotwork-serve",
      "libs/rust/target/debug/dotwork-serve"
    ]) {
      const full = path.join(cur, rel);
      if (fs.existsSync(full)) localBuilt.push(full);
    }
    const parent = path.dirname(cur);
    if (parent === cur) break;
    cur = parent;
  }
  localBuilt.sort((a, b) => fs.statSync(b).mtimeMs - fs.statSync(a).mtimeMs);
  candidates.push(...localBuilt);
  for (const cand of candidates) {
    if (cand && fs.existsSync(cand)) {
      return cand;
    }
  }
  const pathEnv = process.env.PATH ?? "";
  for (const dir of pathEnv.split(path.delimiter)) {
    const full = path.join(dir, process.platform === "win32" ? "dotwork-serve.exe" : "dotwork-serve");
    if (fs.existsSync(full)) return full;
  }
  return null;
}
async function probeHealth(endpoint, token) {
  try {
    const headers = {};
    if (token) headers.authorization = `Bearer ${token}`;
    const res = await fetch(`${endpoint.replace(/\/+$/, "")}/api/dotwork/health`, {
      headers,
      signal: AbortSignal.timeout(1500)
    });
    return res.ok;
  } catch {
    return false;
  }
}
async function openOrAttachSession(endpoint, projectRoot, token, importGitHistory = true) {
  const base = endpoint.replace(/\/+$/, "");
  const headers = { "content-type": "application/json" };
  if (token) headers.authorization = `Bearer ${token}`;
  const explicitSessionId = process.env.DOTWORK_SESSION_ID?.trim();
  if (explicitSessionId) {
    return explicitSessionId;
  }
  try {
    const canonTarget = fs.existsSync(projectRoot) ? fs.realpathSync(projectRoot) : path.resolve(projectRoot);
    const listRes = await fetch(`${base}/api/dotwork/sessions`, {
      headers,
      signal: AbortSignal.timeout(1500)
    });
    if (listRes.ok) {
      const listData = await listRes.json();
      for (const s of listData.sessions ?? []) {
        const sid = s.sessionId ?? s.id;
        const candidatePath = s.projectRoot ?? s.sourcePath;
        if (!sid || !candidatePath) continue;
        const canonCandidate = fs.existsSync(candidatePath) ? fs.realpathSync(candidatePath) : path.resolve(candidatePath);
        if (canonCandidate === canonTarget) {
          return sid;
        }
      }
    }
  } catch {
  }
  const res = await fetch(`${base}/api/dotwork/sessions`, {
    method: "POST",
    headers,
    body: JSON.stringify({ sourcePath: projectRoot })
  });
  if (!res.ok) {
    const text = await res.text();
    throw new Error(`Failed to open Dotwork session for ${projectRoot} (${res.status}): ${text}`);
  }
  const data = await res.json();
  const sessionId = data.sessionId ?? data.id ?? data.session?.id;
  if (!sessionId) {
    throw new Error("Dotwork server returned a session without an id.");
  }
  if (importGitHistory) {
    fetch(`${base}/api/dotwork/sessions/${encodeURIComponent(sessionId)}/history/import-git`, {
      method: "POST",
      headers,
      body: JSON.stringify({ maxCommits: 48, includeBranches: true })
    }).catch(() => {
    });
  }
  return sessionId;
}
async function spawnHeadlessDaemon(binary, projectRoot) {
  return new Promise((resolvePromise, rejectPromise) => {
    const parentRoot = path.dirname(projectRoot);
    const env = { ...process.env };
    if (!env.DOTWORK_STUDIO_DIR && !env.DOTWORK_STUDIO_UI_DIR) {
      const studioDir = resolveStudioDir(binary);
      if (studioDir) {
        env.DOTWORK_STUDIO_DIR = studioDir;
      }
    }
    const proc = spawn(
      binary,
      ["--bind", "127.0.0.1", "--port", "0", "--root", projectRoot, "--root", parentRoot],
      {
        stdio: ["ignore", "pipe", "pipe"],
        env
      }
    );
    let stderrBuf = "";
    let settled = false;
    const timeout = setTimeout(() => {
      if (!settled) {
        settled = true;
        proc.kill("SIGTERM");
        rejectPromise(new Error(`Timed out waiting for dotwork-serve to bind. stderr:
${stderrBuf}`));
      }
    }, 1e4);
    const onChunk = (chunk) => {
      stderrBuf += chunk.toString("utf8");
      const m = stderrBuf.match(/http:\/\/(127\.0\.0\.1:\d+)/);
      if (m && !settled) {
        settled = true;
        clearTimeout(timeout);
        resolvePromise({ endpoint: `http://${m[1]}`, proc });
      }
    };
    proc.stderr?.on("data", onChunk);
    proc.stdout?.on("data", onChunk);
    proc.once("error", (err) => {
      if (!settled) {
        settled = true;
        clearTimeout(timeout);
        rejectPromise(err);
      }
    });
    proc.once("exit", (code) => {
      if (!settled) {
        settled = true;
        clearTimeout(timeout);
        rejectPromise(new Error(`dotwork-serve exited prematurely (code ${code}):
${stderrBuf}`));
      }
    });
  });
}
async function connectOrSpawnDaemon(options) {
  const projectRoot = path.resolve(options.projectRoot);
  const repoRoot = resolveRepoRoot(projectRoot);
  const lockDir = path.join(os.homedir(), ".dotwork", "daemons");
  const lockFile = path.join(lockDir, `${repoHash(projectRoot)}.json`);
  if (options.endpoint) {
    const ok = await probeHealth(options.endpoint, options.token);
    if (!ok) {
      throw new Error(`Configured Dotwork endpoint ${options.endpoint} is not reachable.`);
    }
    const endpoint2 = options.endpoint.replace(/\/+$/, "");
    const sessionId2 = await openOrAttachSession(
      endpoint2,
      projectRoot,
      options.token,
      options.importGitHistory ?? false
    );
    const studioUrl2 = await probeStudioUrl(endpoint2, options.token);
    return {
      endpoint: endpoint2,
      sessionId: sessionId2,
      projectRoot,
      repoRoot,
      studioUrl: studioUrl2,
      token: options.token,
      spawned: false,
      async close() {
      }
    };
  }
  if (fs.existsSync(lockFile)) {
    try {
      const info = JSON.parse(fs.readFileSync(lockFile, "utf8"));
      if (info.endpoint && await probeHealth(info.endpoint, info.token)) {
        const endpoint2 = info.endpoint.replace(/\/+$/, "");
        const sessionId2 = await openOrAttachSession(
          endpoint2,
          projectRoot,
          info.token,
          options.importGitHistory ?? false
        );
        const studioUrl2 = await probeStudioUrl(endpoint2, info.token);
        return {
          endpoint: endpoint2,
          sessionId: sessionId2,
          projectRoot,
          repoRoot,
          studioUrl: studioUrl2,
          token: info.token,
          spawned: false,
          async close() {
          }
        };
      }
    } catch {
    }
  }
  const binary = resolveDotworkBinary(options.binaryPath);
  if (!binary) {
    throw new Error(
      "Could not locate `dotwork-serve`. Build it (`RUSTC_WRAPPER='' cargo build --manifest-path libs/rust/Cargo.toml -p dotwork-server --bin dotwork-serve`) or set `DOTWORK_BIN`."
    );
  }
  const { endpoint, proc } = await spawnHeadlessDaemon(binary, projectRoot);
  const cleanup = () => {
    try {
      if (!proc.killed) proc.kill("SIGTERM");
    } catch {
    }
    try {
      if (fs.existsSync(lockFile)) fs.unlinkSync(lockFile);
    } catch {
    }
  };
  process.once("exit", cleanup);
  let sessionId;
  try {
    sessionId = await openOrAttachSession(
      endpoint,
      projectRoot,
      options.token,
      options.importGitHistory ?? false
    );
  } catch (err) {
    process.removeListener("exit", cleanup);
    cleanup();
    throw err;
  }
  const studioUrl = await probeStudioUrl(endpoint, options.token);
  try {
    fs.mkdirSync(lockDir, { recursive: true });
    fs.writeFileSync(
      lockFile,
      JSON.stringify(
        {
          pid: proc.pid,
          endpoint,
          sessionId,
          projectRoot,
          repoRoot,
          studioUrl,
          startedAt: Date.now()
        },
        null,
        2
      ),
      "utf8"
    );
  } catch {
  }
  return {
    endpoint,
    sessionId,
    projectRoot,
    repoRoot,
    studioUrl,
    token: options.token,
    spawned: true,
    async close() {
      process.removeListener("exit", cleanup);
      cleanup();
    }
  };
}

// libs/bundler-core/src/overlay.ts
import fs2 from "node:fs";
import path2 from "node:path";
var DraftOverlayController = class {
  daemon;
  pcDir;
  refName;
  tokenPrefix;
  mode = "draft";
  manifest = null;
  compileCache = /* @__PURE__ */ new Map();
  listeners = /* @__PURE__ */ new Set();
  sseAbort = null;
  constructor(options) {
    this.daemon = options.daemon;
    this.refName = options.refName ?? "take/live-bar/default";
    this.tokenPrefix = options.tokenPrefix;
    const candidatePcDir = path2.join(options.daemon.projectRoot, "pc");
    this.pcDir = fs2.existsSync(candidatePcDir) && fs2.statSync(candidatePcDir).isDirectory() ? candidatePcDir : options.daemon.projectRoot;
  }
  getMode() {
    return this.mode;
  }
  getManifest() {
    return this.manifest;
  }
  effectiveRefName() {
    if (this.mode === "disk") return "main";
    return this.manifest?.hasDraft ? this.refName : "main";
  }
  effectiveTreeSha() {
    if (this.mode === "disk" || !this.manifest?.hasDraft) {
      return this.manifest?.mainTreeSha256 ?? "main";
    }
    return this.manifest.draftTreeSha256 ?? this.manifest.mainTreeSha256 ?? "draft";
  }
  onUpdate(listener) {
    this.listeners.add(listener);
    return () => this.listeners.delete(listener);
  }
  notify(ev) {
    for (const fn of this.listeners) {
      try {
        fn(ev);
      } catch {
      }
    }
  }
  headers() {
    const h = { "content-type": "application/json" };
    if (this.daemon.token) h.authorization = `Bearer ${this.daemon.token}`;
    return h;
  }
  async refreshManifest() {
    const url = `${this.daemon.endpoint}/api/dotwork/sessions/${encodeURIComponent(this.daemon.sessionId)}/draft/manifest?ref=${encodeURIComponent(this.refName)}`;
    const res = await fetch(url, { headers: this.headers() });
    if (!res.ok) {
      throw new Error(`Failed to fetch draft manifest (${res.status})`);
    }
    const next = await res.json();
    this.manifest = next;
    return next;
  }
  async setCompareMode(mode) {
    this.mode = mode;
    if (!this.manifest) {
      await this.refreshManifest();
    }
    const changedPaths = (this.manifest?.changedPaths ?? []).map((c) => c.path);
    const ev = {
      kind: "compare_toggled",
      treeSha256: this.effectiveTreeSha(),
      mode: this.mode,
      changedPaths
    };
    this.notify(ev);
    return ev;
  }
  /**
   * Resolve an absolute disk path (`foo.pc`, `foo.pc.tsx`, or `foo.pc.css`) inside the tracked
   * Dotwork project into `{ pcRel, kind }`, or `null` if it is outside the `.pc` tree.
   */
  resolvePcTarget(absFilePath) {
    const clean = absFilePath.split("?")[0];
    const resolved = path2.resolve(clean);
    const pcBase = path2.resolve(this.pcDir);
    if (!resolved.startsWith(pcBase + path2.sep)) {
      return null;
    }
    const rel = path2.relative(pcBase, resolved).replace(/\\/g, "/");
    if (rel.endsWith(".pc.tsx")) {
      return { pcRel: rel.slice(0, -4), kind: "tsx" };
    }
    if (rel.endsWith(".pc.css")) {
      return { pcRel: rel.slice(0, -4), kind: "css" };
    }
    if (rel.endsWith(".pc")) {
      return { pcRel: rel, kind: "tsx" };
    }
    return null;
  }
  /**
   * Check whether a non-`.pc` absolute file path has an active virtual Draft Take overlay.
   */
  resolveOverlaidHostPath(absFilePath) {
    if (this.mode === "disk" || !this.manifest?.hasDraft) return null;
    const clean = path2.resolve(absFilePath.split("?")[0]);
    const root = path2.resolve(this.daemon.projectRoot);
    const repoRoot = path2.dirname(root);
    for (const item of this.manifest.changedPaths) {
      if (item.path.startsWith("pc/")) continue;
      const stripped = item.path.startsWith("code/") ? item.path.slice(5) : item.path;
      if (clean === path2.resolve(root, stripped) || clean === path2.resolve(repoRoot, stripped) || clean === path2.resolve(root, item.path)) {
        return item.path;
      }
    }
    return null;
  }
  /**
   * Compile a `.pc` module strictly from `TreeView(effectiveRef)` with dev provenance enabled,
   * memoized by `(pcRel, effectiveTreeSha, cssImportPath)`.
   */
  async compilePc(pcRel, cssImportPath, emitDevProvenance = true, refNameOverride) {
    if (!this.manifest) {
      await this.refreshManifest();
    }
    const refName = refNameOverride?.trim() || this.effectiveRefName();
    const treeSha = refNameOverride?.trim() ? `override:${refName}` : this.effectiveTreeSha();
    const cacheKey = `${pcRel}|${refName}|${treeSha}|${cssImportPath ?? ""}|${emitDevProvenance ? "1" : "0"}`;
    if (!refNameOverride) {
      const hit = this.compileCache.get(cacheKey);
      if (hit) return hit;
    }
    const url = `${this.daemon.endpoint}/api/dotwork/sessions/${encodeURIComponent(this.daemon.sessionId)}/draft/compile-pc`;
    const res = await fetch(url, {
      method: "POST",
      headers: this.headers(),
      body: JSON.stringify({
        pcPath: pcRel,
        refName,
        cssImportPath,
        emitDevProvenance,
        tokenPrefix: this.tokenPrefix
      })
    });
    const compiled = await res.json();
    if (compiled.ok) {
      if (this.compileCache.size > 256) {
        const firstKey = this.compileCache.keys().next().value;
        if (firstKey !== void 0) this.compileCache.delete(firstKey);
      }
      this.compileCache.set(cacheKey, compiled);
    }
    return compiled;
  }
  async readOverlaidFileText(wsPath) {
    const refName = this.effectiveRefName();
    const url = `${this.daemon.endpoint}/api/dotwork/sessions/${encodeURIComponent(this.daemon.sessionId)}/draft/file?ref=${encodeURIComponent(refName)}&path=${encodeURIComponent(wsPath)}`;
    const res = await fetch(url, { headers: this.headers() });
    if (!res.ok) return null;
    return res.text();
  }
  /**
   * Subscribe to live `dotworkd` SSE session events so any draft edit, save, or discard
   * immediately refreshes the overlay manifest and fires surgical bundler HMR invalidation.
   */
  startEventStream() {
    if (this.sseAbort) return;
    const ctrl = new AbortController();
    this.sseAbort = ctrl;
    const url = `${this.daemon.endpoint}/api/dotwork/sessions/${encodeURIComponent(this.daemon.sessionId)}/events`;
    const headers = { accept: "text/event-stream" };
    if (this.daemon.token) headers.authorization = `Bearer ${this.daemon.token}`;
    (async () => {
      try {
        const res = await fetch(url, { headers, signal: ctrl.signal });
        if (!res.ok || !res.body) return;
        const reader = res.body.getReader();
        const decoder = new TextDecoder();
        let buf = "";
        let currentEvent = "";
        while (true) {
          const { done, value } = await reader.read();
          if (done) break;
          buf += decoder.decode(value, { stream: true });
          let idx;
          while ((idx = buf.indexOf("\n")) !== -1) {
            const line = buf.slice(0, idx).trim();
            buf = buf.slice(idx + 1);
            if (!line) {
              currentEvent = "";
              continue;
            }
            if (line.startsWith("event:")) {
              currentEvent = line.slice(6).trim();
            } else if (line.startsWith("data:")) {
              const raw = line.slice(5).trim();
              if (!raw) continue;
              let parsed = null;
              try {
                parsed = JSON.parse(raw);
              } catch {
                continue;
              }
              const evType = parsed.eventType ?? currentEvent;
              if (evType === "reconcile_committed" || evType === "pc_updated" || evType === "pc_files_changed") {
                const payload = parsed.payload ?? parsed;
                const rawPaths = [];
                for (const key of ["changedFiles", "affectedFiles", "changedPaths"]) {
                  const arr = payload[key];
                  if (Array.isArray(arr)) {
                    for (const item of arr) {
                      if (typeof item === "string" && item.trim()) rawPaths.push(item.trim());
                    }
                  }
                }
                for (const key of ["path", "file", "entry"]) {
                  const val = payload[key];
                  if (typeof val === "string" && val.trim()) rawPaths.push(val.trim());
                }
                const normalizedPaths = Array.from(
                  new Set(
                    rawPaths.map((p) => {
                      const clean = p.replace(/^\/+/, "");
                      return clean.endsWith(".pc") && !clean.startsWith("pc/") ? `pc/${clean}` : clean;
                    })
                  )
                );
                if (normalizedPaths.length === 0 && evType === "reconcile_committed") {
                  continue;
                }
                this.compileCache.clear();
                await this.refreshManifest().catch(() => {
                });
                this.notify({
                  kind: "draft_updated",
                  treeSha256: this.effectiveTreeSha(),
                  mode: this.mode,
                  changedPaths: normalizedPaths.length > 0 ? normalizedPaths : (this.manifest?.pcFiles ?? []).map(
                    (p) => p.startsWith("pc/") ? p : `pc/${p}`
                  )
                });
              } else if (evType === "live_draft_updated" || evType === "live_draft_saved" || evType === "live_draft_discarded") {
                const payload = parsed.payload ?? parsed;
                const prevPaths = (this.manifest?.changedPaths ?? []).map((c) => c.path);
                await this.refreshManifest().catch(() => {
                });
                if (evType === "live_draft_updated") {
                  this.mode = "draft";
                } else if (evType === "live_draft_discarded" || evType === "live_draft_saved") {
                  this.mode = "draft";
                }
                const payloadPaths = Array.isArray(payload.changedPaths) ? payload.changedPaths.map(
                  (x) => typeof x === "string" ? x : typeof x === "object" && x !== null && "path" in x ? String(x.path) : ""
                ) : [];
                const mergedPaths = Array.from(
                  new Set([
                    ...prevPaths,
                    ...payloadPaths,
                    ...(this.manifest?.changedPaths ?? []).map((c) => c.path)
                  ].filter(Boolean))
                );
                const liveCssPatch = typeof payload.liveCssPatch === "object" && payload.liveCssPatch !== null ? payload.liveCssPatch : void 0;
                this.notify({
                  kind: evType === "live_draft_saved" ? "draft_saved" : evType === "live_draft_discarded" ? "draft_discarded" : "draft_updated",
                  treeSha256: this.effectiveTreeSha(),
                  mode: this.mode,
                  changedPaths: mergedPaths,
                  liveCssPatch
                });
              }
            }
          }
        }
      } catch {
      }
    })();
  }
  stopEventStream() {
    this.sseAbort?.abort();
    this.sseAbort = null;
  }
};

// libs/bundler-core/src/jsxSourceStamp.ts
import { createRequire } from "node:module";
var cachedTs;
function loadTypeScript() {
  if (cachedTs !== void 0) return cachedTs;
  try {
    const req = createRequire(import.meta.url);
    cachedTs = req("typescript");
  } catch {
    cachedTs = null;
  }
  return cachedTs;
}
function stampWithTsAst(ts, code, cleanFile) {
  const kind = cleanFile.endsWith(".jsx") ? ts.ScriptKind.JSX : ts.ScriptKind.TSX;
  const sf = ts.createSourceFile(cleanFile, code, ts.ScriptTarget.Latest, true, kind);
  const edits = [];
  const visit = (node) => {
    const isOpening = node.kind === ts.SyntaxKind.JsxOpeningElement;
    const isSelfClosing = node.kind === ts.SyntaxKind.JsxSelfClosingElement;
    if ((isOpening || isSelfClosing) && node.tagName) {
      const tagName = node.tagName.kind === ts.SyntaxKind.Identifier ? node.tagName.text ?? "" : node.tagName.getText?.(sf) ?? "";
      if (/^[a-z][a-zA-Z0-9-]*$/.test(tagName)) {
        const props = node.attributes?.properties ?? [];
        const alreadyStamped = props.some((p) => {
          if (p.kind !== ts.SyntaxKind.JsxAttribute || !p.name) return false;
          const attrName = p.name.text ?? p.name.getText?.(sf) ?? "";
          return attrName === "data-dw-src" || attrName === "data-pc-id";
        });
        if (!alreadyStamped) {
          const startPos = node.getStart ? node.getStart(sf) : node.pos;
          const { line } = sf.getLineAndCharacterOfPosition(startPos);
          const insertAt = isSelfClosing ? node.end - 2 : node.end - 1;
          if (insertAt > startPos && insertAt <= code.length) {
            edits.push({
              at: insertAt,
              insert: ` data-dw-src="${cleanFile}:${line + 1}"`
            });
          }
        }
      }
    }
    ts.forEachChild(node, visit);
  };
  visit(sf);
  if (edits.length === 0) return code;
  edits.sort((a, b) => b.at - a.at);
  let out = code;
  for (const { at, insert } of edits) {
    out = out.slice(0, at) + insert + out.slice(at);
  }
  return out;
}
var INTRINSIC_TAG_RE = /<([a-z][a-zA-Z0-9-]*)(?=[\s/>])/g;
function isInsideCommentOrString(src, idx) {
  const prev = idx > 0 ? src[idx - 1] : "";
  if (/[a-zA-Z0-9_$)\]}]/.test(prev)) return true;
  const lineStart = src.lastIndexOf("\n", idx - 1) + 1;
  const beforeOnLine = src.slice(lineStart, idx);
  return beforeOnLine.includes("//");
}
function findTagClose(src, start) {
  let i = start;
  let braceDepth = 0;
  let quote = "";
  while (i < src.length) {
    const ch = src[i];
    if (quote) {
      if (ch === "\\") {
        i += 2;
        continue;
      }
      if (ch === quote) quote = "";
      i += 1;
      continue;
    }
    if (ch === '"' || ch === "'" || ch === "`") {
      quote = ch;
      i += 1;
      continue;
    }
    if (ch === "{") {
      braceDepth += 1;
      i += 1;
      continue;
    }
    if (ch === "}") {
      if (braceDepth > 0) braceDepth -= 1;
      i += 1;
      continue;
    }
    if (braceDepth === 0 && ch === ">") return i;
    i += 1;
  }
  return -1;
}
function countLineAt(src, index) {
  let line = 1;
  for (let i = 0; i < index; i += 1) {
    if (src.charCodeAt(i) === 10) line += 1;
  }
  return line;
}
function stampFallbackScanner(code, cleanFile) {
  const edits = [];
  INTRINSIC_TAG_RE.lastIndex = 0;
  let m;
  while ((m = INTRINSIC_TAG_RE.exec(code)) !== null) {
    const tagStart = m.index;
    const tagName = m[1];
    if (isInsideCommentOrString(code, tagStart)) continue;
    const afterNameIdx = tagStart + 1 + tagName.length;
    const closeIdx = findTagClose(code, afterNameIdx);
    if (closeIdx === -1) continue;
    const tagBody = code.slice(afterNameIdx, closeIdx);
    if (tagBody.length === 0) {
      const afterClose = code.slice(closeIdx + 1, closeIdx + 4).trimStart();
      if (afterClose.startsWith("(") && !/^(div|span|p|a|button|section|article|main|header|footer|nav|aside|ul|ol|li|form|label|h[1-6]|table|tr|td|th|svg|g|path|img|input|textarea|select|dialog)$/.test(
        tagName
      )) {
        continue;
      }
    }
    if (tagBody.includes("data-dw-src") || tagBody.includes("data-pc-id")) continue;
    const line = countLineAt(code, tagStart);
    const insertAt = closeIdx > afterNameIdx && code[closeIdx - 1] === "/" ? closeIdx - 1 : closeIdx;
    edits.push({ at: insertAt, insert: ` data-dw-src="${cleanFile}:${line}"` });
  }
  if (edits.length === 0) return code;
  let out = code;
  for (let i = edits.length - 1; i >= 0; i -= 1) {
    const { at, insert } = edits[i];
    out = out.slice(0, at) + insert + out.slice(at);
  }
  return out;
}
function stampJsxSourceAttributes(code, relFile) {
  if (!code || !relFile) return code;
  const cleanFile = relFile.replace(/\\/g, "/").replace(/^\/+/, "");
  const ts = loadTypeScript();
  if (ts) {
    try {
      return stampWithTsAst(ts, code, cleanFile);
    } catch {
      return stampFallbackScanner(code, cleanFile);
    }
  }
  return stampFallbackScanner(code, cleanFile);
}

// libs/vite/src/stage.ts
import path3 from "node:path";
var VIRTUAL_STAGE_ENTRY_ID = "/@dotwork/stage-entry.tsx";
var VIRTUAL_STAGE_BRIDGE_ID = "/@dotwork/canvas-bridge.ts";
function sanitizeStageEntryPath(raw) {
  if (!raw) return null;
  const trimmed = raw.trim().replace(/^\/+/, "");
  if (!trimmed || !trimmed.endsWith(".pc")) return null;
  if (trimmed.includes("\\") || /^[a-zA-Z][a-zA-Z0-9+.-]*:/.test(trimmed)) return null;
  const parts = trimmed.split("/");
  if (parts.some((seg) => !seg || seg === "." || seg === "..")) return null;
  return parts.join("/");
}
function sanitizeComponentName(raw) {
  if (!raw) return null;
  const trimmed = raw.trim();
  if (!/^[A-Za-z_$][A-Za-z0-9_$]*$/.test(trimmed)) return null;
  return trimmed;
}
function resolveStageEntryViteUrl(rootDir, pcDir, entryRel) {
  const safeRel = sanitizeStageEntryPath(entryRel);
  if (!safeRel) return null;
  const absPc = path3.resolve(pcDir, safeRel);
  const absPcDir = path3.resolve(pcDir);
  if (!absPc.startsWith(absPcDir + path3.sep) && absPc !== absPcDir) {
    return null;
  }
  const relToRoot = path3.relative(path3.resolve(rootDir), absPc).replace(/\\/g, "/");
  if (relToRoot.startsWith("..")) {
    return `/@fs/${absPc.replace(/\\/g, "/").replace(/^\/+/, "")}`;
  }
  return `/${relToRoot.replace(/^\/+/, "")}`;
}
function renderStageHtml(title = "Dotwork Stage") {
  const safeTitle = title.replace(
    /[<>&"]/g,
    (ch) => ch === "<" ? "&lt;" : ch === ">" ? "&gt;" : ch === "&" ? "&amp;" : "&quot;"
  );
  return `<!doctype html>
<html lang="en">
  <head>
    <meta charset="utf-8" />
    <meta name="viewport" content="width=device-width, initial-scale=1" />
    <title>${safeTitle}</title>
    <style>
      html, body, #dw-stage-root {
        margin: 0;
        padding: 0;
        min-height: 100%;
        box-sizing: border-box;
      }
    </style>
    <script type="module" src="/@vite/client"></script>
  </head>
  <body>
    <div id="dw-stage-root"></div>
    <script type="module" src="${VIRTUAL_STAGE_ENTRY_ID}"></script>
  </body>
</html>`;
}
function renderStageEntryModule(opts) {
  const bridgeId = opts.bridgeModuleId ?? VIRTUAL_STAGE_BRIDGE_ID;
  const extraImportLines = (opts.extraImports ?? []).filter((s) => typeof s === "string" && s.trim().length > 0).map((s) => `import ${JSON.stringify(s.trim())};`).join("\n");
  const wrapperImportLine = opts.wrapperModuleId ? `import * as UserStageWrapperModule from ${JSON.stringify(opts.wrapperModuleId)};` : "const UserStageWrapperModule = null;";
  return `import React, { Component, createContext, useContext, useEffect, useState } from 'react';
import { createRoot } from 'react-dom/client';
import { attachDomCanvasBridge, computeRevealOverrides } from ${JSON.stringify(bridgeId)};
${extraImportLines}
${wrapperImportLine}

const PC_DIR_PREFIX = ${JSON.stringify(opts.pcDirVitePrefix)};

export interface DotworkStageContextValue {
  mode: 'design' | 'preview';
  variants: Record<string, boolean>;
  selectedNodeId: string | null;
  nodeOverrides: Record<string, Record<string, unknown>>;
}

const DotworkStageContext = createContext<DotworkStageContextValue>({
  mode: 'design',
  variants: {},
  selectedNodeId: null,
  nodeOverrides: {},
});

export function useDotworkStageMode(): 'design' | 'preview' {
  return useContext(DotworkStageContext).mode;
}

export function usePcLiveOverride(nodeId: string): Record<string, unknown> {
  return useContext(DotworkStageContext).nodeOverrides[nodeId] ?? {};
}

class PcStageErrorBoundary extends Component<
  {
    resetKey: number;
    onError: (err: Error) => void;
    children: React.ReactNode;
  },
  { error: Error | null }
> {
  constructor(props: { resetKey: number; onError: (err: Error) => void; children: React.ReactNode }) {
    super(props);
    this.state = { error: null };
  }

  static getDerivedStateFromError(error: Error) {
    return { error };
  }

  componentDidCatch(error: Error) {
    this.props.onError(error);
  }

  componentDidUpdate(prevProps: { resetKey: number }) {
    if (prevProps.resetKey !== this.props.resetKey && this.state.error) {
      this.setState({ error: null });
    }
  }

  render() {
    if (this.state.error) {
      return React.createElement(
        'div',
        {
          'data-dw-stage-error': '1',
          style: {
            padding: '16px',
            margin: '12px',
            borderRadius: '8px',
            border: '1px solid #ef4444',
            background: '#fef2f2',
            color: '#991b1b',
            fontFamily: 'ui-monospace, SFMono-Regular, Menlo, monospace',
            fontSize: '12px',
            whiteSpace: 'pre-wrap',
          },
        },
        'Dotwork Stage render error:\\n' + (this.state.error.stack || this.state.error.message),
      );
    }
    return this.props.children;
  }
}

function isReactComponentExport(
  val: unknown,
): val is React.ComponentType<Record<string, unknown>> {
  return (
    typeof val === 'function' ||
    (typeof val === 'object' &&
      val !== null &&
      typeof (val as Record<string, unknown>).$$typeof === 'symbol')
  );
}

function resolveStageComponent(
  mod: Record<string, unknown>,
  requestedName: string | null,
): React.ComponentType<Record<string, unknown>> | null {
  if (requestedName && isReactComponentExport(mod[requestedName])) {
    return mod[requestedName];
  }
  if (isReactComponentExport(mod.default)) {
    return mod.default;
  }
  for (const [key, val] of Object.entries(mod)) {
    if (/^[A-Z]/.test(key) && isReactComponentExport(val)) {
      return val;
    }
  }
  return null;
}

function resolveEntryUrl(entryParam: string | null): string | null {
  if (!entryParam) return null;
  const clean = entryParam.trim().replace(/^\\/+/, '');
  if (!clean || !clean.endsWith('.pc') || clean.includes('..') || clean.includes('\\\\')) {
    return null;
  }
  const base = PC_DIR_PREFIX.endsWith('/') ? PC_DIR_PREFIX : PC_DIR_PREFIX + '/';
  return base + clean;
}

function DotworkStageApp() {
  const params = new URLSearchParams(window.location.search);
  const entryParam = params.get('entry');
  const componentParam = params.get('component');
  const takeParam = params.get('take');

  const [mode, setMode] = useState<'design' | 'preview'>(() =>
    params.get('mode') === 'preview' ? 'preview' : 'design',
  );
  const [variants, setVariants] = useState<Record<string, boolean>>({});
  const [selectedNodeId, setSelectedNodeId] = useState<string | null>(null);
  const [nodeOverrides, setNodeOverrides] = useState<Record<string, Record<string, unknown>>>({});
  const [revealOverrides, setRevealOverrides] = useState<Record<string, Record<string, unknown>>>({});
  const [Comp, setComp] = useState<React.ComponentType<Record<string, unknown>> | null>(null);
  const [loadError, setLoadError] = useState<string | null>(null);
  const [reloadSeq, setReloadSeq] = useState(0);
  const [bridgeRef] = useState<{ current: ReturnType<typeof attachDomCanvasBridge> | null }>({
    current: null,
  });

  // Publish merged @reveal + live 60fps patchNodeOverrides to dev-only compiled .pc.tsx spreads
  // before rendering children so external components (e.g. Prism Dialog) react instantaneously!
  const mergedOverrides: Record<string, Record<string, unknown>> = {};
  for (const [k, v] of Object.entries(revealOverrides)) {
    mergedOverrides[k] = { ...v };
  }
  for (const [k, v] of Object.entries(nodeOverrides)) {
    mergedOverrides[k] = { ...(mergedOverrides[k] ?? {}), ...v };
  }
  (globalThis as Record<string, unknown>).__dwStageOverrides = mergedOverrides;
  const overrideKey = JSON.stringify(mergedOverrides);

  useEffect(() => {
    if (typeof document === 'undefined' || !document.body) return;
    const nextReveal = computeRevealOverrides(document.body, selectedNodeId);
    setRevealOverrides((prev) =>
      JSON.stringify(prev) === JSON.stringify(nextReveal) ? prev : nextReveal,
    );
    bridgeRef.current?.scheduleRects();
  }, [selectedNodeId, Comp, reloadSeq]);

  useEffect(() => {
    const bridge = attachDomCanvasBridge({
      root: document.getElementById('dw-stage-root'),
      targetId: 'html',
      settleDebounceMs: 16,
      onModeChange: (nextMode) => setMode(nextMode),
      onVariantsChange: (nextVariants) => {
        const normalized: Record<string, boolean> = {};
        for (const [k, v] of Object.entries(nextVariants)) {
          normalized[k] = Boolean(v);
          const bare = k.includes('::') ? k.slice(k.lastIndexOf('::') + 2) : k.includes('.') ? k.slice(k.lastIndexOf('.') + 1) : k;
          if (bare && !(bare in normalized)) {
            normalized[bare] = Boolean(v);
          }
        }
        setVariants(normalized);
      },
      onPatchNodeOverrides: (nodeId, overrides) => {
        setNodeOverrides((prev) => ({
          ...prev,
          [nodeId]: { ...(prev[nodeId] ?? {}), ...overrides },
        }));
      },
      onSelectNode: (nodeId) => setSelectedNodeId(nodeId),
      onReset: () => {
        setVariants({});
        setNodeOverrides({});
        setSelectedNodeId(null);
        setReloadSeq((n) => n + 1);
      },
    });
    bridgeRef.current = bridge;

    const onHmrSettled = () => {
      setReloadSeq((n) => n + 1);
      bridge.notifyUpdated('hot');
    };
    window.addEventListener('dotwork:hmr-settled', onHmrSettled);
    const hot = (import.meta as unknown as {
      hot?: {
        on?: (event: string, cb: () => void) => void;
        off?: (event: string, cb: () => void) => void;
      };
    }).hot;
    hot?.on?.('dotwork:hmr-settled', onHmrSettled);
    return () => {
      window.removeEventListener('dotwork:hmr-settled', onHmrSettled);
      hot?.off?.('dotwork:hmr-settled', onHmrSettled);
      bridge.dispose();
      bridgeRef.current = null;
    };
  }, []);

  useEffect(() => {
    let cancelled = false;
    const url = resolveEntryUrl(entryParam);
    if (!url) {
      setComp(null);
      setLoadError(
        entryParam
          ? 'Invalid stage entry path: ' + entryParam
          : 'Missing ?entry=<path.pc> query parameter.',
      );
      return;
    }

    const queryParts: string[] = [];
    if (takeParam) queryParts.push('take=' + encodeURIComponent(takeParam));
    if (reloadSeq > 0) queryParts.push('t=' + String(reloadSeq));
    const fullUrl = queryParts.length > 0 ? url + '?' + queryParts.join('&') : url;

    import(/* @vite-ignore */ fullUrl)
      .then((mod) => {
        if (cancelled) return;
        const resolved = resolveStageComponent(mod as Record<string, unknown>, componentParam);
        if (!resolved) {
          const msg = 'No React component export found in ' + entryParam;
          setComp(null);
          setLoadError(msg);
          bridgeRef.current?.reportError({ message: msg, file: entryParam ?? undefined });
          return;
        }
        setLoadError(null);
        setComp(() => resolved);
        bridgeRef.current?.scheduleRects();
      })
      .catch((err) => {
        if (cancelled) return;
        const msg = err instanceof Error ? err.message : String(err);
        setComp(null);
        setLoadError(msg);
        bridgeRef.current?.reportError({
          message: msg,
          file: entryParam ?? undefined,
          stack: err instanceof Error ? err.stack : undefined,
        });
      });

    return () => {
      cancelled = true;
    };
  }, [entryParam, componentParam, takeParam, reloadSeq]);

  const Wrapper =
    (UserStageWrapperModule &&
      ((UserStageWrapperModule as Record<string, unknown>).StageWrapper ||
        (UserStageWrapperModule as Record<string, unknown>).default)) as
      | React.ComponentType<
          DotworkStageContextValue & { children?: React.ReactNode }
        >
      | undefined;

  const ctxValue: DotworkStageContextValue = {
    mode,
    variants,
    selectedNodeId,
    nodeOverrides,
  };

  let body: React.ReactNode;
  if (loadError) {
    body = React.createElement(
      'div',
      {
        'data-dw-stage-error': '1',
        style: {
          padding: '16px',
          fontFamily: 'ui-monospace, SFMono-Regular, Menlo, monospace',
          fontSize: '12px',
          color: '#b91c1c',
        },
      },
      loadError,
    );
  } else if (!Comp) {
    body = React.createElement(
      'div',
      {
        'data-dw-stage-loading': '1',
        style: {
          padding: '16px',
          fontFamily: 'system-ui, sans-serif',
          fontSize: '13px',
          color: '#6b7280',
        },
      },
      'Loading ' + (entryParam ?? 'stage') + '\u2026',
    );
  } else {
    body = React.createElement(
      PcStageErrorBoundary,
      {
        resetKey: reloadSeq,
        onError: (err: Error) => {
          bridgeRef.current?.reportError({
            message: err.message,
            file: entryParam ?? undefined,
            stack: err.stack,
          });
        },
      },
      React.createElement(
        Comp,
        overrideKey !== '{}' ? { 'data-dw-override-key': overrideKey } : {},
      ),
    );
  }

  const wrapped = Wrapper
    ? React.createElement(Wrapper, ctxValue, body)
    : body;

  return React.createElement(DotworkStageContext.Provider, { value: ctxValue }, wrapped);
}

const mountEl = document.getElementById('dw-stage-root');
if (mountEl) {
  createRoot(mountEl).render(React.createElement(DotworkStageApp));
}
`;
}

// libs/vite/src/index.ts
var execFileAsync = promisify(execFile);
var pluginRequire = createRequire2(import.meta.url);
var pluginDir = path4.dirname(fileURLToPath(import.meta.url));
function resolveDotworkStagePackage(specifier) {
  const bundledBridge = path4.join(pluginDir, "bridge.mjs");
  if (specifier === "@dotwork/code-runtime" && fs3.existsSync(bundledBridge)) {
    return bundledBridge;
  }
  try {
    if (specifier === "@dotwork/code-runtime") {
      return pluginRequire.resolve("@dotwork/code-runtime");
    }
    const cr = pluginRequire.resolve("@dotwork/code-runtime");
    return createRequire2(cr).resolve("@dotwork/stage-protocol");
  } catch {
    return null;
  }
}
function validateLocalProxyRequest(req) {
  const hostHeader = String(req.headers.host ?? "").trim().toLowerCase();
  const hostWithoutPort = hostHeader.startsWith("[") ? hostHeader.slice(0, hostHeader.indexOf("]") + 1) : hostHeader.split(":")[0] ?? "";
  if (hostWithoutPort !== "localhost" && hostWithoutPort !== "127.0.0.1" && hostWithoutPort !== "[::1]") {
    return { ok: false, status: 403, error: `Refusing non-loopback Host "${hostHeader}".` };
  }
  const originHeader = req.headers.origin ? String(req.headers.origin).trim() : "";
  if (originHeader) {
    let originHost = "";
    try {
      originHost = new URL(originHeader).host.toLowerCase();
    } catch {
      return { ok: false, status: 403, error: "Malformed Origin header." };
    }
    if (originHost !== hostHeader) {
      return {
        ok: false,
        status: 403,
        error: `Cross-origin request rejected (Origin "${originHeader}" != Host "${hostHeader}").`
      };
    }
  }
  const secFetchSite = req.headers["sec-fetch-site"] ? String(req.headers["sec-fetch-site"]).trim().toLowerCase() : "";
  if (secFetchSite && secFetchSite !== "same-origin" && secFetchSite !== "none") {
    return {
      ok: false,
      status: 403,
      error: `Blocked cross-site/cross-port fetch (Sec-Fetch-Site: "${secFetchSite}").`
    };
  }
  const method = (req.method ?? "GET").toUpperCase();
  if (method === "POST" || method === "PUT" || method === "PATCH" || method === "DELETE") {
    const contentType = String(req.headers["content-type"] ?? "").trim().toLowerCase();
    const contentLength = Number(req.headers["content-length"] ?? "0");
    if (contentLength > 0 && !contentType.startsWith("application/json")) {
      return {
        ok: false,
        status: 415,
        error: "Mutating proxy requests must use Content-Type: application/json."
      };
    }
  }
  return { ok: true };
}
var VIRTUAL_PC_CSS_SUFFIX = "?dotwork-pc.css";
function resolveDotworkCliBinary(rootDir, options) {
  const candidates = [];
  if (options.cliBinaryPath) candidates.push(options.cliBinaryPath);
  if (process.env.DOTWORK_CLI_BIN) candidates.push(process.env.DOTWORK_CLI_BIN);
  if (options.binaryPath) {
    candidates.push(path4.join(path4.dirname(options.binaryPath), "dotwork"));
  }
  let dir = path4.resolve(rootDir);
  for (let i = 0; i < 8; i += 1) {
    candidates.push(path4.join(dir, "libs", "rust", "target", "release", "dotwork"));
    candidates.push(path4.join(dir, "libs", "rust", "target", "debug", "dotwork"));
    const parent = path4.dirname(dir);
    if (parent === dir) break;
    dir = parent;
  }
  const moduleDir = path4.dirname(new URL(import.meta.url).pathname);
  let modWalk = path4.resolve(moduleDir);
  for (let i = 0; i < 6; i += 1) {
    candidates.push(path4.join(modWalk, "libs", "rust", "target", "release", "dotwork"));
    candidates.push(path4.join(modWalk, "libs", "rust", "target", "debug", "dotwork"));
    const parent = path4.dirname(modWalk);
    if (parent === modWalk) break;
    modWalk = parent;
  }
  for (const cand of candidates) {
    if (cand && fs3.existsSync(cand)) return cand;
  }
  return "dotwork";
}
function hashPcClosure(pcAbs) {
  const hash = crypto.createHash("sha256");
  const visited = /* @__PURE__ */ new Set();
  const stack = [path4.resolve(pcAbs)];
  while (stack.length > 0) {
    const cur = stack.pop();
    if (visited.has(cur)) continue;
    visited.add(cur);
    let src = "";
    try {
      src = fs3.readFileSync(cur, "utf8");
    } catch {
      continue;
    }
    hash.update(cur);
    hash.update("\0");
    hash.update(src);
    hash.update("\0");
    const importRe = /import\s+["']([^"']+\.pc)["']/g;
    let m;
    while ((m = importRe.exec(src)) !== null) {
      const target = path4.resolve(path4.dirname(cur), m[1]);
      if (!visited.has(target)) stack.push(target);
    }
  }
  return hash.digest("hex");
}
function dotworkBuild(options = {}) {
  let rootDir = process.cwd();
  const cache = /* @__PURE__ */ new Map();
  const compileStateless = async (pcAbs) => {
    const normalized = path4.resolve(pcAbs);
    const hash = hashPcClosure(normalized);
    const cached = cache.get(normalized);
    if (cached && cached.hash === hash) {
      return cached.result;
    }
    const cli = resolveDotworkCliBinary(rootDir, options);
    const args = ["pc-compile", normalized, "--css-import", `${normalized}${VIRTUAL_PC_CSS_SUFFIX}`, "--json"];
    if (options.tokenPrefix) {
      args.push("--token-prefix", options.tokenPrefix);
    }
    try {
      const { stdout } = await execFileAsync(cli, args, { maxBuffer: 16 * 1024 * 1024 });
      const parsed = JSON.parse(stdout);
      cache.set(normalized, { hash, result: parsed });
      return parsed;
    } catch (err) {
      const msg = err instanceof Error ? err.message : String(err);
      return { ok: false, error: msg };
    }
  };
  return {
    name: "dotwork-pc-build",
    apply: "build",
    enforce: "pre",
    configResolved(config) {
      rootDir = config.root;
    },
    resolveId(source, importer) {
      if (source.endsWith(VIRTUAL_PC_CSS_SUFFIX)) {
        return source;
      }
      if (importer) {
        const importerDir = path4.dirname(importer.split("?")[0]);
        if (source.endsWith(".pc")) {
          return path4.resolve(importerDir, source);
        }
        if (source.endsWith(".pc.css")) {
          const absCss = path4.resolve(importerDir, source);
          const absPc = absCss.slice(0, -".css".length);
          if (!fs3.existsSync(absCss) && fs3.existsSync(absPc)) {
            return `${absPc}${VIRTUAL_PC_CSS_SUFFIX}`;
          }
        }
        if (source.endsWith(".pc.tsx")) {
          const absTsx = path4.resolve(importerDir, source);
          const absPc = absTsx.slice(0, -".tsx".length);
          if (!fs3.existsSync(absTsx) && fs3.existsSync(absPc)) {
            return absPc;
          }
        }
      }
      return null;
    },
    async load(id) {
      if (id.endsWith(VIRTUAL_PC_CSS_SUFFIX)) {
        const pcAbs = id.slice(0, -VIRTUAL_PC_CSS_SUFFIX.length);
        const compiled = await compileStateless(pcAbs);
        if (!compiled.ok) {
          throw new Error(`Dotwork build compile failed for ${pcAbs}: ${compiled.error ?? "unknown error"}`);
        }
        return compiled.css ?? "";
      }
      const cleanId = id.split("?")[0];
      if (cleanId.endsWith(".pc")) {
        const compiled = await compileStateless(cleanId);
        if (!compiled.ok) {
          throw new Error(`Dotwork build compile failed for ${cleanId}: ${compiled.error ?? "unknown error"}`);
        }
        return compiled.js ?? compiled.tsx ?? "";
      }
      return null;
    }
  };
}
async function readRequestBody(req) {
  const chunks = [];
  for await (const chunk of req) {
    chunks.push(Buffer.isBuffer(chunk) ? chunk : Buffer.from(chunk));
  }
  return Buffer.concat(chunks);
}
function sendJson(res, status, body) {
  const payload = JSON.stringify(body);
  res.statusCode = status;
  res.setHeader("content-type", "application/json; charset=utf-8");
  res.setHeader("cache-control", "no-store");
  res.end(payload);
}
function dotwork(options = {}) {
  return [dotworkServe(options), dotworkBuild(options)];
}
function dotworkServe(options = {}) {
  let rootDir = process.cwd();
  let daemon = null;
  let overlay = null;
  let initPromise = null;
  const ensureOverlay = async () => {
    if (overlay) return overlay;
    if (!initPromise) {
      initPromise = (async () => {
        const projectRoot = resolveProjectRoot(rootDir, options.project);
        daemon = await connectOrSpawnDaemon({
          projectRoot,
          endpoint: options.endpoint ?? process.env.DOTWORK_SERVER_URL,
          binaryPath: options.binaryPath,
          token: options.token,
          importGitHistory: options.importGitHistory ?? false
        });
        overlay = new DraftOverlayController({
          daemon,
          refName: options.refName,
          tokenPrefix: options.tokenPrefix
        });
        await overlay.refreshManifest();
        overlay.startEventStream();
        return overlay;
      })();
    }
    return initPromise;
  };
  const pushSurgicalHmr = (server, ev) => {
    if (!overlay) return;
    const timestamp = Date.now();
    const updates = [];
    const seen = /* @__PURE__ */ new Set();
    const collectForFile = (absPath) => {
      const mods = server.moduleGraph.getModulesByFile(absPath);
      if (!mods) return;
      for (const mod of mods) {
        server.moduleGraph.invalidateModule(mod);
        if (seen.has(mod.url)) continue;
        seen.add(mod.url);
        updates.push({
          type: mod.type === "css" ? "css-update" : "js-update",
          path: mod.url,
          acceptedPath: mod.url,
          timestamp
        });
      }
    };
    const collectById = (modId) => {
      const mod = server.moduleGraph.getModuleById(modId);
      if (!mod) return;
      server.moduleGraph.invalidateModule(mod);
      if (seen.has(mod.url)) return;
      seen.add(mod.url);
      updates.push({
        type: mod.type === "css" ? "css-update" : "js-update",
        path: mod.url,
        acceptedPath: mod.url,
        timestamp
      });
    };
    for (const wsPath of ev.changedPaths) {
      if (wsPath.startsWith("pc/")) {
        const rel = wsPath.slice(3);
        const pcAbs = path4.join(overlay.pcDir, rel);
        collectForFile(pcAbs);
        collectForFile(`${pcAbs}.tsx`);
        collectForFile(`${pcAbs}.css`);
        collectById(`${pcAbs}${VIRTUAL_PC_CSS_SUFFIX}`);
      } else {
        const stripped = wsPath.startsWith("code/") ? wsPath.slice(5) : wsPath;
        collectForFile(path4.join(overlay.daemon.projectRoot, stripped));
        collectForFile(path4.join(path4.dirname(overlay.daemon.projectRoot), stripped));
        collectForFile(path4.join(rootDir, stripped));
      }
    }
    if (updates.length > 0) {
      server.ws.send({ type: "update", updates });
    }
    server.ws.send({
      type: "custom",
      event: "dotwork:hmr-settled",
      data: {
        kind: ev.kind,
        treeSha256: ev.treeSha256,
        mode: ev.mode,
        changedPaths: ev.changedPaths,
        liveCssPatch: ev.liveCssPatch
      }
    });
  };
  return {
    name: "dotwork-live-design-bar",
    apply: "serve",
    enforce: "pre",
    configResolved(config) {
      rootDir = config.root;
    },
    async configureServer(server) {
      rootDir = server.config.root;
      const ctrl = await ensureOverlay();
      const unsub = ctrl.onUpdate((ev) => pushSurgicalHmr(server, ev));
      server.httpServer?.once("close", () => {
        unsub();
        ctrl.stopEventStream();
        void daemon?.close();
      });
      const stageEnabled = options.stage !== false;
      const stageCfg = typeof options.stage === "object" && options.stage !== null ? options.stage : {};
      const stagePath = stageCfg.path?.trim() || "/__dotwork/stage";
      const stageSubpath = stagePath.startsWith("/__dotwork") ? stagePath.slice("/__dotwork".length) || "/stage" : null;
      const serveStageHtml = async (_req, res, fullUrl) => {
        const rawHtml = renderStageHtml();
        const transformed = server.transformIndexHtml ? await server.transformIndexHtml(fullUrl, rawHtml, fullUrl) : rawHtml;
        res.statusCode = 200;
        res.setHeader("content-type", "text/html; charset=utf-8");
        res.setHeader("cache-control", "no-store");
        res.end(transformed);
      };
      if (stageEnabled && !stageSubpath) {
        server.middlewares.use(stagePath, async (req, res, next) => {
          const method = (req.method ?? "GET").toUpperCase();
          if (method !== "GET" && method !== "HEAD") {
            next();
            return;
          }
          try {
            await serveStageHtml(req, res, `${stagePath}${req.url && req.url !== "/" ? req.url : ""}`);
          } catch (err) {
            sendJson(res, 500, { error: err instanceof Error ? err.message : String(err) });
          }
        });
      }
      server.middlewares.use("/__dotwork", async (req, res, next) => {
        const rawUrl = req.url ?? "/";
        const [pathname = "/", query = ""] = rawUrl.split("?");
        const method = (req.method ?? "GET").toUpperCase();
        if (stageEnabled && stageSubpath && pathname === stageSubpath && (method === "GET" || method === "HEAD")) {
          try {
            await serveStageHtml(req, res, `/__dotwork${rawUrl}`);
          } catch (err) {
            sendJson(res, 500, { error: err instanceof Error ? err.message : String(err) });
          }
          return;
        }
        try {
          const active = await ensureOverlay();
          if (pathname === "/config" && method === "GET") {
            const manifest = await active.refreshManifest();
            let editorHandoff = null;
            if (options.editor === false) {
              editorHandoff = null;
            } else if (typeof options.editor === "string") {
              const trimmed = options.editor.trim();
              if (trimmed) {
                const isWeb = /^https?:\/\//i.test(trimmed);
                editorHandoff = {
                  mode: isWeb ? "tab" : "deeplink",
                  label: "Studio",
                  urlTemplate: trimmed
                };
              }
            } else if (options.editor && typeof options.editor === "object") {
              editorHandoff = options.editor;
            } else if (active.daemon.studioUrl) {
              editorHandoff = {
                mode: "tab",
                label: "Studio",
                urlTemplate: `${active.daemon.studioUrl}?session={sessionId}&file={file}#node={nodeId}`
              };
            }
            sendJson(res, 200, {
              sessionId: active.daemon.sessionId,
              refName: active.refName,
              mode: active.getMode(),
              projectRoot: active.daemon.projectRoot,
              mcpEndpoint: "/__dotwork/mcp",
              editorHandoff,
              manifest
            });
            return;
          }
          if (pathname === "/compare" && method === "POST") {
            const raw = await readRequestBody(req);
            const parsed = raw.length > 0 ? JSON.parse(raw.toString("utf8")) : {};
            const nextMode = parsed.mode === "disk" || parsed.mode === "draft" ? parsed.mode : active.getMode() === "draft" ? "disk" : "draft";
            const ev = await active.setCompareMode(nextMode);
            sendJson(res, 200, { ok: true, mode: nextMode, treeSha256: ev.treeSha256 });
            return;
          }
          if (pathname === "/bar.js" && method === "GET") {
            const upstream = await fetch(`${active.daemon.endpoint}/api/dotwork/live-bar.js`);
            const text = await upstream.text();
            res.statusCode = upstream.status;
            res.setHeader("content-type", "application/javascript; charset=utf-8");
            res.setHeader("cache-control", "no-store");
            res.end(text);
            return;
          }
          if (pathname === "/mcp" || pathname.startsWith("/mcp/")) {
            const guard = validateLocalProxyRequest(req);
            if (!guard.ok) {
              sendJson(res, guard.status, { error: guard.error });
              return;
            }
            const suffix = pathname === "/mcp" ? "" : pathname.slice("/mcp".length);
            const upstreamUrl = `${active.daemon.endpoint}/mcp${suffix}${query ? `?${query}` : ""}`;
            const headers = {};
            for (const key of ["content-type", "accept", "mcp-session-id", "mcp-protocol-version"]) {
              const val = req.headers[key];
              if (val) headers[key] = Array.isArray(val) ? val.join(", ") : String(val);
            }
            if (active.daemon.token) {
              headers.authorization = `Bearer ${active.daemon.token}`;
            }
            const body = method === "GET" || method === "HEAD" ? void 0 : await readRequestBody(req);
            const upstream = await fetch(upstreamUrl, {
              method,
              headers,
              body: body && body.length > 0 ? new Uint8Array(body) : void 0
            });
            res.statusCode = upstream.status;
            const ct = upstream.headers.get("content-type");
            if (ct) res.setHeader("content-type", ct);
            const mcpSid = upstream.headers.get("mcp-session-id");
            if (mcpSid) res.setHeader("mcp-session-id", mcpSid);
            res.setHeader("cache-control", "no-store");
            if (ct?.includes("text/event-stream") && upstream.body) {
              const reader = upstream.body.getReader();
              req.once("close", () => {
                void reader.cancel().catch(() => {
                });
              });
              try {
                while (true) {
                  const { done, value } = await reader.read();
                  if (done) break;
                  if (res.writableEnded || res.destroyed) break;
                  res.write(Buffer.from(value));
                }
              } catch {
              } finally {
                if (!res.writableEnded) res.end();
              }
              return;
            }
            const buf = Buffer.from(await upstream.arrayBuffer());
            res.end(buf);
            return;
          }
          if (pathname.startsWith("/api/")) {
            const guard = validateLocalProxyRequest(req);
            if (!guard.ok) {
              sendJson(res, guard.status, { error: guard.error });
              return;
            }
            const targetPath = `/api/dotwork/${pathname.slice("/api/".length)}${query ? `?${query}` : ""}`;
            const upstreamUrl = `${active.daemon.endpoint}${targetPath}`;
            const headers = {};
            if (req.headers["content-type"]) {
              headers["content-type"] = String(req.headers["content-type"]);
            }
            if (req.headers.accept) {
              headers.accept = String(req.headers.accept);
            }
            if (active.daemon.token) {
              headers.authorization = `Bearer ${active.daemon.token}`;
            }
            const body = method === "GET" || method === "HEAD" ? void 0 : await readRequestBody(req);
            const upstream = await fetch(upstreamUrl, {
              method,
              headers,
              body: body && body.length > 0 ? new Uint8Array(body) : void 0
            });
            res.statusCode = upstream.status;
            const ct = upstream.headers.get("content-type");
            if (ct) res.setHeader("content-type", ct);
            res.setHeader("cache-control", "no-store");
            if (ct?.includes("text/event-stream") && upstream.body) {
              const reader = upstream.body.getReader();
              req.once("close", () => {
                void reader.cancel().catch(() => {
                });
              });
              try {
                while (true) {
                  const { done, value } = await reader.read();
                  if (done) break;
                  if (res.writableEnded || res.destroyed) break;
                  res.write(Buffer.from(value));
                }
              } catch {
              } finally {
                if (!res.writableEnded) res.end();
              }
              return;
            }
            const buf = Buffer.from(await upstream.arrayBuffer());
            res.end(buf);
            return;
          }
        } catch (err) {
          if (!res.headersSent) {
            sendJson(res, 502, {
              error: err instanceof Error ? err.message : String(err)
            });
          } else if (!res.writableEnded) {
            res.end();
          }
          return;
        }
        next();
      });
    },
    resolveId(source, importer) {
      if (options.stage !== false) {
        if (source === VIRTUAL_STAGE_ENTRY_ID || source === VIRTUAL_STAGE_BRIDGE_ID) {
          return source;
        }
        if (source === "@dotwork/code-runtime" || source === "@dotwork/stage-protocol") {
          return resolveDotworkStagePackage(source);
        }
      }
      if (source.endsWith(VIRTUAL_PC_CSS_SUFFIX)) {
        return source;
      }
      const [sourceClean, sourceQuery = ""] = source.split("?");
      if (sourceClean.endsWith(".pc")) {
        let resolved = null;
        if (sourceClean.startsWith("/@fs/")) {
          resolved = `/${sourceClean.slice("/@fs/".length)}`;
        } else if (sourceClean.startsWith("/")) {
          resolved = fs3.existsSync(sourceClean) ? sourceClean : path4.resolve(rootDir, sourceClean.slice(1));
        } else if (importer) {
          const importerDir = path4.dirname(importer.split("?")[0]);
          resolved = path4.resolve(importerDir, sourceClean);
        }
        if (resolved) {
          return sourceQuery ? `${resolved}?${sourceQuery}` : resolved;
        }
      }
      if (importer) {
        const importerClean = importer.split("?")[0];
        const importerDir = path4.dirname(importerClean);
        if (source.endsWith(".pc.css")) {
          const absCss = path4.resolve(importerDir, source);
          const absPc = absCss.slice(0, -".css".length);
          if (!fs3.existsSync(absCss) && fs3.existsSync(absPc)) {
            return `${absPc}${VIRTUAL_PC_CSS_SUFFIX}`;
          }
        }
        if (source.endsWith(".pc.tsx")) {
          const absTsx = path4.resolve(importerDir, source);
          const absPc = absTsx.slice(0, -".tsx".length);
          if (!fs3.existsSync(absTsx) && fs3.existsSync(absPc)) {
            return absPc;
          }
        }
        const ctx = this;
        if (importerClean.endsWith(".pc") && !source.startsWith(".") && !source.startsWith("/") && !source.startsWith("\0") && typeof ctx?.resolve === "function") {
          return ctx.resolve(source, path4.join(rootDir, "__dotwork_surface_root__.ts"), {
            skipSelf: true
          });
        }
      }
      return null;
    },
    async load(id) {
      if (options.stage !== false) {
        if (id === VIRTUAL_STAGE_BRIDGE_ID) {
          return "export { attachDomCanvasBridge, computeRevealOverrides } from '@dotwork/code-runtime';\n";
        }
        if (id === VIRTUAL_STAGE_ENTRY_ID) {
          const active = await ensureOverlay();
          const stageCfg = typeof options.stage === "object" && options.stage !== null ? options.stage : {};
          const relPcDir = path4.relative(path4.resolve(rootDir), path4.resolve(active.pcDir)).replace(/\\/g, "/");
          const pcDirVitePrefix = relPcDir.startsWith("..") ? `/@fs/${path4.resolve(active.pcDir).replace(/\\/g, "/").replace(/^\/+/, "")}` : relPcDir ? `/${relPcDir.replace(/^\/+/, "")}` : "/";
          const wrapperModuleId = stageCfg.wrapper ? stageCfg.wrapper.startsWith("/") || stageCfg.wrapper.startsWith(".") ? "/" + path4.relative(path4.resolve(rootDir), path4.resolve(rootDir, stageCfg.wrapper)).replace(/\\/g, "/").replace(/^\/+/, "") : stageCfg.wrapper : null;
          return renderStageEntryModule({
            pcDirVitePrefix,
            bridgeModuleId: VIRTUAL_STAGE_BRIDGE_ID,
            wrapperModuleId,
            extraImports: stageCfg.imports
          });
        }
      }
      if (!overlay) return null;
      const [cleanId, rawQuery = ""] = id.split("?");
      const queryParams = rawQuery ? new URLSearchParams(rawQuery) : null;
      const takeOverride = queryParams?.get("take")?.trim() || void 0;
      if (id.endsWith(VIRTUAL_PC_CSS_SUFFIX)) {
        const pcAbs = id.slice(0, -VIRTUAL_PC_CSS_SUFFIX.length);
        const target = overlay.resolvePcTarget(pcAbs);
        if (!target) return null;
        const compiled = await overlay.compilePc(target.pcRel, void 0, true);
        if (!compiled.ok) {
          return `/* Dotwork pre-flight error: ${compiled.error ?? "compile failed"} */`;
        }
        return compiled.css ?? "";
      }
      const pcTarget = overlay.resolvePcTarget(id);
      if (pcTarget) {
        const isDirectPc = cleanId.endsWith(".pc");
        const cssImportPath = isDirectPc ? `${cleanId}${VIRTUAL_PC_CSS_SUFFIX}` : `./${path4.basename(pcTarget.pcRel)}.css`;
        const compiled = await overlay.compilePc(pcTarget.pcRel, cssImportPath, true, takeOverride);
        if (!compiled.ok) {
          return null;
        }
        return pcTarget.kind === "css" ? compiled.css ?? "" : isDirectPc ? compiled.js ?? compiled.tsx ?? "" : compiled.tsx ?? "";
      }
      const overlaidWsPath = overlay.resolveOverlaidHostPath(id);
      if (overlaidWsPath) {
        return overlay.readOverlaidFileText(overlaidWsPath);
      }
      return null;
    },
    transform(code, id) {
      if (options.stampHostJsx === false) return null;
      const cleanId = id.split("?")[0];
      if (cleanId.includes("/node_modules/") || cleanId.endsWith(".pc") || cleanId.endsWith(".pc.tsx") || !cleanId.endsWith(".tsx") && !cleanId.endsWith(".jsx")) {
        return null;
      }
      const rel = path4.relative(rootDir, cleanId).replace(/\\/g, "/");
      const stamped = stampJsxSourceAttributes(code, rel);
      if (stamped === code) return null;
      return { code: stamped, map: null };
    },
    transformIndexHtml(_html, ctx) {
      if (options.injectBar === false) return [];
      const reqPath = ctx?.originalUrl ?? ctx?.path ?? "";
      const configuredStagePath = typeof options.stage === "object" && options.stage?.path?.trim() || "/__dotwork/stage";
      if (reqPath.startsWith(configuredStagePath)) {
        return [];
      }
      const devBridgeJs = `
(function () {
  if (window.__dwDevBridgeInstalled) return;
  window.__dwDevBridgeInstalled = true;
  let sessionIdPromise = null;
  const getSessionId = () => {
    if (!sessionIdPromise) {
      sessionIdPromise = fetch('/__dotwork/config')
        .then((r) => (r.ok ? r.json() : null))
        .then((d) => (d && typeof d.sessionId === 'string' ? d.sessionId : null))
        .catch(() => null);
    }
    return sessionIdPromise;
  };
  let sentCount = 0;
  const reportError = (payload) => {
    if (!payload || !payload.message || sentCount >= 40) return;
    sentCount += 1;
    try {
      window.dispatchEvent(new CustomEvent('dotwork:runtime-error', { detail: payload }));
    } catch {}
    void getSessionId().then((sid) => {
      if (!sid) return;
      void fetch('/__dotwork/api/sessions/' + encodeURIComponent(sid) + '/runtime-errors', {
        method: 'POST',
        headers: { 'content-type': 'application/json' },
        body: JSON.stringify(payload),
      }).catch(() => {});
    });
  };
  window.addEventListener('error', (ev) => {
    reportError({
      kind: 'window.onerror',
      message: ev.message || String(ev.error || 'Uncaught error'),
      source: ev.filename || undefined,
      line: ev.lineno || undefined,
      col: ev.colno || undefined,
      stack: ev.error && ev.error.stack ? String(ev.error.stack) : undefined,
    });
  });
  window.addEventListener('unhandledrejection', (ev) => {
    const r = ev.reason;
    reportError({
      kind: 'unhandledrejection',
      message: r && r.message ? String(r.message) : String(r || 'Unhandled promise rejection'),
      stack: r && r.stack ? String(r.stack) : undefined,
    });
  });
  const origConsoleError = console.error.bind(console);
  console.error = (...args) => {
    origConsoleError(...args);
    const msg = args.map((a) => (a instanceof Error ? a.message : typeof a === 'string' ? a : JSON.stringify(a))).join(' ');
    if (msg && !msg.includes('/__dotwork/')) {
      reportError({ kind: 'console.error', message: msg.slice(0, 1000) });
    }
  };
  window.addEventListener('webglcontextcreationerror', (ev) => {
    reportError({ kind: 'webgl', message: (ev && ev.statusMessage) || 'WebGL context creation failed' });
  }, true);
  if (import.meta.hot) {
    import.meta.hot.on('dotwork:hmr-settled', (detail) => {
      sentCount = 0;
      window.dispatchEvent(new CustomEvent('dotwork:hmr-settled', { detail }));
    });
    import.meta.hot.on('vite:error', (payload) => {
      const err = payload && payload.err ? payload.err : {};
      reportError({
        kind: 'vite:error',
        message: err.message || 'Vite HMR transform error',
        source: err.id || (err.loc && err.loc.file) || undefined,
        line: err.loc && err.loc.line ? Number(err.loc.line) : undefined,
        col: err.loc && err.loc.column ? Number(err.loc.column) : undefined,
        stack: err.frame || err.stack || undefined,
      });
    });
  }
})();
`;
      return [
        {
          tag: "script",
          attrs: {
            type: "module",
            "data-dotwork-dev-bridge": "1"
          },
          children: devBridgeJs,
          injectTo: "head"
        },
        {
          tag: "script",
          attrs: {
            type: "module",
            src: "/__dotwork/bar.js",
            "data-dotwork-live-bar": "1"
          },
          injectTo: "body"
        }
      ];
    }
  };
}
export {
  VIRTUAL_STAGE_BRIDGE_ID,
  VIRTUAL_STAGE_ENTRY_ID,
  dotwork,
  dotworkBuild,
  dotworkServe,
  renderStageEntryModule,
  renderStageHtml,
  resolveStageEntryViteUrl,
  sanitizeComponentName,
  sanitizeStageEntryPath,
  validateLocalProxyRequest
};
