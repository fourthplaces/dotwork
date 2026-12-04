import Foundation
import LayerThingEngine

/// One line of a board's Activity: who changed which canvas, how, and whether it can be put back.
struct ActivityEntry: Identifiable, Hashable {
    enum Kind: String, Hashable, Sendable, CaseIterable {
        case dials, roll, reset, spawn, close, move, resize, fileChange, failed, recovered
    }

    let id: UUID
    let date: Date
    /// Nil for file changes and load results, which nobody made.
    let origin: EditOrigin?
    let canvasID: String
    let kind: Kind
    let summary: String
    let canRevert: Bool

    init(id: UUID = UUID(), date: Date = Date(), origin: EditOrigin?, canvasID: String, kind: Kind, summary: String,
         canRevert: Bool) {
        self.id = id
        self.date = date
        self.origin = origin
        self.canvasID = canvasID
        self.kind = kind
        self.summary = summary
        self.canRevert = canRevert
    }

    /// The same entry with a new revertability.
    func revertable(_ can: Bool) -> ActivityEntry {
        ActivityEntry(id: id, date: date, origin: origin, canvasID: canvasID, kind: kind, summary: summary, canRevert: can)
    }
}

/// What undoes an entry's change, as a new edit by the designer.
enum ActivityInverse {
    /// Dial values before the change; nil means the dial's default.
    case dials([String: JSONValue?])
    case position([Double])
    case size([Double])
    /// The entry added the canvas: close it.
    case remove
    /// The entry closed the canvas: put this canvas back where it was.
    case putBack(CanvasModel, index: Int, selected: Bool)
}

/// The canvas an entry is about, without keeping it alive.
struct WeakCanvas {
    weak var canvas: CanvasModel?
}

/// A change as a canvas or the board reports it, before it becomes an entry.
struct ActivityRecord {
    var kind: ActivityEntry.Kind
    var origin: EditOrigin?
    var summary: String
    var inverse: ActivityInverse?
    /// The designer's quick repeats with the same key merge into one entry.
    var coalesceKey: String?

    init(kind: ActivityEntry.Kind, origin: EditOrigin?, summary: String, inverse: ActivityInverse? = nil,
         coalesceKey: String? = nil) {
        self.kind = kind
        self.origin = origin
        self.summary = summary
        self.inverse = inverse
        self.coalesceKey = coalesceKey
    }
}

extension BoardModel {
    /// How close together the designer's repeats must come to merge.
    static let activityCoalescing: TimeInterval = 0.5
    /// Entries kept per board; older ones drop off.
    static let activityLimit = 500

    /// Records a change to the canvas with this id when there is no canvas object to tie it to.
    func record(_ record: ActivityRecord, canvasID: String) {
        enter(record, canvasID: canvasID, canvas: nil)
    }

    /// Records a change to a canvas. Its inverse applies only to this canvas object.
    func record(_ record: ActivityRecord, canvas: CanvasModel) {
        enter(record, canvasID: canvas.id, canvas: canvas)
    }

    private func enter(_ record: ActivityRecord, canvasID: String, canvas: CanvasModel?) {
        // Undo and redo are their own record; edits made by them are not logged again.
        if record.origin != nil, let undo = undoManager, undo.isUndoing || undo.isRedoing { return }
        let now = Date()
        if record.origin == .designer, let key = record.coalesceKey, let newest = activity.first,
           newest.origin == .designer, newest.canvasID == canvasID, activityKeys[newest.id] == key,
           now.timeIntervalSince(newest.date) <= Self.activityCoalescing,
           activityTargets[newest.id]?.canvas === canvas {
            // Same entry, its first inverse, a later time and the latest words.
            activity[0] = ActivityEntry(id: newest.id, date: now, origin: .designer, canvasID: canvasID, kind: record.kind,
                                        summary: record.summary, canRevert: newest.canRevert)
            noteRevision(newest.id)
            return
        }
        let id = UUID()
        if let inverse = record.inverse { activityInverses[id] = inverse }
        if let key = record.coalesceKey { activityKeys[id] = key }
        if let canvas { activityTargets[id] = WeakCanvas(canvas: canvas) }
        let entry = ActivityEntry(id: id, date: now, origin: record.origin, canvasID: canvasID, kind: record.kind,
                                  summary: record.summary, canRevert: canRevert(id))
        var entries = activity
        entries.insert(entry, at: 0)
        if entries.count > Self.activityLimit {
            for dropped in entries[Self.activityLimit...] { forget(dropped.id) }
            entries.removeSubrange(Self.activityLimit...)
        }
        activity = entries
        noteRevision(id)
    }

    private func forget(_ id: UUID) {
        activityInverses.removeValue(forKey: id)
        activityKeys.removeValue(forKey: id)
        activityTargets.removeValue(forKey: id)
        activityRevisions.removeValue(forKey: id)
    }

    private func noteRevision(_ id: UUID) {
        activityRevision += 1
        activityRevisions[id] = activityRevision
    }

    /// The entry's inverse still applies: its canvas is on the board (or, for a close, gone and its id free).
    private func canRevert(_ id: UUID) -> Bool {
        guard let inverse = activityInverses[id] else { return false }
        if case .putBack(let closed, _, _) = inverse {
            return !canvases.contains { $0 === closed } && canvas(closed.id) == nil
        }
        guard let target = activityTargets[id]?.canvas else { return false }
        return canvases.contains { $0 === target }
    }

    /// Puts an entry's change back, as a new edit by the designer.
    func revert(_ entry: ActivityEntry) {
        guard canRevert(entry.id), let inverse = activityInverses[entry.id] else { return }
        let target = activityTargets[entry.id]?.canvas
        switch inverse {
        case .dials(let before):
            guard let target else { return }
            var values: [String: JSONValue] = [:]
            var defaults: [String] = []
            for (id, value) in before {
                if let value { values[id] = value } else { defaults.append(id) }
            }
            if !values.isEmpty { target.set(values, origin: .designer) }
            if !defaults.isEmpty { target.reset(defaults, origin: .designer) }
        case .position(let position):
            target?.move(to: position, origin: .designer)
        case .size(let size):
            target?.resize(to: size, origin: .designer)
        case .remove:
            guard let target, canvas(target.id) === target else { return }
            remove(target.id, origin: .designer)
        case .putBack(let closed, let index, let selected):
            restore(closed, at: index, selected: selected, origin: .designer)
        }
    }

    /// Entries whose canvas came or went can or can't be reverted now.
    func refreshRevertability() {
        var changed = false
        let updated = activity.map { entry -> ActivityEntry in
            let can = canRevert(entry.id)
            guard can != entry.canRevert else { return entry }
            changed = true
            return entry.revertable(can)
        }
        if changed { activity = updated }
    }

    /// Dial names for a summary, in dial order: "Ink, Size and Grain", or the first three and how many more.
    static func dialList(_ ids: [String], on canvas: CanvasModel) -> String {
        let labels = canvas.orderedIDs(ids).map { canvas.dialLabel($0) }
        switch labels.count {
        case 0: return "no dials"
        case 1: return labels[0]
        case 2, 3: return labels.dropLast().joined(separator: ", ") + " and " + labels[labels.count - 1]
        default: return labels.prefix(3).joined(separator: ", ") + " and \(labels.count - 3) more"
        }
    }

    /// Entries newer than a cursor `activity.list` gave out, oldest first, and the cursor for next time.
    func activityEntries(since cursor: Int?) -> (entries: [ActivityEntry], cursor: Int) {
        let newer = activity.filter { (activityRevisions[$0.id] ?? 0) > (cursor ?? 0) }
        let ordered = newer.sorted { (activityRevisions[$0.id] ?? 0) < (activityRevisions[$1.id] ?? 0) }
        return (ordered, activityRevision)
    }
}

extension CanvasModel {
    /// Where a dial sits among the canvas's dials.
    func dialIndex(_ id: String) -> Int? { dialSpecs.firstIndex { $0.id == id } }
}
