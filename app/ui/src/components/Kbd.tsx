import { type JSX, splitProps } from "solid-js";
import { classNames } from "../lib/classNames";

/** A keyboard key cap, e.g. `<Kbd>⌘</Kbd><Kbd>K</Kbd>`. */
export function Kbd(props: JSX.HTMLAttributes<HTMLElement>) {
  const [local, rest] = splitProps(props, ["class", "children"]);
  return (
    <kbd class={classNames("kbd", local.class)} {...rest}>
      {local.children}
    </kbd>
  );
}
