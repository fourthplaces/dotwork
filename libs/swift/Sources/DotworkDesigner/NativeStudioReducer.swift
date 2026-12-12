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

/// Pure, immutable, `UI = f(state)` snapshot for the native Apple SwiftUI Designer shell.
/// Zero Metal, zero `MTKView`, zero `WebKit`, zero `BrushworkAuthoringAdapter`.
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
        lastEscapeAction: String? = nil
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
    }

    public var activeEditId: String? { editSession.active?.editId }
    public var activeEditEntityId: String? { editSession.active?.target.primaryId }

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

    // Engine & server facts returned by SideEffectEngine
    case stageHitResolved(ref: NodeRef?, additive: Bool)
    case serverConnected(DotworkServerSessionHandle)
    case serverFailed(String)
    case serverPcFilesSynced([PcFileEntry])
    case serverPcTreeSynced(PcLayerTreeSnapshot)
    case serverInspectedNodeSynced(PcInspectedNodeSnapshot?)
    case serverMutationCommitted(rev: UInt64)
    case serverEventSignaled(String)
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
    case refreshServerPcFiles(sessionId: String)
    case refreshServerPcTree(sessionId: String, entry: String?)
    case inspectServerPcNode(sessionId: String, path: String, virtId: String)
    case mutateServerPcStyle(sessionId: String, path: String, elementId: String, property: String, value: String)
    case dispatchServerCommand(sessionId: String, command: String)
}

/// 100% pure, deterministic state reducer (`(state, event) -> (nextState, [effect])`).
/// Zero Metal, zero `WebKit`, zero `BrushworkAuthoringAdapter`, zero `URLSession`.
public func reduceNativeStudio(
    state current: NativeStudioState,
    event: NativeStudioEvent
) -> (state: NativeStudioState, effects: [NativeStudioEffect]) {
    var next = current
    var effects: [NativeStudioEffect] = []

    func runEdit(_ ev: EditSessionEvent) {
        guard let res = try? DotworkDesignerCore.transitionEditSession(
            current: next.editSession,
            event: ev
        ) else { return }
        next.editSession = res.state
        for eff in res.effects {
            if case .commitWorkspaceTransaction(let editId, let txGroupId, _, _, let target, _, let committedValues) = eff {
                let eid = target.primaryId
                let committed = BrushworkEntityParams.fromNumericMap(committedValues)
                next.committedParamsByEntity[eid] = committed
                next.committedHistory.append(
                    CommittedEditRecord(id: editId, txGroupId: txGroupId, entityId: eid, params: committed)
                )
            }
            effects.append(.applyEditSessionEffect(eff))
        }
    }

    func applySelectionChange(entityId: String?, ref: NodeRef?, mode: String) {
        if let active = next.editSession.active, active.target.primaryId != entityId {
            runEdit(.commit(editId: active.editId, docGeneration: next.docGeneration))
        }
        guard let res = try? DotworkDesignerCore.transitionSelection(
            current: next.selection,
            entitySelected: entityId,
            ref: ref,
            mode: mode
        ) else { return }
        if res.changed {
            next.selection = res.state
            effects.append(.syncSelectionOverlay)
            if let vid = next.selection.entityId,
               next.activeSurfaceKind != .brushworkMetal,
               case .connected(let sid, _, _) = next.serverStatus,
               let pcPath = next.activePcPath ?? next.pcTree?.entry, !pcPath.isEmpty {
                effects.append(.inspectServerPcNode(sessionId: sid, path: pcPath, virtId: vid))
            } else if next.selection.entityId == nil {
                next.inspectedNode = nil
            }
        }
    }

    func rankQuickFind(_ query: String) -> [NativeQuickFindEntry] {
        let payloads = next.quickFindCatalog.map { entry in
            QuickFindItemPayload(
                id: entry.id,
                kind: entry.kind,
                name: entry.name,
                path: entry.path,
                subtitle: entry.subtitle,
                keywords: entry.keywords
            )
        }
        guard let hits = try? DotworkDesignerCore.searchQuickFind(items: payloads, query: query) else {
            return next.quickFindCatalog
        }
        let byId = Dictionary(uniqueKeysWithValues: next.quickFindCatalog.map { ($0.id, $0) })
        return hits.compactMap { hit in
            guard let base = byId[hit.id] else { return nil }
            return NativeQuickFindEntry(
                id: base.id,
                kind: base.kind,
                name: base.name,
                path: base.path,
                subtitle: base.subtitle,
                keywords: base.keywords,
                matchedBucketLabel: hit.matchedBucketLabel,
                score: hit.score
            )
        }
    }

    switch event {
    case .stageTapped(let point, let additive):
        effects.append(.hitTestStage(point: point, additive: additive))

    case .stageHitResolved(let ref, let additive):
        applySelectionChange(entityId: ref?.primaryId, ref: ref, mode: additive ? "toggle" : "replace")

    case .layerSelected(let entityId, let mode):
        let targetId = next.activeSurfaceKind.rawValue
        let ref: NodeRef? = entityId.map {
            NodeRef(
                targetId: targetId,
                surfaceId: next.surfaceId,
                mountPath: [],
                runtimeId: $0,
                virtId: $0
            )
        }
        applySelectionChange(entityId: entityId, ref: ref, mode: mode)

    case .paramScrubbed(let entityId, let params):
        if next.editSession.active?.target.primaryId != entityId {
            let origin = next.committedParamsByEntity[entityId] ?? .identity
            let target = NodeRef(
                targetId: next.activeSurfaceKind.rawValue,
                surfaceId: next.surfaceId,
                mountPath: [],
                runtimeId: entityId,
                virtId: entityId
            )
            runEdit(.begin(
                docGeneration: next.docGeneration,
                surfaceId: next.surfaceId,
                target: target,
                originValues: origin.toNumericMap()
            ))
        }
        if let active = next.editSession.active {
            runEdit(.preview(
                editId: active.editId,
                docGeneration: next.docGeneration,
                values: params.toNumericMap()
            ))
        }

    case .paramScrubEnded(let entityId):
        if let active = next.editSession.active, active.target.primaryId == entityId {
            runEdit(.commit(editId: active.editId, docGeneration: next.docGeneration))
        }

    case .cancelActiveEdit:
        if next.editSession.active != nil {
            runEdit(.cancel())
        }

    case .resetEntityParams(let entityId):
        if next.editSession.active?.target.primaryId == entityId {
            runEdit(.cancel())
        }
        next.committedParamsByEntity.removeValue(forKey: entityId)
        effects.append(.resetEntityHostOverrides(entityId: entityId))

    case .pcStyleEdited(let property, let value):
        if case .connected(let sid, _, _) = next.serverStatus,
           let node = next.inspectedNode,
           let elementId = node.sourceId ?? Optional(node.virtId),
           let path = node.sourceFile ?? next.activePcPath ?? next.pcTree?.entry {
            // Optimistic local UI update for instant zero-lag Inspector feedback
            var updated = node
            updated.activeStyles[property] = value
            updated.authoredStyles[property] = value
            next.inspectedNode = updated
            effects.append(.mutateServerPcStyle(
                sessionId: sid,
                path: path,
                elementId: elementId,
                property: property,
                value: value
            ))
        }

    case .serverUndoRequested:
        if case .connected(let sid, _, _) = next.serverStatus {
            effects.append(.dispatchServerCommand(sessionId: sid, command: "undo"))
        }

    case .serverRedoRequested:
        if case .connected(let sid, _, _) = next.serverStatus {
            effects.append(.dispatchServerCommand(sessionId: sid, command: "redo"))
        }

    case .leftTabSelected(let tab):
        next.leftTab = tab

    case .pcFileSelected(let path):
        next.activePcPath = path
        next.inspectedNode = nil
        if let handle = next.sessionHandle {
            next.studioEmbedURL = handle.surfaceURL(forPcPath: path)
            next.surfaceRevision &+= 1
            if let fileEntry = next.pcFiles.first(where: { $0.path == path }) {
                next.activeSurfaceKind = fileEntry.target == "swiftui" ? .paperclipSwiftUI : .paperclipHTML
            }
            effects.append(.refreshServerPcTree(sessionId: handle.sessionId, entry: path))
        }

    case .stageZoomStepped(let delta):
        next.stageZoom = max(0.25, min(2.5, (next.stageZoom + delta * 100.0 / 100.0)))

    case .stageZoomReset:
        next.stageZoom = 1.0

    case .sceneSelected(let sceneName):
        if next.scenes.contains(sceneName) {
            next.activeSceneName = sceneName
        }

    case .surfaceKindSelected(let kind):
        if next.activeSurfaceKind != kind {
            if next.editSession.active != nil {
                runEdit(.cancel())
            }
            next.activeSurfaceKind = kind
            next.docGeneration = next.docGeneration &+ 1
            next.inspectedNode = nil
            if let res = try? DotworkDesignerCore.transitionSelection(
                current: next.selection,
                entitySelected: nil,
                ref: nil,
                mode: "replace"
            ) {
                next.selection = res.state
            }
            effects.append(.syncSelectionOverlay)
        }

    case .connectToServer(let serverURL, let projectPath):
        next.serverStatus = .connecting(serverURL)
        effects.append(.openServerSession(serverURL: serverURL, projectPath: projectPath))

    case .disconnectFromServer:
        next.serverStatus = .offline
        next.sessionHandle = nil
        next.studioEmbedURL = nil
        effects.append(.disconnectServerSession)

    case .serverConnected(let handle):
        next.sessionHandle = handle
        next.documentTitle = handle.title
        next.activePcPath = handle.activePcPath
        next.serverStatus = .connected(sessionId: handle.sessionId, serverURL: handle.serverBaseURL, rev: handle.rev)
        next.studioEmbedURL = handle.surfaceURL(forPcPath: handle.activePcPath)
        next.surfaceRevision &+= 1
        if handle.target == "swiftui" {
            next.activeSurfaceKind = .paperclipSwiftUI
        } else if handle.target == "html" {
            next.activeSurfaceKind = .paperclipHTML
        }
        effects.append(.refreshServerPcFiles(sessionId: handle.sessionId))
        effects.append(.refreshServerPcTree(sessionId: handle.sessionId, entry: handle.activePcPath))

    case .serverFailed(let message):
        next.serverStatus = .failed(message)

    case .serverPcFilesSynced(let files):
        next.pcFiles = files
        // If activePcPath wasn't set or points to a parts file without a top board, keep active or pick first board
        if next.activePcPath == nil, let first = files.first {
            next.activePcPath = first.path
            next.studioEmbedURL = next.sessionHandle?.surfaceURL(forPcPath: first.path)
        }
        next.quickFindCatalog = NativeStudioState.makeQuickFindCatalog(
            scenes: next.scenes,
            entities: next.entities,
            pcFiles: next.pcFiles,
            pcTree: next.pcTree
        )
        next.quickFindResults = rankQuickFind(next.quickFindQuery)

    case .serverPcTreeSynced(let tree):
        next.pcTree = tree
        if !tree.entry.isEmpty {
            next.activePcPath = tree.entry
            if let handle = next.sessionHandle {
                next.studioEmbedURL = handle.surfaceURL(forPcPath: tree.entry)
            }
        }
        next.docGeneration = max(next.docGeneration, tree.version)
        if tree.target == "swiftui" && next.activeSurfaceKind == .brushworkMetal {
            next.activeSurfaceKind = .paperclipSwiftUI
        }
        next.quickFindCatalog = NativeStudioState.makeQuickFindCatalog(
            scenes: next.scenes,
            entities: next.entities,
            pcFiles: next.pcFiles,
            pcTree: next.pcTree
        )
        next.quickFindResults = rankQuickFind(next.quickFindQuery)

    case .serverInspectedNodeSynced(let inspected):
        next.inspectedNode = inspected

    case .serverMutationCommitted(let rev):
        next.surfaceRevision &+= 1
        if case .connected(let sid, let url, _) = next.serverStatus {
            next.serverStatus = .connected(sessionId: sid, serverURL: url, rev: rev)
            effects.append(.refreshServerPcTree(sessionId: sid, entry: next.activePcPath))
            if let vid = next.selection.entityId, let path = next.activePcPath {
                effects.append(.inspectServerPcNode(sessionId: sid, path: path, virtId: vid))
            }
        }

    case .serverEventSignaled(let eventType):
        if case .connected(let sessionId, _, _) = next.serverStatus,
           ["pc_updated", "reconcile_committed", "undo", "redo", "command_applied"].contains(eventType) {
            next.surfaceRevision &+= 1
            effects.append(.refreshServerPcTree(sessionId: sessionId, entry: next.activePcPath))
        }

    case .togglePlayback:
        next.playing.toggle()

    case .toggleLeftPanel:
        next.leftPanelOpen.toggle()

    case .toggleRightPanel:
        next.rightPanelOpen.toggle()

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
            next.leftPanelOpen.toggle()
        } else if id == "cmd.toggle_right_panel" {
            next.rightPanelOpen.toggle()
        } else if id == "cmd.undo" {
            if case .connected(let sid, _, _) = next.serverStatus {
                effects.append(.dispatchServerCommand(sessionId: sid, command: "undo"))
            }
        } else if id == "cmd.redo" {
            if case .connected(let sid, _, _) = next.serverStatus {
                effects.append(.dispatchServerCommand(sessionId: sid, command: "redo"))
            }
        } else if id.hasPrefix("file:") {
            let path = String(id.dropFirst("file:".count))
            next.activePcPath = path
            if let handle = next.sessionHandle {
                next.studioEmbedURL = handle.surfaceURL(forPcPath: path)
                next.surfaceRevision &+= 1
                effects.append(.refreshServerPcTree(sessionId: handle.sessionId, entry: path))
            }
        } else if id.hasPrefix("scene:") {
            let name = String(id.dropFirst("scene:".count))
            if next.scenes.contains(name) {
                next.activeSceneName = name
            }
        } else if id.hasPrefix("entity:") {
            let eid = String(id.dropFirst("entity:".count))
            let ref = NodeRef(
                targetId: next.activeSurfaceKind.rawValue,
                surfaceId: next.surfaceId,
                mountPath: [],
                runtimeId: eid,
                virtId: eid
            )
            applySelectionChange(entityId: eid, ref: ref, mode: "replace")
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
                if next.selection.entityId == nil {
                    next.inspectedNode = nil
                }
                effects.append(.syncSelectionOverlay)
            }
        default:
            break
        }
    }

    return (next, effects)
}
