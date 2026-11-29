# Playground

Every experiment, trial and sketch lives here, in one place. Nothing in this folder is part of the
platform's packages: pages here use them, try ideas out, or were thrown away and kept for reference.

```
python3 playground/demos/serve.py      # then open http://localhost:8641/
```

The server lends the engine and its fork an address each (`/engine/`, `/shapes/`, `/glue/`,
`/checks/`), so open pages from it, not as files. The index at `/` lists everything.

## What is here

- `demos/`: pages that run on the packages (the engine, its shapes fork, the glue, and the older
  engine that was set aside). Each folder has its own README where there is more to say.
- `sketches/`: standalone one-file experiments. They need no server: open the file.
- `mockups/`: design mockups for the Studio's particle editor.

## Sketches

| File | What it is |
| --- | --- |
| `sketches/currents.html` | Flow only: what moves is all that is seen. |
| `sketches/more-currents.html` | Fourteen more pieces in the Currents style. |
| `sketches/pairs.html` | Two things at a time, and the flow they make. |
| `sketches/tap-two.html` | Touch to place lights, and watch the flow between them. |
| `sketches/transition-lab-shaders.html` | Eight transitions done in shaders, on soft points. |
| `sketches/transition-lab-hdr-curl.html` | The transition lab rewritten with linear HDR light, analytical curl noise and coherent pairing. |
| `sketches/standing-trial.html` | A trial of one standing for each thing, before it went into the engine. |
