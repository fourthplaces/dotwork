import Foundation
import Testing
@testable import DotworkDesigner

@Suite("Wave 4/5 — Native project & exploration service decoding")
struct NativeProjectTests {
    private func data(_ s: String) -> Data { Data(s.utf8) }

    @Test("GET /api/dotwork/projects decodes projects and open sessions")
    func decodesProjects() throws {
        let resp = try NativeProjectDecoding.projects(data("""
        {"ok":true,
         "projects":[{"id":"/w/a.dotproj","path":"/w/a.dotproj","title":"a","kind":"dotproj"},
                     {"id":"/w/b.pc","path":"/w/b.pc","title":"b","kind":"pc"}],
         "sessions":[{"id":"s1","title":"a","sourcePath":"/w/a.dotproj","rev":7},
                     {"id":"s2","title":null,"sourcePath":null,"rev":0}]}
        """))
        #expect(resp.projects.map(\.kind) == ["dotproj", "pc"])
        #expect(resp.sessions.first?.sourcePath == "/w/a.dotproj")
        #expect(resp.sessions.first?.rev == 7)
        #expect(resp.sessions.last?.title == nil)
    }

    @Test("Projects tolerates missing sessions; ok:false surfaces server error")
    func projectsEdgeCases() throws {
        let resp = try NativeProjectDecoding.projects(data(#"{"ok":true,"projects":[]}"#))
        #expect(resp.projects.isEmpty && resp.sessions.isEmpty)
        #expect(throws: NativeProjectServiceError.rejected("nope")) {
            try NativeProjectDecoding.projects(self.data(#"{"ok":false,"error":"nope"}"#))
        }
    }

    @Test("pc/interface decodes tokens with mixed values and skips malformed components")
    func decodesInterface() throws {
        let iface = try NativeProjectDecoding.interface(data("""
        {"ok":true,"sessionId":"s","interface":{
          "entry":"main.pc","target":"html",
          "tokens":[{"name":"accent","refPath":"theme.accent","inferredType":"color","typeName":"color","category":"color","value":"#ff0066"},
                    {"name":"gap","typeName":"number","category":"space","value":8},
                    {"name":"shadow","typeName":"object","value":{"x":1}}],
          "components":[{"file":"main.pc","id":"c1","name":"Card","isPublic":true,"target":"html","rootTag":"div"},
                        {"name":"Broken"}]}}
        """))
        #expect(iface.entry == "main.pc")
        #expect(iface.tokens.map(\.valueText) == ["#ff0066", "8", #"{"x":1}"#])
        #expect(iface.tokens.first?.id == "theme.accent")
        #expect(iface.components.map(\.name) == ["Card"])
    }

    @Test("sources decode as assets; unknown role shapes are tolerated")
    func decodesAssets() throws {
        let assets = try NativeProjectDecoding.assets(data("""
        {"ok":true,"sources":[
          {"id":"a","filename":"sketch.png","mediaType":"image/png","sha256":"x","bytesLen":2048,"role":"reference","width":10,"height":20},
          {"id":"b","filename":"clip.mov","mediaType":"video/quicktime","sha256":"y","bytesLen":1,"role":{"custom":"z"}},
          {"bogus":true}]}
        """))
        #expect(assets.map(\.id) == ["a", "b"])
        #expect(assets[0].role == "reference" && assets[0].width == 10)
        #expect(assets[1].role == nil)
    }

    @Test("export-dotwork decodes base64 payload and filename")
    func decodesExport() throws {
        let payload = Data("PK\u{03}\u{04}bundle".utf8)
        let exp = try NativeProjectDecoding.export(data("""
        {"ok":true,"filename":"demo.dotwork","skinHash":"abc","bytes":\(payload.count),"dotworkBase64":"\(payload.base64EncodedString())"}
        """))
        #expect(exp.filename == "demo.dotwork")
        #expect(exp.bytes == payload)
        #expect(exp.skinHash == "abc")
        #expect(throws: NativeProjectServiceError.self) {
            try NativeProjectDecoding.export(self.data(#"{"ok":true,"filename":"x"}"#))
        }
    }

    @Test("pc source and canvas creation responses decode")
    func decodesPcResponses() throws {
        #expect(try NativeProjectDecoding.pcSource(data(#"{"ok":true,"path":"a.pc","content":"component A {}"}"#)) == "component A {}")
        let created = try NativeProjectDecoding.createdPc(data(#"{"ok":true,"path":"canvas-2.pc","diagnostics":[{},{}]}"#))
        #expect(created == NativeCreatedPcFile(path: "canvas-2.pc", diagnosticsCount: 2))
    }

    @Test("exploration snapshot keeps only newer same-exploration envelopes, sorted, and drops oversized ones")
    func decodesExplorationSnapshot() throws {
        let big = String(repeating: "x", count: 600)
        let snap = try NativeProjectDecoding.explorationSnapshot(data("""
        {"protocolVersion":1,"explorationId":"e1","workspaceId":"w","ownerPrincipalId":"p",
         "activeGeneration":2,"latestSequence":9,"runs":[],"candidates":{},"favorites":[],"promotions":[],
         "events":[
           {"explorationId":"e1","runId":"r","generation":2,"sequence":7,"attempt":1,"event":{"type":"progress"}},
           {"explorationId":"e1","runId":"r","generation":2,"sequence":5,"attempt":1,"event":{"type":"progress"}},
           {"explorationId":"e1","runId":"r","generation":2,"sequence":3,"attempt":1,"event":{"type":"old"}},
           {"explorationId":"other","runId":"r","generation":2,"sequence":8,"attempt":1,"event":{}},
           {"explorationId":"e1","runId":"r","generation":2,"sequence":9,"attempt":1,"event":{"blob":"\(big)"}}
         ]}
        """), afterSequence: 4, maxEnvelopeBytes: 400)
        #expect(snap.explorationId == "e1")
        #expect(snap.activeGeneration == 2)
        #expect(snap.latestSequence == 9)
        #expect(snap.envelopes.map(\.sequence) == [5, 7])
        #expect(snap.droppedOversized == 1)

        // Envelope JSON is forwarded verbatim inside a valid Rust event object.
        let wrapped = NativeProjectDecoding.envelopeReceivedEventJSON(snap.envelopes[0].json)
        let obj = try #require(try JSONSerialization.jsonObject(with: data(wrapped)) as? [String: Any])
        #expect(obj["type"] as? String == "exploration/envelopeReceived")
        #expect((obj["envelope"] as? [String: Any])?["sequence"] as? Int == 5)
    }

    @Test("exploration snapshot errors surface; settled detection and bounded backoff")
    func snapshotErrorsAndPolicy() throws {
        #expect(throws: NativeProjectServiceError.rejected("Forbidden: not owner")) {
            try NativeProjectDecoding.explorationSnapshot(self.data(#"{"error":"Forbidden: not owner"}"#), afterSequence: 0)
        }
        #expect(throws: NativeProjectServiceError.self) {
            try NativeProjectDecoding.explorationSnapshot(self.data(#"{"events":[]}"#), afterSequence: 0)
        }
        func slot(_ s: String) -> ExplorationSlotRecord {
            ExplorationSlotRecord(slot: 0, attempt: 1, status: s, candidateId: nil, latestRevision: nil, errorCode: nil, errorMessage: nil)
        }
        #expect(!NativeProjectDecoding.isRunSettled([]))
        #expect(!NativeProjectDecoding.isRunSettled([slot("ready"), slot("running")]))
        #expect(NativeProjectDecoding.isRunSettled([slot("ready"), slot("failed"), slot("cancelled")]))

        let sched = NativePollSchedule()
        #expect(sched.delay(attempt: 0, idleStreak: 0) == sched.initialDelay)
        #expect(sched.delay(attempt: 50, idleStreak: 50) == sched.maxDelay)
        #expect(sched.maxAttempts > 0 && sched.maxIdleAttempts <= sched.maxAttempts)
    }

    @Test("describe response reduces through Rust exploration core and candidate ordering is slot-stable")
    @MainActor
    func describeReducesThroughRust() throws {
        let describe = try JSONDecoder().decode(ExplorationDescribeResponse.self, from: data("""
        {"protocolVersion":1,"workspaceId":"w","rev":3,"activeTarget":"",
         "taste":{"version":0,"summary":"","keep":[],"avoid":[],"anchors":[]},
         "engines":[{"targetId":"custom/test-engine","executorVersion":"v1","label":"Test",
           "acceptedInputs":["text"],"outputProfiles":[],
           "count":{"default":2,"min":1,"max":4},
           "steering":{"supportsDrift":true,"supportsReferencePull":false,"supportsSelectionScope":false,"supportsMultiParentBlend":false},
           "controls":[],"availability":"available"}]}
        """))
        let eventJSON = try NativeProjectDecoding.describedEventJSON(describe)
        var state = try DotworkDesignerCore.transitionExploration(state: ExplorationUiState(), eventJSON: eventJSON)
        #expect(state.offers.map(\.targetId) == ["custom/test-engine"])

        let targetId = try #require(state.offers.first?.targetId)
        state = try DotworkDesignerCore.transitionExploration(
            state: state, eventJSON: NativeExplorationEvents.targetSelected(targetId))
        #expect(state.selectedTargetId == targetId)

        state = try DotworkDesignerCore.transitionExploration(
            state: state, eventJSON: NativeExplorationEvents.steering(count: 3))
        #expect(state.count == 3)

        // Pure ordering helper used by the grid.
        func cand(_ id: String) -> ExplorationCandidate {
            ExplorationCandidate(id: id, revision: 1, targetId: targetId, label: id, readiness: "ready",
                                 artifacts: [], checkpoints: [], controls: nil, continuation: "",
                                 draftTakeRef: nil, parentCandidateId: nil, parentRevision: nil, lockedCheckpoint: nil)
        }
        var ordered = ExplorationUiState()
        ordered.candidates = [
            "z": ExplorationCandidateTrack(candidateId: "z", revisions: [cand("z")], displayedRevision: 1, latestRevision: 1),
            "a": ExplorationCandidateTrack(candidateId: "a", revisions: [cand("a")], displayedRevision: 1, latestRevision: 2),
        ]
        ordered.slots = [ExplorationSlotRecord(slot: 0, attempt: 1, status: "ready", candidateId: "z",
                                               latestRevision: 1, errorCode: nil, errorMessage: nil)]
        #expect(NativeExplorationPanel.orderedTracks(ordered).map(\.candidateId) == ["z", "a"])
        #expect(ordered.candidates["a"]?.hasPendingUpgrade == true)
    }
}
