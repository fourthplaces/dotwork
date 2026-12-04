// The LayerThing web bridge: window.layerthing for a page's dials, size and
// frames. See docs/CONTRACT.md, "Web bridge".
//
// Inside LayerThing the app injects this at document start and talks to it
// through window.__layerthing.receive and webkit.messageHandlers.layerthing.
// Opened in a plain browser with a <script> tag, it stands in for the app:
// declare() seeds lt.dials from the defaults, URL query values override them
// (?seed=b7&ink1=%23ff48b0, or ?dials={json}), and a small floating panel
// changes them. ?panel=0 hides the panel; ?w=1080&h=1350 fixes the size.
//
// Spices and look.json: lt.spice("glsl/hash.glsl") resolves to the spice's
// source text and lt.spiceURL(name) to its address (for import()). Inside
// LayerThing they come from /_spices/ on the canvas's own origin; in a browser,
// from the look folder's spices/ first, then the spices/ folder next to the
// bridge/ folder this file was loaded from. lt.look resolves to the page's
// look.json, or null when there is none (a url canvas).
//
// States: inside LayerThing the app runs a look's states and sends the page the
// values with the states applied. In a browser this file runs them itself, with
// a port of the engine's StateMachine (below, checked by states.test.js): once
// the page declares its dials or calls ready(), a look.json with states starts
// moving, lt.input(id, value) changes an input or fires a trigger, and the panel
// gets a States section. ?states=0 leaves them off.
// Plain ES2020, no dependencies.

(() => {
  "use strict";

  // ---- States: the engine's StateMachine and Dials.clamp, line for line in JS ----
  //
  // Engine/Sources/LayerThingEngine/StateMachine.swift and Dials.swift. A pure function: the same
  // look, inputs, input history and time give the same values. libs/bridge/states.test.js checks it
  // against the engine's own answers in libs/bridge/states.vectors.json. Only a browser runs it: inside
  // LayerThing the app evaluates the states and sends the page the values.
  const states = (() => {
    const has = (object, key) => object != null && Object.prototype.hasOwnProperty.call(object, key);
    const isNumber = (v) => typeof v === "number";
    const isString = (v) => typeof v === "string";
    const isFiniteNumber = (v) => isNumber(v) && Number.isFinite(v);
    // Swift's min, max and .rounded() (halves away from zero), which treat NaN and halves their own way.
    const min = (x, y) => (y < x ? y : x);
    const max = (x, y) => (y >= x ? y : x);
    const roundHalfAway = (x) => Math.sign(x) * Math.round(Math.abs(x));
    // Swift's Double("..."): decimal and hex numbers, inf, infinity and nan. Null when it isn't one.
    const toDouble = (text) => {
      if (/^[+-]?(\d+\.?\d*|\.\d+)([eE][+-]?\d+)?$/.test(text)) return Number(text);
      const h = /^([+-]?)0x([0-9a-f]*)\.?([0-9a-f]*)(?:p([+-]?\d+))?$/i.exec(text);
      if (h && (h[2] || h[3])) {
        const mantissa = parseInt(h[2] || "0", 16) + (h[3] ? parseInt(h[3], 16) / 16 ** h[3].length : 0);
        return (h[1] === "-" ? -1 : 1) * mantissa * 2 ** Number(h[4] || 0);
      }
      const m = /^([+-]?)(inf|infinity|nan)$/i.exec(text);
      if (!m) return null;
      return m[2].toLowerCase() === "nan" ? NaN : m[1] === "-" ? -Infinity : Infinity;
    };
    // Trims what Swift's .whitespaces trims: spaces and tabs, not line breaks.
    const trim = (text) => text.replace(/^[\t\p{Zs}]+|[\t\p{Zs}]+$/gu, "");
    const same = (a, b) => {
      if (a === b) return true;
      if (typeof a !== "object" || typeof b !== "object" || a === null || b === null) return false;
      if (Array.isArray(a) !== Array.isArray(b)) return false;
      const keys = Object.keys(a);
      return keys.length === Object.keys(b).length && keys.every((k) => has(b, k) && same(a[k], b[k]));
    };

    // ---- Dials.clamp ----

    // Digits after the point in a number's shortest form (0.25 is 2, 1e-7 is 7, 3 is 0).
    const decimals = (x) => {
      if (!Number.isFinite(x)) return 0;
      const [digits, exponent] = String(Math.abs(x)).split("e");
      const after = (digits.split(".")[1] || "").length - Number(exponent || 0);
      return Math.min(15, Math.max(0, after));
    };
    const rounded = (n, places) => {
      const scale = 10 ** places;
      if (!(Math.abs(n) * scale < 9007199254740992)) return n;
      return roundHalfAway(n * scale) / scale;
    };
    const wholeNumber = (n) => (isFiniteNumber(n) && Number.isInteger(n) && Math.abs(n) <= 9007199254740992 ? n : null);
    const canonical = (hex) => {
      if (!isString(hex)) return null;
      const m = /^#?([0-9a-fA-F]{6}|[0-9a-fA-F]{8})$/.exec(trim(hex));
      return m ? `#${m[1].toLowerCase()}` : null;
    };
    const parseColor = (hex) => {
      const c = canonical(hex);
      if (!c) return null;
      const byte = (i) => parseInt(c.slice(1 + 2 * i, 3 + 2 * i), 16) / 255;
      return { r: byte(0), g: byte(1), b: byte(2), a: c.length === 9 ? byte(3) : 1 };
    };
    const byteHex = (x) => {
      const n = roundHalfAway(max(0, min(1, Number.isNaN(x) ? 0 : x)) * 255);
      return n.toString(16).padStart(2, "0");
    };
    // #rrggbb, or #rrggbbaa when not opaque.
    const hex = (r, g, b, a) => {
      const alpha = roundHalfAway(max(0, min(1, a)) * 255);
      return `#${byteHex(r)}${byteHex(g)}${byteHex(b)}` + (alpha === 255 ? "" : alpha.toString(16).padStart(2, "0"));
    };

    // The value in the spec's type and range, or undefined when it can't be used.
    const clamped = (spec, value) => {
      switch (spec.type) {
        case "number": {
          let n = isNumber(value) ? value : typeof value === "boolean" ? Number(value) : null;
          if (n === null || !Number.isFinite(n)) return undefined;
          const step = isFiniteNumber(spec.step) && spec.step > 0 ? spec.step : null;
          // Snap to the step first, then clamp, so the bounds always win.
          if (step) {
            const base = isFiniteNumber(spec.min) ? spec.min : 0;
            n = base + roundHalfAway((n - base) / step) * step;
          }
          if (isFiniteNumber(spec.min)) n = max(spec.min, n);
          if (isFiniteNumber(spec.max)) n = min(spec.max, n);
          if (step) n = rounded(n, Math.max(decimals(step), decimals(spec.min ?? 0), decimals(spec.max ?? 0)));
          return Number.isFinite(n) ? n : undefined;
        }
        case "bool":
          if (typeof value === "boolean") return value;
          return isFiniteNumber(value) ? value !== 0 : undefined;
        case "color":
          return canonical(value) ?? undefined;
        case "choice": {
          const options = Array.isArray(spec.options) ? spec.options : null;
          if (isString(value)) return !options || options.includes(value) ? value : undefined;
          const i = wholeNumber(value);
          return options && i !== null && i >= 0 && i < options.length ? options[i] : undefined;
        }
        case "seed": {
          if (isString(value)) return value;
          const i = wholeNumber(value);
          return i === null ? undefined : String(i);
        }
        default:
          return value;
      }
    };

    // A value brought into its dial's type and range; what can't be used falls back to the default.
    const clamp = (spec, value) => clamped(spec, value) ?? clamped(spec, spec.default) ?? spec.default;

    // The look's defaults with overrides on top, every value clamped.
    const resolved = (specs, overrides) => {
      const out = {};
      for (const spec of specs) out[spec.id] = clamp(spec, has(overrides, spec.id) ? overrides[spec.id] : spec.default);
      return out;
    };

    // ---- Curves ----

    const curveArguments = (text) => {
      const open = text.indexOf("(");
      if (open < 0 || !text.endsWith(")")) return [];
      const parts = text.slice(open + 1, -1).split(",").map(toDouble);
      return parts.includes(null) ? [] : parts;
    };

    // A curve's name to its parts, or null for a name this doesn't know. Empty means linear.
    const parseCurve = (name) => {
      const text = String(name).replace(/ /g, "");
      switch (text) {
        case "":
        case "linear": return { kind: "linear" };
        case "easeIn": return { kind: "cubic", p: [0.42, 0, 1, 1] };
        case "easeOut": return { kind: "cubic", p: [0, 0, 0.58, 1] };
        case "easeInOut": return { kind: "cubic", p: [0.42, 0, 0.58, 1] };
        case "spring": return { kind: "spring", bounce: 0 };
      }
      const args = curveArguments(text);
      if (text.startsWith("cubic(") && args.length === 4) {
        return { kind: "cubic", p: [min(1, max(0, args[0])), args[1], min(1, max(0, args[2])), args[3]] };
      }
      if (text.startsWith("spring(") && args.length === 1) return { kind: "spring", bounce: min(0.9, max(0, args[0])) };
      return null;
    };

    // y at x on the CSS cubic-bezier through (0,0), (x1,y1), (x2,y2), (1,1).
    const bezier = (x, x1, y1, x2, y2) => {
      const coordinate = (s, p1, p2) => {
        const c = 3 * p1, b = 3 * (p2 - p1) - c, a = 1 - c - b;
        return ((a * s + b) * s + c) * s;
      };
      const slope = (s, p1, p2) => {
        const c = 3 * p1, b = 3 * (p2 - p1) - c, a = 1 - c - b;
        return (3 * a * s + 2 * b) * s + c;
      };
      let s = x;
      for (let i = 0; i < 8; i++) {
        const error = coordinate(s, x1, x2) - x;
        if (Math.abs(error) < 1e-7) return coordinate(s, y1, y2);
        const d = slope(s, x1, x2);
        if (Math.abs(d) < 1e-6) break;
        s -= error / d;
      }
      let lo = 0, hi = 1;
      s = x;
      for (let i = 0; i < 60; i++) {
        const value = coordinate(s, x1, x2);
        if (Math.abs(value - x) < 1e-7) break;
        if (value < x) lo = s;
        else hi = s;
        s = (lo + hi) / 2;
      }
      return coordinate(s, y1, y2);
    };

    // A transition's curve as a function from 0-1 time to 0-1 progress (springs overshoot in
    // between): linear, easeIn, easeOut, easeInOut, cubic(x1, y1, x2, y2), spring, spring(bounce).
    // Anything else is linear.
    const curve = (name) => {
      const c = parseCurve(name ?? "") || { kind: "linear" };
      return (t) => {
        if (t <= 0) return 0;
        if (t >= 1) return 1;
        if (c.kind === "cubic") return bezier(t, ...c.p);
        if (c.kind === "spring") {
          // A damped spring tuned to settle within 1% by t = 1.
          const zeta = 1 - c.bounce;
          if (zeta >= 1) {
            const w = 6.6;
            return 1 - (1 + w * t) * Math.exp(-w * t);
          }
          const w = 4.6 / zeta;
          const wd = w * Math.sqrt(1 - zeta * zeta);
          return 1 - Math.exp(-zeta * w * t) * (Math.cos(wd * t) + zeta * w / wd * Math.sin(wd * t));
        }
        return t;
      };
    };

    // ---- Conditions ----

    // A transition's `when`: an input name, or `<input> <op> <value>`. Null when it can't be read.
    const parseCondition = (text) => {
      for (const op of ["==", "!=", "<=", ">=", "<", ">"]) {
        const at = text.indexOf(op);
        if (at < 0) continue;
        const input = trim(text.slice(0, at));
        let raw = trim(text.slice(at + op.length));
        if (!input || !raw) return null;
        let value;
        const q = raw[0];
        if (raw.length >= 2 && (q === '"' || q === "'") && raw[raw.length - 1] === q) value = raw.slice(1, -1);
        else if (toDouble(raw) !== null) value = toDouble(raw);
        else if (raw === "true" || raw === "false") value = raw === "true";
        else value = raw;
        return { input, op, value };
      }
      const input = trim(text);
      if (!input || input.includes(" ")) return null;
      return { input, op: null, value: null };
    };

    const compare = (op, x, y) => {
      switch (op) {
        case "==": return x === y;
        case "!=": return x !== y;
        case "<": return x < y;
        case "<=": return x <= y;
        case ">": return x > y;
        default: return x >= y;
      }
    };

    const holds = (c, inputs, trigger, triggers) => {
      if (c.op === null) {
        if (triggers.has(c.input)) return trigger === c.input;
        const v = has(inputs, c.input) ? inputs[c.input] : undefined;
        if (typeof v === "boolean") return v;
        if (isNumber(v)) return v !== 0;
        if (isString(v)) return v !== "";
        return false;
      }
      if (triggers.has(c.input) || !has(inputs, c.input)) return false;
      const current = inputs[c.input];
      if (isNumber(current) && isNumber(c.value)) return compare(c.op, current, c.value);
      if (isNumber(current) && isString(c.value)) {
        const y = toDouble(c.value);
        return y === null ? c.op === "!=" : compare(c.op, current, y);
      }
      const equal = same(current, c.value);
      if (c.op === "==") return equal;
      if (c.op === "!=") return !equal;
      return false;
    };

    // ---- Layers ----

    // Between two dial values at p. Discrete types take b throughout when discreteTakesTarget,
    // else the nearer end.
    const mix = (a, b, p, type, discreteTakesTarget) => {
      const discrete = discreteTakesTarget ? b : p < 0.5 ? a : b;
      if (type === "number") {
        return isNumber(a) && isNumber(b) ? a + (b - a) * p : discrete;
      }
      if (type === "color") {
        const x = parseColor(a), y = parseColor(b);
        if (!x || !y) return discrete;
        const lerp = (u, v) => u + (v - u) * p;
        return hex(lerp(x.r, y.r), lerp(x.g, y.g), lerp(x.b, y.b), lerp(x.a, y.a));
      }
      return discrete;
    };

    const layersOf = (look) => {
      const declared = look.layers || [];
      const dialIDs = (look.dials || []).map((d) => d.id);
      const owner = new Map();
      for (const layer of declared) {
        for (const dial of layer.dials || []) if (dialIDs.includes(dial) && !owner.has(dial)) owner.set(dial, layer.id);
      }
      const layerIDs = new Set(declared.map((l) => l.id));
      const layerOf = (state) => (state.layer != null && layerIDs.has(state.layer) ? state.layer : "");
      const all = look.states || [];
      const stateLayer = new Map();
      for (const state of all) if (!stateLayer.has(state.id)) stateLayer.set(state.id, layerOf(state));

      const make = (id, spec) => {
        const own = all.filter((s) => layerOf(s) === id);
        const byID = new Map();
        for (const state of own) if (!byID.has(state.id)) byID.set(state.id, state);
        const transitions = (look.transitions || []).filter((t) => (t.layer ?? stateLayer.get(t.to) ?? "") === id);
        const initial = spec && spec.initial != null && byID.has(spec.initial) ? spec.initial : own.length ? own[0].id : null;
        return { id, dials: dialIDs.filter((d) => (owner.get(d) ?? "") === id), states: byID, initial,
                 blend: (spec && spec.blend) || null, transitions };
      };

      const out = declared.filter((l) => l.id !== "").map((l) => make(l.id, l));
      const fallback = make("", null);
      if (fallback.dials.length || fallback.states.size) out.unshift(fallback);
      return out;
    };

    // Caps zero-length chains such as A -> B -> A that would otherwise never settle.
    const maxSteps = 10000;

    // One layer worked forward through the input history to the evaluated time.
    const runLayer = (layer, base, specs, startInputs, triggers, events, time) => {
      const inputs = { ...startInputs };
      let motion = { moving: false, state: layer.initial };
      let steps = 0;
      const heading = () => (motion.moving ? motion.to : motion.state);

      const target = (state) => {
        const values = (state != null && layer.states.has(state) && layer.states.get(state).values) || {};
        const out = {};
        for (const dial of layer.dials) {
          if (has(values, dial)) out[dial] = values[dial];
          else if (has(base, dial)) out[dial] = base[dial];
        }
        return out;
      };

      const clampAll = (values) => {
        const out = {};
        for (const id of Object.keys(values)) out[id] = specs.has(id) ? clamp(specs.get(id), values[id]) : values[id];
        return out;
      };

      const valuesAt = (t) => {
        if (!motion.moving) return clampAll(target(motion.state));
        const p = motion.curve(min(1, max(0, (t - motion.start) / motion.duration)));
        const goal = target(motion.to);
        const pick = (values, dial) => (has(values, dial) ? values[dial] : undefined);
        const out = {};
        for (const dial of layer.dials) {
          const to = pick(goal, dial) ?? null;
          const from = has(motion.from, dial) ? motion.from[dial] : to;
          out[dial] = mix(from, to, p, specs.has(dial) ? specs.get(dial).type : undefined, true);
        }
        return clampAll(out);
      };

      const statusAt = (t) => motion.moving
        ? { state: motion.to, progress: min(1, max(0, (t - motion.start) / motion.duration)) }
        : { state: motion.state, progress: 1 };

      const candidate = (trigger) => {
        const now = heading();
        for (const transition of layer.transitions) {
          if (!(transition.from === "*" || transition.from === now)) continue;
          if (transition.to === now || !layer.states.has(transition.to)) continue;
          const when = isString(transition.when) ? trim(transition.when) : "";
          if (!when) {
            if (!motion.moving) return transition;   // automatic: only once the layer has arrived
            continue;
          }
          const condition = parseCondition(when);
          if (condition && holds(condition, inputs, trigger, triggers)) return transition;
        }
        return null;
      };

      // Fire whatever transitions hold at t. A trigger fires at most one; zero-length transitions
      // can chain into more at the same moment.
      const check = (t, trigger) => {
        while (steps < maxSteps) {
          if (motion.moving && !motion.interruptible) return;
          const transition = candidate(trigger);
          if (!transition) return;
          steps += 1;
          trigger = null;
          const duration = max(0, transition.duration ?? 0);
          if (duration === 0) {
            motion = { moving: false, state: transition.to };
          } else {
            motion = { moving: true, from: valuesAt(t), to: transition.to, start: t, duration,
                       curve: curve(transition.curve), interruptible: transition.interruptible ?? true };
            return;
          }
        }
      };

      // Finish transitions that end by t, letting each arrival start the next. Arriving in a state a
      // second time between events means a loop that repeats exactly, so whole laps are skipped.
      const advance = (t) => {
        let arrivals = new Map();
        while (motion.moving && motion.start + motion.duration <= t && steps < maxSteps) {
          const to = motion.to;
          let arrived = motion.start + motion.duration;
          const last = arrivals.get(to);
          if (last !== undefined && arrived > last) {
            const lap = arrived - last;
            let laps = Math.floor((t - arrived) / lap);
            if (arrived + laps * lap > t) laps -= 1;
            if (laps >= 1) {
              arrived += laps * lap;
              arrivals = new Map();
            }
          }
          arrivals.set(to, arrived);
          motion = { moving: false, state: to };
          check(arrived, null);
        }
      };

      const blended = (blend) => {
        const stops = (Array.isArray(blend.stops) ? blend.stops : [])
          .filter((s) => Array.isArray(s) && s.length >= 2 && isNumber(s[0]) && isString(s[1]) && layer.states.has(s[1]))
          .map((s) => ({ at: s[0], state: s[1] }))
          .sort((a, b) => a.at - b.at);
        if (!stops.length) return [clampAll(target(layer.initial)), { state: layer.initial, progress: 1 }];
        const first = stops[0], last = stops[stops.length - 1];
        const x = has(inputs, blend.input) && isNumber(inputs[blend.input]) ? inputs[blend.input] : first.at;
        if (x <= first.at) return [clampAll(target(first.state)), { state: first.state, progress: 1 }];
        if (x >= last.at) return [clampAll(target(last.state)), { state: last.state, progress: 1 }];
        let upper = stops.findIndex((s) => s.at > x);
        if (upper < 0) upper = stops.length - 1;
        const a = stops[upper - 1], b = stops[upper];
        const p = b.at === a.at ? 1 : (x - a.at) / (b.at - a.at);
        const from = target(a.state), to = target(b.state);
        const out = {};
        for (const dial of layer.dials) {
          out[dial] = mix(has(from, dial) ? from[dial] : null, has(to, dial) ? to[dial] : null, p,
                          specs.has(dial) ? specs.get(dial).type : undefined, false);
        }
        return [clampAll(out), { state: p < 0.5 ? a.state : b.state, progress: 1 }];
      };

      if (layer.blend) {
        for (const event of events) if (!triggers.has(event.input)) inputs[event.input] = event.value;
        return blended(layer.blend);
      }
      check(0, null);
      for (const event of events) {
        advance(event.time);
        if (triggers.has(event.input)) {
          check(event.time, event.input);
        } else {
          inputs[event.input] = event.value;
          check(event.time, null);
        }
      }
      advance(time);
      return [valuesAt(time), statusAt(time)];
    };

    // Every dial's value at `time` (seconds since the look started), and each layer's
    // { state, progress } by layer id ("" for the default layer). `inputs` hold from the start;
    // `events` ({ time, input, value }, value true for a trigger tap) change them later. `base` is
    // the canvas's own dial values over the look's defaults.
    const evaluate = (look, { inputs = {}, events = [], time = 0, base } = {}) => {
      const dials = look.dials || [];
      const baseValues = resolved(dials, base);
      const now = max(0, time);
      const sorted = events
        .map((event, i) => [{ time: event.time, input: event.input, value: has(event, "value") ? event.value : true }, i])
        .sort((a, b) => a[0].time - b[0].time || a[1] - b[1])
        .map(([event]) => event)
        .filter((event) => event.time <= now);
      const triggers = new Set((look.inputs || []).filter((i) => i.kind === "trigger").map((i) => i.id));
      const specs = new Map();
      for (const spec of dials) if (!specs.has(spec.id)) specs.set(spec.id, spec);

      const values = { ...baseValues };
      const layers = {};
      for (const layer of layersOf(look)) {
        const [layerValues, status] = runLayer(layer, baseValues, specs, inputs, triggers, sorted, now);
        Object.assign(values, layerValues);
        layers[layer.id] = status;
      }
      return { values, layers };
    };

    return { evaluate, clamp, resolved, rounded, curve, parseCurve };
  })();

  // With no window (JavaScriptCore, for libs/bridge/states.test.js) there is nothing else to do.
  if (typeof window === "undefined") {
    globalThis.layerthingStates = states;
    return;
  }

  if (window.layerthing && window.layerthing.bridge) return;

  const native = window.webkit && window.webkit.messageHandlers && window.webkit.messageHandlers.layerthing;
  const post = (message) => {
    if (native) native.postMessage(message);
  };
  // Where this file was loaded from, in a browser. Injected by the app, it has no address.
  const script = document.currentScript || document.querySelector("script[src$='layerthing.js']");
  const bridgeURL = script && script.src ? script.src : null;
  const params = new URLSearchParams(location.search);
  const fixed = native ? null : [Number(params.get("w")) || 0, Number(params.get("h")) || 0];
  const listeners = { dials: new Set(), size: new Set() };
  const specs = new Map();
  let panel = null;

  const emit = (event, ...args) => {
    for (const fn of listeners[event]) {
      try {
        fn(...args);
      } catch (error) {
        report(error);
      }
    }
  };

  const report = (error) => {
    if (!native) return console.error(error);
    post({ type: "log", level: "error", text: String((error && error.stack) || error) });
  };

  // The page's look: its folder and parsed look.json, or null. Looked up once.
  let lookFound = null;
  const findLook = () => {
    if (lookFound) return lookFound;
    const at = async (dir) => {
      const response = await fetch(new URL("look.json", dir)).catch(() => null);
      return response && response.ok ? { folder: dir, json: await response.json() } : null;
    };
    lookFound = (async () => {
      // In the app a look canvas's origin is its look folder; a url canvas has no look.
      if (native) return location.protocol === "layerthing:" ? at(new URL("/", location.href)) : null;
      // In a browser: the nearest look.json at or above the page, no higher than the folder holding Bridge/.
      const top = bridgeURL ? new URL("../", bridgeURL).href : null;
      let dir = new URL("./", location.href);
      for (let i = 0; i < 6; i++) {
        const found = await at(dir);
        if (found || dir.pathname === "/" || dir.href === top) return found;
        dir = new URL("../", dir);
      }
      return null;
    })();
    return lookFound;
  };

  // A spice's address: the look's own copy first, then the drawer, as the app serves them.
  const spiceURL = async (name) => {
    if (native) {
      if (location.protocol !== "layerthing:") throw new Error(`layerthing: no spices for ${location.origin}: only look canvases have them`);
      return new URL(`/_spices/${name}`, location.href).href;
    }
    const look = await findLook().catch(() => null);
    if (look) {
      const own = new URL(`spices/${name}`, look.folder);
      const response = await fetch(own, { method: "HEAD" }).catch(() => null);
      if (response && response.ok) return own.href;
    }
    if (!bridgeURL) throw new Error(`layerthing: no spice drawer for "${name}": load layerthing.js with <script src>`);
    return new URL(`../spices/${name}`, bridgeURL).href;
  };

  // Browser-only parts, filled in below when the page is not inside LayerThing.
  const browser = {};

  const lt = {
    bridge: native ? "app" : "browser",
    canvas: {
      id: native ? "" : "browser",
      width: (fixed && fixed[0]) || window.innerWidth,
      height: (fixed && fixed[1]) || window.innerHeight,
      output: "web",
    },
    dials: {},

    // on("dials", (dials, changed) => ...) or on("size", ({ width, height }) => ...).
    // Returns a function that stops listening.
    on(event, fn) {
      if (!listeners[event]) throw new Error(`layerthing: no event "${event}"`);
      listeners[event].add(fn);
      return () => listeners[event].delete(fn);
    },

    // Dial specs as in look.json. Values not set yet take their defaults.
    declare(list) {
      for (const spec of list) {
        if (!spec || !spec.id) continue;
        specs.set(spec.id, spec);
        if (native) {
          if (!(spec.id in lt.dials)) lt.dials[spec.id] = spec.default;
        } else browser.declare(spec);
      }
      post({ type: "declare", dials: list });
      if (!native) browser.declared();
    },

    ready() {
      document.documentElement.dataset.layerthing = "ready";
      post({ type: "ready" });
      if (!native) browser.ready();
    },

    // Change one of the look's inputs: input("scroll", 0.4), input("theme", "dark"), or fire a
    // trigger with input("tap"). In a browser the bridge runs the look's states itself. Inside
    // LayerThing it sends { type: "input", input, value } to the app, which runs the states there;
    // until the app acts on that message, inputs in the app come from its panel and from Claude.
    input(id, value) {
      if (native) post(value === undefined ? { type: "input", input: id } : { type: "input", input: id, value });
      else browser.input(id, value);
    },

    frame() {
      post({ type: "frame" });
    },

    log(text, level = "info") {
      if (!native) return console.log(text);
      post({ type: "log", level, text: String(text) });
    },

    // The page's look.json, parsed, or null when it has none.
    get look() {
      return findLook().then((found) => found && found.json);
    },

    // A spice by its path in the drawer ("glsl/hash.glsl", "js/rng.js"): its address, or its source text.
    spiceURL,
    async spice(name) {
      const url = await spiceURL(name);
      const response = await fetch(url);
      if (!response.ok) throw new Error(`layerthing: no spice "${name}" (${response.status} for ${url})`);
      return response.text();
    },
  };

  // Merge values in and tell listeners which ids changed.
  const setDials = (values, changed) => {
    const ids = changed || Object.keys(values).filter((id) => !same(lt.dials[id], values[id]));
    Object.assign(lt.dials, values);
    if (panel) panel.sync();
    if (ids.length) emit("dials", lt.dials, ids);
  };

  const setSize = (width, height) => {
    if (width === lt.canvas.width && height === lt.canvas.height) return false;
    lt.canvas.width = width;
    lt.canvas.height = height;
    return true;
  };

  const same = (a, b) => a === b || JSON.stringify(a) === JSON.stringify(b);

  window.__layerthing = {
    receive(message) {
      const m = typeof message === "string" ? JSON.parse(message) : message;
      if (!m) return;
      if (m.type === "init") {
        // Sent twice: at document start and after load. Each time, everyone hears it all.
        Object.assign(lt.canvas, m.canvas || {});
        emit("size", { width: lt.canvas.width, height: lt.canvas.height });
        const values = m.dials || {};
        setDials(values, Object.keys(values));
      } else if (m.type === "dials") {
        setDials(m.dials || {}, m.changed);
      } else if (m.type === "size") {
        if (setSize(m.width, m.height)) emit("size", { width: m.width, height: m.height });
      }
    },
  };

  window.layerthing = lt;

  if (native) {
    window.addEventListener("error", (e) => report(e.error || `${e.message} (${e.filename}:${e.lineno})`));
    window.addEventListener("unhandledrejection", (e) => report(e.reason));
    return;
  }

  // ---- Outside LayerThing: sizes from the window, values from the URL, a panel. ----

  window.addEventListener("resize", () => {
    if (fixed && fixed[0] && fixed[1]) return;
    if (setSize(window.innerWidth, window.innerHeight)) emit("size", { width: lt.canvas.width, height: lt.canvas.height });
  });

  let urlDials = {};
  try {
    urlDials = JSON.parse(params.get("dials") || "{}");
  } catch (error) {
    console.error("layerthing: ?dials is not JSON", error);
  }

  const parse = (spec, text) => {
    if (spec.type === "number") return Number(text);
    if (spec.type === "bool") return text === "1" || text === "true";
    if (spec.type === "color") return text.startsWith("#") ? text : `#${text}`;
    return text;
  };

  const fromURL = (spec) => {
    if (spec.id in urlDials) return clamp(spec, urlDials[spec.id]);
    if (params.has(spec.id)) return clamp(spec, parse(spec, params.get(spec.id)));
    return spec.default;
  };

  // The engine's Dials.clamp: numbers snap to the step, then stay within min and max; colours become
  // lowercase #rrggbb or #rrggbbaa; anything of the wrong type falls back to the default.
  const clamp = states.clamp;

  // The dial values the panel shows and the address keeps: the canvas's own values. With states
  // running, lt.dials is these with the states applied, as the app sends a page its rendered values.
  const base = {};

  browser.declare = (spec) => {
    if (!(spec.id in base)) base[spec.id] = fromURL(spec);
    if (!(spec.id in lt.dials)) lt.dials[spec.id] = base[spec.id];
  };

  browser.declared = () => {
    showPanel();
    if (machine) refresh();
    else startStates();
  };

  // Keep changed values in the address, so a reload or a shared link shows the same picture.
  const remember = () => {
    const q = new URLSearchParams();
    for (const key of ["w", "h", "panel", "states"]) if (params.has(key)) q.set(key, params.get(key));
    for (const [id, spec] of specs) {
      const v = base[id];
      if (!same(v, spec.default)) q.set(id, typeof v === "number" ? String(Number(v.toPrecision(6))) : String(v));
    }
    const search = q.toString();
    history.replaceState(null, "", search ? `?${search}` : location.pathname);
  };

  // New canvas values for these dials: to the page as they are, or through the states.
  const show = (ids) => {
    remember();
    if (machine) return refresh();
    for (const id of ids) lt.dials[id] = base[id];
    if (panel) panel.sync();
    emit("dials", lt.dials, ids);
  };

  const change = (id, value) => {
    base[id] = value;
    show([id]);
  };

  // A roll lands each dial in its sweet spot, as the app's roll does, then clamps like the app.
  const roll = (spec) => clamp(spec, rollOne(spec));

  const rollOne = (spec) => {
    const sweet = spec.sweet || [];
    const pick = (list) => list[Math.floor(Math.random() * list.length)];
    if (spec.type === "number") {
      const lo = typeof sweet[0] === "number" ? sweet[0] : spec.min ?? 0;
      const hi = typeof sweet[1] === "number" ? sweet[1] : spec.max ?? 1;
      if (!Number.isFinite(hi - lo)) return spec.default;
      if (lo === hi) return lo;
      const v = Math.min(lo, hi) + Math.random() * Math.abs(hi - lo);
      if (spec.step != null) return v;
      // No step: rounded to 4 significant decimals of the dial's range, so 0 to 1 rolls to 0.0001.
      let range = Math.abs(hi - lo);
      if (Number.isFinite(spec.min) && Number.isFinite(spec.max) && spec.max > spec.min) range = spec.max - spec.min;
      return states.rounded(v, Math.max(0, Math.min(15, 4 - Math.floor(Math.log10(range)))));
    }
    if (spec.type === "color") {
      if (sweet.length) return pick(sweet);
      return `#${Math.floor(Math.random() * 0x1000000).toString(16).padStart(6, "0")}`;
    }
    if (spec.type === "bool") return Math.random() < 0.5;
    if (spec.type === "choice") {
      const pool = sweet.filter((v) => typeof v === "string");
      return pick(pool.length ? pool : spec.options || [spec.default]) ?? spec.default;
    }
    if (spec.type === "seed") return Array.from({ length: 6 }, () => pick("abcdefghjkmnpqrstuvwxyz23456789")).join("");
    return spec.default;
  };

  const rollAll = (reset) => {
    const ids = [];
    for (const [id, spec] of specs) {
      if (spec.hidden) continue;
      // As in the app, a roll leaves dials that cost more than a redraw (rebake and the like).
      if (!reset && spec.cost != null && spec.cost !== "live") continue;
      base[id] = reset ? spec.default : roll(spec);
      ids.push(id);
    }
    show(ids);
  };

  // ---- States in a browser ----
  //
  // When look.json has states, the bridge runs them as the app does (App/Sources/Model/
  // CanvasModel+States.swift): the clock starts at the page's first lt.ready(), or a second after
  // load if it never calls it; input changes are kept as events at canvas time; while a layer
  // moves, the page gets a "dials" event every animation frame, then nothing. Whenever every
  // layer rests, the history starts over from there, so it never grows while the page sits still.
  // ?states=0 leaves the states off: the page shows its dial values as they are.

  let machine = null;
  let ticking = false;

  const startStates = () => {
    if (params.get("states") === "0") return;
    findLook().then((found) => {
      const look = found && found.json;
      if (machine || !look || !Array.isArray(look.states) || !look.states.length) return;
      machine = { look, inputs: {}, layers: {}, start: null, epoch: 0, epochInputs: {}, epochStates: {}, events: [] };
      if (fallbackStart) startClock();
      refresh();
      if (panel) build();
    }, (error) => console.error("layerthing: states:", error));
  };

  const now = () => performance.now() / 1000;
  const canvasTime = () => (machine && machine.start !== null ? Math.max(0, now() - machine.start) : 0);

  let fallbackStart = false;
  const startClock = () => {
    if (!machine || machine.start !== null) return;
    Object.assign(machine, { start: now(), epoch: 0, epochInputs: { ...machine.inputs }, epochStates: {}, events: [] });
    refresh();
  };

  browser.ready = () => {
    startStates();
    startClock();
  };
  window.addEventListener("load", () => setTimeout(() => {
    fallbackStart = true;
    startClock();
  }, 1000));

  // The look with each layer starting where it rested at the epoch.
  const rebased = (look) => {
    const resting = machine.epochStates;
    if (!Object.keys(resting).length) return look;
    const declared = new Set((look.layers || []).map((l) => l.id));
    const layerOf = (state) => (state.layer != null && declared.has(state.layer) ? state.layer : "");
    const all = look.states || [];
    const copy = { ...look };
    if (look.layers) {
      copy.layers = look.layers.map((layer) => {
        const state = resting[layer.id];
        return state !== undefined && all.some((s) => s.id === state && layerOf(s) === layer.id) ? { ...layer, initial: state } : layer;
      });
    }
    // The default layer starts in its first state, so put the resting one first.
    if (resting[""] !== undefined) {
      const index = all.findIndex((s) => s.id === resting[""] && layerOf(s) === "");
      if (index >= 0) copy.states = [all[index], ...all.slice(0, index), ...all.slice(index + 1)];
    }
    return copy;
  };

  // Bring lt.dials to now, tell the page what changed, and keep ticking while a layer moves.
  const refresh = () => {
    const time = canvasTime();
    const events = machine.events.map((e) => ({ ...e, time: e.time - machine.epoch }));
    const evaluation = states.evaluate(rebased(machine.look), {
      inputs: machine.epochInputs, events, time: time - machine.epoch, base,
    });
    const rendered = { ...base, ...evaluation.values };
    const layers = evaluation.layers;
    if (layers[""] && layers[""].state === null) delete layers[""];
    const moving = Object.values(layers).some((l) => l.progress < 1);
    machine.layers = layers;
    if (!moving && machine.events.length) {
      machine.epoch = time;
      machine.epochInputs = { ...machine.inputs };
      machine.epochStates = {};
      for (const [id, l] of Object.entries(layers)) if (l.state !== null) machine.epochStates[id] = l.state;
      machine.events = [];
    }
    const changed = Object.keys(rendered).filter((id) => !same(lt.dials[id], rendered[id]));
    Object.assign(lt.dials, rendered);
    if (panel) panel.sync();
    if (changed.length) emit("dials", lt.dials, changed);
    if (moving && machine.start !== null && !ticking) {
      ticking = true;
      requestAnimationFrame(() => {
        ticking = false;
        refresh();
      });
    }
  };

  // Why an input can't take this value, as the app's inputs.set says it, or null when it can.
  const inputProblem = (spec, value) => {
    if (spec.kind === "number") return Number.isFinite(value) ? null : `${spec.id} takes a number.`;
    if (spec.kind === "bool") return typeof value === "boolean" ? null : `${spec.id} takes true or false.`;
    if (spec.kind === "choice") {
      const options = spec.options || [];
      return typeof value === "string" && (!options.length || options.includes(value)) ? null : `${spec.id} takes one of: ${options.join(", ")}.`;
    }
    if (spec.kind === "image") return `${spec.id} is an image input, which can't be set yet.`;
    return null;
  };

  browser.input = (id, value) => {
    if (!machine) {
      startStates();
      return console.warn(`layerthing: input("${id}") before the look's states are running`);
    }
    const spec = (machine.look.inputs || []).find((i) => i.id === id);
    if (!spec) return console.warn(`layerthing: the look has no input "${id}"`);
    const time = canvasTime();
    if (spec.kind === "trigger") {
      refresh();
      machine.events.push({ time, input: id });
    } else {
      const problem = inputProblem(spec, value);
      if (problem) return console.warn(`layerthing: ${problem}`);
      if (same(machine.inputs[id], value)) return;
      machine.inputs[id] = value;
      machine.events.push({ time, input: id, value });
    }
    refresh();
  };

  const CSS = `
    :host { all: initial; }
    .box { position: fixed; top: 12px; right: 12px; z-index: 2147483647; width: 264px; color-scheme: light dark;
      max-height: calc(100vh - 24px); overflow: auto; box-sizing: border-box;
      font: 12px/1.3 -apple-system, BlinkMacSystemFont, system-ui, sans-serif; color: #1d1d1f;
      background: rgba(250, 250, 250, 0.92); backdrop-filter: blur(12px); -webkit-backdrop-filter: blur(12px);
      border: 1px solid rgba(0, 0, 0, 0.1); border-radius: 10px; box-shadow: 0 6px 24px rgba(0, 0, 0, 0.18); }
    .head { display: flex; align-items: center; gap: 6px; padding: 8px 10px; position: sticky; top: 0;
      background: inherit; border-bottom: 1px solid rgba(0, 0, 0, 0.08); }
    .head b { flex: 1; font-weight: 600; cursor: pointer; }
    button { font: inherit; padding: 2px 8px; border: 1px solid rgba(0, 0, 0, 0.15); border-radius: 6px;
      background: #fff; color: inherit; cursor: pointer; }
    .body { padding: 4px 10px 10px; }
    .closed .body { display: none; }
    h4 { margin: 10px 0 4px; font-size: 11px; font-weight: 600; color: #6e6e73; }
    .row { display: grid; grid-template-columns: 82px 1fr 44px; align-items: center; gap: 6px; margin: 3px 0; }
    .row label { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
    .row input[type=range] { width: 100%; margin: 0; }
    .row input[type=text], .row select { width: 100%; box-sizing: border-box; font: inherit; }
    .row input[type=color] { width: 100%; height: 20px; padding: 0; border: none; background: none; }
    .row output { text-align: right; font-variant-numeric: tabular-nums; color: #6e6e73; }
    @media (prefers-color-scheme: dark) {
      .box { color: #f5f5f7; background: rgba(40, 40, 42, 0.92); border-color: rgba(255, 255, 255, 0.12); }
      button { background: #3a3a3c; border-color: rgba(255, 255, 255, 0.15); }
      h4, .row output { color: #a1a1a6; }
    }`;

  const showPanel = () => {
    if (params.get("panel") === "0") return;
    if (!document.body) return void document.addEventListener("DOMContentLoaded", showPanel, { once: true });
    if (!panel) {
      const host = document.createElement("div");
      host.setAttribute("data-layerthing-panel", "");
      const root = host.attachShadow({ mode: "open" });
      root.innerHTML = `<style>${CSS}</style><div class="box"><div class="head"><b title="Show or hide">Dials</b>
        <button data-act="roll" title="Land every dial in its sweet spot">Roll</button>
        <button data-act="reset">Reset</button></div><div class="body"></div></div>`;
      const box = root.querySelector(".box");
      root.querySelector("b").onclick = () => box.classList.toggle("closed");
      root.querySelector("[data-act=roll]").onclick = () => rollAll(false);
      root.querySelector("[data-act=reset]").onclick = () => rollAll(true);
      document.body.append(host);
      panel = { body: root.querySelector(".body"), rows: new Map(), stateRows: [] };
      panel.sync = () => {
        for (const [id, row] of panel.rows) row.show(base[id]);
        for (const row of panel.stateRows) row.show();
      };
    }
    build();
  };

  const build = () => {
    panel.body.textContent = "";
    panel.rows.clear();
    panel.stateRows = [];
    const groups = new Map();
    for (const spec of specs.values()) {
      if (spec.hidden) continue;
      const g = spec.group || "Dials";
      if (!groups.has(g)) groups.set(g, []);
      groups.get(g).push(spec);
    }
    for (const [name, list] of groups) {
      const h = document.createElement("h4");
      h.textContent = name;
      panel.body.append(h);
      for (const spec of list) panel.body.append(control(spec));
    }
    if (machine) buildStates();
    panel.sync();
  };

  // "ink_weight" to "Ink weight", as the app labels inputs, states and layers without a label.
  const fromID = (id) => (id ? id[0].toUpperCase() + id.slice(1).replace(/_/g, " ") : id);

  // A States section like the app's: a button per trigger, a control per other input, and where
  // each layer stands.
  const buildStates = () => {
    const look = machine.look;
    const h = document.createElement("h4");
    h.textContent = "States";
    panel.body.append(h);
    for (const spec of look.inputs || []) {
      if (spec.kind === "image") continue;
      const row = document.createElement("div");
      row.className = "row";
      const label = document.createElement("label");
      label.textContent = spec.label || fromID(spec.id);
      label.title = spec.id;
      const out = document.createElement("output");
      let input;
      let show = () => {};
      if (spec.kind === "trigger") {
        input = document.createElement("button");
        input.textContent = spec.label || fromID(spec.id);
        input.onclick = () => lt.input(spec.id);
        label.textContent = "";
      } else if (spec.kind === "number") {
        input = document.createElement("input");
        input.type = "range";
        input.min = spec.min ?? 0;
        input.max = spec.max ?? 1;
        input.step = ((spec.max ?? 1) - (spec.min ?? 0)) / 1000;
        input.oninput = () => lt.input(spec.id, Number(input.value));
        show = () => {
          const v = machine.inputs[spec.id];
          input.value = typeof v === "number" ? v : input.min;
          out.textContent = typeof v === "number" ? v.toFixed(2) : "";
        };
      } else if (spec.kind === "bool") {
        input = document.createElement("input");
        input.type = "checkbox";
        input.onchange = () => lt.input(spec.id, input.checked);
        show = () => void (input.checked = machine.inputs[spec.id] === true);
      } else {
        input = document.createElement("select");
        for (const option of spec.options || []) input.append(new Option(option, option));
        input.onchange = () => lt.input(spec.id, input.value);
        show = () => {
          const v = machine.inputs[spec.id];
          if (typeof v === "string") input.value = v;
        };
      }
      panel.stateRows.push({ show });
      row.append(label, input, out);
      panel.body.append(row);
    }
    const declared = new Map((look.layers || []).map((l) => [l.id, l]));
    const named = new Map((look.states || []).map((st) => [st.id, st]));
    for (const id of Object.keys(machine.layers)) {
      const row = document.createElement("div");
      row.className = "row";
      const label = document.createElement("label");
      const layer = declared.get(id);
      label.textContent = id === "" ? "State" : (layer && layer.label) || fromID(id);
      const text = document.createElement("span");
      row.append(label, text, document.createElement("output"));
      panel.stateRows.push({
        show: () => {
          const status = machine.layers[id];
          const state = status && status.state !== null && named.get(status.state);
          const name = state ? state.label || fromID(state.id) : "";
          text.textContent = status && status.progress < 1 ? `to ${name}` : name;
        },
      });
      panel.body.append(row);
    }
  };

  const control = (spec) => {
    const row = document.createElement("div");
    row.className = "row";
    const label = document.createElement("label");
    label.textContent = spec.label || spec.id;
    label.title = spec.id;
    const out = document.createElement("output");
    let input;
    if (spec.type === "number") {
      input = document.createElement("input");
      input.type = "range";
      input.min = spec.min ?? 0;
      input.max = spec.max ?? 1;
      input.step = spec.step || ((spec.max ?? 1) - (spec.min ?? 0)) / 1000;
      input.oninput = () => change(spec.id, Number(input.value));
    } else if (spec.type === "color") {
      input = document.createElement("input");
      input.type = "color";
      input.oninput = () => change(spec.id, input.value);
    } else if (spec.type === "bool") {
      input = document.createElement("input");
      input.type = "checkbox";
      input.onchange = () => change(spec.id, input.checked);
    } else if (spec.type === "choice") {
      input = document.createElement("select");
      for (const option of spec.options || []) input.append(new Option(option, option));
      input.onchange = () => change(spec.id, input.value);
    } else {
      input = document.createElement("input");
      input.type = "text";
      input.onchange = () => change(spec.id, input.value);
      out.textContent = "new";
      out.style.cursor = "pointer";
      out.onclick = () => change(spec.id, roll(spec));
    }
    const show = (v) => {
      if (spec.type === "number") {
        input.value = v;
        out.textContent = Number(v).toFixed(spec.step >= 1 ? 0 : 2);
      } else if (spec.type === "color") {
        input.value = String(v).slice(0, 7);
        out.textContent = "";
      } else if (spec.type === "bool") input.checked = !!v;
      else input.value = v;
    };
    panel.rows.set(spec.id, { show });
    row.append(label, input, out);
    return row;
  };
})();
