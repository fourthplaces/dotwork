import Foundation
import LayerThingEngine
import Testing

/// The drawer's Activity and Log tables: times, canvas names, copied rows, and log rows that keep their ids.
@MainActor
struct DrawerTablesTests {
    private let gmt = TimeZone(identifier: "GMT")!

    private func date(_ h: Int, _ m: Int, _ s: Int) -> Date {
        var calendar = Calendar(identifier: .gregorian)
        calendar.timeZone = gmt
        return calendar.date(from: DateComponents(year: 2026, month: 12, day: 1, hour: h, minute: m, second: s))!
    }

    @Test func bothTablesShowClockTimeToTheSecond() {
        #expect(DrawerRowText.clock(date(14, 3, 22), locale: Locale(identifier: "en_GB"), timeZone: gmt) == "14:03:22")
        let us = DrawerRowText.clock(date(14, 3, 22), locale: Locale(identifier: "en_US"), timeZone: gmt)
        #expect(us.hasPrefix("2:03:22") && us.hasSuffix("PM"))
    }

    @Test func theHelpTagSaysHowLongAgo() {
        let now = date(14, 10, 0)
        #expect(DrawerRowText.relative(date(14, 7, 0), to: now, locale: Locale(identifier: "en_US")) == "3 minutes ago")
    }

    @Test func canvasesAreNamedByTitleThenId() {
        #expect(DrawerRowText.canvasName(id: "c3", title: "Flux") == "Flux (c3)")
        #expect(DrawerRowText.canvasName(id: "c3", title: nil) == "c3")
        #expect(DrawerRowText.canvasName(id: "c3", title: "c3") == "c3")
    }

    @Test func aCopiedRowIsTabSeparatedOnOneLine() {
        let row = DrawerRowText.copiedRow(["14:03:22", "Flux (c3)", "Error", "line one\nline\ttwo"])
        #expect(row == "14:03:22\tFlux (c3)\tError\tline one line two")
        #expect(DrawerRowText.copiedRows([["a", "b"], ["c", "d"]]) == "a\tb\nc\td")
    }

    private func board() -> (BoardModel, CanvasModel) {
        let board = BoardModel(board: Board(), fileURL: nil)
        let canvas = board.add(CanvasSpec(id: board.nextCanvasID(), url: "http://localhost:1/", size: [1080, 1080], position: [0, 0]))
        return (board, canvas)
    }

    @Test func logRowsKeepTheirIdsWhenOldLinesDropOff() {
        let (_, canvas) = board()
        for n in 0..<CanvasModel.logLimit { canvas.log(level: "info", text: "line \(n)") }
        let before = BoardLogTable.rows([canvas], filter: .all)
        canvas.log(level: "info", text: "one more")
        let after = BoardLogTable.rows([canvas], filter: .all)
        // Every line still kept has the id it had; only the oldest is gone and the newest is new.
        let kept = Dictionary(uniqueKeysWithValues: after.map { ($0.id, $0.text) })
        for row in before.dropLast() where row.date != nil {
            #expect(kept[row.id] == row.text)
        }
        #expect(Set(after.map(\.id)).count == after.count)
        #expect(after.first(where: { $0.date != nil })?.text == "one more")
    }

    @Test func theErrorsFilterShowsErrorsOnly() {
        let (_, canvas) = board()
        canvas.log(level: "info", text: "hello")
        canvas.log(level: "warn", text: "careful")
        canvas.log(level: "error", text: "broken")
        #expect(BoardLogTable.rows([canvas], filter: .errors).map(\.text) == ["broken"])
        #expect(BoardLogTable.rows([canvas], filter: .all).filter { $0.date != nil }.map(\.text) == ["broken", "careful", "hello"])
    }

    @Test func copiedLogRowsCarryTimeCanvasLevelAndText() {
        let (board, canvas) = board()
        canvas.log(level: "error", text: "broken")
        let rows = BoardLogTable.rows([canvas], filter: .errors)
        let fields = BoardLogTable.copiedText(rows, board: board).components(separatedBy: "\t")
        #expect(fields.count == 4)
        #expect(fields[1] == DrawerRowText.canvasName(id: canvas.id, title: canvas.title))
        #expect(fields[2] == "Error" && fields[3] == "broken")
    }

    @Test func copiedActivityRowsCarryTimeCanvasWhoAndChange() {
        let (board, canvas) = board()
        let entry = ActivityEntry(origin: .claude, canvasID: canvas.id, kind: .roll, summary: "Rolled 3 dials", canRevert: false)
        let fields = ActivityTable.copiedText([entry], board: board).components(separatedBy: "\t")
        #expect(fields.count == 4)
        #expect(fields[2] == "Claude" && fields[3] == "Rolled 3 dials")
    }
}
