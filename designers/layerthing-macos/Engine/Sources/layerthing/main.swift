import Foundation
import LayerThingEngine

// `layerthing commands`, `layerthing call <command> '<json>'`, `layerthing check <folder>`, `layerthing render`,
// `layerthing export`, `layerthing mcp`.
// See docs/CONTRACT.md. stdout carries only results (or, under `mcp`, only protocol messages); everything
// else goes to stderr.

signal(SIGPIPE, SIG_IGN)

let usage = """
layerthing: drive a running LayerThing from the command line or from Claude.

  layerthing commands [--json]           List the commands (--json: the full catalog with params)
  layerthing call <command> ['<json>']   Run one command and print its result as JSON
  layerthing check <look folder>         Check a look folder without the app
  layerthing render <look folder> --out <file.png> [--size WxH] [--dials '<json>'] [--state <id>] [--time <s>]
                                         Draw a Metal look to a PNG without the app
  layerthing export <look folder> --output metal|web --to <folder> [render options]
                                         Write the look out so it runs without LayerThing (docs/EXPORT.md)
  layerthing mcp                         Serve MCP on stdin and stdout, one tool per command

The app listens on \(ControlPaths.socket.path).
Set LAYERTHING_SOCKET to talk to another socket; the app isn't launched then.
Otherwise a call starts LayerThing in the background when it isn't running: the app at LAYERTHING_APP
if set, else the CODEX build in this source tree, else the app registered as \(ControlPaths.bundleID).

render and export: --size takes WxH or a size preset (default: the look's first preset, else 1:1);
--dials changes dials from their defaults; --state starts the state's layer in that state; --time is
seconds on the canvas clock (default: 0 with --state, else once every transition has finished).
export --output metal draws reference.png with these.

Exit codes: 0 done, 1 the app answered with an error (or check found problems), 2 usage,
3 LayerThing isn't running and couldn't be started, 4 no answer in time, 5 connection refused or broken.
"""

enum Exit {
    static let done: Int32 = 0
    static let commandError: Int32 = 1
    static let usage: Int32 = 2
    static let notRunning: Int32 = 3
    static let timedOut: Int32 = 4
    static let refused: Int32 = 5

    static func code(for error: Error) -> Int32 {
        switch error {
        case ControlClientError.unreachable: notRunning
        case ControlClientError.timedOut: timedOut
        case ControlClientError.connectionFailed, ControlClientError.badReply: refused
        default: commandError
        }
    }
}

func printError(_ message: String) {
    FileHandle.standardError.write(Data((message + "\n").utf8))
}

/// Sends commands to the app, starting it first if it isn't running.
struct App {
    let client: ControlClient
    /// Only for the app's own socket: with LAYERTHING_SOCKET set, starting the app wouldn't help.
    let canLaunch: Bool
    /// The app to start, or nil to start whichever app macOS has registered for the bundle id.
    let appURL: URL?
    let timeout: TimeInterval = 30

    init(environment: [String: String]) {
        if let override = environment["LAYERTHING_SOCKET"], !override.isEmpty {
            let url = URL(fileURLWithPath: (override as NSString).expandingTildeInPath).standardizedFileURL
            client = ControlClient(socketPath: url)
            canLaunch = url.path == ControlPaths.socket.standardizedFileURL.path
        } else {
            client = ControlClient()
            canLaunch = true
        }
        let executable = Bundle.main.executableURL ?? URL(fileURLWithPath: CommandLine.arguments[0])
        appURL = ControlPaths.appToLaunch(environment: environment, executable: executable)
    }

    func call(_ command: String, _ params: [String: JSONValue]) throws -> JSONValue {
        // Checking a look folder needs no app.
        if command == CommandName.lookCheck.rawValue { return try checkLook(params) }
        do {
            return try client.sendSync(command, params: params, timeout: timeout)
        } catch ControlClientError.unreachable(let message) {
            guard canLaunch else {
                throw ControlClientError.unreachable(message + " LAYERTHING_SOCKET is set, so LayerThing wasn't started.")
            }
            try launch()
            return try client.sendSync(command, params: params, timeout: timeout)
        }
    }

    /// The running app's catalog, without starting the app. Nil when it isn't running or predates `app.commands`.
    func runningCatalog() -> [CommandSpec]? {
        guard let result = try? client.sendSync(CommandName.appCommands.rawValue, timeout: 5),
              let commands = result["commands"],
              let data = try? JSONEncoder().encode(commands) else { return nil }
        return try? JSONDecoder().decode([CommandSpec].self, from: data)
    }

    func checkLook(_ params: [String: JSONValue]) throws -> JSONValue {
        guard let path = params["path"]?.string, !path.isEmpty else { throw CommandError("Give a path to a look folder") }
        return LookCheck.run(folder: URL(fileURLWithPath: (path as NSString).expandingTildeInPath))
    }

    /// `open -g` (in the background, never taking focus), then wait up to 10 s for the socket to accept connections.
    func launch() throws {
        let target = appURL?.path ?? ControlPaths.bundleID
        printError("layerthing: starting \(target)")
        let open = Process()
        open.executableURL = URL(fileURLWithPath: "/usr/bin/open")
        open.arguments = appURL.map { ["-g", "-a", $0.path] } ?? ["-g", "-b", ControlPaths.bundleID]
        let errors = Pipe()
        open.standardOutput = FileHandle.nullDevice
        open.standardError = errors
        open.standardInput = FileHandle.nullDevice
        do {
            try open.run()
        } catch {
            throw ControlClientError.unreachable("LayerThing isn't running, and /usr/bin/open couldn't start: \(error.localizedDescription)")
        }
        open.waitUntilExit()
        guard open.terminationStatus == 0 else {
            let said = String(decoding: errors.fileHandleForReading.readDataToEndOfFile(), as: UTF8.self)
                .trimmingCharacters(in: .whitespacesAndNewlines)
            throw ControlClientError.unreachable(
                "LayerThing isn't running and couldn't be started (open \(open.arguments!.joined(separator: " ")): \(said)). "
                + "Build it with make build, or set LAYERTHING_APP to its path.")
        }
        let deadline = Date().addingTimeInterval(10)
        while Date() < deadline {
            if client.isListening { return }
            usleep(100_000)
        }
        throw ControlClientError.unreachable(
            "Started \(target), but it didn't open its control socket at \(client.socketPath.path) within 10 s.")
    }
}

func listCommands(_ arguments: [String]) -> Int32 {
    switch arguments {
    case []:
        let width = CommandCatalog.all.map(\.name.count).max() ?? 0
        for spec in CommandCatalog.all {
            print(spec.name.padding(toLength: width + 2, withPad: " ", startingAt: 0) + spec.summary)
        }
        return Exit.done
    case ["--json"]:
        let encoder = JSONEncoder()
        encoder.outputFormatting = [.prettyPrinted, .sortedKeys, .withoutEscapingSlashes]
        guard let data = try? encoder.encode(CommandCatalog.all) else { return Exit.commandError }
        print(String(decoding: data, as: UTF8.self))
        return Exit.done
    default:
        printError("Usage: layerthing commands [--json]")
        return Exit.usage
    }
}

func runCall(_ arguments: [String], app: App) -> Int32 {
    guard let command = arguments.first, arguments.count <= 2 else {
        printError("Usage: layerthing call <command> ['<json params>']")
        return Exit.usage
    }
    guard CommandName(rawValue: command) != nil else {
        printError("Unknown command \"\(command)\". Run `layerthing commands` to list them.")
        return Exit.usage
    }
    var params: [String: JSONValue] = [:]
    if arguments.count == 2 {
        guard let parsed = try? JSONDecoder().decode(JSONValue.self, from: Data(arguments[1].utf8)), let object = parsed.object else {
            printError("Params must be a JSON object, like '{\"canvas\": \"c1\"}'.")
            return Exit.usage
        }
        params = object
    }
    do {
        print(MCPServer.pretty(try app.call(command, params)))
        return Exit.done
    } catch {
        printError(error.localizedDescription)
        return Exit.code(for: error)
    }
}

func runCheck(_ arguments: [String], app: App) -> Int32 {
    guard arguments.count == 1 else {
        printError("Usage: layerthing check <look folder>")
        return Exit.usage
    }
    do {
        let result = try app.checkLook(["path": .string(arguments[0])])
        print(MCPServer.pretty(result))
        return result["ok"] == true ? Exit.done : Exit.commandError
    } catch {
        printError(error.localizedDescription)
        return Exit.usage
    }
}

/// `--name value` options after one positional argument. Nil (after printing why) when they don't parse.
func options(_ arguments: [String], allowed: Set<String>, usage: String) -> (folder: String, values: [String: String])? {
    guard let folder = arguments.first, !folder.hasPrefix("--") else {
        printError(usage)
        return nil
    }
    var values: [String: String] = [:]
    var rest = arguments.dropFirst()
    while let name = rest.first {
        rest = rest.dropFirst()
        guard name.hasPrefix("--"), allowed.contains(String(name.dropFirst(2))), let value = rest.first else {
            printError(allowed.contains(String(name.dropFirst(2))) ? "\(name) needs a value.\n\n" + usage : "Unknown option \"\(name)\".\n\n" + usage)
            return nil
        }
        values[String(name.dropFirst(2))] = value
        rest = rest.dropFirst()
    }
    return (folder, values)
}

func path(_ text: String) -> URL {
    URL(fileURLWithPath: (text as NSString).expandingTildeInPath).standardizedFileURL
}

/// The render request from `--size`, `--dials`, `--state` and `--time`. Throws a usage message.
func renderRequest(_ values: [String: String], folder: URL) throws -> Render.Request {
    let look = try LookFile.loadLook(folder: folder)
    var request = Render.Request(width: 0, height: 0)
    (request.width, request.height) = Render.defaultSize(for: look)
    if let text = values["size"] {
        guard let size = Render.size(text) else { throw UsageError("--size takes WxH, like 1080x1350, or a size preset id, like 4:5.") }
        (request.width, request.height) = size
    }
    if let text = values["dials"] {
        guard let parsed = try? JSONDecoder().decode(JSONValue.self, from: Data(text.utf8)), let object = parsed.object else {
            throw UsageError("--dials takes a JSON object, like '{\"ink1\": \"#ff48b0\", \"scale\": 1.2}'.")
        }
        request.dials = object
    }
    request.state = values["state"]
    if let text = values["time"] {
        guard let time = Double(text), time.isFinite, time >= 0 else { throw UsageError("--time takes seconds, 0 or more.") }
        request.time = time
    }
    return request
}

struct UsageError: Error { let message: String; init(_ message: String) { self.message = message } }

/// The spice drawer and bridge: in the source tree this binary was built in, else the one holding the look.
func sourceRoot(near folder: URL) throws -> URL {
    let executable = Bundle.main.executableURL ?? URL(fileURLWithPath: CommandLine.arguments[0])
    guard let root = Export.sourceRoot(near: [executable.deletingLastPathComponent(), folder]) else {
        throw CommandError("Can't find the spice drawer: no folder with libs/spices/ and libs/bridge/ above this layerthing or the look.")
    }
    return root
}

let renderUsage = "Usage: layerthing render <look folder> --out <file.png> [--size WxH] [--dials '<json>'] [--state <id>] [--time <seconds>]"

func runRender(_ arguments: [String]) -> Int32 {
    guard let (folderText, values) = options(arguments, allowed: ["out", "size", "dials", "state", "time"], usage: renderUsage) else {
        return Exit.usage
    }
    guard let outText = values["out"] else {
        printError("render needs --out <file.png>.\n\n" + renderUsage)
        return Exit.usage
    }
    let out = path(outText)
    guard out.pathExtension.lowercased() == "png" else {
        printError("--out must end in .png.")
        return Exit.usage
    }
    if FileManager.default.fileExists(atPath: out.path), (try? Render.readPNG(out)) == nil {
        printError("\(out.path) is there and isn't a PNG; render won't replace it.")
        return Exit.usage
    }
    let folder = path(folderText)
    do {
        let request = try renderRequest(values, folder: folder)
        let root = try sourceRoot(near: folder)
        let picture = try Render.look(folder: folder, spices: root.appendingPathComponent("libs/spices"), request: request)
        try Render.writePNG(picture, to: out)
        print(out.path)
        return Exit.done
    } catch let error as UsageError {
        printError(error.message)
        return Exit.usage
    } catch {
        printError(error.localizedDescription)
        return Exit.commandError
    }
}

let exportUsage = "Usage: layerthing export <look folder> --output metal|web --to <folder> [--size WxH] [--dials '<json>'] [--state <id>] [--time <seconds>]"

func runExport(_ arguments: [String]) -> Int32 {
    guard let (folderText, values) = options(arguments, allowed: ["output", "to", "size", "dials", "state", "time"], usage: exportUsage) else {
        return Exit.usage
    }
    guard let output = values["output"].flatMap(Export.Output.init(rawValue:)), let toText = values["to"] else {
        printError("export needs --output metal or --output web, and --to <folder>.\n\n" + exportUsage)
        return Exit.usage
    }
    if output == .web, let extra = ["size", "dials", "state", "time"].first(where: { values[$0] != nil }) {
        printError("--\(extra) is for Metal exports, which draw a reference.png; a web export draws nothing.")
        return Exit.usage
    }
    let folder = path(folderText), destination = path(toText)
    do {
        let root = try sourceRoot(near: folder)
        let spices = root.appendingPathComponent("libs/spices")
        let result: Export.Result
        switch output {
        case .metal:
            result = try Export.metal(folder: folder, spices: spices, to: destination, request: try renderRequest(values, folder: folder))
        case .web:
            result = try Export.web(folder: folder, spices: spices, bridge: root.appendingPathComponent("libs/bridge/layerthing.js"), to: destination)
        }
        print(MCPServer.pretty(["folder": .string(result.folder.path), "files": .array(result.files.map { .string($0) })]))
        return Exit.done
    } catch let error as UsageError {
        printError(error.message)
        return Exit.usage
    } catch {
        printError(error.localizedDescription)
        return Exit.commandError
    }
}

func runMCP(app: App) {
    let server = MCPServer(catalog: { app.runningCatalog() }) { command, params in try app.call(command, params) }
    printError("layerthing mcp: serving \(CommandCatalog.all.count) tools for \(app.client.socketPath.path)")
    while let line = readLine(strippingNewline: true) {
        guard let reply = server.reply(to: line) else { continue }
        FileHandle.standardOutput.write(Data((reply + "\n").utf8))
    }
}

let arguments = Array(CommandLine.arguments.dropFirst())
let app = App(environment: ProcessInfo.processInfo.environment)
switch arguments.first {
case "commands":
    exit(listCommands(Array(arguments.dropFirst())))
case "call":
    exit(runCall(Array(arguments.dropFirst()), app: app))
case "check":
    exit(runCheck(Array(arguments.dropFirst()), app: app))
case "render":
    exit(runRender(Array(arguments.dropFirst())))
case "export":
    exit(runExport(Array(arguments.dropFirst())))
case "mcp":
    runMCP(app: app)
case nil, "help", "-h", "--help":
    print(usage)
default:
    printError("Unknown subcommand \"\(arguments[0])\".\n\n" + usage)
    exit(Exit.usage)
}
