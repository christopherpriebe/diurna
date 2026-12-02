import { type Accessor, For, type JSX, Show, createMemo } from "solid-js";

/** Props for {@link ByKey}. */
export interface ByKeyProps<T> {
  /** The items, which may be fresh objects after every update. */
  items: readonly T[];
  /** The identity of an item: equal keys are the same thing, whatever object carries it. */
  key: (item: T) => string;
  /** The body of one item; its accessor always returns the current item with that key. */
  children: (item: Accessor<T>) => JSX.Element;
}

/**
 * Renders one body per item, matched by `key` and never by position. A body
 * keeps its state (a half-typed cell, unsaved rows, focus) while its item
 * is replaced by a fresh object with the same key, and its accessor always
 * gives the item of its own key, so a list that reorders cannot move one
 * item's state onto another; an item that disappears takes its body with it.
 */
export function ByKey<T>(props: ByKeyProps<T>) {
  return (
    <For each={props.items.map((item) => props.key(item))}>
      {(key) => {
        const item = createMemo(() => props.items.find((candidate) => props.key(candidate) === key));
        return <Show when={item()}>{(current) => props.children(current as Accessor<T>)}</Show>;
      }}
    </For>
  );
}
