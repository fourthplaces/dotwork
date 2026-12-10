import SwiftUI

// Pure Swift 6 native companion renderer for Dotwork's portable `engines/marker/` engine.
// 1:1 deterministic Mulberry32 port of Prism UI's `Marker` kernel (`highlight`, two-pass felt-pen
// `underline`, and uneven-pressure `circle` loop with non-overlapping ribbon reveals and `pace[]`).
// Zero WebView — renders directly via SwiftUI `Canvas` + `Path`, tinted live by `ThemeValues`
// and honoring `@Environment(\.accessibilityReduceMotion)`.

public enum PrismMarkerVariant: String, Sendable, CaseIterable {
    case highlight
    case underline
    case circle
}

public struct PrismMarkerRibbon: Sendable {
    public let fillPoints: [CGPoint]
    public let centerPoints: [CGPoint]
    public let brush: CGFloat
    public let s0: CGFloat
    public let s1: CGFloat
}

public struct PrismMarkerGeometry: Sendable {
    public let polygon: [CGPoint]?
    public let ribbons: [PrismMarkerRibbon]
    public let pace: [CGFloat]?
    public let durationSeconds: Double
}

public enum PrismMarkerKernel {
    public static func hashString(_ value: String) -> UInt32 {
        var h: UInt32 = 0x811c_9dc5
        for unit in value.utf16 {
            h ^= UInt32(unit)
            h = h &* 0x0100_0193
        }
        return h
    }

    private struct Mulberry32 {
        var state: UInt32
        mutating func next() -> Double {
            state = state &+ 0x6d2b_79f5
            var t = state
            t = (t ^ (t >> 15)) &* (t | 1)
            t ^= t &+ ((t ^ (t >> 7)) &* (t | 61))
            return Double(t ^ (t >> 14)) / 4_294_967_296.0
        }
        mutating func between(_ lo: Double, _ hi: Double) -> Double {
            lo + (hi - lo) * next()
        }
        mutating func around(_ value: Double, _ amount: Double) -> Double {
            value + amount * (2.0 * next() - 1.0)
        }
        mutating func aroundShare(_ value: Double, _ share: Double) -> Double {
            value * (1.0 + share * (2.0 * next() - 1.0))
        }
    }

    private static func clamp(_ v: Double, _ lo: Double, _ hi: Double) -> Double {
        min(hi, max(lo, v))
    }

    private static func lerp(_ a: Double, _ b: Double, _ t: Double) -> Double {
        a + (b - a) * t
    }

    private static func penWidth(_ width: Double, em: Double) -> Double {
        let pickedAt = 44.0
        return max(1.0, width * pickedAt * pow(em / pickedAt, 0.75))
    }

    public static func arcShare(_ points: [CGPoint]) -> [CGFloat] {
        guard !points.isEmpty else { return [] }
        var s: [CGFloat] = [0]
        var acc: CGFloat = 0
        for i in 1..<points.count {
            let a = points[i - 1]
            let b = points[i]
            acc += hypot(b.x - a.x, b.y - a.y)
            s.append(acc)
        }
        let total = acc > 0 ? acc : 1
        return s.map { $0 / total }
    }

    private static func taper(
        shares: [CGFloat],
        width: Double,
        start: Double,
        end: Double,
        press: (Double) -> Double = { _ in 1.0 }
    ) -> [Double] {
        shares.map { sh in
            let t = Double(sh)
            var env = 1.0
            if t < 0.35 {
                env *= 1.0 - start * pow(1.0 - t / 0.35, 1.4)
            }
            if t > 0.65 {
                env *= 1.0 - end * pow((t - 0.65) / 0.35, 1.4)
            }
            return max(0.3, (width / 2.0) * env * press(t))
        }
    }

    private static func buildRibbons(
        center: [CGPoint],
        halves: [Double],
        breaks: [Int]
    ) -> [PrismMarkerRibbon] {
        var left: [CGPoint] = []
        var right: [CGPoint] = []
        left.reserveCapacity(center.count)
        right.reserveCapacity(center.count)
        for i in 0..<center.count {
            let a = center[max(0, i - 1)]
            let b = center[min(center.count - 1, i + 1)]
            let c = center[i]
            let h = CGFloat(halves[i])
            let len = max(1e-4, hypot(b.x - a.x, b.y - a.y))
            let dx = (b.x - a.x) / len
            let dy = (b.y - a.y) / len
            left.append(CGPoint(x: c.x - dy * h, y: c.y + dx * h))
            right.append(CGPoint(x: c.x + dy * h, y: c.y - dx * h))
        }
        let shares = arcShare(center)
        let cuts = [0] + breaks.filter { $0 > 0 && $0 < center.count - 1 } + [center.count - 1]
        var out: [PrismMarkerRibbon] = []
        for j in 0..<(cuts.count - 1) {
            let i0 = cuts[j]
            let i1 = cuts[j + 1]
            let outline = Array(left[i0...i1]) + Array(right[i0...i1].reversed())
            let centerSlice = Array(center[i0...i1])
            let maxHalf = halves[i0...i1].max() ?? 1.0
            out.append(
                PrismMarkerRibbon(
                    fillPoints: outline,
                    centerPoints: centerSlice,
                    brush: CGFloat(maxHalf * 2.0 + 3.0),
                    s0: shares[i0],
                    s1: shares[i1]
                )
            )
        }
        return out
    }

    public static func samplePace(_ pace: [CGFloat]?, at t: CGFloat) -> CGFloat {
        let ct = min(1, max(0, t))
        guard let pace, pace.count >= 2 else { return ct }
        let scaled = ct * CGFloat(pace.count - 1)
        let i0 = Int(floor(scaled))
        let i1 = min(pace.count - 1, i0 + 1)
        let frac = scaled - CGFloat(i0)
        return pace[i0] + (pace[i1] - pace[i0]) * frac
    }

    public static func ribbonRevealFraction(
        _ ribbon: PrismMarkerRibbon,
        progress: CGFloat,
        pace: [CGFloat]?
    ) -> CGFloat {
        let drawn = samplePace(pace, at: progress)
        let span = max(1e-6, ribbon.s1 - ribbon.s0)
        return min(1, max(0, (drawn - ribbon.s0) / span))
    }

    public static func compute(
        variant: PrismMarkerVariant,
        box: CGRect,
        em: CGFloat,
        seed: String
    ) -> PrismMarkerGeometry {
        let e = Double(max(12, em))
        var rng = Mulberry32(state: hashString("\(variant.rawValue):\(seed)"))
        let left = Double(box.minX)
        let right = Double(box.maxX)
        let top = Double(box.minY)
        let bottom = Double(box.maxY)
        let inkLeft = left + e * 0.04
        let inkRight = right - e * 0.04
        let inkTop = top + e * 0.14
        let inkBottom = bottom - e * 0.14

        switch variant {
        case .highlight:
            let half = e * 0.6
            let cy = (top + bottom) / 2.0 + e * 0.04
            let x0 = left - e * rng.between(0.1, 0.22)
            let x1 = right + e * rng.between(0.12, 0.26)
            let tilt = e * rng.between(-0.05, 0.05)
            let slant = e * rng.between(0.08, 0.2)
            let width = x1 - x0
            let steps = max(2, Int(ceil(width / (e * 2.5))))
            var topPts: [CGPoint] = []
            var botPts: [CGPoint] = []
            for s in 0...steps {
                let u = Double(s) / Double(steps)
                let tx = x0 + width * u
                let ty = cy - half + tilt * (u - 0.5) + e * rng.between(-0.035, 0.035)
                let by = cy + half + tilt * (u - 0.5) + e * rng.between(-0.035, 0.035)
                topPts.append(CGPoint(x: tx, y: ty))
                botPts.append(CGPoint(x: tx, y: by))
            }
            topPts[0].x += CGFloat(slant)
            topPts[steps].x += CGFloat(slant * 0.3)
            botPts[steps].x -= CGFloat(slant * 0.7)
            return PrismMarkerGeometry(
                polygon: topPts + botPts.reversed(),
                ribbons: [],
                pace: nil,
                durationSeconds: 0.45
            )

        case .underline:
            let sw = penWidth(0.085, em: e)
            let overStart = rng.aroundShare(0.05, 0.3) * e
            let overEnd = rng.aroundShare(0.13, 0.3) * e
            let bendMiddle = rng.aroundShare(-0.025, 0.4) * e
            let bendEnd = rng.aroundShare(0.04, 0.4) * e
            let tilt = rng.around(0.02, 0.015) * e
            let returnLength = rng.around(0.77, 0.06)
            let returnDrift = rng.around(1.55, 0.3) * sw
            let xs = inkLeft - overStart
            let xe = inkRight + overEnd
            let length = max(4.0, xe - xs)
            let base = inkBottom + 0.04 * e + sw / 2.0

            func curveY(_ x: Double) -> Double {
                let u = clamp((x - xs) / length, -0.2, 1.2)
                var v = base - tilt * u - bendMiddle * sin(.pi * clamp(u, 0, 1))
                if u > 0.7 {
                    let q = (u - 0.7) / 0.3
                    v -= bendEnd * q * q
                }
                return v
            }

            var center: [CGPoint] = []
            for i in 0...60 {
                let x = xs + length * (Double(i) / 60.0)
                center.append(CGPoint(x: x, y: curveY(x)))
            }
            let radiusY = sw * 0.3
            let radiusX = max(sw * 0.8, e * 0.06)
            let turnY = curveY(xe) + radiusY
            for i in 1...10 {
                let a = -.pi / 2.0 + .pi * (Double(i) / 10.0)
                center.append(CGPoint(x: xe + radiusX * cos(a), y: turnY + radiusY * sin(a)))
            }
            let breakIdx = center.count - 1
            for i in 1...40 {
                let s = Double(i) / 40.0
                let x = xe - returnLength * length * s
                let y = curveY(x) + lerp(radiusY * 2.0, 0.0, min(1.0, s / 0.25)) + returnDrift * s
                center.append(CGPoint(x: x, y: y))
            }
            let halves = taper(shares: arcShare(center), width: sw, start: 0.25, end: 0.25)
            let clear = inkBottom + e * 0.03
            var lift = 0.0
            for (i, pt) in center.enumerated() {
                let h = halves[i]
                if Double(pt.x) > inkLeft - h && Double(pt.x) < inkRight + h {
                    lift = max(lift, clear - (Double(pt.y) - h))
                }
            }
            if lift > 0 {
                center = center.map { CGPoint(x: $0.x, y: $0.y + CGFloat(lift)) }
            }
            let lengthEm = (length + returnLength * length) / e
            let dur = 0.48 * clamp(sqrt(lengthEm / 5.0), 0.85, 2.0)
            return PrismMarkerGeometry(
                polygon: nil,
                ribbons: buildRibbons(center: center, halves: halves, breaks: [breakIdx]),
                pace: nil,
                durationSeconds: dur
            )

        case .circle:
            let deg = Double.pi / 180.0
            let sw = penWidth(0.075, em: e)
            let start = rng.around(236, 12) * deg
            let tail = rng.around(22, 6)
            let tiltDeg = rng.around(-2.5, 2) * deg
            let squash = clamp(rng.around(0.74, 0.03), 0.2, 0.92)
            let egg = rng.around(-0.27, 0.08)
            let lopsided = rng.around(-0.08, 0.06)
            let f1 = 1.2 + rng.next() * 1.5
            let f2 = 3.0 + rng.next() * 2.5
            let q1 = rng.next() * 6.3
            let q2 = rng.next() * 6.3
            let k1 = (rng.next() - 0.5) * 2.0
            let k2 = (rng.next() - 0.5) * 2.0

            let cx = (inkLeft + inkRight) / 2.0
            let cy = (inkTop + inkBottom) / 2.0
            let a = max(4.0, (inkRight - inkLeft) / 2.0)
            let b = max(4.0, (inkBottom - inkTop) / 2.0)
            let rx = a / sqrt(squash)
            let ry = b / sqrt(1.0 - squash)
            let sweep = (360.0 + tail) * deg
            let tilt = (tiltDeg >= 0 ? 1.0 : -1.0) * min(abs(tiltDeg), atan((b / 3.0) / max(a, 1.0)))

            func loopPoints(count: Int, pad: Double) -> [CGPoint] {
                var pts: [CGPoint] = []
                pts.reserveCapacity(count + 1)
                for i in 0...count {
                    let th = start - sweep * (Double(i) / Double(count))
                    let c = cos(th)
                    let s = sin(th)
                    let x = (rx + pad) * (1.0 + 0.3 * lopsided * c) * c
                    let y = (ry + pad) * (1.0 + 0.3 * egg * s) * s
                    pts.append(CGPoint(x: cx + x * cos(tilt) - y * sin(tilt), y: cy + x * sin(tilt) + y * cos(tilt)))
                }
                return pts
            }

            let halves = taper(shares: arcShare(loopPoints(count: 160, pad: 0)), width: sw, start: 0.85, end: 0.54) { t in
                max(0.1, 1.0 + 0.52 * 0.6 * (0.65 * sin(.pi * 2.0 * f1 * t + q1) + 0.35 * sin(.pi * 2.0 * f2 * t + q2)))
            }
            let margin = (halves.max() ?? 1.0) + e * 0.02
            var pad = 0.0
            while pad < e * 3.0 {
                let pts = loopPoints(count: 160, pad: pad)
                let clears = pts.allSatisfy { p in
                    Double(p.x) <= inkLeft - margin || Double(p.x) >= inkRight + margin
                        || Double(p.y) <= inkTop - margin || Double(p.y) >= inkBottom + margin
                }
                if clears { break }
                pad += e * 0.02
            }
            let center = loopPoints(count: 160, pad: pad)
            let breakIdx = Int(round((2.0 * .pi / sweep) * 160.0))
            var pace: [CGFloat] = []
            var prev = 0.0
            for i in 0...100 {
                let t = Double(i) / 100.0
                let wave = 0.13 * k1 * sin(.pi * 2.0 * t) + 0.06 * k2 * sin(.pi * 4.0 * t) + 0.08 * sin(.pi * 2.0 * t)
                prev = clamp(max(prev, t + 0.24 * wave), 0.0, 1.0)
                pace.append(CGFloat(prev))
            }
            pace[100] = 1.0
            return PrismMarkerGeometry(
                polygon: nil,
                ribbons: buildRibbons(center: center, halves: halves, breaks: [breakIdx]),
                pace: pace,
                durationSeconds: 0.85
            )
        }
    }
}

/// Native SwiftUI hand-drawn emphasis mark wrapping any text view (`highlight`, `underline`, `circle`).
public struct PrismMarker<Label: View>: View {
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    private let variant: PrismMarkerVariant
    private let color: Color
    private let seed: String
    private let fontSize: CGFloat
    private let reducedMotionOverride: Bool
    private let label: () -> Label

    @State private var progress: CGFloat = 0

    public init(
        variant: PrismMarkerVariant = .underline,
        color: Color,
        seed: String,
        fontSize: CGFloat = 20,
        reducedMotion: Bool = false,
        @ViewBuilder label: @escaping () -> Label
    ) {
        self.variant = variant
        self.color = color
        self.seed = seed
        self.fontSize = fontSize
        self.reducedMotionOverride = reducedMotion
        self.label = label
    }

    private var effectiveReduceMotion: Bool {
        reduceMotion || reducedMotionOverride
    }

    public var body: some View {
        label()
            .padding(.horizontal, variant == .circle ? 8 : 3)
            .padding(.vertical, variant == .circle ? 4 : 2)
            .background {
                PrismMarkerCanvas(
                    variant: variant,
                    color: color,
                    seed: seed,
                    fontSize: fontSize,
                    progress: effectiveReduceMotion ? 1.0 : progress
                )
            }
            .onAppear {
                if effectiveReduceMotion {
                    progress = 1.0
                } else {
                    progress = 0.0
                    let dur = variant == .circle ? 0.85 : (variant == .underline ? 0.52 : 0.45)
                    withAnimation(.timingCurve(0.4, 0.0, 0.2, 1.0, duration: dur)) {
                        progress = 1.0
                    }
                }
            }
    }
}

private struct PrismMarkerCanvas: View, @MainActor Animatable {
    let variant: PrismMarkerVariant
    let color: Color
    let seed: String
    let fontSize: CGFloat
    var progress: CGFloat

    nonisolated var animatableData: CGFloat {
        get { progress }
        set { progress = newValue }
    }

    var body: some View {
        Canvas { ctx, size in
            let padX: CGFloat = variant == .circle ? 12 : 4
            let padY: CGFloat = variant == .circle ? 8 : 4
            let box = CGRect(
                x: padX,
                y: padY,
                width: max(12, size.width - padX * 2),
                height: max(12, size.height - padY * 2)
            )
            let geom = PrismMarkerKernel.compute(variant: variant, box: box, em: fontSize, seed: seed)

            if let poly = geom.polygon, poly.count >= 3 {
                var clipRect = CGRect(origin: .zero, size: size)
                clipRect.size.width *= min(1, max(0, progress))
                var sub = ctx
                sub.clip(to: Path(clipRect))
                var p = Path()
                p.addLines(poly)
                p.closeSubpath()
                sub.fill(p, with: .color(color))
                return
            }

            for ribbon in geom.ribbons {
                let rev = PrismMarkerKernel.ribbonRevealFraction(ribbon, progress: progress, pace: geom.pace)
                guard rev > 0.001, ribbon.fillPoints.count >= 3, ribbon.centerPoints.count >= 2 else { continue }
                var fillPath = Path()
                fillPath.addLines(ribbon.fillPoints)
                fillPath.closeSubpath()

                if rev >= 0.999 {
                    ctx.fill(fillPath, with: .color(color))
                } else {
                    // Non-overlapping ribbon reveal via transparency layer + destinationIn centerline mask
                    ctx.drawLayer { layer in
                        layer.fill(fillPath, with: .color(color))
                        layer.blendMode = .destinationIn
                        var strokePath = Path()
                        let shares = PrismMarkerKernel.arcShare(ribbon.centerPoints)
                        strokePath.move(to: ribbon.centerPoints[0])
                        for i in 1..<ribbon.centerPoints.count {
                            let prevS = shares[i - 1]
                            let curS = shares[i]
                            let a = ribbon.centerPoints[i - 1]
                            let b = ribbon.centerPoints[i]
                            if curS <= rev {
                                strokePath.addLine(to: b)
                            } else {
                                let local = min(1, max(0, (rev - prevS) / max(1e-6, curS - prevS)))
                                strokePath.addLine(to: CGPoint(x: a.x + (b.x - a.x) * local, y: a.y + (b.y - a.y) * local))
                                break
                            }
                        }
                        layer.stroke(
                            strokePath,
                            with: .color(.black),
                            style: StrokeStyle(lineWidth: ribbon.brush, lineCap: .round, lineJoin: .round)
                        )
                    }
                }
            }
        }
        .padding(variant == .circle ? -12 : -4)
        .allowsHitTesting(false)
    }
}
