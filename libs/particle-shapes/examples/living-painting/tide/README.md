# Undertow

Undertow is a 12-second particle study composed for the 4:3 Breakers illustration. It uses Brushwork's existing stroke painter. Run `node build.mjs /path/to/reference.jpg /path/to/Undertow.html` here after installing workspace dependencies. Open the self-contained page in a WebGL2 browser.

Hold O for the original, B to toggle dots, Space to pause and the arrow keys to step. R resets the controls. Height changes how far the swell rises. Peel changes the forward reach of the lip and foam. Foam changes the amount of whitewater. The delay along the crest is authored in the model.

## How the wave works

The illustration supplies the sky and rock colors and guides the placement of the horizon, beach and main crest. The water is generated from paths. No frame contains the original picture underneath the water. The viewer can separately show the reference for comparison.

Three motions share a clock.

1. **The swell travels.** Let u measure horizontal position in the painting, in pixels from 0 to 960. In [breaker.js](breaker.js), the local delay in seconds is `1.5 (u / 960 − 0.5) + 0.22 sin(0.011 u + 0.8)`. Subtract that delay from the clock. Each part of the crest rises and falls at its own local time. Four overlapping bell curves put most of the height near the middle of the frame.
2. **The paint climbs and spills.** A second coordinate v runs from the foot of the wave to the lip. The main underpainting makes one trip per loop, the smaller face marks make two. Near the lip the paths bend forward and down. Sampling a short way ahead gives each stroke its direction. Foam has its own particles. Their launches vary smoothly along the crest. The vertical arc uses `y = y₀ − vᵧ τ + 59 τ²` in downward screen pixels before the splash and sideways spread. The coefficient is chosen for the composition and timing.
3. **The shore answers.** In [cove.js](cove.js) the wash begins around the fourth second, reaches its high point in three seconds and drains over nine. The sides respond later. The rock footprints steer the marks apart. The next breaker starts rising while the preceding wash is still draining.

The shore response is timed by hand. The model conserves neither mass nor momentum. Use [Shoal](../shoal/README.md) to study particle pressure and overturning in cross section. Here the transferable idea is to control the travel of the disturbance, the paths of the marks and the delayed response separately. Another painting needs its own guides.

## Rockfall

Run `node build.mjs /path/to/reference.jpg /path/to/Rockfall.html --impact`. This version replaces the breaker and disables the cove's timed rock spray. It plays a 12-second cycle in 16 seconds at the default speed. The controls and keys above still work.

Pause during the splash, then drag **Impact** to zero. The incoming particles pass through the four rock footprints. Bring it back to one to see which marks turn around a flank or rise into the air. Use B to inspect those paths as dots. Hold O to compare the composition to the original.

[carry.js](carry.js) gives each of 36,000 particles an identity, a position across the cove, a distance toward shore and a height. Its screen position is `(x, z − h)`. Release times vary along the crest. After release, a swept intersection tests the trajectory against each elliptical rock footprint and checks the water height. Gravity bends the thrown particles back down. Drag slows them on landing. Sampling any time reconstructs the same path, so scrubbing works in both directions.

[whitewater.js](whitewater.js) turns the sampled positions and velocities into dabs, foam and finer spray. The direction and shape of the spray are art directed. Particles do not exert pressure on each other. The surrounding sea and the wash on the beach still have their own rhythms in [cove.js](cove.js).

From the repository root, run `node --test libs/particle-shapes/test/living-{carry,tide}.test.mjs` to check travel, contact, loop continuity and the original study.

## The Breakers

This variant uses the same illustration, stroke painter and rock response as Rockfall. Build the recording with the first two commands after `out=...` in [Shoal](../shoal/README.md), then run the following here with the same shell variable.

```sh
node build.mjs /path/to/Breakers-reference.jpg "$out/Breakers.html" --flume "$out/break.bin"
```

Pause with Space. Drag **View** to move across the cove. Hold O to check the source art and press B to see the dots. Compare the direction of the pale lip with the darker water under it. Height and Peel change the mapping of the recorded paths into the painting. To change pressure, the seabed or the initial wave, regenerate the flume recording.

### From the flume to the painted wave

1. [flume.js](flume.js) selects a surface particle at each of 96 heights at one second into the Shoal recording. It follows those IDs forward and backward for the first 1.4 seconds. The standalone viewer contains just the selected paths. This sampling window and the coordinates assume the documented Shoal preset.
2. Across the wave, neighboring paint particles interpolate between the paths at slightly different times. The crest travels across the frame, moves toward shore and rolls over the foot. The shape of the hollow and the approach to the rocks are art directed. At release, [carry.js](carry.js) continues from the same position and uses the outgoing velocity, gravity, drag and rock intersections.
3. [whitewater.js](whitewater.js) samples the illustration by the particle's starting place along the crest and height on the face. Its color travels with it. Particles draw in depth slices on either side of the rocks. Each rock has its own depth. The camera shifts strokes according to their depth and crops slightly as it moves to keep the edges covered.

This combines a two-dimensional fluid simulation with three-dimensional trajectories and an oblique camera. Neighboring sections do not exert pressure on each other. The offshore water and beach wash still use the cove model. The sky, wave contours and rock positions were fitted to this painting.

Run `node --test libs/particle-shapes/test/living-{flume,carry,tide}.test.mjs` from the repository root. The tests build a small synthetic recording. Check the painted silhouette with the full recording as well.

## Riptide

One incoming swell runs through a 3D fluid simulation all the way to the beach. [basin.cpp](basin.cpp) transfers particle velocities to a staggered grid, applies gravity and solves for pressure. Solid cells and sloping rock surfaces redirect the water. Thin films and loose droplets retain their momentum under gravity and drag and can rejoin denser water. Each particle carries its own foam value.

Run the following from this directory on a little-endian machine. Use a C++17 compiler and the workspace dependencies. Keep the large recordings and standalone viewer files outside Git. Set `art` to the source illustration.

```sh
art=/path/to/Breakers-reference.jpg
out="$(mktemp -d)"
clang++ -std=c++17 -O3 -ffp-contract=off basin.cpp -o "$out/basin"
(
  export DX=.30 SECONDS=4.2 LEDGE=1 ROLL=.6 ORIGIN=5.05 CENTER=-1.6 HEIGHT=3.15 SPEED=1.2 SHEAR=1.25 SKEW=.22 WIDTH=4.1
  ROCKS=1 "$out/basin" "$out/rocks.bin"
  ROCKS=0 "$out/basin" "$out/open.bin"
)
node verify-basin.mjs "$out/rocks.bin" "$out/open.bin"
node build.mjs "$art" "$out/Riptide.html" --ocean "$out/rocks.bin"
node build.mjs "$art" "$out/OpenSea.html" --ocean "$out/open.bin" --no-rocks
echo "$out"
```

The control needs a separate solve. `ROCKS=0` removes the obstacles and fills the displaced volume with water. `--no-rocks` removes the corresponding rock paint and depth tests. [verify-basin.mjs](verify-basin.mjs) checks the initial upstream positions, follows individual particles, and compares the upward spray in the two rock zones. This checks a particular preset. A small swell may fail the splash check even when its trajectory is valid.

[ocean.js](ocean.js) interpolates the recorded positions and uses the projected velocity, exposure and foam to orient and color Brushwork dabs. The cove still supplies the sky, rocks, sand and a stationary sea color underneath. The moving water comes from the recording. Height, wave angle, speed and rock shape require a new solve. Adjust **Foam** and **View** while playing or paused. The comparison videos use Foam 0.75 and View 0. The viewer starts with Foam 1.

The 4.2-second event plays over 12 seconds and holds for replay. The domain has closed walls. Fast run-up can reach the landward wall beyond the crop, so late drainage is approximate. The 0.30 m grid, 12 m/s velocity cap and simplified wetting, spray and contact response are suited to visual experiments. Native and live Studio playback remain outside this study.

From the repository root, run `node --test libs/particle-shapes/test/living-ocean.test.mjs` for the viewer's recording, depth and motion checks.

### Headland

Reuse the Riptide recording with rocks and `LEDGE=1` from above.

```sh
node build.mjs "$art" "$out/Headland.html" --ocean "$out/rocks.bin" --headland
```

Pause before the first impact and move **Angle**. The camera travels around the same wave. **Height** changes the camera elevation. For a controlled comparison use Oil, Foam 0.75, Height 15° and angles −29°, 0° and +30°. The Far point preset also raises the camera to 18°.

[headland.js](headland.js) projects the recorded positions and velocities through a perspective camera. The rock and beach dabs share the water's depth order. Their shapes follow the basin geometry with small painted surface variations. The sea beyond the tank uses separate orbital strokes. The outermost simulated dabs thin out toward that sea. Changing the camera leaves the recorded swell and collisions intact.

From the repository root run `node --test libs/particle-shapes/test/living-headland.test.mjs` for the camera checks.

### Sea studies

Use the Breakers reference and the Riptide recording made with rocks above. This page keeps the picture's original framing. Each interpretation uses a fixed set of guides drawn for this composition. A new illustration would need its own guides.

```sh
node build.mjs "$art" "$out/Sea.html" --studies "$out/rocks.bin"
```

Pause with Space and press **1** through **6** to change paintings at the same instant. Hold **O** to see the illustration. **B** switches between the selected paint and the dots. **Motion** changes the travel of the marks. **Foam** changes how the foam reads. Use the playback speed to slow the whole event. **Repeat** starts the recording again at the end. It has a cut.

| Key | Study | What to watch | Capture edition |
|---|---|---|---|
| 1 | Curls | Groups of strokes climb, turn pale and curl back into blue | 5 |
| 2 | Swell | Broad marks follow the contours in the illustration | 0 |
| 3 | Salt | Chalky clumps separate at the break | 1 |
| 4 | Ribbons | Broken bands of colour travel together | 2 |
| 5 | Still | Small displacements in a quiet field of horizontal marks | 3 |
| 6 | Constellation | Groups of points open out as the water breaks | 4 |

At build time [field.js](field.js) condenses the 3D recording into a 49 × 39 grid at 49 times over 12 seconds. Each sample carries horizontal momentum, lift relative to a local low water level, foam and an energy measure derived from speed. Selected spray paths keep their individual trajectories. The rest of the simulation is reduced to a surface field, so two layers of overturning water can share one sample.

[sea.js](sea.js) combines [studies.js](studies.js) and [curls.js](curls.js). They use that field to influence painted motion. The paths, colour changes, and extra flecks at the lips are artistic decisions. The page draws particles through Brushwork's `strokePainter`. Oil keeps the separate marks visible. Maple also runs the painterly pass. The source picture appears on its own only in Original.

To capture an exact frame, open `Sea.html?capture`, await `window.ready`, then call `window.shoal.render(3, 'Oil', { edition: 5 })`. Run `node --test libs/particle-shapes/test/living-sea-*.test.mjs` from the repository root.

### Current

The Breakers illustration determines the composition. The arrows from the sketch describe the direction of travel inside the water. They do not add shapes to the scene.

```sh
node build.mjs "$art" "$out/Current.html" --current "$out/rocks.bin"
```

[current.js](current.js) samples the illustration into moving dabs and reads the crest from the ivory foam. Longer paths run from the trough up the green face, turn right, lighten and fade inside the lip. A smaller set follows the second breaker. The recording affects the pace. These are authored paths in the plane of this painting, with depth represented by variations in where the marks turn. The study uses guides specific to this picture.

Hold **Original** to check the silhouette and the positions of the rocks. Release to return to the same moment. **Motion** at zero freezes the marks. Use **B** to inspect them as dots. Run `node --test libs/particle-shapes/test/living-current-wave.test.mjs` from the repository root.

### Undercurrent

Use the same reference and recording to study the larger movement of the wave.

```sh
node build.mjs "$art" "$out/Undercurrent.html" --undercurrent "$out/rocks.bin"
```

**Peak** pauses at four seconds. Hold **Original** to compare the composition. After the peak, pause during the spill and set **Break** to zero to see Current at that time. Raise it to one to restore the full movement. **Motion** controls how fast the individual marks travel. Zero holds the peak pose. The playback speed changes the timing of the entire scene. Repeat restarts the event with a cut.

[undercurrent.js](undercurrent.js) separates the lifted face and the falling lip of the painted wave. The lip leans ahead of the face and lands in stages. The exposed sky and distant sea are painted with additional dabs. [foam.js](foam.js) carries broken foam through the rock gaps and adds spray around the impact. The rise, overturn and runout are directed for this illustration. The recorded basin influences stroke speed and supplies some spray trajectories. This is a particle animation of one event, with a fixed viewpoint.

Run `node --test libs/particle-shapes/test/living-undercurrent.test.mjs` from the repository root.

### Suspended

Keep the silhouette of the wave at the moment before it breaks. Use the same illustration and recording as Undercurrent.

```sh
node build.mjs "$art" "$out/Suspended.html" --suspended "$out/rocks.bin"
```

The framing stays fixed. Follow the pale strokes up the green face and watch the foam roll forward in small groups. Hold **Original** to check the shape against the painting. Press **B** to see the particles. **Motion** at zero freezes the painting. Use playback speed to change the tempo.

[current.js](current.js) uses the recording to vary the pace along the wave. Each group travels a whole number of cycles in twelve seconds. The paths and positions of the breaking foam are specific to this painting. [suspended.js](suspended.js) sends the particles directly to Brushwork. Repeat is on by default.

Run `node --test libs/particle-shapes/test/living-suspended.test.mjs` from the repository root.

### Glass, Sound, Lace and Breakers

Each illustration has its own set of flow directions in [guides.js](guides.js). Rebuild the interactive studies with the matching reference JPEGs in `$artdir`. These pages need no basin recording. Give the new Breakers study its own filename to preserve the earlier flume study.

```sh
for name in Glass Sound Lace
do
  node build.mjs "$artdir/$name-reference.jpg" "$out/$name.html" --surf "$name"
done
node build.mjs "$artdir/Breakers-reference.jpg" "$out/Breakers-Flow.html" --surf Breakers
```

[surf.js](surf.js) samples the illustration to give each mark a home color and position. The marks travel in local groups. Each mark has a depth that can change during its lifetime. Draw order follows stable depth slices based on the home positions. The changing depth affects projection, size and color. This is a fixed view with art-directed motion. The guides assume these particular compositions.

The reference image supplies color samples and appears directly only in Original. [tide.js](tide.js) converts moving marks to paths. [viewer.js](viewer.js) sends them to Brushwork's `strokePainter`. Oil draws the strokes with paper texture and relief. Maple uses the same paths with the additional multipass painterly treatment. Dots shows the particles without stroke length. The viewer clears frame history for repeatable scrubbing.

Use **Depth** to compare the flat and raised versions. **Motion** controls travel, **Foam** controls the whitewater, and playback speed changes the tempo. Hold **Original** to see the reference. Press **B** to toggle between strokes and dots.

Run `node --test libs/particle-shapes/test/living-surf.test.mjs` from the repository root.

## Directional studies

These four experiments reuse the surf painter and its seeded marks. Each pairs a specific 4∶3 reference with a hand-authored guide in 960 × 720 coordinates. The names select compositions. A different painting needs its own guide.

```sh
for name in Ember Gust Falls Veil
do
  node build.mjs "$artdir/$name-reference.jpg" "$out/$name.html" --direction "$name"
done
```

In [direction.js](direction.js), traveling marks advance along short straight or curved paths. A bend turns the brush tangent as the particle travels. A rooted stroke pivots at its lower end. Groups can share a timing offset, so a gust can cross the painting even while the stems stay in their patch.

Pause and slide **Stroke** from 0 to 1.6. This changes the length of the marks at the current pose. Resume and adjust **Motion** to compare the travel with the silhouette. **Depth** changes the projection and color of the paint. The camera stays still throughout the 12-second loop.

With Oil selected, **Paint relief** adjusts the engine's [impasto pass](../../../src/impasto.js). It lights the height of the brush marks and the grain of the paper. At zero the renderer bypasses that pass. Bristle texture and the colors sampled from the reference remain. Veil opens at zero and the other compositions at 0.3. The Maple look uses its own multipass treatment.

The second study of each movement keeps timing and mark identity independent of that lighting.

- [Falls](direction-cool.js) uses the moving particle's height to shorten its stroke as it enters the foam. Separate clusters of fine particles rise and disperse near the impact.
- [Veil](aurora.js) samples a spring chain driven by traveling pulses. Each fiber follows a point on the same curve as the luminous edge. The solver records a settled loop so scrubbing and playback agree.
- [Gust](wheat.js) calculates the response of two damped joints to short gusts at each stalk. Several marks share a head. The foreground straws follow their own roots and bend in segments. The underlying field retains small local motion.

These dynamics live in the example's composition guides. They feed ordinary Brushwork paths to the shared painter.

Run `node --test libs/particle-shapes/test/living-direction.test.mjs` from the repository root.
