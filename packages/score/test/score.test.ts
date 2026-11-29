// What a picture is doing at a moment, checked without drawing anything:  pnpm test
import assert from 'node:assert/strict';
import { test } from 'node:test';
import { at, cleanSteps, frameAt, framesOf, moments, onAfter, pictureAt, playingAt, readingOf, rgb, scheduleOf, wordClock, type Now, type Scene, type When } from '../src/index.ts';

const near = (a: number, b: number, by = 1e-6) => assert.ok(Math.abs(a - b) <= by, `${a} is not ${b}`);
const ring = (more: object = {}) => ({ id: 'ring', color: '#ffffff', size: 1, alpha: 0.8, density: 1, speed: 1, knobs: { turn: 1 }, ...more });
/** Every number in a moment, by name. */
const flat = (n: Now) => {
  const out: Record<string, number> = { presence: n.presence, loose: n.loose, scale: n.scale, mist: n.mist };
  for (const [id, l] of Object.entries(n.layers)) { for (const k of ['alpha', 'size', 'density', 'speed', 'phase'] as const) out[`${id}.${k}`] = l[k]; l.colour.forEach((c, i) => (out[`${id}.rgb${i}`] = c)); for (const [k, v] of Object.entries(l.knobs)) out[`${id}.${k}`] = v; }
  return out;
};
/** The largest change in any value between two moments, and which value it was. */
const change = (a: Now, b: Now) => { const x = flat(a), y = flat(b); let worst = ['', 0] as [string, number]; for (const k of Object.keys(x)) { const d = Math.abs(x[k] - y[k]); if (!(d <= worst[1])) worst = [k, d]; } return worst; };

test('with no steps a picture gathers in, rests as its layers say, and loosens away', () => {
  const scene: Scene = { scale: 1.2, mist: 0.4, layers: [ring()] };
  assert.deepEqual([at(scene, 0).presence, at(scene, 0).loose], [0, 1]);
  assert.ok(at(scene, 1).presence > 0.5 && at(scene, 1).presence < at(scene, 3).presence && at(scene, 8).presence > 0.99 && at(scene, 8).loose < 0.01);
  const now = at(scene, 5).layers.ring;
  assert.deepEqual([now.alpha, now.size, now.knobs.turn, now.knobs.drawn, now.knobs.scatter, now.colour], [0.8, 1, 1, 1, 0, [1, 1, 1]]);
  near(now.phase, 5);                                               // at speed 1 the layer's clock keeps time
  assert.deepEqual([at(scene, 5).scale, at(scene, 5).mist], [1.2, 0.4]);
  const leaving = at(scene, 6, { left: 5 });
  assert.ok(leaving.presence < at(scene, 5).presence * 0.25 && leaving.loose > 0.75 && at(scene, 9, { left: 5 }).presence < 0.005);
  assert.equal(leaving.layers.ring.alpha, 0.8);                     // the usual leaving is the gathering undone, not a change to the layer
  assert.deepEqual(at(scene, 4, { left: 9 }), at(scene, 4));        // a leaving that has not happened yet has not happened
});

test('the same time always gives the same answer, forwards or backwards', () => {
  const scene: Scene = { layers: [ring()], steps: [{ at: 'start', over: 3, from: 'mist' }, { at: 2, over: 2, layers: { ring: { knobs: { scatter: 0.6 }, speed: 3 } } }, { at: 'end', over: 2, to: 'fall' }] };
  const times = [0, 0.4, 1.5, 2, 2.7, 4, 6.5, 9];
  assert.deepEqual(times.map((t) => at(scene, t)), [...times].reverse().map((t) => at(scene, t)).reverse());
  const frozen = JSON.stringify(scene); at(scene, 3, { left: 2 });
  assert.equal(JSON.stringify(scene), frozen);                      // and asking changes nothing
});

test('arriving from somewhere: the particles start there and come to rest, in place of the usual gathering', () => {
  const scene: Scene = { layers: [ring()], steps: [{ at: 'start', over: 4, from: 'mist' }] };
  const start = at(scene, 0), half = at(scene, 2), there = at(scene, 4);
  assert.deepEqual([start.loose, start.layers.ring.alpha, start.layers.ring.knobs.scatter], [0, 0, 1]);
  near(half.layers.ring.alpha, 0.4); near(half.layers.ring.knobs.scatter, 0.5);      // halfway, smoothly
  assert.deepEqual([there.layers.ring.alpha, there.layers.ring.knobs.scatter, there.presence], [0.8, 0, 1]);
  near(at({ layers: [ring()], steps: [{ at: 'start', over: 2, from: 'draw' }] }, 1).layers.ring.knobs.drawn, 0.5);   // drawing itself in is the same thing with another knob
  // arriving from values that do not hide it: it still does not pop into view
  const big = at({ layers: [ring()], steps: [{ at: 'start', over: 2, from: { size: 3 } }] }, 0);
  assert.deepEqual([big.presence, big.layers.ring.size], [0, 3]);
});

test('a step moves the values it names from wherever they are, and leaves the rest alone', () => {
  const scene: Scene = { scale: 1, layers: [ring(), { id: 'core', alpha: 1 }], steps: [{ at: 2, over: 2, layers: { ring: { alpha: 0.2, knobs: { scatter: 1 }, color: '#0000ff' }, nobody: { alpha: 0 } }, scale: 1.5, mist: 0 }, { at: 3, over: 1, layers: { ring: { alpha: 1, color: '#00ff00' } } }] };
  assert.equal(at(scene, 1.9).layers.ring.alpha, 0.8);
  near(at(scene, 3).layers.ring.alpha, 0.5);                        // halfway from 0.8 to 0.2 when the next step takes over
  near(at(scene, 3.5).layers.ring.alpha, 0.75);                     // and from there, halfway to 1
  assert.equal(at(scene, 4).layers.ring.alpha, 1);
  assert.equal(at(scene, 4).layers.ring.knobs.scatter, 1);          // the first step's other values carried on
  assert.deepEqual(at(scene, 3).layers.ring.colour, [0.5, 0.5, 1]); // halfway from white to blue, and it turns towards green from there
  assert.deepEqual(at(scene, 3.5).layers.ring.colour, [0.25, 0.75, 0.5]);
  near(at(scene, 3).scale, 1.25); near(at(scene, 3).mist, 0.275);
  assert.deepEqual([at(scene, 9).layers.core.alpha, at(scene, 9).layers.ring.knobs.turn], [1, 1]);
  // steps due at the same moment happen in the order they were written
  assert.equal(at({ layers: [ring()], steps: [{ at: 1, over: 1, layers: { ring: { size: 2 } } }, { at: 1, over: 1, layers: { ring: { size: 3 } } }] }, 5).layers.ring.size, 3);
});

test('a layer\'s own clock runs at its speed, including while the speed is changing', () => {
  const scene: Scene = { layers: [ring({ speed: 1 })], steps: [{ at: 2, over: 2, layers: { ring: { speed: 3 } } }] };
  near(at(scene, 2).layers.ring.phase, 2);
  near(at(scene, 4).layers.ring.phase, 2 + 4);                      // two seconds going smoothly from 1 to 3: on average 2
  near(at(scene, 6).layers.ring.phase, 2 + 4 + 6);
  // summed in small steps it comes to the same, part-way through the change as well as after it
  for (const upTo of [2.5, 3, 3.7, 5]) { let sum = 0; for (let t = 0; t < upTo; t += 0.0005) sum += at(scene, t).layers.ring.speed * 0.0005; near(at(scene, upTo).layers.ring.phase, sum, 0.005); }
});

test('a step on a word falls when the word is spoken, or at an even pace when there are no timings', () => {
  const scene: Scene = { layers: [ring()], steps: [{ at: { word: 1 }, over: 1, layers: { ring: { alpha: 0 } } }] };
  assert.equal(at(scene, 2.4, { words: [0, 2.5] }).layers.ring.alpha, 0.8);
  near(at(scene, 3, { words: [0, 2.5] }).layers.ring.alpha, 0.4);
  near(at(scene, 0.98 + 0.5).layers.ring.alpha, 0.4);
});

test('leaving by a step plays out first, and the picture stays for it', () => {
  const scene: Scene = { layers: [ring()], steps: [{ at: 'end', over: 2, to: 'fall' }, { at: 30, over: 1, layers: { ring: { size: 3 } } }] };
  const mid = at(scene, 11, { left: 10 });
  near(mid.presence, at(scene, 10).presence); near(mid.layers.ring.knobs.fall, 0.5); near(mid.layers.ring.alpha, 0.4);
  assert.ok(at(scene, 14, { left: 10 }).presence < 0.05);
  assert.equal(at(scene, 40, { left: 10 }).layers.ring.size, 1);    // a step due after it left does not happen
  assert.equal(at(scene, 11, { left: 10, calm: true }).layers.ring.knobs.fall, 0);   // reduced motion: no steps at all
  // a leaving step that only names layers is waited for as well
  const shrink = at({ layers: [ring()], steps: [{ at: 'end', over: 2, layers: { ring: { size: 0.2 } } }] }, 11, { left: 10 });
  near(shrink.presence, at(scene, 10).presence); near(shrink.layers.ring.size, 0.6);
});

test('called back before it has gone, a picture carries on from what it was doing', () => {
  const scene: Scene = { scale: 1.3, layers: [ring()], steps: [{ at: 'start', over: 3, from: 'mist' }, { at: 'end', over: 2, to: 'fall' }] };
  const going = at(scene, 9, { left: 8 });                          // halfway through falling away
  const back = at(scene, 0, { from: going });
  assert.ok(change(going, back)[1] < 1e-9, 'it jumped: ' + change(going, back));
  const later = at(scene, 3, { from: going });
  assert.deepEqual([later.layers.ring.knobs.fall, later.layers.ring.alpha, later.layers.ring.knobs.scatter], [0, 0.8, 0]);   // back at rest, and without arriving out of mist a second time
  near(later.layers.ring.phase, going.layers.ring.phase + 3);       // its clock was not put back
  // once it has all but gone, it simply arrives afresh
  assert.deepEqual(at(scene, 0, { from: at(scene, 30, { left: 8 }) }), at(scene, 0));
});

test('a scene has frames: arrangements the particles travel between', () => {
  const one: Scene = { layers: [ring()] };
  assert.deepEqual(framesOf(one).map((f) => [f.id, f.layers.length]), [['main', 1]]);            // written the old way, a scene is one frame
  assert.deepEqual(frameAt(one, 9), { frame: 'main', since: 0, over: 0 });
  const scene: Scene = { frames: [{ id: 'spiral', layers: [ring({ id: 'arm' })] }, { id: 'ring', layers: [ring()] }], steps: [{ at: 4, over: 3, frame: 'ring' }, { at: { word: 2 }, over: 1, frame: 'spiral' }, { at: 6, frame: 'nowhere' }, { at: 'end', over: 2, frame: 'spiral' }] };
  assert.deepEqual(frameAt(scene, 1), { frame: 'spiral', since: 0, over: 0 });                   // it starts in its first frame
  assert.deepEqual(frameAt(scene, 5), { frame: 'ring', since: 4, over: 3 });
  assert.deepEqual(frameAt(scene, 9, { words: [0, 1, 8] }), { frame: 'spiral', since: 8, over: 1 });   // a change of frame can fall on a word
  assert.deepEqual(frameAt(scene, 20, { words: [0, 1, 30] }), { frame: 'ring', since: 4, over: 3 });   // a frame that does not exist is not gone to
  assert.deepEqual(frameAt(scene, 21, { left: 20, words: [0, 1, 30] }), { frame: 'spiral', since: 20, over: 2 });   // and a change can be how it leaves
  // every layer of every frame has values at every moment, whichever frame the particles are in
  assert.deepEqual(Object.keys(at(scene, 1).layers).sort(), ['arm', 'ring']);
  assert.deepEqual(cleanSteps([{ at: 4, over: 3, frame: 'ring' }, { at: 5, frame: 'Not An Id!' }], []), [{ at: 4, over: 3, frame: 'ring' }]);
});

test('nothing jumps: through any steps, leaving at any moment, called back at any moment', () => {
  let seed = 7; const rnd = () => (seed = (seed * 1664525 + 1013904223) >>> 0) / 4294967296;
  const pick = <T>(xs: T[]) => xs[Math.floor(rnd() * xs.length)];
  const values = () => ({ ...(rnd() < 0.6 ? { alpha: rnd() } : {}), ...(rnd() < 0.4 ? { size: 0.4 + rnd() * 2 } : {}), ...(rnd() < 0.3 ? { speed: rnd() * 4 } : {}), ...(rnd() < 0.3 ? { color: pick(['#ff0000', '#00ff88', '#2244ff']) } : {}), knobs: { [pick(['turn', 'scatter', 'fall', 'drawn', 'breathe', 'wave'])]: rnd() * 2 - 0.5 } });
  const STEP = 0.004, LIMIT = 0.12;                                 // the steepest thing allowed is a value crossing its range in 0.3s
  for (let run = 0; run < 60; run++) {
    const scene: Scene = { scale: 0.8 + rnd(), mist: rnd(), layers: [ring({ code: 'x', knobs: { turn: 1, wave: 1 } }), { id: 'core', color: 'spectrum', speed: rnd() * 2 }], steps: [] };
    if (rnd() < 0.6) scene.steps!.push({ at: 'start', over: 0.3 + rnd() * 3, from: rnd() < 0.5 ? pick(['fade', 'mist', 'draw', 'scatter', 'fall']) : values(), ...(rnd() < 0.3 ? { layers: { ring: values() } } : {}) });
    for (let k = Math.floor(rnd() * 5); k > 0; k--) scene.steps!.push({ at: rnd() < 0.3 ? { word: Math.floor(rnd() * 6) } : rnd() * 8, over: 0.3 + rnd() * 3, layers: { [pick(['ring', 'core'])]: values() }, ...(rnd() < 0.3 ? { scale: 0.5 + rnd() } : {}), ...(rnd() < 0.2 ? { mist: rnd() } : {}) });
    if (rnd() < 0.6) scene.steps!.push({ at: 'end', over: 0.3 + rnd() * 3, ...(rnd() < 0.7 ? { to: pick(['fade', 'mist', 'draw', 'scatter', 'fall']) } : {}), ...(rnd() < 0.4 ? { layers: { core: values() } } : {}) });
    const left = 1 + rnd() * 9, recall = left + rnd() * 3;         // it is sent away at some moment, and called back at some later one
    const play = (t: number): Now => (t < left ? at(scene, t) : at(scene, t, { left }));
    let then = play(0), from: Now | null = null;
    for (let t = STEP; t < recall + 6; t += STEP) {
      let now: Now;
      if (t < recall) now = play(t);
      else { from ??= play(recall); now = at(scene, t - recall, { from }); }
      const [what, by] = change(then, now);
      // the one thing that may start anywhere: a picture arriving afresh, which nobody can see yet
      const unseen = then.presence < 0.03 && now.presence < 0.03;
      assert.ok(Object.values(flat(now)).every(Number.isFinite), `run ${run}: not a number at ${t.toFixed(3)}`);
      assert.ok(unseen || by <= LIMIT, `run ${run}: ${what} jumped by ${by.toFixed(3)} at ${t.toFixed(3)} (left ${left.toFixed(2)}, called back ${recall.toFixed(2)})\n${JSON.stringify(scene.steps)}`);
      then = now;
    }
  }
});

test('whatever it is handed, it gives back plain numbers', () => {
  const rubbish: any[] = [undefined, null, 7, {}, { layers: 'x' }, { layers: [null, 3, { id: 5 }, { id: 'a' }], steps: 'none' },
    { scale: NaN, mist: 'thick', layers: [{ id: 'a', alpha: NaN, size: -4, speed: Infinity, color: 'blue', knobs: { turn: 'fast', drawn: Infinity } }], steps: [{ at: NaN, over: -5, layers: { a: { alpha: Infinity, color: 12 } } }, null, 7, { at: { word: -3 }, layers: 4 }, { at: { word: 'two' } }, { at: 'start', over: 'long', from: 12 }, { at: 'end', to: {}, scale: Infinity }] }];
  const whens: When[] = [{}, { left: -1 }, { left: NaN }, { words: [NaN, null as any] }, { from: {} as any }, { from: { presence: 0.5, layers: { a: { knobs: {} } } } as any }, { left: 1, from: { presence: NaN } as any }];
  for (const scene of rubbish) for (const when of whens) for (const t of [0, 2, NaN, -5, Infinity, 1e12]) {
    const now = at(scene, t, when);
    assert.ok(Object.values(flat(now)).every(Number.isFinite), JSON.stringify([scene, when, t]));
    assert.ok(moments(scene).every((m) => Number.isFinite(m.t)));
  }
  assert.deepEqual(rgb('nonsense'), rgb('#fff1d6'));
});

test('what the AI gives for steps is kept only in forms the score knows', () => {
  assert.deepEqual(cleanSteps([{ at: 'start', over: 3, from: 'mist' }, { at: 'start', from: 'draw' }, { at: { word: 1.2 }, over: 99, layers: { ring: { knobs: { scatter: 5, 'Not A Knob': 1, wave: 2 }, alpha: 0.3 }, gone: { alpha: 0 } }, mist: 4 }, { at: 'sometime' }, { at: 'end', to: 'explode' }, { at: 4 }], ['ring']),
    [{ at: 'start', over: 3, from: 'mist' }, { at: { word: 1 }, over: 30, layers: { ring: { alpha: 0.3, knobs: { scatter: 1, wave: 2 } } }, mist: 1 }]);
});

test('the moments worth looking at are in the order they happen', () => {
  const scene: Scene = { layers: [ring()], steps: [{ at: 'start', over: 3, from: 'draw' }, { at: { word: 1 }, over: 2, layers: { ring: { alpha: 0 } } }, { at: 'end', over: 2, to: 'fall' }] };
  const all = moments(scene);
  assert.deepEqual(all.map((m) => m.label.split(' ')[0]), ['arriving', 'halfway', 'after', 'arrived', 'a', 'leaving']);
  assert.ok(all.every((m, i) => i === 0 || m.t >= all[i - 1].t));
  assert.equal(all[all.length - 1].left, all[all.length - 2].t);
});

test('tokens: a page\'s marked text is read into the animations arriving on each line', () => {
  const lines = ['Title', 'I like to call this place [Floating Leaf](~mk-0002).', '[picture](~mk-0001)', '[rabbit](/collections)', 'We [never](~mk-0003) left, and [nev](~mk-0004)er will.', '[picture](~mk-0005)'];
  const reading = readingOf(lines, (id) => id !== 'mk-0003');     // one has nothing drawn yet: it does not arrive
  assert.deepEqual(reading.rows, [0, 1, 4]);                      // the picture's line and the rabbit's are not read
  assert.deepEqual(reading.arrivals, [[], [{ picture: 'mk-0001', word: -1, count: 0 }, { picture: 'mk-0002', word: 6, count: 2 }], [{ picture: 'mk-0005', word: -1, count: 0 }, { picture: 'mk-0004', word: 4, count: 1 }]]);
  // a picture with a line of its own arrives as the read line before it begins; a mark on part of a word is on that word
  assert.deepEqual(readingOf(['[picture](~mk-0001)', 'Title', 'One.']).arrivals, [[{ picture: 'mk-0001', word: -1, count: 0 }], []]);   // before any words: with the first of them
  assert.deepEqual(readingOf(['A [b c](/x ~mk-0001)[ d](~mk-0001) e']).arrivals, [[{ picture: 'mk-0001', word: 1, count: 3 }]]);          // one mark in two runs (a link ends inside it) is one arrival
  const onLine = reading.arrivals[1];
  assert.deepEqual(pictureAt(onLine, 0, null), { picture: 'mk-0001', progress: { 'mk-0002': 0 } });   // the picture with its own line is on as the line begins
  assert.equal(pictureAt(onLine, 6, null).picture, 'mk-0001');                                        // six words said: "Floating" has not been
  assert.deepEqual(pictureAt(onLine, 7, null), { picture: 'mk-0002', progress: { 'mk-0002': 0.5 } });
  assert.deepEqual(onAfter(reading.arrivals), [null, 'mk-0002', 'mk-0004']);                          // reading by hand: the last to arrive on each line, and it stays
  assert.deepEqual(wordClock(onLine[1], [0, 0.3, 0.6, 0.9, 1.2, 1.5, 2, 2.75]), [0, 0.75]);
  assert.equal(wordClock(onLine[1], null), null);
});

test('a page\'s clock as a source of time: each picture has its own clock, and leaves as the next arrives', () => {
  const arrivals = [[], [{ picture: 'a', word: -1, count: 0 }, { picture: 'b', word: 6, count: 2 }], [], [{ picture: 'c', word: 1, count: 1 }]];
  const timed = scheduleOf(arrivals, [{ start: 0, dur: 3, words: 1 }, { start: 3, dur: 5, words: 8, spoken: [3, 3.3, 3.6, 3.9, 4.2, 4.5, 6, 6.75] }, { start: 8, dur: 3, words: 3 }, { start: 11, dur: 4.9, words: 4 }]);
  assert.deepEqual(timed, [{ picture: 'a', at: 3, words: null }, { picture: 'b', at: 6, words: [0, 0.75] }, { picture: 'c', at: 12, words: null }]);   // the last line is not timed: its second of four words, a quarter of the way through its four seconds of reading
  assert.deepEqual(playingAt(timed, 2), [{ picture: 'a', t: null, left: null }, { picture: 'b', t: null, left: null }, { picture: 'c', t: null, left: null }]);
  assert.deepEqual(playingAt(timed, 5), [{ picture: 'a', t: 2, left: null }, { picture: 'b', t: null, left: null }, { picture: 'c', t: null, left: null }]);
  assert.deepEqual(playingAt(timed, 7), [{ picture: 'a', t: 4, left: 3 }, { picture: 'b', t: 1, left: null }, { picture: 'c', t: null, left: null }]);
  assert.deepEqual(playingAt(timed, 5), playingAt(timed, 5));       // and going back in time is no different from going forward
});
