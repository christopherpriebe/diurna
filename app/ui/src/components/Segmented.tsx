import { For } from "solid-js";
import { classNames } from "../lib/classNames";
import { Kbd } from "./Kbd";

/** One choice of a {@link Segmented} control. */
export interface SegmentedOption<T extends string> {
  /** Value passed to `onChange`. */
  value: T;
  /** Visible text, also the accessible name. */
  label: string;
  /** Shortcut key shown as a key cap; decorative, so give the real shortcut via `shortcut`. */
  hint?: string;
  /** Value for `aria-keyshortcuts`. */
  shortcut?: string;
  /** Tooltip, for a label that may be cut short. */
  title?: string;
}

/** Props for {@link Segmented}. */
export interface SegmentedProps<T extends string> {
  /** The choices, in order. */
  options: readonly SegmentedOption<T>[];
  /** The chosen value. */
  value: T;
  /** Called with the new value when the user picks another option. */
  onChange: (value: T) => void;
  /** Accessible name of the group. */
  "aria-label": string;
  /** Id of the element that describes the group (a hint). */
  "aria-describedby"?: string;
  /** Extra class on the group. */
  class?: string;
  /** Delete or Backspace on an option calls this (to unset the value); the group advertises the keys. */
  onClear?: () => void;
  /** Arrow keys wrap from the last option to the first and back (default); `false` stops at the ends (a scale). */
  wrap?: boolean;
  /** No option can be chosen. */
  disabled?: boolean;
  /**
   * `scale` draws the options as a row of steps in which every one up to the
   * chosen one is filled (a rating, like the design's effort); keyboard use is
   * the same.
   */
  variant?: "scale";
}

/**
 * Design-system segmented control as a radio group: only the chosen option is
 * in the tab order, and the arrow keys move to the neighbouring option and
 * choose it (Home and End jump to the ends). A `value` that matches no option
 * leaves nothing checked, and the first option takes the tab stop. Key presses
 * it handles do not bubble, so global shortcuts do not also react to them.
 */
export function Segmented<T extends string>(props: SegmentedProps<T>) {
  const buttons: HTMLButtonElement[] = [];
  const checkedIndex = () => props.options.findIndex((o) => o.value === props.value);

  const move = (to: number) => {
    if (props.wrap === false && (to < 0 || to >= props.options.length)) return;
    const option = props.options[(to + props.options.length) % props.options.length];
    if (!option) return;
    props.onChange(option.value);
    buttons[props.options.indexOf(option)]?.focus();
  };

  const onKeyDown = (e: KeyboardEvent, index: number) => {
    if (e.metaKey || e.ctrlKey || e.altKey) return;
    if (props.onClear && (e.key === "Delete" || e.key === "Backspace")) {
      e.preventDefault();
      e.stopPropagation();
      props.onClear();
      return;
    }
    const target =
      e.key === "ArrowRight" || e.key === "ArrowDown"
        ? index + 1
        : e.key === "ArrowLeft" || e.key === "ArrowUp"
          ? index - 1
          : e.key === "Home"
            ? 0
            : e.key === "End"
              ? props.options.length - 1
              : null;
    if (target === null) return;
    e.preventDefault();
    e.stopPropagation();
    move(target);
  };

  return (
    <div
      class={classNames("segmented", props.variant === "scale" && "segmented-scale", props.class)}
      role="radiogroup"
      aria-label={props["aria-label"]}
      aria-describedby={props["aria-describedby"]}
      aria-keyshortcuts={props.onClear ? "Delete Backspace" : undefined}
    >
      <For each={props.options}>
        {(option, index) => {
          const checked = () => option.value === props.value;
          return (
            <button
              type="button"
              role="radio"
              aria-checked={checked()}
              aria-keyshortcuts={option.shortcut}
              title={option.title}
              tabIndex={checked() || (checkedIndex() < 0 && index() === 0) ? 0 : -1}
              disabled={props.disabled}
              data-reached={props.variant === "scale" && index() <= checkedIndex() ? "true" : undefined}
              ref={(el) => {
                buttons[index()] = el;
              }}
              onClick={() => props.onChange(option.value)}
              on:keydown={(e) => onKeyDown(e, index())}
            >
              <span>{option.label}</span>
              {option.hint ? <Kbd aria-hidden="true">{option.hint}</Kbd> : null}
            </button>
          );
        }}
      </For>
    </div>
  );
}
