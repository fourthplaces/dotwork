import Foundation

/// The rules every dial value goes through: fitting a value to its dial, refusing a value of the wrong
/// type, the values worth saving, and rolls.
public enum Dials {
    /// Every declared dial's value: the override when it fits the dial, else the default, each fitted.
    public static func resolved(specs: [DialSpec], overrides: [String: JSONValue]?) -> [String: JSONValue] {
        var values: [String: JSONValue] = [:]
        for spec in specs {
            values[spec.id] = clamp(spec, overrides?[spec.id] ?? spec.default)
        }
        return values
    }

    /// The value as the dial shows it: a number snapped to its step and held in range, a colour in
    /// lowercase `#rrggbb(aa)`, a choice by name. A value that can't be read as the dial's type gives the
    /// default instead, and a default that can't be read either is returned untouched.
    public static func clamp(_ spec: DialSpec, _ value: JSONValue) -> JSONValue {
        clamped(spec, value) ?? clamped(spec, spec.default) ?? spec.default
    }

    /// The fitted value, or nil when `value` isn't the dial's type.
    static func clamped(_ spec: DialSpec, _ value: JSONValue) -> JSONValue? {
        switch spec.type {
        case .number:
            guard let n = value.number, n.isFinite else { return nil }
            return .number(fit(n, to: spec))
        case .color:
            guard let text = value.string, let hex = HexColor.canonical(text) else { return nil }
            return .string(hex)
        case .bool:
            switch value {
            case .bool(let flag): return .bool(flag)
            case .number(let n) where !n.isNaN: return .bool(n != 0)
            case .string("true"): return .bool(true)
            case .string("false"): return .bool(false)
            default: return nil
            }
        case .choice:
            let options = spec.options ?? []
            if let text = value.string { return options.contains(text) ? .string(text) : nil }
            if let n = value.number, let index = wholeNumber(n), index >= 0, index < Int64(options.count) {
                return .string(options[Int(index)])
            }
            return nil
        case .seed:
            if let text = value.string { return .string(text) }
            if let n = value.number, let whole = wholeNumber(n) { return .string(String(whole)) }
            return nil
        }
    }

    /// A finite number on the dial's grid and inside its range. The grid starts at `min` (or 0); after
    /// snapping, the result is rounded to the places the step and bounds are written with, so 0.1 steps
    /// never show 0.30000000000000004. A number with no step is only held in range.
    static func fit(_ n: Double, to spec: DialSpec) -> Double {
        let low = spec.min.flatMap { $0.isFinite ? $0 : nil }
        let high = spec.max.flatMap { $0.isFinite ? $0 : nil }
        var value = n
        var places: Int?
        if let step = spec.step, step.isFinite, step > 0 {
            let origin = low ?? 0
            let snapped = origin + ((value - origin) / step).rounded() * step
            if snapped.isFinite { value = snapped }
            places = Swift.max(decimals(step), decimals(low ?? 0), decimals(high ?? 0))
        }
        if let low, value < low { value = low }
        if let high, value > high { value = high }
        if let places { value = rounded(value, places: places) }
        return value == 0 ? 0 : value
    }

    /// The fewest decimal places that write `x` exactly (up to 15): 0.05 → 2, 1.5e-5 → 6, 250 → 0.
    static func decimals(_ x: Double) -> Int {
        guard x.isFinite else { return 0 }
        for places in 0...15 where rounded(x, places: places) == x { return places }
        return 15
    }

    /// `n` rounded half away from zero to `places` decimals. A number too large for that many places
    /// to mean anything comes back as it was.
    static func rounded(_ n: Double, places: Int) -> Double {
        let scale = pow(10, Double(places))
        guard Swift.abs(n) * scale < 9_007_199_254_740_992 else { return n }
        return (n * scale).rounded() / scale
    }

    /// A finite whole number a 64-bit integer holds exactly (at most 2^53 either way), else nil.
    static func wholeNumber(_ n: Double) -> Int64? {
        guard n.isFinite, n.rounded(.towardZero) == n, Swift.abs(n) <= 9_007_199_254_740_992 else { return nil }
        return Int64(n)
    }

    /// Why `value` can't go into the dial, or nil when it can. Out-of-range numbers are fine (they're
    /// clamped); a colour must be written with its `#`; a choice must be one of its options by name.
    public static func check(_ spec: DialSpec, _ value: JSONValue) -> String? {
        let id = spec.id
        switch spec.type {
        case .number:
            if let n = value.number, n.isFinite { return nil }
            return "\(id) takes a number"
        case .bool:
            return value.bool == nil ? "\(id) takes true or false" : nil
        case .color:
            if let text = value.string, text.trimmingCharacters(in: .whitespaces).hasPrefix("#"), HexColor.canonical(text) != nil {
                return nil
            }
            return "\(id) takes \"#rrggbb\" or \"#rrggbbaa\""
        case .choice:
            let options = spec.options ?? []
            if let text = value.string, options.contains(text) { return nil }
            return options.isEmpty ? "\(id) takes a word" : "\(id) takes one of: \(options.joined(separator: ", "))"
        case .seed:
            if value.string != nil { return nil }
            if let n = value.number, wholeNumber(n) != nil { return nil }
            return "\(id) takes a word or a whole number"
        }
    }

    /// The values worth writing to a board: each declared dial whose fitted value differs from its fitted
    /// default, plus values for ids the look doesn't declare (kept as they are, in case the dial returns).
    public static func overrides(specs: [DialSpec], values: [String: JSONValue]) -> [String: JSONValue] {
        var byID: [String: DialSpec] = [:]
        for spec in specs where byID[spec.id] == nil { byID[spec.id] = spec }
        var kept: [String: JSONValue] = [:]
        for (id, value) in values {
            guard let spec = byID[id] else {
                kept[id] = value
                continue
            }
            let shown = clamp(spec, value)
            if shown != clamp(spec, spec.default) { kept[id] = shown }
        }
        return kept
    }

    /// `current` with new values in the sweet spots. With no `ids`, every visible live dial rolls; named
    /// dials roll whatever their cost or visibility. Locked dials never roll.
    public static func roll<R: RandomNumberGenerator>(specs: [DialSpec], current: [String: JSONValue], ids: [String]? = nil,
                                                       locked: Set<String> = [], using rng: inout R) -> [String: JSONValue] {
        let named = ids.map { Set($0) }
        var values = current
        for spec in specs where !locked.contains(spec.id) {
            if let named {
                guard named.contains(spec.id) else { continue }
            } else if spec.hidden == true || !spec.isLive {
                continue
            }
            values[spec.id] = rollOne(spec, using: &rng)
        }
        return values
    }

    /// The same roll, with the locked ids as a list (as a board stores them).
    public static func roll<R: RandomNumberGenerator>(specs: [DialSpec], current: [String: JSONValue], ids: [String]? = nil,
                                                       locked: [String], using rng: inout R) -> [String: JSONValue] {
        roll(specs: specs, current: current, ids: ids, locked: Set(locked), using: &rng)
    }

    /// One new value for one dial.
    static func rollOne<R: RandomNumberGenerator>(_ spec: DialSpec, using rng: inout R) -> JSONValue {
        switch spec.type {
        case .number:
            let (low, high) = rollRange(spec)
            let raw = low < high ? Double.random(in: low...high, using: &rng) : low
            if let step = spec.step, step.isFinite, step > 0 { return clamp(spec, .number(raw)) }
            // Unstepped: four significant places across the dial's range, so 0–1 rolls 0.1234 and 0–100 rolls 12.34.
            let span = roundingSpan(spec, low, high)
            let places = Swift.min(15, Swift.max(0, 4 - Int(floor(log10(span)))))
            return clamp(spec, .number(rounded(raw, places: places)))
        case .color:
            let picks = (spec.sweet ?? []).compactMap { $0.string.flatMap(HexColor.canonical) }
            if let pick = picks.randomElement(using: &rng) { return .string(pick) }
            let rgb = UInt32.random(in: 0...0xFF_FFFF, using: &rng)
            return .string(String(format: "#%06x", rgb))
        case .bool:
            return .bool(Bool.random(using: &rng))
        case .choice:
            let options = spec.options ?? []
            let sweet = (spec.sweet ?? []).compactMap(\.string).filter { options.contains($0) }
            if let pick = (sweet.isEmpty ? options : sweet).randomElement(using: &rng) { return .string(pick) }
            return clamp(spec, spec.default)
        case .seed:
            let alphabet = Array("abcdefghjkmnpqrstuvwxyz23456789")
            var seed = ""
            for _ in 0..<6 { seed.append(alphabet[Int.random(in: 0..<alphabet.count, using: &rng)]) }
            return .string(seed)
        }
    }

    /// Where a number roll lands: the sweet spot, else the dial's range, else a unit beside whichever
    /// bound it has, else 0 to 1.
    private static func rollRange(_ spec: DialSpec) -> (Double, Double) {
        if let sweet = spec.sweet, sweet.count == 2, let a = sweet[0].number, let b = sweet[1].number,
           a.isFinite, b.isFinite, a <= b {
            return (a, b)
        }
        let low = spec.min.flatMap { $0.isFinite ? $0 : nil }
        let high = spec.max.flatMap { $0.isFinite ? $0 : nil }
        switch (low, high) {
        case let (low?, high?) where high > low: return (low, high)
        case let (low?, nil): return (low, low + 1)
        case let (nil, high?): return (high - 1, high)
        default: return (0, 1)
        }
    }

    private static func roundingSpan(_ spec: DialSpec, _ low: Double, _ high: Double) -> Double {
        if let min = spec.min, let max = spec.max, min.isFinite, max.isFinite, max > min { return max - min }
        return high > low ? high - low : 1
    }
}

/// `#rrggbb` and `#rrggbbaa` colours.
public enum HexColor {
    /// The colour's channels, 0 to 1, with alpha 1 when it has none. The `#` is optional here and
    /// surrounding spaces are ignored; signs and other characters are refused.
    public static func parse(_ text: String) -> (r: Double, g: Double, b: Double, a: Double)? {
        guard let bytes = bytes(text) else { return nil }
        return (Double(bytes[0]) / 255, Double(bytes[1]) / 255, Double(bytes[2]) / 255, Double(bytes[3]) / 255)
    }

    /// `#` and the digits in lowercase, keeping an alpha pair when there is one; nil when it isn't a colour.
    public static func canonical(_ text: String) -> String? {
        guard let body = digits(text) else { return nil }
        return "#" + body.lowercased()
    }

    /// `#rrggbb` from channels in 0 to 1. Out of range is held at the ends; NaN reads as 0.
    public static func hex(r: Double, g: Double, b: Double) -> String {
        String(format: "#%02x%02x%02x", byte(r), byte(g), byte(b))
    }

    /// A channel in 0 to 1 as 0 to 255, rounded half away from zero.
    static func byte(_ channel: Double) -> Int {
        guard !channel.isNaN else { return 0 }
        return Int((Swift.min(1, Swift.max(0, channel)) * 255).rounded())
    }

    /// The red, green, blue and alpha bytes, alpha 255 when the colour has none.
    static func bytes(_ text: String) -> [UInt8]? {
        guard let body = digits(text) else { return nil }
        let units = Array(body.utf8)
        var out: [UInt8] = []
        for pair in stride(from: 0, to: units.count, by: 2) {
            out.append(nibble(units[pair]) << 4 | nibble(units[pair + 1]))
        }
        if out.count == 3 { out.append(255) }
        return out
    }

    /// The six or eight hex digits, or nil.
    private static func digits(_ text: String) -> Substring? {
        var body = Substring(text.trimmingCharacters(in: .whitespaces))
        if body.hasPrefix("#") { body = body.dropFirst() }
        let count = body.utf8.count
        guard count == 6 || count == 8, body.utf8.allSatisfy(isHexDigit) else { return nil }
        return body
    }

    private static func isHexDigit(_ unit: UInt8) -> Bool {
        (48...57).contains(unit) || (65...70).contains(unit) || (97...102).contains(unit)
    }

    private static func nibble(_ unit: UInt8) -> UInt8 {
        switch unit {
        case 48...57: unit - 48
        case 65...70: unit - 55
        default: unit - 87
        }
    }
}
