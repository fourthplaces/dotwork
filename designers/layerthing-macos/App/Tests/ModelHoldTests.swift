import Foundation
import LayerThingEngine
import Testing

/// Dials the designer is holding (a slider drag), and Claude's sets that wait for them to let go.
@MainActor
struct ModelHoldTests {
    @Test func claudesSetToAHeldDialWaitsForRelease() {
        let (canvas, _) = ModelFixtures.canvasWithUndo()
        canvas.beginInteractiveEdit("ink")
        canvas.set(["ink": .number(6)])
        let told = canvas.set(["ink": .number(9), "size": .number(2)], origin: .claude)
        // Claude is told what landed now; the held dial isn't in the reply.
        #expect(told["ink"] == nil)
        #expect(told["size"] == .number(2))
        #expect(canvas.values["ink"] == .number(6))
        canvas.endInteractiveEdit("ink")
        #expect(canvas.values["ink"] == .number(9))
        #expect(canvas.lastChanges["ink"]?.origin == .claude)
        #expect(!canvas.isHeld("ink"))
    }

    @Test func undoAfterAHoldTakesClaudesSetFirstThenTheDesignersDrag() {
        let (canvas, undo) = ModelFixtures.canvasWithUndo()
        canvas.beginInteractiveEdit("ink")
        canvas.set(["ink": .number(6)])
        canvas.set(["ink": .number(7)])
        canvas.set(["ink": .number(9)], origin: .claude)
        canvas.endInteractiveEdit("ink")
        #expect(undo.undoActionName == "Change Ink by Claude")
        undo.undo()
        #expect(canvas.values["ink"] == .number(7))
        #expect(undo.undoActionName == "Change Ink")
        undo.undo()
        #expect(canvas.values["ink"] == .number(5))
        #expect(!undo.canUndo)
    }

    @Test func aHoldThatChangesNothingLeavesNoStep() {
        let (canvas, undo) = ModelFixtures.canvasWithUndo()
        canvas.beginInteractiveEdit("ink")
        canvas.endInteractiveEdit("ink")
        #expect(!undo.canUndo)
    }

    @Test func claudesRollAndResetLeaveHeldDials() {
        let (canvas, _) = ModelFixtures.canvasWithUndo(dials: ["ink": .number(7)])
        canvas.beginInteractiveEdit("ink")
        canvas.roll(origin: .claude)
        canvas.reset(origin: .claude)
        #expect(canvas.values["ink"] == .number(7))
    }

    @Test func endAllHoldsLetsGoOfEveryDial() {
        let (canvas, undo) = ModelFixtures.canvasWithUndo()
        canvas.beginInteractiveEdit("ink")
        canvas.beginInteractiveEdit("size")
        canvas.set(["ink": .number(1)])
        canvas.set(["size": .number(3)], origin: .claude)
        canvas.endAllHolds()
        #expect(canvas.heldDials.isEmpty)
        #expect(canvas.values["size"] == .number(3))
        #expect(undo.canUndo)
    }

    @Test func closingACanvasLetsGoOfItsHolds() throws {
        let (board, _) = ModelFixtures.board()
        let (canvas, folder) = try ModelFixtures.addLookCanvas(to: board)
        defer { try? FileManager.default.removeItem(at: folder) }
        canvas.beginInteractiveEdit("ink")
        canvas.set(["ink": .number(2)], origin: .claude)
        board.remove(canvas.id)
        #expect(canvas.heldDials.isEmpty)
        #expect(canvas.values["ink"] == .number(2))
    }
}
