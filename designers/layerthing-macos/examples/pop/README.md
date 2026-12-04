# Pop

A grid of dots that pop open when the canvas loads and shut on a tap, then pop
open again. It is kept as small as a test fixture: it exists to show the
bridge's pieces working end to end in a plain browser.

- **States in a browser.** One hidden dial, `open` (0 to 1), carries the
  motion: `shut` to `open` on load (1.2 s, `spring(0.4)`), and back to `shut`
  on the `tap` input (0.3 s), which then opens again by itself. In a browser
  the bridge runs these states; inside LayerThing the app does.
- **Spices through the bridge.** `glsl/hash.glsl` and `glsl/noise.glsl` come
  from `lt.spice`, and `js/rng.js` from `lt.spiceURL`, for the seed's four
  numbers.

Open `pop.layerthing`, or serve the repo root (`python3 -m http.server`) and
open `/examples/pop/outputs/web/index.html`. A click on the picture fires
`tap` through `lt.input("tap")`; the panel's States section has a Tap button
too. `?states=0` shows the dots open and still.

Inside LayerThing, the click sends the app an input message it does not act
on yet; use Tap in the panel's States section there.

| Dial | What |
|---|---|
| Paper, Ink | The two colours |
| Cells | Dots down the canvas |
| Wobble | How much noise bends each dot's edge |
| Seed | Each dot's size and the wobble's pattern |
