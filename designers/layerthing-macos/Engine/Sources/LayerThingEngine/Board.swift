import Foundation

/// A board index (`*.layerthing`): which canvases, at what size and place.
public struct Board: Codable, Hashable, Sendable {
    /// The newest board format this build reads and writes.
    public static let currentVersion = 1

    public var format: String = "layerthing.board"
    public var version: Int = Board.currentVersion
    public var canvases: [CanvasSpec]
    /// The view of a board with no `pages`. With pages, each page keeps its own.
    public var viewport: Viewport?
    /// Named groups of canvases; one shows at a time. Nil means one page that holds every canvas.
    public var pages: [PageSpec]?
    /// The id of the page that was showing. Nil means the first.
    public var page: String?
    /// Keys this build doesn't know, kept so writing the board back doesn't drop them.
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
        let c = try decoder.container(keyedBy: CodingKeys.self)
        format = try c.decodeIfPresent(String.self, forKey: .format) ?? "layerthing.board"
        version = try c.decodeIfPresent(Int.self, forKey: .version) ?? 1
        canvases = try c.decode([CanvasSpec].self, forKey: .canvases)
        viewport = try c.decodeIfPresent(Viewport.self, forKey: .viewport)
        pages = try c.decodeIfPresent([PageSpec].self, forKey: .pages)
        page = try c.decodeIfPresent(String.self, forKey: .page)
        unknown = try UnknownKeys.read(from: decoder, known: CodingKeys.allCases.map(\.rawValue))
    }

    public func encode(to encoder: Encoder) throws {
        var c = encoder.container(keyedBy: CodingKeys.self)
        try c.encode(format, forKey: .format)
        try c.encode(version, forKey: .version)
        try c.encodeIfPresent(pages, forKey: .pages)
        try c.encodeIfPresent(page, forKey: .page)
        try c.encode(canvases, forKey: .canvases)
        try c.encodeIfPresent(viewport, forKey: .viewport)
        try UnknownKeys.write(unknown, to: encoder)
    }
}

/// A page: a named group of canvases on a board. Only one page shows at a time, so only its canvases draw.
public struct PageSpec: Codable, Hashable, Sendable, Identifiable {
    /// The id of the page a board has when its file lists none.
    public static let firstID = "p1"
    public static let firstName = "Page 1"

    public var id: String
    public var name: String
    /// Where this page was last looked at. Nil means fit its canvases on first show.
    public var viewport: Viewport?
    /// Keys this build doesn't know, kept so writing the board back doesn't drop them.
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
        let c = try decoder.container(keyedBy: CodingKeys.self)
        id = try c.decode(String.self, forKey: .id)
        name = try c.decodeIfPresent(String.self, forKey: .name) ?? id
        viewport = try c.decodeIfPresent(Viewport.self, forKey: .viewport)
        unknown = try UnknownKeys.read(from: decoder, known: CodingKeys.allCases.map(\.rawValue))
    }

    public func encode(to encoder: Encoder) throws {
        var c = encoder.container(keyedBy: CodingKeys.self)
        try c.encode(id, forKey: .id)
        try c.encode(name, forKey: .name)
        try c.encodeIfPresent(viewport, forKey: .viewport)
        try UnknownKeys.write(unknown, to: encoder)
    }
}

public struct CanvasSpec: Codable, Hashable, Sendable, Identifiable {
    public var id: String
    /// The canvas's own name, when it has one. Nil means it goes by its look's name or URL.
    public var name: String?
    /// The id of the page this canvas is on. Nil means the first page.
    public var page: String?
    /// Look folder, relative to the board file. Nil for a plain `url` canvas.
    public var look: String?
    public var output: OutputKind?
    public var url: String?
    public var size: [Double]
    public var position: [Double]
    /// Only values that differ from the look's defaults.
    public var dials: [String: JSONValue]?
    /// Dials a roll skips.
    public var locked: [String]?
    /// Keys this build doesn't know, kept so writing the board back doesn't drop them.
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
        let c = try decoder.container(keyedBy: CodingKeys.self)
        id = try c.decode(String.self, forKey: .id)
        name = try c.decodeIfPresent(String.self, forKey: .name)
        page = try c.decodeIfPresent(String.self, forKey: .page)
        look = try c.decodeIfPresent(String.self, forKey: .look)
        output = try c.decodeIfPresent(OutputKind.self, forKey: .output)
        url = try c.decodeIfPresent(String.self, forKey: .url)
        size = try c.decode([Double].self, forKey: .size)
        position = try c.decode([Double].self, forKey: .position)
        dials = try c.decodeIfPresent([String: JSONValue].self, forKey: .dials)
        locked = try c.decodeIfPresent([String].self, forKey: .locked)
        unknown = try UnknownKeys.read(from: decoder, known: CodingKeys.allCases.map(\.rawValue))
    }

    public func encode(to encoder: Encoder) throws {
        var c = encoder.container(keyedBy: CodingKeys.self)
        try c.encode(id, forKey: .id)
        try c.encodeIfPresent(name, forKey: .name)
        try c.encodeIfPresent(page, forKey: .page)
        try c.encodeIfPresent(look, forKey: .look)
        try c.encodeIfPresent(output, forKey: .output)
        try c.encodeIfPresent(url, forKey: .url)
        try c.encode(size, forKey: .size)
        try c.encode(position, forKey: .position)
        try c.encodeIfPresent(dials, forKey: .dials)
        try c.encodeIfPresent(locked, forKey: .locked)
        try UnknownKeys.write(unknown, to: encoder)
    }

    public var width: Double { size.count > 0 ? size[0] : 0 }
    public var height: Double { size.count > 1 ? size[1] : 0 }
    public var x: Double { position.count > 0 ? position[0] : 0 }
    public var y: Double { position.count > 1 ? position[1] : 0 }
}

/// Reads and writes the keys of an object that its type doesn't declare.
enum UnknownKeys {
    struct Key: CodingKey {
        var stringValue: String
        var intValue: Int? { nil }
        init(_ string: String) { stringValue = string }
        init?(stringValue: String) { self.stringValue = stringValue }
        init?(intValue: Int) { nil }
    }

    static func read(from decoder: Decoder, known: [String]) throws -> [String: JSONValue] {
        let c = try decoder.container(keyedBy: Key.self)
        var out: [String: JSONValue] = [:]
        for key in c.allKeys where !known.contains(key.stringValue) {
            out[key.stringValue] = try c.decode(JSONValue.self, forKey: key)
        }
        return out
    }

    static func write(_ values: [String: JSONValue], to encoder: Encoder) throws {
        guard !values.isEmpty else { return }
        var c = encoder.container(keyedBy: Key.self)
        for (key, value) in values { try c.encode(value, forKey: Key(key)) }
    }
}

public struct Viewport: Codable, Hashable, Sendable {
    public var center: [Double]
    public var zoom: Double

    public init(center: [Double], zoom: Double) {
        self.center = center
        self.zoom = zoom
    }
}

public struct SizePreset: Hashable, Sendable, Identifiable {
    public var id: String
    public var label: String
    public var width: Double
    public var height: Double

    public static let all: [SizePreset] = [
        .init(id: "1:1", label: "Square", width: 1080, height: 1080),
        .init(id: "4:5", label: "Portrait 4:5", width: 1080, height: 1350),
        .init(id: "9:16", label: "Story 9:16", width: 1080, height: 1920),
        .init(id: "16:9", label: "Wide 16:9", width: 1920, height: 1080),
        .init(id: "3:2", label: "Landscape 3:2", width: 1620, height: 1080),
        .init(id: "2:3", label: "Portrait 2:3", width: 1080, height: 1620),
        .init(id: "iphone", label: "iPhone Pro", width: 1179, height: 2556),
        .init(id: "iphone-se", label: "iPhone SE", width: 750, height: 1334),
        .init(id: "og", label: "Link Preview", width: 1200, height: 630),
        // Paper, portrait, at 300 pixels per inch.
        .init(id: "a4", label: "A4", width: 2480, height: 3508),
        .init(id: "a3", label: "A3", width: 3508, height: 4961),
        .init(id: "letter", label: "US Letter", width: 2550, height: 3300),
        .init(id: "tabloid", label: "Tabloid", width: 3300, height: 5100),
    ]

    public static func named(_ id: String) -> SizePreset? { all.first { $0.id == id } }
}

public enum LookFile {
    public static let lookName = "look.json"
    public static let boardExtension = "layerthing"

    public static func loadLook(folder: URL) throws -> Look {
        try decodeLook(Data(contentsOf: folder.appendingPathComponent(lookName)))
    }

    public static func loadBoard(_ url: URL) throws -> Board {
        try decodeBoard(Data(contentsOf: url))
    }

    /// Hand-written files may leave out `format` and `version`; they default to the current ones.
    public static func decodeLook(_ data: Data) throws -> Look {
        try JSONDecoder().decode(Look.self, from: withHeader(data, format: "layerthing.look"))
    }

    /// Refuses a board saved by a newer build, before reading anything else from it.
    public static func decodeBoard(_ data: Data) throws -> Board {
        if case .object(let fields) = try JSONDecoder().decode(JSONValue.self, from: data),
           let version = fields["version"]?.number, version > Double(Board.currentVersion) {
            throw CommandError("This board was saved by a newer LayerThing (board version \(LookValidator.format(version))). This build reads version \(Board.currentVersion).")
        }
        return try JSONDecoder().decode(Board.self, from: withHeader(data, format: "layerthing.board"))
    }

    static func withHeader(_ data: Data, format: String) throws -> Data {
        guard case .object(var fields) = try JSONDecoder().decode(JSONValue.self, from: data),
              fields["format"] == nil || fields["version"] == nil else { return data }
        if fields["format"] == nil { fields["format"] = .string(format) }
        if fields["version"] == nil { fields["version"] = .number(1) }
        return try JSONEncoder().encode(JSONValue.object(fields))
    }

    /// JSON for any value. A board goes through `encodeBoard`, so every board write is diff-stable.
    public static func encode<T: Encodable>(_ value: T) throws -> Data {
        if let board = value as? Board { return try encodeBoard(board) }
        let e = JSONEncoder()
        e.outputFormatting = [.prettyPrinted, .sortedKeys, .withoutEscapingSlashes]
        return try e.encode(value)
    }

    /// A board as stable, readable text: `format` and `version` first, then the other keys in a
    /// fixed order (unknown keys last, sorted), flat objects and short lists on one line, numbers
    /// without float noise, and a trailing newline. Writing the same board twice gives the same bytes.
    public static func encodeBoard(_ board: Board) throws -> Data {
        let value = try JSONDecoder().decode(JSONValue.self, from: JSONEncoder().encode(board))
        return Data((StableJSON.text(value) { path in
            switch path {
            case []: ["format", "version", "pages", "page", "canvases", "viewport"]
            case ["pages", StableJSON.element]: ["id", "name", "viewport"]
            case ["pages", StableJSON.element, "viewport"]: ["center", "zoom"]
            case ["canvases", StableJSON.element]: ["id", "name", "page", "look", "output", "url", "size", "position", "dials", "locked"]
            case ["viewport"]: ["center", "zoom"]
            default: []
            }
        } + "\n").utf8)
    }
}

/// Writes JSON the way a person would: two-space indents, objects and lists that hold only plain
/// values on one line when they fit, keys in a given order.
enum StableJSON {
    /// The path component that stands for any element of a list.
    static let element = "[]"
    static let width = 120

    /// `order(path)` lists the keys to write first, in order, for the object at `path`; the rest follow sorted.
    static func text(_ value: JSONValue, order: ([String]) -> [String]) -> String {
        write(value, path: [], indent: 0, order: order)
    }

    static func write(_ value: JSONValue, path: [String], indent: Int, order: ([String]) -> [String]) -> String {
        let pad = String(repeating: " ", count: indent)
        let inner = String(repeating: " ", count: indent + 2)
        switch value {
        case .object(let fields):
            if fields.isEmpty { return "{}" }
            let first = order(path).filter { fields[$0] != nil }
            let keys = first + fields.keys.filter { !first.contains($0) }.sorted()
            let entries = keys.map { key in
                string(key) + ": " + write(fields[key]!, path: path + [key], indent: indent + 2, order: order)
            }
            if isFlat(value) {
                let line = "{ " + entries.joined(separator: ", ") + " }"
                if indent + line.count <= width { return line }
            }
            return "{\n" + entries.map { inner + $0 }.joined(separator: ",\n") + "\n" + pad + "}"
        case .array(let items):
            if items.isEmpty { return "[]" }
            let entries = items.map { write($0, path: path + [element], indent: indent + 2, order: order) }
            if isFlat(value) {
                let line = "[" + entries.joined(separator: ", ") + "]"
                if indent + line.count <= width { return line }
            }
            return "[\n" + entries.map { inner + $0 }.joined(separator: ",\n") + "\n" + pad + "]"
        case .string(let s): return string(s)
        case .number(let n): return number(n)
        case .bool(let b): return b ? "true" : "false"
        case .null: return "null"
        }
    }

    /// Holds only plain values, or lists of plain values.
    static func isFlat(_ value: JSONValue) -> Bool {
        switch value {
        case .object(let fields): fields.values.allSatisfy { isPlain($0) || ($0.array?.allSatisfy(isPlain) ?? false) }
        case .array(let items): items.allSatisfy(isPlain)
        default: true
        }
    }

    static func isPlain(_ value: JSONValue) -> Bool {
        switch value {
        case .object, .array: false
        default: true
        }
    }

    /// Whole numbers without a decimal point; others to 12 significant digits, which drops noise
    /// like the 4 in 0.30000000000000004 and changes nothing a person would see.
    static func number(_ n: Double) -> String {
        guard n.isFinite else { return "null" }
        let clean = Double(String(format: "%.12g", n)) ?? n
        if clean == clean.rounded(), abs(clean) < 1e15 { return String(Int64(clean)) }
        return "\(clean)"
    }

    static func string(_ s: String) -> String {
        let data = (try? JSONEncoder.plain.encode(s)) ?? Data("\"\"".utf8)
        return String(decoding: data, as: UTF8.self)
    }
}

extension JSONEncoder {
    /// Strings as JSON without escaping `/`.
    fileprivate static var plain: JSONEncoder {
        let e = JSONEncoder()
        e.outputFormatting = [.withoutEscapingSlashes]
        return e
    }
}
