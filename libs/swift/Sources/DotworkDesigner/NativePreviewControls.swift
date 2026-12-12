import SwiftUI

/// Stage preview frame: `auto` fills the stage; device presets size the actual stage viewport.
public enum NativePreviewDevice: String, CaseIterable, Identifiable, Sendable {
    case auto
    case desktop
    case tablet
    case phone

    public var id: String { rawValue }

    public var title: String {
        switch self {
        case .auto: return "Auto"
        case .desktop: return "Desktop"
        case .tablet: return "Tablet"
        case .phone: return "Phone"
        }
    }

    public var systemImage: String {
        switch self {
        case .auto: return "arrow.up.left.and.arrow.down.right"
        case .desktop: return "desktopcomputer"
        case .tablet: return "ipad"
        case .phone: return "iphone"
        }
    }

    /// Logical stage size in points (`nil` = fill).
    public var size: CGSize? {
        switch self {
        case .auto: return nil
        case .desktop: return CGSize(width: 1280, height: 800)
        case .tablet: return CGSize(width: 834, height: 1112)
        case .phone: return CGSize(width: 390, height: 844)
        }
    }
}

/// Design (editing gestures) vs Interact (events pass through to content; `NativeCanvasInput.interact`).
public enum NativePreviewMode: String, CaseIterable, Identifiable, Sendable {
    case design
    case interact

    public var id: String { rawValue }
    public var title: String { self == .design ? "Design" : "Interact" }
}

/// Host-presentation state shared by the view and the app menu (preview framing + shell sheets).
/// Document / workspace state stays in `NativeStudioState`; this holds no side effects.
@MainActor
public final class NativeShellPresentation: ObservableObject {
    @Published public var device: NativePreviewDevice = .auto
    @Published public var mode: NativePreviewMode = .design
    @Published public var projectPanelOpen = false
    @Published public var shortcutsOpen = false

    public init() {}
}

// MARK: - Compact preview menu (top bar)

struct NativePreviewMenu: View {
    @ObservedObject var shell: NativeShellPresentation

    var body: some View {
        Menu {
            Picker("Viewport", selection: $shell.device) {
                ForEach(NativePreviewDevice.allCases) { device in
                    Label(device.title, systemImage: device.systemImage).tag(device)
                }
            }
            Picker("Mode", selection: $shell.mode) {
                ForEach(NativePreviewMode.allCases) { mode in
                    Text(mode.title).tag(mode)
                }
            }
        } label: {
            KitIconButton(tone: shell.mode == .interact || shell.device != .auto ? .active : .ghost, size: .pill) {
                Image(systemName: shell.device.systemImage).accessibilityHidden(true)
            }
        }
        .menuStyle(.borderlessButton)
        .menuIndicator(.hidden)
        .fixedSize()
        .help("Preview: \(shell.device.title) · \(shell.mode.title)")
        .accessibilityLabel("Preview")
        .accessibilityValue("\(shell.device.title), \(shell.mode.title)")
    }
}

/// Sizes the real stage to the preview device (centered, clipped); `auto` passes through.
struct NativePreviewFrame: ViewModifier {
    let device: NativePreviewDevice

    func body(content: Content) -> some View {
        if let size = device.size {
            GeometryReader { proxy in
                let scale = min(1, proxy.size.width / size.width, proxy.size.height / size.height)
                content
                    .frame(width: size.width * scale, height: size.height * scale)
                    .clipped()
                    .frame(width: proxy.size.width, height: proxy.size.height)
            }
        } else {
            content
        }
    }
}

// MARK: - Keyboard shortcuts sheet (lists the live command catalog)

struct NativeShortcutsSheet: View {
    let state: NativeStudioState
    let dispatch: @MainActor (NativeStudioEvent) -> Void
    let dismiss: @MainActor () -> Void

    private var commands: [NativeQuickFindEntry] {
        state.quickFindCatalog.filter { $0.kind == "command" }
    }

    var body: some View {
        KitModal(
            size: .md,
            title: {
                KitText(role: .body, tone: .primary, weight: .semibold) { Text("Keyboard Shortcuts") }
            },
            close: {
                Button { dismiss() } label: {
                    KitIconButton(tone: .ghost, size: .xs) {
                        Image(systemName: "xmark").accessibilityHidden(true)
                    }
                }
                .buttonStyle(.plain)
                .keyboardShortcut(.cancelAction)
                .accessibilityLabel("Close")
            },
            footerLeft: {
                KitText(role: .small, tone: .muted) { Text("\(commands.count) commands") }
            },
            footerRight: { EmptyView() }
        ) {
            ScrollView {
                LazyVStack(alignment: .leading, spacing: 0) {
                    ForEach(commands) { entry in
                        Button {
                            dismiss()
                            dispatch(.executeQuickFindEntry(entry.id))
                        } label: {
                            KitMenuItem(
                                icon: { EmptyView() },
                                label: { Text(entry.name).lineLimit(1) },
                                trailing: {
                                    if let shortcut = entry.subtitle {
                                        KitKbd { Text(shortcut) }
                                    }
                                }
                            )
                            .contentShape(Rectangle())
                        }
                        .buttonStyle(.plain)
                        .accessibilityLabel(entry.name)
                        .accessibilityValue(entry.subtitle ?? "")
                    }
                }
            }
        }
    }
}

// MARK: - Authoring feedback banner (`state.pcAuthoringFeedback`)

struct NativeAuthoringFeedbackBanner: View {
    let feedback: NativePcAuthoringFeedback
    let dispatch: @MainActor (NativeStudioEvent) -> Void

    var body: some View {
        KitFloatingPill {
            KitBadge(tone: .warn, icon: { EmptyView() }) { Text("EDIT REFUSED") }
            KitText(role: .small, tone: .primary) {
                Text(feedback.message).lineLimit(2)
            }
            Button { dispatch(.pcFeedbackDismissed) } label: {
                KitIconButton(tone: .ghost, size: .xs) {
                    Image(systemName: "xmark").accessibilityHidden(true)
                }
            }
            .buttonStyle(.plain)
            .accessibilityLabel("Dismiss")
        }
        .accessibilityElement(children: .contain)
        .accessibilityLabel("Authoring feedback: \(feedback.message)")
        .id(feedback.id)
    }
}
