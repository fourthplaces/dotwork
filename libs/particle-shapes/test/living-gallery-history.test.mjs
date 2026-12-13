import assert from 'node:assert/strict';
import test from 'node:test';
import { makeHistory } from '../examples/living-painting/filament-gallery/history.js';

const scene = {};
const live = {
  continuous: true, cut: false, multipass: true, source: scene, settings: 'gallery oil|1',
  time: 1, clock: 1, quivers: true,
};
const at = (seconds, more = {}) => ({ ...live, time: seconds, clock: seconds, ...more });

/** A painter's history, and what each moment did: 'cold', 'warm' or 'none' (nothing drawn). */
function performance() {
  const history = makeHistory();
  const painter = { resets: 0, setTransparent(on) { assert.equal(on, false); this.resets += 1; } };
  return (moment, on = painter) => {
    const before = on.resets;
    let drawn = false;
    history(on, moment, () => { drawn = true; });
    return !drawn ? 'none' : on.resets > before ? 'cold' : 'warm';
  };
}

test('adjacent live frames of a multipass style keep their history', () => {
  const paint = performance();
  assert.equal(paint(at(1)), 'cold');
  assert.equal(paint(at(1 + 1 / 60)), 'warm');
  assert.equal(paint(at(1 + 1 / 60 + 0.12)), 'warm');
});

test('captures are stateless unless continuity is asked for, and leave nothing to carry on', () => {
  const paint = performance();
  for (const continuous of [false, undefined, 'true']) {
    assert.equal(paint(at(1, { continuous })), 'cold');
    assert.equal(paint(at(1, { continuous })), 'cold');
  }
  assert.equal(paint(at(1)), 'cold');
  assert.equal(paint(at(1.02, { continuous: false })), 'cold');
  assert.equal(paint(at(1.04)), 'cold');
});

test('a style without history is cleared at every painting', () => {
  const paint = performance();
  assert.equal(paint(at(1)), 'cold');
  assert.equal(paint(at(1.02, { multipass: false })), 'cold');
  assert.equal(paint(at(1.02, { multipass: false })), 'cold');
  assert.equal(paint(at(1.04)), 'cold');
});

test('a change of scene or of any picture setting is a cut', () => {
  for (const change of [{ source: {} }, { settings: 'gouache studio|1' }, { cut: true }]) {
    const paint = performance();
    paint(at(1));
    assert.equal(paint(at(1.02, change)), 'cold');
    assert.equal(paint(at(1.04, { ...change, cut: false })), 'warm');
  }
});

test('a jump or any step back in either clock is a cut', () => {
  for (const [time, clock] of [[1.13, 1.02], [1.02, 1.13], [0.99, 1.02], [1.02, 0.99], [0, 1.02]]) {
    const paint = performance();
    paint(at(1));
    assert.equal(paint({ ...live, time, clock }), 'cold', `${time}, ${clock}`);
  }
});

test('an unchanged picture is not painted again, and the motion carries on after it', () => {
  const paint = performance();
  paint(at(1));
  paint(at(1.02));
  assert.equal(paint(at(1.02)), 'none');
  assert.equal(paint(at(1.04)), 'warm');
});

test('a held scene lives with its quiver, and stands without it', () => {
  const quivering = performance();
  quivering(at(1));
  assert.equal(quivering(at(1, { clock: 1.02 })), 'warm');

  const still = performance();
  still(at(1, { quivers: false }));
  for (let i = 1; i <= 20; i += 1) {
    assert.equal(still(at(1, { quivers: false, clock: 1 + i * 0.05 })), 'none');
  }
  assert.equal(still({ ...live, quivers: false, time: 1.02, clock: 2.02 }), 'warm');
});

test('each painter has its own history, and a failed painting is not carried on from', () => {
  const history = makeHistory();
  let resets = 0;
  const one = { setTransparent() { resets += 1; } }, two = { setTransparent() { resets += 1; } };
  history(one, at(1), () => {});
  history(two, at(1.02), () => {});
  assert.equal(resets, 2);
  history(one, at(1.02), () => {});
  assert.equal(resets, 2);
  assert.throws(() => history(one, at(1.04), () => { throw new Error('lost'); }), /lost/);
  history(one, at(1.06), () => {});
  assert.equal(resets, 3);
});
