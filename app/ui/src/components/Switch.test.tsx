import { render, screen } from "@solidjs/testing-library";
import userEvent from "@testing-library/user-event";
import { createSignal } from "solid-js";
import { describe, expect, it, vi } from "vitest";
import { Switch } from "./Switch";

describe("Switch", () => {
  it("is a switch named by its label, with On or Off beside it", async () => {
    const [on, setOn] = createSignal(true);
    const user = userEvent.setup();
    render(() => <Switch label="Run Sleep" checked={on()} onChange={setOn} />);
    const toggle = screen.getByRole("switch", { name: "Run Sleep" });
    expect(toggle).toBeChecked();
    expect(screen.getByText("On")).toBeInTheDocument();
    await user.click(toggle);
    expect(toggle).not.toBeChecked();
    expect(screen.getByText("Off")).toBeInTheDocument();
  });

  it("stays where the owner leaves it when the owner refuses the flip", async () => {
    const onChange = vi.fn();
    const user = userEvent.setup();
    render(() => <Switch label="Run X" checked={true} onChange={onChange} />);
    await user.click(screen.getByRole("switch"));
    expect(onChange).toHaveBeenCalledWith(false);
    expect(screen.getByRole("switch")).toBeChecked();
  });

  it("cannot be flipped while disabled", async () => {
    const onChange = vi.fn();
    const user = userEvent.setup();
    render(() => <Switch label="Run X" checked={false} disabled onChange={onChange} />);
    await user.click(screen.getByRole("switch"));
    expect(onChange).not.toHaveBeenCalled();
  });
});
