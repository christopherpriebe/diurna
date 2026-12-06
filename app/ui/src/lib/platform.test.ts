import { describe, expect, it } from "vitest";
import { isApplePlatform, undoKeyShortcuts, undoShortcut } from "./platform";

describe("undoShortcut", () => {
  it.each(["MacIntel", "iPhone", "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7)"])("is ⌘Z on %s", (platform) => {
    expect(isApplePlatform(platform)).toBe(true);
    expect(undoShortcut(platform)).toBe("⌘Z");
    expect(undoKeyShortcuts(platform)).toBe("Meta+Z");
  });

  it.each(["Win32", "Linux x86_64", ""])("is Ctrl+Z on %j", (platform) => {
    expect(undoShortcut(platform)).toBe("Ctrl+Z");
    expect(undoKeyShortcuts(platform)).toBe("Control+Z");
  });
});
