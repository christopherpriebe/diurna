/**
 * Settings → Data and backup: where the database is, and "Back up now" to a
 * path the user can edit. The backend offers a default path (next to the
 * database, named by the minute) and refuses relative paths and files that
 * exist; its message is shown beside the field. Also whether the daily backup
 * is made (D119, {@link Backup.setDailyOn}) and how many daily backups are kept
 * (D116): read with the location, saved by {@link Backup.saveKept}.
 *
 * @module
 */
import { type Accessor, createSignal } from "solid-js";
import { type Api, type DataInfo, normalizeError } from "../lib/api";

/** How many daily backups the backend keeps until another number is saved (D85). */
export const DEFAULT_BACKUPS_KEPT = 7;

/** The fewest and most daily backups the backend accepts (D116). */
export const BACKUPS_KEPT_RANGE = { min: 1, max: 60 } as const;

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
  /** How many daily backups are kept: the default until read, then the saved number. */
  kept: Accessor<number>;
  /** Why the latest {@link Backup.saveKept} did not save, else `null`. */
  keptError: Accessor<string | null>;
  /** The number the latest {@link Backup.saveKept} saved, else `null`; cleared by the next try. */
  keptSaved: Accessor<number | null>;
  /** Save how many daily backups are kept (a whole number, 1 to 60, checked here before asking the backend). Resolves to whether it was saved. */
  saveKept: (count: number) => Promise<boolean>;
  /** Whether the daily backup is made (D119): on until read or switched off. */
  dailyOn: Accessor<boolean>;
  /** Why the latest {@link Backup.setDailyOn} did not save, else `null`. */
  dailyError: Accessor<string | null>;
  /** Switch the daily backup on or off. Resolves to whether it was saved; if not, the switch stays where it was and {@link Backup.dailyError} says why. */
  setDailyOn: (on: boolean) => Promise<boolean>;
  /** Read the location and the number of daily backups kept (clearing the last save's message); fills the field with the default path if it is empty. */
  load: () => Promise<void>;
  /** "Back up now": write the backup, then offer a fresh default path. */
  run: () => Promise<void>;
}

/** Create the backup state. Call it inside a reactive owner. */
export function createBackup(api: Pick<Api, "dataInfo" | "backupDb" | "getBackupsKept" | "setBackupsKept" | "getDailyBackupOn" | "setDailyBackupOn">): Backup {
  const [info, setInfo] = createSignal<DataInfo | null>(null);
  const [loadError, setLoadError] = createSignal<string | null>(null);
  const [path, setPath] = createSignal("");
  const [running, setRunning] = createSignal(false);
  const [done, setDone] = createSignal<string | null>(null);
  const [error, setError] = createSignal<string | null>(null);
  const [kept, setKept] = createSignal(DEFAULT_BACKUPS_KEPT);
  const [keptError, setKeptError] = createSignal<string | null>(null);
  const [keptSaved, setKeptSaved] = createSignal<number | null>(null);
  const [dailyOn, setDailyOn] = createSignal(true);
  const [dailyError, setDailyError] = createSignal<string | null>(null);
  // Count saved switches and saved numbers, so a read that was asked before one
  // was saved (and answers after it) does not put the old value back.
  let dailySaves = 0;
  let keptSaves = 0;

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
    kept,
    keptError,
    keptSaved,
    saveKept: async (count) => {
      setKeptSaved(null);
      if (!Number.isInteger(count) || count < BACKUPS_KEPT_RANGE.min || count > BACKUPS_KEPT_RANGE.max) {
        setKeptError(`Enter a whole number from ${BACKUPS_KEPT_RANGE.min} to ${BACKUPS_KEPT_RANGE.max}.`);
        return false;
      }
      setKeptError(null);
      try {
        await api.setBackupsKept(count);
        keptSaves += 1;
        setKept(count);
        setKeptSaved(count);
        return true;
      } catch (e) {
        setKeptError(normalizeError(e).message);
        return false;
      }
    },
    dailyOn,
    dailyError,
    setDailyOn: async (on) => {
      setDailyError(null);
      try {
        await api.setDailyBackupOn(on);
        dailySaves += 1;
        setDailyOn(on);
        return true;
      } catch (e) {
        setDailyError(normalizeError(e).message);
        return false;
      }
    },
    load: async () => {
      // What the last visit said about saving is about then, not about this one.
      setKeptError(null);
      setKeptSaved(null);
      setDailyError(null);
      // An unreadable number leaves the default, which is what the backend uses too; so does an unreadable switch (on).
      const keptSavesAtAsk = keptSaves;
      const reading = api.getBackupsKept().then(
        (count) => {
          if (keptSaves === keptSavesAtAsk) setKept(count);
        },
        () => {},
      );
      const savesAtAsk = dailySaves;
      const switchReading = api.getDailyBackupOn().then(
        (on) => {
          if (dailySaves === savesAtAsk) setDailyOn(on);
        },
        () => {},
      );
      await Promise.all([read(false), reading, switchReading]);
    },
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
