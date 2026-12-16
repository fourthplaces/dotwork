/* ============================================================
   STYLES: the ways a painter may paint the same dots

   THIS FILE IS THE FORK'S (libs/particle-shapes). Craig, 28 November: "I'd like to try many
   different styles now. Go wild with this please."

   The layers hand over dots and say nothing of how they are drawn. So A STYLE IS THE PAINTER'S
   ALONE, and nothing else in the engine knows of it: the same book, the same dots at the same
   places, painted as brush strokes, as neon, as ink on paper, as tiles. A style is a handful of
   words, each with what it is if not said (PLAIN, below):

     mark      what one dot is painted as (MARKS): a stroke along the way it came; or, standing
               where it is, a soft round, a ring, a tile, a star; or a stroke of chalk; or the
               mark of a brush (below)
     fat, bristles, dry    of a brush's mark: how many times wider a stroke that is drawn out is
               than a dot that stands; how many bristles lie across it; and how far the paint
               gives out toward its end, from 0 (not at all) to 1; and "grain": how much its
               bristles show, from 0 (the stroke is one flat colour, and whole to its end) to 1
     dab       how far from round a dot that stands is, from 0 (round) to 1: a dab of paint, longer
               than wide, a little ragged, each its own shape. Craig: "not round", "like a
               paint dot might be", "let's call them dabs". And "big": how many times bigger
               a dot that stands is than the book says (a stroke that is drawn out is not)"
     longest   how long a stroke is at the most, in its own widths (0: as long as its way). A mark
               of paint has a length on the canvas, however fast what left it was going: so paint
               that flies from one thing to another is a mark of the brush, and not a long hair
     blend     how one dot lies on what is there (BLENDS): as paint (over it), as light (added to
               it), or as ink (darkening it: for a pale ground)
     ground    the colour of the page behind everything
     wideBy    how many times wider than the book says a dot is
     vary      how much dots differ in size, each by its own chance, from 0 (not at all)
     snap      1: dots are set on a grid, as tiles are
     strength  how much of each dot is seen, of what the book says
     vivid     how strong its colours are: 0 is grey, 1 as painted, more is stronger
     tone      how far each colour is moved onto the line from "low" to "high" (by how light it
               was), from 0 (not at all) to 1 (wholly: the picture is in those two colours)
     rainbow   how far each colour is moved to a rainbow that lies across the page, from 0 to 1
     twinkle   how much each dot comes and goes by itself, from 0 to 1
     glow      how strong the light about each dot is; "glowWide", how many times wider it reaches
     trail     how much of the last picture is left under this one, from 0 (none) to under 1
     darker, smaller, darkFrom, darkOver    how depth is seen (painter.js, DEPTH)

   It takes from: nothing.
   ============================================================ */

const MARKS = {
  stroke: 0,
  soft: 1,
  ring: 2,
  tile: 3,
  chalk: 4,
  star: 5,
  brush: 6,
  grain: 7
};
const BLENDS = { paint: 0, light: 1, ink: 2 };
// (the marks that stand where the dot is, and are not drawn out along its way)
const STANDING = ['soft', 'ring', 'tile', 'star'];

// Canonical Brushwork base paint surface defaults (legacy 32-preset filter table retired).
const PLAIN = {
  ...{ mark: 'stroke', blend: 'paint', ground: [11, 12, 15], wideBy: 1, vary: 0, snap: 0 },
  ...{ strength: 1, vivid: 1, tone: 0, low: [0, 0, 0], high: [255, 255, 255], rainbow: 0 },
  ...{ twinkle: 0, glow: 0, glowWide: 5, trail: 0 },
  ...{ fat: 1, bristles: 6, dry: 0.5, grain: 1, dab: 0, big: 1, longest: 0 },
  ...{ relief: 0, paper: 0, bend: 0, painterly: 0, brushScale: 1, framed: 0 },
  ...{ accumulate: 0, depthBrush: 0, flowOrient: 0, pigmentMix: 0, lightX: 1.2, lightY: 1.2, lightHeight: 0.5, outlines: 0 },
  ...{ darker: 0, smaller: 0, darkFrom: -1.1, darkOver: 3.5 }
};

const STYLES = {
  painted: {},
  brushed: { mark: 'brush', fat: 2.4, bristles: 6, dry: 0.7 }
};

const isColour = c =>
  Array.isArray(c) && c.length === 3 && c.every(v => Number.isFinite(v) && v >= 0 && v <= 255);

// A STYLE IN FULL, from its name or from what is said of it. "whose": what to call it if refused.
function styleOf(said = {}, whose = 'A style') {
  if (typeof said === 'string') {
    if (!Object.hasOwn(STYLES, said))
      throw new Error(whose + ' is not known: ' + said + ' (there are: ' + names().join(', ') + ')');
    said = STYLES[said];
  }
  if (!said || typeof said !== 'object') throw new Error(whose + ' must be a name, or its words');
  for (const name in said)
    if (!Object.hasOwn(PLAIN, name))
      throw new Error(whose + ' says ' + name + ', which no style says');
  const style = { ...PLAIN, ...said };
  if (!Object.hasOwn(MARKS, style.mark))
    throw new Error(whose + ' must say its mark: one of ' + Object.keys(MARKS).join(', '));
  if (!Object.hasOwn(BLENDS, style.blend))
    throw new Error(whose + ' must say its blend: one of ' + Object.keys(BLENDS).join(', '));
  for (const name of ['ground', 'low', 'high'])
    if (!isColour(style[name]))
      throw new Error(whose + ' must say its ' + name + ' as three numbers, from 0 to 255');
  for (const name in style)
    if (typeof PLAIN[name] === 'number' && !Number.isFinite(style[name]))
      throw new Error(whose + ' must say its ' + name + ' as a number');
  if (!(style.trail >= 0 && style.trail < 1))
    throw new Error(whose + ' must say its trail from 0 to under 1');
  return {
    ...style,
    markAs: MARKS[style.mark],
    blendAs: BLENDS[style.blend],
    still: STANDING.includes(style.mark) ? 1 : 0
  };
}
const names = () => Object.keys(STYLES);

export { STYLES, PLAIN, MARKS, BLENDS, styleOf };
