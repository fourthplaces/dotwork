import CoreGraphics
import LayerThingEngine
import Testing

/// The drawer's node view: where nodes go, where wires land, and how zoom steps.
@MainActor
struct DrawerGraphLayoutTests {
    private func nodes(_ ids: [String], position: [String: [Double]] = [:]) -> [GraphSpec.Node] {
        ids.map { GraphSpec.Node(id: $0, title: $0.uppercased(), dials: ["d"], position: position[$0]) }
    }

    private func heights(_ ids: [String], _ h: CGFloat = 100) -> [String: CGFloat] {
        Dictionary(uniqueKeysWithValues: ids.map { ($0, h) })
    }

    @Test func unwiredNodesFlowLeftToRightAndWrapToAWidePane() {
        let ids = ["a", "b", "c", "d", "e", "f"]
        let layout = GraphLayout(graph: GraphSpec(nodes: nodes(ids)), fixed: [], heights: heights(ids), aspect: 3)
        let f = layout.frames
        #expect(layout.measured)
        // More than one per row, and more than one row: neither one tall column nor one long line.
        let rows = Set(ids.compactMap { f[$0]?.minY })
        #expect(rows.count > 1 && rows.count < ids.count)
        // Left to right in file order along the first row.
        #expect(f["a"]!.minY == f["b"]!.minY && f["a"]!.minX < f["b"]!.minX)
        let shape = layout.size.width / layout.size.height
        #expect(shape > 1.5 && shape < 6)
    }

    @Test func aTallPaneGetsFewerNodesPerRow() {
        let ids = ["a", "b", "c", "d", "e", "f"]
        let wide = GraphLayout(graph: GraphSpec(nodes: nodes(ids)), fixed: [], heights: heights(ids), aspect: 4)
        let tall = GraphLayout(graph: GraphSpec(nodes: nodes(ids)), fixed: [], heights: heights(ids), aspect: 0.5)
        #expect(tall.size.width < wide.size.width)
        #expect(tall.size.height > wide.size.height)
    }

    @Test func aColumnCentresOnTheNodesWiredIntoIt() {
        let ids = ["a", "b", "c"]
        let graph = GraphSpec(nodes: nodes(ids), wires: [.init(from: "a", to: "c"), .init(from: "b", to: "c")])
        let f = GraphLayout(graph: graph, fixed: [], heights: heights(ids), aspect: 3).frames
        #expect(f["c"]!.minX > f["a"]!.maxX)
        #expect(abs(f["c"]!.midY - (f["a"]!.midY + f["b"]!.midY) / 2) < 0.5)
    }

    @Test func placedNodesKeepTheirSpotAndOthersClearThem() {
        // "fixed" sits right where b's column would put it, beside a.
        let step = GraphLayout.metrics.nodeWidth + GraphLayout.metrics.columnGap
        let graph = GraphSpec(nodes: nodes(["fixed"], position: ["fixed": [step, 0]]) + nodes(["a", "b", "c", "d"]),
                              wires: [.init(from: "a", to: "b")])
        let layout = GraphLayout(graph: graph, fixed: ["fixed"], heights: heights(["fixed", "a", "b", "c", "d"]), aspect: 3)
        let f = layout.frames
        // The placed node keeps its spot relative to a.
        #expect(abs(f["fixed"]!.minX - f["a"]!.minX - step) < 0.001)
        #expect(f["fixed"]!.minY == f["a"]!.minY)
        let ids = ["a", "b", "c", "d"]
        for id in ids {
            #expect(!f[id]!.intersects(f["fixed"]!), "\(id) overlaps the placed node")
        }
        for (i, a) in ids.enumerated() {
            for b in ids[(i + 1)...] { #expect(!f[a]!.intersects(f[b]!)) }
        }
    }

    @Test func wiresIntoOneNodeSpreadDownItsLeftEdgeInOrder() {
        let ids = ["a", "b", "c"]
        let wires: [GraphSpec.Wire] = [.init(from: "b", to: "c"), .init(from: "a", to: "c")]
        let layout = GraphLayout(graph: GraphSpec(nodes: nodes(ids), wires: wires), fixed: [], heights: heights(ids), aspect: 3)
        let curves = layout.curves(wires)
        let c = layout.frames["c"]!
        let fromA = curves[1]!, fromB = curves[0]!
        #expect(fromA.end.x == c.minX && fromB.end.x == c.minX)
        // a sits above b, so its wire takes the top slot, at the middle of the title row.
        #expect(fromA.end.y == c.minY + GraphLayout.titleHeight / 2)
        #expect(fromB.end.y == fromA.end.y + GraphLayout.wireSpacing)
        #expect(fromB.end.y < c.maxY)
    }

    @Test func manyWiresIntoAShortNodeStayOnItsEdge() {
        let sources = (0..<12).map { "s\($0)" }
        let wires = sources.map { GraphSpec.Wire(from: $0, to: "t") }
        let ids = sources + ["t"]
        var h = heights(sources)
        h["t"] = 60
        let layout = GraphLayout(graph: GraphSpec(nodes: nodes(ids), wires: wires), fixed: [], heights: h, aspect: 3)
        let t = layout.frames["t"]!
        for curve in layout.curves(wires).values { #expect(curve.end.y >= t.minY && curve.end.y <= t.maxY) }
    }

    @Test func aNodeWithoutAMeasureUsesTheEstimate() {
        let layout = GraphLayout(graph: GraphSpec(nodes: nodes(["a"])), fixed: [], heights: [:])
        #expect(!layout.measured)
        #expect(layout.frames["a"]!.height == GraphLayout.estimate(GraphSpec.Node(id: "a", title: "A", dials: ["d"])))
    }

    @Test func zoomStepsFollowTheLadderInsideTheRange() {
        #expect(GraphZoom.step(from: 1, up: false) == 0.67)
        #expect(GraphZoom.step(from: 0.67, up: false) == 0.5)
        #expect(GraphZoom.step(from: 0.5, up: false) == 0.33)
        #expect(GraphZoom.step(from: 0.33, up: false) == 0.25)
        #expect(GraphZoom.step(from: 0.25, up: false) == nil)
        #expect(GraphZoom.step(from: 0.4, up: true) == 0.5)
        #expect(GraphZoom.step(from: 0.8, up: true) == 1)
        #expect(GraphZoom.step(from: 1, up: true) == nil)
        // A fitted zoom between entries steps to the next entry, not by a factor.
        #expect(GraphZoom.step(from: 0.3, up: false) == 0.25)
    }

    @Test func cardsGoTitleOnlyBelowAboutSixtyPercent() {
        #expect(GraphZoom.isCompact(0.5))
        #expect(!GraphZoom.isCompact(0.67))
        #expect(!GraphZoom.isCompact(1))
    }
}
