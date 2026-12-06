import { describe, expect, it } from "vitest";
import type { Api, Rule } from "../lib/api";
import { createDemoApi } from "./demoApi";

const NIGHT = "core-sleep/night";

/** A one-off event on the Wednesday of the sample week. */
const event = (api: Api, start_min: number, extra: { recur?: Rule } = {}) =>
  api.createItem({ type_id: "core/event", title: "Nap", date: "2026-10-14", start_min, dur_min: 480, ...extra });

describe("the demo's setItemType", () => {
  it("refuses a type the slash table does not offer: unknown, or of a plugin that is off", async () => {
    const api = createDemoApi();
    const id = await event(api, 600);
    await expect(api.setItemType(id, "2026-10-14", "this", "nope/none")).rejects.toMatchObject({ code: "invalid" });
    await api.setPluginEnabled("demo-running", false);
    await expect(api.setItemType(id, "2026-10-14", "this", "demo-running/run")).rejects.toMatchObject({ code: "invalid" });
    expect((await api.getItem(id))?.type_id).toBe("core/event");
    // Nothing was recorded for the refusals.
    expect((await api.undo())?.label).toContain("Added");
  });

  it("does nothing, and records no step, for the type the item has", async () => {
    const api = createDemoApi();
    const id = await event(api, 600);
    expect(await api.setItemType(id, "2026-10-14", "this", "core/event")).toEqual({ item_id: id, date: "2026-10-14", unlinked_todos: 0, filed_date: null, undo_step: null });
    expect((await api.undo())?.label).toContain("Added");
  });

  it("files a one-off converted to a night under the evening before, and unfiles it again", async () => {
    const api = createDemoApi();
    const id = await event(api, 120);
    const filed = await api.setItemType(id, "2026-10-14", "this", NIGHT);
    expect(filed).toEqual({ item_id: id, date: "2026-10-13", unlinked_todos: 0, filed_date: "2026-10-13", undo_step: expect.any(Number) });
    expect(await api.getItem(id)).toMatchObject({ type_id: NIGHT, date: "2026-10-13", start_min: 1560 });
    const unfiled = await api.setItemType(id, "2026-10-13", "this", "core/event");
    expect(unfiled).toEqual({ item_id: id, date: "2026-10-14", unlinked_todos: 0, filed_date: "2026-10-14", undo_step: expect.any(Number) });
    expect(await api.getItem(id)).toMatchObject({ type_id: "core/event", date: "2026-10-14", start_min: 120 });
  });

  it("carries the dated plugin fields and the todo links of a filed item to its new date", async () => {
    const api = createDemoApi();
    const id = await event(api, 120);
    await api.setItemType(id, "2026-10-14", "this", NIGHT);
    await api.setPluginField({ item_id: id, date: "2026-10-13", plugin: "core-sleep", key: "quality", phase: "actual" }, { choice: "good" });
    const todo = await api.addTodoToBlock("Wind down", id, "2026-10-13");
    await api.setTodoDone(todo, true);
    await api.setItemType(id, "2026-10-13", "this", "core/event");
    const quality = (data: Awaited<ReturnType<Api["pluginFields"]>>) => data.flatMap((d) => d.actual).find((f) => f.key === "quality");
    expect(quality(await api.pluginFields(id, "2026-10-13"))).toBeUndefined();
    expect(quality(await api.pluginFields(id, "2026-10-14"))?.value).toEqual({ choice: "good" });
    expect((await api.listTodos()).find((t) => t.id === todo)?.link).toEqual({ item_id: id, date: "2026-10-14" });
  });

  it("leaves an evening start where it is, and does not move a night that starts in its own date", async () => {
    const api = createDemoApi();
    const id = await event(api, 1380);
    expect(await api.setItemType(id, "2026-10-14", "this", NIGHT)).toMatchObject({ date: "2026-10-14", filed_date: null, undo_step: expect.any(Number) });
    expect(await api.getItem(id)).toMatchObject({ date: "2026-10-14", start_min: 1380 });
    expect(await api.setItemType(id, "2026-10-14", "this", "core/event")).toMatchObject({ filed_date: null, undo_step: expect.any(Number) });
  });

  it("does not file an item with an actual, or one with a running timer", async () => {
    const api = createDemoApi();
    const logged = await event(api, 120);
    await api.setActual(logged, "2026-10-14", 130, 600);
    expect(await api.setItemType(logged, "2026-10-14", "this", NIGHT)).toMatchObject({ date: "2026-10-14", filed_date: null, undo_step: expect.any(Number) });
    expect(await api.getItem(logged)).toMatchObject({ type_id: NIGHT, date: "2026-10-14", start_min: 120 });

    const timed = await event(api, 120);
    await api.startTimer(timed, "2026-10-14");
    expect(await api.setItemType(timed, "2026-10-14", "this", NIGHT)).toMatchObject({ filed_date: null, undo_step: expect.any(Number) });
    expect(await api.getItem(timed)).toMatchObject({ date: "2026-10-14", start_min: 120 });
  });

  it("files the copy that This day detaches, but never a series", async () => {
    const api = createDemoApi();
    const series = await event(api, 120, { recur: "weekly" });
    const one = await api.setItemType(series, "2026-10-14", "this", NIGHT);
    expect(one).toMatchObject({ date: "2026-10-13", filed_date: "2026-10-13", undo_step: expect.any(Number) });
    expect(one.item_id).not.toBe(series);
    expect(await api.getItem(one.item_id)).toMatchObject({ type_id: NIGHT, date: "2026-10-13", start_min: 1560, recur: null });
    expect((await api.getItem(series))?.type_id).toBe("core/event");

    const all = await api.setItemType(series, "2026-10-21", "all", NIGHT);
    expect(all).toEqual({ item_id: series, date: "2026-10-21", unlinked_todos: 0, filed_date: null, undo_step: expect.any(Number) });
    expect(await api.getItem(series)).toMatchObject({ type_id: NIGHT, date: "2026-10-14", start_min: 120, recur: "weekly" });
  });

  it("splits a series for This and later and refuses a day without an occurrence", async () => {
    const api = createDemoApi();
    const series = await event(api, 600, { recur: "weekly" });
    await expect(api.setItemType(series, "2026-10-15", "this", "core/block")).rejects.toMatchObject({ code: "not_an_occurrence" });
    const later = await api.setItemType(series, "2026-10-21", "future", "core/block");
    expect(later.item_id).not.toBe(series);
    expect(await api.getItem(later.item_id)).toMatchObject({ type_id: "core/block", date: "2026-10-21", recur: "weekly" });
    expect(await api.getItem(series)).toMatchObject({ type_id: "core/event", until: "2026-10-20" });
  });

  it("sends only the open todos of a converted block back, and counts them", async () => {
    const api = createDemoApi();
    const block = await api.createItem({ type_id: "core/block", title: "Work", date: "2026-10-14", start_min: 540, dur_min: 120 });
    const open = await api.addTodoToBlock("Open", block, "2026-10-14");
    const done = await api.addTodoToBlock("Done", block, "2026-10-14");
    await api.setTodoDone(done, true);
    const result = await api.setItemType(block, "2026-10-14", "this", NIGHT);
    expect(result.unlinked_todos).toBe(1);
    const todos = await api.listTodos();
    expect(todos.find((t) => t.id === open)?.link).toBeNull();
    expect(todos.find((t) => t.id === done)?.link).toMatchObject({ item_id: block });
    // Leaving a type that is not a block unlinks nothing.
    expect((await api.setItemType(block, "2026-10-13", "this", "core/event")).unlinked_todos).toBe(0);
  });

  it("is one undo step that puts the type, the date and the todos back", async () => {
    const api = createDemoApi();
    const block = await api.createItem({ type_id: "core/block", title: "Work", date: "2026-10-14", start_min: 120, dur_min: 120 });
    const todo = await api.addTodoToBlock("Open", block, "2026-10-14");
    await api.setItemType(block, "2026-10-14", "this", NIGHT);
    expect((await api.undo())?.label).toBe("Change type");
    expect(await api.getItem(block)).toMatchObject({ type_id: "core/block", date: "2026-10-14", start_min: 120 });
    expect((await api.listTodos()).find((t) => t.id === todo)?.link).toMatchObject({ item_id: block });
  });
});
