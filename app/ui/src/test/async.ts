/** A promise a test settles by hand, to hold an api call in flight. */
export interface Deferred<T> {
  promise: Promise<T>;
  resolve: (value: T) => void;
  reject: (error: unknown) => void;
}

/** Create a {@link Deferred}. */
export function deferred<T>(): Deferred<T> {
  let resolve!: (value: T) => void;
  let reject!: (error: unknown) => void;
  const promise = new Promise<T>((res, rej) => {
    resolve = res;
    reject = rej;
  });
  return { promise, resolve, reject };
}

/** How long {@link tick} waits by default: a few macrotask turns, so promise chains and zero-delay timers have run. */
export const SETTLE_MS = 20;

/** Wait for pending promise callbacks and short timers to run (for asserting that something did *not* happen). */
export const tick = (ms = SETTLE_MS) => new Promise((r) => setTimeout(r, ms));
