import Foundation

/// Writes a finished look out of LayerThing so it runs elsewhere with no app: the look's own code
/// plus every spice and runtime piece it needs. See docs/EXPORT.md for what each output holds.
public enum Export {
    public enum Output: String, CaseIterable, Sendable {
        case metal, web
    }

    /// What an export wrote, relative to the export folder, sorted.
    public struct Result: Sendable {
        public var folder: URL
        public var files: [String]
    }

    // MARK: - Finding the drawer

    /// The source tree holding the spice drawer and the bridge: the nearest folder, at or above each
    /// start in turn, that has both `libs/spices/` and `libs/bridge/layerthing.js`.
    public static func sourceRoot(near starts: [URL]) -> URL? {
        let files = FileManager.default
        for start in starts {
            var folder = start.standardizedFileURL.resolvingSymlinksInPath()
            while folder.pathComponents.count > 1 {
                if files.fileExists(atPath: folder.appendingPathComponent("libs/spices").path),
                   files.fileExists(atPath: folder.appendingPathComponent("libs/bridge/layerthing.js").path) {
                    return folder
                }
                folder = folder.deletingLastPathComponent()
            }
        }
        return nil
    }

    // MARK: - Metal

    /// `look.metal` (prelude, `LTDials`, the spices, the look's code: one file that compiles by itself),
    /// `dials.json`, `states.json`, `reference.png` drawn with `request`, and a README on calling it.
    @discardableResult
    public static func metal(folder: URL, spices: URL?, to destination: URL, request: Render.Request) throws -> Result {
        let look = try LookFile.loadLook(folder: folder)
        guard let output = look.output(.metal) else {
            throw CommandError("\(look.name) has no Metal output to export.")
        }
        let source = standalone(try MetalSource.build(look: look, output: output, lookFolder: folder, spicesFolder: spices))
        let (values, time) = try Render.values(look: look, request: request)
        let picture = try Render.draw(source: source, specs: look.dials, values: values, width: request.width,
                                      height: request.height, time: time, seconds: time)
        try prepare(destination)

        let header = "// \(look.name), exported from LayerThing. README.md says how to call it.\n"
        try write(header + source, to: "look.metal", in: destination)
        try write(json(["dials": .array(try look.dials.map(asJSON))], order: dialOrder), to: "dials.json", in: destination)
        try write(json(try statesJSON(look), order: stateOrder), to: "states.json", in: destination)
        try Render.writePNG(picture, to: destination.appendingPathComponent("reference.png"))
        try write(metalReadme(look: look, output: output, request: request, time: time), to: "README.md", in: destination)
        return Result(folder: destination, files: ["README.md", "dials.json", "look.metal", "reference.png", "states.json"])
    }

    /// MetalSource's string without its `#line` marks, which name files the export doesn't have.
    /// Compile errors then count lines in look.metal itself. The `// spice:` and `// look:` notes stay.
    static func standalone(_ source: String) -> String {
        var out: [Substring] = []
        for line in source.split(separator: "\n", omittingEmptySubsequences: false) {
            if line.hasPrefix("#line 1 \""), let previous = out.last,
               previous.hasPrefix("// spice: ") || previous.hasPrefix("// look: ") { continue }
            out.append(line)
        }
        return out.joined(separator: "\n")
    }

    /// `inputs`, `states`, `transitions` and `layers`, with the same keys as look.json. Missing ones are empty lists.
    static func statesJSON(_ look: Look) throws -> JSONValue {
        .object([
            "inputs": .array(try (look.inputs ?? []).map(asJSON)),
            "states": .array(try (look.states ?? []).map(asJSON)),
            "transitions": .array(try (look.transitions ?? []).map(asJSON)),
            "layers": .array(try (look.layers ?? []).map(asJSON)),
        ])
    }

    static func metalReadme(look: Look, output: LookOutput, request: Render.Request, time: Double) -> String {
        let defaults = Dials.resolved(specs: look.dials, overrides: nil)
        let packed = MetalSource.pack(values: defaults, specs: look.dials)
        var rows = ["| Slot | Field | Type | Packing | Default, packed |", "|---|---|---|---|---|"]
        for (index, spec) in look.dials.enumerated() {
            let p = packed[index]
            let values = [p.x, p.y, p.z, p.w].map(shortest).joined(separator: ", ")
            rows.append("| \(index) | `\(MetalSource.identifier(spec.id))` | \(spec.type.rawValue) | \(packing(spec)) | (\(values)) |")
        }
        if look.dials.isEmpty { rows.append("| 0 | `_unused` | | always zero | (0, 0, 0, 0) |") }
        let spices = (output.spices ?? []).map { "`\($0)`" }.joined(separator: ", ")
        let drawn = request.dials.isEmpty ? "default dials" : "dials " + StableJSON.text(.object(request.dials)) { _ in [] }
        let state = request.state.map { ", starting in the state `\($0)`" } ?? ""
        return """
        # \(look.name)

        \(look.about ?? "")

        Exported from LayerThing for Metal. Nothing here needs LayerThing.

        | File | What |
        |---|---|
        | `look.metal` | The whole program: LayerThing's prelude, `struct LTDials`, the spices (\(spices.isEmpty ? "none" : spices)) and the look's own code, in that order. Compiles by itself |
        | `dials.json` | The dials, in slot order, with defaults, ranges and sweet spots, as in look.json |
        | `states.json` | Inputs, states, transitions and layers, as in look.json |
        | `reference.png` | \(request.width)x\(request.height), \(drawn)\(state), at \(StableJSON.number(time)) s |

        ## Drawing it

        1. `device.makeLibrary(source:options:)` on the text of `look.metal`.
        2. A render pipeline with `lt_vertex` and `look_main`, colour attachment `.bgra8Unorm`. The
           output is display-ready sRGB, so use a plain (not `_srgb`) format.
        3. Draw one triangle of 3 vertices with no vertex buffer; `lt_vertex` covers the target.
        4. Fragment buffer 0 is `LTFrame`, buffer 1 is `LTDials`, both with `setFragmentBytes`.

        `LTFrame` is 16 bytes: `float2 size` (target size in pixels), `float time` (seconds since
        the look started), `float seconds` (seconds since the latest input changed; equal to `time`
        when there are no inputs).

        `LTDials` is one `float4` (16 bytes) per dial, in this order:

        \(rows.joined(separator: "\n"))

        - Colours are 0 to 1 sRGB, alpha 1 when the hex has no alpha.
        - A seed is FNV-1a 64-bit over the seed's UTF-8 bytes (offset 0xcbf29ce484222325, prime
          0x100000001b3), split into four 16-bit parts from the low bits up, each divided by 65535.

        ## States

        LayerThing runs states, transitions and blends in Swift and hands the shader plain dial
        values; the shader never sees a state. To move between states elsewhere, interpolate the
        dial values in `states.json` the same way (numbers and colours blend, other types jump),
        or draw fixed dial values.

        """
    }

    /// A float as the shortest text that reads back as the same float: 0.35, not 0.34999999404.
    static func shortest(_ x: Float) -> String {
        x == x.rounded() && abs(x) < 1e7 ? String(Int(x)) : "\(x)"
    }

    static func packing(_ spec: DialSpec) -> String {
        switch spec.type {
        case .number: "(value, 0, 0, 0)"
        case .bool: "(0 or 1, 0, 0, 0)"
        case .color: "(r, g, b, a)"
        case .choice: "(index, 0, 0, 0): " + (spec.options ?? []).enumerated().map { "\($0) \($1)" }.joined(separator: ", ")
        case .seed: "(h0, h1, h2, h3)"
        }
    }

    // MARK: - Web

    /// The web output's folder as it is, look.json, each spice the output lists under `spices/`
    /// (the look's own copy first, as the app serves them), the bridge under `bridge/`, the look's
    /// `assets/` and `bakes/` when it has them, and a README. The entry page gets a script tag for
    /// the bridge, so it runs from any static server.
    @discardableResult
    public static func web(folder: URL, spices: URL?, bridge: URL, to destination: URL) throws -> Result {
        let look = try LookFile.loadLook(folder: folder)
        guard let output = look.output(.web) else {
            throw CommandError("\(look.name) has no web output to export.")
        }
        let files = FileManager.default
        let entry = folder.appendingPathComponent(output.entry).standardizedFileURL
        let entryFolder = entry.deletingLastPathComponent()
        guard files.fileExists(atPath: entry.path) else { throw CommandError("No web entry file at \(entry.path).") }
        guard let entryPath = relative(entryFolder, in: folder.standardizedFileURL) else {
            throw CommandError("The web entry \(output.entry) is outside the look folder.")
        }
        // Spices first, so a missing one fails before anything is written.
        var spiceFiles: [(name: String, from: URL)] = []
        for name in output.spices ?? [] {
            guard !name.split(separator: "/").contains(".."), !name.hasPrefix("/") else {
                throw CommandError("Spice \"\(name)\" isn't a spice name: names can't contain \"..\" or start with \"/\".")
            }
            let own = folder.appendingPathComponent("spices/\(name)")
            let drawer = spices?.appendingPathComponent(name)
            if files.fileExists(atPath: own.path) {
                spiceFiles.append((name, own))
            } else if let drawer, files.fileExists(atPath: drawer.path) {
                spiceFiles.append((name, drawer))
            } else {
                throw CommandError("No spice \"\(name)\": looked for \(own.path)" + (drawer.map { " and \($0.path)" } ?? "") + ".")
            }
        }
        guard files.fileExists(atPath: bridge.path) else { throw CommandError("No bridge at \(bridge.path).") }
        try prepare(destination)

        var written: [String] = []
        func copy(_ from: URL, to path: String) throws {
            let target = destination.appendingPathComponent(path)
            try files.createDirectory(at: target.deletingLastPathComponent(), withIntermediateDirectories: true)
            try files.copyItem(at: from, to: target)
            written.append(path)
        }
        for file in try tree(entryFolder) where !file.hasSuffix("." + LookFile.boardExtension) && !(entryPath.isEmpty && file.hasPrefix("spices/")) {
            try copy(entryFolder.appendingPathComponent(file), to: join(entryPath, file))
        }
        if !written.contains(LookFile.lookName) { try copy(folder.appendingPathComponent(LookFile.lookName), to: LookFile.lookName) }
        for extra in ["assets", "bakes"] where entryPath != extra && !entryPath.hasPrefix(extra + "/") {
            let from = folder.appendingPathComponent(extra)
            guard files.fileExists(atPath: from.path) else { continue }
            for file in try tree(from) where !written.contains(join(extra, file)) {
                try copy(from.appendingPathComponent(file), to: join(extra, file))
            }
        }
        for spice in spiceFiles where !written.contains("spices/" + spice.name) {
            try copy(spice.from, to: "spices/" + spice.name)
        }
        try copy(bridge, to: bridgePath)

        let page = destination.appendingPathComponent(output.entry)
        let depth = entryPath.split(separator: "/").count
        let bridgeSrc = String(repeating: "../", count: depth) + bridgePath
        try withBridge(try String(contentsOf: page, encoding: .utf8), src: bridgeSrc).write(to: page, atomically: true, encoding: .utf8)
        try write(webReadme(look: look, output: output), to: "README.md", in: destination)
        written.append("README.md")
        return Result(folder: destination, files: written.sorted())
    }

    /// Where the bridge goes in a web export. Its parent is the export folder, so the bridge looks
    /// for look.json no higher than the export.
    public static let bridgePath = "bridge/layerthing.js"

    /// The page with a classic script tag for the bridge before its first script (else at the end of
    /// `<head>`, else at the top), so `window.layerthing` is there before any of the page's code runs.
    static func withBridge(_ html: String, src: String) -> String {
        let tag = "<script src=\"\(src)\"></script>"
        if html.contains(tag) { return html }
        for pattern in ["<script[\\s>]", "</head>"] {
            if let at = html.range(of: pattern, options: [.regularExpression, .caseInsensitive]) {
                return html.replacingCharacters(in: at.lowerBound..<at.lowerBound, with: tag + "\n")
            }
        }
        if let doctype = html.range(of: "<!doctype[^>]*>", options: [.regularExpression, .caseInsensitive]) {
            return html.replacingCharacters(in: doctype, with: html[doctype] + "\n" + tag)
        }
        return tag + "\n" + html
    }

    static func webReadme(look: Look, output: LookOutput) -> String {
        """
        # \(look.name)

        \(look.about ?? "")

        Exported from LayerThing for the web. Nothing here needs LayerThing.

        Serve this folder from any static server and open `\(output.entry)`, for example:

        ```
        python3 -m http.server 8000
        ```

        then `http://localhost:8000/\(output.entry)`. Opening the file straight from disk won't
        work: browsers block module scripts and fetches from `file://`.

        | Path | What |
        |---|---|
        | `\(output.entry)` | The look's page, with a script tag added for the bridge |
        | `look.json` | The look's dials, states and outputs |
        | `spices/` | The spices the page loads (\((output.spices ?? []).map { "`\($0)`" }.joined(separator: ", "))) |
        | `\(bridgePath)` | LayerThing's bridge: dial values, a small dial panel, `lt.look` and `lt.spice` |

        In the address, `?name=value` sets a dial, `?panel=0` hides the panel, and `?w=` and `?h=`
        fix the canvas size in pixels.

        """
    }

    // MARK: - Files

    /// A new or empty folder, made if needed. An export never writes over files already there.
    static func prepare(_ destination: URL) throws {
        let files = FileManager.default
        var isFolder: ObjCBool = false
        if files.fileExists(atPath: destination.path, isDirectory: &isFolder) {
            guard isFolder.boolValue else { throw CommandError("\(destination.path) is a file, not a folder.") }
            let contents = try files.contentsOfDirectory(atPath: destination.path).filter { $0 != ".DS_Store" }
            guard contents.isEmpty else {
                throw CommandError("\(destination.path) isn't empty. Export into a new folder, or empty this one first.")
            }
        }
        try files.createDirectory(at: destination, withIntermediateDirectories: true)
    }

    /// Every file under `folder`, as paths relative to it, skipping hidden files and folders.
    static func tree(_ folder: URL) throws -> [String] {
        let base = folder.standardizedFileURL.resolvingSymlinksInPath()
        guard let walker = FileManager.default.enumerator(at: base, includingPropertiesForKeys: [.isRegularFileKey],
                                                          options: [.skipsHiddenFiles]) else { return [] }
        var out: [String] = []
        for case let url as URL in walker where (try? url.resourceValues(forKeys: [.isRegularFileKey]).isRegularFile) == true {
            if let path = relative(url.resolvingSymlinksInPath(), in: base) { out.append(path) }
        }
        return out.sorted()
    }

    /// `url`'s path under `folder` ("" for the folder itself), or nil when it isn't inside.
    static func relative(_ url: URL, in folder: URL) -> String? {
        let parts = url.standardizedFileURL.pathComponents, base = folder.standardizedFileURL.pathComponents
        guard parts.count >= base.count, Array(parts.prefix(base.count)) == base else { return nil }
        return parts.dropFirst(base.count).joined(separator: "/")
    }

    static func join(_ a: String, _ b: String) -> String { a.isEmpty ? b : a + "/" + b }

    static func write(_ text: String, to path: String, in folder: URL) throws {
        let url = folder.appendingPathComponent(path)
        try FileManager.default.createDirectory(at: url.deletingLastPathComponent(), withIntermediateDirectories: true)
        try text.write(to: url, atomically: true, encoding: .utf8)
    }

    static func asJSON<T: Encodable>(_ value: T) throws -> JSONValue {
        try JSONDecoder().decode(JSONValue.self, from: JSONEncoder().encode(value))
    }

    /// Stable, readable JSON with a trailing newline, keys in look.json's usual order.
    static func json(_ value: JSONValue, order: @escaping ([String]) -> [String]) -> String {
        StableJSON.text(value, order: order) + "\n"
    }

    static func dialOrder(_ path: [String]) -> [String] {
        path == ["dials", StableJSON.element]
            ? ["id", "label", "type", "min", "max", "step", "default", "sweet", "options", "group", "cost", "hidden", "help"] : []
    }

    static func stateOrder(_ path: [String]) -> [String] {
        switch path {
        case []: ["inputs", "states", "transitions", "layers"]
        case ["inputs", StableJSON.element]: ["id", "label", "kind", "options", "min", "max", "optional"]
        case ["states", StableJSON.element]: ["id", "label", "layer", "values"]
        case ["transitions", StableJSON.element]: ["from", "to", "layer", "when", "duration", "curve", "interruptible"]
        case ["layers", StableJSON.element]: ["id", "label", "dials", "initial", "blend"]
        default: []
        }
    }
}
