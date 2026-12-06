import { createRoot } from "solid-js";
import { describe, expect, it } from "vitest";
import { deferred } from "../test/async";
import { createBackup } from "./backup";

/** The backup state over an api whose switch read the test settles by hand. */
function setup() {
  const reading = deferred<boolean>();
  const keptReading = deferred<number>();
  // The daily tests do not care about the number: it answers 7 at once until a test swaps in `keptReading`.
  const saved: boolean[] = [];
  const savedKept: number[] = [];
  const api = {
    dataInfo: async () => ({ db_path: "/data/diurna.sqlite", default_backup_path: "/data/backups/x.sqlite" }),
    backupDb: async (path: string) => path,
    getBackupsKept: (): Promise<number> => Promise.resolve(7),
    setBackupsKept: async (count: number) => {
      savedKept.push(count);
    },
    getDailyBackupOn: () => reading.promise,
    setDailyBackupOn: async (on: boolean) => {
      saved.push(on);
    },
  };
  return { api, reading, keptReading, saved, savedKept };
}

describe("createBackup: the daily switch", () => {
  it("shows what the backend answers", async () => {
    await createRoot(async (dispose) => {
      const { api, reading } = setup();
      const backup = createBackup(api);
      const loading = backup.load();
      reading.resolve(false);
      await loading;
      expect(backup.dailyOn()).toBe(false);
      dispose();
    });
  });

  it("keeps a switch the user saved while the read was still out", async () => {
    await createRoot(async (dispose) => {
      const { api, reading, saved } = setup();
      const backup = createBackup(api);
      const loading = backup.load();
      // The user switches it off before the backend has answered "on".
      expect(await backup.setDailyOn(false)).toBe(true);
      reading.resolve(true);
      await loading;
      expect(saved).toEqual([false]);
      expect(backup.dailyOn()).toBe(false);
      dispose();
    });
  });

  it("still takes the read when the switch the user tried could not be saved", async () => {
    await createRoot(async (dispose) => {
      const { api, reading } = setup();
      api.setDailyBackupOn = async () => {
        throw new Error("no");
      };
      const backup = createBackup(api);
      const loading = backup.load();
      expect(await backup.setDailyOn(false)).toBe(false);
      reading.resolve(false);
      await loading;
      expect(backup.dailyOn()).toBe(false);
      dispose();
    });
  });

  it("takes a later read after a saved switch", async () => {
    await createRoot(async (dispose) => {
      const { api, reading } = setup();
      const backup = createBackup(api);
      await backup.setDailyOn(true);
      const loading = backup.load();
      reading.resolve(false);
      await loading;
      expect(backup.dailyOn()).toBe(false);
      dispose();
    });
  });
});

describe("createBackup: the number of daily backups kept", () => {
  it("shows what the backend answers", async () => {
    await createRoot(async (dispose) => {
      const { api, reading, keptReading } = setup();
      api.getBackupsKept = () => keptReading.promise;
      const backup = createBackup(api);
      const loading = backup.load();
      reading.resolve(true);
      keptReading.resolve(12);
      await loading;
      expect(backup.kept()).toBe(12);
      dispose();
    });
  });

  it("keeps a count the user saved while the read was still out", async () => {
    await createRoot(async (dispose) => {
      const { api, reading, keptReading, savedKept } = setup();
      api.getBackupsKept = () => keptReading.promise;
      const backup = createBackup(api);
      const loading = backup.load();
      // The user saves 20 before the backend has answered 7.
      expect(await backup.saveKept(20)).toBe(true);
      keptReading.resolve(7);
      reading.resolve(true);
      await loading;
      expect(savedKept).toEqual([20]);
      expect(backup.kept()).toBe(20);
      dispose();
    });
  });

  it("still takes the read when the count the user tried could not be saved", async () => {
    await createRoot(async (dispose) => {
      const { api, reading, keptReading } = setup();
      api.getBackupsKept = () => keptReading.promise;
      api.setBackupsKept = async () => {
        throw new Error("no");
      };
      const backup = createBackup(api);
      const loading = backup.load();
      expect(await backup.saveKept(20)).toBe(false);
      keptReading.resolve(9);
      reading.resolve(true);
      await loading;
      expect(backup.kept()).toBe(9);
      dispose();
    });
  });

  it("takes a later read after a saved count", async () => {
    await createRoot(async (dispose) => {
      const { api, reading, keptReading } = setup();
      api.getBackupsKept = () => keptReading.promise;
      const backup = createBackup(api);
      await backup.saveKept(20);
      const loading = backup.load();
      keptReading.resolve(9);
      reading.resolve(true);
      await loading;
      expect(backup.kept()).toBe(9);
      dispose();
    });
  });
});
