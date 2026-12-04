// rng: seeded randomness. The same seed gives the same numbers on every
// machine, so a seed dial is all a look needs to redraw the same picture.
//
//   rng(seed, purpose?)   a stream of numbers, 0 <= x < 1: call it for the next.
//                         Give each job its own purpose ("path", "print"), so
//                         a change in how one job draws numbers leaves the
//                         others' pictures alone. rng(s, "p") is the stream
//                         roots-art called rng(s + ":p"). A stream also has:
//     .float(lo, hi)      a number from lo up to hi
//     .int(lo, hi)        a whole number from lo through hi
//     .pick(list)         one item of a list
//     .weighted(weights)  an index, chosen in proportion to its weight
//     .chance(p)          true p of the time
//     .gauss(mean, sd)    a normal sample
//     .shuffle(list)      a shuffled copy
//   rng_hash(string)      a 32-bit unsigned hash of a string
//   rng_seed()            a fresh six-letter seed (not seeded: for a new roll)
//   rng_seedFloats(seed)  the four numbers, each 0..1, that a Metal look gets for
//                         a seed dial (d.seed.x, y, z, w), bit for bit: FNV-1a
//                         over the seed's UTF-8 bytes, cut into four 16-bit
//                         parts, each over 65535 in 32-bit float. Test vectors,
//                         from the engine's seedHashIsStable test, as n / 65535:
//                           "a1"   → 17703, 46405, 4871, 2204
//                           ""     → 8997, 33826, 40164, 52210
//                           "riso" → 46718, 63593, 17439, 45595
//                         rng.test.js checks them: jsc -m libs/spices/js/rng.test.js
//
// From roots-art: lib/rng.js (string hash, mulberry32) and lib/geometry.js
// (gauss, chance). Plain ES module, no browser needed.

export function rng_hash(text) {
  const s = String(text);
  let h = 1779033703 ^ s.length;
  for (let i = 0; i < s.length; i++) {
    h = Math.imul(h ^ s.charCodeAt(i), 3432918353);
    h = (h << 13) | (h >>> 19);
  }
  return h >>> 0;
}

export function rng(seed, purpose) {
  let a = rng_hash(purpose === undefined ? seed : `${seed}:${purpose}`);
  // mulberry32
  const next = () => {
    a = (a + 0x6d2b79f5) | 0;
    let t = Math.imul(a ^ (a >>> 15), 1 | a);
    t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
  next.float = (lo = 0, hi = 1) => lo + (hi - lo) * next();
  next.int = (lo, hi) => Math.floor(next.float(lo, hi + 1));
  next.pick = (list) => list[Math.floor(next() * list.length)];
  next.weighted = (weights) => {
    const total = weights.reduce((s, w) => s + w, 0);
    let r = next() * total;
    for (let i = 0; i < weights.length; i++) if ((r -= weights[i]) < 0) return i;
    return weights.length - 1;
  };
  next.chance = (p) => next() < p;
  next.gauss = (mean = 0, sd = 1) => {
    let u = 0, v = 0;
    while (u === 0) u = next();
    while (v === 0) v = next();
    return mean + sd * Math.sqrt(-2 * Math.log(u)) * Math.cos(2 * Math.PI * v);
  };
  next.shuffle = (list) => {
    const out = list.slice();
    for (let i = out.length - 1; i > 0; i--) {
      const j = Math.floor(next() * (i + 1));
      [out[i], out[j]] = [out[j], out[i]];
    }
    return out;
  };
  return next;
}

const LETTERS = "abcdefghjkmnpqrstuvwxyz23456789";

export function rng_seed() {
  let s = "";
  for (let i = 0; i < 6; i++) s += LETTERS[Math.floor(Math.random() * LETTERS.length)];
  return s;
}

// The seed's UTF-8 bytes, without TextEncoder, so this runs anywhere.
function rng_utf8_(text) {
  const out = [];
  for (const ch of String(text)) {
    const c = ch.codePointAt(0);
    if (c < 0x80) out.push(c);
    else if (c < 0x800) out.push(0xc0 | (c >> 6), 0x80 | (c & 63));
    else if (c < 0x10000) out.push(0xe0 | (c >> 12), 0x80 | ((c >> 6) & 63), 0x80 | (c & 63));
    else out.push(0xf0 | (c >> 18), 0x80 | ((c >> 12) & 63), 0x80 | ((c >> 6) & 63), 0x80 | (c & 63));
  }
  return out;
}

// Engine/Sources/LayerThingEngine/MetalSource.swift, seedFloats.
export function rng_seedFloats(seed) {
  let h = 0xcbf29ce484222325n;
  for (const b of rng_utf8_(seed)) h = BigInt.asUintN(64, (h ^ BigInt(b)) * 0x100000001b3n);
  const part = (shift) => Math.fround(Number((h >> shift) & 0xffffn) / 65535);
  return [part(0n), part(16n), part(32n), part(48n)];
}
