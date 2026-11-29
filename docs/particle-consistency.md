# Consistency: everything that does not fit, and the one way for each

**Status: current.** The audit and the plan now being built.

26 November 2026, for Craig. **Status: an audit and a plan. PROPOSED.
Steps 1 to 6 of eleven are built (26 to 28 November).** Three parts
were tried on copies and came back reachable: section 4. Ledger 11.52
to 11.61.

Craig: "Consistency is the most important part. Making sure these
lego blocks fit. This is an art project. Part of this art project is
that it doesn't need to be perfect. It just needs to be consistent."
"Tradeoffs are fine for consistency."

## 0. How this was made

Three readers who had not done the work each read a third of the
engine cold: the book's words; the processor's blocks; the card, the
pages and the docs. I checked their strongest claims against the
code. A fourth reader then read this page cold and found faults in
it: three places where my "one way" made a second way, and an order
that did work twice. Those are mended below. Section 6 says what was
run and what was only read.

**What "does not fit" means here:** one thing said or done two ways;
one word meaning two things; two words for one thing; a rule that
holds for some things and not others; a number typed twice; a page
that says what the code no longer does.

There were about sixty findings. They are breaches of **twelve
rules**. The rules are the plan: keep each, everywhere, and the
blocks fit.

## 1. The twelve rules

| # | The rule | Where it comes from |
|---|---|---|
| 1 | **Everything that holds dots says the same things the same way.** | `dots.js`; the formula, line 1 |
| 2 | **On the card, every thing writes its rows where it is told.** | `sheets.js`, "writing" |
| 3 | **Two relations, each said one way.** Who carries whom is the tree: a child, and a child always rides. What is painted over what is the page's. | The formula, line 1; `particle-transition.md`, 9.3 |
| 4 | **Who was told to move.** What carries a thing is its motions. What a dot does of its own is its line's. Each is said one way, and time is said the same way in both. | The formula, line 3 |
| 5 | **A line is only a line, said by itself.** | The formula, line 5 |
| 6 | **The nearest said holds, for every word that carries.** | The formula, line 6 |
| 7 | **One measure of time and one of place.** | New |
| 8 | **A knob is turned one way, and whoever would now say otherwise says so.** | `dots.js`, "retold" |
| 9 | **A number is typed once; a sum is written once for the processor and once for the card.** | `particle-shape.md` |
| 10 | **What is not said is one thing. A word is kept, or refused, or waits. It is never ignored.** | `said.js` |
| 11 | **One name, one meaning.** | `particle-names.md` |
| 12 | **A page of the record says whether it is current.** | New |

## 2. The findings, by rule

Each row: what is there now, the one way, and what the one way costs.
Counts are of the book as it is today.

### Rule 1. Everything that holds dots says the same things the same way

| Now | The one way | Cost |
|---|---|---|
| **A line is the odd holder.** It has a private contract for its ends, writes its sum twice (`at`, `was`), says no record, and its `still.was` gives the rows `at` gives. `through` and `between` are used by no file of the engine | One maker of a line with one sum; it says what it is made of. The three unused makers become test helpers | About 14 tests and 3 demo pages |
| **Only a picture remembers a tick.** A page, a line and a change work the same tick out again: a page is copied 3 to 33 times a tick in a turn | One "same tick, same answer" helper that every holder uses. It rests on rule 8: it is sound only once every holder says when it would say otherwise | Small, after rule 8 |
| **`at` and `was` disagree after a turn is over.** `at` stops asking the page left; `was` still does | `was` follows the same rule | Small |
| **"No dot here" is asked two ways:** by its name, and by how much is seen. Coming and going is by "here" at rest and by "seen" in a turn. A dot that has gone keeps its name, with nothing seen | Name for whether there is a dot; "here" for coming and going; "seen" for paint only. A dot that has gone loses its name | It changes a turn tapped during a turn: done with the turn, rule 10's last row |
| **A turn's length is said five times and its tap four times** | The record says the tap and the length, and nothing else | The card reads one more sum |
| **`firstRow` counts from 1 in a picture and from 0 in a thing.** The first rows are worked out three ways | One count, from 0, worked out once | Small |
| **A picture's top layer still has the parts for many things:** a table of frames, a check for "said twice", a share of its own | It is one thing's, and says so | Small. Names follow in rule 11 |

### Rule 2. On the card, every thing writes its rows where it is told

| Now | The one way | Cost |
|---|---|---|
| **A change does not have the common shape.** It has no rows, no "told", no write from a row. This is the real reason the card refuses a change inside a thing | A change is a writer. The refusal goes | Its sum needs a first row, as a scene's has |
| **Kept and let go three ways:** a scene is never let go; a change is swept; strokes let themselves go. The card as a whole cannot be let go | It falls out of the row above, plus one way to let the card go | A change must say what its ends are told |
| **The card decides one case alone:** how long after a turn the page left is still needed. Said three times | The change says it, on the processor. The show and the card read it | One new word |
| **A dot's reach is written three times,** and two of them lack the guards the first has | One snippet, shared | None |
| **The card has limits nobody holds:** 4 swings, 32 places, and others. One of six is checked | One list of the card's limits, and a check that provokes each | About 40 lines |
| **The card assumes a change's row is the row it left.** True today, said nowhere | It maps both ends, as the processor does | One small grid |
| **The strokes answer in two shapes** (rows; grids) and the painter tells them apart by looking | One name for both | Renames in tests |

### Rule 3. Two relations, each said one way

| Now | The one way | Cost |
|---|---|---|
| **The two are mixed.** `children`: painted after, as deep, rides. `on`: painted after, as deep. `under`: painted before | **The tree is `children`, and a child always rides.** `on` and `under` are the page's order and nothing else; they are not children | None to the book: `on` (4, the boat) and `under` (20) stay |
| **A piece is said two ways.** The maple is four things, each "only" a part. The gull is one thing whose swings name a part | **A piece is a child that is some of its parent's own dots.** Her dots stay hers at a page turn. The formula allows it: a thing may hold some of its own particles | The maple's four names become one |
| **Only a thing's `effects` carry its child.** Its swing, its slide and its stroke do not, though the book's own page says "what moves the parent moves the child" | Everything that carries a thing carries its children | It falls out of rule 4 |
| **A child is placed across the page from its parent, by adding,** and ignores its parent's size, tilt and mirror | **In its parent's plane:** a place is set down by its own frame, and that is a place inside its parent, and so on up. One rule, in one place. **Tried: section 4** | A child's own move is in its parent's measure. A child of a thing that lies back is laid on it. The card takes a tree four deep and refuses a deeper one |
| **The book says no child at all.** Riding is held only by a test | Once pieces are children, the gull and the maple say it | None |
| **A thing shown twice is copied:** seven paintings are shared by 22 entities, and two hills differ only by a label | A scene may hold one thing more than once | A thing's name is the key in four files. Not small |

### Rule 4. Who was told to move

The formula's line 3 makes two families, and they stay two:

- **What carries a thing:** a move, a turn. Said on the thing.
- **What a dot does of its own:** running along a line, to and fro
  along it, sliding along the brush. Said on the line or the paint.

| Now | The one way | Cost |
|---|---|---|
| **Time is said four ways in three units.** A thing's `effects`: seconds one way, to one side. An arrow's `yoyo`: seconds there and back, about the middle. A `swing`: turns a second. A `stroke`: a fixed pace. `yoyo` is yes or no in one and a time in another | **Everywhere: `duration`, one way, about the middle; and `returns`, yes or no.** In both families | Every pace and yoyo in the book rewritten. The six waves move back half a move |
| **A swing is its own mechanism,** inside one of three kinds of shape | A turn about a point: a motion of the thing, with one more number for how it bends | It must reach all three kinds of shape, on both workers |
| **A move is across the page; a turn is in the thing's own plane** | **A move moves where a thing stands, in whatever holds it: the page, or its parent's plane. A turn turns its painting.** I had said "both in the thing's own plane"; tried, that was the odd one: it needed a function of its own and put a thing's place and its move in two planes | None. It is what a move does today, made true down a tree |
| **`still: true`** holds a swing at rest. One use | A thing that says no turn | One edit |
| **`slide` is a second copy of a dot's run.** The thing is "told", so no streak; yet each dot lives a life of its own and goes round by itself. By the formula's line 3 it must be one or the other. Used once, by the clouds | **It is the dots' own run, said by the word that is already there (`runs`), going round.** The `slide` word and its mechanism go: about 95 lines. **Tried: section 4** | The clouds' dots are then their own, so they streak by their brush unless the book says a brush of none. Paint on a line cannot go round, so the fault cannot be said |

### Rule 5. A line is only a line, said by itself

| Now | The one way | Cost |
|---|---|---|
| **A line is written inside the painting it runs on** | A thing's lines, said by themselves | The book's 34 arrows move: 25 paths and 9 swirls |
| **A thing drawn out along a line** (`strung`: the leaves) | It stays as it is. Tried as the way for the clouds, it does not keep a thing's shape: the leaves are drawn out, not carried whole | None |
| **Every line is measured to 0.99999 of itself,** so each round of running paint is a hundred-thousandth short, and drifts over a day | Measured whole | The record is taken again |
| **A line by its length is worked out four times** | Once | Small |
| **A line is measured as its thing lies** in each scene | Said in the blueprint; it is a true cost of a line that lies back | None |
| **"From 0 to 1" is not true of a path:** every leaf leaves it, as far as 8 | A path may leave its painting, and the page says so | One sentence |

### Rule 6. The nearest said holds

| Now | The one way | Cost |
|---|---|---|
| **Each word that carries has its own chain.** The brush: arrow, form, entity, scene, book, and a scene loses to an entity. Density: entity and form. Duration: scene, then the player | **One chain, as the formula says it: the book, the page, the thing, and the nearest wins.** Inside a thing: its parent, itself, its form, its line. Then the use of it in a scene, which is nearest | A scene now beats an entity |
| **A use of a thing can say where and how big, not how it moves** | It can say anything the thing says | It falls out of the chain |
| **For a word that is a list, nothing says whether the nearest replaces or adds.** Motions add today | The nearest replaces, as for every other word. A child still rides: that is the tree, not this rule | The waves say their whole list |
| **The yes or no on a shape** ("its dots were told", "the thing was") decides which brush is heard | Gone. A streak is the dot's own way, so a carried dot has none whatever its brush | "A thing may be told a brush" (4.39) goes with it |

### Rule 7. One measure of time and one of place

| Now | The one way | Cost |
|---|---|---|
| **One length of time has three names in two units:** brush, stroke, tail; seconds and ticks. The default 0.1 is typed twice | Seconds in what is said; ticks from a picture down; the default once. The one name waits for rule 11 | Small |
| **Seconds become ticks in five places, three ways:** not rounded, rounded, rounded up | One sum, in `clock.js` | Some turns change by a tick |
| **Five measures of place:** the page from its middle; a share of the scene; 0 to 1 from the painting's corner, down by its height; a share of the painting's width; and "at the size the thing is itself", which is the size the book first shows it at, so reordering scenes changes what a speed means | **One: a share of the width of whatever holds it, from its middle, across, down and deep alike.** A thing in a page; a child in its parent; a spot in a painting. **Tried: section 4** | The book's numbers converted by a script, and written to six figures or more. Rounded shorter, dots change stream |
| **Speed is divided by a thing's size for an arrow and not for a slide.** "The other way" is said five ways | One unit; one word for the other way | The book respelt |

### Rule 8. A knob is turned one way

| Now | The one way | Cost |
|---|---|---|
| **Several ways:** functions pulled at each asking; setters; `set(name, value)`; a record written in place. One is checked, one is not: a book takes "a dot comes in -3 seconds" | One `set(name, value)` on everything that has knobs, checked | The demo page's sliders |
| **Turning a knob does not always say so.** The book's motion moved 1,475 rows at a tick already asked, and nothing said it had | Whoever would now say otherwise says so, a picture too | The card watches it on a picture |
| **"It must be told" has four signs:** 0, -1, nothing, none | One, and the same one as "not said" in rule 10 | Small |

### Rule 9. A number once; a sum once for each worker

| Now | The one way | Cost |
|---|---|---|
| **Numbers typed in both workers:** the smallest length, the smoothing, how a round names its dot, and others | Said once, and written into the card's sum from there | None |
| **Sums written twice on the processor:** how long a coming dot has been (twice); "from the place it stands on" (three times); a dot's own chance (three forms) | Once each | Small |
| **A check page says an engine rule again,** with other rounding. They agree only because 0.3 of 120 is whole | Always through the show | None |
| **"How near is the same" is typed in four check pages** | Once, with the list of checks | None |
| **What holds the card to the processor lives in the docs folder** | With the engine | A path |
| **Two doors to the card** | The front door | One line |
| **The book cannot say its paintings.** Their files and groups are written in the engine, three names for each | The book lists its painting files | The engine's reader of files leaves the engine |

### Rule 10. Not said; kept, refused, or waiting

| Now | The one way | Cost |
|---|---|---|
| **"Not said" is five things:** not said, 0, an empty list, no, and 9 | Not said | Small |
| **A needed word that is missing fails later,** somewhere else | Refused when the book is read | Small |
| **`faces: 'Left'` quietly faces right** | Refused | One line |
| **`depth` beside `lies` does nothing,** on 14 placings. `on` overwrites depth too | Depth is a number, or far and near. Refused beside `on` | 14 edits |
| **One or a list:** a swing takes either; arrows and effects must be a list; `runs` is one | A word that can be many is always a list | 23 edits today; fewer once swings are motions |
| **Five words wait:** `wind` (all 12 scenes), `paintFrom` (31), `arc`, `loose`, `through` (1 each) | Each is kept or taken out of the book. See section 5 | His to say |
| **A page turn is said in three places:** a scene's duration; a scene's `wind`, which waits; the engine's `river`, told to the player | A scene says `{ duration, river }` | The five wind names are mapped or dropped |
| **A turn's chance is not all of it.** How loosely a dot keeps, how long it takes and when it sets out ignore the turn's chance, and go by the row's number | Mixed in, and by the dot's name | Every judged turn plays differently |

### Rule 11. One name, one meaning

Done last, once, with `particle-names.md`. What the audit adds:

- **One name, two meanings:** `home`, `size`, `as`, `yoyo`, `told`,
  `fill`, `places`, `runs`, `left`, `at` on the show, `firstRow`,
  and `children` (the block's are in painting order; the book's are
  riders).
- **Words this page itself uses twice,** to be settled there: "turn"
  (a page turn; a motion; turned), "line" (the block; a drawn line; a
  scene's `line`), "stroke" (a form's word; a streak's length).
- **Two names, one thing:** faces, mirrored, flip; tilted, turned;
  depth, z; effects, sways; move, by; comes, resting, rests;
  duration, ticks, lasts; speed, pace; brush, stroke, tail.
- **A name that is behind:** a "picture" is one thing's dots;
  `book.picture(n)` gives a page; "the top layer of a scene" is one
  thing's.
- **Makers are named three ways:** `createX`, `xOf`, bare.

### Rule 12. A page of the record says whether it is current

| Now | The one way | Cost |
|---|---|---|
| **"The one page that is right" is behind:** it says streaks are unmended | Brought up to date | Small |
| **Four pages say "nothing is built"** of things that are built | One status line at the top of each of the 35 pages: current, or history. Every later step keeps the pages it touches true | An hour, then a duty |
| **The README's example does not run,** and names a file that is not there | Mended, and held by a test that runs it | Small |
| **The code points at history pages as "the plan"** | At the current pages | Small |
| **The blueprint says six words wait; there are five** | Five | One word |

## 3. The work, in order. PROPOSED

One plan, to be built whole. Each step leaves every test passing and
the card agreeing with the processor, and leaves the pages it touched
true. A step that changes what the book says converts the book by a
script. Nothing is renamed until the last step.

| # | The step | Rules | Changes how it plays? |
|---|---|---|---|
| 1 | **The record tells the truth.** Status lines; the right page brought up to date; the README mended | 12 | No |
| 2 | **A number once.** Shared numbers and sums; the checks move in with the engine; one door; the book lists its paintings | 9 | No |
| 3 | **One knob and one clock.** One `set`; whoever would say otherwise says so; one sum from seconds to ticks; one sign for "not said" | 7, 8, 10 | A tick, in some turns |
| 4 | **One holder.** The line fits; same tick, same answer; the turn's length and tap once; one count of rows | 1 | No |
| 5 | **One writer on the card.** A change writes where it is told; the refusal goes; one letting go; the limits listed and held | 2 | No |
| 6 | **One measure of place.** Before anything new is said in it | 7 | No |
| 7 | **The tree.** Hold and carry together: a child in its parent's plane; pieces as children; a turn as a motion; time said one way; what carries a thing carries its children | 3, 4 | The six waves |
| 8 | **Lines by themselves.** Slide becomes the dots' own run, going round | 5 | The clouds, a little |
| 9 | **The nearest said holds.** One chain; the yes or no on a shape goes; refused words; the waiting words settled; a scene says its turn | 6, 10 | A scene beats an entity |
| 10 | **A turn.** Its chance by name, and all of it; a dot that has gone loses its name; the dots with no name in a turn within a turn | 1, 10 | Every judged turn |
| 11 | **One vocabulary.** | 11 | No |

**Built so far:** step 1, on 26 November (ledger 11.54). Step 2, on
27 November (ledger 11.55):

- **Numbers once.** Chance's mixing numbers are one table in
  `chance.js`, and the card and its check of chance write them from
  there. The thinnest a stream may be (`shape-at.js`, `THINNEST`) and
  the soonest a dot may go (`line.js`, `SOONEST`) are said by the
  processor's file and told to the card. What is too faint to paint
  is said once in the painter (`FAINTEST`).
- **Sums once on the processor.** How long a coming dot has been
  (`change-at.js`, `beenAs`; the card's sum says it once too). Every
  prop of an end from the place it stands on (`fromStood`), for a
  tick, for where dots were, and once every dot has arrived. Where
  dots were is one list and one maker (`dots.js`, `WERE`, `wereOf`),
  for a picture, a line, a change and a thing of things. A whole
  number's own (`ownBitsOf`): the river's chance took the same sum
  typed out.
- **The checks live with the engine**, in
  `packages/particle-engine/checks/`, with the list that names them,
  which now also says how near is the same (`NEAR`). The demos'
  server lends them `/checks/`.
- **Through the show.** The strokes' check no longer works out how
  far back to keep: a second show, told the card's strokes, says it.
- **One door.** Every page takes the engine from `/engine/index.js`;
  `createCard`, `MIXED` and `chanceOf` are handed on there.
- Held by `test/once.test.mjs`. Every value is the same: the tests
  that hold the book as it was pass unchanged.
- **The book lists its paintings** (`paintings` in `the-gull.json`:
  each group's file, and the name its script leaves). Its reader is
  beside it, `playground/demos/book/read.js`, and hands the engine the rest
  of the book and its paintings by name. `src/book-files.js` is gone:
  the engine reads no file, and a test holds that.

Step 3, on 28 November (ledger 11.56):

- **One knob.** Whatever may be turned while it plays is turned by
  `set(name, value)`: a book, a picture, a line, a change, the
  strokes, a show, a painter. One maker gives it (`told.js`,
  `turnedBy`). A name it has not is refused, and so is a value the
  knob cannot take: a book told "a dot comes in -3 seconds" says no,
  when it is made and when it is turned. No setter is left, and no
  function pulled at each asking.
- **Whoever would say otherwise says so.** A picture says it has been
  retold when how long a dot comes, or its motion, is turned; the
  book tells every picture it has made. A change says so when its
  brush is turned. The card watches that on a picture, in place of
  the two numbers.
- **One clock.** Seconds are made ticks by one sum (`clock.js`,
  `ticksIn`): whole ticks, and never fewer than reach that far. A
  turn's times, a show's stroke, each dot's brush and the card's all
  take it. How long a streak is when nobody says, a tenth of a
  second, is typed once (`STREAK`).
- **One sign for "not said"** (`told.js`, `NOT_SAID`): nothing. What
  must be told settles nothing (it was 0, -1, nothing, or none). In
  the book's words a form no longer settles "not still", "no slide",
  a list of no swings or arrows, and an arrow no longer settles a
  reach of 9: each is not said, and is read so.
- Held by `test/knob.test.mjs`.
- **What it changes.** At 60 and at 120 ticks a second, nothing in
  the book: every time it says is a whole number of ticks. At 144, a
  tenth of a second is 14.4 ticks: a stroke was 14 and a dot's brush
  14.4, and both are now 15 (three tenths: 43 and 43.2, now 44).

Step 4, on 28 November (ledger 11.57):

- **One count of rows.** The row the first row of each part is in
  is a list, by which part, counted from 0: for a thing's children
  and for a picture's holdings alike. A holding is numbered from 0.
  It is worked out once, when the thing is made; the processor's
  two sums and the card read that list.
- **Same tick, same answer** (`dots.js`, `sameAt`). A picture, a
  page, a line and a change each work a tick out once, and give
  those rows again until they are asked about another tick or have
  been retold. It rests on step 3: every knob says when it is
  turned. A change's brush is now turned in its record, so its ends
  hear it. A turn tapped during a turn is about a quarter quicker
  on the processor (measured: 82 seconds to 59 for 500 ticks).
- **The line fits.** One maker (`line.js`, `lineOf`) with one sum,
  for where its dots are and where they were. It says what it is
  made of (`between` in `made.js`: its ends, when it set out, the
  places it is drawn toward), and what it asks of its ends is
  written with it. `through`, `between` and `still` have left the
  engine: they are beside the page that shows a line by itself
  (`playground/demos/transition-room/lines.js`), and the tests take them
  from there. Dots that stand still say where they were in rows of
  their own.
- **A turn's tap and length once.** A change's record says `tap`
  and `lasts`, and no longer `over` and `ticks`. The tick every dot
  has arrived by is one sum (`change-at.js`, `overAt`), and the
  card takes it from there.
- Held by `test/holder.test.mjs`. Every value is the same.
- **Not in this step:** "`at` and `was` disagree after a turn is
  over." Where a dot was may rightly reach back to before it
  landed, so the page left is still needed for a stroke's length
  after. That is the same question as "how long after a turn the
  page left is still needed" (rule 2), and is settled with it, in
  step 5. "No dot here" asked two ways waits for step 10, as the
  table says. A picture's top layer with parts for many things
  waits for the names, rule 11.

All paint that changes place dims in a turn, on 27 November (ledger
11.58). It is not a step of this plan: Craig asked for it on seeing
the storybook.

Step 5, its first part, on 28 November (ledger 11.59):

- **How long the page left is needed is said once.** A change says
  whether it is still leaving the thing it set out from
  (`change-at.js`, `leavingAt`; a change's `leaving(tick, back)`):
  until every dot has arrived, and as much longer as is looked back.
  The show lets a turn go by it, and the card lets the page left go
  by it. It was worked out in three places.
- **Where dots were follows the same rule as where they are.** Once
  no way reaches back to before its dot landed, every row is its
  place in the page gone to, and the page left is asked nothing:
  for `was` as for `at`. Where a dot was no time ago is where it is,
  at every tick. (After a turn, 474 of 4,006 rows were elsewhere:
  rows with no dot, so nothing seen changed.)
- Held by `test/leaving.test.mjs`. Every stroke is the same.

Step 5, the card's part, on 28 November (ledger 11.60):

- **A change is a writer.** On the card it writes its rows where it
  is told, as a scene and a thing made of things do (`sheets.js`,
  `writing`). So any thing may hold any: the card no longer refuses a
  change inside a thing made of things. A page checks one against the
  processor, every dot and the way it came: 162,002 dots, all the
  same.
- **One way of keeping and letting go.** What is shown needs what it
  is made of, and what those are made of (`card.js`, `partsOf`). A
  scene is kept. A change, or a thing that holds one, goes when
  nothing shown needs it.
- **One way of giving back.** Everything made on the card is written
  down with how it is given back (`sheets.js`). A thing is made whole
  or not at all: refused part way, nothing of it is left. And the
  whole card can be let go (`letGo`).
- **A dot's reach is written once** (`sheets.js`, `REACH`), with its
  guards, for a scene and a change.
- **Both ends of a change are mapped.** A row of the page left reads
  the reach of the row of the change it is, as a row of the page gone
  to does. Before, the page left was read row for row.
- **The card's limits are listed** (`checks/list.mjs`, `REFUSED`),
  seven of them. A page provokes six; the seventh is a device's own.
  `test/refused.test.mjs` holds that the card refuses nothing that is
  not on the list.
- Not done: the painter has no "let go" of its own. It makes a few
  things on the card itself, outside this list.

Step 6, on 28 November (ledger 11.61):

- **One measure of place.** Wherever a book says where, how far or
  how fast, it is a share of the width of whatever holds the thing,
  from its middle: across, down and deep alike. A thing in a scene;
  a child in its parent; a spot, a line, a length or a speed inside a
  thing. The words are at the top of `said.js`.
- **Turned into the page's measure in one place** (`scene.js`,
  `asTheyStand`), and a thing's inside in one (`painted.js`). Below
  those nothing changed, so the card says nothing new.
- **A speed no longer goes by "the size the book first shows it at".**
  It is so much of the thing's own width a second. Reordering scenes
  no longer changes what a speed means. A slide is so much of the
  scene's width a second: it carries the thing in what holds it.
- **A spiral is round** with no number for how flat its painting is.
- **A scene's `wide`** is a share of the page's width, 1 if not said.
- **The book was respelt by a script,** to six figures. Written in
  full it is the same to the bit: 0 of 6.6 million numbers differ.
  To six figures no dot is more than four millionths of the page
  from where it was at the start; an hour in, running paint is a
  hair further along its line. Craig: the book is a test book, and
  close enough is enough.
- **One tie was found.** The far tree and the middle of the far hill
  are equally deep, and the tree was painted first only by how the
  old numbers rounded. The book now says the tree a hair deeper, so
  it plays as it did.
- Held by `test/measure.test.mjs` (four tests of the rule). 31 tests
  that said places in the old measures are rewritten. 318 pass.

### Step 7's first rule: components and instances (PROPOSED, 28 November)

Designed with Craig, thinking about the editor (ledger 11.62).
Built so far, 28 November: 1 to 4 below, and of 5 that a parent's
turn carries its child (`of` and `is`, where a scene holds a thing;
`heldTurned`, which sets a thing down with what holds it; `turns`, a
swing of the whole thing as its frame's; test/tree.test.mjs).

Craig: "the entities are a little bit like components. The layers in
themselves would be part of the scenes." "We just give them the same
name per scene so that we know that they can move from one scene to
the next ... If we define different IDs between scenes, then it's a
different entity entirely."

| It is | Means | Today |
|---|---|---|
| **A component** | What a thing is, said once: its looks and its own motions | An entity |
| **An instance** | One use of a component in a scene, by an id | A placing, keyed by the entity's name: so one to a page |
| **The same id in two scenes** | The same instance: its dots carry across the turn | The same entity name |
| **Another id** | Another thing: it comes or goes | Another entity |
| **Said where it stands** | An instance may say what it is in the scene, with no component | Not there |
| **The tree** | Each scene's own: who rides whom is said there | The same |

- **A boat rides a river in one scene, a wave in the next, a cloud in
  a third,** and is part of none. Its id is the scene's, not its
  parent's, so it carries across whatever it rides.
- **An instance may say its own motions,** or one number of its
  component's: pace, angle, when it starts, the line it follows. The
  nearest said holds: the instance, then the component. Craig: "if we
  have like a flock of birds for example and they all behave the same
  way, then that to me doesn't seem like it's a good experience."
  This brings rule 6 forward, for motions only.
- **A component may say how much its instances vary,** each by its
  own chance, so a flock differs with no word said on any bird.
- **Paint is not overridden.** Another painting is another look of
  the component.
- **A component holds no children,** for now. One place for the tree.
- **A layer above may be built by calls** (`scene.addChild(boat)`,
  Craig's sketch). It writes this data; the data is what is kept.

What changes, in order:

1. A test first: a boat that changes what it rides across a page
   turn travels as one thing.
2. The id is split from the component. Dots, chance and turns go by
   the id; a look by the component. The book plays as now.
3. An instance said where it stands: the reader's alone.
4. A child in its parent's space (tried, as a plane: section 4).
   Worded for space from the start, since shapes of dots in space
   are to come (ledger 11.63): where it is, is across, down and
   deep from its parent's middle; and its parent's turn is a turn
   in space.
5. A parent's turn carries its child; a piece is a child; a swing is
   a motion, so an instance may say its own.
   (Built, 28 November. A piece is a child whose form is only a
   part of a painting. A piece that is some of its parent's own
   dots is left, by Craig's choice: ledger 11.64.)
6. The test book respelt: its trees and hills as instances.
   (Done, 28 November: the maple as one tree holding its crowns;
   every time said as `duration` and `returns`; the four trees as
   two entities, each held twice. And an entity may say `varies`.)

Below the reader nothing changes: what holds dots, the strokes, the
card and the painter see rows of dots at a tick.

Not in any step, and needed by an editor: every tap kept, for
scrubbing; and a painting changed without dots shifting on every
page.

**Why this order.**

- Steps 1 to 5 change nothing an author says and nothing is renamed.
  They make the blocks alike, so the rest is built on one shape. The
  knob comes before the holder, because "same tick, same answer" is
  only sound once every holder says when it would say otherwise.
- The measure of place comes before the tree and the lines, so that
  nothing new is said in an old measure and converted again.
- Holding and carrying are one step, so the gull is respelt once.
- What changes how turns play is kept apart, in step 10, so that
  nothing else is blamed for it.
- Names are last, so they are done once.

**How each rule is held afterwards.** By a test of wiring where it
can be: every holder says the same names; every thing on the card is
a writer; a listed number appears once; every page of the record has
a status line; the README's example runs; no demo page reaches past
the front door. A rule that cannot be held by a test is said in the
blueprint.

## 4. Tried on copies, and what stands

Three parts of the plan could have failed. Each was built on a copy
of the engine and measured against the real book. The real code was
not touched. All three are reachable, and two of them corrected the
plan.

| What was tried | Result | What stands |
|---|---|---|
| **One measure of place** | **The book is the same dot for dot:** 2.4 million dots at six ticks, none differ, when the converted numbers are written in full. Written to six figures they differ by six millionths at most. Written to four, 203 dots change stream and 15 shapes change their count. 32 lines in 3 files | **Reachable.** The cost is numbers of six figures or more in the book |
| **A child in its parent's plane** | **One rule in one place.** The book is the same to the bit; the card's six checks say yes; a streak holds down a tree to a ten-thousandth of its length. A child at a tilted parent's middle is where the same thing tilted would be | **Reachable.** The card takes a tree four deep |
| **A move in the thing's own plane** | The odd one. It needed a function of its own, clamped a thing that lies back, and turned a mirrored thing's moves round | **Dropped.** A move moves where a thing stands, in whatever holds it. Tried too: the book is the same to the bit, and that function is gone |
| **Slide, as a move that starts again** | The cleanest code, but not the clouds: the page has no cloud for a quarter of each round, and every name ends in one tick | No |
| **Slide, as the leaves are** | Keeps no shape. Close only with two mends that change every line in the book | No |
| **Slide, as the dots' own run going round** | **The clouds, to a ten-millionth at the start.** A day in, one dot in a hundred is in another round, from a drift that is a fault of its own (rule 5). The same dot is then the same dot across a page turn at another size: 0 of 7,380 differ, where today 410 do | **This one.** About 16 lines in, about 95 out |

**The fault with slide and paint on a line** was found: each place
goes round by where it stood at the first moment, and a dot on a line
is not there. It is in the mechanism that goes.

**What the trials did not reach.**

- A parent's turn carrying its child. It needs "a swing is a turn of
  the thing" first, which is step 7.
- The one run that goes round is a yes or no on `runs` in the trial:
  the run goes *through* where the dot was painted, not *from* it.
  Whether every run can go through, so that there is no yes or no,
  was not tried. It is settled when it is built, and a yes or no that
  survives is said plainly.
  (Built, 28 November, step 8. EVERY RUN GOES THROUGH: where a dot is
  on its run is one sum, with no yes or no in it, on the processor
  and on the card. A yes or no survives, on `runs` and nowhere else:
  `round`. It says where each dot begins on its run. Not said, each
  begins anywhere, by its own chance: specks, stars. Said, each
  begins as far along as it was painted, so the thing goes round
  whole: the clouds. It is read in one place, where a dot is given
  its spot, in `painted.js`.)
- The card's side of the measure and of the clouds' run.
- 25 tests say places in the old measure, and 7 assume a child is
  placed by adding. They are to be rewritten to the rule, not bent.

## 5. What is Craig's to say

Only these. Everything else follows from the rules.

1. **The yes or no on a shape goes,** and with it "a thing may be
   told a brush" (4.39). My view: yes.
2. **A scene beats an entity** in "the nearest said". My view: yes;
   the formula says the nearest.
   (Craig, 28 November: no. "The thing's own word holds." A page's
   word is for the things that say nothing; the use of a thing on a
   page is nearest. Ledger 11.65.)
3. **The nearest replaces a list; it does not add to it.** My view:
   yes, for one rule.
4. **Does the nearest said reach a thing's shape,** or only how it
   moves? Open since the second design. My view: only what a thing
   says of itself in words; its painting is not a word.
5. **The five waiting words:** keep each, or take it out of the book.
   `wind` is on every scene and names five things the engine does
   not have. My view: map `wind` to the engine's rivers where one
   fits and drop the rest; settle `paintFrom`, `arc` and `through`
   with the lines.
6. **Every judged turn plays differently** once a turn's chance is
   all of it. My view: accept it.
7. **The clouds' dots become their own,** so they are drawn with a
   streak unless the book says a brush of none. My view: say none;
   it is the book's ordinary word and it is true.
8. **The book's numbers are written to six figures.** My view:
   accept it; a person reads the book less than the engine does.

## 6. What was run and what was only read

- **Run:** the tests (290 pass), by three readers; the card's checks
  (all 6 yes), by one. The counts of words in the book, by script,
  twice. The knob that moved rows without saying so. The turn's
  chance that did not reach a dot's wait. `still.was`. A page copied
  many times a tick. A book taking a time of -3.
- **Checked by me against the code:** time in two units; `depth`
  beside `lies` on 14 placings; the brush's chain; the unused makers
  of a line; the checks living in the docs folder; the README's
  example; two pages that say nothing is built; the default typed
  twice.
- **Checked by the fourth reader:** fourteen rows across the rules,
  all true but four, which are corrected above.
- **Tried on copies:** section 4.
- **Only read:** everything else.

## 7. What is left as it is

- **The card says every sum a second time.** That is the agreed
  shape, not a fault.
- **Three ways to draw:** the painter, the drawing of ways, and one
  demo page's own dots. They draw different things.
- **The card has no "time left".** Nothing on the card needs it. It
  is to be said once, in the blueprint.
- **`label`, `line` and `title`** are said for people, and the floor
  says so.
- **The page turn's core.** Intricate, and right.
