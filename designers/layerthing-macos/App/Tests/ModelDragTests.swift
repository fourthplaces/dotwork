import Foundation
import LayerThingEngine
import Testing

/// A canvas the designer is dragging, and canvases that can't load.
@MainActor
struct ModelDragTests {
    @Test func closingACanvasCancelsItsDrag() {
        let (board, undo) = ModelFixtures.board()
        let canvas = board.add(ModelFixtures.webSpec("c1"))
        canvas.beginInteractiveMove()
        canvas.move(to: [40, 40])
        board.remove("c1")
        #expect(!canvas.isBeingMoved)
        #expect(canvas.spec.position == [0, 0])
        undo.undo()
        #expect(board.canvas("c1")?.spec.position == [0, 0])
    }

    @Test func claudeCantMoveResizeOrCloseACanvasTheDesignerIsDragging() {
        let (board, _) = ModelFixtures.board()
        let canvas = board.add(ModelFixtures.webSpec("c1"))
        canvas.beginInteractiveMove()
        canvas.move(to: [40, 40])
        do {
            try canvas.checkNotMoving()
            Issue.record("Expected a refusal while the designer drags")
        } catch {
            #expect((error as? CommandError)?.message == "The designer is moving c1.")
        }
        canvas.move(to: [500, 500], origin: .claude)
        canvas.resize(to: [300, 300], origin: .claude)
        board.remove("c1", origin: .claude)
        #expect(canvas.spec.position == [40, 40])
        #expect(canvas.spec.size == [100, 100])
        #expect(board.canvas("c1") === canvas)
        canvas.endInteractiveMove()
        #expect(throws: Never.self) { try canvas.checkNotMoving() }
    }

    @Test func aCanvasWithNeitherLookNorURLFailsWithAPlainMessage() {
        let (board, _) = ModelFixtures.board()
        let canvas = board.add(CanvasSpec(id: "c1", size: [100, 100], position: [0, 0]))
        #expect(canvas.status == .failed("This canvas has no look and no url in the board file."))
        #expect(board.activity.contains { $0.kind == .failed })
    }

    @Test func aFailureAtOpenIsLoggedSoItsRecoveryPairsWithIt() {
        let board = BoardModel(board: Board(canvases: [CanvasSpec(id: "c1", look: "/nonexistent-lt-model-test", size: [1, 1], position: [0, 0])]),
                               fileURL: nil)
        #expect(board.activity.map(\.kind) == [.failed])
        board.canvases[0].status = .ready
        #expect(board.activity.map(\.kind) == [.recovered, .failed])
    }
}
