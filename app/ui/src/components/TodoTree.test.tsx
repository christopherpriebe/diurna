import { screen, waitFor, within } from "@solidjs/testing-library";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it } from "vitest";
import { collapseKey } from "../lib/todoCollapse";
import { type RenderTreeOptions, renderTree } from "../test/renderTree";
import { makeTodo } from "../test/todoFixtures";
import { hasTodoItem, todoItem, todoLevel, twistyOf } from "../test/todoRows";

beforeEach(() => localStorage.clear());

/** `n` todos `t1` … `tn`, each a part of the one before. */
const chain = (n: number) =>
  Array.from({ length: n }, (_, i) => makeTodo(`t${i + 1}`, { text: `Level ${i + 1}`, parent_id: i === 0 ? null : `t${i}` }));

/** The report tree: Write report > (Draft > Intro, Outline), Send. */
const REPORT = [
  makeTodo("report", { text: "Write report" }),
  makeTodo("draft", { text: "Draft", parent_id: "report" }),
  makeTodo("intro", { text: "Intro", parent_id: "draft" }),
  makeTodo("outline", { text: "Outline", parent_id: "report" }),
  makeTodo("send", { text: "Send" }),
];

const item = (name: string) => todoItem(name);
/** The twisty button of the row `name`. */
const twisty = (name: string) => twistyOf(item(name));
const box = (name: string) => screen.getByRole("checkbox", { name });

describe("TodoTree structure", () => {
  it("is a list of items with a nested list around each todo's children", () => {
    renderTree(REPORT);
    const list = screen.getByRole("list", { name: "Todos" });
    expect(list).not.toHaveAttribute("role");
    const report = item("Write report");
    expect(list).toContainElement(report);
    const group = within(report).getAllByRole("list")[0] as HTMLElement;
    expect(within(group).getByRole("checkbox", { name: "Draft" })).toBeInTheDocument();
    expect(todoLevel(report)).toBe(1);
    expect(todoLevel(item("Draft"))).toBe(2);
    expect(todoLevel(item("Intro"))).toBe(3);
    expect(item("Outline").parentElement).toBe(group);
    // None of the tree roles is used: the rows are plain list items.
    for (const role of ["tree", "treeitem"]) expect(screen.queryAllByRole(role)).toHaveLength(0);
    expect(item("Write report")).not.toHaveAttribute("aria-expanded");
    expect(item("Write report")).not.toHaveAttribute("aria-level");
  });

  it("gives a todo with children a twisty button that says what it does and what it controls", () => {
    renderTree(REPORT);
    const button = screen.getByRole("button", { name: "Collapse Write report" });
    expect(button).toBe(twisty("Write report"));
    expect(button).toHaveAttribute("aria-expanded", "true");
    expect(button).toHaveAttribute("tabindex", "-1");
    const controlled = document.getElementById(button.getAttribute("aria-controls") ?? "");
    expect(controlled).toBe(within(item("Write report")).getAllByRole("list")[0]);
    // A todo without children has no twisty button.
    expect(item("Send").querySelector("button.todo-twisty")).toBeNull();
  });

  it("indents one step per level up to six, then keeps rows in place and shows the level", () => {
    renderTree(chain(8));
    const groupOf = (name: string) => within(item(name)).getAllByRole("list")[0] as HTMLElement;
    // The group below level 5 is still a step in; the one below level 6 is not.
    expect(groupOf("Level 5")).not.toHaveClass("todo-group-flat");
    expect(groupOf("Level 6")).toHaveClass("todo-group-flat");
    expect(groupOf("Level 7")).toHaveClass("todo-group-flat");
    const depth = (name: string) => item(name).querySelector(":scope > .todo-main .todo-depth");
    for (const name of ["Level 1", "Level 3", "Level 6"]) expect(depth(name)).toBeNull();
    expect(depth("Level 7")).toHaveTextContent("7");
    expect(depth("Level 8")).toHaveTextContent("8");
    expect(todoLevel(item("Level 8"))).toBe(8);
  });

  it("puts the twisty before the level badge, so deep rows do not draw them over each other", () => {
    renderTree(chain(8));
    const main = item("Level 7").querySelector(":scope > .todo-main") as HTMLElement;
    const parts = [...main.children].map((c) => (c.classList.contains("todo-twisty") ? "twisty" : c.classList.contains("todo-depth") ? "depth" : "other"));
    expect(parts.slice(0, 2)).toEqual(["twisty", "depth"]);
  });
});

describe("collapsing", () => {
  it("hides the children with the twisty and shows them again", async () => {
    renderTree(REPORT);
    await userEvent.click(screen.getByRole("button", { name: "Collapse Write report" }));
    expect(twisty("Write report")).toHaveAttribute("aria-expanded", "false");
    expect(twisty("Write report")).toHaveAccessibleName("Expand Write report");
    expect(twisty("Write report")).not.toHaveAttribute("aria-controls");
    expect(hasTodoItem("Draft")).toBe(false);
    await userEvent.click(screen.getByRole("button", { name: "Expand Write report" }));
    expect(twisty("Write report")).toHaveAttribute("aria-expanded", "true");
    expect(hasTodoItem("Draft")).toBe(true);
  });

  it("remembers the collapsed todos per surface", async () => {
    const first = renderTree(REPORT, { surface: "sidebar" });
    await userEvent.click(twisty("Write report"));
    expect(JSON.parse(localStorage.getItem(collapseKey("sidebar")) ?? "null")).toEqual(["report"]);
    expect(localStorage.getItem(collapseKey("panel"))).toBeNull();
    first.unmount();

    // The sidebar comes back collapsed, the panel expanded: each surface has its own list.
    renderTree(REPORT, { surface: "sidebar" });
    expect(twisty("Write report")).toHaveAttribute("aria-expanded", "false");
    expect(hasTodoItem("Draft")).toBe(false);
  });

  it("starts expanded on a surface that has stored nothing", () => {
    localStorage.setItem(collapseKey("sidebar"), JSON.stringify(["report"]));
    renderTree(REPORT, { surface: "panel" });
    expect(twisty("Write report")).toHaveAttribute("aria-expanded", "true");
  });

  it("still works when storage cannot be read or written", async () => {
    const broken = {
      getItem: () => {
        throw new Error("blocked");
      },
      setItem: () => {
        throw new Error("full");
      },
    };
    renderTree(REPORT, { storage: broken });
    expect(twisty("Write report")).toHaveAttribute("aria-expanded", "true");
    await userEvent.click(twisty("Write report"));
    expect(twisty("Write report")).toHaveAttribute("aria-expanded", "false");
  });

  it("ignores stored data that is not a list of ids", () => {
    localStorage.setItem(collapseKey("sidebar"), '{"report":true}');
    renderTree(REPORT);
    expect(twisty("Write report")).toHaveAttribute("aria-expanded", "true");
    localStorage.setItem(collapseKey("sidebar"), "not json");
    renderTree(REPORT);
    expect(screen.getAllByRole("checkbox", { name: "Write report" })).toHaveLength(2);
  });
});

describe("keys", () => {
  it("collapses with ← and expands with →", async () => {
    renderTree(REPORT);
    box("Write report").focus();
    await userEvent.keyboard("{ArrowLeft}");
    expect(twisty("Write report")).toHaveAttribute("aria-expanded", "false");
    await userEvent.keyboard("{ArrowRight}");
    expect(twisty("Write report")).toHaveAttribute("aria-expanded", "true");
    // → on an expanded todo goes into its children; ← on a leaf goes up to its parent.
    await userEvent.keyboard("{ArrowRight}");
    expect(box("Draft")).toHaveFocus();
    await userEvent.keyboard("{ArrowLeft}"); // Draft is expanded: collapses first
    expect(twisty("Draft")).toHaveAttribute("aria-expanded", "false");
    await userEvent.keyboard("{ArrowLeft}");
    expect(box("Write report")).toHaveFocus();
  });

  it("keeps ←/→ on the row's other controls from reaching the calendar", async () => {
    renderTree(REPORT);
    const seen: string[] = [];
    const listener = (e: KeyboardEvent) => seen.push(e.key);
    document.addEventListener("keydown", listener);
    try {
      for (const name of ["Edit Send", "Delete Send", "Add subtask to Send"]) {
        screen.getByRole("button", { name }).focus();
        await userEvent.keyboard("{ArrowRight}{ArrowLeft}");
      }
      expect(seen).toEqual([]);
      // The checkbox of a leaf with nothing to collapse still lets the key through to the calendar.
      box("Send").focus();
      await userEvent.keyboard("{ArrowRight}");
      expect(seen).toEqual(["ArrowRight"]);
    } finally {
      document.removeEventListener("keydown", listener);
    }
  });

  it("indents under the previous sibling with Alt+→", async () => {
    const { actions } = renderTree(REPORT);
    box("Outline").focus();
    await userEvent.keyboard("{Alt>}{ArrowRight}{/Alt}");
    expect(actions.move).toHaveBeenCalledExactlyOnceWith("outline", "draft");
  });

  it("does nothing for Alt+→ on the first sibling", async () => {
    const { actions } = renderTree(REPORT);
    box("Draft").focus();
    await userEvent.keyboard("{Alt>}{ArrowRight}{/Alt}");
    box("Write report").focus();
    await userEvent.keyboard("{Alt>}{ArrowRight}{/Alt}");
    expect(actions.move).not.toHaveBeenCalled();
  });

  it("outdents to the parent's level with Alt+←", async () => {
    const { actions } = renderTree(REPORT);
    box("Intro").focus();
    await userEvent.keyboard("{Alt>}{ArrowLeft}{/Alt}");
    expect(actions.move).toHaveBeenLastCalledWith("intro", "report"); // Draft's parent
    box("Outline").focus();
    await userEvent.keyboard("{Alt>}{ArrowLeft}{/Alt}");
    expect(actions.move).toHaveBeenLastCalledWith("outline", null); // Write report is a root
    box("Write report").focus();
    await userEvent.keyboard("{Alt>}{ArrowLeft}{/Alt}");
    expect(actions.move).toHaveBeenCalledTimes(2); // a root cannot go further out
  });

  it("expands the new parent and puts focus on the moved row once it is drawn there", async () => {
    const { collapse, actions } = renderTree(REPORT, { redrawAfter: 40 });
    collapse.collapse("draft");
    box("Outline").focus();
    await userEvent.keyboard("{Alt>}{ArrowRight}{/Alt}");
    await waitFor(() => expect(collapse.isCollapsed("draft")).toBe(false));
    // The old row is still there until the lists are redrawn; focus must not stay with it nor be taken from the neighbour early.
    await waitFor(() => expect(item("Outline").parentElement?.closest("li.todo")).toBe(item("Draft")));
    await waitFor(() => expect(box("Outline")).toHaveFocus());
    expect(actions.move).toHaveBeenCalledExactlyOnceWith("outline", "draft");
  });

  it("follows an outdented row to its new place", async () => {
    renderTree(REPORT, { redrawAfter: 40 });
    box("Intro").focus();
    await userEvent.keyboard("{Alt>}{ArrowLeft}{/Alt}");
    await waitFor(() => expect(item("Intro").parentElement?.closest("li.todo")).toBe(item("Write report")));
    await waitFor(() => expect(box("Intro")).toHaveFocus());
  });

  it("leaves focus and a collapsed target alone when the move is refused", async () => {
    const options: RenderTreeOptions = { moved: false };
    const { collapse } = renderTree(REPORT, options);
    collapse.collapse("draft");
    box("Outline").focus();
    await userEvent.keyboard("{Alt>}{ArrowRight}{/Alt}");
    expect(box("Outline")).toHaveFocus();
    expect(collapse.isCollapsed("draft")).toBe(true);
  });
});

describe("indent and outdent buttons", () => {
  const button = (verb: "Indent" | "Outdent", name: string) => screen.queryByRole("button", { name: `${verb} ${name}` });

  it("move a todo to the same target as Alt+→ and Alt+←", async () => {
    const { actions } = renderTree(REPORT);
    await userEvent.click(button("Indent", "Outline") as HTMLElement);
    expect(actions.move).toHaveBeenLastCalledWith("outline", "draft");
    await userEvent.click(button("Outdent", "Intro") as HTMLElement);
    expect(actions.move).toHaveBeenLastCalledWith("intro", "report");
    await userEvent.click(button("Outdent", "Outline") as HTMLElement);
    expect(actions.move).toHaveBeenLastCalledWith("outline", null);
    expect(actions.move).toHaveBeenCalledTimes(3);
  });

  it("are hidden for a first sibling and a root, as the keys do nothing there", () => {
    renderTree(REPORT);
    for (const name of ["Draft", "Intro", "Write report"]) expect(button("Indent", name), `indent ${name}`).toBeNull();
    for (const name of ["Write report", "Send"]) expect(button("Outdent", name), `outdent ${name}`).toBeNull();
    expect(button("Indent", "Send")).not.toBeNull();
    expect(button("Indent", "Outline")).not.toBeNull();
  });

  it("put focus on the moved row, as the keyboard does", async () => {
    renderTree(REPORT, { redrawAfter: 40 });
    await userEvent.click(button("Outdent", "Intro") as HTMLElement);
    await waitFor(() => expect(item("Intro").parentElement?.closest("li.todo")).toBe(item("Write report")));
    await waitFor(() => expect(box("Intro")).toHaveFocus());
  });

  it("follow the panel's rules for roots with a parent that is not drawn", () => {
    const talk = [
      makeTodo("talk", { text: "Talk", parent_id: "event" }),
      makeTodo("slides", { text: "Slides", parent_id: "talk" }),
      makeTodo("agenda", { text: "Agenda", parent_id: "plan" }),
      makeTodo("event", { text: "Event" }),
      makeTodo("plan", { text: "Plan" }),
    ];
    const parents = new Map(talk.map((t) => [t.id, t.parent_id]));
    renderTree(talk, { only: ["slides", "agenda"], parentOf: (id) => parents.get(id) });
    expect(button("Indent", "Agenda")).toBeNull(); // the sibling above is in another tree
    expect(button("Outdent", "Slides")).not.toBeNull();
  });
});

describe("a list of roots that have a parent that is not drawn (the panel's)", () => {
  /** Talk > Slides, Notes; Plan > Agenda. The panel draws Slides, Notes and Agenda as roots. */
  const TREES = [
    makeTodo("talk", { text: "Talk", parent_id: "event" }),
    makeTodo("slides", { text: "Slides", parent_id: "talk" }),
    makeTodo("notes", { text: "Notes", parent_id: "talk" }),
    makeTodo("agenda", { text: "Agenda", parent_id: "plan" }),
    makeTodo("event", { text: "Event" }),
    makeTodo("plan", { text: "Plan" }),
  ];
  const parents = new Map(TREES.map((t) => [t.id, t.parent_id]));
  const parentOf = (id: string) => parents.get(id);

  it("indents under the sibling above only when both have the same parent", async () => {
    const { actions } = renderTree(TREES, { only: ["slides", "notes", "agenda"], parentOf });
    box("Slides").focus();
    await userEvent.keyboard("{Alt>}{ArrowRight}{/Alt}");
    box("Notes").focus();
    await userEvent.keyboard("{Alt>}{ArrowRight}{/Alt}");
    expect(actions.move).toHaveBeenCalledExactlyOnceWith("notes", "slides");
    // Agenda follows Notes, but belongs to another tree: it cannot go under it.
    box("Agenda").focus();
    await userEvent.keyboard("{Alt>}{ArrowRight}{/Alt}");
    expect(actions.move).toHaveBeenCalledTimes(1);
  });

  it("outdents to the real grandparent, and not at all when the lists do not know it", async () => {
    const { actions } = renderTree(TREES, { only: ["slides", "agenda"], parentOf });
    box("Slides").focus();
    await userEvent.keyboard("{Alt>}{ArrowLeft}{/Alt}");
    expect(actions.move).toHaveBeenLastCalledWith("slides", "event"); // Slides is in Talk, which is in Event
    box("Agenda").focus();
    await userEvent.keyboard("{Alt>}{ArrowLeft}{/Alt}");
    expect(actions.move).toHaveBeenLastCalledWith("agenda", null); // Plan is a root
    expect(actions.move).toHaveBeenCalledTimes(2);
  });

  it("offers no outdent for a root whose parent is unknown, or without a way to ask", async () => {
    const unknown = renderTree(TREES, { only: ["slides"], parentOf: () => undefined });
    box("Slides").focus();
    await userEvent.keyboard("{Alt>}{ArrowLeft}{/Alt}");
    expect(unknown.actions.move).not.toHaveBeenCalled();
    unknown.unmount();
    const blind = renderTree(TREES, { only: ["slides"] });
    box("Slides").focus();
    await userEvent.keyboard("{Alt>}{ArrowLeft}{/Alt}");
    expect(blind.actions.move).not.toHaveBeenCalled();
  });

  it("outdents a nested row of such a list to its parent's level as usual", async () => {
    const { actions } = renderTree(TREES, { only: ["talk"], parentOf });
    box("Slides").focus();
    await userEvent.keyboard("{Alt>}{ArrowLeft}{/Alt}");
    expect(actions.move).toHaveBeenLastCalledWith("slides", "event");
  });
});

describe("subtasks", () => {
  it("adds a subtask under the row through the editor", async () => {
    const { actions } = renderTree(REPORT);
    await userEvent.click(screen.getByRole("button", { name: "Add subtask to Send" }));
    const input = await screen.findByRole("textbox", { name: "Text of the new subtask of Send" });
    await userEvent.type(input, "Reply to Maya{Enter}");
    expect(actions.addChild).toHaveBeenCalledExactlyOnceWith("send", {
      text: "Reply to Maya",
      due: null,
      priority: null,
      estimate_min: null,
    });
  });

  it("expands a collapsed todo before its subtask is typed", async () => {
    const { collapse } = renderTree(REPORT);
    collapse.collapse("report");
    await userEvent.click(screen.getByRole("button", { name: "Add subtask to Write report" }));
    expect(collapse.isCollapsed("report")).toBe(false);
    const editor = await screen.findByRole("group", { name: "New subtask of Write report" });
    expect(item("Write report")).toContainElement(editor);
    expect(within(item("Write report")).getByRole("checkbox", { name: "Draft" })).toBeInTheDocument();
  });

  it("ticks, edits and deletes through the actions", async () => {
    const { actions } = renderTree(REPORT);
    await userEvent.click(box("Intro"));
    expect(actions.setDone).toHaveBeenCalledWith("intro", true);
    await userEvent.click(screen.getByRole("button", { name: "Delete Intro" }));
    expect(actions.remove).toHaveBeenCalledWith("intro");
    await userEvent.click(screen.getByRole("button", { name: "Edit Intro" }));
    await userEvent.type(await screen.findByRole("textbox", { name: "Text of Intro" }), "!{Enter}");
    expect(actions.update).toHaveBeenCalledExactlyOnceWith("intro", {
      text: "Intro!",
      due: null,
      priority: null,
      estimate_min: null,
    });
  });
});
