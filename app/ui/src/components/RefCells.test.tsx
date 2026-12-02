import { render, screen, waitFor } from "@solidjs/testing-library";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import type { CellValue, ColumnDef, FieldDef, FieldValue } from "../lib/api";
import { type FieldRow, fieldRow } from "../lib/fieldSlots";
import { WithCollections, fakeCollectionsApi, level } from "../test/collections";
import { ok } from "../test/rowFixtures";
import { PluginFieldCell } from "./PluginFieldCell";
import { RowCell } from "./RowCell";
import { SettingControl } from "./SettingControl";

const ENTRIES = [level("a", "Bloodbath", 1), level("b", "Sonic Wave")];
const target: FieldDef = { key: "target", label: "Target level", kind: { ref: "gd/levels" }, phase: "plan", help: "The level to practise." };

function rowOf(def: FieldDef, value: FieldValue | null): FieldRow {
  const data = value ? [{ plugin: "p", plan: [{ key: def.key, value }], actual: [] }] : [];
  return fieldRow({ plugin: "p", pluginName: "P", def, extension: null }, data as never);
}

describe("a ref in the detail panel's field cell", () => {
  it("shows the picked entry by title and writes the key of another pick", async () => {
    const backend = fakeCollectionsApi(ENTRIES);
    const onWrite = vi.fn(ok);
    render(() => (
      <WithCollections api={backend.api}>
        <PluginFieldCell row={rowOf(target, { ref: "a" })} phase="plan" wide onWrite={onWrite} onClear={ok} />
      </WithCollections>
    ));
    const button = await screen.findByRole("button", { name: "Target level, plan" });
    await waitFor(() => expect(button).toHaveTextContent("Bloodbath"));
    await userEvent.click(button);
    await userEvent.click(await screen.findByRole("option", { name: "Sonic Wave" }));
    expect(onWrite).toHaveBeenCalledWith(expect.anything(), "plan", { ref: "b" });
    expect(screen.getByText("The level to practise.")).toBeInTheDocument();
  });

  it("clears the value in the current scope", async () => {
    const backend = fakeCollectionsApi(ENTRIES);
    const onClear = vi.fn(ok);
    render(() => (
      <WithCollections api={backend.api}>
        <PluginFieldCell row={rowOf(target, { ref: "a" })} phase="plan" wide onWrite={ok} onClear={onClear} />
      </WithCollections>
    ));
    await userEvent.click(await screen.findByRole("button", { name: "Target level, plan" }));
    await userEvent.click(await screen.findByRole("button", { name: "Clear" }));
    expect(onClear).toHaveBeenCalledWith(expect.anything(), "plan", "scope");
  });

  it("marks the picker invalid after a refused write", async () => {
    const backend = fakeCollectionsApi(ENTRIES);
    const onWrite = vi.fn(async () => ({ invalid: "Not that one." }) as never);
    render(() => (
      <WithCollections api={backend.api}>
        <PluginFieldCell row={rowOf(target, { ref: "a" })} phase="plan" wide onWrite={onWrite} onClear={ok} />
      </WithCollections>
    ));
    await userEvent.click(await screen.findByRole("button", { name: "Target level, plan" }));
    await userEvent.click(await screen.findByRole("option", { name: "Sonic Wave" }));
    expect(await screen.findByRole("alert")).toHaveTextContent("Not that one.");
    expect(screen.getByRole("button", { name: "Target level, plan" })).toHaveAttribute("aria-invalid", "true");
  });

  it("shows a missing entry clearly", async () => {
    const backend = fakeCollectionsApi(ENTRIES);
    render(() => (
      <WithCollections api={backend.api}>
        <PluginFieldCell row={rowOf(target, { ref: "gone" })} phase="plan" wide onWrite={ok} onClear={ok} />
      </WithCollections>
    ));
    const button = await screen.findByRole("button", { name: "Target level, plan" });
    await waitFor(() => expect(button).toHaveTextContent("Missing entry"));
  });
});

describe("a ref cell in the row editor", () => {
  const column: ColumnDef = { key: "level", label: "Level", kind: { ref: "gd/levels" }, required: false, placeholder: "Pick a level" };

  function renderCell(value: CellValue | undefined, onChange = vi.fn()) {
    const backend = fakeCollectionsApi(ENTRIES);
    render(() => (
      <WithCollections api={backend.api}>
        <RowCell column={column} value={value} name="Runs row 1 Level" onChange={onChange} onRefused={() => {}} />
      </WithCollections>
    ));
    return onChange;
  }

  it("shows the placeholder, picks an entry by title and stores its key", async () => {
    const onChange = renderCell(undefined);
    const button = await screen.findByRole("button", { name: "Runs row 1 Level" });
    expect(button).toHaveTextContent("Pick a level");
    await userEvent.click(button);
    await userEvent.type(await screen.findByRole("combobox", { name: "Search Runs row 1 Level" }), "sonic");
    await userEvent.click(await screen.findByRole("option", { name: "Sonic Wave" }));
    expect(onChange).toHaveBeenCalledWith({ ref: "b" });
  });

  it("empties the cell with Clear", async () => {
    const onChange = renderCell({ ref: "a" });
    await userEvent.click(await screen.findByRole("button", { name: "Runs row 1 Level" }));
    await userEvent.click(await screen.findByRole("button", { name: "Clear" }));
    expect(onChange).toHaveBeenCalledWith(null);
  });

  it("marks a cell whose entry is gone", async () => {
    renderCell({ ref: "gone" });
    const button = await screen.findByRole("button", { name: "Runs row 1 Level" });
    await waitFor(() => expect(button).toHaveTextContent("Missing entry"));
  });
});

describe("a ref setting", () => {
  const def: FieldDef = { key: "current", label: "Current level", kind: { ref: "gd/levels" }, phase: "both" };

  function renderSetting(value: FieldValue | null, handlers: { onWrite?: (value: FieldValue) => Promise<{ ok: true }>; onReset?: () => Promise<string | null> } = {}) {
    const backend = fakeCollectionsApi(ENTRIES);
    render(() => (
      <WithCollections api={backend.api}>
        <SettingControl plugin="gd" def={def} value={value} onWrite={handlers.onWrite ?? (async () => ({ ok: true as const }))} onReset={handlers.onReset ?? (async () => null)} />
      </WithCollections>
    ));
  }

  it("picks an entry and writes its key", async () => {
    const onWrite = vi.fn(async (_: FieldValue) => ({ ok: true }) as const);
    renderSetting(null, { onWrite });
    const button = await screen.findByRole("button", { name: "Current level" });
    expect(button).toHaveTextContent("None");
    await userEvent.click(button);
    await userEvent.click(await screen.findByRole("option", { name: "Bloodbath" }));
    expect(onWrite).toHaveBeenCalledWith({ ref: "a" });
  });

  it("resets the setting when the pick is cleared", async () => {
    const onReset = vi.fn(async () => null);
    renderSetting({ ref: "a" }, { onReset });
    await userEvent.click(await screen.findByRole("button", { name: "Current level" }));
    await userEvent.click(await screen.findByRole("button", { name: "Clear" }));
    expect(onReset).toHaveBeenCalled();
  });
});
