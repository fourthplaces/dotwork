# The particle engine: the design as it grew on the afternoon of 20 Nov

Kept as written, in the order things were decided, including passages
later replaced. The current design is in [engine.md](engine.md) (the
engine), [particle-studio.md](particle-studio.md) (the studio) and
[engine-format.md](engine-format.md) (what a scene looks like and what
the AI does). The morning's record is [engine-history.md](engine-history.md).


Status: **design. Nothing here is built.** (20 Nov 2026)

A storytelling particle engine. An author describes in words what should
happen; an AI turns that into a scene description; the engine makes the
particles move. The particles are always there, and one scene flows into
the next.

The behaviour the engine must show, as scenarios to build and test
against: [engine-behaviours.md](engine-behaviours.md).

This document is the design as it stands. How it got here, including what
was tried and dropped: [engine-history.md](engine-history.md). The
vocabulary tested on five full scenes: [engine-scenes.md](engine-scenes.md).

## Decisions

Made by Craig. Everything below follows from them.

1. **The engine stands alone.** It is not a part of Dotwork and
   nothing from that book shapes it. A scene description and a clock go
   in; particles come out. It knows nothing of pages, audio, readers or
   any host. Dotwork is one host.
2. **Flow is the centre.** The engine should be best at movement: streams,
   currents, gathering and dispersing, one state passing into another.
   Figures, skeletons and walking are secondary and can wait.
3. **Scenes are choreographed from text.** Nothing responds to a reader.
   The same scene plays the same way.
4. **Only the particles matter.** No lighting, no shadow, no thing hiding
   another. The backdrop belongs to the host. Depth is shown by size and
   transparency.
5. **Particles are reused.** A particle carries on into whatever comes
   next. It can move in three dimensions, change colour, live and die.
   When more are needed, more arrive.
6. **The engine follows the clock it is given.** Pausing, seeking and
   pace are the host's business.
8. **A scene is a state, not a timeline.** A scene is a standing
   arrangement that goes on for as long as it is shown, at its own tempo.
   The engine has no timeline, no clock to be set, and no cues. A host
   says "now this scene", when a word is reached or a person clicks, and
   the particles go there from wherever they are. Pace comes from when the
   host asks. If the story is paused, the scene carries on.
7. **Meaning stays with the author.** The engine has settings such as
   tempo, colour and density. It has no idea of mood.

## In one sentence

> Particles persist and carry their own motion. A scene is a standing
> arrangement of things, which hold particles to a shape, and fields,
> which push whatever is in them. Showing another scene changes the
> arrangement, and the particles flow to it.

## The parts

### Particles

One pool, made once. Each particle has a stable identity, a position and a
velocity that carry from moment to moment, an age, a visibility, and the
one thing it belongs to. Nothing is created or destroyed while running.

Particles that no thing is using are asleep and not drawn, in the
**reserve**. A particle has no kind of its own: its look and behaviour
come from the thing it currently belongs to.

### Things

A thing is what the author names: the stream, the rock, the cloud. It has:

- a **count**: how many particles it asks for. If a scene asks for more
  than the pool holds, every thing is scaled by the same fraction and the
  shortfall is reported. What the view is looking at never changes who
  owns a particle;
- a **shape**: a few handles the particles keep to. A path, an outline, a
  blob, a solid, a line of written words, a traced sketch, a thread, or
  none. Each particle has a place on the shape;
- a **hold**: how long a particle takes to return to its place. None is
  loose (water, mist). About a second is soft (a cloud, grass). A fraction
  of a second is firm (a rock). A shape can hold some places more firmly
  than others (a root fixed, a tip free);
- a **material**: a named bundle of settings for how its particles behave.
  Water, mist, smoke, ember, dust, wind;
- a **look**: colour, size, glow and transparency, which may vary across
  the thing and with a particle's age;
- a **life**: how particles enter (a slow fade, a flash, a pop), how long
  they last, and how they leave;
- and it may **run**: move its particles along its own shape at a speed,
  as a stream does;
- and it may **block**: flows bend around it.

A shape is moved either by the author over time (it travels, turns,
becomes another shape) or by the world (a leaf carried on a stream).

**Riding on another thing.** A thing can be placed in relation to another
thing instead of in the frame: a boat on a river, a bird on a branch, a
nest in a tree. It may sit at a place on the other thing, travel along it
at a speed (upstream or down), or be carried by its flow or its surface.
When the other thing moves or is reshaped, this one comes with it. The
relation runs one way: the boat follows the river, and the river is not
disturbed by the boat. This is the one way things know about each other.

**Bones.** A shape can be a skeleton: a few lines joined end to end. Each
particle is attached to a place along one bone, and is drawn to it the
way any particle is drawn to its place. When the bones move, the
particles follow, closely or loosely according to the hold. A tree has a
trunk and branches; a bird has two wings; a figure has a spine and limbs.
This is the same mechanism as every other shape, not a separate system.

**Moves.** A move is a named way for a shape to move itself, supplied by
the engine, as a material is a named way for particles to behave: sway,
flap, fall, drift, turn, walk. Most are simple (one bend that follows the
wind, one angle that swings back and forth). Walking is the one large
one: many joints in step, feet that stay where they are planted.

### Particles up close: traits (proposed)

Raised by Craig (20 Nov): zoom into one particle. What are the atomic
ways it can behave, such that water turning to wind turning to smoke is
the same particle changing how it behaves?

A **trait** is one number a particle carries. A **material** is nothing
more than a set of trait values with a name. Becoming is every trait
easing from its old value to its new one, on the same particle.

How it moves:

| Trait | What it is | Low | High |
|---|---|---|---|
| Hold | How strongly it keeps to its place in a form | Free | Fixed |
| Weight | What gravity does to it | Rises | Falls |
| Carry | How much a flow or wind takes it along | Unmoved | Swept |
| Drag | How quickly it loses its own speed | Glides | Stops |
| Wander | How much it jitters on its own | Steady | Restless |

How it lives:

| Trait | What it is |
|---|---|
| Life | How long it lasts before it fades: forever, or some seconds |
| Rebirth | Where it comes back after fading: at a source, anywhere in its home, or not at all |
| Entering, leaving | How it appears and goes: slowly, in a flash, or at once |

How it looks:

| Trait | What it is |
|---|---|
| Colour | Its colour, which may change over its life |
| Size | Its size, which may change over its life |
| Glow | How bright |
| Flicker | How much its brightness wavers, and how fast |

The familiar states of matter are regions of these traits, not kinds:
solid is high hold; liquid is no hold, carried, falling; gas is no hold,
rising, restless; fire is gas that lives briefly and cools as it ages.

| Material | Hold | Weight | Carry | Wander | Life | Look |
|---|---|---|---|---|---|---|
| Water | None | Falls | High | Low | Forever | Pale blue, steady |
| Wind | None | None | High | Medium | Forever | Faint, small |
| Mist | None | Rises a little | Medium | Medium | Long | Soft, dim |
| Smoke | None | Rises | Medium | High | Some seconds | Grey, growing, fading |
| Fire | None | Rises fast | Low | High | About a second | White to gold to red, flickering |
| Ember | None | Falls slowly | Medium | Medium | Some seconds | Orange, dimming |
| Dust | None | Falls a little | High | Medium | Forever | Faint |
| Wood, stone, a body | Firm | Any | Low | None | Forever | Its own colour |

A particle also has a **place**: its spot on a form, if its thing has
one. Traits and place are separate. Water to wind changes only traits.
Wind to tree changes traits and gives each particle a place, so it flies
there and settles.

**Home.** A loose thing has a home: a region, by default the frame, or
the area of its doodle. A particle that leaves its home fades and is
reborn inside it, by its rebirth trait. This is what keeps wind and smoke
from drifting away, and it is the same mechanism as fire being reborn at
its source. (This answers the open question of where loose particles
live.)

Worked through:

- *Water, wind, smoke.* Water to wind: weight goes to none, wander rises,
  the look thins. Same particles, same places. Wind to smoke: weight
  goes to rising, wander rises further, life shortens to seconds, the
  look greys and grows. Now they are reborn in the home as they fade.
- *Water, wind, fire, smoke.* Wind to fire: weight to rising fast, life
  to about a second, rebirth at a source, colour by age, flicker on.
  Fire to smoke: slower, longer, greyer, flicker off.
- *Fire, water, smoke, wind.* Fire to water: life lengthens to forever,
  so rebirth stops mattering; weight flips to falling; carry rises; the
  colour cools. The flames sink into a stream.
- *Wind, rainbow, tree, person.* Wind to rainbow: places on an arc, hold
  rises, colour spread across the arc. Rainbow to tree: new places on the
  tree's bones, colour to the tree's. Tree to person: new places on other
  bones. From the rainbow on, traits barely change; the places do.

To watch for: a trait passing through the middle can look odd (weight
crossing zero leaves particles hanging, which may be lovely or may look
stuck); life going from forever to a second must stagger so they do not
all fade together; and the list must stay about this short. Traits that
would need a particle to know its neighbours (clumping, a surface) are
out.

### Fields

Pushes that exist in a region and act on whatever particles are there:
wind (with gusts), lift, gravity, swirl about a point or a line, a pull
toward or push from a point, turbulence, and a pull onto a plane. Fields
add up. A field can be limited to named things, and can ride on a thing.

Flow is worked out from the paths and the blocking outlines by formula,
so water speeds through a gap and bends around a rock. It is not a
solved fluid: eddies are shaped, not computed.

### Transfers

How particles change which thing they belong to. Three questions:

- **who**: all of a thing, a share, those in a region, those nearest;
- **when**: at once, at a rate, or as they arrive somewhere;
- **how they are received**: an awake particle keeps its position and
  velocity, and the receiving thing gives it a place in a fixed order so
  the shape fills in from where particles arrive. A particle from the
  reserve is placed and started while invisible, then fades in.

A fountain is a transfer from the reserve. Rain is a transfer from a
cloud. An explosion is a transfer to a loose thing, with a push.
Dissolving is a transfer to the reserve. Transfers happen within a scene;
moving between scenes is the algorithm below.

### Scenes

A scene is the things and fields that exist, with their settings. It has
no length. Shown, it runs until another scene is shown.

**Going to a scene** is the engine's one operation, and it is one
algorithm. A particle has no kind. It is not a water particle or a bird
particle; it is an actor, and it plays whatever part it is given.

1. **Stay.** A thing with the same name in both scenes keeps its
   particles, each in its place. Only its settings ease to the new values.
   Failing a shared name, things of the same kind (two boats, two trees)
   pair up, nearest first, and each pair is treated as one thing staying.
   A part pairs within its paired whole: a river's boat with that river's
   boat.
2. **Reuse.** Every other thing in the new scene needs particles. It takes
   them from the things that are leaving, nearest first, then from any
   that are resting, and only then wakes new ones. A thing may say what it
   comes from ("the bird comes from the rabbit"); then it takes those
   particles first, wherever they are.
3. **Leave.** A particle that nothing wants leaves the scene: it fades and
   sleeps.
4. **Become.** A particle that changes thing keeps its position and
   motion. Its look and behaviour ease from what they were to what its new
   thing asks.

Everything seen between two scenes follows from those four steps. A
stream becomes wind because the wind takes the stream's particles where
they are. Birds become trees because the trees take the nearest particles
and the birds are nearest. Nothing about streams, wind, birds or trees is
known to the engine.

How fast a scene takes hold is a setting of that scene (its arrival), and
of its tempo. Any scene can be shown from any other, at any moment,
including halfway through arriving somewhere else.

**What must be true** (in full, as scenarios, in
[engine-behaviours.md](engine-behaviours.md), section B):

- Showing the scene that is already showing changes nothing. Thirty
  copies of the same stream, shown in turn, are one undisturbed stream.
- No particle is created while another could be reused, and none sleeps
  while something wants it.
- If two scenes ask for the same number of particles, none appear and
  none vanish between them, whatever the things are called.
- A particle taken by a new thing sets off from where it was. Trees grow
  out of where the birds were.
- Ocean to clouds to wind to river, in any order, forward or back, or
  skipping: each is the same operation.
- Going from A to B and back gives A again: the same picture, though not
  necessarily each particle in its old place.

The resting state is not special. It is a scene like any other, with one
loose thing drifting, and it is what shows when nothing else does.

**Once, and ongoing.** Most of a scene is ongoing: a river runs, a storm
turns. Some things happen once, on arrival: a burst, a flash, a single
leaf coming down. A scene can say which. What happens once does not
repeat while the scene is held.

**A scene must be able to go on.** Because a scene has no end, anything
it uses up has to come back: rain that falls returns to the cloud, a
stream that leaves the frame re-enters it. A scene that would run dry is
reported as a problem.

What used to be a beat inside a scene is now simply another scene. A
stream that gathers, turns, splits and settles is four or five scenes
sharing the same named things, shown one after another by the host.

### The view

The world is three-dimensional and larger than the frame. The view has a
place, can turn and travel, and can follow a thing. Nearer particles are
larger; farther ones smaller and more transparent. "Flat" is the plane
field gathering everything onto one surface.

### Tempo

One setting on a scene or a thing that scales speeds, return times and
turbulence together. A calm stream and a torrent are the same scene at
different tempos.

## Promises

- **Nothing jumps.** Whatever happens (a beat, an interruption, a change
  of scene), a visible particle moves on from where it is. The exceptions
  are stated: a particle leaving the reserve is placed while invisible,
  and nothing else.
- **Any scene from any state.** Showing a scene works from wherever the
  particles are. There is nothing to seek to, because a scene has no
  timeline.
- **A scene settles to the same thing.** However it was reached, a scene
  held long enough looks the same, closely enough that an author sees
  what a reader will see. A still of a scene is a picture of it settled.
- **Bad input never breaks it.** Anything a scene gets wrong is reported
  in words an AI can act on, and the rest still plays.

## What the AI is given

The AI never addresses a particle. It writes scenes: things, fields and
transfers, in units a person can picture: seconds, frame-widths per second,
"below the cloud". Defaults carry most of it: "a stream" with nothing else
said should already look like one.

Where the vocabulary runs out, the AI may write a small formula for a
shape or a field: bounded, with no memory, unable to touch ownership or
other particles.

To judge its work it is given a strip of frames around a moment, and
counts: how many particles each thing got, how many arrived, whether a
source ran dry.

## What belongs where

To keep the boundary plain:

| | Knows about |
|---|---|
| **The engine** | Scenes: things, fields, and the four steps. Nothing else. |
| **The studio** | Everything the author works with: pages, text, a recording and its word timings, markers, doodles, entities, focus, the conversation. It turns all of that into scenes, and tells the engine which to show. |

The narration, the pages and the audio are the studio's convenience for
making and trying scenes. None of it reaches the engine. Anything else
that can say "show this scene" could drive the same engine with the same
scenes.

## There are no transitions

Decided by Craig (20 Nov). A transition is not a block to author, as in a
film editor. It is what the particles do when one scene's things and
fields give way to the next's. Going from any scene to any other is the
same operation, and it looks the way it does because of how the particles
already behave.

What a scene does own is its own arriving and leaving: how quickly its
things take hold, and how it lets go. Those are settings of the scene.

## What the engine exposes

A sketch, to be settled when it is built. The whole surface a host needs:

- `load(scenes)`: give it scene descriptions. Problems come back in words.
- `show(scene)`: go to this scene, from wherever things are.
- `still(scene)`: a picture of this scene settled.
- `report()`: how many particles each thing asked for and got, and
  whether anything would run dry.

Nothing else. No clock, no cues, no pages, no audio, no text.

## The small studio (being designed)

A host for the engine alone, unrelated to the Dotwork Studio. Its
purpose is to feel the engine and to learn what an AI can do with it.

- **The words are the scenes.** (Craig, 20 Nov.) There are no scene
  cards. The studio shows a passage of text; a marked word is a scene.
- **Select a word and you are there.** Selecting any word shows the scene
  that holds at that word (the scene of the last marker at or before it).
  There is no menu.
- **A scene starts where it is first changed.** Standing on a marked
  word, talking and drawing change that word's scene. Standing on an
  unmarked word, the first change makes a marker there: a new scene that
  begins as a copy of the one before, with that change. (Confirmed by
  Craig, 20 Nov.)
- The text can be anything: a real passage, or just a row of words typed
  to try things out. A scene is known by its word.
- **A recording, below the text.** With a recording attached there is a
  plain audio control under the passage: play or pause, the sound's
  shape, and the time. Play starts from the selected word and follows the
  voice; each marked word shows its scene as it is spoken. This plays the
  telling, not the engine: pausing leaves the current scene alive.
  (Dotwork already times words to a recording; that work is
  reused.)
- **Without a recording** there is no play control, only two ways to get
  one: record it there, by voice, or attach a file. Either way the words
  are then timed to it. Scenes are stepped through by selecting words
  until then. A recording can be made again at any time.
- **Pages.** A story is built a page at a time. A page is a passage of
  text with its own recording and its own markers. A new page is blank.
  What should carry on from another page is copied from it and pasted,
  and is then the same thing in both places. Entities belong to the whole
  story, so anything can be carried from page to page.
- **The recorder** is one slim row under the text, in four states:
  nothing recorded (a record button with no label, and "attach a file" as
  quiet text);
  recording (stop, the sound coming in, the time); just after (timing the
  words to the voice); and ready (play or pause, the sound's shape with
  the played part bright, the time, and a small menu for record again,
  attach a different file, and clear). Clearing removes the recording and
  its word timings; the text and its markers stay.
- **Page cards.** Under the text there is a row of cards, one per page,
  each with its title, which is edited there, and a card to add a page.
  The title appears nowhere else: the list of what is in the scene and
  the conversation do not repeat which page is open. Click a
  card to go to that page; the particles go to its opening scene from
  wherever they are, so jumping from page 1 to 3, or 3 to 10, is the same
  as any other change of scene. Cards can be dragged into a new order.
  Play runs through the page and on into the next.
- Talk with an AI about the chosen scene: what should be seen and how it
  should behave. The AI writes that scene's description.
- See what the AI wrote, and the engine's report, on request.
- Attach a sketch to the conversation.
- The pen is on the canvas, not in the conversation: one button beside
  the list of what is in the scene, top left, always within reach.
- **The loop.** A doodle is for the AI to interpret. As soon as one is
  drawn the AI makes its first reading of it, unasked, and the particles
  show it. The author selects the doodle and says what was meant ("more
  like a willow", "make it blow in the wind"), and the AI revises. Doodle,
  reading, talk, and round again.
- Draw on the scene with a pen. The strokes go to the AI with the
  message, as lines in the scene's own space, in the order and direction
  they were drawn. A line can be a path and its direction the way things
  flow; a circle can be where a rock sits. It is another way of saying
  what is hard to say in words.

**Where shapes come from.** Two sources, by what the thing is.

- *Flows* (a river, a current, a thread, wind) come from paths: the
  author's strokes, or paths the AI writes. A flow is a line with a
  direction, and a picture of one would not help.
- *Objects* (a tree, a rock, a bird, a figure) can come from a generated
  image. The author doodles a tree; the AI understands it as a tree, has
  an image of a realistic tree made, and the image is turned into points
  placed where the doodle was. Craig's lean (20 Nov) is realism for
  these, so objects have natural proportions and detail.

Each generated image is one thing, so the engine still knows which
particles are the tree. Things to hold to:

- The result is realistic in form, not a photograph. It is a few thousand
  points with no lighting and nothing hiding anything, so a realistic
  tree arrives as a detailed, pointillist tree.
- What to ask the image maker for: one subject alone, on plain black,
  bright and evenly lit, with a clear outline. Dark parts of a picture
  become no points at all.
- An image is flat and still. The tree can sway (held firm at the foot,
  free at the top), and a bird can travel, but wings do not beat and
  figures do not walk. That needs bones, which are deferred.
- It needs an image-making service beside the AI that writes scenes: a
  second service, some seconds and some cost per object. Which one is
  undecided.
- The AI can still draw simple shapes itself (a ring, a blob, a rock)
  without it.

The engine is unaffected. It takes a shape as plain data: a path, an
outline, or a set of points with colours. It does not know who made it.

### How the small studio is put together

Five steps, each made from the one before. Only the first is kept as the
truth; the rest can be made again from it.

1. **The sketch** is the source of truth. It is what the author put in:
   strokes on the scene, each belonging to an **entity** with a label
   ("tree", "water flowing", "wind") and whatever the author has said
   about it, in the author's words. A single instance can carry its own
   words ("this tree blows a little more").
2. **The reading.** The AI decides what each entity is and how it should
   behave: a flow, an object, a force, something still.
3. **The shapes.** A flow's path comes straight from its strokes. An
   object's strokes are its bones (the trunk, the branches, the limbs of
   a stick figure), and a realistic image made from the doodle gives the
   points, each attached to the nearest bone. A force's strokes give its
   direction and where it acts.
4. **The scene description**, in the engine's vocabulary.
5. **The engine**, which moves the particles.

What follows from that:

- **A layer is an entity.** Decided by Craig (20 Nov): they are one and
  the same. What looked like a layer ("the trees") is an entity with its
  instances in this scene. A group of different things ("the background")
  is an entity made of other entities. There is no separate idea of a
  layer.
- **Entities are the studio's idea, not the engine's.** In the engine
  every instance is a thing (`tree 1`, `tree 2`). The entity is what they
  share. Singling one out is one thing with a setting of its own.
- **An entity can be a force.** "This is wind" makes a field, not a thing.
- **Depth belongs to the placement.** "Mountains in the background" is an
  instance set farther away, so smaller and more transparent.
- **Talking changes the sketch, not the output.** What the author says is
  recorded against the scene, the entity or the instance, and the later steps
  are made again from it. So the author can always see why something is
  the way it is.
- **Made things are kept.** A generated tree stays the same tree until the
  author asks for another, so changing one entity does not disturb the
  rest.
- **The conversation has a subject**: the scene, an entity, or one
  instance, whichever is selected.

**Entities and instances.** The sketch, the source of truth, has three
levels:

- An **entity** is a definition, global to the project: a tree, a person,
  a rabbit, a wind. It holds its doodle (the bones), its label, the
  image made from it, and how it behaves by default.
- An **instance** is a particular one: this tree, the white rabbit. It
  has its own name. Dropping an entity on a scene makes an instance.
  Copying and pasting an instance makes another instance.
- A **placement** is that instance in one scene: where it is, how big,
  and any adjustment to its shape or its behaviour there.

Changing an entity changes every instance of it, except where an instance
has been adjusted. The engine knows none of this. It receives things with
names, as always.

**What an entity is depends on how it behaves.** The reading decides the
kind, and the kind decides the shape:

| Kind | Shape | Examples |
|---|---|---|
| A flow | A path, no bones | Water, a current, a thread |
| An object | Bones, with points from an image | A bird, a tree, a boat, a person |
| A loose body | A region, no bones | A cloud, mist, smoke |
| A force | None; a direction and a reach | Wind, lift |

**Entities within entities.** An entity can be made of others: a river
with a boat on it; a tree with a nest. The parts are placed in relation
to the whole (the boat rides on the river), so copying or moving the
river brings the boat. Unlike sagas and nested scenes, this does reach the
engine, through "riding on another thing" above: the studio flattens the
group into things, and the relation between them is kept.

A part is still an instance in its own right. The boat can leave the
river and ride on something else in another scene: the same boat, now on
the ocean. By the carry-on rule it is the same boat, and what it rides on
has changed.

**Which one is which, between scenes.** The author does not manage this.
A scene simply has some number of boats. Going from one scene to another,
boats pair up with boats, nearest first (the Stay step). A paired boat
carries on as itself, every particle on its bone. Boats left over in the
new scene gather; boats left over in the old one leave.

- One rabbit in each of two scenes: the same rabbit.
- One rabbit, then three: the nearest of the three is the one carrying
  on, and two more arrive. Going back, two leave.
- Delete a boat and add two new ones: the scene has two boats. Which were
  "new" does not matter; one of them will be the boat that carries on.

The author can pin it when it matters: "this one is that one". (Craig
confirmed carrying on as the default, 20 Nov. An earlier note numbered
instances across the project; pairing replaces that, because scenes have
no order and editing makes numbers arbitrary.)

**Changing what an entity is made of.** Where the author stands decides
how far a change reaches.

| Done where | What it changes | Reaches |
|---|---|---|
| Focused inside River: add a boat, delete the boat, redraw | The River entity | Every scene that uses River |
| On a scene: delete the river's boat | "The boat is not here" | That scene only |
| On a scene: put another boat on the river | A boat in that scene, riding on the river | That scene only |
| On a scene: reshape, or say how it behaves here | That placement | That scene only |

So on a scene the author can do anything to a river and its boats, and
none of it leaks into other scenes. Focus is the only way to change the
entity itself.

Pasting an entity into another scene keeps it linked: it is the same
River, and a change made in focus shows in both. To have a river that
starts the same and then goes its own way, the author makes it its own
entity (a copy that is no longer linked).

**Relabelling makes a new entity that remembers the old.** A label says
what a thing is, so it cannot differ from scene to scene for the same
entity. When the author pastes the River into another scene and calls it
"wind", it becomes its own entity, Wind, with the River's doodle as its
starting shape. The same happens to its parts: the boat relabelled as a
kite is a new entity, Kite, riding on the Wind as the boat rode on the
River.

The studio records where each came from, and passes that to the engine as
"comes from" (the Reuse step). So going from the first scene to the
second, the river's particles become the wind and the boat's become the
kite, by statement and not by the luck of being nearest. The author did
nothing but copy, paste and rename.

What is seen: the wind has the river's path, so its particles are already
where the wind wants them. They stop behaving as water and start behaving
as wind. The boat's particles keep their motion and ease into the kite's
shape and look. Going back is the same in reverse.

**Labels are just labels; what is tracked is where things came from.**
(Craig, 20 Nov.) Underneath, the studio keeps one fact about everything
in a scene: what it was copied from, if anything. A label only tells the
AI how to read the thing. The three cases between two scenes follow from
that one fact:

| What the studio knows | What happens |
|---|---|
| Copied, and still the same thing | It stays |
| Copied, then relabelled or redrawn into something else | It becomes |
| Nothing: one was deleted, another was added | Nearest first |

So copying a whole scene and then changing the copy is the natural way to
make the next scene. Whatever is left untouched stays; whatever is
renamed becomes; whatever is deleted leaves, and its particles go to
whatever was added nearest. If the author deletes the boat and adds a
bird near where it was, the boat turns into the bird. If the bird is
added far away and trees were also deleted, the bird may form from the
trees. To be certain, rename the boat instead of deleting it, or say
"the bird comes from the boat".

What is kept, in outline:

- Entities: each with its doodle, its reading, and its parts. A part is
  another entity and how it rides on this one.
- Scenes: each with its members. A member is an entity, where it is
  placed, and what is different here: parts hidden, shape adjusted,
  behaviour said, and anything else riding on it.

The studio flattens a scene into things, each tagged with its kind, and
hands that to the engine.

**Adjusting a shape.** A doodle is kept as a few curves with handles, so
it can be reshaped with a pen tool after it is drawn. Because the doodle
is the bones and the points are attached to the bones, reshaping does not
need a new image: move the bones and the points follow.

**A pose is a placement.** The same instance can be shaped differently in
two scenes: the rabbit sitting in one, upright in the next. Going between
those scenes, the engine eases the bones from one shape to the other, so
the rabbit stands up. Reshaping per scene is therefore also how things
are made to move from pose to pose, with nothing added to the engine.

**The same one, and another like it.** Because the same name means the
same thing, the studio has to keep two kinds of copy apart:

- *The same one in another scene.* A white rabbit that appears in every
  scene is one rabbit, defined once and placed in many scenes. Its
  particles stay its own while everything around it changes, because it
  pairs with itself from scene to scene. Call these the **cast**; nothing
  has to be declared to make one.
- *Another like it.* A second tree copied from the first is a new thing
  with its own name and its own particles.

**Becoming.** The rabbit turning into a bird is a scene where the rabbit
is absent and a bird is present that comes from the rabbit.

**Scenes within scenes.** A scene can contain another scene: "the river,
with the rabbit sitting". The studio flattens this before the engine sees
it, so the engine still receives one flat scene and the four steps do the
rest. If only the rabbit's part changes, only the rabbit changes, because
everything else kept its name. Nesting is the studio's idea, as entities
are.

**Sagas.** With no timeline, a run of scenes is just an ordered set, and
sets can sit inside sets like folders. A cast member can have its own
set of states (sitting, hopping, becoming a bird) that is used inside any
other. This costs the engine nothing.

A first test worth building toward: a landscape drawn and labelled by
hand. A river (flow), wind (force), a bank and mountains (still), trees
and grass (swaying), birds (travelling), and one tree singled out.

Not in that first test: a person walking. The figure can have bones from
the start, and stand, turn and sway. Walking is the move that takes real
work, so it follows once the simple moves feel right. On flat ground a
walk needs no touching; over uneven ground the feet would follow the
ground's line.

One real limit: particles are shared. A landscape of eight entities and a
dozen instances divides one pool, so a realistic tree may have only a few
hundred points. The author can say where the detail should go.

**Getting around** (Craig, 20 Nov).

- *On a scene*, selecting something and talking is about that instance as
  it is in that scene: where it is, its shape there, how it behaves there.
- *Double-click* an entity to go inside it. There the doodle is seen
  alone, and drawing and talking are about the entity itself: its bones,
  what it looks like, how it behaves by default. What is changed inside
  changes every instance, except where one was changed on its scene.
- This is **focus**. Focused on an entity, the screen is only its editor:
  the doodle, the conversation, and a short plain breadcrumb back
  ("Valley / River"). Nothing about where else it is used.
- *The same list at every level.* On a scene, a small panel lists the
  entities in the scene. Focused on an entity with parts, the same panel
  lists its parts (inside River: Boat). An entity with no parts has no
  panel. Each part can be focused in turn.
- *Come back out* by the breadcrumb.
- *Copy and paste* is how an entity gets from one scene to another: go to
  the scene that has it, copy, go to the other, paste. There is no shelf
  of entities to drag from. A rabbit pasted into a scene that had none is
  the same rabbit, because rabbits pair up between scenes.

So there is no switch for "this one or all of them". Where the author is
standing decides it.

**Two views of one scene.** *Sketch* shows the source of truth: the
doodles, their labels and their handles. *Particles* shows what the
engine makes of it. The author moves freely between them.

Sketches: "Particle studio, first sketches", copied into
[mockups/particle-studio](../playground/mockups/particle-studio/README.md). H (a scene, as particles),
I (a scene, as a sketch), J and K (focused on an entity) and L (marking a
word) show the studio as designed so far. D to G are the steps that led
there; A to C are an abandoned timeline idea.

## How a story is kept, so that pages can come and go

Raised by Craig (20 Nov): adding a page in the middle, removing pages,
adding and removing entities must not break anything, and things must go
on flowing. Both parts below are settled.

### Identity is carried by the thing

Every thing in a scene carries a permanent identity of its own, given
when it is first made. A copy of it in another scene carries the same
identity: that is what makes it the same thing. A relabelled copy gets a
new identity and a note of the one it came from. The author never sees
these; labels stay free ("labels are just labels"), and two entities may
even share a label.

Going between two scenes, the engine compares only those two scenes:

| The two scenes have | What happens |
|---|---|
| A thing with the same identity | It stays |
| A thing whose note says it came from one in the other | It becomes |
| Things of the same kind with no shared identity | They pair, nearest first |
| Anything else | Nearest first |

Nothing here depends on the order of pages, on which scene was copied
from which, or on any history. So inserting, removing or reordering pages
cannot break it. Any two scenes can follow one another and the result is
always defined.

(Earlier sections say "the same name" and "what it was copied from".
Read both as this identity. Copying is only how a thing comes to have the
same identity in two places; no link is kept between the scenes.)

### Pages are fresh

Decided by Craig (20 Nov), in place of two earlier ideas (a new page
opening on the last scene of the page before; markers keeping only what
changes).

- **A new page is blank.** It carries nothing over from any other page.
- **Things get from page to page only by being copied there.** Copy the
  mountains from page 1 and paste them on page 2: they are the same
  mountains, so they carry on across the turn. Paste them on page 3 as
  well and they run through all three.
- **A page added in the middle is a blank page.** If the mountains should
  run through it, paste them there. If not, they leave when the story
  reaches it and return after.
- **Every scene is whole.** A scene holds exactly what was put in it.
  Nothing is inherited, so nothing changes on one page because of an edit
  on another. Adding, removing or moving a page alters no other page.
- **A page starts a scene.** Each page has an opening scene, at its first
  word, blank until something is put in it. So turning to a page shows
  that page's opening scene. (This replaces the earlier note that a page
  turn means nothing to the host.)
- Within a page, markers work as before: standing on an unmarked word and
  changing something starts a scene there, beginning as the scene that
  holds at that word. (Confirmed by Craig, 20 Nov: within a page each
  marked word's scene flows into the next, and together they make up the
  page.)

This is safe because identity is carried by the thing (above). Whether
the mountains flow between two scenes depends only on whether both
scenes have them.

The trade, accepted: continuity is the author's to make. A mountain added
on page 1 is on page 1. A helper to paste something onto several pages at
once may be worth having later.

### One story, seen from both places

The pages, text, recording and markers in the particle studio are the
same ones the storytelling app has. They should be one set of pages kept
in one place, not two sets kept in step. That argues for the particle
studio being a way of working on a page inside the storytelling app, with
the engine still its own package. (Earlier lean: build it separately
first. With pages, text and audio now shared, a separate tool would mean
keeping a second copy of the story.)

## With a storytelling host

How the pieces connect when a story is told with it. The engine is still
alone; this is what a host does around it. Dotwork is the first
such host.

Three pieces, each knowing only the one below:

1. **The story** is text, with some single words marked. A marker names a
   scene. (Dotwork already marks words; today a mark may cover
   several and names a picture.)
2. **A particle project** is the entities and scenes made in the studio.
   One project serves a whole story or book, so the same cast and the
   same particles run through every page.
3. **The engine** is given the project's scenes and told which to show.

What connects them is one rule: **when the telling reaches a marked word,
the host shows that mark's scene.** Nothing else passes between story and
engine.

- The scene holds until the next marked word is reached. A passage with
  five marks is five scenes in a row, and the particles flow through them
  at the pace of the telling. This is where tempo comes from.
- Read aloud, "reached" is when the word is spoken; the timings Finding
  Light already has say when. Read by hand, it is when the reader gets to
  that line.
- Paused, the scene carries on.
- Jumping to another place in the text, the host shows the scene of the
  last mark before that place. The engine goes there from wherever it is.
  There is nothing to rewind.
- Before the first mark, and wherever the author marks a return to it,
  the resting scene shows.
- Turning to a page shows that page's opening scene. The engine is not
  told about pages; it is only told to show that scene.

**Making the next scene from the text.** Within a page, a scene started
at a word begins as the scene that holds there. Whatever the author
leaves alone stays; whatever is renamed becomes; whatever is deleted
leaves. A new page begins blank, and what should carry over is pasted in.

**A marker is one word.** Decided by Craig (20 Nov). A marker sits on a
single word and starts a scene. The scene holds until the next marker.
There are no spans and no ends. For something brief, mark the word where
it starts and the word where the story moves on.

In Dotwork this replaces the present player, its steps and its
timed score. The marks in the text and the word timings stay as they are.

## Deferred

Kept out until a scene asks for them. The design should not prevent them.

- **Heavy physics** (water that fills and pools, sand that piles, cloth).
  Because scenes are choreographed, these can be worked out ahead and
  played back as one more kind of shape. Live versions are not needed.
- **Walking**, as a move. Bones themselves are in. A walk cycle that
  convinces, with feet that hold their ground, is real work and comes
  after the simple moves.
- **Finding reference images on the web.**
- **Things that must sense each other** beyond a leaf on a stream.
- **Wiring into Dotwork**, and what becomes of its present player.

## Not yet known

- Whether the vocabulary is the right size. Five scenes were written out
  in [engine-scenes.md](engine-scenes.md) while scenes still had beats in
  time; the awkward places listed there mostly still apply. They need
  rewriting as states.
- Whether an AI writes it well from a sentence.
- How it feels. No one has seen it move.
- How many particles a phone can carry.

## Next

1. Review the five scenes.
2. Design a very small studio for the engine alone: text, an AI, the
   particles.
3. Build the smallest engine and that studio together. Flow only.
