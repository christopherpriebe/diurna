import { type JSX, Show } from "solid-js";
import { classNames } from "../lib/classNames";

/** Props for {@link SidebarSection}. */
export interface SidebarSectionProps {
  /** Element id of the heading; the section is labelled by it. */
  id: string;
  /** Heading text. */
  title: string;
  /** Use the warning tone for the heading (carried-over todos). */
  warn?: boolean;
  /** The heading is where focus lands when a todo row goes and nothing nearer is left (the Inbox, which is always shown). */
  focusFallback?: boolean;
  /** A control on the right of the heading (Clear). */
  action?: JSX.Element;
  /** The section's content. */
  children?: JSX.Element;
}

/** A labelled sidebar section: mono eyebrow heading (and an optional action beside it) plus content. */
export function SidebarSection(props: SidebarSectionProps) {
  return (
    <section class="sb-section" aria-labelledby={props.id}>
      <div class="sb-head">
        <h2
          id={props.id}
          class={classNames("sb-label", props.warn && "sb-label-warn")}
          tabIndex={-1}
          data-focus-fallback={props.focusFallback ? "" : undefined}
        >
          {props.title}
        </h2>
        <Show when={props.action}>{props.action}</Show>
      </div>
      {props.children}
    </section>
  );
}
