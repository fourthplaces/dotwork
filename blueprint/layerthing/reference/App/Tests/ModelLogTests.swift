import Foundation
import LayerThingEngine
import Testing

/// Page log lines: stable ids, errors counted since the last load, and one problem count per board.
@MainActor
struct ModelLogTests {
    private func webCanvas() -> CanvasModel {
        CanvasModel(spec: ModelFixtures.webSpec("c1"), lookFolder: nil, look: nil)
    }

    @Test func linesKeepTheirIDsWhenOlderLinesDropOff() throws {
        let canvas = webCanvas()
        for i in 0..<CanvasModel.logLimit { canvas.log(level: "info", text: "\(i)") }
        let last = try #require(canvas.logs.last).id
        canvas.log(level: "info", text: "one more")
        #expect(canvas.logs.count == CanvasModel.logLimit)
        #expect(canvas.logs.dropLast().last?.id == last)
        #expect(Set(canvas.logs.map(\.id)).count == canvas.logs.count)
    }

    @Test func aReloadStartsANewStretch() {
        let canvas = webCanvas()
        #expect(canvas.lastLoad == nil)
        canvas.log(level: "error", text: "boom")
        canvas.log(level: "info", text: "fine")
        #expect(canvas.errorsSinceLoad.map(\.text) == ["boom"])
        canvas.requestReload()
        #expect(canvas.lastLoad != nil)
        #expect(canvas.errorsSinceLoad.isEmpty)
        #expect(canvas.logs.count == 2)
        canvas.log(level: "error", text: "again")
        #expect(canvas.errorsSinceLoad.map(\.text) == ["again"])
    }

    @Test func startingToLoadStartsANewStretch() {
        let canvas = webCanvas()
        canvas.status = .ready
        canvas.log(level: "error", text: "old")
        canvas.status = .loading
        #expect(canvas.errorsSinceLoad.isEmpty)
        canvas.log(level: "error", text: "new")
        // Loading again while already loading (a retry) keeps the stretch.
        canvas.status = .loading
        #expect(canvas.errorsSinceLoad.map(\.text) == ["new"])
    }

    @Test func aStretchCountsOnlyLinesStillKept() {
        let canvas = webCanvas()
        for _ in 0..<(CanvasModel.logLimit + 20) { canvas.log(level: "error", text: "x") }
        #expect(canvas.errorsSinceLoad.count == CanvasModel.logLimit)
    }

    @Test func clearLogsEmptiesTheLogAndItsCount() {
        let canvas = webCanvas()
        canvas.log(level: "error", text: "boom")
        canvas.clearLogs()
        #expect(canvas.logs.isEmpty)
        #expect(canvas.errorsSinceLoad.isEmpty)
        canvas.log(level: "error", text: "later")
        #expect(canvas.errorsSinceLoad.map(\.text) == ["later"])
    }

    @Test func problemCountIsFailedCanvasesPlusErrorsSinceLoad() {
        let (board, _) = ModelFixtures.board()
        let a = board.add(ModelFixtures.webSpec("c1"))
        let b = board.add(ModelFixtures.webSpec("c2"))
        a.status = .failed("Can't connect")
        b.status = .ready
        b.log(level: "error", text: "one")
        b.log(level: "error", text: "two")
        b.log(level: "warn", text: "not counted")
        #expect(board.problemCount == 3)
        b.requestReload()
        #expect(board.problemCount == 1)
        a.status = .ready
        #expect(board.problemCount == 0)
    }
}
