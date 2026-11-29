# The particle engine: behaviours

> **Superseded.** This describes the engine as it was designed before the evening of 20 November 2026. What was built is different: see [engine.md](engine.md), the rules of the game. Kept for the record.

> **Out of date (20 Nov, late).** Written before the third review and
> before atoms, molecules and the ether. Many scenarios still hold in
> spirit (the same scene again changes nothing; any order; pages fresh),
> but those about waking, sleeping, nearest-first, pairing by kind and
> traits need redoing against [engine.md](engine.md).

The place where the engine's behaviour is written down as scenarios that
can be checked. Each one says what is set up, what is done, and what must
be seen. They define how particles relate to things and to one another,
and they are what the engine will be built against and tested with.

Nothing here is built. Design: [engine.md](engine.md) for the engine,
[particle-studio.md](particle-studio.md) for the studio. Scenarios marked
"(The studio)" are the studio's, not the engine's.

A scenario is added whenever a conversation settles how something should
behave. A scenario that the design cannot meet without a special case is a
finding about the design, not about the scenario.

How to read one:

> **Given** what is showing. **When** something is done. **Then** what
> must be true.

"Counts" means the engine's own report of how many particles each thing
has. Where a scenario says "visibly", a person or a picture comparison
judges it; everything else can be checked from counts and positions.

---

## A. Particles are actors

How a particle relates to the thing it belongs to.

**A.1 A particle has no kind.**
Given a scene with a stream. When a scene with only wind is shown. Then
the particles that were the stream are the wind. No particle is put to
sleep and none is woken, if both ask for the same number.

**A.2 Any particle can play any part.**
Given any scene. When any other scene is shown. Then every particle the
new scene uses could have come from any thing in the old one. Nothing in
the engine prevents a particle from joining a thing because of where it
has been.

**A.3 Look and behaviour belong to the thing.**
Given a particle in a blue stream. When it joins a gold thread. Then over
a short time its colour, size and behaviour become the thread's. It does
not keep anything of the stream except where it was and how it was moving.

**A.4 One thing at a time.**
At every moment, every particle belongs to exactly one thing or is asleep.
Counts always add up to the size of the pool.

## B. Going from one scene to another

The algorithm: stay, reuse, leave, become.

**B.1 The same scene again changes nothing.**
Given a scene that has settled. When the same scene is shown again. Then
nothing visibly happens and no particle changes thing.

**B.2 Thirty copies are one.**
Given thirty scenes, each an identical stream. When they are shown one
after another. Then it is one undisturbed stream throughout.

**B.3 The same name stays.**
Given a scene with a thing called `stream`. When another scene with a
thing called `stream` is shown, with a different speed and path. Then the
same particles are the stream before and after, and the stream changes
speed and bends to the new path. It is not released and regathered.

**B.4 Reuse before waking.**
Given a scene using 8,000 particles. When a scene asking for 8,000 is
shown, with different things. Then no particle is woken and none sleeps.

**B.5 Wake only the shortfall.**
Given a scene using 5,000. When a scene asking for 8,000 is shown. Then
exactly 3,000 are woken, and they arrive without popping.

**B.6 Leave only the surplus.**
Given a scene using 8,000. When a scene asking for 300 is shown. Then 300
are reused and 7,700 fade and sleep.

**B.7 Nearest are taken.**
Given birds in the upper left and nothing else. When a scene with trees
along the bottom is shown. Then the trees are made of the birds'
particles, and each sets off from where it was. Trees grow out of where
the birds were.

**B.8 Becoming keeps the motion.**
Given a fast stream moving right. When a scene of still mist is shown.
Then at the moment of the change every particle is where it was and
moving as it was. It slows into mist; it does not stop dead or jump.

**B.9 A chain.**
Given scenes ocean, clouds, wind, river. When they are shown in that
order. Then each change meets B.4 to B.8, and nothing is reset between
them.

**B.10 Any order.**
Given the same four scenes. When they are shown in any order, including
backwards and skipping. Then every change is the same operation and meets
the same scenarios.

**B.11 There and back.**
Given scene A settled. When B is shown, and then A again. Then A looks as
it did. The same particles need not be in the same places.

**B.12 Interrupted.**
Given A, and B just chosen and only half arrived. When C is shown. Then
the particles go to C from wherever they are. They do not finish arriving
at B first, and they do not return to A.

**B.13 Rapid changes.**
When ten scenes are shown within a second. Then the engine ends in the
last one, with counts that add up and nothing lost.

**B.14 Mixed.**
Given a scene with a river and birds. When a scene with the same river
and trees is shown. Then the river is undisturbed (B.3) and the trees are
made from the birds (B.7).

**B.15 A thing among others.**
Given wind with birds in it. When a scene with water and trees is shown.
Then the wind's particles become the water and the birds' particles
become the trees, or the nearest do; either way the totals follow B.4 to
B.6.

## C. A scene on its own

**C.1 A scene has no end.**
Given any scene. When it is left showing for ten minutes. Then it looks
at the end as it did after it settled. Nothing has run out, drifted away
or piled up.

**C.2 What is used up comes back.**
Given a scene where rain falls from a cloud. When it is held. Then the
cloud does not empty and the rain does not stop.

**C.3 What leaves the frame returns.**
Given a stream that crosses the frame. When it is held. Then it keeps
flowing at the same fullness.

**C.4 A scene that cannot go on is reported.**
Given a scene description in which something would run dry. When it is
loaded. Then the problem is reported in words, before it is shown.

**C.5 Once, and ongoing.**
Given a scene with a burst marked as happening once. When the scene is
shown. Then the burst happens on arrival and does not repeat while the
scene is held. When the scene is left and shown again, it happens again.

**C.6 Settles the same.**
Given a scene. When it is reached from two different scenes and held.
Then both times it settles to visibly the same picture.

**C.7 Tempo.**
Given a stream. When only its tempo is raised. Then the same stream moves
faster and more turbulently. Nothing else about it changes.

**C.8 Paused elsewhere.**
The engine has no pause. While a host waits, the scene carries on.

## D. Nothing jumps

**D.1** A visible particle never moves farther in a step than its speed
allows, in any scenario above.

**D.2** A particle that is woken is placed while invisible and then fades
in. A particle that sleeps fades out first.

**D.3** No setting changes instantly unless a scene asks for a pop.

## E. Too few, and wrong input

**E.1 Shortage is shared.**
Given a pool of 20,000. When a scene asks for 30,000 across three things.
Then each thing gets two thirds of what it asked for, and the shortfall is
reported.

**E.2 The view takes nothing.**
Whatever the view is looking at, no particle changes thing because of it.

**E.3 Bad input is reported and survived.**
Given a scene description with a mistake in one thing. When it is loaded.
Then the mistake is reported in words that say where it is, and the rest
of the scene still shows.

**E.4 Always finite.**
No value held by the engine is ever not a number, whatever a scene says.

## F. The engine alone

**F.1** The engine can be run with nothing but scene descriptions and a
call to show one. It needs no page, text, audio or clock.

**F.2** Depth is shown only by size and transparency. Nothing hides
anything else.

## G. The cast, and scenes within scenes

**G.1 One that is in every scene.**
Given a rabbit and a river. When a scene with the same rabbit and a storm
is shown. Then the rabbit's particles are the rabbit's throughout, and the
rabbit is undisturbed while the river becomes the storm.

**G.2 It moves, it is not remade.**
Given a rabbit on the left. When a scene with the same rabbit on the
right is shown. Then the rabbit travels there as itself. It does not
dissolve on the left and gather on the right.

**G.3 Becoming, when said.**
Given a rabbit on the left and trees leaving on the right. When a scene
with no rabbit and a bird on the right that comes from the rabbit is
shown. Then the bird is made of the rabbit's particles, although the
trees' particles were nearer.

**G.4 Becoming, when not said.**
The same, but the bird does not say what it comes from. Then the bird
takes the nearest leaving particles, which are the trees'.

**G.5 A scene inside a scene is the flat scene.**
Given a scene that contains another. Then it behaves exactly as the one
flat scene with all their things. The engine cannot tell the difference.

**G.6 Only the inner part changes.**
Given "river, with rabbit sitting". When "river, with rabbit hopping" is
shown. Then the river is undisturbed (B.3) and only the rabbit changes.

**G.7 Another like it is another.**
Given one tree. When a copy is made in the same scene. Then there are two
things with two names and separate particles, and changing one does not
change the other.

**G.8 Two with one name are refused.**
Given a scene description with two things of the same name. When it is
loaded. Then it is reported as a mistake.

**G.9 A pose eases.**
Given a rabbit sitting. When a scene with the same rabbit, its bones
drawn upright, is shown. Then the rabbit rises from one shape to the
other. Its particles stay on their bones throughout.

**G.10 Reshaping keeps the points.**
Given a tree. When its trunk is bent with the pen tool. Then the same
points follow the bent trunk. No new image is made.

**G.11 An entity changes its instances.** (The studio.)
Given five trees from one entity. When the entity's behaviour is changed.
Then all five change, except in whatever an instance was told to do
differently.

**G.12 Same kind pairs, nearest first.**
Given a scene with one rabbit on the left, and a scene with three rabbits,
one of them on the left. When the second is shown after the first. Then
the rabbit carries on as the left-hand one of the three, and two more
gather. When the first is shown again, two leave and one remains.

**G.13 Edits do not matter, the scene does.**
Given a scene with a river and one boat. In another scene the river's
boat was deleted and two boats were added. When the second is shown after
the first. Then one boat carries on, the nearer, and one gathers. The
result is the same as if a boat had simply been added.

**G.14 Parts pair within their whole.**
Given two rivers, each with a boat. When a scene with the same two rivers
and their boats, moved, is shown. Then each boat stays with its own river,
even if the other river's boat was nearer.

**G.15 Pinned.**
Given the author has said "this boat is that boat". Then those two pair,
whatever is nearer.

**G.16 Not here.** (The studio.)
Given River has a boat as a part. When the boat is deleted on one scene.
Then that scene shows the river with no boat, and every other scene is
unchanged.

**G.17 Here only.** (The studio.)
Given River has one boat. When a second boat is put on the river on one
scene. Then that scene has two boats and every other scene has one.

**G.18 Everywhere.** (The studio.)
Given River is used in three scenes. When, focused inside River, a second
boat is added. Then all three scenes have two boats, except a scene where
the boat was said to be not here.

**G.19 Linked until made its own.** (The studio.)
Given River pasted into a second scene. When River is changed in focus.
Then both scenes change. When one is made its own entity and then
changed, the other does not.

**G.20 Relabelled is its own.** (The studio.)
Given River pasted into a second scene and relabelled "wind". Then there
are two entities, River and Wind. Changing one in focus does not change
the other.

**G.21 It becomes what it was relabelled as.**
Given a scene with River and its boat, and a scene made by pasting them
and relabelling them Wind and Kite. When the second is shown after the
first. Then the wind is made of the river's particles and the kite of the
boat's, whatever else is in either scene. No particle sleeps or wakes if
the counts match.

**G.22 A shared path means no travel.**
In G.21, if the wind kept the river's path, then at the moment of change
no particle of it has anywhere to go. Only its behaviour and look change.

**G.23 The part still rides.**
In G.21, the kite rides on the wind as the boat rode on the river,
throughout the change.

**G.24 A copied scene is the same scene.** (The studio.)
Given a scene and an untouched copy of it. When one is shown after the
other. Then nothing changes (B.1).

**G.25 Deleted and added: nearest first.**
Given a scene with a river and a boat, and a copy in which the boat was
deleted and a bird added where the boat was. When the copy is shown after
the original. Then the bird is made of the boat's particles.

**G.26 Nearest is not a promise.**
The same, but trees were also deleted and the bird was added beside them,
far from the boat. Then the bird is made of the trees' particles and the
boat's leave. Had the boat been relabelled a bird, or the bird said to
come from the boat, the boat's particles would be used (G.21).

## H. One thing riding on another

**H.1 It stays on.**
Given a boat riding on a river. When the scene is held. Then the boat
stays on the river's line, turned the way the river runs.

**H.2 Upstream.**
Given a boat set to travel upstream. Then it moves against the flow at
its own speed while the water's particles pass it the other way.

**H.3 The whole moves, the part comes.**
Given a boat on a river. When a scene with the same river bent to a new
path is shown. Then the boat is still on the river throughout the change.

**H.4 One way.**
Given a boat on a river. Then the river's particles move exactly as they
would with no boat.

**H.5 A new mount.**
Given a boat on a river. When a scene with no river, an ocean, and the
same boat riding the ocean is shown. Then it is the same boat (G.1): it
travels from the river to the ocean's surface as itself and takes up the
ocean's motion.

**H.6 What it rode on is gone.**
Given a boat on a river. When a scene with the boat and no river, and
nothing said about where the boat is, is shown. Then the boat stays where
it was, held in the frame. It does not vanish or fall.

**H.7 A group copied is a group.** (The studio.)
Given a river entity with a boat as a part. When it is dropped on another
scene. Then both arrive, with the boat on the river.

## I. With a storytelling host

These are the host's behaviour, using only `show`.

**I.1 A mark shows its scene.**
Given text with a word marked for a scene. When the telling reaches that
word. Then that scene is shown, and not before.

**I.1a A marker is one word.** (The host's editor.)
A marker can be put on one word only. Selecting several and asking for
particles marks the first.

**I.2 It holds.**
Given no further mark for a minute of telling. Then the scene shown is
still showing, and still alive (C.1).

**I.3 The telling sets the pace.**
Given five marks in one sentence. When it is read quickly, then slowly.
Then the same five scenes are shown in the same order, each at its word.
Read quickly, some are left before they have settled (B.12).

**I.4 Jumping.**
Given the reader jumps to a place in the text. Then the scene of the last
mark before that place is shown, from wherever the particles are.

**I.5 Paused.**
Given the telling is paused. Then the scene carries on, and no other
scene is shown until the telling moves.

**I.6 Across pages.**
Given a rabbit in the last scene of one page and, pasted, in the opening
scene of the next. When the page is turned. Then the rabbit carries on
(G.1).

**I.7 Within a page, the next scene starts as the last.** (The studio.)
Given a page with one marked scene. When a scene is started at a later
word on the same page. Then it begins as the scene that held there, so
showing it unchanged changes nothing (G.24).

**I.8 Select a word and you are there.** (The studio.)
Given any word is selected. Then the scene of the last marker at or
before it is shown. Nothing else has to be pressed.

**I.9 Play from the selected word.**
Given a word is selected and a recording is attached. When play is
pressed. Then the recording plays from that word, and each scene is shown
as its marked word is spoken.

**I.10 Without a recording.** (The studio.)
Given no recording. Then there is no play control, only a way to record
one or attach a file. Scenes are shown by selecting words.

**I.11 Pause is the telling's.**
Given play, then pause. Then the recording stops where it is and the
scene showing carries on (I.5).

**I.12 A scene starts where it is first changed.** (The studio.)
Given an unmarked word is selected. When the author says or draws a
change. Then a marker is made on that word, its scene being a copy of the
one before with that change. The scene before is untouched.

**I.13 A new page is blank.** (The studio.)
Given a page with a river, trees and a boat. When a new page is made.
Then the new page has nothing in it.

**I.14 Turning to a page shows its opening scene.**
Given page 1 ends on a full valley and page 2 is blank. When the story
reaches page 2. Then everything leaves.

**I.15 Pasted across pages, it carries on.**
Given the mountains are copied from page 1 and pasted on page 2. When the
story reaches page 2. Then the mountains stay, undisturbed, and whatever
else was on page 1 leaves.

## J. Pages coming and going

**J.1 Order does not matter to the engine.**
Given any two scenes of a story. When one is shown after the other. Then
what stays, becomes, leaves and is reused is decided from those two
scenes alone, whatever lies between them or was copied from what.

**J.2 A page added in the middle is blank.** (The studio.)
Given pages 1 and 2, both with the mountains. When a page is added
between them. Then it is blank: reading through, the mountains leave at
the new page and return at the next. When the mountains are pasted onto
the new page, they run through all three.

**J.3 No page changes another.** (The studio.)
Given three pages. When one is edited, removed or moved. Then the scenes
of the other two are exactly as they were.

**J.4 Same thing, far apart.**
Given a rabbit on page 1 and the same rabbit, pasted, on page 9, and the
reader jumps from 1 to 9. Then the rabbit stays (G.1), though eight pages
were skipped.

**J.6 Jumping by card.** (The studio.)
Given ten pages. When the card for page 10 is clicked while page 3 is
showing. Then page 10's opening scene is shown from wherever the
particles are; whatever both pages share stays.

**J.7 Reordering by card.** (The studio.)
Given pages are dragged into a new order. Then each page's scenes are
exactly as they were (J.3), and reading through follows the new order.

**J.5 An entity deleted.** (The studio.)
Given an entity is deleted outright. Then it is in no scene, and every
scene still loads and shows.

## K. Traits (proposed)

**K.1 A material is only traits.**
Given two things with different material names and identical trait
values. Then their particles behave and look the same.

**K.2 Becoming eases every trait.**
Given water that becomes wind. Then for each particle, each trait moves
from water's value to wind's over the change, with no step.

**K.3 Traits without place.**
Given water that becomes wind along the same path. Then no particle is
given a new place; only how it behaves and looks changes (G.22).

**K.4 Place without traits.**
Given a rainbow that becomes a tree of the same material. Then particles
take new places and travel to them; how they behave is unchanged.

**K.5 Home.**
Given smoke held for ten minutes. Then no particle is outside its home
for longer than its fade, and the smoke is as full at the end as at the
start (C.1).

**K.6 Staggered lives.**
Given water (living forever) that becomes fire (living about a second).
Then particles do not all fade at the same moment.

**K.7 Any order.**
Given water, wind, fire and smoke. Then each can become any other, and
the sequences in the design (water, wind, smoke; fire, water, smoke,
wind) each run without a particle sleeping or waking if counts match.

---

## To be added

Scenarios not yet written because the behaviour is not yet settled:

- Bones: particles follow a bone that moves; a tree bends from its foot;
  a bird's wings beat; particles joining a boned thing find a bone.
- Moves: sway follows the wind; a fall happens once and comes to rest.
- Flow bending around a thing that blocks.
- What a thread does when its scene changes.
- The view moving, and following a thing.
- How a scene's arrival is set, and what "settled" means in numbers.
- How many particles a phone can carry.
