# What a scene looks like written down

> **Superseded.** This describes the engine as it was designed before the evening of 20 November 2026. What was built is different: see [engine.md](engine.md), the rules of the game. Kept for the record.

> **Out of date (20 Nov, late).** Written before atoms, molecules, the
> ether and the rewritten rules in [engine.md](engine.md). The three
> sequences are still the ones to redo; the notation and the worked
> results below no longer match.

The form in which scenes are given to the engine in
[engine.md](engine.md), with three sequences written out by hand. These
sequences are meant to be the first things the engine is built to show.
Nothing here runs yet, and the notation is a first attempt.

(An earlier attempt, [engine-scenes.md](engine-scenes.md), wrote scenes as
timed beats. That idea was dropped.)

**Reviewed (20 Nov).** Both third-round reviews ran these sequences by
hand. See "After the third review" in [engine.md](engine.md). In short:
the counts were wrong in one place (fixed below); the first scene of
sequence 1 cannot go on as written; and several things these sequences
take for granted about particles are not yet rules.

## The notation

A scene is plain data: `things`, `fields`, and a few settings.

**Space.** The frame runs from -1 to 1 across and from -1 to 1 up. Depth
`z` is 0 at the picture plane and negative going away. Speeds are
frame-widths per second. Times are seconds.

**Identity.** Every thing has an `id` that never changes. Ids are written
here as short readable names so the examples can be followed. In real use
they are generated, and the author never sees them.

### A scene

| Setting | Meaning | If left out |
|---|---|---|
| `arrive` | Seconds for this scene to take hold | 2 |
| `tempo` | Scales speed and restlessness together | 1 |
| `things` | The things in it | none |
| `fields` | The forces in it | none |
| `view` | Where it is seen from | straight on |

### A thing

| Setting | Meaning | If left out |
|---|---|---|
| `id` | Its identity | required |
| `kind` | What sort of thing, for pairing like with like | required |
| `from` | The id it came from, if it was made by relabelling | none |
| `count` | Particles asked for | 2000 |
| `shape` | `path`, `region`, `bones`, `outline`, `ring`, `ball`, `words` | none |
| `at`, `size` | Where it is and how big, for shapes that are placed | centre, 1 |
| `material` | A named set of traits | `dust` |
| `traits` | Any trait set differently from the material | none |
| `runs` | Speed along its own path | 0 |
| `home` | Region loose particles are kept to | the frame |
| `blocks` | Flows bend around it | no |
| `rides` | The id it rides on, and how: `at`, `along`, `with` | nothing |
| `move` | A named move, with `once` or ongoing | none |

### A field

`kind` is one of `wind`, `lift`, `gravity`, `swirl`, `pull`, `push`,
`turbulence`, `plane`. It has a `strength`, may have a `region`, and may
name the ids it acts `on`.

---

## Sequence 1: one body, four materials

*Tests traits and nothing else. The same particles, in the same band,
are water, then wind, then fire, then smoke. No particle should sleep or
wake.*

```yaml
water:
  things:
    - id: band
      kind: band
      count: 12000
      shape: { path: [[-1.2, -0.2], [0, -0.3], [1.2, -0.2]], width: 0.5 }
      material: water
      runs: 0.2

wind:
  things:
    - id: band
      kind: band
      count: 12000
      shape: { region: frame }
      material: wind
  fields:
    - { id: gusts, kind: wind, direction: [1, 0.1], strength: 0.5, gust: 0.6 }

fire:
  things:
    - id: band
      kind: band
      count: 12000
      shape: { region: [[-0.6, -1.0], [0.6, 0.6]] }
      material: fire
      traits: { rebirth: { along: [[-0.5, -0.9], [0.5, -0.9]] } }

smoke:
  arrive: 4
  things:
    - id: band
      kind: band
      count: 12000
      shape: { region: frame }
      material: smoke
      traits: { rebirth: home }
  fields:
    - { id: rising, kind: lift, strength: 0.15 }
```

**What the engine does.** `band` has the same id in all four scenes, so
it stays each time. Only its settings change.

| Change | Each particle |
|---|---|
| water to wind | Loses its place on the path. Weight eases to none, wander rises, the look thins. The gusts take it. |
| wind to fire | Weight eases to rising fast. Life eases from forever to about a second, staggered. Faded particles are reborn along the bottom line. Colour follows age. |
| fire to smoke | Rises more slowly, lives longer, greys and grows. Reborn anywhere in the home. |
| smoke to water | Life eases back to forever. It falls, and finds a place on the path. |

**Awkward:**

- **Fire needs to be told where it is reborn.** `rebirth: { along: … }` is
  a line along the bottom. Without it fire has no source. Every material
  that lives briefly needs this, and the notation for it is improvised.
- **"Stay" is doing two jobs.** The band stays, yet in wind it has no
  path, so "each particle keeps its place" is only half true. Staying
  means keeping the particles; places are kept only if the shape is.
- **Shape changes between kinds of shape** (a path, then a region). The
  design says shapes ease; it does not say how a path eases into a
  region. Here nothing needs to, because wind's hold is none.
- Trait values are never written, only material names. That is the
  intent, and it means the materials table is the real specification.

---

## Sequence 2: the valley, the ocean, the bird

*Tests stay, become, reuse, leave and riding together.*

```yaml
valley:
  things:
    - id: river
      kind: river
      count: 8000
      shape: { path: [[-1.2, -0.3], [-0.3, -0.6], [0.4, -0.4], [1.2, -0.7]], width: 0.25 }
      material: water
      runs: 0.3
    - id: boat
      kind: boat
      count: 300
      shape: { bones: boat, size: 0.1 }
      material: solid
      rides: { on: river, along: -0.1 }
    - id: tree-a
      kind: tree
      count: 500
      shape: { bones: tree, at: [-0.6, 0.0], size: 0.3 }
      material: solid
      move: sway
    - id: tree-b
      kind: tree
      count: 400
      shape: { bones: tree, at: [0.5, 0.1], size: 0.25 }
      material: solid
      move: sway
    - id: rabbit
      kind: rabbit
      count: 300
      shape: { bones: rabbit, at: [0.1, -0.1], size: 0.08 }
      material: solid
  fields:
    - { id: breeze, kind: wind, direction: [1, 0], strength: 0.2, gust: 0.5 }

ocean:
  things:
    - id: sea
      kind: sea
      from: river
      count: 9000
      shape: { region: [[-1.2, -1.0], [1.2, -0.2]] }
      material: water
      move: swell
    - id: boat
      kind: boat
      count: 300
      shape: { bones: boat, size: 0.1 }
      material: solid
      rides: { on: sea, with: surface }
    - id: rabbit
      kind: rabbit
      count: 300
      shape: { bones: rabbit, at: [0.1, -0.1], size: 0.08 }
      material: solid

sky:
  things:
    - id: sea
      kind: sea
      from: river
      count: 9000
      shape: { region: [[-1.2, -1.0], [1.2, -0.2]] }
      material: water
      move: swell
    - id: bird
      kind: bird
      from: rabbit
      count: 300
      shape: { bones: bird, at: [0.3, 0.6], size: 0.1 }
      material: solid
      move: flap
```

**What the engine does.**

| Change | Thing | What happens |
|---|---|---|
| valley to ocean | `sea` (from `river`) | Become. The river's 8,000 are the sea. They spread from the path into the region and take up the swell. |
| | `boat` | Stay. Same particles on the same bones. What it rides on changes, so it moves from the river's line to the sea's surface. |
| | `rabbit` | Stay. Undisturbed. |
| | `tree-a`, `tree-b`, `breeze` | Leave. 900 particles are free. |
| | The sea's shortfall | The sea asked for 9,000 and has 8,000. Reuse: it takes the 900 the trees left. It is still 100 short, so **100 wake**. (An earlier version of this line said none wake. Both reviewers caught it.) |
| ocean to sky | `sea` | Stay. |
| | `bird` (from `rabbit`) | Become. The rabbit's 300 fly up to the bird's bones and take its look. |
| | `boat` | Leave. 300 particles fade. |

**Awkward:**

- **Shortfall after becoming.** The sea became from the river and still
  needed 1,000 more. The rule had to be extended on the spot: a thing
  that becomes takes its source's particles first, then reuses like any
  other. The design does not say this yet.
- **The trees' particles turn into water.** That is the reuse rule
  working, and it will be visible: two trees dissolve and pour into the
  sea. It may be beautiful or may look like a mistake. Only seeing it
  will tell.
- **Riding "with the surface"** assumes the swell gives a surface that
  can be asked where it is. For a formula it can. Noted because it is the
  one place a thing reads another's motion.
- **Bones by name** (`bones: tree`) assumes shapes kept elsewhere. A real
  scene would carry the bones and the points.
- **The boat changes mount in the same moment the mount changes shape.**
  It rides a river that is becoming a sea. Which does it follow during
  the change? Proposed: its new mount, from the first moment.

---

## Sequence 3: fresh pages, and a jump

*Tests that order does not matter. Three scenes as the openings of three
pages. Page 2 was made blank and the river pasted in. Then the reader
jumps from page 1 to page 3.*

```yaml
page-1:            # the valley, as above: river, boat, tree-a, tree-b, rabbit

page-2:
  things:
    - id: river
      kind: river
      count: 8000
      shape: { path: [[-1.2, -0.3], [-0.3, -0.6], [0.4, -0.4], [1.2, -0.7]], width: 0.25 }
      material: water
      runs: 0.3

page-3:
  things:
    - id: lark
      kind: bird
      from: river
      count: 600
      shape: { bones: bird, at: [0.0, 0.3], size: 0.2 }
      material: solid
      move: flap
    - id: tree-c
      kind: tree
      count: 500
      shape: { bones: tree, at: [0.7, -0.2], size: 0.3 }
      material: solid
      move: sway
```

**What the engine does.**

| Change | What happens |
|---|---|
| page-1 to page-2 | `river` stays, undisturbed. The boat, both trees and the rabbit leave: 1,500 fade. |
| page-2 to page-3 | `lark` becomes from `river`: 600 of the river's 8,000 are the bird. `tree-c` reuses 500 more, nearest first. 6,900 leave. |
| page-1 to page-3, skipping 2 | `lark` becomes from `river`, exactly as above, though page 2 was never shown. `tree-c` is a tree, and page 1 has two trees: it **pairs** with the nearer, `tree-b`, and stays as that tree, moving to its new spot. `tree-a`, the boat and the rabbit leave. |

**Awkward:**

- **A large thing becoming a small one.** 8,000 become 600. Which 600?
  Proposed: the nearest to the new places. The other 7,400 are free for
  reuse, and what is left over leaves. 6,900 particles fading at once is
  a large event and will dominate the moment.
- **The jump gives a different result from reading through.** Reading
  1, 2, 3, `tree-c` is built from river particles. Jumping 1 to 3, it is
  `tree-b` carrying on. Both follow the rules, and both end in the same
  picture. But it shows that what is seen between scenes depends on where
  one came from, which is the design, and worth knowing.
- **Pairing by kind picked the nearer tree.** With trees of different
  sizes the pairing still happens; the count changes from 400 to 500, so
  100 are reused or woken.

---

## What writing these showed

**It holds.** All three sequences can be written, and the table of
stay, become, pair, reuse and leave decides every case.

**Three rules need adding to the design:**

1. A thing that becomes takes its source's particles first and then
   reuses like any other if it needs more.
2. When a thing needs fewer particles than it is offered, it keeps the
   nearest to its places and frees the rest.
3. Staying keeps the particles. Places are kept only where the shape is
   the same.

**Three things can only be judged by watching:**

1. Trees dissolving into the sea: flow, or a mistake.
2. Thousands leaving at once.
3. The middle of water becoming fire.

**Still improvised in the notation:** where short-lived particles are
reborn; regions; shapes kept by name.
