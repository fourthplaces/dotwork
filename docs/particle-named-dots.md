# Named dots: the transition and the strokes, on one page

**Status: history.** A design that was built. What is true of the
engine now: `particle-blueprint.md`.

24 November. A draft by Claude for Craig to push on.
**Built on 24 November, on Craig's "Yes, build it": see section 13.
Judged by him as it went: "Better!"; of the rivers, "I love the
variations of this. This is really good."; of the longer window,
"Yeah. Better." Cleaned up on his word: section 17.**

Craig: "I hope we're not patching code." "I want to understand why
this is happening. Sounds like there's an issue with the design?"
"Yeah dots should have names or IDs right?"

---

## 1. The fault this page is for

A place on a line holds one point after another. Three times a place
was taken for a dot: the galaxy "shooting", 1,106 flights in the first
whole transition, and now stars shooting as strokes. Each was put
right where it showed. The cause is one thing: **the name was not part
of the dot.**

## 2. A dot

| | |
|---|---|
| its **ID** | which dot it is. Never mixed, never changed |
| its **props** | where it is, its colour, its size, how much it is seen. Mixed from A to B |

The ID is the top layer's own: who holds the point, which place of
theirs, which round. Nothing is invented.

**It is said in two parts.**

- **Who, and which place**, are the dot's row. Within one thing (a
  scene, or a change) a row is always the same place.
- **Which round** is the number the dot carries.

So within one thing, the same row with the same number is the same
dot; the same row with another number is another dot.

**Between two things a row is not an ID.** A scene and a change keep
the same dots in different rows, and a dot that travels takes a new
name at the tap. There the change says which of its rows are which of
the other's, and whoever looks across the two goes by that.

*Reworded 24 November, after Astra's review, on Craig's "let's fix it
all". This page said: "A row is where it is kept. **Nothing may use a
row as an ID.**" What that was for still holds: no stroke joins two
dots because they sat in the same row, since the round tells them
apart. But read to the letter it was not what the code did. Now the
page and the code say the same, and `transition.js` ("WHAT CAN BE
ASKED") says it too. Craig has not yet read this wording.
(`particle-coming-and-going.md`, sections 20 and 21.)*

## 3. Three layers, one kind of thing handed down

```
what is held   ->   the transition   ->   the strokes
(the top layer)     (a change of scene)   (the rendering)
```

Each hands the next **dots with IDs**. That was the rule on the top
layer's page; the clean room dropped it.

## 4. One question, said once

> Where was the dot with this ID, at that tick?

It may answer: **it was not there.** Every layer can be asked it.
Three things look across two ticks, and all three ask only this:

| who | compares |
|---|---|
| a change | the tap with now |
| a stroke | some ticks ago with now |
| a change set out from a change | the tap with now |

There is no way to ask about a row. So there is nothing to remember,
and nothing to forget.

## 5. The ID of a dot in a change

| the dot | its ID |
|---|---|
| the same in both scenes | that ID |
| becomes another | the two IDs it goes between |
| only goes | the ID it had |
| only comes | the ID it will have |

> **Replaced, 24 November.** The rule in this section, and the name "of
> the two it goes between", are gone: a dot sets out only if it will
> last the journey, and is the dot it becomes all the way. See
> `particle-coming-and-going.md`, section 11. What follows is kept as
> the record of how it was.

A dot is over when either of its IDs ends. What is seen there after is
new paint, with an ID of its own. (This is the rule already in the
change; it becomes what an ID means, not a check.)

## 6. What a change of scene is: only what you have judged right

1. **What is the same is not touched** (ledger 6.1). An entity in
   another picture of itself keeps its dots and goes straight: the
   boat.
2. **The rest goes by rivers and deltas** ("Yes, that's it"). A river
   is made between the paint free to travel and the places free to be
   gone to. Each dot: onto its nearest river, down into the one
   stream, out by the delta nearest its place.
3. **One window** for the whole change. Inside it each dot has a wait
   and a length of its own: a longer way takes longer; dots on one
   river set out near each other; a little chance.
4. **The ease** is four numbers ("easing works").
5. **Both scenes keep moving**, and what is left goes on moving ("Go
   on moving"). A tap part-way sets out from the change still going.
6. It is all worked out **from the tick** and nothing else.

Which dot goes to which place is by chance, among what is free. Paint
left over, when the scenes have different amounts, goes or comes where
it is.

## 7. The strokes: a layer of their own

A dot is drawn as the line from where it was, some ticks ago, to where
it is. At rest that is a dot. ("What I'm asking for is for the
particles to turn into wind.")

- It asks section 4's question. If the dot was not there, there is no
  line. **That is the whole of the shooting stars.**
- A drawn-out stroke is fainter, not thinner (ledger 4.11).
- It decides nothing else. Another rendering could stand in its place
  (ledger 2.14, watercolours).

Today the strokes are written into two pages. They become a small file
with tests, like the others.

## 8. What is cut

Tried today, tested, and not part of what you judged right:

- a dot drawn "toward" a line; the line as a well
- "all that can, the nearest first"
- the river made by chance alone; the gust along a line
- the three winds said as paths
- the look in the middle of a way; "away"; "new paint comes late"
- the wind that blows across dots (the "sand" sketch)

The sketch pages stay, to look back at. The layer keeps none of it.
*(The sketch of wind as sand went in the clean-up: section 17.)*

## 9. Where this differs from what you said before today

You should see these, not find them later.

- **Paint is seen all the way.** On 21 to 23 November you had paint
  fade out, travel faint, and come up only in place (ledger 5.4, 5.5,
  5.7, 5.8). What you judged right today is in sight all the way.
- **Dots take different lengths of time.** On 23 November every
  leaving and arriving took the same time (6.8). Today: "some
  transitions may be faster than others."
- **Paint crosses the whole picture.** On 21 November: "a particle can
  only go so far" (5.2). Through a river, paint from anywhere may go
  to anywhere, by way of the one stream.

## 10. Yours to settle

1. **The five winds you chose** (ribbons, rising, swirl, two eddies,
   one stroke). Are they still wanted beside the river, as other
   transitions? The layer can keep a place for them; none is judged in
   strokes.
2. **Left-over paint.** It goes or comes where it is. Or it should
   ride the river too.
3. **Paint the book hands on by name.** You asked for that to be
   explicit: "the gold from a sail turns into a golden thread" (6.10).
   Here which dot goes to which place is by chance. Should a hand-on
   named in the book be kept: that paint to that place, by the river?

## 11. What it costs, not yet put right

Measured today, the valley to the sea, 30,652 dots: 77 pictures a
second during the change, and 111 ms at the tap. Two scenes of the top
layer are worked out every tick, and each travelling dot is drawn to
twenty places on its way. IDs must not add to that. To be measured,
not promised.

## 12. How it is built

One go, tests first. The first tests are section 4's: nothing can be
asked about a row; and on the book's real scenes, no stroke is longer
than its dot moved.

## 13. Built (24 November), and what building it showed

Craig: "Yes, build it". In `playground/demos/transition-room/`, tests first:

| file | what it is | tests |
|---|---|---|
| `transition.js` | the one line; a path; a dot's ID; the one question ("earlier") | `room.test.mjs`, 29 |
| `whole.js` | a change of scene, and nothing that was tried and left | `whole.test.mjs`, 28 |
| `rivers.js` | a river between two scenes | in `whole.test.mjs` |
| `picture.js` | a scene of the book as dots with IDs | in `whole.test.mjs` |
| `strokes.js` | the strokes, a layer of their own | `strokes.test.mjs`, 7 |

`book.html` is rebuilt on them. Everything in section 8 is cut from the
layer; `whole.js` is 177 lines where it was about 230. The kept winds'
file (`winds.js`) is back exactly as it was.

**The shooting stars, measured on the page.** Page 8 at rest, 30,652
dots, strokes twelve ticks long: the longest stroke is 0.016. Before,
20 strokes were longer than 0.15 and the longest was 3.12. A test
holds it on the book's own scenes.

**What building it showed.**

- **A dot of a change has the ID the page says** (section 5), and the
  change hands it down with the dot. So the one question works on a
  change exactly as on a scene: asked where a travelling dot was,
  after its point has ended, the answer is that it was not there.
- **A dot far from its river started with a jolt.** The ease chosen on
  the sketch was not quite flat at its start, and a dot two units from
  its river went 0.036 in its first tick. The ease a change has unless
  told is now flat at both ends: so a dot leaves as it was going.
- **Paint from far outside the picture goes fast**: up to 0.11 in a
  tick. It is not a leap: a test tells a fast dot from a leap by its
  own steps before.
- **The picture now keeps time with the world** (ledger 2.9). A large
  change takes longer to work out than one picture of the screen
  lasts, so with one tick for each picture drawn, a three-second
  window took eight to ten. Ticks the screen could not draw are now
  passed over. What is drawn is still only what its tick says.
- **Strokes when ticks are skipped.** Where a dot was is worked out
  between the two nearest ticks kept, which is very nearly what asking
  says. Stopped or stepped, it asks.

**What it costs, measured, and not put right.** The valley to the sea,
30,652 dots, 13,125 of them by the river, on a screen that draws 120
pictures a second:

| | |
|---|---|
| at rest | 120 pictures a second; a tick takes 4.7 ms |
| the tap | 99 ms |
| one picture during the change | about 19 ms: 8.4 for the top layer to place two scenes, 3.8 for the change, about 7 for the graphics card to fill the strokes |
| so, during the change | about 50 pictures a second at best; 36 was measured over the first second and a half |

The largest part is the top layer placing two scenes, which by itself
is more than one picture of this screen lasts. That is not in these
layers. IDs cost nothing that could be measured.

**Not done.** The three things in section 10 are as the page says: the
river only; left-over paint goes or comes where it is; which dot goes
to which is by chance.

## 14. Every transition by chance (24 November)

Craig, of the rebuilt page: "Better! But we need to randomize it" "on
each transition" "Is that possible?"

It is. A change's river, and which dot goes to which place, come from
one number ("chance"). Two things were done, a test first for the
river:

- **Every tap takes a new number.** So the same change of page is
  never the same twice. Once taken, the number is that change's:
  stepped back and on again, it is the same change.
- **Another number is another river, and not a little.** By chance
  now: how many areas the paint is gathered into (three to seven) and
  how many parts each has; which way the one stream lies (up to about
  two thirds of a right angle off the straight way from the paint to
  where it goes) and how far to one side it runs; how long it is and
  how far it wanders; where each river joins it, and how each bends.

**Seen in stills (Claude).** The valley to the sea, tapped three
times: three rivers, of 32, 48 and 43 branches, each with its stream
and its branches in other places. All three still run broadly the
same way across, because a stream runs from where the paint is toward
where it is going.

**What stays the same on purpose.** The stream flows one way, toward
where the paint goes. Every dot still goes by its nearest river and
out by the delta nearest its place.

## 15. A bunch of rivers (24 November)

Craig, of a new river at every tap: "it's all going into the middle
... it looks like basically the same thing. It's not really that
random. It should kind of squirrel around any parts at any point of
the page. So, can I see a bunch of paths? Maybe we can play around
with a few."

**Why they all looked alike.** Every river had one stream, through the
middle of where the paint is and where it goes. However its branches
fell, all the paint ran through that one place.

**What a river can now be told** (`rivers.js`; tests first): how many
streams there are, and what course a stream takes.

- **More than one stream**, and the page is shared out among them.
  Each has its own rivers and its own delta. Paint goes by the stream
  that claims it, to a place that stream reaches, and never from one
  stream to another. What a stream cannot place goes or comes where it
  is.
- **A stream's course**: across (as before), wandering (it turns by
  chance at every step), or winding (a long line swinging from side to
  side, lying any way).

**Eight to look at**, each only settings: one stream through the
middle; one lying any way; one wandering; one long winding stream; two
streams; three wandering; two winding; many small rivers.

**Where to see them.** `rivers.html` draws one change of the book
still, once for each kind, side by side: the river, and the ways of
some of the dots. Tapping one opens it moving on the book page. On the
book page each tap takes a kind by chance, unless one is chosen from
the list.

**Seen in the stills (Claude), the valley to the sea.** With one
stream, paint from all over runs to one band. With two or three, the
page is in two or three parts, each with its own knot of ways. With
many small rivers there are six small knots about the page and nothing
runs through the middle. The wandering one has a whorl in it.

**What more streams cost.** More paint is left over, because a part of
the page seldom has as much paint as places: of about 10,100 dots free
to travel, one stream carries 7,981 and many small rivers 6,504. And
the tap is slower: 217 ms with six streams, where it was about 95.

**Added the same hour, on Craig's word.** "I almost want to see one
swirl around the screen ... wind kind of has many different dynamic
patterns ... So one might take a really long path. One might take a
really short path. One might dance a little bit before it makes it to
its journey. Like going on a little fun ride." "Like some swirlies."

A stream may now also **swirl** (it goes round and round a place,
closing in or opening out), or make **a loop** on its way (one whole
turn, and on). And **each stream its own way**: of several streams,
each takes its course by chance and is long or short by chance, from
under half the usual length to nearly twice. Four more in the bunch,
twelve in all: one stream swirling round; two streams each with a
loop; three streams each its own way; five streams each its own way.

**Seen in the stills (Claude).** The swirl is a plain spiral with the
ways wound into it. With five streams each its own way there are two
spirals, a winding line and two short streams on one page.

## 16. Fading on the way (24 November)

Craig, of the twelve rivers: "I love the variations of this. This is
really good." Then: "figure out how we can get the particles to fade
out during transition into almost black and then fade into the color
that they find themselves in. Is that an easy thing to do with our
transition logic?"

**It is, and it is one number.** How much of a dot is seen is a prop
like where it is, and a dot's way already carries props. "shows" says
how much of a travelling dot is seen on its way: at 1, all of it, all
the way; at 0.1, it fades as it sets out, travels almost out of
sight, and comes up as it arrives. Its colour goes from the colour it
had to the colour of its place over the same way, so it goes out in
its old colour and comes up in its new one. A test first.

- Only paint that travels. What is the same in both scenes, and the
  boat, are in full sight throughout.
- This is what Craig asked for on 21 to 23 November (ledger 5.4, 5.5,
  5.8). Section 9 of this page had set it aside; it is back.
- **How quickly it fades is not its own number.** It follows how many
  places a dot's way has: with twenty, about the first tenth of the
  way out and the last tenth in. *(Put right in the clean-up: it is
  "fades" now, section 17.)*

**Measured on the page (Claude).** A change by three streams, "shows"
at 0.1: of the dots between a fifth and four fifths of their time on
the way, the mean seen is 0.08 a quarter of the way through the
window, 0.15 at half, and 0.31 at three quarters, when most of those
still on their way are coming up.

## 17. Cleaned up (24 November)

Craig: "How clean is this?" Then: "Okay, cool. Let's continue. Let's
clean it all up."

**Removed.**

- The earlier attempts: `engine.js`, `transition.js`, `paint.js`,
  `played.js`, `plain.js` in `playground/demos/particle-engine/`, their four
  test files, and the three "engine=" choices on the filming page.
- The sketch of wind as sand: `wind.js`, `wind.html`, its tests.
- Their design pages are kept as the record, each marked at its top
  with what became of it.

**The top layer holds one scene** (`particle-top-layer.md`, section
5). Its own change of scene was built before the transition existed
and nobody called it any more. It is 158 lines where it was 202. Its
tests were rewritten first, 17 of them. On every page of the book, at
five moments each, it answers with the same points as before: 12
million numbers compared, none differ.

**Three things inside the layers, each put right where it began.**

| what was wrong | what it is now |
|---|---|
| How soon paint fades followed how many places its way through the river had, because one list held both | **Each prop has a path of its own.** Where a dot goes is drawn toward "places" places; how much of it is seen, toward "fades" places. "fades" is 20, which is what it was by accident |
| "How long does it last" was remembered by writing on the list it was given, and a change wrote the answer there itself so that it came out exact | It is worked out from the way as it is. **A dot's wait and its length are whole ticks**, as the window is: so the last dot arrives on the last tick exactly |
| A change's dots were given an ID by the line, and then the change wrote its own over them | **A change says which dot a row holds at both its ends**, and the line's rule is: between a dot and itself, it is that dot. One rule, said once |

Tests first for each: 32 for the line, 37 for a change.

**What that changed in the picture, measured (Claude).** Four changes
by four kinds of river, every dot at every tick, before and after: the
same dots go to the same places; no dot is farther than 0.010 from
where it was (the picture is 2.4 wide), which is the whole-tick
timing; its sight differs by 0.02 at most; a dot is "another dot" at
the same ticks. I cannot see whether 0.010 shows. I do not expect it
to.

**Drawing is in one file**, `painter.js`: the strokes' painter, and a
change drawn still (its river and the ways through it). The book page
and the rivers page both use it, each with its own look, unchanged.
How a change is paced, as Craig judged it, is said once (`whole.js`,
"PACES").

**`rivers.js` is in named parts**: a line, gathering into areas, the
five courses a stream may take, and the river. Every river it makes
is the same as before: 192 rivers, 7,601 branches and 23,040 ways
through them, compared.

**The files now.**

| file | lines | what it is |
|---|---|---|
| `particle-engine/held.js` | 158 | what is held: one scene |
| `transition-room/picture.js` | 50 | a scene of it as dots with IDs |
| `transition-room/transition.js` | 147 | the one line, a path, a dot's ID, the one question |
| `transition-room/whole.js` | 198 | a change of scene |
| `transition-room/rivers.js` | 167 | the twelve kinds of river |
| `transition-room/strokes.js` | 46 | the strokes |
| `transition-room/painter.js` | 60 | whoever paints |
| `transition-room/panel.js` | 44 | the ease, to adjust |

**Left as it is, and why.**

- **Strokes when the screen skips ticks.** Where a dot was is worked
  out between the two nearest ticks kept. To ask instead would mean
  working out a second picture in every picture drawn, and the change
  is already too slow. So it stays, and it is said here.
- **Speed during a change.** Not touched, and not made worse: the
  same change by three streams, about 30,000 dots, takes 13.6 ms a
  tick to work out where it took 14.6 before the clean-up (three
  goes of each; the graphics card's part is not in that). Most of it
  is still the top layer placing two scenes. Its own piece of work.
- **A scene's steps on its way** ("follows", the boat coming round
  through the views between) are not played: a picture is where they
  end.
- **Section 10** is still Craig's to settle.

