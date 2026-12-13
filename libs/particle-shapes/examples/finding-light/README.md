# Finding Light — Particle Shapes Scene Examples

Self-contained procedural JavaScript and plain JSON book examples from *Finding Light*, authored natively for `@dotwork/particle-shapes` (`bookOf()`).

## Included Collections

| File | Collection | Format | Highlights / Scenes |
|---|---|---|---|
| `hill-book.js` | **Hill & Uphill Wind** | JS (`createHillBook`) | 4 scenes: Hill & Wind, Ridge Near, Rising Gusts, Starry Ascent (sculpted hills + Bézier uphill wind ribbons) |
| `reflections-book.js` | **Reflections & Tree of Light** | JS (`createReflectionsBook`) | 5 scenes: Phasing Orb, Overlap & Thread, Rippling Mandala, Water Coin, Tree of Light |
| `entities-book.js` | **Primitives & Paint Layer Lab** | JS (`createEntitiesBook`) | 4 scenes: Two Meeting (3D spheres + golden/emerald threads), Flower of Life (3D), Floating Spheres (XYZ), Paint Layer (3D) |
| `sketches-book.js` | **Living Sketchbook** | JS (`createSketchesBook`) | 7 scenes: Pure Yang & Yin, Earth in the Meeting, Source Horizon, Ego & Subconscious, No Self, Idea → Forms, Collective Star |
| `eddy-book.js` | **River & Two-Boulder Eddies** | JS (`createEddyBook`) | 3 scenes: River & Eddies, Upper Eddy Near, Lower Eddy Near |
| `hillside-gestures.js` | **Wind on the Hillside** | JS (`createHillsideGestures`) | 1 scene: breeze (an original Dotwork gesture study of a caped figure and a tree sharing one wind) |
| `boat-and-waves.book.json` | **The Boat and the Gull** | JSON | 6 scenes |
| `the-gull.json` + `the-gull-story.json` | **The Gull Who Went With the Leaves** | JSON | 12-scene visual fable & story captions |

Shared procedural helpers (zero external dependencies): `entities.js`, `paint-layer.js`, and the barrel export `index.js`.

## Usage

```js
import { bookOf } from '../../src/index.js';
import { createHillBook, createReflectionsBook } from './index.js';

const hill = createHillBook();
const compiled = bookOf(
  { book: hill.book, paintingNamed: hill.paintingNamed },
  { rate: 60, budget: 60000 }
);
```

## Wind on the Hillside (gesture study)

`hillside-gestures.js` is an original Dotwork study. It draws on Finding Light's own docs: `docs/particle-studio.md` ("How a scene comes to be"), `docs/engine.md` ("Traits"), and the engine history in `docs/engine-history-2.md` (around line 490).

### Two ways to use an illustration

- **Image-supplied points (older idea).** An early Finding Light approach sampled an image and handed its pixels to the engine as particle positions. The picture itself became the point cloud.
- **Illustration as reference (this study).** A painting or sketch sits beside the author as a guide. The author then writes a drawing by hand as a small set of named paths, bones and marks. Every point in the scene comes from that authored drawing.

### Painting rules from the study

1. **Choose one action per subject.** The figure leans into the wind and the tree bends with it. Each subject carries a single readable verb.
2. **Use few tapering paths and deliberate gaps.** A handful of strokes that thin at their ends reads better than many even lines. Leave open space where the eye should rest.
3. **Bundle marks under bones.** Group strokes along a shared spine (a limb, a cape edge, a branch) so they move together as one shape.
4. **Plant the feet and the trunk.** Anchors stay still and heavy. Motion grows outward from them toward the free ends.
5. **Let cape folds and branch tips express the shared wind.** The loose ends of both subjects answer the same gust with matching direction and timing.
6. **Test readability at thumbnail size without the reference.** Shrink the scene and hide the illustration. The action should still read.

These rules are proposed art direction for authoring scenes like this one. They are optional guidance and the engine does not enforce them. Nothing converts an illustration into a scene automatically.

### Build a `.dotwork` bundle

From the repo root:

```sh
node --input-type=module -e "import {createHillsideGestures} from './libs/particle-shapes/examples/finding-light/index.js'; console.log(JSON.stringify(createHillsideGestures().book))" | RUSTC_WRAPPER='' cargo run --manifest-path libs/rust/Cargo.toml -p dotwork-compiler --example pack_brushwork > hillside.dotwork
```
