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
