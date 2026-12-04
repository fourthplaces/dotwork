import Foundation
import LayerThingEngine
import Testing

/// What Roll and Reset cover: locked, held and state-driven dials stay put unless named.
@MainActor
struct ModelRollTests {
    @Test func aStateSettingADialMakesItDriven() {
        let canvas = ModelFixtures.canvas(look: ModelFixtures.look(states: true))
        #expect(canvas.dialDrivers["ink"] == DialDriver(layer: "", state: "on"))
        #expect(canvas.dialDrivers["size"] == nil)
    }

    @Test(arguments: [EditOrigin.designer, .claude])
    func rollWithNoDialsLeavesLockedHeldAndDrivenOnes(origin: EditOrigin) {
        let canvas = ModelFixtures.canvas(look: ModelFixtures.look(states: true))
        canvas.toggleLock("size")
        canvas.beginInteractiveEdit("grain")
        let before = canvas.values
        canvas.roll(origin: origin)
        #expect(canvas.values["ink"] == before["ink"])
        #expect(canvas.values["size"] == before["size"])
        #expect(canvas.values["grain"] == before["grain"])
        #expect(canvas.values["tint"] != before["tint"])
    }

    @Test func resetWithNoDialsLeavesLockedOnesUnlessNamed() {
        let canvas = ModelFixtures.canvas(dials: ["ink": .number(7), "size": .number(7)])
        canvas.toggleLock("size")
        canvas.reset(origin: .claude)
        #expect(canvas.values["ink"] == .number(5))
        #expect(canvas.values["size"] == .number(7))
        canvas.reset(["size"], origin: .claude)
        #expect(canvas.values["size"] == .number(5))
    }

    @Test func thePanelsRollAndResetLeaveDrivenAndLockedDials() {
        let canvas = ModelFixtures.canvas(look: ModelFixtures.look(states: true))
        canvas.toggleLock("size")
        #expect(canvas.rollableDialIDs == ["size", "grain", "tint"])
        #expect(canvas.resettableDialIDs == ["grain", "tint"])
    }
}
