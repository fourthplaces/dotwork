import SwiftUI
#if canImport(DotworkPlayer)
import DotworkPlayer
#endif

// 11/10 Native iPadOS & iOS SwiftUI 6 Prism Playground
// - 100% proved Prism UI v0.178.0 OKLCH palettes (11 Page Colors × 11 Accents × Light/Dark + `surfaces.block`)
// - NY Times / MN Together Broadsheet (double-rule masthead, Apple New York serif, 6:3:3 Retina hairline grid)
// - 4-role OKLCH-harmonized pure-Metal `DotworkView` (`paper`, `ink`, `accent`, `chrome`)
// - Real `PrismMarker` deterministic Mulberry32 hand-drawn highlight / two-pass underline / circle
// - Interactive `CardStack` (fan + lift spring physics), `Bits`, `CitationPill`, `FrontPage` live depth toggle

public enum PrismPalette: String, CaseIterable, Identifiable, Sendable {
    case coconut, pear, peach, apricot, almond, lemon, honeydew, lime, blueberry, plum, system

    public var id: String { rawValue }
    public var label: String { rawValue.prefix(1).uppercased() + rawValue.dropFirst() }
    public var pageVariant: String { "page" + label }
    public var accentVariant: String { "accent" + label }
}

public enum PlaygroundSection: String, CaseIterable, Identifiable, Sendable {
    case broadsheet = "Broadsheet"
    case templates = "Templates (59)"
    case frontPage = "Front Page"
    case ask = "Ask & Metal"
    case components = "Components"
    case colors = "Colors"

    public var id: String { rawValue }
    public var subtitle: String {
        switch self {
        case .broadsheet: return "Minnesota, Together."
        case .templates: return "All 59 Prism UI Boards"
        case .frontPage: return "The Larkfield Reader"
        case .ask: return "Pure-Metal DotworkView"
        case .components: return "Marker, CardStack & Controls"
        case .colors: return "11 × 11 Proved OKLCH"
        }
    }
    public var symbol: String {
        switch self {
        case .broadsheet: return "newspaper"
        case .templates: return "square.grid.3x3"
        case .frontPage: return "rectangle.grid.3x2"
        case .ask: return "sparkles"
        case .components: return "square.stack.3d.up"
        case .colors: return "paintpalette"
        }
    }
}

public struct BroadsheetArticle: Identifiable, Hashable, Sendable {
    public let id: String
    public let kicker: String
    public let title: String
    public let deck: String
    public let byline: String
    public let timestamp: String
    public let location: String
    public let paragraphs: [String]
    public let highlightPhrase: String
    public let statValue: String
    public let category: String
}

private let BROADSHEET_ARTICLES: [BroadsheetArticle] = [
    BroadsheetArticle(
        id: "neighbors-network",
        kicker: "COMMUNITY",
        title: "The Neighbors Who Keep Showing Up, One Grocery Box at a Time",
        deck: "A neighborhood delivery network pairs familiar faces with a dependable weekly route, bringing groceries and a little company to people who cannot easily get out.",
        byline: "By Mara Ellison",
        timestamp: "Updated 8:30 a.m.",
        location: "Minneapolis",
        paragraphs: [
            "The work begins with a folding table, a stack of boxes, and a list of neighbors. Before the first car leaves, volunteers check the route together: who needs a call, who has stairs, and who might welcome a few minutes of conversation.",
            "In this neighborhood network, residents take turns packing groceries and making a short delivery round. The same driver returns each week whenever possible, making the handoff a familiar part of the day.",
            "Organizers keep the arrangement small enough to sustain. A backup driver covers missed shifts, and volunteers pass questions about food access or other support to people equipped to answer them."
        ],
        highlightPhrase: "The same driver returns each week whenever possible",
        statValue: "14 blocks",
        category: "Community"
    ),
    BroadsheetArticle(
        id: "library-hours",
        kicker: "PUBLIC LIFE",
        title: "Three Libraries Test Later Weeknight Hours",
        deck: "The sample pilot adds evening study, computer, and meeting-room access at three neighborhood branches through December.",
        byline: "Staff report",
        timestamp: "Sep. 13",
        location: "Saint Paul",
        paragraphs: [
            "Three neighborhood library branches will stay open until 9 p.m. on Tuesdays and Thursdays through December, adding quiet study tables, public printers, and reserved community rooms after dinner.",
            "Branch managers say evening visitors skew toward high school students, shift workers, and neighborhood groups that previously had nowhere free to meet after 6 p.m."
        ],
        highlightPhrase: "open until 9 p.m. on Tuesdays and Thursdays",
        statValue: "9 PM",
        category: "Community"
    ),
    BroadsheetArticle(
        id: "tool-library",
        kicker: "NEIGHBOR TO NEIGHBOR",
        title: "A Block Club’s Tool Library Makes Repairs a Shared Affair",
        deck: "A shared garage of tools helps renters and homeowners finish small repairs while trading practical knowledge across generations.",
        byline: "By Eliza North",
        timestamp: "Sep. 12",
        location: "Minneapolis",
        paragraphs: [
            "A south Minneapolis block club has turned an unused two-car garage into a lending library for drills, ladders, garden tools, and basic plumbing and weatherization kits.",
            "Members pair each checkout with a short safety orientation. Monthly repair afternoons give new borrowers a chance to learn from neighbors with decades of hands-on experience."
        ],
        highlightPhrase: "trading practical knowledge across generations",
        statValue: "140 tools",
        category: "Housing"
    ),
    BroadsheetArticle(
        id: "transit-shelters",
        kicker: "GETTING AROUND",
        title: "Bus Rapid Transit Adds Heated Shelters Along Lake Street",
        deck: "Fourteen corridor platforms receive wind-shielded glass and real-time arrival displays ahead of first frost.",
        byline: "By Owen Alvarez",
        timestamp: "2h ago",
        location: "Minneapolis",
        paragraphs: [
            "Crews completed installation of fourteen heated bus rapid transit shelters along the Lake Street corridor this week, adding level boarding curbs and high-contrast arrival boards.",
            "Riders transferring from north-south routes will see average winter wait times cut by four minutes during evening peak."
        ],
        highlightPhrase: "fourteen heated bus rapid transit shelters",
        statValue: "14 stops",
        category: "Getting Around"
    ),
    BroadsheetArticle(
        id: "winter-market",
        kicker: "FOOD",
        title: "Indoor Farmers Market Extends Saturday Run Into November",
        deck: "Twenty-two regional growers move inside the depot hall with root vegetables, cider, and hot soups.",
        byline: "By Tessa Lind",
        timestamp: "4h ago",
        location: "Saint Paul",
        paragraphs: [
            "Twenty-two regional growers and bakers will move indoors at the union depot hall starting next Saturday, extending direct-farm produce access six weeks past the outdoor close."
        ],
        highlightPhrase: "extending direct-farm produce access six weeks",
        statValue: "22 farms",
        category: "Food"
    ),
    BroadsheetArticle(
        id: "repair-cafe",
        kicker: "EVENTS",
        title: "Autumn Fix-It Clinic Opens Tables for Lamps, Coats and Bikes",
        deck: "Volunteer menders and bike mechanics host a free Saturday morning session at the community center.",
        byline: "Community Desk",
        timestamp: "Sep. 19",
        location: "Northeast",
        paragraphs: [
            "Bring a wobbly toaster, torn wool coat, or squeaky chain to the Saturday morning Fix-It Clinic. Volunteers work beside owners so everyone leaves knowing a little more than when they walked in."
        ],
        highlightPhrase: "work beside owners so everyone leaves knowing",
        statValue: "Sep 19",
        category: "Events"
    ),
]

private struct LarkfieldStory: Identifiable, Sendable {
    let id: String
    let kicker: String
    let title: String
    let figureValue: String
    let figureLabel: String
    let point: String
    let detailOneLabel: String
    let detailOneText: String
    let detailTwoLabel: String
    let detailTwoText: String
}

private let LARKFIELD_STORIES: [LarkfieldStory] = [
    LarkfieldStory(
        id: "ferry",
        kicker: "TRANSIT",
        title: "Larkfield’s ferry is back, and the fare is staying put",
        figureValue: "11 wks",
        figureLabel: "on the bank for repairs",
        point: "The Mathilde went back on the water after eleven weeks of hull repairs, and the board kept the $4 fare until it votes in December.",
        detailOneLabel: "THE RETURN",
        detailOneText: "Crossings start at dawn. The first boat left the east landing at 6:10, with nine cars and a school bus.",
        detailTwoLabel: "THE FARE",
        detailTwoText: "Still $4 a car, $1 on foot. The transit board put off a raise to December after riders packed its last meeting."
    ),
    LarkfieldStory(
        id: "school",
        kicker: "SCHOOLS",
        title: "Later school start wins a first vote, with buses still the catch",
        figureValue: "8:40",
        figureLabel: "proposed first bell",
        point: "The school board backed an 8:40 first bell; drivers say two routes can’t make it without a third bus.",
        detailOneLabel: "THE VOTE",
        detailOneText: "Five to two on first reading. A second vote in January makes it final.",
        detailTwoLabel: "THE BUSES",
        detailTwoText: "The north and river routes would need a third bus, about $90,000 a year."
    ),
    LarkfieldStory(
        id: "market",
        kicker: "FOOD",
        title: "Night market vendors get one permit instead of three",
        figureValue: "3 → 1",
        figureLabel: "permits per stall",
        point: "Night market stalls will need one permit for food, music and the stall, starting in spring.",
        detailOneLabel: "SPRING",
        detailOneText: "Applications open March 1 with a single fee.",
        detailTwoLabel: "",
        detailTwoText: ""
    ),
    LarkfieldStory(
        id: "libraries",
        kicker: "LIBRARIES",
        title: "Branch libraries add Sunday hours",
        figureValue: "4",
        figureLabel: "branches open",
        point: "Four branches open Sundays from noon to five, paid for out of the old late-fee budget.",
        detailOneLabel: "HOURS",
        detailOneText: "Noon to 5 p.m. through May.",
        detailTwoLabel: "",
        detailTwoText: ""
    ),
    LarkfieldStory(
        id: "trail",
        kicker: "PARKS",
        title: "River trail’s missing mile opens",
        figureValue: "1 mi",
        figureLabel: "of new trail",
        point: "The river trail now runs unbroken from the old mill to the marsh.",
        detailOneLabel: "",
        detailOneText: "",
        detailTwoLabel: "",
        detailTwoText: ""
    ),
    LarkfieldStory(
        id: "water",
        kicker: "UTILITIES",
        title: "Water rates rise 4 percent in July",
        figureValue: "+4%",
        figureLabel: "typical bill",
        point: "The average household water bill goes up about two dollars a month in July.",
        detailOneLabel: "",
        detailOneText: "",
        detailTwoLabel: "",
        detailTwoText: ""
    ),
    LarkfieldStory(
        id: "clinic",
        kicker: "HEALTH",
        title: "Walk-in clinic stays open until 9",
        figureValue: "9 PM",
        figureLabel: "weekday closing",
        point: "The Ash Avenue clinic adds two evening nurses and stays open until 9 on weekdays.",
        detailOneLabel: "",
        detailOneText: "",
        detailTwoLabel: "",
        detailTwoText: ""
    ),
    LarkfieldStory(
        id: "bridge",
        kicker: "ROADS",
        title: "Mill Street bridge closes nights for painting",
        figureValue: "3 wks",
        figureLabel: "night closures",
        point: "Mill Street bridge closes from 10 p.m. to 5 a.m. while crews repaint it.",
        detailOneLabel: "",
        detailOneText: "",
        detailTwoLabel: "",
        detailTwoText: ""
    ),
]

/// Prism's signature `CardStack` (fan & lift spring-opening collection cards).
private struct PrismCardStack: View {
    enum Style { case fan, lift }
    let title: String
    let count: Int
    let noun: String
    let tint: Color
    let onTint: Color
    let style: Style
    let theme: ThemeValues

    @State private var isOpen = false

    var body: some View {
        Button {
            withAnimation(.spring(duration: 0.36, bounce: 0.22)) {
                isOpen.toggle()
            }
        } label: {
            ZStack {
                // Back card 2
                RoundedRectangle(cornerRadius: 12, style: .continuous)
                    .fill(theme.raised)
                    .overlay(RoundedRectangle(cornerRadius: 12, style: .continuous).stroke(theme.borderSubtle, lineWidth: 1))
                    .rotationEffect(.degrees(style == .fan ? (isOpen ? 8 : 4) : 0))
                    .offset(
                        x: style == .fan ? (isOpen ? 8 : 3) : 0,
                        y: style == .lift ? (isOpen ? 12 : 8) : (isOpen ? -3 : 0)
                    )
                    .shadow(color: .black.opacity(isOpen ? 0.12 : 0), radius: 6, y: 3)

                // Back card 1
                RoundedRectangle(cornerRadius: 12, style: .continuous)
                    .fill(theme.raised)
                    .overlay(RoundedRectangle(cornerRadius: 12, style: .continuous).stroke(theme.borderSubtle, lineWidth: 1))
                    .rotationEffect(.degrees(style == .fan ? (isOpen ? -7 : -3) : 0))
                    .offset(
                        x: style == .fan ? (isOpen ? -8 : -3) : 0,
                        y: style == .lift ? (isOpen ? 6 : 4) : (isOpen ? -2 : 0)
                    )
                    .shadow(color: .black.opacity(isOpen ? 0.10 : 0), radius: 5, y: 2)

                // Front poster cover
                VStack(alignment: .leading, spacing: 6) {
                    Text("\(count) \(noun)")
                        .font(.caption2.weight(.bold))
                        .tracking(0.6)
                        .textCase(.uppercase)
                        .foregroundStyle(onTint.opacity(0.82))
                    Spacer(minLength: 4)
                    Text(title)
                        .font(.system(size: style == .fan ? 20 : 17, weight: .bold, design: .serif))
                        .foregroundStyle(onTint)
                        .multilineTextAlignment(.leading)
                }
                .padding(14)
                .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .leading)
                .background(tint)
                .clipShape(RoundedRectangle(cornerRadius: 12, style: .continuous))
                .offset(y: style == .lift ? (isOpen ? -6 : 0) : 0)
                .shadow(color: .black.opacity(isOpen ? 0.16 : 0), radius: 8, y: 4)
            }
            .frame(width: style == .fan ? 156 : 194, height: style == .fan ? 168 : 104)
        }
        .buttonStyle(.plain)
        .sensoryFeedback(.selection, trigger: isOpen)
    }
}

public struct DotworkPreviewRoot: View {
    @Environment(\.colorScheme) private var systemScheme
    @Environment(\.displayScale) private var displayScale
    #if os(iOS)
    @Environment(\.horizontalSizeClass) private var horizontalSizeClass
    #endif

    @State private var selectedSection: PlaygroundSection = .broadsheet
    @State private var columnVisibility: NavigationSplitViewVisibility = .detailOnly
    @State private var pagePalette: PrismPalette = .coconut
    @State private var accentPalette: PrismPalette = .coconut
    @State private var forcedDark: Bool? = false
    @State private var showThemePopover: Bool = false
    @State private var selectedCategory: String = "All"
    @State private var activeArticle: BroadsheetArticle? = nil

    // Front Page live tier switcher (Auto / Wide / Mid / Narrow)
    @State private var frontPageTier: Int = 0

    // Ask & Metal state
    @State private var askDraft: String = ""
    @State private var isThinking: Bool = true
    @State private var askResponses: [(q: String, a: String)] = [
        (
            "What connects this week's community reporting?",
            "Three separate Minneapolis and Saint Paul stories converge on neighbor-run resilience: weekly grocery routes covering 14 blocks, a block-club garage tool library, and 38 verified free youth meal sites."
        )
    ]

    // Components & Marker Lab state
    @State private var markerVariant: PrismMarkerVariant = .underline
    @State private var markerSeedIndex: Int = 0
    @State private var markerReplayNonce: Int = 0
    @State private var demoToggle: Bool = true
    @State private var demoSlider: Double = 0.72
    @State private var demoSegment: Int = 0
    @State private var demoCounter: Int = 1284
    @State private var demoFieldText: String = "Coconut · Warm Paper"
    @State private var hapticTick: Int = 0

    public init() {}

    private var effectiveScheme: ColorScheme {
        forcedDark.map { $0 ? .dark : .light } ?? systemScheme
    }

    private var isRegular: Bool {
        #if os(iOS)
        return horizontalSizeClass == .regular
        #else
        return true
        #endif
    }

    private var hairline: CGFloat { 1.0 / max(1.0, displayScale) }

    private func resolveTheme(viewport: CGSize) -> ThemeValues {
        var variants: Set<String> = [pagePalette.pageVariant, accentPalette.accentVariant]
        if effectiveScheme == .dark {
            variants.insert("dark")
        }
        return ThemeValues.resolve(colorScheme: effectiveScheme, variants: variants, viewport: viewport)
    }

    public var body: some View {
        GeometryReader { geo in
            let theme = resolveTheme(viewport: geo.size)
            Group {
                if isRegular {
                    NavigationSplitView(columnVisibility: $columnVisibility) {
                        sidebarView(theme: theme)
                    } detail: {
                        NavigationStack {
                            let detailW = columnVisibility == .detailOnly ? geo.size.width : max(520, geo.size.width - 280)
                            detailContent(for: selectedSection, theme: theme, width: detailW)
                                .navigationDestination(item: $activeArticle) { article in
                                    articleDetailView(article: article, theme: theme, width: detailW)
                                }
                                .toolbar { themeToolbar(theme: theme) }
                        }
                    }
                    .navigationSplitViewStyle(.balanced)
                } else {
                    TabView(selection: $selectedSection) {
                        ForEach([PlaygroundSection.broadsheet, .templates, .frontPage, .ask, .components]) { section in
                            NavigationStack {
                                detailContent(for: section, theme: theme, width: geo.size.width)
                                    .navigationDestination(item: $activeArticle) { article in
                                        articleDetailView(article: article, theme: theme, width: geo.size.width)
                                    }
                                    .toolbar { themeToolbar(theme: theme) }
                            }
                            .tabItem {
                                Label(section.rawValue, systemImage: section.symbol)
                            }
                            .tag(section)
                        }
                    }
                }
            }
            .tint(theme.accent)
            .preferredColorScheme(effectiveScheme)
            .environment(\.themeValues, theme)
            .sensoryFeedback(.selection, trigger: hapticTick)
            .sheet(isPresented: $showThemePopover) {
                themePickerSheet(theme: theme)
                    .presentationDetents([.medium, .large])
                    .presentationDragIndicator(.visible)
                    .environment(\.themeValues, theme)
                    .preferredColorScheme(effectiveScheme)
            }
        }
    }

    // MARK: - iPad Playground Sidebar
    private func sidebarView(theme: ThemeValues) -> some View {
        List(PlaygroundSection.allCases, selection: Binding(
            get: { Optional(selectedSection) },
            set: { if let v = $0 { selectedSection = v; activeArticle = nil; hapticTick += 1 } }
        )) { section in
            Label {
                VStack(alignment: .leading, spacing: 2) {
                    Text(section.rawValue)
                        .font(.body.weight(.medium))
                    Text(section.subtitle)
                        .font(.caption)
                        .foregroundStyle(.secondary)
                }
            } icon: {
                Image(systemName: section.symbol)
                    .foregroundStyle(theme.accent)
            }
            .tag(section)
        }
        .navigationTitle("Prism UI")
    }

    // MARK: - Tim's DocsBar Page × Accent × Light/Dark Toolbar
    @ToolbarContentBuilder
    private func themeToolbar(theme: ThemeValues) -> some ToolbarContent {
        ToolbarItemGroup(placement: .automatic) {
            Button {
                showThemePopover = true
                hapticTick += 1
            } label: {
                HStack(spacing: 6) {
                    HStack(spacing: 0) {
                        Circle()
                            .fill(theme.ground)
                            .overlay(Circle().stroke(theme.borderStrong, lineWidth: 0.75))
                            .frame(width: 14, height: 14)
                        Circle()
                            .fill(theme.accent)
                            .frame(width: 14, height: 14)
                            .offset(x: -4)
                    }
                    Text("\(pagePalette.label) · \(accentPalette.label)")
                        .font(.caption.weight(.semibold))
                }
            }

            Button {
                withAnimation(.spring(duration: 0.28, bounce: 0.12)) {
                    forcedDark = !(effectiveScheme == .dark)
                    hapticTick += 1
                }
            } label: {
                Image(systemName: effectiveScheme == .dark ? "sun.max.fill" : "moon.fill")
            }
        }
    }

    @ViewBuilder
    private func detailContent(for section: PlaygroundSection, theme: ThemeValues, width: CGFloat) -> some View {
        switch section {
        case .broadsheet:
            BroadsheetStudyView(
                theme: theme,
                pageLabel: pagePalette.label,
                accentLabel: accentPalette.label,
                viewportWidth: width
            )
            .navigationTitle("Broadsheet")
            #if os(iOS)
            .navigationBarTitleDisplayMode(.inline)
            #endif
        case .templates:
            TemplatesGalleryView(
                theme: theme,
                pageLabel: pagePalette.label,
                accentLabel: accentPalette.label,
                viewportWidth: width
            )
            .navigationTitle("Templates (59)")
            #if os(iOS)
            .navigationBarTitleDisplayMode(.inline)
            #endif
        case .frontPage:
            frontPageView(theme: theme, width: width)
        case .ask:
            askView(theme: theme, width: width)
        case .components:
            componentsView(theme: theme, width: width)
        case .colors:
            colorsMatrixView(theme: theme)
        }
    }

    // MARK: - 1. Broadsheet ("Minnesota, Together." — 6:3:3 NYT Newspaper Grid)
    private func broadsheetView(theme: ThemeValues, width: CGFloat) -> some View {
        let isWide = width >= 720
        let isMid = width >= 540 && width < 720
        let categories = ["All", "Community", "Housing", "Food", "Events", "Getting Around"]
        let lead = BROADSHEET_ARTICLES[0]
        let supporting = Array(BROADSHEET_ARTICLES[1...2])
        let briefs = Array(BROADSHEET_ARTICLES[3...4])
        let eventStory = BROADSHEET_ARTICLES[5]

        let paperHex = theme.hex("ground", fallback: "#fbfaf8")
        let inkHex = theme.hex("text", fallback: "#1b1917")
        let accentHex = theme.hex("accent", fallback: "#b65a18")
        let chromeHex = theme.hex("blockBg", fallback: "#e9e8e6")

        return ScrollView {
            VStack(alignment: .leading, spacing: 22) {
                BroadsheetMasthead(
                    paperName: "Minnesota, Together.",
                    dateLine: "Monday, September 14, 2026",
                    editionLine: "Twin Cities · Vol. 1, No. 3",
                    weatherLine: "62°F Clear · Morning Edition"
                )

                // Section filter pills (flat Prism capsule chips)
                ScrollView(.horizontal, showsIndicators: false) {
                    HStack(spacing: 8) {
                        ForEach(categories, id: \.self) { cat in
                            let selected = selectedCategory == cat
                            Button {
                                withAnimation(.spring(duration: 0.25, bounce: 0.12)) {
                                    selectedCategory = cat
                                    hapticTick += 1
                                }
                            } label: {
                                Text(cat)
                                    .font(.footnote.weight(selected ? .semibold : .regular))
                                    .foregroundStyle(selected ? theme.accentInk : theme.textSecondary)
                                    .padding(.horizontal, 12)
                                    .padding(.vertical, 6)
                                    .background(selected ? theme.accentTint : theme.fill)
                                    .clipShape(Capsule())
                            }
                            .buttonStyle(.plain)
                        }
                    }
                }

                // Edition Lead Band — 6:3:3 on iPad, 2-col on Mid, 1-col on iPhone
                VStack(alignment: .leading, spacing: 14) {
                    HStack {
                        Text("TODAY’S EDITION")
                            .font(.caption.weight(.bold))
                            .tracking(1.0)
                            .foregroundStyle(theme.textSecondary)
                        Spacer()
                        PrismMarker(variant: .underline, color: theme.accent, seed: "edition-lead", fontSize: 13) {
                            Text("14 blocks · 38 verified sites")
                                .font(.caption.weight(.semibold))
                                .foregroundStyle(theme.text)
                        }
                    }

                    if isWide {
                        HStack(alignment: .top, spacing: 0) {
                            // 6-col Lead Feature
                            Button { activeArticle = lead } label: {
                                BroadsheetLeadStory(
                                    kicker: lead.kicker,
                                    title: lead.title,
                                    deck: lead.deck,
                                    leadBody: lead.paragraphs[0],
                                    byline: lead.byline,
                                    timestamp: lead.timestamp,
                                    location: lead.location,
                                    photoCaption: "Pure-Metal Dotwork surface harmonized live with \(pagePalette.label) · \(accentPalette.label).",
                                    photoCredit: "DOTWORK METAL · PRISM EDITION",
                                    paperHex: paperHex,
                                    inkHex: inkHex,
                                    accentHex: accentHex,
                                    chromeHex: chromeHex
                                )
                                .fixedSize(horizontal: false, vertical: true)
                            }
                            .buttonStyle(.plain)
                            .frame(maxWidth: .infinity)
                            .layoutPriority(2)
                            .padding(.trailing, 20)

                            Rectangle()
                                .fill(theme.borderSubtle)
                                .frame(width: hairline)

                            // 3-col Supporting Stories
                            VStack(alignment: .leading, spacing: 18) {
                                ForEach(Array(supporting.enumerated()), id: \.element.id) { idx, story in
                                    if idx > 0 {
                                        Rectangle().fill(theme.borderSubtle).frame(height: hairline)
                                    }
                                    Button { activeArticle = story } label: {
                                        BroadsheetSupportingStory(
                                            kicker: story.kicker,
                                            title: story.title,
                                            deck: story.deck,
                                            byline: story.byline,
                                            timestamp: story.timestamp,
                                            location: story.location
                                        )
                                        .fixedSize(horizontal: false, vertical: true)
                                    }
                                    .buttonStyle(.plain)
                                }
                            }
                            .frame(width: min(260, width * 0.25))
                            .padding(.horizontal, 18)

                            Rectangle()
                                .fill(theme.borderSubtle)
                                .frame(width: hairline)

                            // 3-col Briefs + Tinted Block Resource Panel
                            VStack(alignment: .leading, spacing: 16) {
                                ForEach(Array(briefs.enumerated()), id: \.element.id) { idx, story in
                                    if idx > 0 {
                                        Rectangle().fill(theme.borderSubtle).frame(height: hairline)
                                    }
                                    Button { activeArticle = story } label: {
                                        BroadsheetBrief(
                                            kicker: story.kicker,
                                            title: story.title,
                                            timestamp: story.timestamp
                                        )
                                        .fixedSize(horizontal: false, vertical: true)
                                    }
                                    .buttonStyle(.plain)
                                }

                                BroadsheetResourcePanel(
                                    kicker: "GUIDE · RESOURCES",
                                    title: "School-Year Free Meal Map & Pantries",
                                    deck: "Updated walk-in pantry hours and no-form youth meal sites across Hennepin and Ramsey counties.",
                                    statusText: "38 sites verified",
                                    actionLabel: "Open"
                                )
                            }
                            .frame(width: min(250, width * 0.24))
                            .padding(.leading, 18)
                        }
                    } else {
                        Button { activeArticle = lead } label: {
                            BroadsheetLeadStory(
                                kicker: lead.kicker,
                                title: lead.title,
                                deck: lead.deck,
                                leadBody: lead.paragraphs[0],
                                byline: lead.byline,
                                timestamp: lead.timestamp,
                                location: lead.location,
                                photoCaption: "Pure-Metal Dotwork surface harmonized live with \(pagePalette.label) · \(accentPalette.label).",
                                photoCredit: "DOTWORK METAL · PRISM EDITION",
                                paperHex: paperHex,
                                inkHex: inkHex,
                                accentHex: accentHex,
                                chromeHex: chromeHex
                            )
                            .fixedSize(horizontal: false, vertical: true)
                        }
                        .buttonStyle(.plain)

                        Rectangle().fill(theme.borderSubtle).frame(height: hairline)

                        if isMid {
                            HStack(alignment: .top, spacing: 18) {
                                ForEach(supporting) { story in
                                    Button { activeArticle = story } label: {
                                        BroadsheetSupportingStory(
                                            kicker: story.kicker,
                                            title: story.title,
                                            deck: story.deck,
                                            byline: story.byline,
                                            timestamp: story.timestamp,
                                            location: story.location
                                        )
                                        .fixedSize(horizontal: false, vertical: true)
                                    }
                                    .buttonStyle(.plain)
                                    .frame(maxWidth: .infinity)
                                }
                            }
                        } else {
                            ForEach(Array(supporting.enumerated()), id: \.element.id) { idx, story in
                                if idx > 0 { Rectangle().fill(theme.borderSubtle).frame(height: hairline) }
                                Button { activeArticle = story } label: {
                                    BroadsheetSupportingStory(
                                        kicker: story.kicker,
                                        title: story.title,
                                        deck: story.deck,
                                        byline: story.byline,
                                        timestamp: story.timestamp,
                                        location: story.location
                                    )
                                    .fixedSize(horizontal: false, vertical: true)
                                }
                                .buttonStyle(.plain)
                            }
                        }

                        Rectangle().fill(theme.borderSubtle).frame(height: hairline)

                        BroadsheetResourcePanel(
                            kicker: "GUIDE · RESOURCES",
                            title: "School-Year Free Meal Map & Pantries",
                            deck: "Updated walk-in pantry hours and no-form youth meal sites across Hennepin and Ramsey counties.",
                            statusText: "38 sites verified",
                            actionLabel: "Open"
                        )
                    }
                }

                Rectangle().fill(theme.borderStrong).frame(height: hairline)

                // Ruled Trio Band: "Around the Twin Cities"
                VStack(alignment: .leading, spacing: 14) {
                    Text("AROUND THE TWIN CITIES")
                        .font(.caption.weight(.bold))
                        .tracking(1.0)
                        .foregroundStyle(theme.textSecondary)

                    let columns = isWide
                        ? [GridItem(.flexible(), spacing: 20), GridItem(.flexible(), spacing: 20), GridItem(.flexible(), spacing: 20)]
                        : [GridItem(.flexible())]
                    LazyVGrid(columns: columns, alignment: .leading, spacing: 18) {
                        Button { activeArticle = eventStory } label: {
                            HStack(alignment: .top, spacing: 14) {
                                VStack(alignment: .leading, spacing: 0) {
                                    Text("SEP")
                                        .font(.caption.weight(.bold))
                                        .tracking(0.8)
                                        .foregroundStyle(theme.accentInk)
                                    Text("19")
                                        .font(.system(size: 40, weight: .heavy, design: .default))
                                        .monospacedDigit()
                                        .foregroundStyle(theme.accentInk)
                                }
                                VStack(alignment: .leading, spacing: 6) {
                                    Text(eventStory.title)
                                        .font(.system(size: 19, weight: .bold, design: .serif))
                                        .foregroundStyle(theme.text)
                                        .multilineTextAlignment(.leading)
                                    Text(eventStory.deck)
                                        .font(.footnote)
                                        .foregroundStyle(theme.textSecondary)
                                        .multilineTextAlignment(.leading)
                                }
                            }
                        }
                        .buttonStyle(.plain)

                        ForEach(briefs) { story in
                            Button { activeArticle = story } label: {
                                BroadsheetSupportingStory(
                                    kicker: story.kicker,
                                    title: story.title,
                                    deck: story.deck,
                                    byline: story.byline,
                                    timestamp: story.timestamp,
                                    location: story.location
                                )
                                .fixedSize(horizontal: false, vertical: true)
                            }
                            .buttonStyle(.plain)
                        }
                    }
                }

                Rectangle().fill(theme.borderSubtle).frame(height: hairline)

                // Editorial Bits mini-takeaways strip (meter + dots + bars)
                VStack(alignment: .leading, spacing: 12) {
                    Text("IN SHORT · EDITION BITS")
                        .font(.caption.weight(.bold))
                        .tracking(1.0)
                        .foregroundStyle(theme.textSecondary)

                    let bitCols = isWide
                        ? [GridItem(.flexible(), spacing: 24), GridItem(.flexible(), spacing: 24), GridItem(.flexible(), spacing: 24)]
                        : [GridItem(.flexible(), spacing: 16), GridItem(.flexible(), spacing: 16)]
                    LazyVGrid(columns: bitCols, alignment: .leading, spacing: 16) {
                        EditorialBit(value: "14", unit: "blocks", line: "covered by weekly volunteer grocery routes", ratio: 0.78)
                        EditorialBit(value: "38", unit: "sites", line: "verified free youth meal & pantry pickups", ratio: 0.92)
                        EditorialBit(value: "9 PM", unit: "close", line: "new Tue/Thu library branch pilot hours", ratio: 0.65)
                    }
                }
            }
            .frame(maxWidth: 1120, alignment: .leading)
            .frame(maxWidth: .infinity)
            .padding(.horizontal, isWide ? 28 : 16)
            .padding(.vertical, 14)
        }
        .background(theme.ground.ignoresSafeArea())
        .navigationTitle("Broadsheet")
        #if os(iOS)
        .navigationBarTitleDisplayMode(.inline)
        #endif
    }

    // MARK: - Full Article View (Real PrismMarker Highlight + Underline + Circle + Drop Cap!)
    private func articleDetailView(article: BroadsheetArticle, theme: ThemeValues, width: CGFloat) -> some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 18) {
                HStack {
                    Text(article.kicker)
                        .font(.caption.weight(.bold))
                        .tracking(1.0)
                        .foregroundStyle(theme.accentInk)
                    Spacer()
                    PrismMarker(variant: .circle, color: theme.accent, seed: article.id, fontSize: 15) {
                        Text(article.statValue)
                            .font(.system(size: 14, weight: .bold, design: .serif))
                            .foregroundStyle(theme.text)
                    }
                }

                Text(article.title)
                    .font(.system(size: width >= 700 ? 42 : 30, weight: .bold, design: .serif))
                    .tracking(-0.5)
                    .foregroundStyle(theme.text)

                Text(article.deck)
                    .font(.system(size: 18))
                    .foregroundStyle(theme.textSecondary)

                Rectangle().fill(theme.borderSubtle).frame(height: hairline)

                HStack {
                    Text("\(article.byline) · \(article.location)")
                        .font(.footnote.weight(.semibold))
                        .foregroundStyle(theme.textSecondary)
                    Spacer()
                    Text(article.timestamp)
                        .font(.footnote)
                        .foregroundStyle(theme.textTertiary)
                }

                // Real PrismMarker highlight + two-pass felt-pen underline from PrismMarkerView.swift!
                VStack(alignment: .leading, spacing: 10) {
                    Text("PULL QUOTE · REAL PRISM MARKER KERNEL")
                        .font(.caption2.weight(.bold))
                        .tracking(0.8)
                        .foregroundStyle(theme.textTertiary)
                    PrismMarker(variant: .highlight, color: theme.marker.opacity(0.65), seed: article.id + "-hl", fontSize: 20) {
                        Text(article.highlightPhrase)
                            .font(.system(size: 20, weight: .semibold, design: .serif))
                            .foregroundStyle(theme.text)
                    }
                    PrismMarker(variant: .underline, color: theme.accent, seed: article.id + "-ul", fontSize: 16) {
                        Text("Verified across 3 neighborhood route logs")
                            .font(.system(size: 15, weight: .medium, design: .serif))
                            .foregroundStyle(theme.textSecondary)
                    }
                }
                .padding(.vertical, 8)

                ForEach(article.paragraphs, id: \.self) { para in
                    Text(para)
                        .font(.system(size: 19, design: .serif))
                        .lineSpacing(6)
                        .foregroundStyle(theme.text)
                }

                BroadsheetResourcePanel(
                    kicker: "CONTEXT · BLOCK SURFACE",
                    title: "About this Prism Broadsheet specimen",
                    deck: "Every color, hairline, and surface step comes from Prism UI's proved OKLCH rules compiled through Paperclip to native SwiftUI 6.",
                    statusText: "\(pagePalette.label) · \(accentPalette.label)",
                    actionLabel: "Switch Theme"
                )
                .onTapGesture { showThemePopover = true }
            }
            .frame(maxWidth: 680, alignment: .leading)
            .frame(maxWidth: .infinity)
            .padding(24)
        }
        .background(theme.ground.ignoresSafeArea())
        .navigationTitle(article.kicker.capitalized)
        #if os(iOS)
        .navigationBarTitleDisplayMode(.inline)
        #endif
        .toolbar {
            ToolbarItem(placement: .automatic) {
                ShareLink(item: article.title) {
                    Image(systemName: "square.and.arrow.up")
                }
            }
        }
    }

    // MARK: - 2. Front Page ("The Larkfield Reader" — Live 12 → 6 → 2 Depth Preview)
    private func frontPageView(theme: ThemeValues, width: CGFloat) -> some View {
        let effectiveWide = frontPageTier == 1 || (frontPageTier == 0 && width >= 860)
        let effectiveMid = frontPageTier == 2 || (frontPageTier == 0 && width >= 580 && width < 860)

        return ScrollView {
            VStack(alignment: .leading, spacing: 18) {
                BroadsheetMasthead(
                    paperName: "The Larkfield Reader",
                    dateLine: "Friday, November 6, 2026",
                    editionLine: effectiveWide ? "Wide · 12-col Grid" : (effectiveMid ? "Mid · 6-col Grid" : "Narrow · 2-col Grid"),
                    weatherLine: "48°F Overcast · Sable River"
                )

                // Live responsive tier switcher (mirroring Tim's top bar width picker!)
                Picker("Editorial Width", selection: $frontPageTier) {
                    Text("Auto").tag(0)
                    Text("Wide 12-col").tag(1)
                    Text("Mid 6-col").tag(2)
                    Text("Narrow 2-col").tag(3)
                }
                .pickerStyle(.segmented)
                .frame(maxWidth: 420)

                if effectiveWide {
                    HStack(alignment: .top, spacing: 14) {
                        briefCard(LARKFIELD_STORIES[0], depth: .sentences)
                            .frame(maxWidth: .infinity)
                        VStack(spacing: 14) {
                            briefCard(LARKFIELD_STORIES[1], depth: .headlines)
                            HStack(alignment: .top, spacing: 14) {
                                briefCard(LARKFIELD_STORIES[2], depth: .point)
                                briefCard(LARKFIELD_STORIES[3], depth: .point)
                            }
                        }
                        .frame(maxWidth: .infinity)
                    }
                    HStack(alignment: .top, spacing: 14) {
                        ForEach(LARKFIELD_STORIES[4...7]) { st in
                            briefCard(st, depth: .glance)
                                .frame(maxWidth: .infinity)
                        }
                    }
                } else if effectiveMid {
                    briefCard(LARKFIELD_STORIES[0], depth: .headlines)
                    LazyVGrid(columns: [GridItem(.flexible(), spacing: 12), GridItem(.flexible(), spacing: 12)], spacing: 12) {
                        ForEach(LARKFIELD_STORIES[1...4]) { st in
                            briefCard(st, depth: .point)
                        }
                    }
                    LazyVGrid(columns: [GridItem(.flexible(), spacing: 12), GridItem(.flexible(), spacing: 12), GridItem(.flexible(), spacing: 12)], spacing: 12) {
                        ForEach(LARKFIELD_STORIES[5...7]) { st in
                            briefCard(st, depth: .glance)
                        }
                    }
                } else {
                    briefCard(LARKFIELD_STORIES[0], depth: .headlines)
                    briefCard(LARKFIELD_STORIES[1], depth: .point)
                    LazyVGrid(columns: [GridItem(.flexible(), spacing: 10), GridItem(.flexible(), spacing: 10)], spacing: 10) {
                        ForEach(LARKFIELD_STORIES[2...7]) { st in
                            briefCard(st, depth: .glance)
                        }
                    }
                }
            }
            .frame(maxWidth: 1120, alignment: .leading)
            .frame(maxWidth: .infinity)
            .padding(.horizontal, effectiveWide ? 28 : 16)
            .padding(.vertical, 14)
        }
        .background(theme.ground.ignoresSafeArea())
        .navigationTitle("Front Page")
        #if os(iOS)
        .navigationBarTitleDisplayMode(.inline)
        #endif
    }

    private func briefCard(_ s: LarkfieldStory, depth: FrontPageBrief.Depth) -> some View {
        FrontPageBrief(
            kicker: s.kicker,
            title: s.title,
            figureValue: s.figureValue,
            figureLabel: s.figureLabel,
            point: s.point,
            detailOneLabel: s.detailOneLabel,
            detailOneText: s.detailOneText,
            detailTwoLabel: s.detailTwoLabel,
            detailTwoText: s.detailTwoText,
            depth: depth
        )
    }

    // MARK: - 3. Ask & 4-Role Harmonized Pure-Metal DotworkView
    private func askView(theme: ThemeValues, width: CGFloat) -> some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 16) {
                AgentThinkingBanner(
                    statusText: isThinking
                        ? "Pure Apple Metal · 4-role OKLCH harmony (\(pagePalette.label) · \(accentPalette.label))"
                        : "Paused · tap Resume to animate Metal surface",
                    paperHex: theme.hex("ground", fallback: "#fbfaf8"),
                    inkHex: theme.hex("text", fallback: "#1b1917"),
                    accentHex: theme.hex("accent", fallback: "#b65a18"),
                    chromeHex: theme.hex("blockBg", fallback: "#e9e8e6"),
                    active: isThinking
                )

                ForEach(Array(askResponses.enumerated()), id: \.offset) { _, item in
                    VStack(alignment: .leading, spacing: 8) {
                        Text(item.q)
                            .font(.system(size: 19, weight: .bold, design: .serif))
                            .foregroundStyle(theme.text)
                        Text(item.a)
                            .font(.body)
                            .foregroundStyle(theme.textSecondary)
                        HStack(spacing: 8) {
                            citationPill("1 · Corridor Log", theme: theme)
                            citationPill("2 · Pantry Map", theme: theme)
                            citationPill("3 · Library Pilot", theme: theme)
                        }
                        .padding(.top, 4)
                    }
                    .padding(18)
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .background(theme.blockBg)
                    .clipShape(RoundedRectangle(cornerRadius: 14, style: .continuous))
                    .paperclipSurface("block")
                }
            }
            .frame(maxWidth: 720, alignment: .leading)
            .frame(maxWidth: .infinity)
            .padding(20)
        }
        .background(theme.ground.ignoresSafeArea())
        #if os(iOS)
        .scrollDismissesKeyboard(.interactively)
        #endif
        .safeAreaInset(edge: .bottom) {
            AskComposerBar(
                prompt: askDraft,
                placeholder: "Ask Minnesota, Together. or The Larkfield Reader...",
                thinking: isThinking,
                promptInput: $askDraft,
                onPromptInputSubmit: submitAsk,
                onSendButton: submitAsk
            )
            .frame(maxWidth: 720)
            .padding(.horizontal, 16)
            .padding(.vertical, 10)
        }
        .navigationTitle("Ask & Metal")
        #if os(iOS)
        .navigationBarTitleDisplayMode(.inline)
        #endif
    }

    private func citationPill(_ label: String, theme: ThemeValues) -> some View {
        Text(label)
            .font(.caption2.weight(.semibold))
            .foregroundStyle(theme.accentInk)
            .padding(.horizontal, 8)
            .padding(.vertical, 4)
            .background(theme.accentTint)
            .clipShape(Capsule())
    }

    private func submitAsk() {
        let q = askDraft.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !q.isEmpty else { return }
        withAnimation(.spring(duration: 0.28, bounce: 0.14)) {
            askResponses.insert((q, "Synthesized from 6 Broadsheet reports and 8 Larkfield front-page briefs under the active \(pagePalette.label) · \(accentPalette.label) theme."), at: 0)
            askDraft = ""
            isThinking = true
            hapticTick += 1
        }
    }

    // MARK: - 4. Components & Interactive Prism Marker Lab
    private func componentsView(theme: ThemeValues, width: CGFloat) -> some View {
        let seeds = ["every-time", "morning-route", "larkfield", "coconut-paper"]
        let currentSeed = seeds[markerSeedIndex % seeds.count]

        return ScrollView {
            VStack(alignment: .leading, spacing: 24) {
                // 1. Live Interactive Prism Marker Pen Lab (real PrismMarkerView.swift!)
                VStack(alignment: .leading, spacing: 14) {
                    HStack {
                        Text("PRISM MARKER · PROCEDURAL PEN ENGINE (SWIFTUI CANVAS)")
                            .font(.caption.weight(.bold))
                            .tracking(0.8)
                            .foregroundStyle(theme.textSecondary)
                        Spacer()
                        Button("Replay") {
                            markerReplayNonce += 1
                            hapticTick += 1
                        }
                        .buttonStyle(.bordered)
                        .controlSize(.small)
                        Button("Seed") {
                            markerSeedIndex += 1
                            markerReplayNonce += 1
                            hapticTick += 1
                        }
                        .buttonStyle(.bordered)
                        .controlSize(.small)
                    }

                    Picker("Variant", selection: $markerVariant) {
                        Text("Highlight").tag(PrismMarkerVariant.highlight)
                        Text("Underline").tag(PrismMarkerVariant.underline)
                        Text("Circle").tag(PrismMarkerVariant.circle)
                    }
                    .pickerStyle(.segmented)
                    .frame(maxWidth: 360)
                    .onChange(of: markerVariant) { _, _ in
                        markerReplayNonce += 1
                        hapticTick += 1
                    }

                    HStack {
                        Spacer()
                        PrismMarker(
                            variant: markerVariant,
                            color: markerVariant == .highlight ? theme.marker.opacity(0.68) : theme.accent,
                            seed: currentSeed,
                            fontSize: 28
                        ) {
                            Text(markerVariant == .circle ? "42 routes" : "The neighbors who keep showing up")
                                .font(.system(size: 26, weight: .bold, design: .serif))
                                .foregroundStyle(theme.text)
                        }
                        .id("\(markerVariant.rawValue)-\(currentSeed)-\(markerReplayNonce)")
                        Spacer()
                    }
                    .padding(.vertical, 24)
                    .background(theme.ground)
                    .overlay(RoundedRectangle(cornerRadius: 12, style: .continuous).stroke(theme.borderSubtle, lineWidth: hairline))
                }
                .padding(18)
                .background(theme.blockBg)
                .clipShape(RoundedRectangle(cornerRadius: 14, style: .continuous))

                // 2. Signature Prism CardStacks (Tap to fan/lift with spring physics!)
                VStack(alignment: .leading, spacing: 12) {
                    Text("CARDSTACK · TAP TO SPRING OPEN (FAN & LIFT)")
                        .font(.caption.weight(.bold))
                        .tracking(0.8)
                        .foregroundStyle(theme.textSecondary)

                    HStack(spacing: 28) {
                        PrismCardStack(
                            title: "Winter Transit Notes",
                            count: 14,
                            noun: "stories",
                            tint: theme.accentSolid,
                            onTint: theme.onAccentSolid,
                            style: .fan,
                            theme: theme
                        )
                        PrismCardStack(
                            title: "Neighborhood Pantry Guides",
                            count: 38,
                            noun: "sites",
                            tint: theme.chart3,
                            onTint: .white,
                            style: .lift,
                            theme: theme
                        )
                        Spacer()
                    }
                    .padding(.vertical, 8)
                }

                // 3. Flat vs Block Card (`surfaces.block` proof!)
                HStack(alignment: .top, spacing: 16) {
                    VStack(alignment: .leading, spacing: 10) {
                        Text("FLAT CARD")
                            .font(.caption2.weight(.bold))
                            .foregroundStyle(theme.accentInk)
                        Text("\(demoCounter)")
                            .font(.system(size: 32, weight: .bold, design: .serif))
                            .monospacedDigit()
                            .contentTransition(.numericText())
                            .foregroundStyle(theme.text)
                        Text("No fill, 1px hairline edge, zero shadow. Tap +12 for native RollingText.")
                            .font(.footnote)
                            .foregroundStyle(theme.textSecondary)
                        Button("+12 Signals") {
                            withAnimation(.spring(duration: 0.35, bounce: 0.15)) {
                                demoCounter += 12
                                hapticTick += 1
                            }
                        }
                        .buttonStyle(.borderedProminent)
                        .tint(theme.accentSolid)
                    }
                    .padding(18)
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .overlay(
                        RoundedRectangle(cornerRadius: 14, style: .continuous)
                            .stroke(theme.borderSubtle, lineWidth: hairline)
                    )

                    VStack(alignment: .leading, spacing: 10) {
                        Text("BLOCK CARD · surfaces.block")
                            .font(.caption2.weight(.bold))
                            .foregroundStyle(theme.accentInk)
                        Text("TextField inside a block automatically switches to `blockField` (white on light, raised on dark).")
                            .font(.footnote)
                            .foregroundStyle(theme.textSecondary)
                        TextField("Field on block", text: $demoFieldText)
                            .padding(.horizontal, 12)
                            .padding(.vertical, 9)
                            .background(theme.blockField)
                            .clipShape(RoundedRectangle(cornerRadius: 8, style: .continuous))
                    }
                    .padding(18)
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .background(theme.blockBg)
                    .clipShape(RoundedRectangle(cornerRadius: 14, style: .continuous))
                    .paperclipSurface("block")
                }

                // 4. Real Native Apple Controls
                VStack(alignment: .leading, spacing: 14) {
                    Text("REAL APPLE CONTROLS (CONFIGURED, NOT REDRAWN)")
                        .font(.caption.weight(.bold))
                        .tracking(0.8)
                        .foregroundStyle(theme.textSecondary)

                    Picker("Mode", selection: $demoSegment) {
                        Text("Edition").tag(0)
                        Text("Reading").tag(1)
                        Text("Archive").tag(2)
                    }
                    .pickerStyle(.segmented)

                    Toggle("Continuous corners & haptics enabled", isOn: $demoToggle)
                        .tint(theme.accentSolid)

                    VStack(alignment: .leading, spacing: 4) {
                        HStack {
                            Text("Editorial density").font(.footnote)
                            Spacer()
                            Text("\(Int(demoSlider * 100))%")
                                .font(.footnote.monospacedDigit())
                                .foregroundStyle(theme.accentInk)
                        }
                        Slider(value: $demoSlider, in: 0...1)
                            .tint(theme.accentSolid)
                    }
                }
                .padding(18)
                .background(theme.blockBg)
                .clipShape(RoundedRectangle(cornerRadius: 14, style: .continuous))
            }
            .frame(maxWidth: 880, alignment: .leading)
            .frame(maxWidth: .infinity)
            .padding(24)
        }
        .background(theme.ground.ignoresSafeArea())
        .navigationTitle("Components")
        #if os(iOS)
        .navigationBarTitleDisplayMode(.inline)
        #endif
    }

    // MARK: - 5. Colors & Tokens Matrix (11 Live Prism Palettes)
    private func colorsMatrixView(theme: ThemeValues) -> some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 20) {
                Text("PROVED PRISM UI v0.178.0 PALETTES · DISPLAY P3")
                    .font(.caption.weight(.bold))
                    .tracking(1.0)
                    .foregroundStyle(theme.textSecondary)

                themePickerBody(theme: theme)
            }
            .frame(maxWidth: 880, alignment: .leading)
            .frame(maxWidth: .infinity)
            .padding(24)
        }
        .background(theme.ground.ignoresSafeArea())
        .navigationTitle("Colors")
        #if os(iOS)
        .navigationBarTitleDisplayMode(.inline)
        #endif
    }

    private func themePickerSheet(theme: ThemeValues) -> some View {
        NavigationStack {
            ScrollView {
                themePickerBody(theme: theme)
                    .padding(20)
            }
            .background(theme.ground.ignoresSafeArea())
            .navigationTitle("Page Color & Accent")
            #if os(iOS)
            .navigationBarTitleDisplayMode(.inline)
            #endif
            .toolbar {
                ToolbarItem(placement: .confirmationAction) {
                    Button("Done") { showThemePopover = false }
                }
            }
        }
    }

    private func themePickerBody(theme: ThemeValues) -> some View {
        VStack(alignment: .leading, spacing: 20) {
            Picker("Appearance", selection: Binding(
                get: { effectiveScheme == .dark },
                set: { forcedDark = $0; hapticTick += 1 }
            )) {
                Text("Light Paper").tag(false)
                Text("Dark Paper").tag(true)
            }
            .pickerStyle(.segmented)

            VStack(alignment: .leading, spacing: 10) {
                Text("PAGE COLOR (11 LIVE PRISM PALETTES)")
                    .font(.caption.weight(.bold))
                    .foregroundStyle(theme.textSecondary)
                LazyVGrid(columns: [GridItem(.adaptive(minimum: 84), spacing: 10)], spacing: 10) {
                    ForEach(PrismPalette.allCases) { p in
                        let active = pagePalette == p
                        let sample = ThemeValues.resolve(
                            colorScheme: effectiveScheme,
                            variants: effectiveScheme == .dark ? ["dark", p.pageVariant, accentPalette.accentVariant] : [p.pageVariant, accentPalette.accentVariant]
                        )
                        Button {
                            withAnimation(.spring(duration: 0.25, bounce: 0.1)) {
                                pagePalette = p
                                accentPalette = p
                                hapticTick += 1
                            }
                        } label: {
                            VStack(spacing: 6) {
                                RoundedRectangle(cornerRadius: 10, style: .continuous)
                                    .fill(sample.ground)
                                    .overlay(
                                        HStack(spacing: 4) {
                                            Circle().fill(sample.blockBg).frame(width: 12, height: 12)
                                            Circle().fill(sample.accent).frame(width: 12, height: 12)
                                        }
                                    )
                                    .overlay(
                                        RoundedRectangle(cornerRadius: 10, style: .continuous)
                                            .stroke(active ? theme.accent : theme.borderSubtle, lineWidth: active ? 2 : 1)
                                    )
                                    .frame(height: 44)
                                Text(p.label)
                                    .font(.caption2.weight(active ? .bold : .regular))
                                    .foregroundStyle(active ? theme.accentInk : theme.textSecondary)
                            }
                        }
                        .buttonStyle(.plain)
                    }
                }
            }

            VStack(alignment: .leading, spacing: 10) {
                Text("ACCENT (ORTHOGONAL TO PAGE COLOR)")
                    .font(.caption.weight(.bold))
                    .foregroundStyle(theme.textSecondary)
                LazyVGrid(columns: [GridItem(.adaptive(minimum: 84), spacing: 10)], spacing: 10) {
                    ForEach(PrismPalette.allCases) { a in
                        let active = accentPalette == a
                        let sample = ThemeValues.resolve(
                            colorScheme: effectiveScheme,
                            variants: effectiveScheme == .dark ? ["dark", pagePalette.pageVariant, a.accentVariant] : [pagePalette.pageVariant, a.accentVariant]
                        )
                        Button {
                            withAnimation(.spring(duration: 0.25, bounce: 0.1)) {
                                accentPalette = a
                                hapticTick += 1
                            }
                        } label: {
                            HStack(spacing: 6) {
                                Circle().fill(sample.accent).frame(width: 12, height: 12)
                                Text(a.label)
                                    .font(.caption2.weight(active ? .bold : .regular))
                                    .foregroundStyle(active ? theme.accentInk : theme.text)
                            }
                            .padding(.horizontal, 10)
                            .padding(.vertical, 8)
                            .frame(maxWidth: .infinity)
                            .background(active ? theme.accentTint : theme.fill)
                            .clipShape(Capsule())
                        }
                        .buttonStyle(.plain)
                    }
                }
            }
        }
    }
}
