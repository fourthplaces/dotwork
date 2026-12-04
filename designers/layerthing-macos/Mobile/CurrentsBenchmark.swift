import Metal
import QuartzCore
import UIKit

// A frame-pacing benchmark for the Currents player: 1 s of warm-up, then 5 s of frames the player
// actually drew, timed on the monotonic media clock (`CACurrentMediaTime`). It reports what it can
// measure honestly: how often frames were drawn against the effective frame-rate cap, the spread of the
// intervals between them, the drawable size, and (when Metal reports it for nearly every counted frame)
// GPU execution time per command buffer. It does not measure display or touch latency.
//
// Use, from the player's view controller:
//
//     let benchmark = CurrentsBenchmark()
//     benchmark.onEnd = { [weak controls] text in controls?.showBenchmark(text) }
//     // Run benchmark tapped:
//     controls.showBenchmark(benchmark.start(displayMaxFPS: screenMax, preferredFPS: view.preferredFramesPerSecond), running: true)
//     // In draw(in:), only when a drawable was obtained, before commit:
//     benchmark.trackGPU(commandBuffer)          // optional
//     commandBuffer.present(drawable); commandBuffer.commit()
//     if let text = benchmark.frame(width: drawable.texture.width, height: drawable.texture.height) {
//         controls.showBenchmark(text)
//     }
//
// Runs end three ways, each reported once: `frame` returns the result (or a cancellation it detected:
// a resize or a stall); `onEnd` gets ends from outside the draw loop (the watchdog, or a result that
// waited for its last GPU times); and `cancel(_:)` returns its own message. The owner cancels when its
// scene leaves the foreground. A cancelled run keeps no samples, and every start begins from nothing, so
// runs are repeatable.
//
// GPU times arrive on Metal's thread after commit, so when sampling ends the last few counted frames
// usually haven't reported yet. The run then waits (at most `gpuDrainSeconds`) for every counted
// frame's buffer to complete or fail before it reports; a buffer that never reports counts as missing.

/// Measures drawn-frame pacing for the Currents player. Main thread only.
@MainActor
final class CurrentsBenchmark {
    /// A finished run's numbers. Times are seconds unless the name says otherwise.
    struct Result: Sendable {
        var frames: Int
        var sampleSeconds: Double
        var framesPerSecond: Double
        var medianIntervalMs: Double
        var p95IntervalMs: Double
        var worstIntervalMs: Double
        var width: Int
        var height: Int
        /// Nil when Metal didn't report a GPU time for at least 80 % of the counted frames.
        var gpuMedianMs: Double?
        var gpuP95Ms: Double?
        var gpuSamples: Int
        var displayMaxFPS: Int?
        /// The view's own frame-rate request (MTKView `preferredFramesPerSecond`).
        var preferredFPS: Int?

        /// The view's request when it's a usable rate (positive), else nil.
        private var viewFPS: Int? { preferredFPS.flatMap { $0 > 0 ? $0 : nil } }
        /// The display's maximum when it's a usable rate (positive), else nil.
        private var displayFPS: Int? { displayMaxFPS.flatMap { $0 > 0 ? $0 : nil } }

        /// The rate frames can't beat: the lower of the view's request and the display's maximum.
        /// Zero or negative rates are ignored, as if missing.
        var capFPS: Int? {
            switch (viewFPS, displayFPS) {
            case let (view?, display?): return min(view, display)
            case let (view?, nil): return view
            case let (nil, display?): return display
            case (nil, nil): return nil
            }
        }

        /// Lines for the controls panel; every number carries its unit.
        var summary: String {
            var cap = ""
            if let capFPS {
                // The same positive rates the cap was taken from, so an ignored rate never shows.
                let parts = [viewFPS.map { "view \($0) fps" }, displayFPS.map { "display \($0) Hz" }].compactMap { $0 }
                cap = " (cap \(capFPS) fps: \(parts.joined(separator: ", ")))"
            }
            var lines = [
                "Drawn: \(frames) frames in \(fixed(sampleSeconds, 2)) s = \(fixed(framesPerSecond, 1)) fps" + cap,
                "Frame interval: median \(fixed(medianIntervalMs, 2)) ms, p95 \(fixed(p95IntervalMs, 2)) ms, worst \(fixed(worstIntervalMs, 2)) ms",
                "Drawable: \(width) × \(height) px",
            ]
            if let gpuMedianMs, let gpuP95Ms {
                lines.append("GPU per frame: median \(fixed(gpuMedianMs, 2)) ms, p95 \(fixed(gpuP95Ms, 2)) ms (\(gpuSamples) of \(frames) frames)")
            } else if gpuSamples > 0 {
                lines.append("GPU per frame: not reported for enough frames (\(gpuSamples) of \(frames))")
            }
            return lines.joined(separator: "\n")
        }
    }

    /// One tracked command buffer: the run it belongs to and its place in that run.
    struct GPUToken: Sendable, Equatable {
        let run: Int
        let index: Int
    }

    static let warmupSeconds: Double = 1
    static let sampleSeconds: Double = 5
    /// A gap this long between drawn frames means drawing paused (a hidden view, a stopped loop), not a slow frame.
    static let stallSeconds: Double = 1
    /// With no frame at all for this long, the watchdog cancels the run.
    static let watchdogSeconds: Double = 2
    /// The longest a finished run waits for its counted frames' GPU times.
    var gpuDrainSeconds: Double = 0.5

    /// Ends that happen outside `frame(...)` and `cancel(_:)`: the watchdog, or a result that waited for GPU times.
    var onEnd: ((String) -> Void)?
    /// The last finished run, for logs or tests.
    private(set) var lastResult: Result?

    private enum Phase {
        case idle
        case warmup(start: CFTimeInterval?)
        case sampling(start: CFTimeInterval)
        /// Sampling is over; the result waits for the counted frames' GPU times.
        case draining(Result)
    }

    private var phase: Phase = .idle
    /// Bumped by every start, cancel and finish, so a late GPU report from an old run is dropped.
    private var generation = 0
    private var lastTimestamp: CFTimeInterval?
    private var lastFrameWallClock: CFTimeInterval = 0
    private var width = 0
    private var height = 0
    private var intervals: [Double] = []
    private var displayMaxFPS: Int?
    private var preferredFPS: Int?
    /// The watchdog while measuring, the drain deadline while draining.
    private var timer: Timer?
    private var nextGPUIndex = 0
    /// The buffer tracked since the last `frame(...)`: it's the next reported frame's.
    private var unclaimedGPU: Int?
    /// Buffers of the frames counted as samples; exactly these make the GPU population.
    private var sampledGPU: Set<Int> = []
    /// Completed buffers: seconds, or NaN for one that failed or reported nonsense.
    private var gpuDone: [Int: Double] = [:]

    var isRunning: Bool {
        if case .idle = phase { return false }
        return true
    }

    private var isMeasuring: Bool {
        switch phase {
        case .warmup, .sampling: return true
        case .idle, .draining: return false
        }
    }

    /// Where a running benchmark is, for progress text; nil when idle.
    var progress: String? {
        switch phase {
        case .idle: return nil
        case .warmup: return "Warming up (1 s)…"
        case .sampling(let start):
            let elapsed = max(0, (lastTimestamp ?? start) - start)
            return "Sampling \(fixed(min(elapsed, Self.sampleSeconds), 1)) of \(fixed(Self.sampleSeconds, 0)) s…"
        case .draining: return "Collecting GPU times…"
        }
    }

    /// Starts a fresh run, dropping any run in progress. Pass the screen's `maximumFramesPerSecond` and the
    /// view's `preferredFramesPerSecond` to report the effective cap beside the result. Returns text to show
    /// while it runs. The player must be drawing continuously, or the watchdog cancels.
    @discardableResult
    func start(displayMaxFPS: Int? = nil, preferredFPS: Int? = nil) -> String {
        reset()
        phase = .warmup(start: nil)
        self.displayMaxFPS = displayMaxFPS
        self.preferredFPS = preferredFPS
        lastFrameWallClock = CACurrentMediaTime()
        schedule(after: 0.5, repeats: true) { $0.checkWatchdog() }
        return "Measuring: 1 s warm-up, then 5 s of drawn frames…"
    }

    /// Call once per frame actually drawn (a drawable was obtained, encoded and committed), with the
    /// drawable's size in pixels. `timestamp` must be on the `CACurrentMediaTime` clock; the default is now.
    /// Returns the result text when the run ends here (finished with every GPU time in, or cancelled by a
    /// resize or stall), otherwise nil. Does nothing unless warming up or sampling.
    func frame(at timestamp: CFTimeInterval = CACurrentMediaTime(), width: Int, height: Int) -> String? {
        guard isMeasuring else { return nil }
        let claimed = unclaimedGPU
        unclaimedGPU = nil
        lastFrameWallClock = CACurrentMediaTime()
        guard width > 0, height > 0, timestamp.isFinite else { return nil }
        // A repeated or out-of-order timestamp isn't a new frame.
        if let last = lastTimestamp, timestamp <= last { return nil }
        let gap = lastTimestamp.map { timestamp - $0 } ?? 0
        let resized = width != self.width || height != self.height

        switch phase {
        case .idle, .draining:
            return nil

        case .warmup(let start):
            lastTimestamp = timestamp
            // The warm-up restarts on its first frame, a resize, or a pause; none of it is counted anyway.
            guard let start, !resized, gap <= Self.stallSeconds else {
                self.width = width
                self.height = height
                phase = .warmup(start: timestamp)
                return nil
            }
            if timestamp - start >= Self.warmupSeconds {
                // This frame opens the sample window; only the intervals after it count.
                phase = .sampling(start: timestamp)
                intervals.removeAll(keepingCapacity: true)
                sampledGPU.removeAll(keepingCapacity: true)
            }
            return nil

        case .sampling(let start):
            if resized {
                return cancel("drawable resized from \(self.width) × \(self.height) px to \(width) × \(height) px")
            }
            if gap > Self.stallSeconds {
                return cancel("drawing paused for \(fixed(gap * 1000, 0)) ms")
            }
            intervals.append(gap)
            if let claimed { sampledGPU.insert(claimed) }
            lastTimestamp = timestamp
            if timestamp - start >= Self.sampleSeconds {
                return finish(sampleSeconds: timestamp - start)
            }
            return nil
        }
    }

    /// Optional: records the GPU execution time of the frame about to be reported. Call before `commit()`,
    /// then `frame(...)` for the same frame. Only buffers of frames counted as samples make the population.
    func trackGPU(_ commandBuffer: MTLCommandBuffer) {
        guard let token = expectGPU() else { return }
        commandBuffer.addCompletedHandler(Self.gpuHandler(for: self, token: token))
    }

    /// Reserves the token for the next frame's buffer; nil unless measuring. `trackGPU` uses it; tests drive it directly.
    func expectGPU() -> GPUToken? {
        guard isMeasuring else { return nil }
        nextGPUIndex += 1
        unclaimedGPU = nextGPUIndex
        return GPUToken(run: generation, index: nextGPUIndex)
    }

    /// A tracked buffer finished: `seconds` of GPU time, or nil when it failed or reported no sane time.
    func gpuCompleted(_ token: GPUToken, seconds: Double?) {
        guard token.run == generation, isRunning else { return }
        gpuDone[token.index] = seconds.flatMap { $0.isFinite && $0 > 0 ? $0 : nil } ?? .nan
        if case .draining(let result) = phase, allSampledGPUDone {
            // Completed first, so the result is recorded and the run ends even with no `onEnd` set.
            let text = complete(result)
            onEnd?(text)
        }
    }

    /// Built outside the main actor: Metal calls it on its own thread, and a closure formed in a
    /// main-actor method would be main-actor isolated and trap there.
    nonisolated private static func gpuHandler(for benchmark: CurrentsBenchmark,
                                                token: GPUToken) -> @Sendable (MTLCommandBuffer) -> Void {
        { [weak benchmark] buffer in
            let start = buffer.gpuStartTime, end = buffer.gpuEndTime
            let ok = buffer.status == .completed && buffer.error == nil && start > 0 && end > start && end - start < 1
            let seconds: Double? = ok ? end - start : nil
            Task { @MainActor [weak benchmark] in
                benchmark?.gpuCompleted(token, seconds: seconds)
            }
        }
    }

    /// Stops a run without a result, including one waiting for GPU times. Returns
    /// "Benchmark cancelled: <reason>. …" if one was running.
    @discardableResult
    func cancel(_ reason: String) -> String? {
        guard isRunning else { return nil }
        reset()
        return "Benchmark cancelled: \(reason). Nothing was recorded; run it again."
    }

    // MARK: Private

    private func reset() {
        generation += 1
        phase = .idle
        lastTimestamp = nil
        width = 0
        height = 0
        intervals.removeAll(keepingCapacity: true)
        unclaimedGPU = nil
        sampledGPU.removeAll(keepingCapacity: true)
        gpuDone.removeAll(keepingCapacity: true)
        timer?.invalidate()
        timer = nil
    }

    private var allSampledGPUDone: Bool { sampledGPU.allSatisfy { gpuDone[$0] != nil } }

    /// Sampling is over: the result now, if every counted frame's GPU time is in, else nil and it waits.
    private func finish(sampleSeconds: Double) -> String? {
        let sorted = intervals.sorted()
        let result = Result(
            frames: sorted.count,
            sampleSeconds: sampleSeconds,
            framesPerSecond: Double(sorted.count) / sampleSeconds,
            medianIntervalMs: median(sorted) * 1000,
            p95IntervalMs: percentile(sorted, 0.95) * 1000,
            worstIntervalMs: (sorted.last ?? 0) * 1000,
            width: width,
            height: height,
            gpuMedianMs: nil,
            gpuP95Ms: nil,
            gpuSamples: 0,
            displayMaxFPS: displayMaxFPS,
            preferredFPS: preferredFPS)
        if sampledGPU.isEmpty || allSampledGPUDone { return complete(result) }
        phase = .draining(result)
        timer?.invalidate()
        schedule(after: gpuDrainSeconds, repeats: false) { benchmark in
            guard case .draining(let result) = benchmark.phase else { return }
            let text = benchmark.complete(result)
            benchmark.onEnd?(text)
        }
        return nil
    }

    /// Adds the counted frames' GPU times to `result`, records it and ends the run.
    private func complete(_ result: Result) -> String {
        var result = result
        let gpu = sampledGPU.compactMap { gpuDone[$0] }.filter(\.isFinite).sorted()
        let reliable = !gpu.isEmpty && Double(gpu.count) >= 0.8 * Double(result.frames)
        result.gpuSamples = gpu.count
        result.gpuMedianMs = reliable ? median(gpu) * 1000 : nil
        result.gpuP95Ms = reliable ? percentile(gpu, 0.95) * 1000 : nil
        lastResult = result
        reset()
        return result.summary
    }

    private func schedule(after seconds: Double, repeats: Bool, _ action: @escaping @MainActor @Sendable (CurrentsBenchmark) -> Void) {
        let run = generation
        let made = Timer(timeInterval: seconds, repeats: repeats) { [weak self] timer in
            // Only the MainActor-isolated (and so Sendable) benchmark crosses into the isolated
            // closure; the non-Sendable Timer stays out here.
            guard let benchmark = self else { timer.invalidate(); return }
            MainActor.assumeIsolated {
                guard benchmark.generation == run else { return }
                action(benchmark)
            }
        }
        // Common modes, so it still fires while a scroll view is tracking.
        RunLoop.main.add(made, forMode: .common)
        timer = made
    }

    private func checkWatchdog() {
        guard isMeasuring else { return }
        let silent = CACurrentMediaTime() - lastFrameWallClock
        guard silent >= Self.watchdogSeconds else { return }
        if let text = cancel("no frames were drawn for \(fixed(Self.watchdogSeconds, 0)) s (is the view drawing continuously?)") {
            onEnd?(text)
        }
    }
}

// MARK: - Statistics

/// Middle value of a sorted list (mean of the middle two when even); 0 when empty.
private func median(_ sorted: [Double]) -> Double {
    guard !sorted.isEmpty else { return 0 }
    let mid = sorted.count / 2
    return sorted.count.isMultiple(of: 2) ? (sorted[mid - 1] + sorted[mid]) / 2 : sorted[mid]
}

/// Nearest-rank percentile of a sorted list; 0 when empty.
private func percentile(_ sorted: [Double], _ p: Double) -> Double {
    guard !sorted.isEmpty else { return 0 }
    let rank = Int((p * Double(sorted.count)).rounded(.up))
    return sorted[min(sorted.count - 1, max(0, rank - 1))]
}

private func fixed(_ value: Double, _ places: Int) -> String {
    String(format: "%.\(places)f", value)
}
