import Foundation
import Testing

/// Which canvases keep a live renderer and which freeze to their last picture.
struct FreezePolicyTests {
    private typealias C = FreezePolicy.Candidate

    private func web(_ id: String, live: Bool = true, waking: Bool = false, wanted: Bool = false, needsPicture: Bool = false,
                     weight: Double = 0, since: TimeInterval? = nil) -> C {
        C(id: id, isWeb: true, isLive: live, isWaking: waking, wanted: wanted, needsPicture: needsPicture, weight: weight,
          unwantedSince: since)
    }

    @Test func atMostTheCapOfWebViewsStayLiveLargestFirst() {
        let wanted = (0..<5).map { web("w\($0)", wanted: true, weight: Double($0)) }
        let plan = FreezePolicy.plan(wanted, now: 100, webCap: 3)
        #expect(plan.live == ["w4", "w3", "w2"])
    }

    @Test func metalCanvasesHaveNoCap() {
        let metal = (0..<5).map { C(id: "m\($0)", isWeb: false, isLive: true, wanted: true, needsPicture: false, weight: 1, unwantedSince: nil) }
        let plan = FreezePolicy.plan(metal + [web("w", wanted: true)], now: 100, webCap: 1)
        #expect(plan.live == ["m0", "m1", "m2", "m3", "m4", "w"])
    }

    @Test func aCanvasNobodyWantsLingersThenFreezes() {
        let leaving = web("a", since: 100)
        let early = FreezePolicy.plan([leaving], now: 102, linger: 5)
        #expect(early.live == ["a"])
        #expect(early.nextCheck == 105)
        let late = FreezePolicy.plan([leaving], now: 105.5, linger: 5)
        #expect(late.live.isEmpty)
        #expect(late.nextCheck == nil)
    }

    @Test func aFrozenCanvasNobodyWantsStaysFrozen() {
        #expect(FreezePolicy.plan([web("a", live: false, since: 104)], now: 105).live.isEmpty)
    }

    @Test func aNeededPictureComesAfterWhatIsWantedAndBeforeWhatLingers() {
        let candidates = [
            web("lingering", since: 99),
            web("stale", live: false, needsPicture: true),
            web("shown", wanted: true, weight: 10),
        ]
        #expect(FreezePolicy.plan(candidates, now: 100, webCap: 2).live == ["shown", "stale"])
        #expect(FreezePolicy.plan(candidates, now: 100, webCap: 3).live == ["shown", "stale", "lingering"])
    }

    @Test func theMostRecentlyWantedLingerFirst() {
        let candidates = [web("old", since: 96), web("new", since: 99)]
        let plan = FreezePolicy.plan(candidates, now: 100, webCap: 1, linger: 5)
        #expect(plan.live == ["new"])
        #expect(plan.nextCheck == 104)
    }

    @Test func equalWeightsBreakTiesTheSameWayEveryTime() {
        let candidates = ["c", "a", "b"].map { web($0, wanted: true, weight: 1) }
        #expect(FreezePolicy.plan(candidates, now: 0, webCap: 2).live == ["a", "b"])
        #expect(FreezePolicy.plan(candidates.reversed(), now: 0, webCap: 2).live == ["a", "b"])
    }

    @Test func canvasesOnScreenDontSwapAsTheViewMoves() {
        // A frozen canvas on screen that grew larger than a live one still waits for a free slot.
        let candidates = [web("live", wanted: true, weight: 1), web("frozen", live: false, wanted: true, weight: 9)]
        #expect(FreezePolicy.plan(candidates, now: 0, webCap: 1).live == ["live"])
    }

    @Test func aBlankCanvasOnScreenGetsASlotFirst() {
        let candidates = [web("live", wanted: true, weight: 9), web("blank", live: false, wanted: true, needsPicture: true, weight: 1)]
        #expect(FreezePolicy.plan(candidates, now: 0, webCap: 1).live == ["blank"])
    }

    @Test func onlyAFewPagesWakeAtOnce() {
        let blank = (0..<5).map { web("b\($0)", live: false, wanted: true, needsPicture: true, weight: Double(10 - $0)) }
        let plan = FreezePolicy.plan(blank, now: 50, webCap: 12, wakeBudget: 2)
        #expect(plan.live == ["b0", "b1"])
        #expect(plan.nextCheck == 51)
        // Pages still waking hold their wake slots.
        let waking = [web("w", waking: true, wanted: true, needsPicture: true)] + blank
        #expect(FreezePolicy.plan(waking, now: 50, webCap: 12, wakeBudget: 2).live == ["w", "b0"])
    }

    @Test func aCanvasOffScreenStillLoadsOnceWhenTheScreenIsFull() {
        let shown = (0..<3).map { web("s\($0)", wanted: true, weight: Double(3 - $0)) }
        let plan = FreezePolicy.plan(shown + [web("never", live: false, needsPicture: true)], now: 0, webCap: 3)
        #expect(plan.live == ["s0", "s1", "never"])
    }
}
