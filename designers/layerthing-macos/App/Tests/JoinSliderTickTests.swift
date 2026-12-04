import Foundation
import LayerThingEngine
import Testing

/// A slider tick changes the dial and the picture, not the canvas's spec: everything that reads `spec`
/// (the canvas list, the canvas's frame on the board) stays put until the designer lets go.
@MainActor
struct JoinSliderTickTests {
    /// What the canvas list reads from a canvas.
    private func readSidebar(_ canvas: CanvasModel) {
        // One tracked read of `spec` (as the list does), then its fields; bound and kept alive
        // rather than discarded, which crashes the Swift 6.2.4 assertion-enabled compiler.
        let spec = canvas.spec
        withExtendedLifetime((spec.url, spec.width, spec.height, canvas.title)) {}
    }

    @Test func aTickInsideAHoldLeavesSpecReadersAlone() {
        let (canvas, _) = ModelFixtures.canvasWithUndo()
        canvas.beginInteractiveEdit("ink")
        #expect(!JoinObservation.changes({ readSidebar(canvas) }, when: { canvas.set(["ink": .number(6)]) }))
        #expect(!JoinObservation.changes({ readSidebar(canvas) }, when: { canvas.set(["ink": .number(7)]) }))
        #expect(canvas.values["ink"] == .number(7))
        // The release writes the overrides once.
        #expect(JoinObservation.changes({ readSidebar(canvas) }, when: { canvas.endInteractiveEdit("ink") }))
        #expect(canvas.spec.dials?["ink"] == .number(7))
    }

    @Test func theBoardFileHasTheDraggedValueMidHold() throws {
        let (board, _) = ModelFixtures.board()
        let (canvas, folder) = try ModelFixtures.addLookCanvas(to: board)
        defer { try? FileManager.default.removeItem(at: folder) }
        var saves = 0
        board.onChange = { saves += 1 }
        canvas.beginInteractiveEdit("ink")
        canvas.set(["ink": .number(8)])
        #expect(saves == 0)
        #expect(board.board.canvases.first?.dials?["ink"] == .number(8))
        canvas.endInteractiveEdit("ink")
        #expect(saves == 1)
        #expect(canvas.spec.dials?["ink"] == .number(8))
    }

    @Test func editsOutsideAHoldStillSaveAtOnce() {
        let canvas = ModelFixtures.canvas()
        var saves = 0
        canvas.onSpecChanged = { saves += 1 }
        canvas.set(["size": .number(2)])
        #expect(canvas.spec.dials?["size"] == .number(2))
        #expect(saves == 1)
    }

    @Test func aPageReloadMidHoldKeepsTheDraggedValue() throws {
        let canvas = ModelFixtures.canvas()
        canvas.declare([DialSpec(id: "speed", type: .number, min: 0, max: 10, default: 1)])
        canvas.beginInteractiveEdit("speed")
        canvas.set(["speed": .number(4)])
        canvas.declare([DialSpec(id: "speed", type: .number, min: 0, max: 10, default: 1)])
        #expect(canvas.values["speed"] == .number(4))
    }
}
