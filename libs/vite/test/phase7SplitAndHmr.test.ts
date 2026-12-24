import assert from 'node:assert/strict';
import { describe, it } from 'node:test';

import { PcDepGraph, resolveMountIdentity } from '../src/index.ts';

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
});
