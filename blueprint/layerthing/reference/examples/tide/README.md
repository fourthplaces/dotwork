# Tide

Bands of colour that drift, in Metal.

A Metal canvas draws only when a dial changes or a transition runs, so the
motion here comes from states. Three layers run at once:

| Layer | What drives it | Hidden dial |
|---|---|---|
| `drift` | A loop with no trigger: `start` to `end` over 12 seconds, then straight back | `phase` |
| `motion` | The `tap` trigger: `calm` and `raised` | `lift` |
| `page` | The `scroll` number input, blended between two stops | `tilt` |

`phase` walks a circle through the noise, so the loop closes with no jump.
`graph.json` gives the node view.
