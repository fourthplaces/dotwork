import assert from 'node:assert/strict';
import { EventEmitter } from 'node:events';
import fs from 'node:fs';
import http from 'node:http';
import os from 'node:os';
import path from 'node:path';
import test from 'node:test';
import {
  dotwork,
  dotworkBuild,
  dotworkServe,
  validateLocalProxyRequest,
  VIRTUAL_DEV_BRIDGE_ID,
} from '../src/index.ts';

function makeFixtureProject(): string {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'dw_vite_e2e_'));
  const pcDir = path.join(dir, 'pc');
  fs.mkdirSync(pcDir, { recursive: true });
  fs.writeFileSync(
    path.join(dir, 'project.json'),
    JSON.stringify({
      format: 'dotwork.project',
      version: 1,
      id: 'vite-demo',
      title: 'Vite Demo',
      engine: 'html',
      designs: [],
    }),
  );
  fs.writeFileSync(
    path.join(pcDir, 'button.pc'),
    `target html

public component Button {
  render button root {
    style {
      background: #2563eb
      color: #ffffff
    }
    span label {
      text "Deploy"
    }
  }
}
`,
  );
  fs.writeFileSync(path.join(pcDir, 'button.pc.tsx'), '// generated placeholder\n');
  fs.writeFileSync(path.join(pcDir, 'button.pc.css'), '/* generated placeholder */\n');
  return dir;
}

test('@dotwork/vite is strictly apply: serve, injects bar, serves virtual Draft Take HMR, compares, and saves cleanly', async () => {
  const projectDir = makeFixtureProject();
  const prevHistDir = process.env.DOTWORK_HISTORY_DIR;
  process.env.DOTWORK_HISTORY_DIR = path.join(projectDir, '_history');

  const plugins = dotwork({ project: projectDir, importGitHistory: false });
  assert.equal(plugins.length, 2, 'dotwork() returns [servePlugin, buildPlugin]');
  const [plugin, buildPlugin] = plugins;
  assert.ok(plugin && buildPlugin);
  assert.equal(plugin.apply, 'serve', 'serve plugin MUST be dev-only (0 bytes in vite build)');
  assert.equal(buildPlugin.apply, 'build', 'build plugin MUST be build-only (zero daemon)');
  plugin.configResolved?.({ root: projectDir });

  const htmlTags = plugin.transformIndexHtml?.() ?? [];
  assert.equal(htmlTags.length, 2, 'injects dev bridge + Live Design Bar');
  assert.equal(htmlTags[0]?.attrs?.['data-dotwork-dev-bridge'], '1');
  assert.equal(htmlTags[0]?.attrs?.src, VIRTUAL_DEV_BRIDGE_ID);
  assert.equal(plugin.resolveId?.(VIRTUAL_DEV_BRIDGE_ID), VIRTUAL_DEV_BRIDGE_ID);
  const devBridgeMod = await plugin.load?.(VIRTUAL_DEV_BRIDGE_ID);
  assert.ok(typeof devBridgeMod === 'string' && devBridgeMod.includes("import.meta.hot.on('dotwork:hmr-settled'"));
  assert.ok(devBridgeMod.includes("import.meta.hot.on('vite:error'"));
  assert.equal(htmlTags[1]?.attrs?.src, '/__dotwork/bar.js');

  const stamped = plugin.transform?.(
    'export function Page() { return <div className="x"><button>Go</button></div>; }',
    path.join(projectDir, 'src/Page.tsx'),
  );
  assert.ok(stamped?.code.includes('data-dw-src="src/Page.tsx:1"'));

  // Spin up a minimal HTTP server mounting Vite's middleware hook to test the real dotwork-serve bridge!
  const routes: Array<{
    prefix: string;
    fn: (req: http.IncomingMessage, res: http.ServerResponse, next: () => void) => void;
  }> = [];
  const wsSent: Array<Record<string, unknown>> = [];
  const httpServer = http.createServer((req, res) => {
    const url = req.url ?? '/';
    for (const r of routes) {
      if (url.startsWith(r.prefix)) {
        req.url = url.slice(r.prefix.length) || '/';
        r.fn(req, res, () => {
          res.statusCode = 404;
          res.end('not found');
        });
        return;
      }
    }
    res.statusCode = 404;
    res.end('not found');
  });

  await new Promise<void>((resolve) => httpServer.listen(0, '127.0.0.1', resolve));
  const addr = httpServer.address();
  assert.ok(addr && typeof addr === 'object');
  const baseUrl = `http://127.0.0.1:${addr.port}`;

  const closeEmitter = new EventEmitter();
  try {
    await plugin.configureServer?.({
      config: { root: projectDir },
      middlewares: {
        use(prefix, fn) {
          routes.push({ prefix, fn });
        },
      },
      moduleGraph: {
        getModulesByFile: () => undefined,
        getModuleById: () => undefined,
        invalidateModule: () => {},
      },
      ws: {
        send(payload) {
          wsSent.push(payload);
        },
      },
      httpServer: {
        once(ev, fn) {
          closeEmitter.once(ev, fn);
        },
      },
    });

    // 1. `/__dotwork/bar.js` serves the real self-contained Shadow-DOM bundle!
    const barResp = await fetch(`${baseUrl}/__dotwork/bar.js`);
    assert.equal(barResp.status, 200);
    const barJs = await barResp.text();
    assert.ok(barJs.includes('dotwork-design-bar'), 'live-bar.js must register <dotwork-design-bar>');

    // 2. `/__dotwork/config` returns active session & clean manifest.
    const cfgResp = await fetch(`${baseUrl}/__dotwork/config`);
    assert.equal(cfgResp.status, 200);
    const cfg = (await cfgResp.json()) as { sessionId: string; manifest: { hasDraft: boolean } };
    assert.ok(cfg.sessionId);
    assert.equal(cfg.manifest.hasDraft, false);

    // 3. `load()` compiles Mothership-style `button.pc.tsx` with single compact `data-pc-id`!
    const pcTsxPath = path.join(projectDir, 'pc/button.pc.tsx');
    const initialTsx = await plugin.load?.(pcTsxPath);
    assert.ok(typeof initialTsx === 'string' && initialTsx.includes('Deploy'));
    assert.ok(initialTsx.includes('data-pc-id="button.pc#'));

    // 4. Stage a Draft Take edit via proxy — disk stays untouched, `load()` serves live draft!
    const origPc = fs.readFileSync(path.join(projectDir, 'pc/button.pc'), 'utf8');
    const draftPc = origPc.replace('Deploy', 'Ship Now').replace('#2563eb', '#10b981');
    const stageResp = await fetch(
      `${baseUrl}/__dotwork/api/sessions/${encodeURIComponent(cfg.sessionId)}/draft/stage`,
      {
        method: 'POST',
        headers: { 'content-type': 'application/json' },
        body: JSON.stringify({
          writes: [{ path: 'pc/button.pc', content: draftPc }],
          label: 'Emerald CTA',
        }),
      },
    );
    assert.equal(stageResp.status, 200);
    // Refresh config so overlay manifest updates immediately.
    await fetch(`${baseUrl}/__dotwork/config`);

    assert.equal(
      fs.readFileSync(path.join(projectDir, 'pc/button.pc'), 'utf8'),
      origPc,
      'disk .pc MUST stay untouched before Save',
    );
    const draftTsx = await plugin.load?.(pcTsxPath);
    assert.ok(typeof draftTsx === 'string' && draftTsx.includes('Ship Now'));

    // 5. Cross-origin POST to `/__dotwork/compare` MUST be rejected (CSRF guard).
    const crossOriginCompare = await fetch(`${baseUrl}/__dotwork/compare`, {
      method: 'POST',
      headers: {
        'content-type': 'application/json',
        origin: 'https://evil.example',
      },
      body: JSON.stringify({ mode: 'disk' }),
    });
    assert.equal(crossOriginCompare.status, 403);

    // Toggle Compare to `disk` — `load()` immediately flips back to original!
    await fetch(`${baseUrl}/__dotwork/compare`, {
      method: 'POST',
      headers: { 'content-type': 'application/json' },
      body: JSON.stringify({ mode: 'disk' }),
    });
    const compareDiskTsx = await plugin.load?.(pcTsxPath);
    assert.ok(typeof compareDiskTsx === 'string' && compareDiskTsx.includes('Deploy'));

    // 6. Explicit Save flushes `.pc` + clean production `.pc.tsx` (0 dev tags!) to disk!
    const saveResp = await fetch(
      `${baseUrl}/__dotwork/api/sessions/${encodeURIComponent(cfg.sessionId)}/draft/save`,
      {
        method: 'POST',
        headers: { 'content-type': 'application/json' },
        body: JSON.stringify({ regenerateCompiled: true }),
      },
    );
    assert.equal(saveResp.status, 200);
    assert.ok(fs.readFileSync(path.join(projectDir, 'pc/button.pc'), 'utf8').includes('Ship Now'));
    const savedTsxOnDisk = fs.readFileSync(pcTsxPath, 'utf8');
    assert.ok(savedTsxOnDisk.includes('Ship Now'));
    assert.ok(!savedTsxOnDisk.includes('data-pc-id'), 'saved on-disk .pc.tsx must have 0 dev tags');
  } finally {
    closeEmitter.emit('close');
    await new Promise<void>((resolve) => httpServer.close(() => resolve()));
    if (prevHistDir === undefined) delete process.env.DOTWORK_HISTORY_DIR;
    else process.env.DOTWORK_HISTORY_DIR = prevHistDir;
    fs.rmSync(projectDir, { recursive: true, force: true });
  }
});

test('validateLocalProxyRequest blocks cross-origin, cross-port loopback, DNS rebinding, and non-JSON POSTs', () => {
  const req = (method: string, headers: Record<string, string>) =>
    ({ method, headers }) as unknown as http.IncomingMessage;

  assert.equal(
    validateLocalProxyRequest(req('POST', { host: '127.0.0.1:5173', origin: 'http://127.0.0.1:5173', 'sec-fetch-site': 'same-origin', 'content-type': 'application/json', 'content-length': '2' })).ok,
    true,
  );
  assert.equal(
    validateLocalProxyRequest(req('GET', { host: 'localhost:5173' })).ok,
    true,
  );

  // Cross-origin attacker rejected
  const evil = validateLocalProxyRequest(req('POST', { host: '127.0.0.1:5173', origin: 'https://evil.example', 'content-type': 'application/json', 'content-length': '2' }));
  assert.equal(evil.ok, false);

  // Cross-port loopback origin rejected
  const crossPort = validateLocalProxyRequest(req('POST', { host: '127.0.0.1:5173', origin: 'http://127.0.0.1:9999', 'content-type': 'application/json', 'content-length': '2' }));
  assert.equal(crossPort.ok, false);

  // Cross-port Sec-Fetch-Site: same-site rejected
  const sameSite = validateLocalProxyRequest(req('GET', { host: '127.0.0.1:5173', 'sec-fetch-site': 'same-site' }));
  assert.equal(sameSite.ok, false);

  // DNS rebinding Host rejected
  const rebind = validateLocalProxyRequest(req('GET', { host: 'attacker.local:5173' }));
  assert.equal(rebind.ok, false);

  // Simple CORS text/plain POST rejected
  const textPost = validateLocalProxyRequest(req('POST', { host: '127.0.0.1:5173', 'content-type': 'text/plain', 'content-length': '10' }));
  assert.equal(textPost.ok, false);
});

test('dotworkBuild compiles direct .pc imports statelessly (zero daemon, zero data-pc-id, content-hash cache invalidates on token edit)', async () => {
  const dir = fs.realpathSync(fs.mkdtempSync(path.join(os.tmpdir(), 'dw_vite_build_')));
  try {
    const pcDir = path.join(dir, 'pc');
    fs.mkdirSync(pcDir, { recursive: true });
    const tokensPath = path.join(pcDir, 'tokens.pc');
    const buttonPath = path.join(pcDir, 'button.pc');
    fs.writeFileSync(tokensPath, 'target any\npublic token accent = #2563eb\n');
    fs.writeFileSync(
      buttonPath,
      `target html
import "./tokens.pc" as t

public component ActionButton {
  render button root {
    style {
      background: t.accent
      color: #ffffff
    }
    span label {
      text "Launch"
    }
  }
}
`,
    );

    const buildPlugin = dotworkBuild({});
    assert.equal(buildPlugin.apply, 'build');
    assert.equal(buildPlugin.configureServer, undefined, 'build plugin must NEVER spawn dotwork-serve');
    assert.equal(buildPlugin.transformIndexHtml, undefined, 'build plugin must NEVER inject Live Design Bar');
    buildPlugin.configResolved?.({ root: dir });

    const resolvedPc = buildPlugin.resolveId?.('./pc/button.pc', path.join(dir, 'App.tsx'));
    assert.equal(resolvedPc, buttonPath);
    const resolvedTransitiveCss = buildPlugin.resolveId?.('./tokens.pc.css', buttonPath);
    assert.equal(
      resolvedTransitiveCss,
      `${tokensPath}?dotwork-pc.css`,
      'transitive .pc.css import resolves virtually when no .pc.css exists on disk',
    );

    const js = await buildPlugin.load?.(buttonPath);
    assert.ok(typeof js === 'string' && js.includes('export const ActionButton'), `emits pure ESM JS: ${js?.slice(0, 200)}`);
    assert.ok(js.includes(`${buttonPath}?dotwork-pc.css`), 'imports virtual CSS module ending in .css for Vite CSS extraction');
    assert.ok(!js.includes('interface ActionButtonProps'), 'production ESM JS must have zero raw TypeScript syntax');
    assert.ok(!js.includes('data-pc-id'), 'production build JS must have ZERO data-pc-id dev tags');

    const css = await buildPlugin.load?.(`${buttonPath}?dotwork-pc.css`);
    assert.ok(typeof css === 'string' && css.includes('#2563eb'), `emits production CSS: ${css}`);

    // Mutate imported `tokens.pc` and verify content-hash closure invalidates cache cleanly!
    fs.writeFileSync(tokensPath, 'target any\npublic token accent = #10b981\n');
    const cssUpdated = await buildPlugin.load?.(`${buttonPath}?dotwork-pc.css`);
    assert.ok(typeof cssUpdated === 'string' && cssUpdated.includes('#10b981'), 'cache invalidates on imported tokens.pc change');

    // Run a REAL Vite 7 / Rollup production `vite.build(...)` on a real React+TS+.pc app!
    const pnpmStore = path.resolve(path.dirname(new URL(import.meta.url).pathname), '../../../node_modules/.pnpm');
    const viteEntry = fs.existsSync(pnpmStore)
      ? fs.readdirSync(pnpmStore).find((e) => e.startsWith('vite@'))
      : undefined;
    assert.ok(viteEntry, 'P2-6: vite@* must be present in pnpm store so real Vite build test never silently skips');
    {
      const viteMod = (await import(path.join(pnpmStore, viteEntry, 'node_modules/vite/dist/node/index.js'))) as {
        build: (cfg: Record<string, unknown>) => Promise<unknown>;
      };
      fs.writeFileSync(
        path.join(dir, 'index.html'),
        '<!doctype html><html><body><div id="root"></div><script type="module" src="/main.ts"></script></body></html>\n',
      );
      fs.writeFileSync(
        path.join(dir, 'main.ts'),
        'import { ActionButton } from "./pc/button.pc";\nconsole.log(ActionButton);\n',
      );
      const outDir = path.join(dir, 'dist');
      await viteMod.build({
        root: dir,
        logLevel: 'silent',
        plugins: [dotwork()],
        build: {
          outDir,
          minify: false,
          rollupOptions: {
            external: ['react', 'react-dom'],
          },
        },
      });
      const assetsDir = path.join(outDir, 'assets');
      const assetFiles = fs.readdirSync(assetsDir);
      const jsFile = assetFiles.find((f) => f.endsWith('.js'));
      const cssFile = assetFiles.find((f) => f.endsWith('.css'));
      assert.ok(jsFile, `REAL vite build must emit JS asset: ${assetFiles.join(', ')}`);
      assert.ok(cssFile, `REAL vite build must extract CSS asset from ?dotwork-pc.css: ${assetFiles.join(', ')}`);
      const builtJs = fs.readFileSync(path.join(assetsDir, jsFile), 'utf8');
      const builtCss = fs.readFileSync(path.join(assetsDir, cssFile), 'utf8');
      assert.ok(builtJs.includes('Launch'), 'REAL vite build bundle contains ActionButton render output');
      assert.ok(!builtJs.includes('data-pc-id'), 'REAL vite build bundle has ZERO data-pc-id dev tags');
      assert.ok(!builtJs.includes('dotwork-design-bar'), 'REAL vite build bundle has ZERO Live Design Bar bytes');
      assert.ok(builtCss.includes('#10b981'), `REAL vite build CSS contains live token color:\n${builtCss}`);
    }
  } finally {
    fs.rmSync(dir, { recursive: true, force: true });
  }
});

test('dotworkServe real Vite 7 HMR: canonical paths, virtual dev-bridge with import.meta.hot, style-only CSS HMR, boundary propagation & full-reload fallback', async () => {
  const pnpmStore = path.resolve(path.dirname(new URL(import.meta.url).pathname), '../../../node_modules/.pnpm');
  const viteEntry = fs.existsSync(pnpmStore)
    ? fs.readdirSync(pnpmStore).find((e) => e.startsWith('vite@'))
    : undefined;
  assert.ok(viteEntry, 'P2-6: vite@* must be present in pnpm store so real Vite HMR test never silently skips');

  const viteMod = (await import(path.join(pnpmStore, viteEntry, 'node_modules/vite/dist/node/index.js'))) as {
    createServer: (cfg: Record<string, unknown>) => Promise<{
      listen(): Promise<void>;
      close(): Promise<void>;
      httpServer: { address(): { port: number } };
      ws: { send: (payload: Record<string, unknown>) => void };
    }>;
  };

  // Intentionally use un-canonicalized tmpdir path (on macOS `/var/folders` -> `/private/var/folders`).
  const work = fs.mkdtempSync(path.join(os.tmpdir(), 'dw_vite_hmr_e2e_'));
  const prevHistDir = process.env.DOTWORK_HISTORY_DIR;
  process.env.DOTWORK_HISTORY_DIR = path.join(work, '_history');

  const nmDir = path.join(work, 'node_modules');
  fs.mkdirSync(nmDir, { recursive: true });
  const reactEntry = fs.readdirSync(pnpmStore).find((e) => e.startsWith('react@'));
  assert.ok(reactEntry, 'P2-6: react@* must be present in pnpm store so real Vite HMR test never silently skips');
  fs.symlinkSync(path.join(pnpmStore, reactEntry, 'node_modules/react'), path.join(nmDir, 'react'));

  const pcDir = path.join(work, 'pc');
  fs.mkdirSync(pcDir, { recursive: true });
  fs.writeFileSync(
    path.join(work, 'project.json'),
    JSON.stringify({ format: 'dotwork.project', version: 1, id: 'hmr-e2e', title: 'HMR E2E', engine: 'html', designs: [] }),
  );
  fs.writeFileSync(path.join(pcDir, 'tokens.pc'), 'target any\npublic token accent = #2563eb\n');
  fs.writeFileSync(
    path.join(pcDir, 'button.pc'),
    `target html
import "./tokens.pc" as t

public component ActionButton {
  render button root {
    style {
      background: t.accent
      color: #ffffff
    }
    span label {
      text "Deploy"
    }
  }
}
`,
  );
  fs.writeFileSync(
    path.join(work, 'index.html'),
    '<!doctype html><html><head></head><body><script type="module" src="/main.ts"></script></body></html>\n',
  );
  fs.writeFileSync(
    path.join(work, 'main.ts'),
    'import { ActionButton } from "./pc/button.pc";\nconsole.log(ActionButton);\n',
  );

  const server = await viteMod.createServer({
    configFile: false,
    root: work,
    logLevel: 'silent',
    server: { port: 0, host: '127.0.0.1' },
    plugins: [dotwork({ project: work, importGitHistory: false })],
  });

  const wsEvents: Array<Record<string, unknown>> = [];
  const origSend = server.ws.send.bind(server.ws);
  server.ws.send = (payload) => {
    wsEvents.push(payload);
    origSend(payload);
  };

  try {
    await server.listen();
    const baseUrl = `http://127.0.0.1:${server.httpServer.address().port}`;

    // 1. Fetch `/` so Vite initializes HTML transform & injects virtual `/@dotwork/dev-bridge.js` + `/__dotwork/bar.js`.
    const html = await (await fetch(`${baseUrl}/`)).text();
    assert.ok(html.includes(VIRTUAL_DEV_BRIDGE_ID), 'index.html injects virtual dev-bridge module');
    assert.ok(html.includes('/__dotwork/bar.js'), 'index.html injects Live Design Bar');

    // Virtual `/@dotwork/dev-bridge.js` gets Vite's real `createHotContext` (`import.meta.hot`).
    const bridgeCode = await (await fetch(`${baseUrl}${VIRTUAL_DEV_BRIDGE_ID}`)).text();
    assert.ok(bridgeCode.includes('createHotContext'), 'dev-bridge must receive real import.meta.hot from Vite');
    assert.ok(bridgeCode.includes('dotwork:hmr-settled'));

    // 2. Load main.ts -> button.pc -> button.pc?dotwork-pc.css through Vite!
    const mainRes = await fetch(`${baseUrl}/main.ts`);
    const mainJs = await mainRes.text();
    assert.equal(mainRes.status, 200, `main.ts status ${mainRes.status}: ${mainJs.slice(0, 300)}`);
    const btnUrl = mainJs.match(/from\s+["'](\/[^"']*button\.pc[^"']*)["']/)?.[1];
    assert.ok(btnUrl, `main.ts imports button.pc: ${mainJs}`);
    const btnRes = await fetch(`${baseUrl}${btnUrl}`);
    assert.equal(btnRes.status, 200);
    const btnJs = await btnRes.text();
    assert.ok(btnJs.includes('export const ActionButton'), 'direct .pc compiled cleanly despite symlinked tmpdir');
    const cssUrl = btnJs.match(/import\s+["']([^"']*dotwork-pc\.css[^"']*)["']/)?.[1];
    assert.ok(cssUrl, `button.pc imports virtual CSS: ${btnJs}`);
    const cssRes = await fetch(`${baseUrl}${cssUrl}`);
    assert.equal(cssRes.status, 200);
    assert.ok((await cssRes.text()).includes('#2563eb'));

    const cfg = (await (await fetch(`${baseUrl}/__dotwork/config`)).json()) as { sessionId: string };
    const origPc = fs.readFileSync(path.join(pcDir, 'button.pc'), 'utf8');
    // Allow macOS FSEvents from initial fixture writes (`index.html`, `main.ts`) to flush before recording HMR frames.
    await new Promise((r) => setTimeout(r, 200));

    // 3. Style-only Draft Take edit emits CSS-only `js-update` with ZERO `full-reload`!
    wsEvents.length = 0;
    await fetch(`${baseUrl}/__dotwork/api/sessions/${encodeURIComponent(cfg.sessionId)}/draft/stage`, {
      method: 'POST',
      headers: { 'content-type': 'application/json' },
      body: JSON.stringify({
        writes: [{ path: 'pc/button.pc', content: origPc.replace('#ffffff', '#f8fafc') }],
        label: 'Style tweak',
      }),
    });
    await new Promise((r) => setTimeout(r, 300));
    const dotworkReloads = wsEvents.filter(
      (e) =>
        e.type === 'full-reload' &&
        e.path === '*' &&
        !String(e.triggeredBy ?? '').endsWith('main.ts'),
    );
    assert.equal(
      dotworkReloads.length,
      0,
      `style-only edit must NOT full-reload: ${JSON.stringify(wsEvents)}`,
    );
    const styleUpdate = wsEvents.find((e) => e.type === 'update') as
      | { updates?: Array<{ path: string }> }
      | undefined;
    assert.ok(
      styleUpdate?.updates?.some((u) => u.path.includes('dotwork-pc.css')),
      `style-only edit updates CSS module: ${JSON.stringify(wsEvents)}`,
    );
    assert.ok(wsEvents.some((e) => e.type === 'custom' && e.event === 'dotwork:hmr-settled'));

    // 4. Structural Draft Take edit without an HMR boundary falls back cleanly to `full-reload`
    // (never sending a dead non-self-accepting `js-update`!).
    wsEvents.length = 0;
    await fetch(`${baseUrl}/__dotwork/api/sessions/${encodeURIComponent(cfg.sessionId)}/draft/stage`, {
      method: 'POST',
      headers: { 'content-type': 'application/json' },
      body: JSON.stringify({
        writes: [{ path: 'pc/button.pc', content: origPc.replace('Deploy', 'Ship Now') }],
        label: 'Text change',
      }),
    });
    await new Promise((r) => setTimeout(r, 300));
    assert.equal(
      wsEvents.some((e) => e.type === 'full-reload'),
      true,
      `structural edit with no HMR boundary must trigger full-reload: ${JSON.stringify(wsEvents)}`,
    );
  } finally {
    await server.close();
    if (prevHistDir === undefined) delete process.env.DOTWORK_HISTORY_DIR;
    else process.env.DOTWORK_HISTORY_DIR = prevHistDir;
    fs.rmSync(work, { recursive: true, force: true });
  }
});

test('M23 (P1.8 + P2.5): overlapping Vite HMR updates abort stale slower compile and emit only newest generation', async () => {
  const work = makeFixtureProject();
  const pcAbs = path.join(work, 'pc', 'button.pc');
  const origFetch = globalThis.fetch;
  let releaseSlowCompile!: () => void;
  const slowCompileGate = new Promise<void>((r) => {
    releaseSlowCompile = r;
  });
  let compileCount = 0;

  // Mock SSE stream we can push overlapping `live_draft_updated` events into!
  const sseChunks: Array<(chunk: string) => void> = [];
  const sseServer = http.createServer((req, res) => {
    const url = req.url ?? '';
    if (url.includes('/health')) {
      res.writeHead(200, { 'content-type': 'application/json' });
      res.end(JSON.stringify({ ok: true }));
      return;
    }
    if (url === '/api/dotwork/sessions' && req.method === 'POST') {
      res.writeHead(200, { 'content-type': 'application/json' });
      res.end(JSON.stringify({ sessionId: 's-vite-m23' }));
      return;
    }
    if (url.includes('/api/dotwork/health')) {
      res.writeHead(200, { 'content-type': 'application/json' });
      res.end(JSON.stringify({ ok: true }));
      return;
    }
    if (url.endsWith('/api/dotwork/sessions') && req.method === 'POST') {
      res.writeHead(200, { 'content-type': 'application/json' });
      res.end(JSON.stringify({ sessionId: 's-m24' }));
      return;
    }
    if (url.includes('/events')) {
      res.writeHead(200, {
        'content-type': 'text/event-stream',
        'cache-control': 'no-cache',
        connection: 'keep-alive',
      });
      res.write(': ok\n\n');
      sseChunks.push((chunk) => res.write(chunk));
      return;
    }
    if (url.includes('/draft/manifest')) {
      res.writeHead(200, { 'content-type': 'application/json' });
      res.end(
        JSON.stringify({
          sessionId: 's-vite-m23',
          refName: 'take/live-bar/default',
          hasDraft: true,
          unsavedBeats: 1,
          mainBeatId: 'b-0',
          mainTreeSha256: 'main-0',
          draftBeatId: 'b-1',
          draftTreeSha256: compileCount >= 2 ? 'tree-B' : 'tree-A',
          changedPaths: [{ path: 'pc/button.pc', changeKind: 'modified', sha256: 'x' }],
          pcFiles: ['button.pc'],
          designerReady: true,
          designerProvider: 'mock',
          designerModel: 'mock',
        }),
      );
      return;
    }
    if (url.includes('/draft/compile-pc')) {
      compileCount += 1;
      const callIdx = compileCount;
      const sendReply = () => {
        res.writeHead(200, { 'content-type': 'application/json' });
        res.end(
          JSON.stringify({
            ok: true,
            pcPath: 'button.pc',
            refName: 'take/live-bar/default',
            treeSha256: callIdx <= 2 ? 'tree-A' : 'tree-B',
            js: 'export function Button() { return null; }',
            tsx: 'export function Button() { return null; }',
            css: `.btn { color: ${callIdx <= 2 ? 'red' : 'blue'}; }`,
          }),
        );
      };
      // Call #1 is initial load (`load()`); Call #2 is slow Update A; Call #3 is fast Update B!
      if (callIdx === 2) {
        void slowCompileGate.then(sendReply);
      } else {
        sendReply();
      }
      return;
    }
    res.writeHead(404);
    res.end();
  });

  await new Promise<void>((r) => sseServer.listen(0, '127.0.0.1', r));
  const port = (sseServer.address() as { port: number }).port;
  try {
    const plugin = dotworkServe({
      project: work,
      endpoint: `http://127.0.0.1:${port}`,
      injectBar: false,
      stage: false,
    });
    const wsSent: Array<Record<string, unknown>> = [];
    const jsMod = {
      id: pcAbs,
      file: pcAbs,
      url: '/pc/button.pc',
      type: 'js' as const,
      isSelfAccepting: true,
      importers: new Set<never>(),
    };
    const cssMod = {
      id: `${pcAbs}?dotwork-pc.css`,
      file: `${pcAbs}?dotwork-pc.css`,
      url: '/pc/button.pc?dotwork-pc.css',
      type: 'css' as const,
      isSelfAccepting: true,
      importers: new Set<never>(),
    };
    const httpCloseEmitter = new EventEmitter();
    const mockServer = {
      config: { root: work },
      httpServer: httpCloseEmitter,
      middlewares: { use: () => {} },
      moduleGraph: {
        idToModuleMap: new Map<string, typeof jsMod | typeof cssMod>([
          [jsMod.id, jsMod],
          [cssMod.id, cssMod],
        ]),
        getModuleById: (id: string) => (id === cssMod.id ? cssMod : id === jsMod.id ? jsMod : undefined),
        getModulesByFile: (f: string) => (f === pcAbs ? new Set([jsMod, cssMod]) : undefined),
        invalidateModule: () => {},
      },
      ws: {
        send: (payload: Record<string, unknown>) => {
          wsSent.push(payload);
        },
      },
    };

    await plugin.configureServer?.(mockServer as never);
    // Load `button.pc` once so `lastServedJs` is populated (triggering async `overlay.compilePc` inside `pushSurgicalHmr`).
    await plugin.load?.(pcAbs);
    await new Promise((r) => setTimeout(r, 50));
    assert.ok(sseChunks.length >= 1, 'SSE stream must connect');

    // Push Update A (slow compile) immediately followed by Update B (fast compile)!
    const pushEvent = (treeSha256: string) => {
      const payload = JSON.stringify({
        eventType: 'live_draft_updated',
        payload: {
          refName: 'take/live-bar/default',
          treeSha256,
          changedPaths: ['pc/button.pc'],
        },
      });
      sseChunks[0](`data: ${payload}\n\n`);
    };
    pushEvent('tree-A');
    await new Promise((r) => setTimeout(r, 40));
    pushEvent('tree-B');
    await new Promise((r) => setTimeout(r, 80));
    // Now release Update A's delayed compile!
    releaseSlowCompile();
    await new Promise((r) => setTimeout(r, 80));

    const settled = wsSent.filter((e) => e.type === 'custom' && e.event === 'dotwork:hmr-settled');
    assert.equal(
      settled.length,
      1,
      `P1.8: stale Update A must be aborted and emit ZERO settled events: ${JSON.stringify(settled)}`,
    );
    assert.equal((settled[0].data as { treeSha256?: string }).treeSha256, 'tree-B');
    assert.equal(typeof (settled[0].data as { generation?: number }).generation, 'number');

    httpCloseEmitter.emit('close');
  } finally {
    sseServer.closeAllConnections?.();
    await new Promise<void>((r) => sseServer.close(() => r()));
    fs.rmSync(work, { recursive: true, force: true });
  }
});

test('M24 P1.12 + P1.7: overlapping disjoint HMR updates coalesce both files and failed disk sync surfaces dotwork:sync-error', async () => {
  const work = fs.mkdtempSync(path.join(os.tmpdir(), 'dotwork-vite-m24-'));
  const pcDir = path.join(work, 'pc');
  fs.mkdirSync(pcDir, { recursive: true });
  fs.writeFileSync(
    path.join(work, 'project.json'),
    JSON.stringify({ format: 'dotwork.project', version: 1, id: 'm24', title: 'M24', engine: 'html', designs: [] }),
  );
  const headerAbs = path.join(pcDir, 'header.pc');
  const footerAbs = path.join(pcDir, 'footer.pc');
  fs.writeFileSync(headerAbs, 'target html\npublic component Header { render div { text "h0" } }\n');
  fs.writeFileSync(footerAbs, 'target html\npublic component Footer { render div { text "f0" } }\n');

  const sseChunks: Array<(chunk: string) => void> = [];
  let currentTree = 'tree-0';
  let releaseSlowHeader!: () => void;
  const slowHeaderGate = new Promise<void>((r) => {
    releaseSlowHeader = r;
  });
  let headerCompileCount = 0;

  const sseServer = http.createServer((req, res) => {
    const url = req.url ?? '';
    if (url.includes('/api/dotwork/health')) {
      res.writeHead(200, { 'content-type': 'application/json' });
      res.end(JSON.stringify({ ok: true }));
      return;
    }
    if (url.endsWith('/api/dotwork/sessions') && req.method === 'POST') {
      res.writeHead(200, { 'content-type': 'application/json' });
      res.end(JSON.stringify({ sessionId: 's-m24' }));
      return;
    }
    if (url.includes('/events')) {
      res.writeHead(200, { 'content-type': 'text/event-stream', 'cache-control': 'no-cache' });
      res.write(': connected\n\n');
      sseChunks.push((chunk) => res.write(chunk));
      return;
    }
    if (url.includes('/draft/manifest')) {
      res.writeHead(200, { 'content-type': 'application/json' });
      res.end(
        JSON.stringify({
          sessionId: 's-m24',
          refName: 'take/live-bar/default',
          hasDraft: true,
          unsavedBeats: 1,
          mainBeatId: 'b-0',
          mainTreeSha256: 'main-0',
          draftBeatId: 'b-1',
          draftTreeSha256: currentTree,
          changedPaths: [],
          pcFiles: ['header.pc', 'footer.pc'],
          designerReady: true,
          designerProvider: 'mock',
          designerModel: 'mock',
        }),
      );
      return;
    }
    if (url.includes('/draft/compile-pc')) {
      const chunks: Buffer[] = [];
      req.on('data', (c) => chunks.push(Buffer.from(c)));
      req.on('end', () => {
        const body = JSON.parse(Buffer.concat(chunks).toString('utf8') || '{}') as { pcPath?: string };
        const sendReply = () => {
          res.writeHead(200, { 'content-type': 'application/json' });
          res.end(
            JSON.stringify({
              ok: true,
              pcPath: body.pcPath,
              refName: 'take/live-bar/default',
              treeSha256: currentTree,
              js: `export const mod = "${body.pcPath}@${currentTree}";`,
              tsx: `export const mod = "${body.pcPath}@${currentTree}";`,
              css: `.x { content: "${currentTree}"; }`,
            }),
          );
        };
        if (body.pcPath === 'header.pc') {
          headerCompileCount += 1;
          if (headerCompileCount === 2) {
            void slowHeaderGate.then(sendReply);
            return;
          }
        }
        sendReply();
      });
      return;
    }
    if (url.includes('/draft/sync-disk')) {
      res.writeHead(409, { 'content-type': 'application/json' });
      res.end(JSON.stringify({ error: 'Disk sync rejected by FieldLock' }));
      return;
    }
    res.writeHead(200, { 'content-type': 'application/json' });
    res.end(JSON.stringify({ ok: true }));
  });
  await new Promise<void>((resolve) => sseServer.listen(0, '127.0.0.1', resolve));
  const ssePort = (sseServer.address() as { port: number }).port;

  try {
    const plugin = dotworkServe({
      endpoint: `http://127.0.0.1:${ssePort}`,
      project: work,
      injectBar: false,
      stage: false,
    });

    const headerJs = { id: headerAbs, file: headerAbs, url: '/src/design/header.pc', type: 'js' as const, isSelfAccepting: true, importers: new Set<never>() };
    const headerCss = { id: `${headerAbs}?dotwork-pc.css`, file: headerAbs, url: '/src/design/header.pc?dotwork-pc.css', type: 'css' as const, isSelfAccepting: true, importers: new Set<never>() };
    const footerJs = { id: footerAbs, file: footerAbs, url: '/src/design/footer.pc', type: 'js' as const, isSelfAccepting: true, importers: new Set<never>() };
    const footerCss = { id: `${footerAbs}?dotwork-pc.css`, file: footerAbs, url: '/src/design/footer.pc?dotwork-pc.css', type: 'css' as const, isSelfAccepting: true, importers: new Set<never>() };

    const wsSent: Array<Record<string, unknown>> = [];
    const httpCloseEmitter = new EventEmitter();
    const mockServer = {
      config: { root: work },
      httpServer: httpCloseEmitter,
      middlewares: { use: () => {} },
      moduleGraph: {
        idToModuleMap: new Map<string, typeof headerJs | typeof headerCss>([
          [headerJs.id, headerJs],
          [headerCss.id, headerCss],
          [footerJs.id, footerJs],
          [footerCss.id, footerCss],
        ]),
        getModuleById: (id: string) =>
          [headerJs, headerCss, footerJs, footerCss].find((m) => m.id === id),
        getModulesByFile: (f: string) => {
          if (f === headerAbs) return new Set([headerJs, headerCss]);
          if (f === footerAbs) return new Set([footerJs, footerCss]);
          return undefined;
        },
        invalidateModule: () => {},
      },
      ws: {
        send: (payload: Record<string, unknown>) => {
          wsSent.push(payload);
        },
      },
    };

    await plugin.configureServer?.(mockServer as never);
    await plugin.load?.(headerAbs);
    await plugin.load?.(footerAbs);
    await new Promise((r) => setTimeout(r, 40));
    assert.ok(sseChunks.length >= 1, 'SSE stream must connect');

    const pushEvent = (treeSha256: string, changedPaths: string[]) => {
      currentTree = treeSha256;
      const payload = JSON.stringify({
        eventType: 'live_draft_updated',
        payload: {
          refName: 'take/live-bar/default',
          treeSha256,
          changedPaths,
        },
      });
      sseChunks[0](`data: ${payload}\n\n`);
    };

    // Update A edits `header.pc` (slow compile); Update B edits disjoint `footer.pc` while A is in flight!
    pushEvent('tree-A', ['pc/header.pc']);
    await new Promise((r) => setTimeout(r, 30));
    pushEvent('tree-B', ['pc/footer.pc']);
    await new Promise((r) => setTimeout(r, 30));
    releaseSlowHeader();
    await new Promise((r) => setTimeout(r, 100));

    const settled = wsSent.filter((e) => e.type === 'custom' && e.event === 'dotwork:hmr-settled');
    assert.equal(settled.length, 1, `P1.12: coalesced overlapping disjoint updates should emit ONE final settled event: ${JSON.stringify(settled)}`);
    const settledData = settled[0].data as { treeSha256?: string; changedPaths?: string[] };
    assert.equal(settledData.treeSha256, 'tree-B');
    assert.ok(
      settledData.changedPaths?.includes('pc/header.pc') &&
        settledData.changedPaths?.includes('pc/footer.pc'),
      `P1.12: coalesced HMR MUST include BOTH header.pc and footer.pc, got: ${JSON.stringify(settledData.changedPaths)}`,
    );
    const updateFrames = wsSent.filter((e) => e.type === 'update');
    const updatedUrls = updateFrames.flatMap((f) =>
      ((f.updates as Array<{ path: string }>) ?? []).map((u) => u.path),
    );
    assert.ok(
      updatedUrls.some((u) => u.includes('header.pc')) &&
        updatedUrls.some((u) => u.includes('footer.pc')),
      `P1.12: Vite WS updates MUST invalidate BOTH header.pc and footer.pc, got: ${JSON.stringify(updatedUrls)}`,
    );

    // P1.7: Failed `/draft/sync-disk` in `handleHotUpdate` emits `dotwork:sync-error` and does
    // NOT emit a fake `dotwork:hmr-settled`!
    const settledBefore = settled.length;
    await plugin.handleHotUpdate?.({ file: headerAbs, server: mockServer } as never);
    const syncErrors = wsSent.filter((e) => e.type === 'custom' && e.event === 'dotwork:sync-error');
    const settledAfter = wsSent.filter((e) => e.type === 'custom' && e.event === 'dotwork:hmr-settled');
    assert.equal(syncErrors.length, 1, 'P1.7: failed sync-disk must emit dotwork:sync-error');
    assert.equal(settledAfter.length, settledBefore, 'P1.7: failed sync-disk must NOT emit fake hmr-settled');

    httpCloseEmitter.emit('close');
  } finally {
    sseServer.closeAllConnections?.();
    await new Promise<void>((r) => sseServer.close(() => r()));
    fs.rmSync(work, { recursive: true, force: true });
  }
});

test('M25 P1-15 + P1-18: load() fails closed on compile failure and multi-dir pcDirs invalidates secondary directory modules', async () => {
  const work = fs.mkdtempSync(path.join(os.tmpdir(), 'dotwork-m25-multidir-'));
  const dirA = path.join(work, 'src', 'designA');
  const dirB = path.join(work, 'src', 'designB');
  fs.mkdirSync(dirA, { recursive: true });
  fs.mkdirSync(dirB, { recursive: true });
  fs.writeFileSync(
    path.join(work, 'project.json'),
    JSON.stringify({ format: 'dotwork.project', version: 1, id: 'm25-md', title: 'M25', engine: 'html', designs: [] }),
  );
  fs.writeFileSync(
    path.join(work, 'dotwork.toml'),
    '[paperclip]\ndirs = ["src/designA", "src/designB"]\n',
    'utf8',
  );
  const aAbs = path.join(dirA, 'widget.pc');
  const bAbs = path.join(dirB, 'widget.pc');
  fs.writeFileSync(aAbs, 'target html\npublic component WidgetA { render div { text "a1" } }\n', 'utf8');
  fs.writeFileSync(bAbs, 'target html\npublic component WidgetB { render div { text "w1" } }\n', 'utf8');

  let currentTree = 'tree-1';
  let failNextCompile = false;
  const sseChunks: Array<(chunk: string) => void> = [];
  const sseServer = http.createServer((req, res) => {
    const url = req.url ?? '';
    if (url.includes('/api/dotwork/health')) {
      res.writeHead(200, { 'content-type': 'application/json' });
      res.end(JSON.stringify({ ok: true }));
      return;
    }
    if (url.endsWith('/api/dotwork/sessions') && req.method === 'POST') {
      res.writeHead(200, { 'content-type': 'application/json' });
      res.end(JSON.stringify({ sessionId: 's-m25-vite' }));
      return;
    }
    if (url.includes('/events')) {
      res.writeHead(200, { 'content-type': 'text/event-stream', 'cache-control': 'no-cache' });
      res.write(': connected\n\n');
      sseChunks.push((chunk) => res.write(chunk));
      return;
    }
    if (url.includes('/draft/manifest')) {
      res.writeHead(200, { 'content-type': 'application/json' });
      res.end(
        JSON.stringify({
          sessionId: 's-m25-vite',
          refName: 'take/live-bar/default',
          hasDraft: true,
          unsavedBeats: 1,
          mainBeatId: 'b-0',
          mainTreeSha256: 'main-0',
          draftBeatId: 'b-1',
          draftTreeSha256: currentTree,
          changedPaths: [{ path: 'pc/src/designB/widget.pc', changeKind: 'modified' }],
          pcFiles: ['src/designA/widget.pc', 'src/designB/widget.pc'],
          designerReady: true,
          designerProvider: 'mock',
          designerModel: 'mock',
        }),
      );
      return;
    }
    if (url.includes('/draft/compile-pc')) {
      const chunks: Buffer[] = [];
      req.on('data', (c) => chunks.push(Buffer.from(c)));
      req.on('end', () => {
        const body = JSON.parse(Buffer.concat(chunks).toString('utf8') || '{}') as { pcPath?: string };
        if (failNextCompile) {
          failNextCompile = false;
          res.writeHead(500, { 'content-type': 'application/json' });
          res.end(JSON.stringify({ ok: false, error: 'Injected revision mismatch' }));
          return;
        }
        res.writeHead(200, { 'content-type': 'application/json' });
        res.end(
          JSON.stringify({
            ok: true,
            pcPath: body.pcPath,
            refName: 'take/live-bar/default',
            treeSha256: currentTree,
            js: `export const w = "${currentTree}";`,
            tsx: `export const w = "${currentTree}";`,
            css: `.w { content: "${currentTree}"; }`,
          }),
        );
      });
      return;
    }
    res.writeHead(200, { 'content-type': 'application/json' });
    res.end(JSON.stringify({ ok: true }));
  });
  await new Promise<void>((resolve) => sseServer.listen(0, '127.0.0.1', resolve));
  const ssePort = (sseServer.address() as { port: number }).port;

  const watchedDirs: string[] = [];
  const wsSent: Array<Record<string, unknown>> = [];
  const httpCloseEmitter = new EventEmitter();
  try {
    const plugin = dotworkServe({
      endpoint: `http://127.0.0.1:${ssePort}`,
      project: work,
      injectBar: false,
      stage: false,
    });
    const widgetAJs = {
      id: aAbs,
      file: aAbs,
      url: '/src/designA/widget.pc',
      type: 'js' as const,
      isSelfAccepting: true,
      importers: new Set<never>(),
    };
    const widgetJs = {
      id: bAbs,
      file: bAbs,
      url: '/src/designB/widget.pc',
      type: 'js' as const,
      isSelfAccepting: true,
      importers: new Set<never>(),
    };
    const widgetCss = {
      id: `${bAbs}?dotwork-pc.css`,
      file: bAbs,
      url: '/src/designB/widget.pc?dotwork-pc.css',
      type: 'css' as const,
      isSelfAccepting: true,
      importers: new Set<never>(),
    };
    const mockServer = {
      config: { root: work },
      httpServer: httpCloseEmitter,
      watcher: { add: (d: string) => watchedDirs.push(d) },
      middlewares: { use: () => {} },
      moduleGraph: {
        idToModuleMap: new Map<string, typeof widgetAJs | typeof widgetCss>([
          [widgetAJs.id, widgetAJs],
          [widgetJs.id, widgetJs],
          [widgetCss.id, widgetCss],
        ]),
        getModuleById: (id: string) => [widgetAJs, widgetJs, widgetCss].find((m) => m.id === id),
        getModulesByFile: (f: string) => {
          if (f === aAbs) return new Set([widgetAJs]);
          if (f === bAbs) return new Set([widgetJs, widgetCss]);
          return undefined;
        },
        invalidateModule: () => {},
      },
      ws: { send: (payload: Record<string, unknown>) => wsSent.push(payload) },
    };

    await plugin.configureServer?.(mockServer as never);
    assert.equal(watchedDirs.length, 2, `P1-18: configureServer must watch ALL pcDirs, got: ${JSON.stringify(watchedDirs)}`);

    const loaded = await plugin.load?.(bAbs);
    assert.ok(typeof loaded === 'string' && loaded.includes('tree-1'));
    await new Promise((r) => setTimeout(r, 40));

    currentTree = 'tree-2';
    const wsBefore = wsSent.length;
    sseChunks[0](
      `data: ${JSON.stringify({
        eventType: 'live_draft_updated',
        payload: { refName: 'take/live-bar/default', treeSha256: 'tree-2', changedPaths: ['pc/src/designB/widget.pc'] },
      })}\n\n`,
    );
    await new Promise((r) => setTimeout(r, 80));
    const updateUrls = wsSent
      .slice(wsBefore)
      .filter((e) => e.type === 'update')
      .flatMap((f) => ((f.updates as Array<{ path: string }>) ?? []).map((u) => u.path));
    assert.ok(
      updateUrls.some((u) => u.includes('/src/designB/widget.pc')),
      `P1-13: multi-dir HMR must invalidate secondary pcDir module, got: ${JSON.stringify(updateUrls)}`,
    );
    assert.equal(
      updateUrls.some((u) => u.includes('/src/designA/widget.pc')),
      false,
      `P1-13: sibling dir same-named widget.pc must NOT collide or invalidate, got: ${JSON.stringify(updateUrls)}`,
    );

    currentTree = 'tree-3';
    failNextCompile = true;
    await assert.rejects(
      () => Promise.resolve(plugin.load?.(`${bAbs}?take=missing-ref`)),
      /Dotwork compile failed/,
      'P1-15: load() must fail closed when compilePc fails',
    );
  } finally {
    httpCloseEmitter.emit('close');
    sseServer.closeAllConnections?.();
    await new Promise<void>((resolve) => sseServer.close(() => resolve()));
    fs.rmSync(work, { recursive: true, force: true });
  }
});

test('M26 P1-14 + P1-15 + P1-17: host overlay 500 fails closed, ?take=B invalidates cleanly on SSE, and network sync error emits dotwork:sync-error', async () => {
  const work = fs.mkdtempSync(path.join(os.tmpdir(), 'dotwork-m26-vite-'));
  const pcDir = path.join(work, 'pc');
  const srcDir = path.join(work, 'src');
  fs.mkdirSync(pcDir, { recursive: true });
  fs.mkdirSync(srcDir, { recursive: true });
  const cardAbs = path.join(pcDir, 'card.pc');
  const appAbs = path.join(srcDir, 'App.tsx');
  fs.writeFileSync(cardAbs, 'target html\npublic component Card { render div { text "c" } }\n', 'utf8');
  fs.writeFileSync(appAbs, 'export const app = "disk";\n', 'utf8');

  let sseReadyResolve!: () => void;
  const sseReady = new Promise<void>((r) => {
    sseReadyResolve = r;
  });
  let altUpdateResolve!: () => void;
  const altUpdatePromise = new Promise<void>((r) => {
    altUpdateResolve = r;
  });
  let pushSse!: (chunk: string) => void;
  let dropSyncConnection = false;
  let altTree = 'alt-tree-1';

  const sseServer = http.createServer((req, res) => {
    const url = req.url ?? '';
    if (url.includes('/api/dotwork/health')) {
      res.writeHead(200, { 'content-type': 'application/json' });
      res.end(JSON.stringify({ ok: true }));
      return;
    }
    if (url.endsWith('/api/dotwork/sessions') && req.method === 'POST') {
      res.writeHead(200, { 'content-type': 'application/json' });
      res.end(JSON.stringify({ sessionId: 's-m26-vite' }));
      return;
    }
    if (url.includes('/events')) {
      res.writeHead(200, { 'content-type': 'text/event-stream', 'cache-control': 'no-cache' });
      pushSse = (chunk) => res.write(chunk);
      sseReadyResolve();
      return;
    }
    if (url.includes('/draft/manifest')) {
      const isAlt = url.includes(encodeURIComponent('take/alt'));
      res.writeHead(200, { 'content-type': 'application/json' });
      res.end(
        JSON.stringify({
          sessionId: 's-m26-vite',
          refName: isAlt ? 'take/alt' : 'take/live-bar/default',
          hasDraft: true,
          unsavedBeats: 1,
          mainBeatId: 'b-0',
          mainTreeSha256: 'main-0',
          draftBeatId: isAlt ? 'b-alt' : 'b-1',
          draftTreeSha256: isAlt ? altTree : 'tree-1',
          changedPaths: isAlt
            ? [{ path: 'pc/card.pc', changeKind: 'modified' }]
            : [{ path: 'code/src/App.tsx', changeKind: 'modified' }],
          pcFiles: ['card.pc'],
          designerReady: true,
          designerProvider: 'mock',
          designerModel: 'mock',
        }),
      );
      return;
    }
    if (url.includes('/draft/file')) {
      res.writeHead(500, { 'content-type': 'application/json' });
      res.end(JSON.stringify({ error: 'Injected overlay 500' }));
      return;
    }
    if (url.includes('/draft/compile-pc')) {
      const chunks: Buffer[] = [];
      req.on('data', (c) => chunks.push(Buffer.from(c)));
      req.on('end', () => {
        const body = JSON.parse(Buffer.concat(chunks).toString('utf8') || '{}') as {
          pcPath?: string;
          refName?: string;
        };
        res.writeHead(200, { 'content-type': 'application/json' });
        res.end(
          JSON.stringify({
            ok: true,
            pcPath: body.pcPath,
            refName: body.refName ?? 'take/live-bar/default',
            treeSha256: body.refName === 'take/alt' ? 'alt-tree-1' : 'tree-1',
            js: `export const ref = "${body.refName}";`,
            tsx: `export const ref = "${body.refName}";`,
            css: `.c { color: red; }`,
          }),
        );
      });
      return;
    }
    if (url.includes('/draft/sync-disk') && dropSyncConnection) {
      req.socket.destroy();
      return;
    }
    res.writeHead(200, { 'content-type': 'application/json' });
    res.end(JSON.stringify({ ok: true }));
  });
  await new Promise<void>((resolve) => sseServer.listen(0, '127.0.0.1', resolve));
  const ssePort = (sseServer.address() as { port: number }).port;

  const wsSent: Array<Record<string, unknown>> = [];
  const httpCloseEmitter = new EventEmitter();
  try {
    const plugin = dotworkServe({
      endpoint: `http://127.0.0.1:${ssePort}`,
      project: work,
      injectBar: false,
      stage: false,
    });
    const defaultMod = {
      id: cardAbs,
      file: cardAbs,
      url: '/pc/card.pc',
      type: 'js' as const,
      isSelfAccepting: true,
      importers: new Set<never>(),
    };
    const altMod = {
      id: `${cardAbs}?take=take%2Falt`,
      file: cardAbs,
      url: '/pc/card.pc?take=take%2Falt',
      type: 'js' as const,
      isSelfAccepting: true,
      importers: new Set<never>(),
    };
    const mockServer = {
      config: { root: work },
      httpServer: httpCloseEmitter,
      middlewares: { use: () => {} },
      moduleGraph: {
        idToModuleMap: new Map([
          [defaultMod.id, defaultMod],
          [altMod.id, altMod],
        ]),
        getModuleById: (id: string) => [defaultMod, altMod].find((m) => m.id === id),
        getModulesByFile: (f: string) => (f === cardAbs ? new Set([defaultMod, altMod]) : undefined),
        invalidateModule: () => {},
      },
      ws: {
        send: (payload: Record<string, unknown>) => {
          wsSent.push(payload);
          if (
            payload.type === 'update' &&
            ((payload.updates as Array<{ path: string }>) ?? []).some((u) =>
              u.path.includes('take%2Falt'),
            )
          ) {
            altUpdateResolve();
          }
        },
      },
    };

    await plugin.configureServer?.(mockServer as never);
    await sseReady;

    // P1-14: Overlaid host file returning HTTP 500 MUST throw fail-closed (never fall through to disk!)
    await assert.rejects(
      () => Promise.resolve(plugin.load?.(appAbs)),
      /HTTP 500/,
      'P1-14: load() must fail closed on overlaid host file 500',
    );

    // P1-15: Load `?take=take/alt`, emit SSE update for `take/alt`, verify ONLY `?take=take/alt` invalidates!
    const altCode = await plugin.load?.(`${cardAbs}?take=${encodeURIComponent('take/alt')}`);
    assert.ok(typeof altCode === 'string' && altCode.includes('take/alt'));
    altTree = 'alt-tree-2';
    pushSse(
      `data: ${JSON.stringify({
        eventType: 'live_draft_updated',
        payload: { refName: 'take/alt', treeSha256: 'alt-tree-2', changedPaths: ['pc/card.pc'] },
      })}\n\n`,
    );
    await altUpdatePromise;
    const altUrls = wsSent
      .filter((e) => e.type === 'update')
      .flatMap((f) => ((f.updates as Array<{ path: string }>) ?? []).map((u) => u.path));
    assert.ok(altUrls.includes('/pc/card.pc?take=take%2Falt'), 'P1-15: ?take=alt module must invalidate');
    assert.equal(altUrls.includes('/pc/card.pc'), false, 'P1-15: default module must NOT invalidate for take/alt');

    // P1-17: Network drop during `syncDiskPcFile` (supported: false, error: ...) MUST still emit dotwork:sync-error!
    dropSyncConnection = true;
    await plugin.handleHotUpdate?.({ file: cardAbs, server: mockServer } as never);
    const syncErrors = wsSent.filter((e) => e.type === 'custom' && e.event === 'dotwork:sync-error');
    assert.equal(
      syncErrors.length,
      1,
      `P1-17: network failure in handleHotUpdate must emit dotwork:sync-error, got: ${JSON.stringify(wsSent)}`,
    );

    // M27/M28 (`P1-12`, `P2-04`): Actually EXECUTE the rendered `VIRTUAL_DEV_BRIDGE_ID` JS with a
    // controlled mock `import.meta.hot` emitter to prove exact module-path correlation across
    // interleaved unrelated host updates, matching Dotwork updates, and `vite:error` cancellation!
    const devBridgeCode = await plugin.load?.(VIRTUAL_DEV_BRIDGE_ID);
    assert.equal(typeof devBridgeCode, 'string');
    const hotHandlers = new Map<string, Array<(payload: unknown) => void>>();
    const dispatchedEvents: Array<{ type: string; detail: unknown }> = [];
    const fakeHot = {
      on(event: string, fn: (payload: unknown) => void) {
        const list = hotHandlers.get(event) ?? [];
        list.push(fn);
        hotHandlers.set(event, list);
      },
    };
    const emitHot = (event: string, payload: unknown) => {
      for (const fn of hotHandlers.get(event) ?? []) fn(payload);
    };
    const fakeWindow: Record<string, unknown> = {
      addEventListener() {},
      dispatchEvent(ev: { type: string; detail: unknown }) {
        dispatchedEvents.push({ type: ev.type, detail: ev.detail });
      },
    };
    class FakeCustomEvent {
      type: string;
      detail: unknown;
      constructor(type: string, init?: { detail?: unknown }) {
        this.type = type;
        this.detail = init?.detail;
      }
    }
    const executable = String(devBridgeCode).replace(/import\.meta\.hot/g, '__hot');
    const runBridge = new Function(
      'window',
      '__hot',
      'CustomEvent',
      'console',
      'fetch',
      executable,
    );
    runBridge(
      fakeWindow,
      fakeHot,
      FakeCustomEvent,
      { error() {} },
      async () => ({ ok: true }),
    );
    // Arm Dotwork batch 1 waiting for `/pc/card.pc`.
    emitHot('dotwork:hmr-settled', {
      kind: 'draft_updated',
      treeSha256: 'tree-1',
      generation: 1,
      awaitsBrowserApply: true,
      expectedUpdates: ['/pc/card.pc'],
    });
    // Interleave an UNRELATED host app module update -> MUST NOT confirm Dotwork batch 1!
    emitHot('vite:afterUpdate', {
      type: 'update',
      updates: [{ type: 'js-update', path: '/src/HostApp.tsx', acceptedPath: '/src/HostApp.tsx' }],
    });
    assert.equal(
      dispatchedEvents.length,
      0,
      'P1-12/P2-04: unrelated host vite:afterUpdate MUST NOT settle pending Dotwork batch!',
    );
    // Now deliver the matching Dotwork update -> MUST dispatch with browserApplied: true!
    emitHot('vite:afterUpdate', {
      type: 'update',
      updates: [{ type: 'js-update', path: '/pc/card.pc', acceptedPath: '/pc/card.pc' }],
    });
    assert.equal(dispatchedEvents.length, 1);
    assert.equal(dispatchedEvents[0]?.type, 'dotwork:hmr-settled');
    assert.equal((dispatchedEvents[0]?.detail as { browserApplied?: boolean }).browserApplied, true);
    assert.equal((dispatchedEvents[0]?.detail as { treeSha256?: string }).treeSha256, 'tree-1');
    // Arm batch 2 then inject `vite:error` -> MUST cancel batch 2 and fire `dotwork:hmr-error`!
    emitHot('dotwork:hmr-settled', {
      kind: 'draft_updated',
      treeSha256: 'tree-2',
      generation: 2,
      awaitsBrowserApply: true,
      expectedUpdates: ['/pc/card.pc'],
    });
    emitHot('vite:error', { err: { message: 'Broken syntax in card.pc' } });
    emitHot('vite:afterUpdate', {
      type: 'update',
      updates: [{ type: 'js-update', path: '/pc/card.pc', acceptedPath: '/pc/card.pc' }],
    });
    assert.equal(
      dispatchedEvents.filter((e) => e.type === 'dotwork:hmr-settled').length,
      1,
      'P2-04: vite:error must cancel pending batch 2 so later afterUpdate does not confirm failed transform',
    );
    assert.equal(
      dispatchedEvents.filter((e) => e.type === 'dotwork:hmr-error').length,
      1,
      'P2-04: vite:error must dispatch dotwork:hmr-error',
    );

    // M29 (`P1-13`): Two queued batches for the SAME module settle one-by-one FIFO (never both
    // from a single `vite:afterUpdate`), AND query-qualified `?take=A` vs `?take=B` updates stay
    // strictly distinct while stripping only Vite's `?t=<digits>` cache-buster!
    const settledBeforeM29 = dispatchedEvents.filter((e) => e.type === 'dotwork:hmr-settled').length;
    emitHot('dotwork:hmr-settled', {
      kind: 'draft_updated',
      treeSha256: 'same-mod-1',
      generation: 10,
      awaitsBrowserApply: true,
      expectedUpdates: ['/pc/card.pc'],
    });
    emitHot('dotwork:hmr-settled', {
      kind: 'draft_updated',
      treeSha256: 'same-mod-2',
      generation: 11,
      awaitsBrowserApply: true,
      expectedUpdates: ['/pc/card.pc'],
    });
    emitHot('vite:afterUpdate', {
      type: 'update',
      updates: [{ type: 'js-update', path: '/pc/card.pc?t=17000001', acceptedPath: '/pc/card.pc?t=17000001' }],
    });
    const afterFirstSameMod = dispatchedEvents.filter((e) => e.type === 'dotwork:hmr-settled');
    assert.equal(
      afterFirstSameMod.length,
      settledBeforeM29 + 1,
      'M29 P1-13: single vite:afterUpdate MUST settle ONLY the oldest pending batch for the same module!',
    );
    assert.equal(
      (afterFirstSameMod[afterFirstSameMod.length - 1]?.detail as { treeSha256?: string }).treeSha256,
      'same-mod-1',
    );
    emitHot('vite:afterUpdate', {
      type: 'update',
      updates: [{ type: 'js-update', path: '/pc/card.pc?t=17000002', acceptedPath: '/pc/card.pc?t=17000002' }],
    });
    const afterSecondSameMod = dispatchedEvents.filter((e) => e.type === 'dotwork:hmr-settled');
    assert.equal(afterSecondSameMod.length, settledBeforeM29 + 2);
    assert.equal(
      (afterSecondSameMod[afterSecondSameMod.length - 1]?.detail as { treeSha256?: string }).treeSha256,
      'same-mod-2',
    );

    // Distinct `?take=` queries must NOT cross-confirm each other.
    emitHot('dotwork:hmr-settled', {
      kind: 'draft_updated',
      treeSha256: 'take-a-tree',
      generation: 12,
      awaitsBrowserApply: true,
      expectedUpdates: ['/pc/card.pc?take=take%2Fa'],
    });
    emitHot('vite:afterUpdate', {
      type: 'update',
      updates: [
        {
          type: 'js-update',
          path: '/pc/card.pc?take=take%2Fb&t=17000003',
          acceptedPath: '/pc/card.pc?take=take%2Fb&t=17000003',
        },
      ],
    });
    assert.equal(
      dispatchedEvents.filter((e) => e.type === 'dotwork:hmr-settled').length,
      settledBeforeM29 + 2,
      'M29 P1-13: ?take=take/b update MUST NOT settle pending ?take=take/a batch!',
    );
    emitHot('vite:afterUpdate', {
      type: 'update',
      updates: [
        {
          type: 'js-update',
          path: '/pc/card.pc?take=take%2Fa&t=17000004',
          acceptedPath: '/pc/card.pc?take=take%2Fa&t=17000004',
        },
      ],
    });
    assert.equal(
      dispatchedEvents.filter((e) => e.type === 'dotwork:hmr-settled').length,
      settledBeforeM29 + 3,
      'M29 P1-13: matching ?take=take/a&t=... update MUST settle ?take=take/a batch!',
    );

    // M30 (`P2-08`): Correlated `(type, path, acceptedPath)` tuple matching — unrelated updates
    // `(A -> C)` and `(D -> B)` MUST NOT satisfy an expected `(A -> B)` tuple!
    const settledBeforeM30 = dispatchedEvents.filter((e) => e.type === 'dotwork:hmr-settled').length;
    emitHot('dotwork:hmr-settled', {
      kind: 'draft_updated',
      treeSha256: 'pair-ab-tree',
      generation: 20,
      awaitsBrowserApply: true,
      expectedUpdates: [{ type: 'js-update', path: '/pc/a.pc', acceptedPath: '/pc/b.pc' }],
    });
    emitHot('vite:afterUpdate', {
      type: 'update',
      updates: [
        { type: 'js-update', path: '/pc/a.pc?t=1001', acceptedPath: '/pc/c.pc?t=1001' },
        { type: 'js-update', path: '/pc/d.pc?t=1002', acceptedPath: '/pc/b.pc?t=1002' },
      ],
    });
    assert.equal(
      dispatchedEvents.filter((e) => e.type === 'dotwork:hmr-settled').length,
      settledBeforeM30,
      'M30 P2-08: separate (A->C) + (D->B) updates MUST NOT falsely settle expected (A->B) pair!',
    );
    emitHot('vite:afterUpdate', {
      type: 'update',
      updates: [{ type: 'js-update', path: '/pc/a.pc?t=1003', acceptedPath: '/pc/b.pc?t=1003' }],
    });
    assert.equal(
      dispatchedEvents.filter((e) => e.type === 'dotwork:hmr-settled').length,
      settledBeforeM30 + 1,
      'M30 P2-08: exact correlated (A->B) update MUST settle pending batch!',
    );

    // M30 (`P2-09`): Queue overflow (>32 pending settlements) MUST emit explicit
    // `dotwork:hmr-overflow` instead of silently discarding the oldest revision!
    const overflowBefore = dispatchedEvents.filter((e) => e.type === 'dotwork:hmr-overflow').length;
    for (let i = 0; i < 33; i++) {
      emitHot('dotwork:hmr-settled', {
        kind: 'draft_updated',
        treeSha256: `ov-${i}`,
        generation: 100 + i,
        awaitsBrowserApply: true,
        expectedUpdates: [{ type: 'js-update', path: `/pc/ov-${i}.pc`, acceptedPath: `/pc/ov-${i}.pc` }],
      });
    }
    const overflowAfter = dispatchedEvents.filter((e) => e.type === 'dotwork:hmr-overflow');
    assert.equal(
      overflowAfter.length,
      overflowBefore + 1,
      'M30 P2-09: 33rd queued settlement MUST dispatch explicit dotwork:hmr-overflow!',
    );
    assert.equal(
      (overflowAfter[overflowAfter.length - 1]?.detail as { droppedCount?: number }).droppedCount,
      32,
    );

    // M30 (`P2-10`): Full reload MUST emit distinct `dotwork:hmr-full-reload` and MUST NOT emit
    // premature `dotwork:hmr-settled`!
    const fullReloadBefore = dispatchedEvents.filter(
      (e) => e.type === 'dotwork:hmr-full-reload',
    ).length;
    const settledBeforeReload = dispatchedEvents.filter(
      (e) => e.type === 'dotwork:hmr-settled',
    ).length;
    emitHot('dotwork:hmr-full-reload', {
      kind: 'draft_updated',
      treeSha256: 'reload-tree',
      generation: 200,
    });
    assert.equal(
      dispatchedEvents.filter((e) => e.type === 'dotwork:hmr-full-reload').length,
      fullReloadBefore + 1,
      'M30 P2-10: full reload must dispatch dotwork:hmr-full-reload!',
    );
    assert.equal(
      dispatchedEvents.filter((e) => e.type === 'dotwork:hmr-settled').length,
      settledBeforeReload,
      'M30 P2-10: full reload must NOT dispatch dotwork:hmr-settled on the unloading document!',
    );

    // M31 (`P2-02`): After queue overflow on repeated updates to the SAME module, a delayed older
    // `vite:afterUpdate` with a pre-overflow timestamp MUST NOT falsely settle generation 33!
    const settledBeforeOverflowTs = dispatchedEvents.filter(
      (e) => e.type === 'dotwork:hmr-settled',
    ).length;
    for (let i = 0; i < 33; i++) {
      emitHot('dotwork:hmr-settled', {
        kind: 'draft_updated',
        treeSha256: `same-mod-${i}`,
        generation: 300 + i,
        awaitsBrowserApply: true,
        expectedUpdates: [
          {
            type: 'js-update',
            path: '/pc/same.pc',
            acceptedPath: '/pc/same.pc',
            timestamp: 1000 + i,
          },
        ],
      });
    }
    emitHot('vite:afterUpdate', {
      type: 'update',
      updates: [
        {
          type: 'js-update',
          path: '/pc/same.pc?t=1005',
          acceptedPath: '/pc/same.pc?t=1005',
          timestamp: 1005,
        },
      ],
    });
    assert.equal(
      dispatchedEvents.filter((e) => e.type === 'dotwork:hmr-settled').length,
      settledBeforeOverflowTs,
      'M31 P2-02: pre-overflow timestamp (1005) MUST NOT falsely settle post-overflow expected timestamp (1032)!',
    );
    emitHot('vite:afterUpdate', {
      type: 'update',
      updates: [
        {
          type: 'js-update',
          path: '/pc/same.pc?t=1032',
          acceptedPath: '/pc/same.pc?t=1032',
          timestamp: 1032,
        },
      ],
    });
    assert.equal(
      dispatchedEvents.filter((e) => e.type === 'dotwork:hmr-settled').length,
      settledBeforeOverflowTs + 1,
      'M31 P2-02: matching timestamp (1032) MUST settle generation 33 cleanly!',
    );

    // M32 (`P2-03`): Exact timestamp correlation — if expectations 2000 and 2001 are queued for
    // the same module and 2001 arrives first, it MUST settle ONLY 2001 (never consuming 2000!).
    const settledBeforeOrder = dispatchedEvents.filter((e) => e.type === 'dotwork:hmr-settled').length;
    emitHot('dotwork:hmr-settled', {
      kind: 'draft_updated',
      treeSha256: 'ord-2000',
      generation: 400,
      awaitsBrowserApply: true,
      expectedUpdates: [{ type: 'js-update', path: '/pc/ord.pc', acceptedPath: '/pc/ord.pc', timestamp: 2000 }],
    });
    emitHot('dotwork:hmr-settled', {
      kind: 'draft_updated',
      treeSha256: 'ord-2001',
      generation: 401,
      awaitsBrowserApply: true,
      expectedUpdates: [{ type: 'js-update', path: '/pc/ord.pc', acceptedPath: '/pc/ord.pc', timestamp: 2001 }],
    });
    emitHot('vite:afterUpdate', {
      type: 'update',
      updates: [{ type: 'js-update', path: '/pc/ord.pc?t=2001', acceptedPath: '/pc/ord.pc?t=2001', timestamp: 2001 }],
    });
    const after2001 = dispatchedEvents.filter((e) => e.type === 'dotwork:hmr-settled');
    assert.equal(after2001.length, settledBeforeOrder + 1);
    assert.equal(
      (after2001[after2001.length - 1]?.detail as { treeSha256?: string }).treeSha256,
      'ord-2001',
      'M32 P2-03: timestamp 2001 MUST settle ONLY the 2001 expectation, not 2000!',
    );
    emitHot('vite:afterUpdate', {
      type: 'update',
      updates: [{ type: 'js-update', path: '/pc/ord.pc?t=2000', acceptedPath: '/pc/ord.pc?t=2000', timestamp: 2000 }],
    });
    const after2000 = dispatchedEvents.filter((e) => e.type === 'dotwork:hmr-settled');
    assert.equal(after2000.length, settledBeforeOrder + 2);
    assert.equal(
      (after2000[after2000.length - 1]?.detail as { treeSha256?: string }).treeSha256,
      'ord-2000',
    );
  } finally {
    httpCloseEmitter.emit('close');
    sseServer.closeAllConnections?.();
    await new Promise<void>((resolve) => sseServer.close(() => resolve()));
    fs.rmSync(work, { recursive: true, force: true });
  }
});
