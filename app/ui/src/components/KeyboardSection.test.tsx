import { render, screen, within } from "@solidjs/testing-library";
import { describe, expect, it } from "vitest";
import { KeyboardSection } from "./KeyboardSection";

describe("Settings → Keyboard", () => {
  it("lists the Todos area with collapse, expand, indent and outdent", () => {
    render(() => <KeyboardSection />);
    const area = screen.getByRole("heading", { name: "Todos" }).closest("section") as HTMLElement;
    const rows = within(area).getAllByRole("listitem");
    expect(rows.map((r) => r.textContent)).toEqual([
      "Collapse a todo, or go up to its parent←",
      "Expand a todo, or go to its first subtask→",
      "Indent under the previous todo⌥→",
      "Outdent to the level of its parent⌥←",
    ]);
  });

  it("lists the command line's keys: the slash for commands and types, and Alt+↓ for the type picker", () => {
    render(() => <KeyboardSection />);
    const area = screen.getByRole("heading", { name: "Command line" }).closest("section") as HTMLElement;
    expect(within(area).getAllByRole("listitem").map((r) => r.textContent)).toEqual([
      "Commands and types/",
      "Type picker⌥↓",
    ]);
  });
});
