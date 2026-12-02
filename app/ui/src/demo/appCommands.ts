/**
 * The app-level commands of the demo api: the saved theme (in memory, starting
 * as the theme in effect) and the backup, which writes nothing: it checks the
 * path the way the backend does (absolute, not taken) and remembers the paths
 * it was given, so a second backup to the same path is refused.
 *
 * @module
 */
import { type Api, ApiError } from "../lib/api";
import { isThemeMode } from "../lib/theme";

/** The commands this module provides. */
type AppApi = Pick<Api, "getTheme" | "setTheme" | "dataInfo" | "backupDb">;

/** The made-up database path of the demo. */
export const DEMO_DB_PATH = "/Users/demo/Library/Application Support/app.diurna/diurna.sqlite";

/** The `backups` folder next to the made-up database. */
const DEMO_BACKUP_DIR = "/Users/demo/Library/Application Support/app.diurna/backups";

/** The demo's fixed "now" in the backup file name; see `demoClock`. */
const DEMO_BACKUP_STEM = "diurna-2026-10-14-1420";

/** The default path the backend offers: the minute's name, then `-2`, `-3`, ... until one is not taken. */
function freePath(taken: ReadonlySet<string>): string {
  for (let n = 1; ; n += 1) {
    const path = `${DEMO_BACKUP_DIR}/${DEMO_BACKUP_STEM}${n === 1 ? "" : `-${n}`}.sqlite`;
    if (!taken.has(path)) return path;
  }
}

/** Whether `path` is absolute on a POSIX or Windows machine. */
const isAbsolute = (path: string) => path.startsWith("/") || /^[A-Za-z]:[\\/]/.test(path);

/** Create the app-level commands of the demo. */
export function appCommands(): AppApi {
  // Until one is chosen, the theme in effect: a forced `?theme=` of the preview, else the system.
  let theme: string | null = null;
  const taken = new Set<string>();
  return {
    getTheme: async () => theme ?? document.documentElement.getAttribute("data-theme") ?? "system",
    setTheme: async (mode) => {
      if (!isThemeMode(mode)) throw new ApiError("invalid", `unknown theme "${mode}", expected light, dark or system`);
      theme = mode;
    },
    dataInfo: async () => ({ db_path: DEMO_DB_PATH, default_backup_path: freePath(taken) }),
    backupDb: async (path) => {
      if (!isAbsolute(path)) throw new ApiError("invalid", `${JSON.stringify(path)} is not an absolute path`);
      if (taken.has(path) || path === DEMO_DB_PATH) throw new ApiError("invalid", `invalid backup path: ${path} already exists`);
      taken.add(path);
      return path;
    },
  };
}
