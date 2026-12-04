import type { Box, Transform } from '@dotwork/stage-protocol';

export type SelectableProps = {
  label: string;
  box: Box;
  transform: Transform;
  variant: 'selected' | 'hover';
};

export function Selectable({ label, box, transform, variant }: SelectableProps) {
  const screenLeft = box.x * transform.z + transform.x;
  const screenTop = box.y * transform.z + transform.y;
  const screenWidth = Math.max(24, box.width * transform.z);
  const screenHeight = Math.max(24, box.height * transform.z);

  const cls = variant === 'hover' ? 'dw-selectable dw-selectable--hover' : 'dw-selectable';

  return (
    <div
      className={cls}
      data-testid={variant === 'selected' ? 'selected-frame' : 'hover-frame'}
      style={{
        left: `${screenLeft}px`,
        top: `${screenTop}px`,
        width: `${screenWidth}px`,
        height: `${screenHeight}px`,
      }}
    >
      <span className="dw-selectable-chip">{label}</span>
    </div>
  );
}
