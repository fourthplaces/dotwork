import Foundation
import Observation
import SwiftUI

public enum ArcadeTab: String, CaseIterable, Identifiable, Sendable {
    case play = "Play Arena"
    case shipLab = "Ship Lab"
    case leaderboard = "Leaderboard"

    public var id: String { rawValue }
}

public enum ArcadeMission: String, CaseIterable, Identifiable, Sendable {
    case nebula = "Nebula Run"
    case asteroids = "Asteroid Gauntlet"
    case dreadnought = "Dreadnought Boss"

    public var id: String { rawValue }

    public var sectorCode: String {
        switch self {
        case .nebula: return "SECTOR 01"
        case .asteroids: return "SECTOR 02"
        case .dreadnought: return "SECTOR 03 · BOSS"
        }
    }

    public var summary: String {
        switch self {
        case .nebula: return "Balanced sector with asteroid belt and scout drones."
        case .asteroids: return "Dense splitting asteroid storm for high combo chains."
        case .dreadnought: return "Immediate capital dreadnought battle with triple spread."
        }
    }
}

public struct ArcadeHullPalette: Identifiable, Sendable, Equatable {
    public let id: String
    public let name: String
    public let hex: String
    public let color: Color

    public static let all: [ArcadeHullPalette] = [
        ArcadeHullPalette(id: "mint", name: "Mint Cyan", hex: "#52ffd8", color: Color(red: 0.32, green: 1.0, blue: 0.85)),
        ArcadeHullPalette(id: "rose", name: "Plasma Rose", hex: "#ff5c7a", color: Color(red: 1.0, green: 0.36, blue: 0.48)),
        ArcadeHullPalette(id: "gold", name: "Solar Gold", hex: "#ffd93d", color: Color(red: 1.0, green: 0.85, blue: 0.24)),
        ArcadeHullPalette(id: "violet", name: "Nebula Violet", hex: "#a78bfa", color: Color(red: 0.65, green: 0.55, blue: 0.98)),
    ]
}

public struct StarAsteroid: Identifiable, Sendable {
    public let id: UUID
    public var x: Double
    public var y: Double
    public var vx: Double
    public var vy: Double
    public var radius: Double
    public var rotation: Double
    public var hp: Int
}

public struct StarDrone: Identifiable, Sendable {
    public let id: UUID
    public var x: Double
    public var y: Double
    public var vx: Double
    public var isBoss: Bool
    public var hp: Int
    public var maxHp: Int
    public var phase: Double
}

public struct StarBolt: Identifiable, Sendable {
    public let id: UUID
    public var x: Double
    public var y: Double
    public var vx: Double
    public var vy: Double
    public var friendly: Bool
}

public struct StarSpark: Identifiable, Sendable {
    public let id: UUID
    public var x: Double
    public var y: Double
    public var vx: Double
    public var vy: Double
    public var life: Double
    public var color: Color
}

public struct LeaderboardRecord: Identifiable, Sendable {
    public let id: UUID
    public var pilot: String
    public var sector: String
    public var score: Int
    public var isCurrentPilot: Bool
}

/// Strictly decoupled Swift 6 `@Observable` controller for the Native SwiftUI Star Drifter demo.
/// Drives the Paperclip-generated pure SwiftUI views one-way (`Controller -> Generated .pc Views`).
@Observable
@MainActor
public final class ArcadeController {
    public static let arenaWidth: Double = 760
    public static let arenaHeight: Double = 460

    // SPA Navigation & Mode
    public var activeTab: ArcadeTab = .play
    public var activeMission: ArcadeMission = .nebula
    public var selectedPalette: ArcadeHullPalette = ArcadeHullPalette.all[0]
    public var isPlaying: Bool = true
    public var speedMultiplier: Double = 1.0
    public var fireRateMultiplier: Double = 1.0

    // Live Simulation State
    public var shipX: Double = 380
    public var shipY: Double = 370
    public var hull: Int = 5
    public var maxHull: Int = 5
    public var shieldSeconds: Double = 2.0
    public var novaCharge: Double = 60
    public var wave: Int = 1
    public var score: Int = 0
    public var combo: Int = 1
    public var elapsed: Double = 0
    public var isGameOver: Bool = false

    public var asteroids: [StarAsteroid] = []
    public var drones: [StarDrone] = []
    public var bolts: [StarBolt] = []
    public var sparks: [StarSpark] = []

    public var leaderboard: [LeaderboardRecord] = [
        LeaderboardRecord(id: UUID(), pilot: "NOVA-01", sector: "Dreadnought Boss", score: 24800, isCurrentPilot: false),
        LeaderboardRecord(id: UUID(), pilot: "KESTREL", sector: "Asteroid Gauntlet", score: 16450, isCurrentPilot: false),
        LeaderboardRecord(id: UUID(), pilot: "ORION-X", sector: "Nebula Run", score: 9200, isCurrentPilot: false),
    ]

    private var fireCooldown: Double = 0
    private var comboTimer: Double = 0
    private var heldLeft: Bool = false
    private var heldRight: Bool = false
    private var heldUp: Bool = false
    private var heldDown: Bool = false
    private var heldFire: Bool = false

    public init() {
        spawnWave(1)
    }

    public var formattedScore: String {
        String(format: "%06d", score)
    }

    public var waveLabel: String {
        "WAVE \(wave)"
    }

    public var hullLabel: String {
        "\(hull) / \(maxHull)"
    }

    public var sortedLeaderboard: [LeaderboardRecord] {
        leaderboard.sorted { $0.score > $1.score }
    }

    public func selectMission(_ mission: ArcadeMission) {
        activeMission = mission
        activeTab = .play
        resetRun()
    }

    public func togglePlayMode() {
        isPlaying.toggle()
        if !isPlaying {
            clearHeldKeys()
        }
    }

    public func resetRun() {
        shipX = Self.arenaWidth / 2
        shipY = 370
        hull = maxHull
        shieldSeconds = 2.0
        novaCharge = 60
        wave = 1
        score = 0
        combo = 1
        comboTimer = 0
        isGameOver = false
        bolts.removeAll()
        sparks.removeAll()
        spawnWave(1)
    }

    public func setInput(left: Bool? = nil, right: Bool? = nil, up: Bool? = nil, down: Bool? = nil, fire: Bool? = nil) {
        if let left { heldLeft = left }
        if let right { heldRight = right }
        if let up { heldUp = up }
        if let down { heldDown = down }
        if let fire { heldFire = fire }
    }

    public func clearHeldKeys() {
        heldLeft = false
        heldRight = false
        heldUp = false
        heldDown = false
        heldFire = false
    }

    public func nudgeShip(dx: Double, dy: Double) {
        shipX = max(24, min(Self.arenaWidth - 24, shipX + dx))
        shipY = max(48, min(Self.arenaHeight - 28, shipY + dy))
    }

    public func fireVolley() {
        guard !isGameOver else {
            resetRun()
            return
        }
        bolts.append(StarBolt(id: UUID(), x: shipX, y: shipY - 18, vx: 0, vy: -520, friendly: true))
        bolts.append(StarBolt(id: UUID(), x: shipX - 11, y: shipY - 10, vx: -75, vy: -500, friendly: true))
        bolts.append(StarBolt(id: UUID(), x: shipX + 11, y: shipY - 10, vx: 75, vy: -500, friendly: true))
    }

    public func triggerNovaPulse() {
        guard novaCharge >= 100, !isGameOver else { return }
        novaCharge = 0
        for idx in drones.indices {
            drones[idx].hp -= 12
        }
        for idx in asteroids.indices {
            asteroids[idx].hp -= 6
        }
        bolts.removeAll { !$0.friendly }
        spawnSparks(atX: shipX, y: shipY, color: Color(red: 0.65, green: 0.55, blue: 0.98), count: 18)
        collectDestroyedEntities()
    }

    public func step(dt rawDt: Double) {
        guard isPlaying, !isGameOver else { return }
        let dt = min(0.05, max(0.001, rawDt))
        elapsed += dt

        if shieldSeconds > 0 { shieldSeconds = max(0, shieldSeconds - dt) }
        if fireCooldown > 0 { fireCooldown = max(0, fireCooldown - dt) }
        if comboTimer > 0 {
            comboTimer = max(0, comboTimer - dt)
            if comboTimer == 0 { combo = 1 }
        }

        // Ship movement
        let moveX = (heldRight ? 1.0 : 0.0) - (heldLeft ? 1.0 : 0.0)
        let moveY = (heldDown ? 1.0 : 0.0) - (heldUp ? 1.0 : 0.0)
        let speed = 310.0 * speedMultiplier
        shipX = max(24, min(Self.arenaWidth - 24, shipX + moveX * speed * dt))
        shipY = max(48, min(Self.arenaHeight - 28, shipY + moveY * speed * dt))

        if heldFire && fireCooldown <= 0 {
            fireCooldown = 1.0 / max(2.0, 6.5 * fireRateMultiplier)
            fireVolley()
        }

        // Move bolts
        for idx in bolts.indices.reversed() {
            bolts[idx].x += bolts[idx].vx * dt
            bolts[idx].y += bolts[idx].vy * dt
            if bolts[idx].y < -20 || bolts[idx].y > Self.arenaHeight + 20 || bolts[idx].x < -20 || bolts[idx].x > Self.arenaWidth + 20 {
                bolts.remove(at: idx)
            }
        }

        // Move asteroids & detect bolt hits
        for idx in asteroids.indices {
            asteroids[idx].x += asteroids[idx].vx * dt
            asteroids[idx].y += asteroids[idx].vy * dt
            asteroids[idx].rotation += 0.9 * dt
            if asteroids[idx].x < -30 { asteroids[idx].x = Self.arenaWidth + 30 }
            if asteroids[idx].x > Self.arenaWidth + 30 { asteroids[idx].x = -30 }
            if asteroids[idx].y < -30 { asteroids[idx].y = Self.arenaHeight + 30 }
            if asteroids[idx].y > Self.arenaHeight + 30 { asteroids[idx].y = -30 }

            for bIdx in bolts.indices.reversed() where bolts[bIdx].friendly {
                let dx = bolts[bIdx].x - asteroids[idx].x
                let dy = bolts[bIdx].y - asteroids[idx].y
                if hypot(dx, dy) < asteroids[idx].radius + 5 {
                    bolts.remove(at: bIdx)
                    asteroids[idx].hp -= 1
                    break
                }
            }
        }

        // Move drones & detect bolt hits
        for idx in drones.indices {
            drones[idx].phase += dt * 2.6
            drones[idx].x += drones[idx].vx * dt
            drones[idx].y += sin(drones[idx].phase) * 28.0 * dt
            let margin = drones[idx].isBoss ? 68.0 : 28.0
            if drones[idx].x < margin {
                drones[idx].x = margin
                drones[idx].vx = abs(drones[idx].vx)
            } else if drones[idx].x > Self.arenaWidth - margin {
                drones[idx].x = Self.arenaWidth - margin
                drones[idx].vx = -abs(drones[idx].vx)
            }
            let hitR = drones[idx].isBoss ? 40.0 : 18.0
            for bIdx in bolts.indices.reversed() where bolts[bIdx].friendly {
                let dx = bolts[bIdx].x - drones[idx].x
                let dy = bolts[bIdx].y - drones[idx].y
                if hypot(dx, dy) < hitR + 5 {
                    bolts.remove(at: bIdx)
                    drones[idx].hp -= 1
                    break
                }
            }
        }

        // Update sparks
        for idx in sparks.indices.reversed() {
            sparks[idx].x += sparks[idx].vx * dt
            sparks[idx].y += sparks[idx].vy * dt
            sparks[idx].life -= dt
            if sparks[idx].life <= 0 {
                sparks.remove(at: idx)
            }
        }

        collectDestroyedEntities()

        if asteroids.isEmpty && drones.isEmpty {
            score += 500 * wave
            recordLiveScore()
            spawnWave(wave + 1)
        }
    }

    private func collectDestroyedEntities() {
        for idx in asteroids.indices.reversed() where asteroids[idx].hp <= 0 {
            let rock = asteroids.remove(at: idx)
            combo = min(8, combo + 1)
            comboTimer = 3.2
            score += 100 * combo
            novaCharge = min(100, novaCharge + 10)
            spawnSparks(atX: rock.x, y: rock.y, color: Color(red: 0.96, green: 0.62, blue: 0.04), count: 8)
            recordLiveScore()
        }
        for idx in drones.indices.reversed() where drones[idx].hp <= 0 {
            let d = drones.remove(at: idx)
            combo = min(8, combo + 1)
            comboTimer = 3.5
            score += (d.isBoss ? 1500 : 220) * combo
            novaCharge = min(100, novaCharge + (d.isBoss ? 40 : 15))
            spawnSparks(atX: d.x, y: d.y, color: Color(red: 1.0, green: 0.36, blue: 0.48), count: d.isBoss ? 20 : 10)
            recordLiveScore()
        }
    }

    private func spawnSparks(atX x: Double, y: Double, color: Color, count: Int) {
        for i in 0..<count {
            let angle = (Double.pi * 2.0 * Double(i)) / Double(max(1, count))
            let spd = 65.0 + Double((i * 29) % 90)
            sparks.append(StarSpark(
                id: UUID(),
                x: x,
                y: y,
                vx: cos(angle) * spd,
                vy: sin(angle) * spd,
                life: 0.55,
                color: color
            ))
        }
    }

    private func recordLiveScore() {
        guard score > 0 else { return }
        if let idx = leaderboard.firstIndex(where: { $0.isCurrentPilot }) {
            leaderboard[idx].score = max(leaderboard[idx].score, score)
            leaderboard[idx].sector = activeMission.rawValue
        } else {
            leaderboard.append(LeaderboardRecord(
                id: UUID(),
                pilot: "YOU (SWIFTUI)",
                sector: activeMission.rawValue,
                score: score,
                isCurrentPilot: true
            ))
        }
    }

    private func spawnWave(_ nextWave: Int) {
        wave = nextWave
        let rockCount = activeMission == .asteroids ? 7 + nextWave : 4 + nextWave
        var nextRocks: [StarAsteroid] = []
        let xSpan = Int(Self.arenaWidth) - 160
        for i in 0..<rockCount {
            let rx = 80.0 + Double((i * 137) % xSpan)
            let ry = 72.0 + Double((i * 53) % 140)
            let sign = i % 2 == 0 ? 1.0 : -1.0
            let rvx = sign * (28.0 + Double(i % 3) * 14.0)
            let rvy = 18.0 + Double(i % 3) * 10.0
            let rad = 18.0 + Double((i * 7) % 14)
            nextRocks.append(StarAsteroid(
                id: UUID(),
                x: rx,
                y: ry,
                vx: rvx,
                vy: rvy,
                radius: rad,
                rotation: Double(i) * 0.7,
                hp: 2
            ))
        }
        asteroids = nextRocks
        var nextDrones: [StarDrone] = []
        if activeMission == .dreadnought || nextWave % 3 == 0 {
            nextDrones.append(StarDrone(
                id: UUID(),
                x: Self.arenaWidth / 2,
                y: 98,
                vx: 72,
                isBoss: true,
                hp: 24 + nextWave * 4,
                maxHp: 24 + nextWave * 4,
                phase: 0
            ))
        }
        let scoutCount = activeMission == .dreadnought ? 2 : min(6, 2 + nextWave)
        for i in 0..<scoutCount {
            nextDrones.append(StarDrone(
                id: UUID(),
                x: 110.0 + Double((i * 160) % Int(Self.arenaWidth - 220)),
                y: 88.0 + Double(i % 2) * 56.0,
                vx: (i % 2 == 0 ? 68.0 : -68.0),
                isBoss: false,
                hp: 3,
                maxHp: 3,
                phase: Double(i) * 1.1
            ))
        }
        drones = nextDrones
    }
}
