// Writes LayerThing's icon sources, direction B "the dial", picked from mocks/icon/.
//
//   ../AppIcon.icon            the app icon as an Icon Composer file: icon.json plus layer SVGs
//   badge/board-badge*.svg     the center image of the .layerthing document icon, one per optical size
//
// The layers are the mock's b-app.svg on a full-bleed 1024 canvas with no mask, no painted shadow
// and no background: macOS draws the rounded square, the margin, the shadow and the glass, and
// icon.json holds the background fill. The mock drew its squircle 824 wide, so every length is
// scaled by 1024 / 824 around the center to keep the knob the same share of the tile.
//
// Run: node make.mjs, then node render.mjs for the badge PNGs.
import { writeFileSync, mkdirSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const here = dirname(fileURLToPath(import.meta.url));
const iconDir = join(here, "..", "AppIcon.icon");
const assets = join(iconDir, "Assets");
const badgeDir = join(here, "badge");
mkdirSync(assets, { recursive: true });
mkdirSync(badgeDir, { recursive: true });

const f = (n) => +n.toFixed(2);

// Riso palette from the looks on the designer's first board (same as mocks/icon/make.mjs).
const C = {
  paper: "#f4efe4",
  pink: "#ff4fa3",
  blue: "#2c46d6", blueDeep: "#1a2a9a", blueLight: "#4a64f0",
  dotInk: "#16217a", offDot: "#080e46",
};

const svg = (size, body, defs = "") =>
  `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 ${size} ${size}" width="${size}" height="${size}">` +
  (defs ? `<defs>${defs}</defs>` : "") + body + `</svg>\n`;

/** Halftone dots in a box; cov(x,y) gives 0..1 ink coverage. Grid turned by angle (deg). */
function halftone({ x0, y0, x1, y1, pitch, angle = 0, cov, color, rmax = pitch * 0.62 }) {
  const a = (angle * Math.PI) / 180, ca = Math.cos(a), sa = Math.sin(a);
  const cx = (x0 + x1) / 2, cy = (y0 + y1) / 2;
  const R = Math.hypot(x1 - x0, y1 - y0) / 2 + pitch;
  let d = "";
  for (let u = -R; u <= R; u += pitch) for (let v = -R; v <= R; v += pitch) {
    const x = cx + u * ca - v * sa, y = cy + u * sa + v * ca;
    if (x < x0 - pitch || x > x1 + pitch || y < y0 - pitch || y > y1 + pitch) continue;
    const k = Math.max(0, Math.min(1, cov(x, y)));
    const r = rmax * Math.sqrt(k);
    if (r < pitch * 0.06) continue;
    d += `M${f(x - r)} ${f(y)}a${f(r)} ${f(r)} 0 1 0 ${f(2 * r)} 0a${f(r)} ${f(r)} 0 1 0 ${f(-2 * r)} 0`;
  }
  return `<path fill="${color}" d="${d}"/>`;
}

/** The dial's scale: n dots on a 270 degree arc, growing from rmin to rmax. Dots up to value are "on". */
function dialDots({ cx, cy, arcR, n, value }, rmin, rmax, which) {
  let s = "";
  for (let i = 0; i < n; i++) {
    const t = i / (n - 1), ang = (-135 + 270 * t) * Math.PI / 180;
    const on = t <= value + 1e-6;
    if ((which === "on") !== on) continue;
    s += `<circle cx="${f(cx + arcR * Math.sin(ang))}" cy="${f(cy - arcR * Math.cos(ang))}" r="${f(rmin + (rmax - rmin) * t)}"/>`;
  }
  return s;
}

function arcPath(cx, cy, r, a0, a1) {
  const p = (a) => [cx + r * Math.sin(a * Math.PI / 180), cy - r * Math.cos(a * Math.PI / 180)];
  const [x0, y0] = p(a0), [x1, y1] = p(a1);
  return `M${f(x0)} ${f(y0)}A${f(r)} ${f(r)} 0 ${a1 - a0 > 180 ? 1 : 0} 1 ${f(x1)} ${f(y1)}`;
}

/** Pointer line from inner to outer share of the knob radius, at the dial's value. */
function pointer({ cx, cy, r, value }, w, inner, outer, color = C.blueDeep) {
  const ang = (-135 + 270 * value) * Math.PI / 180, sx = Math.sin(ang), sy = -Math.cos(ang);
  return `<line x1="${f(cx + sx * r * inner)}" y1="${f(cy + sy * r * inner)}" x2="${f(cx + sx * r * outer)}" y2="${f(cy + sy * r * outer)}" stroke="${color}" stroke-width="${f(w)}" stroke-linecap="round"/>`;
}

const knobDefs = `<radialGradient id="kn" cx="0.35" cy="0.28" r="0.9"><stop offset="0" stop-color="#fffdf8"/><stop offset="0.6" stop-color="${C.paper}"/><stop offset="1" stop-color="#cfc4ae"/></radialGradient>` +
  `<linearGradient id="kf" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#ece4d4"/><stop offset="1" stop-color="#fbf8f1"/></linearGradient>`;
const knobBody = ({ cx, cy, r }) =>
  `<circle cx="${f(cx)}" cy="${f(cy)}" r="${f(r)}" fill="url(#kn)"/><circle cx="${f(cx)}" cy="${f(cy)}" r="${f(r * 0.8)}" fill="url(#kf)"/>`;
const blueGrad = `<linearGradient id="bl" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="${C.blueLight}"/><stop offset="1" stop-color="${C.blueDeep}"/></linearGradient>`;

// ================= App icon layers =================

const S = 1024 / 824;
const m = (v) => 512 + (v - 512) * S; // mock coordinate to layer coordinate
// The mock's dial: center (512, 548), knob r 206, scale radius 312, 11 dots, value 0.7.
const KB = { cx: 512, cy: m(548), r: 206 * S, arcR: 312 * S, n: 11, value: 0.7 };
// Small-size fixes, checked at 16 and 32 pt: the mock's smallest scale dot (r 9) and its pointer (30 wide)
// fall under half a pixel at 16 pt @1x. Both grow a little; the knob and the arc stay where they were.
const DOT_MIN = 13 * S, DOT_MAX = 38 * S, POINTER_W = 40 * S;

const layer = (name, body, defs = "") => writeFileSync(join(assets, name), svg(1024, body, defs));

layer("1-halftone.svg", halftone({ x0: 0, y0: 0, x1: 1024, y1: 1024, pitch: 22 * S, angle: 45, color: C.dotInk,
  cov: (x, y) => 0.04 + 0.5 * (Math.max(0, Math.min(1, (y - m(100)) / (824 * S)))) ** 2 }));
layer("2-scale-off.svg", `<g fill="${C.offDot}">${dialDots(KB, DOT_MIN, DOT_MAX, "off")}</g>`);
layer("3-scale-on.svg", `<g fill="${C.pink}">${dialDots(KB, DOT_MIN, DOT_MAX, "on")}</g>`);
layer("4-knob.svg", knobBody(KB), knobDefs);
layer("5-pointer.svg", pointer(KB, POINTER_W, 0.3, 0.74));

const srgb = (hex, a = 1) => {
  const n = parseInt(hex.slice(1), 16);
  return `srgb:${[(n >> 16) & 255, (n >> 8) & 255, n & 255].map((c) => (c / 255).toFixed(5)).join(",")},${a.toFixed(5)}`;
};
const vertical = (top, bottom) => ({
  "linear-gradient": [srgb(top), srgb(bottom)],
  orientation: { start: { x: 0.5, y: 0 }, stop: { x: 0.5, y: 1 } },
});

// Mono (clear and tinted) is left to the system: it drops the dark unlit dots on its own, so the lit
// part of the scale still reads.
// Dark: the tile goes to navy (kept light enough to stand off a dark Finder or Dock at 16 pt) and the halftone dots carry the riso blue; the knob and the
// pink scale stay as they are, and the unlit scale dots turn light so they still read on navy.
const icon = {
  "fill-specializations": [
    { value: vertical(C.blueLight, C.blueDeep) },
    { appearance: "dark", value: vertical("#24307a", "#0e1338") },
  ],
  groups: [
    {
      name: "Knob",
      layers: [
        { name: "5-pointer", "image-name": "5-pointer.svg", glass: false },
        { name: "4-knob", "image-name": "4-knob.svg", glass: true },
      ],
      lighting: "individual",
      shadow: { kind: "neutral", opacity: 0.5 },
      specular: true,
      translucency: { enabled: false, value: 0 },
    },
    {
      name: "Scale",
      layers: [
        { name: "3-scale-on", "image-name": "3-scale-on.svg", glass: false },
        {
          name: "2-scale-off", "image-name": "2-scale-off.svg", glass: false,
          "opacity-specializations": [{ value: 0.55 }, { appearance: "dark", value: 0.22 }],
          "fill-specializations": [{ appearance: "dark", value: { solid: srgb("#ffffff") } }],
        },
      ],
      shadow: { kind: "none", opacity: 0.5 },
      specular: false,
      translucency: { enabled: false, value: 0 },
    },
    {
      name: "Halftone",
      layers: [
        {
          name: "1-halftone", "image-name": "1-halftone.svg", glass: false,
          "fill-specializations": [{ appearance: "dark", value: { solid: srgb(C.blue) } }],
          "opacity-specializations": [{ value: 1 }, { appearance: "dark", value: 0.7 }],
        },
      ],
      shadow: { kind: "none", opacity: 0.5 },
      specular: false,
      translucency: { enabled: false, value: 0 },
    },
  ],
  "supported-platforms": { squares: ["macOS"] },
};
writeFileSync(join(iconDir, "icon.json"), JSON.stringify(icon, null, 2) + "\n");

// ================= Document icon center image =================
// The system draws the folded page and the extension text; this is only the badge, on a canvas half
// the document's size. Apple asks for about 80% of the canvas; the disc goes to 86% because a circle
// reads smaller than a square of the same width.

// Large master (128 pt and up): the mock's b-doc dial, a blue disc with the dotted scale and the knob.
{
  const c = 512, R = 0.86 * 512; // disc radius on the 1024 canvas
  const k = R / 262;             // mock disc r 262
  const dial = { cx: c, cy: c, r: 206 * 0.6 * k, arcR: 312 * 0.6 * k, n: 11, value: 0.7 };
  writeFileSync(join(badgeDir, "board-badge.svg"), svg(1024,
    `<circle cx="${c}" cy="${c}" r="${f(R)}" fill="url(#bl)"/>` +
    `<g fill="${C.offDot}" fill-opacity="0.55">${dialDots(dial, 9 * 0.6 * k, 38 * 0.6 * k, "off")}</g>` +
    `<g fill="${C.pink}">${dialDots(dial, 9 * 0.6 * k, 38 * 0.6 * k, "on")}</g>` +
    `<circle cx="${c}" cy="${f(c + dial.r * 0.07)}" r="${f(dial.r)}" fill="#0b1250" opacity="0.5" filter="url(#ks)"/>` +
    knobBody(dial) + pointer(dial, 30 * 0.6 * k, 0.3, 0.74),
    blueGrad + knobDefs + `<filter id="ks" x="-30%" y="-30%" width="160%" height="160%"><feGaussianBlur stdDeviation="${f(18 * 0.6 * k)}"/></filter>`));
}

// 32 px master (16 pt @2x, 32 pt @1x and 32 pt @2x): the mock's b-doc-32, where a solid pink arc
// replaces the dots. Same 86% disc.
{
  const c = 16, R = 0.86 * 16, k = R / 15; // mock disc r 15
  writeFileSync(join(badgeDir, "board-badge-32.svg"), svg(32,
    `<circle cx="${c}" cy="${c}" r="${f(R)}" fill="url(#bl)"/>` +
    `<path d="${arcPath(c, c, 10.5 * k, -135, 135)}" fill="none" stroke="rgba(255,255,255,0.35)" stroke-width="${f(2 * k)}"/>` +
    `<path d="${arcPath(c, c, 10.5 * k, -135, 45)}" fill="none" stroke="${C.pink}" stroke-width="${f(2.6 * k)}" stroke-linecap="round"/>` +
    knobBody({ cx: c, cy: c, r: 6.5 * k }) + pointer({ cx: c, cy: c, r: 6.5 * k, value: 0.67 }, 1.8 * k, 0.2, 0.7),
    blueGrad + knobDefs));
}

// 16 px master (16 pt @1x): the mock's b-doc-16. Flat blue disc, pink arc, cream knob, no pointer.
{
  const c = 8, R = 0.86 * 8, k = R / 7.5; // mock disc r 7.5
  writeFileSync(join(badgeDir, "board-badge-16.svg"), svg(16,
    `<circle cx="${c}" cy="${c}" r="${f(R)}" fill="${C.blue}"/>` +
    `<path d="${arcPath(c, c, 5.5 * k, -135, 45)}" fill="none" stroke="${C.pink}" stroke-width="${f(1.8 * k)}" stroke-linecap="round"/>` +
    `<circle cx="${c}" cy="${c}" r="${f(3 * k)}" fill="${C.paper}"/>`));
}

console.log("wrote", iconDir, "and", badgeDir);
