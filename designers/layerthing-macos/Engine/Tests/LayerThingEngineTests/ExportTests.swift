import Foundation
import Metal
import Testing
@testable import LayerThingEngine

// `Export` and `layerthing export`: what lands in the folder, that the Metal source compiles alone,
// and that a web export's page finds the bridge, its spices and its own modules by relative path.

/// The fixture's Metal look plus the hash spice from a fixture drawer, so the export has a spice to fold in.
func metalExportFixture() throws -> LookFixture {
    let fixture = try renderFixture(fragment: """
    fragment float4 look_main(LTVertexOut in [[stage_in]], constant LTFrame& frame [[buffer(0)]],
                              constant LTDials& d [[buffer(1)]]) {
        return float4(d.ink.rgb * probe_one(), 1);
    }
    """, states: true)
    var look = try LookFile.loadLook(folder: fixture.folder)
    look.outputs[0].spices = ["probe"]
    try fixture.write(String(decoding: try LookFile.encode(look), as: UTF8.self), to: "look.json", in: fixture.folder)
    try fixture.write("// probe: one.\ninline float probe_one() { return 1.0; }\n", to: "metal/probe.metal", in: fixture.drawer)
    return fixture
}

@Test(.enabled(if: hasGPU, "needs a Metal device"))
func metalExportCompilesByItself() throws {
    let fixture = try metalExportFixture()
    defer { fixture.cleanUp() }
    let to = fixture.root.appendingPathComponent("out")
    let request = Render.Request(width: 6, height: 4, dials: ["ink": "#00ff00"])
    let result = try Export.metal(folder: fixture.folder, spices: fixture.drawer, to: to, request: request)
    #expect(result.files == ["README.md", "dials.json", "look.metal", "reference.png", "states.json"])

    // One file, no marks naming files the export doesn't have, and it compiles alone.
    let source = try String(contentsOf: to.appendingPathComponent("look.metal"), encoding: .utf8)
    #expect(!source.contains("#line"))
    #expect(!source.contains(fixture.root.path))
    #expect(source.contains("// spice: probe") && source.contains("struct LTDials"))
    let device = try #require(MTLCreateSystemDefaultDevice())
    let library = try device.makeLibrary(source: source, options: nil)
    #expect(library.makeFunction(name: "look_main") != nil && library.makeFunction(name: "lt_vertex") != nil)

    // The dials and states read back as look.json has them.
    let look = try LookFile.loadLook(folder: fixture.folder)
    struct Dials: Decodable { var dials: [DialSpec] }
    #expect(try JSONDecoder().decode(Dials.self, from: Data(contentsOf: to.appendingPathComponent("dials.json"))).dials == look.dials)
    struct States: Decodable { var inputs: [InputSpec]; var states: [StateSpec]; var transitions: [TransitionSpec]; var layers: [LayerSpec] }
    let states = try JSONDecoder().decode(States.self, from: Data(contentsOf: to.appendingPathComponent("states.json")))
    #expect(states.states == look.states && states.transitions == look.transitions && states.layers == look.layers)
    #expect(states.inputs == look.inputs)

    // The reference is the render of the same request.
    let reference = try Render.readPNG(to.appendingPathComponent("reference.png"))
    let rendered = try Render.look(folder: fixture.folder, spices: fixture.drawer, request: request)
    #expect(reference.width == 6 && reference.height == 4)
    #expect([reference.pixel(3, 2).r, reference.pixel(3, 2).g] == [rendered.pixel(3, 2).r, 255])

    // The README lists every slot and what the reference was drawn with.
    let readme = try String(contentsOf: to.appendingPathComponent("README.md"), encoding: .utf8)
    for (slot, id) in look.dials.map(\.id).enumerated() { #expect(readme.contains("| \(slot) | `\(id)` |")) }
    #expect(readme.contains("| (index, 0, 0, 0): 0 a, 1 b, 2 c | (2, 0, 0, 0) |"))
    #expect(readme.contains("6x4, dials { \"ink\": \"#00ff00\" }, at 1 s"))
}

/// Every packing note describes exactly the four floats of a float4.
@Test func bothNumberAndBoolDialsPackIntoFourFloats() {
    #expect(Export.packing(DialSpec(id: "b", type: .bool, default: true)) == "(1 on or 0 off, 0, 0, 0)")
    for dial in [DialSpec(id: "n", type: .number, default: 1), DialSpec(id: "b", type: .bool, default: true)] {
        let tuple = Export.packing(dial)
        #expect(tuple.hasPrefix("(") && tuple.hasSuffix(")"), "\(dial.type)")
        #expect(tuple.split(separator: ",").count == 4, "\(dial.type): \(tuple)")
    }
}

@Test func exportNeverWritesIntoAFolderWithFiles() throws {
    let fixture = try metalExportFixture()
    defer { fixture.cleanUp() }
    let to = fixture.root.appendingPathComponent("busy")
    try fixture.write("mine", to: "notes.txt", in: to)
    #expect(throws: CommandError("\(to.path) isn't empty. Export into a new folder, or empty this one first.")) {
        try Export.metal(folder: fixture.folder, spices: fixture.drawer, to: to, request: Render.Request(width: 2, height: 2))
    }
    #expect(try FileManager.default.contentsOfDirectory(atPath: to.path) == ["notes.txt"])
}

@Test func standaloneDropsOnlyTheFileMarks() {
    let source = "a\n// spice: hash\n#line 1 \"/x/hash.metal\"\nb\n#line 9 \"keep.metal\"\n// look: l.metal\n#line 1 \"l.metal\"\nc"
    #expect(Export.standalone(source) == "a\n// spice: hash\nb\n#line 9 \"keep.metal\"\n// look: l.metal\nc")
}

// MARK: - Web

/// A web look: a page importing its own module, two spices (one the look overrides), an asset and a board.
func webExportFixture() throws -> LookFixture {
    let fixture = LookFixture()
    try fixture.write("""
    { "name": "Webby", "outputs": [{ "kind": "web", "entry": "outputs/web/index.html", "spices": ["js/rng.js", "glsl/hash.glsl"] }],
      "dials": [{ "id": "x", "type": "number", "default": 1 }] }
    """, to: "look.json", in: fixture.folder)
    try fixture.write("""
    <!doctype html>
    <html><head><title>Webby</title></head>
    <body><script type="module" src="main.js"></script></body></html>
    """, to: "outputs/web/index.html", in: fixture.folder)
    try fixture.write("import { two } from \"./lib/two.js\";\nconst lt = window.layerthing;\n", to: "outputs/web/main.js", in: fixture.folder)
    try fixture.write("export const two = 2;\n", to: "outputs/web/lib/two.js", in: fixture.folder)
    try fixture.write("{}", to: "web.layerthing", in: fixture.folder)
    try fixture.write("{}", to: "outputs/web/side.layerthing", in: fixture.folder)
    try fixture.write("pixels", to: "assets/photo.txt", in: fixture.folder)
    try fixture.write("// own hash\n", to: "spices/glsl/hash.glsl", in: fixture.folder)
    try fixture.write("// drawer hash\n", to: "glsl/hash.glsl", in: fixture.drawer)
    try fixture.write("export const rng = 1;\n", to: "js/rng.js", in: fixture.drawer)
    try fixture.write("// bridge\n", to: "Bridge/layerthing.js", in: fixture.root)
    return fixture
}

/// Relative module paths a JS file imports: `from "./x.js"` and `import("../y.js")`.
func relativeImports(_ js: String) -> [String] {
    let pattern = #"(?:from\s*|import\s*\(\s*)["'](\.{1,2}/[^"']+)["']"#
    let regex = try! NSRegularExpression(pattern: pattern)
    return regex.matches(in: js, range: NSRange(js.startIndex..., in: js)).compactMap { Range($0.range(at: 1), in: js).map { String(js[$0]) } }
}

/// Checks a web export the way a browser would load it, without one: the page's bridge tag points at
/// the bridge, the bridge's folder is the export (so it finds look.json there), every spice the look
/// lists is at `spices/<name>`, and every relative import in the copied scripts is a copied file.
func checkWebExport(_ to: URL, look: Look) throws {
    let output = try #require(look.output(.web))
    let page = to.appendingPathComponent(output.entry)
    let html = try String(contentsOf: page, encoding: .utf8)
    let src = try #require(html.firstMatch(of: /<script src="([^"]+layerthing\.js)"><\/script>/)?.1)
    let bridge = URL(fileURLWithPath: String(src), relativeTo: page.deletingLastPathComponent()).standardizedFileURL
    #expect(bridge.path == to.appendingPathComponent(Export.bridgePath).standardizedFileURL.path)
    #expect(FileManager.default.fileExists(atPath: bridge.path))
    // The tag comes before the page's own scripts.
    let tag = try #require(html.range(of: "layerthing.js\"></script>"))
    #expect(html.range(of: "<script type=")?.lowerBound ?? html.endIndex > tag.lowerBound)
    #expect(FileManager.default.fileExists(atPath: to.appendingPathComponent(LookFile.lookName).path))
    for name in output.spices ?? [] {
        #expect(FileManager.default.fileExists(atPath: to.appendingPathComponent("spices/\(name)").path), "\(name)")
    }
    for file in try Export.tree(to) where file.hasSuffix(".js") {
        let url = to.appendingPathComponent(file)
        for path in relativeImports(try String(contentsOf: url, encoding: .utf8)) {
            let target = URL(fileURLWithPath: path, relativeTo: url.deletingLastPathComponent()).standardizedFileURL
            #expect(FileManager.default.fileExists(atPath: target.path), "\(file) imports \(path)")
        }
    }
}

@Test func webExportRunsFromAStaticFolder() throws {
    let fixture = try webExportFixture()
    defer { fixture.cleanUp() }
    let to = fixture.root.appendingPathComponent("out")
    let result = try Export.web(folder: fixture.folder, spices: fixture.drawer,
                                bridge: fixture.root.appendingPathComponent("Bridge/layerthing.js"), to: to)
    #expect(result.files == ["README.md", "assets/photo.txt", "bridge/layerthing.js", "look.json", "outputs/web/index.html",
                             "outputs/web/lib/two.js", "outputs/web/main.js", "spices/glsl/hash.glsl", "spices/js/rng.js"])
    try checkWebExport(to, look: try LookFile.loadLook(folder: fixture.folder))
    // The look's own copy of a spice wins over the drawer's, as the app serves them.
    #expect(try String(contentsOf: to.appendingPathComponent("spices/glsl/hash.glsl"), encoding: .utf8) == "// own hash\n")
    let html = try String(contentsOf: to.appendingPathComponent("outputs/web/index.html"), encoding: .utf8)
    #expect(html.contains("<body><script src=\"../../bridge/layerthing.js\"></script>\n<script type=\"module\""))
}

@Test func webExportFailsBeforeWritingWhenASpiceIsMissing() throws {
    let fixture = try webExportFixture()
    defer { fixture.cleanUp() }
    try FileManager.default.removeItem(at: fixture.drawer.appendingPathComponent("js/rng.js"))
    let to = fixture.root.appendingPathComponent("out")
    #expect(throws: CommandError.self) {
        try Export.web(folder: fixture.folder, spices: fixture.drawer, bridge: fixture.root.appendingPathComponent("Bridge/layerthing.js"), to: to)
    }
    #expect(!FileManager.default.fileExists(atPath: to.path))
}

@Test func bridgeTagGoesBeforeThePagesCode() {
    let tag = "<script src=\"b.js\"></script>"
    #expect(Export.withBridge("<html><head><title>t</title></head><body></body></html>", src: "b.js")
            == "<html><head><title>t</title>\(tag)\n</head><body></body></html>")
    #expect(Export.withBridge("<!doctype html>\n<p>hi</p>", src: "b.js") == "<!doctype html>\n\(tag)\n<p>hi</p>")
    #expect(Export.withBridge("<p>hi</p>", src: "b.js") == "\(tag)\n<p>hi</p>")
    #expect(Export.withBridge("<head><SCRIPT>x()</SCRIPT></head>", src: "b.js") == "<head>\(tag)\n<SCRIPT>x()</SCRIPT></head>")
    // Not twice.
    let once = Export.withBridge("<head></head>", src: "b.js")
    #expect(Export.withBridge(once, src: "b.js") == once)
}

@Test func sourceRootIsTheFolderWithSpicesAndBridge() throws {
    #expect(Export.sourceRoot(near: [examplesFolder.appendingPathComponent("pop")])?.path
            == repoFolder.standardizedFileURL.resolvingSymlinksInPath().path)
    #expect(Export.sourceRoot(near: [URL(fileURLWithPath: "/tmp")]) == nil)
}

// MARK: - The example looks and the CLI

/// Every example exports to each output it has: Metal compiles alone, web passes the static checks.
@Test(.enabled(if: hasGPU, "needs a Metal device"), arguments: exampleLooks)
func exampleExports(_ name: String) throws {
    let folder = examplesFolder.appendingPathComponent(name)
    let look = try LookFile.loadLook(folder: folder)
    let fixture = LookFixture()
    defer { fixture.cleanUp() }
    if look.output(.metal) != nil {
        let to = fixture.root.appendingPathComponent("metal")
        try Export.metal(folder: folder, spices: spicesFolder, to: to, request: Render.Request(width: 32, height: 32))
        let device = try #require(MTLCreateSystemDefaultDevice())
        _ = try device.makeLibrary(source: String(contentsOf: to.appendingPathComponent("look.metal"), encoding: .utf8), options: nil)
    }
    if look.output(.web) != nil {
        let to = fixture.root.appendingPathComponent("web")
        try Export.web(folder: folder, spices: spicesFolder, bridge: repoFolder.appendingPathComponent("Bridge/layerthing.js"), to: to)
        try checkWebExport(to, look: look)
    }
}

@Test(.enabled(if: hasGPU, "needs a Metal device"))
func exportCommandWritesBothOutputs() async throws {
    let fixture = LookFixture()
    defer { fixture.cleanUp() }
    let metal = fixture.root.appendingPathComponent("rd")
    let run = try await runOffline(["export", examplesFolder.appendingPathComponent("specks").path, "--output", "metal",
                              "--to", metal.path, "--size", "16x16"])
    #expect(run.status == 0, "\(run.err)")
    #expect(try JSONDecoder().decode(JSONValue.self, from: Data(run.out.utf8))["files"]?.array?.count == 5)
    #expect(try Render.readPNG(metal.appendingPathComponent("reference.png")).width == 16)

    let web = fixture.root.appendingPathComponent("flux")
    #expect(try await runOffline(["export", examplesFolder.appendingPathComponent("pop").path, "--output", "web", "--to", web.path]).status == 0)
    #expect(FileManager.default.fileExists(atPath: web.appendingPathComponent(Export.bridgePath).path))

    #expect(try await runOffline(["export", examplesFolder.appendingPathComponent("pop").path, "--output", "wgsl", "--to", web.path]).status == 2)
    #expect(try await runOffline(["export", examplesFolder.appendingPathComponent("pop").path, "--output", "web"]).status == 2)
    #expect(try await runOffline(["export", examplesFolder.appendingPathComponent("pop").path, "--output", "web", "--to",
                            fixture.root.appendingPathComponent("f2").path, "--time", "1"]).status == 2)
    // Into a folder that now has files: refused, nothing changed.
    #expect(try await runOffline(["export", examplesFolder.appendingPathComponent("pop").path, "--output", "web", "--to", web.path]).status == 1)
    // A look with no Metal output.
    #expect(try await runOffline(["export", examplesFolder.appendingPathComponent("pop").path, "--output", "metal",
                            "--to", fixture.root.appendingPathComponent("none").path]).status == 1)
}
