import SwiftUI
import LayerThingEngine

/// The graph: the selected canvas's node view, shown in place of the board, the designer's advanced mode of fiddling.
/// A view, not an editor: nodes and wires come from graph.json (or the dial groups) and stay put.
struct GraphPane: View {
    let board: BoardModel
    let viewport: GraphViewport

    var body: some View {
        Group {
            if let canvas = board.selected {
                if canvas.viewGraph.nodes.isEmpty {
                    QuietEmpty("No Nodes", message: "Nodes come from the look's graph.json or its dials.")
                } else {
                    GraphScrollView(canvas: canvas, viewport: viewport)
                }
            } else {
                QuietEmpty("No Selection")
            }
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity)
    }
}

/// The graph's part of its bar: which canvas, where its nodes come from, its status, and zoom.
struct GraphBar: View {
    let canvas: CanvasModel
    let viewport: GraphViewport

    var body: some View {
        HStack(spacing: 6) {
            Text(canvas.title)
                .font(.subheadline.bold())
                .lineLimit(1)
                .truncationMode(.middle)
            // Where the nodes come from: Claude's graph.json, or one node per dial group without it.
            Text(canvas.graph == nil ? "From dial groups" : "From graph.json")
                .font(.subheadline)
                .foregroundStyle(.secondary)
                .lineLimit(1)
            status
            Spacer(minLength: 8)
            if !canvas.viewGraph.nodes.isEmpty {
                Group {
                    Button("Zoom Out", systemImage: "minus.magnifyingglass", action: viewport.zoomOut)
                        .disabled(!viewport.canZoomOut)
                        .help("Zoom Out")
                    Button("Zoom In", systemImage: "plus.magnifyingglass", action: viewport.zoomIn)
                        .disabled(!viewport.canZoomIn)
                        .help("Zoom In")
                    Button("Zoom to Fit", systemImage: "arrow.up.left.and.down.right.magnifyingglass", action: viewport.fit)
                        .help("Zoom to Fit")
                }
                .labelStyle(.iconOnly)
                .buttonStyle(.borderless)
            }
        }
    }

    /// The canvas's status, as the panel shows it, so the graph never looks fine over a broken canvas.
    @ViewBuilder private var status: some View {
        switch canvas.status {
        case .ready:
            EmptyView()
        case .loading:
            HStack(spacing: 4) {
                ProgressView().controlSize(.mini)
                Text("Loading…").foregroundStyle(.secondary)
            }
            .font(.subheadline)
        case .failed(let message):
            Label {
                Text("Error")
            } icon: {
                Image(systemName: "xmark.octagon.fill").foregroundStyle(.red)
            }
                .font(.subheadline)
                .help(message)
                .accessibilityValue(message)
        }
    }
}
