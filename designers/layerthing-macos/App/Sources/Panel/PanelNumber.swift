import Foundation

/// Number maths for the dial panel's fields: reading what was typed, showing a value, and stepping it
/// with the arrow keys.
enum PanelNumber {
    /// A typed number. A plain "0.5" reads the same in every locale; anything else goes through the
    /// locale's own format ("0,5", "1,000"). Nil when it isn't a finite number.
    static func parse(_ text: String, locale: Locale = .current) -> Double? {
        let text = text.trimmingCharacters(in: .whitespaces).replacingOccurrences(of: "\u{2212}", with: "-")
        guard !text.isEmpty else { return nil }
        if let n = Double(text), n.isFinite { return n }
        if let n = try? Double(text, format: .number.locale(locale)), n.isFinite { return n }
        return nil
    }

    /// Decimals to show: whole numbers when the step is whole, as many decimals as the step has
    /// (up to 4), and without a step as many as the range's span needs.
    static func fractionDigits(step: Double?, span: Double) -> Int {
        if let step, step > 0 {
            var digits = 0
            var scaled = step
            while digits < 4, abs(scaled.rounded() - scaled) > 1e-9 {
                scaled *= 10
                digits += 1
            }
            return digits
        }
        return span >= 100 ? 0 : span >= 10 ? 1 : span >= 1 ? 2 : 3
    }

    /// The value as the field shows it, with no grouping and never "-0".
    static func format(_ n: Double, digits: Int, locale: Locale = .current) -> String {
        (n == 0 ? 0 : n).formatted(.number.precision(.fractionLength(digits)).grouping(.never).locale(locale))
    }

    /// One arrow-key step: the dial's step, else one unit of the last decimal shown.
    static func stepSize(step: Double?, digits: Int) -> Double {
        if let step, step > 0 { return step }
        return pow(10, -Double(digits))
    }

    /// `value` moved `steps` grid points up (positive) or down (negative). The grid runs from `origin`
    /// in steps of `size`. A value between grid points counts its nearest one in that direction as the
    /// first step.
    static func stepped(_ value: Double, by steps: Int, size: Double, origin: Double = 0) -> Double {
        guard steps != 0, size > 0, value.isFinite else { return value }
        let x = (value - origin) / size
        let k = (steps > 0 ? (x + 1e-9).rounded(.down) : (x - 1e-9).rounded(.up)) + Double(steps)
        return tidy(origin + k * size)
    }

    /// Drop float noise from arithmetic: 0.30000000000000004 becomes 0.3.
    static func tidy(_ n: Double) -> Double {
        guard n.isFinite, abs(n) < 1e9 else { return n }
        return (n * 1e9).rounded() / 1e9
    }
}
