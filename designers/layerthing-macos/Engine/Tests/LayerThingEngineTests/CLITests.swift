import Foundation
import Testing
@testable import LayerThingEngine

/// The built `layerthing` binary, next to the test bundle in the build products folder.
func layerthingBinary() throws -> URL {
    let url = Bundle(for: FakeHandler.self).bundleURL.deletingLastPathComponent().appendingPathComponent("layerthing")
    try #require(FileManager.default.isExecutableFile(atPath: url.path), "No layerthing binary at \(url.path); run swift build first")
    return url
}

struct Run {
    var status: Int32
    var out: String
    var err: String
    var seconds: Double
}

/// Runs the CLI with LAYERTHING_SOCKET aimed at `socket`, feeding `input` on stdin.
///
/// The child runs against regular files in a scratch folder of its own, not pipes: stdin is a file
/// holding `input` (so EOF is always there, even when it's empty), stdout and stderr go to files
/// read back after the child exits. Nothing has to drain while the child runs, so nothing can
/// deadlock on a full pipe. The wait for the child happens on a thread of its own (`offPool`):
/// tests that run the CLI against an in-process `ControlServer` need the cooperative pool free for
/// the server's tasks.
func runCLI(_ arguments: [String], socket: URL, input: String = "", directory: URL? = nil) async throws -> Run {
    let binary = try layerthingBinary()
    return try await offPool {
        let files = FileManager.default
        let scratch = files.temporaryDirectory.appendingPathComponent("lt-cli-\(UUID().uuidString)", isDirectory: true)
        try files.createDirectory(at: scratch, withIntermediateDirectories: true)
        defer { try? files.removeItem(at: scratch) }
        let inURL = scratch.appendingPathComponent("stdin")
        let outURL = scratch.appendingPathComponent("stdout")
        let errURL = scratch.appendingPathComponent("stderr")
        try Data(input.utf8).write(to: inURL)
        try Data().write(to: outURL)
        try Data().write(to: errURL)

        let stdin = try FileHandle(forReadingFrom: inURL)
        defer { try? stdin.close() }
        let stdout = try FileHandle(forWritingTo: outURL)
        defer { try? stdout.close() }
        let stderr = try FileHandle(forWritingTo: errURL)
        defer { try? stderr.close() }

        let process = Process()
        process.executableURL = binary
        process.arguments = arguments
        var environment = ProcessInfo.processInfo.environment
        environment["LAYERTHING_SOCKET"] = socket.path
        process.environment = environment
        if let directory { process.currentDirectoryURL = directory }
        process.standardInput = stdin
        process.standardOutput = stdout
        process.standardError = stderr
        let start = Date()
        try process.run()
        process.waitUntilExit()
        let seconds = Date().timeIntervalSince(start)

        let out = String(decoding: try Data(contentsOf: outURL), as: UTF8.self)
        let err = String(decoding: try Data(contentsOf: errURL), as: UTF8.self)
        return Run(status: process.terminationStatus, out: out, err: err, seconds: seconds)
    }
}

@Test func cliCallPrintsResultsAndErrors() async throws {
    let path = tempSocketPath()
    let server = ControlServer(socketPath: path, handler: FakeHandler())
    try server.start()
    defer { server.stop() }

    let status = try await runCLI(["call", "app.status"], socket: path)
    #expect(status.status == 0)
    #expect(status.out == "{\n  \"boards\" : [\n    \"b1\"\n  ],\n  \"errors\" : [\n\n  ]\n}\n")
    #expect(status.err == "")

    let set = try await runCLI(["call", "dials.set", ##"{"canvas": "c1", "values": {"ink1": "#ff48b0"}}"##], socket: path)
    #expect(set.status == 0)
    #expect(try JSONDecoder().decode(JSONValue.self, from: Data(set.out.utf8)) == ["values": ["ink1": "#ff48b0"]])

    let failed = try await runCLI(["call", "canvas.close", #"{"canvas": "c9"}"#], socket: path)
    #expect(failed.status == 1)
    #expect(failed.out == "")
    #expect(failed.err == "No canvas c9. Canvases: c1, c2\n")

    let unknown = try await runCLI(["call", "canvas.explode"], socket: path)
    #expect(unknown.status == 2)
    #expect(unknown.err.hasPrefix("Unknown command \"canvas.explode\""))

    let badParams = try await runCLI(["call", "dials.get", "[1]"], socket: path)
    #expect(badParams.status == 2)
    #expect(badParams.err.hasPrefix("Params must be a JSON object"))

    let commands = try await runCLI(["commands"], socket: path)
    #expect(commands.status == 0)
    #expect(commands.out.split(separator: "\n").map { String($0.split(separator: " ").first ?? "") }
        == CommandName.allCases.map(\.rawValue))

    let json = try await runCLI(["commands", "--json"], socket: path)
    #expect(json.status == 0)
    #expect(try JSONDecoder().decode([CommandSpec].self, from: Data(json.out.utf8)) == CommandCatalog.all)
    #expect(try await runCLI(["commands", "--yaml"], socket: path).status == 2)
}

@Test func cliWithOverrideNeverLaunchesTheApp() async throws {
    let path = tempSocketPath()
    let call = try await runCLI(["call", "app.status"], socket: path)
    #expect(call.status == 3)
    #expect(call.err.contains("there's no control socket at \(path.path)"))
    #expect(call.err.contains("LAYERTHING_SOCKET is set, so LayerThing wasn't started."))
    #expect(!call.err.contains("starting LayerThing"))
    #expect(call.seconds < 5)

    let mcp = try await runCLI(["mcp"], socket: path, input: """
    {"jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": {"name": "app_status", "arguments": {}}}

    """)
    let reply = try JSONDecoder().decode(JSONValue.self, from: Data(mcp.out.utf8))
    #expect(reply["result"]?["isError"] == true)
    #expect(reply["result"]?["content"]?.array?.first?["text"]?.string?.contains("LayerThing wasn't started") == true)
}

@Test func mcpEndToEnd() async throws {
    let path = tempSocketPath()
    let folder = URL(fileURLWithPath: "/tmp/lt-test-mcp-\(UUID().uuidString.prefix(8))")
    try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
    defer { try? FileManager.default.removeItem(at: folder) }
    let png = folder.appendingPathComponent("c1.png")
    try writePNG(width: 1080, height: 1080, to: png)

    let server = ControlServer(socketPath: path, handler: FakeHandler())
    try server.start()
    defer { server.stop() }

    let run = try await runCLI(["mcp"], socket: path, input: """
    {"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"test","version":"1"}}}
    {"jsonrpc":"2.0","method":"notifications/initialized"}
    {"jsonrpc":"2.0","id":2,"method":"tools/list"}
    {"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"dials_set","arguments":{"canvas":"c1","values":{"stripes":30}}}}
    {"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"canvas_screenshot","arguments":{"canvas":"c1","path":"\(png.path)"}}}
    {"jsonrpc":"2.0","id":5,"method":"tools/call","params":{"name":"canvas_close","arguments":{"canvas":"c9"}}}
    {"jsonrpc":"2.0","id":6,"method":"ping"}

    """)
    #expect(run.status == 0)
    // stdout holds protocol messages only: one JSON-RPC reply per request, in order.
    let lines = run.out.split(separator: "\n", omittingEmptySubsequences: false).dropLast()
    let replies = try lines.map { try JSONDecoder().decode(JSONValue.self, from: Data($0.utf8)) }
    #expect(replies.map { $0["id"] } == [1, 2, 3, 4, 5, 6])
    #expect(replies.allSatisfy { $0["jsonrpc"] == "2.0" })

    #expect(replies[0]["result"]?["protocolVersion"] == "2025-06-18")
    #expect(replies[0]["result"]?["serverInfo"]?["name"] == "layerthing")
    #expect(replies[1]["result"]?["tools"]?.array?.count == CommandName.allCases.count)
    #expect(replies[1]["result"]?["tools"]?.array?.first?["inputSchema"]?["type"] == "object")
    #expect(replies[2]["result"]?["content"]?.array?.first?["text"]?.string?.contains(#""stripes":30"#) == true)

    let shot = try #require(replies[3]["result"]?["content"]?.array)
    #expect(shot.map { $0["type"] } == ["text", "image"])
    #expect(shot[1]["mimeType"] == "image/png")
    #expect(Data(base64Encoded: shot[1]["data"]?.string ?? "") == FileManager.default.contents(atPath: png.path))

    #expect(replies[4]["result"]?["isError"] == true)
    #expect(replies[5]["result"] == [:])
    #expect(run.err.contains("layerthing mcp: serving"))
}

/// Writes a small synthetic look folder; `extra` lands in the first dial's JSON.
func writeLook(in folder: URL, dialExtra: String = "", graph: String? = nil) throws {
    try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
    try Data("""
    {
      "name": "Check",
      "outputs": [{"kind": "web", "entry": "index.html"}],
      "dials": [{"id": "size", "type": "number", "min": 0, "max": 1, "default": 0.5\(dialExtra)}]
    }
    """.utf8).write(to: folder.appendingPathComponent("look.json"))
    if let graph { try Data(graph.utf8).write(to: folder.appendingPathComponent("graph.json")) }
}

@Test func lookCheckFindsUnknownKeysAndProblems() throws {
    let root = URL(fileURLWithPath: "/tmp/lt-test-check-\(UUID().uuidString.prefix(8))")
    defer { try? FileManager.default.removeItem(at: root) }

    let good = root.appendingPathComponent("good")
    try writeLook(in: good, dialExtra: #", "label": "Size""#)
    let ok = LookCheck.run(folder: good)
    #expect(ok["ok"] == true)
    #expect(ok["name"] == "Check")
    #expect(ok["problems"] == [])
    #expect(ok["unknownKeys"] == [])
    // A path to look.json means its folder.
    #expect(LookCheck.run(folder: good.appendingPathComponent("look.json"))["folder"] == .string(good.path))

    let typo = root.appendingPathComponent("typo")
    try writeLook(in: typo, dialExtra: #", "lable": "Size""#, graph: #"{"nodes": [{"id": "n", "title": "N", "dials": ["size"], "colour": 1}], "wires": []}"#)
    let typoResult = LookCheck.run(folder: typo)
    #expect(typoResult["ok"] == false)
    #expect(typoResult["unknownKeys"] == ["look.json: dials[0].lable", "graph.json: nodes[0].colour"])

    let bad = root.appendingPathComponent("bad")
    try writeLook(in: bad, dialExtra: #", "step": "big""#)
    let badResult = LookCheck.run(folder: bad)
    #expect(badResult["ok"] == false)
    #expect(badResult["problems"]?.array?.first?.string?.hasPrefix("look.json: ") == true)

    let missing = LookCheck.run(folder: root.appendingPathComponent("nothing"))
    #expect(missing["ok"] == false)
    #expect(missing["problems"]?.array?.first?.string?.hasPrefix("No look.json in") == true)
}

/// `layerthing check` and the look_check tool work with no app running.
@Test func cliChecksALookWithoutTheApp() async throws {
    let root = URL(fileURLWithPath: "/tmp/lt-test-check-\(UUID().uuidString.prefix(8))")
    defer { try? FileManager.default.removeItem(at: root) }
    try writeLook(in: root.appendingPathComponent("good"))
    try writeLook(in: root.appendingPathComponent("typo"), dialExtra: #", "lable": "Size""#)
    let socket = tempSocketPath()

    let good = try await runCLI(["check", "good"], socket: socket, directory: root)
    #expect(good.status == 0)
    #expect(try JSONDecoder().decode(JSONValue.self, from: Data(good.out.utf8))["ok"] == true)
    #expect(try await runCLI(["check", "typo"], socket: socket, directory: root).status == 1)
    #expect(try await runCLI(["check"], socket: socket).status == 2)

    let mcp = try await runCLI(["mcp"], socket: socket, input: """
    {"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"look_check","arguments":{"path":"\(root.path)/typo"}}}

    """)
    let reply = try JSONDecoder().decode(JSONValue.self, from: Data(mcp.out.utf8))
    #expect(reply["result"]?["isError"] == nil)
    #expect(reply["result"]?["content"]?.array?.first?["text"]?.string?.contains("dials[0].lable") == true)
    #expect(!mcp.err.contains("starting"))
}

@Test func cliStartsTheBuildNextToItsSourceTree() throws {
    let root = URL(fileURLWithPath: "/tmp/lt-test-tree-\(UUID().uuidString.prefix(8))")
    defer { try? FileManager.default.removeItem(at: root) }
    let binary = root.appendingPathComponent("Engine/.build/release/layerthing")
    try FileManager.default.createDirectory(at: binary.deletingLastPathComponent(), withIntermediateDirectories: true)
    try Data().write(to: root.appendingPathComponent("Engine/Package.swift"))

    // No CODEX build yet: fall back to the bundle id.
    #expect(ControlPaths.appToLaunch(environment: [:], executable: binary) == nil)
    let app = root.appendingPathComponent(ControlPaths.codexBuild)
    try FileManager.default.createDirectory(at: app, withIntermediateDirectories: true)
    #expect(ControlPaths.appToLaunch(environment: [:], executable: binary)?.path == app.path)
    // LAYERTHING_APP wins.
    #expect(ControlPaths.appToLaunch(environment: ["LAYERTHING_APP": "/Applications/Other.app"], executable: binary)?.path
        == "/Applications/Other.app")
    // A binary outside any source tree has nothing to start but the bundle id.
    #expect(ControlPaths.appToLaunch(environment: [:], executable: URL(fileURLWithPath: "/usr/bin/true")) == nil)
}
