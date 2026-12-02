/**
 * The demo's ghost proposals. The built-in plugins only propose standing
 * nights, so the demo adds a stand-in for the planner of the design (screen
 * 2c): a "Running" plugin that suggests a couple of runs for the sample week.
 * It is demo-only (id `demo-running`, not built in) and is not part of the
 * real app.
 *
 * Like the real planners will (D39), its runs carry `warmup` and `cooldown`
 * fields (minutes), and an extension of its own on its own type (`demo-running/prep`)
 * turns them into the time before and after the run, whether it is a ghost
 * or a stored run.
 *
 * @module
 */
import type { Proposal } from "../lib/api";
import type { DemoState } from "./store";

/** Id of the demo running plugin. */
export const RUNNING_PLUGIN = "demo-running";

/** Type id of its runs. */
export const RUN_TYPE_ID = "demo-running/run";

/** Id of the extension the demo running plugin declares on its own type to attach warm-up and cool-down (D39). */
export const RUN_PREP_EXTENSION = "demo-running/prep";

const run = (
  key: string,
  date: string,
  planned: [number, number],
  title: string,
  reason: string,
  fields: { type: string; pace: number; km: number; warmup: number; cooldown: number },
): Proposal => ({
  plugin: RUNNING_PLUGIN,
  key,
  context_id: `proposal:${RUNNING_PLUGIN}:${key}`,
  type_id: RUN_TYPE_ID,
  title,
  date,
  planned: { start: planned[0], end: planned[1] },
  plan: [
    { key: "type", value: { choice: fields.type } },
    { key: "distance", value: { number: fields.km } },
    { key: "pace", value: { duration: fields.pace } },
    { key: "warmup", value: { number: fields.warmup } },
    { key: "cooldown", value: { number: fields.cooldown } },
  ],
  reason,
  mode: "ghost",
  stale: false,
});

/** The runs on offer: the ones not accepted (stored with the proposal's key as `source`) or dismissed yet. */
export function demoGhosts(state: DemoState): Proposal[] {
  // A plugin that is switched off proposes nothing.
  if (state.roster.off.includes(RUNNING_PLUGIN)) return [];
  const all = [
    run(
      "run:2026-10-16",
      "2026-10-16",
      [450, 500],
      "Tempo run · 8 km",
      "Thursday's tempo run was 7 km at 5:20; this is the second quality session of the week, with a day between them.",
      { type: "tempo", pace: 320, km: 8, warmup: 10, cooldown: 25 },
    ),
    run(
      "run:2026-10-18",
      "2026-10-18",
      [600, 645],
      "Easy run · 7 km",
      "The long run on Saturday asks for an easy day after it: 7 km at conversational pace keeps the week at 35 km.",
      { type: "easy", pace: 370, km: 7, warmup: 10, cooldown: 15 },
    ),
  ];
  return all.filter(
    (g) => !state.dismissed.includes(`${g.plugin}/${g.key}`) && !state.items.some((i) => i.source === g.key),
  );
}
