import { describe, expect, it } from "vitest";
import { createReselections } from "./detailQueue";

const at = (itemId: string, date = "2026-10-13") => ({ itemId, date });

describe("createReselections", () => {
  it("leaves an occurrence nobody re-selected where it is", () => {
    const sel = at("gym");
    expect(createReselections().follow(sel)).toBe(sel);
  });

  it("follows a chain of re-selections to its end", () => {
    const r = createReselections();
    r.remember(at("gym"), at("copy"));
    r.remember(at("copy"), at("copy2", "2026-10-20"));
    expect(r.follow(at("gym"))).toEqual(at("copy2", "2026-10-20"));
  });

  it("ignores a re-selection that keeps the occurrence", () => {
    const r = createReselections();
    r.remember(at("gym"), at("gym"));
    expect(r.follow(at("gym"))).toEqual(at("gym"));
  });

  it("does not loop when a restore undoes a detach", () => {
    const r = createReselections();
    r.remember(at("gym"), at("copy"));
    r.remember(at("copy"), at("gym"));
    expect(r.follow(at("gym"))).toEqual(at("gym"));
    expect(r.follow(at("copy"))).toEqual(at("gym"));
  });

  it("forgets everything on clear", () => {
    const r = createReselections();
    r.remember(at("gym"), at("copy"));
    r.clear();
    expect(r.follow(at("gym"))).toEqual(at("gym"));
  });
});
