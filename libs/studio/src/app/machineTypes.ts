// Typed Studio runtime & event primitives backed 100% by Tinkertank `.machine` contexts.
// Zero Copy-on-Write store, zero legacy `createMachine`, zero legacy domain reducers.

export type BaseEvent = { readonly type: string };

export type Stamped<E extends BaseEvent = BaseEvent> = E & {
  readonly id: string;
  readonly at: string;
};

export type Dispatch<E extends BaseEvent = BaseEvent> = (event: E) => void;

export interface Machine<S, E extends BaseEvent> {
  readonly getState: () => S;
  readonly dispatch: Dispatch<E>;
  readonly subscribe: (listener: (state: S, event: Stamped<E> | null) => void) => () => void;
  readonly dispose: () => void;
}
