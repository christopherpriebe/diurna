import { describe, expect, it } from "vitest";
import pkg from "../../package.json";
import { APP_VERSION } from "../lib/appVersion";
import { PLUGIN_API_VERSION, VERSION_LINE, versionLine } from "./SettingsScreen";

describe("the Settings version line", () => {
  it("names the app version as major.minor and the plugin API version", () => {
    expect(versionLine("1.2.3", "0.9")).toBe("Diurna 1.2 · plugin API 0.9");
  });

  it("takes the app version from package.json, not from a typed-in constant", () => {
    expect(APP_VERSION).toBe(pkg.version);
    expect(VERSION_LINE).toBe(`Diurna ${pkg.version.split(".").slice(0, 2).join(".")} · plugin API ${PLUGIN_API_VERSION}`);
  });
});
