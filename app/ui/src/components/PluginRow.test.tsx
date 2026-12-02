import { render, screen } from "@solidjs/testing-library";
import { describe, expect, it } from "vitest";
import { makeItemType, makePlugin } from "../test/fixtures";
import { PluginRow } from "./PluginRow";

const long = makePlugin("geometry-dash", "Geometry Dash", {
  provides: { item_types: [makeItemType("gd/run")], extensions: [], collections: [], commands: [], settings: [] },
  hooks: ["plan", "check", "summarize", "parse", "command", "validate"],
});

function renderRow(plugin = long) {
  render(() => <PluginRow plugin={plugin} selected={false} onSelect={() => {}} onToggle={() => {}} toggleBusy={false} />);
  return document.querySelector<HTMLElement>(".st-row-provides") as HTMLElement;
}

describe("<PluginRow/> provides list", () => {
  it("carries the full list in a title, as the line is cut short with an ellipsis when it does not fit", () => {
    const provides = renderRow();
    expect(provides).toHaveTextContent("Item type · Planner · Rules · Stats · Parser · Commands · Validator");
    expect(provides).toHaveAttribute("title", provides.textContent as string);
  });

  it("nests the status badge and the switch apart from the list (the list is neither inside them nor holds them)", () => {
    const provides = renderRow(makePlugin("p", "P", { health: { state: "degraded", error: "x", consecutive_failures: 1 } }));
    const end = document.querySelector(".st-row-end") as HTMLElement;
    expect(provides.contains(end)).toBe(false);
    expect(end.contains(provides)).toBe(false);
    expect(screen.getByRole("switch", { name: "Run P" })).toBeInTheDocument();
  });
});
