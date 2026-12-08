import DotworkPlayer
import SwiftUI

/// Native SwiftUI root view composing the Paperclip-generated pure views (`ArcadeHeaderBar`,
/// `TelemetryMetricCard`, `MissionBriefCard`, `LeaderboardEntryRow`) with a live 60fps
/// Star Drifter SwiftUI Canvas game and optional `DotworkPlayer` Metal GPU skin backdrop.
public struct ArcadeRootView: View {
    @Bindable public var controller: ArcadeController
    public var metalBundleURL: URL?
    public var animateLive: Bool

    public init(
        controller: ArcadeController,
        metalBundleURL: URL? = nil,
        animateLive: Bool = true
    ) {
        self.controller = controller
        self.metalBundleURL = metalBundleURL
        self.animateLive = animateLive
    }

    public var body: some View {
        ZStack {
            ThemeTokens.bg.ignoresSafeArea()

            if let metalBundleURL {
                DotworkView(url: metalBundleURL)
                    .opacity(0.28)
                    .allowsHitTesting(false)
                    .ignoresSafeArea()
            }

            VStack(spacing: ThemeTokens.spaceMd) {
                // Top Bar: Paperclip-generated Header + Native Tab Pills & Mode Toggle
                HStack(spacing: ThemeTokens.spaceMd) {
                    ArcadeHeaderBar(
                        title: "STAR DRIFTER",
                        edition: "PAPERCLIP → SWIFTUI 6 · METAL READY",
                        scoreText: controller.formattedScore,
                        waveText: controller.waveLabel
                    )
                    .frame(maxWidth: .infinity, alignment: .leading)

                    HStack(spacing: 6) {
                        ForEach(ArcadeTab.allCases) { tab in
                            Button(tab.rawValue) {
                                controller.activeTab = tab
                            }
                            .buttonStyle(.plain)
                            .font(.system(size: 12, weight: .bold))
                            .padding(.horizontal, 12)
                            .padding(.vertical, 7)
                            .background(controller.activeTab == tab ? ThemeTokens.accent : ThemeTokens.surface)
                            .foregroundStyle(controller.activeTab == tab ? ThemeTokens.bg : ThemeTokens.muted)
                            .clipShape(Capsule())
                        }
                    }
                    .padding(4)
                    .background(ThemeTokens.surface)
                    .clipShape(Capsule())
                    .overlay(Capsule().stroke(ThemeTokens.border, lineWidth: 1))

                    HStack(spacing: 6) {
                        Button(controller.isPlaying ? "Pause" : "Play") {
                            controller.togglePlayMode()
                        }
                        .buttonStyle(.plain)
                        .font(.system(size: 12, weight: .bold))
                        .padding(.horizontal, 12)
                        .padding(.vertical, 7)
                        .background(controller.isPlaying ? ThemeTokens.surfaceRaised : ThemeTokens.accent)
                        .foregroundStyle(controller.isPlaying ? ThemeTokens.ink : ThemeTokens.bg)
                        .clipShape(Capsule())

                        Button("Reset") {
                            controller.resetRun()
                        }
                        .buttonStyle(.plain)
                        .font(.system(size: 12, weight: .semibold))
                        .padding(.horizontal, 12)
                        .padding(.vertical, 7)
                        .background(ThemeTokens.surface)
                        .foregroundStyle(ThemeTokens.ink)
                        .clipShape(Capsule())
                        .overlay(Capsule().stroke(ThemeTokens.border, lineWidth: 1))
                    }
                }

                // Main Split: Mission & Telemetry Sidebar + Active Screen
                HStack(alignment: .top, spacing: ThemeTokens.spaceMd) {
                    // Sidebar driven by Paperclip-generated MissionBriefCard & TelemetryMetricCard
                    VStack(alignment: .leading, spacing: 10) {
                        Text("MISSIONS")
                            .font(.system(size: 11, weight: .bold))
                            .foregroundStyle(ThemeTokens.muted)
                            .tracking(1.0)

                        ForEach(ArcadeMission.allCases) { mission in
                            Button {
                                controller.selectMission(mission)
                            } label: {
                                MissionBriefCard(
                                    name: mission.rawValue,
                                    summary: mission.summary,
                                    badge: mission.sectorCode,
                                    selected: controller.activeMission == mission
                                )
                                .frame(maxWidth: .infinity, alignment: .leading)
                                .overlay(
                                    RoundedRectangle(cornerRadius: ThemeTokens.radiusMd)
                                        .stroke(
                                            controller.activeMission == mission ? ThemeTokens.accent : ThemeTokens.border,
                                            lineWidth: 1
                                        )
                                )
                            }
                            .buttonStyle(.plain)
                        }

                        HStack(spacing: 10) {
                            TelemetryMetricCard(
                                label: "HULL",
                                value: controller.hullLabel,
                                sublabel: controller.shieldSeconds > 0 ? "SHIELD ON" : "NOMINAL"
                            )
                            .frame(maxWidth: .infinity, alignment: .leading)

                            TelemetryMetricCard(
                                label: "COMBO",
                                value: "\(controller.combo)×",
                                sublabel: "NOVA \(Int(controller.novaCharge))%"
                            )
                            .frame(maxWidth: .infinity, alignment: .leading)
                        }

                        Spacer(minLength: 4)

                        Button {
                            controller.triggerNovaPulse()
                        } label: {
                            Text(controller.novaCharge >= 100 ? "FIRE NOVA PULSE [E]" : "NOVA CHARGING (\(Int(controller.novaCharge))%)")
                                .font(.system(size: 12, weight: .bold))
                                .frame(maxWidth: .infinity)
                                .padding(.vertical, 10)
                                .background(controller.novaCharge >= 100 ? ThemeTokens.accentViolet : ThemeTokens.surface)
                                .foregroundStyle(controller.novaCharge >= 100 ? ThemeTokens.bg : ThemeTokens.accentViolet)
                                .clipShape(RoundedRectangle(cornerRadius: 10))
                                .overlay(RoundedRectangle(cornerRadius: 10).stroke(ThemeTokens.accentViolet, lineWidth: 1))
                        }
                        .buttonStyle(.plain)
                    }
                    .frame(width: 278)

                    // Right Main Panel (Play Arena / Ship Lab / Leaderboard)
                    Group {
                        switch controller.activeTab {
                        case .play:
                            arenaPanel
                        case .shipLab:
                            shipLabPanel
                        case .leaderboard:
                            leaderboardPanel
                        }
                    }
                    .frame(maxWidth: .infinity, maxHeight: .infinity)
                }
            }
            .padding(ThemeTokens.spaceLg)
        }
        .focusable()
        .onKeyPress(phases: [.down, .repeat]) { press in
            handleKey(press.key, down: true)
        }
        .onKeyPress(phases: [.up]) { press in
            handleKey(press.key, down: false)
        }
    }

    private func handleKey(_ key: KeyEquivalent, down: Bool) -> KeyPress.Result {
        switch key {
        case .leftArrow, "a":
            controller.setInput(left: down)
            return .handled
        case .rightArrow, "d":
            controller.setInput(right: down)
            return .handled
        case .upArrow, "w":
            controller.setInput(up: down)
            return .handled
        case .downArrow, "s":
            controller.setInput(down: down)
            return .handled
        case .space:
            controller.setInput(fire: down)
            return .handled
        case "e":
            if down { controller.triggerNovaPulse() }
            return .handled
        case "r":
            if down { controller.resetRun() }
            return .handled
        default:
            return .ignored
        }
    }

    @ViewBuilder
    private var arenaPanel: some View {
        VStack(spacing: 10) {
            if animateLive {
                TimelineView(.animation(minimumInterval: 1.0 / 60.0)) { timeline in
                    StarDrifterCanvasView(controller: controller, tickDate: timeline.date)
                }
            } else {
                StarDrifterCanvasView(controller: controller, tickDate: nil)
            }

            HStack {
                Text("Controls: WASD / Arrows to Fly · Space to Fire · E for Nova · R to Reset")
                    .font(.system(size: 12, design: .monospaced))
                    .foregroundStyle(ThemeTokens.muted)
                Spacer()
                Button("Fire Volley") {
                    controller.fireVolley()
                }
                .buttonStyle(.plain)
                .font(.system(size: 12, weight: .bold))
                .padding(.horizontal, 12)
                .padding(.vertical, 6)
                .background(ThemeTokens.accent)
                .foregroundStyle(ThemeTokens.bg)
                .clipShape(Capsule())
            }
            .padding(.horizontal, 14)
            .padding(.vertical, 10)
            .background(ThemeTokens.surface)
            .clipShape(RoundedRectangle(cornerRadius: ThemeTokens.radiusMd))
            .overlay(RoundedRectangle(cornerRadius: ThemeTokens.radiusMd).stroke(ThemeTokens.border, lineWidth: 1))
        }
    }

    private var shipLabPanel: some View {
        VStack(alignment: .leading, spacing: 16) {
            Text("VIPER STARFIGHTER LOADOUT LAB")
                .font(.system(size: 18, weight: .bold))
                .foregroundStyle(ThemeTokens.ink)

            VStack(alignment: .leading, spacing: 10) {
                Text("HULL NEON ACCENT")
                    .font(.system(size: 11, weight: .bold))
                    .foregroundStyle(ThemeTokens.muted)

                HStack(spacing: 10) {
                    ForEach(ArcadeHullPalette.all) { pal in
                        Button(pal.name) {
                            controller.selectedPalette = pal
                        }
                        .buttonStyle(.plain)
                        .font(.system(size: 13, weight: .bold))
                        .padding(.horizontal, 14)
                        .padding(.vertical, 9)
                        .background(controller.selectedPalette == pal ? ThemeTokens.surfaceRaised : ThemeTokens.surface)
                        .foregroundStyle(pal.color)
                        .clipShape(RoundedRectangle(cornerRadius: 10))
                        .overlay(
                            RoundedRectangle(cornerRadius: 10)
                                .stroke(controller.selectedPalette == pal ? pal.color : ThemeTokens.border, lineWidth: 1.5)
                        )
                    }
                }
            }
            .padding(ThemeTokens.spaceMd)
            .frame(maxWidth: .infinity, alignment: .leading)
            .background(ThemeTokens.surface)
            .clipShape(RoundedRectangle(cornerRadius: ThemeTokens.radiusMd))

            VStack(alignment: .leading, spacing: 12) {
                Text("THRUST & PLASMA TUNING")
                    .font(.system(size: 11, weight: .bold))
                    .foregroundStyle(ThemeTokens.muted)

                HStack {
                    Text("Speed Multiplier: \(String(format: "%.2f×", controller.speedMultiplier))")
                        .font(.system(size: 13, design: .monospaced))
                        .foregroundStyle(ThemeTokens.ink)
                    Spacer()
                    Slider(value: $controller.speedMultiplier, in: 0.7...1.6)
                        .frame(width: 240)
                        .tint(ThemeTokens.accent)
                }

                HStack {
                    Text("Fire Rate Multiplier: \(String(format: "%.2f×", controller.fireRateMultiplier))")
                        .font(.system(size: 13, design: .monospaced))
                        .foregroundStyle(ThemeTokens.ink)
                    Spacer()
                    Slider(value: $controller.fireRateMultiplier, in: 0.7...1.8)
                        .frame(width: 240)
                        .tint(ThemeTokens.accentViolet)
                }
            }
            .padding(ThemeTokens.spaceMd)
            .frame(maxWidth: .infinity, alignment: .leading)
            .background(ThemeTokens.surface)
            .clipShape(RoundedRectangle(cornerRadius: ThemeTokens.radiusMd))

            Spacer()
        }
        .padding(ThemeTokens.spaceMd)
        .background(ThemeTokens.surface.opacity(0.45))
        .clipShape(RoundedRectangle(cornerRadius: ThemeTokens.radiusLg))
        .overlay(RoundedRectangle(cornerRadius: ThemeTokens.radiusLg).stroke(ThemeTokens.border, lineWidth: 1))
    }

    private var leaderboardPanel: some View {
        VStack(alignment: .leading, spacing: 12) {
            Text("SECTOR HALL OF FAME (COMPILED FROM arcade_ui.pc)")
                .font(.system(size: 16, weight: .bold))
                .foregroundStyle(ThemeTokens.ink)

            ForEach(Array(controller.sortedLeaderboard.enumerated()), id: \.element.id) { idx, row in
                LeaderboardEntryRow(
                    rank: "#\(idx + 1)",
                    pilot: row.pilot,
                    sector: row.sector,
                    score: String(format: "%06d", row.score),
                    highlighted: row.isCurrentPilot || idx == 0
                )
                .frame(maxWidth: .infinity, alignment: .leading)
                .overlay(
                    RoundedRectangle(cornerRadius: ThemeTokens.radiusMd)
                        .stroke(row.isCurrentPilot ? ThemeTokens.accent : ThemeTokens.border, lineWidth: 1)
                )
            }

            Spacer()
        }
        .padding(ThemeTokens.spaceMd)
        .background(ThemeTokens.surface.opacity(0.45))
        .clipShape(RoundedRectangle(cornerRadius: ThemeTokens.radiusLg))
        .overlay(RoundedRectangle(cornerRadius: ThemeTokens.radiusLg).stroke(ThemeTokens.border, lineWidth: 1))
    }
}

private struct StarDrifterCanvasView: View {
    let controller: ArcadeController
    let tickDate: Date?
    @State private var lastTick: Date?

    var body: some View {
        Canvas { ctx, size in
            let sx = size.width / ArcadeController.arenaWidth
            let sy = size.height / ArcadeController.arenaHeight

            // Deep space backdrop gradient
            let bgGrad = Gradient(colors: [
                Color(red: 0.02, green: 0.03, blue: 0.08),
                Color(red: 0.07, green: 0.11, blue: 0.24),
            ])
            ctx.fill(
                Path(CGRect(origin: .zero, size: size)),
                with: .linearGradient(bgGrad, startPoint: .zero, endPoint: CGPoint(x: 0, y: size.height))
            )

            // Nebula glow
            let nebulaRect = CGRect(x: size.width * 0.45, y: -40, width: size.width * 0.6, height: size.height * 0.75)
            ctx.fill(
                Path(ellipseIn: nebulaRect),
                with: .color(Color(red: 0.55, green: 0.36, blue: 0.96).opacity(0.16))
            )

            // Parallax starfield
            for i in 0..<85 {
                let layer = (i % 3) + 1
                let x = Double((i * 173 + 29) % Int(ArcadeController.arenaWidth)) * sx
                let baseY = Double((i * 97 + 13) % Int(ArcadeController.arenaHeight))
                let y = (baseY + controller.elapsed * Double(18 * layer)).truncatingRemainder(dividingBy: ArcadeController.arenaHeight) * sy
                let sz = layer == 3 ? 2.4 : 1.5
                ctx.fill(
                    Path(CGRect(x: x, y: y, width: sz, height: sz)),
                    with: .color(Color.white.opacity(layer == 3 ? 0.85 : 0.45))
                )
            }

            // Asteroids
            for rock in controller.asteroids {
                var p = Path()
                let sides = 7
                for i in 0..<sides {
                    let a = rock.rotation + (Double.pi * 2.0 * Double(i)) / Double(sides)
                    let rad = rock.radius * (0.84 + Double((i * 19) % 5) * 0.05)
                    let pt = CGPoint(x: (rock.x + cos(a) * rad) * sx, y: (rock.y + sin(a) * rad) * sy)
                    if i == 0 { p.move(to: pt) } else { p.addLine(to: pt) }
                }
                p.closeSubpath()
                ctx.fill(p, with: .color(Color(red: 0.19, green: 0.22, blue: 0.34)))
                ctx.stroke(p, with: .color(Color(red: 0.49, green: 0.55, blue: 0.72)), lineWidth: 1.8)
            }

            // Hostile Drones & Boss Dreadnought
            for d in controller.drones {
                let cx = d.x * sx
                let cy = d.y * sy
                var hull = Path()
                if d.isBoss {
                    hull.move(to: CGPoint(x: cx, y: cy - 32 * sy))
                    hull.addLine(to: CGPoint(x: cx + 52 * sx, y: cy - 8 * sy))
                    hull.addLine(to: CGPoint(x: cx + 38 * sx, y: cy + 22 * sy))
                    hull.addLine(to: CGPoint(x: cx, y: cy + 32 * sy))
                    hull.addLine(to: CGPoint(x: cx - 38 * sx, y: cy + 22 * sy))
                    hull.addLine(to: CGPoint(x: cx - 52 * sx, y: cy - 8 * sy))
                    hull.closeSubpath()
                    ctx.fill(hull, with: .color(Color(red: 0.18, green: 0.10, blue: 0.31)))
                    ctx.stroke(hull, with: .color(ThemeTokens.accentViolet), lineWidth: 2.4)

                    // Boss HP bar
                    let barW = 96 * sx
                    let ratio = Double(max(0, d.hp)) / Double(max(1, d.maxHp))
                    ctx.fill(Path(CGRect(x: cx - barW / 2, y: cy - 44 * sy, width: barW, height: 5)), with: .color(.black.opacity(0.75)))
                    ctx.fill(Path(CGRect(x: cx - barW / 2, y: cy - 44 * sy, width: barW * ratio, height: 5)), with: .color(ThemeTokens.danger))
                } else {
                    hull.move(to: CGPoint(x: cx, y: cy + 15 * sy))
                    hull.addLine(to: CGPoint(x: cx + 15 * sx, y: cy - 9 * sy))
                    hull.addLine(to: CGPoint(x: cx, y: cy - 15 * sy))
                    hull.addLine(to: CGPoint(x: cx - 15 * sx, y: cy - 9 * sy))
                    hull.closeSubpath()
                    ctx.fill(hull, with: .color(Color(red: 0.12, green: 0.16, blue: 0.28)))
                    ctx.stroke(hull, with: .color(ThemeTokens.danger), lineWidth: 2)
                }
                ctx.fill(
                    Path(ellipseIn: CGRect(x: cx - 4, y: cy - 4, width: 8, height: 8)),
                    with: .color(ThemeTokens.danger)
                )
            }

            // Plasma bolts
            for bolt in controller.bolts {
                let bx = bolt.x * sx
                let by = bolt.y * sy
                let r = bolt.friendly ? 4.0 : 3.5
                ctx.fill(
                    Path(ellipseIn: CGRect(x: bx - r, y: by - r, width: r * 2, height: r * 2)),
                    with: .color(bolt.friendly ? controller.selectedPalette.color : ThemeTokens.danger)
                )
            }

            // Player Starfighter
            let px = controller.shipX * sx
            let py = controller.shipY * sy
            var thruster = Path()
            thruster.move(to: CGPoint(x: px - 6 * sx, y: py + 11 * sy))
            thruster.addLine(to: CGPoint(x: px, y: py + 26 * sy))
            thruster.addLine(to: CGPoint(x: px + 6 * sx, y: py + 11 * sy))
            thruster.closeSubpath()
            ctx.fill(thruster, with: .color(Color(red: 0.22, green: 0.74, blue: 0.97)))

            var ship = Path()
            ship.move(to: CGPoint(x: px, y: py - 18 * sy))
            ship.addLine(to: CGPoint(x: px + 16 * sx, y: py + 11 * sy))
            ship.addLine(to: CGPoint(x: px + 5 * sx, y: py + 8 * sy))
            ship.addLine(to: CGPoint(x: px, y: py + 14 * sy))
            ship.addLine(to: CGPoint(x: px - 5 * sx, y: py + 8 * sy))
            ship.addLine(to: CGPoint(x: px - 16 * sx, y: py + 11 * sy))
            ship.closeSubpath()
            ctx.fill(ship, with: .color(Color(red: 0.06, green: 0.09, blue: 0.16)))
            ctx.stroke(ship, with: .color(controller.selectedPalette.color), lineWidth: 2.4)

            if controller.shieldSeconds > 0 {
                let shieldRect = CGRect(x: px - 24 * sx, y: py - 24 * sy, width: 48 * sx, height: 48 * sy)
                ctx.fill(Path(ellipseIn: shieldRect), with: .color(controller.selectedPalette.color.opacity(0.12)))
                ctx.stroke(Path(ellipseIn: shieldRect), with: .color(controller.selectedPalette.color.opacity(0.8)), lineWidth: 1.8)
            }

            // Sparks
            for s in controller.sparks {
                let x = s.x * sx
                let y = s.y * sy
                ctx.fill(
                    Path(CGRect(x: x - 2, y: y - 2, width: 4, height: 4)),
                    with: .color(s.color.opacity(max(0, min(1, s.life * 2))))
                )
            }
        }
        .clipShape(RoundedRectangle(cornerRadius: ThemeTokens.radiusLg))
        .overlay(RoundedRectangle(cornerRadius: ThemeTokens.radiusLg).stroke(ThemeTokens.border, lineWidth: 1.2))
        .onChange(of: tickDate) { _, next in
            guard let next else { return }
            let dt = lastTick.map { next.timeIntervalSince($0) } ?? (1.0 / 60.0)
            lastTick = next
            controller.step(dt: dt)
        }
    }
}
