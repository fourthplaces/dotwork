# The engine's names: a plan to make them sound like an engine

**Status: current.** A plan for the engine's names, not yet approved.
It is the last step of `particle-consistency.md`.

25 November 2026, for Craig to read before anything more is renamed.

Craig: "this is an engine though why not duration" ... "look at all
naming and make sure it sounds like an engine."

**Done so far:** `takes` (the book) and `window` (the show) are both
`duration`. Nothing else below is done. Each row is a proposal.

The plain words (page, thing, picture, dot) stay for talking and for
the design pages. This is about what a developer types.

## 1. The big words

These run through everything. Each is a choice, and yours.

| Ours | Proposed | Why | How sure |
|---|---|---|---|
| dot | `particle` | It is a particle engine | Sure |
| page turn, change | `transition` | The standard word | Sure |
| show | `player` | It plays a book at a tick | Fairly |
| tap | `goTo` | What a player is told | Fairly |
| brush, stroke | `trail` | What a moving particle leaves | Your word was "brush". Yours to say |
| river | `flow` | A flow field is the known name for it | Fairly |
| form | `frame` or `pose` | A sprite has frames. But "frame" also means a tick's picture. `pose` avoids that | Unsure which |
| a thing's placing (inside the engine: "frame") | `transform` | The standard word for where, how big, which way | Sure |
| painter | `renderer` | The standard word | Sure |
| the top layer, "held" | `emitter` | The part that says which particles exist | Unsure |
| scene, entity, tick, ease, depth, density | keep | Already engine words | Sure |

## 2. The book's words

| Where | Ours | Proposed |
|---|---|---|
| Book | `brush` | `trail` |
| Thing | `dots` | `count` |
| Thing | `paint: { size, as }` | `base: { size, frame }` |
| Thing | `forms` | `frames` (or `poses`) |
| Picture | `painting` | `source` |
| Picture | `only` | `part` |
| Picture | `swing: { about, angle, pace, phase, lag, part }` | `sway: { pivot, angle, speed, phase, delay, part }` |
| Picture | `still` | `paused` |
| Picture | `stroke` (dots slide along the brush) | `shimmer` |
| Picture | `slide` | `scroll` |
| Picture | `runs: { by, speed }` | `drift: { offset, speed }` |
| Picture | `arrows` | `paths` |
| A path | `path` | `points` |
| A path | `swirl: { at, size, turns, inward }` | `spiral: { center, radius, turns, inward }` |
| A path | `reach` | `range` |
| A path | `run` | `span` |
| A path | `vary` | `jitter` |
| A path | `strung` | `spread` |
| A path | `speed`, `yoyo` | keep: both are standard |
| Scene | `line` | `text` |
| Scene | `wide` | `width` |
| Scene | `wind` | `transition` |
| Scene | `holds` | `entities` |
| Scene | `duration` | done |
| Placing | `as` | `frame` (or `pose`) |
| Placing | `at` | `position` |
| Placing | `lies: { far, near }` | `recede: { far, near }` |
| Placing | `tilted: { pitch, yaw }` | `rotation: { pitch, yaw }` |
| Placing | `faces: 'left'` | `flip: true` |
| Placing | `on` | `parent` |
| Placing | `under` | `behind` |
| Placing | `paintFrom` | `particlesFrom` |
| Placing | `through` | `via` |
| Placing | `size`, `depth` | keep |

Least sure: `shimmer`, `recede`, `spread`, `base`. I could not find a
standard word for those, so each is my best plain guess.

## 3. What a developer calls

| Ours | Proposed |
|---|---|
| `readInPage`, `readInNode` | `loadBook` (one name, for a browser or for node) |
| `readBook` | `parseBook` |
| `bookOf` | `createBook` |
| `madeBefore` | `preload` |
| `createShow` | `createPlayer` |
| `show.tap(to, tick)` | `player.goTo(page, tick)` |
| `show.at(tick)` | `player.frame(tick)` |
| `show.shown(tick)` | `player.stateAt(tick)` |
| `show.turning(tick)` | `player.transitionAt(tick)` |
| `show.letGo()` | `player.dispose()` |
| `pageTurn` | `createTransition` |
| `change` | `transitionBetween` |
| `createStrokes` | `createTrails` |
| `strokePainter` | `createRenderer` |
| `painter.paint(dots)` | `renderer.render(frame)` |
| `drawWays` | `drawDebugPaths` |
| `dots(n)` | `createParticles(n)` |
| `rateFrom` | `detectFrameRate` |
| `ticksDue` | `ticksElapsed` |
| `sizedTo` | `resizeCanvas` |
| `fitOf` | `fitScale` |
| `JUDGED` | `TRANSITION_DEFAULTS` |
| `RIVERS`, `ANY_RIVER` | `FLOWS`, `ANY_FLOW` |

## 4. Settings

| Whose | Ours | Proposed |
|---|---|---|
| Book | `rate` | `tickRate` |
| Book | `budget` | `maxParticles` |
| Book | `comes` | `fadeDuration` |
| Player | `page` | `startPage` |
| Player | `chance` | `seed` |
| Player | `random` | `rng` |
| Player | `stroke` | `trail` |
| Player | `strokes` | `trails` |
| Transition | `keeps` | `flowStrength` |
| Transition | `shows` | `travelOpacity` |
| Transition | `paces: { least, most, far, uneven, gusts }` | `timing: { min, max, farDistance, jitter, grouping }` |
| Transition | `river` | `flow` |
| Transition | `duration`, `ease` | keep |
| Renderer | `darker` | `depthFade` |
| Renderer | `smaller` | `depthScale` |

## 5. A particle's numbers

| Ours | Proposed |
|---|---|
| `x y z r g b size id` | keep |
| `seen` | `opacity` |
| `here` | `presence` |
| `brush` | `trail` |
| `left` | `life` |

In a transition: the kinds `same, turned, became, goes, comes`
become `kept, morphed, moved, exit, enter`. And `tap, over, wait,
takes, rests, asides` become `start, end, delay, duration, fade,
offsets`.

## 6. What I would not change

- **The comments.** They are written as plain sentences that quote
  you, and they are why a cold reader can follow the code. If you
  want those to sound like an engine too, that is a different and
  larger job. Say so.
- **The file names**, until the words are settled. They would follow.

## 7. How big this is

It is nearly every name: the book's file, some forty source files,
two hundred and seventy tests, six check pages, the blueprint.

- **By hand, a layer at a time, tests green after each.** Never by
  blind search. The blueprint's test and the record of the book hold
  that nothing but names changed: no dot may move.
- **Order:** what a developer meets first (sections 2, 3, 4), then a
  particle's numbers (5), then the inner words.
- **It breaks every page that uses the engine** until that page is
  renamed with it. The book's page and the check pages are the only
  ones on the new engine, so that is small.

## 8. What I need from you

- The six words in section 1 I am not sure of: `trail`, `flow`,
  `frame` or `pose`, `player`, `goTo`, `emitter`.
- Whether to do all of it, or only what a developer meets (sections
  2 to 4) and leave the inside as it is.
