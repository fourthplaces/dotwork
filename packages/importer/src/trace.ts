// Turns a sketch into a particle picture: the drawing is separated into layers by colour
// and by kind of mark, and each layer becomes a cloud of points placed where the ink is.
// No AI is involved; this works on any drawing.
import { createRequire } from 'node:module';
import { GlobalFonts, Path2D, createCanvas, loadImage } from '@napi-rs/canvas';

// lettering drawn in particles uses the Reader's own typeface, carried with the code so it works on any machine
try { GlobalFonts.registerFromPath(createRequire(import.meta.url).resolve('@fontsource/cormorant-garamond/files/cormorant-garamond-latin-500-normal.woff'), 'Cormorant Garamond'); } catch { /* lettering falls back to whatever the machine has */ }

export interface Layer {
  id: string;
  /** What the layer is: a wash of colour, drawn lines, or a filled-in area. */
  kind: 'wash' | 'lines' | 'fill';
  /** A short plain description, for people and for the AI. */
  note: string;
  /** 'spectrum', or a colour such as '#fff1d6'. */
  color: string;
  /** How it moves: named amounts that combine, such as { drift: 1 } or { turn: 0.5, breathe: 1 }. See docs/particles.md. */
  knobs: Record<string, number>;
  /** How fast its movement runs, 1 is usual. */
  speed: number;
  /** Size of each particle, 1 is usual. */
  size: number;
  /** Brightness, 0 to 1. */
  alpha: number;
  /** Share of the points shown, 0 to 1. */
  density: number;
  /** x, y pairs. The picture fits inside -1..1 on its longer side; y points up. */
  points: number[];
}

export interface Scene {
  v: 2;
  /** Width over height of what it was traced from; 1 when it was drawn. */
  aspect?: number;
  /** How large the picture is drawn, 1 is usual. */
  scale: number;
  /** How much of the surrounding mist is kept, 0 to 1. */
  mist: number;
  layers: Layer[];
}

const MAX_SIDE = 420;

function sample(pixels: number[], w: number, want: number, seed: number): number[] {
  let s = seed >>> 0;
  const rnd = () => ((s = (s * 1664525 + 1013904223) >>> 0) / 4294967296);
  const out: number[] = [];
  const keep = Math.min(1, want / Math.max(1, pixels.length));
  for (const p of pixels) {
    if (rnd() > keep) continue;
    out.push((p % w) + rnd() - 0.5, Math.floor(p / w) + rnd() - 0.5);
  }
  return out;
}

/** An image's size, and a copy small enough to show to the AI, as a PNG. Throws if the bytes are not an image this can read. */
export async function readImage(bytes: Uint8Array, side = 1024): Promise<{ width: number; height: number; png: Uint8Array }> {
  const img = await loadImage(Buffer.from(bytes));
  const k = Math.min(1, side / Math.max(img.width, img.height));
  const w = Math.max(1, Math.round(img.width * k)), h = Math.max(1, Math.round(img.height * k));
  const canvas = createCanvas(w, h), ctx = canvas.getContext('2d');
  ctx.fillStyle = '#fff'; ctx.fillRect(0, 0, w, h);
  ctx.drawImage(img, 0, 0, w, h);
  return { width: img.width, height: img.height, png: canvas.toBuffer('image/png') };
}

export async function traceSketch(png: Uint8Array): Promise<Scene> {
  const img = await loadImage(Buffer.from(png));
  const k = Math.min(1, MAX_SIDE / Math.max(img.width, img.height));
  const w = Math.max(1, Math.round(img.width * k)), h = Math.max(1, Math.round(img.height * k));
  const canvas = createCanvas(w, h), ctx = canvas.getContext('2d');
  ctx.fillStyle = '#fff'; ctx.fillRect(0, 0, w, h);
  ctx.drawImage(img, 0, 0, w, h);
  const d = ctx.getImageData(0, 0, w, h).data;

  // sort every pixel: paper, coloured ink (by hue), or dark ink
  const dark = new Uint8Array(w * h);
  const hues = new Map<number, number[]>();
  for (let i = 0; i < w * h; i++) {
    const r = d[i * 4], g = d[i * 4 + 1], b = d[i * 4 + 2];
    const max = Math.max(r, g, b), min = Math.min(r, g, b), light = (max + min) / 2;
    if (light > 236 && max - min < 28) continue;                         // paper
    if (max - min > 60 && max > 110) {                                    // coloured
      let hue = max === r ? ((g - b) / (max - min)) % 6 : max === g ? (b - r) / (max - min) + 2 : (r - g) / (max - min) + 4;
      hue = Math.round((((hue * 60) + 360) % 360) / 45) % 8;              // eight broad hues
      if (!hues.has(hue)) hues.set(hue, []);
      hues.get(hue)!.push(i);
    } else if (light < 150) dark[i] = 1;
  }

  // dark ink is either a line or part of a filled-in area: look at how crowded its surroundings are
  const sum = new Uint32Array((w + 1) * (h + 1));
  for (let y = 0; y < h; y++) for (let x = 0; x < w; x++) sum[(y + 1) * (w + 1) + x + 1] = dark[y * w + x] + sum[y * (w + 1) + x + 1] + sum[(y + 1) * (w + 1) + x] - sum[y * (w + 1) + x];
  const R = 5, lines: number[] = [], fill: number[] = [];
  for (let y = 0; y < h; y++) for (let x = 0; x < w; x++) {
    if (!dark[y * w + x]) continue;
    const x0 = Math.max(0, x - R), x1 = Math.min(w, x + R + 1), y0 = Math.max(0, y - R), y1 = Math.min(h, y + R + 1);
    const n = sum[y1 * (w + 1) + x1] - sum[y0 * (w + 1) + x1] - sum[y1 * (w + 1) + x0] + sum[y0 * (w + 1) + x0];
    (n / ((x1 - x0) * (y1 - y0)) > 0.62 ? fill : lines).push(y * w + x);
  }

  const half = Math.max(w, h) / 2;
  const place = (xy: number[]) => { for (let i = 0; i < xy.length; i += 2) { xy[i] = +((xy[i] - w / 2) / half).toFixed(4); xy[i + 1] = +(-(xy[i + 1] - h / 2) / half).toFixed(4); } return xy; };
  const NAMES = ['red', 'yellow', 'yellow-green', 'green', 'teal', 'blue', 'violet', 'pink'];
  const layers: Layer[] = [];
  const total = w * h;
  [...hues.entries()].sort((a, b) => b[1].length - a[1].length).forEach(([hue, px], i) => {
    if (px.length < total * 0.004) return;                                 // stray specks of colour
    layers.push({ id: 'wash' + (i + 1), kind: 'wash', note: `${NAMES[hue]} colouring, covering ${Math.round((px.length / total) * 100)}% of the sketch`, color: 'spectrum', knobs: { drift: 1 }, speed: 1, size: 1, alpha: 0.7, density: 1, points: place(sample(px, w, 5200, 11 + hue)) });
  });
  if (fill.length > total * 0.003) layers.push({ id: 'fill', kind: 'fill', note: `filled-in dark areas, covering ${Math.round((fill.length / total) * 100)}% of the sketch`, color: '#fff1d6', knobs: { shimmer: 1 }, speed: 1, size: 1, alpha: 0.75, density: 1, points: place(sample(fill, w, 4200, 23)) });
  if (lines.length > 40) layers.push({ id: 'lines', kind: 'lines', note: 'drawn lines', color: '#ffffff', knobs: { shimmer: 1 }, speed: 1, size: 1, alpha: 0.95, density: 1, points: place(sample(lines, w, 4200, 37)) });
  return { v: 2, scale: 1.25, mist: 0.55, layers };
}

/** A still of a particle picture, as a PNG: what is in it and where, without the mist or the movement. It lets the AI see what it has made. */
export function renderScene(scene: Scene, side = 512): Uint8Array {
  const canvas = createCanvas(side, side), ctx = canvas.getContext('2d');
  ctx.fillStyle = '#000'; ctx.fillRect(0, 0, side, side);
  const k = (side / 2) * 0.8 * Math.min(1.2, scene.scale || 1);
  for (const layer of scene.layers) {
    if (!layer.density || !layer.alpha) continue;
    const r = Math.max(0.6, 1.1 * (layer.size || 1));
    ctx.globalAlpha = Math.max(0.15, Math.min(1, layer.alpha));
    for (let i = 0, n = 0; i < layer.points.length; i += 2, n++) {
      if (((n * 0.61803) % 1) > layer.density) continue;                 // the same share of points, spread evenly
      const x = layer.points[i], y = layer.points[i + 1];
      ctx.fillStyle = layer.color === 'spectrum' ? `hsl(${Math.round((Math.atan2(y, x) * 180) / Math.PI + 360) % 360}, 70%, 68%)` : layer.color;
      ctx.fillRect(side / 2 + x * k - r / 2, side / 2 - y * k - r / 2, r, r);
    }
  }
  return new Uint8Array(canvas.toBuffer('image/png'));
}

export interface Stroke { d?: string; fill?: boolean; width?: number; /** Words to set in particles, centred on x, y. */ text?: string; x?: number; y?: number; size?: number }
/**
 * Turns a drawing given as SVG paths into the points of a layer. The paths are drawn on a square
 * 100 units across (50,50 is the centre, y grows downward) and the ink is then sampled, exactly as
 * a sketch is. This is how the AI adds shapes of its own to a picture.
 */
export function drawPoints(strokes: Stroke[], want = 3600): number[] {
  const side = 420, canvas = createCanvas(side, side), ctx = canvas.getContext('2d');
  ctx.fillStyle = '#fff'; ctx.fillRect(0, 0, side, side);
  ctx.scale(side / 100, side / 100);
  ctx.fillStyle = '#000'; ctx.strokeStyle = '#000'; ctx.lineCap = 'round'; ctx.lineJoin = 'round';
  for (const s of strokes.slice(0, 60)) {
    if (typeof s?.text === 'string' && s.text.trim()) {                 // words, set in the Reader's typeface
      ctx.font = `500 ${Math.max(4, Math.min(60, Number(s.size) || 16))}px "Cormorant Garamond", Georgia, serif`;
      ctx.textAlign = 'center'; ctx.textBaseline = 'middle';
      ctx.fillText(s.text.slice(0, 60), Number.isFinite(Number(s.x)) ? Number(s.x) : 50, Number.isFinite(Number(s.y)) ? Number(s.y) : 50);
      continue;
    }
    if (typeof s?.d !== 'string' || s.d.length > 6000) continue;
    try {
      const path = new Path2D(s.d);
      if (s.fill) ctx.fill(path, 'evenodd'); else { ctx.lineWidth = Math.max(0.3, Math.min(8, Number(s.width) || 0.8)); ctx.stroke(path); }
    } catch { /* a path that cannot be read is left out */ }
  }
  const d = ctx.getImageData(0, 0, side, side).data, ink: number[] = [];
  for (let i = 0; i < side * side; i++) if (d[i * 4] < 128) ink.push(i);
  const xy = sample(ink, side, Math.max(200, Math.min(7000, want)), 91);
  for (let i = 0; i < xy.length; i += 2) { xy[i] = +((xy[i] - side / 2) / (side / 2)).toFixed(4); xy[i + 1] = +(-(xy[i + 1] - side / 2) / (side / 2)).toFixed(4); }
  return xy;
}
