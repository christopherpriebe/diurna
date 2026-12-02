import { For, Show } from "solid-js";
import type { Proposals } from "../state/proposals";
import { Kbd } from "./Kbd";

/** Props for {@link ProposalStrip}. */
export interface ProposalStripProps {
  /** The proposal screens' state: the counts. */
  proposals: Pick<Proposals, "visible" | "strip">;
  /** The range the counts are for, as words: `this week`, `today`, `on Fri 16` (see `rangeWords`). */
  range: string;
  /** `G review one by one`: the app opens the first ghost (and closes the item panel). */
  onReview: () => void;
  /** `⇧A accept all`. */
  onAcceptAll: () => void;
}

/**
 * The strip under the toolbar (screen 2c): a dashed swatch, what each plugin
 * proposes for the shown range ("Running proposes 2 runs this week"), the two
 * hints that are also buttons (G review one by one, ⇧A accept all) and, on the
 * right, how many of them are stale ("1 stale from geometry-dash · paused").
 * It is not there when no ghost is on screen.
 */
export function ProposalStrip(props: ProposalStripProps) {
  return (
    <Show when={props.proposals.visible().length > 0}>
      <section class="ps" aria-label="Proposals">
        <span class="ps-swatch" aria-hidden="true" />
        <For each={props.proposals.strip().entries}>
          {(entry) => (
            <span class="ps-entry">
              <b>{entry.name}</b> proposes {entry.count} {entry.noun} {props.range}
            </span>
          )}
        </For>
        <button type="button" class="ps-hint" aria-keyshortcuts="G" onClick={props.onReview}>
          <Kbd aria-hidden="true">G</Kbd>review one by one
        </button>
        <button type="button" class="ps-hint" aria-keyshortcuts="Shift+A" onClick={props.onAcceptAll}>
          <Kbd aria-hidden="true">⇧</Kbd>
          <Kbd aria-hidden="true">A</Kbd>accept all
        </button>
        <span class="ps-stale">
          <For each={props.proposals.strip().stale}>
            {(entry) => (
              <span data-testid="stale-note">
                {entry.count} stale from {entry.plugin}
                {entry.health ? ` · ${entry.health}` : ""}
              </span>
            )}
          </For>
        </span>
      </section>
    </Show>
  );
}
