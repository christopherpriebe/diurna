import { render, screen, within } from "@solidjs/testing-library";
import { describe, expect, it } from "vitest";
import type { DayWarning } from "../lib/api";
import { DayHeaders } from "./DayHeaders";

const days = ["2026-10-12", "2026-10-13", "2026-10-14"];
const warning = (day: string, message: string, severity: DayWarning["severity"] = "warn", stale = false): DayWarning => ({
  plugin: "core-sleep",
  day,
  severity,
  message,
  stale,
});

function renderHeaders(warnings: DayWarning[]) {
  render(() => (
    <DayHeaders
      days={days}
      selected="2026-10-13"
      now={() => new Date(2026, 9, 13, 9, 0)}
      onSelectDay={() => {}}
      warnings={(day) => warnings.filter((w) => w.day === day)}
    />
  ));
}

describe("<DayHeaders/> day warnings", () => {
  it("shows a day warning in that day's header, as text the button is described by", () => {
    renderHeaders([warning("2026-10-14", "Three nights under 6 hours.", "conflict")]);
    const header = screen.getByRole("button", { name: /^Wed 14/ });
    expect(within(header).getByText(/Three nights under 6 hours\./)).toBeInTheDocument();
    expect(header).toHaveAccessibleDescription("core-sleep: Three nights under 6 hours. (conflict).");
    expect(header.querySelector(".wk-warn--conflict")).not.toBeNull();
    // The other days have none.
    expect(screen.getByRole("button", { name: /^Mon 12/ }).querySelector(".wk-warn")).toBeNull();
  });

  it("marks the header with the worst severity and lists every message", () => {
    renderHeaders([warning("2026-10-13", "Up late.", "conflict"), warning("2026-10-13", "Slept little.", "info")]);
    const header = screen.getByRole("button", { name: /^Tue 13/ });
    expect(header.querySelector(".wk-warn--conflict")).not.toBeNull();
    expect(header).toHaveAccessibleDescription("core-sleep: Up late. (conflict). core-sleep: Slept little. (info).");
  });

  it("says a stale warning is the last known one", () => {
    renderHeaders([warning("2026-10-12", "Slept little.", "warn", true)]);
    expect(screen.getByRole("button", { name: /^Mon 12/ }).querySelector(".wk-warn")).toHaveAttribute("data-stale", "true");
  });

  it("shows nothing without warnings", () => {
    renderHeaders([]);
    expect(document.querySelector(".wk-warn")).toBeNull();
  });
});
