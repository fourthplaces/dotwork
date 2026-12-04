import CoreGraphics
import Metal

/// Shrinks a Metal canvas's full-size frame to the size it shows at, through its mipmaps.
///
/// A layer shrunk by Core Animation picks one bilinear sample per screen pixel, so fine patterns alias
/// and shimmer as the board pans and zooms. Here each screen pixel averages its whole footprint on the
/// canvas: up to 4 × 4 taps spread over the footprint, each a trilinear read from the mip level whose
/// texels are about the size of the gap between taps.
final class MetalResampler {
    /// Made by `load()`, for every Metal canvas to share.
    private(set) static var shared: MetalResampler?

    let pipeline: any MTLRenderPipelineState
    let sampler: any MTLSamplerState

    /// What the vertex stage hands the fragment stage, as the shader declares it.
    struct LTResampleOut {
        var position: SIMD4<Float>
    }

    private static let source = """
    #include <metal_stdlib>
    using namespace metal;

    struct LTResampleOut { float4 position [[position]]; };
    struct LTResampleSizes { float2 source; float2 target; };

    vertex LTResampleOut lt_resample_vertex(uint vid [[vertex_id]]) {
        float2 corner = float2(float((vid << 1) & 2), float(vid & 2));
        LTResampleOut out;
        out.position = float4(corner * 2.0 - 1.0, 0.0, 1.0);
        return out;
    }

    fragment float4 lt_resample_fragment(LTResampleOut in [[stage_in]],
                                         texture2d<float> source [[texture(0)]],
                                         sampler smooth [[sampler(0)]],
                                         constant LTResampleSizes& sizes [[buffer(0)]]) {
        float2 footprint = sizes.source / sizes.target;      // canvas pixels per target pixel
        float2 corner = floor(in.position.xy) * footprint;   // the footprint's top-left, in canvas pixels
        float widest = max(footprint.x, footprint.y);
        int taps = clamp(int(ceil(widest - 0.0001)), 1, 4);
        float2 cell = footprint / float(taps);
        float lod = max(0.0, log2(max(max(cell.x, cell.y), 1.0)));
        float maxLevel = float(source.get_num_mip_levels() - 1);
        lod = min(lod, maxLevel);
        float4 sum = float4(0.0);
        for (int y = 0; y < taps; y++) {
            for (int x = 0; x < taps; x++) {
                float2 at = corner + (float2(float(x), float(y)) + 0.5) * cell;
                sum += source.sample(smooth, at / sizes.source, level(lod));
            }
        }
        float4 color = sum / float(taps * taps);
        return float4(color.rgb, 1.0);
    }
    """

    private init(pipeline: any MTLRenderPipelineState, sampler: any MTLSamplerState) {
        self.pipeline = pipeline
        self.sampler = sampler
    }

    convenience init(device: any MTLDevice) throws {
        let library = try device.makeLibrary(source: Self.source, options: nil)
        let describe = MTLRenderPipelineDescriptor()
        describe.label = "LayerThing resample"
        describe.vertexFunction = library.makeFunction(name: "lt_resample_vertex")
        describe.fragmentFunction = library.makeFunction(name: "lt_resample_fragment")
        describe.colorAttachments[0].pixelFormat = MetalCanvasView.pixelFormat
        let pipeline = try device.makeRenderPipelineState(descriptor: describe)

        let sampling = MTLSamplerDescriptor()
        sampling.minFilter = .linear
        sampling.magFilter = .linear
        sampling.mipFilter = .linear
        sampling.sAddressMode = .clampToEdge
        sampling.tAddressMode = .clampToEdge
        sampling.normalizedCoordinates = true
        guard let sampler = device.makeSamplerState(descriptor: sampling) else {
            throw MetalResamplerError.noSampler
        }
        self.init(pipeline: pipeline, sampler: sampler)
    }

    /// Builds the shared resampler once, off the first frame's path.
    static func load() async {
        guard shared == nil, let device = MetalContext.shared?.device else { return }
        shared = try? MetalResampler(device: device)
    }

    /// The resampler for `device`: the shared one, made now if `load()` hasn't run.
    static func resampler(for device: any MTLDevice) -> MetalResampler? {
        if let shared, shared.pipeline.device === device { return shared }
        let made = try? MetalResampler(device: device)
        if shared == nil, MetalContext.shared?.device === device { shared = made }
        return made
    }

    /// A private, mipmapped texture at the canvas's full size that a look draws into and the resampler reads.
    static func fullTexture(_ size: CGSize, device: any MTLDevice) -> (any MTLTexture)? {
        let width = max(1, Int(size.width.rounded())), height = max(1, Int(size.height.rounded()))
        let limit = 16384
        guard width <= limit, height <= limit else { return nil }
        let describe = MTLTextureDescriptor.texture2DDescriptor(pixelFormat: MetalCanvasView.pixelFormat, width: width,
                                                                height: height, mipmapped: true)
        describe.usage = [.renderTarget, .shaderRead]
        describe.storageMode = .private
        let texture = device.makeTexture(descriptor: describe)
        texture?.label = "LayerThing canvas"
        return texture
    }

    /// Fills the texture's smaller mip levels from its full-size level.
    static func encodeMipmaps(_ texture: any MTLTexture, into buffer: any MTLCommandBuffer) {
        guard texture.mipmapLevelCount > 1, let blit = buffer.makeBlitCommandEncoder() else { return }
        blit.label = "LayerThing mipmaps"
        blit.generateMipmaps(for: texture)
        blit.endEncoding()
    }

    /// Draws `source` (mipmapped) shrunk or stretched to fill `target`.
    func encode(from source: any MTLTexture, into target: any MTLTexture, buffer: any MTLCommandBuffer) {
        let pass = MTLRenderPassDescriptor()
        pass.colorAttachments[0].texture = target
        pass.colorAttachments[0].loadAction = .dontCare
        pass.colorAttachments[0].storeAction = .store
        guard let encoder = buffer.makeRenderCommandEncoder(descriptor: pass) else { return }
        encoder.label = "LayerThing resample"
        encoder.setRenderPipelineState(pipeline)
        var sizes = SIMD4<Float>(Float(source.width), Float(source.height), Float(target.width), Float(target.height))
        encoder.setFragmentBytes(&sizes, length: MemoryLayout<SIMD4<Float>>.stride, index: 0)
        encoder.setFragmentTexture(source, index: 0)
        encoder.setFragmentSamplerState(sampler, index: 0)
        encoder.drawPrimitives(type: .triangle, vertexStart: 0, vertexCount: 3)
        encoder.endEncoding()
    }

    /// The drawable for a canvas shown at `scale` device pixels per canvas pixel: as many pixels as show on
    /// screen, never more than the canvas has, never fewer than one. A scale that isn't a number shows the
    /// canvas at full size.
    nonisolated static func drawableSize(canvas: CGSize, scale: CGFloat) -> CGSize {
        let full = CGSize(width: max(1, canvas.width.rounded()), height: max(1, canvas.height.rounded()))
        guard scale.isFinite else { return full }
        guard scale > 0 else { return CGSize(width: 1, height: 1) }
        func side(_ length: CGFloat) -> CGFloat {
            min(length, max(1, (length * scale - 1e-6).rounded(.up)))
        }
        return CGSize(width: side(full.width), height: side(full.height))
    }
}

enum MetalResamplerError: Error, CustomStringConvertible {
    case noSampler
    var description: String { "Metal couldn't make a sampler." }
}
