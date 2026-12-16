export type ModalName = 'doodle' | 'newProject' | 'quickFind';

export type ModalsState = {
  doodle: boolean;
  newProject: boolean;
  quickFind: boolean;
  quickFindInitialQuery: string;
};

export const initialModalsState: ModalsState = {
  doodle: false,
  newProject: false,
  quickFind: false,
  quickFindInitialQuery: '',
};
