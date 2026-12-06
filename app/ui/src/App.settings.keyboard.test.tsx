/**
 * Settings → Keyboard: the switch for the single-key shortcuts (D109, WCAG 2.1.4). Off, only the combinations with ⌘, Ctrl or Alt
 * (and the arrows that step the view) work; the choice is kept on this machine like the grid view (D94).
 */
import { fireEvent, screen, waitFor, within } from "@solidjs/testing-library";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import { SHORTCUTS_KEY } from "./state/shortcutPrefs";
import { renderApp } from "./test/renderApp";

beforeEach(() => localStorage.clear());
afterEach(() => localStorage.clear());

const press = (key: string, extra: { ctrlKey?: boolean } = {}) => fireEvent.keyDown(document.body, { key, ...extra });
const quickAdd = () => screen.getByRole("combobox", { name: "Quick add" });

/** Open Settings → Keyboard with Ctrl+, (which works whatever the switch says). */
async function openKeyboard() {
  press(",", { ctrlKey: true });
  const nav = await screen.findByRole("navigation", { name: "Settings sections" });
  await userEvent.click(within(nav).getByRole("button", { name: "Keyboard" }));
  return screen.getByRole("switch", { name: "Single-key shortcuts" });
}

describe("Settings → Keyboard: single-key shortcuts", () => {
  it("has them on at first: n focuses the command line", () => {
    renderApp();
    press("n");
    expect(quickAdd()).toHaveFocus();
  });

  it("turns them off, keeps the choice, and the combinations still work", async () => {
    const view = renderApp();
    const toggle = await openKeyboard();
    expect(toggle).toBeChecked();
    await userEvent.click(toggle);
    expect(toggle).not.toBeChecked();
    expect(JSON.parse(localStorage.getItem(SHORTCUTS_KEY) ?? "null")).toEqual({ singleKeys: false });
    // Back to the calendar with Ctrl+, , then single keys do nothing.
    press(",", { ctrlKey: true });
    await waitFor(() => expect(screen.queryByRole("navigation", { name: "Settings sections" })).toBeNull());
    press("n");
    press("m");
    expect(quickAdd()).not.toHaveFocus();
    expect(screen.getByRole("radio", { name: "Week" })).toBeChecked();
    // Ctrl+, still opens Settings.
    press(",", { ctrlKey: true });
    await screen.findByRole("navigation", { name: "Settings sections" });
    view.unmount();
  });

  it("starts the next session with the choice that was stored", () => {
    localStorage.setItem(SHORTCUTS_KEY, JSON.stringify({ singleKeys: false }));
    renderApp();
    press("n");
    expect(quickAdd()).not.toHaveFocus();
    press("k", { ctrlKey: true });
    expect(screen.getByRole("dialog")).toBeInTheDocument();
  });

  it("turns them on again from the same switch", async () => {
    localStorage.setItem(SHORTCUTS_KEY, JSON.stringify({ singleKeys: false }));
    renderApp();
    const toggle = await openKeyboard();
    expect(toggle).not.toBeChecked();
    await userEvent.click(toggle);
    press(",", { ctrlKey: true });
    await waitFor(() => expect(screen.queryByRole("navigation", { name: "Settings sections" })).toBeNull());
    press("n");
    expect(quickAdd()).toHaveFocus();
  });
});
