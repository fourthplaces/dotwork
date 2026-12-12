import Foundation
import Metal
import QuartzCore
import SwiftUI

#if os(iOS)
import UIKit
#elseif os(macOS)
import AppKit
#endif

/// Declarative SwiftUI view for any `.dotwork` bundle, backed by native Metal (`DotworkMetalRenderer`).
///
/// ```swift
/// DotworkView("currents")
///     .param("wake", wake)
///     .role("ink", "#c9a3ea")
///     .scene("amber-dusk", spring: .snappy)
///     .driver("scroll", scrollProgress)
///     .onCue { cue in ... }
/// ```
public struct DotworkView: View {
    public enum Source: Equatable, Sendable {
        case named(String, Bundle)
        case url(URL)
        case data(Data)
    }

    private let source: Source
    private var params: [String: DotworkValue] = [:]
    private var roles: [String: String] = [:]
    private var drivers: [String: Double] = [:]
    private var sceneId: String?
    private var sceneTransition: DotworkTransition?
    private var cueTrigger: (id: String, nonce: Int)?
    private var playing: Bool = true
    private var calm: Bool?
    private var fallbackTier: String?
    private var allowOutsideSweet: Bool = false
    private var stopAtPass: String?
    private var onCueHandler: (@MainActor (DotworkEvent) -> Void)?

    public init(_ name: String, bundle: Bundle = .main) {
        self.source = .named(name, bundle)
    }

    public init(url: URL) {
        self.source = .url(url)
    }

    public init(data: Data) {
        self.source = .data(data)
    }

    // MARK: - Declarative Modifiers

    public func param(_ id: String, _ value: Double) -> DotworkView {
        var copy = self
        copy.params[id] = .number(value)
        return copy
    }

    public func param(_ id: String, _ value: Int) -> DotworkView {
        param(id, Double(value))
    }

    public func param(_ id: String, _ value: CGFloat) -> DotworkView {
        param(id, Double(value))
    }

    public func param(_ id: String, _ value: String) -> DotworkView {
        var copy = self
        copy.params[id] = .string(value)
        return copy
    }

    public func param(_ id: String, _ value: Bool) -> DotworkView {
        var copy = self
        copy.params[id] = .bool(value)
        return copy
    }

    public func param(_ id: String, _ value: Color) -> DotworkView {
        param(id, dotworkColorToHex(value))
    }

    public func role(_ role: String, _ hex: String) -> DotworkView {
        var copy = self
        copy.roles[role] = hex
        return copy
    }

    public func role(_ role: String, _ color: Color) -> DotworkView {
        self.role(role, dotworkColorToHex(color))
    }

    public func scene(_ id: String, spring: DotworkSpring = .smooth) -> DotworkView {
        var copy = self
        copy.sceneId = id
        copy.sceneTransition = .spring(spring)
        return copy
    }

    public func scene(_ id: String, transition: DotworkTransition) -> DotworkView {
        var copy = self
        copy.sceneId = id
        copy.sceneTransition = transition
        return copy
    }

    public func driver(_ id: String, _ value: Double) -> DotworkView {
        var copy = self
        copy.drivers[id] = value
        return copy
    }

    public func driver(_ id: String, _ value: CGFloat) -> DotworkView {
        driver(id, Double(value))
    }

    public func driver(_ id: String, _ value: Int) -> DotworkView {
        driver(id, Double(value))
    }

    public func fireCue(_ id: String, nonce: Int) -> DotworkView {
        var copy = self
        copy.cueTrigger = (id, nonce)
        return copy
    }

    public func playing(_ isPlaying: Bool) -> DotworkView {
        var copy = self
        copy.playing = isPlaying
        return copy
    }

    public func calm(_ isCalm: Bool?) -> DotworkView {
        var copy = self
        copy.calm = isCalm
        return copy
    }

    /// Declares an explicit preferred fallback tier (`"metal"`, `"static-svg"`, `"calm"`).
    /// Setting `"calm"` forces calm-mode rendering regardless of modifier order.
    public func fallback(_ tier: String?) -> DotworkView {
        var copy = self
        copy.fallbackTier = tier
        return copy
    }

    public func allowOutsideSweet(_ allow: Bool) -> DotworkView {
        var copy = self
        copy.allowOutsideSweet = allow
        return copy
    }

    public func stopAtPass(_ passId: String?) -> DotworkView {
        var copy = self
        copy.stopAtPass = passId
        return copy
    }

    public func onCue(_ handler: @escaping @MainActor (DotworkEvent) -> Void) -> DotworkView {
        var copy = self
        copy.onCueHandler = handler
        return copy
    }

    private var config: DotworkViewConfig {
        let effectiveCalm: Bool? =
            (fallbackTier?.lowercased() == "calm") ? true : calm
        return DotworkViewConfig(
            source: source,
            params: params,
            roles: roles,
            drivers: drivers,
            sceneId: sceneId,
            sceneTransition: sceneTransition,
            cueTrigger: cueTrigger,
            playing: playing,
            calm: effectiveCalm,
            allowOutsideSweet: allowOutsideSweet,
            stopAtPass: stopAtPass,
            onCue: onCueHandler
        )
    }

    public var body: some View {
        DotworkRoutedView(config: config)
    }
}

public struct DotworkViewConfig {
    public let source: DotworkView.Source
    public let params: [String: DotworkValue]
    public let roles: [String: String]
    public let drivers: [String: Double]
    public let sceneId: String?
    public let sceneTransition: DotworkTransition?
    public let cueTrigger: (id: String, nonce: Int)?
    public let playing: Bool
    public let calm: Bool?
    public let allowOutsideSweet: Bool
    public let stopAtPass: String?
    public let onCue: (@MainActor (DotworkEvent) -> Void)?

    public init(
        source: DotworkView.Source,
        params: [String: DotworkValue],
        roles: [String: String],
        drivers: [String: Double],
        sceneId: String?,
        sceneTransition: DotworkTransition?,
        cueTrigger: (id: String, nonce: Int)?,
        playing: Bool,
        calm: Bool?,
        allowOutsideSweet: Bool,
        stopAtPass: String?,
        onCue: (@MainActor (DotworkEvent) -> Void)?
    ) {
        self.source = source
        self.params = params
        self.roles = roles
        self.drivers = drivers
        self.sceneId = sceneId
        self.sceneTransition = sceneTransition
        self.cueTrigger = cueTrigger
        self.playing = playing
        self.calm = calm
        self.allowOutsideSweet = allowOutsideSweet
        self.stopAtPass = stopAtPass
        self.onCue = onCue
    }
}

private final class BundleRouteCache: ObservableObject {
    private var cachedSource: DotworkView.Source?
    private var cachedBundle: DotworkBundle?

    func loadedBundle(for source: DotworkView.Source) -> DotworkBundle? {
        if cachedSource == source, let cachedBundle {
            return cachedBundle
        }
        let loaded: DotworkBundle?
        switch source {
        case let .named(name, bundle):
            loaded = try? DotworkBundle.named(name, in: bundle)
        case let .url(url):
            loaded = try? DotworkBundle(url: url)
        case let .data(data):
            loaded = try? DotworkBundle(data: data)
        }
        if let loaded {
            cachedSource = source
            cachedBundle = loaded
        }
        return loaded
    }
}

/// Pure-Metal `DotworkView` router. `DotworkPlayer` itself never links `WebKit`:
/// - `.skin` bundles route into `DotworkMetalRenderer`
/// - `.portableGpu` bundles route directly into `DotworkPortableGpuRenderer` + `DotworkGpuScriptHost` (Metal + JSC)
/// - `.brushwork` bundles with Naga-compiled `portableGpu` shaders route directly into `DotworkBrushworkMetalRepresentable` (100% pure Metal, zero WebKit), falling back to the embedded poster only for legacy bundles without compiled Metal shaders.
private struct DotworkRoutedView: View {
    let config: DotworkViewConfig
    @StateObject private var routeCache = BundleRouteCache()

    var body: some View {
        if let bundle = routeCache.loadedBundle(for: config.source) {
            switch bundle.kind {
            case .brushwork:
                if let spec = bundle.portableGpuSpec, let bookData = bundle.brushworkBookJSON {
                    DotworkBrushworkMetalRepresentable(spec: spec, bookData: bookData, config: config)
                } else {
                    DotworkPosterFallbackView(posterData: bundle.posterData)
                }
            case .portableGpu:
                if let spec = bundle.portableGpuSpec {
                    DotworkPortableGpuRepresentable(spec: spec, config: config)
                } else {
                    Color.clear
                }
            case .skin:
                DotworkMetalRepresentable(config: config)
            }
        } else {
            DotworkMetalRepresentable(config: config)
        }
    }
}

// MARK: - Portable GPU Native Metal + JSC Host View

private func dotworkColorToHex(_ color: Color) -> String {
    #if os(iOS)
    let ui = UIColor(color)
    var r: CGFloat = 0
    var g: CGFloat = 0
    var b: CGFloat = 0
    var a: CGFloat = 1
    if ui.getRed(&r, green: &g, blue: &b, alpha: &a) {
        let ri = max(0, min(255, Int(round(r * 255))))
        let gi = max(0, min(255, Int(round(g * 255))))
        let bi = max(0, min(255, Int(round(b * 255))))
        return String(format: "#%02x%02x%02x", ri, gi, bi)
    }
    return "#6366f1"
    #elseif os(macOS)
    let ns = NSColor(color)
    if let srgb = ns.usingColorSpace(.sRGB) {
        let ri = max(0, min(255, Int(round(srgb.redComponent * 255))))
        let gi = max(0, min(255, Int(round(srgb.greenComponent * 255))))
        let bi = max(0, min(255, Int(round(srgb.blueComponent * 255))))
        return String(format: "#%02x%02x%02x", ri, gi, bi)
    }
    return "#6366f1"
    #else
    return "#6366f1"
    #endif
}

private func dotworkValueToJSONObject(_ value: DotworkValue) -> Any {
    switch value {
    case .null: return NSNull()
    case .bool(let b): return b
    case .number(let n): return n
    case .string(let s): return s
    case .array(let items): return items.map(dotworkValueToJSONObject)
    case .object(let dict): return dict.mapValues(dotworkValueToJSONObject)
    }
}

private func encodePortableGpuDocJSON(
    spec: DotworkPortableGpuBundleSpec,
    config: DotworkViewConfig,
    pendingCue: String?
) -> String {
    var payload: [String: Any] = [:]
    if let initialData = spec.initialSceneJSON,
       let baseObj = try? JSONSerialization.jsonObject(with: initialData) as? [String: Any] {
        payload = baseObj
    }

    var paramsDict = (payload["params"] as? [String: Any]) ?? [:]
    for (k, v) in config.params {
        paramsDict[k] = dotworkValueToJSONObject(v)
    }
    if !paramsDict.isEmpty {
        payload["params"] = paramsDict
        for (k, v) in paramsDict where payload[k] == nil {
            payload[k] = v
        }
    }

    var driversDict = (payload["drivers"] as? [String: Double]) ?? [:]
    for (k, v) in config.drivers {
        driversDict[k] = v
    }
    for (k, v) in config.params {
        if case .number(let num) = v, driversDict[k] == nil {
            driversDict[k] = num
        }
    }
    if !driversDict.isEmpty {
        payload["drivers"] = driversDict
    }

    if !config.roles.isEmpty {
        payload["roles"] = config.roles
        var tokensDict = (payload["tokens"] as? [String: Any]) ?? [:]
        for (k, hex) in config.roles {
            tokensDict[k] = hex
        }
        payload["tokens"] = tokensDict
    }

    var variantsDict = (payload["variants"] as? [String: Any]) ?? [:]
    if let calm = config.calm {
        variantsDict["calm"] = calm
    }
    if !variantsDict.isEmpty {
        payload["variants"] = variantsDict
    }

    if let sceneId = config.sceneId {
        payload["sceneId"] = sceneId
    }
    if let cue = pendingCue {
        payload["cue"] = cue
    }
    guard let data = try? JSONSerialization.data(withJSONObject: payload),
          let str = String(data: data, encoding: .utf8) else {
        return "{}"
    }
    return str
}

#if os(iOS)
private struct DotworkPortableGpuRepresentable: UIViewRepresentable {
    let spec: DotworkPortableGpuBundleSpec
    let config: DotworkViewConfig

    func makeUIView(context: Context) -> DotworkPortableGpuHostUIView {
        let view = DotworkPortableGpuHostUIView(spec: spec)
        view.apply(config: config)
        return view
    }

    func updateUIView(_ uiView: DotworkPortableGpuHostUIView, context: Context) {
        uiView.apply(config: config)
    }
}

@MainActor
private final class DotworkPortableGpuHostUIView: UIView {
    override class var layerClass: AnyClass { CAMetalLayer.self }
    private var metalLayer: CAMetalLayer { layer as! CAMetalLayer }
    private let spec: DotworkPortableGpuBundleSpec
    private var renderer: DotworkPortableGpuRenderer?
    private var scriptHost: DotworkGpuScriptHost?
    private var displayLink: CADisplayLink?
    private var playing = true
    private var latestConfig: DotworkViewConfig?
    private var lastCueNonce: Int = -1
    private var pendingCueId: String?

    init(spec: DotworkPortableGpuBundleSpec) {
        self.spec = spec
        super.init(frame: .zero)
        metalLayer.pixelFormat = .bgra8Unorm
        metalLayer.framebufferOnly = true
        backgroundColor = .clear
        do {
            let r = try DotworkPortableGpuRenderer(passes: spec.passes)
            let host = try DotworkGpuScriptHost(
                scriptSource: spec.scriptSource,
                maxInstances: spec.maxInstances,
                strideBytes: spec.strideBytes,
                fixedStepSecs: spec.fixedStepSecs,
                seed: spec.seed
            )
            self.metalLayer.device = r.device
            self.renderer = r
            self.scriptHost = host
        } catch {
            self.renderer = nil
            self.scriptHost = nil
        }
    }

    required init?(coder: NSCoder) { fatalError("init(coder:) not supported") }

    override func willMove(toWindow newWindow: UIWindow?) {
        super.willMove(toWindow: newWindow)
        if newWindow == nil {
            displayLink?.invalidate()
            displayLink = nil
        } else if renderer != nil {
            ensureDisplayLink()
            displayLink?.isPaused = !playing
        }
    }

    override func layoutSubviews() {
        super.layoutSubviews()
        let scale = min(window?.screen.scale ?? UIScreen.main.scale, 2.0)
        metalLayer.contentsScale = scale
        metalLayer.drawableSize = CGSize(width: max(1, bounds.width * scale), height: max(1, bounds.height * scale))
        if !playing || scriptHost?.latestReadyFrame() == nil {
            drawStaticFrame()
        }
    }

    func apply(config: DotworkViewConfig) {
        latestConfig = config
        if let cue = config.cueTrigger, cue.nonce != lastCueNonce {
            lastCueNonce = cue.nonce
            pendingCueId = cue.id
        }
        playing = config.playing
        ensureDisplayLink()
        displayLink?.isPaused = !playing
        if !playing {
            drawStaticFrame()
        }
    }

    private func forwardTouches(_ touches: Set<UITouch>, phase: String) {
        guard let scriptHost, bounds.width > 0, bounds.height > 0 else { return }
        let scale = Double(metalLayer.contentsScale)
        let samples: [DotworkPointerSample] = touches.map { touch in
            let pt = touch.location(in: self)
            let pressure = touch.maximumPossibleForce > 0
                ? Double(touch.force / touch.maximumPossibleForce)
                : 0.5
            return DotworkPointerSample(
                x: Double(pt.x) * scale,
                y: Double(pt.y) * scale,
                pressure: max(0.05, min(1.0, pressure)),
                phase: phase
            )
        }
        if !samples.isEmpty {
            scriptHost.pushPointerSamples(samples)
        }
    }

    override func touchesBegan(_ touches: Set<UITouch>, with event: UIEvent?) {
        super.touchesBegan(touches, with: event)
        forwardTouches(touches, phase: "began")
    }

    override func touchesMoved(_ touches: Set<UITouch>, with event: UIEvent?) {
        super.touchesMoved(touches, with: event)
        forwardTouches(touches, phase: "moved")
    }

    override func touchesEnded(_ touches: Set<UITouch>, with event: UIEvent?) {
        super.touchesEnded(touches, with: event)
        forwardTouches(touches, phase: "ended")
    }

    override func touchesCancelled(_ touches: Set<UITouch>, with event: UIEvent?) {
        super.touchesCancelled(touches, with: event)
        forwardTouches(touches, phase: "ended")
    }

    private final class WeakDisplayLinkTarget: NSObject {
        private let onTick: @MainActor (CADisplayLink) -> Bool

        init(onTick: @escaping @MainActor (CADisplayLink) -> Bool) {
            self.onTick = onTick
        }

        @MainActor @objc func handleTick(_ link: CADisplayLink) {
            if !onTick(link) {
                link.invalidate()
            }
        }
    }

    private func ensureDisplayLink() {
        guard displayLink == nil else { return }
        let proxy = WeakDisplayLinkTarget { [weak self] _ in
            guard let self else { return false }
            self.tick()
            return true
        }
        let link = CADisplayLink(target: proxy, selector: #selector(WeakDisplayLinkTarget.handleTick(_:)))
        link.add(to: .main, forMode: .common)
        displayLink = link
    }

    private func drawStaticFrame() {
        guard let renderer, let scriptHost, bounds.width > 0, bounds.height > 0 else { return }
        let w = Double(metalLayer.drawableSize.width)
        let h = Double(metalLayer.drawableSize.height)
        let docJSON = latestConfig.map { encodePortableGpuDocJSON(spec: spec, config: $0, pendingCue: pendingCueId) } ?? "{}"
        pendingCueId = nil
        guard let ready = scriptHost.stepSync(docJSON: docJSON, width: w, height: h, dpr: Double(metalLayer.contentsScale)),
              let drawable = metalLayer.nextDrawable(),
              let cmd = renderer.commandQueue.makeCommandBuffer() else { return }
        var frameU: [Float] = [Float(w), Float(h), Float(ready.time), Float(scriptHost.fixedStepSecs)]
        let frameData = Data(bytes: &frameU, count: frameU.count * MemoryLayout<Float>.stride)
        let paramsData = ready.uniforms.withUnsafeBytes { Data($0) }
        if (try? renderer.encodeFrame(
            into: cmd,
            target: drawable.texture,
            frameUniforms: frameData,
            paramsUniforms: paramsData,
            instanceBytes: ready.instanceBytes,
            instanceCount: ready.instanceCount
        )) != nil {
            cmd.present(drawable)
            cmd.commit()
        }
    }

    @objc private func tick() {
        guard playing, let renderer, let scriptHost, bounds.width > 0, bounds.height > 0 else { return }
        let w = Double(metalLayer.drawableSize.width)
        let h = Double(metalLayer.drawableSize.height)
        let docJSON = latestConfig.map { encodePortableGpuDocJSON(spec: spec, config: $0, pendingCue: pendingCueId) } ?? "{}"
        pendingCueId = nil
        scriptHost.scheduleStepAsync(docJSON: docJSON, width: w, height: h, dpr: Double(metalLayer.contentsScale))
        guard let ready = scriptHost.latestReadyFrame(),
              let drawable = metalLayer.nextDrawable(),
              let cmd = renderer.commandQueue.makeCommandBuffer() else { return }
        var frameU: [Float] = [Float(w), Float(h), Float(ready.time), Float(scriptHost.fixedStepSecs)]
        let frameData = Data(bytes: &frameU, count: frameU.count * MemoryLayout<Float>.stride)
        let paramsData = ready.uniforms.withUnsafeBytes { Data($0) }
        if (try? renderer.encodeFrame(
            into: cmd,
            target: drawable.texture,
            frameUniforms: frameData,
            paramsUniforms: paramsData,
            instanceBytes: ready.instanceBytes,
            instanceCount: ready.instanceCount
        )) != nil {
            cmd.present(drawable)
            cmd.commit()
        }
    }
}
#elseif os(macOS)
private struct DotworkPortableGpuRepresentable: NSViewRepresentable {
    let spec: DotworkPortableGpuBundleSpec
    let config: DotworkViewConfig

    func makeNSView(context: Context) -> DotworkPortableGpuHostNSView {
        let view = DotworkPortableGpuHostNSView(spec: spec)
        view.apply(config: config)
        return view
    }

    func updateNSView(_ nsView: DotworkPortableGpuHostNSView, context: Context) {
        nsView.apply(config: config)
    }
}

@MainActor
private final class DotworkPortableGpuHostNSView: NSView {
    private let metalLayer = CAMetalLayer()
    private let spec: DotworkPortableGpuBundleSpec
    private var renderer: DotworkPortableGpuRenderer?
    private var scriptHost: DotworkGpuScriptHost?
    private var timer: Timer?
    private var playing = true
    private var latestConfig: DotworkViewConfig?
    private var lastCueNonce: Int = -1
    private var pendingCueId: String?
    private var pointerTrackingArea: NSTrackingArea?

    init(spec: DotworkPortableGpuBundleSpec) {
        self.spec = spec
        super.init(frame: .zero)
        wantsLayer = true
        metalLayer.pixelFormat = .bgra8Unorm
        metalLayer.framebufferOnly = true
        layer = metalLayer
        do {
            let r = try DotworkPortableGpuRenderer(passes: spec.passes)
            let host = try DotworkGpuScriptHost(
                scriptSource: spec.scriptSource,
                maxInstances: spec.maxInstances,
                strideBytes: spec.strideBytes,
                fixedStepSecs: spec.fixedStepSecs,
                seed: spec.seed
            )
            self.metalLayer.device = r.device
            self.renderer = r
            self.scriptHost = host
        } catch {
            self.renderer = nil
            self.scriptHost = nil
        }
    }

    required init?(coder: NSCoder) { fatalError("init(coder:) not supported") }

    override func viewWillMove(toWindow newWindow: NSWindow?) {
        super.viewWillMove(toWindow: newWindow)
        if newWindow == nil {
            stopTimer()
        } else if renderer != nil && playing {
            ensureTimer()
        }
    }

    override func layout() {
        super.layout()
        let scale = min(window?.backingScaleFactor ?? 2.0, 2.0)
        metalLayer.contentsScale = scale
        metalLayer.drawableSize = CGSize(width: max(1, bounds.width * scale), height: max(1, bounds.height * scale))
        if !playing || scriptHost?.latestReadyFrame() == nil {
            drawStaticFrame()
        }
    }

    override func updateTrackingAreas() {
        super.updateTrackingAreas()
        if let existing = pointerTrackingArea {
            removeTrackingArea(existing)
        }
        let area = NSTrackingArea(
            rect: bounds,
            options: [.mouseEnteredAndExited, .mouseMoved, .activeInKeyWindow, .inVisibleRect],
            owner: self,
            userInfo: nil
        )
        addTrackingArea(area)
        pointerTrackingArea = area
    }

    private func forwardPointer(_ event: NSEvent, phase: String) {
        guard let scriptHost, bounds.width > 0, bounds.height > 0 else { return }
        let pt = convert(event.locationInWindow, from: nil)
        let scale = Double(metalLayer.contentsScale)
        let x = Double(pt.x) * scale
        let y = Double(bounds.height - pt.y) * scale
        let pressure = event.pressure > 0 ? Double(event.pressure) : 0.5
        scriptHost.pushPointerSamples([
            DotworkPointerSample(x: x, y: y, pressure: max(0.05, min(1.0, pressure)), phase: phase)
        ])
    }

    override func mouseDown(with event: NSEvent) {
        super.mouseDown(with: event)
        forwardPointer(event, phase: "began")
    }

    override func mouseDragged(with event: NSEvent) {
        super.mouseDragged(with: event)
        forwardPointer(event, phase: "moved")
    }

    override func mouseUp(with event: NSEvent) {
        super.mouseUp(with: event)
        forwardPointer(event, phase: "ended")
    }

    func apply(config: DotworkViewConfig) {
        latestConfig = config
        if let cue = config.cueTrigger, cue.nonce != lastCueNonce {
            lastCueNonce = cue.nonce
            pendingCueId = cue.id
        }
        playing = config.playing
        if playing && window != nil && renderer != nil {
            ensureTimer()
        } else if !playing {
            stopTimer()
            drawStaticFrame()
        }
    }

    private func stopTimer() {
        timer?.invalidate()
        timer = nil
    }

    private func ensureTimer() {
        guard timer == nil else { return }
        timer = Timer.scheduledTimer(withTimeInterval: 1.0 / 60.0, repeats: true) { [weak self] t in
            guard let self else {
                t.invalidate()
                return
            }
            Task { @MainActor [weak self] in
                self?.drawOneFrame()
            }
        }
    }

    private func drawStaticFrame() {
        guard let renderer, let scriptHost, bounds.width > 0, bounds.height > 0 else { return }
        let w = Double(metalLayer.drawableSize.width)
        let h = Double(metalLayer.drawableSize.height)
        let docJSON = latestConfig.map { encodePortableGpuDocJSON(spec: spec, config: $0, pendingCue: pendingCueId) } ?? "{}"
        pendingCueId = nil
        guard let ready = scriptHost.stepSync(docJSON: docJSON, width: w, height: h, dpr: Double(metalLayer.contentsScale)),
              let drawable = metalLayer.nextDrawable(),
              let cmd = renderer.commandQueue.makeCommandBuffer() else { return }
        var frameU: [Float] = [Float(w), Float(h), Float(ready.time), Float(scriptHost.fixedStepSecs)]
        let frameData = Data(bytes: &frameU, count: frameU.count * MemoryLayout<Float>.stride)
        let paramsData = ready.uniforms.withUnsafeBytes { Data($0) }
        if (try? renderer.encodeFrame(
            into: cmd,
            target: drawable.texture,
            frameUniforms: frameData,
            paramsUniforms: paramsData,
            instanceBytes: ready.instanceBytes,
            instanceCount: ready.instanceCount
        )) != nil {
            cmd.present(drawable)
            cmd.commit()
        }
    }

    private func drawOneFrame() {
        guard playing, let renderer, let scriptHost, bounds.width > 0, bounds.height > 0 else { return }
        let w = Double(metalLayer.drawableSize.width)
        let h = Double(metalLayer.drawableSize.height)
        let docJSON = latestConfig.map { encodePortableGpuDocJSON(spec: spec, config: $0, pendingCue: pendingCueId) } ?? "{}"
        pendingCueId = nil
        scriptHost.scheduleStepAsync(docJSON: docJSON, width: w, height: h, dpr: Double(metalLayer.contentsScale))
        guard let ready = scriptHost.latestReadyFrame(),
              let drawable = metalLayer.nextDrawable(),
              let cmd = renderer.commandQueue.makeCommandBuffer() else { return }
        var frameU: [Float] = [Float(w), Float(h), Float(ready.time), Float(scriptHost.fixedStepSecs)]
        let frameData = Data(bytes: &frameU, count: frameU.count * MemoryLayout<Float>.stride)
        let paramsData = ready.uniforms.withUnsafeBytes { Data($0) }
        if (try? renderer.encodeFrame(
            into: cmd,
            target: drawable.texture,
            frameUniforms: frameData,
            paramsUniforms: paramsData,
            instanceBytes: ready.instanceBytes,
            instanceCount: ready.instanceCount
        )) != nil {
            cmd.present(drawable)
            cmd.commit()
        }
    }
}
#endif

// MARK: - Pure-Metal Brushwork View (Naga-compiled WGSL -> MSL, zero WebKit)

#if os(iOS)
private struct DotworkBrushworkMetalRepresentable: UIViewRepresentable {
    let spec: DotworkPortableGpuBundleSpec
    let bookData: Data
    let config: DotworkViewConfig

    func makeUIView(context: Context) -> DotworkBrushworkMetalUIView {
        let view = DotworkBrushworkMetalUIView(spec: spec, bookData: bookData)
        view.apply(config: config)
        return view
    }

    func updateUIView(_ uiView: DotworkBrushworkMetalUIView, context: Context) {
        uiView.apply(config: config)
    }
}

@MainActor
private final class DotworkBrushworkMetalUIView: UIView {
    override class var layerClass: AnyClass { CAMetalLayer.self }
    private var metalLayer: CAMetalLayer { layer as! CAMetalLayer }
    private var renderer: DotworkPortableGpuRenderer?
    private var engine: DotworkBrushworkMetalEngine?
    private var displayLink: CADisplayLink?
    private var latestConfig: DotworkViewConfig?
    private var playing = true
    private var simTime: Double = 0
    private var lastTimestamp: CFTimeInterval = 0

    init(spec: DotworkPortableGpuBundleSpec, bookData: Data) {
        super.init(frame: .zero)
        metalLayer.pixelFormat = .bgra8Unorm
        metalLayer.framebufferOnly = true
        backgroundColor = .clear
        do {
            let r = try DotworkPortableGpuRenderer(passes: spec.passes)
            let eng = try DotworkBrushworkMetalEngine(bookData: bookData, maxInstances: spec.maxInstances)
            metalLayer.device = r.device
            renderer = r
            engine = eng
        } catch {
            renderer = nil
            engine = nil
        }
    }

    required init?(coder: NSCoder) { fatalError("init(coder:) not supported") }

    override func willMove(toWindow newWindow: UIWindow?) {
        super.willMove(toWindow: newWindow)
        if newWindow == nil {
            displayLink?.invalidate()
            displayLink = nil
        } else if renderer != nil {
            ensureDisplayLink()
            displayLink?.isPaused = !playing
        }
    }

    override func layoutSubviews() {
        super.layoutSubviews()
        let scale = min(window?.screen.scale ?? UIScreen.main.scale, 2.0)
        metalLayer.contentsScale = scale
        metalLayer.drawableSize = CGSize(width: max(1, bounds.width * scale), height: max(1, bounds.height * scale))
    }

    func apply(config: DotworkViewConfig) {
        latestConfig = config
        playing = config.playing
        ensureDisplayLink()
        displayLink?.isPaused = !playing
        if !playing { drawOneFrame(dt: 0) }
    }

    private func forwardTouch(_ touches: Set<UITouch>, active: Bool, down: Bool) {
        guard let engine, bounds.width > 0, bounds.height > 0 else { return }
        if let pt = touches.first?.location(in: self) {
            let nx = Double(pt.x / bounds.width)
            let ny = Double(pt.y / bounds.height)
            engine.setPointer(x: nx, y: ny, active: active, down: down)
        } else {
            engine.setPointer(x: 0.5, y: 0.5, active: active, down: down)
        }
    }

    override func touchesBegan(_ touches: Set<UITouch>, with event: UIEvent?) {
        super.touchesBegan(touches, with: event)
        forwardTouch(touches, active: true, down: true)
    }

    override func touchesMoved(_ touches: Set<UITouch>, with event: UIEvent?) {
        super.touchesMoved(touches, with: event)
        forwardTouch(touches, active: true, down: true)
    }

    override func touchesEnded(_ touches: Set<UITouch>, with event: UIEvent?) {
        super.touchesEnded(touches, with: event)
        forwardTouch(touches, active: false, down: false)
    }

    override func touchesCancelled(_ touches: Set<UITouch>, with event: UIEvent?) {
        super.touchesCancelled(touches, with: event)
        forwardTouch(touches, active: false, down: false)
    }

    private final class WeakTarget: NSObject {
        private let onTick: @MainActor (CADisplayLink) -> Bool
        init(onTick: @escaping @MainActor (CADisplayLink) -> Bool) { self.onTick = onTick }
        @MainActor @objc func handleTick(_ link: CADisplayLink) {
            if !onTick(link) { link.invalidate() }
        }
    }

    private func ensureDisplayLink() {
        guard displayLink == nil else { return }
        let proxy = WeakTarget { [weak self] link in
            guard let self else { return false }
            let now = link.timestamp
            let dt = self.lastTimestamp > 0 ? min(0.05, max(0.001, now - self.lastTimestamp)) : (1.0 / 60.0)
            self.lastTimestamp = now
            self.drawOneFrame(dt: dt)
            return true
        }
        let link = CADisplayLink(target: proxy, selector: #selector(WeakTarget.handleTick(_:)))
        link.add(to: .main, forMode: .common)
        displayLink = link
    }

    private func drawOneFrame(dt: Double) {
        guard let renderer, let engine, bounds.width > 0, bounds.height > 0 else { return }
        simTime += dt
        let w = Double(metalLayer.drawableSize.width)
        let h = Double(metalLayer.drawableSize.height)
        let cfg = latestConfig
        guard let drawable = metalLayer.nextDrawable(),
              let cmd = renderer.commandQueue.makeCommandBuffer() else { return }
        var frameU: (Float, Float, Float, Float) = (Float(w), Float(h), Float(simTime), Float(dt))
        let encoded = withUnsafeBytes(of: &frameU) { frameRaw in
            engine.withSteppedFrame(
                time: simTime,
                dt: dt,
                width: w,
                height: h,
                sceneId: cfg?.sceneId,
                storyboard: cfg?.drivers["storyboard"] ?? cfg?.drivers["scroll"],
                calm: cfg?.calm ?? false
            ) { instRaw, instCount, paramsRaw, _, _ in
                (try? renderer.encodeFrame(
                    into: cmd,
                    target: drawable.texture,
                    frameUniforms: frameRaw,
                    paramsUniforms: paramsRaw,
                    instanceBytes: instRaw,
                    instanceCount: instCount
                )) != nil
            }
        }
        if encoded {
            cmd.present(drawable)
            cmd.commit()
        }
    }
}
#elseif os(macOS)
private struct DotworkBrushworkMetalRepresentable: NSViewRepresentable {
    let spec: DotworkPortableGpuBundleSpec
    let bookData: Data
    let config: DotworkViewConfig

    func makeNSView(context: Context) -> DotworkBrushworkMetalNSView {
        let view = DotworkBrushworkMetalNSView(spec: spec, bookData: bookData)
        view.apply(config: config)
        return view
    }

    func updateNSView(_ nsView: DotworkBrushworkMetalNSView, context: Context) {
        nsView.apply(config: config)
    }
}

@MainActor
private final class DotworkBrushworkMetalNSView: NSView {
    private let metalLayer = CAMetalLayer()
    private var renderer: DotworkPortableGpuRenderer?
    private var engine: DotworkBrushworkMetalEngine?
    private var timer: Timer?
    private var latestConfig: DotworkViewConfig?
    private var playing = true
    private var simTime: Double = 0
    private var pointerTrackingArea: NSTrackingArea?
    private var isMouseDown = false

    init(spec: DotworkPortableGpuBundleSpec, bookData: Data) {
        super.init(frame: .zero)
        wantsLayer = true
        metalLayer.pixelFormat = .bgra8Unorm
        metalLayer.framebufferOnly = true
        layer = metalLayer
        do {
            let r = try DotworkPortableGpuRenderer(passes: spec.passes)
            let eng = try DotworkBrushworkMetalEngine(bookData: bookData, maxInstances: spec.maxInstances)
            metalLayer.device = r.device
            renderer = r
            engine = eng
        } catch {
            renderer = nil
            engine = nil
        }
    }

    required init?(coder: NSCoder) { fatalError("init(coder:) not supported") }

    override func viewWillMove(toWindow newWindow: NSWindow?) {
        super.viewWillMove(toWindow: newWindow)
        if newWindow == nil {
            stopTimer()
        } else if renderer != nil && playing {
            ensureTimer()
        }
    }

    override func layout() {
        super.layout()
        let scale = min(window?.backingScaleFactor ?? 2.0, 2.0)
        metalLayer.contentsScale = scale
        metalLayer.drawableSize = CGSize(width: max(1, bounds.width * scale), height: max(1, bounds.height * scale))
        drawOneFrame(dt: 0)
    }

    override func updateTrackingAreas() {
        super.updateTrackingAreas()
        if let existing = pointerTrackingArea {
            removeTrackingArea(existing)
        }
        let area = NSTrackingArea(
            rect: bounds,
            options: [.mouseEnteredAndExited, .mouseMoved, .activeInKeyWindow, .inVisibleRect],
            owner: self,
            userInfo: nil
        )
        addTrackingArea(area)
        pointerTrackingArea = area
    }

    private func forwardPointer(_ event: NSEvent, active: Bool, down: Bool) {
        guard let engine, bounds.width > 0, bounds.height > 0 else { return }
        let pt = convert(event.locationInWindow, from: nil)
        let nx = Double(pt.x / bounds.width)
        let ny = Double(1.0 - pt.y / bounds.height)
        engine.setPointer(x: nx, y: ny, active: active, down: down)
    }

    override func mouseEntered(with event: NSEvent) {
        super.mouseEntered(with: event)
        forwardPointer(event, active: true, down: isMouseDown)
    }

    override func mouseMoved(with event: NSEvent) {
        super.mouseMoved(with: event)
        forwardPointer(event, active: true, down: isMouseDown)
    }

    override func mouseDown(with event: NSEvent) {
        super.mouseDown(with: event)
        isMouseDown = true
        forwardPointer(event, active: true, down: true)
    }

    override func mouseDragged(with event: NSEvent) {
        super.mouseDragged(with: event)
        isMouseDown = true
        forwardPointer(event, active: true, down: true)
    }

    override func mouseUp(with event: NSEvent) {
        super.mouseUp(with: event)
        isMouseDown = false
        forwardPointer(event, active: true, down: false)
    }

    override func mouseExited(with event: NSEvent) {
        super.mouseExited(with: event)
        isMouseDown = false
        forwardPointer(event, active: false, down: false)
    }

    func apply(config: DotworkViewConfig) {
        latestConfig = config
        playing = config.playing
        if playing && window != nil && renderer != nil {
            ensureTimer()
        } else if !playing {
            stopTimer()
            drawOneFrame(dt: 0)
        }
    }

    private func stopTimer() {
        timer?.invalidate()
        timer = nil
    }

    private func ensureTimer() {
        guard timer == nil else { return }
        timer = Timer.scheduledTimer(withTimeInterval: 1.0 / 60.0, repeats: true) { [weak self] t in
            guard let self else {
                t.invalidate()
                return
            }
            Task { @MainActor [weak self] in
                self?.drawOneFrame(dt: 1.0 / 60.0)
            }
        }
    }

    private func drawOneFrame(dt: Double) {
        guard let renderer, let engine, bounds.width > 0, bounds.height > 0 else { return }
        simTime += dt
        let w = Double(metalLayer.drawableSize.width)
        let h = Double(metalLayer.drawableSize.height)
        let cfg = latestConfig
        guard let drawable = metalLayer.nextDrawable(),
              let cmd = renderer.commandQueue.makeCommandBuffer() else { return }
        var frameU: (Float, Float, Float, Float) = (Float(w), Float(h), Float(simTime), Float(dt))
        let encoded = withUnsafeBytes(of: &frameU) { frameRaw in
            engine.withSteppedFrame(
                time: simTime,
                dt: dt,
                width: w,
                height: h,
                sceneId: cfg?.sceneId,
                storyboard: cfg?.drivers["storyboard"] ?? cfg?.drivers["scroll"],
                calm: cfg?.calm ?? false
            ) { instRaw, instCount, paramsRaw, _, _ in
                (try? renderer.encodeFrame(
                    into: cmd,
                    target: drawable.texture,
                    frameUniforms: frameRaw,
                    paramsUniforms: paramsRaw,
                    instanceBytes: instRaw,
                    instanceCount: instCount
                )) != nil
            }
        }
        if encoded {
            cmd.present(drawable)
            cmd.commit()
        }
    }
}
#endif

private struct DotworkPosterFallbackView: View {
    let posterData: Data?

    var body: some View {
        if let data = posterData {
            #if os(iOS)
            if let uiImage = UIImage(data: data) {
                Image(uiImage: uiImage)
                    .resizable()
                    .scaledToFill()
                    .clipped()
            } else {
                Color.clear
            }
            #elseif os(macOS)
            if let nsImage = NSImage(data: data) {
                Image(nsImage: nsImage)
                    .resizable()
                    .scaledToFill()
                    .clipped()
            } else {
                Color.clear
            }
            #endif
        } else {
            Color.clear
        }
    }
}

// MARK: - Platform Metal Host View

#if os(iOS)
private struct DotworkMetalRepresentable: UIViewRepresentable {
    let config: DotworkViewConfig

    func makeUIView(context: Context) -> DotworkHostUIView {
        let view = DotworkHostUIView()
        view.apply(config: config)
        return view
    }

    func updateUIView(_ uiView: DotworkHostUIView, context: Context) {
        uiView.apply(config: config)
    }
}

@MainActor
private final class DotworkHostUIView: UIView {
    override class var layerClass: AnyClass { CAMetalLayer.self }
    private var metalLayer: CAMetalLayer { layer as! CAMetalLayer }

    private var posterView: UIImageView?
    private var loadedSource: DotworkView.Source?
    private var latestConfig: DotworkViewConfig?
    private var loadTask: Task<Void, Never>?
    private var renderer: DotworkMetalRenderer?
    private var displayLink: CADisplayLink?
    private var lastTimestamp: CFTimeInterval?
    private var lastParams: [String: DotworkValue] = [:]
    private var lastRoles: [String: String] = [:]
    private var lastDrivers: [String: Double] = [:]
    private var lastSceneId: String?
    private var lastCueNonce: Int = -1
    private var stopAtPass: String?
    private var onCue: (@MainActor (DotworkEvent) -> Void)?
    private var isBackgrounded = false
    private var lastCommandBuffer: MTLCommandBuffer?
    private var explicitCalm: Bool?

    override init(frame: CGRect) {
        super.init(frame: frame)
        metalLayer.pixelFormat = .bgra8Unorm
        metalLayer.framebufferOnly = true
        backgroundColor = .clear
        observeLifecycle()
    }

    required init?(coder: NSCoder) { fatalError("init(coder:) not supported") }

    deinit {
        NotificationCenter.default.removeObserver(self)
    }

    override func willMove(toWindow newWindow: UIWindow?) {
        super.willMove(toWindow: newWindow)
        if newWindow == nil {
            loadTask?.cancel()
            loadTask = nil
            displayLink?.invalidate()
            displayLink = nil
            lastTimestamp = nil
            renderer?.session.setPlaying(false)
            lastCommandBuffer?.waitUntilCompleted()
            lastCommandBuffer = nil
        } else if renderer != nil {
            ensureDisplayLink()
        }
    }

    private func observeLifecycle() {
        let nc = NotificationCenter.default
        nc.addObserver(self, selector: #selector(willResignActive), name: UIApplication.willResignActiveNotification, object: nil)
        nc.addObserver(self, selector: #selector(didBecomeActive), name: UIApplication.didBecomeActiveNotification, object: nil)
        nc.addObserver(self, selector: #selector(powerOrMotionChanged), name: UIAccessibility.reduceMotionStatusDidChangeNotification, object: nil)
        nc.addObserver(self, selector: #selector(powerOrMotionChanged), name: .NSProcessInfoPowerStateDidChange, object: nil)
    }

    @objc private func willResignActive() {
        isBackgrounded = true
        displayLink?.isPaused = true
        renderer?.session.setPlaying(false)
        lastCommandBuffer?.waitUntilCompleted()
        lastCommandBuffer = nil
    }

    @objc private func didBecomeActive() {
        isBackgrounded = false
        lastTimestamp = nil
        let shouldPlay = latestConfig?.playing ?? true
        renderer?.session.setPlaying(shouldPlay)
        ensureDisplayLink()
        displayLink?.isPaused = !shouldPlay
        drawOneFrame(dt: 0)
    }

    @objc private func powerOrMotionChanged() {
        applyEffectiveCalm()
    }

    private func applyEffectiveCalm() {
        let autoCalm = UIAccessibility.isReduceMotionEnabled || ProcessInfo.processInfo.isLowPowerModeEnabled
        renderer?.session.setCalm(explicitCalm ?? autoCalm)
    }

    override func layoutSubviews() {
        super.layoutSubviews()
        posterView?.frame = bounds
        updateDrawableSize()
        drawOneFrame(dt: 0)
    }

    private func updateDrawableSize() {
        let scale = min(window?.screen.scale ?? UIScreen.main.scale, 2.0)
        metalLayer.contentsScale = scale
        let w = max(1, Int(bounds.width * scale))
        let h = max(1, Int(bounds.height * scale))
        if Int(metalLayer.drawableSize.width) != w || Int(metalLayer.drawableSize.height) != h {
            metalLayer.drawableSize = CGSize(width: w, height: h)
        }
        renderer?.session.setSurface(
            widthPoints: Double(max(bounds.width, 1)),
            heightPoints: Double(max(bounds.height, 1)),
            scale: Double(scale)
        )
    }

    func apply(config: DotworkViewConfig) {
        self.latestConfig = config
        self.stopAtPass = config.stopAtPass
        self.onCue = config.onCue
        self.explicitCalm = config.calm

        if loadedSource != config.source {
            loadedSource = config.source
            loadSourceAsync(config)
        }
        applyControlsIfReady(config)
    }

    private func applyControlsIfReady(_ config: DotworkViewConfig) {
        guard let session = renderer?.session else { return }

        applyEffectiveCalm()
        session.setPlaying(config.playing && !isBackgrounded)

        for (k, v) in config.params where lastParams[k] != v {
            try? session.setParam(k, value: v)
        }
        lastParams = config.params

        for (r, hex) in config.roles where lastRoles[r] != hex {
            try? session.setRole(r, hex: hex)
        }
        lastRoles = config.roles

        for (d, v) in config.drivers where lastDrivers[d] != v {
            try? session.setDriver(d, value: v)
        }
        lastDrivers = config.drivers

        if let s = config.sceneId, s != lastSceneId {
            try? session.goToScene(s, transition: config.sceneTransition)
            lastSceneId = s
        }

        if let cue = config.cueTrigger, cue.nonce != lastCueNonce {
            try? session.fireCue(cue.id)
            lastCueNonce = cue.nonce
        }

        ensureDisplayLink()
        drawOneFrame(dt: 0)
    }

    private func loadSourceAsync(_ config: DotworkViewConfig) {
        loadTask?.cancel()
        renderer = nil
        let source = config.source
        let allowOutsideSweet = config.allowOutsideSweet

        loadTask = Task.detached(priority: .userInitiated) { [weak self] in
            do {
                let bundle: DotworkBundle
                switch source {
                case .named(let name, let resBundle):
                    bundle = try DotworkBundle.named(name, in: resBundle)
                case .url(let url):
                    bundle = try DotworkBundle(url: url)
                case .data(let data):
                    bundle = try DotworkBundle(data: data)
                }

                if let posterBytes = bundle.posterData {
                    await MainActor.run { [weak self] in
                        guard let self, self.loadedSource == source, let img = UIImage(data: posterBytes) else { return }
                        let iv = self.posterView ?? UIImageView(frame: self.bounds)
                        iv.image = img
                        iv.contentMode = .scaleAspectFill
                        iv.clipsToBounds = true
                        iv.alpha = 1
                        if iv.superview == nil { self.addSubview(iv) }
                        self.posterView = iv
                    }
                }

                guard !Task.isCancelled else { return }
                let session = try DotworkSession(
                    bundle: bundle,
                    options: DotworkOptions(allowOutsideSweet: allowOutsideSweet)
                )
                let device = MTLCreateSystemDefaultDevice()
                let builtRenderer = try DotworkMetalRenderer(device: device, session: session)
                guard !Task.isCancelled else { return }

                await MainActor.run { [weak self] in
                    guard let self, self.loadedSource == source else { return }
                    self.metalLayer.device = builtRenderer.device
                    self.renderer = builtRenderer
                    self.lastParams = [:]
                    self.lastRoles = [:]
                    self.lastDrivers = [:]
                    self.lastSceneId = nil
                    self.updateDrawableSize()
                    if let current = self.latestConfig {
                        self.applyControlsIfReady(current)
                    }
                }
            } catch {
                await MainActor.run { [weak self] in
                    guard let self, self.loadedSource == source else { return }
                    self.renderer = nil
                }
            }
        }
    }

    private final class WeakDisplayLinkTarget: NSObject {
        private let onTick: @MainActor (CADisplayLink) -> Bool

        init(onTick: @escaping @MainActor (CADisplayLink) -> Bool) {
            self.onTick = onTick
        }

        @MainActor @objc func handleTick(_ link: CADisplayLink) {
            if !onTick(link) {
                link.invalidate()
            }
        }
    }

    private func ensureDisplayLink() {
        if displayLink == nil {
            let proxy = WeakDisplayLinkTarget { [weak self] link in
                guard let self else { return false }
                self.tick(link)
                return true
            }
            let link = CADisplayLink(target: proxy, selector: #selector(WeakDisplayLinkTarget.handleTick(_:)))
            link.add(to: .main, forMode: .common)
            displayLink = link
        }
        displayLink?.isPaused = isBackgrounded
    }

    @objc private func tick(_ link: CADisplayLink) {
        let now = link.timestamp
        let dt = lastTimestamp.map { min(max(now - $0, 0), 0.25) } ?? 0
        lastTimestamp = now
        drawOneFrame(dt: dt)
    }

    private func drawOneFrame(dt: Double) {
        guard !isBackgrounded, let renderer, bounds.width > 0, bounds.height > 0 else { return }
        if dt > 0 {
            renderer.session.advance(dt: dt)
        }
        guard let drawable = metalLayer.nextDrawable(),
              let cmd = renderer.commandQueue.makeCommandBuffer() else {
            return
        }
        do {
            let hz = try renderer.encodeFrame(into: cmd, target: drawable.texture, stopAtPass: stopAtPass)
            cmd.present(drawable)
            cmd.commit()
            lastCommandBuffer = cmd

            if let pv = posterView, pv.alpha > 0 {
                pv.alpha = 0
                pv.removeFromSuperview()
                posterView = nil
            }
            if hz == 0 {
                displayLink?.isPaused = true
            } else {
                displayLink?.isPaused = false
                if #available(iOS 15.0, *) {
                    let rate = Float(hz)
                    displayLink?.preferredFrameRateRange = CAFrameRateRange(minimum: min(60, rate), maximum: rate, preferred: rate)
                }
            }
            if let onCue, let events = try? renderer.session.takeEvents(), !events.isEmpty {
                for ev in events where ev.type == "cue" {
                    onCue(ev)
                }
            }
        } catch {
            displayLink?.isPaused = true
        }
    }
}

#elseif os(macOS)
private struct DotworkMetalRepresentable: NSViewRepresentable {
    let config: DotworkViewConfig

    func makeNSView(context: Context) -> DotworkHostNSView {
        let view = DotworkHostNSView()
        view.apply(config: config)
        return view
    }

    func updateNSView(_ nsView: DotworkHostNSView, context: Context) {
        nsView.apply(config: config)
    }
}

@MainActor
private final class DotworkHostNSView: NSView {
    private let metalLayer = CAMetalLayer()
    private var loadedSource: DotworkView.Source?
    private var latestConfig: DotworkViewConfig?
    private var loadTask: Task<Void, Never>?
    private var renderer: DotworkMetalRenderer?
    private var timer: Timer?
    private var lastTick: TimeInterval?
    private var lastParams: [String: DotworkValue] = [:]
    private var lastRoles: [String: String] = [:]
    private var lastDrivers: [String: Double] = [:]
    private var lastSceneId: String?
    private var lastCueNonce: Int = -1
    private var stopAtPass: String?
    private var onCue: (@MainActor (DotworkEvent) -> Void)?

    override init(frame frameRect: NSRect) {
        super.init(frame: frameRect)
        wantsLayer = true
        metalLayer.pixelFormat = .bgra8Unorm
        metalLayer.framebufferOnly = true
        layer = metalLayer
    }

    required init?(coder: NSCoder) { fatalError("init(coder:) not supported") }

    override func viewWillMove(toWindow newWindow: NSWindow?) {
        super.viewWillMove(toWindow: newWindow)
        if newWindow == nil {
            loadTask?.cancel()
            loadTask = nil
            timer?.invalidate()
            timer = nil
        }
    }

    override func layout() {
        super.layout()
        updateDrawableSize()
        drawOneFrame(dt: 0)
    }

    private func updateDrawableSize() {
        let scale = min(window?.backingScaleFactor ?? 2.0, 2.0)
        metalLayer.contentsScale = scale
        let w = max(1, Int(bounds.width * scale))
        let h = max(1, Int(bounds.height * scale))
        metalLayer.drawableSize = CGSize(width: w, height: h)
        renderer?.session.setSurface(
            widthPoints: Double(max(bounds.width, 1)),
            heightPoints: Double(max(bounds.height, 1)),
            scale: Double(scale)
        )
    }

    func apply(config: DotworkViewConfig) {
        self.latestConfig = config
        self.stopAtPass = config.stopAtPass
        self.onCue = config.onCue

        if loadedSource != config.source {
            loadedSource = config.source
            loadSourceAsync(config)
        }
        applyControlsIfReady(config)
    }

    private func applyControlsIfReady(_ config: DotworkViewConfig) {
        guard let session = renderer?.session else { return }

        let autoCalm = NSWorkspace.shared.accessibilityDisplayShouldReduceMotion
        session.setCalm(config.calm ?? autoCalm)
        session.setPlaying(config.playing)

        for (k, v) in config.params where lastParams[k] != v {
            try? session.setParam(k, value: v)
        }
        lastParams = config.params

        for (r, hex) in config.roles where lastRoles[r] != hex {
            try? session.setRole(r, hex: hex)
        }
        lastRoles = config.roles

        for (d, v) in config.drivers where lastDrivers[d] != v {
            try? session.setDriver(d, value: v)
        }
        lastDrivers = config.drivers

        if let s = config.sceneId, s != lastSceneId {
            try? session.goToScene(s, transition: config.sceneTransition)
            lastSceneId = s
        }
        if let cue = config.cueTrigger, cue.nonce != lastCueNonce {
            try? session.fireCue(cue.id)
            lastCueNonce = cue.nonce
        }

        ensureTimer()
        drawOneFrame(dt: 0)
    }

    private func loadSourceAsync(_ config: DotworkViewConfig) {
        loadTask?.cancel()
        renderer = nil
        let source = config.source
        let allowOutsideSweet = config.allowOutsideSweet

        loadTask = Task.detached(priority: .userInitiated) { [weak self] in
            do {
                let bundle: DotworkBundle
                switch source {
                case .named(let name, let resBundle):
                    bundle = try DotworkBundle.named(name, in: resBundle)
                case .url(let url):
                    bundle = try DotworkBundle(url: url)
                case .data(let data):
                    bundle = try DotworkBundle(data: data)
                }
                guard !Task.isCancelled else { return }
                let session = try DotworkSession(
                    bundle: bundle,
                    options: DotworkOptions(allowOutsideSweet: allowOutsideSweet)
                )
                let device = MTLCreateSystemDefaultDevice()
                let builtRenderer = try DotworkMetalRenderer(device: device, session: session)
                guard !Task.isCancelled else { return }

                await MainActor.run { [weak self] in
                    guard let self, self.loadedSource == source else { return }
                    self.metalLayer.device = builtRenderer.device
                    self.renderer = builtRenderer
                    self.lastParams = [:]
                    self.lastRoles = [:]
                    self.lastDrivers = [:]
                    self.lastSceneId = nil
                    self.updateDrawableSize()
                    if let current = self.latestConfig {
                        self.applyControlsIfReady(current)
                    }
                }
            } catch {
                await MainActor.run { [weak self] in
                    guard let self, self.loadedSource == source else { return }
                    self.renderer = nil
                }
            }
        }
    }

    private func ensureTimer() {
        guard timer == nil else { return }
        timer = Timer.scheduledTimer(withTimeInterval: 1.0 / 60.0, repeats: true) { [weak self] t in
            guard let self else {
                t.invalidate()
                return
            }
            Task { @MainActor [weak self] in
                guard let self else { return }
                let now = CACurrentMediaTime()
                let dt = self.lastTick.map { min(max(now - $0, 0), 0.25) } ?? (1.0 / 60.0)
                self.lastTick = now
                self.drawOneFrame(dt: dt)
            }
        }
    }

    private func drawOneFrame(dt: Double) {
        guard let renderer, bounds.width > 0, bounds.height > 0 else { return }
        if dt > 0 { renderer.session.advance(dt: dt) }
        guard let drawable = metalLayer.nextDrawable(),
              let cmd = renderer.commandQueue.makeCommandBuffer() else {
            return
        }
        if let hz = try? renderer.encodeFrame(into: cmd, target: drawable.texture, stopAtPass: stopAtPass) {
            cmd.present(drawable)
            cmd.commit()
            if hz == 0 {
                timer?.invalidate()
                timer = nil
                lastTick = nil
            }
            if let onCue, let events = try? renderer.session.takeEvents(), !events.isEmpty {
                for ev in events where ev.type == "cue" {
                    onCue(ev)
                }
            }
        }
    }
}
#endif
