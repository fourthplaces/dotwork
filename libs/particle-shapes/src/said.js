/* ============================================================
   THE FLOOR: WHAT A BOOK MAY SAY

   Craig: "Almost like a little domain-specific language." This is the one place where the book's words are written
   down, and where a book is read. (The design is docs/particle-floor.md.)

   A BOOK IS PLAIN DATA: words and numbers, and paintings by name. Nothing that could not be typed into a form.

     entities    each of the cast and each piece of a place, SAID ONCE, by its name
     cast        the actors, each by its id: { of (or is), and what is its own of how it looks and moves }.
                 An actor is never gone, only off the stage: a scene that holds its id holds that actor.
                 It may say "offstage", how it stands when no scene places it, said as a placing is:
                 every scene that does not place it then holds it there, and it is carried on and off
     evenDots    (the fork) true: every dot of the book is one size, however big its entity is shown; shown
                 bigger, an entity has more dots and no bigger ones (even one whose paint is its own)
     scenes      in order: each places some of the entities. A SCENE IS A STATE OF THE STAGE, and any may
                 be gone to from any other

   ONE MEASURE OF PLACE. Wherever a book says where, how far or how fast, it is A SHARE OF THE WIDTH OF WHATEVER
   HOLDS THE THING, FROM ITS MIDDLE: across, down and deep alike. A thing in a scene: of the scene's width. A child
   in its parent: of the parent's width. A spot or a line in a painting, and a length or a speed inside a thing:
   of the thing's own width (a speed is so much of it a second). So half a width to the left is -0.5, whatever it
   is the left of. (Craig: "It just needs to be consistent.")

   AN ENTITY ("Instead of a thing, let's call it an entity"): who it is, and what makes it look like itself.

     label       a name for people: it may be said, and nothing is done with it
     density     how present it is (2 if not said)
     varies      from 0 to 1: how much the things that are one of it differ from one another, each by its own
                 chance: how fast each swings and spins, and where in its round it begins. Craig, of a flock:
                 "they all behave the same way ... doesn't seem like it's a good experience."
     dots        ITS OWN DOT COUNT: how many dots it has on a full page, in every form of it, whatever the
                 rest of its scene holds; and it is never thinned. A smaller page holds the same share of
                 them as of everything. Craig: "Each item should get its own dot count ... If a tree needs
                 10k dots, we give it 10k dots." (Not said: as many as its density and its size come to.)
     paint       its paint is its own: { size, as }. "size" is the size it is itself at: its paint is counted
                 there, so it is the same dots whatever size it is shown, and is never thinned. "as": the form
                 whose amount of paint it has in all of them.
     (ITS OWN SIZE is the size its paint is counted at. "paint" may say it. Not said, it is the size its book
     first shows it at. No length or speed inside a thing goes by it: those are shares of its width.)
     forms       the ways it looks, each by its name: see below. It must have one. (The plan's word:
                 "one picture of a thing, ready to play".)

   A FORM of an entity: one painting of it, and how that painting moves.

     painting    which painting, by its name; OR, IN THIS FORK, SAID IN WORDS: { shape: 'torus knot', ... }
                 (described.js lists the shapes and what each may say).
                 A painting is its dots: { picture, width, height, painted, palette,
                 x, y, c }, and if it has them: "a", the way the brush went under each dot (an angle; 255 where the
                 paint is flat); "parts", the names of its parts, and "p", which part each dot is of
     only        the name of one of its painting's parts: the form is that part alone
     density     how present this form is, if not as its entity says
     body        WHAT IT IS IN DEPTH: { shape }, with what that shape says. Not said, it is flat, as it was
                 painted (and each dot as deep as its painting says, if its painting says: "z").
                   'hill'   its middle is nearer than its sides, by "rise", a share of its width
                   'disc'   it is thick in the middle: "size" and "thick", both shares of its width. A
                            galaxy's heart.
                   'ball'   its painting is wrapped round a ball as wide as the thing, its middle the
                            nearest of it and its two sides meeting at the back.
                 Dots, and never a surface: nothing is hidden behind it. Craig: "a 3D sphere feels
                 important." "No solid paint. Only dots."
     spin        it goes on round, and does not come back: { duration: how many seconds a round takes; and, if
                 wanted, phase, reverse: true for the other way, and axis: the line it goes round, through
                 its middle (its own upright, if not said: see "turn") }. All of it goes, and all it holds.
     swing       it swings to and fro: { about: [across, down] in the painting, from its middle; angle; duration; and, if
                 wanted, phase and lag }. With "part", the name of one of the painting's parts, only that part
                 turns. Several may be given, as a list: a bird's two wings, each about its own shoulder.
                 A swing of the whole thing may say "axis": the line it swings about, through that place (in
                 the plane of its painting, if not said: see "turn"). A door on its hinge.
                 THE FORK: A SWING THAT IS WHAT A BODY DOES (standing.js). "power": its beat has a slow
                 stroke and a quick one (0: even; toward 1, more uneven; less than 0, the other way round).
                 Of the whole thing, "rides": it rides water, rocked as steep as the waves are and lifted
                 as high, so far (a share of its width); and "heavy": it has weight, and answers the
                 waves late (how long it rocks once by itself, in rounds of the swing); "sits": how far
                 along the water it is, in lengths of the chief wave (flows.js, "swell"). Of a part,
                 "answers": the whole thing is carried up and down in step with that part, so far (a share
                 of its width).
                 THE FORK: A PART WITH BONES (shape-at.js, "BONES"). A part that swings is one stiff
                 plate. With "joints" it is a limb: a list of up to two more places along it, from the
                 one it turns about outward (a wing: its shoulder, then its elbow, its wrist), each
                 { about; angle: how far it bends there, each way; set: the middle of its bending, from
                 how it was painted; late: how far behind the first it is, in rounds; soft: how long
                 the bend is along the limb, a share of the thing's width }. Each dot bends by where it
                 lies along the limb. "set", of the swing itself: the middle of its swing, from how it
                 was painted. "hinge": [across, down], and it does not turn on its painting: it swings
                 about that line through its place, out of the painting and back (a wing seen from the
                 side), and so do its joints.
     still       true: what would swing is held at rest
     flows       THE FORK: EACH DOT'S OWN MOTION IN SPACE, a list (flows.js says each kind and its words):
                 orbit, torus, wander, wave, twist, pulse. A galaxy whose heart goes round faster than its rim.
     solid       THE FORK: true: the half of it that is turned away from us is not seen (a ball of dots is seen
                 through, and the far side of the earth would show through the near; on the card only)
     stroke      from 0 to 1: its still dots slide along the way the brush went, a little, to and fro. Craig: "we
                 should be having those dots follow a little path instead of just kind of like floating around.
                 Otherwise, it doesn't look like brush strokes."
     runs        each dot runs a short arrow of its own: { by: [across, down], speed }. A very short run makes a
                 star come and go; a long slow one makes a speck rise. Its run goes through where it was
                 painted, and each dot begins anywhere along it. With "round: true" the run is a stretch about
                 the thing's middle and every dot begins where it was painted: THE WHOLE THING GOES ROUND, and
                 what leaves one end of the stretch comes in at the other. The clouds.
     arrows      ARROWS DRAWN ON THE PAINTING. Craig: "I want the particles to move on the wave ... swirly arrows
                 with particles going in the direction." A list, each:
                   path     the drawn line, [[across, down], ...] in the painting, from its middle; or
                   swirl    in its place, a spiral: { at, size, turns, inward }
                   speed    how fast its paint runs; less than 0, and it runs the other way
                   reach    the dots within this of the line run along it (a share of the painting's width; all
                            of them if not said). A dot belongs to the nearest arrow that reaches it; one that
                            none reaches stays where it is.
                   run      a share of the line: a dot runs so far and then starts again as another dot of the
                            painting, taken by chance, where that one was painted
                   vary     from 0 to 1: each dot runs a little faster or slower, and drifts a little, by its own
                            measure. Craig: "make particles following a path to be a bit variable as it moves."
                   strung   a share of the line: a thing that travels whole is drawn out along its path. Craig, of
                            a falling leaf: "They should be following a path ... It's kind of coming out like a
                            blob."
                   returns  true: the flow goes one way and then comes back, about where it was painted, in so
                   duration many seconds each way. Craig: "would be good to be able to reverse flow. Maybe
                            something like a yoyo effect."

   A SCENE: which entities it holds, and where each is.

     name        its name, to go to it by (its number, if it says none)
     after       the name of another scene: this one is that one, with what is said here laid over it. A
                 thing held there by the same id says only what is otherwise here; said as null, it is
                 no longer held. (Its own, and not taken from the other: name, change.)
                 (A SCENE HAS NO WORDS OF THE STORY, AND IS NO PAGE. "line" and "page" were said here once, for
                 people, and nothing was done with them. The story's words are the story's, beside the book:
                 the-gull-story.json, read by the glue. Ledger 11.66.)
     wide        how wide the scene is, as a share of the page's width (1 if not said)
     change      THE MANNER OF THE MOVE TO THIS SCENE, said in one place. A manner the book has named
                 ("changes", of the book), by its name; or its words outright; any of:
                   duration  how long it takes, in seconds: the whole of the change to it. The record: "The
                             scene says how long its change takes ... One for the whole change. Plain seconds."
                   river     which kind of river its paint goes by, by its name (river-kinds.js)
                   shows     how much of a dot that flies to another thing is seen on its way (1: all of it)
                   keeps     how closely a dot keeps to its river (0: straight to its place)
                   drift     how far a dot that is not used drifts off as it fades, and from how far a
                             new one blows in: a share of the page's width (0: each fades where it is)
                   ease      each dot's ease: a name, four numbers, or the forces that carry it
                             ({ lifts, settles }: ease.js)
                   paces     when each dot sets out, and how long it takes (change.js)
                   air       how the air its paint goes through is stirred: { stirs, eddies, turns }
                             (change.js; "turns" in seconds)
                   whirl     where it goes by a whirl ("river": whirl): { turns }, how many times
                             round a dot goes (turn.js)
                   onward    how far a dot that was going somewhere goes on that way before it is
                             turned onto its way: a share of the page's width (0: not at all)
                 THE NEAREST SAID HOLDS, word by word: the book's own "change", for every scene; over
                 that, what whoever shows the book is told, by a hand on a knob; over that the scene's;
                 and over that, what is said with the tap itself (show.js). Where nobody says, a
                 plain turn (turn.js). Craig: "everything is addressable".
     holds       each thing it holds, by a name of its own in this scene, with how it is placed there. Held by
                 the same name in the next scene, it is the same thing, and its dots are carried across the
                 turn; by another name, it is another thing.
                   of        the entity it is one of. Not said, its name is its entity's. A scene may hold
                             an entity more than once, by as many names: each has its own dots and chance.
                   as        which form of itself it is shown as (the first, if not said)
                   at        where its middle is, [across, down], from the scene's middle ([0, 0] if not said)
                   size      how large it is: 1 fills the scene's width (1 if not said)
                   depth     how far back it is: 0 is the middle of the scene, more is farther
                   turn      IT IS TURNED IN SPACE: { axis, angle }, or a list of them, the first said first.
                             Each turns it so far (a whole round is 6.28...) about a line through its middle:
                             "across", "upright" or "depth", or any line, as three numbers. About "across",
                             its top leans away (less than none) or toward us; about "upright", it swings
                             round like a door; about "depth", it turns in the plane of its painting. Craig:
                             "3D this time." "Like a 3D rotation."
                   stretch   [across, down, deep]: how much more or less it is along each of its own three
                             ways, before it is turned (1: as it is). GROUND is a painting leaned back and
                             stretched down its own length: it then covers the page as it did upright, and its
                             top is far off. Craig, of the river: "it needs to flow from a Z index."
                   swing     its own swing here, said as a form says one: it holds over its form's
                   spin      its own spin here, likewise
                   still     true or false: whether what would swing is held at rest here, whatever its form says
                   faces     'left' or 'right': which way it faces. Its form is taken to face right.
                   on        the entity it stands on: it is given that one's depth under its foot, and is a
                             little nearer; and it is painted after it, wherever on it it stands
                   under     the entity it makes way for: it is painted before that one, and so behind it
                             where that one's paint is; and it is not moved by that. Craig: "Hills part for
                             river."
                   effects   ITS OWN MOTIONS HERE, a list. Each: { move: [across, down, and deep if wanted], how
                             far it goes from end to end, about where it stands; duration: how many seconds
                             that takes, one way; returns: true, it comes back as it went }. It goes for ever,
                             gently at each end. The whole of it is carried: the thing was told, and its dots
                             ride along.
                   children  THE THINGS IT HOLDS, each by its name, placed as any is; but in shares of THIS
                             one's width, from this one's middle; and it stands on this one. A CHILD RIDES ITS
                             PARENT: what moves the parent moves the child as far, and the child's own motions
                             are laid on top.
                             Craig: "you add an object, a child ... parents can have effects, children can have
                             effects." A name is held once in a scene, wherever in the tree.

   WHICH DOT IS THE SAME DOT IS SAID HERE, and not worked out: a dot is its entity, the form of it, and its place
   in that form. So an entity shown as the same form of itself on two pages has the same dots, wherever it
   is and however big. (Craig: "Literally same hill. Same dot.") ONE THING MORE DECIDES IT: dots that come and
   go by how their entity is placed (paint on a line that lies more or less steeply; a thing carried sideways
   at another size) live other lives when it is placed otherwise, and are then other dots: held.js, "lifeOf".

   EVERY WORD IS KEPT, OR REFUSED, OR SAID TO BE WAITING. A word that is in no list is refused by name, with where
   it was said: a slip would otherwise be a setting that silently does nothing. And SOME WORDS THE ENGINE DOES NOT
   YET KEEP (WAITING, below): each is a promise in the record that is not yet made. Such a word may be said, since
   the book means it; nothing is done with it; and the book, read, says every place one was said ("waiting"). So
   none is passed over without a word.
   ============================================================ */
import { PAGE } from './page.js';
import { NOT_SAID, toldOver } from './told.js';
import { wayOf } from './standing.js';
import { seedOf, chanceOf } from './chance.js';
import { RIVERS, OTHER_WAYS, ANY_RIVER } from './river-kinds.js';
import { described } from './described.js';
import { FLOWS, flowKept } from './flows.js';

// EVERY WORD, and what each is when it is not said. NOT SAID IS ONE THING (told.js): a word that
// need not be said is then not so. (A form not said to be still is not; one that says no stroke
// has none; an arrow that says no reach reaches all of its painting.) A number here is what
// is settled: how much of a thing there is when the book does not say, which may be none.
// A WORD THAT CAN BE MANY, NOT SAID, IS A LIST OF NONE; and one said alone is a list of one.
const listOf = said => (said === NOT_SAID ? [] : [].concat(said));
const SAYS = {
  book: {
    ...{ title: NOT_SAID, brush: NOT_SAID, entities: NOT_SAID, cast: NOT_SAID, scenes: NOT_SAID },
    ...{ changes: NOT_SAID, change: NOT_SAID, evenDots: NOT_SAID }
  },
  entity: {
    ...{ label: NOT_SAID, density: 2, dots: NOT_SAID, paint: NOT_SAID, forms: NOT_SAID },
    ...{ brush: NOT_SAID, arc: NOT_SAID, loose: NOT_SAID, varies: 0 }
  },
  form: {
    ...{ painting: NOT_SAID, thread: NOT_SAID, only: NOT_SAID, density: NOT_SAID, body: NOT_SAID, spin: NOT_SAID },
    ...{ swing: NOT_SAID, still: NOT_SAID, stroke: 0 },
    ...{ runs: NOT_SAID, arrows: NOT_SAID },
    // (THE FORK: each dot's own motion in space, flows.js; and declarative palette overrides)
    ...{ brush: NOT_SAID, flows: NOT_SAID, solid: NOT_SAID, palette: NOT_SAID }
  },
  thread: {
    ...{ palette: NOT_SAID, width: 0.0022, speed: 0.016, shimmer: 0.55, loop: true },
    ...{ sparks: false, sparkCount: 28, dotMin: 0.08, dotMax: 0.15, alphaMin: 0.46, alphaMax: 0.96 }
  },
  curve: { kind: 'cubic', loops: 0, loopSize: 0.04, loopGap: 0.10, minRadius: 0.048, seed: 1 },
  scene: {
    ...{ wide: 1, holds: NOT_SAID },
    ...{ brush: NOT_SAID, change: NOT_SAID, name: NOT_SAID, after: NOT_SAID }
  },
  change: {
    ...{ duration: NOT_SAID, river: NOT_SAID, shows: NOT_SAID },
    ...{ keeps: NOT_SAID, ease: NOT_SAID, paces: NOT_SAID, drift: NOT_SAID, air: NOT_SAID },
    ...{ whirl: NOT_SAID, onward: NOT_SAID, apart: NOT_SAID, byEntity: NOT_SAID }
  },
  placing: {
    ...{ of: NOT_SAID, is: NOT_SAID, as: NOT_SAID, at: [0, 0], size: 1, depth: 0, alpha: 1 },
    ...{ turn: NOT_SAID, stretch: NOT_SAID },
    ...{ faces: NOT_SAID, on: NOT_SAID, under: NOT_SAID },
    ...{ paintFrom: NOT_SAID, through: NOT_SAID },
    ...{ effects: NOT_SAID, children: NOT_SAID },
    ...{ follows: NOT_SAID, curve: NOT_SAID },
    // (and anything its form says of how it looks and moves, said for it here: LOOKS, below)
    ...{ swing: NOT_SAID, still: NOT_SAID, spin: NOT_SAID, stroke: NOT_SAID },
    ...{ runs: NOT_SAID, arrows: NOT_SAID, body: NOT_SAID },
    ...{ density: NOT_SAID, brush: NOT_SAID, dots: NOT_SAID, flows: NOT_SAID },
    ...{ solid: NOT_SAID, palette: NOT_SAID }
  },
  effect: { move: NOT_SAID, duration: NOT_SAID, returns: NOT_SAID },
  turn: { axis: NOT_SAID, angle: NOT_SAID },
  body: { shape: NOT_SAID, rise: NOT_SAID, size: NOT_SAID, thick: NOT_SAID },
  swing: {
    ...{ about: NOT_SAID, angle: NOT_SAID, duration: NOT_SAID, phase: 0, lag: 0, part: NOT_SAID },
    // (THE FORK: a swing that is what a body does: standing.js, "MOTION THAT IS WHAT A BODY DOES")
    ...{ axis: NOT_SAID, power: 0, rides: NOT_SAID, heavy: 0, sits: 0, answers: NOT_SAID },
    // (THE FORK: a part with bones: shape-at.js, "BONES")
    ...{ hinge: NOT_SAID, set: 0, joints: NOT_SAID }
  },
  joint: { about: NOT_SAID, angle: NOT_SAID, set: 0, late: 0, soft: 0.06 },
  spin: { duration: NOT_SAID, phase: 0, reverse: NOT_SAID, axis: NOT_SAID },
  runs: { by: NOT_SAID, speed: NOT_SAID, round: NOT_SAID, radial: NOT_SAID, phase: NOT_SAID },
  paint: { size: NOT_SAID, as: NOT_SAID },
  arrow: {
    ...{ path: NOT_SAID, swirl: NOT_SAID, speed: NOT_SAID, reach: NOT_SAID },
    ...{ run: 0, vary: 0, strung: 0, duration: NOT_SAID, returns: NOT_SAID, brush: NOT_SAID },
    ...{ loop: false, pace: NOT_SAID, size: NOT_SAID, opacity: NOT_SAID, spread: NOT_SAID }
  },
  swirl: { at: NOT_SAID, size: NOT_SAID, turns: 1.75, inward: true }
};
// WHAT A THING MAY SAY WHERE IT STANDS, OF ALL ITS FORM SAYS: how it looks and how it moves, in
// words. Not its painting, nor which part of one: a painting is not a word. THE NEAREST SAID
// HOLDS: the thing where it stands, then its form. A word that is a list (its swings, its
// arrows) is said whole there, and takes the place of its form's: it is not added to it.
const LOOKS = [
  ...['swing', 'still', 'spin', 'stroke', 'runs', 'arrows'],
  ...['body', 'density', 'brush', 'flows', 'solid', 'palette']
];
// WHAT A SCENE SAID "AFTER" ANOTHER DOES NOT TAKE FROM IT: what is its own. Its name, the move
// to it, and the story's words for it.
const ITS_OWN = ['name', 'after', 'change'];
// THE WORDS THE ENGINE DOES NOT YET KEEP, each with the line of the record it waits on
// (docs/particle-ledger.md).
// THE SHAPES A BODY MAY BE, each with the numbers it says (shape-at.js, BODIES, works each out).
const BODIES = { flat: [], hill: ['rise'], disc: ['size', 'thick'], ball: [] };
const WAITING = {
  // (an entity's) it goes on a low arc from place to place; and its paint is held loosely
  arc: '3.7: an entity moves from place to place smoothly',
  loose: '2.5: what makes a thing look like itself is said on the thing',
  // (where it is placed) whose paint it takes; and the forms of itself it comes round through
  // on its way
  paintFrom: '6.10: paint handed on is said outright',
  through: '3.6: seen from many sides, coming round through the views between'
};

// A BOOK, READ. "book": as it is said. "paintingNamed": a painting, by its name. It gives:
//   scenes     in order, each: its "name"; how "wide" it is; the manner of the move to it ("change": only the
//              words that are said for it); and what it "holds":
//              each thing AS IT STANDS THERE, by its "name" (and "of": its entity's): all its entity says, all the
//              form it is shown as says, and how it is placed, as one. (And "counted": the
//              painting its paint is counted as; "form": the name of the form it is
//              shown as; "sways": the motions that carry it, its own and those of all that
//              hold it; "parent": the name of what holds it, if anything does.)
//   paintings  every painting the book shows, each once, in the order they are come to
//   waiting    every place a word was said that the engine does not yet keep: the "word",
//              "where" it was said, and what it waits "for"
function readBook(book, paintingNamed) {
  const all = toldOver(SAYS.book, book, 'A book'),
    waiting = [],
    paintings = new Set(),
    paletteEntries = new Map(),
    paletteEntryOf = pal => {
      const key = pal.join(',');
      if (!paletteEntries.has(key)) paletteEntries.set(key, { palette: pal });
      return paletteEntries.get(key);
    };
  if (!all.entities || !all.scenes) throw new Error('A book must say its entities and its scenes');
  if (all.evenDots !== NOT_SAID && typeof all.evenDots !== 'boolean')
    throw new Error('A book says whether its dots are even ("evenDots") as true or false');
  // (its own list of them: a state said later is put after the last, and the book as it was
  // written is left as it was)
  all.scenes = [...all.scenes];
  // (a word that waits, said somewhere: it is written down, and taken out of what is handed on)
  const kept = (said, where) => {
    const out = { ...said };
    for (const word in WAITING)
      if (word in out) {
        if (out[word] !== NOT_SAID) waiting.push({ word, where, for: WAITING[word] });
        delete out[word];
      }
    return out;
  };
  const inner = (word, of) => value => toldOver(SAYS[word], value, 'The ' + word + ' of ' + of);
  // A SPIN, SAID WHOLE: by a form, or by a thing where it stands.
  const spinSaid = (said, of) => {
    const spin = inner('spin', of)(said);
    if (!(Number.isFinite(spin.duration) && spin.duration > 0))
      throw new Error('The spin of ' + of + ' must say its duration: the seconds a round takes');
    // (handed on as rounds a second: the other way, if it says "reverse")
    return {
      ...{ pace: (spin.reverse ? -1 : 1) / spin.duration, phase: spin.phase },
      ...(spin.axis !== NOT_SAID ? { axis: wayOf(spin.axis, 'The spin of ' + of) } : {})
    };
  };
  // EVERY SWING SAID, each said whole: by a form, or by a thing where it stands.
  const swingsSaid = (said, of) =>
    listOf(said).map(one => {
      const swing = inner('swing', of)(one),
        two = Array.isArray(swing.about) && swing.about.length === 2;
      if (!(two && swing.about.every(Number.isFinite)))
        throw new Error('A swing of ' + of + ' must say what it turns about: across and down');
      if (!Number.isFinite(swing.angle))
        throw new Error('A swing of ' + of + ' must say its angle: a number');
      if (!(Number.isFinite(swing.duration) && swing.duration > 0))
        throw new Error(
          'A swing of ' + of + ' must say its duration: the seconds from one side to the other'
        );
      // (the line it swings about: only the whole of a thing swings about any line but the one
      // into its painting. A part of one, and one that bends, are worked out on its painting.)
      if (swing.axis !== NOT_SAID && (swing.part !== NOT_SAID || swing.lag))
        throw new Error(
          'A swing of ' + of + ' that says its axis is a swing of the whole thing: no part, no lag'
        );
      if (!(swing.power > -1 && swing.power < 1))
        throw new Error('A swing of ' + of + ' says its power as a share: between -1 and 1');
      const whole = swing.part === NOT_SAID && !swing.lag;
      if (swing.rides !== NOT_SAID && !(whole && Number.isFinite(swing.rides)))
        throw new Error('A swing of ' + of + ' that rides water is of the whole thing: no part, no lag');
      if (!Number.isFinite(swing.sits) || (swing.sits !== 0 && swing.rides === NOT_SAID))
        throw new Error('A swing of ' + of + ' sits somewhere along the water only as it rides it');
      if (!(swing.heavy >= 0) || (swing.heavy > 0 && swing.rides === NOT_SAID))
        throw new Error('A swing of ' + of + ' is heavy only as it rides water: 0 or more');
      if (swing.answers !== NOT_SAID && !(!whole && Number.isFinite(swing.answers)))
        throw new Error('Only a swing of a part of ' + of + ' is answered by the whole of it');
      // (THE FORK: a part with bones)
      const boned = swing.hinge !== NOT_SAID || swing.joints !== NOT_SAID || swing.set !== 0;
      if (boned && (swing.part === NOT_SAID || swing.lag))
        throw new Error(
          'Only a part of ' + of + ' has bones, and it says no lag: its joints are late'
        );
      if (!Number.isFinite(swing.set))
        throw new Error('A swing of ' + of + ' says the middle of its swing as a number: set');
      const line = swing.hinge;
      if (line !== NOT_SAID) {
        const fair = Array.isArray(line) && line.length === 2 && line.every(Number.isFinite);
        if (!(fair && Math.hypot(...line) > 0))
          throw new Error('The hinge of a swing of ' + of + ' is a line: across and down');
      }
      const joints =
        swing.joints === NOT_SAID ? NOT_SAID : listOf(swing.joints).map(inner('joint', of));
      if (joints !== NOT_SAID) {
        if (joints.length > 2) throw new Error('A part of ' + of + ' has two joints at the most');
        for (const joint of joints) {
          const at = joint.about;
          if (!(Array.isArray(at) && at.length === 2 && at.every(Number.isFinite)))
            throw new Error('A joint of ' + of + ' must say where it is: across and down');
          if (![joint.angle, joint.set, joint.late].every(Number.isFinite) || !(joint.soft > 0))
            throw new Error(
              'A joint of ' + of + ' says its angle, set and late as numbers, and is soft'
            );
        }
      }
      // (handed on as rounds a second: a round is there and back)
      const { duration, axis, ...rest } = { ...swing, ...(joints !== NOT_SAID ? { joints } : {}) };
      return {
        ...{ ...rest, pace: 1 / (2 * duration) },
        ...(axis !== NOT_SAID ? { axis: wayOf(axis, 'A swing of ' + of) } : {})
      };
    });
  // A BODY, SAID WHOLE: its shape, one the engine has; and each number that shape says, and no
  // other.
  const bodySaid = (said, of) => {
    const { shape, ...numbers } = inner('body', lower(of))(said),
      says = BODIES[shape];
    if (!says)
      throw new Error(
        of + ' has a body of the shape ' + shape + ', and the engine has only: ' +
          Object.keys(BODIES).join(', ')
      );
    for (const word in numbers)
      if (says.includes(word) ? !Number.isFinite(numbers[word]) : numbers[word] !== NOT_SAID)
        throw new Error(
          of + ', a ' + shape + ', ' +
            (says.includes(word) ? 'must say its ' + word + ': a number' : 'says no ' + word)
        );
    return { shape, ...Object.fromEntries(says.map(word => [word, numbers[word]])) };
  };
  // A BRUSH, WHERE IT IS SAID: in seconds, and not less than none. (None is said: a brush of 0 is
  // not the same as no brush said.)
  const brushSaid = (said, whose) => {
    if (said.brush !== NOT_SAID && !(Number.isFinite(said.brush) && said.brush >= 0))
      throw new Error(whose + ' must say its brush in seconds: a number, and not less than none');
    return said.brush;
  };
  brushSaid(all, 'A book');
  // HOW A THING LOOKS AND MOVES, SAID WHOLE (LOOKS, above): by a form, or by a thing where it
  // stands. Each word that is said is looked over and handed on as the engine keeps it; one that
  // is not said is left not said. ("of": whose they are, where one is refused.)
  const looked = (said, of) => {
    const out = { ...said },
      whose = lower(of);
    if (out.body !== NOT_SAID) out.body = bodySaid(out.body, of);
    brushSaid(out, of);
    if (out.runs) {
      out.runs = inner('runs', whose)(out.runs);
      if (out.runs.radial === NOT_SAID) delete out.runs.radial;
      if (out.runs.phase === NOT_SAID) delete out.runs.phase;
    }
    if (out.runs && (out.runs.round || out.runs.radial) && !(Math.hypot(...[].concat(out.runs.by)) > 0))
      throw new Error(of + ' has a run that goes round or radial, and must say how far ("by")');
    if (out.swing !== NOT_SAID) out.swing = swingsSaid(out.swing, whose);
    if (out.spin !== NOT_SAID) out.spin = spinSaid(out.spin, whose);
    if (out.solid !== NOT_SAID && typeof out.solid !== 'boolean')
      throw new Error(of + ' must say solid as true or false');
    if (out.palette !== NOT_SAID) {
      if (
        !Array.isArray(out.palette) ||
        !out.palette.length ||
        !out.palette.every(c => typeof c === 'string' && /^#[0-9a-fA-F]{6}$/.test(c))
      )
        throw new Error(of + ' must say palette as #rrggbb colours');
      out.palette = [...out.palette];
    }
    // (THE FORK: its flows, each said whole, and kept as flows.js keeps one)
    if (out.flows !== NOT_SAID) {
      const flows = listOf(out.flows);
      if (flows.length > FLOWS) throw new Error(of + ' has more flows than ' + FLOWS);
      out.flows = flows.map(flow => flowKept(flow, wayOf, whose));
    }
    if (out.arrows !== NOT_SAID)
      out.arrows = listOf(out.arrows).map(arrow => {
        const { duration, returns, ...rest } = inner('arrow', whose)(arrow),
          // (TO AND FRO: so many seconds each way; handed on as the seconds there and back)
          whole = { ...rest, yoyo: returns ? 2 * duration : 0 };
        if (returns ? !(Number.isFinite(duration) && duration > 0) : duration !== NOT_SAID)
          throw new Error(
            'An arrow of ' + whose + ' that returns says its duration, the seconds each way; ' +
              'and one that does not, says none'
          );
        const curveCheck = (val, word, min) => {
          if (val === NOT_SAID) return;
          if (!Array.isArray(val) || !val.length || !val.every(n => Number.isFinite(n) && n >= min))
            throw new Error('An arrow of ' + whose + ' must say ' + word + ' as numbers >= ' + min);
        };
        if (typeof whole.loop !== 'boolean')
          throw new Error('An arrow of ' + whose + ' must say loop as true or false');
        curveCheck(whole.pace, 'pace', 0.05);
        curveCheck(whole.size, 'size', 0.01);
        curveCheck(whole.opacity, 'opacity', 0);
        curveCheck(whole.spread, 'spread', 0.01);
        brushSaid(whole, 'An arrow of ' + whose);
        return whole.swirl ? { ...whole, swirl: inner('swirl', whose)(whole.swirl) } : whole;
      });
    return out;
  };

  // EVERY ENTITY, said whole: each of its forms with what the entity says for all of them.
  // ("whose": what it is called where it is refused; "name": the same, among other words)
  const entityOf = (said, whose, name) => {
    const entity = kept(toldOver(SAYS.entity, said, whose), whose),
      some = entity.forms && Object.keys(entity.forms);
    if (!some || !some.length) throw new Error(whose + ' must have a form');
    if (entity.paint) entity.paint = inner('paint', lower(whose))(entity.paint);
    brushSaid(entity, whose);
    if (!(entity.varies >= 0 && entity.varies <= 1))
      throw new Error(whose + ' must say how much its things vary ("varies") from 0 to 1');
    if (entity.dots !== NOT_SAID && !(Number.isInteger(entity.dots) && entity.dots > 0))
      throw new Error(whose + ' must say its dots as a whole number, more than none');
    const forms = {};
    for (const called of some) {
      const of = 'The form ' + called + ' of ' + name,
        form = toldOver(SAYS.form, entity.forms[called], of);
      // (THE FORK: a painting by its name, SAID IN WORDS { shape, ... }, OR a first-class live thread)
      const isThread = form.thread !== NOT_SAID;
      const inWords = form.painting && typeof form.painting === 'object';
      if (isThread && form.painting !== NOT_SAID)
        throw new Error(of + ' says both thread and painting: say one or the other');
      if (!isThread && typeof form.painting !== 'string' && !inWords)
        throw new Error(of + ' must name its painting, say it in words, or say its thread');
      let thread = NOT_SAID;
      if (isThread) {
        thread = inner('thread', lower(of))(form.thread);
        if (!Array.isArray(thread.palette) || !thread.palette.length || !thread.palette.every(c => typeof c === 'string' && /^#[0-9a-fA-F]{6}$/.test(c)))
          throw new Error(of + ' thread must say palette as #rrggbb colours');
        if (!(Number.isFinite(thread.width) && thread.width >= 0))
          throw new Error(of + ' thread must say width >= 0');
        if (!Number.isFinite(thread.speed))
          throw new Error(of + ' thread must say speed as a number');
        if (!(thread.shimmer >= 0 && thread.shimmer <= 1))
          throw new Error(of + ' thread must say shimmer from 0 to 1');
        if (typeof thread.loop !== 'boolean' || typeof thread.sparks !== 'boolean')
          throw new Error(of + ' thread must say loop and sparks as true or false');
        if (!(Number.isInteger(thread.sparkCount) && thread.sparkCount > 0))
          throw new Error(of + ' thread must say sparkCount as a whole number > 0');
        if (!(thread.dotMin > 0 && thread.dotMax >= thread.dotMin))
          throw new Error(of + ' thread must say dotMin > 0 and dotMax >= dotMin');
        if (!(thread.alphaMin >= 0 && thread.alphaMax <= 1 && thread.alphaMax >= thread.alphaMin))
          throw new Error(of + ' thread must say alphaMin/alphaMax within 0 to 1');
      }
      const looks = looked(form, of);
      forms[called] = {
        ...looks,
        ...(isThread ? { thread } : {}),
        painting: isThread
          ? { width: 1, height: 1, painted: 0.12, palette: thread.palette, x: [], y: [], c: [] }
          : inWords
            ? described(form.painting, 'The painting of ' + lower(of))
            : paintingNamed(form.painting),
        density: form.density ?? entity.density,
        swing: looks.swing ?? [],
        arrows: looks.arrows ?? []
      };
    }
    // (which of its forms its paint is counted as, in all of them: by name)
    const countedAs = entity.paint && entity.paint.as;
    if (countedAs !== NOT_SAID && !forms[countedAs])
      throw new Error(whose + ' has no form called ' + countedAs + ' to be counted as');
    const { paint, dots, brush, varies } = entity;
    return { paint, dots, brush, varies, forms, countedAs };
  };
  const entities = {};
  for (const name in all.entities)
    entities[name] = entityOf(all.entities[name], 'The entity ' + name, 'the entity ' + name);

  // THE CAST: each actor, said once for the book by its id. What it is one of ("of"), or what it
  // is ("is"); and what is its own, of all a thing may say where it stands of how it looks and
  // moves (LOOKS). Nothing of where it stands: a scene says that. AN ACTOR IS NEVER GONE, ONLY
  // OFF THE STAGE: held by its id in any scene, it is that actor, as it is said here. (Craig:
  // "They're never really gone; they've just disappeared.") THE NEAREST SAID: the entity, then
  // the actor, then its use in a scene.
  // AND HOW IT STANDS OFF THE STAGE ("offstage": said as a placing is: where, how big, and the
  // rest), if it says: then EVERY SCENE THAT DOES NOT PLACE IT HOLDS IT THERE. So it is in both
  // states of every change, and is carried on and off whole, as anything held in both is. It
  // remembers nothing: offstage it is as it is said here, whichever scene was left. (One that
  // says none is simply not held, and comes and goes where it stands.)
  const ACTOR = { of: NOT_SAID, is: NOT_SAID, dots: NOT_SAID, offstage: NOT_SAID },
    offstage = {},
    cast = {};
  for (const word of LOOKS) ACTOR[word] = NOT_SAID;
  for (const id in all.cast || {}) {
    const whose = 'The actor ' + id,
      actor = toldOver(ACTOR, all.cast[id], whose);
    if ((actor.of === NOT_SAID) === (actor.is === NOT_SAID))
      throw new Error(whose + ' must say what it is one of ("of"), or what it is ("is")');
    if (actor.of !== NOT_SAID && !entities[actor.of])
      throw new Error(whose + ' is one of ' + actor.of + ', and the book has no such entity');
    const off = actor.offstage;
    if (off !== NOT_SAID) {
      if (!off || typeof off !== 'object' || Array.isArray(off))
        throw new Error(whose + ' must say its offstage as a placing: where, how big');
      if (off.children !== NOT_SAID)
        throw new Error(whose + ' holds nothing while it is offstage: it says no children there');
      offstage[id] = off;
    }
    delete actor.offstage;
    // (only what it says: so that what it does not say is its entity's, or its scene's)
    cast[id] = Object.fromEntries(Object.entries(actor).filter(([, said]) => said !== NOT_SAID));
  }
  // (every id a scene holds, down its tree)
  const idsIn = (holds, into = new Set()) => {
    for (const id in holds || {}) {
      into.add(id);
      if (holds[id] && typeof holds[id] === 'object') idsIn(holds[id].children, into);
    }
    return into;
  };
  // A SCENE IS A STATE OF THE STAGE, AND HAS A NAME: the one it says, or its number.
  const names = all.scenes.map((said, n) => {
    const name = said && said.name !== NOT_SAID ? said.name : String(n + 1);
    if (typeof name !== 'string' || !name)
      throw new Error('Scene ' + (n + 1) + ' must say its name in words');
    return name;
  });
  // A MANNER OF CHANGE, READ: one the book has named, by its name; or its words outright. It
  // gives only the words that are said. (Its ease and its paces are looked over by the change
  // that is told them: change.js.)
  const manner = (said, whose) => {
    const out = inner('change', lower(whose))(said);
    for (const word in out) if (out[word] === NOT_SAID) delete out[word];
    if ('duration' in out && !(Number.isFinite(out.duration) && out.duration > 0))
      throw new Error(whose + ' must say its duration in seconds: a number, more than none');
    // (any kind of river, by chance, is said by its own name: river-kinds.js)
    const ways = [...RIVERS, ...OTHER_WAYS];
    if ('river' in out && out.river !== ANY_RIVER.id && !ways.some(kind => kind.id === out.river))
      throw new Error(
        whose + ' goes by a river called ' + out.river + ', and the engine has only: ' +
          ways.map(kind => kind.id).join(', ')
      );
    for (const word of ['shows', 'keeps'])
      if (word in out && !(out[word] >= 0 && out[word] <= 1))
        throw new Error(whose + ' says ' + word + ' as a share: from 0 to 1');
    if ('drift' in out && !(Number.isFinite(out.drift) && out.drift >= 0))
      throw new Error(whose + ' says its drift as a share of the page: a number, not less than none');
    if ('onward' in out && !(Number.isFinite(out.onward) && out.onward >= 0))
      throw new Error(whose + ' says how far onward a dot goes as a share of the page: not less than none');
    if ('apart' in out && out.apart !== null && typeof out.apart !== 'boolean' &&
      typeof out.apart !== 'object')
      throw new Error(whose + ' says apart as true, false, or its numbers');
    if ('byEntity' in out && out.byEntity !== null && typeof out.byEntity !== 'object')
      throw new Error(whose + ' says byEntity as an object map or null');
    return out;
  };
  if (all.changes !== NOT_SAID && (!all.changes || typeof all.changes !== 'object'))
    throw new Error('The book names its manners of change: each by a name, with its words');
  const named = Object.fromEntries(
      Object.entries(all.changes === NOT_SAID ? {} : all.changes).map(([name, said]) => [
        name,
        manner(said, 'The manner of change called ' + name)
      ])
    ),
    mannerOf = (said, whose) => {
      if (typeof said !== 'string') return manner(said, whose);
      if (!named[said])
        throw new Error(whose + ' changes in a manner the book has not named: ' + said);
      return named[said];
    },
    ofBook = all.change === NOT_SAID ? {} : mannerOf(all.change, 'The book');
  names.forEach((name, n) => {
    if (names.indexOf(name) !== n)
      throw new Error('Scene ' + (n + 1) + ' has the name of another scene: ' + name);
  });
  // A SCENE SAID "AFTER" ANOTHER IS THAT SCENE, WITH ITS DIFFERENCES. All the other says of
  // itself and of what it holds, but what is its own (ITS_OWN); and over that, what this one
  // says. A thing it holds by an id the other holds is that thing, and says only what is
  // otherwise here; said as nothing (null), it is no longer held. And so down the tree, by
  // each child's id. It is said whole here, once: below, every scene is whole, and nobody
  // needs to know that one was said by another. So any scene may be gone to from any other.
  const heldOver = (was, now, whose) => {
    const out = { ...was };
    for (const id in now || {}) {
      if (now[id] === null) {
        if (!(id in out)) throw new Error(whose + ' lets go of ' + id + ', which is not held there');
        delete out[id];
      } else if (out[id] && now[id] && typeof now[id] === 'object') {
        out[id] = { ...out[id], ...now[id] };
        if (out[id].children !== NOT_SAID || now[id].children !== NOT_SAID)
          out[id].children = heldOver(was[id].children || {}, now[id].children, whose);
      } else out[id] = now[id];
    }
    return out;
  };
  const whole = new Map(),
    wholeOf = (n, asked = []) => {
      if (whole.has(n)) return whole.get(n);
      const said = all.scenes[n],
        whose = 'Scene ' + (n + 1);
      let saidWhole = said;
      if (said && said.after !== NOT_SAID) {
        const other = names.indexOf(said.after);
        if (other < 0) throw new Error(whose + ' is after ' + said.after + ', which is no scene');
        if (asked.includes(n))
          throw new Error(
            'These scenes are each after another, round in a ring: ' +
              asked.map(k => names[k]).join(', ')
          );
        const was = { ...wholeOf(other, [...asked, n]) };
        for (const word of ITS_OWN) delete was[word];
        saidWhole = { ...was, ...said, holds: heldOver(was.holds, said.holds, whose) };
        delete saidWhole.after;
      }
      whole.set(n, saidWhole);
      return saidWhole;
    };
  // THE SIZE EACH ENTITY IS ITSELF AT: what it says ("paint": { size }); or, saying none, the size
  // the book first shows it at. (Settled as the scenes are read, in their order.)
  const itself = new Map();
  // EVERY SCENE: each entity it holds, as it stands there.
  const sceneAt = n => {
    const whose = 'Scene ' + (n + 1),
      scene = kept(toldOver(SAYS.scene, wholeOf(n), whose), whose);
    // (and every actor it does not place, that says its offstage, it holds there: above)
    if (scene.holds && typeof scene.holds === 'object') {
      const on = idsIn(scene.holds),
        off = Object.keys(offstage).filter(id => !on.has(id));
      if (off.length)
        scene.holds = { ...scene.holds, ...Object.fromEntries(off.map(id => [id, offstage[id]])) };
    }
    if (!scene.holds) throw new Error(whose + ' must say what it holds');
    brushSaid(scene, whose);
    // THE MANNER OF THE MOVE TO IT: only what the scene itself says. (The book's own, for every
    // scene, is handed on beside the scenes: whoever shows the book lays the one over the other.)
    const change = scene.change === NOT_SAID ? {} : mannerOf(scene.change, whose);
    // THE TREE, LAID OUT FLAT: each thing the scene holds, and after it the things it holds, and
    // theirs. Each with the name of what holds it ("parent"), where the middle of that is, and
    // the motions that carry that: so that below here nobody needs to know there is a tree.
    const tree = [];
    const laidOut = (held, parent) => {
      if (!held || typeof held !== 'object' || Array.isArray(held))
        throw new Error(
          (parent ? 'The children of ' + parent.name + ', in scene ' + (n + 1) + ',' : whose) +
            ' must be said by name'
        );
      for (const name of Object.keys(held)) {
        if (tree.some(one => one.name === name))
          throw new Error(whose + ' holds ' + name + ' twice');
        // (an actor of the cast is as the cast says it, and over that as it is said here)
        const one = { name, said: cast[name] ? { ...cast[name], ...held[name] } : held[name], parent };
        tree.push(one);
        if (held[name] && held[name].children !== NOT_SAID) laidOut(held[name].children, one);
      }
    };
    laidOut(scene.holds, null);
    const holds = tree.map(one => {
      const { name, parent } = one,
        where = name + ', in scene ' + (n + 1),
        placing = kept(toldOver(SAYS.placing, one.said, where), where),
        // WHAT IT IS ONE OF ("of"): the entity it is shown as. Its "name" is its own, in this
        // scene: its dots, its chance and its turns go by that. Saying no "of", its name is its
        // entity's.
        // WHAT IT IS, SAID WHERE IT STANDS ("is": all an entity says): then the book need have no
        // such entity, and it is one of nothing but itself.
        inPlace = placing.is !== NOT_SAID,
        of = inPlace ? name : (placing.of ?? name);
      if (inPlace && placing.of !== NOT_SAID)
        throw new Error(where + ', says what it is ("is"): it does not say "of" as well');
      const entity = inPlace ? entityOf(placing.is, lower(where), where) : entities[of],
        // (the size it is itself at is kept by what it is one of; said in place, by its own name)
        kind = inPlace ? 'in place: ' + name : of;
      if (!entity)
        throw new Error(
          placing.of === NOT_SAID
            ? whose + ' holds ' + name + ', which is no entity of the book: it must say "of"'
            : where + ', is one of ' + of + ', and the book has no such entity'
        );
      const as = placing.as ?? Object.keys(entity.forms)[0],
        form = entity.forms[as];
      if (!form) throw new Error('The entity ' + of + ' has no form called ' + as);
      if (parent && placing.on !== NOT_SAID)
        throw new Error(where + ', is a child, and stands on its parent: it does not say "on"');
      for (const [word, tie] of [
        ['on', 'stands on'],
        ['under', 'makes way for']
      ])
        if (placing[word] !== NOT_SAID && !tree.some(other => other.name === placing[word]))
          throw new Error(
            where + ', ' + tie + ' ' + placing[word] + ', which the scene does not hold'
          );
      // LIVE THREAD TARGETS & CURVE LOGIC: a thread form declares the actors and/or 3D waypoints it follows.
      // Each entry in `follows` may be:
      //   - an actor name (string) held in this scene
      //   - a static 3D waypoint [across, down] or [across, down, deep]
      //   - a live actor-relative offset { of: 'actorName', offset: [dx, dy] | [dx, dy, dz] }
      if (form.thread) {
        if (!Array.isArray(placing.follows) || placing.follows.length < 2)
          throw new Error(where + ', a thread, must say follows as at least two targets');
        placing.follows = placing.follows.map(entry => {
          if (typeof entry === 'string') {
            if (!tree.some(other => other.name === entry))
              throw new Error(where + ', follows ' + entry + ', which the scene does not hold');
            if (entry === name)
              throw new Error(where + ', cannot follow itself');
            return entry;
          }
          if (Array.isArray(entry) && (entry.length === 2 || entry.length === 3) && entry.every(Number.isFinite)) {
            return [entry[0], entry[1], entry[2] || 0];
          }
          if (entry && typeof entry === 'object' && !Array.isArray(entry)) {
            const { of: refId, offset } = entry;
            if (typeof refId !== 'string' || !tree.some(other => other.name === refId))
              throw new Error(where + ', follows offset of ' + refId + ', which the scene does not hold');
            if (refId === name)
              throw new Error(where + ', cannot follow itself');
            if (!Array.isArray(offset) || ![2, 3].includes(offset.length) || !offset.every(Number.isFinite))
              throw new Error(where + ', follows offset must be [dx, dy] or [dx, dy, dz]');
            return { of: refId, offset: [offset[0], offset[1], offset[2] || 0] };
          }
          throw new Error(where + ', follows entry must be an actor name, [x, y, z], or { of, offset }');
        });
        const curve = placing.curve === NOT_SAID ? { ...SAYS.curve } : inner('curve', where)(placing.curve);
        if (curve.kind !== 'cubic' && curve.kind !== 'steer')
          throw new Error(where + ', curve kind must be "cubic" or "steer"');
        if (!(curve.loops >= 0 && curve.loops <= 1.5))
          throw new Error(where + ', curve loops must be from 0 to 1.5');
        if (!(Number.isFinite(curve.loopSize) && curve.loopSize > 0))
          throw new Error(where + ', curve loopSize must be > 0');
        if (!(Number.isFinite(curve.loopGap) && curve.loopGap >= 0))
          throw new Error(where + ', curve loopGap must be >= 0');
        if (!(Number.isFinite(curve.minRadius) && curve.minRadius > 0))
          throw new Error(where + ', curve minRadius must be > 0');
        if (!Number.isFinite(curve.seed))
          throw new Error(where + ', curve seed must be a number');
        placing.curve = curve;
      } else if (placing.follows !== NOT_SAID || placing.curve !== NOT_SAID) {
        throw new Error(where + ', says follows or curve, which only a thread form may say');
      }
      // HOW IT IS TURNED, each turn said whole; and how it is stretched: three numbers.
      if (placing.turn !== NOT_SAID)
        placing.turn = listOf(placing.turn).map(one => {
          const turn = inner('turn', where)(one);
          if (!Number.isFinite(turn.angle))
            throw new Error('A turn of ' + where + ', must say its angle: a number');
          return { axis: wayOf(turn.axis, 'A turn of ' + where + ','), angle: turn.angle };
        });
      const three = Array.isArray(placing.stretch) && placing.stretch.length === 3;
      if (placing.stretch !== NOT_SAID && !(three && placing.stretch.every(Number.isFinite)))
        throw new Error(where + ', must say its stretch as three numbers: across, down and deep');
      // WHAT IT SAYS HERE OF HOW IT LOOKS AND MOVES (LOOKS): each word looked over as its form's
      // would be. And its own dot count here, as its entity would say one.
      const here = looked(Object.fromEntries(LOOKS.map(word => [word, placing[word]])), where);
      if (placing.dots !== NOT_SAID && !(Number.isInteger(placing.dots) && placing.dots > 0))
        throw new Error(where + ', must say its dots as a whole number, more than none');
      // THE BRUSH IT HANDS DOWN TO WHAT IT HOLDS: what it says here; or its entity's; or what was
      // handed down to it.
      one.brush = here.brush ?? entity.brush ?? (parent ? parent.brush : NOT_SAID);
      // ONE MEASURE OF PLACE (the top of this file): what a thing says of where it is, is in
      // shares of the width of what holds it. A child's are of its parent's width, and are handed
      // on as the scene's: so below here nobody needs to know there is a tree. ("share": how wide
      // what holds it is, as a share of the scene's width.)
      const share = parent ? parent.size : 1;
      // ITS OWN MOTIONS, each said whole; and with them those of all that hold it, the outermost
      // first: what carries its parent carries it.
      if (placing.effects !== NOT_SAID && !Array.isArray(placing.effects))
        throw new Error(where + ', must say its effects as a list');
      const own = (placing.effects || []).map(said => {
        const of = 'An effect of ' + where + ',',
          effect = toldOver(SAYS.effect, said, of.slice(0, -1));
        // (across and down; and, if it says a third, deep)
        const some = Array.isArray(effect.move) && [2, 3].includes(effect.move.length);
        if (!(some && effect.move.every(Number.isFinite)))
          throw new Error(
            of + ' must say its move as two numbers, across and down, or three: and deep'
          );
        if (!(Number.isFinite(effect.duration) && effect.duration > 0))
          throw new Error(of + ' must say its duration in seconds: a number, more than none');
        if (effect.returns !== true)
          throw new Error(
            of + ' must say returns: true (a move that does not come back is not kept yet)'
          );
        const [across, down, deep = 0] = effect.move;
        return { by: [across, down, deep].map(far => far * share), duration: effect.duration };
      });
      one.sways = [...(parent ? parent.sways : []), ...own];
      if (!(Number.isFinite(placing.alpha) && placing.alpha >= 0 && placing.alpha <= 1))
        throw new Error(where + ', must say its alpha as a number from 0 to 1');
      one.alpha = (parent ? parent.alpha : 1) * placing.alpha;
      // (where its middle is, and how large it is: a child says both of its parent)
      one.size = placing.size * share;
      one.at = parent ? placing.at.map((far, k) => parent.at[k] + far * share) : placing.at;
      // (every form of an entity that is shown is one of the book's paintings; any palette
      // override on a form or hold is registered too so its colours join the book's universe)
      for (const each of Object.values(entity.forms)) {
        paintings.add(each.painting);
        if (each.palette !== NOT_SAID) paintings.add(paletteEntryOf(each.palette));
      }
      if (here.palette !== NOT_SAID) paintings.add(paletteEntryOf(here.palette));
      if (!itself.has(kind)) itself.set(kind, (entity.paint && entity.paint.size) || one.size);
      // (which form it is shown as is handed on once, by its name: "form"; and the tree is handed
      // on as what each stands on, where it is, and what carries it. When a child hold explicitly
      // authors `depth`, it keeps independent world depth while still inheriting parent `at`/`size`
      // and parent motion; omitting `depth` preserves legacy riding on the parent's depth plane.)
      const hasExplicitDepth =
        parent != null &&
        one.said != null &&
        Object.prototype.hasOwnProperty.call(one.said, 'depth') &&
        one.said.depth !== NOT_SAID;
      const placed = {
        ...placing,
        at: one.at,
        size: one.size,
        alpha: one.alpha,
        depth: hasExplicitDepth ? placing.depth : placing.depth * share
      };
      for (const word of ['turn', 'stretch', 'follows', 'curve']) if (placed[word] === NOT_SAID) delete placed[word];
      delete placed.as;
      delete placed.of;
      // WHAT IT SAYS WHERE IT STANDS HOLDS HERE, OVER ITS FORM'S: its swing, whether it is held
      // still, and every other word of how it looks and moves. The nearest said holds. A word
      // it does not say here is its form's.
      // And if it says no swing, and ITS ENTITY SAYS ITS THINGS VARY: its form's, each a little faster
      // or slower and from another place in its round, by this thing's own chance. Its own: by
      // its name, and so the same on every page.
      const mine = seedOf(name),
        varied = (turn, n) => ({
          ...turn,
          pace: turn.pace * (1 + entity.varies * (chanceOf(mine, 2 * n) - 0.5)),
          phase: turn.phase + entity.varies * chanceOf(mine, 2 * n + 1)
        });
      for (const word of LOOKS)
        if (here[word] === NOT_SAID) delete placed[word];
        else placed[word] = here[word];
      if (placed.dots === NOT_SAID) delete placed.dots;
      if (!('swing' in placed) && entity.varies) placed.swing = form.swing.map(varied);
      if (!('spin' in placed) && entity.varies && form.spin) placed.spin = varied(form.spin, -1);
      // (a brush said here is nearer than any its form's arrows say: unless it says its own
      // arrows here, each of its form's then says none)
      if ('brush' in placed && !('arrows' in placed))
        placed.arrows = form.arrows.map(({ brush, ...arrow }) => arrow);
      delete placed.is;
      delete placed.effects;
      delete placed.children;
      return {
        name,
        of,
        itself: itself.get(kind),
        paint: entity.paint,
        dots: entity.dots,
        // (THE FORK: every dot of the book is one size, however big its thing is shown: scene.js)
        even: all.evenDots === true,
        // (the brush said above its form, the nearest first: its entity's, that of what holds
        // it, the scene's, the book's. Its form's own, and each arrow's, are the form's: below)
        brushAbove: entity.brush ?? (parent ? parent.brush : NOT_SAID) ?? scene.brush ?? all.brush,
        // (the painting its paint is counted as: the form its entity says, whichever is shown)
        counted: (entity.countedAs !== NOT_SAID ? entity.forms[entity.countedAs] : form).painting,
        ...form,
        ...placed,
        ...(parent
          ? hasExplicitDepth
            ? { parent: parent.name, explicitDepth: true }
            : { parent: parent.name, on: parent.name }
          : {}),
        sways: one.sways,
        form: as
      };
    });
    // (how wide it is, handed on in the page's own measure: page.js)
    return {
      ...{ name: names[n], wide: scene.wide * PAGE.wide },
      ...{ change, holds }
    };
  };
  const scenes = all.scenes.map((_, n) => sceneAt(n));
  // A STATE SAID LATER, once the book is read: a scene the book has, by its name ("after"),
  // with what stands otherwise ("holds"), as a scene of the book says one after another. It
  // is read as they are, and is one more scene: its number is given. So a state need not be
  // written down before it is wanted (one thing moved at one word of a story: the glue).
  // IT SHOWS ONLY PAINTINGS THE BOOK SHOWS ALREADY: the book's colours are settled.
  // (a thing no scene of the book holds, of a painting no other has, cannot come in so)
  function later(said) {
    const whose = 'A state said later';
    if (!said || typeof said !== 'object' || typeof said.after !== 'string')
      throw new Error(whose + ' says which scene it is after, by its name');
    const n = all.scenes.length,
      name = said.name !== NOT_SAID ? said.name : said.after + ', otherwise (' + (n + 1) + ')',
      shown = new Set(paintings);
    if (typeof name !== 'string' || !name) throw new Error(whose + ' must say its name in words');
    if (names.includes(name)) throw new Error(whose + ' has the name of another scene: ' + name);
    all.scenes.push(said);
    names.push(name);
    try {
      scenes.push(sceneAt(n));
      const other = [...paintings].find(one => !shown.has(one));
      if (other !== undefined)
        throw new Error(whose + ' shows a painting the book does not show yet');
    } catch (refused) {
      // (refused, it leaves nothing behind)
      for (const list of [all.scenes, names, scenes]) list.length = n;
      whole.delete(n);
      for (const one of [...paintings]) if (!shown.has(one)) paintings.delete(one);
      throw refused;
    }
    return n;
  }
  return { scenes, paintings: [...paintings], waiting, mannerOf, change: ofBook, later };
}
const lower = text => text.replace(/^T/, 't');

export { SAYS, WAITING, readBook };
