import assert from 'node:assert/strict';
import { describe, it } from 'node:test';
import { brushworkEnginePlugin } from '@dotwork/particle-host';
import type { InspectorSection } from '@dotwork/stage-protocol';
import { registerEnginePluginMeta } from '../src/app/inspector.ts';
import {
  buildComponentPaletteItems,
  buildInsertComponentOp,
  buildPcControlMutation,
  buildPcControlMutations,
  buildPcInspectorSections,
  buildPcResetMutation,
  enrichSectionsWithTokenSwatches,
  extractColorTokenSwatches,
  toPcExpr,
} from '../src/session/pcInspector.ts';
import type { PcEvaluatedNode, PcGraphInterface } from '../src/session/types.ts';

registerEnginePluginMeta(brushworkEnginePlugin);

const SAMPLE_INTERFACE: PcGraphInterface = {
  entry: 'brushwork.pc',
  target: 'dotwork/brushwork',
  tokens: [
    {
      name: 'theme.coral',
      file: 'theme.pc',
      isPublic: true,
      inferredType: { kind: 'color' },
      resolvedValue: '#e8846b',
    },
    {
      name: 'theme.sky',
      file: 'theme.pc',
      isPublic: true,
      inferredType: { kind: 'color' },
      resolvedValue: '#7eb4e8',
    },
    {
      name: 'theme.spacing',
      file: 'theme.pc',
      isPublic: true,
      inferredType: { kind: 'number' },
      resolvedValue: 16,
    },
  ],
  components: [
    {
      file: 'brushwork.pc',
      name: 'Orb',
      isPublic: true,
      label: 'Glowing Orb',
      rootTag: 'Entity',
      rootSourceId: 'Orb/Entity',
      props: [
        {
          name: 'tint',
          inferredType: { kind: 'color' },
          defaultValue: '#eab95a',
        },
        {
          name: 'speed',
          inferredType: { kind: 'number' },
          defaultValue: 0.08,
          constraints: { min: 0, max: 0.5, step: 0.01 },
        },
        {
          name: 'glow',
          inferredType: { kind: 'boolean' },
          defaultValue: true,
        },
        {
          name: 'mood',
          inferredType: { kind: 'enum', options: ['calm', 'surge'] },
          defaultValue: 'calm',
        },
      ],
      variants: [{ name: 'surge', kind: 'boolean' }],
    },
    {
      file: 'brushwork.pc',
      name: 'FindingLight',
      isPublic: true,
      rootTag: 'Book',
      rootSourceId: 'FindingLight/Book',
      props: [],
      variants: [],
    },
  ],
};

describe('Paperclip Studio Inspector & Component Palette Adapter', () => {
  it('extracts live color token swatches and enriches engine color controls', () => {
    const swatches = extractColorTokenSwatches(SAMPLE_INTERFACE);
    assert.equal(swatches.length, 2);
    assert.deepEqual(swatches[0], {
      name: 'theme.coral',
      value: '#e8846b',
      ref: 'var(theme.coral)',
    });

    const engineSections: InspectorSection[] = [
      {
        id: 'entity',
        title: 'Entity',
        scope: 'entity',
        controls: [{ kind: 'color', id: 'entity.tint', label: 'Tint', value: '#ffffff' }],
      },
    ];
    const enriched = enrichSectionsWithTokenSwatches(engineSections, swatches);
    const ctrl = enriched[0].controls[0];
    assert.equal(ctrl.kind, 'color');
    assert.equal(ctrl.tokenSwatches?.length, 2);
  });

  it('generates typed controls with token provenance and resettable instance args', () => {
    const evaluated: PcEvaluatedNode = {
      sourceId: 'FindingLight/Book/s1/orb_coral',
      tag: 'Orb',
      name: 'orb_coral',
      args: {
        tint: {
          value: '#e8846b',
          origin: { kind: 'instanceArg', argName: 'tint' },
          tokenRef: 'theme.coral',
        },
        speed: {
          value: 0.14,
          origin: { kind: 'instanceArg', argName: 'speed' },
        },
      },
      styles: {},
    };

    const sections = buildPcInspectorSections(SAMPLE_INTERFACE, evaluated);
    assert.equal(sections.length, 1);
    assert.equal(sections[0].title, 'Orb Props');
    const ctrls = sections[0].controls;
    assert.equal(ctrls.length, 4);

    assert.equal(ctrls[0].kind, 'color');
    assert.equal(ctrls[0].id, 'pc.arg:tint');
    assert.equal(ctrls[0].value, '#e8846b');
    assert.deepEqual(ctrls[0].provenance, {
      label: 'theme.coral',
      kind: 'token',
      resettable: true,
    });

    assert.equal(ctrls[1].kind, 'slider');
    assert.equal(ctrls[1].id, 'pc.arg:speed');
    assert.equal(ctrls[1].value, 0.14);
    assert.equal(ctrls[1].provenance?.resettable, true);

    assert.equal(ctrls[2].kind, 'toggle');
    assert.equal(ctrls[3].kind, 'select');
  });

  it('builds invertible SetElementArg, SetPropDefault, RemoveElementArg, and InsertChildElement ops', () => {
    assert.deepEqual(toPcExpr('var(theme.coral)'), {
      kind: 'var',
      value: { segments: ['theme', 'coral'] },
    });
    assert.deepEqual(toPcExpr('#E8846B'), {
      kind: 'hexColor',
      value: '#e8846b',
    });

    const argOp = buildPcControlMutation('pc.arg:tint', 'var(theme.sky)', {
      elementId: 'FindingLight/Book/s1/orb_coral',
    });
    assert.deepEqual(argOp, {
      op: 'setElementArg',
      elementId: 'FindingLight/Book/s1/orb_coral',
      arg: 'tint',
      value: { kind: 'var', value: { segments: ['theme', 'sky'] } },
    });

    const resetOp = buildPcResetMutation('pc.arg:tint', {
      elementId: 'FindingLight/Book/s1/orb_coral',
    });
    assert.deepEqual(resetOp, {
      op: 'removeElementArg',
      elementId: 'FindingLight/Book/s1/orb_coral',
      arg: 'tint',
    });

    const palette = buildComponentPaletteItems(SAMPLE_INTERFACE);
    assert.equal(palette.length, 1);
    assert.equal(palette[0].componentName, 'Orb');
    assert.equal(palette[0].propCount, 4);

    const insertOp = buildInsertComponentOp('FindingLight/Book/s1', 'Orb', {
      alias: 'orb_new',
    });
    assert.equal(insertOp.op, 'insertChildElement');
    if (insertOp.op === 'insertChildElement') {
      assert.equal(insertOp.parentId, 'FindingLight/Book/s1');
      assert.equal(insertOp.element.tag, 'Orb');
      assert.equal(insertOp.element.name, 'orb_new');
    }
  });

  it('safely handles Rust skip_serializing_if omitted props and variants arrays', () => {
    const sparseInterface: PcGraphInterface = {
      entry: 'brushwork.pc',
      target: 'dotwork/brushwork',
      tokens: [
        {
          name: 'theme-palette-ink',
          inferredType: { kind: 'color' },
          typeName: 'color',
          value: '#fff6d6',
        },
      ],
      components: [
        {
          file: 'brushwork.pc',
          name: 'TheLuminousCenterSeed',
          isPublic: true,
          rootTag: 'Entity',
          rootSourceId: '0f5044f8-32',
        },
      ],
    };
    const palette = buildComponentPaletteItems(sparseInterface);
    assert.equal(palette.length, 1);
    assert.equal(palette[0].componentName, 'TheLuminousCenterSeed');
    assert.equal(palette[0].propCount, 0);
    assert.equal(palette[0].variantCount, 0);
    assert.deepEqual(
      buildPcInspectorSections(sparseInterface, null, { selectedLabel: 'TheLuminousCenterSeed' }),
      [],
    );
  });

  it('compiles Slice 1 TypeScript-lite schemas (discriminated union, optional record, insets, vec2, angle, docco controls)', () => {
    const typedInterface: PcGraphInterface = {
      entry: 'card.pc',
      target: 'html',
      tokens: [
        {
          name: 'theme.spaceMd',
          inferredType: { kind: 'number', unit: 'px' },
          typeName: 'length',
          value: '16px',
        },
      ],
      components: [
        {
          file: 'card.pc',
          name: 'SmartCard',
          isPublic: true,
          rootTag: 'div',
          rootSourceId: 'SmartCard/div',
          props: [
            {
              name: 'layout',
              inferredType: { kind: 'object' },
              typeSchema: {
                kind: 'discriminatedUnion',
                name: 'Layout',
                discriminator: 'display',
                branches: [
                  {
                    tag: 'flex',
                    fields: [
                      {
                        name: 'direction',
                        schema: { kind: 'enum', options: ['row', 'column'] },
                      },
                      {
                        name: 'gap',
                        schema: { kind: 'primitive', primitive: 'length' },
                        constraints: { unit: 'px' },
                      },
                    ],
                  },
                  {
                    tag: 'grid',
                    fields: [
                      {
                        name: 'columns',
                        schema: { kind: 'primitive', primitive: 'int' },
                        constraints: { min: 1, max: 12 },
                      },
                      {
                        name: 'gap',
                        schema: { kind: 'primitive', primitive: 'length' },
                        constraints: { unit: 'px' },
                      },
                    ],
                  },
                ],
              },
              defaultValue: { display: 'flex', direction: 'row', gap: 12 },
            },
            {
              name: 'border',
              optional: true,
              inferredType: { kind: 'object' },
              typeSchema: {
                kind: 'optional',
                inner: {
                  kind: 'record',
                  name: 'Border',
                  fields: [
                    {
                      name: 'width',
                      schema: { kind: 'primitive', primitive: 'length' },
                      constraints: { min: 1, unit: 'px' },
                    },
                    {
                      name: 'color',
                      schema: { kind: 'primitive', primitive: 'color' },
                    },
                  ],
                },
              },
            },
            {
              name: 'padding',
              inferredType: { kind: 'object' },
              typeSchema: { kind: 'primitive', primitive: 'insets' },
              defaultValue: { top: 12, right: 16, bottom: 12, left: 16 },
            },
            {
              name: 'offset',
              inferredType: { kind: 'vec2' },
              typeSchema: { kind: 'primitive', primitive: 'vec2' },
              defaultValue: [4, 8],
            },
            {
              name: 'tilt',
              inferredType: { kind: 'angle' },
              typeSchema: { kind: 'primitive', primitive: 'angle' },
              defaultValue: 15,
              constraints: { group: 'Motion' },
            },
            {
              name: 'internalId',
              inferredType: { kind: 'string' },
              typeSchema: { kind: 'primitive', primitive: 'string' },
              constraints: { hidden: true },
            },
          ],
        },
      ],
    };

    const sections = buildPcInspectorSections(typedInterface, null, {
      selectedLabel: 'SmartCard',
    });
    const byId = Object.fromEntries(sections.map((s) => [s.id, s]));

    // Hidden prop excluded; Motion group gets its own section with angle dial
    const motionSec = byId['pc.props.SmartCard.motion'];
    assert.ok(motionSec);
    assert.equal(motionSec.controls[0].kind, 'angle');
    assert.equal(motionSec.controls[0].id, 'pc.prop:tilt');

    // Default props section has quad (insets) + vec2 (offset), no hidden internalId
    const baseSec = byId['pc.props.SmartCard'];
    assert.deepEqual(
      baseSec.controls.map((c) => `${c.id}:${c.kind}`),
      ['pc.prop:padding:quad', 'pc.prop:offset:vec2'],
    );

    // Discriminated union shows discriminator segmented + ONLY active flex branch fields
    const layoutSec = byId['pc.props.SmartCard.layout'];
    assert.deepEqual(
      layoutSec.controls.map((c) => `${c.id}:${c.kind}`),
      [
        'pc.unionprop:layout:display:segmented',
        'pc.prop:layout.direction:segmented',
        'pc.prop:layout.gap:number',
      ],
    );

    // Optional record border starts inactive as a Framer progressive `+ Border` row
    const borderSec = byId['pc.props.SmartCard.border'];
    assert.equal(borderSec.optional?.active, false);
    assert.equal(borderSec.optional?.controlId, 'pc.optprop:border');
    assert.equal(borderSec.controls.length, 0);

    // Atomic branch switch from flex -> grid preserves shared `gap` and synthesizes `columns`
    const switchOps = buildPcControlMutations('pc.unionprop:layout:display', 'grid', {
      componentName: 'SmartCard',
      iface: typedInterface,
    });
    assert.deepEqual(switchOps, [
      {
        op: 'setPropDefault',
        component: 'SmartCard',
        prop: 'layout',
        value: {
          kind: 'map',
          value: [
            ['display', { kind: 'str', value: 'grid' }],
            ['columns', { kind: 'number', value: 1 }],
            ['gap', { kind: 'measurement', value: { value: 12, unit: 'px' } }],
          ],
        },
      },
    ]);

    // Activating optional `border` synthesizes a complete valid record
    const addBorderOps = buildPcControlMutations('pc.optprop:border', true, {
      componentName: 'SmartCard',
      iface: typedInterface,
    });
    assert.deepEqual(addBorderOps, [
      {
        op: 'setPropDefault',
        component: 'SmartCard',
        prop: 'border',
        value: {
          kind: 'map',
          value: [
            ['width', { kind: 'measurement', value: { value: 1, unit: 'px' } }],
            ['color', { kind: 'hexColor', value: '#888888' }],
          ],
        },
      },
    ]);

    // Nested field edit on component prop uses invertible `setPropDefaultSubKey` with length unit
    const subKeyOps = buildPcControlMutations('pc.prop:layout.gap', 24, {
      componentName: 'SmartCard',
      iface: typedInterface,
    });
    assert.deepEqual(subKeyOps, [
      {
        op: 'setPropDefaultSubKey',
        component: 'SmartCard',
        prop: 'layout',
        path: ['gap'],
        value: { kind: 'measurement', value: { value: 24, unit: 'px' } },
      },
    ]);

    // Insets quad value serializes to Paperclip Map with token preservation
    assert.deepEqual(
      toPcExpr(
        { top: 'var(theme.spaceMd)', right: 16, bottom: 'var(theme.spaceMd)', left: 16 },
        { primitive: 'insets', unit: 'px' },
      ),
      {
        kind: 'map',
        value: [
          ['top', { kind: 'var', value: { segments: ['theme', 'spaceMd'] } }],
          ['right', { kind: 'measurement', value: { value: 16, unit: 'px' } }],
          ['bottom', { kind: 'var', value: { segments: ['theme', 'spaceMd'] } }],
          ['left', { kind: 'measurement', value: { value: 16, unit: 'px' } }],
        ],
      },
    );
    // Nested instance edit on unoverridden record arg seeds full sibling defaults (never drops required fields!)
    const badgeInterface: PcGraphInterface = {
      entry: 'card.pc',
      target: 'html',
      tokens: [
        {
          name: 'theme.radiusPill',
          inferredType: { kind: 'number', unit: 'px' },
          typeName: 'length',
          value: '999px',
        },
        {
          name: 'theme.spaceMd',
          inferredType: { kind: 'number', unit: 'px' },
          typeName: 'length',
          value: '16px',
        },
      ],
      components: [
        {
          file: 'card.pc',
          name: 'SmartCard',
          isPublic: true,
          rootTag: 'div',
          rootSourceId: 'SmartCard/div',
          props: [
            {
              name: 'badge',
              inferredType: { kind: 'object' },
              typeSchema: {
                kind: 'record',
                name: 'BadgeStyle',
                fields: [
                  { name: 'tone', schema: { kind: 'enum', options: ['neutral', 'accent', 'success'] } },
                  {
                    name: 'radius',
                    schema: { kind: 'primitive', primitive: 'length' },
                    constraints: { unit: 'px' },
                  },
                ],
              },
              defaultValue: { tone: 'accent', radius: 999 },
            },
            {
              name: 'cardWidth',
              inferredType: { kind: 'length', unit: 'px' },
              typeSchema: { kind: 'primitive', primitive: 'length' },
              defaultValue: 340,
              constraints: { row: 'dims', unit: 'px' },
            },
            {
              name: 'cardHeight',
              inferredType: { kind: 'length', unit: 'px' },
              typeSchema: { kind: 'primitive', primitive: 'length' },
              defaultValue: 210,
              constraints: { row: 'dims', unit: 'px' },
            },
          ],
        },
      ],
    };

    const badgeSections = buildPcInspectorSections(badgeInterface, null, {
      selectedLabel: 'SmartCard',
    });
    const baseDims = badgeSections.find((s) => s.id === 'pc.props.SmartCard')!;
    const cw = baseDims.controls.find((c) => c.id === 'pc.prop:cardWidth');
    const ch = baseDims.controls.find((c) => c.id === 'pc.prop:cardHeight');
    assert.equal(cw?.kind === 'number' ? cw.prefix : null, 'W');
    assert.equal(ch?.kind === 'number' ? ch.prefix : null, 'H');

    const badgeSec = badgeSections.find((s) => s.id === 'pc.props.SmartCard.badge')!;
    const radCtrl = badgeSec.controls.find((c) => c.id === 'pc.prop:badge.radius');
    assert.equal(radCtrl?.kind, 'number');
    if (radCtrl?.kind === 'number') {
      assert.equal(radCtrl.tokenChips?.[0]?.name, 'theme.radiusPill');
    }

    const instBadgeOps = buildPcControlMutations('pc.arg:badge.tone', 'success', {
      elementId: 'flexCard',
      componentName: 'SmartCard',
      iface: badgeInterface,
      node: {
        sourceId: 'flexCard',
        tag: 'SmartCard',
        args: {
          badge: {
            value: { tone: 'accent', radius: 999 },
            origin: { kind: 'propDefault', propName: 'badge' },
          },
        },
        styles: {},
      },
    });
    assert.deepEqual(instBadgeOps, [
      {
        op: 'setElementArg',
        elementId: 'flexCard',
        arg: 'badge',
        value: {
          kind: 'map',
          value: [
            ['tone', { kind: 'str', value: 'success' }],
            ['radius', { kind: 'measurement', value: { value: 999, unit: 'px' } }],
          ],
        },
      },
    ]);
  });
});
