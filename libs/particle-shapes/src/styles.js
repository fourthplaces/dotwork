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

// A STYLE THAT SAYS NOTHING: the book's own, as the engine paints it.
const PLAIN = {
  ...{ mark: 'stroke', blend: 'paint', ground: [11, 12, 15], wideBy: 1, vary: 0, snap: 0 },
  ...{ strength: 1, vivid: 1, tone: 0, low: [0, 0, 0], high: [255, 255, 255], rainbow: 0 },
  ...{ twinkle: 0, glow: 0, glowWide: 5, trail: 0 },
  ...{ fat: 1, bristles: 6, dry: 0.5, grain: 1, dab: 0, big: 1, longest: 0 },
  ...{ relief: 0, paper: 0, bend: 0, painterly: 0, brushScale: 1, framed: 0 },
  ...{ accumulate: 0, depthBrush: 0, flowOrient: 0, pigmentMix: 0, lightX: 1.2, lightY: 1.2, lightHeight: 0.5, outlines: 0 },
  ...{ darker: 0, smaller: 0, darkFrom: -1.1, darkOver: 3.5 }
};

// THE STYLES, BY NAME. Each says only where it differs from PLAIN.
const STYLES = {
  // The book's own brush strokes.
  painted: {},
  // THE MARK OF A BRUSH. Craig, 29 November, of the waves: "Somehow the waves feel a bit pixelly
  // though. Wondering if we can make them more like a paint brush?" A stroke was one flat colour
  // to a hard edge, the same width all its way: a dash. A brush leaves the marks of its bristles
  // along the stroke, some with more paint and some with less; it is pressed down where it is
  // going and gives out behind, where only the fullest bristles still leave paint; and its end
  // is ragged and narrower. (painter.js, PAINT, the mark 6.)
  brushed: { mark: 'brush', fat: 2.4, bristles: 6, dry: 0.7 },
  // The same brush, and no mark of its bristles: each stroke one flat colour. Craig, the same
  // day, of the bristles: "I would like to remove the texture. keep it flat".
  'flat brush': { mark: 'brush', fat: 2.4, grain: 0 },
  // The same, each dot giving off light.
  glow: { glow: 0.8 },
  // Small dots and much light (Craig: "more glow. Maybe make particles smaller").
  luminous: { blend: 'light', wideBy: 0.42, glow: 1.5, glowWide: 9, vivid: 1.25 },
  // Thin bright tubes and a wide glow.
  neon: { blend: 'light', wideBy: 0.55, vivid: 1.9, glow: 1.7, glowWide: 9 },
  // A camera left open: every dot leaves where it has been.
  'long exposure': { blend: 'light', wideBy: 0.5, strength: 0.3, trail: 0.92, glow: 0.2 },
  // Four-pointed stars that come and go.
  stardust: { ...{ mark: 'star', blend: 'light', wideBy: 2.6, vary: 1 }, twinkle: 0.8, glow: 0.5 },
  // Lights out of focus.
  bokeh: { mark: 'soft', blend: 'light', wideBy: 6, vary: 1, strength: 0.3, vivid: 1.4 },
  // Soap bubbles.
  bubbles: { mark: 'ring', blend: 'light', wideBy: 3.4, vary: 0.9, strength: 0.8 },
  // Dabs of strong colour side by side, on canvas.
  pointillist: { mark: 'soft', ground: [232, 222, 198], wideBy: 2.7, vivid: 1.8, strength: 1.8 },
  // Black ink on paper: what was lightest is darkest.
  ink: {
    ...{ blend: 'ink', ground: [236, 229, 214], tone: 1, low: [150, 158, 170], high: [16, 16, 24] },
    ...{ wideBy: 1.1, glow: 0.7, glowWide: 4 }
  },
  // Washes that run into one another, on white paper.
  watercolour: {
    ...{ mark: 'soft', blend: 'ink', ground: [247, 244, 236], wideBy: 3.6, vary: 0.6 },
    ...{ strength: 0.3, vivid: 1.7, glow: 0.8, glowWide: 3 }
  },
  // Chalk on a blackboard.
  chalk: {
    ...{ mark: 'chalk', ground: [27, 41, 37], wideBy: 1.7, vivid: 0.75 },
    ...{ tone: 0.35, low: [120, 130, 125], high: [246, 244, 232] }
  },
  // An engineer's drawing.
  blueprint: {
    ...{ ground: [18, 58, 122], wideBy: 0.6, tone: 1, low: [96, 156, 226], high: [240, 248, 255] },
    glow: 0.3
  },
  // Fire: from dark red to white, and it lingers.
  ember: {
    ...{ blend: 'light', tone: 1, low: [150, 24, 4], high: [255, 226, 140], wideBy: 0.9 },
    ...{ glow: 1.3, glowWide: 6, trail: 0.7, twinkle: 0.4 }
  },
  // Moonlight: no colour, only how light.
  moonlight: { tone: 1, low: [34, 44, 74], high: [238, 244, 255], glow: 0.8, glowWide: 6 },
  // An old green screen.
  phosphor: {
    ...{ mark: 'tile', blend: 'light', wideBy: 1.1, tone: 1, low: [0, 70, 24], high: [170, 255, 190] },
    ...{ trail: 0.8, glow: 0.7 }
  },
  // Tiles on a grid.
  mosaic: { mark: 'tile', snap: 1, wideBy: 3, vivid: 1.6, ground: [22, 20, 26] },
  // A rainbow that lies across the page: each dot takes its colour from where it is.
  prism: { blend: 'light', rainbow: 1, wideBy: 0.8, glow: 1, glowWide: 6 },
  // Depth: what is far back is small and dark.
  deep: { darker: 0.92, smaller: 1, darkFrom: -0.3, darkOver: 0.62, glow: 0.6, wideBy: 1.25 },
  // Fine crisp paint dabs on solid forms with lingering fluid particle trails in motion.
  'fluid dust': {
    ...{ mark: 'stroke', ground: [11, 12, 15], wideBy: 0.74, vary: 0.45, strength: 0.96 },
    ...{ dab: 0.78, big: 1.18, vivid: 1.15, glow: 0, trail: 0.64, longest: 4.5 }
  },
  // Fine-grained luminous gouache pigment: crisp, breathable, gentle motion trails.
  'fine gouache': {
    ...{ mark: 'grain', ground: [10, 12, 16], wideBy: 0.96, vary: 0.35, strength: 0.96 },
    ...{ vivid: 1.12, glow: 0.14, glowWide: 4, trail: 0.52, longest: 4 }
  },
  // Fine sumi-e ink & mineral pigment on Japanese washi paper with soft trails.
  'sumi-e': {
    ...{ mark: 'grain', blend: 'ink', ground: [242, 236, 224], wideBy: 0.78, vary: 0.4 },
    ...{ strength: 0.9, vivid: 1.38, tone: 0.38, low: [120, 112, 102], high: [24, 28, 40] },
    ...{ glow: 0.22, glowWide: 3.5, trail: 0.64, longest: 4.5 }
  },
  // Experiment A: Tactile impasto brush strokes with curved bristles, paper tooth, and directional relief lighting.
  impasto: {
    ...{ mark: 'brush', ground: [13, 15, 20], wideBy: 1.45, vary: 0.45, strength: 0.98 },
    ...{ fat: 2.8, bristles: 10, dry: 0.52, grain: 0.92, dab: 0.55, big: 1.45, longest: 6 },
    ...{ vivid: 1.18, relief: 0.55, paper: 0.22, bend: 0.28, trail: 0.42 }
  },
  // Sunlit acrylic/oil strokes on warm woven linen (Maxime Heckel painting9 study).
  'oil on linen': {
    ...{ mark: 'brush', ground: [236, 230, 218], wideBy: 1.55, vary: 0.42, strength: 0.98 },
    ...{ fat: 2.7, bristles: 10, dry: 0.58, grain: 0.88, dab: 0.62, big: 1.52, longest: 6.5 },
    ...{ vivid: 1.16, relief: 0.62, paper: 0.36, bend: 0.32, trail: 0.35 }
  },
  // Full multi-pass matted oil painting (native scene G-Buffer depth + flow, selective-refresh
  // progressive accumulation, Kubelka-Munk pigment mixing, Sobel impasto relief, cold-press paper).
  'oil painting': {
    ...{ mark: 'brush', ground: [13, 15, 20], wideBy: 1.75, vary: 0.28, strength: 1.0 },
    ...{ fat: 2.1, bristles: 6, dry: 0.45, grain: 0.35, dab: 0.52, big: 1.38, longest: 7.5 },
    ...{ vivid: 1.2, glow: 0.16, glowWide: 3.2 },
    ...{ painterly: 1.0, brushScale: 1.0, relief: 0.52, paper: 0.22, bend: 0.26, framed: 0 },
    ...{ accumulate: 1, depthBrush: 0.65, flowOrient: 0.35, pigmentMix: 0.9, lightX: 1.2, lightY: 1.2, lightHeight: 0.5, outlines: 0 }
  },
  // Gallery-framed matted oil painting with organic deckled painted overhang over crisp cold-press paper.
  'oil framed': {
    ...{ mark: 'brush', ground: [14, 16, 22], wideBy: 1.75, vary: 0.28, strength: 1.0 },
    ...{ fat: 2.1, bristles: 6, dry: 0.45, grain: 0.35, dab: 0.52, big: 1.38, longest: 7.5 },
    ...{ vivid: 1.2, glow: 0.16, glowWide: 3.2 },
    ...{ painterly: 1.0, brushScale: 1.0, relief: 0.56, paper: 0.24, bend: 0.28, framed: 1 },
    ...{ accumulate: 1, depthBrush: 0.68, flowOrient: 0.35, pigmentMix: 0.92, lightX: 1.2, lightY: 1.2, lightHeight: 0.5, outlines: 0 }
  },
  // High-fidelity Maxime Heckel painting9 study: bold progressive layered oil strokes,
  // Kubelka-Munk spectral pigment mixing, true depth-adaptive brush, deckled mat. Brushed paint lies
  // flat (relief 0): no embossed shadows along the strokes, which read as dark engraving on moving art.
  'gallery oil': {
    ...{ mark: 'brush', ground: [18, 22, 32], wideBy: 1.85, vary: 0.3, strength: 1.0 },
    ...{ fat: 2.25, bristles: 6, dry: 0.42, grain: 0.32, dab: 0.56, big: 1.44, longest: 7.5 },
    ...{ vivid: 1.22, glow: 0.12, glowWide: 2.8 },
    ...{ painterly: 1.0, brushScale: 1.3, relief: 0, paper: 0.16, bend: 0.34, framed: 1 },
    ...{ accumulate: 1, depthBrush: 0.72, flowOrient: 0.35, pigmentMix: 1.0, lightX: 1.2, lightY: 1.2, lightHeight: 0.5, outlines: 0 }
  },
  // Crisp multiplane illustration view (zero painterly smear) for inspecting layered depth & natural sway.
  'natural layered': {
    ...{ mark: 'brush', ground: [244, 239, 229], wideBy: 1.0, vary: 0.15, strength: 1.0 },
    ...{ vivid: 1.0, glow: 0, painterly: 0, relief: 0, paper: 0.06, framed: 0, accumulate: 0 }
  },
  // Warm studio gouache & watercolor multi-pass painterly pipeline on bright cold-press cotton paper:
  // fresh 3-pass G-Buffer depth-adaptive brushwork (`accumulate: 0` = zero ghost trails on moving layers!).
  'gouache studio': {
    ...{ mark: 'brush', ground: [242, 236, 224], wideBy: 1.55, vary: 0.28, strength: 1.0 },
    ...{ fat: 1.9, bristles: 6, dry: 0.34, grain: 0.30, dab: 0.48, big: 1.26, longest: 6.0 },
    ...{ vivid: 1.06, glow: 0.04, glowWide: 2.0 },
    ...{ painterly: 0.65, brushScale: 0.85, relief: 0.28, paper: 0.20, bend: 0.18, framed: 0 },
    ...{ accumulate: 0, depthBrush: 0.55, flowOrient: 0.28, pigmentMix: 0.88, lightX: 1.2, lightY: 1.2, lightHeight: 0.60, outlines: 0 }
  },
  // Hybrid matted paint blend: thick layered oil strokes underneath with crisp luminous particle highlights.
  'matted blend': {
    ...{ mark: 'brush', ground: [12, 14, 19], wideBy: 1.55, vary: 0.32, strength: 0.98 },
    ...{ fat: 1.95, bristles: 7, dry: 0.5, grain: 0.48, dab: 0.52, big: 1.32, longest: 6.5 },
    ...{ vivid: 1.18, glow: 0.18, glowWide: 3.2 },
    ...{ painterly: 0.72, brushScale: 0.95, relief: 0.44, paper: 0.18, bend: 0.22, framed: 0 },
    ...{ accumulate: 1, depthBrush: 0.55, flowOrient: 0.3, pigmentMix: 0.85, lightX: 1.2, lightY: 1.2, lightHeight: 0.5, outlines: 0 }
  }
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
