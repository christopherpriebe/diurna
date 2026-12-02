import { type JSX, splitProps } from "solid-js";
import { classNames } from "../lib/classNames";

/** Visual weight of a {@link Button}. */
export type ButtonVariant = "primary" | "secondary" | "ghost" | "danger";
/** Size of a {@link Button}. */
export type ButtonSize = "sm" | "md" | "lg";

/** Props for {@link Button}: all native button attributes plus the design-system options. */
export interface ButtonProps extends JSX.ButtonHTMLAttributes<HTMLButtonElement> {
  /** Defaults to `secondary`. */
  variant?: ButtonVariant;
  /** Defaults to `md`. */
  size?: ButtonSize;
  /** Stretch to the full width of the container. */
  block?: boolean;
  /** Square, padding-free button for a single glyph; give it an `aria-label`. */
  icon?: boolean;
}

/**
 * Design-system button: ink fill (`primary`), hairline outline (`secondary`),
 * text only (`ghost`) or danger outline. Defaults to `type="button"`.
 */
export function Button(props: ButtonProps) {
  const [local, rest] = splitProps(props, [
    "variant",
    "size",
    "block",
    "icon",
    "class",
    "type",
    "children",
  ]);
  const cls = () =>
    classNames(
      "btn",
      local.variant === "primary" && "btn-primary",
      local.variant === "ghost" && "btn-ghost",
      local.variant === "danger" && "btn-danger",
      local.size === "sm" && "btn-sm",
      local.size === "lg" && "btn-lg",
      local.block && "btn-block",
      local.icon && "btn-icon",
      local.class,
    );
  return (
    <button type={local.type ?? "button"} class={cls()} {...rest}>
      {local.children}
    </button>
  );
}
