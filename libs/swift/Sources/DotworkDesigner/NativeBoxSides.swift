import Foundation

enum NativeBoxEdge: String, CaseIterable, Sendable {
    case top
    case right
    case bottom
    case left
}

/// Pure padding / margin side model for the inspector box model.
///
/// Reads every shape Paperclip / the inspector can produce — structured maps (`{ x: 12, y: 7 }`,
/// `{ top: 0, left: kt.space1 }`, `all` / `horizontal` / `vertical`), evaluated JSON (numbers,
/// `{ value, unit }` measurements), CSS shorthand (`8px 4px`), token refs — plus explicit side
/// properties (`padding-top` / `paddingTop`) that override the shorthand. Edits rewrite only the
/// touched side, preserving the other sides' expressions, units and tokens, and keep the authored
/// shape (axis map, side map, or shorthand list).
struct NativeBoxSides: Equatable, Sendable {
    enum Shape: Equatable, Sendable {
        /// `{ x, y }` (also `horizontal` / `vertical` / `all`).
        case axisMap
        /// `{ top, right, bottom, left }`.
        case sideMap
        /// CSS shorthand / single value.
        case list
    }

    let property: String
    var shape: Shape
    var base: [NativeBoxEdge: PcExpr]
    var explicitValues: [NativeBoxEdge: PcExpr] = [:]
    var explicitProperties: [NativeBoxEdge: String] = [:]
    /// Live evaluated per-side display (`12`, `12px`) from `styles` / `activeStyles`; never written back.
    var resolved: [NativeBoxEdge: String] = [:]

    init(property: String, shape: Shape = .list, base: [NativeBoxEdge: PcExpr] = [:]) {
        self.property = property
        self.shape = shape
        self.base = base
    }

    // MARK: Reading

    subscript(edge: NativeBoxEdge) -> PcExpr? {
        explicitValues[edge] ?? base[edge]
    }

    /// Human display text for one side (`12px`, `kt.space4`), never JSON; `""` when unset.
    func display(_ edge: NativeBoxEdge) -> String {
        self[edge].map(Self.display) ?? ""
    }

    /// At-rest text: the short resolved scalar when known (tokens resolve to `12px`), else the authored text.
    func restingDisplay(_ edge: NativeBoxEdge) -> String {
        if let live = resolved[edge], !live.isEmpty { return live }
        return display(edge)
    }

    /// Authored side value parse that keeps bare `a.b` as `Expr::Reference` (vs `var(a.b)` -> `Expr::Var`).
    static func parseValue(_ raw: String) -> PcExpr? {
        let s = raw.trimmingCharacters(in: .whitespacesAndNewlines)
        if !s.hasPrefix("var("), let segs = PcExpr.dottedReferenceSegments(s) {
            return .reference(segs)
        }
        return PcExpr.parseInspectorInput(s)
    }

    static func display(_ expr: PcExpr) -> String {
        switch expr {
        case .variable(let segs), .reference(let segs): return segs.joined(separator: ".")
        default: return expr.displayText
        }
    }

    // MARK: Writing

    /// Assignments that set exactly one side, preserving everything else.
    func assignments(setting edge: NativeBoxEdge, to value: PcExpr) -> [NativePcStyleAssignment] {
        if let sideProperty = explicitProperties[edge] {
            return [NativePcStyleAssignment(property: sideProperty, value: value)]
        }
        var copy = self
        copy.base[edge] = value
        return [NativePcStyleAssignment(property: property, value: copy.encodedBase())]
    }

    func encodedBase() -> PcExpr {
        let zero = PcExpr.number(0)
        let t = base[.top], r = base[.right], b = base[.bottom], l = base[.left]
        switch shape {
        case .axisMap where t == b && l == r:
            var entries: [PcExprMapEntry] = []
            if let l { entries.append(PcExprMapEntry("x", l)) }
            if let t { entries.append(PcExprMapEntry("y", t)) }
            return .map(entries)
        case .axisMap, .sideMap:
            return .map(NativeBoxEdge.allCases.compactMap { edge in
                base[edge].map { PcExprMapEntry(edge.rawValue, $0) }
            })
        case .list:
            let v = [t ?? zero, r ?? zero, b ?? zero, l ?? zero]
            if v[0] == v[1] && v[1] == v[2] && v[2] == v[3] { return v[0] }
            if v[0] == v[2] && v[1] == v[3] { return .spaced([v[0], v[1]]) }
            if v[1] == v[3] { return .spaced([v[0], v[1], v[2]]) }
            return .spaced(v)
        }
    }

    // MARK: Parsing

    /// Paperclip map source (`{ x: 12px, y: kt.space2 }`) or CSS shorthand (`8px 4px`).
    static func parse(property: String, source raw: String) -> NativeBoxSides? {
        let s = raw.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !s.isEmpty else { return nil }
        if s.hasPrefix("{"), s.hasSuffix("}") {
            if let json = try? JSONDecoder().decode(PcJSONValue.self, from: Data(s.utf8)) {
                return parse(property: property, json: json)
            }
            let body = String(s.dropFirst().dropLast())
            var entries: [(String, PcExpr)] = []
            for part in split(body, separators: [",", ";", "\n"]) {
                guard let colon = part.firstIndex(of: ":") else { return nil }
                let key = part[..<colon].trimmingCharacters(in: .whitespaces)
                let valueText = part[part.index(after: colon)...].trimmingCharacters(in: .whitespaces)
                guard let value = parseValue(valueText) else { return nil }
                entries.append((key, value))
            }
            return fromMap(property: property, entries: entries)
        }
        let tokens = split(s, separators: [" ", "\t", "\n"])
        guard (1...4).contains(tokens.count) else { return nil }
        let exprs = tokens.compactMap { parseValue($0) }
        guard exprs.count == tokens.count else { return nil }
        return fromList(property: property, exprs)
    }

    /// Evaluated inspector JSON (`{"x":12,"y":7}`, `8`, `{"value":8,"unit":"px"}`, `"8px 4px"`, arrays).
    static func parse(property: String, json: PcJSONValue) -> NativeBoxSides? {
        switch json {
        case .null, .bool:
            return nil
        case .string(let s):
            return parse(property: property, source: s)
        case .number:
            return exprFrom(json).map { fromList(property: property, [$0]) }
        case .array(let items):
            let exprs = items.compactMap(exprFrom)
            guard exprs.count == items.count, (1...4).contains(exprs.count) else { return nil }
            return fromList(property: property, exprs)
        case .object(let object):
            if let single = exprFrom(json) {
                return fromList(property: property, [single])
            }
            var entries: [(String, PcExpr)] = []
            for key in object.keys.sorted() {
                guard let value = object[key], let expr = exprFrom(value) else { continue }
                entries.append((key, expr))
            }
            return fromMap(property: property, entries: entries)
        }
    }

    /// Shorthand / map base + explicit side overrides for `property` on an inspected node.
    static func resolve(property: String, node: PcInspectedNodeSnapshot) -> NativeBoxSides {
        var sides = baseFrom(property: property, node: node) ?? NativeBoxSides(property: property)
        let live = liveFrom(property: property, node: node)
        for edge in NativeBoxEdge.allCases {
            if let text = live?.display(edge), !text.isEmpty {
                sides.resolved[edge] = text
            }
            for key in ["\(property)-\(edge.rawValue)", "\(property)\(edge.rawValue.capitalized)"] {
                if let value = valueExpr(key, node: node) {
                    sides.explicitValues[edge] = value
                    sides.explicitProperties[edge] = key
                    // Explicit side wins for the resolved display too (or drops a stale shorthand value).
                    sides.resolved[edge] = resolvedText(key, node: node)
                    break
                }
            }
        }
        return sides
    }

    /// Evaluated (live) sides only: `styles[property].value`, else `activeStyles[property]`.
    private static func liveFrom(property: String, node: PcInspectedNodeSnapshot) -> NativeBoxSides? {
        if let json = node.styles[property]?.value, json != .null,
           let parsed = parse(property: property, json: json) {
            return parsed
        }
        return node.activeStyles[property].flatMap { parse(property: property, source: $0) }
    }

    private static func resolvedText(_ key: String, node: PcInspectedNodeSnapshot) -> String? {
        if let json = node.styles[key]?.value, let expr = exprFrom(json) {
            return display(expr)
        }
        guard let active = node.activeStyles[key], !active.isEmpty else { return nil }
        return active
    }

    // MARK: Helpers

    private static func baseFrom(property: String, node: PcInspectedNodeSnapshot) -> NativeBoxSides? {
        if let raw = node.propertyStacks[property]?.winningLayer?.rawExpr ?? node.authoredStyles[property],
           let parsed = parse(property: property, source: raw) {
            return parsed
        }
        if let json = node.styles[property]?.value, json != .null,
           let parsed = parse(property: property, json: json) {
            return parsed
        }
        if let active = node.activeStyles[property] {
            return parse(property: property, source: active)
        }
        return nil
    }

    private static func valueExpr(_ key: String, node: PcInspectedNodeSnapshot) -> PcExpr? {
        if let raw = node.propertyStacks[key]?.winningLayer?.rawExpr ?? node.authoredStyles[key],
           let expr = parseValue(raw) {
            return expr
        }
        if let json = node.styles[key]?.value, let expr = exprFrom(json) {
            return expr
        }
        return node.activeStyles[key].flatMap(parseValue)
    }

    static func exprFrom(_ json: PcJSONValue) -> PcExpr? {
        switch json {
        case .number(let n):
            return .number(n)
        case .string(let s):
            return PcExpr.parseInspectorInput(s)
        case .object(let o):
            if case .number(let v)? = o["value"], case .string(let unit)? = o["unit"] {
                return .measurement(value: v, unit: unit)
            }
            return nil
        default:
            return nil
        }
    }

    private static func fromList(property: String, _ v: [PcExpr]) -> NativeBoxSides {
        // CSS 1–4 value expansion: indices into `v` for top, right, bottom, left.
        let order: [Int]
        switch v.count {
        case 1: order = [0, 0, 0, 0]
        case 2: order = [0, 1, 0, 1]
        case 3: order = [0, 1, 2, 1]
        default: order = [0, 1, 2, 3]
        }
        var base: [NativeBoxEdge: PcExpr] = [:]
        for (edge, index) in zip(NativeBoxEdge.allCases, order) {
            base[edge] = v[index]
        }
        return NativeBoxSides(property: property, shape: .list, base: base)
    }

    private static func fromMap(property: String, entries: [(String, PcExpr)]) -> NativeBoxSides? {
        var base: [NativeBoxEdge: PcExpr] = [:]
        var usesSides = false
        var recognized = false
        // Broad keys first so explicit sides win regardless of source order.
        let rank = ["all": 0, "x": 1, "horizontal": 1, "y": 1, "vertical": 1]
        for (key, value) in entries.sorted(by: { (rank[$0.0] ?? 2) < (rank[$1.0] ?? 2) }) {
            switch key {
            case "all":
                NativeBoxEdge.allCases.forEach { base[$0] = value }
            case "x", "horizontal":
                base[.left] = value
                base[.right] = value
            case "y", "vertical":
                base[.top] = value
                base[.bottom] = value
            default:
                guard let edge = NativeBoxEdge(rawValue: key) else { continue }
                base[edge] = value
                usesSides = true
            }
            recognized = true
        }
        guard recognized else { return nil }
        return NativeBoxSides(property: property, shape: usesSides ? .sideMap : .axisMap, base: base)
    }

    /// Split at top level (outside `()` / `{}` / `[]` / quotes), dropping empty parts.
    private static func split(_ s: String, separators: Set<Character>) -> [String] {
        var parts: [String] = []
        var current = ""
        var depth = 0
        var quote: Character?
        for ch in s {
            if let q = quote {
                current.append(ch)
                if ch == q { quote = nil }
                continue
            }
            switch ch {
            case "\"", "'":
                quote = ch
            case "(", "{", "[":
                depth += 1
            case ")", "}", "]":
                depth = max(0, depth - 1)
            default:
                break
            }
            if depth == 0, separators.contains(ch) {
                let trimmed = current.trimmingCharacters(in: .whitespacesAndNewlines)
                if !trimmed.isEmpty { parts.append(trimmed) }
                current = ""
            } else {
                current.append(ch)
            }
        }
        let trimmed = current.trimmingCharacters(in: .whitespacesAndNewlines)
        if !trimmed.isEmpty { parts.append(trimmed) }
        return parts
    }
}
