import AppKit
import LayerThingEngine
import Observation
import QuartzCore

/// Who made an edit: the designer at the window, or Claude over the control socket.
enum EditOrigin: Hashable, Sendable {
    case designer, claude

    /// The undo menu's name for an action: Claude's edits say so ("Move Canvas by Claude").
    func undoName(_ action: String) -> String {
        switch self {
        case .designer: action
        case .claude: "\(action) by Claude"
        }
    }

    /// The word the control protocol uses for this origin.
    var word: String {
        switch self {
        case .designer: "designer"
        case .claude: "claude"
        }
    }
}

/// Who last changed a dial, and when.
struct DialChange: Equatable, Sendable {
    var origin: EditOrigin
    var date: Date
}

/// The layer and state setting a dial right now.
struct DialDriver: Hashable, Sendable {
    var layer: String
    var state: String
}

/// One canvas on a board: its spec as the board file keeps it, the look it shows, the dial values the
/// designer and Claude set, the holds and locks on them, its log, and the states it runs.
@Observable
final class CanvasModel: Identifiable {
    enum Status: Equatable, Sendable, CustomStringConvertible {
        case loading
        case ready
        case failed(String)

        var description: String {
            switch self {
            case .loading: "loading"
            case .ready: "ready"
            case .failed(let message): "failed: \(message)"
            }
        }
    }

    /// One line the page wrote, or the app wrote about it.
    struct LogLine: Equatable, Identifiable, Sendable {
        let id: UUID
        let level: String
        let date: Date
        let text: String
        /// Where the line falls in everything this canvas ever logged; a load remembers the serial it began at.
        let serial: Int
    }

    /// Lines kept per canvas; older ones drop off.
    static let logLimit = 100
    /// A designer's edits of the same kind this close together make one undo step.
    static let undoCoalescing: TimeInterval = 0.5

    let id: String
    var spec: CanvasSpec
    var lookFolder: URL?
    var look: Look?
    /// Dials the page declared for itself (a web page through the bridge), beyond the look's own.
    var declaredDials: [DialSpec] = []
    /// The base value of every declared dial, clamped to it. States draw on top of these.
    var values: [String: JSONValue] = [:]
    var locked: Set<String> = []
    var logs: [LogLine] = []
    private(set) var lastLoad: Date? = nil
    var inputValues: [String: JSONValue] = [:]
    var layerStatus: [String: StateMachine.LayerStatus] = [:]
    /// The values the picture shows: the base values with the states applied.
    var renderedValues: [String: JSONValue] = [:]
    var graph: GraphSpec? = nil
    var lastChanges: [String: DialChange] = [:]
    var warnings: [String] = []
    var highlightedDials: Set<String> = []
    var thumbnail: NSImage? = nil
    /// Claude added this canvas while the designer was busy elsewhere; cleared once the designer selects it.
    var isNewFromClaude = false
    var dialDrivers: [String: DialDriver] = [:]
    /// Dials the designer is holding (dragging a slider), with each one's value when the hold began.
    private(set) var heldDials: [String: JSONValue?] = [:]

    private var currentStatus: Status = .loading
    /// Log serial at the start of the current load; errors after it count against the canvas.
    private var stretchStart = 0
    /// Claude's values for held dials, applied when the designer lets go.
    private var deferredValues: [String: JSONValue] = [:]
    /// Where the canvas was when the designer started dragging it.
    private var moveStart: [Double]? = nil

    @ObservationIgnored var run = StateRun()
    @ObservationIgnored var onActivity: ((ActivityRecord) -> Void)?
    @ObservationIgnored var onReveal: (() -> Void)?
    @ObservationIgnored var onNeedsTicks: (() -> Void)?
    @ObservationIgnored var onDialsChanged: (([String]) -> Void)?
    @ObservationIgnored var onSpecChanged: (() -> Void)?
    @ObservationIgnored weak var host: (any CanvasHosting)?
    @ObservationIgnored weak var undoManager: UndoManager?
    /// The board this canvas is on, told when its spec changes so the file is written.
    @ObservationIgnored weak var board: BoardModel?

    /// Saved values for dials nothing declares right now. They stay in the board file and come back
    /// when their dial does.
    @ObservationIgnored private var stash: [String: JSONValue] = [:]
    @ObservationIgnored private var logSerial = 0
    /// The failure last put in Activity, so a repeat of it isn't logged again.
    @ObservationIgnored private var reportedFailure: String?
    @ObservationIgnored private var lastStep: StepMark?

    /// The designer's newest undo step on this canvas, which a quick repeat of the same edit folds into.
    private struct StepMark {
        var key: String
        var date: Date
        var serial: Int
    }

    init(spec: CanvasSpec, lookFolder: URL?, look: Look?) {
        id = spec.id
        self.spec = spec
        self.lookFolder = lookFolder
        self.look = look
        locked = Set(spec.locked ?? [])
        let saved = spec.dials ?? [:]
        var resolved: [String: JSONValue] = [:]
        for dial in look?.dials ?? [] {
            resolved[dial.id] = Dials.clamp(dial, saved[dial.id] ?? dial.default)
        }
        values = resolved
        stash = saved.filter { resolved[$0.key] == nil }
        if look != nil, lookFolder != nil { loadGraph() }
        refreshWarnings()
        refreshRendered(push: false)
    }

    // MARK: - What it shows

    /// The canvas's own name, else its look's, else its address.
    var title: String {
        if let name = spec.name?.trimmingCharacters(in: .whitespacesAndNewlines), !name.isEmpty { return name }
        if let look { return look.name }
        if let url = spec.url { return url }
        if let folder = lookFolder { return folder.lastPathComponent }
        return id
    }

    /// The look output this canvas draws: the one its spec names, else the look's first.
    var output: LookOutput? { look?.output(spec.output) }

    /// The look's dials, then any the page declared that the look doesn't.
    var dialSpecs: [DialSpec] {
        let own = look?.dials ?? []
        guard !declaredDials.isEmpty else { return own }
        let ids = Set(own.map(\.id))
        return own + declaredDials.filter { !ids.contains($0.id) }
    }

    func spec(for id: String) -> DialSpec? { dialSpecs.first { $0.id == id } }

    /// What the board file keeps for the dials: values that differ from their defaults, and saved values
    /// for dials not declared right now. Nil when there are none.
    var savedDials: [String: JSONValue]? {
        var saved = stash
        for (id, value) in Dials.overrides(specs: dialSpecs, values: values) { saved[id] = value }
        return saved.isEmpty ? nil : saved
    }

    // MARK: - Status and log

    var status: Status {
        get { currentStatus }
        set { changeStatus(to: newValue) }
    }

    private func changeStatus(to new: Status) {
        guard new != currentStatus else { return }
        currentStatus = new
        switch new {
        case .loading:
            startStretch()
        case .ready:
            if reportedFailure != nil {
                reportedFailure = nil
                report(ActivityRecord(kind: .recovered, origin: nil, summary: "\(title) loaded again"))
            }
            if run.start == nil { startClock() }
        case .failed(let message):
            if reportedFailure != message {
                reportedFailure = message
                let line = message.split(separator: "\n", omittingEmptySubsequences: true).first.map(String.init) ?? message
                report(ActivityRecord(kind: .failed, origin: nil, summary: "\(title) failed: \(line)"))
            }
        }
    }

    /// A load starts: what the page logs from here on is what counts against it.
    func beginLoad() {
        if currentStatus == .loading { startStretch() } else { status = .loading }
    }

    func startStretch() {
        stretchStart = logSerial
        lastLoad = Date()
    }

    func log(level: String, text: String) {
        logSerial += 1
        var lines = logs
        lines.append(LogLine(id: UUID(), level: level, date: Date(), text: text, serial: logSerial))
        if lines.count > Self.logLimit { lines.removeFirst(lines.count - Self.logLimit) }
        logs = lines
    }

    /// Error lines still kept that came after the latest load began.
    var errorsSinceLoad: [LogLine] {
        let start = stretchStart
        return logs.filter { $0.serial > start && $0.level == "error" }
    }

    func clearLogs() {
        if !logs.isEmpty { logs = [] }
    }

    /// A file in the look folder changed on disk.
    func noteFileChange(_ paths: Set<String>) {
        guard !paths.isEmpty else { return }
        let names = paths.sorted()
        var shown = names.prefix(3).joined(separator: ", ")
        if names.count > 3 { shown += " and \(names.count - 3) more" }
        report(ActivityRecord(kind: .fileChange, origin: nil, summary: "\(shown) changed"))
    }

    func report(_ record: ActivityRecord) {
        onActivity?(record)
    }

    // MARK: - Dial values

    /// Sets dials and answers with the values that landed, clamped. Ids the canvas doesn't declare are
    /// ignored. Claude's values for dials the designer is holding wait for the release and are left out.
    @discardableResult
    func set(_ newValues: [String: JSONValue], origin: EditOrigin = .designer) -> [String: JSONValue] {
        var landed: [String: JSONValue] = [:]
        var waiting = deferredValues
        for (id, raw) in newValues {
            guard let dial = spec(for: id) else { continue }
            let value = Dials.clamp(dial, raw)
            if origin == .claude && isHeld(id) {
                waiting[id] = value
            } else {
                landed[id] = value
            }
        }
        if waiting != deferredValues { deferredValues = waiting }

        let before = values
        let moved = store(landed)
        guard !moved.isEmpty else { return landed }
        noteChanges(moved, origin: origin)
        // The designer's ticks inside a hold make one step when the hold ends.
        let ticking = origin == .designer && moved.allSatisfy { isHeld($0) }
        if !ticking {
            let previous = Self.previous(before, moved)
            let key = origin == .designer ? "dials:" + moved.joined(separator: ",") : nil
            let name = origin.undoName(changeName(moved))
            step(name, key: key) { $0.putValues(previous, name: name) }
            report(ActivityRecord(kind: .dials, origin: origin, summary: changeSummary(moved), inverse: .dials(previous), coalesceKey: key))
        }
        valuesDidChange(commit: !ticking)
        return landed
    }

    /// New values in the sweet spots. With no ids: the live, visible dials that aren't locked, held or set
    /// by a state right now. Named dials roll unless locked or held.
    @discardableResult
    func roll(_ ids: [String]? = nil, origin: EditOrigin = .designer) -> [String: JSONValue] {
        let chosen: [String]
        if let ids {
            chosen = orderedIDs(ids).filter { spec(for: $0) != nil && !locked.contains($0) && !isHeld($0) }
        } else {
            let driven = dialDrivers
            chosen = dialSpecs.filter {
                $0.hidden != true && $0.isLive && !locked.contains($0.id) && !isHeld($0.id) && driven[$0.id] == nil
            }.map(\.id)
        }
        guard !chosen.isEmpty else { return [:] }
        let specs = chosen.compactMap { spec(for: $0) }
        var generator = SystemRandomNumberGenerator()
        let rolled = Dials.roll(specs: specs, current: values, ids: chosen, using: &generator)
        var new: [String: JSONValue] = [:]
        for dial in specs {
            if let value = rolled[dial.id] { new[dial.id] = Dials.clamp(dial, value) }
        }
        let name = ids != nil && chosen.count == 1 ? "Roll \(dialLabel(chosen[0]))" : "Roll Dials"
        applyBatch(new, origin: origin, kind: .roll, name: name, summary: "Rolled " + BoardModel.dialList(chosen, on: self))
        return new
    }

    /// Back to the defaults. With no ids: every dial that isn't locked or held. Named locked dials reset too;
    /// held ones never do.
    @discardableResult
    func reset(_ ids: [String]? = nil, origin: EditOrigin = .designer) -> [String: JSONValue] {
        let chosen: [String]
        if let ids {
            chosen = orderedIDs(ids).filter { spec(for: $0) != nil && !isHeld($0) }
        } else {
            chosen = dialSpecs.filter { !locked.contains($0.id) && !isHeld($0.id) }.map(\.id)
        }
        var new: [String: JSONValue] = [:]
        for id in chosen {
            if let dial = spec(for: id) { new[id] = Dials.clamp(dial, dial.default) }
        }
        guard !new.isEmpty else { return [:] }
        let name = ids != nil && chosen.count == 1 ? "Reset \(dialLabel(chosen[0]))" : "Reset Dials"
        applyBatch(new, origin: origin, kind: .reset, name: name, summary: "Reset " + BoardModel.dialList(chosen, on: self))
        return new
    }

    /// A roll or a reset: one undo step and one Activity entry.
    private func applyBatch(_ new: [String: JSONValue], origin: EditOrigin, kind: ActivityEntry.Kind, name: String, summary: String) {
        let before = values
        let moved = store(new)
        guard !moved.isEmpty else { return }
        noteChanges(moved, origin: origin)
        let previous = Self.previous(before, moved)
        let undoName = origin.undoName(name)
        step(undoName, key: nil) { $0.putValues(previous, name: undoName) }
        report(ActivityRecord(kind: kind, origin: origin, summary: summary, inverse: .dials(previous)))
        valuesDidChange(commit: true)
    }

    /// Undo and redo: values as they were, clamped to each dial as it is now. Dials that are gone are skipped.
    func putValues(_ target: [String: JSONValue?], name: String) {
        var inverse: [String: JSONValue?] = [:]
        var new: [String: JSONValue] = [:]
        for (id, value) in target {
            guard let dial = spec(for: id) else { continue }
            inverse.updateValue(values[id], forKey: id)
            new[id] = Dials.clamp(dial, value ?? dial.default)
        }
        let moved = store(new)
        undoManager?.registerStep(name, target: self) { $0.putValues(inverse, name: name) }
        lastStep = nil
        if !moved.isEmpty { valuesDidChange(commit: true) }
    }

    /// Puts new values in and returns the ids that moved, in dial order.
    private func store(_ new: [String: JSONValue]) -> [String] {
        var next = values
        var moved: [String] = []
        for (id, value) in new where next[id] != value {
            next[id] = value
            moved.append(id)
        }
        guard !moved.isEmpty else { return [] }
        values = next
        return orderedIDs(moved)
    }

    private func noteChanges(_ ids: [String], origin: EditOrigin) {
        var changes = lastChanges
        let now = Date()
        for id in ids { changes[id] = DialChange(origin: origin, date: now) }
        lastChanges = changes
    }

    /// The picture follows the new values; outside a hold, so does the spec the board file is written from.
    private func valuesDidChange(commit: Bool) {
        refreshRendered(push: true)
        if commit { commitSpec() }
    }

    /// Writes the saved values and locks into `spec` when they differ, and tells the board once.
    func commitSpec() {
        var changed = false
        let dials = savedDials
        if spec.dials != dials {
            spec.dials = dials
            changed = true
        }
        let lockList = locked.isEmpty ? nil : locked.sorted()
        if spec.locked != lockList {
            spec.locked = lockList
            changed = true
        }
        if changed { specDidChange() }
    }

    func specDidChange() {
        board?.canvasDidChange(self)
        onSpecChanged?()
    }

    private static func previous(_ before: [String: JSONValue], _ ids: [String]) -> [String: JSONValue?] {
        var previous: [String: JSONValue?] = [:]
        for id in ids { previous.updateValue(before[id], forKey: id) }
        return previous
    }

    // MARK: - Holds

    func beginInteractiveEdit(_ id: String) {
        guard !isHeld(id) else { return }
        heldDials.updateValue(values[id], forKey: id)
    }

    /// The designer let go: their drag becomes one undo step, then Claude's waiting value lands.
    func endInteractiveEdit(_ id: String) {
        guard let index = heldDials.index(forKey: id) else { return }
        let start = heldDials[index].value
        heldDials.remove(at: index)
        if values[id] != start {
            let previous: [String: JSONValue?] = [id: start]
            let name = changeName([id])
            step(name, key: nil) { $0.putValues(previous, name: name) }
            report(ActivityRecord(kind: .dials, origin: .designer, summary: changeSummary([id]), inverse: .dials(previous)))
        }
        if let waiting = deferredValues[id] {
            deferredValues.removeValue(forKey: id)
            set([id: waiting], origin: .claude)
        }
        commitSpec()
    }

    func isHeld(_ id: String) -> Bool { heldDials.index(forKey: id) != nil }

    func isWaiting(_ id: String) -> Bool { deferredValues[id] != nil }

    /// Dials with a value from Claude waiting for the designer to let go.
    var waitingDials: Set<String> { Set(deferredValues.keys) }

    func endAllHolds() {
        for id in heldDials.keys.sorted() { endInteractiveEdit(id) }
    }

    // MARK: - Locks

    func toggleLock(_ id: String) {
        setLock(id, !locked.contains(id), origin: .designer)
    }

    func setLock(_ id: String, _ lock: Bool, origin: EditOrigin = .designer) {
        guard locked.contains(id) != lock else { return }
        putLock(id, lock, name: origin.undoName("\(lock ? "Lock" : "Unlock") \(dialLabel(id))"))
    }

    private func putLock(_ id: String, _ lock: Bool, name: String) {
        if lock { locked.insert(id) } else { locked.remove(id) }
        undoManager?.registerStep(name, target: self) { $0.putLock(id, !lock, name: name) }
        lastStep = nil
        commitSpec()
    }

    // MARK: - Place and size

    var isBeingMoved: Bool { moveStart != nil }

    /// Claude may not move, resize or close a canvas the designer is dragging.
    func checkNotMoving() throws {
        if isBeingMoved { throw CommandError("The designer is moving \(id).") }
    }

    func beginInteractiveMove() {
        if moveStart == nil { moveStart = spec.position }
    }

    /// The drag ended: one undo step from where it began, or with `cancel`, back where it began.
    func endInteractiveMove(cancel: Bool = false) {
        guard let start = moveStart else { return }
        moveStart = nil
        if cancel {
            if spec.position != start { spec.position = start }
            return
        }
        guard spec.position != start else { return }
        let name = EditOrigin.designer.undoName("Move Canvas")
        step(name, key: nil) { $0.putPosition(start, name: name) }
        report(ActivityRecord(kind: .move, origin: .designer, summary: moveSummary, inverse: .position(start)))
        specDidChange()
    }

    func move(to position: [Double], origin: EditOrigin = .designer) {
        if origin == .claude && isBeingMoved { return }
        guard position != spec.position else { return }
        if isBeingMoved {
            // A tick of the designer's drag: the step comes when it ends.
            spec.position = position
            return
        }
        let before = spec.position
        spec.position = position
        let name = origin.undoName("Move Canvas")
        let key = origin == .designer ? "move" : nil
        step(name, key: key) { $0.putPosition(before, name: name) }
        report(ActivityRecord(kind: .move, origin: origin, summary: moveSummary, inverse: .position(before), coalesceKey: key))
        specDidChange()
    }

    func resize(to size: [Double], origin: EditOrigin = .designer) {
        if origin == .claude && isBeingMoved { return }
        guard size != spec.size else { return }
        let before = spec.size
        spec.size = size
        let name = origin.undoName("Resize Canvas")
        let key = origin == .designer ? "resize" : nil
        step(name, key: key) { $0.putSize(before, name: name) }
        report(ActivityRecord(kind: .resize, origin: origin, summary: resizeSummary, inverse: .size(before), coalesceKey: key))
        specDidChange()
    }

    private func putPosition(_ position: [Double], name: String) {
        let before = spec.position
        spec.position = position
        undoManager?.registerStep(name, target: self) { $0.putPosition(before, name: name) }
        lastStep = nil
        specDidChange()
    }

    private func putSize(_ size: [Double], name: String) {
        let before = spec.size
        spec.size = size
        undoManager?.registerStep(name, target: self) { $0.putSize(before, name: name) }
        lastStep = nil
        specDidChange()
    }

    private var moveSummary: String {
        "Moved \(title) to \(Self.number(spec.x)), \(Self.number(spec.y))"
    }

    private var resizeSummary: String {
        "Resized \(title) to \(Self.number(spec.width)) × \(Self.number(spec.height))"
    }

    // MARK: - Declaring and reading the look

    /// The page declared its dials. Each keeps its value (a dial being dragged keeps the dragged one), or takes
    /// a saved value, or its default. Returns the declared ids whose value isn't their default.
    @discardableResult
    func declare(_ specs: [DialSpec]) -> [String] {
        let lookIDs = Set((look?.dials ?? []).map(\.id))
        var seen = Set<String>()
        let fresh = specs.filter { !lookIDs.contains($0.id) && seen.insert($0.id).inserted }
        let oldSpecs = dialSpecs
        let oldValues = values
        if fresh != declaredDials { declaredDials = fresh }
        _ = rebuildValues(oldSpecs: oldSpecs, oldValues: oldValues)
        refreshRendered(push: true)
        if heldDials.isEmpty { commitSpec() }
        var differs: [String] = []
        for declared in specs where !differs.contains(declared.id) {
            guard let dial = spec(for: declared.id), let value = values[dial.id] else { continue }
            if value != Dials.clamp(dial, dial.default) { differs.append(dial.id) }
        }
        return differs
    }

    /// Reads look.json again. Values keep to the dials as they are now; values of dials the look dropped are
    /// kept for when they come back. Returns the dial ids whose values moved. With `notifyHost` false the
    /// host doesn't hear `lookDidReload`: the caller reloads it itself (Canvas ▸ Reload), so it loads once.
    @discardableResult
    func reloadLook(notifyHost: Bool = true) throws -> [String] {
        guard let folder = lookFolder else { throw CommandError("\(title) has no look folder.") }
        let new = try LookFile.loadLook(folder: folder)
        let hadLook = look != nil
        let oldSpecs = dialSpecs
        let oldValues = values
        let oldRendered = renderedValues
        if look != new { look = new }
        var changed = rebuildValues(oldSpecs: oldSpecs, oldValues: oldValues)
        loadGraph()
        refreshWarnings()
        refreshRendered(push: false)
        for (id, value) in renderedValues where oldRendered[id] != value && !changed.contains(id) { changed.append(id) }
        changed = orderedIDs(changed)
        if heldDials.isEmpty { commitSpec() }
        if !hadLook, currentStatus.isFailure {
            // The host is made now that there's a look; it says when the canvas is ready.
            status = .loading
        }
        if notifyHost { host?.lookDidReload(changed: changed) }
        return changed
    }

    /// Recomputes `values` for the dials declared now and returns the ids whose value moved.
    private func rebuildValues(oldSpecs: [DialSpec], oldValues: [String: JSONValue]) -> [String] {
        let specs = dialSpecs
        let ids = Set(specs.map(\.id))
        var kept = stash
        for dial in oldSpecs where !ids.contains(dial.id) {
            if let value = oldValues[dial.id], value != Dials.clamp(dial, dial.default) { kept[dial.id] = value }
        }
        var next: [String: JSONValue] = [:]
        for dial in specs {
            next[dial.id] = Dials.clamp(dial, oldValues[dial.id] ?? kept[dial.id] ?? dial.default)
            kept.removeValue(forKey: dial.id)
        }
        stash = kept
        let moved = specs.map(\.id).filter { oldValues[$0] != next[$0] }
        if values != next { values = next }
        return moved
    }

    // MARK: - Names

    func dialLabel(_ id: String) -> String {
        spec(for: id)?.displayLabel ?? LabelText.fromID(id)
    }

    /// Ids without repeats, in the order the dials are declared; unknown ids after, by name.
    func orderedIDs(_ ids: [String]) -> [String] {
        var seen = Set<String>()
        let unique = ids.filter { seen.insert($0).inserted }
        let order = Dictionary(dialSpecs.enumerated().map { ($1.id, $0) }, uniquingKeysWith: { first, _ in first })
        return unique.sorted { a, b in
            switch (order[a], order[b]) {
            case let (x?, y?): return x < y
            case (_?, nil): return true
            case (nil, _?): return false
            case (nil, nil): return a < b
            }
        }
    }

    private func changeName(_ ids: [String]) -> String {
        ids.count == 1 ? "Change \(dialLabel(ids[0]))" : "Change Dials"
    }

    private func changeSummary(_ ids: [String]) -> String {
        if ids.count == 1, let value = values[ids[0]] {
            return "Set \(dialLabel(ids[0])) to \(Self.text(value))"
        }
        return "Set " + BoardModel.dialList(ids, on: self)
    }

    /// A value as a line of Activity shows it.
    static func text(_ value: JSONValue) -> String {
        switch value {
        case .number(let n): number(n)
        case .string(let s): s
        case .bool(let b): b ? "on" : "off"
        case .null: "nothing"
        case .array, .object: "a list"
        }
    }

    /// A number with at most three decimals and no trailing zeros.
    static func number(_ n: Double) -> String {
        guard n.isFinite else { return "\(n)" }
        let rounded = (n * 1000).rounded() / 1000
        if rounded == rounded.rounded(), abs(rounded) < 1e15 { return String(Int64(rounded)) }
        var text = String(format: "%.3f", rounded)
        while text.hasSuffix("0") { text.removeLast() }
        if text.hasSuffix(".") { text.removeLast() }
        return text
    }

    // MARK: - Undo steps

    /// Registers an undo step, or with a key, folds a designer's quick repeat into their step just before.
    private func step(_ name: String, key: String?, _ body: @escaping @MainActor @Sendable (CanvasModel) -> Void) {
        guard let undoManager else { return }
        let now = Date()
        if let key, !undoManager.isUndoing, !undoManager.isRedoing, let last = lastStep, last.key == key,
           last.serial == UndoStepSerial.current, now.timeIntervalSince(last.date) <= Self.undoCoalescing,
           undoManager.undoActionName == name {
            lastStep = StepMark(key: key, date: now, serial: last.serial)
            return
        }
        undoManager.registerStep(name, target: self, body)
        lastStep = key.map { StepMark(key: $0, date: now, serial: UndoStepSerial.current) }
    }
}
