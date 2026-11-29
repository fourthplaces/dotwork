'use strict';
// THE TWO SIDES of the experiment: the same journey for every particle, worked out by JavaScript and by Rust (as WebAssembly).
// Both are given the same numbers and asked the same two things, so the page and the comparison treat them alike:
//   inp    for each particle, 8 numbers: where it is (x, y); the way it was going (hx, hy); its speed; its place (tx, ty); which line, by chance
//   time   for each, 2: the seconds it has; the seconds it waits before it sets out
//   out    for each, 3: where it is now (x, y), and how much of it is seen
//   routes(wind)       once, at a change of scene (wind: a wind from winds.js whose lines are { lean, wave })
//   step(now, fade)    for every picture: "now" is seconds since the change
// THE JAVASCRIPT SIDE is the engine's own function: "journey", from particle-game/game.js.
function javascriptSide(n, journey, windsFile) {
  const inp = new Float32Array(n * 8), time = new Float32Array(n * 2), out = new Float32Array(n * 3), R = new Float32Array(n * journey.ROOM), SPOT = new Float64Array(3);
  return { name: 'JavaScript', inp, time, out,
    routes(wind) { const lines = windsFile.lines(wind);
      for (let p = 0; p < n; p++) { const i = p * 8; time[p * 2] = journey.route(R, p * journey.ROOM, inp[i], inp[i + 1], 0, inp[i + 2], inp[i + 3], 0, inp[i + 4], inp[i + 5], inp[i + 6], lines, wind.apart, wind.hold, inp[i + 7], time[p * 2]); } },
    step(now, fade) {
      for (let p = 0; p < n; p++) { const i = p * 8, q = p * journey.ROOM, u = Math.max(0, Math.min(1, (now - time[p * 2 + 1]) / time[p * 2])), e = journey.along(u, R[q + 13]);
        journey.at(R, q, e, inp[i + 5], inp[i + 6], 0, SPOT); out[p * 3] = SPOT[0]; out[p * 3 + 1] = SPOT[1]; out[p * 3 + 2] = journey.seen(e, fade); } } };
}
// THE RUST SIDE: rust/src/lib.rs, built to journey.wasm. "wasm" is that file, instantiated. The page reads and writes its memory directly.
function rustSide(n, wasm) {
  const x = wasm.exports; x.setup(n);
  const view = (at, many) => new Float32Array(x.memory.buffer, at, many);
  return { name: 'Rust (WebAssembly)', inp: view(x.inp(), n * 8), time: view(x.time(), n * 2), out: view(x.out(), n * 3),
    routes(wind) { x.routes(wind.apart, wind.hold, wind.lines.lean || 0, wind.lines.wave ?? 0.16); },
    step(now, fade) { x.step(now, fade); } };
}
if (typeof module !== 'undefined') module.exports = { javascriptSide, rustSide };
