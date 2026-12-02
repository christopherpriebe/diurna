/**
 * Fixtures for the app-level tests of the plugin fields and the overhead
 * section of the detail panel: a running plugin with a run item type, the
 * overhead extension, stored runs and a fake api that keeps the written values.
 */
import { within } from "@solidjs/testing-library";
import { vi } from "vitest";
import {
  type Api,
  ApiError,
  type FieldDef,
  type FieldValue,
  type Occurrence,
  type Phase,
  type Plugin,
  type PluginData,
  type PluginsUpdate,
  type Unlisten,
  type Warning,
} from "../lib/api";
import type { PluginEvents } from "../state/plugins";
import { openItem } from "./detailPanel";
import { createFakeApi, emptyPluginsUpdate } from "./fakeApi";
import { makeItem, makeItemType, makeOccurrence, makePlugin } from "./fixtures";
import { renderApp } from "./renderApp";

export const def = (key: string, kind: FieldDef["kind"], phase: FieldDef["phase"], label: string): FieldDef => ({ key, label, kind, phase });

export const RUN = "running/run";
export const runningPlugin = makePlugin("running", "Running", {
  provides: {
    item_types: [
      makeItemType(RUN, {
        label: "Run",
        fields: [
          def("kind", { choice: ["easy", "tempo"] }, "plan", "Type"),
          def("distance", { number: { unit: "km", min: 0, max: 100 } }, "both", "Distance"),
          def("pace", { duration: { unit: null, min: null, max: null } }, "both", "Pace"),
          def("effort", { number: { unit: null, min: 1, max: 10, step: 1 } }, "actual", "Effort"),
        ],
      }),
    ],
    extensions: [],
    collections: [], commands: [], settings: [],
  },
});
export const overheadPlugin = makePlugin("core-overhead", "Overhead", {
  provides: {
    item_types: [],
    extensions: [
      {
        id: "core-overhead/steps",
        applies_to: ["*"],
        fields: [def("before", "segments", "plan", "Before"), def("after", "segments", "plan", "After")],
      },
    ],
    collections: [], commands: [], settings: [
      def(
        "presets",
        {
          rows: {
            columns: [
              { key: "name", label: "Name", kind: { text: { multiline: false } }, required: true },
              { key: "before", label: "Before", kind: "segments", required: false },
              { key: "after", label: "After", kind: "segments", required: false },
            ],
            max_rows: null,
            unique: ["name"],
          },
        },
        "plan",
        "Presets",
      ),
    ],
  },
});

export const run = makeItem("run1", { type_id: RUN, title: "Easy run", start_min: 450, dur_min: 45 });
export const runOccurrence = makeOccurrence("run1", "2026-10-13", [450, 495], { type_id: RUN, title: "Easy run" });
/** The day every fixture occurrence falls on. */
export const DAY = "2026-10-13";
export const weekly = makeItem("run2", { type_id: RUN, title: "Weekly run", recur: "weekly", date: "2026-10-06", start_min: 450, dur_min: 45 });
export const weeklyOccurrence = makeOccurrence("run2", "2026-10-13", [450, 495], { type_id: RUN, title: "Weekly run", recurring: true });

/** Options that open the weekly run (a repeating item) instead of the one-off. */
export const weeklySeries = { item: weekly, occurrence: weeklyOccurrence };

/** The "Overhead" section of the opened detail panel. */
export const overheadSection = (aside: HTMLElement) => within(aside).getByRole("region", { name: /Overhead/ });

/** A `segments` value. */
export const steps = (...list: [string, number][]): FieldValue => ({ segments: list.map(([label, minutes]) => ({ label, minutes })) });
export const initial = (): PluginData[] => [
  {
    plugin: "running",
    plan: [{ key: "distance", value: { number: 6 } }],
    actual: [{ key: "distance", value: { number: 6.2 } }],
  },
  {
    plugin: "core-overhead",
    plan: [
      { key: "before", value: steps(["Warm-up", 10], ["Stretch", 5]) },
      { key: "after", value: steps(["Shower", 15]) },
    ],
    actual: [],
  },
];

export interface Options {
  item?: typeof run;
  occurrence?: typeof runOccurrence;
  /** The values stored for the item at the series level (its own day for a one-off). */
  data?: PluginData[];
  /** Per-day values of a repeating item, over `data` on that day (D23). */
  overrides?: Record<string, PluginData[]>;
  /** The stored presets setting: rows, or a text value of the old kind (which offers no presets). */
  presets?: string | FieldValue;
  write?: Api["setPluginField"];
  setting?: Api["setPluginSetting"];
  /** Replaces `undo`; it may change the values through the returned `fields`. */
  undo?: (fields: FieldStore) => ReturnType<Api["undo"]>;
  attachments?: { plugin: string; label: string; start: number; end: number }[];
  /** The plugin list (a function is called for every update, to change it between updates); defaults to the running and overhead plugins. */
  plugins?: Plugin[] | (() => Plugin[]);
  /** More occurrences on the grid (a night of sleep, for the conflict line). */
  occurrences?: Occurrence[];
  /** While `down` is true, reading the overhead plugin's settings fails. */
  settingsDown?: { down: boolean };
  /** The warnings the plugins report. */
  warnings?: Warning[];
}

/** The field values the fake api keeps, by day like the backend (`""` is the series level): a day's value shadows the series'. */
export interface FieldStore {
  /** The values of an occurrence (the series level with the day's over it), or with `null` the series level only. */
  read: (day: string | null) => PluginData[];
  /** Store one value on a day (`null` for the series level). */
  put: (day: string | null, plugin: string, phase: Phase, key: string, value: FieldValue) => void;
  /** Remove one value on a day (`null` for the series level). */
  remove: (day: string | null, plugin: string, phase: Phase, key: string) => void;
}

function createFieldStore(series: PluginData[], overrides: Record<string, PluginData[]>): FieldStore {
  const rows = new Map<string, PluginData>();
  const slot = (day: string | null, plugin: string) => `${day ?? ""}|${plugin}`;
  const seed = (day: string | null, list: PluginData[]) => {
    for (const d of structuredClone(list)) rows.set(slot(day, d.plugin), d);
  };
  seed(null, series);
  for (const [day, list] of Object.entries(overrides)) seed(day, list);
  const read = (day: string | null): PluginData[] => {
    const merged = new Map<string, PluginData>();
    for (const wanted of day === null ? [""] : ["", day]) {
      for (const [key, data] of rows) {
        const [d, plugin] = key.split("|");
        if (d !== wanted || !plugin) continue;
        const into = merged.get(plugin) ?? { plugin, plan: [], actual: [] };
        for (const phase of ["plan", "actual"] as const) {
          into[phase] = [...into[phase].filter((f) => !data[phase].some((g) => g.key === f.key)), ...structuredClone(data[phase])];
        }
        merged.set(plugin, into);
      }
    }
    return [...merged.values()];
  };
  return {
    read,
    put: (day, plugin, phase, key, value) => {
      const data = rows.get(slot(day, plugin)) ?? { plugin, plan: [], actual: [] };
      data[phase] = [...data[phase].filter((f) => f.key !== key), { key, value }];
      rows.set(slot(day, plugin), data);
    },
    remove: (day, plugin, phase, key) => {
      const data = rows.get(slot(day, plugin));
      if (data) data[phase] = data[phase].filter((f) => f.key !== key);
    },
  };
}

export function setup(options: Options = {}) {
  const fields = createFieldStore(options.data ?? initial(), options.overrides ?? {});
  const item = options.item ?? run;
  const occurrence = options.occurrence ?? runOccurrence;
  const write = vi.fn<Api["setPluginField"]>(
    options.write ?? (async ({ date: day, plugin, key, phase }, value) => fields.put(day, plugin, phase, key, value)),
  );
  const clear = vi.fn<Api["clearPluginField"]>(async ({ date: day, plugin, key, phase }) => fields.remove(day, plugin, phase, key));
  // The presets setting keeps what was written, unless the test's own `setting` refuses.
  let presetsStored: FieldValue | undefined = typeof options.presets === "string" ? { text: options.presets } : options.presets;
  const setting = vi.fn<Api["setPluginSetting"]>(async (plugin, key, value) => {
    await options.setting?.(plugin, key, value);
    if (key === "presets") presetsStored = value;
  });
  const attachments = options.attachments ?? [];
  const state = (revision: number) =>
    emptyPluginsUpdate({
      revision,
      plugins: structuredClone(
        (typeof options.plugins === "function" ? options.plugins() : options.plugins) ?? [runningPlugin, overheadPlugin],
      ),
      checked: options.warnings ? [...new Set(options.warnings.map((w) => w.plugin))] : [],
      warnings: structuredClone(options.warnings ?? []),
      occupancy: {
        from: "2026-10-01",
        to: "2026-11-01",
        items: [
          {
            context_id: `${item.id}@2026-10-13`,
            item_id: item.id,
            occurrence_date: null,
            proposal: null,
            date: "2026-10-13",
            planned: { start: 450, end: 495 },
            actual: null,
            occupied: { start: 420, end: 530 },
            attachments: attachments.map((a) => ({
              plugin: a.plugin,
              extension: `${a.plugin}/x`,
              label: a.label,
              span: { start: a.start, end: a.end },
              stale: false,
            })),
          },
        ],
      },
    });
  let handler: ((update: PluginsUpdate) => void) | null = null;
  const pluginEvents: PluginEvents = async (h) => {
    handler = h;
    return (() => {}) as Unlisten;
  };
  let revision = 1;
  /** Push a `plugins:update` with fresh plugin objects (as every real update brings). */
  const emit = () => handler?.(state(++revision));
  const api = createFakeApi({
    items: [item],
    occurrences: [occurrence, ...(options.occurrences ?? [])],
    overrides: {
      pluginFields: async (_id, day) => fields.read(day),
      setPluginField: write,
      clearPluginField: clear,
      ...(options.undo ? { undo: () => options.undo?.(fields) ?? Promise.resolve(null) } : {}),
      setPluginSetting: setting,
      pluginSettings: async () => {
        if (options.settingsDown?.down) {
          throw new ApiError("internal", "settings unavailable");
        }
        return presetsStored === undefined ? [] : [{ key: "presets", value: presetsStored }];
      },
      pluginState: async () => state(1),
    },
  });
  return { ...renderApp({ api, pluginEvents }), write, clear, setting, fields, emit };
}

/** Open the run and wait for its plugin fields. */
export async function openRun(name: RegExp = /^Easy run/) {
  const aside = await openItem(name);
  await within(aside).findByLabelText("Distance, plan");
  return aside;
}

