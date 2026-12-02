import { Show, createEffect, createMemo, on, onCleanup, onMount } from "solid-js";

/** Props for {@link CommitInput}. */
export interface CommitInputProps {
  /** Element id, for the label. */
  id: string;
  /** A date, time or text field, or a multi-line `textarea` (where Enter adds a line and only leaving commits). */
  type: "date" | "time" | "text" | "textarea";
  /** Replaces the default `input dp-control` class (`textarea dp-control` for a textarea). */
  class?: string;
  /** Placeholder of a text field or textarea. */
  placeholder?: string;
  /** Applied to the typed value before it is compared and committed (a title is trimmed). */
  normalize?: (typed: string) => string;
  /** The stored value (`YYYY-MM-DD` or `HH:MM`); the field goes back to it after a commit. */
  value: string;
  /** Lower bound of a date field. */
  min?: string;
  /** Virtual keyboard of a text field that takes numbers (`decimal`); the field stays text so `6,2` can be typed. */
  inputMode?: "decimal" | "numeric";
  /** Id of the element that describes the field (its error message). */
  describedBy?: string;
  /** Accessible name when there is no `<label>` for `id` (a cell of the plan/actual grid). */
  label?: string;
  /** Disable the field. */
  disabled?: boolean;
  /** The value is refused: marked `aria-invalid`. */
  invalid?: boolean;
  /** Tooltip, for a value that may be cut short by the field's width (the stored value in full). */
  title?: string;
  /** A value is required: marked `aria-required`. */
  required?: boolean;
  /**
   * Also commit once an empty field has become whole and stayed untouched for
   * this many ms, though it still has focus. Only the first fill of a field
   * that was empty when it got focus counts: editing a time that was already
   * there (segment by segment) commits when the field is left or Enter is
   * pressed, never half-edited. Without this prop a field commits only when it
   * is left or Enter is pressed. An empty value is never committed this way.
   */
  settleMs?: number;
  /** Called with the typed value when the edit is committed, if it differs from `value`. */
  onCommit: (value: string) => Promise<unknown> | void;
}

/**
 * A date, time or text field that commits when it is left or Enter is pressed,
 * instead of on every `change` (WebKit fires one per edited segment, which
 * would send a stream of half-typed values). A `change` that arrives while the
 * field has no focus (a native picker) commits at once. Escape is left to the
 * global shortcut handler, which blurs the field and so commits, as in the
 * prototype.
 *
 * The field is not bound to `value` reactively, because a refresh must never
 * overwrite what the user is typing. Two flags decide what it may do:
 *
 * - `edited`: the user changed the text since the field last took the stored
 *   value. Only an edited field commits (tabbing through a stale field cannot
 *   send an old value), and an edited field keeps its text when `value`
 *   changes. A field that was merely focused still follows `value`.
 * - `sent`: the value handed to `onCommit` and not edited since. It makes the
 *   blur that follows an Enter a no-op instead of a second commit.
 *
 * Invariant: `sent !== null` implies `edited`. Typing sets `edited` and
 * clears `sent`; `sync` resets both and shows the stored value again. That
 * happens when a commit finishes without further typing (also after a
 * rejection, so the field is not stuck on the refused text), when the field
 * is left, and when `value` changes under an unedited field.
 */
export function CommitInput(props: CommitInputProps) {
  let el!: HTMLInputElement | HTMLTextAreaElement;
  let edited = false;
  let sent: string | null = null;

  /** The field was empty when it got focus (and has not settled since), the only case where the quiet period may commit. */
  let startedEmpty = false;

  /** Show the stored value and forget the edit. */
  const sync = () => {
    edited = false;
    sent = null;
    if (el.value !== props.value) el.value = props.value;
    // A stored value now in the field: whatever is typed next edits it and must not settle.
    if (props.value !== "") startedEmpty = false;
  };
  const focused = () => document.activeElement === el;
  let timer: ReturnType<typeof setTimeout> | undefined;
  const cancelSettle = () => {
    clearTimeout(timer);
    timer = undefined;
  };
  /** (Re)start the quiet period after which a whole value is committed. */
  const settle = () => {
    cancelSettle();
    const ms = props.settleMs;
    if (!ms || !startedEmpty) return;
    timer = setTimeout(() => {
      timer = undefined;
      if (!el.isConnected || el.value === "") return;
      // One settle per focus: whatever is typed after it is an edit of a time that is there.
      startedEmpty = false;
      void commit();
    }, ms);
  };
  onCleanup(cancelSettle);
  /** The user changed the text: it may be committed again, and a refresh must leave it alone. */
  const markEdited = () => {
    edited = true;
    sent = null;
  };

  const commit = async () => {
    cancelSettle();
    const typed = props.normalize?.(el.value) ?? el.value;
    if (!edited || typed === sent || typed === props.value) {
      if (!focused()) sync();
      return;
    }
    sent = typed;
    try {
      await props.onCommit(typed);
    } finally {
      // The panel may have moved on to another item while the commit ran. A
      // field still holding what was sent (no typing since) shows the stored
      // value again, so a rejected edit does not leave it stuck on that text.
      if (el.isConnected && (!focused() || sent === typed)) sync();
    }
  };

  onMount(() => {
    el.value = props.value;
  });
  // Only a stored value that is different counts: a parent that re-renders with the same text (a plugin update) must not wipe what is being typed.
  const stored = createMemo(() => props.value);
  createEffect(
    on(
      stored,
      () => {
        // Typing is protected by `edited`, not by focus: a field only tabbed into shows the new value.
        if (!focused() || !edited) sync();
      },
      { defer: true },
    ),
  );

  const handlers = {
    onFocus: () => {
      startedEmpty = el.value === "";
    },
    onInput: () => {
      markEdited();
      settle();
    },
    onChange: () => {
      markEdited();
      if (!focused()) void commit();
      else settle();
    },
    onBlur: () => void commit(),
  };

  return (
    <Show
      when={props.type !== "textarea"}
      fallback={
        <textarea
          ref={(node) => (el = node)}
          id={props.id}
          class={props.class ?? "textarea dp-control"}
          placeholder={props.placeholder}
          aria-label={props.label}
          aria-describedby={props.describedBy}
          aria-invalid={props.invalid ? "true" : undefined}
          aria-required={props.required ? "true" : undefined}
          title={props.title}
          spellcheck={false}
          disabled={props.disabled}
          {...handlers}
        />
      }
    >
      <input
        ref={(node) => (el = node)}
        id={props.id}
        class={props.class ?? "input dp-control"}
        type={props.type}
        placeholder={props.placeholder}
        aria-label={props.label}
        aria-describedby={props.describedBy}
        aria-invalid={props.invalid ? "true" : undefined}
        aria-required={props.required ? "true" : undefined}
        title={props.title}
        inputMode={props.inputMode}
        autocomplete="off"
        spellcheck={false}
        min={props.min}
        disabled={props.disabled}
        {...handlers}
        onKeyDown={(e) => {
          if (e.key === "Enter" && !e.isComposing) void commit();
        }}
      />
    </Show>
  );
}
