#!/usr/bin/env node
// Build @dotwork/player:
// 1) Code-split ESM package outputs in `dist/` (engines as lazy chunks).
// 2) Lean shader-only standalone browser embed `dist/dotwork-player-shader.js` (+ `dist/player_wasm_bg.wasm`)
//    with ZERO Brushwork/particle-shapes/web-frame/legacy-ReaderPlayer bloat.
// 3) Full multi-engine standalone browser embed `dist/dotwork-player.js` (+ `dist/player_wasm_bg.wasm`).
import { copyFileSync, existsSync, mkdirSync, rmSync, writeFileSync } from 'node:fs';
import { dirname, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { build } from 'esbuild';

const here = dirname(fileURLToPath(import.meta.url));
const pkgRoot = resolve(here, '..');
const distDir = resolve(pkgRoot, 'dist');
rmSync(distDir, { recursive: true, force: true });
mkdirSync(distDir, { recursive: true });
const playerWasmPath = resolve(pkgRoot, '../render-host/wasm/pkg-player/player_wasm_bg.wasm');
const brushworkWasmPath = resolve(pkgRoot, '../particle-host/wasm/pkg-brushwork/brushwork_wasm_bg.wasm');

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
    '@dotwork/particle-host/*',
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
    'engines/shader': 'src/engines/shader.ts',
    'engines/brushwork': 'src/engines/brushwork.ts',
    'engines/web-frame': 'src/engines/web-frame.ts',
  },
});

// Lean shader-only standalone embed (`dist/dotwork-player-shader.js`):
// Routes `wgsl` directly to `engines/shader.ts` (WebGPU + direct WebGL2 + lean `pkg-player` WASM)
// and excludes Brushwork/particle-shapes/web-frame/legacy-canvas completely.
const shaderAdapterPlugin = {
  name: 'dotwork-shader-adapter',
  setup(b) {
    b.onResolve({ filter: /^\.\/engines\/wgsl\.ts$/ }, () => ({
      path: 'shader-entry',
      namespace: 'dotwork-shader-entry',
    }));
    b.onLoad({ filter: /.*/, namespace: 'dotwork-shader-entry' }, () => ({
      contents: `export { createShaderEngine as createEngine } from './src/engines/shader.ts';`,
      resolveDir: pkgRoot,
      loader: 'js',
    }));
    b.onResolve({ filter: /^\.\/engines\/(brushwork|web-frame)\.ts$/ }, (args) => ({
      path: args.path,
      namespace: 'dotwork-shader-stub',
    }));
    b.onLoad({ filter: /.*/, namespace: 'dotwork-shader-stub' }, (args) => ({
      contents: `export const createEngine = async () => { throw new Error("dotwork-player-shader.js supports compiled GPU shader bundles only; load dotwork-player.js for ${args.path}."); };`,
      loader: 'js',
    }));
  },
};

await build({
  bundle: true,
  format: 'esm',
  target: 'es2022',
  platform: 'browser',
  splitting: false,
  minify: true,
  sourcemap: true,
  entryPoints: ['src/embed.ts'],
  outfile: 'dist/dotwork-player-shader.js',
  plugins: [shaderAdapterPlugin],
  logLevel: 'info',
});

// Full multi-engine standalone drop-in embed (`dist/dotwork-player.js`) for static HTML pages.
await build({
  bundle: true,
  format: 'esm',
  target: 'es2022',
  platform: 'browser',
  splitting: false,
  minify: true,
  sourcemap: true,
  entryPoints: ['src/embed.ts'],
  outfile: 'dist/dotwork-player.js',
  logLevel: 'info',
});

mkdirSync(resolve(pkgRoot, 'dist'), { recursive: true });
copyFileSync(playerWasmPath, resolve(pkgRoot, 'dist/player_wasm_bg.wasm'));
if (existsSync(brushworkWasmPath)) {
  copyFileSync(brushworkWasmPath, resolve(pkgRoot, 'dist/brushwork_wasm_bg.wasm'));
}

// 4) Self-contained ESM package (`dist/standalone/`) bundling internal workspace deps
//    (`@dotwork/particle-host`, `@dotwork/render-host`, `@dotwork/code-runtime`) with ONLY
//    `react` / `react-dom` external — directly consumable by external Vite / Tauri v2 apps
//    without `workspace:*` protocol breakage.
const standaloneDir = resolve(pkgRoot, 'dist/standalone');
mkdirSync(standaloneDir, { recursive: true });
await build({
  bundle: true,
  format: 'esm',
  target: 'es2022',
  platform: 'browser',
  splitting: true,
  outdir: standaloneDir,
  external: ['react', 'react-dom', 'react-dom/server'],
  sourcemap: true,
  minify: false,
  entryPoints: {
    index: 'src/index.ts',
    react: 'src/react.ts',
    element: 'src/element.ts',
    embed: 'src/embed.ts',
  },
  logLevel: 'info',
});
copyFileSync(playerWasmPath, resolve(standaloneDir, 'player_wasm_bg.wasm'));
if (existsSync(brushworkWasmPath)) {
  copyFileSync(brushworkWasmPath, resolve(standaloneDir, 'brushwork_wasm_bg.wasm'));
}
writeFileSync(
  resolve(standaloneDir, 'index.d.ts'),
  `export type DotworkSource = string | URL | ArrayBuffer | Uint8Array;
export type Fit = 'cover' | 'contain' | 'fill' | 'none';
export type CalmSetting = 'auto' | 'always' | 'never' | boolean;
export type ParamInput = number | string | boolean | readonly number[];
export type SlotInput = string | HTMLImageElement | HTMLCanvasElement | ImageBitmap | null;
export type DriverInput = number;
export type TransitionInput = { duration?: number; easing?: string; family?: string; [k: string]: unknown };
export type CueEvent = { name: string; payload?: unknown };
export type PlayerStateEvent = { scene: string; index?: number };
export type PlayerInterface = {
  params?: ReadonlyArray<{ id: string; label?: string; default?: unknown; [k: string]: unknown }>;
  roles?: ReadonlyArray<{ role: string; [k: string]: unknown }>;
  scenes?: ReadonlyArray<{ id: string; name?: string; [k: string]: unknown }>;
  [k: string]: unknown;
};
export interface PlayerOptions {
  fit?: Fit;
  aspect?: number | string | null;
  calm?: CalmSetting;
  playing?: boolean;
  maxDpr?: number;
  physicalScale?: number | 'auto';
  pauseWhenOffscreen?: boolean;
  stopAtPass?: string | null;
  transparent?: boolean;
  readerWasm?: unknown;
}
export interface DotworkPlayer {
  readonly element: HTMLElement;
  setParam(id: string, value: ParamInput): void;
  setRole(role: string, color: string): void;
  setSlot(id: string, value: SlotInput): void;
  setDriver(id: string, value: DriverInput): void;
  goToScene(scene: string, transition?: TransitionInput | null): void;
  setPlaying(playing: boolean): void;
  setCalm(calm: CalmSetting): void;
  setFit(fit: Fit): void;
  setStopAtPass(pass: string | null): void;
  on(event: 'ready', cb: (iface: PlayerInterface) => void): () => void;
  on(event: 'cue', cb: (ev: CueEvent) => void): () => void;
  on(event: 'scene', cb: (ev: PlayerStateEvent) => void): () => void;
  on(event: 'error', cb: (err: unknown) => void): () => void;
  dispose(): void;
}
export declare function createPlayer(src: DotworkSource, options?: PlayerOptions): DotworkPlayer;
`,
);
writeFileSync(
  resolve(standaloneDir, 'react.d.ts'),
  `import type { ReactElement } from 'react';
import type {
  CalmSetting,
  CueEvent,
  DotworkPlayer,
  DotworkSource,
  DriverInput,
  Fit,
  ParamInput,
  PlayerInterface,
  PlayerOptions,
  PlayerStateEvent,
  SlotInput,
  TransitionInput,
} from './index.js';

export interface DotworkCanvasProps {
  src: DotworkSource;
  fit?: Fit;
  aspect?: number | string | null;
  calm?: CalmSetting;
  playing?: boolean;
  maxDpr?: number;
  physicalScale?: number | 'auto';
  pauseWhenOffscreen?: boolean;
  stopAtPass?: string | null;
  transparent?: boolean;
  interactive?: boolean;
  scrollTarget?: { current: Element | null } | Element | string | 'viewport' | null;
  scrollSpring?: { smooth?: number; driver?: string };
  params?: Record<string, ParamInput>;
  roles?: Record<string, string>;
  slots?: Record<string, SlotInput>;
  drivers?: Record<string, DriverInput>;
  scene?: string;
  transition?: TransitionInput | null;
  readerWasm?: unknown;
  className?: string;
  style?: Record<string, string | number>;
  onReady?: (iface: PlayerInterface) => void;
  onCue?: (event: CueEvent) => void;
  onScene?: (event: PlayerStateEvent) => void;
  onError?: (error: unknown) => void;
}

export declare function DotworkCanvas(props: DotworkCanvasProps): ReactElement;
export declare function useDotwork(
  src: DotworkSource,
  options?: PlayerOptions,
): { ref: { current: HTMLDivElement | null }; player: DotworkPlayer | null };
`,
);
writeFileSync(
  resolve(standaloneDir, 'package.json'),
  JSON.stringify(
    {
      name: '@dotwork/player',
      version: '0.1.0',
      type: 'module',
      sideEffects: ['./element.js', './embed.js'],
      exports: {
        '.': { types: './index.d.ts', import: './index.js' },
        './react': { types: './react.d.ts', import: './react.js' },
        './element': './element.js',
        './embed': './embed.js',
      },
      peerDependencies: {
        react: '^19.0.0',
      },
      peerDependenciesMeta: {
        react: { optional: true },
      },
    },
    null,
    2,
  ) + '\n',
);
writeFileSync(
  resolve(standaloneDir, 'README.md'),
  `# @dotwork/player (Standalone ESM Dist)

Self-contained browser & React 19 bundle for playing compiled \`.dotwork\` artworks
(WGSL skins and transparent Brushwork books) in external Vite / Tauri v2 apps.

## Usage (React + Vite)

\`\`\`tsx
import { DotworkCanvas } from '@dotwork/player/react';
import bgUrl from './mothership-bg.dotwork?url';

<DotworkCanvas
  src={bgUrl}
  transparent
  roles={{ ink: 'var(--theme-accent)' }}
  params={{ density: 1.25 }}
/>;
\`\`\`

## Tauri v2 / WKWebView CSP

Include \`'wasm-unsafe-eval'\` in \`script-src\` and allow \`blob:\` / \`data:\` in \`img-src\`
inside \`tauri.conf.json\`:

\`\`\`json
{
  "app": {
    "security": {
      "csp": "default-src 'self'; script-src 'self' 'wasm-unsafe-eval'; img-src 'self' asset: https://asset.localhost data: blob:; style-src 'self' 'unsafe-inline'"
    }
  }
}
\`\`\`
`,
);
