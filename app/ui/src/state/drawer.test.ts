import { createRoot, createSignal } from "solid-js";
import { describe, expect, it } from "vitest";
import { createDrawer } from "./drawer";

describe("createDrawer", () => {
  it("opens and closes in a narrow window", () => {
    createRoot((dispose) => {
      const drawer = createDrawer(() => true);
      expect(drawer.open()).toBe(false);
      drawer.show();
      expect(drawer.open()).toBe(true);
      drawer.show(); // opening twice keeps it open
      expect(drawer.open()).toBe(true);
      drawer.hide();
      expect(drawer.open()).toBe(false);
      dispose();
    });
  });

  it("is never open in a wide window", () => {
    createRoot((dispose) => {
      const drawer = createDrawer(() => false);
      drawer.show();
      expect(drawer.open()).toBe(false);
      dispose();
    });
  });

  it("stays closed when the window narrows again after being open while it grew wide", async () => {
    await createRoot(async (dispose) => {
      const [narrow, setNarrow] = createSignal(true);
      const drawer = createDrawer(narrow);
      drawer.show();
      setNarrow(false);
      await Promise.resolve();
      setNarrow(true);
      expect(drawer.open()).toBe(false);
      dispose();
    });
  });
});
