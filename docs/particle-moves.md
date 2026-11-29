# A move on a page, played by itself: a sketch

**Status: history.** A sketch that was not built, and fell. What is
true of the engine now: `particle-blueprint.md`.

25 November 2026, for Craig to read before anything is built.
**Nothing here is built.** It is short on purpose.

**Read section 11 first.** Homework done after this was written
found that a curve does not fit it. Sections 3 to 10 are left as they
were written.

## 1. What it is for

A thing moves on a page without the reader tapping: the boat crosses,
then rests. It is the first of the old engine's abilities to bring
across (`particle-blocks.md`, section 10).

## 2. What is already there

Tested on 25 November (`particle-behaviour.md`, section 24): write the
same page twice with the boat in two places, turn from one to the
other, and

- nothing but the boat moves, by so much as a millionth;
- the boat is carried in step, and drawn as dots;
- paint elsewhere keeps flowing.

So the engine can already do the motion. What it cannot do is start
it by itself.

## 3. What you would say in the book

A page may say what happens next on it, with `then`:

```json
{
  "line": "(a line of the test story)",
  "holds": {
    "river": { "at": [0.05, 0.52], "size": 0.62 },
    "boat": { "as": "v068", "at": [0.1, 0.3], "size": 0.12, "on": "river" }
  },
  "then": [
    { "after": 2, "takes": 4, "holds": { "boat": { "at": [0.4, 0.45], "size": 0.2 } } }
  ]
}
```

Read aloud: two seconds after the page has arrived, over four
seconds, the boat goes to here and grows to this.

| Word | Means | If not said |
|---|---|---|
| `then` | What happens next on this page, in order | Nothing: the page rests, as today |
| `after` | Seconds to wait, once the page (or the move before) has arrived | 0 |
| `takes` | Seconds the move takes | The page turn's own time |
| `holds` | Only what is different. Everything not named stays as it is | |

`takes` is a word the book already says once and the engine does
nothing with. This gives it its meaning.

**That last line is wrong** (found 25 Nov, `particle-travels.md`
section 10). The record already gives `takes` a meaning: how long the
move *to* a page takes, at a page turn (ledger 3.7). It is not free
to be used for this.

A thing may also change its picture in a move (`"as": "v135"`). That
is the boat turning while you watch, and it needs nothing more.

## 4. What the reader sees

1. They tap. The page arrives, as today.
2. After `after` seconds, the move begins by itself.
3. Over `takes` seconds the boat goes from its first place to its
   next. Nothing else on the page changes.
4. It rests there. If there is another move, it follows.

Coming back to the page later, it plays again from the start.

## 5. What happens if they tap in the middle

The same as tapping in the middle of a page turn today: the next page
sets out from what is showing at that moment. The boat is wherever it
had got to. The rest of the page's moves are dropped.

## 6. How it would be built

**Below the show, nothing changes.** A move is a page turn in which
nothing travels. So:

| Part | Change |
|---|---|
| Reading the book (`said.js`) | Each move becomes a placing of its own: the page's `holds` with the move's laid over. The engine below sees more pictures, and knows which page each belongs to |
| The book (`book.js`) | It counts pages, not pictures. "Page 6 of 12" stays true |
| The show (`show.js`) | **The real work.** Below |
| The graphics card, the strokes, the painter | Nothing |

**The show.** Today it keeps what was tapped, and works out what is
shown from that and the tick. With moves, the times of a page's moves
follow from when it was tapped and from the book: the first begins at
the tap, plus the turn's time, plus `after`. So they need not be kept.
They are worked out, like everything else.

That keeps the rule Craig asked for: any tick, in any order, the same
answer.

## 7. What it does not do

Each is left out on purpose.

| Not in this | Why |
|---|---|
| A curve. The boat goes straight | The gull's arc is its own piece |
| A move that loops for ever | That is paint on a line, or the clouds. Not a move |
| A move that waits for a tap | That is a page turn |
| Sharing what did not change | Each move is a whole page of dots again. Fine for a few moves |

## 8. What I am unsure of

1. **The show is where Astra's review was hardest.** It keeps two
   turns, and a tap takes its settings when it is made. A page with
   three moves is four turns from one tap. I would make the moves of
   one tap one thing the show keeps, not four. This needs care, and a
   cold read.
2. **Memory.** A page with three moves is four pages of dots. I do
   not know where that starts to matter on a phone.
3. **The word.** `then` reads well to me. It is yours.
4. **Whether a move may bring a thing onto the page, or take one
   off.** The engine would do it, as it does at a page turn. I would
   allow it and not build anything special for it.

## 9. How I would know it is right

- A test first: the times of a page's moves are worked out from the
  tap and the book, and are the same asked forward, backward, or
  straight at one tick.
- The measurement already made holds: in a move, nothing else moves.
- "Page 6 of 12" on a page with moves.
- A tap in the middle of a move goes on from what is showing.
- You look at the boat crossing page 6.

## 10. What I need from you before building

- Is `then`, `after`, `takes`, `holds` how you would want to say it?
- Should a move play every time the page is come to, or only the
  first time?

## 11. Homework, done before building (25 November)

Craig: "sounds good", to two pieces of homework with no change to the
engine. Both were measured on page 7, written three times with the
boat in three places.

### 11.1 Can the show work a page's moves out from the tap? Yes

| Asked | Measured |
|---|---|
| Can every move of a tap be made at the tap, ahead of its time? | Yes. Made twice, the same to the bit |
| Asked forward, then backward: the same? | Yes. No difference at all, over some 50 ticks |
| Does anything but the boat move? | No. Nothing, in either move, whether the move sets out the moment the page arrives or two seconds after |
| Is the boat drawn as dots? | Yes. Its longest streak is none |
| A tap in the middle of a move | It goes on from what is showing. No dot is lost |
| How long to make one move | 12 to 50 thousandths of a second on a full page; 3 to 17 on a phone's count |

**What changes in the sketch:** the show would keep two *taps*, each
with its moves, where today it keeps two turns. That is the "one
thing, not four" of section 8. It is a small change, and it held.

**Not measured:** how much memory it takes on a real phone. Each move
is still a whole page of dots again.

### 11.2 Is a straight move a case of a curve? No

In a page turn, a dot that stays the same dot goes **straight from
its own place to its own place.** Each dot by itself. The engine is
not moving the boat. It is moving 3,476 dots that happen to agree.

| The boat, in one move | Its shape half way |
|---|---|
| Moved and grown | Right. Half way between the two sizes |
| Faced the other way | Wrong. Squashed flat, then opened out again |
| Tilted | Wrong. Neither one tilt nor the other |

So a move made this way can go straight and can grow. It cannot
turn, and it cannot follow a curve, because no dot knows it is part
of a boat.

That is against the one rule (`particle-blocks.md`, section 3): the
thing was told to move, and its dots ride along. Here the dots were
each told.

### 11.3 What the engine has that does fit

The clouds. Their whole placing is carried sideways, worked out from
the tick, and their dots ride along. That is "the thing was told". It
is how a thing would run on a line, curved or straight, to and fro or
round again (section 4 of the blocks: "a line is only a line").

It has a gap of its own: the clouds go for ever, so they need no
beginning. A boat that crosses once and rests needs to know **when
the page was come to.** Nothing in a page knows that today.

### 11.4 What I make of it

| Ability | The way that fits | What it needs |
|---|---|---|
| A thing travels a line | Its placing worked out from the tick, as the clouds' is | For "once, then rest": when the page was come to |
| A thing shuffles its pictures while watched | A page turn that plays by itself: this sketch | When the page was come to |

- **Both need the same one new thing: a page's own time, begun when
  it is come to.** That is the piece to design first.
- **`then`, as sketched, is right for shuffling pictures and wrong
  for travelling.** I had it as the way to do both.
- A thing that goes **to and fro** on a line, or round again, needs
  no beginning at all. It may be the smallest thing to build and look
  at.

**What followed:** a sketch of a thing on a line,
`particle-travels.md`.

**How sure:** 11.1 and 11.2 are measured. 11.3 and 11.4 are read from
the code and reasoned. I have not measured what it takes to carry a
thing along a line that is not level, on the processor or on the
card.
