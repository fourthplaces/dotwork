# The top layer: what is held

**Status: history.** A design that was built. What is true of the
engine now: `particle-blueprint.md`.

24 November. A draft by Claude for Craig to push on. One page.
**Built (section 7a), and judged by Craig as plain dots: "Yes, it
reads." Since the clean-up of 24 November it holds one scene only
(section 5).**

Craig: "that top layer only cares about the lines, the moving lines,
the flows of these lines. Sprites, entities, shapes, what's held. And
then underneath that, it can be anything we want." "Figure out what
that top layer looks like first ... anchor that in ... This way
they're not bleeding into each other."

---

## 1. What it is, in one sentence

Given a scene and a moment, it answers one
question: **what points are held right now, and where is each one?**

It is a pure function. Ask it about the same moment twice, or a year
apart, and the answer is the same. It draws nothing.

## 2. What it answers with

A list of points. For each point, four things and no more:

| | |
|---|---|
| **its name** | whose it is, and which point of theirs: the entity, the picture, the place, and the round if it runs in rounds |
| **where it is** | across, down, and how deep, in the scene's own space |
| **its colour** | one of the book's palette |
| **its look** | how big and how strong its entity says its paint is; and how far behind another's paint it is painted |
| **how long it has been, and how long it has left** | two facts, in the count of time it is asked in; "always" for a point that does not run in rounds. Added 24 November (`particle-coming-and-going.md`, sections 3 and 11). Facts about holding, not about being seen |

**A name lasts exactly as long as it is the same point.** That is the
whole promise to the layer underneath. While a name is in the answer,
its point moves without a break. When the name is gone, the point is
gone. A point never leaps: what would be a leap is one name ending and
another beginning.

## 3. What it knows

- **Entities.** Each has a name and a frame: where it is, how big, how
  deep.
- **Pictures.** One way an entity looks: its places, their colours,
  and how they move. Facing the other way is another picture.
- **Lines.** Paint runs along a line at the line's speed, keeping its
  place across the stream, at an even speed however the line winds.
- **Rounds.** A place on a line holds one point after another. Each
  runs for its round, then ends: at the end of its run, or the end of
  its line, whichever is first. The next begins where the line says.
  A new round is a new name.
- **What else moves:** a part that swings; a layer that slides by;
  strokes that slide a little; a whole picture that travels a line.
- **Pace.** Its own count of time for what runs, and for what swings.
  Told another pace, everything goes on from where it is.
- **Between entities:** one standing on another (which settles its
  depth), and one making way for another (which settles what it is
  painted behind, and moves nothing).
- **How many points** an entity has: its density and its own size, and
  the share a device draws.

## 4. What it does not know

None of these words appear in it:

- fading, decay, coming up, how much of anything is seen
- winds, ways, transitions
- who goes where at a change
- strokes, dabs, trails
- a dot resting off its spot, or roaming about it

Those are all the layer underneath. If the top layer ever needs one of
them to give its answer, the cut is in the wrong place.

## 5. One scene, and nothing about a change

It is told one scene, once, and holds it for all of its time. Told a
second, it refuses. Each scene has a top layer of its own.

Getting from one scene to another is not here. It is the transition's
(`particle-named-dots.md`, sections 3 and 6): what is the same in both
scenes is not touched, an entity in another picture of itself keeps
its dots, and the rest goes by the river. What a scene says about a
change (how long it takes, what follows it) is not read up here.

**What this section said until 24 November.** That a change was
"almost nothing" up here: an entity in both scenes kept its names and
glided; one in both as another picture held the new picture's points;
one only in the old was no longer held. That was built, and then the
transition took all of it, so nobody called it. It was taken out in
the clean-up, with "since when" (section 7, point 3) and the room kept
for a layer underneath. On every page of the book, at five moments
each, the points it answers with are the same as before, number for
number (12 million compared).

## 6. How it is checked, by itself

**By tests**, asking from outside: the same moment gives the same
answer; no two points share a name; no named point ever leaps; an
entity has the same names and the same places inside it wherever its
scene has it; an entity has as many points whatever is with it; it
holds one scene, and reads nothing a scene says about a change.

**By eye**, with a viewer that is dumb on purpose: every held point
drawn as a plain dot of its colour. Nothing fades and nothing travels;
things pop in and pop out. If the top layer is right, that already
reads as the book, stiffly: the river runs, the boat rocks, the hills
go by, the galaxy turns without shooting.

## 7. Three things I am not sure of

1. **The glide is up here**, with its length. That means "how long a
   change takes" is read by both layers: this one for entities moving,
   the one underneath for whatever it does. I think that is right. It
   is the only thing they share. *(No longer: the glide is the
   transition's, section 5. Nothing is shared.)*
2. **Roaming is underneath.** A dot resting a little off its spot and
   wandering is paint being restless, not a place moving. So the dumb
   viewer will look stiller than the book.
3. **"Since when" may not be needed.** The layer underneath could work
   it out by watching names come and go. I have put it in because it
   costs nothing up here and saves guessing down there. *(It was not
   needed: a dot's ID says it. Taken out, section 5.)* *(And back the same day in another form, how long a point has been and how long it has left: fading a dot in and out needs the one, and sending a dot on a journey only if it will last needs the other. Section 2.)*

## 7a. Built (24 November), and what building it showed

Craig: "Yes, build it." It is `playground/demos/particle-engine/held.js`,
with its tests (`packages/particle-game/test/held.test.mjs`, written
first: 17 now). The plain viewer (`plain.js`) went in the clean-up;
`playground/demos/transition-room/book.html` shows the top layer now.

- **A line has to be measured for each painted spot by itself.**
  Measured along one spot for all, the others leapt wherever that one
  stood still. Found by the test "no named point ever leaps", on the
  river.
- **A round that ends early leaves its place holding nothing** until
  the next round begins. (The old engine begins the next at once.) So
  the galaxy holds about 50 fewer points of 7,600 at any moment.
- **The plain viewer is the kept painters**, given every held point as
  a dot in full sight, at rest. It decides nothing.

## 8. What happened to what was built

`engine.js`, built on 23 and 24 November, mixed the two layers. It was
left untouched until this page was agreed, and removed in the clean-up
of 24 November. It is in the history before that.
