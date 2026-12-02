import { createRoot, createSignal } from "solid-js";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { BlockLoad, Item, Todo } from "../lib/api";
import { focusPanelTodo } from "../lib/focus";
import { deferred, tick } from "../test/async";
import { makeItem } from "../test/fixtures";
import { createTodoApi, makeTodo } from "../test/todoApi";
import { makeBlockLoad } from "../test/todoFixtures";
import { createBlockTodoList } from "./blockTodos";
import type { Selection } from "./detailPanel";

vi.mock("../lib/focus", () => ({ focusPanelTodo: vi.fn() }));

beforeEach(() => vi.mocked(focusPanelTodo).mockClear());

const BLOCK = makeItem("blk", { type_id: "core/block" });
const OTHER = makeItem("oth", { type_id: "core/block" });
const EVENT = makeItem("evt");

/** Drive the list with signals standing in for the panel's selection and item. */
function setup(todos: Todo[], blockLoads: BlockLoad[] = []) {
  const fake = createTodoApi({ todos, items: [BLOCK, OTHER, EVENT], blockLoads });
  const [selection, setSelection] = createSignal<Selection | null>(null);
  const [item, setItem] = createSignal<Item | null>(null);
  const [loads, setLoads] = createSignal(0);
  const list = createBlockTodoList(fake.api, { loads, groups: () => null }, { selection, item, focusPending: () => false });
  const show = (it: Item | null, date = "2026-10-13") => {
    setSelection(it ? { itemId: it.id, date } : null);
    setItem(it);
  };
  return { ...fake, list, show, bump: () => setLoads((n) => n + 1) };
}

const linked = (id: string, itemId: string, date = "2026-10-13") => makeTodo(id, { link: { item_id: itemId, date } });

describe("createBlockTodoList: the block's load", () => {
  const LOADS = [
    makeBlockLoad("blk", "2026-10-13", { linked_done: 2, linked_open: 3, free_min: 45 }),
    makeBlockLoad("blk", "2026-10-14", { linked_done: 0, linked_open: 1 }),
    makeBlockLoad("oth", "2026-10-13", { linked_done: 9 }),
  ];

  it("reads the load of the shown occurrence for its day, and drops it when the occurrence changes", async () => {
    await createRoot(async (dispose) => {
      const { list, show, calls } = setup([], LOADS);
      expect(list.load()).toBeNull();
      show(BLOCK);
      await tick();
      expect(calls("blockLoads")).toEqual([["2026-10-13", "2026-10-13"]]);
      expect(list.load()).toMatchObject({ item_id: "blk", date: "2026-10-13", linked_done: 2, linked_open: 3, free_min: 45 });
      show(BLOCK, "2026-10-14");
      expect(list.load()).toBeNull(); // another day's load is never shown for this one
      await tick();
      expect(list.load()).toMatchObject({ date: "2026-10-14", linked_open: 1 });
      show(EVENT);
      await tick();
      expect(list.load()).toBeNull();
      dispose();
    });
  });

  it("reads it again with the todo lists, and has none for a block the backend does not know", async () => {
    await createRoot(async (dispose) => {
      const { list, show, bump, calls } = setup([], []);
      show(BLOCK);
      await tick();
      expect(list.load()).toBeNull();
      bump();
      await tick();
      expect(calls("blockLoads")).toHaveLength(2);
      dispose();
    });
  });
});

describe("createBlockTodoList: a load that cannot be read", () => {
  it("still lists the linked todos, and only the header line goes", async () => {
    await createRoot(async (dispose) => {
      const fake = createTodoApi({
        todos: [linked("a", "blk")],
        items: [BLOCK],
        overrides: {
          blockLoads: async () => {
            throw new Error("no loads");
          },
        },
      });
      const [selection, setSelection] = createSignal<Selection | null>(null);
      const [item, setItem] = createSignal<Item | null>(null);
      const list = createBlockTodoList(fake.api, { loads: () => 0, groups: () => null }, { selection, item, focusPending: () => false });
      setSelection({ itemId: "blk", date: "2026-10-13" });
      setItem(BLOCK);
      await tick();
      expect(list.nodes()?.map((n) => n.id)).toEqual(["a"]);
      expect(list.load()).toBeNull();
      expect(list.error()).toBeNull();
      dispose();
    });
  });
});

describe("createBlockTodoList", () => {
  it("reads the todos of a selected task block", async () => {
    await createRoot(async (dispose) => {
      const { list, show, calls } = setup([linked("a", "blk"), linked("b", "oth"), linked("c", "blk", "2026-10-14")]);
      expect(list.nodes()).toBeNull();
      show(BLOCK);
      await tick();
      expect(list.nodes()?.map((n) => n.id)).toEqual(["a"]);
      expect(calls("todosForOccurrence")).toEqual([["blk", "2026-10-13"]]);
      dispose();
    });
  });

  it("reads nothing for an event or when the panel is closed", async () => {
    await createRoot(async (dispose) => {
      const { list, show, calls } = setup([linked("a", "evt")]);
      show(EVENT);
      await tick();
      expect(list.nodes()).toBeNull();
      show(null);
      await tick();
      expect(calls("todosForOccurrence")).toEqual([]);
      dispose();
    });
  });

  it("clears the list when another block is selected and reads again when the sidebar reloaded", async () => {
    await createRoot(async (dispose) => {
      const { list, show, bump, todos, calls } = setup([linked("a", "blk")]);
      show(BLOCK);
      await tick();
      show(OTHER);
      expect(list.nodes()).toBeNull();
      await tick();
      expect(list.nodes()).toEqual([]);

      show(BLOCK);
      await tick();
      const reads = calls("todosForOccurrence").length;
      todos().push(linked("n", "blk"));
      bump();
      await tick();
      expect(calls("todosForOccurrence")).toHaveLength(reads + 1);
      expect(list.nodes()?.map((n) => n.id)).toEqual(["a", "n"]); // kept on screen meanwhile, then updated
      dispose();
    });
  });

  it("drops the answer for a block that is no longer selected", async () => {
    const slow = deferred<Todo[]>();
    const fake = createTodoApi({
      items: [BLOCK, OTHER],
      todos: [linked("o", "oth")],
      overrides: {
        todosForOccurrence: async (id, date) => (id === "blk" ? slow.promise : [linked("o", id, date)]),
      },
    });
    const [selection, setSelection] = createSignal<Selection | null>({ itemId: "blk", date: "2026-10-13" });
    const [item, setItem] = createSignal<Item | null>(BLOCK);
    await createRoot(async (dispose) => {
      const list = createBlockTodoList(fake.api, { loads: () => 0, groups: () => null }, { selection, item, focusPending: () => false });
      await tick();
      setSelection({ itemId: "oth", date: "2026-10-13" });
      setItem(OTHER);
      await tick();
      slow.resolve([linked("late", "blk")]);
      await tick();
      expect(list.nodes()?.map((n) => n.id)).toEqual(["o"]);
      dispose();
    });
  });

  it("reports a failed read", async () => {
    const fake = createTodoApi({
      items: [BLOCK],
      overrides: {
        todosForOccurrence: async () => {
          throw new Error("disk");
        },
      },
    });
    await createRoot(async (dispose) => {
      const list = createBlockTodoList(
        fake.api,
        { loads: () => 0, groups: () => null },
        { selection: () => ({ itemId: "blk", date: "2026-10-13" }), item: () => BLOCK, focusPending: () => false },
      );
      await tick();
      expect(list.error()).toBe("disk");
      expect(list.nodes()).toBeNull();
      dispose();
    });
  });

  it("builds the trees from the sidebar's lists, keeps them apart from the sidebar's collapsed todos, and reveals ancestors", async () => {
    localStorage.clear();
    await createRoot(async (dispose) => {
      const todos = [
        linked("p", "blk"),
        makeTodo("c", { parent_id: "p" }),
        makeTodo("g", { parent_id: "c" }),
        makeTodo("x", { parent_id: "p", link: { item_id: "oth", date: "2026-10-13" } }),
      ];
      const fake = createTodoApi({ todos, items: [BLOCK, OTHER] });
      const sidebar = await fake.api.todoGroups();
      const { keyGroups } = await import("../lib/todos");
      const groups = keyGroups(sidebar);
      const list = createBlockTodoList(
        fake.api,
        { loads: () => 0, groups: () => groups },
        { selection: () => ({ itemId: "blk", date: "2026-10-13" }), item: () => BLOCK, focusPending: () => false },
      );
      await tick();
      const [p] = list.nodes() ?? [];
      expect(p?.children.map((n) => n.id)).toEqual(["c"]); // x went with its own block
      expect(p?.children[0]?.children.map((n) => n.id)).toEqual(["g"]);
      list.collapse.collapse("p");
      list.collapse.collapse("c");
      list.reveal("g", { itemId: "blk", date: "2026-10-13" });
      expect(list.collapse.isCollapsed("p")).toBe(false);
      expect(list.collapse.isCollapsed("c")).toBe(false);
      expect(localStorage.getItem("diurna.todos.collapsed.sidebar")).toBeNull();
      await tick(); // the focus the reveal asked for happens on the next frame
      dispose();
    });
  });
});

describe("reveal", () => {
  const OPENED = { itemId: "blk", date: "2026-10-13" };

  it("focuses the todo once the opened block's list has it", async () => {
    await createRoot(async (dispose) => {
      const { list, show } = setup([linked("a", "blk")]);
      list.reveal("a", OPENED);
      show(BLOCK);
      await tick();
      expect(focusPanelTodo).toHaveBeenCalledExactlyOnceWith("a");
      dispose();
    });
  });

  it("does not focus a todo that the block's list turns out not to have", async () => {
    await createRoot(async (dispose) => {
      const { list, show, todos, bump } = setup([linked("b", "blk")]);
      list.reveal("a", OPENED);
      show(BLOCK);
      await tick();
      todos().push(linked("a", "blk")); // a later list has it, but the search is over
      bump();
      await tick();
      expect(focusPanelTodo).not.toHaveBeenCalled();
      dispose();
    });
  });

  it("forgets the request when the read fails, so a later list does not take focus", async () => {
    let failing = true;
    const fake = createTodoApi({
      items: [BLOCK],
      todos: [linked("a", "blk")],
      overrides: {
        todosForOccurrence: async (id, date) => {
          if (failing) throw new Error("disk");
          return [linked("a", id, date)];
        },
      },
    });
    const [loads, setLoads] = createSignal(0);
    await createRoot(async (dispose) => {
      const list = createBlockTodoList(
        fake.api,
        { loads, groups: () => null },
        { selection: () => OPENED, item: () => BLOCK, focusPending: () => false },
      );
      list.reveal("a", OPENED);
      await tick();
      expect(list.error()).toBe("disk");
      failing = false;
      setLoads(1);
      await tick();
      expect(list.nodes()?.map((n) => n.id)).toEqual(["a"]);
      expect(focusPanelTodo).not.toHaveBeenCalled();
      dispose();
    });
  });

  it("forgets the request when the selection moves to another occurrence", async () => {
    await createRoot(async (dispose) => {
      const { list, show } = setup([linked("a", "blk")]);
      list.reveal("a", OPENED);
      show(OTHER); // the user went elsewhere before the block was opened
      await tick();
      show(BLOCK);
      await tick();
      expect(list.nodes()?.map((n) => n.id)).toEqual(["a"]);
      expect(focusPanelTodo).not.toHaveBeenCalled();
      dispose();
    });
  });
});
