import { render, screen, waitFor, within } from "@solidjs/testing-library";
import userEvent from "@testing-library/user-event";
import { describe, expect, it } from "vitest";
import { ApiError } from "../lib/api";
import { LEVELS, WithCollections, fakeCollectionsApi, level } from "../test/collections";
import { CollectionEditor } from "./CollectionEditor";

const ENTRIES = [level("a", "Bloodbath", 1), level("b", "Sonic Wave", 2), level("c", "Deadlocked")];

async function renderEditor(entries = ENTRIES, def = LEVELS) {
  const backend = fakeCollectionsApi(entries);
  render(() => (
    <WithCollections api={backend.api}>
      <CollectionEditor def={def} />
    </WithCollections>
  ));
  await screen.findByRole("list", { name: "Levels entries" });
  await screen.findByText("Bloodbath");
  return { backend, user: userEvent.setup() };
}

const titles = () => within(screen.getByRole("list", { name: "Levels entries" })).getAllByRole("button", { expanded: false }).map((b) => b.textContent);

describe("<CollectionEditor/>", () => {
  it("lists the entries by their title in the user's order, with the count", async () => {
    await renderEditor();
    expect(titles()).toEqual(["Bloodbath", "Sonic Wave", "Deadlocked"]);
    expect(screen.getByText("3 of 5")).toBeInTheDocument();
  });

  it("says so when the collection has no entries", async () => {
    const backend = fakeCollectionsApi([]);
    render(() => (
      <WithCollections api={backend.api}>
        <CollectionEditor def={LEVELS} />
      </WithCollections>
    ));
    expect(await screen.findByText("No entries yet.")).toBeInTheDocument();
  });

  it("adds an entry with the field controls of its kinds", async () => {
    const { backend, user } = await renderEditor();
    await user.click(screen.getByRole("button", { name: "Add entry" }));
    const form = screen.getByRole("group", { name: "New entry" });
    await user.type(within(form).getByRole("textbox", { name: "Name" }), "Acu");
    await user.type(within(form).getByRole("textbox", { name: "Level ID" }), "12345");
    await user.selectOptions(within(form).getByRole("combobox", { name: "Difficulty" }), "hard");
    await user.click(within(form).getByRole("button", { name: "Save" }));

    expect(backend.put).toHaveBeenCalledWith("gd/levels", null, [
      { key: "name", value: { text: "Acu" } },
      { key: "level_id", value: { number: 12345 } },
      { key: "difficulty", value: { choice: "hard" } },
    ]);
    await waitFor(() => expect(titles()).toEqual(["Bloodbath", "Sonic Wave", "Deadlocked", "Acu"]));
    expect(screen.queryByRole("group", { name: "New entry" })).not.toBeInTheDocument();
    expect(screen.getByRole("status")).toHaveTextContent("Saved Acu.");
  });

  it("edits an entry in place under its key", async () => {
    const { backend, user } = await renderEditor();
    await user.click(screen.getByRole("button", { name: "Sonic Wave" }));
    const form = screen.getByRole("group", { name: "Edit entry" });
    const name = within(form).getByRole("textbox", { name: "Name" });
    expect(name).toHaveValue("Sonic Wave");
    await user.clear(name);
    await user.type(name, "Sonic Wave II");
    await user.click(within(form).getByRole("button", { name: "Save" }));
    expect(backend.put).toHaveBeenCalledWith("gd/levels", "b", [
      { key: "name", value: { text: "Sonic Wave II" } },
      { key: "level_id", value: { number: 2 } },
    ]);
    await waitFor(() => expect(titles()).toEqual(["Bloodbath", "Sonic Wave II", "Deadlocked"]));
  });

  it("cancels an edit without sending anything", async () => {
    const { backend, user } = await renderEditor();
    await user.click(screen.getByRole("button", { name: "Bloodbath" }));
    await user.click(screen.getByRole("button", { name: "Cancel" }));
    expect(screen.queryByRole("group")).not.toBeInTheDocument();
    expect(backend.put).not.toHaveBeenCalled();
  });

  it("writes a refusal under the field it is about and keeps the form open", async () => {
    const { backend, user } = await renderEditor();
    await user.click(screen.getByRole("button", { name: "Add entry" }));
    const form = screen.getByRole("group", { name: "New entry" });
    await user.type(within(form).getByRole("textbox", { name: "Name" }), "Copy");
    await user.type(within(form).getByRole("textbox", { name: "Level ID" }), "1");
    await user.click(within(form).getByRole("button", { name: "Save" }));
    const error = await within(form).findByRole("alert");
    expect(error).toHaveTextContent("Another entry already has this Level ID.");
    expect(within(form).getByRole("textbox", { name: "Level ID" })).toHaveAttribute("aria-invalid", "true");
    expect(within(form).getByRole("textbox", { name: "Level ID" })).toHaveAccessibleDescription("Another entry already has this Level ID.");
    expect(backend.entries()).toHaveLength(3);
    expect(screen.getByRole("group", { name: "New entry" })).toBeInTheDocument();
  });

  it("shows a refusal about the whole entry above the buttons", async () => {
    const { backend, user } = await renderEditor();
    backend.put.mockRejectedValueOnce(new ApiError("invalid", "gd/levels is full (at most 5 entries)"));
    await user.click(screen.getByRole("button", { name: "Add entry" }));
    await user.type(screen.getByRole("textbox", { name: "Name" }), "X");
    await user.click(screen.getByRole("button", { name: "Save" }));
    expect(await screen.findByText("gd/levels is full (at most 5 entries)")).toBeInTheDocument();
  });

  it("deletes an entry and says undo brings it back", async () => {
    const { backend, user } = await renderEditor();
    await user.click(screen.getByRole("button", { name: "Delete Sonic Wave" }));
    expect(backend.remove).toHaveBeenCalledWith("gd/levels", "b");
    await waitFor(() => expect(titles()).toEqual(["Bloodbath", "Deadlocked"]));
    expect(screen.getByRole("status")).toHaveTextContent("Deleted Sonic Wave. ⌘Z brings it back.");
  });

  it("moves the focus to the next entry's title after a delete, else to Add entry", async () => {
    const { user } = await renderEditor();
    await user.click(screen.getByRole("button", { name: "Delete Sonic Wave" }));
    await waitFor(() => expect(screen.getByRole("button", { name: "Deadlocked" })).toHaveFocus());
    await user.click(screen.getByRole("button", { name: "Delete Deadlocked" }));
    await waitFor(() => expect(screen.getByRole("button", { name: "Add entry" })).toHaveFocus());
  });

  it("reorders with the buttons, which stop at the ends", async () => {
    const { backend, user } = await renderEditor();
    expect(screen.getByRole("button", { name: "Move Bloodbath up" })).toBeDisabled();
    expect(screen.getByRole("button", { name: "Move Deadlocked down" })).toBeDisabled();
    await user.click(screen.getByRole("button", { name: "Move Deadlocked up" }));
    expect(backend.move).toHaveBeenCalledWith("gd/levels", "c", 1);
    await waitFor(() => expect(titles()).toEqual(["Bloodbath", "Deadlocked", "Sonic Wave"]));
  });

  it("reorders with Alt+arrow on the title and keeps the focus on the moved entry", async () => {
    const { backend, user } = await renderEditor();
    screen.getByRole("button", { name: "Bloodbath" }).focus();
    await user.keyboard("{Alt>}{ArrowDown}{/Alt}");
    expect(backend.move).toHaveBeenCalledWith("gd/levels", "a", 1);
    await waitFor(() => expect(titles()).toEqual(["Sonic Wave", "Bloodbath", "Deadlocked"]));
    await waitFor(() => expect(screen.getByRole("button", { name: "Bloodbath" })).toHaveFocus());
    // Past the end nothing is sent.
    screen.getByRole("button", { name: "Deadlocked" }).focus();
    await user.keyboard("{Alt>}{ArrowDown}{/Alt}");
    expect(backend.move).toHaveBeenCalledTimes(1);
  });

  it("turns Add entry off at the collection's limit", async () => {
    await renderEditor(ENTRIES, { ...LEVELS, max_entries: 3 });
    expect(screen.getByRole("button", { name: "Add entry" })).toBeDisabled();
    expect(screen.getByText("The collection is full.")).toBeInTheDocument();
  });
});
