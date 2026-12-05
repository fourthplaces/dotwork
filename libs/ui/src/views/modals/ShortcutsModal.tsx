import { Modal } from '../../primitives/Modal.tsx';

export type ShortcutDisplayItem = {
  id: string;
  label: string;
  category: string;
  displayShortcut: string;
  whenLabel?: string;
  activeInContext?: boolean;
};

export type ShortcutsModalProps = {
  open: boolean;
  commands: ShortcutDisplayItem[];
  onClose: () => void;
};

export function ShortcutsModal(props: ShortcutsModalProps) {
  if (!props.open) return null;

  const byCategory = new Map<string, ShortcutDisplayItem[]>();
  for (const cmd of props.commands) {
    const list = byCategory.get(cmd.category) ?? [];
    list.push(cmd);
    byCategory.set(cmd.category, list);
  }

  return (
    <Modal title="Keyboard Shortcuts" onClose={props.onClose}>
      <div className="dw-shortcuts-grid" data-testid="shortcuts-modal-body">
        {Array.from(byCategory.entries()).map(([category, items]) => (
          <div key={category} className="dw-shortcuts-group">
            <div className="dw-shortcuts-group-title">{category}</div>
            <div className="dw-shortcuts-list">
              {items.map((item) => (
                <div
                  key={item.id}
                  className={`dw-shortcut-row${item.activeInContext === false ? ' dw-shortcut-row--contextual' : ''}`}
                >
                  <span className="dw-shortcut-label">
                    <span>{item.label}</span>
                    {item.whenLabel ? (
                      <span className="dw-shortcut-when">{item.whenLabel}</span>
                    ) : null}
                  </span>
                  <kbd className="dw-shortcut-kbd">{item.displayShortcut}</kbd>
                </div>
              ))}
            </div>
          </div>
        ))}
      </div>
    </Modal>
  );
}
