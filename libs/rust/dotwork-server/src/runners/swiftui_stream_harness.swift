import AppKit
import Compression
import CoreMedia
import CoreVideo
import Darwin
import Foundation
import Network
import SwiftUI
import VideoToolbox
/*__DW_EXTRA_IMPORTS__*/

// MARK: - Dotwork Stream Host Hook (timers + hot-reload state preservation)
// Paired with `SurfaceStreamCore.swift` (`SurfaceWire`, `SurfaceH264Encoder`, `SurfaceWebSocketHub`)
// from `fourthplaces/shared`.
public enum DotworkStreamHost {
    public static var onDirty: (() -> Void)?
    public static var onSaveState: (([String: String]) -> Void)?
    public static var onRestoreState: (([String: String]) -> Void)?
    public static var savedState: [String: String] = [:]
    public static var activeVariants: Set<String> = []
    public static let variantsDidChangeNotification = Notification.Name("DotworkStreamVariantsDidChange")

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
    private var drivers: [String: Double] = [:]
    private var sceneName: String? = nil
    private var isPlaying: Bool = true
    private var isCalm: Bool = false
    private var fallbackTier: String? = nil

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

    public func role(_ name: String, _ color: Color) -> DotworkView {
        var copy = self
        copy.roleColors[name] = color
        return copy
    }

    public func param(_ name: String, _ value: Double) -> DotworkView {
        var copy = self
        copy.params[name] = value
        return copy
    }

    public func param(_ name: String, _ value: Color) -> DotworkView {
        var copy = self
        copy.roleColors[name] = value
        return copy
    }

    public func param<T>(_ name: String, _ value: T) -> DotworkView {
        self
    }

    public func driver(_ name: String, _ value: Double) -> DotworkView {
        var copy = self
        copy.drivers[name] = value
        return copy
    }

    public func driver(_ name: String, _ value: CGFloat) -> DotworkView {
        driver(name, Double(value))
    }

    public func driver(_ name: String, _ value: Int) -> DotworkView {
        driver(name, Double(value))
    }

    public func scene(_ name: String) -> DotworkView {
        var copy = self
        copy.sceneName = name
        return copy
    }

    public func playing(_ enabled: Bool) -> DotworkView {
        var copy = self
        copy.isPlaying = enabled
        return copy
    }

    public func fallback(_ tier: String?) -> DotworkView {
        var copy = self
        copy.fallbackTier = tier
        return copy
    }

    public func calm(_ enabled: Bool?) -> DotworkView {
        var copy = self
        copy.isCalm = enabled ?? false
        return copy
    }

    private struct BundleSummary {
        let engineLabel: String
        let title: String
        let groundColor: Color?
        let accentColor: Color?
        let swatchColors: [Color]
    }

    public var body: some View {
        let effectiveCalm = isCalm || (fallbackTier?.lowercased() == "calm")
        let summary = Self.inspectBundle(named: bundleName)
        let accent = roleColors["accent"] ?? summary?.accentColor ?? Color.accentColor
        let ground = roleColors["ground"] ?? summary?.groundColor ?? Color.black.opacity(0.18)
        let label = summary.map { "\($0.title) · \($0.engineLabel)" } ?? "\(bundleName) · Metal"
        ZStack {
            RoundedRectangle(cornerRadius: 14, style: .continuous)
                .fill(
                    LinearGradient(
                        colors: [ground, accent.opacity(effectiveCalm ? 0.28 : 0.55), ground],
                        startPoint: .topLeading,
                        endPoint: .bottomTrailing
                    )
                )
            if let swatches = summary?.swatchColors, !swatches.isEmpty {
                Canvas { ctx, size in
                    let count = min(swatches.count, 5)
                    for i in 0..<count {
                        let frac = Double(i + 1) / Double(count + 1)
                        let cx = size.width * frac
                        let cy = size.height * (0.42 + 0.16 * sin(Double(i) * 1.7))
                        let r = min(size.width, size.height) * (effectiveCalm ? 0.16 : 0.22)
                        let rect = CGRect(x: cx - r, y: cy - r, width: r * 2, height: r * 2)
                        ctx.fill(Path(ellipseIn: rect), with: .color(swatches[i].opacity(0.45)))
                    }
                }
                .clipShape(RoundedRectangle(cornerRadius: 14, style: .continuous))
            }
            HStack(spacing: 8) {
                Circle()
                    .fill(accent)
                    .frame(width: 8, height: 8)
                Text(label)
                    .font(.caption.monospaced())
                    .foregroundStyle(.primary.opacity(0.88))
                    .lineLimit(1)
            }
            .padding(.horizontal, 10)
            .padding(.vertical, 5)
            .background(.ultraThinMaterial, in: Capsule())
        }
    }

    private static func inspectBundle(named name: String) -> BundleSummary? {
        let base = name.hasSuffix(".dotwork") ? String(name.dropLast(".dotwork".count)) : name
        let candidateUrl: URL? = {
            if let dir = ProcessInfo.processInfo.environment["DOTWORK_PREVIEW_RESOURCES_DIR"], !dir.isEmpty {
                let u = URL(fileURLWithPath: dir, isDirectory: true).appendingPathComponent("\(base).dotwork")
                if FileManager.default.fileExists(atPath: u.path) { return u }
            }
            return Bundle.main.url(forResource: base, withExtension: "dotwork")
        }()
        guard let url = candidateUrl, let data = try? Data(contentsOf: url), !data.isEmpty else {
            return nil
        }
        // JSON or ZIP `.dotwork` bundles (portable-gpu / brushwork / skin)
        let manifestData: Data? = (data.count >= 4 && data[0] == 0x50 && data[1] == 0x4B)
            ? extractBundleJsonFromZip(data)
            : (data.first == 0x7B ? data : nil)
        if let jsonBytes = manifestData,
           let obj = try? JSONSerialization.jsonObject(with: jsonBytes) as? [String: Any] {
            let runtimeClass = (obj["runtimeClass"] as? String) ?? (obj["kind"] as? String) ?? "skin"
            let title = (obj["title"] as? String) ?? (obj["id"] as? String) ?? base
            var swatches: [Color] = []
            var ground: Color? = nil
            var accent: Color? = nil
            if let pg = obj["portableGpu"] as? [String: Any],
               let scene = pg["scene"] as? [String: Any] {
                if let tokens = scene["tokens"] as? [String: Any] {
                    for (k, v) in tokens {
                        if let hex = v as? String, hex.hasPrefix("#") {
                            let c = parseHex(hex)
                            swatches.append(c)
                            if k.lowercased().contains("ground") || k.lowercased().contains("paper") || k.lowercased().contains("surface") {
                                ground = ground ?? c
                            } else if k.lowercased().contains("accent") {
                                accent = accent ?? c
                            }
                        }
                    }
                }
            }
            let engineLabel: String
            switch runtimeClass {
            case "portable-gpu": engineLabel = "Metal GPU"
            case "brushwork": engineLabel = "Brushwork Metal"
            default: engineLabel = "Skin Metal"
            }
            return BundleSummary(
                engineLabel: engineLabel,
                title: title,
                groundColor: ground,
                accentColor: accent ?? swatches.first,
                swatchColors: swatches
            )
        }
        if data.count >= 4, data[0] == 0x50, data[1] == 0x4B {
            return BundleSummary(
                engineLabel: "Metal Bundle",
                title: base,
                groundColor: nil,
                accentColor: nil,
                swatchColors: []
            )
        }
        return nil
    }

    private static func extractBundleJsonFromZip(_ data: Data) -> Data? {
        let bytes = [UInt8](data)
        let n = bytes.count
        guard n >= 22 else { return nil }
        let minOff = max(0, n - 65557)
        var eocd = -1
        for i in stride(from: n - 22, through: minOff, by: -1) {
            if bytes[i] == 0x50, bytes[i + 1] == 0x4B, bytes[i + 2] == 0x05, bytes[i + 3] == 0x06 { eocd = i; break }
        }
        guard eocd >= 0 else { return nil }
        func u16(_ o: Int) -> Int { Int(bytes[o]) | (Int(bytes[o + 1]) << 8) }
        func u32(_ o: Int) -> Int { Int(bytes[o]) | (Int(bytes[o + 1]) << 8) | (Int(bytes[o + 2]) << 16) | (Int(bytes[o + 3]) << 24) }
        let total = u16(eocd + 10); let cdSize = u32(eocd + 12); let cdOff = u32(eocd + 16)
        guard cdOff >= 0, cdSize >= 0, cdOff + cdSize <= n else { return nil }
        var pos = cdOff
        for _ in 0..<total {
            guard pos + 46 <= cdOff + cdSize else { return nil }
            let method = u16(pos + 10); let compSize = u32(pos + 20); let uncompSize = u32(pos + 24)
            let nameLen = u16(pos + 28); let extraLen = u16(pos + 30); let commentLen = u16(pos + 32)
            let localOff = u32(pos + 42)
            let nameEnd = pos + 46 + nameLen
            guard nameEnd <= n else { return nil }
            let name = String(decoding: bytes[(pos + 46)..<nameEnd], as: UTF8.self)
            pos = nameEnd + extraLen + commentLen
            guard name == "bundle.json", localOff + 30 <= n, uncompSize <= 16 * 1024 * 1024 else { continue }
            let dataStart = localOff + 30 + u16(localOff + 26) + u16(localOff + 28)
            let dataEnd = dataStart + compSize
            guard dataStart >= 0, dataEnd <= n else { return nil }
            if method == 0 { return Data(bytes[dataStart..<dataEnd]) }
            if method == 8 {
                var dst = [UInt8](repeating: 0, count: max(uncompSize + 1, 64))
                let src = Array(bytes[dataStart..<dataEnd])
                let decoded = src.withUnsafeBufferPointer { sb in
                    dst.withUnsafeMutableBufferPointer { db in
                        compression_decode_buffer(db.baseAddress!, db.count, sb.baseAddress!, sb.count, nil, COMPRESSION_ZLIB)
                    }
                }
                return decoded == uncompSize ? Data(dst.prefix(decoded)) : nil
            }
        }
        return nil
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

public struct DotworkLottieView: View {
    public let name: String
    public let bundle: Bundle
    private var playing: Bool
    private var progress: Double?
    private var speed: Double
    private var loopMode: String
    private var direction: String
    private var marker: String?
    private var fit: String
    private var tintColor: Color?
    private var tintHex: String?
    private var colorSlots: [String: String]

    public init(
        name: String,
        bundle: Bundle = .main,
        playing: Bool = true,
        progress: Double? = nil,
        speed: Double = 1.0,
        loopMode: String = "loop",
        direction: String = "forward",
        marker: String? = nil,
        fit: String = "contain",
        color: Color? = nil,
        colorSlots: [String: String] = [:]
    ) {
        self.name = name
        self.bundle = bundle
        self.playing = playing
        self.progress = progress
        self.speed = speed
        self.loopMode = loopMode
        self.direction = direction
        self.marker = marker
        self.fit = fit
        self.tintColor = color
        self.tintHex = nil
        self.colorSlots = colorSlots
    }

    public init(
        name: String,
        bundle: Bundle = .main,
        playing: Bool = true,
        progress: Double? = nil,
        speed: Double = 1.0,
        loopMode: String = "loop",
        direction: String = "forward",
        marker: String? = nil,
        fit: String = "contain",
        color: String,
        colorSlots: [String: String] = [:]
    ) {
        self.name = name
        self.bundle = bundle
        self.playing = playing
        self.progress = progress
        self.speed = speed
        self.loopMode = loopMode
        self.direction = direction
        self.marker = marker
        self.fit = fit
        self.tintColor = nil
        self.tintHex = color
        self.colorSlots = colorSlots
    }

    public func playing(_ isPlaying: Bool) -> DotworkLottieView { var c = self; c.playing = isPlaying; return c }
    public func progress(_ value: Double?) -> DotworkLottieView { var c = self; c.progress = value; return c }
    public func speed(_ multiplier: Double) -> DotworkLottieView { var c = self; c.speed = multiplier; return c }
    public func loopMode(_ mode: String) -> DotworkLottieView { var c = self; c.loopMode = mode; return c }
    public func direction(_ dir: String) -> DotworkLottieView { var c = self; c.direction = dir; return c }
    public func marker(_ name: String?) -> DotworkLottieView { var c = self; c.marker = name; return c }
    public func fit(_ mode: String) -> DotworkLottieView { var c = self; c.fit = mode; return c }
    public func colorSlot(_ match: String, color hex: String) -> DotworkLottieView { var c = self; c.colorSlots[match] = hex; return c }

    public var body: some View {
        let parsed = Self.loadDoc(name: name, bundle: bundle)
        Group {
            if let doc = parsed {
                Canvas { context, size in
                    Self.draw(doc: doc, into: &context, size: size, progress: progress ?? 0.25, fit: fit, tintColor: tintColor, tintHex: tintHex, colorSlots: colorSlots)
                }
            } else {
                ZStack {
                    Circle()
                        .strokeBorder(tintColor ?? .accentColor, lineWidth: 2)
                        .opacity(0.65)
                        .padding(3)
                    Text("\(name) · Lottie")
                        .font(.caption2.monospaced())
                        .foregroundStyle(.secondary)
                        .lineLimit(1)
                }
            }
        }
        .accessibilityLabel("DotworkLottieView:\(name)")
    }

    private static func loadDoc(name: String, bundle: Bundle) -> [String: Any]? {
        if let dir = ProcessInfo.processInfo.environment["DOTWORK_PREVIEW_RESOURCES_DIR"], !dir.isEmpty {
            let url = URL(fileURLWithPath: dir).appendingPathComponent("\(name).json")
            if let data = try? Data(contentsOf: url),
               let obj = (try? JSONSerialization.jsonObject(with: data)) as? [String: Any]
            {
                return obj
            }
        }
        if let url = bundle.url(forResource: name, withExtension: "json"),
           let data = try? Data(contentsOf: url),
           let obj = (try? JSONSerialization.jsonObject(with: data)) as? [String: Any]
        {
            return obj
        }
        return nil
    }

    private static func numVal(_ raw: Any?, _ fallback: Double) -> Double {
        (raw as? NSNumber)?.doubleValue ?? fallback
    }

    private static func vecVal(_ raw: Any?, _ fallback: [Double]) -> [Double] {
        guard let dict = raw as? [String: Any] else { return fallback }
        if let nums = dict["k"] as? [NSNumber] { return nums.map { $0.doubleValue } }
        if let kfs = dict["k"] as? [[String: Any]], let first = kfs.first, let s = first["s"] as? [NSNumber] {
            return s.map { $0.doubleValue }
        }
        return fallback
    }

    private static func scalarVal(_ raw: Any?, _ fallback: Double) -> Double {
        guard let dict = raw as? [String: Any] else { return fallback }
        if let n = dict["k"] as? NSNumber { return n.doubleValue }
        if let kfs = dict["k"] as? [[String: Any]], let first = kfs.first, let s = first["s"] as? [NSNumber], let v = s.first {
            return v.doubleValue
        }
        return fallback
    }

    private static func parseHex(_ raw: String) -> Color {
        let s = raw.trimmingCharacters(in: CharacterSet.alphanumerics.inverted)
        guard s.count >= 6, let n = UInt64(s.prefix(6), radix: 16) else { return .accentColor }
        return Color(red: Double((n >> 16) & 0xFF) / 255.0, green: Double((n >> 8) & 0xFF) / 255.0, blue: Double(n & 0xFF) / 255.0)
    }

    private static func draw(
        doc: [String: Any],
        into context: inout GraphicsContext,
        size: CGSize,
        progress: Double,
        fit: String,
        tintColor: Color?,
        tintHex: String?,
        colorSlots: [String: String]
    ) {
        let w = max(1, numVal(doc["w"], 512))
        let h = max(1, numVal(doc["h"], 512))
        guard size.width > 0, size.height > 0 else { return }
        let sc = fit.lowercased() == "cover" ? max(size.width / w, size.height / h) : min(size.width / w, size.height / h)
        let sx = fit.lowercased() == "fill" ? size.width / w : sc
        let sy = fit.lowercased() == "fill" ? size.height / h : sc
        let ox = (size.width - w * sx) * 0.5
        let oy = (size.height - h * sy) * 0.5
        let layers = (doc["layers"] as? [[String: Any]]) ?? []
        for layer in layers.reversed() {
            if (layer["hd"] as? Bool) == true { continue }
            guard (layer["ty"] as? NSNumber)?.intValue == 4 else { continue }
            let nm = layer["nm"] as? String ?? ""
            let ks = (layer["ks"] as? [String: Any]) ?? [:]
            let pos = vecVal(ks["p"], [w * 0.5, h * 0.5])
            let lsc = vecVal(ks["s"], [100, 100])
            let rot = scalarVal(ks["r"], 0)
            let opa = max(0, min(1, scalarVal(ks["o"], 100) / 100.0))
            let overrideHex = colorSlots[nm] ?? colorSlots["*"] ?? tintHex
            let ovColor = overrideHex.map { parseHex($0) } ?? tintColor
            context.drawLayer { lctx in
                lctx.opacity = opa
                lctx.translateBy(x: ox + pos[0] * sx, y: oy + pos[1] * sy)
                lctx.scaleBy(x: sx * (lsc[0] / 100.0), y: sy * ((lsc.count > 1 ? lsc[1] : lsc[0]) / 100.0))
                lctx.rotate(by: .degrees(rot))
                let groups = (layer["shapes"] as? [[String: Any]]) ?? []
                for gr in groups {
                    guard (gr["ty"] as? String) == "gr", let items = gr["it"] as? [[String: Any]] else { continue }
                    var path: Path?
                    var fillCol: Color?
                    var strokeCol: Color?
                    var strokeW: Double = 0
                    var trimEnd: Double?
                    for it in items {
                        switch it["ty"] as? String ?? "" {
                        case "rc":
                            let sz = vecVal(it["s"], [100, 100])
                            let r = scalarVal(it["r"], 0)
                            path = Path(roundedRect: CGRect(x: -sz[0] * 0.5, y: -sz[1] * 0.5, width: sz[0], height: sz[1]), cornerRadius: min(r, min(sz[0], sz[1]) * 0.5))
                        case "el":
                            let sz = vecVal(it["s"], [100, 100])
                            path = Path(ellipseIn: CGRect(x: -sz[0] * 0.5, y: -sz[1] * 0.5, width: sz[0], height: sz[1]))
                        case "sr":
                            let isStar = ((it["sy"] as? NSNumber)?.intValue ?? 1) == 1
                            let pts = max(3, Int(scalarVal(it["pt"], 5).rounded()))
                            let orVal = scalarVal(it["or"], 40)
                            let irVal = scalarVal(it["ir"], orVal * 0.46)
                            var p = Path()
                            let total = isStar ? pts * 2 : pts
                            for i in 0..<total {
                                let a = -Double.pi * 0.5 + Double(i) * 2.0 * Double.pi / Double(total)
                                let rr = (isStar && i % 2 == 1) ? irVal : orVal
                                let pt = CGPoint(x: cos(a) * rr, y: sin(a) * rr)
                                if i == 0 { p.move(to: pt) } else { p.addLine(to: pt) }
                            }
                            p.closeSubpath()
                            path = p
                        case "fl":
                            let c = vecVal(it["c"], [0.5, 0.25, 0.9, 1])
                            fillCol = Color(red: c[0], green: c.count > 1 ? c[1] : 1, blue: c.count > 2 ? c[2] : 1, opacity: c.count > 3 ? c[3] : 1)
                        case "st":
                            let c = vecVal(it["c"], [0.32, 1.0, 0.85, 1])
                            strokeCol = Color(red: c[0], green: c.count > 1 ? c[1] : 1, blue: c.count > 2 ? c[2] : 1, opacity: c.count > 3 ? c[3] : 1)
                            strokeW = scalarVal(it["w"], 4)
                        case "tm":
                            trimEnd = max(0.05, min(1.0, scalarVal(it["e"], 100) / 100.0))
                        default:
                            break
                        }
                    }
                    if var p = path {
                        if let te = trimEnd { p = p.trimmedPath(from: 0, to: max(te, progress)) }
                        if let fc = ovColor ?? fillCol { lctx.fill(p, with: .color(fc)) }
                        if let sc = ovColor ?? strokeCol, strokeW > 0 {
                            lctx.stroke(p, with: .color(sc), style: StrokeStyle(lineWidth: strokeW, lineCap: .round, lineJoin: .round))
                        }
                    }
                }
            }
        }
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
    @Published var activeVariants: Set<String> = []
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
        .environment(\.layoutDirection, model.activeVariants.contains("rtl") ? .rightToLeft : .leftToRight)
        /*__DW_VIEWPORT_MOD__*/
        /*__DW_THEME_MOD__*/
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

// MARK: - Hardened VideoToolbox H.264 Encoder (Zero Resize UAF + Synchronized State)
private final class _DWVTEncoderBox {
    weak var owner: _DWHardenedH264Encoder?
    init(owner: _DWHardenedH264Encoder) {
        self.owner = owner
    }
}

private final class _DWHardenedH264Encoder {
    private let lock = NSLock()
    private var session: VTCompressionSession?
    private var callbackBoxPtr: UnsafeMutableRawPointer?
    public let width: Int32
    public let height: Int32
    private var seq: UInt32 = 0
    private var lastConfig: Data?
    private var _onPacket: ((Data) -> Void)?
    private var _totalEncoded: Int = 0
    private var _totalBytes: Int = 0
    private var _totalEncodeMs: Double = 0

    var onPacket: ((Data) -> Void)? {
        get { lock.withLock { _onPacket } }
        set { lock.withLock { _onPacket = newValue } }
    }

    func statsSnapshot() -> (totalEncoded: Int, totalEncodeMs: Double) {
        lock.withLock { (_totalEncoded, _totalEncodeMs) }
    }

    init(width: Int32, height: Int32, fps: Int32 = 60, bitrate: Int = 8_000_000) throws {
        self.width = width
        self.height = height
        let box = _DWVTEncoderBox(owner: self)
        let boxPtr = Unmanaged.passRetained(box).toOpaque()
        var s: VTCompressionSession?
        let status = VTCompressionSessionCreate(
            allocator: kCFAllocatorDefault,
            width: width,
            height: height,
            codecType: kCMVideoCodecType_H264,
            encoderSpecification: nil,
            imageBufferAttributes: nil,
            compressedDataAllocator: nil,
            outputCallback: { refCon, _, status, _, sampleBuffer in
                guard let refCon else { return }
                let box = Unmanaged<_DWVTEncoderBox>.fromOpaque(refCon).takeUnretainedValue()
                box.owner?.handleEncoded(status: status, sampleBuffer: sampleBuffer)
            },
            refcon: boxPtr,
            compressionSessionOut: &s
        )
        guard status == noErr, let session = s else {
            Unmanaged<_DWVTEncoderBox>.fromOpaque(boxPtr).release()
            throw NSError(domain: "_DWHardenedH264Encoder", code: Int(status))
        }
        VTSessionSetProperty(session, key: kVTCompressionPropertyKey_RealTime, value: kCFBooleanTrue)
        VTSessionSetProperty(session, key: kVTCompressionPropertyKey_AllowFrameReordering, value: kCFBooleanFalse)
        VTSessionSetProperty(session, key: kVTCompressionPropertyKey_MaxFrameDelayCount, value: 1 as CFNumber)
        VTSessionSetProperty(session, key: kVTCompressionPropertyKey_ProfileLevel, value: kVTProfileLevel_H264_Baseline_AutoLevel)
        VTSessionSetProperty(session, key: kVTCompressionPropertyKey_ExpectedFrameRate, value: fps as CFNumber)
        VTSessionSetProperty(session, key: kVTCompressionPropertyKey_AverageBitRate, value: bitrate as CFNumber)
        VTSessionSetProperty(session, key: kVTCompressionPropertyKey_MaxKeyFrameInterval, value: (fps * 2) as CFNumber)
        VTCompressionSessionPrepareToEncodeFrames(session)
        self.session = session
        self.callbackBoxPtr = boxPtr
    }

    deinit {
        invalidate()
    }

    func invalidate() {
        let (oldSession, oldBox): (VTCompressionSession?, UnsafeMutableRawPointer?) = lock.withLock {
            let s = self.session
            let b = self.callbackBoxPtr
            self.session = nil
            self.callbackBoxPtr = nil
            self._onPacket = nil
            return (s, b)
        }
        // Drain in-flight callbacks outside `lock` so VT callbacks never deadlock on `lock`,
        // then invalidate and balance the retained callback box cleanly.
        if let s = oldSession {
            VTCompressionSessionCompleteFrames(s, untilPresentationTimeStamp: .invalid)
            VTCompressionSessionInvalidate(s)
        }
        if let b = oldBox {
            Unmanaged<_DWVTEncoderBox>.fromOpaque(b).release()
        }
    }

    func resetConfig() {
        lock.withLock {
            lastConfig = nil
        }
    }

    func encode(pixelBuffer: CVPixelBuffer, ptsUs: UInt64, forceKey: Bool, frameDurationUs: Int64 = 16_666) {
        let activeSession: VTCompressionSession? = lock.withLock { self.session }
        guard let session = activeSession else { return }
        let t0 = CFAbsoluteTimeGetCurrent()
        var props: CFDictionary? = nil
        if forceKey {
            props = [kVTEncodeFrameOptionKey_ForceKeyFrame: kCFBooleanTrue] as CFDictionary
        }
        VTCompressionSessionEncodeFrame(
            session,
            imageBuffer: pixelBuffer,
            presentationTimeStamp: CMTime(value: Int64(ptsUs), timescale: 1_000_000),
            duration: CMTime(value: frameDurationUs, timescale: 1_000_000),
            frameProperties: props,
            sourceFrameRefcon: nil,
            infoFlagsOut: nil
        )
        let elapsedMs = (CFAbsoluteTimeGetCurrent() - t0) * 1000.0
        lock.withLock {
            _totalEncodeMs += elapsedMs
        }
    }

    private func handleEncoded(status: OSStatus, sampleBuffer: CMSampleBuffer?) {
        guard status == noErr, let sampleBuffer else { return }
        var isKey = false
        if let attachments = CMSampleBufferGetSampleAttachmentsArray(sampleBuffer, createIfNecessary: false) as? [[CFString: Any]],
           let first = attachments.first {
            isKey = !((first[kCMSampleAttachmentKey_NotSync] as? Bool) ?? false)
        }
        var cfgPacket: Data? = nil
        if isKey, let fmt = CMSampleBufferGetFormatDescription(sampleBuffer) {
            var spsPtr: UnsafePointer<UInt8>?
            var ppsPtr: UnsafePointer<UInt8>?
            var spsSize = 0
            var ppsSize = 0
            let s1 = CMVideoFormatDescriptionGetH264ParameterSetAtIndex(
                fmt,
                parameterSetIndex: 0,
                parameterSetPointerOut: &spsPtr,
                parameterSetSizeOut: &spsSize,
                parameterSetCountOut: nil,
                nalUnitHeaderLengthOut: nil
            )
            let s2 = CMVideoFormatDescriptionGetH264ParameterSetAtIndex(
                fmt,
                parameterSetIndex: 1,
                parameterSetPointerOut: &ppsPtr,
                parameterSetSizeOut: &ppsSize,
                parameterSetCountOut: nil,
                nalUnitHeaderLengthOut: nil
            )
            if s1 == noErr, s2 == noErr, let spsPtr, let ppsPtr, spsSize > 0, ppsSize > 0 {
                let built = SurfaceWire.buildAvcC(
                    sps: Data(bytes: spsPtr, count: spsSize),
                    pps: Data(bytes: ppsPtr, count: ppsSize)
                )
                cfgPacket = SurfaceWire.packVideoConfig(
                    width: UInt16(width),
                    height: UInt16(height),
                    profile: built.profile,
                    compat: built.compat,
                    level: built.level,
                    avcC: built.avcC
                )
            }
        }
        guard let block = CMSampleBufferGetDataBuffer(sampleBuffer) else { return }
        let len = CMBlockBufferGetDataLength(block)
        guard len > 0 else { return }
        var raw = Data(count: len)
        let copyStatus = raw.withUnsafeMutableBytes { ptr -> OSStatus in
            guard let base = ptr.baseAddress else { return -1 }
            return CMBlockBufferCopyDataBytes(block, atOffset: 0, dataLength: len, destination: base)
        }
        guard copyStatus == noErr else { return }
        let pts = CMSampleBufferGetPresentationTimeStamp(sampleBuffer)
        let tsUs: UInt32 = pts.isValid && pts.timescale > 0
            ? UInt32(truncatingIfNeeded: Int64(Double(pts.value) / Double(pts.timescale) * 1_000_000.0))
            : 0

        let (emitCfg, chunkPacket, callback): (Data?, Data, ((Data) -> Void)?) = lock.withLock {
            guard self.session != nil else {
                return (nil, Data(), nil)
            }
            var toSendCfg: Data? = nil
            if let cfg = cfgPacket, cfg != self.lastConfig {
                self.lastConfig = cfg
                toSendCfg = cfg
            }
            self.seq &+= 1
            self._totalEncoded += 1
            self._totalBytes += len
            let pkt = SurfaceWire.packH264Chunk(isKey: isKey, seq: self.seq, tsUs: tsUs, avccBytes: raw)
            return (toSendCfg, pkt, self._onPacket)
        }
        if let emitCfg {
            callback?(emitCfg)
        }
        if !chunkPacket.isEmpty {
            callback?(chunkPacket)
        }
    }
}

// MARK: - Hardened Loopback-Only Authenticated WebSocket Hub
private func _dwConstantTimeEquals(_ a: String, _ b: String) -> Bool {
    let ab = Array(a.utf8)
    let bb = Array(b.utf8)
    guard ab.count == bb.count, !ab.isEmpty else { return false }
    var diff: UInt8 = 0
    for i in 0..<ab.count {
        diff |= ab[i] ^ bb[i]
    }
    return diff == 0
}

private final class _DWHardenedWebSocketHub {
    let ioQueue: DispatchQueue
    private let expectedToken: String?
    private var listener: NWListener?
    private var connections: [ObjectIdentifier: NWConnection] = [:]
    private var authedConnections: Set<ObjectIdentifier> = []

    var onReady: ((UInt16) -> Void)?
    var onFailed: ((Error) -> Void)?
    var onClientReady: ((NWConnection) -> Void)?
    var onClientMessage: ((Data, NWConnection) -> Void)?
    var onClientClosed: ((ObjectIdentifier) -> Void)?

    init(queueLabel: String = "dw.swiftui.ws.io", expectedToken: String?) {
        self.ioQueue = DispatchQueue(label: queueLabel)
        self.expectedToken = expectedToken
    }

    func start(port: UInt16, printReadyLine: Bool = true) throws {
        let tcp = NWProtocolTCP.Options()
        tcp.noDelay = true
        let params = NWParameters(tls: nil, tcp: tcp)
        let wsOpts = NWProtocolWebSocket.Options()
        wsOpts.autoReplyPing = true
        params.defaultProtocolStack.applicationProtocols.insert(wsOpts, at: 0)

        // Strictly bind to IPv4 loopback (`127.0.0.1`) so the runner is NEVER exposed on LAN.
        let nwPort: NWEndpoint.Port
        if port == 0 {
            nwPort = .any
        } else {
            guard let explicit = NWEndpoint.Port(rawValue: port) else {
                throw NSError(domain: "_DWHardenedWebSocketHub", code: -1)
            }
            nwPort = explicit
        }
        params.requiredLocalEndpoint = NWEndpoint.hostPort(host: .ipv4(.loopback), port: nwPort)

        let listener = try NWListener(using: params)
        listener.stateUpdateHandler = { [weak self] state in
            switch state {
            case .ready:
                if let actual = listener.port?.rawValue {
                    if printReadyLine {
                        print("READY port=\(actual)")
                        fflush(stdout)
                    }
                    self?.onReady?(actual)
                }
            case .failed(let err):
                fputs("Runner NWListener failed: \(err)\n", stderr)
                fflush(stderr)
                self?.onFailed?(err)
                exit(1)
            default:
                break
            }
        }
        listener.newConnectionHandler = { [weak self] conn in
            self?.accept(conn)
        }
        listener.start(queue: ioQueue)
        self.listener = listener
    }

    func stop() {
        ioQueue.async {
            self.listener?.cancel()
            self.listener = nil
            for conn in self.connections.values {
                conn.cancel()
            }
            self.connections.removeAll()
            self.authedConnections.removeAll()
        }
    }

    private func closeConnection(_ conn: NWConnection) {
        let id = ObjectIdentifier(conn)
        let wasKnown = connections.removeValue(forKey: id) != nil
        let wasAuthed = authedConnections.remove(id) != nil
        conn.cancel()
        if wasKnown || wasAuthed {
            onClientClosed?(id)
        }
    }

    private func accept(_ conn: NWConnection) {
        let id = ObjectIdentifier(conn)
        connections[id] = conn
        conn.stateUpdateHandler = { [weak self] state in
            guard let self else { return }
            switch state {
            case .ready:
                if self.expectedToken == nil {
                    self.authedConnections.insert(id)
                    self.onClientReady?(conn)
                }
            case .failed, .cancelled:
                self.closeConnection(conn)
            default:
                break
            }
        }
        receiveLoop(conn)
        conn.start(queue: ioQueue)
    }

    private func receiveLoop(_ conn: NWConnection) {
        conn.receiveMessage { [weak self] data, ctx, _, err in
            guard let self else { return }
            if err != nil {
                self.closeConnection(conn)
                return
            }
            if let wsMeta = ctx?.protocolMetadata(definition: NWProtocolWebSocket.definition) as? NWProtocolWebSocket.Metadata {
                if wsMeta.opcode == .close {
                    self.closeConnection(conn)
                    return
                }
                if wsMeta.opcode == .text, let data, !data.isEmpty {
                    let id = ObjectIdentifier(conn)
                    if let expected = self.expectedToken, !self.authedConnections.contains(id) {
                        if let msg = (try? JSONSerialization.jsonObject(with: data)) as? [String: Any],
                           (msg["type"] as? String) == "auth",
                           let provided = msg["token"] as? String,
                           _dwConstantTimeEquals(provided, expected) {
                            self.authedConnections.insert(id)
                            self.onClientReady?(conn)
                        } else {
                            self.closeConnection(conn)
                            return
                        }
                    } else {
                        self.onClientMessage?(data, conn)
                    }
                }
            }
            self.receiveLoop(conn)
        }
    }

    func sendText(_ obj: [String: Any], to conn: NWConnection) {
        guard let data = try? JSONSerialization.data(withJSONObject: obj) else { return }
        let meta = NWProtocolWebSocket.Metadata(opcode: .text)
        let ctx = NWConnection.ContentContext(identifier: "txt", metadata: [meta])
        conn.send(content: data, contentContext: ctx, isComplete: true, completion: .idempotent)
    }

    func broadcastText(_ obj: [String: Any]) {
        guard let data = try? JSONSerialization.data(withJSONObject: obj) else { return }
        ioQueue.async {
            let meta = NWProtocolWebSocket.Metadata(opcode: .text)
            let ctx = NWConnection.ContentContext(identifier: "txt", metadata: [meta])
            for id in self.authedConnections {
                if let conn = self.connections[id] {
                    conn.send(content: data, contentContext: ctx, isComplete: true, completion: .idempotent)
                }
            }
        }
    }

    func broadcastBinary(_ data: Data) {
        ioQueue.async {
            let meta = NWProtocolWebSocket.Metadata(opcode: .binary)
            let ctx = NWConnection.ContentContext(identifier: "bin", metadata: [meta])
            for id in self.authedConnections {
                if let conn = self.connections[id] {
                    conn.send(content: data, contentContext: ctx, isComplete: true, completion: .idempotent)
                }
            }
        }
    }
}

private final class _DWStreamRunnerServer {
    let model = _DWRunnerModel()
    let components: [String] = [/*__DW_COMPONENT_LIST__*/]
    let hosting: NSHostingView<_DWRootStageView>
    let window: _DWOffscreenWindow
    let hub: _DWHardenedWebSocketHub
    let inputStateLock = NSLock()
    var readyClients = Set<ObjectIdentifier>()
    var scale: CGFloat = 2.0
    var pixelW: Int
    var pixelH: Int
    var pb: CVPixelBuffer
    var encoder: _DWHardenedH264Encoder?
    var preferPng: Bool = false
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

    init(port: UInt16, authToken: String?) throws {
        hub = _DWHardenedWebSocketHub(queueLabel: "dw.swiftui.ws.io", expectedToken: authToken)
        pixelW = SurfaceWire.clampEven(Int((model.logicalWidth * scale).rounded()))
        pixelH = SurfaceWire.clampEven(Int((model.logicalHeight * scale).rounded()))
        pb = _dwMakePixelBuffer(width: pixelW, height: pixelH)
        encoder = try? _DWHardenedH264Encoder(width: Int32(pixelW), height: Int32(pixelH), fps: 60, bitrate: 8_000_000)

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
        inputStateLock.withLock {
            cachedWindowNumber = window.windowNumber
            cachedLogicalHeight = model.logicalHeight
        }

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
        encoder?.onPacket = { [weak self] pkt in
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
                self.encoder?.resetConfig()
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
            "variants": Array(model.activeVariants).sorted(),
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
        let encStats = encoder?.statsSnapshot() ?? (totalEncoded: 0, totalEncodeMs: 0)
        let avgEnc = encStats.totalEncoded > 0 ? encStats.totalEncodeMs / Double(encStats.totalEncoded) : 0
        hub.broadcastText([
            "type": "stats",
            "idle": isIdle,
            "framesEncoded": encStats.totalEncoded,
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

    private func nextEventNumber() -> Int {
        inputStateLock.withLock {
            eventNumber += 1
            return eventNumber
        }
    }

    private func handleClientJsonFromIoQueue(_ data: Data, from conn: NWConnection) {
        guard let msg = (try? JSONSerialization.jsonObject(with: data)) as? [String: Any],
              let type = msg["type"] as? String else { return }

        if type == "pointer" {
            let action = (msg["action"] as? String) ?? "click"
            let x = CGFloat((msg["x"] as? Double) ?? 0)
            let y = CGFloat((msg["y"] as? Double) ?? 0)
            let (logicalH, winNum, mods): (CGFloat, Int, NSEvent.ModifierFlags) = inputStateLock.withLock {
                (cachedLogicalHeight, cachedWindowNumber, activeModifiers)
            }
            let pt = NSPoint(x: x, y: logicalH - y)
            let now = ProcessInfo.processInfo.systemUptime
            if action == "click" {
                let ev1 = nextEventNumber()
                let down = NSEvent.mouseEvent(with: .leftMouseDown, location: pt, modifierFlags: mods, timestamp: now, windowNumber: winNum, context: nil, eventNumber: ev1, clickCount: 1, pressure: 1.0)
                let ev2 = nextEventNumber()
                let up = NSEvent.mouseEvent(with: .leftMouseUp, location: pt, modifierFlags: mods, timestamp: now + 0.015, windowNumber: winNum, context: nil, eventNumber: ev2, clickCount: 1, pressure: 0.0)
                if let down { NSApp.postEvent(down, atStart: false) }
                if let up { NSApp.postEvent(up, atStart: false) }
            } else if action == "down" {
                let ev = nextEventNumber()
                if let down = NSEvent.mouseEvent(with: .leftMouseDown, location: pt, modifierFlags: mods, timestamp: now, windowNumber: winNum, context: nil, eventNumber: ev, clickCount: 1, pressure: 1.0) {
                    NSApp.postEvent(down, atStart: false)
                }
            } else if action == "drag" {
                let ev = nextEventNumber()
                if let dr = NSEvent.mouseEvent(with: .leftMouseDragged, location: pt, modifierFlags: mods, timestamp: now, windowNumber: winNum, context: nil, eventNumber: ev, clickCount: 0, pressure: 1.0) {
                    NSApp.postEvent(dr, atStart: false)
                }
            } else if action == "up" {
                let ev = nextEventNumber()
                if let up = NSEvent.mouseEvent(with: .leftMouseUp, location: pt, modifierFlags: mods, timestamp: now, windowNumber: winNum, context: nil, eventNumber: ev, clickCount: 1, pressure: 0.0) {
                    NSApp.postEvent(up, atStart: false)
                }
            } else if action == "move" {
                let ev = nextEventNumber()
                if let mv = NSEvent.mouseEvent(with: .mouseMoved, location: pt, modifierFlags: mods, timestamp: now, windowNumber: winNum, context: nil, eventNumber: ev, clickCount: 0, pressure: 0.0) {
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
                inputStateLock.withLock {
                    activeModifiers = []
                }
                return
            }
            let text = (msg["text"] as? String) ?? ""
            let now = ProcessInfo.processInfo.systemUptime
            let mods = inputStateLock.withLock { activeModifiers }
            if action == "text", !text.isEmpty {
                if let tv = window.firstResponder as? NSTextView {
                    tv.insertText(text, replacementRange: tv.selectedRange())
                } else if let ev = NSEvent.keyEvent(with: .keyDown, location: .zero, modifierFlags: mods, timestamp: now, windowNumber: window.windowNumber, context: nil, characters: text, charactersIgnoringModifiers: text, isARepeat: false, keyCode: 0) {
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
            if model.darkMode {
                model.activeVariants.insert("dark")
            } else {
                model.activeVariants.remove("dark")
            }
            DotworkStreamHost.activeVariants = model.activeVariants
            NotificationCenter.default.post(
                name: DotworkStreamHost.variantsDidChangeNotification,
                object: nil,
                userInfo: ["variants": Array(model.activeVariants)]
            )
            sendImmediatePng = true
            wake(duration: 0.45, forceKey: true)

        case "variants":
            let list = (msg["value"] as? [String]) ?? []
            let nextSet = Set(list)
            model.activeVariants = nextSet
            model.darkMode = nextSet.contains("dark")
            DotworkStreamHost.activeVariants = nextSet
            NotificationCenter.default.post(
                name: DotworkStreamHost.variantsDidChangeNotification,
                object: nil,
                userInfo: ["variants": list]
            )
            rectsDirty = true
            sendImmediatePng = true
            wake(duration: 0.45, forceKey: true)

        case "component":
            if let name = msg["name"] as? String, components.contains(name) {
                model.componentName = name
                if !model.activeVariants.isEmpty {
                    let snapshot = Array(model.activeVariants)
                    DispatchQueue.main.async {
                        NotificationCenter.default.post(
                            name: DotworkStreamHost.variantsDidChangeNotification,
                            object: nil,
                            userInfo: ["variants": snapshot]
                        )
                    }
                }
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
            encoder?.resetConfig()
            sendImmediatePng = true
            wake(duration: 0.35, forceKey: true)

        case "preferPng":
            preferPng = true
            sendImmediatePng = true
            wake(duration: 0.35, forceKey: false)

        default:
            break
        }
    }

    private func applyResize(width: CGFloat, height: CGFloat, scale: CGFloat) {
        self.scale = scale
        model.logicalWidth = width
        model.logicalHeight = height
        inputStateLock.withLock {
            cachedLogicalHeight = height
        }
        let newPixelW = SurfaceWire.clampEven(Int((width * scale).rounded()))
        let newPixelH = SurfaceWire.clampEven(Int((height * scale).rounded()))
        hosting.frame = NSRect(x: 0, y: 0, width: width, height: height)
        window.setContentSize(NSSize(width: width, height: height))
        hosting.layoutSubtreeIfNeeded()
        if newPixelW != pixelW || newPixelH != pixelH {
            pixelW = newPixelW
            pixelH = newPixelH
            pb = _dwMakePixelBuffer(width: pixelW, height: pixelH)
            let oldEncoder = encoder
            encoder = nil
            oldEncoder?.invalidate()
            if let nextEnc = try? _DWHardenedH264Encoder(width: Int32(pixelW), height: Int32(pixelH), fps: 60, bitrate: 8_000_000) {
                encoder = nextEnc
                wireEncoderCallback()
            } else {
                // Clean fallback to lossless PNG streaming instead of leaving a dead encoder.
                preferPng = true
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
            if !preferPng, let activeEncoder = encoder {
                activeEncoder.encode(pixelBuffer: pb, ptsUs: ptsUs, forceKey: isKey)
            } else if let png = SurfaceWire.encodePixelBufferPng(pb) {
                pngSeq &+= 1
                hub.broadcastBinary(SurfaceWire.packLosslessPng(width: UInt16(pixelW), height: UInt16(pixelH), seq: pngSeq, png: png))
            }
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

private func _dwReadStdinAuthToken() -> String? {
    // Only read piped stdin (`!isatty`); interactive terminal runs skip stdin auth.
    guard isatty(STDIN_FILENO) == 0 else { return nil }
    var bytes: [UInt8] = []
    var ch: UInt8 = 0
    while true {
        let n = Darwin.read(STDIN_FILENO, &ch, 1)
        if n <= 0 {
            if bytes.isEmpty {
                // Parent already closed stdin before sending AUTH — exit immediately.
                exit(0)
            }
            break
        }
        if ch == 0x0A { // '\n'
            break
        }
        bytes.append(ch)
        if bytes.count >= 512 {
            break
        }
    }
    guard let line = String(bytes: bytes, encoding: .utf8)?.trimmingCharacters(in: .whitespacesAndNewlines),
          line.hasPrefix("AUTH ") else {
        return nil
    }
    let tok = String(line.dropFirst(5)).trimmingCharacters(in: .whitespacesAndNewlines)
    return tok.isEmpty ? nil : tok
}

private func _dwStartParentDeathWatchdog(hub: _DWHardenedWebSocketHub) {
    let initialPpid = getppid()
    let watchdogQueue = DispatchQueue(label: "dw.swiftui.watchdog")

    // 1. Watch stdin for EOF (fires instantaneously when dotwork-server drops or crashes).
    if isatty(STDIN_FILENO) == 0 {
        let src = DispatchSource.makeReadSource(fileDescriptor: STDIN_FILENO, queue: watchdogQueue)
        src.setEventHandler {
            var buf = [UInt8](repeating: 0, count: 64)
            let n = Darwin.read(STDIN_FILENO, &buf, buf.count)
            if n <= 0 {
                hub.stop()
                exit(0)
            }
        }
        src.resume()
        _dwWatchdogKeepAlive.append(src)
    }

    // 2. Fallback parent-PID check (handles reparenting to PID 1 if stdin was redirected).
    let timer = DispatchSource.makeTimerSource(queue: watchdogQueue)
    timer.schedule(deadline: .now() + 1.0, repeating: 1.0)
    timer.setEventHandler {
        if getppid() != initialPpid {
            hub.stop()
            exit(0)
        }
    }
    timer.resume()
    _dwWatchdogKeepAlive.append(timer)
}

private var _dwWatchdogKeepAlive: [AnyObject] = []

@main
struct _DWStreamRunnerMain {
    static func main() {
        let app = NSApplication.shared
        app.setActivationPolicy(.prohibited)
        let portArg: UInt16 = CommandLine.arguments.count > 1 ? (UInt16(CommandLine.arguments[1]) ?? 0) : 0
        let authToken = _dwReadStdinAuthToken()
        do {
            let server = try _DWStreamRunnerServer(port: portArg, authToken: authToken)
            _dwStartParentDeathWatchdog(hub: server.hub)
            withExtendedLifetime(server) {
                app.run()
            }
        } catch {
            fputs("Runner startup error: \(error)\n", stderr)
            exit(1)
        }
    }
}
