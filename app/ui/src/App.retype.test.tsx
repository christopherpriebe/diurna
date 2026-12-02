import { fireEvent, render, screen, waitFor, within } from "@solidjs/testing-library";
import userEvent from "@testing-library/user-event";
import { describe, expect, it } from "vitest";
import { App } from "./App";
import type { Api } from "./lib/api";
import { bootDemo } from "./demo/boot";

/** The demo app (the sample week of Oct 12–18, 2026) and its api, for converting items through the panel. `seed` adds items before the first screen is read. */
async function setup<T>(seed: (api: Api) => Promise<T>): Promise<[Api, T]>;
async function setup(): Promise<[Api, undefined]>;
async function setup<T>(seed?: (api: Api) => Promise<T>): Promise<[Api, T | undefined]> {
  const props = bootDemo("?demo");
  const seeded = await seed?.(props.api);
  render(() => <App {...props} />);
  return [props.api, seeded];
}

/** Open the Type picker of the open panel and choose `label`. */
async function convertTo(label: RegExp | string) {
  const aside = await screen.findByRole("complementary", { name: "Item details" });
  await userEvent.click(await within(aside).findByRole("button", { name: /^Type: / }));
  await userEvent.click(await screen.findByRole("option", { name: label }));
  return aside;
}

const undoKey = () => fireEvent.keyDown(document.body, { key: "z", metaKey: true });

describe("the panel's Type picker on the demo", () => {
  it("converts an event to Sleep, files it under the evening before and shows it as a night", async () => {
    const [api, id] = await setup((a) => a.createItem({ type_id: "core/event", title: "Nap", date: "2026-10-14", start_min: 120, dur_min: 480 }));
    await userEvent.click(await screen.findByRole("button", { name: /^Nap, / }));
    await convertTo(/^Sleep/);
    expect(await screen.findByText("Changed to Sleep · filed under Tue 13")).toBeInTheDocument();
    const aside = screen.getByRole("complementary", { name: "Item details" });
    await waitFor(() => expect(within(aside).getByRole("heading", { level: 2 })).toHaveTextContent("Sleep"));
    expect(await api.getItem(id)).toMatchObject({ type_id: "core-sleep/night", date: "2026-10-13", start_min: 1560 });
    expect(within(aside).getByText(/^Night of Tue 13/)).toBeInTheDocument();
  });

  it("says the item was moved when a night leaves the night frame", async () => {
    const [api, id] = await setup((a) => a.createItem({ type_id: "core-sleep/night", title: "Nap", date: "2026-10-14", start_min: 120, dur_min: 480 }));
    await userEvent.click(await screen.findByRole("button", { name: /^Nap, / }));
    await convertTo(/^Event/);
    expect(await screen.findByText("Changed to Event · moved to Wed 14")).toBeInTheDocument();
    expect(await api.getItem(id)).toMatchObject({ type_id: "core/event", date: "2026-10-14", start_min: 120 });
  });

  it("converts a block with todos: the toast counts them and they are back in the pool", async () => {
    const [api, [first, second]] = await setup(async (a) => {
      const id = await a.createItem({ type_id: "core/block", title: "Work", date: "2026-10-14", start_min: 540, dur_min: 120 });
      return [await a.addTodoToBlock("Draft", id, "2026-10-14"), await a.addTodoToBlock("Send", id, "2026-10-14")] as const;
    });
    await userEvent.click(await screen.findByRole("button", { name: /^Work, / }));
    await convertTo(/^Event/);
    expect(await screen.findByText("Changed to Event · 2 todos back in the pool")).toBeInTheDocument();
    const todos = await api.listTodos();
    expect(todos.find((t) => t.id === first)?.link).toBeNull();
    expect(todos.find((t) => t.id === second)?.link).toBeNull();
  });

  it("detaches the occurrence when the scope is This day, and selects the copy", async () => {
    const [api, id] = await setup((a) => a.createItem({ type_id: "core/event", title: "Stretch", date: "2026-10-14", start_min: 480, dur_min: 30, recur: "weekly" }));
    await userEvent.click(await screen.findByRole("button", { name: /^Stretch, / }));
    await userEvent.click(await screen.findByRole("radio", { name: "This day" }));
    const aside = await convertTo(/^Task block/);
    await waitFor(() => expect(within(aside).getByRole("heading", { level: 2 })).toHaveTextContent("Task block"));
    expect(await api.getItem(id)).toMatchObject({ type_id: "core/event", recur: "weekly" });
    const copies = (await api.occurrences("2026-10-12", "2026-10-18")).filter((o) => o.title === "Stretch");
    expect(copies).toHaveLength(1);
    expect(copies[0]?.item_id).not.toBe(id);
    expect(within(aside).getByText("Changed from its repeating series.")).toBeInTheDocument();
  });

  it("puts the series day back with Cmd+Z after converting just that day", async () => {
    const [api, id] = await setup((a) => a.createItem({ type_id: "core/event", title: "Stretch", date: "2026-10-14", start_min: 480, dur_min: 30, recur: "weekly" }));
    await userEvent.click(await screen.findByRole("button", { name: /^Stretch, / }));
    await userEvent.click(await screen.findByRole("radio", { name: "This day" }));
    const aside = await convertTo(/^Task block/);
    await waitFor(() => expect(within(aside).getByRole("heading", { level: 2 })).toHaveTextContent("Task block"));
    undoKey();
    expect(await screen.findByText("Undid: Change type")).toBeInTheDocument();
    // The detached copy is gone and the series has its day again.
    await waitFor(async () => {
      const days = (await api.occurrences("2026-10-12", "2026-10-18")).filter((o) => o.title === "Stretch");
      expect(days).toHaveLength(1);
      expect(days[0]).toMatchObject({ item_id: id, type_id: "core/event", date: "2026-10-14" });
    });
    expect(await api.getItem(id)).toMatchObject({ type_id: "core/event", recur: "weekly" });
  });

  it("restores the old type with Cmd+Z", async () => {
    const [api, id] = await setup((a) => a.createItem({ type_id: "core/event", title: "Nap", date: "2026-10-14", start_min: 120, dur_min: 480 }));
    await userEvent.click(await screen.findByRole("button", { name: /^Nap, / }));
    await convertTo(/^Sleep/);
    await screen.findByText("Changed to Sleep · filed under Tue 13");
    undoKey();
    expect(await screen.findByText("Undid: Change type")).toBeInTheDocument();
    expect(await api.getItem(id)).toMatchObject({ type_id: "core/event", date: "2026-10-14", start_min: 120 });
    const aside = screen.getByRole("complementary", { name: "Item details" });
    await waitFor(() => expect(within(aside).getByRole("heading", { level: 2 })).toHaveTextContent("Event"));
  });

  it("offers the picker for a plugin type, converts it to an event, and brings the hidden fields back on the way back", async () => {
    await setup();
    await userEvent.click(await screen.findByRole("button", { name: /^Easy run · 6 km, Tue/ }));
    const aside = await screen.findByRole("complementary", { name: "Item details" });
    expect(await within(aside).findByLabelText("Distance, plan")).toHaveValue("6");
    await convertTo(/^Event/);
    await waitFor(() => expect(within(aside).getByRole("heading", { level: 2 })).toHaveTextContent("Event"));
    await waitFor(() => expect(within(aside).queryByLabelText("Distance, plan")).toBeNull());
    await convertTo(/^Run/);
    await waitFor(() => expect(within(aside).getByRole("heading", { level: 2 })).toHaveTextContent("Run"));
    expect(await within(aside).findByLabelText("Distance, plan")).toHaveValue("6");
  });
});
