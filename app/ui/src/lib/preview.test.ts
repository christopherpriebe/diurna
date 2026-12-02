import { describe, expect, it } from "vitest";
import type { QuickReading } from "./api";
import { MIN_BOX_PX } from "./layout";
import { layoutPreview, readingCoversDay } from "./preview";

const days = ["2026-10-12", "2026-10-13", "2026-10-14"];
const reading = (extra: Partial<QuickReading> = {}): QuickReading => ({
  type_id: "core/event",
  title: "Gym",
  date: "2026-10-13",
  start_min: 18 * 60,
  dur_min: 60,
  ...extra,
});

describe("layoutPreview", () => {
  it("is empty without a reading", () => {
    expect(layoutPreview(days, null).size).toBe(0);
  });

  it("places the reading in its own column, 36px per hour from midnight", () => {
    const out = layoutPreview(days, reading());
    expect([...out.keys()]).toEqual(["2026-10-13"]);
    const p = out.get("2026-10-13");
    expect(p?.box.top).toBe(18 * 36);
    expect(p?.box.height).toBe(36);
    expect(p?.start).toBe(18 * 60);
    expect(p?.title).toBe("Gym");
  });

  it("is empty when the date is not shown", () => {
    expect(layoutPreview(days, reading({ date: "2026-10-20" })).size).toBe(0);
  });

  it("continues into the next column past midnight", () => {
    const out = layoutPreview(days, reading({ start_min: 23 * 60, dur_min: 480 }));
    expect([...out.keys()]).toEqual(["2026-10-13", "2026-10-14"]);
    expect(out.get("2026-10-14")?.box.top).toBe(0);
    expect(out.get("2026-10-14")?.box.height).toBe(7 * 36); // until 7:00
  });

  it("keeps a very short reading clickable-sized", () => {
    expect(layoutPreview(days, reading({ dur_min: 5 })).get("2026-10-13")?.box.height).toBe(MIN_BOX_PX);
  });
});

describe("readingCoversDay", () => {
  const night: QuickReading = { type_id: "core-sleep/night", title: "Sleep", date: "2026-10-12", start_min: 1560, dur_min: 480 };

  it("is true for the reading's own date", () => {
    expect(readingCoversDay(night, "2026-10-12")).toBe(true);
  });

  it("is true for a later day that its span runs into, and no further", () => {
    expect(readingCoversDay(night, "2026-10-13")).toBe(true);
    expect(readingCoversDay(night, "2026-10-14")).toBe(false);
  });

  it("is false for an earlier day, and for the next day after a reading that ends at midnight", () => {
    expect(readingCoversDay(night, "2026-10-11")).toBe(false);
    expect(readingCoversDay({ ...night, start_min: 1380, dur_min: 60 }, "2026-10-13")).toBe(false);
  });
});
