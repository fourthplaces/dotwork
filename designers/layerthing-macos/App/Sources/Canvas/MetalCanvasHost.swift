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
            if !isActive { cancelRetry() }
            updateTicking()
            if isActive && needsDraw { scheduleDraw() }
        }
    }

    private(set) var isFrozen = false

    /// A compiled pipeline and the dials its `LTDials` struct was built from. Dial values are always packed
    /// with these specs, never with the look as it is now: after look.json changes the dials and the new
    /// source fails to compile, the last good pipeline still reads the layout it was compiled for.
    private struct Compiled {
        let state: any MTLRenderPipelineState
        let specs: [DialSpec]
    }

    private let canvasView = MetalCanvasView(frame: .zero)
    private let context = MetalContext.shared
    private var compiled: Compiled?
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
    /// A draw found no drawable (the layer's pool was empty or it had none to give). The picture is still
    /// owed, so a retry comes later, backing off (`drawRetryDelay`) and stopping after a bounded number of
    /// tries; any later reason to draw (a frame finishing, a dial, a resize, attaching to a window, the
    /// window coming into view, thawing) tries again and starts the count afresh. A window on screen but
    /// covered isn't drawn into at all, so it neither spends its tries nor blocks in `nextDrawable`; the
    /// owed picture draws when the window shows again.
    private var drawRetry: Task<Void, Never>?
    private var drawRetryAttempt = 0
    static let maxDrawRetries = 12

    /// Seconds before retry `attempt` (0-based) of a draw that found no drawable: one display frame, doubling
    /// to at most a quarter second; nil once `maxDrawRetries` have been tried.
    static func drawRetryDelay(attempt: Int) -> TimeInterval? {
        guard attempt >= 0, attempt < maxDrawRetries else { return nil }
        return min(0.25, (1.0 / 60.0) * pow(2, Double(min(attempt, 8))))
    }

    // MARK: Test hooks

    /// The dial ids the current pipeline's `LTDials` was compiled with, nil before a build succeeds.
    var compiledDialIDs: [String]? { compiled?.specs.map(\.id) }
    /// A display link exists and isn't paused.
    var isDisplayLinkRunning: Bool { ticker.map { !$0.isPaused } ?? false }
    /// A display link exists, paused or not.
    var hasDisplayLink: Bool { ticker != nil }
    /// A draw that found no drawable is waiting to try again.
    var isDrawRetryPending: Bool { drawRetry != nil }

    init(canvas: CanvasModel) {
        self.canvas = canvas
        canvasView.frame = NSRect(origin: .zero, size: canvas.pixelSize)
        canvasView.autoresizingMask = [.width, .height]
        if let context {
            canvasView.metalLayer.device = context.device
        }
        canvasView.onWindowChange = { [weak self] in self?.windowChanged() }
        canvasView.onOcclusionChange = { [weak self] in self?.occlusionChanged() }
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
        // `MetalSource.build` lays `LTDials` out from these; the pipeline keeps them for packing values.
        let specs = look.dials
        let job = UncheckedSendable(value: (device: context.device, source: source))
        build = Task { [weak self] in
            // Compiling can take a moment for a large look, so it happens off the main thread.
            let made = await Task.detached(priority: .userInitiated) {
                UncheckedSendable(value: Result {
                    try MetalLookPipeline.compile(source: job.value.source, device: job.value.device,
                                                  pixelFormat: MetalCanvasView.pixelFormat)
                })
            }.value.value
            guard let self, !Task.isCancelled, generation == buildGeneration, !tornDown else { return }
            build = nil
            switch made {
            case .success(let state):
                compiled = Compiled(state: state, specs: specs)
                drawFailed = false
                drawRetryAttempt = 0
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

    /// Ticks run only while a continuous canvas is live, in a window, and has something to draw with. The
    /// link belongs to the window it was made in, so it's let go when the view leaves that window.
    private var wantsTicks: Bool {
        isContinuous && isActive && !isFrozen && !tornDown && !drawFailed && compiled != nil && context != nil
            && canvasView.window != nil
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

    /// The view joined a window, left one, or moved to another. A display link follows the display of the
    /// window the view was in when it was made, so the old one goes and `updateTicking` makes one for the
    /// new window. Joining a window draws what's owed: a static look that missed a frame while detached, or
    /// a continuous one before its first tick.
    private func windowChanged() {
        guard !tornDown else { return }
        ticker?.invalidate()
        ticker = nil
        lastTick = nil
        if canvasView.window == nil {
            cancelRetry()
            return
        }
        drawRetryAttempt = 0
        updateTicking()
        if needsDraw { scheduleDraw() }
    }

    /// The window was covered or uncovered. Covered, nothing draws (see `drawNow`), so a pending retry goes;
    /// uncovered, a picture owed since (however long it was hidden, retries spent or not) draws now.
    private func occlusionChanged() {
        guard !tornDown, canvasView.window != nil else { return }
        if canvasView.isOccluded {
            cancelRetry()
            return
        }
        drawRetryAttempt = 0
        if needsDraw { scheduleDraw() }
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
        guard needsDraw, isActive, !isFrozen, !tornDown, let context, let compiled else { return }
        // A covered window may hand out no drawables until it shows (blocking a second each time it's asked);
        // the picture stays owed and `occlusionChanged` draws it then.
        guard !canvasView.isOccluded else { return }
        let size = canvas.pixelSize
        if fullTexture == nil || fullTexture?.width != Int(size.width) || fullTexture?.height != Int(size.height) {
            fullTexture = MetalResampler.fullTexture(size, device: context.device)
        }
        // The resampler loads in the background; the frame is still owed once it's there.
        guard let full = fullTexture, let resampler = MetalResampler.resampler(for: context.device) else {
            retryDraw()
            return
        }

        let layer = canvasView.metalLayer
        let drawableSize = MetalResampler.drawableSize(canvas: size, scale: displayScale)
        if layer.drawableSize != drawableSize { layer.drawableSize = drawableSize }
        guard let drawable = layer.nextDrawable(), let buffer = context.queue.makeCommandBuffer() else {
            // No drawable to hand out right now. A ticking canvas gets another go on its next tick; any other
            // would keep its stale picture until something else changed, so it tries again shortly.
            retryDraw()
            return
        }
        buffer.label = "LayerThing frame \(canvas.id)"
        needsDraw = false
        drawRetryAttempt = 0
        cancelRetry()

        do {
            try encodeLook(compiled, into: full, buffer: buffer, at: hostTime)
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

    /// Try a draw that found nothing to draw into again after `drawRetryDelay`, once at a time. Only while
    /// the view is in a window (joining one draws anyway) and the canvas is live; a ticking canvas needs no
    /// timer. After `maxDrawRetries` it waits for the next reason to draw.
    private func retryDraw() {
        guard drawRetry == nil, !tornDown, isActive, !isFrozen, canvasView.window != nil, !isTicking,
              let delay = Self.drawRetryDelay(attempt: drawRetryAttempt) else { return }
        drawRetryAttempt += 1
        drawRetry = Task { [weak self] in
            try? await Task.sleep(for: .seconds(delay))
            guard let self, !Task.isCancelled else { return }
            drawRetry = nil
            drawNow()
        }
    }

    private func cancelRetry() {
        drawRetry?.cancel()
        drawRetry = nil
    }

    /// The look's fragment function into level 0 of `target`, with the canvas clock and rendered dials
    /// at `hostTime`, packed in the layout `compiled` was built with.
    private func encodeLook(_ compiled: Compiled, into target: any MTLTexture,
                            buffer: any MTLCommandBuffer, at hostTime: CFTimeInterval) throws {
        let dials = MetalSource.pack(values: canvas.renderedValues, specs: compiled.specs)
        try MetalLookPipeline.encode(pipeline: compiled.state, target: target, commands: buffer,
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
                // A drawable just came back to the pool: a picture still owed (one that found none) draws now.
                if needsDraw, !isTicking, !tornDown {
                    drawRetryAttempt = 0
                    scheduleDraw()
                }
            }
        }
    }

    // MARK: - Freezing

    func freeze() async {
        guard !isFrozen else { return }
        // What shows stays in the layer's last drawable; only the full-size texture goes.
        isFrozen = true
        cancelRetry()
        updateTicking()
        fullTexture = nil
    }

    func thaw() {
        guard isFrozen else { return }
        isFrozen = false
        needsDraw = true
        drawRetryAttempt = 0
        updateTicking()
        scheduleDraw()
    }

    // MARK: - Pictures

    func snapshot() async throws -> CGImage {
        if let build { await build.value }
        guard let context else { throw CommandError("This Mac has no Metal device.") }
        guard let compiled else {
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
            try encodeLook(compiled, into: target, buffer: buffer, at: CACurrentMediaTime())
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
        cancelRetry()
        build?.cancel()
        build = nil
        compiled = nil
        fullTexture = nil
        onStale = nil
        onFrame = nil
        canvasView.onWindowChange = nil
        canvasView.onOcclusionChange = nil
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

    /// Called after the view joins a window, leaves one, or moves to another.
    var onWindowChange: (() -> Void)?

    /// Called when the window the view is in is covered or uncovered.
    var onOcclusionChange: (() -> Void)?

    /// The window is on screen but none of it shows. A window that isn't on screen at all (never ordered in,
    /// or parked by a headless run) doesn't count: nothing will uncover it, and it can still be drawn into.
    var isOccluded: Bool {
        guard let window else { return false }
        return window.isVisible && !window.occlusionState.contains(.visible)
    }

    override func viewWillMove(toWindow newWindow: NSWindow?) {
        super.viewWillMove(toWindow: newWindow)
        let center = NotificationCenter.default
        let name = NSWindow.didChangeOcclusionStateNotification
        if let window { center.removeObserver(self, name: name, object: window) }
        if let newWindow {
            center.addObserver(self, selector: #selector(windowOcclusionChanged(_:)), name: name, object: newWindow)
        }
    }

    override func viewDidMoveToWindow() {
        super.viewDidMoveToWindow()
        onWindowChange?()
    }

    @objc private func windowOcclusionChanged(_ notification: Notification) {
        onOcclusionChange?()
    }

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
