/**
 * State of the search palette: whether it is open, the query, its hits and
 * the active one.
 *
 * Typing does not search at once. {@link Search.setQuery} stores the text and
 * (re)starts a debounce timer ({@link SEARCH_DEBOUNCE_MS}); when it fires,
 * `api.search` is asked for the trimmed text. Opening the palette searches at
 * once for the text it still holds (the prototype's `openSearch`). Same
 * pattern as the quick-add line:
 *
 * - `generation` is bumped by everything that makes an in-flight answer
 *   obsolete (new text, a new request, closing, disposal). A request shows its
 *   answer only if its number is still current, so a slow answer for older
 *   text never replaces a newer one.
 * - `answered` is the trimmed query the shown hits are the answer for (`""`
 *   for an empty query, which needs no request). While a newer query waits for
 *   its answer the old hits stay on screen, but no "Nothing matches" message
 *   is shown, since that would be about other text.
 * - An empty query clears the hits at once and cancels any pending request.
 *
 * ## Commands
 *
 * With a {@link CommandSource} the plugin commands the query finds (D57 in
 * `docs/decisions.md`) are listed *before* the hits (design 2d). They are found at once, without a request, and
 * share the index space of the active entry: `0 .. commands.length - 1` are the
 * commands, the hits follow. A new query makes the first entry active; the answer
 * to a search moves the active entry to the first hit only if it was on a hit.
 * Enter on a typed query therefore runs the first matching command, and opens
 * the first hit only when no command matches.
 *
 * @module
 */
import { type Accessor, batch, createComputed, createMemo, createSignal, onCleanup, untrack } from "solid-js";
import { type Api, type SearchHit, normalizeError } from "../lib/api";
import type { PaletteCommand } from "../lib/paletteCommands";
import type { CommandSource } from "./paletteCommands";

/** Delay between the last keystroke and the search request. */
export const SEARCH_DEBOUNCE_MS = 100;

/** Shown while the query is empty. */
export const SEARCH_PROMPT = "Search titles, notes and todos.";

/** Shown while the query is empty and plugin commands are on offer. */
export const SEARCH_COMMANDS_PROMPT = "Search titles, notes and todos, or run a command.";

/** Options of {@link Search.hide}. */
export interface HideOptions {
  /** Give focus back to where it was when the palette opened; defaults to `true`. */
  restoreFocus?: boolean;
}

/** Reactive state of the search palette. */
export interface Search {
  /** Whether the palette is shown. */
  open: Accessor<boolean>;
  /** Counts the calls of {@link Search.show}, also while it is open already; the palette selects and focuses its input when it changes. */
  shown: Accessor<number>;
  /** The text in the input. Kept while the palette is closed. */
  query: Accessor<string>;
  /** Replace the text; the search follows after a short pause. An empty text clears the hits at once. */
  setQuery: (text: string) => void;
  /** The hits of the latest answer, in the backend's order. */
  hits: Accessor<SearchHit[]>;
  /** Whether any plugin command is on offer (for an empty query), so the palette can say it also runs commands. */
  canRunCommands: Accessor<boolean>;
  /** The plugin commands the query finds; they are listed before the hits. Empty without a command source. */
  commands: Accessor<PaletteCommand[]>;
  /** Index of the active entry among the commands and then the hits; `0` when there are none. */
  active: Accessor<number>;
  /** The active command, or `null` (a hit is active, or nothing). */
  activeCommand: Accessor<PaletteCommand | null>;
  /** The active hit, or `null` (a command is active, or nothing). */
  activeHit: Accessor<SearchHit | null>;
  /** Make the entry at `index` active, if there is one. */
  setActive: (index: number) => void;
  /** Move the active entry by `step`, stopping at the first and last (no wrap-around, as in the prototype). */
  move: (step: 1 | -1) => void;
  /**
   * The text to show instead of hits: the prompt for an empty query, "Nothing
   * matches “q”." once the answer for the query came back empty and no command
   * matches either, else `null`.
   */
  message: Accessor<string | null>;
  /** The message of the latest failed search, or `null`. */
  error: Accessor<string | null>;
  /** Open the palette and search for the text it holds. Remembers the focused element to give focus back to. */
  show: () => void;
  /** Close the palette and drop any pending search. */
  hide: (options?: HideOptions) => void;
  /**
   * Close the palette (without taking focus back) and hand the hit at `index`
   * to `onPick`; ignored when there is none. Without an `index` (Enter) it is
   * the active entry. A command is run instead (the command closes the palette
   * itself, once it ran). If the shown hits are for older text than the query
   * (the debounce has not fired, or its answer has not come) the search for
   * the current text runs at once and the first hit of *that* answer is
   * picked, unless the user typed on or closed the palette meanwhile.
   */
  pick: (index?: number) => void;
}

/**
 * Create the search state. `onPick` receives the hit the user chose, after the
 * palette has closed. Call it inside a reactive owner: disposal cancels the
 * timer and drops late answers.
 */
export function createSearch(api: Api, onPick: (hit: SearchHit) => void, commandSource?: CommandSource): Search {
  const [open, setOpen] = createSignal(false);
  const [shown, setShown] = createSignal(0);
  const [query, setQueryText] = createSignal("");
  const [hits, setHits] = createSignal<SearchHit[]>([]);
  const [answered, setAnswered] = createSignal("");
  const [active, setActiveIndex] = createSignal(0);
  const [error, setError] = createSignal<string | null>(null);
  const commands = createMemo(() => commandSource?.list(query()) ?? []);
  const canRunCommands = createMemo(() => (commandSource?.list("").length ?? 0) > 0);
  const total = () => commands().length + hits().length;
  // The list is rebuilt when plugins or the selection change, and as the query changes: the active command stays on its own key
  // (the first entry if it is gone), and an active hit keeps its place after the commands.
  createComputed((before: PaletteCommand[]) => {
    const now = commands();
    const at = untrack(active);
    const kept = before[at]?.key;
    if (kept !== undefined) setActiveIndex(Math.max(0, now.findIndex((c) => c.key === kept)));
    else if (at >= before.length) setActiveIndex(now.length + at - before.length);
    return now;
  }, commands());
  let timer: ReturnType<typeof setTimeout> | undefined;
  let generation = 0;
  let opener: HTMLElement | null = null;
  /** The latest request: lets Enter wait for it instead of asking again for the same text. */
  let latest: { text: string; generation: number; answer: Promise<boolean> } | null = null;

  const cancelTimer = () => {
    if (timer !== undefined) clearTimeout(timer);
    timer = undefined;
  };
  onCleanup(() => {
    cancelTimer();
    generation++;
  });

  /** Show the outcome of searching for `text`. */
  const showAnswer = (text: string, found: SearchHit[], failure: string | null) =>
    batch(() => {
      setHits(found);
      setAnswered(text);
      // Commands came first; the active one stays unless it was on a hit, which gives way to the first new hit.
      setActiveIndex((now) => {
        const cmds = commands().length;
        return now < cmds ? now : Math.max(0, Math.min(cmds, cmds + found.length - 1));
      });
      setError(failure);
    });

  /** Search for `text` now (trimmed); an empty text needs no request. Resolves to whether its answer was shown (nothing newer came first). */
  const run = (text: string): Promise<boolean> => {
    cancelTimer();
    const mine = ++generation;
    const trimmed = text.trim();
    if (trimmed === "") {
      showAnswer("", [], null);
      return Promise.resolve(true);
    }
    const answer = api.search(trimmed).then(
      (found) => {
        if (mine !== generation) return false;
        showAnswer(trimmed, found, null);
        return true;
      },
      (e: unknown) => {
        if (mine !== generation) return false;
        showAnswer(trimmed, [], normalizeError(e).message);
        return true;
      },
    );
    latest = { text: trimmed, generation: mine, answer };
    return answer;
  };

  const pickHit = (index: number) => {
    const hit = hits()[index];
    if (!hit) return;
    hide({ restoreFocus: false });
    onPick(hit);
  };
  const pickAt = (index: number) => {
    const command = commands()[index];
    if (command) return commandSource?.run(command);
    pickHit(index - commands().length);
  };

  const setQuery = (text: string) => {
    setQueryText(text);
    setActiveIndex(0);
    if (text.trim() === "") {
      void run(text);
      return;
    }
    generation++; // an answer for the older text must not replace what comes next
    cancelTimer();
    timer = setTimeout(() => run(query()), SEARCH_DEBOUNCE_MS);
  };

  const setActive = (index: number) => {
    if (index >= 0 && index < total()) setActiveIndex(index);
  };

  const hide = ({ restoreFocus = true }: HideOptions = {}) => {
    if (!open()) return;
    cancelTimer();
    generation++;
    setOpen(false);
    const back = opener;
    opener = null;
    if (restoreFocus && back?.isConnected) back.focus();
  };

  return {
    open,
    shown,
    query,
    setQuery,
    hits,
    canRunCommands,
    commands,
    active,
    activeCommand: () => commands()[active()] ?? null,
    activeHit: () => hits()[active() - commands().length] ?? null,
    setActive,
    move: (step) => setActive(Math.min(total() - 1, Math.max(0, active() + step))),
    message: () => {
      const text = query().trim();
      if (text === "") return canRunCommands() ? SEARCH_COMMANDS_PROMPT : SEARCH_PROMPT;
      if (answered() === text && total() === 0 && error() === null) return `Nothing matches “${text}”.`;
      return null;
    },
    error,
    show: () => {
      if (!open()) {
        opener = document.activeElement instanceof HTMLElement ? document.activeElement : null;
        setOpen(true);
        setActiveIndex(0);
      }
      setShown((n) => n + 1);
      run(query());
    },
    hide,
    pick: (index) => {
      if (index !== undefined) return pickAt(index);
      const text = query().trim();
      if (active() < commands().length || text === "" || answered() === text) return pickAt(active());
      // The hits on screen are for older text: Enter means the hit for what is typed.
      const inFlight = latest?.text === text && latest.generation === generation ? latest.answer : run(text);
      void inFlight.then((shownNow) => {
        if (shownNow && open()) pickHit(0);
      });
    },
  };
}
