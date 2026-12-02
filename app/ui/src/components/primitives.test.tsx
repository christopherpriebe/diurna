import { fireEvent, render, screen } from "@solidjs/testing-library";
import { describe, expect, it, vi } from "vitest";
import { Badge } from "./Badge";
import { Button } from "./Button";
import { Kbd } from "./Kbd";

describe("Button", () => {
  it("renders a secondary md button of type button by default", () => {
    render(() => <Button>Save</Button>);
    const btn = screen.getByRole("button", { name: "Save" });
    expect(btn).toHaveAttribute("class", "btn");
    expect(btn).toHaveAttribute("type", "button");
  });

  it.each([
    ["primary", "btn-primary"],
    ["ghost", "btn-ghost"],
    ["danger", "btn-danger"],
  ] as const)("maps variant %s to %s", (variant, cls) => {
    render(() => <Button variant={variant}>x</Button>);
    expect(screen.getByRole("button")).toHaveAttribute("class", `btn ${cls}`);
  });

  it.each([
    ["sm", "btn-sm"],
    ["lg", "btn-lg"],
  ] as const)("maps size %s to %s", (size, cls) => {
    render(() => <Button size={size}>x</Button>);
    expect(screen.getByRole("button")).toHaveAttribute("class", `btn ${cls}`);
  });

  it("passes through ARIA, extra classes, type and handlers", () => {
    const onClick = vi.fn();
    render(() => (
      <Button icon aria-label="Next week" class="extra" type="submit" onClick={onClick}>
        ›
      </Button>
    ));
    const btn = screen.getByRole("button", { name: "Next week" });
    expect(btn).toHaveAttribute("class", "btn btn-icon extra");
    expect(btn).toHaveAttribute("type", "submit");
    fireEvent.click(btn);
    expect(onClick).toHaveBeenCalledOnce();
  });

  it("does not fire when disabled", () => {
    const onClick = vi.fn();
    render(() => (
      <Button disabled onClick={onClick}>
        x
      </Button>
    ));
    fireEvent.click(screen.getByRole("button"));
    expect(onClick).not.toHaveBeenCalled();
  });
});

describe("Kbd", () => {
  it("renders a kbd element with the kbd class", () => {
    render(() => <Kbd>⌘</Kbd>);
    const key = screen.getByText("⌘");
    expect(key.tagName).toBe("KBD");
    expect(key).toHaveAttribute("class", "kbd");
  });

  it("appends extra classes", () => {
    render(() => <Kbd class="extra">K</Kbd>);
    expect(screen.getByText("K")).toHaveAttribute("class", "kbd extra");
  });
});

describe("Badge", () => {
  it("is neutral by default", () => {
    render(() => <Badge>Off</Badge>);
    const badge = screen.getByText("Off");
    expect(badge).toHaveAttribute("class", "badge");
  });

  it.each(["accent", "success", "warning", "danger"] as const)("applies tone %s", (tone) => {
    render(() => <Badge tone={tone}>{tone}</Badge>);
    expect(screen.getByText(tone)).toHaveAttribute("class", `badge badge-${tone}`);
  });
});
