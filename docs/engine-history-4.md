# How the rules of the game were reached (20 November 2026, afternoon and evening)

*This is [engine.md](engine.md) exactly as it stood at the end of 20
November, before it was cut down to the rules alone. It is the full
record of that day: every rule that was tried, in Craig's words where he
gave them, what each trial showed, and what was dropped and why. It also
still holds, further down, the engine as it was designed before that
evening, most of which the rules replaced. Nothing here is current
unless [engine.md](engine.md) says the same. Earlier history:
[the morning](engine-history.md), [the afternoon](engine-history-2.md),
[after the third review](engine-history-3.md).*

---

# The particle engine

Status: **design. Nothing here is built.** (20 Nov 2026)

A storytelling particle engine. It is given a universe and some scenes,
and told which scene to show. The particles are always the same
particles. They go from each scene to the next as themselves, and when
nothing is using them they drift.

This is one coherent statement of the rules, written after three rounds
of review. Parts marked **(proposed)** are the author's working-out of
something Craig asked for and have not been reviewed.

- How it got here: [the morning](engine-history.md),
  [the afternoon](engine-history-2.md),
  [after the third review](engine-history-3.md), and the outside
  [reviews](reviews/).
- The studio in which scenes are made, which is separate:
  [particle-studio.md](particle-studio.md).
- **Out of date until redone against this document:**
  [engine-format.md](engine-format.md) (scenes written down) and
  [engine-behaviours.md](engine-behaviours.md) (scenarios to test).

## Decisions

Made by Craig. Everything below follows from them.

1. **The engine stands alone.** It knows a universe and scenes, and
   nothing else: no text, audio, pages, readers or hosts. Nothing from
   any particular book shapes it.
2. **Flow is the centre.** It should be best at movement: streams,
   gathering and dispersing, one state passing into another.
3. **Scenes are choreographed.** Nothing responds to a reader.
4. **Only the particles matter.** No lighting, no shadow, nothing hiding
   anything. The backdrop is the host's. Depth shows as size and
   transparency.
5. **Particles are reused, and are always there.** What a scene does not
   use drifts in the ether.
6. **A scene is a state, not a timeline.** It goes on for as long as it
   is shown. The engine has no clock to set and no cues.
7. **There are no transitions.** What is seen between two scenes is what
   the particles do when one arrangement gives way to another.
8. **Molecules and entities.** There is one composable thing, the
   molecule. Every molecule may be given a colour, and nothing else: there is no
   size and no glow to set.
   A molecule with nothing going into it is a single particle of a fixed
   kind and shows what it was given. As soon as anything goes into it,
   its colour is worked out from its contents and what it was given is
   set aside. A particle keeps its kind for good. Molecules have no
   behaviour; entities, which are made of them, do. All the names are
   only labels; the engine knows none of them. (Craig separated "atoms"
   from molecules twice and folded them back twice. This rule, of 20
   November, keeps one thing and still stops a leaf's colour disagreeing
   with the water and green it is made of.)
9. **One behaviour underneath.** What happens between scenes is not a
   list of special cases. It follows from how a single particle behaves
   when something holds it and when nothing does.
10. **Meaning stays with the author.** The engine has no idea of mood.
11. **It runs on every modern smartphone.**

## The rules of the game (current; agreed 20 November, late)

This is the one list to read. It is what `demos/particle-game/` runs:
the clean version, written from this list alone, with the rules in one
file (`game.js`) and nothing else in it. `demos/particles-3d/` is the
exploration that led here, kept as it was. Everything below it on this page is the history of how it was
reached, and where that history disagrees, this is right.

The aim, in Craig's words: "to define ... a set of rules that when put
together produces some consistent behavior ... we're not looking
specifically for an outcome, but more an emergence of a carefully
defined set of rules that both you and I come up with." And: these are
behaviours of the building blocks, not hard rules about outcomes. "We
define this behavior, and the result is what we're talking about."

There is no gravity. Craig, proposing what replaced it: "if we have
these wells and we have a particle moving towards multiple wells and
it's pulled in one direction ... it gets more attracted the longer it
gets pulled to that well. And that creates a stickiness to that well ...
it's almost like the particles have their own preference." And: "There
is a function of attraction ... plus time in relation to the wells."

**1. Particles: what there is**

- A **single** particle has a name and a colour. It cannot be split.
- A **made-up** particle is a recipe of single ones. It is one dot, in
  the blend of its parts' colours unless given a colour of its own.

**2. Shapes: where things gather**

- A shape is a set of **points**. Each point is for one kind of particle.
- **Well.** A point that still lacks its particle is an empty well for
  the kind it lacks. A point for a made-up particle lacks each of its
  parts; while quite empty it will also take that particle whole.
- **Full.** A well is full when the particle that picked it has
  reached it.
- **Join.** When all the parts of a made-up particle are in its point
  together, they become it.

**3. Attraction: what moves things**

- **Lean.** A free particle picks one well: the nearest empty well of
  its kind that no other particle has picked.
- **Attract.** A particle is drawn toward the well it picked. The
  longer it has been heading there, the more strongly it is drawn.
  Nothing else moves it, apart from a little drag, measured against the
  well's own motion, so that it settles.
- **Wander.** Once there it is never inert. It roams a little around
  the spot where it settled, each in its own way, and farther for a
  less dense shape. (Craig: "having also a little bit of movement ...
  for all particles around their wells ... they kind of gravitate around
  them a little bit. Like the rabbit ... looks a little too stiff. They
  just become immobile, inert ... They just kind of move around their
  space." In one run a particle of grass moved about 0.03 in three
  seconds, and one of a cloud, which is half as dense, about 0.07.)

**4. Death and decay: what ends things**

- **Death.** When a shape goes, its wells go, and all attraction to
  them with them. What was in them is free.
- **Decay.** A free made-up particle that no well will take comes apart
  into its parts, promptly, each in its own moment.

**5. The ether: what keeps the books**

- The ether is not a shape. It gives and it takes, and it never
  competes with a shape for a particle.
- **Give.** What is already free on the canvas picks first, and the
  ether waits for parts that are about to come free. A well still left
  that nothing has picked, the ether supplies: one particle, out of
  nothing, close to the well that asked for it, seen only as it nears.
  (Craig: "The ether could also provide particles close to where
  they're being asked of, and so they don't necessarily need to be
  random. It's just that the ether provides everything needed for the
  scene." This did away with two special cases, where points on an
  arrow and points far off were supplied nearby while all others came
  from random places.)
- **Take.** A free single particle with no well left to lean to, it
  takes back. That one fades, at its own pace.

**6. Arrows: where things run** (Craig, added last on 20 November)

- A shape may have an **arrow**: a direction along it, and a **speed**.
  Speed is how fast things are carried along the arrow, in one measure
  for every arrow, however long or winding its path, and the same at
  every place along it. (Craig: "Wind has
  speed ... making it consistent. Like ... how much it's being pulled
  in one direction.")
- **Flow.** The shape's points travel along the arrow, and the
  particles that picked them are carried along.
- A point that passes the arrow's head starts again at its tail. The
  particle it carried is let go at the head, spent, and the ether takes
  it back. The point, empty again at the tail, is supplied afresh there.

- **A whole shape may travel** by the same arrow. A river's points are
  spread all along its arrow. A travelling shape's points are bunched
  together on theirs and keep their places beside one another as they
  go, so the shape crosses as a shape. (Craig: "could we ... have a
  whole object move in a direction? ... as well as being able to
  directionally flow the energy, we can also have the entities flow in
  a specific direction ... this cloud moves from this side of the
  screen to the next side.") At the head each point starts again at the
  tail, so a cloud leaving one side dissolves there and gathers again
  at the other.

Craig, deciding this over simulated water: "the behavior of physics
with water, I think you ... want to remove that and ... come up with
more flowy ... behavior. So the energy can follow these ... Particles
should behave consistently ... and we can direct particles to go
specific directions with these arrows. And that's ... what helps to
define ... these smooth animations, and so this river, for example, is
perfect." So there is no weight, no pushing, and no matter without a
skeleton in the engine. Things that run are shapes with arrows.

**7. Density: how present a thing is** (Craig; made a rule on 20
November after it was tried on wind, clouds and the river)

- Every shape has a **density**: one number, 1 for something like a
  rabbit, less for water, far less for air.
- The less dense a shape is, the more room it takes: its particles
  settle **farther from their wells**, and are **drawn to them less
  strongly**.
- The less dense, the **fainter** it shows.
- **How many particles** a shape has is its density times the space
  it takes up. Nobody chooses a count. A scene that would pass the
  engine's budget is thinned alike.

Craig: "There's like a solidity to the entities. So, water would be
less solid than a bunny rabbit. Air would be much less solid than
water." And: "the less dense, the more spacious it is ... air
particles, for example, should basically take up almost all the space."

How it sits with the other six parts, as Claude reads it:

- It adds no new mechanism. It is a number on a shape that scales
  things the rules already have: how strongly a particle is drawn
  (part 3) and how near its well it settles.
- It is local. A particle needs to know only the density of the well it
  picked.
- It belongs to the shape, not the particle, which keeps the earlier
  decision that particles have a name and a colour and nothing else.
  The same water can be a dense pool or a thin spray.
- Joining still works at low density, because the parts of a made-up
  particle share their point's settling spot: a cloud at 0.2 still
  completed 2,598 of 2,600 points.

Three things it does not settle:

- **How many particles.** Tried next, at Craig's word ("if air is not
  as dense, then it doesn't have as many particles. A rabbit obviously
  has more"): nobody chooses a count. A shape says where it is; how
  many particles it gets is **its density times the space it takes
  up**, and a scene that asks for more than a set budget is thinned
  alike. Space is counted in small cells, including the room its
  particles spread into. One run, calibrated so a rabbit has about
  3,600:

  | | Density | Space | Particles |
  |---|---|---|---|
  | Rabbit | 1 | 0.43 | 3,570 |
  | Cloud | 0.5 | 0.72 | 3,037 |
  | Air (eight wind lines) | 0.15 | 2.34 | 2,946 |
  | River | 0.6 | 0.13 | 630 |

  So air, though the thinnest, has nearly as many particles as the
  rabbit, because it takes up five times the space. Every scene still
  completed. Two faults: the river comes out thin (630, where it had
  1,800 by hand), because a narrow band is little space however long
  it is, so the measure is hard on lines; and moving the Density slider
  does not yet change the count, only the spread. Craig looked at the
  balance between rabbit, river and air and said it looks right, so
  this is now the fourth line of the rule above.
- **Faintness is a matter of drawing, not behaviour.** It is listed
  here because Craig's idea of density includes it, but an engine that
  drew differently could ignore it and behave the same.
- **Looseness.** The demo's Looseness slider does much the same job as
  density for the whole scene at once. With density a rule, it is a
  leftover.

**How density was arrived at** (the trial, in order).
"If we were to define swirls of lines that are kind of in the air and
... define ... that they're a little bit more weak, we can make ... some
really fun animations around wind ... There's like a solidity to the
entities. So, water would be less solid than a bunny rabbit. Air would
be much less solid than water. And so we can, based on the solidity,
define how many particles we want to include."

Tried in `flow.html` as two numbers a point may carry: how loosely its
particle is held, and how faint it is. With the number of points, that
makes three things a shape's density could set. Wind is eight lines in
the air, each with an arrow and one curl, few particles, in bunches
like gusts, drawn at 70% strength. A scene may now have several arrows
(wind and a river together).

What the trial showed: loose holding does not suit a line. At 2.4 times
the usual looseness the wind stopped reading as lines and became
scattered specks; it reads as wind held slightly tighter than usual and
made sparse and faint instead. So "less solid" for a thing that is a
line means fewer and fainter, not looser. For a thing that is a volume,
such as a cloud, looser may still be right. Not settled: whether
density is one dial or these three, and who sets it.

Craig then widened it: "there's a little bit of a how much these
particles are attracted to the wells ... because with wind it's very
spatial, it's very spacious. And this goes into the density of these
objects. So the less dense, the more spacious it is. And so, air
particles, for example, should basically take up almost all the space."

So density became **one number per shape** in the demo (1 for a rabbit,
0.6 for the river, 0.15 for air), and it sets three things together.
The less dense a thing is: the farther from their wells its particles
settle, the less strongly they are drawn, and the fainter they show.
Air at 0.15 spreads into a haze that fills the upper space and is
carried along its arrows. It no longer reads as lines in a still frame;
what says "wind" is that the haze moves together. That reverses
Claude's reading two paragraphs up, which judged wind by whether its
lines showed. How many particles a shape has is still set separately.

Clouds were then given a density of 0.5, and the page a Density slider
that scales every shape in the scene. One look at two clouds: at 1 they
are compact and bright with a clear edge; at 0.5 softer and wider; at
0.2 a pale haze with no edge. A cloud is not held by lines: it is
points scattered through a few overlapping rounded lumps.

**A whole scene** (Craig asked to see one: "a bunch of trees, maybe a
mountain, a bunch of clouds, throw in some air that's blowing by").
`flow.html` has a **Landscape**: a mountain of earth with snow on it,
seven trees with earth trunks and leaf crowns, grass, three clouds
crossing, and wind. All seven parts of the rules run together in it.
Counts came from density and space: about 7,300 for the mountain, trees
and grass (density 1), 3,100 for the clouds (0.5) and 2,900 for the air
(0.15), 13,400 in all, at about 5 milliseconds a frame.

Craig then asked for depth and ground: "the mountain looks like it's
very, very far in the distance ... the Z index would be really, really
good here ... dots that ... make up ... the land ... a little bit of a
landmass." And, seeing a first try: "the thing that feels a little
sparse to me is the land ... it's hard to distinguish between the trees
and the land." The Landscape now has a range of three peaks a long way
back, a plain of green with bare patches running to its foot at full
density, and tree crowns in a deep green of their own (a new made-up
particle, pine, with leaf's recipe). Two things were added to the
drawing, not the rules: what is far off is drawn smaller, and its
colour goes over toward the pale blue of distance. He also asked for
it to look photorealistic. It does not and cannot: it is a few tens of
thousands of dots in a dozen colours. What it has is depth. It now has
about 32,000 points and takes about 17 milliseconds a frame on this
Mac, which is the limit for smooth motion.

**Written again from this list** (Craig asked for the page to be
written cleanly from the rules, with the old one kept safe to point back
to, after an audit found about a third of what made it work lay outside
them). `demos/particle-game/` is that. It ran the first time, and every
scene carried over fills as before, so the seven parts are enough to
build from. What the rewrite changed in this list: *Prefer* and the
tie-break in *Full* were removed, because with one particle to a well
neither can happen; and "measured against the well's own motion" was
added to *Attract*, because without it nothing carried by an arrow ever
arrives. What it removed from the page: every special case, every count
chosen by hand, and the Looseness setting. What remains outside the
rules is a list of settings (how fast, how far, how many), all in one
place and named. See that folder's README.

**Stiffness: tried, confirmed, then taken out** (all on 20 November).
After Wander was added, Craig: "what we can probably do is remove ...
that force function where the wind's blowing through ... the trees and
causing them to jiggle, since we have this movement already. I think
the movement, the free moving particles ... is probably enough, and it's
simpler too." So there is no eighth part. Nothing pushes anything: what
runs along an arrow passes through other shapes and leaves them be, and
what keeps a scene alive is every particle's own wandering. It is no
longer in `game.js`; what follows is the record of what it was, in case
it is wanted again.

What stiffness was:

- Every shape has a **stiffness**, from 0 to 1, and it may differ from
  point to point: a tree's trunk stiffer than its crown, grass rooted
  at the bottom and free at the tip.
- **What runs along an arrow pushes the particles of other shapes it
  passes,** in its own direction, harder the faster it runs.
- The less stiff the point a particle belongs to, the harder it is
  pushed. **Nothing pushes it back but its own attraction to its
  well,** so each answers in its own way.
- A push builds and dies away; it does not start or stop at once.
- A shape with an arrow of its own can be pushed too: a drifting cloud,
  by the wind.

Craig: "if I look at the leaves of a tree or leaves of a grass and I
have an arrow going through them moving in one direction, can those
particles ... push the grass particles and cause them to jiggle a little
bit? Or even ... the skeleton, we can define a stiffness of that, and so
the branches of a tree, for example, could be less stiff than the trunk
... another zero-to-one variable." And: "something such as clouds might
interact with ... the wind ... because you have the arrow moving through
them."

**How it got to this.** The first version pushed the points, not the
particles, and added the push up in cells. Craig saw the result: "it
looks a little robotic ... I'm looking at the cloud, and there are ...
whole blobs of particles that are moving that are very stiff when the
particles themselves need to be interacting with the forces that are
moving against them." He was right about the cause: every point in a
cell got the same push at the same instant, so a cellful moved as one
block. Now the particles are pushed, the push is smoothed from place to
place, each point's particles answer a little differently from the
next, and what brings a particle back is the attraction it already had.
A **springiness** setting says how much a pushed particle bounces
before settling. He then asked for it to be "really gentle", finding it
"very, very, very jerky", and for the wind to be slower: pushes now
build and die away over about a second, springiness is low, and the
wind's arrow is 0.3 where it was 0.7.

One unsteered run at those settings: over grass, about 300 to 450 of
3,200 particles were off their spot at any moment, by about 0.017 on
average and 0.04 at most; in two clouds with wind passing through,
about 0.02. Scenes with no arrow were untouched. Whether that reads as
gentle or as too little is for Craig's eye; a Push control on the page
scales it.

**Why the wind looked wild** (Craig asked; found by measuring). Speed
had been evened out across arrows but not along one: a point moved a
fixed share of its arrow each second, so where the path doubled back in
a curl it covered far more ground in the same time, and whipped round.
The wind's particles varied in speed three and a half times as much as
the river's. A point now moves a fixed distance each second wherever it
is on its arrow, which is what "speed" was meant to say. The variation
fell by about a third with the curl as it was; the rest is loosely held
particles swinging round the bend, and the curl was made smaller for
that.

On speed, which Craig asked after ("do we have ... a flow speed for the
direction of these particles?"): yes. It is the speed of the arrow, in
part 6, set for each shape, in one measure for every path. Wind is 0.3
and the river 0.25 in the scenes as they stand; either can be anything.

**Many may lean to one well** (Craig, after Claude said the version
with one leaner per well was closer to a matching algorithm than to
emergence): "let particles lean into wells that others have already
leaned into. You could have 20 particles leaning into one well, and
that's fine. But once that well is filled up, that particle needs to go
somewhere else. It's still free." The Lean and Full lines above are
that. What it did, in one unsteered run:

- **Herds form.** Particles let go from a filled well are all in the
  same spot, so they all lean to the same next well, and travel as a
  clump from well to well, filling one at a time. Up to 775 particles
  were leaning to a single well.
- **Shapes fill much more slowly, and had not finished.** A cloud was
  at 52% after 4 seconds, 80% after 10, 85% after 16. Grass was at 60%
  after 16. (With one leaner per well: 95% at 4 and 100% at 10.)
- **Belonging held.** Nothing that had settled left.

This is behaviour nobody wrote, which is what was asked for.

**Back to one particle per well** (Craig, having seen it): "an article
picks one well to go to. The particle picks the well. And actually, this
might simplify it because ... we already know what particles go
together and we just move them in place. This changes ... the
randomness aspect of this, and basically, we just calculate the closest
particle to each of the wells and then just pick one. By distance."
So the Lean and Full lines above are as they were before the herding
trial, and the page is back to that version. It is a matching by
distance: simple and dependable, and by Claude's account the least
emergent of the versions tried. The herding version is not kept in the
page; it is described here.

**What was not written and happened anyway** with one leaner per well,
the version before (one unsteered run):

| | |
|---|---|
| Shapes complete | Cloud, grass, two clouds, and a rabbit beside grass each reached 100% of their points: about 95% by 4 seconds and all by 10. |
| Belonging | Once settled, nothing leaves. Of 2,400 settled cloud particles, none left its well in five seconds; of 2,380 in grass, none. |
| Nothing wasted | The count of particles came back to exactly the number of points each time. Going from cloud to grass, almost all the cloud's water went into the grass (at most 20 water particles were being taken back at any moment) while its snow was taken back. |
| Two of a kind share | Two clouds filled evenly, 1,300 points each, from whatever was nearer. |
| Emptying | Going to nothing, everything was taken back within a few seconds. |

**In the demo but not behaviour** (there so it reads, or runs): a colour
of its own shifts to the blend before a particle comes apart and back
after it joins; each particle settles a little off its point's centre
and drifts there, by the Looseness setting; attraction is not allowed
to grow without limit; and "nearest" is found by looking close by
first and then at a handful from anywhere.

**Who said what.** The five parts; wells; attraction that grows with
time, as the particle's own preference; one particle to a well, picked by distance;
death freeing resources at once; and the ether as the keeper that
provides and takes back and does not compete, are Craig's. The wording,
Join, Prefer as a comparison, and "each in its own moment" are
Claude's.

**How this was reached, the same evening.** Gravity (pull by the square
of the distance) came first and needed patch after patch. With a tie
to hold what was caught it filled to about 99%; with no tie, to about
97% and restless; with depth alone and nothing added, a cloud stuck at
16%, because particles passed through the wells without settling. That
failure is what attraction growing with time replaced.

**Open.** The ether, and "nothing else is leaning to", both need to
know more than what is beside a particle; whether that is acceptable in
a Game of Life is not settled. Capacity (a point holding several
particles) was discussed and not tried. With attraction this sticky,
the restlessness and the trading between overlapping shapes seen under
gravity are gone; whether any of that is wanted back is not settled.

## Next layer, begun: movement, skeletons and matter (late 20 November)

Not part of the rules above yet. What was said, and one test.

**Wells can move.** Craig: the wells "can actually dance around a little
bit. That seems to me like another function downstream." If a well
moves, its particle follows; no rule above changes. How a shape moves is
"something that the AI comes up with. The user may ... talk to an AI to
describe how they want a shape to behave. And the AI would describe that
behavior."

Claude proposed a small fixed set of motions for the AI to write in
(sway, drift, breathe, flow, tremble, travel), then, when Craig raised
physics ("if we define water ... that would be a physics, right?"),
separated three things: **motions** a shape does itself, **forces** the
scene applies (weight, wind, heat), and how far a shape **gives way**
to forces. None of this is decided.

**Nothing is solid.** Craig: "nothing really is solid. It's just a
matter of ... the forces at play that make them behave a specific way
... Atoms aren't solid." Atoms attract a little way off and push apart
up close; solid, liquid and gas are what that gives at different
amounts of jiggle.

**Skeleton or no skeleton** (Craig's resolution of how a few thousand
dots can keep a shape): "There are some parts of this engine that hold
their shape, and that shape is held through the skeletons that we have
defined. Some parts of this world do not have a skeleton. For example,
water. Water holds its shape because it is contained within a thing. So
we create a thing with a skeleton and then we put the water in."

So the wells stay as they are: a shape's points are its skeleton. What
is new is matter with no points at all, moved only by forces and by
other particles.

**Tried** in `demos/cup-and-water/` (flat, throwaway). Two behaviours
were added to what the wells page has: everything is pulled downward,
and two particles that come very close push each other apart. A cup of
earth dots held by points kept water dots in, lost none at a 45 degree
tilt, began to pour at 80, and was empty by 120, with 129 of its 142
particles landing in a bowl below. Nothing told the water to pour.
About 40% of the water trickled in at the start did not stay in the
cup; whether it splashed out or leaked through was not worked out.

**Dropped.** After seeing both, Craig chose arrows over physics (part 6
of the rules above). `matter.html` is gone, replaced by `flow.html`,
which is the wells page plus arrows and nothing else. The flat
`demos/cup-and-water/` test is kept as a record of what was tried. What
follows in this section is that record.

**Then in three dimensions.** Craig: "it's really hard to visualize the
direction of this if it's kind of done in isolation ... fork, copy what
we have built, use that as ... a good baseline, and then continue
working from there." `demos/particles-3d/matter.html` is a copy of the
wells page with three behaviours added:

| | |
|---|---|
| Loose | A scene may hold so much of a particle that has no wells at all. The ether lets it in at a place, a little at a time. |
| Weight | What has no well is pulled downward. A well carries the weight of what leans to it. |
| Push | A loose particle and any other that come very close push apart. One settled in its well does the pushing and is not itself moved. |

One unsteered run:

- Every scene from the wells page still completed (cloud 2,400 of
  2,400; grass 2,380 of 2,380) with the new behaviours present.
- **A cup of 3D dots held water.** A pot of earth points filled itself
  from the ether, then held about 109 water particles: that is all it
  has room for, each particle keeping a distance from the wall and from
  the others. Tilted to 45 degrees it lost 2. At 85 it poured; at 110
  it was empty, with about 70 caught by a bowl below.
- **Order matters, and nobody wrote that.** Let in at once, the water
  fell straight through, because the cup had not gathered yet. The
  scene now waits five seconds before the water comes.
- **Rain lands on things.** Falling water slowed on the rabbit (46
  particles at one moment) and ran through the grass almost untouched.
- It ran at under 2 milliseconds a frame.

Claude's choices here, not Craig's: a settled particle is not moved by
pushing (a cup soft enough to be shoved by its water sagged and could
not hold it); weight acts only on what has no well; and loose matter
left over from one scene is not reused by the next.

**A skeleton with an arrow** (Craig, on seeing the cup): "I don't
suspect it might be easy to get the water to behave ... It should feel
pretty smooth, almost like energy ... We define a skeleton for something
like the river, and then we define ... a direction of where energy flows
to. So if the skeleton is a river and ... we define an arrow, we know
that the particles flow that way in general, and so they all behave the
same way. They may look like water, but we're just ... doing things our
own way." And: "these skeletons can have arrows attached to them, and
... once it gets to the end of the arrow, it decays. And then, when a
particle decays, then new ones come in from the start of the arrows."

Added to `matter.html` as one behaviour:

| | |
|---|---|
| Flow | A shape may have an arrow. Its points travel along the arrow, and what leans to them is carried along. A point that passes the arrow's head starts again at its tail; the particle it carried is let go there, spent, and the ether takes it back. The point, empty again at the tail, is supplied afresh, there. |

One unsteered run of a river of 1,800 points: particles ran along the
arrow at the points' own speed, about 90% of points had their particle
with them at any moment, around 530 spent particles were fading beyond
the head, and the same number were arriving at the tail. A rabbit beside
the river filled as usual. Under 2 milliseconds a frame.

This is the usual way artists make water, as opposed to the way
engineers simulate it: particles carried along a flow that someone
drew, with no particle pushing on another. It cannot pool or splash. It
is smooth, cheap, and does exactly what the arrow says.

Two things Claude added: drag on a carried particle is measured against
its point's own motion, not against still space (otherwise it trails
too far behind to ever arrive); and a spent particle never leans again
(otherwise it would fly back to the tail to be reused).

**The cup leaks.** A clean run of the 3D cup with 120 water particles
let in kept only 33. Whether they splash over the rim or pass through
the wall is still not worked out. Pouring what stays works.

Open: where water with no skeleton comes from and how much (the tests
just let it in above the cup); what keeps it alive, since by the rules
above a free particle with no well is taken back by the ether; whether
this belongs in three dimensions, where neighbours are costlier to
find; and whether pushing apart is a property of a kind of particle or
of everything.

## The ten rules (earlier on 20 November; superseded by the list above)

Ten rules, as they stood after a day of trying them in
`demos/particles-3d/`. Where anything further down this page disagrees,
these are newer. Rules 5 and 10 were added by Claude and not objected
to; the rest are Craig's.

**What there is**

1. **Single particles.** Each has a name and a colour. It cannot be split.
2. **Made-up particles.** Each is a recipe of single ones (leaf is two
   green and one water) and is one dot. Its colour is the blend of its
   parts, unless it is given a colour of its own.
3. **Every dot on show is one of these.** Nothing else is ever drawn,
   and there is no drifting ether to see.

**Shapes**

4. **A shape is a set of places, each wanting one particle.** One force
   pulls each particle toward its place and keeps it there. Particles
   gather around the places. Nothing is solid.

**Going from one scene to the next**

5. **Keep.** A particle the next scene wants as it is moves to a new place.
6. **Die.** Everything else comes loose from its shape, and each made-up
   particle then splits into its parts. One with a colour of its own
   first shifts to the blend of its parts, so the split is no surprise.
7. **Reuse.** Parts the next scene needs go to it.
8. **Fade.** Parts nothing needs fade out.
9. **Appear.** Whatever is still missing is pulled out of thin air: it
   starts at a random point, invisible and already moving, and is as
   visible as it is near to its place.
10. **Join.** Parts that meet at a place become the particle they make,
    in the blend of their colours, which then shifts to its own colour
    if it has one.

The rules name no particular thing. Grass turns into cloud because leaf
and mist both hold water; a rabbit gives up water the same way, since
fur's recipe has water in it too. What flows into what is decided only by
the recipes.

**Colours of their own** (Craig, 20 November). "The sum of the parts may
be completely different colors than the particles that make them up. We
can have the default color be something that is computed." And, so that
a split is not a surprise: "transition the explicit color over to the
sum of the colors that make it up, and then splitting that apart ... You
can kind of see the transition from fur to the sum to the splitting
apart, and then it just decays like we have." This reverses the older
rule below that a colour given to a made-up particle is "kept but not
used". Several particles may share one recipe and differ only in colour
(Craig: "maybe we use this as a color palette"); the rabbit in the demo
is dark fur, fur and pale fur, all two snow, one earth, one water.
Claude's advice, not a rule: keep recipes to a few parts, since every
part becomes a dot when the particle dies.

**How a colour shifts.** Craig found the first version abrupt (a
straight line in red, green and blue over 0.9 seconds) and asked for a
proper colour transition. In the demo a shift is now a straight line in
OKLab, a colour space built so that even steps look even, eased so it
starts and ends slowly, over about two seconds.

Not covered by these rules yet: more than one shape at a time, each
with its own settings; recipes made of other recipes; and how long each
step takes.

## The building blocks (Craig, end of 20 November)

Craig stepped back from the rules above to name what they are built
from. His words:

"There is a global force ... Entities provide points in space where
particles may gather. And this force is what brings particles together.
The entity is what holds these particles. Once the entities die, we go
through our decay transition. That decay frees up particles in space for
a period of time. If there's another entity that ... can reuse those
existing particles, then we do that. All these are like little building
blocks I would like to figure out for our engine. So defining force, it
would be a building block. These composable particles are a building
block. Entities that are like gravity wells are a building block. Decay
is a function that plus force in entities creates some interesting
effects. So, all this stuff should kind of fit together."

Four blocks, then:

| Block | What it is |
|---|---|
| **Particles** | Single ones, and ones made up of them by recipe. |
| **Entities** | Points in space where particles may gather. "Like gravity wells." |
| **The force** | Global. What brings a particle to a point. |
| **Decay** | What happens to particles once their entity dies: they are freed for a time, and what is not reused goes. |

How Claude proposes they fit, for Craig to confirm or change:

- A particle is at any moment either **claimed** (a point of a living
  entity wants it) or **free** (nothing does).
- **The force acts only on a claimed particle**, pulling it toward its
  point: harder the farther away, with drag so it settles. Arriving and
  being held are the same pull.
- **"The entity holds" and "the force brings" are one mechanism.** The
  entity supplies where; the force supplies the pull. So an entity's
  death needs no rule of its own: its points are gone, there is nowhere
  to pull to, and its particles are free.
- **A free particle feels no force.** It keeps the motion it had, slows,
  and decays: a made-up one splits into its parts, which are free in
  turn, and in the end what is free fades.
- **A new entity's points claim** a free particle of the kind they want
  if there is one, and otherwise one from the ether, which starts
  invisible at a random point. Once claimed, the force is on it.

Open:

- **Does a well pull only what it has claimed, or anything suitable
  nearby?** The demo claims first, then pulls. A true gravity well would
  pull everything near it, and two wells would fight over a particle.
- **When is a claim made?** In the demo, at the instant the scene
  changes: the cloud reserves the water in a leaf before the leaf has
  split. The purer version is that a point claims a part only once
  decay has freed it; that needs a rule for how long a point waits
  before taking from the ether instead.
- **One strength for everything** follows from "global". Then a firm
  thing and a loose thing differ in some other way, not in force.

### No claims: wells pull by nearness (Craig, same evening)

Craig rejected the "claimed" idea above. His words:

"I don't think there should be any 'claimed' particles. My immediate
sense is if, for example, we have two clouds and we have particles in
space, they gravitate, there's a little bit of a gravitational pull. So,
if we have one particle that's closer to one cloud, then that particle
goes to that one cloud. So there's an element of distance. Which I
suspect may create interesting effects too. So, we have a water particle
that is used maybe for grass and for a bunny. And ... depending on where
the grass is, it will pull those water particles from thin air, and same
with the rabbit ... it just really depends on the proximity of where
that dot is in space. And suppose there is a rabbit ... that is
materialized, as well as grass that is materialized in a similar space.
Both should be tugging at water particles that may be somewhere in the
ether. And depending on ... the distance between the particle and where
that grass is, for example, the pull may go in either direction. And
then those particles combine again into those larger parts."

So this replaces the first three points of Claude's proposal above. As
Claude understands it, to be tried before it is trusted:

- **A point that still wants a particle is a well** for that kind of
  particle. It pulls every free particle of that kind, more strongly the
  nearer it is. This is real gravity's shape, where the earlier pull was
  the reverse.
- **Nothing is assigned ahead.** A free particle feels every well that
  wants its kind and goes where the pulls add up, usually to the
  nearest. Two entities wanting water tug at the same water.
- **A particle that reaches a well is caught.** That point is then full
  and stops pulling, and it holds what it caught. (Without this, every
  water particle would pile onto one point.)
- **Parts caught at one point combine** into the made-up particle.
- **The ether is free particles too far from any well to be seen.**
  That keeps "as visible as it is near", and it means fading out is
  going back to the ether, not ceasing to exist.

**Tried** in `demos/particles-3d/wells.html` the same evening. Craig, on
what is being looked for: "we're not looking specifically for an
outcome, but more an emergence of a carefully defined set of rules that
both you and I come up with. So, if it behaves a little bit differently
than expected, then that would be totally fine."

The rules that page uses, all of them:

| Rule | What it says |
|---|---|
| Well | A point that lacks a particle is a well for the kind it lacks. A point for a made-up particle lacks each of its parts, and while quite empty also wants the whole. |
| Pull | A free particle is pulled by every well of its kind, by the square of the distance, as gravity pulls. It goes where the pulls add up. |
| Drag | Everything moving is slowed a little, always. |
| Catch | A free particle within reach of a well is caught. The point holds it and no longer lacks it. |
| Join | A point that has caught all its parts has the one particle they make. |
| Death | When a shape goes its points go, and what they held is free, moving as it was. |
| Decay | A free particle no well wants decays: a made-up one shifts to its blend and splits; a single one fades into the ether. |
| Ether | When wells want more of a single particle than is free, the ether supplies the difference, invisible, at random points. It is seen as it nears what pulls it. |

What came of them, run with nobody steering (one run each):

| From, to | Half full | Nearly full |
|---|---|---|
| Nothing to a cloud | about 2 s | 99% at 8 s |
| Cloud to grass | about 5 s | 98% at 14 s |
| Grass to two clouds | about 4 s | 99% at 14 s |
| Two clouds to a rabbit and grass | about 5 s | 99% at 18 s |

- Shapes do fill, and fill from wherever particles happen to be, not
  evenly. The last few per cent take as long as everything before them:
  the last wells are few and pull weakly.
- Two clouds side by side filled about equally (1,280 and 1,288 points
  of 1,300 each), each from the particles nearer to it.
- Nothing was told where to go. A leaf whose grass was gone drifted,
  split, and its water went to whichever cloud point caught it.

What had to be added to make it work, and is not a rule Craig gave:

- **Holding is firmer than pulling.** Once caught, a particle is kept by
  a strong, short tie to its point, not by the gravity-like pull. With
  only that pull, held particles would wander.
- **A least pull.** Pure inverse-square pull leaves a far particle
  almost still, so the pull is never allowed below a small amount.
- **Far wells are added up in lumps**, for speed. The first attempt
  lumped near ones too, and particles settled at the middle of a lump,
  between wells, and were never caught: the cloud stuck at 93% and the
  grass at 58%. Near wells are now felt one by one.

**Hold is a rule** (Craig, asked whether it should be): "what's caught
firmly is by the combination of ... particles. So in that sense, yes."
So the firm hold belongs with combining: particles that have come
together are bound. Claude's question, not yet put to him: a point that
wants a single particle (a band of water) has nothing to combine with,
and the demo holds it firmly all the same.

**Two of the same thing in one space** (Craig): "if we have ... two
clouds that are in the same space, I suspect that because they are the
same entity, they might just merge into one another." Under these rules
they do, and for a plain reason: a well does not know which shape it
belongs to. Two clouds are only two sets of points, and where they
overlap they are one set. Nothing in the motion ever asks whose a
particle is. The wells page has an "Overlapping clouds" scene to look at
this.

### What holding means (Craig, same evening; this settles it)

Asked what should hold a caught particle, Craig: "particles are held,
quote unquote, by gravity to that specific shape. What holds a particle
firmly is the combination of other particles, so that cannot be split.
So a dark fur particle cannot take the water particle of a leaf. And so
there is some stability baked into this. However, if we have two rabbits
come onto the scene ... they might ... merge together. Or they might
just kind of exchange particles. There would still be the shape held by
the rabbit that would still act like gravity. And so I suspect that it
would still maintain most of its particles. But I also want to be clear
that it's gravity that holds the shape of the rabbit together. And so,
where it might get a little bit strange is if we have, for example,
grass closely packed together, that might cause the ... particles to
move around."

So there are two kinds of holding and no third:

- **Gravity keeps a particle in a shape.** Nothing is tied to a point.
  A particle stays in a point because that point's pull is the nearest
  and so the strongest. A stronger pull can take it.
- **Combining is the only firm hold.** Parts that have become a made-up
  particle cannot be pulled out of it. Only decay splits it.

This removes the "Catch" and "Hold" rules in the table above, which
took a caught particle out of play. In their place:

| Rule | What it says |
|---|---|
| Full | A point is full when what it is for is in it. A full point pulls only what is in it; an empty one pulls from everywhere. |
| Bind | When all the parts of a made-up particle are in its point together, they become it. Nothing can pull a part out again. |

`demos/particles-3d/wells.html` now runs this way. One run, unsteered:

- Shapes still fill: a cloud to 95% in 8 seconds and 97% in 14; grass
  to 93% in 14 and 96% in 22; two overlapping clouds to 98% in 12.
  A little less complete than with the tie, and never quite finished:
  a few hundred particles stay loose around a shape.
- **Shapes are restless, as Craig expected.** In a settled cloud, over
  five seconds, 184 particles left the point they were in. In settled
  grass, 653 did. (Many more were counted as changing point without
  really moving: where points sit closer together than a point's
  reach, which point a particle is "in" is a matter of bookkeeping.)

Claude's notes: a point's pull on what is in it is treated as a spring,
which is what gravity becomes very close in; and a particle that was in
a point a moment ago is preferred by that point, so two points do not
pass one back and forth. Neither is a rule Craig gave.

Still open: how long is too long for the last few per cent.

### The atomic parts, as a Game of Life (Craig, late 20 November)

Craig asked that the engine be treated "almost like the Conway's Game of
Life type ... exercise": a few rules, defined together, with the
behaviour left to emerge and judged by eye. He named the parts:
particles, shapes that act like wells, force, and decay. Then the fifth:

"If an entity needs anything that doesn't already exist, it should be
able to pull those elements from the ether. I think the ether is like an
infinite well of basically providing anything that the canvas needs. But
we want to use the elements that already exist on the canvas, which is
where the decay function comes in. This is where, as soon as something
dies, we let it decay immediately. Allow for the elements to be pulled
out of it immediately. Or we'll say the death means that the resources
are immediately available. And so if ... a new entity comes on screen
and it's looking for available resources, it ... looks to what's already
there, tries to pull that out, which also is basically part of the decay
function as well. ... And anything else that might be necessary that
isn't already decaying gets pulled out of nothing."

The five parts, as Claude now understands them:

| Part | What it is |
|---|---|
| **Particles** | Single ones; and made-up ones, whose parts are bound while the particle is alive. |
| **Shapes** | Sets of points. Each point is a well for one kind of particle. A full point pulls only what is in it. |
| **Force** | One pull, falling off with the square of the distance, plus a little drag. |
| **Decay** | A particle is alive while it is in a point. Once it is not, it is dead, and its parts are free to be pulled out of it at once. Being pulled apart is the decay. What nothing pulls out fades. |
| **Ether** | Not an entity, but it gives and takes like one. It is an endless supply for empty points, and it pulls back whatever no point pulls harder. |

This changes two earlier things: there is no waiting before a dead
particle can be used (the split timers go), and the binding of a made-up
particle lasts only while it lives.

Three rules for the rules, proposed by Claude and agreed in spirit by
the Game of Life framing: **local** (a particle acts only on what it
feels where it is, never on a count of the whole scene), **the same for
all**, and **no clocks** (things happen by chance per moment, not after
a set time). The wells page as it stood broke all three: decay switched
on by a scene-wide count, splitting ran on timers, and the ether added
particles in batches every 0.3 seconds. Craig saw the result as decay
"chunking".

**The ether also takes** (Craig, next): "once it's dead, everything gets
pulled out of it. And so ... it goes either two ways, an entity pulls
the resources out of the particles, or the ether pulls the resources out
of the particles. So it's either one of two directions. The ether is
sort of like this non-entity."

So fading is not a rule of its own: it is the ether pulling. Every part
of a dead particle goes one of two ways, to a point or to the ether. As
Claude would state it locally: the ether pulls on everything, everywhere,
weakly and evenly. Where a point's pull on a free particle is stronger
than the ether's, the particle goes to the point. Where it is weaker,
the ether takes it. That is one comparison, made where the particle is.
The living are safe from both: a particle in a point is held there, and
its parts are bound.

Open: how "use what exists first" is said as a local rule. Claude's
proposal: the ether is slow. An empty point has only a small chance each
moment of drawing from it, so whatever is already near arrives first,
with no check needed.

## In one sentence

> Every particle has a fixed kind. Molecules are particles bound
> together. Entities hold molecules in shapes; what no entity holds
> drifts in the ether. Showing another scene changes which entities there
> are, and the particles let go, travel, and are taken up accordingly.

## The universe

A universe belongs to a book. It is data, given to the engine with the
scenes. It defines the molecules.

### Molecules

There is one composable thing, and one rule about its colour.

**Every molecule may be given a colour.** That and its name (water,
leaf-green, ember, or "zipper") are all the author sets. There is no size
and no glow to set: every particle is the same dot.

**A molecule with nothing going into it** is a single particle, and
shows the colour it was given.

**A molecule with anything going into it** shows the colour worked out
from its contents. What it was given is kept but not used, and comes
back if everything is taken out of it again.

**Molecules have no behaviour** (Craig, 20 November). They say
what something is made of and what colour it is. How it moves is said by the
entity it is in. The natures that used to belong to a molecule
are now settings of an entity:

  | Setting | Low | High |
  |---|---|---|
  | Heaviness | Hangs in the air | Falls |
  | Catch | Ignores wind and currents | Is swept along |
  | Restlessness | Steady | Jittery |

So mist is a label and a colour. A mist entity, made of mist molecules, is
what hangs and drifts. Two entities made of the same molecule may behave
quite differently. Particles in the ether all behave alike.

A particle keeps its kind for good. The engine is told how many
particles of each single-particle molecule there are. A host can work that out from a
book: the most of each that any scene needs at once. If the total is more
than a device can carry, every kind is thinned alike.

**What goes into a molecule** is a recipe: so many of these molecules,
**bound to one moving point**. A leaf might be two leaf-green and one
water. A branch-tip might be three leaves and a wood. Recipes can nest as
deep as wanted; underneath, every molecule comes down to particles.

- A molecule is drawn as **one dot**. Its colour is worked out from the
  particles in it, mixed in proportion. Its size grows gently with how
  many it holds, and its brightness is held steady, so a dot of a
  thousand particles is a larger dot and not a blinding one.
- The colour of any mix can be asked for. In particular **everything in
  the book together is one colour**, which the engine can report; with a
  balanced set of kinds it is white.
- Molecules are made and unmade. **Binding** is molecules coming
  together at a point. **Splitting** is letting go, and happens a level
  at a time: a molecule comes apart into the molecules it was made of,
  and those can come apart in turn.
- What is bound is bound to the point, not to each other. No particle
  feels its neighbours.

### What the engine knows, and what it does not

The engine knows the entity settings, the states below, shapes, and fields.
It does not know what water is. Every name is a label supplied by the
universe. Whatever a made-up molecule does, it does by some mix of these raw
behaviours; it cannot do what none of them describes. Choosing that
bottom set well is the heart of the design, and the list here is a first
proposal.

## The ether

Every particle that no entity is using is in the ether. There they drift,
find partners, and bind into small mixed molecules. With every kind
present these are pale, toward white.

The ether is always there. It is the resting state: with no scene
showing, everything is ether. A scene sets how bright the ether is, down
to nothing for a scene that should be black.

Nothing is ever created or destroyed, and nothing is ever "asleep".

## Entities

An entity is what a scene is made of: a river, a tree, a boat, a cloud,
the visible air of a wind.

- an **identity**: permanent. The same identity in two scenes is the same
  entity. Identity comes only from copying; two rabbits drawn separately
  are two entities, however alike. It may record what it **came from**:
  one or more identities, and theirs in turn, as far back as it goes.
- a **shape**:

  | Shape | For |
  |---|---|
  | A path, with a width | A flow: a river, a current, a thread |
  | A region | A loose body: a cloud, mist, smoke, a sea |
  | Bones, with spots placed on them | An object: a tree, a bird, a boat |
  | A point, a line or row of lines, a grid, a ring, a ball, an outline, words | Simple forms |

  A shape has **places**: one fixed, ordered list, in which any first
  part of the list covers the shape evenly. An entity asking for 300
  uses the first 300. Growing adds places; shrinking drops the last;
  being thinned leaves it evenly covered.
- **what it is made of**: which molecule goes at each place. A tree is
  wood along its trunk and leaf in its crown. Every entity is made of
  named molecules; there is no "anything". It may show its molecules
  **bound** (each one dot) or **split** (come apart into what they are
  made of, one level or all the way), and when split, **mixed** or
  **sorted by kind** across the shape.
- an explicit **placement**: where it is, how big, how far away. Every
  entity in a scene has one.
- and how it holds its molecules:

  | Setting | What it does |
  |---|---|
  | Hold | How firmly a molecule is kept to its place, which may differ along the shape (a root firm, a tip free). None, for a loose entity. |
  | Runs | For a path: carries its molecules along itself at a speed. This is its own current and always moves them fully. |
  | Heat | Makes its molecules hot. See below. |
  | Move | An ongoing, repeating motion of the shape: sway, flap, drift, swell. |
  | Rides | Placed on another entity instead of in the frame. |
  | Blocks | Flows bend around it. |

**A loose entity is still tied to its shape.** Inside the shape, nothing
pulls. Outside, a pull grows with distance and brings strays back. A
molecule that leaves a path at its end is let go into the ether there,
and the path draws a fresh one at its start. So a river is a spring and a
sink, and the ether is where its water goes and comes from.

**Bones.** A skeleton is a few lines joined end to end. Places sit along
the bones. When the bones move the places move, and the molecules follow
by their hold.

**Riding.** A boat on a river sits at a spot on it, travels along it, or
is carried by its surface. It runs one way: the river is not disturbed.
A source of smoke can ride on a boat's chimney the same way.

### Heat (proposed)

Heat is a state a particle is put into, not a kind. An entity that burns
heats the molecules it draws in at its foot.

- A hot particle rises, shines toward white, and is restless.
- It **cools** as time passes: white, gold, red, then its own colour
  again, rising more slowly.
- When it has cooled it is no longer held by what heated it. It is let
  go, and drifts into the ether.

So a fire is a steady exchange with the ether: particles drawn in at the
foot, heated, rising, cooling, released above. Its smoke is its own
particles on the way out. Nothing is "reborn" and nothing jumps.

### Directing the dots themselves

The particles can be arranged purely as dots. The author defines a
molecule that holds everything in the book, and makes entities of it:

- *Bring every dot to one point.* An entity that is a point, made of
  that molecule, bound. Everything is one dot of the book's combined
  colour.
- *Expand.* The same entity filling the frame, split all the way. Every
  particle is its own dot in its own colour.
- *Split it into a row of vertical lines.* A row of lines, split. Mixed,
  every line is the same pale colour. Sorted by kind, each line is one
  kind's colour, like light through a prism.
- *Make simple shapes of them.* Rings, grids, a ball, words.

Because it is the same entity each time, it stays: the particles go
straight from each arrangement to the next. These scenes need no natures,
no heat and no fields, which makes them the simplest thing the engine can
show, and a good first thing to build.

## Fields

Pushes on whatever particles are in a region, according to the settings
of the entity they are in:
**wind** (with gusts), **gravity** (which may point up), **swirl** about
a point or line, **pull** toward a point (or away), and a pull onto a
**plane**. Fields add up, can be limited to named entities, and can ride
on an entity.

One **turbulence** is always present, as strong as the scene says.
Restlessness is how much a particle responds to it, so neighbours curl
together instead of each jittering alone.

Flow along paths and around blocking entities is by formula. It is not a
solved fluid.

## Scenes

A scene is a set of entities and fields, with their settings. It has no
length, and it describes **an end state**. "The rabbit lying down" is a
scene. "The rabbit falls" is not; it is what is seen on the way there.
There are no moves that happen once.

- **It must be able to go on.** Because rivers and fires trade with the
  ether, a scene needs the ether to be able to supply what it takes.
  A scene that would run dry is reported.
- **Arrival** is how long the scene takes to take hold. **Tempo** scales
  speed and turbulence together.

## The life of a particle

At any moment a particle is in one of two situations.

- **In an entity.** It is part of a molecule that has a place on the
  entity's shape, or is loose within it.
- **In the ether.** Nothing holds it. It drifts as all ether does, moved by the
  scene's fields, and binds with others.

It passes between them like this:

1. An entity that is still there goes on holding its particles.
2. An entity that is gone, or needs fewer, **lets go**. Those particles are
   free, with the motion they had. Their molecules stay bound for now.
3. An entity with unfilled places **draws** what it needs toward them.
4. Whatever nothing draws drifts off, and in time binds into the ether.

### Birth, decay and death (Craig, 20 November; not yet worked into the rules above)

Craig's words: "Particles can be merged into other particles. Particles
can be split. ... Particles can have a life cycle; they can have a
beginning and an end. They can live and die. A particle that is composed
of other particles may split into its subparticles. Kind of like
decompose. ... there's kind of like a little bit of a decay effect, I
suspect, that might be really good. ... if you have a water particle
that forms a green particle and that leaf particle splits apart, then
that water particle can form a river. That may not necessarily happen
yet. The particle would still need to sort of decay. But once it has
decayed, the water is free and the other particles are free, and the
ones that aren't used ... just go back into the quote unquote ether.
Nothingness."

Claude's reading, to be checked with Craig:

- Most of this is already in the rules: binding, splitting a level at a
  time, and free parts being taken up by whatever needs them.
- What is new is **decay over time**. Today a molecule that is let go
  "stays bound for now" and splits only when something else needs its
  parts. Decay would have it come apart by itself after a while.
- "Live and die" and "nothing is ever created or destroyed" can both
  hold if it is the **made-up molecule** that is born (by binding) and
  dies (by splitting), while the single particles it was made of go on.
  The leaf dies; its water does not.

Open:

- Whether a single particle can ever end, or only what is made of them.
- ~~Whether something that needs water may pull it out of a leaf at
  once, or must wait for the leaf to decay.~~ **Decided** (Craig, 20
  November): decay first. A thing that needs water cannot pull it out of
  a leaf; the leaf must decay, and only then is its water free. This
  changes step 3 under "Then the particles" below, where free molecules
  split at once for whatever needs their parts.
  **Reversed** (Craig, later the same day, after watching it): reuse at
  once. "Instead of deleting the grass, immediately we transition over
  to the clouds. And so the particles that make up the grass get reused
  in the cloud, and what's left decays. So we immediately reuse all the
  particles on the scene that are available, that are embedded within
  all the other particles. This way the transition looks a lot
  smoother." And: "what the engine should do is keep the grass and pull
  the particles that make up the grass ... the clouds would pull those
  water particles into them, and then what's left of the grass would
  just naturally, gracefully fade away." So the rule under "Then the
  particles" stands after all: what is let go stays where it was, the
  next thing takes the parts it needs straight out of it, and only the
  remainder decays. `demos/particles-3d/` now does this.
- Where the rate of decay is set. Molecules were decided to have no
  behaviour, so a rate on each molecule would undo that; it could be one
  rule for everything, or a setting of the scene.

**How it should look** (Craig, same day): free particles "like water
... may come together, kind of like how atoms behave", to form a leaf.
"If a leaf wants to be born, then it can pull our particles that are in
thin air into forming that." Going from a leaf scene to a water scene,
"the leaf may decay. The water may be free from the leaf, and the decay
would be ... like the leaf expanding outward and sort of splitting
apart. And so the individual color dots essentially from one become two,
and you may have different colors, blue being one of them, and then that
forming something like water."

**The demo he asked for:** "frame 1: a bunch of grass. frame 2: grass is
removed (presumably deleted entity). cloud doodle is there. Engine
presumably decays grass. The dots that are green get split apart, we see
water particles, those particles become clouds. We can pull anything
else we want from the ether."

**Tried** in `demos/particles-3d/` (Grass, then Cloud). Grass is leaf
(two green, one water); cloud is mist (two snow, one water). There is
less free water than the cloud needs while the grass lives, so the cloud
fills only as the leaves decay: in one run, about a third of its water
after 1 second, two thirds after 3.5, all of it by 8.5, with the last
leaves still coming apart. The snow comes straight out of the ether.

**The universe used there** (Craig asked for it to be defined before
playing with transitions; this is Claude's first proposal, the same
particles as the first demo, and is his to change):

| Particle | Made of |
|---|---|
| snow, earth, water, green, ember | single; cannot be split |
| leaf | 2 green + 1 water |
| mist | 2 snow + 1 water |
| dark fur, fur, pale fur | 2 snow + 1 earth + 1 water each, with a brown of its own (water added later the same day, at Craig's word, so a rabbit gives up water as grass does; the three shades later still) |

The generated rabbit came with six colours of its own. In that page it
is made of this universe instead: each of its colours becomes the
nearest of fur, earth and snow. Claude's choice, to keep one universe;
it costs the rabbit its own colouring.

### Only the defined particles, fading in and out (Craig, 20 November, later still)

This replaces the visible splitting above, and changes the ether.

Craig's words: "the particles do not make up smaller particles ... we
should just keep it simple, only show the particles that we have
defined. And so, we only show snow or earth or water or green or ember
particles or leaf particles or mist particles or fur particles, and when
they decay, they just fade out. Smooth transition out, and if they're
needed from the ether, then they fade in. But we shouldn't have these
smaller particles that are just kind of floating around. It's just the
particles that we have that are needed. We can pull any particles that
we want out of the ether. The first thing to do is to pull the particles
that already exist in physical form. And then the particles that are
there that are no longer used just fade out of the ether, into black
space."

So, going to another scene:

1. What is already there is used first.
2. What is wanted and not there fades in.
3. What is no longer wanted fades out, into black.

Every particle on show is one dot of one defined particle. Nothing
smaller is ever shown.

What this overturns elsewhere in this page, not yet rewritten:

- "Nothing is ever created or destroyed." Dots now appear and vanish.
- The ether as something seen: drifting particles that find partners
  and bind. It is now where particles fade in from and out to.
- Splitting shown as dots coming apart, and the "split" and "sorted"
  ways of showing an entity.
- The count of particles worked out ahead for a book. Only what a scene
  needs exists.

Open (Claude's questions):

- **What "already there" covers.** The same particle moving to a new
  place is clear. In `demos/particles-3d/` Claude also lets a particle
  turn into one it is akin to, one that shares a part with it: a leaf
  dot travels to the cloud and becomes a mist dot, because both hold
  water. That keeps Craig's earlier grass-into-cloud idea without
  showing the water. It is a guess at his meaning and needs confirming.
  If only the same particle may be reused, grass simply fades out while
  the cloud fades in.
  **Confirmed** (Craig, same day): yes, let it turn. A particle may
  become one it shares a part with.
- **What "made of" is now for.** With nothing smaller shown, a recipe
  gives a made-up particle its colour and, if the guess above stands,
  says what it may turn into. Nothing else.

### The five steps (Craig, 20 November, last word of the day on this)

Craig watched the version above and found it wrong: all the grass
simply moved to the cloud and changed colour, and nothing died. His
correction, in his words:

"When transitioning from grass to cloud, the particles that are left
over from leaf particles naturally decays. My sense is this happens a
few ways:

1. death of grass
2. decay means what's holding the grass together is no longer true. The
   force that binds then falls apart. this is the first step.
3. next step is the force of the leaf particle splits into its parts: 2
   green, 1 water
4. water is then re-used in the cloud
5. any other elements the cloud needs randomly appears from the ether
   and gets pulled into the cloud shape"

What is left over (the green) fades out. He had said "halo" and meant
fading out, not a ring.

So this **replaces** the "let it turn" rule confirmed above: a particle
does not change into one it is akin to. It splits into its parts, the
parts that are needed are reused, and the rest fade. Splitting is shown
after all; the parts are themselves defined particles (green, water),
so "only the defined particles" still holds. What stays from that
section: there is no drifting ether to see, and what is needed and not
there appears out of it.

`demos/particles-3d/` now does this. Added by Claude, not stated by
Craig: a particle the next shape wants unchanged (leaf to leaf) moves to
its new place without dying; and when all the parts of a made-up
particle have reached its place they become that one dot.

**Appearing, smoothly** (Craig, same day): "as soon as dots appear from
the ether, they should just automatically gravitate towards where they
want to go ... randomly place a dot in space, smooth transition where it
wants to go while still fading in." A dot must not appear, wait, and
then snap. In `demos/particles-3d/` a dot starts toward its place the
moment it appears; the pull begins weak and grows over about a second
and a half; it fades in over about the same time. Craig watched this
and called it smooth. The same easing is used for every dot given a new
place.

**Out of thin air** (Craig, same day, refining the above): "these colors
should feel like they're getting pulled out of thin air ... it's almost
like they're materializing as they're moving in ... the fading in
happens ... as it gets closer potentially to the object, unless it
already exists on the scene." And: "I do, however, want to make sure
that this algorithm is really simple. Elegant." The rule the demo now
uses is one line: a dot from the ether is as visible as it is near.
Visibility is one minus (how far it still has to go, over how far it
started). No timer is involved. Dots already on the scene are untouched.

**The force** (Craig, same day, after the above still looked jerky:
"Dots appear, and then they jerk"). His steps:

"1. Figure out in space where we want to render the entity.
2. Place an invisible dot anywhere in space.
3. Immediately gravitating dot where it wants to go. I think gravity is
   the right way to do this. A force is something that should be an
   attribute of this engine.
4. The force keeps the dots in place with the entity."

So one force does both jobs: it brings a dot in and it holds it there.
The demo had been doing the first with a pull that was switched on after
a wait and then ramped up over time, which is what jerked. That is gone.
Now there is a single pull toward a dot's place, on from the first
moment and never changed, with drag so the dot settles instead of
swinging. The page has a Force slider for its strength.

Claude's notes, for Craig to settle:

- The pull grows with distance (far dots are pulled harder), which is
  the opposite of real gravity, where the pull fades with distance.
  Real gravity would leave far dots barely moving and whip near ones
  about. "Gravity" is kept here as the feel, not the formula.
- This is the same thing the entity setting **Hold** below already
  describes ("how firmly a molecule is kept to its place"). Hold and
  the force are one setting, now with two jobs.
- Wind, gravity and swirl further down are also forces. If the force is
  an attribute of the engine, the simplest statement is: every motion is
  a sum of forces, and an entity's own pull is one of them.

### Not solid (Craig, 20 November)

"None of this should feel solid. It should have the shape of something
that's solid, but the whole point is basically to have this particle
system that gathers around these rough shapes." It can be rough: "this
is supposed to be a little bit of an abstract art project." So nothing
hides anything behind it, and a shape is a place particles gather, not a
surface.

**Three dimensions.** Craig's direction the same day: build the particle
system in three dimensions now, and leave the 3D world (the view, the
scene's depth, how flat things sit beside round ones) for later. A first
throwaway test is in `demos/particles-3d/`.

## Going to a scene

The engine's one operation. It looks at the scene that was last asked
for, at where every particle actually is at this moment, and at the scene
now asked for. It does not look at the order of scenes or any history.

**First, the entities.**

| The new scene has | Then |
|---|---|
| An entity with the same identity as one now showing | It **stays**. It keeps its molecules. Where the shape is the same they keep their places; its settings ease. |
| An entity that came from one now showing, however far back | It **descends** from it, and has first call on what that entity lets go. |
| An entity with neither | It is **new**. |

**Then the amounts.** What each entity gets is settled before any particle
moves: what it asks for, or its share if the book's particles are thinned.

**Then the particles.** Each entity that needs molecules draws them, firmest
entities first, in this order:

1. molecules let go by what it descends from;
2. free molecules of the kind it needs, nearest its shape;
3. free molecules that contain what it needs, which **split**: it takes
   what it needs and the rest drift on;
4. what it still lacks, from the ether.

No particle is given twice. An entity that stays and needs more draws in the
same way. An entity that descends from one that also stays leaves that
entity its molecules, and what it must draw from the ether **enters at
the entity it came from**: a bird comes out of a tree without robbing it.

**Then the places.** Molecules are given places so that neighbours stay
neighbours and nothing crosses: the entity and what it is drawing are
lined up, and matched in order along the same direction.

**What is seen, by what two entities share:**

| They are made of | What is seen |
|---|---|
| The same molecules | The particles go straight from one to the other |
| Different molecules sharing particles | Molecules split and rebind where they are. What is not needed drifts off; what is missing is drawn in |
| Nothing in common | The first lets go into the ether; the second is drawn out of it |

A change of behaviour is not a change of kind. A river told to blow
about like wind is the same water particles, now loose and carried.

**Two like things are not the same thing.** A rabbit on the left in one
scene and a separately drawn rabbit on the right in the next: the first
lets go, its molecules cross over, and the second forms from them. To
have it cross as itself, on its bones, it must be the same rabbit, which
means copied. (Craig has no preference here and asked that it simply
follow from the rules, without a special case. This is what follows.)

### How a particle travels

- Its position and velocity are continuous across a change. Nothing is
  placed anywhere but where it already is.
- Speed has a ceiling.
- Reaching a new place takes the scene's arrival time, whatever the
  distance.
- Particles do not all set off together. The change passes through a body as
  a front, starting nearest where it is going.
- Arriving is a temporary pull toward the new place, which eases into the
  entity's own hold. This applies to loose entities too, so a river
  spreads into a sea within the arrival time.
- If another scene is asked for meanwhile, each particle carries on from
  exactly where and how it is. Nothing returns to a start, and nothing
  waits to finish.

## The view

The world has depth. Nearer is larger; farther is smaller and more
transparent. Each entity has one depth, and a particle's depth eases as it
changes entity. Flows are worked out flat. Whether the view moves is a
setting of the scene. This is the least designed part.

## Promises

- **Nothing jumps.** As stated under "How a particle travels".
- **Nothing is made or lost.** The count of each kind of particle never
  changes.
- **The same scene again changes nothing**, even halfway through
  arriving.
- **A scene settles to the same arrangement** however it was reached:
  every entity where it was placed, covered as it asked. Which particle is
  where, and the moment-to-moment motion of loose things, may differ.
- **Bad input is reported and survived**, in words that say where it is.

## What the engine exposes

A sketch, to be settled as it is built.

- `load(universe, scenes)`: problems come back in words.
- `show(scene)`: go to this scene, from wherever things are.
- `still(scene)`: a picture of this scene settled, from a named starting
  point so that it is the same each time.
- `report()`: for each entity, what it asked for and got, what it matched
  and how, how many particles came from each source, and the farthest any
  travelled; and how many of each kind are in the ether.

## Left out

- Particles feeling their neighbours: sticking, piling, flocking, a
  surface.
- Walking. It is a move with many joints in step, and comes later.
- Two entities affecting each other both ways.
- A solved fluid.

## Wanted soon, not yet designed

- Fast particles drawn as **streaks** along their motion, so rain and sparks
  do not flicker.
- **Stopping at a surface** and being let go there: snow landing, rain
  meeting a sea. This is not piling.

## Not yet known

- **How it looks and feels.** Nobody has seen any of it move.
- **Numbers.** A value with a unit for every nature, every setting, the
  ceiling on speed, how fast heat cools, how long the ether takes to
  bind.
- **How many particles** a phone can carry. To be measured on real phones,
  the oldest that should be supported first.
- **The bottom set** of natures and states: whether it is the right one.
- **The view.**

## Next

1. Redo the three sequences and the scenarios against these rules.
2. A last, short review of this document.
3. Build the engine alone, on a bare page with buttons, driven by those
   sequences. No studio, no AI.
