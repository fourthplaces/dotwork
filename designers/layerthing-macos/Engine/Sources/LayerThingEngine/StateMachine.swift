import Foundation

/// A look's states, run as a pure function of time: given the inputs, the input events so far and a time,
/// the dial values and where each layer is. Nothing is kept between calls except what a caller hands back
/// in `carry`. See "States" in docs/CONTRACT.md.
///
/// Each layer is its own machine over the dials it owns. A clock layer starts at rest in its first state
/// (or `initial`) at time 0 and moves along transitions: one with no `when` leaves as soon as the layer
/// rests in its `from` state; one with a `when` leaves when its condition holds, checked on arrival and at
/// each input event. A blend layer has no clock: it sits between two of its stops by its input's value.
public enum StateMachine {
    /// Zero-length transitions that keep firing at one instant stop after this many.
    static let stepCap = 10_000

    // MARK: - Public shapes

    /// An input changing at a moment of canvas time. A trigger fires with no lasting value.
    public struct InputEvent: Codable, Hashable, Sendable {
        public var time: Double
        public var input: String
        public var value: JSONValue

        public init(time: Double, input: String, value: JSONValue = true) {
            self.time = time
            self.input = input
            self.value = value
        }

        enum CodingKeys: String, CodingKey { case time, input, value }

        /// `value` may be left out (a tap); written out it's kept, even when it's null.
        public init(from decoder: Decoder) throws {
            let keyed = try decoder.container(keyedBy: CodingKeys.self)
            time = try keyed.decode(Double.self, forKey: .time)
            input = try keyed.decode(String.self, forKey: .input)
            if keyed.contains(.value) {
                value = try keyed.decodeIfPresent(JSONValue.self, forKey: .value) ?? .null
            } else {
                value = .bool(true)
            }
        }

        public func encode(to encoder: Encoder) throws {
            var keyed = encoder.container(keyedBy: CodingKeys.self)
            try keyed.encode(time, forKey: .time)
            try keyed.encode(input, forKey: .input)
            try keyed.encode(value, forKey: .value)
        }
    }

    /// Where a layer is: the state it rests in or is heading to, and how far along the way it is (1 at rest).
    public struct LayerStatus: Hashable, Sendable {
        /// nil when the layer has no state to be in.
        public var state: String?
        public var progress: Double

        public init(state: String?, progress: Double) {
            self.state = state
            self.progress = progress
        }
    }

    public struct Evaluation: Hashable, Sendable {
        /// Every dial's value, fitted to its dial.
        public var values: [String: JSONValue]
        /// Each layer's status by layer id; the default layer is "".
        public var layers: [String: LayerStatus]
        /// Hand back to the next call, with times counted from this call's `time`, to go on from here
        /// without replaying the events before it.
        public var carry: [String: Carry] = [:]

        public init(values: [String: JSONValue], layers: [String: LayerStatus], carry: [String: Carry] = [:]) {
            self.values = values
            self.layers = layers
            self.carry = carry
        }
    }

    /// One layer as an evaluation left it, plus the inputs events had set. Opaque to callers.
    public struct Carry: Hashable, Sendable {
        var motion: Motion
        var inputs: [String: JSONValue]
    }

    // MARK: - Evaluating

    public static func values(look: Look, inputs: [String: JSONValue] = [:], events: [InputEvent] = [], time: Double,
                              base: [String: JSONValue]? = nil) -> [String: JSONValue] {
        evaluate(look: look, inputs: inputs, events: events, time: time, base: base).values
    }

    /// `base` is the canvas's own values (missing ones read as defaults); states lay their values over it.
    /// Events after `time` are ignored. With a `carry` from an earlier call, `time` and the event times
    /// count from that call's time and only the events since it are needed.
    public static func evaluate(look: Look, inputs: [String: JSONValue] = [:], events: [InputEvent] = [], time: Double,
                                base: [String: JSONValue]? = nil, carry: [String: Carry] = [:]) -> Evaluation {
        let model = Model(look)
        let baseValues = Dials.resolved(specs: look.dials, overrides: base)

        // The inputs at the start, then after each event in time order (stable for equal times).
        var carried: [String: JSONValue] = [:]
        for kept in carry.values { carried.merge(kept.inputs) { _, new in new } }
        var opening = model.inputDefaults
        opening.merge(inputs) { _, given in given }
        opening.merge(carried) { _, kept in kept }
        let timeline = events.enumerated()
            .filter { $0.element.time <= time }
            .sorted { $0.element.time != $1.element.time ? $0.element.time < $1.element.time : $0.offset < $1.offset }
            .map(\.element)
        var after: [[String: JSONValue]] = []
        var running = opening
        for event in timeline {
            if !model.triggers.contains(event.input) {
                running[event.input] = event.value
                carried[event.input] = event.value
            }
            after.append(running)
        }
        let closing = after.last ?? opening

        var values = baseValues
        var layers: [String: LayerStatus] = [:]
        var carries: [String: Carry] = [:]
        for lane in model.lanes {
            var status = LayerStatus(state: nil, progress: 1)
            var laneValues: [String: JSONValue] = [:]
            var motion = Motion.resting(state: "")
            if let blend = lane.blend {
                let blended = lane.blended(blend, inputs: closing, base: baseValues, specs: model.specs)
                status = blended.0
                laneValues = blended.1
                motion = .resting(state: status.state ?? "")
            } else if !lane.order.isEmpty {
                var runner = Runner(lane: lane, model: model, base: baseValues)
                runner.begin(from: carry[lane.id], inputs: opening)
                for (index, event) in timeline.enumerated() {
                    runner.advance(to: event.time, inputs: index == 0 ? opening : after[index - 1])
                    runner.inputsChanged()
                    runner.react(at: event.time, inputs: after[index],
                                 trigger: model.triggers.contains(event.input) ? event.input : nil)
                }
                // The clock reads no earlier than the start.
                let now = Swift.max(0, time)
                runner.advance(to: now, inputs: closing)
                let snapshot = runner.snapshot(at: now)
                status = snapshot.0
                laneValues = snapshot.1
                motion = runner.motion.shifted(by: -now)
            }
            layers[lane.id] = status
            for (id, value) in laneValues { values[id] = value }
            carries[lane.id] = Carry(motion: motion, inputs: carried)
        }

        for spec in look.dials {
            if let value = values[spec.id] { values[spec.id] = Dials.clamp(spec, value) }
        }
        return Evaluation(values: values, layers: layers, carry: carries)
    }

    /// Which layer owns each dial: a declared layer by id, or "" for the default layer.
    public static func owners(of look: Look) -> [String: String] {
        let model = Model(look)
        var owners: [String: String] = [:]
        for lane in model.lanes {
            for id in lane.owned { owners[id] = lane.id }
        }
        return owners
    }

    // MARK: - Motion

    /// A dial's value as a move starts: the base, which follows the canvas's value as it changes, or a
    /// value of its own.
    enum Start: Hashable, Sendable {
        case base
        case value(JSONValue)
    }

    struct Move: Hashable, Sendable {
        var target: String
        var start: [String: Start]
        var began: Double
        var ends: Double
        /// The transition's own length, kept as given: `ends - began` can drift a bit in floating point.
        var duration: Double
        var curve: Curve
        var interruptible: Bool
    }

    enum Motion: Hashable, Sendable {
        case resting(state: String)
        case moving(Move)

        func shifted(by offset: Double) -> Motion {
            guard case .moving(var move) = self else { return self }
            move.began += offset
            move.ends += offset
            return .moving(move)
        }
    }

    // MARK: - The look, compiled

    struct Rule {
        var from: String?
        var to: String
        var duration: Double
        var curve: Curve
        var condition: Condition?
        var interruptible: Bool
    }

    struct Blend {
        var input: String
        var stops: [(position: Double, state: String)]
    }

    /// One layer: the dials it owns, its states (values fitted, owned dials only) and its transitions.
    struct Lane {
        var id: String
        var owned: [String] = []
        var states: [String: [String: JSONValue]] = [:]
        var order: [String] = []
        var initial: String?
        var rules: [Rule] = []
        var blend: Blend?

        /// A state's value for a dial, else the base.
        func value(_ dial: String, in state: String, base: [String: JSONValue]) -> JSONValue {
            states[state]?[dial] ?? base[dial] ?? .null
        }

        /// The first transition that leaves `state` now. No transition leaves for the state it starts from.
        func rule(leaving state: String, inputs: [String: JSONValue], trigger: String?, triggers: Set<String>,
                  automatic: Bool) -> Rule? {
            for rule in rules {
                if rule.to == state { continue }
                if let from = rule.from, from != state { continue }
                if let condition = rule.condition {
                    if condition.holds(inputs: inputs, trigger: trigger, triggers: triggers) { return rule }
                } else if automatic {
                    return rule
                }
            }
            return nil
        }

        /// The values of a blend layer at its input's value, and the nearer stop's state.
        func blended(_ blend: Blend, inputs: [String: JSONValue], base: [String: JSONValue],
                     specs: [String: DialSpec]) -> (LayerStatus, [String: JSONValue]) {
            let stops = blend.stops
            guard let first = stops.first, let last = stops.last else {
                return (LayerStatus(state: nil, progress: 1), [:])
            }
            let at = inputs[blend.input]?.number.flatMap { $0.isNaN ? nil : $0 } ?? 0
            func resting(_ state: String) -> (LayerStatus, [String: JSONValue]) {
                var out: [String: JSONValue] = [:]
                for dial in owned { out[dial] = value(dial, in: state, base: base) }
                return (LayerStatus(state: state, progress: 1), out)
            }
            if at <= first.position { return resting(first.state) }
            if at >= last.position { return resting(last.state) }
            var lower = 0
            while lower + 1 < stops.count && stops[lower + 1].position <= at { lower += 1 }
            let a = stops[lower], b = stops[Swift.min(lower + 1, stops.count - 1)]
            let span = b.position - a.position
            let t = span > 0 ? (at - a.position) / span : 0
            var out: [String: JSONValue] = [:]
            for dial in owned {
                guard let spec = specs[dial] else { continue }
                out[dial] = Mixing.mix(value(dial, in: a.state, base: base), value(dial, in: b.state, base: base),
                                       at: t, type: spec.type, blending: true)
            }
            return (LayerStatus(state: t < 0.5 ? a.state : b.state, progress: 1), out)
        }
    }

    struct Model {
        var specs: [String: DialSpec] = [:]
        var lanes: [Lane] = []
        var triggers: Set<String> = []
        /// Inputs that read as something when unset: a choice reads as its first option.
        var inputDefaults: [String: JSONValue] = [:]

        init(_ look: Look) {
            for spec in look.dials where specs[spec.id] == nil { specs[spec.id] = spec }
            for input in look.inputs ?? [] {
                if input.kind == .trigger { triggers.insert(input.id) }
                if input.kind == .choice, inputDefaults[input.id] == nil, let first = input.options?.first {
                    inputDefaults[input.id] = .string(first)
                }
            }

            // Declared layers first, in file order; each claims the dials no earlier layer took.
            var byID: [String: Int] = [:]
            var owner: [String: String] = [:]
            var initials: [String: String?] = [:]
            var blends: [String: BlendSpec] = [:]
            for layer in look.layers ?? [] where !layer.id.isEmpty && byID[layer.id] == nil {
                byID[layer.id] = lanes.count
                var lane = Lane(id: layer.id)
                for dial in layer.dials where specs[dial] != nil && owner[dial] == nil {
                    owner[dial] = layer.id
                    lane.owned.append(dial)
                }
                initials[layer.id] = layer.initial
                if let blend = layer.blend { blends[layer.id] = blend }
                lanes.append(lane)
            }
            var fallback = Lane(id: "")
            fallback.owned = look.dials.map(\.id).filter { owner[$0] == nil }
            var seenOwned = Set<String>()
            fallback.owned = fallback.owned.filter { seenOwned.insert($0).inserted }
            byID[""] = lanes.count
            lanes.append(fallback)

            // Each state id's layer (first in file order), for transitions that name no layer.
            var stateLayer: [String: String] = [:]
            for state in look.states ?? [] {
                // A state naming a layer the look doesn't declare belongs to the default layer.
                guard let index = byID[state.layer ?? ""] ?? byID[""], lanes[index].states[state.id] == nil else { continue }
                if stateLayer[state.id] == nil { stateLayer[state.id] = lanes[index].id }
                // Raw values: moves and blends mix toward them, and only the result is fitted to its dial.
                var fitted: [String: JSONValue] = [:]
                for dial in lanes[index].owned {
                    if let value = state.values[dial], specs[dial] != nil { fitted[dial] = value }
                }
                lanes[index].states[state.id] = fitted
                lanes[index].order.append(state.id)
            }

            for transition in look.transitions ?? [] {
                // With no layer, a transition belongs to its `to` state's layer (CONTRACT.md, States); a
                // named layer is looked up as written, so "" is the default layer.
                let layerID = transition.layer ?? stateLayer[transition.to]
                guard let layerID, let index = byID[layerID], lanes[index].states[transition.to] != nil else { continue }
                var condition: Condition?
                // A blank `when` is no condition: the transition leaves on its own.
                if let when = transition.when, !when.trimmingCharacters(in: .whitespaces).isEmpty {
                    guard let parsed = Condition(when) else { continue }
                    condition = parsed
                }
                let duration = transition.duration.flatMap { $0.isFinite ? $0 : nil } ?? 0
                lanes[index].rules.append(Rule(from: transition.from == "*" ? nil : transition.from, to: transition.to,
                                               duration: Swift.max(0, duration), curve: Curve(transition.curve),
                                               condition: condition, interruptible: transition.interruptible ?? true))
            }

            for index in lanes.indices {
                let id = lanes[index].id
                if let named = initials[id] ?? nil, lanes[index].states[named] != nil {
                    lanes[index].initial = named
                } else {
                    lanes[index].initial = lanes[index].order.first
                }
                if let blend = blends[id] {
                    var stops: [(position: Double, state: String)] = []
                    for stop in blend.stops where stop.count >= 2 {
                        guard let position = stop[0].number, position.isFinite, let state = stop[1].string,
                              lanes[index].states[state] != nil else { continue }
                        stops.append((position, state))
                    }
                    let ordered = stops.enumerated()
                        .sorted { $0.element.position != $1.element.position ? $0.element.position < $1.element.position : $0.offset < $1.offset }
                        .map(\.element)
                    lanes[index].blend = Blend(input: blend.input, stops: ordered)
                }
            }

            // The default layer only shows when it has something to run or hold.
            if let last = lanes.last, last.id.isEmpty, last.owned.isEmpty, last.order.isEmpty { lanes.removeLast() }
        }
    }

    // MARK: - Running one clock layer

    struct Runner {
        let lane: Lane
        let model: Model
        let base: [String: JSONValue]
        var motion: Motion = .resting(state: "")
        /// When the layer last arrived in each state since the inputs last changed, to spot a loop.
        var visits: [String: Double] = [:]

        init(lane: Lane, model: Model, base: [String: JSONValue]) {
            self.lane = lane
            self.model = model
            self.base = base
        }

        /// Goes on from a carry that still fits the look, else starts at rest in the first state at 0.
        mutating func begin(from carry: Carry?, inputs: [String: JSONValue]) {
            if let carry {
                switch carry.motion {
                case .resting(let state) where lane.states[state] != nil:
                    motion = carry.motion
                    return
                case .moving(let move) where lane.states[move.target] != nil:
                    motion = carry.motion
                    return
                default:
                    break
                }
            }
            guard let initial = lane.initial else { return }
            arrive(in: initial, at: 0, inputs: inputs, steps: 0)
        }

        mutating func inputsChanged() { visits = [:] }

        /// Lands every move that ends by `horizon`. A layer that comes back to a state it arrived in
        /// earlier, with the inputs unchanged, repeats that lap from there, so whole laps are skipped.
        mutating func advance(to horizon: Double, inputs: [String: JSONValue]) {
            var skipped = false
            while case .moving(let move) = motion, move.ends <= horizon {
                let earlier = visits[move.target]
                arrive(in: move.target, at: move.ends, inputs: inputs, steps: 0)
                guard !skipped, let earlier, earlier < move.ends, case .moving = motion else { continue }
                let lap = move.ends - earlier
                let laps = ((horizon - move.ends) / lap).rounded(.down)
                guard laps >= 1, laps.isFinite else { continue }
                motion = motion.shifted(by: laps * lap)
                visits = [:]
                skipped = true
            }
        }

        /// An input event: the first transition out of where the layer rests, or is heading if it may be
        /// interrupted, whose condition holds now. Transitions with no `when` don't wait on events.
        mutating func react(at time: Double, inputs: [String: JSONValue], trigger: String?) {
            let from: String
            switch motion {
            case .resting(let state):
                from = state
            case .moving(let move):
                guard move.interruptible else { return }
                from = move.target
            }
            guard let rule = lane.rule(leaving: from, inputs: inputs, trigger: trigger, triggers: model.triggers,
                                       automatic: false) else { return }
            take(rule, at: time, inputs: inputs, steps: 0)
        }

        /// Starts a transition from wherever the layer is now. One with no length arrives at once.
        private mutating func take(_ rule: Rule, at time: Double, inputs: [String: JSONValue], steps: Int) {
            if rule.duration > 0 {
                motion = .moving(Move(target: rule.to, start: startValues(at: time), began: time, ends: time + rule.duration,
                                      duration: rule.duration, curve: rule.curve, interruptible: rule.interruptible))
            } else {
                arrive(in: rule.to, at: time, inputs: inputs, steps: steps + 1)
            }
        }

        /// Rests in `state`, then leaves at once by a transition with no `when` or a condition that holds.
        private mutating func arrive(in state: String, at time: Double, inputs: [String: JSONValue], steps: Int) {
            var here = state
            var count = steps
            while true {
                motion = .resting(state: here)
                visits[here] = time
                guard count < StateMachine.stepCap,
                      let rule = lane.rule(leaving: here, inputs: inputs, trigger: nil, triggers: model.triggers, automatic: true)
                else { return }
                count += 1
                if rule.duration > 0 {
                    motion = .moving(Move(target: rule.to, start: startValues(at: time), began: time, ends: time + rule.duration,
                                          duration: rule.duration, curve: rule.curve, interruptible: rule.interruptible))
                    return
                }
                here = rule.to
            }
        }

        /// Where each owned dial stands at `time`, as the start of a new move.
        private func startValues(at time: Double) -> [String: Start] {
            var start: [String: Start] = [:]
            switch motion {
            case .resting(let state):
                for dial in lane.owned {
                    start[dial] = lane.states[state]?[dial].map(Start.value) ?? .base
                }
            case .moving(let move):
                let eased = move.curve(progress(of: move, at: time))
                for dial in lane.owned {
                    let from = move.start[dial] ?? .base
                    let target = lane.states[move.target]?[dial]
                    if case .base = from, target == nil {
                        start[dial] = .base
                    } else {
                        start[dial] = .value(mixed(dial, from: from, to: move.target, at: eased))
                    }
                }
            }
            return start
        }

        private func progress(of move: Move, at time: Double) -> Double {
            let length = move.duration
            guard length > 0 else { return 1 }
            return Swift.min(1, Swift.max(0, (time - move.began) / length))
        }

        private func mixed(_ dial: String, from: Start, to target: String, at eased: Double) -> JSONValue {
            let a: JSONValue
            switch from {
            case .base: a = base[dial] ?? .null
            case .value(let value): a = value
            }
            let b = lane.value(dial, in: target, base: base)
            guard let spec = model.specs[dial] else { return b }
            return Mixing.mix(a, b, at: eased, type: spec.type, blending: false)
        }

        /// The layer's status and its dials' values at `time`.
        func snapshot(at time: Double) -> (LayerStatus, [String: JSONValue]) {
            var out: [String: JSONValue] = [:]
            switch motion {
            case .resting(let state):
                for dial in lane.owned { out[dial] = lane.value(dial, in: state, base: base) }
                return (LayerStatus(state: lane.states[state] != nil ? state : nil, progress: 1), out)
            case .moving(let move):
                let linear = progress(of: move, at: time)
                let eased = move.curve(linear)
                for dial in lane.owned { out[dial] = mixed(dial, from: move.start[dial] ?? .base, to: move.target, at: eased) }
                return (LayerStatus(state: move.target, progress: linear), out)
            }
        }
    }

    // MARK: - Conditions

    /// A transition's `when`: an input id (a trigger firing, or an input that reads as true), or an input
    /// compared with a value, like `theme == purple`, `scroll > 0.5` or `theme == 'green'`.
    public struct Condition: Hashable, Sendable {
        public enum Comparison: String, CaseIterable, Hashable, Sendable {
            // Two-character operators first, so `<=` isn't read as `<`.
            case equal = "==", notEqual = "!=", atMost = "<=", atLeast = ">=", below = "<", above = ">"
        }

        public var input: String
        public var comparison: Comparison?
        public var value: JSONValue?

        public init(input: String, comparison: Comparison? = nil, value: JSONValue? = nil) {
            self.input = input
            self.comparison = comparison
            self.value = value
        }

        /// Nil when the text can't be read: an id with spaces in it, or a comparison missing a side.
        public init?(_ text: String) {
            let trimmed = text.trimmingCharacters(in: .whitespaces)
            for comparison in Comparison.allCases {
                guard let range = trimmed.range(of: comparison.rawValue) else { continue }
                let left = trimmed[..<range.lowerBound].trimmingCharacters(in: .whitespaces)
                let right = trimmed[range.upperBound...].trimmingCharacters(in: .whitespaces)
                guard Self.isWord(left), let literal = Self.literal(right) else { return nil }
                self.init(input: left, comparison: comparison, value: literal)
                return
            }
            guard Self.isWord(trimmed) else { return nil }
            self.init(input: trimmed)
        }

        private static func isWord(_ text: String) -> Bool {
            !text.isEmpty && !text.contains(where: \.isWhitespace)
        }

        /// A quoted string, true or false, a number, or a bare word.
        private static func literal(_ text: String) -> JSONValue? {
            if text.count >= 2, let quote = text.first, quote == "\"" || quote == "'", text.last == quote {
                return .string(String(text.dropFirst().dropLast()))
            }
            if text == "true" { return .bool(true) }
            if text == "false" { return .bool(false) }
            if let number = Double(text), number.isFinite { return .number(number) }
            return isWord(text) ? .string(text) : nil
        }

        /// Whether it holds for these inputs. `trigger` is the trigger firing right now, if any; a trigger
        /// holds only as it fires, and an input nobody set never matches.
        public func holds(inputs: [String: JSONValue], trigger: String?, triggers: Set<String>) -> Bool {
            guard let comparison else {
                if triggers.contains(input) { return trigger == input }
                return Self.isTrue(inputs[input])
            }
            guard !triggers.contains(input), let actual = inputs[input], let value else { return false }
            // A number and a string that reads as that number are equal.
            func loose(_ a: JSONValue, _ b: JSONValue) -> Bool {
                func reading(_ text: String) -> Double? {
                    Double(text.trimmingCharacters(in: .whitespaces)).flatMap { $0.isFinite ? $0 : nil }
                }
                switch (a, b) {
                case let (.number(n), .string(text)), let (.string(text), .number(n)): return reading(text) == n
                default: return a == b
                }
            }
            switch comparison {
            case .equal: return loose(actual, value)
            case .notEqual: return !loose(actual, value)
            case .atMost, .atLeast, .below, .above:
                guard let a = actual.number, let b = value.number else { return false }
                switch comparison {
                case .atMost: return a <= b
                case .atLeast: return a >= b
                case .below: return a < b
                default: return a > b
                }
            }
        }

        private static func isTrue(_ value: JSONValue?) -> Bool {
            switch value {
            case .bool(let flag)?: return flag
            case .number(let n)?: return n != 0 && !n.isNaN
            case .string(let text)?: return !text.isEmpty
            default: return false
            }
        }
    }

    // MARK: - Curves

    /// How a transition eases from 0 to 1.
    public enum Curve: Hashable, Sendable {
        case linear
        /// A CSS-style cubic Bézier through (0, 0), (x1, y1), (x2, y2), (1, 1).
        case cubic(Double, Double, Double, Double)
        /// A spring that settles by the end; `bounce` 0 never overshoots.
        case spring(bounce: Double)

        /// An unknown or missing curve is linear.
        public init(_ text: String?) {
            self = text.flatMap(Curve.parse) ?? .linear
        }

        /// "linear" (or nothing), "easeIn", "easeOut", "easeInOut", "cubic(x1, y1, x2, y2)", "spring" or
        /// "spring(bounce)"; spaces don't matter. Nil for anything else.
        public static func parse(_ text: String) -> Curve? {
            let compact = String(text.filter { !$0.isWhitespace })
            switch compact {
            case "", "linear": return .linear
            case "easeIn": return .cubic(0.42, 0, 1, 1)
            case "easeOut": return .cubic(0, 0, 0.58, 1)
            case "easeInOut": return .cubic(0.42, 0, 0.58, 1)
            case "spring": return .spring(bounce: 0)
            default: break
            }
            guard compact.hasSuffix(")"), let open = compact.firstIndex(of: "(") else { return nil }
            let name = compact[..<open]
            let inner = compact[compact.index(after: open)..<compact.index(before: compact.endIndex)]
            var numbers: [Double] = []
            for part in inner.split(separator: ",", omittingEmptySubsequences: false) {
                guard let number = Double(part), number.isFinite else { return nil }
                numbers.append(number)
            }
            func unit(_ x: Double) -> Double { Swift.min(1, Swift.max(0, x)) }
            switch (name, numbers.count) {
            case ("cubic", 4): return .cubic(unit(numbers[0]), numbers[1], unit(numbers[2]), numbers[3])
            case ("spring", 1): return .spring(bounce: Swift.min(0.9, Swift.max(0, numbers[0])))
            default: return nil
            }
        }

        /// The eased value at `t`: 0 at or before 0, 1 at or after 1.
        public func callAsFunction(_ t: Double) -> Double {
            if t.isNaN || t <= 0 { return 0 }
            if t >= 1 { return 1 }
            switch self {
            case .linear:
                return t
            case let .cubic(x1, y1, x2, y2):
                return Bezier(x1: x1, y1: y1, x2: x2, y2: y2).y(atX: t)
            case .spring(let bounce):
                return Self.spring(t, damping: 1 - bounce)
            }
        }

        /// A damped spring that has all but settled by t = 1. At full damping it's critically damped.
        private static func spring(_ t: Double, damping zeta: Double) -> Double {
            if zeta >= 1 {
                return 1 - (1 + 6.6 * t) * exp(-6.6 * t)
            }
            let w = 4.6 / zeta
            let wd = w * (1 - zeta * zeta).squareRoot()
            return 1 - exp(-zeta * w * t) * (cos(wd * t) + zeta * w / wd * sin(wd * t))
        }
    }

    /// A unit cubic Bézier written as polynomials in its parameter s, solved for s at a given x.
    private struct Bezier {
        let ax, bx, cx, ay, by, cy: Double

        init(x1: Double, y1: Double, x2: Double, y2: Double) {
            cx = 3 * x1
            bx = 3 * (x2 - x1) - cx
            ax = 1 - cx - bx
            cy = 3 * y1
            by = 3 * (y2 - y1) - cy
            ay = 1 - cy - by
        }

        func x(_ s: Double) -> Double { ((ax * s + bx) * s + cx) * s }
        func y(_ s: Double) -> Double { ((ay * s + by) * s + cy) * s }
        func slope(_ s: Double) -> Double { (3 * ax * s + 2 * bx) * s + cx }

        /// Newton's method from s = x, falling back to halving the interval if the slope goes flat.
        func y(atX target: Double) -> Double {
            let tolerance = 1e-7
            var s = target
            for _ in 0..<8 {
                let miss = x(s) - target
                if Swift.abs(miss) < tolerance { return y(s) }
                let d = slope(s)
                if Swift.abs(d) < 1e-6 { break }
                s -= miss / d
            }
            var low = 0.0, high = 1.0
            s = target
            for _ in 0..<60 {
                let here = x(s)
                if Swift.abs(here - target) < tolerance { break }
                if target > here { low = s } else { high = s }
                s = (low + high) / 2
            }
            return y(s)
        }
    }
}

/// Values between two ends: numbers along the line, colours channel by channel in sRGB, and everything
/// else at one end. A transition takes the far end at once; a blend takes the nearer one.
enum Mixing {
    static func mix(_ a: JSONValue, _ b: JSONValue, at t: Double, type: DialType, blending: Bool) -> JSONValue {
        switch type {
        case .number:
            if let x = a.number, let y = b.number { return .number(x + (y - x) * t) }
        case .color:
            if let x = a.string.flatMap(HexColor.bytes), let y = b.string.flatMap(HexColor.bytes) {
                return .string(color(x, y, at: t))
            }
        case .bool, .choice, .seed:
            break
        }
        return blending && t < 0.5 ? a : b
    }

    private static func color(_ a: [UInt8], _ b: [UInt8], at t: Double) -> String {
        func channel(_ i: Int) -> Double {
            let x = Double(a[i]) / 255, y = Double(b[i]) / 255
            return x + (y - x) * t
        }
        var text = HexColor.hex(r: channel(0), g: channel(1), b: channel(2))
        let alpha = HexColor.byte(channel(3))
        if alpha != 255 { text += String(format: "%02x", alpha) }
        return text
    }
}
