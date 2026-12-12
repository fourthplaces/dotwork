import CoreGraphics
import Foundation

/// Active authoring stage surface kind negotiated by document/target capabilities.
public enum StageSurfaceKind: String, Codable, Equatable, Sendable, CaseIterable {
    case paperclipHTML = "html"
    case brushworkMetal = "dotwork/brushwork"
    case paperclipSwiftUI = "swiftui"

    public var displayBadge: String {
        switch self {
        case .paperclipHTML: return "HTML"
        case .brushworkMetal: return "METAL"
        case .paperclipSwiftUI: return "SWIFTUI"
        }
    }
}

public enum LeftSidebarTab: String, Equatable, Sendable, CaseIterable {
    case layers = "Layers"
    case files = "Files"
}

/// Flattened display row for the Layers tree (preserving component/element kind & nesting depth).
public struct NativeLayerRowItem: Equatable, Sendable, Identifiable {
    public var id: String { virtId }
    public let virtId: String
    public let sourceId: String?
    public let label: String
    public let kind: String
    public let depth: Int

    public init(virtId: String, sourceId: String? = nil, label: String, kind: String, depth: Int) {
        self.virtId = virtId
        self.sourceId = sourceId
        self.label = label
        self.kind = kind
        self.depth = depth
    }
}

/// One committed workspace edit transaction emitted by Rust `EditSession` on dirty release.
public struct CommittedEditRecord: Identifiable, Equatable, Sendable {
    public let id: String
    public let txGroupId: String
    public let entityId: String
    public let params: BrushworkEntityParams

    public init(id: String, txGroupId: String, entityId: String, params: BrushworkEntityParams) {
        self.id = id
        self.txGroupId = txGroupId
        self.entityId = entityId
        self.params = params
    }
}

/// Spotlight QuickFind item presented in the pure SwiftUI Command Palette.
public struct NativeQuickFindEntry: Identifiable, Equatable, Sendable {
    public let id: String
    public let kind: String
    public let name: String
    public let path: String
    public let subtitle: String?
    public let keywords: [String]
    public let matchedBucketLabel: String?
    public let score: Int

    public init(
        id: String,
        kind: String,
        name: String,
        path: String,
        subtitle: String? = nil,
        keywords: [String] = [],
        matchedBucketLabel: String? = nil,
        score: Int = 1
    ) {
        self.id = id
        self.kind = kind
        self.name = name
        self.path = path
        self.subtitle = subtitle
        self.keywords = keywords
        self.matchedBucketLabel = matchedBucketLabel
        self.score = score
    }
}

// MARK: - Paperclip authoring/sync value types

/// User-facing authoring feedback (refusal or server rejection). `id` increases per report.
public struct NativePcAuthoringFeedback: Equatable, Sendable {
    public var id: UInt64
    public var error: NativePcAuthoringError
    public var message: String { error.message }

    public init(id: UInt64, error: NativePcAuthoringError) {
        self.id = id
        self.error = error
    }
}

/// One typed `pc.mutate` transaction to execute. `isStyleEdit` commands carry a Rust workspace
/// `requestId` (optimistic edit + rollback); others use the host authoring sequence.
public struct NativePcMutationCommand: Equatable, Sendable {
    public var requestId: UInt64
    public var sessionId: String
    public var request: NativePcMutationRequest
    public var isStyleEdit: Bool
    public var deletedVirtIds: [String]
    public var selectLabelAfterSync: String?

    public init(
        requestId: UInt64,
        sessionId: String,
        request: NativePcMutationRequest,
        isStyleEdit: Bool = false,
        deletedVirtIds: [String] = [],
        selectLabelAfterSync: String? = nil
    ) {
        self.requestId = requestId
        self.sessionId = sessionId
        self.request = request
        self.isStyleEdit = isStyleEdit
        self.deletedVirtIds = deletedVirtIds
        self.selectLabelAfterSync = selectLabelAfterSync
    }
}

/// Fenced inspection request (`requestId` from Rust `inspectPcNode`).
public struct NativePcInspectRequest: Equatable, Sendable {
    public var requestId: UInt64
    public var sessionId: String
    public var entry: String
    public var virtId: String
    public var activeVariants: [String]

    public init(requestId: UInt64, sessionId: String, entry: String, virtId: String, activeVariants: [String] = []) {
        self.requestId = requestId
        self.sessionId = sessionId
        self.entry = entry
        self.virtId = virtId
        self.activeVariants = activeVariants
    }
}

public enum NativePcSyncChannel: String, Equatable, Sendable {
    case files, tree, history, inspect
}

/// Host-held tree payload awaiting Rust's `applyPcTree` fence decision.
public struct NativePcStagedTree: Equatable, Sendable {
    public var requestId: UInt64
    public var tree: PcLayerTreeSnapshot
}

// MARK: - State

/// Pure, immutable, `UI = f(state)` snapshot for the native Apple SwiftUI Designer shell.
/// Workspace shell facts (file, surface, zoom/pan, panels, tool, history, inspect fences, optimistic
/// CSS) are owned by the Rust `workspace` (`DesignerWorkspaceState`); the legacy top-level fields
/// below are read-only mirrors kept for existing views.
public struct NativeStudioState: Equatable, Sendable {
    public var documentTitle: String
    public var surfaceId: String
    public var docGeneration: UInt64
    public var activeSurfaceKind: StageSurfaceKind
    public var serverStatus: DotworkServerConnectionStatus
    public var sessionHandle: DotworkServerSessionHandle?
    public var studioEmbedURL: URL?
    public var activePcPath: String?
    public var pcFiles: [PcFileEntry]
    public var pcTree: PcLayerTreeSnapshot?
    public var inspectedNode: PcInspectedNodeSnapshot?
    public var leftTab: LeftSidebarTab
    public var stageZoom: Double
    public var surfaceRevision: UInt64
    public var scenes: [String]
    public var activeSceneName: String
    public var entities: [String]
    public var selection: SelectionState
    public var editSession: EditSessionState
    public var committedParamsByEntity: [String: BrushworkEntityParams]
    public var committedHistory: [CommittedEditRecord]
    public var playing: Bool
    public var leftPanelOpen: Bool
    public var rightPanelOpen: Bool
    public var quickFindOpen: Bool
    public var quickFindQuery: String
    public var quickFindCatalog: [NativeQuickFindEntry]
    public var quickFindResults: [NativeQuickFindEntry]
    public var lastEscapeAction: String?

    /// Authoritative Rust workspace shell state.
    public var workspace: DesignerWorkspaceState
    /// Full-provenance inspector payload accepted for `workspace.inspectTarget`.
    public var pcInspectedSnapshot: PcInspectedNodeSnapshot?
    /// Active variant combo used for inspection and style routing.
    public var pcActiveVariants: [String]
    public var pcAuthoringFeedback: NativePcAuthoringFeedback?
    /// Alias of a just-inserted layer to select when the refreshed tree arrives.
    public var pcPendingSelectionLabel: String?
    public var pcTreeStaging: NativePcStagedTree?
    public var pcIdNonce: String
    public var pcLocalIdSeq: UInt64
    public var pcAuthoringSeq: UInt64
    public var pcFeedbackSeq: UInt64
    /// Last `.workspace(.keyDown/.keyUp)` matched the Rust keymap.
    public var workspaceKeyHandled: Bool
    /// Project path of the in-flight `connectToServer` (only its completion is accepted).
    public var pcConnectingProjectPath: String?
    /// Identity of the last connected session (`server|project|sessionId`).
    public var pcSessionKey: String?

    public init(
        documentTitle: String,
        surfaceId: String = "main",
        docGeneration: UInt64 = 1,
        activeSurfaceKind: StageSurfaceKind = .brushworkMetal,
        serverStatus: DotworkServerConnectionStatus = .offline,
        sessionHandle: DotworkServerSessionHandle? = nil,
        studioEmbedURL: URL? = nil,
        activePcPath: String? = nil,
        pcFiles: [PcFileEntry] = [],
        pcTree: PcLayerTreeSnapshot? = nil,
        inspectedNode: PcInspectedNodeSnapshot? = nil,
        leftTab: LeftSidebarTab = .layers,
        stageZoom: Double = 0.65,
        surfaceRevision: UInt64 = 0,
        scenes: [String],
        activeSceneName: String,
        entities: [String],
        selection: SelectionState = SelectionState(),
        editSession: EditSessionState = EditSessionState(),
        committedParamsByEntity: [String: BrushworkEntityParams] = [:],
        committedHistory: [CommittedEditRecord] = [],
        playing: Bool = true,
        leftPanelOpen: Bool = true,
        rightPanelOpen: Bool = true,
        quickFindOpen: Bool = false,
        quickFindQuery: String = "",
        quickFindCatalog: [NativeQuickFindEntry]? = nil,
        quickFindResults: [NativeQuickFindEntry]? = nil,
        lastEscapeAction: String? = nil,
        workspace: DesignerWorkspaceState? = nil,
        pcIdNonce: String = "n"
    ) {
        self.documentTitle = documentTitle
        self.surfaceId = surfaceId
        self.docGeneration = docGeneration
        self.activeSurfaceKind = activeSurfaceKind
        self.serverStatus = serverStatus
        self.sessionHandle = sessionHandle
        self.studioEmbedURL = studioEmbedURL
        self.activePcPath = activePcPath
        self.pcFiles = pcFiles
        self.pcTree = pcTree
        self.inspectedNode = inspectedNode
        self.leftTab = leftTab
        self.stageZoom = stageZoom
        self.surfaceRevision = surfaceRevision
        self.scenes = scenes
        self.activeSceneName = activeSceneName
        self.entities = entities
        self.selection = selection
        self.editSession = editSession
        self.committedParamsByEntity = committedParamsByEntity
        self.committedHistory = committedHistory
        self.playing = playing
        self.leftPanelOpen = leftPanelOpen
        self.rightPanelOpen = rightPanelOpen
        self.quickFindOpen = quickFindOpen
        self.quickFindQuery = quickFindQuery
        let catalog = quickFindCatalog ?? Self.makeQuickFindCatalog(scenes: scenes, entities: entities, pcFiles: pcFiles, pcTree: pcTree)
        self.quickFindCatalog = catalog
        self.quickFindResults = quickFindResults ?? catalog
        self.lastEscapeAction = lastEscapeAction
        self.workspace = workspace ?? DesignerWorkspaceState(
            activePcPath: activePcPath,
            activeSurfaceKind: activeSurfaceKind,
            pcFiles: NativeWorkspaceAdapter.wireFiles(pcFiles),
            surfaceRevision: surfaceRevision,
            stageZoom: stageZoom,
            leftTab: NativeWorkspaceAdapter.wireTab(leftTab),
            leftPanelOpen: leftPanelOpen,
            rightPanelOpen: rightPanelOpen,
            inspectTarget: inspectedNode?.virtId,
            inspectedNode: inspectedNode.map { DesignerWorkspaceInspectedNode($0) }
        )
        self.pcInspectedSnapshot = inspectedNode
        self.pcActiveVariants = []
        self.pcAuthoringFeedback = nil
        self.pcPendingSelectionLabel = nil
        self.pcTreeStaging = nil
        self.pcIdNonce = pcIdNonce
        self.pcLocalIdSeq = 0
        self.pcAuthoringSeq = 0
        self.pcFeedbackSeq = 0
        self.workspaceKeyHandled = false
        self.pcConnectingProjectPath = nil
        self.pcSessionKey = nil
    }

    public var activeEditId: String? { editSession.active?.editId }
    public var activeEditEntityId: String? { editSession.active?.target.primaryId }
    public var canUndo: Bool { workspace.canUndo }
    public var canRedo: Bool { workspace.canRedo }
    public var stagePan: DesignerWorkspacePoint { workspace.stagePan }
    public var effectiveTool: DesignerWorkspaceTool { workspace.effectiveTool }
    public var hasPendingStyleEdits: Bool { !workspace.pendingStyleEdits.isEmpty }

    public var inspectedParams: BrushworkEntityParams {
        guard let eid = selection.entityId else { return .identity }
        if let active = editSession.active, active.target.primaryId == eid {
            return BrushworkEntityParams.fromNumericMap(active.previewValues)
        }
        return committedParamsByEntity[eid] ?? .identity
    }

    /// Unified nested layer rows for whichever surface is active (Paperclip `.pc` tree or Brushwork cast).
    public var activeLayerRows: [NativeLayerRowItem] {
        if activeSurfaceKind != .brushworkMetal, let tree = pcTree, !tree.nodes.isEmpty {
            var out: [NativeLayerRowItem] = []
            func walk(_ node: PcLayerNodeSnapshot, depth: Int) {
                out.append(NativeLayerRowItem(
                    virtId: node.virtId,
                    sourceId: node.sourceId,
                    label: node.label,
                    kind: node.kind,
                    depth: min(depth, 5)
                ))
                for ch in node.children { walk(ch, depth: depth + 1) }
            }
            for root in tree.nodes { walk(root, depth: 0) }
            return out
        }
        return entities.map { NativeLayerRowItem(virtId: $0, label: $0, kind: "brushwork", depth: 0) }
    }

    public var activeLayerIds: [String] {
        activeLayerRows.map(\.virtId)
    }

    public static func makeQuickFindCatalog(
        scenes: [String],
        entities: [String],
        pcFiles: [PcFileEntry] = [],
        pcTree: PcLayerTreeSnapshot? = nil
    ) -> [NativeQuickFindEntry] {
        var entries: [NativeQuickFindEntry] = [
            NativeQuickFindEntry(
                id: "cmd.toggle_playback",
                kind: "command",
                name: "Toggle Playback",
                path: "Playback",
                subtitle: "Space",
                keywords: ["motion", "play", "pause", "animate", "timeline"]
            ),
            NativeQuickFindEntry(
                id: "cmd.toggle_left_panel",
                kind: "command",
                name: "Toggle Layers Sidebar",
                path: "Workspace",
                subtitle: (try? DotworkDesignerCore.formatShortcutLabel("Mod+[", isMac: true)) ?? "⌘[",
                keywords: ["workspace", "panel", "sidebar", "layers"]
            ),
            NativeQuickFindEntry(
                id: "cmd.toggle_right_panel",
                kind: "command",
                name: "Toggle Design Inspector",
                path: "Workspace",
                subtitle: (try? DotworkDesignerCore.formatShortcutLabel("Mod+]", isMac: true)) ?? "⌘]",
                keywords: ["workspace", "panel", "inspector", "properties", "design"]
            ),
            NativeQuickFindEntry(
                id: "cmd.undo",
                kind: "command",
                name: "Undo",
                path: "Edit",
                subtitle: "⌘Z",
                keywords: ["undo", "history", "revert"]
            ),
            NativeQuickFindEntry(
                id: "cmd.redo",
                kind: "command",
                name: "Redo",
                path: "Edit",
                subtitle: "⇧⌘Z",
                keywords: ["redo", "history"]
            ),
        ]
        for f in pcFiles {
            entries.append(
                NativeQuickFindEntry(
                    id: "file:\(f.path)",
                    kind: "file",
                    name: f.label,
                    path: f.path,
                    subtitle: f.target.uppercased(),
                    keywords: ["file", "page", "canvas", f.target]
                )
            )
        }
        if let tree = pcTree {
            func walk(_ node: PcLayerNodeSnapshot) {
                if node.kind == "component" {
                    entries.append(
                        NativeQuickFindEntry(
                            id: "entity:\(node.virtId)",
                            kind: "component",
                            name: node.label,
                            path: node.sourceFile ?? tree.entry,
                            subtitle: "Component",
                            keywords: ["component", "layer", "properties"]
                        )
                    )
                }
                for ch in node.children { walk(ch) }
            }
            for root in tree.nodes { walk(root) }
        }
        for s in scenes {
            entries.append(
                NativeQuickFindEntry(
                    id: "scene:\(s)",
                    kind: "file",
                    name: s,
                    path: "Scenes / \(s)",
                    subtitle: "Scene",
                    keywords: ["scene", "motion", "storyboard"]
                )
            )
        }
        for e in entities {
            entries.append(
                NativeQuickFindEntry(
                    id: "entity:\(e)",
                    kind: "component",
                    name: e,
                    path: "Brushwork / \(e)",
                    subtitle: "Entity",
                    keywords: ["layer", "entity", "properties", "brushwork"]
                )
            )
        }
        return entries
    }
}

// MARK: - Events & effects

/// Pure declarative user intents & engine facts dispatched through `reduceNativeStudio`.
public enum NativeStudioEvent: Equatable, Sendable {
    // User UI intents
    case stageTapped(CGPoint, additive: Bool)
    case layerSelected(entityId: String?, mode: String)
    case paramScrubbed(entityId: String, params: BrushworkEntityParams)
    case paramScrubEnded(entityId: String)
    case cancelActiveEdit
    case resetEntityParams(entityId: String)
    case pcStyleEdited(property: String, value: String)
    case serverUndoRequested
    case serverRedoRequested
    case leftTabSelected(LeftSidebarTab)
    case pcFileSelected(String)
    case stageZoomStepped(Double)
    case stageZoomReset
    case sceneSelected(String)
    case surfaceKindSelected(StageSurfaceKind)
    case connectToServer(serverURL: URL, projectPath: String)
    case disconnectFromServer
    case togglePlayback
    case toggleLeftPanel
    case toggleRightPanel
    case toggleQuickFind
    case quickFindQueryChanged(String)
    case executeQuickFindEntry(String)
    case escapePressed

    /// Raw Rust workspace event (keys, tools, viewport, panels, file, undo/redo...).
    case workspace(DesignerWorkspaceEvent)
    /// Committed canvas intent from a stage surface (`NativeCanvasInput.send`).
    case canvasAction(NativeCanvasAction)
    /// Typed Paperclip authoring action (one atomic `pc.mutate`).
    case pcAuthoring(NativePcAuthoringIntent)
    case pcActiveVariantsChanged([String])
    case pcFeedbackDismissed

    // Engine & server facts returned by SideEffectEngine
    case stageHitResolved(ref: NodeRef?, additive: Bool)
    case serverConnected(DotworkServerSessionHandle)
    case serverFailed(String)
    case serverPcFilesSynced([PcFileEntry])
    case serverPcTreeSynced(PcLayerTreeSnapshot)
    case serverInspectedNodeSynced(PcInspectedNodeSnapshot?)
    case serverMutationCommitted(rev: UInt64)
    case serverEventSignaled(String)

    case serverLiveEvent(DotworkServerEvent)
    case serverPcFilesLoaded(requestId: UInt64, sessionId: String, files: [PcFileEntry])
    case serverPcTreeLoaded(requestId: UInt64, sessionId: String, tree: PcLayerTreeSnapshot)
    case serverInspectedNodeLoaded(requestId: UInt64, sessionId: String, node: PcInspectedNodeSnapshot?)
    case serverHistoryLoaded(requestId: UInt64, sessionId: String, status: PcHistoryStatus)
    case serverSyncFailed(channel: NativePcSyncChannel, requestId: UInt64, sessionId: String, message: String)
    case serverPcMutationCompleted(NativePcMutationCommand, PcCommandResult)
    case serverPcMutationFailed(NativePcMutationCommand, message: String)
    case serverHistoryCommandCompleted(sessionId: String, command: DesignerWorkspaceServerCommand, result: PcCommandResult)
    case serverHistoryCommandFailed(sessionId: String, command: DesignerWorkspaceServerCommand, message: String)
    case serverRequestFailed(sessionId: String, message: String)
}

/// Pure declarative side-effect commands emitted by `reduceNativeStudio` and executed strictly
/// by `NativeStudioSideEffectEngine`.
public enum NativeStudioEffect: Equatable, Sendable {
    case hitTestStage(point: CGPoint, additive: Bool)
    case syncSelectionOverlay
    case applyEditSessionEffect(EditSessionEffect)
    case resetEntityHostOverrides(entityId: String)
    case openServerSession(serverURL: URL, projectPath: String)
    case disconnectServerSession
    // Legacy (no longer emitted by the reducer; still executable).
    case refreshServerPcFiles(sessionId: String)
    case refreshServerPcTree(sessionId: String, entry: String?)
    case inspectServerPcNode(sessionId: String, path: String, virtId: String)
    case mutateServerPcStyle(sessionId: String, path: String, elementId: String, property: String, value: String)
    case dispatchServerCommand(sessionId: String, command: String)
    // Fenced sync (request ids from the Rust workspace).
    case loadServerPcFiles(requestId: UInt64, sessionId: String)
    case loadServerPcTree(requestId: UInt64, sessionId: String, entry: String?)
    case loadServerHistory(requestId: UInt64, sessionId: String)
    case loadServerPcInspection(NativePcInspectRequest)
    case mutateServerPc(NativePcMutationCommand)
    case runServerHistoryCommand(sessionId: String, command: DesignerWorkspaceServerCommand)
    case selectServerPcEntry(sessionId: String, path: String)
}

// MARK: - Reducer

/// 100% pure, deterministic state reducer (`(state, event) -> (nextState, [effect])`).
/// Zero Metal, zero `WebKit`, zero `BrushworkAuthoringAdapter`, zero `URLSession`.
public func reduceNativeStudio(
    state current: NativeStudioState,
    event: NativeStudioEvent
) -> (state: NativeStudioState, effects: [NativeStudioEffect]) {
    var r = NativeStudioReduction(next: current)
    r.reduce(event)
    r.mirrorWorkspace()
    return (r.next, r.effects)
}

struct NativeStudioReduction {
    var next: NativeStudioState
    var effects: [NativeStudioEffect] = []
    /// Typed plan awaiting the Rust `mutatePcStyle` effect (fence id) for the current style edit.
    var pendingStylePlan: NativePcMutationPlan?

    init(next: NativeStudioState) { self.next = next }

    var isPcSurface: Bool { next.activeSurfaceKind != .brushworkMetal }
    var sessionId: String? {
        guard case .connected(let sid, _, _) = next.serverStatus, next.workspace.sessionId == sid else { return nil }
        return sid
    }

    // MARK: Workspace bridge

    @discardableResult
    mutating func ws(_ event: DesignerWorkspaceEvent) -> DesignerWorkspaceResult? {
        guard let res = try? DotworkDesignerCore.transitionWorkspace(current: next.workspace, event: event) else { return nil }
        next.workspace = res.state
        mirrorWorkspace()
        for eff in res.effects { handle(eff) }
        return res
    }

    mutating func handle(_ eff: DesignerWorkspaceEffect) {
        switch eff {
        case .refreshPcFiles(let rid, let sid):
            effects.append(.loadServerPcFiles(requestId: rid, sessionId: sid))
        case .refreshPcTree(let rid, let sid, let entry):
            effects.append(.loadServerPcTree(requestId: rid, sessionId: sid, entry: entry))
        case .refreshHistory(let rid, let sid):
            effects.append(.loadServerHistory(requestId: rid, sessionId: sid))
        case .inspectPcNode(let rid, let sid, let path, let virtId):
            effects.append(.loadServerPcInspection(NativePcInspectRequest(
                requestId: rid, sessionId: sid, entry: PcPath.normalize(path), virtId: virtId,
                activeVariants: next.pcActiveVariants
            )))
        case .applyPcTree(let rid):
            if let staged = next.pcTreeStaging, staged.requestId == rid {
                next.pcTreeStaging = nil
                applyTree(staged.tree)
            }
        case .mutatePcStyle(let rid, let sid, _, _, _, _):
            if let plan = pendingStylePlan {
                pendingStylePlan = nil
                effects.append(.mutateServerPc(NativePcMutationCommand(
                    requestId: rid, sessionId: sid, request: plan.request, isStyleEdit: true
                )))
            } else {
                // Never send Rust's untyped string edit: roll the optimistic value back.
                ws(.pcStyleEditFailed(requestId: rid, message: "No typed mutation plan for this edit."))
            }
        case .styleEditReverted(_, _, _, let message):
            if let message { report(.serverRejected(message)) }
        case .dispatchServerCommand(let sid, let command):
            effects.append(.runServerHistoryCommand(sessionId: sid, command: command))
        }
    }

    /// Legacy mirrors + rich inspector merged with Rust's optimistic style values.
    mutating func mirrorWorkspace() {
        let w = next.workspace
        next.activeSurfaceKind = w.activeSurfaceKind
        next.activePcPath = w.activePcPath
        next.stageZoom = w.stageZoom
        next.surfaceRevision = w.surfaceRevision
        next.leftPanelOpen = w.leftPanelOpen
        next.rightPanelOpen = w.rightPanelOpen
        next.leftTab = NativeWorkspaceAdapter.hostTab(w.leftTab)
        if let handle = next.sessionHandle {
            next.studioEmbedURL = handle.surfaceURL(forPcPath: w.activePcPath)
        }
        if let wn = w.inspectedNode {
            var node = (next.pcInspectedSnapshot?.virtId == wn.virtId ? next.pcInspectedSnapshot : nil) ?? wn.snapshot
            node.activeStyles = wn.activeStyles
            node.authoredStyles = wn.authoredStyles
            next.inspectedNode = node
        } else {
            next.inspectedNode = nil
        }
    }

    // MARK: Selection (Rust selection transitions)

    func nodeRef(_ id: String) -> NodeRef {
        let row = isPcSurface ? next.pcTree?.node(virtId: id) : nil
        return NodeRef(
            targetId: next.activeSurfaceKind.rawValue,
            surfaceId: next.surfaceId,
            mountPath: [],
            runtimeId: id,
            virtId: id,
            sourceId: row?.sourceId,
            sourceFile: row.map { $0.sourceFile ?? next.pcTree?.entry ?? "" }
        )
    }

    mutating func runEdit(_ ev: EditSessionEvent) {
        guard let res = try? DotworkDesignerCore.transitionEditSession(current: next.editSession, event: ev) else { return }
        next.editSession = res.state
        for eff in res.effects {
            if case .commitWorkspaceTransaction(let editId, let txGroupId, _, _, let target, _, let committedValues) = eff {
                let eid = target.primaryId
                let committed = BrushworkEntityParams.fromNumericMap(committedValues)
                next.committedParamsByEntity[eid] = committed
                next.committedHistory.append(CommittedEditRecord(id: editId, txGroupId: txGroupId, entityId: eid, params: committed))
            }
            effects.append(.applyEditSessionEffect(eff))
        }
    }

    /// Raw Rust selection event (JSON); returns `changed`.
    @discardableResult
    mutating func runSelection(_ event: [String: Any]) -> Bool {
        guard let stateData = try? JSONEncoder().encode(next.selection),
              let eventData = try? JSONSerialization.data(withJSONObject: event),
              let out = try? DotworkDesignerCore.transitionSelectionJSON(
                  stateJSON: String(decoding: stateData, as: UTF8.self),
                  eventJSON: String(decoding: eventData, as: UTF8.self)
              ),
              let res = try? JSONDecoder().decode(SelectionTransitionResult.self, from: Data(out.utf8)),
              res.changed
        else { return false }
        next.selection = res.state
        effects.append(.syncSelectionOverlay)
        return true
    }

    mutating func select(_ entityId: String?, mode: String = "replace") {
        if let active = next.editSession.active, active.target.primaryId != entityId {
            runEdit(.commit(editId: active.editId, docGeneration: next.docGeneration))
        }
        guard let res = try? DotworkDesignerCore.transitionSelection(
            current: next.selection, entitySelected: entityId, ref: entityId.map(nodeRef), mode: mode
        ), res.changed else { return }
        next.selection = res.state
        effects.append(.syncSelectionOverlay)
        selectionChanged()
    }

    /// Point Rust's inspect fence at the new primary selection.
    mutating func selectionChanged() {
        if next.selection.entityId == nil { next.pcInspectedSnapshot = nil }
        guard isPcSurface else { return }
        if next.workspace.inspectTarget != next.selection.entityId {
            ws(.inspectTargetChanged(virtId: next.selection.entityId))
        }
    }

    mutating func applyRemap(_ idRemap: [String: String]) {
        guard !idRemap.isEmpty else { return }
        if runSelection(["type": "scopeRemapped", "idRemap": idRemap]) { selectionChanged() }
    }

    mutating func pruneDeleted(_ ids: [String]) {
        var changed = false
        for id in ids where next.selection.entityIds.contains(id) || next.selection.entityId == id {
            if runSelection(["type": "entityDeleted", "entityId": id]) { changed = true }
        }
        if changed { selectionChanged() }
    }

    // MARK: Tree / files

    mutating func rebuildQuickFind() {
        next.quickFindCatalog = NativeStudioState.makeQuickFindCatalog(
            scenes: next.scenes, entities: next.entities, pcFiles: next.pcFiles, pcTree: next.pcTree
        )
        next.quickFindResults = rankQuickFind(next.quickFindQuery)
    }

    mutating func applyTree(_ tree: PcLayerTreeSnapshot) {
        let oldIds = Set(next.pcTree?.allVirtIds ?? [])
        let newIds = Set(tree.allVirtIds)
        next.pcTree = tree
        next.docGeneration = max(next.docGeneration, tree.version)
        pruneDeleted(next.selection.entityIds.filter { oldIds.contains($0) && !newIds.contains($0) })
        if let label = next.pcPendingSelectionLabel, let row = tree.firstNode(where: { $0.label == label }) {
            next.pcPendingSelectionLabel = nil
            select(row.virtId)
        }
        rebuildQuickFind()
    }

    mutating func selectFile(_ rawPath: String) {
        let path = PcPath.normalize(rawPath)
        guard !path.isEmpty else { return }
        next.pcPendingSelectionLabel = nil
        if let res = try? DotworkDesignerCore.transitionSelection(current: next.selection, entitySelected: nil), res.changed {
            next.selection = res.state
            effects.append(.syncSelectionOverlay)
        }
        next.pcInspectedSnapshot = nil
        ws(.pcFileSelected(path: path))
        selectionChanged()
        if let sid = sessionId { effects.append(.selectServerPcEntry(sessionId: sid, path: path)) }
    }

    mutating func selectSurface(_ kind: StageSurfaceKind) {
        guard next.activeSurfaceKind != kind else { return }
        if next.editSession.active != nil { runEdit(.cancel()) }
        ws(.surfaceKindSelected(kind: kind))
        guard next.workspace.activeSurfaceKind == kind else { return }
        next.docGeneration &+= 1
        next.pcInspectedSnapshot = nil
        if let res = try? DotworkDesignerCore.transitionSelection(current: next.selection, entitySelected: nil) {
            next.selection = res.state
        }
        effects.append(.syncSelectionOverlay)
        if isPcSurface, next.workspace.inspectTarget != nil { ws(.inspectTargetChanged(virtId: nil)) }
    }

    // MARK: Authoring

    mutating func report(_ error: NativePcAuthoringError) {
        next.pcFeedbackSeq &+= 1
        next.pcAuthoringFeedback = NativePcAuthoringFeedback(id: next.pcFeedbackSeq, error: error)
    }

    mutating func authoringContext() -> NativePcAuthoringContext {
        next.pcLocalIdSeq &+= 1
        let scopes = next.selection.scopeStack
        let top = scopes.count > 1 ? scopes.last : nil
        return NativePcAuthoringContext(
            activeEntry: top?.sourceFile ?? next.workspace.activePcPath ?? next.pcTree?.entry,
            tree: next.pcTree,
            inspected: next.inspectedNode,
            primaryVirtId: next.selection.entityId,
            selectedVirtIds: next.selection.entityIds,
            variantCombo: next.pcActiveVariants,
            target: next.pcTree?.target ?? next.sessionHandle?.target ?? "html",
            readOnlyScopeFile: top?.readOnly == true ? top?.sourceFile : nil,
            idSeed: "\(next.pcIdNonce)\(next.pcLocalIdSeq)"
        )
    }

    /// Shared preconditions + planning; reports refusals.
    mutating func plan(_ intent: NativePcAuthoringIntent) -> (String, NativePcMutationPlan)? {
        guard let sid = sessionId else { report(.notConnected); return nil }
        guard isPcSurface else { report(.unsupportedSurface); return nil }
        // Never write with a tree projected for a different target than the active file declares.
        if let tree = next.pcTree, let active = next.workspace.activePcPath,
           let file = next.pcFiles.first(where: { PcPath.same($0.path, active) }),
           NativePcTargetPrimitives.normalizedTarget(file.target) != NativePcTargetPrimitives.normalizedTarget(tree.target) {
            report(.syncInProgress)
            return nil
        }
        switch NativePcMutationPlanner.plan(intent, context: authoringContext()) {
        case .failure(let err):
            report(err)
            return nil
        case .success(let plan):
            next.pcAuthoringFeedback = nil
            return (sid, plan)
        }
    }

    mutating func author(_ intent: NativePcAuthoringIntent) {
        // Single-property style sets/resets ride the Rust optimistic edit + rollback path.
        switch intent {
        case .setStyles(let a) where a.count == 1:
            return styleEdit(property: a[0].property, intent: intent, display: a[0].value.displayText)
        case .resetStyles(let p) where p.count == 1:
            return styleEdit(property: p[0], intent: intent, display: "")
        case .bindToken(let property, let tokenRef):
            let display = PcExpr.tokenReference(tokenRef)?.displayText ?? tokenRef
            return styleEdit(property: property, intent: intent, display: display)
        default:
            break
        }
        guard let planned = plan(intent) else { return }
        let (sid, plan) = planned
        next.pcAuthoringSeq &+= 1
        if let label = plan.selectLabelAfterSync { next.pcPendingSelectionLabel = label }
        effects.append(.mutateServerPc(NativePcMutationCommand(
            requestId: next.pcAuthoringSeq,
            sessionId: sid,
            request: plan.request,
            deletedVirtIds: plan.deletedVirtIds,
            selectLabelAfterSync: plan.selectLabelAfterSync
        )))
    }

    mutating func styleEdit(property: String, intent: NativePcAuthoringIntent, display: String) {
        guard let planned = plan(intent) else { return }
        pendingStylePlan = planned.1
        ws(.pcStyleEdited(property: property, value: display))
        if pendingStylePlan != nil {
            pendingStylePlan = nil
            report(.syncInProgress)
        }
    }

    mutating func legacyStyleEdit(property: String, value: String) {
        let trimmed = value.trimmingCharacters(in: .whitespacesAndNewlines)
        if let expr = PcExpr.parseInspectorInput(trimmed) {
            styleEdit(property: property, intent: .setStyles([NativePcStyleAssignment(property: property, value: expr)]), display: trimmed)
        } else {
            styleEdit(property: property, intent: .resetStyles([property]), display: "")
        }
    }

    mutating func canvas(_ raw: NativeCanvasAction) {
        guard let action = raw.validated() else { return report(.invalidValue("Malformed canvas action.")) }
        let target = next.pcTree?.target ?? next.sessionHandle?.target ?? "html"
        switch action {
        case .viewport(let zoom, let pan):
            ws(.stageViewportCommitted(zoom: zoom, pan: DesignerWorkspacePoint(x: Double(pan.x), y: Double(pan.y))))
        case .marquee(let ids, let additive):
            let hits: [[String: Any]] = ids.map { ["id": $0, "ref": NativeWorkspaceAdapter.jsonObject(nodeRef($0))] }
            if runSelection(["type": "batchSelected", "additive": additive, "hits": hits]) { selectionChanged() }
        case .insert(let parent, let tool, let size):
            let kind: NativePcInsertKind = tool == DesignerWorkspaceTool.text.rawValue ? .text("Text") : .box
            let styles = kind == .box ? NativeWorkspaceAdapter.sizeStyles(size, target: target) : []
            author(.insert(kind: kind, placement: parent.map { .inside(virtId: $0) }, initialStyles: styles))
        case .resize(let id, let size):
            author(.resize(virtId: id, width: Double(size.width), height: Double(size.height)))
        case .move(let id, let targetId, let position):
            guard let pos = PcMovePosition(rawValue: position) else { return report(.invalidValue("Unknown move position.")) }
            author(.move(virtId: id, targetVirtId: targetId, position: pos))
        case .setText(let id, let value):
            author(.setTextOn(virtId: id, text: value))
        }
    }

    // MARK: Server facts

    /// Server + project + session identity; a different key means a different document set even if
    /// file names collide.
    static func sessionKey(_ handle: DotworkServerSessionHandle) -> String {
        "\(handle.serverBaseURL.absoluteString)|\(handle.projectPath)|\(handle.sessionId)"
    }

    /// Drops all host-held document data of the previous session (files, tree, selection, variants).
    mutating func resetSessionData() {
        next.pcFiles = []
        next.pcTree = nil
        next.pcTreeStaging = nil
        next.pcInspectedSnapshot = nil
        next.pcActiveVariants = []
        next.pcPendingSelectionLabel = nil
        next.pcAuthoringFeedback = nil
        _ = runSelection(["type": "resetAll"])
        if next.selection.entityId != nil || !next.selection.entityIds.isEmpty,
           let res = try? DotworkDesignerCore.transitionSelection(current: next.selection, entitySelected: nil) {
            next.selection = res.state
        }
        rebuildQuickFind()
    }

    mutating func live(_ event: DotworkServerEvent) {
        guard case .connected = next.serverStatus, let sid = next.workspace.sessionId else { return }
        if let evSid = event.sessionId, evSid != sid { return }
        guard let reason = NativeWorkspaceAdapter.invalidationReason(for: event) else { return }
        applyRemap(event.idRemap)
        ws(.serverInvalidated(reason: reason, rev: event.rev))
    }

    mutating func bumpRev(_ rev: UInt64) {
        if case .connected(let sid, let url, _) = next.serverStatus, rev > 0 {
            next.serverStatus = .connected(sessionId: sid, serverURL: url, rev: rev)
        }
    }

    func rankQuickFind(_ query: String) -> [NativeQuickFindEntry] {
        let payloads = next.quickFindCatalog.map {
            QuickFindItemPayload(id: $0.id, kind: $0.kind, name: $0.name, path: $0.path, subtitle: $0.subtitle, keywords: $0.keywords)
        }
        guard let hits = try? DotworkDesignerCore.searchQuickFind(items: payloads, query: query) else {
            return next.quickFindCatalog
        }
        let byId = Dictionary(next.quickFindCatalog.map { ($0.id, $0) }, uniquingKeysWith: { a, _ in a })
        return hits.compactMap { hit in
            guard let base = byId[hit.id] else { return nil }
            return NativeQuickFindEntry(
                id: base.id, kind: base.kind, name: base.name, path: base.path, subtitle: base.subtitle,
                keywords: base.keywords, matchedBucketLabel: hit.matchedBucketLabel, score: hit.score
            )
        }
    }

    // MARK: Dispatch

    mutating func reduce(_ event: NativeStudioEvent) {
        switch event {
        case .stageTapped(let point, let additive):
            effects.append(.hitTestStage(point: point, additive: additive))

        case .stageHitResolved(let ref, let additive):
            if let active = next.editSession.active, active.target.primaryId != ref?.primaryId {
                runEdit(.commit(editId: active.editId, docGeneration: next.docGeneration))
            }
            if let res = try? DotworkDesignerCore.transitionSelection(
                current: next.selection, entitySelected: ref?.primaryId, ref: ref, mode: additive ? "toggle" : "replace"
            ), res.changed {
                next.selection = res.state
                effects.append(.syncSelectionOverlay)
                selectionChanged()
            }

        case .layerSelected(let entityId, let mode):
            select(entityId, mode: mode)

        case .paramScrubbed(let entityId, let params):
            if next.editSession.active?.target.primaryId != entityId {
                let origin = next.committedParamsByEntity[entityId] ?? .identity
                runEdit(.begin(
                    docGeneration: next.docGeneration,
                    surfaceId: next.surfaceId,
                    target: NodeRef(targetId: next.activeSurfaceKind.rawValue, surfaceId: next.surfaceId, runtimeId: entityId, virtId: entityId),
                    originValues: origin.toNumericMap()
                ))
            }
            if let active = next.editSession.active {
                runEdit(.preview(editId: active.editId, docGeneration: next.docGeneration, values: params.toNumericMap()))
            }

        case .paramScrubEnded(let entityId):
            if let active = next.editSession.active, active.target.primaryId == entityId {
                runEdit(.commit(editId: active.editId, docGeneration: next.docGeneration))
            }

        case .cancelActiveEdit:
            if next.editSession.active != nil { runEdit(.cancel()) }

        case .resetEntityParams(let entityId):
            if next.editSession.active?.target.primaryId == entityId { runEdit(.cancel()) }
            next.committedParamsByEntity.removeValue(forKey: entityId)
            effects.append(.resetEntityHostOverrides(entityId: entityId))

        case .pcStyleEdited(let property, let value):
            legacyStyleEdit(property: property, value: value)

        case .serverUndoRequested:
            ws(.undoRequested)

        case .serverRedoRequested:
            ws(.redoRequested)

        case .leftTabSelected(let tab):
            ws(.leftTabSelected(tab: NativeWorkspaceAdapter.wireTab(tab)))

        case .pcFileSelected(let path):
            selectFile(path)

        case .stageZoomStepped(let delta):
            ws(.stageZoomStepped(direction: delta >= 0 ? .in : .out, anchor: nil))

        case .stageZoomReset:
            ws(.stageZoomReset)

        case .sceneSelected(let sceneName):
            if next.scenes.contains(sceneName) { next.activeSceneName = sceneName }

        case .surfaceKindSelected(let kind):
            selectSurface(kind)

        case .workspace(let wsEvent):
            next.workspaceKeyHandled = false
            switch wsEvent {
            case .pcStyleEdited(let property, let value):
                legacyStyleEdit(property: property, value: value)
            case .pcFileSelected(let path):
                selectFile(path)
            case .surfaceKindSelected(let kind):
                selectSurface(kind)
            case .inspectTargetChanged(let virtId):
                select(virtId)
            default:
                next.workspaceKeyHandled = ws(wsEvent)?.keyHandled ?? false
            }

        case .canvasAction(let action):
            canvas(action)

        case .pcAuthoring(let intent):
            author(intent)

        case .pcActiveVariantsChanged(let variants):
            guard variants != next.pcActiveVariants else { break }
            next.pcActiveVariants = variants
            if next.workspace.sessionId != nil { ws(.serverInvalidated(reason: .pcUpdated, rev: nil)) }

        case .pcFeedbackDismissed:
            next.pcAuthoringFeedback = nil

        case .connectToServer(let serverURL, let projectPath):
            // Detach the previous session first so nothing (incl. Rust-emitted effects) can target it
            // while the new connection is pending. Host data is only reset once the new identity is known.
            if next.workspace.sessionId != nil { ws(.sessionDisconnected) }
            next.pcTreeStaging = nil
            next.pcConnectingProjectPath = projectPath
            next.serverStatus = .connecting(serverURL)
            effects.append(.openServerSession(serverURL: serverURL, projectPath: projectPath))

        case .disconnectFromServer:
            next.pcConnectingProjectPath = nil
            next.serverStatus = .offline
            next.sessionHandle = nil
            next.studioEmbedURL = nil
            next.pcTreeStaging = nil
            ws(.sessionDisconnected)
            effects.append(.disconnectServerSession)

        case .serverConnected(let handle):
            // Only the connection we are currently waiting for may complete.
            guard case .connecting(let url) = next.serverStatus, url == handle.serverBaseURL,
                  next.pcConnectingProjectPath == nil || next.pcConnectingProjectPath == handle.projectPath
            else { break }
            next.pcConnectingProjectPath = nil
            let key = NativeStudioReduction.sessionKey(handle)
            if let previous = next.pcSessionKey, previous != key { resetSessionData() }
            next.pcSessionKey = key
            next.sessionHandle = handle
            next.documentTitle = handle.title
            next.serverStatus = .connected(sessionId: handle.sessionId, serverURL: handle.serverBaseURL, rev: handle.rev)
            ws(.sessionConnected(
                sessionId: handle.sessionId,
                rev: handle.rev,
                activePcPath: handle.activePcPath.map(PcPath.normalize),
                target: handle.target
            ))

        case .serverFailed(let message):
            next.serverStatus = .failed(message)

        case .serverPcFilesSynced(let files):
            next.pcFiles = files
            if let rid = next.workspace.inflight.files {
                ws(.pcFilesSynced(requestId: rid, files: NativeWorkspaceAdapter.wireFiles(files)))
            } else {
                next.workspace.pcFiles = NativeWorkspaceAdapter.wireFiles(files)
            }
            rebuildQuickFind()

        case .serverPcTreeSynced(let tree):
            if let rid = next.workspace.inflight.tree {
                next.pcTreeStaging = NativePcStagedTree(requestId: rid, tree: tree)
                ws(.pcTreeSynced(requestId: rid, entry: tree.entry, target: tree.target))
                next.pcTreeStaging = nil
            }
            if next.pcTree != tree { applyTree(tree) }

        case .serverInspectedNodeSynced(let node):
            next.pcInspectedSnapshot = node
            if let rid = next.workspace.inflight.inspect {
                ws(.inspectedNodeSynced(requestId: rid, node: node.map { DesignerWorkspaceInspectedNode($0) }))
            }
            if next.workspace.inspectedNode?.virtId != node?.virtId {
                next.workspace.inspectTarget = node?.virtId
                next.workspace.inspectedNode = node.map { DesignerWorkspaceInspectedNode($0) }
            }

        case .serverMutationCommitted(let rev):
            bumpRev(rev)
            if next.workspace.sessionId != nil { ws(.serverInvalidated(reason: .commandApplied, rev: rev)) }

        case .serverEventSignaled(let type):
            live(DotworkServerEvent(type: type))

        case .serverLiveEvent(let ev):
            live(ev)

        case .serverPcFilesLoaded(let rid, let sid, let files):
            guard sid == next.workspace.sessionId else { break }
            let accepted = next.workspace.inflight.files == rid
            ws(.pcFilesSynced(requestId: rid, files: NativeWorkspaceAdapter.wireFiles(files)))
            if accepted {
                next.pcFiles = files
                rebuildQuickFind()
            }

        case .serverPcTreeLoaded(let rid, let sid, let tree):
            guard sid == next.workspace.sessionId else { break }
            next.pcTreeStaging = NativePcStagedTree(requestId: rid, tree: tree)
            ws(.pcTreeSynced(requestId: rid, entry: tree.entry, target: tree.target))
            next.pcTreeStaging = nil

        case .serverInspectedNodeLoaded(let rid, let sid, let node):
            guard sid == next.workspace.sessionId else { break }
            if next.workspace.inflight.inspect == rid { next.pcInspectedSnapshot = node }
            ws(.inspectedNodeSynced(requestId: rid, node: node.map { DesignerWorkspaceInspectedNode($0) }))

        case .serverHistoryLoaded(let rid, let sid, let status):
            guard sid == next.workspace.sessionId else { break }
            ws(.historySynced(requestId: rid, canUndo: status.canUndo, canRedo: status.canRedo))

        case .serverSyncFailed(let channel, let rid, let sid, let message):
            guard sid == next.workspace.sessionId else { break }
            // Release the fence with the current (unchanged) facts so later refreshes can proceed.
            switch channel {
            case .files:
                ws(.pcFilesSynced(requestId: rid, files: next.workspace.pcFiles))
            case .tree:
                if next.workspace.inflight.tree == rid {
                    ws(.pcTreeSynced(requestId: rid, entry: next.pcTree?.entry ?? next.workspace.activePcPath ?? "", target: next.pcTree?.target ?? ""))
                }
                report(.serverRejected(message))
            case .history:
                ws(.historySynced(requestId: rid, canUndo: next.workspace.canUndo, canRedo: next.workspace.canRedo))
            case .inspect:
                if next.workspace.inflight.inspect == rid { next.pcInspectedSnapshot = nil }
                ws(.inspectedNodeSynced(requestId: rid, node: nil))
            }

        case .serverPcMutationCompleted(let cmd, let result):
            guard cmd.sessionId == next.workspace.sessionId else { break }
            bumpRev(result.rev)
            applyRemap(result.idRemap)
            pruneDeleted(cmd.deletedVirtIds)
            if cmd.isStyleEdit {
                ws(.pcStyleEditCommitted(requestId: cmd.requestId, rev: result.rev))
            } else {
                ws(.serverInvalidated(reason: .commandApplied, rev: result.rev))
            }

        case .serverPcMutationFailed(let cmd, let message):
            guard cmd.sessionId == next.workspace.sessionId else { break }
            report(.serverRejected(message))
            if let label = cmd.selectLabelAfterSync, next.pcPendingSelectionLabel == label {
                next.pcPendingSelectionLabel = nil
            }
            if cmd.isStyleEdit { ws(.pcStyleEditFailed(requestId: cmd.requestId, message: message)) }

        case .serverHistoryCommandCompleted(let sid, let command, let result):
            guard sid == next.workspace.sessionId else { break }
            bumpRev(result.rev)
            applyRemap(result.idRemap)
            ws(.serverInvalidated(reason: command == .undo ? .undo : .redo, rev: result.rev))

        case .serverHistoryCommandFailed(let sid, _, let message), .serverRequestFailed(let sid, let message):
            guard sid == next.workspace.sessionId else { break }
            report(.serverRejected(message))

        case .togglePlayback:
            next.playing.toggle()

        case .toggleLeftPanel:
            ws(.leftPanelToggled)

        case .toggleRightPanel:
            ws(.rightPanelToggled)

        case .toggleQuickFind:
            next.quickFindOpen.toggle()
            if next.quickFindOpen {
                next.quickFindQuery = ""
                next.quickFindResults = rankQuickFind("")
            }

        case .quickFindQueryChanged(let query):
            next.quickFindQuery = query
            next.quickFindResults = rankQuickFind(query)

        case .executeQuickFindEntry(let id):
            next.quickFindOpen = false
            if id == "cmd.toggle_playback" {
                next.playing.toggle()
            } else if id == "cmd.toggle_left_panel" {
                ws(.leftPanelToggled)
            } else if id == "cmd.toggle_right_panel" {
                ws(.rightPanelToggled)
            } else if id == "cmd.undo" {
                ws(.undoRequested)
            } else if id == "cmd.redo" {
                ws(.redoRequested)
            } else if id.hasPrefix("file:") {
                selectFile(String(id.dropFirst("file:".count)))
            } else if id.hasPrefix("scene:") {
                let name = String(id.dropFirst("scene:".count))
                if next.scenes.contains(name) { next.activeSceneName = name }
            } else if id.hasPrefix("entity:") {
                select(String(id.dropFirst("entity:".count)))
            }

        case .escapePressed:
            let ctx = EscapeContext(
                activeGesture: next.editSession.active != nil,
                shortcutsOpen: next.quickFindOpen,
                selectionCount: next.selection.entityIds.count
            )
            guard let decision = try? DotworkDesignerCore.decideEscape(ctx) else { break }
            next.lastEscapeAction = decision.kind
            switch decision.kind {
            case "cancelActiveGesture":
                runEdit(.cancel())
            case "closeShortcutsModal":
                next.quickFindOpen = false
            case "unwindSelection":
                if let res = try? DotworkDesignerCore.transitionSelectionUnwindOneLayer(current: next.selection) {
                    next.selection = res.state
                    effects.append(.syncSelectionOverlay)
                    selectionChanged()
                }
            default:
                break
            }
        }
    }
}
