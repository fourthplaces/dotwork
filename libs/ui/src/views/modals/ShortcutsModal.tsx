import { Modal } from '../../primitives/Modal.tsx';
import { KitText } from '../../studio-ui.dotproj/pc/kit-atoms.pc.tsx';
import { ShortcutRow } from '../../studio-ui.dotproj/pc/modals.pc.tsx';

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
            <KitText role="micro" tone="faint" root={{ style: { textTransform: 'uppercase', letterSpacing: '0.06em' } }}>
              {category}
            </KitText>
            <div className="dw-shortcuts-list">
              {items.map((item) => (
                <ShortcutRow
                  key={item.id}
                  contextual={item.activeInContext === false}
                  label={item.label}
                  when={item.whenLabel ?? null}
                  shortcut={item.displayShortcut}
                />
              ))}
            </div>
          </div>
        ))}
      </div>
    </Modal>
  );
}
