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
/// (fitted by the engine's `Dials.clamp`) and the next frame draws with it. Drawing stops, the clock holds
/// and any benchmark ends whenever this controller's own scene isn't foreground active (Control Center,
/// Notification Center, the App Switcher, a call or other interruption, the background) or the player is
/// off screen. Coming back to the foreground isn't enough: drawing resumes only once the scene activates.
/// A tap on the artwork, or Stir / Calm, fires the look's trigger.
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
    private(set) var controls: CurrentsControlsView?
    private let spinner = UIActivityIndicatorView(style: .large)
    private let errorStack = UIStackView()
    private let errorLabel = UILabel()

    private var device: (any MTLDevice)?
    private var queue: (any MTLCommandQueue)?
    private var pipeline: (any MTLRenderPipelineState)?
    private var demo: PlayerDemo?
    private(set) var playback: LookPlayback?
    private(set) var presetID: String?
    private var clock = PlayerClock()
    /// Where the demo is read from: the app's bundle, or a test bundle.
    private let demoBundle: Bundle
    /// The dials as the shader reads them, and the values they were packed from.
    private var packed: [SIMD4<Float>] = [.zero]
    private var packedValues: [String: JSONValue]?
    /// What Stir / Calm last showed, so it's only told about changes.
    private var shownStirred: Bool?
    /// Counts loads, so a compile that finishes after a newer load started is dropped.
    private var generation = 0
    /// This controller's scene is in the foreground (active or not), so the player can be seen.
    private var sceneVisible = true
    /// Between `viewWillAppear` and `viewDidDisappear`.
    private var onScreen = false

    let benchmark = CurrentsBenchmark()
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

    init(bundle: Bundle = .main) {
        demoBundle = bundle
        super.init(nibName: nil, bundle: nil)
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("init(coder:) is not supported") }

    override func viewDidLoad() {
        super.viewDidLoad()
        overrideUserInterfaceStyle = .dark
        view.backgroundColor = .black
        setUpArtwork()
        setUpPanel()
        setUpStatus()
        benchmark.onEnd = { [weak self] text in
            self?.shownProgress = nil
            self?.controls?.showBenchmark(text)
        }
        // Every scene posts these; each handler checks the scene is this controller's own.
        let center = NotificationCenter.default
        center.addObserver(self, selector: #selector(sceneDidEnterBackground(_:)),
                           name: UIScene.didEnterBackgroundNotification, object: nil)
        center.addObserver(self, selector: #selector(sceneWillEnterForeground(_:)),
                           name: UIScene.willEnterForegroundNotification, object: nil)
        center.addObserver(self, selector: #selector(sceneWillDeactivate(_:)),
                           name: UIScene.willDeactivateNotification, object: nil)
        center.addObserver(self, selector: #selector(sceneDidActivate(_:)),
                           name: UIScene.didActivateNotification, object: nil)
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
        updateDrawing()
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
            demo = try PlayerDemo.load(bundle: demoBundle)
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
                updateDrawing()
            case .failure(let error):
                fail(String(localized: "The look didn't compile:") + "\n" + error.localizedDescription)
            }
        }
    }

    private func fail(_ message: String) {
        stopBenchmark(because: String(localized: "the look stopped drawing"))
        pipeline = nil
        updateDrawing()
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

    func choose(_ id: String) {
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

    /// The trigger changes what every frame draws (a stir runs for seconds), so it ends a benchmark.
    private func fireTrigger() {
        guard pipeline != nil, playback?.tap(at: clock.time(now: CACurrentMediaTime())) == true else { return }
        stopBenchmark(because: String(localized: "the trigger fired"))
    }

    // MARK: - Benchmark

    private func startBenchmark() {
        guard let controls else { return }
        guard canDraw else {
            controls.showBenchmark(String(localized: "The look isn't drawing yet, so there's nothing to measure. Try again once it shows."))
            return
        }
        let maxFPS = view.window?.windowScene?.screen.maximumFramesPerSecond
        shownProgress = nil
        controls.showBenchmark(benchmark.start(displayMaxFPS: maxFPS, preferredFPS: metalView.preferredFramesPerSecond),
                               running: true)
    }

    private func stopBenchmark(because reason: String) {
        if let text = benchmark.cancel(reason) {
            shownProgress = nil
            controls?.showBenchmark(text)
        }
    }

    // MARK: - Lifecycle

    /// This controller's scene is foreground active: the only time the player draws, its clock runs or a
    /// benchmark runs.
    private var sceneActive = true

    override func viewWillAppear(_ animated: Bool) {
        super.viewWillAppear(animated)
        onScreen = true
        updateDrawing()
    }

    /// The window, and so the scene, is known from here: take the scene's state as it is now.
    override func viewIsAppearing(_ animated: Bool) {
        super.viewIsAppearing(animated)
        if let scene = view.window?.windowScene {
            sceneVisible = scene.activationState == .foregroundActive || scene.activationState == .foregroundInactive
            sceneActive = scene.activationState == .foregroundActive
        }
        updateDrawing()
    }

    override func viewDidDisappear(_ animated: Bool) {
        super.viewDidDisappear(animated)
        onScreen = false
        stopBenchmark(because: String(localized: "the player left the screen"))
        updateDrawing()
    }

    /// Only this controller's own scene counts; with no window yet, `viewIsAppearing` catches up.
    private func ownScene(_ note: Notification) -> Bool {
        guard let scene = note.object as? UIScene, let own = view.window?.windowScene else { return false }
        return scene === own
    }

    @objc private func sceneDidEnterBackground(_ note: Notification) {
        if ownScene(note) { sceneChanged(visible: false) }
    }

    @objc private func sceneWillEnterForeground(_ note: Notification) {
        if ownScene(note) { sceneChanged(visible: true) }
    }

    @objc private func sceneWillDeactivate(_ note: Notification) {
        if ownScene(note) { sceneChanged(active: false) }
    }

    @objc private func sceneDidActivate(_ note: Notification) {
        if ownScene(note) { sceneChanged(active: true) }
    }

    /// The scene came into or left the foreground. Leaving it also makes the scene inactive; coming back
    /// doesn't make it active, so the player stays paused until `sceneChanged(active: true)`.
    func sceneChanged(visible: Bool) {
        sceneVisible = visible
        if !visible { sceneChanged(active: false) }
        updateDrawing()
    }

    /// The scene gained or lost focus (Control Center, Notification Center, the App Switcher, a call or
    /// other interruption): drawing stops and the clock holds at once while it's inactive, a benchmark
    /// ends, and both resume as soon as it's active again.
    func sceneChanged(active: Bool) {
        sceneActive = active
        if !active { stopBenchmark(because: String(localized: "the player stopped being active")) }
        updateDrawing()
    }

    private var canDraw: Bool { pipeline != nil && sceneVisible && sceneActive && onScreen }

    /// The view draws, and the clock runs, exactly while there's a pipeline, the player is on screen and
    /// its scene is foreground active. The clock starts with the first good build and holds at every stop.
    private func updateDrawing() {
        let draw = canDraw
        let now = CACurrentMediaTime()
        if draw { clock.start(now: now) } else { clock.stop(now: now) }
        if metalView.isPaused == draw { metalView.isPaused = !draw }
    }

    /// For tests: whether the view is drawing, and whether the canvas clock runs.
    var isDrawing: Bool { !metalView.isPaused }
    var clockIsRunning: Bool { clock.isRunning }
    /// The canvas clock's reading now.
    var clockTime: Double { clock.time(now: CACurrentMediaTime()) }
    var isReady: Bool { pipeline != nil }
}

extension PlayerViewController: MTKViewDelegate {
    func mtkView(_ view: MTKView, drawableSizeWillChange size: CGSize) {
        // The size goes in with each frame from the drawable itself. A run measured across two sizes
        // measures neither.
        stopBenchmark(because: String(localized: "the canvas changed size"))
    }

    func draw(in view: MTKView) {
        // A callback already queued, or one asked for from outside, can still arrive after a pause,
        // deactivation or disappearance: it advances nothing, takes no drawable and encodes nothing.
        guard canDraw, let pipeline, let queue, var playback else { return }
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
