import SwiftUI

/// LayerThing Player for iPhone and iPad: one bundled look, drawn natively with Metal.
@main
struct LayerThingPlayerApp: App {
    var body: some Scene {
        WindowGroup {
            PlayerScreen()
                .ignoresSafeArea()
                .preferredColorScheme(.dark)
                .statusBarHidden()
                .persistentSystemOverlays(.hidden)
        }
    }
}

private struct PlayerScreen: UIViewControllerRepresentable {
    func makeUIViewController(context: Context) -> PlayerViewController { PlayerViewController() }
    func updateUIViewController(_ controller: PlayerViewController, context: Context) {}
}
