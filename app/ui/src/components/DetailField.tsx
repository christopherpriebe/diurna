import { type JSX, Show, createUniqueId } from "solid-js";

/** Props for {@link DetailField}. */
export interface DetailFieldProps {
  /** Visible label, also the control's accessible name. */
  label: string;
  /** CSS `grid-area` of the detail panel's field grid (`date`, `repeat`, `start`, `end`, `until`). */
  area: string;
  /** The weekday a time in the control falls on when it is not the occurrence's own day (`Tue`); shown beside the control as `(Tue)`. */
  day?: string | null;
  /** Renders the control; give it the `id` it receives so the label points at it. */
  children: (id: string) => JSX.Element;
}

/** A labelled control cell of the detail panel's field grid (mono eyebrow label above the control). */
export function DetailField(props: DetailFieldProps) {
  const id = createUniqueId();
  return (
    <div class="dp-field" style={{ "grid-area": props.area }}>
      <label class="dp-label" for={id}>
        {props.label}
      </label>
      {props.children(id)}
      <Show when={props.day}>{(day) => <span class="dp-daytag">({day()})</span>}</Show>
    </div>
  );
}
