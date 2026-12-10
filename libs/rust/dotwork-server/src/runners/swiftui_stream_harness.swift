import AppKit
import CoreVideo
import Foundation
import Network
import SwiftUI

// MARK: - Dotwork Stream Host Hook (timers + hot-reload state preservation)
// Paired with `SurfaceStreamCore.swift` (`SurfaceWire`, `SurfaceH264Encoder`, `SurfaceWebSocketHub`)
// from `fourthplaces/shared`.
public enum DotworkStreamHost {
    public static var onDirty: (() -> Void)?
    public static var onSaveState: (([String: String]) -> Void)?
    public static var onRestoreState: (([String: String]) -> Void)?
    public static var savedState: [String: String] = [:]

    public static func markDirty(duration: Double = 0.45) {
        onDirty?()
    }

    public static func saveState(_ state: [String: String]) {
        savedState = state
        onSaveState?(state)
    }
}

// MARK: - Per-Instance Bounds Collector (deterministic hierarchical instance_path provenance!)
private struct _DWRectItem: Equatable {
    let key: String
    let sourceId: String
    let rect: CGRect
}

private struct _DWBoundsKey: PreferenceKey {
    static var defaultValue: [_DWRectItem] = []
    static func reduce(value: inout [_DWRectItem], nextValue: () -> [_DWRectItem]) {
        value.append(contentsOf: nextValue())
    }
}

private struct _DWInstancePathKey: EnvironmentKey {
    static let defaultValue: [String] = []
}

extension EnvironmentValues {
    fileprivate var dwInstancePath: [String] {
        get { self[_DWInstancePathKey.self] }
        set { self[_DWInstancePathKey.self] = newValue }
    }
}

private struct _DWTrackRectMod: ViewModifier {
    @Environment(\.dwInstancePath) private var path
    let id: String
    func body(content: Content) -> some View {
        let fullKey = path.isEmpty ? id : (path + [id]).joined(separator: "/")
        content.background(
            GeometryReader { geo in
                Color.clear.preference(
                    key: _DWBoundsKey.self,
                    value: [_DWRectItem(key: fullKey, sourceId: id, rect: geo.frame(in: .named("_dw_root")))]
                )
            }
        )
    }
}

private struct _DWTrackInstanceMod: ViewModifier {
    @Environment(\.dwInstancePath) private var path
    let id: String
    func body(content: Content) -> some View {
        let nextPath = path + [id]
        let fullKey = nextPath.joined(separator: "/")
        content
            .environment(\.dwInstancePath, nextPath)
            .background(
                GeometryReader { geo in
                    Color.clear.preference(
                        key: _DWBoundsKey.self,
                        value: [_DWRectItem(key: fullKey, sourceId: id, rect: geo.frame(in: .named("_dw_root")))]
                    )
                }
            )
    }
}

extension View {
    func dwTrackRect(_ id: String) -> some View {
        modifier(_DWTrackRectMod(id: id))
    }

    func dwTrackInstance(_ id: String) -> some View {
        modifier(_DWTrackInstanceMod(id: id))
    }
}

private struct _DWLinearProgressStyle: ProgressViewStyle {
    func makeBody(configuration: Configuration) -> some View {
        let fraction = min(max(configuration.fractionCompleted ?? 0, 0), 1)
        GeometryReader { geo in
            ZStack(alignment: .leading) {
                Capsule().fill(Color.white.opacity(0.14))
                Capsule()
                    .fill(
                        LinearGradient(
                            colors: [
                                Color(red: 0.32, green: 1.0, blue: 0.85),
                                Color(red: 0.65, green: 0.55, blue: 0.98)
                            ],
                            startPoint: .leading,
                            endPoint: .trailing
                        )
                    )
                    .frame(width: max(4, geo.size.width * fraction))
            }
        }
        .frame(height: 6)
    }
}

#if !canImport(DotworkPlayer)
// Lightweight Studio live-stream preview bridge for `DotworkView` when `swiftui_stream_harness`
// compiles standalone without linking the native `DotworkPlayer` XCFramework. Real Xcode / iOS
// Simulator builds link `DotworkPlayer` directly for pure-Metal rendering.
public struct DotworkView: View {
    public let bundleName: String
    private var roleColors: [String: Color] = [:]
    private var params: [String: Double] = [:]
    private var isCalm: Bool = false

    public enum BundleSource: Sendable {
        case module(String)
    }

    public init(_ name: String) {
        self.bundleName = name
    }

    public init(bundle: BundleSource, params: [String: Any] = [:]) {
        switch bundle {
        case .module(let name): self.bundleName = name
        }
    }

    public func role(_ name: String, _ hex: String) -> DotworkView {
        var copy = self
        copy.roleColors[name] = Self.parseHex(hex)
        return copy
    }

    public func param(_ name: String, _ value: Double) -> DotworkView {
        var copy = self
        copy.params[name] = value
        return copy
    }

    public func calm(_ enabled: Bool) -> DotworkView {
        var copy = self
        copy.isCalm = enabled
        return copy
    }

    public var body: some View {
        let accent = roleColors["accent"] ?? Color.accentColor
        let ground = roleColors["ground"] ?? Color.black.opacity(0.15)
        ZStack {
            RoundedRectangle(cornerRadius: 14, style: .continuous)
                .fill(
                    LinearGradient(
                        colors: [ground, accent.opacity(isCalm ? 0.35 : 0.65), ground],
                        startPoint: .topLeading,
                        endPoint: .bottomTrailing
                    )
                )
            HStack(spacing: 8) {
                Circle()
                    .fill(accent)
                    .frame(width: 8, height: 8)
                Text("\(bundleName) · Metal")
                    .font(.caption.monospaced())
                    .foregroundStyle(.primary.opacity(0.85))
            }
        }
    }

    private static func parseHex(_ raw: String) -> Color {
        let s = raw.trimmingCharacters(in: CharacterSet(charactersIn: "# "))
        guard s.count == 6, let n = UInt64(s, radix: 16) else { return .accentColor }
        let r = Double((n >> 16) & 0xFF) / 255.0
        let g = Double((n >> 8) & 0xFF) / 255.0
        let b = Double(n & 0xFF) / 255.0
        return Color(red: r, green: g, blue: b)
    }
}
#endif

// --- Generated Paperclip SwiftUI Source ---
/*__DW_GENERATED_SWIFT__*/

/*__DW_COMPANION_SWIFT__*/

// MARK: - Offscreen Key-Capable Window (Zero Desktop Clutter, Zero Focus Steal)
private final class _DWOffscreenWindow: NSWindow {
    override var canBecomeKey: Bool { true }
    override var canBecomeMain: Bool { false }
}

private final class _DWRunnerModel: ObservableObject {
    @Published var componentName: String = "__DW_DEFAULT_COMPONENT__"
    @Published var darkMode: Bool = true
    @Published var logicalWidth: CGFloat = 393
    @Published var logicalHeight: CGFloat = 852
    var rects: [_DWRectItem] = []
    var onRectsChanged: (() -> Void)?
}

private struct _DWRootStageView: View {
    @ObservedObject var model: _DWRunnerModel

    @ViewBuilder
    private var activeScreen: some View {
        switch model.componentName {
/*__DW_SWITCH_CASES__*/        default:
            __DW_DEFAULT_COMPONENT__()
        }
    }

    var body: some View {
        ZStack(alignment: .topLeading) {
            (model.darkMode
                ? Color(red: 0.043, green: 0.055, blue: 0.078)
                : Color(red: 0.96, green: 0.97, blue: 0.985))
            activeScreen
                .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
        }
        .frame(width: model.logicalWidth, height: model.logicalHeight, alignment: .topLeading)
        .clipped()
        .progressViewStyle(_DWLinearProgressStyle())
        .preferredColorScheme(model.darkMode ? .dark : .light)
        /*__DW_VIEWPORT_MOD__*/
        .coordinateSpace(name: "_dw_root")
        .onPreferenceChange(_DWBoundsKey.self) { rects in
            model.rects = rects
            model.onRectsChanged?()
        }
    }
}

private func _dwMakePixelBuffer(width: Int, height: Int) -> CVPixelBuffer {
    var pb: CVPixelBuffer?
    let attrs: [CFString: Any] = [
        kCVPixelBufferCGImageCompatibilityKey: true,
        kCVPixelBufferCGBitmapContextCompatibilityKey: true,
        kCVPixelBufferIOSurfacePropertiesKey: [:] as CFDictionary,
    ]
    let st = CVPixelBufferCreate(kCFAllocatorDefault, width, height, kCVPixelFormatType_32BGRA, attrs as CFDictionary, &pb)
    precondition(st == kCVReturnSuccess && pb != nil)
    return pb!
}

private func _dwCaptureView(_ view: NSView, into pb: CVPixelBuffer, scaleX: CGFloat, scaleY: CGFloat) -> Double {
    let t0 = CFAbsoluteTimeGetCurrent()
    let w = CVPixelBufferGetWidth(pb)
    let h = CVPixelBufferGetHeight(pb)
    CVPixelBufferLockBaseAddress(pb, [])
    defer { CVPixelBufferUnlockBaseAddress(pb, []) }
    guard let base = CVPixelBufferGetBaseAddress(pb) else { return 0 }
    let bpr = CVPixelBufferGetBytesPerRow(pb)
    let cs = CGColorSpaceCreateDeviceRGB()
    let bitmapInfo = CGBitmapInfo.byteOrder32Little.rawValue | CGImageAlphaInfo.premultipliedFirst.rawValue
    guard let ctx = CGContext(data: base, width: w, height: h, bitsPerComponent: 8, bytesPerRow: bpr, space: cs, bitmapInfo: bitmapInfo) else { return 0 }
    ctx.scaleBy(x: scaleX, y: scaleY)
    NSGraphicsContext.saveGraphicsState()
    NSGraphicsContext.current = NSGraphicsContext(cgContext: ctx, flipped: false)
    view.displayIgnoringOpacity(view.bounds, in: NSGraphicsContext.current!)
    NSGraphicsContext.restoreGraphicsState()
    return (CFAbsoluteTimeGetCurrent() - t0) * 1000.0
}

private func _dwChecksum(_ pb: CVPixelBuffer) -> UInt64 {
    CVPixelBufferLockBaseAddress(pb, .readOnly)
    defer { CVPixelBufferUnlockBaseAddress(pb, .readOnly) }
    guard let ptr = CVPixelBufferGetBaseAddress(pb)?.assumingMemoryBound(to: UInt8.self) else { return 0 }
    let len = CVPixelBufferGetBytesPerRow(pb) * CVPixelBufferGetHeight(pb)
    var hash: UInt64 = 14695981039346656037
    var i = 0
    while i < len {
        hash ^= UInt64(ptr[i])
        hash = hash &* 1099511628211
        i += 48
    }
    return hash
}

private final class _DWStreamRunnerServer {
    let model = _DWRunnerModel()
    let components: [String] = [/*__DW_COMPONENT_LIST__*/]
    let hosting: NSHostingView<_DWRootStageView>
    let window: _DWOffscreenWindow
    let hub = SurfaceWebSocketHub(queueLabel: "dw.swiftui.ws.io")
    var readyClients = Set<ObjectIdentifier>()
    var scale: CGFloat = 2.0
    var pixelW: Int
    var pixelH: Int
    var pb: CVPixelBuffer
    var encoder: SurfaceH264Encoder
    var timer: Timer?
    var cachedWindowNumber: Int = 0
    var cachedLogicalHeight: CGFloat = 852

    var startTime = CFAbsoluteTimeGetCurrent()
    var activeUntil: CFAbsoluteTime = 0
    var lastFrameHash: UInt64 = 0
    var stableTicks: Int = 0
    var isIdle: Bool = false
    var forceNextKey: Bool = true
    var trailingPFrames: Int = 0
    var sendImmediatePng: Bool = true
    var pngSeq: UInt32 = 0
    var rectsDirty: Bool = true
    var eventNumber: Int = 1
    var totalCaptures: Int = 0
    var totalCaptureMs: Double = 0
    var activeModifiers: NSEvent.ModifierFlags = []
    var lastStatsPush: CFAbsoluteTime = 0

    init(port: UInt16) throws {
        pixelW = SurfaceWire.clampEven(Int((model.logicalWidth * scale).rounded()))
        pixelH = SurfaceWire.clampEven(Int((model.logicalHeight * scale).rounded()))
        pb = _dwMakePixelBuffer(width: pixelW, height: pixelH)
        encoder = try SurfaceH264Encoder(width: Int32(pixelW), height: Int32(pixelH), fps: 60, bitrate: 8_000_000)

        hosting = NSHostingView(rootView: _DWRootStageView(model: model))
        hosting.frame = NSRect(x: 0, y: 0, width: model.logicalWidth, height: model.logicalHeight)
        hosting.wantsLayer = true

        window = _DWOffscreenWindow(
            contentRect: NSRect(x: -20000, y: -20000, width: model.logicalWidth, height: model.logicalHeight),
            styleMask: [.borderless],
            backing: .buffered,
            defer: false
        )
        window.contentView = hosting
        window.isReleasedWhenClosed = false
        window.orderBack(nil)
        cachedWindowNumber = window.windowNumber
        cachedLogicalHeight = model.logicalHeight

        model.onRectsChanged = { [weak self] in
            self?.rectsDirty = true
        }
        DotworkStreamHost.onDirty = { [weak self] in
            DispatchQueue.main.async {
                self?.wake(duration: 0.5)
            }
        }
        DotworkStreamHost.onSaveState = { [weak self] state in
            DispatchQueue.main.async {
                self?.hub.broadcastText(["type": "clientState", "state": state])
            }
        }
        wireEncoderCallback()
        wireHubCallbacks()
        try hub.start(port: port)
        startLoop()
    }

    private func wireEncoderCallback() {
        encoder.onPacket = { [weak self] pkt in
            self?.hub.broadcastBinary(pkt)
        }
    }

    private func wireHubCallbacks() {
        hub.onClientReady = { [weak self] conn in
            DispatchQueue.main.async {
                guard let self else { return }
                self.readyClients.insert(ObjectIdentifier(conn))
                self.sendHello(to: conn)
                self.sendRects(to: conn)
                self.encoder.resetConfig()
                self.sendImmediatePng = true
                self.wake(duration: 0.45, forceKey: true)
            }
        }
        hub.onClientClosed = { [weak self] id in
            DispatchQueue.main.async {
                self?.readyClients.remove(id)
            }
        }
        hub.onClientMessage = { [weak self] data, conn in
            self?.handleClientJsonFromIoQueue(data, from: conn)
        }
    }

    private func helloPayload() -> [String: Any] {
        var payload: [String: Any] = [
            "type": "hello",
            "target": "swiftui",
            "capabilities": [
                "h264": true,
                "losslessSettle": true,
                "input": true,
                "rects": true,
            ],
            "components": components,
            "component": model.componentName,
            "componentLabels": ["DotworkPreviewRoot": "Interactive App"],
            "width": Int(model.logicalWidth),
            "height": Int(model.logicalHeight),
            "pixelWidth": pixelW,
            "pixelHeight": pixelH,
            "scale": Double(scale),
            "colorScheme": model.darkMode ? "dark" : "light",
        ]
        if model.componentName == "DotworkPreviewRoot",
           let fallback = components.first(where: { $0 != "DotworkPreviewRoot" }) {
            payload["snapshotComponent"] = fallback
        }
        return payload
    }

    private func sendHello(to conn: NWConnection) {
        hub.sendText(helloPayload(), to: conn)
    }

    private func rectsPayload() -> [String: Any] {
        var counts: [String: Int] = [:]
        for item in model.rects {
            counts[item.key, default: 0] += 1
        }
        var seen: [String: Int] = [:]
        var mapped: [String: [String: Any]] = [:]
        for item in model.rects {
            let total = counts[item.key] ?? 1
            let idx = seen[item.key, default: 0]
            seen[item.key] = idx + 1
            let key = total > 1 ? "\(item.key)@\(idx)" : item.key
            mapped[key] = [
                "x": Double(item.rect.origin.x),
                "y": Double(item.rect.origin.y),
                "width": Double(item.rect.size.width),
                "height": Double(item.rect.size.height),
                "sourceId": item.sourceId,
            ]
        }
        return [
            "type": "rects",
            "component": model.componentName,
            "width": Int(model.logicalWidth),
            "height": Int(model.logicalHeight),
            "scale": Double(scale),
            "rects": mapped,
        ]
    }

    private func sendRects(to conn: NWConnection) {
        hub.sendText(rectsPayload(), to: conn)
    }

    private func pushStats() {
        let avgCap = totalCaptures > 0 ? totalCaptureMs / Double(totalCaptures) : 0
        let avgEnc = encoder.totalEncoded > 0 ? encoder.totalEncodeMs / Double(encoder.totalEncoded) : 0
        hub.broadcastText([
            "type": "stats",
            "idle": isIdle,
            "framesEncoded": encoder.totalEncoded,
            "avgCaptureMs": (avgCap * 100).rounded() / 100,
            "avgEncodeMs": (avgEnc * 100).rounded() / 100,
        ])
    }

    func wake(duration: Double = 0.75, forceKey: Bool = false) {
        let now = CFAbsoluteTimeGetCurrent()
        activeUntil = max(activeUntil, now + duration)
        isIdle = false
        stableTicks = 0
        if forceKey { forceNextKey = true }
    }

    private func handleClientJsonFromIoQueue(_ data: Data, from conn: NWConnection) {
        guard let msg = (try? JSONSerialization.jsonObject(with: data)) as? [String: Any],
              let type = msg["type"] as? String else { return }

        if type == "pointer" {
            let action = (msg["action"] as? String) ?? "click"
            let x = CGFloat((msg["x"] as? Double) ?? 0)
            let y = CGFloat((msg["y"] as? Double) ?? 0)
            let pt = NSPoint(x: x, y: cachedLogicalHeight - y)
            let winNum = cachedWindowNumber
            let now = ProcessInfo.processInfo.systemUptime
            let mods = activeModifiers
            if action == "click" {
                eventNumber += 1
                let down = NSEvent.mouseEvent(with: .leftMouseDown, location: pt, modifierFlags: mods, timestamp: now, windowNumber: winNum, context: nil, eventNumber: eventNumber, clickCount: 1, pressure: 1.0)
                eventNumber += 1
                let up = NSEvent.mouseEvent(with: .leftMouseUp, location: pt, modifierFlags: mods, timestamp: now + 0.015, windowNumber: winNum, context: nil, eventNumber: eventNumber, clickCount: 1, pressure: 0.0)
                if let down { NSApp.postEvent(down, atStart: false) }
                if let up { NSApp.postEvent(up, atStart: false) }
            } else if action == "down" {
                eventNumber += 1
                if let down = NSEvent.mouseEvent(with: .leftMouseDown, location: pt, modifierFlags: mods, timestamp: now, windowNumber: winNum, context: nil, eventNumber: eventNumber, clickCount: 1, pressure: 1.0) {
                    NSApp.postEvent(down, atStart: false)
                }
            } else if action == "drag" {
                eventNumber += 1
                if let dr = NSEvent.mouseEvent(with: .leftMouseDragged, location: pt, modifierFlags: mods, timestamp: now, windowNumber: winNum, context: nil, eventNumber: eventNumber, clickCount: 0, pressure: 1.0) {
                    NSApp.postEvent(dr, atStart: false)
                }
            } else if action == "up" {
                eventNumber += 1
                if let up = NSEvent.mouseEvent(with: .leftMouseUp, location: pt, modifierFlags: mods, timestamp: now, windowNumber: winNum, context: nil, eventNumber: eventNumber, clickCount: 1, pressure: 0.0) {
                    NSApp.postEvent(up, atStart: false)
                }
            } else if action == "move" {
                eventNumber += 1
                if let mv = NSEvent.mouseEvent(with: .mouseMoved, location: pt, modifierFlags: mods, timestamp: now, windowNumber: winNum, context: nil, eventNumber: eventNumber, clickCount: 0, pressure: 0.0) {
                    NSApp.postEvent(mv, atStart: false)
                }
            }
            DispatchQueue.main.async { self.wake(duration: 0.9) }
            return
        }

        DispatchQueue.main.async {
            self.handleClientJsonOnMain(msg, type: type, from: conn)
        }
    }

    private func handleClientJsonOnMain(_ msg: [String: Any], type: String, from conn: NWConnection) {
        switch type {
        case "wheel":
            let x = CGFloat((msg["x"] as? Double) ?? Double(model.logicalWidth / 2))
            let y = CGFloat((msg["y"] as? Double) ?? Double(model.logicalHeight / 2))
            let dy = CGFloat((msg["deltaY"] as? Double) ?? 0)
            let dx = CGFloat((msg["deltaX"] as? Double) ?? 0)
            let pt = NSPoint(x: x, y: model.logicalHeight - y)
            let hit = hosting.hitTest(pt)
            if let sv = (hit as? NSScrollView) ?? hit?.enclosingScrollView,
               let doc = sv.documentView {
                let clip = sv.contentView
                let cur = clip.bounds.origin
                let maxY = max(0, doc.frame.height - clip.bounds.height)
                let maxX = max(0, doc.frame.width - clip.bounds.width)
                let nextY = max(0, min(maxY, cur.y + dy))
                let nextX = max(0, min(maxX, cur.x + dx))
                clip.scroll(to: NSPoint(x: nextX, y: nextY))
                sv.reflectScrolledClipView(clip)
                rectsDirty = true
            }
            wake(duration: 0.4)

        case "key":
            let action = (msg["action"] as? String) ?? "text"
            if action == "releaseModifiers" {
                activeModifiers = []
                return
            }
            let text = (msg["text"] as? String) ?? ""
            let now = ProcessInfo.processInfo.systemUptime
            if action == "text", !text.isEmpty {
                if let tv = window.firstResponder as? NSTextView {
                    tv.insertText(text, replacementRange: tv.selectedRange())
                } else if let ev = NSEvent.keyEvent(with: .keyDown, location: .zero, modifierFlags: activeModifiers, timestamp: now, windowNumber: window.windowNumber, context: nil, characters: text, charactersIgnoringModifiers: text, isARepeat: false, keyCode: 0) {
                    window.sendEvent(ev)
                }
                wake(duration: 0.5)
            } else if action == "backspace" {
                if let tv = window.firstResponder as? NSTextView {
                    tv.deleteBackward(nil)
                } else if let ev = NSEvent.keyEvent(with: .keyDown, location: .zero, modifierFlags: [], timestamp: now, windowNumber: window.windowNumber, context: nil, characters: "\u{7f}", charactersIgnoringModifiers: "\u{7f}", isARepeat: false, keyCode: 51) {
                    window.sendEvent(ev)
                }
                wake(duration: 0.5)
            } else if action == "enter" {
                if let tv = window.firstResponder as? NSTextView {
                    tv.insertNewline(nil)
                }
                wake(duration: 0.5)
            } else if action == "escape" {
                window.makeFirstResponder(nil)
                wake(duration: 0.3)
            }

        case "resize":
            let newW = max(120, min(2048, CGFloat((msg["width"] as? Double) ?? 393)))
            let newH = max(120, min(2048, CGFloat((msg["height"] as? Double) ?? 852)))
            let newScale = max(1.0, min(3.0, CGFloat((msg["scale"] as? Double) ?? 2.0)))
            applyResize(width: newW, height: newH, scale: newScale)

        case "colorScheme":
            let v = (msg["value"] as? String) ?? "dark"
            model.darkMode = (v != "light")
            sendImmediatePng = true
            wake(duration: 0.45, forceKey: true)

        case "component":
            if let name = msg["name"] as? String, components.contains(name) {
                model.componentName = name
                rectsDirty = true
                sendImmediatePng = true
                hub.broadcastText(helloPayload())
                wake(duration: 0.45, forceKey: true)
            }

        case "restoreState":
            if let st = msg["state"] as? [String: String] {
                DotworkStreamHost.savedState = st
                DotworkStreamHost.onRestoreState?(st)
                rectsDirty = true
                sendImmediatePng = true
                wake(duration: 0.45, forceKey: true)
            }

        case "requestKeyframe":
            encoder.resetConfig()
            sendImmediatePng = true
            wake(duration: 0.35, forceKey: true)

        default:
            break
        }
    }

    private func applyResize(width: CGFloat, height: CGFloat, scale: CGFloat) {
        self.scale = scale
        model.logicalWidth = width
        model.logicalHeight = height
        cachedLogicalHeight = height
        let newPixelW = SurfaceWire.clampEven(Int((width * scale).rounded()))
        let newPixelH = SurfaceWire.clampEven(Int((height * scale).rounded()))
        hosting.frame = NSRect(x: 0, y: 0, width: width, height: height)
        window.setContentSize(NSSize(width: width, height: height))
        hosting.layoutSubtreeIfNeeded()
        if newPixelW != pixelW || newPixelH != pixelH {
            pixelW = newPixelW
            pixelH = newPixelH
            pb = _dwMakePixelBuffer(width: pixelW, height: pixelH)
            encoder.invalidate()
            if let nextEnc = try? SurfaceH264Encoder(width: Int32(pixelW), height: Int32(pixelH), fps: 60, bitrate: 8_000_000) {
                encoder = nextEnc
                wireEncoderCallback()
            }
        }
        rectsDirty = true
        sendImmediatePng = true
        hub.broadcastText(helloPayload())
        wake(duration: 0.5, forceKey: true)
    }

    private func startLoop() {
        timer = Timer.scheduledTimer(withTimeInterval: 1.0 / 60.0, repeats: true) { [weak self] _ in
            self?.tick()
        }
        RunLoop.main.add(timer!, forMode: .common)
    }

    private func tick() {
        guard !readyClients.isEmpty else { return }
        let now = CFAbsoluteTimeGetCurrent()
        if isIdle && now > activeUntil {
            return
        }

        let scaleX = CGFloat(pixelW) / max(1, model.logicalWidth)
        let scaleY = CGFloat(pixelH) / max(1, model.logicalHeight)
        let capMs = _dwCaptureView(hosting, into: pb, scaleX: scaleX, scaleY: scaleY)
        totalCaptures += 1
        totalCaptureMs += capMs

        if sendImmediatePng {
            sendImmediatePng = false
            if let png = SurfaceWire.encodePixelBufferPng(pb) {
                pngSeq &+= 1
                hub.broadcastBinary(SurfaceWire.packLosslessPng(width: UInt16(pixelW), height: UInt16(pixelH), seq: pngSeq, png: png))
            }
            if rectsDirty {
                rectsDirty = false
                hub.broadcastText(rectsPayload())
            }
        }

        let h = _dwChecksum(pb)
        let changed = (h != lastFrameHash) || forceNextKey || trailingPFrames > 0

        if changed {
            lastFrameHash = h
            stableTicks = 0
            let isKey = forceNextKey
            let ptsUs = UInt64((now - startTime) * 1_000_000.0)
            encoder.encode(pixelBuffer: pb, ptsUs: ptsUs, forceKey: isKey)
            forceNextKey = false
            if isKey {
                trailingPFrames = 2
            } else if trailingPFrames > 0 {
                trailingPFrames -= 1
            }
            if rectsDirty {
                rectsDirty = false
                hub.broadcastText(rectsPayload())
            }
        } else {
            stableTicks += 1
            if now > activeUntil && stableTicks >= 8 {
                if let png = SurfaceWire.encodePixelBufferPng(pb) {
                    pngSeq &+= 1
                    hub.broadcastBinary(SurfaceWire.packLosslessPng(width: UInt16(pixelW), height: UInt16(pixelH), seq: pngSeq, png: png))
                }
                if rectsDirty {
                    rectsDirty = false
                    hub.broadcastText(rectsPayload())
                }
                isIdle = true
                pushStats()
                return
            }
        }

        if now - lastStatsPush > 0.3 {
            lastStatsPush = now
            pushStats()
        }
    }
}

@main
struct _DWStreamRunnerMain {
    static func main() {
        let app = NSApplication.shared
        app.setActivationPolicy(.prohibited)
        let portArg: UInt16 = CommandLine.arguments.count > 1 ? (UInt16(CommandLine.arguments[1]) ?? 0) : 0
        do {
            let server = try _DWStreamRunnerServer(port: portArg)
            withExtendedLifetime(server) {
                app.run()
            }
        } catch {
            fputs("Runner startup error: \(error)\n", stderr)
            exit(1)
        }
    }
}
