import Foundation

/// Which canvases keep a live renderer and which freeze to their last picture.
///
/// In order: canvases that are wanted (on screen and large enough, selected, or held) and still need a
/// picture; wanted ones already live; wanted ones frozen; unwanted ones that need a picture; and unwanted
/// live ones still lingering. Metal canvases are cheap and have no cap. Web views are capped, with one slot
/// kept back for an unwanted canvas that has never shown a picture, and only a few pages wake at once.
enum FreezePolicy {
    /// A canvas smaller than this on screen (its longer side, in points) isn't worth a live renderer.
    static let smallSide: CGFloat = 64
    /// How long a canvas nobody wants stays live before it freezes.
    static let linger: TimeInterval = 5
    /// Live web views at most, unless the settings say otherwise.
    static let webCap = 12
    /// Frozen pages that may start loading at once.
    static let wakeBudget = 3

    struct Candidate: Equatable {
        var id: String
        var isWeb: Bool
        var isLive: Bool
        /// Made live again and still loading: it holds a wake slot.
        var isWaking: Bool = false
        var wanted: Bool
        var needsPicture: Bool
        /// Larger first: the area on screen, with the selected or held canvas far ahead.
        var weight: Double
        var unwantedSince: TimeInterval?
    }

    struct Plan: Equatable {
        /// Canvases to keep or make live, in the order they were chosen.
        var live: [String]
        /// When to decide again (a lingering canvas runs out, or a deferred page may wake), if ever.
        var nextCheck: TimeInterval?
    }

    private enum Rank: Int {
        case wantedBlank, wantedLive, wantedFrozen, unwantedBlank, lingering
    }

    static func plan(_ candidates: [Candidate], now: TimeInterval, webCap: Int = webCap, wakeBudget: Int = wakeBudget,
                     linger: TimeInterval = linger) -> Plan {
        func rank(_ c: Candidate) -> Rank? {
            if c.wanted {
                if c.needsPicture { return .wantedBlank }
                return c.isLive ? .wantedLive : .wantedFrozen
            }
            if c.needsPicture { return .unwantedBlank }
            if c.isLive, let since = c.unwantedSince, now < since + linger { return .lingering }
            if c.isLive, c.unwantedSince == nil { return .lingering }
            return nil
        }

        let ranked: [(Candidate, Rank)] = candidates.compactMap { c in rank(c).map { (c, $0) } }
        let ordered = ranked.sorted { a, b in
            if a.1 != b.1 { return a.1.rawValue < b.1.rawValue }
            if a.0.isLive != b.0.isLive { return a.0.isLive }
            if a.0.weight != b.0.weight { return a.0.weight > b.0.weight }
            if a.1 == .lingering {
                let x = a.0.unwantedSince ?? .infinity, y = b.0.unwantedSince ?? .infinity
                if x != y { return x > y }
            }
            return a.0.id < b.0.id
        }

        // One slot waits for an unwanted page that has never shown a picture.
        let reserve = ranked.contains { $0.0.isWeb && $0.1 == .unwantedBlank } ? 1 : 0
        var webLive = 0
        var waking = candidates.filter { $0.isWeb && $0.isWaking && $0.isLive }.count
        var live: [String] = []
        var deadlines: [TimeInterval] = []
        var deferred = false

        for (c, r) in ordered {
            if c.isWeb {
                let limit = r == .unwantedBlank || r == .lingering ? webCap : webCap - reserve
                guard webLive < limit else { continue }
                if !c.isLive {
                    guard waking < max(1, wakeBudget) else {
                        deferred = true
                        continue
                    }
                    waking += 1
                }
                webLive += 1
            }
            live.append(c.id)
            if r == .lingering, let since = c.unwantedSince { deadlines.append(since + linger) }
        }
        if deferred { deadlines.append(now + 1) }
        return Plan(live: live, nextCheck: deadlines.min())
    }
}
