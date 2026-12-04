import CDotworkPlayerFFI
import Foundation

public struct DotworkFramePlanInfo: Sendable {
    public let arenaLength: Int
    public let passCount: Int
    public let passes: [DotworkPassInfo]
}

public struct DotworkPassFrameResult: Sendable {
    public let paramsChanged: Bool
    public let feedbackClear: Bool
    public let feedbackWarmupFrames: Int
    public let feedbackResample: Bool
    public let widthPixels: Int
    public let heightPixels: Int
}

/// Loader-agnostic native Dotwork player session wrapping `dotwork-player-ffi`.
/// Thread-safe via internal lock; zero heap allocations on `evalFrame(into:flags:)`.
public final class DotworkSession: @unchecked Sendable {
    private let lock = NSLock()
    private var handle: OpaquePointer?
    private let assetResolver: (@Sendable (String) -> Data?)?

    public let interface: DotworkInterface
    public let media: [DotworkMediaAsset]
    public let posterData: Data?

    private static func lastErrorMessage() -> String {
        guard let cstr = dotwork_player_last_error() else { return "Unknown Dotwork FFI error." }
        let msg = String(cString: cstr)
        return msg.isEmpty ? "Unknown Dotwork FFI error." : msg
    }

    private static func takeString(_ ptr: UnsafeMutablePointer<CChar>?) throws -> String {
        guard let ptr else {
            throw DotworkError.ffi(lastErrorMessage())
        }
        defer { dotwork_player_string_free(ptr) }
        return String(cString: ptr)
    }

    public static func preflight(bundleJSON: Data) throws -> DotworkPreflight {
        let jsonStr: String = try bundleJSON.withUnsafeBytes { raw in
            guard let base = raw.bindMemory(to: UInt8.self).baseAddress else {
                throw DotworkError.invalidBundle("Empty bundle JSON.")
            }
            return try takeString(dotwork_player_preflight_json(base, raw.count))
        }
        return try JSONDecoder().decode(DotworkPreflight.self, from: Data(jsonStr.utf8))
    }

    /// Loader-agnostic core initializer. Hosts that load `.dotwork` from custom stores,
    /// progressive chunks, or bundles pass `bundleJSON` and an optional `assetResolver`.
    public init(
        bundleJSON: Data,
        assetResolver: (@Sendable (String) -> Data?)? = nil,
        posterData: Data? = nil,
        options: DotworkOptions = .init()
    ) throws {
        self.assetResolver = assetResolver
        self.posterData = posterData

        let optsData = try JSONEncoder().encode(options)
        let optsStr = String(decoding: optsData, as: UTF8.self)

        let created: OpaquePointer? = bundleJSON.withUnsafeBytes { raw in
            guard let base = raw.bindMemory(to: UInt8.self).baseAddress else { return nil }
            return optsStr.withCString { cOpts in
                dotwork_player_create_from_json(base, raw.count, cOpts)
            }
        }
        guard let created else {
            throw DotworkError.invalidBundle(Self.lastErrorMessage())
        }
        self.handle = created

        let ifaceStr = try Self.takeString(dotwork_player_interface_json(created))
        self.interface = try JSONDecoder().decode(DotworkInterface.self, from: Data(ifaceStr.utf8))

        struct MediaEnvelope: Codable { let assets: [DotworkMediaAsset] }
        let mediaStr = try Self.takeString(dotwork_player_media_json(created))
        let envelope = try JSONDecoder().decode(MediaEnvelope.self, from: Data(mediaStr.utf8))
        self.media = envelope.assets
    }

    /// Convenience initializer from a loaded JSON or ZIP `DotworkBundle`.
    public convenience init(bundle: DotworkBundle, options: DotworkOptions = .init()) throws {
        try self.init(
            bundleJSON: bundle.bundleJSON,
            assetResolver: { key in bundle.assetData(forKey: key) },
            posterData: bundle.posterData,
            options: options
        )
    }

    deinit {
        if let h = handle {
            dotwork_player_destroy(h)
            handle = nil
        }
    }

    public func assetData(forKey key: String) -> Data? {
        assetResolver?(key)
    }

    public func passes() throws -> [DotworkPassInfo] {
        lock.lock()
        defer { lock.unlock() }
        guard let h = handle else { throw DotworkError.ffi("Session destroyed.") }
        let str = try Self.takeString(dotwork_player_passes_json(h))
        return try JSONDecoder().decode(DotworkPassesResponse.self, from: Data(str.utf8)).passes
    }

    @discardableResult
    public func openFramePlan(ySign: Float = -1.0, alignment: Int = 256) throws -> DotworkFramePlanInfo {
        lock.lock()
        defer { lock.unlock() }
        guard let h = handle else { throw DotworkError.ffi("Session destroyed.") }
        var arenaLen: Int = 0
        var passCount: Int = 0
        let rc = dotwork_player_open_frame_plan(h, ySign, alignment, &arenaLen, &passCount)
        guard rc == 0 else {
            throw DotworkError.ffi(Self.lastErrorMessage())
        }
        let str = try Self.takeString(dotwork_player_passes_json(h))
        let decoded = try JSONDecoder().decode(DotworkPassesResponse.self, from: Data(str.utf8))
        return DotworkFramePlanInfo(arenaLength: arenaLen, passCount: passCount, passes: decoded.passes)
    }

    /// Zero-allocation hot-path frame evaluation directly into a caller-owned uniform arena (e.g. `MTLBuffer.contents()`).
    /// Returns the recommended target frame rate in Hz (`0` = idle, `60` = ambient, `120` = interactive).
    public func evalFrame(
        into arena: UnsafeMutableRawBufferPointer,
        flags: UnsafeMutableBufferPointer<DotworkPassFrameFlags>
    ) throws -> UInt32 {
        lock.lock()
        defer { lock.unlock() }
        guard let h = handle else { throw DotworkError.ffi("Session destroyed.") }
        var hz: UInt32 = 0
        let ptr = arena.baseAddress?.assumingMemoryBound(to: UInt8.self)
        let rc = dotwork_player_eval_frame_into(
            h,
            ptr,
            arena.count,
            flags.baseAddress,
            flags.count,
            &hz
        )
        guard rc == 0 else {
            throw DotworkError.ffi(Self.lastErrorMessage())
        }
        return hz
    }

    // MARK: - Controls

    public func setParam(_ id: String, value: DotworkValue) throws {
        let data = try JSONEncoder().encode(value)
        let json = String(decoding: data, as: UTF8.self)
        lock.lock()
        defer { lock.unlock() }
        guard let h = handle else { throw DotworkError.ffi("Session destroyed.") }
        let rc = id.withCString { cid in
            json.withCString { cval in
                dotwork_player_set_param_json(h, cid, cval)
            }
        }
        guard rc == 0 else { throw DotworkError.ffi(Self.lastErrorMessage()) }
    }

    public func setParam(_ id: String, number: Double) throws {
        try setParam(id, value: .number(number))
    }

    public func setParam(_ id: String, string: String) throws {
        try setParam(id, value: .string(string))
    }

    public func setParam(_ id: String, bool: Bool) throws {
        try setParam(id, value: .bool(bool))
    }

    public func clearParam(_ id: String) throws {
        lock.lock()
        defer { lock.unlock() }
        guard let h = handle else { throw DotworkError.ffi("Session destroyed.") }
        let rc = id.withCString { dotwork_player_clear_param(h, $0) }
        guard rc == 0 else { throw DotworkError.ffi(Self.lastErrorMessage()) }
    }

    public func setRole(_ role: String, hex: String) throws {
        lock.lock()
        defer { lock.unlock() }
        guard let h = handle else { throw DotworkError.ffi("Session destroyed.") }
        let rc = role.withCString { cr in
            hex.withCString { ch in
                dotwork_player_set_role(h, cr, ch)
            }
        }
        guard rc == 0 else { throw DotworkError.ffi(Self.lastErrorMessage()) }
    }

    public func goToScene(_ sceneId: String, transition: DotworkTransition? = nil) throws {
        lock.lock()
        defer { lock.unlock() }
        guard let h = handle else { throw DotworkError.ffi("Session destroyed.") }
        let rc: Int32 = sceneId.withCString { cid in
            if let t = transition {
                return t.toJSONString().withCString { ct in
                    dotwork_player_go_to_scene_json(h, cid, ct)
                }
            } else {
                return dotwork_player_go_to_scene_json(h, cid, nil)
            }
        }
        guard rc == 0 else { throw DotworkError.ffi(Self.lastErrorMessage()) }
    }

    public func setStates(_ pins: [String: String]) throws {
        let data = try JSONEncoder().encode(pins)
        let json = String(decoding: data, as: UTF8.self)
        lock.lock()
        defer { lock.unlock() }
        guard let h = handle else { throw DotworkError.ffi("Session destroyed.") }
        let rc = json.withCString { dotwork_player_set_states_json(h, $0) }
        guard rc == 0 else { throw DotworkError.ffi(Self.lastErrorMessage()) }
    }

    public func setDriver(_ id: String, value: Double) throws {
        lock.lock()
        defer { lock.unlock() }
        guard let h = handle else { throw DotworkError.ffi("Session destroyed.") }
        let rc = id.withCString { dotwork_player_set_driver(h, $0, value) }
        guard rc == 0 else { throw DotworkError.ffi(Self.lastErrorMessage()) }
    }

    public func fireCue(_ id: String) throws {
        lock.lock()
        defer { lock.unlock() }
        guard let h = handle else { throw DotworkError.ffi("Session destroyed.") }
        let rc = id.withCString { dotwork_player_fire_cue(h, $0) }
        guard rc == 0 else { throw DotworkError.ffi(Self.lastErrorMessage()) }
    }

    public func roll(seed: String? = nil, mode: String = "sweet_only") throws -> DotworkRollResult {
        lock.lock()
        defer { lock.unlock() }
        guard let h = handle else { throw DotworkError.ffi("Session destroyed.") }
        let str: String = try mode.withCString { cmode in
            if let s = seed {
                return try s.withCString { cseed in
                    try Self.takeString(dotwork_player_roll_json(h, cseed, cmode))
                }
            } else {
                return try Self.takeString(dotwork_player_roll_json(h, nil, cmode))
            }
        }
        return try JSONDecoder().decode(DotworkRollResult.self, from: Data(str.utf8))
    }

    public func takeEvents() throws -> [DotworkEvent] {
        lock.lock()
        defer { lock.unlock() }
        guard let h = handle else { throw DotworkError.ffi("Session destroyed.") }
        let str = try Self.takeString(dotwork_player_take_events_json(h))
        return try JSONDecoder().decode([DotworkEvent].self, from: Data(str.utf8))
    }

    // MARK: - Surface & Clock

    public func setSurface(widthPoints: Double, heightPoints: Double, scale: Double, mmPerPoint: Double? = nil) {
        lock.lock()
        defer { lock.unlock() }
        guard let h = handle else { return }
        dotwork_player_set_surface(h, widthPoints, heightPoints, scale, mmPerPoint ?? -1.0)
    }

    public func advance(dt: Double) {
        lock.lock()
        defer { lock.unlock() }
        guard let h = handle else { return }
        dotwork_player_advance(h, dt)
    }

    public func setTime(_ secs: Double) {
        lock.lock()
        defer { lock.unlock() }
        guard let h = handle else { return }
        dotwork_player_set_time(h, secs)
    }

    public func setPlaying(_ playing: Bool) {
        lock.lock()
        defer { lock.unlock() }
        guard let h = handle else { return }
        dotwork_player_set_playing(h, playing)
    }

    public func setCalm(_ calm: Bool) {
        lock.lock()
        defer { lock.unlock() }
        guard let h = handle else { return }
        dotwork_player_set_calm(h, calm)
    }
}
