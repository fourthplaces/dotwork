# First particles

*20 November 2026.* A throwaway test of the design, not the engine. One
page, no libraries, plain 2D canvas. Open `index.html` in a browser.

It plays out the three layers by hand:

1. **The doodle.** A stick rabbit, a cloud and a stream, as strokes.
   Written by Claude standing in for the author.
2. **The reading.** What each is made of, how wide each stroke is filled
   out, and how it behaves. Written by Claude standing in for the AI.
   Nothing calls a model.
3. **The book.** Worked out from the two, and given to a small engine
   with the calls in [engine-api.md](../../engine-api.md): `load`, `show`,
   `still`, `report`.

Buttons go between scenes. **Doodle** shows the strokes; drag a point and
the particles follow, with the reading unchanged. **Layers** shows what is
stored for one entity.

What it does: molecules made of others (fur is two snow and one earth),
drawn as one dot of the mixed colour once bound; splitting apart sorted by
kind; the ether; particles kept and reused between scenes; one thing made
from what another lets go (`from`); a stream that lets go at its end and
draws at its start.

Added the same day: **wind with gusts**, pushing each entity according
to its `catch` and how firmly it is held (hold may differ along a stroke,
so grass is rooted and loose at the tip); and **heat**: a particle that
reaches a fire catches, leaves its place, rises, shines toward white,
cools, and is let go to the ether, and its place draws another.

What it leaves out: gravity in any scene, swirl and pull, depth, the
view, skins made from pictures, binding in the ether, and any care about
phones.

Added later the same day:

- **Every entity is a bucket.** It pulls particles out of the ether until
  it is full, and pulls again when it loses one. A new entity filling up,
  a stream replacing what runs off its end and a fire replacing what
  burns are the same rule.
- **Doodle, then picture, then particles.** The rabbit has a picture made
  from its doodle. The picture is taken apart by colour into layers, each
  made of one kind of particle, and every point is stored against the
  nearest stroke (which stroke, how far along, how far from it), so it
  follows when the stroke is dragged. No image model can be called from
  the page, so the picture is flat shapes drawn by hand; tracing a real
  generated image is not tested here.

Added after the first run of the pipeline (20 November):

- **A generated rabbit.** Two more scenes, "Generated rabbit" and "Two
  rabbits", show a rabbit whose dots came from a real generated 3D model
  (`real-rabbit.js`, made by `../doodle-to-image/to-dots.py`). Following
  Craig's decision that day, its doodle is only a reference: the dots sit
  in the doodle's box and move with it, and are not stored against the
  individual strokes. Each of the model's six colours is a kind of
  particle. It stands still; nothing bends. Depth is in the file and is
  ignored.
- **A generated scene.** The "Generated scene" button shows a rabbit and
  a fire cut out of one generated picture of a whole scene
  (`scene-pieces.js`). The picture was split into layers and the dots
  were scattered straight over each layer; no 3D model was used. Each
  piece sits in its own doodle's box. The cloud and grass beside them
  are still the hand-made ones.
