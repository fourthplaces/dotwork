import Foundation
import Synchronization

/// Sends commands to a running LayerThing over the control socket. Used by the `layerthing` CLI
/// and MCP server, and by tests. Each send opens its own connection, so an app restart between
/// calls needs no reconnecting, and sends from several threads never wait on each other.
public final class ControlClient: Sendable {
    public let socketPath: URL
    private let lastID = Atomic<Int>(0)

    public init(socketPath: URL = ControlPaths.socket) {
        self.socketPath = socketPath
    }

    /// Runs one command and returns its result. Throws `CommandError` with the app's message when
    /// the app answers `ok: false`, and `ControlClientError` when it can't be reached or doesn't answer.
    public func send(_ command: String, params: [String: JSONValue] = [:],
                     timeout: TimeInterval = 30) async throws -> JSONValue {
        try await withCheckedThrowingContinuation { continuation in
            DispatchQueue.global(qos: .userInitiated).async {
                continuation.resume(with: Result { try self.sendSync(command, params: params, timeout: timeout) })
            }
        }
    }

    /// `send`, blocking the calling thread. Don't call it on the main thread of an app.
    public func sendSync(_ command: String, params: [String: JSONValue] = [:],
                         timeout: TimeInterval = 30) throws -> JSONValue {
        let id = lastID.add(1, ordering: .relaxed).newValue
        let encoder = JSONEncoder()
        encoder.outputFormatting = [.sortedKeys, .withoutEscapingSlashes]
        var line = try encoder.encode(CommandRequest(id: id, command: command, params: params))
        line.append(0x0A)

        let path = socketPath.path
        let fd: Int32
        do {
            fd = try UnixSocket.open(path)
        } catch let failure as UnixSocket.Failure where [ENOENT, ECONNREFUSED].contains(failure.code) {
            throw ControlClientError.unreachable(failure.code == ENOENT
                ? "LayerThing isn't running: there's no control socket at \(path)."
                : "LayerThing isn't running: nothing is listening on \(path).")
        } catch {
            throw ControlClientError.connectionFailed("Couldn't connect to LayerThing. \(error.localizedDescription)")
        }
        defer { close(fd) }

        let deadline = ContinuousClock.now + .milliseconds(Int(max(0, timeout) * 1000))
        var buffer = Data()
        do {
            try UnixSocket.writeAll(fd, line, until: deadline)
            while true {
                guard let reply = try UnixSocket.readLine(fd, buffer: &buffer, until: deadline) else {
                    throw ControlClientError.connectionFailed("LayerThing closed the connection before answering \(command).")
                }
                guard let response = try? JSONDecoder().decode(CommandResponse.self, from: reply) else {
                    let start = String(decoding: reply.prefix(120), as: UTF8.self)
                    throw ControlClientError.badReply("LayerThing sent a reply that isn't a response: \(start)")
                }
                // Id 0 is the server's answer to a line it couldn't read, which can only be ours.
                guard response.id == id || (response.id == 0 && !response.ok) else { continue }
                if response.ok { return response.result ?? .null }
                throw CommandError(response.error ?? "\(command) failed without saying why.")
            }
        } catch is UnixSocket.TimedOut {
            throw ControlClientError.timedOut("LayerThing didn't answer \(command) within \(Self.seconds(timeout)).")
        } catch let failure as UnixSocket.Failure {
            throw ControlClientError.connectionFailed("Lost the connection to LayerThing during \(command). \(failure.message)")
        }
    }

    /// True when something accepts connections at the socket path.
    public var isListening: Bool { UnixSocket.isListening(socketPath.path) }

    static func seconds(_ t: TimeInterval) -> String {
        t == t.rounded() ? "\(Int(t)) s" : String(format: "%.1f s", t)
    }
}

/// Why a `ControlClient` call didn't get an answer. A `CommandError` means it did, and the answer was no.
public enum ControlClientError: Error, LocalizedError, Hashable, Sendable {
    /// No socket file, or nothing listening on it: the app isn't running.
    case unreachable(String)
    case timedOut(String)
    case connectionFailed(String)
    case badReply(String)

    public var message: String {
        switch self {
        case .unreachable(let m), .timedOut(let m), .connectionFailed(let m), .badReply(let m): m
        }
    }

    public var errorDescription: String? { message }
}

extension ControlPaths {
    /// Where the CODEX debug build sits in a source tree: the build `make build-and-run` gives the designer.
    public static let codexBuild = "build/DerivedData/CODEX/Build/Products/Debug/LayerThing.app"

    /// The app the CLI starts when LayerThing isn't running: `LAYERTHING_APP` when set, else the CODEX build
    /// in the source tree the CLI was built in (found by walking up from the binary to `Engine/Package.swift`),
    /// else nil, meaning whichever app macOS has registered for the bundle id.
    public static func appToLaunch(environment: [String: String], executable: URL) -> URL? {
        if let path = environment["LAYERTHING_APP"], !path.isEmpty {
            return URL(fileURLWithPath: (path as NSString).expandingTildeInPath).standardizedFileURL
        }
        let files = FileManager.default
        var folder = executable.resolvingSymlinksInPath().deletingLastPathComponent()
        while folder.pathComponents.count > 1 {
            if files.fileExists(atPath: folder.appendingPathComponent("Engine/Package.swift").path) {
                let app = folder.appendingPathComponent(codexBuild)
                return files.fileExists(atPath: app.path) ? app : nil
            }
            folder = folder.deletingLastPathComponent()
        }
        return nil
    }
}
