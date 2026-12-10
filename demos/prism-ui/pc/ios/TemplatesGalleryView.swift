import SwiftUI

// MARK: - Native SwiftUI 6 Gallery of All 59 Prism UI Template Boards

public struct TemplatesGalleryView: View {
    let theme: ThemeValues
    let pageLabel: String
    let accentLabel: String
    let viewportWidth: CGFloat

    @Environment(\.displayScale) private var displayScale
    @State private var selectedSection: String = "All"
    @State private var selectedBoard: PrismTemplateBoardSpec? = nil

    private var hairline: CGFloat { 1.0 / max(1.0, displayScale) }
    private var panelColor: Color { theme.text.opacity(0.05) }
    private var isWide: Bool { viewportWidth >= 720 }

    private var filteredBoards: [PrismTemplateBoardSpec] {
        if selectedSection == "All" { return PrismTemplateCatalog.allBoards }
        return PrismTemplateCatalog.allBoards.filter { $0.section == selectedSection }
    }

    public init(theme: ThemeValues, pageLabel: String, accentLabel: String, viewportWidth: CGFloat) {
        self.theme = theme
        self.pageLabel = pageLabel
        self.accentLabel = accentLabel
        self.viewportWidth = viewportWidth
    }

    public var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 20) {
                // Header
                VStack(alignment: .leading, spacing: 6) {
                    Text("PRISM UI · ALL 59 TEMPLATE BOARDS (NATIVE SWIFTUI 6)")
                        .font(FabricFont.sans(11, weight: .semibold))
                        .tracking(0.8)
                        .foregroundStyle(theme.accentInk)
                    Text("Templates")
                        .font(FabricFont.condensed(isWide ? 64 : 48))
                        .tracking(-1.4)
                        .foregroundStyle(theme.text)
                    Text("All 59 boards from fourthplaces/prism-ui compiled with shared OKLCH tokens and Monokrom Fabric fonts. Tap any board to inspect it full-screen.")
                        .font(FabricFont.sans(15, weight: .regular))
                        .foregroundStyle(theme.textSecondary)
                }

                // Category Filter Bar (All + 8 groups with counts)
                ScrollView(.horizontal, showsIndicators: false) {
                    HStack(spacing: 8) {
                        categoryChip(title: "All", count: PrismTemplateCatalog.allBoards.count)
                        ForEach(PrismTemplateCatalog.sections, id: \.self) { sec in
                            let c = PrismTemplateCatalog.allBoards.filter { $0.section == sec }.count
                            categoryChip(title: sec, count: c)
                        }
                    }
                }

                Rectangle().fill(theme.borderSubtle).frame(height: hairline)

                // Responsive Artboard Wall Grid
                let cols = isWide
                    ? [GridItem(.flexible(), spacing: 18), GridItem(.flexible(), spacing: 18), GridItem(.flexible(), spacing: 18)]
                    : [GridItem(.flexible(), spacing: 14)]

                LazyVGrid(columns: cols, spacing: 18) {
                    ForEach(filteredBoards) { board in
                        Button {
                            selectedBoard = board
                        } label: {
                            boardPreviewCard(board)
                        }
                        .buttonStyle(.plain)
                    }
                }
            }
            .frame(maxWidth: 1240, alignment: .leading)
            .padding(.horizontal, isWide ? 28 : 16)
            .padding(.vertical, 18)
            .frame(maxWidth: .infinity)
        }
        .background(theme.ground.ignoresSafeArea())
        .navigationDestination(item: $selectedBoard) { board in
            if board.id == "broadsheet" {
                BroadsheetStudyView(theme: theme, pageLabel: pageLabel, accentLabel: accentLabel, viewportWidth: viewportWidth)
                    .navigationTitle("Broadsheet")
            } else {
                TemplateBoardDetailView(board: board, theme: theme, viewportWidth: viewportWidth)
                    .navigationTitle(board.name)
            }
        }
    }

    private func categoryChip(title: String, count: Int) -> some View {
        let active = selectedSection == title
        return Button {
            withAnimation(.spring(duration: 0.24, bounce: 0.12)) {
                selectedSection = title
            }
        } label: {
            Text("\(title) (\(count))")
                .font(FabricFont.sans(13, weight: active ? .semibold : .medium))
                .foregroundStyle(active ? theme.accentInk : theme.textSecondary)
                .padding(.horizontal, 12)
                .padding(.vertical, 6)
                .background(active ? theme.accentTint : panelColor)
                .clipShape(Capsule())
                .overlay(Capsule().stroke(active ? theme.accent : theme.borderSubtle, lineWidth: hairline))
        }
        .buttonStyle(.plain)
    }

    private func boardPreviewCard(_ b: PrismTemplateBoardSpec) -> some View {
        VStack(alignment: .leading, spacing: 10) {
            HStack {
                Text(b.section.uppercased())
                    .font(FabricFont.sans(10, weight: .bold))
                    .tracking(0.8)
                    .foregroundStyle(theme.accentInk)
                Spacer()
                Text(b.m1)
                    .font(FabricFont.condensed(18, black: true))
                    .foregroundStyle(theme.accentInk)
            }

            Text(b.name)
                .font(FabricFont.serif(20, weight: .bold))
                .foregroundStyle(theme.text)
                .lineLimit(1)

            Text(b.blurb)
                .font(FabricFont.sans(12, weight: .regular))
                .foregroundStyle(theme.textSecondary)
                .lineLimit(2)
                .fixedSize(horizontal: false, vertical: true)

            Rectangle().fill(theme.borderSubtle).frame(height: hairline)

            // Mini archetype preview block
            VStack(alignment: .leading, spacing: 6) {
                Text(b.k1)
                    .font(FabricFont.sans(9, weight: .bold))
                    .tracking(0.7)
                    .foregroundStyle(theme.accentInk)
                Text(b.h1)
                    .font(FabricFont.serif(14, weight: .bold))
                    .foregroundStyle(theme.text)
                    .lineLimit(2)
                    .fixedSize(horizontal: false, vertical: true)
                Text(b.h2)
                    .font(FabricFont.sans(11, weight: .regular))
                    .foregroundStyle(theme.textSecondary)
                    .lineLimit(1)
            }
            .padding(12)
            .frame(maxWidth: .infinity, alignment: .leading)
            .background(panelColor)
            .clipShape(RoundedRectangle(cornerRadius: 8, style: .continuous))
        }
        .padding(16)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(theme.ground)
        .clipShape(RoundedRectangle(cornerRadius: 12, style: .continuous))
        .overlay(RoundedRectangle(cornerRadius: 12, style: .continuous).stroke(theme.borderSubtle, lineWidth: hairline))
    }
}

// MARK: - Full-Screen Native Renderer for Each of the 10 Prism Archetypes

public struct TemplateBoardDetailView: View {
    let board: PrismTemplateBoardSpec
    let theme: ThemeValues
    let viewportWidth: CGFloat

    @Environment(\.displayScale) private var displayScale
    @State private var flashcardRevealed: Bool = false

    private var hairline: CGFloat { 1.0 / max(1.0, displayScale) }
    private var panelColor: Color { theme.text.opacity(0.05) }
    private var isWide: Bool { viewportWidth >= 720 }

    public var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 20) {
                // Masthead
                HStack(alignment: .firstTextBaseline) {
                    VStack(alignment: .leading, spacing: 4) {
                        Text("\(board.section.uppercased()) · \(board.slug.uppercased())")
                            .font(FabricFont.sans(11, weight: .semibold))
                            .tracking(0.8)
                            .foregroundStyle(theme.accentInk)
                        Text(board.name.uppercased())
                            .font(FabricFont.condensed(isWide ? 54 : 38))
                            .tracking(-1.0)
                            .foregroundStyle(theme.text)
                    }
                    Spacer()
                    Text(board.m1)
                        .font(FabricFont.condensed(36, black: true))
                        .foregroundStyle(theme.accentInk)
                }
                Text(board.blurb)
                    .font(FabricFont.sans(15, weight: .regular))
                    .foregroundStyle(theme.textSecondary)
                Rectangle().fill(theme.borderSubtle).frame(height: hairline)

                // Archetype-specific layout
                switch board.archetype {
                case .numbers:
                    numbersBody
                case .study:
                    studyBody
                case .audio:
                    audioBody
                case .comparison:
                    comparisonBody
                default:
                    editorialBody
                }
            }
            .frame(maxWidth: 960, alignment: .leading)
            .padding(isWide ? 28 : 18)
            .frame(maxWidth: .infinity)
        }
        .background(theme.ground.ignoresSafeArea())
    }

    private var editorialBody: some View {
        VStack(alignment: .leading, spacing: 18) {
            VStack(alignment: .leading, spacing: 10) {
                Text(board.k1)
                    .font(FabricFont.sans(12, weight: .bold))
                    .tracking(0.8)
                    .foregroundStyle(theme.accentInk)
                Text(board.h1)
                    .font(FabricFont.serif(isWide ? 34 : 26, weight: .bold))
                    .foregroundStyle(theme.text)
                    .fixedSize(horizontal: false, vertical: true)
                Text(board.d1)
                    .font(FabricFont.sans(16, weight: .regular))
                    .foregroundStyle(theme.textSecondary)
                    .fixedSize(horizontal: false, vertical: true)
            }
            .padding(20)
            .frame(maxWidth: .infinity, alignment: .leading)
            .background(panelColor)
            .clipShape(RoundedRectangle(cornerRadius: 12, style: .continuous))

            HStack(alignment: .top, spacing: 16) {
                secondaryCard(kicker: board.k2, title: board.h2, body: board.d2)
                secondaryCard(kicker: board.k3, title: board.h3, body: board.h4)
            }
        }
    }

    private var numbersBody: some View {
        VStack(alignment: .leading, spacing: 18) {
            LazyVGrid(columns: [GridItem(.flexible()), GridItem(.flexible()), GridItem(.flexible()), GridItem(.flexible())], spacing: 12) {
                kpiTile(label: board.k1, value: board.m1, accent: true)
                kpiTile(label: board.k2, value: board.m2, accent: false)
                kpiTile(label: board.k3, value: board.m3, accent: false)
                kpiTile(label: "TOTAL", value: board.m4, accent: false)
            }
            VStack(alignment: .leading, spacing: 12) {
                tableRow(title: board.h1, val: board.m1)
                Rectangle().fill(theme.borderSubtle).frame(height: hairline)
                tableRow(title: board.h2, val: board.m2)
                Rectangle().fill(theme.borderSubtle).frame(height: hairline)
                tableRow(title: board.h3, val: board.m3)
            }
            .padding(18)
            .background(panelColor)
            .clipShape(RoundedRectangle(cornerRadius: 12, style: .continuous))
        }
    }

    private var studyBody: some View {
        VStack(alignment: .leading, spacing: 16) {
            VStack(alignment: .leading, spacing: 12) {
                Text(board.k1)
                    .font(FabricFont.sans(12, weight: .bold))
                    .foregroundStyle(theme.accentInk)
                Text(board.h1)
                    .font(FabricFont.serif(26, weight: .bold))
                    .foregroundStyle(theme.text)
                if flashcardRevealed {
                    Text(board.d1)
                        .font(FabricFont.sans(15, weight: .regular))
                        .foregroundStyle(theme.text)
                        .padding(.top, 4)
                }
                Button(flashcardRevealed ? "Hide answer" : "Reveal answer") {
                    withAnimation(.spring(duration: 0.25)) { flashcardRevealed.toggle() }
                }
                .buttonStyle(.borderedProminent)
                .tint(theme.accentSolid)
            }
            .padding(22)
            .frame(maxWidth: .infinity, alignment: .leading)
            .background(panelColor)
            .clipShape(RoundedRectangle(cornerRadius: 14, style: .continuous))

            HStack(alignment: .top, spacing: 16) {
                secondaryCard(kicker: board.k2, title: board.h2, body: board.d2)
                secondaryCard(kicker: "UP NEXT", title: board.h3, body: board.h4)
            }
        }
    }

    private var audioBody: some View {
        VStack(alignment: .leading, spacing: 16) {
            HStack(spacing: 16) {
                RoundedRectangle(cornerRadius: 12, style: .continuous)
                    .fill(theme.accentSolid)
                    .frame(width: 88, height: 88)
                    .overlay(Image(systemName: "play.fill").font(.title).foregroundStyle(theme.onAccentSolid))
                VStack(alignment: .leading, spacing: 6) {
                    Text(board.k1).font(FabricFont.sans(11, weight: .bold)).foregroundStyle(theme.accentInk)
                    Text(board.h1).font(FabricFont.serif(22, weight: .bold)).foregroundStyle(theme.text)
                    Text(board.d1).font(FabricFont.sans(13, weight: .regular)).foregroundStyle(theme.textSecondary)
                }
                Spacer()
                Text(board.m1).font(FabricFont.condensed(26)).foregroundStyle(theme.accentInk)
            }
            .padding(18)
            .background(panelColor)
            .clipShape(RoundedRectangle(cornerRadius: 14, style: .continuous))

            tableRow(title: board.h2, val: board.m2)
            Rectangle().fill(theme.borderSubtle).frame(height: hairline)
            tableRow(title: board.h3, val: board.m3)
        }
    }

    private var comparisonBody: some View {
        HStack(alignment: .top, spacing: 16) {
            secondaryCard(kicker: board.k1, title: board.h1, body: board.d1)
            secondaryCard(kicker: board.k2, title: board.h2, body: board.d2)
        }
    }

    private func secondaryCard(kicker: String, title: String, body: String) -> some View {
        VStack(alignment: .leading, spacing: 8) {
            Text(kicker).font(FabricFont.sans(11, weight: .bold)).tracking(0.7).foregroundStyle(theme.accentInk)
            Text(title).font(FabricFont.serif(19, weight: .bold)).foregroundStyle(theme.text).fixedSize(horizontal: false, vertical: true)
            Text(body).font(FabricFont.sans(14, weight: .regular)).foregroundStyle(theme.textSecondary).fixedSize(horizontal: false, vertical: true)
        }
        .padding(16)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(panelColor)
        .clipShape(RoundedRectangle(cornerRadius: 10, style: .continuous))
    }

    private func kpiTile(label: String, value: String, accent: Bool) -> some View {
        VStack(alignment: .leading, spacing: 6) {
            Text(label).font(FabricFont.sans(10, weight: .bold)).foregroundStyle(theme.accentInk)
            Text(value).font(FabricFont.condensed(34, black: true)).foregroundStyle(accent ? theme.accentInk : theme.text)
        }
        .padding(14)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(panelColor)
        .clipShape(RoundedRectangle(cornerRadius: 10, style: .continuous))
    }

    private func tableRow(title: String, val: String) -> some View {
        HStack {
            Text(title).font(FabricFont.sans(15, weight: .semibold)).foregroundStyle(theme.text)
            Spacer()
            Text(val).font(FabricFont.sans(14, weight: .bold)).monospacedDigit().foregroundStyle(theme.accentInk)
        }
    }
}
