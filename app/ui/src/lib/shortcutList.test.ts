import { describe, expect, it } from "vitest";
import { ALT_KEYS, ALT_SHIFT_KEYS, COMMAND_LINE_ALT_KEYS, COMMAND_LINE_PLAIN_KEYS, MOD_KEYS, PLAIN_KEYS, SHIFT_KEYS, TODO_ALT_KEYS, TODO_PLAIN_KEYS } from "./shortcuts";
import { keyLabel, shortcutGroups } from "./shortcutList";

const combos = () => shortcutGroups().flatMap((g) => g.rows.flatMap((r) => r.combos.map((c) => ({ action: r.action, keys: c }))));

describe("the keyboard list", () => {
  it("has a combination for every shortcut defined in lib/shortcuts", () => {
    const listed = combos();
    const has = (action: string, keys: string[]) =>
      listed.some((c) => c.action === action && c.keys.join("+") === keys.join("+"));
    for (const [key, action] of Object.entries(PLAIN_KEYS)) expect(has(action, [keyLabel(key)]), `plain ${key}`).toBe(true);
    for (const [key, action] of Object.entries(SHIFT_KEYS)) expect(has(action, ["⇧", keyLabel(key)]), `shift ${key}`).toBe(true);
    for (const [key, action] of Object.entries(MOD_KEYS)) expect(has(action, ["⌘", keyLabel(key)]), `mod ${key}`).toBe(true);
    for (const [key, action] of Object.entries(ALT_KEYS)) expect(has(action, ["⌥", keyLabel(key)]), `alt ${key}`).toBe(true);
    for (const [key, action] of Object.entries(ALT_SHIFT_KEYS)) expect(has(action, ["⌥", "⇧", keyLabel(key)]), `alt shift ${key}`).toBe(true);
    for (const [key, action] of Object.entries(TODO_PLAIN_KEYS)) expect(has(action, [keyLabel(key)]), `todo ${key}`).toBe(true);
    for (const [key, action] of Object.entries(TODO_ALT_KEYS)) expect(has(action, ["⌥", keyLabel(key)]), `todo alt ${key}`).toBe(true);
    for (const [key, action] of Object.entries(COMMAND_LINE_PLAIN_KEYS)) expect(has(action, [keyLabel(key)]), `command line ${key}`).toBe(true);
    for (const [key, action] of Object.entries(COMMAND_LINE_ALT_KEYS)) expect(has(action, ["⌥", keyLabel(key)]), `command line alt ${key}`).toBe(true);
  });

  it("lists the command line's keys under their own area", () => {
    const area = shortcutGroups().find((g) => g.area === "Command line");
    expect(area?.rows.map((r) => [r.label, r.combos])).toEqual([
      ["Commands and types", [["/"]]],
      ["Type picker", [["⌥", "↓"]]],
    ]);
  });

  it("lists every action once under one area, with a label", () => {
    const rows = shortcutGroups().flatMap((g) => g.rows);
    const actions = rows.map((r) => r.action);
    expect(new Set(actions).size).toBe(actions.length);
    expect(new Set(actions)).toEqual(
      new Set([
        ...Object.values(PLAIN_KEYS),
        ...Object.values(SHIFT_KEYS),
        ...Object.values(MOD_KEYS),
        ...Object.values(ALT_KEYS),
        ...Object.values(ALT_SHIFT_KEYS),
        ...Object.values(TODO_PLAIN_KEYS),
        ...Object.values(TODO_ALT_KEYS),
        ...Object.values(COMMAND_LINE_PLAIN_KEYS),
        ...Object.values(COMMAND_LINE_ALT_KEYS),
      ]),
    );
    for (const row of rows) expect(row.label).not.toBe("");
  });

  it("lists the selected item's keys under their own area", () => {
    const area = shortcutGroups().find((g) => g.area === "Selected item");
    expect(area?.rows.map((r) => [r.label, r.combos])).toEqual([
      ["Start or stop the timer", [["S"]]],
      ["Move 15 minutes earlier", [["⌥", "↑"]]],
      ["Move 15 minutes later", [["⌥", "↓"]]],
      ["Move to the previous day", [["⌥", "←"]]],
      ["Move to the next day", [["⌥", "→"]]],
      ["Make 15 minutes shorter", [["⌥", "⇧", "↑"]]],
      ["Make 15 minutes longer", [["⌥", "⇧", "↓"]]],
      ["Delete", [["Del"], ["⌫"]]],
    ]);
  });

  it("writes keys the way they are drawn", () => {
    expect(keyLabel("ArrowUp")).toBe("↑");
    expect(keyLabel("Delete")).toBe("Del");
    expect(keyLabel("Backspace")).toBe("⌫");
    expect(keyLabel("ArrowLeft")).toBe("←");
    expect(keyLabel("ArrowRight")).toBe("→");
    expect(keyLabel("ArrowDown")).toBe("↓");
    expect(keyLabel("g")).toBe("G");
    expect(keyLabel(",")).toBe(",");
    expect(keyLabel("/")).toBe("/");
  });
});
