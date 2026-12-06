// Vite Paperclip HMR Plugin — incremental Rust compiler bridge (`pc-react --changed --json`).
// Watches `.pc` files, compiles ONLY the changed `.pc` file + transitive reverse dependents
// via the prebuilt Rust `pc-react` binary (~5-12ms), preserves `.pc.tsx` mtime when bytes
// are identical (yielding pure Vite CSS HMR with zero React remount on style/token edits!),
// and broadcasts `paperclip:bundler-confirm` so any active Studio live overlay reconciles cleanly.

import { execFile } from 'node:child_process';
import { existsSync } from 'node:fs';
import { resolve, relative } from 'node:path';

/**
 * @param {{ repoRoot: string; watchDirs?: string[]; extraEntries?: string[] }} options
 * @returns {import('vite').Plugin}
 */
export function paperclipHmrPlugin(options) {
  const repoRoot = options.repoRoot;
  const watchDirs = (options.watchDirs ?? [
    'libs/ui/src/studio-ui.dotproj/pc',
    'libs/ui/src/primitives',
  ]).map((d) => resolve(repoRoot, d));
  const extraEntries = (options.extraEntries ?? [
    'libs/ui/src/primitives/StatusToast.pc',
  ]).map((f) => resolve(repoRoot, f));

  const releaseBin = resolve(repoRoot, 'libs/rust/target/release/pc-react');
  const debugBin = resolve(repoRoot, 'libs/rust/target/debug/pc-react');
  const cargoManifest = resolve(repoRoot, 'libs/rust/Cargo.toml');

  let compiling = false;
  const pendingChanged = new Set();

  const compilePending = (server) => {
    if (compiling || pendingChanged.size === 0) return;
    compiling = true;
    const batch = Array.from(pendingChanged);
    pendingChanged.clear();
    const t0 = Date.now();

    const args = ['--json'];
    for (const f of batch) {
      args.push('--changed', f);
    }
    for (const dir of watchDirs) {
      if (existsSync(dir)) args.push('--dir', dir);
    }
    for (const entry of extraEntries) {
      if (existsSync(entry) && !watchDirs.some((d) => entry.startsWith(d))) {
        args.push(entry);
      }
    }

    const bin = existsSync(releaseBin) ? releaseBin : existsSync(debugBin) ? debugBin : null;
    const cmd = bin ?? 'cargo';
    const fullArgs = bin
      ? args
      : ['run', '--quiet', '--manifest-path', cargoManifest, '--bin', 'pc-react', '--', ...args];

    execFile(
      cmd,
      fullArgs,
      { cwd: repoRoot, env: { ...process.env, RUSTC_WRAPPER: '' } },
      (err, stdout, stderr) => {
        compiling = false;
        const dt = Date.now() - t0;
        if (err) {
          server.config.logger.error(
            `[paperclip-hmr] pc-react failed (${dt}ms): ${stderr || err.message}`,
          );
        } else {
          try {
            const report = JSON.parse(stdout.trim());
            const compiled = Array.isArray(report?.compiled) ? report.compiled : [];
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
        if (pendingChanged.size > 0) {
          compilePending(server);
        }
      },
    );
  };

  return {
    name: 'dotwork-paperclip-hmr',
    apply: 'serve',
    configureServer(server) {
      for (const dir of watchDirs) {
        if (existsSync(dir)) {
          server.watcher.add(dir);
        }
      }
      server.watcher.on('change', (filePath) => {
        if (!filePath.endsWith('.pc')) return;
        const inWatched = watchDirs.some((d) => filePath.startsWith(d));
        if (!inWatched) return;
        pendingChanged.add(filePath);
        compilePending(server);
      });
    },
  };
}
