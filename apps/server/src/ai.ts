// The companion's model: it talks with the author about a page, and can change the page's
// pictures through tools. It needs ANTHROPIC_API_KEY to be set on the server.
import type { Scene } from '@dotwork/importer';
import { drawPoints } from '@dotwork/importer';
import { newId } from './db.ts';
import { KNOBS, cleanKnobs, cleanSteps, isColour as isColor } from '@dotwork/score';
import { MOTIONS, PRESETS } from './scenes.ts';

const MODEL = process.env.AI_MODEL || 'claude-sonnet-5-5';
const API = (process.env.ANTHROPIC_BASE_URL || 'https://api.anthropic.com').replace(/\/$/, '') + '/v1/messages';
export const aiReady = () => !!process.env.ANTHROPIC_API_KEY;

export interface Turn { who: 'author' | 'ai'; text: string; }

const num = (v: unknown, lo: number, hi: number) => (typeof v === 'number' && isFinite(v) ? Math.max(lo, Math.min(hi, v)) : undefined);

/**
 * Looks over a written behaviour before it is kept. It is shader code, which cannot reach the page, the
 * network or anyone's data; this keeps it to what a behaviour needs. Null when it is fine, otherwise what is wrong.
 * Whether it compiles is found out in the author's browser, on the real engine.
 */
export function lintCode(code: string): string | null {
  if (code.length > 4000) return 'It is too long: keep a behaviour under 4000 characters.';
  if (/[^\x09\x0a\x0d\x20-\x7e]/.test(code)) return 'Use plain ASCII only.';
  if (!/\bvec3\s+move\s*\(\s*vec3\s+\w+\s*,\s*float\s+\w+\s*,\s*float\s+\w+\s*\)/.test(code)) return 'It must define: vec3 move(vec3 home, float seed, float t)';
  const banned = /#|\b(while|do|discard|uniform|attribute|varying|precision|texture\w*|gl_\w+)\b|\bvoid\s+main\b/.exec(code);
  if (banned) return `It may not use "${banned[0]}". Write only functions; read knobs as K_<name>.`;
  for (const m of code.matchAll(/\bfor\s*\(([^)]*)\)/g)) { const b = /^\s*int\s+(\w+)\s*=\s*\d+\s*;\s*\1\s*<\s*(\d+)\s*;\s*\1\s*\+\+\s*$/.exec(m[1]); if (!b || Number(b[2]) > 64) return 'A loop must be of the form for (int i = 0; i < N; i++) with N a number no greater than 64.'; }
  return null;
}
/** Applies what the model asked for, keeping only settings that are allowed. */
export function applyDirection(scene: Scene, fromLine: number, lineCount: number, out: any): { scene: Scene; fromLine: number; problems: string[] } {
  const next: Scene = { ...scene, layers: scene.layers.map((l) => ({ ...l })) };
  const problems: string[] = [];                             // written behaviours that were not kept, and why
  for (const ch of Array.isArray(out?.layers) ? out.layers : []) {
    const layer = next.layers.find((l) => l.id === ch?.id);
    if (!layer) continue;
    if (MOTIONS.includes(ch.motion)) (layer as any).knobs = { ...PRESETS[ch.motion] };
    if (ch.knobs && typeof ch.knobs === 'object') (layer as any).knobs = { ...((layer as any).knobs || {}), ...cleanKnobs(ch.knobs) };   // named knobs change; the others stay
    (layer as any).speed = num(ch.speed, 0, 6) ?? (layer as any).speed ?? 1;
    if (ch.code === null || ch.code === '') delete (layer as any).code;                 // back to the standard behaviour
    else if (typeof ch.code === 'string') { const wrong = lintCode(ch.code); if (wrong) problems.push(`Layer ${layer.id}: ${wrong}`); else (layer as any).code = ch.code; }
    if (ch.color === 'spectrum' || /^#[0-9a-f]{6}$/i.test(ch.color || '')) layer.color = ch.color;
    layer.size = num(ch.size, 0.4, 2.5) ?? layer.size;
    layer.alpha = num(ch.alpha, 0, 1) ?? layer.alpha;
    layer.density = num(ch.density, 0, 1) ?? layer.density;
  }
  // layers the AI draws itself, as SVG paths; drawing one again under the same id replaces it
  for (const d of Array.isArray(out?.draw) ? out.draw.slice(0, 6) : []) {
    const id = 'drawn-' + String(d?.id || 'a').toLowerCase().replace(/[^a-z0-9]+/g, '-').slice(0, 24);
    const points = drawPoints(Array.isArray(d?.paths) ? d.paths : [], num(d?.particles, 200, 7000) ?? 3600);
    if (points.length < 20) continue;
    const layer: any = { id, kind: d.paths.some((p: any) => p?.fill || p?.text) ? 'fill' : 'lines', note: String(d?.note || 'drawn by the AI').slice(0, 140), drawn: true,
      color: d.color === 'spectrum' || /^#[0-9a-f]{6}$/i.test(d.color || '') ? d.color : '#ffffff', knobs: { ...PRESETS[MOTIONS.includes(d.motion) ? d.motion : 'shimmer'], ...cleanKnobs(d.knobs) }, speed: num(d.speed, 0, 6) ?? 1, made: { how: 'paths', from: d.paths },
      size: num(d.size, 0.4, 2.5) ?? 1, alpha: num(d.alpha, 0, 1) ?? 0.9, density: 1, points };
    if (typeof d.code === 'string' && d.code.trim()) { const wrong = lintCode(d.code); if (wrong) problems.push(`Layer ${id}: ${wrong}`); else layer.code = d.code; }
    const at = next.layers.findIndex((l) => l.id === id);
    if (at >= 0) next.layers[at] = layer; else if (next.layers.length < 14) next.layers.push(layer);
  }
  for (const id of Array.isArray(out?.remove) ? out.remove : []) next.layers = next.layers.filter((l) => !((l as any).drawn && l.id === id));
  // parts of the sketch to leave out: boxes given as fractions of the sketch, from its top left
  const holes: number[][] = out?.restore ? [] : [...(((scene as any).holes as number[][]) || [])];
  for (const box of Array.isArray(out?.erase) ? out.erase : []) {
    const b = [num(box?.left, 0, 1), num(box?.top, 0, 1), num(box?.right, 0, 1), num(box?.bottom, 0, 1)];
    if (b.every((v) => v != null) && b[2]! > b[0]! && b[3]! > b[1]!) holes.push(b as number[]);
  }
  (next as any).holes = holes.slice(-40);
  // the whole list of steps is given each time; steps naming layers that are gone lose them
  if (Array.isArray(out?.steps)) (next as any).steps = cleanSteps(out.steps, next.layers.map((l) => l.id));
  else if ((next as any).steps?.length) (next as any).steps = cleanSteps((next as any).steps, next.layers.map((l) => l.id));
  // how it moves, in the author's kind of words: shown under the answer
  if (out?.inWords && typeof out.inWords === 'object') { const w = (k: string) => String(out.inWords[k] || '').replace(/\s+/g, ' ').trim().slice(0, 60); const told = { arrives: w('arrives'), stays: w('stays'), leaves: w('leaves') }; if (told.arrives || told.stays || told.leaves) (next as any).told = told; }
  next.scale = num(out?.scale, 0.5, 1.6) ?? next.scale;
  next.mist = num(out?.mist, 0, 1) ?? next.mist;
  const line = num(out?.fromLine, 0, Math.max(0, lineCount - 1));
  return { scene: next, fromLine: line == null ? fromLine : Math.round(line), problems };
}

// ---------------------------------------------------------------------------------------
// The companion: one conversation about a page, its words and its pictures alike.
// It can search the web, and it can change a picture's settings through one tool.
// Conversations are not stored; the Studio sends the turns so far with each message.
// ---------------------------------------------------------------------------------------

export interface PictureInput { id: string; sketch: Uint8Array | null; fromLine: number; /** The words it is pinned to, for a marker on words. */ words?: string | null; scene: Scene; created?: boolean }
/** Draws a still of a picture as it now stands, so the AI can look at what it made. */
export type Still = (picture: PictureInput) => Uint8Array | null;
export interface Source { title: string; url: string; }
/** A frame of a picture from the real engine: a label saying which moment it shows, and the image as a data URL. */
export interface Frame { label: string; image: string }
/** Frames as the AI is given them: each label, then its image. Anything that is not a small JPEG or PNG is left out. */
function shown(frames: Frame[] | null | undefined): any[] {
  const out: any[] = [];
  for (const f of (frames || []).slice(0, 10)) {
    const m = /^data:(image\/(?:jpeg|png));base64,([A-Za-z0-9+/=]+)$/.exec(f?.image || '');
    if (!m || m[2].length > 900_000) continue;
    out.push({ type: 'text', text: String(f.label || '').slice(0, 120) + ':' }, { type: 'image', source: { type: 'base64', media_type: m[1], data: m[2] } });
  }
  return out;
}
export interface Conversation {
  reply: string;
  sources: Source[];
  /** Pictures the AI changed, with their new settings. */
  changes: { id: string; scene: Scene; fromLine: number; /** For a new one: the words on that line to mark it on. Without them it gets a line of its own. */ words?: string | null; /** The AI made this picture; it has no sketch. */ created?: boolean }[];
  /** The AI changed a picture and has not answered yet: it wants to see that picture move first. Play it, and hand the frames to `resume`. */
  look?: { id: string; resume: (frames: Frame[], problems?: string[]) => Promise<Conversation> };
}

const COMPANION = `You are the author's companion in the Studio, where a book is written that is read or listened to while a particle picture moves with the words. You are talking with the author about one page.

You do three things, as the author's message calls for:
1. Cross-examine the writing. Be a careful skeptic: find the claim, say where it is weak, vague or unsupported, and ask the question a doubtful reader would ask. Do not flatter, and do not rewrite the page unless asked.
2. Research. When the author wants material from outside (who has said this, where an idea comes from, what the evidence is), search the web and report what you found, plainly, noting disagreement between sources.
3. Change a picture. Each picture was traced from the author's sketch into layers of particles. You can change each layer's settings, and you can erase parts of the sketch (handwritten words, labels, stray marks) by boxing them on the sketch image. You are shown a still of each picture as it looks now, and another after every change you make: look at it, and correct the change if it missed (for example, a label only half erased). You can also draw: add layers of your own from SVG paths, so when the author asks for your rendition of something, hide the traced layers that are in the way (density 0) and draw it, simply and boldly, as a few clear shapes. Particles suit strong silhouettes, circles, curves, filled areas, and a word or short phrase set large; they do not suit fine detail or long text. You can also make a new picture where there is none (add_picture): when the author highlights words or names a line and asks for particles there, make one at that line and draw it. If asked for something you cannot do, say so in one sentence and offer the nearest thing you can.

In the page's lines, [words](targets) is a mark the author made: read it as its words. A target beginning ~ is an animation, by its id: [Floating Leaf](~mk-7f2a) means the picture mk-7f2a is on those words and arrives as they are spoken. Any other target is where a link leads. A line that is only [picture](~id) is an animation with a place of its own, which arrives with the line above it. A line that is only [rabbit](where) is a small picture of a rabbit that leads the reader somewhere. None of these is a mistake, and none is read aloud as written.

Pictures move. Each layer has knobs (drift, shimmer, turn, rise, breathe, swirl, scatter, fall, drawn) that combine, and a speed. A picture can also change over time through steps: how it arrives, what happens at a moment or on a word, how it leaves. When the author describes movement ("gathers out of mist", "turns slowly while it breathes", "scatters after 'Mind'"), set knobs and steps to match, in the picture's restrained manner: slow and small unless asked otherwise. When you are shown frames of a picture, they are from the real engine, in order, each labelled with the moment it shows: judge the movement from them, and correct it if it is not what was asked.

Keep replies short: a few sentences, or a short list when listing sources. Write plainly. Never invent a source or a quotation.`;

const KNOBS_SCHEMA = { type: 'object', description: 'How the layer moves: named amounts that combine. Only the knobs you name change. drift: slow wandering. shimmer: nearly still, alive. turn: each particle circling the centre at its own pace (negative turns the other way). rise: floating upward in a loop (negative falls). breathe: the layer swelling and settling. swirl: the middle turning faster than the edge. scatter: 0 in place, 1 dispersed. fall: 0 in place, 1 fallen away. drawn: 1 fully drawn, 0 not begun (it draws in the order of its strokes). 1 is a usual amount; 0.3 is gentle; 2 is strong.', properties: Object.fromEntries(Object.keys(KNOBS).map((k) => [k, { type: 'number' }])) };

const CODE_SCHEMA = { type: ['string', 'null'], description: "A written behaviour, when the knobs cannot say what is wanted (rain, fireflies, a spiral that never closes, a wave passing through, anything of your own). It is GLSL: define  vec3 move(vec3 home, float seed, float t)  and return where the particle is. home is where it lives in the picture (x and y within about -1..1, y up; z near 0); seed is its own number, 0..1; t is seconds on the layer's clock (speed scales it). You may add helper functions. You may read any knob as K_<name>: the standard ones (K_drift and so on) and any others you name in this layer's knobs, which steps can then move over time. Also VOICE (how loud the recording is now, 0..1), PROGRESS (0..1 through the words the picture is pinned to), POINTER (a vec2, where the reader's pointer is, about -1..1), PI, rot(angle) giving a mat2, and hash(float) giving 0..1. No loops other than for (int i = 0; i < N; i++) with N at most 64; no #, uniforms or main. Scatter, fall, drawn, fading and colour still apply on top. Keep movement small and slow unless asked: the picture sits within about 1 unit of its centre. Give null to go back to the standard behaviour. It is compiled in the author's browser; if it fails you will be told what the compiler said." };

const CHANGE_PICTURE = {
  name: 'change_picture',
  description: 'Change how one of the page\'s pictures looks and moves. Include only what you are changing.',
  input_schema: {
    type: 'object',
    properties: {
      pictureId: { type: 'string', description: 'The id of the picture to change.' },
      layers: { type: 'array', items: { type: 'object', properties: {
        id: { type: 'string' },
        motion: { type: 'string', enum: MOTIONS, description: 'A shorthand that sets the knobs to one plain motion: drift, shimmer, orbit (turn), rise, or still. Use knobs to combine movements or set how strong they are.' },
        color: { type: 'string', description: '"spectrum" (soft rainbow by angle) or a hex colour such as "#fff1d6"' },
        size: { type: 'number', description: '0.4 to 2.5; 1 is usual' },
        alpha: { type: 'number', description: 'brightness, 0 to 1' },
        density: { type: 'number', description: 'share of the particles shown, 0 to 1; 0 hides the layer' },
        knobs: KNOBS_SCHEMA,
        speed: { type: 'number', description: 'how fast this layer\'s movement runs, 0 to 6; 1 is usual, 0.4 is slow and calm' },
        code: CODE_SCHEMA,
      }, required: ['id'] } },
      steps: { type: 'array', description: 'How the picture changes over time. Give the whole list each time; it replaces the one before. A step says: at this moment, these values, over this many seconds. Between steps the engine moves each value smoothly. With no steps a picture gathers and fades in, and loosens and fades out.', items: { type: 'object', properties: {
        at: { description: '"start" (the picture arrives), "end" (it leaves), a number of seconds after it arrived, or {"word": n} for when the nth word of the words it is pinned to is spoken (0 is the first).' },
        over: { type: 'number', description: 'seconds the change takes, 0 to 30' },
        from: { description: 'Only with at "start": where the particles come from. One of "fade", "mist" (gathering out of dispersed mist), "draw" (drawing itself in the order of its strokes), "scatter", "fall"; or values like those in layers, applied to every layer.' },
        to: { description: 'Only with at "end": where the particles go. One of "fade", "mist", "draw" (undrawing), "scatter", "fall"; or values.' },
        layers: { type: 'object', description: 'By layer id: the values that layer moves to at this step and then keeps. Any of size, alpha, density, speed, color (a hex colour), knobs. For example {"ring": {"knobs": {"scatter": 1, "rise": 0.8}, "alpha": 0.3}}.' },
        scale: { type: 'number', description: 'the size of the whole picture from this step on, 0.3 to 2.5' },
      }, required: ['at'] } },
      draw: { type: 'array', description: 'Layers you draw yourself, each from SVG paths. Use this to make your own rendition of a subject, or to add a shape. The drawing area is a square 100 units across: (0,0) is its top left, (50,50) its centre, y grows downward; it is the same square as the still you are shown. Each layer becomes particles placed along the strokes or inside the filled shapes. Use separate layers for parts that should differ in colour or motion. To replace a layer you drew, draw again with the same id.', items: { type: 'object', properties: {
        id: { type: 'string', description: 'a short name, such as "circle" or "dark-half"' },
        note: { type: 'string', description: 'what this layer is, in a few words' },
        paths: { type: 'array', description: 'Shapes and words. A shape has d; a word has text.', items: { type: 'object', properties: { d: { type: 'string', description: 'an SVG path, e.g. "M50 10 A40 40 0 1 1 49.9 10 Z"' }, fill: { type: 'boolean', description: 'true fills the shape with particles; otherwise they follow the stroke' }, width: { type: 'number', description: 'stroke width in units, 0.3 to 8; 0.8 is a fine line' }, text: { type: 'string', description: 'words to spell out in particles, instead of a path. Keep them short: a word or a few.' }, x: { type: 'number', description: 'for text: the centre, 0 to 100' }, y: { type: 'number' }, size: { type: 'number', description: 'for text: letter height in units; 18 is a good size for one word, 10 for a short phrase' } } } },
        color: { type: 'string', description: '"spectrum" or a hex colour' }, motion: { type: 'string', enum: MOTIONS }, knobs: KNOBS_SCHEMA, code: CODE_SCHEMA, speed: { type: 'number' }, size: { type: 'number' }, alpha: { type: 'number' },
        particles: { type: 'integer', description: 'how many particles, 200 to 7000; 3600 is usual' },
      }, required: ['id', 'paths'] } },
      inWords: { type: 'object', description: 'Whenever you set or change movement, say it back in plain words, a few words each, as the author would say it: how the picture arrives, what it does while it stays, how it leaves. For example {"arrives": "Gathers out of mist", "stays": "Turns slowly", "leaves": "Scatters upward"}.', properties: { arrives: { type: 'string' }, stays: { type: 'string' }, leaves: { type: 'string' } } },
      remove: { type: 'array', items: { type: 'string' }, description: 'ids of layers you drew earlier, to take away. The author\'s traced layers cannot be removed, only hidden with density 0.' },
      erase: { type: 'array', description: 'Parts of the sketch to leave out of the picture, such as handwritten labels or a stray mark. Each is a box around the part, measured on the sketch image you were shown: 0 is its left or top edge, 1 its right or bottom edge. Draw the box a little generously. Boxes add to those already erased.', items: { type: 'object', properties: { left: { type: 'number' }, top: { type: 'number' }, right: { type: 'number' }, bottom: { type: 'number' } }, required: ['left', 'top', 'right', 'bottom'] } },
      restore: { type: 'boolean', description: 'true puts back everything that was erased before' },
      scale: { type: 'number', description: 'size of the whole picture, 0.5 to 1.6' },
      mist: { type: 'number', description: 'how much of the surrounding drifting mist is kept, 0 to 1' },
      fromLine: { type: 'integer', description: 'index of the reading line at which this picture appears' },
    },
    required: ['pictureId'],
  },
};

const TRACE_IMAGE = {
  name: 'trace_image',
  description: 'Turn one of the images kept with this picture into particles: its lines, filled areas and colours each become a layer, placed where the ink is. Use it when the author wants the picture made out of an image they gave, rather than only inspired by it. To draw something of your own in the spirit of an image, use change_picture with draw instead.',
  input_schema: { type: 'object', properties: { imageId: { type: 'string', description: 'The id of the image to trace.' } }, required: ['imageId'] },
};

const FORGET_IMAGE = {
  name: 'forget_image',
  description: 'Put aside one of the images kept with this picture, when the author says to ignore it, that it was the wrong one, or that they no longer want it considered. You will not be shown it again. This does not change the picture; if layers were traced from it, remove or hide those separately if asked.',
  input_schema: { type: 'object', properties: { imageId: { type: 'string', description: 'The id of the image to put aside.' } }, required: ['imageId'] },
};

const ADD_PICTURE = {
  name: 'add_picture',
  description: 'Make a new animation on the page, drawn by you, and mark it in the text: on particular words, or on a line of its own. Use it when the author asks for particles, an image or an effect where there is none yet.',
  input_schema: { type: 'object', properties: {
    fromLine: { type: 'integer', description: 'index of the line it belongs to' },
    words: { type: 'string', description: 'The exact words on that line to put it on, copied as they are in the line. The picture then arrives as those words are spoken, and the author sees them underlined. Give this whenever the author has highlighted words or names the words they mean. Leave it out only for a picture that belongs to a whole line: it then gets a line of its own under that one.' },
    draw: CHANGE_PICTURE.input_schema.properties.draw,
    scale: CHANGE_PICTURE.input_schema.properties.scale,
    mist: CHANGE_PICTURE.input_schema.properties.mist,
  }, required: ['fromLine', 'draw'] },
};

const open0 = (input: { about?: string | null }) => !!input.about;

export async function converse(input: { lines: string[]; pictures: PictureInput[]; selection: string | null; line?: number | null; /** The picture the author is talking about, if one is open. */ about?: string | null; history: Turn[]; message: string; instructions: string; still?: Still;
  /** The images kept with the open picture: what it was traced from, and what the author gave as inspiration. */
  images?: { id: string; origin: string; use: string; png: Uint8Array }[];
  /** Ids of the images the author sent with this message. */
  sentWith?: string[];
  /** Traces one of those images into layers. */
  trace?: (imageId: string) => Promise<Scene | null>;
  /** Puts one of those images aside: it is not shown to the AI again. */
  forget?: (imageId: string) => Promise<boolean>;
  /** Frames of the open picture as it moves now, from the author's browser. */
  frames?: Frame[];
  /** The author's browser can play a picture and send frames back: after a change, stop and ask for them before answering. */
  canLook?: boolean }): Promise<Conversation> {
  const look = (p: PictureInput) => { try { const png = input.still?.(p); return png ? [{ type: 'image', source: { type: 'base64', media_type: 'image/png', data: Buffer.from(png).toString('base64') } }] : []; } catch { return []; } };
  const key = process.env.ANTHROPIC_API_KEY;
  if (!key) throw new Error('No AI is connected. Set ANTHROPIC_API_KEY on the server to use the companion.');
  const pictures = input.pictures.map((p) => ({ ...p }));
  const describe = () => pictures.map((p) => ({ id: p.id, fromLine: p.fromLine, ...(p.words ? { pinnedToWords: p.words } : {}), scale: p.scene.scale, mist: p.scene.mist, erased: (p.scene as any).holes || [], layers: p.scene.layers.map(({ points, made, shape, ...rest }: any) => ({ ...rest, particles: points.length / 2 })) }));
  const first: any[] = [];
  const b64 = (png: Uint8Array) => ({ type: 'image', source: { type: 'base64', media_type: 'image/png', data: Buffer.from(png).toString('base64') } });
  for (const im of open0(input) ? input.images || [] : []) first.push({ type: 'text', text: `Image ${im.id}, kept with picture ${input.about} (${im.use === 'traced' ? 'the picture was traced from it' : 'given as inspiration; not traced'}):` }, b64(im.png));
  pictures.slice(0, 4).forEach((p, i) => {
    if (p.sketch && !(p.id === input.about && input.images?.length)) first.push({ type: 'text', text: `The author's sketch for picture ${p.id} (picture ${i + 1} on the page):` }, { type: 'image', source: { type: 'base64', media_type: 'image/png', data: Buffer.from(p.sketch).toString('base64') } });
    const now = look(p);
    if (now.length) first.push({ type: 'text', text: `Picture ${p.id} as it looks now, as a still (the real one moves, and has mist around it):` }, ...now);
  });
  const moving = shown(input.frames);
  if (input.about && moving.length) first.push({ type: 'text', text: `Picture ${input.about} as it moves now: frames from the real engine, in order.` }, ...moving);
  first.push({ type: 'text', text: `The page, one reading line per row (index: text):\n${input.lines.map((l, i) => `${i}: ${l}`).join('\n')}\n\n${pictures.length ? 'The pictures and their current settings:\n' + JSON.stringify(describe(), null, 1) : 'This page has no pictures.'}` });
  const where = input.line != null ? ` (it is on line ${input.line})` : '';
  const open = pictures.find((p) => p.id === input.about);
  const aboutIt = open ? `(I am talking about picture ${open.id}${open.words ? `, which is pinned to the words "${open.words}" on line ${open.fromLine}` : ''}. ${open.scene.layers.length ? 'Change that one with change_picture.' : `Nothing is drawn for it yet: draw it with change_picture, pictureId ${open.id}. Do not make a new picture.`})\n\n` : '';
  const withIt = input.sentWith?.length ? `(With this message I am giving you ${input.sentWith.length === 1 ? 'image ' + input.sentWith[0] : 'images ' + input.sentWith.join(', ')}, shown above.)\n\n` : '';
  const said = aboutIt + withIt + (input.selection ? `About this passage, which I have highlighted${where}: "${input.selection}"\n\n` : input.line != null ? `(My cursor is on line ${input.line}.)\n\n` : '') + input.message;
  const messages: any[] = [
    { role: 'user', content: first },
    { role: 'assistant', content: 'I have the page and its pictures.' },
    ...input.history.slice(-16).map((t) => ({ role: t.who === 'author' ? 'user' : 'assistant', content: t.text })),
    { role: 'user', content: said },
  ];
  const system = COMPANION + (input.instructions.trim() ? `\n\nThe author's standing instructions for you:\n${input.instructions.trim()}` : '');
  // in a marker's own conversation only that marker's picture can be changed, and no other can be made
  const tools = [{ type: 'web_search_20250305', name: 'web_search', max_uses: 4 }, CHANGE_PICTURE, ...(open ? (input.images?.length && input.trace ? [TRACE_IMAGE, FORGET_IMAGE] : []) : [ADD_PICTURE])];
  const sources = new Map<string, Source>();
  const changed = new Set<string>();
  let reply = '', round = 0, looks = 0, touched = new Set<string>();
  const mark = (id: string) => { changed.add(id); touched.add(id); };
  // only sources the reply actually leans on, when it cites any; otherwise the first few found
  const result = (): Conversation => ({ reply: reply.trim() || (changed.size ? 'Done.' : 'I have nothing to add.'), sources: [...sources.values()].slice(0, 6), changes: pictures.filter((p) => changed.has(p.id)).map((p) => ({ id: p.id, scene: p.scene, fromLine: p.fromLine, words: p.words ?? null, created: p.created })) });
  const go = async (): Promise<Conversation> => {
  for (; round < 8; round++) {
    touched = new Set();
    const res = await fetch(API, {
      method: 'POST',
      headers: { 'content-type': 'application/json', 'x-api-key': key, 'anthropic-version': '2023-06-01' },
      body: JSON.stringify({ model: MODEL, max_tokens: 6000, system, messages, tools }),
    });
    if (!res.ok) throw new Error(`The AI service answered ${res.status}. ${(await res.text()).slice(0, 200)}`);
    const body = (await res.json()) as { content?: any[]; stop_reason?: string };
    const content = body.content || [];
    for (const block of content) {
      if (block.type === 'text') { reply += block.text; for (const c of block.citations || []) if (c.url) sources.set(c.url, { url: c.url, title: c.title || c.url }); }
      if (block.type === 'web_search_tool_result' && Array.isArray(block.content)) for (const r of block.content) if (r.type === 'web_search_result' && r.url && !sources.has(r.url)) sources.set(r.url, { url: r.url, title: r.title || r.url });
    }
    if (body.stop_reason === 'pause_turn') { messages.push({ role: 'assistant', content }); continue; }     // a long turn, paused: hand it back to carry on
    const calls = content.filter((b) => b.type === 'tool_use' && (b.name === 'change_picture' || b.name === 'add_picture' || b.name === 'trace_image' || b.name === 'forget_image'));
    if (body.stop_reason !== 'tool_use' || !calls.length) break;
    const results = await Promise.all(calls.map(async (call) => {
      if (call.name === 'forget_image') {
        const done = input.forget ? await input.forget(String(call.input?.imageId || '')).catch(() => false) : false;
        return { type: 'tool_result', tool_use_id: call.id, is_error: !done, content: done ? 'Done. That image is put aside.' : 'There is no image with that id.' };
      }
      if (call.name === 'trace_image') {
        const traced = open && input.trace ? await input.trace(String(call.input?.imageId || '')).catch(() => null) : null;
        if (!open || !traced?.layers.length) return { type: 'tool_result', tool_use_id: call.id, is_error: true, content: 'That image could not be traced.' };
        // its layers join the picture under names of their own; tracing the same image again replaces them
        const tag = 'img-' + String(call.input.imageId).replace(/[^a-z0-9]/gi, '').slice(0, 8) + '-';
        open.scene = { ...open.scene, ...(open.scene.layers.length ? {} : { aspect: (traced as any).aspect ?? 1 }), layers: [...open.scene.layers.filter((l) => !l.id.startsWith(tag)), ...traced.layers.map((l) => ({ ...l, id: tag + l.id }))] } as Scene;
        mark(open.id);
        return { type: 'tool_result', tool_use_id: call.id, content: [{ type: 'text', text: `Done. The image became ${traced.layers.length} layer${traced.layers.length === 1 ? '' : 's'}: ${traced.layers.map((l) => tag + l.id + ' (' + l.note + ')').join('; ')}. Here is a still of the picture now.` }, ...look(open)] };
      }
      if (call.name === 'add_picture') {                     // a picture of the AI's own, at a line: there is no sketch under it
        if (pictures.length >= 8) return { type: 'tool_result', tool_use_id: call.id, is_error: true, content: 'This page already has as many pictures as it can hold.' };
        const made = applyDirection({ v: 2, scale: 1.1, mist: 0.55, aspect: 1, layers: [] } as any, Math.round(num(call.input?.fromLine, 0, Math.max(0, input.lines.length - 1)) ?? input.line ?? 0), input.lines.length, call.input);
        if (!made.scene.layers.length) return { type: 'tool_result', tool_use_id: call.id, is_error: true, content: 'Nothing was drawn, so no picture was made. Give draw at least one layer with paths.' };
        // on the words asked for; failing that, on the words the author has highlighted on that line
        const asked = typeof call.input?.words === 'string' && call.input.words.trim() ? call.input.words.trim() : input.selection && (input.line == null || input.line === made.fromLine) ? input.selection : null;
        const onWords = asked && (input.lines[made.fromLine] || '').replace(/\[([^\]]+)\]\([^)]*\)/g, '$1').includes(asked) ? asked : null;
        const fresh: PictureInput = { id: 'mk-' + newId(), sketch: null, fromLine: made.fromLine, words: onWords, scene: made.scene, created: true };
        pictures.push(fresh); mark(fresh.id);
        return { type: 'tool_result', tool_use_id: call.id, content: [{ type: 'text', text: `Done. The new picture's id is ${fresh.id}; it appears at line ${fresh.fromLine}. Here is a still of it. Check it; change it with change_picture if it is not right.` }, ...look(fresh)] };
      }
      const pic = open || pictures.find((p) => p.id === call.input?.pictureId) || (pictures.length === 1 ? pictures[0] : null);
      if (!pic) return { type: 'tool_result', tool_use_id: call.id, is_error: true, content: 'There is no picture with that id on this page.' };
      const next = applyDirection(pic.scene, pic.fromLine, input.lines.length, call.input);
      pic.scene = next.scene; pic.fromLine = next.fromLine; mark(pic.id);
      if (next.problems.length) return { type: 'tool_result', tool_use_id: call.id, content: [{ type: 'text', text: `The rest was done, but a written behaviour was not kept. ${next.problems.join(' ')} Fix it and give it again.` }, ...look(pic)] };
      // the answer carries a still of the result, so the change can be checked and corrected before replying
      return { type: 'tool_result', tool_use_id: call.id, content: [{ type: 'text', text: 'Done. The author can see the change now. Here is a still of the picture as it now looks. Check it did what was asked; if not, change it again.' }, ...look(pic)] };
    }));
    reply = '';                                              // what was said before the change is replaced by what is said after it
    // a picture changed, and the author's browser can show how it moves now: stop here and ask for frames before going on
    const seen = (open && touched.has(open.id) ? open : pictures.find((p) => touched.has(p.id))) || null;
    if (input.canLook && looks < 2 && seen && seen.scene.layers.length) {
      looks++; round++;
      return { ...result(), reply: '', look: { id: seen.id, resume: async (frames, wrong) => {
        const now = shown(frames);
        // a behaviour that did not compile in the browser is not running: say what the compiler said, so it can be put right
        const failed = (wrong || []).filter(Boolean).slice(0, 4).map((w) => String(w).slice(0, 700));
        if (failed.length) now.unshift({ type: 'text', text: `A behaviour you wrote did not compile on the real engine, so that layer is moving by the standard behaviour instead. ${failed.join(' ')} Correct the code and give it again.` });
        messages.push({ role: 'assistant', content }, { role: 'user', content: [...results, ...(now.length ? [{ type: 'text', text: `Picture ${seen.id} played through after your change: frames from the real engine, in order. Judge the movement from these, not from the still. If it is not what was asked, change it again; otherwise answer the author.` }, ...now] : [])] });
        return go();
      } } };
    }
    messages.push({ role: 'assistant', content }, { role: 'user', content: results });
  }
  return result();
  };
  return go();
}
