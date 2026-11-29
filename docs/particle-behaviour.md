# What a dot is asked to do: behaviour, and how it is painted

**Status: history.** How the design of `particle-blocks.md` was
reached, and every wrong turn. What is true of the engine now:
`particle-blueprint.md`.

Written 25 November 2026, designing with Craig. **Nothing here is
built.** No code was changed for it.

## 1. Where this came from

Craig saw the sail blur as the boat moved, and stopped the fix to
step back. His words:

- "I'd like to understand ... the nature of these specific layers ...
  we have movement going on where dots follow a path. That
  information is presumably somewhere. When we're asking a dot to
  follow a path ... we're asking a specific behavior."
- "We have some way of drawing. We have some way of defining that
  behavior. Have some way of painting that behavior."
- "I really want you to pressure test this ... the behavior of the
  dots, what we're asking, what's being painted, what's happening,
  everything about motion, what might be asked of in the future. We
  have wind, we have a lot of knobs to play with."

- "The painting layer is sort of like a projection of that, the logic
  that is above."

And he had said the rule itself long before (ledger 4.9, 21 Nov):
"colors only stretch if they follow a path, if they are moving
independently."

## 2. The idea, in one paragraph

A dot is always doing something it was asked to do. Whoever asks
knows what it is. Today each layer hands on only where the dot is, so
the asking is lost, and the strokes draw every moving dot the same.
The idea: **a behaviour is said in one place, with how it is to be
painted, and that goes with the dot.** Three things, as Craig put it:
a way of drawing, a way of defining a behaviour, a way of painting
that behaviour.

## 3. Everything that moves a dot today

Read from the code, not from memory.

**Asked by a form** (the book's words for it):

| Behaviour | What the dot does | Its knobs today | Follows a path? |
|---|---|---|---|
| Paint on a line (`arrows`) | Runs along a drawn line, keeping its place across the stream | path or swirl, speed and which way, reach, run, vary, strung | Yes |
| To and fro (`yoyo`) | Goes along its line and comes back, all together | seconds, speed | Yes |
| A short run (`runs`) | Each dot runs a short arrow of its own | which way and how far, speed | Yes |
| The brush (`stroke`) | A still dot slides a little along the way the brush went | how much | A very little one |
| A swing (`swing`) | Turns about a place with its part, to and fro | about, angle, pace, lag, part | No: it moves with its part |
| Coming and going | A dot rises as its round begins and falls as it ends | how long, for the whole book | Not a movement |

**Asked by a frame** (a scene's placing):

| Behaviour | What the dot does | Follows a path? |
|---|---|---|
| Carried sideways (`slide`) | Goes with its entity, round a stretch | No: it is carried |
| Standing | Stays where its entity is put | No |

**Asked by a page turn:**

| Behaviour | What the dot does | Follows a path? |
|---|---|---|
| The same dot | Goes from its place to its place, as its entity is placed anew | No: it is carried |
| Turned | Its entity is another form of itself; it shifts to a place near its own | No: "the particles actually just shift" (3.5) |
| Became | Leaves one entity for another, by a river | Yes |
| Goes, comes | Falls out of sight where it is; comes up where it is | Not a movement |

**And how motion is painted today:** one stroke length for the whole
show. A stroke is the way the dot came over that long. So every dot
that moves is drawn out, whoever asked it to move and why.

## 4. What the record asks about motion

| Ledger | The ask | Built? |
|---|---|---|
| 4.9, 4.24 | Only what follows a path is drawn out; a thing moved whole is not | No. This is the sail |
| 4.14 | "A river with long dots. And moving hills with smaller dots. Or wind with smaller dots." "The viscosity can happen per line." | No: one stroke length for all |
| 4.8 | A stroke is as long as the dot is fast; at rest, a dot | Yes: it falls out of what a stroke is |
| 4.13 | Fast in a page turn, slow on a page | Yes, as two separate settings |
| 3.7 | An entity moves from place to place smoothly | No: the words wait |
| 3.6 | The boat comes round through views in between | No: the word waits |
| 3.9, 7.6 | Paint let go: drift, fade, scatter, rise, fall | No: the word waits |
| 6.10 | Paint handed on from a named place ("the gold from a sail turns into a golden thread") | No: the word waits |
| 7.1 to 7.5 | Winds: how journeys are grouped and what line they keep to | As rivers; the scene's word waits |
| 6.14, 7.8 | How things go out and come in may vary; "30 different transitions" | In part: one way, with knobs |
| 4.12 | Effects layered out of the rules: twinkle, fireflies, leaves, a glow | Yes, but for the glow |
| 4.19 | "the behavior of these particles ... the arrival ... the death ... how [they] behave when they move" | Coming and going, yes |

## 5. The design that falls out

**One number more on each dot: how much of the way it came is drawn.**
None, and it is drawn as a dot however it moves. All, and it is drawn
out as now. Between, a shorter stroke.

- **Whoever asks a behaviour says it.** A form says it for its paint
  on a line. A page turn says it for a dot it sends by a river.
- **A default by behaviour, and a knob to change it.** What follows a
  path is drawn out; what is carried, turned, swung or standing is
  not. The book may say otherwise for one line or one form.
- **The strokes multiply.** They do not work out or guess what a dot
  is doing.

**Why it is the same shape as what is there.** The engine already
does this twice. How much of a dot is here (4.22: "the top layer says
one more fact ... a dot has one more number ... the drawing
multiplies"). And how long a dot has left. This is the third of the
same kind.

**The painting is a projection.** His word for it. Nothing about how
a dot looks is decided where it is painted. Everything that is seen
is the showing of something said above: where the dot is, how much of
it is here, how much of its way is drawn. A painter that decides
nothing can be swapped for another, which is the dream of
`particle-platform.md`.

**What it is not.** It does not hand the behaviour itself down the
layers. The behaviour stays where it is defined. What goes with the
dot is how it is to be painted. That keeps the layers as they are:
the strokes still know only dots.

## 6. The pressure test

Each line is something I tried to break it with.

| # | The case | Does it hold? |
|---|---|---|
| 1 | The sail, carried in a page turn | Yes. Its dots are "the same" or "turned": not drawn out |
| 2 | The river, running, on a page and through a turn | Yes. Drawn out at both ends and between |
| 3 | A dot of the boat that becomes a dot of the sky by a river | Yes, but the turn must say it, not mix it. A turn is an asker like a form |
| 4 | The moment it switches, at the tap and at arrival | Yes. At both the dot is at rest, so its stroke has no length to pop |
| 5 | Wing tips that lag, a sail that sways | Yes: they move with their part. Not drawn out |
| 6 | "River with long dots, hills with smaller dots, wind with smaller dots" (4.14) | Yes, and by the same number: a hill's line says a part of a stroke, a wind says less. One number answers 4.9 and 4.14 |
| 7 | An entity that moves across a page (3.7), or comes round through views (3.6) | Yes: carried and turned. Not drawn out |
| 8 | Paint let go: drift, scatter, rise, fall (3.9) | Yes: each is a behaviour with its own way of being painted |
| 9 | Paint handed on by name (6.10) | Yes: it travels a path, so it is drawn out |
| 10 | Thirty transitions (7.8) | Yes: a transition is an asker, and says how its dots are painted |
| 11 | A dot doing two things at once: running on a river that is itself carried | **Partly.** It is drawn out, and its stroke includes the carrying. Running paint on a fast-moving entity would smear the way it is carried |
| 12 | A thing carried very fast with no stroke at all | Holds, by his own word (4.10: no blur behind moving dots), but it has not been seen |
| 13 | More than length: a wider, fainter or glowing stroke for one behaviour | **Not by this number.** Each would be another number of the same kind. The card has room for one more today, and a known way to make more |
| 14 | The strokes needing to know which behaviour, not how much | **Would break it.** If a look depends on the behaviour's name, names must go down the layers, and the strokes stop knowing only dots. Nothing asked so far needs this |
| 15 | Behaviours put together freely (a swing and a short run and a brush, in any order) | **Not today.** What no arrow reaches is one fixed bundle. The idea does not need them freed; a platform might |
| 16 | A behaviour asked by a scene, across many entities (a wind that blows over a whole page) | Fits, but there is no asker at that height yet |

**What the test found.** It holds for everything asked so far, and
for the words that wait. It bends at two places that are known and
small (11, 13). It would break only if a look came to depend on the
name of a behaviour (14), and then the answer is more numbers, not
names.

## 7. What I am unsure of, and is Craig's

1. **The brush.** A still dot slides a little along the way the brush
   went. He once called it "a little path" (4.3). Drawn out, or not?
   It is small either way.
2. **Turning.** When the boat turns into another view, its dots
   shift. I have taken that as not drawn out, from 3.5. Is that
   right?
3. **The word.** In 4.14 he said "pace and brush". Is "brush" the
   word for how much of a dot's way is drawn?
4. **Case 11.** Leave running paint on a carried thing to smear with
   the carrying until it is seen to matter?
5. **How far to take "behaviour".** One number now, and let the
   second use (4.14) prove the idea? Or name behaviours as things of
   their own, each with its sums and its paint, which is the
   platform's road and a much larger piece?

## 8. My own view

- The idea is right, and it was his from the start (4.9).
- It is not a new layer. It is the third use of a shape the engine
  already has.
- I would not make "a behaviour" a thing of its own yet. One number,
  said by whoever asks, with a default and a knob. If 4.14 then drops
  out of the same number, as the test says it should, the idea has
  proved itself, and the larger step can be judged with two uses in
  hand.
- Before any of it is built: his answers to section 7, and Astra's
  read of today's mends.

## 9. Craig's turn of it: a behaviour is applied to something

After reading the five questions (25 Nov): "I think what we want to
do is actually define some of the rules around the behavior. I don't
necessarily care about what happens to these entities as they, for
example, move between stages. It's a matter of ... the behavior that
is defined when we apply specific behavior. For example, if we have a
path and we say that a dot should move along that path, then that is
clearly different behavior than ... an entity moving along a path."

And of the boat: "that's an entity moving along a path, and that may
or may not warrant a blur. I don't know. For this specific case, I
would say probably not because those dots are fixed. But then again, I
think what matters more is what falls out of the patterns that fit
together neatly."

**What this changes.** Sections 5 to 7 sorted behaviours by kind:
this one follows a path, that one does not. His cut is cleaner. The
same path, the same "move along it", is two behaviours by WHAT IT IS
APPLIED TO: a dot, or an entity. And page turns are set aside: the
rules are about a behaviour as it is applied, not about what a turn
does to an entity.

**The rules, as I would put them back to him. Not agreed.**

1. A behaviour is applied to something: a dot, a part of an entity,
   or an entity.
2. Applied to a dot, the motion is the dot's own. It is drawn out.
3. Applied to a part or an entity, its dots are carried. They keep
   their places in it, and are drawn as dots.
4. A path is only a path. Who is sent along it is said when it is
   applied.
5. Behaviours stack: a dot may run its own line inside an entity that
   is itself moving. A stroke shows the dot's own motion.

**What rule 5 costs.** Held strictly, it is the frame-relative
stroke of pressure-test case 11: the carrying must be taken out of
the stroke. The one number of section 5 keeps rules 1 to 4 and only
comes near rule 5.

**How today's behaviours sort under it.**

| Applied to | Behaviours today | Waiting in the record |
|---|---|---|
| A dot | Paint on a line; to and fro; a short run; the brush's slide | Paint let go (drift, rise, fall) |
| A part | A swing | |
| An entity | Carried sideways | Moving from place to place (3.7); coming round through views (3.6) |

## 10. Lego blocks, found by exercises

Craig (25 Nov): "What we're trying to do is compose a set of Lego
blocks that we can put together to come up with these visual effects.
And I suppose what we can probably do is run through a set of
exercises to figure out ... what those algorithms are so that they
actually fit neatly together."

**The method.** Take one effect at a time. Write it as blocks put
together. Note every place a block does not fit, or a new one is
needed. The blocks that survive every exercise are the set.

**The blocks I would start from.** A guess to be tested, not a
design.

| Kind of block | What it answers | First guesses |
|---|---|---|
| What it is applied to | Whose motion is this? | a dot; a part; an entity |
| A path | Along what? | a drawn line; a swirl; a short arrow; a stretch that goes round |
| A mover | What is done along it? | run along it; go to and fro; turn about a place; stay |
| Timing | When, and how alike? | pace; each a little different; each a little behind; in step |
| A life | Does it begin and end? | for ever; so far and then given again; once |
| Paint | How is it shown? | how much of its way is drawn; how strong; how big |

**The exercises.** Each is an effect the book has or the record asks
for.

| # | The effect | What it should teach |
|---|---|---|
| 1 | The river | The plainest case: dots, a path, run, given again |
| 2 | A star that twinkles | A life with almost no motion |
| 3 | A firefly rising | A short path of its own for each dot |
| 4 | A falling leaf | A few dots that must travel as one thing along a path. Is it dots on a path, or an entity on a path? |
| 5 | The galaxy | A swirl, rounds given again by chance, and the whole thing turned |
| 6 | Hills that breathe | To and fro, with a short brush |
| 7 | The gull's wings | A part that turns, its tips late |
| 8 | Clouds going by | An entity carried, and round again |
| 9 | The boat crossing, its sail swaying, a pennant streaming | All three at once: entity, part, dots. The test of stacking |
| 10 | The boat coming round to another view | An entity changing form |
| 11 | Paint let go like dust | A life that ends in a movement |
| 12 | A wind over the whole page | Something applied above an entity |
| 13 | A page turn by a river | Set aside for now, by his word; last |

**Not begun.** Which exercises, and in what order, is his.

## 11. The first four exercises, on paper

Craig: "Yes, the first four". Each is read from the book's file as it
is today, then written as blocks. Nothing built.

### Exercise 1: the river

- **Today:** one arrow drawn down the river's painting, with a pace.
  Every dot of the painting is on it. A dot keeps its place across
  the stream. At the end of the line it goes round to the start,
  falling out of sight as it ends and rising as it begins.
- **As blocks:** applied to dots; a path, a drawn line; run along it;
  at the end, go round; pace; drawn out in full.
- **Fits?** Yes. It is the plain case.
- **What it teaches:** "what happens at the end of the line" is a
  block of its own. Here it is "go round", and it is not said
  anywhere: it is what happens when nothing else is said.

### Exercise 2: a star that twinkles

- **Today:** each star runs a very short arrow of its own, a
  hundredth of the picture long, very slowly. The running is not the
  point. A dot falls out of sight at the end of a run and rises at
  the start, and that is the twinkle.
- **As blocks, honestly:** applied to dots; no path; stay; a life:
  come and go, each in its own time.
- **Fits?** No. Today a movement is used to get a life. There is no
  block for "comes and goes where it is".
- **What it teaches:** a life is a block apart from a mover. A
  twinkle is a life with no motion.

### Exercise 3: a firefly rising

- **Today:** the same word as the twinkle, with a long arrow: each
  dot rises from where it was painted, along an arrow of its own,
  and goes round. The painting is a scatter of specks; few are held.
- **As blocks:** applied to dots; a path, a short arrow, one for each
  dot from where it is; run along it; at the end, go round; drawn
  out.
- **Fits?** Yes.
- **What it teaches, two things.** (1) "An arrow of its own for each
  dot" and "an arrow drawn in one place" are the same block, placed
  two ways. Today they are two words with two sums. (2) The painting
  here is not a picture. It is a field of places to begin from.

### Exercise 4: a falling leaf

- **Today:** the leaf is an entity a tenth of the page wide. Its
  arrow starts in the leaf and runs to thirteen leaf-heights below
  it. Its dots run that line. Two knobs keep them together: each sets
  out a little behind its place, and each drifts a little.
- **As blocks, by Craig's cut:** applied to the entity; a path, a
  drawn line on the page; run along it; at the end, go round (it
  falls again); not drawn out. And, if wanted, applied to its dots: a
  small drift.
- **Fits?** No, twice. (1) It is an entity on a path, made out of
  dots on a path that are held together by a knob. (2) Its path is
  where on the page it falls, but it is written inside the leaf, in
  leaf-heights.
- **What it teaches:** this is his example exactly. And a path has a
  home: one drawn for dots belongs to the painting; one an entity
  travels belongs to the scene.

### What the four found

| # | Finding | From |
|---|---|---|
| 1 | The end of a line is its own block, and today it is spread over four knobs and one silence | 1, 3, 4 |
| 2 | A life is apart from a mover. A twinkle fakes a life with a movement | 2 |
| 3 | An arrow in one place and an arrow for each dot are one block, placed two ways | 3 |
| 4 | An entity on a path is faked with dots held together by a knob | 4 |
| 5 | A path has a home: the painting, for dots; the scene, for an entity | 4 |
| 6 | A painting plays two parts: a picture, and a field of places | 3 |

## 12. The rules of an arrow

Craig, as the exercises were being worked: "when you draw a line, you
can draw an arrow, a direction for where particles flow. What would
be good is to define ... what those rules might be ... in various
scenarios."

And why it matters: "because in the UI we will draw lines + arrows to
indicate where we want stuff to flow"; "we may want a boat for example
flowing on a line".

So an arrow is something an author DRAWS. Every rule below has to be
sayable by a drawing and one or two choices, not by numbers typed in
a file. And the same drawn arrow must serve paint and a whole boat.

Put back to him. Not agreed. Where the engine already keeps a rule,
it says so.

**What an arrow is.** A line, and a direction along it. Nothing more.
Everything below is said when it is applied.

**1. Where it is drawn.**

| Drawn on | It moves with | For |
|---|---|---|
| A painting | The entity, wherever that is put | Paint flowing inside a thing |
| Each dot, from where it is | That dot | A field of small movements |
| The scene | Nothing: it is a place on the page | A thing travelling |

**2. Who it takes.**

| Applied to | Who goes along it | Kept today? |
|---|---|---|
| Dots | Those within its reach; each goes to the nearest arrow that reaches it; one that none reaches stays | Yes |
| An entity | The whole of it, its dots keeping their places in it | No |

**3. What a dot keeps as it goes.** Its place across the stream, as a
share of how wide the stream is there: drawn in at the narrows,
spread in wide water. And where along the line it began: anywhere,
not all at the start. *(Kept today: 4.5.)*

**4. What happens at the end of the line.** One of these, said, never
left unsaid:

| At the end | The scenario | Today |
|---|---|---|
| Go round | A river that never stops | What happens when nothing is said |
| So far, then given again | The galaxy: a dot runs a part of the line and begins again as another dot of the painting | `run` |
| Turn back | Hills that breathe | `yoyo` |
| End | Paint let go, a spark | Not kept |
| Arrive and stay | An entity going from place to place | Not kept |

**5. Pace.** How fast. Each a little different, or all alike. Each a
little behind, or in step. *(Kept today: `speed`, `vary`, `strung`.)*

**6. Which way.** The arrow's. Turned round, the other way. *(Kept.)*

**7. How it is painted.** Applied to dots: drawn out, by as much as
is said. Applied to an entity: not drawn out, unless said.

**8. When it stacks.** An arrow on a painting goes wherever the
entity goes. If the entity is itself on an arrow of the scene, the
dot's stroke shows its own flow.

**Scenarios, to test the rules by.**

| Scenario | Drawn on | Applied to | At the end | Painted |
|---|---|---|---|---|
| River | Painting | Dots | Go round | Long strokes |
| Galaxy | Painting, a swirl | Dots | Given again | Strokes |
| Hills | Painting | Dots | Turn back | Short strokes |
| Firefly | Each dot | Dots | Go round | Strokes |
| Spark, or dust let go | Each dot | Dots | End | Strokes, fading |
| Falling leaf | Scene | Entity | Go round | Dots |
| Boat crossing | Scene | Entity | Arrive and stay | Dots |
| Clouds | Scene, a stretch | Entity | Go round | Dots |
| Pennant on the boat | Painting, and the boat on the scene | Dots, inside an entity that moves | Go round | Strokes of its own flow |

**What I notice.** Clouds going by, which the engine has as a word of
its own ("slide"), is this same block: an entity on an arrow of the
scene that goes round. So are the three words that wait for an
entity moving from place to place.

**What drawing it leaves to be said.** A line with an arrowhead says
where and which way. It does not say who goes along it. In a UI that
is one choice at the moment of drawing: this paint, or this thing.
Where the line is drawn can offer the likely answer (over a painting:
its paint; from a thing out across the page: the thing), but the
author must be able to say the other.

## 13. Exercises 5 to 9, on paper

Craig: "Yes, 5 to 9". Read from the book's file as it is today.
Nothing built.

### Exercise 5: the galaxy

- **Today:** two arrows along its arms. Dots within reach of an arm
  run inward a third of the way and are given again as another dot of
  the painting, where that one was painted. What no arm reaches (the
  core) stays. The scene turns the whole of it.
- **As blocks:** applied to dots; two paths on the painting; reach;
  run onward; at the end, given again; drawn out. And the entity,
  turned by its frame.
- **Fits?** Yes.
- **What it teaches.** (1) "Given again" must say WHERE again: at the
  start of the line, or where another dot was painted. The second
  keeps the galaxy's shape. (2) A form is cut up by its arrows: what
  each reaches, and what none does. (3) The arrow is in the painting
  and the turning is the frame's, and they do not touch. That is rule
  8 holding. But it argues the open question: a line drawn on a
  painting should be measured in the painting, flat, however the
  thing lies.

### Exercise 6: hills that breathe

- **Today:** three arrows over the hill. Each stream goes one way and
  comes back, all together, each line in its own time (16, 19 and 23
  seconds) and alternate lines the other way.
- **As blocks:** applied to dots; a path on the painting; TO AND FRO
  along it, in step; a short stroke.
- **Fits?** Not as I had it. I listed "turn back" as something that
  happens at the end of a line. It is not. No dot reaches an end. The
  whole stream sways.
- **What it teaches:** to and fro is a way of moving, not an ending.
  So there are two ways to move along anything: onward, and to and
  fro.

### Exercise 7: the gull's wings

- **Today:** each wing is a named part of the painting. It turns
  about a place near the body, to and fro. The farther a dot is from
  that place, the later it moves. Her five forms are the same blocks
  with other numbers; perched has the swing and is told to hold
  still.
- **As blocks:** applied to a part; about a place; to and fro; each a
  little behind, by how far out it is; not drawn out.
- **Fits?** Yes.
- **What it teaches.** (1) A painting gives a third thing: its named
  parts. (2) "Each a little behind" is one block. The wing's lag and
  the leaf's stringing-out are the same idea, measured from a place
  or along a line. (3) Two forms may differ only in numbers; going
  from one to the other could be the numbers changing.

### Exercise 8: clouds going by

- **Today:** one word, a pace. The whole bank goes sideways. The path
  is not said: it is always level, and as long as the page and a bit.
  What leaves one side comes in at the other, each place by itself.
- **As blocks:** applied to the entity; a path on the scene; onward;
  at the end, go round; not drawn out.
- **Fits?** Yes, once the path is drawn and not assumed.
- **What it teaches:** "go round", for an entity, has two meanings. A
  bank of cloud goes round place by place, so it never ends. A leaf
  goes round as one thing: all of it leaves, then all of it comes
  again. The author must be able to say which.

### Exercise 9: the boat crossing, its sail swaying, a pennant streaming

- **As blocks, four at once:**

| Applied to | The block |
|---|---|
| The boat | Along an arrow on the scene, onward, arrive and stay |
| The boat | About a place near its keel, to and fro: rocking |
| The sail, a part | About its foot, to and fro: swaying |
| The pennant's dots | Along an arrow on the painting, onward, go round, drawn out |

- **Today:** the rocking is there, written out the same on each of
  the boat's sixteen views. The crossing is not: the words wait.
  There is no pennant.
- **Fits?** The blocks fit. The engine does not, in three places:
  1. **Paint on a line does not take a swing.** Only paint that no
     arrow reaches swings. A pennant on a rocking boat would stream
     and not rock.
  2. **The boat's rocking is the boat's**, and is said sixteen times,
     once for each view.
  3. **Nothing moves an entity within a scene** but being carried
     level.
- **What it teaches, the most of the nine.**
  1. **Stacking is nesting.** A dot is in a part, a part in an
     entity, an entity in a scene. Each block moves one of those
     inside the next. Put that way there is no order to argue about.
  2. **What a stroke of a dot's own flow is.** Rule 5 said a stroke
     shows only the dot's own motion. Nesting says how, with nothing
     taken away: ask where the dot was a moment ago IN its part, and
     place that by where the part, the boat and the scene's arrow
     have it NOW. The engine can ask that, because everything in it
     is worked out from the time alone. This wants checking against
     the strokes as they are built, and it has not been.

### What these five found

| # | Finding | From |
|---|---|---|
| 7 | Movement is a small grid: along a path or about a place; onward or to and fro; applied to a dot, a part or an entity | 6, 7, 9 |
| 8 | "Given again" must say where again: the start, or another dot's place | 5 |
| 9 | "Go round" for an entity: place by place, or as one thing | 8 |
| 10 | "Each a little behind" is one block: from a place, or along a line | 7 |
| 11 | A painting gives three things: a picture, a field of places, named parts | 7 |
| 12 | What is the entity's is said again on each of its forms | 9 |
| 13 | Stacking is nesting: dot in part in entity in scene | 9 |
| 14 | Paint on a line does not take its part's or its entity's swing today | 9 |
| 15 | A stroke of a dot's own flow needs nothing taken away: the dot's own past, carried as now | 9 |
| 16 | A line on a painting is measured in the painting, flat. The rules settle the open question | 5 |

### The grid, filled in

| | Onward | To and fro |
|---|---|---|
| **A dot, along a path** | River, galaxy, firefly | Hills |
| **A dot, about a place** | (a whirl of paint: not asked) | (not asked) |
| **A part, about a place** | (a wheel, a windmill: not asked) | Wings, a swaying sail |
| **An entity, along a path** | Clouds, a leaf, the boat crossing | (a thing pacing: not asked) |
| **An entity, about a place** | (a thing spinning: not asked) | The boat rocking |

Seven of the book's effects are in it, and three the record waits
for. The empty squares are effects nobody has asked for that the
blocks would give for nothing.

## 14. Exercises 10 to 13, on paper

Craig: "Yes, 10 to 13". Nothing built.

### Exercise 10: the boat coming round to another view

- **Today:** the boat has sixteen views, each a painting. A scene
  says which. It changes view only at a page turn: each dot goes to a
  place near its own in the next view. Coming round through the views
  between (3.6, "Much smoother") is a word that waits.
- **As blocks:** applied to the entity; BECOME another form; through
  these on the way; over so long; not drawn out. Each dot shifts to
  its place in the next ("the particles actually just shift", 3.5).
- **Fits?** Not in the grid. It is not along a path and not about a
  place. It is a third thing a block can do.
- **What it teaches.** (1) There are three verbs, not two: move along
  a path, turn about a place, become. (2) The heart of "become" is
  which place in one form answers to which in the next. That belongs
  to the two forms, and could be made once, as a form is. (3) Views
  in a row are a line of their own: the boat may go onward through
  them, or to and fro between two. The same manners apply. (4) It is
  wanted inside a scene too: a boat that turns as it crosses is this
  stacked on exercise 9.

### Exercise 11: paint let go, like dust

- **The record:** "it should just drift away ... Kinda like dust";
  then "they should just fade out"; then "scatter looks good. what
  about fade?" And a way of going is one of fade, scatter, rise, fall
  (7.6). Arriving is the same, mirrored (6.7).
- **Today:** a dot that goes falls out of sight where it is. The word
  for more waits.
- **As blocks:** applied to dots; a life that ends; and, if wanted,
  an arrow for each dot (exercise 3's block), onward, ending at its
  end. Fade is the life alone. Rise and fall are one arrow for all.
  Scatter is an arrow for each, each its own way.
- **Fits?** Yes, with nothing new but two things said.
- **What it teaches.** (1) A way of going is not a block. It is a
  life and an arrow put together. (2) An arrow for each dot must say
  which way: the same for all, each its own, or away from a place.
  (3) Every block so far ran for as long as the scene. This one
  begins AT A MOMENT. So does a boat setting out. A block has a
  beginning: with the scene, or at a cue. (4) Played backward it is
  arriving, for nothing, because everything is worked out from the
  time.

### Exercise 12: a wind over the whole page

- **The record:** a wind is lines, how far apart, which line a dot
  picks, how closely it keeps to it (7.4). "A leaf catching wind."
  "Wind with smaller dots."
- **It is three different things, and the exercise is to tell them
  apart:**

| A wind as | As blocks | Fits? |
|---|---|---|
| Many things carried by one wind (all the leaves) | One arrow on the scene, applied to every entity within its reach | Yes: reach, one level up |
| Paint lifted from things and carried | Exercise 13 | Yes |
| A push on other blocks (the sail sways more, clouds go faster) | A value said on the scene that blocks below may read | Not a block. It is a value handed down |

- **What it teaches.** (1) Reach works the same at both levels: dots
  within reach of an arrow on a painting; entities within reach of an
  arrow on a scene. The nesting is the same shape all the way up.
  (2) "How closely it keeps to its line" is a knob of moving along a
  path. (3) Some things are not blocks but values that are handed
  down. He said it early (2.5): "That boat inherits the stage
  settings."

### Exercise 13: a page turn by a river

- **Today:** the turn pairs every dot of one scene with a dot of the
  next, and sends each on its own time. Dots that change entity go by
  a river made by chance. It is a layer of its own.
- **As blocks:**

| What | The blocks | Already met in |
|---|---|---|
| A thing on both pages | The entity goes from where it stood to where it stands, along a path, and arrives; and becomes its next form | 9, 10 |
| Paint that changes hands | Let go; an arrow on the scene from the one to the other; run onward, each a little behind; arrive and be that dot; drawn out; less seen on the way | 3, 11 |
| Paint that only goes, or only comes | A life that ends, or begins | 11 |

- **Fits?** Yes. All of it is made of blocks already found.
- **What it teaches.** (1) A page turn is not a different kind of
  thing. It is the same blocks, begun at a cue, between two scenes.
  (2) It is "become", one level up: a scene becoming the next scene,
  as an entity becomes its next form. He said this too (2.3): "Scenes
  share similar properties to entities." (3) What is special to it is
  small: which dot answers to which, that the river is made and not
  drawn, and that everything ends together. (4) Paint handed on by
  name (6.10, "the gold from a sail turns into a golden thread") is
  the same with the arrow drawn by the author. (5) **On the sail.** I first
  wrote here that the turn staggers the boat's dots. I then measured
  it, and that is wrong: in a turn every dot of the boat sets out at
  the same tick and takes the whole window. It is already carried in
  step. What its dots do in a turn is go with the boat as it is
  moved, grown and turned to its next view: all three are applied to
  the entity. So by rule 3 they are drawn as dots, and the smear has
  one cause only: the strokes draw every motion.

## 15. The set, on one page

After thirteen exercises. **A proposal. Not agreed, not built.**

**Where things are: one nesting.** A scene holds entities. An entity
has parts. A part has dots. A block is applied to one of these and
moves it inside the one that holds it.

**The blocks.**

| Block | Its choices |
|---|---|
| **Verb** | Move along a path. Turn about a place. Become another. Stay |
| **Manner** | Onward. To and fro |
| **An arrow** | A line and a direction. Drawn on a painting, on each dot, or on the scene |
| **Who** | What is within its reach, at the level it is drawn on. Or the one thing named |
| **The end** | Go round (place by place, or as one). Be given again (at the start, or at another's place). End. Arrive and stay |
| **Timing** | How fast, or how long. Alike, or each a little different. In step, or each a little behind. From the start, or from a cue |
| **A life** | For ever. Or it begins and ends, rising and falling |
| **Paint** | How much of its own way is drawn. How strong. How big |
| **A value handed down** | Said on a scene or an entity, read by what is inside it |

**The rules.**

1. A block is applied to something: a dot, a part, an entity, a
   scene.
2. Applied to a dot, the motion is the dot's own, and is drawn out.
3. Applied to anything larger, what is inside is carried, in step,
   and is drawn as dots.
4. A path is only a path. Who goes along it is said when it is
   applied.
5. Stacking is nesting. A stroke is the dot's own past, carried by
   what holds it as that is now.
6. What happens at the end of a line is always said.
7. A line on a painting is measured in the painting.
8. What is an entity's is said once, not on each of its forms.
9. Painting decides nothing. It shows what was said above.

**What one block can be, at each level.** The same shape, three
times.

| | A dot | An entity | A scene |
|---|---|---|---|
| Move along a path | Paint flows | A thing travels | (a page that pans: not asked) |
| Become | Given again as another dot | Another view of itself | A page turn |
| Within reach of an arrow | Dots, on a painting | Entities, on a scene | |

**Every effect, as blocks.**

| Effect | Applied to | Verb, manner | Arrow on | The end |
|---|---|---|---|---|
| River | Dots | Along, onward | Painting | Go round |
| Twinkle | Dots | Stay | | A life |
| Firefly | Dots | Along, onward | Each dot | Go round |
| Falling leaf | Entity | Along, onward | Scene | Go round, as one |
| Galaxy | Dots | Along, onward | Painting | Given again, at another's place |
| Hills | Dots | Along, to and fro | Painting | |
| Wings | Part | About, to and fro | | |
| Clouds | Entity | Along, onward | Scene | Go round, place by place |
| Boat crossing | Entity | Along, onward | Scene | Arrive and stay |
| Boat rocking | Entity | About, to and fro | | |
| Boat coming round | Entity | Become, onward | | Arrive and stay |
| Dust | Dots | Along, onward, from a cue | Each dot | End |
| A wind | Entities in reach | Along, onward | Scene | |
| Page turn | Scene | Become, from a cue | | Arrive and stay |

## 16. What the engine has of this, and what it lacks

Said plainly, so the size is not hidden.

| The set asks for | The engine today |
|---|---|
| A dot along a path, onward and to and fro | Has it |
| A part about a place, to and fro | Has it, but not for paint that is on a line |
| An entity along a path | Only level, and only round: "slide". Three words wait |
| Become, for an entity | Only at a page turn |
| An arrow as one block, placed three ways | Two words and two sums; none on the scene |
| The end, always said | Spread over knobs; "go round" is unsaid |
| A life, apart from a movement | Only as a side of a movement |
| From a cue | Only the page turn |
| In step for what is carried | Has it: in a page turn a thing on both pages sets out and arrives as one (measured) |
| How much of its way is drawn | One length for the whole show |
| A stroke of the dot's own past | The stroke is all of its motion |
| A line measured in the painting | Measured as the thing lies |
| What is an entity's said once | Said on each form |
| A page turn made of the same blocks | A layer of its own, with its own rules |

**My honest view of the size.** This is not a fix. It is the words of
the book and most of what makes a scene, said again from fewer
parts. It is also what the platform plan was reaching for, found from
the other side: a small set of blocks an author can draw with.

**What I would not do** is build the set. I would pick the one step
that shows the most for the least, build it as the blocks say, and
see whether it sits as neatly in the code as it does on paper.

## 17. The author's walk through, and what goes on and off the table

Craig (25 Nov), on what someone building a story would expect:

- "somebody might draw a boat that goes to the AI. The AI takes the
  boat, takes a picture from various angles, and creates a sprite out
  of that doodle."
- "then the user creates another doodle, creates a line, and then
  defines a flow of water, for example, or wind."
- "Maybe they tell the AI to create a bunch of doodles and create
  something that looks like wind."
- "Maybe they have a set of particles that are flowing on the lines
  ... at various times randomly."
- "Also fading in, there's a decay when a particle appears and then
  disappears."
- "what happens [in] the transition as well ... the flow of the
  particles ... must continue as they navigate to their next place."
- "Particles that also decay and die that aren't used that are left
  over on the screen."
- "what happens when particles move from ... a stationary object,
  such as a boat."
- "the potential of reusing color from another entity ... the red
  part of a sail becomes a red thread. I don't know if that fits."

And the principle to sort them by:

- "I do, however, want to make sure that everything that we're
  talking about actually does fit together, and anything that doesn't
  fit, we kind of put off the table for a little bit or discuss
  aside."
- "it's the Lego blocks that I really care about. It's the system
  that we really care about, and the limitation of this system is
  okay, we don't have to have it do everything that we want. That's
  actually pretty expected. It should be limited. That's what makes
  it fun."

### His walk through, as blocks

| What the author does | As blocks | Fits? |
|---|---|---|
| Draws a boat; the AI makes views of it | An entity with forms, one for each view | Yes. Making the views is outside the engine |
| Draws a doodle and a line, for water | An arrow on a painting, applied to its dots, onward | Yes: exercise 1 |
| Asks the AI for doodles that look like wind | Several arrows on the scene | Yes. The AI is an author of arrows, as the user is |
| Particles on the lines, at various times, randomly | Timing: each begins at its own time, by chance | Yes, with one choice added to timing: "each at its own time" |
| A particle fades in, and decays | A life: it rises and falls | Yes: built |
| The flow must continue through a transition | A rule for how blocks JOIN, below | Yes, and it is the most useful thing in the list |
| Left-over particles decay and die | A life that ends | Yes: built |
| Particles leave a still thing, like a boat | Let go; an arrow on the scene; arrive | Yes: exercise 13. From rest, it sets out from rest |
| The red of a sail becomes a red thread | The same, with WHO said as a part of the sail, and the part named by its colour | Fits, with one thing added: a part may be named by its colour |

**The rule his sixth line adds: how blocks join.** A Lego block is
its studs. When a dot passes from one block to another (from flowing
on its line to travelling to its next place), it leaves the way it
was going, at the pace it had, and arrives the way its new block is
going. He set this down on 21 November (6.2: "the brush stroke should
follow the path it was already on and transition over into the new
path ... not abruptly changing direction"). In the engine it already
falls out, for a reason worth keeping: during a turn both ends go on
doing their own block, and the turn only carries the dot from the one
to the other.

**Rule 10. Blocks join without a break:** a dot leaves a block as it
was going, and arrives as the next is going.

**Who makes what.** The author draws and chooses. The AI makes
paintings, views and lines. Both hand the engine the same thing: a
book that is plain data. That bone is already there, and this is what
it is for.

### On the table: what fits

1. One nesting: scene, entity, part, dot.
2. An arrow: a line and a direction, drawn on a painting, on each
   dot, or on the scene.
3. Who it takes: what is within reach, or a thing or part named. A
   part may be named by its colour.
4. Move along a path, or turn about a place; onward, or to and fro.
5. The end, always said: go round, be given again, end, arrive and
   stay.
6. Timing: how fast; alike or each a little different; in step or
   each a little behind; from the start, from a cue, or each at its
   own time.
7. A life: for ever, or rising and falling.
8. Paint: how much of its own way is drawn.
9. An entity with forms, and changing from one to the next.
10. Blocks join without a break.

### Off the table, for now

Each fits badly or has no second use yet. None is thrown away.

| Set aside | Why |
|---|---|
| A wind that pushes other blocks (the sail sways more) | It is not a block. It is a value handed down, and I have only one use for it |
| "Become" as one block for a dot, a view and a page turn | A likeness I noticed, not something shown. Changing view stays; the claim that all three are one goes aside |
| Looks beyond length: wider, fainter, a glow for one behaviour | Each wants another number. Nothing asked needs them yet |
| The empty squares: a spinning thing, a whirl of paint | Nobody has asked |
| An author marking a part by drawing round it | Parts come from the painting, or from a colour. Drawing them is a UI question |
| A stroke that leaves out the carrying, for paint on a moving thing | The rule is right (rule 5). Building it waits until something shows it |
| Rebuilding a page turn out of these blocks | It is made of them on paper. It works today as it is |

**What limits the system, on purpose.** Three levels and no more. Two
verbs of movement. One arrow. A handful of endings. If an effect
cannot be said with these, the answer is first "not in this system",
and only after that "should the system grow".

## 18. Held against the storybook

Craig (25 Nov): "I want to make sure that this ... [respects] the
design and the storybook animation that we came up with. I just want
to make sure that it's actually aligned."

**How it was checked.** Not from memory. Every word the book's file
uses was counted (`playground/demos/book/the-gull.json`: 32 entities, 53
forms, 12 scenes), with who uses it, and what changes for each entity
from one page to the next. Each was then held against the blocks.

### Every word of motion the book uses

| The book's word | Used by | As blocks | Aligned? |
|---|---|---|---|
| `arrows` (path, swirl, speed, reach) | 17 forms: sky, river, meadow, hills, waves, leaves, galaxy | An arrow on a painting, applied to dots within reach, onward | Yes |
| `yoyo` | The three hills | Along a path, to and fro | Yes |
| `run` | The galaxy | The end: given again, at another's place | Yes |
| `vary`, `strung` | The five leaves | Each a little different; each a little behind | Yes. But the leaf itself is an entity on a path |
| `runs` | Twinkle, fireflies | An arrow for each dot. The twinkle is really a life | Yes |
| `swing` (about, angle, pace, part, phase, lag) | 28 forms: the gull, the boat | About a place, to and fro, on a part or the entity; each a little behind | Yes |
| `still` | The gull, perched | A block that is there and held | Yes |
| `stroke` | Ground, the maple | Each dot along the way the brush went there, to and fro: an arrow for each dot | Yes |
| `slide` | Clouds | An entity along a path on the scene, go round | Yes |
| `only` | The maple's four parts | Who: a named part of a painting | Yes |

Every one is sayable. None of the book's motion is outside the set.

### Every word that waits

| The word | Used | Its home in the blocks |
|---|---|---|
| `paintFrom` | 31 times, 11 entities | Who: the paint of a thing named. This is the red sail and the red thread, and the book leans on it more than on any other waiting word |
| `wind` | Every page | Arrows on the scene, for paint that changes hands |
| `arc`, `takes` | The gull; one page | An entity along a path, and how long it takes |
| `through` | The boat, once | Changing view, through the views between |
| `loose` | Fireflies | A life that ends in a movement |

Every word that has waited since the start has a home. That is the
strongest sign of alignment I have: the blocks were not shaped to fit
these, and they fit.

### What the book has that the blocks did not: one real gap

**Between pages, things do not only move. They change size, depth and
which way they face.**

| Who | What changes between pages |
|---|---|
| The boat | Where, how big (0.12, then 0.26, then 0.3 of the page), and its view |
| The gull | Where, how big, how deep, her form, and which way she faces |
| Hills, mountain, trees | Where |
| The sky | Its form: and the forms differ only in how fast its paint runs |

"Move along a path" says only where. The boat coming nearer is also
growing.

**The mend, and it is one the bones already have.** An entity is
placed by its frame: where, how big, how deep, which way. So for an
entity, a block does not move it. **A block changes its frame.**
Going from one place to another along a path is the frame changing:
where, and with it how big and how deep. Rocking is the frame's
angle, to and fro. Facing the other way is the frame. This is the
form and the frame of the blueprint, with time added. It makes the
set smaller, not bigger.

**And one thing the book does that I had set aside.** The sky's three
forms are one painting with three paces. "A block's numbers changing
from one page to the next" is not a guess about the future. The book
does it.

### What the book says that is not behaviour, and stays where it is

`painting`, `density`, `paint`, `swell`, `bulge`, `lies`, `tilted`,
`depth`, `on`, `under`. These say what is drawn and how it stands.
They are his "some way of drawing". The blocks do not touch them.

### The verdict

- **Aligned.** Every motion in the storybook can be said with the
  set, and every waiting word has a home in it.
- **One gap, mended by a bone already there:** for an entity, a block
  changes its frame.
- **Two things I had wrong or had set aside, put right by the book:**
  the leaf is an entity on a path, and numbers changing between pages
  is real.
- **Not checked by this:** how any of it looks. This is the words of
  the book held against the words of the set.

## 19. Pace and brush are two things

Craig (25 Nov): "That's totally fine. We're just trying to figure out
what the algorithm looks like. We don't need to be aware of how it
looks, per se." And: "we may want to have entities move at different
paces ... a river that moves down a stream and then it has longer
strokes than ... hills that have a slight movement to them as well.
The river would have longer strokes; the hills would not. Both would
move really, really, really slowly because we're building a storybook
and we don't want to have too much movement that would distract the
reader."

He said the same on 23 November (4.14): "A river with long dots. And
moving hills with smaller dots." "A viscosity of the air ... slower
moving waves, and longer tails." "The viscosity can happen per line."
"Pace and brush: Yes, those two."

**What this asks of the algorithm.** A long stroke on a thing that
moves very slowly.

**Why today cannot do it.** A stroke is the way a dot came over one
length of time, the same for the whole show. So how long a stroke is
on the page is only how fast the dot is. Slow paint has short
strokes. The river and the hills, both slow, both get almost none.

**The algorithm.** Two numbers, said apart:

| Number | What it is | Said in |
|---|---|---|
| **Pace** | How fast the dot goes along its path | Lengths a second |
| **Brush** | How far back in its own past its stroke reaches | Seconds |

How long a stroke is on the page is the one times the other. That is
his rule of 21 November (4.8): "Length of the dot is a combination of
stillness along speed. If motionless they should just be dots."

| | Pace | Brush | Its stroke |
|---|---|---|---|
| River | Very slow | Long | Long |
| Hills | Very slow | Short | Barely a dot |
| A carried sail | However fast it is carried | None | A dot |

**What it changes in section 5.** I had the number as "how much of
its way is drawn", a share of the show's one stroke. It is better
said as a time, on the arrow. A share cannot give the river a long
stroke without giving everything one. A time can.

**Where pace and brush are said.** On the arrow, since "the viscosity
can happen per line". And if not there: on the entity, the scene, the
book, the nearest winning. A storybook says "slow" once, for the whole
book, and a river says its own brush. This is his own (2.5): "That
boat inherits the stage settings."

**So one thing comes back onto the table.** In section 17 I set aside
"a value handed down", having one use for it. Pace and brush are two
more, and his. It stays limited: a number said higher up is the
number lower down unless that says its own. Nothing pushes anything.

**What it costs.** The strokes today keep where every dot was over
the longest stroke in the show. A long brush on the river makes that
the river's. But finding 15 offers another way for paint on a line: a
dot's own past is worked out from the time, so its stroke can be
asked for directly, however long, with nothing kept. Not checked.

## 20. Timing, thought out loud

Craig (25 Nov), and he said he was thinking out loud: "Transition
timing ... is probably another thing that we want to make sure that we
have some control over. Maybe some variability around timing
functions as well, or transitions as well. I suspect that this is all
over ... a specific window. I think about how a movie editor works,
and if you run the whole thing start to finish, these scenes follow
sort of like keyframes, and so these transition functions ... allow
for frames to be shortened or lengthened."

**Notes, not a design.**

**What the engine has of it today.**

- A page turn has one window, in seconds (5 as judged).
- It has one timing function, from a list of eight, that may be
  turned while it plays. None can double back.
- Inside the window each dot has its own start and its own length,
  and a river's dots set out more or less together.
- What is shown is worked out from the tick alone: any tick, in any
  order, forward or back. So lengthening or shortening is only asking
  with another time.

**How his picture sits on the blocks.**

| His words | In the set |
|---|---|
| Scenes as keyframes | A scene is the frame of every entity in it. Between two scenes, each entity's frame goes from the one to the other (section 18) |
| A specific window | Timing: from when, and how long |
| A timing function | Timing: how a block's own time passes inside its window |
| Shortened or lengthened | The window's length. What is inside stretches with it |
| Variability | Each a little different; each a little behind |
| Run start to finish | A list of cues at set times. A reader's tap is a cue given live. The blocks are the same for both |

**What it suggests.** Windows nest as things do. A page turn has a
window; each entity's change sits inside it; each dot's journey
inside that. Time would be handed down like pace and brush: stretch
the outer, and everything inside stretches with it.

**One question it raises, for when he wants it.** A dot's rising and
falling takes its own time today, in seconds. If a window is
shortened, does that shorten too, or stay as it is?

**Not on or off the table yet.** He is thinking.

**Functional, as a preference.** Craig (25 Nov): "If it can be made
functional, even better, if we can. That would be ... my general
preference, and I'm assuming that we can. But I also want to be
considerate about ... our constraints, and so ... this would be a
preference." He asked for it at the start (2.2). It is already a bone
of the engine: everything shown is worked out from the time, and a
test holds it. So every block is to be a plain sum: given what it was
told and a time, where is the thing. Nested windows are then one sum
inside another.

**Where the constraints are.** None breaks it; each is to be kept in
view.

| Constraint | Why it is still functional |
|---|---|
| A reader taps when they like | What was tapped, and when, is the one thing kept. Given that, all else is worked out |
| Which dot goes to which is worked out once, at a tap | It is made from the two scenes, the tap's time and its chance, and from nothing else |
| Chance | Always from a number that is said, never from the machine but where a turn is told nothing |
| The strokes keep where dots were | Only so as not to ask twice. Asked afresh, the same answer |
| The card counts to seven digits | It is told again from the processor as time goes on |

## 21. Read cold, and found wrong in eleven places

Craig (25 Nov): "what I want to do is actually write everything down.
I want your confidence about that. Let's pressure test what we
currently have." And: "I would also love to get an extra set of eyes
on this."

**Written down:** `particle-blocks.md`, with how sure I am beside
each part.

**Read cold** by a reader who did not write it. Eleven findings. I
checked the main ones against the book's file and the code, and they
hold. **This page is left as it was written, as the record of how the
design was reached. Where it and `particle-blocks.md` differ, that
page is right.**

**What this page says that is wrong.**

| Where | What it says | What is so |
|---|---|---|
| Sections 13, 15, 18 | The falling leaf is an entity on a path | It is dots on a path, each a little behind. Carried whole it is the "blob" Craig rejected on 21 November |
| Section 18 | Every word that waits has a home in the blocks | The wind and paint handed on belong to the page turn, which the blocks do not say |
| Section 17 | Paint handed on is "who: a thing named", perhaps by colour | It is a line of descent across the book: 20 of 31 uses are on a thing already there, 5 name a source not on the page before. Nothing asks for colour |
| Sections 13, 15 | A stroke of a dot's own past "needs nothing taken away" | It needs a second time through every layer, on processor and card |
| Section 18 | "A block changes its frame" makes the set smaller | It is large: three things are fixed for a scene today |
| Section 19 | A long brush costs memory | Memory is fine. A brush for each arrow is a rework of three files |
| Section 17, rule 10 | Flow continuing through a turn "already falls out" | Only with a timing curve flat at both ends, and only between two scenes |
| Section 13 | No dot of a hill's stream reaches an end | About one in fourteen does, and is turned back |
| Section 15 | A page that pans: not asked | Asked (4.1), and the book does it by hand on three pages |
| Section 18 | Swings: the gull and the boat | Also the maple and the trees. And the boat's paintings have no parts |

| Section 20 | Lengthening a window "is only asking with another time" | False for a page turn: which dots travel depends on the window (Astra; measured) |
| Sections 13, 15 | Stacking is nesting, so there is "no order to argue about" | Nesting does not say how two blocks on one thing combine (Astra) |
| Section 19 | A stroke's length is pace times brush | Only for steady flow (Astra) |

**A brief for a second reader:** `particle-blocks-review-brief.md`.
That reader was Astra. What it found is `particle-blocks.md`,
section 10.

## 22. Two joints, worked: a wing that bends, a boat that travels and rocks

Craig: "Yes, those two". On paper. Read from the code and counted
from the book. **Proposals, not agreed.**

### Joint A: a wing that bends

**What is so today.** A swing turns each dot about a place. With
"lag", a dot farther from that place moves later, so the tip follows
the root and a ripple runs along the wing. Counted: only the gull
uses lag. Astra measured two of her wing's dots moving nearer and
farther apart through one beat, by about two parts in a hundred.

**The question.** Is the wing carried (and drawn as dots), or are its
dots moving (and drawn out)? The rules gave two answers.

**Two ways to settle it.**

| | What decides | What it needs |
|---|---|---|
| By geometry | Whatever a dot does beyond its holder's stiff motion is the dot's own | Taking a motion apart into the holder's and the dot's. The engine does not hand that on, and Astra showed it cannot be got from what it does hand on |
| By what was asked | What the block was applied to. Applied to a part: its dots are carried, bent or not | Nothing new |

**The proposal: by what was asked.** "Carried" does not mean stiff.
The author said "this part swings". How it bends as it swings is the
swing's timing: in step, or each a little behind. It stays the
part's motion, and is drawn as dots.

**Why I think it is the right one.**

- It is Craig's cut of 25 November: "the behavior that is defined
  when we apply specific behavior".
- It agrees with his rule of 21 November: paint stretches "if they
  are moving independently". A wing's dots move as one wave. They are
  not independent.
- It gives the answer he would expect in each other case, with no
  measuring:

| Case | Applied to | So |
|---|---|---|
| A wing with lag | A part | Dots |
| A sail that billows | A part | Dots |
| Hills that breathe | Dots: the author drew an arrow for paint | Drawn out, with a short brush |
| A falling leaf, strung out | Dots | Drawn out: the trail he asked for |
| Clouds going by | An entity | Dots |

**What it gives up.** Hills breathing and a sail billowing are the
same kind of shape-change, and are painted differently. The only
difference is what the author said. I think that is the point of a
set of blocks; it is his to agree.

**How sure: middling to high.** It costs nothing, and it is
consistent. It is a definition, and a definition is his.

**AGREED.** Asked "Do you agree that what the author says, not how a
thing bends, decides whether it is drawn out?", Craig: "Yes, agreed"
(25 Nov, ledger 4.39). Joint B was not put to him and stays a
proposal.

### Joint B: two blocks on one thing

**What is so today.** For an entity the engine has two tiers and one
order, always the same:

1. Inside its painting, in the painting's own measure: a dot's short
   run, then the brush's slide, then a swing about a place.
2. Then its frame: lay back, turn, mirror, set down, carry sideways.

So today the place a boat rocks about is in the boat's painting, and
goes wherever the boat goes. Nobody decided that for rocking. It
falls out of where the place is written.

**Counted in the book:** nothing has two swings on one part; nothing
has a swing on its whole and on a part. One thing does combine two
motions: the maple, whose dots slide along the brush while their part
sways. Inside first, then the sway: the order above.

**The question Astra put.** The boat travels and rocks. Does the
place it rocks about go with the boat, or stay on the page?

**The proposal: four short rules.**

| # | Rule | How sure |
|---|---|---|
| B1 | Every place and every path has a home: the thing's painting, or the scene. It is where the author drew it | High. It is the "drawn on" of an arrow, said for places too |
| B2 | What is drawn on the painting happens first and goes with the thing. What is drawn on the scene happens after | High. It is the engine's two tiers |
| B3 | Within one home, turning about a place comes before moving along a path | Middling. It is the order the frame already keeps. It is a choice |
| B4 | A thing has at most one turning and one path in each home | A limit, on purpose. The book never needs more |

**Tried on cases.**

| Case | Reading | Sensible? |
|---|---|---|
| The boat rocks about its keel and travels the page | Keel is on the painting: rock first, then travel. The keel goes with the boat | Yes |
| The boat rocks and also bobs | Both on the painting: turn, then move. It bobs as it rocks | Yes |
| The gull circles the mast | A closed path on the scene. She goes round it and stays upright | Yes |
| The gull is swung about the mast like a clock's hand | A place on the scene: she is turned about it, rigidly | Yes, and it is a different thing from the line above, which is right |
| The maple: brush and sway | Dot's own first, then the part | Yes: as built |

**What it does not settle.**

- **Whether a thing turns to face along its path.** A boat on a
  curving line keeps upright under these rules. Facing along it would
  be one more choice. Not in the set.
- **The UI.** A place marked over the boat: pinned to the boat, or to
  the page? The drawing alone cannot say. The author must be able to.
- **Scale.** A thing growing as it travels is still set aside.

**How sure, of the whole of B: middling to high for B1 and B2**, which
only say what the engine does. **Middling for B3. B4 is a limit to
agree, not a finding.**

### What the two exercises show about the set

Both joints close without anything new being built or handed between
layers. Both close by the same move: **the author says it, by where
and on what they draw.** What a block is applied to decides how it is
painted. Where a place is drawn decides what it goes with.

That is a real stud. It is also only for motion inside a scene. The
other two joints (whose paint it is when it changes hands; what may be
stretched in time) are in the page turn, and are not touched here.

**And where the line falls** (Craig, 25 Nov, ledger 4.40): "there's
probably a [Bézier] curve, and the way that paint draws around that is
up to the painting engine." The blocks say the curve. The painter
says how paint is laid round it. So "painting decides nothing" was
too strong, and is put right in `particle-blocks.md`, rule 8.

## 23. The leaf, and what the top may send down: thought out loud

Craig (25 Nov), and he said he was thinking out loud: "For the falling
leaf, we can also be pretty creative in terms of some of the behavior
here. For a falling leaf, I suspect you have one shared object, or
maybe you have a burst of objects, or a burst of dots, or maybe a mix
of shapes ... Maybe you have 5 or 6 random shapes that you shuffle
through. Say ... the top layer can send objects to the bottom layer,
the painting layer. The top layer can be dynamic ... The top layer
could send dots to the bottom layer for painting if it really wanted
it as well. Or a collection of items or various shapes. May resemble
dots or maybe even a leaf."

**Notes, not a design.**

**What a falling leaf is today, measured.** Three dots. One runs the
leaf's line. Two are not reached by the line and stay where the leaf
began. So "a falling leaf" in the book is one dot falling.

**How his thought sits on the blocks.**

| His words | In the set |
|---|---|
| A burst of dots | Dots along a line, each beginning at its own time, given again. The galaxy and the fireflies already do this |
| A mix of shapes, shuffled | Each time a place is given a new dot, chance picks. The engine already picks by chance which dot of the painting. Picking which shape is the same pick |
| The top may send objects down, not only dots | **New.** Today every row sent down is a dot, and the painter draws every dot the same way: a ribbon round its curve |
| May resemble dots, or a leaf | A dot says what MARK it is painted as: a round dot, or one of a few small shapes |
| One shared object | A thing on a line. Not built |

**The one new thing: a mark.** A dot would say one more thing, which
mark it is. The painter keeps a small sheet of marks and stamps the
one asked for, turned along the dot's curve.

- It is the shape of what is there already. A dot says its colour and
  the painter shows it. It would say its mark the same way.
- It keeps the line where he drew it (4.40): what is above says the
  curve and the mark; how the mark is laid along the curve is the
  painter's.
- It would make the leaf and the fireflies one family: dots, each
  with an arrow or a line, a life, and a mark. A leaf would be a
  firefly that falls and is painted as a leaf.
- **It may take the leaf's strain away.** The leaf strained because
  it was a thing that wanted to travel a line on the page. As a dot
  with a leaf's mark, it is paint on a line, which the set already
  says.

**What it would cost, and I have not checked any of it.**

- The painter draws one kind of mark today. Stamping shapes is new
  work in it, and in the watercolour sketch.
- The card has room for one more number on a dot after `brush`. This
  would be the last.
- Where the marks come from. An AI makes a few small shapes from a
  doodle, as it makes paintings.
- A mark that tumbles as it falls is a mark that turns: one more
  thing a dot would say. Not thought through.

**Not on or off the table.** He is thinking.

## 24. Homework, before anything more is added

Craig (25 Nov): "are those easy things to add? Things don't need to
follow a line if it's not the right abstraction." "what about falling
leaves?" "assuming these aren't bolted on, I want you to do your
homework before adding."

Three things were on the list: a thing that moves on a page, a thing
that changes picture while watched, and falling leaves. Each was
tested or read, not reasoned. **Nothing was added. No file of the
engine or the book was changed.**

### A. A thing moves on a page

**The claim to test:** this needs nothing new. It is two placings of
one page, and a page turn between them.

**The experiment.** Page 7 was written twice in a copy of the book,
the same in every word, but with the boat somewhere else and smaller
the second time. A page turn was made between the two.

| Asked | Found |
|---|---|
| What kind is each of the 11,354 dots? | Every one "the same dot". None travels, comes or goes |
| Does anything but the boat move? | No. Nothing else is one millionth out of place, at any of three ticks |
| Does the boat move? | Yes: up to 0.48 of the page measure, in step |
| Is it drawn as dots? | Yes. Its longest stroke is exactly 0 |
| Does any of it fade on the way? | No. Every boat dot is wholly here throughout |
| Does paint elsewhere keep flowing? | Yes: both pages are worked out from the same time |

**So the claim holds.** Moving a thing on a page is a page turn
between two placings, with nothing added to the engine.

**What it does not give, and each is real work.**

| Missing | Why | Size |
|---|---|---|
| It plays by itself | Today a turn happens when the reader taps. A move within a page wants to happen after so long, with no tap | Middling. It is in what a show keeps, the place both readers flagged |
| Pages keep their numbers | Two placings of page 7 are two pictures. The book would say "13 pages" | Small, with the above |
| A curve | The boat goes straight from the one place to the other. The gull's arc is a word that waits | Middling |
| It is not wasteful | The second placing is a whole page of dots again: 11,354 more, for moving one thing | Unknown. Fine for a few; not for many |

**The word.** I called this "a beat". He used it so on 22 November
(11.2: "specific beats within a scene"). But the old book's own files
call each PAGE a beat. One of the two needs another word.

### B. A thing changes picture while watched

Not tested by itself, because A covers it: the same experiment with
the boat's picture changed is the turn from page 5 to 6 that already
runs, where 3,475 of the boat's dots each go to a place near their
own. It comes with A, and needs what A needs.

### C. Falling leaves

**Measured.**

- The leaf's painting has 12,000 painted dots. 8,519 of them lie
  above its middle.
- The leaf's line begins at its middle: `[0.5, 0.5]`.
- A dot before the start of a line is not on it, and stays.
- So on a page a leaf is 3 dots: 2 stay for ever where it began, and
  1 falls. On a full page of dots: 6 stay, 3 fall.

**Tried, in a copy of the book:** the line begun at the top of the
leaf. Then all of it falls: 3 of 3.

**Is that fix bolted on? No.** It changes a number in the book, not
the engine. The engine's rule (paint before the start of a line
stays) is right for a river's banks and is left alone. The leaf was
written with its line starting in the wrong place.

**The bigger idea, a leaf as a thing carried along a drawn line, was
read through and I would not build it now.**

| Found | What it means |
|---|---|
| Only the five leaves would use it | One use in the book |
| I said leaves and clouds are one block. That is half true | The clouds come round place by place, so the bank never ends. That only makes sense on a straight line. A leaf must come round as one thing. Two different endings |
| A leaf here is 3 to 9 dots | Carried as a stiff thing, it is 3 dots keeping formation. It will not look like a leaf however it moves |
| He asked for a trail, and for the leaves to differ (21 Nov) | Paint on a line gives a trail and a drift. A stiff thing gives neither |

So for leaves the aligned answer today is the one already built:
paint on a line. The fault was in where the line starts.

### What the homework says to do, and not to do

| | Bolted on? | Do it? |
|---|---|---|
| Begin each leaf's line at the top of the leaf | No. A number in the book | Yes. Small, and a plain fault |
| A thing moves on a page, as two placings and a turn | No. The engine does it already, proven | The motion: nothing to build. Playing it by itself: design first |
| A thing changes picture while watched | No | Comes with the above |
| A leaf carried along a drawn line | Not bolted on, but one use, and it does not give what he asked for | No, not now |

**The one thing I would design before touching:** a show that plays
a move by itself. It changes what a show keeps, which is where
Astra's fourth finding was. It is the real work in all of this, and
the motion is not.

