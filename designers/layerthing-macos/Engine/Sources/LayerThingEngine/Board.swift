import Foundation

/// A board file (`*.layerthing`): its pages and canvases and where the view was. See "Board file" in
/// docs/CONTRACT.md.
public struct Board: Codable, Hashable, Sendable {
    /// The newest board format this build reads and writes.
    public static let currentVersion = 1

    public var format: String = "layerthing.board"
    public var version: Int = Board.currentVersion
    public var canvases: [CanvasSpec]
    /// The view of a board with no `pages`. With pages, each page keeps its own.
    public var viewport: Viewport?
    /// Named groups of canvases, one showing at a time. Nil means one page holding every canvas.
    public var pages: [PageSpec]?
    /// The id of the page that was showing. Nil means the first.
    public var page: String?
    /// Keys this build doesn't know, written back as they were read.
    public var unknown: [String: JSONValue] = [:]

    public init(canvases: [CanvasSpec] = [], viewport: Viewport? = nil, pages: [PageSpec]? = nil, page: String? = nil) {
        self.canvases = canvases
        self.viewport = viewport
        self.pages = pages
        self.page = page
    }

    enum CodingKeys: String, CodingKey, CaseIterable {
        case format, version, canvases, viewport, pages, page
    }

    public init(from decoder: Decoder) throws {
        let keyed = try decoder.container(keyedBy: CodingKeys.self)
        canvases = try keyed.decode([CanvasSpec].self, forKey: .canvases)
        format = try keyed.decodeIfPresent(String.self, forKey: .format) ?? "layerthing.board"
        version = try keyed.decodeIfPresent(Int.self, forKey: .version) ?? 1
        viewport = try keyed.decodeIfPresent(Viewport.self, forKey: .viewport)
        pages = try keyed.decodeIfPresent([PageSpec].self, forKey: .pages)
        page = try keyed.decodeIfPresent(String.self, forKey: .page)
        unknown = try UnknownKeys.read(from: decoder, known: CodingKeys.allCases.map(\.rawValue))
    }

    public func encode(to encoder: Encoder) throws {
        var keyed = encoder.container(keyedBy: CodingKeys.self)
        try keyed.encode(format, forKey: .format)
        try keyed.encode(version, forKey: .version)
        try keyed.encodeIfPresent(pages, forKey: .pages)
        try keyed.encodeIfPresent(page, forKey: .page)
        try keyed.encode(canvases, forKey: .canvases)
        try keyed.encodeIfPresent(viewport, forKey: .viewport)
        try UnknownKeys.write(unknown, to: encoder)
    }
}

/// A named group of canvases on a board. One page shows at a time, and only its canvases draw.
public struct PageSpec: Codable, Hashable, Sendable, Identifiable {
    /// The page a board has when its file lists none.
    public static let firstID = "p1"
    public static let firstName = "Page 1"

    public var id: String
    public var name: String
    /// Where this page was last looked at. Nil means fit its canvases when it first shows.
    public var viewport: Viewport?
    /// Keys this build doesn't know, written back as they were read.
    public var unknown: [String: JSONValue] = [:]

    public init(id: String, name: String, viewport: Viewport? = nil) {
        self.id = id
        self.name = name
        self.viewport = viewport
    }

    enum CodingKeys: String, CodingKey, CaseIterable {
        case id, name, viewport
    }

    public init(from decoder: Decoder) throws {
        let keyed = try decoder.container(keyedBy: CodingKeys.self)
        let id = try keyed.decode(String.self, forKey: .id)
        self.id = id
        name = try keyed.decodeIfPresent(String.self, forKey: .name) ?? id
        viewport = try keyed.decodeIfPresent(Viewport.self, forKey: .viewport)
        unknown = try UnknownKeys.read(from: decoder, known: CodingKeys.allCases.map(\.rawValue))
    }

    public func encode(to encoder: Encoder) throws {
        var keyed = encoder.container(keyedBy: CodingKeys.self)
        try keyed.encode(id, forKey: .id)
        try keyed.encode(name, forKey: .name)
        try keyed.encodeIfPresent(viewport, forKey: .viewport)
        try UnknownKeys.write(unknown, to: encoder)
    }
}

/// One canvas on a board: a look's output or a URL, at a size, at a place.
public struct CanvasSpec: Codable, Hashable, Sendable, Identifiable {
    public var id: String
    /// The canvas's own name. Nil means it goes by its look's name or URL.
    public var name: String?
    /// The id of its page. Nil means the first page.
    public var page: String?
    /// The look folder, relative to the board file. Nil for a plain `url` canvas.
    public var look: String?
    public var output: OutputKind?
    public var url: String?
    /// Width and height in canvas pixels.
    public var size: [Double]
    /// Top-left corner in board units.
    public var position: [Double]
    /// Only values that differ from the look's defaults (and saved values for dials not declared now).
    public var dials: [String: JSONValue]?
    /// Dials a roll and a Reset leave alone.
    public var locked: [String]?
    /// Keys this build doesn't know, written back as they were read.
    public var unknown: [String: JSONValue] = [:]

    public init(id: String, name: String? = nil, page: String? = nil, look: String? = nil, output: OutputKind? = nil, url: String? = nil,
                size: [Double], position: [Double], dials: [String: JSONValue]? = nil, locked: [String]? = nil) {
        self.id = id
        self.name = name
        self.page = page
        self.look = look
        self.output = output
        self.url = url
        self.size = size
        self.position = position
        self.dials = dials
        self.locked = locked
    }

    enum CodingKeys: String, CodingKey, CaseIterable {
        case id, name, page, look, output, url, size, position, dials, locked
    }

    public init(from decoder: Decoder) throws {
        let keyed = try decoder.container(keyedBy: CodingKeys.self)
        id = try keyed.decode(String.self, forKey: .id)
        size = try keyed.decode([Double].self, forKey: .size)
        position = try keyed.decode([Double].self, forKey: .position)
        name = try keyed.decodeIfPresent(String.self, forKey: .name)
        page = try keyed.decodeIfPresent(String.self, forKey: .page)
        look = try keyed.decodeIfPresent(String.self, forKey: .look)
        output = try keyed.decodeIfPresent(OutputKind.self, forKey: .output)
        url = try keyed.decodeIfPresent(String.self, forKey: .url)
        dials = try keyed.decodeIfPresent([String: JSONValue].self, forKey: .dials)
        locked = try keyed.decodeIfPresent([String].self, forKey: .locked)
        unknown = try UnknownKeys.read(from: decoder, known: CodingKeys.allCases.map(\.rawValue))
    }

    public func encode(to encoder: Encoder) throws {
        var keyed = encoder.container(keyedBy: CodingKeys.self)
        try keyed.encode(id, forKey: .id)
        try keyed.encodeIfPresent(name, forKey: .name)
        try keyed.encodeIfPresent(page, forKey: .page)
        try keyed.encodeIfPresent(look, forKey: .look)
        try keyed.encodeIfPresent(output, forKey: .output)
        try keyed.encodeIfPresent(url, forKey: .url)
        try keyed.encode(size, forKey: .size)
        try keyed.encode(position, forKey: .position)
        try keyed.encodeIfPresent(dials, forKey: .dials)
        try keyed.encodeIfPresent(locked, forKey: .locked)
        try UnknownKeys.write(unknown, to: encoder)
    }

    public var width: Double { Self.part(size, 0) }
    public var height: Double { Self.part(size, 1) }
    public var x: Double { Self.part(position, 0) }
    public var y: Double { Self.part(position, 1) }

    private static func part(_ pair: [Double], _ index: Int) -> Double {
        pair.indices.contains(index) ? pair[index] : 0
    }
}

/// The keys of a JSON object that its Swift type doesn't declare, read and written as plain JSON.
enum UnknownKeys {
    struct Key: CodingKey {
        let stringValue: String
        var intValue: Int? { nil }
        init(_ name: String) { stringValue = name }
        init?(stringValue: String) { self.stringValue = stringValue }
        init?(intValue: Int) { return nil }
    }

    static func read(from decoder: Decoder, known: [String]) throws -> [String: JSONValue] {
        let keyed = try decoder.container(keyedBy: Key.self)
        let declared = Set(known)
        var extra: [String: JSONValue] = [:]
        for key in keyed.allKeys where !declared.contains(key.stringValue) {
            extra[key.stringValue] = try keyed.decode(JSONValue.self, forKey: key)
        }
        return extra
    }

    static func write(_ values: [String: JSONValue], to encoder: Encoder) throws {
        if values.isEmpty { return }
        var keyed = encoder.container(keyedBy: Key.self)
        for key in values.keys.sorted() {
            try keyed.encode(values[key]!, forKey: Key(key))
        }
    }
}

/// Where a board view looks: its center in board units, and its zoom.
public struct Viewport: Codable, Hashable, Sendable {
    public var center: [Double]
    public var zoom: Double

    public init(center: [Double], zoom: Double) {
        self.center = center
        self.zoom = zoom
    }
}

/// A named canvas size. See "Size presets" in docs/CONTRACT.md.
public struct SizePreset: Hashable, Sendable, Identifiable {
    public var id: String
    public var label: String
    public var width: Double
    public var height: Double

    public static let all: [SizePreset] = [
        SizePreset(id: "1:1", label: "Square", width: 1080, height: 1080),
        SizePreset(id: "4:5", label: "Portrait 4:5", width: 1080, height: 1350),
        SizePreset(id: "9:16", label: "Story 9:16", width: 1080, height: 1920),
        SizePreset(id: "16:9", label: "Wide 16:9", width: 1920, height: 1080),
        SizePreset(id: "3:2", label: "Landscape 3:2", width: 1620, height: 1080),
        SizePreset(id: "2:3", label: "Portrait 2:3", width: 1080, height: 1620),
        SizePreset(id: "iphone", label: "iPhone Pro", width: 1179, height: 2556),
        SizePreset(id: "iphone-se", label: "iPhone SE", width: 750, height: 1334),
        SizePreset(id: "og", label: "Link Preview", width: 1200, height: 630),
        // Paper sheets, portrait, at 300 pixels per inch.
        SizePreset(id: "a4", label: "A4", width: 2480, height: 3508),
        SizePreset(id: "a3", label: "A3", width: 3508, height: 4961),
        SizePreset(id: "letter", label: "US Letter", width: 2550, height: 3300),
        SizePreset(id: "tabloid", label: "Tabloid", width: 3300, height: 5100),
    ]

    public static func named(_ id: String) -> SizePreset? { all.first(where: { $0.id == id }) }
}

/// Reading and writing the file formats.
public enum LookFile {
    public static let lookName = "look.json"
    public static let boardExtension = "layerthing"

    public static func loadLook(folder: URL) throws -> Look {
        try decodeLook(Data(contentsOf: folder.appendingPathComponent(lookName)))
    }

    public static func loadBoard(_ url: URL) throws -> Board {
        try decodeBoard(Data(contentsOf: url))
    }

    /// A hand-written look may leave out `format` and `version`.
    public static func decodeLook(_ data: Data) throws -> Look {
        try JSONDecoder().decode(Look.self, from: withHeader(data, format: "layerthing.look"))
    }

    /// A board from a newer build is refused with a plain error before anything else in it is read.
    public static func decodeBoard(_ data: Data) throws -> Board {
        let raw = try JSONDecoder().decode(JSONValue.self, from: data)
        if let version = raw["version"]?.number, version > Double(Board.currentVersion) {
            throw CommandError("This board was saved by a newer LayerThing (board version \(LookValidator.format(version))). "
                               + "This build reads version \(Board.currentVersion).")
        }
        return try JSONDecoder().decode(Board.self, from: withHeader(data, format: "layerthing.board"))
    }

    /// The data with `format` and `version` filled in when an object leaves either out; else as it was.
    static func withHeader(_ data: Data, format: String) throws -> Data {
        guard case .object(var fields) = try JSONDecoder().decode(JSONValue.self, from: data) else { return data }
        let missingFormat = fields["format"] == nil
        let missingVersion = fields["version"] == nil
        guard missingFormat || missingVersion else { return data }
        if missingFormat { fields["format"] = .string(format) }
        if missingVersion { fields["version"] = .number(1) }
        return try JSONEncoder().encode(JSONValue.object(fields))
    }

    /// Any value as JSON. A board always goes through `encodeBoard`, so every board write is stable.
    public static func encode<T: Encodable>(_ value: T) throws -> Data {
        if let board = value as? Board { return try encodeBoard(board) }
        let encoder = JSONEncoder()
        encoder.outputFormatting = [.prettyPrinted, .sortedKeys, .withoutEscapingSlashes]
        return try encoder.encode(value)
    }

    /// A board as stable text: `format` and `version` first, then known keys in a fixed order and unknown
    /// ones sorted after them, short flat values on one line, numbers without float noise, and a trailing
    /// newline. The same board always gives the same bytes.
    public static func encodeBoard(_ board: Board) throws -> Data {
        let tree = try JSONDecoder().decode(JSONValue.self, from: JSONEncoder().encode(board))
        let text = StableJSON.text(tree, order: boardKeyOrder) + "\n"
        return Data(text.utf8)
    }

    static func boardKeyOrder(_ path: [String]) -> [String] {
        let any = StableJSON.element
        switch path {
        case []: return ["format", "version", "pages", "page", "canvases", "viewport"]
        case ["pages", any]: return ["id", "name", "viewport"]
        case ["canvases", any]: return ["id", "name", "page", "look", "output", "url", "size", "position", "dials", "locked"]
        case ["viewport"], ["pages", any, "viewport"]: return ["center", "zoom"]
        default: return []
        }
    }
}

/// JSON written the way a person would write it: two-space indents, keys in a chosen order, and objects
/// and lists of plain values kept on one line while they fit.
enum StableJSON {
    /// The path step that stands for any element of a list.
    static let element = "[]"
    /// The widest a one-line object or list may run, counting its indent.
    static let width = 120

    /// `order(path)` names the keys to write first, in that order, for the object at `path`; the other
    /// keys follow, sorted.
    static func text(_ value: JSONValue, order: @escaping ([String]) -> [String]) -> String {
        Writer(order: order).render(value, path: [], depth: 0)
    }

    private struct Writer {
        let order: ([String]) -> [String]

        func render(_ value: JSONValue, path: [String], depth: Int) -> String {
            switch value {
            case .null: return "null"
            case .bool(let flag): return flag ? "true" : "false"
            case .number(let n): return StableJSON.number(n)
            case .string(let s): return StableJSON.string(s)
            case .array(let items):
                if items.isEmpty { return "[]" }
                let parts = items.map { render($0, path: path + [StableJSON.element], depth: depth + 1) }
                return wrap(parts, open: "[", close: "]", pad: false, flat: items.allSatisfy(StableJSON.isPlain), depth: depth)
            case .object(let fields):
                if fields.isEmpty { return "{}" }
                let parts = keys(of: fields, at: path).map { key in
                    StableJSON.string(key) + ": " + render(fields[key]!, path: path + [key], depth: depth + 1)
                }
                let flat = fields.values.allSatisfy { StableJSON.isPlain($0) || ($0.array?.allSatisfy(StableJSON.isPlain) ?? false) }
                return wrap(parts, open: "{", close: "}", pad: true, flat: flat, depth: depth)
            }
        }

        func keys(of fields: [String: JSONValue], at path: [String]) -> [String] {
            let first = order(path).filter { fields[$0] != nil }
            let chosen = Set(first)
            return first + fields.keys.filter { !chosen.contains($0) }.sorted()
        }

        /// One line when flat and short enough, else one part per line.
        func wrap(_ parts: [String], open: String, close: String, pad: Bool, flat: Bool, depth: Int) -> String {
            let indent = depth * 2
            if flat {
                let inner = parts.joined(separator: ", ")
                let line = pad ? "\(open) \(inner) \(close)" : "\(open)\(inner)\(close)"
                if indent + line.count <= StableJSON.width { return line }
            }
            let outer = String(repeating: " ", count: indent)
            let inside = String(repeating: " ", count: indent + 2)
            return open + "\n" + parts.map { inside + $0 }.joined(separator: ",\n") + "\n" + outer + close
        }
    }

    /// Neither an object nor a list.
    static func isPlain(_ value: JSONValue) -> Bool {
        switch value {
        case .object, .array: return false
        default: return true
        }
    }

    /// Whole numbers with no point; anything else at 12 significant digits, which drops float noise such
    /// as the tail of 0.30000000000000004 and nothing a person would notice. Not finite writes `null`.
    static func number(_ n: Double) -> String {
        guard n.isFinite else { return "null" }
        let trimmed = Double(String(format: "%.12g", n)) ?? n
        if trimmed.rounded() == trimmed && Swift.abs(trimmed) < 1e15 {
            return String(Int64(trimmed))
        }
        return trimmed.description
    }

    /// A JSON string literal, with `/` left as is.
    static func string(_ s: String) -> String {
        let encoder = JSONEncoder()
        encoder.outputFormatting = [.withoutEscapingSlashes]
        guard let data = try? encoder.encode(s) else { return "\"\"" }
        return String(decoding: data, as: UTF8.self)
    }
}
