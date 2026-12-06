import assert from 'node:assert/strict';
import { describe, it } from 'node:test';
import type { InspectorSection } from '@dotwork/stage-protocol';
import {
  buildComponentPaletteItems,
  buildInsertComponentOp,
  buildPcControlMutation,
  buildPcInspectorSections,
  buildPcResetMutation,
  enrichSectionsWithTokenSwatches,
  extractColorTokenSwatches,
  toPcExpr,
} from '../src/session/pcInspector.ts';
import type { PcEvaluatedNode, PcGraphInterface } from '../src/session/types.ts';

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
});
