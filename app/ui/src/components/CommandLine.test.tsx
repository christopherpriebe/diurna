import { render, screen, waitFor } from "@solidjs/testing-library";
import { createRoot } from "solid-js";
import { describe, expect, it } from "vitest";
import type { Field, QuickReading } from "../lib/api";
import { presetsValue } from "../lib/presets";
import { createFakeApi } from "../test/fakeApi";
import { createPresets } from "../state/overheadPresets";
import type { QuickAdd } from "../state/quickAdd";
import { CommandLine } from "./CommandLine";

const reading: QuickReading = { type_id: "core/event", title: "Gym", date: "2026-10-13", start_min: 1080, dur_min: 60, preset: "gym" };

const quickAdd = (): QuickAdd => ({
  input: () => "gym 6pm",
  setInput: () => undefined,
  readings: () => [reading],
  current: () => reading,
  index: () => 0,
  error: () => null,
  cycle: () => undefined,
  select: () => undefined,
  commit: async () => undefined,
  clear: () => undefined,
});

const settings = (minutes: number): Field[] => [
  { key: "presets", value: presetsValue([{ name: "gym", before: [{ label: "Pack", minutes }], after: [{ label: "Shower", minutes: 15 }] }]) },
];

describe("CommandLine summary", () => {
  it("follows the presets: the name until they are read, then +Nm, and again when their minutes change", async () => {
    let stored = settings(10);
    const presets = createRoot(() => createPresets(createFakeApi({ overrides: { pluginSettings: async () => stored } })));
    render(() => <CommandLine quickAdd={quickAdd()} presets={presets} />);
    const summary = () => document.querySelector(".cmdline-summary")?.textContent;
    // The reading naming a preset makes the line read the list; until it answers the name stands in.
    await waitFor(() => expect(summary()).toMatch(/ · \+25m$/));
    expect(screen.queryByText(/with gym overhead/)).toBeNull();

    stored = settings(20);
    await presets.refresh();
    await waitFor(() => expect(summary()).toMatch(/ · \+35m$/));
  });
});
