import Foundation
import LayerThingEngine
import Testing

/// Undo names, what undo puts back, and what Activity logs around undo and redo.
@MainActor
struct ModelUndoTests {
    @Test func claudesCanvasStepsAreNamedByClaude() {
        let (board, undo) = ModelFixtures.board()
        let canvas = board.add(ModelFixtures.webSpec(board.nextCanvasID()), origin: .claude)
        #expect(undo.undoActionName == "Add Canvas by Claude")
        canvas.move(to: [5, 5], origin: .claude)
        #expect(undo.undoActionName == "Move Canvas by Claude")
        canvas.resize(to: [200, 200], origin: .claude)
        #expect(undo.undoActionName == "Resize Canvas by Claude")
        board.remove(canvas.id, origin: .claude)
        #expect(undo.undoActionName == "Close Canvas by Claude")
    }

    @Test func claudesDialStepsAreNamedByClaude() {
        let (canvas, undo) = ModelFixtures.canvasWithUndo()
        canvas.set(["ink": .number(7)], origin: .claude)
        #expect(undo.undoActionName == "Change Ink by Claude")
        canvas.roll(origin: .claude)
        #expect(undo.undoActionName == "Roll Dials by Claude")
        canvas.reset(origin: .claude)
        #expect(undo.undoActionName == "Reset Dials by Claude")
    }

    @Test func oneDialsResetIsNamedForTheDial() {
        let (canvas, undo) = ModelFixtures.canvasWithUndo(dials: ["ink": .number(7), "size": .number(7)])
        canvas.reset(["ink"])
        #expect(undo.undoActionName == "Reset Ink")
        canvas.reset(["size"], origin: .claude)
        #expect(undo.undoActionName == "Reset Size by Claude")
    }

    @Test func claudesResetIsLoggedAsAReset() throws {
        let (board, _) = ModelFixtures.board()
        let (canvas, folder) = try ModelFixtures.addLookCanvas(to: board)
        defer { try? FileManager.default.removeItem(at: folder) }
        canvas.set(["ink": .number(7)], origin: .claude)
        canvas.reset(["ink"], origin: .claude)
        let entry = try #require(board.activity.first)
        #expect(entry.kind == .reset)
        #expect(entry.origin == .claude)
    }

    @Test func revertingACloseIsRestoreCanvasAndIsLogged() throws {
        let (board, undo) = ModelFixtures.board()
        let canvas = board.add(ModelFixtures.webSpec("c1"))
        board.remove("c1")
        let closed = try #require(board.activity.first { $0.kind == .close })
        board.revert(closed)
        #expect(board.canvas("c1") === canvas)
        #expect(undo.undoActionName == "Restore Canvas")
        #expect(board.activity.first?.summary.hasPrefix("Restored") == true)
        #expect(board.activity.first?.origin == .designer)
        undo.undo()
        #expect(board.canvas("c1") == nil)
    }

    @Test func undoAndRedoLogNothing() {
        let (board, undo) = ModelFixtures.board()
        let canvas = board.add(ModelFixtures.webSpec("c1"), origin: .claude)
        canvas.move(to: [30, 30], origin: .claude)
        let count = board.activity.count
        undo.undo()
        #expect(canvas.spec.position == [0, 0])
        undo.undo()
        #expect(board.canvases.isEmpty)
        undo.redo()
        undo.redo()
        #expect(canvas.spec.position == [30, 30])
        #expect(board.activity.count == count)
    }

    @Test func lockIsUndoable() {
        let (canvas, undo) = ModelFixtures.canvasWithUndo()
        canvas.toggleLock("ink")
        #expect(canvas.locked == ["ink"])
        #expect(undo.undoActionName == "Lock Ink")
        undo.undo()
        #expect(canvas.locked.isEmpty)
        #expect(canvas.spec.locked == nil)
        #expect(undo.redoActionName == "Lock Ink")
        undo.redo()
        #expect(canvas.spec.locked == ["ink"])
        canvas.setLock("ink", false, origin: .claude)
        #expect(undo.undoActionName == "Unlock Ink by Claude")
    }

    @Test func undoClampsToTheDialAsItIsNowAndSkipsDialsThatAreGone() throws {
        let folder = try ModelFixtures.lookFolder(ModelFixtures.lookJSON())
        defer { try? FileManager.default.removeItem(at: folder) }
        let spec = CanvasSpec(id: "c1", look: folder.path, output: .web, size: [100, 100], position: [0, 0])
        let canvas = CanvasModel(spec: spec, lookFolder: folder, look: try LookFile.loadLook(folder: folder))
        let undo = UndoManager()
        undo.groupsByEvent = false
        canvas.undoManager = undo
        canvas.set(["ink": .number(8), "grain": .number(9)], origin: .claude)
        // look.json now caps Ink at 4 and has no Grain.
        let narrower = ModelFixtures.lookJSON(dials: ["size", "tint"]).replacingOccurrences(
            of: #""dials": ["#, with: #""dials": [{"id": "ink", "label": "Ink", "type": "number", "min": 0, "max": 4, "default": 2}, "#)
        try Data(narrower.utf8).write(to: folder.appendingPathComponent(LookFile.lookName))
        try canvas.reloadLook()
        #expect(canvas.values["grain"] == nil)
        canvas.set(["ink": .number(1)], origin: .claude)
        undo.undo()
        #expect(canvas.values["ink"] == .number(4))
        undo.undo()
        #expect(canvas.values["ink"] == .number(4))
        #expect(canvas.values["grain"] == nil)
    }

    @Test func readingTheBoardFileAgainDropsUndoStepsForTheOldCanvases() throws {
        let (board, undo) = ModelFixtures.board()
        let (canvas, folder) = try ModelFixtures.addLookCanvas(to: board)
        defer { try? FileManager.default.removeItem(at: folder) }
        canvas.set(["ink": .number(7)], origin: .claude)
        #expect(undo.canUndo)
        // Revert To, or the file changed on disk: every canvas is a new model.
        board.replace(with: board.board)
        #expect(board.canvases.first !== canvas)
        #expect(!undo.canUndo)
    }
}
