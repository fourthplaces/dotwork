import UIKit
import LayerThingEngine

// The Currents player's controls: four real knobs for the look's numeric dials, Stir / Calm, and the
// benchmark button with its result inline. Everything a knob shows (range, default, step, label) comes
// from the look's `DialSpec`s; a dial the specs don't have, or that isn't a numeric range, gets no knob.
//
// Layout: the knobs sit in one strip from `stripWidth` points (any ordinary portrait iPhone), 2 × 2 when
// narrower or at accessibility text sizes. Knobs shrink from 96 pt to fit their cells (never under 44 pt).
// The benchmark button and result stack below `wideWidth`, and sit side by side from it.
// The view sizes itself with Auto Layout from its width, so put it in a stack or scroll view and pin
// leading, trailing and top; its height follows its content.

/// The controls panel under the Currents canvas.
@MainActor
final class CurrentsControlsView: UIView {
    /// The dials that get knobs, in display order.
    static let knobIDs = ["flow", "wake", "lines", "ballSize"]
    /// From this width (points) the knobs sit four across.
    static let wideWidth: CGFloat = 560
    /// The knob diameter when its cell has room for it.
    static let preferredKnob: CGFloat = 96

    private let onValue: (String, Double) -> Void
    private let onTap: () -> Void
    private let onBenchmark: () -> Void

    /// The knobs by dial id. Only dials with a usable numeric spec are here.
    private(set) var knobs: [String: CurrentsKnob] = [:]
    private var cells: [UIView] = []

    private let rootStack = UIStackView()
    private let knobGrid = UIStackView()
    private let benchRow = UIStackView()
    private let stirButton = UIButton(type: .system)
    private let benchmarkButton = UIButton(type: .system)
    private let resultLabel = UILabel()
    private var resultPanelFullWidth: NSLayoutConstraint?
    private var isWide: Bool?
    private var stirred: Bool?
    private var benchmarkRunning = false

    init(specs: [DialSpec],
         onValue: @escaping (String, Double) -> Void,
         onTap: @escaping () -> Void,
         onBenchmark: @escaping () -> Void) {
        self.onValue = onValue
        self.onTap = onTap
        self.onBenchmark = onBenchmark
        super.init(frame: .zero)
        build(specs: specs)
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("init(coder:) is not supported") }

    // MARK: API

    /// Shows benchmark text under the Run button. `running: true` keeps the button busy (use it for
    /// progress text); the default re-enables it, so a final result or a cancellation needs only this call.
    func showBenchmark(_ text: String, running: Bool = false) {
        resultLabel.text = text
        resultLabel.textColor = Palette.text
        resultLabel.accessibilityLabel = "Benchmark result"
        resultLabel.accessibilityValue = text
        setBenchmarkRunning(running)
    }

    /// Marks the benchmark busy or idle without changing the result text.
    func setBenchmarkRunning(_ running: Bool) {
        benchmarkRunning = running
        updateBenchmarkButton()
    }

    /// The water layer's state as the player knows it: `true` stirred, `false` calm.
    func setStirred(_ stirred: Bool) {
        self.stirred = stirred
        updateStirButton()
    }

    /// Moves a knob to a value set elsewhere (a state change, a reset). Doesn't call `onValue`.
    func setValue(_ value: Double, forDial id: String) {
        knobs[id]?.setValue(value)
    }

    // MARK: Build

    private func build(specs: [DialSpec]) {
        backgroundColor = Palette.graphite
        overrideUserInterfaceStyle = .dark
        accessibilityIdentifier = "currents-controls"
        directionalLayoutMargins = NSDirectionalEdgeInsets(top: 14, leading: 18, bottom: 16, trailing: 18)

        rootStack.axis = .vertical
        rootStack.spacing = 16
        rootStack.translatesAutoresizingMaskIntoConstraints = false
        addSubview(rootStack)
        NSLayoutConstraint.activate([
            rootStack.leadingAnchor.constraint(equalTo: layoutMarginsGuide.leadingAnchor),
            rootStack.trailingAnchor.constraint(equalTo: layoutMarginsGuide.trailingAnchor),
            rootStack.topAnchor.constraint(equalTo: layoutMarginsGuide.topAnchor),
            rootStack.bottomAnchor.constraint(equalTo: layoutMarginsGuide.bottomAnchor),
        ])

        rootStack.addArrangedSubview(makeHeader())

        for id in Self.knobIDs {
            guard let spec = specs.first(where: { $0.id == id }), let knob = CurrentsKnob(spec: spec) else { continue }
            knob.addAction(UIAction { [weak self, weak knob] _ in
                guard let self, let knob else { return }
                self.onValue(knob.dialID, knob.value)
            }, for: .valueChanged)
            knobs[id] = knob
            cells.append(makeCell(knob: knob))
        }
        knobGrid.axis = .vertical
        knobGrid.spacing = 14
        if cells.isEmpty {
            let empty = UILabel()
            empty.text = "This look has none of the dials Currents expects (\(Self.knobIDs.joined(separator: ", ")))."
            empty.numberOfLines = 0
            empty.font = .preferredFont(forTextStyle: .footnote)
            empty.textColor = Palette.secondary
            knobGrid.addArrangedSubview(empty)
        }
        rootStack.addArrangedSubview(knobGrid)

        rootStack.addArrangedSubview(makeBenchmarkRow())
        if #available(iOS 17.0, *) {
            // Moving into or out of accessibility text sizes switches between the strip and 2 × 2.
            registerForTraitChanges([UITraitPreferredContentSizeCategory.self]) { (self: Self, _: UITraitCollection) in
                self.setNeedsLayout()
            }
        }
        updateStirButton()
        updateBenchmarkButton()
    }

    private func makeHeader() -> UIView {
        let title = UILabel()
        title.text = "Currents"
        title.font = UIFontMetrics(forTextStyle: .title2).scaledFont(for: .systemFont(ofSize: 22, weight: .bold))
        title.adjustsFontForContentSizeCategory = true
        title.textColor = Palette.text
        title.accessibilityTraits = .header
        title.accessibilityIdentifier = "currents-title"

        let subtitle = UILabel()
        subtitle.text = "Tame Impala"
        subtitle.font = UIFontMetrics(forTextStyle: .subheadline).scaledFont(for: .systemFont(ofSize: 15, weight: .medium))
        subtitle.adjustsFontForContentSizeCategory = true
        subtitle.textColor = Palette.violet
        subtitle.accessibilityIdentifier = "currents-subtitle"

        let titles = UIStackView(arrangedSubviews: [title, subtitle])
        titles.axis = .vertical
        titles.spacing = 1
        titles.setContentHuggingPriority(.defaultLow, for: .horizontal)
        titles.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)

        var config = UIButton.Configuration.tinted()
        config.cornerStyle = .capsule
        config.baseBackgroundColor = Palette.pink
        config.baseForegroundColor = Palette.pinkLight
        config.image = UIImage(systemName: "water.waves")
        config.imagePadding = 7
        config.contentInsets = NSDirectionalEdgeInsets(top: 8, leading: 14, bottom: 8, trailing: 16)
        config.titleTextAttributesTransformer = Self.fontTransformer(.subheadline, weight: .semibold)
        config.subtitleTextAttributesTransformer = Self.fontTransformer(.caption2, weight: .regular)
        stirButton.configuration = config
        stirButton.accessibilityIdentifier = "stir-calm"
        stirButton.accessibilityHint = "Toggles the water between stirred and calm."
        stirButton.setContentHuggingPriority(.required, for: .horizontal)
        stirButton.setContentCompressionResistancePriority(.required, for: .horizontal)
        stirButton.addAction(UIAction { [weak self] _ in self?.onTap() }, for: .primaryActionTriggered)

        let header = UIStackView(arrangedSubviews: [titles, stirButton])
        header.axis = .horizontal
        header.alignment = .center
        header.spacing = 12
        return header
    }

    private func makeCell(knob: CurrentsKnob) -> UIView {
        let name = UILabel()
        name.text = knob.title
        name.font = UIFontMetrics(forTextStyle: .footnote).scaledFont(for: .systemFont(ofSize: 13, weight: .semibold))
        name.adjustsFontForContentSizeCategory = true
        name.textColor = Palette.secondary
        name.textAlignment = .center
        name.adjustsFontSizeToFitWidth = true
        name.minimumScaleFactor = 0.75
        // The knob speaks its own label; this one would only repeat it.
        name.isAccessibilityElement = false

        knob.translatesAutoresizingMaskIntoConstraints = false
        // 96 pt when the cell has room, otherwise the cell's width; never under the 44 pt touch minimum.
        let preferred = knob.widthAnchor.constraint(equalToConstant: Self.preferredKnob)
        preferred.priority = .defaultHigh
        NSLayoutConstraint.activate([
            knob.heightAnchor.constraint(equalTo: knob.widthAnchor),
            knob.widthAnchor.constraint(greaterThanOrEqualToConstant: 44),
            preferred,
        ])

        let cell = UIStackView(arrangedSubviews: [knob, name])
        cell.axis = .vertical
        cell.alignment = .center
        cell.spacing = 4
        knob.widthAnchor.constraint(lessThanOrEqualTo: cell.widthAnchor).isActive = true
        name.widthAnchor.constraint(lessThanOrEqualTo: cell.widthAnchor).isActive = true
        return cell
    }

    private func makeBenchmarkRow() -> UIView {
        var config = UIButton.Configuration.gray()
        config.cornerStyle = .capsule
        config.baseBackgroundColor = Palette.panel
        config.baseForegroundColor = Palette.violet
        config.image = UIImage(systemName: "speedometer")
        config.imagePadding = 7
        config.contentInsets = NSDirectionalEdgeInsets(top: 9, leading: 14, bottom: 9, trailing: 16)
        config.titleTextAttributesTransformer = Self.fontTransformer(.subheadline, weight: .semibold)
        benchmarkButton.configuration = config
        benchmarkButton.accessibilityIdentifier = "run-benchmark"
        benchmarkButton.accessibilityHint = "Measures 1 second of warm-up, then 5 seconds of drawn frames."
        benchmarkButton.setContentHuggingPriority(.required, for: .horizontal)
        benchmarkButton.setContentCompressionResistancePriority(.required, for: .horizontal)
        benchmarkButton.addAction(UIAction { [weak self] _ in
            guard let self, !self.benchmarkRunning else { return }
            self.setBenchmarkRunning(true)
            self.onBenchmark()
        }, for: .primaryActionTriggered)

        resultLabel.text = "Not run yet · 1 s warm-up · 5 s sample"
        resultLabel.textColor = Palette.secondary
        resultLabel.numberOfLines = 0
        resultLabel.font = UIFontMetrics(forTextStyle: .caption1).scaledFont(for: .monospacedDigitSystemFont(ofSize: 12, weight: .regular))
        resultLabel.adjustsFontForContentSizeCategory = true
        resultLabel.accessibilityIdentifier = "benchmark-result"
        resultLabel.translatesAutoresizingMaskIntoConstraints = false

        let panel = UIView()
        panel.backgroundColor = Palette.panel
        panel.layer.cornerRadius = 10
        panel.layer.cornerCurve = .continuous
        panel.layer.borderWidth = 1
        panel.layer.borderColor = Palette.hairline.cgColor
        panel.addSubview(resultLabel)
        NSLayoutConstraint.activate([
            resultLabel.leadingAnchor.constraint(equalTo: panel.leadingAnchor, constant: 12),
            resultLabel.trailingAnchor.constraint(equalTo: panel.trailingAnchor, constant: -12),
            resultLabel.topAnchor.constraint(equalTo: panel.topAnchor, constant: 9),
            resultLabel.bottomAnchor.constraint(equalTo: panel.bottomAnchor, constant: -9),
        ])

        panel.setContentHuggingPriority(.defaultLow, for: .horizontal)
        benchRow.addArrangedSubview(benchmarkButton)
        benchRow.addArrangedSubview(panel)
        benchRow.spacing = 10
        resultPanelFullWidth = panel.widthAnchor.constraint(equalTo: benchRow.widthAnchor)
        return benchRow
    }

    private static func fontTransformer(_ style: UIFont.TextStyle, weight: UIFont.Weight) -> UIConfigurationTextAttributesTransformer {
        UIConfigurationTextAttributesTransformer { incoming in
            var outgoing = incoming
            let size = UIFont.preferredFont(forTextStyle: style, compatibleWith: UITraitCollection(preferredContentSizeCategory: .large)).pointSize
            outgoing.font = UIFontMetrics(forTextStyle: style).scaledFont(for: .systemFont(ofSize: size, weight: weight))
            return outgoing
        }
    }

    // MARK: State

    private func updateStirButton() {
        guard var config = stirButton.configuration else { return }
        config.title = "Stir / Calm"
        switch stirred {
        case true?: config.subtitle = "Now stirred"
        case false?: config.subtitle = "Now calm"
        case nil: config.subtitle = nil
        }
        stirButton.configuration = config
        stirButton.accessibilityValue = stirred.map { $0 ? "Stirred" : "Calm" }
    }

    private func updateBenchmarkButton() {
        guard var config = benchmarkButton.configuration else { return }
        config.title = benchmarkRunning ? "Measuring…" : "Run benchmark"
        config.showsActivityIndicator = benchmarkRunning
        benchmarkButton.configuration = config
        benchmarkButton.isEnabled = !benchmarkRunning
    }

    // MARK: Layout

    override func layoutSubviews() {
        let width = bounds.width
        if width > 0 {
            // Benchmark button and result: stacked when narrow, side by side when wide.
            let wide = width >= Self.wideWidth
            if wide != isWide {
                isWide = wide
                arrangeBenchmark(wide: wide)
            }
            // Knobs: one strip on ordinary phone widths, 2 × 2 when narrow or with accessibility-sized text.
            let strip = width >= Self.stripWidth && !traitCollection.preferredContentSizeCategory.isAccessibilityCategory
            let perRow = strip ? max(cells.count, 1) : 2
            if perRow != knobsPerRow {
                knobsPerRow = perRow
                arrangeKnobs(perRow: perRow)
            }
            // Cheap per-pass tuning: only touches properties whose value actually changes.
            let spacing = knobSpacing(contentWidth: width - directionalLayoutMargins.leading - directionalLayoutMargins.trailing,
                                      perRow: perRow)
            for case let row as UIStackView in knobGrid.arrangedSubviews where row.spacing != spacing {
                row.spacing = spacing
            }
            let rootSpacing: CGFloat = strip && !wide ? 12 : 16
            if rootStack.spacing != rootSpacing { rootStack.spacing = rootSpacing }
        }
        super.layoutSubviews()
    }

    /// From this width (points) the knobs sit in one strip, unless the text size is an accessibility size.
    static let stripWidth: CGFloat = 370

    private var knobsPerRow: Int?

    /// Gap between knob cells: tight enough on a phone that the knobs keep most of the width, roomier once
    /// each cell can already hold the preferred 96 pt knob.
    private func knobSpacing(contentWidth: CGFloat, perRow: Int) -> CGFloat {
        guard perRow > 1, contentWidth > 0 else { return 12 }
        let gaps = CGFloat(perRow - 1)
        let roomy: CGFloat = 16, tight: CGFloat = 6
        if (contentWidth - gaps * roomy) / CGFloat(perRow) >= Self.preferredKnob { return roomy }
        // Spend whatever the preferred knobs leave over on gaps, within tight...roomy.
        let spare = (contentWidth - CGFloat(perRow) * Self.preferredKnob) / gaps
        return min(roomy, max(tight, spare))
    }

    private func arrangeBenchmark(wide: Bool) {
        benchRow.axis = wide ? .horizontal : .vertical
        benchRow.alignment = wide ? .center : .leading
        // The result panel runs full width under the button when compact, and fills the rest beside it when wide.
        resultPanelFullWidth?.isActive = !wide
    }

    private func arrangeKnobs(perRow: Int) {
        guard !cells.isEmpty else { return }
        for row in knobGrid.arrangedSubviews { row.removeFromSuperview() }
        var index = 0
        while index < cells.count {
            let slice = Array(cells[index..<min(index + perRow, cells.count)])
            let row = UIStackView(arrangedSubviews: slice)
            row.axis = .horizontal
            row.distribution = .fillEqually
            row.alignment = .top
            row.spacing = 12
            // An odd last row keeps its knob the same width as the rest.
            for _ in slice.count..<perRow { row.addArrangedSubview(UIView()) }
            knobGrid.addArrangedSubview(row)
            index += perRow
        }
    }
}

// MARK: - Knob

/// A rotary knob for one numeric dial. Drag up / down from its middle, or around it to turn (the angle you
/// sweep is the change, so it never jumps to the finger), or use VoiceOver's adjustable swipes. Sends `.valueChanged` for each
/// change from the user; `setValue(_:)` moves it silently.
@MainActor
final class CurrentsKnob: UIControl {
    let dialID: String
    let title: String
    let minimum: Double
    let maximum: Double
    let step: Double
    let defaultValue: Double
    /// The look's spec; `Dials.clamp` on it is the one place a value is fitted to range and step.
    private let spec: DialSpec
    /// Display decimals for the step (the spec's, or 1/100 of the range when it has none).
    private let decimals: Int
    private(set) var value: Double

    /// Unsnapped position (0...1) during a drag, so slow turns still add up across steps.
    private var dragFraction: Double = 0
    private var lastPoint: CGPoint?
    /// Set when the drag began on the knob's middle: it slides up / down instead of turning.
    private var slidesVertically = false
    private var isActive = false { didSet { if isActive != oldValue { updateActiveLook() } } }
    private let haptics = UISelectionFeedbackGenerator()

    private let trackLayer = CAShapeLayer()
    private let valueGradient = CAGradientLayer()
    private let valueMask = CAShapeLayer()
    private let faceLayer = CAGradientLayer()
    private let faceMask = CAShapeLayer()
    private let faceRim = CAShapeLayer()
    private let pointerLayer = CAShapeLayer()
    private let defaultTick = CAShapeLayer()
    private let valueLabel = UILabel()

    private var arcRadius: CGFloat = 0
    private var faceRadius: CGFloat = 0

    /// 0 sits at the lower left, 1 at the lower right, turning clockwise over the top.
    private static let startAngle = CGFloat.pi * 0.75
    private static let sweep = CGFloat.pi * 1.5

    /// Nil unless the spec is a number dial with a finite min < max.
    init?(spec: DialSpec) {
        guard spec.type == .number, let lo = spec.min, let hi = spec.max,
              lo.isFinite, hi.isFinite, hi > lo else { return nil }
        let step: Double
        if let given = spec.step, given.isFinite, given > 0 { step = given } else { step = (hi - lo) / 100 }
        dialID = spec.id
        title = spec.displayLabel
        minimum = lo
        maximum = hi
        self.step = step
        decimals = Self.decimals(for: step)
        self.spec = spec
        defaultValue = Dials.clamp(spec, spec.default).number ?? lo
        value = defaultValue
        super.init(frame: .zero)
        build()
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("init(coder:) is not supported") }

    /// Moves the knob without sending `.valueChanged`.
    func setValue(_ newValue: Double) { apply(newValue, fromUser: false) }

    /// The value as the knob shows it, with as many decimals as the step needs.
    var formattedValue: String { format(value) }

    // MARK: Build

    private func build() {
        backgroundColor = .clear
        isAccessibilityElement = true
        accessibilityTraits = .adjustable
        accessibilityLabel = title
        accessibilityIdentifier = "knob-\(dialID)"
        accessibilityHint = "Range \(format(minimum)) to \(format(maximum)), default \(format(defaultValue))."
        accessibilityCustomActions = [
            UIAccessibilityCustomAction(name: "Reset to default") { [weak self] _ in
                guard let self else { return false }
                self.apply(self.defaultValue, fromUser: true)
                return true
            },
        ]

        trackLayer.fillColor = nil
        trackLayer.strokeColor = Palette.track.cgColor
        trackLayer.lineCap = .round
        layer.addSublayer(trackLayer)

        valueGradient.type = .conic
        valueGradient.colors = [Palette.violet.cgColor, Palette.pink.cgColor, Palette.pink.cgColor]
        valueGradient.locations = [0, 0.75, 1]
        valueGradient.startPoint = CGPoint(x: 0.5, y: 0.5)
        // Conic gradients begin along the line from startPoint to endPoint: aim it at the arc's start.
        valueGradient.endPoint = CGPoint(x: 0.5 + 0.5 * cos(Self.startAngle), y: 0.5 + 0.5 * sin(Self.startAngle))
        valueMask.fillColor = nil
        valueMask.strokeColor = UIColor.white.cgColor
        valueMask.lineCap = .round
        valueGradient.mask = valueMask
        layer.addSublayer(valueGradient)

        defaultTick.fillColor = Palette.secondary.withAlphaComponent(0.55).cgColor
        layer.addSublayer(defaultTick)

        faceLayer.colors = [Palette.faceTop.cgColor, Palette.faceBottom.cgColor]
        faceLayer.startPoint = CGPoint(x: 0.5, y: 0)
        faceLayer.endPoint = CGPoint(x: 0.5, y: 1)
        faceLayer.mask = faceMask
        layer.addSublayer(faceLayer)

        faceRim.fillColor = nil
        faceRim.lineWidth = 1
        layer.addSublayer(faceRim)

        pointerLayer.strokeColor = Palette.text.cgColor
        pointerLayer.lineCap = .round
        layer.addSublayer(pointerLayer)

        valueLabel.textAlignment = .center
        valueLabel.textColor = Palette.text
        valueLabel.adjustsFontSizeToFitWidth = true
        valueLabel.minimumScaleFactor = 0.6
        valueLabel.isAccessibilityElement = false
        addSubview(valueLabel)

        let press = UILongPressGestureRecognizer(target: self, action: #selector(handlePress(_:)))
        // Grab at once, and keep it for any distance: a knob turn shouldn't scroll the page.
        press.minimumPressDuration = 0
        press.allowableMovement = .greatestFiniteMagnitude
        addGestureRecognizer(press)

        updateActiveLook()
        updateValueDisplay()
    }

    // MARK: Layout and drawing

    override func layoutSubviews() {
        super.layoutSubviews()
        let side = min(bounds.width, bounds.height)
        guard side > 0 else { return }
        let center = CGPoint(x: bounds.midX, y: bounds.midY)
        let lineWidth = max(4, side * 0.075)
        let tickGap = lineWidth * 0.9
        arcRadius = side / 2 - tickGap - lineWidth / 2
        faceRadius = max(4, arcRadius - lineWidth * 1.35)

        CATransaction.begin()
        CATransaction.setDisableActions(true)
        trackLayer.lineWidth = lineWidth
        trackLayer.path = UIBezierPath(arcCenter: center, radius: arcRadius, startAngle: Self.startAngle,
                                       endAngle: Self.startAngle + Self.sweep, clockwise: true).cgPath
        valueGradient.frame = bounds
        valueMask.frame = valueGradient.bounds
        valueMask.lineWidth = lineWidth

        let tickAngle = angle(forFraction: fraction(of: defaultValue))
        let tickRadius = arcRadius + lineWidth / 2 + tickGap / 2
        let tickSize = max(2.5, lineWidth * 0.42)
        let tickCenter = CGPoint(x: center.x + cos(tickAngle) * tickRadius, y: center.y + sin(tickAngle) * tickRadius)
        defaultTick.path = UIBezierPath(ovalIn: CGRect(x: tickCenter.x - tickSize / 2, y: tickCenter.y - tickSize / 2,
                                                       width: tickSize, height: tickSize)).cgPath

        let faceRect = CGRect(x: center.x - faceRadius, y: center.y - faceRadius, width: faceRadius * 2, height: faceRadius * 2)
        faceLayer.frame = faceRect
        faceMask.path = UIBezierPath(ovalIn: CGRect(origin: .zero, size: faceRect.size)).cgPath
        faceRim.path = UIBezierPath(ovalIn: faceRect.insetBy(dx: 0.5, dy: 0.5)).cgPath
        pointerLayer.lineWidth = max(2, side * 0.026)
        CATransaction.commit()

        let labelWidth = faceRadius * 1.3
        valueLabel.font = UIFont.monospacedDigitSystemFont(ofSize: max(11, faceRadius * 0.42), weight: .semibold)
        valueLabel.frame = CGRect(x: center.x - labelWidth / 2, y: center.y - faceRadius * 0.32,
                                  width: labelWidth, height: faceRadius * 0.64)
        updateValueDisplay()
    }

    private func updateValueDisplay() {
        valueLabel.text = formattedValue
        accessibilityValue = formattedValue
        guard arcRadius > 0 else { return }
        let center = CGPoint(x: bounds.midX, y: bounds.midY)
        let current = fraction(of: value)
        // A range across zero fills from zero, so a negative flow angle reads as negative.
        let origin = minimum < 0 && maximum > 0 ? fraction(of: 0) : 0
        let from = angle(forFraction: min(origin, current))
        let to = angle(forFraction: max(origin, current))
        let pointerAngle = angle(forFraction: current)

        CATransaction.begin()
        CATransaction.setDisableActions(true)
        valueMask.path = UIBezierPath(arcCenter: center, radius: arcRadius, startAngle: from, endAngle: to, clockwise: true).cgPath
        let pointer = UIBezierPath()
        pointer.move(to: CGPoint(x: center.x + cos(pointerAngle) * faceRadius * 0.6,
                                 y: center.y + sin(pointerAngle) * faceRadius * 0.6))
        pointer.addLine(to: CGPoint(x: center.x + cos(pointerAngle) * faceRadius * 0.86,
                                    y: center.y + sin(pointerAngle) * faceRadius * 0.86))
        pointerLayer.path = pointer.cgPath
        CATransaction.commit()
    }

    private func updateActiveLook() {
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        faceRim.strokeColor = (isActive ? Palette.violet.withAlphaComponent(0.8) : UIColor.white.withAlphaComponent(0.08)).cgColor
        pointerLayer.strokeColor = (isActive ? Palette.pinkLight : Palette.text).cgColor
        CATransaction.commit()
    }

    override var isEnabled: Bool {
        didSet { alpha = isEnabled ? 1 : 0.45 }
    }

    // MARK: Touch

    @objc private func handlePress(_ gesture: UILongPressGestureRecognizer) {
        guard isEnabled else { return }
        let point = gesture.location(in: self)
        switch gesture.state {
        case .began:
            dragFraction = fraction(of: value)
            lastPoint = point
            // Grabbed on the face's middle: slide up / down. Grabbed further out: turn around the dial.
            let side = min(bounds.width, bounds.height)
            slidesVertically = hypot(point.x - bounds.midX, point.y - bounds.midY) < side * 0.25
            isActive = true
            haptics.prepare()
        case .changed:
            guard let last = lastPoint else { lastPoint = point; return }
            let delta: Double
            if slidesVertically {
                // Up raises; two knob-heights of travel cover the whole range.
                let side = min(bounds.width, bounds.height)
                guard side > 0 else { return }
                delta = Double((last.y - point.y) / (side * 2))
            } else {
                // Too near the middle to read an angle: wait until the finger leaves it.
                guard let from = touchAngle(at: last), let to = touchAngle(at: point) else { lastPoint = point; return }
                var turn = to - from
                if turn > .pi { turn -= 2 * .pi }
                if turn < -.pi { turn += 2 * .pi }
                delta = Double(turn / Self.sweep)
            }
            lastPoint = point
            dragFraction = min(1, max(0, dragFraction + delta))
            apply(minimum + dragFraction * (maximum - minimum), fromUser: true)
        default:
            lastPoint = nil
            isActive = false
        }
    }

    private func touchAngle(at point: CGPoint) -> CGFloat? {
        let dx = point.x - bounds.midX, dy = point.y - bounds.midY
        guard hypot(dx, dy) > min(bounds.width, bounds.height) * 0.12 else { return nil }
        return atan2(dy, dx)
    }

    // MARK: Accessibility

    override func accessibilityIncrement() { apply(value + accessibilityStep, fromUser: true) }
    override func accessibilityDecrement() { apply(value - accessibilityStep, fromUser: true) }

    /// About 1/50 of the range, in whole steps, so a VoiceOver swipe is a visible move.
    private var accessibilityStep: Double {
        let steps = max(1, ((maximum - minimum) / 50 / step).rounded())
        return steps * step
    }

    // MARK: Values

    private func apply(_ newValue: Double, fromUser: Bool) {
        guard newValue.isFinite else { return }
        guard let snapped = Dials.clamp(spec, .number(newValue)).number, snapped != value else { return }
        let old = value
        value = snapped
        updateValueDisplay()
        guard fromUser else { return }
        let crossedDefault = (old < defaultValue && snapped >= defaultValue) || (old > defaultValue && snapped <= defaultValue)
        if crossedDefault || snapped == minimum || snapped == maximum {
            haptics.selectionChanged()
            haptics.prepare()
        }
        sendActions(for: .valueChanged)
    }

    private func fraction(of value: Double) -> Double {
        min(1, max(0, (value - minimum) / (maximum - minimum)))
    }

    private func angle(forFraction fraction: Double) -> CGFloat {
        Self.startAngle + Self.sweep * CGFloat(fraction)
    }

    private func format(_ number: Double) -> String {
        let text = String(format: "%.\(decimals)f", number)
        // No "-0" or "-0.00".
        if text.hasPrefix("-"), Double(text) == 0 { return String(text.dropFirst()) }
        return text
    }

    private static func decimals(for step: Double) -> Int {
        var places = 0
        var scaled = step
        while places < 6, abs(scaled - scaled.rounded()) > 1e-7 * max(1, abs(scaled)) {
            scaled *= 10
            places += 1
        }
        return places
    }
}

// MARK: - Palette

/// Dark graphite with the cover's violet ink and hot pink stream, kept legible on the dark.
private enum Palette {
    static let graphite = rgb(0x131216)
    static let panel = rgb(0x1D1B22)
    static let hairline = rgb(0x2C2933)
    static let track = rgb(0x2A2731)
    static let faceTop = rgb(0x36323F)
    static let faceBottom = rgb(0x1A181F)
    static let violet = rgb(0xB99CF2)
    static let pink = rgb(0xFF5A93)
    static let pinkLight = rgb(0xFF9CC0)
    static let text = rgb(0xF3EFF8)
    static let secondary = rgb(0xA9A2B6)

    private static func rgb(_ hex: UInt32) -> UIColor {
        UIColor(red: CGFloat((hex >> 16) & 0xFF) / 255,
                green: CGFloat((hex >> 8) & 0xFF) / 255,
                blue: CGFloat(hex & 0xFF) / 255,
                alpha: 1)
    }
}
