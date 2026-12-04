import AppKit
import LayerThingEngine
import Testing

/// Duplicate, sidebar reordering, paper sizes, Print and Settings.
@MainActor
struct PartsBinTests {
    private func spec(_ board: BoardModel, x: Double = 0) -> CanvasSpec {
        CanvasSpec(id: board.nextCanvasID(), url: "http://localhost:1/", size: [100, 200], position: [x, 0])
    }

    @Test func duplicateCopiesSizeDialsAndLocksBesideTheOriginal() {
        let board = BoardModel(board: Board(), fileURL: nil)
        var original = spec(board)
        original.dials = ["ink": 3]
        original.locked = ["ink"]
        let canvas = board.add(original)
        let copy = board.duplicate(canvas.id)
        #expect(copy?.id != canvas.id)
        #expect(copy?.spec.size == [100, 200])
        #expect(copy?.spec.position == [100 + BoardActions.gap, 0])
        #expect(copy?.spec.dials == ["ink": 3])
        #expect(copy?.spec.locked == ["ink"])
        #expect(copy?.spec.page == canvas.spec.page)
        #expect(board.selectedID == copy?.id)
    }

    @Test func reorderingAPagesCanvasesLeavesOtherPagesWhereTheyWere() {
        let board = BoardModel(board: Board(), fileURL: nil)
        let undo = UndoManager()
        undo.groupsByEvent = false
        board.undoManager = undo
        let a = board.add(spec(board))
        let other = board.addPage(show: false)
        var elsewhere = spec(board)
        elsewhere.page = other.id
        let x = board.add(elsewhere)
        let b = board.add(spec(board))
        let c = board.add(spec(board))
        // Drag the last row to the top.
        board.moveCanvases(from: IndexSet(integer: 2), to: 0)
        #expect(board.pageCanvases.map(\.id) == [c.id, a.id, b.id])
        #expect(board.canvases.map(\.id) == [c.id, x.id, a.id, b.id])
        undo.undo()
        #expect(board.canvases.map(\.id) == [a.id, x.id, b.id, c.id])
    }

    @Test func paperSizesAreAt300PixelsPerInch() {
        let a4 = SizePreset.named("a4"), letter = SizePreset.named("letter"), tabloid = SizePreset.named("tabloid")
        #expect(a4?.width == 2480 && a4?.height == 3508)
        #expect(letter?.width == 2550 && letter?.height == 3300)
        #expect(tabloid?.width == 3300 && tabloid?.height == 5100)
    }

    @Test func printingFitsOneSheetAndTurnsForWideCanvases() {
        let wide = CanvasPrinter.printInfo(for: CGSize(width: 1920, height: 1080), base: NSPrintInfo())
        #expect(wide.orientation == .landscape)
        #expect(wide.horizontalPagination == .fit && wide.verticalPagination == .fit)
        #expect(CanvasPrinter.printInfo(for: CGSize(width: 2480, height: 3508), base: NSPrintInfo()).orientation == .portrait)
    }

    @Test func settingsFallBackToTheirDefaults() throws {
        let defaults = try #require(UserDefaults(suiteName: "lt-settings-\(UUID().uuidString)"))
        #expect(AppSettings.newCanvasSize(defaults).id == "1:1")
        #expect(AppSettings.boardsAsTabs(defaults))
        #expect(AppSettings.liveWebCanvases(defaults) == FreezePolicy.webCap)
        defaults.set("a4", forKey: AppSettings.Key.newCanvasSize)
        defaults.set(99, forKey: AppSettings.Key.liveWebCanvases)
        #expect(AppSettings.newCanvasSize(defaults).id == "a4")
        #expect(AppSettings.liveWebCanvases(defaults) == 24)
        #expect(AppSettings.mcpConfig(cli: "/x/layerthing").contains(#""command": "/x/layerthing""#))
    }

    @Test func aDialsHelpTextIsOptional() throws {
        let look = try LookFile.decodeLook(Data(#"""
        { "name": "T", "outputs": [], "dials": [
          { "id": "a", "type": "number", "default": 1, "help": "How many stripes." },
          { "id": "b", "type": "number", "default": 1 } ] }
        """#.utf8))
        #expect(look.dials.map(\.help) == ["How many stripes.", nil])
        #expect(PanelText.plain(.number(0.5)) == "0.5")
        #expect(PanelText.plain(.number(30)) == "30")
        #expect(PanelText.plain(.string("#ff00aa")) == "#ff00aa")
    }
}

@MainActor
struct SavePNGNameTests {
    @Test func theSuggestedNameHasTheTitleAndSize() {
        #expect(BoardWindowController.pngName(title: "Flux", width: 1080, height: 1350) == "Flux-1080x1350.png")
        #expect(BoardWindowController.pngName(title: "http://localhost:5173/", width: 10, height: 10) == "http   localhost 5173-10x10.png")
        #expect(BoardWindowController.pngName(title: "/", width: 1, height: 1) == "Canvas-1x1.png")
    }
}
