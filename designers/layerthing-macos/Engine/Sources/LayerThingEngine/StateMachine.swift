import Foundation

/// Runs a look's states, transitions, blends and layers (see "Primitives" in docs/SCOPE.md) as a pure
/// function: the same look, inputs, input history and time always give the same dial values. Nothing
/// here keeps a clock; the caller passes the time in seconds since the look started.
///
/// - A state is a partial set of dial values. Dials it doesn't name keep their base value (the
///   canvas's own dial values), so the designer's fiddling still shows through.
/// - Each layer owns some dials and runs on its own. Dials no declared layer owns belong to a default
///   layer, which also holds states and transitions that name no layer. A layer starts in its
///   `initial` state, or its first state.
/// - A transition fires from `from` (a state id, or `*` for any) to `to` when its `when` condition
///   holds. With no `when` it fires as soon as the layer comes to rest in `from`. While a transition
///   runs, `from` matches the state being entered, so a second tap can send it back.
/// - An interrupted transition carries on from the current values. `interruptible: false` holds off
///   every other transition until it ends.
/// - Numbers interpolate, colours interpolate per channel in sRGB, and choices, bools and seeds jump
///   to the new state's value as the transition starts. Results are clamped to each dial's range and
///   step, so an overshooting curve stops at max.
/// - A blend layer follows a number input across its stops with no clock; choices, bools and seeds
///   take the nearer stop's value.
public enum StateMachine {
    /// An input changing at a moment in time. For a `trigger` input the event is the tap itself.
    public struct InputEvent: Codable, Hashable, Sendable {
        public var time: Double
        public var input: String
        public var value: JSONValue

        public init(time: Double, input: String, value: JSONValue = true) {
            self.time = time
            self.input = input
            self.value = value
        }

        /// `value` may be left out, as for a trigger tap; it defaults to true.
        public init(from decoder: Decoder) throws {
            let c = try decoder.container(keyedBy: CodingKeys.self)
            time = try c.decode(Double.self, forKey: .time)
            input = try c.decode(String.self, forKey: .input)
            value = c.contains(.value) ? try c.decode(JSONValue.self, forKey: .value) : true
        }
    }

    /// Where one layer stands at the evaluated time.
    public struct LayerStatus: Hashable, Sendable {
        /// The state the layer is in or heading to; for a blend, the nearer stop. Nil with no states.
        public var state: String?
        /// 0 to 1 through the transition into `state`; 1 at rest and for blends.
        public var progress: Double
    }

    public struct Evaluation: Hashable, Sendable {
        /// Every dial of the look.
        public var values: [String: JSONValue]
        /// By layer id. The default layer's id is "".
        public var layers: [String: LayerStatus]
        /// Where each layer stands at the evaluated time, by layer id: pass it back as `carry` to go on from
        /// here without the input history before it.
        public var carry: [String: Carry] = [:]
    }

    /// One layer's run at a moment: its motion (times counted from that moment) and its inputs. Evaluating
    /// from a carry at time 0 goes on exactly as the full history would, so a caller can drop the events it
    /// has already evaluated, even while a look loops and never comes to rest. One difference: a running
    /// transition's starting values for dials whose start was their base value follow the base as it is
    /// now, while starting values a state or an earlier transition set stay as they were.
    public struct Carry: Hashable, Sendable {
        var motion: LayerRun.Motion
        var inputs: [String: JSONValue]
    }

    /// Dial values at `time`. `inputs` hold from the start; `events` change them later.
    /// `base` is the canvas's own dial values, defaulting to the look's defaults.
    public static func values(look: Look, inputs: [String: JSONValue] = [:], events: [InputEvent] = [],
                              time: Double, base: [String: JSONValue]? = nil) -> [String: JSONValue] {
        evaluate(look: look, inputs: inputs, events: events, time: time, base: base).values
    }

    /// `carry`, from an earlier evaluation, starts each layer it names where that evaluation left it, at
    /// time 0, instead of at its initial state with `inputs`. A carry whose states the look no longer has
    /// is ignored.
    public static func evaluate(look: Look, inputs: [String: JSONValue] = [:], events: [InputEvent] = [],
                                time: Double, base: [String: JSONValue]? = nil, carry: [String: Carry] = [:]) -> Evaluation {
        let base = Dials.resolved(specs: look.dials, overrides: base)
        let time = max(0, time)
        // Stable sort, so events at the same moment apply in the order given.
        let events = events.enumerated()
            .sorted { ($0.element.time, $0.offset) < ($1.element.time, $1.offset) }
            .map(\.element)
            .filter { $0.time <= time }
        let triggers = Set((look.inputs ?? []).filter { $0.kind == .trigger }.map(\.id))
        // A choice input nobody has set reads as its first option, as the panel shows it.
        var inputs = inputs
        for input in look.inputs ?? [] where input.kind == .choice && inputs[input.id] == nil {
            if let first = input.options?.first { inputs[input.id] = .string(first) }
        }

        var values = base
        var layers: [String: LayerStatus] = [:]
        var carried: [String: Carry] = [:]
        for layer in Layer.all(in: look) {
            var run = LayerRun(layer: layer, base: base, specs: look.dials, inputs: inputs, triggers: triggers)
            let resumed = carry[layer.id].map { run.resume($0) } ?? false
            let (layerValues, status) = run.evaluate(events: events, time: time, resumed: resumed)
            for (id, value) in layerValues { values[id] = value }
            layers[layer.id] = status
            carried[layer.id] = run.carry(at: time)
        }
        return Evaluation(values: values, layers: layers, carry: carried)
    }
}

// MARK: - Layers

extension StateMachine {
    struct Layer {
        var id: String
        var dials: [String]
        var states: [String: StateSpec]
        var initial: String?
        var blend: BlendSpec?
        var transitions: [TransitionSpec]

        static func all(in look: Look) -> [Layer] {
            let declared = look.layers ?? []
            let dialIDs = look.dials.map(\.id)
            var owner: [String: String] = [:]
            for layer in declared {
                for dial in layer.dials where dialIDs.contains(dial) && owner[dial] == nil { owner[dial] = layer.id }
            }
            let layerIDs = Set(declared.map(\.id))
            func layerOf(_ state: StateSpec) -> String { state.layer.flatMap { layerIDs.contains($0) ? $0 : nil } ?? "" }

            let states = look.states ?? []
            var stateLayer: [String: String] = [:]
            for state in states where stateLayer[state.id] == nil { stateLayer[state.id] = layerOf(state) }

            func make(_ id: String, _ spec: LayerSpec?) -> Layer {
                let own = states.filter { layerOf($0) == id }
                var byID: [String: StateSpec] = [:]
                for state in own where byID[state.id] == nil { byID[state.id] = state }
                let transitions = (look.transitions ?? []).filter { ($0.layer ?? stateLayer[$0.to] ?? "") == id }
                let initial = spec?.initial.flatMap { byID[$0] == nil ? nil : $0 } ?? own.first?.id
                return Layer(id: id, dials: dialIDs.filter { (owner[$0] ?? "") == id }, states: byID,
                             initial: initial, blend: spec?.blend, transitions: transitions)
            }

            var out = declared.filter { $0.id != "" }.map { make($0.id, $0) }
            let fallback = make("", nil)
            if !fallback.dials.isEmpty || !fallback.states.isEmpty { out.insert(fallback, at: 0) }
            return out
        }
    }

    /// One layer worked forward through the input history to the evaluated time.
    struct LayerRun {
        enum Motion: Hashable, Sendable {
            case rest(String?)
            case moving(from: [String: JSONValue], to: String, start: Double, duration: Double, curve: Curve, interruptible: Bool)
        }

        let layer: Layer
        let base: [String: JSONValue]
        let specs: [String: DialSpec]
        let triggers: Set<String>
        var inputs: [String: JSONValue]
        var motion: Motion
        /// Caps zero-length chains such as A -> B -> A that would otherwise never settle.
        var steps = 0
        static let maxSteps = 10_000

        init(layer: Layer, base: [String: JSONValue], specs: [DialSpec], inputs: [String: JSONValue], triggers: Set<String>) {
            self.layer = layer
            self.base = base
            var byID: [String: DialSpec] = [:]
            for spec in specs where byID[spec.id] == nil { byID[spec.id] = spec }
            self.specs = byID
            self.inputs = inputs
            self.triggers = triggers
            motion = .rest(layer.initial)
        }

        /// Start from where an earlier evaluation left this layer. False, and nothing changes, when the
        /// carry names a state this layer doesn't have.
        mutating func resume(_ carry: Carry) -> Bool {
            switch carry.motion {
            case .rest(let state):
                guard state.map({ layer.states[$0] != nil }) ?? (layer.initial == nil) else { return false }
                motion = carry.motion
            case .moving(let from, let to, let start, let duration, let curve, let interruptible):
                guard layer.states[to] != nil else { return false }
                // Starting values that were the base then follow the base as it is now.
                var startFrom = from
                for dial in layer.dials where startFrom[dial] == nil { startFrom[dial] = base[dial] }
                motion = .moving(from: startFrom, to: to, start: start, duration: duration, curve: curve, interruptible: interruptible)
            }
            inputs = carry.inputs
            return true
        }

        /// This layer's motion and inputs at `time`, with times counted from `time`.
        func carry(at time: Double) -> Carry {
            switch motion {
            case .rest:
                return Carry(motion: motion, inputs: inputs)
            case .moving(let from, let to, let start, let duration, let curve, let interruptible):
                let own = from.filter { base[$0.key] != $0.value }
                return Carry(motion: .moving(from: own, to: to, start: start - time, duration: duration, curve: curve,
                                             interruptible: interruptible), inputs: inputs)
            }
        }

        /// A resumed layer has had every check its history called for, so it starts without one.
        mutating func evaluate(events: [InputEvent], time: Double, resumed: Bool = false) -> ([String: JSONValue], LayerStatus) {
            if let blend = layer.blend {
                for event in events where !triggers.contains(event.input) { inputs[event.input] = event.value }
                return blended(blend)
            }
            if !resumed { check(at: 0, trigger: nil) }
            for event in events {
                advance(to: event.time)
                if triggers.contains(event.input) {
                    check(at: event.time, trigger: event.input)
                } else {
                    inputs[event.input] = event.value
                    check(at: event.time, trigger: nil)
                }
            }
            advance(to: time)
            return (values(at: time), status(at: time))
        }

        var heading: String? {
            switch motion {
            case .rest(let state): state
            case .moving(_, let to, _, _, _, _): to
            }
        }

        var isRest: Bool { if case .rest = motion { true } else { false } }

        /// Finish transitions that end by `time`, letting each arrival start the next.
        ///
        /// Between input events only the clock moves, so what follows an arrival depends on nothing but
        /// the state arrived in. Arriving in a state a second time therefore means a loop that repeats
        /// exactly; whole laps up to `time` are skipped, so a looping look costs the same at any age.
        mutating func advance(to time: Double) {
            var arrivals: [String: Double] = [:]
            while case .moving(_, let to, let start, let duration, _, _) = motion, start + duration <= time, steps < Self.maxSteps {
                var arrived = start + duration
                if let last = arrivals[to], arrived > last {
                    let lap = arrived - last
                    var laps = ((time - arrived) / lap).rounded(.down)
                    if arrived + laps * lap > time { laps -= 1 }
                    if laps >= 1 {
                        arrived += laps * lap
                        arrivals = [:]
                    }
                }
                arrivals[to] = arrived
                motion = .rest(to)
                check(at: arrived, trigger: nil)
            }
        }

        /// Fire whatever transitions hold at `time`. A trigger fires at most one; zero-length
        /// transitions can chain into more at the same moment.
        mutating func check(at time: Double, trigger: String?) {
            var trigger = trigger
            while steps < Self.maxSteps {
                if case .moving(_, _, _, _, _, false) = motion { return }
                guard let transition = candidate(trigger: trigger) else { return }
                steps += 1
                trigger = nil
                let duration = max(0, transition.duration ?? 0)
                if duration == 0 {
                    motion = .rest(transition.to)
                } else {
                    motion = .moving(from: values(at: time), to: transition.to, start: time, duration: duration,
                                     curve: Curve(transition.curve), interruptible: transition.interruptible ?? true)
                    return
                }
            }
        }

        func candidate(trigger: String?) -> TransitionSpec? {
            layer.transitions.first { transition in
                guard transition.from == "*" || transition.from == heading,
                      transition.to != heading, layer.states[transition.to] != nil else { return false }
                guard let when = transition.when?.trimmingCharacters(in: .whitespaces), !when.isEmpty else {
                    return isRest   // automatic: only once the layer has arrived
                }
                return Condition(when)?.holds(inputs: inputs, trigger: trigger, triggers: triggers) ?? false
            }
        }

        /// The layer's dials at rest in `state`.
        func target(_ state: String?) -> [String: JSONValue] {
            let values = state.flatMap { layer.states[$0]?.values } ?? [:]
            var out: [String: JSONValue] = [:]
            for dial in layer.dials { out[dial] = values[dial] ?? base[dial] }
            return out
        }

        func values(at time: Double) -> [String: JSONValue] {
            switch motion {
            case .rest(let state):
                return clamped(target(state))
            case .moving(let from, let to, let start, let duration, let curve, _):
                let p = curve(min(1, max(0, (time - start) / duration)))
                let goal = target(to)
                var out: [String: JSONValue] = [:]
                for dial in layer.dials {
                    out[dial] = StateMachine.mix(from[dial] ?? goal[dial] ?? .null, goal[dial] ?? .null, p,
                                                 type: specs[dial]?.type, discreteTakesTarget: true)
                }
                return clamped(out)
            }
        }

        func status(at time: Double) -> LayerStatus {
            switch motion {
            case .rest(let state): LayerStatus(state: state, progress: 1)
            case .moving(_, let to, let start, let duration, _, _): LayerStatus(state: to, progress: min(1, max(0, (time - start) / duration)))
            }
        }

        func blended(_ blend: BlendSpec) -> ([String: JSONValue], LayerStatus) {
            let stops = blend.stops.compactMap { stop -> (at: Double, state: String)? in
                guard stop.count >= 2, let at = stop[0].number, let state = stop[1].string, layer.states[state] != nil else { return nil }
                return (at, state)
            }.sorted { $0.at < $1.at }
            guard let first = stops.first, let last = stops.last else {
                return (clamped(target(layer.initial)), LayerStatus(state: layer.initial, progress: 1))
            }
            let x = inputs[blend.input]?.number ?? first.at
            if x <= first.at { return (clamped(target(first.state)), LayerStatus(state: first.state, progress: 1)) }
            if x >= last.at { return (clamped(target(last.state)), LayerStatus(state: last.state, progress: 1)) }
            let upper = stops.firstIndex { $0.at > x } ?? stops.count - 1
            let a = stops[upper - 1], b = stops[upper]
            let p = b.at == a.at ? 1 : (x - a.at) / (b.at - a.at)
            let from = target(a.state), to = target(b.state)
            var out: [String: JSONValue] = [:]
            for dial in layer.dials {
                out[dial] = StateMachine.mix(from[dial] ?? .null, to[dial] ?? .null, p, type: specs[dial]?.type, discreteTakesTarget: false)
            }
            return (clamped(out), LayerStatus(state: p < 0.5 ? a.state : b.state, progress: 1))
        }

        func clamped(_ values: [String: JSONValue]) -> [String: JSONValue] {
            var out: [String: JSONValue] = [:]
            for (id, value) in values { out[id] = specs[id].map { Dials.clamp($0, value) } ?? value }
            return out
        }
    }

    /// Between two dial values at `p` (0 = a, 1 = b; curves may overshoot). Discrete types take `b`
    /// throughout when `discreteTakesTarget`, else the nearer end.
    static func mix(_ a: JSONValue, _ b: JSONValue, _ p: Double, type: DialType?, discreteTakesTarget: Bool) -> JSONValue {
        let discrete = discreteTakesTarget ? b : (p < 0.5 ? a : b)
        switch type {
        case .number?:
            guard let x = a.number, let y = b.number else { return discrete }
            return .number(x + (y - x) * p)
        case .color?:
            guard let x = a.string.flatMap(HexColor.parse), let y = b.string.flatMap(HexColor.parse) else { return discrete }
            func lerp(_ u: Double, _ v: Double) -> Double { u + (v - u) * p }
            return .string(hex(r: lerp(x.r, y.r), g: lerp(x.g, y.g), b: lerp(x.b, y.b), a: lerp(x.a, y.a)))
        default:
            return discrete
        }
    }

    /// `#rrggbb`, or `#rrggbbaa` when not opaque.
    static func hex(r: Double, g: Double, b: Double, a: Double) -> String {
        let rgb = HexColor.hex(r: r, g: g, b: b)
        let alpha = Int((max(0, min(1, a)) * 255).rounded())
        return alpha == 255 ? rgb : rgb + String(format: "%02x", alpha)
    }
}

// MARK: - Conditions

extension StateMachine {
    /// A transition's `when`: an input name (a trigger firing, or any other input being truthy), or
    /// `<input> <op> <value>` with `==`, `!=`, `<`, `<=`, `>`, `>=`. Values are numbers, true/false,
    /// or words, quoted or not: `theme == purple`, `scroll > 0.5`.
    struct Condition: Hashable {
        var input: String
        var op: String?
        var value: JSONValue?

        init?(_ text: String) {
            for op in ["==", "!=", "<=", ">=", "<", ">"] {
                guard let range = text.range(of: op) else { continue }
                let name = text[..<range.lowerBound].trimmingCharacters(in: .whitespaces)
                var raw = text[range.upperBound...].trimmingCharacters(in: .whitespaces)
                guard !name.isEmpty, !raw.isEmpty else { return nil }
                input = name
                self.op = op
                if raw.count >= 2, let q = raw.first, (q == "\"" || q == "'"), raw.last == q {
                    raw = String(raw.dropFirst().dropLast())
                    value = .string(raw)
                } else if let n = Double(raw) {
                    value = .number(n)
                } else if raw == "true" || raw == "false" {
                    value = .bool(raw == "true")
                } else {
                    value = .string(raw)
                }
                return
            }
            let name = text.trimmingCharacters(in: .whitespaces)
            guard !name.isEmpty, !name.contains(" ") else { return nil }
            input = name
        }

        func holds(inputs: [String: JSONValue], trigger: String?, triggers: Set<String>) -> Bool {
            guard let op, let value else {
                if triggers.contains(input) { return trigger == input }
                switch inputs[input] {
                case .bool(let b)?: return b
                case .number(let n)?: return n != 0
                case .string(let s)?: return !s.isEmpty
                default: return false
                }
            }
            guard !triggers.contains(input), let current = inputs[input] else { return false }
            switch (current, value) {
            case (.number(let x), .number(let y)):
                switch op {
                case "==": return x == y
                case "!=": return x != y
                case "<": return x < y
                case "<=": return x <= y
                case ">": return x > y
                default: return x >= y
                }
            case (.number(let x), .string(let s)):
                guard let y = Double(s) else { return op == "!=" }
                return Condition(input: input, op: op, value: .number(y)).holds(inputs: [input: .number(x)], trigger: nil, triggers: [])
            default:
                let same = current == value || (current.string != nil && current.string == value.string)
                if op == "==" { return same }
                if op == "!=" { return !same }
                return false
            }
        }

        init(input: String, op: String?, value: JSONValue?) {
            self.input = input
            self.op = op
            self.value = value
        }
    }
}

// MARK: - Curves

extension StateMachine {
    /// A transition's `curve`: maps 0-1 time to 0-1 progress (springs overshoot in between).
    /// `linear`, `easeIn`, `easeOut`, `easeInOut` (the CSS curves), `cubic(x1, y1, x2, y2)` (CSS
    /// cubic-bezier), and `spring` or `spring(bounce)` with bounce 0 (none) to 0.9, settling by the
    /// transition's end. Anything else is linear.
    public enum Curve: Hashable, Sendable {
        case linear
        case cubic(Double, Double, Double, Double)
        case spring(bounce: Double)

        public init(_ text: String?) {
            self = Self.parse(text ?? "") ?? .linear
        }

        /// The curve a name means, or nil for a name this doesn't know. Empty means linear.
        public static func parse(_ text: String) -> Curve? {
            let text = text.replacingOccurrences(of: " ", with: "")
            switch text {
            case "", "linear": return .linear
            case "easeIn": return .cubic(0.42, 0, 1, 1)
            case "easeOut": return .cubic(0, 0, 0.58, 1)
            case "easeInOut": return .cubic(0.42, 0, 0.58, 1)
            case "spring": return .spring(bounce: 0)
            default:
                let args = arguments(text)
                if text.hasPrefix("cubic("), args.count == 4 {
                    return .cubic(min(1, max(0, args[0])), args[1], min(1, max(0, args[2])), args[3])
                }
                if text.hasPrefix("spring("), args.count == 1 {
                    return .spring(bounce: min(0.9, max(0, args[0])))
                }
                return nil
            }
        }

        static func arguments(_ text: String) -> [Double] {
            guard let open = text.firstIndex(of: "("), text.last == ")" else { return [] }
            let inner = text[text.index(after: open)..<text.index(before: text.endIndex)]
            let parts = inner.split(separator: ",", omittingEmptySubsequences: false).map { Double($0) }
            return parts.contains(nil) ? [] : parts.compactMap { $0 }
        }

        public func callAsFunction(_ t: Double) -> Double {
            if t <= 0 { return 0 }
            if t >= 1 { return 1 }
            switch self {
            case .linear:
                return t
            case .cubic(let x1, let y1, let x2, let y2):
                return Self.bezier(t, x1, y1, x2, y2)
            case .spring(let bounce):
                // A damped spring tuned to settle within 1% by t = 1.
                let zeta = 1 - bounce
                if zeta >= 1 {
                    let w = 6.6
                    return 1 - (1 + w * t) * exp(-w * t)
                }
                let w = 4.6 / zeta
                let wd = w * (1 - zeta * zeta).squareRoot()
                return 1 - exp(-zeta * w * t) * (cos(wd * t) + zeta * w / wd * sin(wd * t))
            }
        }

        /// y at x on the CSS cubic-bezier through (0,0), (x1,y1), (x2,y2), (1,1).
        static func bezier(_ x: Double, _ x1: Double, _ y1: Double, _ x2: Double, _ y2: Double) -> Double {
            func coordinate(_ s: Double, _ p1: Double, _ p2: Double) -> Double {
                let c = 3 * p1, b = 3 * (p2 - p1) - c, a = 1 - c - b
                return ((a * s + b) * s + c) * s
            }
            func slope(_ s: Double, _ p1: Double, _ p2: Double) -> Double {
                let c = 3 * p1, b = 3 * (p2 - p1) - c, a = 1 - c - b
                return (3 * a * s + 2 * b) * s + c
            }
            var s = x
            for _ in 0..<8 {
                let error = coordinate(s, x1, x2) - x
                if abs(error) < 1e-7 { return coordinate(s, y1, y2) }
                let d = slope(s, x1, x2)
                if abs(d) < 1e-6 { break }
                s -= error / d
            }
            var lo = 0.0, hi = 1.0
            s = x
            for _ in 0..<60 {
                let value = coordinate(s, x1, x2)
                if abs(value - x) < 1e-7 { break }
                if value < x { lo = s } else { hi = s }
                s = (lo + hi) / 2
            }
            return coordinate(s, y1, y2)
        }
    }
}
