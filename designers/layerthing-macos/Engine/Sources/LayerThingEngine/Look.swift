import Foundation

/// A look: one idea, its dials, states, inputs and outputs. Read from `look.json`.
/// See docs/CONTRACT.md.
public struct Look: Codable, Hashable, Sendable {
    public var format: String = "layerthing.look"
    public var version: Int = 1
    public var name: String
    public var about: String?
    public var outputs: [LookOutput]
    public var dials: [DialSpec]
    public var inputs: [InputSpec]?
    public var states: [StateSpec]?
    public var transitions: [TransitionSpec]?
    public var layers: [LayerSpec]?
    /// Size preset ids the look prefers, best first. Read from `sizes`, or from its older name `presets`.
    public var presets: [String]?

    public init(name: String, about: String? = nil, outputs: [LookOutput], dials: [DialSpec]) {
        self.name = name
        self.about = about
        self.outputs = outputs
        self.dials = dials
    }

    enum CodingKeys: String, CodingKey {
        case format, version, name, about, outputs, dials, inputs, states, transitions, layers, sizes, presets
    }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        format = try c.decodeIfPresent(String.self, forKey: .format) ?? "layerthing.look"
        version = try c.decodeIfPresent(Int.self, forKey: .version) ?? 1
        name = try c.decode(String.self, forKey: .name)
        about = try c.decodeIfPresent(String.self, forKey: .about)
        outputs = try c.decode([LookOutput].self, forKey: .outputs)
        dials = try c.decode([DialSpec].self, forKey: .dials)
        inputs = try c.decodeIfPresent([InputSpec].self, forKey: .inputs)
        states = try c.decodeIfPresent([StateSpec].self, forKey: .states)
        transitions = try c.decodeIfPresent([TransitionSpec].self, forKey: .transitions)
        layers = try c.decodeIfPresent([LayerSpec].self, forKey: .layers)
        presets = try c.decodeIfPresent([String].self, forKey: .sizes) ?? c.decodeIfPresent([String].self, forKey: .presets)
    }

    public func encode(to encoder: Encoder) throws {
        var c = encoder.container(keyedBy: CodingKeys.self)
        try c.encode(format, forKey: .format)
        try c.encode(version, forKey: .version)
        try c.encode(name, forKey: .name)
        try c.encodeIfPresent(about, forKey: .about)
        try c.encode(outputs, forKey: .outputs)
        try c.encode(dials, forKey: .dials)
        try c.encodeIfPresent(inputs, forKey: .inputs)
        try c.encodeIfPresent(states, forKey: .states)
        try c.encodeIfPresent(transitions, forKey: .transitions)
        try c.encodeIfPresent(layers, forKey: .layers)
        try c.encodeIfPresent(presets, forKey: .sizes)
    }

    public func output(_ kind: OutputKind?) -> LookOutput? {
        guard let kind else { return outputs.first }
        return outputs.first { $0.kind == kind }
    }

    public func dial(_ id: String) -> DialSpec? { dials.first { $0.id == id } }
}

public enum OutputKind: String, Codable, Hashable, Sendable, CaseIterable {
    case web, metal, webgl2, webgpu, react
}

public struct LookOutput: Codable, Hashable, Sendable {
    public var kind: OutputKind
    /// Path to the entry file, relative to the look folder.
    public var entry: String
    /// Spice names, prepended in order (Metal) or served under `_spices/` (web).
    public var spices: [String]?

    public init(kind: OutputKind, entry: String, spices: [String]? = nil) {
        self.kind = kind
        self.entry = entry
        self.spices = spices
    }
}

public enum DialType: String, Codable, Hashable, Sendable {
    case number, color, bool, choice, seed
}

public struct DialSpec: Codable, Hashable, Sendable, Identifiable {
    public var id: String
    public var label: String?
    public var type: DialType
    public var min: Double?
    public var max: Double?
    public var step: Double?
    public var `default`: JSONValue
    /// Where a roll lands. number: [lo, hi]; color: list of hex; choice: list of options.
    public var sweet: [JSONValue]?
    public var options: [String]?
    public var group: String?
    /// "live" (default), "rebake", or a word the look explains.
    public var cost: String?
    public var hidden: Bool?
    /// One line on what the dial does, shown as the help tag on its name.
    public var help: String?

    public init(id: String, label: String? = nil, type: DialType, min: Double? = nil, max: Double? = nil,
                step: Double? = nil, default value: JSONValue, sweet: [JSONValue]? = nil,
                options: [String]? = nil, group: String? = nil, cost: String? = nil, hidden: Bool? = nil,
                help: String? = nil) {
        self.id = id
        self.label = label
        self.type = type
        self.min = min
        self.max = max
        self.step = step
        self.default = value
        self.sweet = sweet
        self.options = options
        self.group = group
        self.cost = cost
        self.hidden = hidden
        self.help = help
    }

    /// Defaults to the id in sentence case, like inputs, states and layers.
    public var displayLabel: String { label ?? LabelText.fromID(id) }
    public var isLive: Bool { cost == nil || cost == "live" }
}

public struct InputSpec: Codable, Hashable, Sendable {
    public var id: String
    public var kind: InputKind
    /// Shown in the panel. Defaults to the id with its first letter capitalized.
    public var label: String?
    public var optional: Bool?
    public var options: [String]?
    /// Number inputs only. Missing means 0 to 1.
    public var min: Double?
    public var max: Double?

    public var displayLabel: String { label ?? LabelText.fromID(id) }
}

/// What kind of input a look takes. Written as its string on disk ("trigger"); a kind this build doesn't
/// know reads as `unknown` with its text, so the file still opens and the validator can name it.
public enum InputKind: Hashable, Sendable, Codable, CustomStringConvertible {
    case image, number, choice, trigger, bool
    case unknown(String)

    /// Every kind this build knows, in the order the validator lists them.
    public static let known: [InputKind] = [.image, .number, .choice, .trigger, .bool]

    public init(_ text: String) {
        self = Self.known.first { $0.text == text } ?? .unknown(text)
    }

    /// The kind as look.json writes it.
    public var text: String {
        switch self {
        case .image: "image"
        case .number: "number"
        case .choice: "choice"
        case .trigger: "trigger"
        case .bool: "bool"
        case .unknown(let text): text
        }
    }

    public var description: String { text }

    public init(from decoder: Decoder) throws {
        self.init(try decoder.singleValueContainer().decode(String.self))
    }

    public func encode(to encoder: Encoder) throws {
        var c = encoder.singleValueContainer()
        try c.encode(text)
    }
}

/// A stored set of dial values. Can cover just some of the dials.
public struct StateSpec: Codable, Hashable, Sendable {
    public var id: String
    /// Shown in the panel. Defaults to the id with its first letter capitalized.
    public var label: String?
    public var layer: String?
    public var values: [String: JSONValue]
}

public struct TransitionSpec: Codable, Hashable, Sendable {
    public var from: String          // state id, or "*"
    public var to: String
    public var layer: String?
    public var duration: Double?     // seconds; 0 or missing jumps
    public var curve: String?        // "linear", "easeInOut", "cubic(x1,y1,x2,y2)", "spring(...)"
    public var when: String?         // condition on inputs, e.g. "tap", "theme == purple"
    public var interruptible: Bool?
}

/// A separate state machine that owns some dials and runs at the same time as others.
public struct LayerSpec: Codable, Hashable, Sendable {
    public var id: String
    /// Shown in the panel. Defaults to the id with its first letter capitalized.
    public var label: String?
    public var dials: [String]
    public var initial: String?
    /// A number input that blends between states directly (scroll), with no clock.
    public var blend: BlendSpec?
}

public struct BlendSpec: Codable, Hashable, Sendable {
    public var input: String
    /// State id at each input value, e.g. [[0, "closed"], [1, "open"]].
    public var stops: [[JSONValue]]
}

extension StateSpec {
    public var displayLabel: String { label ?? LabelText.fromID(id) }
}

extension LayerSpec {
    public var displayLabel: String { label ?? LabelText.fromID(id) }
}

public enum LabelText {
    /// "scroll" → "Scroll", "ink_weight" → "Ink weight". Sentence case, per Apple's rules for labels.
    public static func fromID(_ id: String) -> String {
        let spaced = id.replacingOccurrences(of: "_", with: " ")
        guard let first = spaced.first else { return id }
        return first.uppercased() + spaced.dropFirst()
    }
}
