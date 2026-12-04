import AppKit
import Foundation
import LayerThingEngine
import Testing

/// The board document's edited state. These documents have no file and no window, and never save.
@MainActor
struct ModelDocumentTests {
    /// The document hears about undo groups through notifications; give the main run loop a turn.
    private func settle() async throws {
        try await Task.sleep(for: .milliseconds(100))
    }

    @Test func undoingBackToTheSavedBoardLeavesItUnedited() async throws {
        let document = BoardDocument()
        defer { document.cancelScheduledSave() }
        let undo = try #require(document.undoManager)
        #expect(!document.isDocumentEdited)
        let canvas = document.model.add(ModelFixtures.webSpec("c1"))
        try await settle()
        #expect(document.isDocumentEdited)
        canvas.move(to: [10, 10], origin: .claude)
        try await settle()
        undo.undo()
        undo.undo()
        try await settle()
        #expect(!document.isDocumentEdited)
        undo.redo()
        try await settle()
        #expect(document.isDocumentEdited)
    }
}

/// Moving the board file writes it again, so its relative look paths follow. Everything lives in a fresh
/// temporary folder.
@MainActor
struct ModelDocumentMoveTests {
    @Test func movingTheBoardFileRewritesItsLookPaths() async throws {
        let root = FileManager.default.temporaryDirectory.appendingPathComponent("lt-model-tests-\(UUID().uuidString)")
        defer { try? FileManager.default.removeItem(at: root) }
        let look = root.appendingPathComponent("looks/a")
        try FileManager.default.createDirectory(at: look, withIntermediateDirectories: true)
        try Data(ModelFixtures.lookJSON().utf8).write(to: look.appendingPathComponent(LookFile.lookName))
        let boards = root.appendingPathComponent("boards")
        try FileManager.default.createDirectory(at: boards, withIntermediateDirectories: true)
        let first = boards.appendingPathComponent("x.layerthing")
        let board = Board(canvases: [CanvasSpec(id: "c1", look: "../looks/a", output: .web, size: [100, 100], position: [0, 0])])
        try LookFile.encode(board).write(to: first)

        let document = try BoardDocument(contentsOf: first, ofType: BoardDocument.typeName)
        defer { document.cancelScheduledSave() }
        #expect(document.model.canvases.first?.status.isFailure == false)
        let deeper = root.appendingPathComponent("moved/deeper")
        try FileManager.default.createDirectory(at: deeper, withIntermediateDirectories: true)
        let second = deeper.appendingPathComponent("x.layerthing")
        try FileManager.default.moveItem(at: first, to: second)
        document.fileURL = second

        try await Task.sleep(for: BoardDocument.savePause + .milliseconds(700))
        let written = try LookFile.decodeBoard(Data(contentsOf: second))
        #expect(written.canvases.first?.look == "../../looks/a")
        #expect(!document.isDocumentEdited)
    }

    @Test func aQuietWriteLeavesAnOutsideEditAlone() async throws {
        let root = FileManager.default.temporaryDirectory.appendingPathComponent("lt-model-tests-\(UUID().uuidString)")
        defer { try? FileManager.default.removeItem(at: root) }
        try FileManager.default.createDirectory(at: root, withIntermediateDirectories: true)
        let url = root.appendingPathComponent("x.layerthing")
        try LookFile.encode(Board(canvases: [ModelFixtures.webSpec("c1")])).write(to: url)
        let document = try BoardDocument(contentsOf: url, ofType: BoardDocument.typeName)
        defer { document.cancelScheduledSave() }

        // Someone else (Claude, git) rewrites the file; then the designer pans, which only writes quietly.
        try LookFile.encode(Board(canvases: [ModelFixtures.webSpec("c9")])).write(to: url)
        try FileManager.default.setAttributes([.modificationDate: Date().addingTimeInterval(10)], ofItemAtPath: url.path)
        document.model.setViewport(Viewport(center: [5, 5], zoom: 1))

        try await Task.sleep(for: BoardDocument.savePause + .milliseconds(700))
        let onDisk = try LookFile.decodeBoard(Data(contentsOf: url))
        #expect(onDisk.canvases.map(\.id) == ["c9"])
        #expect(!document.saveFailureShown)
    }
}
