import Foundation
import LayerThingEngine

/// How the dial panel and the sidebar name things: sizes, web pages, colours and choice options.
enum PanelText {
    /// A preset size as the sidebar shows it: the ratio for ratio presets ("4:5"), the name for the
    /// others ("iPhone SE"). Nil when the size isn't a preset.
    static func shortSize(width: Double, height: Double) -> String? {
        guard let preset = SizePreset.all.first(where: { $0.width == width && $0.height == height }) else { return nil }
        return preset.id.contains(":") ? preset.id : preset.label
    }

    /// A dial value as plain text for the pasteboard: the number, the hex colour, the seed, "true".
    static func plain(_ value: JSONValue) -> String {
        switch value {
        case .string(let s): s
        case .number(let n): PanelNumber.tidy(n) == PanelNumber.tidy(n).rounded() ? String(Int64(n.rounded())) : "\(PanelNumber.tidy(n))"
        case .bool(let b): b ? "true" : "false"
        default: ""
        }
    }

    /// "localhost:5173" for "http://localhost:5173/play/". Nil when the address has no host.
    static func hostAndPort(_ address: String) -> String? {
        guard let url = URL(string: address), let host = url.host(), !host.isEmpty else { return nil }
        return url.port.map { "\(host):\($0)" } ?? host
    }

    /// Choice dials and choice inputs with four options or fewer show segments; more get a pop-up menu.
    static func usesSegments(_ optionCount: Int) -> Bool { (1...4).contains(optionCount) }

    /// A choice option as the panel shows and reads it: "blue_noise" as "Blue noise".
    static func optionLabel(_ option: String) -> String { LabelText.fromID(option) }

    /// Typed colour text as canonical lowercase `#rrggbb` or `#rrggbbaa`. The `#` is optional; a sign,
    /// a short form or anything but hex digits gives nil.
    static func canonicalHex(_ text: String) -> String? {
        var digits = text.trimmingCharacters(in: .whitespaces)
        if digits.hasPrefix("#") { digits.removeFirst() }
        guard digits.count == 6 || digits.count == 8,
              digits.allSatisfy({ "0123456789abcdefABCDEF".contains($0) }) else { return nil }
        return "#" + digits.lowercased()
    }

    /// A plain name for a colour, so VoiceOver can say which swatch is which: "Blue", "Dark green",
    /// "Light gray". Nil when the text isn't a colour.
    static func colorName(_ hex: String) -> String? {
        guard let c = HexColor.parse(hex) else { return nil }
        let hi = max(c.r, c.g, c.b), lo = min(c.r, c.g, c.b)
        let lightness = (hi + lo) / 2
        let chroma = hi - lo
        let saturation = chroma == 0 ? 0 : chroma / (1 - abs(2 * lightness - 1))
        if lightness < 0.1 { return "Black" }
        if lightness > 0.95 { return "White" }
        if saturation < 0.15 || chroma < 0.06 {
            return lightness < 0.35 ? "Dark gray" : lightness > 0.7 ? "Light gray" : "Gray"
        }
        var hue: Double
        switch hi {
        case c.r: hue = 60 * ((c.g - c.b) / chroma)
        case c.g: hue = 60 * ((c.b - c.r) / chroma + 2)
        default: hue = 60 * ((c.r - c.g) / chroma + 4)
        }
        if hue < 0 { hue += 360 }
        let name: String
        switch hue {
        case ..<15: name = "red"
        case ..<40: name = lightness < 0.4 ? "brown" : "orange"
        case ..<65: name = "yellow"
        case ..<160: name = "green"
        case ..<195: name = "teal"
        case ..<250: name = "blue"
        case ..<290: name = "purple"
        case ..<345: name = "pink"
        default: name = "red"
        }
        if name == "brown" { return "Brown" }
        if lightness < 0.3 { return "Dark " + name }
        if lightness > 0.75 { return "Light " + name }
        return name.prefix(1).uppercased() + name.dropFirst()
    }
}

extension CanvasModel {
    /// The name the panel header and the sidebar show: a web page's host and port, else the title.
    var panelTitle: String { spec.url.flatMap(PanelText.hostAndPort) ?? title }

    /// Where the canvas comes from, as the help tag on that name: the look's folder or the page's address.
    var panelTitleHelp: String { lookFolder?.path ?? spec.url ?? title }
}
