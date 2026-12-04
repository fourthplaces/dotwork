import Darwin
import Foundation

/// Why a command never got an answer from the app.
public enum ControlClientError: Error, Hashable, Sendable, LocalizedError, CustomStringConvertible {
    /// Nothing is listening: LayerThing isn't running, or listens elsewhere.
    case unreachable(String)
    /// The app took longer than the timeout.
    case timedOut(String)
    /// The connection was refused or broke.
    case connectionFailed(String)
    /// The answer wasn't a reply line.
    case badReply(String)

    public var message: String {
        switch self {
        case .unreachable(let text), .timedOut(let text), .connectionFailed(let text), .badReply(let text): text
        }
    }

    public var errorDescription: String? { message }
    public var description: String { message }
}

/// Sends one command to the app's control socket and waits for its answer. Each send is its own
/// connection, so sends from many tasks don't wait on each other.
public final class ControlClient: Sendable {
    public let socketPath: URL

    public init(socketPath: URL = ControlPaths.socket) {
        self.socketPath = socketPath
    }

    /// Whether the app is listening.
    public var isListening: Bool { UnixSocket.isListening(socketPath.path) }

    /// The command's result. The app's own refusal throws `CommandError`; no answer at all throws
    /// `ControlClientError`.
    public func send(_ command: String, params: [String: JSONValue] = [:], timeout: Double = 30) async throws -> JSONValue {
        try await withCheckedThrowingContinuation { continuation in
            DispatchQueue.global(qos: .userInitiated).async {
                continuation.resume(with: Result { try self.sendSync(command, params: params, timeout: timeout) })
            }
        }
    }

    /// `send`, blocking the calling thread.
    public func sendSync(_ command: String, params: [String: JSONValue] = [:], timeout: Double = 30) throws -> JSONValue {
        let path = socketPath.path
        let fd: Int32
        do {
            fd = try UnixSocket.open(path)
        } catch let failure as UnixSocket.Failure {
            switch failure.code {
            case ENOENT, ENOTDIR:
                throw ControlClientError.unreachable("LayerThing isn't running: there's no control socket at \(path).")
            case ECONNREFUSED:
                throw ControlClientError.unreachable("LayerThing isn't running: nothing is listening at \(path).")
            default:
                throw ControlClientError.connectionFailed("Couldn't connect to LayerThing at \(path): \(failure.message)")
            }
        }
        defer { close(fd) }

        let deadline = ContinuousClock.now + .seconds(Swift.max(0, timeout))
        let encoder = JSONEncoder()
        encoder.outputFormatting = [.sortedKeys, .withoutEscapingSlashes]
        var request: Data
        do {
            request = try encoder.encode(CommandRequest(id: 1, command: command, params: params))
        } catch {
            throw CommandError("The params couldn't be written as JSON: \(error.localizedDescription)")
        }
        request.append(0x0A)

        let line: Data
        do {
            try UnixSocket.send(fd, request, until: deadline)
            var buffer = Data()
            guard let answer = try UnixSocket.nextLine(fd, buffer: &buffer, until: deadline) else {
                throw ControlClientError.connectionFailed("LayerThing closed the connection before answering \(command).")
            }
            line = answer
        } catch is UnixSocket.TimedOut {
            throw ControlClientError.timedOut("LayerThing didn't answer \(command) within \(Self.seconds(timeout)) s.")
        } catch let failure as UnixSocket.Failure {
            throw ControlClientError.connectionFailed("The connection to LayerThing broke: \(failure.message)")
        }

        let response: CommandResponse
        do {
            response = try JSONDecoder().decode(CommandResponse.self, from: line)
        } catch {
            throw ControlClientError.badReply("LayerThing's answer to \(command) wasn't a reply: \(String(decoding: line.prefix(200), as: UTF8.self))")
        }
        guard response.ok else { throw CommandError(response.error ?? "LayerThing couldn't run \(command).") }
        return response.result ?? .null
    }

    /// Seconds as a person writes them: 30, 0.2.
    static func seconds(_ value: Double) -> String { LookValidator.format(value) }
}

extension ControlPaths {
    /// The designer's own build, relative to the source tree.
    public static let codexBuild = "build/DerivedData/CODEX/Build/Products/Debug/LayerThing.app"

    /// The app the CLI starts when LayerThing isn't running: `LAYERTHING_APP` if set, else the CODEX build in
    /// the source tree the CLI sits in (found by `Engine/Package.swift` above it) once that build exists.
    /// Nil means start whatever app has the bundle id.
    public static func appToLaunch(environment: [String: String], executable: URL) -> URL? {
        if let app = environment["LAYERTHING_APP"], !app.isEmpty { return URL(fileURLWithPath: app) }
        var folder = (executable.path as NSString).deletingLastPathComponent
        while !folder.isEmpty {
            let root = folder as NSString
            if FileManager.default.fileExists(atPath: root.appendingPathComponent("Engine/Package.swift")) {
                let app = URL(fileURLWithPath: folder).appendingPathComponent(codexBuild)
                return FileManager.default.fileExists(atPath: app.path) ? app : nil
            }
            let parent = root.deletingLastPathComponent
            if parent == folder { break }
            folder = parent
        }
        return nil
    }
}
