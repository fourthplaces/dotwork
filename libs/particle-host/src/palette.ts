// Pure palette utilities for particle Books (zero DOM, zero studio coupling).

export type PaletteColour = {
  id: string;
  name: string;
  hex: string;
};

export const DEFAULT_PALETTE: PaletteColour[] = [
  { id: 'snow', name: 'Snow', hex: '#f5f2ea' },
  { id: 'earth', name: 'Earth', hex: '#c49a6c' },
  { id: 'water', name: 'Water', hex: '#6fb7ff' },
  { id: 'leaf', name: 'Leaf', hex: '#68d4a2' },
  { id: 'ember', name: 'Ember', hex: '#f08242' },
  { id: 'rose', name: 'Rose', hex: '#eb5e7c' },
  { id: 'gold', name: 'Gold', hex: '#f2ca4e' },
  { id: 'violet', name: 'Violet', hex: '#a682f5' },
  { id: 'mist', name: 'Mist', hex: '#cddcf2' },
  { id: 'pine', name: 'Pine', hex: '#287a4e' },
  { id: 'sky', name: 'Sky', hex: '#3b649c' },
  { id: 'shadow', name: 'Shadow', hex: '#2a2e42' },
];

/** Expand a single #hex colour into the 5-stop shaded ramp expected by particle-shapes holds. */
export function makeShadedPalette(hex: string): [string, string, string, string, string] {
  const clean = String(hex || '#e8c47a').replace('#', '');
  const full = clean.length === 3 ? clean.split('').map((c) => c + c).join('') : clean.padStart(6, '0');
  const n = parseInt(full, 16) || 0xe8c47a;
  const r = (n >> 16) & 255;
  const g = (n >> 8) & 255;
  const b = n & 255;
  const mix = (k: number, target: number) => {
    const ch = (c: number) =>
      Math.max(0, Math.min(255, Math.round(c + (target - c) * k)))
        .toString(16)
        .padStart(2, '0');
    return `#${ch(r)}${ch(g)}${ch(b)}`;
  };
  return [mix(0.58, 12), mix(0.28, 18), `#${full}`, mix(0.35, 245), mix(0.7, 255)];
}
