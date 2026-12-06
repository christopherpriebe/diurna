import { describe, expect, it } from "vitest";
import { SETTINGS_SECTIONS } from "../state/settings";
import { makePlugin } from "../test/fixtures";
import { PLACES, type Place, matchPlaces, placeCaps, placeKey, placeMessage, pluginPlaces } from "./places";

const labels = (query: string) => matchPlaces(query).map((p) => p.label);
const place = (label: string) => {
  const found = PLACES.find((p) => p.label === label);
  if (!found) throw new Error(`no place ${label}`);
  return found;
};

describe("PLACES", () => {
  it("has one settings place for every section of the Settings nav, named after it", () => {
    for (const section of SETTINGS_SECTIONS) {
      const found = PLACES.find((p) => p.target.kind === "settings" && p.target.section === section.id);
      expect(found?.label).toBe(`${section.label} settings`);
    }
  });

  it("has Today and the three views", () => {
    expect(PLACES.map((p) => p.label)).toEqual(
      expect.arrayContaining(["Today", "Day view", "Week view", "Month view"]),
    );
  });
});

describe("matchPlaces", () => {
  it("finds a place by the start of a word of its label, in any case", () => {
    expect(labels("plug")).toEqual(["Plugins settings"]);
    expect(labels("PLUG")).toEqual(["Plugins settings"]);
    expect(labels("week")).toEqual(["Week view"]);
    expect(labels("view")).toEqual(["Day view", "Week view", "Month view"]);
    expect(labels("settings")).toHaveLength(SETTINGS_SECTIONS.length);
  });

  it("takes several words, each starting a word of the label", () => {
    expect(labels("data back")).toEqual(["Data and backup settings"]);
    expect(labels("plugins set")).toEqual(["Plugins settings"]);
  });

  it("finds a place by a synonym", () => {
    expect(labels("shortcuts")).toEqual(["Keyboard settings"]);
    expect(labels("preferences")).toEqual(["General settings"]);
  });

  it("finds nothing for an empty query, one character or a date", () => {
    expect(labels("")).toEqual([]);
    expect(labels("   ")).toEqual([]);
    expect(labels("w")).toEqual([]);
    expect(labels("fri")).toEqual([]);
    expect(labels("dec 3")).toEqual([]);
  });

  it("does not find a place by the middle of a word", () => {
    expect(labels("ugins")).toEqual([]);
  });
});

describe("placeCaps", () => {
  it("shows ⌘, for Settings, taken from the shortcut list", () => {
    expect(placeCaps(place("Plugins settings"), true)).toEqual(["⌘", ","]);
    expect(placeCaps(place("General settings"), true)).toEqual(["⌘", ","]);
  });

  it("shows the single key of Today and the views", () => {
    expect(placeCaps(place("Today"), true)).toEqual(["T"]);
    expect(placeCaps(place("Day view"), true)).toEqual(["D"]);
    expect(placeCaps(place("Week view"), true)).toEqual(["W"]);
    expect(placeCaps(place("Month view"), true)).toEqual(["M"]);
  });

  it("leaves out single keys when they are off (D109)", () => {
    expect(placeCaps(place("Today"), false)).toEqual([]);
    expect(placeCaps(place("Week view"), false)).toEqual([]);
    expect(placeCaps(place("Plugins settings"), false)).toEqual(["⌘", ","]);
  });
});

describe("placeMessage", () => {
  it("tells where a view or Today went, and nothing for Settings (which takes focus itself)", () => {
    expect(placeMessage(place("Week view"), "2026-10-14")).toBe("Week view");
    expect(placeMessage(place("Today"), "2026-10-14")).toBe("Showing Wed, Oct 14, 2026");
    expect(placeMessage(place("Plugins settings"), "2026-10-14")).toBeNull();
  });
});

describe("pluginPlaces (D115)", () => {
  const running = makePlugin("running", "Running");
  const dash = makePlugin("geometry-dash", "Geometry Dash", { enabled: false });
  const sleep = makePlugin("core-sleep", "Sleep", { builtin: true });

  it("makes one 'settings' place per plugin that opens its detail, with the id as a synonym and no shortcut", () => {
    const places = pluginPlaces([running, dash, sleep]);
    expect(places.map((p) => p.label)).toEqual(["Running settings", "Geometry Dash settings", "Sleep settings"]);
    expect(places[0]?.target).toEqual({ kind: "plugin", id: "running" });
    expect(places[0]?.synonyms).toEqual(["running"]);
    expect(places[1]?.synonyms).toEqual(["geometry-dash"]);
    expect(places.map((p) => placeCaps(p, true))).toEqual([[], [], []]);
    expect(placeMessage(places[0] as Place, "2026-10-14")).toBeNull();
  });

  it("is found by a word of its name or by its id, switched off or not", () => {
    const extra = pluginPlaces([running, dash, sleep]);
    const found = (q: string) => matchPlaces(q, extra).map((p) => p.label);
    expect(found("running")).toEqual(["Running settings"]);
    expect(found("run set")).toEqual(["Running settings"]);
    expect(found("geo")).toEqual(["Geometry Dash settings"]);
    expect(found("geometry-dash")).toEqual(["Geometry Dash settings"]);
    expect(found("dash")).toEqual(["Geometry Dash settings"]);
    expect(found("unning")).toEqual([]);
    expect(found("r")).toEqual([]);
  });

  it("lists the sections before the plugins for a query both match", () => {
    const labels = matchPlaces("settings", pluginPlaces([running])).map((p) => p.label);
    expect(labels).toEqual([...SETTINGS_SECTIONS.map((s) => `${s.label} settings`), "Running settings"]);
  });

  it("gives each place a key that two plugins and a section cannot share", () => {
    const clash = makePlugin("plugins", "Plugins");
    const keys = [...PLACES, ...pluginPlaces([clash, running])].map(placeKey);
    expect(new Set(keys).size).toBe(keys.length);
  });
});
