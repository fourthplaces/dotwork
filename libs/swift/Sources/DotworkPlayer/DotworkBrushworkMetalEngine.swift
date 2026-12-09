import Foundation
import simd

/// Pure-native Swift + SIMD Brushwork choreography & brushstroke instance generator for Apple Metal.
///
/// Feeds 32-byte instanced brushstroke buffers directly into `DotworkPortableGpuRenderer` running
/// the single-source Naga-compiled MSL shaders (`brushwork_strokes.wgsl` + `brushwork_present.wgsl`)
/// embedded inside every `dotwork/brushwork` `.dotwork` bundle. Zero `WebKit`, zero runtime shader translation.
public final class DotworkBrushworkMetalEngine: @unchecked Sendable {
    public static let instanceStrideBytes = 32

    public struct BrushworkFrameOutput: Sendable {
        public let instanceBytes: Data
        public let instanceCount: Int
        public let paramsUniforms: Data
        public let sceneIndex: Int
        public let sceneName: String
    }

    private struct SwingMotion {
        let partIndex: Int // -1 means whole entity
        let aboutX: Float
        let aboutY: Float
        let angle: Float
        let duration: Float
        let phase: Float
        let lag: Float
    }

    private struct RunMotion {
        let byX: Float
        let byY: Float
        let speed: Float
        let round: Bool
    }

    private struct SwirlMotion {
        let atX: Float
        let atY: Float
        let size: Float
        let speed: Float
        let reach: Float
    }

    private struct PaintedCloud {
        let width: Float
        let height: Float
        let aspect: Float
        let count: Int
        let ux: [Float]      // normalized [-0.5..0.5]
        let uy: [Float]      // normalized [-0.5*aspect..0.5*aspect]
        let r: [UInt8]
        let g: [UInt8]
        let b: [UInt8]
        let a: [UInt8]
        let part: [Int16]
        let angleByte: [UInt8]
        let elongByte: [UInt8]
        let sizeScale: [Float]
        let seedByte: [UInt8]
    }

    private struct EntityForm {
        let paintingKey: String
        let swings: [SwingMotion]
        let runs: RunMotion?
        let swirls: [SwirlMotion]
        let hasWavePath: Bool
        let waveSpeed: Float
    }

    private struct EntityDef {
        let id: String
        let density: Float
        let brushScale: Float
        let forms: [String: EntityForm]
    }

    private struct SceneHold {
        let entityId: String
        let formName: String
        let atX: Float
        let atY: Float
        let size: Float
        let depth: Float
        let alpha: Float
    }

    private struct SceneDef {
        let name: String
        let groundRGB: SIMD3<Float>
        let holds: [SceneHold] // sorted back-to-front (largest depth first)
    }

    private struct InstanceRecord {
        var p0x: Float
        var p0y: Float
        var p1x: Float
        var p1y: Float
        var radius: Float
        var depth: Float
        var r: UInt8
        var g: UInt8
        var b: UInt8
        var a: UInt8
        var elong: UInt8
        var angle: UInt8
        var seed: UInt8
        var focus: UInt8
    }

    private let paintings: [String: PaintedCloud]
    private let entities: [String: EntityDef]
    private let scenes: [SceneDef]
    private let defaultGround: SIMD3<Float>
    private let maxInstances: Int

    private var prevPositions: [String: [SIMD2<Float>]] = [:]
    private var currentScenePos: Float = 0
    private var targetSceneIndex: Int = 0
    private var lastSceneId: String?

    public var sceneNames: [String] { scenes.map(\.name) }
    public var totalPaintingDots: Int { paintings.values.reduce(0) { $0 + $1.count } }

    public init(bookData: Data, maxInstances: Int = 65_536) throws {
        guard let root = try JSONSerialization.jsonObject(with: bookData) as? [String: Any] else {
            throw DotworkError.invalidBundle("Brushwork book.json is not a JSON object.")
        }
        self.maxInstances = max(1024, maxInstances)

        // Default ground color (deep starry midnight if book omits palette.ground).
        var ground = SIMD3<Float>(0.055, 0.071, 0.110)
        if let pal = root["palette"] as? [String: Any],
           let gHex = pal["ground"] as? String {
            ground = Self.parseHexColor(gHex)
        } else if let gHex = root["ground"] as? String {
            ground = Self.parseHexColor(gHex)
        }
        self.defaultGround = ground

        // 1. Decode all paintings into compact SoA arrays.
        var decodedPaintings: [String: PaintedCloud] = [:]
        var paintingParts: [String: [String]] = [:]
        if let rawPaintings = root["paintings"] as? [String: Any] {
            for (key, val) in rawPaintings {
                guard let pDict = val as? [String: Any],
                      let xs = pDict["x"] as? [NSNumber],
                      let ys = pDict["y"] as? [NSNumber],
                      !xs.isEmpty, xs.count == ys.count else { continue }
                let width = Float((pDict["width"] as? NSNumber)?.doubleValue ?? 640.0)
                let height = Float((pDict["height"] as? NSNumber)?.doubleValue ?? 480.0)
                let aspect = height / max(width, 1.0)
                let palHex = (pDict["palette"] as? [String]) ?? ["#e2e8f0"]
                let palRGB = palHex.map(Self.parseHexColor)
                let cs = pDict["c"] as? [NSNumber]
                let ps = pDict["p"] as? [NSNumber]
                let angles = pDict["a"] as? [NSNumber]
                let ws = pDict["w"] as? [NSNumber]
                let rls = pDict["rl"] as? [NSNumber]
                let partsList = (pDict["parts"] as? [String]) ?? []
                paintingParts[key] = partsList

                let n = xs.count
                var ux = [Float](repeating: 0, count: n)
                var uy = [Float](repeating: 0, count: n)
                var rArr = [UInt8](repeating: 255, count: n)
                var gArr = [UInt8](repeating: 255, count: n)
                var bArr = [UInt8](repeating: 255, count: n)
                var aArr = [UInt8](repeating: 235, count: n)
                var partArr = [Int16](repeating: 0, count: n)
                var angleArr = [UInt8](repeating: 0, count: n)
                var elongArr = [UInt8](repeating: 90, count: n)
                var sizeArr = [Float](repeating: 1.0, count: n)
                var seedArr = [UInt8](repeating: 0, count: n)

                for i in 0..<n {
                    ux[i] = xs[i].floatValue / max(width, 1.0) - 0.5
                    uy[i] = (ys[i].floatValue / max(height, 1.0) - 0.5) * aspect

                    let ci = min(max(0, cs?[i].intValue ?? 0), max(0, palRGB.count - 1))
                    let rgb = palRGB.isEmpty ? SIMD3<Float>(0.9, 0.9, 0.9) : palRGB[ci]
                    rArr[i] = UInt8(clamping: Int((rgb.x * 255.0).rounded()))
                    gArr[i] = UInt8(clamping: Int((rgb.y * 255.0).rounded()))
                    bArr[i] = UInt8(clamping: Int((rgb.z * 255.0).rounded()))

                    if let ps, i < ps.count {
                        partArr[i] = Int16(ps[i].intValue)
                    }
                    if let angles, i < angles.count {
                        let deg = angles[i].floatValue
                        let norm = (deg.truncatingRemainder(dividingBy: 180.0) + 180.0).truncatingRemainder(dividingBy: 180.0) / 180.0
                        angleArr[i] = UInt8(clamping: Int((norm * 255.0).rounded()))
                    }
                    if let rls, i < rls.count {
                        let rl = min(1.0, max(0.0, rls[i].floatValue / 28.0))
                        elongArr[i] = UInt8(clamping: Int((rl * 255.0).rounded()))
                    }
                    if let ws, i < ws.count {
                        let wv = ws[i].floatValue
                        sizeArr[i] = min(1.8, max(0.55, 0.65 + (wv / 160.0) * 0.7))
                    }
                    // Deterministic per-dot hash byte for bristle texture & wind stream stagger.
                    let h = UInt32(truncatingIfNeeded: i &* 2654435761)
                    seedArr[i] = UInt8((h >> 24) & 0xFF)
                    aArr[i] = 232
                }

                decodedPaintings[key] = PaintedCloud(
                    width: width,
                    height: height,
                    aspect: aspect,
                    count: n,
                    ux: ux,
                    uy: uy,
                    r: rArr,
                    g: gArr,
                    b: bArr,
                    a: aArr,
                    part: partArr,
                    angleByte: angleArr,
                    elongByte: elongArr,
                    sizeScale: sizeArr,
                    seedByte: seedArr
                )
            }
        }
        self.paintings = decodedPaintings

        // 2. Decode entities and their forms.
        var decodedEntities: [String: EntityDef] = [:]
        if let rawEntities = root["entities"] as? [String: Any] {
            for (eid, val) in rawEntities {
                guard let eDict = val as? [String: Any] else { continue }
                let density = Float((eDict["density"] as? NSNumber)?.doubleValue ?? 1.0)
                let brush = Float((eDict["brush"] as? NSNumber)?.doubleValue ?? 0.5)
                var forms: [String: EntityForm] = [:]
                if let rawForms = eDict["forms"] as? [String: Any] {
                    for (fname, fval) in rawForms {
                        guard let fDict = fval as? [String: Any] else { continue }
                        let paintingKey = (fDict["painting"] as? String) ?? ""
                        let pParts = paintingParts[paintingKey] ?? []

                        var swings: [SwingMotion] = []
                        if let rawSwings = fDict["swing"] as? [[String: Any]] {
                            for sw in rawSwings {
                                let about = (sw["about"] as? [NSNumber]) ?? []
                                let partName = sw["part"] as? String
                                let partIdx = partName.flatMap { pParts.firstIndex(of: $0) } ?? -1
                                swings.append(SwingMotion(
                                    partIndex: partIdx,
                                    aboutX: about.count > 0 ? about[0].floatValue : 0,
                                    aboutY: about.count > 1 ? about[1].floatValue : 0,
                                    angle: Float((sw["angle"] as? NSNumber)?.doubleValue ?? 0.05),
                                    duration: max(0.2, Float((sw["duration"] as? NSNumber)?.doubleValue ?? 2.5)),
                                    phase: Float((sw["phase"] as? NSNumber)?.doubleValue ?? 0),
                                    lag: Float((sw["lag"] as? NSNumber)?.doubleValue ?? 0)
                                ))
                            }
                        }

                        var runMotion: RunMotion?
                        if let rawRuns = fDict["runs"] as? [String: Any] {
                            let by = (rawRuns["by"] as? [NSNumber]) ?? []
                            runMotion = RunMotion(
                                byX: by.count > 0 ? by[0].floatValue : -1.0,
                                byY: by.count > 1 ? by[1].floatValue : 0.0,
                                speed: Float((rawRuns["speed"] as? NSNumber)?.doubleValue ?? 0.01),
                                round: (rawRuns["round"] as? Bool) ?? true
                            )
                        }

                        var swirls: [SwirlMotion] = []
                        var hasWavePath = false
                        var waveSpeed: Float = 0.25
                        if let rawArrows = fDict["arrows"] as? [[String: Any]] {
                            for ar in rawArrows {
                                let speed = Float((ar["speed"] as? NSNumber)?.doubleValue ?? 0.02)
                                let reach = Float((ar["reach"] as? NSNumber)?.doubleValue ?? 0.08)
                                if let sw = ar["swirl"] as? [String: Any] {
                                    let at = (sw["at"] as? [NSNumber]) ?? []
                                    swirls.append(SwirlMotion(
                                        atX: at.count > 0 ? at[0].floatValue : 0,
                                        atY: at.count > 1 ? at[1].floatValue : 0,
                                        size: Float((sw["size"] as? NSNumber)?.doubleValue ?? 0.16),
                                        speed: speed,
                                        reach: reach
                                    ))
                                } else if ar["path"] != nil {
                                    hasWavePath = true
                                    waveSpeed = max(0.05, abs(speed) * 14.0)
                                }
                            }
                        }

                        forms[fname] = EntityForm(
                            paintingKey: paintingKey,
                            swings: swings,
                            runs: runMotion,
                            swirls: swirls,
                            hasWavePath: hasWavePath,
                            waveSpeed: waveSpeed
                        )
                    }
                }
                decodedEntities[eid] = EntityDef(
                    id: eid,
                    density: density,
                    brushScale: brush,
                    forms: forms
                )
            }
        }
        self.entities = decodedEntities

        // 3. Decode scenes and sort holds back-to-front by depth.
        var decodedScenes: [SceneDef] = []
        if let rawScenes = root["scenes"] as? [[String: Any]] {
            for (idx, sc) in rawScenes.enumerated() {
                let name = (sc["name"] as? String) ?? "scene-\(idx)"
                let scGround = (sc["ground"] as? String).map(Self.parseHexColor) ?? ground
                var holds: [SceneHold] = []
                if let rawHolds = sc["holds"] as? [String: Any] {
                    for (eid, hval) in rawHolds {
                        guard let hDict = hval as? [String: Any] else { continue }
                        let at = (hDict["at"] as? [NSNumber]) ?? []
                        let formName = (hDict["as"] as? String) ?? "main"
                        let size = Float((hDict["size"] as? NSNumber)?.doubleValue ?? 1.0)
                        let depth = Float((hDict["depth"] as? NSNumber)?.doubleValue ?? 0.0)
                        let alpha = Float((hDict["alpha"] as? NSNumber)?.doubleValue ?? 1.0)
                        holds.append(SceneHold(
                            entityId: eid,
                            formName: formName,
                            atX: at.count > 0 ? at[0].floatValue : 0,
                            atY: at.count > 1 ? at[1].floatValue : 0,
                            size: size,
                            depth: depth,
                            alpha: alpha
                        ))
                    }
                }
                // Painter's order: farthest depth drawn first; stable tie-breaker puts sky/clouds/waves behind hero subjects.
                holds.sort { lhs, rhs in
                    if abs(lhs.depth - rhs.depth) > 1e-4 {
                        return lhs.depth > rhs.depth
                    }
                    return Self.layerOrder(lhs.entityId) < Self.layerOrder(rhs.entityId)
                }
                decodedScenes.append(SceneDef(name: name, groundRGB: scGround, holds: holds))
            }
        }
        self.scenes = decodedScenes
    }

    /// Evaluates one frame of the Brushwork book into 32-byte Metal brushstroke instances.
    public func step(
        time: Double,
        dt: Double,
        width: Double,
        height: Double,
        sceneId: String? = nil,
        storyboard: Double? = nil,
        calm: Bool = false
    ) -> BrushworkFrameOutput {
        let w = Float(max(1.0, width))
        let h = Float(max(1.0, height))
        let t = Float(calm ? time * 0.25 : time)

        guard !scenes.isEmpty else {
            return BrushworkFrameOutput(
                instanceBytes: Data(),
                instanceCount: 0,
                paramsUniforms: packParams(ground: defaultGround),
                sceneIndex: 0,
                sceneName: ""
            )
        }

        // Resolve continuous scene position from `storyboard` driver [0..1] OR discrete `sceneId`.
        let sceneFloat: Float
        if let sb = storyboard, scenes.count > 1 {
            let clamped = Float(min(1.0, max(0.0, sb)))
            sceneFloat = clamped * Float(scenes.count - 1)
            currentScenePos = sceneFloat
        } else {
            if let sid = sceneId, sid != lastSceneId {
                lastSceneId = sid
                if let idx = scenes.firstIndex(where: { $0.name == sid }) {
                    targetSceneIndex = idx
                }
            }
            let delta = Float(targetSceneIndex) - currentScenePos
            let rate = min(1.0, Float(max(0.001, dt)) * 3.5)
            currentScenePos = abs(delta) < 0.002 ? Float(targetSceneIndex) : (currentScenePos + delta * rate)
            sceneFloat = currentScenePos
        }

        let idxA = max(0, min(scenes.count - 1, Int(floor(sceneFloat))))
        let idxB = max(0, min(scenes.count - 1, idxA + 1))
        let rawBlend = max(0.0, min(1.0, sceneFloat - Float(idxA)))
        let blend = rawBlend * rawBlend * (3.0 - 2.0 * rawBlend) // smoothstep

        let sceneA = scenes[idxA]
        let sceneB = scenes[idxB]
        let ground = simd_mix(sceneA.groundRGB, sceneB.groundRGB, SIMD3<Float>(repeating: blend))

        // Union of holds across Scene A and Scene B so disappearing/appearing entities wind-morph smoothly.
        var holdMapA: [String: SceneHold] = [:]
        var holdMapB: [String: SceneHold] = [:]
        for h in sceneA.holds { holdMapA[h.entityId] = h }
        for h in sceneB.holds { holdMapB[h.entityId] = h }
        var orderedIds: [String] = sceneA.holds.map(\.entityId)
        for h in sceneB.holds where holdMapA[h.entityId] == nil {
            orderedIds.append(h.entityId)
        }
        orderedIds.sort { a, b in
            let da = holdMapA[a]?.depth ?? holdMapB[a]?.depth ?? 0
            let db = holdMapA[b]?.depth ?? holdMapB[b]?.depth ?? 0
            if abs(da - db) > 1e-4 { return da > db }
            return Self.layerOrder(a) < Self.layerOrder(b)
        }

        // Estimate total candidate dots so we never exceed `maxInstances` while preserving density balance.
        var totalDots = 0
        for eid in orderedIds {
            guard let ent = entities[eid] else { continue }
            let hA = holdMapA[eid]
            let hB = holdMapB[eid]
            let formName = (blend >= 0.5 ? (hB?.formName ?? hA?.formName) : (hA?.formName ?? hB?.formName)) ?? "main"
            if let form = ent.forms[formName] ?? ent.forms.values.first,
               let cloud = paintings[form.paintingKey] {
                totalDots += cloud.count
            }
        }
        let strideStep = max(1, Int(ceil(Double(totalDots) / Double(maxInstances))))

        let unit = min(w, h * (4.0 / 3.0))
        let cx = w * 0.5
        let cy = h * 0.5
        let baseRadius = max(1.6, unit / 260.0)

        var records: [InstanceRecord] = []
        records.reserveCapacity(min(totalDots / strideStep + 64, maxInstances))

        for eid in orderedIds {
            guard let ent = entities[eid] else { continue }
            let hA = holdMapA[eid]
            let hB = holdMapB[eid]

            let presence: Float
            let atX: Float
            let atY: Float
            let size: Float
            let depth: Float
            let formName: String
            let morphArc: Float

            if let a = hA, let b = hB {
                presence = simd_mix(a.alpha, b.alpha, blend)
                atX = simd_mix(a.atX, b.atX, blend)
                atY = simd_mix(a.atY, b.atY, blend)
                size = simd_mix(a.size, b.size, blend)
                depth = simd_mix(a.depth, b.depth, blend)
                formName = blend >= 0.5 ? b.formName : a.formName
                morphArc = a.formName != b.formName ? sin(blend * .pi) : 0
            } else if let a = hA {
                // Fading/blowing out into the wind during transition A -> B
                presence = a.alpha * (1.0 - blend)
                atX = a.atX
                atY = a.atY
                size = a.size
                depth = a.depth
                formName = a.formName
                morphArc = blend
            } else if let b = hB {
                // Gathering in from the wind during transition A -> B
                presence = b.alpha * blend
                atX = b.atX
                atY = b.atY
                size = b.size
                depth = b.depth
                formName = b.formName
                morphArc = 1.0 - blend
            } else {
                continue
            }

            if presence <= 0.008 { continue }
            guard let form = ent.forms[formName] ?? ent.forms.values.first,
                  let cloud = paintings[form.paintingKey] else { continue }

            let wholeSwing = form.swings.first { $0.partIndex < 0 }
            let partSwings = form.swings.filter { $0.partIndex >= 0 }
            let wholeAngle: Float = wholeSwing.map { sw in
                sin(t * (2.0 * .pi / sw.duration) + sw.phase) * sw.angle
            } ?? 0
            let cosWhole = cos(wholeAngle)
            let sinWhole = sin(wholeAngle)

            let entKey = "\(eid)::\(form.paintingKey)"
            let sampledCount = (cloud.count + strideStep - 1) / strideStep
            var prevArr = prevPositions[entKey]
            let hadPrev = prevArr != nil && prevArr!.count == sampledCount
            if !hadPrev {
                prevArr = [SIMD2<Float>](repeating: .zero, count: sampledCount)
            }

            let dotRadiusBase = baseRadius * max(0.85, min(2.4, 0.85 + ent.brushScale * 1.15)) * max(0.65, min(1.5, sqrt(size)))
            var sampleIdx = 0

            var i = 0
            while i < cloud.count && records.count < maxInstances {
                var lx = cloud.ux[i]
                var ly = cloud.uy[i]

                // 1. Per-part articulated swing (e.g. gull left & right wingbeats).
                if !partSwings.isEmpty {
                    let pi = Int(cloud.part[i])
                    for sw in partSwings where sw.partIndex == pi {
                        let dx = lx - sw.aboutX
                        let dy = ly - sw.aboutY
                        let dist = hypot(dx, dy)
                        let a = sin(t * (2.0 * .pi / sw.duration) + sw.phase - dist * sw.lag * 4.0) * sw.angle
                        let ca = cos(a)
                        let sa = sin(a)
                        lx = sw.aboutX + dx * ca - dy * sa
                        ly = sw.aboutY + dx * sa + dy * ca
                    }
                }

                // 2. Whole-entity swing (e.g. boat rocking gently on the swell).
                if let sw = wholeSwing {
                    let dx = lx - sw.aboutX
                    let dy = ly - sw.aboutY
                    lx = sw.aboutX + dx * cosWhole - dy * sinWhole
                    ly = sw.aboutY + dx * sinWhole + dy * cosWhole
                }

                // 3. Wrapping horizontal cloud drift (`runs`).
                if let runs = form.runs {
                    let shiftX = (t * runs.speed * runs.byX).truncatingRemainder(dividingBy: 1.0)
                    lx += shiftX
                    if runs.round {
                        if lx < -0.5 { lx += 1.0 }
                        if lx > 0.5 { lx -= 1.0 }
                    }
                    ly += (t * runs.speed * runs.byY).truncatingRemainder(dividingBy: cloud.aspect)
                }

                // 4. Parallax ocean wave swells (`arrows` path).
                if form.hasWavePath {
                    let wavePhase = lx * 7.2 + t * form.waveSpeed + depth * 3.1
                    ly += sin(wavePhase) * 0.018
                    lx += cos(wavePhase * 0.7) * 0.008
                }

                // 5. Starry sky swirl eddies (`arrows` swirl).
                if !form.swirls.isEmpty {
                    for sw in form.swirls {
                        let dx = lx - sw.atX
                        let dy = ly - sw.atY
                        let d = hypot(dx, dy)
                        if d < sw.size * 1.4 && d > 1e-4 {
                            let falloff = 1.0 - d / (sw.size * 1.4)
                            let theta = t * sw.speed * 18.0 * falloff
                            let ct = cos(theta)
                            let st = sin(theta)
                            lx = sw.atX + dx * ct - dy * st
                            ly = sw.atY + dx * st + dy * ct
                        }
                    }
                }

                // 6. Painterly wind-stream dispersion during scene morphs.
                let seedNorm = Float(cloud.seedByte[i]) / 255.0
                if morphArc > 0.001 {
                    let streamAngle = seedNorm * 6.2831853 + Float(i % 7) * 0.45
                    let swirlLift = morphArc * (0.14 + seedNorm * 0.22)
                    lx += cos(streamAngle + t * 0.7) * swirlLift
                    ly += sin(streamAngle * 1.3 - t * 0.5) * swirlLift * 0.65 - morphArc * 0.04
                }

                // Project normalized book coordinates into Metal pixel coordinates.
                let px = cx + (atX + lx * size) * unit
                let py = cy + (atY + ly * size) * unit

                let p0: SIMD2<Float>
                if hadPrev {
                    let old = prevArr![sampleIdx]
                    let distSq = simd_distance_squared(old, SIMD2<Float>(px, py))
                    // Guard against wrap-around streaks (e.g. cloud wrapping from left edge to right edge).
                    p0 = distSq > (unit * 0.08) * (unit * 0.08) ? SIMD2<Float>(px, py) : old
                } else {
                    p0 = SIMD2<Float>(px, py)
                }
                prevArr![sampleIdx] = SIMD2<Float>(px, py)

                let alphaF = (Float(cloud.a[i]) / 255.0) * presence
                let alphaByte = UInt8(clamping: Int((alphaF * 255.0).rounded()))
                let rad = dotRadiusBase * cloud.sizeScale[i]

                records.append(InstanceRecord(
                    p0x: p0.x,
                    p0y: p0.y,
                    p1x: px,
                    p1y: py,
                    radius: rad,
                    depth: depth,
                    r: cloud.r[i],
                    g: cloud.g[i],
                    b: cloud.b[i],
                    a: alphaByte,
                    elong: cloud.elongByte[i],
                    angle: cloud.angleByte[i],
                    seed: cloud.seedByte[i],
                    focus: 255
                ))

                sampleIdx += 1
                i += strideStep
            }

            prevPositions[entKey] = prevArr
        }

        let instData = records.withUnsafeBytes { Data($0) }
        let activeScene = blend >= 0.5 ? sceneB : sceneA
        let activeIdx = blend >= 0.5 ? idxB : idxA
        return BrushworkFrameOutput(
            instanceBytes: instData,
            instanceCount: records.count,
            paramsUniforms: packParams(ground: ground),
            sceneIndex: activeIdx,
            sceneName: activeScene.name
        )
    }

    private func packParams(ground: SIMD3<Float>) -> Data {
        // Matches WGSL BrushworkParams layout (32 bytes):
        //   ground_rgb: vec3<f32>, darker: f32,
        //   smaller: f32, dark_from: f32, dark_over: f32, glow: f32
        var floats: [Float] = [
            ground.x, ground.y, ground.z, 0.35,
            0.25, -0.25, 1.35, 0.12,
        ]
        return Data(bytes: &floats, count: floats.count * MemoryLayout<Float>.stride)
    }

    private static func layerOrder(_ id: String) -> Int {
        switch id {
        case "sky": return 0
        case "clouds": return 1
        case "wave_far": return 2
        case "wave_mid": return 3
        case "boat": return 4
        case "her": return 5
        case "wave_near": return 6
        default: return 4
        }
    }

    private static func parseHexColor(_ hex: String) -> SIMD3<Float> {
        let clean = hex.trimmingCharacters(in: .whitespacesAndNewlines).replacingOccurrences(of: "#", with: "")
        guard clean.count == 6, let val = UInt32(clean, radix: 16) else {
            return SIMD3<Float>(0.08, 0.10, 0.16)
        }
        let r = Float((val >> 16) & 0xFF) / 255.0
        let g = Float((val >> 8) & 0xFF) / 255.0
        let b = Float(val & 0xFF) / 255.0
        return SIMD3<Float>(r, g, b)
    }
}
