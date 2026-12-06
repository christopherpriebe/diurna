import { screen, waitFor } from "@solidjs/testing-library";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { Api, Plugin, Proposal } from "./lib/api";
import { ghost, plugin, pluginsWith, standingNight } from "./test/proposalFixtures";
import { itemHit, page } from "./test/searchHits";
import { box, options, palette, pressSearch, setupSearchApp } from "./test/searchApp";

const heading = () => screen.getByRole("heading", { level: 1 }).textContent;

beforeEach(() => {
  Element.prototype.scrollIntoView = vi.fn(); // jsdom has no layout
});
afterEach(() => {
  Reflect.deleteProperty(Element.prototype, "scrollIntoView");
});

const LONG = ghost("long", "Long run · 14 km", "2026-10-17", 540);
const NEXT = ghost("next", "Long run · 16 km", "2026-10-24", 540);

/** The app (Wed 14 Oct 2026, week view) with `proposals` on offer and no search hits. */
function setup(proposals: Proposal[], plugins?: Plugin[], search: Api["search"] = async () => page([])) {
  return setupSearchApp(search, { pluginState: async () => pluginsWith(proposals, plugins) });
}

/** Open the palette and type `text`. */
async function typeQuery(text: string) {
  await pressSearch();
  await userEvent.clear(box());
  await userEvent.type(box(), text);
}

/** The proposal rows. */
const proposalRows = () => screen.queryAllByRole("option", { name: /Proposal/ });

describe("proposals in the palette (D114)", () => {
  it("lists a ghost whose title matches, under a Proposals heading, with the dashed glyph and the weekday and start", async () => {
    setup([LONG]);
    await waitFor(() => expect(document.querySelectorAll('[data-testid="ghost"]')).toHaveLength(1));
    await typeQuery("long");
    const row = await screen.findByRole("option", { name: "Long run · 14 km, Proposal · Sat 9am" });
    expect(row.querySelector(".palette-glyph-proposal")).not.toBeNull();
    expect(row.querySelector(".palette-glyph-todo")).toBeNull();
    expect(row.querySelector(".palette-title mark")).toHaveTextContent("Long");
    const group = row.closest('[role="group"]') as HTMLElement;
    expect(group).toHaveAccessibleName("Proposals");
  });

  it("finds it in any case, and not by a word the title does not have", async () => {
    setup([LONG]);
    await typeQuery("LONG");
    await screen.findByRole("option", { name: /Proposal/ });
    await userEvent.clear(box());
    await userEvent.type(box(), "tempo");
    expect(await screen.findByText(/Nothing matches/)).toBeInTheDocument();
    expect(proposalRows()).toHaveLength(0);
  });

  it("opens the week and the card on Enter, and closes the palette", async () => {
    setup([LONG, NEXT]);
    await typeQuery("14 km");
    const row = await screen.findByRole("option", { name: /Proposal/ });
    expect(row).toHaveAttribute("aria-selected", "true"); // the first entry: nothing else matches
    expect(box()).toHaveAttribute("aria-activedescendant", row.id);
    await userEvent.keyboard("{Enter}");
    expect(palette()).toBeNull();
    expect(heading()).toBe("Oct 12 – 18, 2026");
    expect(await screen.findByRole("dialog", { name: "Long run · 14 km" })).toBeInTheDocument();
  });

  it("moves to the week of a proposal in another week before opening its card", async () => {
    setup([LONG, NEXT]);
    await typeQuery("16 km");
    await screen.findByRole("option", { name: "Long run · 16 km, Proposal · Sat Oct 24 9am" });
    await userEvent.keyboard("{Enter}");
    expect(palette()).toBeNull();
    expect(heading()).toBe("Oct 19 – 25, 2026");
    expect(await screen.findByRole("dialog", { name: "Long run · 16 km" })).toBeInTheDocument();
    expect(document.querySelector('.wk-col[data-date="2026-10-24"]')).not.toBeNull();
  });

  it("is reached with the arrow keys after the hits, and a click opens it", async () => {
    setup([LONG], undefined, async () => page([itemHit("x", { title: "Long lunch", title_match: { start: 0, end: 4 } })]));
    await typeQuery("long");
    await screen.findByRole("option", { name: /Long lunch/ });
    await waitFor(() => expect(options()).toHaveLength(2));
    expect(options()[0]).toHaveAttribute("aria-selected", "true"); // the item hit
    await userEvent.keyboard("{ArrowDown}");
    expect(options()[1]).toHaveAccessibleName(/Proposal/);
    expect(options()[1]).toHaveAttribute("aria-selected", "true");
    await userEvent.click(options()[1] as HTMLElement);
    expect(palette()).toBeNull();
    expect(await screen.findByRole("dialog", { name: "Long run · 14 km" })).toBeInTheDocument();
  });

  it("lists the 'N more' line of a capped answer after the hits and before the proposals, which are still the next stops (D128)", async () => {
    setup([LONG], undefined, async () => page([itemHit("x", { title: "Long lunch", title_match: { start: 0, end: 4 } })], 300));
    await typeQuery("long");
    await screen.findByRole("option", { name: /Long lunch/ });
    const line = await screen.findByText("299 more — keep typing");
    await waitFor(() => expect(options()).toHaveLength(2));
    const [hit, proposal] = options() as [HTMLElement, HTMLElement];
    expect(hit.compareDocumentPosition(line) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
    expect(line.compareDocumentPosition(proposal) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
    await userEvent.keyboard("{ArrowDown}");
    expect(proposal).toHaveAttribute("aria-selected", "true"); // the line is not a stop between them
  });

  it("does not list a standing proposal (a night of sleep)", async () => {
    setup([standingNight("2026-10-14"), LONG]);
    await typeQuery("long");
    await screen.findByRole("option", { name: /Long run/ });
    expect(proposalRows()).toHaveLength(1); // the night is "Long sleep": it matches the text but is not a ghost
  });

  it("lists a stale ghost, as the grid draws it, but not the ghost of a plugin that is off", async () => {
    setup([ghost("old", "Long old run", "2026-10-17", 540, { stale: true }), ghost("off", "Long off run", "2026-10-18", 540, { plugin: "gone", context_id: "proposal:gone:off" })], [
      plugin("running", "Running", { health: { state: "paused", error: "slow", consecutive_failures: 3 } }),
      plugin("gone", "Gone", { enabled: false }),
    ]);
    await typeQuery("long");
    // The stale one is drawn on the grid, faint, so it is found too (said so on its row); the one of the plugin that is off is not.
    const row = await screen.findByRole("option", { name: /Long old run/ });
    expect(row).toHaveAccessibleName("Long old run, Proposal · stale · Sat 9am");
    expect(screen.queryByRole("option", { name: /Long off run/ })).toBeNull();
  });

  it("finds one in the month view too, and opens it in the week", async () => {
    setup([LONG]);
    await userEvent.click(screen.getByRole("radio", { name: "Month" }));
    await typeQuery("long");
    await screen.findByRole("option", { name: /Proposal/ });
    await userEvent.keyboard("{Enter}");
    expect(await screen.findByRole("dialog", { name: "Long run · 14 km" })).toBeInTheDocument();
    expect(screen.getByRole("radio", { name: "Week" })).toBeChecked();
  });

  it("puts focus on the ghost on the grid", async () => {
    setup([LONG]);
    await typeQuery("long");
    await screen.findByRole("option", { name: /Proposal/ });
    await userEvent.keyboard("{Enter}");
    await screen.findByRole("dialog", { name: "Long run · 14 km" });
    expect(document.activeElement).toHaveAttribute("data-item-id", LONG.context_id);
  });
});
