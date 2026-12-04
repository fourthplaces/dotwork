export type Notice = {
  kind: 'error' | 'info';
  text: string;
};

export type StoreState = {
  hydrated: boolean;
  pending: Record<string, { what: string; label?: string }>;
  notice: Notice | null;
};

export const initialStoreState: StoreState = {
  hydrated: false,
  pending: {},
  notice: null,
};
