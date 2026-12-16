export type ModalName = 'doodle' | 'newProject' | 'quickFind' | 'shortcuts';

export type ModalsState = {
  doodle: boolean;
  newProject: boolean;
  quickFind: boolean;
  quickFindInitialQuery: string;
  shortcuts: boolean;
};

export const initialModalsState: ModalsState = {
  doodle: false,
  newProject: false,
  quickFind: false,
  quickFindInitialQuery: '',
  shortcuts: false,
};
