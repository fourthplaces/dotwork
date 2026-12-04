import XCTest

/// Smoke test of the real Currents player on the simulator: Metal canvas, native rotary knob,
/// tap-to-calm/stir, and the on-device benchmark. The benchmark runs first so it measures the stock preset.
/// `nonisolated` keeps XCTestCase's initializers and `setUp` at their declared isolation under the
/// target's MainActor default; the test and its XCUIElement helpers opt in with `@MainActor`.
nonisolated final class CurrentsPlayerUITests: XCTestCase {
    private let timeout: TimeInterval = 20
    private let benchmarkTimeout: TimeInterval = 90

    override func setUp() {
        continueAfterFailure = false
    }

    @MainActor func testCurrentsPlayerKnobTapAndBenchmark() throws {
        let app = XCUIApplication()
        app.launch()

        let canvas = app.descendants(matching: .any)["player.canvas"]
        let knob = app.descendants(matching: .any)["knob-flow"]
        XCTAssertTrue(canvas.waitForExistence(timeout: timeout), "The Metal canvas never appeared.")
        XCTAssertTrue(knob.waitForExistence(timeout: timeout), "The flow knob never appeared.")
        attach(app, name: "Currents iOS Classic")

        // Benchmark at the stock preset, before any adjustment.
        let runBenchmark = app.descendants(matching: .any)["run-benchmark"]
        XCTAssertTrue(runBenchmark.waitForExistence(timeout: timeout), "No run-benchmark control.")
        runBenchmark.tap()
        let result = app.descendants(matching: .any)["benchmark-result"]
        XCTAssertTrue(result.waitForExistence(timeout: timeout), "No benchmark-result label.")
        let hasFPS = NSPredicate { object, _ in
            guard let element = object as? XCUIElement else { return false }
            return Self.text(of: element).localizedCaseInsensitiveContains("fps")
        }
        let fpsShown = expectation(for: hasFPS, evaluatedWith: result)
        XCTAssertEqual(XCTWaiter().wait(for: [fpsShown], timeout: benchmarkTimeout), .completed,
                       "Benchmark result never mentioned FPS: '\(Self.text(of: result))'.")
        attach(app, name: "Currents iOS benchmark")

        // Drag the knob upward by a good share of the window height and expect its number to change.
        let before = try XCTUnwrap(Self.number(in: knob), "Knob value isn't numeric: \(String(describing: knob.value))")
        let start = knob.coordinate(withNormalizedOffset: CGVector(dx: 0.5, dy: 0.5))
        let lift = max(knob.frame.height * 2, app.frame.height * 0.25)
        start.press(forDuration: 0.1, thenDragTo: start.withOffset(CGVector(dx: 0, dy: -lift)))
        let changed = NSPredicate { object, _ in
            guard let element = object as? XCUIElement, let now = Self.number(in: element) else { return false }
            return abs(now - before) > 1e-6
        }
        XCTAssertEqual(XCTWaiter().wait(for: [expectation(for: changed, evaluatedWith: knob)], timeout: timeout),
                       .completed, "Knob value stayed at \(before) after dragging up.")
        attach(app, name: "Currents iOS after flow adjustment")

        // Tapping the canvas calms the water, tapping again stirs it.
        XCTAssertTrue(wait(canvas, toSay: "Stirred"), "Canvas should start Stirred, not '\(Self.text(of: canvas))'.")
        canvas.tap()
        XCTAssertTrue(wait(canvas, toSay: "Calm"), "Tap didn't calm the canvas: '\(Self.text(of: canvas))'.")
        canvas.tap()
        XCTAssertTrue(wait(canvas, toSay: "Stirred"), "Second tap didn't stir: '\(Self.text(of: canvas))'.")
    }

    // MARK: - Helpers

    @MainActor private func wait(_ element: XCUIElement, toSay value: String) -> Bool {
        let predicate = NSPredicate { object, _ in
            (object as? XCUIElement).map { Self.text(of: $0) == value } ?? false
        }
        return XCTWaiter().wait(for: [expectation(for: predicate, evaluatedWith: element)], timeout: timeout) == .completed
    }

    @MainActor private func attach(_ app: XCUIApplication, name: String) {
        let attachment = XCTAttachment(screenshot: app.screenshot())
        attachment.name = name
        attachment.lifetime = .keepAlways
        add(attachment)
    }

    @MainActor private static func text(of element: XCUIElement) -> String {
        if let value = element.value as? String, !value.isEmpty { return value }
        return element.label
    }

    /// First number in the element's accessibility value (e.g. "0.6" or "60 %").
    @MainActor private static func number(in element: XCUIElement) -> Double? {
        if let number = element.value as? NSNumber { return number.doubleValue }
        guard let string = element.value as? String,
              let range = string.range(of: #"-?\d+(\.\d+)?"#, options: .regularExpression) else { return nil }
        return Double(string[range])
    }
}
