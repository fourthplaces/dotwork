import Foundation
import SwiftUI

// MARK: - Actionable model (pure; mirrors Web `ProvenancePopover` / inspector `shared`)

/// Which content the single anchored property popover shows. Switching route never nests popovers.
enum NativePropertyPopoverRoute: Equatable, Sendable {
    case detail
    case bind
}

/// One provenance layer as shown in the detail popover (winning first).
struct NativePropertyLayerRow: Identifiable, Equatable, Sendable {
    let id: Int
    let value: String
    let origin: String
    let file: String?
    let variantCombo: [String]
    /// Only set when meaningful (`baseline`, i.e. not authored source).
    let fidelity: String?
    let tokenRef: String?
    let isWinning: Bool
    /// `nil` when `active`.
    let status: String?
}

extension CssPropertyInfo {
    /// Reset removes the declaration at this node / variant scope; only a local declaration is resettable.
    var canReset: Bool { isLocal }

    /// Unbind keeps the resolved literal; only a local token binding with a literal value qualifies.
    var unbindLiteral: PcExpr? {
        guard tokenRef != nil, isLocal else { return nil }
        return resolvedLiteral
    }

    var bindActionTitle: String { tokenRef == nil ? "Bind Token…" : "Change Token…" }

    /// `.help` text for the tinted label.
    func labelHelp(optionClickResets: Bool) -> String {
        canReset && optionClickResets ? "Click for details, Option-click to reset" : "Click for details"
    }

    static func layerRows(_ node: PcInspectedNodeSnapshot, property: String) -> [NativePropertyLayerRow] {
        guard let layers = node.propertyStacks[property]?.layers, !layers.isEmpty else { return [] }
        let winner = layers.lastIndex(where: \.isWinningCandidate)
        return layers.enumerated().reversed().map { index, layer in
            NativePropertyLayerRow(
                id: index,
                value: layer.displayValue,
                origin: originLabel(layer.originKind),
                file: layer.originFile,
                variantCombo: layer.variantCombo,
                fidelity: layer.fidelity == "authored" ? nil : layer.fidelity,
                tokenRef: layer.tokenRef,
                isWinning: index == winner,
                status: layer.statusKind == "active" ? nil : layer.statusKind
            )
        }
    }

    static func originLabel(_ kind: String) -> String {
        switch kind {
        case "baseStyle": return "Base style"
        case "variantStyle": return "Variant"
        case "override": return "Instance override"
        case "runtimeHostOverride": return "Host override"
        case "runtimeAnimated": return "Animated"
        case "mixin": return "Mixin"
        case "inheritedComponentStyle": return "Component"
        case "ancestorInherited": return "Inherited"
        case "slotAmbient": return "Slot"
        case "platformDefault": return "Platform default"
        default: return kind
        }
    }
}

// MARK: - Detail popover content

/// Live resolved value + layer stack + Bind/Change · Unbind · Reset. Opening never mutates.
struct NativePropertyDetail: View {
    let label: String
    let info: CssPropertyInfo
    let rows: [NativePropertyLayerRow]
    let activeVariants: [String]
    let onBind: @MainActor () -> Void
    let onUnbind: @MainActor (PcExpr) -> Void
    let onReset: @MainActor () -> Void
    let onOpenFile: @MainActor (String) -> Void
    let onPreviewVariant: @MainActor ([String]) -> Void
    let onClose: @MainActor () -> Void

    var body: some View {
        KitSidecar(
            title: { SectionTitle(text: label.uppercased()) },
            close: {
                ChromeIconButton(systemImage: "xmark", label: "Close \(label) details", size: .xs) { onClose() }
            },
            footer: { actions }
        ) {
            KitText(role: .mono, tone: .primary, weight: .semibold) {
                Text(info.resolved.isEmpty ? "—" : info.resolved)
                    .lineLimit(2)
                    .truncationMode(.middle)
                    .textSelection(.enabled)
            }
            .accessibilityLabel("\(info.property) resolves to \(info.resolved.isEmpty ? "nothing" : info.resolved)")
            if let ref = info.tokenRef {
                KitText(role: .caption, tone: .muted) { Text("Token \(ref)").lineLimit(1) }
            }
            if rows.isEmpty {
                KitText(role: .caption, tone: .muted) { Text("No declared layers") }
            } else {
                ScrollView {
                    VStack(alignment: .leading, spacing: 6) {
                        ForEach(rows) { layerRow($0) }
                    }
                }
                .frame(maxHeight: 220)
            }
        }
    }

    private func layerRow(_ row: NativePropertyLayerRow) -> some View {
        VStack(alignment: .leading, spacing: 2) {
            HStack(spacing: 4) {
                KitBadge(tone: row.isWinning ? .prop : .neutral, icon: { EmptyView() }) {
                    Text(row.isWinning ? "WINS" : (row.status ?? "overridden").uppercased())
                }
                KitText(role: .mono, tone: row.isWinning ? .primary : .muted) {
                    Text(row.value)
                        .strikethrough(!row.isWinning)
                        .lineLimit(1)
                        .truncationMode(.tail)
                }
            }
            KitText(role: .caption, tone: .muted) {
                Text(([row.origin] + [row.tokenRef, row.fidelity].compactMap { $0 }).joined(separator: " · "))
                    .lineLimit(1)
            }
            HStack(spacing: 4) {
                if let file = row.file {
                    plainButton(action: { onOpenFile(file) }, a11y: "Open \(file)") {
                        KitMenuItem(
                            icon: { KitGlyph(systemName: "doc.text", scale: .xs) },
                            label: { Text(file).lineLimit(1).truncationMode(.middle) },
                            trailing: { EmptyView() }
                        )
                    }
                }
                if !row.variantCombo.isEmpty, row.variantCombo != activeVariants {
                    plainButton(
                        action: { onPreviewVariant(row.variantCombo) },
                        a11y: "Preview variant \(row.variantCombo.joined(separator: " + "))"
                    ) {
                        KitMenuItem(
                            icon: { KitGlyph(systemName: "eye", scale: .xs) },
                            label: { Text(row.variantCombo.joined(separator: " + ")).lineLimit(1) },
                            trailing: { EmptyView() }
                        )
                    }
                }
            }
        }
        .accessibilityElement(children: .contain)
    }

    @ViewBuilder
    private var actions: some View {
        HStack(spacing: 6) {
            plainButton(action: onBind, a11y: info.bindActionTitle) {
                KitButton(tone: .accent, size: .xs, icon: { KitGlyph(systemName: "circle.hexagongrid", scale: .xs) }) {
                    Text(info.tokenRef == nil ? "Bind…" : "Change…").lineLimit(1).fixedSize()
                }
            }
            if let literal = info.unbindLiteral {
                plainButton(action: { onUnbind(literal) }, a11y: "Unbind, keep \(info.resolved)") {
                    KitButton(tone: .subtle, size: .xs, icon: { EmptyView() }) { Text("Unbind").lineLimit(1).fixedSize() }
                }
            }
            if info.canReset {
                plainButton(action: onReset, a11y: "Reset \(label)") {
                    KitButton(tone: .ghost, size: .xs, icon: { EmptyView() }) { Text("Reset").lineLimit(1).fixedSize() }
                }
            }
            Spacer(minLength: 0)
        }
        .padding(.horizontal, ThemeTokens.space4)
        .padding(.bottom, ThemeTokens.space4)
    }

    private func plainButton<L: View>(
        action: @escaping @MainActor () -> Void,
        a11y: String,
        @ViewBuilder label: () -> L
    ) -> some View {
        Button(action: action) { label().contentShape(Rectangle()) }
            .buttonStyle(.plain)
            .accessibilityLabel(a11y)
    }
}
