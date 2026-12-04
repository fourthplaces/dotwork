import AppKit
import LayerThingEngine

/// The right-hand pane: the selected canvas's dials, grouped into sections, with roll and reset.
/// The simple mode of fiddling; Claude does the same through MCP.
///
/// Plain AppKit views in a stack. Each row watches only what it shows and changes only its own
/// controls, so scrolling moves views that are already built.
final class DialsViewController: NSViewController {
    private let board: BoardModel
    private var content: NSView?

    private enum Showing: Equatable {
        case canvas(String)
        case noCanvases
        case noSelection
    }
    private var showing: Showing?

    init(board: BoardModel) {
        self.board = board
        super.init(nibName: nil, bundle: nil)
    }

    @available(*, unavailable) required init?(coder: NSCoder) { fatalError() }

    override func loadView() {
        view = NSView()
        track({ [weak self] in self?.read() }, { [weak self] in self?.show($0) })
    }

    private func read() -> Showing {
        if let canvas = board.selected { return .canvas(canvas.id) }
        return board.pageCanvases.isEmpty ? .noCanvases : .noSelection
    }

    private func show(_ new: Showing) {
        guard new != showing else { return }
        showing = new
        content?.removeFromSuperview()
        let next: NSView
        switch new {
        case .canvas:
            guard let canvas = board.selected else { return }
            next = CanvasDialsView(canvas: canvas)
        case .noCanvases:
            // Up the responder chain to the window controller, as the Canvas menu does.
            let look = NSButton(title: "Add Look…", target: nil, action: #selector(BoardWindowController.addLook(_:)))
            let page = NSButton(title: "Add Web Page…", target: nil, action: #selector(BoardWindowController.addWebPage(_:)))
            for button in [look, page] {
                button.controlSize = .small
                button.bezelStyle = .push
            }
            next = QuietEmptyView(title: "No Canvases", buttons: [look, page])
        case .noSelection:
            next = QuietEmptyView(title: "No Selection")
        }
        next.translatesAutoresizingMaskIntoConstraints = false
        view.addSubview(next)
        NSLayoutConstraint.activate([
            next.leadingAnchor.constraint(equalTo: view.leadingAnchor), next.trailingAnchor.constraint(equalTo: view.trailingAnchor),
            next.topAnchor.constraint(equalTo: view.safeAreaLayoutGuide.topAnchor), next.bottomAnchor.constraint(equalTo: view.bottomAnchor),
        ])
        content = next
    }
}

/// One canvas: the fixed header, then its notes and dial sections, which scroll.
final class CanvasDialsView: NSView {
    private let canvas: CanvasModel
    private let scroll = NSScrollView()
    private let sections = PanelStyle.column([], spacing: 0)
    private let empty = NSView()

    /// What decides which rows exist. Values inside the rows are theirs to watch.
    private struct Shape: Equatable {
        var dials: [DialSpec]
        var hasNotes: Bool
        var hasStates: Bool
        var isReady: Bool
        var isPage: Bool
    }
    private var shape: Shape?

    init(canvas: CanvasModel) {
        self.canvas = canvas
        super.init(frame: .zero)
        let header = PanelHeaderView(canvas: canvas)
        // A fixed height: without one the rule and the scroll view share the space any way they like,
        // and the rule can take all of it.
        let rule = RuleView()
        let document = FlippedView()
        document.translatesAutoresizingMaskIntoConstraints = false
        sections.translatesAutoresizingMaskIntoConstraints = false
        document.addSubview(sections)
        scroll.documentView = document
        scroll.drawsBackground = false
        scroll.hasVerticalScroller = true
        scroll.autohidesScrollers = true
        scroll.borderType = .noBorder
        for view in [header, rule, scroll, empty] as [NSView] {
            view.translatesAutoresizingMaskIntoConstraints = false
            addSubview(view)
        }
        NSLayoutConstraint.activate([
            header.topAnchor.constraint(equalTo: topAnchor), header.leadingAnchor.constraint(equalTo: leadingAnchor),
            header.trailingAnchor.constraint(equalTo: trailingAnchor),
            rule.topAnchor.constraint(equalTo: header.bottomAnchor), rule.leadingAnchor.constraint(equalTo: leadingAnchor),
            rule.trailingAnchor.constraint(equalTo: trailingAnchor),
            scroll.topAnchor.constraint(equalTo: rule.bottomAnchor), scroll.leadingAnchor.constraint(equalTo: leadingAnchor),
            scroll.trailingAnchor.constraint(equalTo: trailingAnchor), scroll.bottomAnchor.constraint(equalTo: bottomAnchor),
            empty.topAnchor.constraint(equalTo: rule.bottomAnchor), empty.leadingAnchor.constraint(equalTo: leadingAnchor),
            empty.trailingAnchor.constraint(equalTo: trailingAnchor), empty.bottomAnchor.constraint(equalTo: bottomAnchor),
            document.topAnchor.constraint(equalTo: scroll.contentView.topAnchor),
            document.leadingAnchor.constraint(equalTo: scroll.contentView.leadingAnchor),
            document.widthAnchor.constraint(equalTo: scroll.contentView.widthAnchor),
            sections.topAnchor.constraint(equalTo: document.topAnchor), sections.leadingAnchor.constraint(equalTo: document.leadingAnchor),
            sections.trailingAnchor.constraint(equalTo: document.trailingAnchor), sections.bottomAnchor.constraint(equalTo: document.bottomAnchor),
        ])
        track({ [weak self] in self?.read() }, { [weak self] in self?.show($0) })
    }

    @available(*, unavailable) required init?(coder: NSCoder) { fatalError() }

    private func read() -> Shape {
        var ready = false
        if case .ready = canvas.status { ready = true }
        return Shape(dials: canvas.dialSpecs.filter { $0.hidden != true }, hasNotes: PanelNotesView.shows(canvas),
                     hasStates: StatesModel.shows(canvas), isReady: ready, isPage: canvas.spec.url != nil)
    }

    private func show(_ new: Shape) {
        guard new != shape else { return }
        shape = new
        rebuild(new)
    }

    private func add(_ view: NSView) {
        sections.addArrangedSubview(view)
        view.widthAnchor.constraint(equalTo: sections.widthAnchor).isActive = true
    }

    private func addRule() {
        let rule = RuleView()
        let holder = NSView()
        rule.translatesAutoresizingMaskIntoConstraints = false
        holder.addSubview(rule)
        NSLayoutConstraint.activate([
            rule.leadingAnchor.constraint(equalTo: holder.leadingAnchor, constant: PanelStyle.inset),
            rule.trailingAnchor.constraint(equalTo: holder.trailingAnchor, constant: -PanelStyle.inset),
            rule.topAnchor.constraint(equalTo: holder.topAnchor), rule.bottomAnchor.constraint(equalTo: holder.bottomAnchor),
        ])
        add(holder)
    }

    private func rebuild(_ shape: Shape) {
        sections.arrangedSubviews.forEach { sections.removeArrangedSubview($0); $0.removeFromSuperview() }
        empty.subviews.forEach { $0.removeFromSuperview() }
        let groups = Self.groups(shape.dials)
        let hasDials = shape.hasStates || !groups.isEmpty
        let noDials = shape.isPage ? "This page has no dials." : "This look has no dials."
        scroll.isHidden = !(shape.hasNotes || hasDials)
        empty.isHidden = !scroll.isHidden || !shape.isReady
        if scroll.isHidden {
            if shape.isReady { fillEmpty(noDials) }
            return
        }
        if shape.hasNotes {
            add(PanelNotesView(canvas: canvas))
            if hasDials { addRule() }
        }
        if shape.hasStates {
            add(PanelStatesView(canvas: canvas))
            if !groups.isEmpty { addRule() }
        }
        for (index, group) in groups.enumerated() {
            if index > 0 { addRule() }
            add(section(group.name, group.dials))
        }
        if !hasDials, shape.isReady {
            let note = QuietEmptyView(title: noDials)
            note.heightAnchor.constraint(equalToConstant: 80).isActive = true
            add(note)
        }
    }

    private func fillEmpty(_ title: String) {
        let note = QuietEmptyView(title: title)
        note.translatesAutoresizingMaskIntoConstraints = false
        empty.addSubview(note)
        NSLayoutConstraint.activate([
            note.leadingAnchor.constraint(equalTo: empty.leadingAnchor), note.trailingAnchor.constraint(equalTo: empty.trailingAnchor),
            note.topAnchor.constraint(equalTo: empty.topAnchor), note.bottomAnchor.constraint(equalTo: empty.bottomAnchor),
        ])
    }

    /// A titled group of dial rows.
    private func section(_ name: String, _ dials: [DialSpec]) -> NSView {
        let title = PanelStyle.label(name, font: PanelStyle.subheadlineBold)
        let rows: [NSView] = dials.map { DialRowView(spec: $0, canvas: canvas) }
        let stack = PanelStyle.column([title] + rows, spacing: PanelStyle.rowSpacing)
        for row in rows { row.widthAnchor.constraint(equalTo: stack.widthAnchor).isActive = true }
        let holder = NSView()
        stack.translatesAutoresizingMaskIntoConstraints = false
        holder.addSubview(stack)
        let inset = PanelStyle.inset
        NSLayoutConstraint.activate([
            stack.leadingAnchor.constraint(equalTo: holder.leadingAnchor, constant: inset), stack.trailingAnchor.constraint(equalTo: holder.trailingAnchor, constant: -inset),
            stack.topAnchor.constraint(equalTo: holder.topAnchor, constant: inset), stack.bottomAnchor.constraint(equalTo: holder.bottomAnchor, constant: -inset),
        ])
        return holder
    }

    /// Visible dials by group, sections in first-seen order, dials in look order.
    static func groups(_ dials: [DialSpec]) -> [(name: String, dials: [DialSpec])] {
        var order: [String] = []
        var byGroup: [String: [DialSpec]] = [:]
        for dial in dials {
            let group = dial.group ?? "Dials"
            if byGroup[group] == nil { order.append(group) }
            byGroup[group, default: []].append(dial)
        }
        return order.map { ($0, byGroup[$0] ?? []) }
    }
}
