# LayerThing: scope

Agreed with Timmy on 2026-12-01, one question at a time. His words are quoted
where they set a rule; the reading under each is Claude's and can be
challenged.

## What it is

> "a collaborative environment for working with you, Claude. The goal is
> primarily an environment to develop shaders, looks, etc."

A native Mac app for developing looks with Claude. Many canvases sit on an
endless board, as in a design tool. A canvas is web (DOM, React, WebGL, WebGPU) or
native (Metal), at a size taken from a preset. You fiddle with dials, and
Claude fiddles through MCP. A finished look is exported to several outputs.

The focus, in his words: "the flexible primitives, web and native canvases of
definable size, many of them on an x-y grid, viz of the node graph for a
selected canvas (dials per node) kinda the advanced mode of fiddling, a right
side DialKit like control panel for fiddling dials/params, MCP connection,
kinda the simple mode of fiddling."

## Who does what

| Lane | Job |
|---|---|
| LayerThing | Raw, fast look development on a few fixed inputs, until the look is good |
| Roots Art | Bulk generation: recipes apply finished looks to many stories, photos, headlines and palettes. Theming and colour toning happen there, later |

## Primitives

- **Look:** one idea. Its dials, states, inputs and outputs.
- **Dial:** a named value with a type, a range and a default. "the dials are
  just for me to fiddle and iteratively try stuff. It doesnt dictate
  structure." Colour is a dial type any layer can use.
- **Sweet spot and roll:** "random" means "a thing for Claude to give me on a
  param(s) to randomize between sweet spot value ranges". Each dial may carry
  a sweet-spot range; the panel and MCP can roll one dial or a group. A seed
  is just a dial.
- **Cost tier:** each dial says what changing it costs: live, or a re-bake
  step that takes seconds. (Learned from an earlier watercolour study, where
  dials fall into three tiers.)
- **State:** "a stored set of values/params that can be interpolated. with
  curves, triggers, etc." A state can cover just some of the dials.
- **Input:** a value the host app sets: a number (scroll, 0 to 1), a choice
  (paint in or lift out) or a one-time trigger (tap).
- **Transition:** A to B with a duration, a curve and a condition. It can be
  interrupted and carries on from the current values. Numbers blend; choices
  jump.
- **Blend:** a number input moves between states with no clock (scroll).
- **Layer:** a separate state machine that owns different dials and runs at
  the same time.
- **Time:** in seconds. A look reports its own run length, which can depend
  on dials.
- **Image input:** a named image slot (photo, cutout, mask) with a fallback.
- **Bake:** a bundle of images and numbers made ahead of time by a slow step,
  for example a watercolour's per-pixel brush times. The step that makes a bake is
  separate from the outputs that play it.
- **Output:** one way to draw the look: Metal, WebGL2, WebGPU, React/DOM.
  "we should support several 'OUTPUTS', not just Metal". Outputs only ever see
  dial values; a small runtime in Swift and in JS runs states and hands them
  the values.
- **Canvas:** a look plus its inputs, at a size, at a place on the board.
  "Claude spawns canvases as needed."
- **Node graph:** a view Claude writes for each look in JSON. "Claude could
  elect to obscure a part of the process, not show a node for it, if its not
  useful to me fiddling. Its entirely just a different UI." Nothing runs it.

## What ships in the app

| | Examples | Ships? |
|---|---|---|
| Engine | dials, states, inputs, loaders, canvas hosts, MCP | Yes |
| Spice drawer | noise, colour maths, distance shapes, blends, dithers, grain | Yes: "basic ingredients a chef may pull from the spice drawer" |
| Dishes (looks) | a mesh gradient, a watercolour, Flux | Never: "That iteration of the shader is the project work, the project folder." |

A concept can copy a spice into its folder and change it; the local copy wins.
Export copies in every spice a look uses, so an exported look stands alone.

## On disk

"one flexible folder per look dev concept". Double-clicking a small board
file opens LayerThing with that concept's canvases where they were.

```
Watercolour/
  Watercolour.layerthing    board file: canvases, sizes, positions, which look each shows
  look.json             dials, states, inputs, outputs
  graph.json            the node view
  outputs/  bakes/  assets/  and anything else the idea needs
```

## Stack and performance

Swift. AppKit and Core Animation for the board, where each canvas is one layer
(a Metal layer or a web view); SwiftUI for panels and for the graph view, which
the app draws itself (the first plan named NodeCanvasKit); one list of commands
with typed JSON behind the CLI and MCP (menus call the app's model directly);
file watching for live reload. Timmy: "I dont care about language or stack so long as performance
is brilliant ... probably doesnt need rust until rendering thousands+ of
things."

Performance comes from scheduling, not language: native canvases draw only when
a dial or an animation changes; canvases off screen or zoomed small freeze to
a snapshot; pan and zoom move layers without redrawing them; few web views
stay alive at once. Freezing isn't built yet: an off-screen canvas is hidden and
stops drawing, but keeps its web view or its full-size Metal drawable.

Not chosen: one big WebGPU canvas for the whole board. WebKit can't paint live
DOM into it, Metal can't paint into it, and one shared page lets one look
break all the others. It may return natively, as one Metal pass drawing many
translated looks, once there are thousands.

## iPhone gauges

Estimates are enough for now: each output's GPU time on the Mac, scaled to
phones. The floor is the weakest phone on current iOS: iOS 27 keeps the
iPhone 11 and the 2nd-generation SE, both A13 (AppleInsider, 2026-06-08;
other lists disagree on details, Apple's own page not checked).

## Raw material and the old bin

- `parts/` dissolves: plumbing ideas go into the engine, ingredients into the
  spice drawer, the rest into raw material.
- Raw material holds creative code waiting to become a concept or a spice.
- On 2026-12-02 concepts and raw material moved out of this repo into their
  own folder, so the repo holds only the app and its plumbing.

## Decided by Claude, open to challenge

- A web canvas can show any URL, including a running dev server.
- Off-screen and tiny canvases freeze to snapshots (not built yet).
- Private for now; nothing here is published.
