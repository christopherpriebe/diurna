import { For, Show, createUniqueId } from "solid-js";
import { shortcutGroups } from "../lib/shortcutList";
import type { ShortcutPrefs } from "../state/shortcutPrefs";
import { Kbd } from "./Kbd";
import { Switch } from "./Switch";

/** Props for {@link KeyboardSection}. */
export interface KeyboardSectionProps {
  /** The keyboard preference the switch changes. */
  shortcuts: Pick<ShortcutPrefs, "singleKeys" | "setSingleKeys">;
}

/** The areas and their shortcuts, read from the key tables the app listens with. */
const GROUPS = shortcutGroups();

/**
 * Settings → Keyboard: the "Single-key shortcuts" switch (WCAG 2.1.4, D109),
 * then every shortcut, by area, with its key caps. The list is a reference and
 * not editable; it is built from `lib/shortcuts` (see `lib/shortcutList`), so
 * it cannot go out of date.
 */
export function KeyboardSection(props: KeyboardSectionProps) {
  const hintId = createUniqueId();
  return (
    <section class="st-page" aria-labelledby="st-keyboard-title">
      <header class="st-head">
        <h2 class="st-title" id="st-keyboard-title">
          Keyboard
        </h2>
        <p class="st-lead">
          Single keys work on the calendar unless you are typing in a field, or you turn them off below.
        </p>
      </header>
      <ul class="st-list">
        <li class="st-pref">
          <div class="st-pref-text">
            <span class="st-label">Single-key shortcuts</span>
            <span class="st-hint" id={hintId}>
              Letters, digits and punctuation, such as <Kbd>S</Kbd>, <Kbd>N</Kbd>, <Kbd>=</Kbd> and <Kbd>Delete</Kbd>, act without ⌘ or Ctrl. Turn them off if
              speech input or a stray key press triggers them. The shortcuts with ⌘, Ctrl or ⌥, <Kbd>Esc</Kbd> and the ← → keys keep working.
            </span>
          </div>
          <Switch label="Single-key shortcuts" aria-describedby={hintId} checked={props.shortcuts.singleKeys()} onChange={props.shortcuts.setSingleKeys} />
        </li>
      </ul>
      {/* Always in the page, with its text coming and going, so that a screen reader announces the change. */}
      <p class="st-note" role="status">
        <Show when={!props.shortcuts.singleKeys()}>
          Single-key shortcuts are off: only the keys listed with ⌘, Ctrl or ⌥, and ← →, work below.
        </Show>
      </p>
      <For each={GROUPS}>
        {(group, at) => (
          <section class="st-block" aria-labelledby={`st-keys-${at()}`}>
            <h3 class="st-eyebrow" id={`st-keys-${at()}`}>
              {group.area}
            </h3>
            <ul class="st-list">
              <For each={group.rows}>
                {(row) => (
                  <li class="st-pref">
                    <span>{row.label}</span>
                    <span class="st-keys">
                      <For each={row.combos}>
                        {(combo, index) => (
                          <>
                            {index() > 0 && <span class="st-or">or</span>}
                            <span class="st-combo">
                              <For each={combo}>{(key) => <Kbd>{key}</Kbd>}</For>
                            </span>
                          </>
                        )}
                      </For>
                    </span>
                  </li>
                )}
              </For>
            </ul>
          </section>
        )}
      </For>
      <p class="st-note">
        <Kbd>Esc</Kbd> leaves a field, then closes the proposal, the panel, the search or Settings. The Todos keys work on the todo that has focus, and the Command line keys in the command line. ⌘ is Ctrl and ⌥ is Alt on Windows and Linux.
      </p>
    </section>
  );
}
