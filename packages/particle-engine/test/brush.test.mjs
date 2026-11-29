// THE BRUSH: how far back in time a dot's stroke reaches (docs/particle-blocks-api.md, section 16).
//   node --test packages/particle-engine/test/brush.test.mjs
//
// Craig's rule (ledger 4.39): when something moves, who was told to move? Paint told to flow is
// drawn out, by its brush. A thing told to move carries its dots, and they are drawn as dots.
// Since step 9 of the consistency plan NO SHAPE SAYS WHICH IT IS: a stroke is the way a dot came
// of itself, so a dot that is only carried has a stroke of no length whatever its brush.
// These hold who says a brush, what a dot then says, and how a dot's brush goes in a page turn.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { bookOf, change, riverBetween, createStrokes } from '../src/index.js';
import { readInNode } from '../../../playground/demos/book/read.js';
import { readBook } from '../src/said.js';
import { paced } from './by-hand.mjs';
import { heldIn } from './shared.mjs';

const RATE = 120,
  written = await readInNode();
// The book, with some of it said otherwise: "say" is given a copy of the book as written.
// (THE BOOK, SAYING NO BRUSH ANYWHERE, and then whatever a test has it say: these hold the rule,
// and not what the book happens to say today. What the book itself says is held at the end.)
const noBrushSaid = said => {
  delete said.brush;
  for (const scene of said.scenes) delete scene.brush;
  for (const entity of Object.values(said.entities)) {
    delete entity.brush;
    for (const form of Object.values(entity.forms)) {
      delete form.brush;
      for (const arrow of form.arrows || []) delete arrow.brush;
    }
  }
  return said;
};
const bookWith = (say = () => {}) => {
  const said = noBrushSaid(structuredClone(written.book));
  say(said);
  return bookOf({ ...written, book: said }, { rate: RATE, budget: 12000 });
};
// The brush, in seconds, of each shape a page holds: by its entity and its shape's name.
const brushesOn = (book, page) => {
  const out = {};
  for (const held of heldIn(book.picture(page - 1))) out[held.shape] = held.made.brush;
  return out;
};
// The rows of an entity in a picture, and of a kind in a change.
const rowsOf = (picture, pick) => {
  const rows = [];
  for (const held of heldIn(picture))
    if (pick(held)) for (let i = 0; i < held.points; i++) rows.push(held.first + i);
  return rows;
};
const near = (a, b, by, what) =>
  assert.ok(Math.abs(a - b) <= by, what + ': ' + a + ' and ' + b);

test('a brush is said in seconds, 0 or more: on the book, a scene, an entity, a form, or one arrow; anything else is refused by name', () => {
  const said = (where, brush) => {
    const book = structuredClone(written.book);
    where(book, brush);
    return () => readBook(book, written.paintingNamed);
  };
  const places = {
    book: (b, v) => (b.brush = v),
    scene: (b, v) => (b.scenes[3].brush = v),
    entity: (b, v) => (b.entities.river.brush = v),
    form: (b, v) => (b.entities.river.forms.land_river.brush = v),
    arrow: (b, v) => (b.entities.river.forms.land_river.arrows[0].brush = v)
  };
  for (const name in places) {
    assert.doesNotThrow(said(places[name], 0.3), name);
    assert.doesNotThrow(said(places[name], 0), name + ', none');
    assert.throws(said(places[name], -1), /brush/, name + ', less than none');
    assert.throws(said(places[name], 'long'), /brush/, name + ', not a number');
  }
});

test('every shape has the brush nearest said, a tenth of a second if none: paint on a line, and what is carried alike', () => {
  const page4 = book => {
      const b = brushesOn(book, 4);
      return [b['river~1'], b['meadow~1'], b['hill_far~1']];
    },
    boat = book => brushesOn(book, 5).boat;
  // (nothing said)
  let book = bookWith();
  assert.deepEqual([...page4(book), boat(book)], [0.1, 0.1, 0.1, 0.1]);
  // (the book says 0.3: for everything. What is carried is no more drawn out for that: below)
  book = bookWith(b => (b.brush = 0.3));
  assert.deepEqual([...page4(book), boat(book)], [0.3, 0.3, 0.3, 0.3]);
  // (scene 4 says 0.3, and the river's form says 1.5: a form is nearer than a scene)
  book = bookWith(b => {
    b.scenes[3].brush = 0.3;
    b.entities.river.forms.land_river.brush = 1.5;
  });
  assert.deepEqual([...page4(book), boat(book)], [1.5, 0.3, 0.3, 0.1]);
  // (the book says 0.3, and the hills' form says 0: a zero that is said beats a brush above it)
  book = bookWith(b => {
    b.brush = 0.3;
    b.entities.hill_far.forms.hill_hill.brush = 0;
  });
  assert.deepEqual([...page4(book), boat(book)], [0.3, 0.3, 0, 0.3]);
  // (the boat's own form says 0.4)
  book = bookWith(b => (b.entities.boat.forms.v068.brush = 0.4));
  assert.deepEqual([...page4(book), boat(book)], [0.1, 0.1, 0.1, 0.4]);
  // (an arrow's own is nearest of all)
  book = bookWith(b => {
    b.entities.river.forms.land_river.brush = 1.5;
    b.entities.river.forms.land_river.arrows[0].brush = 0.7;
  });
  assert.equal(page4(book)[0], 0.7);
});

test('on the real book, saying no brush: every kind of shape has a tenth of a second, whether its dots move of themselves or are carried', () => {
  const book = bookWith(),
    of = (page, shape) => brushesOn(book, page)[shape];
  // (their own: a line; to and fro; a short run of its own; the slide along the brush)
  assert.equal(of(4, 'river~1'), 0.1);
  assert.equal(of(4, 'hill_far~1'), 0.1);
  assert.equal(of(8, 'fireflies'), 0.1);
  assert.equal(of(1, 'ground'), 0.1);
  assert.equal(of(1, 'maple_left'), 0.1, 'the maple slides along its brush, and sways');
  // (the clouds go round by their dots' own run. The book itself says a brush of none for them)
  assert.equal(of(9, 'clouds'), 0.1);
  // (carried: what a line does not reach; a thing that rocks; wings; a tree that sways)
  assert.equal(of(4, 'river'), 0.1);
  assert.equal(of(7, 'boat'), 0.1);
  assert.equal(of(7, 'her'), 0.1);
  assert.equal(of(4, 'tree_near'), 0.1);
});

test('a dot says its brush, in ticks, as it says how long it has left: every row of a shape says its shape\'s; a row with no dot says none', () => {
  // (the river's line says its own brush: what its line does not reach has not that one)
  const book = bookWith(b => (b.entities.river.forms.land_river.arrows[0].brush = 1.5)),
    picture = book.picture(3),
    d = picture.at(137);
  const river = rowsOf(picture, held => held.shape === 'river~1'),
    meadow = rowsOf(picture, held => held.shape === 'meadow~1'),
    still = rowsOf(picture, held => held.shape === 'river');
  assert.ok(river.length > 400 && meadow.length > 100 && still.length > 5);
  for (const row of river) if (d.id[row] >= 0) near(d.brush[row], 1.5 * RATE, 1e-4, 'the river');
  for (const row of meadow) if (d.id[row] >= 0) near(d.brush[row], 0.1 * RATE, 1e-4, 'meadow');
  for (const row of still) if (d.id[row] >= 0) near(d.brush[row], 0.1 * RATE, 1e-4, 'still');
});

// A PAGE TURN, made as the tests make one (the-book.mjs): a window of 600 ticks, tapped at tick 0,
// its river by chance 7, paced so that its dots set out at their own times; and a travelling
// dot's brush a tenth of a second (12 ticks).
const T = 12,
  turnOf = (book, from, to) =>
    change(
      book.picture(from - 1),
      book.picture(to - 1),
      {
        ...{ ticks: 600, brush: T, paces: paced },
        river: (free, places) => riverBetween(free, places, 7)
      },
      0
    );
const toward = (a, b, by) => (a < b ? Math.min(b, a + by) : Math.max(b, a - by));
// (the boat saying a brush of none: so that paint that leaves it sets out with none, and what
// its brush then does can be seen)
const noBoatBrush = b => (b.entities.boat.brush = 0);

test('in a page turn, the same thing, or its next picture, has the brush of its two ends', () => {
  const book = bookWith(),
    turn = turnOf(book, 5, 6),
    boat = rowsOf(book.picture(4), held => held.entity === 'boat').filter(
      row => turn.kindOf(row) === 'turned'
    );
  assert.equal(boat.length, 3475);
  for (const tick of [150, 300, 450]) {
    const d = turn.at(tick);
    for (const row of boat) assert.equal(d.brush[row], T, 'tick ' + tick);
  }
});

test('in a page turn, paint that leaves a thing is drawn out from where it left: its brush goes toward the turn\'s by a tick a tick, and toward its new place\'s once it lands', () => {
  const book = bookWith(noBoatBrush),
    from = book.picture(10),
    turn = turnOf(book, 11, 12),
    { wait, takes, rests, toRow } = turn.made,
    boat = rowsOf(from, held => held.entity === 'boat'),
    became = boat.filter(row => turn.kindOf(row) === 'became'),
    goes = boat.filter(row => turn.kindOf(row) === 'goes');
  assert.deepEqual([became.length, goes.length], [2746, 730]);
  // (looked at where some dot has just set out, where one is well on its way, and where one has
  // just landed: by when the middle one of them does each)
  const middle = list => [...list].sort((a, b) => a - b)[list.length >> 1],
    sets = middle(became.map(row => wait[row] + rests[row])),
    lands = middle(became.map(row => wait[row] + takes[row] - rests[row]));
  let growing = 0,
    full = 0,
    landed = 0;
  for (const tick of [sets + 4, Math.round((sets + lands) / 2), lands + 4, 590]) {
    const d = turn.at(tick),
      q = book.picture(11).at(tick);
    for (const row of goes) assert.equal(d.brush[row], 0, 'what only goes has what it had');
    for (const row of became) {
      // (it sets out, and lands, once it has rested where it was and before it rests where it is)
      const sets = wait[row] + rests[row],
        lands = wait[row] + takes[row] - rests[row],
        atLanding = toward(0, T, lands - sets),
        is =
          tick < sets
            ? 0
            : tick < lands
              ? toward(0, T, tick - sets)
              : toward(atLanding, q.brush[toRow[row]], tick - lands);
      near(d.brush[row], is, 1e-3, 'row ' + row + ' at tick ' + tick);
      if (tick >= sets && tick < lands) (is < T ? growing++ : full++);
      if (tick >= lands) landed++;
    }
  }
  assert.ok(growing > 0 && full > 1000 && landed > 0, [growing, full, landed].join(' '));
});

test('after every dot has arrived, a dot that landed last still lets its stroke go by a tick a tick, and not at once', () => {
  // (the book saying a brush of none: so that every place a dot lands at has none, and a
  // stroke let go there can be seen)
  const book = bookWith(b => (b.brush = 0)),
    turn = turnOf(book, 11, 12),
    { wait, takes, rests, toRow } = turn.made,
    over = turn.began + turn.lasts,
    became = rowsOf(book.picture(10), held => held.entity === 'boat').filter(
      row => turn.kindOf(row) === 'became'
    );
  const tick = over + 3,
    d = turn.at(tick),
    q = book.picture(11).at(tick);
  let looked = 0;
  for (const row of became) {
    const sets = wait[row] + rests[row],
      lands = wait[row] + takes[row] - rests[row],
      is = toward(toward(0, T, lands - sets), q.brush[toRow[row]], tick - lands);
    near(d.brush[row], is, 1e-3, 'row ' + row);
    if (is > q.brush[toRow[row]]) looked++;
  }
  assert.ok(looked > 0, 'dots still letting their stroke go after the window: ' + looked);
});

// ---------------------------------------------------------------
// THE STROKES. A stroke is the way a dot came over its own brush, and no farther back.

// Where each of some rows was at a tick, and which dot it held: copied, since a thing's rows are
// its own and are written over at the next asking.
const whereAt = (thing, tick, rows) => {
  const d = thing.at(tick);
  return rows.map(row => ({ x: d.x[row], y: d.y[row], id: d.id[row] }));
};
// The first and the last place of a row's stroke.
const endsOf = (s, row) => {
  const o = row * s.places * 2,
    last = o + (s.places - 1) * 2;
  return { first: [s.path[o], s.path[o + 1]], last: [s.path[last], s.path[last + 1]] };
};

test('what is carried is drawn as a dot, however it is carried: in a page turn every place of the boat\'s stroke is where it is, and its stroke is no length', () => {
  const book = bookWith(),
    turn = turnOf(book, 5, 6),
    boat = rowsOf(book.picture(4), held => held.entity === 'boat').filter(
      row => turn.kindOf(row) === 'turned'
    ),
    strokes = createStrokes({ tail: T });
  let moved = 0;
  for (const tick of [150, 300, 450]) {
    const before = whereAt(turn, tick - T, boat),
      s = strokes.at(turn, tick);
    boat.forEach((row, k) => {
      for (let j = 0; j < s.places; j++) {
        assert.equal(s.path[(row * s.places + j) * 2], s.now.x[row]);
        assert.equal(s.path[(row * s.places + j) * 2 + 1], s.now.y[row]);
      }
      assert.equal(s.long[row], 0);
      if (Math.hypot(s.now.x[row] - before[k].x, s.now.y[row] - before[k].y) > 1e-3) moved++;
    });
  }
  // (and it is not that the boat stood still: it was being carried all the while)
  assert.ok(moved > 3000, 'rows that had moved over a stroke\'s length: ' + moved);
});

test('a brush is a time: a stroke begins where its dot was that long ago, by its own brush and not by the longest', () => {
  // (the hills' paint says a fifth of a second, the river's a whole one: so a second is kept)
  const book = bookWith(b => {
      b.entities.hill_far.forms.hill_hill.brush = 0.2;
      b.entities.river.forms.land_river.arrows[0].brush = 1;
    }),
    picture = book.picture(3),
    hill = rowsOf(picture, held => held.shape === 'hill_far~1'),
    river = rowsOf(picture, held => held.shape === 'river~1');
  assert.equal(book.brushMost, 1);
  assert.deepEqual([hill.length, river.length], [55, 524]);
  for (const tick of [480, 960]) {
    const strokes = createStrokes({ tail: 1 * RATE }),
      hillWas = whereAt(picture, tick - 0.2 * RATE, hill),
      riverWas = whereAt(picture, tick - 1 * RATE, river),
      s = strokes.at(picture, tick);
    let looked = 0;
    const begins = (rows, was, what) =>
      rows.forEach((row, k) => {
        const { first, last } = endsOf(s, row);
        assert.equal(last[0], s.now.x[row]);
        assert.equal(last[1], s.now.y[row]);
        // (a dot that is the same dot as it was then: one given again since is another test)
        if (s.now.id[row] < 0 || was[k].id !== s.now.id[row]) return;
        near(first[0], was[k].x, 1e-6, what + ' at tick ' + tick + ', across');
        near(first[1], was[k].y, 1e-6, what + ' at tick ' + tick + ', down');
        looked++;
      });
    begins(hill, hillWas, 'the hill, a fifth of a second ago');
    begins(river, riverWas, 'the river, a second ago');
    assert.ok(looked > 300, 'strokes looked at: ' + looked);
  }
});

test('paint that leaves a thing is drawn out from where it left: its stroke begins where it was its own brush ago, and never before it set out', () => {
  const book = bookWith(noBoatBrush),
    turn = turnOf(book, 11, 12),
    { wait, takes, rests } = turn.made,
    became = rowsOf(book.picture(10), held => held.entity === 'boat').filter(
      row => turn.kindOf(row) === 'became'
    ),
    middle = list => [...list].sort((a, b) => a - b)[list.length >> 1],
    sets = middle(became.map(row => wait[row] + rests[row])),
    lands = middle(became.map(row => wait[row] + takes[row] - rests[row]));
  let growing = 0,
    full = 0;
  for (const tick of [sets + 4, Math.round((sets + lands) / 2)]) {
    // THE OUTSIDE CHECK: a dot's own way is its own steps, one tick after another. At each tick
    // back, how far it went of itself in that tick is where it is then, less where it was a
    // tick before with all that carries it held. Added up over its reach, and taken from where
    // it is now, that is where its stroke must begin. (The boat rocks as its paint leaves it:
    // that carries a dot, and is not in its way.)
    const one = new Float32Array(turn.n).fill(1),
      gone = became.map(() => [[0, 0]]),
      names = [];
    for (let back = 0; back < T; back++) {
      const d = turn.at(tick - back),
        here = became.map(row => [d.x[row], d.y[row]]);
      names.push(became.map(row => d.id[row]));
      const was = turn.was(tick - back, one);
      became.forEach((row, k) => {
        const [x, y] = gone[k][back];
        gone[k].push([x + here[k][0] - was.x[row], y + here[k][1] - was.y[row]]);
      });
    }
    const s = createStrokes({ tail: T }).at(turn, tick);
    became.forEach((row, k) => {
      const reach = s.now.brush[row];
      if (reach !== Math.round(reach) || s.now.id[row] < 0) return;
      if (names.slice(0, reach).some(then => then[k] !== s.now.id[row])) return;
      const { first } = endsOf(s, row),
        // (within a fiftieth of how long its stroke is: a step is told with what carries it
        // held at that step's tick, and the stroke with it held now)
        by = 1e-6 + 0.02 * s.long[row];
      near(first[0], s.now.x[row] - gone[k][reach][0], by, 'row ' + row + ' at tick ' + tick);
      near(first[1], s.now.y[row] - gone[k][reach][1], by, 'row ' + row + ' at tick ' + tick);
      if (reach > 0 && reach < T) growing++;
      if (reach === T) full++;
    });
  }
  assert.ok(growing > 0 && full > 500, 'growing ' + growing + ', at full reach ' + full);
});

// ---------------------------------------------------------------
// WHAT A READER WHO DID NOT BUILD IT FOUND (Astra, 25 November). Each of these said no first.
import { createShow } from '../src/index.js';
import { made, row } from './by-hand.mjs';

test('a turn tapped while another is going: a dot that has not yet set out has the brush the turn it is leaving gives it now, not the one it had at the tap', () => {
  const book = bookWith(),
    show = createShow(book, { page: 10, chance: 7 }),
    first = show.tap(11, 0).change,
    next = show.tap(3, 200).change,
    brushes = Float32Array.from(first.at(240).brush),
    now = next.at(240);
  let waiting = 0;
  for (let i = 0; i < next.n; i++) {
    const sets = 200 + next.made.wait[i] + next.made.rests[i];
    if (next.kindOf(i) !== 'became' || 240 >= sets) continue;
    assert.equal(now.brush[i], brushes[next.fromRow[i]], 'row ' + i);
    waiting++;
  }
  assert.ok(waiting > 400, 'dots still waiting to set out: ' + waiting);
});

test('how long a stroke is, turned while a turn is going, is heard by that turn: its travelling paint has the new brush', () => {
  const book = bookWith(),
    show = createShow(book, { page: 10, chance: 7, stroke: 0.1 }),
    turn = show.tap(11, 0).change,
    told = createShow(book, { page: 10, chance: 7, stroke: 1.5 }).tap(11, 0).change;
  show.set('stroke', 1.5);
  const is = Float32Array.from(told.at(300).brush),
    now = turn.at(300);
  let travelling = 0;
  for (let i = 0; i < turn.n; i++) {
    assert.equal(now.brush[i], is[i], 'row ' + i);
    if (turn.kindOf(i) === 'became' && is[i] > 100) travelling++;
  }
  assert.ok(travelling > 1000, 'travelling dots with the longer brush: ' + travelling);
});

test('a dot given again at a place where a travelling dot landed has that place\'s brush: it does not take up the stroke the other was letting go', () => {
  const book = bookWith(),
    turn = createShow(book, { page: 10, chance: 7, stroke: 1.5 }).tap(3, 0).change,
    { idB } = turn.made;
  let others = 0;
  for (const tick of [610, 630, 660]) {
    const q = turn.to.at(tick),
      place = { id: Int32Array.from(q.id), brush: Float32Array.from(q.brush) },
      now = turn.at(tick);
    for (let i = 0; i < turn.n; i++) {
      const b = turn.toRow[i];
      if (turn.kindOf(i) !== 'became' || b < 0 || place.id[b] === idB[b]) continue;
      assert.equal(now.brush[i], place.brush[b], 'row ' + i + ' at tick ' + tick);
      others++;
    }
  }
  assert.ok(others > 0, 'places that hold another dot than the one that landed: ' + others);
});

test('a show keeps at least as far back as the longest brush: a very short one is not rounded away', () => {
  let kept = null;
  const book = bookWith(b => (b.brush = 0.004)),
    s = createShow(book, {
      ...{ page: 3, stroke: 0 },
      strokes: told => (kept = createStrokes(told))
    }).at(1000);
  assert.ok(kept.tail >= 0.004 * RATE, 'ticks kept: ' + kept.tail);
  assert.ok(Math.max(...s.long) > 0, 'and its paint is still drawn out');
});

test('a row that holds no dot says no brush: on a page where places are empty between one dot and the next', () => {
  const picture = bookWith().picture(10);
  let none = 0;
  for (const tick of [900, 1000, 1100]) {
    const d = picture.at(tick);
    for (let i = 0; i < picture.n; i++)
      if (d.id[i] < 0) {
        assert.equal(d.brush[i], 0);
        none++;
      }
  }
  assert.ok(none > 0, 'rows with no dot: ' + none);
});

test('the book says a longer brush for its water, and for nothing else: the river and the three waves, three tenths of a second', () => {
  // Craig, 25 November: "Can we increase the length of stroke for the river?" "and the water?"
  // "all water".
  const book = bookOf(written, { rate: RATE, budget: 12000 }),
    water = ['river', 'wave_far', 'wave_mid', 'wave_near'];
  for (const [name, entity] of Object.entries(written.book.entities))
    assert.equal(entity.brush, water.includes(name) ? 0.3 : undefined, name);
  assert.equal(brushesOn(book, 4)['river~1'], 0.3);
  assert.equal(brushesOn(book, 4)['hill_far~1'], 0.1, 'a hill is as it was');
  // (what of the river no line reaches has it too: it is the river's)
  assert.equal(brushesOn(book, 4).river, 0.3);
  assert.equal(brushesOn(book, 9)['wave_near~1'], 0.3);
  assert.equal(brushesOn(book, 9).clouds, 0, 'the clouds say none, on their form');
  assert.equal(book.brushMost, 0.3);
});

