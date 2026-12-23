import { defineConfig } from 'vite';
import { resolve } from 'node:path';
import { paperclipHmrPlugin } from '../../scripts/vite-paperclip-hmr.mjs';
import { paraglideVite } from '@fourthplaces/paraglide/vite';
import { stripMachineSchemasPlugin } from '../../scripts/vite-strip-machine-schemas.mjs';
import { studioManualChunks } from '../../scripts/vite-studio-chunks.mjs';

const REPO_ROOT = resolve(__dirname, '../..');

export default defineConfig({
  base: './',
  plugins: [
    paperclipHmrPlugin({ repoRoot: REPO_ROOT }),
    stripMachineSchemasPlugin(),
    paraglideVite({ repo: 'fourthplaces/dotwork' }),
  ],
  clearScreen: false,
  server: {
    port: 1420,
    strictPort: true,
    host: '127.0.0.1',
    fs: {
      allow: [REPO_ROOT, resolve(REPO_ROOT, '../paperclip-next')],
    },
  },
  build: {
    target: 'es2022',
    outDir: 'dist',
    rollupOptions: {
      output: { manualChunks: studioManualChunks },
    },
  },
});
