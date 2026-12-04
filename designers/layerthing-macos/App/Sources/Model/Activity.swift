import Foundation
import LayerThingEngine

/// One thing that happened on a board: an edit by the designer or Claude, or a file change or a failure.
/// The Activity tab lists these newest first, with Revert where there's something to undo.
struct ActivityEntry: Identifiable {
    enum Kind { case dials, roll, reset, spawn, close, move, resize, fileChange, failed, recovered }
    let id: UUID
    let date: Date
    /// Nil for file changes and compile or load results.
    let origin: EditOrigin?
    let canvasID: String
    let kind: Kind
    /// "Set Ink 1, Ink 2", "Rolled 12 dials", "look.metal changed".
    let summary: String
    /// Revert would do something: false for file changes and failures, and once the canvas is gone
    /// (for a close: once it's back).
    let canRevert: Bool

    init(id: UUID = UUID(), date: Date = Date(), origin: EditOrigin?, canvasID: String, kind: Kind, summary: String, canRevert: Bool) {
        self.id = id
        self.date = date
        self.origin = origin
        self.canvasID = canvasID
        self.kind = kind
        self.summary = summary
        self.canRevert = canRevert
    }
}

/// What reverting an entry does. Kept beside the entries, not in them.
enum ActivityInverse {
    /// Put these dials back to their values before the edit (nil: the dial had no value).
    case dials([String: JSONValue?])
    case position([Double])
    case size([Double])
    /// Close the canvas the entry added.
    case remove
    /// Put back the canvas the entry closed, where it was.
    case putBack(CanvasModel, index: Int, selected: Bool)
}

/// A canvas an activity entry is about, held weakly.
struct WeakCanvas {
    weak var canvas: CanvasModel?
}

/// A canvas's report of something that happened to it, for its board to log.
struct ActivityRecord {
    var kind: ActivityEntry.Kind
    var origin: EditOrigin?
    var summary: String
    var inverse: ActivityInverse?
    /// The designer's quick repeats with the same key (nudges, slider steps outside a hold) share one entry.
    var coalesceKey: String?
}

extension BoardModel {
    static let activityLimit = 500
    /// Repeats closer together than this share an entry, as they share an undo step.
    static let activityCoalescing: TimeInterval = 0.5

    /// Log something that happened to a canvas.
    func record(_ record: ActivityRecord, canvasID: String) {
        self.record(record, canvasID: canvasID, target: canvas(canvasID))
    }

    /// Log something that happened to this canvas object; Revert acts on it only while it's on the board.
    func record(_ record: ActivityRecord, canvas: CanvasModel) {
        self.record(record, canvasID: canvas.id, target: canvas)
    }

    /// Edits are skipped while undoing or redoing: the step's author isn't who pressed ⌘Z, and the edit
    /// it puts back is already listed.
    private func record(_ record: ActivityRecord, canvasID: String, target: CanvasModel?) {
        if record.origin != nil, let undo = undoManager, undo.isUndoing || undo.isRedoing { return }
        let now = Date()
        if let key = record.coalesceKey, record.origin == .designer, let last = activity.first,
           last.canvasID == canvasID, last.origin == .designer, activityKeys[last.id] == key,
           now.timeIntervalSince(last.date) < Self.activityCoalescing {
            // Same run: keep the first entry's before-values, move its time up.
            activity[0] = ActivityEntry(id: last.id, date: now, origin: last.origin, canvasID: canvasID, kind: last.kind,
                                        summary: record.kind == .move ? last.summary : record.summary, canRevert: last.canRevert)
            return
        }
        let entry = ActivityEntry(date: now, origin: record.origin, canvasID: canvasID, kind: record.kind, summary: record.summary,
                                  canRevert: revertible(record.inverse, canvasID: canvasID, target: target))
        activity.insert(entry, at: 0)
        if let inverse = record.inverse { activityInverses[entry.id] = inverse }
        if let key = record.coalesceKey { activityKeys[entry.id] = key }
        activityTargets[entry.id] = WeakCanvas(canvas: target)
        if activity.count > Self.activityLimit {
            for dropped in activity[Self.activityLimit...] {
                activityInverses[dropped.id] = nil
                activityKeys[dropped.id] = nil
                activityTargets[dropped.id] = nil
            }
            activity.removeLast(activity.count - Self.activityLimit)
        }
    }

    /// Apply an entry's inverse as a new change by the designer, undoable like any edit. Only to the canvas the
    /// entry is about: a later canvas with the same id is left alone.
    func revert(_ entry: ActivityEntry) {
        let target = activityTargets[entry.id]?.canvas
        guard let inverse = activityInverses[entry.id], revertible(inverse, canvasID: entry.canvasID, target: target) else { return }
        switch inverse {
        case .dials(let before):
            guard let target else { return }
            var values: [String: JSONValue] = [:]
            for (id, value) in before { if let value { values[id] = value } }
            target.set(values, origin: .designer)
        case .position(let position):
            target?.move(to: position)
        case .size(let size):
            target?.resize(to: size)
        case .remove:
            remove(entry.canvasID)
        case .putBack(let canvas, let index, let selected):
            restore(canvas, at: index, selected: selected)
        }
    }

    /// The entry's canvas is the one on the board under its id (for a close: no canvas has that id).
    private func revertible(_ inverse: ActivityInverse?, canvasID: String, target: CanvasModel?) -> Bool {
        switch inverse {
        case nil: return false
        case .putBack(let closed, _, _)?: return canvas(canvasID) == nil && target === closed
        default: return target != nil && canvas(canvasID) === target
        }
    }

    /// Canvases came or went: entries for them can or can't be reverted any more.
    func refreshRevertability() {
        var changed = false
        let fresh = activity.map { entry -> ActivityEntry in
            let can = revertible(activityInverses[entry.id], canvasID: entry.canvasID, target: activityTargets[entry.id]?.canvas)
            guard can != entry.canRevert else { return entry }
            changed = true
            return ActivityEntry(id: entry.id, date: entry.date, origin: entry.origin, canvasID: entry.canvasID, kind: entry.kind,
                                 summary: entry.summary, canRevert: can)
        }
        if changed { activity = fresh }
    }

    /// "Ink 1, Ink 2" for up to three dials, then "and 4 more".
    static func dialList(_ ids: [String], on canvas: CanvasModel) -> String {
        let labels = ids.sorted { (canvas.dialIndex($0) ?? .max) < (canvas.dialIndex($1) ?? .max) }
            .map { canvas.spec(for: $0)?.displayLabel ?? $0 }
        guard labels.count > 3 else { return labels.joined(separator: ", ") }
        return labels.prefix(3).joined(separator: ", ") + " and \(labels.count - 3) more"
    }
}

extension CanvasModel {
    func dialIndex(_ id: String) -> Int? { dialSpecs.firstIndex { $0.id == id } }
}
