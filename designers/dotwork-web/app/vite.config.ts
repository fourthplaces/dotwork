import { defineConfig, type Plugin } from 'vite';
import { spawn, type ChildProcess } from 'node:child_process';
import { existsSync } from 'node:fs';
import { resolve } from 'node:path';
import { paperclipHmrPlugin } from '../../../scripts/vite-paperclip-hmr.mjs';
import { stripMachineSchemasPlugin } from '../../../scripts/vite-strip-machine-schemas.mjs';
import { studioManualChunks } from '../../../scripts/vite-studio-chunks.mjs';

const REPO_ROOT = resolve(__dirname, '../../..');
const DEFAULT_COMPANION_PORT = 8651;

/** Spawn the Rust dotwork-serve companion if it isn't already running. */
function dotworkWorkspace(): Plugin {
  let child: ChildProcess | null = null;
  const port = Number(process.env.DOTWORK_SERVER_PORT) || DEFAULT_COMPANION_PORT;
  const disabled = (process.env.DOTWORK_SERVER || '').trim().toLowerCase() === 'off';

  return {
    name: 'dotwork-workspace',
    apply: 'serve',
    async configureServer(server) {
      if (disabled) return;

      // Check if the companion is already up.
      const controller = new AbortController();
      const timer = setTimeout(() => controller.abort(), 500);
      try {
        const resp = await fetch(`http://127.0.0.1:${port}/api/dotwork/health`, {
          signal: controller.signal,
        });
        clearTimeout(timer);
        if (resp.ok) return; // already running
      } catch {
        clearTimeout(timer);
        // Not running: start it.
      }

      const customBin = (process.env.DOTWORK_SERVER_BIN || '').trim();
      const prebuiltCandidates = [
        resolve(REPO_ROOT, 'libs/rust/target/release/dotwork-serve'),
        resolve(REPO_ROOT, 'libs/rust/target/debug/dotwork-serve'),
      ];
      const resolvedBin = customBin || prebuiltCandidates.find((p) => existsSync(p)) || '';
      const cmd = resolvedBin || 'cargo';
      const args = resolvedBin
        ? ['--port', String(port)]
        : [
            'run', '--quiet',
            '--manifest-path', resolve(REPO_ROOT, 'libs/rust/Cargo.toml'),
            '-p', 'dotwork-server', '--bin', 'dotwork-serve',
            '--', '--port', String(port),
          ];

      // Forward DOTWORK_PROJECTS_DIR (default: <repo>/projects unless DOTWORK_WORKSPACE_ROOTS set)
      // and clear RUSTC_WRAPPER so stale global sccache wrappers never break cargo fallback on macOS.
      const env: Record<string, string> = { ...process.env, RUSTC_WRAPPER: '' } as Record<string, string>;
      if (!env.DOTWORK_WORKSPACE_ROOTS && !env.DOTWORK_PROJECTS_DIR) {
        env.DOTWORK_PROJECTS_DIR = resolve(REPO_ROOT, 'projects');
      }

      try {
        child = spawn(cmd, args, { cwd: REPO_ROOT, env, stdio: 'inherit' });
        child.on('error', (err) => {
          console.warn(`[dotwork-workspace] companion error: ${err.message}`);
        });
      } catch (err) {
        console.warn(`[dotwork-workspace] failed to start companion: ${err}`);
      }

      // Wait briefly for the companion health endpoint before Vite serves the first gallery request.
      if (child) {
        const deadline = Date.now() + (Number(process.env.DOTWORK_SERVER_WAIT_MS) || 15_000);
        while (Date.now() < deadline && child && child.exitCode === null) {
          const probe = new AbortController();
          const t = setTimeout(() => probe.abort(), 300);
          try {
            const resp = await fetch(`http://127.0.0.1:${port}/api/dotwork/health`, {
              signal: probe.signal,
            });
            clearTimeout(t);
            if (resp.ok) break;
          } catch {
            clearTimeout(t);
          }
          await new Promise((r) => setTimeout(r, 150));
        }
      }

      // Clean up on server close or process exit.
      const kill = () => {
        if (child && !child.killed) {
          child.kill();
          child = null;
        }
      };
      server.httpServer?.on('close', kill);
      process.on('exit', kill);
    },
  };
}

export default defineConfig({
  plugins: [
    dotworkWorkspace(),
    paperclipHmrPlugin({ repoRoot: REPO_ROOT }),
    stripMachineSchemasPlugin(),
  ],
  build: {
    target: 'es2022',
    rollupOptions: {
      output: { manualChunks: studioManualChunks },
    },
  },
  server: {
    port: 5185,
    fs: {
      allow: [REPO_ROOT, resolve(REPO_ROOT, '../paperclip-next')],
    },
    proxy: {
      '/api/dotwork': {
        target: `http://127.0.0.1:${Number(process.env.DOTWORK_SERVER_PORT) || DEFAULT_COMPANION_PORT}`,
        ws: true,
      },
      '/ws': {
        target: `http://127.0.0.1:${Number(process.env.DOTWORK_SERVER_PORT) || DEFAULT_COMPANION_PORT}`,
        ws: true,
      },
      '/mcp': `http://127.0.0.1:${Number(process.env.DOTWORK_SERVER_PORT) || DEFAULT_COMPANION_PORT}`,
    },
  },
});
