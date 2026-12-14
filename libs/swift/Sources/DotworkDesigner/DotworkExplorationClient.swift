import Foundation

// MARK: - Strongly-Typed Exploration Models (1:1 Mirror of Rust `dotwork-designer-core::exploration`)

/// Strict `Sendable` JSON value for arbitrary engine-defined control values (`Bool`, `Double`, `String`, arrays, objects).
public enum ExplorationJSONValue: Codable, Equatable, Sendable {
    case null
    case bool(Bool)
    case number(Double)
    case string(String)
    case array([ExplorationJSONValue])
    case object([String: ExplorationJSONValue])

    public init(from decoder: Decoder) throws {
        let c = try decoder.singleValueContainer()
        if c.decodeNil() {
            self = .null
        } else if let b = try? c.decode(Bool.self) {
            self = .bool(b)
        } else if let n = try? c.decode(Double.self) {
            self = .number(n)
        } else if let s = try? c.decode(String.self) {
            self = .string(s)
        } else if let a = try? c.decode([ExplorationJSONValue].self) {
            self = .array(a)
        } else if let o = try? c.decode([String: ExplorationJSONValue].self) {
            self = .object(o)
        } else {
            throw DecodingError.dataCorruptedError(in: c, debugDescription: "Unsupported JSON value")
        }
    }

    public func encode(to encoder: Encoder) throws {
        var c = encoder.singleValueContainer()
        switch self {
        case .null: try c.encodeNil()
        case .bool(let b): try c.encode(b)
        case .number(let n): try c.encode(n)
        case .string(let s): try c.encode(s)
        case .array(let a): try c.encode(a)
        case .object(let o): try c.encode(o)
        }
    }
}

public struct ExplorationControlOption: Codable, Equatable, Sendable {
    public var value: String
    public var label: String
}

public struct ExplorationControlSpec: Codable, Equatable, Sendable, Identifiable {
    public var id: String
    public var label: String
    public var kind: String
    public var effect: String
    public var liveBinding: String?
    public var defaultValue: ExplorationJSONValue
    public var min: Double?
    public var max: Double?
    public var step: Double?
    public var options: [ExplorationControlOption]?
    public var group: String?
}

public struct ExplorationCountBounds: Codable, Equatable, Sendable {
    public var `default`: Int
    public var min: Int
    public var max: Int
}

public struct ExplorationSteeringCapabilities: Codable, Equatable, Sendable {
    public var supportsDrift: Bool
    public var supportsReferencePull: Bool
    public var supportsSelectionScope: Bool
    public var supportsMultiParentBlend: Bool
}

public struct ExplorationEngineOffer: Codable, Equatable, Sendable, Identifiable {
    public var id: String { targetId }
    public var targetId: String
    public var executorVersion: String
    public var label: String
    public var description: String?
    public var acceptedInputs: [String]
    public var outputProfiles: [String]
    public var count: ExplorationCountBounds
    public var steering: ExplorationSteeringCapabilities
    public var controls: [ExplorationControlSpec]
    public var availability: String
    public var limitations: [String]?
}

public struct ExplorationArtifactRef: Codable, Equatable, Sendable {
    public var digest: String
    public var mediaType: String
    public var byteLength: Int
    public var role: String
    public var format: String
    public var formatVersion: Int
    public var requires: [String]?
}

public struct ExplorationCheckpointOffer: Codable, Equatable, Sendable, Identifiable {
    public var id: String { ref }
    public var ref: String
    public var label: String
    public var description: String?
}

public struct ExplorationCandidate: Codable, Equatable, Sendable, Identifiable {
    public var id: String
    public var revision: Int
    public var targetId: String
    public var label: String
    public var readiness: String
    public var artifacts: [ExplorationArtifactRef]
    public var checkpoints: [ExplorationCheckpointOffer]
    public var controls: [ExplorationControlSpec]?
    public var continuation: String
    public var draftTakeRef: String?
    public var parentCandidateId: String?
    public var parentRevision: Int?
    public var lockedCheckpoint: String?
}

public struct ExplorationCandidateTrack: Codable, Equatable, Sendable {
    public var candidateId: String
    public var revisions: [ExplorationCandidate]
    public var displayedRevision: Int
    public var latestRevision: Int

    public var hasPendingUpgrade: Bool { latestRevision > displayedRevision }
    public var displayedCandidate: ExplorationCandidate? {
        revisions.first { $0.revision == displayedRevision } ?? revisions.last
    }
}

public struct ExplorationReflectionDiff: Codable, Equatable, Sendable {
    public var cut: [String]
    public var keep: [String]
    public var shift: [String]
}

public struct ExplorationReflectionState: Codable, Equatable, Sendable {
    public var summary: String
    public var interpretation: String?
    public var diff: ExplorationReflectionDiff?
    public var editableInterpretation: Bool
}

public struct ExplorationClarifierState: Codable, Equatable, Sendable {
    public var id: String
    public var question: String
    public var options: [String]
}

public struct ExplorationTasteSnapshot: Codable, Equatable, Sendable {
    public var version: UInt64
    public var summary: String
    public var keep: [String]
    public var avoid: [String]
    public var anchors: [ExplorationArtifactRef]

    public init(
        version: UInt64 = 0,
        summary: String = "",
        keep: [String] = [],
        avoid: [String] = [],
        anchors: [ExplorationArtifactRef] = []
    ) {
        self.version = version
        self.summary = summary
        self.keep = keep
        self.avoid = avoid
        self.anchors = anchors
    }
}

public struct ExplorationTasteDelta: Codable, Equatable, Sendable {
    public var addKeep: [String]
    public var addAvoid: [String]
    public var summaryPatch: String?
}

public struct ExplorationTasteProposalState: Codable, Equatable, Sendable {
    public var summary: String
    public var delta: ExplorationTasteDelta
}

public struct ExplorationSlotRecord: Codable, Equatable, Sendable {
    public var slot: Int
    public var attempt: Int
    public var status: String
    public var candidateId: String?
    public var latestRevision: Int?
    public var errorCode: String?
    public var errorMessage: String?
}

public struct ExplorationSlotProgress: Codable, Equatable, Sendable {
    public var label: String
    public var detail: String?
    public var fraction: Double?
}

public struct NormalizedRegion: Codable, Equatable, Sendable {
    public var x: Double
    public var y: Double
    public var width: Double
    public var height: Double

    public init(x: Double, y: Double, width: Double, height: Double) {
        self.x = x
        self.y = y
        self.width = width
        self.height = height
    }
}

public struct ExplorationSelectionRef: Codable, Equatable, Sendable {
    public var nodeId: String?
    public var layerId: String?
    public var region: NormalizedRegion?
    public var label: String?

    public init(
        nodeId: String? = nil,
        layerId: String? = nil,
        region: NormalizedRegion? = nil,
        label: String? = nil
    ) {
        self.nodeId = nodeId
        self.layerId = layerId
        self.region = region
        self.label = label
    }
}

public struct ExplorationStartAck: Codable, Equatable, Sendable {
    public var protocolVersion: Int
    public var explorationId: String
    public var runId: String
    public var generation: UInt64
    public var targetId: String
    public var intent: String
    public var fidelity: String
    public var slots: [ExplorationSlotRecord]
    public var baseEpoch: UInt64
    public var baseRev: UInt64
    public var baseTreeSha256: String
    public var idempotentReplay: Bool
}

public struct ExplorationPromoteRequest: Codable, Equatable, Sendable {
    public var explorationId: String
    public var candidateId: String
    public var candidateRevision: Int
    public var expectedBaseRev: UInt64?
    public var expectedTreeSha256: String?
    public var forceReconcile: Bool?
    public var label: String?
    public var idempotencyKey: String?

    public init(
        explorationId: String,
        candidateId: String,
        candidateRevision: Int,
        expectedBaseRev: UInt64? = nil,
        expectedTreeSha256: String? = nil,
        forceReconcile: Bool? = nil,
        label: String? = nil,
        idempotencyKey: String? = nil
    ) {
        self.explorationId = explorationId
        self.candidateId = candidateId
        self.candidateRevision = candidateRevision
        self.expectedBaseRev = expectedBaseRev
        self.expectedTreeSha256 = expectedTreeSha256
        self.forceReconcile = forceReconcile
        self.label = label
        self.idempotencyKey = idempotencyKey
    }
}

public struct ExplorationPromoteReceipt: Codable, Equatable, Sendable {
    public var explorationId: String
    public var candidateId: String
    public var candidateRevision: Int
    public var committedRev: UInt64
    public var committedTreeSha256: String
    public var promotedAtMs: UInt64
}

public struct ExplorationPartitionedControls: Codable, Equatable, Sendable {
    public var live: [ExplorationControlSpec]
    public var reroll: [ExplorationControlSpec]
}

public struct ExplorationCandidateRef: Codable, Equatable, Sendable {
    public var candidateId: String
    public var revision: Int
    public var continuation: String?
}

public struct ExplorationSteering: Codable, Equatable, Sendable {
    public var drift: Double?
    public var referencePull: Double?
    public var selection: ExplorationSelectionRef?
    public var lockCheckpoint: String?
}

public struct ExplorationStartRequest: Codable, Equatable, Sendable {
    public var explorationId: String?
    public var targetId: String
    public var slotTargets: [String]?
    public var base: ExplorationCandidateRef?
    public var instruction: String?
    public var interpretationOverride: String?
    public var clarifierAnswers: [String: String]?
    public var count: Int
    public var intent: String
    public var fidelity: String
    public var interactionMode: String?
    public var steering: ExplorationSteering
    public var controls: [String: ExplorationJSONValue]
    public var outputProfiles: [String]?
    public var muteTaste: Bool
}

public struct ExplorationDescribeResponse: Codable, Equatable, Sendable {
    public var protocolVersion: Int
    public var workspaceId: String
    public var rev: UInt64
    public var activeTarget: String
    public var taste: ExplorationTasteSnapshot
    public var engines: [ExplorationEngineOffer]
}

/// Strongly-typed pure Exploration UI state matching `dotwork-designer-core::ExplorationUiState` 1:1.
public struct ExplorationUiState: Codable, Equatable, Sendable {
    public var offers: [ExplorationEngineOffer]
    public var selectedTargetId: String?
    public var explorationId: String?
    public var activeRunId: String?
    public var activeGeneration: UInt64
    public var latestSequence: UInt64
    public var count: Int
    public var drift: Double
    public var referencePull: Double
    /// True once the user has chosen `referencePull`; otherwise each engine uses its own default.
    public var referencePullExplicit: Bool?
    public var selectionScope: ExplorationSelectionRef?
    public var activeCheckpointLock: String?
    public var focusedCandidateId: String?
    public var controlValues: [String: ExplorationJSONValue]
    public var slots: [ExplorationSlotRecord]
    public var slotProgress: [String: ExplorationSlotProgress]
    public var candidates: [String: ExplorationCandidateTrack]
    public var favorites: [String]
    public var reflection: ExplorationReflectionState?
    public var clarifier: ExplorationClarifierState?
    public var taste: ExplorationTasteSnapshot
    public var pendingTasteProposal: ExplorationTasteProposalState?
    public var lastPromotion: ExplorationPromoteReceipt?

    public init(
        offers: [ExplorationEngineOffer] = [],
        selectedTargetId: String? = nil,
        explorationId: String? = nil,
        activeRunId: String? = nil,
        activeGeneration: UInt64 = 0,
        latestSequence: UInt64 = 0,
        count: Int = 3,
        drift: Double = 0.45,
        referencePull: Double = 0.4,
        selectionScope: ExplorationSelectionRef? = nil,
        activeCheckpointLock: String? = nil,
        focusedCandidateId: String? = nil,
        controlValues: [String: ExplorationJSONValue] = [:],
        slots: [ExplorationSlotRecord] = [],
        slotProgress: [String: ExplorationSlotProgress] = [:],
        candidates: [String: ExplorationCandidateTrack] = [:],
        favorites: [String] = [],
        reflection: ExplorationReflectionState? = nil,
        clarifier: ExplorationClarifierState? = nil,
        taste: ExplorationTasteSnapshot = ExplorationTasteSnapshot(),
        pendingTasteProposal: ExplorationTasteProposalState? = nil,
        lastPromotion: ExplorationPromoteReceipt? = nil,
        referencePullExplicit: Bool? = nil
    ) {
        self.offers = offers
        self.selectedTargetId = selectedTargetId
        self.explorationId = explorationId
        self.activeRunId = activeRunId
        self.activeGeneration = activeGeneration
        self.latestSequence = latestSequence
        self.count = count
        self.drift = drift
        self.referencePull = referencePull
        self.referencePullExplicit = referencePullExplicit
        self.selectionScope = selectionScope
        self.activeCheckpointLock = activeCheckpointLock
        self.focusedCandidateId = focusedCandidateId
        self.controlValues = controlValues
        self.slots = slots
        self.slotProgress = slotProgress
        self.candidates = candidates
        self.favorites = favorites
        self.reflection = reflection
        self.clarifier = clarifier
        self.taste = taste
        self.pendingTasteProposal = pendingTasteProposal
        self.lastPromotion = lastPromotion
    }

    public var focusedCandidate: ExplorationCandidate? {
        guard let cid = focusedCandidateId else { return nil }
        return candidates[cid]?.displayedCandidate
    }
}

// MARK: - Zero-Wait Coalesced CAS Artifact Prefetch Cache

/// Thread-safe, bounded content-addressed (SHA-256) in-memory artifact prefetch cache for
/// zero-wait native Apple candidate switching (`.dotwork` Metal bundles, studies, posters).
public actor DotworkArtifactPrefetchCache {
    private let maxBytes: Int
    private var entries: [String: Data] = [:]
    private var lruOrder: [String] = []
    private var totalBytes: Int = 0
    private var inFlight: [String: Task<Data, Error>] = [:]

    public init(maxBytes: Int = 64 * 1024 * 1024) {
        self.maxBytes = max(1024 * 1024, maxBytes)
    }

    public func cached(digest: String) -> Data? {
        guard let data = entries[digest] else { return nil }
        touch(digest)
        return data
    }

    public func insert(digest: String, data: Data) {
        if let existing = entries[digest] {
            totalBytes -= existing.count
        }
        entries[digest] = data
        totalBytes += data.count
        touch(digest)
        evictIfNeeded()
    }

    public func fetchOrCached(
        digest: String,
        loader: @escaping @Sendable () async throws -> Data
    ) async throws -> Data {
        if let hit = cached(digest: digest) {
            return hit
        }
        if let running = inFlight[digest] {
            return try await running.value
        }
        let task = Task<Data, Error> {
            try await loader()
        }
        inFlight[digest] = task
        do {
            let bytes = try await task.value
            inFlight.removeValue(forKey: digest)
            insert(digest: digest, data: bytes)
            return bytes
        } catch {
            inFlight.removeValue(forKey: digest)
            throw error
        }
    }

    public func prefetch(
        digest: String,
        loader: @escaping @Sendable () async throws -> Data
    ) {
        guard entries[digest] == nil, inFlight[digest] == nil else { return }
        let task = Task<Data, Error> {
            try await loader()
        }
        inFlight[digest] = task
        Task {
            if let bytes = try? await task.value {
                self.finishPrefetch(digest: digest, bytes: bytes)
            } else {
                self.clearInFlight(digest: digest)
            }
        }
    }

    public func stats() -> (count: Int, totalBytes: Int) {
        (entries.count, totalBytes)
    }

    private func finishPrefetch(digest: String, bytes: Data) {
        inFlight.removeValue(forKey: digest)
        insert(digest: digest, data: bytes)
    }

    private func clearInFlight(digest: String) {
        inFlight.removeValue(forKey: digest)
    }

    private func touch(_ digest: String) {
        if let idx = lruOrder.firstIndex(of: digest) {
            lruOrder.remove(at: idx)
        }
        lruOrder.append(digest)
    }

    private func evictIfNeeded() {
        while totalBytes > maxBytes, !lruOrder.isEmpty {
            let oldest = lruOrder.removeFirst()
            if let removed = entries.removeValue(forKey: oldest) {
                totalBytes -= removed.count
            }
        }
    }
}

// MARK: - Strongly-Typed Pure-Swift 6 Remote & Local Exploration Client (Zero WebKit)

/// Pure-Swift 6 Creative Exploration client backed by the shared Rust `dotwork-designer-core`
/// state machine (`DotworkDesignerCore`) and zero-WebKit Metal playback.
///
/// Strictly Wall-20b & Wall-15d compliant: zero WebKit, zero concrete engine IDs.
public final class DotworkExplorationClient: @unchecked Sendable {
    public struct Configuration: Sendable {
        public let baseURL: URL
        public let sessionId: String
        public let principalId: String
        public let bearerToken: String?
        public let outputProfiles: [String]

        public init(
            baseURL: URL,
            sessionId: String,
            principalId: String,
            bearerToken: String? = nil,
            outputProfiles: [String] = []
        ) {
            self.baseURL = baseURL
            self.sessionId = sessionId
            self.principalId = principalId
            self.bearerToken = bearerToken
            self.outputProfiles = outputProfiles
        }
    }

    public let config: Configuration
    public let cache: DotworkArtifactPrefetchCache
    private let urlSession: URLSession

    public init(
        config: Configuration,
        cache: DotworkArtifactPrefetchCache = DotworkArtifactPrefetchCache(),
        urlSession: URLSession = .shared
    ) {
        self.config = config
        self.cache = cache
        self.urlSession = urlSession
    }

    /// Strongly-typed pure Rust transition (`(ExplorationUiState, eventJSON) -> ExplorationUiState`).
    public func reduce(state: ExplorationUiState, eventJSON: String) throws -> ExplorationUiState {
        try DotworkDesignerCore.transitionExploration(state: state, eventJSON: eventJSON)
    }

    /// Strongly-typed partition of engine-raised Chat knobs into `live` (120Hz local) vs `reroll`.
    public func activeChatControls(state: ExplorationUiState) throws -> ExplorationPartitionedControls {
        try DotworkDesignerCore.selectExplorationControls(state: state)
    }

    /// Strongly-typed canonical `ExplorationStartRequest` built by Rust `dotwork-designer-core`.
    public func buildStartRequest(
        state: ExplorationUiState,
        optionsJSON: String? = nil
    ) throws -> ExplorationStartRequest? {
        try DotworkDesignerCore.buildExplorationStartRequest(state: state, optionsJSON: optionsJSON)
    }

    private func authorizedRequest(path: String, method: String = "GET", body: Data? = nil) -> URLRequest {
        let url = config.baseURL
            .appendingPathComponent("api/dotwork/sessions")
            .appendingPathComponent(config.sessionId)
            .appendingPathComponent(path)
        var req = URLRequest(url: url)
        req.httpMethod = method
        req.setValue(config.principalId, forHTTPHeaderField: "x-dotwork-principal")
        if let token = config.bearerToken {
            req.setValue("Bearer \(token)", forHTTPHeaderField: "Authorization")
        }
        if let body {
            req.httpBody = body
            req.setValue("application/json", forHTTPHeaderField: "Content-Type")
        }
        return req
    }

    private func sendJSON<T: Decodable>(_ req: URLRequest, as type: T.Type) async throws -> T {
        let (data, resp) = try await urlSession.data(for: req)
        if let http = resp as? HTTPURLResponse, !(200...299).contains(http.statusCode) {
            let msg = String(decoding: data, as: UTF8.self)
            throw DotworkDesignerError.ffi("Exploration HTTP \(http.statusCode): \(msg)")
        }
        return try JSONDecoder().decode(T.self, from: data)
    }

    public func describe() async throws -> ExplorationDescribeResponse {
        var req = authorizedRequest(path: "explorations/describe", method: "GET")
        if !config.outputProfiles.isEmpty,
           var comps = URLComponents(url: req.url!, resolvingAgainstBaseURL: false) {
            comps.queryItems = [
                URLQueryItem(name: "outputProfiles", value: config.outputProfiles.joined(separator: ","))
            ]
            req.url = comps.url
        }
        return try await sendJSON(req, as: ExplorationDescribeResponse.self)
    }

    public func start(_ startRequest: ExplorationStartRequest) async throws -> ExplorationStartAck {
        let body = try JSONEncoder().encode(startRequest)
        let req = authorizedRequest(path: "explorations/start", method: "POST", body: body)
        return try await sendJSON(req, as: ExplorationStartAck.self)
    }

    public func retry(explorationId: String, runId: String, slot: Int) async throws -> ExplorationStartAck {
        struct RetryBody: Encodable {
            let runId: String
            let slot: Int
        }
        let body = try JSONEncoder().encode(RetryBody(runId: runId, slot: slot))
        let req = authorizedRequest(path: "explorations/\(explorationId)/retry", method: "POST", body: body)
        return try await sendJSON(req, as: ExplorationStartAck.self)
    }

    public func cancel(explorationId: String, runId: String? = nil, slot: Int? = nil) async throws -> Bool {
        struct CancelBody: Encodable {
            let runId: String?
            let slot: Int?
        }
        struct CancelResp: Decodable {
            let cancelled: Bool
        }
        let body = try JSONEncoder().encode(CancelBody(runId: runId, slot: slot))
        let req = authorizedRequest(path: "explorations/\(explorationId)/cancel", method: "POST", body: body)
        return try await sendJSON(req, as: CancelResp.self).cancelled
    }

    public func promote(_ promoteRequest: ExplorationPromoteRequest) async throws -> ExplorationPromoteReceipt {
        let body = try JSONEncoder().encode(promoteRequest)
        let req = authorizedRequest(
            path: "explorations/\(promoteRequest.explorationId)/promote",
            method: "POST",
            body: body
        )
        return try await sendJSON(req, as: ExplorationPromoteReceipt.self)
    }

    public func fetchArtifact(digest: String) async throws -> Data {
        try await cache.fetchOrCached(digest: digest) { [self] in
            let req = self.authorizedRequest(path: "explorations/artifacts/\(digest)", method: "GET")
            let (data, resp) = try await self.urlSession.data(for: req)
            if let http = resp as? HTTPURLResponse, !(200...299).contains(http.statusCode) {
                throw DotworkDesignerError.ffi("Artifact fetch HTTP \(http.statusCode) for \(digest)")
            }
            return data
        }
    }

    public func warmPlayableArtifact(digest: String) async {
        await cache.prefetch(digest: digest) { [self] in
            try await self.fetchArtifact(digest: digest)
        }
    }
}
