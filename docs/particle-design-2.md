# The design, second iteration: the whole on one page

**Status: current.** The whole design on one page. Its order of work
is replaced by `particle-consistency.md`, section 3.

26 November 2026, with Craig. He asked: "take a look at everything
we've done so far and pull it all together and come up with another
design in a new iteration." And: "there's an old designer that
basically had this formula that was already set up ... take
inspiration from that."

This page pulls together three things: the formula we agreed, the old
designer's own design (the head of `particle-studio.md`, and the
boards in `mockups/particle-studio`), and the engine as it is built.

Each line is marked **AGREED** (his word), **BUILT**, **PROPOSED**
(mine), or **OPEN**.

## 1. The formula. AGREED (25 and 26 Nov)

1. **A tree of things.** A thing is a set of particles. It may hold
   things: separate ones, or some of its own particles. A single
   particle is the smallest thing. A child rides its parent.
2. **A thing is a sprite:** one or more pictures of it, to shuffle
   through.
3. **Who was told to move.** A dot's own motion leaves a streak. What
   carries it leaves none. A streak is the dot's own way, with all
   that carries it held as it is now.
4. **Two kinds of motion in time.** What goes for ever is a page's.
   What begins and ends is a page turn's.
5. **A line is only a line.** What runs on it is said apart.
6. **The nearest said holds.**
7. **How paint is laid is the drawing's.**

And the test for all of it: "don't bother splitting, trying to create
a seam where one doesn't really exist."

## 2. What the old designer already had

Set beside the formula. Nearly all of it is the same idea in other
words, which is the best evidence that the formula is right.

| The old designer | The formula | Fit |
|---|---|---|
| "An entity is a definition. An instance is a particular one, placed in a scene." | A thing, and a use of it | The same. The engine has it: a book's things, a page's holdings |
| "There are no layers. What looked like a layer is an entity with its instances." | Line 1 | The same |
| "An entity can have parts that ride on it: a river with a boat." | A child rides its parent | The same. Built 25 Nov |
| "Where the author stands decides how far a change reaches": inside the thing, every scene; on a scene, that scene | Line 6, the nearest said holds | The same rule. Built for a brush and a duration; not yet for a thing's motion or shape |
| "Every instance carries a permanent identity. A copy keeps it. A relabelled copy gets a new one and remembers the old." | Which dot is the same dot is said, not guessed | The first half is built. "Remembers the old", so one becomes the other, is the waiting word `paintFrom` |
| "A particle is a colour. Nothing is made of anything." | A particle is the smallest thing | Agrees. The engine has one palette for a book |
| "What kind it is follows from how it behaves (a flow, an object, a loose body, a force)." | Lines 3 and 5 | Agrees: no kinds are declared. A thing has a picture, or lines, or both |
| "A thing with a look goes by way of a picture to its dots; a thing that runs goes straight from its stroke to a line." | Lines 2 and 5 | The same two sources |
| "One gesture for direction: tap an entity and drag: the way it goes, or the way things run along it." | A line, and what runs on it | The same gesture means both, which is line 5: a thing may run on a line, or its paint may |
| "The doodle; the reading; the book. Changes flow down only. Nobody edits the book." | Line 7's seam, one level up | Agrees. The engine is given a book and knows nothing above it |
| "States stay behind the scenes ... the engine does this by itself when the entity is the same one." | Line 4: a page turn | The same. Built |
| "A marker is one word. It starts a scene." "A new page is blank. Things cross pages only by being pasted." | A page; a page turn | Agrees. Words inside a page are the studio's; the engine sees scenes |

**What the old designer had that the formula did not say:** a use of
a thing may differ from the thing ("tree 3 catches the wind a little
more ... set on this tree, in this scene only"). That is line 6
applied to everything a thing says, not only to a brush. **PROPOSED:**
take it as what line 6 means.

**What it had that I would not bring across:** the wind as a force
that things respond to. It is a third idea beside the tree and the
line, and nothing agreed needs it yet. OPEN.

## 3. One model, said once. PROPOSED, from 1 and 2

| | What it is | What it may say |
|---|---|---|
| **A book** | Things, and scenes | What holds for all of it |
| **A thing** | A set of particles: its pictures, each with its lines. Made once | Its pictures; its lines and what runs on each; its own motions; its children |
| **A scene** | Things, placed. A page of the story | Which things, where; what differs here |
| **A use of a thing** | A thing in a scene | Where, how big; which picture; anything of the thing's, said nearer |
| **A child** | A thing inside a thing: a separate one, or some of its parent's particles | The same as any thing |
| **A line** | A way to go | Its path; what runs on it; how long end to end; what happens at the end |
| **A motion** | A thing told to go somewhere and back, or to turn and back | How far, a duration, a yoyo, an ease |
| **A particle** | A speck of a colour | Nothing of its own: it is a row of numbers |

Two things are told to move, and only two (line 3):

- **A thing, as a whole.** Its motions. Its particles are carried.
- **Particles, each for itself.** Along a line. They leave streaks.

Two things take time, and only two (line 4): a page, and a page turn.

## 4. Where the engine stands against it

**BUILT, and matching:**

- A page and a page turn, each worked out from the tick. Any tick,
  any order.
- Which dot is the same dot is said.
- A thing made once, used on many pages.
- Children, and a thing's own to-and-fro motion (25 Nov).
- A brush and a duration: the nearest said holds.
- The layers written down, with a test that holds the code to them.

**Seams that do not exist, still in the code.** Each is two ways to
say one thing.

| # | The seam | One way it should be |
|---|---|---|
| 1 | A streak drawn through where a dot was on the page, with a yes or no on each shape for who was told | **Closed, 26 Nov:** a streak is the dot's own way, and the strokes keep nothing (`particle-two-clocks.md`, section 14). The yes or no on a shape still stands, harmless, and is Craig's to remove |
| 2 | `on`, beside `children` | A child |
| 3 | "Pieces" of a thing, and a swing that names a part, beside `children` | A child that is some of its parent's particles |
| 4 | `swing` and `slide`, written on a picture, beside a thing's `effects` | A thing's motions: a move, a turn, and whether it comes back or starts again |
| 5 | A line written inside the picture it runs on | A thing's lines, said by themselves |
| 6 | A use of a thing can say where and how big, but not how it moves | The nearest said holds, for everything a thing says |
| 7 | Plain words and engine words mixed (`duration`, `effects` beside `holds`, `as`, `lies`) | One vocabulary. Plan: `particle-names.md` |

**Not kept at all:** five words the book says: `wind`, `arc`, `loose`,
`paintFrom`, `through`. And a fault: `slide` with paint on a line
flings dots off the page.

## 5. The work, in order. PROPOSED

Each step closes a seam. None adds a feature. After each, every test
passes and the card agrees with the processor.

1. **Streaks are the dot's own way** (seam 1). The one place the
   formula is broken, not only said twice.
   **Under step 2, built 26 Nov:** a thing made of things, and a page
   of the book as one (`particle-transition.md`, 9.6). It is the block
   step 2 stands on.
2. **One way to hold a thing** (seams 2, 3): `on` and pieces become
   children. The gull's wings and the maple come into line.
3. **One way to carry a thing** (seam 4): swing and slide become a
   thing's motions. The `slide` fault is mended here, where it lives.
4. **Lines by themselves** (seam 5).
5. **The nearest said holds, for everything** (seam 6).
6. **One vocabulary** (seam 7). Last, so that it is done once.

Then, and only then, what is new: the book's waiting words; a line
that carries things; anything made out of thin air.

## 6. How each step is judged

Craig, 25 Nov: "I don't want to chase visuals. I want to make sure
that it's performant and that ... the shape of the code looks great."

And, 26 Nov: "The most important part is how well the code is shaped.
What falls out of that is performance; it's architecture th[e]n
performance. Those are the most important order of operations."

**In this order:**

1. **The formula:** which line it serves, and that the code says it
   one way.
2. **The shape of the code:** each rule said once, in one place. A
   step that closes a seam should leave less code than it found.
3. **Performance:** it should fall out of the shape. Measured, and
   third.

Never by how it looks. Whether the graphics card can do a thing is
one input to the shape, not the foundation.

## 7. What has been tried and set down

So that it is not proposed again.

| What | Why it fell |
|---|---|
| A page's own time, so a thing can go once | What goes once is a page turn's (line 4) |
| A move as a page turn that plays by itself | It moves each dot by itself, not the thing |
| Parallax, by where the eye is | Built, then taken out: "I'd prefer less for now" |
| A dot says how far it was carried | Read cold: wrong through a page turn, and cannot say a turn |
| A child taking a share of its parent's motion (`amount`) | Mine, made up to make an example neat. A third idea |
| The "moves" language and JS API of `particle-blocks-api.md` | Read cold twice, found unfinished. Only the brush was built |

## 8. Open, and his

- **The wind.** A force things respond to, as the old designer drew
  it; or only lines and motions? Today the book's `wind` means how a
  page turns.
- **Seam 6.** Does "the nearest said holds" reach a thing's shape, as
  the old designer had ("this one leans out over the water"), or only
  how it moves?
- **A very long streak** would cost far more under seam 1's mend than
  it does today. He once asked for it as a knob.
