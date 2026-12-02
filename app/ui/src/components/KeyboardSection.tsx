import { For } from "solid-js";
import { shortcutGroups } from "../lib/shortcutList";
import { Kbd } from "./Kbd";

/** The areas and their shortcuts, read from the key tables the app listens with. */
const GROUPS = shortcutGroups();

/**
 * Settings → Keyboard: every shortcut, by area, with its key caps. It is a
 * reference and not editable. The list is built from `lib/shortcuts` (see
 * `lib/shortcutList`), so it cannot go out of date.
 */
export function KeyboardSection() {
  return (
    <section class="st-page" aria-labelledby="st-keyboard-title">
      <header class="st-head">
        <h2 class="st-title" id="st-keyboard-title">
          Keyboard
        </h2>
        <p class="st-lead">Single keys work on the calendar unless you are typing in a field.</p>
      </header>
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
