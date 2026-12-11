import assert from 'node:assert/strict';
import { EventEmitter } from 'node:events';
import fs from 'node:fs';
import http from 'node:http';
import os from 'node:os';
import path from 'node:path';
import test from 'node:test';
import { dotwork, validateLocalProxyRequest } from '../src/index.ts';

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

  const plugin = dotwork({ project: projectDir, importGitHistory: false });
  assert.equal(plugin.apply, 'serve', 'plugin MUST be dev-only (0 bytes in vite build)');
  plugin.configResolved?.({ root: projectDir });

  const htmlTags = plugin.transformIndexHtml?.() ?? [];
  assert.equal(htmlTags.length, 1);
  assert.equal(htmlTags[0]?.attrs?.src, '/__dotwork/bar.js');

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

    // 5. Toggle Compare to `disk` — `load()` immediately flips back to original!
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
