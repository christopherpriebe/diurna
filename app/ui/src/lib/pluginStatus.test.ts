import { describe, expect, it } from "vitest";
import type { Health, Plugin } from "./api";
import type { LogLine } from "./api";
import { callTime, degradedCount, logLineText, logTime, noticeTitle, pluginBadge, providesSummary, unhealthyCount, hookNames } from "./pluginStatus";

const health = (state: Health["state"], failures = 0, enabled = true): Pick<Plugin, "health" | "enabled"> => ({
  health: { state, error: null, consecutive_failures: failures },
  enabled,
});

describe("pluginBadge", () => {
  it("calls a paused plugin Degraded, a failing one Partial and a healthy one nothing", () => {
    expect(pluginBadge(health("paused", 3))).toEqual({ label: "Degraded", tone: "danger" });
    expect(pluginBadge(health("degraded", 1))).toEqual({ label: "Partial", tone: "warning" });
    expect(pluginBadge(health("healthy"))).toBeNull();
  });

  it("counts the plugins that are not healthy", () => {
    const list = [health("healthy"), health("paused", 3), health("degraded", 1)];
    expect(unhealthyCount(list)).toBe(2);
    expect(degradedCount(list)).toBe(1);
  });

  it("calls a plugin that is switched off Off, whatever its health was, and does not count it", () => {
    expect(pluginBadge(health("paused", 3, false))).toEqual({ label: "Off", tone: "neutral" });
    expect(pluginBadge(health("healthy", 0, false))).toEqual({ label: "Off", tone: "neutral" });
    const list = [health("paused", 3, false), health("degraded", 1, false), health("paused", 3)];
    expect(unhealthyCount(list)).toBe(1);
    expect(degradedCount(list)).toBe(1);
  });
});

describe("log lines", () => {
  const at = new Date(2026, 9, 14, 14, 20, 5).getTime();
  const line = (extra: Partial<LogLine>): LogLine => ({
    seq: 1,
    level: "info",
    message: "planning from 3 items",
    at_ms: at,
    hook: null,
    paused: false,
    ...extra,
  });

  it("writes the local time of day, or nothing without one", () => {
    expect(logTime(at)).toBe("14:20:05");
    expect(logTime(null)).toBe("");
  });

  it("shows a line the plugin logged with its level and a failed call with its hook", () => {
    expect(logLineText(line({}))).toBe("14:20:05 info planning from 3 items");
    expect(logLineText(line({ hook: "plan", message: "out of fuel", level: "warn" }))).toBe("14:20:05 plan: out of fuel");
    expect(logLineText(line({ hook: "check", message: "trapped", paused: true }))).toBe("14:20:05 check: trapped · paused");
    expect(logLineText(line({ at_ms: null, level: "error", message: "boom" }))).toBe("error boom");
  });
});

describe("providesSummary", () => {
  const provides = (item_types: number, extensions: number, hooks: Plugin["hooks"] = []) =>
    ({ provides: { item_types: Array(item_types).fill({}), extensions: Array(extensions).fill({}), settings: [] }, hooks }) as unknown as Plugin;

  it("lists what the manifest declares", () => {
    expect(providesSummary(provides(1, 1))).toBe("Item type · Extension");
    expect(providesSummary(provides(0, 1))).toBe("Extension");
    expect(providesSummary(provides(0, 0))).toBe("Nothing declared");
  });

  it("adds the hooks the manifest declares, by their user-facing names", () => {
    expect(providesSummary(provides(1, 0, ["plan", "check", "summarize"]))).toBe("Item type · Planner · Rules · Stats");
    expect(providesSummary(provides(0, 1, ["timing", "parse", "command", "validate"]))).toBe("Extension · Parser · Commands · Validator");
    // The timing hook is what an extension is; `upgrade` is housekeeping and not named.
    expect(providesSummary(provides(0, 0, ["upgrade"]))).toBe("Nothing declared");
    expect(hookNames(["summarize", "plan"])).toEqual(["Planner", "Stats"]);
  });
});

describe("callTime", () => {
  it("writes microseconds as milliseconds or seconds", () => {
    expect(callTime(null)).toBe("not called yet");
    expect(callTime(120)).toBe("<1 ms");
    expect(callTime(4_200)).toBe("4 ms");
    expect(callTime(1_250_000)).toBe("1.3 s");
  });
});

describe("noticeTitle", () => {
  it("says how many failures paused the plugin", () => {
    expect(noticeTitle({ state: "paused", error: null, consecutive_failures: 3 })).toBe("Paused after 3 failures in a row");
    expect(noticeTitle({ state: "degraded", error: null, consecutive_failures: 1 })).toBe("Last call failed (1 failure in a row)");
  });
});
