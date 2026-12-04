import LayerThingEngine
import MetalKit
import UIKit

/// The player: the demo drawn with Metal as square album artwork, with the Currents controls (knobs,
/// Stir / Calm, benchmark) and the board's presets on one dark surface beside or below it. On a tall
/// screen the artwork sits on top and the controls scroll in what's left; when the screen is wide enough
/// that a square beside the controls is larger, they sit side by side. Nothing covers the artwork.
///
/// The pipeline compiles once off the main thread; each frame reuses it and the one command queue, and
/// repacks the dials only when their values change. A knob sets the dial's base value under the states
/// (fitted by the engine's `Dials.clamp`) and the next frame draws with it. Drawing stops, and the clock
/// holds, in the background or off screen. A tap on the artwork, or Stir / Calm, fires the look's trigger.
final class PlayerViewController: UIViewController {
    nonisolated static let pixelFormat: MTLPixelFormat = .bgra8Unorm
    /// Side by side, the controls column is never narrower than this.
    private static let sideColumnMinWidth: CGFloat = 320
    /// Stacked, the artwork keeps at least this share of the height; the controls scroll under it.
    private static let stackedArtworkShare: CGFloat = 0.55
    /// The layer whose state Stir / Calm shows, and the state that reads as stirred.
    private static let waterLayer = "water"
    private static let stirredState = "stirred"

    private let artwork = UIView()
    private let metalView = MTKView(frame: .zero)
    private let panel = UIScrollView()
    private let panelStack = UIStackView()
    private let presetRow = UIView()
    private let presetButton = UIButton(type: .system)
    private var controls: CurrentsControlsView?
    private let spinner = UIActivityIndicatorView(style: .large)
    private let errorStack = UIStackView()
    private let errorLabel = UILabel()

    private var device: (any MTLDevice)?
    private var queue: (any MTLCommandQueue)?
    private var pipeline: (any MTLRenderPipelineState)?
    private var demo: PlayerDemo?
    private var playback: LookPlayback?
    private var presetID: String?
    private var clock = PlayerClock()
    /// The dials as the shader reads them, and the values they were packed from.
    private var packed: [SIMD4<Float>] = [.zero]
    private var packedValues: [String: JSONValue]?
    /// What Stir / Calm last showed, so it's only told about changes.
    private var shownStirred: Bool?
    /// Counts loads, so a compile that finishes after a newer load started is dropped.
    private var generation = 0
    private var inBackground = false
    private var offScreen = false

    private let benchmark = CurrentsBenchmark()
    private var shownProgress: String?

    /// Where the artwork and the panel go for one window shape. Kept until the shape changes, so the
    /// panel's text growing or shrinking (a benchmark result, say) never resizes the artwork's drawable.
    private struct Arrangement {
        struct Key: Equatable {
            var size: CGSize
            var insets: UIEdgeInsets
            var textSize: UIContentSizeCategory
            var hasControls: Bool
        }
        var key: Key
        var artwork: CGRect
        var panel: CGRect
    }
    private var arrangement: Arrangement?

    override func viewDidLoad() {
        super.viewDidLoad()
        overrideUserInterfaceStyle = .dark
        view.backgroundColor = .black
        setUpArtwork()
        setUpPanel()
        setUpStatus()
        benchmark.onCancel = { [weak self] text in self?.controls?.showBenchmark(text) }
        let center = NotificationCenter.default
        center.addObserver(self, selector: #selector(sceneDidEnterBackground(_:)),
                           name: UIScene.didEnterBackgroundNotification, object: nil)
        center.addObserver(self, selector: #selector(sceneWillEnterForeground(_:)),
                           name: UIScene.willEnterForegroundNotification, object: nil)
        registerForTraitChanges([UITraitPreferredContentSizeCategory.self]) { (self: Self, _: UITraitCollection) in
            self.view.setNeedsLayout()
        }
        load()
    }

    // MARK: - Views

    private func setUpArtwork() {
        artwork.backgroundColor = .black
        artwork.clipsToBounds = true
        view.addSubview(artwork)

        metalView.delegate = self
        metalView.colorPixelFormat = Self.pixelFormat
        metalView.clearColor = MTLClearColor(red: 0, green: 0, blue: 0, alpha: 1)
        metalView.preferredFramesPerSecond = 60
        metalView.enableSetNeedsDisplay = false
        metalView.autoResizeDrawable = true
        metalView.isPaused = true
        metalView.isAccessibilityElement = true
        metalView.accessibilityIdentifier = "player.canvas"
        // Activating it (a VoiceOver double tap) taps the middle, which fires the trigger like a finger.
        metalView.accessibilityTraits = [.button, .updatesFrequently]
        metalView.addGestureRecognizer(UITapGestureRecognizer(target: self, action: #selector(canvasTapped)))
        artwork.addSubview(metalView)
    }

    /// The scrolling column: the preset switch, then the controls once the look's dials are known. The
    /// content centres when it's shorter than the column and scrolls when it's taller.
    private func setUpPanel() {
        panel.backgroundColor = .clear
        panel.contentInsetAdjustmentBehavior = .never
        panel.showsHorizontalScrollIndicator = false
        panel.indicatorStyle = .white
        // Knobs grab their touch at once; the scroll view mustn't hold it back first.
        panel.delaysContentTouches = false
        panel.isHidden = true
        view.addSubview(panel)

        var config = UIButton.Configuration.gray()
        config.cornerStyle = .capsule
        config.image = UIImage(systemName: "square.stack")
        config.imagePadding = 7
        config.indicator = .popup
        config.contentInsets = NSDirectionalEdgeInsets(top: 8, leading: 14, bottom: 8, trailing: 14)
        config.titleTextAttributesTransformer = UIConfigurationTextAttributesTransformer { incoming in
            var outgoing = incoming
            outgoing.font = UIFontMetrics(forTextStyle: .subheadline).scaledFont(for: .systemFont(ofSize: 15, weight: .semibold))
            return outgoing
        }
        presetButton.configuration = config
        presetButton.showsMenuAsPrimaryAction = true
        presetButton.accessibilityIdentifier = "player.presets"
        presetButton.accessibilityLabel = String(localized: "Preset")
        presetButton.translatesAutoresizingMaskIntoConstraints = false
        presetRow.addSubview(presetButton)
        // Lined up with the controls' own margins.
        presetRow.directionalLayoutMargins = NSDirectionalEdgeInsets(top: 14, leading: 18, bottom: 0, trailing: 18)
        let margins = presetRow.layoutMarginsGuide
        NSLayoutConstraint.activate([
            presetButton.leadingAnchor.constraint(equalTo: margins.leadingAnchor),
            presetButton.trailingAnchor.constraint(lessThanOrEqualTo: margins.trailingAnchor),
            presetButton.topAnchor.constraint(equalTo: margins.topAnchor),
            presetButton.bottomAnchor.constraint(equalTo: margins.bottomAnchor),
        ])

        panelStack.axis = .vertical
        panelStack.addArrangedSubview(presetRow)
        panelStack.translatesAutoresizingMaskIntoConstraints = false
        panel.addSubview(panelStack)
        let content = panel.contentLayoutGuide, frame = panel.frameLayoutGuide
        let fitColumn = content.heightAnchor.constraint(equalTo: frame.heightAnchor)
        fitColumn.priority = .defaultLow
        NSLayoutConstraint.activate([
            content.widthAnchor.constraint(equalTo: frame.widthAnchor),
            content.heightAnchor.constraint(greaterThanOrEqualTo: frame.heightAnchor),
            fitColumn,
            panelStack.leadingAnchor.constraint(equalTo: content.leadingAnchor),
            panelStack.trailingAnchor.constraint(equalTo: content.trailingAnchor),
            panelStack.topAnchor.constraint(greaterThanOrEqualTo: content.topAnchor),
            panelStack.bottomAnchor.constraint(lessThanOrEqualTo: content.bottomAnchor),
            panelStack.centerYAnchor.constraint(equalTo: content.centerYAnchor),
        ])
    }

    /// The spinner and the error with Try Again, both over the artwork's square.
    private func setUpStatus() {
        spinner.color = .white
        spinner.hidesWhenStopped = true
        spinner.translatesAutoresizingMaskIntoConstraints = false
        artwork.addSubview(spinner)

        errorLabel.textColor = .white
        errorLabel.font = .preferredFont(forTextStyle: .body)
        errorLabel.adjustsFontForContentSizeCategory = true
        errorLabel.numberOfLines = 0
        errorLabel.textAlignment = .center
        errorLabel.accessibilityIdentifier = "player.error"
        var retry = UIButton.Configuration.prominentGlass()
        retry.title = String(localized: "Try Again")
        let retryButton = UIButton(configuration: retry, primaryAction: UIAction { [weak self] _ in self?.load() })
        retryButton.accessibilityIdentifier = "player.retry"
        errorStack.axis = .vertical
        errorStack.alignment = .center
        errorStack.spacing = 16
        errorStack.isHidden = true
        errorStack.addArrangedSubview(errorLabel)
        errorStack.addArrangedSubview(retryButton)
        errorStack.translatesAutoresizingMaskIntoConstraints = false
        artwork.addSubview(errorStack)

        NSLayoutConstraint.activate([
            spinner.centerXAnchor.constraint(equalTo: artwork.centerXAnchor),
            spinner.centerYAnchor.constraint(equalTo: artwork.centerYAnchor),
            errorStack.centerYAnchor.constraint(equalTo: artwork.centerYAnchor),
            errorStack.leadingAnchor.constraint(equalTo: artwork.leadingAnchor, constant: 24),
            errorStack.trailingAnchor.constraint(equalTo: artwork.trailingAnchor, constant: -24),
            errorStack.topAnchor.constraint(greaterThanOrEqualTo: artwork.topAnchor, constant: 16),
            errorStack.bottomAnchor.constraint(lessThanOrEqualTo: artwork.bottomAnchor, constant: -16),
        ])
    }

    /// Made once, when the look's dials are first known; a reload keeps them and their values.
    private func makeControlsIfNeeded(specs: [DialSpec]) {
        guard controls == nil else { return }
        let made = CurrentsControlsView(
            specs: specs,
            onValue: { [weak self] id, value in self?.dialChanged(id, to: value) },
            onTap: { [weak self] in self?.fireTrigger() },
            onBenchmark: { [weak self] in self?.startBenchmark() })
        panelStack.addArrangedSubview(made)
        controls = made
        // One surface: the window takes the controls' own colour.
        view.backgroundColor = made.backgroundColor
        panel.isHidden = false
        shownStirred = nil
        arrangement = nil
        view.setNeedsLayout()
    }

    // MARK: - Layout

    override func viewDidLayoutSubviews() {
        super.viewDidLayoutSubviews()
        let key = Arrangement.Key(size: view.bounds.size, insets: view.safeAreaInsets,
                                  textSize: traitCollection.preferredContentSizeCategory, hasControls: controls != nil)
        if arrangement?.key != key { arrangement = arrange(key) }
        guard let arrangement else { return }
        if artwork.frame != arrangement.artwork { artwork.frame = arrangement.artwork }
        if panel.frame != arrangement.panel { panel.frame = arrangement.panel }
        fitCanvas()
    }

    /// Stacked when that gives the larger square, else side by side, both inside the safe area.
    private func arrange(_ key: Arrangement.Key) -> Arrangement? {
        let safe = view.bounds.inset(by: key.insets)
        guard safe.width > 1, safe.height > 1 else { return nil }
        let scale = max(1, traitCollection.displayScale)
        func pixels(_ value: CGFloat) -> CGFloat { (value * scale).rounded(.down) / scale }

        guard key.hasControls else {
            let side = pixels(min(safe.width, safe.height))
            let square = CGRect(x: pixels(safe.midX - side / 2), y: pixels(safe.midY - side / 2), width: side, height: side)
            return Arrangement(key: key, artwork: square, panel: .zero)
        }
        let stackedSide = pixels(min(safe.width, max(safe.height - panelHeight(width: safe.width),
                                                     safe.height * Self.stackedArtworkShare)))
        let besideSide = pixels(min(safe.height, safe.width - Self.sideColumnMinWidth))
        if besideSide > stackedSide {
            let square = CGRect(x: safe.minX, y: pixels(safe.midY - besideSide / 2), width: besideSide, height: besideSide)
            let column = CGRect(x: square.maxX, y: safe.minY, width: safe.maxX - square.maxX, height: safe.height)
            return Arrangement(key: key, artwork: square, panel: column)
        }
        let square = CGRect(x: pixels(safe.midX - stackedSide / 2), y: safe.minY, width: stackedSide, height: stackedSide)
        let below = CGRect(x: safe.minX, y: square.maxY, width: safe.width, height: safe.maxY - square.maxY)
        return Arrangement(key: key, artwork: square, panel: below)
    }

    /// The panel's real content height at `width`. Laid out twice: the controls pick 2 × 2 or 4 across
    /// from their own width during the first pass.
    private func panelHeight(width: CGFloat) -> CGFloat {
        panel.frame = CGRect(x: panel.frame.minX, y: panel.frame.minY, width: width, height: max(1, panel.frame.height))
        panel.layoutIfNeeded()
        panel.layoutIfNeeded()
        return panelStack.frame.height
    }

    /// The canvas at its preset's shape, as large as fits the square, on whole pixels so the drawable is
    /// the pixels shown.
    private func fitCanvas() {
        let scale = max(1, traitCollection.displayScale)
        let aspect = demo?.preset(presetID).aspect ?? 1
        let bounds = artwork.bounds
        guard bounds.width > 0, bounds.height > 0, aspect > 0 else { return }
        var size = CGSize(width: bounds.width, height: bounds.width / aspect)
        if size.height > bounds.height { size = CGSize(width: bounds.height * aspect, height: bounds.height) }
        func pixels(_ value: CGFloat) -> CGFloat { (value * scale).rounded(.down) / scale }
        let frame = CGRect(x: pixels((bounds.width - size.width) / 2), y: pixels((bounds.height - size.height) / 2),
                           width: pixels(size.width), height: pixels(size.height))
        if metalView.contentScaleFactor != scale { metalView.contentScaleFactor = scale }
        if metalView.frame != frame { metalView.frame = frame }
    }

    // MARK: - Loading

    private func load() {
        generation += 1
        let current = generation
        stopBenchmark(because: String(localized: "the look reloaded"))
        pipeline = nil
        metalView.isPaused = true
        errorStack.isHidden = true
        spinner.startAnimating()

        if device == nil, let made = MTLCreateSystemDefaultDevice() {
            device = made
            queue = made.makeCommandQueue()
            queue?.label = "LayerThing Player"
            metalView.device = made
        }
        guard let device, queue != nil else {
            fail(String(localized: "This device has no Metal, so the player can't draw."))
            return
        }
        let demo: PlayerDemo
        do {
            demo = try PlayerDemo.load()
        } catch {
            fail(error.localizedDescription)
            return
        }
        self.demo = demo
        let preset = demo.preset(presetID)
        presetID = preset.id
        if playback == nil { playback = LookPlayback(look: demo.look, dials: preset.dials) }
        packedValues = nil
        makeControlsIfNeeded(specs: demo.look.dials)
        syncKnobs()
        updatePresetMenu()
        metalView.accessibilityLabel = demo.look.name
        metalView.accessibilityHint = playback?.trigger?.displayLabel
        view.setNeedsLayout()

        let job = PlayerUnchecked(value: (device: device, source: demo.source))
        Task { [weak self] in
            // Compiling a large look takes a moment, so it happens off the main thread.
            let compiled = await Task.detached(priority: .userInitiated) {
                PlayerUnchecked(value: Result {
                    try MetalLookPipeline.compile(source: job.value.source, device: job.value.device,
                                                  pixelFormat: PlayerViewController.pixelFormat)
                })
            }.value
            guard let self, current == generation else { return }
            switch compiled.value {
            case .success(let made):
                pipeline = made
                spinner.stopAnimating()
                resume()
            case .failure(let error):
                fail(String(localized: "The look didn't compile:") + "\n" + error.localizedDescription)
            }
        }
    }

    private func fail(_ message: String) {
        stopBenchmark(because: String(localized: "the look stopped drawing"))
        pipeline = nil
        metalView.isPaused = true
        spinner.stopAnimating()
        errorLabel.text = message
        errorStack.isHidden = false
        UIAccessibility.post(notification: .screenChanged, argument: errorLabel)
    }

    // MARK: - Presets and dials

    private func updatePresetMenu() {
        guard let demo else { return }
        let chosen = demo.preset(presetID)
        presetButton.configuration?.title = chosen.name
        presetButton.accessibilityValue = chosen.name
        presetButton.isHidden = demo.presets.count < 2
        presetButton.menu = UIMenu(children: demo.presets.map { preset in
            UIAction(title: preset.name, state: preset.id == chosen.id ? .on : .off) { [weak self] _ in
                self?.choose(preset.id)
            }
        })
    }

    private func choose(_ id: String) {
        guard let demo, id != presetID else { return }
        let preset = demo.preset(id)
        presetID = preset.id
        stopBenchmark(because: String(localized: "the preset changed"))
        playback?.use(dials: preset.dials)
        syncKnobs()
        updatePresetMenu()
        view.setNeedsLayout()
    }

    /// A knob turned: the value goes in under the states as the look fits it, and the knob shows the
    /// fitted value if that differs from where it was turned to.
    private func dialChanged(_ id: String, to value: Double) {
        guard var playback else { return }
        let fitted = playback.set(dial: id, to: .number(value))
        self.playback = playback
        if let number = fitted?.number, number != value { controls?.setValue(number, forDial: id) }
        stopBenchmark(because: String(localized: "a dial changed"))
    }

    /// Each knob shows its dial's base value: the preset's, or the last turn.
    private func syncKnobs() {
        guard let controls, let playback else { return }
        for id in controls.knobs.keys {
            if let number = playback.base[id]?.number { controls.setValue(number, forDial: id) }
        }
    }

    // MARK: - Input

    @objc private func canvasTapped() {
        fireTrigger()
    }

    private func fireTrigger() {
        guard pipeline != nil else { return }
        playback?.tap(at: clock.time(now: CACurrentMediaTime()))
    }

    // MARK: - Benchmark

    private func startBenchmark() {
        guard let controls else { return }
        guard pipeline != nil, canDraw else {
            controls.showBenchmark(String(localized: "The look isn't drawing yet, so there's nothing to measure. Try again once it shows."))
            return
        }
        let maxFPS = view.window?.windowScene?.screen.maximumFramesPerSecond
        shownProgress = nil
        controls.showBenchmark(benchmark.start(displayMaxFPS: maxFPS), running: true)
    }

    private func stopBenchmark(because reason: String) {
        if let text = benchmark.cancel(reason) {
            shownProgress = nil
            controls?.showBenchmark(text)
        }
    }

    // MARK: - Lifecycle

    override func viewWillAppear(_ animated: Bool) {
        super.viewWillAppear(animated)
        offScreen = false
        resume()
    }

    override func viewDidDisappear(_ animated: Bool) {
        super.viewDidDisappear(animated)
        offScreen = true
        stopBenchmark(because: String(localized: "the player left the screen"))
        halt()
    }

    private func ownScene(_ note: Notification) -> Bool {
        guard let scene = note.object as? UIScene, let own = view.window?.windowScene else { return true }
        return scene === own
    }

    @objc private func sceneDidEnterBackground(_ note: Notification) {
        guard ownScene(note) else { return }
        inBackground = true
        stopBenchmark(because: String(localized: "the app went to the background"))
        halt()
    }

    @objc private func sceneWillEnterForeground(_ note: Notification) {
        guard ownScene(note) else { return }
        inBackground = false
        resume()
    }

    private var canDraw: Bool { pipeline != nil && !inBackground && !offScreen }

    /// Draws and runs the clock when there's a pipeline and the player shows. The clock starts with the
    /// first good build.
    private func resume() {
        guard canDraw else { return }
        clock.start(now: CACurrentMediaTime())
        metalView.isPaused = false
    }

    private func halt() {
        metalView.isPaused = true
        clock.stop(now: CACurrentMediaTime())
    }
}

extension PlayerViewController: MTKViewDelegate {
    func mtkView(_ view: MTKView, drawableSizeWillChange size: CGSize) {
        // The size goes in with each frame from the drawable itself. A run measured across two sizes
        // measures neither.
        stopBenchmark(because: String(localized: "the canvas changed size"))
    }

    func draw(in view: MTKView) {
        guard let pipeline, let queue, var playback else { return }
        let time = clock.time(now: CACurrentMediaTime())
        let frame = playback.frame(at: time)
        self.playback = playback
        if frame.fresh {
            if frame.values != packedValues {
                packed = MetalSource.pack(values: frame.values, specs: playback.look.dials)
                packedValues = frame.values
                metalView.accessibilityValue = playback.describe(frame)
            }
            if let state = frame.state(Self.waterLayer) {
                let stirred = state == Self.stirredState
                if stirred != shownStirred {
                    shownStirred = stirred
                    controls?.setStirred(stirred)
                }
            }
        }
        // No drawable or no buffer: nothing is drawn, and the benchmark doesn't hear of it.
        guard let drawable = view.currentDrawable, let commands = queue.makeCommandBuffer() else { return }
        commands.label = "LayerThing Player frame"
        do {
            try MetalLookPipeline.encode(pipeline: pipeline, target: drawable.texture, commands: commands, time: time,
                                         seconds: playback.seconds(at: time), dials: packed)
        } catch {
            fail(String(localized: "The look couldn't draw:") + "\n" + error.localizedDescription)
            return
        }
        benchmark.trackGPU(commands)
        commands.present(drawable)
        commands.commit()

        // Counted only once the frame is committed, at the drawable's real size.
        guard benchmark.isRunning else { return }
        if let text = benchmark.frame(at: CACurrentMediaTime(), width: drawable.texture.width,
                                      height: drawable.texture.height) {
            shownProgress = nil
            controls?.showBenchmark(text)
        } else if let progress = benchmark.progress, progress != shownProgress {
            shownProgress = progress
            controls?.showBenchmark(progress, running: true)
        }
    }
}

/// Carries a value across to the compile task and back. The device is thread-safe; the source is a string.
nonisolated struct PlayerUnchecked<Value>: @unchecked Sendable {
    let value: Value
}
