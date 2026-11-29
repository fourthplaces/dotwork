# The particle engine: the rules of the game

*As agreed by Craig and Claude on 20 November 2026. This page is the
rules and nothing else.*

A storytelling particle engine. It is given a universe of particles and
a scene of shapes, and told when to show another scene. Particles gather
around the shapes. When the scene changes, what is there is reused where
it can be, and the rest comes and goes.

- **It runs:** [demos/particle-game/](../playground/demos/particle-game/README.md),
  written from this page alone. The rules are in one file there,
  `game.js`, part by part, with nothing else in it.
- **How it got here:** [engine-history-4.md](engine-history-4.md) is the
  full record of the day these rules were worked out: what was tried,
  what each trial showed, and what was dropped. Earlier:
  [the morning](engine-history.md), [the afternoon](engine-history-2.md),
  [after the third review](engine-history-3.md), and the outside
  [reviews](reviews/).
- **Where scenes come from:** [particle-studio.md](particle-studio.md),
  which is separate. A doodle has been taken all the way to a playing
  scene there.

## What kind of thing this is

It is a rule-driven system for telling stories, not a simulation.
Craig: "to define ... a set of rules that when put together produces
some consistent behavior ... we're not looking specifically for an
outcome, but more an emergence of a carefully defined set of rules that
both you and I come up with." And, later the same day: "it's a
rule-driven system, and I think that's fine. This is really just a
storytelling platform."

Three things follow, and each was learned by trying the opposite:

- **Nothing is solid.** "None of this should feel solid. It should have
  the shape of something that's solid, but the whole point is basically
  to have this particle system that gathers around these rough shapes."
  Nothing hides anything behind it.
- **No shape knows about any other.** There is no gravity, no weight,
  no pushing, and no matter without a shape. Each particle does
  something small and local; whatever seems to connect two things is
  supplied by whoever is watching.
- **It can be rough.** "This is supposed to be a little bit of an
  abstract art project."

## Three layers, and the promise between them

Craig, 22 November: "this engine comes in multiple layers: the actual
rendering engine; the dots moving around the screen; the scene that
holds dots together (boat, landscape, seagull)."

- **The scene** says what things there are, what each is a picture of,
  and where each should be.
- **The dots** hold places in those things, and move.
- **The rendering** turns dots into a picture.

Each hands the next plain facts, and none reaches back. Every fault
chased on 22 November was one layer doing another's work: a hill's
shape with the picture's perspective built into it; "behind the river"
said by moving a dot, and read as far away; how much paint a thing has
settled by sharing out a budget; how strong a moving dot is worked out
by the drawing, twice.

**The promise.** A dot that is only being carried does not change at a
change of scene. If its thing is in the next scene too, as the same
picture, then across the tap and after it:

- it holds the place it held, and is sent on no journey;
- inside its thing, its place is where it would have been had nobody
  tapped;
- it is the colour, the strength and the share of its size it would
  have been;
- its thing has as many places as it had, and none is added.

What its thing does is its thing's: it may move, grow, or turn. The
dot is not changed by anything else in the scene changing.

`packages/particle-game/test/seams.test.mjs` holds this, on the real
story, at every tap: two games brought to the same moment, one tapped
and one not, and every carried dot compared in both. Where the engine
does not yet keep the promise, the test says so by name.

## The nine parts

### 1. Particles: what there is

- A particle is a dot with a **colour**. It has nothing else: no size,
  no behaviour, and it is not made of anything.
- The universe is a **palette**: the colours a scene may ask for, each
  with a name.
- A particle that is free may become any colour. How a thing behaves
  belongs to its shape.

Craig: "once a particle is free, it is free to be anything that it
wants to be. So if a water dies and wants to be fur, it can be fur.
Essentially, particles at this point are just like color palettes."

### 2. Shapes: where things gather

- A shape is a set of **points**. Each point asks for one colour.
- **Well.** A point that no particle has picked is an empty well.
- **Full.** A well is full when the particle that picked it has reached
  it.

### 3. Attraction: what moves things

- **Lean.** A free particle picks one well that no other particle has
  picked: the nearest that asks for its own colour, and if there is
  none, the nearest of any colour.
- **Turn.** If the well asks for another colour, the particle turns to
  that colour on the way.
- **Attract.** A particle is drawn toward the well it picked. The longer
  it has been heading there, the more strongly it is drawn. Nothing
  else moves it, apart from a little drag, measured against the well's
  own motion, so that it settles.
- **Wander.** Once there it is never inert. It roams a little around
  the spot where it settled, each in its own way, and farther for a
  less dense shape.

Craig, on attraction: "it gets more attracted the longer it gets pulled
to that well. And that creates a stickiness to that well ... it's almost
like the particles have their own preference."

### 4. Death: what ends things

- When a shape goes, its wells go, and all attraction to them with
  them. What was in them is free, at once.
- Nothing comes apart. A free particle finds another well, or the ether
  takes it back.
- **Stay.** An entity that is in the next scene too does not go, and
  it keeps its own paint, whatever its shapes are now called (part
  9). If it is just as it was (the same shapes, each with the id and
  the picture it had), each particle keeps its own point; and a point
  that runs along a line is as far along it as it had got, if the
  shape says which picture it is (`form`). One that does not may be
  another line under the same id, and its points begin afresh.
- **Become.** If it is ANOTHER PICTURE of itself there (another
  version of it, the same one facing the other way), each particle
  takes a spot near its own in the new picture, and goes straight to
  it, inside the entity. "Near" is by where the two pictures' places
  are: a particle is where the place it held was, not where it
  happens to have strayed to. Craig, 21 November: "the
  particles actually just shift. It's not like an actual rotation,
  it's the particles that move to the other direction." What the new
  picture has no spot for leaves the entity.
- **Hand over.** A shape may be given the id of something else
  altogether in the scene before. If that entity is gone, the shape
  takes its paint, and is still itself: the paint changes entity, and
  journeys there by the wind. A mountain's paint becomes a wave.
- **Who takes whose paint is said one way only.** An entity that
  carries on keeps its own. An entity that is gone hands its own
  over, by id. So every particle is for one entity, and no place can
  be given twice. (It was said two ways, by id and by entity, and two
  entities that changed ids between them were each given the same
  places. Found by Astra, 22 November.)

### 5. The ether: what keeps the books

- The ether is not a shape. It gives and it takes, and it never competes
  with a shape for a particle. "The ether provides everything needed for
  the scene."
- **First what exists.** What is already free on the canvas picks
  before the ether gives anything. So there are few more particles
  than the larger of two scenes needs: only those still fading beside
  the ones that have taken their places. (This said "never more". It
  is not so: where a line runs, a particle let go at its end is still
  fading as the next is supplied. The engine keeps room to spare for
  them, `spare`; if that runs out, a place waits to be supplied.)
- **Give.** A well still left that nothing has picked, the ether
  supplies: one particle of its colour, out of nothing, close to the
  well that asked for it, seen only as it nears.
- **Take.** A free particle with no well left to pick, the ether takes
  back. It fades, at its own pace.
- **Sight**, a setting. "Seen only as it nears" may be said of every
  particle on its way to a well, not only of one the ether gave:
  `sight` is how far from its place a particle may be and still be seen
  in full; at twice that it is not seen. At 0, the rule is as above and
  no more. It changes only what is seen, never where anything goes or
  how many there are. Craig, of particles flying across the screen:
  "It's slightly jarring ... a particle can only go so far"; and with
  it set: "It feels a lot better."

### 6. Arrows: where things run

- A shape may have an **arrow**: a direction along it, and a **speed**.
  Speed is how fast things are carried along the arrow, in one measure
  for every arrow, however long or winding its path, and the same at
  every place along it.
- **Flow.** The shape's points travel along the arrow, and the particles
  that picked them are carried along.
- **What runs in an entity runs inside it.** An arrow's speed is in
  the entity's own measure, as its points are; so are how long a line
  is and how much of it there is at a place. The size an entity is on
  the page does not come into it: its paint runs the same while it
  grows, and nothing about a line depends on when its scene was
  shown. (The layers say a speed for the page, and put it into the
  entity's measure when they make a scene.)
- A point that passes the arrow's head starts again at its tail. The
  particle it carried is let go at the head, spent, and the ether takes
  it back. The point, empty again at the tail, is supplied afresh.
- **Starting again along the line** (a trial, 21 November). An arrow may
  say that its points run only so far, a share of the line (`run`), and
  then start again somewhere on the line, where the shape says
  (`again`). What a point carried is let go where it stops, and it is
  supplied afresh where it starts. A painted line is not the same all
  along; with every point starting again at the tail, the tail filled
  with what was painted at the head. Craig: "all we need to do is find
  random places ... on that spiral and just place it there."
- **Fork.** An arrow may end in several arrows. A point coming toward
  the fork picks one of them, by chance, and carries on along it with
  its particle. Each arrow may ask for its own colour, and the particle
  turns to it as it takes the branch. So one stream can part like a
  river into its delta.
- **A whole shape may travel** by the same arrow. A river's points are
  spread all along its arrow; a travelling shape's points are bunched
  together on theirs and keep their places beside one another, so the
  shape crosses as a shape.
  If the arrow forks, a travelling shape takes one way through, all
  of it together, and picks afresh each time it starts again.

Craig: "Particles should behave consistently ... and we can direct
particles to go specific directions with these arrows. And that's ...
what helps to define ... these smooth animations."

### 7. Density: how present a thing is

- Every shape has a **density**: one number. 1 is something like a
  rabbit, less is water, far less is air, and more is a thing that must
  show its shape exactly, such as a person seen from across a scene.
- Density decides three things, each by one curve over every density:
  - **How many.** A shape's particles are its density times the space
    it takes up. Nobody chooses a count. **How much paint a
    thing has is its own**: its count is times one share that is the
    game's, the same for everything, so a thing has as many particles
    whatever else is in the scene with it. A page that knows its
    scenes says them all first (`fits`), and the share is settled
    once, to what lets the fullest of them fit the budget. A scene
    that still would not fit lowers it; nothing raises it. A shape may
    say it is `whole`: it is not thinned, and the rest make room; what
    is whole and more than the budget by itself is refused. The engine
    measures the space; a
    shape that knows its own may say it (`space`), as a painted layer
    does, whose space is its paint and not its bare canvas. It still
    never says a count.
  - **How faint.** The less dense, the fainter, up to full brightness
    at 1.
  - **How closely held.** The less dense, the farther its particles
    settle from their wells and the less strongly they are drawn; the
    denser, the closer.
- One thing a shape may add: that it is **tight**. It is then as faint
  and as few as its density makes it, but holds its particles as
  closely as a full shape does. A cloud is loose; a faint drawn sphere
  is tight.

Craig: "water would be less solid than a bunny rabbit. Air would be much
less solid than water ... the less dense, the more spacious it is."

### 8. Swing: how a thing moves itself

- A shape may say that some of its points **swing**: they turn about a
  line, to and fro by an angle, at a **pace**. A wing swings about a
  line through the shoulders.
- The point's own motion carries the particle that picked it, as an
  arrow's does. The particle keeps its well; nothing is let go.
- The particle **trails** the point a little, so the motion is soft
  and not stiff.
- The farther a point is from the line, the later it may follow, so a
  wing bends like a wave.
- A swing and an arrow work together: a bird beats its wings while it
  crosses the sky.

Added late on 20 November. Craig wanted it slow: "It should feel
smooth and graceful." A wingbeat was first tried with no new rule, as
changes of scene from pose to pose. It was soft, but particles swapped
places at every change and a full stroke took twelve seconds.

### 9. Entities: what carries on

Added on 22 November. Craig: "something is still alive, and so
particles shouldn't leave that live entity."

- **Every shape is part of an entity**: the one it names, or one of
  its own.
- **An entity has a frame**: where it is, how big, how deep. The
  engine holds every frame, in its state, and nothing else does. A
  scene only says where an entity should be; the engine takes it
  there from wherever it is. One the scene says nothing of is at the
  middle of the page, at its own size, and does not move.
- **An entity may be shown at a share of its own size** (`scale`; 1
  if the scene does not say). It is then that share in every way, as
  if that much farther off: its paint settles and roams that share as
  far from its spots, and its dabs are drawn that share of the size.
  It comes to a new share over its move. Paint let go keeps the size
  it had. (`size` is how big the frame is on the page; `scale` is
  what share of itself the thing is.)
- **A shape says its points inside its entity.** Where a point is on
  the page is worked out from the frame.
- **Paint that is in an entity is carried with it**, at once and
  exactly. An entity that moves, grows or shrinks cannot leave its
  paint behind. Inside it, paint is drawn to its spot, roams, and
  trails a wing, as ever.
- **Paint is in an entity, on its way to one, or free**, and it
  crosses in three ways only. At each, it is where it was and moving
  as it was.
  - **It joins**: the entity's motion is taken out of its speed. Paint
    that comes into an entity in the course of a step is moved
    through that step as what it was, on the page, and joins when the
    step is done.
  - **It leaves**: the entity's motion is put back. Let go by a boat
    that is sailing, it goes on with her a moment and falls behind.
  - **Nobody has a place for it**: the ether takes it back, and it
    drifts apart as it fades. Craig: "they should just, you know, go
    somewhere, drift apart. Kinda like dust."
- **Paint not yet in an entity sees its place on the page.** Its place
  moves as the entity carries it, and what slows the paint is
  measured against that. So paint from the ether reaches an entity
  that is moving.
- **The wind is for paint that changes entity.** Paint that stays in
  its entity takes no journey. A journey is smooth in depth as it is
  across the page: it sets out as the paint was going and comes to
  rest at its place.
- **What swings in an entity keeps its place in its swing.** The
  entity holds how far each of its swings has swung. Told another
  pace, a wing goes on from where it is.
- **A scene may say what follows it, and when.** The game shows that
  scene then, of itself, as it shows any scene. So a thing's picture
  can change in the course of a move: a boat comes round a bend
  through the views between. Whatever is shown meanwhile takes its
  place.
- **What is painted behind what is its own number.** A shape may say
  that a point of it is painted so much farther back than it is (a
  hill, where a river's paint is). Its dot comes to that over a
  moment. A drawing paints in the order of how deep a dot is and that
  number together; where a dot is, how big and how dark go by how
  deep it is alone. So going behind something moves nothing.
- **How long a move takes** is by how far it is, unless the scene or
  the entity says. All that set out at one change arrive together.
- **An entity sets out at the speed it has, and arrives at rest**, on
  one smooth curve. Sent elsewhere part-way, it does not stop first.
  Its arc, if it has one, rises with how far along it is.

## What the rules leave open

The rules say that things happen, not how much. Every "how much" is a
setting, and all of them are in one named list at the top of
`demos/particle-game/game.js`: how strongly a particle is drawn at
first and how fast that grows, how far it wanders, how near a well it
must come to have arrived, how far from its well it settles, how long
it takes to turn colour,
how closely it keeps up with a swinging point, how density turns into
spread, pull and faintness, how many particles go
to a unit of space, and the budget.

How a scene is drawn is not part of the rules either. In the demo a
particle is a small round dot with no glow, and far things are
smaller and paler. That is in its own file and could be changed without
moving a single particle.

## What a shape has to say

This is the whole of what a scene supplies, and so the whole of what an
author, or an AI reading an author's doodle, would have to produce:

| | |
|---|---|
| Which colour | one of the universe's, by name; it may differ from point to point |
| Density | one number |
| Where its points are | any way of choosing a point of the shape |
| An arrow, if things run along it | a direction along the shape, and a speed |
| Tight, if it should keep to its form though faint | yes or no |
| Its space, if it knows it better than the engine can measure | one number |
| Forks, if its arrow branches | the lines it parts into, and a colour for each if they differ |
| What swings, if anything does | which of its points, the line they turn about, how far, and the pace |
| Who it is, if that is not its id | the entity it is part of, and which picture of it this is |

It never says how many points it has.

A scene can be written as plain data in this form: dots for where a
shape is, a drawn line and a speed for its arrow, and an id for
everything that is referred to, with a label beside it that may be
edited freely. See the playground's
[README](../playground/demos/particle-game/README.md#a-scene-as-a-file).

## Effects: a proposal

*Written by Claude on 21 November 2026 at Craig's asking. Not yet
agreed. Nothing in this section is a rule until he says so.*

Craig: "This should all be emergent based off of the patterns, and ...
the rules and the effects essentially that we have within the system."
He had been offered twinkling stars as a switch in the drawing, and
stopped it.

### What an effect is

An effect is **how a particle's own state shows**. It answers only what
the particle already is, or is doing, under the eight parts. It has no
setting of its own in a scene, and it moves no particle.

So there are three kinds of thing, and each has one home:

| | What it decides | Where it lives |
|---|---|---|
| A rule | where a particle is and where it goes | `game.js` |
| What a scene says | shapes, layers, colours, densities, arrows, swings | the scene's own data |
| An effect | how a particle looks, given what it is doing | `draw.js` |

A look that cannot be said as "a particle that is doing X shows as Y"
is not an effect. It is decoration, and it does not belong.

### The effects

| The particle is... | so it shows... | Standing |
|---|---|---|
| arriving from the ether, or being taken back (part 5) | fading in, or fading out | In since the start |
| turning from one colour to another (part 3) | as a blend of the two | In since the start |
| in a less dense shape (part 7) | fainter | In since the start |
| moving | with a trail behind it | Tried 21 November; Craig kept the first way |
| farther back | darker | Tried 21 November; Craig asked for it |

That is the whole list. Each reads one thing every particle already
has: whether it is coming or going, its colour, its shape's density,
its speed, its depth.

Not yet settled about the last two: how strong each is. Today they are
knobs on one page. If they are effects of the engine, each should be
one named setting in the drawing, the same in every scene, as the
"how much" of every rule is one named setting in `game.js`.

### What comes out of the rules with nothing added

These were asked for as things to add. Each is already in the parts
above. None has been tried yet.

| Wanted | How it comes about | Parts |
|---|---|---|
| A star that twinkles | Its point runs a very short arrow. At the end the particle is let go and fades; at the start a new one is supplied and fades in. Each star does so at its own time. | 6, 5 |
| Mist | A shape of very low density. It is faint, few, and loosely held, which is what mist is. | 7 |
| Fireflies | A sparse shape on an arrow that forks. Each takes its own way by chance. | 6 |
| A thing that breathes or sways | Swing, small and slow. | 8 |
| Haze with distance | A far layer is given less density. It is then fainter and looser by part 7. This could replace "darker" above, so that depth comes from the number that already says how present a thing is. | 7 |

### What does not come out of the rules, and is left out

- **Soft focus with distance.** It is a look laid on, not a state shown.
- **Light only on bright things.** The same.
- **A camera that drifts.** Craig asked for a still camera with layers
  that move.

### What was added on 21 November, and what becomes of it

| Added | What it is | Proposed |
|---|---|---|
| Brightness and Colour sliders | A filter over the finished picture | Remove the filter. Put the look into the colours a painting is reduced to. |
| Glow | A setting of the drawing. Craig asked for it and then set it to 0. | Take it out again. |
| Trails as thin lines | A second way of drawing trails. Craig: "what you had before was better." | Take it out. Keep the first way. |
| "Far things paler and smaller" | The drawing's older way of showing depth | One way only: darker, or haze by density. Not both. |
| A shape may say its own space | A change to part 7, in `game.js` | Kept, as a setting within part 7 (Craig, 21 November: "knobs / settings / part of the abstraction"). It says how much paint, and density still decides the count. |
| A layer (`layers.js`): depth, size, place, density, slide, arrows, lies back, tilted | A way of writing a scene. Each becomes ordinary shapes. | Keep, as what a scene says. Write it into "What a shape has to say" once agreed. |
| A layer's "rock" and "flap" | Swing, written two ways | Say both as swing, with the part that swings named, as part 8 already does. |
| A layer's "bulge" | A thickness in the middle, for the galaxy | A layer could simply say how thick it is. Or leave it out. |
| The layers page raising the budget, and putting new particles nearer | A page overriding two of the engine's settings | Decide the settings once, in `game.js`. A page should not need to. |
| "How far apart the layers are" | A page multiplying every depth | A knob for looking. A scene should say its own depths. |

### Tried: a travelling particle is seen only as it nears

Craig, 21 November: "It's slightly jarring to see particles fly across
the screen ... a particle can only go so far." Part 5 already says that
a particle given by the ether is "seen only as it nears". As a trial
that sentence is extended to every particle on its way to a well: one
with a short way to go stays lit and is seen to move; one with far to
go dims, travels unseen, and brightens as it arrives. Who goes where is
unchanged, and so is every count.

It is one setting in `game.js`, `sight`: how far from its place a
particle may be and still be seen in full (at twice that, it is not
seen). It is 0 unless a page sets it, which means "at any distance", as
before. One change of scene, the boat to the landscape, played both
ways:

| | Seen at any distance | Seen only as it nears (0.25) |
|---|---|---|
| Particles that stayed with their shape | 14,867 | 14,867 |
| In place after six seconds | 47,785 of 48,001 | 47,785 of 48,001 |
| Most particles at once | 49,593 | 49,593 |
| Distance travelled, all told | 41,262 | 41,262 |
| Distance travelled while lit | 24,432 | 13,485 |
| of which ordinary running and wandering | 13,377 | 13,377 |
| Particles that went far (more than 0.6) while lit | 18,422 | 2,980 |

So the lit travel that was flight, 11,055, fell to 108. Craig, by eye:
"It feels a lot better."

Kept, as a setting within part 5 and not a part of its own. Craig,
21 November, asked what should become of the trials: "knobs / settings
/ part of the abstraction. We should be building on what we have."

**One mechanism.** As first made, this sat beside the older one for
particles from the ether, and two things decided what is seen. They are
now one: in `game.js` a particle has how much of it is seen on its way
(`SEEN`), set in one place. One from the ether is always seen only as
it nears; any other is only if `sight` is set. How faint a shape makes
a particle is kept apart from it again.

### Tried: shortening the flights themselves

Claude said that hiding flights covered a symptom, and named two causes
it expected to matter. Both were measured on the same change of scene,
with one shared palette, and neither mattered much:

| Tried | Flight, all told | Cost |
|---|---|---|
| As it was: own colour first; the nearest place found roughly | 24,586 | |
| The truly nearest place, looking much farther out | 24,241 (1.4% less) | the first step of a change three times as long |
| A near place of another colour before a far one of its own (`prefer`, 1.5) | 20,938 (15% less) | 3,400 more particles turn colour |

So the flights are not a fault of how a particle chooses. They are what
reuse costs: what the next scene needs is somewhere else than what the
last scene had. Being seen only as it nears is therefore not a patch
over something that could be fixed underneath. The exact search was
taken out again. `prefer` was left in `game.js` as a trial setting, used
by no page, and was taken out too on 21 November.

### Tried, and taken out: shedding

Taken out of `game.js` on 21 November. The falling leaves went to
arrows (part 6), which were already there, and nothing else shed. It
was the one trial that gave a particle a state of its own with settings
of its own, which is what bolted on looks like. What follows is the
record of it, should it be wanted again.

Craig, 21 November, of a maple whose leaves ran down arrows in clumps:
"it looks like leaves are coming off in whole chunks, which is a little
unlike a fall tree ... Are there any more effects that we can add to
the engine? I feel like there are natural affordances to the engine."

A shape may **shed**. Each of its points, now and then, lets go of its
particle, and rests a while before it asks again. That is all that is
new. What follows is the parts as they stand: the particle is free
(part 4); it picks the nearest empty well, turning colour if it must
(part 3), or the ether takes it back (part 5); and the point, when it
has rested, is an empty well and is supplied (part 5).

Three things are said besides, each needed and each small:

- A shed particle does not go back to a shape of the family that shed
  it. A leaf does not fall onto the tree.
- A shape may say that what it sheds is spent: the ether takes it at
  once, as at the head of an arrow. A ground that sheds this way always
  has a little room.
- A shed particle is drawn only gently to where it is going, and no
  more strongly as time passes; and it wanders farther and quicker on
  its way. So it drifts and flutters. This is attraction and wander as
  they stand, turned for a particle that was let go. As first made it
  was drawn like any other, harder and harder, and Craig said: "Now
  they're shooting like rockets." And it is seen all the way, whatever
  `sight` is.

So a tree whose leaves fall is a tree that sheds over a ground that has
room. Nothing in the scene says "fall". The same would give sparks from
a fire, snow off a branch, seeds from a head, rain from a cloud.

In `game.js`: `shed` on a shape (`every`, `rest`, `kin`, `spent`), and
three settings (`shedPull`, `shedRoam`, `shedPace`). Measured on the
maple, 48,000 points, each cloud of leaves shedding a point once in 700
seconds on average: over forty seconds, never fewer than 47,493 points
had their particle, never more than 48,247 particles existed, and on
average 442 points were waiting. So it held steady.

### Tried: a journey between scenes follows a curve

Craig, 21 November: "the strokes on the screen move almost like wind to
their new position ... follow their path to sort of like their next
resting place ... almost kind of like water."

One setting in `game.js`, `path`, in seconds; 0 is off and part 3 is as
written. If set, a particle with far to go is not drawn straight at its
place. The wind is a few long lines across the canvas; the particle
picks one near the middle of its journey, by chance, as it would pick a
well. The spot that draws it sets out from where the particle is, leans
in to that line, runs with it and leaves it for its place, slowly out
and slowly in. The particle is ON that route: where it is at any moment
is worked out from the route and the time gone, and it is put there.
(At first it followed a spot that led it, as it follows a point an
arrow carries. Whatever follows, lags, and was jolted.) It arrives at
rest beside its place, which is to say going as its place goes. It fades on the way. Who goes where, and every
count, is unchanged. Beside it: `pathApart`, `pathChance`, `pathHold`,
`pathFade`, and two things a page may give, the wind's shape
(`pathWind`) and who sets out when (`pathWait`). Not yet a rule; the
record, and what was tried before it, is in
[particle-studio.md](particle-studio.md).

Since 21 November the journey itself is a pure function, `journey`, at
the top of `game.js` and outside the engine: the route is worked out
once as a particle leaves, and where it is at any moment is
`journey.at(route, journey.along(time gone / time in all))`. The engine
keeps who goes where, the clock, the one draw by chance, and where a
moving place now is. This changed how it is written, not what it does.

### A change of scene is made by a wind

A scene is written as layers. A change of scene is written as a
**wind**: plain data in `demos/particle-game/winds.js`, with an id and
a label, like everything else that is referred to. A change names its
wind: `game.show(scene, windsFile.settings(WINDS.gust))`.

A wind says by what route the particles go (its lines: long lines at a
lean, rings about a point, several eddies, or one line; how far apart;
how much chance in which line a particle picks; how closely a journey
keeps to it) and in what order they set out (all at once; sweeping
across the canvas; opening out from a point; each by chance).

A wind does not decide the rules of a change. Those are the engine's
and hold under every wind: who goes where; that a stroke keeps the
heading it had; that a particle on a journey is on its curve; that it
turns colour as it travels; that it fades toward the ground and comes
back. All of it is still the `path` trial, off unless a page sets it.

### The state

Since 21 November everything the engine remembers is one object, `S`,
at the top of `createGame` in `game.js`: the clock, the source of
chance, every particle, every place, the shapes, and the wind of the
change going on. Only `show` and `step` change it. `game.state` shows
it; `game.save()` and `game.load(saved)` keep a moment and put it back.

What is asked for is not state and is not changed by the engine: the
settings, the dials a page turns, the scene, the wind. A wind's
settings are laid over the page's for the length of a change; they are
not written into them.

Where each particle has lately been is part of it too
(`game.particles.PAST`: its place after each of the last 20 steps).
**A stroke is where a particle has just been**, and the dots say it: a
drawing asks `game.stroke(p, most)` for its length, its middle and its
end, and keeps none of its own.

This is how the engine is written, not a rule of the game.

### What the engine tells a drawing

A drawing may want to know things about a particle that the engine has
no use for. There are two kinds, and they are kept apart.

**The particle's own state**, which only the engine knows: where it is,
which way and how fast it is going, the pull on it (how its velocity is
changing),
its colour and the colour it is turning from, how much of it is there
and seen, how faint its shape makes it, whether it is on a path (an
arrow or a journey: `RUNS`), and how fast one that is held is moving
about its own place (`ROAM`). From the last two a drawing can tell a
particle on a path, one loose in space, and one at rest.

**Anything about the point it holds**, which the shape knows: the
engine says only which point of which shape each particle holds
(`WELL`, and `held`), and the drawing asks the shape. A painted layer
answers with the brush for that point (`brush`). The engine knows
nothing of what is asked.

(For part of 21 November the engine carried such things itself: first
the way a stroke lies, then a stroke's whole brush packed into one
number that the layer wrote and the drawing read. Craig: "tell me if I
have a sense that some of this is really bolted on". It was, and it was
taken out.)

### What to try first

Twinkle and mist, in the landscape, as scenes that use parts 6 and 7 and
no new code. If they read, the definition holds. If they do not, the
definition is wrong or the rules are missing something, and that is
worth knowing before anything else is built.

## Entities: what is not built, and what was learned

Part 9 began on 22 November as a proposal, written before any code,
reviewed by Astra, and built the same day. The day's turns are in
`particle-studio.md`. What is left:

**Not built**

- **The picture follows the heading.** Which view of an entity shows
  is still picked by hand at each beat. A boat may drift sideways or
  turn on the spot, so where it is going does not settle it.
- **An entity that rides on another** (a gull on a mast).
- **A layer with no size of its own, told to grow.** An entity that
  says its own size (`paint: { size }`) is the same inside at any
  size. A layer that does not is measured as it stands in the scene,
  and would still change inside at once if a later scene had it
  another size. None does today.
- **Paint kept truly inside its entity.** It is kept on the page and
  carried at each step. That comes to the same for where it is. Two
  things are still the page's and not the entity's: how far paint
  roams and settles from its spot does not grow with the entity; and
  being carried a hundred times there and back leaves it about a
  hundred-thousandth of the page out.
- **A particle's state as one field.** In an entity, on its way, or
  free is still read from several flags.
- **A change of scene as a difference**, in full. The rows of places
  are still written out again at a change, and what stands is copied
  across. Nothing about a thing that stands is worked out again (see
  below); only the copying is left.

**What is the same is left as it stands.** A shape may say what it is
inside (`inside`: a name). A thing that is in the next scene too,
whose shapes say the same names and have as many points, keeps its
places exactly as they are, where they are and how they are moving;
only its frame is given somewhere to go. A shape that does not say is
made again. There is one rule, and it does not ask whether the scene
handed over the very same object.

Layers name what they make by everything it is made from: all the
layer says but where it stands, what the scene says for all its
layers, and for a layer that stands on another or makes way for one,
where it stands and all the other says. So a story that says its
layers afresh at every beat names them alike, and what is named alike
and stands in the same place is made once. `test/forms.test.mjs` holds
that the name is true: what is named alike is alike, point for point.

**Not taken on**, and it should say so if asked: an entity that splits
in two, or two that become one; one entity in two places at once; an
entity that leaves and comes back with the same paint.

**Learned**

- Astra showed that keeping paint off the wind was not enough: with
  only that, a fast move still left the paint five body widths behind.
  The frame is what holds it.
- None of the five things first said to follow "with nothing added"
  did, whole.
- Dust was first built as a special case with its own number. It is
  now what happens to any paint nobody has a place for.
- A boat whose views had 9,175 to 16,679 particles came apart at
  every turn, however well the rest was carried. An entity's paint is
  its own (`paint` in the layers).
- Making every shared id "the same entity" took the wind from a
  mountain becoming a wave. Craig: "the mountain is not a wave
  entity." An id says whose paint a shape takes; an entity is who it
  is.

- Lengths inside an entity were the page's: how far a dab is nudged,
  how far a stroke slides, how much a wing's tip lags, how fast its
  water runs. Its shapes are made at the size it is going to, so told
  to grow it changed inside at once. Now they are the entity's own,
  written for the size it says it is itself at.
- Astra's second review, of the built thing, found six faults in it
  and three things Claude had said that were not so. Each fault was
  first held in a test that failed. Most came from one cause: two
  ways of saying one thing (whose paint, by id and by entity; where,
  on the page and inside the entity) with nothing to make them agree.

**The tests** (`packages/particle-game/test/entities.test.mjs`): it
holds together; moving changes nothing inside; nothing jumps; the
count is honest; a saved moment plays back the same; becoming another
picture; leaving keeps motion; unneeded paint drifts; a hand-over
goes by the wind. From Astra's second review: arriving in a moving
entity; no place given twice; a renamed shape; pairing by where it
was; lines not sent back; running speed while growing; a saved moment
of a growing line; paint from the ether reaching a moving entity.
Run them all with `npm test` in `packages/particle-game`.

## Tried and not kept

Each of these was built and looked at before it was dropped. The record
of each, with the numbers, is in
[engine-history-4.md](engine-history-4.md).

| | Why it went |
|---|---|
| Particles made of other particles, by recipe: joining in a point, and coming apart (decay) when nothing wanted them | Worked, and was the first thing built. But a change of scene held up to five times the particles it needed while things came apart and joined (29,087 against 6,098 from grass to cloud), took three times as long, and was hard to read. The people's colours had no recipe and could not be reused at all. Craig: "it's just easier, simpler to have just color particles." |
| A form made into a fixed set of dots, with a number for how many ("detail") | A long line came out beaded. A form is now asked for each point afresh, so there is nothing to set. |
| Forks only on trees where every way forks equally often | A point now runs one line of the tree at a time and passes on at its end, so the tree may be any shape. |
| A free particle taking the nearest well of any colour, its own or not | Gave the same counts as own colour first. Kept own colour first: otherwise particles swap colours when they have no need to. Decided 20 November. |
| Gravity (pull by the square of the distance) | Needed patch after patch, and never quite filled a shape. With nothing added, particles passed through the wells without settling. |
| Destinations given out when the scene changes | Worked. Replaced by particles picking their own wells, which needs no planner. |
| Many particles leaning to one well | Particles herded from well to well in a clump. Shapes filled slowly and did not finish. |
| A particle on its way turning to a nearer well | Could not happen once each particle picks a well nobody else has. |
| Simulated water: weight, and particles pushing each other | A cup of dots held water and poured it, but kept only a quarter of what was let in. Arrows do what was wanted, more simply. |
| A wingbeat as changes of scene, pose to pose | Soft, but particles swapped places at every change, and a full stroke took twelve seconds. Swing does it with each particle keeping its well. |
| Stiffness: wind pushing the particles of other shapes | Worked and was confirmed, then taken out once wandering was in: every particle already moves, and that is simpler. |
| A visible, drifting ether | Replaced by particles that appear near where they are needed and fade when they are not. |

## Not yet decided

- **Layers, and a shape that says its own space (a trial, 21 November).**
  A scene may be written as painted layers, each at a depth and moving
  as a whole (`demos/particle-game/layers.js`, played at
  `demos/layers/`). A layer becomes one ordinary shape, sliding by an
  arrow and rocking by swing, so no part above changes but one: in
  `game.js` a shape may now say how much space it takes up, where rule
  7 has the engine measure it. A painted layer says its paint and not
  the canvas round it. Without that, a wide and thinly painted sky took
  most of a scene's particles. Not yet decided by Craig: whether this
  goes into rule 7, and whether a layer is part of the rules or only a
  way of writing a scene. The record is in
  [particle-studio.md](particle-studio.md).

- **Forks with weights.** A point picks its way by even chance. A main
  channel with side streams would need a weight for each way.
- **Lines come out thin.** Measured by the space it takes up, a river is
  very little space however long it is. A density above 1 is the
  answer so far: the golden thread is at 3.
- **Flat pieces in a deep scene.** Dots made from a picture are flat;
  dots made from a 3D model are not.
- **The camera.** It now exists in the playground, outside the rules:
  it looks at a place, from an angle, from nearer or farther, and eases
  from one stop to the next. A scene may give it a list of stops. It
  moves no particle. Not yet decided: whether the stops belong to a
  scene or to a story, and whether the camera may follow a moving
  thing. With it, small figures under a big sky may now be possible:
  not yet tried.
- **Drawing.** A full landscape is at the limit of what a plain canvas
  draws smoothly.
- **What else swings.** Only a bird's wings have been tried. Grass
  swaying, breathing and a tail should be the same rule. A rabbit
  hopping is not: that is a whole shape moving, and stays open.
- **Marking the parts of a model.** The birds that swing were made by
  hand. Dots from a 3D model do not yet say which of them are a wing.
  For a painting this is answered (21 November, a trial): the doodle has
  a stroke for each part, and each dot is marked with the part it lies
  inside. A 3D model still does not say.
- **Small figures under a big sky.** A thing must be large to get
  enough particles to read, so a scene cannot yet be about how small
  its people are. This is the camera question again.
