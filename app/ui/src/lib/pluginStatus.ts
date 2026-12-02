/**
 * What the plugins list says about a plugin, worked out from the DTO (pure):
 * the status badge, the one-line summary of what it provides, the call time
 * and the explanation of a plugin that is not healthy.
 */
import type { BadgeTone } from "../components/Badge";
import type { Health, LogLine, Plugin, PluginHook } from "./api";

/** A status badge of a plugin row. */
export interface PluginBadge {
  /** The badge text. */
  label: "Degraded" | "Partial" | "Off";
  /** Its colour tone. */
  tone: BadgeTone;
}

/**
 * The badge of a plugin, or `null` when it is healthy. The host stops calling
 * a plugin after three failures in a row (`paused`): that is "Degraded", the
 * design's red row. A plugin that failed but is still being retried
 * (`degraded`) is "Partial": some of its output is stale, the rest is current.
 * A plugin the user switched off is "Off", whatever its health was.
 */
export function pluginBadge(plugin: Pick<Plugin, "health" | "enabled">): PluginBadge | null {
  if (!plugin.enabled) return { label: "Off", tone: "neutral" };
  switch (plugin.health.state) {
    case "paused":
      return { label: "Degraded", tone: "danger" };
    case "degraded":
      return { label: "Partial", tone: "warning" };
    default:
      return null;
  }
}

/** How many of `plugins` are on and not healthy (the count the nav and the sidebar footer flag; a plugin that is off needs no attention). */
export function unhealthyCount(plugins: readonly Pick<Plugin, "health" | "enabled">[]): number {
  return plugins.filter((p) => p.enabled && p.health.state !== "healthy").length;
}

/** How many of `plugins` are on and paused: the ones badged "Degraded" (the sidebar footer counts these). */
export function degradedCount(plugins: readonly Pick<Plugin, "health" | "enabled">[]): number {
  return plugins.filter((p) => p.enabled && p.health.state === "paused").length;
}

/** What each declared hook is called to the user. `upgrade` is internal housekeeping and has no name. */
const HOOK_NAMES: Partial<Record<PluginHook, string>> = {
  plan: "Planner",
  check: "Rules",
  summarize: "Stats",
  parse: "Parser",
  command: "Commands",
  validate: "Validator",
};

/** The user-facing names of the hooks a plugin declares (`Planner`, `Rules`, `Stats`, ...), in contract order. */
export function hookNames(hooks: readonly PluginHook[]): string[] {
  return (Object.keys(HOOK_NAMES) as PluginHook[]).filter((h) => hooks.includes(h)).map((h) => HOOK_NAMES[h] as string);
}

/**
 * What a plugin adds, as `Item type · Extension · Planner · Rules · Stats`:
 * its item types and extensions, then the hooks its manifest declares;
 * `Nothing declared` when it has none of them.
 */
export function providesSummary(plugin: Pick<Plugin, "provides" | "hooks">): string {
  const parts = [
    plugin.provides.item_types.length > 0 ? "Item type" : null,
    plugin.provides.extensions.length > 0 ? "Extension" : null,
    ...hookNames(plugin.hooks),
  ].filter((part): part is string => part !== null);
  return parts.length > 0 ? parts.join(" · ") : "Nothing declared";
}

/** A call time given in microseconds as `<1 ms`, `4 ms` or `1.2 s`; `not called yet` for `null`. */
export function callTime(micros: number | null): string {
  if (micros === null) return "not called yet";
  if (micros < 500) return "<1 ms";
  if (micros < 1_000_000) return `${Math.round(micros / 1000)} ms`;
  return `${(micros / 1_000_000).toFixed(1)} s`;
}

/** The headline of the notice under an unhealthy plugin's row. */
export function noticeTitle(health: Health): string {
  const failures = `${health.consecutive_failures} failure${health.consecutive_failures === 1 ? "" : "s"} in a row`;
  return health.state === "paused" ? `Paused after ${failures}` : `Last call failed (${failures})`;
}

/** How many of the latest log lines the notice under a degraded row shows. */
export const NOTICE_LOG_LINES = 3;

const two = (n: number) => String(n).padStart(2, "0");

/** The local time of day of a log line as `HH:MM:SS`; empty when it has no time. */
export function logTime(atMs: number | null): string {
  if (atMs === null) return "";
  const d = new Date(atMs);
  return `${two(d.getHours())}:${two(d.getMinutes())}:${two(d.getSeconds())}`;
}

/**
 * One log line as the notice and the log view show it. A call the host saw
 * fail reads `14:20:30 plan: <error>` (` · paused` on the failure that paused
 * the plugin); a line the plugin logged reads `14:20:30 info <message>`.
 */
export function logLineText(line: LogLine): string {
  const time = logTime(line.at_ms);
  const body = line.hook === null ? `${line.level} ${line.message}` : `${line.hook}: ${line.message}${line.paused ? " · paused" : ""}`;
  return time === "" ? body : `${time} ${body}`;
}
