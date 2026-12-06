import { render, screen } from "@solidjs/testing-library";
import { describe, expect, it } from "vitest";
import { DuplicateSection } from "./DuplicateSection";

describe("DuplicateSection", () => {
  it("says what a copy keeps, as the prototype does: the time, overhead and notes, as a one-off", () => {
    render(() => <DuplicateSection date="2026-10-13" selectionKey="a" onDuplicate={() => {}} />);
    expect(screen.getByText("Copies the time, overhead and notes as a one-off.")).toBeInTheDocument();
  });
});
