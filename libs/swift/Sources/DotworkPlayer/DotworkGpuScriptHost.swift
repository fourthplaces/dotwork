import Foundation
import JavaScriptCore

/// Coalesced high-frequency pointer/stylus sample (supports 240 Hz Apple Pencil & trackpads).
public struct DotworkPointerSample: Sendable, Equatable {
    public var x: Double
    public var y: Double
    public var pressure: Double
    public var tiltX: Double
    public var tiltY: Double
    public var velocity: Double
    public var phase: String

    public init(
        x: Double,
        y: Double,
        pressure: Double = 0.5,
        tiltX: Double = 0,
        tiltY: Double = 0,
        velocity: Double = 0,
        phase: String = "moved"
    ) {
        self.x = x
        self.y = y
        self.pressure = pressure
        self.tiltX = tiltX
        self.tiltY = tiltY
        self.velocity = velocity
        self.phase = phase
    }
}

/// Host opt-in trust policy for executing `ScriptArtifact` JavaScript inside `.dotwork` bundles.
public struct DotworkScriptTrustPolicy: Sendable, Equatable {
    public let isThirdPartyBundle: Bool
    public let allowThirdPartyScripts: Bool

    public init(isThirdPartyBundle: Bool = false, allowThirdPartyScripts: Bool = false) {
        self.isThirdPartyBundle = isThirdPartyBundle
        self.allowThirdPartyScripts = allowThirdPartyScripts
    }

    public var permitsExecution: Bool {
        !isThirdPartyBundle || allowThirdPartyScripts
    }
}

/// Completed 1-frame-ahead output snapshot written by `DotworkGpuScriptHost` and read
/// lock-free / non-blocking by Metal's `draw(in:)` render thread.
public struct DotworkGpuScriptFrame: Sendable {
    public let frame: Int
    public let time: Double
    public let instanceCount: Int
    public let instanceBytes: Data
    public let uniforms: [Float]
}

/// Unified Apple `JavaScriptCore` host for `portable-gpu` `ScriptArtifact` engines.
///
/// Key invariants:
/// - Runs inside a dedicated isolated `JSVirtualMachine` on a private serial `DispatchQueue`
///   (NEVER invoked on Metal's `draw(in:)` thread; 1-frame-ahead triple-buffered ring slots).
/// - Zero-alloc `ctx.instances` hot path: copies bytes immediately via `JSObjectGetTypedArrayBytesPtr`
///   into the ring slot and never retains the raw pointer.
/// - Deterministic fixed timestep + Mulberry32 PRNG matching `libs/spices/js/rng.js`.
/// - Frame-deadline monitor quarantines runaway scripts so host UI stays responsive.
/// - Host apps must explicitly opt in via `DotworkScriptTrustPolicy` before untrusted third-party
///   bundles execute JS.
public final class DotworkGpuScriptHost: @unchecked Sendable {
    public let maxInstances: Int
    public let strideBytes: Int
    public let fixedStepSecs: Double
    public let frameDeadlineMs: Double

    private let serialQueue: DispatchQueue
    private let stateLock = NSLock()
    private var ringSlots: [DotworkGpuScriptFrame?] = [nil, nil, nil]
    private var latestSlotIndex: Int = -1
    private var writeSlotIndex: Int = 0
    private var pendingSamples: [DotworkPointerSample] = []
    private var quarantined: Bool = false
    private var quarantineReasonValue: String?
    private var frameCounter: Int = 0
    private var elapsedTime: Double = 0

    // Owned exclusively by `serialQueue`.
    private var vm: JSVirtualMachine?
    private var context: JSContext?

    public var isQuarantined: Bool {
        stateLock.lock()
        defer { stateLock.unlock() }
        return quarantined
    }

    public var quarantineReason: String? {
        stateLock.lock()
        defer { stateLock.unlock() }
        return quarantineReasonValue
    }

    public init(
        scriptSource: String,
        maxInstances: Int = 4096,
        strideBytes: Int = 20,
        fixedStepSecs: Double = 1.0 / 60.0,
        seed: UInt32 = 0x1337_C0DE,
        frameDeadlineMs: Double = 50.0,
        trustPolicy: DotworkScriptTrustPolicy = DotworkScriptTrustPolicy()
    ) throws {
        guard trustPolicy.permitsExecution else {
            throw DotworkError.render(
                "Refusing to execute third-party ScriptArtifact JS without explicit host opt-in (allowThirdPartyScripts: true)."
            )
        }
        self.maxInstances = max(1, min(maxInstances, 1_000_000))
        self.strideBytes = max(4, min(strideBytes, 1024))
        self.fixedStepSecs = fixedStepSecs > 0 ? fixedStepSecs : (1.0 / 60.0)
        self.frameDeadlineMs = max(1.0, frameDeadlineMs)
        self.serialQueue = DispatchQueue(label: "art.dotwork.gpu-script-host.\(UUID().uuidString)")

        let (capacityBytes, overflow) = self.maxInstances.multipliedReportingOverflow(by: self.strideBytes)
        let maxBufferBytes = 64 * 1024 * 1024
        guard !overflow, capacityBytes > 0, capacityBytes <= maxBufferBytes else {
            throw DotworkError.render(
                "Portable GPU instance buffer size (\(self.maxInstances) * \(self.strideBytes)) exceeds 64 MiB limit."
            )
        }
        let harness = """
        (function() {
          "use strict";
          var __a = (\(seed) >>> 0) || 0x9e3779b9;
          function __rng() {
            __a = (__a + 0x6d2b79f5) >>> 0;
            var t = Math.imul(__a ^ (__a >>> 15), 1 | __a);
            t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
            return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
          }
          var __instBuf = new ArrayBuffer(\(capacityBytes));
          var __instF32 = new Float32Array(__instBuf);
          var __instU32 = new Uint32Array(__instBuf);
          var __instU8 = new Uint8Array(__instBuf);
          var __instView = new DataView(__instBuf);
          var __uniforms = new Float32Array(64);

          globalThis.__dwInstanceBytes = __instU8;
          globalThis.__dwUniforms = __uniforms;
          globalThis.__dotworkEngineKit = {
            defineGpuEngine: function(spec) { return spec; },
            defineWebEngine: function(spec) { return spec; }
          };

          var __spec = null;
          var __state = {};
          globalThis.__dwLoadSpec = function(rawSource) {
            var fn = new Function(
              "window",
              "document",
              "fetch",
              "XMLHttpRequest",
              "WebSocket",
              "'use strict';\\n" + String(rawSource || "") + "\\nif (typeof __dotworkGpuEngine !== 'undefined' && __dotworkGpuEngine) { return __dotworkGpuEngine.default || __dotworkGpuEngine.plugin || __dotworkGpuEngine; }\\nreturn null;"
            );
            __spec = fn(undefined, undefined, undefined, undefined, undefined);
            __state = (__spec && typeof __spec.init === "function") ? __spec.init(\(seed)) : {};
          };
          var __instances = {
            capacity: \(self.maxInstances),
            strideBytes: \(self.strideBytes),
            buffer: __instBuf,
            f32: __instF32,
            u32: __instU32,
            u8: __instU8,
            view: __instView
          };

          function __wrapScene(raw) {
            var nodes = Array.isArray(raw && raw.nodes) ? raw.nodes : [];
            function collect(list, tag, out) {
              for (var i = 0; i < list.length; i++) {
                var n = list[i];
                if (n && n.tag === tag) out.push(n);
                if (n && Array.isArray(n.children)) collect(n.children, tag, out);
              }
            }
            function byTag(tag) { var r = []; collect(nodes, tag, r); return r; }
            return {
              nodes: nodes,
              tokens: (raw && raw.tokens) || {},
              drivers: (raw && raw.drivers) || {},
              variants: (raw && raw.variants) || {},
              params: (raw && raw.params) || {},
              byTag: byTag,
              firstTag: function(tag) { return byTag(tag)[0]; }
            };
          }

          globalThis.__dwStep = function(docJson, dt, width, height, dpr, time, frame, samplesJson) {
            if (!__spec || typeof __spec.update !== "function") return 0;
            var doc = __wrapScene(docJson ? JSON.parse(docJson) : {});
            var samples = samplesJson ? JSON.parse(samplesJson) : [];
            var ctx = {
              width: width,
              height: height,
              dpr: dpr,
              time: time,
              frame: frame,
              dt: dt,
              rng: __rng,
              pointerSamples: samples,
              instances: __instances,
              setUniforms: function(vals) {
                var n = Math.min(vals.length, __uniforms.length);
                for (var i = 0; i < n; i++) __uniforms[i] = vals[i] || 0;
              }
            };
            var count = __spec.update(__state, doc, dt, ctx);
            return Math.max(0, Math.min(\(self.maxInstances), Math.floor(count || 0)));
          };
        })();
        """

        var initError: String?
        serialQueue.sync {
            let newVM = JSVirtualMachine()
            let ctx = JSContext(virtualMachine: newVM)
            ctx?.exceptionHandler = { [weak self] _, exc in
                let msg = exc?.toString() ?? "Unknown JavaScriptCore exception"
                self?.quarantine(reason: msg)
            }
            _ = ctx?.evaluateScript(harness)
            if self.quarantineReason == nil,
               let loadFn = ctx?.objectForKeyedSubscript("__dwLoadSpec"),
               !loadFn.isUndefined {
                _ = loadFn.call(withArguments: [scriptSource])
                _ = ctx?.evaluateScript("delete globalThis.__dwLoadSpec;")
            }
            self.vm = newVM
            self.context = ctx
            initError = self.quarantineReason
        }
        if let err = initError {
            throw DotworkError.render("portable-gpu script init failed: \(err)")
        }
    }

    public func pushPointerSamples(_ samples: [DotworkPointerSample]) {
        stateLock.lock()
        for s in samples where pendingSamples.count < 512 {
            pendingSamples.append(s)
        }
        stateLock.unlock()
    }

    /// Returns the most recently produced 1-frame-ahead ring slot without blocking Metal's `draw(in:)`.
    public func latestReadyFrame() -> DotworkGpuScriptFrame? {
        stateLock.lock()
        defer { stateLock.unlock() }
        guard latestSlotIndex >= 0 else { return nil }
        return ringSlots[latestSlotIndex]
    }

    private var stepInFlight: Bool = false

    /// Schedules a 1-frame-ahead update asynchronously on the dedicated serial JSC queue.
    /// Coalesces calls while a step is already running so slow scripts cannot build an unbounded backlog.
    public func scheduleStepAsync(docJSON: String = "{}", width: Double, height: Double, dpr: Double = 1.0) {
        stateLock.lock()
        if quarantined || stepInFlight {
            stateLock.unlock()
            return
        }
        stepInFlight = true
        stateLock.unlock()
        serialQueue.async { [weak self] in
            guard let self else { return }
            defer {
                self.stateLock.lock()
                self.stepInFlight = false
                self.stateLock.unlock()
            }
            _ = self.stepOnSerialQueue(docJSON: docJSON, width: width, height: height, dpr: dpr)
        }
    }

    /// Synchronous deterministic step (for headless rendering, golden tests, and `dotwork preview --diff`).
    @discardableResult
    public func stepSync(docJSON: String = "{}", width: Double, height: Double, dpr: Double = 1.0) -> DotworkGpuScriptFrame? {
        if isQuarantined { return nil }
        return serialQueue.sync {
            self.stepOnSerialQueue(docJSON: docJSON, width: width, height: height, dpr: dpr)
        }
    }

    private func quarantine(reason: String) {
        stateLock.lock()
        quarantined = true
        quarantineReasonValue = reason
        stateLock.unlock()
        // Drop strong references so the quarantined VM cannot be re-entered.
        context = nil
        vm = nil
    }

    private func stepOnSerialQueue(docJSON: String, width: Double, height: Double, dpr: Double) -> DotworkGpuScriptFrame? {
        guard !isQuarantined, let ctx = context, let stepFn = ctx.objectForKeyedSubscript("__dwStep"), !stepFn.isUndefined else {
            return nil
        }

        // Drain coalesced pointer samples.
        stateLock.lock()
        let drained = pendingSamples
        pendingSamples.removeAll(keepingCapacity: true)
        frameCounter += 1
        elapsedTime += fixedStepSecs
        let currentFrame = frameCounter
        let currentTime = elapsedTime
        stateLock.unlock()

        let samplesJSON: String
        if drained.isEmpty {
            samplesJSON = "[]"
        } else {
            let dicts: [[String: Any]] = drained.map {
                [
                    "x": $0.x, "y": $0.y, "pressure": $0.pressure,
                    "tiltX": $0.tiltX, "tiltY": $0.tiltY, "velocity": $0.velocity, "phase": $0.phase,
                ]
            }
            if let data = try? JSONSerialization.data(withJSONObject: dicts),
               let str = String(data: data, encoding: .utf8) {
                samplesJSON = str
            } else {
                samplesJSON = "[]"
            }
        }

        let t0 = CFAbsoluteTimeGetCurrent()
        let resultVal = stepFn.call(withArguments: [
            docJSON, fixedStepSecs, width, height, dpr, currentTime, currentFrame, samplesJSON,
        ])
        let elapsedMs = (CFAbsoluteTimeGetCurrent() - t0) * 1000.0

        if isQuarantined { return nil }
        if elapsedMs > frameDeadlineMs {
            quarantine(reason: String(format: "Script exceeded frame deadline (%.1f ms > %.1f ms); VM quarantined.", elapsedMs, frameDeadlineMs))
            return nil
        }

        let count = max(0, min(maxInstances, Int(resultVal?.toInt32() ?? 0)))
        let byteLen = count * strideBytes

        // Zero-alloc copy directly from JSC TypedArray backing store via C API (never retain pointer!).
        var copiedBytes = Data(count: byteLen)
        if byteLen > 0, let jsArr = ctx.objectForKeyedSubscript("__dwInstanceBytes"),
           let globalRef = ctx.jsGlobalContextRef,
           let valRef = jsArr.jsValueRef {
            var exc: JSValueRef? = nil
            let availLen = JSObjectGetTypedArrayByteLength(globalRef, valRef, &exc)
            if exc == nil, availLen >= byteLen,
               let rawPtr = JSObjectGetTypedArrayBytesPtr(globalRef, valRef, &exc),
               exc == nil {
                copiedBytes.withUnsafeMutableBytes { dst in
                    if let base = dst.baseAddress {
                        memcpy(base, rawPtr, byteLen)
                    }
                }
            }
        }

        var copiedUniforms = [Float](repeating: 0, count: 64)
        if let jsU = ctx.objectForKeyedSubscript("__dwUniforms"),
           let globalRef = ctx.jsGlobalContextRef,
           let valRef = jsU.jsValueRef {
            var exc: JSValueRef? = nil
            let availBytes = JSObjectGetTypedArrayByteLength(globalRef, valRef, &exc)
            let wantBytes = copiedUniforms.count * MemoryLayout<Float>.stride
            if exc == nil, availBytes >= wantBytes,
               let rawPtr = JSObjectGetTypedArrayBytesPtr(globalRef, valRef, &exc),
               exc == nil {
                copiedUniforms.withUnsafeMutableBytes { dst in
                    if let base = dst.baseAddress {
                        memcpy(base, rawPtr, wantBytes)
                    }
                }
            }
        }

        let frameObj = DotworkGpuScriptFrame(
            frame: currentFrame,
            time: currentTime,
            instanceCount: count,
            instanceBytes: copiedBytes,
            uniforms: copiedUniforms
        )

        stateLock.lock()
        ringSlots[writeSlotIndex] = frameObj
        latestSlotIndex = writeSlotIndex
        writeSlotIndex = (writeSlotIndex + 1) % ringSlots.count
        stateLock.unlock()

        return frameObj
    }
}
