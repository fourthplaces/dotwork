# Particle pictures: markers

Agreed 2026-11-19. This is the design and the plan for how particle pictures attach to a page, how the author directs them, and how they are stored. Mockups are boards 15 to 18 of the Studio mockups. The plan at the end says what is built; criteria move into [acceptance.md](acceptance.md) as each step lands.

The aim, in the author's words: it should be like vibe-coding a particle system. Totally flexible, able to take any piece of inspiration.

## The idea

A page's text stays plain. Particle pictures sit beside it, as a layer over the text, each pinned to a place in it. The pinned thing is a **marker**.

| Part of a marker | What it is |
| --- | --- |
| Anchor | Where it sits: a run of words, or a block of its own between two lines. |
| Picture | The particle scene: what it is made of, how it moves, how it changes over time. |
| Sources | Inspiration: a sketch from the tablet's PDF, an image dropped in the document, images attached in its conversation. |
| Conversation | The author and the AI talking about this one picture. Kept, so it can be picked up later. |

## Marks in the text, tokens, and the cue sheet

Agreed 2026-11-19, after the first build, when the author saw that selecting words and prompting still made a standalone picture, and proposed marking the text itself. **This section replaces "Anchor" below wherever they differ.** Decisions the author left to me are marked so.

Three parts, each knowing nothing of the next but what it hands over.

### 1. A mark: one way to point from the text at anything

A mark is written in the text, round the words it is on, and names what it points at. A link was already this. So there is one form:

```
I like to call this place [Floating Leaf](~mk-7f2a).            an animation on these words
[picture](~mk-91bc)                                              an animation with a place of its own: a line by itself
See [the next chapter](/sample-stories).                        a link
[Floating Leaf](/sample-stories ~mk-7f2a)                       both, on the same words
[rabbit](/collections)                                           the rabbit, as before
```

- Inside the brackets: the words. Inside the parentheses: one or more targets, with spaces between. A target beginning `~` is an animation, by id. Anything else is where a link leads.
- A line that is only `[picture](~id)` is not read aloud. Its animation arrives as the line before it begins, which is where a sketch sat in the author's PDF: under the words it belongs to.
- The stored form is this link style, not an `<Animation>` tag (my choice): everything that reads a line already takes marks out, so the words as read, and so the recording's timings, are untouched by marking.
- The document holds only the reference. The animation (its scene, its images, its conversation) is kept apart under that id.

What this removes: a marker's position kept beside the text (line, start, end, a copy of the words), the code that went looking for the words again when a line changed, and the two side lists the writer sent with every save. A mark travels with its words through any edit by anyone.

An animation no line refers to is off the page, not deleted: history, or typing the mark back, returns it (my choice).

### 2. Tokens: where the text meets the voice

A page is a run of word tokens. Each knows which animations are marked on it. The recording's timings give each token a time. From those two facts alone comes the **cue sheet**: for each animation, when it arrives on the page's clock, and when each of its own words is spoken.

- An animation on words arrives as its first token is spoken.
- "On the second word" in a step means the second token inside its mark.
- A picture on a line of its own arrives as the read line before it begins.
- It stays until the next arrives (my choice; a mark that ends could instead send it away, and an animation may later be able to say so).

Timings are kept against the words as read, so adding, moving or removing marks and picture lines never makes a recording's timings stale.

### 3. The engine: animations by id, a cue sheet, a clock

The engine is given animations by id, and is told which is on (reading by hand) or exactly where each is on its own clock (playing). It never sees a document, a line or a word. The score says what an animation is doing at a moment; the engine draws it.

```
text with marks ──▶ tokens ──▶ + word times ──▶ cue sheet ──┐
                                                             ├──▶ engine
                              animations by id ──────────────┘
```

### Where each part lives

| Part | Package | Knows about |
| --- | --- | --- |
| Marks: reading them out of a line, putting one on words, taking one off | `content` | text |
| Tokens and the cue sheet | `score` | marks and times, not drawing |
| What an animation is doing at a moment | `score` | a scene and a time |
| Drawing | `particles` | scenes by id, a clock |

### Notes from building (2026-11-19)

- Done in one go, A to D. A page's cue per line no longer carries which picture is on; whoever plays the page works that out from the marks through the score.
- The earlier carry-over (scenes to version 2) became one of the database's numbered changes, so that for any database the three happen in order: scenes, then marks into the text, then the position columns dropped.
- Checked against a database in the form the author's is in now (markers on words and on their own lines, a published page): lines came out marked, history too, and the published page did not read as changed.
- The companion's `add_picture` takes `words`. If it gives none and the author has words highlighted on that line, those are used.
- Backups are version 3; earlier ones are refused.
- Not done: the engine file still holds the ambient world (mist, sphere) beside the animation player. It is decoupled in what it is given, not yet in where the code sits.

### Plan

- [x] **A. Marks.** The form above in `content`: read, put on, take off, with tests. Existing markers written into their lines; position columns and side lists removed; timings laid onto the words as read.
- [x] **B. Tokens and the cue sheet** in `score`, from marked text. The Reader and the Studio both use it; the server stops deciding which picture is on at each line.
- [x] **C. The engine by id.**
- [x] **D. The writer** writes marks into the text as it does links. Selecting words and prompting marks those words: the companion's tool for a new animation takes the words to put it on.

## The stage: one population, scenes, frames

Agreed 2026-11-20. The author's words: the engine is global; as we move between stories the particles shuffle around; the same particles are reused, they may change colour, there may be more, but they remain; and wherever the stage is, if it is abruptly sent somewhere else, it goes there gracefully.

This is the library to get right first. Everything else only has to hand it scenes and a clock.

### Three levels

- **Stage.** One for the app, alive for the whole session. It owns the canvas and one population of particles, which never goes away. Each particle has a place in the background, where it is when no scene wants it.
- **Scene.** One self-contained animation, known by an id. It does not know what text it belongs to.
- **Frame.** An arrangement inside a scene: where the particles sit, how they look, how they move while they are there. A scene has one or more frames; steps move between them (`{ at: 4, over: 3, frame: "rings" }`), at a time or on a word.

### The one rule

**The stage always goes from where it is.** Showing a scene, changing frame, showing another scene before the first has arrived, turning the page, going to no scene at all: each is the same act. Every particle sets off from exactly where it is at that instant, mid-journey included, to wherever it is now wanted.

- The particles **nearest** each place are the ones that go to it. A scene draws its particles out of the background around it; the ones it does not need stay; the ones the last scene was using and this one is not go home.
- Nothing is made or thrown away. A frame that asks for more than the population has is thinned, every layer alike.
- Not all at once: each particle has its own moment and neighbours go nearly together, on curves.
- Colour, brightness and size travel too.

This replaces what I first proposed (each scene keeping particles of its own and handing over at an instant). That had two faults I named: counts that did not match, and a snap at the hand-over. One population has neither.

### What is built

`packages/stage`:

- `pool.js`: the population and who is where. No drawing, so it is tested: one population of constant size; the nearest go; **nothing jumps** (forty changes at random moments, most before the last had finished, with every particle checked to be exactly where it was); an arrangement shown again is left alone; asking for too many thins.
- `stage.js`: draws it. `createStage(canvas)`, `load(id, scene)`, `show(id | null)`, `setTime`, `tick`. Layers keep their own movement, including written behaviours.
- `demo/`: a playground with nothing else in it. `pnpm --filter @dotwork/stage dev`, then http://localhost:5180. Five scenes written by hand (a ring, a spiral that becomes rings by itself, a word, a written behaviour, one that takes most of the population), a button for no scene, and one that jumps about faster than the particles can arrive.

The score gained frames: `framesOf(scene)`, `frameAt(scene, t)`; a scene written with layers and no frames is one frame.

### What is not built yet

- **The Reader and the Studio still use the old player.** The stage is not wired into either. That is the next step, and it is where pages and stories start sharing one population.
- **The old ambient world** (the mist, the sphere, the home poem's field) is still in the old player. On the stage, the background *is* the population at rest; what becomes of the sphere and the poem's field is a decision for the author.
- **Frames from the stage for the companion** (`capture`), and holding every scene at its exact moment while a page plays. The old player does both; the stage has `setTime` for the showing scene only.
- **Drawing-in order** on the stage follows the order of a layer's points; the growth order (along the shape) has not been carried across.
- **The author's writing tools** do not make frames yet: the companion cannot give a scene a second frame.

One limit by design: a journey starts from where a particle's *place* is, not from where its layer's movement had carried it about that place. With gentle movement that is invisible; a layer that was flinging its particles far would show a small step as it leaves.

## What this has to make room for

Things we may ask for later. Each is listed with where it lands in the model, so that none of them needs a new mechanism. The ones not in the plan below are not being built now.

| We might say | Where it lands |
| --- | --- |
| "Turn slowly while it breathes" | Knobs on a layer |
| "Gather out of mist, scatter after 'Mind'" | Steps |
| "Draw itself along the strokes" | The `drawn` knob, in a step |
| "Pulse with my voice" | An input: `voice` |
| "Let it follow the reader's finger" | An input: `pointer` |
| "Like rain", "like fireflies", "a murmuration" | A written behaviour |
| "A spiral that never closes", any shape from maths | A written behaviour, or a shape made from a formula |
| "Use the colours of this photo" | A source, read by the AI; colour in the layer |
| "Make it out of this photo" | A shape made from an image |
| "Become the next picture rather than fade" | A step with `to: "next"` |
| "Like the one above, but calmer" | Another marker given as a source |
| "Shift from gold to blue as I read" | Colour in a step |
| "Pull back slowly" | The scene's own values (`scale`, `mist`) in a step |
| "Use this look on every page" | A scene copied from a kept one (later: a small library) |
| A reel or a post of a picture | Frames from the same engine |

One thing this model cannot do: particles that remember where they were a moment ago (true collisions, flocking that reacts to neighbours). Every particle's place is worked out fresh each frame from where it lives, the time, and the inputs. That covers nearly everything above, and keeps pictures cheap to draw on a phone. A picture that needs memory would be a second kind of behaviour; the scene has a place to say which kind it is.

## The model

### Marker

`page → markers`. A marker has an anchor, one scene, sources, and messages.

Anchor, two kinds:

- **words:** a run of words on one line: `line`, `start`, `end`, and the words themselves.
- **block:** a place of its own after a line: `line`.

The anchor is not written into the text. The writer holds a marker on its words while the author types and sends positions with every save (as sketch positions are sent today). Because the words are also stored, the server can find them again if a line changes somewhere other than the writer.

Rules: word markers do not overlap; a marker never spans two lines; deleting all of a marker's words removes it, and history brings it back.

### Scene

What a marker's picture is. Version 2:

```
{ v: 2,
  scale: 1, mist: 0.55,
  layers: [ { id, note,
              shape: "shp_ab12",              what it is made of
              color, size, alpha, density,    how it looks
              knobs: { shimmer: 1 },          how it moves
              speed: 1,
              code: null } ],                 a written behaviour, if it has one
  holes: [],
  steps: [] }                                 how it changes over time
```

Three ideas carry all movement:

**Knobs.** A knob is a named number on a layer. The standard ones: `drift`, `shimmer`, `turn`, `rise` (below zero falls), `breathe`, `swirl`, `scatter` (0 in place, 1 dispersed), `fall` (0 in place, 1 fallen away), `drawn` (1 fully drawn, 0 not begun). (`flow`, along the strokes, is not built: a point does not yet know which way its stroke runs.) They combine. Today's five named motions are presets of these.

**Behaviour.** The rule that turns a particle's home, the time, the knobs and the inputs into where it is now. There is a standard behaviour, which reads the standard knobs. A layer may instead carry a written one: a short piece of shader code the AI writes, which may read any knob it names. This is what makes the system open-ended: a new effect is a new behaviour, not a change to the engine.

**Steps.** A step says: at this moment, these values, over this many seconds.

```
steps: [
  { at: "start",     over: 3, from: "mist" },
  { at: { word: 1 }, over: 2, layers: { spiral: { knobs: { scatter: 1, rise: 0.8 } } } },
  { at: "end",       over: 2, to: "fade" } ]
```

- `at` is the marker's start, its end, a word inside the anchor, or seconds after the start.
- A step may set anything that is a number or a colour: a layer's size, alpha, density, speed, colour, any knob; the scene's scale and mist.
- Arriving and leaving are steps. `from` and `to` are sets of values with names: `fade`, `mist`, `draw`, `scatter`, `fall`, `next`.
- With no steps a picture fades in and out, as now.

The engine does one thing with steps: it moves each value smoothly from where it was to where it is going.

**Inputs** are what the engine hands every behaviour: `time`, `seed` (each particle's own number), `home`, `progress` (0 to 1 through the marker's words), `voice` (how loud the recording is now), `pointer`. The list can grow without touching stored scenes.

### Shape

What a layer is made of: a set of points, stored once, never changed. A layer refers to its shape by id. A shape remembers how it was made (`trace` of a source, `paths`, `text`, `image`, `formula`) and from what, so the AI can see what it drew before and draw it again differently. Redrawing makes a new shape; the old one stays, so history is exact.

### Source

An image kept with a marker: where it came from (`pdf`, `document`, `chat`, or another marker) and how it is used (`traced` into a shape, or `reference`, only looked at). An image placed in the document is traced when it arrives. An image attached in a conversation is a reference until the author asks for it to be traced. Everything about a marker's images is done by talking: there is no list of them to manage in the Studio. Told to ignore one, the AI puts it aside (`ignored`) and is not shown it again.

### Message

One line of a conversation: the page, the marker (none for the page's own conversation), who spoke, the text, any files, and the history point the answer produced. Conversations are not part of history: undoing a change does not unsay anything.

## What is stored

| Table | Holds |
| --- | --- |
| `marker` | page, scene, removed (whether the text refers to it now). Where it sits is in the page's text. |
| `shape` | points, how it was made, from what |
| `source` | marker, file, origin, use, width, height, position |
| `message` | page, marker, who, text, files, revision, time |

`marker` is today's `picture` table renamed and widened, not a second table beside it. A history point holds each marker's anchor and its whole scene; scenes are small now that points live in `shape`.

Existing pages carry over when the server starts: each picture becomes a block marker, its sketch a traced source, each layer's points a shape, its motion name the matching knobs. Old history points are read the same way and never rewritten.

## The conversation and the AI

The companion has two levels: the page's conversation, and a marker's. Opening a marker (clicking marked words or a block) turns the companion over to it.

In a marker's conversation the AI is given the marker's words and the lines around them, every source image, the scene as data (including what each shape was made from and any written behaviour), frames of the picture, and the thread. It may change only that marker.

**Frames come from the real engine in the author's browser.** After the AI changes a picture, the Studio plays it and sends back a few frames (one per step, one between); the AI looks before it answers. The server keeps its still renderer for a picture at rest. Movement is written once, in the engine.

**Written behaviours are checked before they are kept.** Shader code cannot reach the page, the network or the reader's data; the worst it can do is fail or be slow. So: a size limit, no unbounded loops, and it must compile and draw in the Studio before it is saved. If it fails there, the error goes back to the AI to fix. If it ever fails on a reader's device, that layer falls back to the standard behaviour. Readers who ask their device for reduced motion get the picture at rest.

Tools: `change_picture` (look, knobs, steps, erase, restore, draw, remove, write a behaviour), `add_picture` at page level (a block marker the AI draws), `trace_image` and `forget_image` in a marker's conversation.

## In the Reader

- A word marker's picture arrives when the reading reaches its first word (the word's time in the recording; an estimate without one).
- A block marker's picture arrives at its place between lines.
- A picture stays until the next marker arrives.
- Readers never see markers, underlines or source images, only text and particles.

## The plan

Each step ends with tests passing, the end-to-end run passing, and its criteria in acceptance.md. Steps 0 and 1 change nothing the author can see.

- [x] **0. Storage.** `picture` becomes `marker` with an anchor; `shape`, `source` and `message` tables; existing data carried over; history reads old points. The old per-picture chat and its undo, superseded by the companion and history, are removed.
- [x] **1. Scene version 2 and the engine.** Knobs in place of motion names; the standard behaviour reads them; `steps` exists and is empty. The API speaks of markers.
- [x] **2. Markers on words.** The anchor in the writer, the underline, Particles in the floating bar. Kept through edits and history.
- [x] **3. A marker's conversation.** Kept threads; opening a marker; the companion's two levels.
- [x] **4. Images.** Attach in a conversation; drop into the document; sources shown to the AI.
- [x] **5. Movement.** Steps in the engine; frames from the browser to the AI; the AI sets knobs and steps.
- [x] **6. Written behaviours.** The AI writes one; checked in the Studio; fallback in the Reader. The `progress`, `voice` and `pointer` inputs come with it, since only a written behaviour reads them.
- [x] **7. On the word.** The Reader brings pictures in on the word.
- [x] **8. The score.** What a picture is doing at any time, as a pure function in a package of its own; the engine only draws it. See below.

### Notes from building

- Steps 0 and 1 (2026-11-19): done together. A scene also carries `aspect` (width over height of what it was traced from), so erased areas can be worked out from the scene alone. The engine's standard behaviour reads drift, shimmer, turn, rise, breathe, swirl, scatter and drawn; `flow` waits for step 5, since it needs each point's direction along its stroke. The five motions that existed look as they did; the new knobs have not been looked at on screen yet, because nothing sets them until step 5.
- Step 2 (2026-11-19): the writer makes a marker's id itself and the server makes the marker on the next save, with an empty scene. Until step 3 the companion's conversation is still one per page and not kept; an open marker is passed along with each message so the AI draws into it.
- Step 3 (2026-11-19): both sides of an exchange are stored once the AI has answered. An answer records the history point it produced (`revision_id`); nothing uses that yet. The sources row and the … menu in the mockup's header come with step 4.
- Step 4 (2026-11-19): images are kept under `sources/`. The AI is sent a copy no larger than 1024 pixels on a side. Tracing an attached image adds layers named `img-…` beside what is there; tracing it again replaces them. There is no way yet to take an image off a marker, and another marker cannot yet be given as a source.
- Step 5 (2026-11-19): how the look works. `converse` is sent with `canLook`; when the AI changes a picture the server saves the change, keeps the half-finished exchange in memory under a token (five minutes), and answers with `look`. The Studio plays the marker on an engine of its own off screen (`capture`, about 30 simulated frames a second, six or so kept, cropped to the middle), and calls `look(token, frames)`; the AI carries on from there. At most two looks per message. If the Studio never calls back, the change stays and nothing is added to the conversation.
- `to: "next"` (become the next picture) is accepted and plays as a fade. A step on a word falls due at an even reading pace until step 7 gives the engine the recording's timings. The scene also carries `told`: the movement in plain words, for the strip under the answer.
- Not looked at on screen by me: turn, rise, swirl and fall at strengths other than those in one test picture; colour changing in a step. The AI's own choices of knobs and steps have only been exercised with a stand-in.
- Step 7 (2026-11-19), done before step 6: the Reader works out which picture is on from the words spoken so far. The Studio's preview still switches pictures by line; it does not yet wait for the word.
- Step 6 (2026-11-19): a layer's `code` is GLSL defining `vec3 move(vec3 home, float seed, float t)`. The engine wraps it: knobs are read as `K_<name>` (the standard ones and up to twelve of the layer's own), with `VOICE`, `PROGRESS`, `POINTER`, `PI`, `rot`, `hash`. Scatter, fall, drawn, fading and colour apply after it. The server looks the code over (`lintCode`); the engine compiles it on the device and falls back to the standard behaviour if that fails; the Studio passes the compiler's words back with the frames.
- What is not as the plan said: a behaviour that fails to compile is still stored if the AI does not correct it within its two looks. It does no harm (the layer falls back), but it is there. And a behaviour moves particles only; it cannot yet change their colour or brightness one by one.
- Not checked: anything a real model writes. The one behaviour I ran (a wave through two rings, with wandering) was written by me for a stand-in, including one deliberately broken to see the correction happen.
- Backups made before this cannot be restored into it. The server carries existing data over in place when it starts.
- The companion's tools still speak of pictures and a motion name; they change in steps 3 and 5.

## The score

Added 2026-11-19, after the eight steps, at the author's suggestion that there is an abstraction here about timing; pressure-tested and reworked the same day.

`packages/score` holds everything about *what a picture is doing at a moment*, and nothing about drawing it. It knows nothing of words, pages or recordings.

**The function.** `at(scene, t, when)` gives every value of every layer at time `t` on the picture's own clock: 0 is when it arrived, `when.left` is when it began to leave. It is pure: the same scene and times give the same answer, asked in any order.

**The promise.** Nothing jumps. A value moves smoothly from wherever it is to wherever it is asked to go, whatever interrupts it: a step arriving part-way through another, the picture being sent away, or called back before it has gone (it is handed what it was doing, `when.from`, and carries on from there, its layers' clocks included). The only thing that may start anywhere is a picture arriving afresh, while it cannot yet be seen. And whatever it is handed, it gives back plain finite numbers. Both are checked by test: the first by generating sixty pictures with random steps, sending each away and calling it back at random moments, and looking for any value that moves too far in four thousandths of a second.

**What comes out.** `presence` (how bright the picture is as a whole) and `loose` (how far its particles are from their places) are separate, so a step that does the arriving ("draw itself in") is not also made to fly in. Then `scale`, `mist`, and for each layer its alpha, size, density, speed, colour as three numbers, every knob, and `phase`: the reading of the layer's own clock, which runs at the layer's speed and is summed exactly, not approximated.

**Sources of time.** The score does not care where time comes from. Three exist:

- *The picture by itself.* The engine starts a clock when the cue calls for a picture and lets it run. This is reading by hand.
- *A page's clock.* `scheduleOf` gives each picture its place on the page's clock (a picture pinned to words arrives as its first word is spoken); `playingAt(schedule, clock)` says where every picture is on its own clock. While a page plays, the Reader holds every picture there, so seeking back or forward lands exactly on what the picture was doing then.
- *A moment asked for.* `moments(scene)` lists the times worth looking at; the companion's frames are those, asked for one at a time. A scrubber would be this too.

**Where the rules live.** What a scene may say (which knobs there are, the named ways of arriving and leaving, what a step may be) is in the score once. The engine, the server's checking of what the AI writes, and the Reader all take it from there.

**The engine** (`packages/particles`) draws. For each picture it has a clock, or a time it is held at (`setTime`); it asks the score, and puts the answer on the shader. It decides nothing about how anything moves. A picture held still goes on shimmering: its steps stand still, its layers' clocks run on.

**What kind of particle system this is.** Each particle has a home (its point in the shape) and a number of its own. Every frame, the graphics card works out where each one is from its home, the time, the layer's knobs and the inputs, and from nothing else. There is no physics: no velocities, no forces between particles, no memory of the frame before. That is what lets a picture be asked for at any moment, and it is why movement can look mechanical if every particle is given the same instruction at the same instant. Two things in the standard behaviour work against that: each particle takes its turn (by its own number and by a smooth patch of noise over the picture, so neighbours go nearly together), and it travels on a curve. Drawing-in follows a growth order worked out once per layer: outward along the shape from where a pen would start.

What I chose, and what it costs:

- **Worked out afresh at every frame**, not compiled ahead. The heaviest scene the Studio allows (fourteen layers, twelve steps) takes about a sixth of a millisecond to answer. Simple and stateless was worth more than that.
- **Pausing lets the picture finish what it was doing.** Paused, there is no clock to follow, so the picture runs on by itself from where it was. Pressing play puts it back at the page's clock; if it had run on a long way, that is a visible step back. The alternative, freezing the picture's steps on pause, would mean a paused page shows a half-arrived picture for as long as it is paused.
- **One picture at a time.** Each leaves as the next arrives. Two at once would need the schedule to say so, not the score.
- **Not built:** particles that remember where they were; a step that changes a spectrum layer's colour (it has none to change); `to: "next"` as anything but a fade; `flow` along the strokes.

Now straightforward, and not done: a scrubber for a picture's movement in the Studio; the Studio's preview waiting for the word; exact frames for a reel.

## Open questions

- Should an image dropped in the document ever be shown to readers as itself? Assumed: no, only particles.
- Should a picture be able to stay while the next arrives over it? Assumed: no, it leaves.
