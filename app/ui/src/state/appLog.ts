/**
 * The app log Settings → Data and backup shows (D120): the last lines of
 * `logs/diurna.log` in the data folder, which the app writes for failures a
 * bundled app would otherwise show nowhere (D86).
 *
 * The lines are read when the section opens and when the user asks again; a
 * read that fails keeps the lines held and says why.
 *
 * @module
 */
import { type Accessor, createSignal } from "solid-js";
import { type Api, normalizeError } from "../lib/api";

/** How many of the newest lines the section asks for. */
export const LOG_LINES_SHOWN = 200;

/** The state of the app log block. */
export interface AppLog {
  /** The lines last read, oldest first (the newest is last); empty until read. */
  lines: Accessor<string[]>;
  /** Whether the lines have been read at least once successfully. */
  read: Accessor<boolean>;
  /** Whether a read is in flight. */
  loading: Accessor<boolean>;
  /** Why the latest read failed, else `null`. */
  error: Accessor<string | null>;
  /** Read the newest lines again. */
  refresh: () => Promise<void>;
}

/** Create the app log state. Call it inside a reactive owner. */
export function createAppLog(api: Pick<Api, "readLogTail">): AppLog {
  const [lines, setLines] = createSignal<string[]>([]);
  const [read, setRead] = createSignal(false);
  const [loading, setLoading] = createSignal(false);
  const [error, setError] = createSignal<string | null>(null);
  return {
    lines,
    read,
    loading,
    error,
    refresh: async () => {
      setLoading(true);
      try {
        setLines(await api.readLogTail(LOG_LINES_SHOWN));
        setRead(true);
        setError(null);
      } catch (e) {
        setError(normalizeError(e).message);
      } finally {
        setLoading(false);
      }
    },
  };
}

/**
 * Where the app log is, given the path of the database (the log is
 * `logs/diurna.log` in the same folder), written with the database path's own
 * separator. `null` when the database path has no folder.
 */
export function logPath(dbPath: string | null | undefined): string | null {
  if (!dbPath) return null;
  const at = Math.max(dbPath.lastIndexOf("/"), dbPath.lastIndexOf("\\"));
  if (at < 0) return null;
  const sep = dbPath[at];
  return `${dbPath.slice(0, at)}${sep}logs${sep}diurna.log`;
}
