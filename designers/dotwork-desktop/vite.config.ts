import { defineConfig } from 'vite';
import react from '@vitejs/plugin-react';
import { resolve } from 'node:path';
import { paperclipHmrPlugin } from '../../scripts/vite-paperclip-hmr.mjs';
import { stripMachineSchemasPlugin } from '../../scripts/vite-strip-machine-schemas.mjs';

const REPO_ROOT = resolve(__dirname, '../..');

export default defineConfig({
  base: './',
  plugins: [
    react(),
    paperclipHmrPlugin({ repoRoot: REPO_ROOT }),
    stripMachineSchemasPlugin(),
  ],
  clearScreen: false,
  server: {
    port: 1420,
    strictPort: true,
    host: '127.0.0.1',
  },
  build: {
    target: 'es2022',
    outDir: 'dist',
  },
});
