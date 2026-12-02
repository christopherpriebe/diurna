import { For } from "solid-js";
import type { Attachment } from "../lib/api";
import { formatDuration } from "../lib/timeInput";

/** Props for {@link OtherAttachments}. */
export interface OtherAttachmentsProps {
  /** The attachments to list, already in time order. */
  list: readonly Attachment[];
}

/**
 * Read-only rows for what other plugins attached to an occurrence in the
 * overhead chain: the label, the plugin it came from (marked when stale) and
 * the length.
 */
export function OtherAttachments(props: OtherAttachmentsProps) {
  return (
    <For each={props.list}>
      {(a) => (
        <div class="oh-other">
          <span>
            {a.label}
            <span class="oh-from">
              {" "}
              · {a.plugin}
              {a.stale ? " (stale)" : ""}
            </span>
          </span>
          <span class="mono">{formatDuration(a.span.end - a.span.start)}</span>
        </div>
      )}
    </For>
  );
}
