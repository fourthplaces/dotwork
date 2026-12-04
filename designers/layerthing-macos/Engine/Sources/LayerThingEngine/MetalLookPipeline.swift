import Foundation
import Metal

/// The one way a Metal look is compiled and drawn, shared by offline rendering, the Mac host's canvas
/// and the iOS player: the source from `MetalSource.build`, `lt_vertex` and `look_main`, one full-screen
/// triangle into a target cleared to black, `LTFrame` at fragment buffer 0 and `LTDials` (as
/// `MetalSource.pack` lays them out) at fragment buffer 1.
public enum MetalLookPipeline {
    /// Dials up to this many bytes go inline with `setFragmentBytes`; more get their own buffer.
    static let inlineDialBytes = 4096

    /// `LTFrame` as Metal lays it out: 16 bytes.
    struct Frame {
        var size: SIMD2<Float>
        var time: Float
        var seconds: Float
    }

    /// The pipeline drawing `source`'s `look_main` into targets of `pixelFormat`. Throws the compiler's
    /// messages, or a missing entry point, as a `CommandError`.
    public static func compile(source: String, device: any MTLDevice, pixelFormat: MTLPixelFormat) throws -> any MTLRenderPipelineState {
        let library = try library(source: source, device: device)
        guard let vertex = library.makeFunction(name: "lt_vertex") else {
            throw CommandError("The source has no lt_vertex function; it should come from the prelude.")
        }
        guard let fragment = library.makeFunction(name: "look_main") else {
            throw CommandError("The look has no fragment function named look_main.")
        }
        let descriptor = MTLRenderPipelineDescriptor()
        descriptor.vertexFunction = vertex
        descriptor.fragmentFunction = fragment
        descriptor.colorAttachments[0].pixelFormat = pixelFormat
        do {
            return try device.makeRenderPipelineState(descriptor: descriptor)
        } catch {
            throw CommandError("Metal couldn't build the pipeline: \(error.localizedDescription)")
        }
    }

    /// Encodes one frame into `commands`: `target` cleared to black, then the look drawn over all of it.
    /// `dials` are packed `LTDials` values (`MetalSource.pack`); none still binds one zero field. The
    /// caller commits, presents or reads back.
    public static func encode(pipeline: any MTLRenderPipelineState, target: any MTLTexture, commands: any MTLCommandBuffer,
                              time: Double, seconds: Double, dials: [SIMD4<Float>]) throws {
        let pass = MTLRenderPassDescriptor()
        pass.colorAttachments[0].texture = target
        pass.colorAttachments[0].loadAction = .clear
        pass.colorAttachments[0].clearColor = MTLClearColor(red: 0, green: 0, blue: 0, alpha: 1)
        pass.colorAttachments[0].storeAction = .store
        guard let encoder = commands.makeRenderCommandEncoder(descriptor: pass) else {
            throw CommandError("Metal couldn't start drawing.")
        }
        var frame = Frame(size: SIMD2(Float(target.width), Float(target.height)), time: Float(time), seconds: Float(seconds))
        let packed = dials.isEmpty ? [SIMD4<Float>.zero] : dials
        let dialBytes = packed.count * MemoryLayout<SIMD4<Float>>.stride
        encoder.setRenderPipelineState(pipeline)
        encoder.setFragmentBytes(&frame, length: MemoryLayout<Frame>.stride, index: 0)
        if dialBytes <= inlineDialBytes {
            packed.withUnsafeBytes { encoder.setFragmentBytes($0.baseAddress!, length: $0.count, index: 1) }
        } else {
            guard let buffer = packed.withUnsafeBytes({ pipeline.device.makeBuffer(bytes: $0.baseAddress!, length: $0.count) }) else {
                encoder.endEncoding()
                throw CommandError("Metal couldn't hold \(packed.count) dials.")
            }
            encoder.setFragmentBuffer(buffer, offset: 0, index: 1)
        }
        encoder.drawPrimitives(type: .triangle, vertexStart: 0, vertexCount: 3)
        encoder.endEncoding()
    }

    /// The library, or the compiler's messages as a plain error.
    static func library(source: String, device: any MTLDevice) throws -> any MTLLibrary {
        do {
            return try device.makeLibrary(source: source, options: nil)
        } catch {
            var message = error.localizedDescription
            let prefix = "Compilation failed:"
            if message.hasPrefix(prefix) { message = String(message.dropFirst(prefix.count)) }
            throw CommandError(message.trimmingCharacters(in: .whitespacesAndNewlines))
        }
    }
}
