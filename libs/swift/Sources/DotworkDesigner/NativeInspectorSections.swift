import Foundation
import SwiftUI
#if os(macOS)
import AppKit
#endif

/// Collapsible `KitSection` stack mirroring Web Studio's right panel (Layout · Spacing · Size ·
/// Position · Typography · Fill · Border · Effects · Flex Child · Computed). Fields appear
/// progressively per `display` / `position`; disclosure is per-selection view state. Every edit is
/// one `.pcAuthoring(NativePcAuthoringIntent)`; variant scope is `.pcActiveVariantsChanged`.
/// Read-only / fallback-preview nodes can expand/collapse sections but render controls locked.
struct PaperclipNodeInspector: View {
    let node: PcInspectedNodeSnapshot
    let activePcPath: String?
    let dispatch: @MainActor (NativeStudioEvent) -> Void

    @State private var customVariant = ""
    /// Per-selection expand/collapse overrides; reset only when `node.virtId` changes.
    @State private var disclosure = InspectorDisclosureState()

    private var locked: Bool {
        node.isReadOnly || node.isFallbackPreview
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            if locked {
                KitBanner(
                    tone: .warn,
                    icon: { KitGlyph(systemName: "lock", scale: .xs) },
                    action: { EmptyView() }
                ) {
                    Text(node.isFallbackPreview
                        ? "Fallback preview — styles are read-only."
                        : "Read-only layer — open its source file to edit.")
                }
            }
            variantScopeBar
            if !node.availableModes.isEmpty {
                modeBar
                    .disabled(locked)
            }
            identitySection
            ForEach(CssInspectorSection.all) { section in
                cssSection(section)
            }
            if !node.activeStyles.isEmpty {
                computedSection
            }
        }
    }

    // MARK: Collapsible sections (view state only — headers stay live when locked)

    private func isExpanded(_ key: CssInspectorSection.Key, default fallback: Bool) -> Bool {
        disclosure.isExpanded(key, selection: node.virtId, default: fallback)
    }

    private func header(_ title: String, key: CssInspectorSection.Key, default fallback: Bool) -> some View {
        InspectorSectionHeader(title: title, expanded: isExpanded(key, default: fallback)) {
            disclosure.toggle(key, selection: node.virtId, default: fallback)
        }
    }

    private func cssSection(_ section: CssInspectorSection) -> some View {
        let fallback = section.defaultExpanded(for: node)
        let expanded = isExpanded(section.key, default: fallback)
        let fields = section.visibleFields(for: node)
        let gridAt = section.alignGridInsertionIndex(for: node)
        return KitSection(
            title: { header(section.title, key: section.key, default: fallback) },
            actions: { EmptyView() }
        ) {
            if expanded {
                // `Group` keeps rows as direct `KitSection` body children (Kit gap rhythm).
                Group {
                    ForEach(Array(fields.enumerated()), id: \.element.id) { index, field in
                        if index == gridAt {
                            FlexAlignPresetRow(node: node, dispatch: dispatch)
                        }
                        CssFieldRow(field: field, node: node, dispatch: dispatch)
                    }
                    if gridAt == fields.count {
                        FlexAlignPresetRow(node: node, dispatch: dispatch)
                    }
                    if section.showsBoxModel {
                        InspectorBoxModel(node: node, dispatch: dispatch)
                    }
                }
                .disabled(locked)
            }
        }
    }

    // MARK: Variant scope (`.pcActiveVariantsChanged`)

    /// Combos the node already declares styles under, plus the active one.
    private var knownCombos: [[String]] {
        var seen: Set<[String]> = []
        var out: [[String]] = []
        func add(_ combo: [String]) {
            guard !combo.isEmpty, seen.insert(combo).inserted else { return }
            out.append(combo)
        }
        add(node.activeVariants)
        for key in node.propertyStacks.keys.sorted() {
            node.propertyStacks[key]?.layers.forEach { add($0.variantCombo) }
        }
        for key in node.styles.keys.sorted() {
            if let combo = node.styles[key]?.variantCombo { add(combo) }
        }
        return out
    }

    private var variantScopeBar: some View {
        KitVariantScopeBar(
            scoped: !node.activeVariants.isEmpty,
            label: { Text("Variant") },
            trailing: {
                KitInput(state: .idle, leading: { EmptyView() }, trailing: { EmptyView() }) {
                    TextField("custom", text: $customVariant)
                        .textFieldStyle(.plain)
                        .onSubmit { addCustomVariant() }
                        .accessibilityLabel("Custom variant name")
                }
            }
        ) {
            chip("Base", active: node.activeVariants.isEmpty, tone: .prop) {
                dispatch(.pcActiveVariantsChanged([]))
            }
            ForEach(knownCombos, id: \.self) { combo in
                chip(combo.joined(separator: " + "), active: combo == node.activeVariants, tone: .prop) {
                    dispatch(.pcActiveVariantsChanged(combo))
                }
            }
        }
        .accessibilityElement(children: .contain)
        .accessibilityLabel("Variant Scope")
    }

    private func addCustomVariant() {
        let name = customVariant.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !name.isEmpty else { return }
        customVariant = ""
        guard !node.activeVariants.contains(name) else { return }
        dispatch(.pcActiveVariantsChanged(node.activeVariants + [name]))
    }

    // MARK: Modes (`.setModes`, reflects `node.modes`)

    private var modeBar: some View {
        KitVariantScopeBar(
            scoped: !node.modes.isEmpty,
            label: { Text("Mode") },
            trailing: { EmptyView() }
        ) {
            chip("Default", active: node.modes.isEmpty, tone: .accent) {
                dispatch(.pcAuthoring(.setModes([])))
            }
            ForEach(node.availableModes, id: \.refPath) { mode in
                let active = node.modes.contains(mode.refPath)
                chip(mode.label.isEmpty ? mode.refPath : mode.label, active: active, tone: .accent) {
                    let next = active ? node.modes.filter { $0 != mode.refPath } : node.modes + [mode.refPath]
                    dispatch(.pcAuthoring(.setModes(next)))
                }
                .help(mode.refPath)
            }
        }
        .accessibilityElement(children: .contain)
        .accessibilityLabel("Modes")
    }

    private func chip(_ title: String, active: Bool, tone: KitBadgeTone, action: @escaping @MainActor () -> Void) -> some View {
        Button {
            action()
        } label: {
            KitBadge(tone: active ? tone : .neutral, icon: { EmptyView() }) {
                Text(title)
            }
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .accessibilityLabel(title)
        .accessibilityAddTraits(active ? .isSelected : [])
    }

    // MARK: Identity / computed

    private var identitySection: some View {
        KitSection(
            title: { SectionTitle(text: "SELECTION") },
            actions: {
                KitBadge(tone: .prop, icon: { EmptyView() }) {
                    Text(node.kind.uppercased())
                }
                if let src = node.sourceFile, !PcPath.same(src, activePcPath) {
                    ChromeIconButton(systemImage: "arrow.up.forward.square", label: "Open \(src)", size: .xs) {
                        dispatch(.pcFileSelected(src))
                    }
                }
            }
        ) {
            KitText(role: .caption, tone: .primary, weight: .semibold) {
                Text(node.name)
                    .lineLimit(1)
            }
            if let src = node.sourceFile {
                KitText(role: .mono, tone: .muted) {
                    Text(src)
                        .lineLimit(1)
                        .truncationMode(.middle)
                }
            }
        }
    }

    private var computedSection: some View {
        KitSection(
            title: { header("COMPUTED STYLES (\(node.activeStyles.count))", key: .computed, default: false) },
            actions: { EmptyView() }
        ) {
            if isExpanded(.computed, default: false) {
                ForEach(node.activeStyles.keys.sorted(), id: \.self) { prop in
                    let info = CssPropertyInfo(node: node, property: prop)
                    KitFieldRow(
                        provenance: info.provenance,
                        label: {
                            Text(prop)
                                .lineLimit(1)
                                .truncationMode(.middle)
                        }
                    ) {
                        KitText(role: .mono, tone: .secondary) {
                            Text(info.resolved)
                                .lineLimit(1)
                                .truncationMode(.tail)
                        }
                    }
                    .help(info.summary)
                    .accessibilityElement(children: .combine)
                }
            }
        }
    }
}

// MARK: - Resolved provenance for one property

/// Pure projection of `propertyStacks` / `styles` / `tokenRefs` for one property under the active variant scope.
struct CssPropertyInfo {
    let property: String
    let winning: PcPropertyLayerSnapshot?
    let evaluated: PcEvaluatedValueSnapshot?
    let tokenRef: String?
    let rawExpr: String?
    let resolved: String
    let isLocal: Bool

    init(node: PcInspectedNodeSnapshot, property: String) {
        self.property = property
        winning = node.propertyStacks[property]?.winningLayer
        evaluated = node.styles[property]
        tokenRef = node.tokenRefs[property] ?? winning?.tokenRef ?? evaluated?.tokenRef
        rawExpr = winning?.rawExpr ?? node.authoredStyles[property]
        resolved = evaluated?.displayValue ?? winning?.displayValue ?? node.activeStyles[property] ?? ""
        isLocal = node.hasLocalStyleDeclaration(property, variantCombo: node.activeVariants)
            ?? (node.authoredStyles[property] != nil)
    }

    var originKind: String? { winning?.originKind ?? evaluated?.originKind }

    var provenance: KitFieldRowProvenance {
        if tokenRef != nil { return .variable }
        if isLocal { return .local }
        switch originKind {
        case "override", "variantStyle": return .overridden
        case "platformDefault": return .default
        case nil: return resolved.isEmpty ? .default : .inherited
        default: return .inherited
        }
    }

    /// Editable text: authored source when declared here, else the resolved value.
    var editableText: String {
        isLocal ? (rawExpr ?? resolved) : resolved
    }

    /// Resolved literal usable to replace a token binding (`nil` when it is not a literal).
    var resolvedLiteral: PcExpr? {
        guard !resolved.isEmpty, !resolved.hasPrefix("var(") else { return nil }
        if case .variable? = PcExpr.parseInspectorInput(resolved) { return nil }
        return PcExpr.parseInspectorInput(resolved)
    }

    var summary: String {
        var parts = ["\(property): \(resolved)"]
        if let origin = originKind { parts.append("origin \(origin)") }
        if let combo = winning?.variantCombo ?? evaluated?.variantCombo, !combo.isEmpty {
            parts.append("variant \(combo.joined(separator: " + "))")
        }
        if let path = winning?.overridePath ?? evaluated?.overridePath, !path.isEmpty {
            parts.append("override \(path.joined(separator: "."))")
        }
        if let status = winning?.statusKind, status != "active" { parts.append(status) }
        if let tokenRef { parts.append("token \(tokenRef)") }
        return parts.joined(separator: " · ")
    }
}

// MARK: - One CSS property row (tinted label → details · value / token pill)

/// No persistent link/reset buttons: the tinted label opens one anchored popover (details or token picker),
/// Option-click (macOS) resets a local declaration, and the context menu carries the same actions.
private struct CssFieldRow: View {
    let field: CssInspectorField
    let node: PcInspectedNodeSnapshot
    let dispatch: @MainActor (NativeStudioEvent) -> Void

    @State private var route: NativePropertyPopoverRoute?
    @State private var hovering = false
    @Environment(\.nativeCssScrub) private var scrub

    #if os(macOS)
    private static let optionClickResets = true
    #else
    private static let optionClickResets = false
    #endif

    var body: some View {
        let info = CssPropertyInfo(node: node, property: field.property)
        KitFieldRow(provenance: info.provenance, label: { labelButton(info) }) {
            if let ref = info.tokenRef {
                Button {
                    route = .bind
                } label: {
                    KitTokenPill(
                        leading: { KitGlyph(systemName: "circle.hexagongrid", scale: .xs) },
                        name: {
                            Text(ref)
                                .lineLimit(1)
                                .truncationMode(.middle)
                        },
                        value: {
                            KitText(role: .mono, tone: .muted) {
                                Text(info.resolved)
                                    .lineLimit(1)
                                    .truncationMode(.tail)
                            }
                        }
                    )
                    .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                .layoutPriority(-1)
                .help("\(ref) = \(info.resolved) — click to change token")
                .accessibilityLabel("\(field.label) bound to token \(ref), \(info.resolved)")
                .accessibilityHint("Opens the token picker")
                .contextMenu { menuItems(info) }
                Spacer(minLength: 0)
            } else {
                control(info)
            }
        }
        // Selection change dismisses (also runs on appear, when nothing is open).
        .task(id: node.virtId) { route = nil }
    }

    private func labelButton(_ info: CssPropertyInfo) -> some View {
        Button {
            #if os(macOS)
            if NSEvent.modifierFlags.contains(.option), info.canReset {
                reset()
                return
            }
            #endif
            route = .detail
        } label: {
            Text(field.label)
                .underline(hovering)
                .lineLimit(1)
                .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .onHover { hovering = $0 }
        .help("\(info.labelHelp(optionClickResets: Self.optionClickResets))\n\(info.summary)")
        .accessibilityLabel(field.label)
        .accessibilityValue(info.resolved)
        .accessibilityHint("Shows property details")
        .contextMenu { menuItems(info) }
        .popover(isPresented: popoverShown, arrowEdge: .leading) { popoverContent(info) }
    }

    private var popoverShown: Binding<Bool> {
        Binding(get: { route != nil }, set: { if !$0 { route = nil } })
    }

    @ViewBuilder
    private func popoverContent(_ info: CssPropertyInfo) -> some View {
        switch route {
        case .bind:
            TokenBindForm(
                property: field.property,
                suggestions: Self.discoveredTokenRefs(node),
                onBind: { ref in
                    dispatch(.pcAuthoring(.bindToken(property: field.property, tokenRef: ref)))
                },
                onClose: { route = nil }
            )
        case .detail, nil:
            NativePropertyDetail(
                label: field.label,
                info: info,
                rows: CssPropertyInfo.layerRows(node, property: field.property),
                activeVariants: node.activeVariants,
                onBind: { route = .bind },
                onUnbind: { literal in
                    route = nil
                    setStyle(literal)
                },
                onReset: reset,
                onOpenFile: { file in
                    route = nil
                    dispatch(.pcFileSelected(file))
                },
                onPreviewVariant: { combo in dispatch(.pcActiveVariantsChanged(combo)) },
                onClose: { route = nil }
            )
        }
    }

    @ViewBuilder
    private func menuItems(_ info: CssPropertyInfo) -> some View {
        Button(info.bindActionTitle) { route = .bind }
        if let literal = info.unbindLiteral {
            Button("Unbind (keep \(info.resolved))") { setStyle(literal) }
        }
        if info.canReset {
            Button("Reset \(field.label)") { reset() }
        }
        Button("Inspect \(field.property)…") { route = .detail }
    }

    private func reset() {
        route = nil
        dispatch(.pcAuthoring(.resetStyles([field.property])))
    }

    @ViewBuilder
    private func control(_ info: CssPropertyInfo) -> some View {
        switch field.kind {
        case .text:
            if let scrub, NativeCssScrub.numeric(info.editableText) != nil {
                CssScrubHandle(
                    scrub: scrub, label: field.label, virtId: node.virtId,
                    property: field.property, raw: info.editableText, dispatch: dispatch
                )
            }
            StyleValueInput(label: field.label, value: info.editableText, placeholder: field.placeholder, onCommit: commit)
        case .color:
            StyleColorInput(label: field.label, value: info.editableText, placeholder: field.placeholder, onCommit: commit)
        case .choice(let options):
            // Short binary sets stay segmented; long sets use a compact native menu so the 280pt panel never clips.
            if options.count <= 3 && !options.contains(where: { $0.count > 7 }) {
                StyleSegmentBar(label: field.label, options: options, selected: info.resolved, onSelect: commit)
            } else {
                StyleChoiceMenu(
                    label: field.label,
                    options: options,
                    selected: info.resolved,
                    placeholder: field.placeholder,
                    onSelect: commit
                )
            }
        }
    }

    private func commit(_ raw: String) {
        guard let expr = PcExpr.parseInspectorInput(raw) else { return }
        setStyle(expr)
    }

    private func setStyle(_ expr: PcExpr) {
        dispatch(.pcAuthoring(.setStyles([NativePcStyleAssignment(property: field.property, value: expr)])))
    }

    /// Token refs already used anywhere on the inspected node (bindings + every stack layer).
    static func discoveredTokenRefs(_ node: PcInspectedNodeSnapshot) -> [String] {
        var refs = Set(node.tokenRefs.values)
        for stack in node.propertyStacks.values {
            for layer in stack.layers {
                if let ref = layer.tokenRef { refs.insert(ref) }
            }
        }
        for value in node.styles.values {
            if let ref = value.tokenRef { refs.insert(ref) }
        }
        return refs.sorted()
    }
}

// MARK: - Compact choice menu (`KitInput` label · native `Menu`)

/// Long keyword sets (display, position, align-self, …) as one flexible `KitInput`-styled native menu:
/// keyboard / VoiceOver accessible, width follows the `KitFieldRow` control column, never truncates options.
private struct StyleChoiceMenu: View {
    let label: String
    let options: [String]
    let selected: String
    let placeholder: String
    let onSelect: @MainActor (String) -> Void

    var body: some View {
        Menu {
            ForEach(options, id: \.self) { option in
                Button {
                    onSelect(option)
                } label: {
                    if option == selected.lowercased() {
                        Label(option, systemImage: "checkmark")
                    } else {
                        Text(option)
                    }
                }
            }
        } label: {
            KitInput(
                state: .idle,
                leading: { EmptyView() },
                trailing: { KitGlyph(systemName: "chevron.up.chevron.down", scale: .xs) }
            ) {
                Text(selected.isEmpty ? placeholder : selected)
                    .lineLimit(1)
                    .truncationMode(.tail)
            }
            .contentShape(Rectangle())
        }
        #if os(macOS)
        .menuStyle(.borderlessButton)
        #endif
        .menuIndicator(.hidden)
        .accessibilityLabel(label)
        .accessibilityValue(selected.isEmpty ? placeholder : selected)
        .help("\(label): \(selected.isEmpty ? placeholder : selected)")
    }
}

// MARK: - Numeric scrub handle (reversible live preview → one `.setStyles` on release)

/// Horizontal drag scrubs the value through `NativeCssScrub` (host previews only while dragging);
/// release commits exactly one `.pcAuthoring(.setStyles(...))`; Esc / selection / file change cancels.
private struct CssScrubHandle: View {
    @ObservedObject var scrub: NativeCssScrub
    let label: String
    let virtId: String
    let property: String
    let raw: String
    let dispatch: @MainActor (NativeStudioEvent) -> Void

    /// This gesture opened the active scrub (a cancelled scrub is not re-opened mid-drag).
    @State private var dragging = false

    private var isActive: Bool {
        scrub.active?.virtId == virtId && scrub.active?.property == property
    }

    var body: some View {
        KitGlyph(systemName: "arrow.left.and.right", scale: .xs)
            .foregroundColor(isActive ? ThemeTokens.accent : ThemeTokens.muted)
            .frame(width: 16, height: 16)
            .contentShape(Rectangle())
            .gesture(
                DragGesture(minimumDistance: 1)
                    .onChanged { drag in
                        if !dragging {
                            dragging = true
                            guard scrub.begin(virtId: virtId, property: property, raw: raw) else { return }
                        }
                        guard isActive, let active = scrub.active else { return }
                        scrub.preview(NativeCssScrub.scrubbed(
                            origin: active.origin, dx: Double(drag.translation.width), unit: active.unit
                        ))
                    }
                    .onEnded { _ in
                        dragging = false
                        guard isActive else { return }
                        commit(scrub.end(commit: true))
                    }
            )
            .onDisappear {
                if isActive { scrub.cancel() }
            }
            .accessibilityElement()
            .accessibilityLabel("Scrub \(label)")
            .accessibilityValue(raw)
            .accessibilityAdjustableAction { direction in
                guard let parsed = NativeCssScrub.numeric(raw) else { return }
                let (origin, unit) = parsed
                let delta = NativeCssScrub.step(unit: unit, origin: origin) * (direction == .increment ? 1 : -1)
                guard scrub.begin(virtId: virtId, property: property, raw: raw) else { return }
                scrub.preview(origin + delta)
                commit(scrub.end(commit: true))
            }
            .help("Drag to scrub \(label)")
    }

    private func commit(_ assignment: NativePcStyleAssignment?) {
        guard let assignment else { return }
        dispatch(.pcAuthoring(.setStyles([assignment])))
    }
}

/// Token picker: discovered refs from the current node, or a manual `kt.space4` / `var(kt.space4)` entry.
private struct TokenBindForm: View {
    let property: String
    let suggestions: [String]
    let onBind: @MainActor (String) -> Void
    let onClose: @MainActor () -> Void

    @State private var draft = ""
    @FocusState private var focused: Bool

    private var ref: String? {
        guard case .variable(let segs)? = PcExpr.tokenReference(draft) else { return nil }
        return segs.joined(separator: ".")
    }

    var body: some View {
        KitSidecar(
            title: {
                KitText(role: .caption, tone: .primary, weight: .semibold) {
                    Text("Bind \(property)")
                }
            },
            close: {
                ChromeIconButton(systemImage: "xmark", label: "Close token binding", size: .xs) {
                    onClose()
                }
            },
            footer: { EmptyView() }
        ) {
            KitInput(
                state: !draft.isEmpty && ref == nil ? .mixed : (focused ? .focused : .idle),
                leading: { KitGlyph(systemName: "circle.hexagongrid", scale: .xs) },
                trailing: { EmptyView() }
            ) {
                TextField("kt.space4", text: $draft)
                    .textFieldStyle(.plain)
                    .focused($focused)
                    .onSubmit { bind(ref) }
                    .accessibilityLabel("Token reference")
            }
            ForEach(Array(suggestions.filter { draft.isEmpty || $0.localizedCaseInsensitiveContains(draft) }.prefix(8)), id: \.self) { suggestion in
                Button {
                    bind(suggestion)
                } label: {
                    KitMenuItem(
                        icon: { KitGlyph(systemName: "circle.hexagongrid", scale: .xs) },
                        label: { Text(suggestion) },
                        trailing: { EmptyView() }
                    )
                    .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                .accessibilityLabel("Bind \(suggestion)")
            }
            Button {
                bind(ref)
            } label: {
                KitButton(tone: .accent, size: .xs, icon: { EmptyView() }) {
                    Text("Bind Token")
                }
                .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .disabled(ref == nil)
            .accessibilityLabel("Bind typed token")
        }
        .onAppear { focused = true }
    }

    private func bind(_ value: String?) {
        guard let value else { return }
        onBind(value)
        onClose()
    }
}

// MARK: - Flex alignment presets (`KitAlignGrid` + multi-property `.setStyles`)

private struct FlexAlignPresetRow: View {
    let node: PcInspectedNodeSnapshot
    let dispatch: @MainActor (NativeStudioEvent) -> Void

    private static let axis = ["flex-start", "center", "flex-end"]
    private static let rowNames = ["Top", "Middle", "Bottom"]
    private static let colNames = ["Left", "Center", "Right"]

    private var isColumn: Bool {
        CssPropertyInfo(node: node, property: "flex-direction").resolved.hasPrefix("column")
    }

    private func index(of value: String) -> Int? {
        switch value {
        case "flex-start", "start", "normal", "stretch": return 0
        case "center": return 1
        case "flex-end", "end": return 2
        default: return nil
        }
    }

    /// Current (row, col) of the 3×3 grid in visual space.
    private var current: (row: Int, col: Int)? {
        let justify = index(of: CssPropertyInfo(node: node, property: "justify-content").resolved.isEmpty
            ? "flex-start" : CssPropertyInfo(node: node, property: "justify-content").resolved)
        let align = index(of: CssPropertyInfo(node: node, property: "align-items").resolved.isEmpty
            ? "stretch" : CssPropertyInfo(node: node, property: "align-items").resolved)
        guard let justify, let align else { return nil }
        return isColumn ? (justify, align) : (align, justify)
    }

    var body: some View {
        let display = CssPropertyInfo(node: node, property: "display").resolved
        if display.contains("flex") {
            KitFieldRow(provenance: .default, label: { Text("Position") }) {
                grid
                Spacer(minLength: 0)
            }
        }
    }

    /// Row-major cell index → `KitAlignGrid.Active` (c1…c9); `.none` when the alignment is custom.
    private static let cells: [KitAlignGrid.Active] = [
        .topLeft, .topCenter, .topRight,
        .start, .center, .end,
        .bottomLeft, .bottomCenter, .bottomRight,
    ]

    private var grid: some View {
        KitAlignGrid(active: current.map { Self.cells[$0.row * 3 + $0.col] } ?? KitAlignGrid.Active.none)
        .overlay(
            GeometryReader { proxy in
                Color.clear
                    .contentShape(Rectangle())
                    .gesture(
                        DragGesture(minimumDistance: 0).onEnded { drag in
                            let col = min(2, max(0, Int(drag.location.x / max(proxy.size.width, 1) * 3)))
                            let row = min(2, max(0, Int(drag.location.y / max(proxy.size.height, 1) * 3)))
                            apply(row: row, col: col)
                        }
                    )
            }
        )
        .accessibilityElement(children: .ignore)
        .accessibilityLabel("Flex alignment")
        .accessibilityValue(current.map { "\(Self.rowNames[$0.row]) \(Self.colNames[$0.col])" } ?? "Custom")
        .accessibilityAdjustableAction { direction in
            let cell = current.map { $0.row * 3 + $0.col } ?? 4
            let next: Int
            switch direction {
            case .increment: next = min(8, cell + 1)
            case .decrement: next = max(0, cell - 1)
            @unknown default: return
            }
            apply(row: next / 3, col: next % 3)
        }
    }

    private func apply(row: Int, col: Int) {
        let justify = Self.axis[isColumn ? row : col]
        let align = Self.axis[isColumn ? col : row]
        dispatch(.pcAuthoring(.setStyles([
            NativePcStyleAssignment(property: "justify-content", value: .keyword(justify)),
            NativePcStyleAssignment(property: "align-items", value: .keyword(align)),
        ])))
    }
}

// MARK: - CSS section catalogue (Web Studio right-panel parity, one field per property)

enum CssFieldKind: Equatable, Sendable {
    case text
    case color
    case choice([String])
}

/// Normalised `display` bucket (Web `htmlStyleSchema` parity: `inline-flex` → flex, `inline-grid` → grid).
enum CssDisplayMode: Equatable, Sendable {
    case block, flex, grid, inline, none

    init(display raw: String) {
        switch raw.trimmingCharacters(in: .whitespaces).lowercased() {
        case "flex", "inline-flex": self = .flex
        case "grid", "inline-grid": self = .grid
        case "inline", "inline-block": self = .inline
        case "none": self = .none
        default: self = .block
        }
    }

    init(node: PcInspectedNodeSnapshot) {
        self.init(display: CssPropertyInfo(node: node, property: "display").resolved)
    }
}

/// When a field is relevant (progressive disclosure — hidden fields are never cleared).
enum CssFieldCondition: Equatable, Sendable {
    case always
    case flex
    case grid
    case flexOrGrid
    /// `position` is anything but `static` (offsets, z-index).
    case positioned

    func applies(to node: PcInspectedNodeSnapshot) -> Bool {
        switch self {
        case .always: return true
        case .flex: return CssDisplayMode(node: node) == .flex
        case .grid: return CssDisplayMode(node: node) == .grid
        case .flexOrGrid: return [.flex, .grid].contains(CssDisplayMode(node: node))
        case .positioned: return CssInspectorSection.isPositioned(node)
        }
    }
}

struct CssInspectorField: Identifiable, Sendable {
    let label: String
    let property: String
    let placeholder: String
    var kind: CssFieldKind = .text
    var when: CssFieldCondition = .always
    var id: String { property }
}

struct CssInspectorSection: Identifiable, Sendable {
    /// Stable disclosure key (Web `pc.html.<key>` section ids where one exists).
    enum Key: String, Sendable, CaseIterable {
        case layout, spacing, size, position, typography, fill, border, effects, flexChild, computed
    }

    /// When a section starts expanded for a fresh selection.
    enum DefaultDisclosure: Sendable {
        case expanded
        /// Expanded only when the node actually uses the section (Web `defaultCollapsed` / optional sections).
        case whenActive
    }

    let key: Key
    let title: String
    let fields: [CssInspectorField]
    /// Flex `KitAlignGrid` matrix, rendered right after `flex-direction`.
    var showsAlignGrid = false
    /// `InspectorBoxModel` edits `padding` / `margin`, so those have no separate text fields.
    var showsBoxModel = false
    var disclosure: DefaultDisclosure = .expanded
    var id: String { key.rawValue }

    /// Fields relevant to `node` right now, in catalogue (Web) order.
    func visibleFields(for node: PcInspectedNodeSnapshot) -> [CssInspectorField] {
        fields.filter { $0.when.applies(to: node) }
    }

    /// Index in `visibleFields` before which the align matrix sits (after Direction), if shown.
    func alignGridInsertionIndex(for node: PcInspectedNodeSnapshot) -> Int? {
        guard showsAlignGrid, CssDisplayMode(node: node) == .flex else { return nil }
        let visible = visibleFields(for: node)
        return (visible.firstIndex { $0.property == "flex-direction" }).map { $0 + 1 } ?? visible.count
    }

    func defaultExpanded(for node: PcInspectedNodeSnapshot) -> Bool {
        switch disclosure {
        case .expanded: return true
        case .whenActive: return Self.isActive(key, node: node)
        }
    }

    // MARK: Activity predicates (pure, read-only)

    private static func value(_ node: PcInspectedNodeSnapshot, _ property: String) -> String {
        CssPropertyInfo(node: node, property: property).resolved
            .trimmingCharacters(in: .whitespaces).lowercased()
    }

    private static func isDeclared(_ node: PcInspectedNodeSnapshot, _ property: String) -> Bool {
        let info = CssPropertyInfo(node: node, property: property)
        return info.isLocal || info.tokenRef != nil
    }

    static func isPositioned(_ node: PcInspectedNodeSnapshot) -> Bool {
        let v = value(node, "position")
        return !v.isEmpty && v != "static"
    }

    static func isActive(_ key: Key, node: PcInspectedNodeSnapshot) -> Bool {
        switch key {
        case .position:
            return isPositioned(node)
        case .border:
            if ["border", "border-width", "border-style", "border-color"].contains(where: { isDeclared(node, $0) }) {
                return true
            }
            let style = value(node, "border-style")
            let width = value(node, "border-width")
            let hasStyle = !style.isEmpty && style != "none" && style != "hidden"
            let hasWidth = !width.isEmpty && !["0", "0px", "none"].contains(width)
            return hasStyle && hasWidth
        case .effects:
            let shadow = value(node, "box-shadow")
            return isDeclared(node, "box-shadow") || (!shadow.isEmpty && shadow != "none")
        case .flexChild:
            return all.first { $0.key == .flexChild }?.fields.contains { isDeclared(node, $0.property) } ?? false
        case .computed:
            return false
        case .layout, .spacing, .size, .typography, .fill:
            return true
        }
    }

    private static func f(
        _ label: String, _ property: String, _ placeholder: String,
        _ kind: CssFieldKind = .text, when: CssFieldCondition = .always
    ) -> CssInspectorField {
        CssInspectorField(label: label, property: property, placeholder: placeholder, kind: kind, when: when)
    }

    /// Web Studio right-panel order (`htmlStyleSchema.ts`): Layout · Spacing · Size · Position ·
    /// Typography · Fill · Border · Effects, plus the native Flex Child group.
    static let all: [CssInspectorSection] = [
        CssInspectorSection(key: .layout, title: "LAYOUT", fields: [
            f("Display", "display", "block", .choice(["block", "flex", "inline-flex", "grid", "inline-grid", "inline", "inline-block", "none"])),
            f("Direction", "flex-direction", "row", .choice(["row", "column", "row-reverse", "column-reverse"]), when: .flex),
            f("Align", "align-items", "stretch", .choice(["stretch", "flex-start", "center", "flex-end", "baseline"]), when: .flex),
            f("Justify", "justify-content", "flex-start", .choice(["flex-start", "center", "flex-end", "space-between", "space-around", "space-evenly"]), when: .flex),
            f("Wrap", "flex-wrap", "nowrap", .choice(["nowrap", "wrap"]), when: .flex),
            f("Columns", "grid-template-columns", "repeat(2, 1fr)", when: .grid),
            f("Rows", "grid-template-rows", "auto", when: .grid),
            f("Gap", "gap", "0px", when: .flexOrGrid),
        ], showsAlignGrid: true),
        CssInspectorSection(key: .spacing, title: "SPACING", fields: [], showsBoxModel: true),
        CssInspectorSection(key: .size, title: "SIZE", fields: [
            f("Width", "width", "auto"),
            f("Height", "height", "auto"),
            f("Min W", "min-width", "0"),
            f("Min H", "min-height", "0"),
            f("Max W", "max-width", "none"),
            f("Max H", "max-height", "none"),
            f("Overflow", "overflow", "visible", .choice(["visible", "hidden", "scroll", "auto"])),
        ]),
        CssInspectorSection(key: .position, title: "POSITION", fields: [
            f("Position", "position", "static", .choice(["static", "relative", "absolute", "fixed", "sticky"])),
            f("Top", "top", "auto", when: .positioned),
            f("Right", "right", "auto", when: .positioned),
            f("Bottom", "bottom", "auto", when: .positioned),
            f("Left", "left", "auto", when: .positioned),
            f("Z Index", "z-index", "auto", when: .positioned),
        ], disclosure: .whenActive),
        CssInspectorSection(key: .typography, title: "TYPOGRAPHY", fields: [
            f("Font", "font-family", "inherit"),
            f("Weight", "font-weight", "400", .choice(["100", "200", "300", "400", "500", "600", "700", "800", "900"])),
            f("Size", "font-size", "14px"),
            f("Line", "line-height", "normal"),
            f("Color", "color", "inherit", .color),
            f("Align", "text-align", "left", .choice(["left", "center", "right", "justify"])),
            f("Tracking", "letter-spacing", "normal"),
            f("Case", "text-transform", "none", .choice(["none", "uppercase", "lowercase", "capitalize"])),
            f("Wrap", "white-space", "normal", .choice(["normal", "nowrap", "pre-wrap"])),
        ]),
        CssInspectorSection(key: .fill, title: "FILL", fields: [
            f("Fill", "background", "transparent", .color),
            f("Opacity", "opacity", "1"),
            f("Radius", "border-radius", "0px"),
        ]),
        CssInspectorSection(key: .border, title: "BORDER", fields: [
            f("Width", "border-width", "0px"),
            f("Style", "border-style", "none", .choice(["none", "solid", "dashed", "dotted"])),
            f("Color", "border-color", "currentColor", .color),
        ], disclosure: .whenActive),
        CssInspectorSection(key: .effects, title: "EFFECTS", fields: [
            f("Shadow", "box-shadow", "none"),
        ], disclosure: .whenActive),
        CssInspectorSection(key: .flexChild, title: "FLEX CHILD", fields: [
            f("Grow", "flex-grow", "0"),
            f("Shrink", "flex-shrink", "1"),
            f("Basis", "flex-basis", "auto"),
            f("Self", "align-self", "auto", .choice(["auto", "flex-start", "center", "flex-end", "stretch"])),
            f("Order", "order", "0"),
        ], disclosure: .whenActive),
    ]
}

// MARK: - Per-selection section disclosure (user toggles survive node revisions)

/// User expand/collapse overrides scoped to one selection. A different `virtId` falls back to
/// each section's `defaultExpanded`; revisions of the same node keep the user's toggles.
struct InspectorDisclosureState: Equatable, Sendable {
    private(set) var selection: String?
    private(set) var overrides: [String: Bool] = [:]

    func isExpanded(_ key: CssInspectorSection.Key, selection current: String, default fallback: Bool) -> Bool {
        guard selection == current else { return fallback }
        return overrides[key.rawValue] ?? fallback
    }

    mutating func toggle(_ key: CssInspectorSection.Key, selection current: String, default fallback: Bool) {
        let now = isExpanded(key, selection: current, default: fallback)
        if selection != current {
            selection = current
            overrides = [:]
        }
        overrides[key.rawValue] = !now
    }
}

/// Plain chevron + title disclosure header (toggling is view state only — never a mutation,
/// so it stays available on read-only / fallback-preview nodes).
struct InspectorSectionHeader: View {
    let title: String
    let expanded: Bool
    let toggle: () -> Void

    var body: some View {
        Button(action: toggle) {
            HStack(spacing: 4) {
                KitGlyph(systemName: expanded ? "chevron.down" : "chevron.right", scale: .xs)
                SectionTitle(text: title)
            }
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(title.capitalized)
        .accessibilityValue(expanded ? "Expanded" : "Collapsed")
        .accessibilityHint(expanded ? "Collapse section" : "Expand section")
        .accessibilityAddTraits([.isButton, .isHeader])
    }
}
