import { Show, createUniqueId } from "solid-js";
import { type DateString, formatDayShort } from "../lib/dates";
import type { Logged, NoteKind } from "../state/detail";
import { CommitInput } from "./CommitInput";

/** Props for {@link NotesSection}. */
export interface NotesSectionProps {
  /** The notes stored for the occurrence. */
  logged: Logged;
  /** Whether the item repeats: it has a note for the day and one for every day. */
  recurring: boolean;
  /** The shown occurrence's day. */
  date: DateString;
  /** Save a note; resolves to whether it was accepted. A blank body removes the note. */
  onSave: (kind: NoteKind, body: string) => Promise<boolean>;
}

/**
 * The "Notes" part of the panel. A repeating item has "This day" (only the
 * shown day) and "Every day" (the series); a one-off has a single note. Each
 * note saves when its field is left, and a blank one is removed.
 */
export function NotesSection(props: NotesSectionProps) {
  const headingId = createUniqueId();
  return (
    <section class="dp-section" aria-labelledby={headingId}>
      <h3 class="dp-label" id={headingId}>
        Notes
      </h3>
      <Show
        when={props.recurring}
        fallback={
          <NoteField
            label="Notes"
            hideLabel
            placeholder="Address, links, what you did…"
            value={props.logged.note}
            onSave={(body) => props.onSave("item", body)}
          />
        }
      >
        <NoteField
          label="This day"
          placeholder={`Only for ${formatDayShort(props.date)}`}
          value={props.logged.dayNote}
          onSave={(body) => props.onSave("day", body)}
        />
        <NoteField
          label="Every day"
          placeholder="Shown on every repeat"
          value={props.logged.note}
          onSave={(body) => props.onSave("item", body)}
        />
      </Show>
    </section>
  );
}

interface NoteFieldProps {
  label: string;
  /** The label is for assistive technology only (the section heading already says it). */
  hideLabel?: boolean;
  placeholder: string;
  value: string;
  onSave: (body: string) => Promise<unknown>;
}

/** A labelled note textarea that saves when it is left. */
function NoteField(props: NoteFieldProps) {
  const id = createUniqueId();
  return (
    <div class="dp-field">
      <label class={props.hideLabel ? "visually-hidden" : "dp-sublabel"} for={id}>
        {props.label}
      </label>
      <CommitInput
        id={id}
        type="textarea"
        placeholder={props.placeholder}
        value={props.value}
        onCommit={props.onSave}
      />
    </div>
  );
}
