/**
 * A stand-in for `window.matchMedia` that makes the window narrow or wide, for
 * tests of the narrow layout. Remove it again with {@link restoreMatchMedia}
 * in an `afterEach`.
 */

/**
 * Install a `matchMedia` whose queries all match `initial`. Returns a setter
 * that tells the listeners the window became narrow (`true`) or wide (`false`).
 */
export function mockNarrow(initial = true): (matches: boolean) => void {
  const listeners = new Set<(e: MediaQueryListEvent) => void>();
  window.matchMedia = ((query: string) =>
    ({
      matches: initial,
      media: query,
      addEventListener: (_: string, l: (e: MediaQueryListEvent) => void) => listeners.add(l),
      removeEventListener: (_: string, l: (e: MediaQueryListEvent) => void) => listeners.delete(l),
    }) as unknown as MediaQueryList) as typeof window.matchMedia;
  return (matches) => {
    for (const l of listeners) l({ matches } as MediaQueryListEvent);
  };
}

/** Remove the `matchMedia` that {@link mockNarrow} installed (jsdom has none). */
export function restoreMatchMedia(): void {
  delete (window as { matchMedia?: unknown }).matchMedia;
}
