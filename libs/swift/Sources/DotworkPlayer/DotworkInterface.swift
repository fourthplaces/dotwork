import Foundation

public enum DotworkError: Error, LocalizedError, Sendable {
    case invalidBundle(String)
    case unsupportedRuntime(String)
    case ffi(String)
    case metalUnavailable
    case shaderCompile(String)
    case render(String)

    public var errorDescription: String? {
        switch self {
        case .invalidBundle(let msg): return msg
        case .unsupportedRuntime(let msg): return msg
        case .ffi(let msg): return msg
        case .metalUnavailable: return "Metal device is unavailable."
        case .shaderCompile(let msg): return msg
        case .render(let msg): return msg
        }
    }
}

/// Arbitrary JSON value for typed Dotwork params and overrides.
public enum DotworkValue: Codable, Equatable, Sendable {
    case null
    case bool(Bool)
    case number(Double)
    case string(String)
    case array([DotworkValue])
    case object([String: DotworkValue])

    public init(from decoder: Decoder) throws {
        let c = try decoder.singleValueContainer()
        if c.decodeNil() {
            self = .null
        } else if let b = try? c.decode(Bool.self) {
            self = .bool(b)
        } else if let n = try? c.decode(Double.self) {
            self = .number(n)
        } else if let s = try? c.decode(String.self) {
            self = .string(s)
        } else if let a = try? c.decode([DotworkValue].self) {
            self = .array(a)
        } else if let o = try? c.decode([String: DotworkValue].self) {
            self = .object(o)
        } else {
            throw DecodingError.dataCorruptedError(in: c, debugDescription: "Unsupported JSON value")
        }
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

    public var doubleValue: Double? {
        if case .number(let n) = self { return n }
        return nil
    }

    public var stringValue: String? {
        if case .string(let s) = self { return s }
        return nil
    }

    public var boolValue: Bool? {
        if case .bool(let b) = self { return b }
        return nil
    }
}

public struct DotworkOptions: Codable, Sendable {
    public var allowOutsideSweet: Bool
    public var maxScale: Double
    public var historySecs: Double?

    public init(allowOutsideSweet: Bool = false, maxScale: Double = 2.0, historySecs: Double? = nil) {
        self.allowOutsideSweet = allowOutsideSweet
        self.maxScale = maxScale
        self.historySecs = historySecs
    }
}

public struct DotworkSpring: Sendable, Equatable {
    public var duration: Double
    public var bounce: Double

    public init(duration: Double = 0.55, bounce: Double = 0.0) {
        self.duration = duration
        self.bounce = bounce
    }

    public static let smooth = DotworkSpring(duration: 0.55, bounce: 0.0)
    public static let snappy = DotworkSpring(duration: 0.35, bounce: 0.15)
    public static let bouncy = DotworkSpring(duration: 0.60, bounce: 0.35)
}

public struct DotworkTransition: Sendable, Equatable {
    public var durationSecs: Double
    public var curve: String
    public var mode: String

    public init(durationSecs: Double = 0.55, curve: String = "spring(0)", mode: String = "auto") {
        self.durationSecs = durationSecs
        self.curve = curve
        self.mode = mode
    }

    public static func spring(_ spring: DotworkSpring) -> DotworkTransition {
        DotworkTransition(durationSecs: spring.duration, curve: "spring(\(spring.bounce))", mode: "auto")
    }

    public static let cut = DotworkTransition(durationSecs: 0, curve: "linear", mode: "cut")

    func toJSONString() -> String {
        let obj: [String: Any] = [
            "duration_secs": durationSecs,
            "curve": curve,
            "mode": mode,
        ]
        guard let data = try? JSONSerialization.data(withJSONObject: obj),
              let str = String(data: data, encoding: .utf8) else {
            return "{}"
        }
        return str
    }
}

public struct DotworkPreflight: Codable, Sendable {
    public struct PosterRef: Codable, Sendable {
        public let key: String
        public let mimeType: String?
        public let chunk: String?
        public let bytes: UInt64?
    }

    public let playable: Bool
    public let required: [String]
    public let declared: Bool
    public let missing: [String]
    public let poster: PosterRef?
}

public struct DotworkParam: Codable, Sendable, Identifiable {
    public let id: String
    public let label: String?
    public let group: String?
    public let kind: String
    public var type: String { kind }
    public let min: Double?
    public let max: Double?
    public let step: Double?
    public let `default`: DotworkValue?
    public let sweet: [DotworkValue]?
    public let options: [String]?
    public let hidden: Bool?

    enum CodingKeys: String, CodingKey {
        case id, label, group, kind, type, min, max, step, `default`, sweet, options, hidden
    }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        self.id = try c.decode(String.self, forKey: .id)
        self.label = try c.decodeIfPresent(String.self, forKey: .label)
        self.group = try c.decodeIfPresent(String.self, forKey: .group)
        self.kind = try c.decodeIfPresent(String.self, forKey: .kind)
            ?? (try c.decodeIfPresent(String.self, forKey: .type))
            ?? "number"
        self.min = try c.decodeIfPresent(Double.self, forKey: .min)
        self.max = try c.decodeIfPresent(Double.self, forKey: .max)
        self.step = try c.decodeIfPresent(Double.self, forKey: .step)
        self.default = try c.decodeIfPresent(DotworkValue.self, forKey: .default)
        self.sweet = try c.decodeIfPresent([DotworkValue].self, forKey: .sweet)
        self.options = try c.decodeIfPresent([String].self, forKey: .options)
        self.hidden = try c.decodeIfPresent(Bool.self, forKey: .hidden)
    }

    public func encode(to encoder: Encoder) throws {
        var c = encoder.container(keyedBy: CodingKeys.self)
        try c.encode(id, forKey: .id)
        try c.encodeIfPresent(label, forKey: .label)
        try c.encodeIfPresent(group, forKey: .group)
        try c.encode(kind, forKey: .kind)
        try c.encodeIfPresent(min, forKey: .min)
        try c.encodeIfPresent(max, forKey: .max)
        try c.encodeIfPresent(step, forKey: .step)
        try c.encodeIfPresent(`default`, forKey: .default)
        try c.encodeIfPresent(sweet, forKey: .sweet)
        try c.encodeIfPresent(options, forKey: .options)
        try c.encodeIfPresent(hidden, forKey: .hidden)
    }
}

public struct DotworkRole: Codable, Sendable, Identifiable {
    public var id: String { role }
    public let role: String
    public let label: String?
}

public struct DotworkSlot: Codable, Sendable, Identifiable {
    public let id: String
    public let label: String?
    public let kind: String?
}

public struct DotworkScene: Codable, Sendable, Identifiable {
    public let id: String
    public let label: String?
}

public struct DotworkDriver: Codable, Sendable, Identifiable {
    public let id: String
    public let label: String?
    public let kind: String?
}

public struct DotworkCue: Codable, Sendable, Identifiable {
    public let id: String
    public let label: String?
}

public struct DotworkStateLayer: Codable, Sendable, Identifiable {
    public let id: String
    public let label: String?
    public let states: [String]
    public let initial: String?
}

public struct DotworkInterface: Codable, Sendable {
    public let runtimeClass: String?
    public let skinHash: String?
    public let params: [DotworkParam]
    public let roles: [DotworkRole]
    public let slots: [DotworkSlot]
    public let scenes: [DotworkScene]
    public let drivers: [DotworkDriver]
    public let cues: [DotworkCue]
    public let layers: [DotworkStateLayer]?

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        self.runtimeClass = try c.decodeIfPresent(String.self, forKey: .runtimeClass)
        self.skinHash = try c.decodeIfPresent(String.self, forKey: .skinHash)
        self.params = try c.decodeIfPresent([DotworkParam].self, forKey: .params) ?? []
        self.roles = try c.decodeIfPresent([DotworkRole].self, forKey: .roles) ?? []
        self.slots = try c.decodeIfPresent([DotworkSlot].self, forKey: .slots) ?? []
        self.scenes = try c.decodeIfPresent([DotworkScene].self, forKey: .scenes) ?? []
        self.drivers = try c.decodeIfPresent([DotworkDriver].self, forKey: .drivers) ?? []
        self.cues = try c.decodeIfPresent([DotworkCue].self, forKey: .cues) ?? []
        self.layers = try c.decodeIfPresent([DotworkStateLayer].self, forKey: .layers)
    }
}

public struct DotworkPassOutput: Codable, Sendable {
    public let id: String
    public let format: String
    public let scale: Double
    public let colorSpace: String
}

public struct DotworkPassFeedback: Codable, Sendable {
    public let onResize: String
    public let warmupFrames: UInt32
}

public struct DotworkPassInputSource: Codable, Sendable {
    public let kind: String
    public let passIndex: Int?
    public let pass: String?
    public let port: String?
    public let slot: String?
}

public struct DotworkPassInput: Codable, Sendable {
    public let port: String
    public let textureSlot: UInt32?
    public let source: DotworkPassInputSource
}

public struct DotworkPassInfo: Codable, Sendable, Identifiable {
    public let id: String
    public let node: String
    public let module: String
    public let shaderKey: String
    public let output: DotworkPassOutput
    public let feedback: DotworkPassFeedback?
    public let inputs: [DotworkPassInput]
    public let frameLayoutBytes: Int
    public let frameOffset: Int?
    public let frameLen: Int?
    public let paramsOffset: Int?
    public let paramsLen: Int?
    public let metalMsl: String?
    public let glslEs300: String?
    public let wgsl: String?
}

public struct DotworkPassesResponse: Codable, Sendable {
    public let arenaLen: Int?
    public let passes: [DotworkPassInfo]
}

public struct DotworkMediaAsset: Codable, Sendable {
    public struct Use: Codable, Sendable {
        public let use: String
        public let slot: String?
        public let module: String?
    }

    public let key: String
    public let mimeType: String
    public let hash: String?
    public let chunk: String?
    public let inline: Bool
    public let bytes: UInt64?
    public let preload: String
    public let scene: String?
    public let uses: [Use]
}

public struct DotworkEvent: Codable, Sendable {
    public let type: String
    public let id: String
    public let source: String?

    public init(type: String, id: String, source: String? = nil) {
        self.type = type
        self.id = id
        self.source = source
    }
}

public struct DotworkRollResult: Codable, Sendable {
    public let seed: String
    public let values: [String: DotworkValue]
}
