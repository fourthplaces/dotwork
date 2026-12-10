import CDotworkPlayerFFI
import CoreGraphics
import Foundation
import ImageIO
import Metal

/// Shared multi-pass Metal MSL 2.4 renderer for any `DotworkSession`.
/// Uses `.storageModeShared` everywhere for seamless macOS + iOS/iOS Simulator parity,
/// zero-allocation uniform arena evaluation, optional `MTLBinaryArchive` caching,
/// ping-pong feedback buffers, and `stopAtPass` intermediate pass inspection.
public final class DotworkMetalRenderer: @unchecked Sendable {
    public let device: MTLDevice
    public let commandQueue: MTLCommandQueue
    public let session: DotworkSession
    public let planInfo: DotworkFramePlanInfo

    private static let maxFramesInFlight = 3
    private static let maxDecodedTextureDimension = 4096
    private let stateLock = NSLock()
    private let archiveWriteQueue = DispatchQueue(label: "art.dotwork.metal.archive", qos: .utility)
    private let arenaBuffers: [MTLBuffer]
    private let inFlightSemaphore: DispatchSemaphore
    private var arenaSlotIndex: Int = 0
    private let sampler: MTLSamplerState
    private let clearTexture: MTLTexture
    private let whiteTexture: MTLTexture
    private let binaryArchive: MTLBinaryArchive?
    private let binaryArchiveURL: URL?

    private struct CompiledPass {
        let info: DotworkPassInfo
        let library: MTLLibrary
        let vsFunction: MTLFunction
        let fsFunction: MTLFunction
    }

    private struct PipelineKey: Hashable {
        let passIndex: Int
        let pixelFormat: UInt
    }

    private struct PassTargets {
        var textures: [MTLTexture]
        var initialized: [Bool]
        var width: Int
        var height: Int
        var readIndex: Int
    }

    private let compiledPasses: [CompiledPass]
    private var pipelines: [PipelineKey: MTLRenderPipelineState] = [:]
    private var copyPipelines: [UInt: MTLRenderPipelineState] = [:]
    private var passTargets: [Int: PassTargets] = [:]
    private var slotTextures: [String: MTLTexture] = [:]
    private var flagsStorage: [DotworkPassFrameFlags]

    public init(
        device: MTLDevice? = MTLCreateSystemDefaultDevice(),
        commandQueue: MTLCommandQueue? = nil,
        session: DotworkSession
    ) throws {
        guard let dev = device else {
            throw DotworkError.metalUnavailable
        }
        guard let queue = commandQueue ?? dev.makeCommandQueue() else {
            throw DotworkError.metalUnavailable
        }
        self.device = dev
        self.commandQueue = queue
        self.session = session

        // Open the native zero-alloc frame plan for Apple Metal (y_sign = -1.0, 256-byte uniform alignment).
        let plan = try session.openFramePlan(ySign: -1.0, alignment: 256)
        self.planInfo = plan

        let bufferLen = max(plan.arenaLength, 256)
        var buffers: [MTLBuffer] = []
        buffers.reserveCapacity(Self.maxFramesInFlight)
        for _ in 0..<Self.maxFramesInFlight {
            guard let arena = dev.makeBuffer(length: bufferLen, options: .storageModeShared) else {
                throw DotworkError.render("Failed to allocate shared Metal uniform arena (\(bufferLen) bytes).")
            }
            buffers.append(arena)
        }
        self.arenaBuffers = buffers
        self.inFlightSemaphore = DispatchSemaphore(value: Self.maxFramesInFlight)
        self.flagsStorage = Array(repeating: DotworkPassFrameFlags(), count: max(plan.passCount, 1))

        let sampDesc = MTLSamplerDescriptor()
        sampDesc.minFilter = .linear
        sampDesc.magFilter = .linear
        sampDesc.sAddressMode = .clampToEdge
        sampDesc.tAddressMode = .clampToEdge
        guard let samp = dev.makeSamplerState(descriptor: sampDesc) else {
            throw DotworkError.render("Failed to allocate Metal sampler state.")
        }
        self.sampler = samp
        self.clearTexture = try Self.makeSolidTexture(device: dev, rgba: [0, 0, 0, 0])
        self.whiteTexture = try Self.makeSolidTexture(device: dev, rgba: [255, 255, 255, 255])
        let openedArchive = Self.openBinaryArchive(device: dev)
        self.binaryArchive = openedArchive.archive
        self.binaryArchiveURL = openedArchive.url

        // Compile every pass's Metal MSL 2.4 shader library up front.
        var compiled: [CompiledPass] = []
        compiled.reserveCapacity(plan.passes.count)
        let compileOpts = MTLCompileOptions()
        compileOpts.languageVersion = .version2_4
        if #available(macOS 15.0, iOS 18.0, *) {
            compileOpts.mathMode = .safe
        } else {
            compileOpts.fastMathEnabled = false
        }
        for pass in plan.passes {
            guard let msl = pass.metalMsl, !msl.isEmpty else {
                throw DotworkError.shaderCompile("Pass \"\(pass.id)\" has no compiled metal_msl target.")
            }
            let lib: MTLLibrary
            do {
                lib = try dev.makeLibrary(source: msl, options: compileOpts)
            } catch {
                throw DotworkError.shaderCompile("Pass \"\(pass.id)\" MSL compile failed: \(error.localizedDescription)")
            }
            guard let vs = Self.resolveFunction(in: lib, preferred: "vs_main", fallbackPrefix: "vs_main_"),
                  let fs = Self.resolveFunction(in: lib, preferred: "fs_main", fallbackPrefix: "fs_main_") else {
                throw DotworkError.shaderCompile("Pass \"\(pass.id)\" MSL missing vs_main or fs_main (found: \(lib.functionNames.joined(separator: ", "))).")
            }
            compiled.append(CompiledPass(info: pass, library: lib, vsFunction: vs, fsFunction: fs))
        }
        self.compiledPasses = compiled

        // Preload any bundled image/mask slot textures.
        self.preloadSlotTextures()
    }

    private static func resolveFunction(in library: MTLLibrary, preferred: String, fallbackPrefix: String) -> MTLFunction? {
        if let exact = library.makeFunction(name: preferred) {
            return exact
        }
        if let mangled = library.functionNames.first(where: { $0.hasPrefix(fallbackPrefix) }) {
            return library.makeFunction(name: mangled)
        }
        return nil
    }

    private static func openBinaryArchive(device: MTLDevice) -> (archive: MTLBinaryArchive?, url: URL?) {
        guard let caches = FileManager.default.urls(for: .cachesDirectory, in: .userDomainMask).first else {
            return (nil, nil)
        }
        let dir = caches.appendingPathComponent("Dotwork", isDirectory: true)
        try? FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
        let url = dir.appendingPathComponent("pipelines.metallib")
        let desc = MTLBinaryArchiveDescriptor()
        if FileManager.default.fileExists(atPath: url.path) {
            desc.url = url
        }
        return (try? device.makeBinaryArchive(descriptor: desc), url)
    }

    private static func makeSolidTexture(device: MTLDevice, rgba: [UInt8]) throws -> MTLTexture {
        let desc = MTLTextureDescriptor.texture2DDescriptor(
            pixelFormat: .rgba8Unorm,
            width: 1,
            height: 1,
            mipmapped: false
        )
        desc.usage = [.shaderRead]
        desc.storageMode = .shared
        guard let tex = device.makeTexture(descriptor: desc) else {
            throw DotworkError.render("Failed to create 1x1 fallback texture.")
        }
        rgba.withUnsafeBytes { bytes in
            tex.replace(region: MTLRegionMake2D(0, 0, 1, 1), mipmapLevel: 0, withBytes: bytes.baseAddress!, bytesPerRow: 4)
        }
        return tex
    }

    private func preloadSlotTextures() {
        for asset in session.media {
            for use in asset.uses where use.use == "slot" {
                guard let slotId = use.slot else { continue }
                if let data = session.assetData(forKey: asset.key),
                   let tex = decodeTexture(from: data) {
                    slotTextures[slotId] = tex
                }
            }
        }
    }

    public func setSlotTexture(_ slotId: String, texture: MTLTexture?) {
        stateLock.lock()
        defer { stateLock.unlock() }
        if let texture {
            slotTextures[slotId] = texture
        } else {
            slotTextures.removeValue(forKey: slotId)
        }
    }

    public func setSlotImage(_ slotId: String, imageData: Data) {
        if let tex = decodeTexture(from: imageData) {
            stateLock.lock()
            slotTextures[slotId] = tex
            stateLock.unlock()
        }
    }

    private func decodeTexture(from data: Data) -> MTLTexture? {
        guard let source = CGImageSourceCreateWithData(data as CFData, nil) else {
            return nil
        }
        let rawImage: CGImage?
        if let props = CGImageSourceCopyPropertiesAtIndex(source, 0, nil) as? [CFString: Any],
           let pw = props[kCGImagePropertyPixelWidth] as? Int,
           let ph = props[kCGImagePropertyPixelHeight] as? Int,
           max(pw, ph) > Self.maxDecodedTextureDimension {
            let thumbOpts: [CFString: Any] = [
                kCGImageSourceCreateThumbnailFromImageAlways: true,
                kCGImageSourceCreateThumbnailWithTransform: true,
                kCGImageSourceThumbnailMaxPixelSize: Self.maxDecodedTextureDimension,
            ]
            rawImage = CGImageSourceCreateThumbnailAtIndex(source, 0, thumbOpts as CFDictionary)
        } else {
            rawImage = CGImageSourceCreateImageAtIndex(source, 0, nil)
        }
        guard let cgImage = rawImage else {
            return nil
        }
        let width = min(cgImage.width, Self.maxDecodedTextureDimension)
        let height = min(cgImage.height, Self.maxDecodedTextureDimension)
        guard width > 0, height > 0 else { return nil }
        var pixels = [UInt8](repeating: 0, count: width * height * 4)
        let colorSpace = CGColorSpaceCreateDeviceRGB()
        let bitmapInfo = CGImageAlphaInfo.premultipliedLast.rawValue | CGBitmapInfo.byteOrder32Big.rawValue
        guard let ctx = CGContext(
            data: &pixels,
            width: width,
            height: height,
            bitsPerComponent: 8,
            bytesPerRow: width * 4,
            space: colorSpace,
            bitmapInfo: bitmapInfo
        ) else {
            return nil
        }
        ctx.draw(cgImage, in: CGRect(x: 0, y: 0, width: width, height: height))

        let desc = MTLTextureDescriptor.texture2DDescriptor(
            pixelFormat: .rgba8Unorm,
            width: width,
            height: height,
            mipmapped: false
        )
        desc.usage = [.shaderRead]
        desc.storageMode = .shared
        guard let tex = device.makeTexture(descriptor: desc) else { return nil }
        pixels.withUnsafeBytes { bytes in
            tex.replace(
                region: MTLRegionMake2D(0, 0, width, height),
                mipmapLevel: 0,
                withBytes: bytes.baseAddress!,
                bytesPerRow: width * 4
            )
        }
        return tex
    }

    private func pipeline(forPass index: Int, pixelFormat: MTLPixelFormat) throws -> MTLRenderPipelineState {
        let key = PipelineKey(passIndex: index, pixelFormat: pixelFormat.rawValue)
        if let existing = pipelines[key] {
            return existing
        }
        let pass = compiledPasses[index]
        let desc = MTLRenderPipelineDescriptor()
        desc.vertexFunction = pass.vsFunction
        desc.fragmentFunction = pass.fsFunction
        desc.colorAttachments[0].pixelFormat = pixelFormat
        if let archive = binaryArchive {
            desc.binaryArchives = [archive]
        }
        let pso = try device.makeRenderPipelineState(descriptor: desc)
        pipelines[key] = pso
        if let archive = binaryArchive, let archiveURL = binaryArchiveURL,
           let descCopy = desc.copy() as? MTLRenderPipelineDescriptor {
            scheduleArchiveAddAndSerialize(archive: archive, descriptor: descCopy, destinationURL: archiveURL)
        }
        return pso
    }

    private static let copyBlitMSL = """
    #include <metal_stdlib>
    using namespace metal;
    struct CopyOut { float4 pos [[position]]; float2 uv; };
    vertex CopyOut dw_copy_vs(uint vid [[vertex_id]]) {
        float2 p = float2((vid == 1) ? 3.0 : -1.0, (vid == 2) ? 3.0 : -1.0);
        CopyOut o;
        o.pos = float4(p, 0.0, 1.0);
        o.uv = float2((p.x + 1.0) * 0.5, 1.0 - (p.y + 1.0) * 0.5);
        return o;
    }
    fragment float4 dw_copy_fs(CopyOut in [[stage_in]], texture2d<float> src [[texture(0)]], sampler samp [[sampler(0)]]) {
        return src.sample(samp, in.uv);
    }
    """

    private func copyPipeline(for pixelFormat: MTLPixelFormat) throws -> MTLRenderPipelineState {
        let key = pixelFormat.rawValue
        if let existing = copyPipelines[key] { return existing }
        let lib = try device.makeLibrary(source: Self.copyBlitMSL, options: nil)
        guard let vs = lib.makeFunction(name: "dw_copy_vs"),
              let fs = lib.makeFunction(name: "dw_copy_fs") else {
            throw DotworkError.shaderCompile("Failed to build internal format-conversion copy shader.")
        }
        let desc = MTLRenderPipelineDescriptor()
        desc.vertexFunction = vs
        desc.fragmentFunction = fs
        desc.colorAttachments[0].pixelFormat = pixelFormat
        let pso = try device.makeRenderPipelineState(descriptor: desc)
        copyPipelines[key] = pso
        return pso
    }

    private func scheduleArchiveAddAndSerialize(
        archive: MTLBinaryArchive,
        descriptor: MTLRenderPipelineDescriptor,
        destinationURL: URL
    ) {
        #if targetEnvironment(simulator)
        // iOS 26 Simulator's MTLSimDriver aborts inside `MTLBinaryArchive.serialize(to:)`
        // with `Target device architecture is nil`; skip disk binary-archive caching on Simulator.
        return
        #else
        nonisolated(unsafe) let boxedArchive = archive
        nonisolated(unsafe) let boxedDesc = descriptor
        archiveWriteQueue.async {
            guard (try? boxedArchive.addRenderPipelineFunctions(descriptor: boxedDesc)) != nil else {
                return
            }
            let dir = destinationURL.deletingLastPathComponent()
            let tmpURL = dir.appendingPathComponent("pipelines.\(UUID().uuidString).tmp.metallib")
            do {
                try FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
                try boxedArchive.serialize(to: tmpURL)
                if FileManager.default.fileExists(atPath: destinationURL.path) {
                    _ = try FileManager.default.replaceItemAt(destinationURL, withItemAt: tmpURL)
                } else {
                    try FileManager.default.moveItem(at: tmpURL, to: destinationURL)
                }
            } catch {
                try? FileManager.default.removeItem(at: tmpURL)
            }
        }
        #endif
    }

    private func ensureTarget(
        forPass index: Int,
        pass: DotworkPassInfo,
        width: Int,
        height: Int,
        commandBuffer: MTLCommandBuffer,
        resample: Bool
    ) throws -> PassTargets {
        let w = max(1, width)
        let h = max(1, height)
        let previous = passTargets[index]
        if let existing = previous, existing.width == w, existing.height == h {
            return existing
        }
        let pixelFormat: MTLPixelFormat = pass.output.format == "rgba16_float" ? .rgba16Float : .rgba8Unorm
        let makeTex = { () throws -> MTLTexture in
            let desc = MTLTextureDescriptor.texture2DDescriptor(
                pixelFormat: pixelFormat,
                width: w,
                height: h,
                mipmapped: false
            )
            desc.usage = [.renderTarget, .shaderRead]
            desc.storageMode = .shared
            guard let tex = self.device.makeTexture(descriptor: desc) else {
                throw DotworkError.render("Failed to allocate pass texture for \(pass.id).")
            }
            return tex
        }
        let count = pass.feedback != nil ? 2 : 1
        var textures: [MTLTexture] = []
        for _ in 0..<count {
            textures.append(try makeTex())
        }
        var initialized = Array(repeating: false, count: textures.count)
        if resample,
           let prev = previous,
           prev.readIndex < prev.initialized.count,
           prev.initialized[prev.readIndex],
           let dstTex = textures.first {
            let srcTex = prev.textures[prev.readIndex]
            let copyPso = try copyPipeline(for: dstTex.pixelFormat)
            let rp = MTLRenderPassDescriptor()
            rp.colorAttachments[0].texture = dstTex
            rp.colorAttachments[0].loadAction = .dontCare
            rp.colorAttachments[0].storeAction = .store
            if let copyEnc = commandBuffer.makeRenderCommandEncoder(descriptor: rp) {
                copyEnc.setRenderPipelineState(copyPso)
                copyEnc.setFragmentTexture(srcTex, index: 0)
                copyEnc.setFragmentSamplerState(sampler, index: 0)
                copyEnc.drawPrimitives(type: .triangle, vertexStart: 0, vertexCount: 3)
                copyEnc.endEncoding()
                initialized[0] = true
            }
        }
        let created = PassTargets(textures: textures, initialized: initialized, width: w, height: h, readIndex: 0)
        passTargets[index] = created
        return created
    }

    /// Evaluates the session into the shared uniform arena (0 heap allocations) and encodes
    /// all live passes up to `stopAtPass` (or the final output pass if `nil`) into `commandBuffer`.
    /// Returns the target `frameRateHz` (`0` = idle, `60` = ambient, `120` = interactive).
    @discardableResult
    public func encodeFrame(
        into commandBuffer: MTLCommandBuffer,
        target: MTLTexture,
        stopAtPass: String? = nil
    ) throws -> UInt32 {
        inFlightSemaphore.wait()
        var handoffToGPU = false
        defer {
            if !handoffToGPU {
                inFlightSemaphore.signal()
            }
        }

        stateLock.lock()
        defer { stateLock.unlock() }

        let arenaBuffer = arenaBuffers[arenaSlotIndex]
        arenaSlotIndex = (arenaSlotIndex + 1) % arenaBuffers.count

        let arenaPtr = UnsafeMutableRawBufferPointer(start: arenaBuffer.contents(), count: arenaBuffer.length)
        let hz: UInt32 = try flagsStorage.withUnsafeMutableBufferPointer { flagsBuf in
            try session.evalFrame(into: arenaPtr, flags: flagsBuf)
        }

        let lastIndex: Int
        if let stopId = stopAtPass,
           let idx = compiledPasses.firstIndex(where: { $0.info.id == stopId || $0.info.node == stopId }) {
            lastIndex = idx
        } else {
            lastIndex = compiledPasses.count - 1
        }
        guard lastIndex >= 0 else { return hz }

        for idx in 0...lastIndex {
            let compiled = compiledPasses[idx]
            let info = compiled.info
            let isFinal = (idx == lastIndex)
            let passFlags = flagsStorage[idx]

            let destTex: MTLTexture
            if isFinal && info.feedback == nil {
                destTex = target
            } else {
                let w = passFlags.width_px > 0 ? Int(passFlags.width_px) : max(1, Int(Double(target.width) * info.output.scale))
                let h = passFlags.height_px > 0 ? Int(passFlags.height_px) : max(1, Int(Double(target.height) * info.output.scale))
                var targets = try ensureTarget(
                    forPass: idx,
                    pass: info,
                    width: w,
                    height: h,
                    commandBuffer: commandBuffer,
                    resample: passFlags.feedback_resample != 0
                )
                let writeIdx = targets.textures.count > 1 ? (1 - targets.readIndex) : 0
                destTex = targets.textures[writeIdx]
                targets.initialized[writeIdx] = true
                targets.readIndex = writeIdx
                passTargets[idx] = targets
            }

            let pso = try pipeline(forPass: idx, pixelFormat: destTex.pixelFormat)
            let rpd = MTLRenderPassDescriptor()
            rpd.colorAttachments[0].texture = destTex
            rpd.colorAttachments[0].loadAction = .clear
            rpd.colorAttachments[0].clearColor = MTLClearColorMake(0, 0, 0, 0)
            rpd.colorAttachments[0].storeAction = .store

            guard let enc = commandBuffer.makeRenderCommandEncoder(descriptor: rpd) else {
                throw DotworkError.render("Failed to create Metal render encoder for pass \(info.id).")
            }
            enc.setRenderPipelineState(pso)

            let frameOffset = info.frameOffset ?? 0
            let paramsOffset = info.paramsOffset ?? 0
            enc.setVertexBuffer(arenaBuffer, offset: frameOffset, index: 0)
            enc.setVertexBuffer(arenaBuffer, offset: paramsOffset, index: 1)
            enc.setFragmentBuffer(arenaBuffer, offset: frameOffset, index: 0)
            enc.setFragmentBuffer(arenaBuffer, offset: paramsOffset, index: 1)

            for input in info.inputs {
                guard let slot = input.textureSlot else { continue }
                let tex = resolveInputTexture(input: input, currentPassIndex: idx, feedbackClear: passFlags.feedback_clear != 0)
                enc.setFragmentTexture(tex, index: Int(slot))
                enc.setFragmentSamplerState(sampler, index: Int(slot))
            }

            enc.drawPrimitives(type: .triangle, vertexStart: 0, vertexCount: 3)
            enc.endEncoding()

            // If the final pass has feedback enabled, copy into `target`: fast blit when formats
            // match, or GPU format-converting fullscreen copy when they differ (e.g. rgba16Float -> bgra8Unorm).
            if isFinal && info.feedback != nil && destTex !== target {
                if destTex.pixelFormat == target.pixelFormat {
                    if let blit = commandBuffer.makeBlitCommandEncoder() {
                        let copyW = min(destTex.width, target.width)
                        let copyH = min(destTex.height, target.height)
                        blit.copy(
                            from: destTex,
                            sourceSlice: 0,
                            sourceLevel: 0,
                            sourceOrigin: MTLOrigin(x: 0, y: 0, z: 0),
                            sourceSize: MTLSize(width: copyW, height: copyH, depth: 1),
                            to: target,
                            destinationSlice: 0,
                            destinationLevel: 0,
                            destinationOrigin: MTLOrigin(x: 0, y: 0, z: 0)
                        )
                        blit.endEncoding()
                    }
                } else {
                    let copyPso = try copyPipeline(for: target.pixelFormat)
                    let rp = MTLRenderPassDescriptor()
                    rp.colorAttachments[0].texture = target
                    rp.colorAttachments[0].loadAction = .dontCare
                    rp.colorAttachments[0].storeAction = .store
                    if let copyEnc = commandBuffer.makeRenderCommandEncoder(descriptor: rp) {
                        copyEnc.setRenderPipelineState(copyPso)
                        copyEnc.setFragmentTexture(destTex, index: 0)
                        copyEnc.setFragmentSamplerState(sampler, index: 0)
                        copyEnc.drawPrimitives(type: .triangle, vertexStart: 0, vertexCount: 3)
                        copyEnc.endEncoding()
                    }
                }
            }
        }

        let semaphore = inFlightSemaphore
        commandBuffer.addCompletedHandler { _ in
            semaphore.signal()
        }
        handoffToGPU = true
        return hz
    }

    private func resolveInputTexture(input: DotworkPassInput, currentPassIndex: Int, feedbackClear: Bool) -> MTLTexture {
        switch input.source.kind {
        case "pass":
            if let srcIdx = input.source.passIndex,
               let t = passTargets[srcIdx],
               t.readIndex < t.initialized.count,
               t.initialized[t.readIndex] {
                return t.textures[t.readIndex]
            }
            return clearTexture
        case "feedback":
            if feedbackClear {
                return clearTexture
            }
            if let t = passTargets[currentPassIndex], t.textures.count > 1 {
                let prevIdx = 1 - t.readIndex
                if prevIdx < t.initialized.count, t.initialized[prevIdx] {
                    return t.textures[prevIdx]
                }
            }
            return clearTexture
        case "slot":
            if let slotName = input.source.slot {
                if let tex = slotTextures[slotName] {
                    return tex
                }
                return slotName.lowercased().contains("mask") ? whiteTexture : clearTexture
            }
            return clearTexture
        default:
            return clearTexture
        }
    }

    /// Renders one frame offscreen to a `CGImage` (for tests, thumbnails, and headless capture).
    public func renderOffscreen(
        width: Int,
        height: Int,
        scale: Double = 1.0,
        stopAtPass: String? = nil
    ) throws -> CGImage {
        let pxW = max(1, Int(Double(width) * scale))
        let pxH = max(1, Int(Double(height) * scale))
        session.setSurface(widthPoints: Double(width), heightPoints: Double(height), scale: scale)

        let desc = MTLTextureDescriptor.texture2DDescriptor(
            pixelFormat: .bgra8Unorm,
            width: pxW,
            height: pxH,
            mipmapped: false
        )
        desc.usage = [.renderTarget, .shaderRead]
        desc.storageMode = .shared
        guard let target = device.makeTexture(descriptor: desc) else {
            throw DotworkError.render("Failed to create offscreen target texture.")
        }
        guard let cmd = commandQueue.makeCommandBuffer() else {
            throw DotworkError.render("Failed to create Metal command buffer.")
        }
        _ = try encodeFrame(into: cmd, target: target, stopAtPass: stopAtPass)
        cmd.commit()
        cmd.waitUntilCompleted()
        if cmd.status == .error {
            throw DotworkError.render("Metal offscreen command buffer failed: \(cmd.error?.localizedDescription ?? "unknown error")")
        }

        var bytes = [UInt8](repeating: 0, count: pxW * pxH * 4)
        target.getBytes(&bytes, bytesPerRow: pxW * 4, from: MTLRegionMake2D(0, 0, pxW, pxH), mipmapLevel: 0)

        let colorSpace = CGColorSpaceCreateDeviceRGB()
        let bitmapInfo = CGBitmapInfo.byteOrder32Little.rawValue | CGImageAlphaInfo.premultipliedFirst.rawValue
        guard let provider = CGDataProvider(data: Data(bytes) as CFData),
              let image = CGImage(
                  width: pxW,
                  height: pxH,
                  bitsPerComponent: 8,
                  bitsPerPixel: 32,
                  bytesPerRow: pxW * 4,
                  space: colorSpace,
                  bitmapInfo: CGBitmapInfo(rawValue: bitmapInfo),
                  provider: provider,
                  decode: nil,
                  shouldInterpolate: false,
                  intent: .defaultIntent
              ) else {
            throw DotworkError.render("Failed to build CGImage from offscreen Metal texture.")
        }
        return image
    }
}
