// BRUSHWORK WIND: the change's apart modes, asked of a stroke turn through the front door.
//   node --test libs/particle-shapes/test/brushwork-wind.test.mjs
import { test } from 'node:test';
import assert from 'node:assert/strict';
import {
  createBrushworkPlayback,
  createStrokeTransition,
  freezeStrokeFrame,
  planStrokeWind,
  STROKE_WIND
} from '../src/index.js';

const MODES = ['starry', 'vortices', 'tide', 'trade', 'gather', 'still'];

// A scene that stands: short strokes on a grid, `settings.seeds` of them if said.
function grid({ shift = 0, count = 36 } = {}) {
  return {
    ground: [10, 20, 30],
    look: { mark: 'brush' },
    frame(t, settings = {}) {
      const n = settings.seeds ?? count,
        now = {};
      for (const name of ['seen', 'here', 'size', 'z', 'r', 'g', 'b'])
        now[name] = new Float32Array(n).fill(name === 'z' ? 0 : 1);
      const path = new Float32Array(n * 6);
      for (let i = 0; i < n; i++)
        for (let k = 0; k < 3; k++) {
          path[i * 6 + k * 2] = shift + (i % 6) * 0.2 - 0.5 + k * 0.01;
          path[i * 6 + k * 2 + 1] = Math.floor(i / 6) * 0.15 - 0.4;
        }
      return {
        n,
        places: 3,
        path,
        long: new Float32Array(n).fill(0.05),
        keys: Float32Array.from({ length: n }, (_, i) => (i + 0.5) / n),
        now
      };
    }
  };
}

const SETTINGS = { life: 0, turn: 1, chance: 41 };
const DT = 0.0625; // (16 of them are a turn of 1 second)
const pathOf = frame => Array.from(frame.path.subarray(0, frame.n * frame.places * 2));
const run = (player, steps, settings) =>
  Array.from({ length: steps }, () => pathOf(player.step(DT, settings).frame));

// a player a few steps into a turn
function turning(settings) {
  const player = createBrushworkPlayback();
  player.show(grid(), settings);
  player.show(grid({ shift: 0.3 }), settings);
  return player;
}

const turnOf = windMode => run(turning({ ...SETTINGS, windMode }), 16, { ...SETTINGS, windMode });

test('each mode moves its own way, the same way again, and lands on the same scene', () => {
  const turns = MODES.map(turnOf),
    landed = pathOf(grid({ shift: 0.3 }).frame(0));
  MODES.forEach((mode, m) => {
    assert.ok(turns[m].flat().every(Number.isFinite), mode);
    assert.deepEqual(turnOf(mode), turns[m], mode + ' again');
    assert.equal(turns[m][15].length, landed.length, mode);
    landed.forEach((v, k) => assert.ok(Math.abs(turns[m][15][k] - v) < 1e-5, mode + ' lands'));
    for (let other = 0; other < m; other++)
      assert.notDeepEqual(turns[m][7], turns[other][7], mode + ' and ' + MODES[other]);
  });
});

test('every mode sets every destination row down where it is, and the source out of sight', () => {
  const source = freezeStrokeFrame(grid().frame(0)),
    live = grid({ shift: 0.3 }).frame(0);
  for (const windMode of MODES) {
    const sample = createStrokeTransition(source, live, { windMode, chance: 41 }),
      end = sample(live, 1);
    assert.deepEqual(pathOf(end).slice(source.n * 6), pathOf(live), windMode);
    assert.ok(end.now.seen.subarray(0, source.n).every(seen => seen === 0), windMode);
  }
});

test('no mode said is the standing one, which is left as it was', () => {
  const before = JSON.stringify(STROKE_WIND);
  assert.deepEqual(turnOf(undefined), turnOf(STROKE_WIND.apart.mode));
  turnOf('vortices');
  assert.equal(JSON.stringify(STROKE_WIND), before);
});

test('a mode the change does not know is refused', () => {
  const frame = grid().frame(0);
  assert.throws(() => planStrokeWind(frame, frame, { windMode: 'gale' }), /Apart mode/);
});

test('a prepared plan keeps its own wind', () => {
  const source = freezeStrokeFrame(grid().frame(0)),
    live = grid({ shift: 0.3 }).frame(0),
    middle = options =>
      pathOf(createStrokeTransition(source, live, { chance: 41, ...options })(live, 0.5));
  const prepared = planStrokeWind(source, live, { windMode: 'vortices', chance: 41 });
  assert.deepEqual(middle({ prepared, windMode: 'tide' }), middle({ windMode: 'vortices' }));
});

test('a turn in flight keeps its wind, also when built again', () => {
  for (const started of ['vortices', undefined]) {
    const play = later => {
      const player = createBrushworkPlayback({ poseOf: s => s.seeds }),
        few = { ...SETTINGS, seeds: 24, windMode: started };
      player.show(grid(), few);
      player.show(grid({ shift: 0.3 }), few);
      const early = run(player, 4, { ...few, windMode: later }),
        rebuilt = run(player, 8, { ...few, seeds: 36, windMode: later });
      return [...early, ...rebuilt];
    };
    assert.deepEqual(play('tide'), play(started), String(started));
  }
});
