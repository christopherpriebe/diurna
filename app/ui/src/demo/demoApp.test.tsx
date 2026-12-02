import { render, screen, waitFor, within } from "@solidjs/testing-library";
import userEvent from "@testing-library/user-event";
import { describe, expect, it } from "vitest";
import { App } from "../App";
import { bootDemo, demoTheme } from "./boot";

describe("the demo", () => {
  it("reads the theme from the query string", () => {
    expect(demoTheme("?demo&theme=dark")).toBe("dark");
    expect(demoTheme("?demo&theme=light")).toBe("light");
    expect(demoTheme("?demo&theme=pink")).toBeNull();
    expect(demoTheme("?demo")).toBeNull();
  });

  it("applies a forced theme", () => {
    bootDemo("?demo&theme=dark");
    expect(document.documentElement).toHaveAttribute("data-theme", "dark");
    document.documentElement.removeAttribute("data-theme");
  });

  it("renders the sample week in the app", async () => {
    render(() => <App {...bootDemo("?demo")} />);
    const main = screen.getByRole("main", { name: "Calendar" });
    expect(await within(main).findByRole("button", { name: /^Concert, Thu 9:30–11:30pm, planned/ })).toBeInTheDocument();
    const side = screen.getByRole("complementary", { name: "Sidebar" });
    // Also named in the "Doesn't fit" notice, so look for its checkbox.
    expect(await within(side).findByRole("checkbox", { name: "Renew passport" })).toBeInTheDocument();
    expect(within(screen.getByRole("banner")).getByRole("heading", { name: "Oct 12 – 18, 2026" })).toBeInTheDocument();
  });
});

describe("the demo's Add work time", () => {
  it("makes an open block, summarised as open for todos, that appears on the grid", async () => {
    render(() => <App {...bootDemo("?demo")} />);
    await userEvent.click((await screen.findAllByRole("button", { name: /^Add work time for / }))[0] as HTMLElement);
    const field = screen.getByRole("combobox", { name: "Quick add" });
    expect((field as HTMLInputElement).value).toMatch(/^\/block Work \w+ \+todos $/);
    await waitFor(() => expect(document.querySelector(".cmdline-summary")).toHaveTextContent(/^Task block ▾ · Work · .* · open for todos$/));
    await userEvent.type(field, "{Enter}");
    const main = screen.getByRole("main", { name: "Calendar" });
    await userEvent.click(await within(main).findByRole("button", { name: /^Work, / }));
    const aside = await screen.findByRole("complementary", { name: "Item details" });
    expect(await within(aside).findByRole("switch", { name: /Fill this block with todos/ })).toBeChecked();
  });
});

describe("the demo's plugin fields (screen 2b)", () => {
  it("shows the run's fields in the plan/actual grid, its overhead chain with presets, and the plugins' week stats", async () => {
    render(() => <App {...bootDemo("?demo")} />);
    const side = screen.getByRole("complementary", { name: "Sidebar" });
    expect(await within(side).findByText("6.2 / 27 km")).toBeInTheDocument();
    expect(within(side).getByText("Running")).toBeInTheDocument();
    expect(within(side).getByText("Sleep, avg")).toBeInTheDocument();
    await waitFor(() => expect(within(side).getByText(/Saved locally · 5 plugins/)).toBeInTheDocument());

    await userEvent.click(await screen.findByRole("button", { name: /^Easy run · 6 km, Tue/ }));
    const aside = await screen.findByRole("complementary", { name: "Item details" });
    expect(await within(aside).findByLabelText("Distance, plan")).toHaveValue("6");
    expect(within(aside).getByLabelText("Distance, actual")).toHaveValue("6.2");
    expect(within(aside).getByText("+3%")).toBeInTheDocument();
    expect(within(aside).getByRole("radio", { name: "4" })).toBeChecked();
    expect(within(aside).getByRole("radio", { name: "easy" })).toBeChecked();
    expect(within(aside).getByLabelText("Pace, actual")).toHaveValue("5:32");
    const overhead = within(aside).getByRole("region", { name: /Overhead/ });
    expect(within(overhead).getByText("core-overhead")).toBeInTheDocument();
    expect(within(overhead).getByLabelText("Before step 1 label")).toHaveValue("Warm-up");
    expect(await within(overhead).findByRole("combobox", { name: "Apply preset" })).toBeInTheDocument();
  });
});

describe("the demo's level collection (M4-04a)", () => {
  it("shows the planned level of the Friday practice as an entry picker with the level's title", async () => {
    render(() => <App {...bootDemo("?demo")} />);
    await userEvent.click(await screen.findByRole("button", { name: /^GD practice/ }));
    const aside = await screen.findByRole("complementary", { name: "Item details" });
    const picker = await within(aside).findByRole("button", { name: "Level, plan" });
    await waitFor(() => expect(picker).toHaveTextContent("Bloodbath"));
    await userEvent.click(picker);
    const options = within(await screen.findByRole("listbox", { name: "Level, plan, entries" })).getAllByRole("option");
    // The stored level is marked as current; only the title is compared here.
    expect(options.map((o) => o.querySelector(".rp-title")?.textContent)).toEqual(["Bloodbath", "Deadlocked", "Sonic Wave"]);
    expect(options[0]).toHaveTextContent("current");
  });

  it("edits the levels in Settings → Plugins → Geometry Dash", async () => {
    const user = userEvent.setup();
    render(() => <App {...bootDemo("?demo")} />);
    await screen.findByRole("main", { name: "Calendar" });
    await user.keyboard(",");
    await user.click(await screen.findByRole("button", { name: /^Geometry Dash/ }));
    const levels = await screen.findByRole("region", { name: "Levels collection" });
    await waitFor(() => expect(within(levels).getAllByRole("button", { name: /^Move .* up$/ })).toHaveLength(3));
    await user.click(within(levels).getByRole("button", { name: "Add entry" }));
    await user.type(within(levels).getByRole("textbox", { name: "Name" }), "Acu");
    await user.click(within(levels).getByRole("button", { name: "Save" }));
    expect(await within(levels).findByRole("button", { name: "Acu" })).toBeInTheDocument();
    expect(within(levels).getByText("4 of 5000")).toBeInTheDocument();
  });
});

describe("undo and the collections", () => {
  it("lists a deleted entry again in the picker after ⌘Z, even though the collection was loaded before", async () => {
    const user = userEvent.setup();
    render(() => <App {...bootDemo("?demo")} />);
    await screen.findByRole("main", { name: "Calendar" });
    await user.keyboard(",");
    await user.click(await screen.findByRole("button", { name: /^Geometry Dash/ }));
    const levels = await screen.findByRole("region", { name: "Levels collection" });
    await waitFor(() => expect(within(levels).getAllByRole("button", { name: /^Delete / })).toHaveLength(3));
    await user.click(within(levels).getByRole("button", { name: "Delete Deadlocked" }));
    await waitFor(() => expect(within(levels).queryByRole("button", { name: "Delete Deadlocked" })).not.toBeInTheDocument());
    // Back to the calendar, where ⌘Z works.
    await user.keyboard("{Escape}");
    await waitFor(() => expect(screen.queryByRole("region", { name: "Levels collection" })).not.toBeInTheDocument());
    await user.keyboard("{Meta>}z{/Meta}");
    await user.click(await screen.findByRole("button", { name: /^GD practice/ }));
    const aside = await screen.findByRole("complementary", { name: "Item details" });
    await user.click(await within(aside).findByRole("button", { name: "Level, plan" }));
    const names = within(await screen.findByRole("listbox", { name: "Level, plan, entries" })).getAllByRole("option");
    await waitFor(() => expect(names.map((o) => o.textContent)).toContain("Deadlocked"));
  });
});

describe("the palette's plugin commands (M4-05)", () => {
  it("lists the demo plugin's commands once it is retried, previews and runs one on the selected session, and ⌘Z undoes it", async () => {
    const user = userEvent.setup();
    render(() => <App {...bootDemo("?demo")} />);
    await screen.findByRole("main", { name: "Calendar" });
    // Geometry Dash starts paused, so the palette does not offer it.
    await user.keyboard("{Control>}k{/Control}");
    await user.type(screen.getByRole("combobox", { name: "Search" }), "level");
    expect(within(screen.getByRole("dialog", { name: "Search" })).queryByRole("option", { name: /^Geometry Dash:/ })).toBeNull();
    await user.keyboard("{Escape}");
    await user.keyboard(",");
    await user.click(await screen.findByRole("button", { name: /^Geometry Dash/ }));
    await user.click(await screen.findByRole("button", { name: "Retry now" }));
    await user.keyboard("{Escape}");
    await user.click(await screen.findByRole("button", { name: /^GD practice/ }));
    await screen.findByRole("complementary", { name: "Item details" });

    await user.keyboard("{Control>}k{/Control}");
    const dialog = screen.getByRole("dialog", { name: "Search" });
    await user.clear(screen.getByRole("combobox", { name: "Search" })); // the palette kept "level"
    const command = await within(dialog).findByRole("option", { name: "Geometry Dash: Make this the current level" });
    expect(command).toHaveAttribute("aria-selected", "true");
    await waitFor(() => expect(command).toHaveTextContent("Make Sonic Wave the current level"));
    await user.keyboard("{Enter}");
    expect(await screen.findByText("Ran: Make this the current level")).toBeInTheDocument();
    expect(screen.queryByRole("dialog", { name: "Search" })).toBeNull();
    await user.keyboard("{Control>}z{/Control}");
    expect(await screen.findByText("Undid: Make this the current level")).toBeInTheDocument();
  });
});

describe("the demo's sources", () => {
  it("import neither vitest nor the test doubles, so a build can ship them", () => {
    const files = import.meta.glob(["./*.ts", "!./*.test.ts"], { query: "?raw", import: "default", eager: true });
    const sources = Object.entries(files) as [string, string][];
    expect(sources.length).toBeGreaterThan(5);
    for (const [file, text] of sources) {
      expect(text, file).not.toMatch(/from "vitest"|from "\.\.\/test\//);
    }
  });
});
