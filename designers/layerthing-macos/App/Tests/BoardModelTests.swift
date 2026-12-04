import Foundation
import LayerThingEngine
import Testing

/// The app's model, compiled into this bundle (no host app, so nothing launches or shows a window).
@MainActor
struct BoardModelTests {
    @Test func aNewBoardStartsEmptyWithNothingSelected() {
        let board = BoardModel(board: Board(), fileURL: nil)
        #expect(board.canvases.isEmpty)
        #expect(board.selected == nil)
    }

    @Test func addingAndClosingACanvasCanBeUndone() {
        let board = BoardModel(board: Board(), fileURL: nil)
        let undo = UndoManager()
        undo.groupsByEvent = false
        board.undoManager = undo
        let canvas = board.add(CanvasSpec(id: board.nextCanvasID(), url: "http://localhost:1/", size: [1080, 1080], position: [0, 0]))
        #expect(board.canvases.map(\.id) == [canvas.id])
        board.remove(canvas.id)
        #expect(board.canvases.isEmpty)
        undo.undo()
        #expect(board.canvases.map(\.id) == [canvas.id])
    }
}
