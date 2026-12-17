import SwiftUI
import Observation

public enum DesignerAction {
  case selectNode, hoverNode, toggleFolder, filterChanged, sortToggled, deleteNode
  case startRename, renameInput, renameCommitted, renameCancelled
  case openAddStyle, addStylePropInput, addStyleValInput, addStyleSubmitted, addStyleCancelled
  case styleValueCommitted, removeStyle
}

public struct LayerRowModel: Identifiable {
  public let id: String
  public let kind: String
}

public struct InspectorRowModel: Identifiable {
  public let id: String
  public let kind: String
}

public struct UiViewModel {
  public var phase: String = "idle"
  public var statusText: String = ""
  public var selectedLabel: String = ""
  public var addingStyle: Bool = false
}

public struct DraftViewModel {
  public var filterQuery: String = ""
  public var renameDraft: String = ""
  public var newPropName: String = ""
  public var newPropValue: String = ""
}

public struct TreeViewModel {
  public var rows: [LayerRowModel] = []
}

public struct InspectorViewModel {
  public var rows: [InspectorRowModel] = []
}

public protocol RailMachineStore: AnyObject, Observable {
  var ui: UiViewModel { get }
  var draft: DraftViewModel { get }
  var tree: TreeViewModel { get }
  var inspector: InspectorViewModel { get }
  func send(_ action: DesignerAction)
  func canAccept(_ action: DesignerAction) -> Bool
}

public struct FolderRowView: View {
  let row: LayerRowModel
  public var body: some View { Text(row.id) }
}
public struct NodeRowView: View {
  let row: LayerRowModel
  public var body: some View { Text(row.id) }
}
public struct ComponentRowView: View {
  let row: LayerRowModel
  public var body: some View { Text(row.id) }
}
public struct SectionHeaderView: View {
  let row: InspectorRowModel
  public var body: some View { Text(row.id) }
}
public struct StyleDeclRowView: View {
  let row: InspectorRowModel
  public var body: some View { Text(row.id) }
}
public struct ProvenanceRowView: View {
  let row: InspectorRowModel
  public var body: some View { Text(row.id) }
}

public struct AddStyleFormView: View {
  let propNameIn: String
  let propValIn: String
  let onPropNameInInput: () -> Void
  let propNameInDisabled: Bool
  let onPropValInInput: () -> Void
  let propValInDisabled: Bool
  let onAddFormSubmit: () -> Void
  let addFormDisabled: Bool
  let onConfirmAddBtnPress: () -> Void
  let confirmAddBtnDisabled: Bool
  let onCancelAddBtnPress: () -> Void
  let cancelAddBtnDisabled: Bool
  public var body: some View { EmptyView() }
}

public struct DesignerWorkbenchView<LT: View, IR: View, AS: View>: View {
  let phase: String
  let statusText: String
  let selectedLabel: String
  let filterIn: String
  let renameIn: String
  @ViewBuilder let layerTree: () -> LT
  @ViewBuilder let inspectorRows: () -> IR
  @ViewBuilder let addStyleSlot: () -> AS
  let onFilterInInput: () -> Void
  let filterInDisabled: Bool
  let onRenameInInput: () -> Void
  let renameInDisabled: Bool
  let onRenameInCommit: () -> Void
  let onRenameInCancel: () -> Void
  let onSortBtnPress: () -> Void
  let sortBtnDisabled: Bool
  let onOpenAddStyleBtnPress: () -> Void
  let openAddStyleBtnDisabled: Bool
  public var body: some View { EmptyView() }
}
