import SwiftUI
import LayerThingEngine

/// Where each node of a node view sits, and how big the view is, in points at zoom 1.
///
/// Wired nodes go in columns left to right by wire depth (`GraphSpec.depths()`), with one change: a node no
/// wire enters sits just before the nearest node it feeds, so its wire doesn't run behind the nodes in
/// between (flux's Inks sits under Moves, next to Riso print). Within a column, nodes stack in file order
/// by their measured heights, and the column centres on the nodes it's wired to in the columns before it.
/// Unwired nodes (every node of a look without graph.json) flow left to right in rows to the right of the
/// wired ones, wrapping so the whole graph is roughly the shape of the pane. Nodes with a position in
/// graph.json keep it, and the others move down until they clear them. Before a node is measured, an
/// estimate stands in.
struct GraphLayout: Equatable {
    static let metrics = GraphSpec.LayoutMetrics()
    /// Height of a node's title row. Wires attach at its middle, so they don't move as bodies grow.
    static let titleHeight: CGFloat = 32
    /// Space around the nodes.
    static let margin: CGFloat = 40
    /// Space between the ends of wires that enter one node.
    static let wireSpacing: CGFloat = 14

    /// Each node's frame, in content coordinates (top-left origin).
    var frames: [String: CGRect] = [:]
    var size: CGSize = .zero
    /// True once every node has a measured height.
    var measured = true

    /// `aspect` is the pane's width over its height; unwired nodes wrap to match it.
    init(graph: GraphSpec, fixed: Set<String>, heights: [String: CGFloat], aspect: CGFloat = 3) {
        let m = Self.metrics
        let columnStep = m.nodeWidth + m.columnGap
        var nodes: [GraphSpec.Node] = []
        var seen = Set<String>()
        for node in graph.nodes where seen.insert(node.id).inserted { nodes.append(node) }
        guard !nodes.isEmpty else { return }

        var height: [String: CGFloat] = [:]
        for node in nodes {
            if let measured = heights[node.id] { height[node.id] = measured } else {
                height[node.id] = Self.estimate(node)
                measured = false
            }
        }
        let wires = graph.wires.filter { $0.from != $0.to && seen.contains($0.from) && seen.contains($0.to) }
        let wired = Set(wires.flatMap { [$0.from, $0.to] })

        var raw: [String: CGRect] = [:]
        for node in nodes where fixed.contains(node.id) {
            if let p = node.position, p.count == 2 {
                raw[node.id] = CGRect(x: p[0], y: p[1], width: m.nodeWidth, height: height[node.id] ?? 0)
            }
        }
        let fixedFrames = Array(raw.values)
        let auto = nodes.filter { raw[$0.id] == nil }

        // Wired nodes, column by column.
        var depth = graph.depths()
        let entered = Set(wires.map(\.to))
        for node in auto where wired.contains(node.id) && !entered.contains(node.id) {
            let fed = wires.filter { $0.from == node.id }.compactMap { depth[$0.to] }
            if let nearest = fed.min(), nearest - 1 > depth[node.id] ?? 0 { depth[node.id] = nearest - 1 }
        }
        var columns: [Int: [String]] = [:]
        for node in auto where wired.contains(node.id) { columns[depth[node.id] ?? 0, default: []].append(node.id) }
        for column in columns.keys.sorted() {
            let ids = columns[column] ?? []
            let stack = ids.reduce(0) { $0 + (height[$1] ?? 0) } + CGFloat(ids.count - 1) * m.rowGap
            let members = Set(ids)
            let neighbours = Set(wires.compactMap { wire -> String? in
                if members.contains(wire.to), !members.contains(wire.from) { return wire.from }
                if members.contains(wire.from), !members.contains(wire.to) { return wire.to }
                return nil
            }).compactMap { raw[$0] }
            var y: CGFloat = 0
            if !neighbours.isEmpty {
                let centre = neighbours.reduce(0) { $0 + $1.midY } / CGFloat(neighbours.count)
                y = centre - stack / 2
            }
            for id in ids {
                let h = height[id] ?? 0
                raw[id] = CGRect(x: CGFloat(column) * columnStep, y: y, width: m.nodeWidth, height: h)
                y += h + m.rowGap
            }
        }

        // Unwired nodes, in rows to the right of everything else.
        let loose = auto.filter { !wired.contains($0.id) }.map(\.id)
        if !loose.isEmpty {
            let placed = Self.union(raw.values)
            let origin = placed.map { CGPoint(x: $0.maxX + m.columnGap, y: $0.minY) } ?? .zero
            let count = Self.gridColumns(heights: loose.map { height[$0] ?? 0 }, around: placed, aspect: aspect)
            for (id, frame) in zip(loose, Self.grid(heights: loose.map { height[$0] ?? 0 }, columns: count, origin: origin)) {
                raw[id] = frame
            }
        }

        // Clear the fixed nodes: walk each column top to bottom, moving nodes down past any they'd overlap.
        if !fixedFrames.isEmpty {
            let gap = CGSize(width: m.columnGap / 2, height: m.rowGap / 2)
            let byColumn = Dictionary(grouping: auto.map(\.id)) { raw[$0]?.minX ?? 0 }
            for ids in byColumn.values {
                var floor = -CGFloat.infinity
                for id in ids.sorted(by: { (raw[$0]?.minY ?? 0) < (raw[$1]?.minY ?? 0) }) {
                    guard var frame = raw[id] else { continue }
                    frame.origin.y = max(frame.minY, floor)
                    while let hit = fixedFrames.first(where: { $0.insetBy(dx: -gap.width, dy: -gap.height).intersects(frame) }) {
                        frame.origin.y = hit.maxY + m.rowGap
                    }
                    raw[id] = frame
                    floor = frame.maxY + m.rowGap
                }
            }
        }

        guard let bounds = Self.union(raw.values) else { return }
        let shift = CGPoint(x: Self.margin - bounds.minX, y: Self.margin - bounds.minY)
        frames = raw.mapValues { $0.offsetBy(dx: shift.x, dy: shift.y) }
        size = CGSize(width: bounds.width + Self.margin * 2, height: bounds.height + Self.margin * 2)
    }

    /// Frames for nodes laid out in rows of `columns`, left to right, each row as tall as its tallest node.
    static func grid(heights: [CGFloat], columns: Int, origin: CGPoint) -> [CGRect] {
        let m = metrics
        let columns = max(1, columns)
        var frames: [CGRect] = []
        var y = origin.y
        for start in stride(from: 0, to: heights.count, by: columns) {
            let row = heights[start..<min(start + columns, heights.count)]
            for (offset, h) in row.enumerated() {
                frames.append(CGRect(x: origin.x + CGFloat(offset) * (m.nodeWidth + m.columnGap), y: y, width: m.nodeWidth, height: h))
            }
            y += (row.max() ?? 0) + m.rowGap
        }
        return frames
    }

    /// How many nodes per row make the whole graph, `placed` plus the grid beside it, closest to `aspect`.
    static func gridColumns(heights: [CGFloat], around placed: CGRect?, aspect: CGFloat) -> Int {
        guard heights.count > 1, aspect > 0 else { return max(1, heights.count) }
        let origin = placed.map { CGPoint(x: $0.maxX + metrics.columnGap, y: $0.minY) } ?? .zero
        var best = (columns: 1, miss: CGFloat.infinity)
        for columns in 1...heights.count {
            let frames = grid(heights: heights, columns: columns, origin: origin)
            guard let grid = union(frames) else { continue }
            let whole = placed.map { $0.union(grid) } ?? grid
            let shape = (whole.width + margin * 2) / max(whole.height + margin * 2, 1)
            let miss = abs(log(shape / aspect))
            if miss < best.miss - 0.0001 { best = (columns, miss) }
        }
        return best.columns
    }

    /// The smallest rectangle holding all of `rects`, or nil when there are none.
    static func union(_ rects: some Sequence<CGRect>) -> CGRect? {
        rects.reduce(CGRect?.none) { total, rect in total.map { $0.union(rect) } ?? rect }
    }

    /// A first guess at a node's height, close enough that the measured layout barely moves.
    static func estimate(_ node: GraphSpec.Node) -> CGFloat {
        titleHeight + (node.note == nil ? 0 : 48) + CGFloat(node.dials.count) * 44 + (node.dials.isEmpty && node.note == nil ? 0 : 24)
    }

    /// Every drawable wire's curve, by its index in `wires`: from the right end of one node's title row to
    /// the left edge of the next. Wires into the same node land one under another down its left edge,
    /// in the order of where they start, so they don't cross on the way in.
    func curves(_ wires: [GraphSpec.Wire]) -> [Int: WireCurve] {
        var incoming: [String: [Int]] = [:]
        for (index, wire) in wires.enumerated() where wire.from != wire.to && frames[wire.from] != nil && frames[wire.to] != nil {
            incoming[wire.to, default: []].append(index)
        }
        var curves: [Int: WireCurve] = [:]
        for (target, indices) in incoming {
            guard let b = frames[target] else { continue }
            let order = indices.sorted { (frames[wires[$0].from]?.minY ?? 0, $0) < (frames[wires[$1].from]?.minY ?? 0, $1) }
            let top = b.minY + Self.titleHeight / 2
            // Keep every end on the node's edge, closing up when a short node takes many wires.
            let room = max(0, b.maxY - 8 - top)
            let spacing = order.count > 1 ? min(Self.wireSpacing, room / CGFloat(order.count - 1)) : 0
            for (slot, index) in order.enumerated() {
                guard let a = frames[wires[index].from] else { continue }
                curves[index] = WireCurve(start: CGPoint(x: a.maxX, y: a.minY + Self.titleHeight / 2),
                                          end: CGPoint(x: b.minX, y: top + CGFloat(slot) * spacing))
            }
        }
        return curves
    }
}

struct WireCurve: Equatable {
    var start: CGPoint
    var end: CGPoint

    private var pull: CGFloat { Swift.min(Swift.max(abs(end.x - start.x) * 0.5, 40), 160) }
    private var c1: CGPoint { CGPoint(x: start.x + pull, y: start.y) }
    private var c2: CGPoint { CGPoint(x: end.x - pull, y: end.y) }

    var path: Path {
        var path = Path()
        path.move(to: start)
        path.addCurve(to: end, control1: c1, control2: c2)
        return path
    }

    func point(at t: CGFloat) -> CGPoint {
        let u = 1 - t
        let a = u * u * u, b = 3 * u * u * t, c = 3 * u * t * t, d = t * t * t
        return CGPoint(x: a * start.x + b * c1.x + c * c2.x + d * end.x,
                       y: a * start.y + b * c1.y + c * c2.y + d * end.y)
    }

    /// Where a label goes: in the gap just before the node the wire enters, where no node sits.
    /// A wire running backwards takes its middle.
    var labelPoint: CGPoint {
        let target = end.x - GraphLayout.metrics.columnGap / 2
        guard end.x > start.x, target > start.x else { return point(at: 0.5) }
        // x only grows along a forward wire, so halve the interval until x lands on the target.
        var lo: CGFloat = 0, hi: CGFloat = 1
        for _ in 0..<24 {
            let mid = (lo + hi) / 2
            if point(at: mid).x < target { lo = mid } else { hi = mid }
        }
        return point(at: (lo + hi) / 2)
    }
}
