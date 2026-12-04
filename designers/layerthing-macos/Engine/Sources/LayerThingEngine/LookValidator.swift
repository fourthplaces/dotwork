import Foundation

/// Problems in a look.json (and its graph.json) that a designer or Claude should fix, as whole sentences.
/// An empty list means nothing was found. The order is stable: dial ids, dial values, outputs, sizes,
/// inputs, layers, states, transitions, then the graph.
public enum LookValidator {
    public static func problems(_ look: Look) -> [String] {
        var audit = Audit(look: look)
        audit.run()
        return audit.found
    }

    public static func problems(_ look: Look, graph: GraphSpec?) -> [String] {
        guard let graph else { return problems(look) }
        return problems(look) + graphProblems(graph, look: look)
    }

    public static func graphProblems(_ graph: GraphSpec, look: Look) -> [String] {
        var found = duplicates(graph.nodes.map(\.id), noun: "Graph node")
        let dials = Set(look.dials.map(\.id))
        var shownOn: [String: String] = [:]
        for node in graph.nodes {
            for dial in once(node.dials) {
                if !dials.contains(dial) {
                    found.append("Graph node \"\(node.id)\" shows \"\(dial)\", which isn't a dial.")
                } else if let other = shownOn[dial], other != node.id {
                    found.append("Dial \"\(dial)\" is on two graph nodes, \"\(other)\" and \"\(node.id)\"; it can be on one.")
                } else {
                    shownOn[dial] = node.id
                }
            }
            if let position = node.position, position.count != 2 || !position.allSatisfy(\.isFinite) {
                found.append("Graph node \"\(node.id)\" has position \(describe(.array(position.map(JSONValue.number)))); use [x, y].")
            }
        }
        let nodes = Set(graph.nodes.map(\.id))
        for wire in graph.wires {
            for end in once([wire.from, wire.to]) where !nodes.contains(end) {
                found.append("Graph wire from \"\(wire.from)\" to \"\(wire.to)\": there's no node \"\(end)\".")
            }
        }
        return found
    }

    // MARK: - Words for messages

    /// A number as a person writes it: whole numbers without a point.
    static func format(_ n: Double) -> String {
        if n.isFinite, n.rounded() == n, Swift.abs(n) < 1e15 { return String(Int64(n)) }
        return String(n)
    }

    /// A JSON value as it reads in a sentence: strings quoted, lists as `[a, b]`.
    static func describe(_ value: JSONValue) -> String {
        switch value {
        case .null: return "null"
        case .bool(let flag): return flag ? "true" : "false"
        case .number(let n): return format(n)
        case .string(let text): return StableJSON.string(text)
        case .array(let items): return "[" + items.map(describe).joined(separator: ", ") + "]"
        case .object:
            let encoder = JSONEncoder()
            encoder.outputFormatting = [.sortedKeys, .withoutEscapingSlashes]
            return (try? encoder.encode(value)).map { String(decoding: $0, as: UTF8.self) } ?? "{…}"
        }
    }

    /// The input kinds, as the validator suggests them.
    static var inputKinds: String { InputKind.known.map(\.text).joined(separator: ", ") }

    /// Words the Metal compiler won't take as a struct field name: C++14 keywords and Metal's own `half`.
    static let metalReserved: Set<String> = [
        "alignas", "alignof", "and", "and_eq", "asm", "auto", "bitand", "bitor", "bool", "break", "case", "catch", "char",
        "class", "compl", "const", "const_cast", "constexpr", "continue", "decltype", "default", "delete", "do", "double",
        "dynamic_cast", "else", "enum", "explicit", "export", "extern", "false", "float", "for", "friend", "goto", "half",
        "if", "inline", "int", "long", "mutable", "namespace", "new", "noexcept", "not", "not_eq", "nullptr", "operator",
        "or", "or_eq", "private", "protected", "public", "register", "reinterpret_cast", "return", "short", "signed",
        "sizeof", "static", "static_assert", "static_cast", "struct", "switch", "template", "this", "thread_local",
        "throw", "true", "try", "typedef", "typeid", "typename", "union", "unsigned", "using", "virtual", "void",
        "volatile", "while", "xor", "xor_eq",
    ]

    /// Macros metal_stdlib defines as numbers, so a field with the name becomes a number and won't compile.
    static let metalMacros: Set<String> = [
        "FLT_DIG", "FLT_MANT_DIG", "FLT_MAX_10_EXP", "FLT_MAX_EXP", "FLT_MIN_10_EXP", "FLT_MIN_EXP", "FLT_RADIX",
        "FLT_MAX", "FLT_MIN", "FLT_EPSILON", "MAXFLOAT",
        "M_E_F", "M_LOG2E_F", "M_LOG10E_F", "M_LN2_F", "M_LN10_F", "M_PI_F", "M_PI_2_F", "M_PI_4_F", "M_1_PI_F",
        "M_2_PI_F", "M_2_SQRTPI_F", "M_SQRT2_F", "M_SQRT1_2_F",
        "HALF_DIG", "HALF_MANT_DIG", "HALF_MAX_10_EXP", "HALF_MAX_EXP", "HALF_MIN_10_EXP", "HALF_MIN_EXP", "HALF_RADIX",
        "HALF_MAX", "HALF_MIN", "HALF_EPSILON",
        "M_E_H", "M_LOG2E_H", "M_LOG10E_H", "M_LN2_H", "M_LN10_H", "M_PI_H", "M_PI_2_H", "M_PI_4_H", "M_1_PI_H",
        "M_2_PI_H", "M_2_SQRTPI_H", "M_SQRT2_H", "M_SQRT1_2_H",
    ]

    /// Letters, digits and `_` (ASCII), not starting with a digit.
    static func isIdentifier(_ text: String) -> Bool {
        guard let first = text.utf8.first, !(48...57).contains(first) else { return false }
        return text.utf8.allSatisfy { (48...57).contains($0) || (65...90).contains($0) || (97...122).contains($0) || $0 == 95 }
    }

    /// `#` and six or eight hex digits.
    static func isColor(_ value: JSONValue) -> Bool {
        guard let text = value.string else { return false }
        return text.hasPrefix("#") && HexColor.canonical(text) != nil
    }

    /// One sentence per id used more than once, in the order the ids first appear.
    static func duplicates(_ ids: [String], noun: String) -> [String] {
        var counts: [String: Int] = [:]
        for id in ids { counts[id, default: 0] += 1 }
        return once(ids).compactMap { id in
            let count = counts[id] ?? 0
            return count > 1 ? "\(noun) id \"\(id)\" is used \(count) times; ids must be unique." : nil
        }
    }

    /// The items in order with repeats left out.
    static func once(_ items: [String]) -> [String] {
        var seen = Set<String>()
        return items.filter { seen.insert($0).inserted }
    }

    // MARK: - One look

    private struct Audit {
        let look: Look
        var found: [String] = []

        let dials: [String: DialSpec]
        let inputs: [String: InputSpec]
        let states: [String: StateSpec]
        let layers: [String: LayerSpec]
        /// Each dial's layer: the first declared layer that lists it.
        var owner: [String: String] = [:]

        init(look: Look) {
            self.look = look
            func firsts<T>(_ items: [T], _ id: (T) -> String) -> [String: T] {
                var out: [String: T] = [:]
                for item in items where out[id(item)] == nil { out[id(item)] = item }
                return out
            }
            dials = firsts(look.dials, \.id)
            inputs = firsts(look.inputs ?? [], \.id)
            states = firsts(look.states ?? [], \.id)
            layers = firsts(look.layers ?? [], \.id)
        }

        mutating func run() {
            dialIDs()
            for dial in look.dials { dialValues(dial) }
            outputs()
            sizes()
            inputProblems()
            layerProblems()
            stateProblems()
            transitionProblems()
        }

        // MARK: Dials

        private mutating func dialIDs() {
            found += LookValidator.duplicates(look.dials.map(\.id), noun: "Dial")
            let drawsMetal = look.outputs.contains { $0.kind == .metal }
            for id in LookValidator.once(look.dials.map(\.id)) {
                if !LookValidator.isIdentifier(id) {
                    found.append("Dial id \"\(id)\" isn't a valid identifier: use letters, digits and _, and don't start with a digit.")
                    continue
                }
                guard drawsMetal else { continue }
                if LookValidator.metalReserved.contains(id) {
                    found.append("Dial id \"\(id)\" is a Metal keyword, so the generated LTDials struct won't compile. Rename it.")
                } else if LookValidator.metalMacros.contains(id) {
                    found.append("Dial id \"\(id)\" is a Metal macro, so the generated LTDials struct won't compile. Rename it.")
                } else if id == "float4" {
                    found.append("Dial id \"float4\" is the type of every LTDials field, so the struct won't compile once another dial follows it. Rename it.")
                }
            }
        }

        private mutating func dialValues(_ dial: DialSpec) {
            let name = "Dial \"\(dial.id)\""
            let shown = LookValidator.describe(dial.default)
            switch dial.type {
            case .number:
                numberProblems(dial, name: name)
            case .color:
                if !LookValidator.isColor(dial.default) {
                    found.append("\(name): default \(shown) isn't a colour; use \"#rrggbb\" or \"#rrggbbaa\".")
                }
                for pick in dial.sweet ?? [] where !LookValidator.isColor(pick) {
                    found.append("\(name): sweet colour \(LookValidator.describe(pick)) isn't a colour; use \"#rrggbb\" or \"#rrggbbaa\".")
                }
            case .bool:
                if dial.default.bool == nil { found.append("\(name): default \(shown) should be true or false.") }
            case .choice:
                let options = dial.options ?? []
                guard !options.isEmpty else {
                    found.append("\(name) is a choice with no options.")
                    return
                }
                let list = options.joined(separator: ", ")
                if let text = dial.default.string {
                    if !options.contains(text) { found.append("\(name): default \(shown) isn't one of its options (\(list)).") }
                } else {
                    found.append("\(name): default \(shown) should be one of its options (\(list)).")
                }
                for pick in dial.sweet ?? [] where !(pick.string.map(options.contains) ?? false) {
                    found.append("\(name): sweet option \(LookValidator.describe(pick)) isn't one of its options (\(list)).")
                }
            case .seed:
                if dial.default.string == nil { found.append("\(name): default \(shown) should be a string, like \"a1\".") }
            }
        }

        private mutating func numberProblems(_ dial: DialSpec, name: String) {
            let f = LookValidator.format
            if let min = dial.min, let max = dial.max, min > max {
                found.append("\(name): min \(f(min)) is above max \(f(max)).")
            }
            if let step = dial.step, !(step > 0) {
                found.append("\(name): step \(f(step)) should be above 0.")
            }
            if let value = dial.default.number {
                if let min = dial.min, value < min {
                    found.append("\(name): default \(f(value)) is below min \(f(min)).")
                } else if let max = dial.max, value > max {
                    found.append("\(name): default \(f(value)) is above max \(f(max)).")
                }
            } else {
                found.append("\(name): default \(LookValidator.describe(dial.default)) should be a number.")
            }
            guard let sweet = dial.sweet else { return }
            guard sweet.count == 2, let low = sweet[0].number, let high = sweet[1].number else {
                found.append("\(name): sweet should be [low, high], not \(LookValidator.describe(.array(sweet))).")
                return
            }
            let spot = "sweet spot [\(f(low)), \(f(high))]"
            if low > high { found.append("\(name): \(spot) runs high to low.") }
            if let min = dial.min, Swift.min(low, high) < min { found.append("\(name): \(spot) goes below min \(f(min)).") }
            if let max = dial.max, Swift.max(low, high) > max { found.append("\(name): \(spot) goes past max \(f(max)).") }
        }

        /// Why a value can't go into a dial, as the end of a sentence, or nil.
        private func valueProblem(_ spec: DialSpec, _ value: JSONValue) -> String? {
            switch spec.type {
            case .number:
                return (value.number?.isFinite ?? false) ? nil : "isn't a number"
            case .color:
                return LookValidator.isColor(value) ? nil : "isn't a \"#rrggbb\" or \"#rrggbbaa\" colour"
            case .bool:
                return value.bool == nil ? "isn't true or false" : nil
            case .choice:
                let options = spec.options ?? []
                if let text = value.string, options.contains(text) { return nil }
                return "isn't one of its options (\(options.joined(separator: ", ")))"
            case .seed:
                if value.string != nil { return nil }
                if let n = value.number, Dials.wholeNumber(n) != nil { return nil }
                return "isn't a word or a whole number"
            }
        }

        // MARK: Outputs and sizes

        private mutating func outputs() {
            if look.outputs.isEmpty {
                found.append("The look has no outputs, so no canvas can draw it.")
                return
            }
            for output in look.outputs where output.entry.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
                found.append("The \(output.kind.rawValue) output has no entry file.")
            }
            var counts: [OutputKind: Int] = [:]
            var order: [OutputKind] = []
            for output in look.outputs {
                if counts[output.kind] == nil { order.append(output.kind) }
                counts[output.kind, default: 0] += 1
            }
            for kind in order where (counts[kind] ?? 0) > 1 {
                found.append("The look has \(counts[kind] ?? 0) \(kind.rawValue) outputs; a canvas only ever uses the first.")
            }
        }

        private mutating func sizes() {
            let known = SizePreset.all.map(\.id).joined(separator: ", ")
            for id in look.presets ?? [] where SizePreset.named(id) == nil {
                found.append("Size \"\(id)\" isn't a size preset; use \(known).")
            }
        }

        // MARK: Inputs

        private mutating func inputProblems() {
            let list = look.inputs ?? []
            found += LookValidator.duplicates(list.map(\.id), noun: "Input")
            for input in list {
                let name = "Input \"\(input.id)\""
                switch input.kind {
                case .unknown(let word):
                    found.append("\(name) has kind \"\(word)\"; use \(LookValidator.inputKinds).")
                case .choice:
                    if (input.options ?? []).isEmpty { found.append("\(name) is a choice with no options.") }
                case .number:
                    if let min = input.min, let max = input.max, min > max {
                        found.append("\(name): min \(LookValidator.format(min)) is above max \(LookValidator.format(max)).")
                    }
                case .image, .trigger, .bool:
                    break
                }
            }
        }

        // MARK: Layers

        /// The layer a state is on, or nil for the default layer.
        private static func layerOf(_ state: StateSpec) -> String? {
            guard let layer = state.layer, !layer.isEmpty else { return nil }
            return layer
        }

        /// "is on layer \"x\"" or "has no layer", for a state.
        private static func whereIs(_ state: StateSpec) -> String {
            layerOf(state).map { "is on layer \"\($0)\"" } ?? "has no layer"
        }

        private mutating func layerProblems() {
            let list = look.layers ?? []
            found += LookValidator.duplicates(list.map(\.id), noun: "Layer")
            for layer in list {
                let name = "Layer \"\(layer.id)\""
                for dial in layer.dials {
                    if dials[dial] == nil {
                        found.append("\(name) owns \"\(dial)\", which isn't a dial.")
                    } else if let first = owner[dial], first != layer.id {
                        found.append("Dial \"\(dial)\" is owned by two layers, \"\(first)\" and \"\(layer.id)\"; it can belong to one.")
                    } else {
                        owner[dial] = layer.id
                    }
                }
                if let initial = layer.initial {
                    if let state = states[initial] {
                        if Self.layerOf(state) != layer.id {
                            found.append("\(name) starts in \"\(initial)\", but that state \(Self.whereIs(state)).")
                        }
                    } else {
                        found.append("\(name) starts in \"\(initial)\", which isn't a state.")
                    }
                }
                if let blend = layer.blend { blendProblems(blend, layer: layer, name: name) }
            }
        }

        private mutating func blendProblems(_ blend: BlendSpec, layer: LayerSpec, name: String) {
            if let input = inputs[blend.input] {
                if input.kind != .number {
                    found.append("\(name) blends on input \"\(blend.input)\", which is a \(input.kind.text), not a number.")
                }
            } else {
                found.append("\(name) blends on input \"\(blend.input)\", which isn't declared in inputs.")
            }
            for stop in blend.stops {
                guard stop.count == 2, let position = stop[0].number, let stateID = stop[1].string else {
                    found.append("\(name) has a blend stop \(LookValidator.describe(.array(stop))); use [position, \"state\"].")
                    continue
                }
                let at = "\(name) has a blend stop at \(LookValidator.format(position)) for \"\(stateID)\""
                if let state = states[stateID] {
                    if Self.layerOf(state) != layer.id { found.append("\(at), but that state \(Self.whereIs(state)).") }
                } else {
                    found.append("\(at), which isn't a state.")
                }
            }
        }

        // MARK: States

        private mutating func stateProblems() {
            let list = look.states ?? []
            found += LookValidator.duplicates(list.map(\.id), noun: "State")
            for state in list {
                let name = "State \"\(state.id)\""
                let layerID = Self.layerOf(state)
                let declared = layerID.map { layers[$0] != nil } ?? true
                if let layerID, !declared {
                    found.append("\(name) is on layer \"\(layerID)\", which isn't declared in layers.")
                }
                for key in state.values.keys.sorted() {
                    let value = state.values[key]!
                    guard let spec = dials[key] else {
                        found.append("\(name) sets \"\(key)\", which isn't a dial.")
                        continue
                    }
                    if let layerID {
                        if declared, owner[key] != layerID {
                            if let other = owner[key] {
                                found.append("\(name) is on layer \"\(layerID)\" but sets \"\(key)\", which layer \"\(other)\" owns.")
                            } else {
                                found.append("\(name) is on layer \"\(layerID)\" but sets \"\(key)\", which that layer doesn't own.")
                            }
                        }
                    } else if let other = owner[key] {
                        found.append("\(name) has no layer but sets \"\(key)\", which layer \"\(other)\" owns.")
                    }
                    if let reason = valueProblem(spec, value) {
                        found.append("\(name) sets \"\(key)\" to \(LookValidator.describe(value)), which \(reason).")
                    }
                }
            }
        }

        // MARK: Transitions

        private mutating func transitionProblems() {
            for transition in look.transitions ?? [] {
                let name = "Transition from \"\(transition.from)\" to \"\(transition.to)\""
                let named = transition.layer.flatMap { $0.isEmpty ? nil : $0 }
                // With no layer, a transition belongs to its `to` state's layer (CONTRACT.md, States), as in StateMachine.
                let layerID = named ?? states[transition.to].flatMap(Self.layerOf)
                if let named, layers[named] == nil {
                    found.append("\(name) is on layer \"\(named)\", which isn't declared in layers.")
                } else {
                    let ends = transition.from == "*" ? [transition.to] : LookValidator.once([transition.from, transition.to])
                    for end in ends {
                        guard let state = states[end] else {
                            found.append("\(name): there's no state \"\(end)\".")
                            continue
                        }
                        guard Self.layerOf(state) != layerID else { continue }
                        let mine = layerID.map { "is on layer \"\($0)\"" } ?? "has no layer"
                        found.append("\(name) \(mine), but state \"\(end)\" \(Self.whereIs(state)).")
                    }
                    if let layerID, layers[layerID]?.blend != nil {
                        found.append("\(name) is on layer \"\(layerID)\", which follows a blend, so it never runs.")
                    }
                }
                if let duration = transition.duration, duration < 0 {
                    found.append("\(name) has a negative duration.")
                }
                if let curve = transition.curve, StateMachine.Curve.parse(curve) == nil {
                    found.append("\(name) has curve \"\(curve)\"; use linear, easeIn, easeOut, easeInOut, cubic(x1, y1, x2, y2) or spring(bounce).")
                }
                if let when = transition.when { conditionProblems(when, name: name) }
            }
        }

        private mutating func conditionProblems(_ when: String, name: String) {
            guard let condition = StateMachine.Condition(when) else {
                found.append("\(name) has when \"\(when)\", which can't be read; use an input id, or a comparison like \"theme == purple\".")
                return
            }
            guard let input = inputs[condition.input] else {
                found.append("\(name) waits on input \"\(condition.input)\", which isn't declared in inputs.")
                return
            }
            guard condition.comparison != nil, let value = condition.value else { return }
            let compared = "\(name) compares \"\(condition.input)\" with \(LookValidator.describe(value))"
            switch input.kind {
            case .trigger:
                found.append("\(name) compares trigger \"\(condition.input)\"; a trigger only fires, so use when \"\(condition.input)\".")
            case .choice:
                let options = input.options ?? []
                if !options.isEmpty, !(value.string.map(options.contains) ?? false) {
                    found.append("\(compared), which isn't one of its options (\(options.joined(separator: ", "))).")
                }
            case .number:
                if value.number == nil { found.append("\(compared), which isn't a number.") }
            case .bool:
                if value.bool == nil { found.append("\(compared), which isn't true or false.") }
            case .image, .unknown:
                break
            }
        }
    }
}
