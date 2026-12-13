# living-painting

Example offline WebGL2 viewer for a layered `.dotproj/assets/book.json` exported by the Dotwork
server. `interpret.js` turns the book (plus optional direction JSON) into a 12 s scene and
`viewer.js` paints it with the Brushwork stroke painter (`oil painting`, `accumulate: 0`).

The motion, depth and palette come from scene rules and palette choices authored for the hillside
painting in `interpret.js`. The demo does not infer them from the book.

```sh
pnpm install   # esbuild 0.28.2 is a devDependency of @dotwork/particle-shapes
node libs/particle-shapes/examples/living-painting/build.mjs path/to/book.json out/painting.html [direction.json]
```

Output is one self-contained HTML file with book, direction and code inlined and no network use.

## Three interactive studies

Build these from the same local art directory as the Field Book. The second command
reads the embedded scene data and packages three illustrations with the WebGL2 painter.

```sh
node libs/particle-shapes/examples/living-painting/build-picture-book.mjs sources Field-Book.html
node libs/particle-shapes/examples/living-painting/encounters/build.mjs Field-Book.html Three.html
node --test libs/particle-shapes/test/living-encounters.test.mjs
```

Open `Three.html` offline. Each scene plays a sample gesture once. Drag across the lake,
sweep through the flock, or brush the maple crown. Use Restart to repeat the first
gesture. Switch among Maple brush, Dots and Gouache Studio during the response.
The camera stays fixed so it's easy to see which marks move.

The scene links use `?scene=lake`, `?scene=birds` and `?scene=leaves`.
For repeatable captures add `&capture`, await `window.ready` and call
`window.study.render(seconds)`. The viewer uses the existing field and stroke painter.
The response to a gesture lives in the example, with no new shader or Studio schema.

## Cloud layer

Use the Field Book build command below with `Cloud-Lab.html` as the output name to open
on Cloud Country with a still camera. Choose Clouds · Air for the simulated cloud,
Drift for even travel at the same speed, or Solo to see only the cloud paint.
The simulation keeps running in Drift. Pause to compare the same instant.

Only scenes with `clouds.physics` run the [moist air model](moist-air.js).
The example uses `{"heat": 1.42, "pace": 18, "strength": 1}` for Cloud Country.
Heat scales the thermal sources, pace gives simulated seconds per playback second,
and strength controls how strongly the dabs follow the air. The bank's drift speed
is independent. See [motion and paint](../../../../docs/brushwork-motion-and-paint.md)
for the physical assumptions and Studio boundary.

## Passing breeze

Build the Field Book with the local art directory from the source archive. The builder uses
ffmpeg. The resulting file plays offline.

```sh
node libs/particle-shapes/examples/living-painting/build-picture-book.mjs sources Passing-Breeze.html
node libs/particle-shapes/examples/living-painting/audit-picture-book.mjs Passing-Breeze.html > motion-report.json
node --test libs/particle-shapes/test/living-*.test.mjs
```

The optional audit samples the particle engine with the camera still. It reads the embedded scene data and decodes the illustrations with ffmpeg. It does not run the embedded script. Check failures return a nonzero exit code. Read `review` even on a successful run. A scene can pass the basic paint and depth checks while lacking guides for its subject. The audit cannot tell whether a supplied outline matches the drawing. See [first render plan](../../../../docs/brushwork-first-render.md) for a comparison with guides removed.

The example reads the following optional guides in `sources/scenes.json`. Use page coordinates (960 × 720, y down) except for depth planes and cloud skylines (320 × 240).

| Subject | Guide | Motion |
| --- | --- | --- |
| Building | `anchors` polygons, depth role 24 | Pigment movement with a fixed silhouette |
| Bird | `gull` body, wing, shoulder, elbow, wrist, tip and optional sea | Hinged flight with a separate water boundary |
| Tree and cloth | `boughs` root-to-tip segments with widths, `mantle` polygons, pin and hem | Branch flex, traveling folds and uncovered paint |
| Floating leaf | `pond` leaf and stem polygons, center, squash and speed | Contacts come from the leaf marks. Wave slopes affect the gold |
| Rainbow | `rainbow` yellow arc, ridge and width | Moving mist changes light within the arc |
| Glade | `lanterns` lights as [x, y, radius, z], ground and band count | Moving lights pass between rooted layers. Lower z is closer |
| Lake at night | `lake` outline, `skyline` and `moon` circle | Reflections stay on the lake. Star clusters come from the sky |
| Galaxy | `disc` center, tilt, squash, spin and outer radius | Turn in the disc plane. Negative radians per second turn counterclockwise |

Open Passing-Breeze.html or add `?breeze` to the gallery URL for a fixed camera and September
Wheat. Choose Calm, Gentle or Brisk. G replays from the start at normal speed with a still camera.
B toggles dots. Calm retains cloud drift, water travel and the small movement of individual dabs.

The scene opts in with `"breeze": {"crossing": 6, "period": 13, "strength": 1}`.
The breeze gives each point a time of arrival. Each subject samples that same passing gust
with its own delay and range of motion. The renderer gets ordinary particle paths. The breeze
adds no image layer. Drawn gestures still contribute separately.

- In a grass scene, `grassEdge` bounds the foreground. Optional `stems` rows contain root,
  joint and tip coordinates as six numbers in 960 × 720 space. Dabs bind to nearby segments
  once. Each tip follows its joint. `breeze.chaff` caps the number of loose gold dabs.
- Crown guides describe ellipses in the same space. Water follows the existing bank guides.
  A gust can advance a stroke along the channel. The channel still sets direction.
- The boat uses a `sailboat.pivot` point at the waterline, `rigid` polygons for the hull and
  spars, and `cloth` polygons for sails, all in 960 × 720 space. The hull and cloth use
  depth roles 15 and 16. The pivot follows the swell. The rest of the hull leans with the wind.
  `fillClouds` borrows nearby cloud paint for the parts of the sky hidden behind the sails.
- Cloud ridges and depth planes use 320 × 240 coordinates. The full cloud travels even when
  the camera is still. Watch for gaps both near the foreground and further downwind.

These guides are authored in the local scenes.json. Automatic extraction and the native players
are outside this example. See the [Field Book review](../../../../docs/brushwork-field-book.md).

## Involution

Build the standalone folding sphere from the repository root.

```sh
node libs/particle-shapes/examples/living-painting/build-fold.mjs out/Involution.html
node --test libs/particle-shapes/test/living-{fold-sphere,particle-response}.test.mjs
```

Tap the near surface to stir the paint. Drag to turn the sphere. Space pauses,
D switches to dots, H hides the controls and R clears the pushes and resets time.
Start with Chaos at zero to see the regular fold. Raise it to introduce eddies.

The fold is an authored flow. A point follows a loop with cylindrical radius
`(1 + cos q) / 2` and axial height `0.75 sin q`. At π it passes through the
origin. A shared sampled Lorenz trajectory perturbs the path of each filament.
The table wraps with a crossfade. The viewer starts at half speed.

The physical response is separate. `fold-sphere.js` locates the touched surface
in three dimensions and gives impulses to nearby particle IDs. Its `response`
options set reach, strength, mass, stiffness and damping. `particle-response.js`
solves the displacement from each moving path after an impulse, independent of
the view or renderer. By default it retains the eight latest successful pushes.
Each particle's stroke follows its displaced path. Depth sorting can change
the row of a particle without changing its ID.

This is a JS example that feeds the existing Brushwork stroke painter. The
shared form flows in `src/flows.js` have matching CPU and shader paths.
Promoting the experiment to a form flow would require the same parity and
a way to replay the impulse history.

## Paint studies

`paint-studies.js` holds four multipass painterly looks over `oil painting`, mixing colour with
real Kubelka-Munk pigment passes (`pigmentMix`): `fine`, `flowing`, `impasto` and `living`. Only
`living` is progressive (`accumulate: 1`, history kept, stale strokes refreshed); the other three
repaint every frame (`accumulate: 0`) with the painterly pass's temporal blend of the previous frame.

- `?look=<study>` picks one in the hillside (`viewer.js`), galaxy and story-study pages.
- `PAINT_LOOK=<study>` (env, optional) sets the generated page's default for `build.mjs` and
  `build-galaxy.mjs`; a valid `?look` still wins. Unset keeps the oil (hillside) / `drift` (galaxy)
  defaults. An unknown value fails the build and lists the choices.

```sh
PAINT_LOOK=living node libs/particle-shapes/examples/living-painting/build.mjs path/to/book.json out/hillside.html
PAINT_LOOK=impasto node libs/particle-shapes/examples/living-painting/build-galaxy.mjs /absolute/galaxy.html
node libs/particle-shapes/examples/living-painting/build-story-study.mjs boat out/boat.html
node libs/particle-shapes/examples/living-painting/build-story-study.mjs maple out/maple.html ORIGINAL_EXAMPLES_DIR living
```

`build-story-study.mjs boat|maple OUTPUT_HTML [ORIGINAL_EXAMPLES_DIR] [DEFAULT_LOOK]` plays
scene 1 of an original story (maple needs `ORIGINAL_EXAMPLES_DIR`). Keys `1`-`4` switch study,
Space pauses; `?capture` (and `?capture&continuous`) work as in [Capture](#capture). Maple's
manifest `kept` names must be plain JS identifiers; they are bound directly after the original
painting scripts (no eval).

## Controls

| Input | Effect |
|---|---|
| click | replay from 0 (also resumes if paused) |
| Space | pause / resume |
| `1` / `2` | source palette (mix 0) / interpreted palette (mix 1) |
| `T` / `C` / `L` / `A` | solo tree / character / landscape (everything else) / all |
| `P` | camera moving / still |
| `F` | fireflies on / off (full scene only) |
| `W` | Waves / Breeze |
| `E` | currents on / off (see [Currents](#currents) for drawing) |

Query: `?mix=0..1` (default 1), `?scale=N`, `?wind=N` (each overrides the direction JSON only when
present), `?solo=t|c|l|a` (default `a`), `?camera=0` (camera still), `?fireflies=0` (no fireflies),
`?waves=0` (Breeze), `?currents=0` (no currents).

`window.study` offers `render(seconds)`, `seek(seconds)`, `setMix(m)`, `setSolo(key)`,
`setCamera(on)`, `setFireflies(on)`, `setWaves(on)`, `setCurrents(on)` and `setStrokes(strokes)`,
with `duration`, `mix`, `solo`, `camera`, `fireflies`, `waves`, `currents` and `strokes` as
read-only state.

Solo re-runs `interpret()` on a copy of the book holding only that group's manifest layers, so
timing matches the full painting. Layers group by `role` (`tree`/`foliage`/`trunk`,
`character`/`subject`) and fall back to words in the layer id or label. A group with no layers
is ignored with a console warning.

## Capture

- `?capture` freezes playback. Each `study.render(t)` paints an isolated still from a fresh
  painter.
- `?capture&continuous` is for sequential frames. Call `study.render(t)` with increasing,
  unwrapped time (it may run past 12 s or start below 0). The painter keeps its brush history
  across frames and across the loop point. A jump over 0.12 s, a backward step or `study.seek(t)`
  resets that history.
- For a seamless exported loop, warm up first. At export rate `fps`, render about 45 frames from
  `-45/fps` up to `-1/fps`, then export frames from 0.

## Motion

All motion repeats exactly every 12 s (every 60 s with [currents](#currents)) and any moment can
be asked for in any order.

- **Sky and clouds.** A few small swirls over the open sky set each stroke's angle and the short
  curved path its particle travels once per loop (about 35 px for sky, 22 px for clouds, at 960
  px wide). Each particle fades out fully before returning to its start, so the reset is unseen.
- **Grass.** Each blade has two linked segments and a fixed root. `grass.js` bakes a 16 x 5
  grid of lightly coupled, damped spring responses across the meadow, and each blade samples
  and interpolates that grid by its x, y position. Neighbouring grid cells pass on some motion,
  so a gust travels across the meadow. Blades only bend and whip, and stay planted at the root.
- **Trees and figure.** One hand-timed gust crosses right to left over a gentle breeze. Trunk
  and inner crown stay still, and flex grows toward the branch tips. The engine's `curl` flow
  (`src/flows.js`) adds a light rustle to the leaf clusters. The legs stay planted.
- **Cape paint.** Subtle, staggered strokes of paint flow from the collar down the cape's folds
  and drift off its edge.
- **Loose leaves.** One gold leaf per leaf cluster lets go as the gust reaches it and drifts
  slowly down through the breeze and curl eddies, passing behind the traveler. Some fade while
  still in flight. The rest settle on the grass and fade before 11.7 s. With `wind: 0` no leaves
  fall.
- **Fireflies.** At dusk (`mix` above 0) a few small spheres of light drift at different depths
  through the full scene (`fireflies.js`). Solo views leave them out.

## Waves

Waves mode makes the motion roll through the whole painting. The viewer turns it on by default,
and `?waves=0` brings back the Breeze motion described above. Called directly,
`interpret(book, { waves: true })` opts in; without the flag (or with `waves: false`) you get the
Breeze. It is still a seamless 12 s loop.

- **Trees.** Every leaf moves, the inner ones too. Trunk and branches stay fixed.
- **Cloak.** The cloth itself ripples. Its outer edge swings much further than in the Breeze
  while the collar stays anchored. It is continuous across the loop point.
- **Clouds.** Each cloud cluster drifts as one, on top of its strokes' own swirls.
- **Meadow.** Roots stay planted and every blade bends. A wave of light runs across the blades.
- **Mid ground.** Green treetops above the roofs sway. Roofs, stone and light paths stay still.

`test/living-rolling.test.mjs` checks these on a synthetic book.

## Currents

Currents mode is on by default in the viewer; `?currents=0` (or `E`) brings back the prior mode,
and `W` still switches Waves / Breeze underneath. Called directly, `interpret(book, { currents:
true })` opts in (the raw default is off, and every other mode is unchanged). The scene then runs
60 s (`duration: 60`): sky and clouds start at rest and `currents.js` moves them, the cloak drops
its own waving and flick rows, and the trees, grass, cottage, lights, leaves and the camera's 12 s
parallax carry on as before.

**Draw a current.** Drag a finger, pen or mouse across the painting. A fine warm line with an
arrowhead follows the stroke and fades after release. A stroke that comes back near its start
around some area (either direction) is a loop: *circle to swirl*. Each stroke rebuilds the scene
with `direction.strokes` (`gestures.js`), turns currents on, and survives solo and mode
switches. Up to 8 strokes are kept (oldest dropped), each resampled to at most 96 points. A plain
click or tap still replays.

| Input | Effect |
|---|---|
| drag | draw a current (a closed circle swirls) |
| `G` / paths button | show / hide the drawn paths as faint guides |
| `Z` / undo button | remove the last stroke |
| `X` / clear button | remove every stroke |
| Space / pause button | pause / resume |
| download button | save `{ "strokes": [...] }` as JSON |
| `E` | currents on / off |

The saved JSON is a valid direction file: pass it to `build.mjs` as `direction.json` to start
with those currents. Strokes are `{ points: [[x, y], ...], loop }`, with `x, y` from 0 to 1
measured from the canvas's top-left corner. Under `?capture` there is no drawing UI, but
`window.study` still has `setStrokes(strokes)`, `setCurrents(on)`, and read-only `strokes` and
`currents`.

## Depth and camera

Every mark has a fixed depth. `camera.js` sorts marks far to near once per scene and paints them
in that order, so nothing pops in front of anything else. Its slow drift is orthographic
parallax, with near layers sliding a few pixels more than far ones. `P` or `?camera=0` holds it
still and keeps the depth order.

## Galaxy (Tidal)

A separate standalone page, "Tidal · Brushwork". `galaxy-viewer.js` paints the scene from
`galaxy.js` (24 s loop, already projected, no camera.js) with the stroke painter.

```sh
node libs/particle-shapes/examples/living-painting/build-galaxy.mjs /absolute/out.html
```

The build reads `../finding-light/the-gull.json` and inlines only
`entities.galaxy.forms.galaxy_galaxy.arrows`. The output is one offline HTML file with a
960 x 720 canvas, scaled to fit the window; the page background follows the look's ground.

- Looks (keys `1`..`7`, then `8` / `9` / `0` / `-` = paint studies `fine` / `flowing` / `impasto` /
  `living`; Left / Right cycle all twelve including `filament`; `?look=name`; no query is `PAINT_LOOK` if built with
  it, else `drift`). Every look keeps distinct particles over a deep ink night; `?size=N` scales
  `wideBy`. Looks 3-7 also set `trail: 0, accumulate: 0, twinkle: 0` so nothing carries between
  frames and the loop is exact. The studies are worn whole (their own `accumulate`, so only
  `living` keeps history) over `drift`'s scene (`STUDY_SCENE`: flecks, trailScale 3.6).

  | key | look | base | character | ground | trailScale |
  |---|---|---|---|---|---|
  | 1 | `brushed` | brushed | the original bristled marks | 8,14,26 | 1 |
  | 2 | `oil` | oil painting | the original oil (`oil painting` also selects it) | 8,14,26 | 1 |
  | 3 | `pollen` | fine gouache (`mark: 'brush'`) | broken pointillist clusters, short dabs | 7,12,19 | .21 |
  | 4 | `tide` | brushed | fine long silk lines along the curved currents, bright dabs among them | 4,13,26 | 4.3 |
  | 5 | `orchard` | impasto | chunky dry impasto, vermilion / apricot and jade clusters | 12,15,21 | 1.54 |
  | 6 | `moon` | fine gouache | icy silver grain and cool blue glitter, moonlit tone on ink plum | 10,7,24 | .83 |
  | 7 | `drift` | brushed | scattered pollen dots among tide's longer brushed currents (`flecks`) | 7,12,20 | 3.6 |

  `orchard` recolours through `painter.setRoleRemaps` (0..1 RGB pairs): blue `#2f5fd0` -> viridian
  `#087774`, cyan `#5ccfe0` -> jade `#5ecda3`, ice `#a4e4e6` -> mint `#a8e4bd`, gold `#d2a44a` ->
  vermilion `#ef4824`, amber `#e59c44` -> coral `#ff7751`, cream `#f1e3bf` -> apricot `#ffc080`,
  ivory `#fbe8c8` -> warm ivory `#ffe4aa`. Every other look clears the remaps. Changing look wears
  the style on the same painter, clears its history, and rebuilds the scene with the look's
  `trailScale`, keeping the playhead, tilt, camera and drawn strokes.
- Trail length: `galaxy(arrows, { trailScale })` (finite, clamped to [0.05, 6], default 1) changes
  only how long the trails are in space. Heads, timing, velocities, colours, visibility, depth,
  sizes, densities, camera and the RNG stream are unchanged. Arm tails (`m.tl`, along the real
  drawn line) scale by it. Orbital core arcs scale `dth` by it, capped at 0.52 rad. Above 1, a
  stable 40% of marks (`id % 5 < 2`) use 0.32x the scale instead, so short particles stay among the
  long strokes. No blur or post-processing is involved. `galaxy(arrows, { flecks: true })` (default
  false; the viewer passes it for `drift`) instead picks by `id % 10`: 0-5 take 0.16x the original
  length, 6-7 take 0.8x, 8-9 take the full `trailScale`.
- Tilt: by default the viewer lays the disc on a fixed plane inclined 64° (`galaxy(arrows, { tilt })`,
  degrees clamped to [0, 80]), so the spiral recedes in space. It is the same animation: marks,
  colours, seeds, orbits and the 24 s loop are unchanged. The main disc is flat, rolled -0.22 rad
  (up to the right) and centred at (486, 336). It uses mild perspective: the lower half is nearer,
  and x, y and mark size scale by `1 / (1 + 0.34 d)`. Stars and the sister are unchanged. With
  tilt, the camera is still unless `P` turns on the slight truck/rock. `?tilt=0..80` sets it;
  `?tilt=original` restores the original rocking view (camera moving). Up / Down change tilt by
  4° (up = steeper) and keep the playhead.
- `P` rebuilds the scene with the galaxy's camera moving or still. Space pauses.
- Drawing works as in [Currents](#currents): strokes go through `gestureField` (`period: 24`), which
  is rebuilt only when the strokes change and applied only while strokes exist. Galaxy marks set
  `gestureAnchor: 2`, so each is sampled, shifted and turned about its head, not its midpoint.
- `?capture` turns off autoplay and all UI. `window.study.render(seconds)` paints continuously
  like `?capture&continuous` above: a backward step or a jump over 0.12 s is a cut. Also
  `study.setLook(name)`, `study.setCamera(on)`, `study.setStrokes(strokes)`,
  `study.setTilt(degrees | 'original')`, plus read-only `duration`, `look`, `looks`, `trailScale`,
  `camera`, `tilt` (null when original) and `strokes`. `study.setLook` takes a name or a key `'1'`..`'9'`, `'0'`, `'-'`
  (an unknown name falls back to `drift`).

### Tidal in Filament

```sh
PAINT_LOOK=filament node libs/particle-shapes/examples/living-painting/build-galaxy.mjs /absolute/Tidal.html
```

The Filament build and pages opened with `?look=filament` start with the camera
locked at 60° and play at half speed. A full loop takes 48 seconds. Use the
strip above the painting to adjust tilt, playback speed and vibration.
Draw on the painting to add a current. Press H to hide or show the controls.
**Hold orbit** lets the strokes flex in place while the current stands still.
Space pauses both. Compare other looks on the same current.

The original two arm guides from The Gull determine where the paint travels.
With `gravity: true`, a table along each arm converts elapsed time into distance.
The speed multiplier increases toward the center and stays between 0.7 and 1.5.
This is a guided current inspired by a softened central potential. There is no
pairwise gravity. The tilted disk uses each mark's height for perspective.

Gesture forces act on three samples first. The [Filament brush](bend/README.md)
then interpolates seven samples with the same endpoints. Each mark's key picks
whole cycles of vibration per loop. A point without a trail remains a dot.
No image generation or layers peeled from a bitmap are needed for this scene.

In capture mode, `study.render(t)` takes scene seconds from 0 to 24.
`study.setHold(3)` fixes the underlying pose at three seconds.
Vary `t` to see the filaments flex, set `study.setVibration(0)` to check
that the pose holds, and call `study.setHold(null)` to release the orbit.
`study.setSpeed(value)` affects autoplay only.

## Scope

- A WebGL2 example only. Books without a `layeredManifest` are unsupported.
- Other subjects need their own role mappings in `interpret.js`. Motion comes only from those
  mappings and the optional direction JSON.
- The canvas is 960 px wide (height from the book's `width`/`height`, default 720) and CSS-scaled
  to the viewport. Changing mix, solo or fireflies re-runs `interpret()`.
