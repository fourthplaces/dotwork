import LayerThingEngine
import Metal
import UIKit
import XCTest

/// The player's own code against the bundled Currents demo: the presets, the tap/stir states and one
/// frame drawn through `MetalLookPipeline`. Runs on the iOS simulator with no host app.
/// The class is `nonisolated` so XCTestCase's initializers keep their isolation under the target's
/// MainActor default; tests that touch the player's main-actor types opt in with `@MainActor`.
nonisolated final class PlayerTests: XCTestCase {
    private var bundle: Bundle { Bundle(for: PlayerTests.self) }

    @MainActor func testLoadsTheDemoWithClassicFirst() throws {
        let demo = try PlayerDemo.load(bundle: bundle)
        XCTAssertEqual(demo.defaultPreset.id, "classic")
        XCTAssertEqual(demo.presets.map(\.id), ["classic", "cyan-wake", "amber-dusk"])
        XCTAssertEqual(demo.defaultPreset.aspect, 1)
        XCTAssertTrue(demo.source.contains("look_main"), "The Metal source should define look_main.")
    }

    @MainActor func testTapCalmsThenStirsTheWater() throws {
        let demo = try PlayerDemo.load(bundle: bundle)
        var playback = LookPlayback(look: demo.look, dials: demo.defaultPreset.dials)
        XCTAssertEqual(playback.trigger?.id, "tap")

        let start = playback.frame(at: 0)
        XCTAssertEqual(start.state("water"), "stirred")
        XCTAssertEqual(start.number("stir"), 1)
        XCTAssertTrue(start.isResting)
        XCTAssertFalse(playback.frame(at: 0.5).fresh, "A resting look keeps its values until something changes.")

        XCTAssertTrue(playback.tap(at: 1))
        XCTAssertEqual(playback.seconds(at: 1.25), 0.25, accuracy: 1e-9)
        let halfway = playback.frame(at: 1.8)
        XCTAssertEqual(halfway.state("water"), "calm")
        XCTAssertFalse(halfway.isResting)
        let stir = try XCTUnwrap(halfway.number("stir"))
        XCTAssertTrue(stir > 0 && stir < 1, "Stir should be on its way down, not \(stir).")

        let calm = playback.frame(at: 2.7)
        XCTAssertEqual(calm.state("water"), "calm")
        XCTAssertEqual(calm.number("stir"), 0)
        XCTAssertTrue(calm.isResting)
        XCTAssertEqual(playback.describe(calm), "Calm")

        playback.tap(at: 5)
        let stirred = playback.frame(at: 7.5)
        XCTAssertEqual(stirred.state("water"), "stirred")
        XCTAssertEqual(stirred.number("stir"), 1)
    }

    @MainActor func testAPresetChangesDialsButKeepsTheState() throws {
        let demo = try PlayerDemo.load(bundle: bundle)
        var playback = LookPlayback(look: demo.look, dials: demo.defaultPreset.dials)
        playback.tap(at: 0)
        _ = playback.frame(at: 3)
        playback.use(dials: demo.preset("cyan-wake").dials)
        let frame = playback.frame(at: 3.1)
        XCTAssertTrue(frame.fresh)
        XCTAssertEqual(frame.state("water"), "calm")
        XCTAssertEqual(frame.values["ink"]?.string, "#a3d5ea")
        XCTAssertEqual(frame.number("lines"), 132)
    }

    @MainActor func testManualFlowChangesTheRenderedValueAndKeepsPresetAndState() throws {
        let demo = try PlayerDemo.load(bundle: bundle)
        var playback = LookPlayback(look: demo.look, dials: demo.preset("cyan-wake").dials)
        playback.tap(at: 0)
        let calm = playback.frame(at: 3)
        XCTAssertTrue(calm.isResting)
        XCTAssertEqual(calm.state("water"), "calm")
        let before = try XCTUnwrap(calm.number("flow"))

        let target = before == 12 ? 13.0 : 12.0
        let fitted = try XCTUnwrap(playback.set(dial: "flow", to: .number(target))?.number)
        XCTAssertEqual(fitted, target, accuracy: 1e-9)

        let frame = playback.frame(at: 3.1)
        XCTAssertTrue(frame.fresh, "A manual dial drops the kept frame.")
        XCTAssertEqual(try XCTUnwrap(frame.number("flow")), target, accuracy: 1e-9)
        XCTAssertEqual(frame.state("water"), "calm")
        XCTAssertEqual(try XCTUnwrap(frame.number("stir")), 0, accuracy: 1e-9)
        XCTAssertEqual(frame.values["ink"]?.string, "#a3d5ea")
        XCTAssertEqual(try XCTUnwrap(frame.number("lines")), 132, accuracy: 1e-9)

        XCTAssertNil(playback.set(dial: "no-such-dial", to: .number(1)))
    }

    /// Feeds 60 Hz frames from `from` until the benchmark returns text or `limit` frames pass.
    /// Returns the text and the frame index it came on.
    @MainActor private func feed(_ benchmark: CurrentsBenchmark, from start: Double, frames limit: Int,
                      width: Int, height: Int) -> (text: String?, index: Int) {
        for index in 0..<limit {
            if let text = benchmark.frame(at: start + Double(index) / 60, width: width, height: height) {
                return (text, index)
            }
        }
        return (nil, limit)
    }

    @MainActor func testBenchmarkMeasuresSixtyHertzAfterWarmup() throws {
        let benchmark = CurrentsBenchmark()
        benchmark.start()
        XCTAssertTrue(benchmark.isRunning)

        let base = 1_000.0
        // Warm-up alone (just under 1 s) yields nothing.
        XCTAssertNil(feed(benchmark, from: base, frames: 60, width: 1170, height: 2532).text)
        XCTAssertTrue(benchmark.isRunning)
        XCTAssertNil(benchmark.lastResult)

        // Continue the same 60 Hz stream through 5 s of sampling (plus slack).
        var finished: String?
        for index in 60..<(60 * 8) {
            if let text = benchmark.frame(at: base + Double(index) / 60, width: 1170, height: 2532) {
                finished = text
                // 1 s warm-up + 5 s of sampling, to within a frame.
                XCTAssertEqual(Double(index) / 60, 6, accuracy: 2.0 / 60)
                break
            }
        }
        XCTAssertNotNil(finished)
        XCTAssertFalse(benchmark.isRunning)
        let result = try XCTUnwrap(benchmark.lastResult)
        XCTAssertEqual(result.framesPerSecond, 60, accuracy: 0.5)
        XCTAssertEqual(result.sampleSeconds, 5, accuracy: 2.0 / 60)
        XCTAssertEqual(result.frames, 300, accuracy: 2)
        XCTAssertEqual(result.medianIntervalMs, 1000.0 / 60, accuracy: 0.1)
        XCTAssertEqual(result.width, 1170)
        XCTAssertEqual(result.height, 2532)
    }

    @MainActor func testBenchmarkResizeAfterWarmupCancelsWithoutStaleSamples() throws {
        let benchmark = CurrentsBenchmark()
        benchmark.start()
        let base = 50.0
        // 1.5 s at one size: past the warm-up and into sampling.
        XCTAssertNil(feed(benchmark, from: base, frames: 90, width: 800, height: 600).text)
        XCTAssertTrue(benchmark.isRunning)

        let cancelled = benchmark.frame(at: base + 90.0 / 60, width: 600, height: 800)
        XCTAssertNotNil(cancelled, "A resize while sampling ends the run.")
        XCTAssertFalse(benchmark.isRunning)
        XCTAssertNil(benchmark.lastResult, "A cancelled run records nothing.")
        // Frames after a cancel are ignored.
        XCTAssertNil(benchmark.frame(at: base + 91.0 / 60, width: 600, height: 800))

        // A fresh run counts only its own frames, at its own size.
        benchmark.start()
        let rerun = feed(benchmark, from: base + 10, frames: 60 * 8, width: 600, height: 800)
        XCTAssertNotNil(rerun.text)
        let result = try XCTUnwrap(benchmark.lastResult)
        XCTAssertEqual(result.frames, 300, accuracy: 2)
        XCTAssertEqual(result.framesPerSecond, 60, accuracy: 0.5)
        XCTAssertEqual(result.width, 600)
        XCTAssertEqual(result.height, 800)
    }

    /// Feeds 60 Hz frames, reserving a GPU token before each like `draw(in:)`, until sampling ends and the
    /// run waits for GPU times. One duplicate-timestamp frame (not a sample) goes in partway.
    @MainActor private func feedToDrain(_ benchmark: CurrentsBenchmark, from start: Double)
        -> (tokens: [CurrentsBenchmark.GPUToken], duplicate: CurrentsBenchmark.GPUToken?) {
        var tokens: [CurrentsBenchmark.GPUToken] = []
        var duplicate: CurrentsBenchmark.GPUToken?
        for index in 0..<(60 * 8) {
            if let token = benchmark.expectGPU() { tokens.append(token) }
            XCTAssertNil(benchmark.frame(at: start + Double(index) / 60, width: 100, height: 100))
            if index == 120 {
                duplicate = benchmark.expectGPU()
                XCTAssertNil(benchmark.frame(at: start + Double(index) / 60, width: 100, height: 100))
            }
            if benchmark.progress == "Collecting GPU times…" { break }
        }
        return (tokens, duplicate)
    }

    @MainActor func testBenchmarkWaitsForCountedGPUTimesAndCountsOnlySampledFrames() throws {
        let benchmark = CurrentsBenchmark()
        var ended: [String] = []
        benchmark.onEnd = { ended.append($0) }
        benchmark.start(displayMaxFPS: 120, preferredFPS: 60)
        let (tokens, duplicate) = feedToDrain(benchmark, from: 20)
        XCTAssertTrue(benchmark.isRunning, "Sampling is over but the last GPU times are still out.")
        XCTAssertNil(benchmark.lastResult)
        XCTAssertNil(benchmark.expectGPU(), "No new buffers are tracked while draining.")
        XCTAssertNil(benchmark.frame(at: 100, width: 100, height: 100))

        // Warm-up and duplicate-frame buffers report too, but aren't part of the population.
        let last = try XCTUnwrap(tokens.last)
        for token in tokens.dropLast() { benchmark.gpuCompleted(token, seconds: 0.004) }
        benchmark.gpuCompleted(try XCTUnwrap(duplicate), seconds: 0.004)
        XCTAssertTrue(ended.isEmpty, "Still waiting for the last counted frame.")
        // The last counted buffer failed: it's done, but has no time.
        benchmark.gpuCompleted(last, seconds: nil)

        XCTAssertEqual(ended.count, 1)
        XCTAssertFalse(benchmark.isRunning)
        let result = try XCTUnwrap(benchmark.lastResult)
        XCTAssertEqual(result.frames, 300, accuracy: 2)
        XCTAssertEqual(result.gpuSamples, result.frames - 1)
        XCTAssertEqual(try XCTUnwrap(result.gpuMedianMs), 4, accuracy: 1e-9)
        XCTAssertEqual(result.capFPS, 60)
        XCTAssertTrue(ended[0].contains("cap 60 fps: view 60 fps, display 120 Hz"), ended[0])
        // A report after the run ended changes nothing.
        benchmark.gpuCompleted(last, seconds: 0.5)
        XCTAssertEqual(ended.count, 1)
    }

    @MainActor func testBenchmarkDrainIsBoundedAndCancelDropsLateGPUTimes() async throws {
        let benchmark = CurrentsBenchmark()
        benchmark.gpuDrainSeconds = 0.05
        var ended: [String] = []
        let timedOut = expectation(description: "drain deadline")
        benchmark.onEnd = { ended.append($0); timedOut.fulfill() }

        // No buffer ever reports: the run still ends, without GPU numbers.
        benchmark.start()
        _ = feedToDrain(benchmark, from: 50)
        await fulfillment(of: [timedOut], timeout: 2)
        let result = try XCTUnwrap(benchmark.lastResult)
        XCTAssertNil(result.gpuMedianMs)
        XCTAssertEqual(result.gpuSamples, 0)
        XCTAssertFalse(benchmark.isRunning)

        // Cancelled while draining: nothing is recorded, and neither late times nor the deadline report.
        benchmark.start()
        let (tokens, _) = feedToDrain(benchmark, from: 100)
        XCTAssertTrue(benchmark.isRunning)
        XCTAssertNotNil(benchmark.cancel("a dial changed"))
        for token in tokens { benchmark.gpuCompleted(token, seconds: 0.004) }
        try await Task.sleep(for: .milliseconds(150))
        XCTAssertEqual(ended.count, 1)
        XCTAssertEqual(benchmark.lastResult?.sampleSeconds, result.sampleSeconds)
        XCTAssertEqual(benchmark.lastResult?.gpuSamples, 0)
    }

    @MainActor func testBenchmarkCompletesWithoutAnOnEndCallback() async throws {
        let benchmark = CurrentsBenchmark()
        XCTAssertNil(benchmark.onEnd)

        // The last GPU time arrives while draining.
        benchmark.start()
        let (tokens, _) = feedToDrain(benchmark, from: 10)
        XCTAssertTrue(benchmark.isRunning)
        for token in tokens { benchmark.gpuCompleted(token, seconds: 0.004) }
        XCTAssertFalse(benchmark.isRunning, "The run ends even with no one to tell.")
        let gpuResult = try XCTUnwrap(benchmark.lastResult)
        XCTAssertEqual(try XCTUnwrap(gpuResult.gpuMedianMs), 4, accuracy: 1e-9)

        // The drain deadline passes with GPU times still out.
        benchmark.gpuDrainSeconds = 0.05
        benchmark.start()
        _ = feedToDrain(benchmark, from: 100)
        XCTAssertTrue(benchmark.isRunning)
        let deadline = Date().addingTimeInterval(2)
        while benchmark.isRunning, Date() < deadline { try await Task.sleep(for: .milliseconds(10)) }
        XCTAssertFalse(benchmark.isRunning, "The deadline ends the run even with no one to tell.")
        let timedOut = try XCTUnwrap(benchmark.lastResult)
        XCTAssertEqual(timedOut.gpuSamples, 0)
        XCTAssertNil(timedOut.gpuMedianMs)
    }

    /// The cap is the lower of the positive view and display rates; zero, negative and missing rates are
    /// ignored by both the cap and the summary's cap text.
    @MainActor func testBenchmarkCapAndSummaryIgnoreZeroNegativeAndMissingRates() {
        let drawn = "Drawn: 300 frames in 5.00 s = 60.0 fps"
        let cases: [(view: Int?, display: Int?, cap: Int?, line: String)] = [
            (60, 120, 60, drawn + " (cap 60 fps: view 60 fps, display 120 Hz)"),
            (120, 60, 60, drawn + " (cap 60 fps: view 120 fps, display 60 Hz)"),
            (nil, 120, 120, drawn + " (cap 120 fps: display 120 Hz)"),
            (0, 120, 120, drawn + " (cap 120 fps: display 120 Hz)"),
            (-1, 120, 120, drawn + " (cap 120 fps: display 120 Hz)"),
            (30, nil, 30, drawn + " (cap 30 fps: view 30 fps)"),
            (60, 0, 60, drawn + " (cap 60 fps: view 60 fps)"),
            (60, -30, 60, drawn + " (cap 60 fps: view 60 fps)"),
            (nil, nil, nil, drawn),
            (0, -5, nil, drawn),
        ]
        for item in cases {
            let made = CurrentsBenchmark.Result(
                frames: 300, sampleSeconds: 5, framesPerSecond: 60, medianIntervalMs: 16.67, p95IntervalMs: 17,
                worstIntervalMs: 18, width: 1, height: 1, gpuMedianMs: nil, gpuP95Ms: nil, gpuSamples: 0,
                displayMaxFPS: item.display, preferredFPS: item.view)
            let label = "view \(String(describing: item.view)), display \(String(describing: item.display))"
            XCTAssertEqual(made.capFPS, item.cap, label)
            XCTAssertEqual(made.summary.split(separator: "\n").first.map(String.init), item.line, label)
        }
    }

    // MARK: - Controls and the player controller

    @MainActor func testControlsMakeAKnobForEachOfTheFourCurrentsDials() throws {
        let demo = try PlayerDemo.load(bundle: bundle)
        let controls = CurrentsControlsView(specs: demo.look.dials, onValue: { _, _ in }, onTap: {}, onBenchmark: {})
        XCTAssertEqual(CurrentsControlsView.knobIDs, ["flow", "wake", "lines", "ballSize"])
        XCTAssertEqual(Set(controls.knobs.keys), Set(CurrentsControlsView.knobIDs))
        for id in CurrentsControlsView.knobIDs {
            let spec = try XCTUnwrap(demo.look.dials.first(where: { $0.id == id }), id)
            let knob = try XCTUnwrap(controls.knobs[id], id)
            XCTAssertEqual(knob.dialID, id)
            XCTAssertEqual(knob.minimum, spec.min)
            XCTAssertEqual(knob.maximum, spec.max)
            XCTAssertEqual(knob.step, spec.step)
            XCTAssertEqual(knob.defaultValue, spec.default.number)
        }
    }

    @MainActor private func find<T: UIView>(_ id: String, in root: UIView) -> T? {
        if let match = root as? T, root.accessibilityIdentifier == id { return match }
        for sub in root.subviews { if let found: T = find(id, in: sub) { return found } }
        return nil
    }

    /// A player with the test bundle's demo, compiled and on screen.
    @MainActor private func readyPlayer() async throws -> PlayerViewController {
        guard MTLCreateSystemDefaultDevice() != nil else { throw XCTSkip("No Metal device here.") }
        let player = PlayerViewController(bundle: bundle)
        player.loadViewIfNeeded()
        let deadline = Date().addingTimeInterval(30)
        while !player.isReady, Date() < deadline { try await Task.sleep(for: .milliseconds(20)) }
        XCTAssertTrue(player.isReady, "The look should compile.")
        XCTAssertFalse(player.isDrawing, "Nothing draws before the player appears.")
        player.viewWillAppear(false)
        return player
    }

    @MainActor private func benchmarkText(_ player: PlayerViewController) throws -> String {
        let controls = try XCTUnwrap(player.controls)
        let label: UILabel = try XCTUnwrap(find("benchmark-result", in: controls))
        return label.text ?? ""
    }

    @MainActor private func runBenchmark(_ player: PlayerViewController) throws {
        let controls = try XCTUnwrap(player.controls)
        let button: UIButton = try XCTUnwrap(find("run-benchmark", in: controls))
        button.sendActions(for: .primaryActionTriggered)
        XCTAssertTrue(player.benchmark.isRunning)
    }

    /// Sleeps long enough that a running clock would visibly move.
    @MainActor private func pause() async throws { try await Task.sleep(for: .milliseconds(120)) }

    @MainActor func testPlayerDrawsAndRunsItsClockOnlyWhileItsSceneIsActive() async throws {
        let player = try await readyPlayer()
        XCTAssertTrue(player.isDrawing)
        XCTAssertTrue(player.clockIsRunning)

        // Inactive but still showing (Control Center, Notification Center, a call): drawing stops at once,
        // the clock holds and a benchmark ends.
        try runBenchmark(player)
        player.sceneChanged(active: false)
        XCTAssertFalse(player.benchmark.isRunning)
        XCTAssertTrue(try benchmarkText(player).hasPrefix("Benchmark cancelled"))
        XCTAssertFalse(player.isDrawing)
        XCTAssertFalse(player.clockIsRunning)
        let held = player.clockTime
        try await pause()
        XCTAssertEqual(player.clockTime, held, "The clock holds while the scene is inactive.")

        // Active again: drawing and the clock resume from where they held.
        player.sceneChanged(active: true)
        XCTAssertTrue(player.isDrawing)
        XCTAssertTrue(player.clockIsRunning)
        XCTAssertEqual(player.clockTime, held, accuracy: 0.05, "The clock resumes without jumping.")
        try await pause()
        XCTAssertGreaterThan(player.clockTime, held, "The clock runs again once the scene is active.")

        // Background, then foreground: still paused until the scene activates.
        player.sceneChanged(visible: false)
        XCTAssertFalse(player.isDrawing)
        XCTAssertFalse(player.clockIsRunning)
        let backgrounded = player.clockTime
        player.sceneChanged(visible: true)
        XCTAssertFalse(player.isDrawing, "Foreground but not yet active: no drawing.")
        XCTAssertFalse(player.clockIsRunning)
        try await pause()
        XCTAssertEqual(player.clockTime, backgrounded, "The clock holds until the scene activates.")
        player.sceneChanged(active: true)
        XCTAssertTrue(player.isDrawing)
        XCTAssertTrue(player.clockIsRunning)
        try await pause()
        XCTAssertGreaterThan(player.clockTime, backgrounded)

        try runBenchmark(player)
        player.viewDidDisappear(false)
        XCTAssertFalse(player.benchmark.isRunning)
        XCTAssertFalse(player.isDrawing)
        XCTAssertFalse(player.clockIsRunning)
        // The scene coming forward doesn't draw a player that's off screen.
        player.sceneChanged(visible: true)
        XCTAssertFalse(player.isDrawing)
        player.viewWillAppear(false)
        XCTAssertTrue(player.isDrawing)
    }

    @MainActor func testStirButtonFiresTheTriggerAndEndsABenchmark() async throws {
        let player = try await readyPlayer()
        let controls = try XCTUnwrap(player.controls)
        try runBenchmark(player)
        XCTAssertNil(player.playback?.lastTap)

        let stir: UIButton = try XCTUnwrap(find("stir-calm", in: controls))
        stir.sendActions(for: .primaryActionTriggered)
        XCTAssertNotNil(player.playback?.lastTap)
        XCTAssertFalse(player.benchmark.isRunning)
        XCTAssertTrue(try benchmarkText(player).contains("the trigger fired"))
    }

    @MainActor func testPresetsSetTheKnobsAndATurnKeepsEveryOtherDial() async throws {
        let player = try await readyPlayer()
        let controls = try XCTUnwrap(player.controls)
        func shown(_ id: String) throws -> Double { try XCTUnwrap(controls.knobs[id]).value }

        XCTAssertEqual(player.presetID, "classic")
        XCTAssertEqual(try shown("flow"), 31)
        XCTAssertEqual(try shown("wake"), 0.18, accuracy: 1e-9)
        XCTAssertEqual(try shown("lines"), 118)
        XCTAssertEqual(try shown("ballSize"), 0.086, accuracy: 1e-9)

        player.choose("cyan-wake")
        XCTAssertEqual(player.presetID, "cyan-wake")
        XCTAssertEqual(try shown("wake"), 0.21, accuracy: 1e-9)
        XCTAssertEqual(try shown("lines"), 132)
        XCTAssertEqual(try shown("flow"), 31, "The preset doesn't set flow, so it stays at the look's default.")
        XCTAssertEqual(try shown("ballSize"), 0.086, accuracy: 1e-9)

        // Turning flow (as VoiceOver does) changes flow alone.
        try runBenchmark(player)
        let before = try XCTUnwrap(player.playback?.base)
        let flow = try XCTUnwrap(controls.knobs["flow"])
        flow.accessibilityIncrement()
        let after = try XCTUnwrap(player.playback?.base)
        XCTAssertEqual(after["flow"]?.number, flow.value)
        XCTAssertNotEqual(flow.value, 31)
        XCTAssertEqual(after.filter { $0.key != "flow" }, before.filter { $0.key != "flow" })
        XCTAssertEqual(try shown("wake"), 0.21, accuracy: 1e-9)
        XCTAssertEqual(try shown("lines"), 132)
        XCTAssertEqual(try shown("ballSize"), 0.086, accuracy: 1e-9)
        XCTAssertEqual(after["ink"]?.string, "#a3d5ea")
        XCTAssertFalse(player.benchmark.isRunning, "A dial change ends a benchmark.")
    }

    @MainActor func testClockHoldsWhileStopped() {
        var clock = PlayerClock()
        clock.start(now: 10)
        clock.stop(now: 12)
        XCTAssertEqual(clock.time(now: 100), 2)
        clock.start(now: 100)
        XCTAssertEqual(clock.time(now: 101.5), 3.5)
    }

    /// Compiles the bundled look once and draws one Classic frame offscreen.
    @MainActor func testDrawsAClassicFrame() throws {
        guard let device = MTLCreateSystemDefaultDevice(), let queue = device.makeCommandQueue() else {
            throw XCTSkip("No Metal device here.")
        }
        let demo = try PlayerDemo.load(bundle: bundle)
        let pipeline = try MetalLookPipeline.compile(source: demo.source, device: device,
                                                     pixelFormat: PlayerViewController.pixelFormat)
        var playback = LookPlayback(look: demo.look, dials: demo.defaultPreset.dials)
        let frame = playback.frame(at: 1)
        let side = 64
        let descriptor = MTLTextureDescriptor.texture2DDescriptor(pixelFormat: PlayerViewController.pixelFormat,
                                                                  width: side, height: side, mipmapped: false)
        descriptor.usage = [.renderTarget]
        descriptor.storageMode = .shared
        let target = try XCTUnwrap(device.makeTexture(descriptor: descriptor))
        let commands = try XCTUnwrap(queue.makeCommandBuffer())
        try MetalLookPipeline.encode(pipeline: pipeline, target: target, commands: commands, time: 1, seconds: 1,
                                     dials: MetalSource.pack(values: frame.values, specs: demo.look.dials))
        commands.commit()
        commands.waitUntilCompleted()
        XCTAssertNil(commands.error)

        var bytes = [UInt8](repeating: 0, count: side * side * 4)
        target.getBytes(&bytes, bytesPerRow: side * 4, from: MTLRegionMake2D(0, 0, side, side), mipmapLevel: 0)
        var lit = 0
        for pixel in stride(from: 0, to: bytes.count, by: 4) where bytes[pixel] > 8 || bytes[pixel + 1] > 8 || bytes[pixel + 2] > 8 {
            lit += 1
        }
        XCTAssertGreaterThan(lit, side * side / 10, "Most of a Currents frame should be lit, not black.")
    }
}
