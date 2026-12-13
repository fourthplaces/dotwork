# Brushwork rule audit · 12 December 2026

## 13 December 2026 · Voyage Rust preview

Repro: <http://127.0.0.1:59160/layers?work=voyage&scene=0&transition=starry&duration=9&strength=1&fade=0.4>

**Baseline before the signed-path fix (verified).** The same WASM was
isolated at 960×720 and 60 Hz. Nine short time samples were taken across
19.4 s, and wraps were excluded. `wave_far`, `wave_mid` and `wave_near`
hold 12k dots each. At t=2.8 s they moved +15.5, +31 and +52.1 px/s. At
t=7.5 s they moved −11.4, −22.8 and −38.3 px/s. The path ignored
direction: `abs(speed)` drove a faux sinusoid, and the returning slide
doubled it.

**After the signed-path fix (measured).** Signed speed now follows
full-width, x-monotone `Arrow` guides, and per-dot pace varies by ±6%.
With the same setup (12k dots per band, 960×720, nine samples, wraps
excluded), far/mid/near moved right/left/right in 100% of samples. Mean
x speed was +17.3/−29.9/+50.2 px/s at t=2.8 s and +17.2/−29.9/+50.3 px/s
at t=7.5 s. No slide was observed. Against the baseline, direction no
longer flips between samples, and speed holds steady over time.

**Sky swirl controls.** Swirl speed and width in `TheSky` are driven by
six `skyPaint` tokens in
`examples/paperclip/boat-voyage/pc/brushwork.pc`. They start slower and
thinner. `Arrow.size:[scale]` sets the width. The `swirl.size` radius is
unchanged. The live web knobs only change the preview; they do not write
the file.

**Sky motion (historical).** Before local streams, the short-reach sky
path drove a false whole-sky oscillation. A first fix skipped that path,
leaving 66% of sky marks moving through the three swirl fields only. That
figure predates local streams and is not a current measurement.

*Evidence (first Rust preview after the wave fix, 960×720, 60 Hz,
t=2.8 s).* All 7,962 moving sky marks moved less than 0.35 px a frame,
and every one was painted at its resting angle. The Rust eddy rotated
each mark at a fixed radius. It ignored the guide's turns, `reach` and
`inward`.

*Engine rule (Rust).*
- An ordinary dot with an `Arrow` follows signed distance along its path.
  It faces the local tangent, even at slow speed.
- Long dabs bend with the local curvature. Short dabs stay nearly
  straight. No history smear is drawn.
- Swirls and paths with limited reach are local streams. A limited-reach
  path works the same alone as beside a swirl. The nearest matching guide
  wins. Dots outside every reach, or past a path's ends, stay in place.
- The rule is generic. No scene gets its own fix.

**Measured (Boat, Rust WASM, 960×720, 60 Hz, t = 2.8 s).** Of 12,000 sky dots, 5,762 now move on local guides. All 5,762 clear the 0.35 px shader threshold, none point backwards, and 5,552 have cosine > 0.99 against centered frame differences. The 6,238 dots outside reach are held. The shader approximates the curve with a quadratic bend. This applies to ordinary path-guided dots; explicit authored stroke tails keep their own direction and are not included in the local spiral motion. No Metal device parity is claimed.

**Remaining gaps.**
- None of the 20k stars move.
- About 46% of the 12k marks on each gull move, through wing bones. The
  body has no per-mark drift.
- All 12k cloud dots drift left at 7 px/s, but no moist-air deformation
  applies.
- JS river transfer modes have no Rust equivalent.
- The generated `sunlit_pollen` uses `Flow`, which Rust Brushwork does not
  evaluate.
- Legacy dot paintings do not use the dab drift of authored strokes.
- No device parity is claimed. These results come from the web WASM
  preview only.

**Keep these distinctions.**
- Generic Rust paths are not the full JS feature set.
- The web comparison wind picker has six fields. JS has river transfer
  modes and authored scene configs.
- Instance names are scene-local. Paperclip history is separate from
  browser history.
- Parity of Metal live controls is unverified.

**Follow-up: Boat → Seagull flight.** The local wave tangent kept winning
after wind had moved the dots. Ordinary fast arrivals dropped back to the
resting brush angle, and Layers eased twice. Rule for moving transitions
in Layers: the host keeps time linear, and Rust eases once per scene. In
continuous flight, a dot faces its final on-screen head movement, its
length stays bounded, and it eases back to the local guide or painted
angle near rest. This covers ordinary dots in opt-in moving transitions
only. Original, dissolve and authored explicit tails keep their own
rules. To check: run both directions, pause the clock while the
storyboard advances, run forward slowly, and seek to confirm no long
trail remains.

Rule for the six fluid winds: each dot's opacity follows its own travel
and reaches zero while the dot is still moving. Arrivals and departures
share one stagger. A redirect keeps the dot's seed and its current
storyboard position, and brakes through the reversal over about 0.3s.
Only a fresh turn draws a new seed. To check: pause the local clock,
step through a redirect and a fresh turn, and confirm no dot pops,
freezes visible, or reseeds mid-flight.

Earlier design decisions below still apply.

---

**Update after the audit.** The [live gallery](../libs/particle-shapes/examples/living-painting/filament-gallery/README.md#weather)
now uses the same moist-air model for The Bend and September Wheat.
The earlier Gallery and Boat Control files are historical comparisons.
The notes below record the original findings. The revised gallery
continues after the crossing and has Air, Drift and Off controls.
The [follow-up](brushwork-field-book.md#follow-up-on-the-bend-and-september-wheat)
records the reason for the change and how to test it.

**The same painting title can open different behavior.** September Wheat
is the clearest example. The Field Book carries a cloud bank over clear sky.
The earlier Filament gallery painted short journeys through the bright part of a
single image. Both show moving particles. Only the first can reveal the sky
that the cloud occupied.

This review covers the artist's feedback, the working tree based on
`30f00d1`, Finding Light's `docs/engine-behaviours.md` and
`docs/particle-studio.md`, and Dotwork's `docs/particle-blocks.md` §0
at `a2b98bc`. Older acceptance cases provide history. The later agreement
and the artist's subsequent corrections guide the calls below. The
[Field Book](brushwork-field-book.md) keeps the scene-by-scene notes.

## How to tell what moved

1. **Hold scene.** In the new gallery the subject stays in place. Every
   dot and stroke should move a little. At Vibration zero the held picture
   should stop. Pause stops both clocks.
2. **Release the scene with Vibration at zero.** Check Dots first. A cloud
   should cross a landmark, the river should follow the bend, and a wing
   should turn about its joint. A change in opacity alone fails this test.
3. **Compare Oil and Filament at the same time.** The visible paint can
   change shape. Its owner, pose, timing, attachments and depth must agree.
   Inspect the spot the object just left. A second image there is a failure.
4. **Check the camera last.** A change in viewpoint should reveal depth
   without creating the movement required by the first three checks.

## Nine gallery studies

The old gallery delegated motion to each scene. Filament pinned both ends
and limited the flex by stroke length. A zero-length dab got no flex.
The new [gallery](../libs/particle-shapes/examples/living-painting/filament-gallery/)
uses a separate [paint movement](../libs/particle-shapes/examples/living-painting/filament-gallery/vibration.js)
in Dots, Oil and Filament. Every vertex and the head move together. At 1×
the excursion from the authored position is 0.45–0.85 painting pixels,
with a slow phase per key. This leaves the entity trajectory, trail length,
depth, color and opacity intact. A painted root can move inside that small
radius while the underlying joint stays fixed. Check both separately.

With each scene held at 3 s, I sampled the actual particle frames sent to
the painter at 3 and 3.73 s. In all 27 scene/look pairs, every mark with
opacity at least 0.05 moved more than 0.001 px. At zero vibration all
held paths matched exactly. This is a check of motion at two times.
It cannot establish perceptibility, frame rate or quality of flow.
Some marks share a floating-point brush key and therefore a phase. Those
keys are unsuitable as unique persistent IDs for selection or handoffs.

| Painting | What the subject does | What still needs review |
|---|---|---|
| The Little Mariner | The engine samples real particle history. Sky trails affects only the upper two swirls. The cloud form wraps along a straight run with zero brush history. | No moist-air deformation. Keep the hull as dabs. Compare 0.1 and 0.5 s without changing speed. |
| Sea Glass | A painted crest holds its shape while particles climb and turn along the tube. | The guide belongs to this illustration. Confirm the sign at the lip when the wave faces the other way. |
| September Wheat | Stems bend from roots. Light pixels in two sky regions get short mist paths, local puff motion and fading. Broad paint stays close to home. | Highest priority. Separate the whole bank, reconstruct the exposed sky and keep the existing wheat. A passing highlight cannot substitute for travel. |
| The Falls | Long directed strokes give way to shorter foam and mist at impact. | Verify that fresh paint leaves the impact zone without a second frozen waterfall behind it. |
| The Bend | Five peeled planes. Moist air reshapes cloud particles as the bank moves right. The hull carries its reflection. Sky and hills now move in small patches along the paint. | The river and banks still share a plane. Test the water mask on another bend. |
| Foam Lace | Particle paths carry whitewater across the shoreline. | Check the foam's contact with dry rock and the low-opacity resets. |
| Embers | A guided flame rises. The logs receive changing light. | A glow can follow fire but cannot supply its upward motion. |
| Moonlit Sound | Guided plumes break around a rock at staggered times. | Check impact and return flow with the camera held. Sky marks have no independent bank. |
| Northern Lights | A moving hem carries fibers and short runs of light. | Watch the stream against the ribbon through the loop. Smooth sampled paths alone cannot rule out dropped frames. |

The first boat and The Bend are finite shots of 12 and 18 scene seconds.
When the player says Replay, both clocks have stopped. The other seven
loop. The seven single-image studies have per-mark depth cues, which do
not provide five independently hideable layers like The Bend.

### The Bend with parallax disabled

At one-second intervals from 2 to 10 s, compare each center to its starting
position and take its largest sampled displacement. These are approximate
medians in 960 × 720 art pixels before gallery vibration. The hill and
cottage samples use windows within the valley plane. The cloud numbers
include drift and deformation.

| Region | Earlier | Revised |
|---|---:|---:|
| Sky | 0.91 | 3.93 |
| Upper hills | 0.70 | 1.78 |
| Cottage | 0.00 | 0.35 |
| Clouds | 32.06 | 32.06 |

The bank travels at 4 px per scene second at normal wind. The
[weather code](../libs/particle-shapes/examples/living-painting/bend/weather.js)
samples a small two-dimensional convection model. It changes local
position, orientation, size and opacity. The first boat, the gallery wheat
and Studio's drifting backplates use different mechanisms.

## Twenty Field Book paintings

I replayed the plans embedded in Field-Book.html through the current
[picture field](../libs/particle-shapes/examples/living-painting/picture-field.js).
The existing [audit](../libs/particle-shapes/examples/living-painting/audit-picture-book.mjs)
passed 122 checks. Eighty check finite output, paint, keys and depth.
Ten scenes still have review flags. Alpine Morning only gets those four
basic checks. The six moving banks below opt into moist air. The older
Field-Book-Passing-Clouds.html has just three drift-only banks.

I also sampled Dots and paint at 0, 0.25, 0.5, 1, 2, 4, 6 and 8 seconds
before camera motion. I followed stable rows starting on the canvas with
visibility at least 0.15 at every sample. The median is each mark's maximum
distance from its initial path midpoint, summarized over the picture.
Quiet means under 0.25 px throughout the samples. This threshold flags
areas to inspect. Stone should be quieter than running water.
Cloud travel is median signed horizontal displacement in pixels with
wrapping removed, split between the first 13,000 rows and later rows.
A dash means no separately measured cloud bank.

| Painting | Median px, paint | Quiet paint | Cloud travel, broad / fine px | Next visual check |
|---|---:|---:|---:|---|
| Riverbend | 1.22 | 34% | — | Downstream tangents and variation through both bends. Keep tree clusters out of the water field. |
| The Long Grass | 0.94 | 43% | 68.6 / 68.6 | Rooted heads and a distant flock with changing spacing. |
| Alpine Morning | 1.37 | 28% | — | Isolate valley mist from the snow line. Measure a moving mass of mist. |
| The Apple Ladder | 1.40 | 24% | — | Ladder holds. Branches, leaves and grass respond at different rates. |
| Saltwater Bends | 0.22 | 68% | — | Inspect the channel independently of the large quiet banks. |
| September Wheat | 1.01 | 47% | 86.0 / 85.9 | Preserve this sky behavior with the gallery's rooted wheat. |
| The Breakers | 2.14 | 35% | — | Keep the suspended crest option. Check rock contact and the outward wash. |
| Night Watch | 2.20 | 29% | — | Beacon turns in depth. Check boat contact, lit mist and missing bank. |
| Copper October | 1.31 | 26% | — | Branch loading, cluster lag, leaf release and landing behind nearer objects. |
| Windward | 10.91 | 34% | 67.7 / 67.3 | Hull follows the swell. Check the area behind the sails. |
| Cloud Country | 2.48 | 36% | 61.1 / 61.2 | Watch the clear air between banks for gentle eddies. |
| Above the Bluffs | 0.35 | 41% | 84.2 / 84.1 | Check the wing hinge and direction toward the viewer in flight. |
| Snowmelt | 0.22 | 68% | 57.2 / 57.1 | Check stiff snow shadows and the stream separately. |
| The Red Cape | 1.09 | 35% | — | Keep the collar pinned while folds lag. Inspect the sun rays. |
| The Little Voyager | 2.65 | 1% | — | Check outward rings and light broken by the wave slope at contact. |
| After Rain | 1.25 | 35% | — | Inspect mist along the rainbow and separation of hills. |
| Poplar Road | 0.23 | 57% | — | Preserve the quiet building. Inspect trees and slices separately. |
| Lanterns | 0.24 | 58% | — | Lights should pass behind blades and light the right depth. Check grass shape. |
| A Moonlit Mile | 0.26 | 48% | — | Twinkle and faint air above the horizon. Water stays inside the lake. |
| Spiral Sea | 36.75 | 1% | — | Check arm alignment and the stationary flecks. |

Of 916,869 painted marks meeting the sample criteria, 348,375 stayed
within a quarter pixel. Dots gave 344,519 of 916,403. In both modes
150 Spiral Sea flecks stayed within 0.001 px. The fleck branch in
`night-motion.js` changes opacity while keeping position. The arm
particles actually spiral. These earlier scenes do not receive the new
gallery vibration. Do not turn up the whole landscape to fix isolated gaps.

## What carries over to a new drawing?

The original agreement has seven parts. A parent can carry children.
An entity can have several forms. Only the particle's own travel creates
a trail. Ongoing movement and page turns use separate clocks. A curve and
what runs along it are separate decisions. The nearest explicit setting
wins. The painter interprets the resulting path. These still fit the
artist's request for a quiet painting full of currents.

| Rule from the reviews | What exists | What can fall through |
|---|---|---|
| Honor a finished drawing. Interpret sparse sketches more freely. Keep words, arrows and circles out of finished art. | The Bend keeps the reference and five peels. The studies can hide their controls. | There is no general check that the initial illustration preserves a butterfly's contour, negative space or intention. Compare the source, still and Dots before adding a style. |
| Short clustered dabs describe mass. Long strokes signal travel. | The boat now uses the engine's own history. Dots with zero reach stay compact. A filament flexes along the path. | The single-image studies also author lengths and tangents directly. A drawn mark can point correctly while its center travels the wrong way. Test signed travel separately. |
| A line can drive a current or send a pulse through attached parts. A circle can make a local eddy. | The galaxy follows drawn arms on a tilted plane. The gesture studies move existing particles. | The gallery has no shared saved, entity-scoped finger gestures. Direction, range and undo need a round trip through the editor. |
| Wind reaches each material differently. Roots, trunks, pins and wall geometry hold. | Wheat and reeds articulate. Branches can flex. Wind moves leaf clusters and a pinned cape in their own studies. | Combining the older grass rig and a free current can move its roots. Test attachment after all forces. Avoid whole-plane cloth motion on solid hills. |
| A force can change velocity without changing ownership. Contacts can trigger other events. | Study code covers attraction, spring response, flocks, falling leaves, ripples, light and local eddies. | There is no common rule that hands a released leaf to water, triggers one ring at contact and keeps it behind nearer actors in every scene. |
| Depth must affect overlap, light and motion. | The Bend has layers. Lanterns has moving depth and occlusion. Tidal has a tilted spiral. | A depth value alone cannot uncover hidden paint. Test by hiding the near subject and moving a light through several depths. |
| Paint remains recognizable through edits and page turns. | The original engine distinguishes persistent, reassigned and surplus particles. Wind and River have different matching rules. The maple study fades traveling color toward the ground. | A gallery thumbnail opens a separate scene. No particle handoff occurs. A screen fade does not prove persistence, gentle arrival or continuity after interruption. |
| Select one layer and ask for a change. | Studio has named layers and selection context. Some actors have matching Paperclip joints and book swing data. | Context alone cannot guarantee scoped edits. Compare all untouched IDs, paths and clocks before and after the edit and after undo. |

**Private drawing studies.** I checked local study source for the atom,
Earth, floating clusters and yarn. They have separate implementations.
Keep the atom's overlapping dabs, independent rings and movable soft
light. Earth needs separate rotation, water currents and cloud travel.
Keep every orb on the fine thread, with slack between moving anchors,
several faint outward ripples and a single trigger per meeting. Plant rays
should follow their paths and fade. These are reference behaviors. I did
not replay or republish the private art. The local illustrations directory
is excluded via Git's local exclude file. That exclusion provides no backup.

### Two failures worth keeping as regression cases

**Grass plus arrows.** I reran the [meadow case](brushwork-motion-and-paint.md#reproducing-the-root-drift)
with waves and currents together. At 1.3 s the maximum horizontal
root displacement across 485 visible rows was 113.41 px. Reversing
the gesture gave 126.37 px. The wave-only root test passes. The older
`interpret.js` applies free movement after the blade pose. Feed a
directed gust into the joint before posing, keep the base in hill
coordinates, then check both root displacement and tip arrival order.
This measurement concerns the combined meadow example, not the gallery
wheat or the new tiny displacement of pigment.

**Transitions.** The full current JavaScript package run reported 36
failures, including missing historical demo modules and documentation
checks. I copied current particle sources into a temporary directory and
supplied the book reader, painting data and line helper from
`a2b98bc:playground/demos`. Of 166 selected checks, 164 passed.
In `test/brush.test.mjs`, the first failure saw 2,740 transferred and
736 departing boat marks where the fixture expected 2,746 and 730.
The second found zero late arrivals still shortening their trails.
Both also fail on `30f00d1` with those fixtures. Establish the canonical
fixture and intended handoff before changing either expectation. This
does not establish a regression in the new gallery.

### Where the production path diverges

The [server builder](../libs/rust/dotwork-server/src/exploration/engines/brushwork.rs)
can use a directed Hero peel. For recognized actors the
[rig builder](../libs/rust/dotwork-server/src/exploration/engines/brushwork/rig.rs)
can assign branches, wings or character parts. Scenery and declined rigs
can still get textured backplates with drift, sway or pulse. The native
player can move sampled paint for those layers. Neither route automatically
runs this gallery's vibration or the studies' moist-air solver. A rotating
backplate, local shader or drifting pollen does not demonstrate cloud motion.
I did not compare native Metal frames or run a fresh AI generation here.

**Recommended order**

1. Keep both September Wheat versions as a comparison. Move the whole
   gallery cloud bank over reconstructed sky. Match the Field Book's
   direction and broad/fine agreement while preserving the wheat, house
   and camera. Check for a pale duplicate and a jump at the 12 s seam.
2. Make independent checks for paint life, entity travel, attachments and
   exposed background. Retain the failing meadow, stationary flecks and
   transition fixtures. Do not accept a scene solely because every dot moved.
3. Use the same named behavior and settings from the saved scene in the
   gallery, Studio and native preview. Record the chosen behavior, its
   source, fallback and owner. Run the [first-render evaluation](brushwork-first-render.md)
   on unseen sketches before calling it automatic.

The living-painting examples and these review notes were untracked in this
checkout during the review. They are absent from a fresh checkout of
`30f00d1`. The architecture checks, fast gate and 540 living-painting
tests passed locally. No changes to Rust, Paperclip, Metal or the original
book were needed for the gallery experiment.
