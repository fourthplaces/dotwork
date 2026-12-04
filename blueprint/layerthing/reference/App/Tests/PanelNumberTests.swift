import Foundation
import LayerThingEngine
import Testing

/// The dial panel's number fields: parsing what was typed, showing values, and arrow-key steps.
@MainActor
struct PanelNumberTests {
    let english = Locale(identifier: "en_US")
    let german = Locale(identifier: "de_DE")

    @Test func plainNumbersReadTheSameInEveryLocale() {
        #expect(PanelNumber.parse("0.5", locale: english) == 0.5)
        #expect(PanelNumber.parse("0.5", locale: german) == 0.5)
        #expect(PanelNumber.parse(" -2 ", locale: english) == -2)
        #expect(PanelNumber.parse("\u{2212}2", locale: english) == -2)
    }

    @Test func localeFormatsReadToo() {
        #expect(PanelNumber.parse("0,5", locale: german) == 0.5)
        #expect(PanelNumber.parse("1,000", locale: english) == 1000)
    }

    @Test func nonNumbersAreRefused() {
        #expect(PanelNumber.parse("", locale: english) == nil)
        #expect(PanelNumber.parse("abc", locale: english) == nil)
        #expect(PanelNumber.parse("inf", locale: english) == nil)
        #expect(PanelNumber.parse("nan", locale: english) == nil)
    }

    @Test func decimalsFollowTheStepThenTheRange() {
        #expect(PanelNumber.fractionDigits(step: 1, span: 1000) == 0)
        #expect(PanelNumber.fractionDigits(step: 0.01, span: 1) == 2)
        #expect(PanelNumber.fractionDigits(step: 0.25, span: 1) == 2)
        #expect(PanelNumber.fractionDigits(step: nil, span: 360) == 0)
        #expect(PanelNumber.fractionDigits(step: nil, span: 10) == 1)
        #expect(PanelNumber.fractionDigits(step: nil, span: 1) == 2)
        #expect(PanelNumber.fractionDigits(step: nil, span: 0.5) == 3)
    }

    @Test func formatShowsNoGroupingAndNoNegativeZero() {
        #expect(PanelNumber.format(1234.5, digits: 1, locale: english) == "1234.5")
        #expect(PanelNumber.format(-0.0, digits: 2, locale: english) == "0.00")
        #expect(PanelNumber.format(0.969176120748, digits: 2, locale: english) == "0.97")
    }

    @Test func arrowStepIsTheDialStepElseTheLastShownDecimal() {
        #expect(PanelNumber.stepSize(step: 5, digits: 0) == 5)
        #expect(PanelNumber.stepSize(step: nil, digits: 2) == 0.01)
        #expect(PanelNumber.stepSize(step: nil, digits: 0) == 1)
        #expect(PanelNumber.stepSize(step: 0, digits: 1) == 0.1)
    }

    @Test func steppingOnTheGridMovesWholeSteps() {
        #expect(PanelNumber.stepped(0.97, by: 1, size: 0.01) == 0.98)
        #expect(PanelNumber.stepped(0.97, by: -1, size: 0.01) == 0.96)
        #expect(PanelNumber.stepped(24, by: 10, size: 1, origin: 2) == 34)
        #expect(PanelNumber.stepped(0.2, by: 1, size: 0.1) == 0.3)
    }

    @Test func steppingOffTheGridLandsOnTheNextGridPoint() {
        #expect(PanelNumber.stepped(0.969176, by: 1, size: 0.01) == 0.97)
        #expect(PanelNumber.stepped(0.969176, by: -1, size: 0.01) == 0.96)
        #expect(PanelNumber.stepped(0.969176, by: 10, size: 0.01) == 1.06)
    }

    @Test func theGridStartsAtTheDialMinimum() {
        #expect(PanelNumber.stepped(0.05, by: 1, size: 0.1, origin: 0.05) == 0.15)
        #expect(PanelNumber.stepped(0.2, by: -1, size: 0.1, origin: 0.05) == 0.15)
    }

    @Test func stepsCarryNoFloatNoise() {
        var n = 0.0
        for _ in 0..<7 { n = PanelNumber.stepped(n, by: 1, size: 0.1) }
        #expect(n == 0.7)
        #expect(PanelNumber.tidy(0.1 + 0.2) == 0.3)
    }

    /// A burst of arrow presses is one undo step: the designer's quick sets to one dial share a step.
    @Test func aBurstOfStepsIsOneUndoStep() throws {
        let look = try JSONDecoder().decode(Look.self, from: Data("""
        { "format": "layerthing.look", "version": 1, "name": "T", "outputs": [], "dials": [ { "id": "a", "type": "number", "min": 0, "max": 1, "default": 0.5 } ] }
        """.utf8))
        let canvas = CanvasModel(spec: CanvasSpec(id: "c1", look: ".", size: [100, 100], position: [0, 0]), lookFolder: nil, look: look)
        let undo = UndoManager()
        undo.groupsByEvent = false
        canvas.undoManager = undo
        for _ in 0..<5 {
            let now = canvas.values["a"]?.number ?? 0.5
            canvas.set(["a": .number(PanelNumber.stepped(now, by: 1, size: 0.01))])
        }
        #expect(canvas.values["a"]?.number == 0.55)
        undo.undo()
        #expect(canvas.values["a"]?.number ?? 0.5 == 0.5)
        #expect(!undo.canUndo)
    }
}
