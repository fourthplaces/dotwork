# Particle studio: mockups

Design sketches for the small studio described in
[docs/particle-studio.md](../../../docs/particle-studio.md). Nothing here is built.

The live canvas, where the boards can be seen laid out and commented on:
https://claude.ai/artifact/4E6pnspD69Kn3xvtpjPsor (private to Craig).

This folder is a copy of that canvas's files, kept with the repository so
the designs are not only in one place.

- `canvas.json`: the list of boards, their titles and positions.
- `screenshots/`: each current board (H to R) rendered as a picture, and A for the
  earlier idea. Start here: the boards themselves do not open on their own.
- `*.dc.html`: one file per board. They are written for the canvas and
  need its `support.js` to display; opened alone in a browser they will
  not render.
- `generator/`: the scripts that produced the boards (`make.py`, then
  `make2.py`, then `make3.py`, each building on the one before). The
  paths inside them point at a scratch folder and would need changing to
  run again.

## The boards

| Board | File | What it shows |
|---|---|---|
| A to C | `Main`, `Side`, `Wrote` | An abandoned idea with a timeline. Kept for the record. |
| D | `Scenes` | Scenes as cards, talking about one. Superseded by words as scenes. |
| E | `Between` | Just after choosing another scene. |
| F | `Draw` | Drawing on the scene. |
| G | `Layers` | Doodles labelled as layers. Layers later became entities. |
| H | `Studio` | **The studio, particles view.** |
| I | `StudioSketch` | **The studio, sketch view**, one tree reshaped on its scene. |
| J | `Entity` | **Focused on an entity.** |
| K | `EntityParts` | **Focused on an entity that has parts.** |
| L | `Words` | No recording yet; a scene started at a word. |
| M | `Page` | A new page is blank; the river pasted in. |
| N | `Recorder` | The recorder in its four states. |
| O | (removed) | The bucket. Dropped. |
| P | `Palette` | **The palette: a particle is a colour.** A small popup of single dots; choosing one shows its name and colour to change. Replaces "Expand and contract" and the graph of molecules, both removed on 21 November when particles became colours only. |
| Q | `Paint` | Painting with a colour from the palette. |
| R | `Motion` | **Sketch it and say it.** A bird tapped in the sketch, an arrow dragged from it for the way it goes, and the AI narrating what it did. No states and no settings to work with by hand. |

H to R are the current design. The boards have not been checked as
rendered by their author; treat details of layout as approximate.
