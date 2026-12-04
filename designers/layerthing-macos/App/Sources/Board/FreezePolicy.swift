import Foundation

/// Which canvases keep a live renderer and which freeze to their last picture (docs/SCOPE.md: canvases
/// off screen or drawn small freeze to a snapshot, and few web views stay alive). Pure, so tests can pin it.
///
/// A canvas is wanted while it shows in the view at least `smallSide` points on its long side, or is
/// selected, or asked for (a screenshot). It needs a picture when it has never shown one, or something it
/// shows changed while it was frozen. Live slots go, in order, to:
///
/// 1. wanted canvases that need a picture, so nothing on screen stays blank or out of date;
/// 2. wanted canvases already live, so canvases on screen don't swap in and out as the view moves;
/// 3. the other wanted canvases;
/// 4. canvases off screen that need a picture, with one web slot kept back for them while any wait, so
///    every canvas loads once and reports a real status even when the screen is full of canvases;
/// 5. canvases that stopped being wanted less than `linger` seconds ago, the most recent first, so a
///    pan back or a zoom passing through small sizes doesn't reload them.
///
/// Within a group the larger on screen comes first. Web canvases fill at most `webCap` slots, and at most
/// `wakeBudget` frozen web canvases wake at once (each one starts a page load and a web process); Metal
/// canvases are cheap to keep and take no slot.
enum FreezePolicy {
    /// Long side, in view points, below which a canvas on screen is too small to be worth a live renderer.
    static let smallSide: CGFloat = 64
    /// Live web views at once. Each costs about 48 MB (a WebContent process) on the synthetic board,
    /// measured 2026-12-01; 12 keeps web canvases near 600 MB whatever the board's size.
    static let webCap = 12
    /// Frozen web canvases that may be waking (loading, before their first frame) at once.
    static let wakeBudget = 3
    /// Seconds a canvas stays live after it stopped being wanted.
    static let linger: TimeInterval = 5

    struct Candidate: Equatable {
        var id: String
        var isWeb: Bool
        var isLive: Bool
        /// Live, but its page hasn't shown a frame since it woke.
        var isWaking = false
        /// Shows in the view and large enough, selected, or asked for.
        var wanted: Bool
        /// Never showed a picture, or changed while frozen.
        var needsPicture: Bool
        /// How much it matters within its group: selected and asked-for canvases first, then by area on screen.
        var weight: Double
        /// When it stopped being wanted, if it isn't.
        var unwantedSince: TimeInterval?
    }

    struct Plan: Equatable {
        var live: Set<String>
        /// When to look again: the earliest time a lingering canvas runs out of time, or soon when a
        /// canvas waits for a wake slot.
        var nextCheck: TimeInterval?
    }

    static func plan(_ candidates: [Candidate], now: TimeInterval, webCap: Int = webCap, wakeBudget: Int = wakeBudget,
                     linger: TimeInterval = linger) -> Plan {
        var live: Set<String> = []
        var webSlots = webCap
        var wakeSlots = wakeBudget - candidates.filter { $0.isWeb && $0.isLive && $0.isWaking }.count
        var nextCheck: TimeInterval?
        func due(_ t: TimeInterval) { nextCheck = min(nextCheck ?? t, t) }
        let offScreen = candidates.filter { !$0.wanted && $0.needsPicture }
            .sorted { ($0.isLive ? 1 : 0, $1.id) > ($1.isLive ? 1 : 0, $0.id) }
        func take(_ c: Candidate, keepingBack reserve: Int = 0) -> Bool {
            if !c.isWeb { live.insert(c.id); return true }
            guard webSlots > reserve else { return false }
            if !c.isLive {
                guard wakeSlots > 0 else { due(now + 1); return false }
                wakeSlots -= 1
            }
            webSlots -= 1
            live.insert(c.id)
            return true
        }
        let heaviest: (Candidate, Candidate) -> Bool = { ($0.weight, $1.id) > ($1.weight, $0.id) }
        let wanted = candidates.filter(\.wanted)
        for c in wanted.filter(\.needsPicture).sorted(by: heaviest) { _ = take(c) }
        let reserve = offScreen.contains(where: \.isWeb) ? 1 : 0
        for c in wanted.filter({ !$0.needsPicture && $0.isLive }).sorted(by: heaviest) { _ = take(c, keepingBack: reserve) }
        for c in wanted.filter({ !$0.needsPicture && !$0.isLive }).sorted(by: heaviest) { _ = take(c, keepingBack: reserve) }
        for c in offScreen { _ = take(c) }
        let lingering = candidates
            .filter { $0.isLive && !$0.wanted && !$0.needsPicture }
            .filter { now - ($0.unwantedSince ?? now) < linger }
            .sorted { ($0.unwantedSince ?? now, $1.id) > ($1.unwantedSince ?? now, $0.id) }
        for c in lingering where take(c) { due((c.unwantedSince ?? now) + linger) }
        return Plan(live: live, nextCheck: nextCheck)
    }
}
