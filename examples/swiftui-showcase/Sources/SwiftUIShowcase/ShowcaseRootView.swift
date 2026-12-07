import SwiftUI

/// Minimal SwiftUI host view wrapping Paperclip-generated components from `dotwork build --target ios`.
public struct ShowcaseRootView: View {
    public init() {}

    public var body: some View {
        ShowcaseCard(
            title: "Dotwork SwiftUI Showcase",
            summary: "Generated from pc/showcase.pc and pc/tokens.pc via dotwork build --target ios."
        )
        .padding(16)
    }
}
