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

describe("the keys of the selected item", () => {
  it.each([
    ["s", {}, "toggleTimer"],
    ["Delete", {}, "deleteItem"],
    ["Backspace", {}, "deleteItem"],
    ["ArrowUp", { altKey: true }, "nudgeEarlier"],
    ["ArrowDown", { altKey: true }, "nudgeLater"],
    ["ArrowUp", { altKey: true, shiftKey: true }, "shorter"],
    ["ArrowDown", { altKey: true, shiftKey: true }, "longer"],
  ] as const)("maps %s %j to %s", (k, extra, action) => {
    expect(resolveShortcut(key(k, extra))).toBe(action);
  });

  it("leaves the plain arrows up and down, and a shifted S or Delete, alone", () => {
    expect(resolveShortcut(key("ArrowUp"))).toBeNull();
    expect(resolveShortcut(key("ArrowDown"))).toBeNull();
    expect(resolveShortcut(key("ArrowUp", { shiftKey: true }))).toBeNull();
    expect(resolveShortcut(key("S", { shiftKey: true }))).toBeNull();
    expect(resolveShortcut(key("Delete", { shiftKey: true }))).toBeNull();
  });

  it("ignores them with ⌘ or Ctrl held", () => {
    for (const mod of [{ metaKey: true }, { ctrlKey: true }]) {
      expect(resolveShortcut(key("s", mod))).toBeNull();
      expect(resolveShortcut(key("Delete", mod))).toBeNull();
      expect(resolveShortcut(key("ArrowUp", { ...mod, altKey: true }))).toBeNull();
      expect(resolveShortcut(key("ArrowDown", { ...mod, altKey: true, shiftKey: true }))).toBeNull();
    }
  });

  it("ignores the letter and the delete keys with Alt held", () => {
    expect(resolveShortcut(key("s", { altKey: true }))).toBeNull();
    expect(resolveShortcut(key("Delete", { altKey: true }))).toBeNull();
  });

  it("ignores them while typing, in a select, and (the arrows) on radios and sliders", () => {
    const keys: [string, Partial<KeyInfo>][] = [
      ["s", {}],
      ["Delete", {}],
      ["Backspace", {}],
      ["ArrowUp", { altKey: true }],
      ["ArrowDown", { altKey: true, shiftKey: true }],
    ];
    for (const tag of ["input", "textarea", "select"]) {
      const target = document.createElement(tag);
      for (const [k, extra] of keys) expect(resolveShortcut(key(k, { ...extra, target }))).toBeNull();
    }
    // Native inputs in the panel (D109: S and Delete act only there, on a grid item, on the calendar or on nothing).
    const aside = document.createElement("aside");
    aside.setAttribute("aria-label", "Item details");
    document.body.append(aside);
    for (const type of ["radio", "range"]) {
      const target = document.createElement("input");
      target.type = type;
      aside.append(target);
      expect(resolveShortcut(key("ArrowUp", { altKey: true, target }))).toBeNull();
      expect(resolveShortcut(key("s", { target }))).toBe("toggleTimer");
    }
    const box = document.createElement("input");
    box.type = "checkbox";
    aside.append(box);
    expect(resolveShortcut(key("Delete", { target: box }))).toBe("deleteItem");
  });
});

describe("the zoom keys", () => {
  it.each([
    ["=", {}, "zoomIn"],
    ["+", { shiftKey: true }, "zoomIn"],
    ["+", {}, "zoomIn"],
    ["-", {}, "zoomOut"],
    ["0", {}, "zoomReset"],
  ] as const)("maps %s %j to %s", (k, extra, action) => {
    expect(resolveShortcut(key(k, extra))).toBe(action);
  });

  it("leaves ⌘ and Ctrl combinations to the webview's own zoom, and Alt ones alone", () => {
    for (const k of ["=", "+", "-", "0"]) {
      expect(resolveShortcut(key(k, { metaKey: true })), `meta ${k}`).toBeNull();
      expect(resolveShortcut(key(k, { ctrlKey: true })), `ctrl ${k}`).toBeNull();
      expect(resolveShortcut(key(k, { altKey: true })), `alt ${k}`).toBeNull();
    }
  });

  it("ignores them while typing", () => {
    const input = document.createElement("input");
    for (const k of ["=", "-", "0"]) expect(resolveShortcut(key(k, { target: input }))).toBeNull();
  });
});

describe("the item's keys and where the focus is (D92)", () => {
  /** An element with `role` inside a parent with class `region`, as the app draws them. */
  const control = (role: string | null, region: string | null = null, tag = "button") => {
    const el = document.createElement(tag);
    if (role) el.setAttribute("role", role);
    const parent = document.createElement(region === PANEL ? "aside" : "div");
    if (region === PANEL) parent.setAttribute("aria-label", "Item details");
    else if (region) parent.className = region;
    parent.append(el);
    document.body.append(parent);
    return el;
  };
  /** The panel's markup: an `aside` named "Item details". */
  const PANEL = "panel";
  const ITEM_KEYS: [string, Partial<KeyInfo>][] = [
    ["s", {}],
    ["Delete", {}],
    ["Backspace", {}],
    ["ArrowUp", { altKey: true }],
    ["ArrowDown", { altKey: true, shiftKey: true }],
  ];

  it("ignores every one of them with focus in the sidebar, the toasts or the toolbar", () => {
    for (const region of ["sidebar", "toast-region", "toolbar"]) {
      for (const target of [control(null, region), control(null, region, "input")]) {
        if (target.tagName === "INPUT") (target as HTMLInputElement).type = "checkbox";
        for (const [k, extra] of ITEM_KEYS) expect(resolveShortcut(key(k, { ...extra, target })), `${region} ${k}`).toBeNull();
      }
    }
  });

  it("still lets the calendar's other keys through there", () => {
    expect(resolveShortcut(key("d", { target: control(null, "sidebar") }))).toBe("day");
    expect(resolveShortcut(key("=", { target: control(null, "toolbar") }))).toBe("zoomIn");
  });

  it.each(["radio", "slider", "tab", "switch"])("ignores Delete, Backspace and the Alt arrows on an ARIA %s, but not S in the panel", (role) => {
    const target = control(role, PANEL);
    for (const [k, extra] of ITEM_KEYS.filter(([k]) => k !== "s")) expect(resolveShortcut(key(k, { ...extra, target })), `${role} ${k}`).toBeNull();
    expect(resolveShortcut(key("s", { target }))).toBe("toggleTimer");
  });

  it.each(["radio", "slider", "tab"])("leaves the arrows to an ARIA %s, as to a native radio", (role) => {
    const target = control(role);
    expect(resolveShortcut(key("ArrowLeft", { target }))).toBeNull();
    expect(resolveShortcut(key("ArrowRight", { target }))).toBeNull();
    expect(resolveShortcut(key("ArrowUp", { altKey: true, target }))).toBeNull();
  });

  it("moves and resizes from a grid item, a plain button and the body", () => {
    for (const target of [control(null, "wk-col", "button"), control(null, "dp"), document.body]) {
      expect(resolveShortcut(key("ArrowUp", { altKey: true, target }))).toBe("nudgeEarlier");
      expect(resolveShortcut(key("ArrowRight", { target }))).toBe("next");
    }
  });

  it("finds the widget from an element inside it", () => {
    const radio = control("radio");
    const label = document.createElement("span");
    radio.append(label);
    expect(resolveShortcut(key("Delete", { target: label }))).toBeNull();
  });
});

describe("where S, Delete and Backspace act (D109)", () => {
  const inside = (parent: HTMLElement, tag = "button") => {
    const el = document.createElement(tag);
    parent.append(el);
    document.body.append(parent);
    return el;
  };
  const panel = () => {
    const aside = document.createElement("aside");
    aside.setAttribute("aria-label", "Item details");
    return aside;
  };
  const gridItem = () => {
    const box = document.createElement("button");
    box.dataset.itemId = "dw";
    box.dataset.date = "2026-10-13";
    document.body.append(box);
    return box;
  };
  const KEYS = ["s", "Delete", "Backspace"];

  it("act on a grid item, inside the panel, on the calendar region and with nothing focused", () => {
    const main = document.createElement("main");
    document.body.append(main);
    const targets = [gridItem(), inside(panel()), inside(panel(), "input"), main, document.body, null];
    for (const target of targets) {
      for (const k of KEYS) {
        // A text field is typing, whatever the rule says; the others act.
        if ((target as Element | null)?.tagName === "INPUT") continue;
        expect(resolveShortcut(key(k, { target: target as Element | null })), `${k} on ${(target as Element | null)?.tagName}`).not.toBeNull();
      }
    }
  });

  it("do nothing on a todo's checkbox in the panel or a plugin's flag checkbox, but act on the panel's other controls", () => {
    const row = document.createElement("li");
    row.dataset.todoId = "t1";
    const todoBox = inside(row, "input") as HTMLInputElement;
    todoBox.type = "checkbox";
    const todos = document.createElement("ul");
    todos.append(row);
    const aside = panel();
    aside.append(todos);
    document.body.append(aside);
    const flag = inside(panel(), "input") as HTMLInputElement;
    flag.type = "checkbox";
    flag.className = "pa-check";
    for (const target of [todoBox, flag]) {
      for (const k of KEYS) expect(resolveShortcut(key(k, { target })), `${k} on ${target.className || "todo box"}`).toBeNull();
    }
    // The panel's own buttons and its item's box still act.
    for (const target of [inside(panel()), gridItem()]) {
      for (const k of KEYS) expect(resolveShortcut(key(k, { target })), `${k} on ${target.tagName}`).not.toBeNull();
    }
  });

  it("do nothing on any other control: a day header, a button of the calendar, any other section", () => {
    const column = document.createElement("div");
    column.className = "wk-col";
    const main = document.createElement("main");
    main.append(column);
    document.body.append(main);
    const targets = [inside(column), inside(document.createElement("section"))];
    for (const target of targets) {
      for (const k of KEYS) expect(resolveShortcut(key(k, { target })), `${k} on ${target.parentElement?.tagName}`).toBeNull();
    }
  });

  it("leave the other keys to the focus rules they had", () => {
    const target = inside(document.createElement("section"));
    expect(resolveShortcut(key("d", { target }))).toBe("day");
    expect(resolveShortcut(key("ArrowUp", { altKey: true, target }))).toBe("nudgeEarlier");
  });
});

describe("with single-key shortcuts off (D109)", () => {
  const off = { singleKeys: false };

  it.each(["/", "n", "f", "d", "w", "m", "t", "g", "a", "e", "x", ",", "=", "+", "-", "0", "s", "Delete", "Backspace"])(
    "ignores the character key %s",
    (k) => {
      expect(resolveShortcut(key(k), off)).toBeNull();
      // and it is still what it was with them on
      expect(resolveShortcut(key(k))).not.toBeNull();
    },
  );

  it("ignores Shift+G and Shift+A", () => {
    expect(resolveShortcut(key("G", { shiftKey: true }), off)).toBeNull();
    expect(resolveShortcut(key("A", { shiftKey: true }), off)).toBeNull();
    expect(resolveShortcut(key("G", { shiftKey: true }))).toBe("prevProposal");
  });

  it("keeps the modifier combinations", () => {
    expect(resolveShortcut(key("k", { metaKey: true }), off)).toBe("search");
    expect(resolveShortcut(key("k", { ctrlKey: true, shiftKey: true }), off)).toBe("search");
    expect(resolveShortcut(key("z", { ctrlKey: true }), off)).toBe("undo");
    expect(resolveShortcut(key(",", { metaKey: true }), off)).toBe("settings");
    expect(resolveShortcut(key("ArrowUp", { altKey: true }), off)).toBe("nudgeEarlier");
    expect(resolveShortcut(key("ArrowDown", { altKey: true, shiftKey: true }), off)).toBe("longer");
  });

  it("keeps the arrow keys, which are not character keys (WCAG 2.1.4)", () => {
    expect(resolveShortcut(key("ArrowLeft"), off)).toBe("prev");
    expect(resolveShortcut(key("ArrowRight"), off)).toBe("next");
  });
});

describe("the keys that move the selected item to another day (D117)", () => {
  /** An element of `tag` (with an ARIA `role`) inside a parent that is an `aside` named "Item details", else a div of the class `region`. */
  const inRegion = (region: string | null, tag = "button", role: string | null = null): HTMLElement => {
    const el = document.createElement(tag);
    if (role) el.setAttribute("role", role);
    const parent = document.createElement(region === "panel" ? "aside" : "div");
    if (region === "panel") parent.setAttribute("aria-label", "Item details");
    else if (region) parent.className = region;
    parent.append(el);
    document.body.append(parent);
    return el;
  };

  it.each([
    ["ArrowLeft", "dayEarlier"],
    ["ArrowRight", "dayLater"],
  ] as const)("maps Alt+%s to %s on the page, a grid item and a button of the panel", (k, action) => {
    const item = inRegion("wk-col");
    item.dataset.itemId = "dw";
    const box = inRegion("panel", "input") as HTMLInputElement;
    box.type = "checkbox";
    for (const target of [document.body, item, inRegion("panel"), box]) {
      expect(resolveShortcut(key(k, { altKey: true, target }))).toBe(action);
    }
  });

  it("leaves the plain arrows to the view, and Alt with Shift, ⌘ or Ctrl to nobody", () => {
    expect(resolveShortcut(key("ArrowLeft"))).toBe("prev");
    expect(resolveShortcut(key("ArrowRight"))).toBe("next");
    for (const k of ["ArrowLeft", "ArrowRight"]) {
      expect(resolveShortcut(key(k, { altKey: true, shiftKey: true }))).toBeNull();
      expect(resolveShortcut(key(k, { altKey: true, metaKey: true }))).toBeNull();
      expect(resolveShortcut(key(k, { altKey: true, ctrlKey: true }))).toBeNull();
    }
  });

  it("does nothing in the sidebar, the toasts or the toolbar", () => {
    for (const region of ["sidebar", "toast-region", "toolbar"]) {
      for (const k of ["ArrowLeft", "ArrowRight"]) {
        expect(resolveShortcut(key(k, { altKey: true, target: inRegion(region) })), `${region} ${k}`).toBeNull();
      }
    }
  });

  it("does nothing on a radio, a slider, a tab or a switch, native or ARIA, nor while typing", () => {
    const aside = inRegion("panel").parentElement as HTMLElement;
    const targets: HTMLElement[] = ["radio", "slider", "tab", "switch"].map((role) => inRegion("panel", "div", role));
    for (const type of ["radio", "range"]) {
      const input = document.createElement("input");
      input.type = type;
      aside.append(input);
      targets.push(input);
    }
    for (const tag of ["input", "textarea", "select"]) targets.push(document.createElement(tag));
    for (const target of targets) {
      for (const k of ["ArrowLeft", "ArrowRight"]) expect(resolveShortcut(key(k, { altKey: true, target })), `${target.tagName} ${k}`).toBeNull();
    }
  });

  it("does nothing in a todo row of the panel, where Alt with the sideways arrows indents and outdents (TODO_ALT_KEYS)", () => {
    const row = document.createElement("li");
    row.className = "todo";
    const box = document.createElement("input");
    box.type = "checkbox";
    row.append(box);
    (inRegion("panel").parentElement as HTMLElement).append(row);
    for (const k of ["ArrowLeft", "ArrowRight"]) expect(resolveShortcut(key(k, { altKey: true, target: box }))).toBeNull();
  });

  it("keeps working with the single-key shortcuts off, like the other Alt arrows", () => {
    const off = { singleKeys: false };
    expect(resolveShortcut(key("ArrowLeft", { altKey: true }), off)).toBe("dayEarlier");
    expect(resolveShortcut(key("ArrowRight", { altKey: true }), off)).toBe("dayLater");
    expect(resolveShortcut(key("ArrowLeft", { altKey: true, target: inRegion("sidebar") }), off)).toBeNull();
  });
});
