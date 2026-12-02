import { For } from "solid-js";

/** Props for {@link PanelStats}. */
export interface PanelStatsProps {
  /** The sentences to show, one per line (see `statLines`). */
  lines: readonly string[];
}

/** The short sentences under the plan/actual grid (`Planned 1h 30m`, `Actual 1h 40m. Started 10m late, ran 10m long.`). */
export function PanelStats(props: PanelStatsProps) {
  return (
    <div class="dp-stats">
      <For each={props.lines}>{(line) => <p>{line}</p>}</For>
    </div>
  );
}
