import { KitBadge, KitButton, KitText } from '../../studio-ui.dotproj/pc/kit-atoms.pc.tsx';
import { IconClose, IconSparkles } from '../../studio-ui.dotproj/pc/kit-icons.pc.tsx';

export interface MultiSelectionItem {
  id: string;
  label: string;
  badge?: string | null;
}

export interface MultiSelectionPanelProps {
  items: MultiSelectionItem[];
  hideChat?: boolean;
  duplicateCount: number;
  deleteCount: number;
  skippedCount: number;
  onClear: () => void;
  onSoloSelect: (id: string) => void;
  onRemoveItem: (id: string) => void;
  onAskAi: () => void;
  onDuplicate?: () => void;
  onDelete?: () => void;
}

export function MultiSelectionPanel({
  items,
  hideChat,
  duplicateCount,
  deleteCount,
  skippedCount,
  onClear,
  onSoloSelect,
  onRemoveItem,
  onAskAi,
  onDuplicate,
  onDelete,
}: MultiSelectionPanelProps) {
  return (
    <div className="dw-multi-select" data-testid="multi-selection-panel">
      <div className="dw-multi-select-head">
        <KitText role="caption" tone="primary" weight="semibold">
          {items.length} items selected
        </KitText>
        <KitButton tone="ghost" size="sm" root={{ onClick: onClear }}>
          Clear
        </KitButton>
      </div>

      <div className="dw-multi-select-chips">
        {items.map((item) => (
          <div key={item.id} className="dw-multi-select-chip">
            <button
              type="button"
              className="dw-multi-select-chip-label"
              title={`Solo select ${item.label}`}
              onClick={() => onSoloSelect(item.id)}
            >
              {item.label}
            </button>
            {item.badge ? <KitBadge tone="neutral">{item.badge}</KitBadge> : null}
            <button
              type="button"
              className="dw-multi-select-chip-remove"
              aria-label={`Remove ${item.label} from selection`}
              style={{ display: 'inline-flex', alignItems: 'center' }}
              onClick={() => onRemoveItem(item.id)}
            >
              <IconClose size="xs" />
            </button>
          </div>
        ))}
      </div>

      <div className="dw-multi-select-actions">
        {!hideChat ? (
          <KitButton
            tone="accent"
            size="sm"
            root={{
              'data-testid': 'multi-select-ask-ai',
              style: { width: '100%' },
              onClick: onAskAi,
            }}
            icon={<IconSparkles size="xs" />}
          >
            Ask AI about these {items.length}
          </KitButton>
        ) : null}

        {duplicateCount > 0 || deleteCount > 0 ? (
          <div className="dw-multi-select-batch-row">
            {duplicateCount > 0 && onDuplicate ? (
              <KitButton
                tone="subtle"
                size="sm"
                root={{
                  'data-testid': 'multi-select-duplicate',
                  style: { flex: 1 },
                  onClick: onDuplicate,
                }}
              >
                Duplicate ({duplicateCount})
              </KitButton>
            ) : null}
            {deleteCount > 0 && onDelete ? (
              <KitButton
                tone="danger"
                size="sm"
                root={{
                  'data-testid': 'multi-select-delete',
                  style: { flex: 1 },
                  onClick: onDelete,
                }}
              >
                Delete ({deleteCount})
              </KitButton>
            ) : null}
          </div>
        ) : null}

        <KitText role="small" tone="faint" root={{ style: { lineHeight: 1.4 } }}>
          {skippedCount > 0
            ? `${skippedCount} read-only/slot item(s) excluded from batch edits. Click any chip to inspect individually.`
            : 'Shift-click canvas or layers to add/remove. Click a chip to solo-inspect.'}
        </KitText>
      </div>
    </div>
  );
}
