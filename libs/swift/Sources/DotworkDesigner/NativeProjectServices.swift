import Foundation
import SwiftUI
import UniformTypeIdentifiers

// MARK: - Wire models (decoded 1:1 from `dotwork-server` `session_routes.rs`)

/// One entry of `GET /api/dotwork/projects` → `projects[]`.
public struct NativeProjectListing: Codable, Equatable, Sendable, Identifiable {
    public var id: String
    public var path: String
    public var title: String
    public var kind: String
}

/// One entry of `GET /api/dotwork/projects` → `sessions[]`.
public struct NativeOpenSessionListing: Codable, Equatable, Sendable, Identifiable {
    public var id: String
    public var title: String?
    public var sourcePath: String?
    public var rev: UInt64?
}

public struct NativeProjectsResponse: Codable, Equatable, Sendable {
    public var projects: [NativeProjectListing]
    public var sessions: [NativeOpenSessionListing]

    enum CodingKeys: String, CodingKey { case projects, sessions }

    public init(projects: [NativeProjectListing] = [], sessions: [NativeOpenSessionListing] = []) {
        self.projects = projects
        self.sessions = sessions
    }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        projects = try c.decodeIfPresent([NativeProjectListing].self, forKey: .projects) ?? []
        sessions = try c.decodeIfPresent([NativeOpenSessionListing].self, forKey: .sessions) ?? []
    }
}

/// `paperclip::InferredToken` (subset; `value` kept as rendered text).
public struct NativeProjectToken: Equatable, Sendable, Identifiable {
    public var id: String { refPath ?? name }
    public var name: String
    public var refPath: String?
    public var typeName: String
    public var category: String
    public var valueText: String
}

/// `paperclip::ComponentInterface` (subset).
public struct NativeProjectComponent: Codable, Equatable, Sendable, Identifiable {
    public var id: String
    public var file: String
    public var name: String
    public var isPublic: Bool
    public var target: String
}

/// `GET /api/dotwork/sessions/{id}/pc/interface` → `interface`.
public struct NativeProjectInterface: Equatable, Sendable {
    public var entry: String
    public var target: String
    public var tokens: [NativeProjectToken]
    public var components: [NativeProjectComponent]

    public init(entry: String = "", target: String = "", tokens: [NativeProjectToken] = [], components: [NativeProjectComponent] = []) {
        self.entry = entry
        self.target = target
        self.tokens = tokens
        self.components = components
    }
}

/// `dotproj::ProjectSourceItem` (subset) from `GET /sessions/{id}/sources`.
public struct NativeProjectAsset: Codable, Equatable, Sendable, Identifiable {
    public var id: String
    public var filename: String
    public var mediaType: String
    public var bytesLen: UInt64
    public var role: String?
    public var width: UInt32?
    public var height: UInt32?

    enum CodingKeys: String, CodingKey { case id, filename, mediaType, bytesLen, role, width, height }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        id = try c.decode(String.self, forKey: .id)
        filename = try c.decode(String.self, forKey: .filename)
        mediaType = try c.decodeIfPresent(String.self, forKey: .mediaType) ?? "application/octet-stream"
        bytesLen = try c.decodeIfPresent(UInt64.self, forKey: .bytesLen) ?? 0
        // `SourceRole` may serialize as a bare string or a tagged object; keep the string form only.
        role = try? c.decodeIfPresent(String.self, forKey: .role)
        width = try c.decodeIfPresent(UInt32.self, forKey: .width)
        height = try c.decodeIfPresent(UInt32.self, forKey: .height)
    }
}

/// Incremental exploration snapshot (`ExplorationSnapshot` subset + opaque envelopes).
public struct NativeExplorationSnapshot: Equatable, Sendable {
    public static let defaultMaxEnvelopeBytes = 256 * 1024

    public struct Envelope: Equatable, Sendable {
        public var sequence: UInt64
        public var generation: UInt64
        public var json: String
    }

    public var explorationId: String
    public var activeGeneration: UInt64
    public var latestSequence: UInt64
    public var envelopes: [Envelope]
    public var droppedOversized: Int
}

/// Bounded backoff schedule for follow-up polling (pure, testable).
public struct NativePollSchedule: Equatable, Sendable {
    public var initialDelay: Double = 0.5
    public var maxDelay: Double = 3.0
    public var maxAttempts: Int = 80
    public var maxIdleAttempts: Int = 20

    public init() {}

    public func delay(attempt: Int, idleStreak: Int) -> Double {
        // Grow only while nothing new arrives; reset to fast cadence on progress.
        min(maxDelay, initialDelay * pow(1.5, Double(max(0, idleStreak))))
    }
}

/// `POST /api/dotwork/sessions/{id}/export-dotwork` response.
public struct NativeDotworkExport: Equatable, Sendable {
    public var filename: String
    public var skinHash: String?
    public var bytes: Data
}

/// `POST /api/dotwork/sessions/{id}/pc/canvas` response (subset).
public struct NativeCreatedPcFile: Equatable, Sendable {
    public var path: String
    public var diagnosticsCount: Int
}

public enum NativeProjectServiceError: Error, Equatable, LocalizedError {
    case http(Int, String)
    case rejected(String)
    case decode(String)
    case noSession

    public var errorDescription: String? {
        switch self {
        case .http(let code, let msg): return "HTTP \(code): \(msg.prefix(240))"
        case .rejected(let msg): return msg
        case .decode(let msg): return "Unexpected server response: \(msg)"
        case .noSession: return "Connect to a project session first."
        }
    }
}

// MARK: - Pure decoders (unit-tested; no I/O)

public enum NativeProjectDecoding {
    static func envelope(_ data: Data) throws -> [String: Any] {
        guard let obj = try JSONSerialization.jsonObject(with: data) as? [String: Any] else {
            throw NativeProjectServiceError.decode("expected JSON object")
        }
        if (obj["ok"] as? Bool) == false {
            throw NativeProjectServiceError.rejected((obj["error"] as? String) ?? "Request rejected")
        }
        return obj
    }

    public static func projects(_ data: Data) throws -> NativeProjectsResponse {
        _ = try envelope(data)
        return try JSONDecoder().decode(NativeProjectsResponse.self, from: data)
    }

    public static func interface(_ data: Data) throws -> NativeProjectInterface {
        let obj = try envelope(data)
        guard let iface = obj["interface"] as? [String: Any] else {
            throw NativeProjectServiceError.decode("missing interface")
        }
        let tokens: [NativeProjectToken] = (iface["tokens"] as? [[String: Any]] ?? []).compactMap { t in
            guard let name = t["name"] as? String else { return nil }
            return NativeProjectToken(
                name: name,
                refPath: t["refPath"] as? String,
                typeName: (t["typeName"] as? String) ?? "",
                category: (t["category"] as? String) ?? "",
                valueText: renderValue(t["value"])
            )
        }
        var components: [NativeProjectComponent] = []
        if let raw = iface["components"] {
            let compData = try JSONSerialization.data(withJSONObject: raw)
            components = (try? JSONDecoder().decode([LenientComponent].self, from: compData))?.compactMap(\.value) ?? []
        }
        return NativeProjectInterface(
            entry: (iface["entry"] as? String) ?? "",
            target: (iface["target"] as? String) ?? "",
            tokens: tokens,
            components: components
        )
    }

    public static func assets(_ data: Data) throws -> [NativeProjectAsset] {
        let obj = try envelope(data)
        let raw = obj["sources"] ?? []
        let items = (raw as? [Any]) ?? []
        return items.compactMap { item in
            guard let d = try? JSONSerialization.data(withJSONObject: item) else { return nil }
            return try? JSONDecoder().decode(NativeProjectAsset.self, from: d)
        }
    }

    public static func export(_ data: Data) throws -> NativeDotworkExport {
        let obj = try envelope(data)
        guard let b64 = obj["dotworkBase64"] as? String, let bytes = Data(base64Encoded: b64) else {
            throw NativeProjectServiceError.decode("missing dotworkBase64")
        }
        let filename = (obj["filename"] as? String).flatMap { $0.isEmpty ? nil : $0 } ?? "export.dotwork"
        return NativeDotworkExport(filename: filename, skinHash: obj["skinHash"] as? String, bytes: bytes)
    }

    public static func pcSource(_ data: Data) throws -> String {
        let obj = try envelope(data)
        guard let content = obj["content"] as? String else { throw NativeProjectServiceError.decode("missing content") }
        return content
    }

    public static func createdPc(_ data: Data) throws -> NativeCreatedPcFile {
        let obj = try envelope(data)
        guard let path = obj["path"] as? String else { throw NativeProjectServiceError.decode("missing path") }
        return NativeCreatedPcFile(path: path, diagnosticsCount: (obj["diagnostics"] as? [Any])?.count ?? 0)
    }

    /// Builds the Rust `ExplorationUiEvent::Described` JSON from a describe response.
    public static func describedEventJSON(_ describe: ExplorationDescribeResponse) throws -> String {
        struct Described: Encodable {
            let type = "exploration/described"
            let offers: [ExplorationEngineOffer]
            let activeTarget: String?
            let taste: ExplorationTasteSnapshot
        }
        let data = try JSONEncoder().encode(Described(
            offers: describe.engines,
            activeTarget: describe.activeTarget.isEmpty ? nil : describe.activeTarget,
            taste: describe.taste
        ))
        return String(decoding: data, as: UTF8.self)
    }

    /// Decodes `GET /sessions/{id}/explorations/{exp_id}?afterSequence=N` into opaque envelopes.
    ///
    /// Envelopes are kept as raw JSON and fed verbatim into the Rust core as
    /// `exploration/envelopeReceived`, so Swift never re-models engine events. Envelopes larger than
    /// `maxEnvelopeBytes` are dropped (artifacts must travel as CAS digests, never inline pixels).
    public static func explorationSnapshot(
        _ data: Data,
        afterSequence: UInt64,
        maxEnvelopeBytes: Int = NativeExplorationSnapshot.defaultMaxEnvelopeBytes
    ) throws -> NativeExplorationSnapshot {
        guard let obj = try JSONSerialization.jsonObject(with: data) as? [String: Any] else {
            throw NativeProjectServiceError.decode("expected exploration snapshot object")
        }
        if let err = obj["error"] as? String { throw NativeProjectServiceError.rejected(err) }
        guard let explorationId = obj["explorationId"] as? String else {
            throw NativeProjectServiceError.decode("missing explorationId")
        }
        let events = (obj["events"] as? [[String: Any]]) ?? []
        var envelopes: [NativeExplorationSnapshot.Envelope] = []
        var dropped = 0
        for ev in events {
            guard let seq = (ev["sequence"] as? NSNumber)?.uint64Value, seq > afterSequence,
                  (ev["explorationId"] as? String) == explorationId,
                  let raw = try? JSONSerialization.data(withJSONObject: ev, options: [.sortedKeys])
            else { continue }
            if raw.count > maxEnvelopeBytes { dropped += 1; continue }
            envelopes.append(.init(
                sequence: seq,
                generation: (ev["generation"] as? NSNumber)?.uint64Value ?? 0,
                json: String(decoding: raw, as: UTF8.self)
            ))
        }
        envelopes.sort { $0.sequence < $1.sequence }
        return NativeExplorationSnapshot(
            explorationId: explorationId,
            activeGeneration: (obj["activeGeneration"] as? NSNumber)?.uint64Value ?? 0,
            latestSequence: (obj["latestSequence"] as? NSNumber)?.uint64Value ?? afterSequence,
            envelopes: envelopes,
            droppedOversized: dropped
        )
    }

    /// Wraps a raw envelope JSON string as the Rust `exploration/envelopeReceived` event.
    public static func envelopeReceivedEventJSON(_ envelopeJSON: String) -> String {
        #"{"type":"exploration/envelopeReceived","envelope":"# + envelopeJSON + "}"
    }

    /// True once every slot of the active run reached a terminal status (server `SlotStatus`).
    public static func isRunSettled(_ slots: [ExplorationSlotRecord]) -> Bool {
        !slots.isEmpty && slots.allSatisfy { ["ready", "failed", "cancelled"].contains($0.status.lowercased()) }
    }

    static func renderValue(_ v: Any?) -> String {
        switch v {
        case let s as String: return s
        case let n as NSNumber: return n.stringValue
        case nil, is NSNull: return ""
        case let other?:
            if JSONSerialization.isValidJSONObject(other),
               let d = try? JSONSerialization.data(withJSONObject: other, options: [.sortedKeys]) {
                return String(decoding: d, as: UTF8.self)
            }
            return String(describing: other)
        }
    }

    private struct LenientComponent: Decodable {
        let value: NativeProjectComponent?
        init(from decoder: Decoder) throws {
            value = try? NativeProjectComponent(from: decoder)
        }
    }
}

/// Small JSON event encoder for Rust exploration transitions (no engine ids baked in).
enum NativeExplorationEvents {
    static func encode(_ object: [String: Any]) -> String {
        let data = (try? JSONSerialization.data(withJSONObject: object)) ?? Data("{}".utf8)
        return String(decoding: data, as: UTF8.self)
    }
    static func targetSelected(_ id: String) -> String { encode(["type": "exploration/targetSelected", "targetId": id]) }
    static func candidateFocused(_ id: String?) -> String {
        encode(["type": "exploration/candidateFocused", "candidateId": id.map { $0 as Any } ?? NSNull()])
    }
    static func steering(count: Int? = nil, drift: Double? = nil, referencePull: Double? = nil) -> String {
        var o: [String: Any] = ["type": "exploration/steeringChanged"]
        if let count { o["count"] = count }
        if let drift { o["drift"] = drift }
        if let referencePull { o["referencePull"] = referencePull }
        return encode(o)
    }
    static func started(_ ack: ExplorationStartAck) throws -> String {
        struct Started: Encodable { let type = "exploration/started"; let ack: ExplorationStartAck }
        return String(decoding: try JSONEncoder().encode(Started(ack: ack)), as: UTF8.self)
    }
    static func promoted(_ receipt: ExplorationPromoteReceipt) throws -> String {
        struct Promoted: Encodable { let type = "exploration/promoted"; let receipt: ExplorationPromoteReceipt }
        return String(decoding: try JSONEncoder().encode(Promoted(receipt: receipt)), as: UTF8.self)
    }
}

// MARK: - Export document for `.fileExporter`

public struct NativeDotworkFileDocument: FileDocument {
    public static var readableContentTypes: [UTType] { [Self.dotworkType] }
    public static var dotworkType: UTType { UTType(filenameExtension: "dotwork") ?? .zip }

    public var data: Data
    public init(data: Data) { self.data = data }
    public init(configuration: ReadConfiguration) throws {
        data = configuration.file.regularFileContents ?? Data()
    }
    public func fileWrapper(configuration: WriteConfiguration) throws -> FileWrapper {
        FileWrapper(regularFileWithContents: data)
    }
}

// MARK: - Main-actor service (all I/O lives here)

public enum NativeLoadState<Value: Equatable & Sendable>: Equatable, Sendable {
    case idle
    case loading
    case loaded(Value)
    case failed(String)
    case unsupported(String)

    public var value: Value? { if case .loaded(let v) = self { return v } else { return nil } }
}

@MainActor
public final class NativeProjectService: ObservableObject {
    @Published public private(set) var projects: NativeLoadState<NativeProjectsResponse> = .idle
    @Published public private(set) var interface: NativeLoadState<NativeProjectInterface> = .idle
    @Published public private(set) var assets: NativeLoadState<[NativeProjectAsset]> = .idle
    @Published public private(set) var source: NativeLoadState<String> = .idle
    @Published public private(set) var exportState: NativeLoadState<String> = .idle
    @Published public private(set) var createState: NativeLoadState<String> = .idle
    @Published public var pendingExport: NativeDotworkFileDocument?
    @Published public var pendingExportName: String = "export.dotwork"

    // Exploration
    @Published public private(set) var exploration = ExplorationUiState()
    @Published public private(set) var explorationStatus: NativeLoadState<String> = .idle
    @Published public private(set) var lastStartAck: ExplorationStartAck?
    /// Follow-up candidate polling status (`.loading` while polling).
    @Published public private(set) var pollStatus: NativeLoadState<String> = .idle

    private var pollTask: Task<Void, Never>?
    private var pollToken = UUID()
    private var pollCursor: UInt64 = 0
    public var pollSchedule = NativePollSchedule()

    private let urlSession: URLSession
    private var explorationClient: DotworkExplorationClient?
    private var explorationSessionId: String?
    private let principalId: String

    public init(urlSession: URLSession = .shared, principalId: String = "native-designer") {
        self.urlSession = urlSession
        self.principalId = principalId
    }

    // MARK: Plumbing

    private func sessionURL(_ handle: DotworkServerSessionHandle, _ suffix: String) -> URL {
        var url = handle.serverBaseURL.appendingPathComponent("api/dotwork/sessions").appendingPathComponent(handle.sessionId)
        for seg in suffix.split(separator: "/") { url.appendPathComponent(String(seg)) }
        return url
    }

    private func fetch(
        _ url: URL,
        method: String = "GET",
        json: [String: Any]? = nil,
        headers: [String: String] = [:]
    ) async throws -> Data {
        var req = URLRequest(url: url)
        req.httpMethod = method
        for (k, v) in headers { req.setValue(v, forHTTPHeaderField: k) }
        if let json {
            req.setValue("application/json", forHTTPHeaderField: "Content-Type")
            req.httpBody = try JSONSerialization.data(withJSONObject: json)
        }
        let (data, response) = try await urlSession.data(for: req)
        if let http = response as? HTTPURLResponse, !(200..<300).contains(http.statusCode) {
            let msg = (try? JSONSerialization.jsonObject(with: data) as? [String: Any])?["error"] as? String
            throw NativeProjectServiceError.http(http.statusCode, msg ?? String(decoding: data, as: UTF8.self))
        }
        return data
    }

    private static func message(_ error: Error) -> String {
        (error as? LocalizedError)?.errorDescription ?? error.localizedDescription
    }

    private static func isUnsupported(_ error: Error) -> Bool {
        if case NativeProjectServiceError.http(let code, _) = error { return code == 404 || code == 405 || code == 501 }
        return false
    }

    // MARK: Projects

    public func loadProjects(serverURL: URL) async {
        projects = .loading
        do {
            let data = try await fetch(serverURL.appendingPathComponent("api/dotwork/projects"))
            projects = .loaded(try NativeProjectDecoding.projects(data))
        } catch {
            projects = Self.isUnsupported(error) ? .unsupported("This server does not list projects.") : .failed(Self.message(error))
        }
    }

    // MARK: Resources

    public func loadResources(handle: DotworkServerSessionHandle) async {
        interface = .loading
        assets = .loading
        do {
            var url = sessionURL(handle, "pc/interface")
            if let entry = handle.activePcPath, var comps = URLComponents(url: url, resolvingAgainstBaseURL: false) {
                comps.queryItems = [URLQueryItem(name: "entry", value: entry)]
                url = comps.url ?? url
            }
            interface = .loaded(try NativeProjectDecoding.interface(try await fetch(url)))
        } catch {
            interface = Self.isUnsupported(error) ? .unsupported("No Paperclip interface for this project.") : .failed(Self.message(error))
        }
        do {
            assets = .loaded(try NativeProjectDecoding.assets(try await fetch(sessionURL(handle, "sources"))))
        } catch {
            assets = Self.isUnsupported(error) ? .unsupported("This session has no source assets.") : .failed(Self.message(error))
        }
    }

    public func loadSource(handle: DotworkServerSessionHandle, pcPath: String) async {
        source = .loading
        do {
            let clean = pcPath.hasPrefix("/") ? String(pcPath.dropFirst()) : pcPath
            let data = try await fetch(sessionURL(handle, "pc/\(clean)"))
            source = .loaded(try NativeProjectDecoding.pcSource(data))
        } catch {
            source = Self.isUnsupported(error) ? .unsupported("Source unavailable for \(pcPath).") : .failed(Self.message(error))
        }
    }

    /// Creates a new canvas `.pc` file in the session's own render target (server picks a unique path).
    public func createPcFile(handle: DotworkServerSessionHandle, name: String) async {
        let trimmed = name.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmed.isEmpty else {
            createState = .failed("Enter a file name.")
            return
        }
        guard !handle.target.isEmpty else {
            createState = .unsupported("Session has no render target.")
            return
        }
        createState = .loading
        do {
            let data = try await fetch(
                sessionURL(handle, "pc/canvas"),
                method: "POST",
                json: ["target": handle.target, "name": trimmed, "author": principalId]
            )
            let created = try NativeProjectDecoding.createdPc(data)
            createState = .loaded(created.path)
        } catch {
            createState = Self.isUnsupported(error) ? .unsupported("This server cannot create .pc files.") : .failed(Self.message(error))
        }
    }

    // MARK: Export (user initiated)

    public func exportDotwork(handle: DotworkServerSessionHandle) async {
        exportState = .loading
        do {
            let data = try await fetch(sessionURL(handle, "export-dotwork"), method: "POST", json: [:])
            let exp = try NativeProjectDecoding.export(data)
            pendingExportName = exp.filename
            pendingExport = NativeDotworkFileDocument(data: exp.bytes)
            exportState = .loaded("\(exp.filename) · \(ByteCountFormatter.string(fromByteCount: Int64(exp.bytes.count), countStyle: .file))")
        } catch {
            exportState = Self.isUnsupported(error) ? .unsupported("Export is not available for this session.") : .failed(Self.message(error))
        }
    }

    public func finishExport(_ result: Result<URL, Error>) {
        pendingExport = nil
        switch result {
        case .success(let url): exportState = .loaded("Saved \(url.lastPathComponent)")
        case .failure(let e): exportState = .failed(Self.message(e))
        }
    }

    // MARK: Exploration (DotworkExplorationClient + Rust reduce)

    private func client(for handle: DotworkServerSessionHandle) -> DotworkExplorationClient {
        if let explorationClient, explorationSessionId == handle.sessionId { return explorationClient }
        stopPolling(reason: nil)
        let c = DotworkExplorationClient(config: .init(
            baseURL: handle.serverBaseURL,
            sessionId: handle.sessionId,
            principalId: principalId
        ))
        explorationClient = c
        explorationSessionId = handle.sessionId
        exploration = ExplorationUiState()
        lastStartAck = nil
        return c
    }

    private func apply(_ client: DotworkExplorationClient, _ eventJSON: String) {
        do {
            exploration = try client.reduce(state: exploration, eventJSON: eventJSON)
        } catch {
            explorationStatus = .failed(Self.message(error))
        }
    }

    public func describeExploration(handle: DotworkServerSessionHandle) async {
        let c = client(for: handle)
        explorationStatus = .loading
        do {
            let describe = try await c.describe()
            apply(c, try NativeProjectDecoding.describedEventJSON(describe))
            explorationStatus = describe.engines.isEmpty
                ? .unsupported("No exploration engines are offered for this project.")
                : .loaded("\(describe.engines.count) engine(s)")
        } catch {
            let msg = Self.message(error)
            explorationStatus = msg.contains("HTTP 404") ? .unsupported("Exploration is not available on this server.") : .failed(msg)
        }
    }

    public func selectExplorationTarget(handle: DotworkServerSessionHandle, targetId: String) {
        apply(client(for: handle), NativeExplorationEvents.targetSelected(targetId))
    }

    public func setExplorationCount(handle: DotworkServerSessionHandle, count: Int) {
        apply(client(for: handle), NativeExplorationEvents.steering(count: count))
    }

    public func focusCandidate(handle: DotworkServerSessionHandle, candidateId: String?) {
        apply(client(for: handle), NativeExplorationEvents.candidateFocused(candidateId))
    }

    public func startExploration(handle: DotworkServerSessionHandle, instruction: String) async {
        let c = client(for: handle)
        let trimmed = instruction.trimmingCharacters(in: .whitespacesAndNewlines)
        explorationStatus = .loading
        do {
            let opts = trimmed.isEmpty ? nil : NativeExplorationEvents.encode(["instruction": trimmed])
            guard let req = try c.buildStartRequest(state: exploration, optionsJSON: opts) else {
                explorationStatus = .unsupported("Pick an engine before exploring.")
                return
            }
            let ack = try await c.start(req)
            lastStartAck = ack
            apply(c, try NativeExplorationEvents.started(ack))
            explorationStatus = .loaded("Run \(ack.runId) · \(ack.slots.count) slot(s)")
            startPolling(handle: handle, explorationId: ack.explorationId, generation: ack.generation)
        } catch {
            explorationStatus = .failed(Self.message(error))
        }
    }

    // MARK: Follow-up candidate polling (snapshot → Rust envelopeReceived)

    /// Cancels any in-flight poll. Late responses are discarded via `pollToken`.
    public func stopPolling(reason: String? = "Stopped") {
        pollTask?.cancel()
        pollTask = nil
        pollToken = UUID()
        if let reason, pollStatus == .loading { pollStatus = .loaded(reason) }
        if reason == nil { pollStatus = .idle }
    }

    /// Resumes polling for the current exploration (e.g. view reappeared) if a run is unsettled.
    public func resumePollingIfNeeded(handle: DotworkServerSessionHandle) {
        guard pollTask == nil, explorationSessionId == handle.sessionId,
              let id = exploration.explorationId,
              !NativeProjectDecoding.isRunSettled(exploration.slots) else { return }
        startPolling(handle: handle, explorationId: id, generation: exploration.activeGeneration)
    }

    private func startPolling(handle: DotworkServerSessionHandle, explorationId: String, generation: UInt64) {
        stopPolling(reason: nil)
        pollCursor = exploration.latestSequence
        let token = UUID()
        pollToken = token
        pollStatus = .loading
        let schedule = pollSchedule
        pollTask = Task { [weak self] in
            var idle = 0
            for attempt in 0..<schedule.maxAttempts {
                guard let self, !Task.isCancelled else { return }
                let outcome = await self.pollOnce(handle: handle, explorationId: explorationId, generation: generation, token: token)
                switch outcome {
                case .stale, .finished: return
                case .progressed: idle = 0
                case .idle:
                    idle += 1
                    if idle >= schedule.maxIdleAttempts {
                        self.finishPoll(token, .loaded("No new candidate updates; refresh to check again."))
                        return
                    }
                }
                let delay = schedule.delay(attempt: attempt, idleStreak: idle)
                try? await Task.sleep(nanoseconds: UInt64(delay * 1_000_000_000))
            }
            self?.finishPoll(token, .loaded("Stopped checking for candidates after the polling limit."))
        }
    }

    private enum PollOutcome { case progressed, idle, finished, stale }

    private func finishPoll(_ token: UUID, _ status: NativeLoadState<String>) {
        guard token == pollToken else { return }
        pollStatus = status
        pollTask = nil
    }

    private func pollOnce(
        handle: DotworkServerSessionHandle,
        explorationId: String,
        generation: UInt64,
        token: UUID
    ) async -> PollOutcome {
        let after = max(pollCursor, exploration.latestSequence)
        var url = sessionURL(handle, "explorations/\(explorationId)")
        if var comps = URLComponents(url: url, resolvingAgainstBaseURL: false) {
            comps.queryItems = [URLQueryItem(name: "afterSequence", value: String(after))]
            url = comps.url ?? url
        }
        let data: Data
        do {
            data = try await fetch(url, headers: ["x-dotwork-principal": principalId])
        } catch {
            guard token == pollToken, !Task.isCancelled else { return .stale }
            if case NativeProjectServiceError.http(let code, _) = error, code == 404 || code == 405 {
                finishPoll(token, .unsupported("Live candidate updates aren't available on this server."))
            } else {
                finishPoll(token, .failed(Self.message(error)))
            }
            return .finished
        }
        // Stale guard: session switched, poll restarted, or a newer run superseded this one.
        guard token == pollToken, !Task.isCancelled,
              explorationSessionId == handle.sessionId,
              exploration.explorationId == explorationId,
              exploration.activeGeneration <= generation,
              let client = explorationClient
        else { return .stale }

        let snap: NativeExplorationSnapshot
        do {
            snap = try NativeProjectDecoding.explorationSnapshot(data, afterSequence: after)
        } catch {
            finishPoll(token, .failed(Self.message(error)))
            return .finished
        }
        if snap.activeGeneration > generation {
            finishPoll(token, .loaded("A newer run replaced this one."))
            return .finished
        }
        pollCursor = max(after, snap.latestSequence, snap.envelopes.last?.sequence ?? 0)
        var rejected = 0
        for env in snap.envelopes where env.generation == generation {
            do {
                exploration = try client.reduce(
                    state: exploration,
                    eventJSON: NativeProjectDecoding.envelopeReceivedEventJSON(env.json)
                )
            } catch {
                rejected += 1 // Unknown/forward-compatible engine event; Rust core declined it.
            }
        }
        if snap.droppedOversized > 0 || rejected > 0 {
            explorationStatus = .loaded("Skipped \(snap.droppedOversized + rejected) unreadable update(s).")
        }
        if NativeProjectDecoding.isRunSettled(exploration.slots) {
            let ready = exploration.slots.filter { $0.status.lowercased() == "ready" }.count
            finishPoll(token, .loaded("Run finished · \(ready)/\(exploration.slots.count) ready"))
            return .finished
        }
        return snap.envelopes.isEmpty ? .idle : .progressed
    }

    public func promoteFocused(handle: DotworkServerSessionHandle) async {
        let c = client(for: handle)
        guard let explorationId = exploration.explorationId, let cand = exploration.focusedCandidate else {
            explorationStatus = .unsupported("Focus a candidate to promote.")
            return
        }
        explorationStatus = .loading
        do {
            let receipt = try await c.promote(ExplorationPromoteRequest(
                explorationId: explorationId,
                candidateId: cand.id,
                candidateRevision: cand.revision
            ))
            apply(c, try NativeExplorationEvents.promoted(receipt))
            explorationStatus = .loaded("Promoted at rev \(receipt.committedRev)")
        } catch {
            explorationStatus = .failed(Self.message(error))
        }
    }
}
