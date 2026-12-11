import assert from 'node:assert/strict';
import { describe, it } from 'node:test';
import {
  buildQuickFindIndex,
  inferItemBuckets,
  searchQuickFindIndex,
  type SearchableQuickFindItem,
} from '../src/views/modals/quickFindIndex.ts';

const SAMPLE_ITEMS: SearchableQuickFindItem[] = [
  {
    id: 'cmd:readability',
    kind: 'command',
    name: 'Readability Standard',
    path: 'dotwork.toml',
    buckets: ['a11y', 'colors', 'craft'],
    keywords: ['contrast', 'wcag', 'apca', 'a11y'],
    description: 'Cycle WCAG 2.1 AA / APCA perceptual contrast standard.',
  },
  {
    id: 'cmd:media-scrims',
    kind: 'command',
    name: 'Media & Shader Scrims',
    path: 'dotwork.toml',
    buckets: ['a11y', 'colors', 'craft'],
    keywords: ['scrim', 'glass', 'shader'],
    description: 'Auto-protect text over gradients, glass, and shaders.',
  },
  {
    id: 'cmd:properties',
    kind: 'command',
    name: 'Properties Inspector',
    path: 'Studio · Right Panel',
    buckets: ['properties', 'workspace'],
    keywords: ['inspector', 'styles'],
  },
  {
    id: 'tok:accent',
    kind: 'token',
    name: 'kt.accent',
    path: 'kit-tokens.pc',
    tokenValue: '#85aed1',
  },
  {
    id: 'tok:radiusMd',
    kind: 'token',
    name: 'kt.radiusMd',
    path: 'kit-tokens.pc',
    tokenValue: '12px',
  },
  {
    id: 'tok:fontMono',
    kind: 'token',
    name: 'kt.fontMono',
    path: 'kit-tokens.pc',
    tokenValue: '"Geist Mono", monospace',
  },
  {
    id: 'comp:IconSliders',
    kind: 'component',
    name: 'IconSliders',
    path: 'icons.pc',
  },
  {
    id: 'comp:HeroCard',
    kind: 'component',
    name: 'HeroCard',
    path: 'home.pc',
  },
];

describe('quickFindIndex semantic buckets & multi-word search', () => {
  it('auto-infers semantic buckets for tokens and icons without manual tagging', () => {
    assert.deepEqual(
      new Set(inferItemBuckets(SAMPLE_ITEMS[3]!)),
      new Set(['properties', 'colors']),
    );
    assert.deepEqual(
      new Set(inferItemBuckets(SAMPLE_ITEMS[4]!)),
      new Set(['properties', 'layout']),
    );
    assert.deepEqual(
      new Set(inferItemBuckets(SAMPLE_ITEMS[5]!)),
      new Set(['properties', 'typography']),
    );
    assert.deepEqual(new Set(inferItemBuckets(SAMPLE_ITEMS[6]!)), new Set(['icons']));
  });

  it('expands bucket keywords like "a11y" and "properties" across commands and tokens', () => {
    const idx = buildQuickFindIndex(SAMPLE_ITEMS);

    const a11yIds = searchQuickFindIndex(idx, 'a11y').map((r) => r.item.id);
    assert.ok(a11yIds.includes('cmd:readability'));
    assert.ok(a11yIds.includes('cmd:media-scrims'));
    assert.ok(!a11yIds.includes('comp:HeroCard'));

    const propIds = searchQuickFindIndex(idx, 'properties').map((r) => r.item.id);
    assert.ok(propIds.includes('cmd:properties'));
    assert.ok(propIds.includes('tok:accent'));
    assert.ok(propIds.includes('tok:radiusMd'));
    assert.ok(propIds.includes('tok:fontMono'));
    assert.ok(!propIds.includes('comp:HeroCard'));
  });

  it('intersects multi-word queries across buckets and item names', () => {
    const idx = buildQuickFindIndex(SAMPLE_ITEMS);

    const scrimHits = searchQuickFindIndex(idx, 'a11y scrim').map((r) => r.item.id);
    assert.deepEqual(scrimHits, ['cmd:media-scrims']);

    const radiusHits = searchQuickFindIndex(idx, 'properties radius').map((r) => r.item.id);
    assert.deepEqual(radiusHits, ['tok:radiusMd']);

    const colorHits = searchQuickFindIndex(idx, 'colors accent').map((r) => r.item.id);
    assert.deepEqual(colorHits, ['tok:accent']);
  });

  it('always ranks direct name matches ahead of broad bucket matches', () => {
    const idx = buildQuickFindIndex(SAMPLE_ITEMS);
    const hits = searchQuickFindIndex(idx, 'properties');
    assert.equal(hits[0]?.item.id, 'cmd:properties');
  });
});
