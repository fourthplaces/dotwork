import SwiftUI

/// Pure SwiftUI Exploration tab: engine offers from `describe` (reduced through the shared Rust
/// `ExplorationUiState` machine), steering, run start, slot status, and the candidate grid.
///
/// No I/O: every action is a closure handled by `NativeProjectService`. Engine ids are only ever
/// read from server offers — never hardcoded.
struct NativeExplorationPanel: View {
    let handle: DotworkServerSessionHandle?
    let exploration: ExplorationUiState
    let status: NativeLoadState<String>
    let lastStartAck: ExplorationStartAck?
    let pollStatus: NativeLoadState<String>
    let onAppearResume: @MainActor (DotworkServerSessionHandle) -> Void
    let onDisappearStop: @MainActor () -> Void
    let onDescribe: @MainActor (DotworkServerSessionHandle) -> Void
    let onSelectTarget: @MainActor (DotworkServerSessionHandle, String) -> Void
    let onCount: @MainActor (DotworkServerSessionHandle, Int) -> Void
    let onStart: @MainActor (DotworkServerSessionHandle, String) -> Void
    let onFocus: @MainActor (DotworkServerSessionHandle, String?) -> Void
    let onPromote: @MainActor (DotworkServerSessionHandle) -> Void

    @State private var instruction: String = ""

    private var selectedOffer: ExplorationEngineOffer? {
        exploration.offers.first { $0.targetId == exploration.selectedTargetId }
    }

    /// Candidate tracks in stable slot order, falling back to id order for tracks without a slot.
    nonisolated static func orderedTracks(_ state: ExplorationUiState) -> [ExplorationCandidateTrack] {
        let slotOrder: [String: Int] = Dictionary(
            state.slots.compactMap { s in s.candidateId.map { ($0, s.slot) } },
            uniquingKeysWith: min
        )
        return state.candidates.values.sorted { a, b in
            let sa = slotOrder[a.candidateId] ?? Int.max
            let sb = slotOrder[b.candidateId] ?? Int.max
            return sa == sb ? a.candidateId < b.candidateId : sa < sb
        }
    }

    var body: some View {
        if let handle {
            VStack(alignment: .leading, spacing: 16) {
                enginesSection(handle)
                if let offer = selectedOffer {
                    steeringSection(handle, offer)
                }
                slotsSection
                candidatesSection(handle)
            }
            .task(id: handle.sessionId) {
                if exploration.offers.isEmpty, status == .idle { onDescribe(handle) }
                onAppearResume(handle)
            }
            .onDisappear { onDisappearStop() }
        } else {
            KitBanner(tone: .warn, icon: { EmptyView() }, action: { EmptyView() }) {
                Text("Exploration needs a live Dotwork server session.")
            }
        }
    }

    // MARK: Engines

    private func enginesSection(_ handle: DotworkServerSessionHandle) -> some View {
        KitSection(
            title: { KitText(role: .small, tone: .secondary, weight: .semibold) { Text("Engines") } },
            actions: { chip("Refresh") { onDescribe(handle) } }
        ) {
            NativeLoadStateView(state: status) { msg in
                KitText(role: .caption, tone: .muted) { Text(msg) }
            }
            ForEach(exploration.offers) { offer in
                let active = offer.targetId == exploration.selectedTargetId
                let available = offer.availability.lowercased() != "unavailable"
                Button { onSelectTarget(handle, offer.targetId) } label: {
                    VStack(alignment: .leading, spacing: 2) {
                        HStack {
                            KitText(role: .body, tone: active ? .accent : .primary, weight: active ? .semibold : .regular) {
                                Text(offer.label)
                            }
                            Spacer(minLength: 8)
                            KitText(role: .micro, tone: available ? .faint : .warn) { Text(offer.availability) }
                        }
                        if let d = offer.description, !d.isEmpty {
                            KitText(role: .caption, tone: .muted) { Text(d).lineLimit(2) }
                        }
                        if let lim = offer.limitations, !lim.isEmpty {
                            KitText(role: .micro, tone: .faint) { Text(lim.joined(separator: " · ")).lineLimit(2) }
                        }
                    }
                    .padding(.vertical, 4)
                    .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                .disabled(!available)
                .accessibilityAddTraits(active ? .isSelected : [])
            }
        }
    }

    // MARK: Steering & start

    private func steeringSection(_ handle: DotworkServerSessionHandle, _ offer: ExplorationEngineOffer) -> some View {
        KitSection(
            title: { KitText(role: .small, tone: .secondary, weight: .semibold) { Text("Explore") } },
            actions: { EmptyView() }
        ) {
            if offer.acceptedInputs.contains("text") || offer.acceptedInputs.isEmpty {
                TextField("Describe a direction…", text: $instruction)
                    .textFieldStyle(.roundedBorder)
            }
            Stepper(
                value: Binding(
                    get: { exploration.count },
                    set: { onCount(handle, min(max($0, offer.count.min), offer.count.max)) }
                ),
                in: offer.count.min...max(offer.count.min, offer.count.max)
            ) {
                KitText(role: .caption, tone: .secondary) { Text("Candidates: \(exploration.count)") }
            }
            HStack {
                Spacer(minLength: 0)
                Button { onStart(handle, instruction) } label: {
                    KitButton(tone: .accent, size: .sm, icon: { EmptyView() }) {
                        Text(exploration.activeRunId == nil ? "Explore" : "Explore again")
                    }
                    .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                .disabled(status == .loading)
                .accessibilityLabel("Start exploration")
            }
        }
    }

    // MARK: Slots

    @ViewBuilder
    private var slotsSection: some View {
        if !exploration.slots.isEmpty {
            KitSection(
                title: { KitText(role: .small, tone: .secondary, weight: .semibold) { Text("Run") } },
                actions: {
                    if let ack = lastStartAck {
                        KitText(role: .micro, tone: .faint) { Text("gen \(ack.generation)") }
                    }
                }
            ) {
                ForEach(exploration.slots, id: \.slot) { s in
                    HStack(spacing: 8) {
                        KitText(role: .mono, tone: .muted) { Text("#\(s.slot)") }
                        KitText(role: .caption, tone: s.errorCode == nil ? .secondary : .warn) {
                            Text(s.errorMessage ?? s.status)
                        }
                        Spacer(minLength: 0)
                        if let p = exploration.slotProgress[String(s.slot)], let f = p.fraction {
                            ProgressView(value: min(max(f, 0), 1)).frame(width: 80)
                        }
                    }
                }
            }
        }
    }

    // MARK: Candidates

    private func candidatesSection(_ handle: DotworkServerSessionHandle) -> some View {
        let tracks = Self.orderedTracks(exploration)
        return KitSection(
            title: { KitText(role: .small, tone: .secondary, weight: .semibold) { Text("Candidates") } },
            actions: {
                if exploration.focusedCandidate != nil {
                    chip("Promote", tone: .solid) { onPromote(handle) }
                }
            }
        ) {
            switch pollStatus {
            case .loading:
                HStack(spacing: 6) {
                    ProgressView().controlSize(.small)
                    KitText(role: .caption, tone: .muted) { Text("Checking for candidates…") }
                }
            default:
                NativeLoadStateView(state: pollStatus) { msg in
                    KitText(role: .caption, tone: .muted) { Text(msg) }
                }
            }
            if tracks.isEmpty {
                KitText(role: .caption, tone: .muted) {
                    Text(exploration.activeRunId == nil ? "Start an exploration to see candidates." : "Waiting for candidates…")
                }
            } else {
                LazyVGrid(columns: [GridItem(.adaptive(minimum: 120), spacing: 8)], spacing: 8) {
                    ForEach(tracks, id: \.candidateId) { track in
                        NativeCandidateTile(
                            track: track,
                            focused: track.candidateId == exploration.focusedCandidateId,
                            favorite: exploration.favorites.contains(track.candidateId)
                        ) {
                            let isFocused = track.candidateId == exploration.focusedCandidateId
                            onFocus(handle, isFocused ? nil : track.candidateId)
                        }
                    }
                }
            }
            if let receipt = exploration.lastPromotion {
                KitText(role: .caption, tone: .live) {
                    Text("Promoted \(receipt.candidateId) r\(receipt.candidateRevision) → rev \(receipt.committedRev)")
                }
            }
        }
    }

    private func chip(_ title: String, tone: KitButtonTone = .subtle, action: @escaping () -> Void) -> some View {
        Button(action: action) {
            KitButton(tone: tone, size: .xs, icon: { EmptyView() }) { Text(title) }
                .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .accessibilityLabel(title)
    }
}

struct NativeCandidateTile: View {
    let track: ExplorationCandidateTrack
    let focused: Bool
    let favorite: Bool
    let onTap: () -> Void

    var body: some View {
        let cand = track.displayedCandidate
        Button(action: onTap) {
            VStack(alignment: .leading, spacing: 4) {
                HStack(spacing: 4) {
                    KitText(role: .body, tone: focused ? .accent : .primary, weight: .semibold) {
                        Text(cand?.label ?? track.candidateId).lineLimit(1)
                    }
                    if favorite { KitText(role: .micro, tone: .accent) { Text("★") } }
                }
                KitText(role: .caption, tone: .muted) {
                    Text("r\(track.displayedRevision) · \(cand?.readiness ?? "pending")")
                }
                if track.hasPendingUpgrade {
                    KitText(role: .micro, tone: .live) { Text("r\(track.latestRevision) ready") }
                }
                if let cand, !cand.artifacts.isEmpty {
                    KitText(role: .micro, tone: .faint) {
                        Text(cand.artifacts.map(\.format).joined(separator: ", ")).lineLimit(1)
                    }
                }
            }
            .frame(maxWidth: .infinity, minHeight: 72, alignment: .topLeading)
            .padding(8)
            .overlay(
                RoundedRectangle(cornerRadius: 8, style: .continuous)
                    .strokeBorder(focused ? Color.accentColor : Color.secondary.opacity(0.25), lineWidth: focused ? 2 : 1)
            )
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .accessibilityLabel("\(cand?.label ?? track.candidateId), revision \(track.displayedRevision)")
        .accessibilityAddTraits(focused ? .isSelected : [])
    }
}
