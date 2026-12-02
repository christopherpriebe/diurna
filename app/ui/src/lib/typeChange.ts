import type { TypeChanged } from "./api";
import { shortDay } from "./nights";

/**
 * What the toast says after an item was converted to the type labelled
 * `label` (D65): `Changed to Sleep`, then ` · filed under Mon 12` when the
 * item was moved into the night frame or ` · moved to Tue 13` when it left
 * it, then ` · 2 todos back in the pool` when a task block gave up its open
 * todos. `night` is whether the new type is a night (a background-layer type).
 */
export function typeChangedMessage(label: string, night: boolean, done: TypeChanged): string {
  const parts = [`Changed to ${label}`];
  if (done.filed_date) parts.push(`${night ? "filed under" : "moved to"} ${shortDay(done.filed_date)}`);
  if (done.unlinked_todos > 0) parts.push(`${done.unlinked_todos} ${done.unlinked_todos === 1 ? "todo" : "todos"} back in the pool`);
  return parts.join(" · ");
}
