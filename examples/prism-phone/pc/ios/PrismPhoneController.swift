import SwiftUI
#if canImport(DotworkPlayer)
import DotworkPlayer
#endif

// Interactive SwiftUI 6 controller for `examples/prism-phone/pc/ios/app.pc`.
// Demonstrates zero-webbyness iOS SwiftUI 6 (NavigationStack collapsing large title, .sheet detents,
// TabView, .safeAreaInset, .scrollDismissesKeyboard(.interactively), .refreshable, .swipeActions,
// .contextMenu, .sensoryFeedback, .contentTransition(.numericText()), Dynamic Type, SF Symbols,
// reactive 12×12 Light/Dark OKLCH @Environment theming, surfaces.block remapping, and pure-Metal
// `DotworkView` tinted by the active Prism OKLCH tokens).

public enum PrismPageColor: String, CaseIterable, Identifiable, Sendable {
    case stone = "pageStone"
    case sand = "pageSand"
    case ivory = "pageIvory"
    case sage = "pageSage"
    case mint = "pageMint"
    case sky = "pageSky"
    case slate = "pageSlate"
    case lavender = "pageLavender"
    case rose = "pageRose"
    case blush = "pageBlush"
    case ash = "pageAsh"
    case obsidian = "pageObsidian"

    public var id: String { rawValue }
    public var label: String {
        String(rawValue.dropFirst(4))
    }
}

public enum PrismAccentColor: String, CaseIterable, Identifiable, Sendable {
    case amber = "accentAmber"
    case terracotta = "accentTerracotta"
    case crimson = "accentCrimson"
    case rosewood = "accentRosewood"
    case plum = "accentPlum"
    case indigo = "accentIndigo"
    case cobalt = "accentCobalt"
    case cerulean = "accentCerulean"
    case teal = "accentTeal"
    case emerald = "accentEmerald"
    case olive = "accentOlive"
    case ochre = "accentOchre"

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

public struct DotworkPreviewRoot: View {
    @Environment(\.colorScheme) private var systemScheme
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    @State private var selectedTab: Int = 0
    @State private var forcedDark: Bool? = nil
    @State private var pageColor: PrismPageColor = .stone
    @State private var accentColor: PrismAccentColor = .amber
    @State private var showFiltersSheet: Bool = false
    @State private var savedOnly: Bool = false
    @State private var sortMode: String = "Recent"
    @State private var minClaims: Double = 1
    @State private var selectedCategory: String = "All"
    @State private var askDraft: String = ""
    @State private var isThinking: Bool = true
    @State private var noteDraft: String = ""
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

    private var activeTheme: ThemeValues {
        var variants: Set<String> = [pageColor.rawValue, accentColor.rawValue]
        if effectiveScheme == .dark {
            variants.insert("dark")
        }
        return ThemeValues.resolve(colorScheme: effectiveScheme, variants: variants)
    }

    private var filteredStories: [PrismStoryItem] {
        stories.filter { item in
            (!savedOnly || item.saved)
                && (selectedCategory == "All" || item.category == selectedCategory)
                && Double(item.claimCount) >= minClaims
        }
    }

    private var activeFilterCount: Int {
        (savedOnly ? 1 : 0) + (selectedCategory == "All" ? 0 : 1) + (minClaims > 1 ? 1 : 0)
    }

    public var body: some View {
        let theme = activeTheme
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
        .preferredColorScheme(forcedDark.map { $0 ? .dark : .light })
        .sheet(isPresented: $showFiltersSheet) {
            filtersSheet(theme: theme)
                .environment(\.themeValues, theme)
                .tint(theme.accent)
                .presentationDetents([.medium, .large])
                .presentationDragIndicator(.visible)
        }
        .sensoryFeedback(.selection, trigger: hapticCount)
    }

    private func feedTab(theme: ThemeValues) -> some View {
        NavigationStack {
            List {
                Section {
                    ScrollView(.horizontal, showsIndicators: false) {
                        HStack(spacing: 8) {
                            ForEach(["All", "Policy", "Energy", "Infra"], id: \.self) { cat in
                                Button {
                                    withAnimation(.spring(duration: 0.28, bounce: 0.16)) {
                                        selectedCategory = cat
                                        hapticCount += 1
                                    }
                                } label: {
                                    let catCount = stories.filter { cat == "All" || $0.category == cat }.count
                                    FilterChip(
                                        label: cat,
                                        count: catCount,
                                        selected: selectedCategory == cat
                                    )
                                }
                                .buttonStyle(.plain)
                            }
                        }
                        .padding(.vertical, 2)
                    }
                }
                .listRowBackground(Color.clear)
                .listRowInsets(EdgeInsets(top: 4, leading: 16, bottom: 4, trailing: 16))

                Section {
                    ForEach(filteredStories) { story in
                        NavigationLink(value: story) {
                            FeedStoryCard(
                                title: story.title,
                                summary: story.summary,
                                source: story.source,
                                timestamp: story.timestamp,
                                claimCount: story.claimCount,
                                saved: story.saved
                            )
                        }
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
                storyScreen(story: story, theme: theme)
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

                Text(story.bodyProse)
                    .font(.body)
                    .lineSpacing(6)
                    .foregroundStyle(theme.text)

                // Uses Paperclip-compiled `StoryCallout` with `surface: "block"`,
                // demonstrating automatic `t.field -> t.blockField` contextual remapping!
                StoryCallout(
                    eyebrow: "Contextual surfaces.block",
                    heading: "Field note on this story",
                    notePlaceholder: "Add evidence note...",
                    noteText: noteDraft,
                    actionLabel: "Save note"
                )
            }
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

    private func filtersSheet(theme: ThemeValues) -> some View {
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

                    Picker("Page Color", selection: $pageColor) {
                        ForEach(PrismPageColor.allCases) { p in
                            Text(p.label).tag(p)
                        }
                    }

                    Picker("Accent", selection: $accentColor) {
                        ForEach(PrismAccentColor.allCases) { a in
                            Text(a.label).tag(a)
                        }
                    }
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
                    // Pure-Metal `DotworkView` (`AgentThinking`) tinted live by active Prism OKLCH tokens!
                    AgentThinkingBanner(
                        statusText: isThinking
                            ? "Synthesizing \(filteredStories.count) threads in \(pageColor.label) · \(accentColor.label)"
                            : "Ready for follow-up",
                        accentHex: theme.hex("accent", fallback: "#b65a18"),
                        groundHex: theme.hex("ground", fallback: "#fbfaf8"),
                        active: isThinking
                    )

                    VStack(alignment: .leading, spacing: 8) {
                        Text("Recent synthesis")
                            .font(.headline)
                            .foregroundStyle(theme.text)
                        Text("Transit priority and municipal fiber threads both show sub-peak variance improvements verified by primary telemetry logs.")
                            .font(.body)
                            .foregroundStyle(theme.textSecondary)
                    }
                    .padding(16)
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .background(theme.blockBg)
                    .clipShape(RoundedRectangle(cornerRadius: 16, style: .continuous))
                    .paperclipSurface("block")
                }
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
                    thinking: isThinking
                )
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

    private func toggleSaved(_ id: String) {
        if let idx = stories.firstIndex(where: { $0.id == id }) {
            withAnimation(.spring(duration: 0.28, bounce: 0.18)) {
                stories[idx].saved.toggle()
                hapticCount += 1
            }
        }
    }
}
