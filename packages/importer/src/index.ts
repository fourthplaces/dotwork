// Reads a PDF exported from the tablet and turns each PDF page into a draft book page:
// a title, the text as lines, and any sketches cut out as images.
//
// The tablet's PDFs carry real text (typed on the tablet), so text is read directly.
// Sketches are drawn strokes, so each page is also rendered and whatever ink is left
// once the text is covered up is treated as a sketch.
import { createCanvas } from '@napi-rs/canvas';
import { getDocument } from 'pdfjs-dist/legacy/build/pdf.mjs';

export { drawPoints, readImage, renderScene, traceSketch, type Layer, type Scene, type Stroke } from './trace.ts';

export interface ImportedSketch {
  /** PNG bytes, cropped to the sketch. */
  png: Uint8Array;
  width: number;
  height: number;
  /** The reading line this sketch comes after: where it sits in the text. */
  afterLine: number;
}

export interface ImportedPage {
  /** 1-based page number in the PDF. */
  number: number;
  /** Empty when the page has no text. */
  title: string;
  /** The text as reading lines. The first is the title. */
  lines: string[];
  sketches: ImportedSketch[];
  /** True when the page has no text and no drawing. */
  blank: boolean;
}

interface TextRow { y: number; x: number; h: number; text: string; }
interface Box { x0: number; y0: number; x1: number; y1: number; }

const SCALE = 2;            // render at twice the PDF's point size
const PAPER = 232;          // lighter than this counts as paper
const GAP = 46;             // rendered pixels of empty paper that separate two sketches
const MIN_INK = 500;        // dark pixels below this are specks, not a sketch
const MIN_SIDE = 60;        // sketches smaller than this on either side are ignored

/** Groups the PDF's text pieces into rows, top to bottom. */
function rowsOf(items: any[]): TextRow[] {
  const rows: TextRow[] = [];
  for (const it of items) {
    if (typeof it.str !== 'string') continue;
    const y = it.transform[5], x = it.transform[4], h = it.height || Math.abs(it.transform[3]) || 0;
    let row = rows.find((r) => Math.abs(r.y - y) < Math.max(2, h * 0.4));
    if (!row) { row = { y, x, h, text: '' }; rows.push(row); }
    if (row.text && !row.text.endsWith(' ') && !it.str.startsWith(' ') && x > row.x) row.text += '';
    row.text += it.str;
    row.h = Math.max(row.h, h);
    row.x = Math.min(row.x, x);
  }
  for (const r of rows) r.text = r.text.replace(/\s+/g, ' ').trim();
  return rows.filter((r) => r.text).sort((a, b) => b.y - a.y);
}

const ENDS = /[.!?…:;"”’)\]]$/;

/** Turns rows into reading lines: paragraphs are rejoined, then split into sentences. */
export function linesFrom(rows: { y: number; h: number; text: string }[]): string[] {
  if (!rows.length) return [];
  const out: string[] = [];
  const title = rows[0].text;
  const body = rows.slice(1);
  out.push(title);
  if (!body.length) return out;
  // paragraphs: a larger than usual gap between rows starts a new one
  const gaps = body.slice(1).map((r, i) => body[i].y - r.y).filter((g) => g > 0).sort((a, b) => a - b);
  const usual = gaps.length ? gaps[Math.floor(gaps.length / 2)] : 0;
  const paras: string[][] = [[]];
  body.forEach((r, i) => {
    if (i > 0 && usual > 0 && body[i - 1].y - r.y > usual * 1.45) paras.push([]);
    paras[paras.length - 1].push(r.text);
  });
  for (const p of paras) {
    if (!p.length) continue;
    // verse: every row is short and none runs to the edge, so keep the author's line breaks
    const longest = Math.max(...body.map((r) => r.text.length));
    const verse = p.length > 1 && p.every((t) => t.length < Math.max(46, longest * 0.72));
    if (verse) { out.push(...p); continue; }
    const joined = p.join(' ').replace(/\s+/g, ' ').trim();
    const parts = joined.split(/(?<=[.!?…]["”’)]?)\s+(?=["“‘(]?[A-Z0-9])/);
    for (const s of parts) if (s.trim()) out.push(s.trim());
  }
  return out;
}

const LIGATURES = ['ff', 'fi', 'fl', 'ffi', 'ffl'];

/**
 * The tablet's heading font drops joined letters such as "ff", leaving "Su ering".
 * Where putting one back makes a word the document's own text uses, put it back.
 */
export function mendTitle(title: string, body: string): string {
  const known = new Set(body.toLowerCase().match(/[a-z]+/g) || []);
  const words = title.split(' ');
  for (let i = 0; i < words.length - 1; i++) {
    for (const lig of LIGATURES) {
      const joined = words[i] + lig + words[i + 1];
      if (known.has(joined.toLowerCase())) { words.splice(i, 2, joined); break; }
    }
  }
  return words.join(' ');
}

function splitRuns(marks: Uint8Array, gap: number): [number, number][] {
  const runs: [number, number][] = [];
  let start = -1, last = -1;
  for (let i = 0; i < marks.length; i++) {
    if (!marks[i]) continue;
    if (start < 0) start = i;
    else if (i - last > gap) { runs.push([start, last]); start = i; }
    last = i;
  }
  if (start >= 0) runs.push([start, last]);
  return runs;
}

/** Finds the drawn areas of a rendered page, ignoring the places where text sits. */
function sketchBoxes(data: Uint8ClampedArray, w: number, h: number, text: Box[]): Box[] {
  const ink = new Uint8Array(w * h);
  for (let y = 0; y < h; y++) for (let x = 0; x < w; x++) {
    const i = (y * w + x) * 4;
    if (data[i + 3] > 40 && (data[i] + data[i + 1] + data[i + 2]) / 3 < PAPER) ink[y * w + x] = 1;
  }
  for (const b of text) {
    const x0 = Math.max(0, Math.floor(b.x0)), x1 = Math.min(w, Math.ceil(b.x1));
    const y0 = Math.max(0, Math.floor(b.y0)), y1 = Math.min(h, Math.ceil(b.y1));
    for (let y = y0; y < y1; y++) ink.fill(0, y * w + x0, y * w + x1);
  }
  const boxes: Box[] = [];
  const rowMarks = new Uint8Array(h);
  for (let y = 0; y < h; y++) { let n = 0; for (let x = 0; x < w; x++) n += ink[y * w + x]; if (n > 1) rowMarks[y] = 1; }
  for (const [y0, y1] of splitRuns(rowMarks, GAP)) {
    const colMarks = new Uint8Array(w);
    for (let x = 0; x < w; x++) { let n = 0; for (let y = y0; y <= y1; y++) n += ink[y * w + x]; if (n > 1) colMarks[x] = 1; }
    for (const [x0, x1] of splitRuns(colMarks, GAP)) {
      let count = 0;
      for (let y = y0; y <= y1; y++) for (let x = x0; x <= x1; x++) count += ink[y * w + x];
      if (count >= MIN_INK && x1 - x0 >= MIN_SIDE && y1 - y0 >= MIN_SIDE) boxes.push({ x0, y0, x1, y1 });
    }
  }
  return boxes;
}

/**
 * Reads a PDF. `onPage` is called as each page is finished, so progress can be shown
 * and pages can be saved as they arrive.
 */
export async function importPdf(
  bytes: Uint8Array,
  onPage?: (page: ImportedPage, total: number) => void | Promise<void>,
): Promise<ImportedPage[]> {
  const doc = await getDocument({ data: new Uint8Array(bytes), useSystemFonts: false, isEvalSupported: false, verbosity: 0 }).promise;
  const pages: ImportedPage[] = [];
  // a first quick pass over the text alone, so headings can be mended against every word in the document
  let everything = '';
  for (let n = 1; n <= doc.numPages; n++) {
    const c = await (await doc.getPage(n)).getTextContent();
    everything += ' ' + (c.items as any[]).map((it) => it.str || '').join(' ');
  }
  for (let n = 1; n <= doc.numPages; n++) {
    const page = await doc.getPage(n);
    const view = page.getViewport({ scale: SCALE });
    const content = await page.getTextContent();
    const rows = rowsOf(content.items as any[]);
    const lines = linesFrom(rows);
    if (lines.length) lines[0] = mendTitle(lines[0], everything);

    const w = Math.ceil(view.width), h = Math.ceil(view.height);
    const canvas = createCanvas(w, h);
    const ctx = canvas.getContext('2d');
    ctx.fillStyle = '#fff'; ctx.fillRect(0, 0, w, h);
    await page.render({ canvasContext: ctx as any, viewport: view }).promise;

    // where the text sits, in rendered pixels, with a little room around each piece
    const textBoxes: Box[] = [];
    for (const it of content.items as any[]) {
      if (typeof it.str !== 'string' || !it.str.trim()) continue;
      const [x, y] = view.convertToViewportPoint(it.transform[4], it.transform[5]);
      const hh = (it.height || Math.abs(it.transform[3])) * SCALE, ww = it.width * SCALE;
      textBoxes.push({ x0: x - 6, y0: y - hh * 1.15, x1: x + ww + 6, y1: y + hh * 0.45 });
    }
    const img = ctx.getImageData(0, 0, w, h);
    const sketches: ImportedSketch[] = [];
    for (const b of sketchBoxes(img.data, w, h, textBoxes)) {
      const pad = 18;
      const x0 = Math.max(0, b.x0 - pad), y0 = Math.max(0, b.y0 - pad);
      const cw = Math.min(w, b.x1 + pad) - x0, ch = Math.min(h, b.y1 + pad) - y0;
      const crop = createCanvas(cw, ch);
      crop.getContext('2d').drawImage(canvas, x0, y0, cw, ch, 0, 0, cw, ch);
      // where it sits in the text: count the text above it, and find the reading line that reaches that far
      const above = rows.filter((r) => view.convertToViewportPoint(0, r.y)[1] < b.y0).reduce((n, r) => n + r.text.length, 0);
      let afterLine = 0, seen = 0;
      for (let i = 0; i < lines.length; i++) { seen += lines[i].length; if (seen <= above + 2) afterLine = i; }
      sketches.push({ png: new Uint8Array(crop.toBuffer('image/png')), width: cw, height: ch, afterLine });
    }
    const out: ImportedPage = { number: n, title: lines[0] || '', lines, sketches, blank: !lines.length && !sketches.length };
    pages.push(out);
    if (onPage) await onPage(out, doc.numPages);
    page.cleanup();
  }
  await doc.destroy();
  return pages;
}

