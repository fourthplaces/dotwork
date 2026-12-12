import CDotworkDesignerFFI
import Foundation

public enum DotworkDesignerError: Error, LocalizedError, Sendable {
    case ffi(String)
    case codec(String)

    public var errorDescription: String? {
        switch self {
        case .ffi(let msg): return msg
        case .codec(let msg): return msg
        }
    }
}

public struct ComponentRef: Codable, Equatable, Sendable {
    public var file: String
    public var name: String

    public init(file: String, name: String) {
        self.file = file
        self.name = name
    }
}

/// Scoped identity mirroring `dotwork-designer-core::NodeRef` & `libs/stage-protocol/src/interaction.ts`.
public struct NodeRef: Codable, Equatable, Sendable {
    public var targetId: String
    public var surfaceId: String
    public var mountPath: [String]
    public var runtimeId: String
    public var virtId: String?
    public var sourceId: String?
    public var sourceFile: String?
    public var instancePath: [String]?
    public var componentRef: ComponentRef?
    public var slotName: String?
    public var slotState: String?
    public var ownerVirtId: String?

    public init(
        targetId: String,
        surfaceId: String = "main",
        mountPath: [String] = [],
        runtimeId: String,
        virtId: String? = nil,
        sourceId: String? = nil,
        sourceFile: String? = nil,
        instancePath: [String]? = nil,
        componentRef: ComponentRef? = nil,
        slotName: String? = nil,
        slotState: String? = nil,
        ownerVirtId: String? = nil
    ) {
        self.targetId = targetId
        self.surfaceId = surfaceId
        self.mountPath = mountPath
        self.runtimeId = runtimeId
        self.virtId = virtId
        self.sourceId = sourceId
        self.sourceFile = sourceFile
        self.instancePath = instancePath
        self.componentRef = componentRef
        self.slotName = slotName
        self.slotState = slotState
        self.ownerVirtId = ownerVirtId
    }

    public var primaryId: String {
        virtId ?? runtimeId
    }
}

public struct MarqueeOriginSnapshot: Codable, Equatable, Sendable {
    public var entityIds: [String]
    public var selectedRef: NodeRef?

    public init(entityIds: [String], selectedRef: NodeRef? = nil) {
        self.entityIds = entityIds
        self.selectedRef = selectedRef
    }
}

public struct EditingScope: Codable, Equatable, Sendable {
    public var kind: String?
    public var instanceVirtId: String?
    public var artifactKey: String?
    public var targetId: String
    public var label: String
    public var sourceFile: String
    public var readOnly: Bool
    public var usageCount: UInt64
    public var componentName: String?
    public var componentVirtId: String?
    public var componentSourceId: String?
    public var returnEntityId: String?
    public var liveInstanceEntityId: String?
    public var viewMode: String?
    public var activeVariants: [String]?
}

public struct SelectionState: Codable, Equatable, Sendable {
    public var entityId: String?
    public var entityIds: [String]
    public var selectedRef: NodeRef?
    public var marqueeOrigin: MarqueeOriginSnapshot?
    public var scopeStack: [EditingScope]
    public var focusedEntityId: String?
    public var hoveredEntityId: String?
    public var pinId: String?

    public init(
        entityId: String? = nil,
        entityIds: [String] = [],
        selectedRef: NodeRef? = nil,
        marqueeOrigin: MarqueeOriginSnapshot? = nil,
        scopeStack: [EditingScope] = [],
        focusedEntityId: String? = nil,
        hoveredEntityId: String? = nil,
        pinId: String? = nil
    ) {
        self.entityId = entityId
        self.entityIds = entityIds
        self.selectedRef = selectedRef
        self.marqueeOrigin = marqueeOrigin
        self.scopeStack = scopeStack
        self.focusedEntityId = focusedEntityId
        self.hoveredEntityId = hoveredEntityId
        self.pinId = pinId
    }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        self.entityId = try c.decodeIfPresent(String.self, forKey: .entityId)
        self.entityIds = try c.decodeIfPresent([String].self, forKey: .entityIds) ?? []
        self.selectedRef = try c.decodeIfPresent(NodeRef.self, forKey: .selectedRef)
        self.marqueeOrigin = try c.decodeIfPresent(MarqueeOriginSnapshot.self, forKey: .marqueeOrigin)
        self.scopeStack = try c.decodeIfPresent([EditingScope].self, forKey: .scopeStack) ?? []
        self.focusedEntityId = try c.decodeIfPresent(String.self, forKey: .focusedEntityId)
        self.hoveredEntityId = try c.decodeIfPresent(String.self, forKey: .hoveredEntityId)
        self.pinId = try c.decodeIfPresent(String.self, forKey: .pinId)
    }
}

public struct MarqueeResolvedHit: Codable, Equatable, Sendable {
    public var id: String
    public var ref: NodeRef?

    public init(id: String, ref: NodeRef? = nil) {
        self.id = id
        self.ref = ref
    }
}

public struct SelectionContext: Codable, Equatable, Sendable {
    public var canonicalAliases: [String: String]?
    public var componentScopeMembers: [String]?
    public var validEntityIds: [String]?
    public var fallbackNodeRefs: [String: NodeRef]?

    public init(
        canonicalAliases: [String: String]? = nil,
        componentScopeMembers: [String]? = nil,
        validEntityIds: [String]? = nil,
        fallbackNodeRefs: [String: NodeRef]? = nil
    ) {
        self.canonicalAliases = canonicalAliases
        self.componentScopeMembers = componentScopeMembers
        self.validEntityIds = validEntityIds
        self.fallbackNodeRefs = fallbackNodeRefs
    }
}

public struct SelectionTransitionResult: Codable, Equatable, Sendable {
    public var state: SelectionState
    public var changed: Bool
    public var unwindAction: String?
}

public struct EscapeContext: Codable, Equatable, Sendable {
    public var activeGesture: Bool
    public var shortcutsOpen: Bool
    public var historyActive: Bool
    public var historyPrepared: Bool
    public var modalDoodle: Bool
    public var modalNewProject: Bool
    public var placingComment: Bool
    public var previewMode: Bool
    public var hasDesignPopover: Bool
    public var doodleModeActive: Bool
    public var hasSelectedTimelineItem: Bool
    public var hasActiveDockLens: Bool
    public var hasSelectedStyleMixin: Bool
    public var hasDraftPin: Bool
    public var hasPinSelected: Bool
    public var topScopeIsComponent: Bool
    public var topScopeIsIsolated: Bool
    public var hasFocusedEntity: Bool
    public var selectionCount: Int
    public var topComponentVirtIdMatchesSelection: Bool
    public var scopeStackLen: Int
    public var followModeActive: Bool

    public init(
        activeGesture: Bool = false,
        shortcutsOpen: Bool = false,
        historyActive: Bool = false,
        historyPrepared: Bool = false,
        modalDoodle: Bool = false,
        modalNewProject: Bool = false,
        placingComment: Bool = false,
        previewMode: Bool = false,
        hasDesignPopover: Bool = false,
        doodleModeActive: Bool = false,
        hasSelectedTimelineItem: Bool = false,
        hasActiveDockLens: Bool = false,
        hasSelectedStyleMixin: Bool = false,
        hasDraftPin: Bool = false,
        hasPinSelected: Bool = false,
        topScopeIsComponent: Bool = false,
        topScopeIsIsolated: Bool = false,
        hasFocusedEntity: Bool = false,
        selectionCount: Int = 0,
        topComponentVirtIdMatchesSelection: Bool = false,
        scopeStackLen: Int = 0,
        followModeActive: Bool = false
    ) {
        self.activeGesture = activeGesture
        self.shortcutsOpen = shortcutsOpen
        self.historyActive = historyActive
        self.historyPrepared = historyPrepared
        self.modalDoodle = modalDoodle
        self.modalNewProject = modalNewProject
        self.placingComment = placingComment
        self.previewMode = previewMode
        self.hasDesignPopover = hasDesignPopover
        self.doodleModeActive = doodleModeActive
        self.hasSelectedTimelineItem = hasSelectedTimelineItem
        self.hasActiveDockLens = hasActiveDockLens
        self.hasSelectedStyleMixin = hasSelectedStyleMixin
        self.hasDraftPin = hasDraftPin
        self.hasPinSelected = hasPinSelected
        self.topScopeIsComponent = topScopeIsComponent
        self.topScopeIsIsolated = topScopeIsIsolated
        self.hasFocusedEntity = hasFocusedEntity
        self.selectionCount = selectionCount
        self.topComponentVirtIdMatchesSelection = topComponentVirtIdMatchesSelection
        self.scopeStackLen = scopeStackLen
        self.followModeActive = followModeActive
    }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        self.activeGesture = try c.decodeIfPresent(Bool.self, forKey: .activeGesture) ?? false
        self.shortcutsOpen = try c.decodeIfPresent(Bool.self, forKey: .shortcutsOpen) ?? false
        self.historyActive = try c.decodeIfPresent(Bool.self, forKey: .historyActive) ?? false
        self.historyPrepared = try c.decodeIfPresent(Bool.self, forKey: .historyPrepared) ?? false
        self.modalDoodle = try c.decodeIfPresent(Bool.self, forKey: .modalDoodle) ?? false
        self.modalNewProject = try c.decodeIfPresent(Bool.self, forKey: .modalNewProject) ?? false
        self.placingComment = try c.decodeIfPresent(Bool.self, forKey: .placingComment) ?? false
        self.previewMode = try c.decodeIfPresent(Bool.self, forKey: .previewMode) ?? false
        self.hasDesignPopover = try c.decodeIfPresent(Bool.self, forKey: .hasDesignPopover) ?? false
        self.doodleModeActive = try c.decodeIfPresent(Bool.self, forKey: .doodleModeActive) ?? false
        self.hasSelectedTimelineItem = try c.decodeIfPresent(Bool.self, forKey: .hasSelectedTimelineItem) ?? false
        self.hasActiveDockLens = try c.decodeIfPresent(Bool.self, forKey: .hasActiveDockLens) ?? false
        self.hasSelectedStyleMixin = try c.decodeIfPresent(Bool.self, forKey: .hasSelectedStyleMixin) ?? false
        self.hasDraftPin = try c.decodeIfPresent(Bool.self, forKey: .hasDraftPin) ?? false
        self.hasPinSelected = try c.decodeIfPresent(Bool.self, forKey: .hasPinSelected) ?? false
        self.topScopeIsComponent = try c.decodeIfPresent(Bool.self, forKey: .topScopeIsComponent) ?? false
        self.topScopeIsIsolated = try c.decodeIfPresent(Bool.self, forKey: .topScopeIsIsolated) ?? false
        self.hasFocusedEntity = try c.decodeIfPresent(Bool.self, forKey: .hasFocusedEntity) ?? false
        self.selectionCount = try c.decodeIfPresent(Int.self, forKey: .selectionCount) ?? 0
        self.topComponentVirtIdMatchesSelection = try c.decodeIfPresent(Bool.self, forKey: .topComponentVirtIdMatchesSelection) ?? false
        self.scopeStackLen = try c.decodeIfPresent(Int.self, forKey: .scopeStackLen) ?? 0
        self.followModeActive = try c.decodeIfPresent(Bool.self, forKey: .followModeActive) ?? false
    }
}

public struct EscapeDecision: Codable, Equatable, Sendable {
    public var kind: String
    public var action: String?
}

public struct HitFence: Codable, Equatable, Sendable {
    public var docGeneration: UInt64
    public var surfaceId: String
    public var gestureGeneration: UInt64
    public var layoutRevision: UInt64
    public var requestSeq: UInt64

    public init(
        docGeneration: UInt64,
        surfaceId: String,
        gestureGeneration: UInt64,
        layoutRevision: UInt64,
        requestSeq: UInt64
    ) {
        self.docGeneration = docGeneration
        self.surfaceId = surfaceId
        self.gestureGeneration = gestureGeneration
        self.layoutRevision = layoutRevision
        self.requestSeq = requestSeq
    }
}

// MARK: - Strongly-Typed Phase 2A EditSession Models (Zero Untyped Dictionaries)

public struct BrushworkEntityParams: Codable, Equatable, Sendable {
    public var scale: Float
    public var alpha: Float
    public var offsetX: Float
    public var offsetY: Float

    public init(scale: Float = 1.0, alpha: Float = 1.0, offsetX: Float = 0.0, offsetY: Float = 0.0) {
        self.scale = scale
        self.alpha = alpha
        self.offsetX = offsetX
        self.offsetY = offsetY
    }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        self.scale = try c.decodeIfPresent(Float.self, forKey: .scale) ?? 1.0
        self.alpha = try c.decodeIfPresent(Float.self, forKey: .alpha) ?? 1.0
        self.offsetX = try c.decodeIfPresent(Float.self, forKey: .offsetX) ?? 0.0
        self.offsetY = try c.decodeIfPresent(Float.self, forKey: .offsetY) ?? 0.0
    }

    public static let identity = BrushworkEntityParams()

    public func toNumericMap() -> [String: Double] {
        [
            "scale": Double(scale),
            "alpha": Double(alpha),
            "offsetX": Double(offsetX),
            "offsetY": Double(offsetY),
        ]
    }

    public static func fromNumericMap(_ values: [String: Double]) -> BrushworkEntityParams {
        BrushworkEntityParams(
            scale: values["scale"].map(Float.init) ?? 1.0,
            alpha: values["alpha"].map(Float.init) ?? 1.0,
            offsetX: values["offsetX"].map(Float.init) ?? 0.0,
            offsetY: values["offsetY"].map(Float.init) ?? 0.0
        )
    }
}

public struct ActiveEditSession: Codable, Equatable, Sendable {
    public var editId: String
    public var txGroupId: String
    public var docGeneration: UInt64
    public var surfaceId: String
    public var target: NodeRef
    public var originValues: [String: Double]
    public var previewValues: [String: Double]
    public var previewCount: UInt64
    public var dirty: Bool

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        self.editId = try c.decode(String.self, forKey: .editId)
        self.txGroupId = try c.decode(String.self, forKey: .txGroupId)
        self.docGeneration = try c.decode(UInt64.self, forKey: .docGeneration)
        self.surfaceId = try c.decode(String.self, forKey: .surfaceId)
        self.target = try c.decode(NodeRef.self, forKey: .target)
        self.originValues = try c.decodeIfPresent([String: Double].self, forKey: .originValues) ?? [:]
        self.previewValues = try c.decodeIfPresent([String: Double].self, forKey: .previewValues) ?? [:]
        self.previewCount = try c.decodeIfPresent(UInt64.self, forKey: .previewCount) ?? 0
        self.dirty = try c.decodeIfPresent(Bool.self, forKey: .dirty) ?? false
    }
}

public struct EditSessionState: Codable, Equatable, Sendable {
    public var active: ActiveEditSession?
    public var nextSeq: UInt64

    public init(active: ActiveEditSession? = nil, nextSeq: UInt64 = 0) {
        self.active = active
        self.nextSeq = nextSeq
    }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        self.active = try c.decodeIfPresent(ActiveEditSession.self, forKey: .active)
        self.nextSeq = try c.decodeIfPresent(UInt64.self, forKey: .nextSeq) ?? 0
    }
}

public enum EditSessionEvent: Encodable, Equatable, Sendable {
    case begin(docGeneration: UInt64, surfaceId: String, target: NodeRef, originValues: [String: Double], txGroupId: String? = nil)
    case preview(editId: String, docGeneration: UInt64, values: [String: Double])
    case commit(editId: String, docGeneration: UInt64)
    case cancel(editId: String? = nil)
    case documentChanged(docGeneration: UInt64)
    case targetDeleted(targetId: String)

    private enum CodingKeys: String, CodingKey {
        case type, docGeneration, surfaceId, target, originValues, txGroupId, editId, values, targetId
    }

    public func encode(to encoder: Encoder) throws {
        var c = encoder.container(keyedBy: CodingKeys.self)
        switch self {
        case .begin(let gen, let surf, let target, let origin, let tx):
            try c.encode("begin", forKey: .type)
            try c.encode(gen, forKey: .docGeneration)
            try c.encode(surf, forKey: .surfaceId)
            try c.encode(target, forKey: .target)
            try c.encode(origin, forKey: .originValues)
            try c.encodeIfPresent(tx, forKey: .txGroupId)
        case .preview(let id, let gen, let values):
            try c.encode("preview", forKey: .type)
            try c.encode(id, forKey: .editId)
            try c.encode(gen, forKey: .docGeneration)
            try c.encode(values, forKey: .values)
        case .commit(let id, let gen):
            try c.encode("commit", forKey: .type)
            try c.encode(id, forKey: .editId)
            try c.encode(gen, forKey: .docGeneration)
        case .cancel(let id):
            try c.encode("cancel", forKey: .type)
            try c.encodeIfPresent(id, forKey: .editId)
        case .documentChanged(let gen):
            try c.encode("documentChanged", forKey: .type)
            try c.encode(gen, forKey: .docGeneration)
        case .targetDeleted(let targetId):
            try c.encode("targetDeleted", forKey: .type)
            try c.encode(targetId, forKey: .targetId)
        }
    }
}

public enum EditSessionEffect: Decodable, Equatable, Sendable {
    case applyHostOverride(editId: String, surfaceId: String, target: NodeRef, values: [String: Double])
    case revertHostOverride(editId: String, surfaceId: String, target: NodeRef)
    case releaseHostOverride(editId: String, surfaceId: String, target: NodeRef)
    case commitWorkspaceTransaction(
        editId: String,
        txGroupId: String,
        docGeneration: UInt64,
        surfaceId: String,
        target: NodeRef,
        originValues: [String: Double],
        committedValues: [String: Double]
    )

    private enum CodingKeys: String, CodingKey {
        case kind, editId, txGroupId, docGeneration, surfaceId, target, values, originValues, committedValues
    }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        let kind = try c.decode(String.self, forKey: .kind)
        switch kind {
        case "applyHostOverride":
            self = .applyHostOverride(
                editId: try c.decode(String.self, forKey: .editId),
                surfaceId: try c.decode(String.self, forKey: .surfaceId),
                target: try c.decode(NodeRef.self, forKey: .target),
                values: try c.decode([String: Double].self, forKey: .values)
            )
        case "revertHostOverride":
            self = .revertHostOverride(
                editId: try c.decode(String.self, forKey: .editId),
                surfaceId: try c.decode(String.self, forKey: .surfaceId),
                target: try c.decode(NodeRef.self, forKey: .target)
            )
        case "releaseHostOverride":
            self = .releaseHostOverride(
                editId: try c.decode(String.self, forKey: .editId),
                surfaceId: try c.decode(String.self, forKey: .surfaceId),
                target: try c.decode(NodeRef.self, forKey: .target)
            )
        case "commitWorkspaceTransaction":
            self = .commitWorkspaceTransaction(
                editId: try c.decode(String.self, forKey: .editId),
                txGroupId: try c.decode(String.self, forKey: .txGroupId),
                docGeneration: try c.decode(UInt64.self, forKey: .docGeneration),
                surfaceId: try c.decode(String.self, forKey: .surfaceId),
                target: try c.decode(NodeRef.self, forKey: .target),
                originValues: try c.decode([String: Double].self, forKey: .originValues),
                committedValues: try c.decode([String: Double].self, forKey: .committedValues)
            )
        default:
            throw DotworkDesignerError.codec("Unknown EditSessionEffect kind: \(kind)")
        }
    }
}

public struct EditSessionTransitionResult: Decodable, Equatable, Sendable {
    public var state: EditSessionState
    public var changed: Bool
    public var effects: [EditSessionEffect]
}

// MARK: - Strongly-Typed Phase 2B QuickFind Models

public struct QuickFindItemPayload: Codable, Equatable, Sendable {
    public var id: String
    public var kind: String
    public var name: String
    public var path: String
    public var subtitle: String?
    public var tokenValue: String?
    public var description: String?
    public var keywords: [String]
    public var buckets: [String]

    public init(
        id: String,
        kind: String,
        name: String,
        path: String,
        subtitle: String? = nil,
        tokenValue: String? = nil,
        description: String? = nil,
        keywords: [String] = [],
        buckets: [String] = []
    ) {
        self.id = id
        self.kind = kind
        self.name = name
        self.path = path
        self.subtitle = subtitle
        self.tokenValue = tokenValue
        self.description = description
        self.keywords = keywords
        self.buckets = buckets
    }
}

public struct QuickFindScoredHit: Codable, Equatable, Sendable {
    public var id: String
    public var score: Int
    public var matchedBucketLabel: String?
}

/// Pure, synchronous Swift 6 bridge to the shared Rust `dotwork-designer-core` engine.
/// Zero side effects, zero WebKit, identical behavior to Web Studio's WASM core.
public enum DotworkDesignerCore {
    private static func lastError() -> String {
        guard let cstr = dotwork_designer_last_error() else { return "Unknown DotworkDesignerFFI error." }
        let msg = String(cString: cstr)
        return msg.isEmpty ? "Unknown DotworkDesignerFFI error." : msg
    }

    private static func takeString(_ ptr: UnsafeMutablePointer<CChar>?) throws -> String {
        guard let ptr else {
            throw DotworkDesignerError.ffi(lastError())
        }
        defer { dotwork_designer_string_free(ptr) }
        return String(cString: ptr)
    }

    public static func transitionSelectionJSON(
        stateJSON: String,
        eventJSON: String,
        ctxJSON: String? = nil
    ) throws -> String {
        try stateJSON.withCString { cState in
            try eventJSON.withCString { cEvent in
                if let ctx = ctxJSON {
                    return try ctx.withCString { cCtx in
                        try takeString(dotwork_designer_transition_selection_json(cState, cEvent, cCtx))
                    }
                } else {
                    return try takeString(dotwork_designer_transition_selection_json(cState, cEvent, nil))
                }
            }
        }
    }

    public static func transitionSelection(
        current: SelectionState,
        entitySelected entityId: String?,
        ref: NodeRef? = nil,
        mode: String = "replace",
        context: SelectionContext? = nil
    ) throws -> SelectionTransitionResult {
        struct EntitySelectedPayload: Encodable {
            let type = "entitySelected"
            let entityId: String?
            let ref: NodeRef?
            let mode: String
        }
        let encoder = JSONEncoder()
        let stateStr = String(decoding: try encoder.encode(current), as: UTF8.self)
        let eventStr = String(
            decoding: try encoder.encode(EntitySelectedPayload(entityId: entityId, ref: ref, mode: mode)),
            as: UTF8.self
        )
        let ctxStr: String? = try context.map { String(decoding: try encoder.encode($0), as: UTF8.self) }
        let outJSON = try transitionSelectionJSON(stateJSON: stateStr, eventJSON: eventStr, ctxJSON: ctxStr)
        return try JSONDecoder().decode(SelectionTransitionResult.self, from: Data(outJSON.utf8))
    }

    public static func transitionSelectionUnwindOneLayer(
        current: SelectionState
    ) throws -> SelectionTransitionResult {
        let stateStr = String(decoding: try JSONEncoder().encode(current), as: UTF8.self)
        let outJSON = try transitionSelectionJSON(
            stateJSON: stateStr,
            eventJSON: #"{"type":"unwindOneLayer"}"#,
            ctxJSON: nil
        )
        return try JSONDecoder().decode(SelectionTransitionResult.self, from: Data(outJSON.utf8))
    }

    public static func decideEscapeJSON(_ ctxJSON: String) throws -> String {
        try ctxJSON.withCString { cCtx in
            try takeString(dotwork_designer_decide_escape_json(cCtx))
        }
    }

    public static func decideEscape(_ ctx: EscapeContext) throws -> EscapeDecision {
        let ctxStr = String(decoding: try JSONEncoder().encode(ctx), as: UTF8.self)
        let outJSON = try decideEscapeJSON(ctxStr)
        return try JSONDecoder().decode(EscapeDecision.self, from: Data(outJSON.utf8))
    }

    public static func transitionToolJSON(stateJSON: String, eventJSON: String) throws -> String {
        try stateJSON.withCString { cState in
            try eventJSON.withCString { cEvent in
                try takeString(dotwork_designer_transition_tool_json(cState, cEvent))
            }
        }
    }

    public static func validateHitFence(expected: HitFence, incoming: HitFence) throws -> Bool {
        let encoder = JSONEncoder()
        let expStr = String(decoding: try encoder.encode(expected), as: UTF8.self)
        let incStr = String(decoding: try encoder.encode(incoming), as: UTF8.self)
        let rc: Int32 = expStr.withCString { cExp in
            incStr.withCString { cInc in
                dotwork_designer_validate_hit_fence_json(cExp, cInc)
            }
        }
        if rc < 0 {
            throw DotworkDesignerError.ffi(lastError())
        }
        return rc == 1
    }

    // MARK: - Phase 2A: Strongly-Typed Portable EditSession

    public static func transitionEditSessionJSON(
        stateJSON: String,
        eventJSON: String
    ) throws -> String {
        try stateJSON.withCString { cState in
            try eventJSON.withCString { cEvent in
                try takeString(dotwork_designer_transition_edit_session_json(cState, cEvent))
            }
        }
    }

    public static func transitionEditSession(
        current: EditSessionState,
        event: EditSessionEvent
    ) throws -> EditSessionTransitionResult {
        let encoder = JSONEncoder()
        let stateStr = String(decoding: try encoder.encode(current), as: UTF8.self)
        let eventStr = String(decoding: try encoder.encode(event), as: UTF8.self)
        let outJSON = try transitionEditSessionJSON(stateJSON: stateStr, eventJSON: eventStr)
        return try JSONDecoder().decode(EditSessionTransitionResult.self, from: Data(outJSON.utf8))
    }

    // MARK: - Seam 2: Strongly-Typed Workspace Shell (workspace.rs)

    /// Raw FFI: `stateJSON` may be partial (`{}` = Rust `WorkspaceState::default()`).
    public static func transitionWorkspaceJSON(
        stateJSON: String,
        eventJSON: String
    ) throws -> String {
        try stateJSON.withCString { cState in
            try eventJSON.withCString { cEvent in
                try takeString(dotwork_designer_transition_workspace_json(cState, cEvent))
            }
        }
    }

    public static func transitionWorkspace(
        current: DesignerWorkspaceState,
        event: DesignerWorkspaceEvent
    ) throws -> DesignerWorkspaceResult {
        let encoder = JSONEncoder()
        let stateStr = String(decoding: try encoder.encode(current), as: UTF8.self)
        let eventStr = String(decoding: try encoder.encode(event), as: UTF8.self)
        let outJSON = try transitionWorkspaceJSON(stateJSON: stateStr, eventJSON: eventStr)
        return try JSONDecoder().decode(DesignerWorkspaceResult.self, from: Data(outJSON.utf8))
    }

    // MARK: - Phase 2B: Strongly-Typed Command Eligibility, Keymap & QuickFind

    public static func formatShortcutLabel(
        _ shortcut: String,
        isMac: Bool = true,
        hold: Bool = false
    ) throws -> String {
        try shortcut.withCString { cSpec in
            try takeString(
                dotwork_designer_format_shortcut_label(cSpec, isMac ? 1 : 0, hold ? 1 : 0)
            )
        }
    }

    public static func transitionKeymapJSON(
        activeHoldsJSON: String,
        commandsJSON: String,
        envJSON: String,
        eventJSON: String
    ) throws -> String {
        try activeHoldsJSON.withCString { cHolds in
            try commandsJSON.withCString { cCmds in
                try envJSON.withCString { cEnv in
                    try eventJSON.withCString { cEv in
                        try takeString(
                            dotwork_designer_transition_keymap_json(cHolds, cCmds, cEnv, cEv)
                        )
                    }
                }
            }
        }
    }

    public static func searchQuickFindJSON(
        itemsJSON: String,
        query: String
    ) throws -> String {
        try itemsJSON.withCString { cItems in
            try query.withCString { cQuery in
                try takeString(dotwork_designer_search_quick_find_json(cItems, cQuery))
            }
        }
    }

    public static func searchQuickFind(
        items: [QuickFindItemPayload],
        query: String
    ) throws -> [QuickFindScoredHit] {
        let itemsStr = String(decoding: try JSONEncoder().encode(items), as: UTF8.self)
        let outJSON = try searchQuickFindJSON(itemsJSON: itemsStr, query: query)
        return try JSONDecoder().decode([QuickFindScoredHit].self, from: Data(outJSON.utf8))
    }

    // MARK: - Creative Exploration (Shared Rust Core, 100% Web <-> Apple Parity)

    public static func transitionExplorationJSON(
        stateJSON: String,
        eventJSON: String
    ) throws -> String {
        try stateJSON.withCString { cState in
            try eventJSON.withCString { cEvent in
                try takeString(dotwork_designer_transition_exploration_json(cState, cEvent))
            }
        }
    }

    public static func selectExplorationControlsJSON(stateJSON: String) throws -> String {
        try stateJSON.withCString { cState in
            try takeString(dotwork_designer_select_exploration_controls_json(cState))
        }
    }

    public static func buildExplorationStartRequestJSON(
        stateJSON: String,
        optionsJSON: String? = nil
    ) throws -> String {
        try stateJSON.withCString { cState in
            if let opts = optionsJSON {
                return try opts.withCString { cOpts in
                    try takeString(dotwork_designer_build_exploration_start_request_json(cState, cOpts))
                }
            } else {
                return try takeString(dotwork_designer_build_exploration_start_request_json(cState, nil))
            }
        }
    }

    public static func transitionExploration(
        state: ExplorationUiState,
        eventJSON: String
    ) throws -> ExplorationUiState {
        let stateStr = String(decoding: try JSONEncoder().encode(state), as: UTF8.self)
        let outJSON = try transitionExplorationJSON(stateJSON: stateStr, eventJSON: eventJSON)
        return try JSONDecoder().decode(ExplorationUiState.self, from: Data(outJSON.utf8))
    }

    public static func selectExplorationControls(
        state: ExplorationUiState
    ) throws -> ExplorationPartitionedControls {
        let stateStr = String(decoding: try JSONEncoder().encode(state), as: UTF8.self)
        let outJSON = try selectExplorationControlsJSON(stateJSON: stateStr)
        return try JSONDecoder().decode(ExplorationPartitionedControls.self, from: Data(outJSON.utf8))
    }

    public static func buildExplorationStartRequest(
        state: ExplorationUiState,
        optionsJSON: String? = nil
    ) throws -> ExplorationStartRequest? {
        let stateStr = String(decoding: try JSONEncoder().encode(state), as: UTF8.self)
        let outJSON = try buildExplorationStartRequestJSON(stateJSON: stateStr, optionsJSON: optionsJSON)
        if outJSON.trimmingCharacters(in: .whitespacesAndNewlines) == "null" {
            return nil
        }
        return try JSONDecoder().decode(ExplorationStartRequest.self, from: Data(outJSON.utf8))
    }
}
