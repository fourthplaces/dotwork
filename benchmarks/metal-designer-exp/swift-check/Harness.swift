import SwiftUI
import Observation

public enum DesignerEventKind {
  case selectNode, hoverNode, toggleFolder, filterChanged, sortToggled, deleteNode
  case startRename, renameInput, renameCommitted, renameCancelled
  case openAddStyle, addStylePropInput, addStyleValInput, addStyleSubmitted, addStyleCancelled
  case styleValueCommitted, removeStyle
}

public enum DesignerAction {
  case selectNode(id: String)
  case hoverNode(id: String)
  case toggleFolder(id: String)
  case filterChanged(value: String)
  case sortToggled
  case deleteNode(id: String)
  case startRename
  case renameInput(value: String)
  case renameCommitted(value: String)
  case renameCancelled
  case openAddStyle
  case addStylePropInput(value: String)
  case addStyleValInput(value: String)
  case addStyleSubmitted
  case addStyleCancelled
  case styleValueCommitted(id: String, value: String)
  case removeStyle(id: String)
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
  func canAccept(_ event: DesignerEventKind) -> Bool
}

public struct FolderRowView: View {
  let row: LayerRowModel
  let onToggled: () -> Void
  let onSelected: () -> Void
  let onDeleted: () -> Void
  public var body: some View { Text(row.id) }
}
public struct NodeRowView: View {
  let row: LayerRowModel
  let onSelected: () -> Void
  let onDeleted: () -> Void
  public var body: some View { Text(row.id) }
}
public struct ComponentRowView: View {
  let row: LayerRowModel
  let onSelected: () -> Void
  let onDeleted: () -> Void
  public var body: some View { Text(row.id) }
}
public struct SectionHeaderView: View {
  let row: InspectorRowModel
  public var body: some View { Text(row.id) }
}
public struct StyleDeclRowView: View {
  let row: InspectorRowModel
  let onValueCommitted: (String) -> Void
  let onRemoved: () -> Void
  public var body: some View { Text(row.id) }
}
public struct ProvenanceRowView: View {
  let row: InspectorRowModel
  public var body: some View { Text(row.id) }
}

public struct AddStyleFormView: View {
  let propName: String
  let propVal: String
  let onPropNameChanged: (String) -> Void
  let onPropValChanged: (String) -> Void
  let onSubmitted: () -> Void
  let onCancelled: () -> Void
  let cancelledDisabled: Bool
  let propNameChangedDisabled: Bool
  let propValChangedDisabled: Bool
  let submittedDisabled: Bool
  public var body: some View { EmptyView() }
}

public struct DesignerWorkbenchView<LT: View, IR: View, AS: View>: View {
  let phase: String
  let statusText: String
  let selectedLabel: String
  let filterQuery: String
  let renameDraft: String
  @ViewBuilder let layerTree: () -> LT
  @ViewBuilder let inspectorRows: () -> IR
  @ViewBuilder let addStyleSlot: () -> AS
  let onFilterChanged: (String) -> Void
  let onRenameInput: (String) -> Void
  let onRenameCommitted: (String) -> Void
  let onRenameCancelled: () -> Void
  let onSortRequested: () -> Void
  let onAddStyleOpened: () -> Void
  let addStyleOpenedDisabled: Bool
  let filterChangedDisabled: Bool
  let renameCancelledDisabled: Bool
  let renameCommittedDisabled: Bool
  let renameInputDisabled: Bool
  let sortRequestedDisabled: Bool
  public var body: some View { EmptyView() }
}
