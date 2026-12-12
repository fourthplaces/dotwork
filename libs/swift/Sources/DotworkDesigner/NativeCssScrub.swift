import Foundation
import SwiftUI

/// Reversible numeric CSS scrub shared by the inspector (`CssFieldRow`) and stage hosts.
///
/// - `begin` / final `preview` + `commit` / `cancel` go through `DotworkDesignerCore.transitionEditSession`
///   here only — never per drag frame.
/// - During a drag, `preview(_:)` only calls registered host callbacks with one scalar CSS value
///   (HTML: isolated-world `style.setProperty`; SwiftUI stage: a local style override).
/// - `end(commit: true)` returns at most one `NativePcStyleAssignment` (units preserved) for the caller
///   to dispatch as `.pcAuthoring(.setStyles(...))`; `cancel()` restores host originals and never commits.
@MainActor
public final class NativeCssScrub: ObservableObject {
    public enum HostCommand: Equatable, Sendable {
        /// Apply a preview value (e.g. `"12.5px"`) to `property` of `virtId`.
        case apply(virtId: String, property: String, value: String)
        /// Restore the pre-scrub value exactly.
        case restore(virtId: String, property: String)
        /// Committed: drop bookkeeping; the next document render supersedes the preview.
        case release(virtId: String, property: String)
    }

    public struct Scrub: Equatable, Sendable {
        public let editId: String
        public let virtId: String
        public let property: String
        public let unit: String
        public let origin: Double
        public let docGeneration: UInt64
    }

    public typealias Transition = @MainActor (EditSessionState, EditSessionEvent) throws -> EditSessionTransitionResult

    /// Changes only at begin / end (never per frame).
    @Published public private(set) var active: Scrub?
    /// Latest preview value (not published: drag frames don't re-render SwiftUI).
    public private(set) var current: Double = 0

    private var session = EditSessionState()
    private var hosts: [String: @MainActor (HostCommand) -> Void] = [:]
    private var docGeneration: UInt64 = 0
    private var surfaceId = "main"
    private let transition: Transition

    public init(transition: @escaping Transition = { try DotworkDesignerCore.transitionEditSession(current: $0, event: $1) }) {
        self.transition = transition
    }

    // MARK: Hosts

    public func attachHost(_ key: String, _ apply: @escaping @MainActor (HostCommand) -> Void) {
        hosts[key] = apply
    }

    public func detachHost(_ key: String) {
        hosts[key] = nil
    }

    // MARK: Context (cancels on change)

    public func sync(docGeneration: UInt64, surfaceId: String) {
        if active != nil, docGeneration != self.docGeneration || surfaceId != self.surfaceId { cancel() }
        self.docGeneration = docGeneration
        self.surfaceId = surfaceId
    }

    // MARK: Lifecycle

    /// Parses `raw` (`12px`, `1.5`, `-4rem`) and opens a Rust edit session. Returns `false` if not numeric.
    @discardableResult
    public func begin(virtId: String, property: String, raw: String) -> Bool {
        guard let parsed = Self.numeric(raw), !virtId.isEmpty, !property.isEmpty else { return false }
        let (origin, unit) = parsed
        if active != nil { cancel() }
        let target = NodeRef(targetId: "paperclip/css", surfaceId: surfaceId, runtimeId: virtId, virtId: virtId)
        guard let result = try? transition(session, .begin(
            docGeneration: docGeneration, surfaceId: surfaceId, target: target, originValues: [property: origin]
        )), let opened = result.state.active else { return false }
        session = result.state
        current = origin
        active = Scrub(editId: opened.editId, virtId: virtId, property: property, unit: unit,
                       origin: origin, docGeneration: docGeneration)
        return true
    }

    /// Per-frame: host scalar callbacks only.
    public func preview(_ value: Double) {
        guard let scrub = active, value.isFinite, abs(value) <= 1_000_000 else { return }
        current = value
        broadcast(.apply(virtId: scrub.virtId, property: scrub.property, value: Self.format(value, unit: scrub.unit)))
    }

    /// Ends the scrub. With `commit` and a changed value, returns the single assignment to dispatch.
    public func end(commit: Bool) -> NativePcStyleAssignment? {
        guard let scrub = active else { return nil }
        guard commit, current != scrub.origin else {
            cancel()
            return nil
        }
        let value = current
        let gen = scrub.docGeneration
        let committed: EditSessionTransitionResult
        do {
            session = try transition(session, .preview(editId: scrub.editId, docGeneration: gen, values: [scrub.property: value])).state
            committed = try transition(session, .commit(editId: scrub.editId, docGeneration: gen))
        } catch {
            cancel()
            return nil
        }
        guard committed.effects.contains(where: Self.isCommit) else {
            cancel()
            return nil
        }
        session = committed.state
        active = nil
        broadcast(.release(virtId: scrub.virtId, property: scrub.property))
        return NativePcStyleAssignment(property: scrub.property, value: Self.expr(value, unit: scrub.unit))
    }

    /// Restores host originals; never commits. Safe to call when idle.
    public func cancel() {
        guard let scrub = active else { return }
        active = nil
        if let result = try? transition(session, .cancel(editId: scrub.editId)) {
            session = result.state
        } else {
            session = EditSessionState(nextSeq: session.nextSeq)
        }
        broadcast(.restore(virtId: scrub.virtId, property: scrub.property))
    }

    private func broadcast(_ command: HostCommand) {
        for apply in hosts.values { apply(command) }
    }

    private static func isCommit(_ effect: EditSessionEffect) -> Bool {
        if case .commitWorkspaceTransaction = effect { return true }
        return false
    }

    // MARK: Pure helpers

    /// `(value, unit)` for a plain number or measurement; `nil` for tokens, keywords, colors, etc.
    public nonisolated static func numeric(_ raw: String) -> (Double, String)? {
        switch PcExpr.parseInspectorInput(raw) {
        case .number(let v)?: return v.isFinite ? (v, "") : nil
        case .measurement(let v, let unit)?: return v.isFinite ? (v, unit) : nil
        default: return nil
        }
    }

    public nonisolated static func expr(_ value: Double, unit: String) -> PcExpr {
        unit.isEmpty ? .number(value) : .measurement(value: value, unit: unit)
    }

    /// Compact CSS scalar (`12px`, `0.25`, `-1.5rem`); at most 4 decimals.
    public nonisolated static func format(_ value: Double, unit: String) -> String {
        let rounded = (value * 10_000).rounded() / 10_000
        let text = rounded == rounded.rounded() ? String(Int64(rounded)) : String(rounded)
        return text + unit
    }

    /// Drag step: fine for unitless / em-ish small values, 1 otherwise.
    public nonisolated static func step(unit: String, origin: Double) -> Double {
        ["", "em", "rem", "fr"].contains(unit) && abs(origin) < 10 ? 0.1 : 1
    }

    /// Scrubbed value for a horizontal drag of `dx` points, snapped to `step`.
    public nonisolated static func scrubbed(origin: Double, dx: Double, unit: String) -> Double {
        let s = step(unit: unit, origin: origin)
        return ((origin + dx * s) / s).rounded() * s
    }
}

private struct NativeCssScrubKey: EnvironmentKey {
    static let defaultValue: NativeCssScrub? = nil
}

extension EnvironmentValues {
    /// Optional shared scrub controller (inspector rows render no scrub handle without it).
    public var nativeCssScrub: NativeCssScrub? {
        get { self[NativeCssScrubKey.self] }
        set { self[NativeCssScrubKey.self] = newValue }
    }
}
