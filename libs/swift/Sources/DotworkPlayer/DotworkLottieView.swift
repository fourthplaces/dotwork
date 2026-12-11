import Foundation
import SwiftUI

#if canImport(Lottie)
import Lottie
#endif

/// Configuration snapshot passed to a registered native Lottie renderer (such as `lottie-ios`)
/// or to `DotworkLottieView`'s built-in Bodymovin SwiftUI Canvas fallback.
public struct DotworkLottieConfiguration: Equatable, Sendable {
    public let name: String
    public let playing: Bool
    public let progress: Double?
    public let speed: Double
    public let loopMode: String
    public let direction: String
    public let marker: String?
    public let fit: String
    public let colorHex: String?
    public let colorSlots: [String: String]

    public init(
        name: String,
        playing: Bool = true,
        progress: Double? = nil,
        speed: Double = 1.0,
        loopMode: String = "loop",
        direction: String = "forward",
        marker: String? = nil,
        fit: String = "contain",
        colorHex: String? = nil,
        colorSlots: [String: String] = [:]
    ) {
        self.name = name
        self.playing = playing
        self.progress = progress
        self.speed = speed
        self.loopMode = loopMode
        self.direction = direction
        self.marker = marker
        self.fit = fit
        self.colorHex = colorHex
        self.colorSlots = colorSlots
    }
}

/// Optional host-app pluggable Lottie renderer hook so apps linking both `DotworkPlayer` and
/// `lottie-ios` (`Lottie`) can bind `LottieView` + `ColorValueProvider` in one line at app launch.
public enum DotworkLottieRuntime {
    public typealias CustomRenderer = @MainActor @Sendable (DotworkLottieConfiguration, Bundle) -> AnyView

    @MainActor
    private static var customRenderer: CustomRenderer?

    @MainActor
    public static func registerRenderer(_ renderer: CustomRenderer?) {
        customRenderer = renderer
    }

    @MainActor
    internal static func currentRenderer() -> CustomRenderer? {
        customRenderer
    }
}

/// Idiomatic SwiftUI view for `target custom/lottie` components mounted inside `target swiftui`.
///
/// Backed by native `lottie-ios` (`LottieView` + Core Animation + `ColorValueProvider`) whenever
/// `Lottie` is linked or registered via `DotworkLottieRuntime.registerRenderer(_:)`, and falls back
/// seamlessly to a pure SwiftUI `Canvas` Bodymovin vector player (zero `WebKit`) that loads baked
/// `<name>.json` assets from `bundle` or `DOTWORK_PREVIEW_RESOURCES_DIR`.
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

    // MARK: - Declarative Modifiers

    public func playing(_ isPlaying: Bool) -> DotworkLottieView {
        var copy = self
        copy.playing = isPlaying
        return copy
    }

    public func progress(_ value: Double?) -> DotworkLottieView {
        var copy = self
        copy.progress = value
        return copy
    }

    public func speed(_ multiplier: Double) -> DotworkLottieView {
        var copy = self
        copy.speed = multiplier
        return copy
    }

    public func loopMode(_ mode: String) -> DotworkLottieView {
        var copy = self
        copy.loopMode = mode
        return copy
    }

    public func direction(_ dir: String) -> DotworkLottieView {
        var copy = self
        copy.direction = dir
        return copy
    }

    public func marker(_ name: String?) -> DotworkLottieView {
        var copy = self
        copy.marker = name
        return copy
    }

    public func fit(_ mode: String) -> DotworkLottieView {
        var copy = self
        copy.fit = mode
        return copy
    }

    public func colorSlot(_ match: String, color hex: String) -> DotworkLottieView {
        var copy = self
        copy.colorSlots[match] = hex
        return copy
    }

    private var configuration: DotworkLottieConfiguration {
        DotworkLottieConfiguration(
            name: name,
            playing: playing,
            progress: progress,
            speed: speed,
            loopMode: loopMode,
            direction: direction,
            marker: marker,
            fit: fit,
            colorHex: tintHex,
            colorSlots: colorSlots
        )
    }

    public var body: some View {
        if let custom = DotworkLottieRuntime.currentRenderer() {
            custom(configuration, bundle)
        } else {
            #if canImport(Lottie)
            DotworkNativeLottieIOSView(config: configuration, bundle: bundle, tintColor: tintColor)
            #else
            DotworkBodymovinCanvasView(config: configuration, bundle: bundle, tintColor: tintColor)
            #endif
        }
    }
}

#if canImport(Lottie)
private struct DotworkNativeLottieIOSView: View {
    let config: DotworkLottieConfiguration
    let bundle: Bundle
    let tintColor: Color?

    private var effectiveSpeed: Double {
        let mag = max(0.05, abs(config.speed))
        return config.direction.lowercased() == "reverse" ? -mag : mag
    }

    private var effectiveLoopMode: LottieLoopMode {
        switch config.loopMode.lowercased() {
        case "once": return .playOnce
        case "bounce", "pingpong": return .autoReverse
        default: return .loop
        }
    }

    var body: some View {
        let base = LottieView(animation: loadLottieAnimation())
            .configure { animationView in
                animationView.contentMode = contentModeForFit(config.fit)
                for (slotKey, hex) in config.colorSlots {
                    let rgba = DotworkBodymovinParser.parseHex(hex)
                    let provider = ColorValueProvider(
                        LottieColor(r: rgba.r, g: rgba.g, b: rgba.b, a: rgba.a)
                    )
                    let keypath = slotKey == "*"
                        ? AnimationKeypath(keypath: "**.Color")
                        : AnimationKeypath(keypath: "**.\(slotKey).**.Color")
                    animationView.setValueProvider(provider, keypath: keypath)
                }
                if let hex = config.colorHex {
                    let rgba = DotworkBodymovinParser.parseHex(hex)
                    let provider = ColorValueProvider(
                        LottieColor(r: rgba.r, g: rgba.g, b: rgba.b, a: rgba.a)
                    )
                    animationView.setValueProvider(provider, keypath: AnimationKeypath(keypath: "**.Color"))
                }
            }
            .animationSpeed(effectiveSpeed)

        Group {
            if let prog = config.progress, !config.playing {
                base.currentProgress(prog)
            } else if config.playing {
                base.playing(loopMode: effectiveLoopMode)
            } else {
                base.paused()
            }
        }
        .accessibilityLabel("DotworkLottieView:\(config.name)")
    }

    private func loadLottieAnimation() -> LottieAnimation? {
        if let envDir = ProcessInfo.processInfo.environment["DOTWORK_PREVIEW_RESOURCES_DIR"], !envDir.isEmpty {
            let url = URL(fileURLWithPath: envDir).appendingPathComponent("\(config.name).json")
            if let data = try? Data(contentsOf: url),
               let anim = try? JSONDecoder().decode(LottieAnimation.self, from: data)
            {
                return anim
            }
        }
        return LottieAnimation.named(config.name, bundle: bundle)
    }

    private func contentModeForFit(_ fit: String) -> LottieContentMode {
        switch fit.lowercased() {
        case "cover": return .scaleAspectFill
        case "fill": return .scaleToFill
        default: return .scaleAspectFit
        }
    }
}
#endif

// MARK: - Pure SwiftUI Bodymovin Canvas Renderer (Zero-Dependency Fallback)

public struct DotworkBodymovinDocument: Sendable {
    public let width: Double
    public let height: Double
    public let fps: Double
    public let inFrame: Double
    public let outFrame: Double
    public let layers: [DotworkBodymovinLayer]

    public var durationSeconds: Double {
        max(0.05, (outFrame - inFrame) / max(1.0, fps))
    }
}

public struct DotworkBodymovinLayer: Sendable {
    public let name: String
    public let hidden: Bool
    public let inFrame: Double
    public let outFrame: Double
    public let position: DotworkBodymovinAnimVec
    public let scale: DotworkBodymovinAnimVec
    public let rotation: DotworkBodymovinAnimScalar
    public let opacity: DotworkBodymovinAnimScalar
    public let shapes: [DotworkBodymovinShape]
}

public struct DotworkBodymovinKeyframe: Sendable {
    public let t: Double
    public let s: [Double]
    public let e: [Double]?
}

public struct DotworkBodymovinAnimVec: Sendable {
    public let staticValue: [Double]
    public let keyframes: [DotworkBodymovinKeyframe]

    public func eval(at frame: Double, fallback: [Double]) -> [Double] {
        if keyframes.isEmpty {
            return staticValue.isEmpty ? fallback : staticValue
        }
        if frame <= keyframes[0].t { return keyframes[0].s }
        for i in 0..<(keyframes.count - 1) {
            let kf = keyframes[i]
            let nxt = keyframes[i + 1]
            if frame >= kf.t && frame <= nxt.t {
                let span = max(0.0001, nxt.t - kf.t)
                let u = min(max((frame - kf.t) / span, 0), 1)
                let smooth = u * u * (3 - 2 * u)
                let endVals = kf.e ?? nxt.s
                let count = max(kf.s.count, endVals.count)
                return (0..<count).map { idx in
                    let a = idx < kf.s.count ? kf.s[idx] : 0
                    let b = idx < endVals.count ? endVals[idx] : a
                    return a + (b - a) * smooth
                }
            }
        }
        return keyframes.last?.s ?? fallback
    }
}

public struct DotworkBodymovinAnimScalar: Sendable {
    public let staticValue: Double
    public let keyframes: [DotworkBodymovinKeyframe]

    public func eval(at frame: Double) -> Double {
        if keyframes.isEmpty { return staticValue }
        if frame <= keyframes[0].t { return keyframes[0].s.first ?? staticValue }
        for i in 0..<(keyframes.count - 1) {
            let kf = keyframes[i]
            let nxt = keyframes[i + 1]
            if frame >= kf.t && frame <= nxt.t {
                let span = max(0.0001, nxt.t - kf.t)
                let u = min(max((frame - kf.t) / span, 0), 1)
                let smooth = u * u * (3 - 2 * u)
                let a = kf.s.first ?? staticValue
                let b = (kf.e ?? nxt.s).first ?? a
                return a + (b - a) * smooth
            }
        }
        return keyframes.last?.s.first ?? staticValue
    }
}

public struct DotworkBodymovinRGBA: Sendable {
    public let r: Double
    public let g: Double
    public let b: Double
    public let a: Double

    public var color: Color {
        Color(red: r, green: g, blue: b, opacity: a)
    }
}

public struct DotworkBodymovinShape: Sendable {
    public enum Geometry: Sendable {
        case rect(w: Double, h: Double, r: Double)
        case ellipse(w: Double, h: Double)
        case polystar(isStar: Bool, points: Int, outerR: Double, innerR: Double)
        case bezier(closed: Bool, vertices: [(Double, Double)], inT: [(Double, Double)], outT: [(Double, Double)])
    }

    public let geometry: Geometry
    public let fill: DotworkBodymovinRGBA?
    public let stroke: DotworkBodymovinRGBA?
    public let strokeWidth: Double
    public let trimStart: DotworkBodymovinAnimScalar?
    public let trimEnd: DotworkBodymovinAnimScalar?
    public let trimOffset: DotworkBodymovinAnimScalar?
}

public enum DotworkBodymovinParser {
    public static func load(name: String, bundle: Bundle) -> DotworkBodymovinDocument? {
        if let data = loadData(name: name, bundle: bundle) {
            return parse(data: data)
        }
        return nil
    }

    public static func loadData(name: String, bundle: Bundle) -> Data? {
        if let envDir = ProcessInfo.processInfo.environment["DOTWORK_PREVIEW_RESOURCES_DIR"], !envDir.isEmpty {
            let url = URL(fileURLWithPath: envDir).appendingPathComponent("\(name).json")
            if let data = try? Data(contentsOf: url) {
                return data
            }
        }
        let stem = name.hasSuffix(".json") ? String(name.dropLast(5)) : name
        if let url = bundle.url(forResource: stem, withExtension: "json"),
           let data = try? Data(contentsOf: url)
        {
            return data
        }
        if let url = bundle.url(forResource: stem, withExtension: "json", subdirectory: "Resources"),
           let data = try? Data(contentsOf: url)
        {
            return data
        }
        return nil
    }

    public static func parse(data: Data) -> DotworkBodymovinDocument? {
        guard let root = (try? JSONSerialization.jsonObject(with: data)) as? [String: Any] else {
            return nil
        }
        let w = doubleVal(root["w"], 512)
        let h = doubleVal(root["h"], 512)
        let fps = max(1, doubleVal(root["fr"], 60))
        let ip = doubleVal(root["ip"], 0)
        let op = max(ip + 1, doubleVal(root["op"], 120))
        let rawLayers = root["layers"] as? [[String: Any]] ?? []
        let layers: [DotworkBodymovinLayer] = rawLayers.compactMap { l in
            guard intVal(l["ty"], -1) == 4 else { return nil }
            let nm = l["nm"] as? String ?? "Layer"
            let hd = (l["hd"] as? Bool) ?? false
            let lip = doubleVal(l["ip"], ip)
            let lop = doubleVal(l["op"], op)
            let ks = l["ks"] as? [String: Any] ?? [:]
            let pos = parseAnimVec(ks["p"], fallback: [w * 0.5, h * 0.5, 0])
            let scale = parseAnimVec(ks["s"], fallback: [100, 100, 100])
            let rot = parseAnimScalar(ks["r"], fallback: 0)
            let opa = parseAnimScalar(ks["o"], fallback: 100)
            let rawShapes = l["shapes"] as? [[String: Any]] ?? []
            var shapes: [DotworkBodymovinShape] = []
            for group in rawShapes {
                if (group["ty"] as? String) == "gr", let items = group["it"] as? [[String: Any]] {
                    if let s = parseShapeGroup(items) { shapes.append(s) }
                }
            }
            return DotworkBodymovinLayer(
                name: nm,
                hidden: hd,
                inFrame: lip,
                outFrame: lop,
                position: pos,
                scale: scale,
                rotation: rot,
                opacity: opa,
                shapes: shapes
            )
        }
        return DotworkBodymovinDocument(
            width: w,
            height: h,
            fps: fps,
            inFrame: ip,
            outFrame: op,
            layers: layers
        )
    }

    public static func parseHex(_ raw: String) -> DotworkBodymovinRGBA {
        let s = raw.trimmingCharacters(in: CharacterSet.alphanumerics.inverted)
        guard let n = UInt64(s, radix: 16) else {
            return DotworkBodymovinRGBA(r: 0.32, g: 1.0, b: 0.85, a: 1.0)
        }
        if s.count == 8 {
            return DotworkBodymovinRGBA(
                r: Double((n >> 24) & 0xFF) / 255.0,
                g: Double((n >> 16) & 0xFF) / 255.0,
                b: Double((n >> 8) & 0xFF) / 255.0,
                a: Double(n & 0xFF) / 255.0
            )
        }
        return DotworkBodymovinRGBA(
            r: Double((n >> 16) & 0xFF) / 255.0,
            g: Double((n >> 8) & 0xFF) / 255.0,
            b: Double(n & 0xFF) / 255.0,
            a: 1.0
        )
    }

    private static func parseShapeGroup(_ items: [[String: Any]]) -> DotworkBodymovinShape? {
        var geom: DotworkBodymovinShape.Geometry?
        var fill: DotworkBodymovinRGBA?
        var stroke: DotworkBodymovinRGBA?
        var strokeW: Double = 0
        var trimS: DotworkBodymovinAnimScalar?
        var trimE: DotworkBodymovinAnimScalar?
        var trimO: DotworkBodymovinAnimScalar?

        for it in items {
            let ty = it["ty"] as? String ?? ""
            switch ty {
            case "rc":
                let sz = staticVec(it["s"], fallback: [100, 100])
                let r = staticScalar(it["r"], fallback: 0)
                geom = .rect(w: sz[0], h: sz[1], r: r)
            case "el":
                let sz = staticVec(it["s"], fallback: [100, 100])
                geom = .ellipse(w: sz[0], h: sz[1])
            case "sr":
                let sy = intVal(it["sy"], 1)
                let pt = max(3, Int(staticScalar(it["pt"], fallback: 5).rounded()))
                let orVal = staticScalar(it["or"], fallback: 40)
                let irVal = staticScalar(it["ir"], fallback: orVal * 0.46)
                geom = .polystar(isStar: sy == 1, points: pt, outerR: orVal, innerR: irVal)
            case "sh":
                if let ks = it["ks"] as? [String: Any], let k = ks["k"] as? [String: Any] {
                    let closed = (k["c"] as? Bool) ?? false
                    let vs = parsePairList(k["v"])
                    let ins = parsePairList(k["i"])
                    let outs = parsePairList(k["o"])
                    geom = .bezier(closed: closed, vertices: vs, inT: ins, outT: outs)
                }
            case "fl":
                let c = staticVec(it["c"], fallback: [0.5, 0.25, 0.9, 1.0])
                fill = DotworkBodymovinRGBA(
                    r: c[0],
                    g: c.count > 1 ? c[1] : 1,
                    b: c.count > 2 ? c[2] : 1,
                    a: c.count > 3 ? c[3] : 1
                )
            case "st":
                let c = staticVec(it["c"], fallback: [0.32, 1.0, 0.85, 1.0])
                stroke = DotworkBodymovinRGBA(
                    r: c[0],
                    g: c.count > 1 ? c[1] : 1,
                    b: c.count > 2 ? c[2] : 1,
                    a: c.count > 3 ? c[3] : 1
                )
                strokeW = staticScalar(it["w"], fallback: 4)
            case "tm":
                trimS = parseAnimScalar(it["s"], fallback: 0)
                trimE = parseAnimScalar(it["e"], fallback: 100)
                trimO = parseAnimScalar(it["o"], fallback: 0)
            default:
                break
            }
        }
        guard let finalGeom = geom else { return nil }
        return DotworkBodymovinShape(
            geometry: finalGeom,
            fill: fill,
            stroke: stroke,
            strokeWidth: strokeW,
            trimStart: trimS,
            trimEnd: trimE,
            trimOffset: trimO
        )
    }

    private static func parsePairList(_ raw: Any?) -> [(Double, Double)] {
        guard let arr = raw as? [[Any]] else { return [] }
        return arr.map { pair in
            (doubleVal(pair.first, 0), doubleVal(pair.count > 1 ? pair[1] : nil, 0))
        }
    }

    private static func parseAnimVec(_ raw: Any?, fallback: [Double]) -> DotworkBodymovinAnimVec {
        guard let dict = raw as? [String: Any] else {
            return DotworkBodymovinAnimVec(staticValue: fallback, keyframes: [])
        }
        if let kArr = dict["k"] as? [[String: Any]] {
            let kfs = kArr.map { kf in
                DotworkBodymovinKeyframe(
                    t: doubleVal(kf["t"], 0),
                    s: parseNumArray(kf["s"], fallback: fallback),
                    e: kf["e"] != nil ? parseNumArray(kf["e"], fallback: fallback) : nil
                )
            }
            return DotworkBodymovinAnimVec(staticValue: fallback, keyframes: kfs)
        }
        return DotworkBodymovinAnimVec(staticValue: parseNumArray(dict["k"], fallback: fallback), keyframes: [])
    }

    private static func parseAnimScalar(_ raw: Any?, fallback: Double) -> DotworkBodymovinAnimScalar {
        guard let dict = raw as? [String: Any] else {
            return DotworkBodymovinAnimScalar(staticValue: fallback, keyframes: [])
        }
        if let kArr = dict["k"] as? [[String: Any]] {
            let kfs = kArr.map { kf in
                DotworkBodymovinKeyframe(
                    t: doubleVal(kf["t"], 0),
                    s: parseNumArray(kf["s"], fallback: [fallback]),
                    e: kf["e"] != nil ? parseNumArray(kf["e"], fallback: [fallback]) : nil
                )
            }
            return DotworkBodymovinAnimScalar(staticValue: fallback, keyframes: kfs)
        }
        return DotworkBodymovinAnimScalar(staticValue: doubleVal(dict["k"], fallback), keyframes: [])
    }

    private static func staticVec(_ raw: Any?, fallback: [Double]) -> [Double] {
        guard let dict = raw as? [String: Any] else { return fallback }
        return parseNumArray(dict["k"], fallback: fallback)
    }

    private static func staticScalar(_ raw: Any?, fallback: Double) -> Double {
        guard let dict = raw as? [String: Any] else { return fallback }
        return doubleVal(dict["k"], fallback)
    }

    private static func parseNumArray(_ raw: Any?, fallback: [Double]) -> [Double] {
        if let nums = raw as? [NSNumber] {
            return nums.map { $0.doubleValue }
        }
        if let n = raw as? NSNumber {
            return [n.doubleValue]
        }
        return fallback
    }

    private static func doubleVal(_ raw: Any?, _ fallback: Double) -> Double {
        if let n = raw as? NSNumber { return n.doubleValue }
        if let s = raw as? String, let d = Double(s) { return d }
        return fallback
    }

    private static func intVal(_ raw: Any?, _ fallback: Int) -> Int {
        if let n = raw as? NSNumber { return n.intValue }
        return fallback
    }
}

private struct DotworkBodymovinCanvasView: View {
    let config: DotworkLottieConfiguration
    let bundle: Bundle
    let tintColor: Color?

    var body: some View {
        let doc = DotworkBodymovinParser.load(name: config.name, bundle: bundle)
        Group {
            if let doc {
                if config.playing && config.progress == nil {
                    TimelineView(.animation(minimumInterval: 1.0 / 60.0)) { timeline in
                        renderCanvas(doc: doc, date: timeline.date)
                    }
                } else {
                    renderCanvas(doc: doc, date: nil)
                }
            } else {
                ZStack {
                    Circle()
                        .strokeBorder(tintColor ?? .accentColor, lineWidth: 2)
                        .opacity(0.6)
                        .padding(4)
                    Text(config.name)
                        .font(.caption2.monospaced())
                        .foregroundStyle(.secondary)
                        .lineLimit(1)
                }
            }
        }
        .accessibilityLabel("DotworkLottieView:\(config.name)")
    }

    private func resolveFrame(doc: DotworkBodymovinDocument, date: Date?) -> Double {
        let span = max(1.0, doc.outFrame - doc.inFrame)
        if let p = config.progress, !config.playing {
            return doc.inFrame + min(max(p, 0), 1) * span
        }
        let elapsed = date?.timeIntervalSinceReferenceDate ?? 0
        let rawFrames = abs(elapsed * doc.fps * config.speed)
        let local: Double
        switch config.loopMode.lowercased() {
        case "once":
            local = min(span - 0.001, rawFrames)
        case "bounce", "pingpong":
            let cycle = span * 2
            let m = rawFrames.truncatingRemainder(dividingBy: cycle)
            local = m <= span ? m : cycle - m
        default:
            local = rawFrames.truncatingRemainder(dividingBy: span)
        }
        let rev = config.direction.lowercased() == "reverse" || config.speed < 0
        return rev ? (doc.outFrame - local) : (doc.inFrame + local)
    }

    private func renderCanvas(doc: DotworkBodymovinDocument, date: Date?) -> some View {
        let frame = resolveFrame(doc: doc, date: date)
        return Canvas { context, size in
            guard doc.width > 0, doc.height > 0, size.width > 0, size.height > 0 else { return }
            let sx: Double
            let sy: Double
            switch config.fit.lowercased() {
            case "cover":
                let sc = max(size.width / doc.width, size.height / doc.height)
                sx = sc; sy = sc
            case "fill":
                sx = size.width / doc.width
                sy = size.height / doc.height
            default:
                let sc = min(size.width / doc.width, size.height / doc.height)
                sx = sc; sy = sc
            }
            let ox = (size.width - doc.width * sx) * 0.5
            let oy = (size.height - doc.height * sy) * 0.5

            // Draw bottom-most Lottie layer first (reversed order)
            for layer in doc.layers.reversed() {
                if layer.hidden || frame < layer.inFrame || frame > layer.outFrame { continue }
                let pos = layer.position.eval(at: frame, fallback: [doc.width * 0.5, doc.height * 0.5])
                let sc = layer.scale.eval(at: frame, fallback: [100, 100])
                let rotDeg = layer.rotation.eval(at: frame)
                let opa = max(0, min(1, layer.opacity.eval(at: frame) / 100.0))
                if opa <= 0.001 { continue }

                let slotOverrideHex = config.colorSlots[layer.name] ?? config.colorSlots["*"] ?? config.colorHex
                let overrideColor = slotOverrideHex.map { DotworkBodymovinParser.parseHex($0).color } ?? tintColor

                context.drawLayer { layerCtx in
                    layerCtx.opacity = opa
                    layerCtx.translateBy(x: ox + pos[0] * sx, y: oy + pos[1] * sy)
                    layerCtx.scaleBy(x: sx * (sc[0] / 100.0), y: sy * ((sc.count > 1 ? sc[1] : sc[0]) / 100.0))
                    layerCtx.rotate(by: .degrees(rotDeg))

                    for shape in layer.shapes {
                        var path = buildPath(for: shape.geometry)
                        if let te = shape.trimEnd {
                            let sPct = (shape.trimStart?.eval(at: frame) ?? 0) / 100.0
                            let ePct = te.eval(at: frame) / 100.0
                            let lo = min(max(min(sPct, ePct), 0), 1)
                            let hi = min(max(max(sPct, ePct), 0), 1)
                            if let to = shape.trimOffset {
                                layerCtx.rotate(by: .degrees(to.eval(at: frame)))
                            }
                            path = path.trimmedPath(from: lo, to: hi)
                        }
                        if let fill = shape.fill {
                            layerCtx.fill(path, with: .color(overrideColor ?? fill.color))
                        }
                        if let stroke = shape.stroke, shape.strokeWidth > 0 {
                            layerCtx.stroke(
                                path,
                                with: .color(overrideColor ?? stroke.color),
                                style: StrokeStyle(lineWidth: shape.strokeWidth, lineCap: .round, lineJoin: .round)
                            )
                        }
                    }
                }
            }
        }
    }

    private func buildPath(for geom: DotworkBodymovinShape.Geometry) -> Path {
        switch geom {
        case .rect(let w, let h, let r):
            return Path(
                roundedRect: CGRect(x: -w * 0.5, y: -h * 0.5, width: w, height: h),
                cornerRadius: min(r, min(w, h) * 0.5)
            )
        case .ellipse(let w, let h):
            return Path(ellipseIn: CGRect(x: -w * 0.5, y: -h * 0.5, width: w, height: h))
        case .polystar(let isStar, let points, let outerR, let innerR):
            var p = Path()
            let total = isStar ? points * 2 : points
            for i in 0..<total {
                let angle = -Double.pi * 0.5 + (Double(i) * 2.0 * Double.pi / Double(total))
                let r = (isStar && i % 2 == 1) ? innerR : outerR
                let pt = CGPoint(x: cos(angle) * r, y: sin(angle) * r)
                if i == 0 { p.move(to: pt) } else { p.addLine(to: pt) }
            }
            p.closeSubpath()
            return p
        case .bezier(let closed, let verts, let ins, let outs):
            var p = Path()
            guard !verts.isEmpty else { return p }
            p.move(to: CGPoint(x: verts[0].0, y: verts[0].1))
            let segCount = closed ? verts.count : verts.count - 1
            for i in 0..<segCount {
                let next = (i + 1) % verts.count
                let v0 = verts[i]
                let v1 = verts[next]
                let o0 = i < outs.count ? outs[i] : (0.0, 0.0)
                let i1 = next < ins.count ? ins[next] : (0.0, 0.0)
                let c1 = CGPoint(x: v0.0 + o0.0, y: v0.1 + o0.1)
                let c2 = CGPoint(x: v1.0 + i1.0, y: v1.1 + i1.1)
                p.addCurve(to: CGPoint(x: v1.0, y: v1.1), control1: c1, control2: c2)
            }
            if closed { p.closeSubpath() }
            return p
        }
    }
}
