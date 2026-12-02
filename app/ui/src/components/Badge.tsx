import { type JSX, splitProps } from "solid-js";
import { classNames } from "../lib/classNames";

/** Colour tone of a {@link Badge}; only the semantic tones use colour. */
export type BadgeTone = "neutral" | "accent" | "success" | "warning" | "danger";

/** Props for {@link Badge}. */
export interface BadgeProps extends JSX.HTMLAttributes<HTMLSpanElement> {
  /** Defaults to `neutral`. */
  tone?: BadgeTone;
}

/** Small uppercase mono status pill. */
export function Badge(props: BadgeProps) {
  const [local, rest] = splitProps(props, ["tone", "class", "children"]);
  const cls = () =>
    classNames(
      "badge",
      local.tone && local.tone !== "neutral" && `badge-${local.tone}`,
      local.class,
    );
  return (
    <span class={cls()} {...rest}>
      {local.children}
    </span>
  );
}
