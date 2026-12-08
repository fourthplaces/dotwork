import Foundation
import JavaScriptCore

public struct DotworkActorTransform: Equatable, Sendable {
    public var x: Double?
    public var y: Double?
    public var z: Double?
    public var scale: Double?
    public var opacity: Double?

    public init(x: Double? = nil, y: Double? = nil, z: Double? = nil, scale: Double? = nil, opacity: Double? = nil) {
        self.x = x
        self.y = y
        self.z = z
        self.scale = scale
        self.opacity = opacity
    }
}

public struct DotworkActorHitRect: Equatable, Sendable {
    public var id: String
    public var x: Double
    public var y: Double
    public var width: Double
    public var height: Double

    public init(id: String, x: Double, y: Double, width: Double, height: Double) {
        self.id = id
        self.x = x
        self.y = y
        self.width = width
        self.height = height
    }
}

public struct DotworkBehaviorInput: Sendable {
    public var time: Double
    public var pointerX: Double?
    public var pointerY: Double?
    public var pointerDown: Bool
    public var scrollY: Double?
    public var viewportWidth: Double?
    public var viewportHeight: Double?
    public var keys: [String]

    public init(
        time: Double = 0,
        pointerX: Double? = nil,
        pointerY: Double? = nil,
        pointerDown: Bool = false,
        scrollY: Double? = nil,
        viewportWidth: Double? = nil,
        viewportHeight: Double? = nil,
        keys: [String] = []
    ) {
        self.time = time
        self.pointerX = pointerX
        self.pointerY = pointerY
        self.pointerDown = pointerDown
        self.scrollY = scrollY
        self.viewportWidth = viewportWidth
        self.viewportHeight = viewportHeight
        self.keys = keys
    }
}

public enum DotworkBehaviorCommand: Equatable, Sendable {
    case setParamNumber(name: String, value: Double)
    case setParamString(name: String, value: String)
    case setParamBool(name: String, value: Bool)
    case setVariant(name: String, active: Bool)
    case setHold(name: String, active: Bool)
    case fireCue(name: String)
    case snapThread(id: String, x: Double, y: Double)
    case goToScene(scene: String)
    case setActorTransform(id: String, transform: DotworkActorTransform)
}

/// Isolated Apple `JavaScriptCore` runtime for portable ES2020 `behavior.js` scripts bundled inside
/// `.dotwork` archives. Zero binary overhead, App Store Guideline 2.5.2 compliant, and never
/// instantiated unless the bundle contains `behavior.js`.
public final class DotworkBehaviorRuntime: @unchecked Sendable {
    private let lock = NSLock()
    private let serialQueue: DispatchQueue
    private let tickDeadlineMs: Double
    private var vm: JSVirtualMachine?
    private var context: JSContext?
    private var lastErrorMessage: String?
    private var quarantined: Bool = false

    public var lastError: String? {
        lock.lock()
        defer { lock.unlock() }
        return lastErrorMessage
    }

    public var isQuarantined: Bool {
        lock.lock()
        defer { lock.unlock() }
        return quarantined
    }

    public init(scriptSource: String, tickDeadlineMs: Double = 50.0) {
        self.serialQueue = DispatchQueue(label: "art.dotwork.behavior-runtime.\(UUID().uuidString)")
        self.tickDeadlineMs = max(5.0, tickDeadlineMs)
        self.lastErrorMessage = nil

        // Pure JS bridge inside the isolated JSContext: collects commands into plain JSON arrays
        // so crossing the JSC -> Swift boundary never leaks native host capabilities into scripts.
        let harness = """
        (function() {
          "use strict";
          var __params = Object.create(null);
          var __actors = [];
          var __transforms = Object.create(null);
          function __makeWorld(cmds) {
            return {
              setParam: function(name, value) {
                __params[String(name)] = value;
                cmds.push({ kind: "setParam", name: String(name), value: value });
              },
              setVariant: function(name, active) {
                cmds.push({ kind: "setVariant", name: String(name), active: Boolean(active) });
              },
              setHold: function(name, active) {
                cmds.push({ kind: "setHold", name: String(name), active: Boolean(active) });
              },
              fireCue: function(name) {
                cmds.push({ kind: "fireCue", name: String(name) });
              },
              snapThread: function(id, x, y) {
                cmds.push({ kind: "snapThread", id: String(id), x: Number(x || 0), y: Number(y || 0) });
              },
              goToScene: function(scene) {
                cmds.push({ kind: "goToScene", scene: String(scene) });
              },
              getParam: function(name) {
                return __params[String(name)];
              },
              setActorTransform: function(id, transform) {
                var key = String(id);
                var prev = __transforms[key] || {};
                var next = Object.assign({}, prev, transform || {});
                __transforms[key] = next;
                cmds.push({ kind: "setActorTransform", id: key, transform: next });
              },
              getActorTransform: function(id) {
                var cur = __transforms[String(id)];
                return cur ? Object.assign({}, cur) : undefined;
              },
              hitTest: function(x, y) {
                var px = Number(x || 0), py = Number(y || 0);
                for (var i = __actors.length - 1; i >= 0; i--) {
                  var r = __actors[i];
                  if (px >= r.x && px <= r.x + r.width && py >= r.y && py <= r.y + r.height) {
                    return r.id;
                  }
                }
                return null;
              },
              listActors: function() {
                return __actors.map(function(r) { return Object.assign({}, r); });
              }
            };
          }

          globalThis.__dwSetActors = function(actorsJson) {
            __actors = actorsJson ? JSON.parse(actorsJson) : [];
          };

          var __exports = null;
          globalThis.__dwLoadBehavior = function(rawSource) {
            var fn = new Function(
              "window",
              "document",
              "fetch",
              "XMLHttpRequest",
              "WebSocket",
              "'use strict';\\n" + String(rawSource || "") + "\\nif (typeof __dotworkBehavior !== 'undefined' && __dotworkBehavior) { return (__dotworkBehavior.onTick || __dotworkBehavior.onEvent) ? __dotworkBehavior : (__dotworkBehavior.default || __dotworkBehavior); }\\nreturn null;"
            );
            __exports = fn(undefined, undefined, undefined, undefined, undefined);
          };

          globalThis.__dwTick = function(dt, inputJson) {
            if (!__exports || typeof __exports.onTick !== "function") return "[]";
            var cmds = [];
            var input = JSON.parse(inputJson);
            __exports.onTick(__makeWorld(cmds), input, dt);
            return JSON.stringify(cmds);
          };

          globalThis.__dwEvent = function(eventName, payloadJson) {
            if (!__exports || typeof __exports.onEvent !== "function") return "[]";
            var cmds = [];
            var payload = payloadJson ? JSON.parse(payloadJson) : undefined;
            __exports.onEvent(__makeWorld(cmds), eventName, payload);
            return JSON.stringify(cmds);
          };
        })();
        """

        serialQueue.sync {
            let newVM = JSVirtualMachine()
            let ctx = JSContext(virtualMachine: newVM)
            ctx?.exceptionHandler = { [weak self] _, exception in
                guard let self else { return }
                let msg = exception?.toString() ?? "Unknown JavaScriptCore exception"
                self.quarantineOnQueue(reason: msg)
            }
            _ = ctx?.evaluateScript(harness)
            if !self.isQuarantined,
               let loadFn = ctx?.objectForKeyedSubscript("__dwLoadBehavior"),
               !loadFn.isUndefined {
                let t0 = CFAbsoluteTimeGetCurrent()
                _ = loadFn.call(withArguments: [scriptSource])
                let elapsedMs = (CFAbsoluteTimeGetCurrent() - t0) * 1000.0
                _ = ctx?.evaluateScript("delete globalThis.__dwLoadBehavior;")
                if !self.isQuarantined && elapsedMs > max(200.0, self.tickDeadlineMs * 4.0) {
                    self.quarantineOnQueue(reason: String(format: "Behavior init exceeded deadline (%.1f ms); VM quarantined.", elapsedMs))
                }
            }
            if !self.isQuarantined {
                self.vm = newVM
                self.context = ctx
            }
        }
    }

    private func quarantineOnQueue(reason: String) {
        lock.lock()
        quarantined = true
        lastErrorMessage = reason
        lock.unlock()
        context = nil
        vm = nil
    }

    public func setActorSnapshot(_ actors: [DotworkActorHitRect]) {
        if isQuarantined { return }
        let arr: [[String: Any]] = actors.map {
            ["id": $0.id, "x": $0.x, "y": $0.y, "width": $0.width, "height": $0.height]
        }
        guard let data = try? JSONSerialization.data(withJSONObject: arr),
              let jsonStr = String(data: data, encoding: .utf8) else {
            return
        }
        serialQueue.sync {
            guard !self.isQuarantined,
                  let fn = self.context?.objectForKeyedSubscript("__dwSetActors"),
                  !fn.isUndefined else {
                return
            }
            _ = fn.call(withArguments: [jsonStr])
        }
    }

    public func tick(dt: Double, input: DotworkBehaviorInput) -> [DotworkBehaviorCommand] {
        if isQuarantined { return [] }
        var dict: [String: Any] = [
            "time": input.time,
            "pointerDown": input.pointerDown,
            "keys": input.keys,
        ]
        if let px = input.pointerX { dict["pointerX"] = px }
        if let py = input.pointerY { dict["pointerY"] = py }
        if let sy = input.scrollY { dict["scrollY"] = sy }
        if let vw = input.viewportWidth { dict["viewportWidth"] = vw }
        if let vh = input.viewportHeight { dict["viewportHeight"] = vh }
        guard let jsonData = try? JSONSerialization.data(withJSONObject: dict),
              let jsonStr = String(data: jsonData, encoding: .utf8) else {
            return []
        }
        return serialQueue.sync {
            guard !self.isQuarantined,
                  let fn = self.context?.objectForKeyedSubscript("__dwTick"),
                  !fn.isUndefined else {
                return []
            }
            let t0 = CFAbsoluteTimeGetCurrent()
            let res = fn.call(withArguments: [dt, jsonStr])?.toString()
            let elapsedMs = (CFAbsoluteTimeGetCurrent() - t0) * 1000.0
            if self.isQuarantined { return [] }
            if elapsedMs > self.tickDeadlineMs {
                self.quarantineOnQueue(
                    reason: String(format: "Behavior tick exceeded deadline (%.1f ms > %.1f ms); VM quarantined.", elapsedMs, self.tickDeadlineMs)
                )
                return []
            }
            guard let resultStr = res else { return [] }
            return Self.parseCommands(json: resultStr)
        }
    }

    public func dispatchEvent(_ name: String, payloadJSON: String? = nil) -> [DotworkBehaviorCommand] {
        if isQuarantined { return [] }
        let arg2: Any = payloadJSON ?? NSNull()
        return serialQueue.sync {
            guard !self.isQuarantined,
                  let fn = self.context?.objectForKeyedSubscript("__dwEvent"),
                  !fn.isUndefined else {
                return []
            }
            let t0 = CFAbsoluteTimeGetCurrent()
            let res = fn.call(withArguments: [name, arg2])?.toString()
            let elapsedMs = (CFAbsoluteTimeGetCurrent() - t0) * 1000.0
            if self.isQuarantined { return [] }
            if elapsedMs > self.tickDeadlineMs {
                self.quarantineOnQueue(
                    reason: String(format: "Behavior event exceeded deadline (%.1f ms > %.1f ms); VM quarantined.", elapsedMs, self.tickDeadlineMs)
                )
                return []
            }
            guard let resultStr = res else { return [] }
            return Self.parseCommands(json: resultStr)
        }
    }

    private static func parseCommands(json: String) -> [DotworkBehaviorCommand] {
        guard let data = json.data(using: .utf8),
              let arr = try? JSONSerialization.jsonObject(with: data) as? [[String: Any]] else {
            return []
        }
        var out: [DotworkBehaviorCommand] = []
        out.reserveCapacity(arr.count)
        for item in arr {
            guard let kind = item["kind"] as? String else { continue }
            switch kind {
            case "setParam":
                guard let name = item["name"] as? String else { continue }
                if let val = item["value"] {
                    if let num = val as? NSNumber {
                        // Distinguish Bool from Double via CFBooleanGetTypeID
                        if CFGetTypeID(num) == CFBooleanGetTypeID() {
                            out.append(.setParamBool(name: name, value: num.boolValue))
                        } else {
                            out.append(.setParamNumber(name: name, value: num.doubleValue))
                        }
                    } else if let str = val as? String {
                        out.append(.setParamString(name: name, value: str))
                    }
                }
            case "setVariant":
                if let name = item["name"] as? String {
                    out.append(.setVariant(name: name, active: (item["active"] as? Bool) ?? false))
                }
            case "setHold":
                if let name = item["name"] as? String {
                    out.append(.setHold(name: name, active: (item["active"] as? Bool) ?? false))
                }
            case "fireCue":
                if let name = item["name"] as? String {
                    out.append(.fireCue(name: name))
                }
            case "snapThread":
                if let id = item["id"] as? String {
                    let x = (item["x"] as? Double) ?? 0
                    let y = (item["y"] as? Double) ?? 0
                    out.append(.snapThread(id: id, x: x, y: y))
                }
            case "goToScene":
                if let scene = item["scene"] as? String {
                    out.append(.goToScene(scene: scene))
                }
            case "setActorTransform":
                if let id = item["id"] as? String, let t = item["transform"] as? [String: Any] {
                    out.append(.setActorTransform(
                        id: id,
                        transform: DotworkActorTransform(
                            x: t["x"] as? Double,
                            y: t["y"] as? Double,
                            z: t["z"] as? Double,
                            scale: t["scale"] as? Double,
                            opacity: t["opacity"] as? Double
                        )
                    ))
                }
            default:
                continue
            }
        }
        return out
    }
}
