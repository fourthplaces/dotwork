# Painted Night

The book's own Starry Night paintings, given the freedom of the particle space engine. An experiment, not the engine.

Craig, 28 November: "I would love the flexibility of the particle engine that you made with the style of the engine
that we came up with. The art that we came up with is great. I would just love to see more flexibility around 3d
rendering, like the bird is more fleshed out, same with the boat."

- **The art.** Every dot's paint comes from the book's paintings (`../layers/out-starry`, `../layers/out-bird`).
  `make-data.py` turns them into things in space and writes `data.js`: the sky hung on a dome (its dabs lying the way
  the brush went), the clouds on a nearer dome, the three wave paintings laid flat as the sea, and a boat and a gull
  **built as whole shapes** and painted from their one painting, so they can be seen from every side. The boat follows
  `../layers/tools/boat-model.py`; the gull is new (body, neck and head, beak, eyes, tail, legs, feathered wings that
  bend at shoulder and wrist, fold when it lands).
- **The engine.** As in `../night-boat`: a cast said once, states that say fully how every actor stands, cue words in
  the book's own lines (tap any word, any order), wind between states, solid things carried whole and waiting offstage.
  A particle is a seed and a formula of time.

Dots only, WebGL 2. Checked in headless Chromium only.
