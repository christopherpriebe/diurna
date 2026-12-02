import { describe, expect, it } from "vitest";
import cases from "../../../../crates/diurna-store/tests/todo_tree_cases.json";
import { expectKnownKeys, expectUniqueNames } from "../test/caseKeys";
import type { Item, Priority, Todo, TodoNode } from "../lib/api";
import { makeTodo } from "../test/todoFixtures";
import type { DemoState } from "./store";
import { todoGroups } from "./todoLists";

/** One todo of a scenario of the shared file `Store::todo_groups` runs too (`crates/diurna-store/tests/todo_tree_cases.rs`). */
interface TodoSpec {
  name: string;
  parent?: string;
  done?: boolean;
  /** When it was completed (epoch ms, 0 if not given); a todo below a done one listed before it has the ancestor's. */
  done_at?: number;
  due?: string;
  priority?: Priority;
  estimate_min?: number;
  link?: string;
}

interface NodeFacts {
  effective_due: string | null;
  effective_priority: Priority;
  parts_min: number | null;
  unestimated_parts: number;
  covered_by: string | null;
  /** The names of the node's children, in order. */
  children: string[];
}

interface Scenario {
  name: string;
  blocks: { name: string; date: string; start: number; dur: number }[];
  todos: TodoSpec[];
  expected: {
    carried: string[];
    inbox: string[];
    scheduled: string[];
    done_recent: string[];
    open_count: number;
    done_count: number;
    nodes: Record<string, NodeFacts>;
  };
}

const file = cases as unknown as { today: string; now_min: number; scenarios: Scenario[] };

/** The node of every todo below `trees`, by todo id (the scenario's names are the ids). */
function collect(trees: readonly TodoNode[], into: Map<string, TodoNode> = new Map()): Map<string, TodoNode> {
  for (const node of trees) {
    into.set(node.todo.id, node);
    collect(node.children, into);
  }
  return into;
}

const ids = (trees: readonly TodoNode[]): string[] => trees.map((n) => n.todo.id);

describe("todo_tree_cases_json_matches: the demo's todo forest matches todo_tree_cases.json", () => {
  it("has the scenarios", () => {
    expect(file.scenarios.length).toBeGreaterThan(10);
    expectUniqueNames(file.scenarios);
    for (const s of file.scenarios) {
      expectKnownKeys(s, ["name", "note", "blocks", "todos", "expected"], s.name);
      for (const b of s.blocks) expectKnownKeys(b, ["name", "date", "start", "dur"], `${s.name}/${b.name}`);
      for (const t of s.todos) expectKnownKeys(t, ["name", "parent", "done", "done_at", "due", "priority", "estimate_min", "link"], `${s.name}/${t.name}`);
      expectKnownKeys(s.expected, ["carried", "inbox", "scheduled", "done_recent", "open_count", "done_count", "nodes"], s.name);
      for (const [n, facts] of Object.entries(s.expected.nodes)) {
        expectKnownKeys(facts, ["effective_due", "effective_priority", "parts_min", "unestimated_parts", "covered_by", "children"], `${s.name}/${n}`);
      }
    }
  });

  it.each(file.scenarios.map((s) => [s.name, s] as const))("%s", (_name, s) => {
    const dates = new Map(s.blocks.map((b) => [b.name, b.date]));
    const items = s.blocks.map((b) => ({ id: b.name, title: b.name, date: b.date, start_min: b.start, dur_min: b.dur }) as unknown as Item);
    // The store completes a todo's open descendants with it, so one listed below a done todo has that todo's time.
    const doneAt = new Map<string, number>();
    const todos: Todo[] = s.todos.map((t) => {
      if (t.done) doneAt.set(t.name, (t.parent ? doneAt.get(t.parent) : undefined) ?? t.done_at ?? 0);
      return makeTodo(t.name, {
        parent_id: t.parent ?? null,
        done: t.done ?? false,
        done_at: doneAt.get(t.name) ?? null,
        due: t.due ?? null,
        priority: t.priority ?? null,
        estimate_min: t.estimate_min ?? null,
        link: t.link ? { item_id: t.link, date: dates.get(t.link) ?? "" } : null,
      });
    });
    const groups = todoGroups({ items, todos } as unknown as DemoState, file.today, file.now_min);
    const want = s.expected;
    expect(ids(groups.carried_trees)).toEqual(want.carried);
    expect(ids(groups.inbox_trees)).toEqual(want.inbox);
    expect(ids(groups.scheduled_trees)).toEqual(want.scheduled);
    expect(ids(groups.done_recent_trees)).toEqual(want.done_recent);
    expect(groups.done_count).toBe(want.done_count);
    expect(groups.open_count).toBe(want.open_count);

    const nodes = collect([...groups.carried_trees, ...groups.inbox_trees, ...groups.scheduled_trees, ...groups.done_recent_trees]);
    for (const [name, facts] of Object.entries(want.nodes)) {
      const node = nodes.get(name);
      expect(node, name).toBeDefined();
      expect(
        {
          effective_due: node?.effective_due,
          effective_priority: node?.effective_priority,
          parts_min: node?.parts_min,
          unestimated_parts: node?.unestimated_parts,
          covered_by: node?.covered_by?.block_title ?? null,
          children: ids(node?.children ?? []),
        },
        name,
      ).toEqual(facts);
    }
  });
});
