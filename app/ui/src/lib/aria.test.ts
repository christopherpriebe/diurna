import { describe, expect, it } from "vitest";
import { describedByIds } from "./aria";

describe("describedByIds", () => {
  it("joins the ids that are present with spaces", () => {
    expect(describedByIds("a-error", false, "a-help", null, undefined)).toBe("a-error a-help");
  });

  it("is undefined when no element is there to describe", () => {
    expect(describedByIds(false, null)).toBeUndefined();
    expect(describedByIds()).toBeUndefined();
  });
});
