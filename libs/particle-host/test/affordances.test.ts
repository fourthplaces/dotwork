import test from 'node:test';
import assert from 'node:assert/strict';
import { bookOf, createShow } from '@dotwork/particle-shapes';
import {
  buildStoryboardTimeline,
  createParticleBehaviorBridge,
  DEFAULT_PARTICLE_TRANSITION,
  describeBookInterface,
  evaluateDriverBindings,
  mergeDriverSpecs,
  resolveCueTransition,
  resolveEntityByReference,
  storyboardTickForProgress,
  type BookDocument,
} from '../src/index.ts';

function makeTinyPainting(name: string, parts?: string[]) {
  const n = 24;
  const x = Array.from({ length: n }, (_, i) => 20 + (i % 6) * 12);
  const y = Array.from({ length: n }, (_, i) => 20 + Math.floor(i / 6) * 12);
  const z = Array.from({ length: n }, () => 0);
  const a = Array.from({ length: n }, () => 0.9);
  const c = Array.from({ length: n }, () => 0);
  const s = Array.from({ length: n }, () => 0.8);
  const o = Array.from({ length: n }, () => 0);
  return {
    name,
    width: 120,
    height: 120,
    painted: n,
    palette: ['#e8c45a', '#8ec4e6'],
    x,
    y,
    z,
    a,
    c,
    s,
    o,
    ...(parts ? { parts, p: Array.from({ length: n }, (_, i) => i % parts.length) } : {}),
  };
}

function makeSampleBook(): BookDocument {
  const paintings = {
    'ent.butterfly': makeTinyPainting('ent.butterfly', ['body', 'left_wing', 'right_wing']),
    'ent.orb': makeTinyPainting('ent.orb'),
  };
  return {
    title: 'Affordance Test Book',
    evenDots: true,
    look: { bg: '#f7f3ea', paper: 0.25, dab: 0.7 },
    changes: {
      breath: { duration: 1.5, river: 'wind', keeps: 1, shows: 1, drift: 0.2 },
      still: { duration: 1.0, river: 'straight', keeps: 0, shows: 1, drift: 0.1 },
    },
    change: 'breath',
    entities: {
      craig_butterfly: {
        label: 'the pastel butterfly',
        dots: 24,
        brush: 0.2,
        forms: { gliding: { painting: 'ent.butterfly' } },
      },
      warm_orb: {
        label: 'golden orb of warmth',
        dots: 24,
        brush: 0.2,
        forms: { floating: { painting: 'ent.orb' } },
      },
      golden_thread: {
        label: 'the continuous golden thread',
        dots: 24,
        brush: 0.2,
        forms: {
          weaving: {
            thread: {
              palette: ['#e8c45a', '#fae194'],
              width: 0.002,
              speed: 0.02,
              loop: true,
            },
          },
        },
      },
    },
    scenes: [
      {
        name: 'Zero',
        holds: {
          warm_orb: { as: 'floating', at: [0, 0], size: 0.2 },
        },
      },
      {
        name: 'Butterfly',
        holds: {
          craig_butterfly: { as: 'gliding', at: [0, 0], size: 0.4 },
          warm_orb: { as: 'floating', at: [-0.2, 0.1], size: 0.14 },
          golden_thread: {
            as: 'weaving',
            follows: ['warm_orb', { of: 'craig_butterfly', offset: [0.05, 0, 0] }],
          },
        },
      },
    ],
    cues: {
      lift_butterfly: {
        label: 'Lift Butterfly',
        after: 'Butterfly',
        holds: {
          craig_butterfly: { at: [0.16, -0.18], size: 0.52 },
        },
        manner: 'breath',
        look: { glow: 0.5 },
      },
      jump_zero: {
        label: 'Return to Zero',
        scene: 'Zero',
        manner: 'still',
      },
    },
    drivers: {
      scroll: {
        label: 'Page Scroll',
        min: 0,
        max: 1,
        bindings: [
          { kind: 'entity', entityId: 'craig_butterfly', prop: 'y', from: 0, to: -0.2, curve: 'smooth' },
          { kind: 'look', key: 'vivid', from: 0.9, to: 1.4, curve: 'linear' },
        ],
      },
      audioLevel: {
        label: 'Voice / Audio Level',
        min: 0,
        max: 1,
        bindings: [
          { kind: 'entity', entityId: 'warm_orb', prop: 'scale', from: 1.0, to: 1.35, curve: 'easeOut' },
          { kind: 'look', key: 'glow', from: 0, to: 0.8 },
        ],
      },
    },
    paintings,
  };
}

test('describeBookInterface extracts canonical entities, parts, manners, drivers, and cues', () => {
  const book = makeSampleBook();
  const iface = describeBookInterface(book, { scroll: 0.5, audioLevel: 0.25 });

  assert.equal(iface.title, 'Affordance Test Book');
  assert.deepEqual(iface.manners, ['breath', 'still']);
  assert.equal(iface.scenes.length, 2);
  assert.equal(iface.cues.length, 2);
  assert.equal(iface.drivers.length, 2);

  const bf = iface.entities.find((e) => e.id === 'craig_butterfly');
  assert.ok(bf);
  assert.equal(bf.label, 'the pastel butterfly');
  assert.deepEqual(bf.parts, ['body', 'left_wing', 'right_wing']);
  assert.deepEqual(bf.scenes, ['Butterfly']);
});

test('resolveEntityByReference maps spoken phrases and parts to canonical Paperclip IDs', () => {
  const book = makeSampleBook();

  const byPhrase = resolveEntityByReference(book, 'the butterfly');
  assert.equal(byPhrase?.entityId, 'craig_butterfly');

  const byPart = resolveEntityByReference(book, 'left wing');
  assert.equal(byPart?.entityId, 'craig_butterfly');
  assert.equal(byPart?.part, 'left_wing');

  const byThread = resolveEntityByReference(book, 'golden thread');
  assert.equal(byThread?.entityId, 'golden_thread');
});

test('evaluateDriverBindings maps continuous external drivers to look knobs and entity transforms', () => {
  const book = makeSampleBook();
  const specs = mergeDriverSpecs(book);
  const evalMid = evaluateDriverBindings({ scroll: 0.5, audioLevel: 1.0 }, specs);

  assert.equal(evalMid.scrubTick, null); // custom scroll binding overrides default time scrub
  assert.ok(Math.abs((evalMid.entityTransforms.craig_butterfly?.y ?? 0) - -0.1) < 1e-6);
  assert.ok(Math.abs((evalMid.entityTransforms.warm_orb?.scale ?? 1) - 1.35) < 1e-6);
  assert.ok(Math.abs((evalMid.lookOverrides.vivid ?? 0) - 1.15) < 1e-6);
  assert.ok(Math.abs((evalMid.lookOverrides.glow ?? 0) - 0.8) < 1e-6);
});

test('driver deltas warp moved entities and tethered threads via ParticleBehaviorBridge', () => {
  const book = makeSampleBook();
  const paintings = book.paintings as Record<string, unknown>;
  const compileBook = { ...book };
  delete compileBook.paintings;
  delete compileBook.look;
  delete compileBook.cues;
  delete compileBook.drivers;

  const compiled = bookOf({ book: compileBook, paintingNamed: (n) => paintings[n] }, { rate: 60 });
  const pic = compiled.picture(1);
  const raw = pic.at(10);
  const origY = Float32Array.from(raw.y!);

  const bridge = createParticleBehaviorBridge();
  bridge.setScene(book, 1);
  bridge.setDriverDeltas({ craig_butterfly: { y: -0.18 } });

  const warped = bridge.applyToFrame(raw, compiled, pic.entity);
  const bfId = compiled.entityId('craig_butterfly');
  const threadId = compiled.entityId('golden_thread');

  let bfShifted = 0;
  let threadShifted = 0;
  for (let i = 0; i < raw.n; i++) {
    const dy = warped.y![i] - origY[i];
    if (pic.entity![i] === bfId && dy < -0.15) bfShifted++;
    if (pic.entity![i] === threadId && dy < -0.01) threadShifted++;
  }
  assert.ok(bfShifted > 0, 'butterfly dots should shift upward with scroll driver');
  assert.ok(threadShifted > 0, 'golden thread tethered to butterfly should follow upward');
});

test('resolveCueTransition + show.tap execute non-linear, backward, and partial sub-scene morphs', () => {
  const book = makeSampleBook();
  const paintings = book.paintings as Record<string, unknown>;
  const compileBook = { ...book };
  delete compileBook.paintings;
  delete compileBook.look;
  delete compileBook.cues;
  delete compileBook.drivers;

  const compiled = bookOf({ book: compileBook, paintingNamed: (n) => paintings[n] }, { rate: 60 });
  const show = createShow(compiled, { page: 0 });

  // Forward jump: Zero -> Butterfly
  show.tap?.(1, 10, compiled.manner?.('breath'));
  const midFwd = show.at(25);
  assert.ok(midFwd.n > 0);

  // Mid-flight partial cue on Butterfly: lift just craig_butterfly via book.state()
  const liftCue = resolveCueTransition(book, 1, 'lift_butterfly');
  assert.ok(liftCue?.statePatch);
  assert.equal(liftCue?.look?.glow, 0.5);
  show.tap?.(liftCue!.statePatch!, 26, compiled.manner?.(liftCue!.manner));
  const midLift = show.at(45);
  assert.ok(midLift.n > 0);

  // Backward jump: Butterfly (lifted) -> Zero
  const backCue = resolveCueTransition(book, 1, 'jump_zero');
  assert.equal(backCue?.sceneIndex, 0);
  show.tap?.(backCue!.sceneIndex!, 50, compiled.manner?.(backCue!.manner));
  const settled = show.at(200);
  assert.ok(settled.n > 0);
});

test('buildStoryboardTimeline scrubs deterministically forward, mid-morph, and backward across scenes', () => {
  const book = makeSampleBook();
  const paintings = book.paintings as Record<string, unknown>;
  const compileBook = { ...book };
  delete compileBook.paintings;
  delete compileBook.look;
  delete compileBook.cues;
  delete compileBook.drivers;

  const compiled = bookOf({ book: compileBook, paintingNamed: (n) => paintings[n] }, { rate: 60 });
  const timeline = buildStoryboardTimeline({
    compiled,
    book,
    transitionConfig: DEFAULT_PARTICLE_TRANSITION,
  });

  assert.equal(timeline.sceneCount, 2);
  assert.equal(timeline.totalTicks, 240);

  const t0 = storyboardTickForProgress(0, timeline.totalTicks);
  const tMid = storyboardTickForProgress(0.45, timeline.totalTicks);
  const tEnd = storyboardTickForProgress(1, timeline.totalTicks);

  assert.equal(timeline.show.page?.(t0), 0);
  assert.equal(timeline.show.page?.(tEnd), 1);
  // Two-clock boundary: settled chapters (0% and 100%) are NOT turning (ambient 60fps waves alive),
  // while mid-transition (45%) IS turning (1:1 reversible scroll scrubbing).
  assert.equal(Boolean(timeline.show.turning?.(t0)), false);
  assert.equal(Boolean(timeline.show.turning?.(tMid)), true);
  assert.equal(Boolean(timeline.show.turning?.(tEnd)), false);

  const frameStart1 = timeline.show.at(t0);
  const frameMid1 = timeline.show.at(tMid);
  const frameEnd = timeline.show.at(tEnd);
  // Scrub backward to exact mid-morph tick and start tick — deterministic!
  const frameMidBack = timeline.show.at(tMid);
  const frameStartBack = timeline.show.at(t0);

  assert.ok(frameStart1.n > 0 && frameMid1.n > 0 && frameEnd.n > 0);
  assert.equal(frameMidBack.n, frameMid1.n);
  assert.equal(frameStartBack.n, frameStart1.n);
  assert.equal(timeline.show.page?.(t0), 0);
});
