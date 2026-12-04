import SwiftUI

/// The app's two problem symbols: an error is a red `xmark.octagon.fill`, a warning a multicolour
/// `exclamationmark.triangle.fill`.
struct ProblemSymbol: View {
    enum Kind { case error, warning }

    let kind: Kind
    /// What VoiceOver says, such as "Page error". Defaults to "Error" or "Warning".
    var label: String?

    var body: some View {
        switch kind {
        case .error:
            Image(systemName: "xmark.octagon.fill")
                .foregroundStyle(.red)
                .accessibilityLabel(label ?? "Error")
        case .warning:
            Image(systemName: "exclamationmark.triangle.fill")
                .symbolRenderingMode(.multicolor)
                .accessibilityLabel(label ?? "Warning")
        }
    }
}
