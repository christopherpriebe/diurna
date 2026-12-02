import type { HiddenItem, WindowEdge } from "./layout";
import { formatTime, formatTimeRange } from "./time";

/** `Early flight 5–5:45am`; a zero-length plan is just its time, `Wake-up call 4am`. */
function hiddenLabel({ occurrence }: HiddenItem): string {
  const { title, planned, date } = occurrence;
  const when =
    planned.start === planned.end ? formatTime(planned.start, date) : formatTimeRange(planned.start, planned.end, date);
  return `${title} ${when}`;
}

/** The visible text of an edge marker: `↑ 2 earlier` or `↓ 1 later`. */
export function edgeText(edge: WindowEdge, count: number): string {
  return `${edge === "earlier" ? "↑" : "↓"} ${count} ${edge}`;
}

/**
 * Accessible name of an edge marker: the count and edge first (the visible
 * words), then the items in the order given (planned start), e.g.
 * `2 earlier: Wake-up call 4am, Early flight 5–5:45am`.
 */
export function edgeLabel(edge: WindowEdge, items: readonly HiddenItem[]): string {
  return `${items.length} ${edge}: ${items.map(hiddenLabel).join(", ")}`;
}
