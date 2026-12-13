import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import test from 'node:test';

import { hillside } from '../examples/rust-comparison/fixtures.js';
import * as L from '../examples/rust-comparison/layer-edits.js';

const freeze = (v) => {
  if (v && typeof v === 'object') {
    Object.freeze(v);
    for (const x of Object.values(v)) freeze(x);
  }
  return v;
};
const source = freeze(structuredClone(hillside));
const holds = (book) => book.scenes[0].holds;
const close = (a, b) => assert.ok(Math.abs(a - b) < 1e-9, `${a} != ${b}`);

// TheSky's arrows as `dotwork-paperclip` compiles brushwork.pc (skyPaint tokens resolved): the outer
// `size: [w]` is the dab width, the nested `swirl.size` the radius.
const skyArrows = () => [
  { reach: 0.05, size: [0.64], speed: 0.005, swirl: { at: [-0.11, -0.1275], size: 0.2, turns: 1.75 } },
  { reach: 0.04, size: [0.6], speed: 0.004, swirl: { at: [0.3, -0.195], size: 0.14, turns: 1.5 } },
  { reach: 0.03, size: [0.66], speed: 0.0035, swirl: { at: [0.29, 0.0225], size: 0.08, turns: 1.25 } },
  { path: [[-0.5, 0], [-0.35, 0.0375], [-0.18, 0.075], [-0.02, 0.045], [0.1, -0.0225], [0.18, -0.06]], reach: 0.045, speed: 0.01379 },
];
// a Galaxy-style swirl: radius only, no outer width, so it is not controllable
const galaxyArrows = () => [{ reach: 0.05, speed: 0.01, swirl: { at: [0, 0], size: 0.3, turns: 2 } }];

test('swirl controls: only outer one-item positive size arrays, width from the source', () => {
  const book = freeze({
    entities: {
      TheSky: { forms: { main: { arrows: skyArrows() } } },
      Galaxy: { forms: { main: { arrows: galaxyArrows() } } },
      Odd: { forms: { main: { arrows: [
        { size: 0.5, speed: 0.01, swirl: { at: [0, 0], size: 0.1 } }, // a bare number is not the runtime's form
        { size: [0.5, 0.6], speed: 0.01, swirl: { at: [0, 0], size: 0.1 } },
        { size: [0], speed: 0.01, swirl: { at: [0, 0], size: 0.1 } },
        { size: [-1], speed: 0.01, swirl: { at: [0, 0], size: 0.1 } },
        { size: [Infinity], speed: 0.01, swirl: { at: [0, 0], size: 0.1 } },
        { size: ['1'], speed: 0.01, swirl: { at: [0, 0], size: 0.1 } },
        { size: [0.5], speed: 'fast', swirl: { at: [0, 0], size: 0.1 } },
        { size: [0.5], speed: 0.01, path: [[0, 0]], swirl: { at: [0, 0], size: 0.1 } },
        { size: [0.5], speed: 0.01, swirl: { at: [0, 0], size: [0.1] } },
      ] } } },
    },
    scenes: [
      { holds: { sky: { of: 'TheSky', size: 1.35, depth: 0.375 }, galaxy: { of: 'Galaxy' }, odd: { of: 'Odd' } } },
      { holds: { sky: { of: 'TheSky', size: 1.35, depth: 0.375 } } },
    ],
  });
  const got = L.swirlControls(book, 0);
  // front first: the depth-0 holds before the sky at depth 0.375
  assert.deepEqual(got.map((c) => [c.id, c.form, c.index, c.speed, c.width, c.place]), [
    ['odd', 'main', 8, 0.01, 0.5, 'centre'],
    ['sky', 'main', 0, 0.005, 0.64, 'upper left'],
    ['sky', 'main', 1, 0.004, 0.6, 'upper right'],
    ['sky', 'main', 2, 0.0035, 0.66, 'lower right'],
  ]);
  assert.ok(!got.some((c) => c.id === 'galaxy'), 'an unsized Galaxy swirl has no controls');
  // the same hold id across scenes is one actor
  const sky1 = L.swirlControls(book, 1);
  const firstSky = got.find((c) => c.id === 'sky' && c.index === 0);
  assert.equal(L.swirlKey(book, 0, firstSky), L.swirlKey(book, 1, sky1[0]));
  assert.equal(L.swirlKey(book, 0, firstSky), JSON.stringify(['sky', 'TheSky', 'main', 0]));
  assert.deepEqual(L.swirlControls(source, 0).filter((c) => !Object.hasOwn(holds(source), c.id)), []);
});

test('swirl keys separate holds of one definition', () => {
  const book = freeze({
    entities: { TheSky: { forms: { main: { arrows: skyArrows() } } } },
    scenes: [{ holds: { a: { of: 'TheSky' }, b: { of: 'TheSky' }, TheSky: {} } }],
  });
  const got = L.swirlControls(book, 0).filter((c) => c.index === 0);
  assert.equal(got.length, 3);
  const keys = got.map((c) => L.swirlKey(book, 0, c));
  assert.equal(new Set(keys).size, 3);
  assert.deepEqual(keys.map((k) => JSON.parse(k)).sort(), [['TheSky', 'TheSky', 'main', 0], ['a', 'TheSky', 'main', 0], ['b', 'TheSky', 'main', 0]]);
});

test('placeName uses a 0.01 dead zone', () => {
  assert.deepEqual([[0, 0], [0, 0.3], [-0.2, -0.2], [0.4, 0.005], [0.29, 0.0225], [0.011, -0.011]].map((p) => L.placeName(p)),
    ['centre', 'lower', 'upper left', 'right', 'lower right', 'upper right']);
  assert.equal(Object.hasOwn(L.SWIRL_WIDTH, 'start'), false);
});

test('swirl controls follow the supplied width and speed, one arrow at a time', () => {
  const bookWith = (arrows) => freeze({
    entities: { TheSky: { forms: { main: { arrows } } } },
    scenes: [{ holds: { sky: { of: 'TheSky' } } }],
  });
  const pick = (cs) => cs.map((c) => [c.index, c.speed, c.width, c.place]);
  const before = pick(L.swirlControls(bookWith(skyArrows()), 0));
  const tuned = skyArrows();
  tuned[1] = { ...tuned[1], size: [0.31], speed: 0.0017 };
  const after = pick(L.swirlControls(bookWith(tuned), 0));
  assert.equal(after.length, before.length);
  for (const [i, row] of after.entries()) {
    if (row[0] === 1) assert.deepEqual(row, [1, 0.0017, 0.31, before[i][3]]);
    else assert.deepEqual(row, before[i]);
  }
});

test('the hillside is editable, front first, with the cottage group', () => {
  assert.equal(L.unsupported(source), null);
  assert.ok(L.unsupported({ ...source, scenes: [...source.scenes, source.scenes[0]] }));
  const layers = L.layersOf(source);
  assert.deepEqual(layers.map((l) => l.id).sort(), Object.keys(holds(source)).sort());
  assert.equal(layers[0].id, 'grass');
  assert.equal(layers.at(-1).id, 'sky');
  assert.deepEqual(L.membersOf(source, 'cottage').sort(), ['cottage', 'smoke', 'window']);
  assert.deepEqual(L.selectionOf(source, 'cottage').ids.sort(), ['cottage', 'smoke', 'window']);
  assert.deepEqual(L.selectionOf(source, 'window', 'layer').ids, ['window']);
});

test('preview overrides equal the committed place, about the root pivot', () => {
  const draft = { scale: 1.6, dx: 0.05, dy: -0.02 };
  const sel = L.selectionOf(source, 'cottage');
  const book = L.applyOp(source, L.placeOp(source, sel, draft));
  for (const o of L.previewOverrides(source, sel, draft)) {
    const was = holds(source)[o.id], now = holds(book)[o.id];
    close(was.at[0] + o.dx, now.at[0]);
    close(was.at[1] + o.dy, now.at[1]);
    close(was.size * o.scale, now.size);
  }
  // still registered: the three share one at and size
  for (const id of ['window', 'smoke']) assert.deepEqual(holds(book)[id].at, holds(book).cottage.at);
});

test('a member off the pivot moves about the root, not itself', () => {
  const src = structuredClone(hillside);
  holds(src).window.at = [holds(src).cottage.at[0] + 0.1, holds(src).cottage.at[1]];
  const book = L.applyOp(src, L.placeOp(src, L.selectionOf(src, 'cottage'), { scale: 2 }));
  close(holds(book).window.at[0], holds(src).cottage.at[0] + 0.2);
});

test('layer scope changes one hold and nothing else', () => {
  const book = L.applyOp(source, L.placeOp(source, L.selectionOf(source, 'window', 'layer'), { dx: 0.1 }));
  for (const id of Object.keys(holds(source)))
    if (id !== 'window') assert.equal(holds(book)[id], holds(source)[id]);
  assert.equal(book.paintings, source.paintings);
  assert.equal(book.entities, source.entities);
  assert.equal(book.backplates, source.backplates);
});

test('duplicate a group: fresh ids, cloned backplates, shared paintings, original untouched', () => {
  const op = L.duplicateOp(source, L.selectionOf(source, 'smoke'));
  const book = L.applyOp(source, op);
  assert.deepEqual(op.pairs.map(([, to]) => to).sort(), ['cottage-2', 'smoke-2', 'window-2']);
  assert.equal(op.group, 'cottage-2');
  assert.deepEqual(L.membersOf(book, 'cottage-2').sort(), ['cottage-2', 'smoke-2', 'window-2']);
  assert.deepEqual(L.membersOf(book, 'cottage').sort(), ['cottage', 'smoke', 'window']);
  assert.equal(book.entities['smoke-2'].forms.main.painting, 'smoke');
  assert.equal(book.paintings, source.paintings);
  assert.ok(book.backplates.some((p) => p.id === 'smoke-2'));
  assert.ok(book.backplates.some((p) => p.id === 'window-2'));
  for (const id of Object.keys(holds(source))) assert.equal(holds(book)[id], holds(source)[id]);
  assert.equal(L.markCount(book), L.markCount(source) + ['cottage', 'window', 'smoke']
    .reduce((n, id) => n + source.paintings[id].x.length, 0));
  // a single layer copied stands alone
  const one = L.applyOp(source, L.duplicateOp(source, L.selectionOf(source, 'window', 'layer')));
  assert.equal(holds(one)['window-2'].editGroup, undefined);
});

test('undo, redo and reopen from a compact history', () => {
  let h = L.emptyHistory();
  h = L.commit(h, L.duplicateOp(source, L.selectionOf(source, 'cottage')));
  let { book } = L.bookAt(source, h);
  h = L.commit(h, L.placeOp(book, L.selectionOf(book, 'cottage-2'), { scale: 0.5 }));
  h = L.undo(h);
  const text = L.serialize(h);
  assert.ok(text.length < 2000);
  const { history, error } = L.restore(source, text);
  assert.equal(error, null);
  assert.deepEqual(history, h);
  book = L.bookAt(source, L.redo(history)).book;
  close(holds(book)['cottage-2'].size, holds(source).cottage.size * 0.5);
  // a new edit drops the redo
  assert.equal(L.commit(history, h.ops[0]).ops.length, 2);
});

test('a duplicate keeps an embedded id consistent with its new key', () => {
  const src = structuredClone(hillside);
  holds(src).sky.id = 'sky';
  src.entities.sky.id = 'sky';
  const book = L.applyOp(src, L.duplicateOp(src, L.selectionOf(src, 'sky')));
  assert.equal(holds(book)['sky-2'].id, 'sky-2');
  assert.equal(book.entities['sky-2'].id, 'sky-2');
  assert.equal(book.entities.sky.id, 'sky');
});

test('bad saved history is dropped without throwing', () => {
  for (const text of ['{', '[]', '{"v":2,"ops":[]}', JSON.stringify({ v: 1, ops: [null, 5], cursor: 'x' })]) {
    const { history, error } = L.restore(source, text);
    assert.deepEqual(history, { ops: [], cursor: 0 });
    assert.ok(error, text);
  }
  const bad = [
    { kind: 'place', edits: [['sky', [0, 0], 1, [NaN, 0], 1]] },
    { kind: 'place', edits: [['toString', [0, 0], 1, [0, 0], 1]] },
    { kind: 'place', edits: [['sky', [0, 0], 1, [0, 0], 0]] },
    { kind: 'duplicate', pairs: [['constructor', 'x']], group: null, by: [0, 0] },
    { kind: 'duplicate', pairs: [['sky', 'sky-2']], group: 'nope', by: [0, 0] },
    { kind: 'duplicate', pairs: [['sky', 'sky-2']], group: null, by: [Infinity, 0] },
    { kind: 'nothing' },
  ];
  for (const op of bad) {
    assert.throws(() => L.applyOp(source, op), L.StaleEdit, JSON.stringify(op));
    assert.equal(L.restore(source, JSON.stringify({ v: 1, ops: [op], cursor: 1 })).history.ops.length, 0);
  }
});

/* A Voyage-shaped book: named scenes, shared definitions by `of`, the same instance id in several scenes. */
const paint = (n) => ({ x: Array(n).fill(0), y: Array(n).fill(0) });
const voyage = freeze({
  name: 'Voyage',
  paintings: { hull: paint(100), wing: paint(10), stars: paint(1000), sea: paint(50) },
  entities: {
    boat: { forms: { main: { painting: 'hull' } } },
    bird: { forms: { main: { painting: 'wing' }, glide: { painting: 'wing' } } },
    sky: { forms: { main: { painting: 'stars' } } },
    sea: { forms: { main: { painting: 'sea' } } },
  },
  scenes: [
    { name: 'boat', holds: { sea: { at: [0, 0.3], size: 1 }, boat: { at: [0.1, 0.2], size: 0.5 }, gull: { of: 'bird', at: [0.3, -0.2], size: 0.2 } } },
    { name: 'gull', holds: { gull: { of: 'bird', as: 'glide', at: [0, 0], size: 0.8 }, 'gull-wake': { of: 'bird', at: [0.05, 0], size: 0.4, editGroup: 'gull' } } },
    { name: 'galaxy', holds: { sky: { at: [0, 0], size: 2 }, gull: { of: 'bird', at: [-0.4, 0.1], size: 0.1 } } },
  ],
});
const vh = (book, s) => book.scenes[s].holds;

test('voyage: named scenes are editable; malformed books are refused', () => {
  assert.equal(L.unsupported(voyage), null);
  assert.deepEqual(L.sceneNames(voyage), ['boat', 'gull', 'galaxy']);
  assert.deepEqual(L.appearances(voyage, 'gull'), [0, 1, 2]);
  assert.equal(L.defOf(vh(voyage, 0), 'gull'), 'bird');
  assert.equal(L.defOf(vh(voyage, 0), 'boat'), 'boat');
  const bad = [
    null, [], { scenes: [] },
    { ...voyage, scenes: [voyage.scenes[0], { ...voyage.scenes[1], name: 'boat' }] },
    { ...voyage, scenes: [voyage.scenes[0], { holds: {} }] },
    { ...voyage, scenes: [{ name: 'a', holds: { x: { of: 'nope' } } }] },
    { ...voyage, scenes: [{ name: 'a', holds: { x: 5 } }] },
    { ...voyage, scenes: [{ name: 'a', holds: {} }, { name: 'b', holds: {} }] },
  ];
  for (const book of bad) assert.ok(L.unsupported(book), JSON.stringify(book)?.slice(0, 80));
});

test('voyage: an edit is scene-scoped by default', () => {
  const sel = L.selectionOf(voyage, 'gull', 'layer', 2);
  assert.equal(sel.all, false);
  const book = L.applyOp(voyage, L.placeOp(voyage, sel, { scale: 2, dx: 0.1 }));
  close(vh(book, 2).gull.size, 0.2);
  close(vh(book, 2).gull.at[0], -0.3);
  assert.equal(vh(book, 0), vh(voyage, 0));
  assert.equal(vh(book, 1), vh(voyage, 1));
  assert.equal(book.entities, voyage.entities);
  assert.equal(book.paintings, voyage.paintings);
  // previews only touch the shown scene
  assert.deepEqual(L.previewOverrides(voyage, sel, { dx: 0.1 }).map((o) => o.id), ['gull']);
});

test('voyage: all appearances scale and move each about its own place and size', () => {
  const sel = L.selectionOf(voyage, 'gull', 'layer', 0, true);
  assert.equal(sel.all, true);
  assert.equal(sel.parts.length, 3);
  const book = L.applyOp(voyage, L.placeOp(voyage, sel, { scale: 1.5, dx: 0.02, dy: -0.01 }));
  for (const s of [0, 1, 2]) {
    const was = vh(voyage, s).gull, now = vh(book, s).gull;
    close(now.size, was.size * 1.5);
    close(now.at[0], was.at[0] + 0.02);
    close(now.at[1], was.at[1] - 0.01);
    assert.equal(now.of, 'bird');
  }
  assert.equal(vh(book, 1).gull.as, 'glide');
  assert.equal(vh(book, 1)['gull-wake'], vh(voyage, 1)['gull-wake']);
  assert.equal(vh(book, 0).boat, vh(voyage, 0).boat);
});

test('voyage: a group in one scene moves about its own pivot, and is not widened on a scene change', () => {
  const sel = L.selectionOf(voyage, 'gull', 'group', 1, true);
  assert.deepEqual(sel.ids.sort(), ['gull', 'gull-wake']);
  const book = L.applyOp(voyage, L.placeOp(voyage, sel, { scale: 2 }));
  close(vh(book, 1)['gull-wake'].at[0], 0.1); // about gull's at in scene 1
  close(vh(book, 2).gull.size, 0.2); // scene 2's gull scaled about itself
  // carrying the scene-1 group to scene 0, where gull stands alone, narrows to the layer
  const carried = L.carrySelection(voyage, L.selectionOf(voyage, 'gull', 'group', 1), 0);
  assert.equal(carried.narrowed, true);
  assert.deepEqual(carried.selection.ids, ['gull']);
  assert.equal(carried.selection.scope, 'layer');
  assert.equal(L.carrySelection(voyage, L.selectionOf(voyage, 'boat', 'layer', 0), 1).selection, null);
  const same = L.carrySelection(voyage, L.selectionOf(voyage, 'gull', 'layer', 0), 2);
  assert.equal(same.selection.scene, 2);
  assert.equal(same.narrowed, false);
});

test('voyage: duplicate copies only in its scene, keeps the shared definition, fresh stable keys', () => {
  const op = L.duplicateOp(voyage, L.selectionOf(voyage, 'gull', 'layer', 2, true));
  assert.equal(op.scene, 2);
  assert.deepEqual(op.pairs, [['gull', 'gull-2']]);
  const book = L.applyOp(voyage, op);
  assert.equal(vh(book, 2)['gull-2'].of, 'bird');
  assert.equal(book.entities['gull-2'], undefined);
  assert.equal(vh(book, 0)['gull-2'], undefined);
  assert.equal(vh(book, 1), vh(voyage, 1));
  // a plain hold copied in a multi-scene book shares its definition too
  const boat = L.applyOp(voyage, L.duplicateOp(voyage, L.selectionOf(voyage, 'boat', 'layer', 0)));
  assert.equal(vh(boat, 0)['boat-2'].of, 'boat');
  assert.equal(boat.entities, voyage.entities);
  // a key used in any scene is never reused
  const wake = L.duplicateOp(voyage, L.selectionOf(voyage, 'gull', 'layer', 0));
  assert.equal(wake.pairs[0][1], 'gull-2');
  assert.notEqual(L.duplicateOp(book, L.selectionOf(book, 'gull', 'layer', 0)).pairs[0][1], 'gull-2');
});

test('voyage: capacity covers the two busiest scenes (any pair turns directly), counting aliases', () => {
  assert.deepEqual([0, 1, 2].map((s) => L.markCount(voyage, s)), [160, 20, 1010]);
  assert.equal(L.drawCapacity(voyage), 1170, 'boat + galaxy, not adjacent');
  const book = L.applyOp(voyage, L.duplicateOp(voyage, L.selectionOf(voyage, 'gull', 'layer', 2)));
  assert.equal(L.drawCapacity(book), 1180);
  assert.equal(L.drawCapacity(source), L.markCount(source));
});

test('voyage: undo, redo and reopen across scenes from a compact history', () => {
  let h = L.emptyHistory();
  h = L.commit(h, L.placeOp(voyage, L.selectionOf(voyage, 'gull', 'layer', 0, true), { scale: 2 }));
  let { book } = L.bookAt(voyage, h);
  h = L.commit(h, L.duplicateOp(book, L.selectionOf(book, 'sky', 'layer', 2)));
  book = L.bookAt(voyage, h).book;
  h = L.commit(h, L.placeOp(book, L.selectionOf(book, 'sky-2', 'layer', 2), { dx: 0.1 }));
  h = L.undo(h);
  const text = L.serialize(h);
  assert.ok(text.length < 2000);
  assert.ok(!text.includes('paintings'));
  const { history, error } = L.restore(voyage, text);
  assert.equal(error, null);
  assert.deepEqual(history, h);
  book = L.bookAt(voyage, history).book;
  assert.ok(vh(book, 2)['sky-2']);
  close(vh(book, 2)['sky-2'].at[0], 0.03);
  close(vh(book, 1).gull.size, 1.6);
  book = L.bookAt(voyage, L.redo(history)).book;
  close(vh(book, 2)['sky-2'].at[0], 0.13);
  assert.equal(L.bookAt(voyage, L.undo(L.undo(history))).book.scenes, voyage.scenes);
  // an op naming a scene the book lacks is stale, not guessed
  assert.throws(() => L.applyOp(source, h.ops[1]), L.StaleEdit);
  assert.throws(() => L.applyOp(voyage, { ...h.ops[0], scene: -1 }), L.StaleEdit);
});

test('scene glide, storyboard and location', () => {
  assert.equal(L.storyboardOf(0, 1), undefined);
  assert.equal(L.storyboardOf(1, 3), 0.5);
  assert.deepEqual(L.glide(0, 2, 0), { at: 0, done: false });
  assert.equal(L.glide(0, 2, 2).at, 1); // halfway at 2 s of 4
  assert.deepEqual(L.glide(0, 2, 4), { at: 2, done: true });
  // the host glide is linear: constant rate, no easing of its own
  assert.equal(L.glide(0, 1, 0.5, 2).at, 0.25, 'a quarter of the time is a quarter of the way');
  assert.equal(L.glide(1, 0, 0.5, 2).at, 0.75, 'reverse is linear too');
  assert.equal(L.glide(0, 2, 1, 2).at, 0.5, 'multiple scenes: one scene per duration');
  assert.equal(L.glide(2, 0, 3, 2).at, 0.5);
  assert.ok(Math.abs(L.glide(0.5, 2, 1, 2).at - 1) < 1e-12, 'fractional start keeps the same rate');
  for (const e of [0.4, 0.8, 1.2, 1.6]) assert.ok(Math.abs(L.glide(0, 1, e, 2).at - e / 2) < 1e-12, `linear at ${e}s`);
  assert.deepEqual(L.glide(0, 1, -1, 2), { at: 0, done: false }, 'negative time holds at the start');
  // the Rust step smoothsteps once per scene; host time must reach it un-eased (not 0.25 -> 0.15625 -> again)
  const rustEase = (at) => { const i = Math.floor(at), f = at - i; return i + f * f * (3 - 2 * f); };
  assert.equal(L.storyboardOf(L.glide(0, 1, 0.5, 2).at, 2), 0.25, 'normalized storyboard is linear');
  assert.equal(rustEase(L.glide(0, 1, 0.5, 2).at), 0.15625, 'eased exactly once');
  assert.equal(rustEase(L.glide(1, 0, 0.5, 2).at), 0.84375, 'eased exactly once in reverse');
  assert.equal(L.storyboardOf(L.glide(0, 2, 2.5, 2).at, 3), 0.625);
  assert.equal(rustEase(L.glide(0, 2, 2.5, 2).at), 1.15625, 'per scene, second scene');
  const works = { hillside: {}, voyage: {} };
  assert.deepEqual(L.parseLocation('?work=voyage&scene=2', works, 'hillside'), { work: 'voyage', scene: 2, from: null });
  assert.deepEqual(L.parseLocation('', works, 'hillside'), { work: 'hillside', scene: 0, from: null });
  assert.deepEqual(L.parseLocation('?work=toString&scene=-1', works, 'hillside'), { work: 'hillside', scene: 0, from: null });
});

test('transition config: defaults, clamping, query round trip', () => {
  assert.deepEqual(L.parseTransition(''), { config: { mode: 'wind', duration: 4, strength: 1, fade: 0.45 }, preview: false, explicit: false });
  const odd = L.parseTransition('?transition=SWIRL&duration=99&strength=-1&fade=x&preview=1');
  assert.deepEqual(odd, { config: { mode: 'swirl', duration: 10, strength: 0, fade: 0.45 }, preview: true, explicit: true });
  assert.equal(L.parseTransition('?transition=toString&duration=').config.mode, 'wind');
  assert.equal(L.parseTransition('?duration=').config.duration, 4);
  for (const mode of L.TRANSITIONS) assert.equal(L.normalizeTransition({ mode }).mode, mode);

  const href = L.locationFor('http://x/layers?work=voyage&scene=1&preview=1', { work: 'voyage', scene: 2, transition: { mode: 'loops', duration: 6, strength: 1.5, fade: 0.2 } });
  const q = new URL(href).searchParams;
  assert.equal(q.get('scene'), '2');
  assert.equal(q.get('preview'), '1', 'other params kept');
  assert.deepEqual(L.parseTransition(new URL(href).search).config, { mode: 'loops', duration: 6, strength: 1.5, fade: 0.2 });
  assert.deepEqual(L.parseLocation(new URL(href).search, { voyage: {} }, 'hillside'), { work: 'voyage', scene: 2, from: null });
});

test('transition styles: Paperclip, then the six fluid wind modes, from one canonical list', () => {
  const pairs = (g) => g.modes.map((m) => [m.id, m.label]);
  assert.deepEqual(L.TRANSITION_GROUPS.map((g) => g.label), ['Book', 'Fluid wind', 'Other styles']);
  assert.deepEqual(pairs(L.TRANSITION_GROUPS[0]), [['paperclip', 'Paperclip']]);
  assert.deepEqual(pairs(L.TRANSITION_GROUPS[1]), [
    ['starry', 'Starry Wind'], ['vortices', 'Vortices'], ['tide', 'Tide & Mist'],
    ['trade', 'Trade Winds'], ['gather', 'Gust & Gather'], ['still', 'Still Wind'],
  ]);
  assert.deepEqual(pairs(L.TRANSITION_GROUPS[2]), [
    ['wind', 'Wind'], ['swirl', 'Swirl'], ['loops', 'Loops'], ['dissolve', 'Dissolve'], ['original', 'Original'],
  ]);
  // validation reads the same list the selector is built from, in the same order, with no repeats
  assert.deepEqual(L.TRANSITIONS, L.TRANSITION_GROUPS.flatMap((g) => g.modes.map((m) => m.id)));
  assert.equal(new Set(L.TRANSITIONS).size, 12);
  for (const v of [L.TRANSITIONS, L.TRANSITION_GROUPS, ...L.TRANSITION_GROUPS, ...L.TRANSITION_GROUPS.flatMap((g) => [g.modes, ...g.modes])])
    assert.ok(Object.isFrozen(v));
  assert.equal(L.TRANSITION_DEFAULTS.mode, 'wind', 'the default is still the generic wind');
  assert.equal(L.transitionLabel('tide'), 'Tide & Mist');
  assert.equal(L.transitionLabel('wind'), 'Wind');
  assert.equal(L.transitionLabel('tornado'), 'tornado');

  // the fluid modes ride the existing query, sliders and seed, with the same engine signature
  for (const mode of ['starry', 'vortices', 'tide', 'trade', 'gather', 'still']) {
    assert.equal(L.normalizeTransition({ mode }).mode, mode);
    assert.equal(L.parseTransition(`?transition=${mode.toUpperCase()}`).config.mode, mode);
    assert.deepEqual(L.transitionControls(mode), { duration: true, strength: true, fade: true, seed: true });
    assert.deepEqual(L.engineTransition({ mode, duration: 4, strength: 1.7, fade: 0.9 }, 1234), [mode, 1.7, 0.9, 1234]);
  }
  const href = L.locationFor('http://x/layers?work=voyage&scene=1', { work: 'voyage', scene: 1, transition: { mode: 'gather', duration: 6, strength: 1.5, fade: 0.2 } });
  assert.deepEqual(L.parseTransition(new URL(href).search).config, { mode: 'gather', duration: 6, strength: 1.5, fade: 0.2 });
  // a label or near miss is not an id
  for (const mode of ['Starry Wind', 'tide&mist', 'trade winds', 'stil'])
    assert.equal(L.parseTransition(`?transition=${encodeURIComponent(mode)}`).config.mode, 'wind', mode);

  // the page lists no styles of its own: they all come from TRANSITION_GROUPS
  const html = readFileSync(new URL('../examples/rust-comparison/layers.html', import.meta.url), 'utf8');
  const select = html.match(/<select id="tr-mode"[^>]*>([\s\S]*?)<\/select>/);
  assert.ok(select, 'the style selector is on the page');
  assert.doesNotMatch(select[1], /<option|<optgroup/);
});

test('transition navigation: replay origin, live duration, seeds, controls', () => {
  assert.equal(L.replayOrigin(1, 3), 0, 'scene 1 replays from scene 0 (Boat to Seagull)');
  assert.equal(L.replayOrigin(0, 3), 1, 'scene 0 replays from scene 1');
  assert.equal(L.replayOrigin(2, 3), 1);
  assert.equal(L.replayOrigin(0, 3, 2), 2, 'the last departure wins');
  assert.equal(L.replayOrigin(1, 3, 1), 0, 'a departure equal to the scene is ignored');
  assert.equal(L.replayOrigin(1, 3, 9), 0, 'an out-of-range departure is ignored');
  assert.equal(L.replayOrigin(0, 1), null);

  // a duration change mid-glide keeps the same position
  const before = L.glide(0, 1, 1.2, 4).at;
  assert.ok(Math.abs(L.glide(0, 1, L.rescaleElapsed(1.2, 4, 8), 8).at - before) < 1e-12);
  assert.deepEqual(L.glide(0, 2, 8, 4), { at: 2, done: true }, 'duration is per scene');
  assert.equal(L.glide(0, 1, 2, 4).at, 0.5);
  // regression: rounding reaches the destination a hair early; that must count as done, both ways
  assert.deepEqual(L.glide(1, 2, 0.9999999999999999, 1), { at: 2, done: true });
  assert.deepEqual(L.glide(2, 1, 0.9999999999999999, 1), { at: 1, done: true });

  assert.equal(L.newSeed(() => 0), 0);
  assert.equal(L.newSeed(() => 0.999999999999), 0xffffffff);
  assert.ok(Number.isInteger(L.newSeed()));

  assert.deepEqual(L.transitionControls('wind'), { duration: true, strength: true, fade: true, seed: true });
  assert.deepEqual(L.transitionControls('original'), { duration: true, strength: false, fade: false, seed: false });
  assert.deepEqual(L.transitionControls('dissolve'), { duration: true, strength: false, fade: false, seed: false });

  // disabled controls send neutral values; the sliders' settings are kept for coming back
  const tuned = { mode: 'original', duration: 4, strength: 1.7, fade: 0.9 };
  assert.deepEqual(L.engineTransition(tuned, 1234), ['original', 1, 0, 0]);
  assert.deepEqual(L.engineTransition({ ...tuned, mode: 'dissolve' }, 1234), ['dissolve', 1, 0, 0]);
  assert.deepEqual(L.engineTransition({ ...tuned, mode: 'swirl' }, 1234), ['swirl', 1.7, 0.9, 1234]);
  assert.equal(tuned.strength, 1.7);

  const once = L.withoutPreview('http://x/layers?work=voyage&scene=1&transition=loops&preview=1');
  assert.equal(new URL(once).searchParams.has('preview'), false);
  assert.equal(new URL(once).searchParams.get('transition'), 'loops');
});

test('travel: linear cruise, same-way redirect keeps speed, reversal brakes smoothly within the scene', () => {
  const near = (a, b, msg) => assert.ok(Math.abs(a - b) < 1e-9, `${msg}: ${a} vs ${b}`);
  // a fresh departure (v = cruise) is linear, like glide
  for (const e of [0.4, 1.2, 1.6]) near(L.travel(0, 0.5, 1, e, 2).at, L.glide(0, 1, e, 2).at, `linear at ${e}s`);
  assert.deepEqual(L.travel(0.9, 0.5, 1, 0.5, 2), { at: 1, v: 0, done: true });
  near(L.travel(2, -0.5, 0, 1, 2).at, 1.5, 'reverse cruise');
  // redirecting further the same way keeps the same speed: no stall
  const same = L.travel(0.5, 0.5, 2, 0.1, 2);
  near(same.at, 0.55, 'same-way position'); near(same.v, 0.5, 'same-way speed');
  // a duration change only rescales speed from where the board is (host scales v)
  near(L.travel(0.3, 0.25, 1, 0.4, 4).at, 0.4, 'longer duration, linear from here');

  // reversal: speed falls continuously through zero, then regains cruise in reverse within ~0.3 s
  let at = 0.5, v = 0.5, peak = at, prev = v;
  for (let t = 0; t < 0.6; t += 1 / 120) {
    ({ at, v } = L.travel(at, v, 0, 1 / 120, 2));
    assert.ok(Math.abs(v - prev) <= (0.5 / L.TURN_SECONDS) / 120 + 1e-9, 'no velocity jump');
    prev = v; peak = Math.max(peak, at);
  }
  assert.ok(peak > 0.5 && peak < 1, 'overshoot is small and stays in the scene');
  near(v, -0.5, 'back at cruise in reverse');
  // near a waypoint the brake hardens so it never crosses the scene behind the new heading
  let p = 0.99, w = 0.5, top = p;
  for (let i = 0; i < 60; i++) { ({ at: p, v: w } = L.travel(p, w, 0, 1 / 120, 2)); top = Math.max(top, p); }
  assert.ok(top <= 1 + 1e-12, `bounded by scene 1: ${top}`);
  // on a waypoint, it turns at once; mid-brake reversals use the current signed velocity
  assert.ok(L.travel(1, 0.5, 0, 0, 2).v === 0);
  const mid = L.travel(0.5, 0.5, 0, 0.05, 2);
  const again = L.travel(mid.at, mid.v, 2, 0.05, 2);
  assert.ok(again.v > mid.v && again.at > mid.at, 'a second reversal speeds back up from where it was');
});

/* Direct turns: any pair, one duration, progress 0..1 (the engine's stepBetween). */
const runTurn = (turn, seconds, { dt = 1 / 120, limit = 20 } = {}) => {
  const seen = [];
  let t = 0, g = { turn };
  while (g.turn && t < limit) {
    g = L.advance(g.turn, dt, seconds);
    t += dt;
    if (g.turn) seen.push({ ...g.turn });
  }
  return { settled: g.settled, t, seen };
};

test('direct turn: Boat -> Galaxy plays the pair once, at one duration, linear progress', () => {
  const seconds = (a, b) => ({ '0>2': 3.5, '2>0': 3.5 })[`${a}>${b}`] ?? 4;
  const r = L.steer(null, 0, 2, seconds);
  assert.equal(r.fresh, true);
  assert.deepEqual(r.turn, { from: 0, to: 2, at: 0, v: 1 / 3.5, aim: 1, next: null });
  assert.equal(L.originOf(r.turn), 0);
  const run = runTurn(r.turn, seconds);
  assert.equal(run.settled, 2);
  assert.ok(Math.abs(run.t - 3.5) < 0.02, `duration once for the pair: ${run.t}`);
  assert.ok(run.seen.every((s) => s.from === 0 && s.to === 2), 'never another scene');
  const half = L.advance(r.turn, 1.75, seconds).turn;
  assert.ok(Math.abs(half.at - 0.5) < 1e-9, 'linear progress: Rust eases');
  // reverse: Galaxy -> Boat is its own direct turn
  assert.deepEqual(L.steer(null, 2, 0, seconds).turn.from, 2);
  assert.equal(runTurn(L.steer(null, 2, 0, seconds).turn, seconds).settled, 0);
  // asking for the settled scene starts nothing
  assert.deepEqual(L.steer(null, 1, 1, seconds), { turn: null, fresh: false });
});

test('direct turn: reversal on the same route brakes and runs progress backwards', () => {
  const seconds = () => 2;
  let turn = L.advance(L.startTurn(0, 2, 2), 0.8, seconds).turn; // at 0.4
  const r = L.steer(turn, 2, 0, seconds);
  assert.equal(r.fresh, false, 'a redirect keeps the gust');
  assert.deepEqual([r.turn.from, r.turn.to, r.turn.aim, r.turn.next], [0, 2, 0, null], 'same route, aimed back');
  assert.equal(L.originOf(r.turn), 2, 'a replay would run Galaxy -> Boat');
  let prev = r.turn.v, peak = r.turn.at;
  turn = r.turn;
  for (let i = 0; i < 240 && turn; i++) {
    const g = L.advance(turn, 1 / 120, seconds);
    if (!g.turn) { assert.equal(g.settled, 0); break; }
    assert.ok(Math.abs(g.turn.v - prev) <= (0.5 / L.TURN_SECONDS) / 120 + 1e-9, 'no velocity jump');
    assert.ok(g.turn.from === 0 && g.turn.to === 2);
    prev = g.turn.v; peak = Math.max(peak, g.turn.at); turn = g.turn;
  }
  assert.ok(peak > 0.4 && peak < 1, 'brakes within the turn');
  // and forward again mid-brake
  const back = L.steer(L.steer(L.startTurn(0, 2, 2), 2, 0, seconds).turn, 0, 2, seconds).turn;
  assert.equal(back.aim, 1);
});

test('direct turn: a third scene mid-flight steers to the nearer end, then turns straight there', () => {
  const seconds = () => 2;
  // early (at 0.25): back to Boat, then Boat -> Gull
  const early = L.advance(L.startTurn(0, 2, 2), 0.5, seconds).turn;
  const a = L.steer(early, 2, 1, seconds);
  assert.equal(a.fresh, false);
  assert.deepEqual([a.turn.aim, a.turn.next], [0, 1]);
  assert.equal(L.originOf(a.turn), 0, 'the leg into Gull departs from Boat');
  let turn = a.turn, legs = 0, pairs = new Set();
  while (turn) {
    const g = L.advance(turn, 1 / 120, seconds);
    if (g.leg) { legs++; assert.deepEqual([g.turn.from, g.turn.to, g.turn.at, g.turn.next], [0, 1, 0, null]); }
    if (!g.turn) assert.equal(g.settled, 1);
    if (g.turn) pairs.add(`${g.turn.from}>${g.turn.to}`);
    turn = g.turn;
  }
  assert.equal(legs, 1);
  assert.deepEqual([...pairs], ['0>2', '0>1'], 'only the asked routes, never an unrelated scene');
  // late (at 0.75): on to Galaxy, then Galaxy -> Gull
  const late = L.steer(L.advance(L.startTurn(0, 2, 2), 1.5, seconds).turn, 2, 1, seconds).turn;
  assert.deepEqual([late.aim, late.next], [1, 1]);
  assert.equal(L.originOf(late), 2);
  assert.equal(runTurn(late, seconds).settled, 1);
  // asking for an end again drops the queued scene; a fourth scene replaces it
  assert.deepEqual([L.steer(a.turn, 1, 2, seconds).turn.aim, L.steer(a.turn, 1, 2, seconds).turn.next], [1, null]);
  assert.equal(L.steer({ ...a.turn, from: 0, to: 2 }, 1, 3, seconds).turn.next, 3);
  // no snap: the first frame after a third request moves only a frame's worth
  const f = L.advance(a.turn, 1 / 120, seconds).turn;
  assert.ok(Math.abs(f.at - early.at) < 0.01);
});

test('turn seconds: Paperclip reads the authored pair; manual once per pair; legacy per scene', () => {
  const cfg = (mode, duration = 4) => ({ mode, duration, strength: 1, fade: 0.45 });
  const authored = (a, b) => (a === 0 && b === 2 ? 3.5 : NaN);
  assert.equal(L.turnSeconds(cfg('paperclip'), 0, 2, { authored }), 3.5);
  assert.equal(L.turnSeconds(cfg('paperclip'), 0, 1, { authored }), 4, 'no authored number: manual');
  assert.equal(L.turnSeconds(cfg('paperclip'), 0, 2, {}), 4, 'no engine API: manual');
  assert.equal(L.turnSeconds(cfg('starry', 6), 0, 2, { authored }), 6, 'authored only in Paperclip mode');
  assert.equal(L.turnSeconds(cfg('wind', 2), 0, 2, { direct: false }), 4, 'legacy storyboard keeps per-scene pace');
  assert.equal(L.boardOf({ from: 2, to: 0, at: 0.25 }), 1.5);
  // Paperclip: duration follows the book, strength and fade too; the gust is still a seed
  assert.deepEqual(L.transitionControls('paperclip'), { duration: false, strength: false, fade: false, seed: true });
  assert.deepEqual(L.engineTransition({ mode: 'paperclip', duration: 4, strength: 1.7, fade: 0.9 }, 77), ['paperclip', 1, 0, 77]);
});

test('Paperclip is the default for an authored book only without an explicit ?transition', () => {
  const authoredBook = { ...voyage, change: 'wind', changes: { wind: { duration: 3.5 } } };
  assert.equal(L.authoredChanges(authoredBook), true);
  assert.equal(L.authoredChanges({ ...voyage, scenes: [{ ...voyage.scenes[0], change: 'wind' }] }), true);
  assert.equal(L.authoredChanges(voyage), false);
  assert.equal(L.authoredChanges({ ...voyage, changes: {} }), false);
  assert.equal(L.initialMode(L.parseTransition(''), authoredBook, true), 'paperclip');
  assert.equal(L.initialMode(L.parseTransition(''), authoredBook, false), 'wind', 'a build that cannot follow keeps wind');
  assert.equal(L.initialMode(L.parseTransition(''), voyage, true), 'wind');
  for (const mode of ['starry', 'trade', 'wind'])
    assert.equal(L.initialMode(L.parseTransition(`?transition=${mode}&strength=1.5`), authoredBook, true), mode, mode);
  assert.equal(L.parseTransition('?transition=paperclip').config.mode, 'paperclip');
});

test('from links: validated, kept for replays, dropped for another work', () => {
  const works = { voyage: {} };
  assert.deepEqual(L.parseLocation('?work=voyage&from=0&scene=2&preview=1', works, 'voyage'), { work: 'voyage', scene: 2, from: 0 });
  for (const bad of ['', 'x', '-1', '1.5', ' '])
    assert.equal(L.parseLocation(`?from=${bad}&scene=2`, works, 'voyage').from, null, bad);
  assert.equal(L.validFrom(0, 2, 3), 0);
  assert.equal(L.validFrom(2, 0, 3), 2, 'reverse');
  assert.equal(L.validFrom(2, 2, 3), null, 'not the scene itself');
  assert.equal(L.validFrom(5, 0, 3), null, 'not past the book');
  assert.equal(L.validFrom(null, 0, 3), null);
  // a valid from becomes the replay origin
  assert.equal(L.replayOrigin(2, 3, L.validFrom(0, 2, 3)), 0);
  const t = { mode: 'paperclip', duration: 4, strength: 1, fade: 0.45 };
  const kept = new URL(L.locationFor('http://x/layers?work=voyage&scene=1', { work: 'voyage', scene: 2, transition: t, from: 0 }));
  assert.equal(kept.searchParams.get('from'), '0');
  assert.equal(kept.searchParams.get('transition'), 'paperclip');
  const other = new URL(L.locationFor(kept.href, { work: 'hillside', scene: 0, transition: t, from: null }));
  assert.equal(other.searchParams.has('from'), false, 'a from belongs to its work');
  assert.equal(new URL(L.locationFor(kept.href, { work: 'voyage', scene: 0, transition: t, from: 0 })).searchParams.has('from'), false);
});

test('stale identity is refused, not guessed', () => {
  const dup = L.duplicateOp(source, L.selectionOf(source, 'cottage'));
  const book = L.applyOp(source, dup);
  const sel = L.selectionOf(book, 'cottage-2');
  assert.equal(L.resolveSelection(source, sel), null);
  assert.ok(L.resolveSelection(book, sel));
  assert.throws(() => L.applyOp(source, L.placeOp(book, sel, { dx: 1 })), L.StaleEdit);
  assert.throws(() => L.applyOp(book, dup), L.StaleEdit);
  const moved = L.placeOp(source, L.selectionOf(source, 'sky'), { dx: 1 });
  assert.throws(() => L.applyOp(L.applyOp(source, moved), moved), L.StaleEdit);
  const { history, error } = L.restore(source, JSON.stringify({ v: 1, ops: [moved, moved], cursor: 2 }));
  assert.equal(history.ops.length, 1);
  assert.equal(history.cursor, 1);
  assert.ok(error);
});
