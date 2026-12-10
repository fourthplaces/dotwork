import SwiftUI
import DotworkPlayer

// MARK: - 1:1 Prism UI Broadsheet Study View (SwiftUI 6 + Monokrom Fabric Fonts + Pure Apple Metal)

public enum BroadsheetRoute: Equatable, Sendable {
    case edition
    case section(String)
    case resources(String)
    case article(String)
}

public enum BroadsheetMediaMode: String, CaseIterable, Identifiable, Sendable {
    case metal = "metal"
    case sample = "sample"
    public var id: String { rawValue }
    public var label: String {
        switch self {
        case .metal: return "Dotwork Metal (Lead)"
        case .sample: return "Prism Sample (X)"
        }
    }
}

public struct BroadsheetStudyView: View {
    let theme: ThemeValues
    let pageLabel: String
    let accentLabel: String
    let viewportWidth: CGFloat

    @Environment(\.displayScale) private var displayScale
    @State private var route: BroadsheetRoute = .edition
    @State private var engine: StudyLayoutEngine = .study
    @State private var fixture: StudyFixture = .standard
    @State private var mediaMode: BroadsheetMediaMode = .metal
    @State private var isInspecting: Bool = false

    private var hairline: CGFloat { 1.0 / max(1.0, displayScale) }
    private var panelColor: Color { theme.text.opacity(0.05) }
    private var gutter: CGFloat { viewportWidth >= 900 ? 44 : (viewportWidth >= 600 ? 28 : 18) }
    private var contentWidth: CGFloat { min(1300, max(320, viewportWidth - gutter * 2)) }
    private var isWide: Bool { contentWidth >= 720 }
    private var isMid: Bool { contentWidth >= 540 && contentWidth < 720 }

    private var posts: [StudyPost] { StudyData.posts(for: fixture) }
    private var postsById: [String: StudyPost] { Dictionary(uniqueKeysWithValues: posts.map { ($0.id, $0) }) }

    public init(theme: ThemeValues, pageLabel: String, accentLabel: String, viewportWidth: CGFloat) {
        self.theme = theme
        self.pageLabel = pageLabel
        self.accentLabel = accentLabel
        self.viewportWidth = viewportWidth
    }

    public var body: some View {
        ScrollViewReader { proxy in
            ScrollView {
                VStack(alignment: .leading, spacing: 0) {
                    Color.clear.frame(height: 0).id("bs-top")

                    // Study Controls Bar (1:1 with template-broadsheet.tsx)
                    studyControlsBar
                        .padding(.horizontal, gutter)
                        .padding(.vertical, 10)
                        .background(theme.ground)
                    Rectangle().fill(theme.borderSubtle).frame(height: hairline)

                    // Main Broadsheet Page (max 1300px centered)
                    VStack(alignment: .leading, spacing: 0) {
                        switch route {
                        case .edition:
                            editionView
                        case .section(let slug):
                            sectionView(slug: slug)
                        case .resources(let filter):
                            resourcesView(filter: filter)
                        case .article(let id):
                            articleView(id: id)
                        }

                        footerView
                            .padding(.top, 32)
                            .padding(.bottom, 48)
                    }
                    .frame(maxWidth: 1300, alignment: .leading)
                    .padding(.horizontal, gutter)
                    .frame(maxWidth: .infinity)
                }
            }
            .background(theme.ground.ignoresSafeArea())
            .onChange(of: route) { _, _ in
                withAnimation(.easeOut(duration: 0.18)) {
                    proxy.scrollTo("bs-top", anchor: .top)
                }
            }
        }
    }

    // MARK: - Study Controls Strip

    private var studyControlsBar: some View {
        ScrollView(.horizontal, showsIndicators: false) {
            HStack(spacing: 12) {
                // View picker
                Menu {
                    Button("Edition") { route = .edition }
                    Button("Community") { route = .section("community") }
                    Button("Resources") { route = .resources("all") }
                    Divider()
                    ForEach(StudyData.categories) { cat in
                        Button("Section: \(cat.label)") { route = .section(cat.slug) }
                    }
                } label: {
                    controlPill(label: "View", value: currentViewLabel)
                }

                // Layout engine picker (all 7 engines!)
                Menu {
                    ForEach(StudyLayoutEngine.allCases) { eng in
                        Button {
                            engine = eng
                            route = .edition
                        } label: {
                            if engine == eng {
                                Label(eng.label, systemImage: "checkmark")
                            } else {
                                Text(eng.label)
                            }
                        }
                    }
                } label: {
                    controlPill(label: "Layout", value: engine.label)
                }

                // Sample fixture picker
                Menu {
                    ForEach(StudyFixture.allCases) { fx in
                        Button {
                            fixture = fx
                        } label: {
                            if fixture == fx {
                                Label(fx.label, systemImage: "checkmark")
                            } else {
                                Text(fx.label)
                            }
                        }
                    }
                } label: {
                    controlPill(label: "Sample", value: fixture.label)
                }

                // Media mode picker (Pure Metal vs Prism Sample X)
                Menu {
                    ForEach(BroadsheetMediaMode.allCases) { mode in
                        Button {
                            mediaMode = mode
                        } label: {
                            if mediaMode == mode {
                                Label(mode.label, systemImage: "checkmark")
                            } else {
                                Text(mode.label)
                            }
                        }
                    }
                } label: {
                    controlPill(label: "Media", value: mediaMode == .metal ? "Dotwork Metal" : "Prism Sample")
                }

                // Inspect toggle
                Button {
                    withAnimation(.spring(duration: 0.22, bounce: 0.1)) {
                        isInspecting.toggle()
                    }
                } label: {
                    HStack(spacing: 6) {
                        Circle()
                            .fill(isInspecting ? theme.accentSolid : theme.borderStrong)
                            .frame(width: 8, height: 8)
                        Text("Inspect")
                            .font(FabricFont.sans(12, weight: .semibold))
                            .foregroundStyle(isInspecting ? theme.accentInk : theme.textSecondary)
                    }
                    .padding(.horizontal, 10)
                    .padding(.vertical, 6)
                    .background(isInspecting ? theme.accentTint : panelColor)
                    .clipShape(RoundedRectangle(cornerRadius: 8, style: .continuous))
                    .overlay(RoundedRectangle(cornerRadius: 8, style: .continuous).stroke(isInspecting ? theme.accent : theme.borderSubtle, lineWidth: hairline))
                }
                .buttonStyle(.plain)
            }
        }
    }

    private var currentViewLabel: String {
        switch route {
        case .edition: return "Edition"
        case .section(let slug): return StudyData.categories.first { $0.slug == slug }?.label ?? "Section"
        case .resources: return "Resources"
        case .article: return "Article"
        }
    }

    private func controlPill(label: String, value: String) -> some View {
        HStack(spacing: 6) {
            Text(label)
                .font(FabricFont.sans(12, weight: .regular))
                .foregroundStyle(theme.textSecondary)
            HStack(spacing: 4) {
                Text(value)
                    .font(FabricFont.sans(12, weight: .semibold))
                    .foregroundStyle(theme.text)
                Image(systemName: "chevron.up.chevron.down")
                    .font(.system(size: 9, weight: .semibold))
                    .foregroundStyle(theme.textTertiary)
            }
            .padding(.horizontal, 9)
            .padding(.vertical, 5)
            .background(panelColor)
            .clipShape(RoundedRectangle(cornerRadius: 8, style: .continuous))
            .overlay(RoundedRectangle(cornerRadius: 8, style: .continuous).stroke(theme.borderSubtle, lineWidth: hairline))
        }
    }

    // MARK: - Mastheads (Full & Compact)

    private var fullMasthead: some View {
        VStack(alignment: .leading, spacing: 0) {
            // Utility strip
            HStack {
                Text("INDEPENDENT COMMUNITY NOTES FOR MINNESOTA")
                    .font(FabricFont.sans(11, weight: .semibold))
                    .tracking(0.8)
                    .foregroundStyle(theme.textSecondary)
                Spacer()
                if isWide || isMid {
                    Text("EXAMPLE WEEKLY EDITION")
                        .font(FabricFont.sans(11, weight: .semibold))
                        .tracking(0.8)
                        .foregroundStyle(theme.textSecondary)
                }
            }
            .padding(.top, 16)

            // Giant Condensed Display Nameplate (exact full-measure ratio 0.1127 * width)
            Button { route = .edition } label: {
                Text("MINNESOTA, TOGETHER.")
                    .font(FabricFont.condensed(max(44, min(146, contentWidth * 0.122))))
                    .tracking(-2.4)
                    .lineLimit(1)
                    .minimumScaleFactor(0.45)
                    .foregroundStyle(theme.text)
                    .frame(maxWidth: .infinity, alignment: .leading)
            }
            .buttonStyle(.plain)
            .padding(.top, 6)

            // Dateline bar
            Group {
                if isWide || isMid {
                    HStack(spacing: 12) {
                        Text("MONDAY, SEPTEMBER 14, 2026")
                            .foregroundStyle(theme.text)
                        Text("·").foregroundStyle(theme.textTertiary)
                        Text("TWIN CITIES · VOL. 1, NO. 3")
                            .foregroundStyle(theme.textSecondary)
                        Text("·").foregroundStyle(theme.textTertiary)
                        Text("EXAMPLE CONTENT THROUGHOUT")
                            .foregroundStyle(theme.textSecondary)
                    }
                } else {
                    VStack(alignment: .leading, spacing: 3) {
                        Text("MONDAY, SEPTEMBER 14, 2026").foregroundStyle(theme.text)
                        Text("TWIN CITIES · VOL. 1, NO. 3").foregroundStyle(theme.textSecondary)
                    }
                }
            }
            .font(FabricFont.sans(12, weight: .semibold))
            .tracking(0.8)
            .padding(.top, 12)
            .padding(.bottom, 18)

            // Section nav bordered top & bottom with hairline rules (no pills!)
            Rectangle().fill(theme.borderSubtle).frame(height: hairline)
            ScrollView(.horizontal, showsIndicators: false) {
                HStack(spacing: 24) {
                    ForEach(StudyData.categories) { cat in
                        Button {
                            route = .section(cat.slug)
                        } label: {
                            Text(cat.label)
                                .font(FabricFont.sans(15, weight: .bold))
                                .foregroundStyle(theme.text)
                        }
                        .buttonStyle(.plain)
                    }
                    Button {
                        route = .resources("all")
                    } label: {
                        Text("Resources")
                            .font(FabricFont.sans(15, weight: .bold))
                            .foregroundStyle(theme.text)
                    }
                    .buttonStyle(.plain)
                }
                .padding(.vertical, 14)
            }
            Rectangle().fill(theme.borderSubtle).frame(height: hairline)
        }
    }

    private var compactMasthead: some View {
        VStack(alignment: .leading, spacing: 0) {
            HStack {
                Button { route = .edition } label: {
                    Text("MINNESOTA, TOGETHER.")
                        .font(FabricFont.condensed(26))
                        .tracking(-0.5)
                        .foregroundStyle(theme.text)
                }
                .buttonStyle(.plain)
                Spacer()
                Text("MONDAY, SEPTEMBER 14, 2026")
                    .font(FabricFont.sans(11, weight: .semibold))
                    .tracking(0.7)
                    .foregroundStyle(theme.textSecondary)
            }
            .padding(.vertical, 14)
            Rectangle().fill(theme.borderSubtle).frame(height: hairline)

            Button { route = .edition } label: {
                HStack(spacing: 6) {
                    Image(systemName: "arrow.left").font(.caption.weight(.semibold))
                    Text("BACK TO THE EDITION")
                        .font(FabricFont.sans(11, weight: .semibold))
                        .tracking(0.8)
                }
                .foregroundStyle(theme.text)
            }
            .buttonStyle(.plain)
            .padding(.top, 20)
        }
    }

    // MARK: - Edition View (All 7 Engines)

    private var editionView: some View {
        let bands = StudyData.layout(posts, engine: engine, pageWidth: contentWidth)
        return VStack(alignment: .leading, spacing: 0) {
            fullMasthead

            if isInspecting {
                HStack {
                    Text("Inspect active · Engine: \(engine.label) · \(posts.count) posts across \(bands.count) bands · Measure: \(Int(contentWidth))pt")
                        .font(FabricFont.sans(12, weight: .medium))
                        .foregroundStyle(theme.text)
                    Spacer()
                }
                .padding(12)
                .background(panelColor)
                .clipShape(RoundedRectangle(cornerRadius: 8, style: .continuous))
                .overlay(RoundedRectangle(cornerRadius: 8, style: .continuous).stroke(theme.borderSubtle, lineWidth: hairline))
                .padding(.top, 16)
            }

            if engine == .equal {
                HStack {
                    Text("Equal-card comparison: The same 22 posts in editorial order, three to a row.")
                        .font(FabricFont.sans(13, weight: .medium))
                        .foregroundStyle(theme.textSecondary)
                    Spacer()
                }
                .padding(12)
                .background(panelColor)
                .clipShape(RoundedRectangle(cornerRadius: 8, style: .continuous))
                .padding(.top, 16)
            }

            ForEach(Array(bands.enumerated()), id: \.element.id) { idx, band in
                bandView(band, isFirst: idx == 0)
            }
        }
    }

    @ViewBuilder
    private func bandView(_ band: StudyBand, isFirst: Bool) -> some View {
        switch band {
        case .lead(_, let label, let lead, let supporting, let briefs):
            VStack(alignment: .leading, spacing: 20) {
                Text(label.uppercased())
                    .font(FabricFont.sans(12, weight: .semibold))
                    .tracking(0.9)
                    .foregroundStyle(theme.textSecondary)

                if isWide {
                    HStack(alignment: .top, spacing: 0) {
                        VStack(alignment: .leading, spacing: 20) {
                            ForEach(lead) { cell in
                                if let p = postsById[cell.id] { storyView(p, cell: cell) }
                            }
                        }
                        .frame(maxWidth: .infinity, alignment: .leading)
                        .padding(.trailing, 18)

                        Rectangle().fill(theme.borderSubtle).frame(width: hairline)

                        VStack(alignment: .leading, spacing: 22) {
                            ForEach(Array(supporting.enumerated()), id: \.element.id) { idx, cell in
                                if idx > 0 { Rectangle().fill(theme.borderSubtle).frame(height: hairline) }
                                if let p = postsById[cell.id] { storyView(p, cell: cell) }
                            }
                        }
                        .frame(width: max(200, (contentWidth - 76) * 0.25), alignment: .leading)
                        .padding(.horizontal, 18)

                        Rectangle().fill(theme.borderSubtle).frame(width: hairline)

                        VStack(alignment: .leading, spacing: 22) {
                            ForEach(Array(briefs.enumerated()), id: \.element.id) { idx, cell in
                                if idx > 0 { Rectangle().fill(theme.borderSubtle).frame(height: hairline) }
                                if let p = postsById[cell.id] { storyView(p, cell: cell) }
                            }
                        }
                        .frame(width: max(200, (contentWidth - 76) * 0.25), alignment: .leading)
                        .padding(.leading, 18)
                    }
                } else {
                    VStack(alignment: .leading, spacing: 22) {
                        ForEach(lead) { cell in
                            if let p = postsById[cell.id] { storyView(p, cell: cell) }
                        }
                        Rectangle().fill(theme.borderSubtle).frame(height: hairline)
                        ForEach(Array(supporting.enumerated()), id: \.element.id) { idx, cell in
                            if idx > 0 { Rectangle().fill(theme.borderSubtle).frame(height: hairline) }
                            if let p = postsById[cell.id] { storyView(p, cell: cell) }
                        }
                        Rectangle().fill(theme.borderSubtle).frame(height: hairline)
                        ForEach(Array(briefs.enumerated()), id: \.element.id) { idx, cell in
                            if idx > 0 { Rectangle().fill(theme.borderSubtle).frame(height: hairline) }
                            if let p = postsById[cell.id] { storyView(p, cell: cell) }
                        }
                    }
                }
            }
            .padding(.top, 30)
            .padding(.bottom, 36)
            Rectangle().fill(theme.borderSubtle).frame(height: hairline)

        case .trios(_, let label, let rows):
            VStack(alignment: .leading, spacing: 24) {
                Text(label)
                    .font(FabricFont.serif(isWide ? 40 : 30, weight: .medium))
                    .tracking(-0.6)
                    .foregroundStyle(theme.text)

                VStack(alignment: .leading, spacing: 28) {
                    ForEach(Array(rows.enumerated()), id: \.offset) { rIdx, row in
                        if rIdx > 0 { Rectangle().fill(theme.borderSubtle).frame(height: hairline) }
                        if isWide {
                            HStack(alignment: .top, spacing: 0) {
                                ForEach(Array(row.enumerated()), id: \.element.id) { cIdx, cell in
                                    if cIdx > 0 { Rectangle().fill(theme.borderSubtle).frame(width: hairline).padding(.horizontal, 18) }
                                    if let p = postsById[cell.id] {
                                        storyView(p, cell: cell)
                                            .frame(maxWidth: .infinity, alignment: .leading)
                                    }
                                }
                            }
                        } else {
                            VStack(alignment: .leading, spacing: 20) {
                                ForEach(Array(row.enumerated()), id: \.element.id) { cIdx, cell in
                                    if cIdx > 0 { Rectangle().fill(theme.borderSubtle).frame(height: hairline) }
                                    if let p = postsById[cell.id] { storyView(p, cell: cell) }
                                }
                            }
                        }
                    }
                }
            }
            .padding(.top, 32)
            .padding(.bottom, 36)
            Rectangle().fill(theme.borderSubtle).frame(height: hairline)

        case .ledger(_, let label, let cells):
            VStack(alignment: .leading, spacing: 24) {
                Text(label)
                    .font(FabricFont.serif(isWide ? 40 : 30, weight: .medium))
                    .tracking(-0.6)
                    .foregroundStyle(theme.text)

                if isWide || isMid {
                    let left = cells.enumerated().filter { $0.offset % 2 == 0 }.map { $0.element }
                    let right = cells.enumerated().filter { $0.offset % 2 == 1 }.map { $0.element }
                    HStack(alignment: .top, spacing: 0) {
                        VStack(alignment: .leading, spacing: 18) {
                            ForEach(left) { cell in
                                if let p = postsById[cell.id] {
                                    if !p.isResourcePanel { Rectangle().fill(theme.borderSubtle).frame(height: hairline) }
                                    storyView(p, cell: cell)
                                }
                            }
                        }
                        .frame(maxWidth: .infinity, alignment: .leading)
                        .padding(.trailing, 18)

                        Rectangle().fill(theme.borderSubtle).frame(width: hairline)

                        VStack(alignment: .leading, spacing: 18) {
                            ForEach(right) { cell in
                                if let p = postsById[cell.id] {
                                    if !p.isResourcePanel { Rectangle().fill(theme.borderSubtle).frame(height: hairline) }
                                    storyView(p, cell: cell)
                                }
                            }
                        }
                        .frame(maxWidth: .infinity, alignment: .leading)
                        .padding(.leading, 18)
                    }
                } else {
                    VStack(alignment: .leading, spacing: 18) {
                        ForEach(cells) { cell in
                            if let p = postsById[cell.id] {
                                if !p.isResourcePanel { Rectangle().fill(theme.borderSubtle).frame(height: hairline) }
                                storyView(p, cell: cell)
                            }
                        }
                    }
                }
            }
            .padding(.top, 32)
            .padding(.bottom, 36)
            Rectangle().fill(theme.borderSubtle).frame(height: hairline)

        case .equal(_, let cells):
            Group {
                if isWide {
                    HStack(alignment: .top, spacing: 28) {
                        ForEach(cells) { cell in
                            if let p = postsById[cell.id] {
                                storyView(p, cell: cell).frame(maxWidth: .infinity, alignment: .leading)
                            }
                        }
                    }
                } else {
                    VStack(alignment: .leading, spacing: 22) {
                        ForEach(cells) { cell in
                            if let p = postsById[cell.id] { storyView(p, cell: cell) }
                        }
                    }
                }
            }
            .padding(.vertical, 28)
            Rectangle().fill(theme.borderSubtle).frame(height: hairline)

        case .fittedRows(_, let label, _, _, let rows):
            VStack(alignment: .leading, spacing: 24) {
                Text(label)
                    .font(FabricFont.serif(isWide ? 40 : 30, weight: .medium))
                    .tracking(-0.6)
                    .foregroundStyle(theme.text)
                ForEach(Array(rows.enumerated()), id: \.offset) { rIdx, row in
                    if rIdx > 0 { Rectangle().fill(theme.borderSubtle).frame(height: hairline) }
                    if isWide {
                        HStack(alignment: .top, spacing: 0) {
                            ForEach(Array(row.enumerated()), id: \.offset) { cIdx, stack in
                                if cIdx > 0 { Rectangle().fill(theme.borderSubtle).frame(width: hairline).padding(.horizontal, 18) }
                                VStack(alignment: .leading, spacing: 20) {
                                    ForEach(Array(stack.enumerated()), id: \.element.id) { sIdx, cell in
                                        if sIdx > 0 { Rectangle().fill(theme.borderSubtle).frame(height: hairline) }
                                        if let p = postsById[cell.id] { storyView(p, cell: cell) }
                                    }
                                }
                                .frame(maxWidth: .infinity, alignment: .leading)
                            }
                        }
                    } else {
                        VStack(alignment: .leading, spacing: 20) {
                            ForEach(row.flatMap { $0 }) { cell in
                                if let p = postsById[cell.id] { storyView(p, cell: cell) }
                            }
                        }
                    }
                }
            }
            .padding(.vertical, 32)
            Rectangle().fill(theme.borderSubtle).frame(height: hairline)

        case .fittedColumns(_, let label, let columns):
            VStack(alignment: .leading, spacing: 24) {
                Text(label)
                    .font(FabricFont.serif(isWide ? 40 : 30, weight: .medium))
                    .tracking(-0.6)
                    .foregroundStyle(theme.text)
                if isWide {
                    HStack(alignment: .top, spacing: 0) {
                        ForEach(Array(columns.enumerated()), id: \.offset) { cIdx, col in
                            if cIdx > 0 { Rectangle().fill(theme.borderSubtle).frame(width: hairline).padding(.horizontal, 18) }
                            VStack(alignment: .leading, spacing: 22) {
                                ForEach(Array(col.enumerated()), id: \.element.id) { sIdx, cell in
                                    if sIdx > 0 { Rectangle().fill(theme.borderSubtle).frame(height: hairline) }
                                    if let p = postsById[cell.id] { storyView(p, cell: cell) }
                                }
                            }
                            .frame(maxWidth: .infinity, alignment: .leading)
                        }
                    }
                } else {
                    VStack(alignment: .leading, spacing: 22) {
                        ForEach(columns.flatMap { $0 }) { cell in
                            if let p = postsById[cell.id] { storyView(p, cell: cell) }
                        }
                    }
                }
            }
            .padding(.vertical, 32)
            Rectangle().fill(theme.borderSubtle).frame(height: hairline)

        case .spineRow(_, let row):
            spineRowView(row, isFirst: isFirst, isOnPanel: false)

        case .package(_, let label, let sublabel, let isTinted, let rows, let tail):
            VStack(alignment: .leading, spacing: 16) {
                (Text(label + " ").foregroundStyle(theme.text) + Text(sublabel).foregroundStyle(theme.textSecondary))
                    .font(FabricFont.serif(isWide ? 36 : 28, weight: .medium))
                    .tracking(-0.5)

                ForEach(rows) { row in
                    spineRowView(row, isFirst: false, isOnPanel: isTinted)
                }

                if !tail.isEmpty {
                    Rectangle().fill(theme.borderSubtle).frame(height: hairline)
                    VStack(alignment: .leading, spacing: 0) {
                        ForEach(tail.flatMap { $0 }) { cell in
                            if let p = postsById[cell.id] { listItemView(p, cell: cell) }
                        }
                    }
                }
            }
            .padding(isTinted ? 20 : 0)
            .background(isTinted ? panelColor : Color.clear)
            .clipShape(RoundedRectangle(cornerRadius: isTinted ? 10 : 0, style: .continuous))
            .padding(.top, 32)
        }
    }

    // MARK: - Story Card & Spine Row Anatomy

    @ViewBuilder
    private func storyView(_ post: StudyPost, cell: StudyCell) -> some View {
        let role = cell.role
        let hasPhoto = cell.hasImage && role != .brief && role != .ledger
        let isPanel = post.isResourcePanel && (role == .neighborhood || role == .ledger || role == .equal)
        let isCompact = role == .brief || role == .ledger

        Button {
            route = .article(post.id)
        } label: {
            VStack(alignment: .leading, spacing: 0) {
                if hasPhoto {
                    photoView(post, isLead: role == .lead)
                        .padding(.bottom, 14)
                }

                HStack(alignment: .top, spacing: 12) {
                    if post.type == .event, let m = post.dateMonth, let d = post.dateDay {
                        VStack(alignment: .leading, spacing: 0) {
                            Text(m)
                                .font(FabricFont.sans(11, weight: .semibold))
                                .tracking(0.8)
                            Text(d)
                                .font(FabricFont.condensed(42, black: true))
                                .tracking(-0.8)
                        }
                        .foregroundStyle(theme.accentInk)
                        .frame(minWidth: 48, alignment: .leading)
                    }

                    VStack(alignment: .leading, spacing: 8) {
                        // Kicker + optional timestamp
                        HStack {
                            Text(post.kicker.uppercased())
                                .font(FabricFont.sans(12, weight: .semibold))
                                .tracking(0.8)
                                .foregroundStyle(theme.accentInk)
                            Spacer()
                            if isCompact, let ts = post.timestamp {
                                Text(ts.uppercased())
                                    .font(FabricFont.sans(11, weight: .semibold))
                                    .tracking(0.6)
                                    .foregroundStyle(theme.textSecondary)
                            }
                        }

                        // Serif headline (zero truncation!)
                        Text(post.title)
                            .font(FabricFont.serif(titleSize(for: role), weight: .bold))
                            .tracking(-0.2)
                            .foregroundStyle(theme.text)
                            .multilineTextAlignment(.leading)
                            .fixedSize(horizontal: false, vertical: true)

                        if let deck = post.deck {
                            Text(deck)
                                .font(FabricFont.sans(role == .lead ? 16 : (isCompact ? 14 : 15), weight: .regular))
                                .foregroundStyle(theme.textSecondary)
                                .multilineTextAlignment(.leading)
                                .fixedSize(horizontal: false, vertical: true)
                        }

                        if role == .lead {
                            Text(post.firstParagraph)
                                .font(FabricFont.sans(15, weight: .regular))
                                .foregroundStyle(theme.text)
                                .multilineTextAlignment(.leading)
                                .fixedSize(horizontal: false, vertical: true)
                                .padding(.top, 6)
                        }

                        if !post.factsLine.isEmpty {
                            Text(post.factsLine.uppercased())
                                .font(FabricFont.sans(11, weight: .semibold))
                                .tracking(0.7)
                                .foregroundStyle(theme.textSecondary)
                                .padding(.top, 2)
                        }

                        if isCompact {
                            HStack(spacing: 4) {
                                Text(post.linkLabel)
                                Image(systemName: "arrow.right").font(.caption)
                            }
                            .font(FabricFont.sans(13, weight: .medium))
                            .foregroundStyle(theme.text)
                            .padding(.top, 4)
                        }
                    }
                }
            }
            .padding(isPanel ? 18 : 0)
            .frame(maxWidth: .infinity, alignment: .leading)
            .background(isPanel ? panelColor : Color.clear)
            .clipShape(RoundedRectangle(cornerRadius: isPanel ? 6 : 0, style: .continuous))
            .overlay(alignment: .topTrailing) {
                if isInspecting {
                    Text("#\(cell.rank + 1) · \(role.rawValue)")
                        .font(.system(size: 10, weight: .bold, design: .monospaced))
                        .foregroundStyle(theme.onAccentSolid)
                        .padding(.horizontal, 6)
                        .padding(.vertical, 2)
                        .background(theme.accentSolid)
                        .clipShape(RoundedRectangle(cornerRadius: 4))
                        .padding(4)
                }
            }
            .overlay {
                if isInspecting {
                    RoundedRectangle(cornerRadius: 4)
                        .strokeBorder(theme.accent.opacity(0.55), style: StrokeStyle(lineWidth: 1, dash: [4, 3]))
                }
            }
        }
        .buttonStyle(.plain)
    }

    @ViewBuilder
    private func spineRowView(_ row: StudySpineRow, isFirst: Bool, isOnPanel: Bool) -> some View {
        if let anchor = postsById[row.anchor.id] {
            VStack(alignment: .leading, spacing: 0) {
                if !isFirst { Rectangle().fill(theme.borderSubtle).frame(height: hairline) }
                Group {
                    if isWide {
                        HStack(alignment: .top, spacing: 0) {
                            VStack(alignment: .leading, spacing: 12) {
                                storyView(anchor, cell: row.anchor)
                                if row.isFeature && !row.list.isEmpty {
                                    Rectangle().fill(theme.borderSubtle).frame(height: hairline)
                                    ForEach(row.list) { item in
                                        if let p = postsById[item.id] { listItemView(p, cell: item) }
                                    }
                                }
                            }
                            .frame(maxWidth: .infinity, alignment: .leading)
                            .padding(.trailing, 18)

                            if row.isFeature && anchor.hasMedia {
                                Rectangle().fill(theme.borderSubtle).frame(width: hairline)
                                photoView(anchor, isLead: row.anchor.rank == 0)
                                    .frame(width: contentWidth * 0.56)
                                    .padding(.leading, 18)
                            } else {
                                if let sec = row.second, let secPost = postsById[sec.id] {
                                    Rectangle().fill(theme.borderSubtle).frame(width: hairline)
                                    storyView(secPost, cell: sec)
                                        .frame(width: contentWidth * 0.28, alignment: .leading)
                                        .padding(.horizontal, 18)
                                } else if anchor.hasMedia {
                                    Rectangle().fill(theme.borderSubtle).frame(width: hairline)
                                    photoView(anchor, isLead: row.anchor.rank == 0)
                                        .frame(width: contentWidth * 0.28)
                                        .padding(.horizontal, 18)
                                }
                                if !row.list.isEmpty {
                                    Rectangle().fill(theme.borderSubtle).frame(width: hairline)
                                    VStack(alignment: .leading, spacing: 0) {
                                        ForEach(row.list) { item in
                                            if let p = postsById[item.id] { listItemView(p, cell: item) }
                                        }
                                    }
                                    .frame(width: contentWidth * 0.28, alignment: .leading)
                                    .padding(.leading, 18)
                                }
                            }
                        }
                    } else {
                        VStack(alignment: .leading, spacing: 16) {
                            if anchor.hasMedia { photoView(anchor, isLead: row.anchor.rank == 0) }
                            storyView(anchor, cell: row.anchor)
                            if let sec = row.second, let secPost = postsById[sec.id] {
                                Rectangle().fill(theme.borderSubtle).frame(height: hairline)
                                storyView(secPost, cell: sec)
                            }
                            ForEach(row.list) { item in
                                if let p = postsById[item.id] { listItemView(p, cell: item) }
                            }
                        }
                    }
                }
                .padding(.vertical, 24)
            }
        }
    }

    private func listItemView(_ post: StudyPost, cell: StudyCell) -> some View {
        Button { route = .article(post.id) } label: {
            VStack(alignment: .leading, spacing: 0) {
                (Text("\(post.itemLeadLabel): ").font(FabricFont.sans(15, weight: .bold))
                    + Text(post.title).font(FabricFont.sans(15, weight: .medium)))
                    .foregroundStyle(theme.text)
                    .multilineTextAlignment(.leading)
                    .fixedSize(horizontal: false, vertical: true)
                    .padding(.vertical, 10)
                Rectangle().fill(theme.borderSubtle).frame(height: hairline)
            }
        }
        .buttonStyle(.plain)
    }

    // MARK: - Photo Slot (Pure Apple Metal DotworkView OR Prism Sample X Placeholder)

    private func photoView(_ post: StudyPost, isLead: Bool) -> some View {
        let useMetal = mediaMode == .metal && isLead
        let paperHex = theme.hex("ground", fallback: "#fbfaf8")
        let inkHex = theme.hex("text", fallback: "#1b1917")
        let accentHex = theme.hex("accent", fallback: "#b65a18")
        let chromeHex = theme.hex("blockBg", fallback: "#e9e8e6")

        return VStack(alignment: .leading, spacing: 8) {
            ZStack {
                if useMetal {
                    DotworkView("agent-thinking")
                        .playing(true)
                        .role("paper", paperHex)
                        .role("ink", inkHex)
                        .role("accent", accentHex)
                        .role("chrome", chromeHex)
                } else {
                    ZStack {
                        theme.text.opacity(0.11)
                        Canvas { ctx, size in
                            var p = Path()
                            p.move(to: .zero)
                            p.addLine(to: CGPoint(x: size.width, y: size.height))
                            p.move(to: CGPoint(x: size.width, y: 0))
                            p.addLine(to: CGPoint(x: 0, y: size.height))
                            ctx.stroke(p, with: .color(theme.text.opacity(0.22)), lineWidth: 1)
                        }
                    }
                }
            }
            .aspectRatio(3.0 / 2.0, contentMode: .fit)
            .clipped()
            .overlay(Rectangle().stroke(theme.text.opacity(0.18), lineWidth: hairline))

            if useMetal {
                (Text("Live pure-Metal Dotwork surface harmonized with \(pageLabel) · \(accentLabel). ")
                    .font(FabricFont.sans(12, weight: .regular))
                    + Text("DOTWORK METAL")
                    .font(FabricFont.sans(10, weight: .semibold)))
                    .foregroundStyle(theme.textSecondary)
            } else {
                (Text("A placeholder for a photograph. ")
                    .font(FabricFont.sans(12, weight: .regular))
                    + Text("PRISM SAMPLE")
                    .font(FabricFont.sans(10, weight: .semibold)))
                    .foregroundStyle(theme.textSecondary)
            }
        }
    }

    // MARK: - Section Destination

    private func sectionView(slug: String) -> some View {
        let cat = StudyData.categories.first { $0.slug == slug } ?? StudyData.categories[0]
        let inSec = posts.filter { $0.tags.contains(cat.slug) }.sorted { $0.priority > $1.priority }
        let lead = inSec.first
        let rest = Array(inSec.dropFirst())
        let deck = slug == "community"
            ? "People, places, and projects bringing the Twin Cities together."
            : "\(cat.label): local stories, updates, and ways to take part."

        return VStack(alignment: .leading, spacing: 24) {
            compactMasthead
            VStack(alignment: .leading, spacing: 10) {
                Text("SECTION")
                    .font(FabricFont.sans(12, weight: .semibold))
                    .tracking(0.8)
                    .foregroundStyle(theme.accentInk)
                HStack(alignment: .firstTextBaseline) {
                    Text(cat.label)
                        .font(FabricFont.serif(isWide ? 50 : 38, weight: .bold))
                        .foregroundStyle(theme.text)
                    Spacer()
                    Text("\(inSec.count) \(inSec.count == 1 ? "ITEM" : "ITEMS")")
                        .font(FabricFont.sans(11, weight: .semibold))
                        .tracking(0.8)
                        .foregroundStyle(theme.textSecondary)
                }
                Text(deck)
                    .font(FabricFont.sans(18, weight: .medium))
                    .foregroundStyle(theme.text)
            }
            .padding(.bottom, 20)
            Rectangle().fill(theme.borderSubtle).frame(height: hairline)

            if let lead {
                storyView(lead, cell: StudyCell(id: lead.id, role: .lead, hasImage: lead.hasMedia, rank: 0))
                Rectangle().fill(theme.borderSubtle).frame(height: hairline)
            }

            VStack(alignment: .leading, spacing: 20) {
                ForEach(Array(rest.enumerated()), id: \.element.id) { idx, p in
                    if idx > 0 { Rectangle().fill(theme.borderSubtle).frame(height: hairline) }
                    storyView(p, cell: StudyCell(id: p.id, role: .supporting, hasImage: false, rank: idx + 1))
                }
            }
        }
    }

    // MARK: - Resources Destination (Live FilterChips)

    private func resourcesView(filter: String) -> some View {
        let allRes = posts.filter { $0.tags.contains("resources") }
        let shown = filter == "all" ? allRes : allRes.filter { $0.type.rawValue == filter }

        return VStack(alignment: .leading, spacing: 20) {
            compactMasthead
            VStack(alignment: .leading, spacing: 10) {
                Text("EXAMPLE DIRECTORY")
                    .font(FabricFont.sans(12, weight: .semibold))
                    .tracking(0.8)
                    .foregroundStyle(theme.accentInk)
                HStack(alignment: .firstTextBaseline) {
                    Text("Resources")
                        .font(FabricFont.serif(isWide ? 50 : 38, weight: .bold))
                        .foregroundStyle(theme.text)
                    Spacer()
                    Text("\(shown.count) SHOWN")
                        .font(FabricFont.sans(11, weight: .semibold))
                        .tracking(0.8)
                        .foregroundStyle(theme.textSecondary)
                }
                Text("Find local help, practical guides, and ways to lend a hand.")
                    .font(FabricFont.sans(18, weight: .medium))
                    .foregroundStyle(theme.text)
            }
            Rectangle().fill(theme.borderSubtle).frame(height: hairline)

            ScrollView(.horizontal, showsIndicators: false) {
                HStack(spacing: 8) {
                    ForEach(StudyData.resourceTypes, id: \.id) { item in
                        let count = item.id == "all" ? allRes.count : allRes.filter { $0.type.rawValue == item.id }.count
                        let active = filter == item.id
                        Button {
                            route = .resources(item.id)
                        } label: {
                            Text("\(item.label) (\(count))")
                                .font(FabricFont.sans(13, weight: active ? .semibold : .medium))
                                .foregroundStyle(active ? theme.accentInk : theme.textSecondary)
                                .padding(.horizontal, 12)
                                .padding(.vertical, 6)
                                .background(active ? theme.accentTint : Color.clear)
                                .clipShape(Capsule())
                                .overlay(Capsule().stroke(active ? theme.accent : theme.borderSubtle, lineWidth: hairline))
                        }
                        .buttonStyle(.plain)
                    }
                }
            }

            Rectangle().fill(theme.borderSubtle).frame(height: hairline)
            VStack(alignment: .leading, spacing: 20) {
                ForEach(Array(shown.enumerated()), id: \.element.id) { idx, p in
                    if idx > 0 { Rectangle().fill(theme.borderSubtle).frame(height: hairline) }
                    storyView(p, cell: StudyCell(id: p.id, role: .ledger, hasImage: false, rank: idx))
                }
            }
        }
    }

    // MARK: - Full Article Destination (2-Column Reading Layout + Context Rail)

    private func articleView(id: String) -> some View {
        let post = postsById[id] ?? posts[0]
        let related = posts.filter { $0.id != post.id && !$0.tags.filter({ post.tags.contains($0) }).isEmpty }.prefix(3)
        let place = [post.address, post.city].compactMap { $0 }.joined(separator: ", ")
        let details: [(String, String)] = [
            ("Type", post.type.rawValue),
            ("Place", place),
            ("Deadline", post.deadline ?? ""),
            ("Source", post.sourceName),
        ].filter { !$0.1.isEmpty }

        return VStack(alignment: .leading, spacing: 20) {
            compactMasthead

            Text("SAMPLE ARTICLE · FICTIONAL CONTENT FOR A DESIGN STUDY")
                .font(FabricFont.sans(12, weight: .semibold))
                .tracking(0.8)
                .foregroundStyle(theme.textSecondary)
                .padding(.bottom, 8)
                .frame(maxWidth: .infinity, alignment: .leading)
                .overlay(alignment: .bottom) { Rectangle().fill(theme.borderSubtle).frame(height: hairline) }

            Group {
                if isWide {
                    HStack(alignment: .top, spacing: 48) {
                        articleMainColumn(post)
                            .frame(maxWidth: .infinity, alignment: .leading)
                        articleContextRail(post, details: details, related: Array(related))
                            .frame(width: 270, alignment: .leading)
                    }
                } else {
                    VStack(alignment: .leading, spacing: 32) {
                        articleMainColumn(post)
                        articleContextRail(post, details: details, related: Array(related))
                    }
                }
            }
            .padding(.top, 12)
        }
    }

    private func articleMainColumn(_ post: StudyPost) -> some View {
        VStack(alignment: .leading, spacing: 14) {
            HStack {
                Text(post.kicker.uppercased())
                    .font(FabricFont.sans(12, weight: .semibold))
                    .tracking(0.8)
                    .foregroundStyle(theme.accentInk)
                Spacer()
                if let ts = post.timestamp {
                    Text(ts.uppercased())
                        .font(FabricFont.sans(12, weight: .semibold))
                        .foregroundStyle(theme.textSecondary)
                }
            }
            Text(post.title)
                .font(FabricFont.serif(isWide ? 46 : 34, weight: .bold))
                .tracking(-0.5)
                .foregroundStyle(theme.text)
                .fixedSize(horizontal: false, vertical: true)

            if let deck = post.deck {
                Text(deck)
                    .font(FabricFont.sans(18, weight: .regular))
                    .foregroundStyle(theme.textSecondary)
                    .fixedSize(horizontal: false, vertical: true)
            }

            Rectangle().fill(theme.borderSubtle).frame(height: hairline).padding(.top, 4)
            Text("\((post.byline ?? "MN Together desk").uppercased())\(post.timestamp.map { " · \($0.uppercased())" } ?? "")")
                .font(FabricFont.sans(12, weight: .semibold))
                .tracking(0.8)
                .foregroundStyle(theme.textSecondary)

            if post.hasMedia {
                photoView(post, isLead: true)
                    .padding(.vertical, 12)
            }

            VStack(alignment: .leading, spacing: 20) {
                ForEach(Array(post.paragraphs.enumerated()), id: \.offset) { _, para in
                    Text(para)
                        .font(FabricFont.serif(19, weight: .regular))
                        .lineSpacing(6)
                        .foregroundStyle(theme.text)
                        .fixedSize(horizontal: false, vertical: true)
                }
            }
            .frame(maxWidth: 680, alignment: .leading)
            .padding(.top, 8)
        }
    }

    private func articleContextRail(_ post: StudyPost, details: [(String, String)], related: [StudyPost]) -> some View {
        VStack(alignment: .leading, spacing: 14) {
            Rectangle().fill(theme.borderSubtle).frame(height: hairline)
            Text("ABOUT THIS ITEM")
                .font(FabricFont.sans(12, weight: .semibold))
                .tracking(0.8)
                .foregroundStyle(theme.textSecondary)
            if !post.factsLine.isEmpty {
                Text(post.factsLine.uppercased())
                    .font(FabricFont.sans(12, weight: .semibold))
                    .foregroundStyle(theme.textSecondary)
            }
            ForEach(details, id: \.0) { label, value in
                VStack(alignment: .leading, spacing: 2) {
                    Text(label.uppercased())
                        .font(FabricFont.sans(10, weight: .semibold))
                        .tracking(0.7)
                        .foregroundStyle(theme.textSecondary)
                    Text(value)
                        .font(FabricFont.sans(14, weight: .regular))
                        .foregroundStyle(theme.text)
                }
            }
            if !related.isEmpty {
                Text("RELATED EXAMPLES")
                    .font(FabricFont.sans(12, weight: .semibold))
                    .tracking(0.8)
                    .foregroundStyle(theme.textSecondary)
                    .padding(.top, 12)
                ForEach(related) { rel in
                    Button { route = .article(rel.id) } label: {
                        Text("• \(rel.title)")
                            .font(FabricFont.sans(14, weight: .semibold))
                            .underline()
                            .foregroundStyle(theme.text)
                            .multilineTextAlignment(.leading)
                    }
                    .buttonStyle(.plain)
                }
            }
        }
    }

    // MARK: - Footer

    private var footerView: some View {
        Group {
            if isWide {
                HStack(alignment: .firstTextBaseline) {
                    Button { route = .edition } label: {
                        Text("MN TOGETHER")
                            .font(FabricFont.condensed(22))
                            .foregroundStyle(theme.text)
                    }
                    .buttonStyle(.plain)
                    Spacer()
                    Text("This layout study uses fictional example content. It does not publish or verify services.")
                        .font(FabricFont.sans(13, weight: .regular))
                        .foregroundStyle(theme.textSecondary)
                    Spacer()
                    Button { route = .resources("all") } label: {
                        Text("Browse sample resources")
                            .font(FabricFont.sans(13, weight: .bold))
                            .underline()
                            .foregroundStyle(theme.text)
                    }
                    .buttonStyle(.plain)
                }
            } else {
                VStack(alignment: .leading, spacing: 10) {
                    Text("MN TOGETHER")
                        .font(FabricFont.condensed(22))
                        .foregroundStyle(theme.text)
                    Text("This layout study uses fictional example content. It does not publish or verify services.")
                        .font(FabricFont.sans(13, weight: .regular))
                        .foregroundStyle(theme.textSecondary)
                    Button { route = .resources("all") } label: {
                        Text("Browse sample resources")
                            .font(FabricFont.sans(13, weight: .bold))
                            .underline()
                            .foregroundStyle(theme.text)
                    }
                    .buttonStyle(.plain)
                }
            }
        }
    }

    private func titleSize(for role: StudyCellRole) -> CGFloat {
        switch role {
        case .lead: return isWide ? 36 : 28
        case .supporting: return 25
        case .brief: return 21
        case .neighborhood, .equal: return isWide ? 26 : 23
        case .ledger: return 21
        case .spine: return isWide ? 36 : 28
        case .second: return 24
        case .item: return 16
        }
    }
}
