/* ============================================================
   DOTS, AND WHAT CAN BE ASKED OF ANYTHING THAT HOLDS THEM

   Every layer of the engine hands the next DOTS WITH IDS (docs/particle-named-dots.md, 3). This is what a dot is, and
   the whole of what a thing that holds dots says. It takes from no other file of the engine.
   ============================================================ */

// WHAT A DOT HAS: where it is (x, y, and how deep, z), its colour (r, g, b), its size, how much of
// it is seen (how strong its paint is), and how much of it is here (none as it comes and as it
// goes, all of it between); and its brush: how far back in time its stroke reaches, in ticks
// (none: it is drawn as a dot however it moves). Each is a number, and each goes from one dot to
// another the same way.
const PROPS = ['x', 'y', 'z', 'r', 'g', 'b', 'size', 'seen', 'here', 'brush'];

// SO MANY DOTS, each prop in a row of its own. Beside its props a dot has three things that are
// never mixed: WHICH DOT IT IS ("id"; -1: there is no dot in that row), HOW MANY TICKS IT HAS
// LEFT ("left"), and HOW MANY IT HAS BEEN ("been"): how long the dot with this name has been
// that dot. Craig: "Yeah dots should have names or IDs right?" A new row is so many dots:
// each is there (its ID is 0 until it is told), wholly here, drawn out by all of a stroke, has
// always been and lasts for ever, unless something says otherwise.
// (WHY A DOT SAYS HOW LONG IT HAS BEEN: a streak is the way the dot came, and reaches no farther
// back than the dot has been: docs/particle-two-clocks.md, 13.3.)
// (a brush that reaches as far back as any stroke looks: what a dot has until something says
// otherwise, as it lasts for ever until something says otherwise. A number, and not "for ever",
// so that it can go from one dot to another as every prop does; and one a row of numbers holds
// exactly, with small numbers beside it: some nine minutes of ticks on a screen of 120.)
const ALL_OF_IT = 65536;
const dots = n => {
  const out = {
    ...{ n, id: new Int32Array(n) },
    ...{ left: new Float32Array(n).fill(Infinity), been: new Float32Array(n).fill(Infinity) }
  };
  for (const prop of PROPS) out[prop] = new Float32Array(n);
  out.here.fill(1);
  out.brush.fill(ALL_OF_IT);
  return out;
};
// WHERE DOTS WERE: the props the second question gives ("was", below), and so many rows of them.
const WERE = ['x', 'y'];
const wereOf = n => Object.fromEntries(WERE.map(prop => [prop, new Float32Array(n)]));

// SAME TICK, SAME ANSWER. Whatever holds dots is asked about one tick many times over (a page in a
// turn, by everything that goes from it): it works a tick out once, and gives that again until it
// is asked about another tick, or would say otherwise ("retold": gives the number it says then,
// below). "work": at(tick), worked out. It is sound because what a thing gives is its own rows,
// which nobody else writes on, and because whoever would say otherwise says so.
const sameAt = (work, retold) => {
  let last = NaN,
    told = NaN,
    kept = null;
  return tick => {
    const now = retold();
    if (tick !== last || now !== told) {
      last = NaN;
      kept = work(tick);
      last = tick;
      told = now;
    }
    return kept;
  };
};

// --------------------------------------------------------------- WHAT CAN BE ASKED. Everything
// in the engine that holds dots is ONE KIND OF THING: a scene of the book (a thing made of things,
// each a picture), a line between two, a change of page. Each layer is handed such a thing and
// may hand one on. THIS IS ALL THAT SUCH A THING SAYS, and the one place it is written
// (test/asked.test.mjs holds it).
//
//   IT MUST SAY
//     n              how many rows it keeps its dots in
//     at(tick)       its dots at that tick ("dots", above): each prop a row of numbers; "id",
//                    which dot each row holds (-1: none); "left", how many ticks that dot has
//                    left; "been", how many it has been. Worked out from the tick and nothing
//                    else. The rows it gives are its own, written over at the next asking:
//                    who wants to keep them copies them. SAME TICK, SAME ANSWER: asked
//                    about the tick it was last asked about, it gives those rows again
//                    and works nothing out, unless it has been retold ("sameAt", above).
//
//     was(tick, ago) WHERE ITS DOTS WERE: its second question. For each row, where its dot was
//                    so many ticks before that tick ("ago": a row of numbers, one for each
//                    row), THE DOT'S OWN MOTION AS IT WAS THEN, AND ALL THAT CARRIES IT HELD AS
//                    AT THE TICK. It gives rows "x" and "y" and nothing else: which dot a row
//                    holds, and every other number, are as at the tick and are asked by "at".
//                    The rows are its own, and are not the rows "at" gives. (The formula, line
//                    3: a streak is the dot's own way. The strokes ask this: strokes.js.)
//
//   IT MAY SAY (whoever is given a thing asks for these only where they are there)
//     done(tick)     it has a window, and whether that is over at this tick      a line, a change
//     retold         a number that is another one whenever it would now say
//                    otherwise about its dots at a tick it has been asked
//                    about: whenever a knob of it was turned                     a picture, a line,
//                                                                                a change, a thing
//                                                                                of things
//     set(name, to)  ITS KNOBS, TURNED WHILE IT PLAYS: the one way anything in
//                    the engine is turned (told.js). A name it has not is
//                    refused, and a value that knob cannot take; and it is
//                    then retold                                                 a picture, a line,
//                                                                                a change
//     rowsIn(other)  which of its rows are which rows of another thing (-1:
//                    none); nothing, if it does not know that thing              a change
//     home, place,   whose each row is: who holds it and which place of theirs
//     entity, shape  (a dot is those two); which entity it is part of, and which
//                    shape of that entity                                        a scene, a change
//     made           what it is made of: what its answer at a tick is worked
//                    out from. For whoever works the same out elsewhere, on
//                    the graphics card (card.js)                                 a scene, a line,
//                                                                                a change
//
//   AN END OF A CHANGE MUST SAY home, place and entity: a change tells which dots of two scenes
//   are the same by them. (So a bare line cannot be an end of a change; a scene and a change can.)
//
//   A LINE ALSO SAYS
//     began          the tick it set out at
//     from, to       the two things it goes between
//     way            how its dots go (line.js). It may be set while it goes: then it is retold
//
//   A CHANGE ALSO SAYS (the show, and whoever draws its ways, read these)
//     began, lasts   the tick it set out at, and how many ticks its window is
//     leaving(tick,  whether it still asks the thing it set out from, asked about that tick
//     back)          and looked back so many ticks (none, if not said): until every dot has
//                    arrived, and that much longer. The show and the graphics card let the
//                    thing left go by this
//     from, to       the two things it goes between
//     fromRow,       for each of its rows: which row of each of those it is (-1: none); and
//     toRow          rowsIn, above, says the same of either
//     kindOf(row),   which kind of dot a row is (change.js, KINDS); and how many there are of each
//     count          kind
//     way, ease      its way, to be read; and its ease, which may be turned while it goes: then
//                    it is retold
//     brush          how far back the stroke of its travelling dots reaches, in ticks: it may be
//                    turned while it goes, and is heard at the next asking
//     river          the river it goes by, if it has one: with its branches, for drawing
//
// A TEST HOLDS IT BOTH WAYS (test/asked.test.mjs, against its own copy of this list): each kind of
// thing says exactly what is written for it, and nothing reads a name that is not written.
//
// A DOT'S ID, WHOLE, is who holds it, which place of theirs, and which round
// (docs/particle-named-dots.md, 2). The number a dot carries ("id") is the round. Who, and which
// place, are its row's ("home", "place"): within one thing a row is always the same place. So
// WITHIN ONE THING the same row with the same number is the same dot: whoever looks across two
// ticks goes by that (strokes.js). BETWEEN TWO THINGS rows mean other places, and a dot that travels takes a new name:
// there "rowsIn" says which is which.

export { PROPS, WERE, dots, wereOf, sameAt };
