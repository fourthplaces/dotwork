/* ============================================================
   THE GRAPHICS CARD: where each dot is, worked out for every dot at once

   Craig: "It'd be silly to take away a job that is fundamentally designed for those graphics cards." Its shape is
   docs/particle-shape.md; how it was first moved here is docs/particle-on-the-card.md. Each layer is a PASS on
   the card, and what it hands the next is a SHEET of dots that stays on the card (sheets.js).

   This file only puts the passes together, as book.js and show.js put the layers together:

       card-scene.js      what is held: a scene
       card-things.js     a thing made of things: a page of the book
       card-change.js     a change, from a scene or a change to a scene
       card-strokes.js    the strokes: the way each dot came

   THE PROCESSOR'S WORKING-OUT IS THE ONE THAT IS RIGHT. Each pass is held against its layer on the processor, dot
   for dot, by pages, which one command runs ("npm run checks"; the list is checks/list.mjs).

   WHAT THE CARD CANNOT DO, IT REFUSES, SAID PLAINLY, and nothing of the thing refused is left on it. Every limit it
   has is listed, and provoked by a page (checks/list.mjs, REFUSED).

   The painter draws from the sheets where they are (painter.js, "fromSheets"): nothing is brought back to the
   processor to be drawn.
   ============================================================ */
import { sheetsOn } from './sheets.js';
import { sceneOn } from './card-scene.js';
import { thingsOn } from './card-things.js';
import { changeOn } from './card-change.js';
import { strokesOn } from './card-strokes.js';

// THE CARD. "gl": a canvas's WebGL2. It gives:
//   of(thing)        a thing that holds dots, on the card: a scene (a picture of the engine,
//                    picture.js), a thing made of things (things.js) or a change (change.js),
//                    by what it says it is made of. It gives
//                    fill(tick): its sheet at that tick, which is written over at the next
//                    asking. A thing is made once, and kept until it is let go; asked for
//                    after that, it is made again.
//   strokes(told)    the strokes on the card (card-strokes.js). What they are asked about is
//                    what is shown: a change that it no longer needs is let go
//   letGo()          the whole card is given back, with everything made on it. It is over:
//                    nothing more is asked of it
//   read(sheet),     a sheet's dots, or one grid's numbers, brought back to the processor: for
//   readGrid(grid)   whoever checks it
function createCard(gl) {
  // (made whole, or not at all: a device it cannot be made on is left with nothing of it)
  const kit = sheetsOn(gl),
    [scene, things, changing, strokes] = kit.orNothing(() => [
      ...[sceneOn(kit), thingsOn(kit), changeOn(kit)],
      strokesOn(kit, of, { shown, forgotten })
    ]);
  // WHAT A THING ON THE CARD IS MADE OF, by what it says: a scene of nothing else; a thing made
  // of things, of its children; a change, of the thing it goes to, and (while it is still
  // leaving, as it says itself) of the thing it set out from.
  const scenes = thing => !!thing.made.top,
    holds = thing => !!thing.made.things,
    partsOf = (thing, tick, tail) =>
      scenes(thing)
        ? []
        : holds(thing)
          ? thing.made.things
          : thing.leaving(tick, tail)
            ? [thing.to, thing.from]
            : [thing.to];
  // A SCENE IS KEPT (a book has only so many); and so is a thing made only of what is kept. A
  // change is let go when nothing needs it, and so is a thing that holds one.
  const kept = thing => scenes(thing) || (holds(thing) && thing.made.things.every(kept));
  // A THING ON THE CARD, by what it says it is made of (see "of", above). Every kind writes its
  // rows where it is told (sheets.js, "writing"): so any may hold any. One that is not kept, asked
  // for by itself with no strokes shown, is kept only until some strokes next say what they
  // need: whoever wants one for longer shows it.
  const made = new Map();
  function of(thing) {
    if (!made.has(thing)) {
      if (!thing.made)
        throw new Error('The card cannot work out a thing that does not say what it is made of');
      const maker = scenes(thing) ? scene : holds(thing) ? things : changing;
      // (made whole, or not at all: one that is refused leaves nothing of itself on the card)
      made.set(thing, kit.orNothing(() => maker(thing, of)));
    }
    return made.get(thing);
  }
  // WHAT IS SHOWN IS KEPT, AND A CHANGE THAT IS NO LONGER NEEDED IS LET GO. What is shown at a
  // tick needs itself, and everything it is made of then ("partsOf"), and what those are made
  // of. A change that nothing shown needs is given back to the card. (Stepped back to one that
  // was let go, it is made again: a change asks for its two ends when it is asked, and holds
  // neither; and a thing that holds a change is let go with it.)
  //
  // MORE THAN ONE MAY BE SHOWING ON ONE CARD: each of the strokes says what it is asked about
  // ("who": which strokes), and a change is let go only when none of them needs it. And strokes
  // that are done with say so ("forgotten"): what only they needed goes.
  const needs = new Map();
  function swept() {
    for (const [one, onCard] of made)
      if (!kept(one) && ![...needs.values()].some(needed => needed.has(one))) {
        onCard.letGo();
        made.delete(one);
      }
  }
  // ("tail": how long a stroke is. A dot's way may reach that far back, to before it landed:
  // so the thing a change set out from is needed that much longer.)
  function shown(who, thing, tick, tail = 0) {
    const needed = new Set(),
      need = one => {
        if (needed.has(one)) return;
        needed.add(one);
        partsOf(one, tick, tail).forEach(need);
      };
    need(thing);
    needs.set(who, needed);
    swept();
  }
  function forgotten(who) {
    needs.delete(who);
    swept();
  }
  // A SCENE OR BOOK NO LONGER SHOWN MAY BE DROPPED explicitly by a multi-project host (such as the
  // Studio): its GPU textures and framebuffers are returned immediately, and if ever asked for
  // again later, of(thing) rebuilds it cleanly.
  function drop(thing) {
    if (!thing) return;
    const onCard = made.get(thing);
    if (onCard) {
      onCard.letGo();
      made.delete(thing);
    }
    if (holds(thing)) thing.made.things.forEach(drop);
  }
  return {
    ...{ of, drop, strokes, read: kit.read, readGrid: kit.readGrid },
    get holding() {
      return kit.holding;
    },
    letGo() {
      needs.clear();
      made.clear();
      kit.ended();
    },
    // (how many changes it is holding, and how many things made on the card in all: for
    // whoever checks that it lets go)
    get changesKept() {
      return [...made.keys()].filter(one => !scenes(one) && !holds(one)).length;
    },
    get holding() {
      return kit.holding;
    }
  };
}

export { createCard };
