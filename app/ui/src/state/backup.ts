/**
 * Settings → Data and backup: where the database is, and "Back up now" to a
 * path the user can edit. The backend offers a default path (next to the
 * database, named by the minute) and refuses relative paths and files that
 * exist; its message is shown beside the field.
 *
 * @module
 */
import { type Accessor, createSignal } from "solid-js";
import { type Api, type DataInfo, normalizeError } from "../lib/api";

/** The state of the backup form. */
export interface Backup {
  /** The database location and the default backup path; `null` until read. */
  info: Accessor<DataInfo | null>;
  /** Why the location could not be read, else `null`. */
  loadError: Accessor<string | null>;
  /** The path in the field. */
  path: Accessor<string>;
  /** Edit the path. */
  setPath: (path: string) => void;
  /** Whether a backup is being written. */
  running: Accessor<boolean>;
  /** The path of the backup just made, else `null`. */
  done: Accessor<string | null>;
  /** The backend's refusal of the last attempt, else `null`. */
  error: Accessor<string | null>;
  /** Read the location; fills the field with the default path if it is empty. */
  load: () => Promise<void>;
  /** "Back up now": write the backup, then offer a fresh default path. */
  run: () => Promise<void>;
}

/** Create the backup state. Call it inside a reactive owner. */
export function createBackup(api: Pick<Api, "dataInfo" | "backupDb">): Backup {
  const [info, setInfo] = createSignal<DataInfo | null>(null);
  const [loadError, setLoadError] = createSignal<string | null>(null);
  const [path, setPath] = createSignal("");
  const [running, setRunning] = createSignal(false);
  const [done, setDone] = createSignal<string | null>(null);
  const [error, setError] = createSignal<string | null>(null);

  /** Read the location; `reset` also replaces the path in the field with the new default. */
  const read = async (reset: boolean): Promise<void> => {
    try {
      const loaded = await api.dataInfo();
      setInfo(loaded);
      setLoadError(null);
      if (reset || path() === "") setPath(loaded.default_backup_path);
    } catch (e) {
      setLoadError(normalizeError(e).message);
    }
  };
  return {
    info,
    loadError,
    path,
    setPath: (next) => {
      setPath(next);
      setError(null);
    },
    running,
    done,
    error,
    load: () => read(false),
    run: async () => {
      const target = path().trim();
      if (running() || target === "") return;
      setRunning(true);
      setDone(null);
      setError(null);
      try {
        setDone(await api.backupDb(target));
        await read(true);
      } catch (e) {
        setError(normalizeError(e).message);
      } finally {
        setRunning(false);
      }
    },
  };
}
