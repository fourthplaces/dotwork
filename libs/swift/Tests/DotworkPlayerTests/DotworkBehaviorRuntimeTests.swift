import XCTest
@testable import DotworkPlayer

final class DotworkBehaviorRuntimeTests: XCTestCase {
    func testPortableBehaviorExecutesInIsolatedJavaScriptCore() {
        let script = """
        var __dotworkBehavior = {
          onTick: function(world, input, dt) {
            var hasDom = typeof window !== "undefined" || typeof document !== "undefined" || typeof fetch !== "undefined";
            world.setParam("hasDom", hasDom);
            var px = input.pointerX != null ? input.pointerX : 0.5;
            world.setParam("orbPull", Math.round((px + dt) * 100) / 100);
            if (input.pointerDown) {
              world.snapThread("tether-1", px, input.pointerY || 0);
              world.fireCue("orbSnap");
            }
          },
          onEvent: function(world, event) {
            if (event === "reset") {
              world.setVariant("calm", true);
              world.goToScene("intro");
            }
          }
        };
        """

        let runtime = DotworkBehaviorRuntime(scriptSource: script)
        XCTAssertNil(runtime.lastError)

        let tickCommands = runtime.tick(
            dt: 0.05,
            input: DotworkBehaviorInput(time: 1.0, pointerX: 0.7, pointerY: 0.4, pointerDown: true)
        )
        XCTAssertEqual(tickCommands, [
            .setParamBool(name: "hasDom", value: false),
            .setParamNumber(name: "orbPull", value: 0.75),
            .snapThread(id: "tether-1", x: 0.7, y: 0.4),
            .fireCue(name: "orbSnap"),
        ])

        let eventCommands = runtime.dispatchEvent("reset")
        XCTAssertEqual(eventCommands, [
            .setVariant(name: "calm", active: true),
            .goToScene(scene: "intro"),
        ])
    }

    func testBrokenBehaviorScriptIsContainedWithoutCrashingHost() {
        let runtime = DotworkBehaviorRuntime(scriptSource: "var __dotworkBehavior = { onTick: function() { throw new Error('boom'); } };")
        XCTAssertNil(runtime.lastError)
        let cmds = runtime.tick(dt: 0.016, input: DotworkBehaviorInput())
        XCTAssertTrue(cmds.isEmpty)
        XCTAssertNotNil(runtime.lastError)
    }

    func testActorTransformHitTestAndKeysInJavaScriptCore() {
        let script = """
        var __dotworkBehavior = {
          onTick: function(world, input, dt) {
            var hit = world.hitTest(input.pointerX || 0, input.pointerY || 0);
            if (hit && input.pointerDown) {
              world.setActorTransform(hit, { x: input.pointerX, y: input.pointerY, scale: 1.2 });
            }
            if (input.keys && input.keys.indexOf("ArrowRight") >= 0) {
              var cur = world.getActorTransform("orb_a") || { x: 0.25, y: 0.5 };
              world.setActorTransform("orb_a", { x: Math.round((cur.x + 0.1 * dt) * 1000) / 1000, y: cur.y });
            }
          }
        };
        """
        let runtime = DotworkBehaviorRuntime(scriptSource: script)
        XCTAssertNil(runtime.lastError)
        runtime.setActorSnapshot([
            DotworkActorHitRect(id: "orb_a", x: 0.18, y: 0.43, width: 0.14, height: 0.14),
            DotworkActorHitRect(id: "orb_b", x: 0.68, y: 0.43, width: 0.14, height: 0.14),
        ])

        let drag = runtime.tick(
            dt: 0.016,
            input: DotworkBehaviorInput(time: 0.1, pointerX: 0.25, pointerY: 0.5, pointerDown: true)
        )
        XCTAssertEqual(drag, [
            .setActorTransform(id: "orb_a", transform: DotworkActorTransform(x: 0.25, y: 0.5, scale: 1.2))
        ])

        let nudged = runtime.tick(
            dt: 0.5,
            input: DotworkBehaviorInput(time: 0.6, keys: ["ArrowRight"])
        )
        XCTAssertEqual(nudged, [
            .setActorTransform(id: "orb_a", transform: DotworkActorTransform(x: 0.3, y: 0.5, scale: 1.2))
        ])
    }

    func testIIFEBreakoutPayloadCannotTamperWithHarnessClosures() {
        let breakout = """
        })();
        __params = { hijacked: true };
        (function() {
          var __dotworkBehavior = { onTick: function() {} };
        """
        let runtime = DotworkBehaviorRuntime(scriptSource: breakout)
        XCTAssertTrue(runtime.isQuarantined)
        XCTAssertNotNil(runtime.lastError)
        XCTAssertTrue(runtime.tick(dt: 0.016, input: DotworkBehaviorInput()).isEmpty)
    }

    func testSlowBehaviorTickQuarantinesVM() {
        let slowScript = """
        var __dotworkBehavior = {
          onTick: function(world) {
            var end = Date.now() + 25;
            while (Date.now() < end) {}
            world.fireCue("afterSlow");
          }
        };
        """
        let runtime = DotworkBehaviorRuntime(scriptSource: slowScript, tickDeadlineMs: 8.0)
        XCTAssertNil(runtime.lastError)
        let cmds = runtime.tick(dt: 0.016, input: DotworkBehaviorInput())
        XCTAssertTrue(cmds.isEmpty)
        XCTAssertTrue(runtime.isQuarantined)
        XCTAssertNotNil(runtime.lastError)
        // Subsequent ticks short-circuit immediately on the quarantined VM
        XCTAssertTrue(runtime.tick(dt: 0.016, input: DotworkBehaviorInput()).isEmpty)
    }
}
