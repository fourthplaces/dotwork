import AppKit
import LayerThingEngine
import WebKit

/// A web canvas: a page in a `WKWebView`, with the bridge (`Bridge/layerthing.js`) put on it at document
/// start. A look page loads through the `layerthing` scheme from its look folder; a `url` canvas loads its
/// address. Either way the page stays on its own origin, keeps no website data between loads, and only its
/// main frame reaches the app.
///
/// Freezing keeps a picture of the page and lets go of the web view; thawing makes a new one and loads the
/// page again with the current values, the picture staying over it until the page shows a frame.
final class WebCanvasHost: NSObject, CanvasHosting, WKNavigationDelegate, WKScriptMessageHandler {
    let canvas: CanvasModel
    /// A page that never calls `lt.ready()` counts as ready this long after it loads.
    static let readyFallback: Duration = .seconds(1)
    /// The longer side of the picture a frozen canvas keeps, in pixels.
    static let pictureSide: CGFloat = 640
    /// How long a snapshot waits for a page to show its first frame.
    static let frameWait: Duration = .seconds(10)

    var view: NSView { container }
    var onStale: (() -> Void)?
    var onFrame: (() -> Void)?
    var isActive = true

    private(set) var isFrozen = false

    private let container = WebCanvasContainer()
    private let picture = NSView()
    private var webView: BoardWebView?
    private var schemeHandler: LookSchemeHandler?
    private var fallback: Task<Void, Never>?
    /// The page showed a frame since it last began loading.
    private var showedFrame = false
    /// The page called `lt.ready()` (or the fallback stood in for it) since it last began loading.
    private var pageReady = false
    /// Dials went to the page and it hasn't said it drew them yet.
    private var awaitingFrame = false
    private var frameWaiters: [CheckedContinuation<Void, Never>] = []
    /// How long a snapshot waits for a page to draw values just pushed (pages need not call `lt.frame()`).
    static let freshFrameWait: Duration = .milliseconds(1500)
    /// How long WebKit gets to hand over a picture before the host gives up on it.
    static let pictureWait: Duration = .seconds(3)
    /// Bumped by `thaw()`, so a freeze whose picture was still coming knows to stay live.
    private var liveGeneration = 0
    private var staleWhileFrozen = false
    private var tornDown = false

    init(canvas: CanvasModel, frozen: Bool = false) {
        self.canvas = canvas
        super.init()
        container.frame = NSRect(origin: .zero, size: canvas.pixelSize)
        container.wantsLayer = true
        container.layer?.backgroundColor = NSColor.white.cgColor
        picture.wantsLayer = true
        picture.layer?.contentsGravity = .resize
        picture.layer?.backgroundColor = NSColor.white.cgColor
        picture.frame = container.bounds
        picture.autoresizingMask = [.width, .height]
        canvas.beginLoad()
        if frozen {
            isFrozen = true
            container.addSubview(picture)
        } else {
            makeWebView()
        }
    }

    // MARK: - The web view

    private var expectedOrigin: WebOrigin? {
        WebCanvasPolicy.expectedOrigin(canvasID: canvas.id, url: canvas.spec.url, entry: canvas.output?.entry)
    }

    private func makeWebView() {
        let configuration = WKWebViewConfiguration()
        configuration.websiteDataStore = .nonPersistent()
        configuration.suppressesIncrementalRendering = false
        let handler = LookSchemeHandler(canvas: canvas)
        handler.onMissing = { [weak self] path in
            self?.canvas.log(level: "warn", text: "No file \(path) in the look folder.")
        }
        configuration.setURLSchemeHandler(handler, forURLScheme: LookSchemeHandler.scheme)
        schemeHandler = handler
        let controller = WKUserContentController()
        controller.add(WeakScriptHandler(target: self), name: "layerthing")
        configuration.userContentController = controller

        let web = BoardWebView(frame: container.bounds, configuration: configuration)
        web.autoresizingMask = [.width, .height]
        web.navigationDelegate = self
        Self.keepWholePage(web)
        Self.keepRenderingWhenCovered(web)
        container.addSubview(web, positioned: .below, relativeTo: picture.superview == nil ? nil : picture)
        webView = web
        load()
    }

    /// The page keeps its whole size under the window's toolbar: no obscured insets.
    static func keepWholePage(_ webView: WKWebView) {
        // Opt out of WebKit automatic obscured insets.
        webView.obscuredContentInsets = NSEdgeInsets(top: 1, left: 0, bottom: 0, right: 0)
        webView.obscuredContentInsets = NSEdgeInsetsZero
    }

    /// WebKit stops a page's rendering (requestAnimationFrame) while its window is fully covered or not on
    /// screen. Claude drives and screenshots canvases while LayerThing sits behind other apps (or runs
    /// headless), so state motion and snapshots would freeze on a stale frame. There is no public switch;
    /// this is WKWebView's own private one, used only if it exists. Off-screen canvases still stop: they're hidden.
    static func keepRenderingWhenCovered(_ webView: WKWebView) {
        let selector = NSSelectorFromString("_setWindowOcclusionDetectionEnabled:")
        guard webView.responds(to: selector) else { return }
        typealias Setter = @convention(c) (AnyObject, Selector, Bool) -> Void
        unsafeBitCast(webView.method(for: selector), to: Setter.self)(webView, selector, false)
    }

    private func dropWebView() {
        fallback?.cancel()
        fallback = nil
        guard let web = webView else { return }
        web.stopLoading()
        web.navigationDelegate = nil
        web.configuration.userContentController.removeScriptMessageHandler(forName: "layerthing")
        web.configuration.userContentController.removeAllUserScripts()
        web.removeFromSuperview()
        webView = nil
        schemeHandler = nil
    }

    /// The address the page loads from.
    private var pageURL: URL? {
        if let raw = canvas.spec.url { return URL(string: raw) }
        guard let entry = canvas.output?.entry else { return nil }
        return LookSchemeHandler.url(canvasID: canvas.id, entry: entry)
    }

    private func load() {
        guard let web = webView else { return }
        fallback?.cancel()
        showedFrame = false
        pageReady = false
        awaitingFrame = false
        schemeHandler?.forgetRequests()
        installBridge(in: web)
        guard let url = pageURL else {
            canvas.status = .failed("\(canvas.title) has no page to load.")
            return
        }
        web.load(URLRequest(url: url, cachePolicy: .reloadIgnoringLocalAndRemoteCacheData))
    }

    /// The bridge, then an `init` with the board's values, at document start in the main frame.
    private func installBridge(in web: WKWebView) {
        let controller = web.configuration.userContentController
        controller.removeAllUserScripts()
        var source: String
        if let url = AppResources.bridge, let text = try? String(contentsOf: url, encoding: .utf8) {
            source = text
        } else {
            canvas.log(level: "error", text: "The bridge (Bridge/layerthing.js) is missing, so the page has no window.layerthing.")
            source = ""
        }
        source += "\n;(function () { try { if (window.__layerthing) window.__layerthing.receive(\(initMessage)); } catch (e) {} })();\n"
        controller.addUserScript(WKUserScript(source: source, injectionTime: .atDocumentStart, forMainFrameOnly: true))
    }

    private var initMessage: String {
        let size = canvas.pixelSize
        let message: JSONValue = .object([
            "type": "init",
            "canvas": .object([
                "id": .string(canvas.id),
                "width": .number(size.width),
                "height": .number(size.height),
                "output": .string(canvas.output?.kind.rawValue ?? "web"),
            ]),
            "dials": .object(canvas.renderedValues),
        ])
        return Self.json(message)
    }

    private static func json(_ value: JSONValue) -> String {
        let encoder = JSONEncoder()
        encoder.outputFormatting = [.withoutEscapingSlashes]
        guard let data = try? encoder.encode(value), let text = String(data: data, encoding: .utf8) else { return "null" }
        // Line and paragraph separators end a line in older script parsers.
        return text.replacingOccurrences(of: "\u{2028}", with: "\\u2028").replacingOccurrences(of: "\u{2029}", with: "\\u2029")
    }

    private func send(_ message: JSONValue) {
        guard let web = webView, !isFrozen else { return }
        web.evaluateJavaScript("window.__layerthing && window.__layerthing.receive(\(Self.json(message)))", completionHandler: nil)
    }

    // MARK: - CanvasHosting: changes

    func reload(restartClock: Bool) {
        if restartClock {
            canvas.stopClock()
            canvas.beginLoad()
        }
        if isFrozen || webView == nil {
            markStale()
            return
        }
        // A live reload starts afresh too: errors the page logged before it no longer count against it, so
        // one cured by an edit on disk clears once the fixed page loads.
        if !restartClock { canvas.startStretch() }
        load()
    }

    func dialsDidChange(_ ids: [String]) {
        if isFrozen {
            markStale()
            return
        }
        if webView != nil, showedFrame { awaitingFrame = true }
        send(.object([
            "type": "dials",
            "dials": .object(canvas.renderedValues),
            "changed": .array(ids.map { .string($0) }),
        ]))
    }

    /// The page hears each trigger the canvas took, wherever it came from, as the bridge's `trigger` event.
    /// A frozen page misses it, as it misses dials; it reloads with the clock and states where they are.
    func triggerDidFire(_ input: String) {
        send(.object(["type": "trigger", "input": .string(input)]))
    }

    func lookDidReload(changed: [String]) {
        reload(restartClock: false)
    }

    func filesDidChange(_ paths: Set<String>) {
        guard paths.contains(where: { !LookWatcher.ignored($0) }) else { return }
        reload(restartClock: false)
    }

    func sizeDidChange() {
        let size = canvas.pixelSize
        container.frame = NSRect(origin: container.frame.origin, size: size)
        if isFrozen {
            markStale()
            return
        }
        send(.object(["type": "size", "width": .number(size.width), "height": .number(size.height)]))
    }

    private func markStale() {
        guard isFrozen else { return }
        staleWhileFrozen = true
        onStale?()
    }

    // MARK: - Messages from the page

    func userContentController(_ controller: WKUserContentController, didReceive message: WKScriptMessage) {
        guard !tornDown, message.webView === webView else { return }
        let origin = message.frameInfo.securityOrigin
        let from = WebOrigin(scheme: origin.protocol, host: origin.host, port: origin.port)
        guard WebCanvasPolicy.acceptsMessage(isMainFrame: message.frameInfo.isMainFrame, from: from, expected: expectedOrigin) else {
            return
        }
        guard let body = JSONValue(any: message.body), case .object(let fields) = body,
              let type = fields["type"]?.string else { return }
        switch type {
        case "declare":
            declare(fields["dials"])
        case "ready":
            pageShowedFrame(ready: true)
        case "frame":
            pageShowedFrame(ready: false)
        case "log":
            let level = fields["level"]?.string
            let text = fields["text"]?.string ?? fields["text"].map(Self.json) ?? ""
            canvas.log(level: level == "warn" || level == "error" ? level! : "info", text: text)
        case "input":
            input(fields["input"]?.string ?? fields["id"]?.string, value: fields["value"])
        default:
            break
        }
    }

    private func declare(_ value: JSONValue?) {
        guard case .array(let items)? = value else {
            canvas.log(level: "warn", text: "lt.declare takes a list of dials.")
            return
        }
        let decoder = JSONDecoder()
        var specs: [DialSpec] = []
        for item in items {
            do {
                let data = try JSONEncoder().encode(item)
                specs.append(try decoder.decode(DialSpec.self, from: data))
            } catch {
                let id = item["id"]?.string.map { " \($0)" } ?? ""
                canvas.log(level: "warn", text: "lt.declare skipped dial\(id): \(BoardModel.describe(error))")
            }
        }
        _ = canvas.declare(specs)
    }

    private func input(_ id: String?, value: JSONValue?) {
        guard let id, let spec = canvas.inputSpec(id) else {
            canvas.log(level: "warn", text: "lt.input: \(id ?? "no id") isn't one of the look's inputs.")
            return
        }
        if spec.kind == .trigger {
            _ = canvas.trigger(id)
        } else if let value {
            canvas.setInputs([id: value])
        }
    }

    /// The page drew: the canvas is ready (the clock starts on the first), the picture comes off, and
    /// anyone waiting for a frame goes on.
    /// `ready` is the page's `lt.ready()` or, a second after load, the fallback standing in for it: only that
    /// makes the canvas ready and starts the clock. A plain `lt.frame()` only says the pixels are fresh.
    private func pageShowedFrame(ready: Bool) {
        showedFrame = true
        awaitingFrame = false
        if ready && !pageReady {
            pageReady = true
            fallback?.cancel()
            fallback = nil
            if canvas.status != .ready { canvas.status = .ready }
            if !canvas.clockRunning { canvas.startClock() }
        }
        if !isFrozen, picture.superview != nil { picture.removeFromSuperview() }
        let waiters = frameWaiters
        frameWaiters.removeAll()
        waiters.forEach { $0.resume() }
        onFrame?()
    }

    // MARK: - Navigation

    func webView(_ webView: WKWebView, didFinish navigation: WKNavigation!) {
        guard webView === self.webView else { return }
        send(.object([
            "type": "init",
            "canvas": .object([
                "id": .string(canvas.id),
                "width": .number(canvas.pixelSize.width),
                "height": .number(canvas.pixelSize.height),
                "output": .string(canvas.output?.kind.rawValue ?? "web"),
            ]),
            "dials": .object(canvas.renderedValues),
        ]))
        fallback?.cancel()
        fallback = Task { [weak self] in
            try? await Task.sleep(for: Self.readyFallback)
            guard let self, !Task.isCancelled, !pageReady, self.webView === webView else { return }
            pageShowedFrame(ready: true)
        }
    }

    func webView(_ webView: WKWebView, didFail navigation: WKNavigation!, withError error: any Error) {
        loadFailed(webView, error)
    }

    func webView(_ webView: WKWebView, didFailProvisionalNavigation navigation: WKNavigation!, withError error: any Error) {
        loadFailed(webView, error)
    }

    private func loadFailed(_ webView: WKWebView, _ error: any Error) {
        guard webView === self.webView else { return }
        let ns = error as NSError
        // A load replaced by another, or stopped by the policy below, isn't a failure.
        if ns.domain == NSURLErrorDomain && ns.code == NSURLErrorCancelled { return }
        if ns.domain == "WebKitErrorDomain" && ns.code == 102 { return }
        let message = "Couldn't load \(pageURL?.absoluteString ?? canvas.title): \(ns.localizedDescription)"
        canvas.log(level: "error", text: message)
        canvas.status = .failed(message)
        let waiters = frameWaiters
        frameWaiters.removeAll()
        waiters.forEach { $0.resume() }
    }

    func webView(_ webView: WKWebView, decidePolicyFor action: WKNavigationAction) async -> WKNavigationActionPolicy {
        guard let frame = action.targetFrame else {
            // A new window: canvases don't open any.
            canvas.log(level: "warn", text: "Stopped a new window for \(action.request.url?.absoluteString ?? "a page").")
            return .cancel
        }
        if WebCanvasPolicy.allowsNavigation(to: action.request.url, isMainFrame: frame.isMainFrame, expected: expectedOrigin) {
            return .allow
        }
        canvas.log(level: "warn", text: "Stopped the page leaving for \(action.request.url?.absoluteString ?? "nowhere"): a canvas stays on its own page.")
        return .cancel
    }

    func webView(_ webView: WKWebView, decidePolicyFor response: WKNavigationResponse) async -> WKNavigationResponsePolicy {
        if response.isForMainFrame, let http = response.response as? HTTPURLResponse, http.statusCode >= 400 {
            canvas.log(level: "error", text: "\(response.response.url?.absoluteString ?? "The page") answered \(http.statusCode).")
        }
        return .allow
    }

    func webViewWebContentProcessDidTerminate(_ webView: WKWebView) {
        guard webView === self.webView else { return }
        canvas.log(level: "error", text: "The page's web process stopped; loading it again.")
        load()
    }

    // MARK: - Pictures

    /// Waits until the page has shown its first frame since it began loading (the 1 s fallback counts), and
    /// with `fresh`, until it has drawn the values last pushed to it, or until a while has passed.
    private func waitForFrame(fresh: Bool) async {
        guard webView != nil, !tornDown else { return }
        guard !showedFrame || (fresh && awaitingFrame) else { return }
        let limit = showedFrame ? Self.freshFrameWait : Self.frameWait
        let timeout = Task { [weak self] in
            try? await Task.sleep(for: limit)
            guard let self, !Task.isCancelled else { return }
            let waiters = frameWaiters
            frameWaiters.removeAll()
            waiters.forEach { $0.resume() }
        }
        await withCheckedContinuation { frameWaiters.append($0) }
        timeout.cancel()
    }

    /// The page as it shows now, `width` points wide.
    private func takePicture(width: CGFloat) async throws -> CGImage {
        guard let web = webView else { throw CommandError("Canvas \(canvas.id) has no live page.") }
        let configuration = WKSnapshotConfiguration()
        configuration.rect = web.bounds
        configuration.snapshotWidth = NSNumber(value: Double(max(1, width)))
        configuration.afterScreenUpdates = true
        // A hidden or windowless web view may never answer; don't let a freeze or a shot hang on it.
        let result: UncheckedSendable<NSImage?> = await withCheckedContinuation { continuation in
            let once = PictureAnswer(continuation)
            web.takeSnapshot(with: configuration) { image, _ in once.give(image) }
            Task {
                try? await Task.sleep(for: Self.pictureWait)
                once.give(nil)
            }
        }
        guard let image = result.value else { throw CommandError("WebKit gave no picture of \(canvas.id).") }
        var rect = CGRect(origin: .zero, size: image.size)
        guard let cg = image.cgImage(forProposedRect: &rect, context: nil, hints: nil) else {
            throw CommandError("WebKit gave no picture of \(canvas.id).")
        }
        return cg
    }

    func snapshot() async throws -> CGImage {
        if isFrozen || webView == nil { thaw() }
        await waitForFrame(fresh: true)
        guard showedFrame else {
            if case .failed(let message) = canvas.status { throw CommandError("Canvas \(canvas.id) can't show: \(message)") }
            throw CommandError("Canvas \(canvas.id) hasn't shown its first frame yet.")
        }
        let size = canvas.pixelSize
        let scale = container.window?.backingScaleFactor ?? 2
        let shot = try await takePicture(width: size.width / scale)
        return try CanvasImage.exactly(shot, size: size)
    }

    func thumbnail(maxSide: CGFloat) async throws -> CGImage {
        if isFrozen, let image = pictureImage {
            return try CanvasImage.scaled(image, maxSide: maxSide)
        }
        await waitForFrame(fresh: false)
        guard showedFrame else { throw CommandError("Canvas \(canvas.id) hasn't shown its first frame yet.") }
        let size = canvas.pixelSize
        let scale = container.window?.backingScaleFactor ?? 2
        let longest = max(size.width, size.height)
        let width = size.width * min(1, maxSide / longest) / scale
        return try CanvasImage.scaled(try await takePicture(width: max(1, width)), maxSide: maxSide)
    }

    private var pictureImage: CGImage? {
        guard let contents = picture.layer?.contents else { return nil }
        return CFGetTypeID(contents as CFTypeRef) == CGImage.typeID ? (contents as! CGImage) : nil
    }

    // MARK: - Freezing

    func freeze() async {
        guard !isFrozen, !tornDown else { return }
        let generation = liveGeneration
        // Only a page that drew, in a window, gives a picture (WebKit draws nothing hidden or windowless);
        // otherwise the earlier picture, if any, stays.
        if webView != nil, showedFrame, container.window != nil {
            if awaitingFrame { await waitForFrame(fresh: true) }
            let size = canvas.pixelSize
            let scale = container.window?.backingScaleFactor ?? 2
            let longest = max(size.width, size.height)
            let width = size.width * min(1, Self.pictureSide / longest) / scale
            if let image = try? await takePicture(width: max(1, width)) {
                picture.layer?.contents = image
            }
        }
        // A thaw while the picture was taken wins.
        guard generation == liveGeneration, !tornDown, !isFrozen else { return }
        picture.frame = container.bounds
        if picture.superview == nil { container.addSubview(picture) }
        isFrozen = true
        staleWhileFrozen = false
        dropWebView()
    }

    func thaw() {
        liveGeneration += 1
        guard isFrozen, !tornDown else { return }
        isFrozen = false
        staleWhileFrozen = false
        // The picture stays over the new page until it shows a frame.
        if picture.layer?.contents != nil, picture.superview == nil { container.addSubview(picture) }
        if webView == nil { makeWebView() }
    }

    func tearDown() {
        tornDown = true
        dropWebView()
        let waiters = frameWaiters
        frameWaiters.removeAll()
        waiters.forEach { $0.resume() }
        onStale = nil
        onFrame = nil
        container.removeFromSuperview()
    }
}

/// Hands WebKit's picture (or nothing, on timeout) to a waiting snapshot exactly once.
private final class PictureAnswer {
    private var continuation: CheckedContinuation<UncheckedSendable<NSImage?>, Never>?

    init(_ continuation: CheckedContinuation<UncheckedSendable<NSImage?>, Never>) {
        self.continuation = continuation
    }

    func give(_ image: NSImage?) {
        guard let continuation else { return }
        self.continuation = nil
        continuation.resume(returning: UncheckedSendable(value: image))
    }
}

/// The host's view: flipped like the board, one point per canvas pixel.
private final class WebCanvasContainer: NSView {
    override var isFlipped: Bool { true }
}

/// A web view that lives on the board: the board keeps the cursor and the menu shortcuts, and files dropped
/// on a canvas go to the board, not the page. Clicks still reach the page.
final class BoardWebView: WKWebView {
    override var safeAreaInsets: NSEdgeInsets { NSEdgeInsetsZero }

    override func mouseMoved(with event: NSEvent) {
        super.mouseMoved(with: event)
    }

    override func mouseEntered(with event: NSEvent) {
        super.mouseEntered(with: event)
    }

    override func mouseExited(with event: NSEvent) {
        super.mouseExited(with: event)
    }

    /// The board sets the cursor (a hand while panning, an arrow otherwise).
    override func cursorUpdate(with event: NSEvent) {}

    /// Menu shortcuts belong to the app (WebKit would take ⌘R and the like).
    override func performKeyEquivalent(with event: NSEvent) -> Bool { false }

    override var acceptsFirstResponder: Bool { false }

    /// Files dragged onto the board are the board's.
    override func registerForDraggedTypes(_ newTypes: [NSPasteboard.PasteboardType]) {}
}

/// Forwards page messages to a host without the content controller keeping it alive.
final class WeakScriptHandler: NSObject, WKScriptMessageHandler {
    weak var target: (any WKScriptMessageHandler)?

    init(target: any WKScriptMessageHandler) {
        self.target = target
        super.init()
    }

    func userContentController(_ controller: WKUserContentController, didReceive message: WKScriptMessage) {
        target?.userContentController(controller, didReceive: message)
    }
}

extension JSONValue {
    /// A value from a page message: what WebKit makes of a JavaScript value. Nil for what JSON can't hold.
    init?(any value: Any) {
        switch value {
        case is NSNull:
            self = .null
        case let number as NSNumber:
            if CFGetTypeID(number) == CFBooleanGetTypeID() {
                self = .bool(number.boolValue)
            } else {
                let double = number.doubleValue
                guard double.isFinite else { return nil }
                self = .number(double)
            }
        case let text as String:
            self = .string(text)
        case let list as [Any]:
            self = .array(list.map { JSONValue(any: $0) ?? .null })
        case let fields as [String: Any]:
            var out: [String: JSONValue] = [:]
            for (key, item) in fields {
                if let converted = JSONValue(any: item) { out[key] = converted }
            }
            self = .object(out)
        case is Date:
            self = .string(ISO8601DateFormatter().string(from: value as! Date))
        default:
            return nil
        }
    }
}
