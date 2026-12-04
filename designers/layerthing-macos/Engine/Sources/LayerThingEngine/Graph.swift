import Foundation

/// The node view of a look (`graph.json`): nodes holding dials, and wires between them. A view
/// only: nothing runs it, and it needn't match the code. See "graph.json" in docs/CONTRACT.md.
public struct GraphSpec: Codable, Hashable, Sendable {
    public var format: String = "layerthing.graph"
    public var version: Int = 1
    public var nodes: [Node]
    public var wires: [Wire]

    public init(nodes: [Node], wires: [Wire] = []) {
        self.nodes = nodes
        self.wires = wires
    }

    public struct Node: Codable, Hashable, Sendable, Identifiable {
        public var id: String
        public var title: String
        public var note: String?
        /// Dial ids, in the order the node shows them.
        public var dials: [String]
        /// Top-left corner, [x, y], in node-view points (1 unit = 1 point at zoom 1, y down).
        /// Nil means "lay it out for me"; see `laidOut(_:)`.
        public var position: [Double]?

        public init(id: String, title: String, note: String? = nil, dials: [String] = [], position: [Double]? = nil) {
            self.id = id
            self.title = title
            self.note = note
            self.dials = dials
            self.position = position
        }

        /// Hand-written nodes may leave out `title` (it defaults to the id) and `dials`.
        public init(from decoder: Decoder) throws {
            let c = try decoder.container(keyedBy: CodingKeys.self)
            id = try c.decode(String.self, forKey: .id)
            title = try c.decodeIfPresent(String.self, forKey: .title) ?? id
            note = try c.decodeIfPresent(String.self, forKey: .note)
            dials = try c.decodeIfPresent([String].self, forKey: .dials) ?? []
            position = try c.decodeIfPresent([Double].self, forKey: .position)
        }
    }

    public struct Wire: Codable, Hashable, Sendable {
        public var from: String
        public var to: String
        public var label: String?

        public init(from: String, to: String, label: String? = nil) {
            self.from = from
            self.to = to
            self.label = label
        }
    }

    public func node(_ id: String) -> Node? { nodes.first { $0.id == id } }
}

// MARK: - Fallback

extension GraphSpec {
    /// The view for a look with no graph.json: one node per dial group, in the order groups first
    /// appear, unwired. Hidden dials are left out, and a group with only hidden dials gets no node.
    /// Dials with no group go on a "Dials" node, as in the panel.
    public static func fallback(for look: Look) -> GraphSpec {
        var order: [String] = []
        var dials: [String: [String]] = [:]
        for dial in look.dials where dial.hidden != true {
            let group = dial.group ?? "Dials"
            if dials[group] == nil { order.append(group) }
            dials[group, default: []].append(dial.id)
        }
        var used = Set<String>()
        let nodes = order.map { group -> Node in
            var id = slug(group)
            if used.contains(id) {
                var n = 2
                while used.contains("\(id)-\(n)") { n += 1 }
                id = "\(id)-\(n)"
            }
            used.insert(id)
            return Node(id: id, title: group, dials: dials[group] ?? [])
        }
        return GraphSpec(nodes: nodes)
    }

    /// "Riso print" -> "riso-print".
    static func slug(_ text: String) -> String {
        let words = text.lowercased().split { !($0.isLetter || $0.isNumber) }
        return words.isEmpty ? "group" : words.joined(separator: "-")
    }
}

// MARK: - Layout

extension GraphSpec {
    /// Sizes the layout assumes, in node-view points. The defaults suit a 240-point-wide node with a
    /// title row and one row per dial; pass the view's real sizes if they differ.
    public struct LayoutMetrics: Hashable, Sendable {
        public var nodeWidth: Double = 240
        public var columnGap: Double = 80
        public var rowGap: Double = 40
        public var titleHeight: Double = 40
        public var noteHeight: Double = 36
        public var dialHeight: Double = 28

        public init() {}

        /// How tall a node is expected to be.
        public func height(of node: Node) -> Double {
            titleHeight + (node.note == nil ? 0 : noteHeight) + Double(node.dials.count) * dialHeight
        }
    }

    /// The graph with every missing position filled in; nodes that have one keep it.
    /// Columns go left to right by wire depth (the longest chain of wires leading into a node, so
    /// sources sit in column 0). Within a column, nodes stack top to bottom in file order. Column x
    /// is `depth * (nodeWidth + columnGap)`; the first node in each column sits at y = 0. Placement
    /// ignores nodes that already have positions, so a mix may overlap.
    public func laidOut(_ metrics: LayoutMetrics = LayoutMetrics()) -> GraphSpec {
        let depth = depths()
        var nextY: [Int: Double] = [:]
        var out = self
        for index in out.nodes.indices {
            let node = out.nodes[index]
            let column = depth[node.id] ?? 0
            let y = nextY[column] ?? 0
            nextY[column] = y + metrics.height(of: node) + metrics.rowGap
            if node.position == nil {
                out.nodes[index].position = [Double(column) * (metrics.nodeWidth + metrics.columnGap), y]
            }
        }
        return out
    }

    /// Each node's column: the longest chain of wires leading into it. Wires that close a loop
    /// (found walking nodes and wires in file order) and wires to unknown nodes are ignored.
    public func depths() -> [String: Int] {
        var ids: [String] = []
        for node in nodes where !ids.contains(node.id) { ids.append(node.id) }
        let known = Set(ids)
        var outgoing: [String: [String]] = [:]
        for wire in wires where known.contains(wire.from) && known.contains(wire.to) && wire.from != wire.to {
            outgoing[wire.from, default: []].append(wire.to)
        }

        // Depth-first in file order: drop wires back into the current path, and collect a
        // finishing order whose reverse is a topological order of what's left.
        enum Mark { case active, done }
        var marks: [String: Mark] = [:]
        var finished: [String] = []
        var kept: [String: [String]] = [:]
        func visit(_ id: String) {
            marks[id] = .active
            for next in outgoing[id] ?? [] {
                switch marks[next] {
                case .active?: continue
                case .done?: kept[id, default: []].append(next)
                case nil:
                    kept[id, default: []].append(next)
                    visit(next)
                }
            }
            marks[id] = .done
            finished.append(id)
        }
        for id in ids where marks[id] == nil { visit(id) }

        var depth: [String: Int] = [:]
        for id in ids { depth[id] = 0 }
        for id in finished.reversed() {
            for next in kept[id] ?? [] { depth[next] = max(depth[next] ?? 0, (depth[id] ?? 0) + 1) }
        }
        return depth
    }
}

extension LookFile {
    public static let graphName = "graph.json"

    /// The look's node view, or nil when the folder has no graph.json. Throws when the file is there
    /// but can't be read. Hand-written files may leave out `format` and `version`.
    public static func loadGraph(folder: URL) throws -> GraphSpec? {
        let url = folder.appendingPathComponent(graphName)
        guard FileManager.default.fileExists(atPath: url.path) else { return nil }
        return try decodeGraph(Data(contentsOf: url))
    }

    public static func decodeGraph(_ data: Data) throws -> GraphSpec {
        try JSONDecoder().decode(GraphSpec.self, from: withHeader(data, format: "layerthing.graph"))
    }
}
