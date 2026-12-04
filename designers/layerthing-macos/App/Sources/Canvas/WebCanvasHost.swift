import AppKit
import WebKit
import LayerThingEngine

/// A web canvas: one WKWebView at the canvas's size, with the bridge injected at document start.
/// Look canvases load through `layerthing://` with no stored website data; `url` canvases load their URL
/// directly. The page keeps to its own origin and only its main frame reaches the bridge
/// (`WebCanvasPolicy`). Drops onto the page are refused. The native side follows docs/CONTRACT.md.
///
/// Frozen, the host lets its web view (and the page's WebContent process) go and shows a picture of the
/// page instead. Thawing makes a new web view and loads the page again, as a live reload does; the picture
/// stays over it until the page shows its first frame.
final class WebCanvasHost: NSObject, CanvasHosting, WKNavigationDelegate, WKScriptMessageHandler {
    let canvas: CanvasModel
    /// Holds the web view while it's alive, with the picture over it while frozen or waking.
    private let holder = FlippedView()
    private let cover = NSView()
    private var webView: BoardWebView?
    private let schemeHandler: LookSchemeHandler
    private let messages = WeakScriptHandler()
    /// The page finished loading (`didFinish`), so the bridge has had its `init`.
    private var loaded = false
    /// Why the page can't show, if it can't. Kept apart from look.json errors so a fixed look.json
    /// doesn't hide a page that failed to load.
    private var pageError: String?
    /// Counts `dials` pushes and `frame`/`ready` replies, so a snapshot can wait for the frame that
    /// shows the latest values.
    private var dialsSent = 0
    private var framesSeenAtSend = 0
    private var frames = 0
    /// The page showed a frame since it loaded, or never said so within `readyFallback` of loading.
    private var showing = false
    /// The page says when it draws (`lt.ready()`, `lt.frame()`), so a shot can wait for its first frame.
    private var postsFrames = false
    private var frameWaiters: [CheckedContinuation<Void, Never>] = []
    /// Retries of a `url` canvas whose server isn't answering.
    private var retries = 0
    /// The page crashed and was reloaded once by itself; a second crash waits for the designer.
    private var reloadedAfterCrash = false
    private var retryTask: Task<Void, Never>?
    /// Counts loads, so a late fallback from an old load doesn't start the clock of a new one.
    private var loadGeneration = 0
    /// A page that never calls `lt.ready()` gets its clock started this long after it loads.
    static let readyFallback: Duration = .seconds(1)
    /// A page loaded at least once since the last Reload, so a frozen canvas can count as ready.
    private var everLoaded = false
    /// The page crashed twice and waits for the designer's Reload; thawing doesn't load it again.
    private var stoppedAfterCrash = false
    /// The picture shown while frozen and until a woken page shows its first frame.
    private var picture: CGImage?
    /// Counts freezes and thaws, so a thaw while a picture is being taken keeps the page.
    private var freezeGeneration = 0
    /// Long side of the frozen picture, in pixels: sharp enough for a small or passing canvas.
    static let pictureSide: CGFloat = 640

    var view: NSView { holder }
    var isActive = true
    private(set) var isFrozen = false
    var onStale: (() -> Void)?
    var onFrame: (() -> Void)?

    /// Read on every load, so a development build picks up bridge edits from the source tree.
    private static var bridgeSource: String? { AppResources.bridge.flatMap { try? String(contentsOf: $0, encoding: .utf8) } }

    /// The origin this canvas's page should have.
    private var expectedOrigin: WebOrigin? {
        WebCanvasPolicy.expectedOrigin(canvasID: canvas.id, url: canvas.spec.url, entry: canvas.output?.entry)
    }

    /// `frozen` starts the canvas without a web view; it loads on its first `thaw()`.
    init(canvas: CanvasModel, frozen: Bool = false) {
        self.canvas = canvas
        schemeHandler = LookSchemeHandler(canvas: canvas)
        holder.frame = CGRect(origin: .zero, size: canvas.pixelSize)
        holder.autoresizingMask = []
        holder.wantsLayer = true
        cover.frame = holder.bounds
        cover.autoresizingMask = [.width, .height]
        cover.wantsLayer = true
        cover.layer?.contentsGravity = .resize
        cover.layer?.minificationFilter = .trilinear
        cover.isHidden = true
        holder.addSubview(cover)
        super.init()
        messages.target = self
        schemeHandler.onMissing = { [weak self] path in self?.missing(path) }
        if frozen {
            isFrozen = true
        } else {
            makeWebView()
            reload()
        }
    }

    private func makeWebView() {
        let config = WKWebViewConfiguration()
        config.setURLSchemeHandler(schemeHandler, forURLScheme: LookSchemeHandler.scheme)
        config.userContentController.add(messages, name: "layerthing")
        // A look page keeps nothing between loads, boards or launches: no localStorage carried over
        // to another canvas that later gets the same id.
        if canvas.spec.url == nil { config.websiteDataStore = .nonPersistent() }
        let webView = BoardWebView(frame: CGRect(origin: .zero, size: canvas.pixelSize), configuration: config)
        webView.navigationDelegate = self
        webView.isInspectable = true
        webView.autoresizingMask = []
        webView.unregisterDraggedTypes()
        Self.keepRenderingWhenCovered(webView)
        Self.keepWholePage(webView)
        holder.addSubview(webView, positioned: .below, relativeTo: cover)
        self.webView = webView
    }

    /// Let the web view go, and with it the page's process.
    private func releaseWebView() {
        guard let webView else { return }
        retryTask?.cancel()
        webView.stopLoading()
        webView.navigationDelegate = nil
        webView.configuration.userContentController.removeAllScriptMessageHandlers()
        webView.removeFromSuperview()
        self.webView = nil
        loaded = false
        loadGeneration += 1
        let waiters = frameWaiters
        frameWaiters.removeAll()
        waiters.forEach { $0.resume() }
    }

    /// WebKit stops a page's rendering (requestAnimationFrame) while its window is fully covered by
    /// other windows. Claude drives and screenshots canvases while LayerThing sits behind other apps, so
    /// state motion and snapshots would freeze on a stale frame. There is no public switch; this is
    /// WKWebView's own private one, used only if it exists. Off-screen canvases still stop: they're hidden.
    private static func keepRenderingWhenCovered(_ webView: WKWebView) {
        let selector = NSSelectorFromString("_setWindowOcclusionDetectionEnabled:")
        guard webView.responds(to: selector) else { return }
        typealias Setter = @convention(c) (AnyObject, Selector, Bool) -> Void
        unsafeBitCast(webView.method(for: selector), to: Setter.self)(webView, selector, false)
    }

    /// A canvas is a fixed-size picture, so nothing ever covers part of its page. WebKit otherwise reads the
    /// window's toolbar as covering any web view under it and shrinks the page's innerHeight (a 1350-pixel
    /// canvas measured 1047 under the toolbar, 2026-12-01). Setting the insets explicitly turns off that
    /// automatic adjustment; the first assignment has to differ from the default to take.
    private static func keepWholePage(_ webView: WKWebView) {
        webView.obscuredContentInsets = NSEdgeInsets(top: 1, left: 0, bottom: 0, right: 0)
        webView.obscuredContentInsets = NSEdgeInsets()
    }

    // MARK: - Loading

    func reload(restartClock: Bool) {
        reloadedAfterCrash = false
        stoppedAfterCrash = false
        if isFrozen {
            // A live reload of a frozen page waits until the page is wanted; Canvas ▸ Reload wakes it.
            guard restartClock else { return stale() }
            wake()
        }
        load(restartClock: restartClock, retrying: false)
    }

    /// A retry keeps the error showing until a load works, so the plate doesn't blink every few seconds.
    /// A quiet load (waking from frozen) leaves the status alone: the canvas showed fine before.
    private func load(restartClock: Bool, retrying: Bool, quiet: Bool = false) {
        guard let webView else { return }
        loaded = false
        if !retrying { pageError = nil }
        frames = 0
        showing = false
        loadGeneration += 1
        schemeHandler.forgetRequests()
        retryTask?.cancel()
        // Canvas ▸ Reload starts the page and the canvas clock over (the seed init carries the values at
        // time 0). A live reload after a file change keeps the clock, so the new page picks up the states
        // where they are.
        if restartClock { canvas.stopClock() }
        installUserScripts()
        guard let url = entryURL() else { return }
        if !retrying && !quiet { canvas.status = .loading }
        webView.load(URLRequest(url: url, cachePolicy: .reloadIgnoringLocalAndRemoteCacheData))
    }

    private func entryURL() -> URL? {
        if let raw = canvas.spec.url {
            guard let url = URL(string: raw), url.scheme != nil else {
                fail("Not a URL: \(raw)")
                return nil
            }
            return url
        }
        guard let output = canvas.output else {
            fail("This look has no web output")
            return nil
        }
        guard let url = LookSchemeHandler.url(canvasID: canvas.id, entry: output.entry) else {
            fail("Can't make a URL for \(output.entry)")
            return nil
        }
        return url
    }

    /// The bridge, then a seed `init` so the page's first frame already has the board's values.
    /// The contract's `init` after load still follows; the bridge takes both.
    private func installUserScripts() {
        guard let controller = webView?.configuration.userContentController else { return }
        controller.removeAllUserScripts()
        if let source = Self.bridgeSource {
            controller.addUserScript(WKUserScript(source: source, injectionTime: .atDocumentStart, forMainFrameOnly: true))
        }
        controller.addUserScript(WKUserScript(source: receiveCall(initMessage()), injectionTime: .atDocumentStart, forMainFrameOnly: true))
    }

    // MARK: - Native to page

    private func initMessage() -> JSONValue {
        let size = canvas.pixelSize
        let output = canvas.spec.url == nil ? (canvas.output?.kind.rawValue ?? "web") : "web"
        return [
            "type": "init",
            "canvas": ["id": .string(canvas.id), "width": .number(size.width), "height": .number(size.height), "output": .string(output)],
            "dials": .object(canvas.renderedValues),
        ]
    }

    private func receiveCall(_ message: JSONValue) -> String {
        let json = (try? LookFile.encode(message)).flatMap { String(data: $0, encoding: .utf8) } ?? "null"
        return "window.__layerthing && window.__layerthing.receive(\(json));"
    }

    private func send(_ message: JSONValue) {
        webView?.evaluateJavaScript(receiveCall(message), completionHandler: nil)
    }

    func dialsDidChange(_ ids: [String]) {
        // Frozen, the page gets the values in its `init` when it wakes.
        if isFrozen { return stale() }
        pushDials(ids)
    }

    private func pushDials(_ ids: [String]) {
        guard !ids.isEmpty else { return }
        dialsSent += 1
        framesSeenAtSend = frames
        send(["type": "dials", "dials": .object(canvas.renderedValues), "changed": .array(ids.map { .string($0) })])
    }

    func lookDidReload(changed: [String]) {
        if loaded || (isFrozen && everLoaded) { canvas.status = pageError.map { .failed($0) } ?? .ready }
        if isFrozen { return stale() }
        pushDials(changed)
    }

    func filesDidChange(_ paths: Set<String>) {
        guard canvas.spec.url == nil else { return }
        let entry = canvas.output?.entry
        if !paths.isDisjoint(with: schemeHandler.requested) || (entry.map(paths.contains) ?? false) {
            reload(restartClock: false)
        }
    }

    func sizeDidChange() {
        let size = canvas.pixelSize
        holder.setFrameSize(size)
        webView?.setFrameSize(size)
        if isFrozen { return stale() }
        send(["type": "size", "width": .number(size.width), "height": .number(size.height)])
    }

    private func stale() {
        onStale?()
    }

    // MARK: - Page to native

    func userContentController(_ controller: WKUserContentController, didReceive message: WKScriptMessage) {
        let from = message.frameInfo.securityOrigin
        let origin = WebOrigin(scheme: from.protocol, host: from.host, port: from.port)
        guard WebCanvasPolicy.acceptsMessage(isMainFrame: message.frameInfo.isMainFrame, from: origin, expected: expectedOrigin) else { return }
        guard let body = JSONValue(any: message.body), let type = body["type"]?.string else { return }
        switch type {
        case "declare":
            var specs: [DialSpec] = []
            for raw in body["dials"]?.array ?? [] {
                do { specs.append(try JSONDecoder().decode(DialSpec.self, from: LookFile.encode(raw))) } catch {
                    canvas.log(level: "error", text: "declare: bad dial \(raw["id"]?.string ?? "?"): \(BoardModel.describe(error))")
                }
            }
            let differs = canvas.declare(specs)
            if !differs.isEmpty { pushDials(differs) }
        case "ready", "frame":
            frames += 1
            showing = true
            postsFrames = true
            if type == "ready" {
                if pageError == nil { canvas.status = .ready }
                // The first frame is on screen: the canvas clock starts, and load animations with it.
                if !canvas.clockRunning { canvas.startClock() }
            }
            uncover()
            let waiters = frameWaiters
            frameWaiters.removeAll()
            waiters.forEach { $0.resume() }
            onFrame?()
        case "log":
            canvas.log(level: body["level"]?.string ?? "info", text: body["text"]?.string ?? "")
        default:
            break
        }
    }

    // MARK: - Navigation

    func webView(_ webView: WKWebView, didFinish navigation: WKNavigation!) {
        loaded = true
        everLoaded = true
        if retries > 0 { pageError = nil }
        retries = 0
        send(initMessage())
        if pageError == nil { canvas.status = .ready }
        let waiters = frameWaiters
        frameWaiters.removeAll()
        waiters.forEach { $0.resume() }
        let generation = loadGeneration
        Task { [weak self] in
            try? await Task.sleep(for: Self.readyFallback)
            guard let self, generation == loadGeneration, loaded else { return }
            // A page that never says it drew: take the picture away and count this as its frame.
            if !showing {
                showing = true
                uncover()
                let waiters = frameWaiters
                frameWaiters.removeAll()
                waiters.forEach { $0.resume() }
                onFrame?()
            }
            if !canvas.clockRunning { canvas.startClock() }
        }
    }

    func webView(_ webView: WKWebView, didFail navigation: WKNavigation!, withError error: any Error) {
        loadFailed(error)
    }

    func webView(_ webView: WKWebView, didFailProvisionalNavigation navigation: WKNavigation!, withError error: any Error) {
        loadFailed(error)
    }

    /// The main frame stays on the canvas's own origin; a link or redirect elsewhere is stopped and logged.
    func webView(_ webView: WKWebView, decidePolicyFor action: WKNavigationAction) async -> WKNavigationActionPolicy {
        let mainFrame = action.targetFrame?.isMainFrame ?? true
        let url = action.request.url
        if WebCanvasPolicy.allowsNavigation(to: url, isMainFrame: mainFrame, expected: expectedOrigin) { return .allow }
        let place = url?.absoluteString ?? "another page"
        if loaded {
            canvas.log(level: "warn", text: "Stayed on this page instead of opening \(place)")
        } else {
            fail("The page tried to move to \(place). A canvas stays on its own page.")
        }
        return .cancel
    }

    /// HTTP errors for `url` canvases. Look pages report misses through the scheme handler instead:
    /// WebKit hands this a plain URLResponse for custom schemes.
    func webView(_ webView: WKWebView, decidePolicyFor response: WKNavigationResponse) async -> WKNavigationResponsePolicy {
        if response.isForMainFrame, let http = response.response as? HTTPURLResponse, http.statusCode >= 400 {
            fail("\(http.statusCode) \(HTTPURLResponse.localizedString(forStatusCode: http.statusCode)): \(http.url?.absoluteString ?? "")")
        }
        return .allow
    }

    /// The first crash reloads the page by itself. Another before the designer reloads it stays failed, with
    /// the way back named: the canvas's own menu, which reaches it even when it isn't selected.
    func webViewWebContentProcessDidTerminate(_ webView: WKWebView) {
        loaded = false
        if !reloadedAfterCrash {
            reloadedAfterCrash = true
            canvas.log(level: "warn", text: "The page crashed and was reloaded.")
            load(restartClock: false, retrying: false)
            return
        }
        stoppedAfterCrash = true
        fail("The page crashed again. To try again, Control-click the canvas and choose Reload Canvas.")
    }

    /// The scheme handler had no file for a request: the entry fails the canvas, anything else is logged.
    private func missing(_ path: String) {
        if let entry = canvas.output?.entry, path == entry.split(separator: "/").joined(separator: "/") {
            fail("No \(entry) in \(canvas.lookFolder?.path ?? "the look folder")")
        } else {
            canvas.log(level: "error", text: "Not found: \(path)")
        }
    }

    private func loadFailed(_ error: any Error) {
        let ns = error as NSError
        if ns.domain == NSURLErrorDomain && ns.code == NSURLErrorCancelled { return }
        // Frame load interrupted: the navigation policy stopped it and has said why.
        if ns.domain == "WebKitErrorDomain" && ns.code == 102 { return }
        let url = (ns.userInfo[NSURLErrorFailingURLErrorKey] as? URL)?.absoluteString ?? canvas.spec.url ?? ""
        // A dev server that isn't up yet, or restarting: keep trying, a little less often each time.
        if canvas.spec.url != nil, ns.domain == NSURLErrorDomain, Self.retryable.contains(ns.code) {
            let wait = min(8, 1 << min(retries, 3))
            retries += 1
            fail("Can't load \(url): \(ns.localizedDescription) Trying again every few seconds.")
            retryTask?.cancel()
            retryTask = Task { [weak self] in
                try? await Task.sleep(for: .seconds(wait))
                guard let self, !Task.isCancelled else { return }
                load(restartClock: !canvas.clockRunning, retrying: true)
            }
            return
        }
        fail("Can't load \(url): \(ns.localizedDescription)")
    }

    /// Errors that mean "the server isn't there right now".
    private static let retryable: Set<Int> = [
        NSURLErrorCannotConnectToHost, NSURLErrorTimedOut, NSURLErrorNetworkConnectionLost,
        NSURLErrorCannotFindHost, NSURLErrorNotConnectedToInternet, NSURLErrorDNSLookupFailed,
    ]

    private func fail(_ message: String) {
        pageError = message
        canvas.status = .failed(message)
    }

    // MARK: - Snapshot

    /// A full-size shot is always of the live page: a frozen canvas wakes for it.
    func snapshot() async throws -> CGImage {
        if isFrozen {
            if stoppedAfterCrash { throw CommandError("Canvas \(canvas.id) crashed and waits for Reload") }
            wake()
        }
        await waitForFirstFrame(timeout: 10)
        await waitForDrawnFrame()
        let size = canvas.pixelSize
        return try CanvasImage.exactly(try await snapshot(pixelWidth: size.width), size: size)
    }

    /// WebKit draws the small picture itself, which is cheaper than a full shot scaled down. A frozen
    /// canvas's picture is already fresh (a change wakes it), so it serves without waking.
    func thumbnail(maxSide: CGFloat) async throws -> CGImage {
        if isFrozen || !cover.isHidden, let picture { return try CanvasImage.scaled(picture, maxSide: maxSide) }
        if isFrozen { throw CommandError("Canvas \(canvas.id) is frozen and has no picture yet") }
        let size = canvas.pixelSize
        let scale = min(1, maxSide / max(size.width, size.height))
        return try CanvasImage.scaled(try await snapshot(pixelWidth: (size.width * scale).rounded()), maxSide: maxSide)
    }

    /// After a wake or a load: wait until the page has loaded and shown a frame, or `timeout` passes.
    private func waitForFirstFrame(timeout: TimeInterval) async {
        let deadline = Date().addingTimeInterval(timeout)
        while webView != nil && !(loaded && showing), deadline.timeIntervalSinceNow > 0 {
            await nextFrame(timeout: min(0.5, deadline.timeIntervalSinceNow))
        }
    }

    /// A page that was hidden when it loaded draws its first frame only once it shows. When the page is one
    /// that says so, wait for that frame.
    private func waitForDrawnFrame() async {
        if postsFrames && frames == 0 && loaded { await nextFrame(timeout: 1.5) }
    }

    /// The page at `pixelWidth` image pixels across, after the frame that shows the latest values.
    private func snapshot(pixelWidth: CGFloat) async throws -> CGImage {
        guard loaded, let webView else { throw CommandError("Canvas \(canvas.id) hasn't finished loading") }
        if dialsSent > 0 && frames <= framesSeenAtSend { await nextFrame(timeout: 1.5) }
        let config = WKSnapshotConfiguration()
        config.rect = CGRect(origin: .zero, size: canvas.pixelSize)
        // snapshotWidth is in points.
        let scale = webView.window?.backingScaleFactor ?? 2
        config.snapshotWidth = NSNumber(value: Double(pixelWidth / scale))
        config.afterScreenUpdates = true
        let image = try await takeSnapshot(config, of: webView, timeout: 10)
        guard let cg = image.cgImage(forProposedRect: nil, context: nil, hints: nil) else {
            throw CommandError("WebKit returned an empty snapshot for \(canvas.id)")
        }
        return cg
    }

    /// `takeSnapshot` waits for a rendering update, which never comes while the window is fully hidden.
    /// After `timeout` it tries once more without waiting.
    private func takeSnapshot(_ config: WKSnapshotConfiguration, of webView: WKWebView, timeout: TimeInterval) async throws -> NSImage {
        try await withCheckedThrowingContinuation { (continuation: CheckedContinuation<NSImage, any Error>) in
            let once = Once()
            func finish(_ image: NSImage?, _ error: (any Error)?) {
                guard !once.done else { return }
                once.done = true
                if let image { continuation.resume(returning: image) } else {
                    continuation.resume(throwing: error ?? CommandError("WebKit returned no snapshot"))
                }
            }
            webView.takeSnapshot(with: config) { image, error in finish(image, error) }
            Task {
                try? await Task.sleep(for: .seconds(timeout))
                guard !once.done else { return }
                let fallback = WKSnapshotConfiguration()
                fallback.rect = config.rect
                fallback.snapshotWidth = config.snapshotWidth
                fallback.afterScreenUpdates = false
                webView.takeSnapshot(with: fallback) { image, error in finish(image, error) }
            }
        }
    }

    private func nextFrame(timeout: TimeInterval) async {
        await withCheckedContinuation { (continuation: CheckedContinuation<Void, Never>) in
            frameWaiters.append(continuation)
            Task {
                try? await Task.sleep(for: .seconds(timeout))
                let waiters = frameWaiters
                frameWaiters.removeAll()
                waiters.forEach { $0.resume() }
            }
        }
    }

    // MARK: - Freezing

    func freeze() async {
        guard !isFrozen else { return }
        freezeGeneration += 1
        let generation = freezeGeneration
        // A page still under its picture shows nothing newer; keep the picture it has.
        if webView != nil && loaded && cover.isHidden && !stoppedAfterCrash {
            await waitForDrawnFrame()
            guard generation == freezeGeneration else { return }
            let size = canvas.pixelSize
            let scale = min(1, Self.pictureSide / max(size.width, size.height))
            let image = try? await snapshot(pixelWidth: (size.width * scale).rounded())
            guard generation == freezeGeneration else { return }
            if let image { picture = image }
        }
        guard generation == freezeGeneration, !isFrozen else { return }
        isFrozen = true
        showPicture()
        releaseWebView()
    }

    func thaw() {
        freezeGeneration += 1
        guard isFrozen, !stoppedAfterCrash else { return }
        wake()
        load(restartClock: false, retrying: false, quiet: true)
    }

    /// A new web view under the picture. The caller loads it.
    private func wake() {
        freezeGeneration += 1
        isFrozen = false
        makeWebView()
        showPicture()
    }

    private func showPicture() {
        cover.layer?.contents = picture
        cover.isHidden = picture == nil
    }

    /// The page shows its own frame now; the picture goes.
    private func uncover() {
        guard !cover.isHidden || picture != nil, !isFrozen else { return }
        cover.isHidden = true
        cover.layer?.contents = nil
        picture = nil
    }

    func tearDown() {
        freezeGeneration += 1
        releaseWebView()
        holder.removeFromSuperview()
    }
}

/// A web view the board drives: the page gets no pointer events or key equivalents, because the board
/// handles them and the page's idea of where it sits ignores the board's zoom.
final class BoardWebView: WKWebView {
    override func mouseMoved(with event: NSEvent) {}
    override func mouseEntered(with event: NSEvent) {}
    override func mouseExited(with event: NSEvent) {}
    override func cursorUpdate(with event: NSEvent) {}
    override func performKeyEquivalent(with event: NSEvent) -> Bool { false }
    override var acceptsFirstResponder: Bool { false }
    /// Nothing drops onto a canvas: a dropped file or link would replace its page.
    override func registerForDraggedTypes(_ newTypes: [NSPasteboard.PasteboardType]) {}
}

/// Makes sure a continuation resumes once when two callbacks race. Only touched on the main thread.
private nonisolated final class Once: @unchecked Sendable {
    var done = false
}

/// Script message handlers are retained by the content controller; this breaks the cycle.
final class WeakScriptHandler: NSObject, WKScriptMessageHandler {
    weak var target: (any WKScriptMessageHandler)?

    func userContentController(_ controller: WKUserContentController, didReceive message: WKScriptMessage) {
        target?.userContentController(controller, didReceive: message)
    }
}

extension JSONValue {
    /// From a Foundation object as WebKit hands it over (NSDictionary, NSArray, NSString, NSNumber, NSNull).
    init?(any value: Any) {
        switch value {
        case is NSNull: self = .null
        case let n as NSNumber:
            self = CFGetTypeID(n) == CFBooleanGetTypeID() ? .bool(n.boolValue) : .number(n.doubleValue)
        case let s as String: self = .string(s)
        case let a as [Any]: self = .array(a.compactMap { JSONValue(any: $0) })
        case let d as [String: Any]: self = .object(d.compactMapValues { JSONValue(any: $0) })
        default: return nil
        }
    }
}
