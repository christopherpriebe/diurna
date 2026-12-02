// @vitest-environment jsdom
import { describe, expect, it } from "vitest";
import { type KeyInfo, isTextEntry, isTyping, resolveShortcut } from "./shortcuts";

const key = (k: string, extra: Partial<KeyInfo> = {}): KeyInfo => ({
  key: k,
  metaKey: false,
  ctrlKey: false,
  altKey: false,
  shiftKey: false,
  target: document.body,
  ...extra,
});

describe("resolveShortcut", () => {
  it.each([
    ["/", "quickAdd"],
    ["n", "quickAdd"],
    ["f", "search"],
    ["d", "day"],
    ["w", "week"],
    ["m", "month"],
    ["ArrowLeft", "prev"],
    ["ArrowRight", "next"],
    ["t", "today"],
    ["g", "nextProposal"],
    ["a", "acceptProposal"],
    ["e", "editProposal"],
    ["x", "dismissProposal"],
    [",", "settings"],
  ])("maps %s to %s", (k, action) => {
    expect(resolveShortcut(key(k))).toBe(action);
  });

  it("ignores other keys", () => {
    expect(resolveShortcut(key("q"))).toBeNull();
    expect(resolveShortcut(key("Enter"))).toBeNull();
    expect(resolveShortcut(key("D"))).toBeNull();
  });

  it("maps ⇧G and ⇧A, and nothing else with Shift", () => {
    expect(resolveShortcut(key("G", { shiftKey: true }))).toBe("prevProposal");
    expect(resolveShortcut(key("A", { shiftKey: true }))).toBe("acceptAll");
    expect(resolveShortcut(key("E", { shiftKey: true }))).toBeNull();
    expect(resolveShortcut(key("X", { shiftKey: true }))).toBeNull();
    expect(resolveShortcut(key("A", { shiftKey: true, target: document.createElement("input") }))).toBeNull();
    expect(resolveShortcut(key("a", { metaKey: true }))).toBeNull();
  });

  it("opens search with ⌘K or Ctrl+K, in any case", () => {
    expect(resolveShortcut(key("k", { metaKey: true }))).toBe("search");
    expect(resolveShortcut(key("K", { ctrlKey: true }))).toBe("search");
  });

  it("opens settings with ⌘, or Ctrl+, even while typing, and with , outside fields", () => {
    expect(resolveShortcut(key(",", { metaKey: true }))).toBe("settings");
    expect(resolveShortcut(key(",", { ctrlKey: true, target: document.createElement("input") }))).toBe("settings");
    expect(resolveShortcut(key(",", { target: document.createElement("input") }))).toBeNull();
    expect(resolveShortcut(key(",", { metaKey: true, shiftKey: true }))).toBeNull();
  });

  it("undoes with ⌘Z or Ctrl+Z, but not while typing, with Shift or with Alt", () => {
    expect(resolveShortcut(key("z", { metaKey: true }))).toBe("undo");
    expect(resolveShortcut(key("Z", { ctrlKey: true }))).toBe("undo");
    expect(resolveShortcut(key("z", { metaKey: true, target: document.createElement("input") }))).toBeNull();
    expect(resolveShortcut(key("z", { metaKey: true, target: document.createElement("textarea") }))).toBeNull();
    expect(resolveShortcut(key("z", { metaKey: true, shiftKey: true }))).toBeNull();
    expect(resolveShortcut(key("z", { metaKey: true, altKey: true }))).toBeNull();
    expect(resolveShortcut(key("z"))).toBeNull();
  });

  it("undoes from controls that take no text: checkboxes, radios, buttons and selects", () => {
    for (const type of ["checkbox", "radio", "button", "submit", "reset", "range", "color", "file"]) {
      const input = document.createElement("input");
      input.type = type;
      expect(resolveShortcut(key("z", { metaKey: true, target: input }))).toBe("undo");
    }
    for (const tag of ["select", "button"]) {
      expect(resolveShortcut(key("z", { ctrlKey: true, target: document.createElement(tag) }))).toBe("undo");
    }
  });

  it("leaves undo to every field that takes text", () => {
    for (const type of ["text", "search", "email", "number", "date", "time", "password", "url", "tel"]) {
      const input = document.createElement("input");
      input.type = type;
      expect(isTextEntry(input)).toBe(true);
      expect(resolveShortcut(key("z", { metaKey: true, target: input }))).toBeNull();
    }
    const editable = document.createElement("div");
    Object.defineProperty(editable, "isContentEditable", { value: true });
    expect(resolveShortcut(key("z", { metaKey: true, target: editable }))).toBeNull();
  });

  it("opens search with ⌘K even while typing", () => {
    const input = document.createElement("input");
    expect(resolveShortcut(key("k", { metaKey: true, target: input }))).toBe("search");
  });

  it("ignores the single keys while typing", () => {
    for (const tag of ["input", "textarea", "select"]) {
      const target = document.createElement(tag);
      expect(isTyping(target)).toBe(true);
      expect(resolveShortcut(key("d", { target }))).toBeNull();
      expect(resolveShortcut(key("ArrowLeft", { target }))).toBeNull();
    }
  });

  it("is not typing on a control that takes no text, so the plain shortcuts work with a checkbox focused", () => {
    for (const type of ["checkbox", "radio", "button", "submit", "range", "color", "file"]) {
      const target = document.createElement("input");
      target.type = type;
      expect(isTyping(target)).toBe(false);
      expect(resolveShortcut(key("d", { target }))).toBe("day");
      expect(resolveShortcut(key("/", { target }))).toBe("quickAdd");
    }
    for (const type of ["text", "search", "number", "date", "time", "password"]) {
      const target = document.createElement("input");
      target.type = type;
      expect(isTyping(target)).toBe(true);
    }
  });

  it("keeps the arrow keys for radio and range inputs but not for a checkbox", () => {
    for (const type of ["radio", "range"]) {
      const target = document.createElement("input");
      target.type = type;
      expect(resolveShortcut(key("ArrowLeft", { target }))).toBeNull();
      expect(resolveShortcut(key("ArrowRight", { target }))).toBeNull();
    }
    const box = document.createElement("input");
    box.type = "checkbox";
    expect(resolveShortcut(key("ArrowLeft", { target: box }))).toBe("prev");
    expect(resolveShortcut(key("ArrowRight", { target: box }))).toBe("next");
  });

  it("ignores them in editable content but not on buttons", () => {
    const editable = document.createElement("div");
    Object.defineProperty(editable, "isContentEditable", { value: true });
    expect(resolveShortcut(key("t", { target: editable }))).toBeNull();
    expect(resolveShortcut(key("t", { target: document.createElement("button") }))).toBe("today");
  });

  it("ignores them with ⌘, Ctrl or Alt held", () => {
    expect(resolveShortcut(key("d", { metaKey: true }))).toBeNull();
    expect(resolveShortcut(key("d", { ctrlKey: true }))).toBeNull();
    expect(resolveShortcut(key("d", { altKey: true }))).toBeNull();
    expect(resolveShortcut(key("ArrowRight", { metaKey: true }))).toBeNull();
  });

  it("leaves Shift+arrow free but accepts Shift for printable keys (/ needs it on some layouts)", () => {
    expect(resolveShortcut(key("ArrowLeft", { shiftKey: true }))).toBeNull();
    expect(resolveShortcut(key("/", { shiftKey: true }))).toBe("quickAdd");
  });

  it("treats a missing target as not typing", () => {
    expect(isTyping(null)).toBe(false);
    expect(resolveShortcut(key("d", { target: null }))).toBe("day");
  });
});
