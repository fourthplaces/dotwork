import AppKit
import Observation
import LayerThingEngine

/// Who made an edit. Claude's edits arrive over the control socket.
enum EditOrigin: Equatable, Sendable {
    case designer, claude

    /// An undo step's name: "Add Canvas", or "Add Canvas by Claude".
    func undoName(_ action: String) -> String { self == .claude ? action + " by Claude" : action }
}

/// Who changed a dial last, and when.
struct DialChange: Equatable, Sendable {
    var origin: EditOrigin
    var date: Date
}

/// The layer and state setting a dial right now, by id. The panel resolves display labels.
struct DialDriver: Equatable, Sendable {
    var layer: String
    var state: String
}

/// One canvas on a board: a look plus its inputs, at a size, at a place.
/// The board view, the canvas hosts and the dial panel all read and write this.
@MainActor @Observable
final class CanvasModel: Identifiable {
    enum Status: Equatable {
        case loading
        case ready
        case failed(String)
    }

    /// A line the page sent through `layerthing.log`.
    struct LogLine: Equatable, Identifiable {
        /// Stable for the line's life, so a list keeps its place when older lines drop off.
        var id = UUID()
        var level: String
        var text: String
        var date: Date
    }

    var spec: CanvasSpec
    /// The look's folder on disk. Nil for a plain `url` canvas.
    var lookFolder: URL?
    var look: Look?
    /// Dials the page declared through the bridge (`layerthing.declare`).
    var declaredDials: [DialSpec] = []
    /// Current value of every dial, by id.
    var values: [String: JSONValue] = [:]
    var locked: Set<String> = []
    var status: Status = .loading {
        didSet { statusDidChange(from: oldValue) }
    }
    /// Recent page log lines, oldest first. Capped at `logLimit`.
    var logs: [LogLine] = []
    /// When the canvas last started loading (a reload, or a page load after a file change). Nil before the
    /// first load. Lines logged since then are the current stretch; see `errorsSinceLoad`.
    private(set) var lastLoad: Date?
    /// How many lines were ever logged when the current stretch began.
    private var stretchStart = 0
    /// How many lines were ever logged, including ones that dropped off `logs`.
    @ObservationIgnored private var logCount = 0
    /// A reload is under way: the host's own switch to loading belongs to the same stretch.
    @ObservationIgnored var reloading = false

    // States and the node view. See "States" and "graph.json" in docs/CONTRACT.md.
    /// Current value of each look input, by id.
    var inputValues: [String: JSONValue] = [:]
    /// Each layer's state and progress, by layer id. The unnamed default layer is left out unless it has states.
    var layerStatus: [String: StateMachine.LayerStatus] = [:]
    /// What the renderer shows: `values` with the state machine applied. Equal to `values` when nothing moves.
    var renderedValues: [String: JSONValue] = [:]
    /// The look's graph.json, or nil when it has none (the view then uses `GraphSpec.fallback`).
    var graph: GraphSpec?
    /// Who changed each dial last, and when.
    var lastChanges: [String: DialChange] = [:]
    /// Problems LookValidator finds in the look and its graph, as plain sentences.
    var warnings: [String] = []
    /// Dials to show highlighted in the panel and the graph together (hovering a graph node).
    var highlightedDials: Set<String> = []
    /// Claude spawned this canvas and the designer hasn't selected it yet.
    var isNewFromClaude = false
    /// A small picture of the canvas, about 96 pixels on the long side, for the canvas list. Refreshed
    /// after it's ready, after edits settle and after reload; never while it's asleep.
    var thumbnail: NSImage?
    /// Reports edits, file changes and failures to the board's activity log.
    @ObservationIgnored var onActivity: ((ActivityRecord) -> Void)?
    /// Dials a state is setting right now, with the layer and the state doing it. Set only by
    /// `refreshRendered`, and only when it changes, so a transition's progress doesn't touch it.
    var dialDrivers: [String: DialDriver] = [:]
    /// Dials the designer is holding (a slider drag), with their values when the hold began.
    private(set) var heldDials: [String: JSONValue?] = [:]
    /// Claude's sets to held dials, applied when the hold ends. Observed, so a dial row can show that
    /// Claude's value is waiting on the designer's release.
    private var deferredSets: [String: JSONValue] = [:]
    /// Where a drag started, while one runs.
    @ObservationIgnored private var moveStart: [Double]?
    /// The canvas is failing; set when it fails, cleared when it's ready again.
    @ObservationIgnored private var failing = false
    /// Ask the board to select and show this canvas: an undo or redo changed it.
    @ObservationIgnored var onReveal: (() -> Void)?
    /// The states runtime's clock and input history. See CanvasModel+States.
    @ObservationIgnored var run = StateRun()
    /// Called when a layer starts moving, so the board ticks this canvas until it rests.
    @ObservationIgnored var onNeedsTicks: (() -> Void)?

    /// Called after any dial change, with the ids that changed.
    @ObservationIgnored var onDialsChanged: (([String]) -> Void)?
    /// Called when the canvas's spec changes in a way the board must save (position, size, dials).
    @ObservationIgnored var onSpecChanged: (() -> Void)?
    /// The renderer showing this canvas. Set by the board view; dial changes go straight to it.
    @ObservationIgnored weak var host: (any CanvasHosting)?
    /// Where dial edits register undo: the board document's. Set by the board.
    @ObservationIgnored weak var undoManager: UndoManager?

    /// The last undoable dial edit, so a slider drag on one dial becomes one undo step.
    private static var lastEdit: (canvas: ObjectIdentifier, ids: Set<String>, at: Date)?
    /// Edits to the same dials closer together than this share one undo step.
    static let undoCoalescing: TimeInterval = 0.5

    static let logLimit = 100

    init(spec: CanvasSpec, lookFolder: URL?, look: Look?) {
        self.id = spec.id
        self.spec = spec
        self.lookFolder = lookFolder
        self.look = look
        self.locked = Set(spec.locked ?? [])
        self.values = Dials.resolved(specs: look?.dials ?? [], overrides: spec.dials)
        refreshRendered(push: false)
        refreshWarnings()
    }

    /// The canvas's id on its board. Fixed for the canvas's life, so reading it doesn't track `spec`.
    let id: String

    var title: String { look?.name ?? spec.url ?? spec.id }

    /// The look output this canvas shows. Nil for a `url` canvas or a look that failed to load.
    var output: LookOutput? { look?.output(spec.output) }

    /// look.json dials first, then declared dials whose ids look.json doesn't use.
    var dialSpecs: [DialSpec] {
        let fromLook = look?.dials ?? []
        let taken = Set(fromLook.map(\.id))
        return fromLook + declaredDials.filter { !taken.contains($0.id) }
    }

    func spec(for id: String) -> DialSpec? { dialSpecs.first { $0.id == id } }

    /// Set dial values. Values are clamped to their specs; unknown ids are ignored.
    /// Undoable. The designer's quick repeated edits to one dial share a step, and a held dial (between
    /// begin/endInteractiveEdit) is one step from grab to release. Claude's sets to a dial the designer is
    /// holding wait until they let go; `isHeld` says which those are.
    @discardableResult
    func set(_ newValues: [String: JSONValue], origin: EditOrigin = .designer) -> [String: JSONValue] {
        var now = newValues
        if origin == .claude {
            for id in newValues.keys where isHeld(id) {
                deferredSets[id] = newValues[id]
                now[id] = nil
            }
        }
        let single = now.count == 1 ? now.keys.first.flatMap { spec(for: $0)?.displayLabel } : nil
        let name = single.map { "Change \($0)" } ?? "Change Dials"
        return apply(now, undoName: origin.undoName(name), kind: .dials, origin: origin, coalesce: origin == .designer)
    }

    /// `kind` is `.dials` or `.reset`: what the activity entry says happened.
    private func apply(_ newValues: [String: JSONValue], undoName: String, kind: ActivityEntry.Kind, origin: EditOrigin,
                       coalesce: Bool) -> [String: JSONValue] {
        let before = values
        var changed: [String] = []
        var applied: [String: JSONValue] = [:]
        for (id, raw) in newValues {
            guard let spec = spec(for: id) else { continue }
            let v = Dials.clamp(spec, raw)
            applied[id] = v
            if values[id] != v {
                values[id] = v
                changed.append(id)
            }
        }
        if !changed.isEmpty {
            noteChanges(changed, origin: origin)
            // Inside the designer's hold, endInteractiveEdit registers the one step and the one activity entry.
            let inHold = origin == .designer && changed.allSatisfy(isHeld)
            if !inHold {
                registerUndo(before: before, changed: changed, name: undoName, coalesce: coalesce, origin: origin)
                let isReset = kind == .reset
                let all = changed.count == dialSpecs.count && changed.count > 1
                let summary = isReset ? (all ? "Reset all dials" : "Reset " + BoardModel.dialList(changed, on: self))
                                      : "Set " + BoardModel.dialList(changed, on: self)
                onActivity?(ActivityRecord(kind: kind, origin: origin, summary: summary,
                                           inverse: .dials(Self.previous(before, changed)),
                                           coalesceKey: coalesce ? "dials:" + changed.sorted().joined(separator: ",") : nil))
            }
            dialsDidChange(changed)
        }
        return applied
    }

    private static func previous(_ before: [String: JSONValue], _ ids: [String]) -> [String: JSONValue?] {
        var out: [String: JSONValue?] = [:]
        for id in ids { out[id] = .some(before[id]) }
        return out
    }

    /// Roll the given dials within their sweet spots. Locked dials keep their value, and Claude's rolls
    /// skip dials the designer is holding. With no ids, that's every live, visible dial that isn't locked, held,
    /// or being set by a state right now, for the designer and Claude alike.
    @discardableResult
    func roll(_ ids: [String]? = nil, origin: EditOrigin = .designer) -> [String: JSONValue] {
        var rng = SystemRandomNumberGenerator()
        var skip = locked
        if origin == .claude || ids == nil { skip.formUnion(heldDials.keys) }
        if ids == nil { skip.formUnion(dialDrivers.keys) }
        let rolled = Dials.roll(specs: dialSpecs, current: values, ids: ids, locked: skip, using: &rng)
        let changed = rolled.keys.filter { rolled[$0] != values[$0] }
        let before = values
        if !changed.isEmpty {
            values = rolled
            noteChanges(changed, origin: origin)
            registerUndo(before: before, changed: Array(changed), name: origin.undoName("Roll Dials"),
                         coalesce: false, origin: origin)
            let summary = changed.count == 1 ? "Rolled " + BoardModel.dialList(Array(changed), on: self) : "Rolled \(changed.count) dials"
            onActivity?(ActivityRecord(kind: .roll, origin: origin, summary: summary, inverse: .dials(Self.previous(before, Array(changed)))))
            dialsDidChange(Array(changed))
        }
        return rolled
    }

    /// Back to the look's defaults, for the given dials, or with no ids every dial that isn't locked.
    /// Claude's resets skip dials the designer is holding. One dial's reset is named for it: "Reset Ink".
    @discardableResult
    func reset(_ ids: [String]? = nil, origin: EditOrigin = .designer) -> [String: JSONValue] {
        var defaults: [String: JSONValue] = [:]
        for spec in dialSpecs where ids?.contains(spec.id) ?? !locked.contains(spec.id) {
            if origin == .claude && isHeld(spec.id) { continue }
            defaults[spec.id] = spec.default
        }
        let single = ids?.count == 1 ? ids?.first.flatMap { spec(for: $0)?.displayLabel } : nil
        let name = single.map { "Reset \($0)" } ?? "Reset Dials"
        return apply(defaults, undoName: origin.undoName(name), kind: .reset, origin: origin, coalesce: false)
    }

    /// The designer grabs a dial (a slider drag or similar). Everything until `endInteractiveEdit` is one undo step.
    func beginInteractiveEdit(_ id: String) {
        guard spec(for: id) != nil, heldDials[id] == nil else { return }
        heldDials[id] = .some(values[id])
    }

    /// The designer lets go: register the hold's one undo step, then apply what Claude set meanwhile.
    func endInteractiveEdit(_ id: String) {
        guard let start = heldDials.removeValue(forKey: id) else { return }
        if values[id] != start {
            var before = values
            before[id] = start
            let label = spec(for: id)?.displayLabel ?? id
            registerUndo(before: before, changed: [id], name: "Change \(label)", coalesce: false, origin: .designer)
            onActivity?(ActivityRecord(kind: .dials, origin: .designer, summary: "Set \(label)", inverse: .dials([id: start])))
            saveDials()
        }
        if let pending = deferredSets.removeValue(forKey: id) { set([id: pending], origin: .claude) }
    }

    func isHeld(_ id: String) -> Bool { heldDials[id] != nil }

    /// Claude set this dial while the designer holds it; the value lands when they let go.
    func isWaiting(_ id: String) -> Bool { deferredSets[id] != nil }

    /// Every dial with a Claude value waiting on the designer's release.
    var waitingDials: Set<String> { Set(deferredSets.keys) }

    /// Let go of every held dial, as a release would: each hold becomes its undo step and Claude's waiting
    /// sets land. For a canvas that's closing, or a dial row that went away mid-drag.
    func endAllHolds() {
        for id in heldDials.keys.sorted() { endInteractiveEdit(id) }
    }

    private func noteChanges(_ ids: some Sequence<String>, origin: EditOrigin) {
        let change = DialChange(origin: origin, date: Date())
        for id in ids { lastChanges[id] = change }
    }

    func toggleLock(_ id: String) {
        setLock(id, !locked.contains(id))
    }

    /// Lock or unlock a dial. Undoable: "Lock Ink", "Unlock Ink".
    func setLock(_ id: String, _ lock: Bool, origin: EditOrigin = .designer) {
        guard locked.contains(id) != lock else { return }
        if lock { locked.insert(id) } else { locked.remove(id) }
        spec.locked = locked.isEmpty ? nil : locked.sorted()
        let label = spec(for: id)?.displayLabel ?? id
        registerUndo(name: origin.undoName((lock ? "Lock " : "Unlock ") + label), coalescing: nil) { $0.setLock(id, !lock, origin: origin) }
        onSpecChanged?()
    }

    /// The designer is dragging this canvas right now.
    var isBeingMoved: Bool { moveStart != nil }

    /// Why Claude can't move, resize or close this canvas right now, as a plain error.
    func checkNotMoving() throws {
        if isBeingMoved { throw CommandError("The designer is moving \(id).") }
    }

    /// Move the canvas's top-left to a board position. Undoable; the designer's quick repeated moves (arrow-key
    /// nudges) share a step. Claude's move of a canvas the designer is dragging is dropped (see `checkNotMoving`).
    func move(to position: [Double], origin: EditOrigin = .designer) {
        guard position.count == 2, position != spec.position else { return }
        if origin == .claude && isBeingMoved { return }
        let old = spec.position
        spec.position = position
        if moveStart == nil {
            registerUndo(name: origin.undoName("Move Canvas"), coalescing: origin == .designer ? ["@position", "@designer"] : nil) {
                $0.move(to: old, origin: origin)
            }
            onActivity?(ActivityRecord(kind: .move, origin: origin, summary: "Moved", inverse: .position(old),
                                       coalesceKey: origin == .designer ? "move" : nil))
        }
        onSpecChanged?()
    }

    /// A drag starts: moves until `endInteractiveMove` are one undo step.
    func beginInteractiveMove() {
        if moveStart == nil { moveStart = spec.position }
    }

    /// The drag ends. Cancelled, the canvas goes back where it started and nothing is registered.
    func endInteractiveMove(cancel: Bool = false) {
        guard let start = moveStart else { return }
        moveStart = nil
        if cancel {
            if spec.position != start {
                spec.position = start
                onSpecChanged?()
            }
        } else if spec.position != start {
            registerUndo(name: "Move Canvas", coalescing: nil) { $0.move(to: start) }
            onActivity?(ActivityRecord(kind: .move, origin: .designer, summary: "Moved", inverse: .position(start)))
        }
    }

    /// Change the canvas's size in pixels. Undoable. Claude's resize of a canvas the designer is dragging is dropped.
    func resize(to size: [Double], origin: EditOrigin = .designer) {
        guard size.count == 2, size != spec.size else { return }
        if origin == .claude && isBeingMoved { return }
        let old = spec.size
        spec.size = size
        registerUndo(name: origin.undoName("Resize Canvas"), coalescing: nil) { $0.resize(to: old, origin: origin) }
        onActivity?(ActivityRecord(kind: .resize, origin: origin, summary: "Resized to \(sizeText)", inverse: .size(old)))
        onSpecChanged?()
    }

    /// Take the page's declared dials. Ids look.json already has are ignored. Declared dials resolve from the
    /// board's overrides, so a value set before a page reload survives it.
    /// Returns the declared ids whose value differs from what the page declared, so the host can push them.
    @discardableResult
    func declare(_ specs: [DialSpec]) -> [String] {
        let saved = savedDials
        let taken = Set(look?.dials.map(\.id) ?? [])
        let fresh = specs.filter { !taken.contains($0.id) }
        let gone = Set(declaredDials.map(\.id)).subtracting(fresh.map(\.id)).subtracting(taken)
        declaredDials = specs
        for id in gone { values[id] = nil }
        var differs: [String] = []
        for spec in fresh {
            let v = Dials.clamp(spec, saved?[spec.id] ?? spec.default)
            values[spec.id] = v
            if v != spec.default { differs.append(spec.id) }
        }
        refreshRendered(push: false)
        return differs
    }

    /// Re-read look.json and re-resolve values, keeping this canvas's overrides.
    /// Throws when look.json can't be read; the old look stays. Tells the host which rendered values changed.
    @discardableResult
    func reloadLook() throws -> [String] {
        guard let folder = lookFolder else { return [] }
        let fresh = try LookFile.loadLook(folder: folder)
        let old = renderedValues
        let saved = savedDials
        look = fresh
        values = Dials.resolved(specs: dialSpecs, overrides: saved)
        refreshRendered(push: false)
        refreshWarnings()
        let changed = Set(old.keys).union(renderedValues.keys).filter { old[$0] != renderedValues[$0] }.sorted()
        host?.lookDidReload(changed: changed)
        return changed
    }

    func log(level: String, text: String) {
        logs.append(LogLine(level: level, text: text, date: Date()))
        logCount += 1
        if logs.count > Self.logLimit { logs.removeFirst(logs.count - Self.logLimit) }
    }

    /// Error lines logged since the canvas last started loading, oldest first. A reload starts afresh,
    /// so an error that a fix and a reload cured stops counting.
    var errorsSinceLoad: [LogLine] {
        logs.suffix(min(logs.count, logCount - stretchStart)).filter { $0.level == "error" }
    }

    /// Forget every log line. The count of errors since the last load drops to 0 with them.
    func clearLogs() {
        logs.removeAll()
    }

    /// The canvas starts loading: lines from here on are a new stretch.
    func beginLoad() {
        lastLoad = Date()
        stretchStart = logCount
    }

    // MARK: - Activity

    /// The watcher reloaded this canvas because files in its look changed.
    func noteFileChange(_ paths: Set<String>) {
        // Editors save through temporary files that are gone by now; name only what's there.
        let present = lookFolder.map { folder in paths.filter { FileManager.default.fileExists(atPath: folder.appendingPathComponent($0).path) } } ?? []
        guard !present.isEmpty else { return }
        let names = present.sorted().map { ($0 as NSString).lastPathComponent }
        let summary = names.count == 1 ? "\(names[0]) changed" : "\(names[0]) and \(names.count - 1) more changed"
        onActivity?(ActivityRecord(kind: .fileChange, origin: nil, summary: summary))
    }

    /// Log the moment the canvas starts failing, and the moment it's ready again. Starting to load
    /// (outside a reload, which began its own stretch) starts a new stretch of log lines.
    private func statusDidChange(from old: Status) {
        if status == .loading && old != .loading && !reloading { beginLoad() }
        switch status {
        case .failed(let message) where !failing:
            failing = true
            let first = message.split(separator: "\n").first.map(String.init) ?? message
            onActivity?(ActivityRecord(kind: .failed, origin: nil, summary: first))
        case .ready where failing:
            failing = false
            onActivity?(ActivityRecord(kind: .recovered, origin: nil, summary: "Working again"))
        default:
            break
        }
    }

    // MARK: - Undo

    private func registerUndo(before: [String: JSONValue], changed: [String], name: String, coalesce: Bool, origin: EditOrigin) {
        var previous: [String: JSONValue?] = [:]
        for id in changed { previous[id] = .some(before[id]) }
        // The origin is part of the key, so the designer's and Claude's edits never share a step.
        let keys = Set(changed).union([origin == .claude ? "@claude" : "@designer"])
        registerUndo(name: name, coalescing: coalesce ? keys : nil) { $0.restore(previous, name: name) }
    }

    /// Register one undo step. Edits with the same `coalescing` keys on this canvas, closer together than
    /// `undoCoalescing`, share the first one's step: it already restores where the run began.
    /// Undoing or redoing the step selects and shows this canvas.
    private func registerUndo(name: String, coalescing keys: Set<String>?, _ step: @escaping @MainActor @Sendable (CanvasModel) -> Void) {
        guard let undo = undoManager, undo.isUndoRegistrationEnabled else { return }
        let replaying = undo.isUndoing || undo.isRedoing
        let now = Date()
        if let keys, !replaying, let last = Self.lastEdit, last.canvas == ObjectIdentifier(self),
           last.ids == keys, now.timeIntervalSince(last.at) < Self.undoCoalescing {
            Self.lastEdit?.at = now
            return
        }
        undo.registerStep(name, target: self) { model in
            step(model)
            model.onReveal?()
        }
        Self.lastEdit = replaying ? nil : keys.map { (ObjectIdentifier(self), $0, now) }
    }

    /// Put dials back as an undo or redo step, registering the opposite step. Values are clamped to the
    /// dials as they are now; a dial that's gone since is skipped, and one that had no value gets its default.
    private func restore(_ previous: [String: JSONValue?], name: String) {
        let before = values
        var changed: [String] = []
        for (id, value) in previous.sorted(by: { $0.key < $1.key }) {
            guard let spec = spec(for: id) else { continue }
            let v = Dials.clamp(spec, value ?? spec.default)
            guard values[id] != v else { continue }
            values[id] = v
            changed.append(id)
        }
        guard !changed.isEmpty else { return }
        noteChanges(changed, origin: .designer)
        registerUndo(before: before, changed: changed, name: name, coalesce: false, origin: .designer)
        dialsDidChange(changed)
    }

    /// Base values changed: save the overrides, and let the rendered values follow (a state may hold
    /// some of these dials, so the renderer hears only about what it actually shows differently).
    /// Inside the designer's hold the overrides wait for their release: writing `spec` on every slider tick would
    /// redraw everything that reads it (the canvas list, the canvas's frame on the board).
    private func dialsDidChange(_ changed: [String]) {
        refreshRendered()
        onDialsChanged?(changed)
        if !changed.allSatisfy(isHeld) { saveDials() }
    }

    /// The overrides the board file should hold now: values that differ from their defaults, plus saved
    /// values for dials the look doesn't declare right now (a page that hasn't declared yet, a dial
    /// look.json dropped for a moment), so they come back with their dial. Up to date even mid-hold, when
    /// `spec.dials` still has the values from before it.
    var savedDials: [String: JSONValue]? {
        var overrides = spec.dials ?? [:]
        for dial in dialSpecs { overrides[dial.id] = nil }
        overrides.merge(Dials.overrides(specs: dialSpecs, values: values)) { $1 }
        return overrides.isEmpty ? nil : overrides
    }

    /// Write the overrides into `spec`, only when they changed, and tell the board to save.
    private func saveDials() {
        let fresh = savedDials
        if fresh != spec.dials { spec.dials = fresh }
        onSpecChanged?()
    }
}
