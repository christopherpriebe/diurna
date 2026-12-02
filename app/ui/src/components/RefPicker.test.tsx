import { fireEvent, render, screen, waitFor, within } from "@solidjs/testing-library";
import userEvent from "@testing-library/user-event";
import { createSignal } from "solid-js";
import { describe, expect, it, vi } from "vitest";
import { WithCollections, fakeCollectionsApi, level } from "../test/collections";
import { RefPicker } from "./RefPicker";

const ENTRIES = [level("a", "Bloodbath", 1), level("b", "Sonic Wave"), level("c", "Blood Lust")];

function renderPicker(initial: string | null, onChange = vi.fn()) {
  const backend = fakeCollectionsApi(ENTRIES);
  render(() => {
    const [value, setValue] = createSignal<string | null>(initial);
    return (
      <WithCollections api={backend.api}>
        <RefPicker
          collection="gd/levels"
          value={value()}
          name="Target level"
          onChange={(key) => {
            setValue(key);
            onChange(key);
          }}
        />
      </WithCollections>
    );
  });
  return { backend, onChange, user: userEvent.setup() };
}

describe("<RefPicker/>", () => {
  it("shows the title of the picked entry, not its key", async () => {
    renderPicker("b");
    expect(await screen.findByRole("button", { name: "Target level" })).toHaveTextContent("Sonic Wave");
  });

  it("shows a placeholder while nothing is picked", async () => {
    renderPicker(null);
    expect(await screen.findByRole("button", { name: "Target level" })).toHaveTextContent("Choose");
  });

  it("opens a list of the entries by title, in order, and picks one", async () => {
    const { user, onChange } = renderPicker(null);
    await user.click(await screen.findByRole("button", { name: "Target level" }));
    const options = await screen.findAllByRole("option");
    expect(options.map((o) => o.textContent)).toEqual(["Bloodbath", "Sonic Wave", "Blood Lust"]);
    await user.click(screen.getByRole("option", { name: "Sonic Wave" }));
    expect(onChange).toHaveBeenCalledWith("b");
    expect(screen.queryByRole("listbox")).not.toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Target level" })).toHaveTextContent("Sonic Wave");
  });

  it("marks the stored entry as current, and only the active option as selected", async () => {
    const { user } = renderPicker("b");
    await user.click(await screen.findByRole("button", { name: "Target level" }));
    const options = await screen.findAllByRole("option");
    expect(options.map((o) => o.textContent)).toEqual(["Bloodbath", "Sonic Wave✓ current", "Blood Lust"]);
    // The first match is active, whatever is stored.
    expect(options.map((o) => o.getAttribute("aria-selected"))).toEqual(["true", "false", "false"]);
    await user.keyboard("{ArrowDown}");
    expect(options.map((o) => o.getAttribute("aria-selected"))).toEqual(["false", "true", "false"]);
    expect(screen.getAllByText("current")).toHaveLength(1);
  });

  it("narrows the list as the user types and picks the first match with Enter", async () => {
    const { user, onChange } = renderPicker(null);
    await user.click(await screen.findByRole("button", { name: "Target level" }));
    await user.type(await screen.findByRole("combobox", { name: "Search Target level" }), "blood");
    expect((await screen.findAllByRole("option")).map((o) => o.textContent)).toEqual(["Bloodbath", "Blood Lust", "Add “blood”"]);
    await user.keyboard("{Enter}");
    expect(onChange).toHaveBeenCalledWith("a");
  });

  it("says when nothing matches", async () => {
    const { user } = renderPicker(null);
    await user.click(await screen.findByRole("button", { name: "Target level" }));
    await user.type(await screen.findByRole("combobox", { name: "Search Target level" }), "zzz");
    // Only the offer to add the title is left.
    expect(screen.getAllByRole("option").map((o) => o.textContent)).toEqual(["Add “zzz”"]);
    expect(screen.getByText("No entry matches.")).toBeInTheDocument();
  });

  it("keeps the focus in the search box and moves an active option, named by aria-activedescendant", async () => {
    const { user, onChange } = renderPicker(null);
    await user.click(await screen.findByRole("button", { name: "Target level" }));
    const search = await screen.findByRole("combobox", { name: "Search Target level" });
    await waitFor(() => expect(search).toHaveFocus());
    const options = () => screen.getAllByRole("option");
    expect(search).toHaveAttribute("aria-activedescendant", options()[0]?.id);
    await user.keyboard("{ArrowDown}{ArrowDown}");
    expect(search).toHaveFocus();
    expect(search).toHaveAttribute("aria-activedescendant", options()[2]?.id);
    await user.keyboard("{ArrowDown}");
    expect(search).toHaveAttribute("aria-activedescendant", options()[2]?.id);
    await user.keyboard("{ArrowUp}");
    expect(search).toHaveAttribute("aria-activedescendant", options()[1]?.id);
    await user.keyboard("{Enter}");
    expect(onChange).toHaveBeenCalledWith("b");
  });

  it("opens with the arrow keys on the closed button and closes with Escape, giving the focus back", async () => {
    const { user, onChange } = renderPicker(null);
    const button = await screen.findByRole("button", { name: "Target level" });
    button.focus();
    await user.keyboard("{ArrowDown}");
    expect(await screen.findByRole("listbox")).toBeInTheDocument();
    await user.keyboard("{Escape}");
    expect(screen.queryByRole("listbox")).not.toBeInTheDocument();
    expect(button).toHaveFocus();
    await user.keyboard("{ArrowUp}");
    expect(await screen.findByRole("listbox")).toBeInTheDocument();
    expect(onChange).not.toHaveBeenCalled();
  });

  it("says Unavailable when the entries cannot be loaded", async () => {
    const backend = fakeCollectionsApi(ENTRIES);
    backend.list.mockRejectedValue(new Error("database is locked"));
    const user = userEvent.setup();
    render(() => (
      <WithCollections api={backend.api}>
        <RefPicker collection="gd/levels" value={null} name="Target level" onChange={() => {}} />
      </WithCollections>
    ));
    const button = await screen.findByRole("button", { name: "Target level" });
    await waitFor(() => expect(button).toHaveTextContent("Unavailable"));
    await user.click(button);
    expect(await screen.findByRole("alert")).toHaveTextContent("database is locked");
  });

  it("clears the pick", async () => {
    const { user, onChange } = renderPicker("a");
    await user.click(await screen.findByRole("button", { name: "Target level" }));
    await user.click(await screen.findByRole("button", { name: "Clear" }));
    expect(onChange).toHaveBeenCalledWith(null);
    expect(screen.getByRole("button", { name: "Target level" })).toHaveTextContent("Choose");
  });

  it("shows a reference whose entry was deleted as missing, and lets the user pick another", async () => {
    const { user, onChange } = renderPicker("gone");
    const button = await screen.findByRole("button", { name: "Target level" });
    await waitFor(() => expect(button).toHaveTextContent("Missing entry"));
    expect(button).toHaveClass("rp-missing");
    expect(button).toHaveAttribute("aria-invalid", "true");
    expect(button).toHaveAttribute("title", expect.stringContaining("no longer exists"));
    await user.click(button);
    await user.click(await screen.findByRole("option", { name: "Bloodbath" }));
    expect(onChange).toHaveBeenCalledWith("a");
    expect(button).toHaveTextContent("Bloodbath");
    expect(button).not.toHaveClass("rp-missing");
  });

  it("cannot be opened while disabled", async () => {
    const backend = fakeCollectionsApi(ENTRIES);
    render(() => (
      <WithCollections api={backend.api}>
        <RefPicker collection="gd/levels" value={null} name="Target level" disabled onChange={() => {}} />
      </WithCollections>
    ));
    expect(await screen.findByRole("button", { name: "Target level" })).toBeDisabled();
  });
});

describe("<RefPicker/> adding a level from the search", () => {
  it("offers Add “query” when no entry has that title, and opens the entry form with the title filled in", async () => {
    const { user, backend } = renderPicker(null);
    await user.click(await screen.findByRole("button", { name: "Target level" }));
    await user.type(await screen.findByRole("combobox", { name: "Search Target level" }), "Acu");
    await user.click(await screen.findByRole("option", { name: "Add “Acu”" }));
    const form = await screen.findByRole("group", { name: "New entry" });
    expect(within(form).getByLabelText("Name")).toHaveValue("Acu");
    // The Level ID is optional: saving the title alone is fine.
    expect(backend.put).not.toHaveBeenCalled();
  });

  it("saves through the collection's put and picks the new entry", async () => {
    const { user, backend, onChange } = renderPicker(null);
    await user.click(await screen.findByRole("button", { name: "Target level" }));
    await user.type(await screen.findByRole("combobox", { name: "Search Target level" }), "Acu");
    await user.click(await screen.findByRole("option", { name: "Add “Acu”" }));
    const form = await screen.findByRole("group", { name: "New entry" });
    await user.type(within(form).getByLabelText("Level ID"), "77");
    await user.click(within(form).getByRole("button", { name: "Save" }));
    await waitFor(() => expect(onChange).toHaveBeenCalledWith("k1"));
    expect(backend.put).toHaveBeenCalledWith("gd/levels", null, [
      { key: "name", value: { text: "Acu" } },
      { key: "level_id", value: { number: 77 } },
    ]);
    expect(screen.queryByRole("listbox")).not.toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Target level" })).toHaveTextContent("Acu");
  });

  it("opens the form with Enter when nothing matches, and Cancel goes back to the list", async () => {
    const { user, onChange } = renderPicker(null);
    await user.click(await screen.findByRole("button", { name: "Target level" }));
    await user.type(await screen.findByRole("combobox", { name: "Search Target level" }), "zzz{Enter}");
    const form = await screen.findByRole("group", { name: "New entry" });
    await user.click(within(form).getByRole("button", { name: "Cancel" }));
    expect(screen.queryByRole("group", { name: "New entry" })).not.toBeInTheDocument();
    expect(await screen.findByRole("option", { name: "Add “zzz”" })).toBeInTheDocument();
    expect(onChange).not.toHaveBeenCalled();
  });

  it("stays open when Cancel removes the focused button (a browser's focusout has no related target)", async () => {
    const { user } = renderPicker(null);
    await user.click(await screen.findByRole("button", { name: "Target level" }));
    await user.type(await screen.findByRole("combobox", { name: "Search Target level" }), "zzz{Enter}");
    const form = await screen.findByRole("group", { name: "New entry" });
    await user.click(within(form).getByRole("button", { name: "Cancel" }));
    // A browser reports the removed Cancel button losing the focus, with nowhere for it to go.
    fireEvent.focusOut(screen.getByRole("listbox"), { relatedTarget: null });
    await Promise.resolve();
    expect(await screen.findByRole("option", { name: "Add “zzz”" })).toBeInTheDocument();
    expect(screen.getByRole("combobox", { name: "Search Target level" })).toHaveFocus();
  });

  it("closes when the focus leaves for nowhere and does not come back", async () => {
    const { user } = renderPicker(null);
    await user.click(await screen.findByRole("button", { name: "Target level" }));
    const search = await screen.findByRole("combobox", { name: "Search Target level" });
    await waitFor(() => expect(search).toHaveFocus());
    search.blur();
    await waitFor(() => expect(screen.queryByRole("listbox")).not.toBeInTheDocument());
  });

  it("shows a refusal of the backend in the form and keeps it open", async () => {
    const { user, onChange } = renderPicker(null);
    await user.click(await screen.findByRole("button", { name: "Target level" }));
    await user.type(await screen.findByRole("combobox", { name: "Search Target level" }), "Copy");
    await user.click(await screen.findByRole("option", { name: "Add “Copy”" }));
    const form = await screen.findByRole("group", { name: "New entry" });
    await user.type(within(form).getByLabelText("Level ID"), "1");
    await user.click(within(form).getByRole("button", { name: "Save" }));
    expect(await within(form).findByText("Another entry already has this Level ID.")).toBeInTheDocument();
    expect(onChange).not.toHaveBeenCalled();
  });

  it("still offers to add a title an entry already has, worded as another one", async () => {
    const { user } = renderPicker(null);
    await user.click(await screen.findByRole("button", { name: "Target level" }));
    await user.type(await screen.findByRole("combobox", { name: "Search Target level" }), "sonic wave");
    expect((await screen.findAllByRole("option")).map((o) => o.textContent)).toEqual(["Sonic Wave", "Add another “sonic wave”"]);
    // Enter picks the entry that is there; the unique Level ID is what guards real duplicates.
    await user.keyboard("{Enter}");
    expect(screen.getByRole("button", { name: "Target level" })).toHaveTextContent("Sonic Wave");
  });

  it("reaches Add with the arrow keys when something matches partly, and Enter opens the form", async () => {
    const { user, onChange } = renderPicker(null);
    await user.click(await screen.findByRole("button", { name: "Target level" }));
    const search = await screen.findByRole("combobox", { name: "Search Target level" });
    await user.type(search, "blood");
    const options = () => screen.getAllByRole("option");
    expect(options().map((o) => o.textContent)).toEqual(["Bloodbath", "Blood Lust", "Add “blood”"]);
    await user.keyboard("{ArrowDown}{ArrowDown}");
    const add = options()[2];
    expect(add).toHaveAttribute("aria-selected", "true");
    expect(search).toHaveAttribute("aria-activedescendant", add?.id);
    expect(options()[0]).toHaveAttribute("aria-selected", "false");
    await user.keyboard("{Enter}");
    const form = await screen.findByRole("group", { name: "New entry" });
    expect(within(form).getByLabelText("Name")).toHaveValue("blood");
    expect(onChange).not.toHaveBeenCalled();
    // The search row is out of the way and the first empty field has the focus.
    expect(screen.queryByRole("combobox", { name: "Search Target level" })).not.toBeInTheDocument();
    await waitFor(() => expect(within(form).getByLabelText("Level ID")).toHaveFocus());
  });
});

describe("<RefPicker/> entries with the same title", () => {
  const TWINS = [level("x", "Bloodbath", 1), level("y", "Bloodbath", 10565740), level("z", "Sonic Wave", 5)];

  function renderTwins(value: string | null) {
    const backend = fakeCollectionsApi(TWINS);
    render(() => (
      <WithCollections api={backend.api}>
        <RefPicker collection="gd/levels" value={value} name="Level" onChange={() => {}} />
      </WithCollections>
    ));
    return userEvent.setup();
  }

  it("tells them apart by their unique field in the list, and not the entry that is alone", async () => {
    const user = renderTwins(null);
    await user.click(await screen.findByRole("button", { name: "Level" }));
    const options = await screen.findAllByRole("option");
    expect(options.map((o) => o.textContent)).toEqual(["Bloodbath #1", "Bloodbath #10565740", "Sonic Wave"]);
    expect(options[0]?.querySelector(".rp-secondary")).toHaveTextContent("#1");
  });

  it("shows the unique field beside the picked title in the cell", async () => {
    renderTwins("y");
    const button = await screen.findByRole("button", { name: "Level" });
    await waitFor(() => expect(button).toHaveTextContent("Bloodbath #10565740"));
  });

  it("shows nothing extra for a title that is alone", async () => {
    renderTwins("z");
    const button = await screen.findByRole("button", { name: "Level" });
    await waitFor(() => expect(button).toHaveTextContent("Sonic Wave"));
    expect(button.querySelector(".rp-secondary")).toBeNull();
  });
});
