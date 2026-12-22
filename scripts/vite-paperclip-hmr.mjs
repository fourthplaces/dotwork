// Vite Paperclip HMR & Zero-Ceremony `.pc` Import Plugin.
// - Reads watched `.pc` directories & entries automatically from `dotwork.toml` (with option overrides).
// - Supports direct `import { HeroCard } from "./card.pc"` in both dev and build via `resolveId`/`load`,
//   compiling on-demand with the prebuilt Rust `pc-react` binary (~5-12ms) while staying 100% backwards-
//   compatible with existing `.pc.tsx` imports (both resolve to the exact same `.pc.tsx` module ID).
// - Preserves `.pc.tsx` mtime when bytes are identical (yielding pure Vite CSS HMR with zero React remount
//   on style/token edits) and broadcasts `paperclip:bundler-confirm` to reconcile active Studio overlays.

import { execFile } from 'node:child_process';
import { existsSync, lstatSync, readFileSync, realpathSync, statSync } from 'node:fs';
import { dirname, isAbsolute, relative, resolve } from 'node:path';
import { promisify } from 'node:util';
import { loadDotworkConfig, resolvePaperclipPaths } from './dotwork-config.mjs';
import { buildBinCommand } from './pc-bin.mjs';

const execFileAsync = promisify(execFile);

/**
 * Split a bare package specifier into `[pkgName, subpath]`, supporting `@scope/pkg`.
 * @param {string} spec
 * @returns {[string, string] | null}
 */
function splitPackageSpecifier(spec) {
  const s = spec.trim();
  if (!s || s.startsWith('.') || s.startsWith('/') || s.includes('://')) return null;
  if (s.startsWith('@')) {
    const parts = s.split('/');
    if (parts.length < 2) return null;
    return [`${parts[0]}/${parts[1]}`, parts.slice(2).join('/')];
  }
  const idx = s.indexOf('/');
  return idx === -1 ? [s, ''] : [s.slice(0, idx), s.slice(idx + 1)];
}

/**
 * Resolve a bare package `.pc` specifier (e.g. `@mothership/kit/buttons` or `@mothership/kit/pc/buttons.pc`)
 * upward through `node_modules`, honoring `package.json#paperclip.dir`.
 * @param {string} fromFile
 * @param {string} spec
 * @returns {{ absPath: string, pcDir: string, isWorkspaceLink: boolean } | null}
 */
function resolvePackagePcFile(fromFile, spec) {
  const split = splitPackageSpecifier(spec);
  if (!split) return null;
  const [pkgName, subpath] = split;
  let dir = dirname(resolve(fromFile));
  while (true) {
    const candidate = resolve(dir, 'node_modules', pkgName);
    if (existsSync(candidate)) {
      let canonRoot = candidate;
      let isWorkspaceLink = false;
      try {
        const isSymlink = lstatSync(candidate).isSymbolicLink();
        canonRoot = realpathSync(candidate);
        isWorkspaceLink = isSymlink && !canonRoot.split(/[\\/]/).includes('node_modules');
      } catch {
        // Keep candidate path if realpath fails
      }
      let pcRel = existsSync(resolve(canonRoot, 'pc')) ? 'pc' : '';
      let entry = 'index.pc';
      const pkgJsonPath = resolve(canonRoot, 'package.json');
      if (existsSync(pkgJsonPath)) {
        try {
          const pkgJson = JSON.parse(readFileSync(pkgJsonPath, 'utf8'));
          if (pkgJson?.paperclip?.dir) pcRel = String(pkgJson.paperclip.dir);
          if (pkgJson?.paperclip?.entry) entry = String(pkgJson.paperclip.entry);
        } catch {
          // Ignore malformed package.json
        }
      }
      const pcDir = pcRel ? resolve(canonRoot, pcRel) : canonRoot;
      const cleanSub = subpath.replace(/^\/+/, '');
      const candidates = cleanSub
        ? [
            resolve(pcDir, cleanSub),
            resolve(pcDir, `${cleanSub}.pc`),
            resolve(pcDir, cleanSub, 'index.pc'),
            resolve(canonRoot, cleanSub),
            resolve(canonRoot, `${cleanSub}.pc`),
          ]
        : [resolve(pcDir, entry)];
      for (const c of candidates) {
        if (existsSync(c) && statSync(c).isFile() && c.endsWith('.pc')) {
          return { absPath: realpathSync(c), pcDir, isWorkspaceLink };
        }
      }
    }
    const parent = dirname(dir);
    if (parent === dir) break;
    dir = parent;
  }
  return null;
}

/**
 * Strip `?query` / `#hash` suffix from a Vite module specifier.
 * @param {string} id
 */
function stripQuery(id) {
  const q = id.indexOf('?');
  const h = id.indexOf('#');
  const cut = q === -1 ? h : h === -1 ? q : Math.min(q, h);
  return cut === -1 ? id : id.slice(0, cut);
}

/**
 * Check whether a `.pc` file's generated `.pc.tsx` / `.pc.css` artifacts are missing or older
 * than the `.pc` source (or any transitive relative or package `.pc` import).
 * @param {string} pcPath
 * @param {Set<string>} [seen]
 * @returns {boolean}
 */
export function isPcOutputStale(pcPath, seen = new Set()) {
  const tsxPath = `${pcPath}.tsx`;
  const cssPath = `${pcPath}.css`;
  if (!existsSync(tsxPath) || !existsSync(cssPath)) return true;

  const outMtime = Math.max(statSync(tsxPath).mtimeMs, statSync(cssPath).mtimeMs);
  const newestSourceMtime = newestPcDepMtime(pcPath, seen);
  return newestSourceMtime > outMtime;
}

/**
 * Compute the newest mtime across `pcPath` and its transitive relative & package `.pc` imports.
 * @param {string} pcPath
 * @param {Set<string>} seen
 * @returns {number}
 */
function newestPcDepMtime(pcPath, seen) {
  const abs = resolve(pcPath);
  if (seen.has(abs) || !existsSync(abs)) return 0;
  seen.add(abs);
  let newest = statSync(abs).mtimeMs;
  try {
    const src = readFileSync(abs, 'utf8');
    const importRe = /^\s*import\s+["']([^"']+)["']/gm;
    for (const m of src.matchAll(importRe)) {
      const spec = m[1];
      let dep = null;
      if (spec.startsWith('.')) {
        dep = resolve(dirname(abs), spec.endsWith('.pc') ? spec : `${spec}.pc`);
      } else {
        const pkgRes = resolvePackagePcFile(abs, spec);
        if (pkgRes) dep = pkgRes.absPath;
      }
      if (!dep) continue;
      const depMtime = newestPcDepMtime(dep, seen);
      if (depMtime > newest) newest = depMtime;
    }
  } catch {
    // If reading fails, force a compile attempt so Rust reports a clean diagnostic.
    return Number.POSITIVE_INFINITY;
  }
  return newest;
}

/**
 * @typedef {Object} PaperclipHmrOptions
 * @property {string} [repoRoot]
 * @property {string[]} [dirs]
 * @property {string[]} [watchDirs]
 * @property {string[]} [extraEntries]
 * @property {boolean} [emitDts]
 * @property {(pcPath: string, args: string[]) => Promise<string>} [compileRunner]
 */

/**
 * @param {PaperclipHmrOptions} [options]
 * @returns {import('vite').Plugin}
 */
export function paperclipHmrPlugin(options = {}) {
  const config = loadDotworkConfig(options.repoRoot ?? process.cwd());
  const resolvedConfig = resolvePaperclipPaths(config);
  const repoRoot = options.repoRoot ? resolve(options.repoRoot) : resolvedConfig.rootDir;

  const configuredDirs = (options.dirs ?? config.paperclip.dirs).map((d) =>
    isAbsolute(d) ? d : resolve(repoRoot, d),
  );
  const watchDirs = new Set(
    (options.watchDirs ?? config.paperclip.watch).map((d) =>
      isAbsolute(d) ? d : resolve(repoRoot, d),
    ),
  );
  for (const dir of configuredDirs) {
    watchDirs.add(dir);
  }
  const extraEntries = new Set(
    (options.extraEntries ?? config.paperclip.entries).map((f) =>
      isAbsolute(f) ? f : resolve(repoRoot, f),
    ),
  );
  const emitDts = options.emitDts ?? config.paperclip.emitDts;

  /** @type {import('vite').ViteDevServer | null} */
  let devServer = null;
  let compiling = false;
  const pendingChanged = new Set();
  /** @type {Map<string, Promise<void>>} */
  const inFlightCompiles = new Map();

  /**
   * Run `pc-react` with the given arguments.
   * @param {string[]} args
   */
  const runPcReact = async (args) => {
    if (options.compileRunner) {
      return options.compileRunner(repoRoot, args);
    }
    const { cmd, args: fullArgs } = buildBinCommand(repoRoot, 'pc-react', args);
    const { stdout } = await execFileAsync(cmd, fullArgs, {
      cwd: repoRoot,
      env: { ...process.env, RUSTC_WRAPPER: '' },
    });
    return stdout;
  };

  /**
   * Ensure a single directly imported `.pc` file is compiled up-to-date.
   * Deduplicates concurrent compiles for the same file.
   * @param {string} pcPath
   */
  const ensureCompiled = async (pcPath) => {
    const abs = resolve(pcPath);
    if (!isPcOutputStale(abs)) return;

    const existing = inFlightCompiles.get(abs);
    if (existing) {
      await existing;
      return;
    }

    const args = ['--json'];
    if (emitDts) args.push('--dts');
    args.push(abs);

    const task = runPcReact(args)
      .then(() => undefined)
      .finally(() => {
        inFlightCompiles.delete(abs);
      });
    inFlightCompiles.set(abs, task);
    await task;
  };

  const buildBatchArgs = (batch) => {
    const args = ['--json'];
    if (emitDts) args.push('--dts');
    for (const f of batch) {
      args.push('--changed', f);
    }
    const dirList = Array.from(watchDirs).filter((d) => existsSync(d));
    for (const dir of dirList) {
      args.push('--dir', dir);
    }
    for (const entry of extraEntries) {
      if (existsSync(entry) && !dirList.some((d) => entry.startsWith(d + '/') || entry === d)) {
        args.push(entry);
      }
    }
    return args;
  };

  const buildDomBatchArgs = (batch) => {
    const args = ['--json'];
    for (const f of batch) {
      args.push('--changed', f);
    }
    const dirList = Array.from(watchDirs).filter((d) => existsSync(d));
    for (const dir of dirList) {
      args.push('--dir', dir);
    }
    for (const entry of extraEntries) {
      if (existsSync(entry) && !dirList.some((d) => entry.startsWith(d + '/') || entry === d)) {
        args.push(entry);
      }
    }
    return args;
  };

  const hasSiblingDomTargets = (files) =>
    files.some((f) => {
      const stem = f.endsWith('.pc') ? f.slice(0, -3) : f;
      return existsSync(`${stem}.pc.dom.ts`) || existsSync(`${stem}.pc.dom.mjs`);
    });

  const compilePending = (server) => {
    if (compiling || pendingChanged.size === 0) return;
    compiling = true;
    const batch = Array.from(pendingChanged);
    pendingChanged.clear();
    const t0 = Date.now();

    const finishBatch = () => {
      compiling = false;
      if (pendingChanged.size > 0) {
        compilePending(server);
      }
    };

    const runDomIfNeeded = (compiledFiles) => {
      const candidates = compiledFiles.length > 0 ? compiledFiles : batch;
      if (!hasSiblingDomTargets(candidates)) {
        finishBatch();
        return;
      }
      const domArgs = buildDomBatchArgs(batch);
      const { cmd: domCmd, args: domFullArgs } = buildBinCommand(repoRoot, 'pc-dom', domArgs);
      execFile(
        domCmd,
        domFullArgs,
        { cwd: repoRoot, env: { ...process.env, RUSTC_WRAPPER: '' } },
        (domErr, domStdout, domStderr) => {
          const domDt = Date.now() - t0;
          if (domErr) {
            server.config.logger.error(
              `[paperclip-hmr] pc-dom failed (${domDt}ms): ${domStderr || domErr.message}`,
            );
          } else {
            try {
              const domReport = JSON.parse(domStdout.trim());
              const domCompiled = Array.isArray(domReport?.compiled) ? domReport.compiled : [];
              const domStructural = domCompiled.filter((c) => c.domChanged).length;
              if (domCompiled.length > 0) {
                server.config.logger.info(
                  `[paperclip-hmr] pc-dom updated ${domCompiled.length} entry(s) in ${domDt}ms (${domStructural} structural)`,
                );
              }
            } catch {
              // Ignore non-JSON output
            }
          }
          finishBatch();
        },
      );
    };

    const args = buildBatchArgs(batch);
    const { cmd, args: fullArgs } = buildBinCommand(repoRoot, 'pc-react', args);

    execFile(
      cmd,
      fullArgs,
      { cwd: repoRoot, env: { ...process.env, RUSTC_WRAPPER: '' } },
      (err, stdout, stderr) => {
        const dt = Date.now() - t0;
        let compiledFiles = [];
        if (err) {
          server.config.logger.error(
            `[paperclip-hmr] pc-react failed (${dt}ms): ${stderr || err.message}`,
          );
        } else {
          try {
            const report = JSON.parse(stdout.trim());
            const compiled = Array.isArray(report?.compiled) ? report.compiled : [];
            compiledFiles = compiled.map((c) => c.file).filter(Boolean);
            const cssOnly = compiled.filter((c) => c.cssChanged && !c.tsxChanged).length;
            const structural = compiled.filter((c) => c.tsxChanged).length;
            server.config.logger.info(
              `[paperclip-hmr] ${compiled.length} entry(s) in ${dt}ms (${cssOnly} style-only, ${structural} structural)`,
            );
            // Notify any connected browser live shim so matching overlays hand off to Vite cleanly.
            if (compiled.length > 0) {
              server.ws.send({
                type: 'custom',
                event: 'paperclip:bundler-confirm',
                data: {
                  compiled: compiled.map((c) => ({
                    file: relative(repoRoot, c.file),
                    styleHash: c.styleHash,
                    tsxChanged: c.tsxChanged,
                    cssChanged: c.cssChanged,
                  })),
                },
              });
            }
          } catch {
            server.config.logger.info(`[paperclip-hmr] compiled in ${dt}ms`);
          }
        }
        runDomIfNeeded(compiledFiles);
      },
    );
  };

  return {
    name: 'dotwork-paperclip-hmr',
    enforce: 'pre',

    async resolveId(source, importer) {
      const cleanSource = stripQuery(source);
      if (!cleanSource.endsWith('.pc')) return null;

      let pcPath;
      if (isAbsolute(cleanSource)) {
        pcPath = resolve(cleanSource);
      } else if (cleanSource.startsWith('.')) {
        if (importer) {
          const cleanImporter = stripQuery(importer);
          pcPath = resolve(dirname(cleanImporter), cleanSource);
        } else {
          pcPath = resolve(repoRoot, cleanSource);
        }
      } else {
        const anchor = importer ? stripQuery(importer) : resolve(repoRoot, 'index.ts');
        const pkgRes = resolvePackagePcFile(anchor, cleanSource);
        if (!pkgRes) return null;
        pcPath = pkgRes.absPath;
        if (pkgRes.isWorkspaceLink && !watchDirs.has(pkgRes.pcDir)) {
          watchDirs.add(pkgRes.pcDir);
          if (devServer) devServer.watcher.add(pkgRes.pcDir);
        }
      }

      if (!existsSync(pcPath)) return null;

      // Track ad-hoc `.pc` imports so edits hot-reload automatically during `vite dev`.
      const pcDir = dirname(pcPath);
      if (!watchDirs.has(pcDir)) {
        watchDirs.add(pcDir);
        if (devServer) devServer.watcher.add(pcDir);
      }
      extraEntries.add(pcPath);

      await ensureCompiled(pcPath);

      const queryIdx = source.indexOf('?');
      const suffix = queryIdx === -1 ? '' : source.slice(queryIdx);
      return `${pcPath}.tsx${suffix}`;
    },

    async load(id) {
      const cleanId = stripQuery(id);
      if (!cleanId.endsWith('.pc') || !existsSync(cleanId)) return null;
      await ensureCompiled(cleanId);
      return readFileSync(`${cleanId}.tsx`, 'utf8');
    },

    configureServer(server) {
      devServer = server;
      for (const dir of watchDirs) {
        if (existsSync(dir)) {
          server.watcher.add(dir);
        }
      }
      const onPcUpdate = (filePath) => {
        if (!filePath.endsWith('.pc')) return;
        const abs = resolve(filePath);
        const inWatched = Array.from(watchDirs).some(
          (d) => abs === d || abs.startsWith(d + '/') || abs.startsWith(d + '\\'),
        );
        if (!inWatched && !extraEntries.has(abs)) return;
        pendingChanged.add(abs);
        compilePending(server);
      };
      server.watcher.on('change', onPcUpdate);
      server.watcher.on('add', onPcUpdate);
    },
  };
}
