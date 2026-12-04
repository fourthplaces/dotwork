import SwiftUI

/// A text field that hands its text over on Return or when focus leaves, never per keystroke,
/// so a canvas doesn't redraw for every half-typed number. Escape puts the current value back, and so
/// does a change from elsewhere (the slider, Roll, Reset, Claude) while something is half-typed.
struct CommitField: View {
    let label: String
    /// The dial's current value as text. Shown whenever nothing is being typed.
    let value: String
    /// The Up and Down Arrow keys: called with the text to step from and how many steps to take
    /// (1 or -1, times 10 with Shift). Nil leaves the arrows to the field.
    var step: ((_ from: String, _ steps: Int) -> Void)?
    let commit: (String) -> Void

    /// What's been typed since the last commit. Nil shows `value`.
    @State private var draft: String?
    @FocusState private var focused: Bool

    var body: some View {
        // Only a real edit makes a draft, so focusing and leaving the field changes nothing, while
        // typing the very text it shows still commits it.
        TextField(label, text: Binding { draft ?? value } set: { if $0 != (draft ?? value) { draft = $0 } })
            .labelsHidden()
            .accessibilityLabel(label)
            .focused($focused)
            .onSubmit(apply)
            .onChange(of: focused) { _, isFocused in
                if !isFocused { apply() }
            }
            .onChange(of: value) { draft = nil }
            .onKeyPress(keys: [.upArrow, .downArrow]) { press in
                guard let step else { return .ignored }
                let from = draft ?? value
                draft = nil
                step(from, (press.key == .upArrow ? 1 : -1) * (press.modifiers.contains(.shift) ? 10 : 1))
                return .handled
            }
            .onExitCommand { draft = nil }
    }

    private func apply() {
        guard let typed = draft else { return }
        draft = nil
        commit(typed)
    }
}
