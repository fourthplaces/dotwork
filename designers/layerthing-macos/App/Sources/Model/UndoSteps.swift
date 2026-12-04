import Foundation

extension UndoManager {
    /// Adds one named undo step that calls `step` with `target` when it is undone.
    ///
    /// Outside any group, the step gets a top-level group of its own with event grouping switched off
    /// while it is made, so it is a complete step at once even with no run loop turning (tests, the
    /// control socket). Inside a group (an undo or redo running, or a caller grouping several edits)
    /// it joins that group and names it.
    func registerStep<Target: AnyObject & Sendable>(_ name: String, target: Target,
                                                    _ step: @escaping @MainActor @Sendable (Target) -> Void) {
        if groupingLevel == 0 {
            let byEvent = groupsByEvent
            groupsByEvent = false
            beginUndoGrouping()
            addStep(name, target: target, step)
            endUndoGrouping()
            groupsByEvent = byEvent
        } else {
            addStep(name, target: target, step)
        }
    }

    private func addStep<Target: AnyObject & Sendable>(_ name: String, target: Target,
                                                       _ step: @escaping @MainActor @Sendable (Target) -> Void) {
        registerUndo(withTarget: target) { target in
            MainActor.assumeIsolated { step(target) }
        }
        setActionName(name)
        UndoStepSerial.bump()
    }
}

/// Counts every step made through `registerStep`, so an edit can tell whether its own step is still the
/// newest one anywhere (and so whether a quick repeat may fold into it).
enum UndoStepSerial {
    private(set) static var current = 0

    static func bump() { current &+= 1 }
}
