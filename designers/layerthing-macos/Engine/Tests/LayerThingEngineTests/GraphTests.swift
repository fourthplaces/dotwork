import Foundation
import Testing
@testable import LayerThingEngine

/// A node view shaped like a real look's: four groups feeding a print step, with notes.
let printGraph = """
{
  "nodes": [
    { "id": "path", "title": "Path", "note": "One winding line.", "dials": ["seed", "swings", "width", "across", "warp"] },
    { "id": "moves", "title": "Moves", "note": "Breaks and hills.", "dials": ["breaks", "hills"] },
    { "id": "inks", "title": "Inks", "note": "Four inks.", "dials": ["paper", "dark", "main", "accent", "warm"] },
    { "id": "print", "title": "Riso print", "note": "Grain and register.", "dials": ["grain", "gain", "misreg", "tooth"] },
    { "id": "canvas", "title": "Canvas", "dials": [] }
  ],
  "wires": [
    { "from": "path", "to": "moves", "label": "stripes" },
    { "from": "moves", "to": "print", "label": "bands" },
    { "from": "inks", "to": "print", "label": "inks" },
    { "from": "print", "to": "canvas" }
  ]
}
"""

@Test func graphDecodesTheContractExample() throws {
    let graph = try LookFile.decodeGraph(Data("""
    {
      "format": "layerthing.graph",
      "version": 1,
      "nodes": [
        { "id": "path", "title": "Path", "note": "One winding line; stripes are offset copies.",
          "dials": ["seed", "swings", "wobble"], "position": [0, 0] },
        { "id": "inks", "title": "Inks", "dials": ["paper", "main", "accent"] },
        { "id": "print", "title": "Riso print", "dials": ["grain", "misregister"] },
        { "id": "canvas", "title": "Canvas", "dials": [] }
      ],
      "wires": [
        { "from": "path", "to": "print" },
        { "from": "inks", "to": "print", "label": "inks" },
        { "from": "print", "to": "canvas" }
      ]
    }
    """.utf8))
    #expect(graph.nodes.map(\.id) == ["path", "inks", "print", "canvas"])
    #expect(graph.node("path")?.position == [0, 0])
    #expect(graph.node("inks")?.position == nil)
    #expect(graph.wires[1] == GraphSpec.Wire(from: "inks", to: "print", label: "inks"))

    // Hand-written graphs may skip the header, titles and empty dial lists.
    let bare = try LookFile.decodeGraph(Data(#"{"nodes": [{"id": "canvas"}], "wires": []}"#.utf8))
    #expect(bare.format == "layerthing.graph")
    #expect(bare.version == 1)
    #expect(bare.nodes == [GraphSpec.Node(id: "canvas", title: "canvas")])
}

@Test func loadGraphIsNilWithoutAFile() throws {
    let empty = URL(fileURLWithPath: "/tmp/lt-test-graph-\(UUID().uuidString.prefix(8))")
    try FileManager.default.createDirectory(at: empty, withIntermediateDirectories: true)
    defer { try? FileManager.default.removeItem(at: empty) }
    #expect(try LookFile.loadGraph(folder: empty) == nil)
    try Data("{ nope".utf8).write(to: empty.appendingPathComponent("graph.json"))
    #expect(throws: (any Error).self) { try LookFile.loadGraph(folder: empty) }

    try Data(printGraph.utf8).write(to: empty.appendingPathComponent("graph.json"))
    let graph = try #require(try LookFile.loadGraph(folder: empty))
    #expect(graph.nodes.map(\.id) == ["path", "moves", "inks", "print", "canvas"])
}

@Test func fallbackIsOneNodePerGroupWithoutHiddenDials() throws {
    func dial(_ id: String, _ group: String, hidden: Bool? = nil) -> DialSpec {
        DialSpec(id: id, type: .number, default: 0, group: group, hidden: hidden)
    }
    let look = Look(name: "Print", outputs: [], dials: [
        dial("paper", "Inks"), dial("main", "Inks"),
        dial("seed", "Path"), dial("swings", "Path"), dial("width", "Path"), dial("across", "Path"), dial("warp", "Path"),
        dial("breaks", "Moves"), dial("grain", "Print"), dial("spread", "Motion", hidden: true),
    ])
    let graph = GraphSpec.fallback(for: look)
    #expect(graph.nodes.map(\.title) == ["Inks", "Path", "Moves", "Print"])   // Motion holds only a hidden dial
    #expect(graph.nodes.map(\.id) == ["inks", "path", "moves", "print"])
    #expect(graph.node("path")?.dials == ["seed", "swings", "width", "across", "warp"])
    #expect(graph.wires == [])
    #expect(!graph.nodes.flatMap(\.dials).contains("spread"))

    let mixed = Look(name: "Mixed", outputs: [], dials: [
        DialSpec(id: "a", type: .bool, default: true),
        DialSpec(id: "b", type: .bool, default: true, group: "Riso print"),
        DialSpec(id: "c", type: .bool, default: true, group: "riso  PRINT"),
        DialSpec(id: "d", type: .bool, default: true),
    ])
    let nodes = GraphSpec.fallback(for: mixed).nodes
    #expect(nodes.map(\.id) == ["dials", "riso-print", "riso-print-2"])
    #expect(nodes.map(\.title) == ["Dials", "Riso print", "riso  PRINT"])
    #expect(nodes[0].dials == ["a", "d"])
}

@Test func layoutGoesLeftToRightByWireDepth() throws {
    let flux = try LookFile.decodeGraph(Data(printGraph.utf8))
    // path -> moves -> print -> canvas, inks -> print
    #expect(flux.depths() == ["path": 0, "moves": 1, "inks": 0, "print": 2, "canvas": 3])

    let metrics = GraphSpec.LayoutMetrics()
    let laid = flux.laidOut(metrics)
    let column = metrics.nodeWidth + metrics.columnGap
    #expect(laid.node("path")?.position == [0, 0])
    // inks stacks under path: path has a note and five dials.
    #expect(laid.node("inks")?.position == [0, Double(40 + 36 + 5 * 28 + 40)])
    #expect(laid.node("moves")?.position == [column, 0])
    #expect(laid.node("print")?.position == [2 * column, 0])
    #expect(laid.node("canvas")?.position == [3 * column, 0])
    // Stable: laying out again changes nothing.
    #expect(laid.laidOut(metrics) == laid)
    #expect(flux.laidOut(metrics) == laid)
}

@Test func layoutKeepsGivenPositionsAndSurvivesLoops() {
    let graph = GraphSpec(nodes: [
        .init(id: "a", title: "A"), .init(id: "b", title: "B", position: [500, 500]), .init(id: "c", title: "C"),
        .init(id: "d", title: "D"),
    ], wires: [
        .init(from: "a", to: "b"), .init(from: "b", to: "c"), .init(from: "c", to: "a"),   // a loop
        .init(from: "a", to: "ghost"), .init(from: "d", to: "d"),
    ])
    #expect(graph.depths() == ["a": 0, "b": 1, "c": 2, "d": 0])
    let laid = graph.laidOut()
    #expect(laid.node("b")?.position == [500, 500])
    #expect(laid.node("a")?.position == [0, 0])
    #expect(laid.node("c")?.position == [640, 0])
    #expect(laid.node("d")?.position == [0, 80])   // under a: title only, then the gap
}
