# Export

A finished look leaves LayerThing as a folder that runs with no app: the look's own code plus
everything it needs. LayerThing ships no shaders of its own, so an export is never more than the
look and the spices it uses (SCOPE.md: "Export copies in every spice a look uses, so an exported
look stands alone"). Metal goes first, for Roots Art; web second. WebGL2, WebGPU and React outputs
export the same way once a look has one.

Both commands run without the app and need the Dotwork source tree (the folder with `libs/spices/` and
`libs/bridge/`), found above the `layerthing` binary or above the look folder.

## Render

```
layerthing render <look folder> --out shot.png [--size WxH] [--dials '{json}'] [--state <id>] [--time <s>]
```

Draws a look's Metal output to a PNG the way a Metal canvas draws it: the same source, the same
`.bgra8Unorm` target, the same packing and the same PNG writing as `canvas.screenshot`.

- `--size`: pixels (`1080x1350`) or a size preset (`4:5`). Default: the look's first preset, else `1:1`.
- `--dials`: values to change from the defaults. An unknown id or a wrong type is refused; a
  number out of range is clamped, as on a canvas.
- `--state`: the state's layer starts in that state. A state on a blend layer sets the blend's input to its stop.
- `--time`: seconds on the canvas clock. Default: 0 with `--state`, else the first moment every
  transition has finished (what a canvas shows once its load animation ends; 0 if it never rests).

## Metal

```
layerthing export <look folder> --output metal --to <new folder> [render options]
```

| File | What |
|---|---|
| `look.metal` | One file: the prelude (`LTVertexOut`, `LTFrame`, `lt_vertex`), the generated `struct LTDials`, each spice in order, then the look's code. Compiles by itself |
| `dials.json` | `{ "dials": [...] }`, as in look.json, in slot order: defaults, ranges, steps, sweet spots, options |
| `states.json` | `{ "inputs", "states", "transitions", "layers" }`, as in look.json |
| `reference.png` | `render` with the options given, to check a port against |
| `README.md` | How to call it: pipeline, buffers, and a table of every `LTDials` slot with its packing and packed default |

The packing is the Metal calling convention in CONTRACT.md. States are data only: the shader
never sees a state, so a host that wants motion interpolates the dial values itself.

## Web

```
layerthing export <look folder> --output web --to <new folder>
```

| Path | What |
|---|---|
| the web entry's folder | As it is in the look (`outputs/web/` for most looks), board files left out |
| `look.json` | Unchanged; the bridge reads it for `lt.look` and the dial panel |
| `spices/<lang>/<name>` | Each spice the web output lists; the look's own copy wins over the drawer's |
| `bridge/layerthing.js` | The bridge, with a `<script>` tag for it added before the page's first script |
| `assets/`, `bakes/` | Copied when the look has them |
| `README.md` | How to serve it |

Serve the folder from any static server (`python3 -m http.server`) and open the entry page. In
a browser the bridge stands in for the app: dial defaults, `?name=value` in the address, a small
dial panel. Checked: Flux exported this way draws in headless Chrome from a local server.

## Both

The `--to` folder must be new or empty; an export never writes over files.

## Open questions

Where SCOPE.md leaves a choice, the smallest thing that works was picked:

1. **One Metal file.** Spices are folded into `look.metal`, and the `#line` marks that name
   LayerThing's files are dropped, so compile errors count lines in that file. A set of files
   (look plus `spices/`) is the other way.
2. **States as JSON, no runtime.** SCOPE.md has a small Swift and JS runtime run states. The
   Metal export ships no Swift; Roots Art could depend on the `LayerThingEngine` package for
   `StateMachine`, or take fixed dial values.
3. **Defaults stay the look's.** `--dials` changes only `reference.png`. Exporting a canvas's
   current dials as the new defaults would be a separate option.
4. **Reference time.** Drawn once the load animation ends unless `--time` says otherwise.
5. **Not covered yet:** image inputs (render binds no textures, as the app binds none today),
   running a look's bake step, layered export (one file per layer), WebGL2, WebGPU and React
   outputs.
