import CDotworkPlayerFFI
import Foundation

/// Thin Apple Swift/Metal wrapper over the single-source Rust Brushwork engine (`dotwork-brushwork`).
///
/// Zero duplicated simulation logic: choreography, articulated wingbeats, wave parallax, sky swirls,
/// and storyboard morphing all execute in Rust via `dotwork-player-ffi` (shared across Apple Metal,
/// Android GLES3, and Web WASM) and emit 48-byte instanced brushstroke records directly into
/// `DotworkPortableGpuRenderer`'s Naga-compiled Metal shaders. Zero `WebKit`.
public final class DotworkBrushworkMetalEngine: @unchecked Sendable {
    public static var instanceStrideBytes: Int { Int(dotwork_brushwork_instance_stride_bytes()) }
    public static var paramsFloatCount: Int { Int(dotwork_brushwork_params_f32_count()) }
    /// Byte length of the exported params uniform block (`paramsFloatCount` × `Float`). Every
    /// fallback (no handle, failed step, missing params pointer) hands the renderer a zeroed block
    /// of exactly this length so the uniform binding never shrinks below what the shaders read.
    public static var paramsByteCount: Int { paramsFloatCount * MemoryLayout<Float>.size }

    private static func withZeroParams<R>(_ body: (UnsafeRawBufferPointer) throws -> R) rethrows -> R {
        let zeroParams = [Float](repeating: 0, count: paramsFloatCount)
        return try zeroParams.withUnsafeBytes(body)
    }

    public struct BrushworkFrameOutput: Sendable {
        public let instanceBytes: Data
        public let instanceCount: Int
        public let paramsUniforms: Data
        public let sceneIndex: Int
        public let sceneName: String
    }

    public struct EntityBounds: Sendable, Equatable {
        public let entityIndex: Int
        public let entityId: String
        public let visible: Bool
        public let minX: Float
        public let minY: Float
        public let maxX: Float
        public let maxY: Float
        public let depth: Float
        public let presence: Float

        public init(
            entityIndex: Int,
            entityId: String,
            visible: Bool,
            minX: Float,
            minY: Float,
            maxX: Float,
            maxY: Float,
            depth: Float,
            presence: Float
        ) {
            self.entityIndex = entityIndex
            self.entityId = entityId
            self.visible = visible
            self.minX = minX
            self.minY = minY
            self.maxX = maxX
            self.maxY = maxY
            self.depth = depth
            self.presence = presence
        }

        public var width: Float { max(0, maxX - minX) }
        public var height: Float { max(0, maxY - minY) }
        public var area: Float { width * height }
    }

    /// Allocation-free flat bounds value matching `DotworkBrushworkEntityBounds` (zero `String` copies).
    public struct RawEntityBounds: Sendable, Equatable {
        public let entityIndex: Int
        public let visible: Bool
        public let minX: Float
        public let minY: Float
        public let maxX: Float
        public let maxY: Float
        public let depth: Float
        public let presence: Float

        public init(
            entityIndex: Int,
            visible: Bool,
            minX: Float,
            minY: Float,
            maxX: Float,
            maxY: Float,
            depth: Float,
            presence: Float
        ) {
            self.entityIndex = entityIndex
            self.visible = visible
            self.minX = minX
            self.minY = minY
            self.maxX = maxX
            self.maxY = maxY
            self.depth = depth
            self.presence = presence
        }

        public var width: Float { max(0, maxX - minX) }
        public var height: Float { max(0, maxY - minY) }
        public var area: Float { width * height }
    }

    private let lock = NSLock()
    private var handle: OpaquePointer?

    public let sceneNames: [String]
    public let entityIds: [String]
    public let totalPaintingDots: Int

    private static func lastErrorMessage() -> String {
        guard let cstr = dotwork_player_last_error() else { return "Unknown Dotwork Brushwork FFI error." }
        let msg = String(cString: cstr)
        return msg.isEmpty ? "Unknown Dotwork Brushwork FFI error." : msg
    }

    public init(bookData: Data, assets: [String: Data] = [:], maxInstances: Int = 65_536) throws {
        guard !bookData.isEmpty else {
            throw DotworkError.invalidBundle("Brushwork book.json is empty.")
        }
        let clampedMax = max(1024, maxInstances)
        let created: OpaquePointer? = bookData.withUnsafeBytes { raw in
            guard let base = raw.bindMemory(to: UInt8.self).baseAddress else { return nil }
            if assets.isEmpty {
                return dotwork_brushwork_create_from_json(base, raw.count, clampedMax)
            }
            let pairs = Array(assets)
            let cKeys: [UnsafeMutablePointer<CChar>?] = pairs.map { strdup($0.key) }
            defer { for k in cKeys { if let k { free(k) } } }
            // Keep pinned byte copies alive for the duration of the FFI call.
            var buffers: [UnsafeMutableRawPointer?] = []
            buffers.reserveCapacity(pairs.count)
            defer { for b in buffers { if let b { free(b) } } }
            var entries: [DotworkAssetEntry] = []
            entries.reserveCapacity(pairs.count)
            for (idx, pair) in pairs.enumerated() {
                let len = pair.value.count
                let mem = len > 0 ? malloc(len) : nil
                if let mem, len > 0 {
                    pair.value.copyBytes(to: mem.assumingMemoryBound(to: UInt8.self), count: len)
                }
                buffers.append(mem)
                entries.append(
                    DotworkAssetEntry(
                        key: cKeys[idx],
                        bytes: mem?.assumingMemoryBound(to: UInt8.self),
                        len: len
                    )
                )
            }
            return entries.withUnsafeBufferPointer { buf in
                dotwork_brushwork_create_with_assets(base, raw.count, buf.baseAddress, buf.count, clampedMax)
            }
        }
        guard let created else {
            throw DotworkError.invalidBundle(Self.lastErrorMessage())
        }
        self.handle = created
        self.totalPaintingDots = Int(dotwork_brushwork_total_dots(created))

        if let cScenes = dotwork_brushwork_scenes_json(created) {
            defer { dotwork_player_string_free(cScenes) }
            let jsonStr = String(cString: cScenes)
            self.sceneNames = (try? JSONDecoder().decode([String].self, from: Data(jsonStr.utf8))) ?? []
        } else {
            self.sceneNames = []
        }

        if let cEntities = dotwork_brushwork_entities_json(created) {
            defer { dotwork_player_string_free(cEntities) }
            let jsonStr = String(cString: cEntities)
            self.entityIds = (try? JSONDecoder().decode([String].self, from: Data(jsonStr.utf8))) ?? []
        } else {
            self.entityIds = []
        }
    }

    /// Shared bundle-aware constructor: resolves the bundle's baked DWPT painting assets and uses
    /// its portable-GPU `maxInstances`. Use this everywhere a `DotworkBundle` is at hand so asset-backed
    /// paintings (`… references DWPT asset`) never fail for want of the archive's chunks.
    public convenience init(bundle: DotworkBundle, maxInstances: Int? = nil) throws {
        if bundle.requiresBrushworkJs {
            throw DotworkError.invalidBundle(
                "Brushwork bundle requires brushwork-js (uncovered image-only planes) and cannot run on native Metal."
            )
        }
        guard let bookData = bundle.brushworkBookJSON else {
            throw DotworkError.invalidBundle("Brushwork bundle has no book.json.")
        }
        try self.init(
            bookData: bookData,
            assets: Self.brushworkAssets(in: bundle),
            maxInstances: maxInstances ?? bundle.portableGpuSpec?.maxInstances ?? 65_536
        )
    }

    /// Baked DWPT painting assets keyed by their manifest key (`baked.assets[key].chunk` ends in `.dwpt`).
    static func brushworkAssets(in bundle: DotworkBundle) -> [String: Data] {
        var assets: [String: Data] = [:]
        for (key, chunk) in bundle.assetChunks where chunk.hasSuffix(".dwpt") {
            if let data = bundle.assetData(forKey: key) {
                assets[key] = data
            }
        }
        return assets
    }

    deinit {
        if let h = handle {
            dotwork_brushwork_destroy(h)
            handle = nil
        }
    }

    /// Updates interactive pointer / touch wind-wake coordinates in normalized `[0...1]` viewport space.
    public func setPointer(x: Double, y: Double, active: Bool, down: Bool) {
        lock.lock()
        defer { lock.unlock() }
        guard let h = handle else { return }
        dotwork_brushwork_set_pointer(h, x, y, active, down)
    }

    /// Copies same-frame evaluated viewport-pixel bounds into a pre-reserved reusable buffer with
    /// zero heap allocations and zero `String` copies at 120Hz steady state.
    public func copyLatestRawEntityBounds(into buffer: inout [RawEntityBounds]) {
        lock.lock()
        defer { lock.unlock() }
        buffer.removeAll(keepingCapacity: true)
        guard let h = handle else { return }
        var count: Int = 0
        guard let ptr = dotwork_brushwork_entity_bounds_ptr(h, &count), count > 0 else {
            return
        }
        if buffer.capacity < count {
            buffer.reserveCapacity(count)
        }
        let buf = UnsafeBufferPointer(start: ptr, count: count)
        for item in buf {
            buffer.append(
                RawEntityBounds(
                    entityIndex: Int(item.entity_index),
                    visible: item.visible != 0,
                    minX: item.min_x,
                    minY: item.min_y,
                    maxX: item.max_x,
                    maxY: item.max_y,
                    depth: item.depth,
                    presence: item.presence
                )
            )
        }
    }

    /// Reads the same-frame evaluated viewport-pixel bounds for all entities from the latest `step`
    /// via zero-copy C-ABI pointer traversal.
    public func latestEntityBounds() -> [EntityBounds] {
        lock.lock()
        defer { lock.unlock() }
        guard let h = handle else { return [] }
        var count: Int = 0
        guard let ptr = dotwork_brushwork_entity_bounds_ptr(h, &count), count > 0 else {
            return []
        }
        let buf = UnsafeBufferPointer(start: ptr, count: count)
        var result: [EntityBounds] = []
        result.reserveCapacity(count)
        for item in buf {
            let idx = Int(item.entity_index)
            let eid = (idx >= 0 && idx < entityIds.count) ? entityIds[idx] : "entity-\(idx)"
            result.append(
                EntityBounds(
                    entityIndex: idx,
                    entityId: eid,
                    visible: item.visible != 0,
                    minX: item.min_x,
                    minY: item.min_y,
                    maxX: item.max_x,
                    maxY: item.max_y,
                    depth: item.depth,
                    presence: item.presence
                )
            )
        }
        return result
    }

    /// Applies a reversible temporary per-entity parameter override (zero heap allocations, non-destructive).
    @discardableResult
    public func setEntityOverride(
        entityId: String,
        scale: Float = 1.0,
        alpha: Float = 1.0,
        offsetX: Float = 0.0,
        offsetY: Float = 0.0
    ) -> Bool {
        guard let idx = entityIds.firstIndex(of: entityId) else { return false }
        lock.lock()
        defer { lock.unlock() }
        guard let h = handle else { return false }
        return dotwork_brushwork_set_entity_override(h, idx, scale, alpha, offsetX, offsetY) == 0
    }

    /// Clears a temporary per-entity override, immediately restoring authored scene values.
    @discardableResult
    public func clearEntityOverride(entityId: String) -> Bool {
        guard let idx = entityIds.firstIndex(of: entityId) else { return false }
        lock.lock()
        defer { lock.unlock() }
        guard let h = handle else { return false }
        return dotwork_brushwork_clear_entity_override(h, idx) == 0
    }

    /// Exact curved-stroke capsule picking in viewport pixel coordinates via shared Rust runtime.
    public func pickEntity(x: Float, y: Float, tolerance: Float = 4.0) -> String? {
        lock.lock()
        defer { lock.unlock() }
        guard let h = handle else { return nil }
        let idx = Int(dotwork_brushwork_pick_entity(h, x, y, tolerance))
        guard idx >= 0 && idx < entityIds.count else { return nil }
        return entityIds[idx]
    }

    @discardableResult
    public func setTransition(mode: String, strength: Double, fade: Double, seed: UInt32) -> Bool {
        lock.lock()
        defer { lock.unlock() }
        guard let h = handle else { return false }
        return mode.withCString { cMode in
            dotwork_brushwork_set_transition(h, cMode, strength, fade, seed)
        }
    }

    public func transitionDuration(from: Int, to: Int) -> Double {
        lock.lock()
        defer { lock.unlock() }
        guard let h = handle, from >= 0, to >= 0 else { return 0.0 }
        return dotwork_brushwork_transition_duration(h, from, to)
    }

    public func setStrokeControls(life: Float, length: Float, size: Float) {
        lock.lock()
        defer { lock.unlock() }
        guard let h = handle else { return }
        dotwork_brushwork_set_stroke_controls(h, life, length, size)
    }

    @discardableResult
    public func setSwirl(scene: Int, entityId: String, arrowIndex: Int, speed: Double, width: Double, time: Double) -> Bool {
        lock.lock()
        defer { lock.unlock() }
        guard let h = handle, scene >= 0, arrowIndex >= 0 else { return false }
        return entityId.withCString { cId in
            dotwork_brushwork_set_swirl(h, scene, cId, arrowIndex, speed, width, time)
        }
    }

    /// Clears all active temporary per-entity overrides.
    public func clearAllEntityOverrides() {
        lock.lock()
        defer { lock.unlock() }
        guard let h = handle else { return }
        dotwork_brushwork_clear_all_entity_overrides(h)
    }

    /// Overrides a palette role color (e.g. `"ink"`, `"accent"`) or clears it when `hex` is `nil`.
    @discardableResult
    public func setRoleOverride(role: String, hex: String?) -> Bool {
        lock.lock()
        defer { lock.unlock() }
        guard let h = handle else { return false }
        return role.withCString { cRole in
            if let hex {
                return hex.withCString { cHex in
                    dotwork_brushwork_set_role_override(h, cRole, cHex)
                }
            }
            return dotwork_brushwork_set_role_override(h, cRole, nil)
        }
    }

    /// Clears all palette role color overrides, restoring authored book colors.
    public func clearRoleOverrides() {
        lock.lock()
        defer { lock.unlock() }
        guard let h = handle else { return }
        dotwork_brushwork_clear_role_overrides(h)
    }

    /// Transactionally applies a JSON preview patch (`look`, `roles`, `entities`) onto the live engine.
    @discardableResult
    public func applyPreviewPatchJSON(_ data: Data) -> Bool {
        lock.lock()
        defer { lock.unlock() }
        guard let h = handle, !data.isEmpty else { return false }
        return data.withUnsafeBytes { raw in
            guard let base = raw.bindMemory(to: UInt8.self).baseAddress else { return false }
            return dotwork_brushwork_apply_preview_patch_json(h, base, raw.count)
        }
    }

    /// Clears all preview patches (`look`, `roles`, `entities`), restoring exact authored book state.
    public func clearPreviewPatch() {
        lock.lock()
        defer { lock.unlock() }
        guard let h = handle else { return }
        dotwork_brushwork_clear_preview_patch(h)
    }

    /// Zero-copy hot-path frame evaluation: steps the shared Rust engine and exposes its packed
    /// brushstroke instance buffer (`instanceStrideBytes` per stroke) and params block
    /// (`paramsByteCount` bytes, zeroed on any fallback) as raw pointers directly into `body`
    /// (e.g. `DotworkPortableGpuRenderer.encodeFrame`) without copying into Swift `Data`.
    public func withSteppedFrame<R>(
        time: Double,
        dt: Double,
        width: Double,
        height: Double,
        sceneId: String? = nil,
        storyboard: Double? = nil,
        calm: Bool = false,
        _ body: (
            _ instances: UnsafeRawBufferPointer,
            _ instanceCount: Int,
            _ params: UnsafeRawBufferPointer,
            _ sceneIndex: Int,
            _ sceneName: String
        ) throws -> R
    ) rethrows -> R {
        lock.lock()
        defer { lock.unlock() }

        guard let h = handle else {
            return try Self.withZeroParams { pRaw in
                try body(UnsafeRawBufferPointer(start: nil, count: 0), 0, pRaw, 0, "")
            }
        }

        var instanceCount: Int = 0
        var sceneIndex: Int = 0
        let hasStoryboard = storyboard != nil
        let sbValue = storyboard ?? 0.0

        let rc: Int32
        if let sid = sceneId {
            rc = sid.withCString { cScene in
                dotwork_brushwork_step(
                    h,
                    time,
                    dt,
                    width,
                    height,
                    cScene,
                    hasStoryboard,
                    sbValue,
                    calm,
                    &instanceCount,
                    &sceneIndex
                )
            }
        } else {
            rc = dotwork_brushwork_step(
                h,
                time,
                dt,
                width,
                height,
                nil,
                hasStoryboard,
                sbValue,
                calm,
                &instanceCount,
                &sceneIndex
            )
        }

        guard rc == 0 else {
            return try Self.withZeroParams { pRaw in
                try body(UnsafeRawBufferPointer(start: nil, count: 0), 0, pRaw, 0, "")
            }
        }

        var byteLen: Int = 0
        let instPtr = dotwork_brushwork_instances_ptr(h, &byteLen)
        let instRaw = UnsafeRawBufferPointer(start: instPtr, count: instPtr != nil ? byteLen : 0)

        let sceneName = (sceneIndex >= 0 && sceneIndex < sceneNames.count) ? sceneNames[sceneIndex] : ""

        var floatCount: Int = 0
        guard let paramsPtr = dotwork_brushwork_params_ptr(h, &floatCount), floatCount > 0 else {
            return try Self.withZeroParams { pRaw in
                try body(instRaw, instanceCount, pRaw, sceneIndex, sceneName)
            }
        }
        let paramsRaw = UnsafeRawBufferPointer(
            start: UnsafeRawPointer(paramsPtr),
            count: floatCount * MemoryLayout<Float>.size
        )
        return try body(instRaw, instanceCount, paramsRaw, sceneIndex, sceneName)
    }

    /// Evaluates one frame in the shared Rust engine and returns owned `Data` copies (convenience API).
    public func step(
        time: Double,
        dt: Double,
        width: Double,
        height: Double,
        sceneId: String? = nil,
        storyboard: Double? = nil,
        calm: Bool = false
    ) -> BrushworkFrameOutput {
        withSteppedFrame(
            time: time,
            dt: dt,
            width: width,
            height: height,
            sceneId: sceneId,
            storyboard: storyboard,
            calm: calm
        ) { instRaw, count, paramsRaw, sceneIdx, sceneName in
            let instData = (instRaw.baseAddress != nil && instRaw.count > 0)
                ? Data(bytes: instRaw.baseAddress!, count: instRaw.count)
                : Data()
            let paramsData = (paramsRaw.baseAddress != nil && paramsRaw.count > 0)
                ? Data(bytes: paramsRaw.baseAddress!, count: paramsRaw.count)
                : Data(count: Self.paramsByteCount)
            return BrushworkFrameOutput(
                instanceBytes: instData,
                instanceCount: count,
                paramsUniforms: paramsData,
                sceneIndex: sceneIdx,
                sceneName: sceneName
            )
        }
    }
}
