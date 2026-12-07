import assert from 'node:assert/strict';
import { describe, it } from 'node:test';
import {
  buildHtmlStyleMutation,
  buildHtmlStyleResetMutation,
  buildHtmlStyleSections,
} from '../src/htmlStyleSchema.ts';
import type { PcGraphInterface, PcInspectedNode } from '@dotwork/stage-protocol';

const THEME_IFACE: PcGraphInterface = {
  entry: 'card.pc',
  target: 'html',
  tokens: [
    {
      name: 'theme.accent',
      inferredType: { kind: 'color' },
      typeName: 'color',
      value: '#6095ff',
    },
    {
      name: 'theme.spaceMd',
      inferredType: { kind: 'number', unit: 'px' },
      typeName: 'length',
      value: '16px',
    },
    {
      name: 'theme.radiusLg',
      inferredType: { kind: 'number', unit: 'px' },
      typeName: 'length',
      value: '12px',
    },
  ],
};

function makeNode(
  styles: PcInspectedNode['styles'],
  extra?: Partial<PcInspectedNode>,
): PcInspectedNode {
  return {
    virtId: 'Card/div#root',
    sourceId: 'Card/div#root',
    sourceFile: 'card.pc',
    kind: 'element',
    tag: 'div',
    name: 'root',
    revision: 1,
    args: {},
    styles,
    ...extra,
  };
}

describe('Declarative HTML Style Schema (Slice 4)', () => {
  it('compiles conditional Flex vs Grid layout controls, 2-up W/H size, quad spacing, and token chips', () => {
    const flexNode = makeNode({
      display: { value: 'flex', origin: { kind: 'baseStyle', styleId: 's1' } },
      'flex-direction': { value: 'column', origin: { kind: 'baseStyle', styleId: 's1' } },
      gap: { value: '16px', origin: { kind: 'baseStyle', styleId: 's1' }, tokenRef: 'var(theme.spaceMd)' },
      padding: { value: '12px 16px', origin: { kind: 'baseStyle', styleId: 's1' } },
      'padding-left': { value: '20px', origin: { kind: 'baseStyle', styleId: 's1' } },
      width: { value: '320px', origin: { kind: 'baseStyle', styleId: 's1' } },
      height: { value: '100%', origin: { kind: 'baseStyle', styleId: 's1' } },
      background: { value: 'linear-gradient(90deg, #111, #222)', origin: { kind: 'baseStyle', styleId: 's1' } },
      'border-radius': { value: '12px', origin: { kind: 'baseStyle', styleId: 's1' } },
    });

    const sections = buildHtmlStyleSections(flexNode, THEME_IFACE);
    const byId = Object.fromEntries(sections.map((s) => [s.id, s]));

    // Layout has Flex controls, not Grid controls
    const layoutIds = byId['pc.html.layout'].controls.map((c) => c.id);
    assert.ok(layoutIds.includes('pc.html.flex-direction'));
    assert.ok(layoutIds.includes('pc.html.gap'));
    assert.ok(!layoutIds.includes('pc.html.grid-template-columns'));

    const gapCtrl = byId['pc.html.layout'].controls.find((c) => c.id === 'pc.html.gap');
    assert.equal(gapCtrl?.kind, 'number');
    if (gapCtrl?.kind === 'number') {
      assert.equal(gapCtrl.value, 'var(theme.spaceMd)');
      assert.equal(gapCtrl.tokenChips?.length, 1);
      assert.equal(gapCtrl.tokenChips?.[0].ref, 'var(theme.spaceMd)');
    }

    // Spacing merges shorthand + padding-left override cleanly into quad
    const padCtrl = byId['pc.html.spacing'].controls.find((c) => c.id === 'pc.html.padding');
    assert.equal(padCtrl?.kind, 'quad');
    if (padCtrl?.kind === 'quad') {
      assert.deepEqual(padCtrl.value, { top: 12, right: 16, bottom: 12, left: 20 });
      assert.equal(padCtrl.tokenChips?.[0].name, 'theme.spaceMd');
    }

    // Size pairs W/H via shared rowGroup and preserves % unit on height
    const wCtrl = byId['pc.html.size'].controls.find((c) => c.id === 'pc.html.width');
    const hCtrl = byId['pc.html.size'].controls.find((c) => c.id === 'pc.html.height');
    assert.equal(wCtrl?.rowGroup, 'size-wh');
    assert.equal(hCtrl?.rowGroup, 'size-wh');
    if (hCtrl?.kind === 'number') {
      assert.equal(hCtrl.value, 100);
      assert.equal(hCtrl.unit, '%');
    }

    // Fill preserves gradients inside the unified Figma color+gradient picker (`allowGradient: true`)
    const bgCtrl = byId['pc.html.fill'].controls.find((c) => c.id === 'pc.html.background');
    assert.equal(bgCtrl?.kind, 'color');
    if (bgCtrl?.kind === 'color') {
      assert.equal(bgCtrl.allowGradient, true);
      assert.match(bgCtrl.value, /^linear-gradient\(/);
    }
    const radiusCtrl = byId['pc.html.fill'].controls.find((c) => c.id === 'pc.html.border-radius');
    if (radiusCtrl?.kind === 'number') {
      assert.equal(radiusCtrl.tokenChips?.[0].name, 'theme.radiusLg');
    }

    // Canonical Figma/Webflow section order is preserved consistently on every element
    assert.deepEqual(
      sections.map((s) => s.id),
      [
        'pc.html.layout',
        'pc.html.spacing',
        'pc.html.size',
        'pc.html.position',
        'pc.html.typography',
        'pc.html.fill',
        'pc.html.border',
        'pc.html.effects',
      ],
    );

    // Position stays collapsed by default when static, and Typography exposes full font controls
    assert.equal(byId['pc.html.position'].defaultCollapsed, true);
    const typeIds = byId['pc.html.typography'].controls.map((c) => c.id);
    for (const id of [
      'pc.html.font-family',
      'pc.html.font-weight',
      'pc.html.font-size',
      'pc.html.line-height',
      'pc.html.color',
      'pc.html.text-align',
      'pc.html.letter-spacing',
      'pc.html.font-style',
      'pc.html.text-transform',
      'pc.html.text-decoration',
    ]) {
      assert.ok(typeIds.includes(id), `Expected typography control ${id}`);
    }

    // Border & Effects start as quiet progressive optional sections when unset
    assert.equal(byId['pc.html.border'].optional?.active, false);
    assert.equal(byId['pc.html.border'].controls.length, 0);
    assert.equal(byId['pc.html.effects'].optional?.active, false);
    assert.equal(byId['pc.html.effects'].controls.length, 0);
  });

  it('switches cleanly to Grid controls and activates Border & Effects optional sections', () => {
    const gridNode = makeNode({
      display: { value: 'grid', origin: { kind: 'baseStyle', styleId: 's1' } },
      'grid-template-columns': { value: 'repeat(3, 1fr)', origin: { kind: 'baseStyle', styleId: 's1' } },
      border: { value: '2px dashed #6095ff', origin: { kind: 'baseStyle', styleId: 's1' } },
      transform: { value: 'rotate(30deg)', origin: { kind: 'baseStyle', styleId: 's1' } },
    });

    const sections = buildHtmlStyleSections(gridNode, THEME_IFACE);
    const byId = Object.fromEntries(sections.map((s) => [s.id, s]));

    assert.ok(byId['pc.html.layout'].controls.some((c) => c.id === 'pc.html.grid-template-columns'));
    assert.ok(!byId['pc.html.layout'].controls.some((c) => c.id === 'pc.html.flex-direction'));

    assert.equal(byId['pc.html.border'].optional?.active, true);
    const bw = byId['pc.html.border'].controls.find((c) => c.id === 'pc.html.border.width');
    const bs = byId['pc.html.border'].controls.find((c) => c.id === 'pc.html.border.style');
    const bc = byId['pc.html.border'].controls.find((c) => c.id === 'pc.html.border.color');
    assert.equal(bw?.kind === 'number' ? bw.value : null, 2);
    assert.equal(bs?.kind === 'segmented' ? bs.value : null, 'dashed');
    assert.equal(bc?.kind === 'color' ? bc.value : null, '#6095ff');

    assert.equal(byId['pc.html.effects'].optional?.active, true);
    const rot = byId['pc.html.effects'].controls.find((c) => c.id === 'pc.html.transform.rotate');
    assert.equal(rot?.kind, 'angle');
    if (rot?.kind === 'angle') {
      assert.equal(rot.value, 30);
    }
  });

  it('translates edits and resets into canonical variant-scoped Paperclip AST ops', () => {
    const node = makeNode({
      padding: { value: '12px', origin: { kind: 'baseStyle', styleId: 's1' } },
      'padding-left': { value: '20px', origin: { kind: 'baseStyle', styleId: 's1' } },
      border: { value: '1px solid #333333', origin: { kind: 'baseStyle', styleId: 's1' } },
    });

    // Display emits unquoted CSS keyword
    const displayOps = buildHtmlStyleMutation('pc.html.display', 'flex', {
      node,
      variantCombo: ['hover'],
    });
    assert.deepEqual(displayOps, [
      {
        op: 'setElementStyleDecl',
        elementId: 'Card/div#root',
        variantCombo: ['hover'],
        property: 'display',
        value: { kind: 'keyword', value: 'flex' },
      },
    ]);

    // Quad padding emits minimal 2-value shorthand preserving var(...) token AND clears padding-left longhand
    const padOps = buildHtmlStyleMutation(
      'pc.html.padding',
      { top: 'var(theme.spaceMd)', right: 24, bottom: 'var(theme.spaceMd)', left: 24 },
      { node },
    );
    assert.deepEqual(padOps, [
      {
        op: 'setElementStyleDecl',
        elementId: 'Card/div#root',
        property: 'padding',
        value: {
          kind: 'spaced',
          value: [
            { kind: 'var', value: { segments: ['theme', 'spaceMd'] } },
            { kind: 'measurement', value: { value: 24, unit: 'px' } },
          ],
        },
      },
      {
        op: 'removeElementStyleDecl',
        elementId: 'Card/div#root',
        property: 'padding-left',
      },
    ]);

    // Border composite edit updates `border` shorthand cleanly with var(...) token color
    const borderOps = buildHtmlStyleMutation('pc.html.border.color', 'var(theme.accent)', { node });
    assert.deepEqual(borderOps, [
      {
        op: 'setElementStyleDecl',
        elementId: 'Card/div#root',
        property: 'border',
        value: {
          kind: 'spaced',
          value: [
            { kind: 'measurement', value: { value: 1, unit: 'px' } },
            { kind: 'keyword', value: 'solid' },
            { kind: 'var', value: { segments: ['theme', 'accent'] } },
          ],
        },
      },
    ]);

    // Optional section remove clears border cleanly
    const removeBorderOps = buildHtmlStyleMutation('pc.html.section.border', false, { node });
    assert.deepEqual(removeBorderOps, [
      { op: 'removeElementStyleDecl', elementId: 'Card/div#root', property: 'border' },
    ]);

    // Provenance reset on padding clears shorthand + active side longhands
    const resetPadOps = buildHtmlStyleResetMutation('pc.html.padding', { node });
    assert.deepEqual(resetPadOps, [
      { op: 'removeElementStyleDecl', elementId: 'Card/div#root', property: 'padding' },
      { op: 'removeElementStyleDecl', elementId: 'Card/div#root', property: 'padding-left' },
    ]);
  });

  it('reads and writes Paperclip camelCase CSS properties seamlessly without creating duplicates', () => {
    const camelNode = makeNode({
      display: { value: 'flex', origin: { kind: 'baseStyle', styleId: 's1' } },
      flexDirection: { value: 'column', origin: { kind: 'baseStyle', styleId: 's1' } },
      alignItems: { value: 'center', origin: { kind: 'baseStyle', styleId: 's1' } },
      borderRadius: { value: '8px', origin: { kind: 'baseStyle', styleId: 's1' } },
      fontSize: { value: '15px', origin: { kind: 'baseStyle', styleId: 's1' } },
    });

    const sections = buildHtmlStyleSections(camelNode, THEME_IFACE);
    const byId = Object.fromEntries(sections.map((s) => [s.id, s]));

    const dirCtrl = byId['pc.html.layout'].controls.find((c) => c.id === 'pc.html.flex-direction');
    assert.equal(dirCtrl?.kind === 'segmented' ? dirCtrl.value : null, 'column');
    const alignCtrl = byId['pc.html.layout'].controls.find((c) => c.id === 'pc.html.align-items');
    assert.equal(alignCtrl?.kind === 'select' ? alignCtrl.value : null, 'center');
    const radCtrl = byId['pc.html.fill'].controls.find((c) => c.id === 'pc.html.border-radius');
    assert.equal(radCtrl?.kind === 'number' ? radCtrl.value : null, 8);
    assert.equal(byId['pc.html.typography'].defaultCollapsed, false);

    // Mutating flex-direction on a camelCase element updates `flexDirection` directly
    const ops = buildHtmlStyleMutation('pc.html.flex-direction', 'row', { node: camelNode });
    assert.deepEqual(ops, [
      {
        op: 'setElementStyleDecl',
        elementId: 'Card/div#root',
        property: 'flexDirection',
        value: { kind: 'keyword', value: 'row' },
      },
    ]);
  });

  it('respects read-only and text node boundaries', () => {
    assert.deepEqual(
      buildHtmlStyleSections(makeNode({}, { isReadOnly: true }), THEME_IFACE),
      [],
    );
    assert.deepEqual(
      buildHtmlStyleSections(makeNode({}, { kind: 'text', tag: 'text' }), THEME_IFACE),
      [],
    );
  });
});
