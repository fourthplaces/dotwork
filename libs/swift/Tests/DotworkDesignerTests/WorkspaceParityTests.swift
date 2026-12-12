import DotworkDesigner
import Foundation
import Testing

/// Seam 2 parity: replays the shared Rust workspace fixture against the real Swift FFI and checks
/// the typed Swift wire model is lossless against Rust serde.
@Suite("Workspace shell — Swift FFI parity with dotwork-designer-core workspace.rs")
struct WorkspaceParityTests {
    private static func fixtureURL() -> URL {
        URL(fileURLWithPath: #filePath)
            .deletingLastPathComponent() // DotworkDesignerTests
            .deletingLastPathComponent() // Tests
            .deletingLastPathComponent() // swift
            .deletingLastPathComponent() // libs
            .appendingPathComponent("rust/dotwork-designer-core/tests/fixtures/workspace_session.json")
    }

    private static func jsonString(_ object: Any) throws -> String {
        let data = try JSONSerialization.data(
            withJSONObject: object, options: [.fragmentsAllowed, .sortedKeys]
        )
        return String(decoding: data, as: UTF8.self)
    }

    private static func jsonObject(_ string: String) throws -> Any {
        try JSONSerialization.jsonObject(with: Data(string.utf8), options: [.fragmentsAllowed])
    }

    private static func decode<T: Decodable>(_ type: T.Type, fromObject object: Any) throws -> T {
        try JSONDecoder().decode(type, from: Data(try jsonString(object).utf8))
    }

    private static func encodeObject<T: Encodable>(_ value: T) throws -> Any {
        try JSONSerialization.jsonObject(with: try JSONEncoder().encode(value), options: [.fragmentsAllowed])
    }

    /// Structural JSON equality (NSNumber/NSNull aware; `0` == `0.0`).
    private static func jsonEqual(_ a: Any, _ b: Any) -> Bool {
        (a as AnyObject).isEqual(b as AnyObject)
    }

    @Test("Replays workspace_session.json traces through the FFI with full state & effects equality")
    func replaysSharedFixture() throws {
        let url = Self.fixtureURL()
        guard FileManager.default.fileExists(atPath: url.path) else {
            Issue.record("Missing shared fixture \(url.path) (owned by the Rust workspace task)")
            return
        }
        let root = try #require(
            try JSONSerialization.jsonObject(with: Data(contentsOf: url)) as? [String: Any]
        )
        let traces = try #require(root["traces"] as? [[String: Any]])
        #expect(!traces.isEmpty)

        for trace in traces {
            let name = trace["name"] as? String ?? "<unnamed>"
            // Partial initial state passes through raw so Rust applies its own serde defaults.
            var stateJSON = try Self.jsonString(trace["initial"] ?? [String: Any]())
            var typedState = try JSONDecoder().decode(DesignerWorkspaceState.self, from: Data(stateJSON.utf8))
            let steps = try #require(trace["steps"] as? [[String: Any]], "trace '\(name)' has no steps")

            for (index, step) in steps.enumerated() {
                let label = "\(name)#\(index)"
                let eventObject = try #require(step["event"], "\(label) missing event")
                let eventJSON = try Self.jsonString(eventObject)

                // 1. Raw FFI against fixture expectations (structural JSON + typed).
                let outJSON = try DotworkDesignerCore.transitionWorkspaceJSON(
                    stateJSON: stateJSON, eventJSON: eventJSON
                )
                let outObject = try #require(try Self.jsonObject(outJSON) as? [String: Any])
                let actualStateObject = try #require(outObject["state"])
                let actualEffectsObject = try #require(outObject["effects"])
                let actual = try JSONDecoder().decode(DesignerWorkspaceResult.self, from: Data(outJSON.utf8))

                if let expectedStateObject = step["expectedState"] {
                    let actualStr = try Self.jsonString(actualStateObject)
                    let expectedStr = try Self.jsonString(expectedStateObject)
                    #expect(
                        Self.jsonEqual(actualStateObject, expectedStateObject),
                        "\(label) state JSON mismatch\nactual:   \(actualStr)\nexpected: \(expectedStr)"
                    )
                    let expectedState = try Self.decode(DesignerWorkspaceState.self, fromObject: expectedStateObject)
                    #expect(actual.state == expectedState, "\(label) typed state mismatch")
                } else {
                    Issue.record("\(label) missing expectedState")
                }

                if let expectedEffectsObject = step["expectedEffects"] {
                    let actualStr = try Self.jsonString(actualEffectsObject)
                    let expectedStr = try Self.jsonString(expectedEffectsObject)
                    #expect(
                        Self.jsonEqual(actualEffectsObject, expectedEffectsObject),
                        "\(label) effects JSON mismatch\nactual:   \(actualStr)\nexpected: \(expectedStr)"
                    )
                    let expectedEffects = try Self.decode([DesignerWorkspaceEffect].self, fromObject: expectedEffectsObject)
                    #expect(actual.effects == expectedEffects, "\(label) typed effects mismatch")
                } else {
                    Issue.record("\(label) missing expectedEffects")
                }
                if let changed = step["expectedChanged"] as? Bool {
                    #expect(actual.changed == changed, "\(label) changed mismatch")
                }
                if let keyHandled = step["expectedKeyHandled"] as? Bool {
                    #expect(actual.keyHandled == keyHandled, "\(label) keyHandled mismatch")
                }

                // 2. Typed path: decode → encode event and state, drive the typed API, same result.
                let typedEvent = try Self.decode(DesignerWorkspaceEvent.self, fromObject: eventObject)
                let reencodedEvent = try JSONDecoder().decode(
                    DesignerWorkspaceEvent.self, from: try JSONEncoder().encode(typedEvent)
                )
                #expect(reencodedEvent == typedEvent, "\(label) event roundtrip mismatch")
                let typedResult = try DotworkDesignerCore.transitionWorkspace(current: typedState, event: typedEvent)
                #expect(typedResult == actual, "\(label) typed transition diverged from raw FFI")

                // 3. Typed encodings are wire-identical to Rust's serialization.
                #expect(
                    Self.jsonEqual(try Self.encodeObject(actual.state), actualStateObject),
                    "\(label) Swift state encoding differs from Rust"
                )
                #expect(
                    Self.jsonEqual(try Self.encodeObject(actual.effects), actualEffectsObject),
                    "\(label) Swift effects encoding differs from Rust"
                )

                stateJSON = try Self.jsonString(actualStateObject)
                typedState = actual.state
            }
        }
    }

    @Test("Default init equals Rust WorkspaceState::default() and partial JSON decodes with serde defaults")
    func defaultStateParity() throws {
        let swiftDefault = DesignerWorkspaceState()
        #expect(try JSONDecoder().decode(DesignerWorkspaceState.self, from: Data("{}".utf8)) == swiftDefault)

        // `leftTabSelected(layers)` is a no-op on the default, so Rust echoes its default state.
        let out = try DotworkDesignerCore.transitionWorkspaceJSON(
            stateJSON: "{}", eventJSON: #"{"type":"leftTabSelected","tab":"layers"}"#
        )
        let result = try JSONDecoder().decode(DesignerWorkspaceResult.self, from: Data(out.utf8))
        #expect(result.state == swiftDefault)
        #expect(result.effects.isEmpty)
        #expect(result.changed == false)
        #expect(result.keyHandled == false)
        let rustState = try #require((try Self.jsonObject(out) as? [String: Any])?["state"])
        #expect(Self.jsonEqual(try Self.encodeObject(swiftDefault), rustState))

        let partial = try JSONDecoder().decode(
            DesignerWorkspaceState.self,
            from: Data(#"{"sessionId":"s1","stageZoom":2,"activeSurfaceKind":"swiftui"}"#.utf8)
        )
        #expect(partial.sessionId == "s1")
        #expect(partial.stageZoom == 2)
        #expect(partial.activeSurfaceKind == .paperclipSwiftUI)
        #expect(partial.leftPanelOpen && partial.rightPanelOpen)
        #expect(partial.effectiveTool == .select)
    }

    @Test("Typed wire roundtrip preserves exact casing, explicit nulls, pan/zoom, keyUp and windowBlurred")
    func typedWireRoundtrip() throws {
        let encoded = try #require(try Self.encodeObject(DesignerWorkspaceState()) as? [String: Any])
        #expect(encoded["sessionId"] is NSNull)
        #expect(encoded["toolOverride"] is NSNull)
        #expect(encoded["inspectedNode"] is NSNull)
        #expect((encoded["inflight"] as? [String: Any])?["files"] is NSNull)
        #expect(encoded["activeSurfaceKind"] as? String == "dotwork/brushwork")
        #expect(encoded["leftTab"] as? String == "layers")
        #expect(encoded["activeTool"] as? String == "select")
        #expect((encoded["stagePan"] as? [String: Any])?.keys.sorted() == ["x", "y"])

        let events: [(DesignerWorkspaceEvent, String)] = [
            (.keyUp(event: DesignerKeyEventInput(key: " ", code: "Space")),
             #"{"event":{"altKey":false,"code":"Space","ctrlKey":false,"isTyping":false,"key":" ","metaKey":false,"repeat":false,"shiftKey":false},"type":"keyUp"}"#),
            (.windowBlurred, #"{"type":"windowBlurred"}"#),
            (.stageViewportCommitted(zoom: 1.5, pan: DesignerWorkspacePoint(x: -10, y: 20)),
             #"{"pan":{"x":-10,"y":20},"type":"stageViewportCommitted","zoom":1.5}"#),
            (.stageZoomStepped(direction: .in, anchor: nil),
             #"{"anchor":null,"direction":"in","type":"stageZoomStepped"}"#),
            (.inspectTargetChanged(virtId: nil), #"{"type":"inspectTargetChanged","virtId":null}"#),
            (.serverInvalidated(reason: .pcUpdated, rev: 3),
             #"{"reason":"pc_updated","rev":3,"type":"serverInvalidated"}"#),
            (.serverInvalidated(reason: .other("presence"), rev: nil),
             #"{"reason":"presence","rev":null,"type":"serverInvalidated"}"#),
            (.sessionConnected(sessionId: "s1", rev: 0, activePcPath: nil, target: "swiftui"),
             #"{"activePcPath":null,"rev":0,"sessionId":"s1","target":"swiftui","type":"sessionConnected"}"#),
        ]
        for (event, wire) in events {
            #expect(Self.jsonEqual(try Self.encodeObject(event), try Self.jsonObject(wire)), "encode \(event.type)")
            #expect(try JSONDecoder().decode(DesignerWorkspaceEvent.self, from: Data(wire.utf8)) == event)
        }

        let effects: [DesignerWorkspaceEffect] = [
            .refreshPcFiles(requestId: 1, sessionId: "s1"),
            .refreshPcTree(requestId: 2, sessionId: "s1", entry: nil),
            .refreshHistory(requestId: 3, sessionId: "s1"),
            .inspectPcNode(requestId: 4, sessionId: "s1", path: "a.pc", virtId: "v1"),
            .applyPcTree(requestId: 2),
            .mutatePcStyle(requestId: 5, sessionId: "s1", path: "a.pc", elementId: "e1", property: "color", value: "red"),
            .styleEditReverted(requestId: 5, virtId: "v1", property: "color", message: nil),
            .dispatchServerCommand(sessionId: "s1", command: .undo),
        ]
        let effectsData = try JSONEncoder().encode(effects)
        #expect(try JSONDecoder().decode([DesignerWorkspaceEffect].self, from: effectsData) == effects)
        let tree = try #require((try JSONSerialization.jsonObject(with: effectsData) as? [[String: Any]])?[1])
        #expect(tree["kind"] as? String == "refreshPcTree")
        #expect(tree["entry"] is NSNull)

        // Full state with every optional populated survives encode → Rust → decode unchanged.
        var state = DesignerWorkspaceState(
            sessionId: "s1", serverRev: 7, activePcPath: "a.pc", activeSurfaceKind: .paperclipHTML,
            pcFiles: [DesignerWorkspacePcFile(path: "a.pc", label: "A", target: "html")],
            surfaceRevision: 3, stageZoom: 1.25, stagePan: DesignerWorkspacePoint(x: 12.5, y: -4),
            stageViewport: DesignerWorkspaceSize(width: 800, height: 600), leftTab: .files,
            leftPanelOpen: false, activeTool: .box, toolOverride: .hand,
            activeHolds: [DesignerWorkspaceConstants.cmdToolHandTemporary], inspectTarget: "v1",
            inspectedNode: DesignerWorkspaceInspectedNode(
                virtId: "v1", sourceId: "e1", name: "Box", activeStyles: ["color": "red"],
                authoredStyles: ["color": "red"]
            ),
            pendingStyleEdits: [
                DesignerWorkspacePendingStyleEdit(requestId: 9, virtId: "v1", property: "color", value: "red", previousActive: "blue")
            ],
            canUndo: true, nextRequestId: 9,
            inflight: DesignerWorkspaceInflight(tree: 8)
        )
        let echoed = try DotworkDesignerCore.transitionWorkspace(current: state, event: .leftTabSelected(tab: .files))
        #expect(echoed.state == state)
        #expect(echoed.changed == false)
        #expect(try JSONDecoder().decode(DesignerWorkspaceState.self, from: try JSONEncoder().encode(state)) == state)

        // Bridge to/from the host Inspector model is lossless.
        let node = try #require(state.inspectedNode)
        #expect(DesignerWorkspaceInspectedNode(node.snapshot) == node)

        // windowBlurred clears the spring-loaded hand override and holds.
        state.inspectedNode = nil
        let blurred = try DotworkDesignerCore.transitionWorkspace(current: state, event: .windowBlurred)
        #expect(blurred.state.toolOverride == nil)
        #expect(blurred.state.activeHolds.isEmpty)
        #expect(blurred.state.effectiveTool == .box)
    }
}
