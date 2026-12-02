/**
 * The fixed clock of the design preview: Wednesday 14 October 2026, 2:20pm
 * local time, the "now" of the design's 2a sample week.
 *
 * @module
 */
import type { Clock } from "../lib/dates";

/** The instant the preview treats as now. */
const DEMO_NOW = new Date(2026, 9, 14, 14, 20, 0);

/** A clock that always answers {@link DEMO_NOW} (a new `Date` each call, so nobody can mutate it). */
export const demoClock: Clock = () => new Date(DEMO_NOW.getTime());
