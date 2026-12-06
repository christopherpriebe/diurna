import { fireEvent, render, screen, within } from "@solidjs/testing-library";
import { createRoot } from "solid-js";
import { describe, expect, it } from "vitest";
import { createShortcutPrefs } from "../state/shortcutPrefs";
import { KeyboardSection } from "./KeyboardSection";

/** The section over fresh in-memory preferences. */
function setup() {
  const prefs = createRoot(() => createShortcutPrefs(null));
  render(() => <KeyboardSection shortcuts={prefs} />);
  return prefs;
}

describe("Settings → Keyboard", () => {
  it("lists the Todos area with collapse, expand, indent and outdent", () => {
    setup();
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
    setup();
    const area = screen.getByRole("heading", { name: "Command line" }).closest("section") as HTMLElement;
    expect(within(area).getAllByRole("listitem").map((r) => r.textContent)).toEqual([
      "Commands and types/",
      "Type picker⌥↓",
    ]);
  });

  it("has a switch for the single-key shortcuts, on by default, that turns them off and on", () => {
    const prefs = setup();
    const toggle = screen.getByRole("switch", { name: "Single-key shortcuts" });
    expect(toggle).toBeChecked();
    expect(screen.getByRole("status")).toBeEmptyDOMElement();
    fireEvent.click(toggle);
    expect(prefs.singleKeys()).toBe(false);
    expect(toggle).not.toBeChecked();
    expect(screen.getByRole("status")).toHaveTextContent("Single-key shortcuts are off");
    fireEvent.click(toggle);
    expect(prefs.singleKeys()).toBe(true);
  });

  it("keeps its status note in the page, empty, so that its text is announced when it appears", () => {
    setup();
    const note = screen.getByRole("status");
    expect(note).toBeEmptyDOMElement();
    fireEvent.click(screen.getByRole("switch", { name: "Single-key shortcuts" }));
    expect(screen.getByRole("status")).toBe(note);
    expect(note).toHaveTextContent("Single-key shortcuts are off");
    fireEvent.click(screen.getByRole("switch", { name: "Single-key shortcuts" }));
    expect(note).toBeEmptyDOMElement();
  });

  it("describes the switch by its hint", () => {
    setup();
    expect(screen.getByRole("switch", { name: "Single-key shortcuts" })).toHaveAccessibleDescription(/Letters, digits and punctuation.*speech input/);
  });

  it("says in its lead and hint that single keys can be turned off", () => {
    setup();
    expect(screen.getByText(/turn them off below/)).toBeInTheDocument();
    expect(screen.getByText(/speech input/)).toBeInTheDocument();
  });
});
