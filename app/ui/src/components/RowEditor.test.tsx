import { render, screen, waitFor, within } from "@solidjs/testing-library";
import userEvent from "@testing-library/user-event";
import { createSignal } from "solid-js";
import { describe, expect, it, vi } from "vitest";
import type { RowValue, RowsSpec, Warning } from "../lib/api";
import type { FieldWrite } from "../state/detail";
import { WithCollections, fakeCollectionsApi, level } from "../test/collections";
import { column, ok } from "../test/rowFixtures";
import { RowEditor } from "./RowEditor";

const SPEC: RowsSpec = {
  columns: [
    column("name", { text: { multiline: false } }, { required: true, placeholder: "Name" }),
    column("grade", { number: { unit: null, min: 1, max: 9, step: 1 } }),
    column("status", { choice: ["sent", "project"] }, { default: { choice: "sent" } }),
  ],
  max_rows: null,
  unique: ["name"],
};

interface Setup {
  onChange: ReturnType<typeof vi.fn<(rows: RowValue[]) => Promise<FieldWrite>>>;
  onClear: ReturnType<typeof vi.fn<() => Promise<FieldWrite>>>;
}

function renderEditor(rows: RowValue[], extra: { spec?: RowsSpec; warnings?: Warning[]; answer?: FieldWrite; disabled?: boolean } = {}): Setup {
  const onChange = vi.fn<(rows: RowValue[]) => Promise<FieldWrite>>(() => Promise.resolve(extra.answer ?? ({ ok: true } as FieldWrite)));
  const onClear = vi.fn<() => Promise<FieldWrite>>(ok);
  render(() => (
    <RowEditor
      label="Climbs"
      spec={extra.spec ?? SPEC}
      rows={rows}
      warnings={extra.warnings}
      disabled={extra.disabled}
      onChange={onChange}
      onClear={onClear}
    />
  ));
  return { onChange, onClear };
}

const A: RowValue = { name: { text: "Alpha" }, grade: { number: 3 }, status: { choice: "sent" } };
const B: RowValue = { name: { text: "Beta" }, status: { choice: "project" } };

/** The text input of a column in a row (rows counted from 1), by its accessible name. */
const cell = (row: number, col: string) => screen.getByLabelText(`Climbs row ${row} ${col}`);

describe("<RowEditor/> showing rows", () => {
  it("is a table with a header per column, a row per row, and marks the required column", () => {
    renderEditor([A, B]);
    const table = screen.getByRole("table", { name: "Climbs" });
    expect(within(table).getAllByRole("columnheader").map((h) => h.textContent)).toEqual(expect.arrayContaining([expect.stringContaining("Name"), "Grade", "Status"]));
    expect(within(table).getByRole("columnheader", { name: /Name/ })).toHaveTextContent("required");
    expect(cell(1, "Name")).toHaveValue("Alpha");
    expect(cell(1, "Grade")).toHaveValue("3");
    expect(cell(1, "Status")).toHaveValue("sent");
    expect(cell(2, "Name")).toHaveValue("Beta");
    expect(cell(2, "Grade")).toHaveValue("");
    expect(cell(2, "Status")).toHaveValue("project");
  });

  it("says so when there are no rows, and offers to add one", () => {
    renderEditor([]);
    expect(screen.getByText("No rows yet.")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Add row" })).toBeEnabled();
  });

  it("disables everything when it is locked", () => {
    renderEditor([A], { disabled: true });
    expect(cell(1, "Name")).toBeDisabled();
    expect(screen.getByRole("button", { name: "Add row" })).toBeDisabled();
    expect(screen.getByRole("button", { name: "Remove row 1" })).toBeDisabled();
  });
});

describe("<RowEditor/> adding, editing and removing", () => {
  it("adds a row with the column defaults and sends nothing until the user fills it in", async () => {
    const { onChange } = renderEditor([A]);
    await userEvent.click(screen.getByRole("button", { name: "Add row" }));
    expect(cell(2, "Name")).toHaveValue("");
    expect(cell(2, "Status")).toHaveValue("sent");
    expect(onChange).not.toHaveBeenCalled();
    expect(screen.queryByRole("alert")).toBeNull();
  });

  it("commits the whole table once when the new row gets its first value", async () => {
    const { onChange } = renderEditor([A]);
    await userEvent.click(screen.getByRole("button", { name: "Add row" }));
    await userEvent.type(cell(2, "Name"), "Gamma{Enter}");
    expect(onChange).toHaveBeenCalledTimes(1);
    expect(onChange).toHaveBeenCalledWith([A, { name: { text: "Gamma" }, status: { choice: "sent" } }]);
  });

  it("commits an edited cell as the whole value, once", async () => {
    const { onChange } = renderEditor([A, B]);
    await userEvent.clear(cell(2, "Grade"));
    await userEvent.type(cell(2, "Grade"), "7{Enter}");
    expect(onChange).toHaveBeenCalledTimes(1);
    expect(onChange).toHaveBeenCalledWith([A, { ...B, grade: { number: 7 } }]);
  });

  it("changes a choice cell from its select", async () => {
    const { onChange } = renderEditor([A]);
    await userEvent.selectOptions(cell(1, "Status"), "project");
    expect(onChange).toHaveBeenCalledTimes(1);
    expect(onChange).toHaveBeenCalledWith([{ ...A, status: { choice: "project" } }]);
  });

  it("removes a row and commits the rest once", async () => {
    const { onChange, onClear } = renderEditor([A, B]);
    await userEvent.click(screen.getByRole("button", { name: "Remove row 1" }));
    expect(onChange).toHaveBeenCalledTimes(1);
    expect(onChange).toHaveBeenCalledWith([B]);
    expect(onClear).not.toHaveBeenCalled();
    expect(cell(1, "Name")).toHaveValue("Beta");
  });

  it("clears the field when the last row is removed", async () => {
    const { onChange, onClear } = renderEditor([A]);
    await userEvent.click(screen.getByRole("button", { name: "Remove row 1" }));
    expect(onClear).toHaveBeenCalledTimes(1);
    expect(onChange).not.toHaveBeenCalled();
    expect(screen.getByText("No rows yet.")).toBeInTheDocument();
  });

  it("clears the field when the last stored row is emptied by removing it while an untouched new row remains", async () => {
    const { onChange, onClear } = renderEditor([A]);
    await userEvent.click(screen.getByRole("button", { name: "Add row" }));
    await userEvent.click(screen.getByRole("button", { name: "Remove row 1" }));
    expect(onClear).toHaveBeenCalledTimes(1);
    expect(onChange).not.toHaveBeenCalled();
  });

  it("sends nothing for removing a row that was never filled in", async () => {
    const { onChange, onClear } = renderEditor([A]);
    await userEvent.click(screen.getByRole("button", { name: "Add row" }));
    await userEvent.click(screen.getByRole("button", { name: "Remove row 2" }));
    expect(onChange).not.toHaveBeenCalled();
    expect(onClear).not.toHaveBeenCalled();
    expect(screen.queryByLabelText("Climbs row 2 Name")).toBeNull();
  });

  it("allows adding rows up to the maximum only", async () => {
    renderEditor([A], { spec: { ...SPEC, max_rows: 1 } });
    expect(screen.getByRole("button", { name: "Add row" })).toBeDisabled();
    expect(screen.getByText("At most 1 row.")).toBeInTheDocument();
  });
});

describe("<RowEditor/> reordering with the keyboard", () => {
  it("moves a row down with Alt+ArrowDown and keeps the focus on the same control", async () => {
    const { onChange } = renderEditor([A, B]);
    cell(1, "Name").focus();
    await userEvent.keyboard("{Alt>}{ArrowDown}{/Alt}");
    expect(onChange).toHaveBeenCalledTimes(1);
    expect(onChange).toHaveBeenCalledWith([B, A]);
    expect(cell(2, "Name")).toHaveValue("Alpha");
    await vi.waitFor(() => expect(cell(2, "Name")).toHaveFocus());
  });

  it("moves a row up with Alt+ArrowUp", async () => {
    const { onChange } = renderEditor([A, B]);
    cell(2, "Grade").focus();
    await userEvent.keyboard("{Alt>}{ArrowUp}{/Alt}");
    expect(onChange).toHaveBeenCalledWith([B, A]);
    await vi.waitFor(() => expect(cell(1, "Grade")).toHaveFocus());
  });

  it("does nothing at the ends and without Alt", async () => {
    const { onChange } = renderEditor([A, B]);
    cell(1, "Name").focus();
    await userEvent.keyboard("{Alt>}{ArrowUp}{/Alt}");
    cell(2, "Name").focus();
    await userEvent.keyboard("{Alt>}{ArrowDown}{/Alt}");
    await userEvent.keyboard("{ArrowDown}");
    expect(onChange).not.toHaveBeenCalled();
  });

  it("says in a hint that Alt and the arrows move a row", () => {
    renderEditor([A, B]);
    expect(screen.getByText(/moves the row/)).toBeInTheDocument();
  });
});

describe("<RowEditor/> errors under the cell", () => {
  it("marks the required cell of a row the user started, and sends nothing", async () => {
    const { onChange } = renderEditor([]);
    await userEvent.click(screen.getByRole("button", { name: "Add row" }));
    await userEvent.type(cell(1, "Grade"), "4{Enter}");
    const error = await screen.findByText("Required.");
    expect(onChange).not.toHaveBeenCalled();
    expect(cell(1, "Name")).toHaveAttribute("aria-invalid", "true");
    expect(cell(1, "Name")).toHaveAccessibleDescription(expect.stringContaining("Required."));
    expect(error.closest("li")).toHaveTextContent("Name: Required.");
  });

  it("commits once the required cell is filled, and the error goes", async () => {
    const { onChange } = renderEditor([]);
    await userEvent.click(screen.getByRole("button", { name: "Add row" }));
    await userEvent.type(cell(1, "Grade"), "4{Enter}");
    await screen.findByText("Required.");
    await userEvent.type(cell(1, "Name"), "Delta{Enter}");
    expect(onChange).toHaveBeenCalledTimes(1);
    expect(onChange).toHaveBeenCalledWith([{ name: { text: "Delta" }, grade: { number: 4 }, status: { choice: "sent" } }]);
    expect(screen.queryByText("Required.")).toBeNull();
  });

  it("refuses a cell that does not fit its column before sending anything", async () => {
    const { onChange } = renderEditor([A]);
    await userEvent.clear(cell(1, "Grade"));
    await userEvent.type(cell(1, "Grade"), "12{Enter}");
    expect(await screen.findByText("Grade must be at most 9.")).toBeInTheDocument();
    expect(onChange).not.toHaveBeenCalled();
  });

  it("refuses text that is not a number in a number cell", async () => {
    renderEditor([A]);
    await userEvent.clear(cell(1, "Grade"));
    await userEvent.type(cell(1, "Grade"), "high{Enter}");
    expect(await screen.findByText("Grade must be a number.")).toBeInTheDocument();
  });

  it("flags the second row of a unique column", async () => {
    const { onChange } = renderEditor([A, B]);
    await userEvent.clear(cell(2, "Name"));
    await userEvent.type(cell(2, "Name"), "Alpha{Enter}");
    expect(await screen.findByText("Already used in another row.")).toBeInTheDocument();
    expect(onChange).not.toHaveBeenCalled();
  });

  it("shows the problems the backend returns under the cell they name", async () => {
    const answer: FieldWrite = {
      invalid: "climbs, row 2, name: no such grade",
      problems: [
        { row: 1, column: "name", field: null, message: "No such grade." },
        { row: 0, column: null, field: null, message: "This row is odd." },
        { row: null, column: null, field: null, message: "Too many projects." },
      ],
    };
    renderEditor([A, B], { answer });
    await userEvent.clear(cell(2, "Grade"));
    await userEvent.type(cell(2, "Grade"), "5{Enter}");
    const second = await screen.findByText("No such grade.");
    // The message is in the row's notes line, which the cell is described by.
    expect(second.closest("tbody")).toContainElement(cell(2, "Name"));
    expect(cell(2, "Name")).toHaveAccessibleDescription(expect.stringContaining("No such grade."));
    expect(screen.getByText("This row is odd.")).toBeInTheDocument();
    expect(screen.getByText("Too many projects.")).toBeInTheDocument();
  });

  it("shows the message of a refusal that names no cell under the table", async () => {
    renderEditor([A], { answer: { invalid: "The table is not allowed today." } });
    await userEvent.clear(cell(1, "Grade"));
    await userEvent.type(cell(1, "Grade"), "5{Enter}");
    expect(await screen.findByRole("alert")).toHaveTextContent("The table is not allowed today.");
  });

  it("maps a backend problem back to the right row when an untouched row was left out of the value", async () => {
    const answer: FieldWrite = { invalid: "x", problems: [{ row: 1, column: "name", field: null, message: "Taken." }] };
    renderEditor([A], { answer });
    await userEvent.click(screen.getByRole("button", { name: "Add row" }));
    await userEvent.click(screen.getByRole("button", { name: "Add row" }));
    await userEvent.type(cell(3, "Name"), "Zed{Enter}");
    // The value sent was [A, Zed]: its row 1 is the third row on screen.
    const taken = await screen.findByText("Taken.");
    expect(taken.closest("tbody")).toHaveAttribute("data-row", "3");
    expect(cell(3, "Name")).toHaveAccessibleDescription(expect.stringContaining("Taken."));
  });
});

describe("<RowEditor/> warnings under the row", () => {
  const warn = (row: number | null, message: string): Warning => ({
    plugin: "climbing",
    field: { key: "climbs", row },
    severity: "warn",
    message,
    stale: false,
    context_id: "i",
    item_id: "i",
    occurrence_date: null,
    proposal: null,
  });

  it("shows a warning for a row under it, and one for the table under the table", () => {
    renderEditor([A, B], { warnings: [warn(1, "V99 is not a grade."), warn(null, "Lots of projects.")] });
    expect(screen.getByText("V99 is not a grade.").closest("tbody")).toHaveAttribute("data-row", "2");
    expect(screen.getByText("Lots of projects.")).toBeInTheDocument();
  });
});

describe("<RowEditor/> other cell kinds", () => {
  const spec: RowsSpec = {
    columns: [
      column("label", { text: { multiline: false } }, { required: true }),
      column("days", { choices: ["mon", "tue", "wed"] }),
      column("before", "segments"),
      column("done", "flag"),
      column("at", "time"),
      column("pace", { duration: { unit: "/km", min: null, max: null, precision: "seconds" } }),
    ],
    max_rows: null,
    unique: [],
  };

  it("edits a chips cell, in declared order", async () => {
    const { onChange } = renderEditor([{ label: { text: "x" }, days: { choices: ["wed"] } }], { spec });
    await userEvent.click(within(screen.getByRole("group", { name: "Climbs row 1 Days" })).getByRole("button", { name: "mon" }));
    expect(onChange).toHaveBeenCalledWith([{ label: { text: "x" }, days: { choices: ["mon", "wed"] } }]);
  });

  it("edits a step list cell with the overhead step rows", async () => {
    const { onChange } = renderEditor([{ label: { text: "x" } }], { spec });
    await userEvent.click(screen.getByRole("button", { name: "Add a step" }));
    expect(onChange).toHaveBeenCalledTimes(1);
    expect(onChange).toHaveBeenCalledWith([{ label: { text: "x" }, before: { segments: [{ label: "Step", minutes: 10 }] } }]);
  });

  it("removes the cell when its last step goes", async () => {
    const { onChange } = renderEditor([{ label: { text: "x" }, before: { segments: [{ label: "Shower", minutes: 10 }] } }], { spec });
    await userEvent.click(screen.getByRole("button", { name: /^Remove .*step 1$/ }));
    expect(onChange).toHaveBeenCalledWith([{ label: { text: "x" } }]);
  });

  it("toggles a flag, types a time and a pace with its unit", async () => {
    const { onChange } = renderEditor([{ label: { text: "x" } }], { spec });
    await userEvent.click(screen.getByRole("checkbox", { name: "Climbs row 1 Done" }));
    expect(onChange).toHaveBeenLastCalledWith([{ label: { text: "x" }, done: { flag: true } }]);
    await userEvent.type(screen.getByLabelText("Climbs row 1 At"), "7:30{Enter}");
    expect(onChange).toHaveBeenLastCalledWith([{ label: { text: "x" }, at: { time: 450 }, done: { flag: true } }]);
    await userEvent.type(screen.getByLabelText("Climbs row 1 Pace"), "5:40 /km{Enter}");
    expect(onChange).toHaveBeenLastCalledWith([{ label: { text: "x" }, pace: { duration: 340 }, at: { time: 450 }, done: { flag: true } }]);
  });
});

describe("<RowEditor/> following the stored value", () => {
  it("shows a changed stored value (an undo) while nothing is being edited", async () => {
    const [rows, setRows] = createSignal<RowValue[]>([A, B]);
    render(() => <RowEditor label="Climbs" spec={SPEC} rows={rows()} onChange={ok} onClear={ok} />);
    expect(cell(2, "Name")).toHaveValue("Beta");
    setRows([A]);
    await vi.waitFor(() => expect(screen.queryByLabelText("Climbs row 2 Name")).toBeNull());
    setRows([{ name: { text: "Omega" } }, A]);
    await vi.waitFor(() => expect(cell(1, "Name")).toHaveValue("Omega"));
  });

  it("keeps the rows being edited when the stored value changes under them", async () => {
    const [rows, setRows] = createSignal<RowValue[]>([A]);
    render(() => <RowEditor label="Climbs" spec={SPEC} rows={rows()} onChange={ok} onClear={ok} />);
    await userEvent.click(screen.getByRole("button", { name: "Add row" }));
    await userEvent.type(cell(2, "Grade"), "4{Enter}");
    await screen.findByText("Required.");
    setRows([A, B]);
    await Promise.resolve();
    expect(cell(2, "Grade")).toHaveValue("4");
    expect(screen.getByText("Required.")).toBeInTheDocument();
  });
});

describe("<RowEditor/> overlapping commits", () => {
  it("keeps what was typed and shows the refusal when the second of two commits is refused after the first finished", async () => {
    const [rows, setRows] = createSignal<RowValue[]>([A, B]);
    const resolvers: ((write: FieldWrite) => void)[] = [];
    const onChange = vi.fn(
      (_next: RowValue[]) =>
        new Promise<FieldWrite>((resolve) => {
          resolvers.push(resolve);
        }),
    );
    render(() => <RowEditor label="Climbs" spec={SPEC} rows={rows()} onChange={onChange} onClear={ok} />);
    await userEvent.clear(cell(1, "Grade"));
    await userEvent.type(cell(1, "Grade"), "5{Enter}");
    await userEvent.clear(cell(2, "Grade"));
    await userEvent.type(cell(2, "Grade"), "7{Enter}");
    expect(onChange).toHaveBeenCalledTimes(2);
    // The first finishes and the stored value is read again (it has the first edit only)...
    setRows([{ ...A, grade: { number: 5 } }, B]);
    resolvers[0]?.({ ok: true });
    await Promise.resolve();
    // ...then the second is refused.
    resolvers[1]?.({ invalid: "no", problems: [{ row: 1, column: "grade", field: null, message: "Too steep." }] });
    expect(await screen.findByText("Too steep.")).toBeInTheDocument();
    expect(cell(1, "Grade")).toHaveValue("5");
    expect(cell(2, "Grade")).toHaveValue("7");
    expect(cell(2, "Grade")).toHaveAttribute("aria-invalid", "true");
  });

  it("shows a problem whose row is gone under the table instead of dropping it", async () => {
    const answer: FieldWrite = { invalid: "x", problems: [{ row: 9, column: "name", field: null, message: "Ghost row." }] };
    renderEditor([A], { answer });
    await userEvent.clear(cell(1, "Grade"));
    await userEvent.type(cell(1, "Grade"), "5{Enter}");
    expect(await screen.findByText("Ghost row.")).toBeInTheDocument();
  });
});

describe("<RowEditor/> focus", () => {
  it("moves the focus to the new row's first cell after Add row", async () => {
    renderEditor([A]);
    await userEvent.click(screen.getByRole("button", { name: "Add row" }));
    await vi.waitFor(() => expect(cell(2, "Name")).toHaveFocus());
  });

  it("keeps the focus near a removed row: the next row's remove button, else the previous one's, else Add row", async () => {
    renderEditor([A, B]);
    await userEvent.click(screen.getByRole("button", { name: "Remove row 1" }));
    await vi.waitFor(() => expect(screen.getByRole("button", { name: "Remove row 1" })).toHaveFocus());
    await userEvent.click(screen.getByRole("button", { name: "Remove row 1" }));
    await vi.waitFor(() => expect(screen.getByRole("button", { name: "Add row" })).toHaveFocus());
  });

  it("goes to the previous row's remove button when the last row of several is removed", async () => {
    renderEditor([A, B]);
    await userEvent.click(screen.getByRole("button", { name: "Remove row 2" }));
    await vi.waitFor(() => expect(screen.getByRole("button", { name: "Remove row 1" })).toHaveFocus());
  });
});

describe("<RowEditor/> new rows", () => {
  const easy: RowsSpec = {
    columns: [column("note", { text: { multiline: false } }), column("status", { choice: ["sent", "project"] }, { required: true, default: { choice: "sent" } })],
    max_rows: null,
    unique: [],
  };

  it("counts a new row whose defaults already satisfy the required columns as part of the value", async () => {
    const { onChange } = renderEditor([], { spec: easy });
    await userEvent.click(screen.getByRole("button", { name: "Add row" }));
    expect(onChange).toHaveBeenCalledTimes(1);
    expect(onChange).toHaveBeenCalledWith([{ status: { choice: "sent" } }]);
  });

  it("marks a new row that is not saved yet and says what it needs", async () => {
    renderEditor([A]);
    await userEvent.click(screen.getByRole("button", { name: "Add row" }));
    expect(screen.getByText("Not saved yet: fill in Name.")).toBeInTheDocument();
    await userEvent.type(cell(2, "Name"), "Zed{Enter}");
    expect(screen.queryByText(/Not saved yet/)).toBeNull();
  });
});

describe("<RowEditor/> an edit reverted while the first write is in flight", () => {
  it("sends the revert too, so the stored value ends as it is on screen", async () => {
    const resolvers: ((write: FieldWrite) => void)[] = [];
    const onChange = vi.fn(
      (_next: RowValue[]) =>
        new Promise<FieldWrite>((resolve) => {
          resolvers.push(resolve);
        }),
    );
    render(() => <RowEditor label="Climbs" spec={SPEC} rows={[A, B]} onChange={onChange} onClear={ok} />);
    await userEvent.clear(cell(2, "Grade"));
    await userEvent.type(cell(2, "Grade"), "7{Enter}");
    await userEvent.clear(cell(2, "Grade"));
    await userEvent.keyboard("{Enter}");
    expect(onChange).toHaveBeenCalledTimes(2);
    expect(onChange).toHaveBeenLastCalledWith([A, B]);
  });
});

describe("<RowEditor/> warnings and moved rows", () => {
  const moved = (row: number, message: string): Warning => ({
    plugin: "climbing",
    field: { key: "climbs", row },
    severity: "warn",
    message,
    stale: false,
    context_id: "i",
    item_id: "i",
    occurrence_date: null,
    proposal: null,
  });

  it("keeps a warning on its stored row when an unsaved new row is moved above it", async () => {
    renderEditor([A, B], { warnings: [moved(1, "Beta is odd.")] });
    await userEvent.click(screen.getByRole("button", { name: "Add row" }));
    await vi.waitFor(() => expect(cell(3, "Name")).toHaveFocus());
    await userEvent.keyboard("{Alt>}{ArrowUp}{/Alt}");
    await userEvent.keyboard("{Alt>}{ArrowUp}{/Alt}");
    await vi.waitFor(() => expect(cell(1, "Name")).toHaveFocus());
    // Beta is the third row on screen now, still the second stored one.
    expect(cell(3, "Name")).toHaveValue("Beta");
    expect(screen.getByText("Beta is odd.").closest("tbody")).toHaveAttribute("data-row", "3");
  });
});

describe("<RowEditor/> warnings follow the stored rows", () => {
  const warn = (row: number, message: string): Warning => ({
    plugin: "climbing",
    field: { key: "climbs", row },
    severity: "warn",
    message,
    stale: false,
    context_id: "i",
    item_id: "i",
    occurrence_date: null,
    proposal: null,
  });

  it("drops a row warning while the rows on screen differ from the stored ones", async () => {
    renderEditor([A, B], { warnings: [warn(1, "Beta is odd.")] });
    expect(screen.getByText("Beta is odd.").closest("tbody")).toHaveAttribute("data-row", "2");
    await userEvent.click(screen.getByRole("button", { name: "Add row" }));
    await userEvent.type(cell(3, "Grade"), "4{Enter}");
    await screen.findByText("Required.");
    expect(screen.queryByText("Beta is odd.")).toBeNull();
  });
});

describe("<RowEditor/> accessibility", () => {
  it("summarises a refusal in a polite live region", async () => {
    renderEditor([A, B]);
    await userEvent.clear(cell(2, "Name"));
    await userEvent.type(cell(2, "Name"), "Alpha{Enter}");
    const live = await screen.findByRole("status");
    expect(live).toHaveAttribute("aria-live", "polite");
    expect(live).toHaveTextContent("1 problem in Climbs: Name, row 2: Already used in another row.");
  });

  it("marks required cells and refused flag and chip cells", async () => {
    const spec: RowsSpec = {
      columns: [column("label", { text: { multiline: false } }, { required: true }), column("done", "flag"), column("days", { choices: ["mon", "tue"] })],
      max_rows: null,
      unique: [],
    };
    renderEditor([{ done: { flag: true } }], { spec, answer: { invalid: "x", problems: [{ row: 0, column: "done", field: null, message: "no" }, { row: 0, column: "days", field: null, message: "no" }] } });
    expect(screen.getByLabelText("Climbs row 1 Label")).toHaveAttribute("aria-required", "true");
    await userEvent.type(screen.getByLabelText("Climbs row 1 Label"), "x{Enter}");
    await screen.findAllByText("no");
    expect(screen.getByRole("checkbox", { name: "Climbs row 1 Done" })).toHaveAttribute("aria-invalid", "true");
    expect(screen.getByRole("group", { name: "Climbs row 1 Days" })).toHaveAttribute("aria-invalid", "true");
  });

  it("describes the table by its own problems", async () => {
    renderEditor([A], { answer: { invalid: "x", problems: [{ row: null, column: null, field: null, message: "Too many climbs." }] } });
    await userEvent.clear(cell(1, "Grade"));
    await userEvent.type(cell(1, "Grade"), "5{Enter}");
    await screen.findByText("Too many climbs.");
    expect(screen.getByRole("table", { name: "Climbs" })).toHaveAccessibleDescription(expect.stringContaining("Too many climbs."));
  });

  it("describes a row's cells by the row's own problems", async () => {
    renderEditor([A, B], { answer: { invalid: "x", problems: [{ row: 0, column: null, field: null, message: "This row is odd." }] } });
    await userEvent.clear(cell(2, "Grade"));
    await userEvent.type(cell(2, "Grade"), "5{Enter}");
    await screen.findByText("This row is odd.");
    expect(cell(1, "Name")).toHaveAccessibleDescription(expect.stringContaining("This row is odd."));
  });
});

describe("<RowEditor/> with step lists (stacked in a narrow pane)", () => {
  const PRESETS: RowsSpec = {
    columns: [column("name", { text: { multiline: false } }, { required: true }), column("before", "segments"), column("after", "segments")],
    max_rows: null,
    unique: ["name"],
  };
  const gym: RowValue = {
    name: { text: "gym" },
    before: { segments: [{ label: "Pack bag", minutes: 10 }] },
    after: { segments: [{ label: "Shower", minutes: 20 }] },
  };

  it("marks the editor for the stacked layout and labels each cell with its column", () => {
    renderEditor([gym], { spec: PRESETS });
    const table = screen.getByRole("table", { name: "Climbs" });
    expect(table.closest(".re")).toHaveAttribute("data-steps");
    const cells = within(table).getAllByRole("cell");
    expect(cells.map((c) => c.getAttribute("data-label"))).toEqual(["Name", "Before", "After", null]);
  });

  it("gives a text cell the column label as its placeholder unless the column has its own", () => {
    const spec: RowsSpec = { ...PRESETS, columns: [...PRESETS.columns, column("note", { text: { multiline: false } }, { placeholder: "Anything" })] };
    renderEditor([gym], { spec });
    expect(screen.getByLabelText("Climbs row 1 Name")).toHaveAttribute("placeholder", "Name");
    expect(screen.getByLabelText("Climbs row 1 Note")).toHaveAttribute("placeholder", "Anything");
  });

  it("does not stack a table without step lists", () => {
    renderEditor([A], {});
    expect(screen.getByRole("table", { name: "Climbs" }).closest(".re")).not.toHaveAttribute("data-steps");
  });

  it("keeps the table roles, the named step controls and the remove button of each row", () => {
    renderEditor([gym], { spec: PRESETS });
    const table = screen.getByRole("table", { name: "Climbs" });
    expect(within(table).getAllByRole("columnheader").map((h) => h.textContent)).toEqual(expect.arrayContaining([expect.stringContaining("Before"), "After"]));
    expect(within(table).getAllByRole("row").length).toBeGreaterThanOrEqual(2);
    expect(screen.getByLabelText("Climbs row 1 Name")).toHaveValue("gym");
    expect(screen.getByLabelText("Climbs row 1 before step 1 label")).toHaveValue("Pack bag");
    expect(screen.getByLabelText("Climbs row 1 after step 1 minutes")).toHaveValue("20");
    expect(screen.getByRole("button", { name: "Remove row 1" })).toBeInTheDocument();
  });

  it("keeps a cell's problem under its row, described from the cell", async () => {
    const user = userEvent.setup();
    renderEditor([gym], { spec: PRESETS, answer: { invalid: "refused", problems: [{ row: 0, column: "name", field: null, message: "That name is taken." }] } });
    await user.type(screen.getByLabelText("Climbs row 1 Name"), "x{Enter}");
    const message = await screen.findByText("That name is taken.");
    expect(message.closest("tbody")).toContainElement(screen.getByLabelText("Climbs row 1 Name"));
  });
});

describe("<RowEditor/> Add row carries the entry picks over", () => {
  const RUNS: RowsSpec = {
    columns: [
      column("level", { ref: "gd/levels" }, { required: true }),
      column("start", { number: { unit: "%", min: 0, max: 100, step: null } }),
      column("end", { number: { unit: "%", min: 0, max: 100, step: null } }),
    ],
    max_rows: null,
    unique: [],
  };
  const FIRST: RowValue = { level: { ref: "b" }, start: { number: 0 }, end: { number: 40 } };

  it("starts the new row on the level above, as a default and not as an edit", async () => {
    const backend = fakeCollectionsApi([level("a", "Sonic Wave"), level("b", "Bloodbath")]);
    const onChange = vi.fn<(rows: RowValue[]) => Promise<FieldWrite>>(() => Promise.resolve({ ok: true } as FieldWrite));
    render(() => (
      <WithCollections api={backend.api}>
        <RowEditor label="Runs" spec={RUNS} rows={[FIRST]} onChange={onChange} onClear={ok} />
      </WithCollections>
    ));
    await userEvent.click(screen.getByRole("button", { name: "Add row" }));
    // The level is the one above; the numbers are empty; nothing is sent.
    await waitFor(() => expect(screen.getByRole("button", { name: "Runs row 2 Level" })).toHaveTextContent("Bloodbath"));
    expect(screen.getByLabelText("Runs row 2 Start")).toHaveValue("");
    expect(screen.getByText("Not saved yet: change a cell to add it.")).toBeInTheDocument();
    expect(onChange).not.toHaveBeenCalled();
    // Typing a run saves the row with the carried level.
    await userEvent.type(screen.getByLabelText("Runs row 2 End"), "55{Enter}");
    await waitFor(() => expect(onChange).toHaveBeenCalledTimes(1));
    expect(onChange).toHaveBeenCalledWith([FIRST, { level: { ref: "b" }, end: { number: 55 } }]);
  });

  it("starts the first row, and rows with no entry pick above, without a level", async () => {
    const backend = fakeCollectionsApi([level("b", "Bloodbath")]);
    render(() => (
      <WithCollections api={backend.api}>
        <RowEditor label="Runs" spec={RUNS} rows={[]} onChange={ok} onClear={ok} />
      </WithCollections>
    ));
    await userEvent.click(screen.getByRole("button", { name: "Add row" }));
    expect(screen.getByRole("button", { name: "Runs row 1 Level" })).toHaveTextContent("Choose");
  });
});
