import type { ModalName } from './state.ts';

export type ModalsEvent =
  | { type: 'ui/modalOpened'; modal: ModalName }
  | { type: 'ui/modalClosed'; modal: ModalName };
