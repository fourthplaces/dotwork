import Foundation

/// Every command the app answers over the control socket. The CLI and MCP send these.
/// See the command table in docs/CONTRACT.md.
public enum CommandName: String, CaseIterable, Codable, Sendable {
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

/// One catalog entry: name, a one-line description, and a JSON schema for params.
/// `readOnly` commands change nothing; `destructive` ones remove something (MCP tool annotations).
/// Both are optional so a catalog from an app that predates them still reads.
public struct CommandSpec: Codable, Hashable, Sendable {
    public var name: String
    public var summary: String
    public var params: JSONValue
    public var readOnly: Bool?
    public var destructive: Bool?

    public init(name: String, summary: String, params: JSONValue, readOnly: Bool? = nil, destructive: Bool? = nil) {
        self.name = name
        self.summary = summary
        self.params = params
        self.readOnly = readOnly
        self.destructive = destructive
    }
}

/// One line on the control socket, client to app.
public struct CommandRequest: Codable, Sendable {
    public var id: Int
    public var command: String
    public var params: [String: JSONValue]

    public init(id: Int, command: String, params: [String: JSONValue] = [:]) {
        self.id = id
        self.command = command
        self.params = params
    }
}

/// One line on the control socket, app to client.
public struct CommandResponse: Codable, Sendable {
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

/// What a command handler throws: the message goes back to the caller as is.
public struct CommandError: Error, LocalizedError, Hashable, Sendable {
    public var message: String
    public init(_ message: String) { self.message = message }
    public var errorDescription: String? { message }
}

/// The app implements this; the control server calls it for every request.
public protocol CommandHandling: AnyObject, Sendable {
    func handle(_ command: CommandName, params: [String: JSONValue]) async throws -> JSONValue
}

public enum ControlPaths {
    public static var supportDirectory: URL {
        FileManager.default.homeDirectoryForCurrentUser
            .appendingPathComponent("Library/Application Support/LayerThing", isDirectory: true)
    }
    public static var socket: URL { supportDirectory.appendingPathComponent("control.sock") }
    public static let bundleID = "cool.wizard.LayerThing"
}

// MARK: - look.check

/// `look.check` and `layerthing check`: read a look folder the way the app does and say what's wrong,
/// with no app running. Problems come from decoding and `LookValidator`. Unknown keys are keys the
/// reader ignores, which is how a misspelled optional key ("lable") looks.
public enum LookCheck {
    public static func run(folder: URL) -> JSONValue {
        var folder = folder.standardizedFileURL
        if folder.lastPathComponent == LookFile.lookName { folder.deleteLastPathComponent() }
        var problems: [String] = []
        var unknown: [String] = []
        var out: [String: JSONValue] = ["folder": .string(folder.path)]

        let lookURL = folder.appendingPathComponent(LookFile.lookName)
        guard let data = FileManager.default.contents(atPath: lookURL.path) else {
            return result(out, problems: ["No look.json in \(folder.path)"], unknown: [])
        }
        let look: Look
        do {
            look = try LookFile.decodeLook(data)
        } catch {
            return result(out, problems: ["look.json: " + describe(error)], unknown: [])
        }
        out["name"] = .string(look.name)
        unknown += unknownKeys(data, file: LookFile.lookName, decode: LookFile.decodeLook)

        var graph: GraphSpec?
        let graphURL = folder.appendingPathComponent(LookFile.graphName)
        if let graphData = FileManager.default.contents(atPath: graphURL.path) {
            do {
                graph = try LookFile.decodeGraph(graphData)
                unknown += unknownKeys(graphData, file: LookFile.graphName, decode: LookFile.decodeGraph)
            } catch {
                problems.append("graph.json: " + describe(error))
            }
        }
        problems += LookValidator.problems(look, graph: graph)
        return result(out, problems: problems, unknown: unknown)
    }

    static func result(_ fields: [String: JSONValue], problems: [String], unknown: [String]) -> JSONValue {
        var out = fields
        out["ok"] = .bool(problems.isEmpty && unknown.isEmpty)
        out["problems"] = .array(problems.map { .string($0) })
        out["unknownKeys"] = .array(unknown.map { .string($0) })
        return .object(out)
    }

    /// Keys the decoder ignores, as paths like `look.json: dials[2].lable`. A key counts as unknown when
    /// putting a nonsense value in its place still reads as the same thing.
    static func unknownKeys<T: Equatable>(_ data: Data, file: String, decode: (Data) throws -> T) -> [String] {
        guard let raw = try? JSONDecoder().decode(JSONValue.self, from: data),
              let base = try? decode(JSONEncoder().encode(raw)) else { return [] }
        let probe = JSONValue.string("\u{1}layerthing-probe")
        var found: [String] = []

        func walk(_ value: JSONValue, _ path: [PathStep]) {
            switch value {
            case .object(let fields):
                for key in fields.keys.sorted() {
                    let here = path + [.key(key)]
                    let probed = replacing(raw, at: here[...], with: probe)
                    if let same = try? decode(JSONEncoder().encode(probed)), same == base {
                        found.append("\(file): " + describe(here))
                    } else if let child = fields[key] {
                        walk(child, here)
                    }
                }
            case .array(let items):
                for (i, item) in items.enumerated() { walk(item, path + [.index(i)]) }
            default:
                break
            }
        }
        walk(raw, [])
        return found
    }

    enum PathStep: Hashable {
        case key(String)
        case index(Int)
    }

    static func replacing(_ value: JSONValue, at path: ArraySlice<PathStep>, with new: JSONValue) -> JSONValue {
        guard let step = path.first else { return new }
        switch (step, value) {
        case (.key(let key), .object(var fields)):
            guard let child = fields[key] else { return value }
            fields[key] = replacing(child, at: path.dropFirst(), with: new)
            return .object(fields)
        case (.index(let i), .array(var items)) where items.indices.contains(i):
            items[i] = replacing(items[i], at: path.dropFirst(), with: new)
            return .array(items)
        default:
            return value
        }
    }

    static func describe(_ path: [PathStep]) -> String {
        var out = ""
        for step in path {
            switch step {
            case .key(let key): out += out.isEmpty ? key : "." + key
            case .index(let i): out += "[\(i)]"
            }
        }
        return out
    }

    /// A short reason for a failed read, naming where in the file it went wrong.
    static func describe(_ error: Error) -> String {
        func at(_ path: [CodingKey]) -> String {
            path.isEmpty ? "" : " at " + path.map { $0.intValue.map(String.init) ?? $0.stringValue }.joined(separator: ".")
        }
        switch error {
        case DecodingError.dataCorrupted(let context):
            let underlying = (context.underlyingError as NSError?)?.userInfo[NSDebugDescriptionErrorKey] as? String
            return underlying ?? context.debugDescription
        case DecodingError.keyNotFound(let key, let context):
            return "missing \"\(key.stringValue)\"" + at(context.codingPath)
        case DecodingError.typeMismatch(_, let context), DecodingError.valueNotFound(_, let context):
            return context.debugDescription + at(context.codingPath)
        default:
            return error.localizedDescription
        }
    }
}
