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

  it('compiles and coerces Lego block controls (number box, segmented, vec2, quad, angle) with rowGroup', () => {
    const schema: PropertySchema = {
      width: {
        type: ControlType.Number,
        title: 'Width',
        prefix: 'W',
        display: 'box',
        rowGroup: 'size',
        defaultValue: 320,
        min: 0,
        max: 4000,
        step: 1,
        unit: 'px',
      },
      height: {
        type: ControlType.Number,
        title: 'Height',
        prefix: 'H',
        display: 'box',
        rowGroup: 'size',
        defaultValue: 200,
        min: 0,
        max: 4000,
        step: 1,
        unit: 'px',
      },
      direction: {
        type: ControlType.Enum,
        title: 'Direction',
        display: 'segmented',
        defaultValue: 'row',
        options: [
          { value: 'row', label: 'Row' },
          { value: 'column', label: 'Col' },
        ],
      },
      offset: {
        type: ControlType.Vec2,
        title: 'Offset',
        defaultValue: [4, 8],
        labels: ['X', 'Y'],
        min: -100,
        max: 100,
        step: 1,
        unit: 'px',
        linkable: true,
      },
      padding: {
        type: ControlType.Quad,
        title: 'Padding',
        defaultValue: { top: 12, right: 16, bottom: 12, left: 16 },
        min: 0,
        max: 256,
        step: 1,
        unit: 'px',
      },
      rotation: {
        type: ControlType.Angle,
        title: 'Rotation',
        defaultValue: 45,
        step: 0.1,
      },
    };

    const controls = compileSchemaToControls(
      schema,
      {
        width: 5000, // should clamp to 4000
        height: 180,
        direction: 'column',
        offset: [-200, 16], // should clamp X to -100
        padding: { top: -4, right: 'var(theme.gap)', bottom: 12, left: 24 }, // clamp numeric, preserve token string
        rotation: -45.36, // rounds to 1 decimal place -> -45.4
      },
      { idPrefix: 'style.' },
    );

    const byId = Object.fromEntries(controls.map((c) => [c.id, c]));

    assert.equal(byId['style.width'].kind, 'number');
    if (byId['style.width'].kind === 'number') {
      assert.equal(byId['style.width'].value, 4000);
      assert.equal(byId['style.width'].prefix, 'W');
      assert.equal(byId['style.width'].rowGroup, 'size');
    }
    assert.equal(byId['style.height'].kind, 'number');
    if (byId['style.height'].kind === 'number') {
      assert.equal(byId['style.height'].rowGroup, 'size');
    }

    assert.equal(byId['style.direction'].kind, 'segmented');
    if (byId['style.direction'].kind === 'segmented') {
      assert.equal(byId['style.direction'].value, 'column');
      assert.equal(byId['style.direction'].options.length, 2);
    }

    assert.equal(byId['style.offset'].kind, 'vec2');
    if (byId['style.offset'].kind === 'vec2') {
      assert.deepEqual(byId['style.offset'].value, [-100, 16]);
      assert.deepEqual(byId['style.offset'].labels, ['X', 'Y']);
      assert.equal(byId['style.offset'].linkable, true);
    }

    assert.equal(byId['style.padding'].kind, 'quad');
    if (byId['style.padding'].kind === 'quad') {
      assert.deepEqual(byId['style.padding'].value, { top: 0, right: 'var(theme.gap)', bottom: 12, left: 24 });
    }

    assert.equal(byId['style.rotation'].kind, 'angle');
    if (byId['style.rotation'].kind === 'angle') {
      assert.equal(byId['style.rotation'].value, -45.4);
    }
  });
});
