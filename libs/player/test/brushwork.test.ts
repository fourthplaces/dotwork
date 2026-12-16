// Tests: engines/brushworkPlayback.ts — portable eligibility, the JS one-copy plane rule, the portable
// clock, transition override / restore, GPU session failure paths and the WebAssembly load fallback.
// No DOM, no WASM, no GPU.

import { describe, it } from 'node:test';
import assert from 'node:assert/strict';

import {
  authoredPassages,
  createTransitionControl,
  hasInlinePlaneImagery,
  loadPortableRenderer,
  openPortableSession,
  PortableClockStepper,
  portablePlaneCoverage,
  shouldUsePortableBrushwork,
  withoutPaintedPlaneDuplicates,
  type PortableClock,
} from '../src/engines/brushworkPlayback.ts';
import { DotworkError } from '../src/types.ts';

type Json = Record<string, unknown>;

// -- helpers ----------------------------------------------------------------

/** A packed multiplane book: plane `sky` peeled to a painted `sky` hold, plus an independent `boat`. */
function packedBook(overrides: Json = {}): Json {
  return {
    paintings: { skyPaint: { dots: [] }, boatPaint: { dots: [] } },
    entities: {
      sky: { forms: { main: { painting: 'skyPaint' } } },
      boat: { forms: { main: { painting: 'boatPaint' } } },
    },
    backplates: [{ id: 'sky', imageUrl: 'sky.png', depth: 0.9, size: 1 }],
    scenes: [
      { name: 'a', holds: { sky: { at: [0, 0] }, boat: { at: [0.1, 0.2] } } },
      { name: 'b', holds: { sky: { at: [0, 0] }, boat: { at: [0.3, 0.2] } } },
    ],
    ...overrides,
  };
}

/** The compiler's nested peel: `cottage` holding its window `light_3`, each plate bound to its painting, plus `pollen`. */
function cottageBook(): Json {
  const scene = (name: string) => ({
    name,
    holds: { cottage: { at: [0, 0], children: { light_3: { at: [0.1, 0.1] } } }, pollen: { at: [0.5, 0.5] } },
  });
  return {
    paintings: { cottagePaint: { dots: [] }, windowPaint: { dots: [] }, pollenPaint: { dots: [] } },
    entities: {
      cottage: { forms: { main: { painting: 'cottagePaint' } } },
      light_3: { forms: { main: { painting: 'windowPaint' } } },
      pollen: { forms: { main: { painting: 'pollenPaint' } } },
    },
    backplates: [
      { id: 'cottage', painting: 'cottagePaint', imageUrl: 'cottage.png' },
      { id: 'light_3', painting: 'windowPaint', imageUrl: 'window.png' },
    ],
    scenes: [scene('a'), scene('b')],
  };
}

const always = () => true;
const never = () => false;
const clock = (transition_secs: number, ambient_secs = transition_secs, calm = false): PortableClock => ({
  transition_secs,
  ambient_secs,
  calm,
});

function holdKeys(book: Json, scene = 0): string[] {
  return Object.keys(((book.scenes as Json[])[scene]!.holds as Json) ?? {});
}

// -- portable eligibility ---------------------------------------------------

describe('portablePlaneCoverage', () => {
  it('accepts a book with no planes (eligibility is unchanged for ordinary books)', () => {
    const book = packedBook({ backplates: undefined });
    assert.deepEqual(portablePlaneCoverage(book), { ok: true, uncovered: [] });
  });

  it('refuses a legacy image-only plane that no painted hold stands in for', () => {
    const book = packedBook({ backplates: [{ id: 'mountains', imageUrl: 'm.png', depth: 0.8, size: 1 }] });
    assert.deepEqual(portablePlaneCoverage(book), { ok: false, uncovered: ['mountains'] });
  });

  it('accepts a plane whose painted hold is in every scene', () => {
    assert.equal(portablePlaneCoverage(packedBook()).ok, true);
  });

  it('refuses a plane painted in only some scenes', () => {
    const book = packedBook();
    (book.scenes as Json[])[1] = { name: 'b', holds: { boat: { at: [0, 0] } } };
    assert.deepEqual(portablePlaneCoverage(book).uncovered, ['sky']);
  });

  it('finds painted holds nested in children and held `of` another definition', () => {
    const book = packedBook({
      entities: {
        ground: { forms: { main: { painting: 'boatPaint' } } },
        skyDef: { forms: { main: { painting: 'skyPaint' } } },
      },
      scenes: [{ name: 'a', holds: { ground: { children: { sky: { of: 'skyDef', at: [0, 0] } } } } }],
    });
    assert.equal(portablePlaneCoverage(book).ok, true);
  });

  it('ignores hidden and fully transparent planes', () => {
    const book = packedBook({
      backplates: [
        { id: 'gone', imageUrl: 'g.png', visible: false },
        { id: 'clear', imageUrl: 'c.png', opacity: 0 },
      ],
    });
    assert.equal(portablePlaneCoverage(book).ok, true);
  });

  it('needs a real painting: missing names and procedural clouds do not count', () => {
    const missing = packedBook({ paintings: { boatPaint: {} } });
    assert.equal(portablePlaneCoverage(missing).ok, false);
    const procedural = packedBook({
      entities: { sky: { forms: { main: { painting: { kind: 'galaxy' } } } }, boat: { forms: { main: { painting: 'boatPaint' } } } },
    });
    assert.equal(portablePlaneCoverage(procedural).ok, false);
  });

  it('needs the bundled asset of a .dwpt painting', () => {
    const book = packedBook({
      paintings: { skyPaint: { format: 'dwpt/v1', asset: 'sha256:sky' }, boatPaint: {} },
    });
    assert.equal(portablePlaneCoverage(book, (key) => key === 'sha256:sky').ok, true);
    assert.equal(portablePlaneCoverage(book, never).ok, false);
  });

  it('checks the form the hold shows (`as`, else `main`, else every form)', () => {
    const forms = { main: { painting: 'skyPaint' }, bare: { shape: 'ball' } };
    const shownBare = packedBook({ entities: { sky: { forms }, boat: {} } });
    for (const s of shownBare.scenes as Json[]) ((s.holds as Json).sky as Json).as = 'bare';
    assert.equal(portablePlaneCoverage(shownBare).ok, false);

    const noMain = packedBook({ entities: { sky: { forms: { a: { painting: 'skyPaint' }, b: {} } } } });
    assert.equal(portablePlaneCoverage(noMain).ok, false, 'first form depends on key order: all must be painted');
  });

  it('refuses planes when the book has no scenes', () => {
    assert.equal(portablePlaneCoverage(packedBook({ scenes: [] })).ok, false);
  });
});

// -- JS one-copy rule -------------------------------------------------------

describe('withoutPaintedPlaneDuplicates', () => {
  it('drops the painted duplicate where the plane image is available and keeps independent actors', () => {
    const book = packedBook();
    const before = JSON.stringify(book);
    const out = withoutPaintedPlaneDuplicates(book, always);
    assert.deepEqual(out.removed, ['sky']);
    assert.deepEqual(holdKeys(out.book, 0), ['boat']);
    assert.deepEqual(holdKeys(out.book, 1), ['boat']);
    assert.equal((out.book.backplates as Json[]).length, 1, 'the plane image stays');
    assert.equal(JSON.stringify(book), before, 'the given book is never mutated');
  });

  it('keeps both when the plane image is not available', () => {
    const book = packedBook();
    const out = withoutPaintedPlaneDuplicates(book, never);
    assert.equal(out.book, book);
    assert.deepEqual(out.removed, []);
  });

  it('keeps holds that are not verified paintings', () => {
    const book = packedBook({ entities: { sky: { forms: { main: { shape: 'ball' } } }, boat: { forms: { main: { painting: 'boatPaint' } } } } });
    const out = withoutPaintedPlaneDuplicates(book, always);
    assert.deepEqual(out.removed, []);
    assert.deepEqual(out.kept, [{ id: 'sky', reason: 'not-painted' }]);
  });

  it('accepts the host shorthand painted entity (no forms)', () => {
    const book = packedBook({ entities: { sky: { painting: 'skyPaint' }, boat: { forms: { main: { painting: 'boatPaint' } } } } });
    assert.deepEqual(withoutPaintedPlaneDuplicates(book, always).removed, ['sky']);
  });

  it('keeps a duplicate that holds children', () => {
    const book = packedBook();
    ((book.scenes as Json[])[0]!.holds as Json).sky = { children: { bird: { of: 'boat' } } };
    const out = withoutPaintedPlaneDuplicates(book, always);
    assert.deepEqual(out.kept, [{ id: 'sky', reason: 'children' }]);
  });

  it('keeps a duplicate another hold names (on / follows)', () => {
    const book = packedBook();
    ((book.scenes as Json[])[1]!.holds as Json).boat = { on: 'sky' };
    assert.deepEqual(withoutPaintedPlaneDuplicates(book, always).kept, [{ id: 'sky', reason: 'referenced' }]);
    const followed = packedBook();
    ((followed.scenes as Json[])[0]!.holds as Json).boat = { follows: [{ of: 'sky', offset: [0, 0] }, [0, 0]] };
    assert.deepEqual(withoutPaintedPlaneDuplicates(followed, always).kept, [{ id: 'sky', reason: 'referenced' }]);
  });

  it('keeps a duplicate restated by an `after` scene, and an offstage cast actor', () => {
    const after = packedBook();
    (after.scenes as Json[])[1] = { name: 'b', after: 'a', holds: { sky: null } };
    assert.deepEqual(withoutPaintedPlaneDuplicates(after, always).kept, [{ id: 'sky', reason: 'after' }]);
    const cast = packedBook({ cast: { sky: { of: 'sky', offstage: { at: [0, 0] } } } });
    assert.deepEqual(withoutPaintedPlaneDuplicates(cast, always).kept, [{ id: 'sky', reason: 'offstage' }]);
  });

  it('removes a nested duplicate from its parent and keeps the parent', () => {
    const book = packedBook({
      entities: { ground: { forms: { main: { painting: 'boatPaint' } } }, sky: { forms: { main: { painting: 'skyPaint' } } } },
      scenes: [{ name: 'a', holds: { ground: { at: [0, 0], children: { sky: { at: [0, 0] } } } } }],
    });
    const out = withoutPaintedPlaneDuplicates(book, always);
    assert.deepEqual(out.removed, ['sky']);
    const ground = ((out.book.scenes as Json[])[0]!.holds as Json).ground as Json;
    assert.deepEqual(ground.children, {});
    assert.deepEqual(ground.at, [0, 0]);
  });

  it('never leaves a scene holding nothing', () => {
    const book = packedBook();
    (book.scenes as Json[])[1] = { name: 'b', holds: { sky: {} } };
    const out = withoutPaintedPlaneDuplicates(book, always);
    assert.deepEqual(out.removed, []);
    assert.deepEqual(out.kept, [{ id: 'sky', reason: 'only-hold' }]);
  });

  it('removes a compiled cottage with its duplicate window light, keeping independent pollen', () => {
    const book = cottageBook();
    assert.equal(portablePlaneCoverage(book).ok, true, 'nested bound holds cover both planes');
    const out = withoutPaintedPlaneDuplicates(book, always);
    assert.deepEqual(out.removed, ['cottage', 'light_3']);
    assert.deepEqual(out.kept, []);
    assert.deepEqual(holdKeys(out.book, 0), ['pollen']);
    assert.deepEqual(holdKeys(out.book, 1), ['pollen']);
  });

  it('keeps a cottage whose children include an independent actor, removing only the window', () => {
    const book = cottageBook();
    const cottage = ((book.scenes as Json[])[0]!.holds as Json).cottage as Json;
    cottage.children = { ...(cottage.children as Json), bee: { of: 'pollen' } };
    const out = withoutPaintedPlaneDuplicates(book, always);
    assert.deepEqual(out.removed, ['light_3']);
    assert.deepEqual(out.kept, [{ id: 'cottage', reason: 'children' }]);
    const kept = ((out.book.scenes as Json[])[0]!.holds as Json).cottage as Json;
    assert.deepEqual(Object.keys(kept.children as Json), ['bee']);
  });

  it('keeps the cottage and its window when the window plate has no image', () => {
    const book = cottageBook();
    const out = withoutPaintedPlaneDuplicates(book, (plate) => plate.id !== 'light_3');
    assert.deepEqual(out.removed, []);
    assert.deepEqual(out.kept, [{ id: 'cottage', reason: 'children' }]);
    assert.equal(out.book, book);
  });

  it('respects an explicit plate painting: a same-id actor painted otherwise is not its duplicate', () => {
    const book = cottageBook();
    (book.entities as Json).light_3 = { forms: { main: { painting: 'pollenPaint' } } };
    assert.deepEqual(portablePlaneCoverage(book).uncovered, ['light_3']);
    const out = withoutPaintedPlaneDuplicates(book, always);
    assert.deepEqual(out.removed, []);
    assert.deepEqual(out.kept, [
      { id: 'light_3', reason: 'mismatched' },
      { id: 'cottage', reason: 'children' },
    ]);
  });

  it('keeps a cottage that is all its scene holds, still removing its window', () => {
    const book = cottageBook();
    (book.scenes as Json[])[1] = { name: 'b', holds: { cottage: { children: { light_3: {} } } } };
    const out = withoutPaintedPlaneDuplicates(book, always);
    assert.deepEqual(out.removed, ['light_3']);
    assert.deepEqual(out.kept, [{ id: 'cottage', reason: 'only-hold' }]);
    assert.deepEqual(holdKeys(out.book, 0), ['cottage', 'pollen']);
    assert.deepEqual(holdKeys(out.book, 1), ['cottage']);
    const cottage = ((out.book.scenes as Json[])[1]!.holds as Json).cottage as Json;
    assert.deepEqual(cottage.children, {});
  });

  it('treats decoded pixels and data: URLs as inline imagery, not remote URLs', () => {
    assert.equal(hasInlinePlaneImagery({ pixels: new Uint8Array(4), width: 1, height: 1 }), true);
    assert.equal(hasInlinePlaneImagery({ imageUrl: 'data:image/png;base64,AAAA' }), true);
    assert.equal(hasInlinePlaneImagery({ imageUrl: 'https://example.com/sky.png' }), false);
    assert.equal(hasInlinePlaneImagery(null), false);
  });
});

// -- portable clock ---------------------------------------------------------

describe('PortableClockStepper', () => {
  it('starts with no forced delta', () => {
    const s = new PortableClockStepper();
    assert.deepEqual(s.next(clock(5), 100, 100), { step: true, time: 5, dt: 0 });
  });

  it('advances passages on the transition clock and motion on ambient time', () => {
    const s = new PortableClockStepper();
    s.next(clock(1, 1), 100, 100);
    // Paused: ambient holds still while the transition clock runs on.
    assert.deepEqual(s.next(clock(1.5, 1), 100, 100), { step: true, time: 1, dt: 0.5 });
  });

  it('does not step a repeated clock (capture after frame, redundant frames)', () => {
    const s = new PortableClockStepper();
    s.next(clock(2), 100, 100);
    assert.equal(s.next(clock(2), 100, 100).step, false);
    assert.equal(s.next(clock(2), 100, 100).step, false);
  });

  it('steps the same clock with dt 0 after input or a resize', () => {
    const s = new PortableClockStepper();
    s.next(clock(2), 100, 100);
    s.invalidate();
    assert.deepEqual(s.next(clock(2), 100, 100), { step: true, time: 2, dt: 0 });
    assert.deepEqual(s.next(clock(2), 200, 100), { step: true, time: 2, dt: 0 });
  });

  it('treats time running backwards as a discontinuity, never an absolute delta', () => {
    const s = new PortableClockStepper();
    s.next(clock(10), 100, 100);
    assert.equal(s.next(clock(4), 100, 100).dt, 0);
    assert.equal(s.next(clock(4.25), 100, 100).dt, 0.25);
  });

  it('counts a passage from the control that asked for it', () => {
    const replay = new PortableClockStepper();
    replay.anchor(clock(3));
    assert.equal(replay.next(clock(3.75), 100, 100).dt, 0.75, 'a fresh replay session reaches the right progress');

    const live = new PortableClockStepper();
    live.next(clock(1), 100, 100);
    live.anchor(clock(2));
    assert.equal(live.next(clock(2.5), 100, 100).dt, 0.5);
  });

  it('keeps running passages while calm freezes ambient time', () => {
    const s = new PortableClockStepper();
    s.next(clock(1, 1, true), 100, 100);
    assert.deepEqual(s.next(clock(2, 1, true), 100, 100), { step: true, time: 1, dt: 1 });
  });
});

// -- transitions ------------------------------------------------------------

function recorder(refuse: string[] = []) {
  const calls: Array<[string, number, number, number]> = [];
  return {
    calls,
    setTransition(mode: string, strength: number, fade: number, seed: number) {
      calls.push([mode, strength, fade, seed]);
      return !refuse.includes(mode);
    },
  };
}

describe('createTransitionControl', () => {
  it('passes supported wind options with an explicit kind', () => {
    const engine = recorder();
    createTransitionControl(engine, true).scene({ kind: 'starry', strength: 1.5, fade: 0.2, seed: 7.9 });
    assert.deepEqual(engine.calls, [['starry', 1.5, 0.2, 7]]);
  });

  it('keeps the existing defaults when options are absent or invalid', () => {
    const engine = recorder();
    createTransitionControl(engine, true).scene({ kind: 'wind', strength: Number.NaN, seed: -3 });
    assert.deepEqual(engine.calls, [['wind', 1, 0.5, 42]]);
  });

  it('returns to the authored transitions after an explicit override', () => {
    const engine = recorder();
    const t = createTransitionControl(engine, true);
    t.scene({ kind: 'tide' });
    t.scene(null);
    t.scene({});
    assert.deepEqual(engine.calls.map((c) => c[0]), ['tide', 'paperclip']);
    assert.deepEqual(engine.calls[1], ['paperclip', 1, 0, 0]);
  });

  it('returns to the historic morph for a book that authors no passages', () => {
    const engine = recorder();
    const t = createTransitionControl(engine, false);
    t.scene({ kind: 'tide' });
    t.reset();
    assert.deepEqual(engine.calls[1], ['original', 1, 0, 0]);
  });

  it('never touches an engine that was not overridden', () => {
    const engine = recorder();
    const t = createTransitionControl(engine, true);
    t.scene(null);
    t.reset();
    assert.deepEqual(engine.calls, []);
  });

  it('drops a stale override when a kind is refused', () => {
    const engine = recorder(['river']);
    const t = createTransitionControl(engine, true);
    t.scene({ kind: 'wind' });
    t.scene({ kind: 'river' });
    assert.deepEqual(engine.calls.map((c) => c[0]), ['wind', 'river', 'paperclip']);
  });
});

describe('authoredPassages', () => {
  it('sees book, scene, hold and definition transitions', () => {
    assert.equal(authoredPassages(packedBook()), false);
    assert.equal(authoredPassages(packedBook({ change: 'drift' })), true);
    const scene = packedBook();
    (scene.scenes as Json[])[1]!.change = { duration: 2 };
    assert.equal(authoredPassages(scene), true);
    const nested = packedBook({
      scenes: [{ name: 'a', holds: { boat: { children: { sky: { transition: { enter: { kind: 'fade' } } } } } } }],
    });
    assert.equal(authoredPassages(nested), true);
    const def = packedBook();
    ((def.entities as Json).boat as Json).transition = { exit: { kind: 'fade' } };
    assert.equal(authoredPassages(def), true);
  });
});

// -- opening a portable session ---------------------------------------------

function fakeRunner(name: string, log: string[]) {
  return { name, dispose: () => log.push(`dispose ${name}`) };
}
function fakeEngine(log: string[]) {
  return { free: () => log.push('free engine') };
}

describe('openPortableSession', () => {
  it('uses WebGPU when it starts', async () => {
    const log: string[] = [];
    let canvases = 0;
    const opened = await openPortableSession({
      makeCanvas: () => ++canvases,
      createWebGpu: async () => fakeRunner('webgpu', log),
      createWebGl2: () => assert.fail('WebGL2 must not be tried'),
      createEngine: () => fakeEngine(log),
    });
    assert.equal(opened?.backend, 'webgpu');
    assert.equal(opened?.canvas, 1);
    assert.deepEqual(opened?.failures, []);
  });

  it('falls to WebGL2 on the same canvas when WebGPU is simply absent', async () => {
    const log: string[] = [];
    let canvases = 0;
    const opened = await openPortableSession({
      makeCanvas: () => ++canvases,
      createWebGpu: async () => null,
      createWebGl2: (c) => fakeRunner(`webgl2@${c}`, log),
      createEngine: () => fakeEngine(log),
    });
    assert.equal(opened?.backend, 'webgl2');
    assert.equal(opened?.runner.name, 'webgl2@1');
  });

  it('retries WebGL2 on a fresh canvas after WebGPU fails, and reports the failure', async () => {
    const log: string[] = [];
    let canvases = 0;
    const opened = await openPortableSession({
      makeCanvas: () => ++canvases,
      createWebGpu: async () => {
        throw new Error('missing WGSL');
      },
      createWebGl2: (c) => fakeRunner(`webgl2@${c}`, log),
      createEngine: () => fakeEngine(log),
    });
    assert.equal(opened?.runner.name, 'webgl2@2');
    assert.equal(opened?.canvas, 2);
    assert.match(opened!.failures[0]!, /WebGPU \(missing WGSL\)/);
  });

  it('returns null (JS host) without creating an engine when there is no GPU', async () => {
    let engines = 0;
    const opened = await openPortableSession({
      makeCanvas: () => 0,
      createWebGpu: async () => null,
      createWebGl2: () => null,
      createEngine: () => {
        engines += 1;
        return fakeEngine([]);
      },
    });
    assert.equal(opened, null);
    assert.equal(engines, 0);
  });

  it('surfaces an actionable engine error when every backend fails unexpectedly', async () => {
    const err = await openPortableSession({
      makeCanvas: () => 0,
      createWebGpu: async () => {
        throw Object.assign(new Error('bad pass'), { code: 'invalid-pass-config' });
      },
      createWebGl2: () => {
        throw Object.assign(new Error('link failed'), { code: 'shader-link' });
      },
      createEngine: () => assert.fail('no engine without a runner'),
    }).then(
      () => assert.fail('expected a rejection'),
      (e: unknown) => e,
    );
    assert.ok(err instanceof DotworkError);
    assert.equal(err.code, 'engine');
    assert.match(err.message, /invalid-pass-config: bad pass/);
    assert.match(err.message, /shader-link: link failed/);
    assert.match(err.message, /dotwork export/);
  });

  it('disposes the runner and reports a bad book when the engine cannot read it', async () => {
    const log: string[] = [];
    const err = await openPortableSession({
      makeCanvas: () => 0,
      createWebGpu: async () => fakeRunner('webgpu', log),
      createWebGl2: () => null,
      createEngine: () => {
        throw new Error('unknown painting');
      },
    }).then(
      () => assert.fail('expected a rejection'),
      (e: unknown) => e,
    );
    assert.ok(err instanceof DotworkError);
    assert.equal(err.code, 'invalid-bundle');
    assert.match(err.message, /unknown painting/);
    assert.deepEqual(log, ['dispose webgpu']);
  });
});

describe('loadPortableRenderer', () => {
  it('is true when the WebAssembly loads, without a warning', async () => {
    const warnings: string[] = [];
    assert.equal(await loadPortableRenderer(async () => {}, new AbortController().signal, (m) => warnings.push(m)), true);
    assert.deepEqual(warnings, []);
  });

  it('warns and falls back to the JS host when the WebAssembly cannot load', async () => {
    const warnings: string[] = [];
    const ok = await loadPortableRenderer(
      async () => {
        throw new TypeError('Incorrect response MIME type');
      },
      new AbortController().signal,
      (m) => warnings.push(m),
    );
    assert.equal(ok, false);
    assert.equal(warnings.length, 1);
    assert.match(warnings[0]!, /Incorrect response MIME type/);
    assert.match(warnings[0]!, /JS host/);
    assert.match(warnings[0]!, /application\/wasm/);
  });

  it('rethrows when the load was aborted', async () => {
    const ctrl = new AbortController();
    const abort = new DOMException('aborted', 'AbortError');
    const err = await loadPortableRenderer(
      async () => {
        ctrl.abort();
        throw abort;
      },
      ctrl.signal,
      () => assert.fail('no warning for an abort'),
    ).then(
      () => assert.fail('expected a rejection'),
      (e: unknown) => e,
    );
    assert.equal(err, abort);
  });
});

describe('shouldUsePortableBrushwork', () => {
  it('routes brushwork-js bundles to the JS host even when portableGpu passes are present', () => {
    const book = {
      entities: { world: { forms: { main: { painting: { shape: 'earth', dots: 64 } } } } },
      scenes: [{ name: 'S', holds: { world: { at: [0, 0], size: 0.5 } } }],
    };
    const baseBundle = {
      version: '1.0',
      runtimeClass: 'brushwork' as const,
      skin: { document: { scenes: [{ id: 'S' }] }, book },
      portableGpu: { passes: [{ id: 'strokes' }] },
    };
    assert.equal(
      shouldUsePortableBrushwork({ ...baseBundle, capabilities: ['brushwork-js'] } as never, book, () => true),
      false,
      'brushwork-js bundle must NOT pick portable Rust renderer',
    );
    assert.equal(
      shouldUsePortableBrushwork({ ...baseBundle, capabilities: ['brushwork-gpu'] } as never, book, () => true),
      true,
      'brushwork-gpu bundle should pick portable Rust renderer',
    );
  });
});
