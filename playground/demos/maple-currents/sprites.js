// THE MAPLE, DRAWN MANY WAYS: each sprite is an illustration of a maple, drawn in code on a canvas of its own. The page
// then makes each one into dots, the way ../layers/tools/paintings-to-dots.py makes a painting into dots: dots are
// scattered over the paint, and each takes the colour under it. Each sprite is drawn in two layers, the WOOD (trunk,
// limbs, ground, pot) and the CROWN (leaves, snow, blossom), so that the crown can flutter while the wood stands.
// Everything is drawn from a seed, so the same sprite comes out the same each time.
const MAPLE_SPRITES = (() => {
  const TAU = Math.PI * 2, SIZE = 420;
  const rng = seed => () => { seed |= 0; seed = seed + 0x6D2B79F5 | 0; let t = Math.imul(seed ^ seed >>> 15, 1 | seed); t = t + Math.imul(t ^ t >>> 7, 61 | t) ^ t; return ((t ^ t >>> 14) >>> 0) / 4294967296; };
  const pick = (r, list) => list[Math.floor(r() * list.length) % list.length];
  const lerp = (a, b, k) => a + (b - a) * k;

  // one maple leaf: palmate, with five (or seven) pointed lobes and a stem
  function leaf(g, x, y, s, rot, colour, lobes = 5, deep = 0.38) {
    g.save(); g.translate(x, y); g.rotate(rot); g.fillStyle = colour; g.beginPath();
    const span = lobes === 7 ? Math.PI * 1.45 : Math.PI * 1.2;
    for (let k = 0; k < lobes; k++) {
      const a = -Math.PI / 2 + (k - (lobes - 1) / 2) * span / (lobes - 1), mid = 1 - Math.abs(k - (lobes - 1) / 2) / ((lobes - 1) / 2);
      const L = s * (0.6 + 0.4 * mid), w = span / (lobes - 1) * 0.5;
      if (k === 0) g.moveTo(Math.cos(a - w) * s * deep, Math.sin(a - w) * s * deep);
      g.lineTo(Math.cos(a - w * 0.45) * L * 0.62, Math.sin(a - w * 0.45) * L * 0.62);
      g.lineTo(Math.cos(a) * L, Math.sin(a) * L);
      g.lineTo(Math.cos(a + w * 0.45) * L * 0.62, Math.sin(a + w * 0.45) * L * 0.62);
      g.lineTo(Math.cos(a + w) * s * deep, Math.sin(a + w) * s * deep);
    }
    g.lineTo(0, s * 0.12); g.closePath(); g.fill();
    g.strokeStyle = colour; g.lineWidth = Math.max(0.6, s * 0.06); g.beginPath(); g.moveTo(0, s * 0.1); g.lineTo(0, s * 0.45); g.stroke();
    g.restore();
  }
  // a limb: a tapered, gently bending stroke; returns where it ends
  function limb(g, x, y, ang, len, w0, w1, bend, colour) {
    const x2 = x + Math.cos(ang) * len, y2 = y + Math.sin(ang) * len, mx = (x + x2) / 2 + Math.cos(ang + Math.PI / 2) * bend * len, my = (y + y2) / 2 + Math.sin(ang + Math.PI / 2) * bend * len;
    const N = 10; g.fillStyle = colour;
    for (let k = 0; k < N; k++) { const t0 = k / N, t1 = (k + 1) / N, q = (t, a, b, c) => (1 - t) * (1 - t) * a + 2 * (1 - t) * t * b + t * t * c;
      const ax = q(t0, x, mx, x2), ay = q(t0, y, my, y2), bx = q(t1, x, mx, x2), by = q(t1, y, my, y2), wa = lerp(w0, w1, t0) / 2, wb = lerp(w0, w1, t1) / 2, nx = -(by - ay), ny = bx - ax, nl = Math.hypot(nx, ny) || 1;
      g.beginPath(); g.moveTo(ax + nx / nl * wa, ay + ny / nl * wa); g.lineTo(bx + nx / nl * wb, by + ny / nl * wb); g.lineTo(bx - nx / nl * wb, by - ny / nl * wb); g.lineTo(ax - nx / nl * wa, ay - ny / nl * wa); g.fill();
      g.beginPath(); g.arc(bx, by, wb, 0, TAU); g.fill(); }
    return [x2, y2, Math.atan2(y2 - my, x2 - mx)];
  }
  // a tree of limbs, grown from a seed. P says how it branches; the tips are where leaves go
  function grow(g, P, r) {
    const tips = [], twigs = [];
    const go = (x, y, ang, len, w, d) => {
      let a = ang + (P.droop || 0) * d * d * 0.06 * (Math.cos(ang) > 0 ? 1 : -1) * (P.droopSide ? 1 : 0) + (P.lift || 0);
      if (P.droop && d >= 2) a = lerp(a, Math.PI / 2, P.droop * 0.18 * (d - 1)); // weeping: the limbs bow toward the ground
      const end = limb(g, x, y, a, len, w, w * (P.taper || 0.7), (r() - 0.5) * (P.wiggle || 0.3), P.wood);
      if (d >= P.depth) { tips.push(end); return; }
      if (d >= P.depth - 1) twigs.push(end);
      const n = d === 0 ? (P.first || 3) : (r() < (P.three || 0.3) ? 3 : 2);
      for (let k = 0; k < n; k++) {
        const spread = (d === 0 ? P.spread0 || P.spread : P.spread) * (0.75 + r() * 0.5), off = (k - (n - 1) / 2) * spread + (r() - 0.5) * (P.jitter || 0.25);
        let na = end[2] + off; if (P.flat) na = lerp(na, na < -Math.PI / 2 ? -Math.PI + 0.15 : -0.15, P.flat * (d + 1) / (P.depth + 1));
        go(end[0], end[1], na, len * (P.shrink || 0.72) * (0.8 + r() * 0.4), w * (P.thin || 0.66), d + 1);
      }
    };
    const base = P.base || [SIZE / 2, SIZE - 28];
    // the trunk first: it may lean and turn as it rises
    let x = base[0], y = base[1], ang = -Math.PI / 2 + (P.lean || 0), w = P.trunkW || 22;
    const segs = P.trunkSegs || 2;
    for (let k = 0; k < segs; k++) { const e = limb(g, x, y, ang, (P.trunk || 120) / segs, w, w * 0.85, (P.twist || 0) * (k % 2 ? -1 : 1), P.wood); x = e[0]; y = e[1]; ang = e[2] + (P.twist || 0) * (k % 2 ? 0.6 : -0.6); w *= 0.85; }
    go(x, y, ang, P.len || 70, w, 0);
    if (P.roots) for (let k = 0; k < P.roots; k++) limb(g, base[0] + (r() - 0.5) * 10, base[1] - 4, (k % 2 ? 0.12 : Math.PI - 0.12) + (r() - 0.5) * 0.3, 18 + r() * 22, (P.trunkW || 22) * 0.45, 2, 0.1, P.wood);
    return { tips, twigs, top: [x, y] };
  }
  const palette = (r, list) => pick(r, list);
  // leaves round each tip, in a cloud whose shape the kind of tree says
  function crown(g, tips, P, r) {
    for (const [x, y, a] of tips) {
      const n = P.perTip || 14;
      for (let k = 0; k < n; k++) {
        const ra = r() * TAU, rd = Math.sqrt(r()) * (P.cloud || 26);
        let lx = x + Math.cos(ra) * rd * (P.wide || 1.4), ly = y + Math.sin(ra) * rd * (P.tall || 0.6) - (P.up || 6);
        if (P.hang) ly += r() * P.hang;
        const s = (P.leaf || 7) * (0.7 + r() * 0.6);
        const c = P.colourAt ? P.colourAt(lx, ly, r) : palette(r, P.leaves);
        leaf(g, lx, ly, s, (r() - 0.5) * 1.4 + (P.leafTurn || 0), c, P.lobes || 5);
      }
    }
  }
  const sky = (g, fill) => { g.clearRect(0, 0, SIZE, SIZE); };

  // ---------------------------------------------------------------- the kinds
  const AUTUMN = ["#c8321b", "#e0541d", "#f08a24", "#f6b73c", "#b3241a", "#e86a2a"];
  const KINDS = [
    { id: "japanese", name: "Japanese maple", line: "Wide, layered, in autumn fire.", seed: 11, bg: [10, 8, 9],
      draw(wood, crownG, r) { const P = { wood: "#6b4430", depth: 5, first: 3, spread: 0.62, spread0: 0.95, flat: 0.55, trunk: 96, trunkW: 20, len: 66, shrink: 0.74, lean: 0.08, twist: 0.12, roots: 4, leaves: AUTUMN };
        const T = grow(wood, P, r); crown(crownG, T.tips, { ...P, perTip: 13, cloud: 24, wide: 1.8, tall: 0.45, leaf: 7.5 }, r); } },
    { id: "spring", name: "Spring maple", line: "New green, red at the tips.", seed: 23, bg: [7, 10, 8],
      draw(wood, crownG, r) { const P = { wood: "#7a5638", depth: 5, first: 3, spread: 0.58, spread0: 0.9, flat: 0.45, trunk: 100, trunkW: 18, len: 64, roots: 3 };
        const T = grow(wood, P, r); crown(crownG, T.tips, { ...P, perTip: 12, cloud: 24, wide: 1.6, tall: 0.5, leaf: 7,
          colourAt: (x, y, r2) => r2() < 0.12 ? pick(r2, ["#c8442c", "#e0703a"]) : pick(r2, ["#7cc24a", "#a6d65a", "#5aa83e", "#c6e27a", "#8fcf63"]) }, r); } },
    { id: "sugar", name: "Sugar maple", line: "Round and tall, all gold.", seed: 37, bg: [10, 9, 6],
      draw(wood, crownG, r) { const P = { wood: "#6e5032", depth: 6, first: 3, spread: 0.42, spread0: 0.6, trunk: 120, trunkW: 22, len: 52, shrink: 0.76, roots: 2 };
        const T = grow(wood, P, r);
        // a full round crown: leaves fill an egg round the tips
        const cx = SIZE / 2, cy = 150; for (let k = 0; k < 1500; k++) { const a = r() * TAU, d = Math.sqrt(r()); const x = cx + Math.cos(a) * d * 125, y = cy + Math.sin(a) * d * 120 * (Math.sin(a) > 0 ? 0.85 : 1.05);
          leaf(crownG, x, y, 5 + r() * 4, (r() - 0.5) * 1.6, y < cy - 40 ? pick(r, ["#f6c13a", "#f8d64e", "#efa82a"]) : pick(r, ["#e8962a", "#f4b43a", "#d9782a", "#f6c13a"])); } } },
    { id: "weeping", name: "Weeping laceleaf", line: "A dome of red that bows to the ground.", seed: 41, bg: [9, 6, 8],
      draw(wood, crownG, r) {
        const W = "#6a3a30", top = limb(wood, SIZE / 2, SIZE - 30, -Math.PI / 2 + 0.1, 150, 24, 14, 0.25, W);
        const cols = ["#8e1622", "#b01e2a", "#c5302e", "#a3182a", "#d8443a"];
        // limbs arch up and out, then fall: each one a curve, with fine lace hanging all along its fall
        for (let k = 0; k < 20; k++) {
          const side = k % 2 ? 1 : -1, reach = 40 + r() * 120, rise = 20 + r() * 50, drop = 70 + r() * 100, x0 = top[0] + (r() - 0.5) * 24, y0 = top[1] + r() * 40;
          let px = x0, py = y0; wood.strokeStyle = W; wood.lineCap = "round";
          for (let q = 1; q <= 24; q++) { const u = q / 24, x = x0 + side * reach * Math.sin(u * Math.PI / 2), y = y0 - rise * Math.sin(u * Math.PI) + drop * u * u * u;
            wood.lineWidth = lerp(7, 1.2, u); wood.beginPath(); wood.moveTo(px, py); wood.lineTo(x, y); wood.stroke(); px = x; py = y;
            if (u > 0.2) for (let m = 0; m < 7; m++) leaf(crownG, x + (r() - 0.5) * 22, y + r() * 26 * u, 4.5 + r() * 2.5, (r() - 0.5) * 1.2 + Math.PI * (r() < 0.3 ? 1 : 0), pick(r, cols), 7, 0.25); }
        }
        for (let m = 0; m < 260; m++) { const a = Math.PI + r() * Math.PI, d = Math.sqrt(r()); leaf(crownG, top[0] + Math.cos(a) * d * 90, top[1] + 10 + Math.sin(a) * d * 50, 5 + r() * 2.5, r() * TAU, pick(r, cols), 7, 0.25); } } },
    { id: "bonsai", name: "Bonsai", line: "Small, old, twisted, in its pot.", seed: 53, bg: [8, 9, 10],
      draw(wood, crownG, r) {
        wood.fillStyle = "#5a6b78"; wood.beginPath(); wood.moveTo(120, SIZE - 70); wood.lineTo(300, SIZE - 70); wood.lineTo(285, SIZE - 30); wood.lineTo(135, SIZE - 30); wood.closePath(); wood.fill();
        wood.fillStyle = "#3e4c57"; wood.fillRect(112, SIZE - 78, 196, 10);
        const P = { wood: "#7a5034", depth: 4, first: 3, spread: 0.8, spread0: 1.3, flat: 0.7, trunk: 120, trunkW: 30, trunkSegs: 4, twist: 0.45, len: 52, shrink: 0.7, base: [SIZE / 2 - 10, SIZE - 76], roots: 3 };
        const T = grow(wood, P, r); crown(crownG, T.tips, { ...P, perTip: 26, cloud: 26, wide: 1.7, tall: 0.5, up: 8, leaf: 6, leaves: ["#d7462a", "#e8692f", "#c3301f", "#f08a3a"] }, r); } },
    { id: "winter", name: "Winter maple", line: "Bare limbs, and snow along them.", seed: 61, bg: [6, 8, 12],
      draw(wood, crownG, r) { const P = { wood: "#8a7a72", depth: 7, first: 3, spread: 0.5, spread0: 0.85, flat: 0.35, trunk: 100, trunkW: 20, len: 60, shrink: 0.73, roots: 3 };
        const T = grow(wood, P, r);
        // snow: it lies on the upper side of each limb, and on the ground
        crownG.fillStyle = "#eef3fa"; for (const [x, y] of T.twigs) for (let k = 0; k < 3; k++) { crownG.beginPath(); crownG.ellipse(x + (r() - 0.5) * 12, y - 3 + (r() - 0.5) * 5, 1.5 + r() * 2.5, 1 + r(), 0, 0, TAU); crownG.fill(); }
        crownG.beginPath(); crownG.ellipse(SIZE / 2, SIZE - 22, 140, 7, 0, 0, TAU); crownG.fill();
        for (let k = 0; k < 160; k++) { crownG.globalAlpha = 0.9; crownG.beginPath(); crownG.arc(r() * SIZE, r() * (SIZE - 60), 0.9 + r() * 1.6, 0, TAU); crownG.fill(); } crownG.globalAlpha = 1; } },
    { id: "sapling", name: "Sapling", line: "Thin, new, a handful of leaves.", seed: 71, bg: [8, 10, 8],
      draw(wood, crownG, r) { const P = { wood: "#8c6844", depth: 3, first: 2, spread: 0.6, trunk: 150, trunkW: 9, len: 50, shrink: 0.8, wiggle: 0.5, lean: 0.06 };
        const T = grow(wood, P, r); crown(crownG, T.tips.concat(T.twigs), { ...P, perTip: 5, cloud: 14, wide: 1.2, tall: 1, leaf: 12, leaves: ["#8fcf63", "#a6d65a", "#e07a3a", "#f2b23c"] }, r);
        wood.fillStyle = "#4a3a24"; wood.beginPath(); wood.ellipse(SIZE / 2, SIZE - 26, 60, 6, 0, 0, TAU); wood.fill(); } },
    { id: "windswept", name: "Windswept", line: "It has grown the way the wind goes.", seed: 83, bg: [9, 9, 10],
      draw(wood, crownG, r) { const P = { wood: "#6b4a34", depth: 5, first: 3, spread: 0.45, spread0: 0.7, trunk: 110, trunkW: 20, len: 60, shrink: 0.72, lean: 0.22, lift: 0.18, base: [150, SIZE - 28], trunkSegs: 3, twist: 0.15, roots: 3 };
        const T = grow(wood, P, r); crown(crownG, T.tips, { ...P, perTip: 16, cloud: 22, wide: 2.0, tall: 0.45, leaf: 6.5, leafTurn: 0.6, leaves: ["#e0541d", "#f08a24", "#c8321b", "#f6b73c"] }, r);
        // a few leaves already torn away downwind
        for (let k = 0; k < 40; k++) leaf(crownG, 300 + r() * 100, 80 + r() * 160, 4 + r() * 3, r() * TAU, pick(r, AUTUMN)); } },
    { id: "ink", name: "Ink", line: "Brushed in one breath, with a red seal.", seed: 97, bg: [11, 11, 12],
      draw(wood, crownG, r) { const P = { wood: "#d8d4cc", depth: 5, first: 3, spread: 0.6, spread0: 1.0, flat: 0.4, trunk: 110, trunkW: 16, len: 64, shrink: 0.72, twist: 0.2, wiggle: 0.5 };
        const T = grow(wood, P, r);
        for (const [x, y] of T.tips) for (let k = 0; k < 9; k++) { const c = r() < 0.5 ? "rgba(216,212,204,0.85)" : "rgba(150,146,140,0.85)"; crownG.fillStyle = c; crownG.beginPath(); crownG.ellipse(x + (r() - 0.5) * 50, y + (r() - 0.5) * 18 - 6, 6 + r() * 10, 2 + r() * 3, (r() - 0.5) * 0.6, 0, TAU); crownG.fill(); }
        crownG.fillStyle = "#c8321b"; crownG.fillRect(330, 300, 26, 26); for (let k = 0; k < 6; k++) leaf(crownG, 90 + r() * 240, 70 + r() * 120, 7, r() * TAU, "#c8321b"); } },
    { id: "clouds", name: "Three clouds", line: "The book's doodle: a forked trunk and three clouds.", seed: 101, bg: [9, 8, 10],
      draw(wood, crownG, r) { const P = { wood: "#6a4a30", depth: 2, first: 3, spread: 0.75, spread0: 1.0, trunk: 130, trunkW: 14, len: 70, shrink: 0.6, twist: 0.3, trunkSegs: 3 };
        grow(wood, P, r);
        const blob = (cx, cy, rx, ry, cols) => { for (let k = 0; k < 520; k++) { const a = r() * TAU, d = Math.sqrt(r()), wob = 1 + 0.12 * Math.sin(a * 7); leaf(crownG, cx + Math.cos(a) * d * rx * wob, cy + Math.sin(a) * d * ry * wob, 5 + r() * 3, r() * TAU, pick(r, cols)); } };
        blob(118, 150, 78, 48, ["#d2780c", "#e09813", "#c24a0b"]); blob(300, 170, 78, 50, ["#c24a0b", "#9d390d", "#e09813"]); blob(208, 92, 92, 56, ["#e09813", "#f2b23c", "#d2780c"]); } },
    { id: "lanterns", name: "Lantern night", line: "Dark leaves, and small lights hung in them.", seed: 113, bg: [5, 6, 12],
      draw(wood, crownG, r) { const P = { wood: "#4a4458", depth: 5, first: 3, spread: 0.6, spread0: 0.95, flat: 0.5, trunk: 100, trunkW: 20, len: 64, roots: 3 };
        const T = grow(wood, P, r); crown(crownG, T.tips, { ...P, perTip: 12, cloud: 24, wide: 1.7, tall: 0.5, leaf: 7, leaves: ["#3a2a5a", "#4a2f63", "#2c3260", "#5a2f4f"] }, r);
        for (let k = 0; k < T.tips.length; k += 2) { const [x, y] = T.tips[k]; crownG.fillStyle = "#ffcf6a"; crownG.beginPath(); crownG.arc(x + (r() - 0.5) * 20, y + 8, 4.5, 0, TAU); crownG.fill(); crownG.fillStyle = "#fff0b8"; crownG.beginPath(); crownG.arc(x + (r() - 0.5) * 2, y + 8, 2, 0, TAU); crownG.fill(); } } },
    { id: "leaf", name: "The leaf is the tree", line: "One great leaf, its veins the limbs.", seed: 127, bg: [10, 8, 8],
      draw(wood, crownG, r) {
        leaf(crownG, SIZE / 2, 200, 170, 0, "#d8461f", 5, 0.42);
        crownG.globalCompositeOperation = "source-atop"; for (let k = 0; k < 900; k++) { leaf(crownG, r() * SIZE, r() * SIZE, 5 + r() * 4, r() * TAU, pick(r, ["#e8622a", "#f08a24", "#c8321b", "#f6b73c", "#b3241a"])); } crownG.globalCompositeOperation = "source-over";
        // the veins: a trunk up the middle and a limb into each lobe
        const P = { wood: "#5a2e1c" }; limb(wood, SIZE / 2, SIZE - 20, -Math.PI / 2, 210, 16, 8, 0.02, P.wood);
        for (let k = 0; k < 5; k++) { const a = -Math.PI / 2 + (k - 2) * Math.PI * 1.2 / 4; limb(wood, SIZE / 2, 215, a, 150 * (0.6 + 0.4 * (1 - Math.abs(k - 2) / 2)), 7, 1.5, 0.05, P.wood); } } },
    { id: "stained", name: "Stained glass", line: "Every leaf a pane, the light behind it.", seed: 139, bg: [7, 7, 9],
      draw(wood, crownG, r) { const P = { wood: "#3c4250", depth: 5, first: 3, spread: 0.6, spread0: 0.95, flat: 0.45, trunk: 100, trunkW: 22, len: 62, roots: 3 };
        const T = grow(wood, P, r); crown(crownG, T.tips, { ...P, perTip: 9, cloud: 24, wide: 1.7, tall: 0.5, leaf: 11, leaves: ["#e8452c", "#f6b73c", "#3aa0d8", "#7cc24a", "#b35ad8", "#f08a24"] }, r); } },
    { id: "dusk", name: "Dusk", line: "Only its shape, against the last of the sun.", seed: 163, bg: [52, 30, 38], fixedWood: true,
      draw(wood, crownG, r) {
        for (let k = 0; k < 7; k++) { wood.fillStyle = ["#f6c46a", "#f2a65a", "#e8875a", "#d8685a", "#b8505a", "#8e3e52", "#6a3248"][k]; wood.beginPath(); wood.arc(SIZE / 2 + 40, 250, 150 - k * 18, Math.PI, TAU); wood.fill(); }
        wood.fillStyle = "#7a3a4a"; wood.fillRect(0, 248, SIZE, 4);
        const P = { wood: "#180c14", depth: 5, first: 3, spread: 0.6, spread0: 0.95, flat: 0.5, trunk: 96, trunkW: 20, len: 64, roots: 4 };
        const T = grow(crownG, P, r); crown(crownG, T.tips, { ...P, perTip: 13, cloud: 24, wide: 1.8, tall: 0.45, leaf: 7.5, leaves: ["#1c0e18", "#24101c", "#160a12"] }, r); } },
    { id: "samaras", name: "Samaras", line: "Its seeds hang in pairs, and spin away.", seed: 173, bg: [8, 10, 8],
      draw(wood, crownG, r) { const P = { wood: "#7a5638", depth: 5, first: 3, spread: 0.6, spread0: 0.9, flat: 0.4, trunk: 100, trunkW: 18, len: 64, roots: 3 };
        const T = grow(wood, P, r); crown(crownG, T.tips, { ...P, perTip: 8, cloud: 24, wide: 1.6, tall: 0.5, leaf: 7, leaves: ["#5aa83e", "#7cc24a", "#4a9038"] }, r);
        const seed = (x, y, a, c) => { crownG.save(); crownG.translate(x, y); crownG.rotate(a); crownG.fillStyle = c;
          for (const s of [-1, 1]) { crownG.beginPath(); crownG.moveTo(0, 0); crownG.quadraticCurveTo(s * 6, -4, s * 16, -10); crownG.quadraticCurveTo(s * 12, -2, s * 2, 2); crownG.fill(); crownG.beginPath(); crownG.arc(s * 2, 1, 2.6, 0, TAU); crownG.fill(); } crownG.restore(); };
        for (const [x, y] of T.tips) for (let k = 0; k < 3; k++) seed(x + (r() - 0.5) * 40, y + 10 + r() * 14, (r() - 0.5) * 0.8, pick(r, ["#c8442c", "#d86a3a", "#b8b04a"]));
        for (let k = 0; k < 14; k++) seed(250 + r() * 150, 200 + r() * 180, r() * TAU, pick(r, ["#c8442c", "#d86a3a", "#b8b04a"])); } },
    { id: "pixel", name: "Pixel sprite", line: "A maple as a game would draw it, square by square.", seed: 181, bg: [10, 10, 14],
      draw(wood, crownG, r) { const G = 14, cell = SIZE / 30; // thirty squares across
        const crownAt = (i, j) => { const d1 = ((i - 15) / 11) ** 2 + ((j - 10) / 7) ** 2, d2 = ((i - 8) / 6) ** 2 + ((j - 13) / 4) ** 2, d3 = ((i - 22) / 6) ** 2 + ((j - 13) / 4) ** 2; return Math.min(d1, d2, d3); };
        for (let j = 0; j < 30; j++) for (let i = 0; i < 30; i++) {
          const c = crownAt(i, j); if (c < 1) { const edge = c > 0.7, hi = j < 9 && !edge; crownG.fillStyle = edge ? "#a8301e" : hi ? "#f6a03a" : pick(r, ["#e0541d", "#e86a2a", "#d8461f"]); crownG.fillRect(i * cell, j * cell, cell, cell); }
          else if ((i === 14 || i === 15) && j > 13 && j < 28 || (i === 13 || i === 16) && j > 25 && j < 28 || (j === 16 && i > 10 && i < 14) || (j === 15 && i > 16 && i < 20)) { wood.fillStyle = i === 15 ? "#6a4228" : "#8a5a36"; wood.fillRect(i * cell, j * cell, cell, cell); }
          else if (j === 28 && i > 6 && i < 24) { wood.fillStyle = "#3f7a3a"; wood.fillRect(i * cell, j * cell, cell, cell); }
        } } },
    { id: "grove", name: "Grove", line: "Five maples, one far, one near, each its own.", seed: 191, bg: [8, 8, 10],
      draw(wood, crownG, r) {
        const one = (bx, by, k, cols, depth) => { const P = { wood: depth ? "#4a3a30" : "#7a5034", depth: 4, first: 3, spread: 0.6, spread0: 0.95, flat: 0.45, trunk: 80 * k, trunkW: 14 * k, len: 52 * k, shrink: 0.72, base: [bx, by] };
          const T = grow(wood, P, r); crown(crownG, T.tips, { ...P, perTip: 10, cloud: 20 * k, wide: 1.6, tall: 0.5, leaf: 6 * k, leaves: cols }, r); };
        one(90, 250, 0.55, ["#8a4a3a", "#7a3e34", "#9a5a3a"], 1); one(330, 240, 0.5, ["#7a6a3a", "#8a7a40"], 1);
        one(200, 280, 0.75, ["#c8601e", "#d8781e", "#b8501e"], 0); one(80, 400, 0.85, ["#e8452c", "#c8321b", "#f06a2a"], 0); one(320, 400, 0.9, ["#f6b73c", "#f08a24", "#e8962a"], 0); } },
    { id: "painted", name: "The book's painted maple", line: "The painting from the book, for comparison.", seed: 151, bg: [9, 8, 10],
      draw(wood, crownG, r) { if (typeof PAINTED === "undefined") return; const d = PAINTED.maple_full, pal = d.pal;
        for (let i = 0; i < d.x.length; i++) { const g2 = d.p[i] === 3 ? wood : crownG; g2.fillStyle = pal[d.c[i]]; g2.beginPath(); g2.arc(SIZE / 2 + d.x[i] * 190, 220 + d.y[i] * 190, 2.6, 0, TAU); g2.fill(); } } },
  ];

  // draw a kind into its two layers; and make it into dots
  function draw(kind) {
    const mk = () => { const c = document.createElement("canvas"); c.width = c.height = SIZE; return c; };
    const wood = mk(), crownC = mk(), r = rng(kind.seed);
    kind.draw(wood.getContext("2d"), crownC.getContext("2d"), r);
    const both = mk(), g = both.getContext("2d"); g.drawImage(wood, 0, 0); g.drawImage(crownC, 0, 0);
    return { wood, crown: crownC, both };
  }
  // dots scattered over the paint, each taking the colour under it; sorted from top to bottom so that two kinds'
  // dots meet one to one, the top of one tree going to the top of the next
  function dots(canvas, n, seed) {
    const g = canvas.getContext("2d", { willReadFrequently: true }), im = g.getImageData(0, 0, SIZE, SIZE).data, where = [];
    for (let y = 0; y < SIZE; y++) for (let x = 0; x < SIZE; x++) if (im[(y * SIZE + x) * 4 + 3] > 140) where.push(y * SIZE + x);
    const r = rng(seed), o = { n, x: new Float32Array(n), y: new Float32Array(n), r: new Uint8Array(n), g: new Uint8Array(n), b: new Uint8Array(n) };
    if (!where.length) return null;
    const list = [];
    for (let i = 0; i < n; i++) { const k = where[Math.floor(r() * where.length)], px = k % SIZE, py = (k / SIZE) | 0; list.push([px + r() - 0.5, py + r() - 0.5, im[k * 4], im[k * 4 + 1], im[k * 4 + 2]]); }
    list.sort((a, b) => (Math.floor(a[1] / 14) - Math.floor(b[1] / 14)) || (a[0] - b[0]));
    list.forEach((d, i) => { o.x[i] = (d[0] - SIZE / 2) / (SIZE / 2); o.y[i] = (d[1] - SIZE / 2) / (SIZE / 2); o.r[i] = d[2]; o.g[i] = d[3]; o.b[i] = d[4]; });
    return o;
  }
  return { KINDS, SIZE, draw, dots };
})();
