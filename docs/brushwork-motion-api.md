# Brushwork motion API

See the [architecture and consolidation plan](brushwork-architecture.md) for the migration sequence and the checks each playback path must pass.

`@dotwork/particle-shapes` exports these helpers from its public entry, `src/index.js`. A scene supplies the behavior of its paint. Brushwork can then carry that paint between scenes with different rules.

## Scope

The helpers exported by `@dotwork/particle-shapes` are JavaScript APIs that a host calls from its own frame loop. They add no declarative `.dotwork` or `.pc` bindings, and there is no native Swift or Compose parity.

Authored stroke poses and their dab drift also have a [Rust port](#authored-strokes-in-the-rust-engine). Scene logic remains in JavaScript.

## Where a new idea belongs

| Responsibility | Owner |
|---|---|
| Loading images, capturing input, choosing controls, starting the clock and displaying the result | The host |
| Deciding what each mark represents and writing its movement, interactions, color and depth | The authored scene |
| Assigning paint, ordering modifiers and enforcing final pose constraints | [bindParticleBehaviors](../libs/particle-shapes/src/motion/behaviors.js) |
| Keeping the outgoing and incoming scenes alive, measuring velocity, routing wind, ordering depth and finishing strokes | [createBrushworkPlayback](../libs/particle-shapes/src/motion/playback.js) |
| Choosing a brush treatment, tracking painter history and issuing draw calls | The host using [filters](../libs/particle-shapes/src/filters.js) and `strokePainter` |

For a new subject, start with a scene. For example, a seed pod can release one seed when a gust reaches it. The pod and the seed may read the same gust and release time. The pod stays anchored while the seed travels. That choice belongs to the scene. The engine needs no list of botanical objects.

Recipes are trusted modules supplied by the caller. This API does not evaluate generated source text, load arbitrary modules from artwork, or sandbox untrusted code.

## Composing behavior

Bind once with `bindParticleBehaviors(count, entries, options)`. A named entry supplies a part with a mark mask, a `begin(time, environment)` method and a `pose(index, mark)` method. The mark and environment are the author's own types. One part can publish a signal in `begin` for later parts to use. Prepare shared inputs before posing any rows so a reaction does not depend on drawing order.

1. The first eligible owner wins. Use `ownerName(index)` to inspect the assignment. An unowned mark stays with its original recipe.
2. At each frame call `begin` once. For each mark, start from a fresh pose and call `pose`. Modifiers can act on multiple owners. Constraints run last, so a gust may bend a blade while a pin restores its root.
3. Convert the pose into the scene's stroke coordinates. Final paint drift is a separate visual operation. Set `life` to zero when checking exact anchors.

The [field example](../libs/particle-shapes/examples/living-painting/picture-field.js) accepts additional author-supplied behaviors, modifiers and constraints alongside its own. [The integration tests](../libs/particle-shapes/test/particle-behaviors.test.mjs) show how to give new movement to selected marks without changing the engine.

## Playing authored scenes

A [BrushworkScene](../libs/particle-shapes/src/motion/playback.d.ts) supplies a ground color, a stroke look and `frame(seconds, settings)`. Optional `rate` and `clock` methods let a scene run at a different speed or loop. Its [StrokeFrame](../libs/particle-shapes/src/motion/transition.d.ts) holds the path and paint for each row. Use persistent keys for drift and stable row order for trails. If a depth sort moves rows, supply dense persistent `ids` so the engine can restore the correspondence. Keep faded rows with zero visibility.

Create one playback per canvas. Call `show(scene, settings)` on navigation. A cut returns a moment to paint immediately. A turn starts from the last displayed frame and returns null. Call `step(elapsedSeconds, settings)` on subsequent frames, supplying elapsed time since the last frame. Playback caps a step at 100 ms. Paint the returned frame before stepping again because its buffers are reused. The host clears painter history at cuts and supplies the moment's `look`, `seconds` and `frame` to the painter.

Use `poseOf` to identify settings that change row membership, such as hidden layers. Use `lookOf` for a different brush treatment. The default wind is `starry`. Other modes are `vortices`, `tide`, `trade`, `gather` and `still`. A fresh turn draws one seed, unless the host supplies `chance`. The mode and seed survive a rebuild of that turn. [Playback](../libs/particle-shapes/test/brushwork-playback.test.mjs) and [wind](../libs/particle-shapes/test/brushwork-wind.test.mjs) have renderer-independent examples and tests.

## Accelerating turns on the web

Pass the painter's wind to playback to opt in. Omit it to stay on the CPU.

```js
const playback = createBrushworkPlayback({ wind: painter.wind })
```

Here `painter` is an existing `strokePainter`. Use one playback per painter. `painter.dispose()` releases its resources.

WebGL2 transform feedback handles overlap. The CPU poses live scenes and handles trails, depth and finishing. GPU results are read synchronously. Refusal or failure falls back to the CPU. Expect small precision differences during turns. Landings sample the scene directly.

The [comparison page](../libs/particle-shapes/checks/card-wind-test.html) covers all modes, redirects, pauses and CPU output.

## createFloatingGroup

A floating group moves bodies about their resting places. The bodies may gather in small clusters and may be joined by a thread. It computes positions and paints nothing.

```js
import { createFloatingGroup } from '@dotwork/particle-shapes'

const group = createFloatingGroup({
  actors: [
    { id: 'a', x: -20, y: 0, z: 0, radius: 12 },
    { id: 'b', x: 20, y: 0, z: 10, radius: 12 },
    { id: 'c', x: 0, y: 150, z: 40, radius: 16 },
  ],
  thread: { follows: ['a', 'b', 'c'], tension: 1 },
  clusters: true,
  period: 144,
})

const camera = { cx: 480, cy: 360, focal: 1150 }

function update(seconds) {
  const frame = group.at(seconds)

  return group.ids.map((id, i) => {
    const scale = camera.focal / (camera.focal + frame.z[i])
    return {
      id,
      x: camera.cx + frame.x[i] * scale,
      y: camera.cy + frame.y[i] * scale,
      scale,
    }
  })
}
```

### Options

| Option | Default | Meaning |
|---|---|---|
| `actors` | required | Bodies with a unique `id`, finite `x`, `y`, `z` and a positive `radius` |
| `thread` | none | `follows` lists actor ids once each, in order. `tension` is from 0 to 4 |
| `repulsion` | 1 | Force multiplier from 0 to 4 |
| `clusters` | `false` | Turns on gatherings and ripples |
| `period` | 144 | Seconds in one loop of playback |
| `seed` | `0xca4e5` | Varies the floating and the thread |
| `clusterSeed` | `0xc1a573` | Varies the gathering and ripple schedule |
| `camera` | 960 × 720 view | `cx`, `cy`, `focal`, `width`, `height` |

Invalid options throw a `TypeError`.

### Coordinates

Actor `x` and `y` are world units measured from the optical centre, with `y` pointing down. At `z = 0` one unit is one unit of the camera view. A larger `z` is farther away. A point projects to the view with `scale = focal / (focal + z)`, `screenX = cx + x * scale` and `screenY = cy + y * scale`.

This is a different space from the painter's page units used by `createDabDrift`. A host that draws group positions with brush marks must convert between them.

### The returned frame

`at(seconds, gather = 1)` returns the same object as `group.frame` on every call and writes over its arrays. Copy any values you need to keep.

- `frame.x`, `frame.y`, `frame.z` are in the order of `actors`
- `frame.thread` holds the thread samples, and `anchorSamples` gives the sample at each followed actor
- `frame.waves` holds ripple slots with `x`, `y`, `z`, `radius` and `alpha` in world units. A slot with zero `alpha` is idle

A `gather` of 0 turns off gatherings and ripples for that call. Values above 1.1 pull no harder than 1.1.

### Scheduled ripples

Gatherings and ripples are scheduled when the group is built, from the layout and the seeds. Nothing triggers them at run time. The same options and time give the same result, so you can pause, seek backwards or loop.

Only nearby actors can gather. A candidate pair needs a projected resting distance of 25 to 55 and a depth difference of at most 45. A sparse layout can have `clusters: true` and no ripples at all.

### Scaling constraints

- Build a group once and reuse it. Construction simulates and stores the whole loop, so do not build one per frame
- Setup compares actors in pairs, and clustering also considers triples. Cost rises much faster than the actor count, so measure with your real layout
- A thread is resampled on every call, at several thousand samples for a route of two or more actors
- `period` changes playback speed. A short period makes all motion and ripples faster

## createDabDrift

Dab drift gives each painted mark a gentle movement. It shifts every point of a mark together, so the shape of the mark is unchanged.

```js
import { createDabDrift } from '@dotwork/particle-shapes'

const drift = createDabDrift({ period: 36, seed: 7, gain: 1 })

const source = {
  n: 2,
  path: new Float32Array([
    -0.2, 0, -0.18, 0.01, -0.16, 0.02,
    0.1, 0, 0.12, 0, 0.14, 0,
  ]),
  now: { size: new Float32Array([1.5, 2]) },
}

function paintAt(painter, seconds) {
  painter.paint(drift(source, seconds, 0.55))
}
```

A real `painter.paint` call needs a complete painter frame. The object above shows only the fields that drift reads.

| Field | Meaning |
|---|---|
| `n` | Number of marks |
| `places` | Points per mark, default 3 |
| `path` | One `x, y` pair per point, tail first |
| `keys` | Optional stable paint keys for `stableKeys: true` |
| `now.size` | Size per mark, which sets how rooted a wide mark is |
| `now.here` | Optional stable array used as the cache key |
| `long` | Optional length per mark, in page units |
| `threadMask` | Optional flags. A flagged mark is not moved |

Coordinates are centred page units with `y` down. One art pixel is 0.0025 units.

`period` is in seconds and defaults to 36. `seed` is read as a 32-bit integer and defaults to 0. `gain` defaults to 1 and scales the movement, so keep it finite and not negative. The per-call `strength` defaults to 0.55 and is capped at 1. At 0 or below, the source frame itself is returned.

By default the row number seeds the movement. Set `stableKeys: true` and carry the same key with each mark through depth sorts and scene changes to preserve its phase. The result depends only on the frame, time and settings. It loops over one period and works with negative time.

### Frame reuse

The source is not written. The output object and its `path` are reused by later calls that have the same cache key, mark count and points per mark. The key is `now.here`, or `now` when there is no `here`. Keep `here` stable if you create a new `now` each frame. Copy `path` if you need two moments at once.

Other fields are passed through by reference. Only `path` moves. `now.x` and `now.y` stay where they were.

## createStrokeTrails

The trail follows the actual positions of the moving head. Each particle owns one history row for the duration of a transition. Keep sampling that row while its paint fades, with visibility zero. Sort for drawing after sampling. Drift keys alone cannot repair a history row that changed owners.

Create one history with `createStrokeTrails(count)`. At each frame call `begin(timeSeconds, reachSeconds, gapSeconds)` once, then call `follow(row, path, offset, places, weight, soft)` once per row on a fresh path. The offset counts numbers. The last point stays fixed. Earlier points bend toward past head positions. The returned weight accounts for the available history, with optional easing while the history fills. Ease the requested weight from 1 to 0 as each particle arrives to recover the authored curve.

Repeated time holds the trail. A rewind, a gap longer than `gapSeconds` or `forget()` resets history. For particles that wrap around a page, the optional second constructor argument `{ maxStep }` resets only a row whose head moves farther than that distance in path units. The default is unlimited.

**Sea Glass regression check.** Turn into the wave from a drawing with a different number of points per stroke. Watch the foam fade through the curl. No stroke should jump across the wave or snap straight at the end. Repeat after pausing and redirecting midflight. Check [mark identity](../libs/particle-shapes/test/living-tide-identity.test.mjs) and [trail history](../libs/particle-shapes/test/motion-trails.test.mjs) separately.

## How the helpers relate

| Helper | Works on | What it does |
|---|---|---|
| `createFloatingGroup` | Its own actors | Floats, clusters and threads bodies in camera space |
| `attract` | A compiled change, by tick | Lets travelling dots lean together and leave and arrive at their usual places |
| `gestureField` | A painter frame, in place | Carries paint along drawn strokes |
| `createStrokeTrails` | Stable particle rows, in place | Bends tails along the path taken by each head |
| `createDabDrift` | A painter frame | Adds a slow shared current and a small orbit to each mark |
| `makeVibration` | A painter frame with `keys` and `places` | Adds a small quiver to each mark, including `now.x` and `now.y` |

None of these call each other. `attract` belongs upstream of painting, where the change is sampled. `createFloatingGroup` stands apart and leaves drawing to the host.

For frame effects, apply `gestureField` to a freshly built frame first, then drift or vibration. `gestureField` changes its input, so applying it twice to one frame moves the marks twice. Drift and vibration can both be used, but their movements add up, so check the combined strength by eye.

## Authored strokes in the Rust engine

[BrushworkEngine](../libs/rust/dotwork-runtime/src/brushwork.rs) can draw authored strokes and move them with dab drift. The work is in [stroke_motion.rs](../libs/rust/dotwork-runtime/src/brushwork/stroke_motion.rs). It produces the engine's shared 32-byte instances for the Brushwork WGSL shaders. A painting without `strokes` keeps its default behavior.

### Stroke rows

`painting.strokes` is a flat array with one row of 13 numbers for each of the painting's `n` dots.

```text
tailX tailY headX headY radius z r g b visible key long driftWeight
```

| Fields | Meaning |
|---|---|
| `tailX`, `tailY`, `headX`, `headY` | Endpoints in centred page units. The page is 2.4 wide and positive `y` points down |
| `radius` | Pixels on a page 960 wide |
| `z` | Added to the depth of the scene's hold |
| `r`, `g`, `b` | Colour from 0 to 255 |
| `visible` | Opacity from 0 to 1 |
| `key` | Seeds the mark's drift |
| `long` | Length in page units, used by drift. At 0 or below the endpoint distance is used |
| `driftWeight` | Drift for this mark from 0 to 1. A mark set in `threadMask` gets 0 |

All values must be finite. Endpoints, `radius`, `z` and `long` must be within ±1e9.

### Web binding

The `stroke-motion` feature of `dotwork-wasm` is off by default. It adds these methods to `WasmBrushworkEngine`.

- `setStrokeControls(life, length, size)` scales drift (0 to 2), head to tail length (0 to 4) and radius (0 to 4). Each defaults to 1
- `setStrokePose(painting, rows)` replaces every row of a painting that was loaded with `strokes`. A refused call throws and leaves the pose unchanged. Brush shape bytes still come from the painting's dots
- `instancePtr()` reads instances without a copy. The next `step`, a stroke setter, `free` or WASM memory growth invalidates the view

The [adapter](../libs/particle-shapes/examples/rust-comparison/adapter.js) turns a JavaScript stroke frame into a book with `bookFor` and into live rows with `poseRows`. The [surface](../libs/particle-shapes/examples/rust-comparison/surface.js) draws the instances on a WebGPU canvas.

### Limits

- Scene logic and the original gallery's wind and transition playback remain in JavaScript
- Each stroke uses the first and last points of its path, so a curved ribbon becomes a single segment
- The filters differ from the JavaScript painter's
- Visual parity with Metal is not claimed

### Build and check

Run the native tests from the repository root.

```sh
RUSTC_WRAPPER='' cargo test --manifest-path libs/rust/Cargo.toml -p dotwork-runtime
```

Build the web package into a separate temporary directory. `OUTPUT` must be an absolute path.

```sh
OUTPUT="$(mktemp -d)"
RUSTC_WRAPPER='' wasm-pack build libs/rust/dotwork-wasm --target web --release --no-opt --no-pack \
  --out-dir "$OUTPUT" --out-name brushwork -- --features stroke-motion
```

The [comparison script](../libs/particle-shapes/checks/compare-rust.mjs) takes two such builds.

```sh
node libs/particle-shapes/checks/compare-rust.mjs BEFORE_DIR AFTER_DIR [inline-book.json ...]
```

Build `BEFORE_DIR` from the earlier revision without the feature and `AFTER_DIR` from the revised code with it. Books passed to the script must have no `strokes`. It checks that both builds give the same bytes for those books and its own synthetic ones. It also checks the new build's stroke endpoints and radius against the JavaScript stroke finish to within 0.005 px.
