import CoreGraphics
import DotworkPlayer
import Foundation

/// Pure-Metal Brushwork authoring surface adapter living OUTSIDE consumer `DotworkPlayer`
/// (preserving Wall 15b & Wall 15d — zero WebKit).
///
/// Architectural guarantees:
/// - **Zero per-frame allocations at 120Hz:** reuses a pre-reserved flat `[RawEntityBounds]` buffer
///   (zero `String` copies during `stepAndEncode`), resolving entity IDs lazily on hit-test / overlay lookup.
/// - **Clean 2-layer override authority:** composes `committedOverrides[entityId]` (persistent edits)
///   and `ephemeralOverrides[entityId]` (live preview) in one single place, so cancelling a second edit
///   automatically restores the prior committed params without any external caller touching `engine`.
/// - **Thread-safe (`NSLock`):** safe across 120Hz Metal render thread and `@MainActor` SwiftUI.
public final class BrushworkAuthoringAdapter: @unchecked Sendable {
    public struct ActiveOverride: Equatable, Sendable {
        public let editId: String
        public let entityId: String
        public let params: BrushworkEntityParams
    }

    public struct SelectionOverlay: Equatable, Sendable {
        public let ref: NodeRef
        public let rect: CGRect
        public let frameIndex: Int
    }

    public let engine: DotworkBrushworkMetalEngine
    public let surfaceId: String

    private let lock = NSLock()
    private let entityIds: [String]
    private let entityIndexById: [String: Int]

    private var frameCounter: Int = 0
    private var rawBoundsBuffer: [DotworkBrushworkMetalEngine.RawEntityBounds]
    private var latestViewport: CGSize = .zero

    // Clean 2-layer override composition: ephemeral preview overlays committed document values.
    private var committedOverrides: [String: BrushworkEntityParams] = [:]
    private var ephemeralOverrides: [String: ActiveOverride] = [:]

    public init(engine: DotworkBrushworkMetalEngine, surfaceId: String = "main") {
        self.engine = engine
        self.surfaceId = surfaceId
        self.entityIds = engine.entityIds
        var indexMap: [String: Int] = [:]
        indexMap.reserveCapacity(engine.entityIds.count)
        for (idx, eid) in engine.entityIds.enumerated() {
            indexMap[eid] = idx
        }
        self.entityIndexById = indexMap
        var buf: [DotworkBrushworkMetalEngine.RawEntityBounds] = []
        buf.reserveCapacity(engine.entityIds.count)
        self.rawBoundsBuffer = buf
    }

    public var currentOverride: ActiveOverride? {
        lock.withLock { ephemeralOverrides.values.first }
    }

    /// Steps one Brushwork frame, forwards packed 32-byte Metal instance buffers directly to `encode`,
    /// and copies flat evaluated entity bounds into the pre-reserved buffer with zero heap allocations.
    public func stepAndEncode<R>(
        time: Double,
        dt: Double,
        viewportSize: CGSize,
        sceneId: String? = nil,
        storyboard: Double? = nil,
        calm: Bool = false,
        _ encode: (
            _ instances: UnsafeRawBufferPointer,
            _ instanceCount: Int,
            _ params: UnsafeRawBufferPointer,
            _ sceneIndex: Int,
            _ sceneName: String
        ) throws -> R
    ) rethrows -> R {
        let out = try engine.withSteppedFrame(
            time: time,
            dt: dt,
            width: Double(viewportSize.width),
            height: Double(viewportSize.height),
            sceneId: sceneId,
            storyboard: storyboard,
            calm: calm,
            encode
        )
        lock.withLock {
            frameCounter += 1
            latestViewport = viewportSize
            engine.copyLatestRawEntityBounds(into: &rawBoundsBuffer)
        }
        return out
    }

    public func bounds(forEntityId entityId: String) -> DotworkBrushworkMetalEngine.EntityBounds? {
        guard let targetIdx = entityIndexById[entityId] else { return nil }
        return lock.withLock {
            guard let raw = rawBoundsBuffer.first(where: { $0.entityIndex == targetIdx && $0.visible }) else {
                return nil
            }
            return DotworkBrushworkMetalEngine.EntityBounds(
                entityIndex: raw.entityIndex,
                entityId: entityId,
                visible: raw.visible,
                minX: raw.minX,
                minY: raw.minY,
                maxX: raw.maxX,
                maxY: raw.maxY,
                depth: raw.depth,
                presence: raw.presence
            )
        }
    }

    /// Engine-owned foreground-first hit-testing in viewport pixel coordinates,
    /// delegating directly to Rust `pick_entity` for exact curved brushstroke capsule picking,
    /// returning a canonical `NodeRef` ready for `DotworkDesignerCore.transitionSelection`.
    public func hitTest(at viewportPoint: CGPoint) -> NodeRef? {
        let px = Float(viewportPoint.x)
        let py = Float(viewportPoint.y)

        if let eid = engine.pickEntity(x: px, y: py, tolerance: 4.0) {
            return NodeRef(
                targetId: "dotwork/brushwork",
                surfaceId: surfaceId,
                mountPath: [],
                runtimeId: eid,
                virtId: eid
            )
        }

        let bestIndex: Int? = lock.withLock {
            let vpArea = max(1.0, Float(latestViewport.width * latestViewport.height))
            var bestIdx: Int?
            var bestArea: Float = .greatestFiniteMagnitude
            var bestIsBackdrop = true

            for b in rawBoundsBuffer where b.visible && b.width > 0 && b.height > 0 {
                guard px >= b.minX && px <= b.maxX && py >= b.minY && py <= b.maxY else { continue }
                let areaRatio = b.area / vpArea
                let isBackdrop = areaRatio > 0.68 && b.depth > 0.05
                if bestIdx == nil
                    || (!isBackdrop && bestIsBackdrop)
                    || (isBackdrop == bestIsBackdrop && b.area < bestArea) {
                    bestIdx = b.entityIndex
                    bestArea = b.area
                    bestIsBackdrop = isBackdrop
                }
            }
            return bestIsBackdrop ? nil : bestIdx
        }

        guard let idx = bestIndex, idx >= 0 && idx < entityIds.count else { return nil }
        let eid = entityIds[idx]
        return NodeRef(
            targetId: "dotwork/brushwork",
            surfaceId: surfaceId,
            mountPath: [],
            runtimeId: eid,
            virtId: eid
        )
    }

    /// Computes the live viewport-pixel selection overlay rect for the active `SelectionState`.
    public func selectionOverlay(for selection: SelectionState) -> SelectionOverlay? {
        guard let eid = selection.entityId, let targetIdx = entityIndexById[eid] else { return nil }
        let (maybeRaw, frameIdx): (DotworkBrushworkMetalEngine.RawEntityBounds?, Int) = lock.withLock {
            (rawBoundsBuffer.first { $0.entityIndex == targetIdx && $0.visible }, frameCounter)
        }
        guard let b = maybeRaw else { return nil }
        let ref = selection.selectedRef ?? NodeRef(
            targetId: "dotwork/brushwork",
            surfaceId: surfaceId,
            mountPath: [],
            runtimeId: eid,
            virtId: eid
        )
        return SelectionOverlay(
            ref: ref,
            rect: CGRect(
                x: CGFloat(b.minX),
                y: CGFloat(b.minY),
                width: CGFloat(b.width),
                height: CGFloat(b.height)
            ),
            frameIndex: frameIdx
        )
    }

    // MARK: - Two-Layer Reversible Overrides (Ephemeral Preview over Committed Document)

    /// Applies an ephemeral live preview override without disturbing committed parameters.
    @discardableResult
    public func beginOrUpdateTempOverride(
        editId: String,
        entityId: String,
        scale: Float = 1.0,
        alpha: Float = 1.0,
        offsetX: Float = 0.0,
        offsetY: Float = 0.0
    ) -> Bool {
        guard entityIndexById[entityId] != nil else { return false }
        let params = BrushworkEntityParams(scale: scale, alpha: alpha, offsetX: offsetX, offsetY: offsetY)
        lock.withLock {
            ephemeralOverrides[entityId] = ActiveOverride(editId: editId, entityId: entityId, params: params)
            syncEffectiveOverrideLocked(for: entityId)
        }
        return true
    }

    /// Cancels ephemeral preview override(s), automatically restoring prior committed params or authored defaults.
    public func cancelTempOverride(entityId: String? = nil) {
        lock.withLock {
            if let eid = entityId {
                if ephemeralOverrides.removeValue(forKey: eid) != nil {
                    syncEffectiveOverrideLocked(for: eid)
                }
            } else {
                let affected = Array(ephemeralOverrides.keys)
                ephemeralOverrides.removeAll()
                for eid in affected {
                    syncEffectiveOverrideLocked(for: eid)
                }
            }
        }
    }

    /// Resets committed & ephemeral overrides for `entityId` back to authored Brushwork scene values.
    public func resetEntityOverrides(entityId: String) {
        lock.withLock {
            ephemeralOverrides.removeValue(forKey: entityId)
            committedOverrides.removeValue(forKey: entityId)
            syncEffectiveOverrideLocked(for: entityId)
        }
    }

    /// Executes a strongly-typed Phase 2A `EditSessionEffect` emitted by `dotwork-designer-core`.
    public func applyEditSessionEffect(_ effect: EditSessionEffect) {
        switch effect {
        case .applyHostOverride(let editId, _, let target, let values):
            let params = BrushworkEntityParams.fromNumericMap(values)
            beginOrUpdateTempOverride(
                editId: editId,
                entityId: target.primaryId,
                scale: params.scale,
                alpha: params.alpha,
                offsetX: params.offsetX,
                offsetY: params.offsetY
            )
        case .revertHostOverride(_, _, let target):
            cancelTempOverride(entityId: target.primaryId)
        case .releaseHostOverride(_, _, let target):
            cancelTempOverride(entityId: target.primaryId)
        case .commitWorkspaceTransaction(_, _, _, _, let target, _, let committedValues):
            let eid = target.primaryId
            let params = BrushworkEntityParams.fromNumericMap(committedValues)
            lock.withLock {
                committedOverrides[eid] = params
                ephemeralOverrides.removeValue(forKey: eid)
                syncEffectiveOverrideLocked(for: eid)
            }
        }
    }

    private func syncEffectiveOverrideLocked(for entityId: String) {
        let effective = ephemeralOverrides[entityId]?.params ?? committedOverrides[entityId]
        if let p = effective {
            engine.setEntityOverride(
                entityId: entityId,
                scale: p.scale,
                alpha: p.alpha,
                offsetX: p.offsetX,
                offsetY: p.offsetY
            )
        } else {
            engine.clearEntityOverride(entityId: entityId)
        }
    }
}
