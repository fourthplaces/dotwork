import Foundation

/// Listens on the control socket and hands each request to the app's handler.
///
/// Newline-delimited JSON: each line in is a `CommandRequest`, each line out a `CommandResponse`
/// with the same id. Any number of clients can connect at once. Requests on one connection are
/// handled in the order they arrive, so a script can pipeline `dials.set` then `dials.get`;
/// separate connections run side by side. All socket work happens off the main thread.
public final class ControlServer: @unchecked Sendable {
    public let socketPath: URL
    public let handler: CommandHandling

    private let lock = NSLock()
    private let queue = DispatchQueue(label: "cool.wizard.LayerThing.control")
    private var listener: DispatchSourceRead?
    /// The socket file this server made, so `stop()` never removes one a newer server made.
    private var boundFile: (device: dev_t, inode: ino_t)?
    private var connections: [ObjectIdentifier: ControlConnection] = [:]

    public init(socketPath: URL = ControlPaths.socket, handler: CommandHandling) {
        self.socketPath = socketPath
        self.handler = handler
    }

    deinit { stop() }

    public var isRunning: Bool { lock.withLock { listener != nil } }

    /// Start listening. Creates the folder, removes a stale socket file, and makes the new one
    /// readable and writable by this user only (0600). Throws if another server is already
    /// listening on the path. Calling it again while running does nothing.
    public func start() throws {
        try lock.withLock {
            guard listener == nil else { return }
            let path = socketPath.path
            try FileManager.default.createDirectory(at: socketPath.deletingLastPathComponent(),
                                                    withIntermediateDirectories: true)
            try Self.removeStaleSocket(at: path)

            let fd = try UnixSocket.makeSocket()
            var bound = false
            do {
                try UnixSocket.withAddress(path) { address, length in
                    guard bind(fd, address, length) == 0 else { throw UnixSocket.failure("bind \(path)") }
                }
                bound = true
                // Before listen(), so no client can connect while the file is still open to others.
                guard chmod(path, 0o600) == 0 else { throw UnixSocket.failure("chmod \(path)") }
                guard listen(fd, SOMAXCONN) == 0 else { throw UnixSocket.failure("listen on \(path)") }
            } catch {
                close(fd)
                if bound { unlink(path) }
                throw CommandError("Couldn't start the control socket. \(error.localizedDescription)")
            }
            UnixSocket.setNonBlocking(fd)
            var info = stat()
            if stat(path, &info) == 0 { boundFile = (info.st_dev, info.st_ino) }

            let source = DispatchSource.makeReadSource(fileDescriptor: fd, queue: queue)
            source.setEventHandler { [weak self] in self?.acceptPending(on: fd) }
            source.setCancelHandler { close(fd) }
            listener = source
            source.resume()
        }
    }

    /// Stop listening, close every connection and remove the socket file.
    public func stop() {
        let (source, open, bound) = lock.withLock {
            defer { listener = nil; connections = [:]; boundFile = nil }
            return (listener, Array(connections.values), boundFile)
        }
        source?.cancel()
        open.forEach { $0.cancel() }
        var info = stat()
        if let bound, stat(socketPath.path, &info) == 0, info.st_dev == bound.device, info.st_ino == bound.inode {
            unlink(socketPath.path)
        }
    }

    private static func removeStaleSocket(at path: String) throws {
        var info = stat()
        guard lstat(path, &info) == 0 else { return }
        guard info.st_mode & S_IFMT == S_IFSOCK else {
            throw CommandError("\(path) exists and isn't a socket. Move it away and start again.")
        }
        guard !UnixSocket.isListening(path) else {
            throw CommandError("Another LayerThing is already listening on \(path).")
        }
        unlink(path)
    }

    private func acceptPending(on fd: Int32) {
        while true {
            let client = accept(fd, nil, nil)
            if client < 0 {
                if errno == EINTR { continue }
                return
            }
            UnixSocket.configure(client)
            let connection = ControlConnection(fd: client, server: self)
            lock.withLock { connections[ObjectIdentifier(connection)] = connection }
            connection.start()
        }
    }

    func remove(_ connection: ControlConnection) {
        lock.withLock { _ = connections.removeValue(forKey: ObjectIdentifier(connection)) }
    }

    // MARK: One request

    /// The reply line for one request line, newline included. Never throws: bad input gets an
    /// `ok: false` reply that says what was wrong.
    func reply(to line: Data) async -> Data {
        Self.encode(await response(to: line))
    }

    func response(to line: Data) async -> CommandResponse {
        let example = #"{"id": 1, "command": "app.status", "params": {}}"#
        guard let request = try? JSONDecoder().decode(JSONValue.self, from: line) else {
            let start = String(decoding: line.prefix(80), as: UTF8.self)
            return CommandResponse(id: 0, ok: false,
                                   error: "Couldn't read this line as JSON: \(start). Send one object per line, like \(example)")
        }
        guard let fields = request.object else {
            return CommandResponse(id: 0, ok: false, error: "Each line must be a JSON object, like \(example)")
        }
        var id = 0
        switch fields["id"] {
        case nil, .null?: break
        case .number(let n)? where n.rounded() == n && abs(n) <= 9_007_199_254_740_991: id = Int(n)
        default: return CommandResponse(id: 0, ok: false, error: "id must be a whole number.")
        }
        let names = CommandName.allCases.map(\.rawValue).joined(separator: ", ")
        guard let command = fields["command"]?.string else {
            return CommandResponse(id: id, ok: false, error: "Missing \"command\". Commands: \(names)")
        }
        guard let name = CommandName(rawValue: command) else {
            return CommandResponse(id: id, ok: false, error: "Unknown command \"\(command)\". Commands: \(names)")
        }
        let params: [String: JSONValue]
        switch fields["params"] {
        case nil, .null?: params = [:]
        case .object(let object)?: params = object
        default: return CommandResponse(id: id, ok: false, error: "params must be a JSON object.")
        }
        do {
            return CommandResponse(id: id, ok: true, result: try await handler.handle(name, params: params))
        } catch {
            return CommandResponse(id: id, ok: false, error: error.localizedDescription)
        }
    }

    static func encode(_ response: CommandResponse) -> Data {
        let encoder = JSONEncoder()
        encoder.outputFormatting = [.sortedKeys, .withoutEscapingSlashes]
        var data: Data
        do {
            data = try encoder.encode(response)
        } catch {
            // A result holding NaN or infinity can't be written as JSON.
            let fallback = CommandResponse(id: response.id, ok: false,
                                           error: "The result couldn't be written as JSON: \(error.localizedDescription)")
            data = (try? encoder.encode(fallback)) ?? Data(#"{"id":0,"ok":false,"error":"Unencodable reply"}"#.utf8)
        }
        data.append(0x0A)
        return data
    }
}

/// One client on the control socket. Reads lines as they arrive, answers them one at a time in
/// order, and closes once the client has hung up and every reply is written.
final class ControlConnection: @unchecked Sendable {
    private enum Incoming: Sendable {
        case line(Data)
        case tooLong
    }

    private let server: ControlServer
    private let io: DispatchIO
    private let queue = DispatchQueue(label: "cool.wizard.LayerThing.control.connection")
    private let incoming: AsyncStream<Incoming>
    private let feed: AsyncStream<Incoming>.Continuation

    // Touched only on `queue`.
    private var buffer = Data()
    private var discarding = false
    private var pendingWrites = 0
    private var answeredAll = false
    private var closed = false
    private var task: Task<Void, Never>?

    init(fd: Int32, server: ControlServer) {
        self.server = server
        io = DispatchIO(type: .stream, fileDescriptor: fd, queue: queue, cleanupHandler: { _ in close(fd) })
        io.setLimit(lowWater: 1)
        (incoming, feed) = AsyncStream.makeStream(of: Incoming.self)
    }

    func start() {
        io.read(offset: 0, length: Int.max, queue: queue) { [self] done, data, _ in
            if let data, !data.isEmpty, !discarding { receive(data) }
            if done { endOfInput() }
        }
        let task = Task { [self, server, incoming] in
            for await item in incoming {
                switch item {
                case .line(let line):
                    send(await server.reply(to: line))
                case .tooLong:
                    send(ControlServer.encode(CommandResponse(
                        id: 0, ok: false, error: "Line longer than \(UnixSocket.maxLine) bytes; closing the connection.")))
                }
            }
            queue.async { [self] in
                answeredAll = true
                closeIfIdle()
            }
        }
        queue.async { [self] in self.task = task }
    }

    /// Stop at once, dropping any work in flight.
    func cancel() {
        queue.async { [self] in
            feed.finish()
            task?.cancel()
            answeredAll = true
            pendingWrites = 0
            closeIfIdle()
        }
    }

    private func receive(_ data: DispatchData) {
        // Only the new bytes can hold a newline; rescanning the whole buffer would be quadratic on long lines.
        var searchFrom = buffer.count
        data.enumerateBytes { bytes, _, _ in buffer.append(contentsOf: bytes) }
        var start = 0
        while let newline = UnixSocket.newline(in: buffer, from: searchFrom) {
            yield(buffer[buffer.startIndex + start..<buffer.startIndex + newline])
            start = newline + 1
            searchFrom = start
        }
        if start > 0 { buffer.removeSubrange(buffer.startIndex..<buffer.startIndex + start) }
        if buffer.count > UnixSocket.maxLine {
            discarding = true
            buffer = Data()
            feed.yield(.tooLong)
            feed.finish()
        }
    }

    private func endOfInput() {
        if !discarding && !buffer.isEmpty { yield(buffer[...]) }
        buffer = Data()
        feed.finish()
    }

    private func yield(_ bytes: Data.SubSequence) {
        var line = Data(bytes)
        if line.last == 0x0D { line.removeLast() }
        guard line.contains(where: { $0 != 0x20 && $0 != 0x09 }) else { return }
        feed.yield(.line(line))
    }

    private func send(_ data: Data) {
        queue.async { [self] in
            guard !closed else { return }
            pendingWrites += 1
            let chunk = data.withUnsafeBytes { DispatchData(bytes: $0) }
            io.write(offset: 0, data: chunk, queue: queue) { [self] done, _, _ in
                guard done else { return }
                pendingWrites -= 1
                closeIfIdle()
            }
        }
    }

    private func closeIfIdle() {
        guard answeredAll, pendingWrites <= 0, !closed else { return }
        closed = true
        io.close(flags: .stop)
        server.remove(self)
    }
}
