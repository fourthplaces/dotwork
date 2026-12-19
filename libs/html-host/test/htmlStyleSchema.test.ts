import assert from 'node:assert/strict';
import { describe, it } from 'node:test';
import {
  buildHtmlLiveCssPreview,
  buildHtmlStyleMutation,
  buildHtmlStyleResetMutation,
  buildHtmlStyleSections,
} from '../src/htmlStyleSchema.ts';
import { htmlSelectionManipulator } from '../src/selectionManipulator.ts';
import { buildPreviewA11yMirrorRule, rewriteArtboardMediaRule } from '../src/patcher.ts';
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
  styleMixins: [
    {
      name: 'HeadingH2',
      qualifiedName: 'typo.HeadingH2',
      file: 'typo.pc',
      isPublic: true,
      isTypography: true,
      summary: 'Inter · 24px · 700',
      preview: {
        fontFamily: 'Inter',
        fontSize: '24px',
        fontWeight: '700',
      },
      properties: ['font-family', 'font-size', 'font-weight', 'line-height'],
    },
    {
      name: 'BodyRegular',
      qualifiedName: 'BodyRegular',
      file: 'card.pc',
      isPublic: false,
      isTypography: true,
      summary: '14px · 400 · 1.5',
      preview: {
        fontSize: '14px',
        fontWeight: '400',
      },
      properties: ['font-size', 'font-weight', 'line-height'],
    },
    {
      name: 'CardSurface',
      qualifiedName: 'CardSurface',
      file: 'card.pc',
      isPublic: true,
      isTypography: false,
      properties: ['background', 'border-radius'],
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
      padding: { value: [24, 0, 8, 12], origin: { kind: 'baseStyle', styleId: 's1' } },
      margin: { value: { x: '16px', y: '4px' }, origin: { kind: 'baseStyle', styleId: 's1' } },
    });

    const sections = buildHtmlStyleSections(camelNode, THEME_IFACE);
    const byId = Object.fromEntries(sections.map((s) => [s.id, s]));

    const padCtrl = byId['pc.html.spacing'].controls.find((c) => c.id === 'pc.html.padding');
    assert.deepEqual(
      padCtrl?.kind === 'quad' ? padCtrl.value : null,
      { top: 24, right: 0, bottom: 8, left: 12 },
    );
    const marCtrl = byId['pc.html.spacing'].controls.find((c) => c.id === 'pc.html.margin');
    assert.deepEqual(
      marCtrl?.kind === 'quad' ? marCtrl.value : null,
      { top: 4, right: 16, bottom: 4, left: 16 },
    );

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

  it('respects read-only boundary and renders focused Content + Typography inspector for text nodes with Text Styles and Max Lines', () => {
    assert.deepEqual(
      buildHtmlStyleSections(makeNode({}, { isReadOnly: true }), THEME_IFACE),
      [],
    );

    const textNode = makeNode(
      {
        'font-size': { value: '24px', origin: { kind: 'mixin', mixinPath: 'typo.HeadingH2' } },
        'font-weight': { value: 450, origin: { kind: 'baseStyle', styleId: 's1' } },
        color: { value: '#f8fafc', origin: { kind: 'baseStyle', styleId: 's1' } },
        'line-clamp': { value: 2, origin: { kind: 'baseStyle', styleId: 's1' } },
      },
      {
        virtId: 'Card/text#headline',
        sourceId: 'Card/text#headline',
        kind: 'text',
        tag: 'text',
        name: 'headline',
        styleExtends: ['CardSurface', 'typo.HeadingH2'],
        text: {
          value: 'Hello Typography',
          origin: { kind: 'elementArg', argName: 'text' },
        },
      },
    );

    const sections = buildHtmlStyleSections(textNode, THEME_IFACE);
    assert.deepEqual(
      sections.map((s) => s.id),
      ['pc.html.text-content', 'pc.html.typography'],
    );
    assert.equal(sections[0].replacesRawStyles, true);

    const contentCtrl = sections[0].controls[0];
    assert.equal(contentCtrl?.id, 'pc.html.text-content');
    assert.equal(contentCtrl?.kind === 'text' ? contentCtrl.value : null, 'Hello Typography');

    const typeControls = sections[1].controls;
    const styleCtrl = typeControls.find((c) => c.id === 'pc.html.text-style');
    assert.equal(styleCtrl?.kind, 'stylePreset');
    if (styleCtrl?.kind === 'stylePreset') {
      assert.equal(styleCtrl.value, 'typo.HeadingH2');
      assert.equal(styleCtrl.allowCreate, true);
      // Only typography mixins appear, not non-typography CardSurface
      assert.deepEqual(
        styleCtrl.presets.map((p) => p.value),
        ['typo.HeadingH2', 'BodyRegular'],
      );
      assert.equal(styleCtrl.presets[0]?.previewStyle?.fontFamily, 'Inter');
      assert.equal(styleCtrl.presets[0]?.previewStyle?.fontWeight, 700);
      assert.equal(styleCtrl.provenance?.resettable, true);
    }

    // Non-standard variable font weight (450) is preserved in the Weight select options
    const weightCtrl = typeControls.find((c) => c.id === 'pc.html.font-weight');
    assert.equal(weightCtrl?.kind, 'select');
    if (weightCtrl?.kind === 'select') {
      assert.ok(weightCtrl.options.some((o) => o.value === '450'));
    }

    const clampCtrl = typeControls.find((c) => c.id === 'pc.html.line-clamp');
    assert.equal(clampCtrl?.kind, 'number');
    assert.equal(clampCtrl?.disclosureGroup, 'Decoration, Case & Truncate');
    if (clampCtrl?.kind === 'number') {
      assert.equal(clampCtrl.value, 2);
    }

    // Text node with non-typography styles (background) keeps raw styles visible (replacesRawStyles: false)
    const boxedText = makeNode(
      { background: { value: '#111', origin: { kind: 'baseStyle', styleId: 's1' } } },
      { kind: 'text', tag: 'text' },
    );
    assert.equal(buildHtmlStyleSections(boxedText, THEME_IFACE)[0]?.replacesRawStyles, false);

    // Mutating text content emits setTextValue
    assert.deepEqual(
      buildHtmlStyleMutation('pc.html.text-content', 'Updated title', { node: textNode }),
      [
        {
          op: 'setTextValue',
          textId: 'Card/text#headline',
          value: { kind: 'str', value: 'Updated title' },
        },
      ],
    );

    // Switching or detaching Text Style PRESERVES non-typography mixin `CardSurface`!
    assert.deepEqual(
      buildHtmlStyleMutation('pc.html.text-style', 'BodyRegular', {
        node: textNode,
        iface: THEME_IFACE,
      }),
      [
        {
          op: 'setStyleExtends',
          elementId: 'Card/text#headline',
          mixins: ['CardSurface', 'BodyRegular'],
        },
      ],
    );
    assert.deepEqual(
      buildHtmlStyleResetMutation('pc.html.text-style', {
        node: textNode,
        iface: THEME_IFACE,
      }),
      [
        {
          op: 'setStyleExtends',
          elementId: 'Card/text#headline',
          mixins: ['CardSurface'],
        },
      ],
    );

    // Creating a new Text Style captures ONLY local decls (not mixin font-size), removes promoted
    // locals so they don't shadow the new mixin, and preserves `CardSurface`!
    const createOps = buildHtmlStyleMutation(
      'pc.html.text-style',
      { kind: 'createStyle', name: 'Card Caption' },
      { node: textNode, iface: THEME_IFACE },
    );
    assert.equal(createOps[0]?.op, 'addStyleMixin');
    if (createOps[0]?.op === 'addStyleMixin') {
      assert.equal(createOps[0].name, 'CardCaption');
      assert.equal(createOps[0].isPublic, true);
      // Inherited/mixin font-size is NOT copied; local font-weight, color, line-clamp ARE copied
      assert.ok(!createOps[0].declarations.some(([k]) => k === 'font-size'));
      assert.ok(createOps[0].declarations.some(([k]) => k === 'font-weight'));
      assert.ok(createOps[0].declarations.some(([k]) => k === 'line-clamp'));
    }
    assert.deepEqual(createOps[1], {
      op: 'setStyleExtends',
      elementId: 'Card/text#headline',
      mixins: ['CardSurface', 'CardCaption'],
    });
    assert.ok(
      createOps.some((op) => op.op === 'removeElementStyleDecl' && op.property === 'line-clamp'),
      'promoted local decls must be removed so they do not shadow the new mixin',
    );

    // Duplicate mixin name collision (`Body Regular` -> `BodyRegular`) is refused cleanly
    assert.deepEqual(
      buildHtmlStyleMutation(
        'pc.html.text-style',
        { kind: 'createStyle', name: 'Body Regular' },
        { node: textNode, iface: THEME_IFACE },
      ),
      [],
    );

    // Max Lines emits line-clamp number decl (or removes at 0) and previews -webkit-box clamp CSS
    assert.deepEqual(buildHtmlStyleMutation('pc.html.line-clamp', 3, { node: textNode }), [
      {
        op: 'setElementStyleDecl',
        elementId: 'Card/text#headline',
        property: 'line-clamp',
        value: { kind: 'number', value: 3 },
      },
    ]);
    assert.deepEqual(buildHtmlStyleMutation('pc.html.line-clamp', 0, { node: textNode }), [
      {
        op: 'removeElementStyleDecl',
        elementId: 'Card/text#headline',
        property: 'line-clamp',
      },
    ]);
    assert.deepEqual(buildHtmlLiveCssPreview('pc.html.line-clamp', 2), [
      { property: 'display', value: '-webkit-box' },
      { property: '-webkit-box-orient', value: 'vertical' },
      { property: '-webkit-line-clamp', value: '2' },
      { property: 'line-clamp', value: '2' },
      { property: 'overflow', value: 'hidden' },
    ]);
    // Removing line-clamp in live preview clears display + overflow too so layout is never stuck
    assert.deepEqual(buildHtmlLiveCssPreview('pc.html.line-clamp', 0), [
      { property: 'display', value: null },
      { property: '-webkit-box-orient', value: null },
      { property: '-webkit-line-clamp', value: null },
      { property: 'line-clamp', value: null },
      { property: 'overflow', value: null },
    ]);

    // Bound text (`propRef`) is marked readOnly and refuses literal text-content overwrite
    const boundTextNode: PcInspectedNode = {
      ...textNode,
      text: {
        value: 'Dynamic Title',
        propRef: 'title',
        origin: { kind: 'propDefault', propName: 'title' },
      },
    };
    const boundSections = buildHtmlStyleSections(boundTextNode, THEME_IFACE);
    const boundTextCtrl = boundSections[0]!.controls[0]!;
    assert.equal(boundTextCtrl.kind === 'text' ? boundTextCtrl.readOnly : false, true);
    assert.deepEqual(
      buildHtmlStyleMutation('pc.html.text-content', 'Hardcoded', { node: boundTextNode }),
      [],
    );

    // Variant-scoped Text Style promotion promotes ONLY variant-block declarations (NEVER deleting
    // base-block declarations from the default state!) and attaches cleanly to the variant block!
    const variantTextNode: PcInspectedNode = {
      ...textNode,
      styles: {
        'font-weight': { value: 700, origin: { kind: 'baseStyle', styleId: 's-base' } },
        color: { value: '#ff0000', origin: { kind: 'variantStyle', styleId: 's-var', combo: ['hover'] } },
      },
    };
    const varCreateOps = buildHtmlStyleMutation(
      'pc.html.text-style',
      { kind: 'createStyle', name: 'Hover Title' },
      { node: variantTextNode, iface: THEME_IFACE, variantCombo: ['hover'] },
    );
    assert.equal(varCreateOps[0]?.op, 'addStyleMixin');
    if (varCreateOps[0]?.op === 'addStyleMixin') {
      assert.deepEqual(
        varCreateOps[0].declarations.map(([k]) => k),
        ['color'],
        'variant promotion must capture ONLY variant-origin decls',
      );
    }
    assert.deepEqual(varCreateOps[1], {
      op: 'setStyleExtends',
      elementId: 'Card/text#headline',
      variantCombo: ['hover'],
      mixins: ['HoverTitle'],
    });
    assert.equal(
      varCreateOps.some((o) => o.op === 'removeElementStyleDecl' && o.property === 'font-weight'),
      false,
      'variant promotion must NEVER delete base-block declarations',
    );
    const rmColor = varCreateOps.find(
      (o) => o.op === 'removeElementStyleDecl' && o.property === 'color',
    );
    assert.deepEqual(
      rmColor?.op === 'removeElementStyleDecl' ? rmColor.variantCombo : null,
      ['hover'],
    );
    // Resetting text-style under an active variant matches detach (`mixins: []` on variant, never copying base mixins)
    assert.deepEqual(
      buildHtmlStyleResetMutation('pc.html.text-style', {
        node: variantTextNode,
        iface: THEME_IFACE,
        variantCombo: ['hover'],
      }),
      [
        {
          op: 'setStyleExtends',
          elementId: 'Card/text#headline',
          variantCombo: ['hover'],
          mixins: [],
        },
      ],
    );

    // T21: Visual 3x3 flex alignment matrix sets both justify-content and align-items respecting flex-direction
    const colFlexNode = makeNode({
      display: { value: 'flex', origin: { kind: 'baseStyle', styleId: 's1' } },
      'flex-direction': { value: 'column', origin: { kind: 'baseStyle', styleId: 's1' } },
    });
    assert.deepEqual(
      buildHtmlStyleMutation('pc.html.flex-align-matrix', 'end:center', { node: colFlexNode }),
      [
        {
          op: 'setElementStyleDecl',
          elementId: 'Card/div#root',
          property: 'justify-content',
          value: { kind: 'keyword', value: 'center' },
        },
        {
          op: 'setElementStyleDecl',
          elementId: 'Card/div#root',
          property: 'align-items',
          value: { kind: 'keyword', value: 'flex-end' },
        },
      ],
    );

    // T21: Elevation shadow presets emit canonical box-shadow or remove on `none`
    assert.deepEqual(
      buildHtmlStyleMutation('pc.html.shadow-preset', 'float', { node: colFlexNode }),
      [
        {
          op: 'setElementStyleDecl',
          elementId: 'Card/div#root',
          property: 'box-shadow',
          value: { kind: 'raw', value: '0 18px 48px rgba(0, 0, 0, 0.38)' },
        },
      ],
    );
    assert.deepEqual(
      buildHtmlStyleMutation('pc.html.shadow-preset', 'none', { node: colFlexNode }),
      [
        {
          op: 'removeElementStyleDecl',
          elementId: 'Card/div#root',
          property: 'box-shadow',
        },
      ],
    );
  });

  it('enables universal canRotate OBB on editable inner HTML elements while preserving non-rotate transforms', () => {
    const pcTree = {
      entry: 'card.pc',
      target: 'html',
      nodes: [
        {
          virtId: 'frame:0',
          sourceId: 'Card',
          label: 'Card',
          kind: 'component' as const,
          children: [
            {
              virtId: 'frame:0/badge',
              sourceId: 'Card/div#badge',
              label: 'badgePill',
              kind: 'element' as const,
              tagType: 'div',
              children: [],
            },
          ],
        },
      ],
    };
    const baseCtx = {
      entityId: 'frame:0/badge',
      entityLabel: 'badgePill',
      box: { x: 40, y: 20, width: 120, height: 32 },
      stageSize: { width: 920, height: 540 },
      zoom: 1,
      pcTree,
      inspectorSections: [
        {
          id: 'effects',
          title: 'Effects',
          scope: 'entity' as const,
          controls: [
            { kind: 'text' as const, id: 'pc.html.transform', label: 'Transform', value: 'scale(1.1) rotate(15deg)' },
          ],
        },
      ],
    };

    assert.deepEqual(htmlSelectionManipulator.describeSelection(baseCtx), {
      canMove: false,
      canResizeBox: false,
      canScale: false,
      canRotate: true,
      rotationDeg: 15,
    });

    // Mid-drag move returns null (Selectable handles 120fps OBB preview)
    assert.equal(
      htmlSelectionManipulator.planTransform(
        { kind: 'rotate', phase: 'move', deltaDeg: 20, startBox: baseCtx.box, coalesceKey: 'r1' },
        baseCtx,
      ),
      null,
    );

    // End commits a single undoable setElementStyleDecl preserving scale(1.1)
    assert.deepEqual(
      htmlSelectionManipulator.planTransform(
        { kind: 'rotate', phase: 'end', deltaDeg: 20, startBox: baseCtx.box, coalesceKey: 'r1' },
        baseCtx,
      ),
      {
        kind: 'pcMutate',
        label: 'Rotate badgePill',
        ops: [
          {
            op: 'setElementStyleDecl',
            elementId: 'Card/div#badge',
            property: 'transform',
            value: { kind: 'raw', value: 'scale(1.1) rotate(35deg)' },
          },
        ],
      },
    );

    // Rotating back to 0deg when rotate was the only transform removes the declaration cleanly
    const rotateOnlyCtx = {
      ...baseCtx,
      inspectorSections: [
        {
          id: 'effects',
          title: 'Effects',
          scope: 'entity' as const,
          controls: [
            { kind: 'angle' as const, id: 'pc.html.transform.rotate', label: 'Rotate', value: 25 },
          ],
        },
      ],
    };
    assert.deepEqual(
      htmlSelectionManipulator.planTransform(
        { kind: 'rotate', phase: 'end', deltaDeg: -25, startBox: baseCtx.box, coalesceKey: 'r2' },
        rotateOnlyCtx,
      ),
      {
        kind: 'pcMutate',
        label: 'Rotate badgePill',
        ops: [
          {
            op: 'removeElementStyleDecl',
            elementId: 'Card/div#badge',
            property: 'transform',
          },
        ],
      },
    );
    // Paperclip parses `transform: rotate(35deg)` as Expr::FunctionCall -> `{ kind: "rotate", arg0: 35 }`,
    // and compound transforms as an array of function call objects. Verify buildHtmlStyleSections
    // decodes both seamlessly so the Effects Rotate dial and OBB selection frame stay 100% synced!
    const rotatedFnNode = makeNode({
      transform: {
        value: { kind: 'rotate', arg0: 35 },
        origin: { kind: 'baseStyle', styleId: 's1' },
      },
    });
    const rotatedFnSections = buildHtmlStyleSections(rotatedFnNode, THEME_IFACE);
    const fnCaps = htmlSelectionManipulator.describeSelection({
      ...baseCtx,
      inspectorSections: rotatedFnSections,
    });
    assert.equal(fnCaps.canRotate, true);
    assert.equal(fnCaps.rotationDeg, 35);

    const compoundFnNode = makeNode({
      transform: {
        value: [
          { kind: 'scale', arg0: 1.1 },
          { kind: 'rotate', arg0: -18 },
        ],
        origin: { kind: 'baseStyle', styleId: 's1' },
      },
    });
    const compoundFnSections = buildHtmlStyleSections(compoundFnNode, THEME_IFACE);
    const compoundCaps = htmlSelectionManipulator.describeSelection({
      ...baseCtx,
      inspectorSections: compoundFnSections,
    });
    assert.equal(compoundCaps.rotationDeg, -18);
  });

  it('supports T59 Corner Smoothing (squircle), Hairline border preset, Glass fill, and viewport/a11y preview rewrites', () => {
    const node = makeNode({
      background: {
        value: 'glass(blur: 20px, fallback: t.overlay)',
        origin: { kind: 'baseStyle', styleId: 's1' },
      },
      cornerShape: {
        value: 'squircle',
        origin: { kind: 'baseStyle', styleId: 's1' },
      },
      borderWidth: {
        value: 'hairline',
        origin: { kind: 'baseStyle', styleId: 's1' },
      },
      borderStyle: {
        value: 'solid',
        origin: { kind: 'baseStyle', styleId: 's1' },
      },
      borderColor: {
        value: '#ffffff',
        origin: { kind: 'baseStyle', styleId: 's1' },
      },
    });
    const sections = buildHtmlStyleSections(node, THEME_IFACE);
    const fill = sections.find((s) => s.id === 'pc.html.fill')!;
    const bgCtl = fill.controls.find((c) => c.id === 'pc.html.background')!;
    assert.equal(bgCtl.kind, 'color');
    assert.equal(bgCtl.allowGlass, true);
    assert.equal(bgCtl.value, 'glass(blur: 20px, fallback: t.overlay)');

    const shapeCtl = fill.controls.find((c) => c.id === 'pc.html.corner-shape')!;
    assert.equal(shapeCtl.kind, 'segmented');
    assert.equal(shapeCtl.value, 'squircle');

    const border = sections.find((s) => s.id === 'pc.html.border')!;
    const hairlineCtl = border.controls.find((c) => c.id === 'pc.html.border.hairline')!;
    assert.equal(hairlineCtl.kind, 'segmented');
    assert.equal(hairlineCtl.value, 'hairline');

    // Verify mutations for cornerShape, hairline, and glass
    const squircleOps = buildHtmlStyleMutation('pc.html.corner-shape', 'squircle', {
      elementId: 'el1',
      node,
    });
    assert.deepEqual(squircleOps, [
      {
        op: 'setElementStyleDecl',
        elementId: 'el1',
        property: 'cornerShape',
        value: { kind: 'keyword', value: 'squircle' },
      },
    ]);

    const hairlineOps = buildHtmlStyleMutation('pc.html.border.hairline', 'hairline', {
      elementId: 'el1',
      node,
    });
    assert.deepEqual(hairlineOps, [
      {
        op: 'setElementStyleDecl',
        elementId: 'el1',
        property: 'borderWidth',
        value: { kind: 'keyword', value: 'hairline' },
      },
    ]);

    const glassOps = buildHtmlStyleMutation(
      'pc.html.background',
      'glass(blur: 24px, fallback: t.overlay)',
      { elementId: 'el1', node },
    );
    assert.deepEqual(glassOps, [
      {
        op: 'setElementStyleDecl',
        elementId: 'el1',
        property: 'background',
        value: { kind: 'raw', value: 'glass(blur: 24px, fallback: t.overlay)' },
      },
    ]);

    // Verify CSS Media Queries Level 4 width range rewrite & portable OS a11y preview mirror
    assert.equal(
      rewriteArtboardMediaRule('@media (width < 640px) { :root { --dw-bodySize: 17px; } }'),
      '@container (width < 640px) { :root { --dw-bodySize: 17px; } }',
    );
    assert.equal(
      buildPreviewA11yMirrorRule('@media (prefers-contrast: more) { .c_card { border-color: #000; } }'),
      '[data-pc-variant~="highContrast"] .c_card { border-color: #000; }',
    );
    assert.equal(
      buildPreviewA11yMirrorRule('@media (prefers-reduced-transparency: reduce) { .c_bar { background: #fff; } }'),
      '[data-pc-variant~="reducedTransparency"] .c_bar { background: #fff; }',
    );
  });
});
