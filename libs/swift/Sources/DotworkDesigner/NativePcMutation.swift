import Foundation

// MARK: - Path normalization

/// Canonical `.pc` path normalization mirroring `dotwork-server`
/// (`trim_start_matches('/')` then `trim_start_matches("pc/")`).
public enum PcPath {
    public static func normalize(_ raw: String) -> String {
        var s = Substring(raw.trimmingCharacters(in: .whitespacesAndNewlines))
        while s.hasPrefix("/") { s = s.dropFirst() }
        while s.hasPrefix("pc/") { s = s.dropFirst(3) }
        return String(s)
    }

    /// True when both paths are present and refer to the same session `.pc` file.
    public static func same(_ a: String?, _ b: String?) -> Bool {
        guard let a, let b else { return false }
        return normalize(a) == normalize(b)
    }
}

// MARK: - Paperclip `Expr` wire model (`paperclip::ast::Expr`)

/// One argument of a Paperclip `Expr::FunctionCall` (`paperclip::ast::CallArg`).
public struct PcCallArg: Equatable, Sendable, Codable {
    public var name: String?
    public var value: PcExpr

    public init(name: String? = nil, value: PcExpr) {
        self.name = name
        self.value = value
    }
}

/// Ordered `(key, value)` entry of a Paperclip `Expr::Map` / element `args` list.
/// Serialized as a 2-element JSON array (`["key", <expr>]`) exactly like serde tuples.
public struct PcExprMapEntry: Equatable, Sendable {
    public var key: String
    public var value: PcExpr

    public init(_ key: String, _ value: PcExpr) {
        self.key = key
        self.value = value
    }
}

/// Typed mirror of `paperclip::ast::Expr` (`#[serde(tag = "kind", content = "value", rename_all = "camelCase")]`).
public indirect enum PcExpr: Equatable, Sendable {
    case number(Double)
    case measurement(value: Double, unit: String)
    case hexColor(String)
    case bool(Bool)
    case str(String)
    case keyword(String)
    /// Bare dotted reference (`kt.inkPrimary`) — `Expr::Reference(RefPath)`.
    case reference([String])
    /// Token/prop reference (`var(kt.inkPrimary)`) — `Expr::Var(RefPath)`.
    case variable([String])
    case functionCall(name: String, args: [PcCallArg])
    case list([PcExpr])
    case map([PcExprMapEntry])
    case spaced([PcExpr])
    case comma([PcExpr])
    case raw(String)
    case range(min: PcExpr, max: PcExpr)

    /// Wire discriminator (`kind`).
    public var kind: String {
        switch self {
        case .number: return "number"
        case .measurement: return "measurement"
        case .hexColor: return "hexColor"
        case .bool: return "bool"
        case .str: return "str"
        case .keyword: return "keyword"
        case .reference: return "reference"
        case .variable: return "var"
        case .functionCall: return "functionCall"
        case .list: return "list"
        case .map: return "map"
        case .spaced: return "spaced"
        case .comma: return "comma"
        case .raw: return "raw"
        case .range: return "range"
        }
    }

    /// Paperclip source rendering (mirrors `paperclip::serialize::format_expr`) used for optimistic UI.
    public var displayText: String {
        switch self {
        case .number(let n): return PcExpr.formatNumber(n)
        case .measurement(let v, let u): return "\(PcExpr.formatNumber(v))\(u)"
        case .hexColor(let h): return h
        case .bool(let b): return b ? "true" : "false"
        case .str(let s): return s
        case .keyword(let k): return k
        case .reference(let segs): return segs.joined(separator: ".")
        case .variable(let segs): return "var(\(segs.joined(separator: ".")))"
        case .functionCall(let name, let args):
            let inner = args.map { arg in
                arg.name.map { "\($0): \(arg.value.displayText)" } ?? arg.value.displayText
            }
            return "\(name)(\(inner.joined(separator: ", ")))"
        case .list(let items): return "[\(items.map(\.displayText).joined(separator: ", "))]"
        case .map(let entries):
            return "{ \(entries.map { "\($0.key): \($0.value.displayText)" }.joined(separator: ", ")) }"
        case .spaced(let items): return items.map(\.displayText).joined(separator: " ")
        case .comma(let items): return items.map(\.displayText).joined(separator: ", ")
        case .raw(let s): return s
        case .range(let lo, let hi): return "\(lo.displayText)..\(hi.displayText)"
        }
    }

    static func formatNumber(_ n: Double) -> String {
        if n.isFinite, n == n.rounded(), abs(n) < 1e15 {
            return String(Int64(n))
        }
        return String(n)
    }
}

extension PcExpr: Codable {
    private enum CodingKeys: String, CodingKey { case kind, value }
    private struct MeasurementPayload: Codable { var value: Double; var unit: String }
    private struct RefPathPayload: Codable { var segments: [String] }
    private struct FunctionCallPayload: Codable { var name: String; var args: [PcCallArg] }
    private struct RangePayload: Codable { var min: PcExpr; var max: PcExpr }

    public func encode(to encoder: Encoder) throws {
        var c = encoder.container(keyedBy: CodingKeys.self)
        try c.encode(kind, forKey: .kind)
        switch self {
        case .number(let n):
            guard n.isFinite else {
                throw EncodingError.invalidValue(n, .init(codingPath: c.codingPath, debugDescription: "Paperclip numbers must be finite"))
            }
            try c.encode(n, forKey: .value)
        case .measurement(let v, let u):
            guard v.isFinite else {
                throw EncodingError.invalidValue(v, .init(codingPath: c.codingPath, debugDescription: "Paperclip measurements must be finite"))
            }
            try c.encode(MeasurementPayload(value: v, unit: u), forKey: .value)
        case .hexColor(let s), .str(let s), .keyword(let s), .raw(let s):
            try c.encode(s, forKey: .value)
        case .bool(let b):
            try c.encode(b, forKey: .value)
        case .reference(let segs), .variable(let segs):
            try c.encode(RefPathPayload(segments: segs), forKey: .value)
        case .functionCall(let name, let args):
            try c.encode(FunctionCallPayload(name: name, args: args), forKey: .value)
        case .list(let items), .spaced(let items), .comma(let items):
            try c.encode(items, forKey: .value)
        case .map(let entries):
            var arr = c.nestedUnkeyedContainer(forKey: .value)
            try PcWireTuples.encode(entries, into: &arr)
        case .range(let lo, let hi):
            try c.encode(RangePayload(min: lo, max: hi), forKey: .value)
        }
    }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        let kind = try c.decode(String.self, forKey: .kind)
        switch kind {
        case "number": self = .number(try c.decode(Double.self, forKey: .value))
        case "measurement":
            let m = try c.decode(MeasurementPayload.self, forKey: .value)
            self = .measurement(value: m.value, unit: m.unit)
        case "hexColor": self = .hexColor(try c.decode(String.self, forKey: .value))
        case "bool": self = .bool(try c.decode(Bool.self, forKey: .value))
        case "str", "string": self = .str(try c.decode(String.self, forKey: .value))
        case "keyword": self = .keyword(try c.decode(String.self, forKey: .value))
        case "raw": self = .raw(try c.decode(String.self, forKey: .value))
        case "reference": self = .reference(try c.decode(RefPathPayload.self, forKey: .value).segments)
        case "var": self = .variable(try c.decode(RefPathPayload.self, forKey: .value).segments)
        case "functionCall":
            let f = try c.decode(FunctionCallPayload.self, forKey: .value)
            self = .functionCall(name: f.name, args: f.args)
        case "list": self = .list(try c.decode([PcExpr].self, forKey: .value))
        case "spaced": self = .spaced(try c.decode([PcExpr].self, forKey: .value))
        case "comma": self = .comma(try c.decode([PcExpr].self, forKey: .value))
        case "map":
            var arr = try c.nestedUnkeyedContainer(forKey: .value)
            self = .map(try PcWireTuples.decode(from: &arr))
        case "range":
            let r = try c.decode(RangePayload.self, forKey: .value)
            self = .range(min: r.min, max: r.max)
        default:
            throw DecodingError.dataCorruptedError(forKey: .kind, in: c, debugDescription: "Unknown Paperclip Expr kind \"\(kind)\"")
        }
    }
}

/// serde `Vec<(String, Expr)>` <-> `[["key", <expr>], ...]` helpers.
enum PcWireTuples {
    static func encode(_ entries: [PcExprMapEntry], into arr: inout UnkeyedEncodingContainer) throws {
        for entry in entries {
            var pair = arr.nestedUnkeyedContainer()
            try pair.encode(entry.key)
            try pair.encode(entry.value)
        }
    }

    static func decode(from arr: inout UnkeyedDecodingContainer) throws -> [PcExprMapEntry] {
        var out: [PcExprMapEntry] = []
        while !arr.isAtEnd {
            var pair = try arr.nestedUnkeyedContainer()
            let key = try pair.decode(String.self)
            let value = try pair.decode(PcExpr.self)
            out.append(PcExprMapEntry(key, value))
        }
        return out
    }
}

// MARK: - Inspector input -> Expr

extension PcExpr {
    private static let measurementUnits: Set<String> = ["px", "rem", "em", "%", "vw", "vh", "deg", "rad", "turn", "s", "ms"]

    /// Convert raw Inspector text into a canonical Paperclip `Expr` (Web Studio `parseRawToPcExpr` /
    /// `toPcExpr` parity). Returns `nil` for empty input (callers treat empty as "reset").
    ///
    /// `var(a.b)` / `a.b` -> `var`, `#hex` -> `hexColor`, `true|false` -> `bool`, `12` -> `number`,
    /// `12px` -> `measurement`, bare CSS identifiers -> `keyword`, everything else -> quoted `str`.
    public static func parseInspectorInput(_ raw: String) -> PcExpr? {
        let s = raw.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !s.isEmpty else { return nil }
        if let segs = varCallSegments(s) { return .variable(segs) }
        if isHexColor(s) { return .hexColor(s.lowercased()) }
        if s == "true" { return .bool(true) }
        if s == "false" { return .bool(false) }
        if let n = plainNumber(Substring(s)) { return .number(n) }
        if let m = measurement(s) { return .measurement(value: m.value, unit: m.unit) }
        if let segs = dottedReferenceSegments(s) { return .variable(segs) }
        if isCssIdentifier(s) { return .keyword(s) }
        return .str(s)
    }

    /// Token reference (`kt.ink` or `var(kt.ink)`) -> `Expr::Var`. `nil` when malformed.
    public static func tokenReference(_ raw: String) -> PcExpr? {
        let s = raw.trimmingCharacters(in: .whitespacesAndNewlines)
        if let segs = varCallSegments(s) { return .variable(segs) }
        let segs = s.split(separator: ".", omittingEmptySubsequences: false).map(String.init)
        guard !segs.isEmpty, segs.allSatisfy({ isRefSegment($0) }) else { return nil }
        return .variable(segs)
    }

    /// Plain length helper (`.measurement(v, "px")`).
    public static func px(_ value: Double) -> PcExpr { .measurement(value: value, unit: "px") }

    private static func isHexDigit(_ c: Character) -> Bool { c.isHexDigit }
    private static func isAsciiLetter(_ c: Character) -> Bool { c.isASCII && c.isLetter }
    private static func isAsciiDigit(_ c: Character) -> Bool { c.isASCII && c.isNumber }

    static func isHexColor(_ s: String) -> Bool {
        guard s.first == "#" else { return false }
        let body = s.dropFirst()
        return [3, 4, 6, 8].contains(body.count) && body.allSatisfy { $0.isHexDigit }
    }

    /// `^-?\d+(\.\d+)?$`
    static func plainNumber(_ s: Substring) -> Double? {
        var rest = s
        if rest.first == "-" { rest = rest.dropFirst() }
        guard let dot = rest.firstIndex(of: ".") else {
            guard !rest.isEmpty, rest.allSatisfy(isAsciiDigit) else { return nil }
            return Double(s)
        }
        let intPart = rest[rest.startIndex..<dot]
        let fracPart = rest[rest.index(after: dot)...]
        guard !intPart.isEmpty, !fracPart.isEmpty,
              intPart.allSatisfy(isAsciiDigit), fracPart.allSatisfy(isAsciiDigit) else { return nil }
        return Double(s)
    }

    /// `^(-?\d+(?:\.\d+)?)\s*(px|rem|em|%|vw|vh|deg|rad|turn|s|ms)$` (case-insensitive unit).
    static func measurement(_ s: String) -> (value: Double, unit: String)? {
        guard let unitStart = s.firstIndex(where: { !(isAsciiDigit($0) || $0 == "." || $0 == "-") }) else { return nil }
        let numberPart = s[s.startIndex..<unitStart]
        let unit = s[unitStart...].trimmingCharacters(in: .whitespaces).lowercased()
        guard measurementUnits.contains(unit), let n = plainNumber(numberPart) else { return nil }
        return (n, unit)
    }

    /// `var(a.b-c)` (Web `VAR_RE = /^var\(\s*([a-zA-Z0-9_.-]+)\s*\)$/`).
    static func varCallSegments(_ s: String) -> [String]? {
        guard s.hasPrefix("var("), s.hasSuffix(")") else { return nil }
        let inner = s.dropFirst(4).dropLast().trimmingCharacters(in: .whitespaces)
        guard !inner.isEmpty,
              inner.allSatisfy({ isAsciiLetter($0) || isAsciiDigit($0) || $0 == "_" || $0 == "." || $0 == "-" }) else { return nil }
        let segs = inner.split(separator: ".").map(String.init)
        return segs.isEmpty ? nil : segs
    }

    /// `^[a-zA-Z_][a-zA-Z0-9_]*(\.[a-zA-Z_][a-zA-Z0-9_]*)+$`
    static func dottedReferenceSegments(_ s: String) -> [String]? {
        let segs = s.split(separator: ".", omittingEmptySubsequences: false).map(String.init)
        guard segs.count >= 2, segs.allSatisfy({ isIdentifier($0) }) else { return nil }
        return segs
    }

    static func isIdentifier(_ s: String) -> Bool {
        guard let first = s.first, isAsciiLetter(first) || first == "_" else { return false }
        return s.allSatisfy { isAsciiLetter($0) || isAsciiDigit($0) || $0 == "_" }
    }

    static func isRefSegment(_ s: String) -> Bool {
        guard let first = s.first, isAsciiLetter(first) || first == "_" || first == "$" else { return false }
        return s.allSatisfy { isAsciiLetter($0) || isAsciiDigit($0) || $0 == "_" || $0 == "-" || $0 == "$" }
    }

    /// Bare CSS keyword (`flex`, `space-between`, `-webkit-box`, `Inter`).
    static func isCssIdentifier(_ s: String) -> Bool {
        var body = Substring(s)
        if body.first == "-" { body = body.dropFirst() }
        guard let first = body.first, isAsciiLetter(first) || first == "_" else { return false }
        return body.allSatisfy { isAsciiLetter($0) || isAsciiDigit($0) || $0 == "_" || $0 == "-" }
    }
}

// MARK: - Mutation op wire model (`paperclip::mutate::MutationOp`)

/// `paperclip::mutate::MovePosition`.
public enum PcMovePosition: String, Codable, Equatable, Sendable {
    case before
    case inside
    case after
}

/// Inserted `paperclip::ast::ElementNode` payload (styles are applied as follow-up
/// `setElementStyleDecl` ops in the same transaction, matching Web Studio's HTML host).
public struct PcElementNodeSpec: Equatable, Sendable {
    public var id: String
    public var namespace: String?
    public var tag: String
    public var name: String?
    public var args: [PcExprMapEntry]
    public var children: [PcChildNodeSpec]

    public init(
        id: String,
        namespace: String? = nil,
        tag: String,
        name: String? = nil,
        args: [PcExprMapEntry] = [],
        children: [PcChildNodeSpec] = []
    ) {
        self.id = id
        self.namespace = namespace
        self.tag = tag
        self.name = name
        self.args = args
        self.children = children
    }
}

/// Inserted `paperclip::ast::ChildNode` (`#[serde(tag = "kind")]`).
public indirect enum PcChildNodeSpec: Equatable, Sendable {
    case element(PcElementNodeSpec)
    case text(id: String, name: String?, value: PcExpr)
}

private enum PcElementWireKeys: String, CodingKey {
    case kind, id, namespace, tag, name, args, styles, overrides, children, value
}

private func encodeElementFields(_ el: PcElementNodeSpec, into c: inout KeyedEncodingContainer<PcElementWireKeys>) throws {
    try c.encode(el.id, forKey: .id)
    try c.encodeIfPresent(el.namespace, forKey: .namespace)
    try c.encode(el.tag, forKey: .tag)
    try c.encodeIfPresent(el.name, forKey: .name)
    var args = c.nestedUnkeyedContainer(forKey: .args)
    try PcWireTuples.encode(el.args, into: &args)
    _ = c.nestedUnkeyedContainer(forKey: .styles)
    _ = c.nestedUnkeyedContainer(forKey: .overrides)
    try c.encode(el.children, forKey: .children)
}

private func decodeElementFields(from c: KeyedDecodingContainer<PcElementWireKeys>) throws -> PcElementNodeSpec {
    var args: [PcExprMapEntry] = []
    if c.contains(.args), (try? c.decodeNil(forKey: .args)) == false {
        var arr = try c.nestedUnkeyedContainer(forKey: .args)
        args = try PcWireTuples.decode(from: &arr)
    }
    return PcElementNodeSpec(
        id: try c.decodeIfPresent(String.self, forKey: .id) ?? "",
        namespace: try c.decodeIfPresent(String.self, forKey: .namespace),
        tag: try c.decode(String.self, forKey: .tag),
        name: try c.decodeIfPresent(String.self, forKey: .name),
        args: args,
        children: try c.decodeIfPresent([PcChildNodeSpec].self, forKey: .children) ?? []
    )
}

extension PcElementNodeSpec: Codable {
    public func encode(to encoder: Encoder) throws {
        var c = encoder.container(keyedBy: PcElementWireKeys.self)
        try encodeElementFields(self, into: &c)
    }

    public init(from decoder: Decoder) throws {
        self = try decodeElementFields(from: try decoder.container(keyedBy: PcElementWireKeys.self))
    }
}

extension PcChildNodeSpec: Codable {
    public func encode(to encoder: Encoder) throws {
        var c = encoder.container(keyedBy: PcElementWireKeys.self)
        switch self {
        case .element(let el):
            try c.encode("element", forKey: .kind)
            try encodeElementFields(el, into: &c)
        case .text(let id, let name, let value):
            try c.encode("text", forKey: .kind)
            try c.encode(id, forKey: .id)
            try c.encodeIfPresent(name, forKey: .name)
            try c.encode(value, forKey: .value)
        }
    }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: PcElementWireKeys.self)
        let kind = try c.decode(String.self, forKey: .kind)
        switch kind {
        case "element": self = .element(try decodeElementFields(from: c))
        case "text":
            self = .text(
                id: try c.decode(String.self, forKey: .id),
                name: try c.decodeIfPresent(String.self, forKey: .name),
                value: try c.decode(PcExpr.self, forKey: .value)
            )
        default:
            throw DecodingError.dataCorruptedError(forKey: .kind, in: c, debugDescription: "Unsupported ChildNode kind \"\(kind)\"")
        }
    }
}

/// Typed subset of `paperclip::mutate::MutationOp` (`#[serde(tag = "op", rename_all = "camelCase")]`)
/// used by native authoring. Field names use the server-accepted camelCase serde aliases and omit
/// empty optional collections exactly like Web Studio's `PcMutationOp` payloads.
public enum PcMutationOp: Equatable, Sendable {
    case setElementStyleDecl(elementId: String, variantCombo: [String], property: String, value: PcExpr)
    case removeElementStyleDecl(elementId: String, variantCombo: [String], property: String)
    case setOverrideStyleDecl(instanceId: String, path: [String], variantCombo: [String], property: String, value: PcExpr)
    case removeOverrideStyleDecl(instanceId: String, path: [String], variantCombo: [String], property: String)
    case setSlotStyleDecl(slotId: String, variantCombo: [String], property: String, value: PcExpr)
    case removeSlotStyleDecl(slotId: String, variantCombo: [String], property: String)
    case setElementArg(elementId: String, arg: String, path: [String], value: PcExpr)
    case removeElementArg(elementId: String, arg: String, path: [String])
    case setTextValue(textId: String, value: PcExpr)
    case insertChildElement(parentId: String, index: Int?, element: PcElementNodeSpec)
    case removeChildElement(parentId: String, childId: String)
    case moveNode(nodeId: String, targetId: String, position: PcMovePosition)
    case renameNode(nodeId: String, name: String)
    case deleteNode(nodeId: String)
    case duplicateNode(nodeId: String)
    case setOverrideVariants(instanceId: String, path: [String], variants: [String])
    case addVariant(component: String, name: String, states: [String])
    case removeVariant(component: String, name: String)
    case ensureImport(path: String, namespace: String)
    case setFrameBounds(targetId: String, x: Double, y: Double, width: Double, height: Double)

    public var opName: String {
        switch self {
        case .setElementStyleDecl: return "setElementStyleDecl"
        case .removeElementStyleDecl: return "removeElementStyleDecl"
        case .setOverrideStyleDecl: return "setOverrideStyleDecl"
        case .removeOverrideStyleDecl: return "removeOverrideStyleDecl"
        case .setSlotStyleDecl: return "setSlotStyleDecl"
        case .removeSlotStyleDecl: return "removeSlotStyleDecl"
        case .setElementArg: return "setElementArg"
        case .removeElementArg: return "removeElementArg"
        case .setTextValue: return "setTextValue"
        case .insertChildElement: return "insertChildElement"
        case .removeChildElement: return "removeChildElement"
        case .moveNode: return "moveNode"
        case .renameNode: return "renameNode"
        case .deleteNode: return "deleteNode"
        case .duplicateNode: return "duplicateNode"
        case .setOverrideVariants: return "setOverrideVariants"
        case .addVariant: return "addVariant"
        case .removeVariant: return "removeVariant"
        case .ensureImport: return "ensureImport"
        case .setFrameBounds: return "setFrameBounds"
        }
    }
}

extension PcMutationOp: Codable {
    private enum K: String, CodingKey {
        case op, elementId, variantCombo, property, value, instanceId, path, slotId, arg, textId
        case parentId, index, element, childId, nodeId, targetId, position, name, variants
        case component, states, namespace, x, y, width, height
    }

    public func encode(to encoder: Encoder) throws {
        var c = encoder.container(keyedBy: K.self)
        try c.encode(opName, forKey: .op)
        switch self {
        case .setElementStyleDecl(let elementId, let combo, let property, let value):
            try c.encode(elementId, forKey: .elementId)
            if !combo.isEmpty { try c.encode(combo, forKey: .variantCombo) }
            try c.encode(property, forKey: .property)
            try c.encode(value, forKey: .value)
        case .removeElementStyleDecl(let elementId, let combo, let property):
            try c.encode(elementId, forKey: .elementId)
            if !combo.isEmpty { try c.encode(combo, forKey: .variantCombo) }
            try c.encode(property, forKey: .property)
        case .setOverrideStyleDecl(let instanceId, let path, let combo, let property, let value):
            try c.encode(instanceId, forKey: .instanceId)
            try c.encode(path, forKey: .path)
            if !combo.isEmpty { try c.encode(combo, forKey: .variantCombo) }
            try c.encode(property, forKey: .property)
            try c.encode(value, forKey: .value)
        case .removeOverrideStyleDecl(let instanceId, let path, let combo, let property):
            try c.encode(instanceId, forKey: .instanceId)
            try c.encode(path, forKey: .path)
            if !combo.isEmpty { try c.encode(combo, forKey: .variantCombo) }
            try c.encode(property, forKey: .property)
        case .setSlotStyleDecl(let slotId, let combo, let property, let value):
            try c.encode(slotId, forKey: .slotId)
            if !combo.isEmpty { try c.encode(combo, forKey: .variantCombo) }
            try c.encode(property, forKey: .property)
            try c.encode(value, forKey: .value)
        case .removeSlotStyleDecl(let slotId, let combo, let property):
            try c.encode(slotId, forKey: .slotId)
            if !combo.isEmpty { try c.encode(combo, forKey: .variantCombo) }
            try c.encode(property, forKey: .property)
        case .setElementArg(let elementId, let arg, let path, let value):
            try c.encode(elementId, forKey: .elementId)
            try c.encode(arg, forKey: .arg)
            if !path.isEmpty { try c.encode(path, forKey: .path) }
            try c.encode(value, forKey: .value)
        case .removeElementArg(let elementId, let arg, let path):
            try c.encode(elementId, forKey: .elementId)
            try c.encode(arg, forKey: .arg)
            if !path.isEmpty { try c.encode(path, forKey: .path) }
        case .setTextValue(let textId, let value):
            try c.encode(textId, forKey: .textId)
            try c.encode(value, forKey: .value)
        case .insertChildElement(let parentId, let index, let element):
            try c.encode(parentId, forKey: .parentId)
            try c.encodeIfPresent(index, forKey: .index)
            try c.encode(element, forKey: .element)
        case .removeChildElement(let parentId, let childId):
            try c.encode(parentId, forKey: .parentId)
            try c.encode(childId, forKey: .childId)
        case .moveNode(let nodeId, let targetId, let position):
            try c.encode(nodeId, forKey: .nodeId)
            try c.encode(targetId, forKey: .targetId)
            try c.encode(position, forKey: .position)
        case .renameNode(let nodeId, let name):
            try c.encode(nodeId, forKey: .nodeId)
            try c.encode(name, forKey: .name)
        case .deleteNode(let nodeId), .duplicateNode(let nodeId):
            try c.encode(nodeId, forKey: .nodeId)
        case .setOverrideVariants(let instanceId, let path, let variants):
            try c.encode(instanceId, forKey: .instanceId)
            try c.encode(path, forKey: .path)
            try c.encode(variants, forKey: .variants)
        case .addVariant(let component, let name, let states):
            try c.encode(component, forKey: .component)
            try c.encode(name, forKey: .name)
            if !states.isEmpty { try c.encode(states, forKey: .states) }
        case .removeVariant(let component, let name):
            try c.encode(component, forKey: .component)
            try c.encode(name, forKey: .name)
        case .ensureImport(let path, let namespace):
            try c.encode(path, forKey: .path)
            try c.encode(namespace, forKey: .namespace)
        case .setFrameBounds(let targetId, let x, let y, let width, let height):
            try c.encode(targetId, forKey: .targetId)
            try c.encode(x, forKey: .x)
            try c.encode(y, forKey: .y)
            try c.encode(width, forKey: .width)
            try c.encode(height, forKey: .height)
        }
    }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: K.self)
        let op = try c.decode(String.self, forKey: .op)
        func combo() throws -> [String] { try c.decodeIfPresent([String].self, forKey: .variantCombo) ?? [] }
        func path() throws -> [String] { try c.decodeIfPresent([String].self, forKey: .path) ?? [] }
        switch op {
        case "setElementStyleDecl":
            self = .setElementStyleDecl(
                elementId: try c.decode(String.self, forKey: .elementId), variantCombo: try combo(),
                property: try c.decode(String.self, forKey: .property), value: try c.decode(PcExpr.self, forKey: .value))
        case "removeElementStyleDecl":
            self = .removeElementStyleDecl(
                elementId: try c.decode(String.self, forKey: .elementId), variantCombo: try combo(),
                property: try c.decode(String.self, forKey: .property))
        case "setOverrideStyleDecl":
            self = .setOverrideStyleDecl(
                instanceId: try c.decode(String.self, forKey: .instanceId), path: try path(), variantCombo: try combo(),
                property: try c.decode(String.self, forKey: .property), value: try c.decode(PcExpr.self, forKey: .value))
        case "removeOverrideStyleDecl":
            self = .removeOverrideStyleDecl(
                instanceId: try c.decode(String.self, forKey: .instanceId), path: try path(), variantCombo: try combo(),
                property: try c.decode(String.self, forKey: .property))
        case "setSlotStyleDecl":
            self = .setSlotStyleDecl(
                slotId: try c.decode(String.self, forKey: .slotId), variantCombo: try combo(),
                property: try c.decode(String.self, forKey: .property), value: try c.decode(PcExpr.self, forKey: .value))
        case "removeSlotStyleDecl":
            self = .removeSlotStyleDecl(
                slotId: try c.decode(String.self, forKey: .slotId), variantCombo: try combo(),
                property: try c.decode(String.self, forKey: .property))
        case "setElementArg":
            self = .setElementArg(
                elementId: try c.decode(String.self, forKey: .elementId), arg: try c.decode(String.self, forKey: .arg),
                path: try path(), value: try c.decode(PcExpr.self, forKey: .value))
        case "removeElementArg":
            self = .removeElementArg(
                elementId: try c.decode(String.self, forKey: .elementId), arg: try c.decode(String.self, forKey: .arg),
                path: try path())
        case "setTextValue":
            self = .setTextValue(textId: try c.decode(String.self, forKey: .textId), value: try c.decode(PcExpr.self, forKey: .value))
        case "insertChildElement":
            self = .insertChildElement(
                parentId: try c.decode(String.self, forKey: .parentId), index: try c.decodeIfPresent(Int.self, forKey: .index),
                element: try c.decode(PcElementNodeSpec.self, forKey: .element))
        case "removeChildElement":
            self = .removeChildElement(parentId: try c.decode(String.self, forKey: .parentId), childId: try c.decode(String.self, forKey: .childId))
        case "moveNode":
            self = .moveNode(
                nodeId: try c.decode(String.self, forKey: .nodeId), targetId: try c.decode(String.self, forKey: .targetId),
                position: try c.decode(PcMovePosition.self, forKey: .position))
        case "renameNode":
            self = .renameNode(nodeId: try c.decode(String.self, forKey: .nodeId), name: try c.decode(String.self, forKey: .name))
        case "deleteNode":
            self = .deleteNode(nodeId: try c.decode(String.self, forKey: .nodeId))
        case "duplicateNode":
            self = .duplicateNode(nodeId: try c.decode(String.self, forKey: .nodeId))
        case "setOverrideVariants":
            self = .setOverrideVariants(
                instanceId: try c.decode(String.self, forKey: .instanceId), path: try path(),
                variants: try c.decodeIfPresent([String].self, forKey: .variants) ?? [])
        case "addVariant":
            self = .addVariant(
                component: try c.decode(String.self, forKey: .component), name: try c.decode(String.self, forKey: .name),
                states: try c.decodeIfPresent([String].self, forKey: .states) ?? [])
        case "removeVariant":
            self = .removeVariant(component: try c.decode(String.self, forKey: .component), name: try c.decode(String.self, forKey: .name))
        case "ensureImport":
            self = .ensureImport(path: try c.decode(String.self, forKey: .path), namespace: try c.decode(String.self, forKey: .namespace))
        case "setFrameBounds":
            self = .setFrameBounds(
                targetId: try c.decode(String.self, forKey: .targetId),
                x: try c.decode(Double.self, forKey: .x), y: try c.decode(Double.self, forKey: .y),
                width: try c.decode(Double.self, forKey: .width), height: try c.decode(Double.self, forKey: .height))
        default:
            throw DecodingError.dataCorruptedError(forKey: .op, in: c, debugDescription: "Unsupported pc.mutate op \"\(op)\"")
        }
    }
}

/// `pc.mutate` command params (`{ path, ops, label? }`) — one atomic, invertible server transaction.
public struct NativePcMutationRequest: Equatable, Sendable, Codable {
    public var path: String
    public var ops: [PcMutationOp]
    public var label: String?

    public init(path: String, ops: [PcMutationOp], label: String? = nil) {
        self.path = path
        self.ops = ops
        self.label = label
    }
}

// MARK: - Layer tree helpers

extension PcLayerTreeSnapshot {
    private func walk(_ visit: (PcLayerNodeSnapshot, PcLayerNodeSnapshot?) -> Bool) {
        func go(_ node: PcLayerNodeSnapshot, _ parent: PcLayerNodeSnapshot?) -> Bool {
            if !visit(node, parent) { return false }
            for child in node.children where !go(child, node) { return false }
            return true
        }
        for root in nodes where !go(root, nil) { return }
    }

    public func node(virtId: String) -> PcLayerNodeSnapshot? {
        var found: PcLayerNodeSnapshot?
        walk { node, _ in
            if node.virtId == virtId { found = node; return false }
            return true
        }
        return found
    }

    /// Direct parent row of `virtId` (`nil` for root rows or unknown ids).
    public func parent(ofVirtId virtId: String) -> PcLayerNodeSnapshot? {
        var found: PcLayerNodeSnapshot?
        walk { node, parent in
            if node.virtId == virtId { found = parent; return false }
            return true
        }
        return found
    }

    public func firstNode(where predicate: (PcLayerNodeSnapshot) -> Bool) -> PcLayerNodeSnapshot? {
        var found: PcLayerNodeSnapshot?
        walk { node, _ in
            if predicate(node) { found = node; return false }
            return true
        }
        return found
    }

    public var allVirtIds: [String] {
        var out: [String] = []
        walk { node, _ in out.append(node.virtId); return true }
        return out
    }

    /// True when `ancestorVirtId` is a strict ancestor of `descendantVirtId`.
    public func isAncestor(_ ancestorVirtId: String, of descendantVirtId: String) -> Bool {
        guard let ancestor = node(virtId: ancestorVirtId) else { return false }
        func contains(_ n: PcLayerNodeSnapshot) -> Bool {
            n.children.contains { $0.virtId == descendantVirtId || contains($0) }
        }
        return contains(ancestor)
    }
}

// MARK: - Target primitives

/// Default `box` / `text` element tags per Paperclip target (Web Studio HTML host uses `div` / `p`).
public enum NativePcTargetPrimitives {
    public static func boxTag(forTarget target: String) -> String? {
        switch normalizedTarget(target) {
        case "html": return "div"
        case "swiftui": return "VStack"
        case "compose": return "Box"
        default: return nil
        }
    }

    public static func textTag(forTarget target: String) -> String? {
        switch normalizedTarget(target) {
        case "html": return "p"
        case "swiftui", "compose": return "Text"
        default: return nil
        }
    }

    static func normalizedTarget(_ target: String) -> String {
        let t = target.trimmingCharacters(in: .whitespaces).lowercased()
        return (t.isEmpty || t == "any") ? "html" : t
    }
}

// MARK: - Authoring intents, errors & plans

public struct NativePcStyleAssignment: Equatable, Sendable {
    public var property: String
    public var value: PcExpr

    public init(property: String, value: PcExpr) {
        self.property = property
        self.value = value
    }
}

public enum NativePcInsertKind: Equatable, Sendable {
    case box
    case text(String)
    /// Component instance (`"Card"` or namespaced `"ui.Card"`); `importPath` adds an idempotent `ensureImport`.
    case component(name: String, importPath: String?)
}

public enum NativePcInsertPlacement: Equatable, Sendable {
    case inside(virtId: String)
    case before(virtId: String)
    case after(virtId: String)
}

/// Every native Paperclip authoring action. Each intent compiles to exactly one `pc.mutate` transaction.
public enum NativePcAuthoringIntent: Equatable, Sendable {
    case setStyles([NativePcStyleAssignment])
    case resetStyles([String])
    case bindToken(property: String, tokenRef: String)
    case setText(String)
    case setModes([String])
    case insert(kind: NativePcInsertKind, placement: NativePcInsertPlacement?, initialStyles: [NativePcStyleAssignment])
    case duplicate
    case delete
    case wrap
    case unwrap
    case move(virtId: String?, targetVirtId: String, position: PcMovePosition)
    case rename(String)
    /// Width + height in one transaction (`px` on HTML, unitless points on SwiftUI/Compose).
    case resize(virtId: String?, width: Double, height: Double)
    /// Text edit on a specific layer (canvas inline edit); `setText` targets the primary selection.
    case setTextOn(virtId: String, text: String)

    public var actionName: String {
        switch self {
        case .setStyles: return "setStyle"
        case .resetStyles: return "resetStyle"
        case .bindToken: return "bindToken"
        case .setText: return "setText"
        case .setModes: return "setModes"
        case .insert: return "insert"
        case .duplicate: return "duplicate"
        case .delete: return "delete"
        case .wrap: return "wrap"
        case .unwrap: return "unwrap"
        case .move: return "move"
        case .rename: return "rename"
        case .resize: return "resize"
        case .setTextOn: return "setText"
        }
    }
}

/// Predictable, typed authoring refusal / failure feedback.
public enum NativePcAuthoringError: Error, Equatable, Sendable, LocalizedError {
    case notConnected
    case unsupportedSurface
    case noActiveEntry
    case noSelection
    case syncInProgress
    case staleTarget(virtId: String)
    case readOnlyTarget(virtId: String)
    case wrongFile(expected: String, actual: String)
    case missingSourceId(virtId: String)
    case unsupportedNodeKind(kind: String, action: String)
    case invalidSelection(String)
    case invalidValue(String)
    case nothingToReset(property: String)
    case noParent(virtId: String)
    case noTextNode(virtId: String)
    case unsupportedTarget(String)
    case serverRejected(String)

    public var code: String {
        switch self {
        case .notConnected: return "notConnected"
        case .unsupportedSurface: return "unsupportedSurface"
        case .noActiveEntry: return "noActiveEntry"
        case .noSelection: return "noSelection"
        case .syncInProgress: return "syncInProgress"
        case .staleTarget: return "staleTarget"
        case .readOnlyTarget: return "readOnlyTarget"
        case .wrongFile: return "wrongFile"
        case .missingSourceId: return "missingSourceId"
        case .unsupportedNodeKind: return "unsupportedNodeKind"
        case .invalidSelection: return "invalidSelection"
        case .invalidValue: return "invalidValue"
        case .nothingToReset: return "nothingToReset"
        case .noParent: return "noParent"
        case .noTextNode: return "noTextNode"
        case .unsupportedTarget: return "unsupportedTarget"
        case .serverRejected: return "serverRejected"
        }
    }

    public var message: String {
        switch self {
        case .notConnected: return "Connect to dotwork-server to edit Paperclip files."
        case .unsupportedSurface: return "Paperclip edits require an HTML or SwiftUI .pc surface."
        case .noActiveEntry: return "No active .pc file is open."
        case .noSelection: return "Select a layer first."
        case .syncInProgress: return "Layers are still syncing with the server — try again in a moment."
        case .staleTarget(let v): return "Layer \"\(v)\" changed on the server; reselect it and try again."
        case .readOnlyTarget(let v): return "Layer \"\(v)\" is read-only here (component internals, fallback preview, or external mount)."
        case .wrongFile(let expected, let actual): return "Layer lives in \(actual), not the active file \(expected). Open \(actual) to edit it."
        case .missingSourceId(let v): return "Layer \"\(v)\" has no editable source node."
        case .unsupportedNodeKind(let kind, let action): return "Cannot \(action) a \(kind) layer."
        case .invalidSelection(let msg): return msg
        case .invalidValue(let msg): return msg
        case .nothingToReset(let p): return "\"\(p)\" has no local value to reset."
        case .noParent(let v): return "Layer \"\(v)\" has no editable parent."
        case .noTextNode(let v): return "Layer \"\(v)\" has no single text node to edit."
        case .unsupportedTarget(let t): return "Inserting primitives is not supported for target \"\(t)\"."
        case .serverRejected(let msg): return "Server rejected the edit: \(msg)"
        }
    }

    public var errorDescription: String? { message }
}

/// Inputs the pure planner needs (snapshotted from `NativeStudioState`).
public struct NativePcAuthoringContext: Equatable, Sendable {
    /// Normalized active entry (`pc/` relative) that every mutation targets.
    public var activeEntry: String?
    public var tree: PcLayerTreeSnapshot?
    public var inspected: PcInspectedNodeSnapshot?
    public var primaryVirtId: String?
    public var selectedVirtIds: [String]
    public var variantCombo: [String]
    public var target: String
    /// Source file of a read-only editing scope (external mount); blocks all mutations when set.
    public var readOnlyScopeFile: String?
    /// Unique seed for freshly inserted element IDs/aliases.
    public var idSeed: String

    public init(
        activeEntry: String?,
        tree: PcLayerTreeSnapshot?,
        inspected: PcInspectedNodeSnapshot?,
        primaryVirtId: String?,
        selectedVirtIds: [String] = [],
        variantCombo: [String] = [],
        target: String = "html",
        readOnlyScopeFile: String? = nil,
        idSeed: String = "n1"
    ) {
        self.activeEntry = activeEntry.map(PcPath.normalize)
        self.tree = tree
        self.inspected = inspected
        self.primaryVirtId = primaryVirtId
        self.selectedVirtIds = selectedVirtIds
        self.variantCombo = variantCombo
        self.target = target
        self.readOnlyScopeFile = readOnlyScopeFile
        self.idSeed = idSeed
    }
}

/// Planned transaction + local bookkeeping derived purely from an intent.
public struct NativePcMutationPlan: Equatable, Sendable {
    public var request: NativePcMutationRequest
    /// Optimistic inspector display values (`property -> value`).
    public var optimisticStyles: [String: String]
    public var optimisticResets: [String]
    public var optimisticTokenRefs: [String: String]
    public var optimisticText: String?
    /// Alias of a freshly inserted node to select once the refreshed layer tree arrives.
    public var selectLabelAfterSync: String?
    /// Layer rows removed by this transaction (pruned from selection on commit via Rust `entityDeleted`).
    public var deletedVirtIds: [String]
    /// True when the inspected node must be re-inspected after commit.
    public var affectsInspected: Bool
    /// Selected rows skipped as non-editable in a multi-selection batch.
    public var skippedCount: Int

    public init(
        request: NativePcMutationRequest,
        optimisticStyles: [String: String] = [:],
        optimisticResets: [String] = [],
        optimisticTokenRefs: [String: String] = [:],
        optimisticText: String? = nil,
        selectLabelAfterSync: String? = nil,
        deletedVirtIds: [String] = [],
        affectsInspected: Bool = false,
        skippedCount: Int = 0
    ) {
        self.request = request
        self.optimisticStyles = optimisticStyles
        self.optimisticResets = optimisticResets
        self.optimisticTokenRefs = optimisticTokenRefs
        self.optimisticText = optimisticText
        self.selectLabelAfterSync = selectLabelAfterSync
        self.deletedVirtIds = deletedVirtIds
        self.affectsInspected = affectsInspected
        self.skippedCount = skippedCount
    }
}

// MARK: - Pure planner

/// Pure, deterministic translation of authoring intents into `pc.mutate` transactions, mirroring
/// Web Studio routing (`RightPanel` style/override/slot routing, `pcMutations.rewriteOpsForInstanceOverride`,
/// `resolveEditableBatchPcTargets`, HTML host insert/move plans). Zero I/O.
public enum NativePcMutationPlanner {
    private enum StyleRoute: Equatable {
        case element(String)
        case slot(String)
        case override(instanceId: String, defaultPath: [String])
    }

    private static let movableKinds: Set<String> = ["element", "text", "instance", "slot"]
    private static let batchKinds: Set<String> = ["element", "text", "instance", "component"]
    private static let containerKinds: Set<String> = ["element", "component", "instance"]

    public static func plan(
        _ intent: NativePcAuthoringIntent,
        context ctx: NativePcAuthoringContext
    ) -> Result<NativePcMutationPlan, NativePcAuthoringError> {
        do {
            switch intent {
            case .setStyles(let assignments):
                return .success(try planSetStyles(assignments, label: nil, ctx: ctx))
            case .resetStyles(let props):
                return .success(try planResetStyles(props, ctx: ctx))
            case .bindToken(let property, let tokenRef):
                guard let expr = PcExpr.tokenReference(tokenRef), case .variable(let segs) = expr else {
                    throw NativePcAuthoringError.invalidValue("\"\(tokenRef)\" is not a valid token reference.")
                }
                var plan = try planSetStyles(
                    [NativePcStyleAssignment(property: property, value: expr)],
                    label: "Bind \(property) to \(segs.joined(separator: "."))",
                    ctx: ctx
                )
                plan.optimisticTokenRefs[property] = segs.joined(separator: ".")
                return .success(plan)
            case .setText(let text):
                return .success(try planSetText(text, ctx: ctx))
            case .setModes(let modes):
                return .success(try planSetModes(modes, ctx: ctx))
            case .insert(let kind, let placement, let styles):
                return .success(try planInsert(kind, placement: placement, initialStyles: styles, ctx: ctx))
            case .duplicate:
                return .success(try planBatch(action: "duplicate", ctx: ctx))
            case .delete:
                return .success(try planBatch(action: "delete", ctx: ctx))
            case .wrap:
                return .success(try planWrap(ctx: ctx))
            case .unwrap:
                return .success(try planUnwrap(ctx: ctx))
            case .move(let virtId, let targetVirtId, let position):
                return .success(try planMove(virtId: virtId, targetVirtId: targetVirtId, position: position, ctx: ctx))
            case .rename(let name):
                return .success(try planRename(name, ctx: ctx))
            case .resize(let virtId, let width, let height):
                return .success(try planResize(virtId: virtId, width: width, height: height, ctx: ctx))
            case .setTextOn(let virtId, let text):
                var c = ctx
                c.primaryVirtId = virtId
                return .success(try planSetText(text, ctx: c))
            }
        } catch let err as NativePcAuthoringError {
            return .failure(err)
        } catch {
            return .failure(.invalidValue(error.localizedDescription))
        }
    }

    // MARK: Shared guards

    private static func requireEntry(_ ctx: NativePcAuthoringContext) throws -> String {
        guard let entry = ctx.activeEntry, !entry.isEmpty else { throw NativePcAuthoringError.noActiveEntry }
        if ctx.readOnlyScopeFile != nil {
            throw NativePcAuthoringError.readOnlyTarget(virtId: ctx.primaryVirtId ?? ctx.readOnlyScopeFile ?? "")
        }
        return entry
    }

    private static func requireTree(_ ctx: NativePcAuthoringContext, entry: String) throws -> PcLayerTreeSnapshot {
        guard let tree = ctx.tree, PcPath.normalize(tree.entry) == entry else {
            throw NativePcAuthoringError.syncInProgress
        }
        return tree
    }

    private static func checkFile(_ sourceFile: String?, entry: String) throws {
        if let f = sourceFile, !f.isEmpty, PcPath.normalize(f) != entry {
            throw NativePcAuthoringError.wrongFile(expected: entry, actual: PcPath.normalize(f))
        }
    }

    /// Editable authoring row in the active entry (not fallback/cycle/read-only, has `sourceId`).
    private static func editableNode(
        _ virtId: String,
        tree: PcLayerTreeSnapshot,
        entry: String,
        ctx: NativePcAuthoringContext
    ) throws -> PcLayerNodeSnapshot {
        guard let node = tree.node(virtId: virtId) else { throw NativePcAuthoringError.staleTarget(virtId: virtId) }
        if node.isFallbackPreview || node.isCycle { throw NativePcAuthoringError.readOnlyTarget(virtId: virtId) }
        if let insp = ctx.inspected, insp.virtId == virtId, insp.isReadOnly || insp.isFallbackPreview {
            throw NativePcAuthoringError.readOnlyTarget(virtId: virtId)
        }
        guard let sid = node.sourceId, !sid.isEmpty else { throw NativePcAuthoringError.missingSourceId(virtId: virtId) }
        try checkFile(node.sourceFile, entry: entry)
        return node
    }

    /// Element ID children are inserted into: a Component row's `virtId` is its render root element
    /// ID (`tree.rs`), while element/instance rows use their AST `sourceId`.
    private static func containerElementId(_ node: PcLayerNodeSnapshot) -> String? {
        switch node.kind {
        case "component": return node.virtId
        case "element", "instance": return node.sourceId
        default: return nil
        }
    }

    private static func editableParentContainer(
        of virtId: String,
        tree: PcLayerTreeSnapshot,
        entry: String,
        action: String
    ) throws -> (node: PcLayerNodeSnapshot, containerId: String) {
        guard let parent = tree.parent(ofVirtId: virtId) else { throw NativePcAuthoringError.noParent(virtId: virtId) }
        if parent.isFallbackPreview || parent.isCycle { throw NativePcAuthoringError.readOnlyTarget(virtId: parent.virtId) }
        try checkFile(parent.sourceFile, entry: entry)
        guard let cid = containerElementId(parent), !cid.isEmpty else {
            throw NativePcAuthoringError.unsupportedNodeKind(kind: parent.kind, action: action)
        }
        return (parent, cid)
    }

    private static func label(for node: PcLayerNodeSnapshot) -> String {
        node.label.isEmpty ? node.virtId : node.label
    }

    // MARK: Styles

    private static func resolveStyleRoute(_ ctx: NativePcAuthoringContext) throws -> (StyleRoute, PcInspectedNodeSnapshot) {
        let entry = try requireEntry(ctx)
        guard let primary = ctx.primaryVirtId else { throw NativePcAuthoringError.noSelection }
        guard let node = ctx.inspected else { throw NativePcAuthoringError.syncInProgress }
        guard node.virtId == primary else { throw NativePcAuthoringError.staleTarget(virtId: primary) }
        if let inspectedEntry = node.entry, PcPath.normalize(inspectedEntry) != entry {
            throw NativePcAuthoringError.staleTarget(virtId: primary)
        }
        if let tree = ctx.tree {
            guard PcPath.normalize(tree.entry) == entry else { throw NativePcAuthoringError.syncInProgress }
            if let row = tree.node(virtId: primary) {
                if row.isFallbackPreview || row.isCycle { throw NativePcAuthoringError.readOnlyTarget(virtId: primary) }
                if let sid = node.sourceId, let rowSid = row.sourceId, sid != rowSid, sid != row.virtId {
                    throw NativePcAuthoringError.staleTarget(virtId: primary)
                }
            }
        }
        if node.isFallbackPreview { throw NativePcAuthoringError.readOnlyTarget(virtId: primary) }

        // Shadow children inside a component instance: route to caller-side `override <path>`
        // (Web `rewriteOpsForInstanceOverride`) so the shared component is never mutated.
        if let owner = node.ownerInstanceSourceId, !owner.isEmpty {
            if let ownerVirt = node.ownerInstanceVirtId,
               let ownerRow = ctx.tree?.node(virtId: ownerVirt) {
                try checkFile(ownerRow.sourceFile, entry: entry)
            }
            let existing = node.styles.keys.sorted().compactMap { node.styles[$0]?.overridePath }.first { !$0.isEmpty }
            let defaultPath = existing ?? node.authoredName.map { [$0] } ?? []
            return (.override(instanceId: owner, defaultPath: defaultPath), node)
        }
        if node.isReadOnly { throw NativePcAuthoringError.readOnlyTarget(virtId: primary) }
        guard let sid = node.sourceId, !sid.isEmpty else { throw NativePcAuthoringError.missingSourceId(virtId: primary) }
        try checkFile(node.sourceFile, entry: entry)
        switch node.kind {
        case "slot": return (.slot(sid), node)
        case "insert", "scene": throw NativePcAuthoringError.unsupportedNodeKind(kind: node.kind, action: "style")
        default: return (.element(sid), node)
        }
    }

    private static func planSetStyles(
        _ assignments: [NativePcStyleAssignment],
        label explicitLabel: String?,
        ctx: NativePcAuthoringContext
    ) throws -> NativePcMutationPlan {
        guard !assignments.isEmpty else { throw NativePcAuthoringError.invalidValue("No style values to set.") }
        let (route, node) = try resolveStyleRoute(ctx)
        let entry = try requireEntry(ctx)
        let combo = ctx.variantCombo
        var ops: [PcMutationOp] = []
        var optimistic: [String: String] = [:]
        for a in assignments {
            let prop = a.property.trimmingCharacters(in: .whitespaces)
            guard !prop.isEmpty else { throw NativePcAuthoringError.invalidValue("Style property name is empty.") }
            switch route {
            case .element(let id):
                ops.append(.setElementStyleDecl(elementId: id, variantCombo: combo, property: prop, value: a.value))
            case .slot(let id):
                ops.append(.setSlotStyleDecl(slotId: id, variantCombo: combo, property: prop, value: a.value))
            case .override(let instanceId, let defaultPath):
                let path = node.styles[prop]?.overridePath ?? defaultPath
                guard !path.isEmpty else { throw NativePcAuthoringError.readOnlyTarget(virtId: node.virtId) }
                ops.append(.setOverrideStyleDecl(instanceId: instanceId, path: path, variantCombo: combo, property: prop, value: a.value))
            }
            optimistic[prop] = a.value.displayText
        }
        let props = assignments.map(\.property)
        let defaultLabel: String
        if case .override = route {
            defaultLabel = "Override \(props.joined(separator: ", "))"
        } else {
            defaultLabel = "Set \(props.joined(separator: ", "))"
        }
        return NativePcMutationPlan(
            request: NativePcMutationRequest(path: entry, ops: ops, label: explicitLabel ?? defaultLabel),
            optimisticStyles: optimistic,
            affectsInspected: true
        )
    }

    private static func planResetStyles(_ props: [String], ctx: NativePcAuthoringContext) throws -> NativePcMutationPlan {
        guard !props.isEmpty else { throw NativePcAuthoringError.invalidValue("No style properties to reset.") }
        let (route, node) = try resolveStyleRoute(ctx)
        let entry = try requireEntry(ctx)
        let combo = ctx.variantCombo
        var ops: [PcMutationOp] = []
        for prop in props {
            switch route {
            case .element(let id):
                if node.hasLocalStyleDeclaration(prop, variantCombo: combo) == false {
                    throw NativePcAuthoringError.nothingToReset(property: prop)
                }
                ops.append(.removeElementStyleDecl(elementId: id, variantCombo: combo, property: prop))
            case .slot(let id):
                ops.append(.removeSlotStyleDecl(slotId: id, variantCombo: combo, property: prop))
            case .override(let instanceId, _):
                guard let path = node.styles[prop]?.overridePath, !path.isEmpty else {
                    throw NativePcAuthoringError.nothingToReset(property: prop)
                }
                ops.append(.removeOverrideStyleDecl(instanceId: instanceId, path: path, variantCombo: combo, property: prop))
            }
        }
        return NativePcMutationPlan(
            request: NativePcMutationRequest(path: entry, ops: ops, label: "Reset \(props.joined(separator: ", "))"),
            optimisticResets: props,
            affectsInspected: true
        )
    }

    // MARK: Text & modes

    private static func planSetText(_ text: String, ctx: NativePcAuthoringContext) throws -> NativePcMutationPlan {
        let entry = try requireEntry(ctx)
        guard let primary = ctx.primaryVirtId else { throw NativePcAuthoringError.noSelection }
        var textId: String?
        if let insp = ctx.inspected, insp.virtId == primary, insp.kind == "text" {
            if insp.isReadOnly || insp.isFallbackPreview { throw NativePcAuthoringError.readOnlyTarget(virtId: primary) }
            try checkFile(insp.sourceFile, entry: entry)
            textId = insp.sourceId
        }
        if textId == nil {
            let tree = try requireTree(ctx, entry: entry)
            let node = try editableNode(primary, tree: tree, entry: entry, ctx: ctx)
            if node.kind == "text" {
                textId = node.sourceId
            } else {
                let texts = node.children.filter { $0.kind == "text" }
                guard texts.count == 1, let child = texts.first else { throw NativePcAuthoringError.noTextNode(virtId: primary) }
                if child.isFallbackPreview { throw NativePcAuthoringError.readOnlyTarget(virtId: child.virtId) }
                try checkFile(child.sourceFile, entry: entry)
                textId = child.sourceId
            }
        }
        guard let tid = textId, !tid.isEmpty else { throw NativePcAuthoringError.missingSourceId(virtId: primary) }
        return NativePcMutationPlan(
            request: NativePcMutationRequest(path: entry, ops: [.setTextValue(textId: tid, value: .str(text))], label: "Edit text"),
            optimisticText: text,
            affectsInspected: true
        )
    }

    private static func planSetModes(_ modes: [String], ctx: NativePcAuthoringContext) throws -> NativePcMutationPlan {
        let (route, node) = try resolveStyleRoute(ctx)
        let entry = try requireEntry(ctx)
        guard case .element(let elementId) = route else {
            throw NativePcAuthoringError.unsupportedNodeKind(kind: node.kind, action: "set modes on")
        }
        let clean = modes.map { $0.trimmingCharacters(in: .whitespaces) }.filter { !$0.isEmpty }
        if !node.availableModes.isEmpty {
            let known = Set(node.availableModes.map(\.refPath))
            if let bad = clean.first(where: { !known.contains($0) }) {
                throw NativePcAuthoringError.invalidValue("Unknown mode \"\(bad)\".")
            }
        }
        if clean.isEmpty {
            if node.modes.isEmpty { throw NativePcAuthoringError.nothingToReset(property: "mode") }
            return NativePcMutationPlan(
                request: NativePcMutationRequest(path: entry, ops: [.removeElementArg(elementId: elementId, arg: "mode", path: [])], label: "Clear frame mode"),
                affectsInspected: true
            )
        }
        var exprs: [PcExpr] = []
        for ref in clean {
            guard let e = PcExpr.tokenReference(ref) else { throw NativePcAuthoringError.invalidValue("Invalid mode \"\(ref)\".") }
            exprs.append(e)
        }
        let value: PcExpr = exprs.count == 1 ? exprs[0] : .list(exprs)
        return NativePcMutationPlan(
            request: NativePcMutationRequest(
                path: entry,
                ops: [.setElementArg(elementId: elementId, arg: "mode", path: [], value: value)],
                label: "Set mode: \(clean.joined(separator: ", "))"
            ),
            affectsInspected: true
        )
    }

    // MARK: Structure

    private static func planBatch(action: String, ctx: NativePcAuthoringContext) throws -> NativePcMutationPlan {
        let entry = try requireEntry(ctx)
        let tree = try requireTree(ctx, entry: entry)
        var ids = ctx.selectedVirtIds
        if ids.isEmpty, let p = ctx.primaryVirtId { ids = [p] }
        guard !ids.isEmpty else { throw NativePcAuthoringError.noSelection }

        var editable: [PcLayerNodeSnapshot] = []
        var firstError: NativePcAuthoringError?
        var skipped = 0
        for id in ids {
            do {
                let node = try editableNode(id, tree: tree, entry: entry, ctx: ctx)
                guard batchKinds.contains(node.kind), !node.isDocumentRoot else {
                    throw NativePcAuthoringError.unsupportedNodeKind(kind: node.kind, action: action)
                }
                if !editable.contains(where: { $0.virtId == node.virtId }) { editable.append(node) }
            } catch let err as NativePcAuthoringError {
                firstError = firstError ?? err
                skipped += 1
            }
        }
        // Prune nested descendants (parent + child never double-delete/duplicate) and dedupe by sourceId.
        let pruned = editable.filter { node in
            !editable.contains { other in other.virtId != node.virtId && tree.isAncestor(other.virtId, of: node.virtId) }
        }
        var seen = Set<String>()
        let targets = pruned.filter { seen.insert($0.sourceId ?? $0.virtId).inserted }
        guard !targets.isEmpty else { throw firstError ?? NativePcAuthoringError.noSelection }

        let ops: [PcMutationOp] = targets.map { node in
            let sid = node.sourceId ?? node.virtId
            return action == "delete" ? .deleteNode(nodeId: sid) : .duplicateNode(nodeId: sid)
        }
        let verb = action == "delete" ? "Delete" : "Duplicate"
        let label = targets.count == 1 ? "\(verb) \(self.label(for: targets[0]))" : "\(verb) \(targets.count) layers"
        return NativePcMutationPlan(
            request: NativePcMutationRequest(path: entry, ops: ops, label: label),
            deletedVirtIds: action == "delete" ? targets.map(\.virtId) : [],
            skippedCount: skipped
        )
    }

    private static func planWrap(ctx: NativePcAuthoringContext) throws -> NativePcMutationPlan {
        let entry = try requireEntry(ctx)
        let tree = try requireTree(ctx, entry: entry)
        var ids = ctx.selectedVirtIds
        if ids.isEmpty, let p = ctx.primaryVirtId { ids = [p] }
        guard !ids.isEmpty else { throw NativePcAuthoringError.noSelection }
        guard let tag = NativePcTargetPrimitives.boxTag(forTarget: ctx.target) else {
            throw NativePcAuthoringError.unsupportedTarget(ctx.target)
        }

        var nodes: [PcLayerNodeSnapshot] = []
        for id in ids {
            let node = try editableNode(id, tree: tree, entry: entry, ctx: ctx)
            guard movableKinds.contains(node.kind), node.kind != "slot" else {
                throw NativePcAuthoringError.unsupportedNodeKind(kind: node.kind, action: "wrap")
            }
            if !nodes.contains(where: { $0.virtId == node.virtId }) { nodes.append(node) }
        }
        let parent = try editableParentContainer(of: nodes[0].virtId, tree: tree, entry: entry, action: "wrap")
        for node in nodes.dropFirst() where tree.parent(ofVirtId: node.virtId)?.virtId != parent.node.virtId {
            throw NativePcAuthoringError.invalidSelection("Wrap requires sibling layers with the same parent.")
        }
        // Preserve document order of the wrapped siblings.
        let order = parent.node.children.map(\.virtId)
        let ordered = nodes.sorted { (order.firstIndex(of: $0.virtId) ?? 0) < (order.firstIndex(of: $1.virtId) ?? 0) }

        let alias = "group_\(ctx.idSeed)"
        var ops: [PcMutationOp] = [
            .insertChildElement(parentId: parent.containerId, index: nil, element: PcElementNodeSpec(id: alias, tag: tag, name: alias)),
            .moveNode(nodeId: alias, targetId: ordered[0].sourceId ?? ordered[0].virtId, position: .before),
        ]
        for node in ordered {
            ops.append(.moveNode(nodeId: node.sourceId ?? node.virtId, targetId: alias, position: .inside))
        }
        let label = ordered.count == 1 ? "Wrap \(self.label(for: ordered[0]))" : "Wrap \(ordered.count) layers"
        return NativePcMutationPlan(
            request: NativePcMutationRequest(path: entry, ops: ops, label: label),
            selectLabelAfterSync: alias
        )
    }

    private static func planUnwrap(ctx: NativePcAuthoringContext) throws -> NativePcMutationPlan {
        let entry = try requireEntry(ctx)
        let tree = try requireTree(ctx, entry: entry)
        guard let primary = ctx.primaryVirtId else { throw NativePcAuthoringError.noSelection }
        let node = try editableNode(primary, tree: tree, entry: entry, ctx: ctx)
        guard node.kind == "element" else { throw NativePcAuthoringError.unsupportedNodeKind(kind: node.kind, action: "unwrap") }
        _ = try editableParentContainer(of: primary, tree: tree, entry: entry, action: "unwrap")
        guard let sid = node.sourceId else { throw NativePcAuthoringError.missingSourceId(virtId: primary) }
        var ops: [PcMutationOp] = []
        for child in node.children {
            guard movableKinds.contains(child.kind), !child.isFallbackPreview,
                  let cid = child.sourceId, !cid.isEmpty else {
                throw NativePcAuthoringError.unsupportedNodeKind(kind: child.kind, action: "unwrap")
            }
            try checkFile(child.sourceFile, entry: entry)
            // Moving each child before the wrapper (in order) preserves sibling order.
            ops.append(.moveNode(nodeId: cid, targetId: sid, position: .before))
        }
        ops.append(.deleteNode(nodeId: sid))
        return NativePcMutationPlan(
            request: NativePcMutationRequest(path: entry, ops: ops, label: "Unwrap \(label(for: node))"),
            deletedVirtIds: [node.virtId]
        )
    }

    private static func planMove(
        virtId: String?,
        targetVirtId: String,
        position: PcMovePosition,
        ctx: NativePcAuthoringContext
    ) throws -> NativePcMutationPlan {
        let entry = try requireEntry(ctx)
        let tree = try requireTree(ctx, entry: entry)
        guard let srcId = virtId ?? ctx.primaryVirtId else { throw NativePcAuthoringError.noSelection }
        let src = try editableNode(srcId, tree: tree, entry: entry, ctx: ctx)
        guard movableKinds.contains(src.kind) else { throw NativePcAuthoringError.unsupportedNodeKind(kind: src.kind, action: "move") }
        let target = try editableNode(targetVirtId, tree: tree, entry: entry, ctx: ctx)
        guard src.virtId != target.virtId, !tree.isAncestor(src.virtId, of: target.virtId) else {
            throw NativePcAuthoringError.invalidSelection("Cannot move a layer into itself.")
        }
        switch position {
        case .inside:
            guard containerKinds.contains(target.kind) else {
                throw NativePcAuthoringError.unsupportedNodeKind(kind: target.kind, action: "move into")
            }
        case .before, .after:
            guard movableKinds.contains(target.kind) else {
                throw NativePcAuthoringError.unsupportedNodeKind(kind: target.kind, action: "move beside")
            }
        }
        // `place_child_node` resolves Component `source_id`s to their render root for `inside`.
        let op = PcMutationOp.moveNode(nodeId: src.sourceId ?? src.virtId, targetId: target.sourceId ?? target.virtId, position: position)
        return NativePcMutationPlan(
            request: NativePcMutationRequest(path: entry, ops: [op], label: "Move \(label(for: src))")
        )
    }

    private static func planResize(
        virtId: String?,
        width: Double,
        height: Double,
        ctx: NativePcAuthoringContext
    ) throws -> NativePcMutationPlan {
        guard width.isFinite, height.isFinite, width > 0, height > 0 else {
            throw NativePcAuthoringError.invalidValue("Size must be positive.")
        }
        let native = NativePcTargetPrimitives.normalizedTarget(ctx.target) != "html"
        func length(_ v: Double) -> PcExpr { native ? .number(v.rounded()) : .px(v.rounded()) }
        let assignments = [
            NativePcStyleAssignment(property: "width", value: length(width)),
            NativePcStyleAssignment(property: "height", value: length(height)),
        ]
        var c = ctx
        if let virtId { c.primaryVirtId = virtId }
        // Inspected target: full style routing (override / slot / element, variant combo).
        if let insp = c.inspected, insp.virtId == c.primaryVirtId {
            return try planSetStyles(assignments, label: "Resize", ctx: c)
        }
        let entry = try requireEntry(c)
        let tree = try requireTree(c, entry: entry)
        guard let primary = c.primaryVirtId else { throw NativePcAuthoringError.noSelection }
        let node = try editableNode(primary, tree: tree, entry: entry, ctx: c)
        guard let id = containerElementId(node) ?? (node.kind == "text" ? node.sourceId : nil), !id.isEmpty else {
            throw NativePcAuthoringError.unsupportedNodeKind(kind: node.kind, action: "resize")
        }
        let ops = assignments.map {
            PcMutationOp.setElementStyleDecl(elementId: id, variantCombo: c.variantCombo, property: $0.property, value: $0.value)
        }
        return NativePcMutationPlan(
            request: NativePcMutationRequest(path: entry, ops: ops, label: "Resize \(label(for: node))"),
            optimisticStyles: Dictionary(uniqueKeysWithValues: assignments.map { ($0.property, $0.value.displayText) })
        )
    }

    private static func planRename(_ raw: String, ctx: NativePcAuthoringContext) throws -> NativePcMutationPlan {
        let entry = try requireEntry(ctx)
        let tree = try requireTree(ctx, entry: entry)
        guard let primary = ctx.primaryVirtId else { throw NativePcAuthoringError.noSelection }
        let node = try editableNode(primary, tree: tree, entry: entry, ctx: ctx)
        guard ["component", "element", "instance", "slot"].contains(node.kind) else {
            throw NativePcAuthoringError.unsupportedNodeKind(kind: node.kind, action: "rename")
        }
        let name = raw.trimmingCharacters(in: .whitespacesAndNewlines)
        guard PcExpr.isIdentifier(name) else {
            throw NativePcAuthoringError.invalidValue("\"\(raw)\" is not a valid layer name (letters, digits, underscore).")
        }
        guard name != node.label else { throw NativePcAuthoringError.invalidValue("Name is unchanged.") }
        return NativePcMutationPlan(
            request: NativePcMutationRequest(
                path: entry,
                ops: [.renameNode(nodeId: node.sourceId ?? node.virtId, name: name)],
                label: "Rename to \(name)"
            ),
            affectsInspected: true
        )
    }

    private static func planInsert(
        _ kind: NativePcInsertKind,
        placement explicitPlacement: NativePcInsertPlacement?,
        initialStyles: [NativePcStyleAssignment],
        ctx: NativePcAuthoringContext
    ) throws -> NativePcMutationPlan {
        let entry = try requireEntry(ctx)
        let tree = try requireTree(ctx, entry: entry)

        // Resolve placement: explicit -> inside selected container / after selected leaf -> first root.
        let placement: NativePcInsertPlacement
        if let p = explicitPlacement {
            placement = p
        } else if let primary = ctx.primaryVirtId, let row = tree.node(virtId: primary) {
            placement = containerKinds.contains(row.kind) ? .inside(virtId: primary) : .after(virtId: primary)
        } else if let root = tree.nodes.first(where: { containerKinds.contains($0.kind) }) {
            placement = .inside(virtId: root.virtId)
        } else {
            throw NativePcAuthoringError.noSelection
        }

        let parentContainerId: String
        var sibling: (id: String, position: PcMovePosition)?
        switch placement {
        case .inside(let v):
            let anchor = try editableNode(v, tree: tree, entry: entry, ctx: ctx)
            guard let cid = containerElementId(anchor), !cid.isEmpty else {
                throw NativePcAuthoringError.unsupportedNodeKind(kind: anchor.kind, action: "insert into")
            }
            parentContainerId = cid
        case .before(let v), .after(let v):
            let anchor = try editableNode(v, tree: tree, entry: entry, ctx: ctx)
            guard movableKinds.contains(anchor.kind) else {
                throw NativePcAuthoringError.unsupportedNodeKind(kind: anchor.kind, action: "insert beside")
            }
            parentContainerId = try editableParentContainer(of: v, tree: tree, entry: entry, action: "insert beside").containerId
            if case .before = placement {
                sibling = (anchor.sourceId ?? anchor.virtId, .before)
            } else {
                sibling = (anchor.sourceId ?? anchor.virtId, .after)
            }
        }

        var ops: [PcMutationOp] = []
        let element: PcElementNodeSpec
        let label: String
        switch kind {
        case .box:
            guard let tag = NativePcTargetPrimitives.boxTag(forTarget: ctx.target) else {
                throw NativePcAuthoringError.unsupportedTarget(ctx.target)
            }
            let alias = "box_\(ctx.idSeed)"
            element = PcElementNodeSpec(id: alias, tag: tag, name: alias)
            label = "Insert Box"
        case .text(let content):
            guard let tag = NativePcTargetPrimitives.textTag(forTarget: ctx.target) else {
                throw NativePcAuthoringError.unsupportedTarget(ctx.target)
            }
            let alias = "text_\(ctx.idSeed)"
            element = PcElementNodeSpec(
                id: alias,
                tag: tag,
                name: alias,
                children: [.text(id: "\(alias)_t", name: nil, value: .str(content))]
            )
            label = "Insert Text"
        case .component(let rawName, let importPath):
            let segs = rawName.trimmingCharacters(in: .whitespaces).split(separator: ".").map(String.init)
            guard (1...2).contains(segs.count), segs.allSatisfy(PcExpr.isIdentifier) else {
                throw NativePcAuthoringError.invalidValue("\"\(rawName)\" is not a valid component name.")
            }
            let compTag = segs[segs.count - 1]
            let namespace = segs.count == 2 ? segs[0] : nil
            if let path = importPath?.trimmingCharacters(in: .whitespaces), !path.isEmpty {
                guard let ns = namespace else {
                    throw NativePcAuthoringError.invalidValue("Imported components need a namespace (e.g. \"ui.\(compTag)\").")
                }
                ops.append(.ensureImport(path: path, namespace: ns))
            }
            let alias = "\(compTag.prefix(1).lowercased())\(compTag.dropFirst())_\(ctx.idSeed)"
            element = PcElementNodeSpec(id: alias, namespace: namespace, tag: compTag, name: alias)
            label = "Insert \(rawName)"
        }

        ops.append(.insertChildElement(parentId: parentContainerId, index: nil, element: element))
        if let sib = sibling {
            ops.append(.moveNode(nodeId: element.id, targetId: sib.id, position: sib.position))
        }
        for s in initialStyles {
            ops.append(.setElementStyleDecl(elementId: element.id, variantCombo: [], property: s.property, value: s.value))
        }
        return NativePcMutationPlan(
            request: NativePcMutationRequest(path: entry, ops: ops, label: label),
            selectLabelAfterSync: element.name
        )
    }
}
