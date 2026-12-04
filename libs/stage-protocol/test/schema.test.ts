import { describe, it } from 'node:test';
import assert from 'node:assert/strict';
import {
  ControlType,
  coerceSchemaValue,
  compileSchemaToControls,
  createTransitionRegistry,
  getSchemaDefaults,
  type PropertySchema,
} from '../src/schema.ts';

describe('@dotwork/stage-protocol/schema', () => {
  it('compiles Framer-style PropertySchema with conditional hidden(values) predicates and defaults', () => {
    const schema: PropertySchema = {
      mode: {
        type: ControlType.Enum,
        title: 'Mode',
        defaultValue: 'wind',
        display: 'pills',
        options: [
          { value: 'wind', label: 'Wind' },
          { value: 'river', label: 'River' },
        ],
      },
      swirl: {
        type: ControlType.Number,
        title: 'Swirl',
        defaultValue: 1.0,
        min: 0,
        max: 2,
        step: 0.05,
        hidden: (v) => v.mode !== 'wind',
      },
      riverPath: {
        type: ControlType.Enum,
        title: 'River Path',
        defaultValue: 'wind',
        options: [
          { value: 'wind', label: 'Long Winding' },
          { value: 'swirl', label: 'Swirling' },
        ],
        hidden: (v) => v.mode !== 'river',
      },
    };

    assert.deepEqual(getSchemaDefaults(schema), { mode: 'wind', swirl: 1.0, riverPath: 'wind' });

    const windControls = compileSchemaToControls(schema, { mode: 'wind', swirl: 1.35 }, { idPrefix: 'tr.' });
    assert.deepEqual(windControls.map((c) => c.id), ['tr.mode', 'tr.swirl']);
    assert.equal(windControls[1].kind === 'slider' && windControls[1].value, 1.35);

    const riverControls = compileSchemaToControls(schema, { mode: 'river' }, { idPrefix: 'tr.' });
    assert.deepEqual(riverControls.map((c) => c.id), ['tr.mode', 'tr.riverPath']);

    assert.equal(coerceSchemaValue(schema, 'swirl', 5), 2);
    assert.equal(coerceSchemaValue(schema, 'riverPath', 'bogus'), undefined);
  });

  it('registers polymorphic transitions and builds InspectorSections with summary, scope, and preview action', () => {
    const reg = createTransitionRegistry([
      {
        id: 'wind',
        label: 'Wind',
        schema: {
          mode: {
            type: ControlType.Enum,
            title: 'Fluid Wind',
            defaultValue: 'starry',
            options: [
              { value: 'starry', label: 'Starry Wind' },
              { value: 'vortices', label: 'Vortices' },
            ],
          },
          duration: {
            type: ControlType.Number,
            title: 'Duration',
            defaultValue: 4.8,
            min: 0.5,
            max: 12,
            step: 0.1,
            unit: 's',
          },
        },
        summarize: (v) => `${v.mode === 'vortices' ? 'Vortices' : 'Starry Wind'} · ${Number(v.duration).toFixed(1)}s`,
      },
      {
        id: 'morph',
        label: 'Morph',
        schema: {
          duration: {
            type: ControlType.Number,
            title: 'Duration',
            defaultValue: 2.4,
            min: 0.5,
            max: 8,
            step: 0.1,
            unit: 's',
          },
        },
        summarize: (v) => `Morph · ${Number(v.duration).toFixed(1)}s`,
      },
    ]);

    const sec = reg.buildInspectorSection(
      'wind',
      { mode: 'vortices', duration: 5.2 },
      {
        sectionId: 'particle-transition',
        idPrefix: 'particle.transition.',
        scopeMode: 'state',
        activeStateLabel: 'Scene 3',
        includePreviewAction: true,
      },
    );

    assert.equal(sec.role, 'transition');
    assert.equal(sec.summary, 'Vortices · 5.2s');
    assert.deepEqual(sec.controls.map((c) => c.id), [
      'particle.transition.scope',
      'particle.transition.kind',
      'particle.transition.mode',
      'particle.transition.duration',
      'particle.transition.preview',
    ]);
    assert.equal(sec.controls[4].kind, 'action');
  });
});
