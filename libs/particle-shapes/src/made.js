/* ============================================================
   WHAT A THING IS MADE OF: the one list

   What is worked out ONCE (a scene made, dots paired at a tap) comes to a record: what the thing is MADE OF
   ("made": dots.js). What is worked out AT EVERY TICK reads that record and nothing else: on the processor
   (shape-at.js, held-at.js, picture.js, change-at.js) and on the graphics card (card-scene.js, card-change.js). One
   description, two workers-out. These are the record's names, written once. (Of what a thing says already, the
   card reads too, and that is listed where it is said: a shape's arrow and colours in scene.js, a change's ends
   and whether it was retold in dots.js. And the card tells a thing made of things, a picture and a change apart by
   which name its record has: "things" or "top", and a change by neither: card.js.)

   It is held three ways (test/made.test.mjs). Each thing says exactly these. Worked out again from the record
   alone, each thing's answer is its own. And whoever reads may read through "listed": a name that is not here is
   refused, and not taken for nothing.
   ============================================================ */
const MADE = {
  // A THING MADE OF THINGS (things.js): its children, and the row the first row of each is in (a
  // list, by which child, counted from 0).
  // A LINE (line.js): its two ends as one thing, the tick it set out at, and the places it is
  // drawn toward.
  between: ['ends', 'began', 'asides', 'air', 'whirl'],
  things: ['things', 'firstRow'],
  // A PICTURE (picture.js): its top layer; the row the first place of each holding is in (a list, by
  // which holding, counted from 0); how many ticks make a second; how long a dot takes to come; how
  // far its motions go.
  picture: ['top', 'firstRow', 'rate', 'comes', 'motion', 'by'],
  // ONE HOLDING: one shape of an entity, as the top layer holds it (held.js, "holdings"): its shape, its
  // places as spots, each place's colour and the colour of any spot, its own number, how strong
  // its paint is, where its entity stands, and how much of its line there is along a spot's way
  // (none, if nothing of it runs along a line). "brush": how far back its dots' strokes reach, in
  // seconds.
  holding: [
    ...['id', 'frame', 'shapeId', 'made', 'arrow', 'moves'],
    ...['spots', 'colour', 'colourNumbers', 'seed', 'strong', 'brush', 'arcs']
  ],
  // WHERE A PLACE ON AN ENTITY'S PLANE IS INSIDE IT (painted.js, "placing").
  placing: [
    ...['size', 'wide', 'tall', 'body']
  ],
  // A SHAPE THAT STAYS (painted.js, "what no arrow reaches").
  stays: [
    ...['sum', 'placing', 'painted', 'colours', 'dots'],
    // (THE FORK: and its flows, each dot's own motion in space: flows.js)
    ...['runs', 'slides', 'swings', 'carries', 'flows', 'solid']
  ],
  // A SHAPE WHOSE PAINT RUNS ALONG A LINE; and one that goes to and fro on it (painted.js).
  // (THE FORK: and its flows, as a shape that stays has them)
  runs: [
    ...['sum', 'placing', 'painted', 'colours', 'stream', 'vary', 'long', 'members', 'flows']
  ],
  'to and fro': [
    ...['sum', 'placing', 'painted', 'colours', 'stream', 'vary', 'long', 'yoyo', 'reach', 'flows']
  ],
  // A LIVE THREAD: parametric particles flowing along a live 3D C2 spline through followed actors.
  thread: [
    ...['sum', 'colours', 'targetFrames', 'curve'],
    ...['width', 'speed', 'shimmer', 'loop', 'sparks', 'depthOffset']
  ],
  // A STREAM: a drawn line and the paint that runs along it (painted.js, "drawnOn"): the line,
  // how wide the stream is at each stretch of it, optional along-path size/opacity profiles, and
  // each of its dots with how far along and across it was painted.
  stream: ['line', 'widths', 'sizes', 'opacities', 'dots', 'along', 'across'],
  // A DRAWN LINE (drawn-line.js): how long it is, and its short pieces.
  line: ['length', 'xs', 'ys', 'sideX', 'sideY', 'far'],
  // A CHANGE (change.js).
  change: [
    ...['tap', 'lasts', 'kinds', 'fromRow', 'toRow', 'kind', 'idA', 'idB', 'leftB'],
    // (and, in ticks: the brush of a dot on its way, and the brush each row of the scene left
    // had at the tap)
    ...['wait', 'takes', 'rests', 'asides', 'drift', 'shows', 'ease', 'brush', 'brushAtTap'],
    // (and how the air it goes through pushes a dot aside: its waves, and how far each pushes)
    // (and the whirl that carries its travelling dots round, if one does: its middle, and how
    // far round each dot sweeps)
    ...['air', 'whirl'],
    // (which rows grow out of their own thing, and which are carried apart: change.js)
    ...['grown', 'carry']
  ]
};

// WHAT A THING IS MADE OF, TO BE READ BY ITS LISTED NAMES ONLY. "what": which list. "whose": what
// to call it when a name is refused.
function listed(what, made, whose) {
  const names = MADE[what];
  if (!names) throw new Error('Nothing is listed as made of: ' + what);
  return new Proxy(made, {
    get(of, name) {
      if (typeof name === 'string' && !names.includes(name))
        throw new Error(whose + ' is not made of anything called ' + name);
      return of[name];
    }
  });
}

export { MADE, listed };
