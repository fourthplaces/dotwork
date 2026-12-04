import Foundation
import LayerThingEngine
import Testing

/// Pages: named groups of canvases on a board, one showing at a time.
@MainActor
struct PageTests {
    private func spec(_ board: BoardModel, page: String? = nil) -> CanvasSpec {
        CanvasSpec(id: board.nextCanvasID(), page: page, url: "http://localhost:1/", size: [100, 100], position: [0, 0])
    }

    private func undoing(_ board: BoardModel) -> UndoManager {
        let undo = UndoManager()
        undo.groupsByEvent = false
        board.undoManager = undo
        return undo
    }

    @Test func aBoardWithNoPagesHasOneAndWritesBackTheOldWay() throws {
        let old = Board(canvases: [CanvasSpec(id: "c1", url: "http://localhost:1/", size: [100, 100], position: [0, 0])],
                        viewport: Viewport(center: [5, 5], zoom: 1))
        let board = BoardModel(board: old, fileURL: nil)
        #expect(board.pages.map(\.id) == ["p1"])
        #expect(board.pageCanvases.map(\.id) == ["c1"])
        let written = board.board
        #expect(written.pages == nil)
        #expect(written.page == nil)
        #expect(written.canvases.first?.page == nil)
        #expect(written.viewport == Viewport(center: [5, 5], zoom: 1))
    }

    @Test func aNewCanvasGoesOnTheShowingPageAndOnlyThatPageShows() {
        let board = BoardModel(board: Board(), fileURL: nil)
        let first = board.add(spec(board))
        let page = board.addPage()
        #expect(board.pageID == page.id)
        #expect(board.pageCanvases.isEmpty)
        let second = board.add(spec(board))
        #expect(second.spec.page == page.id)
        #expect(board.pageCanvases.map(\.id) == [second.id])
        board.showPage("p1")
        #expect(board.pageCanvases.map(\.id) == [first.id])
        #expect(board.canvases.count == 2)
    }

    @Test func eachPageKeepsItsOwnViewAndTheFileKeepsThem() throws {
        let board = BoardModel(board: Board(), fileURL: nil)
        board.needsFit = false
        board.setViewport(Viewport(center: [10, 20], zoom: 2))
        let page = board.addPage(name: "Phone")
        board.needsFit = false
        board.setViewport(Viewport(center: [7, 7], zoom: 0.25))
        board.showPage("p1")
        #expect(board.viewport == Viewport(center: [10, 20], zoom: 2))
        let written = try LookFile.decodeBoard(LookFile.encodeBoard(board.board))
        #expect(written.page == "p1")
        #expect(written.pages?.map(\.name) == ["Page 1", "Phone"])
        #expect(written.pages?.last?.viewport == Viewport(center: [7, 7], zoom: 0.25))
        let again = BoardModel(board: written, fileURL: nil)
        again.showPage(page.id)
        #expect(again.viewport == Viewport(center: [7, 7], zoom: 0.25))
        #expect(!again.needsFit)
    }

    @Test func showingAnotherPageDropsASelectionLeftBehind() {
        let board = BoardModel(board: Board(), fileURL: nil)
        let canvas = board.add(spec(board))
        board.selectedID = canvas.id
        board.addPage()
        #expect(board.selectedID == nil)
        board.reveal(canvas.id)
        #expect(board.pageID == "p1")
        #expect(board.selectedID == canvas.id)
    }

    @Test func deletingAPageClosesItsCanvasesAndUndoBringsThemBack() {
        let board = BoardModel(board: Board(), fileURL: nil)
        let undo = undoing(board)
        let kept = board.add(spec(board))
        let page = board.addPage(name: "Scratch")
        let gone = board.add(spec(board))
        board.removePage(page.id)
        #expect(board.pages.map(\.id) == ["p1"])
        #expect(board.canvases.map(\.id) == [kept.id])
        #expect(board.pageID == "p1")
        undo.undo()
        #expect(board.pages.map(\.name) == ["Page 1", "Scratch"])
        #expect(board.canvases.map(\.id) == [kept.id, gone.id])
        #expect(board.pageID == page.id)
        // The last page can't be deleted.
        board.removePage(page.id)
        board.removePage("p1")
        #expect(board.pages.count == 1)
    }

    @Test func aDeletedPagesIdIsNotUsedAgain() {
        let board = BoardModel(board: Board(), fileURL: nil)
        let second = board.addPage()
        board.removePage(second.id)
        #expect(board.addPage().id != second.id)
    }

    @Test func movingACanvasToAnotherPageCanBeUndone() {
        let board = BoardModel(board: Board(), fileURL: nil)
        let undo = undoing(board)
        let canvas = board.add(spec(board))
        let page = board.addPage(show: false)
        board.selectedID = canvas.id
        board.move(canvas.id, toPage: page.id)
        #expect(board.pageCanvases.isEmpty)
        #expect(board.selectedID == nil)
        #expect(board.canvases(onPage: page.id).map(\.id) == [canvas.id])
        undo.undo()
        #expect(board.pageCanvases.map(\.id) == [canvas.id])
    }

    @Test func renamingAndReorderingPages() {
        let board = BoardModel(board: Board(), fileURL: nil)
        let undo = undoing(board)
        let second = board.addPage(show: false)
        board.renamePage(second.id, to: "  Phone ")
        #expect(board.page(second.id)?.name == "Phone")
        board.renamePage(second.id, to: "   ")
        #expect(board.page(second.id)?.name == "Phone")
        board.movePages(from: IndexSet(integer: 1), to: 0)
        #expect(board.pages.map(\.id) == [second.id, "p1"])
        undo.undo()
        #expect(board.pages.map(\.id) == ["p1", second.id])
        #expect(board.findPage("Phone")?.id == second.id)
    }

    @Test func aCanvasNamingAPageTheBoardLacksGoesOnTheFirstPage() {
        let file = Board(canvases: [CanvasSpec(id: "c1", page: "nope", url: "http://localhost:1/", size: [100, 100], position: [0, 0])],
                         pages: [PageSpec(id: "a", name: "A"), PageSpec(id: "b", name: "B")], page: "b")
        let board = BoardModel(board: file, fileURL: nil)
        #expect(board.pageID == "b")
        #expect(board.canvases(onPage: "a").map(\.id) == ["c1"])
    }
}
