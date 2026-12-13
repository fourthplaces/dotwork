// Shared helpers for the motion modules (internal).
export const TAU = Math.PI * 2;

export const rngOf = (seed) => {
  let s = seed >>> 0;
  return () => {
    s = (s + 0x6d2b79f5) >>> 0;
    let t = s;
    t = Math.imul(t ^ (t >>> 15), t | 1);
    t ^= t + Math.imul(t ^ (t >>> 7), t | 61);
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
};

// True when a world point projects within the frame margins.
export const makeInside = ({ cx: CX, cy: CY, focal: F, width, height }) =>
  (X, Y, Z) => { const s = F / (F + Z + 32); const x = CX + X * s, y = CY + Y * s; return x > 26 && x < width - 26 && y > 26 && y < height - 46; };
