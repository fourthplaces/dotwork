import Foundation
import LayerThingEngine
import Testing

/// The command handler's rules that don't need a window: dial value checks, what roll and reset cover,
/// screenshot paths, logs and activity.
@MainActor
struct ProtocolCommandTests {
    /// A look with one dial of each type, plus `glow`, which its only state sets (so a state drives it now),
    /// a hidden dial and a rebake dial.
    static func canvas() throws -> CanvasModel {
        let look = try LookFile.decodeLook(Data("""
        {
          "name": "Test",
          "outputs": [{"kind": "web", "entry": "index.html"}],
          "dials": [
            {"id": "size", "type": "number", "min": 0, "max": 10, "default": 5},
            {"id": "ink", "type": "color", "default": "#112233"},
            {"id": "on", "type": "bool", "default": true},
            {"id": "mode", "type": "choice", "options": ["a", "b", "c"], "default": "a"},
            {"id": "seed", "type": "seed", "default": "abc"},
            {"id": "glow", "type": "number", "min": 0, "max": 1, "default": 0},
            {"id": "secret", "type": "number", "default": 1, "hidden": true},
            {"id": "detail", "type": "number", "default": 1, "cost": "rebake"}
          ],
          "states": [{"id": "lit", "values": {"glow": 1}}]
        }
        """.utf8))
        return CanvasModel(spec: CanvasSpec(id: "c1", look: "test", size: [100, 100], position: [0, 0]), lookFolder: nil, look: look)
    }

    @Test func dialValuesOfTheWrongTypeAreNamed() throws {
        let specs = try Self.canvas().dialSpecs
        func problem(_ id: String, _ value: JSONValue) -> String? {
            Dials.check(specs.first { $0.id == id }!, value)
        }
        #expect(problem("size", 30) == nil)          // out of range is clamped, not refused
        #expect(problem("size", "30") == "size takes a number")
        #expect(problem("size", true) == "size takes a number")
        #expect(problem("ink", "#ff48b0") == nil)
        #expect(problem("ink", "#FF48B0CC") == nil)
        #expect(problem("ink", "ff48b0") == "ink takes \"#rrggbb\" or \"#rrggbbaa\"")
        #expect(problem("ink", "#+f48b0") != nil)
        #expect(problem("ink", "#ff48b") != nil)
        #expect(problem("on", false) == nil)
        #expect(problem("on", 1) == "on takes true or false")
        #expect(problem("mode", "b") == nil)
        #expect(problem("mode", "d") == "mode takes one of: a, b, c")
        #expect(problem("mode", 1) != nil)
        #expect(problem("seed", "xyz") == nil)
        #expect(problem("seed", 42) == nil)
        #expect(problem("seed", 1.5) == "seed takes a word or a whole number")
        #expect(problem("seed", 1e300) != nil)        // would trap on its way to a seed string
        #expect(problem("seed", .null) != nil)
    }

    @Test func aWrongTypeRefusesTheWholeSet() throws {
        let canvas = try Self.canvas()
        let error = #expect(throws: CommandError.self) {
            try AppCommands.checkValues(["size": 3, "ink": "red", "mode": "z"], specs: canvas.dialSpecs)
        }
        #expect(error?.message == "ink takes \"#rrggbb\" or \"#rrggbbaa\"; mode takes one of: a, b, c. Nothing was changed.")
        // Ids without a spec are the caller's business (it names the dials there are).
        try AppCommands.checkValues(["size": 3, "nope": "x"], specs: canvas.dialSpecs)
    }

    @Test func aRollWithNoDialsSkipsLockedHeldAndDriven() throws {
        let canvas = try Self.canvas()
        #expect(canvas.dialDrivers["glow"] != nil)
        canvas.toggleLock("ink")
        canvas.beginInteractiveEdit("mode")
        let plan = AppCommands.rollPlan(canvas, named: nil)
        #expect(plan.ids == ["size", "on", "seed"])
        #expect(plan.skipped == ["ink": "locked", "mode": "held", "glow": "driven"])
        canvas.endInteractiveEdit("mode")
    }

    @Test func aRollOfNamedDialsSkipsOnlyLockedAndHeld() throws {
        let canvas = try Self.canvas()
        canvas.toggleLock("ink")
        let plan = AppCommands.rollPlan(canvas, named: ["ink", "glow", "secret", "detail"])
        #expect(plan.ids == ["glow", "secret", "detail"])
        #expect(plan.skipped == ["ink": "locked"])

        let before = canvas.values
        canvas.roll(plan.ids, origin: .claude)
        #expect(canvas.values["ink"] == before["ink"])
    }

    @Test func aResetWithNoDialsLeavesLockedOnes() throws {
        let canvas = try Self.canvas()
        canvas.set(["size": 9, "ink": "#ffffff"])
        canvas.toggleLock("ink")
        let plan = AppCommands.resetPlan(canvas, named: nil)
        #expect(!plan.ids.contains("ink"))
        #expect(plan.skipped == ["ink": "locked"])
        canvas.reset(plan.ids, origin: .claude)
        #expect(canvas.values["size"] == 5)
        #expect(canvas.values["ink"] == "#ffffff")

        // Named, a locked dial is reset.
        let named = AppCommands.resetPlan(canvas, named: ["ink"])
        #expect(named.ids == ["ink"])
        #expect(named.skipped.isEmpty)
    }

    @Test func screenshotPathsMustBePNGs() throws {
        let folder = URL(fileURLWithPath: "/tmp/lt-protocol-test-\(UUID().uuidString.prefix(8))")
        try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        defer { try? FileManager.default.removeItem(at: folder) }

        #expect(AppCommands.screenshotProblem(folder.appendingPathComponent("look.json")) != nil)
        #expect(AppCommands.screenshotProblem(folder.appendingPathComponent("new.png")) == nil)
        #expect(AppCommands.screenshotProblem(folder.appendingPathComponent("NEW.PNG")) == nil)

        let text = folder.appendingPathComponent("notes.png")
        try Data("not a picture".utf8).write(to: text)
        #expect(AppCommands.screenshotProblem(text)?.contains("isn't a PNG") == true)

        let png = folder.appendingPathComponent("old.png")
        try Data([0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0, 0]).write(to: png)
        #expect(AppCommands.screenshotProblem(png) == nil)

        let sub = folder.appendingPathComponent("folder.png")
        try FileManager.default.createDirectory(at: sub, withIntermediateDirectories: true)
        #expect(AppCommands.screenshotProblem(sub) != nil)
    }

    @Test func defaultScreenshotsKeepTheNewestPerCanvas() throws {
        let folder = URL(fileURLWithPath: "/tmp/lt-protocol-test-\(UUID().uuidString.prefix(8))")
        try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        defer { try? FileManager.default.removeItem(at: folder) }
        let ours = (0..<25).map { String(format: "Board-c1-20261201-1200%02d-000.png", $0) }
        // Another canvas, a board whose name starts the same, and a file the designer put there.
        let others = ["Board-c2-20261201-120000-000.png", "Board-c1-x-20261201-120000-000.png", "Board-c1-mine.png"]
        for name in ours + others { try Data().write(to: folder.appendingPathComponent(name)) }

        AppCommands.pruneScreenshots(in: folder, prefix: "Board-c1-", keep: 20)
        let left = Set(try FileManager.default.contentsOfDirectory(atPath: folder.path))
        #expect(left == Set(ours.suffix(20) + others))
    }

    @Test func logsFilterByLevelAndKeepTheNewest() throws {
        let canvas = try Self.canvas()
        for i in 0..<5 { canvas.log(level: i % 2 == 0 ? "info" : "error", text: "line \(i)") }
        let errors = AppCommands.logs(canvas, level: "error", limit: 50)
        #expect(errors["lines"]?.array?.compactMap { $0["text"]?.string } == ["line 1", "line 3"])
        let last = AppCommands.logs(canvas, level: nil, limit: 2)
        #expect(last["lines"]?.array?.compactMap { $0["text"]?.string } == ["line 3", "line 4"])
        #expect(last["lines"]?.array?.first?["level"] == "error")
    }

    @Test func activityComesOldestFirstAndTheCursorSkipsWhatWasSeen() throws {
        let board = BoardModel(board: Board(), fileURL: nil)
        let first = board.add(CanvasSpec(id: board.nextCanvasID(), url: "http://localhost:1/", size: [100, 100], position: [0, 0]),
                              origin: .claude)
        let all = try AppCommands.activity(board, since: nil)
        let entries = try #require(all["entries"]?.array)
        #expect(entries.count == 1)
        #expect(entries[0]["who"] == "claude")
        #expect(entries[0]["kind"] == "spawn")
        #expect(entries[0]["canvas"] == .string(first.id))
        let cursor = try #require(all["cursor"]?.string)

        #expect(try AppCommands.activity(board, since: cursor)["entries"] == [])
        board.remove(first.id)
        let next = try AppCommands.activity(board, since: cursor)
        #expect(next["entries"]?.array?.map { $0["kind"] } == ["close"])
        #expect(next["entries"]?.array?.first?["who"] == "designer")
        #expect(next["cursor"]?.string != cursor)

        #expect(throws: CommandError.self) { try AppCommands.activity(board, since: "yesterday") }
    }

    @Test func statusNamesTheErrorWhenFailed() throws {
        let canvas = try Self.canvas()
        canvas.status = .failed("look.metal:3: boom")
        #expect(AppCommands.statusFields(canvas) == ["status": "failed", "error": "look.metal:3: boom"])
        canvas.status = .ready
        #expect(AppCommands.statusFields(canvas) == ["status": "ready"])
    }
}
