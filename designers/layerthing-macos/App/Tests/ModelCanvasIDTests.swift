import Foundation
import LayerThingEngine
import Testing

/// Canvas ids are never reused on a board, and Revert acts only on the canvas an entry is about.
@MainActor
struct ModelCanvasIDTests {
    @Test func idsNeverRepeatAfterACloseOrAnUndo() {
        let (board, undo) = ModelFixtures.board()
        let first = board.add(ModelFixtures.webSpec(board.nextCanvasID()))
        let second = board.add(ModelFixtures.webSpec(board.nextCanvasID()))
        board.remove(second.id)
        let third = board.add(ModelFixtures.webSpec(board.nextCanvasID()))
        #expect(third.id != second.id)
        undo.undo()
        #expect(board.canvas(third.id) == nil)
        let fourth = board.add(ModelFixtures.webSpec(board.nextCanvasID()))
        #expect(![first.id, second.id, third.id].contains(fourth.id))
    }

    @Test func idsFromTheBoardFileAreNotHandedOutAgain() {
        let board = BoardModel(board: Board(canvases: [ModelFixtures.webSpec("c1"), ModelFixtures.webSpec("c2")]), fileURL: nil)
        board.remove("c2")
        #expect(board.nextCanvasID() != "c2")
    }

    @Test func revertLeavesALaterCanvasWithTheSameIDAlone() throws {
        let (board, _) = ModelFixtures.board()
        let old = board.add(ModelFixtures.webSpec("c1"))
        old.move(to: [50, 50])
        let moved = try #require(board.activity.first { $0.kind == .move })
        board.remove("c1")
        // A board file can name any id, so another canvas can arrive as c1.
        let newer = board.add(ModelFixtures.webSpec("c1", position: [10, 10]))
        #expect(board.activity.first { $0.id == moved.id }?.canRevert == false)
        board.revert(moved)
        #expect(newer.spec.position == [10, 10])
    }

    @Test func revertWorksAgainWhenTheSameCanvasComesBack() throws {
        let (board, undo) = ModelFixtures.board()
        let canvas = board.add(ModelFixtures.webSpec("c1"))
        canvas.move(to: [50, 50])
        let moved = try #require(board.activity.first { $0.kind == .move })
        board.remove("c1")
        undo.undo()
        #expect(board.canvas("c1") === canvas)
        #expect(board.activity.first { $0.id == moved.id }?.canRevert == true)
        board.revert(moved)
        #expect(canvas.spec.position == [0, 0])
    }
}
