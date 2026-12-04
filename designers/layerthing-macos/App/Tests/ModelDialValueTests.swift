import Foundation
import LayerThingEngine
import Testing

/// Saved dial values outlive moments when the look doesn't declare their dial.
@MainActor
struct ModelDialValueTests {
    @Test func aValueForADialThePageHasNotDeclaredYetSurvivesAnEdit() {
        // The board saved "speed", a dial the page declares once it has loaded.
        let canvas = ModelFixtures.canvas(dials: ["speed": .number(3)])
        canvas.set(["ink": .number(7)], origin: .claude)
        #expect(canvas.spec.dials?["speed"] == .number(3))
        #expect(canvas.spec.dials?["ink"] == .number(7))
        let differs = canvas.declare([DialSpec(id: "speed", type: .number, min: 0, max: 10, default: .number(1))])
        #expect(canvas.values["speed"] == .number(3))
        #expect(differs == ["speed"])
    }

    @Test func aValueSurvivesLookJSONDroppingItsDialForAMoment() throws {
        let folder = try ModelFixtures.lookFolder(ModelFixtures.lookJSON())
        defer { try? FileManager.default.removeItem(at: folder) }
        let spec = CanvasSpec(id: "c1", look: folder.path, output: .web, size: [100, 100], position: [0, 0], dials: ["grain": .number(9)])
        let canvas = CanvasModel(spec: spec, lookFolder: folder, look: try LookFile.loadLook(folder: folder))
        #expect(canvas.values["grain"] == .number(9))

        try Data(ModelFixtures.lookJSON(dials: ["ink", "size", "tint"]).utf8).write(to: folder.appendingPathComponent(LookFile.lookName))
        try canvas.reloadLook()
        canvas.set(["ink": .number(2)], origin: .claude)
        #expect(canvas.spec.dials?["grain"] == .number(9))

        try Data(ModelFixtures.lookJSON().utf8).write(to: folder.appendingPathComponent(LookFile.lookName))
        try canvas.reloadLook()
        #expect(canvas.values["grain"] == .number(9))
        #expect(canvas.values["ink"] == .number(2))
    }

    @Test func resettingADialDropsOnlyItsOwnSavedValue() {
        let canvas = ModelFixtures.canvas(dials: ["ink": .number(7), "speed": .number(3)])
        canvas.reset(["ink"])
        #expect(canvas.spec.dials == ["speed": .number(3)])
    }

    @Test func aColourIsAtItsDefaultWhateverItsCase() {
        // The fixture's Tint defaults to "#FF0000".
        let canvas = ModelFixtures.canvas(dials: ["tint": .string("#ff0000")])
        #expect(canvas.isAtDefault("tint"))
        canvas.set(["tint": .string("#00ff00")], origin: .claude)
        #expect(!canvas.isAtDefault("tint"))
    }
}
