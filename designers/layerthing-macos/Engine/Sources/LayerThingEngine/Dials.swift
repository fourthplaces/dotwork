import Foundation

/// Dial maths shared by the app, the CLI and tests.
public enum Dials {
    /// The look's defaults with a canvas's overrides on top, every value clamped to its spec.
    public static func resolved(specs: [DialSpec], overrides: [String: JSONValue]?) -> [String: JSONValue] {
        var out: [String: JSONValue] = [:]
        for spec in specs {
            out[spec.id] = clamp(spec, overrides?[spec.id] ?? spec.default)
        }
        return out
    }

    /// Bring a value into the spec's type and range. Values that can't be used, such as the wrong
    /// type, a number that isn't finite, or a choice index out of range, fall back to the default.
    /// Never traps, whatever the value.
    public static func clamp(_ spec: DialSpec, _ value: JSONValue) -> JSONValue {
        clamped(spec, value) ?? clamped(spec, spec.default) ?? spec.default
    }

    /// The value in the spec's type and range, or nil when it can't be used.
    static func clamped(_ spec: DialSpec, _ value: JSONValue) -> JSONValue? {
        switch spec.type {
        case .number:
            guard var n = value.number ?? (value.bool.map { $0 ? 1 : 0 }), n.isFinite else { return nil }
            // Snap to the step first, then clamp, so the bounds always win.
            if let step = spec.step, step > 0, step.isFinite {
                let base = spec.min.flatMap { $0.isFinite ? $0 : nil } ?? 0
                n = base + ((n - base) / step).rounded() * step
            }
            if let lo = spec.min, lo.isFinite { n = Swift.max(lo, n) }
            if let hi = spec.max, hi.isFinite { n = Swift.min(hi, n) }
            if let step = spec.step, step > 0, step.isFinite {
                // Steps of 0.1 would otherwise leave values like 0.30000000000000004.
                let places = [step, spec.min ?? 0, spec.max ?? 0].map(decimals).max() ?? 0
                n = rounded(n, places: places)
            }
            return n.isFinite ? .number(n) : nil
        case .bool:
            if let b = value.bool { return .bool(b) }
            if let n = value.number, n.isFinite { return .bool(n != 0) }
            return nil
        case .color:
            return value.string.flatMap(HexColor.canonical).map(JSONValue.string)
        case .choice:
            let options = spec.options
            if let s = value.string {
                return options?.contains(s) ?? true ? .string(s) : nil
            }
            guard let options, let i = wholeNumber(value.number), i >= 0, i < Int64(options.count) else { return nil }
            return .string(options[Int(i)])
        case .seed:
            if let s = value.string { return .string(s) }
            return wholeNumber(value.number).map { .string(String($0)) }
        }
    }

    /// Why a value doesn't fit a dial's type, as a plain sentence, or nil when it does.
    /// Range doesn't count: in-type values out of range are clamped, not refused. A colour needs its
    /// leading `#` here, as the contract writes it, though `clamp` reads one without.
    public static func check(_ spec: DialSpec, _ value: JSONValue) -> String? {
        switch spec.type {
        case .number:
            return value.number?.isFinite == true ? nil : "\(spec.id) takes a number"
        case .bool:
            return value.bool != nil ? nil : "\(spec.id) takes true or false"
        case .color:
            let ok = value.string.map { $0.hasPrefix("#") && HexColor.canonical($0) != nil } ?? false
            return ok ? nil : "\(spec.id) takes \"#rrggbb\" or \"#rrggbbaa\""
        case .choice:
            let options = spec.options ?? []
            if let s = value.string, options.isEmpty || options.contains(s) { return nil }
            return options.isEmpty ? "\(spec.id) takes a word" : "\(spec.id) takes one of: \(options.joined(separator: ", "))"
        case .seed:
            return value.string != nil || wholeNumber(value.number) != nil ? nil : "\(spec.id) takes a word or a whole number"
        }
    }

    /// Only the values that differ from the defaults, for writing back to a board. Compares clamped
    /// values, so "#FF0000" against a default of "#ff0000" counts as the default.
    public static func overrides(specs: [DialSpec], values: [String: JSONValue]) -> [String: JSONValue] {
        var out: [String: JSONValue] = [:]
        for spec in specs {
            guard let value = values[spec.id], clamp(spec, value) != clamp(spec, spec.default) else { continue }
            out[spec.id] = value
        }
        return out
    }

    /// A finite number with no fraction that a Double holds exactly (within 2^53), as an integer.
    static func wholeNumber(_ n: Double?) -> Int64? {
        guard let n, n.isFinite, n == n.rounded(), Swift.abs(n) <= 9_007_199_254_740_992 else { return nil }
        return Int64(n)
    }

    /// Digits after the decimal point in the shortest way to write `x`: 0.05 is 2, 1e-05 is 5, 3 is 0.
    static func decimals(_ x: Double) -> Int {
        guard x.isFinite else { return 0 }
        let parts = "\(Swift.abs(x))".lowercased().split(separator: "e")
        let exponent = parts.count > 1 ? Int(parts[1]) ?? 0 : 0
        let fraction = parts[0].split(separator: ".").dropFirst().first.map { $0 == "0" ? 0 : $0.count } ?? 0
        return Swift.min(15, Swift.max(0, fraction - exponent))
    }

    /// `n` rounded to `places` decimals. Leaves numbers too large to carry that many decimals alone.
    static func rounded(_ n: Double, places: Int) -> Double {
        let scale = pow(10, Double(places))
        guard Swift.abs(n) * scale < 9_007_199_254_740_992 else { return n }
        return (n * scale).rounded() / scale
    }
}

public enum HexColor {
    /// `#rrggbb` or `#rrggbbaa` to 0-1 RGBA. The `#` may be left out; signs and other characters may not.
    public static func parse(_ hex: String) -> (r: Double, g: Double, b: Double, a: Double)? {
        guard let s = canonical(hex)?.dropFirst(), let v = UInt64(s, radix: 16) else { return nil }
        if s.count == 6 {
            return (Double((v >> 16) & 0xff) / 255, Double((v >> 8) & 0xff) / 255, Double(v & 0xff) / 255, 1)
        }
        return (Double((v >> 24) & 0xff) / 255, Double((v >> 16) & 0xff) / 255,
                Double((v >> 8) & 0xff) / 255, Double(v & 0xff) / 255)
    }

    /// The one way to write a colour: `#` then 6 or 8 lowercase hex digits. Nil when it isn't one.
    public static func canonical(_ hex: String) -> String? {
        var s = Substring(hex.trimmingCharacters(in: .whitespaces))
        if s.hasPrefix("#") { s = s.dropFirst() }
        let digits = s.unicodeScalars.allSatisfy { ("0"..."9").contains($0) || ("a"..."f").contains($0) || ("A"..."F").contains($0) }
        guard s.count == 6 || s.count == 8, digits else { return nil }
        return "#" + s.lowercased()
    }

    public static func hex(r: Double, g: Double, b: Double) -> String {
        func c(_ x: Double) -> Int { Int((Swift.max(0, Swift.min(1, x.isNaN ? 0 : x)) * 255).rounded()) }
        return String(format: "#%02x%02x%02x", c(r), c(g), c(b))
    }
}

extension Dials {
    /// New values for the given dials, landing in each dial's sweet spot. With `ids` nil that's every
    /// live, visible dial: rebake and hidden dials only roll when named. Locked dials keep their value.
    public static func roll<R: RandomNumberGenerator>(specs: [DialSpec], current: [String: JSONValue],
                                                      ids: [String]? = nil, locked: Set<String> = [],
                                                      using rng: inout R) -> [String: JSONValue] {
        var out = current
        for spec in specs where (ids?.contains(spec.id) ?? (spec.hidden != true && spec.isLive)) && !locked.contains(spec.id) {
            out[spec.id] = clamp(spec, rollOne(spec, using: &rng))
        }
        return out
    }

    /// One rolled value. Numbers with a step land on it (through `clamp`); numbers without one are
    /// rounded to 4 significant decimals of the dial's range, so 0 to 1 rolls to 0.0001.
    static func rollOne<R: RandomNumberGenerator>(_ spec: DialSpec, using rng: inout R) -> JSONValue {
        let sweet = spec.sweet ?? []
        switch spec.type {
        case .number:
            let lo = sweet.first?.number ?? spec.min ?? 0
            let hi = sweet.dropFirst().first?.number ?? spec.max ?? 1
            guard (hi - lo).isFinite else { return spec.default }
            if lo == hi { return .number(lo) }
            let n = Double.random(in: Swift.min(lo, hi)...Swift.max(lo, hi), using: &rng)
            if spec.step != nil { return .number(n) }
            var range = Swift.abs(hi - lo)
            if let a = spec.min, let b = spec.max, a.isFinite, b.isFinite, b > a { range = b - a }
            let places = Swift.max(0, Swift.min(15, 4 - Int(log10(range).rounded(.down))))
            return .number(rounded(n, places: places))
        case .bool:
            return .bool(Bool.random(using: &rng))
        case .color:
            if let pick = sweet.randomElement(using: &rng) { return pick }
            return .string(HexColor.hex(r: .random(in: 0...1, using: &rng), g: .random(in: 0...1, using: &rng),
                                     b: .random(in: 0...1, using: &rng)))
        case .choice:
            let pool = sweet.compactMap(\.string)
            if let pick = (pool.isEmpty ? spec.options ?? [] : pool).randomElement(using: &rng) { return .string(pick) }
            return spec.default
        case .seed:
            let letters = Array("abcdefghjkmnpqrstuvwxyz23456789")
            return .string(String((0..<6).map { _ in letters.randomElement(using: &rng)! }))
        }
    }
}
