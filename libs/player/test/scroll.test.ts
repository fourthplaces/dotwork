import { describe, it } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { resolve, dirname } from 'node:path';
import { fileURLToPath } from 'node:url';
import { ScrollSpring, resolveCssColor, isCssVarColor, openBytes } from '../src/index.ts';
import { VERT, buildGraph } from '../src/engines/gl.ts';

const here = dirname(fileURLToPath(import.meta.url));
const CURRENTS_DOTWORK = resolve(here, '../../swift/Tests/DotworkPlayerTests/Resources/currents.dotwork');

describe('ScrollSpring', () => {
  it('converges smoothly without overshoot toward target', () => {
    const s = new ScrollSpring(0, 0.14);
    s.setTarget(1);
    let prev = 0;
    let steps = 0;
    while (s.step(1 / 60) && steps < 300) {
      assert.ok(s.value >= prev - 1e-6, `should not reverse: ${s.value} < ${prev}`);
      assert.ok(s.value <= 1 + 1e-6, `should not overshoot 1: ${s.value}`);
      prev = s.value;
      steps++;
    }
    assert.ok(steps > 10 && steps < 180, `expected smooth convergence in 10..180 frames, got ${steps}`);
    assert.equal(s.value, 1);
  });

  it('snaps immediately when smooth <= 0 or snap flag is true', () => {
    const s = new ScrollSpring(0, 0.14);
    s.setTarget(0.75, true);
    assert.equal(s.value, 0.75);
    assert.equal(s.velocity, 0);

    const instant = new ScrollSpring(0, 0);
    instant.setTarget(0.4);
    assert.equal(instant.value, 0.4);
  });
});

describe('resolveCssColor', () => {
  it('resolves var(--name, fallback) when no DOM computed style exists', () => {
    assert.equal(isCssVarColor('var(--brand-ink, #1d1638)'), true);
    assert.equal(isCssVarColor('#1d1638'), false);
    assert.equal(resolveCssColor('var(--brand-ink, #1d1638)'), '#1d1638');
    assert.equal(resolveCssColor('var(--brand-accent, rgb(255, 72, 176))'), '#ff48b0');
    assert.equal(resolveCssColor('#abc'), '#aabbcc');
  });

  it('throws when var(--missing) has no fallback', () => {
    assert.throws(() => resolveCssColor('var(--missing-token)'), RangeError);
  });

  it('rejects circular var() fallback chains without stack overflow', () => {
    assert.throws(() => resolveCssColor('var(--loop, var(--loop))'), /Circular CSS custom property/);
  });
});

describe('WebGL2 VERT <-> Currents GLSL ES 300 parity', () => {
  it('declares matching _vs2fs_location0 output for compiled currents.dotwork', () => {
    assert.ok(VERT.includes('smooth out vec2 _vs2fs_location0;'));
    const bytes = new Uint8Array(readFileSync(CURRENTS_DOTWORK));
    const loaded = openBytes(bytes);
    const graph = buildGraph(loaded.bundle);
    assert.ok(graph, 'currents.dotwork must produce a WebGL2 pass graph');
    assert.ok(graph.nodes.length >= 1);
    const fs = graph.nodes[0]!.glsl;
    assert.ok(fs.includes('_vs2fs_location0'), 'compiled GLSL ES 300 should reference _vs2fs_location0');
  });
});
