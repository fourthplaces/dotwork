/* ============================================================
   THE BOOK'S COLOURS: one palette for all its scenes

   Craig: "The universe is a palette." Left to itself each painting brings some ten colours of its own, and a few
   scenes come to hundreds. This makes of all of them so many colours that every scene shares, and says for each
   painted colour which shared colour stands for it.

   It is worked out from the paintings and from nothing else: the same paintings, the same palette.
   ============================================================ */

// A colour as it is written ("#rrggbb"), as red, green and blue.
const rgbOf = text => [1, 3, 5].map(n => parseInt(text.slice(n, n + 2), 16));
// How far apart two colours are, to the eye: green counts most.
const apart = (a, b) =>
  2 * (a[0] - b[0]) ** 2 + 4 * (a[1] - b[1]) ** 2 + 3 * (a[2] - b[2]) ** 2;
// How many times each shared colour settles to the middle of those it stands for.
const ROUNDS = 8;

// ONE PALETTE for some paintings, of "many" colours (or as many as are painted, if fewer).
// It gives:
//   universe   each shared colour by its name: { rgb: [red, green, blue] }, each 0 to 255
//   names      for each painted colour, as it is written: the name of the shared colour that
//              stands for it
function paletteOf(paintings, many) {
  const written = [
    ...new Set(
      (Array.isArray(paintings) ? paintings : []).flatMap(painting =>
        painting && Array.isArray(painting.palette) ? painting.palette : []
      )
    )
  ];
  if (written.length === 0) written.push('#ffffff');
  const painted = written.map(rgbOf);
  // They begin as far from one another as can be found ...
  let shared = [painted[0]];
  while (shared.length < Math.min(many, painted.length)) {
    let best = painted[0],
      most = -1;
    for (const colour of painted) {
      const d = Math.min(...shared.map(one => apart(colour, one)));
      if (d > most) {
        most = d;
        best = colour;
      }
    }
    shared.push(best);
  }
  const nearest = colour => {
    let found = 0,
      least = Infinity;
    shared.forEach((one, k) => {
      const d = apart(colour, one);
      if (d < least) {
        least = d;
        found = k;
      }
    });
    return found;
  };
  // ... and then each settles to the middle of the painted colours it stands for.
  for (let round = 0; round < ROUNDS; round++) {
    const sums = shared.map(() => [0, 0, 0, 0]);
    for (const colour of painted) {
      const sum = sums[nearest(colour)];
      sum[0] += colour[0];
      sum[1] += colour[1];
      sum[2] += colour[2];
      sum[3]++;
    }
    shared = shared.map((one, k) =>
      sums[k][3] ? sums[k].slice(0, 3).map(v => v / sums[k][3]) : one
    );
  }
  const nameOf = k => 'colour_' + (k + 1);
  return {
    names: new Map(written.map((text, i) => [text, nameOf(nearest(painted[i]))])),
    universe: Object.fromEntries(
      shared.map((one, k) => [nameOf(k), { rgb: one.map(v => Math.round(v)) }])
    )
  };
}

export { paletteOf };
