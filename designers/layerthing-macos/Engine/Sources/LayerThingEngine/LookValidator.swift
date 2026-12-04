import Foundation

/// Finds mistakes in a look.json that would otherwise surface later as odd dial behaviour or a
/// shader that won't compile. Each problem is one plain sentence naming the dial or output.
public enum LookValidator {
    public static func problems(_ look: Look) -> [String] {
        var out: [String] = []

        var counts: [String: Int] = [:]
        for dial in look.dials { counts[dial.id, default: 0] += 1 }
        for (id, count) in counts.sorted(by: { $0.key < $1.key }) where count > 1 {
            out.append("Dial id \"\(id)\" is used \(count) times; ids must be unique.")
        }

        for dial in look.dials {
            out += identifierProblems(dial.id)
            out += dialProblems(dial)
        }

        if look.outputs.isEmpty {
            out.append("The look has no outputs, so no canvas can draw it.")
        }
        for output in look.outputs where output.entry.trimmingCharacters(in: .whitespaces).isEmpty {
            out.append("The \(output.kind.rawValue) output has no entry file.")
        }
        var kinds: [OutputKind: Int] = [:]
        for output in look.outputs { kinds[output.kind, default: 0] += 1 }
        for kind in OutputKind.allCases where kinds[kind, default: 0] > 1 {
            out.append("The look has \(kinds[kind]!) \(kind.rawValue) outputs; a canvas only ever uses the first.")
        }
        for id in look.presets ?? [] where SizePreset.named(id) == nil {
            out.append("Size \"\(id)\" isn't a size preset; use \(SizePreset.all.map(\.id).joined(separator: ", ")).")
        }
        return out + stateProblems(look)
    }

    /// The look's problems plus its node view's, when it has one.
    public static func problems(_ look: Look, graph: GraphSpec?) -> [String] {
        problems(look) + (graph.map { graphProblems($0, look: look) } ?? [])
    }

    /// Dial ids become field names in Metal and keys in JS: ASCII letters, digits and `_`, not starting with a digit.
    static func identifierProblems(_ id: String) -> [String] {
        let valid = !id.isEmpty && id.unicodeScalars.allSatisfy { $0.isASCII && (CharacterSet.alphanumerics.contains($0) || $0 == "_") }
            && !(id.first?.isNumber ?? false)
        if !valid {
            return ["Dial id \"\(id)\" isn't a valid identifier: use letters, digits and _, and don't start with a digit."]
        }
        if metalReserved.contains(id) {
            return ["Dial id \"\(id)\" is a Metal keyword, so the generated LTDials struct won't compile. Rename it."]
        }
        if metalMacros.contains(id) {
            return ["Dial id \"\(id)\" is a Metal macro, so the generated LTDials struct won't compile. Rename it."]
        }
        if id == "float4" {
            return ["Dial id \"float4\" is the type of every LTDials field, so the struct won't compile once another dial follows it. Rename it."]
        }
        return []
    }

    static func dialProblems(_ dial: DialSpec) -> [String] {
        let name = "Dial \"\(dial.id)\""
        var out: [String] = []
        let value = dial.default
        let sweet = dial.sweet ?? []
        switch dial.type {
        case .number:
            if let lo = dial.min, let hi = dial.max, lo > hi {
                out.append("\(name): min \(format(lo)) is above max \(format(hi)).")
            }
            if let step = dial.step, !(step > 0 && step.isFinite) {
                out.append("\(name): step \(format(step)) should be above 0.")
            }
            if let n = value.number {
                out += rangeProblems(name, "default \(format(n))", n, dial)
            } else {
                out.append("\(name): default \(describe(value)) should be a number.")
            }
            if dial.sweet != nil {
                let ends = sweet.compactMap(\.number)
                if sweet.count != 2 || ends.count != 2 {
                    out.append("\(name): sweet should be [low, high], not \(describe(.array(sweet))).")
                } else if ends[0] > ends[1] {
                    out.append("\(name): sweet spot [\(format(ends[0])), \(format(ends[1]))] runs high to low.")
                } else {
                    let label = "sweet spot [\(format(ends[0])), \(format(ends[1]))]"
                    if let lo = dial.min, ends[0] < lo { out.append("\(name): \(label) goes below min \(format(lo)).") }
                    if let hi = dial.max, ends[1] > hi { out.append("\(name): \(label) goes past max \(format(hi)).") }
                }
            }
        case .color:
            if !isColor(value) {
                out.append("\(name): default \(describe(value)) isn't a colour; use \"#rrggbb\" or \"#rrggbbaa\".")
            }
            for entry in sweet where !isColor(entry) {
                out.append("\(name): sweet colour \(describe(entry)) isn't a colour; use \"#rrggbb\" or \"#rrggbbaa\".")
            }
        case .bool:
            if value.bool == nil { out.append("\(name): default \(describe(value)) should be true or false.") }
        case .choice:
            let options = dial.options ?? []
            if options.isEmpty {
                out.append("\(name) is a choice with no options.")
            } else {
                let list = options.joined(separator: ", ")
                if let s = value.string {
                    if !options.contains(s) { out.append("\(name): default \"\(s)\" isn't one of its options (\(list)).") }
                } else {
                    out.append("\(name): default \(describe(value)) should be one of its options (\(list)).")
                }
                for entry in sweet where !(entry.string.map(options.contains) ?? false) {
                    out.append("\(name): sweet option \(describe(entry)) isn't one of its options (\(list)).")
                }
            }
        case .seed:
            if value.string == nil { out.append("\(name): default \(describe(value)) should be a string, like \"a1\".") }
        }
        return out
    }

    static func rangeProblems(_ name: String, _ label: String, _ n: Double, _ dial: DialSpec) -> [String] {
        if let lo = dial.min, n < lo { return ["\(name): \(label) is below min \(format(lo))."] }
        if let hi = dial.max, n > hi { return ["\(name): \(label) is above max \(format(hi))."] }
        return []
    }

    static func isColor(_ value: JSONValue) -> Bool {
        guard let s = value.string else { return false }
        return s.hasPrefix("#") && HexColor.parse(s) != nil
    }

    static func format(_ n: Double) -> String {
        n == n.rounded() && abs(n) < 1e15 ? String(Int(n)) : String(n)
    }

    static func describe(_ value: JSONValue) -> String {
        let encoder = JSONEncoder()
        encoder.outputFormatting = [.sortedKeys, .withoutEscapingSlashes]
        return (try? encoder.encode(value)).map { String(decoding: $0, as: UTF8.self) } ?? "\(value)"
    }

    /// Words that can't name a field in the generated Metal struct. Checked against the Metal compiler
    /// on macOS 26: each of these fails as `float4 <word>;`, and type names like `uint` or `texture` don't.
    static let metalReserved: Set<String> = [
        // Types and Metal address spaces and stages
        "bool", "char", "short", "int", "long", "half", "bfloat", "float", "double", "void", "wchar_t",
        "char16_t", "char32_t", "device", "constant", "thread", "threadgroup", "threadgroup_imageblock",
        "ray_data", "object_data", "kernel", "vertex", "fragment",
        // C++ keywords and alternative tokens
        "alignas", "alignof", "and", "and_eq", "asm", "auto", "bitand", "bitor", "break", "case", "catch",
        "class", "compl", "const", "const_cast", "constexpr", "continue", "decltype", "default", "delete", "do",
        "dynamic_cast", "else", "enum", "explicit", "export", "extern", "false", "for", "friend", "goto", "if",
        "inline", "mutable", "namespace", "new", "noexcept", "not", "not_eq", "nullptr", "operator", "or",
        "or_eq", "private", "protected", "public", "register", "reinterpret_cast", "return", "signed", "sizeof",
        "static", "static_assert", "static_cast", "struct", "switch", "template", "this", "thread_local",
        "throw", "true", "try", "typedef", "typeid", "typename", "union", "unsigned", "using", "virtual",
        "volatile", "while", "xor", "xor_eq",
    ]

    /// Macros from metal_stdlib that break the struct as a field name, found by compiling each
    /// `#define` in the Metal headers on macOS 26 as `float4 <name>;`.
    static let metalMacros: Set<String> = [
        "BFLT_DECIMAL_DIG", "BFLT_DIG", "BFLT_EPSILON", "BFLT_MANT_DIG", "BFLT_MAX", "BFLT_MAX_10_EXP", "BFLT_MAX_EXP",
        "BFLT_MIN", "BFLT_MIN_10_EXP", "BFLT_MIN_EXP", "BFLT_RADIX", "CHAR_BIT", "CHAR_MAX", "CHAR_MIN",
        "FLT_DECIMAL_DIG", "FLT_DIG", "FLT_EPSILON", "FLT_MANT_DIG", "FLT_MAX", "FLT_MAX_10_EXP", "FLT_MAX_EXP",
        "FLT_MIN", "FLT_MIN_10_EXP", "FLT_MIN_EXP", "FLT_RADIX", "FP_ILOGB0", "FP_ILOGBNAN",
        "HALF_DECIMAL_DIG", "HALF_DIG", "HALF_EPSILON", "HALF_MANT_DIG", "HALF_MAX", "HALF_MAX_10_EXP", "HALF_MAX_EXP",
        "HALF_MIN", "HALF_MIN_10_EXP", "HALF_MIN_EXP", "HALF_RADIX", "HUGE_VALBF", "HUGE_VALF", "HUGE_VALH",
        "INFINITY", "INT_MAX", "INT_MIN", "LONG_MAX", "LONG_MIN", "MAXBFLOAT", "MAXFLOAT", "MAXHALF",
        "METAL_ASM", "METAL_CONST", "METAL_EXPLICIT", "METAL_FUNC", "METAL_IMPLICIT", "METAL_INTERNAL",
        "METAL_MAYBE_UNDEF", "METAL_NON_NULL_RETURN", "METAL_NOTHROW", "METAL_PURE",
        "M_1_PI_BF", "M_1_PI_F", "M_1_PI_H", "M_2_PI_BF", "M_2_PI_F", "M_2_PI_H", "M_2_SQRTPI_BF", "M_2_SQRTPI_F",
        "M_2_SQRTPI_H", "M_E_BF", "M_E_F", "M_E_H", "M_LN10_BF", "M_LN10_F", "M_LN10_H", "M_LN2_BF", "M_LN2_F",
        "M_LN2_H", "M_LOG10E_BF", "M_LOG10E_F", "M_LOG10E_H", "M_LOG2E_BF", "M_LOG2E_F", "M_LOG2E_H",
        "M_PI_2_BF", "M_PI_2_F", "M_PI_2_H", "M_PI_4_BF", "M_PI_4_F", "M_PI_4_H", "M_PI_BF", "M_PI_F", "M_PI_H",
        "M_SQRT1_2_BF", "M_SQRT1_2_F", "M_SQRT1_2_H", "M_SQRT2_BF", "M_SQRT2_F", "M_SQRT2_H", "NAN",
        "SCHAR_MAX", "SCHAR_MIN", "SHRT_MAX", "SHRT_MIN", "UCHAR_MAX", "UINT_MAX", "ULONG_MAX", "USHRT_MAX",
        "__COUNTER__", "__DATE__", "__FILE__", "__LINE__", "__METAL__", "__METAL_VERSION__", "__TIME__", "__cplusplus",
    ]

    /// The input kinds the app knows how to show and the state machine knows how to read.
    static let inputKinds = InputKind.known.map(\.text)
}

// MARK: - States, transitions, layers and inputs

extension LookValidator {
    /// Mistakes the state machine would otherwise skip without a word: names that point nowhere,
    /// dials claimed twice, values a layer can't set, curves and conditions it can't read.
    static func stateProblems(_ look: Look) -> [String] {
        var out: [String] = []
        let dials = Dictionary(look.dials.map { ($0.id, $0) }, uniquingKeysWith: { first, _ in first })
        let inputs = look.inputs ?? []
        let inputByID = Dictionary(inputs.map { ($0.id, $0) }, uniquingKeysWith: { first, _ in first })
        let layers = look.layers ?? []
        let layerByID = Dictionary(layers.map { ($0.id, $0) }, uniquingKeysWith: { first, _ in first })
        let states = look.states ?? []
        let stateLayer = Dictionary(states.map { ($0.id, $0.layer ?? "") }, uniquingKeysWith: { first, _ in first })

        out += duplicates(inputs.map(\.id), "Input id")
        out += duplicates(layers.map(\.id), "Layer id")
        out += duplicates(states.map(\.id), "State id")

        // Inputs
        for input in inputs {
            let name = "Input \"\(input.id)\""
            if case .unknown = input.kind {
                out.append("\(name) has kind \"\(input.kind)\"; use \(inputKinds.joined(separator: ", ")).")
            }
            if input.kind == .choice, input.options?.isEmpty ?? true {
                out.append("\(name) is a choice with no options.")
            }
            if let lo = input.min, let hi = input.max, lo > hi {
                out.append("\(name): min \(format(lo)) is above max \(format(hi)).")
            }
        }

        func onLayer(_ layer: String) -> String { layer.isEmpty ? "has no layer" : "is on layer \"\(layer)\"" }

        // Layers
        var owner: [String: String] = [:]
        for layer in layers {
            let name = "Layer \"\(layer.id)\""
            for dial in layer.dials {
                if dials[dial] == nil {
                    out.append("\(name) owns \"\(dial)\", which isn't a dial.")
                } else if let first = owner[dial], first != layer.id {
                    out.append("Dial \"\(dial)\" is owned by two layers, \"\(first)\" and \"\(layer.id)\"; it can belong to one.")
                } else {
                    owner[dial] = layer.id
                }
            }
            if let initial = layer.initial {
                if stateLayer[initial] == nil {
                    out.append("\(name) starts in \"\(initial)\", which isn't a state.")
                } else if stateLayer[initial] != layer.id {
                    out.append("\(name) starts in \"\(initial)\", but that state \(onLayer(stateLayer[initial] ?? "")).")
                }
            }
            if let blend = layer.blend {
                if let input = inputByID[blend.input] {
                    if input.kind != .number {
                        out.append("\(name) blends on input \"\(blend.input)\", which is a \(input.kind), not a number.")
                    }
                } else {
                    out.append("\(name) blends on input \"\(blend.input)\", which isn't declared in inputs.")
                }
                for stop in blend.stops {
                    guard stop.count == 2, let at = stop[0].number, let state = stop[1].string else {
                        out.append("\(name) has a blend stop \(describe(.array(stop))); use [position, \"state\"].")
                        continue
                    }
                    if stateLayer[state] == nil {
                        out.append("\(name) has a blend stop at \(format(at)) for \"\(state)\", which isn't a state.")
                    } else if stateLayer[state] != layer.id {
                        out.append("\(name) has a blend stop at \(format(at)) for \"\(state)\", but that state \(onLayer(stateLayer[state] ?? "")).")
                    }
                }
            }
        }

        // States
        for state in states {
            let name = "State \"\(state.id)\""
            let layer = state.layer ?? ""
            if !layer.isEmpty && layerByID[layer] == nil {
                out.append("\(name) is on layer \"\(layer)\", which isn't declared in layers.")
                continue
            }
            for (id, value) in state.values.sorted(by: { $0.key < $1.key }) {
                guard let dial = dials[id] else {
                    out.append("\(name) sets \"\(id)\", which isn't a dial.")
                    continue
                }
                let dialLayer = owner[id] ?? ""
                if dialLayer != layer {
                    out.append(dialLayer.isEmpty
                        ? "\(name) \(onLayer(layer)) but sets \"\(id)\", which that layer doesn't own."
                        : "\(name) \(onLayer(layer)) but sets \"\(id)\", which layer \"\(dialLayer)\" owns.")
                }
                if let wrong = typeProblem(value, dial) { out.append("\(name) sets \"\(id)\" to \(describe(value)), \(wrong).") }
            }
        }

        // Transitions
        for transition in look.transitions ?? [] {
            let name = "Transition from \"\(transition.from)\" to \"\(transition.to)\""
            if let layer = transition.layer, layerByID[layer] == nil {
                out.append("\(name) is on layer \"\(layer)\", which isn't declared in layers.")
                continue
            }
            let layer = transition.layer ?? stateLayer[transition.to] ?? ""
            // `from` may be "*" (any state of the layer); `to` must be a real state.
            var ends = [transition.to]
            if transition.from != "*" && transition.from != transition.to { ends.insert(transition.from, at: 0) }
            for end in ends {
                if stateLayer[end] == nil {
                    out.append("\(name): there's no state \"\(end)\".")
                } else if stateLayer[end] != layer {
                    out.append("\(name) \(onLayer(layer)), but state \"\(end)\" \(onLayer(stateLayer[end] ?? "")).")
                }
            }
            if layerByID[layer]?.blend != nil {
                out.append("\(name) is on layer \"\(layer)\", which follows a blend, so it never runs.")
            }
            if let curve = transition.curve, StateMachine.Curve.parse(curve) == nil {
                out.append("\(name) has curve \"\(curve)\"; use linear, easeIn, easeOut, easeInOut, cubic(x1, y1, x2, y2) or spring(bounce).")
            }
            if let duration = transition.duration, duration < 0 {
                out.append("\(name) has a negative duration.")
            }
            if let when = transition.when?.trimmingCharacters(in: .whitespaces), !when.isEmpty {
                out += conditionProblems(when, name, inputByID)
            }
        }
        return out
    }

    static func conditionProblems(_ when: String, _ name: String, _ inputs: [String: InputSpec]) -> [String] {
        guard let condition = StateMachine.Condition(when) else {
            return ["\(name) has when \"\(when)\", which can't be read; use an input id, or a comparison like \"theme == purple\"."]
        }
        guard let input = inputs[condition.input] else {
            return ["\(name) waits on input \"\(condition.input)\", which isn't declared in inputs."]
        }
        guard let op = condition.op, let value = condition.value else { return [] }
        if input.kind == .trigger {
            return ["\(name) compares trigger \"\(input.id)\"; a trigger only fires, so use when \"\(input.id)\"."]
        }
        if input.kind == .choice, op == "==" || op == "!=", let options = input.options, !options.isEmpty,
           let word = value.string, !options.contains(word) {
            return ["\(name) compares \"\(input.id)\" with \"\(word)\", which isn't one of its options (\(options.joined(separator: ", ")))."]
        }
        return []
    }

    /// Why a value can't go in a dial, or nil when it can. Range doesn't count: values are clamped.
    static func typeProblem(_ value: JSONValue, _ dial: DialSpec) -> String? {
        switch dial.type {
        case .number: value.number == nil ? "which should be a number" : nil
        case .bool: value.bool == nil ? "which should be true or false" : nil
        case .color: isColor(value) ? nil : "which isn't a \"#rrggbb\" or \"#rrggbbaa\" colour"
        case .seed: value.string == nil ? "which should be a string" : nil
        case .choice:
            (value.string.map { dial.options?.contains($0) ?? false } ?? false) ? nil
                : "which isn't one of its options (\((dial.options ?? []).joined(separator: ", ")))"
        }
    }

    static func duplicates(_ ids: [String], _ kind: String) -> [String] {
        var counts: [String: Int] = [:]
        for id in ids { counts[id, default: 0] += 1 }
        return counts.sorted { $0.key < $1.key }.filter { $0.value > 1 }
            .map { "\(kind) \"\($0.key)\" is used \($0.value) times; ids must be unique." }
    }
}

// MARK: - The node view

extension LookValidator {
    /// Mistakes in graph.json: dials the look doesn't have, a dial on two nodes, wires to nowhere.
    public static func graphProblems(_ graph: GraphSpec, look: Look) -> [String] {
        var out = duplicates(graph.nodes.map(\.id), "Graph node id")
        let dialIDs = Set(look.dials.map(\.id))
        let nodeIDs = Set(graph.nodes.map(\.id))
        var placed: [String: String] = [:]
        for node in graph.nodes {
            let name = "Graph node \"\(node.id)\""
            for dial in node.dials {
                if !dialIDs.contains(dial) {
                    out.append("\(name) shows \"\(dial)\", which isn't a dial.")
                } else if let first = placed[dial] {
                    if first != node.id {
                        out.append("Dial \"\(dial)\" is on two graph nodes, \"\(first)\" and \"\(node.id)\"; it can be on one.")
                    }
                } else {
                    placed[dial] = node.id
                }
            }
            if let position = node.position, position.count != 2 {
                out.append("\(name) has position \(describe(.array(position.map { .number($0) }))); use [x, y].")
            }
        }
        for wire in graph.wires {
            let missing = [wire.from, wire.to].filter { !nodeIDs.contains($0) }
            for end in Set(missing).sorted() {
                out.append("Graph wire from \"\(wire.from)\" to \"\(wire.to)\": there's no node \"\(end)\".")
            }
        }
        return out
    }
}
