# Two clocks: a streak is the dot's own way

**Status: history.** The design of the streak mend, which is built
(section 14). What is true of the engine now: `particle-blueprint.md`.

**Read section 13 first: it is the design as it now stands.** Three
readers have been through this page. The second and third each built
it on copies of the files and measured. Sections 1 to 12 are kept as
written, with what was wrong in each marked in 11 and 13.

25 November 2026, for Craig and for a cold reader. **A design. Built
on 26 November: section 14.** It replaces `particle-carried.md`, which was
withdrawn.

## 1. The fault it mends

A wave goes to and fro. Its paint runs along its line. The paint's
streaks stretch to twice their length one way and shrink to a third
the other, and they lean. Measured (`particle-carried.md`, section 1).

Craig: "if we move the parent layer ... we can move that parent layer
around without affecting ... the streak within the child or the
descendant objects."

## 2. The idea, in one line

**A streak asks: where was this dot a moment ago, with everything
that carries it held as it is now?**

Two clocks. The dot's own motion runs back in time. All that carries
it stays at the present. So a streak shows the dot's own way and
nothing else, set down where its thing is now.

## 3. What is a dot's own, and what carries it

Every way anything moves in the engine today, sorted. This sorting is
the one rule (4.39), written down once.

| Motion | Whose | Clock |
|---|---|---|
| Paint running along a line | The dot's own | Back in time |
| Paint going to and fro along a line (`yoyo`) | The dot's own | Back in time |
| A short run of its own (a star's twinkle, a firefly) | The dot's own | Back in time |
| A dot sliding along the way the brush went (`stroke`) | The dot's own | Back in time |
| Travelling at a page turn | The dot's own | Back in time |
| A thing swinging (the boat, a wing, a tree) | Carries it | Held at now |
| A thing going to and fro (`effects`) | Carries it | Held at now |
| A thing carried sideways (`slide`) | Carries it | Held at now |
| A child riding its parent | Carries it | Held at now |
| Where a thing stands, lies and is turned | Carries it | Does not change in a page |

## 4. What changes

**What every thing that holds dots is asked.** Today: "where are your
dots at this tick?" Then: "where are your dots at this tick, with
their carrying held as at that tick?" When the two ticks are the
same, it is today's answer, to the bit.

| Layer | Change |
|---|---|
| A shape's own sum (`shape-at.js`) | Each motion reads the clock that section 3 gives it |
| Where dots are (`held-at.js`) | The same: the thing's swing, slide and motions read the held clock |
| A picture | Passes both ticks on |
| A page turn (`change-at.js`) | A dot's share of its way is read at the past tick: travelling is its own. Its two ends are each asked with their carrying held. Nothing special for any kind of dot |
| The streaks (`strokes.js`) | For each place of a streak, ask the thing once: at that past tick, held at now. Draw through the answers |
| The graphics card | The same two ticks in the scene's sum and the page turn's sum |
| The drawing | Nothing |

## 5. What goes away

This is why it is a simplification and not an addition.

- **What the streaks remember.** Today they keep where every dot was
  at every tick they look back over, carry that from a page to a turn
  to the next page row by row, and let go of it when a thing says it
  was retold. All of that goes. The streaks keep nothing.
- **The card's largest memory:** the kept sheets of past ticks.
- **The yes or no on a shape** ("its dots were told" or "the thing
  was"). A carried dot, asked where it was with its carrying held, is
  where it is now. Its streak has no length. Nobody needs to say so.
- **"A picture says it was retold"**, added today for the knob.

## 6. What it costs

Measured (`particle-carried.md`, section 11). A streak has 3 places
with a brush of a tenth of a second, 6 with three tenths.

| | Today | At 3 places | At 6 places |
|---|---|---|---|
| The card, a full page, on a desk machine | 0.25 | 0.47 | 0.76 |
| The card, a page turn | 0.28 | 0.64 | 1.03 |
| The processor, a full page | 4 | 12 | 25 |
| The processor, a page turn | 10 | 31 | 61 |

In thousandths of a second a picture; 8.3 to spend at 120 a second.

- The card: small, on a desk machine. **A phone is not measured.**
- The processor: too slow for a full page. It is the tests' and the
  `?processor` view's. Tests use few dots.

## 7. Where it is worse, or I am unsure

1. **A streak that has just begun.** Today a new dot's streak grows
   tick by tick, because every tick is kept. Here it is asked at only
   3 to 6 places, so it grows in that many steps. A new dot is still
   fading in while this happens (half a second, against a streak of a
   tenth to three tenths), which may hide it. Craig once said of
   this: "strokes are not fading in on birth ... they are just
   appearing". **His eye is the test.**
2. **"A thing may be told a brush"** (4.39, a knob). With no yes or
   no, that becomes: "this thing's carrying counts as its dots' own".
   One flag on a thing. It is the one place a flag survives.
3. **`slide` renames a dot** when it comes round the page's edge.
   Held at now, the dot has its present name at every past tick. I
   believe that is right. Not shown.
4. **A turn tapped during a turn.** Its end is itself a turn, asked
   with two clocks. I believe it nests. Not shown.
5. **The travelling brush** (how a streak's length changes as a dot
   leaves one thing for another) was built with care on the kept
   past. It should stand, since it is a number a dot says. Not shown.
6. **The size.** It touches every sum that says where a dot is, on
   the processor and on the card. Larger than the tree.

## 8. How it would be built, so that nothing is ever half done

1. Tests first, for the fault: the waves' streaks, moving, are what
   they are at rest. Failing today.
2. Every thing is asked with two ticks; told the same tick twice, it
   answers as today. The whole test suite passes unchanged. **No
   behaviour changes in this step.**
3. The streaks ask at each place and keep nothing. The fault's tests
   pass. The old remembering is deleted in the same step, not left
   beside it.
4. The yes or no on a shape is deleted.
5. The card, the same.
6. Craig looks: the waves, the boat, a page turn, a new dot's streak.

## 9. How I would know it is right

- The waves: a streak's length and lean, moving, are what they are at
  rest. On a diagonal too.
- A swinging thing with paint on a line: the same.
- A child of a thing that moves: the same.
- Through a page turn from a moving thing to a still one: the tail of
  a travelling dot's streak lies on the way the dot is seen to go,
  with the thing held. (This is what the withdrawn proposal failed.)
- The book as it was before any thing moved: every streak the same,
  to within what a streak's places allow. **Not to the bit:** see 7.1.
- Any tick, in any order, the same streaks. This becomes true by
  construction, since nothing is kept.
- The card and the processor agree.

## 10. Questions for the reader

- Is section 3's sorting right, and complete?
- Is anything in section 5 needed after all?
- Is section 7 the whole list of where this is worse?
- Is there a smaller change that mends the fault without a patch?

## 11. Read cold, and tried for real (25 November)

A reader who did not write this copied the engine's files, gave them
the second clock, and measured on the processor. It did not run the
card. **Verdict: clean with named gaps. Two clocks is the right
shape.**

### 11.1 What it measured

| | Today | Two clocks | Should be |
|---|---|---|---|
| Near wave, a streak's length | 0.078 one way, 0.012 the other | 0.040 | 0.040 |
| The three waves, lean off rest | 6 to 76 degrees | 0 | 0 |
| A dot leaving a moving wave at a page turn: its tail off its own way, in 100 of the streak | 73 to 96 early in the turn | 0 to 1.6 for the middle dot; nine in ten under 7 | 0 |
| The withdrawn proposal, the same measure | | 8 to 15; nine in ten 20 to 48 | |
| The maple, which sways and slides along its brush: length off rest | 4 to 12 in 100, up to 29 | 0.01 in 100 | 0 |
| The boat, trees and gull, given a full brush | no brush | a streak of exactly nothing | nothing |
| Names, 5.5 million askings | | none disagree with today | none |
| The biggest jump of a streak from one picture to the next, in a page turn | 0.032 | 0.029 | no new jumps |

Its page-turn measure used an outside check, not the idea's own
definition: the sum of the dot's own steps, tick by tick.

### 11.2 What is wrong in this page as written

| # | Where | What is wrong | What is right |
|---|---|---|---|
| 1 | Section 3, "travelling at a page turn: the dot's own"; section 5, "the yes or no goes" | Not for every dot. When a page turn moves the boat whole to its new place, every dot of it would streak: measured, 0.011 to 0.027, as long as a wave's. By the rule the **thing** was moved | The same sorting, applied at the turn. A dot that leaves its thing for another: its own. A dot that stays with its thing while the thing is moved to its new place, or shown as its next picture: carried. The engine already tells these kinds apart. With that, the yes or no can go |
| 2 | Section 8, the order | Steps 3 to 5 leave the processor mended and the card not: tests would say yes while the page still stretched. Deleting the yes or no before the card is done would blur every boat and tree | The processor and the card change together at every step. The yes or no goes last, on both |
| 3 | Section 7.1, "3 to 6 steps ... may be hidden" | Understated. A new streak shows nothing for 7 pictures, then jumps: for the water five jumps of 13 to 20 in 100; for short-brush paint one of 62 and one of 40, while the dot is 12 to 25 in 100 seen. And "3 places" never applies: the longest brush in the book, the water's, sets 6 for every page, so paint with a tenth-second brush has only two places within its reach | Its fix, not built: ask each dot at **its own** moments (the lesser of its brush and its age, split into its places), not the whole thing at common ticks. Then a new streak grows tick by tick and a short brush is exact. The price: a thing is asked with a row of moments, not one tick |
| 4 | Section 6, the cost | Left out: a long stroke (up to 33 places, where today it costs no more); a turn tapped during a turn (three pages asked at each place); and the card being re-told where running paint stands, which today happens once in 64 seconds | Count them before building |
| 5 | Section 9, the tests | The waves, the child and the swing hold by construction, as in the withdrawn page. They guard the wiring only | Hold the page turn and one page at rest against the outside check |
| 6 | Section 7.2, the flag for "a thing may be told a brush" | It is the old yes or no under another name, and it does not say which carrying it means. Nothing in the book uses it | Leave the knob out until something wants it. Craig's to say (4.39 is his) |

### 11.3 What held when it tried to break it

- Names, through `slide` and through paint that starts again as
  another dot.
- A page turn: no new jumps at a tap, setting out, landing or let-go.
- Swings: the streak keeps its length and turns with its thing.
- Dots nothing carries: within 1 in 100 of today.
- Told the same tick twice, every thing answers as today: 276 of 280
  tests pass on the copy unchanged; the four that do not are the
  copy's, not the idea's.

### 11.4 Where this leaves it

The shape is right. **It is not ready to build.** One real question
is open, and it is a design question, not a detail: whether a thing
is asked at common ticks (simple; a new streak grows in stairs) or
each dot at its own moments (exact; a larger change to what a thing
is asked, and not yet thought through for a page turn on the card).

## 12. The open question, worked through (25 November)

Craig: "Yes, go". Still paper. This section is for a third reader.

### 12.1 The two ways

| | A whole thing at a few fixed moments | Each dot at its own moments |
|---|---|---|
| What a thing is asked | One tick, and the tick its carrying is held at | A moment for each dot, and the held tick |
| A new streak | Grows in stairs: measured, nothing for 7 pictures, then jumps | Grows smoothly, tick by tick |
| Paint with a short brush | Two of six places within its reach | All its places within its reach |
| The rule for a dot younger than its streak | "Leave out a place where the dot had another name" | None is needed: see 12.2 |
| A page turn on the card | Its two ends are asked again at each fixed moment | Its two ends are asked at the moments the turn hands down |

**I propose the second.** The first cannot be made smooth: a dot that
did not exist at a fixed moment has no place there, and its place at
the moment it began can only be had by asking at that moment.

### 12.2 A dot's brush is how far back its streak reaches, and never more than its age

Today a dot says its brush (the length said for it), and the streak
layer separately finds out how old the dot is by looking through what
it remembers. With nothing remembered, something has to say the age.

**The dot's brush says it.** A picture already knows how long each
dot has been there (it is how a dot fades in). So a new dot's brush
is nothing, and grows tick by tick until it is the length said. The
streak layer takes the brush as it is given and asks at moments
within it. Every one of those moments is inside the dot's life, so
its name is always the same, and no rule for "it was not there then"
is left.

No new number on a dot. One number means a little more than it did.

### 12.3 What a thing is asked, exactly

**Where is each of your dots at its own moment, with all that carries
it held as at this tick?** The moments are given as a row, one for
each dot. Given the held tick for every dot, it is today's answer.

- **A picture** works each dot out at its moment. On the processor
  that is the sum it already runs, with the moment read from a row.
- **A page turn** works out, for each of its dots, how far along its
  way it was at that moment (if it is leaving its thing for another:
  section 11.2, row 1), and asks each of its two ends for that dot's
  two places at the same moment. It hands the moments down. An end
  may itself be a page turn; the same again.
- **The streak layer** asks once for each place of a streak. For
  place *j* of *K*, a dot's moment is now, less its brush, times how
  far that place is from the head.

### 12.4 On the graphics card

- **A page at rest:** the scene's sum is run once for each place,
  with each dot's moment worked out inside it from its own brush.
  What it writes is the two numbers of a place, not the twelve of a
  dot.
- **A page turn:** the turn writes a sheet of moments for each end,
  row by row; each end's sum reads its moment from that sheet. Then
  the turn mixes the two answers.
- **Kept between pictures:** nothing.

This is the part I have least right to be sure of. It is reasoned,
not run.

### 12.5 What it costs, as far as is known

- The same number of askings as section 6 measured: one for each
  place. Each writes less.
- Places are as many as the longest brush in the book needs: 6
  today. A very long stroke (up to 33 places) costs 33 askings, where
  today it costs no more than a short one. **That is a real loss**
  for "drag to 500", which Craig once asked for as a knob.
- A phone: not measured.

### 12.6 How it would be built

Each step leaves every test passing and the card agreeing with the
processor.

1. Tests for the fault, against the outside check (the sum of a dot's
   own steps). Failing today.
2. A dot's brush is never more than its age. Processor and card. The
   streaks' own rule for a young dot is deleted in the same step. The
   look should not change.
3. Every thing may be asked with a held tick and a row of moments.
   Asked as today, it answers as today. Processor and card. No
   behaviour changes.
4. At a page turn, a dot that stays with its thing is carried; one
   that leaves it is told. Processor and card.
5. The streak layer asks at each place and keeps nothing. Processor
   and card together. What it remembered is deleted in the same step.
6. The yes or no on a shape is deleted. Processor and card together.
7. Craig looks.

### 12.7 Questions for the third reader

- Does 12.2 hold? Is there any dot whose age the picture does not
  know, or knows wrongly: a dot carried round the page's edge; a dot
  at a page turn that only comes, only goes, or becomes another; a
  dot in a turn tapped during a turn?
- Does 12.3 nest, for a turn whose end is a turn?
- Is 12.4 possible as said? In particular, can a page turn hand
  moments down to its ends row by row?
- Is step 2 really a step with no change to how it looks?
- Is anything here a patch?

## 13. Read a third time, built on copies, and the design as it stands (26 November)

A third reader built section 12 on the processor, on copies, and
measured it against today and against the second reader's version.
**Verdict: ready, with named changes.** It did not run the card.

### 13.1 Each dot at its own moments: right, and measured better on every count

| | Today | A whole thing at fixed moments | Each dot at its own moments | Should be |
|---|---|---|---|---|
| A new streak's growth each picture, in 100 of full | 3, every picture | Nothing for 7, then 12 to 22 | 3, every picture | Smooth |
| Paint with a short brush: its tail off today's, in 100 | 0 | 59 | 0.4 | 0 |
| The waves: length against rest | 0.02 to 2.5 times | 1.000 | 1.000 | 1 |
| A dot leaving a wave at a turn: its tail off its own way (outside check), 9 in 10 | 83 | 2.7 | 0.2 | 0 |
| A dot landing in a wave: the same, middle dot | 35 | 0 | 0 | 0 |
| A turn tapped during a turn: the same, 9 in 10 | up to 79 | 3.6 | 0.2 | 0 |
| Dots nothing carries: off today's, in 100 | 0 | up to 24 | 0.4 | 0 |
| Any tick, any order; the motion knob turned | | | No difference | None |

The outside check also shows something not known before: **today's
streaks at a page turn are wrong by 15 to 90 in 100**, moving waves or
not. Only this mends them.

### 13.2 What was wrong in section 12

| # | Where | What is wrong | What is right |
|---|---|---|---|
| 1 | 12.2, "the brush says the age" | One number made to carry two meanings. Four faults came from it: streaks right across the page if done as its own step; a moment falling a hair outside a dot's life (3,665 streaks in 1.8 million, each a line up to three pages long); a brush that is not the dot's age at a page turn; a jump when a dot sets out | **A dot says how long it has been**, beside how long it has left. It already says the second, never mixed with its other numbers, and a picture already has the first in the next row. The brush stays the length said. A streak reaches back the lesser of the two |
| 2 | 12.6, step 2 | Not a step with no change, and the streaks' rule for a young dot cannot be deleted there | That rule goes only when the streak layer stops remembering |
| 3 | 12.4, the card | Three things. An end of a turn must hand up its dot's name with its place, not two numbers. The to-and-fro of paint on a line is worked out for a whole shape before the card's sum, so it cannot take a dot's own moment as written. And one asking for each place is the dear way | All of a streak's places in one draw. The count of draws then does not grow with the places |
| 4 | 12.5, a very long streak | Worse than said, and partly needless: the count of places is one number for the whole show, so paint with a short brush is asked at 33 places | Count places from what is shown now, and ask each thing once for a dot's whole way |

### 13.3 The design as it stands

**The rule (the formula, line 3):** a streak is the dot's own way,
with all that carries it held as it is now.

**What every thing that holds dots is asked:** for each dot, its way:
where it was at each of a few moments within its own reach, with its
carrying held as now. One asking gives all the places.

**A dot's reach** is the lesser of its brush and how long it has
been, stepped back inside its own life and never past its beginning.

**The sorting** (section 3, with 11.2's correction): paint on a line,
to and fro on a line, a short run, sliding along the brush, and a dot
leaving its thing for another, are the dot's own. A swing, a thing's
motions, a slide, a child riding its parent, and a thing moved whole
at a page turn, carry it.

**What a dot says:** one thing more: how long it has been. Not mixed
with its other numbers, as "how long it has left" is not.

**What goes away:** all that the streaks remember; the card's kept
sheets (38 today); the yes or no on a shape; a picture saying it was
retold.

**What stays:** the travelling brush; letting a turn go a streak's
length after its window.

### 13.4 What it costs, as now understood

Draws on the card, a picture, with S shapes in a scene (14 on the sea
page, 28 in the valley):

| | Today | With this |
|---|---|---|
| A page at rest | S + 3 | 2S + 1 |
| A page turn | 2S + 4 | 4S + 5 |
| Kept between pictures | 38 sheets | Nothing |

About twice the draws, for none of the memory. **Counted from the
code, not run.** The card has not been built, even on copies.

### 13.5 What is still not known

- **The card.** Reasoned by three readers and by me; run by none.
- **A phone.**
- **A line that is not a page turn** (a bare line between two things)
  has no kinds. Which clock its dots read is not said.
- **A fault in today's engine, found on the way:** in a turn tapped
  during a turn, some travelling dots have no name for a second and
  a half. Not this design's. To be looked into by itself.

### 13.6 My decision

Craig asked that I judge this by the formula, the shape of the code
and the cost, and decide.

- **The formula:** it is line 3, exactly. It also removes the yes or
  no, which was line 3 said a second, cruder way.
- **The shape of the code:** it deletes the most intricate part of
  the engine. A reader built it on copies and 276 of 280 tests passed
  untouched.
- **The cost:** about twice the draws and none of the memory, on a
  desk machine. Not known on a phone.

**I will build it,** processor and card together at each step, every
test passing after each. If the card cannot do it cleanly, or a phone
cannot afford it, I stop and say so; the processor's half is not to
be kept on its own.

**The order:**

1. Tests for the fault, against the outside check. Failing today.
2. A dot says how long it has been. Processor and card.
3. Every thing can be asked for a dot's way, held as now. Asked as
   today, it answers as today. Processor and card.
4. At a page turn, a dot that stays with its thing is carried.
5. The streak layer asks for each dot's way and keeps nothing. What
   it remembered, and its rule for a young dot, are deleted here.
6. The yes or no on a shape is deleted.

## 14. The build, as it goes

| Step | State | Held by |
|---|---|---|
| 1. Tests for the fault | **Done, 26 Nov.** Three tests, against the same book at rest: the waves, a slant, a child. Marked as still to do; failing today by 19 to 191 in 100 | `test/own-way.test.mjs` |
| 2. A dot says how long it has been | **Done, 26 Nov, processor and card.** Beside how long it has left; never mixed. On a page it is exact against names watched tick by tick, in 6.6 million askings. In a page turn it is never more than the name was held, until every dot has arrived; a dot that only comes has been no longer than since the tap. The card says the same to within a twentieth of a tick | `test/been.test.mjs`; the card's scene and change check pages |
| 3. Every thing can be asked where its dots were, held as now | **Done, 26 Nov, processor and card.** Its own question, beside "its dots at a tick", and answered only with places: `was(tick, ago)`. A dot is stepped back inside its own round, so no margin | `test/own-way.test.mjs`; the card's checks |
| 4. At a page turn, a dot that stays with its thing is carried | **Done, 26 Nov.** Only a dot that leaves its thing for another has a way across the turn that is its own | `test/brush.test.mjs`, against a dot's own steps |
| 5. The streak layer asks and keeps nothing | **Done, 26 Nov, processor and card.** The processor's streaks are 127 lines where they were 438; the card's 95 where they were 312; the card's kept sheets are gone | `test/strokes.test.mjs`, rewritten: 9 tests where there were 21, the others having tested the remembering |
| 6. The yes or no on a shape is deleted | **Not done, and Craig's to say.** It is harmless now: a carried dot has no streak by itself. But deleting it also removes "a thing may be told a brush" (4.39), which is his | |

**As built, against as it was** (26 November): 284 tests pass, none
still to do; the card's six checks say yes, the card's streaks among
them against the new specification. In the engine and its tests: 708
lines added, 1,352 removed. On the real page, on this machine: 120
pictures a second; asking the card takes 0.26 thousandths of a second
a picture at rest and 0.4 in a page turn.

**What it was built from:** the card trial's files (section 15),
brought in whole, then the specification reshaped to the two
questions of 15.3, and the trial's leftovers removed.

**Found while building step 2:** once every dot of a turn has arrived,
a dot that travelled takes the name of its place, which may not be the
name it travelled under. Its way is unbroken all the same. So what a
dot's "been" must mean, for a streak, is how long it has been there
unbroken, not how long one name has been written against its row.
Step 5 has to hold to that, since it will no longer check names.

## 15. The card, tried for real (26 November)

A trial on copies, in a real browser, on this machine's graphics
card. It built the whole of it: a page at rest, a page turn, and a
page tapped during a turn, two deep. I re-ran its page-at-rest
measure myself and got its numbers.

**Verdict: the card can do this, with named costs.**

### 15.1 Does it give the right numbers

| | Ways looked at | Farthest a place is from the processor's | Disagree whether a dot is there | Names wrong |
|---|---|---|---|---|
| Four pages at rest, eight ticks each, one a day in | 352,000 | 0.0000013 of the page | 0 | 0 |
| The waves moving, against at rest | 2,953 dots | 0.0000001 | 0 | 0 |
| Three page turns, 22 ticks each | 632,000 | 0.0000013 | 0 | 0 |
| A page tapped during a turn; and a third tap | 150,000 | 0.0000014 | 0 | 0 |

A sheet of dots is itself about that far from the processor today.

### 15.2 The shape of its code, read first

| File | Before | After |
|---|---|---|
| `card-strokes.js` | 312 lines | 95 |
| The processor's streaks, `strokes.js` | 438 | 37, in a new file |
| `card-scene.js` | | 76 added, 35 removed |
| `card-change.js` | | 119 added, 36 removed |
| Everything, as tried | | 319 added, 337 removed; and `strokes.js` and some of `sheets.js` still to delete |

Its own blunt reading, which I share: **simpler overall, and not
evenly.** All the remembering goes. The scene's sums took "a moment
for this dot" without a second copy of themselves. But the page
turn's file on the card becomes the most intricate one there: one sum
used two ways, moments handed down, row maps. What is left is about
who asks whom, not about remembering.

### 15.3 Three things it found that change the design

1. **Step back inside the dot's round, not in time.** A dot is the
   one its place holds now; where it was is "so much less far into
   its round, and never before its beginning". Both numbers are
   already in the sum. So no margin is needed, and the third reader's
   hundredth of a tick goes. This is better than what section 13
   said, and takes its place.
2. **Asking for a dot's way is its own question.** On the processor,
   answering "where were your dots at a past moment" through the same
   door as "what are your dots now" forced the line to treat where a
   dot is differently from its other numbers: names and how seen it
   is must be as now, only places as then. That is against that
   file's own rule (every number the same way). **So a thing that
   holds dots is asked two things, not one stretched to do both:**
   its dots at a tick; and its dots' ways. A way is only places.
3. **No sheet of moments.** A page turn hands its ends what it
   already has: how far back each of its dots reaches. Each end
   writes its dots' ways into a grid the turn owns.

### 15.4 The cost, third

A full page of 48,000 dots, six places, on this machine:

| | Draws today | Draws then | Time today | Time then |
|---|---|---|---|---|
| A page at rest | 16 to 33 | 29 to 63 | 0.9 to 1.1 | 0.9 to 1.1 |
| A page turn | 24 to 63 | 45 to 123 | 1.3 to 1.6 | 1.6 to 2.0 |

In thousandths of a second a picture, of 8.3. A page at rest costs
the same. A turn costs about a third more. A long streak costs
*less* than today. Nothing is kept between pictures (38 sheets
today). One machine; no phone.

### 15.5 What needed a special case, by its own list

Fourteen items. The ones that matter for shape:

- The in-round rule is said on both sides (15.3, 1). It is a rule,
  so it belongs to the specification, and the card follows it.
- Two ways of drawing the same rows, because one is faster on this
  card: a cost of speed, in the implementation, where such things
  belong.
- Paint is assumed to run forward along a line. The whole book does.
  The number a dot says for how long it has been assumes it already.
- Not built: a line that is not a page turn. Not run: one case of a
  turn inside a turn that the show never makes.

None of them is a rule that exists only on the card.

