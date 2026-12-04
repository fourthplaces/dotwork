import Foundation

/// A look: one idea with its dials, inputs, states and the outputs that draw it. Read from `look.json`;
/// see "look.json" in docs/CONTRACT.md.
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
    /// Size preset ids the look prefers, best first. Written as `sizes`; `presets` is the older name and
    /// still reads, losing to `sizes` when a file has both.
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
        let keyed = try decoder.container(keyedBy: CodingKeys.self)
        name = try keyed.decode(String.self, forKey: .name)
        outputs = try keyed.decode([LookOutput].self, forKey: .outputs)
        dials = try keyed.decode([DialSpec].self, forKey: .dials)
        format = try keyed.decodeIfPresent(String.self, forKey: .format) ?? "layerthing.look"
        version = try keyed.decodeIfPresent(Int.self, forKey: .version) ?? 1
        about = try keyed.decodeIfPresent(String.self, forKey: .about)
        inputs = try keyed.decodeIfPresent([InputSpec].self, forKey: .inputs)
        states = try keyed.decodeIfPresent([StateSpec].self, forKey: .states)
        transitions = try keyed.decodeIfPresent([TransitionSpec].self, forKey: .transitions)
        layers = try keyed.decodeIfPresent([LayerSpec].self, forKey: .layers)
        if let sizes = try keyed.decodeIfPresent([String].self, forKey: .sizes) {
            presets = sizes
        } else {
            presets = try keyed.decodeIfPresent([String].self, forKey: .presets)
        }
    }

    public func encode(to encoder: Encoder) throws {
        var keyed = encoder.container(keyedBy: CodingKeys.self)
        try keyed.encode(format, forKey: .format)
        try keyed.encode(version, forKey: .version)
        try keyed.encode(name, forKey: .name)
        try keyed.encodeIfPresent(about, forKey: .about)
        try keyed.encode(outputs, forKey: .outputs)
        try keyed.encode(dials, forKey: .dials)
        try keyed.encodeIfPresent(inputs, forKey: .inputs)
        try keyed.encodeIfPresent(states, forKey: .states)
        try keyed.encodeIfPresent(transitions, forKey: .transitions)
        try keyed.encodeIfPresent(layers, forKey: .layers)
        // Always under the current name.
        try keyed.encodeIfPresent(presets, forKey: .sizes)
    }

    /// The output of a kind, or with no kind the first output.
    public func output(_ kind: OutputKind?) -> LookOutput? {
        guard let kind else { return outputs.first }
        return outputs.first(where: { $0.kind == kind })
    }

    public func dial(_ id: String) -> DialSpec? { dials.first(where: { $0.id == id }) }
}

/// One way to draw a look. In the app every kind but `metal` shows in a web view.
public enum OutputKind: String, Codable, Hashable, Sendable, CaseIterable {
    case web, metal, webgl2, webgpu, react
}

public struct LookOutput: Codable, Hashable, Sendable {
    public var kind: OutputKind
    /// The entry file, relative to the look folder.
    public var entry: String
    /// Spice names. A Metal output's spices are pasted in, in order, before its code.
    public var spices: [String]?
    /// Metal outputs only: `true` redraws on every display frame while the canvas is live, so `LTFrame.time`
    /// animates the look by itself. Missing (or `false`) draws on demand. Other kinds ignore it.
    public var continuous: Bool?

    public init(kind: OutputKind, entry: String, spices: [String]? = nil, continuous: Bool? = nil) {
        self.kind = kind
        self.entry = entry
        self.spices = spices
        self.continuous = continuous
    }

    /// Redraws every display frame while live: a Metal output with `continuous: true`.
    public var drawsContinuously: Bool { kind == .metal && continuous == true }
}

public enum DialType: String, Codable, Hashable, Sendable {
    case number, color, bool, choice, seed
}

/// A named value to fiddle with: its type, range, default and where a roll lands.
public struct DialSpec: Codable, Hashable, Sendable, Identifiable {
    public var id: String
    public var label: String?
    public var type: DialType
    public var min: Double?
    public var max: Double?
    public var step: Double?
    public var `default`: JSONValue
    /// The sweet spot. number: [lo, hi]; color: hex colours to pick from; choice: options to pick from.
    public var sweet: [JSONValue]?
    public var options: [String]?
    public var group: String?
    /// "live" (the default), "rebake", or any word the look explains in `about`.
    public var cost: String?
    public var hidden: Bool?
    /// One line on what the dial does: the help tag on its name in the Dials pane.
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

    /// The label, or the id in sentence case.
    public var displayLabel: String { label ?? LabelText.fromID(id) }

    /// Changing it costs only a redraw.
    public var isLive: Bool { (cost ?? "live") == "live" }
}

/// A value the host sets: a tap, a scroll position, a theme.
public struct InputSpec: Codable, Hashable, Sendable {
    public var id: String
    public var kind: InputKind
    /// Shown in the States section. Defaults to the id in sentence case.
    public var label: String?
    public var optional: Bool?
    public var options: [String]?
    /// Number inputs only. Missing means 0 to 1.
    public var min: Double?
    public var max: Double?

    public var displayLabel: String { label ?? LabelText.fromID(id) }
}

/// The kind of an input, written as a word in look.json. A word this build doesn't know reads as
/// `unknown` carrying the word, so the file still opens and the validator can name it.
public enum InputKind: Hashable, Sendable, Codable, CustomStringConvertible {
    case image, number, choice, trigger, bool
    case unknown(String)

    /// Every kind this build knows, in the order the validator lists them.
    public static let known: [InputKind] = [.image, .number, .choice, .trigger, .bool]

    public init(_ text: String) {
        switch text {
        case "image": self = .image
        case "number": self = .number
        case "choice": self = .choice
        case "trigger": self = .trigger
        case "bool": self = .bool
        default: self = .unknown(text)
        }
    }

    /// The word look.json uses.
    public var text: String {
        switch self {
        case .image: "image"
        case .number: "number"
        case .choice: "choice"
        case .trigger: "trigger"
        case .bool: "bool"
        case .unknown(let word): word
        }
    }

    public var description: String { text }

    public init(from decoder: Decoder) throws {
        self.init(try decoder.singleValueContainer().decode(String.self))
    }

    public func encode(to encoder: Encoder) throws {
        var single = encoder.singleValueContainer()
        try single.encode(text)
    }
}

/// A partial set of dial values with a name. A state sets only the dials it names.
public struct StateSpec: Codable, Hashable, Sendable {
    public var id: String
    /// Shown in the States section. Defaults to the id in sentence case.
    public var label: String?
    public var layer: String?
    public var values: [String: JSONValue]

    public var displayLabel: String { label ?? LabelText.fromID(id) }
}

/// A move from one state to another, on a condition, over a duration, along a curve.
public struct TransitionSpec: Codable, Hashable, Sendable {
    /// A state id, or "*" for any state of the layer.
    public var from: String
    public var to: String
    public var layer: String?
    /// Seconds. 0 or missing jumps.
    public var duration: Double?
    /// "linear", "easeIn", "easeOut", "easeInOut", "cubic(x1, y1, x2, y2)", "spring" or "spring(bounce)".
    public var curve: String?
    /// An input id, or a comparison such as "theme == purple". Missing fires on arrival in `from`.
    public var when: String?
    public var interruptible: Bool?
}

/// A state machine of its own that owns some dials and runs beside the others.
public struct LayerSpec: Codable, Hashable, Sendable {
    public var id: String
    /// Shown in the States section. Defaults to the id in sentence case.
    public var label: String?
    public var dials: [String]
    public var initial: String?
    /// Follow a number input across states with no clock (a scroll position).
    public var blend: BlendSpec?

    public var displayLabel: String { label ?? LabelText.fromID(id) }
}

public struct BlendSpec: Codable, Hashable, Sendable {
    public var input: String
    /// `[position, "state"]` pairs, such as `[[0, "closed"], [1, "open"]]`.
    public var stops: [[JSONValue]]
}

public enum LabelText {
    /// The label an id gets when none is written: underscores as spaces, first letter capitalized
    /// ("ink_weight" shows as "Ink weight"), which is sentence case as Apple's labels use it.
    public static func fromID(_ id: String) -> String {
        guard let first = id.first else { return id }
        let rest = id.dropFirst().replacingOccurrences(of: "_", with: " ")
        let head = first == "_" ? " " : first.uppercased()
        return head + rest
    }
}
