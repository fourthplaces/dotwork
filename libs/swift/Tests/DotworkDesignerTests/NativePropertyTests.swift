import Foundation
import Testing
@testable import DotworkDesigner

private func inspected(_ extra: String = "") throws -> PcInspectedNodeSnapshot {
    let body = #"""
    {"ok":true,"inspected":{
      "virtId":"Page/card","sourceId":"el-card","sourceFile":"next/page.pc","kind":"element","tag":"div","name":"card",
      "revision":1,"isReadOnly":false,"activeVariants":[],
      "styles":{"color":{"value":"#fff","origin":{"kind":"baseStyle","styleId":"s"},"tokenRef":"kt.ink"},
                "font-family":{"value":"serif","origin":{"kind":"platformDefault","platform":"html"}}},
      "propertyStacks":{
        "color":{"layers":[
          {"value":"#000","origin":{"kind":"platformDefault","platform":"html"},"status":{"kind":"shadowed","by":2},"fidelity":"baseline"},
          {"value":"#f00","origin":{"kind":"variantStyle","file":"ui/card.pc","combo":["hover"]},"status":{"kind":"shadowed","by":2},"fidelity":"authored"},
          {"value":"#fff","rawExpr":"var(kt.ink)","tokenRef":"kt.ink","origin":{"kind":"baseStyle","file":"next/page.pc","styleId":"s"},"status":{"kind":"active"},"fidelity":"authored"}
        ]},
        "font-family":{"layers":[
          {"value":"serif","origin":{"kind":"platformDefault","platform":"html"},"status":{"kind":"active"},"fidelity":"baseline"}
        ]}
      }
    }}
    """#
    return try DotworkSessionClient.decodeInspectResponse(Data(body.utf8))
}

@Suite("Native inspector property popover model")
struct NativePropertyTests {

    @Test("Local token binding: unbind keeps literal, reset allowed, Change Token title")
    func localBound() throws {
        let node = try inspected()
        let info = CssPropertyInfo(node: node, property: "color")
        #expect(info.provenance == .variable)
        #expect(info.canReset)
        #expect(info.unbindLiteral == .hexColor("#fff"))
        #expect(info.bindActionTitle == "Change Token…")
        #expect(info.labelHelp(optionClickResets: true) == "Click for details, Option-click to reset")
        #expect(info.labelHelp(optionClickResets: false) == "Click for details")
    }

    @Test("Layer rows list winning first with origin, file, variant and baseline fidelity")
    func layerRows() throws {
        let rows = CssPropertyInfo.layerRows(try inspected(), property: "color")
        #expect(rows.map(\.value) == ["#fff", "#f00", "#000"])
        #expect(rows.map(\.isWinning) == [true, false, false])
        #expect(rows[0].origin == "Base style")
        #expect(rows[0].tokenRef == "kt.ink")
        #expect(rows[0].status == nil)
        #expect(rows[0].fidelity == nil)
        #expect(rows[1].file == "ui/card.pc")
        #expect(rows[1].variantCombo == ["hover"])
        #expect(rows[1].status == "shadowed")
        #expect(rows[2].origin == "Platform default")
        #expect(rows[2].fidelity == "baseline")
    }

    @Test("Platform default is neutral and not resettable; unbound shows Bind Token")
    func platformDefault() throws {
        let node = try inspected()
        let info = CssPropertyInfo(node: node, property: "font-family")
        #expect(info.provenance == .default)
        #expect(!info.canReset)
        #expect(info.unbindLiteral == nil)
        #expect(info.bindActionTitle == "Bind Token…")
        #expect(info.labelHelp(optionClickResets: true) == "Click for details")
        #expect(CssPropertyInfo.layerRows(node, property: "margin").isEmpty)
    }
}
