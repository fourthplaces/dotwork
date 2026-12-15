import test from 'node:test';
import assert from 'node:assert/strict';
import { bookOf, createShow, PLAIN, styleOf } from '@dotwork/particle-shapes';
import { resolveRenderStyle } from '../src/style.ts';
import { DEFAULT_STYLE_KNOBS, exploreControls } from '../src/protocol.ts';
import {
  buildEntityTransitionSection,
  buildParticleTransitionManner,
  buildParticleTransitionSection,
  compileBookEntityTransitions,
  createParticleTransitionConfig,
  DEFAULT_PARTICLE_TRANSITION,
  inspectSceneSections,
  PARTICLE_TRANSITION_REGISTRY,
  particleInspectorAdapter,
  resolveNodeTransition,
  sanitizeEntitiesForCompile,
  sanitizeHoldsForCompile,
  translateEntityTransitionChange,
  type ParticleTransitionKind,
} from '../src/inspector.ts';
import type { BookDocument, RenderStyle } from '../src/protocol.ts';

function sampleBook(): BookDocument {
  return {
    name: 'Test Water Coin',
    entities: {
      river: {
        label: 'braided river',
        dots: 4200,
        brush: 0.5,
        forms: {
          pouring: {
            painting: { shape: 'ring', colours: ['#6fb7ff', '#9fd0ff', '#ffffff'] },
            arrows: [
              { path: [[0, 0], [0.2, 0.4]], speed: 0.2, vary: 0.1 },
              { path: [[0.1, 0], [0.3, 0.4]], speed: 0.4, vary: 0.1 },
            ],
            flows: [{ kind: 'curl', far: 0.008, duration: 10, grain: 1.9 }],
          },
        },
      },
      swirl_orb: {
        label: 'swirl orb',
        dots: 1800,
        forms: {
          main: {
            painting: { shape: 'disc', colours: ['#f2ca4e'] },
            spin: { duration: 20, reverse: false },
            arrows: [{ swirl: { at: [0, 0], size: 0.4, turns: 1.75, inward: true }, speed: 0.3 }],
          },
        },
      },
      golden_thread: {
        label: 'live thread',
        dots: 5000,
        forms: {
          weaving: {
            thread: {
              palette: ['#d28a1a', '#f2be36', '#ffffff'],
              width: 0.002,
              speed: 0.02,
              shimmer: 0.7,
              loop: true,
            },
          },
        },
      },
    },
    scenes: [
      {
        name: 'water-coin',
        holds: {
          river: { as: 'pouring', at: [0.1, 0.2], size: 0.9, depth: 0.1 },
          swirl_orb: { at: [-0.2, 0], size: 0.4 },
          golden_thread: {
            as: 'weaving',
            follows: ['river', 'swirl_orb'],
            curve: { kind: 'cubic', loops: 0.5, loopSize: 0.1 },
          },
        },
      },
    ],
  };
}

const DEFAULT_STYLE: RenderStyle = {
  look: 'brushed',
  knobs: { ...DEFAULT_STYLE_KNOBS },
};

test('scene inspection exposes Look, Oil Paint & Impasto, Brush (with bristles for brush mark), and Light & Trail', () => {
  const book = sampleBook();
  const sections = particleInspectorAdapter.inspect(book, 0, DEFAULT_STYLE, null);
  assert.deepEqual(
    sections.map((s) => s.id),
    ['scene-look', 'scene-oil-paint', 'scene-brush', 'scene-atmosphere'],
  );

  const oilControls = sections.find((s) => s.id === 'scene-oil-paint')!.controls.map((c) => c.id);
  assert.ok(oilControls.includes('style.painterly'));
  assert.ok(oilControls.includes('style.brushScale'));
  assert.ok(oilControls.includes('style.framed'));

  const brushControls = sections.find((s) => s.id === 'scene-brush')!.controls.map((c) => c.id);
  assert.ok(brushControls.includes('style.bristles'));
  assert.ok(brushControls.includes('style.dry'));

  // Switching mark away from 'brush' hides bristle-specific knobs dynamically
  const softStyle: RenderStyle = { ...DEFAULT_STYLE, overrides: { mark: 'soft' } };
  const softSections = particleInspectorAdapter.inspect(book, 0, softStyle, null);
  const softBrushIds = softSections.find((s) => s.id === 'scene-brush')!.controls.map((c) => c.id);
  assert.ok(!softBrushIds.includes('style.bristles'));
});

test('entity inspection dynamically adapts to arrows, flows, spin, and thread', () => {
  const book = sampleBook();

  const riverSections = particleInspectorAdapter.inspect(book, 0, DEFAULT_STYLE, 'river');
  assert.deepEqual(
    riverSections.map((s) => s.id),
    ['entity-particles', 'entity-arrows', 'entity-flows', 'entity-placement', 'entity-transition'],
  );
  const dotsControl = riverSections[0].controls.find((c) => c.id === 'entity.dots');
  assert.ok(dotsControl && dotsControl.kind === 'slider');
  assert.equal(dotsControl.value, 4200);

  // Proportional scaling of braided arrow speeds
  const speedPatch = particleInspectorAdapter.translateChange(
    book,
    0,
    DEFAULT_STYLE,
    'river',
    'entity.arrows.speed',
    0.6,
  );
  assert.equal(speedPatch?.kind, 'hold');
  if (speedPatch?.kind === 'hold') {
    const nextArrows = speedPatch.hold.arrows as Array<{ speed: number }>;
    assert.equal(nextArrows.length, 2);
    // Original speeds 0.2 and 0.4 (avg 0.3) -> doubled to 0.4 and 0.8 (avg 0.6)
    assert.equal(nextArrows[0].speed, 0.4);
    assert.equal(nextArrows[1].speed, 0.8);
  }

  // Swirl orb gets Spin + swirl-specific Current controls
  const orbSections = particleInspectorAdapter.inspect(book, 0, DEFAULT_STYLE, 'swirl_orb');
  assert.ok(orbSections.some((s) => s.id === 'entity-spin'));
  const orbArrowIds = orbSections.find((s) => s.id === 'entity-arrows')!.controls.map((c) => c.id);
  assert.ok(orbArrowIds.includes('entity.arrows.swirlTurns'));
  assert.ok(orbArrowIds.includes('entity.arrows.swirlInward'));

  // Live thread gets Thread & Curve section
  const threadSections = particleInspectorAdapter.inspect(book, 0, DEFAULT_STYLE, 'golden_thread');
  assert.ok(threadSections.some((s) => s.id === 'entity-thread'));
});

test('selected Book backplate without a hold gets an all-scenes size-only placement inspector', () => {
  const book: BookDocument = {
    ...sampleBook(),
    backplates: [
      { id: 'far_hills', depth: 0.6, size: 1.3 },
      { id: 'hidden_sky', depth: 0.9, size: 1.1, visible: false },
      { id: 'twin', depth: 0.2, size: 1 },
      { id: 'twin', depth: 0.3, size: 1 },
      { id: 'river', depth: 0.5, size: 1.5 },
    ],
  };

  const sections = particleInspectorAdapter.inspect(book, 0, DEFAULT_STYLE, 'far_hills');
  assert.equal(sections.length, 1);
  const [placement] = sections;
  assert.equal(placement.scope, 'entity');
  assert.equal(placement.targetId, 'far_hills');
  assert.match(`${placement.title} ${placement.summary}`, /all scenes/i);
  assert.deepEqual(placement.controls, [
    { kind: 'slider', id: 'entity.size', label: 'Size', value: 1.3, min: 0.05, max: 2.2, step: 0.02 },
  ]);

  // Same size spec as the hold placement slider; no move/depth for planes
  const riverSize = particleInspectorAdapter
    .inspect(sampleBook(), 0, DEFAULT_STYLE, 'river')
    .find((s) => s.id === 'entity-placement')!
    .controls.find((c) => c.id === 'entity.size');
  assert.deepEqual({ ...placement.controls[0], value: 0 }, { ...riverSize!, value: 0 });

  // Hidden or ambiguous backplates fall back to scene inspection
  for (const id of ['hidden_sky', 'twin']) {
    const ids = particleInspectorAdapter.inspect(book, 0, DEFAULT_STYLE, id).map((s) => s.id);
    assert.ok(ids.includes('scene-look'), `${id} should fall back to scene sections`);
  }

  // A matching hold keeps priority over a same-id backplate
  const riverIds = particleInspectorAdapter.inspect(book, 0, DEFAULT_STYLE, 'river').map((s) => s.id);
  assert.ok(riverIds.includes('entity-particles'));
  const riverPlacement = particleInspectorAdapter
    .inspect(book, 0, DEFAULT_STYLE, 'river')
    .find((s) => s.id === 'entity-placement')!;
  assert.ok(riverPlacement.controls.some((c) => c.id === 'entity.x'));
});

test('translateChange produces valid style and hold patches for dots, color, and look', () => {
  const book = sampleBook();

  const dotsPatch = particleInspectorAdapter.translateChange(
    book,
    0,
    DEFAULT_STYLE,
    'river',
    'entity.dots',
    9600,
  );
  assert.deepEqual(dotsPatch, {
    kind: 'hold',
    entityId: 'river',
    label: 'River: 9,600 dots',
    hold: { dots: 9600 },
  });

  const glowPatch = particleInspectorAdapter.translateChange(
    book,
    0,
    DEFAULT_STYLE,
    null,
    'style.glow',
    0.85,
  );
  assert.deepEqual(glowPatch, {
    kind: 'style',
    label: 'Glow 0.85',
    overrides: { glow: 0.85 },
  });

  const groundPatch = particleInspectorAdapter.translateChange(
    book,
    0,
    DEFAULT_STYLE,
    null,
    'style.ground',
    '#f7f4ec',
  );
  assert.deepEqual(groundPatch, {
    kind: 'style',
    label: 'Background #F7F4EC',
    overrides: { ground: [247, 244, 236] },
  });

  const oilBlendPatch = particleInspectorAdapter.translateChange(
    book,
    0,
    DEFAULT_STYLE,
    null,
    'style.painterly',
    0.72,
  );
  assert.deepEqual(oilBlendPatch, {
    kind: 'style',
    label: 'Matted paint 0.72',
    overrides: { painterly: 0.72 },
  });

  const framePatch = particleInspectorAdapter.translateChange(
    book,
    0,
    DEFAULT_STYLE,
    null,
    'style.framed',
    true,
  );
  assert.deepEqual(framePatch, {
    kind: 'style',
    label: 'Deckled frame on',
    overrides: { framed: 1 },
  });

  // Native-only look keys (`matte`, `contrast`) emitted by AI recipes must NEVER throw in JS `styleOf()`.
  const resolvedNative = styleOf(
    resolveRenderStyle(DEFAULT_STYLE, {
      ground: '#101420',
      paper: 0.4,
      relief: 0.7,
      grain: 0.6,
      matte: 0.3,
      contrast: 1.1,
      glow: 0.2,
      vivid: 1.1,
    }),
  );
  assert.deepEqual(resolvedNative.ground, [16, 20, 32]);
  assert.equal(resolvedNative.paper, 0.4);
  assert.equal(resolvedNative.grain, 0.6);
  assert.equal(resolvedNative.vivid, 1.1);

  // `ground` wins over legacy `bg` (matching Rust `looks.rs` precedence).
  const groundWins = styleOf(
    resolveRenderStyle(DEFAULT_STYLE, { ground: '#ffffff', bg: '#000000' }),
  );
  assert.deepEqual(groundWins.ground, [255, 255, 255]);
});

test('multi-form entities expose entity.form picker and clear stale form-specific hold fields on switch', () => {
  const book: BookDocument = {
    name: 'The Gull',
    entities: {
      her: {
        forms: {
          gliding: { painting: 'gull_gliding', swing: [{ part: 'left', angle: 0.3, duration: 2 }] },
          skimming: { painting: 'gull_skimming' },
          climbing: { painting: 'gull_climbing' },
        },
      },
      boat: {
        forms: {
          v000: { painting: 'boat_000' },
          v090: { painting: 'boat_090' },
          v180: { painting: 'boat_180' },
        },
      },
    },
    scenes: [
      {
        name: 'Opening',
        holds: {
          her: { as: 'gliding', at: [0, 0], size: 0.5, swing: [{ part: 'left', angle: 0.4, duration: 2 }] },
          boat: { as: 'v000', at: [0.1, 0.2], size: 0.6 },
        },
      },
    ],
  };

  const herSections = particleInspectorAdapter.inspect(book, 0, DEFAULT_STYLE, 'her');
  assert.equal(herSections[0].id, 'entity-form');
  const formCtrl = herSections[0].controls[0];
  assert.equal(formCtrl.kind, 'select');
  assert.equal(formCtrl.id, 'entity.form');
  assert.equal(formCtrl.value, 'gliding');

  // Switching `her` from `gliding` -> `skimming` nulls out stale `swing` / form-specific keys
  const switchPatch = particleInspectorAdapter.translateChange(
    book,
    0,
    DEFAULT_STYLE,
    'her',
    'entity.form',
    'skimming',
  );
  assert.equal(switchPatch?.kind, 'hold');
  if (switchPatch?.kind === 'hold') {
    assert.equal(switchPatch.hold.as, 'skimming');
    assert.equal(switchPatch.hold.swing, null);
    assert.equal(switchPatch.hold.arrows, null);
    assert.equal(switchPatch.hold.flows, null);
  }

  // Unknown form name is rejected cleanly
  assert.equal(
    particleInspectorAdapter.translateChange(book, 0, DEFAULT_STYLE, 'her', 'entity.form', 'nonexistent'),
    null,
  );
});

test('particle scene dials carry sweetRange & locks and declarative TransitionRegistry exposes all GPU fluid wind, river, whirl, burst, and morph modes', () => {
  const locked = new Set(['style.glow']);
  const sections = inspectSceneSections(DEFAULT_STYLE, locked);
  assert.ok(sections.every((s) => s.role === 'dials'));
  const controls = sections.flatMap((s) => s.controls);
  const glowCtrl = controls.find((c) => c.id === 'style.glow');
  assert.ok(glowCtrl && glowCtrl.kind === 'slider' && glowCtrl.locked === true);

  const rolled = exploreControls(sections, locked, { count: 2, mode: 'sweet_only', seed: 'test-42' });
  assert.equal(rolled.length, 2);
  assert.equal(rolled[0].values['style.glow'], undefined, 'locked control must never be rolled');

  // Default transition is GPU Fluid Wind (`starry`), with all 6 fluid wind modes + physics knobs + summary + preview action
  const windSec = buildParticleTransitionSection(DEFAULT_PARTICLE_TRANSITION, {
    scopeMode: 'all',
    activeStateLabel: 'Scene 1',
    includePreviewAction: true,
  });
  assert.equal(windSec.role, 'transition');
  assert.equal(windSec.summary, 'Starry Wind · 4.8s');
  const windFieldCtrl = windSec.controls.find((c) => c.id === 'particle.transition.windMode');
  assert.ok(windFieldCtrl && windFieldCtrl.kind === 'select');
  assert.deepEqual(
    windFieldCtrl.options.map((o) => o.value),
    ['starry', 'vortices', 'tide', 'trade', 'gather', 'still'],
  );
  assert.ok(windSec.controls.some((c) => c.id === 'particle.transition.swirl'));
  assert.ok(windSec.controls.some((c) => c.id === 'particle.transition.preview' && c.kind === 'action'));

  // River family exposes all 13 river paths + air eddies + bright mid-flight paint
  const riverSec = buildParticleTransitionSection({
    kind: 'river',
    values: { river: 'windings', duration: 4.5, shows: 0.9, drift: 0.35, eddies: true },
  });
  assert.equal(riverSec.role, 'transition');
  assert.equal(riverSec.summary, 'Twin Rivers · 4.5s');
  const riverCtrl = riverSec.controls.find((c) => c.id === 'particle.transition.river');
  assert.ok(riverCtrl && riverCtrl.kind === 'select');
  assert.equal(riverCtrl.value, 'windings');
  assert.equal(riverCtrl.options.length, 13);

  // Every registered transition family must emit strictly valid PLAIN manner keys (never `stroke`, which is a Show property)
  const plainKeys = new Set(Object.keys(PLAIN));
  for (const def of PARTICLE_TRANSITION_REGISTRY.list()) {
    const manner = buildParticleTransitionManner(createParticleTransitionConfig(def.id as ParticleTransitionKind));
    for (const k of Object.keys(manner)) {
      assert.ok(plainKeys.has(k), `Transition "${def.id}" emitted non-PLAIN manner key "${k}"`);
    }
  }
});

test('recursive ancestor cascade resolves Enter and Exit independently across children & on-attached nodes', () => {
  const book: BookDocument = {
    name: 'Maple Tree',
    entities: {
      maple_trunk: {
        label: 'Maple Trunk',
        transition: { enter: { kind: 'fade', delay: 0.25 }, split: true },
        forms: { main: { body: { shape: 'ball', r: 0.2 }, palette: ['#8b5a2b'] } },
      },
      maple_left: {
        label: 'Maple Left',
        forms: { main: { body: { shape: 'ball', r: 0.15 }, palette: ['#c44'] } },
      },
      maple_right: {
        label: 'Maple Right',
        transition: { exit: { kind: 'wind', windMode: 'vortices' }, split: true },
        forms: { main: { body: { shape: 'ball', r: 0.15 }, palette: ['#d55'] } },
      },
      leaf_bud: {
        label: 'Leaf Bud',
        forms: { main: { body: { shape: 'ball', r: 0.08 }, palette: ['#e77'] } },
      },
      boat: {
        label: 'Boat',
        forms: { main: { body: { shape: 'ball', r: 0.2 }, palette: ['#79a'] } },
      },
    },
    scenes: [
      {
        name: 'Scene 1',
        holds: {
          maple_trunk: {
            at: [0, 0],
            size: 0.6,
            children: {
              maple_left: {
                at: [-0.2, -0.1],
                size: 0.5,
                children: {
                  leaf_bud: { at: [0, -0.1], size: 0.4 },
                },
              },
            },
          },
          maple_right: { on: 'maple_trunk', at: [0.2, -0.1], size: 0.5 },
        },
      },
      {
        name: 'Scene 2',
        holds: {
          boat: {
            at: [0, 0.2],
            size: 0.5,
            transition: { enter: { kind: 'fade', delay: 0.4 }, exit: { kind: 'wind', windMode: 'still' }, split: true },
          },
        },
      },
    ],
  };

  // Maple Trunk overrides Enter only; Exit inherits Canvas
  const trunk = resolveNodeTransition(book, 0, 'maple_trunk', 'Starry Wind · 4.8s');
  assert.equal(trunk.enter.override?.kind, 'fade');
  assert.equal(trunk.enter.override?.delay, 0.25);
  assert.equal(trunk.enter.inherited, false);
  assert.equal(trunk.exit.override, null);
  assert.equal(trunk.exit.sourceLabel, 'Starry Wind');
  assert.equal(trunk.summary, 'Fade / Inherit');

  // Grandchild `leaf_bud` (via nested hold.children) inherits Enter from Maple Trunk and Exit from Canvas
  const bud = resolveNodeTransition(book, 0, 'leaf_bud', 'Starry Wind · 4.8s');
  assert.deepEqual(bud.ancestors, ['leaf_bud', 'maple_left', 'maple_trunk']);
  assert.equal(bud.enter.override?.kind, 'fade');
  assert.equal(bud.enter.sourceNodeId, 'maple_trunk');
  assert.equal(bud.enter.inherited, true);
  assert.equal(bud.exit.override, null);
  assert.equal(bud.summary, 'Inherit · Maple Trunk');

  // `maple_right` (via hold.on) overrides Exit -> Vortices while still inheriting Enter -> Fade from Maple Trunk!
  const right = resolveNodeTransition(book, 0, 'maple_right', 'Starry Wind · 4.8s');
  assert.deepEqual(right.ancestors, ['maple_right', 'maple_trunk']);
  assert.equal(right.enter.override?.kind, 'fade');
  assert.equal(right.enter.sourceNodeId, 'maple_trunk');
  assert.equal(right.exit.override?.kind, 'wind');
  assert.equal(right.exit.override?.windMode, 'vortices');
  assert.equal(right.exit.inherited, false);
  assert.equal(right.summary, 'Inherit / Vortices');

  // Boat in Scene 2 has per-State (hold-level) split override: Fade / Still Wind
  const boatSec = buildEntityTransitionSection(book, 1, 'boat', 'Winding River · 4.8s');
  assert.equal(boatSec.summary, 'Fade / Still Wind');
  assert.ok(boatSec.controls.some((c) => c.id === 'entity.transition.enter' && c.kind === 'select' && c.value === 'fade'));
  assert.ok(boatSec.controls.some((c) => c.id === 'entity.transition.exit' && c.kind === 'select' && c.value === 'wind:still'));
  assert.ok(boatSec.controls.some((c) => c.id === 'entity.transition.previewIn' && c.kind === 'action'));

  // Translating scope switch from state -> all emits atomic batch clearing hold and setting entity
  const scopePatch = translateEntityTransitionChange(book, 1, 'boat', 'entity.transition.scope', 'all');
  assert.equal(scopePatch?.kind, 'batch');
  if (scopePatch?.kind === 'batch') {
    assert.equal(scopePatch.patches.length, 2);
    assert.equal(scopePatch.patches[0].kind, 'hold');
    assert.equal(scopePatch.patches[1].kind, 'entity');
  }
});

test('byEntity overrides carve overridden entities out of River mode in real particle-shapes change()', () => {
  const book: BookDocument = {
    entities: {
      gull: {
        dots: 300,
        forms: { main: { painting: { shape: 'ball', colours: ['#fff8e0', '#ffffff'] } } },
      },
      boat: {
        dots: 300,
        transition: { enter: { kind: 'fade', delay: 0.2, duration: 1.5 }, exit: { kind: 'cut' }, split: true },
        forms: { main: { painting: { shape: 'ball', colours: ['#4477aa', '#88bbdd'] } } },
      },
    },
    scenes: [
      {
        name: 'Opening',
        holds: {
          gull: { at: [-0.3, 0], size: 0.4 },
        },
      },
      {
        name: 'Arrival',
        holds: {
          boat: { at: [0.3, 0.2], size: 0.5 },
        },
      },
    ],
  };

  // Sanitize transition metadata so bookOf() accepts the Book cleanly with zero unknown-key errors
  const cleanBook = {
    entities: sanitizeEntitiesForCompile(book.entities),
    scenes: book.scenes.map((s) => ({ ...s, holds: sanitizeHoldsForCompile(s.holds) })),
  };
  const compiled = bookOf({ book: cleanBook }, { rate: 60, budget: 600 });
  const byEntity = compileBookEntityTransitions(book, compiled, 0, 1);
  assert.ok(byEntity, 'expected compiled byEntity map for boat enter fade');

  const boatId = compiled.entityId('boat');
  assert.equal(byEntity[boatId]?.enter?.kind, 'fade');

  // Compile River-mode manner (apart: null!) + byEntity and run real createShow + show.tap() end-to-end
  const riverManner = {
    ...buildParticleTransitionManner(createParticleTransitionConfig('river', { river: 'wind', duration: 4.0 })),
    byEntity,
  };
  const show = createShow(compiled, { page: 0 });
  show.tap?.(1, 0, riverManner);

  // Evaluate frames across the transition via real change(): boat enters in place (fade) while gull flows out via River
  const shownFn = (show as unknown as { shown: (t: number) => { at: (t: number) => { n: number; x: Float32Array; y: Float32Array; a: Float32Array } } }).shown;
  const mid = shownFn(110).at(110);
  const end = shownFn(260).at(260);
  assert.ok(mid.n > 0 && end.n > 0, 'transition must render valid frames');
  for (let i = 0; i < mid.n; i++) {
    assert.ok(Number.isFinite(mid.x[i]) && Number.isFinite(mid.y[i]), 'mid-frame coordinates must stay finite');
  }

  // Interrupt mid-flight at tick 60 back to scene 0 with `boat` Exit Cut: must not throw or produce NaN
  const reverseByEntity = compileBookEntityTransitions(book, compiled, 1, 0);
  assert.equal(reverseByEntity?.[boatId]?.exit?.kind, 'cut');
  show.tap?.(0, 60, {
    ...buildParticleTransitionManner(createParticleTransitionConfig('wind', { windMode: 'starry', duration: 3.0 })),
    ...(reverseByEntity ? { byEntity: reverseByEntity } : {}),
  });
  const interruptedMid = shownFn(120).at(120);
  assert.ok(interruptedMid.n > 0, 'interrupted mid-flight transition must render valid frames');
  for (let i = 0; i < interruptedMid.n; i++) {
    assert.ok(
      Number.isFinite(interruptedMid.x[i]) && Number.isFinite(interruptedMid.y[i]),
      'interrupted mid-flight coordinates must stay finite',
    );
  }
  show.letGo?.();
});
