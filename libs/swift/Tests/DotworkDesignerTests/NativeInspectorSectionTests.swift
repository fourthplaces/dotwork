import XCTest
@testable import DotworkDesigner

final class NativeInspectorSectionTests: XCTestCase {
    private func node(
        _ id: String = "v",
        styles: [String: String] = [:],
        authored: [String: String] = [:]
    ) -> PcInspectedNodeSnapshot {
        PcInspectedNodeSnapshot(virtId: id, name: id, activeStyles: styles, authoredStyles: authored)
    }

    private func section(_ key: CssInspectorSection.Key) throws -> CssInspectorSection {
        try XCTUnwrap(CssInspectorSection.all.first { $0.key == key })
    }

    private func layoutProps(_ n: PcInspectedNodeSnapshot) throws -> [String] {
        try section(.layout).visibleFields(for: n).map(\.property)
    }

    // MARK: Catalogue order (Web htmlStyleSchema parity)

    func testSectionOrderMatchesWeb() {
        XCTAssertEqual(
            CssInspectorSection.all.map(\.key),
            [.layout, .spacing, .size, .position, .typography, .fill, .border, .effects, .flexChild]
        )
    }

    func testEveryLegacyPropertyStillReachable() {
        let props = Set(CssInspectorSection.all.flatMap { $0.fields.map(\.property) })
        for p in ["display", "flex-direction", "flex-wrap", "gap", "flex-grow", "flex-shrink", "flex-basis",
                  "align-self", "order", "width", "height", "min-width", "max-width", "min-height", "max-height",
                  "position", "top", "right", "bottom", "left", "z-index", "overflow", "background", "opacity",
                  "border-radius", "border-width", "border-style", "border-color", "box-shadow", "font-family",
                  "font-size", "font-weight", "line-height", "letter-spacing", "color", "text-align",
                  "text-transform", "white-space"] {
            XCTAssertTrue(props.contains(p), p)
        }
        XCTAssertTrue(CssInspectorSection.all.contains { $0.showsBoxModel })
    }

    // MARK: Layout progressive disclosure

    func testBlockShowsDisplayOnly() throws {
        XCTAssertEqual(try layoutProps(node()), ["display"])
        XCTAssertNil(try section(.layout).alignGridInsertionIndex(for: node()))
    }

    func testFlexShowsDirectionMatrixAlignJustifyWrapGap() throws {
        let n = node(styles: ["display": "flex"])
        XCTAssertEqual(try layoutProps(n),
                       ["display", "flex-direction", "align-items", "justify-content", "flex-wrap", "gap"])
        XCTAssertEqual(try section(.layout).alignGridInsertionIndex(for: n), 2, "matrix sits right after Direction")
    }

    func testInlineFlexNormalisesToFlex() throws {
        XCTAssertEqual(CssDisplayMode(display: "inline-flex"), .flex)
        XCTAssertEqual(CssDisplayMode(display: "inline-grid"), .grid)
        XCTAssertEqual(CssDisplayMode(display: ""), .block)
        XCTAssertTrue(try layoutProps(node(styles: ["display": "inline-flex"])).contains("flex-direction"))
    }

    func testSwitchingFlexToGridSwapsFields() throws {
        let grid = node(styles: ["display": "grid", "flex-direction": "column", "flex-wrap": "wrap"])
        XCTAssertEqual(try layoutProps(grid), ["display", "grid-template-columns", "grid-template-rows", "gap"])
        XCTAssertNil(try section(.layout).alignGridInsertionIndex(for: grid))
    }

    // MARK: Position

    func testStaticPositionHidesOffsetsAndCollapses() throws {
        let s = try section(.position)
        for n in [node(), node(styles: ["position": "static"])] {
            XCTAssertEqual(s.visibleFields(for: n).map(\.property), ["position"])
            XCTAssertFalse(s.defaultExpanded(for: n))
        }
    }

    func testAbsolutePositionShowsOffsetsAndExpands() throws {
        let s = try section(.position)
        let n = node(styles: ["position": "absolute"])
        XCTAssertEqual(s.visibleFields(for: n).map(\.property),
                       ["position", "top", "right", "bottom", "left", "z-index"])
        XCTAssertTrue(s.defaultExpanded(for: n))
    }

    // MARK: Default disclosure

    func testCoreSectionsExpandedOptionalSectionsCollapsedWhenInactive() throws {
        let n = node()
        for key: CssInspectorSection.Key in [.layout, .spacing, .size, .typography, .fill] {
            XCTAssertTrue(try section(key).defaultExpanded(for: n), key.rawValue)
        }
        for key: CssInspectorSection.Key in [.position, .border, .effects, .flexChild] {
            XCTAssertFalse(try section(key).defaultExpanded(for: n), key.rawValue)
        }
    }

    func testBorderEffectsAndFlexChildExpandWhenActive() throws {
        XCTAssertTrue(try section(.border).defaultExpanded(for: node(styles: ["border-width": "1px", "border-style": "solid"])))
        XCTAssertFalse(try section(.border).defaultExpanded(for: node(styles: ["border-width": "0px", "border-style": "solid"])))
        XCTAssertTrue(try section(.border).defaultExpanded(for: node(authored: ["border-color": "red"])))
        XCTAssertTrue(try section(.effects).defaultExpanded(for: node(styles: ["box-shadow": "0 1px 2px black"])))
        XCTAssertFalse(try section(.effects).defaultExpanded(for: node(styles: ["box-shadow": "none"])))
        XCTAssertTrue(try section(.flexChild).defaultExpanded(for: node(authored: ["flex-grow": "1"])))
    }

    // MARK: Per-selection toggles

    func testTogglesSurviveRevisionsAndResetOnNewSelection() {
        var state = InspectorDisclosureState()
        XCTAssertTrue(state.isExpanded(.layout, selection: "a", default: true))
        state.toggle(.layout, selection: "a", default: true)
        XCTAssertFalse(state.isExpanded(.layout, selection: "a", default: true), "revision of same node keeps toggle")
        XCTAssertTrue(state.isExpanded(.layout, selection: "b", default: true), "other selection uses defaults")

        state.toggle(.computed, selection: "b", default: false)
        XCTAssertTrue(state.isExpanded(.computed, selection: "b", default: false))
        XCTAssertTrue(state.isExpanded(.layout, selection: "b", default: true), "old selection overrides dropped")
        XCTAssertTrue(state.isExpanded(.layout, selection: "a", default: true))
    }

    func testDefaultChangeAppliesWhenUserHasNotToggled() {
        var state = InspectorDisclosureState()
        state.toggle(.layout, selection: "a", default: true)
        // Node switches to `position: absolute` → Position default flips; untouched key follows it.
        XCTAssertTrue(state.isExpanded(.position, selection: "a", default: true))
        XCTAssertFalse(state.isExpanded(.position, selection: "a", default: false))
    }
}
