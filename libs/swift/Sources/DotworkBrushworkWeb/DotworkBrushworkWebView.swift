import DotworkPlayer
import Foundation
import SwiftUI
import WebKit

#if os(iOS)
import UIKit
#elseif os(macOS)
import AppKit
#endif

/// Immutable configuration specifying how `DotworkBrushworkWebView` locates the
/// Brushwork WebGL2 runtime JavaScript source (no global mutable singletons).
public struct DotworkBrushworkRuntimeConfiguration: Sendable, Equatable {
    public let runtimeJS: String?
    public let resourceName: String
    public let resourceExtension: String

    public init(
        runtimeJS: String? = nil,
        resourceName: String = "dotwork-brushwork-runtime",
        resourceExtension: String = "js"
    ) {
        self.runtimeJS = runtimeJS
        self.resourceName = resourceName
        self.resourceExtension = resourceExtension
    }

    /// Resolves the Brushwork runtime JS source in priority order:
    /// 1. Embedded runtime bundled inside the `.dotwork` archive.
    /// 2. Explicit `runtimeJS` supplied via this immutable configuration.
    /// 3. Resource file (`dotwork-brushwork-runtime.js`) in `appBundle`.
    public func resolveRuntimeJS(bundle: DotworkBundle, appBundle: Bundle = .main) -> String? {
        if let embedded = bundle.brushworkRuntimeJS, !embedded.isEmpty {
            return embedded
        }
        if let explicit = runtimeJS, !explicit.isEmpty {
            return explicit
        }
        if let url = appBundle.url(forResource: resourceName, withExtension: resourceExtension),
           let data = try? Data(contentsOf: url),
           let str = String(data: data, encoding: .utf8) {
            return str
        }
        return nil
    }
}

/// Serializable control command bridged into the encapsulated Brushwork WebGL2 runtime.
public enum DotworkBrushworkBridgeCommand: Sendable, Equatable {
    case goToScene(id: String, manner: String?)
    case setDriver(id: String, value: Double)
    case fireCue(id: String)
    case setStyleOverrides([String: DotworkValue])
    case setPlaying(Bool)
    case setCalm(Bool)

    public func toJSONString() -> String {
        var payload: [String: Any] = [:]
        switch self {
        case let .goToScene(id, manner):
            payload["kind"] = "goToScene"
            payload["scene"] = id
            if let manner { payload["manner"] = manner }
        case let .setDriver(id, value):
            payload["kind"] = "setDriver"
            payload["driver"] = id
            payload["value"] = value
        case let .fireCue(id):
            payload["kind"] = "fireCue"
            payload["cueId"] = id
        case let .setStyleOverrides(params):
            payload["kind"] = "setStyleOverrides"
            var overrides: [String: Any] = [:]
            for (k, v) in params {
                overrides[k] = Self.jsonObject(for: v)
            }
            payload["overrides"] = overrides
        case let .setPlaying(playing):
            payload["kind"] = "setPlaying"
            payload["playing"] = playing
        case let .setCalm(calm):
            payload["kind"] = "setCalm"
            payload["calm"] = calm
        }
        guard let data = try? JSONSerialization.data(withJSONObject: payload, options: [.sortedKeys]),
              let str = String(data: data, encoding: .utf8) else {
            return "{}"
        }
        return str
    }

    private static func jsonObject(for value: DotworkValue) -> Any {
        switch value {
        case .null: return NSNull()
        case let .bool(b): return b
        case let .number(n): return n
        case let .string(s): return s
        case let .array(items): return items.map(jsonObject(for:))
        case let .object(dict): return dict.mapValues(jsonObject(for:))
        }
    }
}

/// Optional SwiftUI view for Brushwork `.dotwork` story bundles backed by an isolated,
/// zero-network `WKWebView` + `WKURLSchemeHandler`. Lives in the separate `DotworkBrushworkWeb`
/// product so `DotworkPlayer` itself stays 100% pure Metal + `JavaScriptCore` with zero `WebKit`.
public struct DotworkBrushworkWebView: View {
    private let bundle: DotworkBundle
    private let runtimeConfig: DotworkBrushworkRuntimeConfiguration
    private let resourceBundle: Bundle
    private var params: [String: DotworkValue] = [:]
    private var roles: [String: String] = [:]
    private var drivers: [String: Double] = [:]
    private var sceneId: String?
    private var sceneTransition: DotworkTransition?
    private var cueTrigger: (id: String, nonce: Int)?
    private var playing: Bool = true
    private var calm: Bool?
    private var onCueHandler: (@MainActor (DotworkEvent) -> Void)?

    public init(
        bundle: DotworkBundle,
        runtime: DotworkBrushworkRuntimeConfiguration = DotworkBrushworkRuntimeConfiguration(),
        resourceBundle: Bundle = .main
    ) {
        self.bundle = bundle
        self.runtimeConfig = runtime
        self.resourceBundle = resourceBundle
    }

    public func param(_ id: String, _ value: Double) -> DotworkBrushworkWebView {
        var copy = self
        copy.params[id] = .number(value)
        return copy
    }

    public func param(_ id: String, _ value: String) -> DotworkBrushworkWebView {
        var copy = self
        copy.params[id] = .string(value)
        return copy
    }

    public func param(_ id: String, _ value: Bool) -> DotworkBrushworkWebView {
        var copy = self
        copy.params[id] = .bool(value)
        return copy
    }

    public func role(_ role: String, _ hex: String) -> DotworkBrushworkWebView {
        var copy = self
        copy.roles[role] = hex
        return copy
    }

    public func scene(_ id: String, spring: DotworkSpring = .smooth) -> DotworkBrushworkWebView {
        var copy = self
        copy.sceneId = id
        copy.sceneTransition = .spring(spring)
        return copy
    }

    public func scene(_ id: String, transition: DotworkTransition) -> DotworkBrushworkWebView {
        var copy = self
        copy.sceneId = id
        copy.sceneTransition = transition
        return copy
    }

    public func driver(_ id: String, _ value: Double) -> DotworkBrushworkWebView {
        var copy = self
        copy.drivers[id] = value
        return copy
    }

    public func fireCue(_ id: String, nonce: Int) -> DotworkBrushworkWebView {
        var copy = self
        copy.cueTrigger = (id, nonce)
        return copy
    }

    public func playing(_ isPlaying: Bool) -> DotworkBrushworkWebView {
        var copy = self
        copy.playing = isPlaying
        return copy
    }

    public func calm(_ isCalm: Bool?) -> DotworkBrushworkWebView {
        var copy = self
        copy.calm = isCalm
        return copy
    }

    public func onCue(_ handler: @escaping @MainActor (DotworkEvent) -> Void) -> DotworkBrushworkWebView {
        var copy = self
        copy.onCueHandler = handler
        return copy
    }

    private var config: DotworkViewConfig {
        DotworkViewConfig(
            source: .data(Data()),
            params: params,
            roles: roles,
            drivers: drivers,
            sceneId: sceneId,
            sceneTransition: sceneTransition,
            cueTrigger: cueTrigger,
            playing: playing,
            calm: calm,
            allowOutsideSweet: false,
            stopAtPass: nil,
            onCue: onCueHandler
        )
    }

    public var body: some View {
        DotworkBrushworkRepresentable(
            bundle: bundle,
            runtimeConfig: runtimeConfig,
            resourceBundle: resourceBundle,
            config: config
        )
    }
}

/// Shared zero-network `WKURLSchemeHandler` serving a single `.dotwork` Brushwork archive
/// over `dotwork-bundle://app/...`.
final class DotworkBrushworkSchemeHandler: NSObject, WKURLSchemeHandler {
    nonisolated static let scheme = "dotwork-bundle"
    private let bundle: DotworkBundle
    private let runtimeJS: String

    init(bundle: DotworkBundle, runtimeJS: String) {
        self.bundle = bundle
        self.runtimeJS = runtimeJS
        super.init()
    }

    func webView(_ webView: WKWebView, start urlSchemeTask: any WKURLSchemeTask) {
        guard let url = urlSchemeTask.request.url else {
            urlSchemeTask.didFailWithError(DotworkError.render("Invalid brushwork bundle URL."))
            return
        }
        let path = url.path.trimmingCharacters(in: CharacterSet(charactersIn: "/"))
        let (data, mime): (Data, String)
        if path.isEmpty || path == "index.html" {
            data = Data(Self.hostHTML.utf8)
            mime = "text/html; charset=utf-8"
        } else if path == "runtime.js" {
            data = Data(runtimeJS.utf8)
            mime = "application/javascript; charset=utf-8"
        } else if path == "book.json", let book = bundle.brushworkBookJSON {
            data = book
            mime = "application/json; charset=utf-8"
        } else if path == "behavior.js", let js = bundle.behaviorJS {
            data = Data(js.utf8)
            mime = "application/javascript; charset=utf-8"
        } else if let asset = bundle.assetData(forKey: path) {
            data = asset
            mime = Self.mimeType(for: path)
        } else {
            let notFound: URLResponse = HTTPURLResponse(url: url, statusCode: 404, httpVersion: nil, headerFields: nil)
                ?? URLResponse(url: url, mimeType: "text/plain", expectedContentLength: 0, textEncodingName: nil)
            urlSchemeTask.didReceive(notFound)
            urlSchemeTask.didFinish()
            return
        }
        let resp = URLResponse(url: url, mimeType: mime, expectedContentLength: data.count, textEncodingName: nil)
        urlSchemeTask.didReceive(resp)
        urlSchemeTask.didReceive(data)
        urlSchemeTask.didFinish()
    }

    func webView(_ webView: WKWebView, stop urlSchemeTask: any WKURLSchemeTask) {}

    private static func mimeType(for path: String) -> String {
        let lower = path.lowercased()
        if lower.hasSuffix(".json") { return "application/json; charset=utf-8" }
        if lower.hasSuffix(".png") { return "image/png" }
        if lower.hasSuffix(".webp") { return "image/webp" }
        if lower.hasSuffix(".jpg") || lower.hasSuffix(".jpeg") { return "image/jpeg" }
        if lower.hasSuffix(".js") { return "application/javascript; charset=utf-8" }
        return "application/octet-stream"
    }

    nonisolated static func isAllowedNavigationURL(_ url: URL?) -> Bool {
        guard let url else { return false }
        if let scheme = url.scheme?.lowercased() {
            if scheme == Self.scheme { return true }
            if scheme == "about", url.absoluteString.lowercased() == "about:blank" { return true }
        }
        return false
    }

    nonisolated static let hostHTML = """
    <!doctype html>
    <html>
    <head>
      <meta charset="utf-8" />
      <meta http-equiv="Content-Security-Policy" content="default-src 'none'; script-src dotwork-bundle: 'unsafe-inline'; style-src 'unsafe-inline'; img-src dotwork-bundle: data: blob:; connect-src dotwork-bundle:; font-src dotwork-bundle: data:; frame-src 'none'; object-src 'none'; base-uri 'none';" />
      <meta name="viewport" content="width=device-width,initial-scale=1,maximum-scale=1,user-scalable=no" />
      <style>
        html, body, #stage { margin: 0; padding: 0; width: 100%; height: 100%; overflow: hidden; background: transparent; }
        canvas { display: block; width: 100%; height: 100%; touch-action: none; }
      </style>
    </head>
    <body>
      <div id="stage"><canvas id="dotwork-canvas"></canvas></div>
      <script src="dotwork-bundle://app/runtime.js"></script>
      <script>
        (function () {
          const post = (msg) => {
            try { window.webkit?.messageHandlers?.dotwork?.postMessage(msg); } catch (_) {}
          };
          let host = null;
          let firstFramePosted = false;
          const notifyFirstFrame = () => {
            if (firstFramePosted) return;
            firstFramePosted = true;
            post({ type: 'firstFrameReady' });
          };
          const queue = [];
          window.__dotworkReceive = function (cmd) {
            if (!host) { queue.push(cmd); return; }
            host.send(cmd);
          };
          async function boot() {
            const canvas = document.getElementById('dotwork-canvas');
            const book = await fetch('dotwork-bundle://app/book.json').then((r) => r.json());
            const mount = window.DotworkBrushworkPlayer?.mount;
            if (typeof mount !== 'function') {
              post({ type: 'error', message: 'DotworkBrushworkPlayer runtime not loaded.' });
              return;
            }
            host = mount(canvas, {
              book,
              onCue: (ev) => post({ type: 'cue', id: ev.id || ev.cueId || '', time: ev.time || 0 }),
              onFirstFrame: notifyFirstFrame,
            });
            while (queue.length > 0) host.send(queue.shift());
            notifyFirstFrame();
          }
          boot().catch((e) => post({ type: 'error', message: String(e) }));
        })();
      </script>
    </body>
    </html>
    """
}

@MainActor
private final class DotworkBrushworkMessageBridge: NSObject, WKScriptMessageHandler {
    var onFirstFrame: (@MainActor () -> Void)?
    var onCue: (@MainActor (DotworkEvent) -> Void)?

    func userContentController(_ userContentController: WKUserContentController, didReceive message: WKScriptMessage) {
        guard let dict = message.body as? [String: Any],
              let type = dict["type"] as? String else { return }
        if type == "firstFrameReady" {
            onFirstFrame?()
        } else if type == "cue", let cueId = dict["id"] as? String {
            let source = (dict["source"] as? String) ?? "brushwork"
            onCue?(DotworkEvent(type: "cue", id: cueId, source: source))
        }
    }
}

#if os(iOS)
struct DotworkBrushworkRepresentable: UIViewRepresentable {
    let bundle: DotworkBundle
    let runtimeConfig: DotworkBrushworkRuntimeConfiguration
    let resourceBundle: Bundle
    let config: DotworkViewConfig

    func makeUIView(context: Context) -> DotworkBrushworkHostUIView {
        let view = DotworkBrushworkHostUIView(
            bundle: bundle,
            runtimeConfig: runtimeConfig,
            resourceBundle: resourceBundle
        )
        view.apply(config: config)
        return view
    }

    func updateUIView(_ uiView: DotworkBrushworkHostUIView, context: Context) {
        uiView.apply(config: config)
    }

    static func dismantleUIView(_ uiView: DotworkBrushworkHostUIView, coordinator: ()) {
        uiView.teardown()
    }
}

@MainActor
private final class WeakBrushworkScriptMessageHandler: NSObject, WKScriptMessageHandler {
    private weak var target: (any WKScriptMessageHandler)?

    init(target: any WKScriptMessageHandler) {
        self.target = target
    }

    func userContentController(
        _ userContentController: WKUserContentController,
        didReceive message: WKScriptMessage
    ) {
        target?.userContentController(userContentController, didReceive: message)
    }
}

@MainActor
final class DotworkBrushworkHostUIView: UIView, WKNavigationDelegate {
    private let webView: WKWebView
    private let bridge = DotworkBrushworkMessageBridge()
    private var posterView: UIImageView?
    private var isPageLoaded: Bool = false
    private var pendingCommands: [DotworkBrushworkBridgeCommand] = []
    private var lastSceneId: String?
    private var lastDrivers: [String: Double] = [:]
    private var lastParams: [String: DotworkValue] = [:]
    private var lastCueNonce: Int = -1
    private var lastPlaying: Bool = true
    private var lastCalm: Bool = false

    init(
        bundle: DotworkBundle,
        runtimeConfig: DotworkBrushworkRuntimeConfiguration,
        resourceBundle: Bundle
    ) {
        let cfg = WKWebViewConfiguration()
        cfg.allowsInlineMediaPlayback = true
        let runtimeJS = runtimeConfig.resolveRuntimeJS(bundle: bundle, appBundle: resourceBundle) ?? ""
        let handler = DotworkBrushworkSchemeHandler(bundle: bundle, runtimeJS: runtimeJS)
        cfg.setURLSchemeHandler(handler, forURLScheme: DotworkBrushworkSchemeHandler.scheme)
        let ucc = WKUserContentController()
        ucc.add(WeakBrushworkScriptMessageHandler(target: bridge), name: "dotwork")
        cfg.userContentController = ucc

        self.webView = WKWebView(frame: .zero, configuration: cfg)
        super.init(frame: .zero)
        backgroundColor = .clear
        webView.navigationDelegate = self
        webView.isOpaque = false
        webView.backgroundColor = .clear
        webView.scrollView.isScrollEnabled = false
        webView.autoresizingMask = [.flexibleWidth, .flexibleHeight]
        addSubview(webView)

        if let poster = bundle.posterData, let img = UIImage(data: poster) {
            let iv = UIImageView(image: img)
            iv.contentMode = .scaleAspectFill
            iv.clipsToBounds = true
            iv.autoresizingMask = [.flexibleWidth, .flexibleHeight]
            addSubview(iv)
            self.posterView = iv
        }

        bridge.onFirstFrame = { [weak self] in
            guard let self, let pv = self.posterView else { return }
            UIView.animate(withDuration: 0.14, animations: { pv.alpha = 0 }) { _ in
                pv.removeFromSuperview()
                self.posterView = nil
            }
        }

        if let url = URL(string: "\(DotworkBrushworkSchemeHandler.scheme)://app/index.html") {
            webView.load(URLRequest(url: url))
        }
    }

    required init?(coder: NSCoder) { fatalError("init(coder:) not supported") }

    func webView(
        _ webView: WKWebView,
        decidePolicyFor navigationAction: WKNavigationAction,
        decisionHandler: @escaping @MainActor (WKNavigationActionPolicy) -> Void
    ) {
        decisionHandler(DotworkBrushworkSchemeHandler.isAllowedNavigationURL(navigationAction.request.url) ? .allow : .cancel)
    }

    func webView(_ webView: WKWebView, didFinish navigation: WKNavigation!) {
        isPageLoaded = true
        let queued = pendingCommands
        pendingCommands.removeAll()
        for cmd in queued {
            evaluate(cmd)
        }
    }

    override func layoutSubviews() {
        super.layoutSubviews()
        webView.frame = bounds
        posterView?.frame = bounds
    }

    func apply(config: DotworkViewConfig) {
        bridge.onCue = config.onCue
        if let scene = config.sceneId, scene != lastSceneId {
            lastSceneId = scene
            send(.goToScene(id: scene, manner: nil))
        }
        for (k, v) in config.drivers where lastDrivers[k] != v {
            send(.setDriver(id: k, value: v))
        }
        lastDrivers = config.drivers
        if config.params != lastParams {
            lastParams = config.params
            send(.setStyleOverrides(config.params))
        }
        if let cue = config.cueTrigger, cue.nonce != lastCueNonce {
            lastCueNonce = cue.nonce
            send(.fireCue(id: cue.id))
        }
        if config.playing != lastPlaying {
            lastPlaying = config.playing
            send(.setPlaying(config.playing))
        }
        let autoCalm = UIAccessibility.isReduceMotionEnabled || ProcessInfo.processInfo.isLowPowerModeEnabled
        let effectiveCalm = config.calm ?? autoCalm
        if effectiveCalm != lastCalm {
            lastCalm = effectiveCalm
            send(.setCalm(effectiveCalm))
        }
    }

    func teardown() {
        webView.stopLoading()
        webView.navigationDelegate = nil
        webView.configuration.userContentController.removeScriptMessageHandler(forName: "dotwork")
        bridge.onFirstFrame = nil
        bridge.onCue = nil
    }

    private func send(_ command: DotworkBrushworkBridgeCommand) {
        if !isPageLoaded {
            pendingCommands.append(command)
            return
        }
        evaluate(command)
    }

    private func evaluate(_ command: DotworkBrushworkBridgeCommand) {
        let js = "window.__dotworkReceive && window.__dotworkReceive(\(command.toJSONString()));"
        webView.evaluateJavaScript(js, completionHandler: nil)
    }
}
#elseif os(macOS)
struct DotworkBrushworkRepresentable: NSViewRepresentable {
    let bundle: DotworkBundle
    let runtimeConfig: DotworkBrushworkRuntimeConfiguration
    let resourceBundle: Bundle
    let config: DotworkViewConfig

    func makeNSView(context: Context) -> DotworkBrushworkHostNSView {
        let view = DotworkBrushworkHostNSView(
            bundle: bundle,
            runtimeConfig: runtimeConfig,
            resourceBundle: resourceBundle
        )
        view.apply(config: config)
        return view
    }

    func updateNSView(_ nsView: DotworkBrushworkHostNSView, context: Context) {
        nsView.apply(config: config)
    }

    static func dismantleNSView(_ nsView: DotworkBrushworkHostNSView, coordinator: ()) {
        nsView.teardown()
    }
}

@MainActor
private final class WeakBrushworkScriptMessageHandler: NSObject, WKScriptMessageHandler {
    private weak var target: (any WKScriptMessageHandler)?

    init(target: any WKScriptMessageHandler) {
        self.target = target
    }

    func userContentController(
        _ userContentController: WKUserContentController,
        didReceive message: WKScriptMessage
    ) {
        target?.userContentController(userContentController, didReceive: message)
    }
}

@MainActor
final class DotworkBrushworkHostNSView: NSView, WKNavigationDelegate {
    private let webView: WKWebView
    private let bridge = DotworkBrushworkMessageBridge()
    private var posterView: NSImageView?
    private var isPageLoaded: Bool = false
    private var pendingCommands: [DotworkBrushworkBridgeCommand] = []
    private var lastSceneId: String?
    private var lastDrivers: [String: Double] = [:]
    private var lastParams: [String: DotworkValue] = [:]
    private var lastCueNonce: Int = -1
    private var lastPlaying: Bool = true
    private var lastCalm: Bool = false

    init(
        bundle: DotworkBundle,
        runtimeConfig: DotworkBrushworkRuntimeConfiguration,
        resourceBundle: Bundle
    ) {
        let cfg = WKWebViewConfiguration()
        let runtimeJS = runtimeConfig.resolveRuntimeJS(bundle: bundle, appBundle: resourceBundle) ?? ""
        let handler = DotworkBrushworkSchemeHandler(bundle: bundle, runtimeJS: runtimeJS)
        cfg.setURLSchemeHandler(handler, forURLScheme: DotworkBrushworkSchemeHandler.scheme)
        let ucc = WKUserContentController()
        ucc.add(WeakBrushworkScriptMessageHandler(target: bridge), name: "dotwork")
        cfg.userContentController = ucc

        self.webView = WKWebView(frame: .zero, configuration: cfg)
        super.init(frame: .zero)
        wantsLayer = true
        webView.navigationDelegate = self
        webView.setValue(false, forKey: "drawsBackground")
        webView.autoresizingMask = [.width, .height]
        addSubview(webView)

        if let poster = bundle.posterData, let img = NSImage(data: poster) {
            let iv = NSImageView(image: img)
            iv.imageScaling = .scaleProportionallyUpOrDown
            iv.autoresizingMask = [.width, .height]
            addSubview(iv)
            self.posterView = iv
        }

        bridge.onFirstFrame = { [weak self] in
            self?.posterView?.removeFromSuperview()
            self?.posterView = nil
        }

        if let url = URL(string: "\(DotworkBrushworkSchemeHandler.scheme)://app/index.html") {
            webView.load(URLRequest(url: url))
        }
    }

    required init?(coder: NSCoder) { fatalError("init(coder:) not supported") }

    func webView(
        _ webView: WKWebView,
        decidePolicyFor navigationAction: WKNavigationAction,
        decisionHandler: @escaping @MainActor (WKNavigationActionPolicy) -> Void
    ) {
        decisionHandler(DotworkBrushworkSchemeHandler.isAllowedNavigationURL(navigationAction.request.url) ? .allow : .cancel)
    }

    func webView(_ webView: WKWebView, didFinish navigation: WKNavigation!) {
        isPageLoaded = true
        let queued = pendingCommands
        pendingCommands.removeAll()
        for cmd in queued {
            evaluate(cmd)
        }
    }

    override func layout() {
        super.layout()
        webView.frame = bounds
        posterView?.frame = bounds
    }

    func apply(config: DotworkViewConfig) {
        bridge.onCue = config.onCue
        if let scene = config.sceneId, scene != lastSceneId {
            lastSceneId = scene
            send(.goToScene(id: scene, manner: nil))
        }
        for (k, v) in config.drivers where lastDrivers[k] != v {
            send(.setDriver(id: k, value: v))
        }
        lastDrivers = config.drivers
        if config.params != lastParams {
            lastParams = config.params
            send(.setStyleOverrides(config.params))
        }
        if let cue = config.cueTrigger, cue.nonce != lastCueNonce {
            lastCueNonce = cue.nonce
            send(.fireCue(id: cue.id))
        }
        if config.playing != lastPlaying {
            lastPlaying = config.playing
            send(.setPlaying(config.playing))
        }
        let effectiveCalm = config.calm ?? NSWorkspace.shared.accessibilityDisplayShouldReduceMotion
        if effectiveCalm != lastCalm {
            lastCalm = effectiveCalm
            send(.setCalm(effectiveCalm))
        }
    }

    func teardown() {
        webView.stopLoading()
        webView.navigationDelegate = nil
        webView.configuration.userContentController.removeScriptMessageHandler(forName: "dotwork")
        bridge.onFirstFrame = nil
        bridge.onCue = nil
    }

    private func send(_ command: DotworkBrushworkBridgeCommand) {
        if !isPageLoaded {
            pendingCommands.append(command)
            return
        }
        evaluate(command)
    }

    private func evaluate(_ command: DotworkBrushworkBridgeCommand) {
        let js = "window.__dotworkReceive && window.__dotworkReceive(\(command.toJSONString()));"
        webView.evaluateJavaScript(js, completionHandler: nil)
    }
}
#endif
