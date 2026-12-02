// @vitest-environment jsdom
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { THEME_STORAGE_KEY, applyTheme, initTheme, isThemeMode, loadTheme, saveTheme, setTheme, syncTheme } from "./theme";

const root = () => document.documentElement;

beforeEach(() => {
  localStorage.clear();
  root().removeAttribute("data-theme");
});

afterEach(() => {
  vi.restoreAllMocks();
});

describe("applyTheme", () => {
  it("sets data-theme for light and dark", () => {
    applyTheme("dark");
    expect(root().getAttribute("data-theme")).toBe("dark");
    applyTheme("light");
    expect(root().getAttribute("data-theme")).toBe("light");
  });

  it("removes data-theme for system", () => {
    applyTheme("dark");
    applyTheme("system");
    expect(root().hasAttribute("data-theme")).toBe(false);
  });
});

describe("loadTheme / saveTheme", () => {
  it("defaults to system when nothing is stored", () => {
    expect(loadTheme()).toBe("system");
  });

  it("round-trips every mode", () => {
    for (const mode of ["light", "dark", "system"] as const) {
      saveTheme(mode);
      expect(loadTheme()).toBe(mode);
    }
  });

  it("ignores garbage in storage", () => {
    localStorage.setItem(THEME_STORAGE_KEY, "sepia");
    expect(loadTheme()).toBe("system");
  });

  it("survives a throwing localStorage", () => {
    vi.spyOn(Storage.prototype, "getItem").mockImplementation(() => {
      throw new Error("denied");
    });
    vi.spyOn(Storage.prototype, "setItem").mockImplementation(() => {
      throw new Error("denied");
    });
    expect(loadTheme()).toBe("system");
    expect(() => saveTheme("dark")).not.toThrow();
  });
});

describe("setTheme / initTheme", () => {
  it("applies and persists", () => {
    setTheme("dark");
    expect(root().getAttribute("data-theme")).toBe("dark");
    expect(localStorage.getItem(THEME_STORAGE_KEY)).toBe("dark");
  });

  it("restores the stored theme and returns it", () => {
    localStorage.setItem(THEME_STORAGE_KEY, "light");
    expect(initTheme()).toBe("light");
    expect(root().getAttribute("data-theme")).toBe("light");
  });

  it("leaves data-theme unset when the stored mode is system", () => {
    localStorage.setItem(THEME_STORAGE_KEY, "system");
    expect(initTheme()).toBe("system");
    expect(root().hasAttribute("data-theme")).toBe(false);
  });
});

describe("the theme the shell injected", () => {
  afterEach(() => {
    delete (window as { __DIURNA_THEME__?: unknown }).__DIURNA_THEME__;
  });

  it("wins over localStorage at startup", () => {
    saveTheme("light");
    (window as { __DIURNA_THEME__?: unknown }).__DIURNA_THEME__ = "dark";
    expect(initTheme()).toBe("dark");
    expect(root().getAttribute("data-theme")).toBe("dark");
  });

  it("is ignored when it is not a mode", () => {
    saveTheme("light");
    (window as { __DIURNA_THEME__?: unknown }).__DIURNA_THEME__ = "sepia";
    expect(initTheme()).toBe("light");
  });
});

describe("isThemeMode", () => {
  it("accepts the three modes only", () => {
    expect(["light", "dark", "system"].every(isThemeMode)).toBe(true);
    expect(isThemeMode("sepia")).toBe(false);
    expect(isThemeMode(null)).toBe(false);
  });
});

describe("syncTheme", () => {
  afterEach(() => {
    delete (window as { __DIURNA_THEME__?: unknown }).__DIURNA_THEME__;
  });

  it("lets the backend's mode win over the one injected when the window was built", async () => {
    (window as { __DIURNA_THEME__?: unknown }).__DIURNA_THEME__ = "dark";
    expect(initTheme()).toBe("dark");
    await syncTheme(async () => "light");
    expect(root().getAttribute("data-theme")).toBe("light");
    expect(localStorage.getItem(THEME_STORAGE_KEY)).toBe("light");
    await syncTheme(async () => "system");
    expect(root().hasAttribute("data-theme")).toBe(false);
  });

  it("keeps the startup mode when the backend cannot be asked or answers nonsense", async () => {
    applyTheme("dark");
    await syncTheme(async () => {
      throw new Error("no backend");
    });
    expect(root().getAttribute("data-theme")).toBe("dark");
    await syncTheme(async () => "sepia");
    expect(root().getAttribute("data-theme")).toBe("dark");
  });
});
