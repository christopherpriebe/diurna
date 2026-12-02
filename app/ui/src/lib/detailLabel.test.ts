import { describe, expect, it } from "vitest";
import { detailSubtitle, occurrenceKey } from "./detailLabel";

describe("detailSubtitle", () => {
  it("calls a non-repeating item a one-off", () => {
    expect(detailSubtitle({ recur: null }, "2026-10-13")).toBe("Tuesday, October 13 · one-off");
  });

  it("words the repeat rule", () => {
    expect(detailSubtitle({ recur: "weekdays" }, "2026-10-13")).toBe(
      "Tuesday, October 13 · repeats weekdays",
    );
    expect(detailSubtitle({ recur: "daily" }, "2026-10-13")).toContain("repeats every day");
  });
});

describe("occurrenceKey", () => {
  it("joins id and date", () => {
    expect(occurrenceKey("a", "2026-10-13")).toBe("a@2026-10-13");
  });
});
