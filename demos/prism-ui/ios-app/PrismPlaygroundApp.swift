import SwiftUI

@main
struct PrismPlaygroundIOSApp: App {
    init() {
        FabricFont.registerAll()
    }

    var body: some Scene {
        WindowGroup {
            DotworkPreviewRoot()
        }
    }
}
