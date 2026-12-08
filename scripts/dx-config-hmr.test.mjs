// Node tests for shared `dotwork.toml` config loader (`scripts/dotwork-config.mjs`),
// fast binary runner (`scripts/pc-bin.mjs`), and zero-ceremony `.pc` Vite resolution
// (`scripts/vite-paperclip-hmr.mjs`).

import assert from 'node:assert/strict';
import {
  existsSync,
  mkdtempSync,
  mkdirSync,
  readFileSync,
  realpathSync,
  rmSync,
  symlinkSync,
  utimesSync,
  writeFileSync,
} from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import test from 'node:test';

import {
  findDotworkConfig,
  loadDotworkConfig,
  parseToml,
  resolvePaperclipPaths,
} from './dotwork-config.mjs';
import { buildBinCommand, expandBinArgs, resolvePrebuiltBin } from './pc-bin.mjs';
import { isPcOutputStale, paperclipHmrPlugin } from './vite-paperclip-hmr.mjs';

const REPO_ROOT = resolve(import.meta.dirname, '..');

test('parseToml handles sections, multi-line arrays, booleans, and # inside quoted strings', () => {
  const parsed = parseToml(`
# Top comment
[paperclip]
dirs = [
  "src/pc", # inline comment
  "libs/design/pc",
]
entries = ["src/Toast.pc"]
accent = "#6366f1" # keep hash inside quotes!
emit_dts = true

[export]
player_js = "dist/dotwork-player.js"

[mcp]
url = "http://127.0.0.1:8651/mcp"
`);
  assert.deepEqual(parsed.paperclip.dirs, ['src/pc', 'libs/design/pc']);
  assert.deepEqual(parsed.paperclip.entries, ['src/Toast.pc']);
  assert.equal(parsed.paperclip.accent, '#6366f1');
  assert.equal(parsed.paperclip.emit_dts, true);
  assert.equal(parsed.export.player_js, 'dist/dotwork-player.js');
  assert.equal(parsed.mcp.url, 'http://127.0.0.1:8651/mcp');
});

test('parseToml parses [[array.of.tables]] without bleeding keys into preceding sections', () => {
  const parsed = parseToml(`
[paperclip]
dirs = ["src/pc"]
target = "react"

[[paperclip.fonts]]
family = "Inter"
weight = "400 700"

[[paperclip.targets]]
target = "swiftui"
out = "ios/Generated"
`);
  assert.equal(parsed.paperclip.target, 'react');
  assert.equal(parsed.paperclip.family, undefined);
  assert.equal(parsed.paperclip.out, undefined);
  assert.deepEqual(parsed.paperclip.fonts, [{ family: 'Inter', weight: '400 700' }]);
  assert.deepEqual(parsed.paperclip.targets, [{ target: 'swiftui', out: 'ios/Generated' }]);
});

test('loadDotworkConfig discovers root dotwork.toml from nested directories', () => {
  const nested = join(REPO_ROOT, 'designers/dotwork-web/app');
  const found = findDotworkConfig(nested);
  assert.equal(found, join(REPO_ROOT, 'dotwork.toml'));

  const cfg = loadDotworkConfig(nested);
  assert.equal(cfg.rootDir, REPO_ROOT);
  assert.deepEqual(cfg.paperclip.dirs, ['libs/ui/src/studio-ui.dotproj/pc']);
  assert.deepEqual(cfg.paperclip.entries, ['libs/ui/src/primitives/StatusToast.pc']);
  assert.equal(cfg.paperclip.tokensEntry, 'libs/ui/src/studio-ui.dotproj/pc/tokens.pc');

  const resolved = resolvePaperclipPaths(cfg);
  assert.equal(resolved.dirs[0], join(REPO_ROOT, 'libs/ui/src/studio-ui.dotproj/pc'));
  assert.equal(resolved.entries[0], join(REPO_ROOT, 'libs/ui/src/primitives/StatusToast.pc'));
});

test('pc-bin expands missing paths from dotwork.toml and preserves explicit arguments', () => {
  const cfg = loadDotworkConfig(REPO_ROOT);

  const reactDefaults = expandBinArgs('pc-react', ['--check'], cfg);
  assert.deepEqual(reactDefaults, [
    '--check',
    '--dir',
    'libs/ui/src/studio-ui.dotproj/pc',
    'libs/ui/src/primitives/StatusToast.pc',
  ]);

  const reactExplicit = expandBinArgs('pc-react', ['--check', 'custom/Card.pc'], cfg);
  assert.deepEqual(reactExplicit, ['--check', 'custom/Card.pc']);

  const fmtDefaults = expandBinArgs('pc-fmt', ['--check'], cfg);
  assert.deepEqual(fmtDefaults, [
    '--check',
    'libs/ui/src/studio-ui.dotproj/pc',
    'libs/ui/src/primitives/StatusToast.pc',
  ]);

  const tokensDefaults = expandBinArgs('pc-tokens', ['--format', 'css'], cfg);
  assert.deepEqual(tokensDefaults, [
    '--format',
    'css',
    'libs/ui/src/studio-ui.dotproj/pc/tokens.pc',
  ]);
});

test('pc-bin prefers prebuilt release > debug > cargo fallback', () => {
  const root = mkdtempSync(join(tmpdir(), 'dotwork-pcbin-'));
  try {
    // Neither exists -> falls back to cargo
    const fallback = buildBinCommand(root, 'pc-react', ['--check']);
    assert.equal(fallback.cmd, 'cargo');
    assert.ok(fallback.args.includes('pc-react'));

    // Debug exists -> uses debug binary
    const debugDir = join(root, 'libs/rust/target/debug');
    mkdirSync(debugDir, { recursive: true });
    const debugBin = join(debugDir, 'pc-react');
    writeFileSync(debugBin, '#!/bin/sh\n');
    assert.equal(resolvePrebuiltBin(root, 'pc-react'), debugBin);

    // Release exists (same/newer mtime) -> prefers release over debug
    const releaseDir = join(root, 'libs/rust/target/release');
    mkdirSync(releaseDir, { recursive: true });
    const releaseBin = join(releaseDir, 'pc-react');
    writeFileSync(releaseBin, '#!/bin/sh\n');
    assert.equal(resolvePrebuiltBin(root, 'pc-react'), releaseBin);

    // Newer debug binary -> prefers fresh debug over stale release
    const future = new Date(Date.now() + 5_000);
    utimesSync(debugBin, future, future);
    assert.equal(resolvePrebuiltBin(root, 'pc-react'), debugBin);
  } finally {
    rmSync(root, { recursive: true, force: true });
  }
});

test('vite-paperclip-hmr resolves direct .pc imports via Rust compiler and stays backwards-compatible with .pc.tsx', async () => {
  const work = mkdtempSync(join(tmpdir(), 'dotwork-vite-pc-'));
  try {
    const pcDir = join(work, 'src/components');
    mkdirSync(pcDir, { recursive: true });
    writeFileSync(
      join(work, 'dotwork.toml'),
      `[paperclip]\ndirs = ["src/components"]\n`,
    );
    const tokensPc = join(pcDir, 'tokens.pc');
    const cardPc = join(pcDir, 'HeroCard.pc');
    writeFileSync(tokensPc, 'public token ink #f8fafc\npublic token bg #111827\n');
    writeFileSync(
      cardPc,
      `import "./tokens.pc" as theme
public component HeroCard {
  render div {
    style {
      background: var(theme.bg)
      color: var(theme.ink)
    }
    text "Hello Zero-Ceremony"
  }
}
`,
    );

    // Use the real prebuilt `pc-react` binary from this repo via DOTWORK_BIN_DIR!
    const realDebugDir = join(REPO_ROOT, 'libs/rust/target/debug');
    const realReleaseDir = join(REPO_ROOT, 'libs/rust/target/release');
    const prevBinDir = process.env.DOTWORK_BIN_DIR;
    process.env.DOTWORK_BIN_DIR = existsSync(join(realReleaseDir, 'pc-react'))
      ? realReleaseDir
      : realDebugDir;

    try {
      const plugin = paperclipHmrPlugin({ repoRoot: work });
      const importer = join(work, 'src/App.tsx');

      // 1. Existing `.pc.tsx` imports are left completely untouched (returns null).
      const passthrough = await plugin.resolveId('./components/HeroCard.pc.tsx', importer);
      assert.equal(passthrough, null);

      // 2. Direct `.pc` import compiles on-demand and resolves to `HeroCard.pc.tsx`.
      const resolved = await plugin.resolveId('./components/HeroCard.pc', importer);
      assert.equal(resolved, `${cardPc}.tsx`);
      assert.ok(existsSync(`${cardPc}.tsx`), 'HeroCard.pc.tsx should be emitted');
      assert.ok(existsSync(`${cardPc}.css`), 'HeroCard.pc.css should be emitted');
      const tsx = readFileSync(`${cardPc}.tsx`, 'utf8');
      assert.match(tsx, /export const HeroCard/);
      assert.match(tsx, /import "\.\/HeroCard\.pc\.css"/);

      // 3. Output is now fresh (not stale).
      assert.equal(isPcOutputStale(cardPc), false);

      // 4. Touching transitive dependency `tokens.pc` marks `HeroCard.pc` stale!
      const future = new Date(Date.now() + 5_000);
      utimesSync(tokensPc, future, future);
      assert.equal(isPcOutputStale(cardPc), true);

      // 5. Fallback `load(cardPc)` compiles and returns TSX source.
      const loaded = await plugin.load(cardPc);
      assert.equal(typeof loaded, 'string');
      assert.match(loaded, /export const HeroCard/);

      // 6. Emitting `.d.pc.ts` when `emitDts: true` produces typed arbitrary-extension declaration.
      const dtsPlugin = paperclipHmrPlugin({ repoRoot: work, emitDts: true });
      const future2 = new Date(Date.now() + 10_000);
      utimesSync(cardPc, future2, future2);
      await dtsPlugin.resolveId('./components/HeroCard.pc', importer);
      const arbDts = join(pcDir, 'HeroCard.d.pc.ts');
      assert.ok(existsSync(arbDts), 'HeroCard.d.pc.ts should be emitted with emitDts: true');
      assert.match(readFileSync(arbDts, 'utf8'), /export \* from "\.\/HeroCard\.pc\.tsx"/);
    } finally {
      if (prevBinDir === undefined) delete process.env.DOTWORK_BIN_DIR;
      else process.env.DOTWORK_BIN_DIR = prevBinDir;
    }
  } finally {
    rmSync(work, { recursive: true, force: true });
  }
});

test('vite-paperclip-hmr resolves bare package .pc imports and invalidates on transitive package edits', async () => {
  const work = mkdtempSync(join(tmpdir(), 'dw-hmr-pkg-'));
  try {
    const kitRoot = join(work, 'packages/mothership-kit');
    const kitPc = join(kitRoot, 'pc');
    mkdirSync(kitPc, { recursive: true });
    writeFileSync(
      join(kitRoot, 'package.json'),
      JSON.stringify({ name: '@mothership/kit', paperclip: { dir: 'pc' } }),
    );
    const themePc = join(kitPc, 'theme.pc');
    const buttonsPc = join(kitPc, 'buttons.pc');
    writeFileSync(themePc, 'target html\npublic token accent = #3a7d5c\n');
    writeFileSync(
      buttonsPc,
      'target html\nimport "./theme.pc" as theme\npublic component KitButton { render button root { style { background: theme.accent } text "Go" } }\n',
    );

    const appRoot = join(work, 'apps/desktop');
    const appUi = join(appRoot, 'src/ui');
    mkdirSync(appUi, { recursive: true });
    mkdirSync(join(appRoot, 'node_modules/@mothership'), { recursive: true });
    symlinkSync(kitRoot, join(appRoot, 'node_modules/@mothership/kit'));

    const chatPc = join(appUi, 'chat.pc');
    writeFileSync(
      chatPc,
      'target html\nimport "@mothership/kit/buttons" as buttons\npublic component Chat { render buttons.KitButton {} }\n',
    );

    // Fake compile runner so this unit test verifies resolution + staleness without depending on release binary mtime
    const compiled = [];
    const plugin = paperclipHmrPlugin({
      repoRoot: appRoot,
      compileRunner: async (_root, args) => {
        const target = args[args.length - 1];
        compiled.push(target);
        writeFileSync(`${target}.tsx`, 'export const KitButton = () => null;\n');
        writeFileSync(`${target}.css`, '/* ok */\n');
        return JSON.stringify({ compiled: [{ file: target, cssChanged: true, tsxChanged: true }] });
      },
    });

    const importer = join(appRoot, 'src/App.tsx');
    const resolved = await plugin.resolveId('@mothership/kit/buttons.pc', importer);
    assert.equal(resolved, `${realpathSync(buttonsPc)}.tsx`);
    assert.equal(compiled.length, 1);

    // Pre-populate chat.pc outputs and verify touching `@mothership/kit/theme.pc` marks `chat.pc` stale!
    writeFileSync(`${chatPc}.tsx`, 'export const Chat = () => null;\n');
    writeFileSync(`${chatPc}.css`, '/* ok */\n');
    assert.equal(isPcOutputStale(chatPc), false);

    const future = new Date(Date.now() + 5_000);
    utimesSync(themePc, future, future);
    assert.equal(isPcOutputStale(chatPc), true);
  } finally {
    rmSync(work, { recursive: true, force: true });
  }
});
