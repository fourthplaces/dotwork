// LayerThing's web bridge. See "Web bridge" in docs/CONTRACT.md.
//
// Inside LayerThing the app injects this file at document start into every web canvas: the app
// sends `init`, `dials`, `size` and `trigger` through `window.__layerthing.receive`, and the page answers through
// `window.webkit.messageHandlers.layerthing` with `declare`, `ready`, `frame`, `log` and `input`.
//
// Opened in a plain browser (loaded with `<script src>`), it stands in for the app: dial defaults,
// values from the address, a small Dials panel, and the look's states run here.
//
// Either way it defines `globalThis.layerthingStates` ({ parseCurve, curve, evaluate, clamp }), a port
// of the engine's StateMachine, curves and Dials.clamp. Bridge/states.test.js checks it against the
// engine's own answers with JavaScriptCore, so this file must also load where there is no window.

(() => {
  "use strict";

  // MARK: - Values

  const HUGE = 9007199254740992; // 2^53
  const POW10 = [1, 10, 100, 1e3, 1e4, 1e5, 1e6, 1e7, 1e8, 1e9, 1e10, 1e11, 1e12, 1e13, 1e14, 1e15];
  const own = (object, key) =>
    object !== null && typeof object === "object" && Object.prototype.hasOwnProperty.call(object, key);
  const list = (value) => (Array.isArray(value) ? value : []);
  const finite = (value) => typeof value === "number" && Number.isFinite(value);
  const toObject = (map) => Object.fromEntries(map);

  // Rounds half away from zero, as Swift's `rounded()` does.
  const roundHalf = (x) => {
    if (!Number.isFinite(x)) return x;
    const whole = Math.trunc(x);
    const part = x - whole;
    if (part >= 0.5) return whole + 1;
    if (part <= -0.5) return whole - 1;
    return whole;
  };

  // Spaces and tabs, like Foundation's `.whitespaces`.
  const trimSpaces = (text) => text.replace(/^[\t\p{Zs}]+|[\t\p{Zs}]+$/gu, "");

  // A finite number written the way Swift's Double(String) reads one, or null.
  const parseNumber = (text) => {
    if (!/^[+-]?(\d+\.?\d*|\.\d+)([eE][+-]?\d+)?$/.test(text)) return null;
    const n = Number(text);
    return Number.isFinite(n) ? n : null;
  };

  const sameValue = (a, b) => {
    if (a === b) return true;
    if (a === null || b === null || typeof a !== "object" || typeof b !== "object") return false;
    if (Array.isArray(a) !== Array.isArray(b)) return false;
    if (Array.isArray(a)) return a.length === b.length && a.every((x, i) => sameValue(x, b[i]));
    const keys = Object.keys(a);
    return keys.length === Object.keys(b).length && keys.every((k) => own(b, k) && sameValue(a[k], b[k]));
  };

  // MARK: - Colours

  const hexDigits = (text) => {
    let body = trimSpaces(text);
    if (body.startsWith("#")) body = body.slice(1);
    if ((body.length !== 6 && body.length !== 8) || !/^[0-9a-fA-F]+$/.test(body)) return null;
    return body;
  };
  const canonicalColor = (text) => {
    const body = hexDigits(text);
    return body === null ? null : "#" + body.toLowerCase();
  };
  const colorBytes = (text) => {
    if (typeof text !== "string") return null;
    const body = hexDigits(text);
    if (body === null) return null;
    const out = [];
    for (let i = 0; i < body.length; i += 2) out.push(parseInt(body.slice(i, i + 2), 16));
    if (out.length === 3) out.push(255);
    return out;
  };
  const toByte = (channel) => (Number.isNaN(channel) ? 0 : roundHalf(Math.min(1, Math.max(0, channel)) * 255));
  const hex2 = (n) => n.toString(16).padStart(2, "0");

  // MARK: - Dials.clamp

  const rounded = (n, places) => {
    const scale = POW10[places];
    if (!(Math.abs(n) * scale < HUGE)) return n;
    return roundHalf(n * scale) / scale;
  };

  const decimals = (x) => {
    if (!Number.isFinite(x)) return 0;
    for (let places = 0; places <= 15; places += 1) if (rounded(x, places) === x) return places;
    return 15;
  };

  const wholeNumber = (n) => Number.isFinite(n) && Math.trunc(n) === n && Math.abs(n) <= HUGE;

  // A number on the dial's grid (counted from `min`) and inside its range, written with no float noise.
  const fit = (n, spec) => {
    const low = finite(spec.min) ? spec.min : null;
    const high = finite(spec.max) ? spec.max : null;
    let value = n;
    let places = null;
    if (finite(spec.step) && spec.step > 0) {
      const origin = low ?? 0;
      const snapped = origin + roundHalf((value - origin) / spec.step) * spec.step;
      if (Number.isFinite(snapped)) value = snapped;
      places = Math.max(decimals(spec.step), decimals(low ?? 0), decimals(high ?? 0));
    }
    if (low !== null && value < low) value = low;
    if (high !== null && value > high) value = high;
    if (places !== null) value = rounded(value, places);
    return value === 0 ? 0 : value;
  };

  // The fitted value, or undefined when `value` isn't the dial's type.
  const fitted = (spec, value) => {
    switch (spec.type) {
      case "number": {
        const n = typeof value === "boolean" ? (value ? 1 : 0) : value;
        return finite(n) ? fit(n, spec) : undefined;
      }
      case "color":
        return typeof value === "string" ? canonicalColor(value) ?? undefined : undefined;
      case "bool":
        if (typeof value === "boolean") return value;
        if (typeof value === "number" && !Number.isNaN(value)) return value !== 0;
        if (value === "true") return true;
        if (value === "false") return false;
        return undefined;
      case "choice": {
        const options = list(spec.options);
        if (typeof value === "string") return options.length === 0 || options.includes(value) ? value : undefined;
        if (typeof value === "number" && wholeNumber(value) && value >= 0 && value < options.length) return options[value];
        return undefined;
      }
      case "seed":
        if (typeof value === "string") return value;
        if (typeof value === "number" && wholeNumber(value)) return String(value);
        return undefined;
      default:
        return value === undefined ? null : value;
    }
  };

  // The value as the dial shows it; a value of the wrong type gives the default, and a default that
  // can't be read either comes back untouched.
  const clamp = (spec, value) => {
    const given = fitted(spec, value === undefined ? null : value);
    if (given !== undefined) return given;
    const fallback = fitted(spec, spec.default === undefined ? null : spec.default);
    if (fallback !== undefined) return fallback;
    return spec.default === undefined ? null : spec.default;
  };

  // MARK: - Curves

  const LINEAR = Object.freeze({ kind: "linear" });

  // "linear" (or nothing), "easeIn", "easeOut", "easeInOut", "cubic(x1, y1, x2, y2)", "spring" or
  // "spring(bounce)"; spaces don't matter. Null for anything else.
  const parseCurve = (text) => {
    if (typeof text !== "string") return null;
    const compact = text.replace(/\s/gu, "");
    switch (compact) {
      case "":
      case "linear":
        return LINEAR;
      case "easeIn":
        return { kind: "cubic", x1: 0.42, y1: 0, x2: 1, y2: 1 };
      case "easeOut":
        return { kind: "cubic", x1: 0, y1: 0, x2: 0.58, y2: 1 };
      case "easeInOut":
        return { kind: "cubic", x1: 0.42, y1: 0, x2: 0.58, y2: 1 };
      case "spring":
        return { kind: "spring", bounce: 0 };
    }
    const open = compact.indexOf("(");
    if (!compact.endsWith(")") || open < 0) return null;
    const name = compact.slice(0, open);
    const inner = compact.slice(open + 1, -1);
    const numbers = [];
    for (const part of inner.split(",")) {
      const n = parseNumber(part);
      if (n === null) return null;
      numbers.push(n);
    }
    const unit = (x) => Math.min(1, Math.max(0, x));
    if (name === "cubic" && numbers.length === 4) {
      return { kind: "cubic", x1: unit(numbers[0]), y1: numbers[1], x2: unit(numbers[2]), y2: numbers[3] };
    }
    if (name === "spring" && numbers.length === 1) {
      return { kind: "spring", bounce: Math.min(0.9, Math.max(0, numbers[0])) };
    }
    return null;
  };

  // A unit cubic Bézier, solved for its parameter at x by Newton's method, else by halving.
  const bezierY = (x1, y1, x2, y2, target) => {
    const cx = 3 * x1;
    const bx = 3 * (x2 - x1) - cx;
    const ax = 1 - cx - bx;
    const cy = 3 * y1;
    const by = 3 * (y2 - y1) - cy;
    const ay = 1 - cy - by;
    const x = (s) => ((ax * s + bx) * s + cx) * s;
    const y = (s) => ((ay * s + by) * s + cy) * s;
    const slope = (s) => (3 * ax * s + 2 * bx) * s + cx;
    const tolerance = 1e-7;
    let s = target;
    for (let i = 0; i < 8; i += 1) {
      const miss = x(s) - target;
      if (Math.abs(miss) < tolerance) return y(s);
      const d = slope(s);
      if (Math.abs(d) < 1e-6) break;
      s -= miss / d;
    }
    let low = 0;
    let high = 1;
    s = target;
    for (let i = 0; i < 60; i += 1) {
      const here = x(s);
      if (Math.abs(here - target) < tolerance) break;
      if (target > here) low = s;
      else high = s;
      s = (low + high) / 2;
    }
    return y(s);
  };

  // A damped spring that has all but settled by t = 1; at full damping it's critically damped.
  const springAt = (t, zeta) => {
    if (zeta >= 1) return 1 - (1 + 6.6 * t) * Math.exp(-6.6 * t);
    const w = 4.6 / zeta;
    const wd = w * Math.sqrt(1 - zeta * zeta);
    return 1 - Math.exp(-zeta * w * t) * (Math.cos(wd * t) + ((zeta * w) / wd) * Math.sin(wd * t));
  };

  const ease = (c, t) => {
    if (Number.isNaN(t) || t <= 0) return 0;
    if (t >= 1) return 1;
    switch (c.kind) {
      case "cubic":
        return bezierY(c.x1, c.y1, c.x2, c.y2, t);
      case "spring":
        return springAt(t, 1 - c.bounce);
      default:
        return t;
    }
  };

  // The easing function for a curve name; an unknown or missing name is linear.
  const curve = (name) => {
    const c = parseCurve(name) ?? LINEAR;
    return (t) => ease(c, t);
  };

  // MARK: - Mixing

  // Numbers along the line, colours per channel in sRGB, and everything else at one end: a transition
  // takes the far end at once, a blend the nearer one.
  const mix = (a, b, t, type, blending) => {
    if (type === "number") {
      if (typeof a === "number" && typeof b === "number") return a + (b - a) * t;
    } else if (type === "color") {
      const x = colorBytes(a);
      const y = colorBytes(b);
      if (x && y) {
        const channel = (i) => {
          const p = x[i] / 255;
          const q = y[i] / 255;
          return p + (q - p) * t;
        };
        let text = "#" + hex2(toByte(channel(0))) + hex2(toByte(channel(1))) + hex2(toByte(channel(2)));
        const alpha = toByte(channel(3));
        if (alpha !== 255) text += hex2(alpha);
        return text;
      }
    }
    return blending && t < 0.5 ? a : b;
  };

  // MARK: - Conditions

  const OPERATORS = ["==", "!=", "<=", ">=", "<", ">"]; // two-character ones first
  const isWord = (text) => text.length > 0 && !/\s/u.test(text);

  const literal = (text) => {
    if (text.length >= 2) {
      const quote = text[0];
      if ((quote === '"' || quote === "'") && text[text.length - 1] === quote) return text.slice(1, -1);
    }
    if (text === "true") return true;
    if (text === "false") return false;
    const n = parseNumber(text);
    if (n !== null) return n;
    return isWord(text) ? text : undefined;
  };

  // A transition's `when`, or null when it can't be read.
  const parseCondition = (text) => {
    if (typeof text !== "string") return null;
    const trimmed = trimSpaces(text);
    for (const op of OPERATORS) {
      const at = trimmed.indexOf(op);
      if (at < 0) continue;
      const left = trimSpaces(trimmed.slice(0, at));
      const right = literal(trimSpaces(trimmed.slice(at + op.length)));
      if (!isWord(left) || right === undefined) return null;
      return { input: left, op, value: right };
    }
    return isWord(trimmed) ? { input: trimmed, op: null, value: undefined } : null;
  };

  const isTrue = (value) => {
    if (typeof value === "boolean") return value;
    if (typeof value === "number") return value !== 0 && !Number.isNaN(value);
    if (typeof value === "string") return value.length > 0;
    return false;
  };

  // A trigger holds only as it fires, and an input nobody set never matches.
  const holds = (condition, inputs, trigger, triggers) => {
    if (condition.op === null) {
      if (triggers.has(condition.input)) return trigger === condition.input;
      return isTrue(inputs.get(condition.input));
    }
    if (triggers.has(condition.input) || !inputs.has(condition.input)) return false;
    const actual = inputs.get(condition.input);
    const value = condition.value;
    // A number and a string that reads as that number are equal.
    const loose = (a, b) => {
      if (typeof a === "number" && typeof b === "string") return parseNumber(trimSpaces(b)) === a;
      if (typeof a === "string" && typeof b === "number") return parseNumber(trimSpaces(a)) === b;
      return sameValue(a, b);
    };
    switch (condition.op) {
      case "==":
        return loose(actual, value);
      case "!=":
        return !loose(actual, value);
    }
    if (typeof actual !== "number" || typeof value !== "number") return false;
    switch (condition.op) {
      case "<=":
        return actual <= value;
      case ">=":
        return actual >= value;
      case "<":
        return actual < value;
      default:
        return actual > value;
    }
  };

  // MARK: - The look, compiled

  const STEP_CAP = 10000;

  const newLane = (id) => ({ id, owned: [], states: new Map(), order: [], initial: null, rules: [], blend: null });

  // A state's value for a dial, else the base.
  const laneValue = (lane, dial, state, base) => {
    const values = lane.states.get(state);
    if (values && values.has(dial)) return values.get(dial);
    return base.has(dial) ? base.get(dial) : null;
  };

  // The first transition that leaves `state` now. No transition leaves for the state it starts from.
  const ruleLeaving = (lane, state, inputs, trigger, triggers, automatic) => {
    for (const rule of lane.rules) {
      if (rule.to === state) continue;
      if (rule.from !== null && rule.from !== state) continue;
      if (rule.condition) {
        if (holds(rule.condition, inputs, trigger, triggers)) return rule;
      } else if (automatic) {
        return rule;
      }
    }
    return null;
  };

  const buildModel = (look) => {
    const dials = list(look.dials);
    const specs = new Map();
    for (const spec of dials) if (spec && !specs.has(spec.id)) specs.set(spec.id, spec);
    const triggers = new Set();
    const inputDefaults = new Map();
    for (const input of list(look.inputs)) {
      if (!input) continue;
      if (input.kind === "trigger") triggers.add(input.id);
      if (input.kind === "choice" && !inputDefaults.has(input.id) && list(input.options).length > 0) {
        inputDefaults.set(input.id, input.options[0]);
      }
    }

    // Declared layers first, in file order; each claims the dials no earlier layer took.
    const lanes = [];
    const byID = new Map();
    const owner = new Map();
    const initials = new Map();
    const blends = new Map();
    for (const layer of list(look.layers)) {
      if (!layer || typeof layer.id !== "string" || layer.id === "" || byID.has(layer.id)) continue;
      byID.set(layer.id, lanes.length);
      const lane = newLane(layer.id);
      for (const dial of list(layer.dials)) {
        if (specs.has(dial) && !owner.has(dial)) {
          owner.set(dial, layer.id);
          lane.owned.push(dial);
        }
      }
      initials.set(layer.id, layer.initial ?? null);
      if (layer.blend) blends.set(layer.id, layer.blend);
      lanes.push(lane);
    }
    const fallback = newLane("");
    for (const spec of dials) {
      if (spec && !owner.has(spec.id) && !fallback.owned.includes(spec.id)) fallback.owned.push(spec.id);
    }
    byID.set("", lanes.length);
    lanes.push(fallback);

    // A state in a layer nobody declared belongs to the default layer. Values stay as written; the
    // dial clamps only what comes out, so a move can head past a dial's range.
    const stateLane = new Map();
    for (const state of list(look.states)) {
      if (!state) continue;
      const index = byID.get(state.layer ?? "") ?? byID.get("");
      const lane = lanes[index];
      if (lane.states.has(state.id)) continue;
      const values = new Map();
      for (const dial of lane.owned) {
        if (own(state.values, dial) && specs.has(dial) && state.values[dial] !== undefined) {
          values.set(dial, state.values[dial]);
        }
      }
      lane.states.set(state.id, values);
      lane.order.push(state.id);
      if (!stateLane.has(state.id)) stateLane.set(state.id, index);
    }

    // A transition with no layer runs in the layer of the state it goes to.
    for (const transition of list(look.transitions)) {
      if (!transition) continue;
      const named = transition.layer;
      const index = named === undefined || named === null ? stateLane.get(transition.to) : byID.get(named);
      if (index === undefined || !lanes[index].states.has(transition.to)) continue;
      let condition = null;
      if (typeof transition.when === "string" && trimSpaces(transition.when) === "") {
        condition = null;
      } else if (transition.when !== undefined && transition.when !== null) {
        condition = parseCondition(transition.when);
        if (!condition) continue;
      }
      lanes[index].rules.push({
        from: transition.from === "*" ? null : transition.from,
        to: transition.to,
        duration: Math.max(0, finite(transition.duration) ? transition.duration : 0),
        curve: parseCurve(transition.curve) ?? LINEAR,
        condition,
        interruptible: transition.interruptible !== false,
      });
    }

    for (const lane of lanes) {
      const named = initials.get(lane.id);
      lane.initial = named != null && lane.states.has(named) ? named : lane.order.length ? lane.order[0] : null;
      const blend = blends.get(lane.id);
      if (blend) {
        const stops = [];
        for (const stop of list(blend.stops)) {
          if (!Array.isArray(stop) || stop.length < 2) continue;
          const [position, state] = stop;
          if (!finite(position) || typeof state !== "string" || !lane.states.has(state)) continue;
          stops.push({ position, state });
        }
        stops.sort((a, b) => a.position - b.position); // stable: equal positions keep file order
        lane.blend = { input: blend.input, stops };
      }
    }

    // The default layer only shows when it has something to run or hold.
    const last = lanes[lanes.length - 1];
    if (last.id === "" && last.owned.length === 0 && last.order.length === 0) lanes.pop();
    return { specs, lanes, triggers, inputDefaults, dials };
  };

  // The values of a blend layer at its input's value, and the nearer stop's state.
  const blended = (lane, inputs, base, specs) => {
    const stops = lane.blend.stops;
    if (stops.length === 0) return [{ state: "", progress: 1 }, new Map()];
    const given = inputs.get(lane.blend.input);
    const at = typeof given === "number" && !Number.isNaN(given) ? given : 0;
    const resting = (state) => {
      const out = new Map();
      for (const dial of lane.owned) out.set(dial, laneValue(lane, dial, state, base));
      return [{ state, progress: 1 }, out];
    };
    const first = stops[0];
    const last = stops[stops.length - 1];
    if (at <= first.position) return resting(first.state);
    if (at >= last.position) return resting(last.state);
    let lower = 0;
    while (lower + 1 < stops.length && stops[lower + 1].position <= at) lower += 1;
    const a = stops[lower];
    const b = stops[Math.min(lower + 1, stops.length - 1)];
    const span = b.position - a.position;
    const t = span > 0 ? (at - a.position) / span : 0;
    const out = new Map();
    for (const dial of lane.owned) {
      const spec = specs.get(dial);
      if (!spec) continue;
      out.set(dial, mix(laneValue(lane, dial, a.state, base), laneValue(lane, dial, b.state, base), t, spec.type, true));
    }
    return [{ state: t < 0.5 ? a.state : b.state, progress: 1 }, out];
  };

  // MARK: - Running one clock layer

  const shifted = (motion, offset) =>
    motion.resting ? motion : { ...motion, began: motion.began + offset, ends: motion.ends + offset };

  const progressOf = (move, time) => {
    if (!(move.duration > 0)) return 1;
    return Math.min(1, Math.max(0, (time - move.began) / move.duration));
  };

  class Runner {
    constructor(lane, model, base) {
      this.lane = lane;
      this.model = model;
      this.base = base;
      this.motion = { resting: true, state: "" };
      // When the layer last arrived in each state since the inputs last changed, to spot a loop.
      this.visits = new Map();
    }

    begin(inputs) {
      if (this.lane.initial !== null) this.arrive(this.lane.initial, 0, inputs, 0);
    }

    inputsChanged() {
      this.visits = new Map();
    }

    // Lands every move that ends by `horizon`. A layer that comes back to a state it arrived in earlier,
    // with the inputs unchanged, repeats that lap from there, so whole laps are skipped.
    advance(horizon, inputs) {
      let skipped = false;
      while (!this.motion.resting && this.motion.ends <= horizon) {
        const move = this.motion;
        const earlier = this.visits.get(move.target);
        this.arrive(move.target, move.ends, inputs, 0);
        if (skipped || earlier === undefined || !(earlier < move.ends) || this.motion.resting) continue;
        const lap = move.ends - earlier;
        const laps = Math.floor((horizon - move.ends) / lap);
        if (!(laps >= 1) || !Number.isFinite(laps)) continue;
        this.motion = shifted(this.motion, laps * lap);
        this.visits = new Map();
        skipped = true;
      }
    }

    // An input event: the first transition out of where the layer rests, or is heading if it may be
    // interrupted, whose condition holds now.
    react(time, inputs, trigger) {
      let from;
      if (this.motion.resting) from = this.motion.state;
      else if (!this.motion.interruptible) return;
      else from = this.motion.target;
      const rule = ruleLeaving(this.lane, from, inputs, trigger, this.model.triggers, false);
      if (rule) this.take(rule, time, inputs, 0);
    }

    take(rule, time, inputs, steps) {
      if (rule.duration > 0) this.motion = this.moveFor(rule, time);
      else this.arrive(rule.to, time, inputs, steps + 1);
    }

    moveFor(rule, time) {
      return {
        resting: false,
        target: rule.to,
        start: this.startValues(time),
        began: time,
        ends: time + rule.duration,
        duration: rule.duration,
        curve: rule.curve,
        interruptible: rule.interruptible,
      };
    }

    // Rests in `state`, then leaves at once by a transition with no `when` or a condition that holds.
    arrive(state, time, inputs, steps) {
      let here = state;
      let count = steps;
      for (;;) {
        this.motion = { resting: true, state: here };
        this.visits.set(here, time);
        if (!(count < STEP_CAP)) return;
        const rule = ruleLeaving(this.lane, here, inputs, null, this.model.triggers, true);
        if (!rule) return;
        count += 1;
        if (rule.duration > 0) {
          this.motion = this.moveFor(rule, time);
          return;
        }
        here = rule.to;
      }
    }

    // Where each owned dial stands at `time`, as the start of a new move. A missing entry means the base.
    startValues(time) {
      const start = new Map();
      const motion = this.motion;
      if (motion.resting) {
        const values = this.lane.states.get(motion.state);
        for (const dial of this.lane.owned) {
          if (values && values.has(dial)) start.set(dial, { value: values.get(dial) });
        }
        return start;
      }
      const eased = ease(motion.curve, progressOf(motion, time));
      const target = this.lane.states.get(motion.target);
      for (const dial of this.lane.owned) {
        const from = motion.start.get(dial);
        if (from === undefined && !(target && target.has(dial))) continue;
        start.set(dial, { value: this.mixed(dial, from, motion.target, eased) });
      }
      return start;
    }

    mixed(dial, from, target, eased) {
      const a = from !== undefined ? from.value : this.base.has(dial) ? this.base.get(dial) : null;
      const b = laneValue(this.lane, dial, target, this.base);
      const spec = this.model.specs.get(dial);
      return spec ? mix(a, b, eased, spec.type, false) : b;
    }

    snapshot(time) {
      const out = new Map();
      const motion = this.motion;
      if (motion.resting) {
        for (const dial of this.lane.owned) out.set(dial, laneValue(this.lane, dial, motion.state, this.base));
        return [{ state: motion.state, progress: 1 }, out];
      }
      const linear = progressOf(motion, time);
      const eased = ease(motion.curve, linear);
      for (const dial of this.lane.owned) out.set(dial, this.mixed(dial, motion.start.get(dial), motion.target, eased));
      return [{ state: motion.target, progress: linear }, out];
    }
  }

  // MARK: - StateMachine.evaluate

  // The dial values and each layer's { state, progress } at `time`, from the look, the inputs at the
  // start, the input events so far ({ time, input, value? }; a missing value is a tap) and the canvas's
  // base values (missing ones read as defaults). Pure: the same arguments give the same answer.
  // Layer ids are keys of `layers`; the default layer is "", and a layer with no state reports null.
  const evaluate = (look, options = {}) => {
    const given = options || {};
    const inputs = given.inputs || {};
    const events = list(given.events);
    const time = finite(given.time) ? given.time : 0;
    const base = given.base || null;
    const model = buildModel(look || {});

    const baseValues = new Map();
    for (const spec of model.dials) {
      if (!spec) continue;
      const override = own(base, spec.id) && base[spec.id] !== undefined;
      baseValues.set(spec.id, clamp(spec, override ? base[spec.id] : spec.default));
    }

    // The inputs at the start, then after each event in time order (stable for equal times).
    const opening = new Map(model.inputDefaults);
    for (const [id, value] of Object.entries(inputs)) if (value !== undefined) opening.set(id, value);
    const timeline = events
      .map((event, offset) => ({
        time: Number(event && event.time),
        input: event && event.input,
        value: event && own(event, "value") && event.value !== undefined ? event.value : true,
        offset,
      }))
      .filter((event) => event.time <= time)
      .sort((a, b) => (a.time !== b.time ? a.time - b.time : a.offset - b.offset));
    const after = [];
    const running = new Map(opening);
    for (const event of timeline) {
      if (!model.triggers.has(event.input)) running.set(event.input, event.value);
      after.push(new Map(running));
    }
    const closing = after.length ? after[after.length - 1] : opening;

    const values = new Map(baseValues);
    const layers = new Map();
    for (const lane of model.lanes) {
      let status = { state: "", progress: 1 };
      let laneValues = new Map();
      if (lane.blend) {
        [status, laneValues] = blended(lane, closing, baseValues, model.specs);
      } else if (lane.order.length) {
        const runner = new Runner(lane, model, baseValues);
        runner.begin(opening);
        timeline.forEach((event, index) => {
          runner.advance(event.time, index === 0 ? opening : after[index - 1]);
          runner.inputsChanged();
          runner.react(event.time, after[index], model.triggers.has(event.input) ? event.input : null);
        });
        // The clock reads no earlier than the start.
        const now = Math.max(0, time);
        runner.advance(now, closing);
        [status, laneValues] = runner.snapshot(now);
      }
      layers.set(lane.id, { state: status.state === "" ? null : status.state, progress: status.progress });
      for (const [id, value] of laneValues) values.set(id, value);
    }

    for (const spec of model.dials) {
      if (spec && values.has(spec.id)) values.set(spec.id, clamp(spec, values.get(spec.id)));
    }
    return { values: toObject(values), layers: toObject(layers) };
  };

  const statesAPI = Object.freeze({ parseCurve, curve, evaluate, clamp });
  globalThis.layerthingStates = statesAPI;

  // MARK: - The page

  if (typeof window === "undefined" || typeof document === "undefined") return;
  // Injected by the app and loaded again by an exported page's <script src>: the first one stays.
  if (window.layerthing) return;

  const currentScript = document.currentScript;
  const scriptURL = currentScript && currentScript.src ? currentScript.src : null;
  const nativeHandler = (() => {
    try {
      return window.webkit && window.webkit.messageHandlers && window.webkit.messageHandlers.layerthing;
    } catch {
      return null;
    }
  })();
  const inApp = !!nativeHandler;

  const listeners = new Map();
  let canvas = { id: "", width: 0, height: 0, output: "web" };
  let dials = {};
  let readyMarked = false;

  const post = (message) => {
    if (!nativeHandler) return;
    try {
      nativeHandler.postMessage(message);
    } catch {
      // A page that went away mid-call; nothing to tell.
    }
  };

  const LEVELS = new Set(["info", "warn", "error"]);
  const log = (text, level = "info") => {
    const lvl = LEVELS.has(level) ? level : "info";
    const line = typeof text === "string" ? text : String(text);
    if (inApp) post({ type: "log", level: lvl, text: line });
    else (lvl === "error" ? console.error : lvl === "warn" ? console.warn : console.log)(line);
  };

  const describe = (error) => (error && error.stack ? String(error.stack) : String(error));

  const emit = (name, ...args) => {
    const set = listeners.get(name);
    if (!set) return;
    for (const fn of [...set]) {
      try {
        fn(...args);
      } catch (error) {
        log(`Error in a "${name}" listener: ${describe(error)}`, "error");
      }
    }
  };

  const on = (name, fn) => {
    if (typeof fn !== "function") return () => {};
    if (!listeners.has(name)) listeners.set(name, new Set());
    listeners.get(name).add(fn);
    return () => {
      const set = listeners.get(name);
      if (set) set.delete(fn);
    };
  };

  // New rendered values: fires `dials` with the ids that changed, if any did.
  const publish = (next, changedHint) => {
    const changed = changedHint
      ? changedHint.filter((id) => own(next, id))
      : [...new Set([...Object.keys(dials), ...Object.keys(next)])].filter((id) => !sameValue(dials[id], next[id]));
    dials = next;
    if (changed.length || changedHint) emit("dials", dials, changed);
  };

  const markReady = () => {
    if (readyMarked) return;
    readyMarked = true;
    try {
      document.documentElement.setAttribute("data-layerthing", "ready");
    } catch {
      // No document element yet.
    }
  };

  const checkSpiceName = (name) => {
    if (typeof name !== "string" || name === "" || name.startsWith("/") || name.split("/").includes("..")) {
      throw new Error(`Not a spice name: ${name}. Use its path in the drawer, like "glsl/hash.glsl".`);
    }
  };

  const fetchText = async (url) => {
    const response = await fetch(url);
    if (!response.ok) throw new Error(`${url}: ${response.status}`);
    return response.text();
  };

  const lt = {
    get canvas() {
      return canvas;
    },
    get dials() {
      return dials;
    },
    get bridge() {
      return inApp ? "app" : "browser";
    },
    // What this bridge does beyond the first one, so a page can tell. "trigger": a `trigger` event, with
    // the input's id, once for each trigger the canvas takes (bridges before it never fire one).
    features: Object.freeze(["trigger"]),
    on,
    log,
  };
  window.layerthing = lt;
  window.__layerthing = {
    receive(message) {
      if (!message || typeof message !== "object") return;
      switch (message.type) {
        case "init": {
          canvas = { ...canvas, ...(message.canvas || {}) };
          const next = { ...(message.dials || {}) };
          emit("size", { width: canvas.width, height: canvas.height });
          publish(next, Object.keys(next));
          break;
        }
        case "dials": {
          const next = { ...dials, ...(message.dials || {}) };
          publish(next, Array.isArray(message.changed) ? message.changed : Object.keys(message.dials || {}));
          break;
        }
        case "size":
          canvas = { ...canvas, width: message.width, height: message.height };
          emit("size", { width: canvas.width, height: canvas.height });
          break;
        case "trigger":
          if (typeof message.input === "string") emit("trigger", message.input);
          break;
      }
    },
  };

  // MARK: - Inside LayerThing

  if (inApp) {
    const onLookOrigin = location.protocol === "layerthing:";
    let look = null;

    window.addEventListener("error", (event) => {
      const where = event.filename ? ` (${event.filename}:${event.lineno}:${event.colno})` : "";
      log(`${event.message || describe(event.error)}${where}`, "error");
    });
    window.addEventListener("unhandledrejection", (event) => {
      log(`Unhandled rejection: ${describe(event.reason)}`, "error");
    });

    const spiceAddress = (name) => {
      checkSpiceName(name);
      if (!onLookOrigin) throw new Error(`No spices on a web page canvas: ${name}`);
      return new URL("/_spices/" + name, location.href).href;
    };

    Object.defineProperty(lt, "look", {
      enumerable: true,
      get() {
        if (!look) {
          look = onLookOrigin
            ? fetch(new URL("/look.json", location.href).href)
                .then((response) => (response.ok ? response.json() : null))
                .catch(() => null)
            : Promise.resolve(null);
        }
        return look;
      },
    });

    Object.assign(lt, {
      declare(specs) {
        const given = list(specs).filter((spec) => spec && typeof spec.id === "string");
        post({ type: "declare", dials: JSON.parse(JSON.stringify(given)) });
        // Until the app answers, a declared dial reads as its default.
        const next = { ...dials };
        const added = [];
        for (const spec of given) {
          if (own(next, spec.id)) continue;
          next[spec.id] = clamp(spec, spec.default);
          added.push(spec.id);
        }
        if (added.length) publish(next, added);
      },
      ready() {
        markReady();
        post({ type: "ready" });
      },
      frame() {
        post({ type: "frame" });
      },
      input(id, value) {
        // `input` is the documented key; `id` is kept for hosts that still read it.
        const message = { type: "input", input: String(id), id: String(id) };
        if (value !== undefined) message.value = value;
        post(message);
      },
      spice: async (name) => fetchText(spiceAddress(name)),
      spiceURL: async (name) => spiceAddress(name),
    });
    return;
  }

  // MARK: - In a browser

  const params = new URLSearchParams(location.search);
  const specs = new Map();
  const base = {};
  let machine = null;
  let panel = null;
  let clockStart = null;
  let tickPending = false;
  let lookFolder = null;

  const addressDials = (() => {
    if (!params.has("dials")) return null;
    try {
      const parsed = JSON.parse(params.get("dials"));
      return parsed && typeof parsed === "object" && !Array.isArray(parsed) ? parsed : null;
    } catch {
      return null;
    }
  })();

  const fromParam = (spec, text) => {
    if (spec.type === "number") return text.trim() === "" ? text : Number(text);
    if (spec.type === "bool") return text === "1" ? true : text === "0" ? false : text;
    return text;
  };

  const firstValue = (spec) => {
    if (addressDials && own(addressDials, spec.id)) return clamp(spec, addressDials[spec.id]);
    if (params.has(spec.id)) return clamp(spec, fromParam(spec, params.get(spec.id)));
    return clamp(spec, spec.default);
  };

  // Size: fixed by ?w= and ?h=, else the window's.
  const positive = (text) => {
    const n = Number(text);
    return text !== null && Number.isFinite(n) && n > 0 ? Math.round(n) : null;
  };
  const fixedWidth = positive(params.get("w"));
  const fixedHeight = positive(params.get("h"));
  const measure = () => ({
    width: fixedWidth ?? Math.round(window.innerWidth),
    height: fixedHeight ?? Math.round(window.innerHeight),
  });
  canvas = { id: "browser", ...measure(), output: "web" };
  window.addEventListener("resize", () => {
    const size = measure();
    if (size.width === canvas.width && size.height === canvas.height) return;
    canvas = { ...canvas, ...size };
    emit("size", { width: canvas.width, height: canvas.height });
  });

  // The canvas clock: 0 until the first ready (or a second after the states start), then seconds.
  const clock = () => (clockStart === null ? 0 : (performance.now() - clockStart) / 1000);

  const requestTick = () => {
    if (tickPending) return;
    tickPending = true;
    requestAnimationFrame(() => {
      tickPending = false;
      render();
    });
  };

  // Base values with the states laid over them, published, and the panel brought up to date.
  const render = () => {
    const next = { ...base };
    let moving = false;
    if (machine) {
      const result = evaluate(machine.look, { events: machine.events, time: clock(), base });
      machine.layers = result.layers;
      Object.assign(next, result.values);
      moving = Object.values(result.layers).some((layer) => layer.progress < 1);
    }
    publish(next);
    if (panel) panel.sync();
    if (moving && clockStart !== null) requestTick();
  };

  const startClock = () => {
    if (clockStart !== null) return;
    clockStart = performance.now();
    render();
  };

  // The address keeps each changed dial, so a reload or a shared link shows the same picture.
  const writeAddress = (ids) => {
    try {
      const url = new URL(location.href);
      const query = url.searchParams;
      let json = null;
      if (query.has("dials")) {
        try {
          json = JSON.parse(query.get("dials"));
        } catch {
          json = null;
        }
        if (!json || typeof json !== "object" || Array.isArray(json)) json = {};
      }
      for (const id of ids) {
        const spec = specs.get(id);
        if (!spec) continue;
        const value = base[id];
        const isDefault = sameValue(value, clamp(spec, spec.default));
        if (json) {
          if (isDefault) delete json[id];
          else json[id] = value;
        } else if (isDefault) {
          query.delete(id);
        } else {
          query.set(id, String(value));
        }
      }
      if (json) query.set("dials", JSON.stringify(json));
      history.replaceState(history.state, "", url.href);
    } catch {
      // A page where the address can't be written (a sandboxed frame); the values still change.
    }
  };

  const changeMany = (values) => {
    const ids = [];
    for (const [id, value] of Object.entries(values)) {
      const spec = specs.get(id);
      if (!spec) continue;
      base[id] = clamp(spec, value);
      ids.push(id);
    }
    if (!ids.length) return;
    writeAddress(ids);
    render();
  };

  const change = (id, value) => changeMany({ [id]: value });

  // One new value in the dial's sweet spot. An unstepped number keeps four significant digits of its
  // range (the app keeps one more).
  const SEED_LETTERS = "abcdefghjkmnpqrstuvwxyz23456789";
  const pick = (items) => items[Math.floor(Math.random() * items.length)];
  const roll = (spec) => {
    switch (spec.type) {
      case "number": {
        const sweet = list(spec.sweet);
        const low = finite(spec.min) ? spec.min : null;
        const high = finite(spec.max) ? spec.max : null;
        let range;
        if (sweet.length === 2 && finite(sweet[0]) && finite(sweet[1]) && sweet[0] <= sweet[1]) range = [sweet[0], sweet[1]];
        else if (low !== null && high !== null && high > low) range = [low, high];
        else if (low !== null && high === null) range = [low, low + 1];
        else if (low === null && high !== null) range = [high - 1, high];
        else range = [0, 1];
        const raw = range[0] < range[1] ? range[0] + Math.random() * (range[1] - range[0]) : range[0];
        if (finite(spec.step) && spec.step > 0) return clamp(spec, raw);
        const span = low !== null && high !== null && high > low ? high - low : range[1] > range[0] ? range[1] - range[0] : 1;
        const places = Math.min(15, Math.max(0, 3 - Math.floor(Math.log10(span))));
        return clamp(spec, rounded(raw, places));
      }
      case "color": {
        const picks = list(spec.sweet)
          .map((c) => (typeof c === "string" ? canonicalColor(c) : null))
          .filter(Boolean);
        if (picks.length) return pick(picks);
        return "#" + Math.floor(Math.random() * 0x1000000).toString(16).padStart(6, "0");
      }
      case "bool":
        return Math.random() < 0.5;
      case "choice": {
        const options = list(spec.options);
        const sweet = list(spec.sweet).filter((s) => typeof s === "string" && options.includes(s));
        const from = sweet.length ? sweet : options;
        return from.length ? pick(from) : clamp(spec, spec.default);
      }
      default: {
        let seed = "";
        for (let i = 0; i < 6; i += 1) seed += pick(SEED_LETTERS);
        return seed;
      }
    }
  };

  // Roll lands each visible, live dial in its sweet spot; Reset puts visible dials back to defaults.
  const rollAll = (reset) => {
    const next = {};
    for (const spec of specs.values()) {
      if (spec.hidden) continue;
      if (reset) next[spec.id] = spec.default;
      else if ((spec.cost ?? "live") === "live") next[spec.id] = roll(spec);
    }
    changeMany(next);
  };

  // The panel: styling, markup and interactions kept from the original bridge.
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

  // The look: the nearest look.json at or above the page, no higher than the folder holding Bridge/.
  const bridgeFolder = scriptURL ? new URL(".", scriptURL) : null;
  const ceiling = bridgeFolder ? new URL("../", bridgeFolder).href : null;
  const findLook = async () => {
    let folder = new URL(".", location.href);
    const below = ceiling !== null && folder.href.startsWith(ceiling);
    for (let depth = 0; depth < 64; depth += 1) {
      try {
        const response = await fetch(new URL("look.json", folder).href);
        if (response.ok) {
          const look = await response.json();
          lookFolder = folder;
          return look;
        }
      } catch {
        // Not here (or not readable, as from file://); go up.
      }
      if (below && folder.href === ceiling) break;
      const up = new URL("../", folder);
      if (up.href === folder.href) break;
      folder = up;
    }
    return null;
  };
  const lookPromise = findLook().catch(() => null);

  // A spice from the look folder's spices/ first, then the Spices/ folder next to Bridge/.
  const spiceCandidates = async (name) => {
    checkSpiceName(name);
    await lookPromise;
    const candidates = [];
    if (lookFolder) candidates.push(new URL("spices/" + name, lookFolder).href);
    if (bridgeFolder) candidates.push(new URL("../Spices/" + name, bridgeFolder).href);
    return candidates;
  };
  const findSpice = async (name) => {
    for (const url of await spiceCandidates(name)) {
      try {
        const response = await fetch(url);
        if (response.ok) return { url, text: await response.text() };
      } catch {
        // Try the next place.
      }
    }
    throw new Error(`No spice ${name} in the look's spices/ or the spice drawer`);
  };

  Object.assign(lt, {
    look: lookPromise,
    declare(given) {
      let added = false;
      for (const spec of list(given)) {
        if (!spec || typeof spec.id !== "string") continue;
        const known = specs.has(spec.id);
        specs.set(spec.id, spec);
        base[spec.id] = known && own(base, spec.id) ? clamp(spec, base[spec.id]) : firstValue(spec);
        added = true;
      }
      if (!added) return;
      render();
      showPanel();
    },
    ready() {
      markReady();
      startClock();
    },
    frame() {},
    input(id, value) {
      if (!machine) return;
      const spec = list(machine.look.inputs).find((input) => input && input.id === id);
      if (!spec) {
        log(`No input ${id} in look.json`, "warn");
        return;
      }
      const event = { time: clock(), input: id };
      if (spec.kind !== "trigger") {
        event.value = value === undefined ? true : value;
        machine.inputs[id] = event.value;
      }
      machine.events.push(event);
      render();
      // As the app does: once per trigger taken, after its values are out. Synchronous here.
      if (spec.kind === "trigger") emit("trigger", String(id));
    },
    spice: async (name) => (await findSpice(name)).text,
    spiceURL: async (name) => (await findSpice(name)).url,
  });

  // The look's states, run here unless ?states=0.
  lookPromise.then((look) => {
    if (!look || typeof look !== "object") return;
    if (lookFolder) {
      for (const output of list(look.outputs)) {
        try {
          if (output && output.entry && new URL(output.entry, lookFolder).pathname === location.pathname) {
            canvas = { ...canvas, output: output.kind };
            break;
          }
        } catch {
          // An entry that isn't a path.
        }
      }
    }
    if (params.get("states") === "0" || list(look.states).length === 0) return;
    machine = { look, inputs: {}, layers: {}, events: [] };
    render();
    showPanel();
    setTimeout(startClock, 1000);
  });
})();
