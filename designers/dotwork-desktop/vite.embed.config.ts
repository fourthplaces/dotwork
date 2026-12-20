import { defineConfig } from 'vite';
import { resolve } from 'node:path';
import { stripMachineSchemasPlugin } from '../../scripts/vite-strip-machine-schemas.mjs';
import { studioManualChunks } from '../../scripts/vite-studio-chunks.mjs';

// The single-session Studio page (`embed.html`), built with relative asset paths so any
// static server can host it under any prefix (`dotwork-serve --studio dist-embed` serves it
// at `/studio/`).
export default defineConfig({
  plugins: [stripMachineSchemasPlugin()],
  base: './',
  clearScreen: false,
  build: {
    target: 'es2022',
    outDir: 'dist-embed',
    rollupOptions: {
      input: resolve(__dirname, 'embed.html'),
      output: { manualChunks: studioManualChunks },
    },
  },
});
