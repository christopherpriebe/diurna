import { Show, createMemo, createSignal, createUniqueId } from "solid-js";
import type { SlashCommand } from "../lib/api";
import { typeChoices } from "../lib/slashLine";
import { TypeChip } from "./TypeChip";
import { TypePicker } from "./TypePicker";

/** Props for {@link DetailType}. */
export interface DetailTypeProps {
  /** The id of the item's type. */
  typeId: string;
  /** The item type's label (or its id when the registry does not know it). */
  label: string;
  /** The slash commands of the backend; the creatable item types among them are the choices. */
  commands: readonly SlashCommand[];
  /** The user chose another type than the item has: its id and label. */
  onPick: (typeId: string, label: string) => void;
}

/**
 * The "Type" row of the detail panel (D65): the item's type as a chip that
 * opens the same {@link TypePicker} as the command line. The choices are the
 * item types of the plugins that are on and not paused; `/todo` is left out,
 * since an occurrence cannot become a todo. It is shown for every item, plugin
 * types included. Picking the current type closes the list and does nothing;
 * closing it with Escape or a pick puts focus back on the chip.
 */
export function DetailType(props: DetailTypeProps) {
  const pickerId = createUniqueId();
  const [open, setOpen] = createSignal(false);
  let row: HTMLDivElement | undefined;
  const choices = createMemo(() => typeChoices(props.commands).filter((c) => c.kind === "type"));
  const color = () => choices().find((c) => c.type_id === props.typeId)?.color;
  const focusChip = () => row?.querySelector<HTMLElement>(".type-chip")?.focus();
  const close = (refocus: boolean) => {
    setOpen(false);
    if (refocus) focusChip();
  };

  return (
    <div class="dp-type" ref={row}>
      <span class="dp-type-label" aria-hidden="true">
        Type
      </span>
      <TypeChip
        label={props.label}
        color={color()}
        open={open()}
        pickerId={pickerId}
        title="Change the type"
        onToggle={() => (open() ? close(true) : choices().length > 0 && setOpen(true))}
      />
      <Show when={open()}>
        <TypePicker
          id={pickerId}
          choices={choices()}
          current={props.typeId}
          label="Item type"
          onPick={(choice) => {
            close(true);
            if (choice.type_id && choice.type_id !== props.typeId) props.onPick(choice.type_id, choice.label);
          }}
          onClose={(why) => close(why === "dismissed")}
        />
      </Show>
    </div>
  );
}
