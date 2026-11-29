# The new engine on the graphics card: the plan

**Status: history.** The plan by which the engine was moved onto the
graphics card. Built. What is true of the engine now: `particle-
blueprint.md`.

**For Craig to read and change. Sections 1 to 9 are the plan as it was
agreed; section 8b says what is built, and where the building turned
out otherwise than the plan. A number is measured only where it says
so.**

Craig, 24 November: "Let's plan that out, and then, given everything
that we know, let's plan out what we have, what we know. Everything
that we have so far. And then I would like to look at it and make sure
that it's the shape that we want. Acceptance criteria as well, namely,
it needs to be on the graphics card." "And maybe we can sketch out
some pseudocode before we really start to commit and really look at
this critically."

This page is about the new engine only (`packages/particle-engine`).
It replaces the first draft of this page, which carried the
processor's design over to the card.

| Section | |
|---|---|
| 1 | What we have |
| 2 | What we know |
| 3 | What must hold: the acceptance criteria |
| 4 | The shape |
| 5 | Pseudocode |
| 6 | What is exposed |
| 7 | Looked at critically |
| 8 | Yours to decide |
| 9 | The order it would be proved in |

---

## 1. What we have

**Four owners, each handing the next dots with IDs** (ledger 2.1).

| Owner | Files | What it answers |
|---|---|---|
| What is held | `palette`, `drawn-line`, `layer`, `scene`, `held`, `picture` | For one scene and one tick: which dots are held, and where is each |
| A change | `line`, `rivers`, `river-kinds`, `nearest`, `change` | From one scene to the next: which dot goes to which, by which way, in one window |
| The strokes | `strokes`, `painter` | Each dot with the way it came; and the drawing of that |
| What is shown | `book`, `turn`, `show`, `clock` | A scene; from a tap, the change from it; then the scene it came to |

**What it can do today.**

- **A scene at rest.** Paint stays, slides along the brush, swings,
  slides sideways, runs a short arrow, runs along a drawn line, goes
  to and fro, is tilted. A place on a line holds one dot after
  another.
- **A dot comes and goes.** It rises into sight when it begins and
  falls out before it ends.
- **A change.** What is the same is not touched. An entity in another
  picture of itself keeps its dots. The rest travels by a river, in
  one window, each dot in its own time, fading out where it is and
  coming up where it lands. What is left over goes, or comes, where
  it is.
- **The wind, as rivers.** Paint gathers into streams and deltas on
  its way. Twelve kinds, and a new chance at every tap.
- **Strokes.** A ribbon along the way a dot came, bending with it, as
  long as it is told, growing from where a new dot began.
- **A show.** Any tick can be asked in any order. A tap part-way goes
  on from what is showing.

**How it is held.**

- 200 tests, run from the command line. 29 of them were shown to bite
  by breaking a copy of the code.
- Every change since the cleaning plan was checked dot for dot
  against the commit before it.
- A test holds which file may take from which.

**What it stands on.** The book as written, and nothing of the old
engine.

**How fast it is.** Measured on this machine, page 8 to 9, a full page
(48,000 dots at most), 120 ticks a second:

| | |
|---|---|
| A tick at rest | 3.7 ms |
| A tick of a page turn, short stroke | about 10.5 ms. It needs 8.3 |
| The same, long stroke | 12 to 17 ms |
| The tick of the tap | 27 to 30 ms |

---

## 2. What we know

**Measured.**

- About half a tick is working out where each dot is. A quarter is
  the strokes. A sixth is the line and the change.
- At rest, 60 to 82 in a hundred of a page's dots move from one tick
  to the next. So skipping still dots saves little.
- A turn asks both scenes for every dot at every tick.

**Looked up, not from memory.**

- Writing fine numbers into a sheet on the card, the older way
  (WebGL2, which the painter uses), is listed as widely available
  since March 2024, including iPhones from iOS 15.
- The newer way (WebGPU) is in all the main browsers as of late 2025,
  but on iPhones only from iOS 26, and not yet in Firefox on Linux or
  Android.

**Asked of the card, on this machine** (`transition-room/card-test.html`,
the first proof of section 9):

| | |
|---|---|
| A sheet of fine numbers gives back every place and every name exactly | yes: 48,128 dots, none off |
| The same in a coarser sheet (half as fine) | no: places off by a thousandth of the page, and most names wrong. So the fine sheet is needed |
| A sheet of whole numbers, each holding a fine number's own bits | yes: 192,512 numbers, none off. Every card of this kind must be able to do this; it is not a feature a device may leave out |
| A dot swinging, worked out on the card, against the processor | the most one is off is half a millionth of the page |
| Chance on the card against the engine's own | the same for every dot |
| A full page's sheet filled 99 times, as a long stroke asks in a page turn | 4.4 ms, with one simple sum. A tick is 8.3 |

The last line matters. A short stroke asks 9 fillings, which is
little. A long stroke asks 99, and that alone is half a tick before
the real sums are in. So for a long stroke the strokes should keep
sheets from tick to tick, as section 7 says they might.

**Not known.**

- How fast it is on a phone. That a phone's card can keep fine
  numbers is no longer in question: the sheets will be sheets of
  whole numbers holding each fine number's bits, which no device of
  this kind may lack.
- How fast any of it is on a phone. Nothing has been measured on one.
- How much faster the card will be. No figure until it is built.

**Where today's engine does not do what the record says.** These were
found while cleaning. None is new.

| The record | Today's new engine |
|---|---|
| "Depth is real ... It should get darker as I go further back." Strokes sized by depth: "Depth is better." (4.2) | A dot's depth is worked out and read by nobody |
| A thing that makes way for another is painted behind it there (contract B6; "Hills part for river") | Not done: nothing reads what said it |
| "Each item should get its own dot count" (8.1; contract E3) | One share for the whole book, as the old engine had |
| An entity moved whole is not smeared (4.9; contract H4) | It is drawn out a little. Measured: in a turn, the dots of a thing that is the same painting somewhere else have strokes 5 to 80 times as long as at rest; with a short stroke, about two stroke-widths |

---

## 3. What must hold

Each line is from your record. "Held" means a test of the new engine
holds it today. On the card, each must be held again, by the test
page (section 4).

### A. Where the work is done

| | | Held today |
|---|---|---|
| A1 | **Where each dot is, at every tick, is worked out on the graphics card.** "It'd be silly to take away a job that is fundamentally designed for those graphics cards." (2.47) | new |
| A2 | The processor does only what is done once: making a scene, making a turn, saying the tick | new |
| A3 | Nothing is copied back from the card to draw | new |
| A4 | It is layered: each layer hands the next dots, and none reaches back (2.1) | yes |

### B. Time

| | | Held today |
|---|---|---|
| B1 | Everything a dot does is worked out from the tick: nothing pushed and left to coast (2.8) | yes |
| B2 | Any tick, in any order, back or on (2.13) | yes |
| B3 | The same book, played the same way, is the same every time; the same chance, the same turn (contract G2) | yes |
| B4 | The picture keeps time with the world (2.9) | yes |
| B5 | "Pure with memoization." "No hidden state within functions." (2.2) | yes |

### C. A scene at rest

| | | Held today |
|---|---|---|
| C1 | Paint runs along lines, keeps the shape it was painted in, and does not pile up at the start (4.3, 4.5) | yes |
| C2 | Paint that runs is let go and given again by a stated rule: a star twinkles, the galaxy keeps its shape (4.6) | yes |
| C3 | "Particles following a path to be a bit variable." "Something like a yoyo effect." (4.4) | yes |
| C4 | Inside a thing, nothing depends on where it is or how big it is shown (contract B3) | yes |
| C5 | A dot has a name. A place is not a dot (2.39) | yes |
| C6 | A dot that begins or ends does it with a small fade (4.17 to 4.23) | yes |
| C7 | A still page is calm, not dead (4.16) | yours, by eye |
| C8 | Depth is real (4.1, 4.2) | **no** |
| C9 | What makes way for another is painted behind it (contract B6) | **no** |

### D. A change

| | | Held today |
|---|---|---|
| D1 | What is the same is not touched (6.1) | yes |
| D2 | One window for a change; inside it, each dot its own time (2.30) | yes |
| D3 | **The wind.** The paint turns into wind, and is not blown by it (2.35). It goes by a river: "a river that splits into multiple streams." "From A to B, find your nearest river that flows into the nearest delta." (5.3, 2.37) | yes |
| D4 | Many patterns: long, short, swirls; not all into the middle (2.42, 2.43) | yes; the look is yours |
| D5 | Every transition is by chance (2.41) | yes |
| D6 | A travelling dot goes out of sight where it is, then goes, and comes up where it lands, in the colour of where it arrives (5.5, 5.7, 5.18, 2.44) | yes |
| D7 | Nothing overshoots (6.4) | yes |
| D8 | Nothing a reader sees changes at a stroke: place, how much is seen, colour, size (6.11) | partly: place and sight |
| D9 | A living entity keeps its paint, and its dots shift (9.7) | yes |
| D10 | A dot sets out only if it, and the dot it becomes, will last the window. It has one name all the way (5.16) | yes |
| D11 | Nothing is born in the scene being left | yes |
| D12 | An end may be moving. What is left goes on moving (2.20, 2.21) | yes |
| D13 | A tap part-way goes on from what is showing (6.15) | yes |
| D14 | The ease is a function with no clock, and is adjustable (2.15, 2.19) | yes |
| D15 | A look is a transition's, not the engine's: "we can have, I don't know, 30 different transitions" (7.8, 6.14) | yes: a river's kind, and the turn's numbers |

### E. Strokes

| | | Held today |
|---|---|---|
| E1 | A stroke bends with its path (4.7, 5.17) | yes |
| E2 | "If motionless they should just be dots." (4.8) | yes |
| E3 | A stroke is as long as it is told, up to 500 ticks (5.19, 5.20; contract H3) | yes |
| E4 | A new dot's stroke grows from where it began. It is never drawn from the dot its place held before (5.20, 2.39) | yes |
| E5 | A drawn-out stroke is fainter, not thinner. No blur (4.10, 4.11) | in the painter; by eye |
| E6 | An entity moved whole is not smeared (4.9) | **no**: measured, section 2 |
| E7 | A change is kept until no stroke looks back into it (5.16) | yes |

### F. How much paint

| | | Held today |
|---|---|---|
| F1 | A thing has as many dots whatever size it is shown at (contract E2) | yes |
| F2 | A clear limit on how much a device draws (8.2) | yes: a budget |
| F3 | Each thing its own dot count (8.1) | **no**: one share for the book |

### G. Settings, and who paints

| | | Held today |
|---|---|---|
| G1 | The numbers of a turn are simple settings, and may be turned while it plays (5.6, 5.12, 7.7) | yes |
| G2 | A name there is no setting of is refused (contract F4) | yes |
| G3 | Whoever paints is given the same, and painting changes nothing (contracts H1, H2) | yes |
| G4 | "Underneath that, it can be anything we want. If we wanted to have like watercolors." (2.12) | not tried |

### H. How it is built

| | |
|---|---|
| H1 | Tests first. Measured, not guessed (ledger 10) |
| H2 | Nothing bolted on. One way of doing each thing |
| H3 | The whole on one page, built in one go (2.23) |
| H4 | No dot of any page goes anywhere else than the processor says, to within what the card can count |

---

## 4. The shape

**Each layer is a pass on the card. What it hands the next is a sheet
of dots that stays on the card.**

```
on the processor, once            on the card, at every tick

a scene is made  ───────────────► scene pass      where each dot is
                                      │  the scene's sheet
a turn is made, at a tap ───────► change pass     each dot on its way
                                      │  the change's sheet
                                  strokes pass    the way each dot came
                                      │  the sheet of ways
                                  painter         draws the ribbons
```

**A sheet** is a grid of numbers on the card, one cell for each dot.
It is what the layers hand each other today as rows of numbers. It
says of each dot:

| | |
|---|---|
| where it is | across, down, deep |
| which dot it is | its name, or that the place holds none |
| its look | its colour, how big, how much seen, how much of it is here |

**The seam does not change shape.** A thing that holds dots is asked
for its dots at a tick, as today. On the processor it answers with
rows. On the card it answers with a sheet.

**The processor's working-out stays**, for two jobs:

- At a tap, a turn is made from where both scenes' dots are at that
  tick, as today.
- As the one that is right. A test page reads each sheet back and
  compares every dot with it, one layer at a time.

---

## 5. Pseudocode

Read these for shape. Names are not settled.

### The page, at every tick

```js
tick += ticksDue(rate, sinceLastPicture)
painter.paint(show, tick)            // the only call at a tick
```

### What is shown (unchanged)

```js
show.shown(tick)   // a scene; or the change from it; or the scene it came to
show.tap(page, tick)
```

### The painter

```js
paint(show, tick):
  thing = show.shown(tick)
  ways  = strokes.fill(card, thing, tick)     // the sheet of ways
  draw a ribbon along each way                // as today
```

### The strokes pass

```js
fill(card, thing, tick):
  for k in 0 .. places - 1:
    then     = tick - tail * (1 - k / (places - 1))
    sheet[k] = thing.fill(card, then)         // ask the layers above, at an earlier tick
  now = sheet[places - 1]

  // on the card, for every dot at once:
  for each dot:
    for k in 0 .. places - 1:
      way[k] = sheet[k].name == now.name      // was THIS dot there then?
        ? sheet[k].place
        : the next place along that was this dot's
    long = how long that way is
```

### The change pass

```js
// once, at the tap, on the processor (as today):
change = { fromRow, toRow, kind, nameAtTap, wait, takes, rests, ease, river }
send it to the card

fill(card, tick):
  P = from.fill(card, tick)                   // a scene's sheet, or another change's
  Q = to.fill(card, tick)

  // on the card, for every row at once:
  a = P[fromRow]
  b = Q[toRow]
  holdsA = a is seen and (kind is "same" or a.name == nameAtTap)
  holdsB = b is seen
  an end that holds nothing stands on the other end, unseen

  gone  = (tick - tap - wait - rest) / (takes - 2 * rest)
  share = gone <= 0 ? 0 : gone >= 1 ? 1 : ease[gone]      // the ease, as a row of numbers

  place = a.place + (b.place - a.place) * share
  for each place j of its way by the river:
    place += river[j] * weight(j, share)                  // drawn toward it; never past it

  seen  = fades out where it is, is unseen on its way, comes up where it lands
  name  = b holds a dot ? b.name : a.name
```

### The scene pass

One small sum for each shape. Two kinds of sum, as there are today.

```js
// once, when the scene is made, on the processor (as today):
for each shape: its dots' own numbers, and its drawn line as a row of places
send them to the card

fill(card, tick):
  for each shape:
    told = { where its entity is, how big,
             how far its clock has run }       // see section 7, "time"
    run the shape's sum for all its dots

// a shape that does not run along a line, for every dot at once:
  place = where it was painted
  if it slides along the brush:  place += theBrushsWay * slide(told, itsOwnDue)
  if it swings:                  place = turned about itsPivot by swing(told, howFarOut)
  if it slides sideways, or runs a short arrow: place += howFar(told)
  if its layer is tilted:        place = seen at its angle
  place = where its entity is + how big * place

// a shape that runs along a line, for every dot at once:
  r      = how far its paint has run / its run + itsOwnChance
  round  = whole part of r
  within = the rest of r
  start  = round == 0 ? where it was painted
                      : a painted place taken by chance(itsName, round)
  u      = evenSpeed[thisDot][start + within]             // each dot's own way, as a table
  if u is past the line's end: this place holds no dot now
  place  = line[u] + side[u] * itsPlaceAcross * wide[u]
  name   = round
  here   = how near it is to the beginning or the end of its round
```

### The test page

```js
for each layer, for each page, for some ticks:
  card      = read back thing.fill(card, tick)
  processor = thing.at(tick)
  every dot: the same name; the same place to a ten-thousandth of the page;
             the same colour, size and sight
```

---

## 6. What is exposed

**To a page, today and then.** It does not change, but for the last
line.

| | |
|---|---|
| `readInPage()` | the book as written |
| `bookOf(written, { rate, budget, comes })` | the book's pictures |
| `createShow(book, { page, chance, ... })` | what is shown; `tap`, `set`, `shown`, `page` |
| `JUDGED`, `RIVERS`, `ANY_RIVER` | a turn's numbers, and the kinds of river |
| `rateFrom`, `ticksDue` | what a tick is |
| `strokePainter(canvas)` | **today:** `paint(show.at(tick))`. **Then:** `paint(show, tick)` |

**Between layers.**

| | Today | Then |
|---|---|---|
| A thing that holds dots | `n`, `at(tick)` gives rows | `n`, `at(tick)` gives rows, and `fill(card, tick)` gives a sheet |
| A scene | made on the processor | the same; and its dots' numbers are sent to the card once |
| A change | made at the tap | the same; and its table is sent to the card once |
| The strokes | keep what was said, in rows | keep what was said, in sheets on the card. (This page first said "keep nothing". Measured, a long stroke cannot ask every pass again; and only keeping can know where a young dot began) |

**New.**

| | |
|---|---|
| The card | one thing that holds the sheets and the sums, and can read a sheet back |
| The test page | each layer on the card against the same layer on the processor |

**What a book may say, a turn may be told, and a page may turn** all
stay as they are.

---

## 7. Looked at critically

**Where this could go wrong, in the order I would worry.**

1. **Two workings-out of each layer.** It is the price of the card.
   If the test page is not kept as strictly as the tests are, they
   drift, and that is the second copy you do not want. Each layer's
   sum is small, and each is held by itself, which is what makes it
   bearable.
2. **How finely the card counts.** Two ways it bites.
   - *Place.* A coarse sheet makes a dot step and lose its name
     (measured). Settled by design: a sheet holds each fine number's
     own bits as a whole number, which every card of this kind can
     write. Proved on this machine.
   - *Time.* The card counts to about seven digits. After a few
     minutes, "how far has this paint run" loses its fine part, and
     dots would shake. So the processor must hand each shape how far
     its clock has run already wrapped round, at every tick. That is
     a few numbers for each shape, not for each dot.
3. **A long stroke asks every pass many times.** A stroke of 500
   ticks has 33 places, so the scene and change passes run 33 times a
   tick. I expect the card to manage it and have not measured it. If
   it cannot, the strokes keep sheets from tick to tick, as they keep
   rows today, and ask again only when stepped back.
4. **A dot's name across earlier ticks.** The strokes pass is where
   the shooting stars would come back if this is wrong. Proved
   second.
5. **A change from a change from a change.** Each tap inside a window
   adds a scene pass and a change pass at every tick. Nothing limits
   it today either.
6. **The tap is not helped.** Making a turn stays on the processor,
   27 to 30 ms, and the sending is added to it.
7. **The test is a page.** It cannot run from the command line, so it
   will be run less often than the 200 tests. That is a weakness.

**What I considered and would not do.**

| | Why not |
|---|---|
| Keep dots on the card and push them along each tick | It is the usual way for the card, and the fastest. It breaks your rule: any tick, in any order, nothing left to coast |
| One program for the card that knows every kind of dot and every layer | It is the processor's shape carried over. My first draft did this |
| Write each sum once and make both workings-out from it | One source, but a piece of machinery to hold a dozen sums |
| Trim the processor's version further | Tens in a hundred, not several times over |

**What does not get better.** The four places where today's engine
does not do what the record says (section 2). The card neither mends
nor worsens them. But depth and "makes way" both live in the scene
pass, so if they are wanted, this is when they are cheapest to put in.

---

## 8. Yours to decide

1. **The slowest device the book must run well on.** It settles the
   next one.
2. **Which way of talking to the card.** The older way reaches
   iPhones from iOS 15 and is where the painter is. The newer way is
   made for this and reaches fewer. The shape is the same on either.
   I would take the older.
3. **Depth.** The record says it is real: darker further back,
   strokes sized by it, a view that can be tilted. Today's engine
   does none of it. In this work, or after?
4. **Hills part for the river.** The same question.
5. **Each thing its own dot count, or one share for the book.** The
   record says the first. The engine does the second.
6. **An entity moved whole is drawn out a little.** Measured (section
   2). The record says it should not be. In this work, or after?

---

## 8b. What is built so far

Built on your "Yes, this shape" and "Carry on without". Meanwhile I
took the answers this page recommends for section 8: the older way of
talking to the card, and no change to what the engine does today, so
that the card can be held against the processor dot for dot.

| | |
|---|---|
| `src/sheets.js` | Sheets of whole numbers on the card, and sums that fill them. It knows nothing of a layer |
| `src/card-scene.js`, `card-change.js`, `card-strokes.js` | Each layer's pass, beside the layer it belongs to. Each takes the sheets and nothing of the other passes |
| `src/card.js` | Puts the passes together, as `book.js` and `show.js` put the layers together, and lets go what is no longer shown |
| `src/made.js` | The list of what each thing hands its pass. A test holds every owner to it, and the card reads those names through it: a wrong name is refused. What a thing says already (a shape's arrow, a change's ends) is listed where it is said |
| A thing says what it is made of (`made`) | A shape, the top layer and a picture each hand on what their answer is worked out from. It is in the one list of what a thing may say |
| The scene pass | Every shape of the book: what stays (with its brush slide, its swings, its tilt, sliding sideways, a short arrow of its own), and what runs along a drawn line, in rounds, or to and fro |
| `transition-room/card-test.html` | The card, asked: six lines, all yes on this machine |
| The change pass | Where each end of a row stands, which dot it is, how seen each end is; how far along its way, by its ease; drawn toward its river. From a scene, or from a change still going |
| `transition-room/card-scene-test.html` | Every page of the book on the card, against the processor |
| The strokes pass | The way each dot came, as places along it, and how long it is. What was said at the last ticks is kept on the card, in sheets |
| The strokes' memory has one owner | Which ticks are kept, when they are let go, and how they are carried from a scene into a change are the strokes' own rules (`strokes.js`). They are told where to keep: in rows on the processor, in sheets on the card |
| `transition-room/card-change-test.html` | Page turns on the card, against the processor |
| `transition-room/card-strokes-test.html` | A show played tick by tick on both at once |
| The painter, given either | One painter (`strokePainter`). It paints what the strokes answer with: rows of numbers from the processor, or sheets on its own card. How a ribbon looks is written once. It owns the canvas, and so the card |
| The show is told who works its strokes out | `createShow(book, { strokes })`. Not told: the processor's. A painter offers its card's. Either way the show owns its strokes, and the page asks `show.at(tick)` and paints the answer |
| `transition-room/checks.html` | One page that runs every check of the card in turn, and says yes or no once |
| `transition-room/card-picture-test.html` | The same show painted both ways, side by side, and the two pictures held against each other |
| The book's page, from the card | `transition-room/book.html?card`. Without `?card` it is as it was |

**Checked, on this machine.** All twelve pages, at four ticks each
(the last nearly eight minutes in):

| | |
|---|---|
| Rows of the book worked out on the card | all 99,971 |
| Which dot each row holds | the same, every one. Rounds and their chance included |
| Where each dot is | the most one is off is six millionths of the page |
| Its colour, size, and how much is seen | the same; how much of a dot is here, to one part in ten thousand |
| The engine's own tests | 200 pass |

**And page turns.** Five turns, each at ten ticks: before the tap, at
it, through its window, at its end and after. A tap part-way. A third
tap while both are still going. And the ease turned while a change
goes.

| | |
|---|---|
| Rows looked at | 613,341 |
| Which dot each row holds | the same, every one |
| Where each dot is | the most one is off is a hundred-thousandth of the page |
| Its colour, size, and how much is seen | the same, to three parts in a hundred thousand |

**And the strokes.** A show played tick by tick, the processor's
strokes and the card's asked at every tick: at rest, through a tap,
through the whole change and on into the scene it came to; a tap
part-way; a stroke of 120 ticks; drawn at every third tick; stepped
back and far on; a stroke of no ticks.

| | |
|---|---|
| Dots' ways looked at | 1,430,419 |
| Which dot each row holds | the same, every one |
| Each place of each way | the most one is off is eight millionths of the page |
| How long each way is | the same, to eight millionths |

**How fast.** `transition-room/card-speed.html`, a full page of dots
(47,986 rows on page 8), 120 ticks a second. The card's times are from
this browser; the processor's are from the command line, since my
hidden browser tab slows the processor and its numbers there are not
to be trusted.

| A tick of | The processor | The card, until done |
|---|---|---|
| A page at rest, stroke of 12 ticks | 3.7 ms | 0.7 ms |
| A page turn, stroke of 12 ticks | 10.5 ms | 1.1 ms |
| A page at rest, stroke of 120 ticks | 5.9 ms | 1.8 ms |
| A page turn, stroke of 120 ticks | 12.7 ms | 2.0 ms |
| A page at rest, stroke of 500 ticks | 9.9 ms | 2.8 ms |

A tick at 120 a second is 8.3 ms. The processor itself is busy for
about 0.2 to 0.3 ms of a tick, telling the card what to do.

What these do not include: drawing the ribbons, which both do today
and which is not yet fed from the card. And they are this machine
only. Nothing is measured on a phone.

**A change that is no longer needed is let go.** Tapped 39 times, a
change every 60 ticks, the card never held more than 11 at once.

**And the two pictures.** The same show painted by the painter as it
is fed today, and by the painter fed from the card: through a page
turn, with a long stroke and a tap part-way, and on the galaxy.

| | |
|---|---|
| Pictures looked at | 46, each 700 by 524 |
| Painted dots of the screen | 2,745,656 |
| That differ by more than 6 in 255 | 29 |

**A fault it found in the processor's own engine.** Asked about a
tick before the first, a place on a line failed: the mark for
"nothing worked out yet" was a number a round can have. Mended at its
root, test first (`held.test.mjs`). The card was right.

**That the check bites.** I changed one number in the card's sum, two
times over, and put it back each time. A wrong number in the brush
slide: no on 8 of 12 pages. A wrong number in a round's chance: no on
the one page that has rounds given by chance (the galaxy). A wrong
number in the river's weights: no on 6 of the 8 turns, with places
off by six tenths of the page. A dot's name carried wrongly from a
scene into a change: no on 3 of the 6 plays.

**Weaknesses.** The checks are pages, since a card cannot be asked
from the command line. One page runs them all (`checks.html`: six
checks, 48 lines, all yes), but someone has to open it. Only the galaxy has such rounds, so only one page
holds that part of the sum. A painting made by hand should hold it
too.

**Not done.** You have not looked at it. A whole tick with the
drawing has not been timed where it can be trusted: my browser tab is
hidden and draws no pictures. Nothing is measured on a phone. And the
book's page still uses the processor unless its address says `?card`.

### Where the building turned out otherwise than the plan

| The plan said | What was built |
|---|---|
| `painter.paint(show, tick)` | `painter.paint(show.at(tick))`. The show owns its strokes, and is told who works them out |
| A thing gives `fill(card, tick)` | `card.of(thing).fill(tick)`. A thing says what it is made of; the card makes its twin |
| The strokes keep nothing | They keep what was said, in sheets on the card |
| The processor hands each shape how far its clock has run, already wrapped | So for swings, the brush slide and to-and-fro. **Not** for how far paint has run along a line, which is each dot's own. See the limit below |

### The cold reader, and what it found (25 November)

A fresh reader put each sum on the card beside the processor's, by
reading. It found the sums the same but for four edge cases, and found
real faults elsewhere. Its deeper point: the two copies were joined by
names only, with numbers and lifetimes said again by hand.

| It found | Now |
|---|---|
| A change kept hold of the change it set out from, after that was given back to the card. Stepped back, it would read from what was gone | A change asks for its two ends when it is asked. One that was let go is made again. A check steps back across it |
| The grids for ways and lengths were dropped, not given back, at every page turn | Given back. So is a book of sheets, whole |
| Numbers said twice by hand: how finely a line is measured, a line's pieces, a stream's stretches, how much the strokes keep, the brush slide's and the drift's numbers | Each is named once, by the layer that owns it, and its pass takes it from there |
| The ease on the card is a row of numbers, not the ease | Said so. The row is eight times finer (8,193 numbers). A check uses an ease with a sharp knee |
| A swell of less than nothing was flat on the card | The same as the processor |
| A round's chance would go wrong past 65,536 dots | Refused, said plainly |
| A grid too big for a card, or more kept than the card looks back through, failed silently | Refused, said plainly |
| The strokes on the card took a wrong setting in silence, and could not be let go | A wrong name is refused. They can be let go |
| A shape the card had no sum for was quietly left out | Refused when the scene is made |
| A pass borrowed leaves it had not taken | Leaves for asking into are set apart |
| The strokes' pass did by hand what the sheets should do | The sheets do it |
| A check page that looked at nothing counted as yes; a timing counted as yes or no | Neither does |

**Checks added for what the pages never reached:** a tick before the
first; a tick an hour in; stepping back across a change after it was
let go; an ease with a knee; a stroke's length turned while it plays;
stepping back and on across a page turn.

### The second cold reader (25 November)

A fresh reader read every card file beside the processor file it
mirrors, and the check pages. It ran nothing on a card.

**Where it found nothing.** The card's sums against the processor's,
branch by branch (scene, change, strokes), apart from the first line
below. Anything given back twice, or used after it was given back.
Anything left set that a later pass leans on.

**What it found, and what became of each:**

| Finding | Is it so? | What I did |
|---|---|---|
| Paint running along a line loses its fine place as hours go by. Its numbers: 42 millionths of the page at an hour, 4 ten-thousandths at ten hours, 18 at a day | Yes. It is the first known limit below, with better numbers than mine | Not mended. The comment that read as if it were handled now says it is not. A proposal is below |
| Tapped again and again, each inside the last change, the processor keeps every change ever made: each holds the one it set out from | Yes, by reading. The card lets them go; the processor does not | Not mended. It is a choice, below |
| A show cannot give back what its strokes keep on the card; and two shows on one card would each let go what the other needs | Yes. The book's page makes one show, so it does not bite there. The check pages make several | Not mended. Written down |
| A thing refused part-way (too many swings, a shape with no sum) leaves what was already made on the card | Yes | Not mended. Nothing in the book is refused |
| A lost graphics card is not handled | Yes | Not mended |
| The card read a line's length round the list of what a line is made of | Yes | Mended: it is in the list, and read through it |
| Two comments said more than the code does | Yes | Mended |
| What the pages do not look at: times past an hour; whether anything is given back but a change; changes no show makes; other screens' cards | Yes | Written down here |

**Two of these are choices, and yours.**

1. **Paint on a line, over a day.** A page left open for a day shows
   running paint stepping unevenly. The mend is to hand the card how
   far paint has run in two parts, a coarse and a fine, and do the sum
   on both. It is a careful change to one sum. Wanted now, or when a
   book is left open that long?
2. **How far back may a show be stepped.** Today, any tick ever: so
   every change must keep what it set out from, and a long run of
   quick taps is never let go. If stepping back stops at the two
   turns a show keeps, a change can let go of what it set out from
   once that is over, and the chain is two long. Your words are "I
   should be able to define at any point where the frames stand so I
   can basically ... animate back in time or forward in time"
   (ledger 2.13). I have not changed it.

### Known limits, not mended

- **Long times: MENDED, 25 November.** How far paint has run along a
  line was handed to the card as one number from the first moment,
  and the card counts to seven digits. Measured before the mend: an
  hour in, 45 millionths of the page; a day in, up to three whole
  pages off, with the wrong dot in a row. Now the processor says,
  every 64 seconds, where each running place stands, by its own sum,
  and the card carries on from there. A day in: 1.2 millionths of the
  page at the most, and no name wrong. The check looks ten hours and
  a day in.
- **A scene on the card is never given back.** A book has only so
  many. It can be; nothing asks.
- **Two strokes on one card** would each let go changes the other
  needs. Those are then made again, which is slow, not wrong.
- **The checks came after the code**, against your rule.
- **Every sum is written twice.** What holds them together is the
  check pages.

---

## 8c. The acceptance list, walked on the card

Section 3, line by line: what holds each line on the card today. "By
the processor" means the card does not come into it: the work is done
once, on the processor, as before.

| Lines | On the card | Held by |
|---|---|---|
| A1 | Where each dot is, at every tick, is worked out on the card | the scene, change and strokes checks |
| A2 | **Partly.** At a tick the processor still says what is shown, keeps count of which ticks the strokes have, and tells each shape a few numbers. It works out no dot. At a tap it makes the turn, as before | read, and timed: 0.2 to 0.3 ms a tick |
| A3 | Nothing is copied back to draw | the painter reads the sheets where they are; only the checks read back |
| A4 | Layered | the wiring test |
| B1, B2 | Worked out from the tick; any tick, in any order | scenes at four ticks; strokes stepped back and far on |
| B3 | The same chance, the same turn | by the processor (the tap); a round's chance on the card is the engine's own |
| B4 | Keeps time with the world | unchanged: the page's |
| B5 | Pure, with memory only so as not to ask twice | a sheet is kept by its tick; the strokes' kept sheets |
| C1 to C6 | A scene at rest | the scene check: all twelve pages |
| C7 | Calm, not dead | yours: "This looks really good." |
| C8, C9 | Depth is real; what makes way is painted behind | **no**, as on the processor |
| D1 to D15 | A change | the change check: five turns, a tap part-way, a third tap, the ease turned |
| E1 to E5, E7 | Strokes | the strokes check, with strokes of 0, 12, 120 and 500 ticks; the two pictures |
| E6 | A thing moved whole is not smeared | **no**, as on the processor |
| F1 to F3 | How much paint | by the processor (when a scene is made). F3 is **no**, as before |
| G1 | Settings turned while it plays | a stroke's length and the ease: checked. How long a dot comes: checked. The rest are heard at the next tap, on the processor |
| G2 | A name there is no setting of is refused | by the processor; and what a layer hands its pass, by `made.js` |
| G3 | Painting changes nothing | the painter reads and writes nothing of the layers |
| G4 | Another painter could stand in its place | not tried |
| H1 | Tests first | **not for the card's sums.** Each check page was written after the pass it holds. Each was then shown to bite |
| H2 | One way of doing each thing | each sum is written twice, by design; everything else once |
| H3 | The whole on one page, built in one go | built pass by pass, each proved before the next |
| H4 | No dot anywhere else than the processor says | every check above |

Walking it found two lines the checks had not reached: a stroke of
500 ticks, and how long a dot takes to come, turned while it plays.
Both are checked now, and both hold.

---

## 9. The order it would be proved in

It is one piece of work, built whole. Each of these is shown on the
test page before the next is begun.

1. The card fills a sheet as finely as a dot's place needs, and gives
   it back. On a phone as well as here.
2. A dot's name across earlier ticks: the strokes pass, on rounds by
   themselves.
3. Every sum of a scene, each by itself, on a painting made by hand.
4. Every page of the book at rest.
5. A change of two scenes, with its river and its ease.
6. A change from a change.
7. The strokes, short and long, measured.
8. Every acceptance line of section 3, gone through one by one.

If the first or the second does not hold, the design does not, and I
would say so before going on.
