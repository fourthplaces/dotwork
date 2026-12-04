import Foundation

/// A look's output as a folder that runs without LayerThing: Metal as one source file with its dials, states
/// and a reference picture; web as a static folder with the bridge and the spices it uses.
public enum Export {
    public enum Output: String, CaseIterable, Sendable {
        case metal, web
    }

    public struct Result: Hashable, Sendable {
        public var folder: URL
        /// Every file written, relative to `folder`, sorted.
        public var files: [String]

        public init(folder: URL, files: [String]) {
            self.folder = folder
            self.files = files
        }
    }

    /// Where a web export keeps the bridge, relative to the export folder.
    public static let bridgePath = "bridge/layerthing.js"

    /// The LayerThing source tree (the folder with `Spices/` and `Bridge/layerthing.js`) at or above any
    /// of `places`, symlinks resolved; nil when there's none.
    public static func sourceRoot(near places: [URL]) -> URL? {
        for place in places {
            var path = place.standardizedFileURL.resolvingSymlinksInPath().path
            while true {
                if isSourceRoot(path) { return URL(fileURLWithPath: path, isDirectory: true) }
                let parent = (path as NSString).deletingLastPathComponent
                if parent == path || parent.isEmpty { break }
                path = parent
            }
        }
        return nil
    }

    private static func isSourceRoot(_ path: String) -> Bool {
        var isFolder: ObjCBool = false
        let root = path as NSString
        return FileManager.default.fileExists(atPath: root.appendingPathComponent("Spices"), isDirectory: &isFolder)
            && isFolder.boolValue
            && isFile(URL(fileURLWithPath: root.appendingPathComponent("Bridge/layerthing.js")))
    }

    // MARK: - Metal

    /// `look.metal` (the whole source, no `#line` marks naming files that aren't there), `dials.json`,
    /// `states.json`, `reference.png` drawn with `request`, and a README with the buffer layout.
    @discardableResult
    public static func metal(folder: URL, spices: URL?, to destination: URL, request: Render.Request) throws -> Result {
        try checkEmpty(destination)
        let look = try LookFile.loadLook(folder: folder)
        guard let output = look.output(.metal) else {
            throw CommandError("\(look.name) has no Metal output to export.")
        }
        let source = try MetalSource.build(look: look, output: output, lookFolder: folder, spicesFolder: spices)
        let moment = try Render.values(look: look, request: request)
        let picture = try Render.draw(source: source, specs: look.dials, values: moment.values, width: request.width,
                                      height: request.height, time: moment.time, seconds: moment.time)

        try prepare(destination)
        try write(standalone(source), to: destination.appendingPathComponent("look.metal"))
        try write(json(DialsFile(dials: look.dials)), to: destination.appendingPathComponent("dials.json"))
        try write(json(StatesFile(look)), to: destination.appendingPathComponent("states.json"))
        try Render.writePNG(picture, to: destination.appendingPathComponent("reference.png"))
        let packed = MetalSource.pack(values: moment.values, specs: look.dials)
        try write(metalReadme(look, request: request, time: moment.time, packed: packed),
                  to: destination.appendingPathComponent("README.md"))
        return Result(folder: destination, files: try tree(destination))
    }

    private struct DialsFile: Encodable {
        var dials: [DialSpec]
    }

    private struct StatesFile: Encodable {
        var inputs: [InputSpec]
        var states: [StateSpec]
        var transitions: [TransitionSpec]
        var layers: [LayerSpec]

        init(_ look: Look) {
            inputs = look.inputs ?? []
            states = look.states ?? []
            transitions = look.transitions ?? []
            layers = look.layers ?? []
        }
    }

    /// The source with each `#line 1 "…"` that follows a `// spice:` or `// look:` mark taken out: those
    /// name files the export doesn't have. Any other `#line` stays.
    public static func standalone(_ source: String) -> String {
        var kept: [Substring] = []
        var afterMark = false
        for line in source.split(separator: "\n", omittingEmptySubsequences: false) {
            if afterMark && line.hasPrefix("#line 1 \"") {
                afterMark = false
                continue
            }
            kept.append(line)
            afterMark = line.hasPrefix("// spice: ") || line.hasPrefix("// look: ")
        }
        return kept.joined(separator: "\n")
    }

    static func metalReadme(_ look: Look, request: Render.Request, time: Double, packed: [SIMD4<Float>]) -> String {
        var lines: [String] = ["# \(look.name) for Metal", ""]
        if let about = look.about, !about.isEmpty { lines += [about, ""] }
        lines += [
            "Exported from LayerThing. `look.metal` is the whole shader in one file: the prelude (`LTVertexOut`, `LTFrame`",
            "and the full-screen vertex function `lt_vertex`), the `LTDials` struct, the spices the look uses, then the look's",
            "own code. It compiles by itself with `device.makeLibrary(source:options:)`.",
            "",
            "## Drawing",
            "",
            "Make a render pipeline with `lt_vertex` and `look_main` and a `.bgra8Unorm` target (not an sRGB format: the look",
            "returns display-ready sRGB). Clear the target to black and draw one triangle of 3 vertices. Bind:",
            "",
            "- fragment buffer 0: `LTFrame { float2 size; float time; float seconds; }`, the target's size in pixels and the",
            "  clock in seconds;",
            "- fragment buffer 1: `LTDials`, one `float4` per dial, in the slots below.",
            "",
            "## Dials",
            "",
            "`dials.json` has each dial's type, range, default and sweet spot. The reference column is what `reference.png`",
            "was drawn with.",
            "",
            "| Slot | Dial | Type | float4 | Reference |",
            "|---|---|---|---|---|",
        ]
        for (slot, dial) in look.dials.enumerated() {
            let value = slot < packed.count ? packed[slot] : .zero
            let reference = "(" + (0..<4).map { shortest(value[$0]) }.joined(separator: ", ") + ")"
            lines.append("| \(slot) | `\(dial.id)` | \(dial.type.rawValue) | \(packing(dial)) | \(reference) |")
        }
        if look.dials.isEmpty { lines.append("| 0 | `_unused` | – | (0, 0, 0, 0) | (0, 0, 0, 0) |") }
        lines += [
            "",
            "A seed hashes to four floats: FNV-1a (64-bit) over the seed's UTF-8 bytes, cut into four 16-bit parts from the",
            "low end, each divided by 65535.",
        ]
        if !(look.states ?? []).isEmpty {
            lines += [
                "",
                "## States",
                "",
                "`states.json` has the look's inputs, states, transitions and layers. Moving between states eases each number",
                "and colour channel from its value to the target's, and switches other dials at the start.",
            ]
        }
        var drawn = "\(request.width)x\(request.height), "
        drawn += request.dials.isEmpty ? "default dials" : "dials \(oneLine(request.dials))"
        if let state = request.state { drawn += ", state \"\(state)\"" }
        drawn += ", at \(LookValidator.format(time)) s"
        lines += ["", "## Reference", "", "`reference.png` is \(drawn).", ""]
        return lines.joined(separator: "\n")
    }

    /// How a dial fills its float4.
    static func packing(_ dial: DialSpec) -> String {
        switch dial.type {
        case .number: return "(value, 0, 0, 0)"
        case .bool: return "(1 on or 0 off, 0, 0, 0)"
        case .color: return "(r, g, b, a), each 0 to 1"
        case .choice:
            let options = (dial.options ?? []).enumerated().map { "\($0.offset) \($0.element)" }
            return "(index, 0, 0, 0): " + options.joined(separator: ", ")
        case .seed: return "four hash parts, each 0 to 1"
        }
    }

    /// A float as briefly as it reads back the same; whole numbers without a point.
    static func shortest(_ value: Float) -> String {
        if value.isFinite, value == value.rounded(), Swift.abs(value) < 1e7 { return String(Int(value)) }
        return "\(value)"
    }

    /// `{ "a": 1, "b": "x" }`, keys sorted.
    static func oneLine(_ values: [String: JSONValue]) -> String {
        "{ " + values.keys.sorted().map { StableJSON.string($0) + ": " + LookValidator.describe(values[$0]!) }
            .joined(separator: ", ") + " }"
    }

    // MARK: - Web

    /// The look folder as a static site: its files (no boards, no hidden files, no `spices/` folder of its
    /// own), each spice its web output lists at `spices/<name>` (the look's own copy first), the bridge at
    /// `bridge/layerthing.js` with a tag for it in the entry page, and a README. Nothing is written until
    /// everything has been found.
    @discardableResult
    public static func web(folder: URL, spices: URL?, bridge: URL, to destination: URL) throws -> Result {
        try checkEmpty(destination)
        let look = try LookFile.loadLook(folder: folder)
        guard let output = look.output(.web) else {
            throw CommandError("\(look.name) has no web output to export.")
        }
        var spiceFiles: [(name: String, file: URL)] = []
        for name in LookValidator.once(output.spices ?? []) {
            try MetalSource.checkSpiceName(name)
            let local = folder.appendingPathComponent("spices/\(name)")
            if isFile(local) {
                spiceFiles.append((name, local))
                continue
            }
            guard let spices else {
                throw CommandError("No spice \"\(name)\": looked for \(local.path) (no spice drawer given).")
            }
            let shared = spices.appendingPathComponent(name)
            guard isFile(shared) else {
                throw CommandError("No spice \"\(name)\": looked for \(local.path) or \(shared.path).")
            }
            spiceFiles.append((name, shared))
        }
        guard isFile(bridge) else { throw CommandError("No bridge at \(bridge.path).") }
        let entry = try relativeEntry(output.entry)
        let page = folder.appendingPathComponent(entry)
        guard let html = try? String(contentsOf: page, encoding: .utf8) else {
            throw CommandError("Couldn't read the web entry file \(page.path).")
        }
        let files = try tree(folder).filter { copies($0) && $0 != entry }

        try prepare(destination)
        for file in files {
            try copy(folder.appendingPathComponent(file), to: destination.appendingPathComponent(file))
        }
        let depth = entry.split(separator: "/").count - 1
        let src = String(repeating: "../", count: depth) + bridgePath
        try write(withBridge(html, src: src), to: destination.appendingPathComponent(entry))
        for spice in spiceFiles {
            try copy(spice.file, to: destination.appendingPathComponent("spices/\(spice.name)"))
        }
        try copy(bridge, to: destination.appendingPathComponent(bridgePath))
        try write(webReadme(look, entry: entry, spices: spiceFiles.map(\.name)), to: destination.appendingPathComponent("README.md"))
        return Result(folder: destination, files: try tree(destination))
    }

    /// Whether a look file goes into a web export.
    private static func copies(_ file: String) -> Bool {
        let parts = file.split(separator: "/")
        if parts.contains(where: { $0.hasPrefix(".") }) { return false }
        if file.hasSuffix("." + LookFile.boardExtension) { return false }
        if parts.first == "spices" || parts.first == "bridge" { return false }
        return file != "README.md"
    }

    /// The entry as a clean relative path.
    private static func relativeEntry(_ entry: String) throws -> String {
        let parts = entry.split(separator: "/").filter { $0 != "." }
        guard !parts.isEmpty, !parts.contains("..") else {
            throw CommandError("The web output's entry \"\(entry)\" must be a file inside the look folder.")
        }
        return parts.joined(separator: "/")
    }

    /// The page with a script tag for the bridge before its own code: before its first `<script>`, else
    /// before `</head>`, else after the doctype, else at the top. A page that has the tag already is
    /// left as it is.
    public static func withBridge(_ html: String, src: String) -> String {
        let tag = "<script src=\"\(src)\"></script>"
        if html.contains(tag) { return html }
        var page = html
        if let script = page.range(of: #"<script[\s>]"#, options: [.regularExpression, .caseInsensitive]) {
            page.insert(contentsOf: tag + "\n", at: script.lowerBound)
        } else if let head = page.range(of: "</head>", options: .caseInsensitive) {
            page.insert(contentsOf: tag + "\n", at: head.lowerBound)
        } else if let doctype = page.range(of: #"<!doctype[^>]*>"#, options: [.regularExpression, .caseInsensitive]) {
            page.insert(contentsOf: "\n" + tag, at: doctype.upperBound)
        } else {
            page = tag + "\n" + page
        }
        return page
    }

    static func webReadme(_ look: Look, entry: String, spices: [String]) -> String {
        var lines: [String] = ["# \(look.name) on the web", ""]
        if let about = look.about, !about.isEmpty { lines += [about, ""] }
        lines += [
            "Exported from LayerThing: the look's web output, the LayerThing bridge and the spices it uses, as plain files.",
            "Serve this folder from any static file server and open `\(entry)`, for example:",
            "",
            "    python3 -m http.server 8000",
            "    open http://localhost:8000/\(entry)",
            "",
            "The page loads `\(bridgePath)` before its own scripts. The bridge gives the page `window.layerthing` and",
            "reads the look's dials and states from `look.json`.",
        ]
        if !spices.isEmpty {
            lines += ["", "Spices, in `spices/`:", ""] + spices.map { "- `\($0)`" }
        }
        lines.append("")
        return lines.joined(separator: "\n")
    }

    // MARK: - Files

    /// Every file under `folder`, relative and sorted.
    public static func tree(_ folder: URL) throws -> [String] {
        guard let walker = FileManager.default.enumerator(atPath: folder.path) else {
            throw CommandError("Couldn't list \(folder.path).")
        }
        var files: [String] = []
        while let relative = walker.nextObject() as? String {
            let type = walker.fileAttributes?[.type] as? FileAttributeType
            if type == .typeRegular || type == .typeSymbolicLink { files.append(relative) }
        }
        return files.sorted()
    }

    /// Refuses a destination that's a file, or a folder with anything in it but `.DS_Store`.
    static func checkEmpty(_ destination: URL) throws {
        var isFolder: ObjCBool = false
        guard FileManager.default.fileExists(atPath: destination.path, isDirectory: &isFolder) else { return }
        guard isFolder.boolValue else {
            throw CommandError("\(destination.path) is a file. Export into a folder.")
        }
        let contents = (try? FileManager.default.contentsOfDirectory(atPath: destination.path)) ?? []
        if contents.contains(where: { $0 != ".DS_Store" }) {
            throw CommandError("\(destination.path) isn't empty. Export into a new folder, or empty this one first.")
        }
    }

    /// An empty folder to export into, made if needed.
    static func prepare(_ destination: URL) throws {
        try checkEmpty(destination)
        try FileManager.default.createDirectory(at: destination, withIntermediateDirectories: true)
    }

    static func write(_ text: String, to url: URL) throws {
        try FileManager.default.createDirectory(at: url.deletingLastPathComponent(), withIntermediateDirectories: true)
        try Data(text.utf8).write(to: url, options: .atomic)
    }

    static func copy(_ source: URL, to url: URL) throws {
        try FileManager.default.createDirectory(at: url.deletingLastPathComponent(), withIntermediateDirectories: true)
        try FileManager.default.copyItem(at: source, to: url)
    }

    /// Pretty JSON with sorted keys and a trailing newline.
    static func json<T: Encodable>(_ value: T) throws -> String {
        String(decoding: try LookFile.encode(value), as: UTF8.self) + "\n"
    }

    static func isFile(_ url: URL) -> Bool {
        var isFolder: ObjCBool = false
        return FileManager.default.fileExists(atPath: url.path, isDirectory: &isFolder) && !isFolder.boolValue
    }
}
