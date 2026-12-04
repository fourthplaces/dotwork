import SwiftUI
import LayerThingEngine

/// A canvas's node view at zoom 1: wires behind, node cards over them, wire labels on top, each card's
/// dials live. Its scroll view handles pan and zoom.
struct GraphCanvas: View {
    enum PanPhase { case began, changed, ended }

    let canvas: CanvasModel
    let viewport: GraphViewport
    /// Called when the content size changes, and with true once every node is measured.
    var onLayout: (CGSize, Bool) -> Void = { _, _ in }
    /// A click on the background or a node's title, so the graph can take keyboard focus (and the zoom keys).
    var onFocus: () -> Void = {}
    /// A drag on the background pans the view.
    var onPan: (PanPhase) -> Void = { _ in }

    @State private var heights: [String: CGFloat] = [:]
    @State private var panning = false

    var body: some View {
        let graph = canvas.viewGraph
        let layout = GraphLayout(graph: graph, fixed: fixedNodes, heights: heights, aspect: viewport.aspect)
        let curves = layout.curves(graph.wires)
        let titles = Dictionary(graph.nodes.map { ($0.id, $0.title) }, uniquingKeysWith: { first, _ in first })
        ZStack(alignment: .topLeading) {
            SwiftUI.Color.clear
                .contentShape(.rect)
                .onTapGesture(perform: onFocus)
                .gesture(pan)
                .accessibilityHidden(true)
            GraphWires(curves: Array(curves.values), size: layout.size, viewport: viewport)
            ForEach(uniqueNodes(graph)) { node in
                let frame = layout.frames[node.id] ?? .zero
                GraphNodeCard(node: node, canvas: canvas, viewport: viewport,
                              from: graph.wires.filter { $0.to == node.id && $0.from != node.id }.compactMap { titles[$0.from] },
                              to: graph.wires.filter { $0.from == node.id && $0.to != node.id }.compactMap { titles[$0.to] },
                              onFocus: onFocus)
                    .frame(width: GraphLayout.metrics.nodeWidth)
                    .fixedSize(horizontal: false, vertical: true)
                    .onGeometryChange(for: CGFloat.self) { $0.size.height } action: { heights[node.id] = $0 }
                    .offset(x: frame.minX, y: frame.minY)
            }
            GraphWireLabels(labels: curves.compactMap { index, curve in
                guard let label = graph.wires[index].label, !label.isEmpty else { return nil }
                return GraphWireLabels.Label(index: index, text: label, point: curve.labelPoint)
            }, size: layout.size)
        }
        .frame(width: layout.size.width, height: layout.size.height, alignment: .topLeading)
        .onChange(of: LayoutReport(size: layout.size, measured: layout.measured), initial: true) { _, report in
            onLayout(report.size, report.measured)
        }
    }

    private var pan: some Gesture {
        DragGesture(minimumDistance: 3)
            .onChanged { _ in
                if !panning {
                    panning = true
                    onFocus()
                    onPan(.began)
                }
                onPan(.changed)
            }
            .onEnded { _ in
                panning = false
                onPan(.ended)
            }
    }

    /// Nodes graph.json placed itself. The rest are laid out here.
    private var fixedNodes: Set<String> {
        Set(canvas.graph?.nodes.filter { $0.position != nil }.map(\.id) ?? [])
    }

    /// A node id used twice shows once, as in the layout.
    private func uniqueNodes(_ graph: GraphSpec) -> [GraphSpec.Node] {
        var seen = Set<String>()
        return graph.nodes.filter { seen.insert($0.id).inserted }
    }

    private struct LayoutReport: Equatable {
        var size: CGSize
        var measured: Bool
    }
}

/// Wires as smooth curves from the right of one node's title to the left edge of the next. They keep
/// the same width on screen at any zoom.
private struct GraphWires: View {
    let curves: [WireCurve]
    let size: CGSize
    let viewport: GraphViewport
    @Environment(\.colorSchemeContrast) private var contrast

    var body: some View {
        let scale = 1 / max(viewport.magnification, 0.05)
        Canvas { context, _ in
            let ink = GraphicsContext.Shading.color(SwiftUI.Color(nsColor: contrast == .increased ? .secondaryLabelColor : .tertiaryLabelColor))
            let dot = 3 * scale
            for curve in curves {
                context.stroke(curve.path, with: ink, lineWidth: 1.5 * scale)
                for p in [curve.start, curve.end] {
                    context.fill(Path(ellipseIn: CGRect(x: p.x - dot, y: p.y - dot, width: dot * 2, height: dot * 2)), with: ink)
                }
            }
        }
        .frame(width: size.width, height: size.height)
        .allowsHitTesting(false)
        .accessibilityHidden(true)
    }
}

/// Wire labels, drawn above the cards so a card never hides one.
private struct GraphWireLabels: View {
    struct Label {
        var index: Int
        var text: String
        var point: CGPoint
    }

    let labels: [Label]
    let size: CGSize

    var body: some View {
        ZStack(alignment: .topLeading) {
            ForEach(labels, id: \.index) { label in
                Text(label.text)
                    .font(.caption)
                    .foregroundStyle(.secondary)
                    .padding(.horizontal, 6)
                    .padding(.vertical, 1)
                    .background(.background, in: .capsule)
                    .overlay(Capsule().strokeBorder(.separator))
                    .fixedSize()
                    .position(label.point)
            }
        }
        .frame(width: size.width, height: size.height, alignment: .topLeading)
        .allowsHitTesting(false)
        .accessibilityHidden(true)
    }
}
