import Foundation
import LayerThingEngine
import Testing

/// The wiring between lanes: what Claude is told about logs and canvases, what the board file keeps, and
/// when the panel calls a dial default.
@MainActor
struct JoinWiringTests {
    private func webCanvas() -> CanvasModel {
        CanvasModel(spec: ModelFixtures.webSpec("c1"), lookFolder: nil, look: nil)
    }

    @Test func statusReportsOnlyErrorsSinceTheLastLoad() {
        let canvas = webCanvas()
        canvas.log(level: "error", text: "old")
        canvas.requestReload()
        canvas.log(level: "info", text: "fine")
        canvas.log(level: "error", text: "new")
        #expect(AppCommands.errors(canvas, board: "b") == [.string("b c1 page log: new")])
        canvas.status = .failed("Can't connect")
        #expect(AppCommands.errors(canvas, board: "b").first == .string("b c1: Can't connect"))
    }

    @Test func logLinesAreMarkedAsThePagesOwn() {
        let canvas = webCanvas()
        canvas.log(level: "info", text: "hello")
        let line = AppCommands.logs(canvas, level: nil, limit: 10)["lines"]?.array?.first
        #expect(line?["from"] == "page")
        #expect(line?["text"] == "hello")
    }

    @Test func describeIncludesTheCanvasNameWhenItHasOne() {
        var spec = ModelFixtures.webSpec("c1")
        #expect(AppCommands.describe(CanvasModel(spec: spec, lookFolder: nil, look: nil), selected: nil)["name"] == nil)
        spec.name = "Hero"
        #expect(AppCommands.describe(CanvasModel(spec: spec, lookFolder: nil, look: nil), selected: nil)["name"] == "Hero")
    }

    @Test func boardLevelUnknownKeysSurviveASave() throws {
        let data = Data(#"{"format": "layerthing.board", "version": 1, "canvases": [], "future": {"a": 1}}"#.utf8)
        let model = BoardModel(board: try LookFile.decodeBoard(data), fileURL: nil)
        #expect(model.board.unknown["future"] == ["a": 1])
        let written = String(decoding: try LookFile.encodeBoard(model.board), as: UTF8.self)
        #expect(written.contains(#""future""#))

        // Reading the file again takes the new file's keys.
        model.replace(with: try LookFile.decodeBoard(Data(#"{"canvases": [], "other": true}"#.utf8)))
        #expect(model.board.unknown == ["other": true])
    }

    @Test func clearingTheBoardLogClearsEveryCanvas() {
        let (board, _) = ModelFixtures.board()
        let a = board.add(ModelFixtures.webSpec("c1"))
        let b = board.add(ModelFixtures.webSpec("c2"))
        a.log(level: "error", text: "one")
        b.log(level: "info", text: "two")
        #expect(board.problemCount == 1)
        board.clearLogs()
        #expect(a.logs.isEmpty && b.logs.isEmpty)
        #expect(board.problemCount == 0)
    }

    @Test func logRowsUseTheLinesOwnIDs() throws {
        let canvas = webCanvas()
        canvas.log(level: "info", text: "same")
        canvas.log(level: "info", text: "same")
        let rows = BoardLogTable.rows([canvas], filter: .all)
        #expect(Set(rows.map(\.id)) == Set(canvas.logs.map { "c1/log/\($0.id.uuidString)" }))
    }

    @Test func isDefaultComparesClampedValues() throws {
        // The default sits outside the range, so the dial shows (and stores) the clamped 10.
        let look = try LookFile.decodeLook(Data("""
        {"name": "T", "outputs": [{"kind": "web", "entry": "index.html"}], "dials": [
          {"id": "size", "type": "number", "min": 0, "max": 10, "default": 12},
          {"id": "tint", "type": "color", "default": "#FF0000"}
        ]}
        """.utf8))
        let canvas = ModelFixtures.canvas(look: look)
        #expect(canvas.values["size"] == 10)
        #expect(canvas.isAtDefault("size"))
        #expect(canvas.isAtDefault("tint"))
        canvas.set(["size": 3, "tint": "#00ff00"])
        #expect(!canvas.isAtDefault("size"))
        #expect(!canvas.isAtDefault("tint"))
    }
}
