import Foundation

/// A `.pc` file entry declared in the active Dotwork project (`GET /api/dotwork/sessions/<id>/pc`).
public struct PcFileEntry: Codable, Equatable, Sendable, Identifiable {
    public var id: String
    public var label: String
    public var path: String
    public var target: String
    public var active: Bool

    public init(id: String, label: String, path: String, target: String = "html", active: Bool = false) {
        self.id = id
        self.label = label
        self.path = path
        self.target = target
        self.active = active
    }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        self.path = try c.decode(String.self, forKey: .path)
        self.id = try c.decodeIfPresent(String.self, forKey: .id) ?? path
        self.label = try c.decodeIfPresent(String.self, forKey: .label) ?? path
        self.target = try c.decodeIfPresent(String.self, forKey: .target) ?? "html"
        self.active = try c.decodeIfPresent(Bool.self, forKey: .active) ?? false
    }
}

// MARK: - Generic JSON value (evaluated `serde_json::Value`)

public indirect enum PcJSONValue: Equatable, Sendable, Codable {
    case null
    case bool(Bool)
    case number(Double)
    case string(String)
    case array([PcJSONValue])
    case object([String: PcJSONValue])

    public init(from decoder: Decoder) throws {
        let c = try decoder.singleValueContainer()
        if c.decodeNil() { self = .null }
        else if let b = try? c.decode(Bool.self) { self = .bool(b) }
        else if let n = try? c.decode(Double.self) { self = .number(n) }
        else if let s = try? c.decode(String.self) { self = .string(s) }
        else if let a = try? c.decode([PcJSONValue].self) { self = .array(a) }
        else { self = .object(try c.decode([String: PcJSONValue].self)) }
    }

    public func encode(to encoder: Encoder) throws {
        var c = encoder.singleValueContainer()
        switch self {
        case .null: try c.encodeNil()
        case .bool(let b): try c.encode(b)
        case .number(let n): try c.encode(n)
        case .string(let s): try c.encode(s)
        case .array(let a): try c.encode(a)
        case .object(let o): try c.encode(o)
        }
    }

    /// CSS-ish display text (`"8px"`, `6`, `"#222"`).
    public var cssText: String {
        switch self {
        case .null: return ""
        case .bool(let b): return b ? "true" : "false"
        case .number(let n): return PcExpr.formatNumber(n)
        case .string(let s): return s
        case .array(let a): return a.map(\.cssText).joined(separator: " ")
        case .object(let o):
            if case .number(let v)? = o["value"], case .string(let u)? = o["unit"] {
                return "\(PcExpr.formatNumber(v))\(u)"
            }
            let enc = JSONEncoder()
            enc.outputFormatting = [.sortedKeys]
            return (try? enc.encode(self)).map { String(decoding: $0, as: UTF8.self) } ?? ""
        }
    }
}

// MARK: - Layer tree

/// Strongly-typed Paperclip layer node snapshot projected from `dotwork-server`'s live `pc-tree` endpoint.
public struct PcLayerNodeSnapshot: Codable, Equatable, Sendable, Identifiable {
    public var id: String { virtId }
    public var virtId: String
    public var sourceId: String?
    public var sourceFile: String?
    public var label: String
    public var kind: String
    public var tag: String?
    public var textContent: String?
    public var styles: [String: String]
    public var children: [PcLayerNodeSnapshot]
    public var componentRef: String?
    public var componentSourceId: String?
    public var instanceId: String?
    public var slotName: String?
    public var sceneIndex: Int?
    public var isFallbackPreview: Bool
    public var isCycle: Bool
    public var inComponent: Bool
    public var isPublic: Bool
    public var isDocumentRoot: Bool

    private enum CodingKeys: String, CodingKey {
        case virtId, sourceId, sourceFile, label, kind, tag, tagType, textContent, styles, children
        case componentRef, componentSourceId, instanceId, slotName, sceneIndex
        case isFallbackPreview, isCycle, inComponent, isPublic, isDocumentRoot
    }

    public init(
        virtId: String,
        sourceId: String? = nil,
        sourceFile: String? = nil,
        label: String,
        kind: String = "element",
        tag: String? = nil,
        textContent: String? = nil,
        styles: [String: String] = [:],
        children: [PcLayerNodeSnapshot] = [],
        componentRef: String? = nil,
        componentSourceId: String? = nil,
        instanceId: String? = nil,
        slotName: String? = nil,
        sceneIndex: Int? = nil,
        isFallbackPreview: Bool = false,
        isCycle: Bool = false,
        inComponent: Bool = false,
        isPublic: Bool = false,
        isDocumentRoot: Bool = false
    ) {
        self.virtId = virtId
        self.sourceId = sourceId
        self.sourceFile = sourceFile
        self.label = label
        self.kind = kind
        self.tag = tag
        self.textContent = textContent
        self.styles = styles
        self.children = children
        self.componentRef = componentRef
        self.componentSourceId = componentSourceId
        self.instanceId = instanceId
        self.slotName = slotName
        self.sceneIndex = sceneIndex
        self.isFallbackPreview = isFallbackPreview
        self.isCycle = isCycle
        self.inComponent = inComponent
        self.isPublic = isPublic
        self.isDocumentRoot = isDocumentRoot
    }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        self.virtId = try c.decode(String.self, forKey: .virtId)
        self.sourceId = try c.decodeIfPresent(String.self, forKey: .sourceId)
        self.sourceFile = try c.decodeIfPresent(String.self, forKey: .sourceFile)
        self.label = try c.decodeIfPresent(String.self, forKey: .label) ?? virtId
        self.kind = try c.decodeIfPresent(String.self, forKey: .kind) ?? "element"
        self.tag = try c.decodeIfPresent(String.self, forKey: .tag)
            ?? (try c.decodeIfPresent(String.self, forKey: .tagType))
        self.textContent = try c.decodeIfPresent(String.self, forKey: .textContent)
        self.styles = (try? c.decodeIfPresent([String: String].self, forKey: .styles)) ?? [:]
        self.children = try c.decodeIfPresent([PcLayerNodeSnapshot].self, forKey: .children) ?? []
        self.componentRef = try c.decodeIfPresent(String.self, forKey: .componentRef)
        self.componentSourceId = try c.decodeIfPresent(String.self, forKey: .componentSourceId)
        self.instanceId = try c.decodeIfPresent(String.self, forKey: .instanceId)
        self.slotName = try c.decodeIfPresent(String.self, forKey: .slotName)
        self.sceneIndex = try c.decodeIfPresent(Int.self, forKey: .sceneIndex)
        self.isFallbackPreview = try c.decodeIfPresent(Bool.self, forKey: .isFallbackPreview) ?? false
        self.isCycle = try c.decodeIfPresent(Bool.self, forKey: .isCycle) ?? false
        self.inComponent = try c.decodeIfPresent(Bool.self, forKey: .inComponent) ?? false
        self.isPublic = try c.decodeIfPresent(Bool.self, forKey: .isPublic) ?? false
        self.isDocumentRoot = try c.decodeIfPresent(Bool.self, forKey: .isDocumentRoot) ?? false
    }

    public func encode(to encoder: Encoder) throws {
        var c = encoder.container(keyedBy: CodingKeys.self)
        try c.encode(virtId, forKey: .virtId)
        try c.encodeIfPresent(sourceId, forKey: .sourceId)
        try c.encodeIfPresent(sourceFile, forKey: .sourceFile)
        try c.encode(label, forKey: .label)
        try c.encode(kind, forKey: .kind)
        try c.encodeIfPresent(tag, forKey: .tag)
        try c.encodeIfPresent(textContent, forKey: .textContent)
        try c.encode(styles, forKey: .styles)
        try c.encode(children, forKey: .children)
        try c.encodeIfPresent(componentRef, forKey: .componentRef)
        try c.encodeIfPresent(componentSourceId, forKey: .componentSourceId)
        try c.encodeIfPresent(instanceId, forKey: .instanceId)
        try c.encodeIfPresent(slotName, forKey: .slotName)
        try c.encodeIfPresent(sceneIndex, forKey: .sceneIndex)
        if isFallbackPreview { try c.encode(true, forKey: .isFallbackPreview) }
        if isCycle { try c.encode(true, forKey: .isCycle) }
        if inComponent { try c.encode(true, forKey: .inComponent) }
        if isPublic { try c.encode(true, forKey: .isPublic) }
        if isDocumentRoot { try c.encode(true, forKey: .isDocumentRoot) }
    }
}

public struct PcLayerTreeSnapshot: Codable, Equatable, Sendable {
    public var entry: String
    public var target: String
    public var version: UInt64
    public var nodes: [PcLayerNodeSnapshot]

    private enum CodingKeys: String, CodingKey {
        case entry, target, version, revision, nodes
    }

    public init(
        entry: String,
        target: String = "swiftui",
        version: UInt64 = 1,
        nodes: [PcLayerNodeSnapshot] = []
    ) {
        self.entry = entry
        self.target = target
        self.version = version
        self.nodes = nodes
    }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        self.entry = try c.decodeIfPresent(String.self, forKey: .entry) ?? ""
        self.target = try c.decodeIfPresent(String.self, forKey: .target) ?? "html"
        self.version = try c.decodeIfPresent(UInt64.self, forKey: .version)
            ?? (try c.decodeIfPresent(UInt64.self, forKey: .revision))
            ?? 1
        self.nodes = try c.decodeIfPresent([PcLayerNodeSnapshot].self, forKey: .nodes) ?? []
    }

    public func encode(to encoder: Encoder) throws {
        var c = encoder.container(keyedBy: CodingKeys.self)
        try c.encode(entry, forKey: .entry)
        try c.encode(target, forKey: .target)
        try c.encode(version, forKey: .version)
        try c.encode(nodes, forKey: .nodes)
    }
}

// MARK: - Inspector wire models (`paperclip::inspect::InspectedNode`)

private struct PcOriginWire: Decodable {
    var kind: String
    var file: String?
    var authorFile: String?
    var ancestorFile: String?
    var slotFile: String?
    var combo: [String]?
    var variantCombo: [String]?
    var path: [String]?
    var originalPath: [String]?
    var authorInstanceSourceId: String?

    var anyFile: String? { file ?? authorFile ?? ancestorFile ?? slotFile }
    var anyCombo: [String] { combo ?? variantCombo ?? [] }
}

private struct PcStatusWire: Decodable { var kind: String }

/// `EvaluatedValue` (`styles[prop]`): evaluated value + provenance.
public struct PcEvaluatedValueSnapshot: Equatable, Sendable, Decodable {
    public var value: PcJSONValue
    public var originKind: String
    /// `origin.path` for `override` origins (caller-side override path).
    public var overridePath: [String]?
    /// `origin.combo` for `variantStyle` origins.
    public var variantCombo: [String]
    public var tokenRef: String?
    public var propRef: String?

    public var displayValue: String { value.cssText }

    public init(
        value: PcJSONValue,
        originKind: String = "baseStyle",
        overridePath: [String]? = nil,
        variantCombo: [String] = [],
        tokenRef: String? = nil,
        propRef: String? = nil
    ) {
        self.value = value
        self.originKind = originKind
        self.overridePath = overridePath
        self.variantCombo = variantCombo
        self.tokenRef = tokenRef
        self.propRef = propRef
    }

    private enum CodingKeys: String, CodingKey { case value, origin, tokenRef, propRef }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        let origin = try c.decodeIfPresent(PcOriginWire.self, forKey: .origin)
        self.init(
            value: try c.decodeIfPresent(PcJSONValue.self, forKey: .value) ?? .null,
            originKind: origin?.kind ?? "baseStyle",
            overridePath: origin?.kind == "override" ? origin?.path : nil,
            variantCombo: origin?.anyCombo ?? [],
            tokenRef: try c.decodeIfPresent(String.self, forKey: .tokenRef),
            propRef: try c.decodeIfPresent(String.self, forKey: .propRef)
        )
    }
}

/// One `PropertyLayer` of a provenance `PropertyStack`.
public struct PcPropertyLayerSnapshot: Equatable, Sendable, Decodable {
    public var value: PcJSONValue
    public var rawExpr: String?
    public var tokenRef: String?
    public var tokenMode: String?
    public var propRef: String?
    public var originKind: String
    public var originFile: String?
    public var variantCombo: [String]
    /// `originalPath` of an `override` layer.
    public var overridePath: [String]?
    public var overrideInstanceSourceId: String?
    /// `active | shadowed | partiallyShadowed | bridgedInherit`.
    public var statusKind: String
    public var channel: String?
    /// `authored | baseline`.
    public var fidelity: String
    public var important: Bool

    public var displayValue: String {
        let v = value.cssText
        return v.isEmpty ? (rawExpr ?? "") : v
    }

    public var isWinningCandidate: Bool {
        statusKind == "active" || statusKind == "partiallyShadowed" || statusKind == "bridgedInherit"
    }

    private enum CodingKeys: String, CodingKey {
        case value, rawExpr, tokenRef, tokenMode, propRef, origin, status, channel, fidelity, important
    }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        let origin = try c.decodeIfPresent(PcOriginWire.self, forKey: .origin)
        value = try c.decodeIfPresent(PcJSONValue.self, forKey: .value) ?? .null
        rawExpr = try c.decodeIfPresent(String.self, forKey: .rawExpr)
        tokenRef = try c.decodeIfPresent(String.self, forKey: .tokenRef)
        tokenMode = try c.decodeIfPresent(String.self, forKey: .tokenMode)
        propRef = try c.decodeIfPresent(String.self, forKey: .propRef)
        originKind = origin?.kind ?? "baseStyle"
        originFile = origin?.anyFile
        variantCombo = origin?.anyCombo ?? []
        overridePath = origin?.kind == "override" ? (origin?.originalPath ?? origin?.path) : nil
        overrideInstanceSourceId = origin?.authorInstanceSourceId
        statusKind = (try c.decodeIfPresent(PcStatusWire.self, forKey: .status))?.kind ?? "active"
        channel = try c.decodeIfPresent(String.self, forKey: .channel)
        fidelity = try c.decodeIfPresent(String.self, forKey: .fidelity) ?? "authored"
        important = try c.decodeIfPresent(Bool.self, forKey: .important) ?? false
    }
}

public struct PcPropertyStackSnapshot: Equatable, Sendable, Decodable {
    public var layers: [PcPropertyLayerSnapshot]

    /// Rust `PropertyStack::winning_layer_index`: last active / partially-shadowed / bridged layer.
    public var winningLayer: PcPropertyLayerSnapshot? { layers.last(where: \.isWinningCandidate) }

    private enum CodingKeys: String, CodingKey { case layers }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        layers = try c.decodeIfPresent([PcPropertyLayerSnapshot].self, forKey: .layers) ?? []
    }
}

/// `AvailableModeOption` (`mode:` choices for frames).
public struct PcAvailableModeOption: Codable, Equatable, Sendable {
    public var refPath: String
    public var name: String
    public var label: String
    public var file: String

    public init(refPath: String, name: String = "", label: String = "", file: String = "") {
        self.refPath = refPath
        self.name = name
        self.label = label
        self.file = file
    }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        refPath = try c.decode(String.self, forKey: .refPath)
        name = try c.decodeIfPresent(String.self, forKey: .name) ?? refPath
        label = try c.decodeIfPresent(String.self, forKey: .label) ?? name
        file = try c.decodeIfPresent(String.self, forKey: .file) ?? ""
    }

    private enum CodingKeys: String, CodingKey { case refPath, name, label, file }
}

/// Inspected Paperclip node style & provenance summary (`GET /api/dotwork/sessions/<id>/pc/inspect`).
public struct PcInspectedNodeSnapshot: Equatable, Sendable {
    public var virtId: String
    public var sourceId: String?
    public var sourceFile: String?
    /// Display name (`name ?? virtId`).
    public var name: String
    public var kind: String
    public var isReadOnly: Bool
    /// Winning (effective) display value per property.
    public var activeStyles: [String: String]
    /// Authored source text (`rawExpr`) of the winning authored layer per property.
    public var authoredStyles: [String: String]
    /// Entry the node was inspected under (set by the client; `nil` = unknown).
    public var entry: String?
    /// Authored element alias (`name` on the wire), `nil` when unnamed.
    public var authoredName: String?
    public var tag: String?
    public var revision: UInt64
    public var isFallbackPreview: Bool
    public var ownerInstanceVirtId: String?
    public var ownerInstanceSourceId: String?
    public var componentRef: String?
    public var target: String?
    public var modes: [String]
    public var availableModes: [PcAvailableModeOption]
    public var activeVariants: [String]
    public var styleExtends: [String]
    public var textValue: String?
    public var styles: [String: PcEvaluatedValueSnapshot]
    public var propertyStacks: [String: PcPropertyStackSnapshot]
    /// Winning token binding per property (`kt.inkPrimary`).
    public var tokenRefs: [String: String]

    public init(
        virtId: String,
        sourceId: String? = nil,
        sourceFile: String? = nil,
        name: String,
        kind: String = "element",
        isReadOnly: Bool = false,
        activeStyles: [String: String] = [:],
        authoredStyles: [String: String] = [:],
        entry: String? = nil,
        authoredName: String? = nil,
        tag: String? = nil,
        revision: UInt64 = 0,
        isFallbackPreview: Bool = false,
        ownerInstanceVirtId: String? = nil,
        ownerInstanceSourceId: String? = nil,
        componentRef: String? = nil,
        target: String? = nil,
        modes: [String] = [],
        availableModes: [PcAvailableModeOption] = [],
        activeVariants: [String] = [],
        styleExtends: [String] = [],
        textValue: String? = nil,
        styles: [String: PcEvaluatedValueSnapshot] = [:],
        propertyStacks: [String: PcPropertyStackSnapshot] = [:],
        tokenRefs: [String: String] = [:]
    ) {
        self.virtId = virtId
        self.sourceId = sourceId
        self.sourceFile = sourceFile
        self.name = name
        self.kind = kind
        self.isReadOnly = isReadOnly
        self.activeStyles = activeStyles
        self.authoredStyles = authoredStyles
        self.entry = entry
        self.authoredName = authoredName
        self.tag = tag
        self.revision = revision
        self.isFallbackPreview = isFallbackPreview
        self.ownerInstanceVirtId = ownerInstanceVirtId
        self.ownerInstanceSourceId = ownerInstanceSourceId
        self.componentRef = componentRef
        self.target = target
        self.modes = modes
        self.availableModes = availableModes
        self.activeVariants = activeVariants
        self.styleExtends = styleExtends
        self.textValue = textValue
        self.styles = styles
        self.propertyStacks = propertyStacks
        self.tokenRefs = tokenRefs
    }

    /// Whether the node itself declares `property` in its base style (`variantCombo` empty) or in the
    /// matching `style variant` block. `nil` when provenance is unavailable (legacy snapshots).
    public func hasLocalStyleDeclaration(_ property: String, variantCombo: [String] = []) -> Bool? {
        let combo = Set(variantCombo)
        func local(_ kind: String, _ layerCombo: [String]) -> Bool {
            combo.isEmpty ? kind == "baseStyle" : (kind == "variantStyle" && Set(layerCombo) == combo)
        }
        if let stack = propertyStacks[property] {
            return stack.layers.contains { local($0.originKind, $0.variantCombo) }
        }
        if let ev = styles[property] { return local(ev.originKind, ev.variantCombo) }
        if propertyStacks.isEmpty && styles.isEmpty { return nil }
        return false
    }
}

extension PcInspectedNodeSnapshot: Decodable {
    private struct TextWire: Decodable { var value: PcJSONValue? }

    private enum WireKeys: String, CodingKey {
        case virtId, sourceId, sourceFile, kind, tag, name, revision, isReadOnly, isFallbackPreview
        case ownerInstanceVirtId, ownerInstanceSourceId, componentRef, target, modes, availableModes
        case activeVariants, styleExtends, text, styles, propertyStacks
    }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: WireKeys.self)
        let virtId = try c.decode(String.self, forKey: .virtId)
        let wireName = try c.decodeIfPresent(String.self, forKey: .name)
        let styles = try c.decodeIfPresent([String: PcEvaluatedValueSnapshot].self, forKey: .styles) ?? [:]
        let stacks = try c.decodeIfPresent([String: PcPropertyStackSnapshot].self, forKey: .propertyStacks) ?? [:]

        var active: [String: String] = [:]
        var authored: [String: String] = [:]
        var tokens: [String: String] = [:]
        for (prop, ev) in styles {
            active[prop] = ev.displayValue
            if ev.originKind != "propDefault" { authored[prop] = ev.displayValue }
            if let t = ev.tokenRef { tokens[prop] = t }
        }
        for (prop, stack) in stacks {
            guard let win = stack.winningLayer else { continue }
            active[prop] = win.displayValue
            if win.fidelity == "authored" {
                authored[prop] = win.rawExpr ?? win.displayValue
            } else {
                authored.removeValue(forKey: prop)
            }
            if let t = win.tokenRef { tokens[prop] = t }
        }

        self.init(
            virtId: virtId,
            sourceId: try c.decodeIfPresent(String.self, forKey: .sourceId),
            sourceFile: try c.decodeIfPresent(String.self, forKey: .sourceFile),
            name: wireName ?? virtId,
            kind: try c.decodeIfPresent(String.self, forKey: .kind) ?? "element",
            isReadOnly: try c.decodeIfPresent(Bool.self, forKey: .isReadOnly) ?? false,
            activeStyles: active,
            authoredStyles: authored,
            entry: nil,
            authoredName: wireName,
            tag: try c.decodeIfPresent(String.self, forKey: .tag),
            revision: try c.decodeIfPresent(UInt64.self, forKey: .revision) ?? 0,
            isFallbackPreview: try c.decodeIfPresent(Bool.self, forKey: .isFallbackPreview) ?? false,
            ownerInstanceVirtId: try c.decodeIfPresent(String.self, forKey: .ownerInstanceVirtId),
            ownerInstanceSourceId: try c.decodeIfPresent(String.self, forKey: .ownerInstanceSourceId),
            componentRef: try c.decodeIfPresent(String.self, forKey: .componentRef),
            target: try c.decodeIfPresent(String.self, forKey: .target),
            modes: try c.decodeIfPresent([String].self, forKey: .modes) ?? [],
            availableModes: try c.decodeIfPresent([PcAvailableModeOption].self, forKey: .availableModes) ?? [],
            activeVariants: try c.decodeIfPresent([String].self, forKey: .activeVariants) ?? [],
            styleExtends: try c.decodeIfPresent([String].self, forKey: .styleExtends) ?? [],
            textValue: (try c.decodeIfPresent(TextWire.self, forKey: .text))?.value?.cssText,
            styles: styles,
            propertyStacks: stacks,
            tokenRefs: tokens
        )
    }
}

// MARK: - Session handle & status

public struct DotworkServerSessionHandle: Equatable, Sendable {
    public let serverBaseURL: URL
    public let sessionId: String
    public let projectPath: String
    public let title: String
    public let target: String
    public let activePcPath: String?
    public let rev: UInt64

    public init(
        serverBaseURL: URL,
        sessionId: String,
        projectPath: String,
        title: String = "Dotwork Project",
        target: String = "html",
        activePcPath: String? = nil,
        rev: UInt64 = 0
    ) {
        self.serverBaseURL = serverBaseURL
        self.sessionId = sessionId
        self.projectPath = projectPath
        self.title = title
        self.target = target
        self.activePcPath = activePcPath
        self.rev = rev
    }

    /// Pure HTML canvas surface URL (`/api/dotwork/sessions/<id>/surface/<pcPath>`) — zero duplicate web sidebars!
    public func surfaceURL(forPcPath pcPath: String? = nil) -> URL? {
        guard let rel = (pcPath ?? activePcPath), !rel.isEmpty else {
            return studioEmbedURL
        }
        let cleanRel = rel.hasPrefix("/") ? String(rel.dropFirst()) : rel
        var url = serverBaseURL
            .appendingPathComponent("api/dotwork/sessions")
            .appendingPathComponent(sessionId)
            .appendingPathComponent("surface")
        for seg in cleanRel.split(separator: "/") {
            url.appendPathComponent(String(seg))
        }
        return url
    }

    public var studioEmbedURL: URL? {
        var comps = URLComponents(url: serverBaseURL.appendingPathComponent("studio/"), resolvingAgainstBaseURL: false)
        comps?.queryItems = [
            URLQueryItem(name: "session", value: sessionId),
            URLQueryItem(name: "layout", value: "slim"),
            URLQueryItem(name: "chat", value: "hidden"),
        ]
        return comps?.url
    }
}

public enum DotworkServerConnectionStatus: Equatable, Sendable {
    case offline
    case connecting(URL)
    case connected(sessionId: String, serverURL: URL, rev: UInt64)
    case failed(String)
}

public enum DotworkSessionClientError: Error, LocalizedError, Sendable {
    case invalidURL(String)
    case httpError(statusCode: Int, message: String)
    case decodeError(String)
    /// HTTP 200 `{ ok: false, error }` command rejection.
    case commandRejected(String)

    public var errorDescription: String? {
        switch self {
        case .invalidURL(let s): return "Invalid Dotwork server URL: \(s)"
        case .httpError(let code, let msg): return "Dotwork server HTTP \(code): \(msg)"
        case .decodeError(let msg): return "Dotwork session decode error: \(msg)"
        case .commandRejected(let msg): return msg
        }
    }
}

// MARK: - Command / history / live event wire

/// Parsed `{ ok, rev?, restored?, snapshot{ rev, canUndo, canRedo, historyCursor, activePcPath, idRemap } }`.
public struct PcCommandResult: Equatable, Sendable {
    public var rev: UInt64
    public var canUndo: Bool?
    public var canRedo: Bool?
    public var historyCursor: UInt64?
    public var activePcPath: String?
    public var idRemap: [String: String]
    public var restored: Bool

    public init(
        rev: UInt64 = 0,
        canUndo: Bool? = nil,
        canRedo: Bool? = nil,
        historyCursor: UInt64? = nil,
        activePcPath: String? = nil,
        idRemap: [String: String] = [:],
        restored: Bool = false
    ) {
        self.rev = rev
        self.canUndo = canUndo
        self.canRedo = canRedo
        self.historyCursor = historyCursor
        self.activePcPath = activePcPath
        self.idRemap = idRemap
        self.restored = restored
    }

    /// Decodes a command / history response body; throws `commandRejected` on `ok:false`.
    public static func decode(responseData data: Data) throws -> PcCommandResult {
        guard let json = try JSONSerialization.jsonObject(with: data) as? [String: Any] else {
            throw DotworkSessionClientError.decodeError("Command response is not an object")
        }
        if (json["ok"] as? Bool) == false {
            throw DotworkSessionClientError.commandRejected((json["error"] as? String) ?? "Command rejected")
        }
        let snap = (json["snapshot"] as? [String: Any]) ?? [:]
        let rev = (snap["rev"] as? NSNumber)?.uint64Value ?? (json["rev"] as? NSNumber)?.uint64Value ?? 0
        let restored = json["restored"].map { !($0 is NSNull) } ?? false
        return PcCommandResult(
            rev: rev,
            canUndo: snap["canUndo"] as? Bool,
            canRedo: snap["canRedo"] as? Bool,
            historyCursor: (snap["historyCursor"] as? NSNumber)?.uint64Value,
            activePcPath: snap["activePcPath"] as? String,
            idRemap: DotworkSessionWire.idRemap(snap["idRemap"] ?? json["idRemap"]),
            restored: restored
        )
    }
}

public struct PcHistoryStatus: Equatable, Sendable {
    public var canUndo: Bool
    public var canRedo: Bool
    public var rev: UInt64

    public init(canUndo: Bool, canRedo: Bool, rev: UInt64 = 0) {
        self.canUndo = canUndo
        self.canRedo = canRedo
        self.rev = rev
    }
}

/// One `/ws` message: `SessionEvent { seq, sessionId, eventType, rev, payload }` or a
/// `{ type: "ready" | "lagged" }` control frame.
public struct DotworkServerEvent: Equatable, Sendable {
    public var type: String
    public var seq: UInt64?
    public var sessionId: String?
    public var rev: UInt64?
    public var path: String?
    public var streaming: Bool
    public var changedFiles: [String]
    public var idRemap: [String: String]
    public var canUndo: Bool?
    public var canRedo: Bool?
    public var command: String?

    public init(
        type: String,
        seq: UInt64? = nil,
        sessionId: String? = nil,
        rev: UInt64? = nil,
        path: String? = nil,
        streaming: Bool = false,
        changedFiles: [String] = [],
        idRemap: [String: String] = [:],
        canUndo: Bool? = nil,
        canRedo: Bool? = nil,
        command: String? = nil
    ) {
        self.type = type
        self.seq = seq
        self.sessionId = sessionId
        self.rev = rev
        self.path = path
        self.streaming = streaming
        self.changedFiles = changedFiles
        self.idRemap = idRemap
        self.canUndo = canUndo
        self.canRedo = canRedo
        self.command = command
    }

    public static func decode(text: String) -> DotworkServerEvent? {
        guard let obj = try? JSONSerialization.jsonObject(with: Data(text.utf8)) as? [String: Any],
              let type = (obj["eventType"] as? String) ?? (obj["type"] as? String) ?? (obj["event"] as? String)
        else { return nil }
        let payload = (obj["payload"] as? [String: Any]) ?? [:]
        func u64(_ v: Any?) -> UInt64? { (v as? NSNumber)?.uint64Value }
        return DotworkServerEvent(
            type: type,
            seq: u64(obj["seq"]),
            sessionId: obj["sessionId"] as? String,
            rev: u64(obj["rev"]) ?? u64(payload["rev"]),
            path: payload["path"] as? String,
            streaming: (payload["streaming"] as? Bool) ?? false,
            changedFiles: (payload["changedFiles"] as? [String]) ?? [],
            idRemap: DotworkSessionWire.idRemap(payload["idRemap"]),
            canUndo: payload["canUndo"] as? Bool,
            canRedo: payload["canRedo"] as? Bool,
            command: payload["command"] as? String
        )
    }
}

/// Typed request bodies for `POST /api/dotwork/sessions/<id>/command`.
public enum DotworkSessionWire {
    private struct Envelope<P: Encodable>: Encodable {
        let command: String
        let params: P
        let origin: String
        let expectedRev: UInt64?
    }

    /// `{ command: "pc.mutate", params: { path, ops, label? }, origin, expectedRev? }`.
    public static func pcMutateCommandBody(
        _ request: NativePcMutationRequest,
        origin: String = "designer",
        expectedRev: UInt64? = nil
    ) throws -> Data {
        let enc = JSONEncoder()
        enc.outputFormatting = [.sortedKeys]
        var req = request
        req.path = PcPath.normalize(req.path)
        return try enc.encode(Envelope(command: "pc.mutate", params: req, origin: origin, expectedRev: expectedRev))
    }

    /// `{ command: "pc.selectEntry", params: { path } }`.
    public static func selectEntryCommandBody(path: String, origin: String = "designer") throws -> Data {
        struct P: Encodable { let path: String }
        return try JSONEncoder().encode(
            Envelope(command: "pc.selectEntry", params: P(path: PcPath.normalize(path)), origin: origin, expectedRev: nil)
        )
    }

    static func idRemap(_ raw: Any?) -> [String: String] {
        if let dict = raw as? [String: String] { return dict }
        if let pairs = raw as? [[String]] {
            var out: [String: String] = [:]
            for p in pairs where p.count == 2 { out[p[0]] = p[1] }
            return out
        }
        return [:]
    }
}

// MARK: - Client

/// Pure Foundation (`URLSession` + `URLSessionWebSocketTask`) client for `dotwork-server`.
/// Zero `WebKit`, Swift 6 `Sendable`, lives strictly inside `NativeStudioSideEffectEngine`.
public final class DotworkSessionClient: @unchecked Sendable {
    public let serverBaseURL: URL
    private let urlSession: URLSession
    private let lock = NSLock()
    private var activeWebSocketTask: URLSessionWebSocketTask?
    private var receiveTask: Task<Void, Never>?

    public init(serverBaseURL: URL, urlSession: URLSession = .shared) {
        self.serverBaseURL = serverBaseURL
        self.urlSession = urlSession
    }

    deinit {
        disconnect()
    }

    private func sessionURL(_ sessionId: String, _ suffix: String) -> URL {
        let encodedId = sessionId.addingPercentEncoding(withAllowedCharacters: .urlPathAllowed) ?? sessionId
        var url = serverBaseURL.appendingPathComponent("api/dotwork/sessions").appendingPathComponent(encodedId)
        for seg in suffix.split(separator: "/") { url.appendPathComponent(String(seg)) }
        return url
    }

    private func checked(_ data: Data, _ response: URLResponse) throws -> Data {
        guard let http = response as? HTTPURLResponse else {
            throw DotworkSessionClientError.httpError(statusCode: -1, message: "Non-HTTP response")
        }
        guard (200..<300).contains(http.statusCode) else {
            throw DotworkSessionClientError.httpError(statusCode: http.statusCode, message: String(data: data, encoding: .utf8) ?? "")
        }
        if let obj = try? JSONSerialization.jsonObject(with: data) as? [String: Any], (obj["ok"] as? Bool) == false {
            throw DotworkSessionClientError.commandRejected((obj["error"] as? String) ?? "Request rejected")
        }
        return data
    }

    private func post(_ url: URL, body: Data) async throws -> Data {
        var req = URLRequest(url: url)
        req.httpMethod = "POST"
        req.setValue("application/json", forHTTPHeaderField: "Content-Type")
        req.httpBody = body
        let (data, response) = try await urlSession.data(for: req)
        return try checked(data, response)
    }

    /// Opens or attaches to a live `dotwork-server` session (`POST /api/dotwork/sessions` with `sourcePath`).
    public func openSession(projectPath: String) async throws -> DotworkServerSessionHandle {
        let url = serverBaseURL.appendingPathComponent("api/dotwork/sessions")
        let data = try await post(url, body: try JSONSerialization.data(withJSONObject: ["sourcePath": projectPath]))
        guard let json = try JSONSerialization.jsonObject(with: data) as? [String: Any] else {
            throw DotworkSessionClientError.decodeError("Invalid session open response")
        }
        let snap = (json["snapshot"] as? [String: Any]) ?? json
        guard let sessionId = (json["sessionId"] as? String) ?? (snap["sessionId"] as? String) ?? (snap["id"] as? String) else {
            throw DotworkSessionClientError.decodeError("Missing session id in server response")
        }
        let rev = (json["rev"] as? NSNumber)?.uint64Value ?? (snap["rev"] as? NSNumber)?.uint64Value ?? 0
        let target = (snap["targetId"] as? String) ?? (snap["engine"] as? String) ?? "html"
        let title = (snap["title"] as? String) ?? URL(fileURLWithPath: projectPath).deletingPathExtension().lastPathComponent
        return DotworkServerSessionHandle(
            serverBaseURL: serverBaseURL,
            sessionId: sessionId,
            projectPath: projectPath,
            title: title,
            target: target,
            activePcPath: (snap["activePcPath"] as? String).map(PcPath.normalize),
            rev: rev
        )
    }

    /// Lists all Paperclip `.pc` files in the session (`GET /api/dotwork/sessions/<id>/pc`).
    public func fetchPcFiles(sessionId: String) async throws -> [PcFileEntry] {
        let (data, response) = try await urlSession.data(from: sessionURL(sessionId, "pc"))
        struct Listing: Decodable { let entries: [PcFileEntry] }
        return try JSONDecoder().decode(Listing.self, from: try checked(data, response)).entries
    }

    /// Fetches the canonical Paperclip LiveView layer tree (`GET /api/dotwork/live/sessions/<id>/pc-tree`).
    public func fetchPcTree(sessionId: String, entry: String? = nil) async throws -> PcLayerTreeSnapshot {
        let encodedId = sessionId.addingPercentEncoding(withAllowedCharacters: .urlPathAllowed) ?? sessionId
        var base = serverBaseURL
            .appendingPathComponent("api/dotwork/live/sessions")
            .appendingPathComponent(encodedId)
            .appendingPathComponent("pc-tree")
        if let entry, !entry.isEmpty, var comps = URLComponents(url: base, resolvingAgainstBaseURL: false) {
            comps.queryItems = [URLQueryItem(name: "entry", value: PcPath.normalize(entry))]
            if let withQuery = comps.url { base = withQuery }
        }
        let (raw, response) = try await urlSession.data(from: base)
        let data = try checked(raw, response)
        if let root = try JSONSerialization.jsonObject(with: data) as? [String: Any],
           let inner = root["value"] ?? root["tree"] {
            let innerData = try JSONSerialization.data(withJSONObject: inner)
            return try JSONDecoder().decode(PcLayerTreeSnapshot.self, from: innerData)
        }
        return try JSONDecoder().decode(PcLayerTreeSnapshot.self, from: data)
    }

    /// Inspects one node (`GET .../pc/inspect?entry=&virtId=&variants=a,b`) with full provenance.
    public func inspectPcNode(
        sessionId: String,
        path: String,
        virtId: String,
        activeVariants: [String] = []
    ) async throws -> PcInspectedNodeSnapshot {
        let base = sessionURL(sessionId, "pc/inspect")
        var comps = URLComponents(url: base, resolvingAgainstBaseURL: false)
        var items = [
            URLQueryItem(name: "entry", value: PcPath.normalize(path)),
            URLQueryItem(name: "virtId", value: virtId),
        ]
        if !activeVariants.isEmpty {
            items.append(URLQueryItem(name: "variants", value: activeVariants.joined(separator: ",")))
        }
        comps?.queryItems = items
        guard let url = comps?.url else { throw DotworkSessionClientError.invalidURL(base.absoluteString) }
        let (raw, response) = try await urlSession.data(from: url)
        var node = try Self.decodeInspectResponse(try checked(raw, response))
        node.entry = PcPath.normalize(path)
        return node
    }

    /// Decodes `{ ok, inspected }` into the typed snapshot.
    public static func decodeInspectResponse(_ data: Data) throws -> PcInspectedNodeSnapshot {
        struct Envelope: Decodable { let inspected: PcInspectedNodeSnapshot? }
        guard let node = try JSONDecoder().decode(Envelope.self, from: data).inspected else {
            throw DotworkSessionClientError.decodeError("Missing inspected payload")
        }
        return node
    }

    /// Dispatches a workspace command and returns the parsed result; throws on `ok:false`.
    public func dispatchCommandResult(sessionId: String, body: Data) async throws -> PcCommandResult {
        try PcCommandResult.decode(responseData: try await post(sessionURL(sessionId, "command"), body: body))
    }

    /// Dispatches a canonical workspace command (`POST /api/dotwork/sessions/<id>/command`).
    @discardableResult
    public func dispatchCommand(
        sessionId: String,
        command: String,
        paramsJSON: Data = Data("{}".utf8),
        expectedRev: UInt64? = nil
    ) async throws -> UInt64 {
        let paramsObj = (try? JSONSerialization.jsonObject(with: paramsJSON)) ?? [String: Any]()
        var body: [String: Any] = ["command": command, "params": paramsObj, "origin": "designer"]
        if let expectedRev { body["expectedRev"] = expectedRev }
        let result = try await dispatchCommandResult(
            sessionId: sessionId,
            body: try JSONSerialization.data(withJSONObject: body)
        )
        return result.rev
    }

    /// Applies one atomic typed `pc.mutate` transaction.
    public func mutatePc(sessionId: String, request: NativePcMutationRequest) async throws -> PcCommandResult {
        try await dispatchCommandResult(sessionId: sessionId, body: try DotworkSessionWire.pcMutateCommandBody(request))
    }

    /// Legacy convenience: one `setElementStyleDecl` (empty value -> `removeElementStyleDecl`).
    @discardableResult
    public func mutatePcStyle(
        sessionId: String,
        path: String,
        elementId: String,
        property: String,
        value: String
    ) async throws -> UInt64 {
        let op: PcMutationOp = PcExpr.parseInspectorInput(value).map {
            .setElementStyleDecl(elementId: elementId, variantCombo: [], property: property, value: $0)
        } ?? .removeElementStyleDecl(elementId: elementId, variantCombo: [], property: property)
        return try await mutatePc(sessionId: sessionId, request: NativePcMutationRequest(path: path, ops: [op])).rev
    }

    /// `pc.selectEntry` (moves the server's active entry).
    public func selectPcEntry(sessionId: String, path: String) async throws -> PcCommandResult {
        try await dispatchCommandResult(sessionId: sessionId, body: try DotworkSessionWire.selectEntryCommandBody(path: path))
    }

    /// `POST /history/undo`.
    public func undo(sessionId: String) async throws -> PcCommandResult {
        try PcCommandResult.decode(responseData: try await post(sessionURL(sessionId, "history/undo"), body: Data("{}".utf8)))
    }

    /// `POST /history/redo`.
    public func redo(sessionId: String) async throws -> PcCommandResult {
        try PcCommandResult.decode(responseData: try await post(sessionURL(sessionId, "history/redo"), body: Data("{}".utf8)))
    }

    /// `GET /history` -> `{ ok, history: { rev, cursor, canUndo, canRedo } }`.
    public func fetchHistory(sessionId: String) async throws -> PcHistoryStatus {
        let (raw, response) = try await urlSession.data(from: sessionURL(sessionId, "history"))
        let data = try checked(raw, response)
        guard let root = try JSONSerialization.jsonObject(with: data) as? [String: Any],
              let hist = root["history"] as? [String: Any] else {
            throw DotworkSessionClientError.decodeError("Missing history payload")
        }
        return PcHistoryStatus(
            canUndo: (hist["canUndo"] as? Bool) ?? false,
            canRedo: (hist["canRedo"] as? Bool) ?? false,
            rev: (hist["rev"] as? NSNumber)?.uint64Value ?? 0
        )
    }

    /// Subscribes to typed live server events over `/api/dotwork/sessions/<id>/ws`.
    public func connectWebSocket(
        sessionId: String,
        onEvent: @escaping @Sendable (DotworkServerEvent) -> Void
    ) {
        disconnect()
        var comps = URLComponents(url: serverBaseURL, resolvingAgainstBaseURL: false)
        comps?.scheme = (serverBaseURL.scheme?.lowercased() == "https") ? "wss" : "ws"
        let encodedId = sessionId.addingPercentEncoding(withAllowedCharacters: .urlPathAllowed) ?? sessionId
        comps?.path = "/api/dotwork/sessions/\(encodedId)/ws"
        guard let wsURL = comps?.url else { return }

        let task = urlSession.webSocketTask(with: wsURL)
        lock.withLock { activeWebSocketTask = task }
        task.resume()

        let reader = Task {
            while !Task.isCancelled {
                do {
                    let message = try await task.receive()
                    let text: String?
                    switch message {
                    case .string(let s): text = s
                    case .data(let d): text = String(data: d, encoding: .utf8)
                    @unknown default: text = nil
                    }
                    if let text, let ev = DotworkServerEvent.decode(text: text) {
                        onEvent(ev)
                    }
                } catch {
                    break
                }
            }
        }
        lock.withLock { receiveTask = reader }
    }

    /// Legacy event-type-only subscription.
    public func connectWebSocket(
        sessionId: String,
        onEventType: @escaping @Sendable (String) -> Void
    ) {
        connectWebSocket(sessionId: sessionId, onEvent: { onEventType($0.type) })
    }

    public func disconnect() {
        let (ws, reader) = lock.withLock { () -> (URLSessionWebSocketTask?, Task<Void, Never>?) in
            let w = activeWebSocketTask
            let r = receiveTask
            activeWebSocketTask = nil
            receiveTask = nil
            return (w, r)
        }
        reader?.cancel()
        ws?.cancel(with: .normalClosure, reason: nil)
    }
}
