import Foundation

/// Every command the app answers, by its wire name. The order is the contract table's order, which is
/// also the order the catalog, `layerthing commands` and MCP's tools/list use.
public enum CommandName: String, CaseIterable, Codable, Hashable, Sendable {
    case appStatus = "app.status"
    case appCommands = "app.commands"
    case boardOpen = "board.open"
    case boardSave = "board.save"
    case boardList = "board.list"
    case pageList = "page.list"
    case pageAdd = "page.add"
    case pageShow = "page.show"
    case pageRename = "page.rename"
    case canvasSpawn = "canvas.spawn"
    case canvasClose = "canvas.close"
    case canvasMove = "canvas.move"
    case canvasResize = "canvas.resize"
    case canvasSelect = "canvas.select"
    case canvasScreenshot = "canvas.screenshot"
    case canvasReload = "canvas.reload"
    case canvasLogs = "canvas.logs"
    case dialsGet = "dials.get"
    case dialsSet = "dials.set"
    case dialsRoll = "dials.roll"
    case dialsReset = "dials.reset"
    case dialsLock = "dials.lock"
    case graphGet = "graph.get"
    case statesGet = "states.get"
    case inputsSet = "inputs.set"
    case inputsTrigger = "inputs.trigger"
    case activityList = "activity.list"
    case lookCheck = "look.check"
}

/// One catalog entry: a command's name, a one-line summary, a JSON schema for its params, and hints for
/// clients that ask before running it. A catalog from an app older than the hints decodes with them nil.
public struct CommandSpec: Codable, Hashable, Sendable {
    public var name: String
    public var summary: String
    public var params: JSONValue
    /// Only reads; changes nothing.
    public var readOnly: Bool?
    /// Removes something.
    public var destructive: Bool?

    public init(name: String, summary: String, params: JSONValue, readOnly: Bool? = nil, destructive: Bool? = nil) {
        self.name = name
        self.summary = summary
        self.params = params
        self.readOnly = readOnly
        self.destructive = destructive
    }
}

/// One line sent to the control socket.
public struct CommandRequest: Codable, Hashable, Sendable {
    public var id: Int
    public var command: String
    public var params: [String: JSONValue]

    public init(id: Int, command: String, params: [String: JSONValue] = [:]) {
        self.id = id
        self.command = command
        self.params = params
    }

    private enum CodingKeys: String, CodingKey { case id, command, params }

    /// A line with no `params`, or `params: null`, reads as no params at all.
    public init(from decoder: Decoder) throws {
        let container = try decoder.container(keyedBy: CodingKeys.self)
        id = try container.decode(Int.self, forKey: .id)
        command = try container.decode(String.self, forKey: .command)
        params = try container.decodeIfPresent([String: JSONValue].self, forKey: .params) ?? [:]
    }
}

/// One line the control socket answers with. `result` when `ok`, else `error`.
public struct CommandResponse: Codable, Hashable, Sendable {
    public var id: Int
    public var ok: Bool
    public var result: JSONValue?
    public var error: String?

    public init(id: Int, ok: Bool, result: JSONValue? = nil, error: String? = nil) {
        self.id = id
        self.ok = ok
        self.result = result
        self.error = error
    }
}

/// A failure worth showing as it is: the message is a whole sentence for the designer or Claude.
public struct CommandError: Error, LocalizedError, Hashable, Sendable, CustomStringConvertible {
    public var message: String

    public init(_ message: String) { self.message = message }

    public var errorDescription: String? { message }
    public var description: String { message }
}

/// What answers commands: the app. The control socket calls it once per request line.
public protocol CommandHandling: AnyObject, Sendable {
    func handle(_ command: CommandName, params: [String: JSONValue]) async throws -> JSONValue
}

/// Where the app keeps its socket and support files.
public enum ControlPaths {
    public static let bundleID = "cool.wizard.LayerThing"

    /// `~/Library/Application Support/LayerThing`.
    public static var supportDirectory: URL {
        let library = FileManager.default.urls(for: .applicationSupportDirectory, in: .userDomainMask).first
            ?? homeDirectory.appendingPathComponent("Library/Application Support")
        return library.appendingPathComponent("LayerThing", isDirectory: true)
    }

    /// The user's home; `homeDirectoryForCurrentUser` is macOS-only.
    private static var homeDirectory: URL {
        #if os(macOS)
        FileManager.default.homeDirectoryForCurrentUser
        #else
        URL(fileURLWithPath: NSHomeDirectory(), isDirectory: true)
        #endif
    }

    /// The control socket Claude and the CLI talk to.
    public static var socket: URL { supportDirectory.appendingPathComponent("control.sock") }
}

// MARK: - look.check

/// Reads a look folder the way the app would, without any canvas: what fails to decode, what the
/// validator finds, and the keys the reader skipped (usually a misspelling).
public enum LookCheck {
    /// `folder` may also be the path of its `look.json`.
    public static func run(folder: URL) -> JSONValue {
        var folder = folder.standardizedFileURL
        if folder.lastPathComponent == LookFile.lookName { folder = folder.deletingLastPathComponent() }
        var report = Report(folder: folder)
        report.read()
        return report.json
    }

    private struct Report {
        let folder: URL
        var name: JSONValue = .null
        var problems: [String] = []
        var unknownKeys: [String] = []

        init(folder: URL) { self.folder = folder }

        var json: JSONValue {
            .object([
                "folder": .string(folder.path),
                "name": name,
                "ok": .bool(problems.isEmpty && unknownKeys.isEmpty),
                "problems": .array(problems.map(JSONValue.string)),
                "unknownKeys": .array(unknownKeys.map(JSONValue.string)),
            ])
        }

        mutating func read() {
            let lookURL = folder.appendingPathComponent(LookFile.lookName)
            guard let lookData = FileManager.default.contents(atPath: lookURL.path) else {
                problems.append("No \(LookFile.lookName) in \(folder.path).")
                return
            }
            let look: Look
            do {
                look = try LookFile.decodeLook(lookData)
            } catch {
                problems.append("\(LookFile.lookName): \(DecodeReason.text(error))")
                return
            }
            name = .string(look.name)
            unknownKeys += KeyAudit.skipped(in: lookData, readAs: look, file: LookFile.lookName, aliases: [[]: ["presets": "sizes"]])

            var graph: GraphSpec?
            let graphURL = folder.appendingPathComponent(LookFile.graphName)
            if let graphData = FileManager.default.contents(atPath: graphURL.path) {
                do {
                    let decoded = try LookFile.decodeGraph(graphData)
                    graph = decoded
                    unknownKeys += KeyAudit.skipped(in: graphData, readAs: decoded, file: LookFile.graphName, aliases: [:])
                } catch {
                    problems.append("\(LookFile.graphName): \(DecodeReason.text(error))")
                }
            }
            problems += LookValidator.problems(look, graph: graph)
        }
    }
}

/// Finds the keys a file holds that its decoded value doesn't write back: the reader skipped them.
/// The file's JSON is walked side by side with the value encoded again; a key in the file with no
/// counterpart is reported by its path, like `dials[2].lable`. A key set to null is never reported,
/// since an absent optional writes nothing.
enum KeyAudit {
    typealias Path = [String]

    static func skipped<T: Encodable>(in data: Data, readAs value: T, file: String, aliases: [Path: [String: String]]) -> [String] {
        guard let raw = try? JSONDecoder().decode(JSONValue.self, from: data),
              let again = try? JSONDecoder().decode(JSONValue.self, from: JSONEncoder().encode(value)) else { return [] }
        var found: [String] = []
        walk(raw, against: again, path: [], shown: "", aliases: aliases, into: &found)
        return found.map { "\(file): \($0)" }
    }

    private static func walk(_ raw: JSONValue, against written: JSONValue, path: Path, shown: String,
                             aliases: [Path: [String: String]], into found: inout [String]) {
        switch (raw, written) {
        case (.object(let fields), .object(let kept)):
            let renamed = aliases[path] ?? [:]
            for key in fields.keys.sorted() {
                let value = fields[key]!
                let child = shown.isEmpty ? key : "\(shown).\(key)"
                if let counterpart = kept[key] {
                    walk(value, against: counterpart, path: path + [key], shown: child, aliases: aliases, into: &found)
                } else if let alias = renamed[key], kept[alias] != nil {
                    continue
                } else if value != .null {
                    found.append(child)
                }
            }
        case (.array(let items), .array(let kept)):
            for (index, item) in items.enumerated() where index < kept.count {
                walk(item, against: kept[index], path: path + [StableJSON.element], shown: "\(shown)[\(index)]",
                     aliases: aliases, into: &found)
            }
        default:
            return
        }
    }
}

/// A decoding error as a short phrase naming where in the file it went wrong.
enum DecodeReason {
    static func text(_ error: Error) -> String {
        guard let decoding = error as? DecodingError else {
            let nsError = error as NSError
            if let detail = nsError.userInfo[NSDebugDescriptionErrorKey] as? String { return "isn't valid JSON (\(detail))." }
            return error.localizedDescription
        }
        switch decoding {
        case .typeMismatch(let type, let context):
            return "\(place(context.codingPath)) should be \(noun(type))."
        case .valueNotFound(let type, let context):
            return "\(place(context.codingPath)) is null but should be \(noun(type))."
        case .keyNotFound(let key, let context):
            return "\(place(context.codingPath + [key])) is missing."
        case .dataCorrupted(let context):
            if context.codingPath.isEmpty {
                let underlying = (context.underlyingError as NSError?)?.userInfo[NSDebugDescriptionErrorKey] as? String
                return "isn't valid JSON (\(underlying ?? context.debugDescription))."
            }
            return "\(place(context.codingPath)): \(context.debugDescription)"
        @unknown default:
            return error.localizedDescription
        }
    }

    /// `dials[0].step`, or "the file" at the top.
    static func place(_ path: [CodingKey]) -> String {
        var text = ""
        for key in path {
            if let index = key.intValue {
                text += "[\(index)]"
            } else {
                text += text.isEmpty ? key.stringValue : ".\(key.stringValue)"
            }
        }
        return text.isEmpty ? "the file" : text
    }

    private static func noun(_ type: Any.Type) -> String {
        switch type {
        case is Double.Type, is Float.Type, is Int.Type: return "a number"
        case is String.Type: return "a string"
        case is Bool.Type: return "true or false"
        default:
            let name = String(describing: type)
            if name.hasPrefix("Array") { return "a list" }
            if name.hasPrefix("Dictionary") { return "an object" }
            return "a different type"
        }
    }
}
