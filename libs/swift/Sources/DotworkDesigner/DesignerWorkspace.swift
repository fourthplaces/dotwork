import Foundation

// Typed Swift wire bindings for the portable Rust workspace shell state machine
// (`libs/rust/dotwork-designer-core/src/workspace.rs`, Seam 2), driven through
// `DotworkDesignerCore.transitionWorkspace(current:event:)`.
//
// Wire contract (must match serde exactly):
// - State/struct keys are camelCase; every `Option` encodes as an explicit JSON `null`
//   (Rust never skips `None`), and decoding tolerates missing keys like `#[serde(default)]`.
// - Events are internally tagged by `"type"`, effects by `"kind"` (camelCase variant names).
// - These are wire types only; they are intentionally separate from host/UI models such as
//   `PcInspectedNodeSnapshot`, `PcFileEntry` (carries `id`/`active`) and `LeftSidebarTab`
//   (raw values `"Layers"`/`"Files"`), which are not wire-compatible. `StageSurfaceKind` is reused
//   because its raw values (`html`, `dotwork/brushwork`, `swiftui`) are the Rust wire values.

// MARK: - Constants

public enum DesignerWorkspaceConstants {
    /// Lower stage zoom bound (Rust `MIN_STAGE_ZOOM`).
    public static let minStageZoom: Double = 0.05
    /// Upper stage zoom bound (Rust `MAX_STAGE_ZOOM`).
    public static let maxStageZoom: Double = 256.0
    /// Initial stage zoom (Rust `DEFAULT_STAGE_ZOOM`).
    public static let defaultStageZoom: Double = 0.65

    public static let cmdToolSelect = "tool.select"
    public static let cmdToolHand = "tool.hand"
    public static let cmdToolBox = "tool.box"
    public static let cmdToolText = "tool.text"
    public static let cmdToolHandTemporary = "tool.hand_temporary"
    public static let cmdZoomIn = "view.zoom_in"
    public static let cmdZoomOut = "view.zoom_out"
    public static let cmdZoomReset = "view.zoom_reset"
}

// MARK: - Scalars & enums

public enum DesignerWorkspaceLeftTab: String, Codable, Equatable, Sendable, CaseIterable {
    case layers
    case files
}

public enum DesignerWorkspaceTool: String, Codable, Equatable, Sendable, CaseIterable {
    case select
    case hand
    case box
    case text
}

public enum DesignerWorkspaceZoomDirection: String, Codable, Equatable, Sendable, CaseIterable {
    case `in`
    case out
}

public enum DesignerWorkspaceServerCommand: String, Codable, Equatable, Sendable, CaseIterable {
    case undo
    case redo
}

/// Raw `dotwork-server` channel event type; unknown strings round-trip through `.other`.
public enum DesignerWorkspaceInvalidationReason: Codable, Equatable, Sendable, Hashable {
    case pcUpdated
    case reconcileCommitted
    case reconcileReverted
    case undo
    case redo
    case commandApplied
    case other(String)

    public init(rawValue raw: String) {
        switch raw {
        case "pc_updated": self = .pcUpdated
        case "reconcile_committed": self = .reconcileCommitted
        case "reconcile_reverted": self = .reconcileReverted
        case "undo": self = .undo
        case "redo": self = .redo
        case "command_applied": self = .commandApplied
        default: self = .other(raw)
        }
    }

    public var rawValue: String {
        switch self {
        case .pcUpdated: return "pc_updated"
        case .reconcileCommitted: return "reconcile_committed"
        case .reconcileReverted: return "reconcile_reverted"
        case .undo: return "undo"
        case .redo: return "redo"
        case .commandApplied: return "command_applied"
        case .other(let raw): return raw
        }
    }

    /// Mirrors Rust `invalidates_document()`.
    public var invalidatesDocument: Bool {
        if case .other = self { return false }
        return true
    }

    public init(from decoder: Decoder) throws {
        self.init(rawValue: try decoder.singleValueContainer().decode(String.self))
    }

    public func encode(to encoder: Encoder) throws {
        var c = encoder.singleValueContainer()
        try c.encode(rawValue)
    }
}

/// Rust `gesture::Point2D` (`{x, y}`; both required on the wire).
public struct DesignerWorkspacePoint: Codable, Equatable, Sendable {
    public var x: Double
    public var y: Double

    public init(x: Double = 0, y: Double = 0) {
        self.x = x
        self.y = y
    }

    public static let zero = DesignerWorkspacePoint()
}

/// Rust `StageSize` (fields default to 0).
public struct DesignerWorkspaceSize: Codable, Equatable, Sendable {
    public var width: Double
    public var height: Double

    public init(width: Double = 0, height: Double = 0) {
        self.width = width
        self.height = height
    }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        width = try c.decodeIfPresent(Double.self, forKey: .width) ?? 0
        height = try c.decodeIfPresent(Double.self, forKey: .height) ?? 0
    }

    private enum CodingKeys: String, CodingKey { case width, height }
}

/// Rust `StageRect` (world-space content bounds; fields default to 0).
public struct DesignerWorkspaceRect: Codable, Equatable, Sendable {
    public var x: Double
    public var y: Double
    public var width: Double
    public var height: Double

    public init(x: Double = 0, y: Double = 0, width: Double = 0, height: Double = 0) {
        self.x = x
        self.y = y
        self.width = width
        self.height = height
    }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        x = try c.decodeIfPresent(Double.self, forKey: .x) ?? 0
        y = try c.decodeIfPresent(Double.self, forKey: .y) ?? 0
        width = try c.decodeIfPresent(Double.self, forKey: .width) ?? 0
        height = try c.decodeIfPresent(Double.self, forKey: .height) ?? 0
    }

    private enum CodingKeys: String, CodingKey { case x, y, width, height }
}

/// Rust `commands::KeyEventInput` (all fields default).
public struct DesignerKeyEventInput: Codable, Equatable, Sendable {
    public var key: String
    public var code: String
    public var metaKey: Bool
    public var ctrlKey: Bool
    public var altKey: Bool
    public var shiftKey: Bool
    public var `repeat`: Bool
    public var isTyping: Bool

    public init(
        key: String = "",
        code: String = "",
        metaKey: Bool = false,
        ctrlKey: Bool = false,
        altKey: Bool = false,
        shiftKey: Bool = false,
        repeat: Bool = false,
        isTyping: Bool = false
    ) {
        self.key = key
        self.code = code
        self.metaKey = metaKey
        self.ctrlKey = ctrlKey
        self.altKey = altKey
        self.shiftKey = shiftKey
        self.repeat = `repeat`
        self.isTyping = isTyping
    }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        key = try c.decodeIfPresent(String.self, forKey: .key) ?? ""
        code = try c.decodeIfPresent(String.self, forKey: .code) ?? ""
        metaKey = try c.decodeIfPresent(Bool.self, forKey: .metaKey) ?? false
        ctrlKey = try c.decodeIfPresent(Bool.self, forKey: .ctrlKey) ?? false
        altKey = try c.decodeIfPresent(Bool.self, forKey: .altKey) ?? false
        shiftKey = try c.decodeIfPresent(Bool.self, forKey: .shiftKey) ?? false
        self.repeat = try c.decodeIfPresent(Bool.self, forKey: .repeat) ?? false
        isTyping = try c.decodeIfPresent(Bool.self, forKey: .isTyping) ?? false
    }

    private enum CodingKeys: String, CodingKey {
        case key, code, metaKey, ctrlKey, altKey, shiftKey, `repeat`, isTyping
    }
}

// MARK: - Structs

/// Rust `PcFileEntry` (`label` defaults to `""`, `target` to `"html"`).
public struct DesignerWorkspacePcFile: Codable, Equatable, Sendable {
    public var path: String
    public var label: String
    public var target: String

    public init(path: String, label: String = "", target: String = "html") {
        self.path = path
        self.label = label
        self.target = target
    }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        path = try c.decode(String.self, forKey: .path)
        label = try c.decodeIfPresent(String.self, forKey: .label) ?? ""
        target = try c.decodeIfPresent(String.self, forKey: .target) ?? "html"
    }

    private enum CodingKeys: String, CodingKey { case path, label, target }
}

/// Rust `PcInspectedNode` wire type (separate from the host `PcInspectedNodeSnapshot`).
public struct DesignerWorkspaceInspectedNode: Codable, Equatable, Sendable {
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
        name: String = "",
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

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        virtId = try c.decode(String.self, forKey: .virtId)
        sourceId = try c.decodeIfPresent(String.self, forKey: .sourceId)
        sourceFile = try c.decodeIfPresent(String.self, forKey: .sourceFile)
        name = try c.decodeIfPresent(String.self, forKey: .name) ?? ""
        kind = try c.decodeIfPresent(String.self, forKey: .kind) ?? "element"
        isReadOnly = try c.decodeIfPresent(Bool.self, forKey: .isReadOnly) ?? false
        activeStyles = try c.decodeIfPresent([String: String].self, forKey: .activeStyles) ?? [:]
        authoredStyles = try c.decodeIfPresent([String: String].self, forKey: .authoredStyles) ?? [:]
    }

    public func encode(to encoder: Encoder) throws {
        var c = encoder.container(keyedBy: CodingKeys.self)
        try c.encode(virtId, forKey: .virtId)
        try c.encode(sourceId, forKey: .sourceId)
        try c.encode(sourceFile, forKey: .sourceFile)
        try c.encode(name, forKey: .name)
        try c.encode(kind, forKey: .kind)
        try c.encode(isReadOnly, forKey: .isReadOnly)
        try c.encode(activeStyles, forKey: .activeStyles)
        try c.encode(authoredStyles, forKey: .authoredStyles)
    }

    private enum CodingKeys: String, CodingKey {
        case virtId, sourceId, sourceFile, name, kind, isReadOnly, activeStyles, authoredStyles
    }

    /// Bridges from the host Inspector model.
    public init(_ snapshot: PcInspectedNodeSnapshot) {
        self.init(
            virtId: snapshot.virtId,
            sourceId: snapshot.sourceId,
            sourceFile: snapshot.sourceFile,
            name: snapshot.name,
            kind: snapshot.kind,
            isReadOnly: snapshot.isReadOnly,
            activeStyles: snapshot.activeStyles,
            authoredStyles: snapshot.authoredStyles
        )
    }

    /// Bridges to the host Inspector model.
    public var snapshot: PcInspectedNodeSnapshot {
        PcInspectedNodeSnapshot(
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
}

/// Rust `PendingStyleEdit` (optimistic edit + rollback snapshot).
public struct DesignerWorkspacePendingStyleEdit: Codable, Equatable, Sendable {
    public var requestId: UInt64
    public var virtId: String
    public var property: String
    public var value: String
    public var previousActive: String?
    public var previousAuthored: String?

    public init(
        requestId: UInt64,
        virtId: String,
        property: String,
        value: String,
        previousActive: String? = nil,
        previousAuthored: String? = nil
    ) {
        self.requestId = requestId
        self.virtId = virtId
        self.property = property
        self.value = value
        self.previousActive = previousActive
        self.previousAuthored = previousAuthored
    }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        requestId = try c.decode(UInt64.self, forKey: .requestId)
        virtId = try c.decode(String.self, forKey: .virtId)
        property = try c.decode(String.self, forKey: .property)
        value = try c.decode(String.self, forKey: .value)
        previousActive = try c.decodeIfPresent(String.self, forKey: .previousActive)
        previousAuthored = try c.decodeIfPresent(String.self, forKey: .previousAuthored)
    }

    public func encode(to encoder: Encoder) throws {
        var c = encoder.container(keyedBy: CodingKeys.self)
        try c.encode(requestId, forKey: .requestId)
        try c.encode(virtId, forKey: .virtId)
        try c.encode(property, forKey: .property)
        try c.encode(value, forKey: .value)
        try c.encode(previousActive, forKey: .previousActive)
        try c.encode(previousAuthored, forKey: .previousAuthored)
    }

    private enum CodingKeys: String, CodingKey {
        case requestId, virtId, property, value, previousActive, previousAuthored
    }
}

/// Rust `WorkspaceInflight`: latest outstanding request id per refresh channel.
public struct DesignerWorkspaceInflight: Codable, Equatable, Sendable {
    public var files: UInt64?
    public var tree: UInt64?
    public var history: UInt64?
    public var inspect: UInt64?

    public init(files: UInt64? = nil, tree: UInt64? = nil, history: UInt64? = nil, inspect: UInt64? = nil) {
        self.files = files
        self.tree = tree
        self.history = history
        self.inspect = inspect
    }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        files = try c.decodeIfPresent(UInt64.self, forKey: .files)
        tree = try c.decodeIfPresent(UInt64.self, forKey: .tree)
        history = try c.decodeIfPresent(UInt64.self, forKey: .history)
        inspect = try c.decodeIfPresent(UInt64.self, forKey: .inspect)
    }

    public func encode(to encoder: Encoder) throws {
        var c = encoder.container(keyedBy: CodingKeys.self)
        try c.encode(files, forKey: .files)
        try c.encode(tree, forKey: .tree)
        try c.encode(history, forKey: .history)
        try c.encode(inspect, forKey: .inspect)
    }

    private enum CodingKeys: String, CodingKey { case files, tree, history, inspect }
}

// MARK: - State

/// Rust `WorkspaceState`. `DesignerWorkspaceState()` equals Rust `WorkspaceState::default()`, and
/// decoding tolerates any missing key (so `{}` decodes to the default), mirroring `#[serde(default)]`.
public struct DesignerWorkspaceState: Codable, Equatable, Sendable {
    public var sessionId: String?
    public var serverRev: UInt64
    public var activePcPath: String?
    public var activeSurfaceKind: StageSurfaceKind
    public var pcFiles: [DesignerWorkspacePcFile]
    public var surfaceRevision: UInt64
    public var stageZoom: Double
    public var stagePan: DesignerWorkspacePoint
    public var stageViewport: DesignerWorkspaceSize
    public var leftTab: DesignerWorkspaceLeftTab
    public var leftPanelOpen: Bool
    public var rightPanelOpen: Bool
    public var activeTool: DesignerWorkspaceTool
    public var toolOverride: DesignerWorkspaceTool?
    public var activeHolds: [String]
    public var inspectTarget: String?
    public var inspectedNode: DesignerWorkspaceInspectedNode?
    public var pendingStyleEdits: [DesignerWorkspacePendingStyleEdit]
    public var canUndo: Bool
    public var canRedo: Bool
    public var nextRequestId: UInt64
    public var inflight: DesignerWorkspaceInflight

    public init(
        sessionId: String? = nil,
        serverRev: UInt64 = 0,
        activePcPath: String? = nil,
        activeSurfaceKind: StageSurfaceKind = .brushworkMetal,
        pcFiles: [DesignerWorkspacePcFile] = [],
        surfaceRevision: UInt64 = 0,
        stageZoom: Double = DesignerWorkspaceConstants.defaultStageZoom,
        stagePan: DesignerWorkspacePoint = .zero,
        stageViewport: DesignerWorkspaceSize = DesignerWorkspaceSize(),
        leftTab: DesignerWorkspaceLeftTab = .layers,
        leftPanelOpen: Bool = true,
        rightPanelOpen: Bool = true,
        activeTool: DesignerWorkspaceTool = .select,
        toolOverride: DesignerWorkspaceTool? = nil,
        activeHolds: [String] = [],
        inspectTarget: String? = nil,
        inspectedNode: DesignerWorkspaceInspectedNode? = nil,
        pendingStyleEdits: [DesignerWorkspacePendingStyleEdit] = [],
        canUndo: Bool = false,
        canRedo: Bool = false,
        nextRequestId: UInt64 = 0,
        inflight: DesignerWorkspaceInflight = DesignerWorkspaceInflight()
    ) {
        self.sessionId = sessionId
        self.serverRev = serverRev
        self.activePcPath = activePcPath
        self.activeSurfaceKind = activeSurfaceKind
        self.pcFiles = pcFiles
        self.surfaceRevision = surfaceRevision
        self.stageZoom = stageZoom
        self.stagePan = stagePan
        self.stageViewport = stageViewport
        self.leftTab = leftTab
        self.leftPanelOpen = leftPanelOpen
        self.rightPanelOpen = rightPanelOpen
        self.activeTool = activeTool
        self.toolOverride = toolOverride
        self.activeHolds = activeHolds
        self.inspectTarget = inspectTarget
        self.inspectedNode = inspectedNode
        self.pendingStyleEdits = pendingStyleEdits
        self.canUndo = canUndo
        self.canRedo = canRedo
        self.nextRequestId = nextRequestId
        self.inflight = inflight
    }

    /// Tool the canvas should currently behave as (`toolOverride ?? activeTool`).
    public var effectiveTool: DesignerWorkspaceTool { toolOverride ?? activeTool }

    public init(from decoder: Decoder) throws {
        let d = DesignerWorkspaceState()
        let c = try decoder.container(keyedBy: CodingKeys.self)
        sessionId = try c.decodeIfPresent(String.self, forKey: .sessionId)
        serverRev = try c.decodeIfPresent(UInt64.self, forKey: .serverRev) ?? d.serverRev
        activePcPath = try c.decodeIfPresent(String.self, forKey: .activePcPath)
        activeSurfaceKind = try c.decodeIfPresent(StageSurfaceKind.self, forKey: .activeSurfaceKind) ?? d.activeSurfaceKind
        pcFiles = try c.decodeIfPresent([DesignerWorkspacePcFile].self, forKey: .pcFiles) ?? d.pcFiles
        surfaceRevision = try c.decodeIfPresent(UInt64.self, forKey: .surfaceRevision) ?? d.surfaceRevision
        stageZoom = try c.decodeIfPresent(Double.self, forKey: .stageZoom) ?? d.stageZoom
        stagePan = try c.decodeIfPresent(DesignerWorkspacePoint.self, forKey: .stagePan) ?? d.stagePan
        stageViewport = try c.decodeIfPresent(DesignerWorkspaceSize.self, forKey: .stageViewport) ?? d.stageViewport
        leftTab = try c.decodeIfPresent(DesignerWorkspaceLeftTab.self, forKey: .leftTab) ?? d.leftTab
        leftPanelOpen = try c.decodeIfPresent(Bool.self, forKey: .leftPanelOpen) ?? d.leftPanelOpen
        rightPanelOpen = try c.decodeIfPresent(Bool.self, forKey: .rightPanelOpen) ?? d.rightPanelOpen
        activeTool = try c.decodeIfPresent(DesignerWorkspaceTool.self, forKey: .activeTool) ?? d.activeTool
        toolOverride = try c.decodeIfPresent(DesignerWorkspaceTool.self, forKey: .toolOverride)
        activeHolds = try c.decodeIfPresent([String].self, forKey: .activeHolds) ?? d.activeHolds
        inspectTarget = try c.decodeIfPresent(String.self, forKey: .inspectTarget)
        inspectedNode = try c.decodeIfPresent(DesignerWorkspaceInspectedNode.self, forKey: .inspectedNode)
        pendingStyleEdits = try c.decodeIfPresent([DesignerWorkspacePendingStyleEdit].self, forKey: .pendingStyleEdits) ?? d.pendingStyleEdits
        canUndo = try c.decodeIfPresent(Bool.self, forKey: .canUndo) ?? d.canUndo
        canRedo = try c.decodeIfPresent(Bool.self, forKey: .canRedo) ?? d.canRedo
        nextRequestId = try c.decodeIfPresent(UInt64.self, forKey: .nextRequestId) ?? d.nextRequestId
        inflight = try c.decodeIfPresent(DesignerWorkspaceInflight.self, forKey: .inflight) ?? d.inflight
    }

    public func encode(to encoder: Encoder) throws {
        var c = encoder.container(keyedBy: CodingKeys.self)
        try c.encode(sessionId, forKey: .sessionId)
        try c.encode(serverRev, forKey: .serverRev)
        try c.encode(activePcPath, forKey: .activePcPath)
        try c.encode(activeSurfaceKind, forKey: .activeSurfaceKind)
        try c.encode(pcFiles, forKey: .pcFiles)
        try c.encode(surfaceRevision, forKey: .surfaceRevision)
        try c.encode(stageZoom, forKey: .stageZoom)
        try c.encode(stagePan, forKey: .stagePan)
        try c.encode(stageViewport, forKey: .stageViewport)
        try c.encode(leftTab, forKey: .leftTab)
        try c.encode(leftPanelOpen, forKey: .leftPanelOpen)
        try c.encode(rightPanelOpen, forKey: .rightPanelOpen)
        try c.encode(activeTool, forKey: .activeTool)
        try c.encode(toolOverride, forKey: .toolOverride)
        try c.encode(activeHolds, forKey: .activeHolds)
        try c.encode(inspectTarget, forKey: .inspectTarget)
        try c.encode(inspectedNode, forKey: .inspectedNode)
        try c.encode(pendingStyleEdits, forKey: .pendingStyleEdits)
        try c.encode(canUndo, forKey: .canUndo)
        try c.encode(canRedo, forKey: .canRedo)
        try c.encode(nextRequestId, forKey: .nextRequestId)
        try c.encode(inflight, forKey: .inflight)
    }

    private enum CodingKeys: String, CodingKey {
        case sessionId, serverRev, activePcPath, activeSurfaceKind, pcFiles, surfaceRevision
        case stageZoom, stagePan, stageViewport, leftTab, leftPanelOpen, rightPanelOpen
        case activeTool, toolOverride, activeHolds, inspectTarget, inspectedNode
        case pendingStyleEdits, canUndo, canRedo, nextRequestId, inflight
    }
}

// MARK: - Events

/// Rust `WorkspaceEvent` (internally tagged by `"type"`).
public enum DesignerWorkspaceEvent: Codable, Equatable, Sendable {
    // UI intents
    case pcFileSelected(path: String)
    case surfaceKindSelected(kind: StageSurfaceKind)
    case leftTabSelected(tab: DesignerWorkspaceLeftTab)
    case leftPanelToggled
    case rightPanelToggled
    case toolSelected(tool: DesignerWorkspaceTool)
    case stageViewportResized(width: Double, height: Double)
    case stageZoomStepped(direction: DesignerWorkspaceZoomDirection, anchor: DesignerWorkspacePoint?)
    case stageZoomReset
    case stageZoomFit(content: DesignerWorkspaceRect)
    case stageViewportCommitted(zoom: Double, pan: DesignerWorkspacePoint)
    case inspectTargetChanged(virtId: String?)
    case pcStyleEdited(property: String, value: String)
    case undoRequested
    case redoRequested
    case keyDown(event: DesignerKeyEventInput)
    case keyUp(event: DesignerKeyEventInput)
    case windowBlurred
    // Host / server facts
    case sessionConnected(sessionId: String, rev: UInt64, activePcPath: String?, target: String?)
    case sessionDisconnected
    case pcFilesSynced(requestId: UInt64, files: [DesignerWorkspacePcFile])
    case pcTreeSynced(requestId: UInt64, entry: String, target: String)
    case historySynced(requestId: UInt64, canUndo: Bool, canRedo: Bool)
    case inspectedNodeSynced(requestId: UInt64, node: DesignerWorkspaceInspectedNode?)
    case pcStyleEditCommitted(requestId: UInt64, rev: UInt64?)
    case pcStyleEditFailed(requestId: UInt64, message: String?)
    case serverInvalidated(reason: DesignerWorkspaceInvalidationReason, rev: UInt64?)

    private enum CodingKeys: String, CodingKey {
        case type, path, kind, tab, tool, width, height, direction, anchor, content, zoom, pan
        case virtId, property, value, event, sessionId, rev, activePcPath, target, requestId
        case files, entry, canUndo, canRedo, node, message, reason
    }

    public var type: String {
        switch self {
        case .pcFileSelected: return "pcFileSelected"
        case .surfaceKindSelected: return "surfaceKindSelected"
        case .leftTabSelected: return "leftTabSelected"
        case .leftPanelToggled: return "leftPanelToggled"
        case .rightPanelToggled: return "rightPanelToggled"
        case .toolSelected: return "toolSelected"
        case .stageViewportResized: return "stageViewportResized"
        case .stageZoomStepped: return "stageZoomStepped"
        case .stageZoomReset: return "stageZoomReset"
        case .stageZoomFit: return "stageZoomFit"
        case .stageViewportCommitted: return "stageViewportCommitted"
        case .inspectTargetChanged: return "inspectTargetChanged"
        case .pcStyleEdited: return "pcStyleEdited"
        case .undoRequested: return "undoRequested"
        case .redoRequested: return "redoRequested"
        case .keyDown: return "keyDown"
        case .keyUp: return "keyUp"
        case .windowBlurred: return "windowBlurred"
        case .sessionConnected: return "sessionConnected"
        case .sessionDisconnected: return "sessionDisconnected"
        case .pcFilesSynced: return "pcFilesSynced"
        case .pcTreeSynced: return "pcTreeSynced"
        case .historySynced: return "historySynced"
        case .inspectedNodeSynced: return "inspectedNodeSynced"
        case .pcStyleEditCommitted: return "pcStyleEditCommitted"
        case .pcStyleEditFailed: return "pcStyleEditFailed"
        case .serverInvalidated: return "serverInvalidated"
        }
    }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        let type = try c.decode(String.self, forKey: .type)
        switch type {
        case "pcFileSelected":
            self = .pcFileSelected(path: try c.decode(String.self, forKey: .path))
        case "surfaceKindSelected":
            self = .surfaceKindSelected(kind: try c.decode(StageSurfaceKind.self, forKey: .kind))
        case "leftTabSelected":
            self = .leftTabSelected(tab: try c.decode(DesignerWorkspaceLeftTab.self, forKey: .tab))
        case "leftPanelToggled": self = .leftPanelToggled
        case "rightPanelToggled": self = .rightPanelToggled
        case "toolSelected":
            self = .toolSelected(tool: try c.decode(DesignerWorkspaceTool.self, forKey: .tool))
        case "stageViewportResized":
            self = .stageViewportResized(
                width: try c.decode(Double.self, forKey: .width),
                height: try c.decode(Double.self, forKey: .height)
            )
        case "stageZoomStepped":
            self = .stageZoomStepped(
                direction: try c.decode(DesignerWorkspaceZoomDirection.self, forKey: .direction),
                anchor: try c.decodeIfPresent(DesignerWorkspacePoint.self, forKey: .anchor)
            )
        case "stageZoomReset": self = .stageZoomReset
        case "stageZoomFit":
            self = .stageZoomFit(content: try c.decode(DesignerWorkspaceRect.self, forKey: .content))
        case "stageViewportCommitted":
            self = .stageViewportCommitted(
                zoom: try c.decode(Double.self, forKey: .zoom),
                pan: try c.decode(DesignerWorkspacePoint.self, forKey: .pan)
            )
        case "inspectTargetChanged":
            self = .inspectTargetChanged(virtId: try c.decodeIfPresent(String.self, forKey: .virtId))
        case "pcStyleEdited":
            self = .pcStyleEdited(
                property: try c.decode(String.self, forKey: .property),
                value: try c.decode(String.self, forKey: .value)
            )
        case "undoRequested": self = .undoRequested
        case "redoRequested": self = .redoRequested
        case "keyDown":
            self = .keyDown(event: try c.decode(DesignerKeyEventInput.self, forKey: .event))
        case "keyUp":
            self = .keyUp(event: try c.decode(DesignerKeyEventInput.self, forKey: .event))
        case "windowBlurred": self = .windowBlurred
        case "sessionConnected":
            self = .sessionConnected(
                sessionId: try c.decode(String.self, forKey: .sessionId),
                rev: try c.decodeIfPresent(UInt64.self, forKey: .rev) ?? 0,
                activePcPath: try c.decodeIfPresent(String.self, forKey: .activePcPath),
                target: try c.decodeIfPresent(String.self, forKey: .target)
            )
        case "sessionDisconnected": self = .sessionDisconnected
        case "pcFilesSynced":
            self = .pcFilesSynced(
                requestId: try c.decode(UInt64.self, forKey: .requestId),
                files: try c.decode([DesignerWorkspacePcFile].self, forKey: .files)
            )
        case "pcTreeSynced":
            self = .pcTreeSynced(
                requestId: try c.decode(UInt64.self, forKey: .requestId),
                entry: try c.decodeIfPresent(String.self, forKey: .entry) ?? "",
                target: try c.decodeIfPresent(String.self, forKey: .target) ?? ""
            )
        case "historySynced":
            self = .historySynced(
                requestId: try c.decode(UInt64.self, forKey: .requestId),
                canUndo: try c.decode(Bool.self, forKey: .canUndo),
                canRedo: try c.decode(Bool.self, forKey: .canRedo)
            )
        case "inspectedNodeSynced":
            self = .inspectedNodeSynced(
                requestId: try c.decode(UInt64.self, forKey: .requestId),
                node: try c.decodeIfPresent(DesignerWorkspaceInspectedNode.self, forKey: .node)
            )
        case "pcStyleEditCommitted":
            self = .pcStyleEditCommitted(
                requestId: try c.decode(UInt64.self, forKey: .requestId),
                rev: try c.decodeIfPresent(UInt64.self, forKey: .rev)
            )
        case "pcStyleEditFailed":
            self = .pcStyleEditFailed(
                requestId: try c.decode(UInt64.self, forKey: .requestId),
                message: try c.decodeIfPresent(String.self, forKey: .message)
            )
        case "serverInvalidated":
            self = .serverInvalidated(
                reason: try c.decode(DesignerWorkspaceInvalidationReason.self, forKey: .reason),
                rev: try c.decodeIfPresent(UInt64.self, forKey: .rev)
            )
        default:
            throw DecodingError.dataCorruptedError(
                forKey: .type, in: c, debugDescription: "Unknown DesignerWorkspaceEvent type '\(type)'"
            )
        }
    }

    public func encode(to encoder: Encoder) throws {
        var c = encoder.container(keyedBy: CodingKeys.self)
        try c.encode(type, forKey: .type)
        switch self {
        case .pcFileSelected(let path):
            try c.encode(path, forKey: .path)
        case .surfaceKindSelected(let kind):
            try c.encode(kind, forKey: .kind)
        case .leftTabSelected(let tab):
            try c.encode(tab, forKey: .tab)
        case .toolSelected(let tool):
            try c.encode(tool, forKey: .tool)
        case .stageViewportResized(let width, let height):
            try c.encode(width, forKey: .width)
            try c.encode(height, forKey: .height)
        case .stageZoomStepped(let direction, let anchor):
            try c.encode(direction, forKey: .direction)
            try c.encode(anchor, forKey: .anchor)
        case .stageZoomFit(let content):
            try c.encode(content, forKey: .content)
        case .stageViewportCommitted(let zoom, let pan):
            try c.encode(zoom, forKey: .zoom)
            try c.encode(pan, forKey: .pan)
        case .inspectTargetChanged(let virtId):
            try c.encode(virtId, forKey: .virtId)
        case .pcStyleEdited(let property, let value):
            try c.encode(property, forKey: .property)
            try c.encode(value, forKey: .value)
        case .keyDown(let event), .keyUp(let event):
            try c.encode(event, forKey: .event)
        case .sessionConnected(let sessionId, let rev, let activePcPath, let target):
            try c.encode(sessionId, forKey: .sessionId)
            try c.encode(rev, forKey: .rev)
            try c.encode(activePcPath, forKey: .activePcPath)
            try c.encode(target, forKey: .target)
        case .pcFilesSynced(let requestId, let files):
            try c.encode(requestId, forKey: .requestId)
            try c.encode(files, forKey: .files)
        case .pcTreeSynced(let requestId, let entry, let target):
            try c.encode(requestId, forKey: .requestId)
            try c.encode(entry, forKey: .entry)
            try c.encode(target, forKey: .target)
        case .historySynced(let requestId, let canUndo, let canRedo):
            try c.encode(requestId, forKey: .requestId)
            try c.encode(canUndo, forKey: .canUndo)
            try c.encode(canRedo, forKey: .canRedo)
        case .inspectedNodeSynced(let requestId, let node):
            try c.encode(requestId, forKey: .requestId)
            try c.encode(node, forKey: .node)
        case .pcStyleEditCommitted(let requestId, let rev):
            try c.encode(requestId, forKey: .requestId)
            try c.encode(rev, forKey: .rev)
        case .pcStyleEditFailed(let requestId, let message):
            try c.encode(requestId, forKey: .requestId)
            try c.encode(message, forKey: .message)
        case .serverInvalidated(let reason, let rev):
            try c.encode(reason, forKey: .reason)
            try c.encode(rev, forKey: .rev)
        case .leftPanelToggled, .rightPanelToggled, .stageZoomReset, .undoRequested,
             .redoRequested, .windowBlurred, .sessionDisconnected:
            break
        }
    }
}

// MARK: - Effects

/// Rust `WorkspaceEffect` (internally tagged by `"kind"`), executed by the host side-effect engine.
public enum DesignerWorkspaceEffect: Codable, Equatable, Sendable {
    case refreshPcFiles(requestId: UInt64, sessionId: String)
    case refreshPcTree(requestId: UInt64, sessionId: String, entry: String?)
    case refreshHistory(requestId: UInt64, sessionId: String)
    case inspectPcNode(requestId: UInt64, sessionId: String, path: String, virtId: String)
    /// Apply the host-held tree payload received for `requestId` (it passed the fences).
    case applyPcTree(requestId: UInt64)
    case mutatePcStyle(
        requestId: UInt64, sessionId: String, path: String, elementId: String,
        property: String, value: String
    )
    case styleEditReverted(requestId: UInt64, virtId: String, property: String, message: String?)
    case dispatchServerCommand(sessionId: String, command: DesignerWorkspaceServerCommand)

    private enum CodingKeys: String, CodingKey {
        case kind, requestId, sessionId, entry, path, virtId, elementId, property, value, message, command
    }

    public var kind: String {
        switch self {
        case .refreshPcFiles: return "refreshPcFiles"
        case .refreshPcTree: return "refreshPcTree"
        case .refreshHistory: return "refreshHistory"
        case .inspectPcNode: return "inspectPcNode"
        case .applyPcTree: return "applyPcTree"
        case .mutatePcStyle: return "mutatePcStyle"
        case .styleEditReverted: return "styleEditReverted"
        case .dispatchServerCommand: return "dispatchServerCommand"
        }
    }

    /// Fence id the host must echo back in the resulting fact event (`nil` for server commands).
    public var requestId: UInt64? {
        switch self {
        case .refreshPcFiles(let id, _), .refreshPcTree(let id, _, _), .refreshHistory(let id, _),
             .inspectPcNode(let id, _, _, _), .applyPcTree(let id),
             .mutatePcStyle(let id, _, _, _, _, _), .styleEditReverted(let id, _, _, _):
            return id
        case .dispatchServerCommand:
            return nil
        }
    }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        let kind = try c.decode(String.self, forKey: .kind)
        switch kind {
        case "refreshPcFiles":
            self = .refreshPcFiles(
                requestId: try c.decode(UInt64.self, forKey: .requestId),
                sessionId: try c.decode(String.self, forKey: .sessionId)
            )
        case "refreshPcTree":
            self = .refreshPcTree(
                requestId: try c.decode(UInt64.self, forKey: .requestId),
                sessionId: try c.decode(String.self, forKey: .sessionId),
                entry: try c.decodeIfPresent(String.self, forKey: .entry)
            )
        case "refreshHistory":
            self = .refreshHistory(
                requestId: try c.decode(UInt64.self, forKey: .requestId),
                sessionId: try c.decode(String.self, forKey: .sessionId)
            )
        case "inspectPcNode":
            self = .inspectPcNode(
                requestId: try c.decode(UInt64.self, forKey: .requestId),
                sessionId: try c.decode(String.self, forKey: .sessionId),
                path: try c.decode(String.self, forKey: .path),
                virtId: try c.decode(String.self, forKey: .virtId)
            )
        case "applyPcTree":
            self = .applyPcTree(requestId: try c.decode(UInt64.self, forKey: .requestId))
        case "mutatePcStyle":
            self = .mutatePcStyle(
                requestId: try c.decode(UInt64.self, forKey: .requestId),
                sessionId: try c.decode(String.self, forKey: .sessionId),
                path: try c.decode(String.self, forKey: .path),
                elementId: try c.decode(String.self, forKey: .elementId),
                property: try c.decode(String.self, forKey: .property),
                value: try c.decode(String.self, forKey: .value)
            )
        case "styleEditReverted":
            self = .styleEditReverted(
                requestId: try c.decode(UInt64.self, forKey: .requestId),
                virtId: try c.decode(String.self, forKey: .virtId),
                property: try c.decode(String.self, forKey: .property),
                message: try c.decodeIfPresent(String.self, forKey: .message)
            )
        case "dispatchServerCommand":
            self = .dispatchServerCommand(
                sessionId: try c.decode(String.self, forKey: .sessionId),
                command: try c.decode(DesignerWorkspaceServerCommand.self, forKey: .command)
            )
        default:
            throw DecodingError.dataCorruptedError(
                forKey: .kind, in: c, debugDescription: "Unknown DesignerWorkspaceEffect kind '\(kind)'"
            )
        }
    }

    public func encode(to encoder: Encoder) throws {
        var c = encoder.container(keyedBy: CodingKeys.self)
        try c.encode(kind, forKey: .kind)
        switch self {
        case .refreshPcFiles(let requestId, let sessionId),
             .refreshHistory(let requestId, let sessionId):
            try c.encode(requestId, forKey: .requestId)
            try c.encode(sessionId, forKey: .sessionId)
        case .refreshPcTree(let requestId, let sessionId, let entry):
            try c.encode(requestId, forKey: .requestId)
            try c.encode(sessionId, forKey: .sessionId)
            try c.encode(entry, forKey: .entry)
        case .inspectPcNode(let requestId, let sessionId, let path, let virtId):
            try c.encode(requestId, forKey: .requestId)
            try c.encode(sessionId, forKey: .sessionId)
            try c.encode(path, forKey: .path)
            try c.encode(virtId, forKey: .virtId)
        case .applyPcTree(let requestId):
            try c.encode(requestId, forKey: .requestId)
        case .mutatePcStyle(let requestId, let sessionId, let path, let elementId, let property, let value):
            try c.encode(requestId, forKey: .requestId)
            try c.encode(sessionId, forKey: .sessionId)
            try c.encode(path, forKey: .path)
            try c.encode(elementId, forKey: .elementId)
            try c.encode(property, forKey: .property)
            try c.encode(value, forKey: .value)
        case .styleEditReverted(let requestId, let virtId, let property, let message):
            try c.encode(requestId, forKey: .requestId)
            try c.encode(virtId, forKey: .virtId)
            try c.encode(property, forKey: .property)
            try c.encode(message, forKey: .message)
        case .dispatchServerCommand(let sessionId, let command):
            try c.encode(sessionId, forKey: .sessionId)
            try c.encode(command, forKey: .command)
        }
    }
}

// MARK: - Result

/// Rust `WorkspaceTransitionResult`.
public struct DesignerWorkspaceResult: Codable, Equatable, Sendable {
    public var state: DesignerWorkspaceState
    public var effects: [DesignerWorkspaceEffect]
    /// `state != previous state`.
    public var changed: Bool
    /// Key events only: the workspace keymap matched, so the host should consume the key.
    public var keyHandled: Bool

    public init(
        state: DesignerWorkspaceState,
        effects: [DesignerWorkspaceEffect] = [],
        changed: Bool = false,
        keyHandled: Bool = false
    ) {
        self.state = state
        self.effects = effects
        self.changed = changed
        self.keyHandled = keyHandled
    }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        state = try c.decode(DesignerWorkspaceState.self, forKey: .state)
        effects = try c.decode([DesignerWorkspaceEffect].self, forKey: .effects)
        changed = try c.decode(Bool.self, forKey: .changed)
        keyHandled = try c.decodeIfPresent(Bool.self, forKey: .keyHandled) ?? false
    }

    private enum CodingKeys: String, CodingKey { case state, effects, changed, keyHandled }
}
