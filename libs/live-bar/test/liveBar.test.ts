import assert from 'node:assert/strict';
import test from 'node:test';
import { toLiveHitTarget, type LiveDomHit } from '../src/domTarget.ts';

test('toLiveHitTarget preserves Paperclip provenance and engine sub-layer identity', () => {
  const hit: LiveDomHit = {
    element: {} as Element,
    rect: { x: 10, y: 20, width: 140, height: 40 },
    label: 'PrimaryButton',
    badge: 'button.pc · PrimaryButton',
    isPaperclip: true,
    pcId: 'button.pc#root',
    instId: 'page.pc#cta_1',
    layerId: 'stroke_sky',
    layerLabel: 'Sky Wash',
    engineKind: 'dotwork/brushwork',
    file: 'button.pc',
    nodeId: 'root',
    componentName: 'PrimaryButton',
    tagName: 'button',
    visibleInstances: 2,
    repoReuseCount: 3,
    breadcrumbs: [],
  };

  const target = toLiveHitTarget(hit);
  assert.equal(target.pcId, 'button.pc#root');
  assert.equal(target.instId, 'page.pc#cta_1');
  assert.equal(target.layerId, 'stroke_sky');
  assert.equal(target.layerLabel, 'Sky Wash');
  assert.equal(target.engineKind, 'dotwork/brushwork');
  assert.equal(target.fallback, undefined);
});

test('toLiveHitTarget populates fallback metadata when host DOM element has no pcId', () => {
  const hit: LiveDomHit = {
    element: {} as Element,
    rect: { x: 0, y: 0, width: 80, height: 32 },
    label: 'Submit',
    badge: 'src/Form.tsx:12 · button',
    isPaperclip: false,
    srcHint: 'src/Form.tsx:12',
    tagName: 'button',
    textPreview: 'Submit',
    visibleInstances: 1,
    repoReuseCount: 1,
    breadcrumbs: [],
  };

  const target = toLiveHitTarget(hit);
  assert.equal(target.pcId, undefined);
  assert.deepEqual(target.fallback, {
    label: 'Submit',
    src: 'src/Form.tsx:12',
    tagName: 'button',
    textPreview: 'Submit',
  });
});
