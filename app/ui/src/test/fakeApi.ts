/**
 * Test double for the backend {@link Api}, shared by component and state tests.
 *
 * Grow it by adding behaviour to `implemented` below (or per test through
 * `overrides`) as features need it; occurrence fixtures come from
 * `./fixtures`.
 *
 * The test doubles (this one, `loggedApi`, `todoApi`) deliberately stay apart
 * from the preview's `src/demo` api (the one exception: `todoApi` builds its
 * todo trees with the demo's pure `todoForest`, so there is one placement
 * rule, not three). A test needs small, exact fixtures and
 * commands it can hold in flight, fail or count; the demo is a complete
 * simulation of one fixed sample week. Sharing the demo store would tie every
 * test to that seed, and `src/demo` must not import test code. The demo has its
 * own tests (`demoApi.test.ts`, `demoApp.test.tsx`).
 */
import { type Api, ApiError, type Item, type Occurrence, type PluginsUpdate } from "../lib/api";
import { type DateString, dayNumber } from "../lib/dates";
import { BUILTIN_COMMANDS } from "./slashFixtures";
import { emptyFillPlan, emptyGroups } from "./todoFixtures";

/** A `plugin_state` answer with nothing in it (revision 0). */
export function emptyPluginsUpdate(extra: Partial<PluginsUpdate> = {}): PluginsUpdate {
  return {
    revision: 0,
    proposals: { added: [], updated: [], removed: [] },
    planned: [],
    checked: [],
    warnings: [],
    day_warnings: [],
    plugin_warnings: [],
    stats: [],
    stale: [],
    stale_timing: [],
    occupancy: null,
    plugins: [],
    ...extra,
  };
}

/** What {@link createFakeApi} exposes besides the {@link Api}. */
export interface FakeApi extends Api {
  /** Every `occurrences` call so far, in order. */
  readonly occurrenceCalls: { from: DateString; to: DateString }[];
}

/** Options for {@link createFakeApi}. */
export interface FakeApiOptions {
  /** Occurrences the fake stores. `occurrences(from, to)` returns those dated `from - 1 ..= to`, like the real store's lookback. */
  occurrences?: Occurrence[];
  /** Items `getItem` answers with, by id (an unknown id gives `null`). Edits do not change them; override the command and `getItem` to script a change. */
  items?: Item[];
  /** Makes `occurrences` reject with this error instead. */
  occurrencesError?: ApiError;
  /** Methods to override; anything else rejects with an `internal` "not implemented" error. */
  overrides?: Partial<Api>;
}

/**
 * An in-memory {@link Api} for component tests. `occurrences` (recorded) and
 * `getItem` (from `items`) have real behaviour, and the reads every load makes
 * (`runningItem`, `getActual`, `getNote`, the todo lists, the fill plan and the block loads) answer "nothing"; every other method
 * rejects unless overridden, so a test that touches an unexpected command fails loudly.
 *
 * @example
 * const api = createFakeApi({
 *   occurrences: [makeOccurrence("a", "2026-10-13", [540, 600])],
 *   overrides: { getItem: async () => null },
 * });
 */
export function createFakeApi(options: FakeApiOptions = {}): FakeApi {
  const occurrenceCalls: FakeApi["occurrenceCalls"] = [];
  const implemented: Partial<Api> = {
    occurrences: async (from, to) => {
      occurrenceCalls.push({ from, to });
      if (options.occurrencesError) throw options.occurrencesError;
      const first = dayNumber(from) - 1; // the store's lookback day
      const last = dayNumber(to);
      return (options.occurrences ?? []).filter((o) => {
        const n = dayNumber(o.date);
        return n >= first && n <= last;
      });
    },
    getItem: async (id) => options.items?.find((i) => i.id === id) ?? null,
    // Reads the panel and the range make on every load: nothing running, logged or written down.
    runningItem: async () => null,
    // The Settings screen reads these when it opens.
    unloadedPlugins: async () => ({ folder: null, files: [] }),
    pluginLogs: async () => [],
    getBackupsKept: async () => 7,
    getDailyBackupOn: async () => true,
    readLogTail: async () => [],
    getActual: async () => null,
    getNote: async () => null,
    pluginFields: async () => [],
    // The sidebar loads the todo lists on every start: no todos.
    todoGroups: async () => emptyGroups(),
    todoSettings: async () => ({ split_threshold_min: 90 }),
    todosForOccurrence: async () => [],
    // The fill proposes nothing and no block has a load, unless a test says so (see `createTodoApi`).
    fillPlan: async () => emptyFillPlan(),
    blockLoads: async () => [],
    // The plugin view tells the backend the window and reads the plugin state on every start: no plugins, nothing computed.
    setVisibleWindow: async () => {},
    pluginState: async () => emptyPluginsUpdate(),
    // The command line lists the slash commands: the built-ins, as with no plugin.
    slashCommands: async () => BUILTIN_COMMANDS,
    ...options.overrides,
  };
  // A proxy so that any method not listed rejects by name, without a stub per command.
  return new Proxy({ occurrenceCalls } as unknown as FakeApi, {
    get(target, prop, receiver) {
      if (prop === "occurrenceCalls") return occurrenceCalls;
      if (typeof prop === "string" && prop in implemented) {
        return implemented[prop as keyof Api];
      }
      // Symbols and `then` must stay undefined so the proxy is not mistaken for a thenable.
      if (typeof prop === "symbol" || prop === "then") return Reflect.get(target, prop, receiver);
      return () => Promise.reject(new ApiError("internal", `fake api: ${prop} is not implemented`));
    },
  });
}
