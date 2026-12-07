import assert from 'node:assert/strict';
import { describe, it } from 'node:test';
import {
  encodePcControlId,
  parsePcControlId,
  type PcControlTarget,
} from '../src/session/pcControlId.ts';
import { extractPcTokenChips } from '../src/session/pcExpr.ts';
import type { PcGraphInterface } from '../src/session/types.ts';

describe('pcControlId codec', () => {
  const cases: Array<[PcControlTarget, string]> = [
    [{ kind: 'prop', prop: 'elevation', path: [] }, 'pc.prop:elevation'],
    [{ kind: 'prop', prop: 'border', path: ['width'] }, 'pc.prop:border.width'],
    [{ kind: 'arg', arg: 'badge', path: ['tone'] }, 'pc.arg:badge.tone'],
    [{ kind: 'optprop', prop: 'border' }, 'pc.optprop:border'],
    [{ kind: 'optarg', arg: 'border' }, 'pc.optarg:border'],
    [
      { kind: 'unionprop', prop: 'layout', discriminator: 'display' },
      'pc.unionprop:layout:display',
    ],
    [
      { kind: 'unionarg', arg: 'layout', discriminator: 'display' },
      'pc.unionarg:layout:display',
    ],
  ];

  it('round-trips every PcControlTarget kind losslessly', () => {
    for (const [target, expectedId] of cases) {
      const encoded = encodePcControlId(target);
      assert.equal(encoded, expectedId);
      assert.deepEqual(parsePcControlId(encoded), target);
    }
  });

  it('returns null for non-pc or malformed control IDs', () => {
    assert.equal(parsePcControlId('html.style.layout.display'), null);
    assert.equal(parsePcControlId('pc.unionarg:missingColon'), null);
    assert.equal(parsePcControlId('pc.prop:'), null);
  });
});

describe('extractPcTokenChips with canonical compiler TokenCategory', () => {
  it('buckets tokens using compiler-provided category and emits refPath var() references', () => {
    const iface = {
      entry: 'card.pc',
      target: 'html',
      tokens: [
        {
          name: 'theme-accent',
          refPath: 'theme.accent',
          typeName: 'color',
          category: 'color',
          inferredType: { kind: 'color' },
          value: '#52ffd8',
        },
        {
          name: 'theme-pill',
          refPath: 'theme.pill',
          typeName: 'number',
          category: 'radius',
          inferredType: { kind: 'number', unit: 'px' },
          value: '999px',
        },
        {
          name: 'theme-gapMd',
          refPath: 'theme.gapMd',
          typeName: 'number',
          category: 'spacing',
          inferredType: { kind: 'number', unit: 'px' },
          value: '16px',
        },
      ],
      components: [],
      variants: [],
      tokenDependents: {},
    } as unknown as PcGraphInterface;

    const chips = extractPcTokenChips(iface);
    assert.deepEqual(chips.colors, [
      { name: 'theme-accent', value: '#52ffd8', ref: 'var(theme.accent)' },
    ]);
    assert.deepEqual(chips.radii, [
      { name: 'theme-pill', value: '999px', ref: 'var(theme.pill)' },
    ]);
    assert.deepEqual(chips.lengths, [
      { name: 'theme-gapMd', value: '16px', ref: 'var(theme.gapMd)' },
    ]);
  });
});
