import SwiftUI

/// An empty pane the way Apple's own inspectors show one: a short line of secondary text, centred,
/// with an optional hint and buttons. ContentUnavailableView's large symbol and title overwhelm a narrow
/// sidebar or inspector.
struct QuietEmpty<Actions: View>: View {
    let title: String
    var message: String?
    @ViewBuilder var actions: () -> Actions

    var body: some View {
        VStack(spacing: 6) {
            Text(title)
                .font(.title3)
                .foregroundStyle(.secondary)
            if let message {
                Text(message)
                    .font(.callout)
                    .foregroundStyle(.tertiary)
            }
            actions()
                .padding(.top, 4)
        }
        .multilineTextAlignment(.center)
        .padding()
        .frame(maxWidth: .infinity, maxHeight: .infinity)
        .accessibilityElement(children: .contain)
    }
}

extension QuietEmpty where Actions == EmptyView {
    init(_ title: String, message: String? = nil) {
        self.init(title: title, message: message) { EmptyView() }
    }
}
