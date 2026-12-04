import Foundation
import Metal
import Testing
@testable import LayerThingEngine

// The example looks, boards and spices in the repo. These only check that each one reads, validates
// and compiles; what a look does is pinned by tests on synthetic looks, so editing an example
// never breaks a test about the engine.

/// The repo root, three folders up from this file's folder.
let repoFolder = URL(fileURLWithPath: #filePath)
    .deletingLastPathComponent().deletingLastPathComponent().deletingLastPathComponent().deletingLastPathComponent()
let examplesFolder = repoFolder.appendingPathComponent("examples")
let spicesFolder = repoFolder.appendingPathComponent("Spices")

/// Every example folder with a look.json.
let exampleLooks: [String] = ((try? FileManager.default.contentsOfDirectory(atPath: examplesFolder.path)) ?? [])
    .filter { FileManager.default.fileExists(atPath: examplesFolder.appendingPathComponent("\($0)/\(LookFile.lookName)").path) }
    .sorted()

/// Every Metal spice, by name.
let metalSpices: [String] = ((try? FileManager.default.contentsOfDirectory(atPath: spicesFolder.appendingPathComponent("metal").path)) ?? [])
    .filter { $0.hasSuffix(".metal") }
    .map { String($0.dropLast(".metal".count)) }
    .sorted()

@Test func theRepoHasExamplesAndSpices() {
    #expect(!exampleLooks.isEmpty)
    #expect(!metalSpices.isEmpty)
}

@Test(arguments: exampleLooks)
func exampleLoadsAndHasNoProblems(_ name: String) throws {
    let folder = examplesFolder.appendingPathComponent(name)
    let look = try LookFile.loadLook(folder: folder)
    let graph = try LookFile.loadGraph(folder: folder)
    #expect(LookValidator.problems(look, graph: graph) == [])
    #expect(LookValidator.problems(look, graph: GraphSpec.fallback(for: look)) == [])
    // Its own boards open, and each canvas's look folder is there.
    let boards = try FileManager.default.contentsOfDirectory(at: folder, includingPropertiesForKeys: nil)
        .filter { $0.pathExtension == LookFile.boardExtension }
    for url in boards {
        let board = try LookFile.loadBoard(url)
        for canvas in board.canvases {
            guard let path = canvas.look else { continue }
            #expect(throws: Never.self, "\(url.lastPathComponent) \(canvas.id)") {
                try LookFile.loadLook(folder: URL(fileURLWithPath: path, relativeTo: folder))
            }
        }
    }
}

@Test(.enabled(if: hasGPU, "needs a Metal device"), arguments: exampleLooks)
func exampleMetalOutputsCompile(_ name: String) throws {
    let device = try #require(MTLCreateSystemDefaultDevice())
    let folder = examplesFolder.appendingPathComponent(name)
    let look = try LookFile.loadLook(folder: folder)
    for output in look.outputs where output.kind == .metal {
        let source = try MetalSource.build(look: look, output: output, lookFolder: folder, spicesFolder: spicesFolder)
        let library = try device.makeLibrary(source: source, options: nil)
        #expect(library.makeFunction(name: "look_main") != nil, "\(output.entry)")
    }
}

/// The spices a spice's header says must come first: the list in its "(spices: [...])" note, up to itself.
func spiceNeeds(_ name: String) throws -> [String] {
    let text = try String(contentsOf: spicesFolder.appendingPathComponent("metal/\(name).metal"), encoding: .utf8)
    guard let start = text.range(of: "spices: ["), let end = text[start.upperBound...].firstIndex(of: "]") else { return [] }
    let listed = text[start.upperBound..<end].split(separator: ",")
        .map { $0.trimmingCharacters(in: CharacterSet(charactersIn: " \"\n")) }
    return Array(listed.prefix { $0 != name })
}

@Test(.enabled(if: hasGPU, "needs a Metal device"), arguments: metalSpices)
func spiceCompilesAfterTheSpicesItNeeds(_ name: String) throws {
    let device = try #require(MTLCreateSystemDefaultDevice())
    let fixture = LookFixture()
    defer { fixture.cleanUp() }
    try fixture.write("fragment float4 look_main(LTVertexOut in [[stage_in]]) { return float4(in.uv, 0, 1); }\n",
                      to: "look.metal", in: fixture.folder)
    let output = LookOutput(kind: .metal, entry: "look.metal", spices: try spiceNeeds(name) + [name])
    let look = Look(name: name, outputs: [output], dials: [])
    let source = try MetalSource.build(look: look, output: output, lookFolder: fixture.folder, spicesFolder: spicesFolder)
    #expect(throws: Never.self) { try device.makeLibrary(source: source, options: nil) }
}

// MARK: - Currents (demos/currents)
//
// A port of Dotwork's currents-wgsl module. These exercise it through the engine: it loads and validates,
// Metal is its continuous default, it compiles, it draws deterministically for a clock, and each of
// module.json's presets draws what its board canvas draws. The text-level contract (Params and
// FrameUniforms mapping, dials/sweet spots/steps/states against module.json, one canvas per preset) is
// scripts/sync_currents_shader.py's job; `make agent-verify` runs it when Dotwork's packages are present.

let currentsFolder = repoFolder.appendingPathComponent("demos/currents")
let currentsBoardURL = currentsFolder.appendingPathComponent("currents.layerthing")
/// Dotwork's pinned manifest, two folders above this tree. Read only.
let currentsManifestURL = repoFolder.deletingLastPathComponent().deletingLastPathComponent()
    .appendingPathComponent("packages/render-host/assets/modules/currents-wgsl/module.json")
let hasCurrentsManifest = FileManager.default.fileExists(atPath: currentsManifestURL.path)

@Test func currentsLoadsWithNoProblemsAndDrawsMetalContinuouslyByDefault() throws {
    let look = try LookFile.loadLook(folder: currentsFolder)
    let graph = try LookFile.loadGraph(folder: currentsFolder)
    #expect(LookValidator.problems(look, graph: graph) == [])
    // Metal is the default (first) output and redraws every display frame; the web output is the explicit
    // choice, and animates itself with requestAnimationFrame, so it carries no `continuous`.
    #expect(look.output(nil)?.kind == .metal)
    #expect(look.output(.metal)?.drawsContinuously == true)
    let web = try #require(look.output(.web))
    #expect(web.continuous == nil && !web.drawsContinuously)

    let board = try LookFile.loadBoard(currentsBoardURL)
    #expect(board.canvases.map(\.id) == ["classic", "cyan-wake", "amber-dusk"])
    for canvas in board.canvases {
        #expect(canvas.look == "." && canvas.output == .metal, "\(canvas.id)")
    }
}

@Test(.enabled(if: hasGPU, "needs a Metal device"))
func currentsMetalOutputCompiles() throws {
    let device = try #require(MTLCreateSystemDefaultDevice())
    let look = try LookFile.loadLook(folder: currentsFolder)
    let output = try #require(look.output(.metal))
    let source = try MetalSource.build(look: look, output: output, lookFolder: currentsFolder, spicesFolder: spicesFolder)
    let library = try device.makeLibrary(source: source, options: nil)
    #expect(library.makeFunction(name: "look_main") != nil)
}

@Test(.enabled(if: hasGPU, "needs a Metal device"))
func currentsMetalDrawsTheSamePixelsForAClockAndMovesWithIt() throws {
    func draw(_ dials: [String: JSONValue] = [:], state: String? = nil, time: Double) throws -> Render.Picture {
        try Render.look(folder: currentsFolder, spices: spicesFolder,
                        request: Render.Request(width: 96, height: 96, dials: dials, state: state, time: time))
    }
    let first = try draw(time: 3)
    let again = try draw(time: 3)
    let later = try draw(time: 5)
    let calm = try draw(state: "calm", time: 3)
    // Deterministic: the same clock and dials give the same bytes.
    #expect(first == again)
    var colours: Set<UInt32> = []
    for y in 0..<first.height {
        for x in 0..<first.width {
            let p = first.pixel(x, y)
            colours.insert(UInt32(p.r) << 16 | UInt32(p.g) << 8 | UInt32(p.b))
        }
    }
    #expect(colours.count > 64, "a real picture, not a flat fill")
    // Continuous: the water drifts with LTFrame.time alone, at the default speed.
    #expect(first != later)
    // The hidden stir dial reaches the shader: the calm state draws differently.
    #expect(first != calm)

    // Each board canvas draws its own picture; the classic one is the defaults.
    let board = try LookFile.loadBoard(currentsBoardURL)
    var pictures: [String: Render.Picture] = [:]
    for canvas in board.canvases { pictures[canvas.id] = try draw(canvas.dials ?? [:], time: 3) }
    #expect(pictures["classic"] == first)
    #expect(Set(pictures.values).count == board.canvases.count)

    // module.json's actual preset values draw exactly what the canvas of the same label draws.
    guard hasCurrentsManifest else { return }
    let manifest = try JSONDecoder().decode(JSONValue.self, from: Data(contentsOf: currentsManifestURL))
    let presets = try #require(manifest["presets"]?.object)
    #expect(presets.count == board.canvases.count)
    for canvas in board.canvases {
        let preset = try #require(presets.values.first { $0["label"]?.string == canvas.name }, "\(canvas.id)")
        let drawn = try draw(preset["values"]?.object ?? [:], time: 3)
        #expect(drawn == pictures[canvas.id], "\(canvas.id)")
    }
}
