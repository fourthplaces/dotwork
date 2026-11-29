# Particle engine design review · Codex · 20 November 2026

## Verdict

Keep the scene as a state and the permanent particle pool. The first three sequences already require an ownership decision that the rules cannot make, a hundred particles the worked example fails to wake, and visible motion that the material table does not produce. Build the button page once two independent implementers can predict its counts, its first frame after an interruption, and what must still be visible ten minutes later.

Reviewed the consolidated design at `7858d80` from the local `origin/main` snapshot. This is a hand execution. Counts below are deductions. Proposed rules and trial thresholds are identified as such. Visual predictions are guesses. No engine or phone benchmark was run.

## Findings, most serious first

### 1. Allocate the destination counts before awarding a single particle

**Case.** In valley → ocean the sea is short by 100 even after it gets both trees. In page-1 → page-3, the paired tree is short by 100 while the river has 7,400 spare. Reuse is specified for an unmatched thing and for a Become shortfall. A strict reading leaves the paired tree unfinished. A per-thing loop can wake for the tree before processing the river. Both outcomes violate the count scenarios. Now take a full 20,000-particle river into a scene asking for that same 20,000-particle river and a new 10,000-particle bank. Stay claims all 20,000. E.1 awards the river about 13,333. Running Stay first makes E.1 impossible.

**Change.** Use this order for a single allocation at a simulation step boundary.

1. Validate identities, counts and references. Compute integer quotas for all destinations. When oversubscribed, take the floors of the proportional shares and distribute the remaining slots by largest remainder, breaking ties by stable thing ID. In the example the quotas are 13,333 and 6,667.
2. Resolve relationships between **things** before choosing individual particles. Reserve same-ID continuations globally, then explicit lineage, then pair remaining same-kind things within matched wholes. Apply explicit pins before proximity. A shared permanent ID can encode a pin. Specify what represents a whole after flattening and whether riding implies membership. Reject mutually inconsistent explicit pins.
3. Award each continuation up to its quota. A retained source's surplus can serve its descendants. Where children compete for a source, divide the remaining supply among their outstanding quotas proportionally, with the same rounding rule. Make the awards disjoint. Only then release excess from every source into the common pool. A source that stays has first claim up to its own quota, even if a closer descendant wants those particles.
4. Fill **all** deficits, including Stay and Pair, from remaining live donors, then from sleepers. Fade the unclaimed live surplus. Commit owners and places together. Specify a stable tie break for donors and slots, including empty and coincident shapes. For a region without places, specify a distance target, such as a seeded sample of its intended density.

At rest, with enough capacity and no fade already in progress, a change from total `S` to `T` wakes exactly `max(0, T − S)` and retires exactly `max(0, S − T)`. One owner per ID is a stronger test than matching these totals. The two halves of a split can each report 500 while both hold the same 500 IDs.

### 2. An interrupted change needs two different facts about the scene showing

**Case.** In the third new sequence below, the last request names a bead of 400. The picture still contains traces of 1,000 moving particles. Comparing only the last and next descriptions cannot recover the position, velocity, opacity, life phase or eligibility of the other 600. Comparing only what looks like a cloud can lose the bead's explicit descendant. An old fade completing after a reassignment can put a newly claimed particle to sleep.

**Change.** Define “showing” for identity as the most recently accepted destination, and for motion and supply as the live pool at the instant the new request takes effect. Carry sampled position, velocity, effective traits, age phase, opacity, shape/ride pose and move phase. Give each fading surplus particle one recorded retiring owner until it sleeps or is reclaimed. Its old ID is provenance, available for diagnostics. Generic reuse may reclaim it and reverse its fade from the current opacity. Cancel superseded work, including pending sleeps and rebirths. Publish counts as destination-owned, retiring and asleep, disjoint and summing to capacity. A recycling particle stays destination-owned through an invisible birth.

Repeatedly showing the current destination should be a no-op even halfway in. Compare resolved settings for identical copies, preserve ongoing phases and avoid replaying a once move (B.1–2, C.5). Entering a distinct scene that actually calls for a fresh once move needs a defined activation edge. For several requests before one step, a workable proposal is to accept the last request at that boundary and document that the skipped requests never activate. J.1 can govern relationship choices from the two descriptions. Nearest live donors and their paths necessarily also depend on the current simulation.

### 3. Two valid arrivals can settle to visibly different pictures forever

**Case.** H.6 alone disproves unconditional C.6. Show a boat riding a river at the left, then a scene with just the same boat and no placement. H.6 holds it at the left. Arrive at that identical scene from a boat riding on the right and H.6 holds it there instead. The two settled silhouettes are separated by the frame. The format's omitted placement also means centre, giving a third answer. Drag cannot fix this.

There is a second failure even with explicit settings. Give a loose patch zero hold, weight, carry and wander, a forever life, positive drag and no field. Enter with rightward velocity on one run and leftward velocity on the other. Drag removes motion after different displacements. Choose small speeds so both patches stay inside home. The clouds remain visibly separated. With zero drag even the residual velocity survives. Ongoing flaps, gusts and particle ages also make a pixel-by-pixel still the wrong test of a held scene.

**Change.** For the prototype, give every thing an explicit destination placement or spatial distribution. On dismount, start from the live pose and ease to that placement. If “stay where it was” is a desired lasting effect, mark it as history-dependent and exempt that placement from C.6. Define which destination properties converge, and over what interval. For a tree, test bone positions and coverage after arrival. For a river, compare time-averaged density along its length and flux across sections. For the free patch above, either provide redistribution or promise only its count and style. Define `still(scene)` as a reproducible representative sample from a named initialization, seed and phase. It cannot stand in for both boats.

### 4. A full pool can render an empty scene

**Case.** Use the published ocean alone. Its 9,000 water particles have no hold, downward weight, forever life, a region across the bottom, no `runs`, and a swell move on the region. If gravity acts, loose water can fall through the bottom. Rebirth anywhere in the default frame can put it in the sky. If a region merely supplies places and hold is zero, moving its boundary need never produce a swelling sea. A second valid-looking scene puts fire in the upper half of the frame with `rebirth: home` and gives it a small home entirely offscreen. After the original cohort fades, the report can still say “full” while the fire stays invisible. More simply, finite life with rebirth nowhere exhausts the visible population in a held scene. The last case is detectable at load.

**Case.** Give the valley boat a persistent upstream speed on its finite open path. It eventually reaches the start. Holding it there piles all subsequent motion into the endpoint. Wrapping its solid bones teleports a visible boat. Home acts on loose particles and supplies no endpoint rule for a rider. Similarly, uniform respawn inside a river does not reproduce inlet flow. In steady one-dimensional flow with constant speed, uniform births along the length and exits only downstream produce increasing particle density downstream. More particles cross a late section than an early one.

**Change.** Distinguish the occupied region, the source distribution, the exit rule and the intended steady picture. Define how a loose thing acquires and maintains that distribution even at zero hold. For through-flow, emit upstream in the right cross-section with the local velocity, fade beyond the visible outlet and age-stagger replacements. Reserve the same owner throughout. For smoke, soften the home with an interior fade band or a distribution of exit distances. Move a particle to its sampled source only at zero opacity. A hard edge shared by every fade draws a rectangle. A soft edge alone still gives no reason to expect the desired density. For a rider require a closed path or an explicit end behaviour such as a visible turn and return, or exit and re-entry hidden beyond the frame.

At load, reject missing required sources, impossible source/home intersections and permanent depletion of a required body. Detect degeneracy such as a zero-length running path. Report uncertain cases as warnings. A ten-minute held run should sample visible mass, occupancy by region, boundary fade rate, and river inlet/outlet counts after warm-up. A static check cannot certify the composition of arbitrary moving fields. An intentional once burst may leave a resting end pose (C.5). Give that end pose its own expected visible occupancy so C.1 does not require the explosion to repeat.

### 5. The material table describes endpoints. Its middle needs a physical and a visual meaning

**Case.** Water → fire has two ways to go wrong at once. In a linear signed-weight blend there is an instant of neutral gravity response. If every old forever particle acquires a lifetime of one second and its wall-clock age already exceeds one second, the whole band dies together. A flash followed by an empty frame passes a test that merely checks interpolated settings. The complete midpoint audit follows below.

**Change.** Keep the vocabulary about this size. Specify units, ranges, defaults and update laws for movement. Give gravity a defined default and specify how an explicit gravity field combines with it. Distinguish the tendency to follow an ambient velocity from damping velocity relative to still air. Define a path's local flow and its attraction or confinement separately. A zero-hold particle well outside the path cannot find the path merely by following its tangent. Define how arrivals gather it there.

Several apparent pairs are one operation under specific conditions:

- Carry toward a zero-velocity flow and drag toward rest both damp velocity. Use a relaxation time and an ambient target velocity where that is what the two controls mean. Wind response and independent damping remain distinguishable in moving air. Weight times gravity strength has a similar ambiguity in a single uniform field, but reversing the field for a whole scene and making one material buoyant are distinct operations.
- Leaving and end-of-life dimming can apply the same opacity envelope. Entering and the brightening at birth can share its attack. Specify composition so simultaneous retirement and death do not double-fade or cause rebirth after release. Glow and the brightness component of colour can be the same gain if the renderer only draws luminous points. Keep hue separate and define any additional halo before giving glow an independent dial.
- Rebirth is a location policy. Colour and size over life are curves. Flicker has amplitude and rate. Treating each as “one number” makes K.2 untestable. Store the shared material values once per thing where possible. Carry per-particle phase and any interpolation state that actually differs.

Three requests distinguish missing capabilities from missing sliders. “A spark leaves a trail that records the last bend it actually took” requires position history. “The dark stripe travels from wing root to wingtip on every downstroke” requires look sampled by bone coordinate and shared move phase. “Two drifting sparks flash at the instant they meet” requires a contact observation. Static colour spread, independent flicker and age curves cannot produce these relationships for arbitrary motion. The first two could be bounded extensions if the pictures matter. Leave the third outside the published neighbour-free model.

### 6. A persistent thing also needs a persistent coordinate on its shape

**Case.** Keep the river ID and bend a path by moving a control point. Equality of raw geometry drops every place, contradicting B.3 and H.3. Equality of shape *kind* allows “bones” to keep a rabbit's hind-leg slot when it becomes a bird with no such bone. An incoming boat's mount can jump from a path to a sea surface in one step while the boat must remain continuous. An instantly attached boat and a boat crossing a gap cannot both sit exactly on the new surface throughout.

**Change.** Identify compatible slots by a persistent bone or path segment and local coordinate (including cross-section offset), or by a stable sample ID. Preserve slots on compatible deformation, remap missing slots deliberately, and allocate distinct new ones on a count increase. Give an open path an orientation and distance convention. Define a surface query for swell that supplies position, tangent and velocity at an attachment coordinate. Evaluate mounts before riders, reject cycles, and transport the boat from its live pose with a decaying position/orientation offset to the new mount. H.3 can require contact throughout a deformation. H.5 must allow travel during a change of mount. Water's region and swell need to drive both the visible surface and the query the boat follows.

## Hand execution of the three supplied sequences

Assume a settled source, capacity of at least 12,000, and enough time for a surplus fade to complete before the next row. “Retire” counts particles starting to leave at the change. They sleep after fading. “Wake” counts previously sleeping pool slots. Rebirth inside a thing contributes to neither. The starting scene's ownership is given in each trace. A cold start from the unspecified resting count cannot have an unconditional wake count.

### 1. One band

Every row starts and ends with `band` owning the same 12,000 IDs. No ownership transfers, wakes or retirements. Water → wind, wind → fire and smoke → water each use the two-second default. Fire → smoke takes four seconds.

| Change | What moves and what is unresolved |
|---|---|
| Water → wind | Release the old path places. The rightward run of 0.2 dies away, the frame region replaces the strip, and the gust field appears. Weight tends to neutral, wander increases and the band thins. The rules supply neither a rate for mixing through the frame nor an endpoint/source for the old path. |
| Wind → fire | Gusts disappear. Band positions and velocities initially carry on. The requested region narrows, upward motion and flicker take over, and replacements appear along the bottom line. Region and home are different settings. The data do not say how existing zero-hold particles outside the fire region arrive there or how a long-lived wind cohort acquires independent death phases. |
| Fire → smoke | Over four seconds the bottom source gives way to home rebirth, the region expands to the frame, the lift appears, and short bright particles become longer-lived, growing grey particles. There is no midpoint “location” between a line and a policy. Sample the source at each birth, blending the probabilities of the two valid policies. |
| Smoke → water | Remove lift, lengthen life to forever and replace the frame region with the running path. The path must gather smoke that may be a frame away. Water has no hold and its run points along the path. No stated force takes a stationary off-path particle sideways to its assigned place. |

### 2. Valley, ocean, sky

| Change | Complete accounting |
|---|---|
| Valley → ocean | Start **9,500**. River 8,000 → sea by Become. Tree-a 500 and tree-b 400 → sea by reuse. **Wake 100** for sea = 9,000. Boat 300 stays and changes from upstream river riding to a moving sea surface. Rabbit 300 stays on its bones. The breeze leaves and owns zero. End **9,600**, retire **0**. If capacity is 9,500 there can be no wake and E.1 must ration all three destinations. |
| Ocean → sky | Start **9,600**. Sea 9,000 stays with its swell and phase. Its old `from: river` gives no new claim. Rabbit 300 → bird 300, travelling to flapping bones. Boat 300 has no claimant and retires. End **9,300**, wake **0**, retire **300**. |

The worked example explicitly concludes that nothing wakes on the first change. That would leave the sea at 8,900 or require 100 slots to appear twice. On a reverse sky → ocean, `from: rabbit` is on the *departing* bird. A reversible direct-lineage rule awards its 300 to the rabbit and wakes 300 for the boat. With destination-only lineage, the rabbit and boat instead compete for the bird in generic reuse. The totals alone cannot tell those performances apart. Specify direct lineage in both directions when the opposite endpoint exists, with the split and same-ID precedence above. Do not chase a missing ancestor through previous scenes.

### 3. Valley again, river alone, lark and tree

| Change | Complete accounting |
|---|---|
| Page-1 → page-2 | Start **9,500**. River keeps 8,000, its path and run. Boat 300, tree-a 500, tree-b 400 and rabbit 300 retire, **1,500** in all. Breeze disappears. End **8,000**, wake **0**. The river's membership remains intact, though removing a breeze that affected it can change its motion. |
| Page-2 → page-3 | Start **8,000**. Lark takes 600 river IDs for its flapping bones. Of the remaining 7,400, tree-c takes 500 for its swaying bones. The remaining **6,900** river particles retire. End **1,100**, wake **0**. The rule for nearest needs distinct destination places even when the old river was entirely loose. |
| Page-1 → page-3 directly | Start **9,500**. Lark again takes 600 river IDs. Tree-c pairs with the nearer tree-b and keeps its 400. Its missing 100 come from the 7,400 remaining river, tree-a's 500, boat's 300 or rabbit's 300. That donor pool totals 8,500. **8,400** retire after the 100 are claimed. Breeze disappears. End **1,100**, wake **0**. Exact donor identities require live positions and a distance/tie rule. Saying all of tree-a, boat and rabbit fade is unwarranted. |

Via page-2 the tree is built entirely from water. On the jump 400 particles carry a tree's places if the two tree rigs are compatible. Same target counts are proved. Matching settled geometry requires the extra conditions in findings 3 and 6.

## Three additional sequences

These use the proposed format. Colour overrides use ordinary colour names. Button timing below belongs to the test driver. Each individual scene can be held indefinitely.

### 1. The two ferries exchange banks

```yaml
outbound:
  things:
    - { id: west, kind: ferry, count: 800, shape: { bones: boat, at: [-0.8, 0], size: 0.24 }, material: solid, traits: { colour: red } }
    - { id: east, kind: ferry, count: 200, shape: { bones: boat, at: [0.8, 0], size: 0.08 }, material: solid, traits: { colour: blue } }
landed:
  things:
    - { id: big, kind: ferry, count: 800, shape: { bones: boat, at: [0.8, 0], size: 0.24 }, material: solid, traits: { colour: red } }
    - { id: small, kind: ferry, count: 200, shape: { bones: boat, at: [-0.8, 0], size: 0.08 }, material: solid, traits: { colour: blue } }
```

The intended action is the large red ferry and the small blue ferry crossing the channel. Centre-to-centre nearest gives two zero-distance matches. East contributes 200 to big, west keeps 200 for small, and the 600 surplus from west travel east to fill big. Both hulls change colour and size at their original banks. **1,000 → 1,000, zero wake, zero retire**, exactly the same totals as a faithful crossing. With equal counts the same mistake can occur without even one particle crossing.

**Change.** Keep the IDs across the crossing, or give big `from: west` and small `from: east`. Then all 800 and all 200 travel as their respective ferries. Same-kind nearest works as a fallback in G.12. It cannot infer this intention from the two arrangements. For G.15, specify which data encodes the pin and test retained IDs at each hull, not just counts.

### 2. One moon becomes two

```yaml
one-moon:
  things:
    - { id: moon, kind: moon, count: 600, shape: { ball: 0.20 }, at: [0, 0], material: solid }
    - { id: halo, kind: haze, count: 400, shape: { region: frame }, material: dust }
two-moons:
  things:
    - { id: west-moon, from: moon, kind: moon, count: 500, shape: { ball: 0.15 }, at: [-0.4, 0], material: solid }
    - { id: east-moon, from: moon, kind: moon, count: 500, shape: { ball: 0.15 }, at: [0.4, 0], material: solid }
```

Both destinations explicitly claim the same 600. First-come can give west 500 moon particles and east 100, with all 400 halo particles going east. Reversing the declaration reverses the ancestry. Independent nearest selection can award the same moon particle twice. The proportional split proposed above gives each child **300 distinct moon + 200 distinct halo**. Choose spatially appropriate disjoint subsets within those awards. Total **1,000 → 1,000, zero wake, zero retire**. Test by permuting the thing list and comparing the source counts and ID sets. On the way back, both children name the returning moon. Reverse lineage needs the same shared-destination capacity rule, for example take 300 from each for moon and give the other 400 to halo. A one-to-one match between things cannot implement both directions.

### 3. Interrupt while the other 600 are still visible

```yaml
cloud:
  things:
    - { id: cloud, kind: cloud, count: 1000, shape: { region: frame }, material: wind }
bead:
  arrive: 2
  things:
    - { id: bead, from: cloud, kind: bead, count: 400, shape: { ball: 0.08 }, at: [0.6, 0], material: solid }
ribbon:
  things:
    - { id: ribbon, from: bead, kind: ribbon, count: 850, shape: { path: [[-0.8, 0], [0.8, 0]], width: 0.10 }, material: water, runs: 0.2 }
```

Use capacity 1,000. For this fixture choose a two-second surplus fade (its setting is missing from the format). Hold cloud, show bead, then show ribbon one second later. Cloud → bead allocates 400 cloud IDs and starts 600 fading. At the next click there are **400 bead + 600 retiring + 0 asleep**. From the live pool, ribbon takes the 400 by lineage and reclaims 450 of the 600. The remaining 150 complete their original fades. End **850 ribbon + 150 asleep**, with **zero wakes** across both clicks. The 450 reclaimed particles continue from their sampled opacity and velocity. The other 150 should not start a new two-second fade.

Using only the bead description reports a 450 shortfall in an apparently empty pool. Waiting for 450 deaths delays the click. Waking 450 already-fading slots as if invisible makes them jump. If the old exit fades had actually finished before the click, the correct result would instead be 450 genuine wakes. The same two descriptions therefore admit different **correct wake counts**. Sample the frame before and after the second click, track individual IDs through the old sleep deadline, and check that a second click on ribbon cannot restart its arrival.

## Midpoints of all 28 material pairs

These are **visual guesses** at 50% *blend progress*, for one loose body under the same gravity and a weak lateral flow, with equal counts. For Solid assume a fixed, populated shape with a resolved colour and neutral weight. For other rows assume valid return sources, varied life phases, and a defined steady drag. The table in the design omits drag, opacity, several size/colour curves, actual lifetimes, Solid's weight and source policies. An exact numerical midpoint cannot be deduced. The pairs are unordered for coefficients. Reversing a journey generally changes the visible midpoint because incoming velocities, ages and places differ.

“Independent” below concerns the stated appearance. Blending ordinary coefficients is reasonable where indicated. Lifetime, birth locations and age-dependent appearance always use the typed rules after the table.

| Material pair | What halfway would look like | Is independent easing right? |
|---|---|---|
| Water / Wind | A thinning, pale, fast-carried band with a downward slant and some sideways jitter. | Yes for shared flow, signed weight, wander and brightness. Releasing a path still needs its own rule. |
| Water / Mist | Pale, soft spray, less tightly carried. Descent could slow to a hover or reverse, depending on the two weights. | Partial. Blend motion, coordinate dimming and replacement rate so the band keeps its density. |
| Water / Smoke | A grey-blue, ragged plume. Some particles grow and dim before replacement. Opposing weights can nearly cancel. | Partial. Sample smoke size and fade at the same age phase. Separate size and death clocks produce large newborns. |
| Water / Fire | Pale blue mixes with ember colours, the stream loses coherence and approaches a reversal, with the first short-lived tongues rising. | No for the whole bundle. Couple birth rate, source and age-colour. If a steam intermediate is desired, the endpoints do not specify one. |
| Water / Ember | A carried, downward shower with warm dimming specks among pale blue. | Partial. Downward response can blend, while warmth and dimming need a shared age clock. A uniform colour average can turn the shower grey. |
| Water / Dust | Fainter, lighter falling grains with strong entrainment and moderate jitter. | Yes for the constant look and motion coefficients. Both lives remain forever. |
| Water / Solid | A wet-looking outline gathers while retaining downhill slip around the forming shape. | No for independent hold and destination. Supply reachable slots first and damp relative to their moving targets. |
| Wind / Mist | A faint veil begins climbing and lags behind the air. Turnover is slow. | Yes for carry, signed weight and fade amplitude. Introduce renewal by rate. |
| Wind / Smoke | A blown, grey veil drifts upward, grows softer with age and breaks up unevenly. | Partial. Carry and wander can blend. Size, dimming and death must agree on phase. |
| Wind / Fire | Ragged sparks bend sideways while climbing. The oldest flare colours start appearing. | No for independent flicker, colour and mortality. Random-aged fire must appear without a synchronous first flash. |
| Wind / Ember | Faint orange motes travel sideways with a shallow downward slant. | Partial. Motion can blend. Dimming follows remaining life and births need a valid source. |
| Wind / Dust | Gust-carried fine specks acquire a slight downward bias. Otherwise little may change. | Yes. This is a control pair that should remain visually quiet. |
| Wind / Solid | A faint outline coalesces while stray points are still carried by the gust. | Partial. Blend look and wind response. Give the gathering a slot and an approach time. |
| Mist / Smoke | A thicker-looking grey veil climbs, grows and curls more, with faster turnover. | Partial. Blend movement freely, sample both looks at common life phase. |
| Mist / Fire | A soft climbing cloud begins to sparkle and cycle warm colours. | No for mutually independent look/life/source. A uniform orange flashing cloud and localized tongues of flame are different pictures. Only the former follows readily from homogeneous settings. |
| Mist / Ember | A dim warm haze can hang nearly still as rising and falling response cross. | Partial. A signed-weight crossing is legitimate for one hybrid material. Cascading embers amid rising mist requires two populations. |
| Mist / Dust | Very faint, easily carried grains may suspend between slight rise and slight fall. | Yes for motion and a constant look. Ease turnover down to zero by rate. |
| Mist / Solid | A diffuse, soft silhouette gathers around the shape. | Partial. The distance to the shape controls recognition. A hold value of one half says nothing about that distance. |
| Smoke / Fire | Hot grey-orange wisps, growing and dimming as sparks rise through them. | Partial. Signed rise and wander blend. Fire's white–gold–red curve and smoke's growth must share a normalized life phase. |
| Smoke / Ember | Grey-orange, dimming flecks disperse around the height where buoyancy and falling weight balance. | Partial. A single intermediate is plausible. To show smoke rising off falling embers, assign separate owners or cohorts. |
| Smoke / Dust | A fading grey dust cloud gains wind response and loses upward bias. Some size growth remains. | Partial. Blend motion. As mortality tends to zero, blend the phase-driven growth/fade toward a constant look as well. |
| Smoke / Solid | A grey, swelling outline takes form, with edges still drifting upward. | No for independent home births and firming hold. Respawning far from a nearly finished shape punches holes in it. |
| Fire / Ember | Short, hot flecks cool toward orange. Their ascent slows, then they may fall while dimming. | Partial. Blend signed force, keeping velocity continuous. Couple colour, flicker and dimming to the cooling phase. |
| Fire / Dust | A scattered faint shower of sparks mixes sideways drift with residual upward speed. | No for independent immortal age, flicker and source. Transition out of the flame's renewal and colour cycle together. |
| Fire / Solid | A flickering orange outline starts holding still. Old points can still be rising into it. | No. End source-line recycling as capture takes hold, or points continually abandon occupied slots. |
| Ember / Dust | Duller orange, wind-carried, gently falling motes, with fewer replacements. | Mostly yes. Dimming must approach the dust's steady brightness as turnover ceases. |
| Ember / Solid | A dim warm skeleton resolves while free flecks still sink past it. | Partial. Ease downward force and colour, but coordinate settling, source choice and stable slot coverage. |
| Dust / Solid | A faint, granular outline condenses with residual flutter and sideways slip. | Yes for appearance and ordinary coefficients once compatible places and a damped approach exist. No lifetime change is needed. |

**A finite rule for forever.** Represent renewal as cycles per second. Forever has rate 0 and a one-second life has rate 1. Ease this rate and integrate it over elapsed simulation time into a per-particle normalized phase. Seed distinct phases spread across the unit interval for an immortal cohort, retain live phases at an interruption, and advance each phase until it crosses 1. With a linear two-second arrival the cohort accumulates one full cycle over the arrival. At half progress the instantaneous rate is 0.5 cycles/second. No particle consults its possibly hours-old age to decide it is overdue. Apply an opacity envelope continuous to zero at renewal, choose a valid source there, reset phase with any fractional overshoot and fade back in. Use normalized phase to sample both endpoint look curves, then blend their outputs in a declared colour/opacity space. Immortal materials can use a constant life curve. Returning to forever eases the rate to zero and eases away lifetime dimming so a particle frozen near its old death phase does not remain nearly invisible. Rebirth source choices are discrete weighted samples **at renewal**. A finite renewing thing with no source is a validation error. This satisfies K.6, keeps E.4 finite, and preserves ownership during every cycle.

## Feasibility

### What belongs at a scene change

Finding an ID or a `from` edge by a prebuilt index costs work proportional to the number of things and references. Comparing all same-kind thing centres across the two scenes can cost the product of the two group sizes. For five valley things that cost is immaterial. Specify the metric first. For example, resolve mounts to world space, use squared distance between thing anchors, and break ties by stable IDs. Resolve whole/part constraints before the distance comparison. Changing camera zoom must leave ownership alone (E.2).

Assigning **particles to unoccupied places** is a different cost. For 8,000 river candidates and 600 lark places a full cross comparison is 4.8 million distances. For 20,000 candidates and 20,000 places it is 400 million. Storing just one four-byte distance for each would take 1.6 GB, before storing either ID. Selecting 600 nearest a single anchor only takes a scan plus selection, but all 600 may describe the breast of the bird, leaving both wings empty. Separately finding the nearest donor for each wing slot can select the same donor twice. “Nearest first” does not define which of these jobs has been promised.

**Proposal.** At load, sample destination slots and group them into spatial cells. At a change, keep compatible assignments, group the remaining live donors by current position in one pass, claim locally within the ancestry quotas, then fill leftovers in a stable spatial order. Each donor and slot can be consumed once. With bounded local probes and a comparison-sort fallback for the remainder, a design budget is linear binning plus at most order `N log N` sorting. An uncapped expanding-cell nearest search can still be quadratic on clumps or empty regions. Describe the result as approximate proximity with exact lineage, quotas and uniqueness. If exact global closest-pair order is part of the look, this cheaper algorithm changes the promise. Include the crossed ferries and a dense clump opposite a thin wing in visual acceptance.

Slots and adjacency can be prepared ahead. Exact nearest **live** donors cannot be prepared ahead of a click. A once-per-change job still stalls if it consumes a frame, and ten clicks per second make “once” expensive. Keep the spatial working set with the current positions, reuse its buffers and publish a full assignment atomically. If a background job misses the step deadline, coalesce superseded requests and keep the old world running. Timestamp the commit, take current poses for visual continuity, and disclose any use of older positions for approximate matching. A partially applied plan can break B.12. **Guess.** A bounded assignment may fit a phone frame for these fixtures. There is no device measurement from which to claim a count or stall-free clicks.

### What runs every step

| Work | Cost and placement proposed for the prototype |
|---|---|
| Traits, lifetime, fields | Ease shared settings per thing and field. Apply position-dependent forces, phase, appearance and integration per live particle, including retirees. With `F` applicable fields this is order `N × F` in the unrestricted case. Region masks or bins can reduce the typical number visited. Start with contiguous arrays on the processor and draw on the graphics card. |
| Bones and hold | Evaluate each moving bone pose once in parent order. A point stores its bone and local coordinate, so evaluating its target and damped approach takes constant work per attached particle. Searching all bones every tick would multiply the cost for no benefit. Wind-driven sway, flap and swell need defined frequency, amplitude and phase. |
| Blockers and running paths | A formula eliminates a fluid solve. Trying every path segment and every blocker for each particle still costs order `N × (S + B)` for `S` segments and `B` blockers. Use the path coordinate or segment bins and local blocker candidates. Include moving blockers in the update cost. Specify what happens at zero clearance and at an exact blocker centre. A test should measure particles passing through the rock and whether the open gap carries more flow. |
| Riding | Resolve the one-way dependency graph once per scene, then evaluate one attachment frame per rider per step before its bones. One 300-point boat needs one surface query plus 300 point transforms. It should never search 9,000 sea particles for its surface. |
| Drawing and ownership | Draw all visible points on the GPU. Pixel cost varies with covered area, overlap, fade and glow, even at fixed count. In a CPU simulation account for the per-frame upload. A GPU-resident variant can update many independent particles there, but live matching then belongs there too, or needs a deliberately stale CPU spatial index. Include any readback, synchronization and upload in click latency. |

**One experiment to choose the count.** Run a single repeatable button-page workload on the oldest supported phone in its shipping browser, at a fixed viewport, device pixel ratio, sprite sizes and brightness. Use the same seeded script and count ratios throughout. Hold a running river around blockers with a riding boat and moving bones, switch the water band through fire and smoke with maximum overlap, make the direct valley → lark jump, then interrupt ten changes in one second. Include a fade-heavy hold and hot runs of at least ten minutes per candidate. Sweep, for example, 8k, 12k, 20k and 32k and refine between pass and fail. Exercise both steady rendering and the worst change at each count. If choosing between CPU and GPU simulation, run the same workload and visuals as two variants of this one experiment.

Record presented frame intervals, simulation, assignment, upload and draw times, worst click-to-first-changed-frame, missed frames specifically at clicks, peak memory and behaviour in the last minute. Verify donor uniqueness, count reconciliation and recognizable wing/surface coverage at every setting. **Proposed decision rule** for a 60 Hz target is p95 presented interval within one refresh plus measurement tolerance, p99 within two refreshes, each accepted click visible within two refreshes, and no count or visual failures after warm-up. Record the worst switch separately so a long stall cannot disappear in the percentiles. Report the largest passing count and the first failing count. To publish a default with headroom, verify that a run 20% above that default also passes. The margin is a trial target. A 30 Hz target needs its own agreed budget. There is no single phone count independent of resolution, workload and refresh target.

## Minimum contract for the bare button page

These are prerequisites for two versions of the page to display the same six sequences. No further engine architecture is needed to start the experiment.

| Decide or supply | First observable acceptance check |
|---|---|
| **Complete, loadable fixture data.** Expand page-1's comment into valley data. Supply the boat, rabbit, tree and bird bone hierarchies, local point samples, stable IDs, rest poses and move parameters. Define the two-corner region and source-line formats, shape placement precedence (the examples nest `at` and `size`), path width and the simple ball syntax. Set the initial resting count, seed and a capacity of at least 12,000 for the published runs. Distinguish an explicit empty scene from returning to rest. | Load each fixture into a fresh instance. Report malformed paths, duplicate IDs, invalid counts and cyclic rides at a named location. Skip only the invalid thing and its unsatisfied dependants. A `from` ID absent from the current source is normal on a jump. |
| **One numerical material sheet and step rule.** Give the eight materials defaults for every trait, including drag, gravity response, opacity, renewal rate, source and look curves. Define ease shape, when changes in fields take effect, gravity units and tempo scaling of motion, move phase and life. One frame-width is two position units here. Pick a fixed simulation step and a bounded treatment of long frame gaps. | A `runs: 0.2` particle would travel 0.4 coordinate units per second on a straight path at tempo 1 if fully entrained. Midway through wind → fire, old IDs remain, velocities are continuous and the first births are staggered. Ten identical shows do not reset gust, sway or phase. |
| **A sampler and motion rule for each fixture.** Define inlet/outlet recycling, path capture for zero-hold water, surface sampling for a loose ocean, bone compatibility, minimal sway/flap/swell, and river-to-sea attachment. Use a fixed straight-on view for these fixtures and specify depth size/alpha and the drawing blend. | A dry observer can identify the river, a clear sky above the sea and a boat still moving relative to the water after ten minutes. Flag an impossible source at load. Measure density for the river and whether the boat remains on its moving mount after arrival. |
| **A single show transaction and report.** Adopt quota, split, pin, reverse-lineage, disjoint-place and surplus rules. Expose requested and awarded counts, incoming source counts, reclaimed retirees, wakes, remaining retirees and sleepers. Expose enough per-ID state for the test driver to verify motion, uniqueness and cancelled fades. Provide a canonical seed/phase for `still`. | Valley → ocean wakes 100. Page-1 → page-3 retires 8,400. On an undersized pool E.1 rounds to capacity. Shuffling the split fixture's declaration order changes no lineage totals. At every sampled step the categories partition the pool. |
| **Buttons that can interrupt.** One direct button per scene, available during arrival, plus a test-driver invocation at a fixed half-arrival tick. Use a repeatable run from rest for each trace. Fix what “settled” means for a posed thing and the measurement window for an ongoing one. | Run each supplied sequence, the direct jump, repeats, backwards, the half-arrival interruption and a rapid burst. Compare the per-ID state across the click, the counts after the former fade deadline, and the ten-minute held picture. The timing belongs to the driver. The scenes remain states. |

## Questions only the author can answer

1. When one moon splits, should both children visibly inherit the moon in proportion to their size, or can one be the original while the other gathers entirely from the halo? Which picture should an unqualified pair of `from: moon` declarations request?
2. When the river vanishes under a boat, is its final location part of the destination picture, or is remembering where it last floated part of the story? H.6 and an unconditional C.6 give different answers even after an hour.
3. For water becoming fire, which picture do you want halfway through: one substance changing throughout the band, tongues of fire interleaved with surviving water, or a distinct intermediate such as steam? The same two material names plausibly suggest all three.
4. On losing 8,400 of 9,500 particles in the direct lark jump, should their departure be the main visible event, or should the eye already be on the 600-particle bird? That choice sets the exit envelope and what the visual test should accept.
5. Which phone, viewport and frame-rate target must pass, and how much delay after a click would you accept to preserve a better-looking assignment? Those choices determine the count the experiment can publish.
