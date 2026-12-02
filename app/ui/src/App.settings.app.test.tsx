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
