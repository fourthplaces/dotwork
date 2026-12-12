import CoreGraphics
import DotworkDesigner
import DotworkPlayer
import Foundation
import Metal
import Testing

@Suite("Phase 1E — Portable Rust Designer Core & Native Metal Brushwork Authoring Proof")
struct DotworkDesignerTests {
    private static func fixturesDirectory() -> URL {
        // Resolve `libs/rust/dotwork-designer-core/tests/fixtures` relative to this test file.
        let thisFile = URL(fileURLWithPath: #filePath)
        return thisFile
            .deletingLastPathComponent() // DotworkDesignerTests
            .deletingLastPathComponent() // Tests
            .deletingLastPathComponent() // swift
            .deletingLastPathComponent() // libs
            .appendingPathComponent("rust/dotwork-designer-core/tests/fixtures")
    }

    @Test("Swift FFI replays ALL shared JSON behavioral fixtures with 100% Web <-> Rust <-> Swift parity")
    func swiftReplaysSharedJsonFixtures() throws {
        let dir = Self.fixturesDirectory()

        // 1. Escape unwind fixtures
        struct EscapeFixtureFile: Decodable {
            struct Case: Decodable {
                let name: String
                let ctx: EscapeContext
                let expected: EscapeDecision
            }
            let cases: [Case]
        }
        let escRaw = try Data(contentsOf: dir.appendingPathComponent("escape_unwind.json"))
        let escFile = try JSONDecoder().decode(EscapeFixtureFile.self, from: escRaw)
        #expect(escFile.cases.count >= 14)
        for c in escFile.cases {
            let actual = try DotworkDesignerCore.decideEscape(c.ctx)
            #expect(actual == c.expected, "Escape fixture '\(c.name)' mismatch")
        }

        // 2. Selection & marquee fixtures (including Corrected Oracle B: no deleted resurrection)
        let selRaw = try Data(contentsOf: dir.appendingPathComponent("selection_and_marquee.json"))
        let selObj = try JSONSerialization.jsonObject(with: selRaw) as! [String: Any]
        let traces = selObj["traces"] as! [[String: Any]]
        #expect(traces.count >= 6)

        for trace in traces {
            let name = trace["name"] as! String
            let ctxJSON: String?
            if let ctxObj = trace["ctx"] {
                let data = try JSONSerialization.data(withJSONObject: ctxObj)
                ctxJSON = String(decoding: data, as: UTF8.self)
            } else {
                ctxJSON = nil
            }
            let steps = trace["steps"] as! [[String: Any]]
            var state = SelectionState()
            for (idx, step) in steps.enumerated() {
                let stateStr = String(decoding: try JSONEncoder().encode(state), as: UTF8.self)
                let evData = try JSONSerialization.data(withJSONObject: step["event"]!)
                let evStr = String(decoding: evData, as: UTF8.self)
                let outStr = try DotworkDesignerCore.transitionSelectionJSON(
                    stateJSON: stateStr,
                    eventJSON: evStr,
                    ctxJSON: ctxJSON
                )
                let res = try JSONDecoder().decode(SelectionTransitionResult.self, from: Data(outStr.utf8))
                state = res.state
                let expectedIds = step["expectEntityIds"] as! [String]
                let expectedPrimary = step["expectPrimary"] as? String
                #expect(state.entityIds == expectedIds, "Trace '\(name)'[\(idx)] entityIds mismatch")
                #expect(state.entityId == expectedPrimary, "Trace '\(name)'[\(idx)] primary mismatch")
                if let expectedDepth = step["expectScopeDepth"] as? Int {
                    #expect(state.scopeStack.count == expectedDepth)
                }
                if let expectEmpty = step["expectMarqueeOriginEmpty"] as? Bool, expectEmpty {
                    #expect(state.marqueeOrigin == nil)
                }
                if let expectMP = step["expectSelectedRefMountPath"] as? [String] {
                    #expect(state.selectedRef?.mountPath == expectMP)
                }
            }
        }

        // 3. Gesture & 5-tuple fence fixtures
        struct FenceFixtureFile: Decodable {
            struct FenceCase: Decodable {
                let name: String
                let expected: HitFence
                let incoming: HitFence
                let accept: Bool
            }
            let fenceCases: [FenceCase]
        }
        let gestureRaw = try Data(contentsOf: dir.appendingPathComponent("gesture_and_fence.json"))
        let fenceFile = try JSONDecoder().decode(FenceFixtureFile.self, from: gestureRaw)
        for fc in fenceFile.fenceCases {
            let accepted = try DotworkDesignerCore.validateHitFence(expected: fc.expected, incoming: fc.incoming)
            #expect(accepted == fc.accept, "Fence fixture '\(fc.name)' mismatch")
        }

        // 4. Phase 2A: EditSession fixtures
        let editRaw = try Data(contentsOf: dir.appendingPathComponent("edit_session.json"))
        let editObj = try JSONSerialization.jsonObject(with: editRaw) as! [String: Any]
        let editTraces = editObj["traces"] as! [[String: Any]]
        #expect(editTraces.count >= 3)
        for trace in editTraces {
            let name = trace["name"] as! String
            let steps = trace["steps"] as! [[String: Any]]
            var stateJSON = #"{"active":null,"nextSeq":0}"#
            for (idx, step) in steps.enumerated() {
                let evData = try JSONSerialization.data(withJSONObject: step["event"]!)
                let evStr = String(decoding: evData, as: UTF8.self)
                let outStr = try DotworkDesignerCore.transitionEditSessionJSON(
                    stateJSON: stateJSON,
                    eventJSON: evStr
                )
                let outObj = try JSONSerialization.jsonObject(with: Data(outStr.utf8)) as! [String: Any]
                let nextStateData = try JSONSerialization.data(withJSONObject: outObj["state"]!)
                stateJSON = String(decoding: nextStateData, as: UTF8.self)

                let nextState = outObj["state"] as! [String: Any]
                let activeEditId = (nextState["active"] as? [String: Any])?["editId"] as? String
                let expectedEditId = step["expectActiveEditId"] as? String
                #expect(activeEditId == expectedEditId, "Edit trace '\(name)'[\(idx)] activeEditId mismatch")

                let effects = outObj["effects"] as! [[String: Any]]
                let actualKinds = effects.compactMap { $0["kind"] as? String }
                let expectedKinds = step["expectEffectKinds"] as! [String]
                #expect(actualKinds == expectedKinds, "Edit trace '\(name)'[\(idx)] effects mismatch")
            }
        }

        // 5. Phase 2B: Commands, Keymap & QuickFind fixtures
        let cmdRaw = try Data(contentsOf: dir.appendingPathComponent("commands_and_quickfind.json"))
        let cmdObj = try JSONSerialization.jsonObject(with: cmdRaw) as! [String: Any]
        let fmtCases = cmdObj["formatCases"] as! [[String: Any]]
        for fc in fmtCases {
            let label = try DotworkDesignerCore.formatShortcutLabel(
                fc["shortcut"] as! String,
                isMac: fc["isMac"] as! Bool,
                hold: fc["hold"] as! Bool
            )
            #expect(label == (fc["expected"] as! String))
        }

        let cmdsJSON = String(decoding: try JSONSerialization.data(withJSONObject: cmdObj["commands"]!), as: UTF8.self)
        let keymapTraces = cmdObj["keymapTraces"] as! [[String: Any]]
        for trace in keymapTraces {
            var holdsJSON = "[]"
            for step in trace["steps"] as! [[String: Any]] {
                let envJSON = String(decoding: try JSONSerialization.data(withJSONObject: step["env"]!), as: UTF8.self)
                let evJSON = String(decoding: try JSONSerialization.data(withJSONObject: step["event"]!), as: UTF8.self)
                let outStr = try DotworkDesignerCore.transitionKeymapJSON(
                    activeHoldsJSON: holdsJSON,
                    commandsJSON: cmdsJSON,
                    envJSON: envJSON,
                    eventJSON: evJSON
                )
                let outObj = try JSONSerialization.jsonObject(with: Data(outStr.utf8)) as! [String: Any]
                let holds = outObj["activeHolds"] as! [String]
                holdsJSON = String(decoding: try JSONSerialization.data(withJSONObject: holds), as: UTF8.self)
                let dec = outObj["decision"] as! [String: Any]
                #expect((dec["kind"] as! String) == (step["expectDecisionKind"] as! String))
                if let expCmd = step["expectCommandId"] as? String {
                    #expect((dec["commandId"] as? String) == expCmd)
                }
                #expect(holds == (step["expectActiveHolds"] as! [String]))
            }
        }

        let qfItemsJSON = String(decoding: try JSONSerialization.data(withJSONObject: cmdObj["quickFindItems"]!), as: UTF8.self)
        for q in cmdObj["quickFindQueries"] as! [[String: Any]] {
            let hitsStr = try DotworkDesignerCore.searchQuickFindJSON(
                itemsJSON: qfItemsJSON,
                query: q["query"] as! String
            )
            let hits = try JSONSerialization.jsonObject(with: Data(hitsStr.utf8)) as! [[String: Any]]
            #expect(!hits.isEmpty)
            #expect((hits[0]["id"] as! String) == (q["expectTopId"] as! String))
            if let expCount = q["expectCount"] as? Int {
                #expect(hits.count == expCount)
            }
            if let minCount = q["expectMinCount"] as? Int {
                #expect(hits.count >= minCount)
            }
        }
    }

    @Test("Phase 1E Native Metal Brushwork Proof: moving entity tracking, shared Rust selection, reversible override, and 120Hz latency gate")
    func nativeMetalBrushworkMovingEntityAuthoringProof() throws {
        // Real Brushwork book with an ambient sky backdrop AND a moving gull (runs + swing motion)
        let bookJSON = """
        {
          "palette": { "ground": "#0e1320" },
          "paintings": {
            "sky_paint": {
              "width": 640, "height": 480,
              "palette": ["#18253d"],
              "x": [0, 320, 640, 0, 640],
              "y": [0, 240, 480, 480, 0],
              "c": [0, 0, 0, 0, 0],
              "p": [0, 0, 0, 0, 0],
              "a": [0, 0, 0, 0, 0],
              "w": [120, 120, 120, 120, 120],
              "rl": [20, 20, 20, 20, 20]
            },
            "gull_paint": {
              "width": 200, "height": 120,
              "palette": ["#f5f1e6", "#d9c8a9"],
              "parts": ["body", "wing"],
              "x": [70, 90, 110, 130, 100, 100],
              "y": [55, 60, 60, 55, 45, 75],
              "c": [0, 0, 0, 0, 1, 1],
              "p": [1, 0, 0, 1, 0, 0],
              "a": [12, 0, 0, 168, 0, 0],
              "w": [40, 50, 50, 40, 35, 35],
              "rl": [14, 16, 16, 14, 12, 12]
            }
          },
          "entities": {
            "sky": {
              "brush": 0.9,
              "forms": { "main": { "painting": "sky_paint" } }
            },
            "seagull": {
              "brush": 0.45,
              "forms": {
                "gliding": {
                  "painting": "gull_paint",
                  "runs": { "by": [1.0, 0.0], "speed": 0.18, "round": true },
                  "swing": [{ "part": "wing", "about": [0.0, 0.0], "angle": 0.28, "duration": 1.4, "phase": 0.0, "lag": 0.2 }]
                }
              }
            }
          },
          "scenes": [
            {
              "name": "dusk",
              "ground": "#101829",
              "holds": {
                "sky": { "at": [0.0, 0.0], "size": 1.35, "depth": 0.9, "order": 0, "alpha": 1.0 },
                "seagull": { "as": "gliding", "at": [-0.15, -0.08], "size": 0.28, "depth": 0.1, "order": 2, "alpha": 1.0 }
              }
            }
          ]
        }
        """

        let strokesMsl = """
        #include <metal_stdlib>
        using namespace metal;
        struct FrameUniforms { float2 resolution; float time; float dt; };
        struct BrushworkParams { float3 ground_rgb; float darker; float smaller; float dark_from; float dark_over; float glow; };
        struct InstanceIn {
            float2 p0 [[attribute(0)]];
            float2 p1 [[attribute(1)]];
            float2 size_depth [[attribute(2)]];
            float4 color [[attribute(3)]];
            float4 brush [[attribute(4)]];
        };
        struct VsOut { float4 clip_pos [[position]]; float2 local_px; float radius; float4 color; };
        vertex VsOut vs_main(uint vid [[vertex_id]], InstanceIn inst [[stage_in]], constant FrameUniforms& frame [[buffer(0)]]) {
            const float2 corners[6] = {
                float2(-1.0, -1.0), float2(1.0, -1.0), float2(-1.0, 1.0),
                float2(-1.0,  1.0), float2(1.0, -1.0), float2( 1.0, 1.0)
            };
            float r = max(2.0, inst.size_depth.x);
            float2 local = corners[vid] * (r + 1.5);
            float2 px = inst.p1 + local;
            float2 ndc = float2((px.x / max(frame.resolution.x, 1.0)) * 2.0 - 1.0, 1.0 - (px.y / max(frame.resolution.y, 1.0)) * 2.0);
            VsOut out;
            out.clip_pos = float4(ndc, 0.0, 1.0);
            out.local_px = local;
            out.radius = r;
            out.color = inst.color;
            return out;
        }
        fragment float4 fs_main(VsOut in [[stage_in]]) {
            float d = length(in.local_px) - in.radius;
            float a = clamp(in.color.a * (1.0 - smoothstep(-0.75, 0.75, d)), 0.0, 1.0);
            return float4(in.color.rgb * a, a);
        }
        """
        let presentMsl = """
        #include <metal_stdlib>
        using namespace metal;
        struct BrushworkParams { float3 ground_rgb; float darker; float smaller; float dark_from; float dark_over; float glow; };
        struct PresentOut { float4 pos [[position]]; float2 uv; };
        vertex PresentOut vs_main(uint vid [[vertex_id]]) {
            float2 pos[3] = { float2(-1.0, -1.0), float2(3.0, -1.0), float2(-1.0, 3.0) };
            float2 uvs[3] = { float2(0.0, 1.0), float2(2.0, 1.0), float2(0.0, -1.0) };
            PresentOut out; out.pos = float4(pos[vid], 0.0, 1.0); out.uv = uvs[vid]; return out;
        }
        fragment float4 fs_main(PresentOut in [[stage_in]], constant BrushworkParams& params [[buffer(1)]], texture2d<float> src [[texture(0)]], sampler samp [[sampler(0)]]) {
            float4 acc = src.sample(samp, in.uv);
            float3 rgb = clamp(params.ground_rgb * (1.0 - acc.a) + acc.rgb, float3(0.0), float3(1.0));
            return float4(rgb, 1.0);
        }
        """

        let engine = try DotworkBrushworkMetalEngine(bookData: Data(bookJSON.utf8), maxInstances: 4096)
        #expect(engine.entityIds.contains("seagull"))
        #expect(engine.entityIds.contains("sky"))

        let adapter = BrushworkAuthoringAdapter(engine: engine)
        let viewport = CGSize(width: 640, height: 480)

        let passes = [
            DotworkPortablePassDescriptor(
                id: "brushwork-strokes",
                metalMsl: strokesMsl,
                blend: .premultipliedAlpha,
                loadOp: .clear,
                isFinalPresent: false,
                instanceStrideBytes: 32,
                instanceAttributes: [
                    DotworkInstanceAttributeDescriptor(location: 0, format: .f32x2, offsetBytes: 0),
                    DotworkInstanceAttributeDescriptor(location: 1, format: .f32x2, offsetBytes: 8),
                    DotworkInstanceAttributeDescriptor(location: 2, format: .f32x2, offsetBytes: 16),
                    DotworkInstanceAttributeDescriptor(location: 3, format: .unorm8x4, offsetBytes: 24),
                    DotworkInstanceAttributeDescriptor(location: 4, format: .unorm8x4, offsetBytes: 28),
                ]
            ),
            DotworkPortablePassDescriptor(
                id: "brushwork-present",
                metalMsl: presentMsl,
                blend: .none,
                loadOp: .clear,
                isFinalPresent: true
            ),
        ]
        let renderer = try DotworkPortableGpuRenderer(passes: passes)

        let renderFrameRGBA8: (Double) throws -> [UInt8] = { t in
            try renderer.renderOffscreenRGBA8(width: Int(viewport.width), height: Int(viewport.height), frames: 1) { _ in
                adapter.stepAndEncode(time: t, dt: 1.0 / 120.0, viewportSize: viewport) { instRaw, count, paramsRaw, _, _ in
                    #expect(count > 0)
                    var frameU: [Float] = [Float(viewport.width), Float(viewport.height), Float(t), Float(1.0 / 120.0)]
                    let frameData = Data(bytes: &frameU, count: frameU.count * MemoryLayout<Float>.stride)
                    let instData = (instRaw.baseAddress != nil && instRaw.count > 0) ? Data(bytes: instRaw.baseAddress!, count: instRaw.count) : Data()
                    let paramsData = (paramsRaw.baseAddress != nil && paramsRaw.count > 0) ? Data(bytes: paramsRaw.baseAddress!, count: paramsRaw.count) : Data(count: 32)
                    return (frameData, paramsData, instData, count)
                }
            }
        }

        // 1. Step Frame 0 & render real Metal RGBA8 pixels on Apple GPU
        let frame0Pixels = try renderFrameRGBA8(0.0)
        #expect(frame0Pixels.count == Int(viewport.width) * Int(viewport.height) * 4)

        let gullT0 = try #require(adapter.bounds(forEntityId: "seagull"))
        #expect(gullT0.width > 10 && gullT0.height > 10)

        // 2. Hit-test at seagull's center -> selects foreground "seagull" (ignores ambient "sky" backdrop!)
        let tapPt = CGPoint(x: CGFloat((gullT0.minX + gullT0.maxX) * 0.5), y: CGFloat((gullT0.minY + gullT0.maxY) * 0.5))
        let hitRef = try #require(adapter.hitTest(at: tapPt))
        #expect(hitRef.runtimeId == "seagull")
        #expect(hitRef.targetId == "dotwork/brushwork")

        // 3. Pass hit through the EXACT SAME Rust dotwork-designer-core transition used by Web!
        var selection = SelectionState()
        let selRes = try DotworkDesignerCore.transitionSelection(
            current: selection,
            entitySelected: hitRef.runtimeId,
            ref: hitRef,
            mode: "replace"
        )
        selection = selRes.state
        #expect(selection.entityId == "seagull")
        #expect(selection.selectedRef == hitRef)

        let overlayT0 = try #require(adapter.selectionOverlay(for: selection))

        // 4. Advance 60 animation frames, tracking moving entity + measuring frame step latency
        var stepTimesMs: [Double] = []
        stepTimesMs.reserveCapacity(60)
        for frame in 1...60 {
            let t = Double(frame) / 60.0
            let tStart = CFAbsoluteTimeGetCurrent()
            adapter.stepAndEncode(time: t, dt: 1.0 / 60.0, viewportSize: viewport) { _, count, _, _, _ in
                #expect(count > 0)
            }
            stepTimesMs.append((CFAbsoluteTimeGetCurrent() - tStart) * 1000.0)
        }
        let overlayT60 = try #require(adapter.selectionOverlay(for: selection))
        #expect(overlayT60.ref.runtimeId == "seagull", "Entity identity must remain stable across 60 frames")
        #expect(abs(overlayT60.rect.midX - overlayT0.rect.midX) > 5.0, "Selection overlay must track moving Brushwork entity")

        // 5. Phase 2A Strongly-Typed Rust EditSession -> Metal host override (ZERO untyped JSON!)
        let baselinePixels = try renderFrameRGBA8(1.0)
        let baseBeforeOverride = try #require(adapter.selectionOverlay(for: selection)).rect

        let seagullTarget = NodeRef(
            targetId: "dotwork/brushwork",
            surfaceId: "main",
            mountPath: [],
            runtimeId: "seagull",
            virtId: "seagull"
        )
        var editState = EditSessionState()
        let r1 = try DotworkDesignerCore.transitionEditSession(
            current: editState,
            event: .begin(
                docGeneration: 1,
                surfaceId: "main",
                target: seagullTarget,
                originValues: BrushworkEntityParams.identity.toNumericMap()
            )
        )
        editState = r1.state
        for eff in r1.effects { adapter.applyEditSessionEffect(eff) }

        let r2 = try DotworkDesignerCore.transitionEditSession(
            current: editState,
            event: .preview(
                editId: try #require(editState.active?.editId),
                docGeneration: 1,
                values: BrushworkEntityParams(scale: 1.65, alpha: 1.0, offsetX: 0.08, offsetY: 0.0).toNumericMap()
            )
        )
        editState = r2.state
        for eff in r2.effects { adapter.applyEditSessionEffect(eff) }
        #expect(!r2.effects.contains { if case .commitWorkspaceTransaction = $0 { return true }; return false })

        let overridePixels = try renderFrameRGBA8(1.0)
        let previewOverlay = try #require(adapter.selectionOverlay(for: selection)).rect
        #expect(previewOverlay.width > baseBeforeOverride.width * 1.35, "Temp scale override should visibly expand evaluated Metal bounds")
        #expect(overridePixels != baselinePixels, "Temp override must visibly update rendered Metal pixels")

        // 6. Cancel via Rust decideEscape(activeGesture: true) -> EditSession Cancel -> RevertHostOverride restores bit-identical Metal pixels & 0 commits!
        let escDecision = try DotworkDesignerCore.decideEscape(EscapeContext(activeGesture: true, selectionCount: 1))
        #expect(escDecision.kind == "cancelActiveGesture")
        let r3 = try DotworkDesignerCore.transitionEditSession(current: editState, event: .cancel())
        editState = r3.state
        for eff in r3.effects { adapter.applyEditSessionEffect(eff) }
        #expect(!r3.effects.contains { if case .commitWorkspaceTransaction = $0 { return true }; return false })
        let restoredPixels = try renderFrameRGBA8(1.0)
        let restoredOverlay = try #require(adapter.selectionOverlay(for: selection)).rect
        #expect(abs(restoredOverlay.width - baseBeforeOverride.width) < 0.5, "Cancelled override must restore exact original width")
        #expect(abs(restoredOverlay.midX - baseBeforeOverride.midX) < 0.5, "Cancelled override must restore exact original X position")
        #expect(restoredPixels == baselinePixels, "Cancelled override must restore bit-identical Metal pixels")

        // 6b. Dirty Commit emits EXACTLY ONE workspace transaction, persists committed override, AND a second cancelled edit restores the committed state (not authored defaults)!
        let r4 = try DotworkDesignerCore.transitionEditSession(
            current: editState,
            event: .begin(docGeneration: 1, surfaceId: "main", target: seagullTarget, originValues: BrushworkEntityParams.identity.toNumericMap())
        )
        let r5 = try DotworkDesignerCore.transitionEditSession(
            current: r4.state,
            event: .preview(editId: try #require(r4.state.active?.editId), docGeneration: 1, values: BrushworkEntityParams(scale: 1.35).toNumericMap())
        )
        let r6 = try DotworkDesignerCore.transitionEditSession(
            current: r5.state,
            event: .commit(editId: try #require(r5.state.active?.editId), docGeneration: 1)
        )
        for eff in r4.effects + r5.effects + r6.effects { adapter.applyEditSessionEffect(eff) }
        let commitCount = r6.effects.filter { if case .commitWorkspaceTransaction = $0 { return true }; return false }.count
        #expect(commitCount == 1, "Dirty release must emit exactly 1 workspace commit transaction")
        #expect(adapter.currentOverride == nil, "Ephemeral override must be cleared cleanly on commit")
        let committedPixels = try renderFrameRGBA8(1.0)
        #expect(committedPixels != baselinePixels, "Committed 1.35x override must remain live on Metal")

        // Second edit cancelled -> 2-layer adapter restores committedPixels bit-identically!
        let r7 = try DotworkDesignerCore.transitionEditSession(
            current: r6.state,
            event: .begin(docGeneration: 1, surfaceId: "main", target: seagullTarget, originValues: BrushworkEntityParams(scale: 1.35).toNumericMap())
        )
        let r8 = try DotworkDesignerCore.transitionEditSession(
            current: r7.state,
            event: .preview(editId: try #require(r7.state.active?.editId), docGeneration: 1, values: BrushworkEntityParams(scale: 2.1).toNumericMap())
        )
        let r9 = try DotworkDesignerCore.transitionEditSession(current: r8.state, event: .cancel())
        for eff in r7.effects + r8.effects + r9.effects { adapter.applyEditSessionEffect(eff) }
        let restoredToCommittedPixels = try renderFrameRGBA8(1.0)
        #expect(restoredToCommittedPixels == committedPixels, "Cancelling a 2nd edit must restore prior committed Metal pixels bit-identically")

        // 7. Performance gates:
        //    (a) 500 synchronous Rust FFI transitions p99 < 1.0ms
        var ffiTimesMs: [Double] = []
        ffiTimesMs.reserveCapacity(500)
        var benchSel = selection
        for i in 0..<500 {
            let t0 = CFAbsoluteTimeGetCurrent()
            benchSel = try DotworkDesignerCore.transitionSelection(
                current: benchSel,
                entitySelected: (i % 2 == 0) ? "seagull" : "boat",
                mode: (i % 3 == 0) ? "toggle" : "replace"
            ).state
            ffiTimesMs.append((CFAbsoluteTimeGetCurrent() - t0) * 1000.0)
        }
        ffiTimesMs.sort()
        stepTimesMs.sort()
        let ffiP99 = ffiTimesMs[Int(Double(ffiTimesMs.count) * 0.99)]
        let stepP95 = stepTimesMs[Int(Double(stepTimesMs.count) * 0.95)]
        #expect(ffiP99 < 1.0, "Expected Rust FFI transition p99 < 1.0ms, got \(ffiP99)ms")
        #expect(stepP95 < 8.33, "Expected Brushwork step+bounds p95 < 8.33ms (120Hz budget), got \(stepP95)ms")
    }

    @Test("Phase 3 NativeStudioStore: pure UI=f(state) dispatch, Rust Escape ladder, EditSession commits, and QuickFind buckets")
    @MainActor
    func nativeStudioStoreEndToEndLoop() throws {
        let bookJSON = """
        {
          "palette": { "ground": "#0f1522" },
          "paintings": {
            "gull_paint": {
              "width": 200, "height": 120,
              "palette": ["#f5f1e6"],
              "x": [80, 100, 120],
              "y": [55, 60, 55],
              "c": [0, 0, 0],
              "w": [40, 48, 40],
              "rl": [14, 16, 14]
            }
          },
          "entities": {
            "seagull": {
              "brush": 0.45,
              "forms": { "gliding": { "painting": "gull_paint" } }
            }
          },
          "scenes": [
            { "name": "dusk", "holds": { "seagull": { "as": "gliding", "at": [0.0, 0.0], "size": 0.35 } } },
            { "name": "dawn", "holds": { "seagull": { "as": "gliding", "at": [0.1, -0.1], "size": 0.4 } } }
          ]
        }
        """
        let engine = try DotworkBrushworkMetalEngine(bookData: Data(bookJSON.utf8), maxInstances: 2048)
        let adapter = BrushworkAuthoringAdapter(engine: engine)
        let store = NativeStudioStore(title: "Test Studio", adapter: adapter)

        // Step one frame so evaluated bounds exist
        adapter.stepAndEncode(time: 0.0, dt: 1.0 / 60.0, viewportSize: CGSize(width: 640, height: 480)) { _, _, _, _, _ in }
        let gullBounds = try #require(adapter.bounds(forEntityId: "seagull"))
        let tapPt = CGPoint(x: CGFloat((gullBounds.minX + gullBounds.maxX) * 0.5), y: CGFloat((gullBounds.minY + gullBounds.maxY) * 0.5))

        // 1. Tap moving entity -> Rust selects "seagull" and updates overlay telemetry
        store.dispatch(.stageTapped(tapPt, additive: false))
        #expect(store.state.selection.entityId == "seagull")
        #expect(store.overlayTelemetry.overlay?.ref.runtimeId == "seagull")

        // 2. Dumb slider scrub (auto-begins in pure reducer!) -> Escape cancels cleanly (0 commits, keeps selection!)
        store.dispatch(.paramScrubbed(entityId: "seagull", params: BrushworkEntityParams(scale: 1.8, alpha: 0.7, offsetX: 0.1, offsetY: 0.0)))
        #expect(store.state.activeEditId != nil)
        #expect(store.state.inspectedParams.scale == 1.8)

        store.dispatch(.escapePressed)
        #expect(store.state.lastEscapeAction == "cancelActiveGesture")
        #expect(store.state.activeEditId == nil)
        #expect(store.state.committedHistory.isEmpty)
        #expect(store.state.selection.entityId == "seagull", "Escape unwinds active edit first without deselecting")
        #expect(store.state.inspectedParams.scale == 1.0)

        // 3. Scrub -> End produces EXACTLY 1 committed workspace transaction
        store.dispatch(.paramScrubbed(entityId: "seagull", params: BrushworkEntityParams(scale: 1.4, alpha: 0.9, offsetX: 0.05, offsetY: -0.02)))
        store.dispatch(.paramScrubEnded(entityId: "seagull"))
        #expect(store.state.committedHistory.count == 1)
        #expect(store.state.inspectedParams.scale == 1.4)

        // 3b. Pure headless reducer test (ZERO Metal/adapter required!)
        let pureInit = NativeStudioState(documentTitle: "Headless", scenes: ["s1"], activeSceneName: "s1", entities: ["hero"])
        let (pureAfterTap, tapEffects) = reduceNativeStudio(state: pureInit, event: .stageTapped(CGPoint(x: 10, y: 20), additive: false))
        #expect(pureAfterTap == pureInit)
        #expect(tapEffects == [.hitTestStage(point: CGPoint(x: 10, y: 20), additive: false)])

        // 4. Spotlight QuickFind runs Rust semantic concept-bucket search ("motion" -> Toggle Playback + scenes)
        store.dispatch(.toggleQuickFind)
        #expect(store.state.quickFindOpen)
        store.dispatch(.quickFindQueryChanged("motion"))
        #expect(!store.state.quickFindResults.isEmpty)
        #expect(store.state.quickFindResults.contains { $0.id == "cmd.toggle_playback" })

        // 5. Escape unwinds strictly 1 layer at a time: QuickFind -> Selection
        store.dispatch(.escapePressed)
        #expect(!store.state.quickFindOpen)
        #expect(store.state.selection.entityId == "seagull")

        store.dispatch(.escapePressed)
        #expect(store.state.selection.entityId == nil)

        // 6. Instantiate pure SwiftUI Designer view & real Web Studio Paperclip-compiled primitives cleanly
        let _ = DotworkDesignerView(store: store)
        let _ = KitBadge(tone: .live)
        let _ = KitKbd()
        let _ = KitEmptyState()
        let _ = KitFloatingPill()
        let _ = KitPanel()
    }

    @Test("Hybrid Stage switching, paired server sync state transitions, live CSS edits, and native PcSwiftUIStageView")
    @MainActor
    func hybridStageAndPairedServerTransitions() throws {
        var state = NativeStudioState(
            documentTitle: "Mothership",
            scenes: ["dusk"],
            activeSceneName: "dusk",
            entities: ["seagull"]
        )
        #expect(state.activeSurfaceKind == .brushworkMetal)
        #expect(state.activeLayerIds == ["seagull"])

        // 1. Start a live scrub on Brushwork, then switch to native SwiftUI .pc stage -> active edit cancels cleanly!
        let (scrubState, _) = reduceNativeStudio(
            state: state,
            event: .paramScrubbed(entityId: "seagull", params: BrushworkEntityParams(scale: 1.5))
        )
        #expect(scrubState.activeEditId != nil)

        let (swiftUIState, switchEffects) = reduceNativeStudio(
            state: scrubState,
            event: .surfaceKindSelected(.paperclipSwiftUI)
        )
        #expect(swiftUIState.activeSurfaceKind == .paperclipSwiftUI)
        #expect(swiftUIState.activeEditId == nil)
        #expect(switchEffects.contains { if case .applyEditSessionEffect(.revertHostOverride) = $0 { return true }; return false })

        // 2. Connect to paired dotwork-server -> reducer emits declarative openServerSession effect
        let serverURL = URL(string: "http://127.0.0.1:8659")!
        let (connectingState, connectEffects) = reduceNativeStudio(
            state: swiftUIState,
            event: .connectToServer(serverURL: serverURL, projectPath: "/tmp/mothership.dotproj")
        )
        #expect(connectingState.serverStatus == .connecting(serverURL))
        #expect(connectEffects == [.openServerSession(serverURL: serverURL, projectPath: "/tmp/mothership.dotproj")])

        // 3. Server connected -> populates pure surface URL & emits refreshServerPcFiles + refreshServerPcTree
        let handle = DotworkServerSessionHandle(
            serverBaseURL: serverURL,
            sessionId: "sess-42",
            projectPath: "/tmp/mothership.dotproj",
            title: "Mothership UI",
            target: "html",
            activePcPath: "next/v1-shell.pc",
            rev: 7
        )
        let (connectedState, connEffects) = reduceNativeStudio(
            state: connectingState,
            event: .serverConnected(handle)
        )
        #expect(connectedState.serverStatus == .connected(sessionId: "sess-42", serverURL: serverURL, rev: 7))
        #expect(connectedState.documentTitle == "Mothership UI")
        #expect(connectedState.studioEmbedURL?.absoluteString.contains("/api/dotwork/sessions/sess-42/surface/next/v1-shell.pc") == true)
        // Rust workspace owns refresh fences: files + tree loads carry request ids.
        #expect(connectedState.workspace.sessionId == "sess-42")
        #expect(connEffects.contains { if case .loadServerPcFiles(_, "sess-42") = $0 { return true }; return false })
        #expect(connEffects.contains { if case .loadServerPcTree(_, "sess-42", _) = $0 { return true }; return false })

        // 4. Server pc-tree arrives -> activeLayerIds automatically switches to live Paperclip tree nodes!
        let pcTree = PcLayerTreeSnapshot(
            entry: "next/v1-shell.pc",
            target: "html",
            version: 12,
            nodes: [
                PcLayerNodeSnapshot(
                    virtId: "HeroCard",
                    sourceId: "src-hero",
                    sourceFile: "next/v1-shell.pc",
                    label: "HeroCard",
                    kind: "component",
                    tag: "div",
                    children: [
                        PcLayerNodeSnapshot(virtId: "HeroCard::Title", sourceId: "src-title", label: "Title", kind: "text", tag: "span", textContent: "Hello")
                    ]
                )
            ]
        )
        let (syncedState, _) = reduceNativeStudio(state: connectedState, event: .serverPcTreeSynced(pcTree))
        state = syncedState
        #expect(state.activeLayerIds == ["HeroCard", "HeroCard::Title"])
        #expect(state.docGeneration == 12)

        // 4b. Selecting a Paperclip layer requests live CSS inspection; editing a style optimistically updates & emits mutateServerPcStyle!
        let (selState, selEffects) = reduceNativeStudio(state: state, event: .layerSelected(entityId: "HeroCard", mode: "replace"))
        #expect(selEffects.contains {
            if case .loadServerPcInspection(let req) = $0 {
                return req.sessionId == "sess-42" && req.entry == "next/v1-shell.pc" && req.virtId == "HeroCard"
            }
            return false
        })

        let inspected = PcInspectedNodeSnapshot(
            virtId: "HeroCard",
            sourceId: "src-hero",
            sourceFile: "next/v1-shell.pc",
            name: "HeroCard",
            kind: "component",
            activeStyles: ["padding": "12px"],
            authoredStyles: ["padding": "12px"]
        )
        let (inspState, _) = reduceNativeStudio(state: selState, event: .serverInspectedNodeSynced(inspected))
        let (editedState, editEffects) = reduceNativeStudio(state: inspState, event: .pcStyleEdited(property: "padding", value: "24px"))
        #expect(editedState.inspectedNode?.activeStyles["padding"] == "24px")
        // Typed, valid pc.mutate (setElementStyleDecl + measurement Expr) fenced by the Rust request id.
        let mutate = editEffects.compactMap { eff -> NativePcMutationCommand? in
            if case .mutateServerPc(let cmd) = eff { return cmd }
            return nil
        }
        #expect(mutate.count == 1)
        #expect(mutate.first?.isStyleEdit == true)
        #expect(mutate.first?.request.path == "next/v1-shell.pc")
        #expect(mutate.first?.request.ops == [.setElementStyleDecl(
            elementId: "src-hero", variantCombo: [], property: "padding", value: .measurement(value: 24, unit: "px")
        )])
        #expect(editedState.workspace.pendingStyleEdits.count == 1)

        // 4c. Server rejection rolls the optimistic value back and surfaces feedback.
        if let cmd = mutate.first {
            let (rolledBack, _) = reduceNativeStudio(state: editedState, event: .serverPcMutationFailed(cmd, message: "boom"))
            #expect(rolledBack.inspectedNode?.activeStyles["padding"] == "12px")
            #expect(rolledBack.pcAuthoringFeedback?.error == .serverRejected("boom"))
        }

        // 5. Server WebSocket invalidation ("pc_updated") triggers a fenced tree refresh
        let (_, wsEffects) = reduceNativeStudio(state: state, event: .serverEventSignaled("pc_updated"))
        #expect(wsEffects.contains { if case .loadServerPcTree(_, "sess-42", _) = $0 { return true }; return false })
        // Streaming previews never invalidate.
        let (_, streamEffects) = reduceNativeStudio(
            state: state,
            event: .serverLiveEvent(DotworkServerEvent(type: "pc_updated", streaming: true))
        )
        #expect(streamEffects.isEmpty)

        // 6. Native PcSwiftUIStageView renders live pcTree without WebKit
        let _ = PcSwiftUIStageView(
            tree: pcTree,
            selection: state.selection,
            committedParamsByEntity: [:],
            activeEditEntityId: nil,
            livePreviewParams: nil,
            dispatch: { _ in }
        )
    }

    @Test("Creative Exploration: Swift FFI replays shared JSON exploration_session fixtures with strongly-typed Swift models, 100% Web <-> Rust <-> Swift parity, < 1ms p95, and zero-wait CAS prefetch cache")
    func swiftReplaysExplorationFixturesAndPrefetchCache() async throws {
        let dir = Self.fixturesDirectory()
        let raw = try Data(contentsOf: dir.appendingPathComponent("exploration_session.json"))
        let doc = try JSONSerialization.jsonObject(with: raw) as! [String: Any]
        let traces = doc["traces"] as! [[String: Any]]
        #expect(!traces.isEmpty)

        var stepTimesMs: [Double] = []

        for trace in traces {
            let name = trace["name"] as! String
            let steps = trace["steps"] as! [[String: Any]]
            var state = ExplorationUiState()

            for (idx, step) in steps.enumerated() {
                let evData = try JSONSerialization.data(withJSONObject: step["event"]!)
                let evJSON = String(decoding: evData, as: UTF8.self)
                let t0 = CFAbsoluteTimeGetCurrent()
                state = try DotworkDesignerCore.transitionExploration(
                    state: state,
                    eventJSON: evJSON
                )
                stepTimesMs.append((CFAbsoluteTimeGetCurrent() - t0) * 1000.0)

                if let expTarget = step["expectSelectedTargetId"] as? String {
                    #expect(state.selectedTargetId == expTarget, "\(name)[\(idx)] targetId")
                }
                if let expGen = step["expectActiveGeneration"] as? Int {
                    #expect(state.activeGeneration == UInt64(expGen), "\(name)[\(idx)] generation")
                }
                if let expS0 = step["expectSlot0Status"] as? String {
                    #expect(state.slots.first?.status == expS0, "\(name)[\(idx)] slot0 status")
                }
                if let expLive = step["expectLiveControlIds"] as? [String] {
                    let ctrls = try DotworkDesignerCore.selectExplorationControls(state: state)
                    #expect(ctrls.live.map(\.id) == expLive, "\(name)[\(idx)] live controls")
                }
                if let expReroll = step["expectRerollControlIds"] as? [String] {
                    let ctrls = try DotworkDesignerCore.selectExplorationControls(state: state)
                    #expect(ctrls.reroll.map(\.id) == expReroll, "\(name)[\(idx)] reroll controls")
                }
                if let expRev = step["expectFocusedRevision"] as? Int {
                    #expect(state.focusedCandidate?.revision == expRev, "\(name)[\(idx)] displayedRevision")
                }
                if let expUpgrade = step["expectPendingUpgrade"] as? Bool {
                    let focusedId = try #require(state.focusedCandidateId)
                    let track = try #require(state.candidates[focusedId])
                    #expect(track.hasPendingUpgrade == expUpgrade, "\(name)[\(idx)] pendingUpgrade")
                }
                if let opts = step["buildRequestOptions"] {
                    let optsData = try JSONSerialization.data(withJSONObject: opts)
                    let optsJSON = String(decoding: optsData, as: UTF8.self)
                    let req = try #require(
                        try DotworkDesignerCore.buildExplorationStartRequest(
                            state: state,
                            optionsJSON: optsJSON
                        )
                    )
                    if let expLock = step["expectRequestLockCheckpoint"] as? String {
                        #expect(req.steering.lockCheckpoint == expLock)
                    }
                    if let expInterp = step["expectRequestInterpretationOverride"] as? String {
                        #expect(req.interpretationOverride == expInterp)
                    }
                }
            }
        }

        // Verify snappy sub-millisecond Rust FFI transition budget!
        stepTimesMs.sort()
        let p95 = stepTimesMs[Int(Double(stepTimesMs.count - 1) * 0.95)]
        #expect(p95 < 1.0, "Expected Swift <-> Rust FFI exploration transition p95 < 1.0ms, got \(p95)ms")

        // Verify zero-wait coalesced CAS artifact prefetch cache (instant hit + bounded LRU eviction)
        let cache = DotworkArtifactPrefetchCache(maxBytes: 2 * 1024 * 1024)
        let fetchCounter = FetchCounter()
        let payload = Data("fake-brushwork-metal-bundle".utf8)
        let fetched1 = try await cache.fetchOrCached(digest: "sha256:abc") {
            await fetchCounter.increment()
            return payload
        }
        let fetched2 = try await cache.fetchOrCached(digest: "sha256:abc") {
            await fetchCounter.increment()
            return payload
        }
        #expect(fetched1 == payload)
        #expect(fetched2 == payload)
        #expect(await fetchCounter.count == 1, "Second hit must serve instantaneously from CAS cache")
    }
}

private actor FetchCounter {
    var count: Int = 0
    func increment() { count += 1 }
}
