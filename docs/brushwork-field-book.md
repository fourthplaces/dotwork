# Brushwork Field Book review

### Three interactive studies · 12 December 2026

These [experiments](../libs/particle-shapes/examples/living-painting/README.md#three-interactive-studies) use the original painter. Try the same gesture in Maple brush, Dots and Gouache Studio. Changing paint should preserve the gesture, its timing and the grouping of the marks. The camera stays still.

| Study | What to try | What to watch |
| --- | --- | --- |
| Skipping stones · A Moonlit Mile | Drag diagonally across the reflection. | Successive contacts send smaller waves through the actual water marks. The moon and shore keep their own motion. The gesture suggests the stone through its impacts. |
| Murmuration · The Long Grass | Sweep through the middle of the flock. | Both wings travel with their bird as the group parts and gathers again. A force on each mark separately pulled wings away in the first render. |
| Last leaves · Copper October | Brush the lower right crown toward the meadow. | Nearby dabs move together, release in small groups, turn, land on the grass and settle. Check that leaves keep their direction through the landing. |

The flock uses precomputed steering with a local response to the gesture. The leaf paths are authored and the leaves fade back to their branches after landing. A transition into a flowing stream remains untested here. Keep these responses in the examples until a second scene needs them.

First review · 12 December 2026 · 20 paintings from 17 sketches

Feedback records what the artist has said. “Earlier direction” carries a preference from another study. “Open” in Feedback means the artist has yet to review this example. Motion audit describes what the current Field Book actually animates. Pipeline and Check describe the intended behavior and how to judge it. A passing test does not imply artistic approval.

The gallery builder reads the numbered sections below by scene title. Keep each field on one line. Export personal notes from the gallery before changing browsers or moving the file. Only notes deliberately copied into this document become part of the repo.

## Priorities across scenes

1. **Keep the gesture.** Compare the sketch with its interpretation. Preserve deliberate shapes, negative space and arrows. Record assumptions where a sparse doodle admits several readings. The initial sheet used five direct sketch references and written descriptions for the rest.
2. **Give motion a boundary.** Plan which marks belong to the water, ground, foliage and solid objects before choosing a brush. Record near and far banks, branch attachments and occlusion. Try Riverbend, Saltwater Bends and Snowmelt with the same rules and separate guides.
3. **Make direction visible.** A run of marks should carry the eye along a path. Local tremor gives paint life. A moving cluster gives a tree life. Neither tells you where a river goes. Drawn arrows and swirls give the artist control over that distinction.
4. **Keep every mark alive.** With Still camera selected, every paint dab should move a little under its own scene rules. Let distant land move by a fraction of a pixel per dab, independently. Keep the ridge shape stable. Use larger, coordinated motion for foliage and directed travel for water. Test with Dots and with paint at normal speed for eight seconds. Check direction, speed, roots, contact, depth and resets in both. A count of moving dots cannot tell us whether the painting feels alive.
5. **Keep the review traceable.** Record which version was seen, what changed, and which example still fails. Revisit a second scene before making a local fix the default. Keep feedback on individual scenes distinct from the wind transition between scenes.
6. **Reject the curtain effect.** Compare the same eight seconds with the camera still in Dots and paint at 1×. Extend the comparison through a whole gust. Replay Calm and Gentle from the same instant. A shared wind may reach neighbouring clusters in sequence. Reject a moving band that translates the canopy, trunk, grass roots, ridge or shoreline together. Look for rotation about branch joints, different recovery times and a stable silhouette. Turning wind off must leave local paint motion intact.
7. **Check the plan before accepting the render.** Verify that each named subject in the review has a corresponding motion or anchor in the loaded plan. A depth plane alone cannot rock a hull or keep water off rocks. Treat a missing guide as an open failure when its behaviour is required. Record any manual review flags alongside the test count.

See [motion and paint](brushwork-motion-and-paint.md), [forces and transitions](brushwork-forces-and-transitions.md) and [landscape studies](brushwork-landscape-studies.md).

## Direction after the wave

The wave worked when the crest kept its shape and paint traveled through it. The tube also exposed a trap. A line tells us the angle of a stroke, but either end could be its head. Give the path an explicit start and end. When following a painted edge, choose the tangent that agrees with that path.

For the [four follow-up studies](../libs/particle-shapes/examples/living-painting/tide/README.md#directional-studies), ask two questions before drawing a stroke. Which way does this mark point? What travels across the picture? These are experiments awaiting artistic review.

| Study | What to follow | What to watch for |
| --- | --- | --- |
| Ember | Follow a hot mark up the fire and around the bend toward the right. | Firelight can play on a log while its outline holds. Look for paint being pulled back down the flame. |
| Gust | Follow a single wheat head, then follow the gust across the field. | A head leans and returns locally. The timing carries the wind to its neighbors. The ridge and farmhouse should hold. |
| Falls | Follow the brook over the lip, then look at the pool. | The brush turns into the drop, lengthens and gathers speed. At impact the marks break apart and shorter ripples spread outward. |
| Veil | Follow the bright hem from left to right, then watch the fibers above it. | The hem bends with the ribbon. Light can pass across the fibers while the paint in each one rises. |

Pause to compare stroke lengths at the same particle positions. Then play in Dots to check the direction of travel without the brush texture. Keep the camera fixed for both checks. Each guide is specific to its illustration.

### Second review of Falls, Gust and Veil

**Falls.** The artist wants long strokes through the drop, foamy dabs at impact and fine particles in the mist. A single length for a whole body of water misses the transition. Follow one strand down into the pool. The splash should break up before the pool starts spreading outward.

**Gust.** The field looked like a curtain. The first version displaced groups of marks together and brightened them on the same beat. Check a few neighboring stalks during one gust. The roots should hold, the tips should respond at slightly different times and a flower should stay attached to its stem. A sweeping band of brightness can undermine even a good bend.

**Veil.** The artist noticed hard, disconnected strokes and an apparent shadow effect. The first version animated a band of brightness separately from the path of the paint. Oil also lit the raised paint with Brushwork's impasto pass. Follow the lower edge as one continuous bend, then check where the upright fibers meet it. Compare Oil with paint relief off and on at the same time. The line and the fibers should stay together in both views.

### Third review of Veil and Gust

**Gust 2.** The artist liked the wheat. Keep this version as the reference for rooted movement. Its clouds use local puff motion and directed drift within a held composition. The separate moist-air solver remains available in the Field Book. Any future trial of that solver here should preserve the wheat and isolate the change to the sky.

**Veil 2.** The artist noticed jerks and a stream that moved too quickly through the ribbon. The bright marks crossed 1,040 painting pixels per loop. Their speed and the speed of the bending edge both matter. Also check the time between displayed frames under load.

**Veil 3, awaiting review.** The hem has a ten-pixel bend and smoother spring motion. Highlights now travel short stretches at a nominal 7.5–10.5 painting pixels per second. They fade before being reused. Follow the brightest point relative to the bend on both slopes, including where the loop repeats. The review method is in [motion and paint](brushwork-motion-and-paint.md#how-to-carry-the-rule-to-the-next-painting).

## The Bend, awaiting review

The four direction studies started with single illustrations. [The Bend](../libs/particle-shapes/examples/living-painting/bend/README.md) goes back to a doodle and five separate image layers. The river and the valley share one layer. The boat owns its reflection. The sky, clouds and foreground reeds each have a separate layer.

* Fan the layers apart. Hide the boat at eight seconds. The water should continue behind the hull with no second sail or red reflection left behind. Play the last few seconds and watch the reeds cover the bow.
* The moist-air simulation moves the cloud marks. The same joint model used for wheat bends the cattails. Check the tip against its root, then follow the water past the held bank.
* The artist proposed tiny vibrating filaments. Compare Oil and Filament at the same time. Hold the scene and vary Vibration. A long reflection can flex visibly. The house should remain quiet. Watch for a buzz along the skyline or a whole patch changing brightness together.
* For a second test, let a heron cross two banks of valley fog. The wing stroke must follow the joint as its outline changes. For a third, carry a lantern behind orchard branches and check whether its light reaches nearby leaves before the lantern comes back into view.

## Tidal, awaiting review

Can a vibrating stroke travel around a bend without making a spiral look like a turning plate? Use the [galaxy from The Gull](../libs/particle-shapes/examples/living-painting/README.md#galaxy-tidal). The two original drawn currents give the arms their shape. Each dab has its own start along the path, speed and reach. The pull toward the heart changes the speed along the curve. Thickness and tilt put marks at different depths. Keep the camera still.

1. Follow a blue mark as it approaches the gold heart. The mark should travel inward while the arm stays recognizable. Check the gaps between the two arms for flashes as marks fade away and start again.
2. Hold the orbit. Look along a long gold stroke. Both ends should hold as the paint flexes between them. Set vibration to zero. The entire painting should now be still.
3. Lower the tilt to see the spiral from above, then raise it to see the thickness of the disk. The marks on the near rim should appear larger. The change in angle should preserve the two currents.
4. Draw a small loop across one arm. The finger should carry the particles and their strokes together. Clearing the gesture should restore the original flow.

## Filament gallery, first boat review

The artist asked to carry Tidal's paint into water, landscapes and boats.
The [nine studies](../libs/particle-shapes/examples/living-painting/filament-gallery/README.md)
use three sources of movement. The Little Mariner uses Finding Light's
original particle book. The Bend uses five peeled layers. The other seven
use individual illustrations with authored motion guides.

Compare a wave in The Little Mariner with the one in Sea Glass. Is the
direction equally clear when the strokes are short? Check The Falls at the
lip and impact, then hold September Wheat to see whether the vibration
competes with the wind. A change of look should preserve the pose. Record
which examples need less vibration before choosing any new default.

**The Little Mariner.** The artist found the first boat too spiky. At three
seconds, all 7,410 visible boat marks have zero trail length in the engine's
`createStrokes` output. The gallery gave each one a roughly 4–10 pixel
slanted stroke before applying Filament. The spikes persisted at zero
vibration. A separate comparison using the engine's paths restored the
clusters of dots in the boat and clouds while retaining wave trails.
The Dots frames matched exactly. Keep the book's brush duration and allow
a zero-length path when testing a new paint style on an existing book.

**Follow-up on 12 December.** The artist asked for longer trails only on
the two high swirls, and a little movement in every mark across all nine
paintings. The sky and hills in The Bend looked frozen. See the
[rule audit](brushwork-rule-audit.md) for the camera-off measurements,
the difference between the two versions of September Wheat and the
remaining gaps. A passing vibration check says nothing about cloud travel.

### Follow-up on The Bend and September Wheat

**Observation.** The artist still saw static paint. The open Boat Control
tab showed The Bend in Dots with Replay at 18.0 s. That older experiment
already had a moist-air model, but playback stopped at the end of the
crossing. It also predated the shared motion for zero-length dabs.

**Rule.** A journey can end while the painting lives on. Separate the time
of the crossing from the time of day. Stop camera travel with the boat.
Keep water moving downstream, let the hull ride it, let reeds catch the
wind and keep the cloud bank traveling across the sky. Apply this rule
to the gallery in Dots, Oil and Filament. Explicit Pause stops everything.
Hold scene stops weather and travel while the brush keeps moving.

**Check.** Watch the same painting before and after its former endpoint.
With vibration at zero, compare Air and Drift at one instant. Neighboring
tufts should change shape and spacing. Turn clouds Off and inspect the
revealed sky for duplicate pigment. Watch one bank pass behind a tree.
Recheck after 40 seconds for frozen cloud interiors. A loop in the wheat
must never cause a cloud to jump back to its starting point.

**Live edition results, 12 December.** In Dots, with the gallery quiver
excluded and The Bend's parallax disabled, I followed cloud marks by key
from 18 to 26 scene seconds. Median travel was 31.9 px right in The Bend
and 64.2 px right in September Wheat. At 26 seconds, the median distance
between Air and Drift versions of the same marks was 5.2 and 5.6 px
respectively. I excluded marks crossing the screen seam. This separates
the local weather response from the bank's travel. Both effects were
still present from 84 to 92 seconds. The bank wraps outside the frame.
After an initial 40 seconds the model reuses a 32-second cycle of local
deformation with a blended join. Wheat's painted sky required a soft edge
where the cropped right cloud re-enters on the left.

**The Bend, river direction.** The artist noticed sideways movement
and was comfortable leaving small inconsistencies while testing
photographs. In the middle reach around (400, 435), moving fine dabs
traveled about 10.7 pixels left for every pixel down. The current guide
mixes nearby segments and cuts the vertical component in half. Keep this
as an open observation. A ripple can lie across a channel even as the
water under it follows the bend. Test directions against the local banks
before changing any shared behavior.

### Photographs · first studies

The [photo edition](../libs/particle-shapes/examples/living-painting/filament-gallery/README.md#photographs)
uses four public photographs with hand-authored motion guides. Artist
review is open. Compare the composition first, then check Dots with
Vibration at zero to isolate what the subjects do.

| Study | What to watch |
|---|---|
| Bridal Veil | Follow a streak down to its impact. The white water should break into shorter marks and spread toward the lower left. Watch the rock at right for leaks. |
| October Light | Watch the orange leaves on either side of a dark branch. They can turn together in small groups while the fork holds its shape. |
| Along the Merced | Compare the reflected tree tips with the pines above them. A passing ripple should break up the reflection while the granite stays quiet. |
| Before the Rain | Follow the bank above the yellow opening. Check the sky with clouds Off, then watch the same grass catch wind at different times. |

**Gallery Oil playback, 12 December.** The artist saw flicker and jerks
and asked whether the filament experiment was responsible. Bypassing the
filament step left Gallery Oil, Oil and Gouache Studio identical in a
fixed Merced frame. The gallery was discarding the multipass painter's
direction and color history at every tick. Preserve it across adjacent
playback frames. Clear it on cuts and edits. Keep single captures independent.

**Playback check.** Compare 40 frames per photo from 6 s, at 30 fps and
0.65×, with the same marks and camera. For frames 12–39 of Bridal Veil,
the fraction of pixels in the falling water crop (402, 110, 303, 335)
changing by over 20 levels of 8-bit brightness per step fell from 3.04%
to 0.03%. Half-second changes averaged 6.4 levels, down from 8.2.
This measures smoothing, including some loss of contrast in moving paint.
Watch the spray for any loss of direction at slower frame rates.

**Gallery Oil shadows, 12 December.** The same dark ridges appeared on the empty
paper around Atom, the curl of Sea Glass and the sky in A Moonlit Mile.
They survived a fresh, paused render. The shared preset had kept relief at
0.72 after the earlier flat study. Gallery Oil now uses zero relief and
retains the 0.16 paper grain, pigment mixing and depth-dependent brush size.
Impasto still uses raised paint. Check the empty paper and a moving edge
separately. The former catches embossed relief, the latter catches trails
from stale frames. A pixel comparison with a previous build can preserve
either problem.

**Transition timing, 12 December.** The review gallery uses 2.6 seconds
for a turn. Its Transition slider changes that duration independently of
the motion inside a scene. The shared player keeps its previous default
of 4.8 seconds. When measuring a turn, time the work before the first
moving frame separately from playback. Compare the same wind seed,
stroke count and duration, then check the new duration by eye. Keep both
paintings moving during the test.

**Filament decision.** Use the original brush as the baseline. Treat
internal flex as an optional experiment for long marks. In the four
960 × 720 photo studies, median midpoint displacement at strength 1
was 0.11–0.19 px. On marks over 12 px it reached about 0.5 px on the
prairie and waterfall. The extra CPU pass took roughly 5–6 ms per frame
on this machine in Node, excluding GPU work. These measurements concern
the bend inside a stroke. The movement of whole dabs and the subject's
own motion remain separate.

## Review method for new paintings

Use the [first render plan](brushwork-first-render.md) to distinguish the transferable rule from its coordinates in one illustration. Treat these twenty examples as development cases. They have already influenced the rules.

**12 December · Surf and air replay.** The [gallery audit](../libs/particle-shapes/examples/living-painting/audit-picture-book.mjs) samples paint with a fixed camera. All 122 checks passed across the twenty plans, up from 106 checks in the earlier pass. Eighty cover finite values, visible paint, stable identities and depth. The other 42 check selected behaviors. Ten paintings still have review flags for missing guides or coverage. Alpine Morning has only the four basic checks. Manually compare the valley mist against the snow line.

The highest priority for a fresh drawing is a reliable outline for what must hold still and what may travel. A correct sign of rotation cannot tell us if we chose the right center. A water mark inside the supplied lake outline can still cover a pine if the director drew the outline badly. Compare guides against the illustration as well as checking the resulting motion.

## Surf and air review

The latest round starts with The Breakers. Watch a complete cycle with Still camera, then toggle Dots. The bulk of the face should fall and reveal the open sea. A row of spray over a stationary crest fails this check. A white silhouette in the air after collapse also fails. Next compare Night Watch when the beam turns away and Above the Bluffs at the bottom of the wing stroke. Check that no old image of the subject remains behind it.

The twenty scenes use depth regions assigned to the homes of paint particles. Parallax shows those regions from a gently moving camera. A separately moving light can cross a depth boundary. A complete reconstruction of every hidden surface would be needed for a large camera move.

In The Breakers the median crest dab traveled 85.7 pixels from its starting point after subtracting motion common to the painting. The greatest rock displacement was 0.19 pixels. The test uses the broad paint under the foam so flying spray alone cannot pass it.

For each new scene, mark the rigid anchors and paths first. Assign each moving dab one primary behavior. Sample shared forces at the attachment points, such as the bow and stern of a boat. Use the surface slope to direct the paint and light. Render with the camera still first, then add parallax. Keep the same seed when comparing different marks or lighting.

## Initial motion audit across all twenty scenes

This table records issues before the latest round of changes. See the numbered entries below for the current behavior.

With the camera fixed, first watch a recognizable edge, then the paint on both sides of it. For travel, the edge and the bulk of the pigment should cross a landmark together. For a current, track a fleck through the bend and check that its tail follows the same curve. For rooted objects, check the contact point and look for movement in the parts that can flex. A drifting camera, a pulsing highlight and a field of trembling marks can each obscure a missing behavior.

| Where to look | Risk in the first pass | Status |
| --- | --- | --- |
| 02, 06, 11 | Fine marks slide over stationary clouds | Revised and measured with the camera locked |
| 01, 05, 13 | Straight strokes, local resets and color guesses in water | Shared river guides and curved strokes under review |
| 01, 03, 04, 09, 12, 13, 14, 16, 17 | Local sky motion can look like passing weather | Open. Separate foreground silhouettes before translating cloud paint |
| 10 | A moving sky exposes missing paint behind the sails | Under review. Watch the gap between mast and sail, then check the waterline |
| 07, 08, 12, 15, 19 | Surface marks move without a breaking crest, a responding boat, a carried leaf or a linked reflection | Open. The sea in 12 lacks a water rule altogether |
| 02, 03, 04, 06, 09, 14, 16, 17 | Color groups can obscure missing attachments, wind response or falling leaves | Partial. Check what stays rooted and what travels |
| 08, 12, 14, 16, 18, 19 | A pulse or a tremor stands in for light, flight, cloth or occlusion | Open. Fireflies and free stars travel independently, with limited interaction |
| 20 | Rotation flattens toward the outside, depth follows the starting position | Partial. Check one arm through its full orbit |

**Measurement.** For each painting, sample stroke centers every half second through twelve seconds at 960 × 720. Group by starting depth region and behavior. Regions can include background paint. A group mean can cancel genuine opposing motion, and a large individual excursion can include a faded reset. The cloud measurement counts travel continuously through the offscreen wrap. Use these numbers to locate risks, then check the motion rule and rendered image.

**Cloud travel in rendered frames.** Match the blue-to-warm contrast pattern in the interior sky against the first frame at 4, 8 and 12 seconds, with the camera locked. Clear paint history between nonconsecutive samples. The best horizontal match was 0 px at all three times in all three original skies. The revised Long Grass moves right by 32, 64 and 96 px. September Wheat moves by 41, 82 and 124 px. Cloud Country moves by 28, 56 and 85 px. Each uses its own hand-traced skyline, moving cloud dabs at two scales and a separate field of blue paint behind them.

**September Wheat, second cloud pass.** The previous pass still sampled more blue dabs outside the original cloud shape, leaving its footprint in the grain. A fresh preview also showed roof and treetop fragments drifting into the sky. Redistribute the blue paint across the entire sky, protect the skyline and carry the broad cloud paint with the fine marks. In the revised study the mean horizontal displacement of 5,649 cloud marks is 79.72 px at eight seconds. Check that the blue gradually opens up above the roof while the barn stays whole.

**River travel in particle paths.** Sample 49 frames over six seconds. Count a bend when a visible stroke longer than four pixels turns more than three degrees between its two halves at least once. None bent in the original three rivers. The revised proportions are 60.3% in Riverbend, 26.8% in Saltwater Bends and 58.2% in Snowmelt. These include small dabs in the denominator. The quieter bends in Saltwater Bends reflect a second pass that softened sharp hooks near the banks.

The revised paths stayed within the guides at all three sample points. Each measured step toward the foreground increased in y. The direction check excludes steps of 20 pixels or more between samples to skip faded restarts and uses a minimum opacity of 0.2 at the end of the step. This tests the path. Brush width and camera parallax can still carry the outer bristles across a bank. Watch the waterline in both camera modes.

## Revision log

**12 December · Cloud physics · awaiting review.** The artist noticed the drifting bank still looked rigid. Scenes 02, 06, 10 and 11 now use a moving slice of moist air. Switch from Air to Drift to remove the internal motion at the same travel speed. In Solo, watch the wisps above the main bank while drawing a small updraft. Return to Air and check the landscape below. This supersedes the earlier cloud motion measurements.

**12 December · Passing breeze · awaiting review.** In 01, 02, 05, 06, 09, 10, 11, 13 and 16, one disturbance passes from left to right. The sky catches it first at a given longitude. Foliage gives a little later. Grass tips follow the lower stalk. Pick Calm to remove that passing wind while keeping each subject's ordinary motion. Compare Gentle and Brisk with G to restart at normal speed and a fixed camera. B switches between paint and dots. The earlier measurements below and above predate this pass.

**12 December · Depth study · all twenty scenes.** Each painting now has a hand-authored group of particle planes. Depth belongs to a mark's original subject or surface, independent of brush size. Use D to cycle Parallax, Still camera and Show layers. Cool colors indicate distance and warm colors indicate proximity. Check motion first with a fixed camera, then watch the foreground move past the horizon. The hillside should keep its shape in both views.

**First depth check, superseded.** All 880,192 stroke centers moved at least once in eight samples. The smallest change in The Long Grass was about 0.13 pixels. This check missed stationary cloud silhouettes. Keep it only as a check for frozen paint.

**Depth limits.** These are regions of one illustration. A small camera move gives parallax. A larger move would reveal missing paint behind objects. Before increasing travel, reconstruct those hidden surfaces. Check the gull's wingtips, the apple ladder and the traveler's silhouette against the depth view. A future planner should propose these contours alongside the motion guides.

**12 December · The Long Grass, pass 2 · awaiting review.** The first pass moved the ground and grass together. The artist found the cloth-like wave unrealistic. The new pass uses a hand-traced foreground edge. The distant hills keep their shape while grass tips and flowers respond to the breeze. A future scene planner should distinguish the ground from what grows on it before assigning motion.

**12 December · Riverbend, pass 2 · direction reversed.** The original color threshold picked up cool shadows and missed white foam. The second pass used hand-placed banks and crown regions, with a shared sway and individual tremors for the leaves. We misread the request to follow the bends and sent the water upstream.

**12 December · Riverbend, pass 3.** The current ran toward the viewer. The centers turned, but each brush mark remained a straight, rigid segment. Saltwater Bends and Snowmelt still used a direction estimated once from nearby colors.

**Next pipeline experiment.** Produce the same guides from the drawing and illustration, then let the artist correct them. The Field Book reads optional `banks` rows of `[y, leftX, rightX]` in increasing y and `crowns` ellipses of `[centerX, centerY, radiusX, radiusY]` in the 960 × 720 painting. These rows assume one channel per horizontal slice. Branching streams, a change of direction and overlapping foreground objects need explicit paths and occlusion. Cloud ridges use the depth guides’ 320 × 240 space.

## 01 Riverbend

**Feedback** The first pass felt static. Trees flowed like water and the current scattered. Leaves should shake in small clusters. In the second pass the river appeared to run upstream. The strokes still felt disjointed and too uniform. Different parts of the same current need to pick up and lose speed together.

**Motion audit** A shared local current varies the speed and length of neighboring strokes through the bends. The main direction stays downstream. Fine highlights travel over a shorter, denser body of paint. Compare the same instant in Dots and Maple.

**Pipeline** Start the current in the distant hills and carry foam downstream through each bend toward the foreground. Align the strokes with the flow. Keep blue tree shadows out of the water.

**Check** Follow the highlights from the narrow stream into the wide foreground. They should come toward you through both turns. Neighboring crowns should stir in place while the trunks stay rooted.

## 02 The Long Grass

**Feedback** The wave across the hill looked unrealistic, like fabric. Earlier feedback also flagged horizontal blur in the grass. The clouds looked stationary with a thin veil of moving paint over them. Keep the grass. Try a small distant murmuration over the ridge.

**Motion audit** A small flock borrows sky particles for bodies and wings. Each bird steers with its neighbors and keeps its distance. The cloud simulation and planted grass still have separate motion.

**Pipeline** Give the clouds, hills, fields and poppies separate depths. Hold the ridgelines and soil in place. Let a breeze catch small patches of grass at different times. Keep the roots planted and let poppies lean with nearby blades.

**Check** Watch the saddle between the hills against the sky, then draw wind across it. The silhouette should hold. Look down at the poppies and check that nearby grass tips lean and recover without the ground lifting.

## 03 Alpine Morning

**Feedback** The flat shimmer looked artificial. Explore moisture collecting in the valley and leave the peaks solid.

**Motion audit** The sky turns in slow local eddies. Fine valley pigment follows the valley floor, with longer visibility low down. This is a guided model of mist. Test the saddles for stray movement.

**Pipeline** Separate snow from clouds even where both are pale. Use short dabs on the ridges and longer strokes in the air. Keep the skyline from the sketch.

**Check** Pick a snowy point and follow the sky behind it. The point should keep its shape while the sky passes.

## 04 The Apple Ladder

**Feedback** The crown looked like a single wobbling blob and the grass stood still. Keep the ladder rigid.

**Motion audit** Individual boughs give to the breeze and spring back. A separate outline protects the ladder and trunk. The grass uses the planted meadow response. Apples follow the paint around them without separate weight.

**Pipeline** Bind apples to branch tips and leaves to smaller clusters. Keep the ladder in contact with the ground and the tree.

**Check** Watch an apple, the leaves around it and the top rung together. The leaves should stir first, the fruit should lag and the rung should stay seated.

## 05 Saltwater Bends

**Feedback** The strokes looked stiff as they flowed down the river. This is a second reading of the Riverbend sketch. Paint filters may accentuate the mechanical motion. Compare the unfiltered particles with the same strokes in paint.

**Motion audit** The main channel shares Riverbend’s varying current. Side channels still lack tidal exchange.

**Pipeline** Trace the tidal channel independently of the orange banks. Specify the tide direction once. Slow the current in the shallows and keep bends connected.

**Check** Follow three highlights across the broad turn. They should agree on direction, curve around the point and stay off the mudflats.

## 06 September Wheat

**Feedback** The cloud still felt stationary under a shimmering translucent layer after the first revision. Earlier direction was for hills to carry slow waves of energy.

**Motion audit** A passing breeze drives moist air through the clouds, stirs the crowns and bends the foreground wheat. Twelve hand-traced stalks carry groups of marks. Compare Air and Drift over the barn. With the camera locked, compare Gentle with Calm after pressing G. Three sampled seed heads show their strongest extra lean at about 3.5, 6.5 and 8.75 seconds from left to right.

**Pipeline** Let a gust pass from the distant hill into the foreground grain. Give the heavier seed heads a delayed recovery. Keep the barn separate.

**Check** Look for a traveling band of light across the wheat. The roofline should hold still and the stalks should recover at different times.

## 07 The Breakers

**Feedback** The original wave looked static. The first animated breaker was rejected too. Study real breaking waves before another painted pass. Keep this as the main water study.

**Motion audit** The whole painted face changes height. The lip pitches forward at different times along its length. Some of its paint flies under gravity, lands in whitewater and disperses. Water surges toward the beach before retreating. The timing and profile are directed by hand.

**Pipeline** Route water up the wave face and over the lip. Release short-lived foam around the rocks. Give retreating water its own path.

**Check** Start with a side view using dots alone, no spray or camera movement. Can you see the swell travel toward shore, steepen, pitch a lip out over the face and hit the water ahead? Track a single dab separately from the crest. Then check the foam running around the rocks and draining back as the next swell arrives.

The separate [Shoal experiment](../libs/particle-shapes/examples/living-painting/shoal/README.md) starts with simulated particles. The side view shows the lip overtaking the lower water. The shore view projects delayed slices of that recording. Review the trapped pocket after impact and the even bands of foam along the crest. The original Field Book scene remains available for comparison.

**Follow-up** Shoal moved in the right direction but lost the character of the illustration. Keep the warm sky, the dark rocks framing the opening and a single, taller, asymmetrical crest. In a new study, separate how fast the disturbance travels from how far individual marks travel. Check the painting at the height of the swell, during its collapse and in the quiet space before the next swell. Each pause should still compose a picture.

**Undertow** The [new study](../libs/particle-shapes/examples/living-painting/tide/README.md) combines a delayed crest, climbing brush particles, airborne foam and a slower retreat around the rocks. Hold O at the peak to compare against the illustration. Toggle B during the fall to see the paths without the paint treatment. Judge whether the fall feels too fast and whether the quiet water still holds the composition.

**Impact review** The face appeared to collapse in place. At the peak, 1,374 visible dark marks lay near the center of the high face. By 3.45 seconds all were below 25% opacity. None of those marks reached the foreground in the sampled frames. Foam at the rocks was generated separately. Keep this as a regression case.

**Next check** Watch a mark rise, travel toward the viewer, strike a particular rock, then rebound or divide around it. Pause just before impact and again after the spray reaches its apex. The two rocks should have different timing and silhouettes. Check that disabling the collision removes the corresponding spray without changing the incoming swell.

**[Rockfall](../libs/particle-shapes/examples/living-painting/tide/README.md#rockfall)** Give the water time to gather, a short collision and a longer recovery. The first pass threw two walls of water. The second gave the spray a dome and long falling streaks that read as rain. The third varies launch speed and direction along the rock. A low splash on the left precedes a taller, split one on the right. Shorten the marks as the spray fragments. Save longer strokes for the run along the beach.

**Travel check** At default settings, track primary water particles at time zero with x between 325 and 560, projected y below 210 numerically and model opacity above 0.25. All 2,802 reached a shoreward coordinate of at least 460 at that opacity within five seconds, sampling every tenth of a second. This tests motion through space. The earlier Undertow count used a different selection based on color. Watch the painted result too, since particles can still be hidden behind rocks. The timing and rock placements belong to this study.

**Follow-up** Rockfall still looked like falling water. Travel toward the viewer and a loss of height both moved the marks down the frame. Watch for the lip passing the lower face before gravity takes over. Keep the original painting in the experiment.

**[The Breakers](../libs/particle-shapes/examples/living-painting/tide/README.md#the-breakers)** Use the side-view fluid paths to move the illustration's pigments across the cove and toward shore. At default settings, compare the median horizontal travel of the lip and foot over local wave ages −0.2 to 0.8 seconds. For material coordinate u between 330 and 440, excluding spindrift, the lip (v between 0.78 and 0.89) moved 152 pixels and the foot (v between 0.08 and 0.16) moved 17 on a 960-pixel stage. The lip starts behind the foot and passes it. Pause and move View to judge depth independently. The closest rocks, crest and horizon should shift by different amounts.

**[Riptide](../libs/particle-shapes/examples/living-painting/tide/README.md#riptide)** Put the rocks in the fluid solve. Compare the same swell over the same seabed with and without solid rocks. Water should rise on the seaward faces, pour through the gap, split around smaller stones and return down the beach. A slow film of water on a rock should read as wet stone. Give fast airborne droplets the brightest paint.

**Impact check** The selected 4.2-second simulation has 132,042 particles with rocks. The two runs match at 104,399 upstream positions at time zero. In the two main impact zones, count each particle once if it rises faster than 2 m/s while above 1.5 m. There were 616 such particles with rocks and 5 without. Inspect the paired videos too. This test measures deflection, not whether the painting feels convincing. The finite basin limits how far we can judge the retreat.

**Headland** The first Riptide crest breaks the horizon in the opening frame. It can look like water pouring out of a wall. Leave visible sea behind the crest and watch the wave cross the gap between the rocks at an angle. Compare the same recording at −29°, 0° and +30° with elevation fixed at 15°. Check that the wave has a readable approach, that the near rock hides the water behind it, and that spray rises where the water hits. A steep, already white crest at the start is still a separate concern. The distant sea has its own motion outside the simulated basin.

**Sea studies** The angle helped locate the wave, but the rendered water still felt out of place alongside the boat, maple and hill. Return to the original Breakers illustration. Borrow the gesture from [Hill & Uphill Wind](../libs/particle-shapes/examples/finding-light/hill-book.js) where a rising path turns into a spiral without changing direction abruptly. Use many related paths to build the body of the water. Let an individual stroke change colour as it climbs, shorten at the turn and disperse as foam. Give each small curl somewhere to come from and somewhere to go.

**Review** Follow one bright stroke over the lip. Does its tip turn with its path? Can you see the current in the blue body before it becomes foam? Pause at the first impact and compare the interpretations at that same instant. Watch the entire sequence for disconnected spirals, mechanical repetition, glitter over fixed water and gaps when paint recycles.

**Crest sketch** The next drawing clarified the ending. Follow the arrow from low on the right up the face toward the left. Turn over to the right, coming forward in depth. The paint becomes white at the top. Keep it white as opacity drops to zero on the short downward hook. The next mark starts a new trip at the foot. No return through blue, full revolution or visible jump back to the start.

**Correction after Crest** The drawing is a motion annotation only. The first attempt turned the arrows into separate upright plumes. That changed the picture and was rejected. In the pipeline, keep gesture input separate from the artwork and its masks. The original Breakers painting supplies the silhouette, colours, viewpoint, rocks, horizon and the shape of the breaking foam. The gestures supply the travel direction, turn, colour change and fade of particles inside that water. Depth may vary how they travel. It should never add extra breakers.

**Acceptance check** Pause anywhere and compare to the painting. The dark green face, the ivory lip and the small wave in front should still read as the same composition. In motion, follow a dab up the face and over into foam. If arrow shapes, repeated hooks or separate fountains can be seen in the paused frame, the motion annotation has leaked into the composition.

**Undercurrent experiment** Treat the reference as the high point of one wave. Keep the shoreline, rocks, horizon and palette while the body of the water gathers and breaks. The local gesture still governs how each mark travels through the body. In the comparison with Current, the direction of movement in Undercurrent on the right felt closer.

**Checks during the fall** Watch the area where the crest used to be. Clear sky and distant water should emerge without any hanging foam, cutout edges or dark line along the old silhouette. The lip should run ahead of the green face, strike the trough in stages and send broken whitewater between the rocks. At the end the foam should disperse without the water retracing the lift.

**Suspended moment · current direction** Hold the shape of the wave just before it breaks. Let the viewer anticipate where the water goes next. Keep feeding paint up the face. Let small groups of whitewater roll forward at the lip, break into flecks and fade while other groups take their place. Reserve the full collapse check above for scenes that tell the story of a complete break.

**Check the painting first** Keep the framing fixed throughout. In a paused frame the wave, rocks and beach should match the illustration. In motion, the eye should travel up the green face, through the white and out with the spray. Compare several moments across the loop. The crest stays high even as individual marks leave it. The moving paint itself should lead the eye.

**Three new surf studies** Try changing the illustration and the way paint moves in depth together. Keep the frame fixed. These are hand-directed experiments.

| Study | What to follow | What would look wrong |
| --- | --- | --- |
| Glass | Green strokes climb the face and turn toward the light. The white lip comes forward across the hollow. | A rotating disc in the dark opening or a drawn spiral over the water. |
| Sound | Water hits the rock and divides into plumes. The tips reach their peaks at different times. | The rock moving with the water, or a static silhouette with glitter on top. |
| Lace | Two shallow ridges approach the sand at different times. The thin wash drains back. | A single sheet of water and sand flexing as one. |

Pause and compare the same instant with Depth at zero and one. Check the colors in the shadow and at the leading edge. Switch to Dots and play to check that the paint itself moves. The reference is available by holding Original.

**Return to Breakers** The three new studies landed well. Reuse their particle renderer with the original sunset painting. Keep the frame fixed and compare with Suspended. Check the rising green face, the bright tips of the crest, the nearer breaker and the wash between the rocks separately. Compare Oil and Maple at the same instant to isolate what the painterly shader adds. The guides for each illustration are still authored by hand.

**Glass direction correction** A brushstroke can look right when paused and travel backwards when played. The previous guide blended stroke orientations and then picked a direction based on which side of the hollow the particle occupied. Near the top, adjacent particles could travel in opposite directions. Preserve the sign of the flow throughout the turn. Follow a mark up and left from the foot, then up and right around the hollow, then down and right into the lip. Check adjacent directions across the painted face. The lip and sea beneath it may legitimately cross at different depths.

## 08 Night Watch

**Feedback** Keep the night palette. Sweep the beam in depth, rock the boat, move the air and waves and remove the mirage.

**Motion audit** The lighthouse holds still. Dabs project a rotating cone around its lamp. Local glints respond to its bearing. The sailboat samples the swell. Air has its own eddies. Inspect the sky when the beam turns away for a residual wedge. There is no separate cloud bank in this study.

**Pipeline** Attach the beam to the lantern and its broken reflection to the water. Give the sailboat a waterline and preserve the moon above the horizon.

**Check** The light should turn about one point. Its reflection should break with the swell. Watch the boat for a gap under the hull.

## 09 Copper October

**Feedback** Earlier maple studies blew too fast. Detached swirls felt loud. The quieter clustered canopy was closer. The maple still rippled like a curtain. Wind should act on branches and small groups of leaves.

**Motion audit** Branch guides carry groups of marks. A passing gust loads each branch and a damped spring returns it toward rest. The roots stay anchored. The four airborne leaves still lack a full fall and landing.

**Pipeline** Group leaves by branch, stagger the rustle and let a few leaves release into the same breeze. Keep the trunk rooted.

**Check** Follow two leaf clusters on different branches and the fork below them through a whole gust. Reject a diagonal fold crossing the crown even if the trunk holds. Watch a branch before and after a leaf falls. Its neighbors should keep their place. Compare the same moment with Calm to isolate the forced motion.

## 10 Windward

**Feedback** An earlier boat lifted out of the water. The original painted sailboat remains a style reference. Put real motion into whitewater, keep the boat moving and lose the glimmer across the surface.

**Motion audit** Traveling steep waves whiten in broken patches. Bow and stern sample a longer swell for pitch and lift. Cloud paint moves independently behind the sail. Look for a gap along the hull when water drops.

**Pipeline** Sample the same swell at bow and stern to set hull height and pitch. Attach sails to the mast. Let faster strokes pass underneath.

**Check** Follow the hull through a crest and trough. It should touch the sea throughout. Water should pass the boat without running through the sails.

## 11 Cloud Country

**Feedback** Earlier direction was for one-way cloud travel with small internal swirls. The clouds should still read as particles under the paint. Keep the existing clouds. Add very gentle swirls in the open air between them.

**Motion audit** The clear sky has slow elliptical currents. The cloud bank still travels right under its own moist air model. Solo isolates the cloud paint.

**Pipeline** Move the center of each cloud along a path and circulate smaller groups inside it. Keep the distant ridge separate from the cloud base.

**Check** Pick an edge of one cloud. It should advance while its outline changes gently. Toggle Dots and check that the same movement survives.

## 12 Above the Bluffs

**Feedback** The background looked translucent. The gull should fly with articulated wings. The gull is better. The beat still feels flat. It should reach toward the viewer. Check the sea for the same mirage.

**Motion audit** The near wing projects toward the viewer and the far wing recedes. The glide stays in frame. Whitewater is confined to the sea beyond the cliff.

**Pipeline** Group body and wings separately. Carry the body on an updraft and let each wing bend from its shoulder. Give the cliffs their own depth.

**Check** Watch the wing roots during a bank. They should stay attached. The bird should move past the cliffs without dragging the coastline.

## 13 Snowmelt

**Feedback** Snowmelt felt stiff. Even the snowy trees should feel alive while the banks stay put.

**Motion audit** The stream follows both banks. Snow-laden branches turn about their attachments with more give toward the tips. A separate high cloud bank moves behind the peaks. The branches and skyline were guided by hand.

**Pipeline** Distinguish shaded snow and blue pine branches from the stream. Trace the narrows and route highlights between ice shelves.

**Check** Find a blue shadow beside the water. It should hold its position as the current passes. Check that the stream stays connected through the narrowest turn.

## 14 The Red Cape

**Feedback** The red cape felt stiff. Keep the shoulders together and let a slow wave travel down to the hem. Keep the cloak attached to the traveler. Sunlight should radiate outward and the parts should respond to shared forces.

**Motion audit** The hem and folds respond to the breeze relative to the pinned collar. Smoke rises separately. The original yellow ray marks outside the sun stretch and brighten in sequence. Window light still needs review.

**Pipeline** Anchor the cape at the shoulders and run paint along its folds. Separate the traveler, tree and distant cottage. Keep the window glow attached to the house.

**Check** Track a fold to the hem. The shoulders should stay together and the feet should hold the hill. Leaves behind the traveler should disappear at the silhouette.

## 15 The Little Voyager

**Feedback** Keep the motion of the leaf. Let its reflection and the gold on the water ripple outward. The cleaner rings work. Clarify which movement comes from waves and which comes from the painted light.

**Motion audit** Each modeled contact releases an expanding, decaying wave. Their heights and gradients add. Surface slope affects stroke direction and brightness under a fixed light. The gold is sampled pigment. The engine does not compute an image of the sky reflected in the pond.

**Pipeline** Carry the leaf with the surface current. Let the stem trail a little. Emit faint expanding rings at the point of contact and let older rings drift away.

**Check** Watch two ripples age. The older one should spread and fade while the leaf moves on. The leaf should retain its shape.

## 16 After Rain

**Feedback** The rainbow should shimmer like light refracting in mist. The depth of Poplar Road is a good reference. Give the rainbow landscape more separation.

**Motion audit** Nine named depth regions separate the ridge, pastures, rows of lavender, close hedge and other planes. Mist still changes the color of individual rainbow marks. Compare Parallax with Still camera.

**Pipeline** Treat the rainbow as light. Keep its arc continuous as cloud dabs cross it. Send a softer breeze through the rows of flowers.

**Check** Follow one stripe of the rainbow from end to end. Check for breaks, hard outlines or a stripe sliding with the grass.

## 17 Poplar Road

**Feedback** The house moves too much. Keep the architecture settled as the trees stir. The revised parallax feels good. Keep the house steady.

**Motion audit** The house and bell tower move together at one depth with only tiny local pigment movement. The foreground poplars and the road remain separate.

**Pipeline** Pin each trunk beside the road. Pass a breeze along the row with a short delay between crowns. Reduce movement with distance.

**Check** Compare the nearest tree with the smallest one. The gust should reach them at different times. The road edges should stay aligned.

## 18 Lanterns

**Feedback** Make the painted fireflies fly in X, Y and Z. Stack grass into the distance so lights pass through it and catch on nearby blades. The depth works. The long blades looked like tentacles. Use short, tapered paint marks.

**Motion audit** Seven layers of grass now use short broken flecks with a fixed base, a narrow tip and a shared lean in each tuft. Thirty lights move through the layers and brighten the grass by distance.

**Pipeline** Give each firefly an independent flight path, brightness cycle and depth. Hide distant glows behind branches and keep the light falloff soft.

**Check** Follow one light past a trunk. Watch whether it passes in front or disappears behind. Nearby lights should blink at different times.

## 19 A Moonlit Mile

**Feedback** The stars should twinkle. Water motion leaked onto land around the lake. The moonlit scene works. Add a faint current of air behind the stars and keep water off land.

**Motion audit** Air moves in small eddies above the skyline. Star groups twinkle independently. The moon is protected. Only paint within the lake outline receives the water behavior.

**Pipeline** Anchor the reflection below the moon and let small waves break it into moving strokes. Keep stars, shoreline and water in separate groups.

**Check** The path of light should stay beneath the moon as individual glints travel across it. The treeline should never join the current.

## 20 Spiral Sea

**Feedback** The turn went the wrong way and much of the disc looked frozen. Keep the tilted swirl and the painted arms. The disc still looked rigid. Follow the paths of the arms themselves.

**Motion audit** Marks follow short inward logarithmic spirals with different angular speeds and tangent directions on the tilted plane. Handoffs happen at low opacity. The model uses an estimated pitch for both arms. It does not trace every painted arm.

**Pipeline** Follow the painted arms in the plane of the spiral before projecting the tilt. Vary speed with radius and stretch a few dabs along their paths.

**Check** Follow a bright fleck as it turns inward. Watch for a path that cuts across a painted arm or makes the whole disc appear to turn as one piece.
