import Foundation
import LayerThingEngine
import Observation
import Testing

/// Claude's value waiting on a dial the designer holds: the model says which, and says so to observers.
@MainActor
struct JoinWaitingTests {
    @Test func aSetToAHeldDialIsWaitingUntilRelease() {
        let (canvas, _) = ModelFixtures.canvasWithUndo()
        canvas.beginInteractiveEdit("ink")
        #expect(canvas.waitingDials.isEmpty)
        canvas.set(["ink": .number(9), "size": .number(2)], origin: .claude)
        #expect(canvas.isWaiting("ink"))
        #expect(!canvas.isWaiting("size"))
        #expect(canvas.waitingDials == ["ink"])
        canvas.endInteractiveEdit("ink")
        #expect(canvas.waitingDials.isEmpty)
        #expect(canvas.values["ink"] == .number(9))
    }

    @Test func waitingIsObserved() {
        let (canvas, _) = ModelFixtures.canvasWithUndo()
        canvas.beginInteractiveEdit("ink")
        #expect(JoinObservation.changes({ _ = canvas.isWaiting("ink") }, when: { canvas.set(["ink": .number(9)], origin: .claude) }))
        #expect(JoinObservation.changes({ _ = canvas.isWaiting("ink") }, when: { canvas.endInteractiveEdit("ink") }))
    }
}

/// Whether what a view reads is told about a change.
@MainActor
enum JoinObservation {
    /// True when `change` invalidates what `read` read, as SwiftUI would see it.
    static func changes(_ read: () -> Void, when change: () -> Void) -> Bool {
        let flag = Flag()
        withObservationTracking(read) { flag.set() }
        change()
        return flag.isSet
    }

    /// Set from observation's change handler, which may run off the main actor.
    nonisolated final class Flag: @unchecked Sendable {
        private let lock = NSLock()
        private var value = false
        func set() { lock.withLock { value = true } }
        var isSet: Bool { lock.withLock { value } }
    }
}
