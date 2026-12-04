import AppKit
import LayerThingEngine
import Testing

/// The board's view controller with canvases that have no host (their look folder doesn't exist), so
/// nothing loads a page or a shader.
@MainActor
struct BoardViewControllerTests {
    private func makeBoard(_ positions: [[Double]] = [[0, 0]]) -> (BoardViewController, BoardModel) {
        let specs = positions.enumerated().map { i, p in
            CanvasSpec(id: "c\(i + 1)", look: "/nonexistent-lt-board/look\(i)", size: [1000, 1000], position: p)
        }
        let model = BoardModel(board: Board(canvases: specs, viewport: Viewport(center: [500, 500], zoom: 0.5)), fileURL: nil)
        let controller = BoardViewController(model: model)
        controller.view.frame = NSRect(x: 0, y: 0, width: 1000, height: 700)
        _ = controller.item("c1")
        return (controller, model)
    }

    @Test func revealNeverZooms() {
        let (controller, model) = makeBoard([[0, 0], [5000, 0]])
        let board = controller.boardView
        // Zoomed in on part of c1: revealing it (undo, nudge) leaves the view alone.
        board.setViewport(center: CGPoint(x: 300, y: 300), zoom: 4)
        controller.reveal("c1")
        #expect(board.zoom == 4)
        #expect(board.center == CGPoint(x: 300, y: 300))
        // c2 is off screen: the view pans to it at the same zoom.
        model.selectedID = "c2"
        controller.reveal("c2")
        #expect(board.zoom == 4)
        #expect(board.center == CGPoint(x: 5500, y: 500))
    }

    @Test func zoomInStepsTheLadder() {
        let (controller, _) = makeBoard()
        controller.boardView.setViewport(center: .zero, zoom: 0.4)
        controller.zoomIn()
        #expect(controller.boardView.zoom == 0.5)
        controller.zoomIn()
        #expect(controller.boardView.zoom == 0.67)
        controller.zoomOut()
        controller.zoomOut()
        #expect(controller.boardView.zoom == 0.33)
    }

    @Test func zoomToFitAndSelectionAreTheSameEveryPress() {
        let (controller, model) = makeBoard([[0, 0], [1200, 300]])
        controller.zoomToFit()
        let fit = (controller.boardView.center, controller.boardView.zoom)
        controller.zoomToFit()
        #expect(controller.boardView.center == fit.0 && controller.boardView.zoom == fit.1)
        model.selectedID = "c2"
        controller.zoomToSelection(nil)
        let selection = (controller.boardView.center, controller.boardView.zoom)
        controller.zoomToSelection(nil)
        #expect(controller.boardView.center == selection.0 && controller.boardView.zoom == selection.1)
    }

    @Test func theContextMenuOffersTheCanvasCommands() throws {
        let (controller, _) = makeBoard()
        let menu = try #require(controller.boardView(controller.boardView, menuFor: "c1"))
        let titles = menu.items.filter { !$0.isSeparatorItem }.map(\.title)
        #expect(titles == ["Reload Canvas", "Roll Dials", "Reset Dials", "Duplicate Canvas", "Size", "Zoom to Selection", "Show in Finder", "Close Canvas"])
        #expect(menu.items.first { $0.title == "Size" }?.submenu?.items.count == SizePreset.all.count)
        #expect(menu.items.first { $0.title == "Close Canvas" }?.action == #selector(BoardViewController.closeCanvas(_:)))
    }

    @Test func closeCanvasClosesTheSelection() {
        let (controller, model) = makeBoard([[0, 0], [1200, 0]])
        model.selectedID = "c2"
        controller.closeCanvas(nil)
        #expect(model.canvases.map(\.id) == ["c1"])
    }

    @Test func tabOnAnEmptyBoardMovesOn() {
        let (controller, model) = makeBoard([])
        #expect(!controller.boardView(controller.boardView, selectNext: false))
        #expect(model.selectedID == nil)
    }

    @Test func canvasActionsUseTheSharedNames() {
        let (controller, _) = makeBoard()
        let element = controller.boardViewAccessibilityChildren(controller.boardView).first as? CanvasAccessibilityElement
        #expect(element?.accessibilityCustomActions()?.map(\.name) == ["Zoom to Canvas", "Reload Canvas", "Close Canvas"])
    }

    @Test func theSelectedCanvasIsTheBoardsSelectedChild() {
        let (controller, model) = makeBoard([[0, 0], [1200, 0]])
        model.selectedID = "c2"
        let selected = controller.boardView.accessibilitySelectedChildren()?.compactMap { ($0 as? CanvasAccessibilityElement)?.canvasID }
        #expect(selected == ["c2"])
    }

    @Test func closingTheWindowTearsEveryCanvasDown() {
        let (controller, model) = makeBoard([[0, 0], [1200, 0]])
        #expect(controller.item("c1") != nil)
        controller.tearDownAll()
        #expect(controller.isClosed)
        #expect(controller.item("c1") == nil)
        #expect(controller.awakeCount == 0)
        #expect(controller.boardView.world.subviews.isEmpty)
        // A later change builds nothing again.
        model.remove("c2")
        #expect(controller.item("c1") == nil)
    }
}
