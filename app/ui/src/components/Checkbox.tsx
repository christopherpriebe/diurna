import { type JSX, splitProps } from "solid-js";
import { classNames } from "../lib/classNames";

/** Props for {@link Checkbox}. */
export interface CheckboxProps {
  /** Whether the box is ticked; the box always shows this, never its own click. */
  checked: boolean;
  /** The label, which is the box's accessible name. */
  children: JSX.Element;
  /** Called with the state the user asked for. The box stays as `checked` says until the owner changes it. */
  onChange: (checked: boolean) => void;
  /** Extra class on the label. */
  class?: string;
  /** Disable the box. */
  disabled?: boolean;
  /** Value for the box's `aria-keyshortcuts`: the keys that act on it besides Space. */
  keyshortcuts?: string;
}

/**
 * Design-system checkbox: ink fill when ticked, with its label (the text it
 * toggles) inside the same `<label>`. It is controlled: a click reports the
 * wanted state and the box shows it only once the owner passes it back, so a
 * refused change leaves the box as it was.
 */
export function Checkbox(props: CheckboxProps) {
  const [local] = splitProps(props, ["checked", "children", "onChange", "class", "disabled", "keyshortcuts"]);
  return (
    <label class={classNames("choice", local.class)}>
      <input
        type="checkbox"
        checked={local.checked}
        disabled={local.disabled}
        aria-keyshortcuts={local.keyshortcuts}
        onChange={(e) => {
          const box = e.currentTarget;
          const wanted = box.checked;
          box.checked = local.checked; // controlled: show the owner's state, not the click
          local.onChange(wanted);
        }}
      />
      <span class="choice-label">{local.children}</span>
    </label>
  );
}
