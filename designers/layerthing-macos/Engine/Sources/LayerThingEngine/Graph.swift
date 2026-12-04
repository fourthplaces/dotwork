import CoreGraphics
import Foundation

/// A look's node view, from `graph.json`: boxes that each show some dials, and wires between them.
/// Nothing runs it; it only arranges the dials. See "graph.json" in docs/CONTRACT.md.
public struct GraphSpec: Codable, Hashable, Sendable {
    public var format: String = "layerthing.graph"
    public var version: Int = 1
    public var nodes: [Node]
    public var wires: [Wire]

    public init(nodes: [Node] = [], wires: [Wire] = []) {
        self.nodes = nodes
        self.wires = wires
    }

    enum CodingKeys: String, CodingKey {
        case format, version, nodes, wires
    }

    public init(from decoder: Decoder) throws {
        let keyed = try decoder.container(keyedBy: CodingKeys.self)
        format = try keyed.decodeIfPresent(String.self, forKey: .format) ?? "layerthing.graph"
        version = try keyed.decodeIfPresent(Int.self, forKey: .version) ?? 1
        nodes = try keyed.decode([Node].self, forKey: .nodes)
        wires = try keyed.decodeIfPresent([Wire].self, forKey: .wires) ?? []
    }

    public func encode(to encoder: Encoder) throws {
        var keyed = encoder.container(keyedBy: CodingKeys.self)
        try keyed.encode(format, forKey: .format)
        try keyed.encode(version, forKey: .version)
        try keyed.encode(nodes, forKey: .nodes)
        try keyed.encode(wires, forKey: .wires)
    }

    /// The first node with this id.
    public func node(_ id: String) -> Node? { nodes.first(where: { $0.id == id }) }

    public struct Node: Codable, Hashable, Sendable, Identifiable {
        public var id: String
        public var title: String
        /// A line under the title saying what the node does.
        public var note: String?
        /// Dial ids, in the order the node shows them.
        public var dials: [String]
        /// `[x, y]` of the top-left corner. Nil means laid out automatically.
        public var position: [Double]?

        public init(id: String, title: String, note: String? = nil, dials: [String] = [], position: [Double]? = nil) {
            self.id = id
            self.title = title
            self.note = note
            self.dials = dials
            self.position = position
        }

        enum CodingKeys: String, CodingKey {
            case id, title, note, dials, position
        }

        /// A hand-written node may leave out its title (the id stands in) and an empty dial list.
        public init(from decoder: Decoder) throws {
            let keyed = try decoder.container(keyedBy: CodingKeys.self)
            id = try keyed.decode(String.self, forKey: .id)
            title = try keyed.decodeIfPresent(String.self, forKey: .title) ?? id
            note = try keyed.decodeIfPresent(String.self, forKey: .note)
            dials = try keyed.decodeIfPresent([String].self, forKey: .dials) ?? []
            position = try keyed.decodeIfPresent([Double].self, forKey: .position)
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

    // MARK: - With no graph.json

    /// The graph a look without graph.json shows: one node per dial group, in the order groups first
    /// appear, holding the group's visible dials. Ungrouped dials share a "Dials" node. No wires.
    public static func fallback(for look: Look) -> GraphSpec {
        var groups: [String] = []
        var members: [String: [String]] = [:]
        for dial in look.dials where dial.hidden != true {
            let group = dial.group ?? "Dials"
            if members[group] == nil { groups.append(group) }
            members[group, default: []].append(dial.id)
        }
        var taken = Set<String>()
        let nodes = groups.map { group -> Node in
            let base = slug(group)
            var id = base
            var copy = 1
            while taken.contains(id) {
                copy += 1
                id = "\(base)-\(copy)"
            }
            taken.insert(id)
            return Node(id: id, title: group, dials: members[group] ?? [])
        }
        return GraphSpec(nodes: nodes, wires: [])
    }

    /// Lowercase ASCII letters and digits, with each run of anything else as one hyphen: "Riso print"
    /// is "riso-print". Nothing left gives "group".
    static func slug(_ text: String) -> String {
        var out = ""
        var pendingHyphen = false
        for scalar in text.lowercased().unicodeScalars {
            let isWordy = (97...122).contains(scalar.value) || (48...57).contains(scalar.value)
            if isWordy {
                if pendingHyphen && !out.isEmpty { out.append("-") }
                pendingHyphen = false
                out.unicodeScalars.append(scalar)
            } else {
                pendingHyphen = true
            }
        }
        return out.isEmpty ? "group" : out
    }

    // MARK: - Layout

    /// Sizes for a plain layout: fixed-width nodes whose heights grow with their note and dials.
    public struct LayoutMetrics: Hashable, Sendable {
        public var nodeWidth: Double = 240
        public var columnGap: Double = 80
        public var rowGap: Double = 40
        public var titleHeight: Double = 40
        public var noteHeight: Double = 36
        public var dialHeight: Double = 28

        public init() {}

        public func height(of node: Node) -> Double {
            titleHeight + (node.note == nil ? 0 : noteHeight) + Double(node.dials.count) * dialHeight
        }
    }

    /// Every node with a position: the ones that have one keep it; the rest go in a column per wire
    /// depth, stacked in file order. A node with its own position still takes its place in its column's
    /// stack, so the nodes after it don't move when it's dragged.
    public func laidOut(_ metrics: LayoutMetrics = LayoutMetrics()) -> GraphSpec {
        let depth = depths()
        var columnTop: [Int: Double] = [:]
        var out = self
        for index in out.nodes.indices {
            let node = out.nodes[index]
            let column = depth[node.id] ?? 0
            let top = columnTop[column] ?? 0
            if node.position?.count != 2 {
                let x = Double(column) * (metrics.nodeWidth + metrics.columnGap)
                out.nodes[index].position = [x, top]
            }
            columnTop[column] = top + metrics.height(of: node) + metrics.rowGap
        }
        return out
    }

    /// Each node's column: the longest chain of wires leading into it. Self-wires, wires to or from
    /// nodes that don't exist, and wires that close a loop (found walking the nodes and their wires in
    /// file order) don't count.
    public func depths() -> [String: Int] {
        var known: [String] = []
        var seen = Set<String>()
        for node in nodes where seen.insert(node.id).inserted { known.append(node.id) }

        var outgoing: [String: [String]] = [:]
        for wire in wires where wire.from != wire.to && seen.contains(wire.from) && seen.contains(wire.to) {
            outgoing[wire.from, default: []].append(wire.to)
        }

        // Walk depth-first without recursion; an edge into a node still on the walk closes a loop.
        enum Mark { case open, done }
        var mark: [String: Mark] = [:]
        var kept: [String: [String]] = [:]      // incoming edges that survive, by target
        for root in known where mark[root] == nil {
            var stack: [(id: String, next: Int)] = [(root, 0)]
            mark[root] = .open
            while let top = stack.last {
                let targets = outgoing[top.id] ?? []
                if top.next < targets.count {
                    stack[stack.count - 1].next += 1
                    let target = targets[top.next]
                    switch mark[target] {
                    case .open?:
                        continue
                    case .done?:
                        kept[target, default: []].append(top.id)
                    case nil:
                        kept[target, default: []].append(top.id)
                        mark[target] = .open
                        stack.append((target, 0))
                    }
                } else {
                    mark[top.id] = .done
                    stack.removeLast()
                }
            }
        }

        // The kept edges have no loop, so each depth settles once its sources have.
        var depth: [String: Int] = [:]
        func settle(_ id: String) -> Int {
            if let known = depth[id] { return known }
            var pending: [(id: String, sources: [String], next: Int, best: Int)] = [(id, kept[id] ?? [], 0, 0)]
            while var frame = pending.popLast() {
                if frame.next < frame.sources.count {
                    let source = frame.sources[frame.next]
                    if let settled = depth[source] {
                        frame.best = Swift.max(frame.best, settled + 1)
                        frame.next += 1
                        pending.append(frame)
                    } else {
                        pending.append(frame)
                        pending.append((source, kept[source] ?? [], 0, 0))
                    }
                } else {
                    depth[frame.id] = frame.best
                }
            }
            return depth[id] ?? 0
        }
        for id in known { _ = settle(id) }
        return depth
    }
}

extension LookFile {
    public static let graphName = "graph.json"

    /// The look's graph.json, or nil when it has none. A file that's there but can't be read throws.
    public static func loadGraph(folder: URL) throws -> GraphSpec? {
        let url = folder.appendingPathComponent(graphName)
        guard FileManager.default.fileExists(atPath: url.path) else { return nil }
        return try decodeGraph(Data(contentsOf: url))
    }

    /// A hand-written graph may leave out `format` and `version`.
    public static func decodeGraph(_ data: Data) throws -> GraphSpec {
        try JSONDecoder().decode(GraphSpec.self, from: withHeader(data, format: "layerthing.graph"))
    }
}
