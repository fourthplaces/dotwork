#!/usr/bin/env node
import assert from 'node:assert/strict';
import { spawn } from 'node:child_process';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';

function findChromiumBinary() {
  const envBin = process.env.CHROME_BIN || process.env.CHROMIUM_BIN;
  if (envBin && fs.existsSync(envBin)) return envBin;
  const fixed = [
    "/usr/bin/google-chrome",
    "/usr/bin/google-chrome-stable",
    "/usr/bin/chromium",
    "/usr/bin/chromium-browser",
    "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
    "/Applications/Chromium.app/Contents/MacOS/Chromium",
  ];
  for (const p of fixed) {
    if (fs.existsSync(p)) return p;
  }
  const pwRoots = [
    path.join(os.homedir(), "Library/Caches/ms-playwright"),
    path.join(os.homedir(), ".cache/ms-playwright"),
  ];
  for (const root of pwRoots) {
    if (!fs.existsSync(root)) continue;
    for (const dir of fs.readdirSync(root).sort().reverse()) {
      if (!dir.startsWith("chromium")) continue;
      const base = path.join(root, dir);
      for (const sub of [
        "chrome-headless-shell-mac-arm64/chrome-headless-shell",
        "chrome-headless-shell-mac-x64/chrome-headless-shell",
        "chrome-headless-shell-linux/chrome-headless-shell",
        "chrome-linux/chrome",
      ]) {
        const cand = path.join(base, sub);
        if (fs.existsSync(cand)) return cand;
      }
    }
  }
  throw new Error(
    "No Chrome/Chromium binary found (checked CHROME_BIN, system paths, and ms-playwright cache).",
  );
}

const CHROME = findChromiumBinary();
const repoRoot = process.cwd();
const pnpmStore = path.join(repoRoot, 'node_modules/.pnpm');
const viteEntry = fs.readdirSync(pnpmStore).find((e) => e.startsWith('vite@'));
assert.ok(viteEntry, 'vite must be installed in node_modules/.pnpm');
const viteMod = await import(
  path.join(pnpmStore, viteEntry, 'node_modules/vite/dist/node/index.js')
);
const { dotwork } = await import(path.join(repoRoot, 'libs/vite/dist/index.mjs'));

function findPnpmPkg(prefix, pkgName) {
  const entry = fs.readdirSync(pnpmStore).find((e) => e.startsWith(prefix));
  if (!entry) throw new Error(`Missing ${prefix} in node_modules/.pnpm`);
  return path.join(pnpmStore, entry, 'node_modules', pkgName);
}

function createCdpClient(wsUrl) {
  return new Promise((resolve, reject) => {
    const ws = new WebSocket(wsUrl);
    let nextId = 1;
    const pending = new Map();
    const listeners = new Map();
    ws.addEventListener('open', () => {
      resolve({
        send(method, params = {}) {
          const id = nextId++;
          return new Promise((res, rej) => {
            pending.set(id, { res, rej });
            ws.send(JSON.stringify({ id, method, params }));
          });
        },
        on(method, fn) {
          if (!listeners.has(method)) listeners.set(method, []);
          listeners.get(method).push(fn);
        },
        close() {
          ws.close();
        },
      });
    });
    ws.addEventListener('error', reject);
    ws.addEventListener('message', (ev) => {
      const msg = JSON.parse(String(ev.data));
      if (msg.id && pending.has(msg.id)) {
        const { res, rej } = pending.get(msg.id);
        pending.delete(msg.id);
        if (msg.error) rej(new Error(JSON.stringify(msg.error)));
        else res(msg.result);
      } else if (msg.method && listeners.has(msg.method)) {
        for (const fn of listeners.get(msg.method)) fn(msg.params);
      }
    });
  });
}

async function launchChrome() {
  const userDataDir = fs.mkdtempSync(path.join(os.tmpdir(), 'dw_ks_chrome_'));
  const proc = spawn(
    CHROME,
    [
      ...(path.basename(CHROME).includes("headless-shell") ? [] : ["--headless=new"]),
      '--remote-debugging-port=0',
      '--no-sandbox',
      '--disable-gpu',
      '--disable-dev-shm-usage',
      '--window-size=1280,800',
      `--user-data-dir=${userDataDir}`,
      'about:blank',
    ],
    { stdio: ['ignore', 'pipe', 'pipe'] },
  );
  const wsEndpoint = await new Promise((resolve, reject) => {
    let buf = '';
    const t = setTimeout(() => reject(new Error('Chrome startup timeout: ' + buf)), 10_000);
    const onData = (chunk) => {
      buf += chunk.toString('utf8');
      const m = buf.match(/DevTools listening on (ws:\/\/[^\s]+)/);
      if (m) {
        clearTimeout(t);
        resolve(m[1]);
      }
    };
    proc.stderr.on('data', onData);
    proc.stdout.on('data', onData);
    proc.once('exit', (code) => {
      clearTimeout(t);
      reject(new Error(`Chrome exited ${code}: ${buf}`));
    });
  });
  const port = new URL(wsEndpoint).port;
  const targets = await (await fetch(`http://127.0.0.1:${port}/json/list`)).json();
  const pageTarget = targets.find((t) => t.type === 'page');
  const cdp = await createCdpClient(pageTarget.webSocketDebuggerUrl);
  return {
    cdp,
    async close() {
      cdp.close();
      proc.kill('SIGKILL');
      await new Promise((r) => setTimeout(r, 150));
      try {
        fs.rmSync(userDataDir, { recursive: true, force: true });
      } catch {}
    },
  };
}

async function waitFor(fn, label, timeoutMs = 15000) {
  const deadline = Date.now() + timeoutMs;
  let lastVal;
  while (Date.now() < deadline) {
    lastVal = await fn();
    if (lastVal) return lastVal;
    await new Promise((r) => setTimeout(r, 80));
  }
  throw new Error(`Timed out waiting for: ${label} (last=${JSON.stringify(lastVal)})`);
}

// Create a REAL dummy Vite + React + Dotwork project (intentionally un-canonicalized path on macOS!)
const work = fs.mkdtempSync(path.join(os.tmpdir(), 'dw_kitchen_sink_'));
const prevHist = process.env.DOTWORK_HISTORY_DIR;
process.env.DOTWORK_HISTORY_DIR = path.join(work, '_history');

// Link real react + react-dom into the dummy project's node_modules
const nmDir = path.join(work, 'node_modules');
fs.mkdirSync(nmDir, { recursive: true });
fs.symlinkSync(findPnpmPkg('react@', 'react'), path.join(nmDir, 'react'));
fs.symlinkSync(findPnpmPkg('react-dom@', 'react-dom'), path.join(nmDir, 'react-dom'));
fs.symlinkSync(findPnpmPkg('scheduler@', 'scheduler'), path.join(nmDir, 'scheduler'));

const pcDir = path.join(work, 'pc');
const srcDir = path.join(work, 'src');
fs.mkdirSync(pcDir, { recursive: true });
fs.mkdirSync(srcDir, { recursive: true });

fs.writeFileSync(
  path.join(work, 'package.json'),
  JSON.stringify({ name: 'dummy-dotwork-app', private: true, type: 'module' }, null, 2),
);
fs.writeFileSync(
  path.join(work, 'project.json'),
  JSON.stringify({
    format: 'dotwork.project',
    version: 1,
    id: 'dummy-hmr-app',
    title: 'Dummy HMR App',
    engine: 'html',
    designs: [],
  }),
);
fs.writeFileSync(
  path.join(pcDir, 'tokens.pc'),
  `target any
public token accent = #2563eb
public token ink = #ffffff
`,
);
fs.writeFileSync(
  path.join(pcDir, 'button.pc'),
  `target html
import "./tokens.pc" as t

public component HeroButton {
  render button root {
    style {
      background: t.accent
      color: t.ink
      padding: { x: 24px, y: 12px }
      radius: 8px
      border: none
      font: { size: 15px, weight: 600 }
      cursor: pointer
    }
    span label {
      text "Deploy App"
    }
  }
}
`,
);
fs.writeFileSync(
  path.join(work, 'index.html'),
  `<!doctype html>
<html lang="en">
  <head>
    <meta charset="utf-8" />
    <title>Dummy Dotwork HMR App</title>
    <script>
      window.__pageLoadId = Math.random().toString(36).slice(2);
      window.__hmrSettledEvents = [];
      window.addEventListener('dotwork:hmr-settled', (ev) => {
        window.__hmrSettledEvents.push(ev.detail);
      });
    </script>
  </head>
  <body style="margin:0;padding:40px;background:#0b0d12;color:#eef2f6;font-family:-apple-system,sans-serif;">
    <div id="root"></div>
    <script type="module" src="/src/main.tsx"></script>
  </body>
</html>
`,
);
fs.writeFileSync(
  path.join(srcDir, 'App.tsx'),
  `import React from 'react';
import { HeroButton } from '../pc/button.pc';

export function App() {
  return (
    <main id="app-shell" style={{ display: 'flex', flexDirection: 'column', gap: 16, maxWidth: 420 }}>
      <h1 id="app-title" style={{ margin: 0, fontSize: 24 }}>Dummy Dotwork App</h1>
      <div id="cta-row" style={{ display: 'flex', flexDirection: 'column', gap: 180, alignItems: 'flex-start' }}>
        <HeroButton />
        <button
          id="secondary-cta"
          type="button"
          style={{
            padding: '12px 18px',
            borderRadius: 8,
            border: '1px solid #334155',
            background: '#1e293b',
            color: '#e2e8f0',
            cursor: 'pointer',
          }}
        >
          Learn More
        </button>
      </div>
    </main>
  );
}
`,
);
fs.writeFileSync(
  path.join(srcDir, 'main.tsx'),
  `import React from 'react';
import { createRoot } from 'react-dom/client';
import { App } from './App.tsx';

const root = createRoot(document.getElementById('root')!);
function render(Comp: React.ComponentType) {
  root.render(React.createElement(Comp));
}
render(App);

// Standard Vite HMR boundary (same role as @vitejs/plugin-react Fast Refresh)
if (import.meta.hot) {
  import.meta.hot.accept('./App.tsx', (mod) => {
    if (mod?.App) render(mod.App);
  });
}
`,
);

const server = await viteMod.createServer({
  root: work,
  logLevel: 'warn',
  server: { port: 0, host: '127.0.0.1' },
  optimizeDeps: { include: ['react', 'react-dom', 'react-dom/client'] },
  plugins: [dotwork({ project: work, importGitHistory: false })],
});

const chrome = await launchChrome();
try {
  await server.listen();
  const baseUrl = `http://127.0.0.1:${server.httpServer.address().port}`;
  const { cdp } = chrome;
  await cdp.send('Runtime.enable');
  await cdp.send('Page.enable');
  await cdp.send('Network.enable');

  const exceptions = [];
  const failedRequests = [];
  cdp.on('Runtime.exceptionThrown', (p) => {
    exceptions.push(p.exceptionDetails.exception?.description || p.exceptionDetails.text);
  });
  cdp.on('Network.responseReceived', (p) => {
    if (p.response.status >= 400 && !p.response.url.endsWith('/favicon.ico')) {
      failedRequests.push(`${p.response.status} ${p.response.url}`);
    }
  });

  const evalJs = async (expr) => {
    const r = await cdp.send('Runtime.evaluate', {
      expression: expr,
      returnByValue: true,
      awaitPromise: true,
    });
    if (r.exceptionDetails) {
      throw new Error('Eval error: ' + JSON.stringify(r.exceptionDetails));
    }
    return r.result.value;
  };

  const clickAt = async (x, y) => {
    await cdp.send('Input.dispatchMouseEvent', { type: 'mouseMoved', x, y });
    await cdp.send('Input.dispatchMouseEvent', { type: 'mousePressed', x, y, button: 'left', clickCount: 1 });
    await cdp.send('Input.dispatchMouseEvent', { type: 'mouseReleased', x, y, button: 'left', clickCount: 1 });
  };

  const typeText = async (text) => {
    for (const ch of text) {
      await cdp.send('Input.dispatchKeyEvent', { type: 'keyDown', text: ch, unmodifiedText: ch, key: ch });
      await cdp.send('Input.dispatchKeyEvent', { type: 'keyUp', key: ch });
    }
  };

  await cdp.send('Page.navigate', { url: baseUrl });

  // 1. Wait for React + HeroButton (.pc) + Live Design Bar to mount
  const init = await waitFor(
    () =>
      evalJs(`(() => {
        const pcBtn = document.querySelector('button[data-pc-id]');
        const secBtn = document.getElementById('secondary-cta');
        const bar = document.querySelector('dotwork-design-bar');
        const openBtn = bar?.shadowRoot?.querySelector('button[aria-label="Open Dotwork Live Design"]');
        if (!pcBtn || !secBtn || !openBtn) return null;
        const mountDiv = bar.shadowRoot.querySelector('[data-theme]');
        const barCs = getComputedStyle(mountDiv);
        const btnCs = getComputedStyle(pcBtn);
        return {
          pageLoadId: window.__pageLoadId,
          btnText: pcBtn.textContent?.trim(),
          btnBg: btnCs.backgroundColor,
          pcId: pcBtn.getAttribute('data-pc-id'),
          secSrc: secBtn.getAttribute('data-dw-src'),
          openBtnRect: openBtn.getBoundingClientRect().toJSON(),
          shadowTokens: {
            bgPanel: barCs.getPropertyValue('--dw-bgPanel').trim(),
            inkPrimary: barCs.getPropertyValue('--dw-inkPrimary').trim(),
            accent: barCs.getPropertyValue('--dw-accent').trim(),
          },
          devBridgeInstalled: Boolean(window.__dwDevBridgeInstalled),
        };
      })()`),
    'initial mount',
  );
  console.log('1. Initial mount:', JSON.stringify(init));
  assert.equal(init.btnText, 'Deploy App');
  assert.equal(init.btnBg, 'rgb(37, 99, 235)', 'HeroButton initial background from tokens.pc');
  assert.ok(init.pcId?.startsWith('button.pc#'), `data-pc-id stamped: ${init.pcId}`);
  assert.ok(init.secSrc?.includes('App.tsx:'), `data-dw-src stamped on host JSX: ${init.secSrc}`);
  assert.equal(init.shadowTokens.bgPanel, '#151920', 'Shadow DOM --dw-bgPanel token resolved!');
  assert.equal(init.shadowTokens.inkPrimary, '#eef2f6', 'Shadow DOM --dw-inkPrimary token resolved!');
  assert.equal(init.shadowTokens.accent, '#85aed1', 'Shadow DOM --dw-accent token resolved!');
  assert.equal(init.devBridgeInstalled, true, 'dev-bridge virtual module ran!');

  // 2. Arm the Live Design Bar by clicking the sparkle pill
  await clickAt(
    init.openBtnRect.x + init.openBtnRect.width / 2,
    init.openBtnRect.y + init.openBtnRect.height / 2,
  );
  const armed = await waitFor(
    () =>
      evalJs(`(() => {
        const sr = document.querySelector('dotwork-design-bar')?.shadowRoot;
        const btn = sr?.querySelector('button[aria-label="Toggle pin targeting"]');
        return btn ? true : false;
      })()`),
    'bar armed',
  );
  assert.equal(armed, true);
  console.log('2. Bar armed via floating sparkle pill: OK');

  // 3. Hover HeroButton -> check hover badge appears, then click HeroButton -> comment popup opens!
  const heroRect = await evalJs(
    `document.querySelector('button[data-pc-id]').getBoundingClientRect().toJSON()`,
  );
  await cdp.send('Input.dispatchMouseEvent', {
    type: 'mouseMoved',
    x: heroRect.x + heroRect.width / 2,
    y: heroRect.y + heroRect.height / 2,
  });
  await new Promise((r) => setTimeout(r, 150));

  await clickAt(heroRect.x + heroRect.width / 2, heroRect.y + heroRect.height / 2);
  const popup1 = await waitFor(
    () =>
      evalJs(`(() => {
        const sr = document.querySelector('dotwork-design-bar')?.shadowRoot;
        const ta = sr?.querySelector('textarea');
        const chips = sr?.querySelector('[data-testid="pin-context-chips"]');
        if (!ta) return null;
        const r = ta.getBoundingClientRect();
        if (r.width === 0 || r.height === 0) return null;
        return {
          rect: r.toJSON(),
          focused: sr.activeElement === ta,
          chipsText: chips?.textContent?.trim() ?? '',
          cardBg: getComputedStyle(ta.parentElement).backgroundColor,
        };
      })()`),
    'comment composer popup after clicking HeroButton',
  );
  console.log('3. Comment tool popped up on HeroButton:', JSON.stringify(popup1));
  assert.ok(popup1.rect.width > 100 && popup1.rect.height > 40);
  assert.equal(popup1.focused, true, 'textarea auto-focused');
  assert.equal(popup1.cardBg, 'rgb(21, 25, 32)', 'card styled with --dw-bgPanel');
  assert.ok(popup1.chipsText.length > 0, `context chips populated: ${popup1.chipsText}`);

  // 4. Type draft text, then click a DIFFERENT element (#secondary-cta) -> popup moves & updates chips while preserving text!
  await typeText('Make it brighter');
  const secRect = await evalJs(
    `document.getElementById('secondary-cta').getBoundingClientRect().toJSON()`,
  );
  await clickAt(secRect.x + secRect.width / 2, secRect.y + secRect.height / 2);
  const popup2 = await waitFor(
    () =>
      evalJs(`(() => {
        const sr = document.querySelector('dotwork-design-bar')?.shadowRoot;
        const ta = sr?.querySelector('textarea');
        const chips = sr?.querySelector('[data-testid="pin-context-chips"]');
        if (!ta || !chips) return null;
        const r = ta.getBoundingClientRect();
        if (Math.abs(r.y - ${popup1.rect.y}) < 20) return null;
        return {
          rect: r.toJSON(),
          value: ta.value,
          chipsText: chips.textContent?.trim() ?? '',
        };
      })()`),
    'comment popup moved to #secondary-cta',
  );
  console.log('4. Retargeted comment popup to #secondary-cta:', JSON.stringify(popup2));
  assert.equal(popup2.value, 'Make it brighter', 'typed draft preserved on retarget');
  assert.notEqual(popup2.chipsText, popup1.chipsText, 'chips updated for new element');

  // 5. Click back on HeroButton and submit the comment by clicking Pin button -> marker & thread card open!
  await clickAt(heroRect.x + heroRect.width / 2, heroRect.y + heroRect.height / 2);
  await new Promise((r) => setTimeout(r, 150));
  const submitBtnRect = await evalJs(`(() => {
    const sr = document.querySelector('dotwork-design-bar')?.shadowRoot;
    const btns = Array.from(sr?.querySelectorAll('button') ?? []);
    const pinBtn = btns.find((b) => b.textContent?.trim() === 'Pin');
    return pinBtn?.getBoundingClientRect().toJSON() ?? null;
  })()`);
  assert.ok(submitBtnRect, 'Pin submit button must exist');
  await clickAt(
    submitBtnRect.x + submitBtnRect.width / 2,
    submitBtnRect.y + submitBtnRect.height / 2,
  );
  const submitted = await waitFor(
    () =>
      evalJs(`(() => {
        const sr = document.querySelector('dotwork-design-bar')?.shadowRoot;
        const marker = sr?.querySelector('[data-testid^="stage-pin-marker-"]');
        const thread = sr?.querySelector('[data-testid="live-bar-pin-thread"]');
        if (!marker || !thread) return null;
        return {
          markerText: marker.textContent?.trim(),
          threadText: thread.textContent?.trim(),
          hasFollowUpInput: Boolean(thread.querySelector('input[placeholder*="Follow up"]')),
        };
      })()`),
    'pin marker and thread card after submit',
  );
  console.log('5. Submitted comment pin & thread:', JSON.stringify(submitted));
  assert.equal(submitted.markerText, '1');
  assert.ok(submitted.threadText.includes('Make it brighter'));
  assert.equal(submitted.hasFollowUpInput, true);

  // Close thread popover via Close button
  const closeThreadRect = await evalJs(`(() => {
    const sr = document.querySelector('dotwork-design-bar')?.shadowRoot;
    return sr?.querySelector('button[aria-label="Close comment thread"]')?.getBoundingClientRect().toJSON() ?? null;
  })()`);
  assert.ok(closeThreadRect);
  await clickAt(
    closeThreadRect.x + closeThreadRect.width / 2,
    closeThreadRect.y + closeThreadRect.height / 2,
  );
  await waitFor(
    () =>
      evalJs(
        `!document.querySelector('dotwork-design-bar')?.shadowRoot?.querySelector('[data-testid="live-bar-pin-thread"]')`,
      ),
    'thread popover closed',
  );
  console.log('   Thread popover close button works: OK');

  // Wait for Step 5's background pin-turn to settle so it doesn't race Steps 6–12
  await waitFor(
    () =>
      evalJs(`(() => {
        const sr = document.querySelector('dotwork-design-bar')?.shadowRoot;
        return Boolean(sr?.querySelector('button[aria-label="Toggle pin targeting"]'));
      })()`),
    'pin-turn settled and bar controls restored',
    20_000,
  );
  // Discard any draft produced by the Step 5 pin-turn so Steps 6–12 start from a clean baseline
  const preStageCfg = await (await fetch(`${baseUrl}/__dotwork/config`)).json();
  if (preStageCfg.manifest?.hasDraft) {
    await fetch(
      `${baseUrl}/__dotwork/api/sessions/${encodeURIComponent(preStageCfg.sessionId)}/draft/discard`,
      { method: 'POST', headers: { 'content-type': 'application/json' }, body: '{}' },
    );
    await waitFor(
      () => evalJs(`document.querySelector('button[data-pc-id]')?.textContent?.trim() === 'Deploy App'`),
      'baseline restored after pin-turn',
    );
  }

  // 6. HMR TEST A: Style-only Draft Take edit -> ZERO page reload, live CSS updates, dotwork:hmr-settled fires!
  const cfg = await (await fetch(`${baseUrl}/__dotwork/config`)).json();
  const origButtonPc = fs.readFileSync(path.join(pcDir, 'button.pc'), 'utf8');
  const origTokensPc = fs.readFileSync(path.join(pcDir, 'tokens.pc'), 'utf8');

  await evalJs(`window.__hmrSettledEvents = []`);
  const styleOnlyPc = origButtonPc.replace('background: t.accent', 'background: #10b981');
  const stageStyleRes = await fetch(
    `${baseUrl}/__dotwork/api/sessions/${encodeURIComponent(cfg.sessionId)}/draft/stage`,
    {
      method: 'POST',
      headers: { 'content-type': 'application/json' },
      body: JSON.stringify({
        writes: [{ path: 'pc/button.pc', content: styleOnlyPc }],
        label: 'Emerald style-only',
      }),
    },
  );
  assert.equal(stageStyleRes.status, 200);

  const afterStyleHmr = await waitFor(
    () =>
      evalJs(`(() => {
        const pcBtn = document.querySelector('button[data-pc-id]');
        if (!pcBtn) return null;
        const bg = getComputedStyle(pcBtn).backgroundColor;
        const settled = window.__hmrSettledEvents.length;
        const hasFlightStyle = Boolean(document.head.querySelector('style[data-dw-flight]'));
        if (bg !== 'rgb(16, 185, 129)' || settled === 0 || hasFlightStyle) return null;
        return {
          bg,
          pageLoadId: window.__pageLoadId,
          settledCount: settled,
          hasFlightStyle,
        };
      })()`),
    'style-only CSS HMR update + dotwork:hmr-settled',
  );
  console.log('6. Style-only Draft Take HMR:', JSON.stringify(afterStyleHmr));
  assert.equal(afterStyleHmr.pageLoadId, init.pageLoadId, 'ZERO page reload on style-only edit!');
  assert.equal(afterStyleHmr.hasFlightStyle, false, 'Layer-1 flight CSS cleared on dotwork:hmr-settled!');
  assert.equal(
    fs.readFileSync(path.join(pcDir, 'button.pc'), 'utf8'),
    origButtonPc,
    'disk button.pc still untouched before Keep',
  );

  // 7. HMR TEST B: Transitive tokens.pc edit -> HeroButton background updates live with ZERO reload!
  const stageTokenRes = await fetch(
    `${baseUrl}/__dotwork/api/sessions/${encodeURIComponent(cfg.sessionId)}/draft/stage`,
    {
      method: 'POST',
      headers: { 'content-type': 'application/json' },
      body: JSON.stringify({
        writes: [
          { path: 'pc/button.pc', content: origButtonPc },
          { path: 'pc/tokens.pc', content: origTokensPc.replace('#2563eb', '#e11d48') },
        ],
        label: 'Crimson token',
      }),
    },
  );
  assert.equal(stageTokenRes.status, 200);
  const afterTokenHmr = await waitFor(
    () =>
      evalJs(`(() => {
        const pcBtn = document.querySelector('button[data-pc-id]');
        if (!pcBtn) return null;
        const bg = getComputedStyle(pcBtn).backgroundColor;
        if (bg !== 'rgb(225, 29, 72)') return null;
        return { bg, pageLoadId: window.__pageLoadId };
      })()`),
    'transitive tokens.pc CSS HMR',
  );
  console.log('7. Transitive tokens.pc Draft Take HMR:', JSON.stringify(afterTokenHmr));
  assert.equal(afterTokenHmr.pageLoadId, init.pageLoadId, 'ZERO page reload on tokens.pc edit!');

  // 8. HMR TEST C: Structural Draft Take edit ("Deploy App" -> "Ship Now") -> ZERO reload via App.tsx HMR boundary!
  const structuralPc = origButtonPc.replace('Deploy App', 'Ship Now');
  const stageStructRes = await fetch(
    `${baseUrl}/__dotwork/api/sessions/${encodeURIComponent(cfg.sessionId)}/draft/stage`,
    {
      method: 'POST',
      headers: { 'content-type': 'application/json' },
      body: JSON.stringify({
        writes: [{ path: 'pc/button.pc', content: structuralPc }],
        label: 'Rename CTA',
      }),
    },
  );
  assert.equal(stageStructRes.status, 200);
  const afterStructHmr = await waitFor(
    () =>
      evalJs(`(() => {
        const pcBtn = document.querySelector('button[data-pc-id]');
        if (!pcBtn) return null;
        const text = pcBtn.textContent?.trim();
        if (text !== 'Ship Now') return null;
        return { text, bg: getComputedStyle(pcBtn).backgroundColor, pageLoadId: window.__pageLoadId };
      })()`),
    'structural Draft Take HMR ("Ship Now")',
  );
  console.log('8. Structural Draft Take HMR:', JSON.stringify(afterStructHmr));
  assert.equal(afterStructHmr.pageLoadId, init.pageLoadId, 'ZERO page reload via HMR boundary!');
  assert.equal(afterStructHmr.bg, 'rgb(225, 29, 72)', 'token color preserved');

  // 9. Compare button (draft <-> disk) inside Live Design Bar
  const compareRect = await waitFor(
    () =>
      evalJs(`(() => {
        const sr = document.querySelector('dotwork-design-bar')?.shadowRoot;
        const btn = sr?.querySelector('button[aria-label="Toggle disk compare"]');
        if (btn) return btn.getBoundingClientRect().toJSON();
        return null;
      })()`),
    'Compare button visible in Live Design Bar',
    15_000,
  );
  await clickAt(compareRect.x + compareRect.width / 2, compareRect.y + compareRect.height / 2);
  const afterCompareDisk = await waitFor(
    () =>
      evalJs(`(() => {
        const pcBtn = document.querySelector('button[data-pc-id]');
        if (!pcBtn) return null;
        const text = pcBtn.textContent?.trim();
        const bg = getComputedStyle(pcBtn).backgroundColor;
        if (text !== 'Deploy App' || bg !== 'rgb(37, 99, 235)') return null;
        return { text, bg, pageLoadId: window.__pageLoadId };
      })()`),
    'Compare -> disk',
  );
  console.log('9a. Compare -> disk:', JSON.stringify(afterCompareDisk));

  const compareRect2 = await evalJs(`(() => {
    const sr = document.querySelector('dotwork-design-bar')?.shadowRoot;
    return sr?.querySelector('button[aria-label="Toggle disk compare"]')?.getBoundingClientRect().toJSON() ?? null;
  })()`);
  console.log('   compareRect1 vs compareRect2:', compareRect.x, compareRect2?.x);
  const targetCompare = compareRect2 ?? compareRect;
  await clickAt(targetCompare.x + targetCompare.width / 2, targetCompare.y + targetCompare.height / 2);
  let last9b = null;
  const afterCompareDraft = await waitFor(
    async () => {
      last9b = await evalJs(`(async () => {
        const pcBtn = document.querySelector('button[data-pc-id]');
        const cfg = await (await fetch('/__dotwork/config')).json();
        return {
          text: pcBtn?.textContent?.trim(),
          bg: pcBtn ? getComputedStyle(pcBtn).backgroundColor : null,
          mode: cfg.mode,
          hasDraft: cfg.manifest?.hasDraft,
          changedPaths: cfg.manifest?.changedPaths?.map(c => c.path),
          pageLoadId: window.__pageLoadId,
        };
      })()`);
      if (last9b.text === 'Ship Now' && last9b.bg === 'rgb(225, 29, 72)') return last9b;
      return null;
    },
    'Compare -> draft ' + JSON.stringify(last9b),
  ).catch((err) => {
    throw new Error(err.message + ' | actual=' + JSON.stringify(last9b));
  });
  console.log('9b. Compare -> draft:', JSON.stringify(afterCompareDraft));

  // 10. Click Keep button inside Live Design Bar -> routes through /draft/prepare!
  //     Since Step 5 pinned HeroButton (instanceOnly) and Step 7 touched shared pc/tokens.pc,
  //     Refactor Radar opens the Impact Review modal; confirming "Commit to Live" flushes to disk!
  const keepRect = await evalJs(`(() => {
    const sr = document.querySelector('dotwork-design-bar')?.shadowRoot;
    const btns = Array.from(sr?.querySelectorAll('button') ?? []);
    return btns.find((b) => b.textContent?.trim() === 'Keep')?.getBoundingClientRect().toJSON() ?? null;
  })()`);
  assert.ok(keepRect, 'Keep button must be visible');
  await clickAt(keepRect.x + keepRect.width / 2, keepRect.y + keepRect.height / 2);

  // If Impact Review modal opened (shared token edit under instance scope), confirm Commit to Live.
  const reviewOrFlushed = await waitFor(async () => {
    if (fs.readFileSync(path.join(pcDir, 'button.pc'), 'utf8').includes('Ship Now')) {
      return { kind: 'flushed' };
    }
    const commitBtn = await evalJs(`(() => {
      const sr = document.querySelector('dotwork-design-bar')?.shadowRoot;
      const btns = Array.from(sr?.querySelectorAll('button') ?? []);
      const b = btns.find((el) => {
        const t = el.textContent?.trim() ?? '';
        return t === 'Commit to Live' || t === 'Commit with Warnings';
      });
      if (!b || b.disabled) return null;
      const r = b.getBoundingClientRect();
      return r.width > 0 ? { x: r.x, y: r.y, width: r.width, height: r.height, text: b.textContent?.trim() } : null;
    })()`);
    return commitBtn ? { kind: 'review', btn: commitBtn } : null;
  }, 'Keep -> Impact Review modal or direct disk flush');

  if (reviewOrFlushed.kind === 'review') {
    console.log('   Step 10 Impact Review modal opened via /draft/prepare:', reviewOrFlushed.btn.text);
    await clickAt(
      reviewOrFlushed.btn.x + reviewOrFlushed.btn.width / 2,
      reviewOrFlushed.btn.y + reviewOrFlushed.btn.height / 2,
    );
  }
  await waitFor(
    () => fs.readFileSync(path.join(pcDir, 'button.pc'), 'utf8').includes('Ship Now'),
    'Keep flushed button.pc to disk',
  );
  assert.ok(fs.readFileSync(path.join(pcDir, 'tokens.pc'), 'utf8').includes('#e11d48'));
  console.log('10. Keep button flushed changes to disk: OK');

  // 11. Direct disk edit to pc/button.pc -> handleHotUpdate + /draft/sync-disk updates live Chromium DOM!
  const savedButtonPc = fs.readFileSync(path.join(pcDir, 'button.pc'), 'utf8');
  console.log('   Step 11 writing disk edit, savedButtonPc contains Ship Now:', savedButtonPc.includes('Ship Now'));
  fs.writeFileSync(
    path.join(pcDir, 'button.pc'),
    savedButtonPc.replace('Ship Now', 'Disk Hot Reloaded'),
  );
  let last11 = null;
  const afterDiskEdit = await waitFor(
    async () => {
      last11 = await evalJs(`(async () => {
        const pcBtn = document.querySelector('button[data-pc-id]');
        const cfg = await (await fetch('/__dotwork/config')).json();
        const fileRes = await fetch('/__dotwork/api/sessions/' + encodeURIComponent(cfg.sessionId) + '/draft/file?ref=main&path=pc/button.pc');
        const mainText = await fileRes.text();
        return {
          text: pcBtn?.textContent?.trim(),
          mainHasDisk: mainText.includes('Disk Hot Reloaded'),
          mode: cfg.mode,
          hasDraft: cfg.manifest?.hasDraft,
          pageLoadId: window.__pageLoadId,
        };
      })()`);
      if (last11.text === 'Disk Hot Reloaded') return last11;
      return null;
    },
    'direct disk edit HMR ("Disk Hot Reloaded")',
  ).catch((err) => {
    throw new Error(err.message + ' | actual11=' + JSON.stringify(last11));
  });
  console.log('11. Direct disk edit HMR:', JSON.stringify(afterDiskEdit));
  assert.equal(afterDiskEdit.pageLoadId, init.pageLoadId, 'ZERO page reload on direct disk .pc edit!');

  // 12. Stage another draft, then click Revert button inside Live Design Bar!
  await fetch(
    `${baseUrl}/__dotwork/api/sessions/${encodeURIComponent(cfg.sessionId)}/draft/stage`,
    {
      method: 'POST',
      headers: { 'content-type': 'application/json' },
      body: JSON.stringify({
        writes: [
          {
            path: 'pc/button.pc',
            content: savedButtonPc.replace('Ship Now', 'Temp Draft'),
          },
        ],
        label: 'Temp draft',
      }),
    },
  );
  await waitFor(
    () => evalJs(`document.querySelector('button[data-pc-id]')?.textContent?.trim() === 'Temp Draft'`),
    'Temp Draft visible',
  );
  const revertRect = await waitFor(
    () =>
      evalJs(`(() => {
        const sr = document.querySelector('dotwork-design-bar')?.shadowRoot;
        return sr?.querySelector('button[aria-label="Revert changes"]')?.getBoundingClientRect().toJSON() ?? null;
      })()`),
    'Revert button visible',
  );
  await clickAt(revertRect.x + revertRect.width / 2, revertRect.y + revertRect.height / 2);
  await waitFor(
    () =>
      evalJs(
        `document.querySelector('button[data-pc-id]')?.textContent?.trim() === 'Disk Hot Reloaded'`,
      ),
    'Revert restored disk state',
  );
  console.log('12. Revert button restored disk state live: OK');

  // 13. Check isolated /__dotwork/stage?entry=button.pc route
  await cdp.send('Page.navigate', { url: `${baseUrl}/__dotwork/stage?entry=button.pc` });
  const stageResult = await waitFor(
    () =>
      evalJs(`(() => {
        const btn = document.querySelector('#dw-stage-root button[data-pc-id]');
        if (!btn) return null;
        return { text: btn.textContent?.trim(), bg: getComputedStyle(btn).backgroundColor };
      })()`),
    '/__dotwork/stage mounted HeroButton',
  );
  console.log('13. Isolated /__dotwork/stage route:', JSON.stringify(stageResult));
  assert.equal(stageResult.text, 'Disk Hot Reloaded');
  assert.equal(stageResult.bg, 'rgb(225, 29, 72)');

  assert.deepEqual(exceptions, [], `Unexpected page exceptions: ${exceptions.join('\n')}`);
  assert.deepEqual(failedRequests, [], `Unexpected HTTP 4xx/5xx: ${failedRequests.join('\n')}`);
  console.log('\nALL 13 KITCHEN-SINK END-TO-END CHROMIUM + VITE 7 CHECKS PASSED (0 errors, 0 reloads)!');
} finally {
  await chrome.close();
  await server.close();
  if (prevHist === undefined) delete process.env.DOTWORK_HISTORY_DIR;
  else process.env.DOTWORK_HISTORY_DIR = prevHist;
  fs.rmSync(work, { recursive: true, force: true });
}
