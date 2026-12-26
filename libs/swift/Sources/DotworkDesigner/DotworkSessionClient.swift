import Foundation

/// A `.pc` file entry declared in the active Dotwork project (`GET /api/dotwork/sessions/<id>/pc`).
public struct PcFileEntry: Codable, Equatable, Sendable, Identifiable {
    public var id: String
    public var label: String
    public var path: String
    public var target: String
    public var active: Bool

    public init(id: String, label: String, path: String, target: String = "html", active: Bool = false) {
        self.id = id
        self.label = label
        self.path = path
        self.target = target
        self.active = active
    }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        self.path = try c.decode(String.self, forKey: .path)
        self.id = try c.decodeIfPresent(String.self, forKey: .id) ?? path
        self.label = try c.decodeIfPresent(String.self, forKey: .label) ?? path
        self.target = try c.decodeIfPresent(String.self, forKey: .target) ?? "html"
        self.active = try c.decodeIfPresent(Bool.self, forKey: .active) ?? false
    }
}

/// Strongly-typed Paperclip layer node snapshot projected from `dotwork-server`'s live `pc-tree` endpoint.
public struct PcLayerNodeSnapshot: Codable, Equatable, Sendable, Identifiable {
    public var id: String { virtId }
    public var virtId: String
    public var sourceId: String?
    public var sourceFile: String?
    public var label: String
    public var kind: String
    public var tag: String?
    public var textContent: String?
    public var styles: [String: String]
    public var children: [PcLayerNodeSnapshot]

    private enum CodingKeys: String, CodingKey {
        case virtId, sourceId, sourceFile, label, kind, tag, tagType, textContent, styles, children
    }

    public init(
        virtId: String,
        sourceId: String? = nil,
        sourceFile: String? = nil,
        label: String,
        kind: String = "element",
        tag: String? = nil,
        textContent: String? = nil,
        styles: [String: String] = [:],
        children: [PcLayerNodeSnapshot] = []
    ) {
        self.virtId = virtId
        self.sourceId = sourceId
        self.sourceFile = sourceFile
        self.label = label
        self.kind = kind
        self.tag = tag
        self.textContent = textContent
        self.styles = styles
        self.children = children
    }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        self.virtId = try c.decode(String.self, forKey: .virtId)
        self.sourceId = try c.decodeIfPresent(String.self, forKey: .sourceId)
        self.sourceFile = try c.decodeIfPresent(String.self, forKey: .sourceFile)
        self.label = try c.decodeIfPresent(String.self, forKey: .label) ?? virtId
        self.kind = try c.decodeIfPresent(String.self, forKey: .kind) ?? "element"
        self.tag = try c.decodeIfPresent(String.self, forKey: .tag)
            ?? (try c.decodeIfPresent(String.self, forKey: .tagType))
        self.textContent = try c.decodeIfPresent(String.self, forKey: .textContent)
        self.styles = try c.decodeIfPresent([String: String].self, forKey: .styles) ?? [:]
        self.children = try c.decodeIfPresent([PcLayerNodeSnapshot].self, forKey: .children) ?? []
    }

    public func encode(to encoder: Encoder) throws {
        var c = encoder.container(keyedBy: CodingKeys.self)
        try c.encode(virtId, forKey: .virtId)
        try c.encodeIfPresent(sourceId, forKey: .sourceId)
        try c.encodeIfPresent(sourceFile, forKey: .sourceFile)
        try c.encode(label, forKey: .label)
        try c.encode(kind, forKey: .kind)
        try c.encodeIfPresent(tag, forKey: .tag)
        try c.encodeIfPresent(textContent, forKey: .textContent)
        try c.encode(styles, forKey: .styles)
        try c.encode(children, forKey: .children)
    }
}

public struct PcLayerTreeSnapshot: Codable, Equatable, Sendable {
    public var entry: String
    public var target: String
    public var version: UInt64
    public var nodes: [PcLayerNodeSnapshot]

    private enum CodingKeys: String, CodingKey {
        case entry, target, version, revision, nodes
    }

    public init(
        entry: String,
        target: String = "swiftui",
        version: UInt64 = 1,
        nodes: [PcLayerNodeSnapshot] = []
    ) {
        self.entry = entry
        self.target = target
        self.version = version
        self.nodes = nodes
    }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        self.entry = try c.decodeIfPresent(String.self, forKey: .entry) ?? ""
        self.target = try c.decodeIfPresent(String.self, forKey: .target) ?? "html"
        self.version = try c.decodeIfPresent(UInt64.self, forKey: .version)
            ?? (try c.decodeIfPresent(UInt64.self, forKey: .revision))
            ?? 1
        self.nodes = try c.decodeIfPresent([PcLayerNodeSnapshot].self, forKey: .nodes) ?? []
    }

    public func encode(to encoder: Encoder) throws {
        var c = encoder.container(keyedBy: CodingKeys.self)
        try c.encode(entry, forKey: .entry)
        try c.encode(target, forKey: .target)
        try c.encode(version, forKey: .version)
        try c.encode(nodes, forKey: .nodes)
    }
}

/// Inspected Paperclip node style & provenance summary (`GET /api/dotwork/sessions/<id>/pc/inspect`).
public struct PcInspectedNodeSnapshot: Equatable, Sendable {
    public var virtId: String
    public var sourceId: String?
    public var sourceFile: String?
    public var name: String
    public var kind: String
    public var isReadOnly: Bool
    public var activeStyles: [String: String]
    public var authoredStyles: [String: String]

    public init(
        virtId: String,
        sourceId: String? = nil,
        sourceFile: String? = nil,
        name: String,
        kind: String = "element",
        isReadOnly: Bool = false,
        activeStyles: [String: String] = [:],
        authoredStyles: [String: String] = [:]
    ) {
        self.virtId = virtId
        self.sourceId = sourceId
        self.sourceFile = sourceFile
        self.name = name
        self.kind = kind
        self.isReadOnly = isReadOnly
        self.activeStyles = activeStyles
        self.authoredStyles = authoredStyles
    }
}

public struct DotworkServerSessionHandle: Equatable, Sendable {
    public let serverBaseURL: URL
    public let sessionId: String
    public let projectPath: String
    public let title: String
    public let target: String
    public let activePcPath: String?
    public let rev: UInt64

    public init(
        serverBaseURL: URL,
        sessionId: String,
        projectPath: String,
        title: String = "Dotwork Project",
        target: String = "html",
        activePcPath: String? = nil,
        rev: UInt64 = 0
    ) {
        self.serverBaseURL = serverBaseURL
        self.sessionId = sessionId
        self.projectPath = projectPath
        self.title = title
        self.target = target
        self.activePcPath = activePcPath
        self.rev = rev
    }

    /// Pure HTML canvas surface URL (`/api/dotwork/sessions/<id>/surface/<pcPath>`) — zero duplicate web sidebars!
    public func surfaceURL(forPcPath pcPath: String? = nil) -> URL? {
        guard let rel = (pcPath ?? activePcPath), !rel.isEmpty else {
            return studioEmbedURL
        }
        let cleanRel = rel.hasPrefix("/") ? String(rel.dropFirst()) : rel
        var url = serverBaseURL
            .appendingPathComponent("api/dotwork/sessions")
            .appendingPathComponent(sessionId)
            .appendingPathComponent("surface")
        for seg in cleanRel.split(separator: "/") {
            url.appendPathComponent(String(seg))
        }
        return url
    }

    public var studioEmbedURL: URL? {
        var comps = URLComponents(url: serverBaseURL.appendingPathComponent("studio/"), resolvingAgainstBaseURL: false)
        comps?.queryItems = [
            URLQueryItem(name: "session", value: sessionId),
            URLQueryItem(name: "layout", value: "slim"),
            URLQueryItem(name: "chat", value: "hidden"),
        ]
        return comps?.url
    }
}

public enum DotworkServerConnectionStatus: Equatable, Sendable {
    case offline
    case connecting(URL)
    case connected(sessionId: String, serverURL: URL, rev: UInt64)
    case failed(String)
}

public enum DotworkSessionClientError: Error, LocalizedError, Sendable {
    case invalidURL(String)
    case httpError(statusCode: Int, message: String)
    case decodeError(String)

    public var errorDescription: String? {
        switch self {
        case .invalidURL(let s): return "Invalid Dotwork server URL: \(s)"
        case .httpError(let code, let msg): return "Dotwork server HTTP \(code): \(msg)"
        case .decodeError(let msg): return "Dotwork session decode error: \(msg)"
        }
    }
}

/// Pure Foundation (`URLSession` + `URLSessionWebSocketTask`) client for `dotwork-server`.
/// Zero `WebKit`, Swift 6 `Sendable`, lives strictly inside `NativeStudioSideEffectEngine`.
public final class DotworkSessionClient: @unchecked Sendable {
    public let serverBaseURL: URL
    private let urlSession: URLSession
    private let lock = NSLock()
    private var activeWebSocketTask: URLSessionWebSocketTask?
    private var receiveTask: Task<Void, Never>?

    public init(serverBaseURL: URL, urlSession: URLSession = .shared) {
        self.serverBaseURL = serverBaseURL
        self.urlSession = urlSession
    }

    deinit {
        disconnect()
    }

    /// Opens or attaches to a live `dotwork-server` session (`POST /api/dotwork/sessions` with `sourcePath`).
    public func openSession(projectPath: String) async throws -> DotworkServerSessionHandle {
        let url = serverBaseURL.appendingPathComponent("api/dotwork/sessions")
        var req = URLRequest(url: url)
        req.httpMethod = "POST"
        req.setValue("application/json", forHTTPHeaderField: "Content-Type")
        req.httpBody = try JSONSerialization.data(withJSONObject: ["sourcePath": projectPath])

        let (data, response) = try await urlSession.data(for: req)
        guard let http = response as? HTTPURLResponse else {
            throw DotworkSessionClientError.httpError(statusCode: -1, message: "Non-HTTP response")
        }
        guard (200..<300).contains(http.statusCode) else {
            let body = String(data: data, encoding: .utf8) ?? ""
            throw DotworkSessionClientError.httpError(statusCode: http.statusCode, message: body)
        }
        guard let json = try JSONSerialization.jsonObject(with: data) as? [String: Any],
              (json["ok"] as? Bool) != false else {
            throw DotworkSessionClientError.decodeError("Invalid session open response")
        }
        let snap = (json["snapshot"] as? [String: Any]) ?? json
        guard let sessionId = (json["sessionId"] as? String) ?? (snap["sessionId"] as? String) ?? (snap["id"] as? String) else {
            throw DotworkSessionClientError.decodeError("Missing session id in server response")
        }
        let rev = (json["rev"] as? NSNumber)?.uint64Value ?? (snap["rev"] as? NSNumber)?.uint64Value ?? 0
        let activePcPath = snap["activePcPath"] as? String
        let target = (snap["engine"] as? String) ?? (snap["targetId"] as? String) ?? "html"
        let title = (snap["title"] as? String) ?? URL(fileURLWithPath: projectPath).deletingPathExtension().lastPathComponent
        return DotworkServerSessionHandle(
            serverBaseURL: serverBaseURL,
            sessionId: sessionId,
            projectPath: projectPath,
            title: title,
            target: target,
            activePcPath: activePcPath,
            rev: rev
        )
    }

    /// Lists all Paperclip `.pc` files in the session (`GET /api/dotwork/sessions/<id>/pc`).
    public func fetchPcFiles(sessionId: String) async throws -> [PcFileEntry] {
        let encodedId = sessionId.addingPercentEncoding(withAllowedCharacters: .urlPathAllowed) ?? sessionId
        let url = serverBaseURL
            .appendingPathComponent("api/dotwork/sessions")
            .appendingPathComponent(encodedId)
            .appendingPathComponent("pc")
        let (data, response) = try await urlSession.data(from: url)
        guard let http = response as? HTTPURLResponse, (200..<300).contains(http.statusCode) else {
            throw DotworkSessionClientError.httpError(statusCode: (response as? HTTPURLResponse)?.statusCode ?? -1, message: "pc list failed")
        }
        struct Listing: Decodable { let entries: [PcFileEntry] }
        return try JSONDecoder().decode(Listing.self, from: data).entries
    }

    /// Fetches the canonical Paperclip LiveView layer tree (`GET /api/dotwork/live/sessions/<id>/pc-tree`).
    public func fetchPcTree(sessionId: String, entry: String? = nil) async throws -> PcLayerTreeSnapshot {
        let encodedId = sessionId.addingPercentEncoding(withAllowedCharacters: .urlPathAllowed) ?? sessionId
        var base = serverBaseURL
            .appendingPathComponent("api/dotwork/live/sessions")
            .appendingPathComponent(encodedId)
            .appendingPathComponent("pc-tree")
        if let entry, !entry.isEmpty, var comps = URLComponents(url: base, resolvingAgainstBaseURL: false) {
            comps.queryItems = [URLQueryItem(name: "entry", value: entry)]
            if let withQuery = comps.url { base = withQuery }
        }
        let (data, response) = try await urlSession.data(from: base)
        guard let http = response as? HTTPURLResponse, (200..<300).contains(http.statusCode) else {
            let body = String(data: data, encoding: .utf8) ?? ""
            throw DotworkSessionClientError.httpError(statusCode: (response as? HTTPURLResponse)?.statusCode ?? -1, message: body)
        }
        if let root = try JSONSerialization.jsonObject(with: data) as? [String: Any],
           let inner = root["value"] ?? root["tree"] {
            let innerData = try JSONSerialization.data(withJSONObject: inner)
            return try JSONDecoder().decode(PcLayerTreeSnapshot.self, from: innerData)
        }
        return try JSONDecoder().decode(PcLayerTreeSnapshot.self, from: data)
    }

    /// Inspects a single Paperclip node (`GET /api/dotwork/sessions/<id>/pc/inspect?entry=...&virtId=...`).
    public func inspectPcNode(sessionId: String, path: String, virtId: String) async throws -> PcInspectedNodeSnapshot {
        let encodedId = sessionId.addingPercentEncoding(withAllowedCharacters: .urlPathAllowed) ?? sessionId
        let base = serverBaseURL
            .appendingPathComponent("api/dotwork/sessions")
            .appendingPathComponent(encodedId)
            .appendingPathComponent("pc/inspect")
        var comps = URLComponents(url: base, resolvingAgainstBaseURL: false)
        comps?.queryItems = [
            URLQueryItem(name: "entry", value: path),
            URLQueryItem(name: "virtId", value: virtId),
        ]
        guard let url = comps?.url else {
            throw DotworkSessionClientError.invalidURL(base.absoluteString)
        }
        let (data, response) = try await urlSession.data(from: url)
        guard let http = response as? HTTPURLResponse, (200..<300).contains(http.statusCode) else {
            let msg = String(data: data, encoding: .utf8) ?? ""
            throw DotworkSessionClientError.httpError(statusCode: (response as? HTTPURLResponse)?.statusCode ?? -1, message: msg)
        }
        guard let root = try JSONSerialization.jsonObject(with: data) as? [String: Any],
              let inspected = root["inspected"] as? [String: Any] else {
            throw DotworkSessionClientError.decodeError("Missing inspected payload")
        }
        let name = (inspected["name"] as? String) ?? virtId
        let kind = (inspected["kind"] as? String) ?? "element"
        let sourceId = inspected["sourceId"] as? String
        let sourceFile = (inspected["sourceFile"] as? String) ?? path
        let isReadOnly = (inspected["isReadOnly"] as? Bool) ?? false

        var activeStyles: [String: String] = [:]
        var authoredStyles: [String: String] = [:]
        if let stacks = inspected["propertyStacks"] as? [String: Any] {
            for (prop, stackObj) in stacks {
                guard let stack = stackObj as? [String: Any],
                      let layers = stack["layers"] as? [[String: Any]] else { continue }
                for layer in layers {
                    let statusKind = (layer["status"] as? [String: Any])?["kind"] as? String
                    let fidelity = layer["fidelity"] as? String
                    if let val = (layer["value"] as? String) ?? (layer["rawExpr"] as? String) {
                        if statusKind == "active" {
                            activeStyles[prop] = val
                        }
                        if fidelity == "authored" {
                            authoredStyles[prop] = val
                        }
                    }
                }
            }
        }
        return PcInspectedNodeSnapshot(
            virtId: virtId,
            sourceId: sourceId,
            sourceFile: sourceFile,
            name: name,
            kind: kind,
            isReadOnly: isReadOnly,
            activeStyles: activeStyles,
            authoredStyles: authoredStyles
        )
    }

    /// Dispatches a canonical workspace command (`POST /api/dotwork/sessions/<id>/command`), e.g. `pc.mutate`, `undo`, `redo`.
    @discardableResult
    public func dispatchCommand(
        sessionId: String,
        command: String,
        paramsJSON: Data = Data("{}".utf8),
        expectedRev: UInt64? = nil
    ) async throws -> UInt64 {
        let encodedId = sessionId.addingPercentEncoding(withAllowedCharacters: .urlPathAllowed) ?? sessionId
        let url = serverBaseURL
            .appendingPathComponent("api/dotwork/sessions")
            .appendingPathComponent(encodedId)
            .appendingPathComponent("command")
        var req = URLRequest(url: url)
        req.httpMethod = "POST"
        req.setValue("application/json", forHTTPHeaderField: "Content-Type")

        let paramsObj = (try? JSONSerialization.jsonObject(with: paramsJSON)) ?? [String: Any]()
        var body: [String: Any] = [
            "command": command,
            "params": paramsObj,
            "origin": "designer",
        ]
        if let expectedRev {
            body["expectedRev"] = expectedRev
        }
        req.httpBody = try JSONSerialization.data(withJSONObject: body)

        let (data, response) = try await urlSession.data(for: req)
        guard let http = response as? HTTPURLResponse else {
            throw DotworkSessionClientError.httpError(statusCode: -1, message: "Non-HTTP response")
        }
        guard (200..<300).contains(http.statusCode) else {
            let msg = String(data: data, encoding: .utf8) ?? ""
            throw DotworkSessionClientError.httpError(statusCode: http.statusCode, message: msg)
        }
        if let json = try? JSONSerialization.jsonObject(with: data) as? [String: Any],
           let snap = json["snapshot"] as? [String: Any],
           let rev = (snap["rev"] as? NSNumber)?.uint64Value {
            return rev
        }
        return expectedRev ?? 0
    }

    /// Mutates a CSS style property on a Paperclip node via `pc.mutate`.
    @discardableResult
    public func mutatePcStyle(
        sessionId: String,
        path: String,
        elementId: String,
        property: String,
        value: String
    ) async throws -> UInt64 {
        let payload: [String: Any] = [
            "path": path,
            "ops": [
                [
                    "op": "setStyle",
                    "elementId": elementId,
                    "property": property,
                    "value": value,
                ]
            ],
        ]
        let paramsData = try JSONSerialization.data(withJSONObject: payload)
        return try await dispatchCommand(sessionId: sessionId, command: "pc.mutate", paramsJSON: paramsData)
    }

    /// Subscribes to live server invalidation events over `/api/dotwork/workspaces/<id>/channel`.
    public func connectWebSocket(
        sessionId: String,
        onEventType: @escaping @Sendable (String) -> Void
    ) {
        disconnect()
        var comps = URLComponents(url: serverBaseURL, resolvingAgainstBaseURL: false)
        comps?.scheme = (serverBaseURL.scheme?.lowercased() == "https") ? "wss" : "ws"
        let encodedId = sessionId.addingPercentEncoding(withAllowedCharacters: .urlPathAllowed) ?? sessionId
        comps?.path = "/api/dotwork/workspaces/\(encodedId)/channel"
        guard let wsURL = comps?.url else { return }

        let task = urlSession.webSocketTask(with: wsURL)
        lock.withLock {
            activeWebSocketTask = task
        }
        task.resume()

        let reader = Task { [weak self] in
            let hello: [String: Any] = [
                "type": "hello",
                "workspaceId": sessionId,
                "profile": ["name": "Native Studio", "kind": "human"],
                "topics": ["docs", "threads"],
            ]
            if let helloData = try? JSONSerialization.data(withJSONObject: hello),
               let helloText = String(data: helloData, encoding: .utf8) {
                try? await task.send(.string(helloText))
            }
            while !Task.isCancelled {
                do {
                    let message = try await task.receive()
                    let text: String?
                    switch message {
                    case .string(let s): text = s
                    case .data(let d): text = String(data: d, encoding: .utf8)
                    @unknown default: text = nil
                    }
                    if let text,
                       let obj = try? JSONSerialization.jsonObject(with: Data(text.utf8)) as? [String: Any],
                       let evType = (obj["eventType"] as? String)
                           ?? (obj["type"] as? String)
                           ?? (obj["event"] as? String) {
                        onEventType(evType)
                    }
                } catch {
                    break
                }
            }
            _ = self
        }
        lock.withLock {
            receiveTask = reader
        }
    }

    public func disconnect() {
        let (ws, reader) = lock.withLock { () -> (URLSessionWebSocketTask?, Task<Void, Never>?) in
            let w = activeWebSocketTask
            let r = receiveTask
            activeWebSocketTask = nil
            receiveTask = nil
            return (w, r)
        }
        reader?.cancel()
        ws?.cancel(with: .normalClosure, reason: nil)
    }
}
