# The blocks, in plain words

**Status: current.** The formula (section 0) is agreed.

25 November 2026, with Craig. **This is the one page that says the
design.** Where another page differs from it, this one is right.

- How it was reached, and every wrong turn: `particle-behaviour.md`.
- His words: `particle-ledger.md`, 3.12, 3.13, 4.25 to 4.48.
- The engine as it is built: `particle-blueprint.md`.
- The first piece to build, said exactly: `particle-blocks-api.md`,
  section 16.

Every line below is marked **AGREED** (Craig said it or said yes to
it) or **PROPOSED** (Claude's, not yet agreed).

## 0. The formula. AGREED (25 Nov, late: "Yes, that's it")

Seven lines. The work is judged by these, by the shape of the code,
and by its cost: not by how a thing looks (ledger 11.37).

1. **A tree of things.** A thing is a set of particles. It may hold
   things: separate ones, or some of its own particles. A single
   particle is the smallest thing. A child rides its parent.
   (Craig, 26 Nov: "I wonder if it's all just one thing" ... "don't
   bother splitting, trying to create a seam where one doesn't really
   exist.")
2. **A thing is a sprite:** one or more pictures of it, that can be
   shuffled through.
3. **Who was told to move.** A dot's own motion leaves a streak. What
   carries a dot leaves none. So a streak is the dot's own way, with
   everything that carries it held as it is now.
4. **Two kinds of motion in time.** What goes for ever belongs to a
   page, worked out from the tick. What begins and ends belongs to a
   page turn, worked out from the tap and the tick.
5. **A line is only a line.** What runs on it is said apart.
6. **The nearest said holds.** A brush, a duration: said on a book, a
   page or a thing, and the nearest one wins.
7. **How paint is laid is the drawing's.** What is above says where a
   dot is and how it came; the drawing decides the rest.

**How the work is judged, in this order. AGREED.** (Craig, 25 and 26 Nov 2026;
ledger 11.37, 11.43.)

1. **The formula.** Seven lines, agreed: `docs/particle-blocks.md`,
   section 0. A change says which line it serves.
2. **The shape of the code.** The architecture: each rule said once,
   in one place; no seam where one does not exist; nothing bolted on
   and nothing patched over.
3. **Performance.** It should fall out of a good shape. It is measured,
   and it comes third.

Never by how a thing looks. "I don't want to chase visuals." "The most
important part is how well the code is shaped. What falls out of that
is performance; it's architecture th[e]n performance. Those are the
most important order of operations."

Line 1 takes the place of "three sizes, and no more" in section 2: it
is one idea, repeated. "Piece", "part" and "particle" are not three
ideas: each is a thing. The gull's wing is a child that is some of
the gull's own particles. Particles are kept as rows of numbers, for
cost; that is how they are stored, not what they are.

**Where the code does not yet match:**

| Line | The code today |
|---|---|
| 1 | A page is a thing made of things (26 Nov). Pieces and a swing's part still stand beside the tree, and a child is placed by adding |
| 3 | Mended, 26 Nov: a streak is the dot's own way. A yes or no on a shape is left over, and `slide` is a second copy of a dot's run |
| 5 | A line is written inside the picture it runs on |
| 6 | Kept for the brush only, and not in the nearest order |

Everything that does not yet match, and the order to mend it:
`particle-consistency.md`.

## 1. The words

| Word | Means |
|---|---|
| A page | One picture of the story |
| A thing | Something on a page: the boat, the gull, the river, a hill |
| A picture | One way a thing looks. A thing has one or several |
| A dot | One speck of paint. A picture is made of dots |
| A line | A line drawn with an arrow, to say "this way" |
| A brush | How long a streak a moving dot leaves |

Words I used before and have dropped: scene (a page), entity (a
thing), form (a picture), part (a piece of a thing: see 2).

## 2. What a thing is. AGREED, and locked (3.12)

"We have an object, an entity, it's a sprite. I want to lock in what
a thing is. It's a sprite that we can shuffle through."

**Three sizes, and no more:** a page, a thing, a dot.

A thing is a sprite: one or more pictures of it, that can be shuffled
through. The boat has sixteen. The gull has five. Most things have
one.

A landscape is not a thing. It is a page with several things on it.

There is no "piece of a thing". Two things in the book use pieces
today and are out of line with this: the gull's wings, and the maple.
How they are brought into line is not decided.

## 3. The one rule. AGREED (4.39)

**When something moves, ask who was told to move.**

| Who was told | Example | How it is drawn |
|---|---|---|
| The dots | "Flow along this line": the river's water | Each dot leaves a streak, as long as its brush |
| The thing | "Rock back and forth": the boat | Its dots ride along, and are drawn as dots |

A thing may be told a brush, if a streak is wanted. That is a knob.

## 4. A line is only a line. AGREED (4.46, 3.13)

"A line might have an object running on it, right? A line could
presumably not have anything attached to it but then it would just be
a line."

- A line is drawn by itself. What runs on it is said apart.
- Paint may run on it. A thing may run on it. Nothing may.
- "We can have a line where a shape travels between both ends. Could
  be the leaves of a maple." "Go from one end to the next, and then
  back."

## 5. Who draws what. AGREED (4.40)

"There's probably a [Bézier] curve, and the way that paint draws
around that is up to the painting engine."

What is above says the curve a dot came by. How paint is laid round
that curve is the painter's.

## 6. How to choose. AGREED (4.45)

"Choose the options that actually fit with the algorithm that we
pick. That isn't bolted on." Where two ways both fit, it is a knob.

## 7. One engine. AGREED (25 Nov: "that sounds really good. Let's go")

- One engine, with one painter built into it. No painter that plugs
  in from outside, for now.
- Inside it, two steps kept apart: where is every dot and what was it
  told; then, how it is drawn. That is why the engine can be tested
  with no screen.
- The old engine stays set aside. It is the list of what is wanted.
  It is not gone back to.

## 8. How a thing or its paint may go. PROPOSED

| Choice | The ways |
|---|---|
| Along a line, or about a place | The river goes along. The boat rocks about its keel |
| Onward, or to and fro | The river goes onward. The hills' paint goes and comes back |
| At the end of a line | Round again; given again as another dot; gone; arrive and stay |
| How alike | In step, or each a little behind. Alike, or each a little different |
| A life | For ever, or it comes and goes |
| Pace | How fast |
| Brush | How far back in time a streak reaches |

Pace and brush are two numbers. A slow river may have a long brush,
and slow hills a short one. His, twice (4.14, 4.33). How the two are
written in the book is proposed.

## 9. What is built first. AGREED to build (25 Nov)

**The brush.** One more number on a dot. What is carried is drawn as
a dot. Everything else is drawn as today.

It is said exactly, for two builders working apart, in
`particle-blocks-api.md`, section 16.

## 10. What comes after, in order. AGREED as the order (25 Nov)

The old engine's abilities, brought across one at a time, in the new
engine's rules. He sees each before the next.

1. A thing travels a line: the boat, a leaf.
2. A thing shuffles through its pictures while it is watched.
3. Paint handed from one thing to another, and the winds.

## 11. Left for later, on purpose

- Whether the gull's wings become pictures to shuffle through.
- Whether a line is measured flat or as its thing lies.
- A different painter, such as watercolour. Building in Rust.
- A dot painted as a shape, such as a leaf (`particle-behaviour.md`,
  section 23).

## 12. Where the engine is not yet in line with this

| This page says | The engine does today |
|---|---|
| What is carried is drawn as dots | Everything that moves leaves a streak |
| A thing may travel a line | Only the clouds are carried, and only level |
| A thing shuffles through its pictures | Only at a page turn |
| Three sizes | The gull and the maple use pieces |
| A line is said by itself | A line is written inside what runs on it |
| What is a thing's is said once | The boat's rocking is written on each of its sixteen pictures |
| A life is apart from a movement | A star twinkles by running a tiny arrow |

## 13. How sure I am

- Sections 2 to 7 are his. I am sure of them because he said them.
- Section 8 holds for every motion inside a page of the storybook,
  counted from the book's file. It was read cold twice. Both readers
  said it names things well and does not yet show how they join.
- I was wrong on paper many times in one day. The test of this page
  is the first piece, built.
