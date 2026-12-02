import { createRoot } from "solid-js";
import { describe, expect, it } from "vitest";
import type { Entry } from "../lib/api";
import { deferred, tick } from "../test/async";
import { GD, fakeCollectionsApi, level } from "../test/collections";
import { createCollections } from "./collections";

describe("createCollections reads", () => {
  it("applies only the latest read of a collection, whatever order the answers arrive in", async () => {
    const first = deferred<Entry[]>();
    const second = deferred<Entry[]>();
    const answers = [first, second];
    const { api } = fakeCollectionsApi([]);
    api.listCollectionEntries = async () => answers.shift()?.promise ?? [];
    await createRoot(async (dispose) => {
      const collections = createCollections(api, () => [GD]);
      expect(collections.entries("gd/levels")).toBeUndefined(); // starts the first read
      const refreshed = collections.refresh(); // the second, after a write or an undo
      second.resolve([level("k1", "New")]);
      await refreshed;
      expect(collections.entries("gd/levels")?.map((e) => e.key)).toEqual(["k1"]);
      first.resolve([level("k0", "Old")]);
      await tick();
      expect(collections.entries("gd/levels")?.map((e) => e.key)).toEqual(["k1"]);
      dispose();
    });
  });

  it("drops the failure of an older read that a newer one has replaced", async () => {
    const first = deferred<Entry[]>();
    const second = deferred<Entry[]>();
    const answers = [first, second];
    const { api } = fakeCollectionsApi([]);
    api.listCollectionEntries = async () => answers.shift()?.promise ?? [];
    await createRoot(async (dispose) => {
      const collections = createCollections(api, () => [GD]);
      collections.entries("gd/levels");
      const refreshed = collections.refresh();
      second.resolve([level("k1", "New")]);
      await refreshed;
      first.reject(new Error("late failure"));
      await tick();
      expect(collections.loadError("gd/levels")).toBeNull();
      dispose();
    });
  });
});
