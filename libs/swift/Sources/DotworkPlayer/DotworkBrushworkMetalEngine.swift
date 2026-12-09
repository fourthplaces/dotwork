import CDotworkPlayerFFI
import Foundation

/// Thin Apple Swift/Metal wrapper over the single-source Rust Brushwork engine (`dotwork-runtime`).
///
/// Zero duplicated simulation logic: choreography, articulated wingbeats, wave parallax, sky swirls,
/// and storyboard morphing all execute in Rust via `dotwork-player-ffi` (shared across Apple Metal,
/// Android GLES3, and Web WASM) and emit 32-byte instanced brushstroke records directly into
/// `DotworkPortableGpuRenderer`'s Naga-compiled Metal shaders. Zero `WebKit`.
public final class DotworkBrushworkMetalEngine: @unchecked Sendable {
    public static let instanceStrideBytes = 32

    public struct BrushworkFrameOutput: Sendable {
        public let instanceBytes: Data
        public let instanceCount: Int
        public let paramsUniforms: Data
        public let sceneIndex: Int
        public let sceneName: String
    }

    private let lock = NSLock()
    private var handle: OpaquePointer?

    public let sceneNames: [String]
    public let totalPaintingDots: Int

    private static func lastErrorMessage() -> String {
        guard let cstr = dotwork_player_last_error() else { return "Unknown Dotwork Brushwork FFI error." }
        let msg = String(cString: cstr)
        return msg.isEmpty ? "Unknown Dotwork Brushwork FFI error." : msg
    }

    public init(bookData: Data, maxInstances: Int = 65_536) throws {
        guard !bookData.isEmpty else {
            throw DotworkError.invalidBundle("Brushwork book.json is empty.")
        }
        let clampedMax = max(1024, maxInstances)
        let created: OpaquePointer? = bookData.withUnsafeBytes { raw in
            guard let base = raw.bindMemory(to: UInt8.self).baseAddress else { return nil }
            return dotwork_brushwork_create_from_json(base, raw.count, clampedMax)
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

    /// Zero-copy hot-path frame evaluation: steps the shared Rust engine and exposes its packed
    /// 32-byte brushstroke instance buffer and 32-byte params block as raw pointers directly into
    /// `body` (e.g. `DotworkPortableGpuRenderer.encodeFrame`) without copying into Swift `Data`.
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
            var zeroParams = [Float](repeating: 0, count: 8)
            return try zeroParams.withUnsafeBytes { pRaw in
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
            var zeroParams = [Float](repeating: 0, count: 8)
            return try zeroParams.withUnsafeBytes { pRaw in
                try body(UnsafeRawBufferPointer(start: nil, count: 0), 0, pRaw, 0, "")
            }
        }

        var byteLen: Int = 0
        let instPtr = dotwork_brushwork_instances_ptr(h, &byteLen)
        let instRaw = UnsafeRawBufferPointer(start: instPtr, count: instPtr != nil ? byteLen : 0)

        var floatCount: Int = 0
        let paramsPtr = dotwork_brushwork_params_ptr(h, &floatCount)
        let paramsByteLen = paramsPtr != nil ? floatCount * MemoryLayout<Float>.stride : 0
        let paramsRaw = UnsafeRawBufferPointer(start: paramsPtr, count: paramsByteLen)

        let sceneName = (sceneIndex >= 0 && sceneIndex < sceneNames.count) ? sceneNames[sceneIndex] : ""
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
                : Data(count: 32)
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
