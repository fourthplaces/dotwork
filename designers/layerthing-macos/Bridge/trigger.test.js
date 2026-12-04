// Checks the bridge's `trigger` event: once per trigger the canvas takes, in the app (from the app's
// `trigger` message) and in a browser (from lt.input, before it returns), and never for other inputs.
// No Node or browser: run it with macOS's JavaScriptCore,
//   /System/Library/Frameworks/JavaScriptCore.framework/Versions/Current/Helpers/jsc -m Bridge/trigger.test.js
// Prints "trigger: ok" with the count, or throws with the failures. The page globals the bridge
// touches are stand-ins, just enough for it to load.

const here = (name) => import.meta.url.replace(/^file:\/\//, "").replace(/[^/]*$/, "") + name;
const say = typeof print === "function" ? print : console.log;

const failures = [];
let checks = 0;
const expect = (ok, what) => {
  checks += 1;
  if (!ok) failures.push(what);
};
const same = (a, b) => JSON.stringify(a) === JSON.stringify(b);

const LOOK = {
  name: "Trigger Look",
  outputs: [{ kind: "web", entry: "index.html" }],
  dials: [{ id: "stir", type: "number", min: 0, max: 1, default: 0 }],
  inputs: [
    { id: "tap", kind: "trigger" },
    { id: "poke", kind: "trigger" },
    { id: "scroll", kind: "number" },
  ],
  states: [
    { id: "calm", values: { stir: 0 } },
    { id: "stirred", values: { stir: 1 } },
  ],
  transitions: [
    { from: "calm", to: "stirred", when: "tap", duration: 1 },
    { from: "stirred", to: "calm", when: "tap", duration: 1 },
  ],
};

// A fresh page: in the app (a message handler) or a browser, with look.json there or not.
const page = ({ app, look }) => {
  const g = globalThis;
  delete g.layerthing;
  delete g.__layerthing;
  g.window = g;
  const posted = [];
  if (app) g.webkit = { messageHandlers: { layerthing: { postMessage: (m) => posted.push(m) } } };
  else delete g.webkit;
  g.document = { currentScript: null, body: null, documentElement: { setAttribute() {} }, addEventListener() {} };
  g.location = { protocol: app ? "layerthing:" : "file:", href: "file:///look/index.html", search: "", pathname: "/look/index.html" };
  g.addEventListener = () => {};
  g.innerWidth = 100;
  g.innerHeight = 100;
  g.history = { state: null, replaceState() {} };
  g.performance = { now: () => 0 };
  g.requestAnimationFrame = () => 0;
  g.setTimeout = () => 0;
  g.console = { log() {}, warn() {}, error() {} };
  g.URLSearchParams = class {
    has() {
      return false;
    }
    get() {
      return null;
    }
  };
  g.URL = class {
    constructor(rel, base) {
      const root = base === undefined ? "" : String(base.href ?? base).replace(/[^/]*$/, "");
      this.href = rel === "." ? root : root + rel;
      this.pathname = this.href;
    }
  };
  g.fetch = async () => (look ? { ok: true, json: async () => look } : { ok: false });
  load(here("layerthing.js"));
  const lt = g.layerthing;
  const heard = [];
  lt.on("trigger", (id) => heard.push(id));
  return { lt, posted, heard };
};

// MARK: - In the app

{
  const { lt, posted, heard } = page({ app: true, look: LOOK });
  expect(lt.bridge === "app", "app: bridge is app");
  expect(Array.isArray(lt.features) && lt.features.includes("trigger"), "app: features include trigger");

  // A tap from the page goes to the app; the event comes back when the app takes it, not before.
  lt.input("tap");
  expect(same(posted.at(-1), { type: "input", input: "tap", id: "tap" }), `app: posted ${JSON.stringify(posted.at(-1))}`);
  expect(heard.length === 0, `app: lt.input alone fired ${JSON.stringify(heard)}`);

  // Each trigger message is one event, even back to back with nothing rendered changing.
  __layerthing.receive({ type: "trigger", input: "tap" });
  __layerthing.receive({ type: "trigger", input: "poke" });
  __layerthing.receive({ type: "trigger", input: "poke" });
  expect(same(heard, ["tap", "poke", "poke"]), `app: heard ${JSON.stringify(heard)}`);

  // Dials and malformed messages fire nothing.
  __layerthing.receive({ type: "dials", dials: { stir: 0.5 }, changed: ["stir"] });
  __layerthing.receive({ type: "trigger" });
  expect(heard.length === 3, `app: extra events ${JSON.stringify(heard)}`);
}

// MARK: - In a browser running the look's states

{
  const { lt, heard } = page({ app: false, look: LOOK });
  await lt.look;
  await null;
  expect(lt.bridge === "browser", "browser: bridge is browser");
  expect(lt.features.includes("trigger"), "browser: features include trigger");

  lt.input("tap");
  expect(same(heard, ["tap"]), `browser: tap heard ${JSON.stringify(heard)} before lt.input returned`);
  lt.input("poke");
  lt.input("poke");
  expect(same(heard, ["tap", "poke", "poke"]), `browser: unanswered heard ${JSON.stringify(heard)}`);
  lt.input("scroll", 0.5);
  lt.input("nope");
  expect(heard.length === 3, `browser: other inputs fired ${JSON.stringify(heard)}`);
}

// MARK: - A file opened directly: no look, no states, no event (the page cues by itself)

{
  const { lt, heard } = page({ app: false, look: null });
  await lt.look;
  await null;
  lt.input("tap");
  expect(heard.length === 0, `file: heard ${JSON.stringify(heard)}`);
}

if (failures.length) throw new Error(`trigger: ${failures.length} of ${checks} failed:\n  ${failures.join("\n  ")}`);
say(`trigger: ok (${checks} checks)`);
