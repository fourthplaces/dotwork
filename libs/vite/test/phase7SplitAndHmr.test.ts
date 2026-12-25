import assert from 'node:assert/strict';
import { EventEmitter } from 'node:events';
import fs from 'node:fs';
import http from 'node:http';
import os from 'node:os';
import path from 'node:path';
import { describe, it } from 'node:test';

import type { DraftOverlayController } from '@dotwork/bundler-core';
import { createHmrRouter, type ServedJsEntry } from '../src/hmrRouter.ts';
import { hashText } from '../src/moduleCompiler.ts';
import {
  dotworkServe,
  PcDepGraph,
  resolveMountIdentity,
  type ViteDevServerLike,
  type ViteModuleNodeLike,
} from '../src/index.ts';

describe('Phase 7 Vite 7-module split: PcDepGraph & 4-identity HMR (Gates A21 & A22)', () => {
  it('Gate A22: compiler-resolved PcDepGraph isolates identical .pc paths across distinct Takes', () => {
    const graph = new PcDepGraph();
    // Same `page.pc` depends on `tokens-a.pc` on `take/a`, and `tokens-b.pc` on `take/b`.
    graph.record('take/a', 'page.pc', ['tokens-a.pc']);
    graph.record('take/a', 'shell.pc', ['page.pc']);
    graph.record('take/b', 'page.pc', ['tokens-b.pc']);

    const affectedOnA = graph.expandTransitiveDependents('take/a', new Set(['tokens-a.pc']));
    assert.deepEqual(Array.from(affectedOnA).sort(), ['page.pc', 'shell.pc', 'tokens-a.pc']);

    // Mutating `tokens-a.pc` on `take/b` MUST NOT transitively trigger `page.pc` or `shell.pc`!
    const affectedOnB = graph.expandTransitiveDependents('take/b', new Set(['tokens-a.pc']));
    assert.deepEqual(Array.from(affectedOnB).sort(), ['tokens-a.pc']);

    // Mutating `tokens-b.pc` on `take/b` triggers ONLY `take/b`'s `page.pc` (NOT `shell.pc` from `take/a`)!
    const affectedOnB2 = graph.expandTransitiveDependents('take/b', new Set(['tokens-b.pc']));
    assert.deepEqual(Array.from(affectedOnB2).sort(), ['page.pc', 'tokens-b.pc']);
  });

  it('Gate A21: resolveMountIdentity distinguishes all 4 mount identities cleanly', () => {
    const def = 'take/live-bar/default';
    assert.equal(resolveMountIdentity(undefined, def), 'implicit-default');
    assert.equal(resolveMountIdentity('', def), 'implicit-default');
    assert.equal(resolveMountIdentity('main', def), 'explicit-main');
    assert.equal(resolveMountIdentity(def, def), 'explicit-default-take');
    assert.equal(resolveMountIdentity('take/other', def), 'foreign-take');
  });

  it('Gate A21 (Audit P1-5): pinned ?take=<default> receives js-update when draft structure changes in global disk mode', async () => {
    const defaultRef = 'take/live-bar/default';
    const cardAbs = '/tmp/proj/pc/card.pc';
    const implicitMod: ViteModuleNodeLike = {
      id: cardAbs,
      file: cardAbs,
      url: '/pc/card.pc',
      type: 'js',
      isSelfAccepting: true,
      importers: new Set(),
    };
    const pinnedMod: ViteModuleNodeLike = {
      id: `${cardAbs}?take=${encodeURIComponent(defaultRef)}`,
      file: cardAbs,
      url: `/pc/card.pc?take=${encodeURIComponent(defaultRef)}`,
      type: 'js',
      isSelfAccepting: true,
      importers: new Set(),
    };

    const wsPayloads: Array<Record<string, unknown>> = [];
    const invalidatedIds: string[] = [];
    const idMap = new Map<string, ViteModuleNodeLike>([
      [implicitMod.id!, implicitMod],
      [pinnedMod.id!, pinnedMod],
    ]);
    const server: ViteDevServerLike = {
      config: { root: '/tmp/proj' },
      middlewares: { use: () => {} },
      moduleGraph: {
        idToModuleMap: idMap,
        getModulesByFile: (file: string) =>
          file === cardAbs ? new Set([implicitMod, pinnedMod]) : undefined,
        getModuleById: (id: string) => idMap.get(id),
        invalidateModule: (mod: ViteModuleNodeLike) => {
          if (mod.id) invalidatedIds.push(mod.id);
        },
      },
      ws: {
        send: (payload: Record<string, unknown>) => {
          wsPayloads.push(payload);
        },
      },
    };

    const fakeOverlay = {
      refName: defaultRef,
      pcDir: '/tmp/proj/pc',
      pcDirs: ['/tmp/proj/pc'],
      getMode: () => 'disk' as const,
      effectiveRefName: () => 'main',
      effectiveTreeSha: () => 'main-tree-1',
      getManifest: () => ({
        hasDraft: true,
        mainTreeSha256: 'main-tree-1',
        draftTreeSha256: 'draft-tree-2',
        pcFiles: ['card.pc'],
      }),
      resolvePcAbsPaths: (pcRel: string) => [`/tmp/proj/pc/${pcRel}`],
      resolvePcTarget: (abs: string) =>
        abs.split('?')[0] === cardAbs ? { pcRel: 'card.pc', kind: 'tsx' as const } : null,
      compilePc: async (_pcRel: string, _cssImport?: string, _prov?: boolean, refOverride?: string) => {
        if (refOverride === defaultRef) {
          return {
            ok: true,
            pcPath: 'card.pc',
            refName: defaultRef,
            treeSha256: 'draft-tree-2',
            tsx: 'export function Card() { return "NEW_DRAFT_STRUCTURE"; }',
            css: '.card { color: red; }',
          };
        }
        return {
          ok: true,
          pcPath: 'card.pc',
          refName: 'main',
          treeSha256: 'main-tree-1',
          tsx: 'export function Card() { return "MAIN_DISK_STRUCTURE"; }',
          css: '.card { color: blue; }',
        };
      },
    } as unknown as DraftOverlayController;

    const lastServedJs = new Map<string, ServedJsEntry>([
      [
        'implicit-default|/tmp/proj/pc|card.pc',
        {
          hash: hashText('export function Card() { return "MAIN_DISK_STRUCTURE"; }'),
          cssImportPath: './card.pc.css',
          isDirectPc: true,
          mountIdentity: 'implicit-default',
          resolvedRef: 'main',
        },
      ],
      [
        'explicit-default-take|/tmp/proj/pc|card.pc',
        {
          hash: hashText('export function Card() { return "OLD_DRAFT_STRUCTURE"; }'),
          cssImportPath: `./card.pc.css?take=${encodeURIComponent(defaultRef)}`,
          isDirectPc: true,
          mountIdentity: 'explicit-default-take',
          resolvedRef: defaultRef,
        },
      ],
    ]);

    const depGraph = new PcDepGraph();
    const router = createHmrRouter({
      hmrProducerEpoch: 'epoch-1',
      getRootDir: () => '/tmp/proj',
      getOverlay: () => fakeOverlay,
      lastServedJs,
      depGraph,
    });

    await router.enqueueSurgicalHmr(server, {
      kind: 'draft_updated',
      mode: 'disk',
      refName: defaultRef,
      changedPaths: ['pc/card.pc'],
      treeSha256: 'draft-tree-2',
      sessionId: 'sess-1',
    });

    const jsUpdatePayload = wsPayloads.find(
      (p) =>
        p.type === 'update' &&
        Array.isArray(p.updates) &&
        (p.updates as Array<{ type: string; path: string }>).some(
          (u) => u.type === 'js-update' && u.path === pinnedMod.url,
        ),
    );
    assert.ok(
      jsUpdatePayload,
      `expected js-update for pinned ?take=${defaultRef} module in global disk mode; got ${JSON.stringify(wsPayloads)}`,
    );
    assert.ok(
      invalidatedIds.includes(pinnedMod.id!),
      'pinned ?take=<default> module must be invalidated',
    );
    assert.ok(
      !invalidatedIds.includes(implicitMod.id!),
      'implicit-default module tracking main in disk mode must NOT be spuriously invalidated on draft-only edit',
    );
  });

  it('draft_discarded expands transitive dependents BEFORE clearing depGraph', async () => {
    const defaultRef = 'take/live-bar/default';
    const cardAbs = '/tmp/proj/pc/card.pc';
    const tokensAbs = '/tmp/proj/pc/tokens.pc';
    const cardMod: ViteModuleNodeLike = {
      id: cardAbs,
      file: cardAbs,
      url: '/pc/card.pc',
      type: 'js',
      isSelfAccepting: true,
      importers: new Set(),
    };
    const invalidatedIds: string[] = [];
    const idMap = new Map<string, ViteModuleNodeLike>([[cardAbs, cardMod]]);
    const server: ViteDevServerLike = {
      config: { root: '/tmp/proj' },
      middlewares: { use: () => {} },
      moduleGraph: {
        idToModuleMap: idMap,
        getModulesByFile: (file: string) =>
          file === cardAbs ? new Set([cardMod]) : undefined,
        getModuleById: (id: string) => idMap.get(id),
        invalidateModule: (mod: ViteModuleNodeLike) => {
          if (mod.id) invalidatedIds.push(mod.id);
        },
      },
      ws: { send: () => {} },
    };
    const fakeOverlay = {
      refName: defaultRef,
      pcDir: '/tmp/proj/pc',
      pcDirs: ['/tmp/proj/pc'],
      getMode: () => 'draft' as const,
      effectiveRefName: () => defaultRef,
      effectiveTreeSha: () => 'main-tree-1',
      getManifest: () => ({
        hasDraft: false,
        mainTreeSha256: 'main-tree-1',
        draftTreeSha256: null,
        pcFiles: ['tokens.pc', 'card.pc'],
      }),
      resolvePcAbsPaths: (pcRel: string) => [`/tmp/proj/pc/${pcRel}`],
      resolvePcTarget: (abs: string) =>
        abs === cardAbs
          ? { pcRel: 'card.pc', kind: 'tsx' as const }
          : abs === tokensAbs
            ? { pcRel: 'tokens.pc', kind: 'tsx' as const }
            : null,
      compilePc: async (pcRel: string) => ({
        ok: true,
        pcPath: pcRel,
        refName: 'main',
        treeSha256: 'main-tree-1',
        tsx: `export function ${pcRel === 'card.pc' ? 'Card' : 'Tokens'}() { return "REVERTED"; }`,
        css: '.x { color: black; }',
      }),
    } as unknown as DraftOverlayController;

    const depGraph = new PcDepGraph();
    depGraph.record(defaultRef, 'card.pc', ['tokens.pc']);
    const router = createHmrRouter({
      hmrProducerEpoch: 'epoch-1',
      getRootDir: () => '/tmp/proj',
      getOverlay: () => fakeOverlay,
      lastServedJs: new Map(),
      depGraph,
    });

    await router.enqueueSurgicalHmr(server, {
      kind: 'draft_discarded',
      mode: 'draft',
      refName: defaultRef,
      changedPaths: ['pc/tokens.pc'],
      treeSha256: 'main-tree-1',
      sessionId: 'sess-1',
    });

    assert.ok(
      invalidatedIds.includes(cardAbs),
      'discarding tokens.pc must invalidate dependent card.pc before depGraph is cleared',
    );
    assert.deepEqual(
      Array.from(depGraph.expandTransitiveDependents(defaultRef, new Set(['tokens.pc']))),
      ['tokens.pc'],
      'depGraph must clear discarded ref after expanding dependents',
    );
  });

  it('session_closed detaches old controller and re-attaches HMR listener after reconnect', async () => {
    const tmpDir = fs.mkdtempSync(path.join(os.tmpdir(), 'dw_vite_reconnect_'));
    const pcDir = path.join(tmpDir, 'pc');
    fs.mkdirSync(pcDir, { recursive: true });
    const cardAbs = path.join(pcDir, 'card.pc');
    fs.writeFileSync(cardAbs, 'target html\npublic component Card { render div { text "v1" } }\n');

    let openCount = 0;
    let sseOpenCount = 0;
    let sseCloseCount = 0;
    const sseStreams: http.ServerResponse[] = [];
    let currentSessionId = 'sess-1';
    let currentTree = 'tree-1';
    let currentTsx = 'export function Card() { return "v1"; }';
    let goneSessionId: string | null = null;
    let seen404ForOldSession = false;

    const mockServer = http.createServer((req, res) => {
      const url = new URL(req.url ?? '/', 'http://127.0.0.1');
      if (req.method === 'GET' && url.pathname === '/api/dotwork/health') {
        res.writeHead(200, { 'content-type': 'application/json' });
        res.end(JSON.stringify({ ok: true }));
        return;
      }
      if (req.method === 'GET' && url.pathname === '/api/dotwork/sessions') {
        res.writeHead(200, { 'content-type': 'application/json' });
        res.end(JSON.stringify({ ok: true, sessions: [] }));
        return;
      }
      if (req.method === 'POST' && url.pathname === '/api/dotwork/sessions') {
        openCount += 1;
        currentSessionId = `sess-${openCount}`;
        res.writeHead(200, { 'content-type': 'application/json' });
        res.end(JSON.stringify({ ok: true, sessionId: currentSessionId }));
        return;
      }
      if (req.method === 'GET' && url.pathname.endsWith('/draft/manifest')) {
        res.writeHead(200, { 'content-type': 'application/json' });
        res.end(
          JSON.stringify({
            ok: true,
            sessionId: currentSessionId,
            refName: 'take/live-bar/default',
            hasDraft: true,
            mainTreeSha256: 'main-1',
            draftTreeSha256: currentTree,
            pcDir,
            pcDirs: [pcDir],
            pcFiles: ['card.pc'],
            changedPaths: [{ path: 'pc/card.pc', changeKind: 'modified' }],
          }),
        );
        return;
      }
      if (req.method === 'GET' && url.pathname.endsWith('/events')) {
        if (goneSessionId && url.pathname.includes(`/${goneSessionId}/events`)) {
          seen404ForOldSession = true;
          res.writeHead(404, { 'content-type': 'application/json' });
          res.end(JSON.stringify({ ok: false, error: 'Session not found' }));
          return;
        }
        sseOpenCount += 1;
        res.writeHead(200, {
          'content-type': 'text/event-stream',
          'cache-control': 'no-cache',
          connection: 'keep-alive',
        });
        res.write(': connected\n\n');
        sseStreams.push(res);
        req.on('close', () => {
          sseCloseCount += 1;
        });
        return;
      }
      if (req.method === 'POST' && url.pathname.endsWith('/draft/compile-pc')) {
        res.writeHead(200, { 'content-type': 'application/json' });
        res.end(
          JSON.stringify({
            ok: true,
            pcPath: 'card.pc',
            refName: 'take/live-bar/default',
            treeSha256: currentTree,
            tsx: currentTsx,
            css: '.card { color: blue; }',
          }),
        );
        return;
      }
      res.writeHead(404);
      res.end();
    });

    await new Promise<void>((resolve) => mockServer.listen(0, '127.0.0.1', resolve));
    const addr = mockServer.address() as { port: number };
    const endpoint = `http://127.0.0.1:${addr.port}`;

    const wsPayloads: Array<Record<string, unknown>> = [];
    const cardMod: ViteModuleNodeLike = {
      id: cardAbs,
      file: cardAbs,
      url: '/pc/card.pc',
      type: 'js',
      isSelfAccepting: true,
      importers: new Set(),
    };
    const idMap = new Map<string, ViteModuleNodeLike>([[cardAbs, cardMod]]);
    const httpEmitter = new EventEmitter();
    const middlewares: Array<{
      prefix: string;
      fn: (req: http.IncomingMessage, res: http.ServerResponse, next: () => void) => void;
    }> = [];
    const viteServer: ViteDevServerLike = {
      config: { root: tmpDir },
      httpServer: httpEmitter,
      middlewares: {
        use: (
          prefix: string,
          fn: (req: http.IncomingMessage, res: http.ServerResponse, next: () => void) => void,
        ) => {
          middlewares.push({ prefix, fn });
        },
      },
      moduleGraph: {
        idToModuleMap: idMap,
        getModulesByFile: (file: string) => (file === cardAbs ? new Set([cardMod]) : undefined),
        getModuleById: (id: string) => idMap.get(id),
        invalidateModule: () => {},
      },
      ws: {
        send: (payload: Record<string, unknown>) => {
          wsPayloads.push(payload);
        },
      },
    };

    try {
      const plugin = dotworkServe({ project: tmpDir, endpoint, importGitHistory: false });
      await plugin.configureServer?.(viteServer);

      const waitFor = async (pred: () => boolean, label: string) => {
        const start = Date.now();
        while (!pred()) {
          if (Date.now() - start > 3000) throw new Error(`Timed out waiting for ${label}`);
          await new Promise((r) => setTimeout(r, 15));
        }
      };

      await waitFor(() => sseOpenCount === 1, 'initial SSE connection');
      assert.equal(openCount, 1);

      // 1. Server closes session -> emits session_closed SSE frame
      sseStreams[0]!.write('event: session_closed\ndata: {"reason":"closed"}\n\n');
      await waitFor(() => sseCloseCount >= 1, 'first SSE stream teardown on session_closed');

      // 2. Next load triggers ensureOverlay() reconnect on a brand-new controller
      currentTree = 'tree-2';
      currentTsx = 'export function Card() { return "v2"; }';
      const loaded = await plugin.load?.(cardAbs);
      assert.ok(typeof loaded === 'string' && loaded.includes('v2'));
      await waitFor(() => sseOpenCount === 2, 'reconnected SSE connection');
      assert.equal(openCount, 2);

      // 3. Emit pc_updated on the SECOND controller's SSE stream -> HMR MUST still fire!
      currentTree = 'tree-3';
      currentTsx = 'export function Card() { return "v3"; }';
      wsPayloads.length = 0;
      sseStreams[1]!.write(
        `event: pc_updated\ndata: ${JSON.stringify({
          eventType: 'pc_updated',
          payload: {
            changedPaths: ['pc/card.pc'],
          },
          sessionId: currentSessionId,
        })}\n\n`,
      );
      await waitFor(
        () =>
          wsPayloads.some(
            (p) =>
              p.type === 'update' &&
              Array.isArray(p.updates) &&
              (p.updates as Array<{ path: string }>).some((u) => u.path === '/pc/card.pc'),
          ),
        'surgical HMR update after session_closed reconnect',
      );

      // 4. Simulate hard daemon restart: drop stream and return 404 for the old session ID on /events
      const oldSid = currentSessionId;
      goneSessionId = oldSid;
      sseStreams[1]!.end();
      await waitFor(() => sseCloseCount >= 2, 'second SSE stream dropped on daemon restart');
      // After oldSid returns 404 on /events reconnect, overlay detaches -> next load opens sess-3!
      await waitFor(() => seen404ForOldSession, 'overlay observes 404 on stale session /events');
      currentTree = 'tree-4';
      currentTsx = 'export function Card() { return "v4-after-restart"; }';
      const loadedAfterRestart = await plugin.load?.(cardAbs);
      assert.ok(
        typeof loadedAfterRestart === 'string' && loadedAfterRestart.includes('v4-after-restart'),
        'next load after daemon restart 404 must open a fresh session cleanly',
      );
      assert.equal(openCount, 3, `expected fresh session after ${oldSid} disappeared on restart`);
      await waitFor(() => sseOpenCount === 3, 'third SSE connection after daemon restart');

      // 5. Closing Vite server MUST cleanly close the latest SSE stream (no leak)
      httpEmitter.emit('close');
      await waitFor(() => sseCloseCount >= 3, 'latest SSE stream teardown on Vite close');
    } finally {
      httpEmitter.emit('close');
      for (const s of sseStreams) {
        try {
          s.end();
        } catch {}
      }
      mockServer.closeAllConnections?.();
      mockServer.close();
      fs.rmSync(tmpDir, { recursive: true, force: true });
    }
  });
});
