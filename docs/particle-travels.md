# A thing on a line, and a page's own time: a sketch

**Status: history.** A sketch that was not built. What is true of the
engine now: `particle-blueprint.md`.

25 November 2026, for Craig to read before anything is built.
**Nothing here is built.** It follows the homework in
`particle-moves.md`, section 11.

## 1. What it is for

A thing travels a line: the boat along the river, a leaf down from
the maple. The first of the old engine's abilities to bring across
(`particle-blocks.md`, section 10).

It is built the way the clouds are carried: the thing is told, and
its dots ride along. Not the way a page turn moves dots.

## 2. What you would say in the book

Your words (4.46): a line is only a line. What runs on it is said
apart. So a page says its lines, and a thing says which one it goes
along.

```json
{
  "line": "(a line of the test story)",
  "lines": {
    "crossing": [[-0.3, 0.5], [0, 0.56], [0.3, 0.5]]
  },
  "holds": {
    "river": { "at": [0.05, 0.52], "size": 0.62 },
    "boat": {
      "as": "v180", "size": 0.3, "on": "river",
      "along": { "line": "crossing", "pace": 0.05, "ends": "back" }
    }
  }
}
```

Read aloud: the boat goes along the crossing, slowly, and at the end
it comes back.

| Word | Means | If not said |
|---|---|---|
| `lines` | The page's lines, each by a name: points on the page. A smooth curve is drawn through them | The page has none |
| `along` | The thing's middle goes along this line. It says no `at` | The thing stays at its `at`, as today |
| `pace` | How fast, as seen: page-widths a second | It must be said |
| `ends` | What happens at the end of the line: below | `back` |

| `ends` | The thing | Needs a beginning? |
|---|---|---|
| `back` | Goes to the end, slows, and comes back. For ever | No |
| `round` | Leaves at the end and starts again at the start | No |
| `stay` | Goes once, and rests at the end | **Yes** |

Two points make a straight line. So a straight move is a case of a
curve, which the page-turn way could not give.

## 3. What the reader sees

- `back` and `round`: like the clouds. Whenever the page is come to,
  the thing is wherever it has got to. There is no beginning.
- `stay`: the page arrives; then the thing sets off, goes once, and
  rests. Come back to the page later, it goes again.
- The thing keeps its shape all the way. It is drawn as dots.
- If the thing rocks, or its paint runs, it does so as it goes.
- A tap in the middle: the next page sets out from where the thing
  has got to. Nothing special is built for that.

## 4. A page's own time

Only `stay` needs it.

Today a page is asked one thing: "what do you hold at this tick?"
The clouds answer from that alone. A boat that goes once cannot: it
must know when it set off.

**So a page is asked with two numbers: the tick, and the tick it was
come to.** The show knows the second: it is the tap, plus how long
the turn takes. It is worked out, not kept. Any tick, in any order,
still gives the same answer.

The same number is what a page turn played by itself would need
(`particle-moves.md`): "two seconds after the page was come to". One
new thing, used by both.

## 5. How it would be built

Read from the code, not yet measured.

| Part | Change |
|---|---|
| Reading the book (`said.js`) | The words above. A thing that says `along` and `at` both is refused |
| A page (`scene.js`) | A thing's placing gains "goes along this line, at this pace, ending so" |
| Where the dots are (`held-at.js`) | One sum: how far along at this moment; so, how far the thing's middle is from the start of the line. Added to every dot of the thing alike |
| The graphics card (`card-scene.js`) | The same sum once a frame, handed over as two numbers for each thing. The clouds' carrying already goes this way |
| The strokes, the page turn, the show | Nothing, for `back` and `round` |
| For `stay` | The page's own time, through the show, a page turn, a page, and the card. **This is the larger piece** |

**Why I think it is not bolted on:** it is the clouds' way, made to
follow a line instead of going level. It adds no new kind of thing.
A dot's name does not change, so page turns pair dots as they do
today.

## 6. What it does not do

| Not in this | Why |
|---|---|
| The thing turning to face the way it goes | A boat going `back` goes backwards. That may look wrong. It is yours to see, and would be a knob |
| Growing or shrinking as it goes | The boat's size is said once. Going far up the river it would not get smaller |
| Passing in front of, then behind, something | What is painted over what is settled when the page is made |
| A thing's paint keeping only its own streak | Paint that runs on a carried thing still has the thing's motion in its streak. Known, set aside |
| A leaf drawn out along its line | That is paint on a line, and is there today |

The first three are real limits. I would rather you saw the plain
piece before I add any of them.

## 7. What I would build first

**`back` and `round` only.** No page's own time. It is the small
piece: one sum in two places, and words in the book.

Then you look at the boat going to and fro on the river. If that is
right, `stay` and the page's own time come next, and with them the
page turn that plays by itself.

## 8. What I am unsure of

1. **Nothing here is measured.** The last sketch read well and one
   half of it was wrong. The test of this one is the first piece,
   built.
2. **Where the page's own time is carried.** A page is made once and
   shared by every turn to it, on the processor and on the card. So
   the time cannot be kept in the page; it has to be asked with. I
   have not designed that, and it is where a fault would hide.
3. **`on`.** The boat stands "on" the river, which settles how deep
   it is from where its foot is. A boat that moves has no one foot.
   I would take the start of the line, and say so.
4. **The words.** `lines`, `along`, `pace`, `ends`; `back`, `round`,
   `stay`. They are yours.

## 9. How I would know it is right

Tests first:

- Nothing but the thing moves, by so much as a millionth.
- Every dot of the thing is the same distance from every other, all
  the way: it keeps its shape.
- No dot's name changes; a page turn to and from the page pairs the
  same dots as today.
- It is drawn as dots, however fast it goes.
- The card and the processor agree.
- Any tick, in any order, the same answer.
- The book as it is today: no dot moves.

Then you look.

## 10. Found before building: the book already says how a thing moves

25 November. Craig had said "okay sounds good" to building `back` and
`round`. Before writing the tests I read the words the book says that
the engine does not yet keep. **I should have read them before
sketching.** Nothing was built.

### 10.1 Three words wait, and all three are about a thing moving

| Word | Where the book says it | What the record says it means |
|---|---|---|
| `takes` | Page 6: `"takes": 3` | How long the move to that page takes (3.7: "moves from place to place smoothly, not at an even speed") |
| `arc` | The gull: `"arc": true` | She goes on a low arc from place to place (3.7) |
| `through` | The boat, on page 6 and page 7 | The views of itself it comes round through on the way (3.6: "Much smoother") |

All three are said of a **page turn**. None is about a thing moving
on a page that stays.

### 10.2 What the book does at its page turns today (measured)

Every page turn, each thing on both pages that is placed differently:

| Turn | The gull | The boat |
|---|---|---|
| 2 to 3 | Another picture, another place | |
| 3 to 4 | Another picture, another place | |
| 4 to 5 | Another picture, another place | |
| 5 to 6 | Same picture, another place: keeps its shape | Another picture, another place |
| 6 to 7 | Another picture, another place | Another picture, another place |
| 7 to 8 | Same picture, another place: keeps its shape | |
| 8 to 9 | Another picture, another place | Another picture, another place |
| 9 to 10 | Another picture, another place | Another picture, another place |
| 10 to 11 | Same picture: keeps its shape | Same picture: keeps its shape |
| 11 to 12 | Same picture: keeps its shape | |

- **The story moves the gull at every turn after the first, and the
  boat at five.** A thing moving from place to place is already the
  heart of the book, and it happens at the page turn.
- With the same picture at both ends, the thing keeps its shape.
- With another picture, each dot goes to its place in the next one.
- What the book asks for and does not get: how long (`takes`), the
  gull's arc (`arc`), the boat's views between (`through`).

### 10.3 What this does to the sketch

- **Sections 1 to 9 stand as a design for a thing moving on a page
  that stays.** That is your thought of 25 Nov (3.13: a shape that
  travels between both ends of a line, and back).
- **It is not what the book is waiting for.** No page of the book
  says anything like `along`. The book says `takes`, `arc` and
  `through`.
- **The two are the same kind of thing.** In both, the thing is told
  and its dots ride along. An arc at a page turn is "added to every
  dot of the thing alike", as `along` is.

### 10.4 Not measured

What `arc` and `through` take to build. I have only counted where
they are said and what happens there today.

## 11. Does what comes next fit what is built? (25 November)

Craig: "I want to make sure that everything we build on top of what
we have actually fits, and fits well ... and that what we have built
now is the right lego blocks. Well put together." Nothing built.

### 11.1 The two blocks for motion

| Block | It answers | Worked out from |
|---|---|---|
| A page | What goes for ever: the river's paint, the clouds, the boat rocking | The tick alone |
| A page turn | What has a beginning and an end: a dot going from one place to another | The tap, and the tick |

**Every next piece belongs to one of the two.** None needs a third.

### 11.2 Each next piece, and where it goes

| Piece | Block | How it fits | How sure |
|---|---|---|---|
| `takes` | Page turn | A turn already has one length. The book says it for a page; the show's own holds where the book says none. The same pattern as the brush | Read. Small |
| `arc` | Page turn | A dot's way may already be "drawn aside": that is how a river bends travelling paint. An arc is every dot of the gull drawn aside alike, so she keeps her shape. The card already reads it for each dot | Read, not measured |
| `through` | Page turn | The same "drawn aside": each dot drawn toward its place in each view between | Reasoned. How it looks is yours. Least sure |
| A thing to and fro, or round, on a line | Page | The clouds' carrying, along a line | Read, not measured |
| A thing goes once, then rests | Page turn | A page turn that plays by itself. Measured: the show can work it out from the tap, and a thing with the same picture at both ends keeps its shape | Measured |

### 11.3 Withdrawn: a page's own time

Sections 4 and the `stay` of section 2 said a page must be asked with
a second number, the tick it was come to. **It need not.** What goes
once has a beginning, and so it is a page turn's. A page stays what
it is: worked out from the tick alone.

That was the one piece that did not fit, and it is not needed.

### 11.4 What is built: where it is well put together, and where not

Well put together:

- A page and a page turn are each one sum of numbers. Any tick, any
  order. Held by tests.
- Which dot is the same dot is said, not guessed.
- Who was told to move settles how it is drawn. One rule, one number
  on a dot.
- The layers are written down, and a test holds the code to them.

Not well put together, each known:

- **Every sum is written twice:** once for the processor and once for
  the graphics card, held together by checks. Each new piece pays
  that. It is the largest cost of building on this.
- The gull's wings and the maple use pieces of a thing, which a thing
  no longer has.
- A line is written inside what runs on it, not by itself.
- The boat's rocking is written on each of its sixteen pictures.
- The winds, and paint handed from one thing to another, are said in
  the book and not kept. They are the page turn's, and not designed.

