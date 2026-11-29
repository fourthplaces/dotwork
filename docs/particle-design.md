# The engine, designed whole

**Status: history.** Superseded. What is true of the engine now:
`particle-blueprint.md`.

Second draft, 23 November, by Claude, for Craig to push on.

**Superseded.** It was built in one go
(`playground/demos/particle-engine/engine.js`), and then set aside for two
layers that do not bleed into each other (`particle-top-layer.md`), and
then for named dots (`particle-named-dots.md`), which is what is built
now. `engine.js` and its tests were removed in the clean-up of 24
November; they are in the history before that. This page is kept as
the record.

Craig: "The transitions cannot be designed without taking transitions
into consideration from square one." "Design it from a high altitude,
the algorithms that you hope to build. Do the one shot."

**How this draft was made.** From `docs/particle-ledger.md`, which is
everything Craig has said about the engine, in his words. Every point
there has a place here; section 18 says where. The first draft was
written from memory, covered 25 of 85 points, and is in the history of
this file.

**What it stands on.** The rule book (`docs/engine.md`), the plan
(`docs/particle-plan.md`) and the contracts
(`docs/particle-contracts.md`). Where this draft changes one of them,
section 15 says so.

---

## 1. What it is

A storytelling engine that makes the pictures of a book out of dots of
paint. It is **rule-driven, not a simulation**: a few stated rules,
and what is seen comes out of them. There are no forces. Where every
dot is, at any moment, is worked out from the time.

How it should feel: calm; like paint and wind, not like fluid or
fireworks; digital dots with a slight trail, not an imitation of oil.
It is a painting, not a likeness: a falling leaf may be a line of ink.
A page of a storybook is slow, and a change between pages is quick.
It runs on phones, and it must never be what holds a picture back.

## 2. The words

| Word | What it is |
|---|---|
| **Book** | Scenes in order, as plain data. |
| **Scene** | Who is there, as which picture, where; and the transition it comes by. |
| **Entity** | One of the cast, or one piece of a place: a boat, a hill, a sky. |
| **Painting** | What a picture is made from: an illustration, turned into dots. Never changed once given. |
| **Picture** | One way an entity looks, with how it moves. An entity may have several. |
| **Place** | One spot in a picture that one dot may hold. |
| **Dot** | One particle of paint. It has a colour and nothing else. |
| **Move** | A dot getting from one end to another during a change. Either end may be nothing. |
| **Change** | Going from one scene to the next. |
| **Transition** | How a change looks. The part that varies. |
| **Wind** | A transition in which paint travels in streams. The five Craig chose are winds. |
| **Way** | How paint with no place goes: fade, dust, rise, fall, scatter. |
| **Dab** | What is painted for one dot in one picture. |

(The plan said "asset" and "form". Here they are "painting" and
"picture", which are the plainer words for the same two things.)

## 3. Who owns what

Seven owners. Each hands the next plain facts, and none reaches back.

```
the book  ->  preparing  ->  the scene  ->  the dots  ->  the dabs  ->  the painter
 (data)       (once)        (entities)     (moves)      (one each)
                      the stage: time, taps, the device
```

- **The book** says what there is. It is data.
- **Preparing**, once, makes it ready to play (section 13).
- **The scene** holds the entities: their frames, their pictures,
  their own time.
- **The dots** hold places, and make moves.
- **The dabs** say how each dot looks. Kept as it is (`dabs.js`).
- **The painter** paints the dabs. The graphics card does, every dab
  at once; where it cannot, the browser does. Both are kept as they
  are, and both are given the very same dabs.
- **The stage** owns time and taps. Its clock is kept as it is.

**It is written as plain functions over one state.** Nothing is
remembered anywhere else. Two functions matter:

- `show(state, scene, transition, time)` gives the next state.
- `picture(state, time)` gives every dot: where, how much seen, what
  colour, how big.

So the same moment is the same picture however it was come to, and a
saved moment is that state and nothing more. What is worked out once
and used again (a picture's points, who goes where) is kept by name.

## 4. An entity

- **It has a frame:** where it is, how big, how deep. The scene says where it should be; the engine takes it there
  from wherever it is, on one smooth curve: it sets out at the speed
  it has and arrives at rest, never at one even speed. A scene has a frame too. Frames sit
  inside frames: book, scene, entity, a line in it.
- **It has pictures of itself**, and each picture may move in its own
  way: a gull perched, a gull flying with her wings beating, the boat
  from sixteen sides. A picture's motion may be held still. Facing the
  other way is another picture of it: the same one, mirrored about its
  own middle. So turning round is a becoming (section 7), not a move
  of the frame.
- **Its paint is its own.** It has the same number of dots in every
  picture of itself, at any size, whatever else is in the scene.
- **It carries its paint.** Moved, grown or turned, it lets go of
  nothing. Each dot keeps its place in it. Craig: "something is still
  alive, and so particles shouldn't leave that live entity."
- **It keeps its own time.** Told another pace, it goes on from where
  it is.
- **Two made from one drawing** may be in a scene at once. Who an
  entity is, is its name; what it was drawn from is another matter.

Three relationships, and they are not the same thing:

| | |
|---|---|
| What it inherits settings from | the scene, then the book (section 9) |
| What it stands on, or makes way for | another entity in the scene |
| Whose paint it takes | said by the book, where it says so (section 7) |

- **Standing on** another settles how deep it is: a boat on a river.
  It is in front of the other where it stands, and behind whatever of
  the other is nearer to us. So the river does not hide the boat.
- **Making way** for another moves nothing. Where the other's paint
  is, this one is painted behind it. So hills part for a river: the
  river shows where it runs, and the hill has not moved.

## 5. A picture, and paint at rest

A picture is its places, their colours, and how they move. All of it
is data, and all of its motion is worked out from the entity's own
time. What a picture may say is what a layer says today, kept:

| It may say | So that |
|---|---|
| its painting, or one part of it | its places are where they were painted |
| a line, and a speed | paint runs along it: a river, a wave |
| that each dot runs a short line of its own | a star comes and goes; a leaf falls |
| that a line forks | fireflies each take their own way |
| that it, or a part, swings | a wing, a boat rocking |
| that its strokes slide a little | a still page breathes |
| that it slides sideways | hills and clouds go by |
| that the whole of it travels along a line | a bird crosses the sky, beating its wings |
| that it lies back, is tilted, bulges | it has depth of its own |
| its density | how many, how faint, how closely held |

**Where a dot at rest is:** its place in its picture, moved by the
picture's motion at the entity's own time, then set through the
entity's frame. Then a little roaming about that spot, each dot its
own way, wider for a thinner entity. That roaming is why a still page
is calm and not dead.

**Paint on a line** keeps its place across the stream, runs at the
line's speed in the entity's own measure, and may vary a little from
dot to dot or run to and fro.

**Paint that renews.** A place on a line lives in rounds. In each
round its dot comes, runs, and goes. Where a round begins is said by
the line: at its tail, or at a painted spot taken by chance, so that
the painting keeps its shape and nothing piles up at the start. The
coming and the going are the same ones as at a change of scene
(section 6). So a star twinkling, a leaf falling and a river running
are one rule, and need nothing of their own. They may be layered in
one scene. How many there are is the picture's density: very few
leaves fall at a time.

**Depth is real.** Things stand at depths; farther is smaller and
darker; layers part when the view tilts. How far apart they stand is a
setting. The story does not move the camera: things in the scene move.
A reader may tilt the view to look.

## 6. A dot, and the move

A dot is always doing one of two things: **resting in its place**, or
**making a move**. A move is the only thing that carries paint through
a change. It is one function of the time, and it answers four things:
where the dot is, how much of it is seen, what colour, how big.

**Its two ends.**

- It starts from **what is showing**: where the dot is at that moment,
  which way it is going and how fast, how much of it is seen. Or from
  **nothing**.
- It finishes at **a place** in an entity, which may itself be moving.
  Or at **nothing**.

| From | To | That is |
|---|---|---|
| what is showing | a place | paint that travels |
| what is showing | nothing | paint that goes |
| nothing | a place | paint that comes |

**Its three parts, in order.** Craig: "decay -> find new home."

1. **It decays.** Where it is, still doing what it was doing, it dims:
   from however much of it is showing, down to its level for the way.
2. **It finds its new home.** It travels there by its route, at that
   level.
3. **It comes up.** Once it is in its place, and not before, it comes
   up to full. This is the decay played backward: the same curve, the
   same length.

**Its level for the way** is how much of it is seen while it travels.
| The paint is | Its level |
|---|---|
| shifting inside a living entity | full. It is seen all the way |
| handed on by the book, in sight | full. It is seen all the way |
| travelling to a place, otherwise | what the transition says (answer 4) |
| going to nothing, or coming from nothing | nothing, at that end |

Paint at full has nothing to decay and nothing to come up from. It is
the same function with nothing for it to do, not an exception.

```
the change        |<------------------- one length ------------------->|
one dot's move      waits its turn | decays | finds its new home | comes up
where it is                          here     ~ along its route ~   its place
```

So a move read backward is a move: it comes up where it decayed, and
decays where it came up. Craig: "One function. Mirrored." "If I play
reverse, it should have the same decay as moving forward."

**Dimming is toward the dark of the page**, smoothly, with no step in
it. It is not paint turning see-through over other paint.

**Its route** is the journey function, kept as it is. It says where a
dot is and nothing else. It is one smooth curve, so paint leaves and
arrives on a curve and never at an angle. Craig ran ten tests of a
journey. The first nine are the route's. The tenth is about being
seen, and the decay above is what keeps it.

1. It begins where the dot is.
2. It ends at its place.
3. It sets out the way the dot was going, at the speed it had.
4. A dot that was still sets out from rest.
5. It arrives going as its place is going: at rest beside it, wherever
   its place now is. It never overshoots and comes back.
6. It never doubles back, when its place is ahead of it.
7. The wind never draws it aside by more than two fifths of the way.
8. It is never slower than asked, and at most twice the even pace as
   it sets out and arrives.
9. The same things in give the same thing out.
10. It is seen in full at both ends, and least in the middle. (The
    move's own: it decays, and it comes up. Paint whose level is full
    is seen in full throughout.)

**An end that is nothing** has a spot all the same, so that the route
has somewhere to run. The transition's way says where: right there
(fade), drifted apart (dust), up (rise), down (fall), thrown wide
(scatter). Nothing is seen at that end.

- **Paint that goes** has no home to find, so it drifts to that spot
  as it decays. By fade it does not drift at all. By any other way it
  is seen drifting off: that is what such a way is for. Craig asked
  for them as "other kinds of transitions outward".
- **Paint that comes** does not drift in. It is in its place from the
  start, and comes up there. Craig: "the colors should only fade in
  when they're actually in position. Not as they are transitioning
  in."

**Its colour and size.** It wears the look of what it is leaving until
it is out of sight. If it is seen on its way, it turns colour and size
as it goes. Paint that is let go keeps the size it had: it does not
shrink, and it does not split apart.

So going, coming and travelling are not three animations. They are one
move with different ends.

## 7. A change

At a tap, in this order. If the scene cannot be shown, it is refused
before anything is changed.

**1. Compare** the scene that is showing with the scene that is
wanted, entity by entity, by name and by picture.

| The entity is | So |
|---|---|
| in both, as the same picture | **it stays.** Nothing of it is touched. Only its frame is given somewhere to go. |
| in both, as another picture | **it becomes** that picture, and keeps its paint. |
| only in the new scene | **it comes.** |
| only in the old scene | **it goes**, unless the book says another entity takes its paint. |

**2. Settle who goes where.** How paint is matched to places is the
engine's, the same under every transition: its own colour first, the
nearest first, no place given twice. How much paint is matched at all
is the transition's first answer (section 8). In this order:

- *Inside an entity that becomes another picture:* each dot takes a
  place near its own in the new picture, and shifts to it inside the
  entity. There is one for every dot. This is how an entity turns to
  face the other way, and how the boat is seen from another side.
  Always, under every transition: a living entity keeps its paint.
- *Paint the book hands on by name, in sight:* from a named part or
  colour of one entity to another. The gold of a sail becomes a
  thread. As much as both ends have, the nearest first. It is seen
  all the way, under every transition (its level is full: section 6).
- *Whose paint an entity takes:* the book may say that an entity takes
  the paint of one that is going. (The valley's near tree takes the
  maple's right bough.)
- *Everything else that can:* paint left with no place goes to places
  left with no paint.
- *What is still left* goes to nothing. *Places still empty* are given
  new paint, from nothing.

**3. Write each dot's move**, from what is showing at that moment.

**4. One length.** The scene says how long its change takes: two
seconds today, because a change should be quick. Entities move over
it. Every dot's move is inside it: a dot may wait its turn, and a
short way takes less, but nothing outlasts the length, and every dot
ends in its place or out of sight.

**What goes, goes first.** Paint that only goes decays at its turn.
Paint that only comes waits one decay's length after its own turn, and
then comes up. Paint that travels comes up when it arrives, or with
all the rest at the end if the transition says so. So with nothing
travelling and everything at once, a change is the old scene going
dark and then the new one coming up. With an order that sweeps across
the page, the two overlap: one part is still going while another has
come.
(Craig, of the book today: "it goes to black and then black to
scene." Whether the two should overlap is his to say: section 16.)

**On the way through other pictures.** A scene may say an entity comes
to its picture by way of others: the boat rounding a bend. They are
spaced evenly through the one length, and each is a becoming.

**A beat inside a scene** is a change like any other, in which nearly
everything stays: the gull lifts her wings; the leaves begin to fall.

**A tap part-way.** Nothing special. Step 3 already starts from what
is showing, so a dot in the middle of a move sets out from there, the
way it is going. Nothing jumps, and there is no rule for going back
the way it came. (The plan left "turn back, or go on" for Craig. The
contract, and the old engine's tests, say go on. Section 16.)

**An example, the maple to the valley.** The gull stays, moves, and
becomes another picture of herself: her dots shift. The maple's boughs
go, and the book says the valley's trees and mountain take their
paint: under a transition where paint travels, it travels there. The
river comes.

## 8. A transition

Craig: "This to me feels like it's a function of a transition ... 30
different transitions ... It's not a matter of either or." And: "The
animation from one scene to the next has some specific rules, but how
things animate in and out of it feels like it could be variable."

A transition is a row of data with a name. A scene names the one it
comes by.

**What a transition says.** Five answers. `winds.js` already holds
the streams, who sets out first, how much is seen on the way, and the
ways. How much paint travels, and coming up together, are new.

| | It says | For example |
|---|---|---|
| 1 | **How much paint travels**: none; only what the book says an entity takes; or everything that can | none: the old scene goes dark and the new comes up |
| 2 | **The streams** it travels in: their shape, how far apart, how much chance in which one a dot joins, how closely it keeps to it | long wandering lines; rings about a point; two eddies; one line |
| 3 | **Who sets out first**, and how much of the change that takes; and whether paint comes up as it arrives, or all together at the end | the bottom of the page first; opening out from a point; all at once. Together at the end: "that way all the colors kind of come in at the same time" |
| 4 | **How much of it is seen on its way** | not at all; faintly, as shadowy wind; plainly |
| 5 | **How paint with no place goes** | fade, dust, rise, fall, scatter |

**Each of the five winds is a transition, kept as it is**: Ribbons,
Rising, Swirl, Two eddies, One stroke. So are the two looks Craig was
shown: the same wind, with answer 4 at "not at all" and at "plainly".
A thirtieth transition is a thirtieth row.

**Paint travels in streams, not each dot alone.** A journey leans in
to the stream nearest its middle, by a little chance. So paint near
other paint runs as one stroke, like a river parting into streams.

**Nothing limits how far paint may travel.** Craig: "It's slightly
jarring to see particles fly across the screen ... a particle can only
go so far." What jarred was seeing it, and that is answer 4. The rule
book tried shortening the flights themselves and found it did not
help: what the next scene needs is somewhere else than what the last
one had.

**What no transition can change.** These are the engine's.

1. A change has one length and one decay, and every dot ends in its
   place or out of sight.
2. What is the same in both scenes is not touched.
3. How paint is matched to places. A living entity keeps its paint.
4. A stroke keeps the heading it had. A travelling dot is on its
   route. It never overshoots, and never doubles back when its place
   is ahead of it.
5. Nothing a reader sees changes at a stroke: where a dot is, how much
   of it is seen, its colour, its strength, its size.
6. Paint comes up only once it is in its place, not on the way in.
7. It dims toward the dark of the page, and comes back.
8. A tap part-way goes on from what is showing.
9. Every dot is one entity's. No place is given twice.
10. Read backward, a move is a move: the same decay.

## 9. What can be said, and by whom

A holder says something, and it is true of everything it holds unless
something inside says its own. Holders: the book, a scene, an entity
as the story made it, that entity in this scene, a line in it.

| Said | Passes down as |
|---|---|
| **length**: how long a change takes | the scene's. One for the whole change. Plain seconds |
| **decay**: how long paint takes to dim, and to come up | the scene's. One for the whole change. Three tenths of a second today |
| **transition** | the scene's. One for the whole change |
| **pace**: how fast paint runs and things swing | multiplies down. Each entity keeps its own count of time, so a change of pace makes nothing jump |
| **brush**: how long a moving dot is drawn out | multiplies down, to a single line. A river with long strokes beside hills with short ones |
| **size**: how big the entity is | frames combine |
| **dot size**: how big its dots are drawn | multiplies down |
| **density**: how present it is | the entity's own |
| **quality**: the share of paint a device draws | the device's. A steady share: turning it shuffles nothing |

**What makes an entity look like itself is said on the entity** (its
brush, its dot size, its density) and goes with it from scene to
scene. Craig: "I would need to be careful about ... the dot size being
explicit ... because that would also carry over." **What gives
a scene its feel is said on the scene** (pace, transition, length,
decay). The pace settled for a storybook is slow, and is kept.

When what an entity inherits changes from one scene to the next, it
goes there over the change, not at the tap.

Every "how much" is one named setting in one list. A name there is no
setting of is refused.

## 10. How much paint

- An entity's count is its density and its own size. Not the size it
  is shown at, and not what else is in the scene.
- A change holds the paint of both scenes for a while. Paint that
  travels is counted once. Paint that goes and paint that comes may be
  on the page together, where their turns overlap, so both are
  counted. So how much a change asks for depends on its
  transition. A tap part-way may add the paint of a third scene, and
  that is counted too.
- What a device can draw is a stated limit. Preparing works out what
  every change in the book asks for, and a book that does not fit is
  refused there, by the scene that asks too much.
- A small picture draws a steady share of every entity's paint, and
  its dabs are smaller by the same share as the picture, so a phone
  shows the same picture, smaller.

## 11. The picture

Kept as it is: `dabs.js` decides how every dot looks, once, and both
painters are given the same dabs. Painting changes nothing in the
engine.

- **A stroke** is where a dot was over the last moment: how fast it is
  going, times how much it drags. Its brush lengthens the drag. A dot
  at rest is a dot.
- **A stroke bends** along the path the dot really took.
- **It comes only of a dot's own motion**: running on its line, or
  making a move. An entity moved whole is not smeared.
- A dot drawn out is fainter, not thinner. There is no blur and no
  shadow behind it. A glow is a setting of the drawing; Craig asked
  for a very slight one and then set it to nothing, where it stays.
- Farther is smaller and darker. What is painted behind what is its
  own number, and changing it moves nothing.

## 12. Time, and the same again

- The picture keeps time with the world. The clock is kept as it is.
- The same book, played the same way, is the same every time. Chance
  comes from names and numbers, never from a running source.
- Read at one moment, the picture is the same however many pictures
  were made on the way.
- A saved moment, put back, goes on exactly the same.

## 13. Preparing, and what it costs

Once, before the first scene:

1. Every picture is made from its painting, in one palette for the
   whole book. The same thing said twice is the same thing, made once.
   A doodle, its reading, the painting made from it and the picture
   made from that are kept apart, each naming what it was made from,
   so that changing a doodle remakes only what depends on it. Dots are
   always made from a painting, never straight from a doodle.
2. Every entity's count is settled.
3. Standing on, and making way, are worked out between the entities of
   each scene.
4. Who goes where is worked out for each turn of the page, ahead of
   the tap.
5. What each change asks of the device is counted, and what is wrong
   is said by its line in the book.

**The cost to be straight about.** In the old engine, settling who
goes where was about seven tenths of what a tap cost. Here it is done
ahead for the book's own order. A tap part-way through a change still
has to settle it on the spot. None of this is measured.

**Each picture** works out every dot once. In the deleted proof that
was 6 thousandths of a second for 25,000 dots on this machine. Not
measured for this design, and not on a phone.

## 14. What is given up, knowingly

Each because everything a dot does is worked out from the time.

- **A pull that grows the longer a dot heads for its place.** A dot is
  on its route.
- **A dot following its place and trailing behind.** It lags by a set
  amount instead. How soft that looks is to be judged.
- **Dust as a push left to coast.** It is the same path, worked out.
- **Each dot picking its own place as it goes.** Who goes where is
  settled at the change.
- **One entity fading or moving more slowly than the rest of a
  change.** One length, one decay and one transition for a change.
- **A scene changing an entity's density.** It is the entity's own. (A
  denser sky is another picture of the sky.)

Not taken on. These are the rule book's own list (`engine.md`), not
new: an entity that splits in two, or two that become one; one entity
in two places; an entity carried about by another's motion, as a gull
on a mast (standing on another, for depth, is in: section 4); a
picture that follows the heading by itself. And an entity that leaves
and comes back does so with new paint of the same count, which cannot
be told apart.

## 15. Where this changes what was written before

| Was | Now | Why |
|---|---|---|
| "Go and come" as a rule (plan, decision 10) | One answer a transition may give | Craig: "It's not a matter of either or." This was Claude's reading; put to him in those words, he said: "Yes, write it" |
| Nothing travels unseen (plan 8.3) | How much is seen is the transition's | the same |
| A wind is only for paint handed on by name | A wind is a transition, for whatever travels | "Winds are essential" |
| Ways and winds as one new list (first draft) | Two answers of one transition, both kept | the plan keeps both |
| "Thing" | "Entity" | Craig, 22 November |
| A change's length slows with the scene's pace (plan) | Plain seconds | Claude's reading of: "the transitions moving faster would be great, and then ... when we're on a page ... they're actually quite slow" |
| Paint dims as it sets out (the old engine) | It dims where it is, then sets out | so that a move read backward is a move. Claude's reading of "decay -> find new home" and "One function. Mirrored." To be judged by eye |
| Paint handed on: one kind (plan) | Two: whose paint an entity takes, which goes by the transition; and paint handed on in sight from a named part or colour | Claude's reading. The book already says the first ("takes"). The second is Craig's gold of a sail: "#1 should be explicit. I'm assuming there's no decay then?" |
| A way is played forward to go and backward to come (plan) | A way is for paint that goes. Paint that comes, comes up in its place | Craig: "the colors should only fade in when they're actually in position" |
| A travelling dot is seen by how near its place it is (rule book, "sight") | One level for the way, and the decay at each end | the settled settings already had it so: "a journey has its own fade" |
| A limit on how far paint may travel (Craig: "a particle can only go so far") | Not taken: section 8 says why | the rule book's own trial |
| An entity changing picture: three ways to be seen (plan) | Its dots shift, always | Craig: "particles shouldn't leave that live entity"; of the turn by shifting: "Yes" |
| A stroke's length whatever its speed (contract H3) | Speed times drag | Craig: "a function of drag and velocity" |
| A way is given, and asked three things (contract H5) | Section 8 | written for the deleted engine |
| Standing on, making way, in-between pictures and renewal given up (first draft) | All kept | nobody gave them up |

## 16. What is still Craig's to say

The first three are about how a change is put together, and the build
takes the answer given here unless he says otherwise. The rest are
settings, to be judged by eye once there is something to look at.

1. **A tap part-way through a change.** Here: it goes on from what is
   showing (section 7). The plan left "turn back, or go on" to him.
2. **Old paint and new paint.** Here: what goes, goes first, and what
   comes, comes after (section 7). The plan left "at once, or one
   after the other" to him.
3. **Dimming before setting out.** Here: paint dims where it is, then
   travels (section 6). Today it dims as it sets out.
4. **Which transition the book uses by default**, and how dim paint is
   on its way under each wind. Here: as today, the winds the book
   names, with paint wholly unseen on its way.
5. **Pace: one knob, or two.** Here: two, as today, one for what runs
   and one for what swings.
6. **When paint is taken from an entity that stays** (the sail's
   gold), whether it fills again. Here: the story says, each time; if
   it does not, the place stays bare.
7. **How many dots a phone gets.** Here: fewer, a steady share
   (section 10). He has said fewer, and he has said more.

## 17. How it is built and checked

- **In one go**, from this page, beside the old engine, which goes on
  playing the book until this one is judged better.
- **The tests come first**, written from the contracts and the ledger,
  asking from outside what must be true.
- **Kept, not written again:** the dabs and both painters; the clock;
  how a painting becomes points; the journey's route; the winds; the
  book's format; every number settled by eye.
- **It is done when** the twelve-page book plays in it, each of the
  five winds can be seen, and Craig has looked at it beside the old
  one. Claude can measure. The look is his to judge.

## 18. Where each point of the ledger is

By the ledger's numbers. Every point of sections 1 to 8 is here.

| Ledger | Here |
|---|---|
| 1.1, 1.2, 1.4, 1.5, 1.6, 1.7 what it is and how it feels | 1 |
| 1.3 knobs are part of it; build on what there is | 9, 17 |
| 1.8, 1.9 phones; never in the way | 1, 10, 13 |
| 1.10, 1.11 simple rules; transitions from square one | 8, 14 |
| 2.1 the layers | 3 |
| 2.2 plain functions, no hidden state | 3, 12 |
| 2.3 scenes and entities both have frames | 4 |
| 2.4 the small language | 2 |
| 2.5 inheriting | 9 |
| 2.6 three relationships | 4 |
| 2.7 what is kept | 3, 6, 8, 11, 17 |
| 2.8, 2.9 worked out from the time; the clock | 3, 12 |
| 2.10 preparing | 13 |
| 2.11 the painters | 3, 11 |
| 3.1 "entity" | 2 |
| 3.2 it carries its paint | 4, 7 |
| 3.3, 3.4 pictures with their own motion | 4, 5 |
| 3.5 turning by shifting | 4, 7 |
| 3.6 many sides, and in-between pictures | 4, 7 |
| 3.7 it moves smoothly | 4 |
| 3.8 the same paint from every side | 4, 10 |
| 3.9 paint let go | 6, 8 (answer 5) |
| 3.10 standing on, making way | 4, 11, 13 |
| 3.11 two from one drawing | 4 |
| 4.1, 4.2 layers and depth | 5, 11 |
| 4.3, 4.4, 4.5 lines | 5 |
| 4.6 paint that renews | 5 |
| 4.7, 4.8, 4.9, 4.10, 4.11 strokes | 11 |
| 4.12 effects come out of the rules | 5 |
| 4.13, 4.14 pace and brush | 9, 11 |
| 4.15 the same dot stays the same dot | 7, 8 (rule 2) |
| 4.16 a still page is calm | 5 |
| 5.1, 5.3 paint moves like wind, in streams | 6, 8 |
| 5.2, 5.6 how much is seen on the way | 8 (answer 4) |
| 5.4 it dims toward the dark of the page, smoothly | 6, 8 (rules 5, 7) |
| 5.5, 5.8 quick out, into place, then light | 6, 7 |
| 5.7 colour only once in place | 6, 8 (rule 6) |
| 5.9 decay | 6, 9 |
| 5.10 strokes come in on a curve | 6, 11 |
| 6.1 what is the same is not touched | 7, 8 (rule 2) |
| 6.2, 6.3, 6.4 heading kept; the journey's promises | 6, 8 (rule 4) |
| 6.5 a move has two ends | 6 |
| 6.6 decay, then finding a new home | 6, 7 |
| 6.7 one function, mirrored | 6, 8 (rule 10) |
| 6.8 one length | 7 |
| 6.9 no rule for retracing | 7 (a tap part-way) |
| 6.10 paint handed on | 7; and 16 for filling again |
| 6.11 the look it wears; nothing at a stroke | 6, 8 (rule 5) |
| 6.12, 6.13 go and come; winds essential | 8, 15 |
| 6.14 the rules are fixed, the look varies | 8 |
| 6.15 a tap part-way | 7, 16 |
| 7.1 to 7.8 winds and transitions | 8 |
| 8.1, 8.2 counts; the device's limit | 10, 13 |
| 8.3 phones | 10, 16 |

And of the ledger's later sections: what only Craig can settle (9) is
section 16 here; how Claude is to work (10) is section 17; the book
and what comes after (11) is the book as data (2, 7), beats (7), and
doodles, readings and paintings kept apart (13).
