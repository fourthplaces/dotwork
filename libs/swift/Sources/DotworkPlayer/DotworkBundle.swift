import Compression
import Foundation

/// Runtime engine class declared by a `.dotwork` bundle.
public enum DotworkBundleKind: String, Sendable, Equatable, Codable {
    case skin
    case brushwork
    case portableGpu = "portable-gpu"
}

/// Decoded `portable-gpu` runtime specification embedded in a `runtimeClass == "portable-gpu"` `.dotwork` bundle.
public struct DotworkPortableGpuBundleSpec: Sendable {
    public let id: String
    public let title: String
    public let maxInstances: Int
    public let strideBytes: Int
    public let fixedStepSecs: Double
    public let seed: UInt32
    public let passes: [DotworkPortablePassDescriptor]
    public let scriptSource: String
    /// Optional lowered `.pc` scene JSON (`nodes`, `tokens`, `params`, `drivers`, `variants`)
    /// embedded when compiling a `portable-gpu` `.pc` component into a `.dotwork` bundle.
    public let initialSceneJSON: Data?

    public init(
        id: String,
        title: String,
        maxInstances: Int,
        strideBytes: Int,
        fixedStepSecs: Double,
        seed: UInt32,
        passes: [DotworkPortablePassDescriptor],
        scriptSource: String,
        initialSceneJSON: Data? = nil
    ) {
        self.id = id
        self.title = title
        self.maxInstances = maxInstances
        self.strideBytes = strideBytes
        self.fixedStepSecs = fixedStepSecs
        self.seed = seed
        self.passes = passes
        self.scriptSource = scriptSource
        self.initialSceneJSON = initialSceneJSON
    }
}

public struct DotworkBrushworkSceneDescriptor: Codable, Sendable, Equatable, Identifiable {
    public let id: String
    public let label: String
    public let index: Int

    public init(id: String, label: String, index: Int) {
        self.id = id
        self.label = label
        self.index = index
    }
}

public struct DotworkBrushworkCueDescriptor: Codable, Sendable, Equatable, Identifiable {
    public let id: String
    public let label: String
    public let scene: String?
    public let manner: String?

    public init(id: String, label: String, scene: String? = nil, manner: String? = nil) {
        self.id = id
        self.label = label
        self.scene = scene
        self.manner = manner
    }
}

public struct DotworkBrushworkDriverDescriptor: Codable, Sendable, Equatable, Identifiable {
    public let id: String
    public let label: String
    public let min: Double?
    public let max: Double?
    public let `default`: Double?

    public init(id: String, label: String, min: Double? = nil, max: Double? = nil, `default`: Double? = nil) {
        self.id = id
        self.label = label
        self.min = min
        self.max = max
        self.default = `default`
    }
}

public struct DotworkBrushworkEntityDescriptor: Codable, Sendable, Equatable, Identifiable {
    public let id: String
    public let label: String
    public let forms: [String]

    public init(id: String, label: String, forms: [String] = []) {
        self.id = id
        self.label = label
        self.forms = forms
    }
}

/// Public host-facing interface declared by a `kind: "brushwork"` `.dotwork` bundle.
public struct DotworkBrushworkInterface: Codable, Sendable, Equatable {
    public let title: String?
    public let scenes: [DotworkBrushworkSceneDescriptor]
    public let cues: [DotworkBrushworkCueDescriptor]
    public let drivers: [DotworkBrushworkDriverDescriptor]
    public let entities: [DotworkBrushworkEntityDescriptor]

    public init(
        title: String? = nil,
        scenes: [DotworkBrushworkSceneDescriptor] = [],
        cues: [DotworkBrushworkCueDescriptor] = [],
        drivers: [DotworkBrushworkDriverDescriptor] = [],
        entities: [DotworkBrushworkEntityDescriptor] = []
    ) {
        self.title = title
        self.scenes = scenes
        self.cues = cues
        self.drivers = drivers
        self.entities = entities
    }
}

/// Loads pure-data `.dotwork` bundles in either JSON or deterministic ZIP container format
/// with zero third-party dependencies.
public struct DotworkBundle: Sendable {
    public let bundleJSON: Data
    public let kind: DotworkBundleKind
    /// Declared bundle capabilities (e.g. `["brushwork-gpu"]` or `["brushwork-js"]`).
    public let capabilities: [String]
    public let posterData: Data?
    /// Optional portable ES2020 `behavior.js` script embedded in ZIP `.dotwork` bundles.
    public let behaviorJS: String?
    /// Canonical `book.json` payload for `kind == .brushwork` bundles.
    public let brushworkBookJSON: Data?
    /// Public host affordance descriptor (`scenes`, `cues`, `drivers`, `entities`) for Brushwork bundles.
    public let brushworkInterface: DotworkBrushworkInterface?
    /// Optional embedded minified Brushwork JS runtime (`runtime.js`) if shipped inside the archive.
    public let brushworkRuntimeJS: String?
    /// Decoded portable-GPU pass graph & `ScriptArtifact` JS for `kind == .portableGpu` bundles.
    public let portableGpuSpec: DotworkPortableGpuBundleSpec?
    private let entries: [String: Data]
    /// `baked.assets[key].chunk` for ZIP bundles, read once from `bundle.json` so canonical
    /// content-hashed entries (`assets/<hex>.<ext>`) resolve by asset key without re-parsing.
    internal let assetChunks: [String: String]

    public var allAssetKeys: [String] {
        entries.keys.sorted()
    }

    /// True when the bundle declares `brushwork-js` without `brushwork-gpu` (e.g. image-only
    /// Backplates with no painted holds) and therefore cannot run natively on Metal without dropping planes.
    public var requiresBrushworkJs: Bool {
        capabilities.contains("brushwork-js") && !capabilities.contains("brushwork-gpu")
    }

    public init(data: Data) throws {
        if Self.isZip(data) {
            let files = try Self.readZip(data)
            guard let manifest = files["bundle.json"] else {
                throw DotworkError.invalidBundle("ZIP .dotwork archive is missing bundle.json.")
            }
            self.bundleJSON = manifest
            self.entries = files
            let parsed = Self.parseBundleManifest(manifest, entries: files)
            self.assetChunks = parsed.assetChunks
            self.posterData = parsed.posterKey.flatMap { parsed.assetChunks[$0] }.flatMap { files[$0] }
                ?? files["poster.webp"]
                ?? files["poster.png"]
            if let jsData = files["behavior.js"] {
                self.behaviorJS = String(data: jsData, encoding: .utf8)
            } else {
                self.behaviorJS = nil
            }
            if let rtData = files["runtime.js"] {
                self.brushworkRuntimeJS = String(data: rtData, encoding: .utf8)
            } else {
                self.brushworkRuntimeJS = nil
            }
            self.kind = parsed.kind
            self.capabilities = parsed.capabilities
            self.brushworkBookJSON = parsed.bookJSON
            self.brushworkInterface = parsed.interface
            self.portableGpuSpec = parsed.portableGpu
        } else {
            self.bundleJSON = data
            self.entries = [:]
            let parsed = Self.parseBundleManifest(data, entries: [:])
            self.assetChunks = parsed.assetChunks
            self.posterData = Self.extractInlinePoster(from: data)
            self.behaviorJS = nil
            self.brushworkRuntimeJS = nil
            self.kind = parsed.kind
            self.capabilities = parsed.capabilities
            self.brushworkBookJSON = parsed.bookJSON
            self.brushworkInterface = parsed.interface
            self.portableGpuSpec = parsed.portableGpu
        }
    }

    private struct ManifestHeader: Decodable {
        let id: String?
        let kind: String?
        let runtimeClass: String?
        let title: String?
        let capabilities: [String]?
        let requiredCapabilities: [String]?
        let brushwork: BrushworkSection?
        let portableGpu: PortableGpuSection?
        let scripts: [ScriptSection]?
        let baked: BakedSection?
        let interface: RawInterfaceSection?
        let skin: SkinMetaSection?

        struct RawInterfaceSection: Decodable {
            let title: String?
            let scenes: [DotworkBrushworkSceneDescriptor]?
            let cues: [DotworkBrushworkCueDescriptor]?
            let drivers: [DotworkBrushworkDriverDescriptor]?
            let entities: [DotworkBrushworkEntityDescriptor]?
        }

        struct BrushworkSection: Decodable {
            let bookPath: String?
        }

        struct ScriptSection: Decodable {
            let role: String?
            let path: String?
            let source: String?
        }

        struct BakedSection: Decodable {
            let poster: String?
            let assets: [String: BakedAsset]?
        }

        struct BakedAsset: Decodable {
            let chunk: String?
        }

        /// Lightweight typed view of `skin.book` and `skin.document` metadata ONLY — intentionally
        /// skips `paintings` so decoding never allocates objects for dot arrays.
        struct SkinMetaSection: Decodable {
            let book: BookMeta?
            let document: DocumentMeta?

            struct DocumentMeta: Decodable {
                let name: String?
                let interface: PublicInterfaceMeta?
            }

            struct BookMeta: Decodable {
                let title: String?
                let name: String?
                let scenes: [SceneMeta]?
                let entities: [String: EntityMeta]?
                let interface: PublicInterfaceMeta?
            }

            struct SceneMeta: Decodable {
                let name: String?
            }

            struct EntityMeta: Decodable {
                let label: String?
                let name: String?
                let forms: [String: EmptyMeta]?
            }

            struct EmptyMeta: Decodable {}

            struct PublicInterfaceMeta: Decodable {
                let cues: [CueMeta]?
                let drivers: [DriverMeta]?
            }

            struct CueMeta: Decodable {
                let id: String?
                let label: String?
                let scene: String?
                let manner: String?
            }

            struct DriverMeta: Decodable {
                let id: String?
                let label: String?
                let min: Double?
                let max: Double?
                let `default`: Double?
            }
        }

        struct PortableGpuSection: Decodable {
            let maxInstances: Int?
            let strideBytes: Int?
            let fixedStepSecs: Double?
            let seed: UInt32?
            let passes: [PassSection]?
        }

        struct PassSection: Decodable {
            let id: String
            let metalMsl: String
            let blend: String?
            let loadOp: String?
            let isFinalPresent: Bool?
            let feedback: Bool?
            let feedbackFormat: String?
            let scale: Double?
            let inputs: [String]?
            let instanceLayout: InstanceLayoutSection?
        }

        struct InstanceLayoutSection: Decodable {
            let strideBytes: Int
            let attributes: [InstanceAttrSection]
        }

        struct InstanceAttrSection: Decodable {
            let location: Int
            let format: String
            let offsetBytes: Int
        }
    }

    /// Zero-allocation UTF-8 JSON sub-object slicer: locates `outerKey -> innerKey` in raw UTF-8
    /// bytes without allocating `JSONSerialization` dictionaries/arrays for large dot payloads.
    private static func extractJSONObjectField(
        named innerKey: String,
        insideObjectNamed outerKey: String,
        from data: Data
    ) -> Data? {
        data.withUnsafeBytes { rawBuf in
            guard let base = rawBuf.bindMemory(to: UInt8.self).baseAddress else { return nil }
            let len = rawBuf.count

            func skipWS(_ i: inout Int) {
                while i < len {
                    let b = base[i]
                    if b == 0x20 || b == 0x09 || b == 0x0A || b == 0x0D {
                        i += 1
                    } else {
                        break
                    }
                }
            }

            func readString(_ i: inout Int) -> String? {
                guard i < len, base[i] == 0x22 else { return nil }
                i += 1
                let start = i
                var hasEscape = false
                while i < len {
                    let b = base[i]
                    if b == 0x5C { // '\'
                        hasEscape = true
                        i += 2
                        continue
                    }
                    if b == 0x22 { // '"'
                        let end = i
                        i += 1
                        if !hasEscape {
                            return String(decoding: UnsafeBufferPointer(start: base + start, count: end - start), as: UTF8.self)
                        }
                        let rawStr = Data(bytes: base + start - 1, count: end - start + 2)
                        return try? JSONDecoder().decode(String.self, from: rawStr)
                    }
                    i += 1
                }
                return nil
            }

            func skipValue(_ i: inout Int) -> Bool {
                skipWS(&i)
                guard i < len else { return false }
                let b = base[i]
                if b == 0x22 { // string
                    i += 1
                    while i < len {
                        if base[i] == 0x5C {
                            i += 2
                        } else if base[i] == 0x22 {
                            i += 1
                            return true
                        } else {
                            i += 1
                        }
                    }
                    return false
                }
                if b == 0x7B || b == 0x5B { // '{' or '['
                    var depth = 0
                    var inStr = false
                    while i < len {
                        let c = base[i]
                        if inStr {
                            if c == 0x5C {
                                i += 2
                                continue
                            } else if c == 0x22 {
                                inStr = false
                            }
                        } else {
                            if c == 0x22 {
                                inStr = true
                            } else if c == 0x7B || c == 0x5B {
                                depth += 1
                            } else if c == 0x7D || c == 0x5D {
                                depth -= 1
                                if depth == 0 {
                                    i += 1
                                    return true
                                }
                            }
                        }
                        i += 1
                    }
                    return false
                }
                while i < len {
                    let c = base[i]
                    if c == 0x2C || c == 0x7D || c == 0x5D || c == 0x20 || c == 0x09 || c == 0x0A || c == 0x0D {
                        return true
                    }
                    i += 1
                }
                return true
            }

            func findFieldValueRange(in startIdx: Int, endIdx: Int, targetKey: String) -> Range<Int>? {
                var i = startIdx
                skipWS(&i)
                guard i < endIdx, base[i] == 0x7B else { return nil }
                i += 1
                while i < endIdx {
                    skipWS(&i)
                    if i < endIdx, base[i] == 0x7D { return nil }
                    guard let key = readString(&i) else { return nil }
                    skipWS(&i)
                    guard i < endIdx, base[i] == 0x3A else { return nil } // ':'
                    i += 1
                    skipWS(&i)
                    let valStart = i
                    guard skipValue(&i) else { return nil }
                    let valEnd = i
                    if key == targetKey {
                        return valStart..<valEnd
                    }
                    skipWS(&i)
                    if i < endIdx, base[i] == 0x2C { // ','
                        i += 1
                    }
                }
                return nil
            }

            guard let outerRange = findFieldValueRange(in: 0, endIdx: len, targetKey: outerKey),
                  let innerRange = findFieldValueRange(in: outerRange.lowerBound, endIdx: outerRange.upperBound, targetKey: innerKey),
                  innerRange.lowerBound < innerRange.upperBound,
                  base[innerRange.lowerBound] == 0x7B else {
                return nil
            }
            return data.subdata(in: innerRange)
        }
    }

    private static func parseBundleManifest(
        _ manifest: Data,
        entries: [String: Data]
    ) -> (
        kind: DotworkBundleKind,
        capabilities: [String],
        bookJSON: Data?,
        interface: DotworkBrushworkInterface?,
        portableGpu: DotworkPortableGpuBundleSpec?,
        assetChunks: [String: String],
        posterKey: String?
    ) {
        // Single-pass typed manifest decode: extracts baked assets, interface, portableGpu, and
        // lightweight Brushwork scene/entity metadata without touching dot arrays.
        guard let header = try? JSONDecoder().decode(ManifestHeader.self, from: manifest) else {
            return (.skin, [], nil, nil, nil, [:], nil)
        }
        let assetChunks = (header.baked?.assets ?? [:]).compactMapValues(\.chunk)
        let posterKey = header.baked?.poster
        let allCaps = (header.capabilities ?? []) + (header.requiredCapabilities ?? [])

        let decodedPortableGpu: DotworkPortableGpuBundleSpec? = {
            guard let pg = header.portableGpu, let rawPasses = pg.passes, !rawPasses.isEmpty else {
                return nil
            }
            let passes: [DotworkPortablePassDescriptor] = rawPasses.map { p in
                let blend = p.blend.flatMap(DotworkPortableBlendMode.init(rawValue:)) ?? .none
                let loadOp = p.loadOp.flatMap(DotworkPortableLoadOp.init(rawValue:)) ?? .clear
                let attrs: [DotworkInstanceAttributeDescriptor] = (p.instanceLayout?.attributes ?? []).compactMap { a in
                    guard let fmt = DotworkInstanceFormat(rawValue: a.format) else { return nil }
                    return DotworkInstanceAttributeDescriptor(location: a.location, format: fmt, offsetBytes: a.offsetBytes)
                }
                return DotworkPortablePassDescriptor(
                    id: p.id,
                    metalMsl: p.metalMsl,
                    blend: blend,
                    loadOp: loadOp,
                    isFinalPresent: p.isFinalPresent ?? false,
                    feedback: p.feedback ?? (p.feedbackFormat != nil),
                    scale: p.scale ?? 1.0,
                    inputs: p.inputs ?? [],
                    instanceStrideBytes: p.instanceLayout?.strideBytes ?? (pg.strideBytes ?? 0),
                    instanceAttributes: attrs
                )
            }
            let scriptSource = header.scripts?
                .first(where: { $0.role == "gpu-engine" })?
                .source
                ?? entries["engine.js"].flatMap { String(data: $0, encoding: .utf8) }
                ?? ""
            let initialSceneJSON: Data? =
                entries["scene.json"]
                ?? extractJSONObjectField(named: "scene", insideObjectNamed: "portableGpu", from: manifest)
            return DotworkPortableGpuBundleSpec(
                id: header.id ?? "custom/engine",
                title: header.title ?? header.id ?? "Portable GPU Engine",
                maxInstances: pg.maxInstances ?? 1024,
                strideBytes: pg.strideBytes ?? 20,
                fixedStepSecs: pg.fixedStepSecs ?? (1.0 / 60.0),
                seed: pg.seed ?? 42,
                passes: passes,
                scriptSource: scriptSource,
                initialSceneJSON: initialSceneJSON
            )
        }()

        if header.runtimeClass == "portable-gpu" || allCaps.contains("portable-gpu"),
           let spec = decodedPortableGpu {
            return (.portableGpu, allCaps, nil, nil, spec, assetChunks, posterKey)
        }

        let isBrushwork =
            header.kind == "brushwork"
            || header.runtimeClass == "brushwork"
            || allCaps.contains("brushwork-js")
            || allCaps.contains("brushwork-gpu")
        guard isBrushwork else {
            return (.skin, allCaps, nil, nil, nil, assetChunks, posterKey)
        }
        // Support both ZIP-chunked `book.json` (`bookPath`) and canonical `DotworkBundle` inline `skin.book`
        // sliced directly from UTF-8 bytes (zero JSONSerialization allocation over dot arrays).
        let bookPath = header.brushwork?.bookPath ?? "book.json"
        let bookData =
            entries[bookPath]
            ?? entries["assets/\(bookPath)"]
            ?? extractJSONObjectField(named: "book", insideObjectNamed: "skin", from: manifest)

        let iface: DotworkBrushworkInterface?
        if let explicit = header.interface,
           explicit.scenes != nil || explicit.cues != nil || explicit.drivers != nil || explicit.entities != nil {
            iface = DotworkBrushworkInterface(
                title: explicit.title ?? header.title,
                scenes: explicit.scenes ?? [],
                cues: explicit.cues ?? [],
                drivers: explicit.drivers ?? [],
                entities: explicit.entities ?? []
            )
        } else if let skin = header.skin, let book = skin.book {
            iface = canonicalInterface(book: book, document: skin.document, fallbackTitle: header.title)
        } else {
            iface = nil
        }
        return (.brushwork, allCaps, bookData, iface, decodedPortableGpu, assetChunks, posterKey)
    }

    /// Host interface for a canonical `bundle_for_book` bundle without a legacy top-level `interface`,
    /// derived from the single-pass typed `ManifestHeader.SkinMetaSection` decode.
    private static func canonicalInterface(
        book: ManifestHeader.SkinMetaSection.BookMeta,
        document: ManifestHeader.SkinMetaSection.DocumentMeta?,
        fallbackTitle: String?
    ) -> DotworkBrushworkInterface {
        func text(_ value: String?) -> String? {
            value.flatMap { $0.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty ? nil : $0 }
        }
        let scenes = (book.scenes ?? []).enumerated().map { index, scene in
            let id = text(scene.name) ?? "scene-\(index)"
            return DotworkBrushworkSceneDescriptor(id: id, label: id, index: index)
        }
        let cast = book.entities ?? [:]
        let entities = cast.keys.sorted().map { id in
            let entity = cast[id]
            let forms = entity?.forms?.keys.sorted() ?? []
            return DotworkBrushworkEntityDescriptor(
                id: id,
                label: text(entity?.label) ?? text(entity?.name) ?? id,
                forms: forms
            )
        }
        let publicInterface = book.interface ?? document?.interface
        let cues = (publicInterface?.cues ?? []).compactMap { cue -> DotworkBrushworkCueDescriptor? in
            guard let id = text(cue.id) else { return nil }
            return DotworkBrushworkCueDescriptor(
                id: id,
                label: text(cue.label) ?? id,
                scene: text(cue.scene),
                manner: text(cue.manner)
            )
        }
        let drivers = (publicInterface?.drivers ?? []).compactMap { driver -> DotworkBrushworkDriverDescriptor? in
            guard let id = text(driver.id) else { return nil }
            return DotworkBrushworkDriverDescriptor(
                id: id,
                label: text(driver.label) ?? id,
                min: driver.min,
                max: driver.max,
                default: driver.default
            )
        }
        return DotworkBrushworkInterface(
            title: text(book.title) ?? text(book.name) ?? text(document?.name) ?? fallbackTitle,
            scenes: scenes,
            cues: cues,
            drivers: drivers,
            entities: entities
        )
    }

    public init(url: URL) throws {
        let data = try Data(contentsOf: url)
        try self.init(data: data)
    }

    public static func named(_ name: String, in bundle: Bundle = .main) throws -> DotworkBundle {
        let base = name.hasSuffix(".dotwork") ? String(name.dropLast(".dotwork".count)) : name
        if let envDir = ProcessInfo.processInfo.environment["DOTWORK_PREVIEW_RESOURCES_DIR"], !envDir.isEmpty {
            let envUrl = URL(fileURLWithPath: envDir, isDirectory: true)
                .appendingPathComponent("\(base).dotwork")
            if FileManager.default.fileExists(atPath: envUrl.path) {
                return try DotworkBundle(url: envUrl)
            }
        }
        if let url = bundle.url(forResource: base, withExtension: "dotwork")
            ?? bundle.url(forResource: base, withExtension: "dotwork", subdirectory: "Resources")
            ?? bundle.url(forResource: base, withExtension: "dotwork", subdirectory: "DotworkAssets") {
            return try DotworkBundle(url: url)
        }
        throw DotworkError.invalidBundle("Could not find \(base).dotwork in bundle.")
    }

    public func assetData(forKey key: String) -> Data? {
        if let direct = entries[key] {
            return direct
        }
        if let prefixed = entries["assets/\(key)"] {
            return prefixed
        }
        if let chunk = assetChunks[key] {
            return entries[chunk]
        }
        return nil
    }

    public static func isZip(_ data: Data) -> Bool {
        guard data.count >= 4 else { return false }
        return data[data.startIndex] == 0x50
            && data[data.startIndex + 1] == 0x4B
            && data[data.startIndex + 2] == 0x03
            && data[data.startIndex + 3] == 0x04
    }

    private static func extractInlinePoster(from json: Data) -> Data? {
        guard
            let root = try? JSONSerialization.jsonObject(with: json) as? [String: Any],
            let baked = root["baked"] as? [String: Any],
            let posterKey = baked["poster"] as? String,
            let assets = baked["assets"] as? [String: Any],
            let asset = assets[posterKey] as? [String: Any],
            let b64 = asset["dataBase64"] as? String
        else {
            return nil
        }
        return Data(base64Encoded: b64)
    }

    private static func isSafePath(_ path: String) -> Bool {
        if path.isEmpty || path.hasPrefix("/") || path.contains("\\") || path.contains(":") {
            return false
        }
        for part in path.split(separator: "/", omittingEmptySubsequences: false) {
            if part.isEmpty || part == "." || part == ".." {
                return false
            }
        }
        return true
    }

    private static func readU16(_ bytes: [UInt8], _ offset: Int) -> UInt16 {
        UInt16(bytes[offset]) | (UInt16(bytes[offset + 1]) << 8)
    }

    private static func readU32(_ bytes: [UInt8], _ offset: Int) -> UInt32 {
        UInt32(bytes[offset])
            | (UInt32(bytes[offset + 1]) << 8)
            | (UInt32(bytes[offset + 2]) << 16)
            | (UInt32(bytes[offset + 3]) << 24)
    }

    private static func readZip(_ data: Data) throws -> [String: Data] {
        let bytes = [UInt8](data)
        let n = bytes.count
        guard n >= 22 else {
            throw DotworkError.invalidBundle("Truncated ZIP archive.")
        }

        // Locate End of Central Directory (EOCD) signature 0x06054b50.
        let minOffset = max(0, n - 65_557)
        var eocd = -1
        var i = n - 22
        while i >= minOffset {
            if bytes[i] == 0x50 && bytes[i + 1] == 0x4B && bytes[i + 2] == 0x05 && bytes[i + 3] == 0x06 {
                let commentLen = Int(readU16(bytes, i + 20))
                if i + 22 + commentLen == n {
                    eocd = i
                    break
                }
            }
            if i == 0 { break }
            i -= 1
        }
        guard eocd >= 0 else {
            throw DotworkError.invalidBundle("ZIP archive missing end-of-central-directory record.")
        }

        let maxEntryBytes = 64 * 1024 * 1024
        let maxTotalBytes = 256 * 1024 * 1024
        var totalDecodedBytes = 0

        let totalEntries = Int(readU16(bytes, eocd + 10))
        let cdSize = Int(readU32(bytes, eocd + 12))
        let cdOffset = Int(readU32(bytes, eocd + 16))
        guard cdOffset >= 0, cdSize >= 0, cdOffset + cdSize <= n else {
            throw DotworkError.invalidBundle("ZIP central directory out of bounds.")
        }

        var result: [String: Data] = [:]
        var pos = cdOffset
        for _ in 0..<totalEntries {
            guard pos + 46 <= cdOffset + cdSize else {
                throw DotworkError.invalidBundle("Truncated ZIP central directory entry.")
            }
            guard bytes[pos] == 0x50 && bytes[pos + 1] == 0x4B && bytes[pos + 2] == 0x01 && bytes[pos + 3] == 0x02 else {
                throw DotworkError.invalidBundle("Invalid ZIP central directory signature.")
            }
            let method = readU16(bytes, pos + 10)
            let expectedCrc = readU32(bytes, pos + 16)
            let compSize = Int(readU32(bytes, pos + 20))
            let uncompSize = Int(readU32(bytes, pos + 24))
            let nameLen = Int(readU16(bytes, pos + 28))
            let extraLen = Int(readU16(bytes, pos + 30))
            let commentLen = Int(readU16(bytes, pos + 32))
            let localOffset = Int(readU32(bytes, pos + 42))

            let nameStart = pos + 46
            let nameEnd = nameStart + nameLen
            guard nameEnd <= n else {
                throw DotworkError.invalidBundle("ZIP entry name out of bounds.")
            }
            let name = String(decoding: bytes[nameStart..<nameEnd], as: UTF8.self)
            pos = nameEnd + extraLen + commentLen

            if name.hasSuffix("/") { continue }
            guard Self.isSafePath(name) else {
                throw DotworkError.invalidBundle("Unsafe ZIP entry path: \(name)")
            }
            guard uncompSize >= 0, uncompSize <= maxEntryBytes else {
                throw DotworkError.invalidBundle("ZIP entry \(name) exceeds maximum allowed size (\(maxEntryBytes) bytes).")
            }
            guard totalDecodedBytes + uncompSize <= maxTotalBytes else {
                throw DotworkError.invalidBundle("ZIP archive exceeds maximum total uncompressed size (\(maxTotalBytes) bytes).")
            }

            guard localOffset + 30 <= n else {
                throw DotworkError.invalidBundle("ZIP local header out of bounds for \(name).")
            }
            guard bytes[localOffset] == 0x50 && bytes[localOffset + 1] == 0x4B
                    && bytes[localOffset + 2] == 0x03 && bytes[localOffset + 3] == 0x04 else {
                throw DotworkError.invalidBundle("Invalid ZIP local header signature for \(name).")
            }
            let localNameLen = Int(readU16(bytes, localOffset + 26))
            let localExtraLen = Int(readU16(bytes, localOffset + 28))
            let dataStart = localOffset + 30 + localNameLen + localExtraLen
            let dataEnd = dataStart + compSize
            guard dataStart >= 0, dataEnd <= n else {
                throw DotworkError.invalidBundle("ZIP entry payload out of bounds for \(name).")
            }

            if method == 0 {
                guard compSize == uncompSize else {
                    throw DotworkError.invalidBundle(
                        "STORED ZIP entry \(name) has mismatched compressed (\(compSize)) and uncompressed (\(uncompSize)) sizes."
                    )
                }
                let entryData = Data(bytes[dataStart..<dataEnd])
                guard Self.crc32(entryData) == expectedCrc else {
                    throw DotworkError.invalidBundle("CRC-32 mismatch for ZIP entry \(name).")
                }
                totalDecodedBytes += entryData.count
                result[name] = entryData
            } else if method == 8 {
                let inflated = try Self.inflateRaw(bytes[dataStart..<dataEnd], expectedSize: uncompSize)
                guard Self.crc32(inflated) == expectedCrc else {
                    throw DotworkError.invalidBundle("CRC-32 mismatch for DEFLATE ZIP entry \(name).")
                }
                totalDecodedBytes += inflated.count
                result[name] = inflated
            } else {
                throw DotworkError.invalidBundle("Unsupported ZIP compression method \(method) for \(name).")
            }
        }
        return result
    }

    private static let crc32Table: [UInt32] = (0..<256).map { i in
        var c = UInt32(i)
        for _ in 0..<8 {
            c = (c & 1) != 0 ? ((c >> 1) ^ 0xEDB8_8320) : (c >> 1)
        }
        return c
    }

    private static func crc32(_ data: Data) -> UInt32 {
        var crc: UInt32 = 0xFFFF_FFFF
        for b in data {
            crc = crc32Table[Int((crc ^ UInt32(b)) & 0xFF)] ^ (crc >> 8)
        }
        return ~crc
    }

    private static func inflateRaw(_ slice: ArraySlice<UInt8>, expectedSize: Int) throws -> Data {
        if expectedSize == 0 { return Data() }
        let src = Array(slice)
        guard !src.isEmpty else {
            throw DotworkError.invalidBundle("Empty compressed payload for non-empty DEFLATE ZIP entry.")
        }
        // Allocate at least expectedSize + 1 bytes so compression_decode_buffer cannot silently
        // truncate an oversized stream and return decodedSize == expectedSize.
        var dst = [UInt8](repeating: 0, count: max(expectedSize + 1, 64))
        let decodedSize = src.withUnsafeBufferPointer { srcBuf -> Int in
            guard let srcBase = srcBuf.baseAddress else { return 0 }
            return dst.withUnsafeMutableBufferPointer { dstBuf -> Int in
                guard let dstBase = dstBuf.baseAddress else { return 0 }
                return compression_decode_buffer(
                    dstBase,
                    dstBuf.count,
                    srcBase,
                    srcBuf.count,
                    nil,
                    COMPRESSION_ZLIB
                )
            }
        }
        guard decodedSize == expectedSize else {
            throw DotworkError.invalidBundle("Failed to inflate DEFLATE ZIP entry (decoded \(decodedSize) bytes, expected \(expectedSize)).")
        }
        return Data(dst.prefix(decodedSize))
    }
}
