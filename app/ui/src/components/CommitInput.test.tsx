import { fireEvent, render, screen, waitFor } from "@solidjs/testing-library";
import userEvent from "@testing-library/user-event";
import { createSignal } from "solid-js";
import { describe, expect, it, vi } from "vitest";
import { tick } from "../test/async";
import { CommitInput } from "./CommitInput";

const input = () => screen.getByLabelText("Title") as HTMLInputElement;

/**
 * A text field on the stored value `Stored`. `onCommit` decides the outcome:
 * a commit it resolves with `true` is stored (the field's `value` follows),
 * anything else is rejected and the stored value stays.
 */
function renderInput(onCommit: (value: string) => Promise<boolean>) {
  const [stored, setStored] = createSignal("Stored");
  render(() => (
    <>
      <label for="t">Title</label>
      <CommitInput
        id="t"
        type="text"
        value={stored()}
        onCommit={async (value) => {
          const accepted = await onCommit(value);
          if (accepted) setStored(value);
        }}
      />
    </>
  ));
}

describe("CommitInput", () => {
  it("shows the stored value after a rejected Enter commit, so the field is not stuck on the sent text", async () => {
    const onCommit = vi.fn(async (_value: string) => false);
    renderInput(onCommit);
    await userEvent.type(input(), "!{Enter}");
    await waitFor(() => expect(input()).toHaveValue("Stored"));
    expect(input()).toHaveFocus();
    fireEvent.blur(input()); // the blur after Enter sends nothing again
    await tick();
    expect(onCommit).toHaveBeenCalledTimes(1);
    // Later edits commit as usual.
    await userEvent.type(input(), "?{Enter}");
    expect(onCommit).toHaveBeenCalledTimes(2);
    expect(onCommit).toHaveBeenLastCalledWith("Stored?");
  });

  it("commits an Enter once, even if a blur follows", async () => {
    const onCommit = vi.fn(async (_value: string) => true);
    renderInput(onCommit);
    await userEvent.type(input(), "!{Enter}");
    fireEvent.blur(input());
    await tick();
    expect(onCommit).toHaveBeenCalledTimes(1);
    expect(input()).toHaveValue("Stored!");
  });

  it("keeps what is typed while a commit is in flight", async () => {
    let finish!: () => void;
    const onCommit = vi.fn((_value: string) => new Promise<boolean>((r) => (finish = () => r(false))));
    renderInput(onCommit);
    await userEvent.type(input(), "!{Enter}");
    await userEvent.type(input(), "?");
    finish();
    await tick();
    expect(input()).toHaveValue("Stored!?");
  });

  it("does not settle an edit of a value that filled the field while it had focus", async () => {
    vi.useFakeTimers();
    try {
      const [stored, setStored] = createSignal("");
      const onCommit = vi.fn(async (_value: string) => true);
      render(() => (
        <>
          <label for="t">Title</label>
          <CommitInput id="t" type="text" value={stored()} settleMs={500} onCommit={onCommit} />
        </>
      ));
      input().focus(); // empty when it got focus
      setStored("09:00"); // filled from outside, field still focused
      await vi.advanceTimersByTimeAsync(0);
      expect(input()).toHaveValue("09:00");
      fireEvent.input(input(), { target: { value: "09:30" } });
      await vi.advanceTimersByTimeAsync(2000);
      expect(onCommit).not.toHaveBeenCalled();
      fireEvent.blur(input());
      await vi.advanceTimersByTimeAsync(0);
      expect(onCommit).toHaveBeenCalledExactlyOnceWith("09:30");
    } finally {
      vi.useRealTimers();
    }
  });

  describe("as a textarea", () => {
    function renderTextarea(onCommit: (value: string) => Promise<unknown>) {
      const [stored, setStored] = createSignal("first");
      render(() => (
        <>
          <label for="n">Notes</label>
          <CommitInput
            id="n"
            type="textarea"
            value={stored()}
            onCommit={async (value) => {
              await onCommit(value);
              setStored(value);
            }}
          />
          <button type="button" onClick={() => setStored("from elsewhere")}>
            Refresh
          </button>
        </>
      ));
      return screen.getByLabelText("Notes") as HTMLTextAreaElement;
    }

    it("renders a textarea that takes lines and commits when it is left, not on Enter", async () => {
      const onCommit = vi.fn(async (_value: string) => undefined);
      const area = renderTextarea(onCommit);
      expect(area.tagName).toBe("TEXTAREA");
      expect(area).toHaveValue("first");
      await userEvent.type(area, "{Enter}second");
      expect(onCommit).not.toHaveBeenCalled();
      await userEvent.tab();
      await waitFor(() => expect(onCommit).toHaveBeenCalledWith("first\nsecond"));
      expect(onCommit).toHaveBeenCalledTimes(1);
    });

    it("keeps typed text when the stored value changes, and follows it otherwise", async () => {
      const area = renderTextarea(async () => undefined);
      await userEvent.type(area, "!");
      fireEvent.click(screen.getByRole("button", { name: "Refresh" })); // does not take focus away from the area
      area.focus();
      await tick();
      expect(area).toHaveValue("first!");
      await userEvent.tab();
      await tick();
      expect(area).toHaveValue("first!"); // committed, and stored is now what was sent
    });

    it("commits nothing when it was only visited", async () => {
      const onCommit = vi.fn(async (_value: string) => undefined);
      const area = renderTextarea(onCommit);
      area.focus();
      await userEvent.tab();
      await tick();
      expect(onCommit).not.toHaveBeenCalled();
    });
  });
});
