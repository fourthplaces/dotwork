# The transition, whole

**Status: history.** A design that was built. What is true of the
engine now: `particle-blueprint.md`.

24 November. A draft by Claude for Craig to push on. One page.
**Sections 1 and 2 are built and judged. The rest is built (section 11)
and not yet judged.**

**Carried on in `particle-named-dots.md`**, which is the page for what
is built now. Still true here and still built: the one line (1, 2),
the path (5), one window (6). Not kept: which dot goes to which (4,
now by chance), the well (12), and the first river (13). The ledger
points at this page by section, so it stays as it is.

Craig: "if we're going to be slicing this up, I think we're going to
be missing the mark ... we have been slicing this up quite a bit, and
by doing so, we've been missing the marks." So this is everything a
transition has to say, on one page, to be built in one go.

---

## 1. The one line (built)

A dot is its props: where it is (x, y, z), its colour, its size, how
much of it is seen. A transition takes an A dot to a B dot:

```
value at this tick  =  mix( A at this tick, B at this tick, ease( tick / ticks ) )
```

Every prop goes through it. Craig: "X, Y, Z, Color are all transition
props."

## 2. Settled in the clean room

| | Craig |
|---|---|
| An ease is four numbers, to adjust | "easing works. Great." |
| Either end may be moving | "A B that moves" |
| At a tap, what is being left goes on moving | "Go on moving" |
| A tap part-way sets out from the transition still going | follows from the line |
| One tick back is a smaller number | follows from the line |

## 3. Everything a transition says

Six things. The first three are section 2. The last three are what is
left, and they are one design, not three: which dot goes where decides
how long the paths are, and the path decides who should set out first.

| | How it is said |
|---|---|
| 1. Its two ends | what was held, going on; what is held now |
| 2. Its ease | four numbers |
| 3. How many ticks | one number. Every dot takes the same (ledger 6.8) |
| 4. **Which dot goes to which** | a list, made before the first tick |
| 5. **The path** | a third dot for each dot: where it passes near |
| 6. **Who sets out first** | a wait for each dot |

**The line does not grow for any of them.**

## 4. Which dot goes to which

Worked out once, before the first tick. What comes out is the two ends
with the same rows, so that row 7 of A goes to row 7 of B.

| A dot that | Its A dot | Its B dot |
|---|---|---|
| is in both pictures | itself | itself. Mixing a thing with itself is that thing: it is not touched (ledger 6.1, 4.15) |
| becomes another | itself | the other |
| only goes | itself | itself, not seen |
| only comes | itself, not seen | itself |

Different numbers of dots need no rule: the ones left over go, or come.

Who becomes whom is the transition's to say: none ("go and come"),
only where the book hands paint on by name (ledger 6.10), or all that
can, nearest first so that no dot crosses the whole screen (5.2).

## 5. The path

Each dot is given a third dot, V: a place it passes near, with a look
of its own. The path is the one line used on itself:

```
on its way out   =  mix( A, V, share )
on its way in    =  mix( V, B, share )
where it is      =  mix( on its way out, on its way in, share )
```

That is a curve from A to B, drawn toward V. Checked: it is the usual
curve through a third point, to within a millionth. **No new code.**

**A wind is what gives each dot its V.** Its lines are where paint
gathers. Dots near each other pick the same line, so their V dots are
close together on it: they come together like a trunk, and part to
their own places like branches (ledger 5.3). The five winds are kept,
as data: where the lines are, how far apart, how much chance in the
pick.

**V has every prop**, so it also says the look on the way: fainter,
nearer the ground's colour, smaller (ledger 5.4, 6.11).

## 6. Who sets out first

A wait for each dot, in ticks: all at once, by where they are, by
line, or by chance (ledger 5.6).

## 7. What it keeps without a rule

From the ten promises of a journey (ledger 6.3) and the rules of a
change (section 6 of the ledger):

- It begins where the dot is and ends at its place.
- It sets out the way the dot was going, and arrives the way its place
  is going, when its ease is flat at both ends.
- The same in gives the same out. Forward and back are the same curve
  (6.7).
- It does not overshoot, with the handles in their box and V between
  the ends (6.4).
- What is the same is not touched (6.1).

**What it does not keep by itself.** "A particle can only go so far"
(5.2) is the pairing's to keep. A top speed is not kept at all: every
dot arrives on the last tick, so a far dot goes faster.

## 8. One transition is a row of data

```
{ who becomes whom,  which wind,  ease,  ticks,  who sets out first }
```

Thirty of them are thirty rows (ledger 7.8). Any rendering made from
dots can show any of them.

## 9. What I am least sure of

1. **How much is seen on the way.** You asked for paint to fade out
   fast, travel faint, and come up only once it is in place (ledger
   5.5, 5.7, 5.8). With one ease for every prop, "seen" rises and
   falls in step with the place. It may need an ease of its own. That
   would be an ease for each prop, which tweening engines also have.
2. **Whether a curve toward a line reads as a stream.** I can check
   that dots bunch; only you can say whether it looks like wind.
3. **What "nearest first" costs** for tens of thousands of dots. To be
   measured before it is promised.

## 10. How it is built and judged

- One build, tests first, in the clean room.
- Judged on two real pictures from the book, taken from the top layer
  and shown as plain dots. A disc and a ring cannot show pairing or
  streams.
- The old transition layer and its caller are not used and not mended.

## 11. Built (24 November), and what building it showed

Craig: "Yes, build it." In `playground/demos/transition-room/`:
`transition.js` (the one line, and the path), `whole.js` (a change:
which dot goes to which, what each is drawn toward, who sets out
first), `picture.js` (a scene of the book as a picture of dots),
`book.html` (the page). Tests, written first: `room.test.mjs` (23) and
`whole.test.mjs` (28).

**What building it showed.**

- **A dot is the point it was at the tap.** A place on a line holds one
  point after another. The first build took a place for a dot, so when
  a place began its round again mid-change, its dot flew to the head
  of the line: on the valley to the sea, 1,106 such flights. It is the
  galaxy's fault again ("a lot of colors are shooting"), and the top
  layer's own promise answers it: a point that ends is another dot.
  Now a travelling dot whose point ends is over; what is seen from
  then is new paint coming, on its B dot. Nothing is born in the
  picture being left. After: no flights. On the valley to the sea, 391
  of 8,457 travelling dots are cut short this way.
- **The path is said as how far aside of the straight way a dot is
  drawn**, once as it joins its line and once as it leaves it. So the
  path moves with its ends. A test holds that this is the one line
  used on itself, to a ten-thousandth.
- **"Seen in the middle" may be less than nothing.** Then a dot is out
  of sight for a stretch and comes up as it nears its place. That
  answers part of section 9.1 without an ease for each prop. An ease
  for each prop is not built.
- **Each picture has a top layer of its own.** The top layer's own
  change of scene is not used. So an entity going from one place to
  another (the boat) now goes by the transition: a straight way, by
  the ease. It no longer goes by the top layer's own glide.
- **An entity in another picture of itself** is paired place for place
  by number when a look shows it is the same painting somewhere else;
  otherwise each dot takes the nearest place inside her.

**Measured (Claude), in the preview pane, 30,652 dots, a screen that
draws 120 pictures a second.**

| | |
|---|---|
| at rest | 120 pictures a second; a tick takes 5 ms to work out |
| during a change (four pages in a row) | 87, 93, 115, 120 pictures a second |
| the tap itself | 16 to 37 ms |
| a tap part-way (small pictures) | 120 pictures a second |
| dots that became another, valley to sea | 8,457 of 30,952; mean way 0.36, none over 0.9 |

**Why a change is slower.** The top layer takes about 4.5 ms to say
where a picture's 30,000 dots are. At rest one picture is asked about;
in a change, two; in a tap part-way, three. With one tick for each
picture drawn, a change that draws 90 pictures a second takes a third
longer than one that draws 120. Nothing in the transition is the cost:
its own work is about 1.5 ms.

**Chosen by Claude for the page, and Craig's to change:** a travelling
dot is seen 0.3 in the middle of its way; a dot may go 0.9 to become
another; a change is 240 ticks (two seconds on this screen).

**Not built.** An ease for each prop. Strokes: every dot is a plain
dot. The ways of going (rise, fall, scatter) and "new paint comes
late" can be said, and are tested, but no transition on the page uses
them.

## 12. A line as a well (24 November)

Craig, of the whole on the book: "it needs to follow a windy path ...
it looks a little unnatural." And of the galaxy: "it kind of folds
into a center; it doesn't follow sort of like a windy path. There's
something a little bit off about how the dots gravitate towards these
lines ... picking dots that are closest to a specific line and then
moving it towards there. Like a gravitational well. Is that easy to do
with our system?"

**It is.** It changes only what a wind hands each dot (section 5). The
one line, the pairing and the waits are as they were.

| | As it was ("toward") | As a well ("onto") |
|---|---|---|
| which line a dot takes | the one nearest the middle of its way, or one beside it by chance | the one nearest the dot itself |
| how it is drawn | toward the line, at two places on its way | onto the line, at six places: it falls onto it, runs with it, and leaves it for its place |
| how far aside it may go | two fifths of its way | as far as its way is long (a number: "aside") |
| how hard the line pulls | the wind's own number | a number: "pull" |

**The path is the same thing with more numbers.** It was the line used
on itself through two dots. It is now through as many as are asked
for. A test holds that it is still the line on the line, over and over.

**Measured before (Claude).** Most moving dots went dead straight. Dots
a wind carried were drawn 0.02 to 0.07 aside (the picture is 2.4
wide), on paths 1.07 to 1.25 times the straight way. The old engine's
own journey gave the same path for the same 10,489 pairs of dots: 0.033
aside, 1.09 times. So one dot's path was never very windy in either.

**Why the galaxy folds in.** Its paint is paired the nearest first, so
it comes from all round, each dot straight in toward its place; and
the eddies only nudged it.

**Measured after, travelling dots, "aside" 1 and the wind's own
pull.**

| | Half are drawn aside under | Path, against the straight way |
|---|---|---|
| the tree to the valley | 0.041 (was 0.021) | 1.33 times (was 1.13) |
| the valley to the sea | 0.062 (was 0.038) | 1.16 times (was 1.07) |
| the sea to the night sky (the galaxy) | 0.147 (was 0.067) | 2.14 times (was 1.25) |
| the night sky to the tree | 0.102 (was 0.049) | 1.20 times (was 1.07) |

**Not changed.** Which dot goes to which is still the nearest first.
A thing that only moves (the boat) still goes straight. A wind's
smallest ring is still almost a point: paint close to an eddy's
middle is drawn into it.

**On the page.** Bottom right: "onto the nearest, as a well" or
"toward one, as it was", and two sliders, a line's pull and how far
aside. They take effect at the next tap.

## 13. A river (24 November)

Craig, of the well: "No, still off." Then, of the paths drawn still:
"That's the strange path I was talking about. It needs to be less from
the center. Fewer lines." "1 define paths, 2 pick nearest dots to path
and 'claim' them, 3 animate." "Why is it still so uniform?" "It should
be random, right?" "There's so many lines." "They should spider out,
almost kind of like rivers and deltas. Make it like that." "Rivers and
deltas. Like a tree, fat trunk over to thinner branches. Big stream,
big river to small rivers."

He also asked: "I suspect that the calculation for finding the dots
transition is a calculation within the transition function, correct?"
**No.** Which dot goes to which, and what each is drawn toward, is
worked out once, at the tap (`whole.js`). The transition function,
at every tick, only mixes each dot between its two ends. So all of
this section is new data for the tap. The one line is untouched.

**What was wrong, seen in the still drawing.** With each dot taking
the nearest free dot, the ways pointed in every direction; bending
them onto rings made hooks and crossings. Neighbours did not travel
alongside each other.

**His three steps, as built.**

1. **Define paths.** A river (`rivers.js`): one trunk across the
   picture, five big branches off it to one side and the other, and
   two or three smaller branches off each. It is made by chance, from
   one number, so each change of page has a river of its own, and the
   same one every time.
2. **Claim.** A dot is claimed by the branch nearest it, in both
   pictures. Each big branch with all that grows from it is a
   district. A dot becomes a dot of the next district along the trunk.
3. **Animate.** A dot's way runs through the river: down its branch
   to where the two ways meet, and out again to its place. It is the
   one line used on itself through twenty places on that way.

Nothing draws the trunk fat. It is fat because that is where the most
ways run together.

**Also built on the way, and kept as choices:** a wind given as a few
paths said one by one (three streams, one sweep, up and over); and a
dot becoming a dot of its own line, carried along it by a number.

**Seen in the still drawing (Claude).** For the sea to the night sky:
a thick band along the trunk, big branches leaving it and splitting
into thinner ones, and single ways fanning from the branch ends to the
dots. Whether it moves like a river is Craig's to judge.

**What it costs.** The tap takes longer, because every travelling dot
is given a way through the river: see the studio record for the
numbers.

**Chosen by Claude, and Craig's to change:** five big branches; two or
three smaller on each; how far the trunk wanders; that paint goes one
district along; twenty places on a way; that every travelling dot goes
all the way onto the river (pull 1).

