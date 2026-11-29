// The score: what a particle picture is doing at any moment, worked out from its scene alone.
//
// Nothing here draws, and nothing here knows about words, pages or recordings. A scene says how each
// layer looks and moves and how the picture changes over time (its steps). Given a time on the
// picture's own clock, this says what every value is at that time: a pure function, so a picture
// can be played, scrubbed backwards, captured at an exact moment, or checked by a test.
//
// A host supplies time. Words are one way to make it: `readingOf` reads a page's marked text into
// the moments its animations arrive. Anything else that can name moments can drive a picture too.
// See docs/particles.md.

import { isRead, pictureOf, pieces } from '@dotwork/content';

/** The standard knobs and what each is when a layer does not say. */
export const KNOBS: Record<string, number> = { drift: 0, shimmer: 0, turn: 0, rise: 0, breathe: 0, swirl: 0, scatter: 0, fall: 0, drawn: 1 };
/** A knob of a written behaviour's own is named like this. */
export const CUSTOM = /^[a-z][a-z0-9]{0,15}$/;
/** Ways of arriving and leaving that have names: the values the particles come from, or go to. */
export const SETS: Record<string, Record<string, number>> = { fade: { alpha: 0 }, mist: { scatter: 1, alpha: 0 }, draw: { drawn: 0 }, scatter: { scatter: 1, alpha: 0 }, fall: { fall: 1, alpha: 0 }, next: { alpha: 0 } };
const LOOKS = ['alpha', 'size', 'density', 'speed'];

export interface Layer { id: string; color?: string; size?: number; alpha?: number; density?: number; speed?: number; knobs?: Record<string, number>; code?: string | null; [more: string]: unknown }
export interface Step { at: 'start' | 'end' | number | { word: number }; over?: number; from?: unknown; to?: unknown; layers?: Record<string, unknown>; scale?: number; mist?: number; /** Go to this frame: the particles travel to its arrangement over `over` seconds. */ frame?: string }
/** An arrangement inside a scene: where the particles sit, how they look, and how they move while they are there. */
export interface Frame { id: string; layers: Layer[] }
/**
 * A scene: one self-contained animation. It has one or more frames and steps between them.
 * A scene written with `layers` and no `frames` has one frame, called "main".
 */
export interface Scene { scale?: number; mist?: number; layers?: Layer[]; frames?: Frame[]; steps?: Step[]; [more: string]: unknown }

export interface LayerNow { alpha: number; size: number; density: number; speed: number; /** Seconds on the layer's own clock: time, stretched by its speed as it went. */ phase: number; /** Red, green, blue, each 0 to 1. */ colour: [number, number, number]; knobs: Record<string, number> }
export interface Now {
  /** How much it is here, 0 to 1: its brightness as a whole. */
  presence: number;
  /** How far its particles are from their places, 0 (in place) to 1 (dispersed): the usual gathering in and loosening away. */
  loose: number;
  scale: number; mist: number;
  layers: Record<string, LayerNow>;
}
export interface When {
  /** The time, on the picture's clock, at which it began to leave. Leave out while it is on. */
  left?: number | null;
  /** When each word of the picture's own words is spoken, in seconds after it arrives. */
  words?: number[] | null;
  /** What it was doing at the moment it was called back, if it had not finished leaving. It carries on from there, so nothing jumps. */
  from?: Now | null;
  /** The reader asked for reduced motion: no steps. */
  calm?: boolean;
}

// The one promise this file makes: nothing jumps. Every value moves smoothly from wherever it is to
// wherever it is asked to go, whatever interrupts it: a step arriving mid-way through another, the
// picture being sent away, or called back before it has gone. And whatever it is handed, it gives
// back plain finite numbers.

const ease = (x: number) => { x = Math.max(0, Math.min(1, x)); return x * x * (3 - 2 * x); };
const fin = (v: unknown, otherwise: number, lo = -1e6, hi = 1e6) => (typeof v === 'number' && Number.isFinite(v) ? Math.max(lo, Math.min(hi, v)) : otherwise);
const span = (st: Step | undefined, otherwise: number) => fin(st?.over, otherwise, 0.05, 30);
const GATHER = 0.9, LOOSEN = 1.6;       // how quickly a picture gathers in and loosens away when no step says how
const SETTLE = 0.8;                     // seconds for a picture called back mid-leaving to come to rest again
const OWN_FADE = 0.4;                   // seconds to become visible when a step does the arriving

/** A colour as red, green, blue, each 0 to 1. Anything that is not a hex colour is the cream the Reader uses. */
export function rgb(colour: unknown): [number, number, number] {
  const m = /^#([0-9a-f]{6})$/i.exec(String(colour || ''));
  const n = parseInt(m ? m[1] : 'fff1d6', 16);
  return [((n >> 16) & 255) / 255, ((n >> 8) & 255) / 255, (n & 255) / 255];
}

const layersOf = (list: unknown) => (Array.isArray(list) ? list : []).filter((l): l is Layer => !!l && typeof l === 'object' && typeof l.id === 'string');
/** A scene's frames, in order. Without any written, its layers are its one frame. */
export function framesOf(scene: Scene): Frame[] {
  const given = (Array.isArray(scene?.frames) ? scene.frames : []).filter((f): f is Frame => !!f && typeof f === 'object' && typeof f.id === 'string').map((f) => ({ id: f.id, layers: layersOf(f.layers) }));
  return given.length ? given : [{ id: 'main', layers: layersOf(scene?.layers) }];
}
const sane = (scene: Scene) => ({
  // every layer of every frame has values at every moment; which frame the particles are in is a separate matter
  layers: framesOf(scene).flatMap((f) => f.layers).filter((l, i, all) => all.findIndex((x) => x.id === l.id) === i),
  steps: (Array.isArray(scene?.steps) ? scene.steps : []).filter((s): s is Step => !!s && typeof s === 'object'),
});

/** The names of a layer's knobs: the standard ones, then any of its own (a written behaviour's). */
export function knobNames(layer: Layer): string[] {
  const own = layer.code && layer.knobs && typeof layer.knobs === 'object' ? Object.keys(layer.knobs).filter((k) => !(k in KNOBS) && CUSTOM.test(k) && typeof layer.knobs![k] === 'number').slice(0, 12) : [];
  return [...Object.keys(KNOBS), ...own];
}
/** What a layer is at rest. */
export function restOf(layer: Layer): Record<string, number> {
  const out: Record<string, number> = { alpha: fin(layer.alpha, 0.8, 0, 1), size: fin(layer.size, 1, 0, 20), density: fin(layer.density, 1, 0, 1), speed: fin(layer.speed, 1, 0, 20) };
  for (const k of knobNames(layer)) out[k] = fin(layer.knobs?.[k], KNOBS[k] ?? 0);
  return out;
}
/** The values a step names, flat: looks and knobs together, and a colour if it names one. */
function valuesOf(set: unknown): { values: Record<string, number>; colour?: [number, number, number] } {
  const from = typeof set === 'string' ? SETS[set] ?? SETS.fade : set;
  const values: Record<string, number> = {};
  let colour: [number, number, number] | undefined;
  if (!from || typeof from !== 'object') return { values };
  for (const [k, v] of Object.entries(from as Record<string, unknown>)) {
    if (k === 'knobs' && v && typeof v === 'object') { for (const [n, x] of Object.entries(v as Record<string, unknown>)) if (typeof x === 'number' && Number.isFinite(x) && (n in KNOBS || CUSTOM.test(n))) values[n] = fin(x, 0); }
    else if (typeof v === 'number' && Number.isFinite(v) && (k in KNOBS || LOOKS.includes(k))) values[k] = k === 'speed' ? fin(v, 1, 0, 20) : fin(v, 0);
    else if (k === 'color' && typeof v === 'string' && /^#[0-9a-f]{6}$/i.test(v)) colour = rgb(v);
  }
  return { values, colour };
}

/** When a step in the middle falls due, in seconds after the picture arrived. */
export function due(step: Step, words?: number[] | null): number {
  if (typeof step.at === 'number') return fin(step.at, 0, 0, 36000);
  if (step.at && typeof step.at === 'object') {
    const n = Math.round(fin(step.at.word, 0, 0, 4000)), spoken = words?.[n];
    return typeof spoken === 'number' && Number.isFinite(spoken) ? Math.max(0, spoken) : 0.6 + n * 0.38;      // without a recording's timings: an even reading pace
  }
  return 0;
}

/** One value over time: it holds, then moves smoothly to the next thing asked of it from wherever it has got to, and so on. */
class Line {
  private from: number; private to: number; private t0 = 0; private dur = 0; private area = 0;      // area: the value summed over time up to t0
  constructor(v: number) { this.from = this.to = v; }
  at(t: number): number { return this.dur > 0 ? this.from + (this.to - this.from) * ease((t - this.t0) / this.dur) : t >= this.t0 ? this.to : this.from; }
  /** The value summed over time from 0 to t: what a clock running at this speed would read. */
  sum(t: number): number {
    const dt = Math.max(0, t - this.t0);
    if (this.dur <= 0) return this.area + this.to * dt;
    const x = Math.min(1, dt / this.dur);
    return this.area + this.dur * (this.from * x + (this.to - this.from) * (x * x * x - (x * x * x * x) / 2)) + this.to * Math.max(0, dt - this.dur);
  }
  /** From time t, move to v over dur seconds, starting from wherever it is then. */
  go(t: number, v: number, dur: number) { const now = this.at(t), area = this.sum(t); this.from = now; this.to = v; this.t0 = t; this.dur = Math.max(0, dur); this.area = area; }
  /** Be v at once, from time t. Only for the very start of a picture, before anything can be seen. */
  set(t: number, v: number) { this.go(t, v, 0); this.from = v; }
}

/**
 * What a picture is doing at one moment.
 * `t` is seconds on the picture's own clock: 0 is when it arrived. If it has begun to leave, `when.left`
 * is the time on that clock at which it did. The same scene and the same times always give the same answer.
 */
export function at(scene: Scene, t: number, when: When = {}): Now {
  const { layers, steps } = sane(scene);
  const first = when.calm ? undefined : steps.find((s) => s.at === 'start'), last = when.calm ? undefined : steps.find((s) => s.at === 'end');
  const mid = when.calm ? [] : steps.filter((s) => s.at !== 'start' && s.at !== 'end').map((s, i) => ({ s, i, t: due(s, when.words) })).sort((a, b) => a.t - b.t || a.i - b.i);
  t = fin(t, 0, 0, 1e7);
  const left = typeof when.left === 'number' && Number.isFinite(when.left) && when.left <= t ? Math.max(0, when.left) : null;      // a leaving that has not happened yet has not happened
  // called back before it had gone: it carries on from what it was doing. Once it has all but gone, it simply arrives afresh.
  const back = when.from && fin(when.from.presence, 0, 0, 1) > 0.02 ? when.from : null;

  const lines = new Map<string, Record<string, Line>>();
  const scale = new Line(fin(scene?.scale, 1, 0.05, 10)), mist = new Line(fin(scene?.mist, 0.55, 0, 1));
  for (const l of layers) {
    const rest = restOf(l), mine: Record<string, Line> = {}, c = rgb(l.color);
    rest.r = c[0]; rest.g = c[1]; rest.b = c[2];
    const was = back?.layers?.[l.id];
    for (const k of Object.keys(rest)) {
      const then = was ? (k === 'r' ? was.colour?.[0] : k === 'g' ? was.colour?.[1] : k === 'b' ? was.colour?.[2] : k in was.knobs ? was.knobs[k] : (was as unknown as Record<string, number>)[k]) : undefined;
      mine[k] = new Line(fin(then, rest[k]));
      if (was) mine[k].go(0, rest[k], SETTLE);
    }
    lines.set(l.id, mine);
  }
  if (back) { scale.set(0, fin(back.scale, scale.at(0), 0.05, 10)); scale.go(0, fin(scene?.scale, 1, 0.05, 10), SETTLE); mist.set(0, fin(back.mist, mist.at(0), 0, 1)); mist.go(0, fin(scene?.mist, 0.55, 0, 1), SETTLE); }
  const apply = (step: Step, time: number, over: number) => {
    for (const [id, set] of Object.entries(step.layers && typeof step.layers === 'object' ? step.layers : {})) {
      const mine = lines.get(id); if (!mine) continue;
      const { values, colour } = valuesOf(set);
      for (const [k, v] of Object.entries(values)) mine[k]?.go(time, v, over);
      if (colour) { mine.r.go(time, colour[0], over); mine.g.go(time, colour[1], over); mine.b.go(time, colour[2], over); }
    }
    if (typeof step.scale === 'number') scale.go(time, fin(step.scale, 1, 0.05, 10), over);
    if (typeof step.mist === 'number') mist.go(time, fin(step.mist, 0.55, 0, 1), over);
  };

  // arriving: with a step that says where from, the particles start there and come to rest; that takes the place of the usual gathering
  const own = !back && !!first && first.from != null;
  if (first) {
    const over = span(first, 2);
    if (own) { const { values } = valuesOf(first.from); for (const mine of lines.values()) for (const [k, v] of Object.entries(values)) if (mine[k]) { const rest = mine[k].at(0); mine[k].set(0, v); mine[k].go(0, rest, over); } }
    apply(first, 0, over);
  }
  // the steps that have fallen due, in order. One that would fall after the picture left does not happen.
  for (const m of mid) if (m.t <= t && (left == null || m.t <= left)) apply(m.s, m.t, span(m.s, 1.5));
  // leaving: a step for it plays out first, and the picture stays for it
  let hold = 0;
  if (left != null && last) {
    hold = span(last, 2);
    if (last.to != null) { const { values } = valuesOf(last.to); for (const mine of lines.values()) for (const [k, v] of Object.entries(values)) mine[k]?.go(left, v, hold); }
    apply(last, left, hold);
  }

  // being here. With no step for it a picture gathers in: brighter, and its particles finding their places.
  // A step that does the arriving leaves the particles where it puts them, and only lets the picture become visible.
  const p0 = back ? fin(back.presence, 0, 0, 1) : 0, l0 = back ? fin(back.loose, 0, 0, 1) : own ? 0 : 1;
  const on = left == null ? t : left;
  let presence = own ? ease(on / OWN_FADE) : 1 - (1 - p0) * Math.exp(-GATHER * on);
  let loose = l0 * Math.exp(-GATHER * on);
  if (left != null && t > left + hold) { const k = Math.exp(-LOOSEN * (t - left - hold)); presence *= k; loose = 1 - (1 - loose) * k; }

  const out: Now = { presence, loose, scale: scale.at(t), mist: mist.at(t), layers: {} };
  for (const l of layers) {
    const mine = lines.get(l.id)!, knobs: Record<string, number> = {};
    for (const k of knobNames(l)) knobs[k] = mine[k].at(t);
    out.layers[l.id] = { alpha: mine.alpha.at(t), size: mine.size.at(t), density: mine.density.at(t), speed: mine.speed.at(t), phase: fin(back?.layers?.[l.id]?.phase, 0, 0, 1e9) + mine.speed.sum(t), colour: [mine.r.at(t), mine.g.at(t), mine.b.at(t)], knobs };
  }
  return out;
}

/**
 * Which frame a scene is in at a moment, and the frame change that led there: when it began and how long
 * the particles take to travel. A scene starts in its first frame. Steps that name a frame change it.
 */
export function frameAt(scene: Scene, t: number, when: When = {}): { frame: string; since: number; over: number } {
  const frames = framesOf(scene), { steps } = sane(scene);
  let out = { frame: frames[0].id, since: 0, over: 0 };
  if (when.calm) return out;
  const left = typeof when.left === 'number' && Number.isFinite(when.left) && when.left <= t ? Math.max(0, when.left) : null;
  const changes = steps.filter((s) => typeof s.frame === 'string' && frames.some((f) => f.id === s.frame))
    .map((s, i) => ({ s, i, t: s.at === 'start' ? 0 : s.at === 'end' ? (left == null ? Infinity : left) : due(s, when.words) }))
    .sort((a, b) => a.t - b.t || a.i - b.i);
  for (const c of changes) if (c.t <= fin(t, 0, 0, 1e7) && (left == null || c.t <= left)) out = { frame: c.s.frame!, since: c.t, over: span(c.s, 2) };
  return out;
}

/** The moments of a picture worth looking at, in order: arriving, around each step, at rest, leaving. Each is a time to ask `at` for. */
export function moments(scene: Scene, words?: number[] | null): { label: string; t: number; left?: number }[] {
  const { steps } = sane(scene);
  const first = steps.find((s) => s.at === 'start'), last = steps.find((s) => s.at === 'end');
  const arriving = first && first.from != null ? span(first, 2) : 3.2;
  const out: { label: string; t: number; left?: number }[] = [{ label: 'arriving', t: arriving * 0.45 }, { label: 'arrived', t: arriving + 0.5 }];
  steps.filter((s) => s.at !== 'start' && s.at !== 'end').slice(0, 3).forEach((s, k) => {
    const when = due(s, words), len = span(s, 1.5);
    out.push({ label: `halfway through step ${k + 1}`, t: when + len * 0.5 }, { label: `after step ${k + 1}`, t: when + len + 0.3 });
  });
  out.sort((a, b) => a.t - b.t);
  const rest = out[out.length - 1].t + 1.6;
  out.push({ label: 'a moment later, to show how it moves at rest', t: rest });
  out.push({ label: 'leaving', t: rest + (last ? span(last, 2) * 0.5 : 0.35), left: rest });
  return out;
}

// ---------- what a scene may say ----------
// The Studio's AI writes scenes. Whatever it gives is kept only in the forms above.

const num = (v: unknown, lo: number, hi: number) => (typeof v === 'number' && Number.isFinite(v) ? Math.max(lo, Math.min(hi, v)) : undefined);
export const isColour = (c: unknown): c is string => c === 'spectrum' || /^#[0-9a-f]{6}$/i.test(String(c || ''));
/** Knobs as given: the standard ones, each within what the engine expects, and up to a dozen of a written behaviour's own. */
export function cleanKnobs(k: unknown): Record<string, number> {
  const out: Record<string, number> = {};
  if (!k || typeof k !== 'object') return out;
  const given = k as Record<string, unknown>;
  for (const name of Object.keys(KNOBS)) { const v = name === 'scatter' || name === 'fall' || name === 'drawn' ? num(given[name], 0, 1) : num(given[name], -3, 3); if (v != null) out[name] = v; }
  let own = 0;
  for (const name of Object.keys(given)) { if (name in KNOBS || !CUSTOM.test(name) || own >= 12) continue; const v = num(given[name], -100, 100); if (v != null) { out[name] = v; own++; } }
  return out;
}
/** The values a step may give a layer: how it looks, and its knobs. */
export function cleanValues(v: unknown): Record<string, unknown> | null {
  if (!v || typeof v !== 'object') return null;
  const g = v as Record<string, unknown>, out: Record<string, unknown> = {};
  const size = num(g.size, 0.2, 4), alpha = num(g.alpha, 0, 1), density = num(g.density, 0, 1), speed = num(g.speed, 0, 6), knobs = cleanKnobs(g.knobs);
  if (size != null) out.size = size; if (alpha != null) out.alpha = alpha; if (density != null) out.density = density; if (speed != null) out.speed = speed;
  if (isColour(g.color) && g.color !== 'spectrum') out.color = g.color;
  if (Object.keys(knobs).length) out.knobs = knobs;
  return Object.keys(out).length ? out : null;
}
/** Steps as given, keeping only what a step can be: at most one for arriving and one for leaving, and a dozen in all. */
export function cleanSteps(steps: unknown, layerIds: string[]): Step[] {
  const out: Step[] = [];
  for (const raw of Array.isArray(steps) ? steps.slice(0, 24) : []) {
    if (!raw || typeof raw !== 'object' || out.length >= 12) continue;
    const st = raw as Record<string, any>;
    const when = st.at === 'start' || st.at === 'end' ? st.at : typeof st.at === 'number' ? num(st.at, 0, 600) : st.at && typeof st.at === 'object' && num(st.at.word, 0, 400) != null ? { word: Math.round(num(st.at.word, 0, 400)!) } : null;
    if (when == null || ((when === 'start' || when === 'end') && out.some((o) => o.at === when))) continue;
    const step: Step = { at: when, over: num(st.over, 0, 30) ?? 1.5 };
    const set = (v: unknown) => (typeof v === 'string' && v in SETS ? v : cleanValues(v));
    if (when === 'start' && st.from != null) { const from = set(st.from); if (from) step.from = from; }
    if (when === 'end' && st.to != null) { const to = set(st.to); if (to) step.to = to; }
    const layers: Record<string, unknown> = {};
    if (st.layers && typeof st.layers === 'object') for (const id of layerIds) { const v = cleanValues(st.layers[id]); if (v) layers[id] = v; }
    if (Object.keys(layers).length) step.layers = layers;
    if (typeof st.frame === 'string' && /^[a-z0-9-]{1,40}$/.test(st.frame)) step.frame = st.frame;
    const scale = num(st.scale, 0.3, 2.5); if (scale != null) step.scale = scale;
    const mist = num(st.mist, 0, 1); if (mist != null) step.mist = mist;
    if (step.from || step.to || step.layers || step.frame || step.scale != null || step.mist != null) out.push(step);
  }
  return out;
}

// ---------- tokens: where the text meets the voice ----------
// A page's text carries marks (see @dotwork/content). Read as a run of word tokens, each token
// knows which animation is marked on it. That, and when each token is spoken, is all that is needed to
// say when every animation arrives.

/** An animation arriving on a line: which one, at which word of the line (-1: as the line begins), and how many words it is marked on. */
export interface Arrival { picture: string; word: number; count: number }
/** A page read as lines: which of its lines are read aloud (by their place in the text), and for each of those, the animations that arrive on it, in order. */
export interface Reading { rows: number[]; arrivals: Arrival[][] }

const wordsIn = (text: string) => text.split(/\s+/).filter(Boolean).length;
/**
 * Reads a page's marked text. `drawn` says whether an animation has anything to show yet; one that has not does not arrive.
 * An animation marked on words arrives at its first word. One with a line of its own arrives as the read line before it begins.
 */
export function readingOf(lines: string[], drawn: (id: string) => boolean = () => true): Reading {
  const rows: number[] = [], arrivals: Arrival[][] = [], waiting: string[] = [];
  lines.forEach((line, i) => {
    const own = pictureOf(line);
    if (own) { if (drawn(own)) { if (arrivals.length) arrivals[arrivals.length - 1].push({ picture: own, word: -1, count: 0 }); else waiting.push(own); } return; }
    if (!isRead(line)) return;
    const here: Arrival[] = waiting.splice(0).map((picture) => ({ picture, word: -1, count: 0 }));       // a picture before any words arrives with the first of them
    // the line as it is read, cut into tokens (runs of letters between spaces); an animation is on every token its mark touches
    const spans = new Map<string, [number, number]>();
    let text = '';
    for (const p of pieces(line)) {
      if (p.anim && drawn(p.anim) && p.text.trim()) { const lead = p.text.length - p.text.trimStart().length, had = spans.get(p.anim); spans.set(p.anim, [had ? had[0] : text.length + lead, text.length + p.text.trimEnd().length]); }
      text += p.text;
    }
    const tokens = [...text.matchAll(/\S+/g)].map((m) => [m.index!, m.index! + m[0].length]);
    const seen = new Map<string, Arrival>();
    for (const [id, [from, to]] of spans) {
      const first = tokens.findIndex(([, e]) => e > from), last = tokens.length - 1 - [...tokens].reverse().findIndex(([st]) => st < to);
      if (first >= 0 && last >= first) seen.set(id, { picture: id, word: first, count: last - first + 1 });
    }
    here.push(...seen.values());
    rows.push(i); arrivals.push(here);
  });
  arrivals.forEach((list) => list.sort((a, b) => a.word - b.word));
  return { rows, arrivals };
}
/**
 * Which animation is on, part-way through a line: `said` words of it have been spoken.
 * `before` is the one that was on as the line began. Also how far the reading is through each animation's own words.
 */
export function pictureAt(onLine: Arrival[], said: number, before: string | null): { picture: string | null; progress: Record<string, number> } {
  let picture = before;
  const progress: Record<string, number> = {};
  for (const a of onLine) {
    if (a.word < said) picture = a.picture;
    if (a.word >= 0) progress[a.picture] = Math.max(0, Math.min(1, (said - a.word) / Math.max(1, a.count)));
  }
  return { picture, progress };
}
/** Which animation is on once each read line has been read through: what a reader sees who is reading by hand. */
export function onAfter(arrivals: Arrival[][]): (string | null)[] {
  let on: string | null = null;
  return arrivals.map((list) => { if (list.length) on = list[list.length - 1].picture; return on; });
}
/** When each word of an animation's own words is spoken, in seconds after its first: what a step on a word needs. Null if the line has not been timed. */
export function wordClock(a: Arrival, lineWords: number[] | null | undefined): number[] | null {
  if (a.word < 0 || !lineWords || typeof lineWords[a.word] !== 'number') return null;
  return lineWords.slice(a.word, a.word + a.count).map((x) => x - lineWords[a.word]);
}

// ---------- a page's clock as a source of time ----------

/** A read line on the page's clock: when it starts, how long it takes, how many words it has, and when each is spoken if that is known. */
export interface Spoken { start: number; dur: number; words: number; spoken?: number[] | null }
/** A picture's place on a page's clock: when it arrives, and when each of its own words is spoken after that. */
export interface Cue { picture: string; at: number; words: number[] | null }

/**
 * When each picture of a page arrives, on the page's clock, in the order they arrive.
 * A picture pinned to words arrives as its first word is spoken: at the recording's time for that word if the
 * line has been timed, otherwise spread evenly through the line as the words light up.
 */
export function scheduleOf(arrivals: Arrival[][], lines: Spoken[]): Cue[] {
  const out: (Cue & { n: number })[] = [];
  arrivals.forEach((list, row) => {
    const line = lines[row]; if (!line) return;
    const timed = line.spoken && line.spoken.length === line.words ? line.spoken : null;
    for (const a of list) {
      const at = a.word < 0 ? line.start : timed && typeof timed[a.word] === 'number' ? timed[a.word] : line.start + (a.word / Math.max(1, line.words)) * Math.max(line.dur * 0.4, line.dur - 0.9);
      out.push({ picture: a.picture, at: fin(at, line.start, 0), words: timed ? wordClock(a, timed) : null, n: out.length });
    }
  });
  return out.sort((a, b) => a.at - b.at || a.n - b.n).map(({ n, ...cue }) => cue);
}
/**
 * Where every picture is on its own clock when the page's clock reads `clock`: null before it arrives;
 * otherwise seconds since it did, and, once the next picture has arrived, when on its own clock it began to leave.
 * One picture is on at a time: each leaves as the next arrives.
 */
export function playingAt(schedule: Cue[], clock: number): { picture: string; t: number | null; left: number | null }[] {
  return schedule.map((cue, i) => {
    const next = schedule[i + 1];
    return { picture: cue.picture, t: clock >= cue.at ? clock - cue.at : null, left: next && clock >= next.at ? next.at - cue.at : null };
  });
}
