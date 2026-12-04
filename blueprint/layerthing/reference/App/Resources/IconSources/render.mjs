// Rasterizes the document badge SVGs into the asset catalog's BoardBadge icon set, with headless Chrome.
// Each slot names its own source, so the small hand-drawn masters never get replaced by a shrunk large one.
// Run after make.mjs: node render.mjs
import { readFileSync, writeFileSync, mkdirSync, mkdtempSync, rmSync } from "node:fs";
import { execFileSync } from "node:child_process";
import { dirname, join } from "node:path";
import { tmpdir } from "node:os";
import { fileURLToPath } from "node:url";

const here = dirname(fileURLToPath(import.meta.url));
const out = join(here, "..", "Assets.xcassets", "BoardBadge.iconset");
const chrome = process.env.CHROME || "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome";

// Center image sizes from the HIG ("Icons", Document icons): 16 to 256 pt, 1x and 2x.
const slots = [
  { size: "16x16", scale: "1x", px: 16, src: "board-badge-16.svg" },
  { size: "16x16", scale: "2x", px: 32, src: "board-badge-32.svg" },
  { size: "32x32", scale: "1x", px: 32, src: "board-badge-32.svg" },
  { size: "32x32", scale: "2x", px: 64, src: "board-badge-32.svg" },
  { size: "128x128", scale: "1x", px: 128, src: "board-badge.svg" },
  { size: "128x128", scale: "2x", px: 256, src: "board-badge.svg" },
  { size: "256x256", scale: "1x", px: 256, src: "board-badge.svg" },
  { size: "256x256", scale: "2x", px: 512, src: "board-badge.svg" },
];
const file = (s) => `icon_${s.size}${s.scale === "2x" ? "@2x" : ""}.png`;

const jobs = slots.map((s) => ({
  px: s.px,
  data: "data:image/svg+xml;base64," + Buffer.from(readFileSync(join(here, "badge", s.src))).toString("base64"),
}));
const html = `<!doctype html><body><pre id="out"></pre><script>
const jobs = ${JSON.stringify(jobs)};
Promise.all(jobs.map(j => new Promise(done => {
  const img = new Image(j.px, j.px);
  img.onload = () => {
    const c = document.createElement("canvas"); c.width = c.height = j.px;
    c.getContext("2d").drawImage(img, 0, 0, j.px, j.px);
    done(c.toDataURL("image/png"));
  };
  img.src = j.data;
}))).then(r => { document.getElementById("out").textContent = JSON.stringify(r); });
</script></body>`;

const tmp = mkdtempSync(join(tmpdir(), "lt-badge-"));
try {
  writeFileSync(join(tmp, "r.html"), html);
  const dom = execFileSync(chrome, ["--headless", "--disable-gpu", "--no-first-run", `--user-data-dir=${join(tmp, "profile")}`,
    "--virtual-time-budget=5000", "--dump-dom", "file://" + join(tmp, "r.html")], { maxBuffer: 64 << 20 }).toString();
  const json = dom.match(/<pre id="out">([^<]*)<\/pre>/)[1];
  const urls = JSON.parse(json.replace(/&quot;/g, '"'));
  if (urls.length !== slots.length) throw new Error("Chrome returned " + urls.length + " images");
  mkdirSync(out, { recursive: true });
  slots.forEach((s, i) => writeFileSync(join(out, file(s)), Buffer.from(urls[i].split(",")[1], "base64")));
  writeFileSync(join(out, "Contents.json"), JSON.stringify({
    images: slots.map((s) => ({ filename: file(s), idiom: "mac", scale: s.scale, size: s.size })),
    info: { author: "xcode", version: 1 },
  }, null, 2) + "\n");
  console.log("wrote", slots.length, "PNGs to", out);
} finally {
  rmSync(tmp, { recursive: true, force: true });
}
