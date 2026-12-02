import { type JSX, Show, createMemo, createSignal, createUniqueId, onCleanup } from "solid-js";
import type { TaskFields, Todo, TodoNode } from "../lib/api";
import { classNames } from "../lib/classNames";
import type { DateString } from "../lib/dates";
import { ownCheckbox, rescueFocusFromRemoval } from "../lib/focus";
import { type FillNote, type ParentValues, hasChips, todoFacts } from "../lib/todoChips";
import { TODO_ALT_KEYS, TODO_PLAIN_KEYS, type TodoKeyAction } from "../lib/shortcuts";
import { Checkbox } from "./Checkbox";
import { TaskEditor } from "./TaskEditor";
import { TodoChips } from "./TodoChips";

/** The deepest level that is still drawn one step further in; rows below it stay put and show their level as a number. */
export const INDENT_LEVELS = 6;

/** The `KeyboardEvent.key` that triggers `action` in the todo key tables, with `Alt+` in front for the Alt table. */
function keyShortcut(action: TodoKeyAction): string | undefined {
  const plain = Object.keys(TODO_PLAIN_KEYS).find((key) => TODO_PLAIN_KEYS[key] === action);
  if (plain !== undefined) return plain;
  const alt = Object.keys(TODO_ALT_KEYS).find((key) => TODO_ALT_KEYS[key] === action);
  return alt === undefined ? undefined : `Alt+${alt}`;
}

/**
 * A quiet tool button for a move that Alt+←/→ also does (⇤ outdent, ⇥ indent). Not in the tab order: the key works from
 * any control of the row. Named "`verb` `todoText`" for screen readers; the glyph itself is hidden from them.
 */
function MoveButton(props: {
  verb: "Indent" | "Outdent";
  glyph: string;
  action: TodoKeyAction;
  title: string;
  todoText: string;
  onClick: () => void;
}) {
  return (
    <button
      type="button"
      class="linkbtn todo-tool"
      tabindex={-1}
      aria-label={`${props.verb} ${props.todoText}`}
      aria-keyshortcuts={keyShortcut(props.action)}
      title={props.title}
      onClick={() => props.onClick()}
    >
      <span aria-hidden="true">{props.glyph}</span>
    </button>
  );
}

/** Props for {@link TodoRow}. */
export interface TodoRowProps {
  /** The todo with its tree facts; its text labels the checkbox, its children are only counted (the tree draws them). */
  node: TodoNode;
  /** Today, for the wording of the due date and whether it is overdue. */
  today: DateString;
  /** The todos above this one, root first: where an inherited due date or priority comes from. */
  ancestors?: readonly Todo[];
  /** The level in the tree, 1 for a root; deeper than {@link INDENT_LEVELS} shows the level as a number. */
  level?: number;
  /**
   * What the parent drawn above this row has. A due date or priority equal to
   * it is not repeated here. Left out when the parent is not drawn (a root of
   * the panel's list): the inherited values are then shown, muted.
   */
  parent?: ParentValues | null;
  /** "Split todos longer than", in minutes; `null` (the default) is off. An open leaf with a longer estimate gets the "Too long" chip. */
  splitThreshold?: number | null;
  /** Why the fill does not place this leaf of the pool (no estimate, no block with room), as one more chip. */
  fill?: FillNote | null;
  /** On a collapsed parent: how many proposals the fill has for todos inside it (shown as "+n proposed"). */
  hiddenProposals?: number;
  /**
   * Whether the children are shown (`true`), hidden (`false`) or there are none
   * to show (left out). Gives the twisty its `aria-expanded` and the ▸/▾ mark.
   */
  expanded?: boolean;
  /** Show or hide the children (the twisty button, and ←/→ on the checkbox). */
  onToggle?: () => void;
  /** Make sure the children are shown (before a subtask is typed). */
  onExpand?: () => void;
  /** Indent under the previous sibling (Alt+→); left out when there is none. */
  onIndent?: () => void;
  /** Move up to the parent's level (Alt+←); left out for a root. */
  onOutdent?: () => void;
  /** Called with the done state the user asked for. */
  onDone: (done: boolean) => void;
  /** A second line under the text (where the todo is, and what to do about it). */
  meta?: JSX.Element;
  /** A control on the right of the text (the panel's Remove). */
  action?: JSX.Element;
  /**
   * Save changed fields from the editor (one call; the text is trimmed and
   * not blank). Giving it adds the "Edit" button.
   */
  onUpdate?: (fields: TaskFields) => void;
  /** Add a subtask with these fields. Giving it adds the "+ subtask" button. */
  onAddChild?: (fields: TaskFields) => void;
  /** Delete the todo (and its subtasks). Giving it adds the "Delete" button. */
  onDelete?: () => void;
  /** The children's rows (a nested list is drawn around them while `expanded`). */
  children?: JSX.Element;
}

/**
 * One todo as a list item: a checkbox labelled by the todo's text (struck
 * through when done), the chips on one line (due date, priority, estimate or
 * guess against parts, subtasks done), an optional meta line and action, and
 * its children as a nested list below. If the row is removed while focus is
 * inside it, focus moves on once the lists have updated (see
 * `rescueFocusFromRemoval`) instead of falling back to the page.
 *
 * Keys, on the row's checkbox: → shows the children (or enters them), ←
 * hides them (or goes up to the parent). Alt+→ indents and Alt+← outdents from
 * any of the row's own controls. Both are handled here and do not bubble, so
 * the calendar's ←/→ shortcuts do not also react; the row's other controls
 * (Edit, ×, + subtask, the twisty) swallow a plain ←/→ for the same reason.
 * The twisty is a button for the mouse and for screen readers; it is not in
 * the tab order (the checkbox's keys do the same).
 *
 * With `onIndent` and `onOutdent` the tools also have quiet "⇥" and "⇤"
 * buttons, named "Indent …" and "Outdent …". They are offered exactly when
 * Alt+→ and Alt+← would act and call the same handlers, so a move keeps focus
 * the same way. Like the twisty they are not in the tab order: the keys work
 * from any control of the row. The checkbox's `aria-keyshortcuts` lists only
 * the keys that do something on this row.
 *
 * With `onUpdate` the todo can be edited in place: the "Edit" button (quiet,
 * shown on hover and focus, always reachable by Tab) opens the
 * {@link TaskEditor} where the text was. There is no double-click on the
 * text: its first click already ticks the box, which moves the row to another
 * section. With `onAddChild` a "+ subtask" button opens the editor for a new
 * child under the row. A "Too long" row (see `splitThreshold`) has a "Split…"
 * button beside its warning that opens the same editor; the child is created
 * when it is saved, and the warning goes once the todo has open subtasks.
 * Closing that editor with a key puts focus back on the button that opened it.
 * With `onDelete` an "×" button deletes the todo (undoable, so it does not
 * ask).
 */
export function TodoRow(props: TodoRowProps) {
  let row: HTMLLIElement | undefined;
  let editButton: HTMLButtonElement | undefined;
  let addButton: HTMLButtonElement | undefined;
  onCleanup(() => rescueFocusFromRemoval(row));

  const todo = () => props.node.todo;
  const level = () => props.level ?? 1;
  const groupId = createUniqueId();
  const facts = createMemo(() => todoFacts(props.node, props.ancestors ?? [], props.today, props.parent ?? null, props.splitThreshold ?? null, props.fill ?? null, props.hiddenProposals ?? 0));
  const hasChildren = () => props.node.children.length > 0;
  /** The keys that do something on this row's checkbox, for `aria-keyshortcuts` (what {@link onKeyDown} would handle). */
  const checkboxKeys = () => {
    const doing: TodoKeyAction[] = [];
    if (hasChildren()) doing.push("expandTodo");
    if ((hasChildren() && props.expanded === true) || props.parent != null) doing.push("collapseTodo");
    if (props.onIndent) doing.push("indentTodo");
    if (props.onOutdent) doing.push("outdentTodo");
    const keys = doing.flatMap((action) => keyShortcut(action) ?? []);
    return keys.length > 0 ? keys.join(" ") : undefined;
  };

  const [editing, setEditing] = createSignal(false);
  const [adding, setAdding] = createSignal(false);
  /** Which button opened the new-subtask editor, so closing it gives focus back to that one. */
  let opener: "subtask" | "split" = "subtask";
  /** Open the editor for a new subtask (the "+ subtask" and "Split…" buttons). */
  const startAdding = (from: typeof opener) => {
    opener = from;
    props.onExpand?.();
    setAdding(true);
  };
  /** The "Split…" button in the chip line, if it is shown (it is not once the todo has open subtasks). */
  const splitButton = () => row?.querySelector<HTMLButtonElement>(":scope > .todo-chips .todo-split") ?? undefined;
  /** Where focus goes when the new-subtask editor closes; "+ subtask" when "Split…" is gone because the todo is no longer too long. */
  const addOpener = () => (opener === "split" ? splitButton() : undefined) ?? addButton;

  /** The editor closed: put focus back on the button that opened it when a key or button closed it (the button is shown again only now). */
  const closeEditor = (button: () => HTMLButtonElement | undefined, refocus: boolean, set: (open: boolean) => void) => {
    set(false);
    if (refocus) queueMicrotask(() => button()?.focus());
  };

  /** Handle ←/→ and Alt+←/→ pressed on the row's own controls. */
  const onKeyDown = (e: KeyboardEvent) => {
    if (e.isComposing || e.ctrlKey || e.metaKey || e.shiftKey) return;
    const action = (e.altKey ? TODO_ALT_KEYS : TODO_PLAIN_KEYS)[e.key];
    if (typeof action !== "string") return;
    const target = e.target;
    if (!(target instanceof HTMLElement) || target.closest("li.todo") !== row) return;
    if (target.closest(".task-editor")) return;
    const onCheckbox = target === ownCheckbox(row);
    let handled = false;
    if (e.altKey) {
      const move = action === "indentTodo" ? props.onIndent : props.onOutdent;
      handled = move !== undefined;
      move?.();
    } else if (!onCheckbox) {
      // The other controls of the row keep the arrow keys from changing the week.
      e.stopPropagation();
    } else if (action === "expandTodo") {
      if (hasChildren()) {
        handled = true;
        if (props.expanded === false) props.onToggle?.();
        else ownCheckbox(row?.querySelector(":scope > .todo-group > li.todo"))?.focus();
      }
    } else if (hasChildren() && props.expanded) {
      handled = true;
      props.onToggle?.();
    } else {
      const parent = ownCheckbox(row?.parentElement?.closest("li.todo"));
      handled = parent !== null;
      parent?.focus();
    }
    if (handled) {
      e.preventDefault();
      e.stopPropagation();
    }
  };

  return (
    <li
      ref={row}
      data-todo-id={todo().id}
      class={classNames("todo", todo().done && "todo-done")}
      on:keydown={onKeyDown}
    >
      <div class="todo-main">
        <Show
          when={hasChildren()}
          fallback={<span class="todo-twisty todo-twisty-none" aria-hidden="true" />}
        >
          <button
            type="button"
            class="todo-twisty"
            tabindex={-1}
            aria-expanded={props.expanded === true}
            aria-controls={props.expanded === true ? groupId : undefined}
            aria-label={`${props.expanded === true ? "Collapse" : "Expand"} ${todo().text}`}
            onClick={() => props.onToggle?.()}
          >
            <span aria-hidden="true">{props.expanded === true ? "▾" : "▸"}</span>
          </button>
        </Show>
        <Show when={level() > INDENT_LEVELS}>
          <span class="todo-depth" title={`Level ${level()}`} aria-hidden="true">
            {level()}
          </span>
        </Show>
        <Show
          when={editing()}
          fallback={
            <Checkbox checked={todo().done} onChange={props.onDone} keyshortcuts={checkboxKeys()}>
              {todo().text}
            </Checkbox>
          }
        >
          <TaskEditor
            mode="edit"
            todo={todo()}
            onSave={(fields) => props.onUpdate?.(fields)}
            onClose={(refocus) => closeEditor(() => editButton, refocus, setEditing)}
          />
        </Show>
        {props.action}
        <Show when={!editing() && (props.onUpdate || props.onAddChild || props.onDelete || props.onIndent || props.onOutdent)}>
          <span class="todo-tools">
            <Show when={props.onUpdate}>
              <button
                ref={editButton}
                type="button"
                class="linkbtn todo-tool"
                aria-label={`Edit ${todo().text}`}
                onClick={() => setEditing(true)}
              >
                Edit
              </button>
            </Show>
            <Show when={props.onOutdent}>
              {(move) => (
                <MoveButton
                  verb="Outdent"
                  glyph="⇤"
                  action="outdentTodo"
                  title="Outdent to the level of its parent (Alt+←)"
                  todoText={todo().text}
                  onClick={move()}
                />
              )}
            </Show>
            <Show when={props.onIndent}>
              {(move) => (
                <MoveButton
                  verb="Indent"
                  glyph="⇥"
                  action="indentTodo"
                  title="Indent under the previous todo (Alt+→)"
                  todoText={todo().text}
                  onClick={move()}
                />
              )}
            </Show>
            <Show when={props.onDelete}>
              <button
                type="button"
                class="linkbtn todo-tool"
                aria-label={`Delete ${todo().text}`}
                onClick={() => props.onDelete?.()}
              >
                ×
              </button>
            </Show>
            <Show when={props.onAddChild}>
              <button
                ref={addButton}
                type="button"
                class="linkbtn todo-tool"
                aria-label={`Add subtask to ${todo().text}`}
                onClick={() => startAdding("subtask")}
              >
                + subtask
              </button>
            </Show>
          </span>
        </Show>
      </div>
      <Show when={!editing() && hasChips(facts())}>
        <TodoChips facts={facts()} todoText={todo().text} onSplit={props.onAddChild && !adding() ? () => startAdding("split") : undefined} />
      </Show>
      <Show when={props.meta}>
        <div class="todo-meta">{props.meta}</div>
      </Show>
      <Show when={props.expanded === true || adding()}>
        <ul id={groupId} class={classNames("todo-group", level() >= INDENT_LEVELS && "todo-group-flat")}>
          {props.children}
          <Show when={adding()}>
            <li class="todo-new">
              <TaskEditor
                mode="child"
                todo={todo()}
                onSave={(fields) => props.onAddChild?.(fields)}
                onClose={(refocus) => closeEditor(addOpener, refocus, setAdding)}
              />
            </li>
          </Show>
        </ul>
      </Show>
    </li>
  );
}
