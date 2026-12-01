export type SubscribableStore<T> = {
  readonly getSnapshot: () => T;
  readonly setState: (updater: (prev: T) => T) => void;
  readonly subscribe: (listener: () => void) => () => void;
};

export function createSubscribableStore<T>(initial: T): SubscribableStore<T> {
  let state = initial;
  const listeners = new Set<() => void>();
  return {
    getSnapshot: () => state,
    setState(updater) {
      const next = updater(state);
      if (Object.is(next, state)) return;
      state = next;
      for (const listener of listeners) {
        listener();
      }
    },
    subscribe(listener) {
      listeners.add(listener);
      return () => {
        listeners.delete(listener);
      };
    },
  };
}
