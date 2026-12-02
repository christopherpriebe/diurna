import { fireEvent, screen, waitFor, within } from "@solidjs/testing-library";
import { describe, expect, it } from "vitest";
import { ApiError } from "./lib/api";
import { createFakeApi } from "./test/fakeApi";
import { deepWork } from "./test/fixtures";
import { renderApp } from "./test/renderApp";

describe("<App/>", () => {
  it("exposes the shell landmarks", () => {
    renderApp();
    expect(screen.getByRole("complementary", { name: "Sidebar" })).toBeInTheDocument();
    expect(screen.getByRole("banner")).toBeInTheDocument();
    expect(screen.getByRole("main", { name: "Calendar" })).toBeInTheDocument();
    expect(screen.getByRole("form", { name: "Quick add" })).toBeInTheDocument();
  });

  it("renders the sidebar sections, stats and footer", () => {
    renderApp();
    const side = screen.getByRole("complementary", { name: "Sidebar" });
    expect(within(side).getByText("Diurna")).toBeInTheDocument();
    for (const name of ["Inbox", "This week"]) {
      expect(within(side).getByRole("heading", { name })).toBeInTheDocument();
    }
    expect(within(side).getByRole("textbox", { name: "Add a todo" })).toBeInTheDocument();
    expect(within(side).getByText("Task blocks")).toBeInTheDocument();
    expect(within(side).getByText("Saved locally")).toBeInTheDocument();
  });

  it("derives the toolbar range title from the clock's week", () => {
    renderApp();
    const bar = screen.getByRole("banner");
    expect(within(bar).getByRole("button", { name: "Previous week" })).toBeInTheDocument();
    expect(within(bar).getByRole("button", { name: "Today" })).toBeInTheDocument();
    expect(within(bar).getByRole("button", { name: "Next week" })).toBeInTheDocument();
    expect(within(bar).getByRole("heading", { name: "Oct 12 – 18, 2026" })).toBeInTheDocument();
    const search = within(bar).getByRole("button", { name: "Search" });
    expect(within(search).getByText("⌘")).toHaveClass("kbd");
    expect(within(search).getByText("K")).toHaveClass("kbd");
  });

  it("uses the week of a different clock", () => {
    renderApp({ clock: () => new Date(2026, 9, 28, 9, 0) });
    expect(screen.getByRole("heading", { name: "Oct 26 – Nov 1, 2026" })).toBeInTheDocument();
  });

  it("has the week grid in main and the command line below it", () => {
    renderApp();
    const main = screen.getByRole("main");
    expect(within(main).getByRole("region", { name: "Week" })).toBeInTheDocument();
    const form = screen.getByRole("form", { name: "Quick add" });
    expect(main.compareDocumentPosition(form) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
    expect(within(form).getByRole("combobox", { name: "Quick add" })).toBeInTheDocument();
    expect(within(form).getByText("›")).toBeInTheDocument();
  });

  describe("loading the week", () => {
    it("asks for Monday to the following Monday", async () => {
      const api = createFakeApi();
      renderApp({ api });
      await waitFor(() => expect(api.occurrenceCalls).toHaveLength(1));
      expect(api.occurrenceCalls[0]).toEqual({ from: "2026-10-12", to: "2026-10-19" });
    });

    it("renders the loaded items in the grid", async () => {
      renderApp({ api: createFakeApi({ occurrences: [deepWork] }) });
      const tue = screen.getByRole("group", { name: "Tuesday, October 13" });
      expect(
        await within(tue).findByRole("button", { name: "Deep work, Tue 9–11am, planned" }),
      ).toBeInTheDocument();
    });

    it("draws the now line only on today's column", async () => {
      renderApp({ api: createFakeApi({ occurrences: [deepWork] }) });
      await screen.findByRole("button", { name: /Deep work/ });
      const lines = screen.getAllByTestId("now-line");
      expect(lines).toHaveLength(1);
      expect(screen.getByRole("group", { name: "Wednesday, October 14" }).contains(lines[0] ?? null)).toBe(true);
    });

    it("shows no error when the load succeeds", async () => {
      const api = createFakeApi({ occurrences: [deepWork] });
      renderApp({ api });
      await screen.findByRole("button", { name: /Deep work/ });
      expect(screen.queryByRole("alert")).toBeNull();
    });
  });

  describe("when loading fails", () => {
    const failing = () =>
      createFakeApi({ occurrencesError: new ApiError("internal", "database is locked") });

    it("shows a non-blocking error strip", async () => {
      renderApp({ api: failing() });
      const alert = await screen.findByRole("alert");
      expect(alert).toHaveTextContent("Could not load this week: database is locked");
      // The shell and the (empty) grid stay usable.
      expect(screen.getByRole("region", { name: "Week" })).toBeInTheDocument();
      expect(screen.getAllByRole("group")).toHaveLength(7);
      expect(screen.getByRole("combobox", { name: "Quick add" })).toBeEnabled();
      expect(screen.getByRole("heading", { name: "Oct 12 – 18, 2026" })).toBeInTheDocument();
    });

    it("reloads on Retry and clears the error when it works", async () => {
      let fail = true;
      const api = createFakeApi({
        overrides: {
          occurrences: async () => {
            if (fail) throw new ApiError("internal", "database is locked");
            return [deepWork];
          },
        },
      });
      renderApp({ api });
      await screen.findByRole("alert");
      fail = false;
      fireEvent.click(screen.getByRole("button", { name: "Retry" }));
      expect(await screen.findByRole("button", { name: /Deep work/ })).toBeInTheDocument();
      await waitFor(() => expect(screen.queryByRole("alert")).toBeNull());
    });

    it("normalises a non-ApiError rejection", async () => {
      const api = createFakeApi({
        overrides: { occurrences: () => Promise.reject(new TypeError("no bridge")) },
      });
      renderApp({ api });
      expect(await screen.findByRole("alert")).toHaveTextContent("no bridge");
    });
  });
});
