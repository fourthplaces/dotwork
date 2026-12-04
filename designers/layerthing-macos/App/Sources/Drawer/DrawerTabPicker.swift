import AppKit
import SwiftUI

/// The drawer's Graph | Activity | Log tabs: a segmented control of a set width with equal segments, so
/// the error count on Log never moves the other tabs. SwiftUI's segmented picker sizes itself to its
/// labels whatever frame it's given, so this is the AppKit control it wraps, sized here.
struct DrawerTabPicker: NSViewRepresentable {
    @Binding var selection: DrawerTab
    let tabs: [(tab: DrawerTab, title: String)]
    var width: CGFloat = 228

    func makeCoordinator() -> Coordinator { Coordinator(selection: $selection) }

    func makeNSView(context: Context) -> NSSegmentedControl {
        let control = NSSegmentedControl(labels: tabs.map(\.title), trackingMode: .selectOne,
                                         target: context.coordinator, action: #selector(Coordinator.changed(_:)))
        control.segmentDistribution = .fillEqually
        control.setAccessibilityLabel("Drawer")
        return control
    }

    func updateNSView(_ control: NSSegmentedControl, context: Context) {
        context.coordinator.selection = $selection
        context.coordinator.tabs = tabs.map(\.tab)
        let size = Self.controlSize(context.environment.controlSize)
        if control.controlSize != size {
            control.controlSize = size
            control.font = .systemFont(ofSize: NSFont.systemFontSize(for: size))
        }
        for (index, tab) in tabs.enumerated() where control.label(forSegment: index) != tab.title {
            control.setLabel(tab.title, forSegment: index)
        }
        let selected = tabs.firstIndex { $0.tab == selection } ?? -1
        if control.selectedSegment != selected { control.selectedSegment = selected }
    }

    func sizeThatFits(_ proposal: ProposedViewSize, nsView: NSSegmentedControl, context: Context) -> CGSize? {
        CGSize(width: width, height: nsView.intrinsicContentSize.height)
    }

    private static func controlSize(_ size: ControlSize) -> NSControl.ControlSize {
        switch size {
        case .mini: .mini
        case .small: .small
        case .regular: .regular
        case .large: .large
        case .extraLarge: .extraLarge
        @unknown default: .regular
        }
    }

    final class Coordinator: NSObject {
        var selection: Binding<DrawerTab>
        var tabs: [DrawerTab] = []

        init(selection: Binding<DrawerTab>) { self.selection = selection }

        @objc func changed(_ sender: NSSegmentedControl) {
            guard tabs.indices.contains(sender.selectedSegment) else { return }
            selection.wrappedValue = tabs[sender.selectedSegment]
        }
    }
}
