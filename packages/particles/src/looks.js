// The looks the picture can take. Moved as-is from the first single-file Reader.
// =====================================================================
// Variations. Three dials, mixed freely:
//   WORLD how the picture is laid out (through the sphere, or on it)
//   CAST  who lives in the dream
//   FIG   how their bodies are drawn (all particles, arranged differently)
//   ART   the colours and the dust around the sphere
// =====================================================================
// wrap: 1 = the world is wrapped around a sphere   R0: that sphere's size   sign: -1 = standing on the inside
// relief: how tall the land rises   stack: terraces   wheel: six small copies   hole: how far the dust stands back
var LAYS = [
  { id: 'lens',    name: 'Lens',          wrap: 0, R0: 1.0,  sign: 1,  relief: 0.5,  stack: 0,    wheel: 0, hole: 1,    zm: 1 },
  { id: 'planet',  name: 'Planet',        wrap: 1, R0: 1.0,  sign: 1,  relief: 0.5,  stack: 0,    wheel: 0, hole: 1.42, zm: 0.8 },
  { id: 'hollow',  name: 'Hollow',        wrap: 1, R0: 0.97, sign: -1, relief: 0.5,  stack: 0,    wheel: 0, hole: 1,    zm: 1 },
  { id: 'little',  name: 'Little planet', wrap: 1, R0: 0.42, sign: 1,  relief: 0.35, stack: 0,    wheel: 0, hole: 1,    zm: 1 },
  { id: 'terrace', name: 'Terraces',      wrap: 0, R0: 1.0,  sign: 1,  relief: 0.5,  stack: 0.7,  wheel: 0, hole: 1,    zm: 1 },
  { id: 'wheel',   name: 'Wheel',         wrap: 0, R0: 1.0,  sign: 1,  relief: 0.5,  stack: 0,    wheel: 1, hole: 1,    zm: 1 }
];
var NUML = ['wrap', 'R0', 'sign', 'relief', 'stack', 'wheel', 'hole', 'zm'];
var CASTS = [
  { id: 'forest',  name: 'Forest',  who: [1, 3, 4, 5, 6] },          // conifers, walker, birds, stag, doe
  { id: 'plains',  name: 'Horses',  who: [1, 3, 4, 7, 8] },
  { id: 'savanna', name: 'Savanna', who: [2, 3, 4, 9, 10, 11] },     // acacias, elephant, calf, giraffe
  { id: 'north',   name: 'North',   who: [1, 3, 12, 13] },           // bear, wolf
  { id: 'herd',    name: 'Herd',    who: [1, 3, 4, 15] },            // six deer crossing
  { id: 'whale',   name: 'Whale',   who: [1, 3, 6, 16] },            // a whale in the sky
  { id: 'bison',   name: 'Bison',   who: [2, 3, 4, 17, 18] },
  { id: 'alone',   name: 'Fox',     who: [1, 3, 14] },               // the walker, and a fox following
  { id: 'all',     name: 'Everyone', who: [1, 3, 4, 5, 8, 11, 14, 16] }
];
// scale: body thickness   hollow: 1 = particles only on the surface   jitter: shimmer
// beads: gathers particles into rings   sparse: share of particles shown   fsize / falpha: their size and brightness
var FIGS = [
  { id: 'solid',  name: 'Solid',   scale: 1.0,  hollow: 0, jitter: 0,   beads: 0, sparse: 1,    fsize: 1.0, falpha: 1.0 },
  { id: 'glass',  name: 'Glass',   scale: 1.0,  hollow: 1, jitter: 0,   beads: 0, sparse: 1,    fsize: 0.9, falpha: 0.8 },
  { id: 'line',   name: 'Line',    scale: 0.14, hollow: 0, jitter: 0,   beads: 0, sparse: 1,    fsize: 1.1, falpha: 0.9 },
  { id: 'stars',  name: 'Stars',   scale: 1.0,  hollow: 1, jitter: 0,   beads: 0, sparse: 0.1,  fsize: 2.8, falpha: 1.3 },
  { id: 'smoke',  name: 'Smoke',   scale: 1.5,  hollow: 0, jitter: 1.2, beads: 0, sparse: 1,    fsize: 0.9, falpha: 0.55 },
  { id: 'ribs',   name: 'Ribs',    scale: 1.0,  hollow: 1, jitter: 0,   beads: 1, sparse: 1,    fsize: 0.9, falpha: 0.9 },
  { id: 'aura',   name: 'Aura',    scale: 1.9,  hollow: 1, jitter: 0.3, beads: 0, sparse: 0.55, fsize: 0.8, falpha: 0.7 },
  { id: 'slim',   name: 'Slender', scale: 0.55, hollow: 0, jitter: 0,   beads: 0, sparse: 1,    fsize: 0.95, falpha: 1.0 },
  { id: 'orbs',   name: 'Orbs',    scale: 1.0,  hollow: 0, jitter: 0.2, beads: 0, sparse: 0.16, fsize: 3.0, falpha: 0.5 },
  { id: 'ember',  name: 'Flicker', scale: 1.15, hollow: 0.5, jitter: 2.2, beads: 0, sparse: 0.5, fsize: 1.2, falpha: 0.9 }
];
var MIST  = { size: 0.017, alpha: 0.5,  loop: 0.35, arc: 2.0, scatter: 0.55, orbit: 0, density: 1.05, big: 1,   two: 1 };
var DUST  = { size: 0.019, alpha: 0.6,  loop: 0.3,  arc: 2.0, scatter: 0.5,  orbit: 0, density: 1.05, big: 0,   two: 1 };
var SWIRL = { size: 0.024, alpha: 0.42, loop: 1.0,  arc: 1.0, scatter: 0.06, orbit: 0, density: 0.9,  big: 0.4, two: 1 };
var RINGS = { size: 0.016, alpha: 0.6,  loop: 0,    arc: 1.0, scatter: 0,    orbit: 1, density: 1.05, big: 0,   two: 1 };
function art(id, name, base, c) {
  var o = { id: id, name: name, height: 0, grid: 0, square: 0, landA: 1, px: 1, rainbow: 0, spectrum: 0, spectrumOut: 0, sat: 0.4 }, k;
  for (k in base) o[k] = base[k];
  for (k in c) o[k] = c[k];
  return o;
}
// c1, c2: the dust   land / land2: the ground (land2 tints the heights)   live: the living
// water: the river   accent: the light that shows up in every thing
var ARTS = [
  // outside the sphere, every grain its own colour; inside, the colours fall into order around it. All softened toward cream.
  art('order',    'Order within', MIST, { c1: 0xfff1d6, c2: 0xfff1d6, land: 0xfff1d6, land2: 0xfff1d6, live: 0xfff1d6, water: 0xfff1d6, accent: 0xffffff, rainbow: 1, spectrum: 1, sat: 0.45, alpha: 0.55 }),
  art('rainbow',  'Rainbow',   MIST,  { c1: 0xfff1d6, c2: 0xfff1d6, land: 0xfff1d6, land2: 0xfff1d6, live: 0xfff1d6, water: 0xfff1d6, accent: 0xffffff, rainbow: 1, sat: 0.42, alpha: 0.55 }),
  art('pale',     'Paler',     MIST,  { c1: 0xfff1d6, c2: 0xfff1d6, land: 0xfff1d6, land2: 0xfff1d6, live: 0xfff1d6, water: 0xfff1d6, accent: 0xffffff, rainbow: 1, sat: 0.22, alpha: 0.55 }),
  art('vivid',    'Brighter',  MIST,  { c1: 0xfff1d6, c2: 0xfff1d6, land: 0xfff1d6, land2: 0xfff1d6, live: 0xfff1d6, water: 0xfff1d6, accent: 0xffffff, rainbow: 1, sat: 0.65, alpha: 0.55 }),
  art('spectrum', 'Spectrum',  MIST,  { c1: 0xfff1d6, c2: 0xfff1d6, land: 0xfff1d6, land2: 0xfff1d6, live: 0xfff1d6, water: 0xfff1d6, accent: 0xffffff, rainbow: 1, spectrum: 1, spectrumOut: 1, sat: 0.42, alpha: 0.55 }),
  art('gold',     'Gold',      MIST,  { c1: 0xffcf4d, c2: 0xffcf4d, land: 0xffcf4d, land2: 0xffcf4d, live: 0xffcf4d, water: 0xffcf4d, accent: 0xffcf4d }),   // one colour
  art('goldwhite', 'Gold and white', MIST, { c1: 0xffcf4d, c2: 0xfff0c4, land: 0xf4efe2, land2: 0xf4efe2, live: 0xfffaf0, water: 0xbfe0ff, accent: 0xffcf4d }),
  art('allgold',  'All gold',  MIST,  { c1: 0xffcf4d, c2: 0xfff0c4, land: 0xd9a84a, land2: 0xffe6a8, live: 0xffe9b0, water: 0xfff6dc, accent: 0xffffff, height: 1 }),
  art('moon',     'Moon',      MIST,  { c1: 0xb9c6dc, c2: 0xffffff, land: 0x8fa4c0, land2: 0xdfe8f5, live: 0xffffff, water: 0xbcd9ff, accent: 0xffffff, height: 1, alpha: 0.4 }),
  art('aurora',   'Aurora',    MIST,  { c1: 0x4ff0c0, c2: 0xa58bff, land: 0x53c9b4, land2: 0xb49cff, live: 0xeafff8, water: 0x9ad0ff, accent: 0xd4b0ff, height: 1 }),
  art('ember',    'Ember',     DUST,  { c1: 0xff7a2f, c2: 0xff3d6e, land: 0xc7603a, land2: 0xffc48a, live: 0xfff0e0, water: 0xffd27a, accent: 0xffe08a, height: 1 }),
  art('ocean',    'Ocean',     MIST,  { c1: 0x2f7bff, c2: 0x5ce1ff, land: 0x3f78d8, land2: 0x9fe6ff, live: 0xeef8ff, water: 0x7ffcff, accent: 0x9dffea, height: 1 }),
  art('rose',     'Rose',      MIST,  { c1: 0xff8fa8, c2: 0xffd9c2, land: 0xd98aa0, land2: 0xffe0d0, live: 0xffffff, water: 0xffe1ea, accent: 0xffc46b, height: 1 }),
  art('dusk',     'Dusk',      MIST,  { c1: 0x7a5cff, c2: 0xff9a6b, land: 0x7f6ad8, land2: 0xffb48a, live: 0xfff2e0, water: 0xffc9a0, accent: 0xffd27a, height: 1 }),
  art('moss',     'Moss',      DUST,  { c1: 0x9bd47a, c2: 0xe8f5a0, land: 0x5fa870, land2: 0xd8f0a0, live: 0xf7ffe8, water: 0xa8e6ff, accent: 0xffe27a, height: 1 }),
  art('prism',    'Prism',     DUST,  { c1: 0xffffff, c2: 0xdfe6ff, land: 0x35e0d0, land2: 0xff5fb0, live: 0xffffff, water: 0xffe66b, accent: 0xffffff, height: 1, alpha: 0.4 }),
  art('ink',      'Ink',       DUST,  { c1: 0x9a9a9a, c2: 0xffffff, land: 0x808080, land2: 0x808080, live: 0xffffff, water: 0xffffff, accent: 0xffffff, alpha: 0.35, landA: 0.8 }),
  art('swirl',    'Swirl',     SWIRL, { c1: 0xffcf4d, c2: 0xffcf4d, land: 0xf4efe2, land2: 0xf4efe2, live: 0xfffaf0, water: 0xbfe0ff, accent: 0xffcf4d }),
  art('halo',     'Halo',      RINGS, { c1: 0xffd98a, c2: 0xffffff, land: 0xe8dcc0, land2: 0xffffff, live: 0xffffff, water: 0xcfe6ff, accent: 0xffd98a, height: 1 }),
  art('pixel',    'Pixel',     DUST,  { c1: 0xffcf4d, c2: 0xfff0c4, land: 0xf4efe2, land2: 0xf4efe2, live: 0xffffff, water: 0x9fd4ff, accent: 0xffcf4d, grid: 0.015, square: 1, px: 1.2, size: 0.02 }),
  art('fine',     'Fine sand', DUST,  { c1: 0xffd98a, c2: 0xffffff, land: 0xf4efe2, land2: 0xffe6a8, live: 0xffffff, water: 0xcfe6ff, accent: 0xffcf4d, height: 1, px: 0.72, size: 0.011, alpha: 0.75 }),
  art('lantern',  'Lantern',   MIST,  { c1: 0xff9a3c, c2: 0xffe08a, land: 0x5a3a2a, land2: 0xb0703a, live: 0xffd27a, water: 0xffb04a, accent: 0xfff2c0, height: 1, landA: 0.9 })
];
var NUMA = ['size', 'alpha', 'loop', 'arc', 'scatter', 'orbit', 'density', 'big', 'two', 'height', 'grid', 'square', 'landA', 'px', 'rainbow', 'spectrum', 'spectrumOut', 'sat'];
var NUMF = ['scale', 'hollow', 'jitter', 'beads', 'sparse', 'fsize', 'falpha'];
var COLS = ['c1', 'c2', 'land', 'land2', 'live', 'water', 'accent'];

export { LAYS, NUML, CASTS, FIGS, ARTS, NUMA, NUMF, COLS };
