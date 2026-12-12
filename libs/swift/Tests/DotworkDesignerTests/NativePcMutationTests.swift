import Foundation
import Testing
@testable import DotworkDesigner

// MARK: - Helpers

private func json<T: Encodable>(_ value: T) throws -> NSObject {
    let data = try JSONEncoder().encode(value)
    return try JSONSerialization.jsonObject(with: data, options: [.fragmentsAllowed]) as! NSObject
}

private func object(_ text: String) throws -> NSObject {
    try JSONSerialization.jsonObject(with: Data(text.utf8), options: [.fragmentsAllowed]) as! NSObject
}

private let entry = "next/page.pc"

/// page.pc: Page(component, virt "Page" = render root) > Card(element) > [Title(element > text), Body(text)]
///          + Btn(instance) + Fallback(fallback preview)
private func fixtureTree() -> PcLayerTreeSnapshot {
    PcLayerTreeSnapshot(entry: entry, target: "html", version: 3, nodes: [
        PcLayerNodeSnapshot(virtId: "Page", sourceId: "comp-page", sourceFile: entry, label: "Page", kind: "component", children: [
            PcLayerNodeSnapshot(virtId: "Page/card", sourceId: "el-card", sourceFile: entry, label: "card", kind: "element", children: [
                PcLayerNodeSnapshot(virtId: "Page/title", sourceId: "el-title", sourceFile: entry, label: "title", kind: "element", children: [
                    PcLayerNodeSnapshot(virtId: "Page/title/t", sourceId: "txt-title", sourceFile: entry, label: "Hello", kind: "text"),
                ]),
                PcLayerNodeSnapshot(virtId: "Page/body", sourceId: "txt-body", sourceFile: entry, label: "Body", kind: "text"),
            ]),
            PcLayerNodeSnapshot(virtId: "Page/btn", sourceId: "inst-btn", sourceFile: entry, label: "btn", kind: "instance", componentRef: "ui.Button"),
            PcLayerNodeSnapshot(virtId: "Page/fb", sourceId: "fb-1", sourceFile: "ui/button.pc", label: "fb", kind: "element", isFallbackPreview: true),
            PcLayerNodeSnapshot(virtId: "Page/ext", sourceId: "ext-1", sourceFile: "other.pc", label: "ext", kind: "element"),
        ]),
    ])
}

private func ctx(
    primary: String? = nil,
    selected: [String] = [],
    inspected: PcInspectedNodeSnapshot? = nil,
    combo: [String] = [],
    target: String = "html",
    readOnlyScope: String? = nil
) -> NativePcAuthoringContext {
    NativePcAuthoringContext(
        activeEntry: entry,
        tree: fixtureTree(),
        inspected: inspected,
        primaryVirtId: primary,
        selectedVirtIds: selected.isEmpty ? (primary.map { [$0] } ?? []) : selected,
        variantCombo: combo,
        target: target,
        readOnlyScopeFile: readOnlyScope,
        idSeed: "s1"
    )
}

private func ops(_ r: Result<NativePcMutationPlan, NativePcAuthoringError>) -> [PcMutationOp] {
    (try? r.get())?.request.ops ?? []
}

private func err(_ r: Result<NativePcMutationPlan, NativePcAuthoringError>) -> NativePcAuthoringError? {
    if case .failure(let e) = r { return e }
    return nil
}

@Suite("Native Paperclip authoring: wire schema, planner, inspector decode & sync")
struct NativePcMutationTests {

    // MARK: Wire schema

    @Test("Expr encodes as adjacently tagged {kind, value} matching paperclip::ast::Expr")
    func exprWire() throws {
        #expect(try json(PcExpr.measurement(value: 24, unit: "px")) == object(#"{"kind":"measurement","value":{"value":24,"unit":"px"}}"#))
        #expect(try json(PcExpr.variable(["kt", "ink"])) == object(#"{"kind":"var","value":{"segments":["kt","ink"]}}"#))
        #expect(try json(PcExpr.reference(["a", "b"])) == object(#"{"kind":"reference","value":{"segments":["a","b"]}}"#))
        #expect(try json(PcExpr.str("Hi")) == object(#"{"kind":"str","value":"Hi"}"#))
        #expect(try json(PcExpr.hexColor("#fff")) == object(##"{"kind":"hexColor","value":"#fff"}"##))
        #expect(try json(PcExpr.map([PcExprMapEntry("x", .number(1))])) == object(#"{"kind":"map","value":[["x",{"kind":"number","value":1}]]}"#))
        #expect(try json(PcExpr.functionCall(name: "rgba", args: [PcCallArg(value: .number(0))]))
            == object(#"{"kind":"functionCall","value":{"name":"rgba","args":[{"value":{"kind":"number","value":0}}]}}"#))
        #expect(throws: (any Error).self) { try JSONEncoder().encode(PcExpr.number(.nan)) }
        // Round trip
        let e = PcExpr.list([.spaced([.px(1), .keyword("solid")]), .range(min: .number(0), max: .number(1))])
        #expect(try JSONDecoder().decode(PcExpr.self, from: JSONEncoder().encode(e)) == e)
    }

    @Test("MutationOp uses op tag, camelCase aliases and omits empty optional collections")
    func opWire() throws {
        #expect(try json(PcMutationOp.setElementStyleDecl(elementId: "e", variantCombo: [], property: "padding", value: .px(4)))
            == object(#"{"op":"setElementStyleDecl","elementId":"e","property":"padding","value":{"kind":"measurement","value":{"value":4,"unit":"px"}}}"#))
        #expect(try json(PcMutationOp.removeElementStyleDecl(elementId: "e", variantCombo: ["hover"], property: "color"))
            == object(#"{"op":"removeElementStyleDecl","elementId":"e","variantCombo":["hover"],"property":"color"}"#))
        #expect(try json(PcMutationOp.setOverrideStyleDecl(instanceId: "i", path: ["title"], variantCombo: [], property: "color", value: .hexColor("#000")))
            == object(##"{"op":"setOverrideStyleDecl","instanceId":"i","path":["title"],"property":"color","value":{"kind":"hexColor","value":"#000"}}"##))
        #expect(try json(PcMutationOp.moveNode(nodeId: "a", targetId: "b", position: .inside))
            == object(#"{"op":"moveNode","nodeId":"a","targetId":"b","position":"inside"}"#))
        #expect(try json(PcMutationOp.removeElementArg(elementId: "e", arg: "mode", path: []))
            == object(#"{"op":"removeElementArg","elementId":"e","arg":"mode"}"#))
        #expect(try json(PcMutationOp.setTextValue(textId: "t", value: .str("x")))
            == object(#"{"op":"setTextValue","textId":"t","value":{"kind":"str","value":"x"}}"#))
        let insert = PcMutationOp.insertChildElement(parentId: "p", index: nil, element: PcElementNodeSpec(
            id: "text_s1", tag: "p", name: "text_s1",
            children: [.text(id: "text_s1_t", name: nil, value: .str("Text"))]
        ))
        #expect(try json(insert) == object(#"""
        {"op":"insertChildElement","parentId":"p","element":{"id":"text_s1","tag":"p","name":"text_s1","args":[],"styles":[],"overrides":[],
         "children":[{"kind":"text","id":"text_s1_t","value":{"kind":"str","value":"Text"}}]}}
        """#))
        #expect(try JSONDecoder().decode(PcMutationOp.self, from: JSONEncoder().encode(insert)) == insert)
    }

    @Test("pc.mutate command envelope normalizes path and omits nil expectedRev")
    func envelope() throws {
        let body = try DotworkSessionWire.pcMutateCommandBody(NativePcMutationRequest(
            path: "/pc/next/page.pc", ops: [.deleteNode(nodeId: "n")], label: "Delete"
        ))
        let obj = try JSONSerialization.jsonObject(with: body) as! NSObject
        #expect(obj == (try object(#"{"command":"pc.mutate","origin":"designer","params":{"path":"next/page.pc","label":"Delete","ops":[{"op":"deleteNode","nodeId":"n"}]}}"#)))
    }

    @Test("Inspector input parsing mirrors Web parseRawToPcExpr/toPcExpr")
    func parsing() {
        #expect(PcExpr.parseInspectorInput("") == nil)
        #expect(PcExpr.parseInspectorInput("24px") == .measurement(value: 24, unit: "px"))
        #expect(PcExpr.parseInspectorInput("1.5 REM") == .measurement(value: 1.5, unit: "rem"))
        #expect(PcExpr.parseInspectorInput("#FFAA00") == .hexColor("#ffaa00"))
        #expect(PcExpr.parseInspectorInput("0.5") == .number(0.5))
        #expect(PcExpr.parseInspectorInput("true") == .bool(true))
        #expect(PcExpr.parseInspectorInput("var(kt.ink)") == .variable(["kt", "ink"]))
        #expect(PcExpr.parseInspectorInput("kt.ink") == .variable(["kt", "ink"]))
        #expect(PcExpr.parseInspectorInput("space-between") == .keyword("space-between"))
        #expect(PcExpr.parseInspectorInput("1px solid red") == .str("1px solid red"))
        #expect(PcPath.normalize("/pc/pc/a/b.pc") == "a/b.pc")
    }

    // MARK: Inspector / server decode

    @Test("Inspector decodes propertyStacks rawExpr/tokenRef winning layer, availableModes and variants")
    func inspectorDecode() throws {
        let body = #"""
        {"ok":true,"inspected":{
          "virtId":"Page/card","sourceId":"el-card","sourceFile":"next/page.pc","kind":"element","tag":"div","name":"card",
          "revision":9,"isReadOnly":false,"modes":["t.dark"],
          "availableModes":[{"refPath":"t.dark","name":"dark","label":"Dark","file":"t.pc"}],
          "activeVariants":["hover"],
          "styles":{"padding":{"value":6,"origin":{"kind":"baseStyle","styleId":"s"}},
                    "color":{"value":"#fff","origin":{"kind":"override","path":["card"],"overrideId":"o"},"tokenRef":"kt.ink"}},
          "propertyStacks":{"color":{"layers":[
             {"value":"#000","origin":{"kind":"platformDefault","platform":"html","label":"UA"},"status":{"kind":"shadowed","by":1},"fidelity":"baseline"},
             {"value":"#fff","rawExpr":"var(kt.ink)","tokenRef":"kt.ink","origin":{"kind":"baseStyle","file":"next/page.pc","styleId":"s"},"status":{"kind":"active"},"fidelity":"authored"}
          ]}},
          "text":{"value":"Hi","origin":{"kind":"baseStyle","styleId":"s"}}
        }}
        """#
        let node = try DotworkSessionClient.decodeInspectResponse(Data(body.utf8))
        #expect(node.name == "card")
        #expect(node.authoredName == "card")
        #expect(node.revision == 9)
        #expect(node.activeStyles["padding"] == "6")
        #expect(node.activeStyles["color"] == "#fff")
        #expect(node.authoredStyles["color"] == "var(kt.ink)")
        #expect(node.tokenRefs["color"] == "kt.ink")
        #expect(node.propertyStacks["color"]?.winningLayer?.rawExpr == "var(kt.ink)")
        #expect(node.styles["color"]?.overridePath == ["card"])
        #expect(node.availableModes.map(\.refPath) == ["t.dark"])
        #expect(node.activeVariants == ["hover"])
        #expect(node.textValue == "Hi")
        #expect(node.hasLocalStyleDeclaration("color") == true)
        #expect(node.hasLocalStyleDeclaration("color", variantCombo: ["hover"]) == false)
    }

    @Test("Command results throw on ok:false and decode history/idRemap; WS events read eventType")
    func serverDecode() throws {
        #expect(throws: DotworkSessionClientError.self) {
            try PcCommandResult.decode(responseData: Data(#"{"ok":false,"error":"Mutation op did not match"}"#.utf8))
        }
        let ok = try PcCommandResult.decode(responseData: Data(
            #"{"ok":true,"snapshot":{"rev":12,"canUndo":true,"canRedo":false,"idRemap":{"a":"b"}}}"#.utf8
        ))
        #expect(ok == PcCommandResult(rev: 12, canUndo: true, canRedo: false, idRemap: ["a": "b"]))

        let ev = try #require(DotworkServerEvent.decode(text:
            #"{"seq":4,"sessionId":"s","eventType":"reconcile_committed","rev":5,"payload":{"changedFiles":["pc/a.pc"],"idRemap":{"x":"y"}}}"#
        ))
        #expect(ev.type == "reconcile_committed" && ev.rev == 5 && ev.idRemap == ["x": "y"] && ev.changedFiles == ["pc/a.pc"])
        let stream = try #require(DotworkServerEvent.decode(text: #"{"eventType":"pc_updated","payload":{"streaming":true}}"#))
        #expect(NativeWorkspaceAdapter.invalidationReason(for: stream) == nil)
        #expect(NativeWorkspaceAdapter.invalidationReason(for: DotworkServerEvent(type: "ready")) == .pcUpdated)
        #expect(NativeWorkspaceAdapter.invalidationReason(for: DotworkServerEvent(type: "chat_message")) == nil)
    }

    // MARK: Planner guards & routing

    @Test("Style routing: element sourceId + active entry + variant combo; guards stale/read-only/wrong-file")
    func styleRouting() {
        let card = PcInspectedNodeSnapshot(virtId: "Page/card", sourceId: "el-card", sourceFile: entry, name: "card", entry: entry)
        let set = NativePcAuthoringIntent.setStyles([NativePcStyleAssignment(property: "gap", value: .px(8))])
        let plan = try? NativePcMutationPlanner.plan(set, context: ctx(primary: "Page/card", inspected: card, combo: ["hover"])).get()
        #expect(plan?.request.path == entry)
        #expect(plan?.request.ops == [.setElementStyleDecl(elementId: "el-card", variantCombo: ["hover"], property: "gap", value: .px(8))])

        #expect(err(NativePcMutationPlanner.plan(set, context: ctx(primary: "Page/title", inspected: card))) == .staleTarget(virtId: "Page/title"))
        #expect(err(NativePcMutationPlanner.plan(set, context: ctx(primary: "Page/card"))) == .syncInProgress)
        var ro = card; ro.isReadOnly = true
        #expect(err(NativePcMutationPlanner.plan(set, context: ctx(primary: "Page/card", inspected: ro))) == .readOnlyTarget(virtId: "Page/card"))
        let ext = PcInspectedNodeSnapshot(virtId: "Page/ext", sourceId: "ext-1", sourceFile: "other.pc", name: "ext")
        #expect(err(NativePcMutationPlanner.plan(set, context: ctx(primary: "Page/ext", inspected: ext))) == .wrongFile(expected: entry, actual: "other.pc"))
        #expect(err(NativePcMutationPlanner.plan(set, context: ctx(primary: "Page/card", inspected: card, readOnlyScope: "lib.pc"))) != nil)
    }

    @Test("Shadow child styles route to caller-side override; slots to slot ops; reset requires a local decl")
    func overrideAndSlotRouting() {
        let shadow = PcInspectedNodeSnapshot(
            virtId: "Page/btn/label", sourceId: "btn-label", sourceFile: "ui/button.pc", name: "label",
            isReadOnly: true, authoredName: "label", ownerInstanceVirtId: "Page/btn", ownerInstanceSourceId: "inst-btn"
        )
        let r = NativePcMutationPlanner.plan(.setStyles([NativePcStyleAssignment(property: "color", value: .hexColor("#f00"))]),
                                             context: ctx(primary: "Page/btn/label", inspected: shadow))
        #expect(ops(r) == [.setOverrideStyleDecl(instanceId: "inst-btn", path: ["label"], variantCombo: [], property: "color", value: .hexColor("#f00"))])
        #expect(err(NativePcMutationPlanner.plan(.resetStyles(["color"]), context: ctx(primary: "Page/btn/label", inspected: shadow))) == .nothingToReset(property: "color"))

        let slot = PcInspectedNodeSnapshot(virtId: "Page/slot", sourceId: "slot-1", sourceFile: entry, name: "children", kind: "slot")
        #expect(ops(NativePcMutationPlanner.plan(.resetStyles(["gap"]), context: ctx(primary: "Page/slot", inspected: slot)))
            == [.removeSlotStyleDecl(slotId: "slot-1", variantCombo: [], property: "gap")])
    }

    @Test("Text, modes and token binding produce supported ops")
    func textModesTokens() {
        #expect(ops(NativePcMutationPlanner.plan(.setText("Yo"), context: ctx(primary: "Page/title")))
            == [.setTextValue(textId: "txt-title", value: .str("Yo"))])
        #expect(ops(NativePcMutationPlanner.plan(.setText("Yo"), context: ctx(primary: "Page/body")))
            == [.setTextValue(textId: "txt-body", value: .str("Yo"))])
        #expect(err(NativePcMutationPlanner.plan(.setText("Yo"), context: ctx(primary: "Page/btn"))) == .noTextNode(virtId: "Page/btn"))
        let card = PcInspectedNodeSnapshot(virtId: "Page/card", sourceId: "el-card", sourceFile: entry, name: "card",
                                           availableModes: [PcAvailableModeOption(refPath: "t.dark")])
        #expect(ops(NativePcMutationPlanner.plan(.setModes(["t.dark"]), context: ctx(primary: "Page/card", inspected: card)))
            == [.setElementArg(elementId: "el-card", arg: "mode", path: [], value: .variable(["t", "dark"]))])
        #expect(err(NativePcMutationPlanner.plan(.setModes(["t.nope"]), context: ctx(primary: "Page/card", inspected: card))) != nil)
        #expect(ops(NativePcMutationPlanner.plan(.bindToken(property: "color", tokenRef: "var(kt.ink)"), context: ctx(primary: "Page/card", inspected: card)))
            == [.setElementStyleDecl(elementId: "el-card", variantCombo: [], property: "color", value: .variable(["kt", "ink"]))])
    }

    @Test("Structural plans: insert/duplicate/delete/wrap/unwrap/move/rename/resize")
    func structural() {
        // Insert text inside a component uses the component virtId (render root element id).
        #expect(ops(NativePcMutationPlanner.plan(.insert(kind: .text("Hi"), placement: .inside(virtId: "Page"), initialStyles: []), context: ctx()))
            == [.insertChildElement(parentId: "Page", index: nil, element: PcElementNodeSpec(
                id: "text_s1", tag: "p", name: "text_s1", children: [.text(id: "text_s1_t", name: nil, value: .str("Hi"))]))])
        // Box after a leaf: insert into parent + move after + initial styles, one transaction.
        let box = NativePcMutationPlanner.plan(
            .insert(kind: .box, placement: .after(virtId: "Page/body"), initialStyles: [NativePcStyleAssignment(property: "width", value: .px(10))]),
            context: ctx(target: "swiftui")
        )
        #expect(ops(box) == [
            .insertChildElement(parentId: "el-card", index: nil, element: PcElementNodeSpec(id: "box_s1", tag: "VStack", name: "box_s1")),
            .moveNode(nodeId: "box_s1", targetId: "txt-body", position: .after),
            .setElementStyleDecl(elementId: "box_s1", variantCombo: [], property: "width", value: .px(10)),
        ])
        #expect((try? box.get())?.selectLabelAfterSync == "box_s1")
        #expect(err(NativePcMutationPlanner.plan(.insert(kind: .box, placement: nil, initialStyles: []), context: ctx(target: "metal"))) == .unsupportedTarget("metal"))

        // Delete prunes nested selection, skips fallback previews.
        let del = NativePcMutationPlanner.plan(.delete, context: ctx(primary: "Page/card", selected: ["Page/card", "Page/title", "Page/fb"]))
        #expect(ops(del) == [.deleteNode(nodeId: "el-card")])
        #expect((try? del.get())?.deletedVirtIds == ["Page/card"])
        #expect((try? del.get())?.skippedCount == 1)
        #expect(err(NativePcMutationPlanner.plan(.duplicate, context: ctx(primary: "Page/fb"))) == .readOnlyTarget(virtId: "Page/fb"))

        // Wrap siblings (document order preserved).
        #expect(ops(NativePcMutationPlanner.plan(.wrap, context: ctx(primary: "Page/body", selected: ["Page/body", "Page/title"]))) == [
            .insertChildElement(parentId: "el-card", index: nil, element: PcElementNodeSpec(id: "group_s1", tag: "div", name: "group_s1")),
            .moveNode(nodeId: "group_s1", targetId: "el-title", position: .before),
            .moveNode(nodeId: "el-title", targetId: "group_s1", position: .inside),
            .moveNode(nodeId: "txt-body", targetId: "group_s1", position: .inside),
        ])
        #expect(err(NativePcMutationPlanner.plan(.wrap, context: ctx(primary: "Page/card", selected: ["Page/card", "Page/body"]))) != nil)

        // Unwrap moves children before the wrapper, then deletes it.
        #expect(ops(NativePcMutationPlanner.plan(.unwrap, context: ctx(primary: "Page/card"))) == [
            .moveNode(nodeId: "el-title", targetId: "el-card", position: .before),
            .moveNode(nodeId: "txt-body", targetId: "el-card", position: .before),
            .deleteNode(nodeId: "el-card"),
        ])

        // Move: cycle guard, component targets only accept `inside`.
        #expect(ops(NativePcMutationPlanner.plan(.move(virtId: "Page/body", targetVirtId: "Page/btn", position: .inside), context: ctx()))
            == [.moveNode(nodeId: "txt-body", targetId: "inst-btn", position: .inside)])
        #expect(err(NativePcMutationPlanner.plan(.move(virtId: "Page/card", targetVirtId: "Page/title", position: .inside), context: ctx())) != nil)
        #expect(err(NativePcMutationPlanner.plan(.move(virtId: "Page/card", targetVirtId: "Page", position: .before), context: ctx())) != nil)

        // Rename validates identifiers.
        #expect(ops(NativePcMutationPlanner.plan(.rename("hero"), context: ctx(primary: "Page/card"))) == [.renameNode(nodeId: "el-card", name: "hero")])
        #expect(err(NativePcMutationPlanner.plan(.rename("bad name"), context: ctx(primary: "Page/card"))) != nil)

        // Resize = one transaction (px on html, points natively).
        #expect(ops(NativePcMutationPlanner.plan(.resize(virtId: "Page/card", width: 120.4, height: 80), context: ctx())) == [
            .setElementStyleDecl(elementId: "el-card", variantCombo: [], property: "width", value: .px(120)),
            .setElementStyleDecl(elementId: "el-card", variantCombo: [], property: "height", value: .px(80)),
        ])
        #expect(ops(NativePcMutationPlanner.plan(.resize(virtId: "Page/card", width: 10, height: 20), context: ctx(target: "swiftui"))).count == 2)
    }

    // MARK: Reducer integration (Rust workspace + selection authority)

    private static let url = URL(string: "http://127.0.0.1:8659")!

    private func handle(_ sid: String, project: String) -> DotworkServerSessionHandle {
        DotworkServerSessionHandle(serverBaseURL: Self.url, sessionId: sid, projectPath: project, target: "html", activePcPath: entry, rev: 1)
    }

    private func connect(_ s: NativeStudioState, sid: String, project: String) -> NativeStudioState {
        let pending = reduceNativeStudio(state: s, event: .connectToServer(serverURL: Self.url, projectPath: project)).state
        return reduceNativeStudio(state: pending, event: .serverConnected(handle(sid, project: project))).state
    }

    private func connectedState(sid: String = "s1", project: String = "/p") -> NativeStudioState {
        let s = NativeStudioState(documentTitle: "T", activeSurfaceKind: .paperclipHTML, scenes: [], activeSceneName: "", entities: [])
        return reduceNativeStudio(state: connect(s, sid: sid, project: project), event: .serverPcTreeSynced(fixtureTree())).state
    }

    @Test("Connecting detaches the old session; stale completions are ignored; project switch resets, same-session reconnect keeps")
    func sessionSwitching() {
        var s = connectedState()
        s = reduceNativeStudio(state: s, event: .layerSelected(entityId: "Page/card", mode: "replace")).state
        s = reduceNativeStudio(state: s, event: .pcActiveVariantsChanged(["hover"])).state

        // While connecting to another project nothing may target the previous session.
        let pending = reduceNativeStudio(state: s, event: .connectToServer(serverURL: Self.url, projectPath: "/q")).state
        #expect(pending.workspace.sessionId == nil)
        let (blocked, bfx) = reduceNativeStudio(state: pending, event: .pcAuthoring(.delete))
        #expect(blocked.pcAuthoringFeedback?.error == .notConnected)
        #expect(!bfx.contains { if case .mutateServerPc = $0 { return true }; return false })
        let (_, lfx) = reduceNativeStudio(state: pending, event: .serverLiveEvent(DotworkServerEvent(type: "pc_updated", sessionId: "s1")))
        #expect(lfx.isEmpty)
        // Old-session responses are dropped.
        let (late, _) = reduceNativeStudio(state: pending, event: .serverPcTreeLoaded(
            requestId: 1, sessionId: "s1", tree: PcLayerTreeSnapshot(entry: entry, target: "html", version: 50)))
        #expect(late.pcTree == s.pcTree)

        // A stale completion for a superseded attempt (different project) is ignored.
        let (stale, _) = reduceNativeStudio(state: pending, event: .serverConnected(handle("s1", project: "/p")))
        #expect(stale.workspace.sessionId == nil)
        #expect(stale.serverStatus == pending.serverStatus)

        // New project with the same file name: files/tree/selection/variants reset.
        let switched = reduceNativeStudio(state: pending, event: .serverConnected(handle("s2", project: "/q"))).state
        #expect(switched.workspace.sessionId == "s2")
        #expect(switched.pcTree == nil)
        #expect(switched.pcFiles.isEmpty)
        #expect(switched.selection.entityId == nil)
        #expect(switched.pcActiveVariants.isEmpty)

        // Same-session reconnect keeps host data.
        let again = connect(s, sid: "s1", project: "/p")
        #expect(again.pcTree == s.pcTree)
        #expect(again.selection.entityId == "Page/card")
        #expect(again.pcActiveVariants == ["hover"])
    }

    @Test("Writes are refused when the tree's target disagrees with the active file's declared target")
    func incompatibleTargetRefused() {
        var s = connectedState()
        s = reduceNativeStudio(state: s, event: .serverPcFilesSynced([PcFileEntry(id: entry, label: "page", path: entry, target: "swiftui")])).state
        s = reduceNativeStudio(state: s, event: .layerSelected(entityId: "Page/card", mode: "replace")).state
        let (refused, fx) = reduceNativeStudio(state: s, event: .pcAuthoring(.rename("hero")))
        #expect(refused.pcAuthoringFeedback?.error == .syncInProgress)
        #expect(!fx.contains { if case .mutateServerPc = $0 { return true }; return false })
    }

    @Test("Responses for another session or stale fences never apply")
    func staleResponsesDropped() {
        let s = connectedState()
        #expect(s.pcTree?.entry == entry)
        let other = PcLayerTreeSnapshot(entry: entry, target: "html", version: 99, nodes: [])
        let (wrongSession, fx1) = reduceNativeStudio(state: s, event: .serverPcTreeLoaded(requestId: 1, sessionId: "other", tree: other))
        #expect(wrongSession.pcTree == s.pcTree && fx1.isEmpty)
        let (stale, _) = reduceNativeStudio(state: s, event: .serverPcTreeLoaded(requestId: 999_999, sessionId: "s1", tree: other))
        #expect(stale.pcTree == s.pcTree)
        let (staleInspect, _) = reduceNativeStudio(state: s, event: .serverInspectedNodeLoaded(
            requestId: 999_999, sessionId: "s1", node: PcInspectedNodeSnapshot(virtId: "Page/card", name: "card")
        ))
        #expect(staleInspect.pcInspectedSnapshot == nil)
    }

    @Test("Canvas marquee goes through Rust batch selection; refusals surface typed feedback")
    func canvasAndFeedback() {
        let s = connectedState()
        let (marq, _) = reduceNativeStudio(state: s, event: .canvasAction(.marquee(ids: ["Page/title", "Page/body"], additive: false)))
        #expect(Set(marq.selection.entityIds) == ["Page/title", "Page/body"])

        let (refused, fx) = reduceNativeStudio(state: s, event: .pcAuthoring(.delete))
        #expect(refused.pcAuthoringFeedback?.error == .noSelection)
        #expect(!fx.contains { if case .mutateServerPc = $0 { return true }; return false })

        let (moved, mfx) = reduceNativeStudio(state: s, event: .canvasAction(.move(id: "Page/body", target: "Page/title", position: "before")))
        #expect(moved.pcAuthoringFeedback == nil)
        #expect(mfx.contains {
            if case .mutateServerPc(let cmd) = $0 { return cmd.request.ops == [.moveNode(nodeId: "txt-body", targetId: "el-title", position: .before)] }
            return false
        })
    }

    @Test("Committed structural edits remap/prune selection and invalidate through the workspace")
    func commitRemapsSelection() {
        var s = connectedState()
        s = reduceNativeStudio(state: s, event: .layerSelected(entityId: "Page/card", mode: "replace")).state
        let (_, fx) = reduceNativeStudio(state: s, event: .pcAuthoring(.delete))
        guard let cmd = fx.compactMap({ e -> NativePcMutationCommand? in if case .mutateServerPc(let c) = e { return c }; return nil }).first else {
            Issue.record("delete did not produce a mutation")
            return
        }
        #expect(cmd.deletedVirtIds == ["Page/card"])
        let (after, afx) = reduceNativeStudio(state: s, event: .serverPcMutationCompleted(cmd, PcCommandResult(rev: 2)))
        #expect(after.selection.entityId == nil)
        #expect(afx.contains { if case .loadServerPcTree = $0 { return true }; return false })

        let (wrong, _) = reduceNativeStudio(state: s, event: .serverPcMutationCompleted(
            NativePcMutationCommand(requestId: cmd.requestId, sessionId: "other", request: cmd.request, deletedVirtIds: cmd.deletedVirtIds),
            PcCommandResult(rev: 2)
        ))
        #expect(wrong.selection.entityId == "Page/card")
    }
}
