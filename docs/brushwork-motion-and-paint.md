# Brushwork · How a current moves through a painting

Design and acceptance criteria · 12 December 2026

> Draw two rolling hills. Point at the near one and say “this is grass.”
> Draw an arrow up the slope and over the crest. Hide the arrow.
> You should still be able to tell which way you drew it.

Watch a patch of pale green lean into the breeze. A moment later the patch
above it catches the light. The first one is already settling as the next
one bends. From a distance, a wave has crossed the hill. Up close, each
blade is still growing out of the same spot.

**The current gives the painting direction. Each entity decides what can
move. The paint makes that movement legible.**

The companion [landscape studies](./brushwork-landscape-studies.md)
try these ideas on a house, a river and fourteen other settings. They
explore how one part of a painting can cause another to move.

The [force and transition rules](./brushwork-forces-and-transitions.md)
follow the same particles into the next painting. A force can draw two
particles together. Only a handoff changes which entity they belong to.

## What the artist authors

Keep the original contours, labels and gestures editable. The contours
describe the land. “Grass” gives the selected area a material and a way to
move. An open stroke sets a direction along its curve. A loop sets the
direction of a local eddy. The guides can disappear from the painting.

The first reading can supply a gentle prevailing current where the artist
has left direction open. An explicit gesture takes precedence within its
reach and fades into the surrounding flow at its edges. A gesture on a
selection belongs to that entity. A scene-wide current can reach several
entities. Save that choice with the gesture.

An illustration can supply silhouettes, colours and clusters. Preserve
the distinctive shape of a finished drawing. A rough sketch leaves more
room to invent the marks. Changing the wind should never require another
illustration.

## Drawing energy

An artist can draw a swirl simply to say “energy turns here.” It needs
no wind, water or other physical explanation. Keep three choices separate.

- **Path.** A loop gives the sense of rotation. A spiral can gather
  inward or unfurl outward. Keep its drawn shape and direction.
- **What follows it.** Paint can circulate inside a form, a group can
  orbit a centre, or a pulse of light can pass from dab to dab while
  their positions hold. Let the artist choose which.
- **Where it lives.** A swirl drawn on a wing turns with that wing.
  A current in the surrounding air stays behind when the wing moves on.

The artist's visible line and a motion guide can share a path. Keep
the line when hiding the guide. Preserve deliberately empty spaces too.
In a symbolic drawing, an empty loop can carry as much meaning as a
painted one.

Try changing one thing at a time. Reverse a small swirl inside a moving
form. Its paint should turn the other way while the form continues on
course. Send a pulse along a loose thread. It should follow the thread
as it bends, without pulling it taut or changing the motion of the orbs.

## Force and belonging

A drawn path gives direction. A force changes how strongly something
moves towards or away from a neighbour, a place or that path. An
attachment limits how far it can go. These choices can vary independently.
A gust can bend attached leaves, then carry away a released leaf. The
leaf can stay recognisable through both movements. Its paint becomes
available to another entity only when the scene releases it for reuse.

## Two responsibilities and a shared current

**Entities own form and behaviour.** A meadow contains patches, a patch
contains blades, a blade carries particles. Each part can constrain how
its particles move. Anchors, joint limits, cohesion, drag or slack are
available when the subject needs them. A travelling wave can also be
computed directly from place and time. A physics solver is optional.

**Paint owns the mark.** An entity can suggest a brush and how much of
each particle's path to show. A blade can be a short taper made of close
dabs. A current can leave a longer, broken stroke. A still mass reads
through clustered dabs of different sizes. The same particles should
read in plain dots before adding bristles, pigment, glow or grain.

**The current is shared input.** Sample its direction, strength and
timing where each part lives. Nearby parts feel the same passing gust
with small differences in delay and resistance. Keep the underlying
rhythm slow. Let occasional faster marks reveal where the energy goes.
Quiet areas give the eye somewhere to rest.

| Subject | What holds together | What travels | What the brush shows |
|---|---|---|---|
| Grassy hill | Ridge, roots and blade lengths | A crest of bending and recovery follows the slope | Short curved blades and a passing change of light |
| River | Banks and channel | Particles advance along the current at varied speeds | Longer tangent strokes around quiet pools of dabs |
| Cloud | A loose cluster | The cluster drifts one way as particles turn within it | Soft edges and curls inside the cloud |
| Maple | Trunk, forks and attached leaf clusters | A gust reaches the tips, then carries a few released leaves | Dense dabs open into sparse moving marks |
| Golden thread | Connections to the orbs and available length | Slack changes shape before tension moves a neighbour | Fine overlapping dabs stay on the bending strand |
| Aurora | The foot of each soft fiber stays on a shared curve | The curve bends as a pulse passes. Marks drift along the hem. | Short overlapping strokes climb away from the hem and fade into the sky |
| Waterfall | The ledge, rocks and overall arc | Water accelerates through the drop. Impact launches spray and ripples. | The same descending mark shortens into a dab as it enters the foam |

### How to carry the rule to the next painting

Track three points separately. Pick a fixed point in the composition, a point
on the moving shape and a bright particle on that shape. Watch the particle
relative to the moving point. A pulse can pass quickly through the field
while each stalk moves only a few pixels. A bright particle racing along
an already bending line can make the whole sky feel hurried.

Record the resting shape, what binds a mark to it, the direction of the
current, the response time and what happens when a particle leaves. Choose
the visible length of the stroke after checking that motion in Dots.
Watch one loop at normal speed and step across the seam. Check the fastest
visible marks as well as the average. A faded reset should be invisible.

In the [directional studies](../libs/particle-shapes/examples/living-painting/tide/README.md#directional-studies)
these rules are implemented by individual guides. Wind in one study and a
pulse in another are related design ideas. There is no shared world
simulation connecting the studies.

### Clouds as an optional simulation

**The original Gust** is the directional wheat study. Its [cloud guide](../libs/particle-shapes/examples/living-painting/tide/direction-guides.js)
drifts dabs within the painted silhouette and moves nearby puffs together.
The clouds have their own timing. They do not sample the wheat's gusts or
the moist-air model. The [field scene](../libs/particle-shapes/examples/living-painting/picture-field.js)
uses the air model when a sky is present and the scene enables `clouds.physics`.

**The live gallery** gives September Wheat a separate cloud pass using
the same [weather](../libs/particle-shapes/examples/living-painting/bend/weather.js)
as The Bend. Its clouds have a longer journey than the 12-second wheat
cycle. The Bend has a separate 18-second boat crossing. The cloud bank
continues moving when the hull reaches its destination. The artist can
turn the clouds off to inspect the clean sky. A bounded set of simulated
poses supplies the internal motion. A smooth overlap repeats it after
the initial 40 seconds while the horizontal travel continues forward.

Cloud Country, September Wheat, The Long Grass and Windward use a two-dimensional
slice of air moving with the cloud bank. The [air model](../libs/particle-shapes/examples/living-painting/moist-air.js)
starts with the distribution of painted cloud marks. It moves heat, vapor and
liquid water, estimates pressure to limit compression and lets moist air rise
or sink. Condensation releases heat and evaporation absorbs it. Drawn wind
changes the air velocity in the path of the gesture.

The [cloud particles](../libs/particle-shapes/examples/living-painting/cloud-motion.js)
follow that velocity with a little inertia. Each dab samples water where it
has traveled. Condensation thickens it and evaporation thins it. Dab identity
survives. The simulation has artistic constraints. It replenishes moisture,
prescribes small heat sources, accelerates weather time and gently attracts
paint toward its starting arrangement. It cannot grow a new bank in empty sky.

**Try it.** Pause and switch between Clouds · Air and Clouds · Drift at the
same instant. Follow one edge against a neighboring tuft. Solo isolates the
cloud pigment. Toggle Dots to see the same motion without bristles. A cloud
change should leave the sky, land and every unrelated mark unchanged.

**Studio boundary.** A named Book backplate can be selected. Studio supplies
selection context to the Designer. A targeted speed edit to a backplate
changes its drift and parallax duration. The gallery's cloud particles
currently belong to the example. Their air settings have no Paperclip
node or Studio inspector yet. The Inspector and AI should eventually edit
the same optional behavior on a stable layer ID. A request to change only
that layer should reject a scene-wide operation, preview its diff and undo
in one step. Selection in an AI prompt alone does not enforce that scope.

### What an entity can own

Give the artist a way to draw the flow *inside* a shape. Try two adjacent
clouds under the same wind. Draw a small clockwise curl in only one of
them. Both should travel east. Only the selected cloud should turn its
paint clockwise. An artist can change the brush while watching the same
particle complete its turn.

For an entity with inertia, keep a moving reference path and a displacement
from that path. A touch changes a particle's velocity. Stiffness pulls it
back toward the moving path and drag damps its relative motion. This lets
a stream bend around a fingertip and reunite downstream. A rooted blade
would apply the same impulse at a joint, with its base pinned.

At release, pass the particle's identity, position, velocity and recent
path to the receiving entity. A falling leaf inherits the moving branch's
velocity. Once it reaches the water, the current can gradually steer it.
The brush can still read the part of the trail drawn in air. This handoff
is a design goal for the shared engine.

### Which motion makes a streak?

Trace the particle's own recent path with its parent held in the current
pose. A boat can rise with a wave and keep crisp dabs on its hull. The
water beneath it can leave long strokes. A camera pan adds no streak to
either. A bent blade has length because of its shape, even when paused.
Brush reach limits how much travel remains visible.

For grass, sample the arrow **before** posing the blade. Measure distance
along the curve to decide when a crest arrives at each patch. Propagate
that crest from tail to head. Let the tip follow the base with a slight
delay. Reversing the arrow reverses the order in which patches respond.
The blades can recover locally while the wave continues forward.

### What can move inside a mark?

In [The Bend](../libs/particle-shapes/examples/living-painting/bend/README.md), imagine
pinching a stroke at both ends. A river can carry those two points downstream.
The paint between your fingers can flex without pulling the water off course.
On the roof, where there is very little travel, the same rule gives a short
dab a much smaller reach. A point with no length stays a point.

**Filament is an experiment in paint.** The entity hands over the path,
particle identity and depth. The brush bends the interior of the path.
Changing the brush must leave the boat's course, its reflection, and the
order in which it passes the reeds intact. Never count a vibrating mark
as proof that a current is flowing. Switch to Dots to check that separately.

The name is a nod to string theory. Quantum field theory describes particle
excitations in fields ([CERN](https://home.cern/science/physics/higgs-boson/what)).
Recent work derived signatures of strings from assumptions about scattering.
Those calculations leave the question of experimental confirmation open
([Caltech, May 2026](https://www.caltech.edu/about/news/string-theory-emerges-from-almost-nothing)).
Neither result prescribes a visible shape for paint.

For the actual motion, a useful model is an ordinary string with fixed ends.
Its first mode bends in a single arc. The second bends the two halves in
opposite directions ([OpenStax](https://openstax.org/books/university-physics-volume-1/pages/16-6-standing-waves-and-resonance)).
We chose slow frequencies and small amplitudes for viewing a painting.
Real brush simulation also gives a useful distinction. Adobe modeled the
bristles as strands during paint transfer ([virtual bristle brush](https://research.adobe.com/publication/industrial-strength-painting-with-a-virtual-bristle-brush/)).
Here the deposited mark continues to move after the brush has lifted.

## Acceptance scenes

Use the same drawing, seed and clock for each comparison. Hold the camera
still first. Inspect particle positions as well as the finished painting.

| Check | Action | Passing observation |
|---|---|---|
| 1 · Reading | Draw two ridges, select one, say “grass” and draw an uphill arrow. Hide guides. | Both ridges remain recognisable. The selected slope grows grass. No label or arrow is baked into the art. |
| 2 · Direction | Track one crest at three patches along the arrow. Reverse the arrow. | Peaks arrive A, B, C and then C, B, A on reversal. The neighbouring hill retains its own timing. |
| 3 · Roots | Compare the same blades with and without a stroke, including at maximum bend and under a loop. | Roots coincide in hill coordinates within numerical tolerance. Segment lengths hold. Tips bend. The meadow keeps its coverage. |
| 4 · Material | Apply the same curve to grass and to water. | The grass passes a bend down the line. Water particles themselves travel down it. A loop curls the existing marks within reach. |
| 5 · Paint | Pause mid-wave, switch dots to oil, then resume and pan. | Positions, phase and attachments agree across looks. Trails turn with their paths. No sideways smear or detached decorative swirls appear. |
| 6 · Continuity | Undo the arrow, save and reopen, then repeat on a differently shaped hill. | Source strokes survive. The saved direction and timing replay. The same rules follow the new contour without hand-placing a gust. |
| 7 · Restraint | Watch a full passage with guides off, then turn the current down to zero. | Direction reads from the painting alone. Patches vary together without pulsing in unison. At zero the forced wave settles and the composition holds. |
| 8 · No curtain effect | Replay Copper October and a second landscape from the same clock with a still camera. Compare Calm and Gentle in both Dots and paint. Follow two branches, a trunk fork, the grass roots and a distant edge for at least eight seconds and through a full gust. | Wind reaches different groups in sequence. Neighbouring clusters turn and recover around their own attachments. A travelling fold that bends the image across unrelated groups fails, even when every dab moves. |
| 9 · Living paint | Watch each scene at 1× with the camera still and no gesture. Compare Dots with paint. Track a quiet patch and a moving subject separately. | Each visible mark has subtle life. Solid silhouettes hold, and moving subjects carry their own paint. Camera drift, a shimmer over a still subject or tiny jitter alone cannot satisfy the subject's motion requirement. |

Record the exact scene plan and the renderer used for the comparison. If a required
actor or guide is missing, record a failure even when all available checks pass.
See the [Field Book review procedure](brushwork-field-book.md#priorities-across-scenes).

## What exists and what remains

- Finding Light's `docs/particle-studio.md` describes the sketch and
  reading loop. Its `docs/engine-behaviours.md` supersedes the earlier
  acceptance draft. See A.3 for ownership, B.3 for continuity and K for
  proposed traits. Dotwork's later record at `a2b98bc` marks those
  scenarios as historical. Its `docs/particle-blocks.md` §0 records
  the agreed rules for nested things, motion and paint.
- The shared engine already separates [painted forms and arrows](../libs/particle-shapes/src/painted.js),
  [stroke history](../libs/particle-shapes/src/strokes.js) and
  [brush styles](../libs/particle-shapes/src/styles.js).
  [Hill & Uphill Wind](../libs/particle-shapes/examples/finding-light/hill-book.js)
  is an authored example.
- The local living-painting study has rooted blades, travelling waves
  and drawn currents. Its `interpret.js` poses blades before applying
  `currents.js` and `gestures.js` to the resulting marks. These passes
  can translate the roots. The first integration test should combine
  checks 2 and 3 with both passes enabled.
- The reusable path from labelled doodle to a saved, scoped current
  driving those constraints remains a design target. The yarn study is
  also a prototype. These examples do not establish player parity.

### Reproducing the root drift

Use the meadow alone from the local `living-rolling.test.mjs` fixture.
Enable waves and currents. At 1.3 seconds compare the first path point
of each blade with and without a straight gesture from (0.2, 0.8) to
(0.8, 0.8) in normalised canvas coordinates. In the December study,
the largest horizontal difference among marks above half visibility
was 113 px at 960 px wide. Reversing the arrow gave 126 px. Check 3
requires both differences to fall to zero while check 2 still passes.
