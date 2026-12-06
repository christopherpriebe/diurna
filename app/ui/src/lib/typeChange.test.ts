import { describe, expect, it } from "vitest";
import { typeChangedMessage } from "./typeChange";

const done = { item_id: "i", date: "2026-10-12", unlinked_todos: 0, filed_date: null, undo_step: null };

describe("typeChangedMessage", () => {
  it("names the new type", () => {
    expect(typeChangedMessage("Event", false, done)).toBe("Changed to Event");
  });

  it("adds where a night was filed", () => {
    expect(typeChangedMessage("Sleep", true, { ...done, filed_date: "2026-10-12", undo_step: null })).toBe("Changed to Sleep · filed under Mon 12");
  });

  it("says moved, not filed, when the item left the night frame", () => {
    expect(typeChangedMessage("Event", false, { ...done, filed_date: "2026-10-12", undo_step: null })).toBe("Changed to Event · moved to Mon 12");
  });

  it("counts the todos that went back to the pool", () => {
    expect(typeChangedMessage("Event", false, { ...done, unlinked_todos: 1 })).toBe("Changed to Event · 1 todo back in the pool");
    expect(typeChangedMessage("Event", false, { ...done, unlinked_todos: 2 })).toBe("Changed to Event · 2 todos back in the pool");
  });

  it("joins all three", () => {
    expect(typeChangedMessage("Sleep", true, { ...done, unlinked_todos: 2, filed_date: "2026-10-12", undo_step: null })).toBe(
      "Changed to Sleep · filed under Mon 12 · 2 todos back in the pool",
    );
  });
});
