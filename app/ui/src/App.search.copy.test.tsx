import { screen, waitFor, within } from "@solidjs/testing-library";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { ApiError } from "./lib/api";
import { box, options, palette, pressSearch, setupSearchApp } from "./test/searchApp";
import { page } from "./test/searchHits";

const heading = () => screen.getByRole("heading", { level: 1 }).textContent;

beforeEach(() => {
  Element.prototype.scrollIntoView = vi.fn(); // jsdom has no layout
});
afterEach(() => {
  Reflect.deleteProperty(Element.prototype, "scrollIntoView");
});

/** Open the palette and type `text` (the clock is Wed 14 Oct 2026). */
async function typeQuery(text: string) {
  await pressSearch();
  await userEvent.clear(box());
  await userEvent.type(box(), text);
}

/** The app, its week view, and a `copyDays` that makes `copied` items with the undo step 7. */
function setup(copied = 5, overrides: Parameters<typeof setupSearchApp>[1] = {}) {
  const copyDays = vi.fn(async () => ({ copied, undo_step: copied > 0 ? 7 : null }));
  const copyRange = vi.fn(async () => ({ copied, undo_step: copied > 0 ? 7 : null }));
  const undoStep = vi.fn(async () => ({ id: 7, label: "Copy week" }));
  return { copyDays, copyRange, undoStep, ...setupSearchApp(async () => page([]), { copyDays, copyRange, undoStep, ...overrides }) };
}

describe("copying a day or a week from the palette", () => {
  it("offers the week in the week view, names it and copies it on Enter", async () => {
    const { copyDays } = setup();
    await typeQuery("copy to oct 21");
    const row = await screen.findByRole("option", { name: "Copy the week of Oct 12 to the week of Oct 19" });
    expect(row).toHaveAttribute("aria-selected", "true");
    expect(box()).toHaveAttribute("aria-activedescendant", row.id);

    await userEvent.keyboard("{Enter}");

    expect(copyDays).toHaveBeenCalledExactlyOnceWith("2026-10-12", "2026-10-19", 7);
    expect(palette()).toBeNull();
    expect(await screen.findByText("Copied 5 items to the week of Oct 19")).toBeInTheDocument();
    expect(heading()).toBe("Oct 19 – 25, 2026");
  });

  it("offers the selected day in the day view and moves the view to the target", async () => {
    const { copyDays } = setup();
    await userEvent.click(screen.getByRole("radio", { name: "Day" }));
    await typeQuery("copy to fri");
    expect(options()).toHaveLength(1);
    await userEvent.click(screen.getByRole("option", { name: "Copy Wed, Oct 14 to Fri, Oct 16" }));

    expect(copyDays).toHaveBeenCalledExactlyOnceWith("2026-10-14", "2026-10-16", 1);
    expect(await screen.findByText("Copied 5 items to Fri, Oct 16")).toBeInTheDocument();
    expect(heading()).toBe("Fri, Oct 16, 2026");
  });

  it("offers the week of the selected date in the month view, and `copy day to` the day", async () => {
    const { copyDays } = setup();
    await userEvent.click(screen.getByRole("radio", { name: "Month" }));
    await typeQuery("copy to nov 4");
    expect(await screen.findByRole("option", { name: "Copy the week of Oct 12 to the week of Nov 2" })).toBeInTheDocument();
    await typeQuery("copy day to nov 4");
    await userEvent.keyboard("{Enter}");
    expect(copyDays).toHaveBeenCalledExactlyOnceWith("2026-10-14", "2026-11-04", 1);
  });

  it("offers Undo on the toast, which reverts exactly the copy", async () => {
    const { undoStep } = setup();
    await typeQuery("copy to oct 21");
    await userEvent.keyboard("{Enter}");
    const message = await screen.findByText("Copied 5 items to the week of Oct 19");
    await userEvent.click(within(message.closest(".toast") as HTMLElement).getByRole("button", { name: /^Undo:/ }));
    await waitFor(() => expect(undoStep).toHaveBeenCalledExactlyOnceWith(7));
  });

  it("offers nothing for the same day or week", async () => {
    setup();
    await typeQuery("copy to sun");
    expect(screen.queryByRole("option", { name: /^Copy / })).toBeNull();
    expect(screen.getByRole("combobox", { name: "Search" })).toBeInTheDocument();
  });

  it("says there was nothing to copy, stays where it is and offers no Undo", async () => {
    const { copyDays } = setup(0);
    await typeQuery("copy to oct 21");
    await userEvent.keyboard("{Enter}");
    const message = await screen.findByText("Nothing to copy in the week of Oct 12");
    expect(copyDays).toHaveBeenCalledOnce();
    expect(within(message.closest(".toast") as HTMLElement).queryByRole("button", { name: /^Undo:/ })).toBeNull();
    expect(heading()).toBe("Oct 12 – 18, 2026");
  });

  it("shows a refusal as a danger toast and stays where it is", async () => {
    setup(5, { copyDays: vi.fn(async () => Promise.reject(new ApiError("invalid", 'can\'t copy "Odd one" of 2026-10-12: unknown field'))) });
    await typeQuery("copy to oct 21");
    await userEvent.keyboard("{Enter}");
    const message = await screen.findByText(/can't copy "Odd one"/);
    expect(message.closest(".toast")).toHaveClass("toast-danger");
    expect(heading()).toBe("Oct 12 – 18, 2026");
    expect(screen.queryByText("Copied 5 items to the week of Oct 19")).toBeNull();
  });
});

describe("copying a range of days from the palette (D124)", () => {
  it("offers the range row, copies it with copyRange and moves the view to the target", async () => {
    const { copyDays, copyRange } = setup();
    await typeQuery("copy mon-wed to next mon");
    const row = await screen.findByRole("option", { name: "Copy Mon, Oct 12 – Wed, Oct 14 to Mon, Oct 26" });
    expect(row).toHaveAttribute("aria-selected", "true");

    await userEvent.keyboard("{Enter}");

    expect(copyRange).toHaveBeenCalledExactlyOnceWith("2026-10-12", "2026-10-14", "2026-10-26");
    expect(copyDays).not.toHaveBeenCalled();
    expect(palette()).toBeNull();
    expect(await screen.findByText("Copied 5 items to Mon, Oct 26 – Wed, Oct 28")).toBeInTheDocument();
    expect(heading()).toBe("Oct 26 – Nov 1, 2026");
  });

  it("offers Undo for the one step, and says when there was nothing in the range", async () => {
    const { undoStep } = setup();
    await typeQuery("copy oct 12-14 to oct 19");
    await userEvent.click(await screen.findByRole("option", { name: "Copy Mon, Oct 12 – Wed, Oct 14 to Mon, Oct 19" }));
    const message = await screen.findByText("Copied 5 items to Mon, Oct 19 – Wed, Oct 21");
    await userEvent.click(within(message.closest(".toast") as HTMLElement).getByRole("button", { name: /^Undo:/ }));
    await waitFor(() => expect(undoStep).toHaveBeenCalledExactlyOnceWith(7));
  });

  it("says nothing was copied, offers no Undo and stays", async () => {
    setup(0);
    await typeQuery("copy oct 12-14 to oct 19");
    await userEvent.keyboard("{Enter}");
    const message = await screen.findByText("Nothing to copy in Mon, Oct 12 – Wed, Oct 14");
    expect(within(message.closest(".toast") as HTMLElement).queryByRole("button", { name: /^Undo:/ })).toBeNull();
    expect(heading()).toBe("Oct 12 – 18, 2026");
  });

  it("offers no row for a target that overlaps the range", async () => {
    setup();
    await typeQuery("copy oct 12-14 to oct 13");
    expect(screen.queryByRole("option", { name: /^Copy / })).toBeNull();
  });
});

describe("focus after a copy from the palette (D109)", () => {
  it("goes to the calendar when the grid item that opened the palette is not in the shown week any more", async () => {
    setup();
    await waitFor(() => expect(document.querySelector(".wk-col [data-item-id]")).not.toBeNull());
    const opener = document.querySelector(".wk-col [data-item-id]") as HTMLElement;
    opener.focus();
    await typeQuery("copy to oct 21");
    await userEvent.keyboard("{Enter}");
    expect(await screen.findByText("Copied 5 items to the week of Oct 19")).toBeInTheDocument();
    await waitFor(() => expect(heading()).toBe("Oct 19 – 25, 2026"));
    await waitFor(() => expect(opener.isConnected).toBe(false));
    await waitFor(() => expect(document.querySelector("main")).toHaveFocus());
  });

  it("goes back to the opener when the copy fails and the week stays", async () => {
    setup(5, { copyDays: vi.fn(async () => Promise.reject(new ApiError("invalid", "can't copy"))) });
    await waitFor(() => expect(document.querySelector(".wk-col [data-item-id]")).not.toBeNull());
    const opener = document.querySelector(".wk-col [data-item-id]") as HTMLElement;
    opener.focus();
    await typeQuery("copy to oct 21");
    await userEvent.keyboard("{Enter}");
    await screen.findByText("can't copy");
    await waitFor(() => expect(opener).toHaveFocus());
  });
});
