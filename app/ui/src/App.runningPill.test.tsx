import { fireEvent, screen, waitFor } from "@solidjs/testing-library";
import { afterEach, describe, expect, it, vi } from "vitest";
import { ApiError } from "./lib/api";
import { createFakeApi } from "./test/fakeApi";
import { makeItem, makeOccurrence } from "./test/fixtures";
import { createLoggedApi } from "./test/loggedApi";
import { renderApp } from "./test/renderApp";

afterEach(() => vi.useRealTimers());

/** Tue 13 Oct 2026 at the given time, in epoch milliseconds. */
const tue = (h: number, m: number) => new Date(2026, 9, 13, h, m, 0).getTime();

/** "Call", planned 14:00 to 15:00 on Tue 13 Oct, with a timer started at 14:05 (the fake clock reads 14:23). */
function setup(options: { running?: boolean; stopTimer?: () => Promise<null> } = {}) {
  const now = { ms: tue(14, 23) };
  const call = makeItem("call", { title: "Call", start_min: 840, dur_min: 60 });
  const logged = createLoggedApi({
    items: [call],
    occurrences: [makeOccurrence("call", "2026-10-13", [840, 900], { title: "Call" })],
    nowMs: () => now.ms,
    overrides: options.stopTimer ? { stopTimer: options.stopTimer } : undefined,
  });
  if (options.running !== false) {
    now.ms = tue(14, 5);
    void logged.api.startTimer("call", "2026-10-13");
    now.ms = tue(14, 23);
  }
  return { ...renderApp({ api: logged.api, clock: () => new Date(now.ms) }), ...logged, now };
}

const pill = () => screen.queryByRole("button", { name: /^Running: / });

describe("the toolbar's running-timer pill", () => {
  it("is there only while a timer runs", async () => {
    setup({ running: false });
    await screen.findByRole("button", { name: /^Call, Tue/ });
    expect(pill()).toBeNull();
    expect(screen.queryByRole("button", { name: "Stop timer" })).toBeNull();
  });

  it("shows the title and the elapsed time, named for a screen reader", async () => {
    setup();
    const button = await screen.findByRole("button", { name: "Running: Call, 18 minutes" });
    expect(button).toHaveTextContent("Call");
    expect(button).toHaveTextContent("18m");
    expect(button.closest(".running-pill")).not.toHaveAttribute("data-over");
    // The minute count is not a live region: it would be read out every minute.
    expect(document.querySelector(".running-pill [aria-live], .running-pill [role=status], .running-pill [role=timer]")).toBeNull();
  });

  it("ages each minute and turns to an overrun once the plan has ended", async () => {
    vi.useFakeTimers();
    const { now } = setup();
    const flush = () => vi.advanceTimersByTimeAsync(10);
    await flush();
    expect(pill()).toHaveAccessibleName("Running: Call, 18 minutes");

    now.ms = tue(14, 59);
    await vi.advanceTimersByTimeAsync(36 * 60_000);
    expect(pill()).toHaveAccessibleName("Running: Call, 54 minutes");
    expect(pill()?.closest(".running-pill")).not.toHaveAttribute("data-over");

    now.ms = tue(15, 12);
    await vi.advanceTimersByTimeAsync(13 * 60_000);
    expect(pill()).toHaveAccessibleName("Running: Call, 1 hour 7 minutes, 12 minutes over plan");
    expect(pill()).toHaveTextContent("+12m over");
    expect(pill()?.closest(".running-pill")).toHaveAttribute("data-over", "true");
  });

  it("stops the timer through the api, reloads the calendar and goes away", async () => {
    const { calls, running } = setup();
    await screen.findByRole("button", { name: "Running: Call, 18 minutes" });
    const loads = calls("occurrences").length;
    fireEvent.click(screen.getByRole("button", { name: "Stop timer" }));
    await waitFor(() => expect(pill()).toBeNull());
    expect(calls("stopTimer")).toEqual([["call"]]);
    expect(running()).toBeNull();
    expect(calls("occurrences").length).toBeGreaterThan(loads);
    // The occurrence now shows what was logged.
    await screen.findByRole("button", { name: /^Call, Tue.*actual/ });
  });

  it("leaves the open panel agreeing: it offers Start now again", async () => {
    setup();
    fireEvent.click(await screen.findByRole("button", { name: /^Call, Tue/ }));
    await screen.findByText(/Running since/);
    fireEvent.click(screen.getByRole("button", { name: "Stop timer" }));
    await waitFor(() => expect(screen.queryByText(/Running since/)).toBeNull());
    await screen.findByRole("button", { name: "Start now" });
  });

  it("opens the running occurrence in the panel when the pill is clicked, from another week too", async () => {
    setup();
    await screen.findByRole("button", { name: "Running: Call, 18 minutes" });
    fireEvent.click(screen.getByRole("button", { name: "Next week" }));
    await screen.findByRole("heading", { name: "Oct 19 – 25, 2026" });
    fireEvent.click(screen.getByRole("button", { name: /^Running: / }));
    expect(await screen.findByRole("textbox", { name: "Title" })).toHaveValue("Call");
    expect(screen.getByRole("heading", { name: "Oct 12 – 18, 2026" })).toBeInTheDocument();
    // The click did not stop anything.
    expect(pill()).not.toBeNull();
  });

  it("says so when the timer could not be stopped, and keeps the pill", async () => {
    setup({ stopTimer: () => Promise.reject(new ApiError("invalid", "Nothing to stop")) });
    fireEvent.click(await screen.findByRole("button", { name: "Stop timer" }));
    expect(await screen.findByText("Nothing to stop")).toBeInTheDocument();
    expect(pill()).not.toBeNull();
  });

  it("is not drawn for a timer the api cannot read", async () => {
    const api = createFakeApi({ overrides: { runningItem: () => Promise.reject(new Error("down")) } });
    renderApp({ api });
    await screen.findByRole("heading", { name: "Oct 12 – 18, 2026" });
    expect(pill()).toBeNull();
  });

  it("says in a polite toast that the timer stopped and how long it ran (D109)", async () => {
    setup();
    fireEvent.click(await screen.findByRole("button", { name: "Stop timer" }));
    const message = await screen.findByText("Stopped Call at 18m");
    expect(message.closest(".toast")).not.toHaveAttribute("role", "alert");
    expect(message.closest(".toast-region")).toHaveAttribute("aria-live", "polite");
  });

  it("moves focus off the removed Stop button to the stopped occurrence (D109)", async () => {
    setup();
    const stop = await screen.findByRole("button", { name: "Stop timer" });
    stop.focus();
    fireEvent.click(stop);
    await waitFor(() => expect(pill()).toBeNull());
    const box = await screen.findByRole("button", { name: /^Call, Tue/ });
    await waitFor(() => expect(box).toHaveFocus());
  });

  it("moves focus to the toolbar's Search button when the stopped occurrence is not on screen", async () => {
    setup();
    fireEvent.click(await screen.findByRole("button", { name: "Next week" }));
    await screen.findByRole("heading", { name: "Oct 19 – 25, 2026" });
    const stop = await screen.findByRole("button", { name: "Stop timer" });
    stop.focus();
    fireEvent.click(stop);
    await waitFor(() => expect(pill()).toBeNull());
    await waitFor(() => expect(screen.getByRole("button", { name: "Search" })).toHaveFocus());
  });

  it("leaves focus alone when it was not on the pill", async () => {
    setup();
    const stop = await screen.findByRole("button", { name: "Stop timer" });
    const search = screen.getByRole("button", { name: "Settings" });
    search.focus();
    fireEvent.click(stop);
    await waitFor(() => expect(pill()).toBeNull());
    expect(search).toHaveFocus();
  });
});
