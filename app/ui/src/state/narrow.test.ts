import { createRoot } from "solid-js";
import { afterEach, describe, expect, it, vi } from "vitest";
import { createNarrow } from "./narrow";

/** A controllable `matchMedia` that records the queries it was asked about. */
function mockMatchMedia(initial: boolean) {
  const listeners = new Set<(e: MediaQueryListEvent) => void>();
  const queries: string[] = [];
  let matches = initial;
  window.matchMedia = ((query: string) => {
    queries.push(query);
    return {
      get matches() {
        return matches;
      },
      media: query,
      addEventListener: (_: string, l: (e: MediaQueryListEvent) => void) => listeners.add(l),
      removeEventListener: (_: string, l: (e: MediaQueryListEvent) => void) => listeners.delete(l),
    } as unknown as MediaQueryList;
  }) as typeof window.matchMedia;
  return {
    queries,
    listeners,
    set(value: boolean) {
      matches = value;
      for (const l of listeners) l({ matches: value } as MediaQueryListEvent);
    },
  };
}

afterEach(() => {
  delete (window as { matchMedia?: unknown }).matchMedia;
});

describe("createNarrow", () => {
  it("queries 760px and follows changes", () => {
    const media = mockMatchMedia(true);
    createRoot((dispose) => {
      const narrow = createNarrow();
      expect(media.queries).toEqual(["(max-width: 760px)"]);
      expect(narrow()).toBe(true);
      media.set(false);
      expect(narrow()).toBe(false);
      media.set(true);
      expect(narrow()).toBe(true);
      dispose();
    });
  });

  it("stops listening on dispose", () => {
    const media = mockMatchMedia(false);
    createRoot((dispose) => {
      createNarrow();
      expect(media.listeners.size).toBe(1);
      dispose();
    });
    expect(media.listeners.size).toBe(0);
  });

  it("counts as wide without matchMedia", () => {
    vi.stubGlobal("matchMedia", undefined);
    createRoot((dispose) => {
      expect(createNarrow()()).toBe(false);
      dispose();
    });
    vi.unstubAllGlobals();
  });
});
