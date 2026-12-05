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
}
