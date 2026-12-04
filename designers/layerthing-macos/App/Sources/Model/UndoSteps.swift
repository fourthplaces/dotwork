import Foundation

extension UndoManager {
    /// Register one undo step for `target`.
    ///
    /// AppKit's automatic per-event group never closes for edits that arrive without an event (the
    /// control socket), so every later edit would pile into one step; with event grouping on, even an
    /// explicit group nests inside that automatic one. So a step opens its own top-level group with
    /// event grouping off. During an undo or redo the step joins the open group and keeps the name the
    /// manager already has, so "Redo Add Canvas" stays "Redo Add Canvas".
    @MainActor
    func registerStep<Target: AnyObject>(_ name: String, target: Target, _ step: @escaping @MainActor @Sendable (Target) -> Void) {
        guard isUndoRegistrationEnabled else { return }
        let replaying = isUndoing || isRedoing
        let ownGroup = groupingLevel == 0
        let byEvent = groupsByEvent
        if ownGroup {
            groupsByEvent = false
            beginUndoGrouping()
        }
        registerUndo(withTarget: target) { target in
            MainActor.assumeIsolated { step(target) }
        }
        if !replaying { setActionName(name) }
        if ownGroup {
            endUndoGrouping()
            groupsByEvent = byEvent
        }
    }
}
