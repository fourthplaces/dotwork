import AppKit
import LayerThingEngine
import Metal
import QuartzCore

/// The Metal device and queue every Metal canvas shares.
final class MetalContext {
    static let shared: MetalContext? = MetalContext()

    let device: any MTLDevice
    let queue: any MTLCommandQueue

    private init?() {
        guard let device = MTLCreateSystemDefaultDevice(), let queue = device.makeCommandQueue() else { return nil }
        queue.label = "LayerThing canvases"
        self.device = device
        self.queue = queue
    }
}

/// A Metal look on the board. The app builds the look's source (engine prelude, dials struct, spices, the
/// look's own file), compiles it at runtime, and draws `look_main` on demand: after a dial change, a resize,
/// a reload, or each display frame while a transition runs. The look draws into a full-size mipmapped
/// texture, which is shrunk to as many pixels as show on screen (`MetalResampler`). Freezing lets go of
/// that texture and leaves the last frame showing.
final class MetalCanvasHost: CanvasHosting {
    let canvas: CanvasModel
    private(set) var gpuFrameTime: Double?
    var onStale: (() -> Void)?
    var onFrame: (() -> Void)?

    var view: NSView { canvasView }

    var isActive = true {
        didSet {
            guard isActive != oldValue else { return }
            if isActive && needsDraw { scheduleDraw() }
        }
    }

    private(set) var isFrozen = false

    private let canvasView = MetalCanvasView(frame: .zero)
    private let context = MetalContext.shared
    private var pipeline: (any MTLRenderPipelineState)?
    private var fullTexture: (any MTLTexture)?
    private var displayScale: CGFloat = 1
    private var needsDraw = true
    private var drawQueued = false
    private var build: Task<Void, Never>?
    /// Counts builds, so a slow compile that finishes after a newer one started is dropped.
    private var buildGeneration = 0
    private var tornDown = false

    init(canvas: CanvasModel) {
        self.canvas = canvas
        canvasView.frame = NSRect(origin: .zero, size: canvas.pixelSize)
        canvasView.autoresizingMask = [.width, .height]
        if let context {
            canvasView.metalLayer.device = context.device
        }
        Task { await MetalResampler.load() }
        startBuild(restartClock: false, announce: true)
    }

    // MARK: - Loading

    func reload(restartClock: Bool) {
        startBuild(restartClock: restartClock, announce: restartClock)
    }

    private func startBuild(restartClock: Bool, announce: Bool) {
        guard !tornDown else { return }
        if restartClock { canvas.stopClock() }
        // A quiet rebuild (a file changed on disk) keeps the status but still starts afresh: errors from the
        // build before it no longer count, so a compile error cured by the edit clears once this one builds.
        if announce { canvas.beginLoad() } else { canvas.startStretch() }
        buildGeneration += 1
        let generation = buildGeneration
        build?.cancel()

        guard let context else {
            canvas.status = .failed("This Mac has no Metal device, so Metal canvases can't draw.")
            return
        }
        guard let look = canvas.look, let output = canvas.output else {
            canvas.status = .failed("\(canvas.title) has no Metal output.")
            return
        }
        guard let folder = canvas.lookFolder else {
            // The last good pipeline (and its picture) stays; the canvas says why it can't build.
            fail("\(canvas.title) has no look folder, so its Metal source can't be read.")
            return
        }
        let source: String
        do {
            source = try MetalSource.build(look: look, output: output, lookFolder: folder,
                                           spicesFolder: AppResources.spices)
        } catch {
            fail(Self.readable(error, source: ""))
            return
        }
        let job = UncheckedSendable(value: (device: context.device, source: source))
        build = Task { [weak self] in
            // Compiling can take a moment for a large look, so it happens off the main thread.
            let compiled = await Task.detached(priority: .userInitiated) {
                UncheckedSendable(value: Result { try MetalCanvasHost.compile(job.value.source, device: job.value.device) })
            }.value
            let made = compiled.value
            guard let self, !Task.isCancelled, generation == buildGeneration, !tornDown else { return }
            build = nil
            switch made {
            case .success(let state):
                pipeline = state
                canvas.status = .ready
                if !canvas.clockRunning { canvas.startClock() }
                needsDraw = true
                scheduleDraw()
            case .failure(let error):
                // The last good pipeline keeps drawing; the failure shows on the canvas.
                fail(Self.readable(error, source: source))
            }
        }
    }

    /// The look's source compiled into a pipeline: the engine's `lt_vertex` and the look's `look_main`.
    private nonisolated static func compile(_ source: String, device: any MTLDevice) throws -> any MTLRenderPipelineState {
        let options = MTLCompileOptions()
        options.mathMode = .fast
        let library = try device.makeLibrary(source: source, options: options)
        guard let vertex = library.makeFunction(name: "lt_vertex") else {
            throw CommandError("The engine prelude has no lt_vertex function.")
        }
        guard let fragment = library.makeFunction(name: "look_main") else {
            throw CommandError("The look has no look_main fragment function: fragment float4 look_main(...).")
        }
        let describe = MTLRenderPipelineDescriptor()
        describe.label = "LayerThing look"
        describe.vertexFunction = vertex
        describe.fragmentFunction = fragment
        describe.colorAttachments[0].pixelFormat = MetalCanvasView.pixelFormat
        return try device.makeRenderPipelineState(descriptor: describe)
    }

    private func fail(_ message: String) {
        canvas.log(level: "error", text: message)
        canvas.status = .failed(message)
    }

    /// A compile error as the designer reads it: the error lines Metal wrote, which `#line` marks point at
    /// the spice or look file, without the compiler's boilerplate.
    static func readable(_ error: any Error, source: String) -> String {
        if let command = error as? CommandError { return command.message }
        let text = (error as NSError).localizedDescription
        let lines = text.split(separator: "\n", omittingEmptySubsequences: true).map {
            $0.replacingOccurrences(of: "program_source:", with: "")
        }
        let errors = lines.filter { $0.contains("error:") }
        let kept = errors.isEmpty ? lines : errors
        let message = kept.prefix(12).joined(separator: "\n").trimmingCharacters(in: .whitespacesAndNewlines)
        return message.isEmpty ? "The Metal look didn't compile." : "Metal compile failed:\n" + message
    }

    // MARK: - Changes

    func dialsDidChange(_ ids: [String]) { pictureChanged() }

    func lookDidReload(changed: [String]) {
        // look.json can change the dials struct, the spices or the output: build again, keeping the clock.
        startBuild(restartClock: false, announce: false)
    }

    func filesDidChange(_ paths: Set<String>) {
        let relevant = paths.filter { !LookWatcher.ignored($0) }
        guard !relevant.isEmpty else { return }
        startBuild(restartClock: false, announce: false)
    }

    func sizeDidChange() {
        canvasView.frame = NSRect(origin: canvasView.frame.origin, size: canvas.pixelSize)
        pictureChanged()
    }

    func setDisplayScale(_ scale: CGFloat) {
        guard scale != displayScale else { return }
        displayScale = scale
        let wanted = MetalResampler.drawableSize(canvas: canvas.pixelSize, scale: scale)
        if canvasView.metalLayer.drawableSize != wanted { pictureChanged() }
    }

    private func pictureChanged() {
        needsDraw = true
        if isFrozen {
            onStale?()
            return
        }
        scheduleDraw()
    }

    // MARK: - Drawing

    private func scheduleDraw() {
        guard !drawQueued, !tornDown else { return }
        drawQueued = true
        Task { [weak self] in
            guard let self else { return }
            drawQueued = false
            drawNow()
        }
    }

    private func drawNow() {
        guard needsDraw, isActive, !isFrozen, !tornDown, let context, let pipeline else { return }
        let size = canvas.pixelSize
        if fullTexture == nil || fullTexture?.width != Int(size.width) || fullTexture?.height != Int(size.height) {
            fullTexture = MetalResampler.fullTexture(size, device: context.device)
        }
        guard let full = fullTexture, let resampler = MetalResampler.resampler(for: context.device) else { return }

        let layer = canvasView.metalLayer
        let drawableSize = MetalResampler.drawableSize(canvas: size, scale: displayScale)
        if layer.drawableSize != drawableSize { layer.drawableSize = drawableSize }
        guard let drawable = layer.nextDrawable(), let buffer = context.queue.makeCommandBuffer() else { return }
        buffer.label = "LayerThing frame \(canvas.id)"
        needsDraw = false

        encodeLook(pipeline, into: full, buffer: buffer)
        if drawable.texture.width < full.width || drawable.texture.height < full.height {
            MetalResampler.encodeMipmaps(full, into: buffer)
        }
        resampler.encode(from: full, into: drawable.texture, buffer: buffer)
        buffer.present(drawable)
        watchTime(buffer)
        buffer.commit()
        onFrame?()
    }

    /// The look's fragment function over a full-screen triangle into level 0 of `target`.
    private func encodeLook(_ pipeline: any MTLRenderPipelineState, into target: any MTLTexture, buffer: any MTLCommandBuffer) {
        let pass = MTLRenderPassDescriptor()
        pass.colorAttachments[0].texture = target
        pass.colorAttachments[0].level = 0
        pass.colorAttachments[0].loadAction = .clear
        pass.colorAttachments[0].clearColor = MTLClearColor(red: 0, green: 0, blue: 0, alpha: 1)
        pass.colorAttachments[0].storeAction = .store
        guard let encoder = buffer.makeRenderCommandEncoder(descriptor: pass) else { return }
        encoder.label = "LayerThing look_main"
        encoder.setRenderPipelineState(pipeline)
        let now = CACurrentMediaTime()
        var frame = SIMD4<Float>(Float(target.width), Float(target.height),
                                 Float(canvas.canvasTime(at: now)), Float(canvas.secondsSinceInput(at: now)))
        encoder.setFragmentBytes(&frame, length: MemoryLayout<SIMD4<Float>>.stride, index: 0)
        var dials = MetalSource.pack(values: canvas.renderedValues, specs: canvas.dialSpecs)
        if dials.isEmpty { dials = [.zero] }
        let length = dials.count * MemoryLayout<SIMD4<Float>>.stride
        if length <= 4096 {
            dials.withUnsafeBytes { encoder.setFragmentBytes($0.baseAddress!, length: length, index: 1) }
        } else if let block = buffer.device.makeBuffer(bytes: dials, length: length, options: .storageModeShared) {
            encoder.setFragmentBuffer(block, offset: 0, index: 1)
        }
        encoder.drawPrimitives(type: .triangle, vertexStart: 0, vertexCount: 3)
        encoder.endEncoding()
    }

    private func watchTime(_ buffer: any MTLCommandBuffer) {
        buffer.addCompletedHandler { [weak self] done in
            let seconds = done.gpuEndTime - done.gpuStartTime
            guard seconds > 0 else { return }
            Task { @MainActor [weak self] in self?.gpuFrameTime = seconds }
        }
    }

    // MARK: - Freezing

    func freeze() async {
        guard !isFrozen else { return }
        // What shows stays in the layer's last drawable; only the full-size texture goes.
        isFrozen = true
        fullTexture = nil
    }

    func thaw() {
        guard isFrozen else { return }
        isFrozen = false
        needsDraw = true
        scheduleDraw()
    }

    // MARK: - Pictures

    func snapshot() async throws -> CGImage {
        if let build { await build.value }
        guard let context else { throw CommandError("This Mac has no Metal device.") }
        guard let pipeline else {
            if case .failed(let message) = canvas.status { throw CommandError("Canvas \(canvas.id) can't draw: \(message)") }
            throw CommandError("Canvas \(canvas.id) hasn't drawn yet.")
        }
        let size = canvas.pixelSize
        let width = Int(size.width), height = Int(size.height)
        let unified = context.device.hasUnifiedMemory
        let describe = MTLTextureDescriptor.texture2DDescriptor(pixelFormat: MetalCanvasView.pixelFormat, width: width,
                                                                height: height, mipmapped: false)
        describe.usage = [.renderTarget, .shaderRead]
        describe.storageMode = unified ? .shared : .managed
        guard let target = context.device.makeTexture(descriptor: describe),
              let buffer = context.queue.makeCommandBuffer() else {
            throw CommandError("Metal couldn't make a \(width) × \(height) picture.")
        }
        buffer.label = "LayerThing snapshot \(canvas.id)"
        encodeLook(pipeline, into: target, buffer: buffer)
        if !unified, let blit = buffer.makeBlitCommandEncoder() {
            blit.synchronize(resource: target)
            blit.endEncoding()
        }
        let pending = UncheckedSendable(value: buffer)
        let seconds: Double = await withCheckedContinuation { continuation in
            pending.value.addCompletedHandler { done in
                continuation.resume(returning: done.gpuEndTime - done.gpuStartTime)
            }
            pending.value.commit()
        }
        if let error = buffer.error { throw CommandError("Metal couldn't draw \(canvas.id): \(error.localizedDescription)") }
        if seconds > 0 { gpuFrameTime = seconds }
        var bytes = Data(count: width * height * 4)
        bytes.withUnsafeMutableBytes { raw in
            target.getBytes(raw.baseAddress!, bytesPerRow: width * 4, from: MTLRegionMake2D(0, 0, width, height), mipmapLevel: 0)
        }
        return try CanvasImage.fromBGRA(bytes, width: width, height: height)
    }

    func thumbnail(maxSide: CGFloat) async throws -> CGImage {
        try CanvasImage.scaled(try await snapshot(), maxSide: maxSide)
    }

    func tearDown() {
        tornDown = true
        build?.cancel()
        build = nil
        pipeline = nil
        fullTexture = nil
        onStale = nil
        onFrame = nil
        canvasView.removeFromSuperview()
    }
}

/// Carries a value the compiler can't prove safe across an isolation boundary, where the code knows it is
/// (a Metal object used by one side at a time).
nonisolated struct UncheckedSendable<Value>: @unchecked Sendable {
    let value: Value
}

/// The target a display link calls: AppKit's display links take a target and selector.
final class DisplayLinkTarget: NSObject {
    var action: (() -> Void)?

    @objc func fire() {
        action?()
    }
}

/// A layer-hosting view whose layer is a `CAMetalLayer`, one point per canvas pixel.
final class MetalCanvasView: NSView {
    /// Display-ready sRGB values, written as they are: not an sRGB format, so no conversion happens.
    nonisolated static let pixelFormat: MTLPixelFormat = .bgra8Unorm

    override init(frame: NSRect) {
        super.init(frame: frame)
        wantsLayer = true
        layerContentsRedrawPolicy = .never
    }

    required init?(coder: NSCoder) { nil }

    var metalLayer: CAMetalLayer {
        // makeBackingLayer always makes a CAMetalLayer.
        layer as? CAMetalLayer ?? CAMetalLayer()
    }

    override func makeBackingLayer() -> CALayer {
        let layer = CAMetalLayer()
        layer.pixelFormat = Self.pixelFormat
        layer.framebufferOnly = true
        layer.isOpaque = true
        layer.contentsGravity = .resize
        layer.magnificationFilter = .linear
        layer.minificationFilter = .linear
        layer.backgroundColor = NSColor.black.cgColor
        layer.drawableSize = CGSize(width: 1, height: 1)
        layer.device = MetalContext.shared?.device
        return layer
    }

    override var isFlipped: Bool { true }
}
