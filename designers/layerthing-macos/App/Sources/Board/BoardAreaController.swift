import AppKit
import SwiftUI

/// The middle of the window: the board, or in its place the selected canvas's graph at full size.
/// The board stays loaded underneath, so going back is instant and nothing reloads.
final class BoardAreaController: NSViewController {
    let board: BoardViewController
    private let graph: NSHostingController<GraphArea>
    private(set) var showsGraph = false

    init(board: BoardViewController, model: BoardModel) {
        self.board = board
        // The Show Board button goes through the responder chain, so the menu and toolbar stay in step.
        graph = NSHostingController(rootView: GraphArea(board: model))
        graph.sizingOptions = []
        super.init(nibName: nil, bundle: nil)
    }

    required init?(coder: NSCoder) { fatalError("not used") }

    override func loadView() {
        view = NSView()
        for child in [board, graph] as [NSViewController] {
            addChild(child)
            child.view.translatesAutoresizingMaskIntoConstraints = false
            view.addSubview(child.view)
            NSLayoutConstraint.activate([
                child.view.leadingAnchor.constraint(equalTo: view.leadingAnchor),
                child.view.trailingAnchor.constraint(equalTo: view.trailingAnchor),
                child.view.topAnchor.constraint(equalTo: view.topAnchor),
                child.view.bottomAnchor.constraint(equalTo: view.bottomAnchor),
            ])
        }
        graph.view.isHidden = true
    }

    /// Show the graph in place of the board, or the board again, and move the focus with it.
    func setShowsGraph(_ shown: Bool) {
        guard shown != showsGraph else { return }
        showsGraph = shown
        _ = view
        graph.view.isHidden = !shown
        board.view.isHidden = shown
        guard let window = view.window else { return }
        if shown {
            // Once SwiftUI has built the graph's scroll view.
            DispatchQueue.main.async { [weak self] in
                guard let self, showsGraph, let target = Self.graphView(in: graph.view) else { return }
                window.makeFirstResponder(target)
            }
        } else {
            window.makeFirstResponder(board.boardView)
        }
    }

    private static func graphView(in view: NSView) -> NSView? {
        if view is GraphScrollNSView { return view }
        for subview in view.subviews {
            if let found = graphView(in: subview) { return found }
        }
        return nil
    }
}

/// The graph at full size: a bar naming the canvas, then its nodes. It follows the sidebar's selection.
struct GraphArea: View {
    let board: BoardModel
    /// Lives as long as the window, so the graph's zoom and scroll outlast a trip back to the board.
    @State private var viewport = GraphViewport()

    var body: some View {
        VStack(spacing: 0) {
            HStack(spacing: 10) {
                Button("Show Board", systemImage: "chevron.backward") {
                    NSApp.sendAction(#selector(BoardWindowController.toggleGraph(_:)), to: nil, from: nil)
                }
                .help("Back to the board")
                if let canvas = board.selected {
                    GraphBar(canvas: canvas, viewport: viewport)
                } else {
                    Spacer()
                }
            }
            .controlSize(.small)
            .padding(.horizontal, 12)
            .padding(.vertical, 6)
            Divider()
            GraphPane(board: board, viewport: viewport)
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity)
        .background(Color(nsColor: .windowBackgroundColor))
    }
}
