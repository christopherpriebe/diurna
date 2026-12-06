import { createUniqueId } from "solid-js";

/** Props for {@link Switch}. */
export interface SwitchProps {
  /** The accessible name (the visible On / Off text is not enough to say what is switched). */
  label: string;
  /** Whether it is on. */
  checked: boolean;
  /** The user flipped it; `checked` is the state they asked for. */
  onChange: (checked: boolean) => void;
  /** Cannot be flipped at all. */
  disabled?: boolean;
  /**
   * Cannot be flipped right now (something is in flight). Unlike `disabled` it
   * keeps the focus where it is: the control is `aria-disabled` and ignores
   * the flip.
   */
  busy?: boolean;
  /** The id of the element that describes the switch (its hint). */
  "aria-describedby"?: string;
}

/**
 * The design system's on/off switch (a 36 by 20 pill with a sliding knob),
 * a native checkbox with `role="switch"` so the keyboard and screen readers
 * get it for free, followed by the words On or Off. The state is the
 * `checked` prop: a flip that the owner refuses leaves the switch where it
 * was.
 */
export function Switch(props: SwitchProps) {
  const id = createUniqueId();
  return (
    <label class="switch-field" for={id}>
      <span class="switch">
        <input
          id={id}
          type="checkbox"
          role="switch"
          aria-label={props.label}
          aria-describedby={props["aria-describedby"]}
          checked={props.checked}
          disabled={props.disabled}
          aria-disabled={props.busy ? "true" : undefined}
          onChange={(e) => {
            if (!props.busy) props.onChange(e.currentTarget.checked);
            // The state follows the prop, not the click.
            e.currentTarget.checked = props.checked;
          }}
        />
        <span aria-hidden="true" />
      </span>
      <span class="switch-text" aria-hidden="true">
        {props.checked ? "On" : "Off"}
      </span>
    </label>
  );
}
