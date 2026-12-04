import Darwin
import Foundation
import Synchronization

/// The app's control socket: newline-delimited JSON over a Unix socket that only this user can open.
/// Each connection gets its own reader, so connections run side by side; the requests on one connection
/// are answered one at a time, in order. See "Transport" in docs/CONTRACT.md.
public final class ControlServer: Sendable {
    public let socketPath: URL
    public let handler: any CommandHandling

    private struct Run: Sendable {
        var listener: Int32
        var wakeRead: Int32
        var wakeWrite: Int32
    }

    private struct State: Sendable {
        var run: Run?
        /// Open connections by id. A connection's reader closes its own descriptor, under the lock.
        var connections: [Int: Int32] = [:]
        var nextID = 0
    }

    private let state = Mutex(State())

    public init(socketPath: URL = ControlPaths.socket, handler: any CommandHandling) {
        self.socketPath = socketPath
        self.handler = handler
    }

    public var isRunning: Bool { state.withLock { $0.run != nil } }

    /// Listens at `socketPath`, making its folder if needed. A leftover socket nobody listens on is
    /// cleared; a live one, or a file that isn't a socket, is left alone and refused.
    public func start() throws {
        guard !isRunning else { return }
        let path = socketPath.path
        do {
            try FileManager.default.createDirectory(at: socketPath.deletingLastPathComponent(), withIntermediateDirectories: true)
        } catch {
            throw CommandError("Couldn't make the folder for the control socket, \(socketPath.deletingLastPathComponent().path): \(error.localizedDescription)")
        }
        try clearWay(path)

        let listener: Int32
        do {
            listener = try UnixSocket.makeSocket()
        } catch {
            throw CommandError("Couldn't start the control socket: \(error.localizedDescription).")
        }
        var wake: [Int32] = [-1, -1]
        do {
            let bound = try UnixSocket.withAddress(path) { bind(listener, $0, $1) }
            guard bound == 0 else { throw UnixSocket.failure("Couldn't bind \(path)") }
            chmod(path, 0o600)
            guard listen(listener, 64) == 0 else { throw UnixSocket.failure("Couldn't listen at \(path)") }
            try UnixSocket.setNonBlocking(listener)
            guard pipe(&wake) == 0 else { throw UnixSocket.failure("Couldn't make a wake pipe") }
            _ = fcntl(wake[0], F_SETFD, FD_CLOEXEC)
            _ = fcntl(wake[1], F_SETFD, FD_CLOEXEC)
        } catch {
            close(listener)
            for fd in wake where fd >= 0 { close(fd) }
            unlink(path)
            if let failure = error as? CommandError { throw failure }
            throw CommandError("Couldn't start the control socket: \(error.localizedDescription).")
        }

        let run = Run(listener: listener, wakeRead: wake[0], wakeWrite: wake[1])
        state.withLock { $0.run = run }
        let thread = Thread { [self] in self.acceptLoop(run) }
        thread.name = "LayerThing control socket"
        thread.start()
    }

    /// Stops listening, removes the socket file and hangs up every open connection.
    public func stop() {
        let stopped: Run? = state.withLock { state in
            guard let run = state.run else { return nil }
            state.run = nil
            for fd in state.connections.values { shutdown(fd, SHUT_RDWR) }
            state.connections = [:]
            return run
        }
        guard let stopped else { return }
        unlink(socketPath.path)
        var byte: UInt8 = 1
        _ = write(stopped.wakeWrite, &byte, 1)
    }

    private func clearWay(_ path: String) throws {
        var info = stat()
        guard lstat(path, &info) == 0 else { return }
        guard info.st_mode & S_IFMT == S_IFSOCK else {
            throw CommandError("\(path) is in the way of the control socket and isn't a socket, so it was left alone. Move it, then try again.")
        }
        if UnixSocket.isListening(path) {
            throw CommandError("Another LayerThing is already listening at \(path).")
        }
        unlink(path)
    }

    // MARK: - Accepting

    private func acceptLoop(_ run: Run) {
        defer {
            close(run.listener)
            close(run.wakeRead)
            close(run.wakeWrite)
        }
        while true {
            var watched = [pollfd(fd: run.listener, events: Int16(POLLIN), revents: 0),
                           pollfd(fd: run.wakeRead, events: Int16(POLLIN), revents: 0)]
            let ready = poll(&watched, 2, -1)
            if ready < 0 {
                if errno == EINTR { continue }
                return
            }
            if watched[1].revents != 0 { return }
            guard watched[0].revents != 0 else { continue }
            let client = accept(run.listener, nil, nil)
            if client < 0 { continue }
            do {
                try UnixSocket.configure(client)
                try UnixSocket.setNonBlocking(client)
            } catch {
                close(client)
                continue
            }
            let id: Int? = state.withLock { state in
                guard state.run?.listener == run.listener else { return nil }
                state.nextID += 1
                state.connections[state.nextID] = client
                return state.nextID
            }
            guard let id else {
                close(client)
                return
            }
            let reader = Thread { [self] in self.serve(client, id: id) }
            reader.name = "LayerThing control connection \(id)"
            reader.start()
        }
    }

    // MARK: - One connection

    private func serve(_ fd: Int32, id: Int) {
        defer {
            state.withLock { state in
                state.connections[id] = nil
                close(fd)
            }
        }
        var buffer = Data()
        var scanned = 0
        while true {
            while let end = UnixSocket.newline(in: buffer, from: scanned) {
                let line = Data(buffer[buffer.startIndex..<end])
                buffer = Data(buffer[(end + 1)...])
                scanned = 0
                guard line.count <= UnixSocket.maxLine else {
                    refuseLongLine(fd)
                    return
                }
                guard answer(line, on: fd) else { return }
            }
            scanned = buffer.count
            if buffer.count > UnixSocket.maxLine {
                refuseLongLine(fd)
                return
            }
            let more = (try? UnixSocket.receive(fd, into: &buffer, until: nil)) ?? false
            if !more {
                // The other end is done writing: a last line without a newline still gets its answer,
                // unless the server is stopping.
                if !buffer.isEmpty, state.withLock({ $0.connections[id] != nil }) { _ = answer(buffer, on: fd) }
                return
            }
        }
    }

    private func refuseLongLine(_ fd: Int32) {
        let reply = CommandResponse(id: 0, ok: false, error: "Line longer than \(UnixSocket.maxLine) bytes; closing the connection.")
        try? UnixSocket.send(fd, Self.encode(reply), until: ContinuousClock.now + .seconds(5))
    }

    /// Answers one line. False when the reply couldn't be written, so the connection should close.
    private func answer(_ line: Data, on fd: Int32) -> Bool {
        var text = line
        if text.last == 0x0D { text.removeLast() }
        if text.allSatisfy({ $0 == 0x20 || $0 == 0x09 || $0 == 0x0D }) { return true }
        let slot = Slot<Data>()
        let done = DispatchSemaphore(value: 0)
        let request = text
        Task {
            slot.value = await self.reply(to: request)
            done.signal()
        }
        done.wait()
        guard let reply = slot.value else { return false }
        do {
            try UnixSocket.send(fd, reply, until: ContinuousClock.now + .seconds(30))
            return true
        } catch {
            return false
        }
    }

    // MARK: - Requests

    /// The reply line for one request line, newline included.
    func reply(to line: Data) async -> Data {
        Self.encode(await response(to: line))
    }

    private static let example = #"{"id": 1, "command": "app.status", "params": {}}"#

    private static var commandList: String { CommandName.allCases.map(\.rawValue).joined(separator: ", ") }

    func response(to line: Data) async -> CommandResponse {
        let parsed: JSONValue
        do {
            parsed = try JSONDecoder().decode(JSONValue.self, from: line)
        } catch {
            return CommandResponse(id: 0, ok: false,
                                   error: "Couldn't read this line as JSON: \(Self.snippet(line)). Send one JSON object per line, like \(Self.example).")
        }
        guard case .object(let fields) = parsed else {
            return CommandResponse(id: 0, ok: false, error: "Each line must be a JSON object, like \(Self.example).")
        }
        var id = 0
        if let given = fields["id"], given != .null {
            guard let number = given.number, let whole = Dials.wholeNumber(number), let small = Int(exactly: whole) else {
                return CommandResponse(id: 0, ok: false, error: "id must be a whole number.")
            }
            id = small
        }
        guard let name = fields["command"]?.string else {
            return CommandResponse(id: id, ok: false, error: "Missing \"command\". Commands: \(Self.commandList).")
        }
        guard let command = CommandName(rawValue: name) else {
            return CommandResponse(id: id, ok: false, error: "Unknown command \"\(name)\". Commands: \(Self.commandList).")
        }
        var params: [String: JSONValue] = [:]
        switch fields["params"] {
        case nil, .null?:
            break
        case .object(let given)?:
            params = given
        default:
            return CommandResponse(id: id, ok: false, error: "params must be a JSON object.")
        }
        do {
            let result = try await handler.handle(command, params: params)
            return CommandResponse(id: id, ok: true, result: result)
        } catch let error as CommandError {
            return CommandResponse(id: id, ok: false, error: error.message)
        } catch {
            return CommandResponse(id: id, ok: false, error: error.localizedDescription)
        }
    }

    /// A line as text, cut short when it's long.
    private static func snippet(_ line: Data) -> String {
        let text = String(decoding: line.prefix(400), as: UTF8.self)
        return text.count > 120 ? String(text.prefix(120)) + "…" : text
    }

    /// One reply line: compact JSON with sorted keys, slashes as they are, and a newline. A result that
    /// can't be JSON (a NaN) becomes an error reply instead.
    static func encode(_ response: CommandResponse) -> Data {
        let encoder = JSONEncoder()
        encoder.outputFormatting = [.sortedKeys, .withoutEscapingSlashes]
        do {
            var data = try encoder.encode(response)
            data.append(0x0A)
            return data
        } catch {
            let failed = CommandResponse(id: response.id, ok: false,
                                         error: "The result couldn't be written as JSON: \(error.localizedDescription)")
            var data = (try? encoder.encode(failed)) ?? Data(#"{"id":0,"ok":false,"error":"The result couldn't be written as JSON."}"#.utf8)
            data.append(0x0A)
            return data
        }
    }
}

/// A value handed from a task back to the thread waiting on it. The semaphore orders the write before
/// the read.
final class Slot<Value: Sendable>: @unchecked Sendable {
    var value: Value?
}
