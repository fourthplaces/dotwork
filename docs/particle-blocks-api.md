# The little language, and the API round it

**Status: history.** A proposal. Only the brush was built; the rest
fell (`particle-design-2.md`, section 7). What is true of the engine
now: `particle-blueprint.md`.

Written 25 November 2026, for Craig to judge. **A proposal. Nothing
here is built.**

**Read `particle-blocks.md` first.** It is the one page that says
the design, in plain words, with what Craig has agreed. This page is
older in two ways. It says "entity", "form" and "scene" where that
page says a thing, a picture and a page. And it has a word for a
piece of a thing (`"part"`), which Craig has since taken out of what
a thing is (ledger 3.12). **Only section 16, the brush, is to be
built from.** The rest is a proposal that has not been brought into
line.

**Third draft.** The second was read cold twice, by two readers who
did not see each other's work (`particle-blocks-api-first-read.md`,
and Astra). This draft answers both. Its aim, as Astra put it: that
two builders working apart would build the same `brush`. That is
section 16, and it is the only part fit to build from. Parts one to
four are corrected where they claimed too much, and say plainly what
is still open.

Craig: "the most ergonomic API you can think of." "I'm also talking
about ... the JavaScript API ... how a developer actually feeds data
into this." "Let's write this little language down, and then I would
like to pressure test it." "I'd also like to see what it looks like
if we were to have a watercolor painting engine on top." "I also want
to make sure that this also translates to Rust."

## 1. The whole of it, in one look

```
   a book            paintings
   (plain data)      (plain data)
        \               /
         read            checks every word; refuses a slip by name
           |
         make            once: every form made once
           |
   what was tapped ──> frame(tick)      a plain sum: any tick, any order
                          |
                       a frame          every dot, and the curve it came by
                          |
                       a painter        lays paint round each curve, its own way
```

Five things a developer touches: a book, paintings, a show, a frame,
a painter. Each is plain data or a plain sum.

## 2. What I held it to

1. **The book is the API.** An editor, an AI and a person write the
   same plain data. There is no second way in.
2. **A block reads as a sentence.** Who, does what, along or about
   what, how.
3. **One word for one choice.**
4. **The common case is one line.**
5. **Where you write it is where it is drawn.** In a form: on the
   painting. In a scene: on the page.
6. **A slip is refused by name**, with where it was said.
7. **Nothing that is handed in or out is anything but data.** No
   function is ever given as a setting. That is what lets it be Rust.
8. **A painter is one sum of a frame.** Another painter is another
   sum of the same frame.

---

# Part one: the little language

## 3. A book

```json
{
  "title": "The gull",
  "tempo": 0.6,
  "brush": 0.1,
  "entities": {
    "river": {
      "label": "the river",
      "forms": {
        "flowing": {
          "painting": "land.river",
          "moves": [
            { "dots": "all", "along": [[0.53, 0.16], [0.39, 1]], "pace": 0.09, "brush": 1.5 }
          ]
        }
      }
    }
  },
  "scenes": [
    { "line": "(a line of the test story)",
      "holds": { "river": { "as": "flowing", "at": [0.05, 0.52], "size": 0.62 } } }
  ]
}
```

A book has entities and scenes. An entity has forms. A form has a
painting and moves. A scene holds entities, each placed.

## 4. A move

Each move is one block. Read the river's aloud: all its dots go along
this line, this fast, with a long brush.

**Who.** One of these, or none.

| Word | Means | Painted |
|---|---|---|
| `"dots": "all"` | Every dot of the painting, each for itself | Drawn out by its brush |
| `"dots": { "within": 0.05 }` | The dots within this reach of the line | Drawn out by its brush |
| `"part": "left"` | A named part of the painting, carried | As dots |
| *(none)*, with `about` | The whole thing, carried | As dots |

This is the rule Craig agreed (4.39): what a move is applied to
decides how it is painted.

**Three things the second draft left unsaid, as the engine has them
today.**

- **When two lines both reach a dot,** it goes to the nearer. So
  `"dots": "all"` on each of a hill's three lines does not mean each
  takes every dot. It means: every dot no nearer line takes.
- **Past the end of a line, paint stays.** A dot whose nearest point
  on the line is beyond its end is not on it.
- **A line is only a line.** Craig (4.46): "a line might have an
  object running on it, right? A line could presumably not have
  anything attached to it but then it would just be a line." So a
  line is drawn and named by itself, and what runs on it is said
  apart. With nothing on it, it is a line and does nothing. That is
  not a slip. See "Lines, by themselves" below.

**Lines, by themselves.** A form, or a scene, may have `lines`, each
with a name. A move names the line it goes along.

```json
"lines": { "course": [[0.53, 0.16], [0.59, 0.33], [0.39, 1]] },
"moves": [ { "dots": "all", "along": "course", "pace": 0.087 } ]
```

| What is on the line | Said | Today |
|---|---|---|
| Paint | A move with `dots` names it | Built |
| A thing | The thing's own move, in a scene, names it | Not built. The word is kept as one that waits: the book may say it, nothing is done, and the book read says so |
| Nothing | No move names it | It is a line. An editor may list the lines nothing runs on |

This is how an author works: draw the line first, then say what runs
on it. And the question of what a move with no `dots` means goes
away: a move always says who, and a line never has to.

**Does it fit? Tested, at his asking** (4.47: "I want to make sure
this fits too"). Held against the blocks, the book's file and the
engine.

*It fits, and it removes something the book says three times today.*

| Test | Result |
|---|---|
| The rule that a path is only a path | It is that rule, written down |
| Today's book | Every one of its 17 forms with arrows turns into lines and moves, one for one |
| The sky | Its three forms have the very same four lines and differ only in pace. Today the lines are written out three times. Named on the sky, they are said once |
| How the engine shares dots among lines | Unchanged: a dot still goes to the nearest line that reaches it, among the lines its form's paint runs on |
| A doodle that becomes a Bézier curve | A line may be points, a spiral, or a curve: kinds of line, not kinds of move |
| Rust | A map of names to lines; a move's name is looked up when the book is read |

*It needs four rules it did not come with.*

| Rule | Why |
|---|---|
| **A line has a home.** On an entity or a form, it is in the painting's measure and goes with the thing. In a scene, it is on the page | The agreed two tiers, said for lines |
| **A move names a line of its own home.** Paint runs on its own thing's lines. An object runs on a scene's line | Paint is placed by its thing's frame. It cannot follow a line on the page without knowing where its thing stands, and a form knows no scene |
| **One move of paint to a line** | Two moves each taking "all" on one line would fight. The book never does it |
| **Always named.** No line is written inside a move | I had kept that as a short way. It is a second way to say one thing, which is what he asked not to have. It costs one more line in the simplest case |

*Three places it strains, said plainly.*

- **The falling leaf.** Five leaves share one painting, and each has
  its own line. Each line is really where that leaf falls on the
  page, and is written in the leaf's own measure, thirteen
  leaf-heights long. Named lines keep that as it is. They do not mend
  it.
- **An object on another thing's line:** the boat on the river's
  course. It can be said (the boat's move names the river's line, and
  the scene knows where the river stands). It is not built, and it
  crosses the two homes on purpose.
- **Three things `along` takes are not lines drawn in a place:** an
  arrow of its own for each dot, the way the brush went, and level
  across the page. They stay words of `along`. They are not named
  lines.

*What I said that was wrong:* that one line may carry both paint and
a thing. A line on a painting carries that thing's paint. A thing
runs on a scene's line, or on another thing's line through its frame.
One line can serve both only in the second way.

**What may not be said together.** Each is refused by name: `dots`
with `part`; `about` with `pace`; `"along": "brush"` with `pace`;
`end` with `sway` or with `about`; `again` with `behind`; `uneven`
with `behind`; `"along": "level"` in a form.

**What it does.** One of these, or neither.

| Word | Means |
|---|---|
| `"along": [[x, y], ...]` | Along a drawn line |
| `"along": { "swirl": { "at": [x, y], "size": 0.2, "turns": 1.75 } }` | Along a spiral |
| `"along": { "each": [dx, dy] }` | Along a short arrow of its own for each dot |
| `"along": "brush"` | Each dot along the way the brush went under it |
| `"about": [x, y]` | Turning about a place |
| *(neither)* | It stays. It may still have a life |

**How.** One of these.

| Word | Means |
|---|---|
| `"pace": 0.09` | Onward, this fast. Less than 0: the other way |
| `"sway": { "far": 0.3, "every": 3.3 }` | To and fro: this far, once in so many seconds. `"from"`: where in its sway it begins |

**The end**, for what goes onward along a line. Left out: `"round"`.

| Word | Means |
|---|---|
| `"end": "round"` | Off one end and in at the other |
| `"end": { "again": 0.33 }` | It runs this share of the line, then is given again as another dot of the painting |
| `"end": "stop"` | It ends, and is gone |

**How alike.** Left out: all alike, in step.

| Word | Means |
|---|---|
| `"behind": 0.1` | Each a little behind |
| `"uneven": 1` | Each a little faster or slower |
| `"drift": 1` | Each a little to one side as it goes |

**A life.** `"life": { "every": 3.5 }`: it comes and goes, once in so
many seconds, each dot in its own time.

**Paint.** `"brush": 1.5`: how far back in time its stroke reaches,
in seconds. 0: drawn as a dot.

## 5. The storybook's effects, written

(Lines are cut to two points. Paces and times are the book's own.)

**These are not yet exact.** The first reader wrote real forms in
these words and found that `sway.far` is three different measures (an
angle for a wing, a distance along a line for a hill, a slide for the
ground), that the hills' three lines sway by three different amounts
and not the one I wrote, and that `behind` is two different things (a
wing's lag, by how far out a dot is; a leaf's stringing, by chance).
The words below show the shape. The language is not finished: section
18.

```json
"river":    { "dots": "all", "along": [[0.53, 0.16], [0.39, 1]], "pace": 0.087 }
"galaxy":   { "dots": { "within": 0.075 }, "along": [[0.5, 0.1], [0.5, 0.5]],
              "pace": -0.06, "end": { "again": 0.33 } }
"hills":    { "dots": "all", "along": [[0, 0.4], [1, 0.5]], "sway": { "far": 0.08, "every": 16 } }
"leaf":     { "dots": "all", "along": [[0.5, 0.5], [0.8, 13]], "pace": 0.024,
              "behind": 0.1, "drift": 1 }
"firefly":  { "dots": "all", "along": { "each": [0.08, -0.55] }, "pace": 0.058 }
"twinkle":  { "dots": "all", "life": { "every": 3.5 } }
"ground":   { "dots": "all", "along": "brush", "sway": { "far": 0.022, "every": 11 } }
"wing":     { "part": "left", "about": [0.451, 0.52],
              "sway": { "far": 0.3, "every": 3.3 }, "behind": 0.25 }
"rocking":  { "about": [0.5, 0.8], "sway": { "far": 0.05, "every": 6.25 } }
```

And one written in a scene, because it is on the page:

```json
"holds": { "clouds": { "at": [0, -0.42], "size": 1.1,
                       "moves": [{ "along": "level", "pace": -0.015 }] } }
```

## 6. Said once, and handed down

`brush` and `tempo` may be said on the book, a scene, an entity, a
form or a move. The nearest one said holds.

| Word | Means | If nobody says it |
|---|---|---|
| `"brush"` | How far back a stroke reaches, in seconds | A tenth of a second |
| `"tempo"` | How fast everything in it goes: 1 as said | 1 |

**What gets a brush without being told:** a move that says `dots` and
goes along a line or an arrow of its own. Everything else is drawn as
dots unless it says a brush.

## 7. A painting

Plain data, as it is today. An AI or a tool makes it from an
illustration.

```json
{
  "width": 512, "height": 384,
  "painted": 0.42,
  "palette": ["#1b2a49", "#f3c14b"],
  "x": [12.5, 14.0], "y": [40.2, 41.1],
  "c": [0, 1],
  "a": [30, 32],
  "parts": ["left", "right"], "p": [0, 0]
}
```

Where each dot is; which colour of the palette it is; which way the
brush lay under it (`a`); if the painting has parts, which part each
dot is in; and `painted`, how much of the canvas is paint, which is
how the engine knows how many dots a thing should have. (The second
draft left `painted` out. The engine cannot count without it.)

---

# Part two: the JavaScript API

## 8. Feeding it, and showing it

```js
import { read, make, show, strokes } from '@dotwork/particle-engine';

// 1. Data in. Both are plain data: fetched, typed by hand, or made by an AI.
const said = await fetch('/the-gull.json').then(r => r.json());
const paintings = await fetch('/paintings.json').then(r => r.json()); // { "land.river": {...} }

// 2. Read it. Every slip comes back by name, with where it was said.
const book = read(said, paintings);
if (book.refused.length) throw new Error(book.refused[0].why);

// 3. Make it, once. A tick is one picture of THIS screen: ask it how fast it is.
const rate = await screenRate();                       // 60, 120 ...
const made = make(book, { rate, dots: dotsAt(canvas.clientWidth, canvas.clientHeight) });

// 4. Show it, and paint it.
const story = show(made);
const paint = strokes(canvas);

let tick = 0, last = performance.now();
function draw(now) {
  tick += ticksDue(now - last, rate);                  // as many ticks as time has passed
  last = now;
  paint(story.at(tick));                               // any tick, in any order
  requestAnimationFrame(draw);
}
canvas.onclick = () => story.tap(story.page(tick) + 1, tick);
requestAnimationFrame(draw);
```

(The second draft counted one tick for each picture drawn, at a fixed
120. On a 60 Hz screen that runs at half speed.)

**What a real page also needs, and the second draft left out.** Each
is in the engine today.

| Need | Today |
|---|---|
| Making every scene before the first is shown, saying how far it has come | `madeBefore(book, said, also)` |
| Giving back what the card and the strokes keep | `letGo()` |
| The painter's own settings: darker and smaller with distance | `painter.set(name, to)` |
| How long a dot takes to come and go, turned while it plays | `book.comes` |
| Who works the strokes out: the processor, or the painter's card | `show(made, { strokes: painter.strokes })` |

## 9. Every call

| Call | Given | Gives | What it is |
|---|---|---|---|
| `read(said, paintings)` | A book and its paintings, as data | A book that was read, with `refused`: every slip, and `waiting`: every word not kept yet | A check. Changes nothing |
| `make(book, { rate, dots })` | A read book; ticks a second; how many dots at most | What was made | Once. Each form made once |
| `frame(made, taps, tick, told)` | What was made; what was tapped; a tick | A frame | **The one sum.** The same answer for the same things given |
| `show(made, told)` | What was made | `at(tick)`, `tap(page, tick)`, `page(tick)`, `set(name, to)`, `settings` | A small thing that keeps what was tapped, so you need not |
| `strokes(canvas, told)` | A canvas | `paint(frame)` | The painter the book has today |

**What the second draft got wrong here.** It said `frame(made, taps,
tick)` was one plain sum, with a tap being a page and a tick. Astra
showed it is not: two shows with the same settings at the start and
at the end, the same seed and the same taps gave different frames at
tick 400, because the first tap was made while the window was set
otherwise.

**What is true.**

- **A tap takes its settings and its chance when it is made.** The
  window, the timing curve, the kind of river, and a number of chance
  are fixed into that turn. Turning a setting afterwards is heard at
  the next tap. (The one exception today: a turn's timing curve may
  be turned while it goes.)
- **So what must be kept to show it again is not `{ page, tick }`.**
  It is, for each tap: the page, the tick, the chance it took, and
  every setting as it stood then.

```js
tap = { page: 3, tick: 240, chance: 1836311903,
        told: { window: 5, ease: [0.3, 0, 0.6, 1], river: 'ribbons', shows: 0.1 } }
```

- **Given those, `frame(made, taps, tick)` is one sum.** It may keep
  what it has worked out (which dot became which, where dots were),
  and that is honest as long as throwing it all away gives the same
  answer. That is the test to hold it to.
- **How far back a show promises to go.** Today a show keeps its last
  two turns. Asked about a tick before those, it shows what the
  earlier of them set out from. It does not replay the whole story.
  An editor that scrubs a timeline needs every tap kept, and that is
  not what the engine has. (Decision 7.) *(Since 28 November it is:
  every tap is kept, and a change let go is made again. Ledger 11.68.)*
- **A tap told no chance takes the machine's.** To show the same
  thing twice, the chance it took must be read back and kept.
- **Ticks are whole numbers.**

**What may be told**, and it is all numbers and names:

```js
show(made, {
  page: 0,            // which page first
  window: 5,          // seconds a page turn takes
  ease: 'easeInOut',  // a name, or four numbers. Never a function
  river: 'any',       // which kind of river, by name
  chance: 7           // a number: the same number, the same turn
});
```

## 10. For an editor

```js
said.entities.river.forms.flowing.moves[0].brush = 2;   // change the data
const book = read(said, paintings);                     // read it again
const next = make(book, { rate, dots }, made);          // make it again: what did not change is kept
```

The third thing given to `make` is what was made before. A form whose
words did not change is not made again.

**That is true of less than the second draft said.** One set of
colours and one share of dots are settled for the whole book. Change
a painting, or how thickly a thing is painted, and dots shift on
every page. What is cheap is a change that moves no dot: a brush, a
pace, a place. And the data must be copied before it is changed, or
there is nothing to compare with.

---

# Part three: the painter

## 11. What a painter is handed

One frame. Rows of numbers, one for each dot.

```js
frame = {
  n,                 // how many dots
  now: {             // each a row of n numbers
    x, y, z,         // where it is, and how far back
    r, g, b,         // its colour
    size,            // how big
    seen, here,      // how strong its paint; how much of it is here (0 as it comes and goes)
    brush,           // how far back its stroke reaches, in seconds
    id               // which dot it is; -1: none
  },
  places,            // how many places each curve is said in
  path,              // for each dot, that many places: the curve it came by
  long               // for each dot, how long that curve is
}
```

Craig (4.40): "there's probably a [Bézier] curve, and the way that
paint draws around that is up to the painting engine." The frame is
the curve. The painter is the rest.

**A painter is one sum:** `paint(frame)`. It keeps nothing from one
frame to the next that changes what a tick looks like. So any tick
still looks the same however it was come to.

**What the rows and numbers mean, exactly.** The second draft did not
say.

| | What is so |
|---|---|
| The rows are lent | They are written over at the next asking. A painter that wants to keep one copies it |
| `x`, `y` | In the page's own measure: the page is 2.4 across, its middle is 0, and down is more |
| `id` | Which round of its place a dot is. Never less than 0 for a dot; -1 for a row with none. It tells one dot from the next at the same row. It is **not** a number a dot keeps for life |
| A row | The same row is the same place only while the same thing is shown. At a tap, and when a turn is let go, rows mean other places. `rowsIn` says which is which |
| `path` | For dot i, place j: `path[(i * places + j) * 2]` across, and the next number down. The first place is the farthest back; the last is where it is |
| `places` | The same for every dot of a frame |

**A frame has two shapes today, and a second painter gets only one.**
When the processor works the strokes out, a frame is rows of numbers,
as above. When the graphics card does, which is how the book's page
runs, a frame is sheets on the stroke painter's own card, and no
other painter can read them. So as things stand:

- A second painter, such as watercolour, is handed rows, worked out
  on the processor.
- Or it is built inside the same card, and reads the sheets.

The second draft said "a painter is one sum of a frame" as though
there were one frame. Which of the two a second painter gets is not
decided. It needs a prototype, not a paragraph.

## 12. A watercolour painter on top

```js
import { read, make, show } from '@dotwork/particle-engine';
import { watercolour } from '@dotwork/watercolour';

const paint = watercolour(canvas, {
  paper: 'cold-press',   // the grain it is painted on
  wet: 0.6,              // how far a stroke spreads past its curve
  pool: 0.4,             // how much pigment gathers at a stroke's edge
  bleed: 0.3             // how much neighbours of one depth run into each other
});

paint(story.at(tick));
```

Nothing above the painter changes. The same book, the same moves, the
same frame.

**What it does with a frame, in three passes.** All from the frame.
Nothing kept between frames.

| Pass | What it does | What it reads from the frame |
|---|---|---|
| 1. Lay the washes | Each curve is laid as a wide, soft ribbon. Far things first, each depth a wash of its own, each wash darkening what is under it | `path`, `r g b`, `size`, `z`, `seen`, `here` |
| 2. Pool and bleed | Within a wash, pigment is gathered toward its edges, and neighbours are run together | Only the wash it just laid |
| 3. Paper | The grain of the paper is brought through, more where the paint is thin | Only the washes |

**How the blocks' words read to it.**

| The book says | The stroke painter | The watercolour painter |
|---|---|---|
| `brush`: a long one | A long thin ribbon | A long wet stroke |
| `brush`: 0 | A round dot | A soft blot |
| `here` falling | The dot fades | The wash dries pale |
| `z`: far back | Darker, smaller | An earlier, paler wash under the others |

**What the first reader found wrong with this sketch.**

- **"Each depth a wash of its own" cannot be done as written.** Depth
  is a different number for every dot. And what is painted over what
  is not depth at all: it is the order of the rows, with "on" and
  "under" overriding depth. A wash would have to be one for each
  thing, and a frame does not say which thing a dot belongs to.
- **With nothing kept between frames, it will shimmer.** Pigment
  gathered at the edge of a wash moves whenever the dots do, which is
  every tick.
- **The cost is not small.** A layer of its own for each thing, three
  passes, for some 34,000 soft wide strokes, as often as the screen
  draws.

**What the interface says, and what only a prototype can.**

| | The interface says | Needs a prototype |
|---|---|---|
| That a second painter can be given the same frame | Yes, as rows | Whether it is fast enough from rows |
| That it needs no change above the painter | No: it needs at least which thing a dot belongs to | |
| That it looks like watercolour | | Yes. Nothing has been drawn |

**What watercolour would want that a frame does not say.**

1. **Which thing a dot belongs to.** To paint the boat as one wash and
   not as four thousand blots. The engine knows it; a frame does not
   carry it.
2. **How long a dot has been here.** Wet paint blooms as it is laid.
   A frame says how much of a dot is here, and not for how long.
3. **Real drying.** Paint that stays where it dried, after its dot
   has gone. That is memory, and a painter may keep none. Watercolour
   in this engine is wet paint that is always being laid, not paint
   that dries. That is a real limit.
4. **The order things are painted in.** Today it is the order of the
   rows.
5. **How many ticks make a second.** A brush is said in seconds.
6. **Which way the brush lay under each dot.** The painting knows.
7. **A number each dot keeps for life,** so that grain on a dot does
   not jump. `id` is not that.
8. **That a dot on its way between two things belongs to both.**

---

# Part four: the same thing in Rust

## 13. What makes it translate

| The rule | Why it matters in Rust |
|---|---|
| Everything handed in is plain data | A book and a painting are read straight into types |
| No function is ever a setting | A timing curve is a name or four numbers. A river is a name. A chance is a number |
| One word for one choice | Each choice is one type with a few cases, and the cases cannot be mixed |
| Every sum is of a tick | `frame(made, taps, tick)` borrows what was made and returns rows |
| Rows of numbers | `Vec<f32>`: the same shape the graphics card wants |
| A painter is one sum of a frame | One trait with one method |

## 14. The types, sketched

A sketch to show the shape. It has not been compiled.

```rust
pub struct Move {
    pub who: Who,
    pub what: What,
    pub how: Option<How>,
    pub end: End,
    pub behind: f32,
    pub uneven: f32,
    pub drift: f32,
    pub life: Option<Life>,
    pub brush: Option<f32>,
}

pub enum Who  { Dots(Reach), Part(String), Whole }
pub enum Reach { All, Within(f32) }
pub enum What { Along(Path), About([f32; 2]), Stay }
pub enum Path { Line(Vec<[f32; 2]>), Swirl(Swirl), Each([f32; 2]), Brush, Level }
pub enum How  { Pace(f32), Sway { far: f32, every: f32, from: f32 } }
pub enum End  { Round, Again(f32), Stop }

pub struct Tap { pub page: usize, pub tick: f64 }

pub fn read(said: &str, paintings: &Paintings) -> Result<Book, Vec<Refused>>;
pub fn make(book: &Book, told: Told) -> Made;
pub fn frame<'a>(made: &'a Made, taps: &[Tap], tick: f64, into: &'a mut Frame) -> &'a Frame;

pub trait Painter { fn paint(&mut self, frame: &Frame); }
```

**What the interface says, and what only a prototype can.**

| | The interface says | Needs a prototype |
|---|---|---|
| A book and a painting are plain data | Yes | |
| No function is handed in | Yes, once section 15 is done. It is not so in the engine today | |
| The same sums | Yes | |
| The same answers, to the last digit | No. Rust keeping seven digits will not match JavaScript working in sixteen and storing seven. The record of the book could not be shared | How near, and whether near is enough |
| `frame(&Made, ...)` borrows what was made | No, as sketched. Pictures and turns are made when first asked for. In Rust that is something handed in to fill, or made ahead | Which |

**Five types in the sketch are named and not defined:** `Life`,
`Swirl`, `Told`, `Paintings`, `Refused`. **And `read` as sketched
loses the words that wait** when a book reads clean. The sketch shows
a shape. It is not a design.

**Where the two will differ, honestly.**

- **Reading a book.** In the language, which word you wrote says
  which choice you made (`"dots"` or `"part"`). In Rust that is read
  by hand, word by word, so that a slip can still be refused by name.
  It is a page of plain code, written once.
- **What is kept so as not to work twice.** In JavaScript the engine
  keeps it quietly inside. In Rust it is kept in something handed in
  (`into`). The answers are the same.
- **The graphics card.** Each has its own way to it. The sums said
  for the card are said again either way.

## 15. What in the engine today would not translate, and so is not in this API

Each is a function handed in where data should be.

| Today | In this API |
|---|---|
| A book's paintings are found by a function, `paintingNamed` | A plain map, name to painting |
| A timing curve may be a function | A name, or four numbers |
| A page turn's river may be a function | A name |
| How long a dot takes to come is asked by a function | A number, set by name |
| Who works the strokes out is a function handed to a show | A name: the processor, or the card |
| A page turn's source of chance may be a function | A number |
| Making scenes ahead is told two functions to call | To be designed |
| Each shape gives its places by a function (`spot`) | Inside the engine: not handed in or out, but it is not data, and Rust would write it otherwise |
| The paintings are scripts that leave names for one another | A plain map |

---

# Part five: building it

## 16. The first piece: `brush`, said for two builders

**Only `brush`.** No word of the book is renamed and no call is
renamed in this piece. Everything else on this page waits.

Where a line below is a choice I made, it says so. Where two builders
could both be reasonable and draw different things, the choice is
made here, so that they do not.

### 16.1 Terms

| Term | Means |
|---|---|
| A tick | One picture. `rate` ticks make a second |
| `brush` | A length of time, in seconds, not less than 0 |
| `T` | The show's `stroke`, in seconds, as today (a tenth if not told). It is the brush of paint that travels in a page turn |
| `S` | The farthest back any stroke reaches, in seconds. Worked out, never told: section 16.5 |
| `K` | How many places a stroke is said in. One number for every dot of a frame |

### 16.2 What a book may say

`"brush": seconds` on: the book; a scene; an entity; a form; one
arrow of a form. A number, 0 or more. Anything else is refused by
name, with where it was said.

**0 is said.** A brush of 0 is not the same as no brush said.

### 16.3 A shape's brush

The engine cuts a form into shapes (`painted.js`). Each is one of two
kinds:

| Kind | Which shapes | Why |
|---|---|---|
| **Its own** | Any shape with a move applied to its dots: each shape an arrow makes, to and fro included; and what no arrow reaches, if the form says `runs` or `stroke` (the slide along the brush) | Its dots were asked to move, each for itself |
| **Carried** | What no arrow reaches, if nothing is applied to its dots: it stays, or swings, or is carried sideways | Nothing was asked of its dots themselves |

**One test decides the kind, and it is the rule Craig agreed (4.39):
is any move applied to the dots themselves?** The third draft's first
writing put the slide along the brush with what is carried, to make
the ground crisp. That was an exception bolted on: the slide is a
move applied to dots, so by the rule it is their own. Craig (4.45):
choose "the options that actually fit with the algorithm that we
pick. That isn't bolted on." 

A shape's brush is settled when its scene is made, for that scene:

| Kind | Its brush is the first of these that is said | If none is |
|---|---|---|
| Its own | Its arrow's; its form's; its entity's; the scene's; the book's | A tenth of a second |
| Carried | Its form's | 0 |

**A choice, made here:** a brush said on an entity, a scene or the
book does not reach a carried shape. Only its own form can ask for it
to be drawn out. Otherwise a book that says "brush: 0.3" would blur
every boat.

**Worked on the real book.**

| Said | The river on page 4 | The meadow on page 4 | The hills on page 4 | The boat on page 5 |
|---|---|---|---|---|
| Nothing | 0.1 | 0.1 | 0.1 | 0 |
| The book says 0.3 | 0.3 | 0.3 | 0.3 | 0 |
| Scene 4 says 0.3, and the river's form says 1.5 | 1.5 | 0.3 | 0.3 | 0 |
| The book says 0.3, and the hills' form says 0 | 0.3 | 0.3 | **0**: a zero that is said beats a brush above it | 0 |
| The boat's form `v068` says 0.4 | 0.1 | 0.1 | 0.1 | 0.4 |

### 16.4 What a dot says

`brush` is one more prop of a dot: the tenth, after `here`. **In
ticks,** as how long a dot has left is. (This page first said
seconds. Built, it is ticks: a dot already says time in ticks, and
nothing below a picture then needs to know how many make a second. A
book still says seconds; a picture turns them into ticks.)

- **In a scene:** every row a shape holds says that shape's brush. A
  row with no dot says 0.
- **In a page turn,** by the kind of dot. `t` is the tick asked
  about; `t0` the tick of the tap; `A` and `B` the brush of its place
  in the scene left and the scene come to.

| Kind | Its brush at `t` |
|---|---|
| The same dot; its entity's next form | From `A` to `B` by its own eased share, as every prop goes |
| It only goes | `A` |
| It only comes | `B` |
| It became another thing's, by a river | Below |

**A dot that travels.** It sets out at `s = t0 + wait + rests` and
lands at `l = t0 + wait + takes - rests`, in ticks (the turn's own
numbers for that dot). `T` is the turn's travelling brush, in ticks.
Write `toward(a, b, d)` for "from a toward b, by d at the most":
`a < b ? min(b, a + d) : max(b, a - d)`.

| When | Its brush, in ticks |
|---|---|
| `t < s` | What its place in the scene left gives it now, as every number of a dot. It is not yet travelling |
| `s <= t < l` | `toward(A at the tap, T, t - s)` |
| `t >= l`, and its place still holds the dot that travelled | `toward(v, B, t - l)`, where `v` is what it was at `l` |
| `t >= l`, and its place holds another dot | `B`. A dot given again there is another dot |

In words: **a travelling dot's brush moves toward its target by a
tick a tick.** The target is `T` while it travels and `B` once it has
landed.

(The table first divided by `rate`, from when a dot's brush was to be
in seconds. Astra found it stale. The second and fourth rows are
Astra's findings 1 and 3, mended.)

**Why this is not a choice, but what the algorithm says.** A stroke
is the trail of a dot's own motion. Two things follow, and neither is
special to a page turn:

1. **A trail cannot lengthen faster than time passes.** A second ago
   it reached back so far; now it can reach at most one second
   further.
2. **A trail does not reach back into motion that was not the dot's
   own.** While a dot rode the boat, the motion was the boat's, and
   its brush was 0. Its trail begins where it set out.

The first gives the second, starting from 0. It is the same rule the
engine already has for a dot that has just begun ("a dot younger than
its stroke is drawn from where it began"), met from another side. And
a dot that was already flowing keeps its trail as it leaves, which is
his rule of 21 November (6.2).

**Asked about a tick before the tap:** `A`.

### 16.5 The show, and how far back is kept

- `stroke` stays what a show is told, in seconds. It is `T`. It may
  still be turned while it plays.
- `S = max(T, the longest brush of any shape in any scene of the
  book)`. It is worked out when the book is made and when `stroke` is
  turned. Nobody tells it.
- `K` is what the strokes give today for a stroke `S` long.

(The second draft said a show not told its stroke takes "the longest
brush the book says". A book whose only brush was a hill's short one
would then have cut every river short. That was a plain mistake.)

### 16.6 The strokes

For dot `i` at tick `t`, with `reach = min(its brush now, S)` in
seconds:

1. **Its K places are evenly apart in time over its own reach.**
   Place `j`, from 0 to `K - 1`, is where the dot with the same id
   was at tick `t - reach * rate * (1 - j / (K - 1))`.
2. **That tick need not be whole.** Where a dot was between two kept
   ticks is worked out between them in a straight line, as today.
3. **Its brush now is the one used,** not what its brush was then.
4. **A reach of 0:** all K places are where it is, and its stroke is
   0 long, exactly.
5. **A dot younger than its reach** is drawn from where it began: the
   earliest kept tick at which its row held this id. Its K places are
   evenly apart in time from then to now. This is today's rule, with
   its reach in place of the one stroke length.
6. **How long its stroke is** is the sum of the pieces between its K
   places, as today.

**Choices made here, where two builders would otherwise split.**

| Choice | Made | The other way |
|---|---|---|
| A shorter brush under a longer `S` | Its K places are spread over its own reach | Cut the long stroke short: fewer places, a coarser curve |
| Times between kept ticks | Not rounded to a tick | Rounded: a short brush would step |
| Which brush, when it is changing | Now | Then: a stroke would lag its own length |

### 16.7 The card

The card says the same. `brush` is the third number of a dot's
"sight" sheet, which has room. A change on the card works the table
of 16.4 out from the numbers it already has (the tick since the tap,
and each dot's wait, takes and rests).

### 16.8 The record of the book

Adding a prop changes every number in the record
(`test/the-book-as-it-was.json`), which is made of every prop of
every dot. So:

- The record is taken afresh **once**, in the same commit.
- That no dot moved is shown another way: every row of `x y z r g b
  size seen here` and `id`, of every entity, on all twelve pages, at
  ticks 0, 137 and 1000, is compared with the commit before and is
  the same to the bit.

### 16.9 It is done when these are so

**Set up the same way for all.** The book as it is. `rate` 120, a
budget of 12,000 dots. A page turn made as the tests make one
(`test/the-book.mjs`): a window of 600 ticks, tapped at tick 0, its
river `riverBetween(from, to, 7)`. `T` a tenth of a second unless a
line says otherwise. Pages are counted from 1; a picture's number is
one less. Places are in the page's measure, 2.4 across.

| # | Check | Compare | Expected | Within |
|---|---|---|---|---|
| 1 | **What is carried is a dot.** Turn page 5 to 6. Every row of the boat whose kind is "turned" (3,475 of them), at ticks 150, 300 and 450 | Each of its K places with where it is now; and how long its stroke is | The same; 0 | Exactly |
| 2 | **The river is as today.** Page 4, no tap, ticks 0, 137, 1000. Every row of the river's line (524 rows) | Its K places and its stroke's length with the commit before | The same | To the bit, on the processor |
| 3 | **A brush is a time.** The hills' form says 0.2 and the river's says 1.0, so `S` is 1. Page 4, ticks 480 and 960. Every row of the far hill's first line (55 rows) | Its first place with where the same dot was 24 ticks before; its last with where it is now | The same | A millionth of the page |
| 3a | The same, for the river's line (524 rows) | Its first place with where the same dot was 120 ticks before | The same | A millionth of the page |
| 3b | The same hill rows | Each place between, with a straight line between the two kept ticks either side of its time | The same | A ten-thousandth of the page |
| 4 | **A new dot's stroke grows.** The galaxy's form says 0.5. Page 11, tick 1000. Every row of the galaxy's two arms (416 and 398 rows) whose id 60 ticks before is not its id now | Its first place with where this id was at the earliest kept tick it was there | The same | A millionth of the page |
| 5 | **Paint that leaves is drawn out, from where it left.** Turn page 11 to 12. Every row of the boat whose kind is "became" (2,760), at ticks 150, 300, 450 | Its `brush` with the table of 16.4; its first place with where it was that long ago | The same | A millionth of a second; a millionth of the page |
| 5a | The same turn, every row of the boat that only goes (716) | Its `brush`; its stroke's length | 0; 0 | Exactly |
| 6 | **Who says it.** The five rows of the table in 16.3, each as a book | Each shape's brush | As the table | Exactly |
| 7 | **No dot moved.** No brush said anywhere | Section 16.8 | The same | To the bit |
| 8 | **What changed, and only that.** No brush said. Every stroke's length, all pages, tick 1000, against the commit before | | Unchanged for shapes of the "own" kind (the ground and the maple among them). 0 for shapes of the "carried" kind, which today are not 0: see below | To the bit; exactly |
| 9 | **The card agrees.** Pages 4, 7 and 11 at ticks 0, 137, 1000; the turn 11 to 12 at 150, 300, 450; with check 3's book | The card's rows with the processor's | No name wrong on a dot that is seen; `brush` the same; every place the same | A millionth of a second; a ten-thousandth of the page |
| 10 | **The blueprint says it.** | `docs/particle-blueprint.md` lists `brush` among what a dot has | The blueprint's own test passes | |

**What check 8 will show, measured today** with a stroke of a tenth
of a second, at tick 1000:

| Today | Kind | Its stroke now, at the most | After this piece |
|---|---|---|---|
| The ground, sliding along its brush | Its own | 0.00045 of the page | The same |
| The maple, sliding and swaying | Its own (its dots slide) | 0.00064 | The same, its swaying still in its stroke |
| The boat, rocking | Carried | 0.00086 | 0 |
| The gull, her wings | Carried | 0.015 | 0 |
| The trees, swaying | Carried | (as the boat) | 0 |

So exactly one thing changes: what is carried loses its stroke. That
is the rule he agreed, and nothing else. On a still page the place it
will show is the gull: her wings lose a stroke of about a hundredth
of the page.

**Why not "a fifth of the brush is a fifth of the stroke".** The
second draft asked that. Astra measured it on the real hill and I
measured it again: with the brush cut from 1 second to 0.2, the far
hill's first line keeps 4.1% of its stroke at the turn of its sway
(tick 480) and 20.5% four seconds on (tick 960). A stroke's length
depends on where in its motion the dot is. So the check is of time:
where the stroke begins and ends.

### 16.10 Built, 25 November: what was decided in the building

By Claude, from this brief. Where the building had to choose, it is
said here, so that a second builder can be held to the same.

| Decided | Why |
|---|---|
| A dot's brush is in ticks | Above, 16.4 |
| A dot not made by a picture (one a test makes by hand) has a brush of "all of it": 65,536 ticks | So that a thing which says nothing of brushes is drawn out as before. A number, not "for ever", so that it can go from one dot to another as every prop does |
| `T`, the travelling brush, is a number a change is told, in ticks; and it keeps the brush each row of the scene left had at the tap | A change must give the same answer after the scene it left is let go |
| A dot that travels, and lands last, goes on letting its stroke go after the window | The change is kept a stroke's length after its window already, for this |
| The check page for strokes tells the card's strokes to keep as far back as its show does | It had told them the travelling stroke only |
| "Travelling paint with no stroke" replaces "a stroke of no ticks" in that check | A show now always keeps as far back as the book's own longest brush |

**Its names, after a pass over them** (Craig: "Yes, clean then
commit"). One name for one thing:

| Name | What it is |
|---|---|
| `brush`, on a book, scene, entity, form or arrow | What is said, in seconds |
| `told`, on a shape | Who was told to move: its `'dots'`, or the `'thing'` |
| `brushSaid`, on a frame | What is said for a thing on this page: by its form, and above it |
| `brush`, on a holding | What it comes to, in seconds |
| `brush`, on a dot | The same, in ticks |
| `brush` and `brushAtTap`, on a change | In ticks: a travelling dot's, and what each row had at the tap |
| `lay`, on the card | The way the paintbrush lay under a dot. It had been called `brush` |

**Held.** 259 tests, all pass; ten are the brush's own
(`test/brush.test.mjs`). The card's checks: all 6 yes.

**Measured against the commit before**, with a stroke of a tenth of
a second, tick 1000, every page:

- Every row of `x y z r g b size seen here` and `id`, 735 of 735:
  the same to the bit. No dot moved.
- The strokes of 209 of 245 shapes: the same to the bit. The river,
  the hills, the sky, the ground and the maple among them.
- The other 36 are now drawn as dots, and nothing changed any other
  way: the gull, the four trees, the boat and the clouds.

### 16.11 What this piece does not do

- It does not give a stroke of a dot's own flow with its entity's
  carrying taken out. Flowing paint on a thing that is itself moved
  still has both in its stroke.
- It renames nothing and adds no call.
- It does not make a second painter possible.

## 17. The order I would build the rest in

| Piece | What changes | Before it can start |
|---|---|---|
| 1. `brush` | One number on a dot | Nothing: the three that held it are answered by the algorithm (section 19) |
| 2. Plain data in | Paintings as a map; no function as a setting | Nothing |
| 3. A tap that keeps its settings and its chance | What a show keeps | Decision 7 |
| 4. `moves` | The book's words | The language finished: section 18 |
| 5. A second painter | What a frame is | A prototype |

## 18. What is not finished

**The language.** It can say the river, the galaxy, the fireflies,
the boat and the wings' pivots. It cannot yet say the whole book.
Open, from the first reader:

- `sway.far` is three measures. It needs a unit for each use, or
  three words.
- `behind` is two things. Likewise.
- Two moves on one form need an order. The maple has a slide and a
  sway. The rules for that (`particle-behaviour.md`, section 22) are
  a proposal Craig has not agreed.
- The twinkle as a life alone drops the small run it has today.
- The clouds' slide, said in a scene, is said once for each scene and
  two scenes could disagree.
- `only`, `still`, `swell`, `bulge` and a form's own `density` stay
  as they are, and the page should have said so.
- `dots` would be the third meaning of that word in the engine.
  `tempo` is my word; he asked for things to move slowly, not for
  that.

**The JavaScript calls.** `read`, `make`, `frame` are new names for
sums that exist, but not names only: collecting every slip is new
work (today the first one stops it), and a tap that keeps its
settings is a change to what a show keeps.

**A second painter, and Rust.** Each needs a prototype. The pages say
which claims the interface makes and which only building can.

## 19. What the algorithm settles, what is a knob, and what is still Craig's

Craig (25 Nov, 4.45): "I think there's an aligned answer that fits
with ... the Lego blocks here, and so ... if these are knobs that we
can play with, then sure, I don't see why not having either or. But I
think the thing that I really care about is making sure that ... we
choose the options that actually fit with the algorithm that we pick.
That isn't bolted on."

**Three I had put to him as decisions are not decisions. The
algorithm answers them.** And on the first, my own pick was the
bolted-on one.

| # | The question | What the algorithm says | The knob, if he wants the other |
|---|---|---|---|
| 1 | The brush's own slide: a dot, or a small stroke? | **A small stroke.** The slide is a move applied to dots, so it is their own motion and is drawn out by their brush. (I had said "a dot". That needed an exception.) | The ground's form says `"brush": 0` |
| 2 | The gull's wings on a still page | **Dots.** A wing is a part that is carried | Her form says a brush |
| 3 | Paint that leaves a thing: grow, or appear at once? | **Grow.** A trail cannot lengthen faster than time passes, and does not reach back into motion that was not the dot's own | None. "At once" would draw the boat's motion on a dot that has just left it |

**A fourth is answered by Craig himself** (4.46): a line is only a
line. What runs on it is said apart, and a line with nothing on it is
just a line. So "a line with no `dots`" is not a slip to refuse or a
default to guess. Section 4, "Lines, by themselves".

**What is still his,** each with what it changes in the book.

| # | The decision | On the book | I would |
|---|---|---|---|
| 5 | **A brush said on a scene against one said on a form.** Which is nearer | Scene 4 says 0.3 and the river says 1.5. Form first: the river is 1.5 on every page. Scene first: it is 0.3 on page 4 | Form first |
| 6 | **A brush said on the book does not reach a carried thing.** | A book that says 0.3: the boat stays dots. Otherwise every boat, gull and tree blurs | As written. It follows from the rule: nothing was asked of its dots |
| 7 | **How far back a show can be played.** Two turns, as today; or every tap kept | An editor scrubbing from page 12 back to page 1 | Every tap kept, when an editor is built; not before |
