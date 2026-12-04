export type ModalName = 'doodle' | 'newProject';

export type ModalsState = {
  doodle: boolean;
  newProject: boolean;
};

export const initialModalsState: ModalsState = {
  doodle: false,
  newProject: false,
};
