import { describe, it } from 'node:test';
import assert from 'node:assert/strict';
import { existsSync, readdirSync, readFileSync, statSync } from 'node:fs';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import {
  buildExternalStageUrl,
  buildIsolatedSurfaceUrl,
  createStreamSurfacePluginFromDescriptor,
  defineWebSurfacePlugin,
  generateBridgeToken,
} from '@dotwork/code-runtime';
import {
  isSafeRelativeEnginePath,
  resolveTrustedHttpBase,
} from '@dotwork/stage-protocol';

const TEST_DIR = dirname(fileURLToPath(import.meta.url));
const APP_ROOT = resolve(TEST_DIR, '..');

function walkFiles(dir: string): string[] {
  if (!existsSync(dir)) return [];
  const out: string[] = [];
  for (const name of readdirSync(dir)) {
    const full = join(dir, name);
    if (statSync(full).isDirectory()) {
      out.push(...walkFiles(full));
    } else {
      out.push(full);
    }
  }
  return out;
}

describe('designers/dotwork-web/app shell invariants', () => {
  it('package.json stays zero-React, ESM, and scoped to shared @dotwork workspace libraries', () => {
    const pkg = JSON.parse(readFileSync(join(APP_ROOT, 'package.json'), 'utf8')) as {
      name?: string;
      type?: string;
      scripts?: Record<string, string>;
      dependencies?: Record<string, string>;
      devDependencies?: Record<string, string>;
    };

    assert.equal(pkg.name, '@dotwork/web-designer');
    assert.equal(pkg.type, 'module');
    assert.equal(typeof pkg.scripts?.dev, 'string');
    assert.equal(typeof pkg.scripts?.build, 'string');

    const allDeps = { ...pkg.dependencies, ...pkg.devDependencies };
    for (const dep of Object.keys(allDeps)) {
      assert.equal(dep === 'react' || dep.startsWith('react-'), false, `unexpected React dep: ${dep}`);
      assert.equal(
        dep.includes('desktop'),
        false,
        `web designer must not depend on another designer package: ${dep}`,
      );
    }

    for (const required of [
      '@dotwork/code-runtime',
      '@dotwork/pc-dom',
      '@dotwork/studio',
      '@dotwork/ui',
      '@dotwork/stage-protocol',
      '@dotwork/particle-host',
      '@dotwork/render-host',
    ]) {
      assert.ok(pkg.dependencies?.[required], `missing required dependency ${required}`);
    }
  });

  it('index.html boots /src/main.ts into #root with no handwritten stylesheet links', () => {
    const html = readFileSync(join(APP_ROOT, 'index.html'), 'utf8');
    assert.match(html, /<div\s+id="root"\s*><\/div>/);
    assert.match(html, /<script\s+type="module"\s+src="\/src\/main\.ts"\s*><\/script>/);
    assert.doesNotMatch(html, /<link[^>]+rel=["']stylesheet["']/i);
  });

  it('src/ obeys Walls 5, 14, and 25d (zero React, zero CSS, zero cross-designer imports, Metal-only UI)', () => {
    const srcDir = join(APP_ROOT, 'src');
    const srcFiles = walkFiles(srcDir);
    assert.ok(srcFiles.length > 0, 'expected at least one source file under src/');

    for (const file of srcFiles) {
      assert.equal(file.endsWith('.css'), false, `handwritten CSS forbidden in web designer: ${file}`);
      const text = readFileSync(file, 'utf8');
      assert.doesNotMatch(text, /from\s+['"]react(?:-dom)?(?:\/[^'"]*)?['"]/);
      assert.doesNotMatch(text, /from\s+['"]@dotwork\/ui['"]/);
      assert.doesNotMatch(text, /designers\/dotwork-desktop/);
      assert.doesNotMatch(text, /\b(?:useState|useReducer)\s*\(/);
      assert.doesNotMatch(text, /\/conversations\//);
    }

    const mainTs = readFileSync(join(srcDir, 'main.ts'), 'utf8');
    assert.match(mainTs, /import\s+['"]@dotwork\/ui\/styles\.css['"]/);
    assert.match(mainTs, /from\s+['"]@dotwork\/studio\/metal['"]/);
    assert.match(mainTs, /\bmountDotworkStudio\b/);
    assert.match(mainTs, /\bcreateWebLaunchContext\b/);
  });

  it('vite.config.ts declares es2022 build target, dev port 5185, companion proxies, and workspace plugins', () => {
    const viteCfg = readFileSync(join(APP_ROOT, 'vite.config.ts'), 'utf8');
    assert.match(viteCfg, /export\s+default\s+defineConfig\s*\(/);
    assert.match(viteCfg, /name:\s*['"]dotwork-workspace['"]/);
    assert.match(viteCfg, /\bpaperclipHmrPlugin\b/);
    assert.match(viteCfg, /\bstripMachineSchemasPlugin\b/);
    assert.match(viteCfg, /\bmanualChunks:\s*studioManualChunks\b/);
    assert.match(viteCfg, /target:\s*['"]es2022['"]/);
    assert.match(viteCfg, /port:\s*5185\b/);
    assert.match(viteCfg, /['"]\/api\/dotwork['"]/);
    assert.match(viteCfg, /['"]\/ws['"]/);
    assert.match(viteCfg, /['"]\/mcp['"]/);
    assert.doesNotMatch(viteCfg, /@vitejs\/plugin-react/);
  });

  it('shell URL, engine-path, and surface plugin helpers behave deterministically', () => {
    assert.equal(
      resolveTrustedHttpBase('http://127.0.0.1:8651/', 'http://localhost:5185'),
      'http://127.0.0.1:8651',
    );
    assert.equal(
      resolveTrustedHttpBase('https://untrusted.example.com', 'http://localhost:5185'),
      null,
    );

    assert.equal(isSafeRelativeEnginePath('custom-engine/engine.ts'), true);
    assert.equal(isSafeRelativeEnginePath('../escape/engine.ts'), false);
    assert.equal(isSafeRelativeEnginePath('/etc/passwd'), false);

    const token = generateBridgeToken();
    assert.ok(token.length >= 16);

    const extUrl = buildExternalStageUrl({
      stageUrl: 'http://127.0.0.1:5173/stage',
      sessionId: 'sess-1',
      entryPath: 'src/app.pc',
      mode: 'design',
      parentOrigin: 'http://127.0.0.1:5185',
      bridgeToken: token,
    });
    assert.match(extUrl, /^http:\/\/127\.0\.0\.1:5173\/stage\?/);
    assert.match(extUrl, /session=sess-1/);

    const isoUrl = buildIsolatedSurfaceUrl({
      apiBase: 'http://127.0.0.1:8651',
      sessionId: 'sess-1',
      entryPath: 'src/app.pc',
      surfaceId: 'sess-1-html',
      mode: 'design',
      parentOrigin: 'http://127.0.0.1:5185',
      bridgeToken: token,
    });
    assert.match(isoUrl, /dw-surface-sess-1-html\.localhost:8651/);

    const webPlugin = defineWebSurfacePlugin({
      targetId: 'html',
      label: 'Host Web Stage',
      resolveSurface: () => ({
        sessionId: 'sess-1',
        bridgeToken: token,
        surfaceUrl: extUrl,
      }),
    });
    assert.equal(webPlugin.targetId, 'html');
    assert.equal(webPlugin.capabilities.surfaceKind, 'dom');

    const streamPlugin = createStreamSurfacePluginFromDescriptor(
      {
        targetId: 'swiftui',
        label: 'SwiftUI Native',
        supportsStream: true,
        supportsSnapshot: true,
      },
      'http://127.0.0.1:8651/api/dotwork/sessions/sess-1',
      'src/App.pc',
    );
    assert.equal(streamPlugin.targetId, 'swiftui');
    assert.equal(streamPlugin.capabilities.label, 'SwiftUI Native');
    assert.equal(streamPlugin.capabilities.surfaceKind, 'dom');
  });
});
