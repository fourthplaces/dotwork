// Timing the words. Given a recording and the page's text, a speech service says when each word is
// spoken (this is called forced alignment). The Reader then lights each word, and moves to each line,
// on the author's voice. The service is ElevenLabs; it is the only file that knows that, so another
// can take its place. Without a key, pages still play: lines are spread across the recording by length.
import { isRead, plain } from '@dotwork/content';

export interface LineTiming { start: number; end: number; /** When each word of the line begins, in seconds. */ words: number[] }
/** Timings for one recording read against one text. `for` is that text: if the page's words change, the timings no longer fit and are not used. */
export interface Timings { for: string; lines: (LineTiming | null)[] }

export const canAlign = () => !!process.env.ELEVENLABS_API_KEY;
const spoken = (line: string) => (isRead(line) ? plain(line).replace(/\s+/g, ' ').trim() : '');
/** What the timings were made for: the words as they are read, line by line. */
export const textOf = (lines: string[]) => lines.map(spoken).join('\n');

/**
 * The timings laid onto the page's lines as they now stand: one entry for each line, null for a line that is not read.
 * Timings are kept against the words as read, so marks, and lines that are not read (a rabbit, a picture), can come
 * and go without the timings going stale. Null if the words themselves have changed.
 */
export function layOnto(timings: Timings | null | undefined, lines: string[]): (LineTiming | null)[] | null {
  if (!timings || typeof timings.for !== 'string' || !Array.isArray(timings.lines)) return null;
  const was = timings.for.split('\n');
  if (was.length !== timings.lines.length) return null;
  const read = was.map((text, i) => ({ text, timing: timings.lines[i] })).filter((x) => x.text !== '');
  const now = lines.map(spoken), said = now.filter(Boolean);
  if (said.length !== read.length || said.some((text, i) => text !== read[i].text)) return null;
  let k = 0;
  return now.map((text) => (text ? read[k++].timing : null));
}
/** Whether these timings still fit these lines. */
export function fits(timings: Timings | null | undefined, lines: string[]): timings is Timings { return layOnto(timings, lines) != null; }

/**
 * Puts the service's words back onto the page's lines. The service may cut words differently (at a
 * hyphen, a dash, punctuation), so words are matched by counting letters, not by counting words.
 */
export function ontoLines(lines: string[], heard: { text: string; start: number; end: number }[]): (LineTiming | null)[] {
  const solid = (s: string) => s.replace(/\s+/g, '').length;
  // every word of the page, with how many letters come before it
  const ours: { line: number; from: number; to: number; start: number | null; end: number }[] = [];
  let count = 0;
  lines.forEach((line, i) => { for (const w of spoken(line).split(' ').filter(Boolean)) { ours.push({ line: i, from: count, to: count + solid(w), start: null, end: 0 }); count += solid(w); } });
  let at = 0, k = 0;
  for (const h of heard) {
    const n = solid(h.text);
    if (!n) continue;
    while (k < ours.length - 1 && ours[k].to <= at) k++;
    const w = ours[k];
    if (w) { if (w.start == null) w.start = h.start; w.end = Math.max(w.end, h.end); }
    at += n;
  }
  return lines.map((_, i) => {
    const words = ours.filter((w) => w.line === i && w.start != null);
    if (!words.length) return null;
    return { start: words[0].start!, end: words[words.length - 1].end, words: words.map((w) => +w.start!.toFixed(3)) };
  });
}

/** Asks the service when each word of these lines is spoken in this recording. */
export async function align(audio: Uint8Array, name: string, lines: string[]): Promise<Timings> {
  const key = process.env.ELEVENLABS_API_KEY;
  if (!key) throw new Error('No speech service is connected. Set ELEVENLABS_API_KEY on the server to time the words.');
  const form = new FormData();
  form.append('file', new Blob([audio as BlobPart]), name);
  form.append('text', textOf(lines));
  const res = await fetch((process.env.ELEVENLABS_BASE_URL || 'https://api.elevenlabs.io') + '/v1/forced-alignment', { method: 'POST', headers: { 'xi-api-key': key }, body: form });
  if (!res.ok) {
    const said = await res.text().catch(() => '');
    throw new Error(res.status === 401 ? 'The speech service did not accept the key in ELEVENLABS_API_KEY.' : `The speech service answered ${res.status}. ${said.slice(0, 200)}`);
  }
  const out = (await res.json()) as { words?: { text: string; start: number; end: number }[] };
  const timed = ontoLines(lines, out.words ?? []);
  if (!timed.some(Boolean)) throw new Error('The speech service found none of the page\'s words in the recording.');
  return { for: textOf(lines), lines: timed };
}
