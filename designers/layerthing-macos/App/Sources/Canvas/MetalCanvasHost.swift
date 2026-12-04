import AppKit
import Metal
import QuartzCore
import LayerThingEngine

/// The GPU and one command queue, shared by every Metal canvas.
final class MetalContext {
    static let shared = MetalContext()
    let device: any MTLDevice
    let queue: any MTLCommandQueue

    private init() {
        guard let device = MTLCreateSystemDefaultDevice(), let queue = device.makeCommandQueue() else {
            fatalError("LayerThing needs a Metal GPU")
        }
        self.device = device
        self.queue = queue
    }
}

/// A Metal canvas. Builds the look's source per the calling convention, compiles it off the main thread,
/// and draws on demand only: after a dial change, a resize or a reload. A compile error keeps the last
/// good pipeline and frame and shows the error instead.
///
/// The drawable matches what the screen shows (zoom × backing scale, capped at the canvas's pixels).
/// Shown at full size or larger, the look draws straight into it. Shown smaller, the look draws at the
/// canvas's full size into a mipmapped texture and `MetalResampler` shrinks that into the drawable, so
/// `LTFrame.size` and `in.position` always count canvas pixels and fine patterns don't shimmer. A zoom
/// alone only resamples; the look draws again only when what it shows changes.
final class MetalCanvasHost: CanvasHosting {
    let canvas: CanvasModel
    private let metalView: MetalCanvasView
    /// The last pipeline that compiled, and the dial specs its `LTDials` was built from.
    private var pipeline: (state: any MTLRenderPipelineState, specs: [DialSpec])?
    private var generation = 0
    private var needsDraw = false
    private var displayLink: CADisplayLink?
    private let tick = DisplayLinkTarget()
    /// Source files the current output reads, relative to the look folder.
    private var sources: Set<String> = []
    /// The look at full size with mipmaps, kept while the canvas shows smaller than its pixels.
    private var full: (any MTLTexture)?
    /// What the look shows changed since `full` was drawn.
    private var fullStale = true
    /// Device pixels per canvas pixel on screen.
    private var displayScale: CGFloat = 1
    private(set) var gpuFrameTime: Double?
    private(set) var isFrozen = false
    var onStale: (() -> Void)?
    var onFrame: (() -> Void)?

    var view: NSView { metalView }
    var isActive = true {
        didSet {
            if isActive && needsDraw { setNeedsDraw() }
            if !isActive { dropFull() }
        }
    }

    init(canvas: CanvasModel) {
        self.canvas = canvas
        metalView = MetalCanvasView(frame: CGRect(origin: .zero, size: canvas.pixelSize))
        metalView.metalLayer.drawableSize = canvas.pixelSize
        tick.action = { [weak self] in self?.drawIfNeeded() }
        reload()
    }

    // MARK: - Compile

    func reload(restartClock: Bool) {
        guard let look = canvas.look, let folder = canvas.lookFolder, let output = canvas.output else { return }
        // A spice is a file in the spice drawer; a name can't climb out of it.
        if let bad = (output.spices ?? []).first(where: { !LookSchemeHandler.isSafeRelativePath($0) }) {
            canvas.status = .failed("Spice “\(bad)” isn’t a spice name: names can’t contain “..” or start with “/”.")
            return
        }
        sources = Set([output.entry] + (output.spices ?? []).map { "spices/metal/\($0).metal" })
        let source: String
        do {
            source = try MetalSource.build(look: look, output: output, lookFolder: folder, spicesFolder: AppResources.spices)
        } catch {
            canvas.status = .failed((error as? CommandError)?.message ?? error.localizedDescription)
            return
        }
        generation += 1
        let current = generation
        let specs = look.dials
        if pipeline == nil { canvas.status = .loading }
        Task {
            do {
                let state = try await Self.compile(source, on: MetalContext.shared.device)
                await MetalResampler.load()
                guard current == generation else { return }
                pipeline = (state.value, specs)
                applyDrawableSize()
                canvas.status = .ready
                // The first good build starts the canvas clock, and Canvas ▸ Reload restarts it so load
                // animations play. A live rebuild after a file change keeps the states where they are, and a
                // failed build leaves the clock alone, so states keep showing on the last good frame.
                if restartClock || !canvas.clockRunning { canvas.startClock() }
                contentChanged()
            } catch {
                guard current == generation else { return }
                canvas.status = .failed(Self.readable(error, source: source))
            }
        }
    }

    /// Compile and link on Metal's own threads; the main thread only waits.
    @concurrent
    private static func compile(_ source: String, on device: any MTLDevice) async throws -> UncheckedSendable<any MTLRenderPipelineState> {
        let library = try await device.makeLibrary(source: source, options: MTLCompileOptions())
        guard let vertex = library.makeFunction(name: "lt_vertex") else { throw CommandError("No lt_vertex function") }
        guard let fragment = library.makeFunction(name: "look_main") else {
            throw CommandError("The look has no fragment function named look_main")
        }
        let descriptor = MTLRenderPipelineDescriptor()
        descriptor.vertexFunction = vertex
        descriptor.fragmentFunction = fragment
        descriptor.colorAttachments[0].pixelFormat = MetalCanvasView.pixelFormat
        return UncheckedSendable(value: try await device.makeRenderPipelineState(descriptor: descriptor))
    }

    /// Compiler output as is: MetalSource's `#line` marks already name the look or spice file and its line.
    static func readable(_ error: any Error, source: String) -> String {
        if let error = error as? CommandError { return error.message }
        var text = (error as NSError).localizedDescription
        if text.hasPrefix("Compilation failed:") { text = String(text.dropFirst("Compilation failed:".count)) }
        return text.trimmingCharacters(in: .whitespacesAndNewlines)
    }

    // MARK: - Draw

    /// What the look shows changed: draw it again.
    private func contentChanged() {
        fullStale = true
        setNeedsDraw()
    }

    private func setNeedsDraw() {
        needsDraw = true
        guard isActive else { return }
        if displayLink == nil {
            let link = metalView.displayLink(target: tick, selector: #selector(DisplayLinkTarget.fire))
            link.add(to: .main, forMode: .common)
            displayLink = link
        }
        displayLink?.isPaused = false
    }

    private func drawIfNeeded() {
        displayLink?.isPaused = true
        guard needsDraw, isActive, let pipeline else { return }
        guard let drawable = metalView.metalLayer.nextDrawable(),
              let buffer = MetalContext.shared.queue.makeCommandBuffer() else { return }
        encodeShown(into: buffer, target: drawable.texture, pipeline: pipeline)
        buffer.present(drawable)
        recordGPUTime(buffer)
        buffer.commit()
        needsDraw = false
    }

    /// The canvas into `target`: straight in at full size, else through `full` and the resampler.
    private func encodeShown(into buffer: any MTLCommandBuffer, target: any MTLTexture, pipeline: (state: any MTLRenderPipelineState, specs: [DialSpec])) {
        let size = canvas.pixelSize
        guard target.width < Int(size.width) || target.height < Int(size.height), let resampler = MetalResampler.shared else {
            encode(into: buffer, target: target, pipeline: pipeline)
            dropFull()
            return
        }
        if full == nil || full?.width != Int(size.width) || full?.height != Int(size.height) {
            full = MetalResampler.fullTexture(size, device: MetalContext.shared.device)
            fullStale = true
        }
        guard let full else { return }
        if fullStale {
            encode(into: buffer, target: full, pipeline: pipeline)
            MetalResampler.encodeMipmaps(full, into: buffer)
            fullStale = false
        }
        resampler.encode(from: full, into: target, buffer: buffer)
        // A frozen canvas keeps only its last frame, not the texture behind it.
        if isFrozen { dropFull() }
    }

    private func dropFull() {
        full = nil
        fullStale = true
    }

    private func encode(into buffer: any MTLCommandBuffer, target: any MTLTexture, pipeline: (state: any MTLRenderPipelineState, specs: [DialSpec])) {
        let pass = MTLRenderPassDescriptor()
        pass.colorAttachments[0].texture = target
        pass.colorAttachments[0].loadAction = .clear
        pass.colorAttachments[0].clearColor = MTLClearColor(red: 0, green: 0, blue: 0, alpha: 1)
        pass.colorAttachments[0].storeAction = .store
        guard let encoder = buffer.makeRenderCommandEncoder(descriptor: pass) else { return }
        encoder.setRenderPipelineState(pipeline.state)
        // LTFrame { float2 size; float time; float seconds; }: size in pixels, time on the canvas clock
        // (seconds since the canvas loaded), seconds since the latest input change or tap. Every target the
        // look draws into is the canvas's full size, so the size is the canvas's.
        let now = CACurrentMediaTime()
        var frame = SIMD4<Float>(Float(target.width), Float(target.height),
                                 Float(canvas.canvasTime(at: now)), Float(canvas.secondsSinceInput(at: now)))
        encoder.setFragmentBytes(&frame, length: MemoryLayout<SIMD4<Float>>.stride, index: 0)
        let dials = MetalSource.pack(values: canvas.renderedValues, specs: pipeline.specs)
        dials.withUnsafeBytes { encoder.setFragmentBytes($0.baseAddress!, length: $0.count, index: 1) }
        encoder.drawPrimitives(type: .triangle, vertexStart: 0, vertexCount: 3)
        encoder.endEncoding()
    }

    /// Keep the GPU time of the buffer once it has run, for the model to read later.
    private func recordGPUTime(_ buffer: any MTLCommandBuffer) {
        buffer.addCompletedHandler { [weak self] done in
            guard done.status == .completed else { return }
            let seconds = done.gpuEndTime - done.gpuStartTime
            Task { @MainActor in self?.gpuFrameTime = seconds }
        }
    }

    // MARK: - Changes

    func dialsDidChange(_ ids: [String]) { contentChanged() }  // rendered values moved

    func lookDidReload(changed: [String]) {
        // The dial struct may have changed shape, so build again rather than just drawing.
        reload(restartClock: false)
    }

    func filesDidChange(_ paths: Set<String>) {
        if !paths.isDisjoint(with: sources) && !paths.contains(LookFile.lookName) { reload(restartClock: false) }
    }

    func sizeDidChange() {
        metalView.setFrameSize(canvas.pixelSize)
        applyDrawableSize()
        dropFull()
        contentChanged()
    }

    /// The board calls this once the view rests, so a pinch never redraws: Core Animation scales the
    /// last frame meanwhile.
    func setDisplayScale(_ scale: CGFloat) {
        displayScale = scale
        applyDrawableSize()
    }

    /// Without the resampler (its shader didn't build) the look always draws at full size.
    private func applyDrawableSize() {
        let scale = MetalResampler.shared == nil ? 1 : displayScale
        let wanted = MetalResampler.drawableSize(canvas: canvas.pixelSize, scale: scale)
        guard metalView.metalLayer.drawableSize != wanted else { return }
        metalView.metalLayer.drawableSize = wanted
        setNeedsDraw()
    }

    // MARK: - Freezing

    /// A Metal canvas keeps its last frame on its layer; freezing lets go of the full-size texture.
    /// Changes still draw, through a texture made for that frame.
    func freeze() async {
        isFrozen = true
        dropFull()
    }

    func thaw() {
        isFrozen = false
    }

    // MARK: - Snapshot

    private func goodPipeline() throws -> (state: any MTLRenderPipelineState, specs: [DialSpec]) {
        if let pipeline { return pipeline }
        if case .failed(let message) = canvas.status { throw CommandError("Canvas \(canvas.id) has no good frame yet: \(message)") }
        throw CommandError("Canvas \(canvas.id) hasn't compiled yet")
    }

    func snapshot() async throws -> CGImage {
        let pipeline = try goodPipeline()
        let size = canvas.pixelSize
        let w = Int(size.width), h = Int(size.height)
        let descriptor = MTLTextureDescriptor.texture2DDescriptor(pixelFormat: MetalCanvasView.pixelFormat, width: w, height: h, mipmapped: false)
        descriptor.usage = [.renderTarget]
        descriptor.storageMode = .shared
        guard let texture = MetalContext.shared.device.makeTexture(descriptor: descriptor),
              let buffer = MetalContext.shared.queue.makeCommandBuffer() else {
            throw CommandError("Can't make a \(w)×\(h) texture")
        }
        encode(into: buffer, target: texture, pipeline: pipeline)
        return try await finish(buffer, reading: texture)
    }

    /// Drawn at full size like a screenshot, so dot screens and grain look as they do on the canvas, then
    /// shrunk on the GPU. Only the small picture comes back to the CPU.
    func thumbnail(maxSide: CGFloat) async throws -> CGImage {
        let pipeline = try goodPipeline()
        guard let resampler = MetalResampler.shared else { return try CanvasImage.scaled(try await snapshot(), maxSide: maxSide) }
        let size = canvas.pixelSize
        let scale = min(1, maxSide / max(size.width, size.height))
        let w = max(1, Int((size.width * scale).rounded())), h = max(1, Int((size.height * scale).rounded()))
        let device = MetalContext.shared.device
        let descriptor = MTLTextureDescriptor.texture2DDescriptor(pixelFormat: MetalCanvasView.pixelFormat, width: w, height: h, mipmapped: false)
        descriptor.usage = [.renderTarget]
        descriptor.storageMode = .shared
        guard let small = device.makeTexture(descriptor: descriptor),
              let source = MetalResampler.fullTexture(size, device: device),
              let buffer = MetalContext.shared.queue.makeCommandBuffer() else {
            throw CommandError("Can't make a \(w)×\(h) texture")
        }
        encode(into: buffer, target: source, pipeline: pipeline)
        MetalResampler.encodeMipmaps(source, into: buffer)
        resampler.encode(from: source, into: small, buffer: buffer)
        return try await finish(buffer, reading: small)
    }

    /// Run the buffer and read `texture` back on Metal's completion thread, not the main thread.
    private func finish(_ buffer: any MTLCommandBuffer, reading texture: any MTLTexture) async throws -> CGImage {
        recordGPUTime(buffer)
        let data = await Self.commitAndRead(UncheckedSendable(value: (buffer, texture)))
        if let error = buffer.error { throw CommandError("The GPU failed drawing \(canvas.id): \(error.localizedDescription)") }
        return try CanvasImage.fromBGRA(data, width: texture.width, height: texture.height)
    }

    private nonisolated static func commitAndRead(_ work: UncheckedSendable<(any MTLCommandBuffer, any MTLTexture)>) async -> Data {
        await withCheckedContinuation { (continuation: CheckedContinuation<Data, Never>) in
            let (buffer, texture) = work.value
            buffer.addCompletedHandler { _ in
                let w = texture.width, h = texture.height
                var data = Data(count: w * h * 4)
                data.withUnsafeMutableBytes { bytes in
                    texture.getBytes(bytes.baseAddress!, bytesPerRow: w * 4, from: MTLRegionMake2D(0, 0, w, h), mipmapLevel: 0)
                }
                continuation.resume(returning: data)
            }
            buffer.commit()
        }
    }

    func tearDown() {
        generation += 1
        displayLink?.invalidate()
        displayLink = nil
        dropFull()
        metalView.removeFromSuperview()
    }
}

/// Carries a non-Sendable Metal object from the compile task back to the main actor. The pipeline
/// state is immutable once made, so handing it over is safe.
nonisolated struct UncheckedSendable<Value>: @unchecked Sendable {
    let value: Value
}

/// Display links retain their target; this keeps the host free to go away.
final class DisplayLinkTarget: NSObject {
    var action: (() -> Void)?
    @objc func fire() { action?() }
}

/// A view whose layer is a CAMetalLayer. The host sets the drawable's size: one point per canvas pixel
/// in the board's world, drawn at what the screen shows.
final class MetalCanvasView: NSView {
    nonisolated static let pixelFormat = MTLPixelFormat.bgra8Unorm

    override init(frame: NSRect) {
        super.init(frame: frame)
        wantsLayer = true
        layerContentsRedrawPolicy = .never
        autoresizingMask = []
    }

    required init?(coder: NSCoder) { fatalError("not used") }

    var metalLayer: CAMetalLayer { layer as! CAMetalLayer }

    override func makeBackingLayer() -> CALayer {
        let layer = CAMetalLayer()
        layer.device = MetalContext.shared.device
        layer.pixelFormat = Self.pixelFormat
        layer.colorspace = CanvasImage.sRGB
        layer.framebufferOnly = true
        layer.isOpaque = true
        layer.needsDisplayOnBoundsChange = false
        return layer
    }
}
