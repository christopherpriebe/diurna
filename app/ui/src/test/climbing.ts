/**
 * Fixtures for the app-level tests of the row editor in the detail panel: a
 * climbing plugin whose session type has a `rows` field (`climbs`) and a plain
 * number field, a one-off session and a weekly one.
 */
import type { FieldDef, Warning } from "../lib/api";
import { DAY, def } from "./pluginPanel";
import { makeItem, makeItemType, makeOccurrence, makePlugin } from "./fixtures";

export const SESSION = "climbing/session";

export const climbs: FieldDef = {
  key: "climbs",
  label: "Climbs",
  phase: "plan",
  help: "One row per route.",
  kind: {
    rows: {
      columns: [
        { key: "grade", label: "Grade", kind: { text: { multiline: false } }, required: true },
        { key: "status", label: "Status", kind: { choice: ["sent", "project"] }, required: true, default: { choice: "sent" } },
        { key: "count", label: "Count", kind: { number: { unit: null, min: 1, max: 99, step: 1 } }, required: false },
      ],
      max_rows: null,
      unique: [],
    },
  },
};

export const climbing = makePlugin("climbing", "Climbing", {
  provides: {
    item_types: [
      makeItemType(SESSION, {
        label: "Session",
        fields: [def("height", { number: { unit: "m", min: 0, max: null } }, "plan", "Wall height"), climbs],
      }),
    ],
    extensions: [],
    collections: [], commands: [], settings: [],
  },
});

export const session = makeItem("s1", { type_id: SESSION, title: "Wall session", start_min: 1080, dur_min: 90 });
export const sessionOccurrence = makeOccurrence("s1", DAY, [1080, 1170], { type_id: SESSION, title: "Wall session" });

export const warning = (field: Warning["field"], message: string): Warning => ({
  plugin: "climbing",
  field,
  severity: "warn",
  message,
  stale: false,
  context_id: "s1",
  item_id: "s1",
  occurrence_date: null,
  proposal: null,
});

export const stored = (rows: unknown[]) => [{ plugin: "climbing", plan: [{ key: "climbs", value: { rows } as never }], actual: [] }];


/** A second table field, to put next to `climbs`. */
export const routes: FieldDef = { ...climbs, key: "routes", label: "Routes" };

/** The climbing plugin with `fields` as its session type's fields, in that order. */
export const climbingWith = (fields: FieldDef[]) =>
  makePlugin("climbing", "Climbing", {
    provides: { item_types: [makeItemType(SESSION, { label: "Session", fields })], extensions: [], collections: [], commands: [], settings: [] },
  });

/** A weekly session, and its occurrence on `DAY`. */
export const weeklySession = makeItem("s2", { type_id: SESSION, title: "Weekly wall", recur: "weekly", date: "2026-10-06", start_min: 1080, dur_min: 90 });
export const weeklySessionOccurrence = makeOccurrence("s2", DAY, [1080, 1170], { type_id: SESSION, title: "Weekly wall", recurring: true });
