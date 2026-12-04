import Metal

/// Draws a texture smaller, smoothly. The look is drawn once at the canvas's full size, its mipmaps
/// are filled, and this samples them trilinearly into a smaller target, so every target pixel averages
/// the canvas pixels under it. Sampling the full-size picture directly (what Core Animation does when it
/// shrinks a layer) picks a few pixels and skips the rest, so fine patterns shimmer as the zoom changes.
final class MetalResampler {
    /// Ready once `load()` finished; nil before, or if the shader failed to build.
    private(set) static var shared: MetalResampler?
    private static var loading: Task<Void, Never>?

    let pipeline: any MTLRenderPipelineState
    let sampler: any MTLSamplerState

    nonisolated static let source = """
    #include <metal_stdlib>
    using namespace metal;
    struct LTResampleOut { float4 position [[position]]; float2 uv; };
    vertex LTResampleOut lt_resample_vertex(uint vid [[vertex_id]]) {
        float2 p = float2((vid << 1) & 2, vid & 2);
        LTResampleOut out;
        out.position = float4(p * float2(2, -2) + float2(-1, 1), 0, 1);
        out.uv = p;
        return out;
    }
    // Four trilinear taps a quarter of a target pixel from its centre, each from the mip level half as
    // coarse as one tap alone would use: closer to the area average, with less blur.
    fragment float4 lt_resample(LTResampleOut in [[stage_in]], texture2d<float> source [[texture(0)]],
                                sampler smooth [[sampler(0)]]) {
        float2 size = float2(source.get_width(), source.get_height());
        float2 pixel = float2(dfdx(in.uv.x), dfdy(in.uv.y));
        float footprint = max(abs(pixel.x) * size.x, abs(pixel.y) * size.y);
        float lod = max(0.0, log2(footprint * 0.5));
        float2 q = pixel * 0.25;
        float4 c = source.sample(smooth, in.uv + float2(-q.x, -q.y), level(lod))
                 + source.sample(smooth, in.uv + float2( q.x, -q.y), level(lod))
                 + source.sample(smooth, in.uv + float2(-q.x,  q.y), level(lod))
                 + source.sample(smooth, in.uv + float2( q.x,  q.y), level(lod));
        return c * 0.25;
    }
    """

    /// Builds the shader on the calling thread. Tests use this; the app uses `load()`.
    convenience init(device: any MTLDevice) throws {
        let library = try device.makeLibrary(source: Self.source, options: MTLCompileOptions())
        let pipeline = try device.makeRenderPipelineState(descriptor: Self.descriptor(library))
        self.init(pipeline: pipeline, device: device)
    }

    private init(pipeline: any MTLRenderPipelineState, device: any MTLDevice) {
        self.pipeline = pipeline
        let sampler = MTLSamplerDescriptor()
        sampler.minFilter = .linear
        sampler.magFilter = .linear
        sampler.mipFilter = .linear
        sampler.sAddressMode = .clampToEdge
        sampler.tAddressMode = .clampToEdge
        self.sampler = device.makeSamplerState(descriptor: sampler)!
    }

    private nonisolated static func descriptor(_ library: any MTLLibrary) -> MTLRenderPipelineDescriptor {
        let descriptor = MTLRenderPipelineDescriptor()
        descriptor.vertexFunction = library.makeFunction(name: "lt_resample_vertex")
        descriptor.fragmentFunction = library.makeFunction(name: "lt_resample")
        descriptor.colorAttachments[0].pixelFormat = MetalCanvasView.pixelFormat
        return descriptor
    }

    /// Build the shader once, off the main thread.
    static func load() async {
        if shared != nil { return }
        if let loading { return await loading.value }
        let device = MetalContext.shared.device
        let task = Task {
            if let pipeline = try? await compile(on: device) { shared = MetalResampler(pipeline: pipeline.value, device: device) }
        }
        loading = task
        await task.value
    }

    @concurrent
    private static func compile(on device: any MTLDevice) async throws -> UncheckedSendable<any MTLRenderPipelineState> {
        let library = try await device.makeLibrary(source: source, options: MTLCompileOptions())
        return UncheckedSendable(value: try await device.makeRenderPipelineState(descriptor: descriptor(library)))
    }

    /// A texture at `size` with room for mipmaps, to draw the look into and resample from. GPU only.
    static func fullTexture(_ size: CGSize, device: any MTLDevice) -> (any MTLTexture)? {
        let descriptor = MTLTextureDescriptor.texture2DDescriptor(pixelFormat: MetalCanvasView.pixelFormat,
                                                                  width: Int(size.width), height: Int(size.height), mipmapped: true)
        descriptor.usage = [.renderTarget, .shaderRead]
        descriptor.storageMode = .private
        return device.makeTexture(descriptor: descriptor)
    }

    /// Fill the mip levels below level 0 from level 0.
    static func encodeMipmaps(_ texture: any MTLTexture, into buffer: any MTLCommandBuffer) {
        guard texture.mipmapLevelCount > 1, let blit = buffer.makeBlitCommandEncoder() else { return }
        blit.generateMipmaps(for: texture)
        blit.endEncoding()
    }

    /// Draw all of `source` (with its mipmaps filled) over all of `target`.
    func encode(from source: any MTLTexture, into target: any MTLTexture, buffer: any MTLCommandBuffer) {
        let pass = MTLRenderPassDescriptor()
        pass.colorAttachments[0].texture = target
        pass.colorAttachments[0].loadAction = .dontCare
        pass.colorAttachments[0].storeAction = .store
        guard let encoder = buffer.makeRenderCommandEncoder(descriptor: pass) else { return }
        encoder.setRenderPipelineState(pipeline)
        encoder.setFragmentTexture(source, index: 0)
        encoder.setFragmentSamplerState(sampler, index: 0)
        encoder.drawPrimitives(type: .triangle, vertexStart: 0, vertexCount: 3)
        encoder.endEncoding()
    }

    /// The drawable size for a canvas shown at `scale` device pixels per canvas pixel: what the screen
    /// shows, never more than the canvas's own pixels, never less than one pixel.
    nonisolated static func drawableSize(canvas: CGSize, scale: CGFloat) -> CGSize {
        let s = scale.isFinite ? min(1, max(0, scale)) : 1
        return CGSize(width: max(1, min(canvas.width, (canvas.width * s).rounded(.up))),
                      height: max(1, min(canvas.height, (canvas.height * s).rounded(.up))))
    }
}
