import XCTest
@testable import DotworkDesigner

final class NativeBoxSidesTests: XCTestCase {
    private func sides(_ json: String, property: String = "padding") throws -> NativeBoxSides {
        let value = try JSONDecoder().decode(PcJSONValue.self, from: Data(json.utf8))
        return try XCTUnwrap(NativeBoxSides.parse(property: property, json: value))
    }

    private func display(_ s: NativeBoxSides) -> [String] {
        NativeBoxEdge.allCases.map { s.display($0) }
    }

    // MARK: Reading — never shows JSON

    func testStructuredAxisJSONShowsPerSideValues() throws {
        let s = try sides(#"{"x":12,"y":7}"#)
        XCTAssertEqual(display(s), ["7", "12", "7", "12"])
        XCTAssertEqual(s.shape, .axisMap)
    }

    func testActiveStyleJSONStringIsDecodedNotDisplayedRaw() {
        let node = PcInspectedNodeSnapshot(virtId: "v", name: "n", activeStyles: ["padding": #"{"x":12,"y":7}"#])
        let s = NativeBoxSides.resolve(property: "padding", node: node)
        XCTAssertEqual(display(s), ["7", "12", "7", "12"])
        XCTAssertFalse(display(s).contains { $0.contains("{") })
    }

    func testMeasurementObjectAndNumber() throws {
        XCTAssertEqual(display(try sides(#"{"value":8,"unit":"px"}"#)), ["8px", "8px", "8px", "8px"])
        XCTAssertEqual(display(try sides("4")), ["4", "4", "4", "4"])
    }

    func testExplicitSideKeysOverrideAxisKeysRegardlessOfOrder() throws {
        let s = try XCTUnwrap(NativeBoxSides.parse(property: "padding", source: "{ left: 2px, x: 10px, y: 4px }"))
        XCTAssertEqual(display(s), ["4px", "10px", "4px", "2px"])
        XCTAssertEqual(s.shape, .sideMap)
    }

    func testPaperclipMapSourceWithTokens() throws {
        let s = try XCTUnwrap(NativeBoxSides.parse(property: "padding", source: "{ x: kt.space6, y: kt.space5 }"))
        XCTAssertEqual(display(s), ["kt.space5", "kt.space6", "kt.space5", "kt.space6"])
    }

    func testCssShorthandExpansion() throws {
        let one = try XCTUnwrap(NativeBoxSides.parse(property: "margin", source: "8px"))
        XCTAssertEqual(display(one), ["8px", "8px", "8px", "8px"])
        let two = try XCTUnwrap(NativeBoxSides.parse(property: "margin", source: "8px 4px"))
        XCTAssertEqual(display(two), ["8px", "4px", "8px", "4px"])
        let three = try XCTUnwrap(NativeBoxSides.parse(property: "margin", source: "1px 2px 3px"))
        XCTAssertEqual(display(three), ["1px", "2px", "3px", "2px"])
        let four = try XCTUnwrap(NativeBoxSides.parse(property: "margin", source: "1px calc(2px + 1em) 3px 4px"))
        XCTAssertEqual(display(four), ["1px", "calc(2px + 1em)", "3px", "4px"])
        XCTAssertNil(NativeBoxSides.parse(property: "margin", source: "1px 2px 3px 4px 5px"))
    }

    func testExplicitSidePropertiesOverrideShorthand() {
        let node = PcInspectedNodeSnapshot(
            virtId: "v",
            name: "n",
            activeStyles: ["padding": "8px", "padding-left": "20px", "paddingTop": "kt.space2"]
        )
        let s = NativeBoxSides.resolve(property: "padding", node: node)
        XCTAssertEqual(display(s), ["kt.space2", "8px", "8px", "20px"])
        XCTAssertEqual(s.explicitProperties[.left], "padding-left")
        XCTAssertEqual(s.explicitProperties[.top], "paddingTop")
    }

    // MARK: Writing — only the touched side changes

    func testEditingAxisMapSideKeepsOtherSidesAndBecomesSideMap() throws {
        let s = try sides(#"{"x":12,"y":7}"#)
        let out = s.assignments(setting: .left, to: .measurement(value: 3, unit: "px"))
        XCTAssertEqual(out, [NativePcStyleAssignment(property: "padding", value: .map([
            PcExprMapEntry("top", .number(7)),
            PcExprMapEntry("right", .number(12)),
            PcExprMapEntry("bottom", .number(7)),
            PcExprMapEntry("left", .measurement(value: 3, unit: "px")),
        ]))])
    }

    func testSymmetricAxisEditStaysAxisMap() throws {
        var s = try sides(#"{"x":12,"y":7}"#)
        s.base[.right] = .number(5)
        let out = s.assignments(setting: .left, to: .number(5))
        XCTAssertEqual(out.first?.value, .map([PcExprMapEntry("x", .number(5)), PcExprMapEntry("y", .number(7))]))
    }

    func testShorthandEditPreservesUnitsAndTokens() throws {
        let s = try XCTUnwrap(NativeBoxSides.parse(property: "margin", source: "8px kt.space4"))
        let out = s.assignments(setting: .top, to: .measurement(value: 2, unit: "rem"))
        XCTAssertEqual(out.first?.property, "margin")
        XCTAssertEqual(out.first?.value, .spaced([
            .measurement(value: 2, unit: "rem"),
            .reference(["kt", "space4"]),
            .measurement(value: 8, unit: "px"),
        ]))
    }

    func testShorthandEditCompressesToThreeValues() throws {
        let s = try XCTUnwrap(NativeBoxSides.parse(property: "margin", source: "8px 4px"))
        let out = s.assignments(setting: .top, to: .measurement(value: 4, unit: "px"))
        XCTAssertEqual(out, [NativePcStyleAssignment(property: "margin", value: .spaced([
            .measurement(value: 4, unit: "px"),
            .measurement(value: 4, unit: "px"),
            .measurement(value: 8, unit: "px"),
        ]))])
    }

    func testEditThatMakesAllSidesEqualCollapsesToSingleValue() throws {
        let s = try XCTUnwrap(NativeBoxSides.parse(property: "margin", source: "4px 4px 8px"))
        let out = s.assignments(setting: .bottom, to: .measurement(value: 4, unit: "px"))
        XCTAssertEqual(out, [NativePcStyleAssignment(property: "margin", value: .measurement(value: 4, unit: "px"))])
    }

    // MARK: Authored tokens + live evaluated values

    private func tokenNode() -> PcInspectedNodeSnapshot {
        PcInspectedNodeSnapshot(
            virtId: "V1ChatStrip",
            name: "V1ChatStrip",
            activeStyles: ["padding": #"{"x":12,"y":7}"#],
            authoredStyles: ["padding": "{ x: theme.spacing04, y: theme.spacing02 }"]
        )
    }

    func testAuthoredTokenMapRestsOnResolvedScalarsAndEditsAuthoredText() {
        let s = NativeBoxSides.resolve(property: "padding", node: tokenNode())
        XCTAssertEqual(NativeBoxEdge.allCases.map { s.restingDisplay($0) }, ["7", "12", "7", "12"])
        XCTAssertEqual(display(s), ["theme.spacing02", "theme.spacing04", "theme.spacing02", "theme.spacing04"])
        XCTAssertEqual(s[.left], .reference(["theme", "spacing04"]))
    }

    func testEditingOppositeSidePreservesBareReferences() {
        let s = NativeBoxSides.resolve(property: "padding", node: tokenNode())
        let out = s.assignments(setting: .top, to: .px(3))
        XCTAssertEqual(out, [NativePcStyleAssignment(property: "padding", value: .map([
            PcExprMapEntry("top", .px(3)),
            PcExprMapEntry("right", .reference(["theme", "spacing04"])),
            PcExprMapEntry("bottom", .reference(["theme", "spacing02"])),
            PcExprMapEntry("left", .reference(["theme", "spacing04"])),
        ]))])
    }

    func testVarSyntaxStaysVar() throws {
        let s = try XCTUnwrap(NativeBoxSides.parse(property: "padding", source: "{ x: var(kt.space4), y: 2px }"))
        let out = s.assignments(setting: .top, to: .px(1))
        XCTAssertEqual(out.first?.value, .map([
            PcExprMapEntry("top", .px(1)),
            PcExprMapEntry("right", .variable(["kt", "space4"])),
            PcExprMapEntry("bottom", .px(2)),
            PcExprMapEntry("left", .variable(["kt", "space4"])),
        ]))
    }

    func testExplicitSideResolvedDisplayWinsOverShorthandLiveValue() {
        let node = PcInspectedNodeSnapshot(
            virtId: "v",
            name: "n",
            activeStyles: ["padding": #"{"x":12,"y":7}"#, "padding-left": "20px"],
            authoredStyles: ["padding": "{ x: theme.spacing04, y: theme.spacing02 }"]
        )
        let s = NativeBoxSides.resolve(property: "padding", node: node)
        XCTAssertEqual(s.restingDisplay(.left), "20px")
        XCTAssertEqual(s.restingDisplay(.right), "12")
    }

    func testEditingExplicitSideWritesThatPropertyOnly() {
        let node = PcInspectedNodeSnapshot(virtId: "v", name: "n", activeStyles: ["padding": "8px", "padding-left": "20px"])
        let s = NativeBoxSides.resolve(property: "padding", node: node)
        XCTAssertEqual(
            s.assignments(setting: .left, to: .number(1)),
            [NativePcStyleAssignment(property: "padding-left", value: .number(1))]
        )
        XCTAssertEqual(
            s.assignments(setting: .right, to: .number(1)).first?.value,
            .spaced([
                .measurement(value: 8, unit: "px"),
                .number(1),
                .measurement(value: 8, unit: "px"),
                .measurement(value: 8, unit: "px"),
            ])
        )
    }

    func testEmptyNodeEditsFromZeroShorthand() {
        let node = PcInspectedNodeSnapshot(virtId: "v", name: "n")
        let s = NativeBoxSides.resolve(property: "margin", node: node)
        XCTAssertEqual(display(s), ["", "", "", ""])
        XCTAssertEqual(
            s.assignments(setting: .bottom, to: .px(6)).first?.value,
            .spaced([.number(0), .number(0), .px(6)])
        )
    }
}
