import SwiftUI
#if canImport(DotworkPlayer)
import DotworkPlayer
#endif

// Interactive SwiftUI 6 controller for `examples/prism-phone/pc/ios/app.pc`.
// Demonstrates zero-webbyness iOS/iPadOS SwiftUI 6:
// - NavigationStack collapsing large title + typed navigation path (zero orphaned list chevrons)
// - Native .sheet detents with live 12×12 OKLCH swatch theme pickers
// - Adaptive iPhone/iPad editorial column measure + live viewport breakpoint propagation
// - TabView, .safeAreaInset, .scrollDismissesKeyboard(.interactively), .refreshable,
//   .swipeActions, .contextMenu, .sensoryFeedback, .contentTransition(.numericText()),
//   ContentUnavailableView, Dynamic Type, SF Symbols, reactive @Environment ThemeValues,
//   `mode: t.block` contextual surface remapping, and `DotworkView` tinted live by OKLCH tokens.

public enum PrismPageColor: String, CaseIterable, Identifiable, Sendable {
    case coconut = "pageCoconut"
    case white = "pageWhite"
    case system = "pageSystem"
    case pear = "pagePear"
    case peach = "pagePeach"
    case apricot = "pageApricot"
    case almond = "pageAlmond"
    case lemon = "pageLemon"
    case honeydew = "pageHoneydew"
    case lime = "pageLime"
    case blueberry = "pageBlueberry"
    case plum = "pagePlum"

    public var id: String { rawValue }
    public var label: String {
        String(rawValue.dropFirst(4))
    }
}

public enum PrismAccentColor: String, CaseIterable, Identifiable, Sendable {
    case coconut = "accentCoconut"
    case white = "accentWhite"
    case system = "accentSystem"
    case pear = "accentPear"
    case peach = "accentPeach"
    case apricot = "accentApricot"
    case almond = "accentAlmond"
    case lemon = "accentLemon"
    case honeydew = "accentHoneydew"
    case lime = "accentLime"
    case blueberry = "accentBlueberry"
    case plum = "accentPlum"

    public var id: String { rawValue }
    public var label: String {
        String(rawValue.dropFirst(6))
    }
}

public struct PrismStoryItem: Identifiable, Hashable, Sendable {
    public let id: String
    public let title: String
    public let summary: String
    public let source: String
    public let timestamp: String
    public let claimCount: Int
    public let category: String
    public let bodyProse: String
    public var saved: Bool
}

private struct PrismTextEntry: Identifiable, Sendable {
    let id: UUID = UUID()
    let text: String
}

public struct DotworkPreviewRoot: View {
    @Environment(\.colorScheme) private var systemScheme
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @Environment(\.layoutDirection) private var systemLayoutDirection
    #if os(iOS)
    @Environment(\.horizontalSizeClass) private var horizontalSizeClass
    #endif

    @State private var selectedTab: Int = 0
    @State private var navPath: [PrismStoryItem] = []
    @State private var forcedDark: Bool? = nil
    @State private var pageColor: PrismPageColor = .coconut
    @State private var accentColor: PrismAccentColor = .coconut
    @State private var studioExtraVariants: Set<String> = []
    @State private var showFiltersSheet: Bool = false
    @State private var savedOnly: Bool = false
    @State private var sortMode: String = "Recent"
    @State private var minClaims: Double = 1
    @State private var selectedCategory: String = "All"
    @State private var askDraft: String = ""
    @State private var askHistory: [PrismTextEntry] = [
        PrismTextEntry(text: "Transit priority and municipal fiber threads both show sub-peak variance improvements verified by primary telemetry logs.")
    ]
    @State private var isThinking: Bool = true
    @State private var noteDraft: String = ""
    @State private var savedNotesByStory: [String: [PrismTextEntry]] = [:]
    @State private var hapticCount: Int = 0

    @State private var stories: [PrismStoryItem] = [
        PrismStoryItem(
            id: "s1",
            title: "Transit Signal Priority Cuts Bus Headway Variance by 28%",
            summary: "Six-month corridor telemetry across 14 arterial intersections shows steady gains during evening peak without increasing cross-street wait times.",
            source: "Corridor Telemetry",
            timestamp: "12m",
            claimCount: 9,
            category: "Policy",
            bodyProse: "Across fourteen metered arterial intersections, active transit signal priority reduced bunching events by 28% during the 4–7 PM window. Field logs confirm pedestrian walk intervals remained unchanged and emergency preemption took full precedence.",
            saved: true
        ),
        PrismStoryItem(
            id: "s2",
            title: "Grid-Scale Iron-Air Storage Reaches 100-Hour Dispatch Trial",
            summary: "Multi-day discharge logs verify round-trip stability across three consecutive cold-snap peaks in the upper Midwest interconnection.",
            source: "Energy Desk",
            timestamp: "41m",
            claimCount: 6,
            category: "Energy",
            bodyProse: "Continuous metered telemetry over a 100-hour winter dispatch trial confirms multi-day storage smoothing without thermal derating. Independent interconnection audits verified frequency response within 180 milliseconds.",
            saved: false
        ),
        PrismStoryItem(
            id: "s3",
            title: "Municipal Fiber Co-ops Lower Median Household Latency Below 6ms",
            summary: "Comparative packet-loss measurements from 420 residential probes highlight symmetric gigabit headroom under evening streaming loads.",
            source: "Civic Infra",
            timestamp: "2h",
            claimCount: 4,
            category: "Infra",
            bodyProse: "Open-access municipal fiber deployments maintained sub-6ms median round-trip latency to regional exchange points throughout peak evening demand, with zero congestion-induced packet drops.",
            saved: false
        ),
    ]

    public init() {}

    private var effectiveScheme: ColorScheme {
        forcedDark.map { $0 ? .dark : .light } ?? systemScheme
    }

    private var isRegularWidth: Bool {
        #if os(iOS)
        return horizontalSizeClass == .regular
        #else
        return true
        #endif
    }

    private func resolveTheme(viewport: CGSize) -> ThemeValues {
        var variants: Set<String> = [pageColor.rawValue, accentColor.rawValue]
        variants.formUnion(studioExtraVariants)
        if effectiveScheme == .dark {
            variants.insert("dark")
        }
        return ThemeValues.resolve(colorScheme: effectiveScheme, variants: variants, viewport: viewport)
    }

    private func applyStudioVariants(_ list: [String]) {
        if let matchedPage = list.compactMap(PrismPageColor.init(rawValue:)).last {
            pageColor = matchedPage
        } else {
            pageColor = .coconut
        }
        if let matchedAccent = list.compactMap(PrismAccentColor.init(rawValue:)).last {
            accentColor = matchedAccent
        } else {
            accentColor = .coconut
        }
        forcedDark = list.contains("dark")
        studioExtraVariants = Set(list.filter {
            $0 == "highContrast" || $0 == "reducedTransparency" || $0 == "reducedMotion" || $0 == "rtl"
        })
    }

    private var filteredStories: [PrismStoryItem] {
        let base = stories.filter { item in
            (!savedOnly || item.saved)
                && (selectedCategory == "All" || item.category == selectedCategory)
                && Double(item.claimCount) >= minClaims
        }
        switch sortMode {
        case "Most Claims":
            return base.sorted { $0.claimCount > $1.claimCount }
        case "Saved":
            return base.sorted {
                if $0.saved != $1.saved { return $0.saved && !$1.saved }
                return $0.claimCount > $1.claimCount
            }
        default:
            return base
        }
    }

    private var activeFilterCount: Int {
        (savedOnly ? 1 : 0)
            + (selectedCategory == "All" ? 0 : 1)
            + (minClaims > 1 ? 1 : 0)
            + (sortMode == "Recent" ? 0 : 1)
    }

    public var body: some View {
        GeometryReader { geo in
            let theme = resolveTheme(viewport: geo.size)
            TabView(selection: $selectedTab) {
                feedTab(theme: theme)
                    .tabItem { Label("Feed", systemImage: theme.iconFeed) }
                    .tag(0)

                askTab(theme: theme)
                    .tabItem { Label("Ask", systemImage: theme.iconAsk) }
                    .tag(1)
            }
            .tint(theme.accent)
            .environment(\.themeValues, theme)
            .environment(\.layoutDirection, studioExtraVariants.contains("rtl") ? .rightToLeft : systemLayoutDirection)
            .preferredColorScheme(forcedDark.map { $0 ? .dark : .light })
            .sheet(isPresented: $showFiltersSheet) {
                filtersSheet(theme: theme, viewport: geo.size)
                    .environment(\.themeValues, theme)
                    .tint(theme.accent)
                    .presentationDetents([.medium, .large])
                    .presentationDragIndicator(.visible)
            }
            .sensoryFeedback(.selection, trigger: hapticCount)
            .onReceive(NotificationCenter.default.publisher(for: Notification.Name("DotworkStreamVariantsDidChange"))) { note in
                let list = (note.userInfo?["variants"] as? [String]) ?? []
                applyStudioVariants(list)
            }
        }
    }

    private func feedTab(theme: ThemeValues) -> some View {
        NavigationStack(path: $navPath) {
            List {
                Section {
                    ScrollView(.horizontal, showsIndicators: false) {
                        HStack(spacing: 8) {
                            ForEach(["All", "Policy", "Energy", "Infra"], id: \.self) { cat in
                                let catCount = stories.filter { cat == "All" || $0.category == cat }.count
                                FilterChip(
                                    label: cat,
                                    count: catCount,
                                    selected: selectedCategory == cat,
                                    onTap: {
                                        withAnimation(.spring(duration: 0.28, bounce: 0.16)) {
                                            selectedCategory = cat
                                            hapticCount += 1
                                        }
                                    }
                                )
                            }
                        }
                        .padding(.vertical, 2)
                    }
                    .frame(maxWidth: isRegularWidth ? 680 : .infinity, alignment: .leading)
                    .frame(maxWidth: .infinity, alignment: .center)
                }
                .listRowBackground(Color.clear)
                .listRowSeparator(.hidden)
                .listSectionSeparator(.hidden)
                .listRowInsets(EdgeInsets(top: 4, leading: 16, bottom: 6, trailing: 16))

                Section {
                    if filteredStories.isEmpty {
                        ContentUnavailableView {
                            Label("No Matching Stories", systemImage: theme.iconFilter)
                                .foregroundStyle(theme.text)
                        } description: {
                            Text("Try loosening your saved, category, or minimum-claims filters.")
                                .foregroundStyle(theme.textSecondary)
                        } actions: {
                            Button("Reset Filters") {
                                withAnimation(.spring(duration: 0.28, bounce: 0.16)) {
                                    resetFilters()
                                }
                            }
                            .buttonStyle(.borderedProminent)
                            .tint(theme.accentSolid)
                        }
                        .padding(.vertical, 32)
                        .listRowBackground(Color.clear)
                        .listRowSeparator(.hidden)
                    } else {
                        ForEach(filteredStories) { story in
                            Button {
                                navPath.append(story)
                                hapticCount += 1
                            } label: {
                                FeedStoryCard(
                                    title: story.title,
                                    summary: story.summary,
                                    source: story.source,
                                    timestamp: "\(story.claimCount) claims · \(story.timestamp)",
                                    claimCount: story.claimCount,
                                    saved: story.saved
                                )
                            }
                            .buttonStyle(.plain)
                            .frame(maxWidth: isRegularWidth ? 680 : .infinity, alignment: .leading)
                            .frame(maxWidth: .infinity, alignment: .center)
                            .listRowBackground(Color.clear)
                            .listRowSeparator(.hidden)
                            .listRowInsets(EdgeInsets(top: 6, leading: 16, bottom: 6, trailing: 16))
                            .swipeActions(edge: .leading, allowsFullSwipe: true) {
                                Button {
                                    toggleSaved(story.id)
                                } label: {
                                    Label(story.saved ? "Unsave" : "Save", systemImage: theme.iconBookmark)
                                }
                                .tint(theme.accent)
                            }
                            .contextMenu {
                                Button {
                                    toggleSaved(story.id)
                                } label: {
                                    Label(story.saved ? "Remove Bookmark" : "Bookmark Story", systemImage: theme.iconBookmark)
                                }
                                Button {
                                    selectedTab = 1
                                    askDraft = "Summarize claims in: \(story.title)"
                                } label: {
                                    Label("Ask Prism", systemImage: theme.iconAsk)
                                }
                            }
                        }
                    }
                }
                .listSectionSeparator(.hidden)
            }
            .listStyle(.plain)
            .scrollContentBackground(.hidden)
            .background(theme.ground.ignoresSafeArea())
            .refreshable {
                hapticCount += 1
            }
            .navigationTitle("Feed")
            #if os(iOS)
            .navigationBarTitleDisplayMode(.large)
            #endif
            .navigationDestination(for: PrismStoryItem.self) { story in
                let liveStory = stories.first(where: { $0.id == story.id }) ?? story
                storyScreen(story: liveStory, theme: theme)
            }
            .toolbar {
                ToolbarItem(placement: .automatic) {
                    Button {
                        showFiltersSheet = true
                        hapticCount += 1
                    } label: {
                        HStack(spacing: 4) {
                            Image(systemName: theme.iconFilter)
                            if activeFilterCount > 0 {
                                Text("\(activeFilterCount)")
                                    .font(.caption.monospacedDigit().weight(.semibold))
                                    .contentTransition(.numericText())
                            }
                        }
                    }
                    .accessibilityLabel("Filters and Theme")
                }
            }
        }
    }

    private func storyScreen(story: PrismStoryItem, theme: ThemeValues) -> some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 18) {
                HStack {
                    Text(story.source)
                        .font(.footnote.weight(.semibold))
                        .foregroundStyle(theme.accentInk)
                    Spacer()
                    Text("\(story.claimCount) verified claims · \(story.timestamp)")
                        .font(.caption.monospacedDigit())
                        .foregroundStyle(theme.textTertiary)
                }

                Text(story.title)
                    .font(.title2.weight(.bold))
                    .fontDesign(.serif)
                    .foregroundStyle(theme.text)

                // Portable `engines/marker/` native SwiftUI companion: deterministic Mulberry32
                // highlight + two-pass felt-pen underline + circle loop tinted live by Prism OKLCH tokens!
                HStack(spacing: 12) {
                    let calmMotion = reduceMotion || studioExtraVariants.contains("reducedMotion")
                    PrismMarker(
                        variant: .highlight,
                        color: theme.marker,
                        seed: "\(story.id)-hl",
                        fontSize: 15,
                        reducedMotion: calmMotion
                    ) {
                        Text("Primary telemetry")
                            .font(.subheadline.weight(.semibold))
                            .foregroundStyle(theme.text)
                    }
                    PrismMarker(
                        variant: .underline,
                        color: theme.accent,
                        seed: "\(story.id)-ul",
                        fontSize: 15,
                        reducedMotion: calmMotion
                    ) {
                        Text("\(story.claimCount) verified claims")
                            .font(.subheadline.weight(.semibold))
                            .foregroundStyle(theme.text)
                    }
                    Spacer()
                }
                .padding(.vertical, 2)

                Text(story.bodyProse)
                    .font(.body)
                    .lineSpacing(6)
                    .foregroundStyle(theme.text)

                // Paperclip-compiled `StoryCallout` with `mode: t.block`:
                // automatic `t.field -> t.blockField` contextual remapping + live SwiftUI bindings.
                StoryCallout(
                    eyebrow: "Field Note · mode: t.block",
                    heading: "Annotate this story",
                    notePlaceholder: "Add evidence note...",
                    noteText: noteDraft,
                    actionLabel: "Save note",
                    noteInput: $noteDraft,
                    onNoteInputSubmit: { saveFieldNote(for: story.id) },
                    onSaveButton: { saveFieldNote(for: story.id) }
                )

                if let notes = savedNotesByStory[story.id], !notes.isEmpty {
                    VStack(alignment: .leading, spacing: 8) {
                        Text("Saved field notes")
                            .font(.caption.weight(.semibold))
                            .foregroundStyle(theme.accentInk)
                        ForEach(notes) { note in
                            Text(note.text)
                                .font(.subheadline)
                                .foregroundStyle(theme.text)
                        }
                    }
                    .padding(14)
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .background(theme.blockBg)
                    .clipShape(RoundedRectangle(cornerRadius: 14, style: .continuous))
                    .paperclipSurface("block")
                }
            }
            .frame(maxWidth: isRegularWidth ? 680 : .infinity, alignment: .leading)
            .frame(maxWidth: .infinity, alignment: .center)
            .padding(16)
        }
        .background(theme.ground.ignoresSafeArea())
        .navigationTitle("Story")
        #if os(iOS)
        .navigationBarTitleDisplayMode(.inline)
        .scrollDismissesKeyboard(.interactively)
        #endif
        .toolbar {
            ToolbarItem(placement: .automatic) {
                Button {
                    toggleSaved(story.id)
                } label: {
                    Image(systemName: story.saved ? "bookmark.fill" : theme.iconBookmark)
                }
                .accessibilityLabel(story.saved ? "Remove Bookmark" : "Bookmark Story")
            }
            ToolbarItem(placement: .automatic) {
                Menu {
                    Button {
                        toggleSaved(story.id)
                    } label: {
                        Label(story.saved ? "Remove Bookmark" : "Bookmark", systemImage: theme.iconBookmark)
                    }
                    Button {
                        selectedTab = 1
                        askDraft = "Cross-check sources for \(story.title)"
                    } label: {
                        Label("Ask Prism", systemImage: theme.iconAsk)
                    }
                } label: {
                    Image(systemName: "ellipsis.circle")
                }
            }
        }
    }

    private func filtersSheet(theme: ThemeValues, viewport: CGSize) -> some View {
        NavigationStack {
            List {
                Section("Feed Filters") {
                    Toggle("Saved stories only", isOn: $savedOnly)
                        .tint(theme.accent)

                    Picker("Sort order", selection: $sortMode) {
                        Text("Recent").tag("Recent")
                        Text("Most Claims").tag("Most Claims")
                        Text("Saved").tag("Saved")
                    }
                    .pickerStyle(.segmented)

                    VStack(alignment: .leading, spacing: 6) {
                        HStack {
                            Text("Minimum claims")
                            Spacer()
                            Text("\(Int(minClaims))")
                                .monospacedDigit()
                                .contentTransition(.numericText())
                                .foregroundStyle(theme.accentInk)
                        }
                        Slider(value: $minClaims, in: 1...10, step: 1)
                            .tint(theme.accent)
                    }

                    if activeFilterCount > 0 {
                        Button("Reset Filters", role: .destructive) {
                            withAnimation(.spring(duration: 0.25)) {
                                resetFilters()
                            }
                        }
                    }
                }

                Section("Prism OKLCH Theme (12 × 12 × Light/Dark)") {
                    Picker("Appearance", selection: Binding(
                        get: { forcedDark == true ? 2 : (forcedDark == false ? 1 : 0) },
                        set: { forcedDark = $0 == 0 ? nil : ($0 == 2) }
                    )) {
                        Text("System").tag(0)
                        Text("Light").tag(1)
                        Text("Dark").tag(2)
                    }
                    .pickerStyle(.segmented)

                    VStack(alignment: .leading, spacing: 10) {
                        HStack {
                            Text("Page Surface")
                                .font(.subheadline.weight(.medium))
                            Spacer()
                            Text(pageColor.label)
                                .font(.footnote)
                                .foregroundStyle(.secondary)
                        }
                        LazyVGrid(columns: Array(repeating: GridItem(.flexible(), spacing: 8), count: 6), spacing: 10) {
                            ForEach(PrismPageColor.allCases) { p in
                                let sampleVariants: Set<String> = effectiveScheme == .dark ? ["dark", p.rawValue, accentColor.rawValue] : [p.rawValue, accentColor.rawValue]
                                let sample = ThemeValues.resolve(colorScheme: effectiveScheme, variants: sampleVariants, viewport: viewport)
                                Button {
                                    withAnimation(.spring(duration: 0.24)) {
                                        pageColor = p
                                        hapticCount += 1
                                    }
                                } label: {
                                    VStack(spacing: 4) {
                                        ZStack {
                                            Circle()
                                                .fill(sample.ground)
                                                .frame(width: 30, height: 30)
                                                .overlay(
                                                    Circle()
                                                        .stroke(pageColor == p ? theme.accent : sample.borderStrong, lineWidth: pageColor == p ? 2.5 : 1)
                                                )
                                            Circle()
                                                .fill(sample.blockBg)
                                                .frame(width: 14, height: 14)
                                        }
                                        Text(p.label)
                                            .font(.caption2)
                                            .lineLimit(1)
                                            .foregroundStyle(pageColor == p ? theme.accentInk : .secondary)
                                    }
                                }
                                .buttonStyle(.plain)
                            }
                        }
                    }
                    .padding(.vertical, 4)

                    VStack(alignment: .leading, spacing: 10) {
                        HStack {
                            Text("Accent Ink")
                                .font(.subheadline.weight(.medium))
                            Spacer()
                            Text(accentColor.label)
                                .font(.footnote)
                                .foregroundStyle(.secondary)
                        }
                        LazyVGrid(columns: Array(repeating: GridItem(.flexible(), spacing: 8), count: 6), spacing: 10) {
                            ForEach(PrismAccentColor.allCases) { a in
                                let sampleVariants: Set<String> = effectiveScheme == .dark ? ["dark", pageColor.rawValue, a.rawValue] : [pageColor.rawValue, a.rawValue]
                                let sample = ThemeValues.resolve(colorScheme: effectiveScheme, variants: sampleVariants, viewport: viewport)
                                Button {
                                    withAnimation(.spring(duration: 0.24)) {
                                        accentColor = a
                                        hapticCount += 1
                                    }
                                } label: {
                                    VStack(spacing: 4) {
                                        Circle()
                                            .fill(sample.accent)
                                            .frame(width: 28, height: 28)
                                            .overlay(
                                                Circle()
                                                    .stroke(accentColor == a ? theme.text : Color.clear, lineWidth: 2.5)
                                                    .padding(-3)
                                            )
                                        Text(a.label)
                                            .font(.caption2)
                                            .lineLimit(1)
                                            .foregroundStyle(accentColor == a ? theme.accentInk : .secondary)
                                    }
                                }
                                .buttonStyle(.plain)
                            }
                        }
                    }
                    .padding(.vertical, 4)
                }
            }
            #if os(iOS)
            .listStyle(.insetGrouped)
            #endif
            .navigationTitle("Filters & Theme")
            #if os(iOS)
            .navigationBarTitleDisplayMode(.inline)
            #endif
            .toolbar {
                ToolbarItem(placement: .confirmationAction) {
                    Button("Done") {
                        showFiltersSheet = false
                        hapticCount += 1
                    }
                }
            }
        }
    }

    private func askTab(theme: ThemeValues) -> some View {
        NavigationStack {
            ScrollView {
                VStack(alignment: .leading, spacing: 16) {
                    // `DotworkView` (`agent-thinking`) tinted live by active Prism OKLCH tokens.
                    AgentThinkingBanner(
                        statusText: isThinking
                            ? "Synthesizing \(filteredStories.count) threads in \(pageColor.label) · \(accentColor.label)"
                            : "Ready for follow-up",
                        accentHex: theme.hex("accent", fallback: "#b65a18"),
                        groundHex: theme.hex("ground", fallback: "#fbfaf8"),
                        active: isThinking
                    )

                    ForEach(askHistory) { entry in
                        VStack(alignment: .leading, spacing: 8) {
                            Text("Synthesis")
                                .font(.headline)
                                .foregroundStyle(theme.text)
                            Text(entry.text)
                                .font(.body)
                                .foregroundStyle(theme.textSecondary)
                        }
                        .padding(16)
                        .frame(maxWidth: .infinity, alignment: .leading)
                        .background(theme.blockBg)
                        .clipShape(RoundedRectangle(cornerRadius: 16, style: .continuous))
                        .paperclipSurface("block")
                    }
                }
                .frame(maxWidth: isRegularWidth ? 680 : .infinity, alignment: .leading)
                .frame(maxWidth: .infinity, alignment: .center)
                .padding(16)
            }
            .background(theme.ground.ignoresSafeArea())
            #if os(iOS)
            .scrollDismissesKeyboard(.interactively)
            #endif
            .safeAreaInset(edge: .bottom) {
                AskComposerBar(
                    prompt: askDraft,
                    placeholder: "Ask about this feed...",
                    thinking: isThinking,
                    promptInput: $askDraft,
                    onPromptInputSubmit: submitAskPrompt,
                    onSendButton: submitAskPrompt
                )
                .frame(maxWidth: isRegularWidth ? 680 : .infinity)
                .padding(.horizontal, 16)
                .padding(.vertical, 10)
            }
            .navigationTitle("Ask")
            #if os(iOS)
            .navigationBarTitleDisplayMode(.large)
            #endif
            .toolbar {
                ToolbarItem(placement: .automatic) {
                    Button(isThinking ? "Pause" : "Resume") {
                        withAnimation(.spring(duration: 0.3, bounce: 0.15)) {
                            isThinking.toggle()
                            hapticCount += 1
                        }
                    }
                }
            }
        }
    }

    private func resetFilters() {
        savedOnly = false
        selectedCategory = "All"
        minClaims = 1
        sortMode = "Recent"
        hapticCount += 1
    }

    private func toggleSaved(_ id: String) {
        if let idx = stories.firstIndex(where: { $0.id == id }) {
            withAnimation(.spring(duration: 0.28, bounce: 0.18)) {
                stories[idx].saved.toggle()
                hapticCount += 1
            }
        }
    }

    private func saveFieldNote(for storyId: String) {
        let trimmed = noteDraft.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmed.isEmpty else { return }
        withAnimation(.spring(duration: 0.28, bounce: 0.16)) {
            savedNotesByStory[storyId, default: []].append(PrismTextEntry(text: trimmed))
            noteDraft = ""
            hapticCount += 1
        }
    }

    private func submitAskPrompt() {
        let trimmed = askDraft.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmed.isEmpty else { return }
        withAnimation(.spring(duration: 0.3, bounce: 0.15)) {
            askHistory.insert(PrismTextEntry(text: trimmed), at: 0)
            askDraft = ""
            isThinking = true
            hapticCount += 1
        }
    }
}
