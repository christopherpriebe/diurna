import { screen, waitFor, within } from "@solidjs/testing-library";
import { vi } from "vitest";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import { ApiError } from "./lib/api";
import { THEME_STORAGE_KEY } from "./lib/theme";
import { deferred } from "./test/async";
import { renderSettings } from "./test/settingsApp";

const root = () => document.documentElement;

beforeEach(() => {
  localStorage.clear();
  root().removeAttribute("data-theme");
});
afterEach(() => {
  localStorage.clear();
  root().removeAttribute("data-theme");
});

/** Open a section of the open Settings screen. */
async function openSection(user: Awaited<ReturnType<typeof renderSettings>>["user"], name: string) {
  const nav = screen.getByRole("navigation", { name: "Settings sections" });
  await user.click(within(nav).getByRole("button", { name }));
}

describe("Settings → General", () => {
  it("switches the theme: sets data-theme, remembers it and saves it in the backend", async () => {
    const setTheme = vi.fn(async (_mode: string) => {});
    const { user } = await renderSettings({ plugins: [], overrides: { getTheme: async () => "system", setTheme } });
    await openSection(user, "General");
    expect(screen.getByRole("heading", { name: "General" })).toBeInTheDocument();
    const group = screen.getByRole("radiogroup", { name: "Theme" });
    expect(within(group).getByRole("radio", { name: "System" })).toHaveAttribute("aria-checked", "true");

    await user.click(within(group).getByRole("radio", { name: "Dark" }));
    expect(root()).toHaveAttribute("data-theme", "dark");
    expect(localStorage.getItem(THEME_STORAGE_KEY)).toBe("dark");
    expect(setTheme).toHaveBeenLastCalledWith("dark");
    expect(within(group).getByRole("radio", { name: "Dark" })).toHaveAttribute("aria-checked", "true");

    await user.click(within(group).getByRole("radio", { name: "Light" }));
    expect(root()).toHaveAttribute("data-theme", "light");
    await user.click(within(group).getByRole("radio", { name: "System" }));
    expect(root()).not.toHaveAttribute("data-theme");
    expect(setTheme.mock.calls.map((c) => c[0])).toEqual(["dark", "light", "system"]);
  });

  it("shows and applies the theme the backend saved", async () => {
    const { user } = await renderSettings({ plugins: [], overrides: { getTheme: async () => "light" } });
    await openSection(user, "General");
    const light = await screen.findByRole("radio", { name: "Light" });
    await waitFor(() => expect(light).toHaveAttribute("aria-checked", "true"));
    expect(root()).toHaveAttribute("data-theme", "light");
  });

  it("keeps the theme applied and says so when saving it fails", async () => {
    const { user } = await renderSettings({
      plugins: [],
      overrides: { getTheme: async () => "system", setTheme: async () => { throw new ApiError("internal", "disk full"); } },
    });
    await openSection(user, "General");
    await user.click(screen.getByRole("radio", { name: "Dark" }));
    expect(root()).toHaveAttribute("data-theme", "dark");
    expect(await screen.findByRole("alert")).toHaveTextContent("Could not save the theme: disk full");
  });
});

describe("Settings → Keyboard", () => {
  it("lists the shortcuts by area with key caps", async () => {
    const { user } = await renderSettings({ plugins: [] });
    await openSection(user, "Keyboard");
    expect(screen.getByRole("heading", { name: "Keyboard" })).toBeInTheDocument();
    for (const area of ["Add and find", "View", "Todos", "Proposals", "Edit and settings"]) {
      expect(screen.getByRole("heading", { name: area })).toBeInTheDocument();
    }
    const undo = screen.getByText("Undo the last change").closest("li") as HTMLElement;
    expect(within(undo).getByText("⌘")).toBeInTheDocument();
    expect(within(undo).getByText("Z")).toBeInTheDocument();
    expect(screen.getByText(/⌘ is Ctrl and ⌥ is Alt on Windows and Linux/)).toBeInTheDocument();
  });
});

describe("Settings → Data and backup", () => {
  const info = { db_path: "/Users/me/Library/diurna.sqlite", default_backup_path: "/Users/me/Library/backups/diurna-2026-10-14-1420.sqlite" };

  it("shows the database path and a default backup path, and backs up to the path in the field", async () => {
    const backupDb = vi.fn(async (path: string) => path);
    const { user } = await renderSettings({ plugins: [], overrides: { dataInfo: async () => info, backupDb } });
    await openSection(user, "Data and backup");
    expect(await screen.findByText(info.db_path)).toBeInTheDocument();
    const field = (await screen.findByLabelText("Back up to")) as HTMLInputElement;
    await waitFor(() => expect(field.value).toBe(info.default_backup_path));

    await user.click(screen.getByRole("button", { name: "Back up now" }));
    expect(backupDb).toHaveBeenCalledWith(info.default_backup_path);
    expect(await screen.findByRole("status")).toHaveTextContent(`Backed up to ${info.default_backup_path}`);
  });

  it("sends an edited path and shows the backend's refusal under the field", async () => {
    const backupDb = vi.fn(async (path: string): Promise<string> => {
      throw new ApiError("invalid", `${path} already exists`);
    });
    const { user } = await renderSettings({ plugins: [], overrides: { dataInfo: async () => info, backupDb } });
    await openSection(user, "Data and backup");
    const field = (await screen.findByLabelText("Back up to")) as HTMLInputElement;
    await waitFor(() => expect(field.value).not.toBe(""));
    await user.clear(field);
    await user.type(field, "/Volumes/usb/mine.sqlite");
    await user.click(screen.getByRole("button", { name: "Back up now" }));
    expect(backupDb).toHaveBeenCalledWith("/Volumes/usb/mine.sqlite");
    const alert = await screen.findByRole("alert");
    expect(alert).toHaveTextContent("/Volumes/usb/mine.sqlite already exists");
    expect(field).toHaveAttribute("aria-invalid", "true");
    expect(screen.queryByRole("status")).not.toBeInTheDocument();
  });

  it("disables the button while a backup runs and for an empty path, and offers a fresh default afterwards", async () => {
    const running = deferred<string>();
    const dataInfo = vi.fn().mockResolvedValueOnce(info).mockResolvedValue({ ...info, default_backup_path: "/Users/me/Library/backups/diurna-2026-10-14-1420-2.sqlite" });
    const backupDb = vi.fn(() => running.promise);
    const { user } = await renderSettings({ plugins: [], overrides: { dataInfo, backupDb } });
    await openSection(user, "Data and backup");
    const field = (await screen.findByLabelText("Back up to")) as HTMLInputElement;
    await waitFor(() => expect(field.value).toBe(info.default_backup_path));
    const button = screen.getByRole("button", { name: "Back up now" });
    await user.clear(field);
    expect(button).toBeDisabled();
    await user.type(field, "/x/y.sqlite");
    await user.click(button);
    expect(screen.getByRole("button", { name: "Backing up…" })).toBeDisabled();
    running.resolve("/x/y.sqlite");
    expect(await screen.findByRole("status")).toHaveTextContent("Backed up to /x/y.sqlite");
    await waitFor(() => expect(field.value).toBe("/Users/me/Library/backups/diurna-2026-10-14-1420-2.sqlite"));
  });

  it("says when the paths cannot be read", async () => {
    const { user } = await renderSettings({
      plugins: [],
      overrides: { dataInfo: async () => { throw new ApiError("internal", "no data dir"); } },
    });
    await openSection(user, "Data and backup");
    expect(await screen.findByRole("alert")).toHaveTextContent("Could not read the data location: no data dir");
  });
});

describe("Settings → Data and backup → daily backups kept", () => {
  const info = { db_path: "/Users/me/Library/diurna.sqlite", default_backup_path: "/Users/me/Library/backups/diurna-2026-10-14-1420.sqlite" };
  const keptField = async () => (await screen.findByRole("spinbutton", { name: "Daily backups to keep" })) as HTMLInputElement;

  it("shows 7 until another number is saved, and saves the number typed", async () => {
    const setBackupsKept = vi.fn(async (_count: number) => {});
    const { user } = await renderSettings({
      plugins: [],
      overrides: { dataInfo: async () => info, getBackupsKept: async () => 7, setBackupsKept },
    });
    await openSection(user, "Data and backup");
    const field = await keptField();
    await waitFor(() => expect(field.value).toBe("7"));

    await user.clear(field);
    await user.type(field, "3");
    await user.click(screen.getByRole("button", { name: "Save" }));
    expect(setBackupsKept).toHaveBeenCalledTimes(1);
    expect(setBackupsKept).toHaveBeenCalledWith(3);
    expect(await screen.findByRole("status")).toHaveTextContent("Saved. The next daily backup keeps the last 3.");
  });

  it("shows the saved number", async () => {
    const { user } = await renderSettings({ plugins: [], overrides: { dataInfo: async () => info, getBackupsKept: async () => 12 } });
    await openSection(user, "Data and backup");
    await waitFor(async () => expect((await keptField()).value).toBe("12"));
  });

  it("does not call the backend for a number outside 1 to 60 or not whole, and says why", async () => {
    const setBackupsKept = vi.fn(async (_count: number) => {});
    const { user } = await renderSettings({
      plugins: [],
      overrides: { dataInfo: async () => info, getBackupsKept: async () => 7, setBackupsKept },
    });
    await openSection(user, "Data and backup");
    const field = await keptField();
    await waitFor(() => expect(field.value).toBe("7"));
    for (const typed of ["0", "61", "2.5", ""]) {
      await user.clear(field);
      if (typed !== "") await user.type(field, typed);
      await user.click(screen.getByRole("button", { name: "Save" }));
      expect(await screen.findByRole("alert")).toHaveTextContent("Enter a whole number from 1 to 60.");
      expect(field).toHaveAttribute("aria-invalid", "true");
    }
    expect(setBackupsKept).not.toHaveBeenCalled();
  });

  it("shows the backend's refusal and keeps the typed number", async () => {
    const setBackupsKept = vi.fn(async (_count: number): Promise<void> => {
      throw new ApiError("internal", "disk full");
    });
    const { user } = await renderSettings({
      plugins: [],
      overrides: { dataInfo: async () => info, getBackupsKept: async () => 7, setBackupsKept },
    });
    await openSection(user, "Data and backup");
    const field = await keptField();
    await waitFor(() => expect(field.value).toBe("7"));
    await user.clear(field);
    await user.type(field, "5");
    await user.click(screen.getByRole("button", { name: "Save" }));
    expect(await screen.findByRole("alert")).toHaveTextContent("disk full");
    expect(field.value).toBe("5");
    expect(screen.queryByRole("status")).not.toBeInTheDocument();
  });

  it("keeps what is typed when the saved number is read late", async () => {
    const reading = deferred<number>();
    const { user } = await renderSettings({
      plugins: [],
      overrides: { dataInfo: async () => info, getBackupsKept: () => reading.promise },
    });
    await openSection(user, "Data and backup");
    const field = await keptField();
    expect(field.value).toBe("7");
    await user.clear(field);
    await user.type(field, "5");
    reading.resolve(12);
    await waitFor(() => expect(screen.getByLabelText("Back up to")).toHaveValue(info.default_backup_path));
    expect(field.value).toBe("5");
  });

  it("fills the field from the saved number when nothing was typed, also when it is read late", async () => {
    const reading = deferred<number>();
    const { user } = await renderSettings({
      plugins: [],
      overrides: { dataInfo: async () => info, getBackupsKept: () => reading.promise },
    });
    await openSection(user, "Data and backup");
    const field = await keptField();
    reading.resolve(12);
    await waitFor(() => expect(field.value).toBe("12"));
  });

  it("shows 7 and no error when the saved number cannot be read", async () => {
    const { user } = await renderSettings({
      plugins: [],
      overrides: { dataInfo: async () => info, getBackupsKept: async () => { throw new ApiError("internal", "no settings"); } },
    });
    await openSection(user, "Data and backup");
    const field = await keptField();
    await waitFor(() => expect(screen.getByLabelText("Back up to")).toHaveValue(info.default_backup_path));
    expect(field.value).toBe("7");
    expect(screen.queryByRole("alert")).not.toBeInTheDocument();
  });

  it("does not show the last save's message or error again after leaving the section and coming back", async () => {
    const { user } = await renderSettings({
      plugins: [],
      overrides: { dataInfo: async () => info, getBackupsKept: async () => 7, setBackupsKept: async (_count: number) => {} },
    });
    await openSection(user, "Data and backup");
    let field = await keptField();
    await waitFor(() => expect(field.value).toBe("7"));
    await user.clear(field);
    await user.type(field, "0");
    await user.click(screen.getByRole("button", { name: "Save" }));
    expect(await screen.findByRole("alert")).toHaveTextContent("Enter a whole number");
    await openSection(user, "General");
    await openSection(user, "Data and backup");
    field = await keptField();
    await waitFor(() => expect(screen.getByLabelText("Back up to")).toHaveValue(info.default_backup_path));
    expect(screen.queryByRole("alert")).not.toBeInTheDocument();
    expect(field).not.toHaveAttribute("aria-invalid");

    await user.clear(field);
    await user.type(field, "4");
    await user.click(screen.getByRole("button", { name: "Save" }));
    expect(await screen.findByRole("status")).toHaveTextContent("keeps the last 4");
    await openSection(user, "General");
    await openSection(user, "Data and backup");
    await keptField();
    expect(screen.queryByRole("status")).not.toBeInTheDocument();
  });

  it("says 'only the last one' for one backup rather than 'the last 1'", async () => {
    const { user } = await renderSettings({
      plugins: [],
      overrides: { dataInfo: async () => info, getBackupsKept: async () => 7, setBackupsKept: async (_count: number) => {} },
    });
    await openSection(user, "Data and backup");
    const field = await keptField();
    await waitFor(() => expect(field.value).toBe("7"));
    await user.clear(field);
    await user.type(field, "1");
    await user.click(screen.getByRole("button", { name: "Save" }));
    expect(await screen.findByRole("status")).toHaveTextContent("Saved. The next daily backup keeps only the last one.");
  });
});

describe("Settings → Data and backup → the daily backup switch (D119)", () => {
  const info = { db_path: "/Users/me/Library/diurna.sqlite", default_backup_path: "/Users/me/Library/backups/diurna-2026-10-14-1420.sqlite" };
  const dailySwitch = async () => (await screen.findByRole("switch", { name: "Daily backup" })) as HTMLInputElement;
  const keptField = async () => (await screen.findByRole("spinbutton", { name: "Daily backups to keep" })) as HTMLInputElement;

  it("is on by default, described by what the daily backup does, with the keep-count field enabled", async () => {
    const { user } = await renderSettings({ plugins: [], overrides: { dataInfo: async () => info, getBackupsKept: async () => 7, getDailyBackupOn: async () => true } });
    await openSection(user, "Data and backup");
    const toggle = await dailySwitch();
    expect(toggle).toBeChecked();
    expect(toggle).toHaveAccessibleDescription(/once a day/i);
    expect(await keptField()).toBeEnabled();
    expect(screen.queryByText("The daily backup is off")).not.toBeInTheDocument();
  });

  it("switching it off saves that, disables the keep-count field and says so; switching it on undoes both", async () => {
    const setDailyBackupOn = vi.fn(async (_on: boolean) => {});
    const { user } = await renderSettings({
      plugins: [],
      overrides: { dataInfo: async () => info, getBackupsKept: async () => 7, getDailyBackupOn: async () => true, setDailyBackupOn },
    });
    await openSection(user, "Data and backup");
    const toggle = await dailySwitch();

    await user.click(toggle);
    expect(setDailyBackupOn).toHaveBeenLastCalledWith(false);
    await waitFor(() => expect(toggle).not.toBeChecked());
    const field = await keptField();
    expect(field).toBeDisabled();
    expect(field).toHaveAccessibleDescription("The daily backup is off");
    expect(screen.getByRole("button", { name: "Save" })).toBeDisabled();

    await user.click(toggle);
    expect(setDailyBackupOn).toHaveBeenLastCalledWith(true);
    await waitFor(() => expect(toggle).toBeChecked());
    expect(field).toBeEnabled();
    expect(screen.queryByText("The daily backup is off")).not.toBeInTheDocument();
  });

  it("shows the saved choice when the section opens", async () => {
    const { user } = await renderSettings({
      plugins: [],
      overrides: { dataInfo: async () => info, getBackupsKept: async () => 7, getDailyBackupOn: async () => false },
    });
    await openSection(user, "Data and backup");
    await waitFor(async () => expect(await dailySwitch()).not.toBeChecked());
    expect(await keptField()).toBeDisabled();
  });

  it("stays where it was and says why when saving fails", async () => {
    const { user } = await renderSettings({
      plugins: [],
      overrides: {
        dataInfo: async () => info,
        getBackupsKept: async () => 7,
        getDailyBackupOn: async () => true,
        setDailyBackupOn: async (_on: boolean) => {
          throw new ApiError("internal", "disk full");
        },
      },
    });
    await openSection(user, "Data and backup");
    const toggle = await dailySwitch();
    await user.click(toggle);
    expect(await screen.findByRole("alert")).toHaveTextContent("disk full");
    expect(toggle).toBeChecked();
    expect(await keptField()).toBeEnabled();
  });

  it("counts a choice that cannot be read as on, without an error", async () => {
    const { user } = await renderSettings({
      plugins: [],
      overrides: { dataInfo: async () => info, getBackupsKept: async () => 7, getDailyBackupOn: async () => { throw new ApiError("internal", "no settings"); } },
    });
    await openSection(user, "Data and backup");
    await waitFor(() => expect(screen.getByLabelText("Back up to")).toHaveValue(info.default_backup_path));
    expect(await dailySwitch()).toBeChecked();
    expect(screen.queryByRole("alert")).not.toBeInTheDocument();
  });
});

describe("Settings → Data and backup → the app log (D120)", () => {
  const info = { db_path: "/Users/me/Library/diurna.sqlite", default_backup_path: "/Users/me/Library/backups/diurna-2026-10-14-1420.sqlite" };
  const sample = ["2026-12-03 09:00:01 INFO plugin recompute works again after 2 failures", "2026-12-03 09:12:44 ERROR daily backup failed: disk full"];

  it("shows the last 200 lines in a read-only log region, oldest first, with the file's path", async () => {
    const readLogTail = vi.fn(async (_max: number) => sample);
    const { user } = await renderSettings({ plugins: [], overrides: { dataInfo: async () => info, readLogTail } });
    await openSection(user, "Data and backup");
    const log = await screen.findByRole("log", { name: "App log" });
    await waitFor(() => expect(log).toHaveTextContent("daily backup failed: disk full"));
    expect(readLogTail).toHaveBeenCalledWith(200);
    const lines = within(log).getAllByRole("listitem").map((li) => li.textContent);
    expect(lines).toEqual(sample);
    expect(screen.getByText("/Users/me/Library/logs/diurna.log")).toBeInTheDocument();
  });

  it("says 'Nothing logged.' when there are no lines", async () => {
    const { user } = await renderSettings({ plugins: [], overrides: { dataInfo: async () => info, readLogTail: async () => [] } });
    await openSection(user, "Data and backup");
    expect(await screen.findByText("Nothing logged.")).toBeInTheDocument();
    expect(screen.queryByRole("log", { name: "App log" })).not.toBeInTheDocument();
  });

  it("reads the log again on Refresh", async () => {
    let lines = sample.slice(0, 1);
    const readLogTail = vi.fn(async (_max: number) => lines);
    const { user } = await renderSettings({ plugins: [], overrides: { dataInfo: async () => info, readLogTail } });
    await openSection(user, "Data and backup");
    const log = await screen.findByRole("log", { name: "App log" });
    await waitFor(() => expect(within(log).getAllByRole("listitem")).toHaveLength(1));
    const calls = readLogTail.mock.calls.length;

    lines = sample;
    await user.click(screen.getByRole("button", { name: "Refresh" }));

    await waitFor(() => expect(within(log).getAllByRole("listitem")).toHaveLength(2));
    expect(readLogTail.mock.calls.length).toBe(calls + 1);
  });

  it("keeps the lines it has and says why when a refresh fails", async () => {
    let fail = false;
    const readLogTail = vi.fn(async (_max: number) => {
      if (fail) throw new ApiError("internal", "cannot read the log");
      return sample;
    });
    const { user } = await renderSettings({ plugins: [], overrides: { dataInfo: async () => info, readLogTail } });
    await openSection(user, "Data and backup");
    const log = await screen.findByRole("log", { name: "App log" });
    await waitFor(() => expect(within(log).getAllByRole("listitem")).toHaveLength(2));

    fail = true;
    await user.click(screen.getByRole("button", { name: "Refresh" }));

    expect(await screen.findByRole("alert")).toHaveTextContent("Could not read the log: cannot read the log");
    expect(within(log).getAllByRole("listitem")).toHaveLength(2);
  });

  it("can be scrolled with the keyboard", async () => {
    const { user } = await renderSettings({ plugins: [], overrides: { dataInfo: async () => info, readLogTail: async () => sample } });
    await openSection(user, "Data and backup");
    expect(await screen.findByRole("log", { name: "App log" })).toHaveAttribute("tabindex", "0");
  });
});
