import AppKit
import LayerThingEngine

/// One canvas on the board view: a container in the world at the canvas's board rect holding the host's
/// view, plus a caption and an error plate in the overlay at screen scale. Builds the right host for the
/// canvas and rebuilds it when the look's output kind or folder changes. Watches the look folder for
/// live reload (and, in development builds, the source tree's Spices and Bridge), and ticks the canvas's
/// states on the display link while a layer moves, and only then.
///
/// The board decides whether the canvas stays live or freezes to its last picture (`FreezePolicy`); the
/// item tells the board when that may need deciding again: a frozen canvas went stale, or a live one
/// showed its picture.
final class CanvasItem {
    let canvas: CanvasModel
    let container = FlippedView()
    /// Name, kind and size above the canvas, with a spinner while loading and a warning when it fails.
    let caption = CanvasCaptionView()
    /// Load and compile errors across the top of the canvas, readable at any zoom.
    let plate = ErrorPlateView()
    /// The canvas for VoiceOver and keyboard access, as a layout item of the board.
    let accessibilityElement: CanvasAccessibilityElement
    /// Called when the canvas moved, resized or retitled, so the board can place the caption again.
    var onLayoutChange: (() -> Void)?
    /// Called when the board should decide again which canvases stay live.
    var onFreezeChange: (() -> Void)?

    /// The board's last word: keep a live renderer. New hosts start frozen until it says so.
    private(set) var wantsLive = false
    /// Never showed a picture, or something it shows changed while frozen.
    var needsPicture = true
    /// When the canvas stopped being wanted (on screen and large, selected or held), if it isn't.
    var unwantedSince: TimeInterval?
    /// Screenshots under way. A held canvas stays live.
    private(set) var holds = 0
    private var freezeTask: Task<Void, Never>?
    private var displayScale: CGFloat = 1
    /// When the web view was made again, until the page shows a frame. The board wakes few at once.
    private(set) var wakingSince: TimeInterval?

    private(set) var host: (any CanvasHosting)?
    private var hostKey: String?
    private var watchedFolder: URL?
    private var watch: LookWatcher.Token?
    /// Watches on the source tree's Spices and Bridge folders, in development builds.
    private var sourceWatches: [LookWatcher.Token] = []
    private var placedSize: CGSize?
    private(set) var isActive = true
    private var ticker: CADisplayLink?
    private let tickTarget = DisplayLinkTarget()
    private var wasFailing = false
    private var thumbnailTask: Task<Void, Never>?
    /// Something changed while the canvas slept; take a new thumbnail when it wakes.
    private var thumbnailStale = false
    /// How long the canvas has to sit still before its thumbnail is taken again.
    static let thumbnailPause: Duration = .milliseconds(500)
    static let thumbnailSide: CGFloat = 96
    /// Display link callbacks since launch, across all canvases. Lets a test see that idle boards tick nothing.
    static var ticks = 0

    init(canvas: CanvasModel) {
        self.canvas = canvas
        accessibilityElement = CanvasAccessibilityElement(canvas: canvas)
        container.wantsLayer = true
        container.layer?.backgroundColor = NSColor.black.cgColor
        plate.isHidden = true
        tickTarget.action = { [weak self] in self?.tick() }
        canvas.onNeedsTicks = { [weak self] in self?.startTicking() }

        track({ [weak self] in self.map { ($0.canvas.spec.position, $0.canvas.spec.size) } }) { [weak self] _ in
            self?.applyGeometry()
        }
        track({ [weak self] in self.map { "\($0.canvas.lookFolder?.path ?? "")|\($0.canvas.spec.url ?? "")|\(String(describing: $0.canvas.hostKind))" } }) { [weak self] key in
            self?.applyHost(key: key)
        }
        track({ [weak self] in self?.canvas.status }) { [weak self] status in
            self?.applyStatus(status)
        }
        track({ [weak self] in self.map { [$0.canvas.title, $0.canvas.summaryText, "\($0.canvas.isNewFromClaude)", "\($0.canvas.status)"] } }) { [weak self] _ in
            self?.applyCaption()
        }
        // A new picture once it's ready, and once edits, state motion or a reload settle.
        track({ [weak self] in self.map { ($0.canvas.renderedValues, $0.canvas.status, $0.canvas.spec.size) } }) { [weak self] _ in
            self?.scheduleThumbnail()
        }
    }

    var boardRect: CGRect { canvas.boardRect }

    // MARK: - Applying model changes

    private func applyGeometry() {
        let rect = boardRect
        if container.frame != rect { container.frame = rect }
        if placedSize != rect.size {
            let resized = placedSize != nil
            placedSize = rect.size
            if resized { host?.sizeDidChange() }
        }
        onLayoutChange?()
    }

    private func applyHost(key: String) {
        guard key != hostKey else { return }
        hostKey = key
        host?.tearDown()
        host = nil
        canvas.host = nil
        switch canvas.hostKind {
        case .success(.metal):
            host = MetalCanvasHost(canvas: canvas)
            needsPicture = false
        case .success:
            host = WebCanvasHost(canvas: canvas, frozen: !wantsLive)
            needsPicture = true
        case .failure(let error):
            // A look that didn't load already says why in its status.
            if canvas.look != nil || canvas.spec.url != nil { canvas.status = .failed(error.message) }
        }
        if let host {
            canvas.host = host
            host.isActive = isActive
            host.setDisplayScale(displayScale)
            host.onStale = { [weak self] in
                guard let self else { return }
                needsPicture = true
                onFreezeChange?()
            }
            host.onFrame = { [weak self] in self?.showedFrame() }
            container.addSubview(host.view)
        }
        rewatch()
        onFreezeChange?()
    }

    private func applyStatus(_ status: CanvasModel.Status) {
        // A failed page has no picture to wait for; a loading one stays live until it shows a frame.
        if status.isFailure && needsPicture {
            needsPicture = false
            onFreezeChange?()
        } else if status == .loading && isWeb && !needsPicture {
            needsPicture = true
            onFreezeChange?()
        }
        if case .failed(let message) = status {
            plate.message = message
            plate.isHidden = false
            // Say it once when the canvas starts failing, not on every later message.
            if !wasFailing {
                NSAccessibility.post(element: NSApp.mainWindow ?? NSApp as Any, notification: .announcementRequested, userInfo: [
                    .announcement: "\(canvas.title) failed: \(message.split(separator: "\n").first.map(String.init) ?? message)",
                    .priority: NSAccessibilityPriorityLevel.high.rawValue,
                ])
            }
            wasFailing = true
        } else {
            plate.isHidden = true
            wasFailing = false
        }
        onLayoutChange?()
    }

    private func applyCaption() {
        let name: String
        if let raw = canvas.spec.url {
            let url = URL(string: raw)
            name = url.flatMap { u in u.host().map { h in u.port.map { "\(h):\($0)" } ?? h } } ?? raw
        } else {
            name = canvas.title
        }
        caption.update(name: name, detail: canvas.summaryText, status: canvas.status, isNew: canvas.isNewFromClaude)
        onLayoutChange?()
    }

    // MARK: - Live reload

    private func rewatch() {
        watchSourceTree()
        let folder = canvas.spec.url == nil ? canvas.lookFolder : nil
        guard folder != watchedFolder else { return }
        if let watch { LookWatcher.shared.cancel(watch) }
        watch = nil
        watchedFolder = folder
        guard let folder else { return }
        watch = LookWatcher.shared.watch(folder, moved: { [weak self] in self?.folderMoved(folder) }) { [weak self] paths in
            self?.filesChanged(paths)
        }
    }

    /// The look folder itself was renamed, moved or deleted. Gone, the canvas fails and says so; back
    /// at its path (renamed back, restored), look.json is read again.
    private func folderMoved(_ folder: URL) {
        var isFolder: ObjCBool = false
        if FileManager.default.fileExists(atPath: folder.path, isDirectory: &isFolder), isFolder.boolValue {
            filesChanged([LookFile.lookName])
        } else {
            canvas.status = .failed(LookProblem.folderGone(folder))
        }
    }

    /// In development builds the spices and the bridge come from the source tree, so edits there reload
    /// the canvases that use them. Look canvases only: a URL canvas's page brings its own code.
    private func watchSourceTree() {
        guard sourceWatches.isEmpty, canvas.spec.url == nil, AppResources.sourceRoot != nil else { return }
        if let spices = AppResources.spices {
            // A spice reads as `spices/<lang>/<file>` to a look, the same path its own spices folder uses.
            sourceWatches.append(LookWatcher.shared.watch(spices) { [weak self] paths in
                self?.host?.filesDidChange(Set(paths.map { "spices/" + $0 }))
            })
        }
        if let bridge = AppResources.bridge {
            let name = bridge.lastPathComponent
            sourceWatches.append(LookWatcher.shared.watch(bridge.deletingLastPathComponent()) { [weak self] paths in
                guard paths.contains(name), let web = self?.host as? WebCanvasHost else { return }
                web.reload(restartClock: false)
            })
        }
    }

    private func filesChanged(_ paths: Set<String>) {
        canvas.noteFileChange(paths)
        var paths = paths
        // graph.json is only the node view: read it again, and never reload the page or shader for it.
        if paths.remove(LookFile.graphName) != nil {
            canvas.reloadGraph()
            if paths.isEmpty { return }
        }
        if paths.contains(LookFile.lookName) {
            let hadLook = canvas.look != nil
            do {
                try canvas.reloadLook()
            } catch {
                canvas.status = .failed(LookProblem.unreadable(canvas.lookFolder, error))
                return
            }
            // A look that failed before has no host yet; the host observer builds one now.
            if !hadLook { return }
        }
        host?.filesDidChange(paths)
    }

    // MARK: - Board

    /// Off screen canvases stop work: hidden web views are throttled by WebKit, Metal skips drawing,
    /// and states stop ticking. Coming back, the states catch up to the clock in one step.
    func setActive(_ active: Bool) {
        guard active != isActive else { return }
        isActive = active
        container.isHidden = !active
        host?.isActive = active
        if active {
            canvas.refreshRendered()
            if thumbnailStale { scheduleThumbnail() }
        } else {
            ticker?.isPaused = true
            thumbnailTask?.cancel()
        }
    }

    // MARK: - Freezing

    /// Keep a live renderer, or freeze to the last picture. Freezing an off-screen canvas shows it (still
    /// off screen) while its picture is taken, since WebKit doesn't draw a hidden page.
    func setLive(_ live: Bool) {
        wantsLive = live
        guard let host else { return }
        if live {
            if host.isFrozen || freezeTask != nil {
                if host.isFrozen && isWeb { wakingSince = CACurrentMediaTime() }
                host.thaw()
            }
            return
        }
        guard !host.isFrozen, freezeTask == nil else { return }
        freezeTask = Task { [weak self] in
            guard let self else { return }
            container.isHidden = false
            await host.freeze()
            guard !Task.isCancelled else { return }
            container.isHidden = !isActive
            freezeTask = nil
            // The board changed its mind meanwhile.
            if wantsLive, host.isFrozen { host.thaw() }
            if !wantsLive, !host.isFrozen { setLive(false) }
        }
    }

    var isLive: Bool { host.map { !$0.isFrozen } ?? false }
    var isWeb: Bool { host is WebCanvasHost }

    /// A screenshot keeps the canvas live until it's done.
    func hold() {
        holds += 1
        setLive(true)
        onFreezeChange?()
    }

    func release() {
        holds = max(0, holds - 1)
        if holds == 0 { unwantedSince = nil }
        onFreezeChange?()
    }

    /// The live page showed a frame. Once nothing moves, its picture is fresh and it may freeze again,
    /// after the board's usual wait so a run of changes doesn't reload it each time.
    private func showedFrame() {
        let woke = wakingSince != nil
        wakingSince = nil
        if needsPicture && !canvas.isTransitioning {
            needsPicture = false
            unwantedSince = nil
        } else if !woke {
            return
        }
        onFreezeChange?()
    }

    func setDisplayScale(_ scale: CGFloat) {
        guard scale != displayScale else { return }
        displayScale = scale
        host?.setDisplayScale(scale)
    }

    // MARK: - Thumbnail

    /// Whether to take a thumbnail now or wait until the canvas is on screen again. A canvas that has
    /// never been on screen has no thumbnail at all, so it gets one while asleep.
    static func shouldTakeThumbnail(isActive: Bool, hasThumbnail: Bool) -> Bool {
        isActive || !hasThumbnail
    }

    private func scheduleThumbnail() {
        thumbnailTask?.cancel()
        guard Self.shouldTakeThumbnail(isActive: isActive, hasThumbnail: canvas.thumbnail != nil) else {
            thumbnailStale = true
            return
        }
        thumbnailTask = Task { [weak self] in
            try? await Task.sleep(for: Self.thumbnailPause)
            guard let self, !Task.isCancelled, canvas.status == .ready, let host,
                  Self.shouldTakeThumbnail(isActive: isActive, hasThumbnail: canvas.thumbnail != nil) else { return }
            // Asleep, the page is hidden and WebKit won't draw it, so show it (off screen) for the shot.
            let woke = !isActive
            if woke {
                container.isHidden = false
                canvas.refreshRendered()
            }
            let image = try? await host.thumbnail(maxSide: Self.thumbnailSide)
            if woke { container.isHidden = !isActive }
            guard let image, !Task.isCancelled else { return }
            canvas.thumbnail = NSImage(cgImage: image, size: NSSize(width: image.width, height: image.height))
            thumbnailStale = false
        }
    }

    // MARK: - States

    /// Tick on this canvas's display (vsync) until every layer rests.
    func startTicking() {
        guard isActive, container.window != nil else { return }
        if ticker == nil {
            let link = container.displayLink(target: tickTarget, selector: #selector(DisplayLinkTarget.fire))
            link.add(to: .main, forMode: .common)
            ticker = link
        }
        ticker?.isPaused = false
    }

    /// Evaluate at the time this frame will show, so motion lands on the display's beat.
    private func tick() {
        guard let ticker else { return }
        Self.ticks += 1
        if !canvas.refreshRendered(at: ticker.targetTimestamp) { ticker.isPaused = true }
    }

    func tearDown() {
        thumbnailTask?.cancel()
        freezeTask?.cancel()
        onFreezeChange = nil
        caption.removeFromSuperview()
        plate.removeFromSuperview()
        ticker?.invalidate()
        ticker = nil
        canvas.onNeedsTicks = nil
        if let watch { LookWatcher.shared.cancel(watch) }
        watch = nil
        sourceWatches.forEach(LookWatcher.shared.cancel)
        sourceWatches.removeAll()
        host?.tearDown()
        host = nil
        canvas.host = nil
        container.removeFromSuperview()
    }
}
