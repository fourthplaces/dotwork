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
        <span className="dw-multi-select-count">{items.length} items selected</span>
        <button type="button" className="dw-multi-select-clear" onClick={onClear}>
          Clear
        </button>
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
            {item.badge ? <span className="dw-multi-select-chip-badge">{item.badge}</span> : null}
            <button
              type="button"
              className="dw-multi-select-chip-remove"
              aria-label={`Remove ${item.label} from selection`}
              onClick={() => onRemoveItem(item.id)}
            >
              ×
            </button>
          </div>
        ))}
      </div>

      <div className="dw-multi-select-actions">
        {!hideChat ? (
          <button
            type="button"
            className="dw-multi-select-ai-btn"
            data-testid="multi-select-ask-ai"
            onClick={onAskAi}
          >
            Ask AI about these {items.length}
          </button>
        ) : null}

        {duplicateCount > 0 || deleteCount > 0 ? (
          <div className="dw-multi-select-batch-row">
            {duplicateCount > 0 && onDuplicate ? (
              <button
                type="button"
                className="dw-multi-select-btn"
                data-testid="multi-select-duplicate"
                onClick={onDuplicate}
              >
                Duplicate ({duplicateCount})
              </button>
            ) : null}
            {deleteCount > 0 && onDelete ? (
              <button
                type="button"
                className="dw-multi-select-btn dw-multi-select-btn--danger"
                data-testid="multi-select-delete"
                onClick={onDelete}
              >
                Delete ({deleteCount})
              </button>
            ) : null}
          </div>
        ) : null}

        <div className="dw-multi-select-hint">
          {skippedCount > 0
            ? `${skippedCount} read-only/slot item(s) excluded from batch edits. Click any chip to inspect individually.`
            : 'Shift-click canvas or layers to add/remove. Click a chip to solo-inspect.'}
        </div>
      </div>
    </div>
  );
}
