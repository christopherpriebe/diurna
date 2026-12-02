import { fireEvent, render, screen } from "@solidjs/testing-library";
import { createSignal } from "solid-js";
import { afterEach, describe, expect, it, vi } from "vitest";
import { COMMIT_SETTLE_MS } from "../lib/timeInput";
import { standingNight } from "../test/nights";
import { ActualForm } from "./ProposalActualForm";

function renderForm(logActual = vi.fn(async () => true), busy: () => boolean = () => false) {
  render(() => (
    <ActualForm
      proposal={standingNight("2026-10-12")}
      proposals={{ logActual, startNote: () => null, busy }}
    />
  ));
  return logActual;
}

const type = (name: string, value: string) => fireEvent.input(screen.getByLabelText(name), { target: { value } });

describe("<ActualForm/> (a standing night's actual)", () => {
  afterEach(() => vi.useRealTimers());

  it("logs 2am to 10am on its own once both times have been in for a moment", async () => {
    vi.useFakeTimers();
    const logActual = renderForm();
    type("Actual start", "02:00");
    await vi.advanceTimersByTimeAsync(COMMIT_SETTLE_MS * 2);
    expect(logActual).not.toHaveBeenCalled();
    type("Actual end", "10:00");
    await vi.advanceTimersByTimeAsync(COMMIT_SETTLE_MS - 100);
    expect(logActual).not.toHaveBeenCalled();
    await vi.advanceTimersByTimeAsync(200);
    expect(logActual).toHaveBeenCalledExactlyOnceWith(120, 600);
  });

  it("sends a pair once when the button was pressed first", async () => {
    vi.useFakeTimers();
    const logActual = renderForm();
    type("Actual start", "02:00");
    type("Actual end", "10:00");
    fireEvent.submit(screen.getByRole("form", { name: "Log actual" }));
    await vi.advanceTimersByTimeAsync(COMMIT_SETTLE_MS * 2);
    expect(logActual).toHaveBeenCalledTimes(1);
  });

  it("still asks for both times on the button", () => {
    const logActual = renderForm();
    type("Actual start", "02:00");
    fireEvent.submit(screen.getByRole("form", { name: "Log actual" }));
    expect(screen.getByRole("alert")).toHaveTextContent("Enter both times");
    expect(logActual).not.toHaveBeenCalled();
  });

  it("does not log a pair that was edited after it became whole; the button does", async () => {
    vi.useFakeTimers();
    const logActual = renderForm();
    type("Actual start", "02:00");
    type("Actual end", "10:00");
    await vi.advanceTimersByTimeAsync(COMMIT_SETTLE_MS - 100);
    type("Actual end", "09:00"); // changing the hour of a whole time
    await vi.advanceTimersByTimeAsync(COMMIT_SETTLE_MS * 3);
    expect(logActual).not.toHaveBeenCalled();
    fireEvent.submit(screen.getByRole("form", { name: "Log actual" }));
    expect(logActual).toHaveBeenCalledExactlyOnceWith(120, 540);
  });

  it("holds the pair back while another command is in flight and logs it when that is done", async () => {
    vi.useFakeTimers();
    const [busy, setBusy] = createSignal(true);
    const logActual = renderForm(vi.fn(async () => true), busy);
    type("Actual start", "02:00");
    type("Actual end", "10:00");
    await vi.advanceTimersByTimeAsync(COMMIT_SETTLE_MS * 2);
    expect(logActual).not.toHaveBeenCalled();
    setBusy(false);
    await vi.advanceTimersByTimeAsync(0);
    expect(logActual).toHaveBeenCalledExactlyOnceWith(120, 600);
  });
});
