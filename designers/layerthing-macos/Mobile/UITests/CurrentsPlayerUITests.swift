import XCTest

/// The real Currents player on the simulator: Metal canvas, the four native rotary knobs, the preset menu,
/// Stir / Calm and artwork taps, and the on-device benchmark (a full run, and one cancelled by Stir / Calm).
/// `nonisolated` keeps XCTestCase's initializers and `setUp` at their declared isolation under the
/// target's MainActor default; the tests and their XCUIElement helpers opt in with `@MainActor`.
nonisolated final class CurrentsPlayerUITests: XCTestCase {
    private let timeout: TimeInterval = 20
    private let benchmarkTimeout: TimeInterval = 90

    /// The dials with knobs, in display order.
    private static let knobIDs = ["flow", "wake", "lines", "ballSize"]
    /// What each knob shows (its step's decimals) under each preset. Presets set only wake and lines;
    /// flow and ball size stay at the look's defaults.
    private static let classic = ["flow": "31", "wake": "0.180", "lines": "118", "ballSize": "0.086"]
    private static let cyanWake = ["flow": "31", "wake": "0.210", "lines": "132", "ballSize": "0.086"]
    private static let amberDusk = ["flow": "31", "wake": "0.160", "lines": "96", "ballSize": "0.086"]

    override func setUp() {
        continueAfterFailure = false
    }

    // MARK: - Tests

    @MainActor func testBenchmarkRunsThenStirCancelsARunAndArtworkTapStillWorks() throws {
        let app = launch()
        let canvas = element(app, "player.canvas")
        attach(app, name: "Currents iOS Classic")

        // A full run at the stock preset, before any adjustment.
        let runBenchmark = app.buttons["run-benchmark"]
        let result = element(app, "benchmark-result")
        XCTAssertTrue(runBenchmark.waitForExistence(timeout: timeout), "No run-benchmark button.")
        XCTAssertTrue(result.waitForExistence(timeout: timeout), "No benchmark-result label.")
        runBenchmark.tap()
        XCTAssertTrue(wait(result, timeout: benchmarkTimeout) { $0.localizedCaseInsensitiveContains("fps") },
                      "Benchmark result never mentioned FPS: '\(Self.text(of: result))'.")
        attach(app, name: "Currents iOS benchmark")

        // A second run, cancelled by Stir / Calm: the trigger changes every frame, so nothing is recorded.
        XCTAssertTrue(wait(canvas, toSay: "Stirred"), "Canvas should start Stirred, not '\(Self.text(of: canvas))'.")
        XCTAssertTrue(wait(runBenchmark) { _ in runBenchmark.isEnabled }, "Run benchmark stayed disabled.")
        runBenchmark.tap()
        XCTAssertTrue(wait(result) { $0.hasPrefix("Measuring") || $0.hasPrefix("Warming") || $0.hasPrefix("Sampling") },
                      "The second run never started: '\(Self.text(of: result))'.")
        let stir = app.buttons["stir-calm"]
        XCTAssertTrue(stir.waitForExistence(timeout: timeout), "No Stir / Calm button.")
        stir.tap()
        XCTAssertTrue(wait(result) { $0.hasPrefix("Benchmark cancelled") && $0.contains("the trigger fired") },
                      "Stir / Calm didn't cancel the run: '\(Self.text(of: result))'.")
        XCTAssertTrue(wait(canvas, toSay: "Calm"), "Stir / Calm didn't calm the canvas: '\(Self.text(of: canvas))'.")
        XCTAssertTrue(wait(stir, toSay: "Calm"), "Stir / Calm doesn't show Calm: '\(Self.text(of: stir))'.")
        XCTAssertTrue(wait(runBenchmark) { _ in runBenchmark.isEnabled }, "Run benchmark stayed disabled after the cancel.")
        attach(app, name: "Currents iOS benchmark cancelled by Stir / Calm")

        // The artwork still takes taps: it stirs the water again, then calms it.
        canvas.tap()
        XCTAssertTrue(wait(canvas, toSay: "Stirred"), "Artwork tap didn't stir: '\(Self.text(of: canvas))'.")
        XCTAssertTrue(wait(stir, toSay: "Stirred"), "Stir / Calm doesn't show Stirred: '\(Self.text(of: stir))'.")
        canvas.tap()
        XCTAssertTrue(wait(canvas, toSay: "Calm"), "Second artwork tap didn't calm: '\(Self.text(of: canvas))'.")
    }

    @MainActor func testEachKnobTurnsAloneAndLeavesTheOtherDialsAsShown() throws {
        let app = launch()
        try expectKnobs(app, Self.classic, "Classic on launch")

        for id in Self.knobIDs {
            let before = try shownKnobs(app)
            try turnUp(app, knob: id)
            let after = try shownKnobs(app)
            for other in Self.knobIDs where other != id {
                XCTAssertEqual(after[other], before[other], "Turning \(id) changed \(other).")
            }
            attach(app, name: "Currents iOS after turning \(id)")
        }
        let turned = try shownKnobs(app)
        for id in Self.knobIDs {
            XCTAssertNotEqual(turned[id], Self.classic[id], "\(id) should show its turned value.")
        }
    }

    @MainActor func testPresetMenuSwitchesPresetsAndATurnKeepsTheOtherDials() throws {
        let app = launch()
        let presets = app.buttons["player.presets"]
        XCTAssertTrue(presets.waitForExistence(timeout: timeout), "No preset button.")
        XCTAssertTrue(wait(presets, toSay: "Currents Classic"), "Preset should start at Currents Classic, not '\(Self.text(of: presets))'.")
        try expectKnobs(app, Self.classic, "Classic on launch")

        try choosePreset(app, "Cyan Wake")
        try expectKnobs(app, Self.cyanWake, "Cyan Wake")
        attach(app, name: "Currents iOS Cyan Wake")

        // Turning flow by hand changes flow alone; the preset's wake and lines and the default ball size stay.
        try turnUp(app, knob: "flow")
        let turned = try shownKnobs(app)
        XCTAssertNotEqual(turned["flow"], Self.cyanWake["flow"])
        for id in ["wake", "lines", "ballSize"] {
            XCTAssertEqual(turned[id], Self.cyanWake[id], "Turning flow changed \(id).")
        }
        XCTAssertEqual(Self.text(of: presets), "Cyan Wake", "A turn doesn't change the chosen preset.")

        // A preset sets every dial from itself, including the one turned by hand.
        try choosePreset(app, "Amber Dusk")
        try expectKnobs(app, Self.amberDusk, "Amber Dusk")
        attach(app, name: "Currents iOS Amber Dusk")

        try choosePreset(app, "Currents Classic")
        try expectKnobs(app, Self.classic, "back to Classic")
    }

    // MARK: - Steps

    @MainActor private func launch() -> XCUIApplication {
        let app = XCUIApplication()
        app.launch()
        XCTAssertTrue(element(app, "player.canvas").waitForExistence(timeout: timeout), "The Metal canvas never appeared.")
        for id in Self.knobIDs {
            XCTAssertTrue(knob(app, id).waitForExistence(timeout: timeout), "The \(id) knob never appeared.")
        }
        return app
    }

    /// Opens the preset button's UIKit menu, picks `name`, and waits for the button to show it.
    @MainActor private func choosePreset(_ app: XCUIApplication, _ name: String) throws {
        let presets = app.buttons["player.presets"]
        XCTAssertTrue(presets.waitForExistence(timeout: timeout), "No preset button.")
        presets.tap()
        let item = app.buttons[name].firstMatch
        XCTAssertTrue(item.waitForExistence(timeout: timeout), "The preset menu has no '\(name)' item.")
        item.tap()
        XCTAssertTrue(wait(presets, toSay: name), "The preset button shows '\(Self.text(of: presets))', not '\(name)'.")
    }

    /// Drags a knob up from its middle (the vertical slide; up raises) and waits for its value to change.
    @MainActor private func turnUp(_ app: XCUIApplication, knob id: String) throws {
        let element = knob(app, id)
        // A plain tap scrolls the knob into view and changes nothing (a press without movement).
        element.tap()
        let before = Self.text(of: element)
        let start = element.coordinate(withNormalizedOffset: CGVector(dx: 0.5, dy: 0.5))
        // One knob-height is half the range: enough to move every dial off its preset value.
        start.press(forDuration: 0.1, thenDragTo: start.withOffset(CGVector(dx: 0, dy: -element.frame.height)))
        XCTAssertTrue(wait(element) { $0 != before }, "The \(id) knob stayed at \(before) after dragging up.")
    }

    @MainActor private func expectKnobs(_ app: XCUIApplication, _ expected: [String: String], _ when: String) throws {
        for id in Self.knobIDs {
            let want = try XCTUnwrap(expected[id])
            let element = knob(app, id)
            XCTAssertTrue(wait(element, toSay: want), "\(when): \(id) shows '\(Self.text(of: element))', not '\(want)'.")
        }
    }

    @MainActor private func shownKnobs(_ app: XCUIApplication) throws -> [String: String] {
        var shown: [String: String] = [:]
        for id in Self.knobIDs {
            let value = knob(app, id).value as? String
            shown[id] = try XCTUnwrap(value, "The \(id) knob has no value.")
        }
        return shown
    }

    // MARK: - Helpers

    @MainActor private func element(_ app: XCUIApplication, _ id: String) -> XCUIElement {
        app.descendants(matching: .any)[id]
    }

    @MainActor private func knob(_ app: XCUIApplication, _ id: String) -> XCUIElement {
        element(app, "knob-\(id)")
    }

    @MainActor private func wait(_ element: XCUIElement, toSay value: String) -> Bool {
        wait(element) { $0 == value }
    }

    @MainActor private func wait(_ element: XCUIElement, timeout: TimeInterval? = nil,
                                 until test: @escaping (String) -> Bool) -> Bool {
        let predicate = NSPredicate { object, _ in
            (object as? XCUIElement).map { test(Self.text(of: $0)) } ?? false
        }
        return XCTWaiter().wait(for: [expectation(for: predicate, evaluatedWith: element)],
                                timeout: timeout ?? self.timeout) == .completed
    }

    @MainActor private func attach(_ app: XCUIApplication, name: String) {
        let attachment = XCTAttachment(screenshot: app.screenshot())
        attachment.name = name
        attachment.lifetime = .keepAlways
        add(attachment)
    }

    /// The accessibility value when there is one, else the label.
    @MainActor private static func text(of element: XCUIElement) -> String {
        if let value = element.value as? String, !value.isEmpty { return value }
        return element.label
    }
}
