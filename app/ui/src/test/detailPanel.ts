/**
 * Fixtures and queries shared by the detail panel's app-level tests
 * (`App.detail.test.tsx`, `App.detail.races.test.tsx`).
 */
import { fireEvent, screen, waitFor } from "@solidjs/testing-library";
import userEvent from "@testing-library/user-event";
import { expect } from "vitest";
import type { Item } from "../lib/api";
import { createFakeApi } from "./fakeApi";
import { deepWork, makeItem, makeOccurrence } from "./fixtures";
import { renderApp } from "./renderApp";

/** The stored item behind the `deepWork` occurrence: Tue 13 Oct, 9:00 to 11:00. */
export const DW: Item = makeItem("dw", { title: "Deep work", dur_min: 120 });
/** A weekly series: Tuesdays 9:00 to 10:00 from 6 Oct; its 13 Oct occurrence is {@link gymOccurrence}. */
export const GYM: Item = makeItem("gym", { title: "Gym", date: "2026-10-06", recur: "weekly" });
/** The 13 Oct occurrence of {@link GYM}. */
export const gymOccurrence = makeOccurrence("gym", "2026-10-13", [540, 600], { title: "Gym", recurring: true });

/** Accessible name of the panel. */
export const ASIDE = { name: "Item details" };

/** The panel, or `null` when it is closed. */
export const panel = () => screen.queryByRole("complementary", ASIDE);
/** The panel's title field. */
export const title = () => screen.getByRole("textbox", { name: "Title" }) as HTMLInputElement;
/** A labelled field of the panel (Date, Start, End, Repeat, ...). */
export const field = (name: string) => screen.getByLabelText(name) as HTMLInputElement;
/** Waits for the panel to show the stored item with this title. */
export const shows = (text: string) => waitFor(() => expect(title()).toHaveValue(text));

/**
 * Click the item on the grid whose button matches `name` and wait for the panel; returns it.
 * An item that crosses midnight has a box in two columns (the grid draws the whole day, D53): the first is clicked.
 */
export const openItem = async (name: RegExp) => {
  const [box] = await screen.findAllByRole("button", { name });
  await userEvent.click(box as HTMLElement);
  return screen.findByRole("complementary", ASIDE);
};

/** Type a value into a date or time field and leave it, which commits it. */
export const commitField = (el: HTMLElement, value: string) => {
  fireEvent.change(el, { target: { value } });
  fireEvent.blur(el);
};

/** Render the app on an api whose command line parses to `Deep work` and adds item `dw`. */
export function renderQuickAddApp() {
  const api = createFakeApi({
    items: [DW],
    occurrences: [deepWork],
    overrides: {
      parseReadings: async () => [
        { type_id: "core/event", title: "Deep work", date: "2026-10-13", start_min: 540, dur_min: 120 },
      ],
      quickAdd: async () => ({ id: "dw", warnings: [], undo_step: null }),
    },
  });
  return renderApp({ api });
}
