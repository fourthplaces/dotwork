# Five scenes, written out in full

> **Superseded.** This describes the engine as it was designed before the evening of 20 November 2026. What was built is different: see [engine.md](engine.md), the rules of the game. Kept for the record.

> **Written before a later decision (20 Nov).** These scenes have beats
> timed by cues in a text. Since then: a scene is a state with no
> timeline, and each beat here would be a scene of its own sharing the
> same named things. The things, fields and transfers stand; the `beats`
> and `text` do not. Findings 2 ("nothing can be caused by the scene")
> and the running-dry problems are largely dissolved by that decision.
> Replaced by [engine-format.md](engine-format.md).

A test of the vocabulary in [engine.md](engine.md), on paper. Nothing here
runs. The point is to find out whether the vocabulary is the right size:
each scene is written completely, and what was awkward to write is listed
after it. The notation is a first attempt and is itself under test.

## The notation

Plain data. A scene has `text`, `things`, `fields` and `beats`.

**Space.** The frame runs from -1 (left) to 1 (right) and from -1 (bottom)
to 1 (top). Depth `z` is 0 at the picture plane, positive toward the
viewer. Speeds are frame-units per second. Times are seconds.

**Cues.** The text carries named cues in braces. `{turn}turns` means the
cue `turn` falls where the word "turns" is spoken. The host says when.

**Things.**

| Setting | Meaning | If left out |
|---|---|---|
| `count` | particles asked for | 2000 |
| `shape` | `path`, `outline`, `blob`, `ring`, `ball`, `words`, `thread`, or none | none: wherever they are |
| `hold` | `loose`, `soft`, `firm`, or seconds to return | from the material |
| `material` | `water`, `mist`, `smoke`, `ember`, `dust`, `wind` | `dust` |
| `runs` | speed along its own shape | 0 |
| `ends` | at the end of a path: `recycle`, `spill`, `stop` | `recycle` |
| `blocks` | flows bend around it | no |
| `carried` | drifts with whatever flows there | no |
| `look` | `colour`, `size`, `glow`; `across` for a spread of colours | from the material |
| `life` | `enter`, `lasts`, `leave` | fade 1s, forever, fade 1s |
| `from` | where its particles come from | the background, nearest first |

**Fields.** `wind`, `lift`, `gravity`, `swirl`, `pull`, `push`,
`turbulence`, `plane`. Each has a strength, may have a `region`, and may
name the things it acts `on`. Left out, it acts on everything.

**Beats.** Each has `at` (`start`, `end`, a cue name, or `+3` for seconds
after the previous beat) and one or more of:

- `add` / `remove` a thing or field
- `ease` a setting to a value, `over` seconds
- `move` particles `from` one thing `to` another: `who` (`all`, a share,
  a region), `how` (`at once`, a rate per second, `arriving`), with an
  optional `push`
- `view` to a place, or following a thing

---

## 1. The stream

*Tests: gathering from the resting state, a shape changing, splitting and
joining, tempo, returning to rest.*

```yaml
text: >
  Out of the dark a stream {gather}gathers. It {turn}turns,
  and {split}splits in two. The two arms {quicken}quicken,
  {join}meet again, and {settle}settle.

things:
  stream:
    count: 8000
    shape: { path: [[-1.2, 0.3], [-0.3, 0.1], [0.4, 0.2], [1.2, 0.0]], width: 0.12 }
    material: water
    runs: 0.25
  upper:
    shape: { path: [[0.0, 0.15], [0.5, 0.5], [1.2, 0.45]], width: 0.07 }
    material: water
    runs: 0.25
  lower:
    shape: { path: [[0.0, 0.15], [0.5, -0.3], [1.2, -0.35]], width: 0.07 }
    material: water
    runs: 0.25

beats:
  - at: gather
    add: stream
    over: 4
  - at: turn
    ease: { stream.shape.path: [[-1.2, 0.3], [-0.5, -0.2], [0.0, 0.15], [1.2, 0.0]] }
    over: 3
  - at: split
    add: [upper, lower]
    move: { from: stream, to: [upper, lower], who: past x=0, how: arriving }
  - at: quicken
    ease: { upper.runs: 0.6, lower.runs: 0.6 }
    over: 2
  - at: join
    ease:
      upper.shape.path: [[0.0, 0.15], [0.5, 0.3], [1.2, 0.0]]
      lower.shape.path: [[0.0, 0.15], [0.5, -0.1], [1.2, 0.0]]
    over: 3
  - at: settle
    ease: { stream.runs: 0.04, upper.runs: 0.04, lower.runs: 0.04 }
    over: 4
  - at: end
    remove: [stream, upper, lower]
    over: 5
```

**Awkward:**

- **Splitting takes three things.** One stream that forks is written as a
  stream and two arms with a transfer between them. A path that branches
  would make it one thing, and "meet again" would be the branches
  rejoining rather than two paths eased until they touch.
- **"Who goes to which arm" is unsaid.** `to: [upper, lower]` shares the
  particles somehow. Half each? Those above the middle line go up? The
  second looks right; the notation has no way to say it.
- **A recycling stream hides two transfers.** `ends: recycle` means
  particles reaching the end sleep and wake at the start. Without that
  default every stream would need both written out. But it means the
  stream's particles are not the same grains from one moment to the next,
  which sits oddly beside "particles are reused". A stream that crosses
  the frame has to get its water from somewhere.
- **`over` on `add` is doing a lot.** It stands for "gather from the
  background, nearest first, fading the pull in". Fine as a default.
- Easing a path only works if both paths have the same number of points.

---

## 2. The river, the rock, the leaf

*Tests: a follow-up that adds one thing and changes nothing else; a thing
carried by flow; a thing leaving on its own.*

```yaml
text: >
  The river {river}runs. A {rock}rock stands in it, and the water
  goes around. A {leaf}leaf comes down, turns in the eddy, and
  {gone}is gone.

things:
  river:
    count: 9000
    shape: { path: [[-1.2, 0.5], [-0.2, 0.1], [0.3, -0.2], [1.2, -0.6]], width: 0.3 }
    material: water
    runs: 0.3
  rock:
    count: 1200
    shape: { outline: [[-0.05, 0.0], [0.05, 0.1], [0.17, 0.04], [0.14, -0.1], [0.0, -0.12]] }
    hold: firm
    blocks: yes
    look: { colour: slate }
  leaf:
    count: 300
    shape: { outline: leaf, at: [-1.2, 0.5], size: 0.08 }
    hold: firm
    carried: yes
    look: { colour: amber }

beats:
  - at: river
    add: river
    over: 3
  - at: rock
    add: rock
    over: 2
  - at: leaf
    add: leaf
    from: reserve
  - at: gone
    remove: leaf
    over: 1.5
```

**Awkward:**

- **This one is clean, which is the point.** "Now a rock" adds one thing
  and one beat. The river is untouched, because blocking is a property of
  the rock and flows respect every blocking thing.
- **"Turns in the eddy" is not written anywhere.** It is hoped for from
  `carried`. If the formula's eddy is weak or the leaf sails straight past
  the rock, there is no knob here to fix it. A real risk.
- **The leaf leaves on a cue, not when it reaches the edge.** `gone` is
  timed by the text. If the river is slow the leaf vanishes mid-stream; if
  fast, it has already left the frame. The author would have to tune
  speed against the words. A beat "when the leaf leaves the frame" would
  be an event caused by the scene, which the design does not have.
- `outline: leaf` assumes a small library of ready shapes.

---

## 3. The journey

*Tests: a long scene told in beats, materials changing, rain, the view
travelling, an ending in black.*

```yaml
text: >
  A line {line}wanders. It {rise}rises like steam and {cloud}gathers
  into a cloud. {rain}Rain falls, and below it a {river}river begins.
  We {follow}follow it down to the {ledge}edge, where it falls
  {fall}away and {black}is gone.

things:
  line:
    count: 2500
    shape: { thread: wander, in: [[-0.8, -0.6], [0.8, 0.2]], speed: 0.4 }
    look: { colour: gold }
  cloud:
    count: 5000
    shape: { blob: [0.0, 0.7], size: [0.6, 0.2] }
    hold: soft
    material: mist
  rain:
    material: water
    look: { size: small }
    life: { enter: pop }
  river:
    count: 7000
    shape: { path: [[-0.6, -0.5], [0.4, -0.7], [1.6, -1.1], [2.6, -1.4]], width: 0.25 }
    material: water
    runs: 0.35
    ends: spill

fields:
  lift:   { strength: 0.3 }
  shake:  { kind: turbulence, amount: 0.2 }
  weight: { kind: gravity, strength: 1.0, on: [rain, river] }

beats:
  - at: line
    add: line
    over: 2
  - at: rise
    add: [lift, shake]
    ease: { line.hold: loose, line.material: mist }
    over: 3
  - at: cloud
    add: cloud
    move: { from: line, to: cloud, who: all, how: arriving }
    remove: [lift, shake]
    over: 3
  - at: rain
    add: [rain, weight]
    move: { from: cloud, to: rain, how: 400 per second }
  - at: river
    add: river
    from: reserve
    move: { from: rain, to: river, how: arriving }
  - at: follow
    view: { follow: river, along: 0.7 }
    over: 6
  - at: ledge
    remove: [cloud, rain]
    over: 2
  - at: fall
    view: { to: [2.6, -1.8] }
    over: 4
  - at: black
    move: { from: river, to: reserve, who: below y=-1.9, how: arriving }
  - at: end
    remove: river
    over: 3
```

**Awkward:**

- **Forty-odd lines.** The thirty-line target in the old acceptance draft
  was wrong for a scene like this. Length is not the problem; whether each
  line is obvious is.
- **`ends: spill` carries the whole ledge.** Past the path's end the
  particles keep their speed and only gravity acts. It works, but the
  ledge exists only as "where the path stops".
- **The cloud runs dry.** 5000 particles at 400 a second is twelve and a
  half seconds of rain. If the text takes longer, the rain stops and the
  author will not know why. The count report has to say so.
- **The river needs water before the rain can supply it.** Rain alone
  gives 400 a second against a river asking for 7000. So the river is
  added `from: reserve` and the rain merely joins it. The picture ("rain
  becomes the river") is partly a trick.
- **`ease` on a material** (`line.material: mist`) assumes every setting
  in the bundle can be blended. Most can.
- **`who: below y=-1.9`** is a region written as a phrase. Regions need a
  proper way to be said: a box, a side of a line, inside an outline.
- **`view: { follow: river, along: 0.7 }`**: following a point most of the
  way down a path. Following a thing that is spread along a path is not
  one obvious place.
- A thread that wanders needs rules for wandering (how fast it turns,
  what it stays inside). `wander` is one word standing for those.

---

## 4. The fountain and the thread

*Tests: starting from nothing, life and death, a thread, an explosion, a
spread of colours.*

```yaml
text: >
  {dark}Nothing. Then from below, a {fountain}fountain. One strand
  of it {thread}lifts free and dances through the rings.
  It {burst}bursts, and every piece is a {colour}colour.

things:
  spray:
    material: water
    look: { colour: white, size: small }
    life: { enter: pop, lasts: 2.5, leave: fade 0.5 }
  rings:
    count: 900
    shape:
      - { ring: [-0.5, 0.3], size: 0.18 }
      - { ring: [0.0, 0.55], size: 0.18 }
      - { ring: [0.5, 0.3], size: 0.18 }
    hold: firm
    look: { colour: grey, glow: low }
  thread:
    count: 1500
    shape: { thread: through, points: [[0, -0.2], [-0.5, 0.3], [0.0, 0.55], [0.5, 0.3], [0, -0.2]], speed: 0.6, loop: yes }
    look: { colour: gold, glow: high }

fields:
  weight: { kind: gravity, strength: 1.0, on: [spray] }

beats:
  - at: dark
    move: { from: background, to: reserve, who: all, how: at once }
    over: 2
  - at: fountain
    add: [spray, weight]
    move: { from: reserve, to: spray, at: [0, -1.0], how: 600 per second, launch: [0, 1.6], spread: 0.25 }
  - at: thread
    add: [rings, thread]
    move: { from: spray, to: thread, who: 1500, how: arriving }
  - at: burst
    move: { from: thread, to: background, who: all, how: at once, push: 1.2 }
    ease: { background.look: { across: rainbow } }
    over: 0.3
  - at: colour
    remove: [spray, rings, weight]
    over: 3
```

**Awkward:**

- **The fountain is the most complicated single line in any scene.** A
  transfer from the reserve needs a place, a rate, a starting speed and a
  spread. That is the "placing and starting" the reviewers said was hidden
  inside transfers. It may deserve its own word (`source`).
- **Rainbow on the background is wrong.** After the burst the pieces
  belong to the background, so the colour is put on the background, which
  would colour every resting particle. The pieces need to stay a thing of
  their own until they settle (`to: pieces`), or keep their look for a
  while after leaving. Reviewers flagged exactly this.
- **Which rainbow?** Each piece a different colour by where it was along
  the thread, or by the direction it flew, or at random. `across: rainbow`
  does not say.
- **`who: 1500, how: arriving`** on spray that lives 2.5 seconds: the
  thread takes spray as it passes somewhere. Where? No place is given.
  And particles taken into the thread must stop ageing or they die there.
- **Three rings as one thing** needs a shape made of several shapes. Easy
  to allow; noted.
- The opening "nothing" has to send the background to sleep explicitly.
  A scene-level `starts: black` would be clearer.

---

## 5. Weather

*Tests: one set of particles behaving as different materials, tempo from
calm to violent and back, fields that come and go.*

```yaml
text: >
  It moves like {water}water. Then like {wind}wind.
  The wind {tighten}tightens and {storm}turns on itself,
  and then it is only {smoke}smoke, {still}thinning.

things:
  air:
    count: 12000
    shape: { path: [[-1.2, -0.2], [0, -0.3], [1.2, -0.2]], width: 0.5 }
    material: water
    runs: 0.2

fields:
  gusts:   { kind: wind, direction: [1, 0.1], strength: 0.5, gust: 0.6 }
  spin:    { kind: swirl, about: { line: [[0, -1], [0, 1]] }, strength: 0 }
  inward:  { kind: pull, toward: { line: [[0, -1], [0, 1]] }, strength: 0 }
  rising:  { kind: lift, strength: 0 }

beats:
  - at: water
    add: air
    over: 3
  - at: wind
    add: gusts
    ease: { air.material: wind, air.shape: none, air.runs: 0 }
    over: 3
  - at: tighten
    add: [spin, inward, rising]
    ease: { spin.strength: 0.8, inward.strength: 0.3, rising.strength: 0.2, air.tempo: 1.5 }
    over: 4
  - at: storm
    ease: { spin.strength: 2.0, inward.strength: 0.8, rising.strength: 0.6, air.tempo: 3 }
    over: 2
  - at: smoke
    remove: [spin, inward, gusts]
    ease: { air.material: smoke, air.tempo: 0.6 }
    over: 3
  - at: still
    ease: { air.look.glow: 0, rising.strength: 0.1 }
    over: 6
  - at: end
    remove: [air, rising]
    over: 4
```

**Awkward:**

- **A tornado is four fields eased together.** Swirl, pull, lift and
  tempo, each with its own numbers at each beat. A model will get the
  balance wrong: too much pull and it collapses to a line; too little and
  it flies apart. This wants to be one word (`tornado`, with a size and a
  strength), built from the four.
- **Fields added at strength zero and then eased** is clumsy. Adding a
  field should ease it in by default.
- **With the shape gone, nothing keeps the air in the frame.** Wind blows
  it off the right-hand side and it never returns. A loose thing needs
  either a region it stays in, or wrapping, or it recycles.
- **What "like water" means with no stream.** `material: water` on a wide
  band is a slow sheet of particles drifting right. Whether that reads as
  water is exactly the kind of thing only watching will settle.
- `ease: { air.shape: none }` means "let go of the shape". Easing the
  hold to loose says the same thing more honestly.

---

## What the five scenes say

**It holds.** All five could be written. None needed code. The rock was
added with one thing and one beat. Things, fields, transfers and beats
were enough as *kinds* of idea; nothing wanted a fifth kind.

**Where it strains, most serious first:**

1. **Loose things have no home.** A stream recycles along its path, but
   anything let go (wind, steam, the pieces of a burst) drifts out of the
   frame or has no edge. Every scene met this. The design needs one clear
   answer for where loose particles live: a region they stay in.
2. **Nothing can be caused by the scene.** Every beat is timed by the
   text. "When the leaf leaves", "when the cloud is empty", "when the
   stream arrives" cannot be said, so the author tunes speeds against
   words by hand. This is the limit most likely to make scenes feel
   mistimed.
3. **Sources are not just transfers.** The fountain needed place, rate,
   starting speed and spread. That is a thing of its own.
4. **After a burst, the pieces need to stay someone's.** Handing them to
   the background loses their look at once.
5. **Common weather wants to be one word.** A tornado, a fountain, a
   stream are each several settings that must balance. Named bundles for
   whole arrangements, not only materials, would make the AI's job far
   easier. This is the same idea as materials, one level up.
6. **"Who" and "where" need a proper form.** Regions, sides, shares and
   "nearest" were each written as an improvised phrase.
7. **Recycling against reuse.** A stream crossing the frame cannot be the
   same grains for long. Reuse holds across scenes and across things; it
   does not hold along a river. Worth saying plainly so it does not look
   like a broken promise.
8. **Branching paths** would make splitting and joining one thing.

**What cannot be judged on paper:** whether the leaf turns in the eddy,
whether a wide slow band reads as water, whether the storm holds together.
Those need to be seen.
