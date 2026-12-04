import Darwin
import Foundation
import LayerThingEngine

// A closed MCP client or pipe makes writes fail with EPIPE instead of killing the process.
signal(SIGPIPE, SIG_IGN)
exit(CLI.main(Array(ProcessInfo.processInfo.arguments.dropFirst())))

/// `layerthing`: drives LayerThing through its control socket, checks looks, and renders and exports
/// Metal and web looks offline. Every subcommand returns its exit status; nothing else calls `exit`.
enum CLI {
    static let version = "0.1"

    /// Exit statuses, as the usage text lists them.
    enum Status {
        static let done: Int32 = 0
        static let failed: Int32 = 1
        static let usage: Int32 = 2
        static let notRunning: Int32 = 3
        static let timedOut: Int32 = 4
        static let broken: Int32 = 5
    }

    /// Ends a subcommand with a message for stderr.
    struct Stop: Error {
        var status: Int32
        var message: String

        static func usage(_ message: String) -> Stop { Stop(status: Status.usage, message: message) }
    }

    /// How long a send waits for the app's answer, and how long a started app has to start listening.
    static let defaultTimeout = 30.0
    static let launchWait = 10.0

    static let usageText = """
    layerthing \(version): drive LayerThing from a shell or an MCP client.

    Usage:
      layerthing commands [--json]         List the commands the app answers.
      layerthing call <command> [params]   Run one command; params is a JSON object. [--timeout seconds]
      layerthing check <look>              Check a look folder without the app.
      layerthing render <look> --out <file.png>
                [--size WxH|preset] [--dials JSON] [--state id] [--time seconds]
                                           Draw a Metal look offline.
      layerthing export <look> --output metal|web --to <folder>
                [--size WxH|preset] [--dials JSON] [--state id] [--time seconds]   (Metal only)
                                           Write a look out for use without LayerThing.
      layerthing mcp                       Serve every command as an MCP tool over stdin and stdout.
      layerthing help                      Show this.

    Examples:
      layerthing call app.status
      layerthing call dials.set '{"canvas": "c1", "values": {"stripes": 30}}'
      layerthing render examples/specks --size 4:5 --out specks.png

    Exit status: 0 done, 1 the command failed, 2 bad usage, 3 LayerThing isn't running,
    4 LayerThing didn't answer in time, 5 the connection broke.

    Environment:
      LAYERTHING_SOCKET  Talk to this control socket instead, and never start the app.
      LAYERTHING_APP     The app to start when LayerThing isn't running.
    """

    static func main(_ arguments: [String]) -> Int32 {
        guard let verb = arguments.first else {
            out(usageText + "\n")
            return Status.done
        }
        let rest = Array(arguments.dropFirst())
        do {
            switch verb {
            case "commands": return try commands(rest)
            case "call": return try call(rest)
            case "check": return try check(rest)
            case "render": return try render(rest)
            case "export": return try export(rest)
            case "mcp": return try mcp(rest)
            case "help", "--help", "-h":
                out(usageText + "\n")
                return Status.done
            case "version", "--version":
                out("layerthing \(version)\n")
                return Status.done
            default:
                throw Stop.usage("Unknown subcommand \"\(verb)\". Subcommands: commands, call, check, render, export, mcp, help.")
            }
        } catch {
            return report(error)
        }
    }

    /// Says what went wrong and picks the exit status for it.
    static func report(_ error: Error) -> Int32 {
        switch error {
        case let stop as Stop:
            say(stop.message)
            return stop.status
        case let error as CommandError:
            say(error.message)
            return Status.failed
        case let error as ControlClientError:
            say(error.message)
            switch error {
            case .unreachable: return Status.notRunning
            case .timedOut: return Status.timedOut
            case .connectionFailed, .badReply: return Status.broken
            }
        default:
            say(error.localizedDescription)
            return Status.failed
        }
    }

    // MARK: - commands

    static func commands(_ arguments: [String]) throws -> Int32 {
        let options = try Options(arguments, for: "commands", flags: ["json"])
        guard options.positional.isEmpty else { throw Stop.usage("commands takes no arguments; --json lists them as JSON.") }
        if options.flags.contains("json") {
            out(try pretty(CommandCatalog.all))
            return Status.done
        }
        let width = CommandCatalog.all.map(\.name.count).max() ?? 0
        var text = ""
        for spec in CommandCatalog.all {
            text += spec.name.padding(toLength: width + 2, withPad: " ", startingAt: 0) + spec.summary + "\n"
        }
        out(text)
        return Status.done
    }

    // MARK: - call

    static func call(_ arguments: [String]) throws -> Int32 {
        let options = try Options(arguments, for: "call", values: ["timeout"])
        guard let name = options.positional.first, options.positional.count <= 2 else {
            throw Stop.usage("Usage: layerthing call <command> [params-json] [--timeout seconds]. layerthing commands lists the commands.")
        }
        var params: [String: JSONValue] = [:]
        if options.positional.count == 2 {
            params = try object(options.positional[1], what: "Params", example: #"{"canvas": "c1"}"#)
        }
        var timeout = defaultTimeout
        if let text = options.values["timeout"] {
            guard let seconds = Double(text), seconds.isFinite, seconds > 0 else {
                throw Stop.usage("--timeout takes seconds, more than 0, not \(text).")
            }
            timeout = seconds
        }

        let result: JSONValue
        if name == CommandName.lookCheck.rawValue {
            result = try lookCheck(params)
        } else {
            guard isCommand(name) else {
                throw Stop.usage("Unknown command \"\(name)\". Commands: \(CommandName.allCases.map(\.rawValue).joined(separator: ", ")).")
            }
            result = try send(name, params, timeout: timeout)
        }
        out(try pretty(result))
        return Status.done
    }

    /// A command this build knows, or one a running app lists (an app newer than this CLI).
    static func isCommand(_ name: String) -> Bool {
        if CommandName(rawValue: name) != nil { return true }
        return appCatalog()?.contains { $0.name == name } ?? false
    }

    // MARK: - check

    static func check(_ arguments: [String]) throws -> Int32 {
        let options = try Options(arguments, for: "check")
        guard options.positional.count == 1 else { throw Stop.usage("Usage: layerthing check <look-folder>") }
        let result = LookCheck.run(folder: absolute(options.positional[0]))
        out(try pretty(result))
        return result["ok"] == true ? Status.done : Status.failed
    }

    /// look.check, which reads files and needs no app.
    static func lookCheck(_ params: [String: JSONValue]) throws -> JSONValue {
        guard let path = params["path"]?.string, !path.isEmpty else {
            throw CommandError("look.check needs \"path\": a look folder, or its look.json.")
        }
        return LookCheck.run(folder: absolute(path))
    }

    // MARK: - render

    static func render(_ arguments: [String]) throws -> Int32 {
        let options = try Options(arguments, for: "render", values: ["out", "size", "dials", "state", "time"])
        guard options.positional.count == 1 else {
            throw Stop.usage("Usage: layerthing render <look-folder> --out <file.png> [--size WxH|preset] [--dials JSON] [--state id] [--time seconds]")
        }
        guard let given = options.values["out"], !given.isEmpty else {
            throw Stop.usage("render needs --out <file.png>: where to write the picture.")
        }
        let destination = absolute(given)
        guard destination.pathExtension.lowercased() == "png" else { throw Stop.usage("--out must end in .png, not \(given).") }
        try checkReplaceable(destination)
        let moment = try Moment(options)

        let folder = lookFolder(options.positional[0])
        let look = try loadLook(folder)
        let picture = try Render.look(folder: folder, spices: spices(near: folder), request: moment.request(for: look))
        try Render.writePNG(picture, to: destination)
        out(destination.path + "\n")
        return Status.done
    }

    /// A render writes a PNG over a PNG, never over anything else.
    static func checkReplaceable(_ url: URL) throws {
        var isFolder: ObjCBool = false
        guard FileManager.default.fileExists(atPath: url.path, isDirectory: &isFolder) else { return }
        if isFolder.boolValue { throw Stop.usage("\(url.path) is a folder; --out takes a file ending in .png.") }
        let signature: [UInt8] = [0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A]
        let head = (try? FileHandle(forReadingFrom: url)).flatMap { handle -> Data? in
            defer { try? handle.close() }
            return try? handle.read(upToCount: signature.count)
        }
        guard let head, Array(head) == signature else {
            throw Stop.usage("\(url.path) is already there and isn't a PNG, so it was left alone.")
        }
    }

    /// The size, dials, state and time options of render and a Metal export.
    struct Moment {
        var size: (Int, Int)?
        var dials: [String: JSONValue] = [:]
        var state: String?
        var time: Double?

        static let options = ["size", "dials", "state", "time"]

        init(_ options: Options) throws {
            if let text = options.values["size"] {
                guard let pixels = Render.size(text) else {
                    let presets = SizePreset.all.map(\.id).joined(separator: ", ")
                    throw Stop.usage("--size takes WxH in pixels or a size preset (\(presets)), not \(text).")
                }
                size = pixels
            }
            if let text = options.values["dials"] {
                dials = try CLI.object(text, what: "--dials", example: #"{"amount": 0.5}"#)
            }
            if let text = options.values["state"] {
                guard !text.isEmpty else { throw Stop.usage("--state takes a state id.") }
                state = text
            }
            if let text = options.values["time"] {
                guard let seconds = Double(text), seconds.isFinite, seconds >= 0 else {
                    throw Stop.usage("--time takes seconds, 0 or more, not \(text).")
                }
                time = seconds
            }
        }

        func request(for look: Look) -> Render.Request {
            let (width, height) = size ?? Render.defaultSize(for: look)
            return Render.Request(width: width, height: height, dials: dials, state: state, time: time)
        }
    }

    // MARK: - export

    static func export(_ arguments: [String]) throws -> Int32 {
        let options = try Options(arguments, for: "export", values: ["output", "to"] + Moment.options)
        guard options.positional.count == 1 else {
            throw Stop.usage("Usage: layerthing export <look-folder> --output metal|web --to <folder> [--size WxH|preset] [--dials JSON] [--state id] [--time seconds]")
        }
        var kind: Export.Output?
        if let text = options.values["output"] {
            guard let given = Export.Output(rawValue: text) else {
                throw Stop.usage("--output takes \(Export.Output.allCases.map(\.rawValue).joined(separator: " or ")), not \(text).")
            }
            kind = given
        }
        guard let given = options.values["to"], !given.isEmpty else {
            throw Stop.usage("export needs --to <folder>: a new or empty folder to write into.")
        }
        if kind == .web { try refuseMoment(options) }
        let moment = try Moment(options)

        let folder = lookFolder(options.positional[0])
        let destination = absolute(given)
        let look = try loadLook(folder)
        guard let output = kind ?? look.outputs.lazy.compactMap({ Export.Output(rawValue: $0.kind.rawValue) }).first else {
            throw CommandError("\(look.name) has no Metal or web output to export.")
        }
        if output == .web { try refuseMoment(options) }

        let root = sourceRoot(near: folder)
        let result: Export.Result
        switch output {
        case .metal:
            result = try Export.metal(folder: folder, spices: spices(near: folder), to: destination,
                                      request: moment.request(for: look))
        case .web:
            guard let root else {
                throw CommandError("Couldn't find LayerThing's source tree (the folder with Spices and Bridge/layerthing.js) "
                                   + "above \(folder.path), this program or the current folder, so there's no bridge to export with.")
            }
            result = try Export.web(folder: folder, spices: root.appendingPathComponent("Spices"),
                                    bridge: root.appendingPathComponent("Bridge/layerthing.js"), to: destination)
        }
        let summary: JSONValue = ["folder": .string(result.folder.path), "files": .array(result.files.map(JSONValue.string))]
        out(try pretty(summary))
        return Status.done
    }

    /// A web export copies the look as it is, so it takes no size, dials, state or time.
    static func refuseMoment(_ options: Options) throws {
        if let option = Moment.options.first(where: { options.values[$0] != nil }) {
            throw Stop.usage("--\(option) is for a Metal export; a web export copies the look as it is.")
        }
    }

    // MARK: - mcp

    static func mcp(_ arguments: [String]) throws -> Int32 {
        guard arguments.isEmpty else { throw Stop.usage("mcp takes no arguments. Add it to an MCP client as the command: layerthing mcp") }
        let server = MCPServer(version: version, catalog: { CLI.appCatalog() }, call: { command, params in
            try CLI.mcpCall(command, params)
        })
        say("layerthing mcp: serving LayerThing's commands as tools on stdin and stdout (control socket \(socket.path))")
        server.serve()
        return Status.done
    }

    /// One tool call: look.check here, everything else by the app.
    static func mcpCall(_ command: String, _ params: [String: JSONValue]) throws -> JSONValue {
        if command == CommandName.lookCheck.rawValue { return try lookCheck(params) }
        return try send(command, params, timeout: defaultTimeout)
    }

    /// The running app's own catalog, or nil when it isn't running or doesn't give one. Never starts the app.
    static func appCatalog() -> [CommandSpec]? {
        let client = ControlClient(socketPath: socket)
        guard let answer = try? client.sendSync(CommandName.appCommands.rawValue, timeout: 5) else { return nil }
        let list: JSONValue? = answer.array != nil ? answer : answer["commands"]
        guard let list, list.array != nil,
              let data = try? JSONEncoder().encode(list),
              let specs = try? JSONDecoder().decode([CommandSpec].self, from: data),
              !specs.isEmpty else { return nil }
        return specs
    }

    // MARK: - Reaching the app

    /// `LAYERTHING_SOCKET`, when it's set.
    static var socketOverride: String? {
        guard let path = ProcessInfo.processInfo.environment["LAYERTHING_SOCKET"], !path.isEmpty else { return nil }
        return path
    }

    static var socket: URL { socketOverride.map { URL(fileURLWithPath: $0) } ?? ControlPaths.socket }

    /// Sends one command, starting LayerThing first if it isn't running.
    static func send(_ command: String, _ params: [String: JSONValue], timeout: Double) throws -> JSONValue {
        let client = try reach()
        do {
            return try client.sendSync(command, params: params, timeout: timeout)
        } catch ControlClientError.unreachable(let message) where socketOverride != nil {
            throw ControlClientError.unreachable(message + " LAYERTHING_SOCKET is set, so LayerThing wasn't started.")
        }
    }

    /// A client for the app. When nothing listens at the usual socket, LayerThing is started and given
    /// `launchWait` seconds to listen. A `LAYERTHING_SOCKET` override never starts anything.
    static func reach() throws -> ControlClient {
        let client = ControlClient(socketPath: socket)
        if socketOverride != nil || client.isListening { return client }
        try launch()
        let deadline = Date().addingTimeInterval(launchWait)
        repeat {
            if client.isListening { return client }
            Thread.sleep(forTimeInterval: 0.1)
        } while Date() < deadline
        throw ControlClientError.unreachable(
            "LayerThing was started but isn't listening at \(client.socketPath.path) after \(Int(launchWait)) s.")
    }

    /// Opens LayerThing in the background: `LAYERTHING_APP`, else the build in this program's source tree,
    /// else whatever app has the bundle id.
    static func launch() throws {
        let app = ControlPaths.appToLaunch(environment: ProcessInfo.processInfo.environment, executable: executable)
        let what = app?.path ?? ControlPaths.bundleID
        say("layerthing: starting LayerThing (\(what))")
        let open = Process()
        open.executableURL = URL(fileURLWithPath: "/usr/bin/open")
        open.arguments = ["-g"] + (app.map { ["-a", $0.path] } ?? ["-b", ControlPaths.bundleID])
        let errors = Pipe()
        open.standardInput = FileHandle.nullDevice
        open.standardOutput = FileHandle.nullDevice
        open.standardError = errors
        do {
            try open.run()
        } catch {
            throw ControlClientError.unreachable("LayerThing isn't running, and /usr/bin/open couldn't run: \(error.localizedDescription)")
        }
        let said = String(decoding: errors.fileHandleForReading.readDataToEndOfFile(), as: UTF8.self)
            .trimmingCharacters(in: .whitespacesAndNewlines)
        open.waitUntilExit()
        guard open.terminationStatus == 0 else {
            var message = "LayerThing isn't running, and it couldn't be started from \(what)"
            message += said.isEmpty ? "." : ": \(said)"
            message += " Set LAYERTHING_APP to the LayerThing app to start."
            throw ControlClientError.unreachable(message)
        }
    }

    // MARK: - Files

    static var currentFolder: URL { URL(fileURLWithPath: FileManager.default.currentDirectoryPath, isDirectory: true) }

    /// This program, symlinks resolved, so a linked copy still finds its source tree.
    static var executable: URL {
        let url = Bundle.main.executableURL ?? URL(fileURLWithPath: ProcessInfo.processInfo.arguments.first ?? "layerthing",
                                                    relativeTo: currentFolder)
        return url.standardizedFileURL.resolvingSymlinksInPath()
    }

    /// A path from the command line, as an absolute file URL.
    static func absolute(_ path: String) -> URL {
        URL(fileURLWithPath: (path as NSString).expandingTildeInPath, relativeTo: currentFolder).standardizedFileURL
    }

    /// A look folder from the command line; its look.json means the folder.
    static func lookFolder(_ path: String) -> URL {
        let url = absolute(path)
        return url.lastPathComponent == LookFile.lookName ? url.deletingLastPathComponent() : url
    }

    /// The source tree with Spices and the bridge: above the look, above this program, or above the current folder.
    static func sourceRoot(near folder: URL) -> URL? {
        Export.sourceRoot(near: [folder, executable, currentFolder])
    }

    /// The spice drawer: the source tree's, else the nearest `Spices` folder above the look, this program
    /// or the current folder. A Metal look needs no bridge, so a tree without one still lends its spices.
    static func spices(near folder: URL) -> URL? {
        if let root = sourceRoot(near: folder) { return root.appendingPathComponent("Spices", isDirectory: true) }
        for place in [folder, executable, currentFolder] {
            var path = place.resolvingSymlinksInPath().path
            while true {
                var isFolder: ObjCBool = false
                let drawer = (path as NSString).appendingPathComponent("Spices")
                if FileManager.default.fileExists(atPath: drawer, isDirectory: &isFolder), isFolder.boolValue {
                    return URL(fileURLWithPath: drawer, isDirectory: true)
                }
                let parent = (path as NSString).deletingLastPathComponent
                if parent == path || parent.isEmpty { break }
                path = parent
            }
        }
        return nil
    }

    /// The look, or the first thing look.check finds wrong with it.
    static func loadLook(_ folder: URL) throws -> Look {
        do {
            return try LookFile.loadLook(folder: folder)
        } catch {
            let problem = LookCheck.run(folder: folder)["problems"]?.array?.first?.string
            if let problem, problem.hasPrefix("No ") { throw CommandError(problem) }
            throw CommandError("Couldn't read the look in \(folder.path): \(problem ?? error.localizedDescription)")
        }
    }

    // MARK: - Arguments and output

    /// A JSON object given on the command line.
    static func object(_ text: String, what: String, example: String) throws -> [String: JSONValue] {
        guard let value = try? JSONDecoder().decode(JSONValue.self, from: Data(text.utf8)) else {
            throw Stop.usage("\(what) must be a JSON object, like \(example); \(text) isn't JSON.")
        }
        guard case .object(let fields) = value else {
            throw Stop.usage("\(what) must be a JSON object, like \(example), not \(text).")
        }
        return fields
    }

    /// Indented JSON with sorted keys and a newline.
    static func pretty<Value: Encodable>(_ value: Value) throws -> String {
        do {
            return String(decoding: try LookFile.encode(value), as: UTF8.self) + "\n"
        } catch {
            throw CommandError("The result couldn't be written as JSON: \(error.localizedDescription)")
        }
    }

    static func out(_ text: String) {
        try? FileHandle.standardOutput.write(contentsOf: Data(text.utf8))
    }

    /// A line on stderr.
    static func say(_ text: String) {
        try? FileHandle.standardError.write(contentsOf: Data((text + "\n").utf8))
    }
}

/// Positional arguments, `--name value` (or `--name=value`) options and `--flag`s. Anything after `--`
/// is positional. An option the subcommand doesn't take is a usage error.
struct Options {
    var positional: [String] = []
    var values: [String: String] = [:]
    var flags: Set<String> = []

    init(_ arguments: [String], for verb: String, values valued: [String] = [], flags switches: Set<String> = []) throws {
        var index = 0
        var onlyPositional = false
        while index < arguments.count {
            let argument = arguments[index]
            index += 1
            if onlyPositional || !argument.hasPrefix("--") {
                positional.append(argument)
                continue
            }
            if argument == "--" {
                onlyPositional = true
                continue
            }
            var name = String(argument.dropFirst(2))
            var inline: String?
            if let equals = name.firstIndex(of: "=") {
                inline = String(name[name.index(after: equals)...])
                name = String(name[..<equals])
            }
            if switches.contains(name) {
                guard inline == nil else { throw CLI.Stop.usage("--\(name) takes no value.") }
                flags.insert(name)
            } else if valued.contains(name) {
                guard values[name] == nil else { throw CLI.Stop.usage("--\(name) is given twice.") }
                if let inline {
                    values[name] = inline
                } else {
                    guard index < arguments.count else { throw CLI.Stop.usage("--\(name) needs a value.") }
                    values[name] = arguments[index]
                    index += 1
                }
            } else {
                let listed = (valued + switches.sorted()).map { "--\($0)" }
                let known = listed.isEmpty ? " It takes no options." : " Its options: \(listed.joined(separator: ", "))."
                throw CLI.Stop.usage("Unknown option --\(name) for \(verb).\(known)")
            }
        }
    }
}
