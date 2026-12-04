#!/usr/bin/env node
// Build @dotwork/player: ESM with code splitting, engines as separate chunks (lazy import).
import { build } from 'esbuild';

const shared = {
  bundle: true,
  format: 'esm',
  target: 'es2022',
  platform: 'browser',
  splitting: true,
  outdir: 'dist',
  external: [
    'react',
    'react-dom',
    'react-dom/server',
    '@dotwork/particle-host',
    '@dotwork/render-host',
    '@dotwork/render-host/*',
  ],
  sourcemap: true,
  minify: false,
  logLevel: 'info',
};

await build({
  ...shared,
  entryPoints: {
    index: 'src/index.ts',
    react: 'src/react.ts',
    element: 'src/element.ts',
    embed: 'src/embed.ts',
    'engines/wgsl': 'src/engines/wgsl.ts',
    'engines/brushwork': 'src/engines/brushwork.ts',
    'engines/web-frame': 'src/engines/web-frame.ts',
  },
});
