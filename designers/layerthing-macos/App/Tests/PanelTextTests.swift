import Foundation
import Testing

/// How the dial panel and the sidebar name sizes, web pages, colours and choice options.
@MainActor
struct PanelTextTests {
    @Test func presetSizesShowARatioOrAName() {
        #expect(PanelText.shortSize(width: 1080, height: 1350) == "4:5")
        #expect(PanelText.shortSize(width: 1200, height: 630) == "Link Preview")
        #expect(PanelText.shortSize(width: 750, height: 1334) == "iPhone SE")
        #expect(PanelText.shortSize(width: 1000, height: 700) == nil)
    }

    @Test func webPagesShowHostAndPort() {
        #expect(PanelText.hostAndPort("http://localhost:5173/play/") == "localhost:5173")
        #expect(PanelText.hostAndPort("https://example.com/a?b=c") == "example.com")
        #expect(PanelText.hostAndPort("file:///tmp/a.html") == nil)
        #expect(PanelText.hostAndPort("not a url") == nil)
    }

    @Test func hexTextBecomesCanonicalLowercase() {
        #expect(PanelText.canonicalHex("#1D3FBB") == "#1d3fbb")
        #expect(PanelText.canonicalHex("1d3fbb") == "#1d3fbb")
        #expect(PanelText.canonicalHex(" #FF48B0CC ") == "#ff48b0cc")
    }

    @Test func badHexTextIsRefused() {
        #expect(PanelText.canonicalHex("#fff") == nil)
        #expect(PanelText.canonicalHex("+1d3fbb") == nil)
        #expect(PanelText.canonicalHex("#1d3fbg") == nil)
        #expect(PanelText.canonicalHex("##1d3fbb") == nil)
        #expect(PanelText.canonicalHex("") == nil)
    }

    @Test func coloursGetPlainNames() {
        #expect(PanelText.colorName("#1d3fbb") == "Blue")
        #expect(PanelText.colorName("#ff48b0") == "Pink")
        #expect(PanelText.colorName("#00a95c") == "Green")
        #expect(PanelText.colorName("#ff0000") == "Red")
        #expect(PanelText.colorName("#ffd400") == "Yellow")
        #expect(PanelText.colorName("#0b3d1a") == "Dark green")
        #expect(PanelText.colorName("#8b4513") == "Brown")
        #expect(PanelText.colorName("#000000") == "Black")
        #expect(PanelText.colorName("#ffffff") == "White")
        #expect(PanelText.colorName("#808080") == "Gray")
        #expect(PanelText.colorName("#d0d0d0") == "Light gray")
        #expect(PanelText.colorName("#1d3fbbcc") == "Blue")
        #expect(PanelText.colorName("nope") == nil)
    }

    @Test func segmentsForFourOptionsOrFewer() {
        #expect(!PanelText.usesSegments(0))
        #expect(PanelText.usesSegments(1))
        #expect(PanelText.usesSegments(4))
        #expect(!PanelText.usesSegments(5))
    }

    @Test func optionsReadAsLabels() {
        #expect(PanelText.optionLabel("blue_noise") == "Blue noise")
        #expect(PanelText.optionLabel("sun") == "Sun")
    }
}
