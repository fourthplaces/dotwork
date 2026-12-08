import SwiftUI
import Foundation

// Companion interactive SwiftUI controller for `examples/paperclip/swiftui-pulse/app.pc`.
// Composes the Paperclip-generated `PulseMetricCard` and `PulseWorkoutRow` views with
// live `@State`, `.spring()` animations, interactive `TextField` search, `Toggle`s, `Slider`,
// scrollable feed, and a live ticking workout session.

private enum PulseTab: String, CaseIterable {
    case today = "Today"
    case workouts = "Workouts"
    case focus = "Focus"

    var icon: String {
        switch self {
        case .today: return "heart.text.square.fill"
        case .workouts: return "figure.run.circle.fill"
        case .focus: return "slider.horizontal.3"
        }
    }
}

private enum WorkoutCategory: String, CaseIterable {
    case all = "All"
    case run = "Run"
    case ride = "Ride"
    case recovery = "Recovery"
}

private struct PulseWorkoutItem: Identifiable, Equatable {
    let id: String
    let icon: String
    let accent: Color
    let category: WorkoutCategory
    let title: String
    let subtitle: String
    let calories: String
    let kcalValue: Int
    let avgBpm: Int
    let pace: String
}

private final class PulseStore: ObservableObject {
    @Published var tab: PulseTab = .today {
        didSet {
            DotworkStreamHost.saveState(["tab": tab.rawValue])
        }
    }
    @Published var activeKcal: Int = 640

    init() {
        if let saved = DotworkStreamHost.savedState["tab"], let t = PulseTab(rawValue: saved) {
            self.tab = t
        }
        DotworkStreamHost.onRestoreState = { [weak self] st in
            if let saved = st["tab"], let t = PulseTab(rawValue: saved) {
                self?.tab = t
            }
        }
    }
    @Published var moveGoalKcal: Double = 820
    @Published var focusMinutes: Int = 74
    @Published var focusGoalMinutes: Int = 90

    // Live ticking workout session
    @Published var sessionRunning: Bool = false
    @Published var sessionSeconds: Int = 0
    @Published var sessionBpm: Int = 138
    @Published var sessionPulseBeat: Bool = false
    @Published var expandedWorkoutId: String? = nil

    // Workouts tab
    @Published var searchQuery: String = ""
    @Published var filterCategory: WorkoutCategory = .all
    @Published var workouts: [PulseWorkoutItem] = [
        PulseWorkoutItem(id: "w1", icon: "figure.run", accent: Color(red: 0.32, green: 1.0, blue: 0.85), category: .run, title: "Tempo Run · 6.2 km", subtitle: "Today · 31 min · Avg 154 bpm", calories: "412 kcal", kcalValue: 412, avgBpm: 154, pace: "4:58 /km"),
        PulseWorkoutItem(id: "w2", icon: "bicycle", accent: Color(red: 0.65, green: 0.55, blue: 0.98), category: .ride, title: "Coastal Ride · 18.4 km", subtitle: "Yesterday · 44 min · Avg 142 bpm", calories: "530 kcal", kcalValue: 530, avgBpm: 142, pace: "25.1 km/h"),
        PulseWorkoutItem(id: "w3", icon: "figure.mind.and.body", accent: Color(red: 0.98, green: 0.75, blue: 0.14), category: .recovery, title: "Evening Mobility & Breath", subtitle: "Mon · 18 min · Recovery Zone", calories: "84 kcal", kcalValue: 84, avgBpm: 92, pace: "Zone 1"),
        PulseWorkoutItem(id: "w4", icon: "figure.run", accent: Color(red: 0.32, green: 1.0, blue: 0.85), category: .run, title: "Track Intervals · 8×400m", subtitle: "Sun · 29 min · Avg 168 bpm", calories: "388 kcal", kcalValue: 388, avgBpm: 168, pace: "4:12 /km"),
        PulseWorkoutItem(id: "w5", icon: "bicycle", accent: Color(red: 0.65, green: 0.55, blue: 0.98), category: .ride, title: "Hill Climb · Marin Headlands", subtitle: "Sat · 52 min · Avg 159 bpm", calories: "618 kcal", kcalValue: 618, avgBpm: 159, pace: "21.4 km/h"),
        PulseWorkoutItem(id: "w6", icon: "figure.cooldown", accent: Color(red: 0.98, green: 0.75, blue: 0.14), category: .recovery, title: "Morning Cold Plunge & Stretch", subtitle: "Fri · 15 min · HRV Boost", calories: "52 kcal", kcalValue: 52, avgBpm: 84, pace: "Zone 1"),
        PulseWorkoutItem(id: "w7", icon: "figure.run", accent: Color(red: 0.32, green: 1.0, blue: 0.85), category: .run, title: "Easy Recovery Jog · 4.5 km", subtitle: "Thu · 26 min · Avg 136 bpm", calories: "294 kcal", kcalValue: 294, avgBpm: 136, pace: "5:45 /km"),
    ]

    // Settings tab
    @Published var coachingNudges: Bool = true
    @Published var hrZoneAlerts: Bool = true
    @Published var autoPauseRuns: Bool = true
    @Published var hapticPaceCues: Bool = false
    @Published var watchPingCount: Int = 0

    private var timer: Timer?

    var filteredWorkouts: [PulseWorkoutItem] {
        let q = searchQuery.trimmingCharacters(in: .whitespacesAndNewlines).lowercased()
        return workouts.filter { item in
            let catOk = filterCategory == .all || item.category == filterCategory
            let qOk = q.isEmpty || item.title.lowercased().contains(q) || item.subtitle.lowercased().contains(q)
            return catOk && qOk
        }
    }

    var formattedElapsed: String {
        let mins = sessionSeconds / 60
        let secs = sessionSeconds % 60
        return String(format: "%02d:%02d", mins, secs)
    }

    func toggleSession() {
        withAnimation(.spring(response: 0.35, dampingFraction: 0.74)) {
            sessionRunning.toggle()
        }
        if sessionRunning {
            startTimer()
        } else {
            stopTimer()
        }
        DotworkStreamHost.markDirty()
    }

    func finishAndLogSession() {
        let loggedMins = max(1, (sessionSeconds + 30) / 60)
        let loggedKcal = max(45, sessionSeconds * 4 + 45)
        stopTimer()
        withAnimation(.spring(response: 0.36, dampingFraction: 0.75)) {
            sessionRunning = false
            activeKcal += loggedKcal
            let nextIdx = workouts.count + 1
            workouts.insert(
                PulseWorkoutItem(
                    id: "live-\(nextIdx)",
                    icon: "figure.run",
                    accent: Color(red: 0.32, green: 1.0, blue: 0.85),
                    category: .run,
                    title: "Live Pulse Run #\(nextIdx)",
                    subtitle: "Just now · \(loggedMins) min · Avg \(sessionBpm) bpm",
                    calories: "\(loggedKcal) kcal",
                    kcalValue: loggedKcal,
                    avgBpm: sessionBpm,
                    pace: "4:45 /km"
                ),
                at: 0
            )
            sessionSeconds = 0
        }
        DotworkStreamHost.markDirty()
    }

    func quickLogWorkout() {
        let nextIdx = workouts.count + 1
        withAnimation(.spring(response: 0.34, dampingFraction: 0.72)) {
            activeKcal += 210
            workouts.insert(
                PulseWorkoutItem(
                    id: "quick-\(nextIdx)",
                    icon: "bolt.heart.fill",
                    accent: Color(red: 0.98, green: 0.44, blue: 0.52),
                    category: .run,
                    title: "Sprint Burst · 2.4 km",
                    subtitle: "Just now · 12 min · Avg 162 bpm",
                    calories: "210 kcal",
                    kcalValue: 210,
                    avgBpm: 162,
                    pace: "4:20 /km"
                ),
                at: 0
            )
        }
        DotworkStreamHost.markDirty()
    }

    private func startTimer() {
        stopTimer()
        timer = Timer.scheduledTimer(withTimeInterval: 0.5, repeats: true) { [weak self] _ in
            guard let self else { return }
            withAnimation(.easeInOut(duration: 0.35)) {
                self.sessionPulseBeat.toggle()
                if self.sessionPulseBeat {
                    self.sessionSeconds += 1
                    self.sessionBpm = 136 + ((self.sessionSeconds * 3) % 24)
                    if self.sessionSeconds % 2 == 0 {
                        self.activeKcal += 2
                    }
                }
            }
            DotworkStreamHost.markDirty()
        }
        if let t = timer {
            RunLoop.main.add(t, forMode: .common)
        }
    }

    private func stopTimer() {
        timer?.invalidate()
        timer = nil
    }

    deinit {
        stopTimer()
    }
}

public struct DotworkPreviewRoot: View {
    @StateObject private var store = PulseStore()
    @Environment(\.colorScheme) private var colorScheme

    public init() {}

    private var isDark: Bool { colorScheme != .light }
    private var bgCanvas: Color { isDark ? Color(red: 0.043, green: 0.055, blue: 0.078) : Color(red: 0.95, green: 0.96, blue: 0.98) }
    private var bgCard: Color { isDark ? Color(red: 0.078, green: 0.098, blue: 0.137) : Color.white }
    private var bgCardAlt: Color { isDark ? Color(red: 0.105, green: 0.133, blue: 0.188) : Color(red: 0.92, green: 0.94, blue: 0.98) }
    private var fgPrimary: Color { isDark ? .white : Color(red: 0.07, green: 0.09, blue: 0.15) }
    private var fgSecondary: Color { isDark ? Color(white: 0.64) : Color(white: 0.42) }
    private var borderSubtle: Color { isDark ? Color.white.opacity(0.09) : Color.black.opacity(0.08) }
    private var mint: Color { Color(red: 0.32, green: 1.0, blue: 0.85) }
    private var violet: Color { Color(red: 0.65, green: 0.55, blue: 0.98) }
    private var coral: Color { Color(red: 0.98, green: 0.44, blue: 0.52) }

    public var body: some View {
        VStack(spacing: 0) {
            statusBar

            Group {
                switch store.tab {
                case .today:
                    todayView
                case .workouts:
                    workoutsView
                case .focus:
                    focusView
                }
            }
            .frame(maxWidth: .infinity, maxHeight: .infinity)

            interactiveTabBar
        }
        .background(bgCanvas)
    }

    private var statusBar: some View {
        HStack {
            Text("9:41")
                .font(.system(size: 13, weight: .semibold))
                .foregroundColor(fgPrimary)
            Spacer()
            Capsule()
                .fill(Color.black)
                .frame(width: 96, height: 24)
                .overlay(
                    HStack(spacing: 6) {
                        Circle()
                            .fill(store.sessionRunning ? mint : Color(white: 0.25))
                            .frame(width: 7, height: 7)
                        if store.sessionRunning {
                            Text(store.formattedElapsed)
                                .font(.system(size: 10, weight: .bold, design: .monospaced))
                                .foregroundColor(mint)
                        }
                    }
                )
            Spacer()
            HStack(spacing: 5) {
                Image(systemName: "wifi")
                Image(systemName: "battery.100")
            }
            .font(.system(size: 11, weight: .semibold))
            .foregroundColor(fgPrimary)
        }
        .padding(.horizontal, 20)
        .padding(.top, 10)
        .padding(.bottom, 6)
    }

    // MARK: - Today Tab
    private var todayView: some View {
        ScrollView(.vertical, showsIndicators: false) {
            VStack(alignment: .leading, spacing: 14) {
                // Header
                HStack {
                    VStack(alignment: .leading, spacing: 3) {
                        Text("PULSE iOS · LIVE")
                            .font(.system(size: 11, weight: .bold))
                            .foregroundColor(mint)
                        Text("Good Morning, Craig")
                            .font(.system(size: 23, weight: .bold))
                            .foregroundColor(fgPrimary)
                    }
                    Spacer()
                    ZStack {
                        Circle()
                            .fill(bgCardAlt)
                            .frame(width: 40, height: 40)
                            .overlay(Circle().stroke(mint.opacity(0.6), lineWidth: 1))
                        Image(systemName: "waveform.path.ecg")
                            .font(.system(size: 17, weight: .bold))
                            .foregroundColor(mint)
                            .scaleEffect(store.sessionRunning && store.sessionPulseBeat ? 1.18 : 1.0)
                    }
                }

                // Live Interactive Workout Session Card
                VStack(alignment: .leading, spacing: 12) {
                    HStack {
                        VStack(alignment: .leading, spacing: 3) {
                            Text(store.sessionRunning ? "ACTIVE WORKOUT · LIVE" : "READY FOR TEMPO SESSION")
                                .font(.system(size: 10, weight: .bold))
                                .foregroundColor(store.sessionRunning ? coral : mint)
                            Text(store.sessionRunning ? store.formattedElapsed : "94% Readiness")
                                .font(.system(size: 26, weight: .bold, design: .rounded))
                                .foregroundColor(fgPrimary)
                        }
                        Spacer()
                        HStack(spacing: 6) {
                            Image(systemName: "heart.fill")
                                .foregroundColor(coral)
                                .scaleEffect(store.sessionRunning && store.sessionPulseBeat ? 1.25 : 1.0)
                            Text("\(store.sessionRunning ? store.sessionBpm : 62) bpm")
                                .font(.system(size: 14, weight: .bold, design: .monospaced))
                                .foregroundColor(fgPrimary)
                        }
                        .padding(.horizontal, 10)
                        .padding(.vertical, 6)
                        .background(bgCanvas.opacity(0.55))
                        .clipShape(Capsule())
                    }

                    HStack(spacing: 10) {
                        Button(action: { store.toggleSession() }) {
                            HStack(spacing: 6) {
                                Image(systemName: store.sessionRunning ? "pause.fill" : "play.fill")
                                Text(store.sessionRunning ? "Pause" : "Start Run")
                            }
                            .font(.system(size: 13, weight: .bold))
                            .foregroundColor(.black)
                            .frame(maxWidth: .infinity)
                            .padding(.vertical, 10)
                            .background(store.sessionRunning ? Color(red: 0.98, green: 0.75, blue: 0.14) : mint)
                            .clipShape(Capsule())
                        }
                        .buttonStyle(.plain)

                        if store.sessionRunning || store.sessionSeconds > 0 {
                            Button(action: { store.finishAndLogSession() }) {
                                Text("Finish & Log")
                                    .font(.system(size: 13, weight: .bold))
                                    .foregroundColor(.white)
                                    .padding(.horizontal, 14)
                                    .padding(.vertical, 10)
                                    .background(coral)
                                    .clipShape(Capsule())
                            }
                            .buttonStyle(.plain)
                        }
                    }
                }
                .padding(16)
                .background(bgCardAlt)
                .clipShape(RoundedRectangle(cornerRadius: 20))
                .overlay(
                    RoundedRectangle(cornerRadius: 20)
                        .stroke(store.sessionRunning ? coral.opacity(0.7) : mint.opacity(0.45), lineWidth: 1)
                )

                // Paperclip-generated Metric Cards side-by-side (live bound!)
                HStack(spacing: 12) {
                    PulseMetricCard(
                        icon: "flame.fill",
                        accent: coral,
                        label: "Active Energy",
                        value: "\(store.activeKcal) kcal",
                        progress: min(1.0, Double(store.activeKcal) / max(100, store.moveGoalKcal))
                    )
                    PulseMetricCard(
                        icon: "brain.head.profile",
                        accent: violet,
                        label: "Focus",
                        value: "\(store.focusMinutes) min",
                        progress: min(1.0, Double(store.focusMinutes) / Double(max(1, store.focusGoalMinutes)))
                    )
                }

                // Quick Interactive Boost Controls
                HStack(spacing: 8) {
                    quickChip("+100 kcal", accent: coral) {
                        withAnimation(.spring(response: 0.32, dampingFraction: 0.72)) {
                            store.activeKcal += 100
                        }
                    }
                    quickChip("+15 min", accent: violet) {
                        withAnimation(.spring(response: 0.32, dampingFraction: 0.72)) {
                            store.focusMinutes = min(180, store.focusMinutes + 15)
                        }
                    }
                    Spacer()
                    quickChip("Reset", accent: fgSecondary) {
                        withAnimation(.spring(response: 0.32, dampingFraction: 0.75)) {
                            store.activeKcal = 640
                            store.focusMinutes = 74
                        }
                    }
                }

                // Latest Sessions (Paperclip `PulseWorkoutRow` + tap-to-expand spring drawer!)
                HStack {
                    Text("LATEST SESSIONS")
                        .font(.system(size: 11, weight: .bold))
                        .foregroundColor(fgSecondary)
                    Spacer()
                    Button(action: {
                        withAnimation(.spring(response: 0.3, dampingFraction: 0.78)) {
                            store.tab = .workouts
                        }
                    }) {
                        Text("See all \(store.workouts.count) →")
                            .font(.system(size: 11, weight: .semibold))
                            .foregroundColor(mint)
                    }
                    .buttonStyle(.plain)
                }

                ForEach(store.workouts.prefix(4)) { item in
                    expandableWorkoutCard(item)
                }
            }
            .padding(.horizontal, 18)
            .padding(.vertical, 10)
        }
    }

    // MARK: - Workouts Tab (Interactive Search TextField + Filter Chips + ScrollView)
    private var workoutsView: some View {
        VStack(alignment: .leading, spacing: 12) {
            HStack {
                VStack(alignment: .leading, spacing: 2) {
                    Text("PULSE iOS · ACTIVITY")
                        .font(.system(size: 11, weight: .bold))
                        .foregroundColor(mint)
                    Text("Workouts (\(store.filteredWorkouts.count))")
                        .font(.system(size: 24, weight: .bold))
                        .foregroundColor(fgPrimary)
                }
                Spacer()
                Button(action: { store.quickLogWorkout() }) {
                    HStack(spacing: 4) {
                        Image(systemName: "plus")
                        Text("Log")
                    }
                    .font(.system(size: 12, weight: .bold))
                    .foregroundColor(.black)
                    .padding(.horizontal, 12)
                    .padding(.vertical, 7)
                    .background(mint)
                    .clipShape(Capsule())
                }
                .buttonStyle(.plain)
            }
            .padding(.horizontal, 18)
            .padding(.top, 8)

            // Real Interactive SwiftUI TextField!
            HStack(spacing: 8) {
                Image(systemName: "magnifyingglass")
                    .foregroundColor(fgSecondary)
                TextField("Search workouts (e.g. Ride, Run)...", text: $store.searchQuery)
                    .textFieldStyle(.plain)
                    .font(.system(size: 14))
                    .foregroundColor(fgPrimary)
                if !store.searchQuery.isEmpty {
                    Button(action: { store.searchQuery = "" }) {
                        Image(systemName: "xmark.circle.fill")
                            .foregroundColor(fgSecondary)
                    }
                    .buttonStyle(.plain)
                }
            }
            .padding(.horizontal, 12)
            .padding(.vertical, 9)
            .background(bgCard)
            .clipShape(RoundedRectangle(cornerRadius: 12))
            .overlay(RoundedRectangle(cornerRadius: 12).stroke(borderSubtle, lineWidth: 1))
            .padding(.horizontal, 18)

            // Filter Pills
            HStack(spacing: 8) {
                ForEach(WorkoutCategory.allCases, id: \.self) { cat in
                    let active = store.filterCategory == cat
                    Button(action: {
                        withAnimation(.spring(response: 0.28, dampingFraction: 0.75)) {
                            store.filterCategory = cat
                        }
                    }) {
                        Text(cat.rawValue)
                            .font(.system(size: 12, weight: .semibold))
                            .foregroundColor(active ? .black : fgSecondary)
                            .padding(.horizontal, 12)
                            .padding(.vertical, 6)
                            .background(active ? mint : bgCard)
                            .clipShape(Capsule())
                            .overlay(Capsule().stroke(active ? Color.clear : borderSubtle, lineWidth: 1))
                    }
                    .buttonStyle(.plain)
                }
            }
            .padding(.horizontal, 18)

            ScrollView(.vertical, showsIndicators: false) {
                VStack(spacing: 10) {
                    if store.filteredWorkouts.isEmpty {
                        Text("No workouts matching \"\(store.searchQuery)\"")
                            .font(.system(size: 14, weight: .medium))
                            .foregroundColor(fgSecondary)
                            .padding(.top, 36)
                    } else {
                        ForEach(store.filteredWorkouts) { item in
                            expandableWorkoutCard(item)
                        }
                    }
                }
                .padding(.horizontal, 18)
                .padding(.bottom, 14)
            }
        }
    }

    // MARK: - Focus & Settings Tab (Interactive Toggles + Slider + Stepper)
    private var focusView: some View {
        ScrollView(.vertical, showsIndicators: false) {
            VStack(alignment: .leading, spacing: 14) {
                VStack(alignment: .leading, spacing: 3) {
                    Text("PULSE iOS · PREFERENCES")
                        .font(.system(size: 11, weight: .bold))
                        .foregroundColor(violet)
                    Text("Focus & Goals")
                        .font(.system(size: 24, weight: .bold))
                        .foregroundColor(fgPrimary)
                }

                // Interactive Daily Move Goal Card with Slider & Stepper
                VStack(alignment: .leading, spacing: 10) {
                    HStack {
                        Text("Daily Move Target")
                            .font(.system(size: 15, weight: .semibold))
                            .foregroundColor(fgPrimary)
                        Spacer()
                        Text("\(Int(store.moveGoalKcal)) kcal")
                            .font(.system(size: 16, weight: .bold, design: .rounded))
                            .foregroundColor(mint)
                    }
                    Slider(value: $store.moveGoalKcal, in: 400...1200, step: 20)
                        .tint(mint)
                    HStack {
                        quickChip("-50 kcal", accent: fgSecondary) {
                            withAnimation(.spring(response: 0.25, dampingFraction: 0.8)) {
                                store.moveGoalKcal = max(400, store.moveGoalKcal - 50)
                            }
                        }
                        Spacer()
                        quickChip("+50 kcal", accent: mint) {
                            withAnimation(.spring(response: 0.25, dampingFraction: 0.8)) {
                                store.moveGoalKcal = min(1200, store.moveGoalKcal + 50)
                            }
                        }
                    }
                }
                .padding(16)
                .background(bgCard)
                .clipShape(RoundedRectangle(cornerRadius: 18))
                .overlay(RoundedRectangle(cornerRadius: 18).stroke(borderSubtle, lineWidth: 1))

                // Interactive Native SwiftUI Toggles
                VStack(spacing: 12) {
                    toggleRow("Daily Coaching Nudges", subtitle: "Adaptive recovery prompts", isOn: $store.coachingNudges)
                    Divider().background(borderSubtle)
                    toggleRow("Heart Rate Zone Alerts", subtitle: "Warn above Zone 4 threshold", isOn: $store.hrZoneAlerts)
                    Divider().background(borderSubtle)
                    toggleRow("Auto-Pause Runs", subtitle: "Pause timer at traffic lights", isOn: $store.autoPauseRuns)
                    Divider().background(borderSubtle)
                    toggleRow("Haptic Pace Cues", subtitle: "Gentle wrist tap every km", isOn: $store.hapticPaceCues)
                }
                .padding(16)
                .background(bgCard)
                .clipShape(RoundedRectangle(cornerRadius: 18))
                .overlay(RoundedRectangle(cornerRadius: 18).stroke(borderSubtle, lineWidth: 1))

                // Interactive Watch Ping
                Button(action: {
                    withAnimation(.spring(response: 0.3, dampingFraction: 0.65)) {
                        store.watchPingCount += 1
                    }
                }) {
                    HStack {
                        Image(systemName: "applewatch.radiowaves.left.and.right")
                            .font(.system(size: 18))
                            .foregroundColor(mint)
                        VStack(alignment: .leading, spacing: 2) {
                            Text("Apple Watch Ultra · Connected")
                                .font(.system(size: 14, weight: .semibold))
                                .foregroundColor(fgPrimary)
                            Text(store.watchPingCount == 0 ? "Tap to send live test ping" : "Pinged \(store.watchPingCount)x · Latency 8 ms")
                                .font(.system(size: 11))
                                .foregroundColor(fgSecondary)
                        }
                        Spacer()
                        Text("PING")
                            .font(.system(size: 11, weight: .bold))
                            .foregroundColor(.black)
                            .padding(.horizontal, 10)
                            .padding(.vertical, 5)
                            .background(mint)
                            .clipShape(Capsule())
                    }
                    .padding(14)
                    .background(bgCardAlt)
                    .clipShape(RoundedRectangle(cornerRadius: 16))
                    .overlay(RoundedRectangle(cornerRadius: 16).stroke(mint.opacity(0.35), lineWidth: 1))
                }
                .buttonStyle(.plain)
            }
            .padding(.horizontal, 18)
            .padding(.vertical, 10)
        }
    }

    // MARK: - Shared Components
    private func expandableWorkoutCard(_ item: PulseWorkoutItem) -> some View {
        let isExpanded = store.expandedWorkoutId == item.id
        return VStack(spacing: 0) {
            Button(action: {
                withAnimation(.spring(response: 0.32, dampingFraction: 0.76)) {
                    store.expandedWorkoutId = isExpanded ? nil : item.id
                }
            }) {
                PulseWorkoutRow(
                    icon: item.icon,
                    accent: item.accent,
                    title: item.title,
                    subtitle: item.subtitle,
                    calories: item.calories
                )
            }
            .buttonStyle(.plain)

            if isExpanded {
                HStack(spacing: 14) {
                    statMini("AVG BPM", "\(item.avgBpm)", accent: coral)
                    statMini("PACE", item.pace, accent: mint)
                    statMini("ENERGY", item.calories, accent: violet)
                }
                .padding(.horizontal, 14)
                .padding(.vertical, 10)
                .frame(maxWidth: .infinity)
                .background(bgCardAlt)
                .clipShape(RoundedRectangle(cornerRadius: 12))
                .padding(.top, 6)
            }
        }
    }

    private func statMini(_ label: String, _ value: String, accent: Color) -> some View {
        VStack(alignment: .leading, spacing: 2) {
            Text(label)
                .font(.system(size: 9, weight: .bold))
                .foregroundColor(fgSecondary)
            Text(value)
                .font(.system(size: 13, weight: .bold, design: .monospaced))
                .foregroundColor(accent)
        }
        .frame(maxWidth: .infinity, alignment: .leading)
    }

    private func quickChip(_ title: String, accent: Color, action: @escaping () -> Void) -> some View {
        Button(action: action) {
            Text(title)
                .font(.system(size: 11, weight: .bold))
                .foregroundColor(accent)
                .padding(.horizontal, 10)
                .padding(.vertical, 6)
                .background(bgCard)
                .clipShape(Capsule())
                .overlay(Capsule().stroke(accent.opacity(0.35), lineWidth: 1))
        }
        .buttonStyle(.plain)
    }

    private func toggleRow(_ title: String, subtitle: String, isOn: Binding<Bool>) -> some View {
        HStack {
            VStack(alignment: .leading, spacing: 2) {
                Text(title)
                    .font(.system(size: 14, weight: .semibold))
                    .foregroundColor(fgPrimary)
                Text(subtitle)
                    .font(.system(size: 11))
                    .foregroundColor(fgSecondary)
            }
            Spacer()
            Toggle("", isOn: isOn)
                .labelsHidden()
                .toggleStyle(.switch)
                .tint(mint)
        }
    }

    private var interactiveTabBar: some View {
        HStack(spacing: 6) {
            ForEach(PulseTab.allCases, id: \.self) { tab in
                let active = store.tab == tab
                Button(action: {
                    withAnimation(.spring(response: 0.3, dampingFraction: 0.76)) {
                        store.tab = tab
                    }
                }) {
                    VStack(spacing: 3) {
                        Image(systemName: tab.icon)
                            .font(.system(size: 17, weight: active ? .bold : .medium))
                        Text(tab.rawValue)
                            .font(.system(size: 10, weight: active ? .bold : .medium))
                    }
                    .foregroundColor(active ? mint : fgSecondary)
                    .frame(maxWidth: .infinity)
                    .padding(.vertical, 8)
                    .background(active ? mint.opacity(0.14) : Color.clear)
                    .clipShape(RoundedRectangle(cornerRadius: 16))
                }
                .buttonStyle(.plain)
            }
        }
        .padding(6)
        .background(bgCard)
        .clipShape(RoundedRectangle(cornerRadius: 22))
        .overlay(RoundedRectangle(cornerRadius: 22).stroke(borderSubtle, lineWidth: 1))
        .padding(.horizontal, 16)
        .padding(.bottom, 12)
        .padding(.top, 6)
    }
}
