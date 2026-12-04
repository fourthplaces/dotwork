import Foundation
import Metal
import Testing
@testable import LayerThingEngine

// The example looks, boards and spices in the repo. These only check that each one reads, validates
// and compiles; what a look does is pinned by tests on synthetic looks, so editing an example
// never breaks a test about the engine.

/// The repo root, five folders up from this file's folder.
let repoFolder = URL(fileURLWithPath: #filePath)
    .deletingLastPathComponent().deletingLastPathComponent().deletingLastPathComponent().deletingLastPathComponent()
    .deletingLastPathComponent().deletingLastPathComponent()
let examplesFolder = repoFolder.appendingPathComponent("examples")
let spicesFolder = repoFolder.appendingPathComponent("libs/spices")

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
