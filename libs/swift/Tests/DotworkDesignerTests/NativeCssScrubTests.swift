import CoreGraphics
import DotworkDesigner
import Foundation
import Testing

/// Deterministic stand-in for `DotworkDesignerCore.transitionEditSession` that records every event
/// (so tests can assert there is no per-frame Rust traffic).
@MainActor
private final class FakeEditSession {
    var events: [String] = []
    var commitEffect = true

    func transition(_ state: EditSessionState, _ event: EditSessionEvent) throws -> EditSessionTransitionResult {
        let json = String(decoding: try JSONEncoder().encode(event), as: UTF8.self)
        let type = (try JSONSerialization.jsonObject(with: Data(json.utf8)) as? [String: Any])?["type"] as? String ?? "?"
        events.append(type)
        let target = #"{"targetId":"paperclip/css","surfaceId":"main","mountPath":[],"runtimeId":"n1","virtId":"n1"}"#
        let active = #"{"editId":"e1","txGroupId":"t1","docGeneration":3,"surfaceId":"main","target":\#(target)}"#
        let result: String
        switch type {
        case "begin", "preview":
            result = #"{"state":{"active":\#(active),"nextSeq":1},"changed":true,"effects":[]}"#
        case "commit" where commitEffect:
            result = #"{"state":{"nextSeq":1},"changed":true,"effects":[{"kind":"commitWorkspaceTransaction","editId":"e1","txGroupId":"t1","docGeneration":3,"surfaceId":"main","target":\#(target),"originValues":{},"committedValues":{}}]}"#
        default:
            result = #"{"state":{"nextSeq":1},"changed":true,"effects":[]}"#
        }
        return try JSONDecoder().decode(EditSessionTransitionResult.self, from: Data(result.utf8))
    }
}

@MainActor
private func makeScrub() -> (NativeCssScrub, FakeEditSession, () -> [NativeCssScrub.HostCommand]) {
    let fake = FakeEditSession()
    let scrub = NativeCssScrub(transition: { try fake.transition($0, $1) })
    scrub.sync(docGeneration: 3, surfaceId: "main")
    var commands: [NativeCssScrub.HostCommand] = []
    scrub.attachHost("test") { commands.append($0) }
    return (scrub, fake, { commands })
}

@Suite("NativeCssScrub — reversible numeric CSS scrub")
struct NativeCssScrubTests {
    @Test("Parses numbers and measurements, preserving units; rejects non-numeric values")
    func parsesNumericValuesWithUnits() {
        #expect(NativeCssScrub.numeric("12px")?.0 == 12)
        #expect(NativeCssScrub.numeric("12px")?.1 == "px")
        #expect(NativeCssScrub.numeric("-1.5rem")?.1 == "rem")
        #expect(NativeCssScrub.numeric("0.5")?.1 == "")
        #expect(NativeCssScrub.numeric("var(kt.space4)") == nil)
        #expect(NativeCssScrub.numeric("#ff0000") == nil)
        #expect(NativeCssScrub.numeric("auto") == nil)
        #expect(NativeCssScrub.format(12, unit: "px") == "12px")
        #expect(NativeCssScrub.format(0.30000000000000004, unit: "") == "0.3")
        #expect(NativeCssScrub.expr(4, unit: "em") == .measurement(value: 4, unit: "em"))
        #expect(NativeCssScrub.expr(0.5, unit: "") == .number(0.5))
        #expect(NativeCssScrub.scrubbed(origin: 10, dx: 7.4, unit: "px") == 17)
        #expect(abs(NativeCssScrub.scrubbed(origin: 1, dx: 3, unit: "rem") - 1.3) < 1e-9)
    }

    @Test("Drag frames only hit hosts; release commits exactly one assignment with the original unit")
    @MainActor
    func commitSendsOneAssignment() {
        let (scrub, fake, commands) = makeScrub()
        #expect(scrub.begin(virtId: "n1", property: "padding", raw: "8px"))
        for x in 1...30 { scrub.preview(8 + Double(x)) }
        #expect(fake.events == ["begin"], "no per-frame Rust traffic")
        #expect(commands().count == 30)
        #expect(commands().last == .apply(virtId: "n1", property: "padding", value: "38px"))

        let assignment = scrub.end(commit: true)
        #expect(assignment == NativePcStyleAssignment(property: "padding", value: .measurement(value: 38, unit: "px")))
        #expect(fake.events == ["begin", "preview", "commit"])
        #expect(commands().last == .release(virtId: "n1", property: "padding"))
        #expect(scrub.active == nil)
        #expect(scrub.end(commit: true) == nil, "no second commit")
    }

    @Test("Cancel (Esc / selection / file change) restores originals and never commits")
    @MainActor
    func cancelRestoresWithoutCommit() {
        let (scrub, fake, commands) = makeScrub()
        scrub.begin(virtId: "n1", property: "opacity", raw: "1")
        scrub.preview(0.4)
        scrub.cancel()
        #expect(commands().last == .restore(virtId: "n1", property: "opacity"))
        #expect(fake.events == ["begin", "cancel"])
        // A drag gesture that keeps going after Esc must neither preview nor commit.
        scrub.preview(0.2)
        #expect(scrub.end(commit: true) == nil)
        #expect(commands().count == 2)
        #expect(!fake.events.contains("commit"))
    }

    @Test("Unchanged release and document changes cancel instead of committing")
    @MainActor
    func unchangedOrStaleScrubCancels() {
        let (scrub, fake, commands) = makeScrub()
        scrub.begin(virtId: "n1", property: "gap", raw: "4px")
        #expect(scrub.end(commit: true) == nil)
        #expect(commands().last == .restore(virtId: "n1", property: "gap"))

        scrub.begin(virtId: "n1", property: "gap", raw: "4px")
        scrub.preview(9)
        scrub.sync(docGeneration: 4, surfaceId: "main")
        #expect(scrub.active == nil)
        #expect(commands().last == .restore(virtId: "n1", property: "gap"))
        #expect(!fake.events.contains("commit"))
    }

    @Test("Rust refusing the commit restores and returns nothing; non-numeric values never begin")
    @MainActor
    func refusedCommitAndNonNumeric() {
        let (scrub, fake, commands) = makeScrub()
        fake.commitEffect = false
        scrub.begin(virtId: "n1", property: "width", raw: "100px")
        scrub.preview(120)
        #expect(scrub.end(commit: true) == nil)
        #expect(commands().last == .restore(virtId: "n1", property: "width"))
        #expect(!scrub.begin(virtId: "n1", property: "color", raw: "#fff"))
        #expect(!scrub.begin(virtId: "", property: "width", raw: "1px"))
        scrub.preview(.nan)
        #expect(scrub.active == nil)
    }

    @Test("Detached hosts receive nothing")
    @MainActor
    func detachedHostIsSilent() {
        let (scrub, _, commands) = makeScrub()
        scrub.detachHost("test")
        scrub.begin(virtId: "n1", property: "padding", raw: "1px")
        scrub.preview(5)
        scrub.cancel()
        #expect(commands().isEmpty)
    }

    @Test("Fit content bounds must be finite, positive and bounded")
    func contentBoundsValidation() {
        #expect(NativeCanvasInput.validContentBounds(CGRect(x: 0, y: 0, width: 800, height: 600)) != nil)
        #expect(NativeCanvasInput.validContentBounds(CGRect(x: 0, y: 0, width: 0, height: 600)) == nil)
        #expect(NativeCanvasInput.validContentBounds(CGRect(x: 0, y: 0, width: CGFloat.nan, height: 1)) == nil)
        #expect(NativeCanvasInput.validContentBounds(CGRect(x: 0, y: 0, width: 2_000_000, height: 1)) == nil)
        #expect(NativeCanvasInput.validContentBounds(CGRect(x: CGFloat.infinity, y: 0, width: 1, height: 1)) == nil)
    }
}
