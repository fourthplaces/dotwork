import Foundation
import Testing
@testable import LayerThingEngine

/// Stands in for the app: answers a few commands the way the real handler might.
final class FakeHandler: CommandHandling, @unchecked Sendable {
    let gate = Gate()

    func handle(_ command: CommandName, params: [String: JSONValue]) async throws -> JSONValue {
        // canvas.select waits until a canvas.reload on another connection opens the gate.
        if command == .canvasSelect { await gate.wait() }
        if command == .canvasReload { await gate.open() }
        return try Self.answer(command, params: params)
    }

    /// The answers themselves, with no waiting, so `fakeMCP` can give them synchronously.
    static func answer(_ command: CommandName, params: [String: JSONValue]) throws -> JSONValue {
        switch command {
        case .appStatus:
            return ["boards": ["b1"], "errors": []]
        case .dialsSet:
            return ["values": params["values"] ?? [:]]
        case .canvasClose:
            throw CommandError("No canvas \(params["canvas"]?.string ?? "?"). Canvases: c1, c2")
        case .canvasSelect:
            return "selected"
        case .canvasReload:
            return "reloaded"
        case .canvasScreenshot:
            return ["path": params["path"] ?? "/nonexistent.png"]
        case .dialsGet:
            return ["nan": .number(.nan)]
        default:
            return .null
        }
    }
}

actor Gate {
    private var isOpen = false
    private var waiters: [CheckedContinuation<Void, Never>] = []

    func wait() async {
        if isOpen { return }
        await withCheckedContinuation { waiters.append($0) }
    }

    func open() {
        isOpen = true
        waiters.forEach { $0.resume() }
        waiters = []
    }
}

/// Runs blocking fixture I/O on a thread of its own and suspends the caller until it's done.
/// `ControlServer` answers each request from a task, so a test that blocks a cooperative-pool
/// thread waiting for that answer can starve the pool and hang.
func offPool<T: Sendable>(_ work: @escaping @Sendable () throws -> T) async throws -> T {
    try await withCheckedThrowingContinuation { continuation in
        Thread { continuation.resume(with: Result { try work() }) }.start()
    }
}

/// A short, unique socket path (sockaddr_un holds 104 bytes).
func tempSocketPath() -> URL {
    URL(fileURLWithPath: "/tmp/lt-test-\(UUID().uuidString.prefix(8)).sock")
}

/// Raw lines over one connection, to test what `ControlClient` never sends.
struct RawConnection {
    let fd: Int32
    var buffer = Data()

    init(_ path: URL) throws { fd = try UnixSocket.open(path.path) }

    func write(_ text: String) throws {
        try UnixSocket.writeAll(fd, Data(text.utf8), until: .now + .seconds(5))
    }

    /// Waits for the server's task to answer, off the cooperative pool.
    mutating func readResponse() async throws -> CommandResponse {
        let fd = fd, pending = buffer
        let (read, rest) = try await offPool {
            var rest = pending
            return (try UnixSocket.readLine(fd, buffer: &rest, until: .now + .seconds(5)), rest)
        }
        buffer = rest
        let line = try #require(read)
        return try JSONDecoder().decode(CommandResponse.self, from: line)
    }

    func closeWriting() { shutdown(fd, SHUT_WR) }
    func close() { Darwin.close(fd) }
}

@Test func clientAndServerRoundTrip() async throws {
    let path = tempSocketPath()
    let server = ControlServer(socketPath: path, handler: FakeHandler())
    try server.start()
    defer { server.stop() }
    let client = ControlClient(socketPath: path)

    let status = try await client.send("app.status")
    #expect(status == ["boards": ["b1"], "errors": []])
    let set = try await client.send("dials.set", params: ["canvas": "c1", "values": ["stripes": 30]])
    #expect(set == ["values": ["stripes": 30]])
    #expect(try await client.send("canvas.move", params: ["canvas": "c1", "position": [0, 0]]) == .null)
    #expect(try await offPool { try client.sendSync("app.status") } == status)
}

@Test func serverReportsErrorsAsReplies() async throws {
    let path = tempSocketPath()
    let server = ControlServer(socketPath: path, handler: FakeHandler())
    try server.start()
    defer { server.stop() }
    let client = ControlClient(socketPath: path)

    await #expect(throws: CommandError.self) { try await client.send("canvas.explode") }
    do {
        _ = try await client.send("canvas.close", params: ["canvas": "c9"])
        Issue.record("canvas.close should have failed")
    } catch let error as CommandError {
        #expect(error.message == "No canvas c9. Canvases: c1, c2")
    }
    do {
        _ = try await client.send("canvas.explode")
    } catch let error as CommandError {
        #expect(error.message.hasPrefix("Unknown command \"canvas.explode\". Commands: app.status,"))
    }
    // A NaN in a result can't be JSON; the caller hears about it instead of hanging.
    do {
        _ = try await client.send("dials.get", params: ["canvas": "c1"])
        Issue.record("dials.get should have failed")
    } catch let error as CommandError {
        #expect(error.message.hasPrefix("The result couldn't be written as JSON"))
    }
}

@Test func severalRequestsOnOneConnectionInOrder() async throws {
    let path = tempSocketPath()
    let server = ControlServer(socketPath: path, handler: FakeHandler())
    try server.start()
    defer { server.stop() }

    var connection = try RawConnection(path)
    defer { connection.close() }
    try connection.write("""
    {"id": 1, "command": "app.status"}
    this is not json
    {"id": 3, "command": "nope.nope", "params": {}}

    [1, 2]
    {"id": 6, "command": "dials.set", "params": "c1"}
    {"id": 7, "command": "dials.set", "params": {"canvas": "c1", "values": {"ink1": "#ff48b0"}}}\r
    {"id": 8.5, "command": "app.status"}
    {"command": "app.status"}

    """)
    var replies: [CommandResponse] = []
    for _ in 0..<8 { replies.append(try await connection.readResponse()) }
    #expect(replies.map(\.id) == [1, 0, 3, 0, 6, 7, 0, 0])
    #expect(replies.map(\.ok) == [true, false, false, false, false, true, false, true])
    #expect(replies[1].error?.hasPrefix("Couldn't read this line as JSON: this is not json.") == true)
    #expect(replies[2].error?.hasPrefix("Unknown command \"nope.nope\"") == true)
    #expect(replies[3].error?.hasPrefix("Each line must be a JSON object") == true)
    #expect(replies[4].error == "params must be a JSON object.")
    #expect(replies[5].result == ["values": ["ink1": "#ff48b0"]])
    #expect(replies[6].error == "id must be a whole number.")
}

@Test func halfClosedClientStillGetsAnswers() async throws {
    let path = tempSocketPath()
    let server = ControlServer(socketPath: path, handler: FakeHandler())
    try server.start()
    defer { server.stop() }

    // Like `printf ... | nc -U`: send, hang up the writing side, then read. The last line has no newline.
    var connection = try RawConnection(path)
    defer { connection.close() }
    try connection.write(#"{"id": 1, "command": "app.status"}"# + "\n" + #"{"id": 2, "command": "app.status"}"#)
    connection.closeWriting()
    #expect(try await connection.readResponse().id == 1)
    #expect(try await connection.readResponse().id == 2)
    var rest = Data()
    #expect(try UnixSocket.readLine(connection.fd, buffer: &rest, until: .now + .seconds(5)) == nil)
}

@Test func connectionsRunSideBySide() async throws {
    let path = tempSocketPath()
    let server = ControlServer(socketPath: path, handler: FakeHandler())
    try server.start()
    defer { server.stop() }
    let client = ControlClient(socketPath: path)

    // canvas.select only finishes once canvas.reload runs, so this only passes if the
    // two connections are served at the same time.
    async let selected = client.send("canvas.select", params: ["canvas": "c1"], timeout: 5)
    try await Task.sleep(for: .milliseconds(50))
    async let reloaded = client.send("canvas.reload", params: ["canvas": "c2"], timeout: 5)
    #expect(try await reloaded == "reloaded")
    #expect(try await selected == "selected")

    // And many at once.
    let results = try await withThrowingTaskGroup(of: JSONValue.self) { group in
        for i in 0..<20 {
            group.addTask { try await client.send("dials.set", params: ["canvas": "c1", "values": ["n": .number(Double(i))]]) }
        }
        return try await group.reduce(into: [JSONValue]()) { $0.append($1) }
    }
    #expect(Set(results.compactMap { $0["values"]?["n"]?.number }) == Set((0..<20).map(Double.init)))
}

@Test func socketFileLifecycle() throws {
    let path = tempSocketPath()
    let folder = URL(fileURLWithPath: "/tmp/lt-test-\(UUID().uuidString.prefix(6))")
    let nested = folder.appendingPathComponent("control.sock")
    defer { try? FileManager.default.removeItem(at: folder) }

    // Makes its folder, and the socket is this user's only.
    let first = ControlServer(socketPath: nested, handler: FakeHandler())
    try first.start()
    var info = stat()
    #expect(stat(nested.path, &info) == 0)
    #expect(info.st_mode & 0o777 == 0o600)
    #expect(first.isRunning)

    // A second server on a live socket refuses instead of stealing it.
    let second = ControlServer(socketPath: nested, handler: FakeHandler())
    #expect(throws: CommandError.self) { try second.start() }
    #expect(ControlClient(socketPath: nested).isListening)

    // Stopping removes the file; a leftover file from a crash is cleared on start.
    first.stop()
    #expect(!FileManager.default.fileExists(atPath: nested.path))
    let stale = try UnixSocket.makeSocket()
    try UnixSocket.withAddress(path.path) { address, length in #expect(bind(stale, address, length) == 0) }
    close(stale)
    #expect(FileManager.default.fileExists(atPath: path.path))
    #expect(!UnixSocket.isListening(path.path))
    let third = ControlServer(socketPath: path, handler: FakeHandler())
    try third.start()
    #expect(UnixSocket.isListening(path.path))
    third.stop()

    // A plain file in the way is left alone.
    FileManager.default.createFile(atPath: path.path, contents: Data("keep".utf8))
    defer { unlink(path.path) }
    #expect(throws: CommandError.self) { try ControlServer(socketPath: path, handler: FakeHandler()).start() }
    #expect(FileManager.default.contents(atPath: path.path) == Data("keep".utf8))
}

@Test func clientSaysWhenAppIsntRunning() async throws {
    let path = tempSocketPath()
    let client = ControlClient(socketPath: path)
    #expect(!client.isListening)
    do {
        _ = try await client.send("app.status")
        Issue.record("send should have failed")
    } catch let error as ControlClientError {
        guard case .unreachable(let message) = error else { Issue.record("\(error)"); return }
        #expect(message.contains(path.path))
    }
}

@Test func clientTimesOut() async throws {
    let path = tempSocketPath()
    let handler = FakeHandler()
    let server = ControlServer(socketPath: path, handler: handler)
    try server.start()
    defer { server.stop() }
    do {
        _ = try await ControlClient(socketPath: path).send("canvas.select", params: ["canvas": "c1"], timeout: 0.2)
        Issue.record("send should have timed out")
    } catch let error as ControlClientError {
        #expect(error == .timedOut("LayerThing didn't answer canvas.select within 0.2 s."))
    }
    await handler.gate.open()
}

@Test func stopClosesOpenConnections() async throws {
    let path = tempSocketPath()
    let server = ControlServer(socketPath: path, handler: FakeHandler())
    try server.start()
    var connection = try RawConnection(path)
    defer { connection.close() }
    try connection.write(#"{"id": 1, "command": "app.status"}"# + "\n")
    #expect(try await connection.readResponse().ok)
    server.stop()
    #expect(try UnixSocket.readLine(connection.fd, buffer: &connection.buffer, until: .now + .seconds(5)) == nil)
    #expect(!server.isRunning)
    // And it can start again.
    try server.start()
    #expect(try await offPool { try ControlClient(socketPath: path).sendSync("app.status") }["boards"] == ["b1"])
    server.stop()
}

@Test func oversizedLineGetsAnErrorAndCloses() async throws {
    let path = tempSocketPath()
    let server = ControlServer(socketPath: path, handler: FakeHandler())
    try server.start()
    defer { server.stop() }

    var connection = try RawConnection(path)
    defer { connection.close() }
    try connection.write(#"{"id": 1, "command": "app.status"}"# + "\n")
    #expect(try await connection.readResponse().id == 1)
    let chunk = String(repeating: "x", count: 1 << 20)
    // The server answers and hangs up once the line passes the limit, so a write may hit a closed pipe.
    do {
        for _ in 0...(UnixSocket.maxLine >> 20) { try connection.write(chunk) }
    } catch let failure as UnixSocket.Failure where failure.code == EPIPE {}
    let reply = try await connection.readResponse()
    #expect(reply.ok == false)
    #expect(reply.error?.hasPrefix("Line longer than") == true)
    #expect(try UnixSocket.readLine(connection.fd, buffer: &connection.buffer, until: .now + .seconds(5)) == nil)
}
