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
/// look's own file) and hands it to `MetalLookPipeline`, which compiles it and encodes `look_main`. By
/// default the canvas draws on demand: after a dial change, a resize, a reload, or each display frame while
/// a transition runs. A Metal output with `continuous: true` also draws on every tick of its display while
/// it is live (active, not frozen, built), so `LTFrame.time` animates it. The look draws into a full-size
/// mipmapped texture, which is shrunk to as many pixels as show on screen (`MetalResampler`). Freezing lets
/// go of that texture, stops the ticks and leaves the last frame showing.
final class MetalCanvasHost: CanvasHosting {
    let canvas: CanvasModel
    private(set) var gpuFrameTime: Double?
    var onStale: (() -> Void)?
    var onFrame: (() -> Void)?

    var view: NSView { canvasView }

    var isActive = true {
        didSet {
            guard isActive != oldValue else { return }
            updateTicking()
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

    /// Display ticks for a continuous output. The link holds `tickTarget`, whose action holds this host and
    /// the link only weakly, so nothing here keeps the other alive; `tearDown` invalidates the link.
    private var ticker: CADisplayLink?
    private let tickTarget = DisplayLinkTarget()
    /// Frames committed and not yet finished on the GPU. A tick skips while the GPU is behind, rather than
    /// blocking the main thread in `nextDrawable`.
    private var framesInFlight = 0
    private static let maxFramesInFlight = 2
    /// The pipeline couldn't encode a frame. Ticks stop until a build succeeds, so the error logs once.
    private var drawFailed = false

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
        // look.json may have turned `continuous` on or off; the last good pipeline follows it meanwhile.
        updateTicking()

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
                UncheckedSendable(value: Result {
                    try MetalLookPipeline.compile(source: job.value.source, device: job.value.device,
                                                  pixelFormat: MetalCanvasView.pixelFormat)
                })
            }.value
            let made = compiled.value
            guard let self, !Task.isCancelled, generation == buildGeneration, !tornDown else { return }
            build = nil
            switch made {
            case .success(let state):
                pipeline = state
                drawFailed = false
                canvas.status = .ready
                if !canvas.clockRunning { canvas.startClock() }
                needsDraw = true
                scheduleDraw()
                updateTicking()
            case .failure(let error):
                // The last good pipeline keeps drawing; the failure shows on the canvas.
                fail(Self.readable(error, source: source))
            }
        }
    }

    private func fail(_ message: String) {
        canvas.log(level: "error", text: message)
        canvas.status = .failed(message)
    }

    /// A compile error as the designer reads it: the error lines Metal wrote, which `#line` marks point at
    /// the spice or look file, without the compiler's boilerplate. `MetalLookPipeline` hands the compiler's
    /// text over as a `CommandError`; one without compiler error lines (a missing `look_main`, a bad spice
    /// name) reads as it is.
    static func readable(_ error: any Error, source: String) -> String {
        let text: String
        if let command = error as? CommandError {
            guard command.message.contains("error:") else { return command.message }
            text = command.message
        } else {
            text = (error as NSError).localizedDescription
        }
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
        // A ticking canvas draws on its next display frame anyway.
        if isTicking { return }
        scheduleDraw()
    }

    // MARK: - Continuous

    /// The output asks for a frame every display tick.
    private var isContinuous: Bool { canvas.output?.drawsContinuously == true }

    /// Ticks run only while a continuous canvas is live and has something to draw with.
    private var wantsTicks: Bool {
        isContinuous && isActive && !isFrozen && !tornDown && !drawFailed && pipeline != nil && context != nil
    }

    /// When the latest tick arrived. An unpaused link on a window with no display never fires.
    private var lastTick: CFTimeInterval?

    /// Ticks are actually arriving, so the next one will draw whatever changed.
    private var isTicking: Bool {
        guard let ticker, !ticker.isPaused, let lastTick else { return false }
        return CACurrentMediaTime() - lastTick < 0.1
    }

    /// Starts, resumes or pauses the display link to match `wantsTicks`. The link follows the display the
    /// canvas's window is on; a window on no display (a headless run parks its windows off every screen)
    /// gets no ticks, and the canvas there draws on demand only. Snapshots render the current clock either way.
    private func updateTicking() {
        guard wantsTicks else {
            ticker?.isPaused = true
            lastTick = nil
            return
        }
        if ticker == nil {
            let link = canvasView.displayLink(target: tickTarget, selector: #selector(DisplayLinkTarget.fire))
            tickTarget.action = { [weak self, weak link] in
                // A host dropped without tearDown lets its link go too.
                guard let self else { link?.invalidate(); return }
                self.tick()
            }
            link.add(to: .main, forMode: .common)
            ticker = link
        }
        ticker?.isPaused = false
    }

    /// Draw for the moment this frame will show, so motion lands on the display's beat.
    private func tick() {
        guard let ticker else { return }
        guard wantsTicks else {
            ticker.isPaused = true
            lastTick = nil
            return
        }
        lastTick = CACurrentMediaTime()
        needsDraw = true
        guard framesInFlight < Self.maxFramesInFlight else { return }
        drawNow(at: ticker.targetTimestamp)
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

    private func drawNow(at hostTime: CFTimeInterval = CACurrentMediaTime()) {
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

        do {
            try encodeLook(pipeline, into: full, buffer: buffer, at: hostTime)
        } catch {
            // The buffer is dropped uncommitted; the last frame stays on screen.
            drawFailed = true
            ticker?.isPaused = true
            fail("Metal couldn't draw \(canvas.id): \(Self.readable(error, source: ""))")
            return
        }
        if drawable.texture.width < full.width || drawable.texture.height < full.height {
            MetalResampler.encodeMipmaps(full, into: buffer)
        }
        resampler.encode(from: full, into: drawable.texture, buffer: buffer)
        buffer.present(drawable)
        watchTime(buffer)
        framesInFlight += 1
        buffer.commit()
        onFrame?()
    }

    /// The look's fragment function into level 0 of `target`, with the canvas clock and rendered dials
    /// at `hostTime`.
    private func encodeLook(_ pipeline: any MTLRenderPipelineState, into target: any MTLTexture,
                            buffer: any MTLCommandBuffer, at hostTime: CFTimeInterval) throws {
        let dials = MetalSource.pack(values: canvas.renderedValues, specs: canvas.dialSpecs)
        try MetalLookPipeline.encode(pipeline: pipeline, target: target, commands: buffer,
                                     time: canvas.canvasTime(at: hostTime),
                                     seconds: canvas.secondsSinceInput(at: hostTime), dials: dials)
    }

    private func watchTime(_ buffer: any MTLCommandBuffer) {
        buffer.addCompletedHandler { [weak self] done in
            let seconds = done.gpuEndTime - done.gpuStartTime
            Task { @MainActor [weak self] in
                guard let self else { return }
                framesInFlight = max(0, framesInFlight - 1)
                if seconds > 0 { gpuFrameTime = seconds }
            }
        }
    }

    // MARK: - Freezing

    func freeze() async {
        guard !isFrozen else { return }
        // What shows stays in the layer's last drawable; only the full-size texture goes.
        isFrozen = true
        updateTicking()
        fullTexture = nil
    }

    func thaw() {
        guard isFrozen else { return }
        isFrozen = false
        needsDraw = true
        updateTicking()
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
        do {
            try encodeLook(pipeline, into: target, buffer: buffer, at: CACurrentMediaTime())
        } catch {
            throw CommandError("Metal couldn't draw \(canvas.id): \(Self.readable(error, source: ""))")
        }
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
        ticker?.invalidate()
        ticker = nil
        tickTarget.action = nil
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
