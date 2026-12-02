import { fireEvent, render, screen } from "@solidjs/testing-library";
import { createSignal } from "solid-js";
import { afterEach, describe, expect, it, vi } from "vitest";
import type { Span } from "../lib/api";
import type { DateString } from "../lib/dates";
import { deferred, tick } from "../test/async";
import { makeItem } from "../test/fixtures";
import { COMMIT_SETTLE_MS } from "../lib/timeInput";
import { ActualSection, type ActualSectionProps } from "./ActualSection";

const NOW = new Date(2026, 9, 13, 10, 0);

/** A section whose `setActual` is `setActual`, with the shown day and stored actual as signals the test can move. */
function renderSection(setActual: ActualSectionProps["detail"]["setActual"]) {
  const [date, setDate] = createSignal<DateString>("2026-10-13");
  const [actual, setStored] = createSignal<Span | null>(null);
  const detail = { setActual, clearActual: vi.fn(), startTimer: vi.fn(), stopTimer: vi.fn(), startNote: () => null, lastNightTimer: () => null, afterNowNote: () => null, open: vi.fn() };
  render(() => (
    <ActualSection
      detail={detail}
      item={makeItem("gym", { recur: "weekly", date: "2026-10-06" })}
      date={date()}
      actual={actual()}
      now={() => NOW}
    />
  ));
  return { setDate, setStored };
}

const field = (name: string) => screen.getByLabelText(name) as HTMLInputElement;
const type = (name: string, value: string) => {
  fireEvent.change(field(name), { target: { value } });
  fireEvent.blur(field(name));
};

describe("<ActualSection/> drafts", () => {
  it("keeps the times of the pair that was sent until it is stored, and clears them after", async () => {
    const sent = deferred<boolean>();
    const setActual = vi.fn(() => sent.promise);
    renderSection(setActual);
    type("Actual start", "09:10");
    type("Actual end", "11:00");
    expect(setActual).toHaveBeenCalledWith(550, 660);
    expect(field("Actual start")).toHaveValue("09:10");
    sent.resolve(true);
    await tick();
    expect(field("Actual start")).toHaveValue("");
  });

  it("keeps a draft typed for another day while the pair for the first is still being sent", async () => {
    const sent = deferred<boolean>();
    const { setDate } = renderSection(() => sent.promise);
    type("Actual start", "09:10");
    type("Actual end", "11:00");
    setDate("2026-10-14");
    await tick();
    expect(field("Actual start")).toHaveValue(""); // the first day's draft is gone
    type("Actual start", "09:30");
    sent.resolve(true);
    await tick();
    expect(field("Actual start")).toHaveValue("09:30");
  });
});

describe("<ActualSection/> committing as the fields are filled", () => {
  afterEach(() => vi.useRealTimers());

  /** A change with no blur: what a field reports while it still has focus. */
  const typeStaying = (name: string, value: string) => {
    field(name).focus();
    fireEvent.input(field(name), { target: { value } });
    fireEvent.change(field(name), { target: { value } });
  };

  it("logs the pair once both times are in and the fields have been quiet, without leaving the field", async () => {
    vi.useFakeTimers();
    const setActual = vi.fn(async () => true);
    renderSection(setActual);
    typeStaying("Actual start", "02:00");
    await vi.advanceTimersByTimeAsync(COMMIT_SETTLE_MS + 10);
    expect(setActual).not.toHaveBeenCalled();
    typeStaying("Actual end", "10:00");
    await vi.advanceTimersByTimeAsync(COMMIT_SETTLE_MS - 100);
    expect(setActual).not.toHaveBeenCalled();
    await vi.advanceTimersByTimeAsync(200);
    // 02:00 to 10:00, which crosses midnight for a night planned 23:00 to 08:00; the detail snaps and wraps it.
    expect(setActual).toHaveBeenCalledExactlyOnceWith(120, 600);
  });

  it("says what is missing while only one time is in", async () => {
    vi.useFakeTimers();
    renderSection(async () => true);
    expect(screen.queryByText(/to log it/)).toBeNull();
    typeStaying("Actual start", "02:00");
    await vi.advanceTimersByTimeAsync(COMMIT_SETTLE_MS + 10);
    expect(screen.getByText("Add the actual end to log it.")).toBeInTheDocument();
  });

  it("commits at once on blur and on Enter, and a half-typed (empty) field is never sent", async () => {
    vi.useFakeTimers();
    const setActual = vi.fn(async () => true);
    renderSection(setActual);
    typeStaying("Actual start", "09:10");
    fireEvent.input(field("Actual end"), { target: { value: "" } });
    await vi.advanceTimersByTimeAsync(COMMIT_SETTLE_MS * 2);
    expect(setActual).not.toHaveBeenCalled();
    fireEvent.change(field("Actual end"), { target: { value: "11:00" } });
    fireEvent.keyDown(field("Actual end"), { key: "Enter" });
    await vi.advanceTimersByTimeAsync(0);
    expect(setActual).toHaveBeenCalledExactlyOnceWith(550, 660);
    await vi.advanceTimersByTimeAsync(COMMIT_SETTLE_MS * 2);
    expect(setActual).toHaveBeenCalledTimes(1);
  });

  it("commits a blur at once, even with the quiet period still running", async () => {
    vi.useFakeTimers();
    const setActual = vi.fn(async () => true);
    renderSection(setActual);
    typeStaying("Actual start", "09:10");
    fireEvent.blur(field("Actual start"));
    fireEvent.change(field("Actual end"), { target: { value: "11:00" } });
    fireEvent.blur(field("Actual end"));
    await vi.advanceTimersByTimeAsync(0);
    expect(setActual).toHaveBeenCalledExactlyOnceWith(550, 660);
  });

  it("does not log a pause between the digits of a fresh entry", async () => {
    vi.useFakeTimers();
    const setActual = vi.fn(async () => true);
    renderSection(setActual);
    typeStaying("Actual start", "02:00");
    fireEvent.blur(field("Actual start"));
    typeStaying("Actual end", "10:00");
    await vi.advanceTimersByTimeAsync(1000); // a pause shorter than the settle time
    expect(setActual).not.toHaveBeenCalled();
    fireEvent.input(field("Actual end"), { target: { value: "10:05" } });
    await vi.advanceTimersByTimeAsync(1000);
    expect(setActual).not.toHaveBeenCalled();
    await vi.advanceTimersByTimeAsync(600);
    expect(setActual).toHaveBeenCalledExactlyOnceWith(120, 605);
  });

  it("edits a stored time segment by segment and logs it once, on blur", async () => {
    vi.useFakeTimers();
    const setActual = vi.fn(async () => true);
    const { setStored } = renderSection(setActual);
    setStored({ start: 540, end: 600 });
    await vi.advanceTimersByTimeAsync(0);
    expect(field("Actual end")).toHaveValue("10:00");
    field("Actual end").focus(); // it already holds a time
    for (const value of ["11:00", "11:30", "11:45"]) {
      fireEvent.input(field("Actual end"), { target: { value } });
      fireEvent.change(field("Actual end"), { target: { value } });
      await vi.advanceTimersByTimeAsync(1000);
    }
    await vi.advanceTimersByTimeAsync(COMMIT_SETTLE_MS * 3);
    expect(setActual).not.toHaveBeenCalled();
    fireEvent.blur(field("Actual end"));
    await vi.advanceTimersByTimeAsync(0);
    expect(setActual).toHaveBeenCalledExactlyOnceWith(540, 705);
  });
});
