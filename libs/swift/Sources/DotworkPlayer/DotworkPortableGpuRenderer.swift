import CoreGraphics
import Foundation
import Metal

public enum DotworkPortableBlendMode: String, Sendable, Equatable, Codable {
    case none
    case premultipliedAlpha = "premultiplied-alpha"
    case additive
    case multiply
}

public enum DotworkPortableLoadOp: String, Sendable, Equatable, Codable {
    case clear
    case load
}

public enum DotworkInstanceFormat: String, Sendable, Equatable, Codable {
    case f32
    case f32x2
    case f32x3
    case f32x4
    case unorm8x4
    case u32

    var metalVertexFormat: MTLVertexFormat {
        switch self {
        case .f32: return .float
        case .f32x2: return .float2
        case .f32x3: return .float3
        case .f32x4: return .float4
        case .unorm8x4: return .uchar4Normalized
        case .u32: return .uint
        }
    }

    var byteSize: Int {
        switch self {
        case .f32, .unorm8x4, .u32: return 4
        case .f32x2: return 8
        case .f32x3: return 12
        case .f32x4: return 16
        }
    }
}

public struct DotworkInstanceAttributeDescriptor: Sendable, Equatable {
    public let location: Int
    public let format: DotworkInstanceFormat
    public let offsetBytes: Int

    public init(location: Int, format: DotworkInstanceFormat, offsetBytes: Int) {
        self.location = location
        self.format = format
        self.offsetBytes = offsetBytes
    }
}

public struct DotworkPortablePassDescriptor: Sendable, Equatable {
    public let id: String
    public let metalMsl: String
    public let blend: DotworkPortableBlendMode
    public let loadOp: DotworkPortableLoadOp
    public let isFinalPresent: Bool
    public let feedback: Bool
    public let scale: Double
    public let inputs: [String]
    public let instanceStrideBytes: Int
    public let instanceAttributes: [DotworkInstanceAttributeDescriptor]

    public init(
        id: String,
        metalMsl: String,
        blend: DotworkPortableBlendMode = .none,
        loadOp: DotworkPortableLoadOp = .clear,
        isFinalPresent: Bool = false,
        feedback: Bool = false,
        scale: Double = 1.0,
        inputs: [String] = [],
        instanceStrideBytes: Int = 0,
        instanceAttributes: [DotworkInstanceAttributeDescriptor] = []
    ) {
        self.id = id
        self.metalMsl = metalMsl
        self.blend = blend
        self.loadOp = loadOp
        self.isFinalPresent = isFinalPresent
        self.feedback = feedback
        self.scale = scale
        self.inputs = inputs
        self.instanceStrideBytes = instanceStrideBytes
        self.instanceAttributes = instanceAttributes
    }
}

public struct DotworkStaticTextureDescriptor: Sendable {
    public let id: String
    public let width: Int
    public let height: Int
    public let rgba8Pixels: Data
    public let isSRGB: Bool
    public let nearestFilter: Bool
    public let repeatWrap: Bool

    public init(
        id: String,
        width: Int,
        height: Int,
        rgba8Pixels: Data,
        isSRGB: Bool = false,
        nearestFilter: Bool = false,
        repeatWrap: Bool = false
    ) {
        self.id = id
        self.width = width
        self.height = height
        self.rgba8Pixels = rgba8Pixels
        self.isSRGB = isSRGB
        self.nearestFilter = nearestFilter
        self.repeatWrap = repeatWrap
    }
}

/// Pure-Metal renderer for `portable-gpu` custom engines (100% native Apple Metal, zero `WebKit`).
///
/// Features:
/// - `MTLVertexDescriptor` per-instance buffers starting at buffer index `16` (uniforms occupy `0..15`)
/// - `mathMode = .safe` on all MSL 2.4 pipelines for deterministic feedback parity
/// - Linear `.rgba16Float` feedback ping-pong targets + offscreen `loadOp: .load` preservation across HMR
/// - Per-pass blend modes (`.none`, `.premultipliedAlpha`, `.additive`, `.multiply`)
/// - Static read-only asset textures (<= 2048px, srgb/linear, linear/nearest, clamp/repeat)
/// - Zero-copy GPU-in-GPU `embedMode: "texture"` chaining (`offscreenTexture(forPass:)` + `externalTextures`)
public final class DotworkPortableGpuRenderer: @unchecked Sendable {
    public static let instanceBufferIndex = 16
    public static let maxTextureDimension = 2048
    public static let maxSamplerSlots = 16

    public let device: MTLDevice
    public let commandQueue: MTLCommandQueue

    private let stateLock = NSLock()
    private let linearClampSampler: MTLSamplerState
    private let clearTexture: MTLTexture

    private struct CompiledPortablePass {
        let descriptor: DotworkPortablePassDescriptor
        let vsFunction: MTLFunction
        let fsFunction: MTLFunction
        let vertexDescriptor: MTLVertexDescriptor?
    }

    private struct PipelineKey: Hashable {
        let passIndex: Int
        let pixelFormat: UInt
    }

    private struct OffscreenTarget {
        var textures: [MTLTexture]
        var initialized: [Bool]
        var width: Int
        var height: Int
        var readIndex: Int
    }

    private var compiledPasses: [CompiledPortablePass] = []
    private var pipelines: [PipelineKey: MTLRenderPipelineState] = [:]
    private var offscreenTargets: [String: OffscreenTarget] = [:]
    private var staticTextures: [(id: String, texture: MTLTexture, sampler: MTLSamplerState)] = []
    private var layoutSignature: String = ""

    // Triple-buffered shared MTLBuffer ring so 60/120fps streaming frames perform zero MTLBuffer allocations.
    private static let ringSlots = 3
    private let ringSemaphore = DispatchSemaphore(value: DotworkPortableGpuRenderer.ringSlots)
    private var ringCursor: Int = 0
    private var instanceBufferRing: [MTLBuffer?] = Array(repeating: nil, count: ringSlots)
    private var frameBufferRing: [MTLBuffer?] = Array(repeating: nil, count: ringSlots)
    private var paramsBufferRing: [MTLBuffer?] = Array(repeating: nil, count: ringSlots)

    public init(
        device: MTLDevice? = MTLCreateSystemDefaultDevice(),
        commandQueue: MTLCommandQueue? = nil,
        passes: [DotworkPortablePassDescriptor]
    ) throws {
        guard let dev = device else { throw DotworkError.metalUnavailable }
        guard let queue = commandQueue ?? dev.makeCommandQueue() else { throw DotworkError.metalUnavailable }
        self.device = dev
        self.commandQueue = queue

        let sampDesc = MTLSamplerDescriptor()
        sampDesc.minFilter = .linear
        sampDesc.magFilter = .linear
        sampDesc.sAddressMode = .clampToEdge
        sampDesc.tAddressMode = .clampToEdge
        guard let samp = dev.makeSamplerState(descriptor: sampDesc) else {
            throw DotworkError.render("Failed to create Metal linear sampler.")
        }
        self.linearClampSampler = samp

        let clearDesc = MTLTextureDescriptor.texture2DDescriptor(
            pixelFormat: .rgba16Float,
            width: 1,
            height: 1,
            mipmapped: false
        )
        clearDesc.usage = [.shaderRead]
        clearDesc.storageMode = .shared
        guard let clearTex = dev.makeTexture(descriptor: clearDesc) else {
            throw DotworkError.render("Failed to create 1x1 rgba16Float clear texture.")
        }
        let zeros: [UInt16] = [0, 0, 0, 0]
        zeros.withUnsafeBytes { bytes in
            clearTex.replace(region: MTLRegionMake2D(0, 0, 1, 1), mipmapLevel: 0, withBytes: bytes.baseAddress!, bytesPerRow: 8)
        }
        self.clearTexture = clearTex

        try rebuildPasses(passes)
    }

    /// Hot-reloads compiled passes, preserving offscreen `loadOp == .load` textures whenever the
    /// pass layout signature is unchanged.
    @discardableResult
    public func rebuildPasses(_ passes: [DotworkPortablePassDescriptor]) throws -> Bool {
        let nextSig = passes.map {
            "\($0.id):\($0.scale):\($0.feedback):\($0.loadOp.rawValue):\($0.blend.rawValue):\($0.isFinalPresent)"
        }.joined(separator: "|")

        let opts = MTLCompileOptions()
        opts.languageVersion = .version2_4
        if #available(macOS 15.0, iOS 18.0, *) {
            opts.mathMode = .safe
        } else {
            opts.fastMathEnabled = false
        }

        var nextCompiled: [CompiledPortablePass] = []
        nextCompiled.reserveCapacity(passes.count)
        for pass in passes {
            if pass.isFinalPresent && pass.loadOp == .load {
                throw DotworkError.render("Pass \"\(pass.id)\" cannot set loadOp=.load on final present pass.")
            }
            let lib = try device.makeLibrary(source: pass.metalMsl, options: opts)
            guard let vs = Self.resolveFunction(in: lib, preferred: "vs_main", fallbackPrefix: "vs_main_"),
                  let fs = Self.resolveFunction(in: lib, preferred: "fs_main", fallbackPrefix: "fs_main_") else {
                throw DotworkError.shaderCompile("Pass \"\(pass.id)\" MSL missing vs_main or fs_main.")
            }
            let vDesc: MTLVertexDescriptor?
            if !pass.instanceAttributes.isEmpty && pass.instanceStrideBytes > 0 {
                let d = MTLVertexDescriptor()
                for attr in pass.instanceAttributes {
                    guard attr.location >= 0 && attr.location < 31 else {
                        throw DotworkError.shaderCompile(
                            "Pass \"\(pass.id)\" attribute location \(attr.location) out of Metal bounds (0..<31)."
                        )
                    }
                    guard attr.offsetBytes >= 0 && attr.offsetBytes + attr.format.byteSize <= pass.instanceStrideBytes else {
                        throw DotworkError.shaderCompile(
                            "Pass \"\(pass.id)\" attribute offset \(attr.offsetBytes) + size \(attr.format.byteSize) exceeds stride bounds (\(pass.instanceStrideBytes))."
                        )
                    }
                    d.attributes[attr.location].format = attr.format.metalVertexFormat
                    d.attributes[attr.location].offset = attr.offsetBytes
                    d.attributes[attr.location].bufferIndex = Self.instanceBufferIndex
                }
                d.layouts[Self.instanceBufferIndex].stride = pass.instanceStrideBytes
                d.layouts[Self.instanceBufferIndex].stepFunction = .perInstance
                d.layouts[Self.instanceBufferIndex].stepRate = 1
                vDesc = d
            } else {
                vDesc = nil
            }
            nextCompiled.append(CompiledPortablePass(descriptor: pass, vsFunction: vs, fsFunction: fs, vertexDescriptor: vDesc))
        }

        stateLock.lock()
        defer { stateLock.unlock() }
        let preserved = !layoutSignature.isEmpty && nextSig == layoutSignature
        compiledPasses = nextCompiled
        pipelines.removeAll()
        if !preserved {
            offscreenTargets.removeAll()
        }
        layoutSignature = nextSig
        return preserved
    }

    public func setStaticTexture(_ spec: DotworkStaticTextureDescriptor) throws {
        guard spec.width > 0, spec.height > 0,
              spec.width <= Self.maxTextureDimension, spec.height <= Self.maxTextureDimension else {
            throw DotworkError.render(
                "Static texture \"\(spec.id)\" (\(spec.width)x\(spec.height)) exceeds portable-gpu limit of \(Self.maxTextureDimension)px."
            )
        }
        let expectedPixelBytes = spec.width * spec.height * 4
        guard spec.rgba8Pixels.count >= expectedPixelBytes else {
            throw DotworkError.render(
                "Static texture \"\(spec.id)\" pixel buffer truncated (\(spec.rgba8Pixels.count) < \(expectedPixelBytes) bytes)."
            )
        }
        let desc = MTLTextureDescriptor.texture2DDescriptor(
            pixelFormat: spec.isSRGB ? .rgba8Unorm_srgb : .rgba8Unorm,
            width: spec.width,
            height: spec.height,
            mipmapped: false
        )
        desc.usage = [.shaderRead]
        desc.storageMode = .shared
        guard let tex = device.makeTexture(descriptor: desc) else {
            throw DotworkError.render("Failed to create static Metal texture \"\(spec.id)\".")
        }
        spec.rgba8Pixels.withUnsafeBytes { bytes in
            if let base = bytes.baseAddress {
                tex.replace(
                    region: MTLRegionMake2D(0, 0, spec.width, spec.height),
                    mipmapLevel: 0,
                    withBytes: base,
                    bytesPerRow: spec.width * 4
                )
            }
        }
        let sampDesc = MTLSamplerDescriptor()
        sampDesc.minFilter = spec.nearestFilter ? .nearest : .linear
        sampDesc.magFilter = spec.nearestFilter ? .nearest : .linear
        sampDesc.sAddressMode = spec.repeatWrap ? .repeat : .clampToEdge
        sampDesc.tAddressMode = spec.repeatWrap ? .repeat : .clampToEdge
        guard let samp = device.makeSamplerState(descriptor: sampDesc) else {
            throw DotworkError.render("Failed to create static sampler for \"\(spec.id)\".")
        }
        stateLock.lock()
        if let existingIdx = staticTextures.firstIndex(where: { $0.id == spec.id }) {
            staticTextures[existingIdx] = (spec.id, tex, samp)
        } else {
            staticTextures.append((spec.id, tex, samp))
        }
        stateLock.unlock()
    }

    /// Exposes the latest linear `rgba16Float` offscreen texture for zero-copy GPU-in-GPU chaining.
    public func offscreenTexture(forPass id: String) -> MTLTexture? {
        stateLock.lock()
        defer { stateLock.unlock() }
        guard let target = offscreenTargets[id] else { return nil }
        return target.textures[target.readIndex]
    }

    private func uploadIntoRingLocked(
        _ ring: inout [MTLBuffer?],
        slot: Int,
        bytes: UnsafeRawBufferPointer
    ) -> MTLBuffer? {
        guard let base = bytes.baseAddress, bytes.count > 0 else { return nil }
        let needed = bytes.count
        if let existing = ring[slot], existing.length >= needed {
            memcpy(existing.contents(), base, needed)
            return existing
        }
        // Grow geometrically (aligned to 4 KiB pages for large instance buffers) so steady-state frames never reallocate.
        let allocLen = needed >= 4096 ? ((needed + 4095) & ~4095) : max(needed, 64)
        guard let fresh = device.makeBuffer(length: allocLen, options: .storageModeShared) else {
            return nil
        }
        memcpy(fresh.contents(), base, needed)
        ring[slot] = fresh
        return fresh
    }

    public func encodeFrame(
        into commandBuffer: MTLCommandBuffer,
        target: MTLTexture,
        frameUniforms: Data,
        paramsUniforms: Data? = nil,
        instanceBytes: Data? = nil,
        instanceCount: Int = 0,
        externalTextures: [MTLTexture] = [],
        skipFinalPresent: Bool = false
    ) throws {
        try frameUniforms.withUnsafeBytes { frameRaw in
            if let pData = paramsUniforms {
                try pData.withUnsafeBytes { paramsRaw in
                    if let iData = instanceBytes {
                        try iData.withUnsafeBytes { instRaw in
                            try encodeFrame(
                                into: commandBuffer,
                                target: target,
                                frameUniforms: frameRaw,
                                paramsUniforms: paramsRaw,
                                instanceBytes: instRaw,
                                instanceCount: instanceCount,
                                externalTextures: externalTextures,
                                skipFinalPresent: skipFinalPresent
                            )
                        }
                    } else {
                        try encodeFrame(
                            into: commandBuffer,
                            target: target,
                            frameUniforms: frameRaw,
                            paramsUniforms: paramsRaw,
                            instanceBytes: nil,
                            instanceCount: instanceCount,
                            externalTextures: externalTextures,
                            skipFinalPresent: skipFinalPresent
                        )
                    }
                }
            } else if let iData = instanceBytes {
                try iData.withUnsafeBytes { instRaw in
                    try encodeFrame(
                        into: commandBuffer,
                        target: target,
                        frameUniforms: frameRaw,
                        paramsUniforms: nil,
                        instanceBytes: instRaw,
                        instanceCount: instanceCount,
                        externalTextures: externalTextures,
                        skipFinalPresent: skipFinalPresent
                    )
                }
            } else {
                try encodeFrame(
                    into: commandBuffer,
                    target: target,
                    frameUniforms: frameRaw,
                    paramsUniforms: nil,
                    instanceBytes: nil,
                    instanceCount: instanceCount,
                    externalTextures: externalTextures,
                    skipFinalPresent: skipFinalPresent
                )
            }
        }
    }

    /// Zero-copy raw-pointer frame upload directly into the triple-buffered `MTLBuffer` ring.
    public func encodeFrame(
        into commandBuffer: MTLCommandBuffer,
        target: MTLTexture,
        frameUniforms: UnsafeRawBufferPointer,
        paramsUniforms: UnsafeRawBufferPointer? = nil,
        instanceBytes: UnsafeRawBufferPointer? = nil,
        instanceCount: Int = 0,
        externalTextures: [MTLTexture] = [],
        skipFinalPresent: Bool = false
    ) throws {
        ringSemaphore.wait()
        var handedOff = false
        defer {
            if !handedOff {
                ringSemaphore.signal()
            }
        }

        stateLock.lock()
        defer { stateLock.unlock() }

        let slot = ringCursor
        ringCursor = (ringCursor + 1) % Self.ringSlots

        let instByteCount = instanceBytes?.count ?? 0
        let instBuffer: MTLBuffer? = (instanceCount > 0 && instByteCount > 0)
            ? instanceBytes.flatMap { uploadIntoRingLocked(&instanceBufferRing, slot: slot, bytes: $0) }
            : nil
        let frameBuf = uploadIntoRingLocked(&frameBufferRing, slot: slot, bytes: frameUniforms)
        let paramsBuf = paramsUniforms.flatMap { uploadIntoRingLocked(&paramsBufferRing, slot: slot, bytes: $0) }

        var lastOffscreenTex: MTLTexture? = nil
        for (idx, compiled) in compiledPasses.enumerated() {
            let desc = compiled.descriptor
            if desc.isFinalPresent && skipFinalPresent { continue }

            let destTex: MTLTexture
            let loadAction: MTLLoadAction
            var prevFeedbackTex: MTLTexture = clearTexture

            if desc.isFinalPresent {
                destTex = target
                loadAction = .clear
            } else {
                let pw = max(1, Int(Double(target.width) * desc.scale))
                let ph = max(1, Int(Double(target.height) * desc.scale))
                var off = try ensureOffscreenTargetLocked(id: desc.id, width: pw, height: ph, feedback: desc.feedback)
                let writeIdx = off.textures.count > 1 ? (1 - off.readIndex) : 0
                prevFeedbackTex = off.initialized[off.readIndex] ? off.textures[off.readIndex] : clearTexture
                destTex = off.textures[writeIdx]
                loadAction = (desc.loadOp == .load && off.initialized[writeIdx]) ? .load : .clear
                off.initialized[writeIdx] = true
                off.readIndex = writeIdx
                offscreenTargets[desc.id] = off
            }

            let pso = try pipelineLocked(forPass: idx, pixelFormat: destTex.pixelFormat)
            let rpd = MTLRenderPassDescriptor()
            rpd.colorAttachments[0].texture = destTex
            rpd.colorAttachments[0].loadAction = loadAction
            rpd.colorAttachments[0].clearColor = MTLClearColorMake(0, 0, 0, 0)
            rpd.colorAttachments[0].storeAction = .store

            guard let enc = commandBuffer.makeRenderCommandEncoder(descriptor: rpd) else {
                throw DotworkError.render("Failed to create Metal render encoder for portable pass \(desc.id).")
            }
            enc.setRenderPipelineState(pso)
            if let fb = frameBuf {
                enc.setVertexBuffer(fb, offset: 0, index: 0)
                enc.setFragmentBuffer(fb, offset: 0, index: 0)
            }
            if let pb = paramsBuf {
                enc.setVertexBuffer(pb, offset: 0, index: 1)
                enc.setFragmentBuffer(pb, offset: 0, index: 1)
            }

            var texSlot = 0
            if !desc.inputs.isEmpty {
                for inPassId in desc.inputs {
                    guard texSlot < Self.maxSamplerSlots else { break }
                    let srcTex: MTLTexture
                    if let target = offscreenTargets[inPassId] {
                        srcTex = target.textures[target.readIndex]
                    } else {
                        srcTex = clearTexture
                    }
                    enc.setFragmentTexture(srcTex, index: texSlot)
                    enc.setFragmentSamplerState(linearClampSampler, index: texSlot)
                    texSlot += 1
                }
            } else if desc.isFinalPresent, let src = lastOffscreenTex, texSlot < Self.maxSamplerSlots {
                enc.setFragmentTexture(src, index: texSlot)
                enc.setFragmentSamplerState(linearClampSampler, index: texSlot)
                texSlot += 1
            } else if desc.feedback, texSlot < Self.maxSamplerSlots {
                enc.setFragmentTexture(prevFeedbackTex, index: texSlot)
                enc.setFragmentSamplerState(linearClampSampler, index: texSlot)
                texSlot += 1
            }
            for item in staticTextures {
                guard texSlot < Self.maxSamplerSlots else { break }
                enc.setFragmentTexture(item.texture, index: texSlot)
                enc.setFragmentSamplerState(item.sampler, index: texSlot)
                texSlot += 1
            }
            for extTex in externalTextures {
                guard texSlot < Self.maxSamplerSlots else { break }
                enc.setFragmentTexture(extTex, index: texSlot)
                enc.setFragmentSamplerState(linearClampSampler, index: texSlot)
                texSlot += 1
            }

            if !desc.isFinalPresent, compiled.vertexDescriptor != nil, desc.instanceStrideBytes > 0 {
                if let ib = instBuffer, instanceCount > 0 {
                    let maxSafeInstances = min(ib.length, instByteCount) / desc.instanceStrideBytes
                    let safeCount = min(instanceCount, maxSafeInstances)
                    if safeCount > 0 {
                        enc.setVertexBuffer(ib, offset: 0, index: Self.instanceBufferIndex)
                        enc.drawPrimitives(type: .triangle, vertexStart: 0, vertexCount: 6, instanceCount: safeCount)
                    }
                }
            } else {
                enc.drawPrimitives(type: .triangle, vertexStart: 0, vertexCount: 3)
            }
            enc.endEncoding()

            if !desc.isFinalPresent {
                lastOffscreenTex = destTex
            }
        }

        let sem = self.ringSemaphore
        commandBuffer.addCompletedHandler { _ in
            sem.signal()
        }
        handedOff = true
    }

    /// Renders `frames` deterministic frames offscreen to RGBA8 bytes (top-left origin).
    public func renderOffscreenRGBA8(
        width: Int,
        height: Int,
        frames: Int = 1,
        frameProvider: (Int) -> (frameUniforms: Data, paramsUniforms: Data?, instanceBytes: Data?, instanceCount: Int)
    ) throws -> [UInt8] {
        let w = max(1, width)
        let h = max(1, height)
        let desc = MTLTextureDescriptor.texture2DDescriptor(
            pixelFormat: .rgba8Unorm,
            width: w,
            height: h,
            mipmapped: false
        )
        desc.usage = [.renderTarget, .shaderRead]
        desc.storageMode = .shared
        guard let target = device.makeTexture(descriptor: desc) else {
            throw DotworkError.render("Failed to create offscreen RGBA8 target texture.")
        }

        let total = max(1, frames)
        for f in 0..<total {
            guard let cmd = commandQueue.makeCommandBuffer() else {
                throw DotworkError.render("Failed to create Metal command buffer.")
            }
            let input = frameProvider(f)
            try encodeFrame(
                into: cmd,
                target: target,
                frameUniforms: input.frameUniforms,
                paramsUniforms: input.paramsUniforms,
                instanceBytes: input.instanceBytes,
                instanceCount: input.instanceCount
            )
            cmd.commit()
            cmd.waitUntilCompleted()
            if cmd.status == .error {
                throw DotworkError.render("Metal offscreen command buffer failed: \(cmd.error?.localizedDescription ?? "unknown error")")
            }
        }

        var pixels = [UInt8](repeating: 0, count: w * h * 4)
        target.getBytes(&pixels, bytesPerRow: w * 4, from: MTLRegionMake2D(0, 0, w, h), mipmapLevel: 0)
        return pixels
    }

    private func ensureOffscreenTargetLocked(id: String, width: Int, height: Int, feedback: Bool) throws -> OffscreenTarget {
        if let existing = offscreenTargets[id], existing.width == width, existing.height == height {
            return existing
        }
        let count = feedback ? 2 : 1
        var textures: [MTLTexture] = []
        for _ in 0..<count {
            let td = MTLTextureDescriptor.texture2DDescriptor(
                pixelFormat: .rgba16Float,
                width: width,
                height: height,
                mipmapped: false
            )
            td.usage = [.renderTarget, .shaderRead]
            td.storageMode = .private
            guard let tex = device.makeTexture(descriptor: td) else {
                throw DotworkError.render("Failed to allocate rgba16Float offscreen target for \(id).")
            }
            textures.append(tex)
        }
        let created = OffscreenTarget(
            textures: textures,
            initialized: Array(repeating: false, count: textures.count),
            width: width,
            height: height,
            readIndex: 0
        )
        offscreenTargets[id] = created
        return created
    }

    private func pipelineLocked(forPass index: Int, pixelFormat: MTLPixelFormat) throws -> MTLRenderPipelineState {
        let key = PipelineKey(passIndex: index, pixelFormat: pixelFormat.rawValue)
        if let existing = pipelines[key] { return existing }
        let compiled = compiledPasses[index]
        let desc = MTLRenderPipelineDescriptor()
        desc.vertexFunction = compiled.vsFunction
        desc.fragmentFunction = compiled.fsFunction
        desc.vertexDescriptor = compiled.vertexDescriptor
        let att = desc.colorAttachments[0]!
        att.pixelFormat = pixelFormat
        switch compiled.descriptor.blend {
        case .none:
            att.isBlendingEnabled = false
        case .premultipliedAlpha:
            att.isBlendingEnabled = true
            att.sourceRGBBlendFactor = .one
            att.destinationRGBBlendFactor = .oneMinusSourceAlpha
            att.sourceAlphaBlendFactor = .one
            att.destinationAlphaBlendFactor = .oneMinusSourceAlpha
        case .additive:
            att.isBlendingEnabled = true
            att.sourceRGBBlendFactor = .one
            att.destinationRGBBlendFactor = .one
            att.sourceAlphaBlendFactor = .one
            att.destinationAlphaBlendFactor = .one
        case .multiply:
            att.isBlendingEnabled = true
            att.sourceRGBBlendFactor = .destinationColor
            att.destinationRGBBlendFactor = .oneMinusSourceAlpha
            att.sourceAlphaBlendFactor = .one
            att.destinationAlphaBlendFactor = .oneMinusSourceAlpha
        }
        let pso = try device.makeRenderPipelineState(descriptor: desc)
        pipelines[key] = pso
        return pso
    }

    private static func resolveFunction(in library: MTLLibrary, preferred: String, fallbackPrefix: String) -> MTLFunction? {
        if let exact = library.makeFunction(name: preferred) { return exact }
        if let mangled = library.functionNames.first(where: { $0.hasPrefix(fallbackPrefix) }) {
            return library.makeFunction(name: mangled)
        }
        return nil
    }
}
