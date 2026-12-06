import { screen, waitFor, within } from "@solidjs/testing-library";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { emptyPluginsUpdate } from "./test/fakeApi";
import { makePlugin } from "./test/fixtures";
import { pushedEvents } from "./test/pluginEvents";
import { box, options, palette, pressSearch } from "./test/searchApp";
import { page } from "./test/searchHits";
import { renderApp } from "./test/renderApp";
import { createTodoApi } from "./test/todoApi";
import { ITEMS, OCCURRENCES, TODOS } from "./test/todoApp";

const nav = () => screen.getByRole("navigation", { name: "Settings sections" });

const running = makePlugin("running", "Running", { version: "0.3.1" });
const dash = makePlugin("geometry-dash", "Geometry Dash", { enabled: false });
const sleep = makePlugin("core-sleep", "Sleep", { builtin: true });

beforeEach(() => {
  Element.prototype.scrollIntoView = vi.fn(); // jsdom has no layout
});
afterEach(() => {
  Reflect.deleteProperty(Element.prototype, "scrollIntoView");
});

/** The app with the todo api, `plugins` installed and a scripted search that finds nothing. */
function setup(plugins = [running, dash, sleep]) {
  const { api } = createTodoApi({
    todos: TODOS,
    items: ITEMS,
    occurrences: OCCURRENCES,
    overrides: { search: async () => page([]), pluginState: async () => emptyPluginsUpdate({ revision: 1, plugins }) },
  });
  const events = pushedEvents();
  return { ...renderApp({ api, pluginEvents: events.events }), events };
}

async function typeQuery(text: string) {
  await pressSearch();
  await userEvent.clear(box());
  await userEvent.type(box(), text);
}

describe("a place for each plugin (D115)", () => {
  it("lists 'Running settings' for 'running' with no key caps, and Enter opens its detail in Settings → Plugins", async () => {
    setup();
    await typeQuery("running");
    const row = await screen.findByRole("option", { name: "Running settings" });
    expect(options()).toHaveLength(1);
    expect(row.querySelector("kbd")).toBeNull();
    await userEvent.keyboard("{Enter}");
    expect(palette()).toBeNull();
    expect(await screen.findByRole("heading", { level: 2, name: "Plugins" })).toBeInTheDocument();
    expect(within(nav()).getByRole("button", { name: /^Plugins/ })).toHaveAttribute("aria-current", "page");
    expect(await screen.findByRole("complementary", { name: "Running details" })).toBeInTheDocument();
    await waitFor(() => expect(nav().contains(document.activeElement)).toBe(true));
  });

  it("still lists a switched-off plugin and opens its detail", async () => {
    setup();
    await typeQuery("geometry");
    await userEvent.click(await screen.findByRole("option", { name: "Geometry Dash settings" }));
    expect(await screen.findByRole("complementary", { name: "Geometry Dash details" })).toBeInTheDocument();
  });

  it("lists a built-in plugin and opens its detail", async () => {
    setup();
    await typeQuery("sleep");
    await userEvent.click(await screen.findByRole("option", { name: "Sleep settings" }));
    expect(await screen.findByRole("complementary", { name: "Sleep details" })).toBeInTheDocument();
  });

  it("changes the plugin when Settings is open already", async () => {
    setup();
    await typeQuery("running");
    await userEvent.keyboard("{Enter}");
    await screen.findByRole("complementary", { name: "Running details" });
    await typeQuery("geometry");
    await userEvent.click(await screen.findByRole("option", { name: "Geometry Dash settings" }));
    expect(await screen.findByRole("complementary", { name: "Geometry Dash details" })).toBeInTheDocument();
  });

  it("lists the Settings sections before the plugins for 'settings'", async () => {
    setup();
    await typeQuery("settings");
    await screen.findByRole("option", { name: "Plugins settings" });
    const names = options().map((o) => o.getAttribute("aria-label"));
    expect(names).toEqual([
      "General settings",
      "Calendar settings",
      "Keyboard settings",
      "Plugins settings",
      "Data and backup settings",
      "Running settings",
      "Geometry Dash settings",
      "Sleep settings",
    ]);
  });

  it("offers a plugin that is installed while the app runs", async () => {
    const { events } = setup([sleep]);
    await typeQuery("running");
    expect(palette()).not.toBeNull();
    expect(screen.queryByRole("option", { name: "Running settings" })).toBeNull();
    events.emit(emptyPluginsUpdate({ revision: 5, plugins: [running, sleep] }));
    expect(await screen.findByRole("option", { name: "Running settings" })).toBeInTheDocument();
  });
});
