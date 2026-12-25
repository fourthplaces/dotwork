import assert from 'node:assert/strict';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import test from 'node:test';
import {
  DraftOverlayController,
  resolveProjectRoot,
  stampJsxSourceAttributes,
  type OverlayUpdateEvent,
} from '../src/index.ts';

test('stampJsxSourceAttributes stamps hand-written JSX tags and preserves existing provenance', () => {
  const input = [
    'export function Checkout() {',
    '  return (',
    '    <div className="wrap">',
    '      <button onClick={() => {}} disabled>Pay</button>',
    '      <span data-pc-id="kit/badge.pc#n1">Badge</span>',
    '    </div>',
    '  );',
    '}',
  ].join('\n');

  const out = stampJsxSourceAttributes(input, 'src/Checkout.tsx');
  assert.match(out, /<div className="wrap" data-dw-src="src\/Checkout\.tsx:3">/);
  assert.match(out, /<button onClick=\{\(\) => \{\}\} disabled data-dw-src="src\/Checkout\.tsx:4">/);
  assert.ok(
    !out.includes('data-pc-id="kit/badge.pc#n1" data-dw-src'),
    'must not double-stamp elements that already carry data-pc-id',
  );
});

test('stampJsxSourceAttributes AST mode ignores TS generics, comments, template strings, and PascalCase components', () => {
  const input = [
    'import { useState } from "react";',
    '/* <div>comment tag</div> */',
    'const tpl = `<span>template literal</span>`;',
    'export function Form() {',
    '  const [val, setVal] = useState<string>("");',
    '  const map = new Map<string, number>();',
    '  return (',
    '    <CustomCard>',
    '      <input value={val} />',
    '    </CustomCard>',
    '  );',
    '}',
  ].join('\n');

  const out = stampJsxSourceAttributes(input, 'src/Form.tsx');
  assert.ok(out.includes('/* <div>comment tag</div> */'), 'must not corrupt block comments');
  assert.ok(out.includes('const tpl = `<span>template literal</span>`;'), 'must not corrupt template strings');
  assert.ok(out.includes('useState<string>("")'), 'must not corrupt TS generics');
  assert.ok(out.includes('Map<string, number>()'), 'must not corrupt multi-arg TS generics');
  assert.ok(out.includes('<CustomCard>'), 'must not stamp PascalCase components');
  assert.ok(out.includes('<input value={val}  data-dw-src="src/Form.tsx:9"/>') || out.includes('<input value={val} data-dw-src="src/Form.tsx:9"/>') || out.includes('data-dw-src="src/Form.tsx:9"'), `must stamp self-closing <input />:\n${out}`);
});

test('resolveProjectRoot auto-detects nested design/*.dotproj like Mothership', () => {
  const tmp = fs.mkdtempSync(path.join(os.tmpdir(), 'dw_bundler_root_'));
  try {
    const dotproj = path.join(tmp, 'design', 'app.dotproj');
    const appDir = path.join(tmp, 'apps', 'desktop');
    fs.mkdirSync(dotproj, { recursive: true });
    fs.mkdirSync(appDir, { recursive: true });

    const detected = resolveProjectRoot(appDir);
    assert.equal(detected, dotproj);
  } finally {
    fs.rmSync(tmp, { recursive: true, force: true });
  }
});

test('DraftOverlayController resolves direct .pc and Mothership-style .pc.tsx / .pc.css paths', () => {
  const tmp = fs.mkdtempSync(path.join(os.tmpdir(), 'dw_overlay_paths_'));
  try {
    const pcDir = path.join(tmp, 'pc');
    fs.mkdirSync(path.join(pcDir, 'kit'), { recursive: true });
    const ctrl = new DraftOverlayController({
      daemon: {
        endpoint: 'http://127.0.0.1:1',
        sessionId: 's1',
        projectRoot: tmp,
        repoRoot: tmp,
        spawned: false,
        async close() {},
      },
    });

    assert.deepEqual(ctrl.resolvePcTarget(path.join(pcDir, 'kit/button.pc')), {
      pcRel: 'kit/button.pc',
      kind: 'tsx',
    });
    assert.deepEqual(ctrl.resolvePcTarget(path.join(pcDir, 'kit/button.pc.tsx')), {
      pcRel: 'kit/button.pc',
      kind: 'tsx',
    });
    assert.deepEqual(ctrl.resolvePcTarget(path.join(pcDir, 'kit/button.pc.css')), {
      pcRel: 'kit/button.pc',
      kind: 'css',
    });
    assert.equal(ctrl.resolvePcTarget(path.join(tmp, 'src/App.tsx')), null);
  } finally {
    fs.rmSync(tmp, { recursive: true, force: true });
  }
});

test('DraftOverlayController reconciles manifest and notifies listeners on SSE resync_required', async () => {
  const tmp = fs.mkdtempSync(path.join(os.tmpdir(), 'dw_overlay_resync_'));
  const origFetch = globalThis.fetch;
  let manifestCalls = 0;
  try {
    const encoder = new TextEncoder();
    globalThis.fetch = (async (input: string | URL | Request) => {
      const url = typeof input === 'string' ? input : input instanceof URL ? input.toString() : input.url;
      if (url.includes('/draft/manifest')) {
        manifestCalls += 1;
        return new Response(
          JSON.stringify({
            ok: true,
            refName: 'take/live-bar/default',
            hasDraft: true,
            draftTreeSha256: `sha-v${manifestCalls}`,
            mainTreeSha256: 'sha-main',
            changedPaths: [{ path: 'pc/hero.pc', changeKind: 'modified' }],
            pcFiles: ['hero.pc'],
          }),
          { status: 200, headers: { 'content-type': 'application/json' } },
        );
      }
      if (url.includes('/events')) {
        const stream = new ReadableStream({
          start(controller) {
            controller.enqueue(encoder.encode('event: ready\ndata: {"ok":true}\n\n'));
            controller.enqueue(
              encoder.encode('event: resync_required\ndata: {"eventType":"resync_required","rev":2}\n\n'),
            );
            // Keep open briefly so controller processes the frame before close
            setTimeout(() => controller.close(), 60);
          },
        });
        return new Response(stream, {
          status: 200,
          headers: { 'content-type': 'text/event-stream' },
        });
      }
      return new Response('not found', { status: 404 });
    }) as typeof fetch;

    const ctrl = new DraftOverlayController({
      daemon: {
        endpoint: 'http://127.0.0.1:1',
        sessionId: 's-resync',
        projectRoot: tmp,
        repoRoot: tmp,
        spawned: false,
        async close() {},
      },
    });

    await ctrl.refreshManifest();
    const events: Array<{ kind: string; treeSha256: string | null; changedPaths: string[] }> = [];
    ctrl.onUpdate((ev) => {
      events.push({ kind: ev.kind, treeSha256: ev.treeSha256, changedPaths: ev.changedPaths });
    });

    ctrl.startEventStream();
    await new Promise((r) => setTimeout(r, 120));
    ctrl.stopEventStream();

    assert.ok(manifestCalls >= 2, `expected manifest refresh on resync_required, got ${manifestCalls}`);
    assert.ok(
      events.some((e) => e.kind === 'draft_updated' && e.changedPaths.includes('pc/hero.pc')),
      `expected draft_updated notification after resync_required, got ${JSON.stringify(events)}`,
    );
  } finally {
    globalThis.fetch = origFetch;
    fs.rmSync(tmp, { recursive: true, force: true });
  }
});

test('DraftOverlayController reads custom [paperclip] dirs from dotwork.toml', () => {
  const tmp = fs.mkdtempSync(path.join(os.tmpdir(), 'dotwork-toml-dirs-'));
  try {
    const uiDir = path.join(tmp, 'src/design');
    const sharedDir = path.join(tmp, 'packages/tokens');
    fs.mkdirSync(uiDir, { recursive: true });
    fs.mkdirSync(sharedDir, { recursive: true });
    fs.writeFileSync(
      path.join(tmp, 'dotwork.toml'),
      '[paperclip]\ndirs = ["src/design", "packages/tokens"]\n',
      'utf8',
    );
    fs.writeFileSync(path.join(uiDir, 'card.pc'), 'target html\npublic component Card { render div {} }\n', 'utf8');
    fs.writeFileSync(path.join(uiDir, 'widget.pc'), 'target html\npublic component WidgetA { render div {} }\n', 'utf8');
    fs.writeFileSync(path.join(sharedDir, 'theme.pc'), 'target html\ntoken accent #ff5500\n', 'utf8');
    fs.writeFileSync(path.join(sharedDir, 'widget.pc'), 'target html\npublic component WidgetB { render div {} }\n', 'utf8');

    const ctrl = new DraftOverlayController({
      daemon: {
        endpoint: 'http://127.0.0.1:1',
        sessionId: 's-toml',
        projectRoot: tmp,
        repoRoot: tmp,
        spawned: false,
        async close() {},
      },
    });

    assert.equal(ctrl.pcDirs.length, 2);
    // M26 (`P1-13`): Multi-dir workspaces use canonical project-relative `pcRel` matching the
    // daemon so identically named files across sibling directories never collide.
    assert.deepEqual(ctrl.resolvePcTarget(path.join(uiDir, 'card.pc.tsx')), {
      pcRel: 'src/design/card.pc',
      kind: 'tsx',
    });
    assert.deepEqual(ctrl.resolvePcTarget(path.join(sharedDir, 'theme.pc.css')), {
      pcRel: 'packages/tokens/theme.pc',
      kind: 'css',
    });
    assert.deepEqual(ctrl.resolvePcTarget(path.join(uiDir, 'widget.pc')), {
      pcRel: 'src/design/widget.pc',
      kind: 'tsx',
    });
    assert.deepEqual(ctrl.resolvePcTarget(path.join(sharedDir, 'widget.pc')), {
      pcRel: 'packages/tokens/widget.pc',
      kind: 'tsx',
    });
    assert.equal(ctrl.resolvePcTarget(path.join(tmp, 'outside/other.pc')), null);
  } finally {
    fs.rmSync(tmp, { recursive: true, force: true });
  }
});

test('M19 P1-10: DraftOverlayController filters foreign-Take SSE events and preserves explicit disk compare mode', async () => {
  const tmp = fs.mkdtempSync(path.join(os.tmpdir(), 'dotwork-sse-iso-'));
  const origFetch = globalThis.fetch;
  try {
    const encoder = new TextEncoder();
    const sseBody = [
      `data: ${JSON.stringify({ eventType: 'live_draft_updated', payload: { refName: 'take/other', changedPaths: ['pc/hero.pc'], liveCssPatch: { 'hero.pc': '.a{color:red}' } } })}\n\n`,
      `data: ${JSON.stringify({ eventType: 'live_draft_saved', payload: { refName: 'take/other', changedPaths: ['pc/hero.pc'] } })}\n\n`,
      `data: ${JSON.stringify({ eventType: 'live_draft_discarded', payload: { refName: 'take/other', changedPaths: ['pc/hero.pc'] } })}\n\n`,
      `data: ${JSON.stringify({ eventType: 'live_draft_updated', payload: { refName: 'take/active', changedPaths: ['pc/hero.pc'], liveCssPatch: { 'hero.pc': '.b{color:blue}' } } })}\n\n`,
    ].join('');

    let sseCalls = 0;
    globalThis.fetch = (async (input: string | URL | Request) => {
      const url = String(input);
      if (url.includes('/events')) {
        sseCalls += 1;
        if (sseCalls > 1) {
          return new Promise(() => {}) as unknown as Response;
        }
        const stream = new ReadableStream({
          start(controller) {
            controller.enqueue(encoder.encode(sseBody));
            controller.close();
          },
        });
        return new Response(stream, {
          status: 200,
          headers: { 'content-type': 'text/event-stream' },
        });
      }
      if (url.includes('/draft/manifest')) {
        return new Response(
          JSON.stringify({
            sessionId: 's-iso',
            refName: 'take/active',
            hasDraft: true,
            unsavedBeats: 1,
            mainBeatId: 'b-1',
            mainTreeSha256: 'main-sha',
            draftBeatId: 'b-2',
            draftTreeSha256: 'draft-sha',
            changedPaths: [{ path: 'pc/hero.pc', changeKind: 'modified', sha256: 's1' }],
            pcFiles: ['hero.pc'],
            designerReady: true,
            designerProvider: 'mock',
            designerModel: 'mock',
          }),
          { status: 200, headers: { 'content-type': 'application/json' } },
        );
      }
      return new Response('{}', { status: 404 });
    }) as typeof fetch;

    const ctrl = new DraftOverlayController({
      refName: 'take/active',
      daemon: {
        endpoint: 'http://127.0.0.1:1',
        sessionId: 's-iso',
        projectRoot: tmp,
        repoRoot: tmp,
        spawned: false,
        async close() {},
      },
    });
    const events: Array<{ kind: string; mode: string; refName?: string; liveCssPatch?: Record<string, string> }> = [];
    ctrl.onUpdate((ev) => events.push(ev));
    await ctrl.setCompareMode('disk');
    events.length = 0;

    ctrl.startEventStream();
    await new Promise((r) => setTimeout(r, 120));
    ctrl.stopEventStream();

    assert.equal(ctrl.getMode(), 'disk', 'Foreign and matching SSE updates must never flip explicit disk compare mode');
    assert.equal(events.length, 1, `Only the matching-ref event should notify, got ${JSON.stringify(events)}`);
    assert.equal(events[0]?.refName, 'take/active');
    assert.equal(events[0]?.mode, 'disk');
    assert.equal(events[0]?.liveCssPatch, undefined, 'Disk mode must suppress flight CSS patches');
  } finally {
    globalThis.fetch = origFetch;
    fs.rmSync(tmp, { recursive: true, force: true });
  }
});

test('M20 P2-5 & P2-7: refreshManifest ignores stale out-of-order responses and readOverlaidFile marks staged removals explicitly', async () => {
  const tmp = fs.mkdtempSync(path.join(os.tmpdir(), 'dotwork-m20-overlay-'));
  const origFetch = globalThis.fetch;
  try {
    let releaseFirst!: () => void;
    const firstGate = new Promise<void>((r) => {
      releaseFirst = r;
    });
    let manifestCall = 0;
    globalThis.fetch = (async (input: string | URL | Request) => {
      const url = String(input);
      if (url.includes('/draft/manifest')) {
        manifestCall += 1;
        const idx = manifestCall;
        if (idx === 1) {
          await firstGate;
          return new Response(
            JSON.stringify({
              sessionId: 's-m20',
              refName: 'take/active',
              hasDraft: true,
              unsavedBeats: 1,
              mainBeatId: 'b-1',
              mainTreeSha256: 'main-old',
              draftBeatId: 'b-2',
              draftTreeSha256: 'older-sha',
              changedPaths: [],
              pcFiles: [],
              designerReady: true,
              designerProvider: 'mock',
              designerModel: 'mock',
            }),
            { status: 200, headers: { 'content-type': 'application/json' } },
          );
        }
        return new Response(
          JSON.stringify({
            sessionId: 's-m20',
            refName: 'take/active',
            hasDraft: true,
            unsavedBeats: 2,
            mainBeatId: 'b-1',
            mainTreeSha256: 'main-new',
            draftBeatId: 'b-3',
            draftTreeSha256: 'newer-sha',
            changedPaths: [{ path: 'code/src/removed.ts', changeKind: 'removed', sha256: '' }],
            pcFiles: [],
            designerReady: true,
            designerProvider: 'mock',
            designerModel: 'mock',
          }),
          { status: 200, headers: { 'content-type': 'application/json' } },
        );
      }
      return new Response('not found', { status: 404 });
    }) as typeof fetch;

    const ctrl = new DraftOverlayController({
      refName: 'take/active',
      daemon: {
        endpoint: 'http://127.0.0.1:1',
        sessionId: 's-m20',
        projectRoot: tmp,
        repoRoot: tmp,
        spawned: false,
        async close() {},
      },
    });

    const p1 = ctrl.refreshManifest();
    const p2 = ctrl.refreshManifest();
    await p2;
    releaseFirst();
    await p1;

    assert.equal(
      ctrl.getManifest()?.draftTreeSha256,
      'newer-sha',
      'P2-5: Older overlapping manifest response must NEVER overwrite newer manifest!',
    );

    const removedRes = await ctrl.readOverlaidFile('code/src/removed.ts');
    assert.deepEqual(
      removedRes,
      { kind: 'removed' },
      'P2-7: Staged host deletion must return explicit removed marker instead of null!',
    );
  } finally {
    globalThis.fetch = origFetch;
    fs.rmSync(tmp, { recursive: true, force: true });
  }
});

test('M23 (P1.8): overlay compilePc fences cache storage by returned (refName, treeSha256)', async () => {
  const tmp = fs.mkdtempSync(path.join(os.tmpdir(), 'dw_bc_m23_'));
  const origFetch = globalThis.fetch;
  let compileCalls = 0;
  try {
    globalThis.fetch = (async (input: string | URL) => {
      const url = String(input);
      if (url.includes('/draft/manifest')) {
        return new Response(
          JSON.stringify({
            sessionId: 's-m23',
            refName: 'take/active',
            hasDraft: true,
            unsavedBeats: 1,
            mainBeatId: 'b-0',
            mainTreeSha256: 'main-0',
            draftBeatId: 'b-1',
            draftTreeSha256: 'tree-A',
            changedPaths: [],
            pcFiles: ['button.pc'],
            designerReady: true,
            designerProvider: 'mock',
            designerModel: 'mock',
          }),
          { status: 200, headers: { 'content-type': 'application/json' } },
        );
      }
      if (url.includes('/draft/compile-pc')) {
        compileCalls += 1;
        // First response simulates a race where daemon already moved to `tree-B` mid-flight!
        const returnedTree = compileCalls === 1 ? 'tree-B' : 'tree-A';
        return new Response(
          JSON.stringify({
            ok: true,
            pcPath: 'button.pc',
            refName: 'take/active',
            treeSha256: returnedTree,
            tsx: `export const v = "${returnedTree}";`,
            css: `.btn { color: ${returnedTree === 'tree-B' ? 'blue' : 'red'}; }`,
          }),
          { status: 200, headers: { 'content-type': 'application/json' } },
        );
      }
      return new Response('not found', { status: 404 });
    }) as typeof fetch;

    const ctrl = new DraftOverlayController({
      refName: 'take/active',
      daemon: {
        endpoint: 'http://127.0.0.1:1',
        sessionId: 's-m23',
        projectRoot: tmp,
        repoRoot: tmp,
        spawned: false,
        async close() {},
      },
    });
    await ctrl.refreshManifest();
    const first = await ctrl.compilePc('button.pc');
    // P1.11: When the daemon returns `tree-B` while the manifest expects `tree-A`, `compilePc`
    // must NOT poison `tree-A`'s cache slot AND must NOT return mismatched `tree-B` bytes — it
    // refreshes the manifest and retries once against the fresh revision, returning `tree-A`!
    assert.equal(compileCalls, 2, 'P1.11: mismatched returned treeSha256 must retry against current revision');
    assert.equal(first.ok, true);
    assert.equal(first.treeSha256, 'tree-A');
    const second = await ctrl.compilePc('button.pc');
    assert.equal(compileCalls, 2, 'P1.11: matched retry result is cached cleanly under tree-A');
    assert.equal(second.treeSha256, 'tree-A');
  } finally {
    globalThis.fetch = origFetch;
    fs.rmSync(tmp, { recursive: true, force: true });
  }
});

test('M24 P1.11 + P1.7: compilePc fails closed on persistent revision mismatch and syncDiskPcFile surfaces HTTP errors', async () => {
  const tmp = fs.mkdtempSync(path.join(os.tmpdir(), 'dotwork-overlay-m24-'));
  const origFetch = globalThis.fetch;
  try {
    globalThis.fetch = (async (input: string | URL) => {
      const url = String(input);
      if (url.includes('/draft/manifest')) {
        return new Response(
          JSON.stringify({
            sessionId: 's-m24',
            refName: 'take/active',
            hasDraft: true,
            unsavedBeats: 1,
            mainBeatId: 'b-0',
            mainTreeSha256: 'main-0',
            draftBeatId: 'b-1',
            draftTreeSha256: 'tree-A',
            changedPaths: [],
            pcFiles: ['button.pc'],
            designerReady: true,
            designerProvider: 'mock',
            designerModel: 'mock',
          }),
          { status: 200, headers: { 'content-type': 'application/json' } },
        );
      }
      if (url.includes('/draft/compile-pc')) {
        // Always return fallback `main` when `take/active@tree-A` was requested!
        return new Response(
          JSON.stringify({
            ok: true,
            pcPath: 'button.pc',
            refName: 'main',
            treeSha256: 'main-0',
            tsx: 'export const v = "wrong-main";',
            css: '.btn { color: gray; }',
          }),
          { status: 200, headers: { 'content-type': 'application/json' } },
        );
      }
      if (url.includes('/draft/sync-disk')) {
        return new Response(JSON.stringify({ error: 'Active FieldLock on pc/button.pc' }), {
          status: 409,
          headers: { 'content-type': 'application/json' },
        });
      }
      return new Response('not found', { status: 404 });
    }) as typeof fetch;

    const ctrl = new DraftOverlayController({
      refName: 'take/active',
      daemon: {
        endpoint: 'http://127.0.0.1:1',
        sessionId: 's-m24',
        projectRoot: tmp,
        repoRoot: tmp,
        spawned: false,
        async close() {},
      },
    });
    await ctrl.refreshManifest();
    const res = await ctrl.compilePc('button.pc');
    assert.equal(res.ok, false, 'P1.11: persistent ref/tree mismatch must fail closed instead of serving wrong bytes');
    assert.match(res.error ?? '', /Revision changed during compile/);

    const syncRes = await ctrl.syncDiskPcFile('button.pc');
    assert.equal(syncRes.supported, true);
    assert.equal(syncRes.ingested, false);
    assert.match(syncRes.error ?? '', /Active FieldLock/);
  } finally {
    globalThis.fetch = origFetch;
    fs.rmSync(tmp, { recursive: true, force: true });
  }
});

test('M25 P1-15 + P1-16 + P2-4: compilePc retries on post-await staleness, fails closed on missing revision identity, and SSE reconciles on first connect', async () => {
  const tmp = fs.mkdtempSync(path.join(os.tmpdir(), 'dotwork-m25-overlay-'));
  const origFetch = globalThis.fetch;
  try {
    let manifestTree = 'tree-A';
    let compileCall = 0;
    let releaseFirstCompile!: () => void;
    const firstCompileGate = new Promise<void>((r) => {
      releaseFirstCompile = r;
    });

    globalThis.fetch = (async (input: string | URL) => {
      const url = String(input);
      if (url.includes('/draft/manifest')) {
        return new Response(
          JSON.stringify({
            sessionId: 's-m25',
            refName: 'take/live-bar/default',
            hasDraft: true,
            unsavedBeats: 1,
            mainBeatId: 'b-0',
            mainTreeSha256: 'main-0',
            draftBeatId: manifestTree === 'tree-A' ? 'b-1' : 'b-2',
            draftTreeSha256: manifestTree,
            changedPaths: [{ path: 'pc/card.pc', changeKind: 'modified' }],
            pcFiles: ['card.pc'],
            designerReady: true,
            designerProvider: 'mock',
            designerModel: 'mock',
          }),
          { status: 200, headers: { 'content-type': 'application/json' } },
        );
      }
      if (url.includes('/draft/compile-pc')) {
        compileCall += 1;
        if (compileCall === 1) {
          // Return `tree-A`, but wait until manifest has already advanced to `tree-B` mid-flight!
          await firstCompileGate;
          return new Response(
            JSON.stringify({
              ok: true,
              pcPath: 'card.pc',
              refName: 'take/live-bar/default',
              treeSha256: 'tree-A',
              js: 'export const v = "A";',
            }),
            { status: 200, headers: { 'content-type': 'application/json' } },
          );
        }
        if (compileCall === 2) {
          return new Response(
            JSON.stringify({
              ok: true,
              pcPath: 'card.pc',
              refName: 'take/live-bar/default',
              treeSha256: 'tree-B',
              js: 'export const v = "B";',
            }),
            { status: 200, headers: { 'content-type': 'application/json' } },
          );
        }
        // Call #3 (P2-4): `ok: true` with missing `treeSha256` MUST fail closed!
        return new Response(
          JSON.stringify({
            ok: true,
            pcPath: 'card.pc',
            refName: 'take/live-bar/default',
            js: 'export const v = "unverified";',
          }),
          { status: 200, headers: { 'content-type': 'application/json' } },
        );
      }
      if (url.includes('/events')) {
        // Return an immediately-open SSE stream that never sends an event — initial connect must
        // still reconcile the edit that happened between boot `refreshManifest()` and SSE open!
        const stream = new ReadableStream({
          start() {
            // keep stream open until aborted
          },
        });
        return new Response(stream, {
          status: 200,
          headers: { 'content-type': 'text/event-stream' },
        });
      }
      return new Response(JSON.stringify({ ok: true }), { status: 200 });
    }) as typeof fetch;

    const ctrl = new DraftOverlayController({
      daemon: {
        endpoint: 'http://127.0.0.1:1',
        sessionId: 's-m25',
        projectRoot: tmp,
        repoRoot: tmp,
        spawned: false,
        close: async () => {},
      },
      refName: 'take/live-bar/default',
    });

    await ctrl.refreshManifest();
    assert.equal(ctrl.effectiveTreeSha(), 'tree-A');

    // Start compile for `tree-A`, advance live manifest to `tree-B` while compile #1 is in flight,
    // then release compile #1 -> P1-15 post-await recheck MUST detect staleness and retry for `tree-B`!
    const compilePromise = ctrl.compilePc('card.pc');
    await new Promise((r) => setTimeout(r, 15));
    manifestTree = 'tree-B';
    await ctrl.refreshManifest();
    assert.equal(ctrl.effectiveTreeSha(), 'tree-B');
    releaseFirstCompile();
    const res1 = await compilePromise;
    assert.equal(res1.ok, true);
    assert.equal(res1.treeSha256, 'tree-B', 'P1-15: must retry and return live tree-B, never stale tree-A');
    assert.equal(res1.js, 'export const v = "B";');

    // P2-4: `ok: true` missing `treeSha256` MUST fail closed!
    ctrl.clearCache();
    const resMissing = await ctrl.compilePc('card.pc');
    assert.equal(resMissing.ok, false, 'P2-4: compile result missing revision identity must fail closed');
    assert.match(resMissing.error ?? '', /revision identity/i);

    // P1-16: Advance server manifest to `tree-C` BEFORE calling `startEventStream()` -> first
    // SSE connection must reconcile immediately and emit `draft_updated` for `tree-C`!
    manifestTree = 'tree-C';
    const seenEvents: Array<{ treeSha256: string }> = [];
    ctrl.onUpdate((ev) => seenEvents.push({ treeSha256: ev.treeSha256 }));
    ctrl.startEventStream();
    await new Promise((r) => setTimeout(r, 40));
    ctrl.stopEventStream();
    assert.ok(
      seenEvents.some((e) => e.treeSha256 === 'tree-C'),
      `P1-16: first SSE connection must reconcile missed boot-window edit tree-C, got: ${JSON.stringify(seenEvents)}`,
    );
  } finally {
    globalThis.fetch = origFetch;
    fs.rmSync(tmp, { recursive: true, force: true });
  }
});

test('M26 P1-14 + P1-15 + P2-7: readOverlaidFile enforces revision headers & 5xx fail-closed, and watched ?take=B receives scoped SSE notifications', async () => {
  const tmp = fs.mkdtempSync(path.join(os.tmpdir(), 'dotwork-m26-overlay-'));
  const origFetch = globalThis.fetch;
  try {
    let manifestTree = 'tree-1';
    let altTree = 'alt-tree-1';
    let fileCall = 0;
    let sseController: ReadableStreamDefaultController<Uint8Array> | null = null;
    let sseReadyResolve!: () => void;
    const sseReady = new Promise<void>((r) => {
      sseReadyResolve = r;
    });
    const encoder = new TextEncoder();

    globalThis.fetch = (async (input: string | URL | Request) => {
      const url = String(input);
      if (url.includes('/draft/manifest')) {
        const isAlt = url.includes(encodeURIComponent('take/alt'));
        return new Response(
          JSON.stringify({
            sessionId: 's-m26',
            refName: isAlt ? 'take/alt' : 'take/live-bar/default',
            hasDraft: true,
            unsavedBeats: 1,
            mainBeatId: 'b-0',
            mainTreeSha256: 'main-0',
            draftBeatId: isAlt ? 'b-alt' : 'b-1',
            draftTreeSha256: isAlt ? altTree : manifestTree,
            changedPaths: isAlt
              ? [{ path: 'pc/card.pc', changeKind: 'modified' }]
              : [{ path: 'code/App.tsx', changeKind: 'modified' }],
            pcFiles: ['card.pc'],
            designerReady: true,
            designerProvider: 'mock',
            designerModel: 'mock',
          }),
          { status: 200, headers: { 'content-type': 'application/json' } },
        );
      }
      if (url.includes('/draft/compile-pc')) {
        return new Response(
          JSON.stringify({
            ok: true,
            pcPath: 'card.pc',
            refName: 'take/alt',
            treeSha256: 'alt-tree-1',
            js: 'export const alt = 1;',
          }),
          { status: 200, headers: { 'content-type': 'application/json' } },
        );
      }
      if (url.includes('/draft/file')) {
        fileCall += 1;
        if (fileCall === 1) {
          // Simulate drift: server already moved to `tree-2` while client thinks `tree-1`
          manifestTree = 'tree-2';
          return new Response('export const app = "v2";', {
            status: 200,
            headers: {
              'content-type': 'text/plain',
              'x-dotwork-ref': 'take/live-bar/default',
              'x-dotwork-tree-sha256': 'tree-2',
            },
          });
        }
        if (fileCall === 2) {
          return new Response('export const app = "v2";', {
            status: 200,
            headers: {
              'content-type': 'text/plain',
              'x-dotwork-ref': 'take/live-bar/default',
              'x-dotwork-tree-sha256': 'tree-2',
            },
          });
        }
        if (fileCall === 3) {
          return new Response(JSON.stringify({ error: 'internal error' }), { status: 500 });
        }
        return new Response('export const missingHeaders = 1;', { status: 200 });
      }
      if (url.includes('/events')) {
        const stream = new ReadableStream<Uint8Array>({
          start(controller) {
            sseController = controller;
            sseReadyResolve();
          },
        });
        return new Response(stream, {
          status: 200,
          headers: { 'content-type': 'text/event-stream' },
        });
      }
      return new Response(JSON.stringify({ ok: true }), { status: 200 });
    }) as typeof fetch;

    const ctrl = new DraftOverlayController({
      daemon: {
        endpoint: 'http://127.0.0.1:1',
        sessionId: 's-m26',
        projectRoot: tmp,
        repoRoot: tmp,
        spawned: false,
        close: async () => {},
      },
      refName: 'take/live-bar/default',
    });

    await ctrl.refreshManifest();
    assert.equal(ctrl.effectiveTreeSha(), 'tree-1');

    // P1-14: drift triggers refresh+retry and returns fresh verified bytes
    const drifted = await ctrl.readOverlaidFile('code/App.tsx');
    assert.deepEqual(drifted, { kind: 'present', text: 'export const app = "v2";' });
    assert.equal(ctrl.effectiveTreeSha(), 'tree-2');

    // P1-14: HTTP 500 fails closed with `{ kind: 'error' }` (never `{ kind: 'unhandled' }`)
    const serverErr = await ctrl.readOverlaidFile('code/App.tsx');
    assert.equal(serverErr.kind, 'error');

    // P1-14: Missing revision headers fail closed with `{ kind: 'error' }`
    const noHeaders = await ctrl.readOverlaidFile('code/App.tsx');
    assert.equal(noHeaders.kind, 'error');

    // P1-15: Watching `?take=take/alt` via `compilePc(..., 'take/alt')` routes SSE events for
    // `take/alt` to listeners without clobbering default manifest or mode, while `take/stranger`
    // remains filtered out!
    const altCompiled = await ctrl.compilePc('card.pc', undefined, true, 'take/alt');
    assert.equal(altCompiled.ok, true);
    await ctrl.setCompareMode('disk');

    let altEventResolve!: (ev: { refName?: string; treeSha256: string }) => void;
    const altEventPromise = new Promise<{ refName?: string; treeSha256: string }>((r) => {
      altEventResolve = r;
    });
    const seenRefs: string[] = [];
    ctrl.onUpdate((ev) => {
      if (ev.refName) seenRefs.push(ev.refName);
      if (ev.refName === 'take/alt') altEventResolve(ev);
    });
    ctrl.startEventStream();
    await sseReady;

    sseController!.enqueue(
      encoder.encode(
        `data: ${JSON.stringify({ eventType: 'live_draft_updated', payload: { refName: 'take/stranger', treeSha256: 'stranger-1', changedPaths: ['pc/card.pc'] } })}\n\n`,
      ),
    );
    altTree = 'alt-tree-2';
    sseController!.enqueue(
      encoder.encode(
        `data: ${JSON.stringify({ eventType: 'live_draft_updated', payload: { refName: 'take/alt', treeSha256: 'alt-tree-2', changedPaths: ['pc/card.pc'] } })}\n\n`,
      ),
    );
    const altEv = await altEventPromise;
    ctrl.stopEventStream();

    assert.equal(altEv.refName, 'take/alt');
    assert.equal(altEv.treeSha256, 'alt-tree-2');
    assert.equal(seenRefs.includes('take/stranger'), false, 'unwatched foreign Take must stay filtered');
    assert.equal(ctrl.getMode(), 'disk', 'watched override Take event must NOT alter default compare mode');
    assert.equal(ctrl.getManifest()?.draftTreeSha256, 'tree-2', 'watched override Take event must NOT clobber default manifest');
  } finally {
    globalThis.fetch = origFetch;
    fs.rmSync(tmp, { recursive: true, force: true });
  }
});

test('M27 P1-16 + P1-17 + P1-18 + P1-19: override compile staleness retry/fail-closed, resync_required override reconciliation, claimed 404 fail-closed, and authoritative diskPath', async () => {
  const outer = fs.mkdtempSync(path.join(os.tmpdir(), 'dotwork-m27-overlay-'));
  const proj = path.join(outer, 'project');
  fs.mkdirSync(path.join(proj, 'src'), { recursive: true });
  const projApp = path.join(proj, 'src', 'App.tsx');
  const outerApp = path.join(outer, 'src', 'App.tsx');
  fs.mkdirSync(path.dirname(outerApp), { recursive: true });
  fs.writeFileSync(projApp, 'export const proj = 1;\n', 'utf8');
  fs.writeFileSync(outerApp, 'export const outer = 1;\n', 'utf8');
  const origFetch = globalThis.fetch;
  try {
    let altTree = 'alt-v1';
    let altCompileCalls = 0;
    let sseController: ReadableStreamDefaultController<Uint8Array> | null = null;
    let sseReadyResolve!: () => void;
    const sseReady = new Promise<void>((r) => {
      sseReadyResolve = r;
    });
    const encoder = new TextEncoder();

    globalThis.fetch = (async (input: string | URL | Request) => {
      const url = String(input);
      if (url.includes('/draft/manifest')) {
        const isAlt = url.includes(encodeURIComponent('take/alt'));
        return new Response(
          JSON.stringify({
            sessionId: 's-m27',
            refName: isAlt ? 'take/alt' : 'take/live-bar/default',
            hasDraft: true,
            unsavedBeats: 1,
            mainBeatId: 'b-0',
            mainTreeSha256: 'main-0',
            draftBeatId: isAlt ? 'b-alt' : 'b-1',
            draftTreeSha256: isAlt ? altTree : 'main-tree-1',
            changedPaths: isAlt
              ? [{ path: 'pc/card.pc', changeKind: 'modified', sha256: 's1' }]
              : [
                  {
                    path: 'code/src/App.tsx',
                    changeKind: 'modified',
                    sha256: 's2',
                    diskPath: fs.realpathSync(projApp),
                  },
                ],
            pcFiles: ['card.pc'],
            designerReady: true,
            designerProvider: 'mock',
            designerModel: 'mock',
          }),
          { status: 200, headers: { 'content-type': 'application/json' } },
        );
      }
      if (url.includes('/draft/compile-pc')) {
        altCompileCalls += 1;
        if (altCompileCalls === 1) {
          // Return stale `alt-v0` while manifest says `alt-v1` -> MUST retry!
          return new Response(
            JSON.stringify({
              ok: true,
              pcPath: 'card.pc',
              refName: 'take/alt',
              treeSha256: 'alt-v0',
              js: 'export const v = "stale";',
            }),
            { status: 200, headers: { 'content-type': 'application/json' } },
          );
        }
        return new Response(
          JSON.stringify({
            ok: true,
            pcPath: 'card.pc',
            refName: 'take/alt',
            treeSha256: altTree,
            js: `export const v = "${altTree}";`,
          }),
          { status: 200, headers: { 'content-type': 'application/json' } },
        );
      }
      if (url.includes('/draft/file')) {
        // Return 404 while manifest STILL claims `code/src/App.tsx` is `modified`!
        return new Response(JSON.stringify({ error: 'not found' }), { status: 404 });
      }
      if (url.includes('/events')) {
        const stream = new ReadableStream<Uint8Array>({
          start(controller) {
            sseController = controller;
            sseReadyResolve();
          },
        });
        return new Response(stream, {
          status: 200,
          headers: { 'content-type': 'text/event-stream' },
        });
      }
      return new Response(JSON.stringify({ ok: true }), { status: 200 });
    }) as typeof fetch;

    const ctrl = new DraftOverlayController({
      daemon: {
        endpoint: 'http://127.0.0.1:1',
        sessionId: 's-m27',
        projectRoot: proj,
        repoRoot: proj,
        spawned: false,
        close: async () => {},
      },
      refName: 'take/live-bar/default',
    });
    await ctrl.refreshManifest();

    // P1-19: Server-authoritative `diskPath` matches `projApp` and NEVER shadows `outerApp`!
    assert.equal(ctrl.resolveOverlaidHostPath(projApp), 'code/src/App.tsx');
    assert.equal(
      ctrl.resolveOverlaidHostPath(outerApp),
      null,
      'P1-19: parent-directory sibling file must NEVER be shadowed by resolveOverlaidHostPath!',
    );

    // P1-18: HTTP 404 for a manifest-claimed `modified` file MUST refresh manifest and fail closed!
    const claimed404 = await ctrl.readOverlaidFile('code/src/App.tsx');
    assert.equal(
      claimed404.kind,
      'error',
      `P1-18: 404 on manifest-claimed file must fail closed, got: ${JSON.stringify(claimed404)}`,
    );

    // P1-16: Override compile returning stale `alt-v0` triggers refresh+retry and returns `alt-v1`!
    const compiledAlt = await ctrl.compilePc('card.pc', undefined, true, 'take/alt');
    assert.equal(compiledAlt.ok, true);
    assert.equal(compiledAlt.treeSha256, 'alt-v1');
    assert.equal(altCompileCalls, 2, 'P1-16: stale override compile must retry once');

    // P1-17 + M28 P2-03: Wait for an observable initial reconciliation barrier BEFORE advancing
    // `altTree = 'alt-v2'` and injecting `resync_required` so the test proves the injected event
    // itself triggered the refresh (never fulfilled accidentally by initial connect reconciliation)!
    let altManifestCalls = 0;
    let initialAltSyncResolve!: () => void;
    const initialAltSyncDone = new Promise<void>((r) => {
      initialAltSyncResolve = r;
    });
    const innerFetch = globalThis.fetch;
    globalThis.fetch = (async (input: RequestInfo | URL, init?: RequestInit) => {
      const url = typeof input === 'string' ? input : input.toString();
      const resp = await innerFetch(input, init);
      if (url.includes('/draft/manifest') && url.includes('ref=take%2Falt')) {
        altManifestCalls += 1;
        if (altManifestCalls === 1) {
          // Defer microtask so overlay installs the response before resolving barrier
          queueMicrotask(() => initialAltSyncResolve());
        }
      }
      return resp;
    }) as typeof fetch;

    let altResyncResolve!: (ev: { refName?: string; treeSha256: string }) => void;
    const altResyncPromise = new Promise<{ refName?: string; treeSha256: string }>((r) => {
      altResyncResolve = r;
    });
    ctrl.onUpdate((ev) => {
      if (ev.refName === 'take/alt' && ev.treeSha256 === 'alt-v2') {
        altResyncResolve(ev);
      }
    });
    ctrl.startEventStream();
    await sseReady;
    await initialAltSyncDone;
    assert.equal(altManifestCalls, 1, 'P2-03: initial reconciliation must complete before advancing altTree');
    altTree = 'alt-v2';
    sseController!.enqueue(
      encoder.encode(`data: ${JSON.stringify({ eventType: 'resync_required' })}\n\n`),
    );
    const resynced = await altResyncPromise;
    ctrl.stopEventStream();
    assert.equal(resynced.refName, 'take/alt');
    assert.equal(resynced.treeSha256, 'alt-v2');
    assert.ok(altManifestCalls >= 2, 'P2-03: injected resync_required must trigger a second manifest fetch');
  } finally {
    globalThis.fetch = origFetch;
    fs.rmSync(outer, { recursive: true, force: true });
  }
});

test('M28 P1-09, P1-10, P1-11: foreign-Take manifest sequencing, explicit ?take=main invalidation, and non-existent multi-dir key identity', async () => {
  const work = fs.mkdtempSync(path.join(os.tmpdir(), 'dotwork-m28-overlay-'));
  const origFetch = globalThis.fetch;
  try {
    // P1-11: Configure `dirs = ["design", "future"]` where `future/` does NOT exist yet!
    fs.mkdirSync(path.join(work, 'design'), { recursive: true });
    const cardPath = path.join(work, 'design', 'card.pc');
    fs.writeFileSync(cardPath, 'target html\npublic component Card { render div { text "hi" } }\n');
    fs.writeFileSync(path.join(work, 'dotwork.toml'), '[paperclip]\ndirs = ["design", "future"]\n');

    let resolveSlowAlt!: (res: Response) => void;
    let altFetchCount = 0;
    let mainTree = 'main-v1';
    let sseController: ReadableStreamDefaultController<Uint8Array> | null = null;
    let sseReadyResolve!: () => void;
    const sseReady = new Promise<void>((r) => {
      sseReadyResolve = r;
    });
    const encoder = new TextEncoder();

    globalThis.fetch = (async (input: RequestInfo | URL) => {
      const url = typeof input === 'string' ? input : input.toString();
      if (url.includes('/draft/manifest')) {
        if (url.includes('ref=take%2Falt')) {
          altFetchCount += 1;
          if (altFetchCount === 1) {
            return new Promise<Response>((resolve) => {
              resolveSlowAlt = resolve;
            });
          }
          return new Response(
            JSON.stringify({
              sessionId: 's-m28',
              refName: 'take/alt',
              hasDraft: true,
              unsavedBeats: 2,
              mainBeatId: 'b-0',
              mainTreeSha256: mainTree,
              draftBeatId: 'b-alt-2',
              draftTreeSha256: 'alt-newer-v2',
              changedPaths: [],
              pcFiles: ['design/card.pc'],
              pcKeyMode: 'project-relative',
              pcDirs: ['design', 'future'],
              designerReady: true,
              designerProvider: 'mock',
              designerModel: 'mock',
            }),
            { status: 200, headers: { 'content-type': 'application/json' } },
          );
        }
        return new Response(
          JSON.stringify({
            sessionId: 's-m28',
            refName: 'take/live-bar/default',
            hasDraft: true,
            unsavedBeats: 1,
            mainBeatId: 'b-0',
            mainTreeSha256: mainTree,
            draftBeatId: 'b-1',
            draftTreeSha256: 'draft-v1',
            changedPaths: [],
            pcFiles: ['design/card.pc'],
            pcKeyMode: 'project-relative',
            pcDirs: ['design', 'future'],
            designerReady: true,
            designerProvider: 'mock',
            designerModel: 'mock',
          }),
          { status: 200, headers: { 'content-type': 'application/json' } },
        );
      }
      if (url.includes('/draft/compile-pc')) {
        return new Response(
          JSON.stringify({
            ok: true,
            pcPath: 'design/card.pc',
            refName: 'main',
            treeSha256: mainTree,
            js: `export const t = "${mainTree}";`,
          }),
          { status: 200, headers: { 'content-type': 'application/json' } },
        );
      }
      if (url.includes('/events')) {
        const stream = new ReadableStream<Uint8Array>({
          start(controller) {
            sseController = controller;
            sseReadyResolve();
          },
        });
        return new Response(stream, {
          status: 200,
          headers: { 'content-type': 'text/event-stream' },
        });
      }
      return new Response(JSON.stringify({ ok: true }), { status: 200 });
    }) as typeof fetch;

    const ctrl = new DraftOverlayController({
      daemon: {
        endpoint: 'http://127.0.0.1:1',
        sessionId: 's-m28',
        projectRoot: work,
        repoRoot: work,
        spawned: false,
        close: async () => {},
      },
      refName: 'take/live-bar/default',
    });

    // P1-11: Even BEFORE manifest loads AND while `future/` does not exist, identity is project-relative!
    const preTarget = ctrl.resolvePcTargetWithDir(cardPath);
    assert.equal(
      preTarget?.pcRel,
      'design/card.pc',
      'P1-11: missing second configured dir must NOT collapse pcRel to dir-relative card.pc',
    );

    // P1-09: Out-of-order foreign-Take manifest response MUST NOT regress newer treeSha256!
    const slowP = ctrl.refreshManifestForRef('take/alt');
    const fastRes = await ctrl.refreshManifestForRef('take/alt');
    assert.equal(fastRes.treeSha256, 'alt-newer-v2');
    resolveSlowAlt(
      new Response(
        JSON.stringify({
          sessionId: 's-m28',
          refName: 'take/alt',
          hasDraft: true,
          unsavedBeats: 1,
          mainBeatId: 'b-0',
          mainTreeSha256: mainTree,
          draftBeatId: 'b-alt-1',
          draftTreeSha256: 'alt-stale-v1',
          changedPaths: [],
          pcFiles: ['design/card.pc'],
          designerReady: true,
          designerProvider: 'mock',
          designerModel: 'mock',
        }),
        { status: 200, headers: { 'content-type': 'application/json' } },
      ),
    );
    const slowRes = await slowP;
    assert.equal(
      slowRes.treeSha256,
      'alt-newer-v2',
      'P1-09: stale out-of-order foreign-Take response must NOT regress applied manifest state!',
    );

    // P1-10: Compiling an explicit `?take=main` module subscribes to `main` invalidations!
    await ctrl.refreshManifest();
    const compiledMain = await ctrl.compilePc('design/card.pc', undefined, true, 'main');
    assert.equal(compiledMain.ok, true);
    let mainUpdateResolve!: (ev: { refName?: string; treeSha256: string }) => void;
    const mainUpdatePromise = new Promise<{ refName?: string; treeSha256: string }>((r) => {
      mainUpdateResolve = r;
    });
    ctrl.onUpdate((ev) => {
      if (ev.refName === 'main' && ev.treeSha256 === 'main-v2') {
        mainUpdateResolve(ev);
      }
    });
    ctrl.startEventStream();
    await sseReady;
    mainTree = 'main-v2';
    sseController!.enqueue(
      encoder.encode(
        `data: ${JSON.stringify({
          eventType: 'pc_updated',
          payload: { path: 'design/card.pc' },
        })}\n\n`,
      ),
    );
    const mainEv = await mainUpdatePromise;
    ctrl.stopEventStream();
    assert.equal(mainEv.refName, 'main');
    assert.equal(mainEv.treeSha256, 'main-v2');
  } finally {
    globalThis.fetch = origFetch;
    fs.rmSync(work, { recursive: true, force: true });
  }
});

test('M29 P1-08 + P2-03: multi-dir dirs=["pc","ui"] preserves pc/pc/card.pc workspace prefix and override cache eviction keeps monotonic sequence & coherent snapshots', async () => {
  const work = fs.mkdtempSync(path.join(os.tmpdir(), 'dotwork-m29-overlay-'));
  fs.mkdirSync(path.join(work, 'pc'), { recursive: true });
  fs.mkdirSync(path.join(work, 'ui'), { recursive: true });
  fs.writeFileSync(
    path.join(work, 'dotwork.toml'),
    '[paperclip]\ndirs = ["pc", "ui"]\n',
    'utf8',
  );
  const pcCard = path.join(work, 'pc', 'card.pc');
  fs.writeFileSync(pcCard, 'target html\npublic component Card { render div { text "v1" } }\n', 'utf8');
  const origFetch = globalThis.fetch;
  try {
    let slowRef0Resolve!: (r: Response) => void;
    let ref0Calls = 0;
    let sseController: ReadableStreamDefaultController<Uint8Array> | null = null;
    let sseReadyResolve!: () => void;
    const sseReady = new Promise<void>((r) => {
      sseReadyResolve = r;
    });
    const encoder = new TextEncoder();

    globalThis.fetch = (async (input: string | URL | Request) => {
      const url = String(input);
      if (url.includes('/draft/manifest')) {
        const refParam = new URL(url).searchParams.get('ref') ?? 'take/live-bar/default';
        if (refParam === 'take/ref-0') {
          ref0Calls += 1;
          if (ref0Calls === 1) {
            return new Promise<Response>((r) => {
              slowRef0Resolve = r;
            });
          }
          return new Response(
            JSON.stringify({
              sessionId: 's-m29',
              refName: 'take/ref-0',
              hasDraft: true,
              unsavedBeats: 1,
              mainBeatId: 'b-0',
              mainTreeSha256: 'main-1',
              draftBeatId: 'b-r0-new',
              draftTreeSha256: 'ref0-new-v2',
              changedPaths: [{ path: 'pc/pc/card.pc', changeKind: 'modified' }],
              pcFiles: ['pc/card.pc', 'ui/badge.pc'],
              designerReady: true,
              designerProvider: 'mock',
              designerModel: 'mock',
            }),
            { status: 200, headers: { 'content-type': 'application/json' } },
          );
        }
        return new Response(
          JSON.stringify({
            sessionId: 's-m29',
            refName: refParam,
            hasDraft: true,
            unsavedBeats: 1,
            mainBeatId: 'b-0',
            mainTreeSha256: 'main-1',
            draftBeatId: `b-${refParam}`,
            draftTreeSha256: `tree-${refParam}`,
            changedPaths: [],
            pcFiles: ['pc/card.pc', 'ui/badge.pc'],
            designerReady: true,
            designerProvider: 'mock',
            designerModel: 'mock',
          }),
          { status: 200, headers: { 'content-type': 'application/json' } },
        );
      }
      if (url.includes('/events')) {
        const stream = new ReadableStream<Uint8Array>({
          start(controller) {
            sseController = controller;
            sseReadyResolve();
          },
        });
        return new Response(stream, {
          status: 200,
          headers: { 'content-type': 'text/event-stream' },
        });
      }
      return new Response(JSON.stringify({ ok: true }), { status: 200 });
    }) as typeof fetch;

    const ctrl = new DraftOverlayController({
      daemon: {
        endpoint: 'http://127.0.0.1:1',
        sessionId: 's-m29',
        projectRoot: work,
        repoRoot: work,
        spawned: false,
        close: async () => {},
      },
      refName: 'take/live-bar/default',
    });

    await ctrl.refreshManifest();

    // P1-08: SSE `pc_updated` with `path: "pc/card.pc"` in multi-dir `dirs = ["pc", "ui"]` MUST
    // emit workspace key `"pc/pc/card.pc"` (NOT `"pc/card.pc"`!) so Vite slices to `pc/card.pc`!
    const seenPathBatches: string[][] = [];
    let pcEvResolve!: () => void;
    const pcEvPromise = new Promise<void>((r) => {
      pcEvResolve = r;
    });
    ctrl.onUpdate((ev) => {
      if (ev.changedPaths.length > 0) {
        seenPathBatches.push(ev.changedPaths);
        if (ev.changedPaths.includes('pc/pc/card.pc')) pcEvResolve();
      }
    });
    ctrl.startEventStream();
    await sseReady;
    sseController!.enqueue(
      encoder.encode(
        `data: ${JSON.stringify({ eventType: 'pc_updated', payload: { path: 'pc/card.pc' } })}\n\n`,
      ),
    );
    await pcEvPromise;
    ctrl.stopEventStream();
    assert.ok(
      seenPathBatches.some((b) => b.includes('pc/pc/card.pc')),
      `M29 P1-08: multi-dir pc/card.pc MUST emit pc/pc/card.pc, got: ${JSON.stringify(seenPathBatches)}`,
    );

    // P2-03: Start slow request #1 for `take/ref-0`, complete newer request #2 (`ref0-new-v2`),
    // evict `take/ref-0` from the 32-entry cache by fetching 33 other refs, then resolve slow #1:
    // slow #1 MUST NOT overwrite newer applied state AND `manifest.draftTreeSha256` MUST stay coherent!
    const slowP = ctrl.refreshManifestForRef('take/ref-0');
    const fastRes = await ctrl.refreshManifestForRef('take/ref-0');
    assert.equal(fastRes.treeSha256, 'ref0-new-v2');
    assert.equal(fastRes.manifest.draftTreeSha256, 'ref0-new-v2');
    for (let i = 1; i <= 33; i++) {
      await ctrl.refreshManifestForRef(`take/evict-${i}`);
    }
    slowRef0Resolve(
      new Response(
        JSON.stringify({
          sessionId: 's-m29',
          refName: 'take/ref-0',
          hasDraft: true,
          unsavedBeats: 1,
          mainBeatId: 'b-0',
          mainTreeSha256: 'main-1',
          draftBeatId: 'b-r0-stale',
          draftTreeSha256: 'ref0-stale-v1',
          changedPaths: [],
          pcFiles: ['pc/card.pc', 'ui/badge.pc'],
          designerReady: true,
          designerProvider: 'mock',
          designerModel: 'mock',
        }),
        { status: 200, headers: { 'content-type': 'application/json' } },
      ),
    );
    const slowRes = await slowP;
    assert.equal(
      slowRes.superseded,
      true,
      'M30 P2-05: delayed response after cache eviction MUST be flagged superseded: true!',
    );
    assert.equal(
      slowRes.treeSha256,
      'ref0-new-v2',
      'M30 P2-05: delayed response return value MUST NOT leak stale ref0-stale-v1 after eviction!',
    );
    assert.equal(
      slowRes.manifest.draftTreeSha256,
      'ref0-new-v2',
      'M30 P2-05: delayed response manifest MUST match last accepted snapshot!',
    );
    // Now verify an in-flight older response when cache entry is STILL present returns coherent manifest!
    const slow2 = ctrl.refreshManifestForRef('take/ref-0');
    const res2 = await slow2;
    assert.equal(res2.treeSha256, 'ref0-new-v2');
    assert.equal(res2.manifest.draftTreeSha256, res2.treeSha256);
  } finally {
    globalThis.fetch = origFetch;
    fs.rmSync(work, { recursive: true, force: true });
  }
});

test('M30 P2-04 + P2-06 + P2-07: fallback eviction keeps seq fences, SSE gap invalidates deleted main PC files, and foreign-ref fallback preserves pc/pc/card.pc', async () => {
  const work = fs.mkdtempSync(path.join(os.tmpdir(), 'dotwork-m30-overlay-'));
  fs.mkdirSync(path.join(work, 'pc'), { recursive: true });
  fs.mkdirSync(path.join(work, 'ui'), { recursive: true });
  fs.writeFileSync(
    path.join(work, 'dotwork.toml'),
    '[paperclip]\ndirs = ["pc", "ui"]\n',
    'utf8',
  );
  fs.writeFileSync(
    path.join(work, 'pc', 'card.pc'),
    'target html\npublic component Card { render div { text "c" } }\n',
    'utf8',
  );
  fs.writeFileSync(
    path.join(work, 'ui', 'gone.pc'),
    'target html\npublic component Gone { render div { text "g" } }\n',
    'utf8',
  );

  const origFetch = globalThis.fetch;
  let mainPcFiles = ['pc/card.pc', 'ui/gone.pc'];
  let mainTreeSha = 'main-sha-1';
  let slowFallbackResolve!: (res: Response) => void;
  let refAFetches = 0;
  let sseConnects = 0;
  let sseController!: ReadableStreamDefaultController<Uint8Array>;
  const encoder = new TextEncoder();

  globalThis.fetch = (async (input: string | URL | Request) => {
    const url = typeof input === 'string' ? input : input instanceof URL ? input.href : input.url;
    if (url.includes('/events')) {
      sseConnects += 1;
      const stream = new ReadableStream<Uint8Array>({
        start(c) {
          sseController = c;
        },
      });
      return new Response(stream, {
        status: 200,
        headers: { 'content-type': 'text/event-stream' },
      });
    }
    if (url.includes('/draft/manifest?ref=take%2Ffallback-fail')) {
      return new Response('boom', { status: 500 });
    }
    if (url.includes('/draft/manifest?ref=take%2Fref-a')) {
      refAFetches += 1;
      if (refAFetches === 1) {
        return new Promise<Response>((resolve) => {
          slowFallbackResolve = resolve;
        });
      }
      return new Response(
        JSON.stringify({
          sessionId: 's-m30',
          refName: 'take/ref-a',
          hasDraft: true,
          unsavedBeats: 1,
          mainBeatId: 'b-0',
          mainTreeSha256: mainTreeSha,
          draftBeatId: 'b-a-new',
          draftTreeSha256: 'refA-v2',
          changedPaths: [],
          pcFiles: ['pc/card.pc', 'ui/gone.pc'],
          designerReady: true,
          designerProvider: 'mock',
          designerModel: 'mock',
        }),
        { status: 200, headers: { 'content-type': 'application/json' } },
      );
    }
    if (url.includes('/draft/manifest?ref=take%2Ffill-')) {
      const m = url.match(/take%2Ffill-(\d+)/);
      const n = m ? m[1] : '0';
      return new Response(
        JSON.stringify({
          sessionId: 's-m30',
          refName: `take/fill-${n}`,
          hasDraft: true,
          unsavedBeats: 1,
          mainBeatId: 'b-0',
          mainTreeSha256: mainTreeSha,
          draftBeatId: `b-fill-${n}`,
          draftTreeSha256: `fill-${n}`,
          changedPaths: [],
          pcFiles: mainPcFiles,
          designerReady: true,
          designerProvider: 'mock',
          designerModel: 'mock',
        }),
        { status: 200, headers: { 'content-type': 'application/json' } },
      );
    }
    if (url.includes('/draft/compile')) {
      return new Response(
        JSON.stringify({
          ok: true,
          refName: 'take/fallback-fail',
          treeSha256: 'fb-tree',
          code: 'export default {}',
          css: '',
        }),
        { status: 200, headers: { 'content-type': 'application/json' } },
      );
    }
    if (url.includes('/draft/manifest')) {
      return new Response(
        JSON.stringify({
          sessionId: 's-m30',
          refName: 'take/live-bar/default',
          hasDraft: false,
          unsavedBeats: 0,
          mainBeatId: 'b-0',
          mainTreeSha256: mainTreeSha,
          draftBeatId: null,
          draftTreeSha256: null,
          changedPaths: [],
          pcFiles: mainPcFiles,
          designerReady: true,
          designerProvider: 'mock',
          designerModel: 'mock',
        }),
        { status: 200, headers: { 'content-type': 'application/json' } },
      );
    }
    return new Response('not found', { status: 404 });
  }) as typeof fetch;

  try {
    const ctrl = new DraftOverlayController({
      daemon: {
        endpoint: 'http://127.0.0.1:19997',
        sessionId: 's-m30',
        projectRoot: work,
        repoRoot: work,
        spawned: false,
        close: async () => {},
      },
    });
    await ctrl.refreshManifest();

    // 1. P2-04: Start slow req #1 for `take/ref-a`, finish newer req #2 (`refA-v2`), fill cache
    //    to 32 entries, then force a FAILED initial manifest lookup on a 33rd override ref so
    //    fallback eviction evicts `take/ref-a`. Resolving slow #1 MUST still be rejected!
    const slowA = ctrl.refreshManifestForRef('take/ref-a');
    const fastA = await ctrl.refreshManifestForRef('take/ref-a');
    assert.equal(fastA.treeSha256, 'refA-v2');
    for (let i = 1; i <= 31; i++) {
      await ctrl.refreshManifestForRef(`take/fill-${i}`);
    }
    // Compile triggers failed manifest lookup -> fallback eviction of oldest (`take/ref-a`)!
    await ctrl.compilePc('pc/card.pc', undefined, true, 'take/fallback-fail').catch(() => {});
    slowFallbackResolve(
      new Response(
        JSON.stringify({
          sessionId: 's-m30',
          refName: 'take/ref-a',
          hasDraft: true,
          unsavedBeats: 1,
          mainBeatId: 'b-0',
          mainTreeSha256: mainTreeSha,
          draftBeatId: 'b-a-stale',
          draftTreeSha256: 'refA-stale-v1',
          changedPaths: [],
          pcFiles: ['pc/card.pc'],
          designerReady: true,
          designerProvider: 'mock',
          designerModel: 'mock',
        }),
        { status: 200, headers: { 'content-type': 'application/json' } },
      ),
    );
    const slowARes = await slowA;
    assert.equal(
      slowARes.superseded,
      true,
      'M30 P2-04: fallback eviction MUST NOT reset overrideRefAppliedSeq!',
    );
    assert.equal(
      slowARes.treeSha256,
      'refA-v2',
      'M30 P2-04: stale response after fallback eviction MUST NOT overwrite or return refA-stale-v1!',
    );

    // 2. P2-07: Foreign-ref SSE event with empty `changedPaths` on multi-dir `pc/card.pc`
    //    MUST emit `pc/pc/card.pc` (NOT collapsed `pc/card.pc`)!
    await ctrl.refreshManifestForRef('take/ref-a');
    const events: Array<{ refName?: string; changedPaths: string[] }> = [];
    ctrl.onUpdate((ev) => {
      events.push({ refName: ev.refName, changedPaths: ev.changedPaths });
    });
    ctrl.startEventStream();
    for (let i = 0; i < 40 && sseConnects < 1; i++) {
      await new Promise((r) => setTimeout(r, 10));
    }
    assert.equal(sseConnects, 1);

    sseController.enqueue(
      encoder.encode(
        `data: ${JSON.stringify({ eventType: 'live_draft_updated', payload: { refName: 'take/ref-a', treeSha256: 'refA-v2', changedPaths: [] } })}\n\n`,
      ),
    );
    for (let i = 0; i < 40 && !events.some((e) => e.refName === 'take/ref-a'); i++) {
      await new Promise((r) => setTimeout(r, 10));
    }
    const foreignEv = events.find((e) => e.refName === 'take/ref-a');
    assert.ok(foreignEv, 'M30 P2-07: expected foreign-ref SSE event');
    assert.ok(
      foreignEv.changedPaths.includes('pc/pc/card.pc'),
      `M30 P2-07: foreign-ref fallback MUST preserve pc/pc/card.pc, got: ${JSON.stringify(foreignEv.changedPaths)}`,
    );

    // 3. P2-06: With NO active Take, externally delete `ui/gone.pc` during an SSE gap
    //    (`resync_required`) -> gap recovery MUST union prev + next PC inventories and emit `pc/ui/gone.pc`!
    events.length = 0;
    mainPcFiles = ['pc/card.pc'];
    mainTreeSha = 'main-sha-2';
    sseController.enqueue(
      encoder.encode(`data: ${JSON.stringify({ eventType: 'resync_required', payload: {} })}\n\n`),
    );
    for (
      let i = 0;
      i < 40 && !events.some((e) => e.changedPaths.includes('pc/ui/gone.pc'));
      i++
    ) {
      await new Promise((r) => setTimeout(r, 10));
    }
    ctrl.stopEventStream();
    assert.ok(
      events.some((e) => e.changedPaths.includes('pc/ui/gone.pc')),
      `M30 P2-06: SSE gap recovery MUST include externally deleted main file pc/ui/gone.pc, got: ${JSON.stringify(events)}`,
    );

    // 4. M31/M32 (`P1-09`, `P1-12`): Evicting a Take from the 32-entry override manifest cache
    //    MUST NOT unsubscribe it from live SSE updates AND MUST retain its known paths so an SSE
    //    gap (`resync_required`) still invalidates a file deleted from the evicted Take!
    let sub0PcFiles = ['pc/card.pc', 'ui/sub0_gone.pc'];
    let sub0Tree = 'sub0-initial';
    const prevFetch = globalThis.fetch;
    globalThis.fetch = (async (input: RequestInfo | URL, init?: RequestInit) => {
      const url = String(input);
      if (url.includes('ref=take%2Fsub-0')) {
        return new Response(
          JSON.stringify({
            sessionId: 's-m30',
            refName: 'take/sub-0',
            hasDraft: true,
            unsavedBeats: 1,
            mainBeatId: 'b-0',
            mainTreeSha256: mainTreeSha,
            draftBeatId: 'b-sub0',
            draftTreeSha256: sub0Tree,
            changedPaths: [],
            pcFiles: sub0PcFiles,
            designerReady: true,
            designerProvider: 'mock',
            designerModel: 'mock',
          }),
          { status: 200, headers: { 'content-type': 'application/json' } },
        );
      }
      return prevFetch(input, init);
    }) as typeof fetch;

    for (let i = 0; i < 33; i++) {
      await ctrl.refreshManifestForRef(`take/sub-${i}`);
    }
    ctrl.startEventStream();
    for (let i = 0; i < 40 && sseConnects < 2; i++) {
      await new Promise((r) => setTimeout(r, 10));
    }
    // Wait for initial connect reconcile to finish, THEN clear events before injecting SSE!
    await new Promise((r) => setTimeout(r, 40));
    events.length = 0;

    sub0Tree = 'sub0-post-inject-m32';
    sseController.enqueue(
      encoder.encode(
        `data: ${JSON.stringify({ eventType: 'live_draft_updated', payload: { refName: 'take/sub-0', treeSha256: 'sub0-post-inject-m32', changedPaths: ['pc/pc/card.pc'] } })}\n\n`,
      ),
    );
    for (
      let i = 0;
      i < 40 && !events.some((e) => e.refName === 'take/sub-0' && e.changedPaths.includes('pc/pc/card.pc'));
      i++
    ) {
      await new Promise((r) => setTimeout(r, 10));
    }
    assert.ok(
      events.some((e) => e.refName === 'take/sub-0' && e.changedPaths.includes('pc/pc/card.pc')),
      `M31/M32 P1-09: evicted take/sub-0 MUST receive post-injection SSE event! got: ${JSON.stringify(events)}`,
    );

    // Re-evict take/sub-0 again (load sub-1..32), then delete `ui/sub0_gone.pc` during SSE gap!
    for (let i = 1; i < 33; i++) {
      await ctrl.refreshManifestForRef(`take/sub-${i}`);
    }
    events.length = 0;
    sub0PcFiles = ['pc/card.pc'];
    sub0Tree = 'sub0-after-delete-m32';
    sseController.enqueue(
      encoder.encode(`data: ${JSON.stringify({ eventType: 'resync_required', payload: {} })}\n\n`),
    );
    for (
      let i = 0;
      i < 40 &&
      !events.some(
        (e) => e.refName === 'take/sub-0' && e.changedPaths.includes('pc/ui/sub0_gone.pc'),
      );
      i++
    ) {
      await new Promise((r) => setTimeout(r, 10));
    }
    ctrl.stopEventStream();
    assert.ok(
      events.some(
        (e) => e.refName === 'take/sub-0' && e.changedPaths.includes('pc/ui/sub0_gone.pc'),
      ),
      `M32 P1-12: evicted take/sub-0 MUST invalidate deleted pc/ui/sub0_gone.pc on SSE gap recovery! got: ${JSON.stringify(events)}`,
    );
  } finally {
    globalThis.fetch = origFetch;
    fs.rmSync(work, { recursive: true, force: true });
  }
});

test('M33 P1-08 + P1-09: superseded gap recovery still notifies deleted paths and mounted override subscriptions survive >256 refs', async () => {
  const work = fs.mkdtempSync(path.join(os.tmpdir(), 'dotwork-m33-overlay-'));
  const origFetch = globalThis.fetch;
  try {
    const encoder = new TextEncoder();
    let sseController!: ReadableStreamDefaultController<Uint8Array>;
    let sseConnected = false;
    let mounted0Tree = 'mounted0-v1';
    let mounted0Files = ['card.pc', 'gone.pc'];
    let holdGapManifestResolve: (() => void) | null = null;
    let gapManifestStartedResolve: (() => void) | null = null;
    let gapManifestStarted: Promise<void> | null = null;

    globalThis.fetch = (async (input: string | URL | Request, init?: RequestInit) => {
      const url = typeof input === 'string' ? input : input instanceof URL ? input.href : input.url;
      if (url.includes('/events')) {
        const stream = new ReadableStream<Uint8Array>({
          start(controller) {
            sseController = controller;
            sseConnected = true;
          },
        });
        return new Response(stream, {
          status: 200,
          headers: { 'content-type': 'text/event-stream' },
        });
      }
      if (url.includes('/draft/manifest')) {
        const parsed = new URL(url);
        const refParam = parsed.searchParams.get('ref') ?? 'take/main';
        if (refParam === 'take/mounted-0' && gapManifestStartedResolve) {
          const started = gapManifestStartedResolve;
          gapManifestStartedResolve = null;
          started();
          await new Promise<void>((resolve) => {
            holdGapManifestResolve = resolve;
          });
          // Return STALE snapshot for the superseded gap request!
          return new Response(
            JSON.stringify({
              ok: true,
              sessionId: 'sess-m33',
              refName: 'take/mounted-0',
              hasDraft: true,
              mainBeatId: 'b-0',
              mainTreeSha256: 'main-0',
              draftBeatId: 'b-m0-stale',
              draftTreeSha256: 'mounted0-stale',
              changedPaths: [],
              pcFiles: ['card.pc', 'gone.pc'],
              designerReady: true,
              designerProvider: 'mock',
              designerModel: 'mock',
            }),
            { status: 200, headers: { 'content-type': 'application/json' } },
          );
        }
        const tree = refParam === 'take/mounted-0' ? mounted0Tree : `tree-${refParam}`;
        const pcFiles = refParam === 'take/mounted-0' ? mounted0Files : ['card.pc'];
        return new Response(
          JSON.stringify({
            ok: true,
            sessionId: 'sess-m33',
            refName: refParam,
            hasDraft: true,
            mainBeatId: 'b-0',
            mainTreeSha256: 'main-0',
            draftBeatId: `b-${refParam}`,
            draftTreeSha256: tree,
            changedPaths: [],
            pcFiles,
            designerReady: true,
            designerProvider: 'mock',
            designerModel: 'mock',
          }),
          { status: 200, headers: { 'content-type': 'application/json' } },
        );
      }
      return origFetch(input, init);
    }) as typeof fetch;

    const ctrl = new DraftOverlayController({
      daemon: {
        endpoint: 'http://127.0.0.1:41999',
        sessionId: 'sess-m33',
        projectRoot: work,
        repoRoot: work,
        token: 'tok-m33',
        spawned: false,
        close: async () => {},
      },
    });
    const events: OverlayUpdateEvent[] = [];
    ctrl.onUpdate((ev) => events.push(ev));

    // Mount override ref `take/mounted-0` with `gone.pc`, then load 260 distinct other refs
    // (> both 32-entry manifest cache AND old 256-entry cap!).
    await ctrl.refreshManifestForRef('take/mounted-0');
    for (let i = 1; i <= 260; i++) {
      await ctrl.refreshManifestForRef(`take/extra-${i}`);
    }

    ctrl.startEventStream();
    for (let i = 0; i < 40 && !sseConnected; i++) {
      await new Promise((r) => setTimeout(r, 10));
    }
    await new Promise((r) => setTimeout(r, 60));
    events.length = 0;

    // P1-09: `take/mounted-0` MUST still be subscribed after 260 other refs!
    mounted0Tree = 'mounted0-v2';
    sseController.enqueue(
      encoder.encode(
        `data: ${JSON.stringify({ eventType: 'live_draft_updated', payload: { refName: 'take/mounted-0', treeSha256: 'mounted0-v2', changedPaths: ['pc/card.pc'] } })}\n\n`,
      ),
    );
    for (
      let i = 0;
      i < 40 && !events.some((e) => e.refName === 'take/mounted-0' && e.treeSha256 === 'mounted0-v2');
      i++
    ) {
      await new Promise((r) => setTimeout(r, 10));
    }
    assert.ok(
      events.some((e) => e.refName === 'take/mounted-0' && e.treeSha256 === 'mounted0-v2'),
      `M33 P1-09: mounted take/mounted-0 MUST survive 260 other override refs! got: ${JSON.stringify(events)}`,
    );

    // P1-08: Trigger `resync_required` while a concurrent direct `refreshManifestForRef('take/mounted-0')`
    // supersedes the gap fetch with `gone.pc` deleted! Listener MUST STILL be notified with `pc/gone.pc`!
    events.length = 0;
    gapManifestStarted = new Promise<void>((resolve) => {
      gapManifestStartedResolve = resolve;
    });
    sseController.enqueue(
      encoder.encode(`data: ${JSON.stringify({ eventType: 'resync_required', payload: {} })}\n\n`),
    );
    await gapManifestStarted;
    mounted0Files = ['card.pc'];
    mounted0Tree = 'mounted0-v3-superseded';
    // Concurrent direct refresh supersedes the in-flight gap fetch!
    await ctrl.refreshManifestForRef('take/mounted-0');
    (holdGapManifestResolve as (() => void) | null)?.();
    for (
      let i = 0;
      i < 40 &&
      !events.some(
        (e) =>
          e.refName === 'take/mounted-0' &&
          e.treeSha256 === 'mounted0-v3-superseded' &&
          e.changedPaths.includes('pc/gone.pc'),
      );
      i++
    ) {
      await new Promise((r) => setTimeout(r, 10));
    }
    assert.ok(
      events.some(
        (e) =>
          e.refName === 'take/mounted-0' &&
          e.treeSha256 === 'mounted0-v3-superseded' &&
          e.changedPaths.includes('pc/gone.pc'),
      ),
      `M33 P1-08: superseded gap recovery MUST STILL notify deleted pc/gone.pc with newer accepted tree! got: ${JSON.stringify(events)}`,
    );

    // Explicit retirement via `unsubscribeOverrideRef` stops further notifications cleanly.
    ctrl.unsubscribeOverrideRef('take/mounted-0');
    events.length = 0;
    mounted0Tree = 'mounted0-v4-unmounted';
    sseController.enqueue(
      encoder.encode(
        `data: ${JSON.stringify({ eventType: 'live_draft_updated', payload: { refName: 'take/mounted-0', treeSha256: 'mounted0-v4-unmounted', changedPaths: ['pc/card.pc'] } })}\n\n`,
      ),
    );
    await new Promise((r) => setTimeout(r, 50));
    ctrl.stopEventStream();
    assert.equal(
      events.filter((e) => e.refName === 'take/mounted-0').length,
      0,
      'M33 P1-09: retired override subscription must no longer emit notifications',
    );
  } finally {
    globalThis.fetch = origFetch;
    fs.rmSync(work, { recursive: true, force: true });
  }
});

test('M34 P1-06 + P2-05: unsubscribed override ref is never resurrected by in-flight fetch or gap recovery and retires sequence fences', async () => {
  const work = fs.mkdtempSync(path.join(os.tmpdir(), 'dotwork-m34-overlay-'));
  const origFetch = globalThis.fetch;
  try {
    const encoder = new TextEncoder();
    let sseController!: ReadableStreamDefaultController<Uint8Array>;
    let sseConnected = false;
    let releaseRaceFetch: (() => void) | null = null;
    let raceFetchStartedResolve: (() => void) | null = null;
    const raceFetchStarted = new Promise<void>((resolve) => {
      raceFetchStartedResolve = resolve;
    });

    globalThis.fetch = (async (input: string | URL | Request, init?: RequestInit) => {
      const url = typeof input === 'string' ? input : input instanceof URL ? input.href : input.url;
      if (url.includes('/events')) {
        const stream = new ReadableStream<Uint8Array>({
          start(controller) {
            sseController = controller;
            sseConnected = true;
          },
        });
        return new Response(stream, {
          status: 200,
          headers: { 'content-type': 'text/event-stream' },
        });
      }
      if (url.includes('/draft/manifest')) {
        const parsed = new URL(url);
        const refParam = parsed.searchParams.get('ref') ?? 'take/main';
        if (refParam === 'take/unmount-race' && raceFetchStartedResolve) {
          const started = raceFetchStartedResolve;
          raceFetchStartedResolve = null;
          started();
          await new Promise<void>((resolve) => {
            releaseRaceFetch = resolve;
          });
        }
        return new Response(
          JSON.stringify({
            ok: true,
            sessionId: 'sess-m34',
            refName: refParam,
            hasDraft: true,
            mainBeatId: 'b-0',
            mainTreeSha256: 'main-0',
            draftBeatId: `b-${refParam}`,
            draftTreeSha256: `tree-${refParam}`,
            changedPaths: [],
            pcFiles: ['card.pc'],
            designerReady: true,
            designerProvider: 'mock',
            designerModel: 'mock',
          }),
          { status: 200, headers: { 'content-type': 'application/json' } },
        );
      }
      return origFetch(input, init);
    }) as typeof fetch;

    const ctrl = new DraftOverlayController({
      daemon: {
        endpoint: 'http://127.0.0.1:41998',
        sessionId: 'sess-m34',
        projectRoot: work,
        repoRoot: work,
        token: 'tok-m34',
        spawned: false,
        close: async () => {},
      },
    });
    const events: OverlayUpdateEvent[] = [];
    ctrl.onUpdate((ev) => events.push(ev));

    // Start in-flight manifest fetch for `take/unmount-race`, then unmount BEFORE it resolves!
    const pendingRefresh = ctrl.refreshManifestForRef('take/unmount-race');
    await raceFetchStarted;
    ctrl.unsubscribeOverrideRef('take/unmount-race');
    (releaseRaceFetch as (() => void) | null)?.();
    const res = await pendingRefresh;
    assert.equal(res.retired, true, 'M34 P1-06: in-flight fetch for unmounted ref MUST return retired=true');

    ctrl.startEventStream();
    for (let i = 0; i < 40 && !sseConnected; i++) {
      await new Promise((r) => setTimeout(r, 10));
    }
    await new Promise((r) => setTimeout(r, 40));
    events.length = 0;

    // Emit SSE update & resync_required -> unmounted ref MUST NOT be resurrected or emit!
    sseController.enqueue(
      encoder.encode(
        `data: ${JSON.stringify({ eventType: 'live_draft_updated', payload: { refName: 'take/unmount-race', treeSha256: 'ghost-tree', changedPaths: ['pc/card.pc'] } })}\n\n`,
      ),
    );
    sseController.enqueue(
      encoder.encode(`data: ${JSON.stringify({ eventType: 'resync_required', payload: {} })}\n\n`),
    );
    await new Promise((r) => setTimeout(r, 60));
    ctrl.stopEventStream();
    assert.equal(
      events.filter((e) => e.refName === 'take/unmount-race').length,
      0,
      `M34 P1-06: unmounted ref must NOT be resurrected by in-flight fetch or gap recovery! got: ${JSON.stringify(events)}`,
    );
  } finally {
    globalThis.fetch = origFetch;
    fs.rmSync(work, { recursive: true, force: true });
  }
});

test('M35 P1-07 + P2-01: deterministic barrier tests for compilePc/SSE/gap retirement and bounded generation maps', async () => {
  const work = fs.mkdtempSync(path.join(os.tmpdir(), 'dotwork-m35-overlay-'));
  const origFetch = globalThis.fetch;
  try {
    let sseController!: ReadableStreamDefaultController<Uint8Array>;
    let sseConnectedResolve: (() => void) | null = null;
    const sseConnected = new Promise<void>((resolve) => {
      sseConnectedResolve = resolve;
    });
    const encoder = new TextEncoder();

    const barriers = new Map<string, { markStarted: () => void; gate: Promise<void>; started: Promise<void>; release: () => void }>();
    const armBarrier = (key: string) => {
      let markStarted!: () => void;
      let release!: () => void;
      const started = new Promise<void>((r) => {
        markStarted = r;
      });
      const gate = new Promise<void>((r) => {
        release = r;
      });
      const b = { markStarted, gate, started, release };
      barriers.set(key, b);
      return b;
    };

    let compileTree = 'tree-B-T2';
    let failNextManifestForRef: string | null = null;

    globalThis.fetch = (async (input: string | URL | Request, init?: RequestInit) => {
      const url = typeof input === 'string' ? input : input instanceof URL ? input.toString() : input.url;
      if (url.includes('/events')) {
        const stream = new ReadableStream<Uint8Array>({
          start(controller) {
            sseController = controller;
            sseConnectedResolve?.();
          },
        });
        return new Response(stream, {
          status: 200,
          headers: { 'content-type': 'text/event-stream' },
        });
      }
      if (url.includes('/draft/compile-pc')) {
        const b = barriers.get('compile');
        if (b) {
          barriers.delete('compile');
          b.markStarted();
          await b.gate;
        }
        const parsed = init?.body ? JSON.parse(String(init.body)) : {};
        return new Response(
          JSON.stringify({
            ok: true,
            pcPath: parsed.pcPath ?? 'card.pc',
            refName: parsed.refName ?? 'take/B',
            treeSha256: compileTree,
            js: 'export default 1;',
            css: '',
          }),
          { status: 200, headers: { 'content-type': 'application/json' } },
        );
      }
      if (url.includes('/draft/manifest')) {
        const u = new URL(url);
        const refParam = u.searchParams.get('ref') ?? 'live-bar/draft';
        const b = barriers.get(`manifest:${refParam}`);
        if (b) {
          barriers.delete(`manifest:${refParam}`);
          b.markStarted();
          await b.gate;
        }
        if (failNextManifestForRef === refParam) {
          failNextManifestForRef = null;
          return new Response('boom', { status: 500 });
        }
        return new Response(
          JSON.stringify({
            ok: true,
            sessionId: 'sess-m35',
            refName: refParam,
            hasDraft: true,
            mainBeatId: 'b-0',
            mainTreeSha256: 'main-0',
            draftBeatId: `b-${refParam}`,
            draftTreeSha256: refParam === 'take/B' ? 'tree-B-T1' : `tree-${refParam}`,
            changedPaths: [{ path: 'pc/card.pc', changeKind: 'modified' }],
            pcFiles: ['card.pc'],
            designerReady: true,
            designerProvider: 'mock',
            designerModel: 'mock',
          }),
          { status: 200, headers: { 'content-type': 'application/json' } },
        );
      }
      return origFetch(input, init);
    }) as typeof fetch;

    const ctrl = new DraftOverlayController({
      daemon: {
        endpoint: 'http://127.0.0.1:41997',
        sessionId: 'sess-m35',
        projectRoot: work,
        repoRoot: work,
        token: 'tok-m35',
        spawned: false,
        close: async () => {},
      },
    });
    const events: OverlayUpdateEvent[] = [];
    ctrl.onUpdate((ev) => events.push(ev));

    // 1. P1-07: Mount override `take/B` at T1, start `compilePc` (returning mismatched T2),
    //    unsubscribe `take/B` WHILE `compilePc` is suspended at the barrier -> mismatch refresh
    //    MUST NOT resurrect `take/B`!
    await ctrl.refreshManifest();
    await ctrl.refreshManifestForRef('take/B');
    assert.equal(ctrl.getStateSnapshot().subscribedRefs.includes('take/B'), true);

    const compileBarrier = armBarrier('compile');
    compileTree = 'tree-B-T2';
    const compilePromise = ctrl.compilePc('card.pc', undefined, true, 'take/B');
    await compileBarrier.started;
    ctrl.unsubscribeOverrideRef('take/B');
    compileBarrier.release();
    const compileRes = await compilePromise;
    assert.equal(compileRes.ok, false, 'M35 P1-07: retired compilePc MUST fail closed');
    assert.equal(
      ctrl.getStateSnapshot().subscribedRefs.includes('take/B'),
      false,
      'M35 P1-07: compilePc mismatch MUST NOT resurrect unsubscribed take/B!',
    );
    assert.equal(
      ctrl.getStateSnapshot().cachedRefs.includes('take/B'),
      false,
      'M35 P1-07: compilePc MUST NOT repopulate overrideCache for retired take/B!',
    );
    assert.equal(ctrl.getStateSnapshot().subGenCount, 0);

    // 2. P1-07 catch fallback: retire `take/B-fail` while initial manifest fetch fails -> NO placeholder cache!
    const failBarrier = armBarrier('manifest:take/B-fail');
    failNextManifestForRef = 'take/B-fail';
    const failCompile = ctrl.compilePc('card.pc', undefined, true, 'take/B-fail');
    await failBarrier.started;
    ctrl.unsubscribeOverrideRef('take/B-fail');
    failBarrier.release();
    const failRes = await failCompile;
    assert.equal(failRes.ok, false);
    assert.equal(ctrl.getStateSnapshot().cachedRefs.includes('take/B-fail'), false);
    assert.equal(ctrl.getStateSnapshot().subscribedRefs.includes('take/B-fail'), false);

    // 3. Deterministic SSE & gap-recovery retirement barriers: unsubscribe WHILE each refresh is suspended!
    await ctrl.refreshManifestForRef('take/sse-race');
    ctrl.startEventStream();
    await sseConnected;
    // Wait for initial connect gap reconcile on `take/sse-race` to finish
    await new Promise((r) => setTimeout(r, 20));
    events.length = 0;

    const sseRefreshBarrier = armBarrier('manifest:take/sse-race');
    sseController.enqueue(
      encoder.encode(
        `data: ${JSON.stringify({ eventType: 'live_draft_updated', payload: { refName: 'take/sse-race', treeSha256: 'tree-sse-2', changedPaths: ['pc/card.pc'] } })}\n\n`,
      ),
    );
    await sseRefreshBarrier.started;
    ctrl.unsubscribeOverrideRef('take/sse-race');
    sseRefreshBarrier.release();
    await new Promise((r) => setTimeout(r, 20));
    assert.equal(
      events.filter((e) => e.refName === 'take/sse-race').length,
      0,
      'M35: retiring during suspended SSE refresh MUST NOT emit notification!',
    );
    assert.equal(ctrl.getStateSnapshot().subscribedRefs.includes('take/sse-race'), false);
    assert.equal(ctrl.getStateSnapshot().cachedRefs.includes('take/sse-race'), false);

    // Gap-recovery barrier + clearOverrideRefSubscriptions teardown
    await ctrl.refreshManifestForRef('take/gap-race');
    events.length = 0;
    const gapBarrier = armBarrier('manifest:take/gap-race');
    sseController.enqueue(
      encoder.encode(`data: ${JSON.stringify({ eventType: 'resync_required', payload: {} })}\n\n`),
    );
    await gapBarrier.started;
    ctrl.clearOverrideRefSubscriptions();
    gapBarrier.release();
    await new Promise((r) => setTimeout(r, 20));
    assert.equal(
      events.filter((e) => e.refName === 'take/gap-race').length,
      0,
      'M35: clearOverrideRefSubscriptions during suspended gap recovery MUST NOT emit notification!',
    );
    assert.equal(ctrl.getStateSnapshot().subscribedCount, 0);
    assert.equal(ctrl.getStateSnapshot().cachedCount, 0);
    ctrl.stopEventStream();

    // 4. P2-01: Mount and retire 200 distinct Take names -> ALL bookkeeping maps MUST return to 0!
    for (let i = 0; i < 200; i++) {
      const r = `take/bounded-${i}`;
      await ctrl.refreshManifestForRef(r);
      ctrl.unsubscribeOverrideRef(r);
    }
    const finalSnap = ctrl.getStateSnapshot();
    assert.equal(finalSnap.subGenCount, 0, 'M35 P2-01: subGenCount must stay strictly bounded (0 at rest)!');
    assert.equal(finalSnap.reqSeqCount, 0, 'M35 P2-01: reqSeqCount must stay 0 at rest!');
    assert.equal(finalSnap.appliedSeqCount, 0, 'M35 P2-01: appliedSeqCount must stay 0 at rest!');
    assert.equal(finalSnap.inFlightCount, 0, 'M35 P2-01: inFlightCount must stay 0 at rest!');
  } finally {
    globalThis.fetch = origFetch;
    fs.rmSync(work, { recursive: true, force: true });
  }
});

test('Tinkertank autoVerifyContext chaos fuzzing proves all 4 DraftOverlaySpec properties', async () => {
  const { autoVerifyContext } = await import('../src/machines/testing.ts');
  const { DraftOverlaySpec, draftOverlayPure } = await import('../src/index.ts');
  const sampleManifest = {
    sessionId: 'sess-fuzz',
    refName: 'take/fuzz',
    hasDraft: true,
    unsavedBeats: 1,
    mainBeatId: 'b-1',
    mainTreeSha256: 'main-sha',
    draftBeatId: 'b-2',
    draftTreeSha256: 'draft-sha',
    changedPaths: [],
    pcFiles: ['card.pc'],
    designerReady: true,
    designerProvider: 'local',
    designerModel: 'none',
  };
  const report = await autoVerifyContext(DraftOverlaySpec, draftOverlayPure, {
    steps: 1000,
    seed: 20261224,
    requiredStates: ['flow.ready'],
    valueSamples: {
      LiveDraftManifestVal: [sampleManifest],
    },
  });
  assert.equal(report.steps, 1000);
  assert.ok(report.visitedStates.includes('flow.ready'));
  for (const [prop, catches] of Object.entries(report.propertyMutationCatches)) {
    assert.ok(catches > 0, `expected non-vacuous mutation catches for "${prop}"`);
  }
});

test('C4 P2-01 + P2-02: same-name re-subscribe generation distinctness, cache-evicted override revision check, and explicit-main teardown', async () => {
  const work = fs.mkdtempSync(path.join(os.tmpdir(), 'dotwork-c4-overlay-'));
  const origFetch = globalThis.fetch;
  try {
    let takeBTree = 'tree-B-T1';
    let compileCall = 0;
    let releaseFirstCompile!: () => void;
    let markFirstCompileStarted!: () => void;
    const firstCompileStarted = new Promise<void>((r) => {
      markFirstCompileStarted = r;
    });
    const firstCompileGate = new Promise<void>((r) => {
      releaseFirstCompile = r;
    });

    let releaseMainCompile!: () => void;
    let markMainCompileStarted!: () => void;
    const mainCompileStarted = new Promise<void>((r) => {
      markMainCompileStarted = r;
    });
    const mainCompileGate = new Promise<void>((r) => {
      releaseMainCompile = r;
    });

    globalThis.fetch = (async (input: string | URL | Request, init?: RequestInit) => {
      const url = typeof input === 'string' ? input : input instanceof URL ? input.toString() : input.url;
      if (url.includes('/draft/manifest')) {
        const ref = new URL(url).searchParams.get('ref') ?? 'take/live-bar/default';
        const tree = ref === 'take/B' ? takeBTree : `tree-${ref}`;
        return new Response(
          JSON.stringify({
            sessionId: 'sess-c4',
            refName: ref,
            hasDraft: ref !== 'main',
            unsavedBeats: 1,
            mainBeatId: 'b-main',
            mainTreeSha256: 'tree-main-1',
            draftBeatId: `b-${ref}`,
            draftTreeSha256: tree,
            changedPaths: [{ path: 'pc/card.pc', changeKind: 'modified', sha256: tree }],
            pcFiles: ['card.pc'],
            designerReady: true,
            designerProvider: 'local',
            designerModel: 'none',
          }),
          { status: 200, headers: { 'content-type': 'application/json' } },
        );
      }
      if (url.includes('/draft/compile-pc')) {
        const body = JSON.parse(String(init?.body ?? '{}')) as { refName: string };
        if (body.refName === 'main') {
          markMainCompileStarted();
          await mainCompileGate;
          return new Response(
            JSON.stringify({
              ok: true,
              pcPath: 'card.pc',
              refName: 'main',
              treeSha256: 'tree-main-1',
              js: 'export const Main = () => null;',
            }),
            { status: 200, headers: { 'content-type': 'application/json' } },
          );
        }
        compileCall += 1;
        if (compileCall === 1) {
          markFirstCompileStarted();
          await firstCompileGate;
          // Return stale T1 while live ref has moved to T2 and been evicted from the 32-entry cache!
          return new Response(
            JSON.stringify({
              ok: true,
              pcPath: 'card.pc',
              refName: 'take/B',
              treeSha256: 'tree-B-T1',
              js: 'export const Card = () => "stale-T1";',
            }),
            { status: 200, headers: { 'content-type': 'application/json' } },
          );
        }
        return new Response(
          JSON.stringify({
            ok: true,
            pcPath: 'card.pc',
            refName: body.refName,
            treeSha256: takeBTree,
            js: `export const Card = () => "${takeBTree}";`,
          }),
          { status: 200, headers: { 'content-type': 'application/json' } },
        );
      }
      return new Response('not found', { status: 404 });
    }) as typeof fetch;

    const ctrl = new DraftOverlayController({
      daemon: {
        endpoint: 'http://127.0.0.1:41996',
        sessionId: 'sess-c4',
        projectRoot: work,
        repoRoot: work,
        token: 'tok-c4',
        spawned: false,
        close: async () => {},
      },
    });
    await ctrl.refreshManifest();

    // 1. Same-name unsubscribe + immediate re-subscribe MUST allocate strictly higher generation!
    await ctrl.refreshManifestForRef('take/same');
    const gen1 = ctrl.getStateSnapshot().overrideSubs['take/same']?.gen ?? 0;
    ctrl.unsubscribeOverrideRef('take/same');
    await ctrl.refreshManifestForRef('take/same');
    const gen2 = ctrl.getStateSnapshot().overrideSubs['take/same']?.gen ?? 0;
    assert.ok(gen2 > gen1, `expected strictly higher generation after re-subscribe (${gen1} -> ${gen2})`);
    ctrl.unsubscribeOverrideRef('take/same');

    // 2. P2-01: Compile take/B at T1; advance take/B to T2 and evict it from 32-entry cache while
    //    T1 compile is suspended -> compile MUST reject stale T1 and retry to T2!
    await ctrl.refreshManifestForRef('take/B');
    const compPromise = ctrl.compilePc('card.pc', undefined, true, 'take/B');
    await firstCompileStarted;
    takeBTree = 'tree-B-T2';
    await ctrl.refreshManifestForRef('take/B');
    // Evict take/B from the 32-entry overrideCache by populating 35 other refs!
    for (let i = 0; i < 35; i++) {
      await ctrl.refreshManifestForRef(`take/evict-${i}`);
    }
    assert.equal(ctrl.getStateSnapshot().cachedRefs.includes('take/B'), false, 'take/B must be evicted from 32-entry cache');
    releaseFirstCompile();
    const res = await compPromise;
    assert.equal(res.ok, true);
    assert.equal(
      res.treeSha256,
      'tree-B-T2',
      'P2-01: cache eviction must NEVER allow stale T1 to pass live revision check!',
    );

    // 3. P2-02: Explicit ?take=main compile retired by clearOverrideRefSubscriptions() MUST fail closed
    //    and clear watchingExplicitMain!
    const mainCompPromise = ctrl.compilePc('card.pc', undefined, true, 'main');
    await mainCompileStarted;
    assert.equal(ctrl.getStateSnapshot().watchingExplicitMain, true);
    ctrl.clearOverrideRefSubscriptions();
    assert.equal(ctrl.getStateSnapshot().watchingExplicitMain, false);
    releaseMainCompile();
    const mainRes = await mainCompPromise;
    assert.equal(mainRes.ok, false, 'P2-02: retired explicit-main compile must fail closed!');
  } finally {
    globalThis.fetch = origFetch;
    fs.rmSync(work, { recursive: true, force: true });
  }
});

test('C6 P1-10 + P1-11 + P1-13 + P2-01 + P2-02: live-manifest SSE cursor resumption, delayed discard after recreate, disk-mode explicit default-Take compile, true LRU, and 256 compileCache cap', async () => {
  const work = fs.mkdtempSync(path.join(os.tmpdir(), 'dotwork-c6-overlay-'));
  const origFetch = globalThis.fetch;
  try {
    let seenLiveManifestSince: string[] = [];
    let liveManifestCalls = 0;

    globalThis.fetch = (async (input: string | URL | Request, init?: RequestInit) => {
      const url = typeof input === 'string' ? input : input instanceof URL ? input.toString() : input.url;
      if (url.includes('/draft/live-manifest')) {
        liveManifestCalls += 1;
        const since = new URL(url).searchParams.get('since') ?? '';
        seenLiveManifestSince.push(since);
        const enc = new TextEncoder();
        const stream = new ReadableStream<Uint8Array>({
          start(controller) {
            if (liveManifestCalls === 1) {
              const frame = JSON.stringify({
                type: 'replace',
                cursor: 'hmac-cur-1',
                value: {
                  sessionId: 'sess-c6',
                  refName: 'take/live-bar/default',
                  hasDraft: true,
                  unsavedBeats: 1,
                  mainBeatId: 'b-main',
                  mainTreeSha256: 'tree-main-1',
                  draftBeatId: 'b-lv-1',
                  draftTreeSha256: 'tree-lv-1',
                  changedPaths: [{ path: 'pc/card.pc', changeKind: 'modified', sha256: 'tree-lv-1' }],
                  pcFiles: ['card.pc'],
                  designerReady: true,
                  designerProvider: 'local',
                  designerModel: 'none',
                },
              });
              controller.enqueue(enc.encode(`data: ${frame}\n\n`));
              // Close stream to force cursor-resumed reconnect with `?since=hmac-cur-1`!
              controller.close();
            } else {
              controller.enqueue(enc.encode(`data: ${JSON.stringify({ type: 'revoke' })}\n\n`));
              controller.close();
            }
          },
        });
        return new Response(stream, {
          status: 200,
          headers: { 'content-type': 'text/event-stream' },
        });
      }
      if (url.includes('/events')) {
        const enc = new TextEncoder();
        const stream = new ReadableStream<Uint8Array>({
          start(controller) {
            // Delayed discard for take/reborn while manifest already reports hasDraft=true!
            controller.enqueue(
              enc.encode(
                `event: live_draft_discarded\ndata: ${JSON.stringify({
                  eventType: 'live_draft_discarded',
                  payload: { refName: 'take/reborn', treeSha256: 'tree-old' },
                })}\n\n`,
              ),
            );
            // Keep open briefly until aborted
          },
        });
        return new Response(stream, {
          status: 200,
          headers: { 'content-type': 'text/event-stream' },
        });
      }
      if (url.includes('/draft/manifest')) {
        const ref = new URL(url).searchParams.get('ref') ?? 'take/live-bar/default';
        return new Response(
          JSON.stringify({
            sessionId: 'sess-c6',
            refName: ref,
            hasDraft: true,
            unsavedBeats: 1,
            mainBeatId: 'b-main',
            mainTreeSha256: 'tree-main-1',
            draftBeatId: `b-${ref}`,
            draftTreeSha256: `tree-${ref}`,
            changedPaths: [{ path: 'pc/card.pc', changeKind: 'modified', sha256: `tree-${ref}` }],
            pcFiles: ['card.pc'],
            designerReady: true,
            designerProvider: 'local',
            designerModel: 'none',
          }),
          { status: 200, headers: { 'content-type': 'application/json' } },
        );
      }
      if (url.includes('/draft/compile-pc')) {
        const body = JSON.parse(String(init?.body ?? '{}')) as { refName: string; pcPath: string };
        return new Response(
          JSON.stringify({
            ok: true,
            pcPath: body.pcPath,
            refName: body.refName,
            treeSha256: `tree-${body.refName}`,
            js: `export const X = "${body.pcPath}";`,
          }),
          { status: 200, headers: { 'content-type': 'application/json' } },
        );
      }
      return new Response('not found', { status: 404 });
    }) as typeof fetch;

    const ctrl = new DraftOverlayController({
      daemon: {
        endpoint: 'http://127.0.0.1:41997',
        sessionId: 'sess-c6',
        projectRoot: work,
        repoRoot: work,
        token: 'tok-c6',
        spawned: false,
        close: async () => {},
      },
    });
    await ctrl.refreshManifest();

    // 1. C6 P1-13: Global mode is 'disk', explicit `?take=take/live-bar/default` MUST still compile
    //    against the Take's own tree SHA instead of main's tree SHA!
    await ctrl.setCompareMode('disk');
    const explicitDefaultComp = await ctrl.compilePc('card.pc', undefined, true, 'take/live-bar/default');
    assert.equal(explicitDefaultComp.ok, true, `P1-13 failed: ${explicitDefaultComp.error}`);
    assert.equal(explicitDefaultComp.treeSha256, 'tree-take/live-bar/default');

    // 2. C6 P2-01: True LRU — populate 32 refs (`take/lru-0`..`take/lru-31`), refresh `take/lru-0`,
    //    add `take/lru-32` -> `take/lru-1` (oldest untouched) MUST evict, `take/lru-0` MUST stay!
    for (let i = 0; i < 32; i++) {
      await ctrl.refreshManifestForRef(`take/lru-${i}`);
    }
    await ctrl.refreshManifestForRef('take/lru-0');
    await ctrl.refreshManifestForRef('take/lru-32');
    const lruCached = ctrl.getStateSnapshot().cachedRefs;
    assert.ok(lruCached.includes('take/lru-0'), 'P2-01: refreshed take/lru-0 MUST be promoted and retained by true LRU!');
    assert.ok(!lruCached.includes('take/lru-1'), 'P2-01: oldest untouched take/lru-1 MUST be evicted!');

    // 3. C6 P2-02: Compile 260 distinct files -> internal compileCache MUST cap strictly at 256!
    await ctrl.setCompareMode('draft');
    for (let i = 0; i < 260; i++) {
      const r = await ctrl.compilePc(`file_${i}.pc`, undefined, true, 'take/live-bar/default');
      assert.equal(r.ok, true);
    }
    const cacheSize = ((ctrl as unknown) as { compileCache: Map<string, unknown> }).compileCache.size;
    assert.equal(cacheSize, 256, `P2-02: compileCache must cap strictly at 256, got ${cacheSize}`);

    // 4. C6 P1-10 + P1-11 + C9 P2-06: Start event stream -> `/draft/live-manifest` applies `replace` and
    //    reconnects with `?since=hmac-cur-1`, AND wait 950ms (> 250 + 500ms backoff) so removing `revoke`
    //    genuinely triggers a 3rd call and fails this assertion (valid negative control!).
    await ctrl.refreshManifestForRef('take/reborn');
    ctrl.startEventStream();
    await new Promise((r) => setTimeout(r, 950));
    ctrl.stopEventStream();

    assert.ok(
      seenLiveManifestSince.includes('hmac-cur-1'),
      `P1-10: expected cursor-resumed /draft/live-manifest reconnect with since=hmac-cur-1, saw ${JSON.stringify(seenLiveManifestSince)}`,
    );
    assert.equal(
      liveManifestCalls,
      2,
      `C7 P1-01 + C9 P2-06: real Rust type:'revoke' frame MUST halt reconnect loop past 750ms backoff (expected 2 calls, got ${liveManifestCalls})`,
    );
    assert.ok(
      ctrl.getStateSnapshot().subscribedRefs.includes('take/reborn'),
      'P1-11: delayed live_draft_discarded MUST NOT unsubscribe a recreated Take whose fresh manifest has hasDraft=true!',
    );

    // 5. C9 P2-05: Prototype-colliding ref names (`constructor`, `toString`) MUST work safely!
    await ctrl.refreshManifestForRef('constructor');
    await ctrl.refreshManifestForRef('toString');
    assert.ok(
      ctrl.getStateSnapshot().subscribedRefs.includes('constructor'),
      'C9 P2-05: ref named `constructor` must subscribe without Object.prototype collision',
    );
    assert.ok(
      ctrl.getStateSnapshot().subscribedRefs.includes('toString'),
      'C9 P2-05: ref named `toString` must subscribe without Object.prototype collision',
    );

    // 6. C7 P2-01 + C9 P2-04: Subscription bookkeeping stays UNCONDITIONALLY bounded (<= 512)
    //    BOTH during AND after 520 CONCURRENT in-flight `refreshManifestForRef` calls!
    const concurrentBatch: Promise<unknown>[] = [];
    let peakSubs = 0;
    for (let i = 0; i < 520; i++) {
      concurrentBatch.push(ctrl.refreshManifestForRef(`take/concurrent-bound-${i}`));
      peakSubs = Math.max(peakSubs, ctrl.getStateSnapshot().subscribedCount);
    }
    await Promise.all(concurrentBatch);
    const subCount = ctrl.getStateSnapshot().subscribedCount;
    assert.ok(
      peakSubs <= 512 && subCount <= 512,
      `C9 P2-04: overrideSubs must NEVER exceed 512 even during concurrent bursts (peak=${peakSubs}, settled=${subCount})`,
    );
  } finally {
    globalThis.fetch = origFetch;
    fs.rmSync(work, { recursive: true, force: true });
  }
});

test('C9 P1-09: disk-mode draft replace refreshes stored draft before ack, and delayed CSS patch is dropped on tree mismatch', async () => {
  const work = fs.mkdtempSync(path.join(os.tmpdir(), 'dotwork-c9-p109-'));
  const origFetch = globalThis.fetch;
  try {
    fs.mkdirSync(path.join(work, 'pc'), { recursive: true });
    fs.writeFileSync(path.join(work, 'pc', 'card.pc'), 'public component Card { render div { text "v1" } }\n');

    let serverDraftTree = 'D1';
    let liveManifestCalls = 0;
    const emittedEvents: Array<{ kind: string; treeSha256: string; liveCssPatch?: Record<string, string> }> = [];

    globalThis.fetch = (async (input: string | URL) => {
      const url = String(input);
      if (url.includes('/draft/live-manifest')) {
        liveManifestCalls += 1;
        const enc = new TextEncoder();
        const stream = new ReadableStream<Uint8Array>({
          start(controller) {
            if (liveManifestCalls === 1) {
              serverDraftTree = 'D2';
              const frame = JSON.stringify({
                type: 'replace',
                cursor: 'cur-D2',
                value: {
                  sessionId: 'sess-c9',
                  refName: 'take/live-bar/default',
                  hasDraft: true,
                  unsavedBeats: 2,
                  mainBeatId: 'b-main',
                  mainTreeSha256: 'M1',
                  draftBeatId: 'b-D2',
                  draftTreeSha256: 'D2',
                  changedPaths: [{ path: 'pc/card.pc', changeKind: 'modified', sha256: 'D2' }],
                  pcFiles: ['card.pc'],
                  designerReady: true,
                  designerProvider: 'local',
                  designerModel: 'none',
                },
              });
              controller.enqueue(enc.encode(`data: ${frame}\n\n`));
              controller.enqueue(enc.encode(`data: ${JSON.stringify({ type: 'revoke' })}\n\n`));
              controller.close();
            } else {
              controller.enqueue(enc.encode(`data: ${JSON.stringify({ type: 'revoke' })}\n\n`));
              controller.close();
            }
          },
        });
        return new Response(stream, {
          status: 200,
          headers: { 'content-type': 'text/event-stream' },
        });
      }
      if (url.includes('/events')) {
        const enc = new TextEncoder();
        const stream = new ReadableStream<Uint8Array>({
          start(controller) {
            // Delayed D1 liveCssPatch arriving while server manifest is already at D2!
            controller.enqueue(
              enc.encode(
                `event: live_draft_updated\ndata: ${JSON.stringify({
                  eventType: 'live_draft_updated',
                  payload: {
                    refName: 'take/live-bar/default',
                    treeSha256: 'D1',
                    changedPaths: ['pc/card.pc'],
                    liveCssPatch: { 'card.pc': '.stale-D1 { color: red; }' },
                  },
                })}\n\n`,
              ),
            );
          },
        });
        return new Response(stream, {
          status: 200,
          headers: { 'content-type': 'text/event-stream' },
        });
      }
      if (url.includes('/draft/manifest')) {
        return new Response(
          JSON.stringify({
            sessionId: 'sess-c9',
            refName: 'take/live-bar/default',
            hasDraft: true,
            unsavedBeats: 2,
            mainBeatId: 'b-main',
            mainTreeSha256: 'M1',
            draftBeatId: `b-${serverDraftTree}`,
            draftTreeSha256: serverDraftTree,
            changedPaths: [{ path: 'pc/card.pc', changeKind: 'modified', sha256: serverDraftTree }],
            pcFiles: ['card.pc'],
            designerReady: true,
            designerProvider: 'local',
            designerModel: 'none',
          }),
          { status: 200, headers: { 'content-type': 'application/json' } },
        );
      }
      return new Response('not found', { status: 404 });
    }) as typeof fetch;

    const ctrl = new DraftOverlayController({
      daemon: {
        endpoint: 'http://127.0.0.1:41998',
        sessionId: 'sess-c9',
        projectRoot: work,
        repoRoot: work,
        token: 'tok-c9',
        spawned: false,
        close: async () => {},
      },
    });
    ctrl.onUpdate((ev) => emittedEvents.push(ev));

    // Initial manifest at D1, then switch to disk mode
    await ctrl.refreshManifest();
    assert.equal(ctrl.getManifest()?.draftTreeSha256, 'D1');
    await ctrl.setCompareMode('disk');

    // Start event stream while in disk mode -> LiveView `replace` delivers D2!
    ctrl.startEventStream();
    await new Promise((r) => setTimeout(r, 250));
    ctrl.stopEventStream();

    // Switching back to draft mode MUST immediately present D2 (NOT stale D1)!
    const restored = await ctrl.setCompareMode('draft');
    assert.equal(
      restored.treeSha256,
      'D2',
      `C9 P1-09: returning to draft mode after disk-mode replace MUST see D2, got ${restored.treeSha256}`,
    );

    // Delayed D1 liveCssPatch arriving while refreshed manifest is D2 MUST be dropped (never labeled D2)!
    const draftUpdatedWithPatch = emittedEvents.find(
      (e) => e.kind === 'draft_updated' && e.treeSha256 === 'D2' && e.liveCssPatch !== undefined,
    );
    assert.equal(
      draftUpdatedWithPatch,
      undefined,
      `C9 P1-09: stale D1 liveCssPatch MUST NEVER be emitted under treeSha256=D2: ${JSON.stringify(draftUpdatedWithPatch)}`,
    );
  } finally {
    globalThis.fetch = origFetch;
    fs.rmSync(work, { recursive: true, force: true });
  }
});
