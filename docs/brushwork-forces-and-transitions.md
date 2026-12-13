# Brushwork · What holds a particle, and what lets it go?

Companion to [motion and paint](./brushwork-motion-and-paint.md).
This records behaviour to preserve in the JavaScript particle engine.
The maple study tries local attraction during flight. Attraction inside
settled forms and between whole entities remains a proposal.

Imagine a boat travelling from the valley to the sea. The hull keeps
its dabs. A current of gold from the hillside can become the glints on
the waves. Two glints can drift together without becoming one. Three
different questions decide what you see.

1. **Who keeps this paint?** The entity and the transition decide.
2. **What moves it?** Its attachments, currents and local forces decide.
3. **What do we see along the way?** The brush traces each particle's
   own movement. The transition controls how much colour remains in flight.

## What to preserve

| During a change | Existing rule |
|---|---|
| The same place on the same thing continues | Keep the dot moving as it already was. A page turn gives it no extra gust. |
| The same thing changes form | Match its own paint first. Matched dots travel directly within the entity in full view. When a size change permits it, extra dots grow out of or sink back into the form. |
| Paint is free to change hands | In a transfer, pair eligible old and new places once. Both ends must last the journey. Honour explicit entity entrances and exits before sharing the remainder. |
| Counts differ or a dot cannot make the trip | Unpaired paint leaves or arrives separately. With drift it blows out or in as visibility changes. Zero drift permits a quiet fade. |
| The next change starts early | Start from the moving painting visible at that instant. Keep enough history for brush tails that still reach into the previous scene. |
| A reader starts another turn | Draw one wind seed for that turn. Keep it through pauses, seeking and changes to the brush. A replay with an explicit seed retraces the same paths for the same inputs. |

The gallery calls [`drawTurnChance`](../libs/particle-shapes/src/turn.js)
once per animated navigation. Starry Wind keeps its character while the
eddies and the timing of local gusts change. The gull book also lets the
engine pick the whole river route on pages that use `river: "chance"`.
Keep fixed seeds for reference renders and storyboard scrubbing.

### Two meanings of wind

**Wind as a motif.** The gull story lets released paint fly into new
forms along branching currents. Unused dots drift away and new ones
blow in. Its [page settings](../libs/particle-shapes/examples/finding-light/the-gull.json)
give the journey five seconds, with `shows: 0.04` and `drift: 0.3`.
These are choices for that book. Solid forms that continue keep their
colour. The quiet interval applies to the travelling paint.

**Wind as a Studio transition.** [Wind](../libs/particle-host/src/transitions.ts)
uses `apart`. Each entity leaves or arrives with its own paint. A
flowing wave keeps its heading, a solid can peel away in gusts, and a
local addition can emerge in place. Starry Wind, Vortices, Tide & Mist,
Trade Winds, Gust & Gather and Still Wind all keep this separation.
Gust & Gather can bring dots together while each retains its owner.

Studio's **River** permits reuse across entities. Its path named
`wind` means *winding river*. Whirl, Burst & Gather and Direct Morph
also allow pairing, each with its own route. Preserve per-entity
overrides, depth order, flight brush and the artist's timing.

### How a dot travels

Both paintings keep moving. Each traveller has a departure and a
duration inside one shared window. A gust can lift neighbouring dots
together. The existing [force easing](../libs/particle-shapes/src/ease.js)
lets a dot gather speed, travel and settle into a moving destination.
Eddies can bend the middle of the trip. They must leave both ends intact.
The [pairing](../libs/particle-shapes/src/change.js) is settled when the
change starts. [Playback](../libs/particle-shapes/src/change-at.js) can
then answer the same tick twice, even out of order.

### A reference turn to keep

In the gull story fixture, compare valley to sea at 60 ticks per second,
budget 12,000, tap 30 and chance 7. Use the page change, then repeat
with each Wind mode in `apart`, drift 0 and full visibility. The
JavaScript reference produced the following counts on 12 December 2026.

| Pairing | Same entity, changed form | Reused across entities | Leaving separately | Arriving separately |
|---|---:|---:|---:|---:|
| Story page change | 5,405 | 3,314 | 3,269 | 1,883 |
| Each of the six Wind modes | 5,405 | 0 | 6,583 | 5,197 |

Both routes account for the same 11,988 source and 10,602 destination
rows, each exactly once. These numbers depend on the fixture. The
invariant is that choosing how particles travel preserves the claims
of continuing entities. The [test setup](../libs/particle-shapes/test/the-book.mjs)
uses the historical reader and paintings from `a2b98bc:playground/demos`
under `docs/demos` in an isolated copy.

## Proposal · Let nearby particles attract one another

An older Dotwork experiment used **wells**. A free particle chose an
unclaimed place in a shape. The longer it travelled towards that place,
the stronger the pull became. Drag helped it settle relative to the
moving target. See `a2b98bc:docs/engine.md` §§2–4 and the historical
`playground/demos/particles-3d/wells.html`. Keep the idea of a growing
pull. The current transition already reserves the destination.

| Pull | What it acts on | What keeps the drawing readable |
|---|---|---|
| Towards a place | A dab returns towards its moving place on a wing. | A local hold preserves the wing pattern. |
| Towards each other | Nearby dabs gather into a cluster, or two whole orbs drift together. | A preferred distance, gentle separation up close and drag let them settle. Allow soft overlap where intended. |
| Around each other | A sideways current turns the group while attraction keeps it together. | Adjust turning independently of the pull. Reversing the swirl leaves the group intact. |
| Towards a destination | Released paint catches the wind, then gathers into the next form. | Only the reserved destination takes it. The strength of arrival can change without rematching. |

Choose **who feels whom**. Within a painted orb, its dabs can attract
near neighbours. Between two orbs, let their centres attract and carry
their dabs. The thread reacts to those centres through its slack and
tension. Applying the same attraction to every dab across both orbs
would erase their silhouettes and make the motion depend on paint density.

### Where new forces fit

1. Resolve each live entity's local motion, including attraction where
   requested. Keep anchors and limits in its own coordinates.
2. At the change, use the existing pairing once. Continuing forms keep
   their local motion. For eligible travellers, ease away from the old
   hold and into the reserved moving destination.
3. Any extra sideways drift during flight should die away with zero
   relative speed at both ends. Apply it once, before computing strokes.
   A screen-wide push after posing would move pinned roots and miss landings.
4. Keep the existing time-based path for authored transitions. If an
   interaction needs remembered velocity, replay from a saved state and
   recorded inputs or bake the response. Seeking must still reproduce
   the same particle positions and trails.

## Play the maple study

The [viewer](../libs/particle-shapes/examples/living-painting/maple-turn.js)
uses the gull book's maple and tilted galaxy. Pause around eight seconds.
Hold **A** to see the original trajectories and release it to restore
the forces. Press **B** to inspect the dots and **R** to replay. In
settings turn Spin down to zero to isolate Pull. Then try negative Spin.
The Wind route disables both controls because no dots change hands.

Use **Flight fade** to soften the dots that change hands. At 96% fade
they keep 4% of their opacity in flight, as in the gull story. They fade
out as they leave and return to full strength as they settle. The gull
keeps its own opacity throughout. Press **F** to compare with the earlier
28% fade and again to return. Wind has its own departure and arrival
behaviour and disables this slider.

Choose a **Brushwork filter** in Settings or use **[** and **]** to
step through the presets. Pause first to compare how each paints the
same dots. **B** switches between bare dots and the selected filter.
Resume playback to judge effects that build up over several frames,
such as Long Exposure.

### Draw wind through the maple

Choose **Draw wind** or press **D** to stay with the tree. Drag across
the canopy to set a direction. Circle a cluster to turn it clockwise
or counterclockwise. **G** shows the paths, **Z** undoes the last one
and **X** clears them. The viewer keeps up to eight paths. Choose
**To galaxy** to carry the drawing into the transition.

The [leaf current](../libs/particle-shapes/examples/living-painting/leaf-currents.js)
works on the maple's three canopy groups and five falling leaves.
The book supplies their identities. The [gesture field](../libs/particle-shapes/examples/living-painting/gestures.js)
moves their stroke samples before the painter applies a filter. During
the turn, each particle keeps its original place in the field through
the source row mapping. The influence falls to zero over the first
35% of its own trip. The destination, pairing and arrival time stay fixed.

The [experiment](../libs/particle-shapes/examples/living-painting/attraction.js)
samples neighbouring travellers along the engine's original paths six
times a second. It smooths their pulls over time and offsets both the
stroke heads and their earlier positions. Close dots repel. Spin adds a
sideways turn. Each offset fades to zero at that dot's own departure and
arrival. These are screen-plane responses to the original paths. A
displaced dot does not change the next sample's neighbourhood. The
calculation runs in JavaScript, with the existing WebGL painter.

Build a self-contained HTML file from the repository root after installing
workspace dependencies. The historical painting assets stay outside the
checkout.

```sh
study_dir=$(mktemp -d)
git archive a2b98bc playground/demos/layers | tar -xf - --strip-components 2 -C "$study_dir"
node libs/particle-shapes/examples/living-painting/build-maple-turn.mjs "$study_dir/maple.html" "$study_dir"
node --test libs/particle-shapes/test/living-{attraction,gestures,leaf-currents}.test.mjs
```

Append `--draw` to the build command to open directly on the maple in
drawing mode.

## River wind

Use the same painting assets to build a continuous landscape.

```sh
node libs/particle-shapes/examples/living-painting/build-maple-turn.mjs "$study_dir/river.html" "$study_dir" --river
node --test libs/particle-shapes/test/living-river-wind.test.mjs
```

Draw from the maple across the sail. Then draw a circle over the right
cluster. **Try wind** supplies both gestures on a blank canvas. **G**
shows the paths and **X** clears the wind. Watch the leaves that have
already detached. They should continue falling or floating as the breeze
settles. **Space** pauses the scene. Use **B** to see the underlying dots
or **[** and **]** to compare filters at the same instant.

The [wind model](../libs/particle-shapes/examples/living-painting/river-wind.js)
uses a 960 × 720 design space and steps at 60 Hz. The draw control stores
paths in normalized coordinates. Open paths supply local direction and a
weaker gust across the scene. Loops keep the winding of the drawing.
The same velocity field acts on the canopy, sail, water and loose leaves.

Thirty-six individual leaves can detach. The rest of the canopy stays
on its branches. A leaf goes from held to airborne to afloat. A landing
starts expanding rings at the contact point. The leaf drifts downstream
and eventually returns to its branch out of sight. Clearing a gesture
changes the forces while preserving each leaf's state. The painter reads
this state independently of the selected filter.

## Checks for the combined design

- Bring two orbs together. Let them orbit, trigger a ripple on meeting
  and separate. Count one ripple per meeting, with no repeated firing
  while in contact. Neither orb loses dots. Double paint density and
  check that their centres follow the same routes.
- Keep the boat while changing valley to sea. Compare the same seed
  with attraction off and on. The pairing, departure window and landings
  must agree. Wind has no cross-entity pairs. River can reuse released
  dots. No destination is claimed twice.
- Reverse a local swirl during a change. The direction of curl changes.
  The boat's identity, wave heading and arrival deadline hold. Interrupt
  at mid-flight, then seek back and compare the particle paths and colours.
- With new forces disabled, replay the existing books unchanged. Keep
  [change](../libs/particle-shapes/test/change.test.mjs),
  [drift](../libs/particle-shapes/test/drift.test.mjs),
  [forces](../libs/particle-shapes/test/forces.test.mjs) and
  [leaving](../libs/particle-shapes/test/leaving.test.mjs) as references.
  Check native playback separately. The Rust player's morph dispersion
  and pointer wake alone do not establish these handoff rules.
