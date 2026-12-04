// Pure Canvas 2D renderer for `plugin: poster-canvas/v1` (LayerThing Poster — zero shader!).
// Drives columns, weight, tracking, casing, rules, seeded accent picks, custom words, and tap word-set swap.

import type { CanvasEngine, RenderFrameInput } from './types.js';
import { flatParamsFromPass } from './utils.js';

const DEFAULT_SETS: readonly [readonly string[], readonly string[]] = [
  ['look', 'dial', 'roll', 'lock', 'spice', 'board', 'canvas', 'state'],
  ['turn', 'tune', 'try', 'keep', 'mix', 'place', 'draw', 'move'],
];

function fnv1a32(str: string): number {
  let h = 2166136261;
  for (let i = 0; i < str.length; i++) {
    h ^= str.charCodeAt(i);
    h = Math.imul(h, 16777619);
  }
  return h >>> 0;
}

function makeDice(seed: string): () => number {
  let state = fnv1a32(`${seed}:accent`) || 0x9e3779b9;
  return () => {
    state = (state + 0x6d2b79f5) >>> 0;
    let t = Math.imul(state ^ (state >>> 15), 1 | state);
    t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}

function applyCase(word: string, casing: string): string {
  if (!word) return '';
  if (casing === 'upper') return word.toUpperCase();
  if (casing === 'title') return word[0].toUpperCase() + word.slice(1).toLowerCase();
  return word.toLowerCase();
}

export function createPosterCanvasEngine(
  canvas: HTMLCanvasElement,
  onTrigger?: (inputId: string) => void
): CanvasEngine {
  const ctx = canvas.getContext('2d');
  if (!ctx) throw new Error('2D context unavailable for Poster canvas');

  let disposed = false;
  const onClick = () => onTrigger?.('tap');
  canvas.addEventListener('click', onClick);

  return {
    kind: 'plugin:poster-canvas/v1',
    stages: ['final'],
    render({ pass, width, height, text }: RenderFrameInput) {
      if (disposed || width <= 0 || height <= 0) return;
      const rw = Math.round(width);
      const rh = Math.round(height);
      if (canvas.width !== rw || canvas.height !== rh) {
        canvas.width = rw;
        canvas.height = rh;
      }

      const p = flatParamsFromPass(pass);
      const paper = String(p.paper ?? '#f4f1ea');
      const ink = String(p.ink ?? '#1b1a1f');
      const accent = String(p.accent ?? '#e8452c');
      const columns = Math.max(1, Math.min(4, Math.round(Number(p.columns ?? 2))));
      const weight = Math.max(100, Math.min(900, Math.round(Number(p.weight ?? 800))));
      const tracking = Number(p.tracking ?? -0.03);
      const casing = String(p.casing ?? 'upper');
      const rules = p.rules === undefined ? true : Boolean(p.rules);
      const seed = String(p.seed ?? 'a1');
      const wordSetIdx = Number(p.set ?? 0) >= 0.5 ? 1 : 0;

      const customWords = (text ?? '')
        .split(/[,\n]+/)
        .map((s) => s.trim())
        .filter(Boolean);
      const words = customWords.length > 0 ? customWords : DEFAULT_SETS[wordSetIdx];

      ctx.save();
      ctx.fillStyle = paper;
      ctx.fillRect(0, 0, rw, rh);

      const pad = Math.round(Math.min(rw, rh) * 0.065);
      const colGap = Math.round(pad * 0.6);
      const rows = Math.max(1, Math.ceil(words.length / columns));
      const innerW = Math.max(16, rw - pad * 2);
      const innerH = Math.max(16, rh - pad * 2);
      const cellW = (innerW - colGap * (columns - 1)) / columns;
      const cellH = innerH / rows;
      const rulePx = Math.max(1.5, Math.round(rw / 360));
      const nextRand = makeDice(seed);

      ctx.textBaseline = 'middle';
      ctx.textAlign = 'left';

      for (let i = 0; i < words.length; i++) {
        const col = i % columns;
        const row = Math.floor(i / columns);
        const x = pad + col * (cellW + colGap);
        const y = pad + row * cellH;

        if (rules) {
          ctx.fillStyle = ink;
          ctx.fillRect(x, y, cellW, rulePx);
        }

        const label = applyCase(words[i], casing);
        const useAccent = nextRand() < 0.3;
        ctx.fillStyle = useAccent ? accent : ink;

        let fontSize = Math.min(cellH * 0.62, cellW * 0.42);
        const fontFamily = '"Geist", "Inter", -apple-system, BlinkMacSystemFont, sans-serif';
        ctx.font = `${weight} ${Math.round(fontSize)}px ${fontFamily}`;

        // Measure with letter-spacing approximation and shrink to fit cell cleanly
        const letterExtra = tracking * fontSize * Math.max(0, label.length - 1);
        const measured = ctx.measureText(label).width + letterExtra;
        if (measured > cellW * 0.96 && measured > 0) {
          fontSize = (fontSize * cellW * 0.96) / measured;
          ctx.font = `${weight} ${Math.max(10, Math.round(fontSize))}px ${fontFamily}`;
        }

        const midY = y + cellH * 0.54;
        if (Math.abs(tracking) < 0.002) {
          ctx.fillText(label, x, midY);
        } else {
          let cursor = x;
          const stepExtra = tracking * fontSize;
          for (const ch of label) {
            ctx.fillText(ch, cursor, midY);
            cursor += ctx.measureText(ch).width + stepExtra;
          }
        }
      }

      ctx.restore();
    },
    dispose() {
      if (disposed) return;
      disposed = true;
      canvas.removeEventListener('click', onClick);
    },
  };
}
