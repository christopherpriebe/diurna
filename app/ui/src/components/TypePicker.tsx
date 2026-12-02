import { For, createSignal, createUniqueId, onMount } from "solid-js";
import type { SlashCommand } from "../lib/api";
import { choiceKey } from "../lib/slashLine";
import { TypeDot } from "./TypeDot";

/** Props for {@link TypePicker}. */
export interface TypePickerProps {
  /** The types to choose from: one command each (item types, and `/todo`), in the order shown. */
  choices: readonly SlashCommand[];
  /** The key of the current type (see `choiceKey`), marked as selected; `null` for none. */
  current: string | null;
  /** The user chose `choice` (Enter, Space or a click). */
  onPick: (choice: SlashCommand) => void;
  /**
   * The picker should go away without a choice: `dismissed` after Escape (the parent puts focus back where it
   * was), `left` after Tab or when focus moved elsewhere (focus is already where the user wants it). The parent
   * should treat it as idempotent.
   */
  onClose: (why: "dismissed" | "left") => void;
  /** The accessible name of the list. */
  label?: string;
  /** The id of the list, so the control that opened it can point at it with `aria-controls`; generated when omitted. */
  id?: string;
}

/**
 * A list of item types to pick from, each with its colour dot, its label and
 * the slash command that makes it. It is a listbox that takes focus when it
 * appears: ↑ and ↓ (and Home and End) move, Enter or Space picks, Escape and
 * Tab close it, and so does focus moving elsewhere. A letter jumps to the
 * first type whose label starts with it; any plain printable key is swallowed,
 * so the page's single-key shortcuts do not fire under the picker. The parent
 * decides where it appears and puts focus back when it closes.
 *
 * It is the one picker of types: the command line's chip opens it, and so
 * does the chip in the detail panel's Type row.
 */
export function TypePicker(props: TypePickerProps) {
  const listId = props.id ?? createUniqueId();
  const optionId = (n: number) => `${listId}-${n}`;
  const [active, setActive] = createSignal(0);
  let list: HTMLUListElement | undefined;
  onMount(() => {
    setActive(Math.max(0, props.choices.findIndex((c) => choiceKey(c) === props.current)));
    list?.focus();
  });

  const move = (to: number) => {
    const n = props.choices.length;
    if (n > 0) setActive(((to % n) + n) % n);
  };

  const onKeyDown = (e: KeyboardEvent) => {
    if (e.isComposing || e.ctrlKey || e.metaKey) return;
    switch (e.key) {
      case "ArrowDown":
        move(active() + 1);
        break;
      case "ArrowUp":
        move(active() - 1);
        break;
      case "Home":
        move(0);
        break;
      case "End":
        move(props.choices.length - 1);
        break;
      case "Enter":
      case " ": {
        const choice = props.choices[active()];
        if (choice) props.onPick(choice);
        break;
      }
      case "Escape":
        props.onClose("dismissed");
        break;
      case "Tab":
        props.onClose("left");
        return; // focus moves on as usual
      default: {
        const typed = e.key.length === 1 && !e.altKey ? e.key.toLowerCase() : null;
        if (typed === null) return;
        // Type-ahead: the next type (after the active one, wrapping) whose label starts with the letter.
        const n = props.choices.length;
        const found = Array.from({ length: n }, (_, k) => (active() + 1 + k) % n).find((i) => props.choices[i]?.label.toLowerCase().startsWith(typed));
        if (found !== undefined) setActive(found);
      }
    }
    // Handled here: neither the page's shortcuts nor Escape's "close the topmost" see it.
    e.preventDefault();
    e.stopPropagation();
  };

  return (
    <ul
      ref={list}
      class="type-picker"
      id={listId}
      role="listbox"
      tabindex="-1"
      aria-label={props.label ?? "Item type"}
      aria-activedescendant={optionId(active())}
      onKeyDown={onKeyDown}
      onFocusOut={(e) => {
        if (!list?.contains(e.relatedTarget as Node | null)) props.onClose("left");
      }}
    >
      <For each={props.choices}>
        {(choice, n) => (
          <li
            id={optionId(n())}
            class={`type-picker-option${n() === active() ? " type-picker-option-active" : ""}`}
            role="option"
            aria-selected={choiceKey(choice) === props.current}
            // The list keeps focus; a click only picks.
            onMouseDown={(e) => e.preventDefault()}
            onMouseMove={() => setActive(n())}
            onClick={() => props.onPick(choice)}
          >
            <TypeDot color={choice.color} />
            <span class="type-picker-label">{choice.label}</span>
            <span class="type-picker-name">/{choice.name}</span>
          </li>
        )}
      </For>
    </ul>
  );
}
