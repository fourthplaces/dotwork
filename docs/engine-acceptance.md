# The particle engine: acceptance criteria (draft)

> **Superseded.** This describes the engine as it was designed before the evening of 20 November 2026. What was built is different: see [engine.md](engine.md), the rules of the game. Kept for the record.

> **Out of date (20 Nov).** Written before two reviews and before the
> decisions in [engine.md](engine.md). Kept for the record; to be
> replaced by [engine-behaviours.md](engine-behaviours.md).

Written to discover the abstraction, not to schedule work. Nothing here is
built. Each line is something that can be checked; the hard ones are there
to test the edges of the design. Background: [engine.md](engine.md).

Marked **(open)** where the answer waits on a decision.

## The through line being tested

> A particle is held by the thing it belongs to and pushed by the fields
> it is in. A scene says which things and fields exist, when they change,
> and when particles move between them.

The parts, defined in [engine.md](engine.md): **particles** (one pool),
**things** (membership, form, hold, look), **fields** (pushes in space),
**transfers** (particles moving between things), **the view**, and
**time** (stages and beats).

If this is the right abstraction, every criterion below is met by those
parts with no special case. A criterion that needs another idea is a
finding. Section X records the first such exercise; its findings are
folded into the criteria.

## P. Particles

- P.1 The pool is made once and lasts as long as the engine. No scene,
  page or story change makes or frees particles.
- P.2 Every particle is always in exactly one thing. Two things always
  exist: the background (awake, at rest) and the reserve (asleep). With no
  scene loaded, every awake particle is in the background.
- P.3 A particle's position never jumps. Between two drawn moments it
  moves no further than its speed allows, whatever happened in between:
  a scene change, a beat, a jump to another page.
- P.4 Particles in the reserve are not drawn. Leaving and entering the
  reserve is faded, never popped.
- P.5 If a scene asks for more particles than the pool has, it gets what
  there is, spread evenly across its things, and says so. It never fails.
- P.6 Every number the engine holds is finite, always, whatever a scene
  says.

## T. Things

- T.1 One dial, the hold, covers loose, soft and rigid. At nothing the
  members ignore the form; in the middle they sway around it and return;
  at full they move as one piece.
- T.2 A form can be a drawn shape, a traced image, written words, a solid
  (sphere, cube), a line in a set order (a thread), or nothing.
- T.3 An authored form can turn, travel, grow, and become another form
  over a beat. Its members follow according to the hold.
- T.4 A free form is carried by the fields as one body: it drifts, and it
  turns when the flow turns. (The leaf.)
- T.5 In a thread, each member follows the one ahead and the head follows
  a path or wanders. The line stays one line through sharp turns.
- T.6 A thing can block fields. Flow goes around it whatever its outline.
- T.7 A thing can be anchored at a point or along an edge. (A flower's
  root.)
- T.8 A material (water, steam, smoke, wind, sand) is a named bundle of
  a thing's settings. Changing material over a beat changes how the same
  particles behave, with no jump.
- T.9 A thing's members, in a thread or not, can be given a look that
  varies across them. (A rainbow across the pieces.)
- T.10 A thing's look (colour, size, glow, how solid) changes over a beat
  without its members moving differently.

## F. Fields

- F.1 A field has an extent and acts on whichever particles are inside
  it, according to how much each thing lets it catch. It claims no
  particles. (Past the ledge, the river's sheet ends and only gravity
  acts.)
- F.2 Fields add up. Wind and gravity and a flow together give one push.
- F.3 Wind gusts: it varies over time and across space, so a row of
  flowers does not sway in step.
- F.4 A flow follows a drawn path of any shape, at a given width and speed.
- F.5 A sheet of water behaves as water: it speeds up through a gap, parts
  around a blocking thing, and curls behind it. The sheet can be placed
  and tilted anywhere in space.
- F.6 Flat is a field: a pull onto a plane, from loose to firm. Turning it
  on gathers a 3D scene onto the plane; turning it off lets depth return.
- F.7 The background is the same machinery: a thing with a very loose
  form, in a field of drag and slow drift. Nothing special holds it.
- F.8 A swirl turns particles about a point or a line. (Circling.)

## M. Transfers (moving between things)

- M.1 A transfer moves particles from one thing to another: all at once
  or at a rate; anywhere, at a place, or on arrival at the receiving thing.
- M.2 From the reserve at a place, at a rate: a fountain from nothing.
- M.3 From a thing at a rate, to a loose thing: rain from a cloud. The
  cloud thins as it rains.
- M.4 On arrival: particles reaching a thing join it and take a place in
  its form, so it fills in from where they arrive. (The paper.)
- M.5 All at once to the background, with a push: an explosion. The
  pieces keep their speed and settle.
- M.6 To the reserve, by age or in a region: dissolving.
- M.7 A transferred particle keeps its position and velocity. Only what
  holds it changes.
- M.8 A thing can be split: its members transferred to several new things.

## B. Stages, beats and time

- B.1 A beat starts at a word, a time, or the start or end of the scene.
- B.2 A beat can ease any setting of any thing, field or the view to a
  new value, and start or stop a transfer.
- B.3 A scene is a run of stages. A stage is which things and fields
  exist. Moving to the next stage is transfers and eased settings, nothing
  else. A long narration is sliced into stages by the AI.
- B.4 A beat interrupted by another carries on from where things are. It
  never returns to a start first.
- B.5 A scene can loop a set of beats. (A walk: a cycle of poses.)
- B.6 The same scene, from its start, with the same clock, gives the same
  picture each time, closely enough that a still taken twice matches.
- B.7 To show a moment in the middle of a scene, the engine runs from the
  scene's start to that moment without drawing, in well under a second.
- B.8 Motion does not depend on how fast the screen draws. A slow phone
  and a fast laptop show the same scene at the same moment.
- B.9 After the tab has been hidden for a minute, the scene carries on
  calmly. It does not lurch to catch up.

## S. Scenes and moving between them

- S.1 Loading a scene never resets anything. Its things take members from
  the background, nearest first, and its fields start from nothing and
  ease in.
- S.2 Unloading a scene releases its things and eases its fields out.
  Particles keep their speed and settle into the background.
- S.3 Going from any scene to any other, at any moment, including halfway
  through a beat, meets P.3. Forward, back, and a jump across pages are
  the same operation.
- S.4 Ten scene changes in one second leave the engine in the last scene,
  calm, with nothing lost.
- S.5 A scene with no things and no fields is valid. It is the background.
- S.6 The background is the default, not a guarantee. A scene can send
  everything to the reserve and end in black; the next scene wakes what it
  needs.

## V. Space and view

- V.1 The world is 3D always. Nearer particles are larger; farther ones
  smaller and fainter.
- V.2 A flat scene and a deep scene can follow one another with no change
  of mode, only F.6.
- V.3 The world is larger than the screen. The view can turn, travel,
  and follow a thing, eased like any other setting.
- V.5 The pool is spent where the view is. Things ask for a share;
  particles go to what can be seen. A flowing thing wakes particles where
  it enters the view and sleeps them where it leaves. **(least settled)**
- V.6 When two things share the screen, neither visibly thins because of
  the other.
- V.4 Resizing the window keeps the scene composed. Nothing is cut off on
  a phone held upright.

## A. Written by an AI

- A.1 A scene is plain data. The engine runs nothing a scene supplies as
  code. **(open: today a layer may carry a written behaviour. Does this
  design replace that?)**
- A.2 Each named scene below is described in thirty lines or fewer.
- A.3 A follow-up changes little. "Now make it flow around this rock" adds
  one thing and alters nothing else.
- A.4 Anything a scene gets wrong (unknown name, value out of range, a
  member of a thing that does not exist) is reported in words the AI can
  act on, and the rest of the scene still runs.
- A.5 The AI can ask for stills at the moments that matter and get them
  without the Studio being on that scene.
- A.6 Sources fit in: a sketch, a traced image, written words or a 3D
  model each become a form the same way.

## N. The named scenes

Each must be met by the layers above and nothing else.

- N.1 A spiral that spirals.
- N.2 A river that flows; then the same river flowing around a rock, with
  an eddy behind it.
- N.3 Flowers blowing in a gusting wind, rooted, not in step.
- N.4 A leaf floating down a stream, turning as the water turns.
- N.5 A cloud that drifts in and holds together loosely.
- N.6 A cloud of an idea comes in; energy streams out of it along a curve;
  the stream gathers into a sheet of paper; the paper glows.
- N.7 Everything gathers onto one plane, then forms a sphere, then a cube.
  The cube turns. The cube explodes, and the pieces settle.
- N.8 From an empty page, a fountain.
- N.9 A golden thread dances around the page, passing through circles.
- N.10 An animal walks across the page.
- N.11 A hand moves through mist, and the mist parts around it.
- N.12 A river with a leaf on it; the river fades; the leaf explodes and
  the pieces turn to rainbows.
- N.13 Particles act like water, then wind, then go up in smoke.
- N.14 The journey: a line moves around; rises like steam; forms a cloud;
  rain falls into a river that appears below; the view follows the river
  to a ledge; it falls into empty space and dissolves to black.
- N.15 Any of the above interrupted by any other.

## L. Limits

- L.1 **(open: numbers to agree)** A scene with one sheet of water and
  the full pool holds a steady rate on a recent phone.
- L.2 Where the graphics card cannot do what the engine needs, the reader
  still gets the page, with a still picture or a simpler motion, and no
  error.
- L.3 With "reduce motion" set on the device, scenes change by fading and
  nothing travels.
- L.4 The engine knows nothing of pages, audio, the server or the Studio.
  It can be run alone with a scene and a clock.
- L.5 The rules of motion can be checked without a browser, by a plain
  reference version that the real one is compared against.

## X. Worked exercise: the journey (20 Nov)

Craig's test scene: a line of particles moves around the screen; it rises
like steam and forms a cloud; rain falls from the cloud into a river that
appears below; we follow the river down to a ledge, where it falls into
empty space and dissolves to black. A second: a river and a leaf, the
river fades, the leaf explodes and the particles turn into rainbows. Also:
particles "act like" water, then wind, then smoke; circle one another;
become a snake.

What it showed:

- X.1 **Moving particles between things is one idea, a transfer**: from
  one thing to another, all at once or at a rate, at a place, or on
  arrival. A fountain (from the reserve), rain (from the cloud), gathering
  (on arrival), an explosion (all at once, to the background) and
  dissolving (to the reserve) are all transfers. The asleep particles are
  a thing too, the reserve. This replaces sources, gather, release and
  sleep as separate rules (now section M).
- X.2 **"Act like" is a material**: a named bundle of hold, how much each
  field catches, and turbulence. Water, steam, smoke, wind, sand. Words
  for the AI, not a layer. Changing material over a beat changes how the
  same particles behave.
- X.3 **The view is a real part of the design.** The world is larger than
  the screen; the view has a place and can follow a thing ("follow the
  rain down"). Now V.3.
- X.4 **The pool is spent where the view is.** Things ask for a share;
  the engine gives particles to what can be seen. Loose things wake
  particles at the edge they enter the view by and sleep them where they
  leave. Needs a clear rule; the least settled point.
- X.5 **Fields have an extent.** The river is a sheet with an end; past
  the ledge only gravity acts.
- X.6 **A scene can end in black.** Everything may go to the reserve.
  Now S.6.
- X.7 **A look can vary across a thing's members** (a rainbow across the
  pieces), not only be one value for the thing.
- X.8 **Stages.** A long narration is one scene with stages (line, steam,
  cloud, rain, river, fall, black). A stage is which things and fields
  exist; moving to the next stage is transfers and eased settings. This is
  the "frame" of the earlier discussion.

These findings are now folded into sections P to N above. No scene in the
exercise needed code.

## Where the abstraction strains

See "Least settled" in [engine.md](engine.md).
