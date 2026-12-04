// Poster on a web canvas: plain HTML and CSS, no shader.
//
// Inside LayerThing the app has put the bridge on the page. Opened from the
// repo in a browser, the bridge loads from Bridge/ and stands in for the app.
// The accents are picked with the rng spice, so the same seed always picks the
// same words.

function loadBridge() {
  if (window.layerthing) return Promise.resolve(window.layerthing);
  return new Promise((resolve, reject) => {
    const script = document.createElement("script");
    script.src = new URL("../../../../libs/bridge/layerthing.js", import.meta.url);
    script.onload = () => resolve(window.layerthing);
    script.onerror = () => reject(new Error("poster: no bridge at " + script.src));
    document.head.append(script);
  });
}

const lt = await loadBridge();
const [look, { rng }] = await Promise.all([
  lt.look,
  lt.spiceURL("js/rng.js").then((url) => import(url)),
]);
lt.declare(look.dials);

const WORDS = [
  ["look", "dial", "roll", "lock", "spice", "board", "canvas", "state"],
  ["turn", "tune", "try", "keep", "mix", "place", "draw", "move"],
];

const sheet = document.getElementById("sheet");
let drawn = false;

const cased = (word, how) =>
  how === "upper" ? word.toUpperCase() : how === "title" ? word[0].toUpperCase() + word.slice(1) : word;

function draw() {
  const { width, height } = lt.canvas;
  if (!(width > 0 && height > 0)) return;
  const d = lt.dials;
  const columns = Math.max(1, Math.round(d.columns));
  const words = WORDS[d.set >= 0.5 ? 1 : 0];
  const rows = Math.ceil(words.length / columns);
  const pad = Math.round(width * 0.05);
  const dice = rng(d.seed, "accent");

  document.body.style.background = d.paper;
  Object.assign(sheet.style, {
    width: width + "px",
    height: height + "px",
    padding: pad + "px",
    gridTemplateColumns: `repeat(${columns}, 1fr)`,
    gridTemplateRows: `repeat(${rows}, 1fr)`,
    columnGap: pad * 0.6 + "px",
    color: d.ink,
    fontWeight: d.weight,
    letterSpacing: d.tracking + "em",
  });

  const cellWidth = (width - pad * 2 - pad * 0.6 * (columns - 1)) / columns;
  const cellHeight = (height - pad * 2) / rows;
  sheet.replaceChildren(
    ...words.map((word, i) => {
      const cell = document.createElement("div");
      cell.className = "cell";
      cell.style.borderTop = d.rules ? `${Math.max(1, Math.round(width / 400))}px solid ${d.ink}` : "none";
      const span = document.createElement("span");
      span.textContent = cased(word, d.casing);
      // A few words take the accent; the seed says which.
      if (dice.chance(0.3)) span.style.color = d.accent;
      const size = Math.min(cellHeight * 0.82, cellWidth * 0.5);
      span.style.fontSize = size + "px";
      cell.append(span);
      return cell;
    }),
  );
  // Shrink any word that is wider than its cell.
  for (const span of sheet.querySelectorAll("span")) {
    const over = span.scrollWidth / cellWidth;
    if (over > 0.96) span.style.fontSize = (parseFloat(span.style.fontSize) * 0.96) / over + "px";
  }

  requestAnimationFrame(() => {
    if (drawn) lt.frame();
    else lt.ready();
    drawn = true;
  });
}

let pending = false;
const schedule = () => {
  if (pending) return;
  pending = true;
  requestAnimationFrame(() => {
    pending = false;
    draw();
  });
};

sheet.addEventListener("click", () => lt.input("tap"));
lt.on("dials", schedule);
lt.on("size", schedule);
schedule();
