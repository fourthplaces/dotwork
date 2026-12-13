// BRUSHWORK PLAYBACK: any coded scene, played and turned, with no page.
//   node --test libs/particle-shapes/test/brushwork-playback.test.mjs
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { createBrushworkPlayback } from '../src/motion/playback.js';

// A scene made by rule: marks orbiting on rings, each a stroke of `places` points. It writes over
// one set of buffers, as scenes do. `settings.seeds`, if said, is how many marks there are.
function orbit({ count = 24, places = 3, phase = 0, ground = [10, 20, 30], ids = false, ...more }) {
  const made = new Map();
  const bufferOf = n => {
    if (!made.has(n)) {
      const now = {};
      for (const name of ['seen', 'here', 'size', 'z', 'r', 'g', 'b'])
        now[name] = new Float32Array(n).fill(name === 'z' ? 0 : name === 'size' ? 2 : 1);
      made.set(n, {
        n,
        places,
        path: new Float32Array(n * places * 2),
        long: new Float32Array(n).fill(0.05),
        keys: Float32Array.from({ length: n }, (_, i) => (i + 0.5) / n),
        ...(ids && { ids: Int32Array.from({ length: n }, (_, i) => n - 1 - i) }),
        now
      });
    }
    return made.get(n);
  };
  return {
    ground,
    look: { mark: 'brush', wideBy: 1 },
    frame(t, settings) {
      const frame = bufferOf(settings.seeds ?? count);
      for (let i = 0; i < frame.n; i++)
        for (let k = 0; k < places; k++) {
          const angle = phase + i * 0.7 + t + k * 0.02,
            radius = 0.2 + (i % 5) * 0.1;
          frame.path[(i * places + k) * 2] = Math.cos(angle) * radius;
          frame.path[(i * places + k) * 2 + 1] = Math.sin(angle) * radius;
        }
      return frame;
    },
    ...more
  };
}

const STILL = { life: 0, turn: 1 };
const DT = 0.0625; // (exact in binary: 16 of them are a turn of 1 second)
const pathOf = frame => Array.from(frame.path.subarray(0, frame.n * frame.places * 2));
const run = (player, steps, settings) => {
  let out;
  for (let i = 0; i < steps; i++) out = player.step(DT, settings);
  return out;
};
function assertIs(moment, scene, settings) {
  const want = scene.frame(moment.seconds, settings);
  assert.equal(moment.frame.n, want.n);
  assert.equal(moment.frame.places, want.places);
  const got = pathOf(moment.frame);
  pathOf(want).forEach((v, k) => assert.ok(Math.abs(got[k] - v) < 1e-5, 'path ' + k));
}
const counted = () => {
  const source = () => {
    source.drawn++;
    return 0.25;
  };
  source.drawn = 0;
  return source;
};

test('a first scene is a cut: it plays at speed, with its own look, and draws no chance', () => {
  const random = counted(),
    player = createBrushworkPlayback({ random }),
    scene = orbit({ places: 5 });
  assert.equal(player.step(DT), null);
  const first = player.show(scene, STILL);
  assert.equal(first.seconds, 0);
  assert.deepEqual(first.look, { ...scene.look, ground: scene.ground });
  assertIs(first, orbit({ places: 5 }), STILL);
  assert.equal(player.show(scene, STILL), null);
  assert.equal(player.step(DT, { ...STILL, speed: 2 }).seconds, DT * 2);
  for (const bad of [0, -1, NaN, Infinity, undefined])
    assert.equal(player.step(bad, STILL).seconds, DT * 2);
  assert.equal(player.step(5, STILL).seconds, DT * 2 + 0.1);
  assert.equal(player.step(DT, { ...STILL, playing: false }).seconds, DT * 2 + 0.1);
  assert.equal(random.drawn, 0);
});

test('a scene may say its own rate and clock', () => {
  const player = createBrushworkPlayback();
  player.show(orbit({ rate: s => s.speed * s.flow, clock: t => t + 100 }), STILL);
  assert.equal(player.step(DT, { ...STILL, speed: 2, flow: 3 }).seconds, 100 + DT * 6);
});

test('a change of scene draws one chance, carries both, and ends on the new scene', () => {
  const random = counted(),
    player = createBrushworkPlayback({ random }),
    to = { count: 40, places: 5, phase: 2, ground: [200, 100, 50] };
  player.show(orbit({ count: 24 }), STILL);
  player.step(DT, STILL);
  assert.equal(player.show(orbit(to), STILL), null);
  const half = run(player, 8, STILL);
  assert.equal(half.frame.n, 64);
  assert.equal(half.frame.places, 5);
  assert.ok(pathOf(half.frame).every(Number.isFinite));
  assert.ok(half.look.ground[0] > 10 && half.look.ground[0] < 200);
  const end = run(player, 8, STILL);
  assertIs(end, orbit(to), STILL);
  assert.deepEqual(end.look.ground, to.ground);
  assert.equal(random.drawn, 1);
});

test('the same chance gives the same turn; a said chance draws none', () => {
  const settings = { ...STILL, chance: 99 };
  const play = () => {
    const random = counted(),
      player = createBrushworkPlayback({ random });
    player.show(orbit({}), settings);
    player.show(orbit({ phase: 1 }), settings);
    const seen = Array.from({ length: 16 }, () => pathOf(player.step(DT, settings).frame));
    assert.equal(random.drawn, 0);
    return seen;
  };
  assert.deepEqual(play(), play());
});

test('a turn holds while paused', () => {
  const player = createBrushworkPlayback({ random: counted() });
  player.show(orbit({}), STILL);
  player.show(orbit({ phase: 1 }), STILL);
  const at = run(player, 5, STILL),
    held = pathOf(at.frame),
    paused = run(player, 40, { ...STILL, playing: false });
  assert.equal(paused.seconds, at.seconds);
  assert.equal(paused.frame.n, 48);
  assert.deepEqual(pathOf(paused.frame), held);
});

test('a change mid turn carries on from the marks where they are', () => {
  const random = counted(),
    player = createBrushworkPlayback({ random }),
    third = { count: 18, places: 5, phase: 4 };
  player.show(orbit({}), STILL);
  player.show(orbit({ phase: 1 }), STILL);
  run(player, 6, STILL);
  assert.equal(player.show(orbit(third), STILL), null);
  assert.equal(random.drawn, 2);
  const mid = run(player, 8, STILL);
  assert.ok(mid.frame.n > 18 && mid.frame.n <= 48 + 18);
  assertIs(run(player, 8, STILL), orbit(third), STILL);
});

test('other rows wanted mid turn: the turn is built again with the same chance', () => {
  for (const ids of [false, true]) {
    const random = counted(),
      player = createBrushworkPlayback({ random, poseOf: s => s.seeds }),
      few = { ...STILL, seeds: 12 },
      many = { ...STILL, seeds: 30 };
    player.show(orbit({ ids }), few);
    player.show(orbit({ ids, phase: 1 }), few);
    run(player, 6, few);
    const rebuilt = player.step(DT, many);
    assert.ok(rebuilt.frame.n > 30);
    assert.equal(random.drawn, 1);
    // (what is left of the turn is under a second, so the new one takes a second)
    assert.ok(run(player, 15, many).frame.n > 30);
    assert.equal(run(player, 1, many).frame.n, 30);
  }
});

test('rows held to identities may change in number under a turn, whatever the pose says', () => {
  const player = createBrushworkPlayback({ random: counted() });
  player.show(orbit({ ids: true }), { ...STILL, seeds: 12 });
  player.show(orbit({ ids: true, phase: 1 }), { ...STILL, seeds: 12 });
  run(player, 4, { ...STILL, seeds: 12 });
  assert.equal(run(player, 17, { ...STILL, seeds: 20 }).frame.n, 20);
});

// A sampler that works by the plan's own `at`, and writes down what it is asked.
function sampler({ log = [], takes = () => true, gives = places => places } = {}) {
  let asked = null;
  return {
    log,
    launches: () => log.filter(entry => entry[0] === 'launch'),
    reads: () => log.filter(entry => entry[0] === 'read').length,
    launch(plan, tick) {
      log.push(['launch', plan, tick]);
      asked = { plan, tick };
      return takes();
    },
    read() {
      log.push(['read']);
      return gives(asked.plan.change.at(asked.tick));
    }
  };
}

const WIND = { ...STILL, chance: 5, windMode: 'tide' };
// a turn, paused a while, redirected, and played out: everything painted on the way
function journey(wind, settings = WIND) {
  const player = createBrushworkPlayback({ wind }),
    seen = [];
  const keep = moment =>
    seen.push([
      pathOf(moment.frame),
      Array.from(moment.frame.now.seen.subarray(0, moment.frame.n)),
      Array.from(moment.frame.now.size.subarray(0, moment.frame.n))
    ]);
  player.show(orbit({}), settings);
  player.show(orbit({ phase: 1, places: 5 }), settings);
  for (let i = 0; i < 6; i++) keep(player.step(DT, settings));
  keep(player.step(DT, { ...settings, playing: false }));
  keep(player.step(0, settings));
  player.show(orbit({ count: 18, phase: 4 }), settings);
  for (let i = 0; i < 16; i++) keep(player.step(DT, settings));
  return seen;
}

test('a sampler is set going before the scenes are posed, and read after both are', () => {
  const log = [],
    wind = sampler({ log }),
    player = createBrushworkPlayback({ wind }),
    watched = (name, more) => {
      const scene = orbit(more);
      return {
        ...scene,
        frame(t, settings) {
          log.push([name]);
          return scene.frame(t, settings);
        }
      };
    };
  player.show(watched('from', {}), WIND);
  player.show(watched('to', { phase: 1 }), WIND);
  log.length = 0;
  player.step(DT, WIND);
  assert.deepEqual(
    log.map(entry => entry[0]),
    ['launch', 'to', 'from', 'read']
  );
  const [, plan, tick] = log[0];
  assert.equal(tick, DT * plan.ticks);
});

test('a sampled turn paints what an unsampled one does, with one plan for each turn', () => {
  const wind = sampler();
  assert.deepEqual(journey(wind), journey());
  // 6 steps, a pause and a held moment; then 15 of the redirected turn: arrival asks nothing
  const launches = wind.launches();
  assert.equal(launches.length, 8 + 15);
  assert.equal(wind.reads(), launches.length);
  assert.equal(new Set(launches.map(entry => entry[1])).size, 2);
  assert.equal(launches[6][2], launches[5][2]);
  assert.equal(launches[7][2], launches[5][2]);
  assert.ok(launches.every(([, plan, tick]) => tick > 0 && tick < plan.ticks));
});

test('what the sampler gives is what is painted', () => {
  const shifted = places => ({
    x: places.x.map(x => x + 0.5),
    y: places.y,
    seen: places.seen,
    size: places.size
  });
  assert.notDeepEqual(journey(sampler({ gives: shifted })), journey());
});

test('a sampler that declines, gives nothing or fails changes nothing', () => {
  const fails = () => {
    throw new Error('no device');
  };
  const cpu = journey();
  const declines = sampler({ takes: () => false });
  assert.deepEqual(journey(declines), cpu);
  assert.equal(declines.reads(), 0);
  assert.deepEqual(journey(sampler({ gives: () => null })), cpu);
  assert.deepEqual(journey(sampler({ gives: fails })), cpu);
  const broken = sampler({ takes: fails });
  assert.deepEqual(journey(broken), cpu);
  assert.equal(broken.reads(), 0);
  let asked = 0;
  const flaky = sampler({ takes: () => asked++ % 2 === 0 });
  assert.deepEqual(journey(flaky), cpu);
  assert.equal(flaky.reads(), Math.ceil(flaky.launches().length / 2));
});

test('a turn built again or dropped reads nothing launched for the old one', () => {
  const wind = sampler(),
    player = createBrushworkPlayback({ wind }),
    few = { ...WIND, seeds: 12 },
    many = { ...WIND, seeds: 20 };
  player.show(orbit({ ids: true }), few);
  player.show(orbit({ ids: true, phase: 1 }), few);
  run(player, 4, few);
  wind.log.length = 0;
  player.step(DT, many); // rows held to identities changed in number: built again, at its start
  assert.equal(wind.launches().length, 1);
  assert.equal(wind.reads(), 0);
  const old = wind.launches()[0][1];
  player.step(DT, many);
  assert.notEqual(wind.launches()[1][1], old);
  assert.equal(wind.reads(), 1);
  wind.log.length = 0;
  assert.equal(player.step(DT, { ...many, turn: 0 }).frame.n, 20);
  assert.equal(wind.log.length, 0);
});

test('no turn is made when turns are off, when paused, or with nothing to carry', () => {
  const random = counted(),
    player = createBrushworkPlayback({ random });
  player.show(orbit({}), STILL);
  assert.equal(player.show(orbit({ count: 7 }), { ...STILL, turn: 0 }).frame.n, 7);
  assert.equal(player.show(orbit({ count: 9 }), { ...STILL, playing: false }).frame.n, 9);
  assert.equal(player.show(orbit({ count: 0 }), STILL).frame.n, 0);
  assert.equal(player.show(orbit({ count: 5 }), STILL).frame.n, 5);
  assert.equal(random.drawn, 0);
  player.show(orbit({ count: 6 }), STILL);
  run(player, 3, STILL);
  assert.equal(player.step(DT, { ...STILL, turn: 0 }).frame.n, 6);
});
