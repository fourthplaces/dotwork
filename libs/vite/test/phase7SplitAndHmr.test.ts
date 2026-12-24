import assert from 'node:assert/strict';
import { describe, it } from 'node:test';

import type { DraftOverlayController } from '@dotwork/bundler-core';
import { createHmrRouter, type ServedJsEntry } from '../src/hmrRouter.ts';
import { hashText } from '../src/moduleCompiler.ts';
import {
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
});
