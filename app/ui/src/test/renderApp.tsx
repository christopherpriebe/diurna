import { render } from "@solidjs/testing-library";
import { App } from "../App";
import type { DataEvents } from "../state/outsideChanges";
import type { PluginEvents } from "../state/plugins";
import type { Clock } from "../lib/dates";
import { type FakeApi, createFakeApi } from "./fakeApi";
import { wednesdayClock } from "./fixtures";

/** Options for {@link renderApp}. */
export interface RenderAppOptions {
  /** The backend double; defaults to an empty {@link createFakeApi}. */
  api?: FakeApi;
  /** Source of "now"; defaults to {@link wednesdayClock}. */
  clock?: Clock;
  /** Subscription to the plugin events; defaults to none (the plugin state is read once). */
  pluginEvents?: PluginEvents;
  /** Subscription to the `data:changed` events; defaults to none. */
  dataEvents?: DataEvents;
}

/**
 * Render the whole {@link App} on a fake api and a fixed clock, the setup the
 * app-level tests share. Returns the render result plus the `api`, so tests
 * can inspect its recorded calls.
 */
export function renderApp({ api = createFakeApi(), clock = wednesdayClock, pluginEvents, dataEvents }: RenderAppOptions = {}) {
  return { ...render(() => <App api={api} clock={clock} pluginEvents={pluginEvents} dataEvents={dataEvents} />), api };
}
