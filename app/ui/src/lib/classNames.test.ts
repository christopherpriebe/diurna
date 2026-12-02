import { describe, expect, it } from "vitest";
import { classNames } from "./classNames";

describe("classNames", () => {
  it("joins truthy entries with single spaces", () => {
    expect(classNames("btn", "btn-sm")).toBe("btn btn-sm");
  });

  it("skips false, null, undefined and empty entries", () => {
    expect(classNames("btn", false, null, undefined, "", "extra")).toBe("btn extra");
  });

  it("returns an empty string when nothing remains", () => {
    expect(classNames(false, undefined)).toBe("");
  });
});
